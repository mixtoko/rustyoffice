//! Spell checker with the Hunspell dictionaries installed on the system.
//! The engine is `spellbook`; this crate finds the dictionaries, converts them to UTF-8,
//! splits texts into words and stores the personal dictionary.
pub mod autocorrect;
pub mod dictionaries;
pub mod hyphen;
pub mod thesaurus;
mod words;
mod personal;

pub use words::{words, revisable};
pub use personal::Personal;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The largest size accepted when reading a dictionary.
const MAX_FILE: u64 = 64 << 20;
/// Longer words are not checked: they are usually garbage and suggestions would be slow.
pub const MAX_WORD: usize = 80;

/// Folders to look for dictionaries in, in order of preference.
pub fn dirs() -> Vec<PathBuf> {
    // For tests: only the given folders.
    if let Some(v) = std::env::var_os("RUSTYOFFICE_DICTIONARIES").or_else(|| std::env::var_os("OFICINA_DICCIONARIOS")) {
        return std::env::split_paths(&v).collect();
    }
    let mut v = vec![];
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    if let Some(d) = data.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))) {
        v.push(d.join("hunspell"));
    }
    v.extend(["/usr/share/hunspell", "/usr/share/myspell/dicts", "/usr/share/myspell", "/usr/local/share/hunspell"].map(PathBuf::from));
    v.extend(from_libreoffice());
    v
}

/// Windows and macOS have no system dictionaries: LibreOffice's are used, if it is installed
/// (one `dict-xx` folder per language), and on macOS also ~/Library/Spelling.
fn from_libreoffice() -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(d) = std::env::var_os(var).map(PathBuf::from) {
                let d = if var == "LOCALAPPDATA" { d.join("Programs") } else { d };
                bases.push(d.join("LibreOffice").join("share").join("extensions"));
            }
        }
    } else if cfg!(target_os = "macos") {
        bases.push("/Applications/LibreOffice.app/Contents/Resources/extensions".into());
    }
    let mut v: Vec<PathBuf> = vec![];
    if cfg!(target_os = "macos") {
        v.extend(std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Spelling")));
    }
    for b in bases {
        let Ok(l) = std::fs::read_dir(&b) else { continue };
        let mut d: Vec<PathBuf> = l.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("dict-"))).collect();
        d.sort();
        v.extend(d);
    }
    v
}

/// `es-ES`, `es_es` or `ES-es` become `es_ES`.
pub fn normalize(lang: &str) -> String {
    let mut p = lang.trim().split(['-', '_']);
    let a = p.next().unwrap_or("").to_ascii_lowercase();
    match p.next() {
        Some(b) if !b.is_empty() => format!("{a}_{}", b.to_ascii_uppercase()),
        _ => a,
    }
}

/// Installed dictionaries (`es_ES`, `en_US`…), without duplicates and sorted.
pub fn available() -> Vec<String> {
    let mut v: Vec<String> = dirs()
        .iter()
        .filter_map(|c| std::fs::read_dir(c).ok())
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let n = p.file_name()?.to_str()?.strip_suffix(".dic")?.to_string();
            // Hyphenation dictionaries (hyph_*) and thesauri are not for spelling.
            (p.with_extension("aff").is_file() && !n.starts_with("hyph") && !n.starts_with("th_")).then_some(n)
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// `.aff` and `.dict` files for a language: the exact one or, failing that, another variant of
/// the same language (`es_ES` works for `es_MX`).
pub fn find(lang: &str) -> Option<(PathBuf, PathBuf)> {
    let n = normalize(lang);
    let language = n.split('_').next().unwrap_or("").to_string();
    if language.is_empty() || !language.chars().all(|c| c.is_ascii_alphabetic()) || n.len() > 20 {
        return None;
    }
    let para = |c: &Path, name: &str| {
        let d = c.join(format!("{name}.dic"));
        let a = c.join(format!("{name}.aff"));
        (d.is_file() && a.is_file()).then_some((a, d))
    };
    let cs = dirs();
    if let Some(r) = cs.iter().find_map(|c| para(c, &n)) {
        return Some(r);
    }
    // The "main" variant first: es_ES, ca_ES, de_DE, fr_FR; then any.
    let all_items = available();
    let primary = format!("{language}_{}", language.to_ascii_uppercase());
    let candidates = std::iter::once(primary.clone()).chain(all_items.into_iter().filter(|x| x.split('_').next() == Some(&language) && *x != primary));
    for name in candidates {
        if let Some(r) = cs.iter().find_map(|c| para(c, &name)) {
            return Some(r);
        }
    }
    None
}

/// Converts to UTF-8 according to the `SET` line of the `.aff`.
fn text(b: Vec<u8>, encoding: &str) -> Result<String, String> {
    let c = encoding.to_ascii_uppercase().replace('_', "-");
    match c.as_str() {
        "" | "UTF-8" | "UTF8" => Ok(String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())),
        "ISO8859-1" | "ISO-8859-1" | "LATIN1" => Ok(b.iter().map(|&x| x as char).collect()),
        "ISO8859-15" | "ISO-8859-15" | "LATIN9" => Ok(b
            .iter()
            .map(|&x| match x {
                0xA4 => '€',
                0xA6 => 'Š',
                0xA8 => 'š',
                0xB4 => 'Ž',
                0xB8 => 'ž',
                0xBC => 'Œ',
                0xBD => 'œ',
                0xBE => 'Ÿ',
                _ => x as char,
            })
            .collect()),
        _ => Err(format!("codificación {encoding} no admitida")),
    }
}

fn strip_bom(mut b: Vec<u8>) -> Vec<u8> {
    if b.starts_with(b"\xEF\xBB\xBF") {
        b.drain(..3);
    }
    b
}

fn read(p: &Path) -> Result<Vec<u8>, String> {
    let m = std::fs::metadata(p).map_err(|e| e.to_string())?;
    if m.len() > MAX_FILE {
        return Err("diccionario demasiado grande".into());
    }
    std::fs::read(p).map_err(|e| e.to_string())
}

pub struct Dictionary {
    dict: spellbook::Dictionary,
    /// File name, such as `es_ES`.
    pub name: String,
}

impl Dictionary {
    /// Reads the dictionary of a language. It takes a few milliseconds: better on another thread.
    pub fn load(lang: &str) -> Result<Dictionary, String> {
        let (a, d) = find(lang).ok_or_else(|| format!("no hay diccionario para {lang}"))?;
        Self::from_files(&a, &d)
    }
    pub fn from_files(aff: &Path, dict: &Path) -> Result<Dictionary, String> {
        let a = strip_bom(read(aff)?);
        let set = a
            .split(|&c| c == b'\n')
            .find_map(|l| l.strip_prefix(b"SET").filter(|r| r.first().is_some_and(u8::is_ascii_whitespace)))
            .map(|r| String::from_utf8_lossy(r).trim().to_string())
            .unwrap_or_default();
        let a = text(a, &set)?;
        let d = text(strip_bom(read(dict)?), &set)?;
        let dict = spellbook::Dictionary::new(&a, &d).map_err(|e| format!("diccionario dañado: {e}"))?;
        let name = dict_name(aff);
        Ok(Dictionary { dict, name })
    }
    pub fn from_strs(aff: &str, dict: &str) -> Result<Dictionary, String> {
        let dict = spellbook::Dictionary::new(aff, dict).map_err(|e| format!("diccionario dañado: {e}"))?;
        Ok(Dictionary { dict, name: String::new() })
    }
    /// The word is spelled correctly. Also tries with the straight apostrophe.
    pub fn is_correct(&self, w: &str) -> bool {
        let clean = clear(w);
        let w = clean.as_str();
        if self.dict.check(w) {
            return true;
        }
        w.contains('’') && self.dict.check(&w.replace('’', "'"))
    }
    /// Up to `max` suggestions. The fast ones first; the similarity ones (slow) only if there are none.
    pub fn suggestions(&self, w: &str, max: usize) -> Vec<String> {
        let clean = clear(w);
        let w = clean.as_str();
        if w.len() > MAX_WORD {
            return vec![];
        }
        let mut v = vec![];
        self.dict.suggester().with_ngram_suggestions(false).suggest(w, &mut v);
        if v.is_empty() && w.contains('’') {
            self.dict.suggester().with_ngram_suggestions(false).suggest(&w.replace('’', "'"), &mut v);
        }
        if v.is_empty() {
            self.dict.suggest(w, &mut v);
        }
        let mut views = std::collections::HashSet::new();
        v.retain(|s| s != w && views.insert(s.clone()));
        v.truncate(max);
        v
    }
}

fn dict_name(aff: &Path) -> String {
    aff.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Removes soft hyphens and invisible joiners, which do not change the word.
fn clear(w: &str) -> String {
    w.chars().filter(|c| !matches!(c, '\u{ad}' | '\u{200d}' | '\u{2060}')).map(|c| if c == '\u{2011}' { '-' } else { c }).collect()
}

/// Fast hash for short keys (FxHash's): the cache is queried for every word that is drawn
/// and SipHash would cost more than everything else.
#[derive(Default, Clone, Copy)]
pub struct FastHasher(u64);
impl std::hash::Hasher for FastHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, b: &[u8]) {
        let mut c = b.chunks_exact(8);
        for x in &mut c {
            self.write_u64(u64::from_le_bytes(x.try_into().unwrap_or_default()));
        }
        for x in c.remainder() {
            self.write_u64(*x as u64);
        }
    }
    fn write_u64(&mut self, x: u64) {
        self.0 = (self.0.rotate_left(5) ^ x).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
    fn write_u8(&mut self, x: u8) {
        self.write_u64(x as u64)
    }
}
type FastBuildHasher = std::hash::BuildHasherDefault<FastHasher>;

/// Dictionary with a cache of what was already checked: each word is looked up only once.
pub struct SpellChecker {
    pub dict: std::sync::Arc<Dictionary>,
    views: HashMap<Box<str>, bool, FastBuildHasher>,
}
impl SpellChecker {
    pub fn new(dict: std::sync::Arc<Dictionary>) -> SpellChecker {
        SpellChecker { dict, views: HashMap::default() }
    }
    pub fn is_correct(&mut self, w: &str) -> bool {
        if let Some(b) = self.views.get(w) {
            return *b;
        }
        // So that it does not grow without end with huge documents.
        if self.views.len() > 200_000 {
            self.views.clear();
        }
        let b = self.dict.is_correct(w);
        self.views.insert(w.into(), b);
        b
    }
}

#[cfg(test)]
mod tests;
