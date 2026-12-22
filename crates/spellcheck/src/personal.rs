//! Personal dictionary: one word per line, valid in every language.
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
        if w.is_empty() || w.contains(['\n', '\r']) || w.len() > crate::MAX_WORD {
            return Err("esa palabra no se puede añadir".into());
        }
        self.words.insert(w.to_string());
        let Some(path) = self.path.clone() else { return Ok(()) };
        // In case another window added something in the meantime.
        let every = read(&path).into_iter().chain(self.words.iter().cloned()).collect();
        self.save(&path, every)
    }
    /// Takes a word out and saves, in one go too.
    pub fn remove(&mut self, w: &str) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            self.words.remove(w);
            return Ok(());
        };
        // A file that cannot be read whole is not written over with less.
        match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX_BYTES || std::fs::File::open(&path).is_err() => return Err("no se ha podido leer el diccionario personal".into()),
            _ => {}
        }
        // What is in the file counts: another window may have added or taken out others.
        let mut every = read(&path);
        every.remove(w);
        self.save(&path, every.into_iter().collect())
    }
    /// All of them, in alphabetical order.
    pub fn words(&self) -> Vec<String> {
        let mut v: Vec<(String, &String)> = self.words.iter().map(|w| (w.to_lowercase(), w)).collect();
        v.sort_unstable();
        v.into_iter().map(|x| x.1.clone()).collect()
    }
    fn save(&mut self, path: &PathBuf, mut every: Vec<String>) -> Result<(), String> {
        every.sort_unstable();
        every.dedup();
        let mut text = every.join("\n");
        text.push('\n');
        write(path, text.as_bytes()).map_err(|e| format!("no se ha podido guardar el diccionario personal: {e}"))?;
        self.words = every.into_iter().collect();
        Ok(())
    }
}

fn read(r: &PathBuf) -> HashSet<String> {
    let Ok(m) = std::fs::metadata(r) else { return HashSet::new() };
    if m.len() > MAX_BYTES {
        return HashSet::new();
    }
    let b = std::fs::read(r).unwrap_or_default();
    String::from_utf8_lossy(&b).lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && l.len() <= crate::MAX_WORD).map(String::from).collect()
}

fn write(path: &PathBuf, b: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_file_name(format!(".diccionario.txt.{}", std::process::id()));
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
