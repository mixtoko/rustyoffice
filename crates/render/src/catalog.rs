//! System fonts on Windows and macOS, where there is no fontconfig.
//! It mimics the little of fontconfig that `fonts.rs` uses (finding a family and sorting
//! the rest) so that nothing changes there. The catalogue is built once, the first time a
//! font that is not bundled is needed, reading only the name table of each file.
// On Linux it is only compiled for its tests: not everything is used there.
#![cfg_attr(all(test, unix, not(target_os = "macos")), allow(dead_code))]
use std::ffi::CStr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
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
const MAX: usize = 20_000;
/// With fewer files than this, starting threads is not worth it.
const FEW: usize = 16;

#[derive(Debug, PartialEq)]
struct Entry {
    family: String,
    /// Another name of the same family (the typographic one), in lowercase.
    alias: Option<String>,
    path: String,
    index: u32,
    weight: i32,
    italic: bool,
}

#[derive(Debug)]
pub struct Fontconfig {
    list: Vec<Entry>,
    /// Families tried first, in order: the usual one and those that cover the most scripts.
    preferred: &'static [&'static str],
}

impl Fontconfig {
    pub fn new() -> Option<Self> {
        let f = Self::from_dirs(&dirs(), files(), PREFERRED);
        (!f.list.is_empty()).then_some(f)
    }
    /// `files`: loose ones, besides those in the folders.
    fn from_dirs(c: &[PathBuf], mut files: Vec<PathBuf>, preferred: &'static [&'static str]) -> Self {
        for d in c {
            walk(d, 0, &mut files);
        }
        files.sort_unstable();
        files.dedup();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
        Fontconfig { list: read_all(&files, threads), preferred }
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

/// The fonts of all the files, in the order of the files. The first time after the computer
/// starts most of the time is spent waiting for the disk, so several are read at once.
fn read_all(files: &[PathBuf], threads: usize) -> Vec<Entry> {
    // One by one: a few files are a hundred times larger than the rest.
    let next = AtomicUsize::new(0);
    let work = || {
        let mut v = vec![];
        while let Some((i, p)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, files.get(i)?))) {
            let mut list = vec![];
            // A broken font can make the font engine panic: only that one is missed.
            let _ = catch_unwind(AssertUnwindSafe(|| read(p, &mut list)));
            v.push((i, list));
        }
        v
    };
    let mut v = std::thread::scope(|s| {
        let others = if files.len() < FEW { 0 } else { threads.saturating_sub(1) };
        // Without threads to spare, this one reads them all.
        let others: Vec<_> = (0..others).map_while(|_| std::thread::Builder::new().spawn_scoped(s, work).ok()).collect();
        let mut v = work();
        v.extend(others.into_iter().flat_map(|t| t.join().unwrap_or_default()));
        v
    });
    v.sort_unstable_by_key(|x| x.0);
    v.into_iter().flat_map(|x| x.1).collect()
}

fn read(p: &Path, list: &mut Vec<Entry>) {
    let Some(path) = p.to_str() else { return };
    let Ok(f) = std::fs::File::open(p) else { return };
    // SAFETY: installed fonts, opened read-only and only while the names are read.
    let Ok(m) = (unsafe { memmap2::Mmap::map(&f) }) else { return };
    let Some(data) = FontDataRef::new(&m) else { return };
    for (index, f) in data.fonts().enumerate().take(256) {
        let s = f.localized_strings();
        let name = |id| s.find_by_id(id, Some("en")).or_else(|| s.find_by_id(id, None)).map(|x| x.to_string()).filter(|x| !x.trim().is_empty());
        let Some(family) = name(StringId::Family) else { continue };
        let alias = name(StringId::TypographicFamily).map(|a| a.to_lowercase()).filter(|a| *a != family.to_lowercase());
        let a = f.attributes();
        list.push(Entry { family, alias, path: path.into(), index: index as u32, weight: a.weight().0 as i32, italic: a.style() != swash::Style::Normal });
    }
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
    fn the_same_with_threads() {
        let d = testdir::TempDir::new("font-threads");
        let _ = std::fs::remove_dir_all(&*d);
        std::fs::create_dir_all(&*d).unwrap();
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        let mut own: Vec<_> = std::fs::read_dir(fonts).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "ttf")).collect();
        own.sort();
        let (panics, junk) = (d.join("panics.ttf"), d.join("junk.ttf"));
        std::fs::write(&panics, broken_name()).unwrap();
        std::fs::write(&junk, b"not a font").unwrap();
        assert!(catch_unwind(|| read(&panics, &mut vec![])).is_err(), "no longer breaks it: another one is needed here");
        // The bad ones in the middle, also one that cannot be opened.
        let mut files = vec![];
        for _ in 0..6 {
            files.extend(own.iter().cloned());
            files.extend([panics.clone(), junk.clone(), d.join("not-there.ttf")]);
        }
        let mut plain = vec![];
        for _ in 0..6 {
            own.iter().for_each(|p| read(p, &mut plain));
        }
        assert!(plain.len() >= 6 * 8 && files.len() > FEW);
        for threads in [0, 1, 2, 3, 8, 100] {
            assert!(read_all(&files, threads) == plain, "with {threads}");
        }
        assert!(read_all(&files[..FEW - 1], 8) == plain[..FEW - 1 - 3]);
        assert!(read_all(&[], 8).is_empty());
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
