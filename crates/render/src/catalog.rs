//! System fonts on Windows and macOS, where there is no fontconfig.
//! It mimics the little of fontconfig that `fonts.rs` uses (finding a family and sorting
//! the rest) so that nothing changes there. The catalogue is started once, the first time a
//! font that is not bundled is needed. It needs the name table of each file: those of the last
//! time are kept (`font_cache.rs`), and the first time, when opening them all takes seconds, a
//! document waits only for the files that may have the fonts it asks for, by the names Windows has
//! for them (`font_registry.rs`). Another thread reads the rest meanwhile.
// On Linux it is only compiled for its tests: not everything is used there.
#![cfg_attr(all(test, unix, not(target_os = "macos")), allow(dead_code))]
use ooxml::light_sort::LightSort as _;
use crate::font_cache::{self, Fresh, MAX_FONTS};
use crate::font_registry::{plain, Registered, UNSURE};
use std::ffi::CStr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use swash::{FontDataRef, StringId};

/// Same shape as `fontconfig::FontconfigError` (0.11): every call is fallible there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontconfigError;
/// Same as `fontconfig::UnicodeCoverage`; the catalogue never trims.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub enum UnicodeCoverage {
    Trim,
    NoTrim,
}
pub const FC_FAMILY: &CStr = c"family";
pub const FC_WEIGHT: &CStr = c"weight";
pub const FC_SLANT: &CStr = c"slant";

/// More files than this are not system fonts: a cap so the walk does not go on forever.
pub const MAX: usize = 20_000;

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub family: String,
    /// Another name of the same family (the typographic one), in lowercase.
    pub alias: Option<String>,
    pub path: String,
    pub index: u32,
    pub weight: i32,
    pub italic: bool,
}

/// A font file, read when it is needed.
#[derive(Debug)]
struct File {
    path: String,
    /// What Windows calls the fonts in it (`font_registry::plain`), if it says.
    called: Option<String>,
    found: OnceLock<Found>,
}
#[derive(Debug, Default)]
struct Found {
    /// `None` if it is not to be kept for the next time.
    stamp: Option<font_cache::Stamp>,
    list: Vec<Entry>,
}
impl File {
    fn read(&self) -> &[Entry] {
        let f = self.found.get_or_init(|| {
            let p = Path::new(&self.path);
            // Before reading it: if it changes meanwhile, it is read again the next time.
            let mut stamp = font_cache::stamp(p);
            let mut list = vec![];
            // A broken font can make the font engine panic: only that one is missed.
            if let Ok(false) = catch_unwind(AssertUnwindSafe(|| read(p, &mut list))) {
                stamp = None;
            }
            Found { stamp, list }
        });
        &f.list
    }
    /// Going by its name, it has fonts of a family (`plain`).
    fn says(&self, family: &str) -> bool {
        self.called.as_ref().is_some_and(|c| c.contains(family))
    }
    /// It cannot have it, so it is not opened. Other fonts than those of Windows may have a family
    /// that is not in their whole name.
    fn cannot(&self, family: &str) -> bool {
        self.found.get().is_none() && self.called.as_ref().is_some_and(|c| !c.contains(UNSURE) && !c.contains(family)) && of_windows(&self.path)
    }
}

/// The files that come with Windows, without their extension.
const OF_WINDOWS: &str = " arial arialbd arialbi ariali ariblk bahnschrift calibri calibrib calibrii calibril calibrili calibriz cambria cambriab \
    cambriai cambriaz candara candarab candarai candaral candarali candaraz comic comicbd comici comicz consola consolab consolai consolaz constan \
    constanb constani constanz corbel corbelb corbeli corbell corbelli corbelz cour courbd courbi couri ebrima ebrimabd framd framdit gabriola \
    gadugi gadugib georgia georgiab georgiai georgiaz himalaya holomdl2 impact inkfree javatext l_10646 leelauib leelawui leeluisl lucon malgun \
    malgunbd malgunsl marlett micross mingliub mmrtext mmrtextb monbaiti msgothic msjh msjhbd msjhl msyh msyhbd msyhl msyi mvboli nirmala \
    nirmalab nirmalas ntailu ntailub pala palab palabi palai phagspa phagspab segmdl2 segoeicons segoepr segoeprb segoesc segoescb segoeui \
    segoeuib segoeuii segoeuil segoeuisl segoeuiz seguibl seguibli seguiemj seguihis seguili seguisb seguisbi seguisli seguisym seguivar simsun \
    simsunb simsunextg sitka sitkab sitkai sitkavf sitkaz sylfaen symbol tahoma tahomabd taile taileb times timesbd timesbi timesi trebuc \
    trebucbd trebucbi trebucit verdana verdanab verdanai verdanaz webdings wingding yugothb yugothl yugothm yugothr ";
fn of_windows(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().and_then(|n| n.rsplit_once('.')).map_or("", |n| n.0);
    !name.contains(' ') && OF_WINDOWS.contains(&format!(" {} ", name.to_ascii_lowercase()))
}

#[derive(Debug, Default)]
struct Files {
    list: Vec<File>,
    /// How many are looking for a font in them now.
    asking: AtomicUsize,
}
impl Files {
    /// Reads those left, letting a document that is waiting for some go first.
    fn read_all(&self) {
        for f in self.list.iter().filter(|f| f.found.get().is_none()) {
            while self.asking.load(Ordering::Relaxed) > 0 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            f.read();
        }
    }
}

#[derive(Debug)]
pub struct Fontconfig {
    files: Arc<Files>,
    /// Families tried first, in order: the usual one and those that cover the most scripts.
    preferred: &'static [&'static str],
    /// The cache to write once every file is read.
    save: Option<PathBuf>,
    saved: AtomicBool,
}

static CACHE: OnceLock<(PathBuf, bool)> = OnceLock::new();
/// The folder where what the fonts are called is kept for the next time. Without it, nothing is.
/// With `wait` no other thread reads the files nobody asks for, and it is written at once, if they
/// were all needed: for what ends by itself, perhaps before another thread has done it.
pub fn remember_in(folder: PathBuf, wait: bool) {
    let _ = CACHE.set((folder.join("fonts"), wait));
}

/// What to write in the cache, with every file read, if it changes.
fn to_keep(files: &[File], cache: &Path) -> Option<Vec<u8>> {
    let mut fresh = Fresh::new();
    for f in files {
        let list = f.read();
        if let Some(s) = f.found.get().and_then(|f| f.stamp) {
            fresh.add(&f.path, s, list);
        }
    }
    fresh.end(&font_cache::load(cache).unwrap_or_default())
}
fn keep(files: &[File], cache: &Path) {
    if let Some(b) = to_keep(files, cache) {
        let _ = font_cache::save(cache, &b);
    }
}

impl Fontconfig {
    pub fn new() -> Option<Self> {
        let cache = CACHE.get();
        let (mut f, changed) = Self::build(&dirs(), registered(), PREFERRED, cache.map(|c| c.0.as_path()));
        if let Some((p, wait)) = cache.filter(|_| changed) {
            if *wait {
                f.save = Some(p.clone());
            } else {
                // The document does not wait for it, and neither does closing the window.
                let files = f.files.clone();
                let _ = std::thread::Builder::new().spawn(move || {
                    files.read_all();
                    keep(&files.list, p)
                });
            }
        }
        (!f.files.list.is_empty()).then_some(f)
    }
    /// It opens none. It also says whether there is something new to write in `cache`.
    fn build(c: &[PathBuf], mut registered: Registered, preferred: &'static [&'static str], cache: Option<&Path>) -> (Self, bool) {
        let mut loose = std::mem::take(&mut registered.loose);
        for d in c {
            walk(d, 0, &mut loose);
        }
        loose.light_sort();
        loose.dedup();
        let mut known = cache.and_then(font_cache::load).and_then(|b| font_cache::parse(&b)).unwrap_or_default();
        let mut changed = false;
        // They are read one after another: with several threads the first reading, the slow one,
        // hardly improves on Windows, and the later ones get slower on macOS.
        let mut list: Vec<_> = loose
            .into_iter()
            .filter_map(|p| {
                let path = p.into_os_string().into_string().ok()?;
                let kept = known.remove(&path).filter(|k| Some(k.0) == font_cache::stamp(Path::new(&path)));
                changed |= kept.is_none();
                let found = kept.map(|(s, list)| Found { stamp: Some(s), list }).map_or_else(OnceLock::new, OnceLock::from);
                Some(File { path, called: None, found })
            })
            .collect();
        // With everything read the names say nothing new.
        if changed {
            let called = registered.called();
            list.iter_mut().for_each(|f| f.called = called.get(&f.path.to_lowercase()).cloned());
        }
        (Fontconfig { files: Arc::new(Files { list, asking: AtomicUsize::new(0) }), preferred, save: None, saved: AtomicBool::new(false) }, cache.is_some() && (changed || !known.is_empty()))
    }
    #[cfg(test)]
    fn from_dirs(c: &[PathBuf], loose: Vec<PathBuf>, preferred: &'static [&'static str]) -> Self {
        Self::build(c, Registered { loose, ..Default::default() }, preferred, None).0
    }
    /// Every font there is: it reads what is left.
    fn all(&self) -> impl Iterator<Item = &Entry> {
        if let Some(p) = self.save.as_ref().filter(|_| !self.saved.swap(true, Ordering::Relaxed)) {
            keep(&self.files.list, p);
        }
        self.files.list.iter().flat_map(File::read)
    }
    pub fn families(&self) -> Vec<String> {
        self.all().map(|e| e.family.clone()).collect()
    }
    /// Some files have not been read, and their names say what may be in them.
    pub fn partly(&self) -> bool {
        self.files.list.iter().any(|f| f.found.get().is_none()) && self.files.list.iter().any(|f| f.called.is_some())
    }
    /// The one that best matches the family (in lowercase), the weight and the slant. What has been
    /// read before does not change it, or the text would move the next time.
    fn choose(&self, family: &str, weight: i32, italic: bool) -> Option<&Entry> {
        self.files.asking.fetch_add(1, Ordering::Relaxed);
        // What reads a font does not panic (`File::read`).
        let e = self.look(family, weight, italic);
        self.files.asking.fetch_sub(1, Ordering::Relaxed);
        e
    }
    /// The font of each of the preferred families, for a weight of fontconfig.
    pub fn usual(&self, fc_weight: i32) -> impl Iterator<Item = Pattern<'_>> {
        self.preferred.iter().filter_map(move |f| {
            let e = self.choose(&f.to_lowercase(), weight(fc_weight), false)?;
            Some(Pattern { fc: self, family: String::new(), weight: 400, italic: false, selected: Some(e) })
        })
    }
    fn look(&self, family: &str, weight: i32, italic: bool) -> Option<&Entry> {
        let note = |e: &Entry| (e.weight - weight).abs() + if e.italic == italic { 0 } else { 1000 };
        let is = |e: &Entry| e.family.eq_ignore_ascii_case(family);
        let said = plain(family);
        if let Some(e) = self.files.list.iter().filter(|f| f.says(&said)).find_map(|f| f.read().iter().find(|e| is(e) && note(e) == 0)) {
            return Some(e);
        }
        let mut best = None;
        for e in self.files.list.iter().filter(|f| !f.cannot(&said)).flat_map(File::read).filter(|e| is(e) || e.alias.as_deref() == Some(family)) {
            let k = (!is(e), note(e));
            if best.is_none_or(|(b, _)| k < b) {
                best = Some((k, e));
            }
            // There is none better, and the rest need not be opened.
            if k == (false, 0) {
                break;
            }
        }
        best.map(|b| b.1)
    }
}

/// What Linux documents ask for, and the generic families, mapped to what is available here.
fn equivalents(family: &str) -> &'static [&'static str] {
    match family {
        "liberation sans" | "arimo" | "helvetica" | "dejavu sans" | "sans" | "sans-serif" => SANS,
        "liberation serif" | "tinos" | "times" | "dejavu serif" | "serif" => SERIF,
        "liberation mono" | "cousine" | "courier" | "dejavu sans mono" | "monospace" | "mono" => MONO,
        _ => SANS,
    }
}

#[cfg(windows)]
mod system {
    pub const SANS: &[&str] = &["Segoe UI", "Arial", "Tahoma"];
    pub const SERIF: &[&str] = &["Times New Roman", "Cambria", "Georgia"];
    pub const MONO: &[&str] = &["Consolas", "Courier New"];
    pub const PREFERRED: &[&str] = &[
        "Segoe UI", "Arial", "Segoe UI Symbol", "Segoe UI Emoji", "Segoe UI Historic", "Microsoft YaHei", "Yu Gothic", "Malgun Gothic", "Nirmala UI", "Ebrima",
        "Leelawadee UI", "Gadugi", "Microsoft Himalaya", "Mongolian Baiti", "Myanmar Text", "Javanese Text", "Sylfaen", "Cambria Math", "Arial Unicode MS",
    ];
    pub fn dirs() -> Vec<std::path::PathBuf> {
        let mut v = vec![];
        let w = std::env::var_os("WINDIR").or_else(|| std::env::var_os("SystemRoot")).unwrap_or_else(|| "C:\\Windows".into());
        v.push(std::path::Path::new(&w).join("Fonts"));
        // Those installed for the user only.
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            v.push(std::path::Path::new(&l).join("Microsoft\\Windows\\Fonts"));
        }
        v
    }
    pub fn registered() -> crate::font_registry::Registered {
        crate::font_registry::registered(&dirs()[0])
    }
}
#[cfg(target_os = "macos")]
mod system {
    pub const SANS: &[&str] = &["Helvetica Neue", "Helvetica", "Arial"];
    pub const SERIF: &[&str] = &["Times New Roman", "Times"];
    pub const MONO: &[&str] = &["Menlo", "Courier New", "Courier"];
    pub const PREFERRED: &[&str] = &[
        "Helvetica Neue", "Arial", "Lucida Grande", "Apple Symbols", "Apple Color Emoji", "PingFang SC", "Hiragino Sans", "Apple SD Gothic Neo", "Kohinoor Devanagari",
        "Geeza Pro", "Arial Hebrew", "Thonburi", "STIX Two Math", "Arial Unicode MS",
    ];
    pub fn dirs() -> Vec<std::path::PathBuf> {
        let mut v: Vec<std::path::PathBuf> = vec!["/System/Library/Fonts".into(), "/Library/Fonts".into(), "/Network/Library/Fonts".into()];
        if let Some(h) = std::env::var_os("HOME") {
            v.push(std::path::Path::new(&h).join("Library/Fonts"));
        }
        // The ones the system downloads when they are first asked for: many of the East Asian
        // ones, and most of those of Pages and Keynote. The folder has a number at the end.
        if let Ok(l) = std::fs::read_dir("/System/Library/AssetsV2") {
            v.extend(l.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("com_apple_MobileAsset_Font")).map(|e| e.path()));
        }
        v
    }
    pub fn registered() -> crate::font_registry::Registered {
        Default::default()
    }
}
#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    // Only for the tests on Linux: fontconfig rules there.
    pub const SANS: &[&str] = &["DejaVu Sans", "Liberation Sans", "Noto Sans"];
    pub const SERIF: &[&str] = &["DejaVu Serif", "Liberation Serif"];
    pub const MONO: &[&str] = &["DejaVu Sans Mono", "Liberation Mono"];
    pub const PREFERRED: &[&str] = &["DejaVu Sans", "Liberation Sans", "Noto Sans"];
    pub fn dirs() -> Vec<std::path::PathBuf> {
        vec!["/usr/share/fonts".into()]
    }
    pub fn registered() -> crate::font_registry::Registered {
        Default::default()
    }
}
use system::{dirs, registered, MONO, PREFERRED, SANS, SERIF};

fn walk(d: &Path, level: u32, v: &mut Vec<PathBuf>) {
    // macOS keeps many in /System/Library/Fonts/Supplemental; deeper is not needed.
    let Ok(l) = std::fs::read_dir(d) else { return };
    for e in l.flatten() {
        if v.len() >= MAX {
            return;
        }
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() && level < 3 => walk(&p, level + 1, v),
            Ok(_) => {
                let ext = p.extension().and_then(|x| x.to_str()).map(str::to_ascii_lowercase);
                if matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc" | "otc")) {
                    v.push(p);
                }
            }
            Err(_) => {}
        }
    }
}

/// `false` if the file cannot be opened: perhaps the next time.
fn read(p: &Path, list: &mut Vec<Entry>) -> bool {
    let Some(path) = p.to_str() else { return false };
    let Ok(f) = std::fs::File::open(p) else { return false };
    // SAFETY: installed fonts, opened read-only and only while the names are read.
    let Ok(m) = (unsafe { memmap2::Mmap::map(&f) }) else { return false };
    let Some(data) = FontDataRef::new(&m) else { return true };
    for (index, f) in data.fonts().enumerate().take(MAX_FONTS) {
        let s = f.localized_strings();
        let name = |id| s.find_by_id(id, Some("en")).or_else(|| s.find_by_id(id, None)).map(|x| x.to_string()).filter(|x| !x.trim().is_empty());
        let Some(family) = name(StringId::Family) else { continue };
        let alias = name(StringId::TypographicFamily).map(|a| a.to_lowercase()).filter(|a| *a != family.to_lowercase());
        let a = f.attributes();
        list.push(Entry { family, alias, path: path.into(), index: index as u32, weight: a.weight().0 as i32, italic: a.style() != swash::Style::Normal });
    }
    true
}

/// fontconfig weight (80 regular, 200 bold) to OpenType (400, 700).
fn weight(fc: i32) -> i32 {
    if fc >= 200 { 700 } else if fc >= 180 { 600 } else if fc >= 100 { 500 } else { 400 }
}

#[derive(Debug, Clone)]
pub struct Pattern<'a> {
    fc: &'a Fontconfig,
    family: String,
    weight: i32,
    italic: bool,
    selected: Option<&'a Entry>,
}

impl<'a> Pattern<'a> {
    pub fn new(fc: &'a Fontconfig) -> Result<Self, FontconfigError> {
        Ok(Pattern { fc, family: String::new(), weight: 400, italic: false, selected: None })
    }
    pub fn add_string(&mut self, name: &CStr, value: &CStr) -> Result<(), FontconfigError> {
        if name == FC_FAMILY {
            self.family = value.to_string_lossy().trim().to_lowercase();
        }
        Ok(())
    }
    pub fn add_integer(&mut self, name: &CStr, value: i32) -> Result<(), FontconfigError> {
        if name == FC_WEIGHT {
            self.weight = weight(value);
        } else if name == FC_SLANT {
            self.italic = value > 0;
        }
        Ok(())
    }
    /// Like fontconfig, it always gives one: the requested one or a substitute.
    pub fn font_match(&mut self) -> Result<Pattern<'a>, FontconfigError> {
        let fc = self.fc;
        let e = fc
            .choose(&self.family, self.weight, self.italic)
            .or_else(|| equivalents(&self.family).iter().find_map(|f| fc.choose(&f.to_lowercase(), self.weight, self.italic)))
            .or_else(|| fc.preferred.iter().find_map(|f| fc.choose(&f.to_lowercase(), self.weight, self.italic)))
            .or_else(|| fc.all().next());
        Ok(Pattern { selected: e, ..self.clone() })
    }
    pub fn get_string(&self, name: &CStr) -> Result<&str, FontconfigError> {
        (name == FC_FAMILY).then(|| self.selected.map_or(self.family.as_str(), |e| e.family.as_str())).ok_or(FontconfigError)
    }
    pub fn filename(&self) -> Result<&str, FontconfigError> {
        self.selected.map(|e| e.path.as_str()).ok_or(FontconfigError)
    }
    pub fn face_index(&self) -> Result<i32, FontconfigError> {
        self.selected.map(|e| e.index as i32).ok_or(FontconfigError)
    }
    /// All of them, the preferred ones first and, within each family, those with the closest weight.
    pub fn sort_fonts(&mut self, _coverage: UnicodeCoverage) -> Result<FontSet<'a>, FontconfigError> {
        let fc = self.fc;
        let mut order: Vec<&Entry> = fc.all().collect();
        let range = |e: &Entry| fc.preferred.iter().position(|f| e.family.eq_ignore_ascii_case(f)).unwrap_or(fc.preferred.len());
        order.sort_by_key(|e| (range(e), (e.weight - self.weight).abs() + if e.italic { 1000 } else { 0 }));
        Ok(FontSet { fc, order })
    }
}

pub struct FontSet<'a> {
    fc: &'a Fontconfig,
    order: Vec<&'a Entry>,
}
impl<'a> FontSet<'a> {
    pub fn iter(&self) -> impl Iterator<Item = Pattern<'a>> + '_ {
        let fc = self.fc;
        self.order.iter().map(move |e| Pattern { fc, family: String::new(), weight: 400, italic: false, selected: Some(*e) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A catalogue with the bundled fonts, to test without depending on the system.
    fn included() -> Fontconfig {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        Fontconfig::from_dirs(&[d], vec![], &["Caladea", "Carlito"])
    }
    #[test]
    fn finds_by_family_weight_and_slant() {
        let fc = included();
        assert!(fc.all().count() >= 8);
        let mut p = Pattern::new(&fc).unwrap();
        p.add_string(FC_FAMILY, c"CARLITO").unwrap();
        p.add_integer(FC_WEIGHT, 200).unwrap();
        p.add_integer(FC_SLANT, 100).unwrap();
        let m = p.font_match().unwrap();
        assert_eq!(m.get_string(FC_FAMILY), Ok("Carlito"));
        assert!(m.filename().unwrap().ends_with("Carlito-BoldItalic.ttf"), "{:?}", m.filename());
        assert_eq!(m.face_index(), Ok(0));
    }
    #[test]
    fn missing_font_gives_another() {
        let fc = included();
        let mut p = Pattern::new(&fc).unwrap();
        p.add_string(FC_FAMILY, c"Fuente Que No Existe").unwrap();
        let m = p.font_match().unwrap();
        assert_eq!(m.get_string(FC_FAMILY), Ok("Caladea"));
        assert!(m.filename().unwrap().ends_with("Caladea-Regular.ttf"));
        let s = p.sort_fonts(UnicodeCoverage::Trim).unwrap();
        let v: Vec<_> = s.iter().map(|m| m.filename().unwrap().rsplit(['/', '\\']).next().unwrap().to_string()).collect();
        assert_eq!(v.len(), fc.all().count());
        assert_eq!(v[0], "Caladea-Regular.ttf");
        assert!(v[..4].iter().all(|f| f.starts_with("Caladea")));
    }
    /// Carlito with its first name for the Macintosh outside of the table: swash panics with it.
    fn broken_name() -> Vec<u8> {
        let mut b = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/Carlito-Regular.ttf")).unwrap();
        let at = |b: &[u8], i: usize| u16::from_be_bytes([b[i], b[i + 1]]) as usize;
        let table = (0..at(&b, 4)).map(|i| 12 + 16 * i).find(|i| &b[*i..i + 4] == b"name").unwrap();
        let name = u32::from_be_bytes(b[table + 8..table + 12].try_into().unwrap()) as usize;
        for i in 0..at(&b, name + 2) {
            let r = name + 6 + 12 * i;
            // Family and typographic family, as MacRoman in English, and out of place.
            if matches!(at(&b, r + 6), 1 | 16) {
                b[r..r + 6].fill(0);
                b[r + 1] = 1;
                b[r + 8..r + 12].fill(0xFF);
            }
        }
        b
    }
    #[test]
    fn a_broken_font_does_not_hide_the_rest() {
        let tmp = testdir::TempDir::new("font-broken");
        let _ = std::fs::remove_dir_all(&*tmp);
        std::fs::create_dir_all(&*tmp).unwrap();
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        std::fs::copy(fonts.join("Caladea-Regular.ttf"), tmp.join("a.ttf")).unwrap();
        std::fs::write(tmp.join("b.ttf"), broken_name()).unwrap();
        std::fs::copy(fonts.join("Carlito-Regular.ttf"), tmp.join("c.ttf")).unwrap();
        assert!(catch_unwind(|| read(&tmp.join("b.ttf"), &mut vec![])).is_err(), "no longer breaks it: another one is needed here");
        let f = Fontconfig::from_dirs(&[tmp.to_path_buf()], vec![], PREFERRED);
        assert_eq!(f.families(), ["Caladea", "Carlito"]);
    }
    #[test]
    fn the_same_with_the_cache() {
        let tmp = testdir::TempDir::new("font-cache");
        let (d, cache) = (tmp.join("fonts"), tmp.join("cache/fonts"));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        let copy = |from: &str, to: &str| std::fs::copy(own.join(from), d.join(to)).map(|_| ()).unwrap();
        // How many files are in the cache as they are now, and whether something is written.
        let check = |known: usize, written: bool| {
            let before = font_cache::load(&cache).and_then(|b| font_cache::parse(&b)).unwrap_or_default();
            let plain = Fontconfig::from_dirs(std::slice::from_ref(&d), vec![], PREFERRED);
            let plain: Vec<_> = plain.all().collect();
            let (f, changed) = Fontconfig::build(std::slice::from_ref(&d), Default::default(), PREFERRED, Some(&cache));
            assert!(f.files.list.iter().all(|f| f.found.get().is_some()) || changed);
            assert_eq!(f.all().collect::<Vec<_>>(), plain);
            let b = to_keep(&f.files.list, &cache);
            assert_eq!(b.is_some(), written);
            assert!(changed || !written || plain.is_empty());
            let kept = before.iter().filter(|(p, k)| font_cache::stamp(Path::new(p)) == Some(k.0)).count();
            assert_eq!(kept, known);
            if let Some(b) = b {
                font_cache::save(&cache, &b).unwrap();
            }
            plain.iter().map(|e| e.family.clone()).collect::<Vec<_>>()
        };
        check(0, true);
        check(0, false);
        copy("Carlito-Regular.ttf", "m.ttf");
        copy("Caladea-Regular.ttf", "sub/a.ttf");
        std::fs::write(d.join("broken.ttf"), broken_name()).unwrap();
        std::fs::write(d.join("junk.ttf"), b"not a font").unwrap();
        assert_eq!(check(0, true), ["Carlito", "Caladea"]);
        check(4, false);
        // Added before the others, changed with the same size, and removed.
        copy("Caladea-Bold.ttf", "a.ttf");
        assert_eq!(check(4, true), ["Caladea", "Carlito", "Caladea"]);
        let f = std::fs::File::options().write(true).open(d.join("m.ttf")).unwrap();
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::new(1_000_000_000, 100)).unwrap();
        check(4, true);
        f.set_modified(std::time::UNIX_EPOCH + std::time::Duration::new(1_000_000_000, 200)).unwrap();
        check(4, true);
        copy("Caladea-Italic.ttf", "m.ttf");
        assert_eq!(check(4, true), ["Caladea", "Caladea", "Caladea"]);
        std::fs::remove_file(d.join("a.ttf")).unwrap();
        assert_eq!(check(4, true), ["Caladea", "Caladea"]);
        check(4, false);
        // Damaged, it is made again.
        let good = font_cache::load(&cache).unwrap();
        std::fs::write(&cache, &good[..good.len() / 2]).unwrap();
        check(0, true);
        assert_eq!(font_cache::load(&cache).unwrap(), good);
    }
    #[test]
    fn what_the_cache_says_is_used_only_for_files_that_are_there() {
        let tmp = testdir::TempDir::new("font-cache-other");
        let (d, cache) = (tmp.join("fonts"), tmp.join("cache"));
        std::fs::create_dir_all(&d).unwrap();
        let (here, other) = (d.join("here.ttf"), tmp.join("other.ttf"));
        for p in [&here, &other] {
            std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/Carlito-Regular.ttf"), p).unwrap();
        }
        // Another name for each: it shows which are taken from the cache.
        let mut f = Fresh::new();
        for p in [&here, &other] {
            let path = p.to_str().unwrap();
            f.add(path, font_cache::stamp(p).unwrap(), &[Entry { family: "Noted".into(), alias: None, path: path.into(), index: 0, weight: 400, italic: false }]);
        }
        font_cache::save(&cache, &f.end(&[]).unwrap()).unwrap();
        let (f, changed) = Fontconfig::build(std::slice::from_ref(&d), Default::default(), PREFERRED, Some(&cache));
        assert!(changed && f.files.list.iter().all(|f| f.found.get().is_some()));
        assert_eq!(f.all().map(|e| (e.family.as_str(), e.path.as_str())).collect::<Vec<_>>(), [("Noted", here.to_str().unwrap())]);
        // The other one is forgotten.
        assert_eq!(font_cache::parse(&to_keep(&f.files.list, &cache).unwrap()).unwrap().into_keys().collect::<Vec<_>>(), [here.to_str().unwrap()]);
        // Without a cache nothing is looked up nor written.
        assert!(!Fontconfig::build(&[d], Default::default(), PREFERRED, None).1);
    }
    /// A folder with these files, each a copy of a bundled one, and what Windows would call them.
    fn windows(d: &Path, l: &[(&str, &str, &str)]) -> Registered {
        let mut r = Registered::default();
        for (file, from, called) in l {
            std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts").join(from), d.join(file)).unwrap();
            if !called.is_empty() {
                r.names.push((called.to_string(), d.join(file)));
            }
        }
        r
    }
    fn was_read(f: &Fontconfig) -> Vec<&str> {
        f.files.list.iter().filter(|f| f.found.get().is_some()).map(|f| f.path.rsplit(['/', '\\']).next().unwrap()).collect()
    }
    #[test]
    fn only_the_files_that_may_have_it_are_opened() {
        let d = testdir::TempDir::new("font-on-demand");
        let all = [
            ("arial.ttf", "Caladea-Regular.ttf", "Caladea (TrueType)"),
            ("arialbd.ttf", "Caladea-Bold.ttf", "Caladea Bold (TrueType)"),
            ("verdana.ttf", "Carlito-Regular.ttf", "Carlito (TrueType)"),
            ("verdanab.ttf", "Carlito-Bold.ttf", "Carlito Negrita (TrueType)"),
        ];
        let start = |l: &[(&str, &str, &str)]| Fontconfig::build(&[d.to_path_buf()], windows(&d, l), &["Carlito"], None).0;
        let file = |e: Option<&Entry>| e.map(|e| e.path.rsplit(['/', '\\']).next().unwrap().to_string());
        let f = start(&all);
        assert!(was_read(&f).is_empty() && f.partly());
        // The first one that is just that is enough.
        assert_eq!(file(f.choose("carlito", 400, false)).as_deref(), Some("verdana.ttf"));
        assert_eq!(was_read(&f), ["verdana.ttf"]);
        assert_eq!(file(f.choose("carlito", 700, false)).as_deref(), Some("verdanab.ttf"));
        assert_eq!(was_read(&f), ["verdana.ttf", "verdanab.ttf"]);
        // One that is not there opens none of those of Windows, and what goes instead only its own.
        assert_eq!(f.choose("aptos", 400, false), None);
        let mut p = Pattern::new(&f).unwrap();
        p.add_string(FC_FAMILY, c"Aptos").unwrap();
        assert!(p.font_match().unwrap().filename().unwrap().ends_with("verdana.ttf"));
        let usual: Vec<_> = f.usual(200).map(|m| m.filename().unwrap().to_string()).collect();
        assert!(usual.len() == 1 && usual[0].ends_with("verdanab.ttf"));
        assert_eq!(was_read(&f), ["verdana.ttf", "verdanab.ttf"]);
        // Asked for the closest one, there is none in italics.
        let near = file(f.choose("caladea", 700, true));
        assert_eq!(was_read(&f).len(), 4);
        let every: Vec<_> = p.sort_fonts(UnicodeCoverage::Trim).unwrap().iter().map(|m| m.filename().unwrap().to_string()).collect();
        assert!(every.len() == 4 && !f.partly());
        assert_eq!(file(f.choose("caladea", 700, true)), near);
        // Where the name does not settle it, the file is opened: one that is not of Windows, one
        // named in another language, one that is not registered.
        let odd = [all[0], ("foo.ttf", "Carlito-Italic.ttf", "CrltoIt"), ("tahoma.ttf", "Carlito-Italic.ttf", "Cursiva Ñ"), ("times.ttf", "Carlito-Italic.ttf", "")];
        for one in 1..4 {
            for (file, ..) in all.iter().chain(&odd) {
                let _ = std::fs::remove_file(d.join(file));
            }
            let f = start(&[odd[0], odd[one]]);
            assert_eq!(file(f.choose("carlito", 400, true)).as_deref(), Some(odd[one].0));
            assert_eq!(was_read(&f), [odd[one].0]);
        }
    }
    /// The same is found whether everything has been read, another thread is at it, or nothing has.
    #[test]
    fn the_same_before_everything_is_read() {
        let d = testdir::TempDir::new("font-meanwhile");
        let all = [
            ("arial.ttf", "Caladea-Regular.ttf", "Caladea"),
            ("georgia.ttf", "Carlito-Regular.ttf", "Carlito"),
            ("other.ttf", "Carlito-Regular.ttf", "Unlike"),
            ("arialbd.ttf", "Carlito-Bold.ttf", "Carlito Bold"),
        ];
        let cache = d.join("cache/fonts");
        std::fs::create_dir(d.join("f")).unwrap();
        let start = || Fontconfig::build(&[d.join("f")], windows(&d.join("f"), &all), &["Carlito"], Some(&cache));
        let ask = |f: &Fontconfig| -> Vec<_> {
            ["carlito", "caladea", "none"].iter().flat_map(|n| [(400, false), (700, false), (400, true)].map(|(w, i)| f.choose(n, w, i).map(|e| e.path.clone()))).collect()
        };
        let (whole, _) = start();
        whole.all().count();
        let expected = ask(&whole);
        assert!(expected[0].as_deref().unwrap().ends_with("georgia.ttf"));
        for _ in 0..20 {
            let (f, changed) = start();
            assert!(changed);
            let files = f.files.clone();
            let t = std::thread::spawn({
                let cache = cache.clone();
                move || {
                    files.read_all();
                    keep(&files.list, &cache)
                }
            });
            assert_eq!(ask(&f), expected);
            t.join().unwrap();
            // And the next time, with what was kept.
            let (f, changed) = start_kept(&d.join("f"), &all, &cache);
            assert!(!changed && !f.partly());
            assert_eq!(ask(&f), expected);
            std::fs::remove_file(&cache).unwrap();
        }
    }
    /// As `windows`, with the files as they are.
    fn start_kept(d: &Path, l: &[(&str, &str, &str)], cache: &Path) -> (Fontconfig, bool) {
        let names = l.iter().map(|(file, _, c)| (c.to_string(), d.join(file))).collect();
        Fontconfig::build(&[d.to_path_buf()], Registered { loose: vec![], names }, &["Carlito"], Some(cache))
    }
    /// What `cannot` counts on, with the fonts of this Windows.
    #[cfg(windows)]
    #[test]
    fn the_names_of_windows_have_the_families() {
        let (f, _) = Fontconfig::build(&dirs(), registered(), PREFERRED, None);
        let (mut sure, mut wrong) = (0, vec![]);
        for x in f.files.list.iter().filter(|x| of_windows(&x.path)) {
            let Some(c) = x.called.as_ref().filter(|c| !c.contains(UNSURE)) else { continue };
            sure += 1;
            for name in x.read().iter().flat_map(|e| [Some(&e.family), e.alias.as_ref()]).flatten() {
                if !c.contains(&plain(name)) {
                    wrong.push(format!("{}: {name} is not in {c}", x.path));
                }
            }
        }
        println!("{sure} of {} files are known by their name", f.files.list.len());
        assert!(wrong.is_empty(), "{wrong:#?}");
        assert!(sure > 40, "only {sure}");
        // Arial is there, and it alone is opened.
        let (f, _) = Fontconfig::build(&dirs(), registered(), PREFERRED, None);
        assert!(f.choose("arial", 400, false).unwrap().path.to_lowercase().ends_with("arial.ttf"));
        assert_eq!(was_read(&f).len(), 1, "{:?}", was_read(&f));
    }
    #[test]
    fn odd_folders() {
        let tmp = testdir::TempDir::new("font-catalog");
        let d = tmp.to_path_buf();
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("a/rota.ttf"), b"no soy una fuente").unwrap();
        std::fs::write(d.join("a/b/vacia.otf"), b"").unwrap();
        std::fs::write(d.join("a/b/nada.TTC"), b"ttcf\0\0\0\0").unwrap();
        let fc = Fontconfig::from_dirs(&[d.clone(), d.join("no-existe")], vec![], &[]);
        assert_eq!(fc.all().count(), 0);
        // A loose file counts too, and only once.
        let loose = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/Carlito-Regular.ttf");
        assert_eq!(Fontconfig::from_dirs(&[d.clone()], vec![loose.clone(), loose, d.join("no-existe.ttf")], &[]).all().count(), 1);
        let mut p = Pattern::new(&fc).unwrap();
        p.add_string(FC_FAMILY, c"x").unwrap();
        assert_eq!(p.font_match().unwrap().filename(), Err(FontconfigError));
        assert_eq!(p.sort_fonts(UnicodeCoverage::Trim).unwrap().iter().count(), 0);
        std::fs::remove_dir_all(d).unwrap();
    }
}
