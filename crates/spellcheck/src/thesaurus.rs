//! Thesaurus with MyThes files (`th_es_ES_v2.idx` and `.dat`), the ones LibreOffice uses.
//!
//! The index is read once per language, when the thesaurus is first opened, and kept as it is with
//! where each line starts; each lookup then reads only its entry from the data file.
use ooxml::light_sort::LightSort;
use crate::dictionaries;
use std::collections::HashMap;
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// One sense of a word: its part of speech (`(noun)`, may be empty) and its synonyms.
#[derive(Clone, Debug, PartialEq)]
pub struct Meaning {
    pub kind: String,
    pub synonyms: Vec<String>,
}

pub struct Thesaurus {
    encoding: String,
    /// The index file, `word|offset` in each line.
    index: String,
    /// Where its lines start, by their words.
    lines: Vec<u32>,
    data: PathBuf,
}

/// Entries read at most, so a broken file cannot fill memory.
const MAX_ENTRIES: usize = 2_000_000;
const MAX_MEANINGS: usize = 60;

/// A line of the index: the word and where its entry is.
fn entry(l: &str) -> Option<(&str, u64)> {
    let (w, o) = l.rsplit_once('|')?;
    Some((w, o.trim().parse().ok()?))
}
fn word_from(index: &str, at: u32) -> &str {
    let l = index[at as usize..].split('\n').next().unwrap_or("");
    l.rsplit_once('|').map_or(l, |x| x.0)
}

impl Thesaurus {
    /// Reads the index of `idx` and keeps the path of `dat`.
    pub fn open(idx: &Path, dat: &Path) -> Result<Thesaurus, String> {
        let b = dictionaries::read(idx)?;
        let first = b.split(|c| *c == b'\n').next().map(|l| String::from_utf8_lossy(l).trim().to_string()).unwrap_or_default();
        let text = dictionaries::decode(b, &first);
        let mut lines = vec![];
        let mut at = 0;
        for l in text.split_inclusive('\n').take(MAX_ENTRIES) {
            if at > 0 && entry(l).is_some() {
                lines.push(at as u32);
            }
            at += l.len();
        }
        if lines.is_empty() {
            return Err("el diccionario de sinónimos está vacío".into());
        }
        // They come sorted, but not always by the bytes that they have here.
        let word = |i: &u32| word_from(&text, *i);
        if !lines.is_sorted_by(|a, b| word(a) <= word(b)) {
            lines.light_sort_by(|a, b| word(a).cmp(word(b)));
        }
        Ok(Thesaurus { encoding: first, index: text, lines, data: dat.to_path_buf() })
    }
    /// Where the entry of that word is in the data.
    fn offset(&self, word: &str) -> Option<u64> {
        let k = self.lines.partition_point(|i| word_from(&self.index, *i) < word);
        let at = *self.lines.get(k)? as usize;
        entry(self.index[at..].split('\n').next()?).filter(|x| x.0 == word).map(|x| x.1)
    }

    /// The meanings of a word: as written, then in lower case.
    pub fn lookup(&self, word: &str) -> Vec<Meaning> {
        let w = word.trim();
        let Some(o) = self.offset(w).or_else(|| self.offset(&w.to_lowercase())) else { return vec![] };
        self.read_entry(o).unwrap_or_default()
    }

    fn read_entry(&self, offset: u64) -> Result<Vec<Meaning>, String> {
        let mut f = std::fs::File::open(&self.data).map_err(|e| e.to_string())?;
        f.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
        let mut r = std::io::BufReader::new(f.take(256 * 1024));
        let mut line = Vec::new();
        let mut next = |r: &mut std::io::BufReader<_>| -> Option<String> {
            line.clear();
            r.read_until(b'\n', &mut line).ok().filter(|n| *n > 0)?;
            Some(dictionaries::decode(line.clone(), &self.encoding).trim_end_matches(['\r', '\n']).to_string())
        };
        let head = next(&mut r).ok_or("entrada vacía")?;
        let n: usize = head.rsplit_once('|').and_then(|x| x.1.trim().parse().ok()).ok_or("entrada no válida")?;
        let mut v = vec![];
        for _ in 0..n.min(MAX_MEANINGS) {
            let Some(l) = next(&mut r) else { break };
            let mut parts = l.split('|');
            let kind = parts.next().unwrap_or("").trim();
            let kind = if kind == "-" { "" } else { kind }.trim_matches(['(', ')']).to_string();
            let synonyms: Vec<String> = parts.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).take(100).collect();
            if !synonyms.is_empty() {
                v.push(Meaning { kind, synonyms });
            }
        }
        Ok(v)
    }
}

fn cache() -> &'static Mutex<HashMap<String, Option<Arc<Thesaurus>>>> {
    static C: OnceLock<Mutex<HashMap<String, Option<Arc<Thesaurus>>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The thesaurus of a language (`es-ES`), read the first time; `None` if none is installed.
pub fn for_language(language: &str) -> Option<Arc<Thesaurus>> {
    let key = crate::normalize(language);
    if let Some(t) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return t.clone();
    }
    let t = dictionaries::find("th_", &key, ".idx").into_iter().find_map(|idx| Thesaurus::open(&idx, &idx.with_extension("dat")).ok()).map(Arc::new);
    cache().lock().unwrap_or_else(|e| e.into_inner()).entry(key).or_insert(t).clone()
}

/// Synonyms of a word in a language, without repeating any, at most `max`; the word itself is
/// left out.
pub fn synonyms(language: &str, word: &str, max: usize) -> Vec<String> {
    let Some(t) = for_language(language) else { return vec![] };
    let mut seen = std::collections::HashSet::new();
    let mut v = vec![];
    for m in t.lookup(word) {
        for s in m.synonyms {
            if !s.eq_ignore_ascii_case(word) && seen.insert(s.to_lowercase()) && v.len() < max {
                v.push(s);
            }
        }
    }
    v
}

/// Forgets the thesauri read and the languages that had none, so newly installed ones are found.
pub fn forget() {
    cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Builds the index (`.idx`) of a MyThes data file, as LibreOffice's `th_gen_idx.pl` does when
/// it packages one: the encoding, how many entries, then each word and the byte its entry
/// starts at, sorted. Words are kept in the data file's own encoding.
pub fn build_index(dat: &[u8]) -> Result<Vec<u8>, String> {
    let mut lines = dat.split(|c| *c == b'\n');
    let first = lines.next().unwrap_or(b"");
    let encoding = String::from_utf8_lossy(first).trim().trim_start_matches('\u{feff}').to_string();
    if encoding.is_empty() || encoding.len() > 40 || encoding.contains('|') {
        return Err("el diccionario de sinónimos no dice su codificación".into());
    }
    let mut pos = first.len() + 1;
    let mut entries: Vec<(&[u8], usize)> = vec![];
    let mut skip = 0usize;
    for l in lines {
        let at = pos;
        pos += l.len() + 1;
        if skip > 0 {
            skip -= 1;
            continue;
        }
        let l = l.strip_suffix(b"\r").unwrap_or(l);
        let Some(bar) = l.iter().rposition(|c| *c == b'|') else { continue };
        let Some(n) = std::str::from_utf8(&l[bar + 1..]).ok().and_then(|x| x.trim().parse::<usize>().ok()) else { continue };
        if bar > 0 && entries.len() < MAX_ENTRIES {
            entries.push((&l[..bar], at));
        }
        skip = n.min(100_000);
    }
    if entries.is_empty() {
        return Err("el diccionario de sinónimos está vacío".into());
    }
    entries.light_sort_by(|a, b| a.0.cmp(b.0));
    entries.dedup_by(|a, b| a.0 == b.0);
    let mut o = format!("{encoding}\n{}\n", entries.len()).into_bytes();
    for (w, at) in entries {
        o.extend_from_slice(w);
        o.extend_from_slice(format!("|{at}\n").as_bytes());
    }
    Ok(o)
}

/// Uses a thesaurus for a language, as if it had been found installed (tests).
pub fn install(language: &str, t: Thesaurus) {
    cache().lock().unwrap_or_else(|e| e.into_inner()).insert(crate::normalize(language), Some(Arc::new(t)));
}

/// Writes a small MyThes pair for tests: `entries` are a word and its meanings.
pub fn write_files(dir: &Path, name: &str, entries: &[(&str, &[(&str, &[&str])])]) -> std::io::Result<(PathBuf, PathBuf)> {
    let mut dat = String::from("UTF-8\n");
    let mut idx: Vec<(String, usize)> = vec![];
    for (w, ms) in entries {
        idx.push((w.to_string(), dat.len()));
        dat.push_str(&format!("{w}|{}\n", ms.len()));
        for (kind, syn) in ms.iter() {
            dat.push_str(&format!("{kind}|{}\n", syn.join("|")));
        }
    }
    idx.sort_unstable();
    let mut i = format!("UTF-8\n{}\n", idx.len());
    for (w, o) in idx {
        i.push_str(&format!("{w}|{o}\n"));
    }
    let (pi, pd) = (dir.join(format!("{name}.idx")), dir.join(format!("{name}.dat")));
    std::fs::write(&pi, i)?;
    std::fs::write(&pd, dat)?;
    Ok((pi, pd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mythes() {
        let dir = testdir::TempDir::new("thesaurus");
        std::fs::create_dir_all(&dir).unwrap();
        let (i, d) = write_files(&dir, "th_qq_QQ_v2", &[("casa", &[("(sustantivo)", &["hogar", "vivienda"]), ("-", &["morada", "hogar"])]), ("rápido", &[("(adj)", &["veloz"])])]).unwrap();
        let t = Thesaurus::open(&i, &d).unwrap();
        let m = t.lookup("Casa");
        assert_eq!(m.len(), 2);
        assert_eq!(m[0], Meaning { kind: "sustantivo".into(), synonyms: vec!["hogar".into(), "vivienda".into()] });
        assert_eq!(m[1].kind, "");
        assert_eq!(t.lookup("rápido")[0].synonyms, ["veloz"]);
        assert!(t.lookup("nada").is_empty() && t.lookup("").is_empty() && t.lookup("zz").is_empty());
        // An index in any order, with lines that say nothing.
        std::fs::write(&i, std::fs::read_to_string(&i).unwrap().lines().take(2).chain(["rápido|29", "", "rota|x", "casa|6"]).collect::<Vec<_>>().join("\r\n")).unwrap();
        let odd = Thesaurus::open(&i, &d).unwrap();
        assert_eq!((odd.offset("casa"), odd.offset("rápido"), odd.offset("rota")), (Some(6), Some(29), None));
        write_files(&dir, "th_qq_QQ_v2", &[("casa", &[("(sustantivo)", &["hogar", "vivienda"]), ("-", &["morada", "hogar"])]), ("rápido", &[("(adj)", &["veloz"])])]).unwrap();
        // The index LibreOffice builds when packaging, built here from the data alone.
        assert_eq!(build_index(&std::fs::read(&d).unwrap()).unwrap(), std::fs::read(&i).unwrap());
        assert!(build_index(b"").is_err() && build_index(b"UTF-8\nsin entradas\n").is_err());
        install("qq-QQ", t);
        assert_eq!(synonyms("qq_QQ", "casa", 10), ["hogar", "vivienda", "morada"]);
        assert_eq!(synonyms("qq_QQ", "casa", 1), ["hogar"]);
        assert!(synonyms("zz-ZZ", "casa", 10).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
