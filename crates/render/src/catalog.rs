//! System fonts on Windows and macOS, where there is no fontconfig.
//! It mimics the little of fontconfig that `fonts.rs` uses (finding a family and sorting
//! the rest) so that nothing changes there. The catalogue is built once, the first time a
//! font that is not bundled is needed, reading only the name table of each file, and only of those
//! that are new since the last time (`font_cache.rs`).
// On Linux it is only compiled for its tests: not everything is used there.
#![cfg_attr(all(test, unix, not(target_os = "macos")), allow(dead_code))]
use ooxml::light_sort::LightSort as _;
use crate::font_cache::{self, Fresh, MAX_FONTS};
use std::ffi::CStr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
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

#[derive(Debug)]
pub struct Fontconfig {
    list: Vec<Entry>,
    /// Families tried first, in order: the usual one and those that cover the most scripts.
    preferred: &'static [&'static str],
}

static CACHE: OnceLock<(PathBuf, bool)> = OnceLock::new();
/// The folder where what the fonts are called is kept for the next time. Without it, nothing is.
/// With `wait` it is written at once: for what ends by itself, perhaps before another thread
/// has done it.
pub fn remember_in(folder: PathBuf, wait: bool) {
    let _ = CACHE.set((folder.join("fonts"), wait));
}

impl Fontconfig {
    pub fn new() -> Option<Self> {
        let cache = CACHE.get();
        let (f, changed) = Self::build(&dirs(), files(), PREFERRED, cache.map(|c| c.0.as_path()));
        match (cache, changed) {
            (Some((p, true)), Some(b)) => drop(font_cache::save(p, &b)),
            // The document does not wait for it, and neither does closing the window.
            (Some((p, false)), Some(b)) => drop(std::thread::Builder::new().spawn(move || font_cache::save(p, &b))),
            _ => {}
        }
        (!f.list.is_empty()).then_some(f)
    }
    /// `files`: loose ones, besides those in the folders. It also gives what to write in `cache`,
    /// if it changes.
    fn build(c: &[PathBuf], mut files: Vec<PathBuf>, preferred: &'static [&'static str], cache: Option<&Path>) -> (Self, Option<Vec<u8>>) {
        for d in c {
            walk(d, 0, &mut files);
        }
        files.light_sort();
        files.dedup();
        let old = cache.and_then(font_cache::load).unwrap_or_default();
        let mut known = font_cache::parse(&old).unwrap_or_default();
        let mut fresh = Fresh::new();
        // One after another: with several threads the first reading, the slow one, hardly improves
        // on Windows, and the later ones get slower on macOS.
        let mut list = vec![];
        for p in files {
            let Some(path) = p.to_str() else { continue };
            // Before reading it: if it changes meanwhile, it is read again the next time.
            let mut stamp = cache.and_then(|_| font_cache::stamp(&p));
            let found = known.remove(path).filter(|k| Some(k.0) == stamp).map(|k| k.1).unwrap_or_else(|| {
                let mut v = vec![];
                // A broken font can make the font engine panic: only that one is missed.
                if let Ok(false) = catch_unwind(AssertUnwindSafe(|| read(&p, &mut v))) {
                    stamp = None;
                }
                v
            });
            if let Some(s) = stamp {
                fresh.add(path, s, &found);
            }
            list.extend(found);
        }
        (Fontconfig { list, preferred }, cache.and_then(|_| fresh.end(&old)))
    }
    #[cfg(test)]
    fn from_dirs(c: &[PathBuf], files: Vec<PathBuf>, preferred: &'static [&'static str]) -> Self {
        Self::build(c, files, preferred, None).0
    }
    pub fn families(&self) -> Vec<String> {
        self.list.iter().map(|e| e.family.clone()).collect()
    }
    /// The one that best matches the family (in lowercase), the weight and the slant.
    fn choose(&self, family: &str, weight: i32, italic: bool) -> Option<usize> {
        let note = |e: &Entry| (e.weight - weight).abs() + if e.italic == italic { 0 } else { 1000 };
        self.list
            .iter()
            .enumerate()
            .filter(|(_, e)| e.family.eq_ignore_ascii_case(family) || e.alias.as_deref() == Some(family))
            .min_by_key(|(_, e)| (!e.family.eq_ignore_ascii_case(family), note(e)))
            .map(|(i, _)| i)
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
    /// Those left where they were and only registered.
    pub use crate::font_registry::files;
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
    pub fn files() -> Vec<std::path::PathBuf> {
        vec![]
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
    pub fn files() -> Vec<std::path::PathBuf> {
        vec![]
    }
}
use system::{dirs, files, MONO, PREFERRED, SANS, SERIF};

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
    selected: Option<usize>,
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
            .or((!fc.list.is_empty()).then_some(0));
        Ok(Pattern { selected: e, ..self.clone() })
    }
    pub fn get_string(&self, name: &CStr) -> Result<&str, FontconfigError> {
        (name == FC_FAMILY).then(|| self.selected.map_or(self.family.as_str(), |i| self.fc.list[i].family.as_str())).ok_or(FontconfigError)
    }
    pub fn filename(&self) -> Result<&str, FontconfigError> {
        self.selected.map(|i| self.fc.list[i].path.as_str()).ok_or(FontconfigError)
    }
    pub fn face_index(&self) -> Result<i32, FontconfigError> {
        self.selected.map(|i| self.fc.list[i].index as i32).ok_or(FontconfigError)
    }
    /// All of them, the preferred ones first and, within each family, those with the closest weight.
    pub fn sort_fonts(&mut self, _coverage: UnicodeCoverage) -> Result<FontSet<'a>, FontconfigError> {
        let fc = self.fc;
        let range = |e: &Entry| fc.preferred.iter().position(|f| e.family.eq_ignore_ascii_case(f)).unwrap_or(fc.preferred.len());
        let mut order: Vec<usize> = (0..fc.list.len()).collect();
        order.sort_by_key(|&i| {
            let e = &fc.list[i];
            (range(e), (e.weight - self.weight).abs() + if e.italic { 1000 } else { 0 }, i)
        });
        Ok(FontSet { fc, order })
    }
}

pub struct FontSet<'a> {
    fc: &'a Fontconfig,
    order: Vec<usize>,
}
impl<'a> FontSet<'a> {
    pub fn iter(&self) -> impl Iterator<Item = Pattern<'a>> + '_ {
        let fc = self.fc;
        self.order.iter().map(move |&i| Pattern { fc, family: String::new(), weight: 400, italic: false, selected: Some(i) })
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
        assert!(fc.list.len() >= 8, "{:?}", fc.list);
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
        assert_eq!(v.len(), fc.list.len());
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
            let plain = Fontconfig::from_dirs(std::slice::from_ref(&d), vec![], PREFERRED).list;
            let (f, b) = Fontconfig::build(std::slice::from_ref(&d), vec![], PREFERRED, Some(&cache));
            assert_eq!(f.list, plain);
            assert_eq!(b.is_some(), written);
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
        let (f, b) = Fontconfig::build(std::slice::from_ref(&d), vec![], PREFERRED, Some(&cache));
        assert_eq!(f.list.iter().map(|e| (e.family.as_str(), e.path.as_str())).collect::<Vec<_>>(), [("Noted", here.to_str().unwrap())]);
        // The other one is forgotten.
        assert_eq!(font_cache::parse(&b.unwrap()).unwrap().into_keys().collect::<Vec<_>>(), [here.to_str().unwrap()]);
        // Without a cache nothing is looked up nor written.
        assert!(Fontconfig::build(&[d], vec![], PREFERRED, None).1.is_none());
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
        assert!(fc.list.is_empty());
        // A loose file counts too, and only once.
        let loose = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts/Carlito-Regular.ttf");
        assert_eq!(Fontconfig::from_dirs(&[d.clone()], vec![loose.clone(), loose, d.join("no-existe.ttf")], &[]).list.len(), 1);
        let mut p = Pattern::new(&fc).unwrap();
        p.add_string(FC_FAMILY, c"x").unwrap();
        assert_eq!(p.font_match().unwrap().filename(), Err(FontconfigError));
        assert_eq!(p.sort_fonts(UnicodeCoverage::Trim).unwrap().iter().count(), 0);
        std::fs::remove_dir_all(d).unwrap();
    }
}
