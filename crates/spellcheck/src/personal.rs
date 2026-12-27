//! Personal dictionary: one word per line, valid in every language.
use ooxml::light_sort::LightSort as _;
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;

const MAX_BYTES: u64 = 4 << 20;

#[derive(Default)]
pub struct Personal {
    path: Option<PathBuf>,
    words: HashSet<String>,
}

impl Personal {
    /// `$XDG_CONFIG_HOME/rustyoffice/dictionary.txt` or `~/.config/rustyoffice/dictionary.txt`.
    /// On Windows, `%APPDATA%\rustyoffice\dictionary.txt`. The first time, the file with the
    /// old name (`diccionario.txt`) is renamed.
    pub fn default_path() -> Option<PathBuf> {
        let d = if cfg!(windows) {
            std::env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute())
        } else {
            let d = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
            d.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        }?
        .join("rustyoffice");
        let p = d.join("dictionary.txt");
        if std::fs::symlink_metadata(&p).is_err() {
            let old = d.join("diccionario.txt");
            if std::fs::symlink_metadata(&old).is_ok() {
                let _ = std::fs::rename(&old, &p);
            }
        }
        Some(p)
    }
    pub fn load(path: Option<PathBuf>) -> Personal {
        let words = path.as_ref().map(|r| read(r)).unwrap_or_default();
        Personal { path, words }
    }
    pub fn contains(&self, w: &str) -> bool {
        !self.words.is_empty() && (self.words.contains(w) || w.contains('’') && self.words.contains(&w.replace('’', "'")))
    }
    pub fn len(&self) -> usize {
        self.words.len()
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    /// Adds and saves in one go: either the whole new file is there or the old one stays.
    pub fn add(&mut self, w: &str) -> Result<(), String> {
        let w = w.trim();
        if w.is_empty() || w.starts_with('#') || w.contains(['\n', '\r']) || w.len() > crate::MAX_WORD {
            return Err("esa palabra no se puede añadir".into());
        }
        self.words.insert(w.to_string());
        self.change(|b| {
            if words_of(b).any(|x| x == w) {
                return;
            }
            if b.last().is_some_and(|c| *c != b'\n') {
                b.push(b'\n');
            }
            b.extend_from_slice(w.as_bytes());
            b.push(b'\n');
        })
    }
    /// Takes a word out and saves, in one go too.
    pub fn remove(&mut self, w: &str) -> Result<(), String> {
        self.change(|b| *b = b.split_inclusive(|c| *c == b'\n').filter(|l| word(l).as_deref() != Some(w)).flatten().copied().collect())?;
        self.words.remove(w);
        Ok(())
    }
    /// All of them, in alphabetical order.
    pub fn words(&self) -> Vec<String> {
        let mut v: Vec<(String, &String)> = self.words.iter().map(|w| (w.to_lowercase(), w)).collect();
        v.light_sort();
        v.into_iter().map(|x| x.1.clone()).collect()
    }
    /// Changes the file as it is now: another window may have added or taken out words, and
    /// comments and lines that are not understood stay. One that cannot be read is not touched.
    fn change(&mut self, f: impl FnOnce(&mut Vec<u8>)) -> Result<(), String> {
        let Some(path) = &self.path else { return Ok(()) };
        let mut b = bytes(path).map_err(|_| "no se ha podido leer el diccionario personal")?;
        let before = b.clone();
        f(&mut b);
        if b.len() as u64 > MAX_BYTES {
            return Err("el diccionario personal está lleno".into());
        }
        if b != before {
            write(path, &b).map_err(|e| format!("no se ha podido guardar el diccionario personal: {e}"))?;
        }
        self.words = words_of(&b).collect();
        Ok(())
    }
}

/// The whole file; empty if there is none.
fn bytes(r: &PathBuf) -> std::io::Result<Vec<u8>> {
    use std::io::{Error, ErrorKind, Read};
    let f = match std::fs::metadata(r) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e),
        Ok(m) if !m.is_file() => return Err(Error::from(ErrorKind::InvalidInput)),
        Ok(_) => std::fs::File::open(r)?,
    };
    let mut b = vec![];
    f.take(MAX_BYTES + 1).read_to_end(&mut b)?;
    if b.len() as u64 > MAX_BYTES { Err(Error::from(ErrorKind::InvalidData)) } else { Ok(b) }
}
/// The word of a line, if it has one.
fn word(l: &[u8]) -> Option<String> {
    let l = String::from_utf8_lossy(l);
    let l = l.trim();
    (!l.is_empty() && !l.starts_with('#') && l.len() <= crate::MAX_WORD).then(|| l.to_string())
}
fn words_of(b: &[u8]) -> impl Iterator<Item = String> + '_ {
    b.split(|c| *c == b'\n').filter_map(word)
}
fn read(r: &PathBuf) -> HashSet<String> {
    bytes(r).map(|b| words_of(&b).collect()).unwrap_or_default()
}

fn write(path: &PathBuf, b: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_file_name(format!(".diccionario.txt.{}", ooxml::own_number()));
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(b)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
