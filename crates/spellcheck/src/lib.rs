//! Spell checker with the Hunspell dictionaries installed on the system or by the user, or the
//! operating system's own checker (Windows, macOS). The Hunspell engine is `spellbook`; this
//! crate finds the dictionaries, converts them to UTF-8, splits texts into words, stores the
//! personal dictionary and installs dictionaries from LibreOffice's repository.
pub mod autocorrect;
pub mod dictionaries;
pub mod hyphen;
pub mod install;
pub mod system;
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

/// The folders tests give instead of the real ones, if any.
pub(crate) fn test_folders() -> Option<std::ffi::OsString> {
    std::env::var_os("RUSTYOFFICE_DICTIONARIES").or_else(|| std::env::var_os("OFICINA_DICCIONARIOS"))
}

/// Folders to look for dictionaries in, in order of preference: the ones the user installed
/// from the dictionaries manager first.
pub fn dirs() -> Vec<PathBuf> {
    // For tests: only the given folders.
    if let Some(v) = test_folders() {
        return std::env::split_paths(&v).collect();
    }
    let mut v = dictionaries::user_dirs();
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
        d.sort_unstable();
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

/// Languages that can be checked (`es_ES`, `en_US`…): installed dictionaries and the system
/// checker's languages, without duplicates and sorted.
pub fn available() -> Vec<String> {
    let mut v = hunspell_available();
    v.extend(system::languages().iter().map(|t| normalize(t)));
    v.sort_unstable();
    v.dedup();
    v
}
/// Installed Hunspell dictionaries only.
pub fn hunspell_available() -> Vec<String> {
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
    v.sort_unstable();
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

/// Where the spelling of a language comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A Hunspell pair: `.aff` and `.dic`.
    Files(PathBuf, PathBuf),
    /// The operating system's checker, with its name for the language.
    System(String),
}
impl Source {
    /// Short name that identifies it (`es_ES`, `system:es-ES`), for `Dictionary::load`.
    pub fn key(&self) -> String {
        match self {
            Source::Files(a, _) => dict_name(a),
            Source::System(t) => format!("{SYSTEM_PREFIX}{t}"),
        }
    }
}
const SYSTEM_PREFIX: &str = "system:";

/// The checker for a language: a dictionary the user installed, else the system's checker,
/// else any other Hunspell dictionary on the machine.
pub fn resolve(lang: &str) -> Option<Source> {
    let user = dictionaries::user_dirs();
    if !user.is_empty() {
        if let Some((a, d)) = find_in(&user, lang) {
            return Some(Source::Files(a, d));
        }
    }
    if let Some(t) = system::best(lang) {
        return Some(Source::System(t));
    }
    find(lang).map(|(a, d)| Source::Files(a, d))
}
/// `find` limited to some folders.
fn find_in(folders: &[PathBuf], lang: &str) -> Option<(PathBuf, PathBuf)> {
    let n = normalize(lang);
    let language = n.split('_').next().unwrap_or("").to_string();
    if language.is_empty() || !language.chars().all(|c| c.is_ascii_alphabetic()) || n.len() > 20 {
        return None;
    }
    let pair = |c: &Path, name: &str| {
        let (d, a) = (c.join(format!("{name}.dic")), c.join(format!("{name}.aff")));
        (d.is_file() && a.is_file()).then_some((a, d))
    };
    if let Some(r) = folders.iter().find_map(|c| pair(c, &n)) {
        return Some(r);
    }
    let primary = format!("{language}_{}", language.to_ascii_uppercase());
    if let Some(r) = folders.iter().find_map(|c| pair(c, &primary)) {
        return Some(r);
    }
    let mut names: Vec<String> = folders
        .iter()
        .filter_map(|c| std::fs::read_dir(c).ok())
        .flatten()
        .flatten()
        .filter_map(|e| e.path().file_name()?.to_str()?.strip_suffix(".dic").map(str::to_string))
        .filter(|x| x.split('_').next() == Some(&language))
        .collect();
    names.sort_unstable();
    names.iter().find_map(|name| folders.iter().find_map(|c| pair(c, name)))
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

enum Engine {
    Hunspell(spellbook::Dictionary),
    System(system::Checker),
}

pub struct Dictionary {
    engine: Engine,
    /// File name, such as `es_ES`, or `system:` and the system's name for the language.
    pub name: String,
}

impl Dictionary {
    /// Reads the dictionary of a language, or of a `Source::key`. It takes a few milliseconds:
    /// better on another thread.
    pub fn load(lang: &str) -> Result<Dictionary, String> {
        if let Some(t) = lang.strip_prefix(SYSTEM_PREFIX) {
            return Self::system(t);
        }
        let (a, d) = find(lang).ok_or_else(|| format!("no hay diccionario para {lang}"))?;
        Self::from_files(&a, &d)
    }
    /// The system's checker for one of its languages.
    pub fn system(tag: &str) -> Result<Dictionary, String> {
        Ok(Dictionary { engine: Engine::System(system::Checker::open(tag)?), name: format!("{SYSTEM_PREFIX}{tag}") })
    }
    /// Any checker behind the same interface (tests, other engines).
    pub fn from_checker(c: system::Checker, name: &str) -> Dictionary {
        Dictionary { engine: Engine::System(c), name: name.to_string() }
    }
    /// The system checker, whose answers come later (see `SpellChecker::check`).
    pub fn checker(&self) -> Option<&system::Checker> {
        match &self.engine {
            Engine::System(c) => Some(c),
            Engine::Hunspell(_) => None,
        }
    }
    /// It may only be asked from the thread that loaded it (macOS: the main thread).
    pub fn inline_only(&self) -> bool {
        self.checker().is_some_and(|c| c.inline_only())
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
        Ok(Dictionary { engine: Engine::Hunspell(dict), name })
    }
    pub fn from_strs(aff: &str, dict: &str) -> Result<Dictionary, String> {
        let dict = spellbook::Dictionary::new(aff, dict).map_err(|e| format!("diccionario dañado: {e}"))?;
        Ok(Dictionary { engine: Engine::Hunspell(dict), name: String::new() })
    }
    /// The word is spelled correctly. Also tries with the straight apostrophe. With the system
    /// checker it waits for the answer.
    pub fn is_correct(&self, w: &str) -> bool {
        let dict = match &self.engine {
            Engine::Hunspell(d) => d,
            Engine::System(c) => return !c.check_now(&[w]).first().copied().unwrap_or(false),
        };
        let clean = clear(w);
        let w = clean.as_str();
        if dict.check(w) {
            return true;
        }
        w.contains('’') && dict.check(&w.replace('’', "'"))
    }
    /// Up to `max` suggestions. The fast ones first; the similarity ones (slow) only if there are none.
    pub fn suggestions(&self, w: &str, max: usize) -> Vec<String> {
        let clean = clear(w);
        let w = clean.as_str();
        if w.len() > MAX_WORD {
            return vec![];
        }
        let dict = match &self.engine {
            Engine::Hunspell(d) => d,
            Engine::System(c) => {
                let mut v = c.suggest(w, max + 1);
                v.retain(|s| s != w);
                v.truncate(max);
                return v;
            }
        };
        let mut v = vec![];
        dict.suggester().with_ngram_suggestions(false).suggest(w, &mut v);
        if v.is_empty() && w.contains('’') {
            dict.suggester().with_ngram_suggestions(false).suggest(&w.replace('’', "'"), &mut v);
        }
        if v.is_empty() {
            dict.suggest(w, &mut v);
        }
        let mut views = std::collections::HashSet::new();
        v.retain(|s| s != w && views.insert(s.clone()));
        // The list is cut short: what sounds the same goes first, then the key beside. Hunspell
        // tries the neighbouring keys first too.
        let sound = sounds(w);
        v.sort_by_cached_key(|s| if sounds(s) == sound { 0 } else if key_beside(w, s) { 1 } else { 2 });
        v.truncate(max);
        v
    }
}

/// A word as it roughly sounds: without accents, silent `h`, or the letters often mistaken for each
/// other (b and v, g and j, c, s and z, ll and y). Only used to order suggestions.
fn sounds(w: &str) -> String {
    let v: Vec<char> = w.to_lowercase().chars().map(|c| match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        c => c,
    }).collect();
    let mut o = String::with_capacity(w.len());
    let mut i = 0;
    while i < v.len() {
        let soft = matches!(v.get(i + 1), Some('e' | 'i'));
        match v[i] {
            'h' => {}
            'v' => o.push('b'),
            'z' | 'ç' => o.push('s'),
            'c' if soft => o.push('s'),
            'g' if soft => o.push('j'),
            'l' if v.get(i + 1) == Some(&'l') => {
                o.push('y');
                i += 1;
            }
            c => o.push(c),
        }
        i += 1;
    }
    o
}
/// One letter changed for the one on the key beside it.
fn key_beside(a: &str, b: &str) -> bool {
    const ROWS: [&str; 3] = ["qwertyuiop", "asdfghjklñ", "zxcvbnm"];
    if a.chars().count() != b.chars().count() {
        return false;
    }
    let mut other = a.chars().zip(b.chars()).filter(|(x, y)| x != y);
    let (Some((x, y)), None) = (other.next(), other.next()) else { return false };
    ROWS.iter().any(|r| {
        let at = |c: char| r.chars().position(|k| c.to_lowercase().eq([k]));
        at(x).zip(at(y)).is_some_and(|(i, j)| i.abs_diff(j) == 1)
    })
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
    /// Words given to the system checker that have no answer yet.
    asked: std::collections::HashSet<Box<str>, FastBuildHasher>,
}
impl SpellChecker {
    pub fn new(dict: std::sync::Arc<Dictionary>) -> SpellChecker {
        SpellChecker { dict, views: HashMap::default(), asked: Default::default() }
    }
    /// Whether the word is right, if known now. With the system checker an unknown word is
    /// queued and `None` returned: its answer arrives through `absorb`, never blocking the caller.
    pub fn check(&mut self, w: &str) -> Option<bool> {
        if let Some(b) = self.views.get(w) {
            return Some(*b);
        }
        let Some(c) = self.dict.checker() else { return Some(self.is_correct(w)) };
        if w.len() > MAX_WORD {
            return Some(true);
        }
        if self.asked.len() < 100_000 && !self.asked.contains(w) {
            self.asked.insert(w.into());
            c.submit(w.into());
        }
        None
    }
    /// Takes the system checker's answers. Returns whether some word turned out wrong.
    pub fn absorb(&mut self) -> bool {
        let Some(c) = self.dict.checker() else { return false };
        let mut out = vec![];
        c.results(&mut out);
        if self.views.len() + out.len() > 200_000 {
            self.views.clear();
        }
        let mut wrong = false;
        for (w, bad) in out {
            self.asked.remove(&w);
            wrong |= bad;
            self.views.insert(w, !bad);
        }
        wrong
    }
    /// Some word is waiting for the system checker.
    pub fn waiting(&self) -> bool {
        !self.asked.is_empty()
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
