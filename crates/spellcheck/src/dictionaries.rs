//! Where hyphenation patterns (`hyph_*.dict`) and thesauri (`th_*.idx` + `.dat`) are looked for:
//! the spell checker's folders plus the usual system folders for them and LibreOffice's own
//! dictionary extensions.
use std::path::{Path, PathBuf};

/// Folders to look in, in order of preference.
pub fn folders() -> Vec<PathBuf> {
    // Tests give their own folders and nothing else.
    if std::env::var_os("RUSTYOFFICE_DICTIONARIES").or_else(|| std::env::var_os("OFICINA_DICCIONARIOS")).is_some() {
        return crate::dirs();
    }
    let mut v = vec![];
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    if let Some(d) = data.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))) {
        v.push(d.join("hyphen"));
        v.push(d.join("mythes"));
    }
    v.extend(["/usr/share/hyphen", "/usr/share/mythes", "/usr/local/share/hyphen", "/usr/local/share/mythes"].map(PathBuf::from));
    v.extend(crate::dirs());
    // LibreOffice installed by the distribution or from its own packages keeps one folder per
    // language (`dict-es`) with patterns and thesaurus.
    for base in ["/usr/lib/libreoffice/share/extensions", "/usr/lib64/libreoffice/share/extensions", "/opt/libreoffice/share/extensions"] {
        let Ok(l) = std::fs::read_dir(base) else { continue };
        let mut d: Vec<PathBuf> = l.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("dict-"))).collect();
        d.sort();
        v.extend(d);
    }
    v.dedup();
    v
}

/// Files in the folders whose name starts with `prefix` and a language code (`hyph_`, `th_`)
/// and ends with `ext`, best match first: the exact language, then its main variant (`es_ES`),
/// then the bare language (`es`), then any other variant.
pub fn find(prefix: &str, language: &str, ext: &str) -> Vec<PathBuf> {
    find_in(&folders(), prefix, language, ext)
}
pub fn find_in(folders: &[PathBuf], prefix: &str, language: &str, ext: &str) -> Vec<PathBuf> {
    let n = crate::normalize(language);
    let lang = n.split('_').next().unwrap_or("").to_string();
    if lang.is_empty() || !lang.chars().all(|c| c.is_ascii_alphabetic()) || n.len() > 20 {
        return vec![];
    }
    let main = format!("{lang}_{}", lang.to_ascii_uppercase());
    let mut found: Vec<(u8, PathBuf)> = vec![];
    for (k, dir) in folders.iter().enumerate() {
        let Ok(l) = std::fs::read_dir(dir) else { continue };
        for e in l.flatten() {
            let p = e.path();
            let Some(name) = p.file_name().and_then(|x| x.to_str()) else { continue };
            let Some(stem) = name.strip_prefix(prefix).and_then(|x| x.strip_suffix(ext)) else { continue };
            // `th_es_ES_v2`: the version suffix is not part of the language.
            let code = stem.strip_suffix("_v2").unwrap_or(stem);
            let code = crate::normalize(code);
            let rank = if code == n {
                0
            } else if code == main {
                1
            } else if code == lang {
                2
            } else if code.split('_').next() == Some(lang.as_str()) {
                3
            } else {
                continue;
            };
            found.push((rank * 64 + k.min(63) as u8, p));
        }
    }
    found.sort();
    found.into_iter().map(|x| x.1).collect()
}

/// Reads a dictionary file with the size limit of the spell checker.
pub(crate) fn read(p: &Path) -> Result<Vec<u8>, String> {
    crate::read(p)
}

/// Text in the given encoding (the first line of these files), as UTF-8.
pub(crate) fn decode(b: Vec<u8>, encoding: &str) -> String {
    let b = crate::strip_bom(b);
    // `ISO8859-1`, `ISO-8859-15`, `UTF-8`…: an encoding that is not known is read as UTF-8.
    let known = crate::text(vec![], encoding.trim()).is_ok();
    crate::text(b, if known { encoding.trim() } else { "UTF-8" }).unwrap_or_default()
}
