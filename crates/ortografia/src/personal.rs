//! Personal dictionary: one word per line, valid in every language.
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;

const MAX_BYTES: u64 = 4 << 20;

#[derive(Default)]
pub struct Personal {
    ruta: Option<PathBuf>,
    palabras: HashSet<String>,
}

impl Personal {
    /// `$XDG_CONFIG_HOME/rustyoffice/diccionario.txt` or `~/.config/rustyoffice/diccionario.txt`.
    /// On Windows, `%APPDATA%\rustyoffice\diccionario.txt`.
    pub fn ruta_por_defecto() -> Option<PathBuf> {
        if cfg!(windows) {
            return std::env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute()).map(|d| d.join("rustyoffice").join("diccionario.txt"));
        }
        let d = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
        d.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).map(|d| d.join("rustyoffice/diccionario.txt"))
    }
    pub fn cargar(ruta: Option<PathBuf>) -> Personal {
        let palabras = ruta.as_ref().map(|r| leer(r)).unwrap_or_default();
        Personal { ruta, palabras }
    }
    pub fn contiene(&self, w: &str) -> bool {
        !self.palabras.is_empty() && (self.palabras.contains(w) || w.contains('’') && self.palabras.contains(&w.replace('’', "'")))
    }
    pub fn len(&self) -> usize {
        self.palabras.len()
    }
    pub fn is_empty(&self) -> bool {
        self.palabras.is_empty()
    }
    /// Adds and saves in one go: either the whole new file is there or the old one stays.
    pub fn anadir(&mut self, w: &str) -> Result<(), String> {
        let w = w.trim();
        if w.is_empty() || w.contains(['\n', '\r']) || w.len() > crate::MAX_PALABRA {
            return Err("esa palabra no se puede añadir".into());
        }
        self.palabras.insert(w.to_string());
        let Some(ruta) = self.ruta.clone() else { return Ok(()) };
        // In case another window added something in the meantime.
        let mut todas: Vec<String> = leer(&ruta).into_iter().chain(self.palabras.iter().cloned()).collect();
        todas.sort();
        todas.dedup();
        let mut texto = todas.join("\n");
        texto.push('\n');
        escribir(&ruta, texto.as_bytes()).map_err(|e| format!("no se ha podido guardar el diccionario personal: {e}"))?;
        self.palabras = todas.into_iter().collect();
        Ok(())
    }
}

fn leer(r: &PathBuf) -> HashSet<String> {
    let Ok(m) = std::fs::metadata(r) else { return HashSet::new() };
    if m.len() > MAX_BYTES {
        return HashSet::new();
    }
    let b = std::fs::read(r).unwrap_or_default();
    String::from_utf8_lossy(&b).lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && l.len() <= crate::MAX_PALABRA).map(String::from).collect()
}

fn escribir(ruta: &PathBuf, b: &[u8]) -> std::io::Result<()> {
    if let Some(d) = ruta.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = ruta.with_file_name(format!(".diccionario.txt.{}", std::process::id()));
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(b)?;
        f.sync_all()?;
        std::fs::rename(&tmp, ruta)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
