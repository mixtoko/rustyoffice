//! Automatic hyphenation with the TeX/LibreOffice patterns (`hyph_*.dic`, libhyphen's format),
//! with Liang's algorithm.
//!
//! The patterns are loaded once per language and the hyphenation points of each word are kept,
//! so the line breaker can ask for every word that overflows a line without reading files or
//! repeating work.
use crate::dictionaries;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// Longest word that is hyphenated: longer ones are usually garbage (URLs, codes).
const MAX_WORD: usize = 60;
/// Points kept per process before the cache is emptied.
const MAX_CACHE: usize = 100_000;

/// The patterns of one language.
pub struct Hyphenator {
    /// Letters of the pattern (with `.` for the word edges) and the value between each two.
    patterns: HashMap<Box<str>, Box<[u8]>>,
    /// Longest pattern, in characters.
    longest: usize,
    /// Fewest letters left before and after a hyphen.
    pub left_min: usize,
    pub right_min: usize,
}

impl Hyphenator {
    pub fn load(p: &Path) -> Result<Hyphenator, String> {
        Self::parse(dictionaries::read(p)?)
    }
    /// Reads a `hyph_*.dic`: the encoding on the first line, then options and patterns.
    pub fn parse(b: Vec<u8>) -> Result<Hyphenator, String> {
        let first = b.split(|c| *c == b'\n').next().map(|l| String::from_utf8_lossy(l).trim().to_string()).unwrap_or_default();
        let text = dictionaries::decode(b, &first);
        let mut h = Hyphenator { patterns: HashMap::new(), longest: 0, left_min: 2, right_min: 2 };
        // Two levels (compound words first): only the second, the ordinary one, is used.
        let levels: Vec<&str> = text.split("\nNEXTLEVEL").collect();
        let body = levels.last().copied().unwrap_or("");
        for line in text.lines().chain(body.lines()).take(1_000_000) {
            let l = line.trim();
            let mut parts = l.split_whitespace();
            match parts.next() {
                Some("LEFTHYPHENMIN") => h.left_min = parts.next().and_then(|x| x.parse().ok()).unwrap_or(2).clamp(1, 10),
                Some("RIGHTHYPHENMIN") => h.right_min = parts.next().and_then(|x| x.parse().ok()).unwrap_or(2).clamp(1, 10),
                _ => {}
            }
        }
        for line in body.lines().skip(if levels.len() > 1 { 0 } else { 1 }).take(1_000_000) {
            let l = line.trim();
            if l.is_empty() || l.starts_with(['%', '#']) || l.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && l.split_whitespace().count() > 1 {
                continue;
            }
            // Non-standard patterns (`c1k/k=k,1,2`) keep only their standard part.
            let l = l.split('/').next().unwrap_or("");
            let l = l.split_whitespace().next().unwrap_or("");
            if l.is_empty() || l.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) && l.chars().any(|c| c.is_ascii_uppercase()) {
                continue;
            }
            let mut letters = String::new();
            let mut values: Vec<u8> = vec![0];
            for c in l.chars() {
                if let Some(d) = c.to_digit(10) {
                    *values.last_mut().expect("never empty") = d as u8;
                } else {
                    letters.extend(c.to_lowercase());
                    values.push(0);
                }
            }
            let n = letters.chars().count();
            if n == 0 || n > 40 || values.len() != n + 1 {
                continue;
            }
            h.longest = h.longest.max(n);
            h.patterns.insert(letters.into(), values.into());
        }
        if h.patterns.is_empty() {
            return Err("no hay patrones de separación".into());
        }
        Ok(h)
    }

    /// Byte positions in `word` where it may be split with a hyphen. Only the letters count:
    /// punctuation around the word is left out, and words with digits are not split.
    pub fn points(&self, word: &str) -> Vec<usize> {
        // The letters of the word, without what surrounds them.
        let start = word.find(char::is_alphabetic).unwrap_or(word.len());
        let end = word.rfind(char::is_alphabetic).map_or(start, |i| i + word[i..].chars().next().map_or(1, char::len_utf8));
        let core = &word[start..end];
        let chars: Vec<(usize, char)> = core.char_indices().collect();
        let n = chars.len();
        if n < self.left_min + self.right_min || n > MAX_WORD || !chars.iter().all(|(_, c)| c.is_alphabetic() || matches!(c, '\'' | '’')) {
            return vec![];
        }
        // `.palabra.` in lower case, one char for each char of the word.
        let mut dotted = String::with_capacity(core.len() + 2);
        dotted.push('.');
        for (_, c) in &chars {
            let mut l = c.to_lowercase();
            match (l.next(), l.next()) {
                (Some(x), None) => dotted.push(x),
                _ => dotted.push(*c),
            }
        }
        dotted.push('.');
        let bounds: Vec<usize> = dotted.char_indices().map(|x| x.0).chain(std::iter::once(dotted.len())).collect();
        let m = bounds.len() - 1;
        let mut levels = vec![0u8; m + 1];
        for i in 0..m {
            for len in 1..=self.longest.min(m - i) {
                if let Some(v) = self.patterns.get(&dotted[bounds[i]..bounds[i + len]]) {
                    for (k, x) in v.iter().enumerate() {
                        let l = &mut levels[i + k];
                        *l = (*l).max(*x);
                    }
                }
            }
        }
        // Between letters j-1 and j of the word: before char j+1 of the dotted word.
        (self.left_min.max(1)..=n.saturating_sub(self.right_min.max(1)))
            .filter(|j| levels[j + 1] % 2 == 1)
            .map(|j| start + chars[j].0)
            .collect()
    }
}

/// The language used when the text does not say its own (`es-ES`); the application sets the one
/// in its preferences. Without it, the system's.
static DEFAULT: RwLock<Option<Arc<str>>> = RwLock::new(None);
pub fn set_default_language(code: &str) {
    *DEFAULT.write().unwrap_or_else(|e| e.into_inner()) = Some(code.into());
}
pub fn default_language() -> Arc<str> {
    if let Some(s) = DEFAULT.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return s;
    }
    let l = std::env::var("LC_ALL").ok().filter(|s| !s.is_empty()).or_else(|| std::env::var("LANG").ok()).unwrap_or_default();
    let l = l.split(['.', '@']).next().unwrap_or("").to_string();
    if l.is_empty() || l == "C" || l == "POSIX" { "es-ES".into() } else { l.into() }
}

type Points = Arc<[u16]>;
struct Cache {
    /// Patterns per language; `None` when there are none installed (asked only once).
    languages: HashMap<String, Option<Arc<Hyphenator>>>,
    /// Points per language and word.
    words: HashMap<(Arc<str>, Box<str>), Points>,
}
fn cache() -> &'static Mutex<Cache> {
    static C: OnceLock<Mutex<Cache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(Cache { languages: HashMap::new(), words: HashMap::new() }))
}

/// Patterns for a language, loaded the first time they are asked for.
pub fn for_language(language: &str) -> Option<Arc<Hyphenator>> {
    let key = crate::normalizar(language);
    {
        let c = cache().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(h) = c.languages.get(&key) {
            return h.clone();
        }
    }
    // Read outside the lock: another thread may be laying out meanwhile.
    let h = dictionaries::find("hyph_", &key, ".dic").iter().find_map(|p| Hyphenator::load(p).ok()).map(Arc::new);
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    c.languages.entry(key).or_insert(h).clone()
}

/// Where `word` may be split, in bytes, for a language code (`es-ES`). Nothing if there are no
/// patterns for it. Cached: a word is worked out only once.
pub fn hyphenate(language: &str, word: &str) -> Points {
    let empty: Points = Arc::from(Vec::new());
    if word.len() > MAX_WORD * 4 || word.len() < 4 {
        return empty;
    }
    let lang: Arc<str> = language.into();
    let key = (lang, Box::<str>::from(word));
    if let Some(p) = cache().lock().unwrap_or_else(|e| e.into_inner()).words.get(&key) {
        return p.clone();
    }
    let Some(h) = for_language(language) else { return empty };
    let p: Points = h.points(word).into_iter().filter_map(|x| u16::try_from(x).ok()).collect::<Vec<_>>().into();
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    if c.words.len() > MAX_CACHE {
        c.words.clear();
    }
    c.words.insert(key, p.clone());
    p
}

/// Uses these patterns for a language, as if they had been found installed (tests, and patterns
/// that come with a document).
pub fn install(language: &str, h: Hyphenator) {
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    c.languages.insert(crate::normalizar(language), Some(Arc::new(h)));
    c.words.retain(|k, _| crate::normalizar(&k.0) != crate::normalizar(language));
}

/// Forgets the loaded patterns, so newly installed ones are found.
pub fn forget() {
    let mut c = cache().lock().unwrap_or_else(|e| e.into_inner());
    c.languages.clear();
    c.words.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patterns() -> Hyphenator {
        // A few Spanish-like patterns: split before a consonant followed by a vowel.
        let text = "UTF-8\nLEFTHYPHENMIN 2\nRIGHTHYPHENMIN 2\n% comment\n1ba\n1be\n1bi\n1bo\n1bu\n1la\n1le\n1li\n1lo\n1lu\n1pa\n1pe\n1ra\n1ta\n1ca\n1ci\n1co\n1ma\n1na\n1ne\n1bra\nb2r\n1sí\n";
        Hyphenator::parse(text.as_bytes().to_vec()).unwrap()
    }
    fn split(h: &Hyphenator, w: &str) -> String {
        let mut s = w.to_string();
        for p in h.points(w).into_iter().rev() {
            s.insert(p, '-');
        }
        s
    }

    #[test]
    fn liang_points() {
        let h = patterns();
        assert_eq!(split(&h, "palabra"), "pa-la-bra");
        assert_eq!(split(&h, "Palabra"), "Pa-la-bra");
        // Punctuation around the word is not counted, and the minimums apply.
        assert_eq!(split(&h, "(palabra),"), "(pa-la-bra),");
        assert_eq!(split(&h, "pala"), "pa-la");
        assert_eq!(split(&h, "ala"), "ala");
        // Accented letters are letters too; digits stop it.
        assert_eq!(split(&h, "camisín"), "cami-sín");
        assert!(h.points("abc123def").is_empty());
    }

    #[test]
    fn left_and_right_minimums() {
        let h = Hyphenator::parse(b"UTF-8\nLEFTHYPHENMIN 3\nRIGHTHYPHENMIN 3\n1la\n1bra\n".to_vec()).unwrap();
        assert_eq!(split(&h, "palabra"), "pala-bra");
    }

    #[test]
    fn latin1_and_second_level() {
        let mut b = b"ISO8859-1\n1n\xe1\nNEXTLEVEL\n1ta\n".to_vec();
        let h = Hyphenator::parse(std::mem::take(&mut b)).unwrap();
        // Only the second level counts.
        assert_eq!(split(&h, "patata"), "pa-ta-ta");
        assert_eq!(split(&h, "can\u{e1}n"), "can\u{e1}n");
        assert!(Hyphenator::parse(b"UTF-8\n% nothing\n".to_vec()).is_err());
    }

    #[test]
    fn found_in_folders_and_cached() {
        let dir = std::env::temp_dir().join(format!("hyph-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("hyph_xx_YY.dic"), "UTF-8\n1ta\n").unwrap();
        std::fs::write(dir.join("th_xx_YY_v2.idx"), "UTF-8\n").unwrap();
        std::fs::write(dir.join("hyph_xx.dic"), "UTF-8\n1pa\n").unwrap();
        std::fs::write(dir.join("hyph_xx_ZZ.dic"), "UTF-8\n1pa\n").unwrap();
        let found = crate::dictionaries::find_in(std::slice::from_ref(&dir), "hyph_", "xx-yy", ".dic");
        let names: Vec<String> = found.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["hyph_xx_YY.dic", "hyph_xx.dic", "hyph_xx_ZZ.dic"]);
        let th = crate::dictionaries::find_in(std::slice::from_ref(&dir), "th_", "xx_YY", ".idx");
        assert_eq!(th.len(), 1);
        let h = Hyphenator::load(&dir.join("hyph_xx_YY.dic")).unwrap();
        assert_eq!(split(&h, "patata"), "pa-ta-ta");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(hyphenate("zz-ZZ", "patata").is_empty());
        install("qq-QQ", h);
        assert_eq!(&*hyphenate("qq-QQ", "patata"), &[2, 4]);
    }
}
