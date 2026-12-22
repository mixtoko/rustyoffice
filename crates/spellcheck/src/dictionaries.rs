//! Where hyphenation patterns (`hyph_*.dict`) and thesauri (`th_*.idx` + `.dat`) are looked for:
//! the spell checker's folders plus the usual system folders for them and LibreOffice's own
//! dictionary extensions. Dictionaries the user installed from Tools > Languages and
//! Dictionaries live in a folder of their own (`user_root`), one subfolder per language, and are
//! looked up first on every system.
use ooxml::light_sort::LightSort;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Which family of systems a folder layout is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum System {
    Windows,
    MacOs,
    /// Linux and the BSDs: the XDG folders.
    Unix,
}
impl System {
    pub fn current() -> System {
        if cfg!(windows) {
            System::Windows
        } else if cfg!(target_os = "macos") {
            System::MacOs
        } else {
            System::Unix
        }
    }
}

/// `…/rustyoffice/dictionaries`, where the dictionaries manager installs: on Linux and BSD
/// `$XDG_DATA_HOME/rustyoffice/dictionaries` (`~/.local/share/…`), on Windows
/// `%LOCALAPPDATA%\rustyoffice\dictionaries` and on macOS
/// `~/Library/Application Support/rustyoffice/dictionaries`.
/// `RUSTYOFFICE_USER_DICTIONARIES` replaces it (tests).
pub fn user_root() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("RUSTYOFFICE_USER_DICTIONARIES") {
        return Some(PathBuf::from(v)).filter(|p| p.is_absolute());
    }
    user_root_for(System::current(), &|k| std::env::var_os(k))
}
/// The same for a given system and environment.
pub fn user_root_for(s: System, env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    // A relative value would depend on the current folder: ignored, as XDG says.
    let abs = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from).filter(|p| p.is_absolute());
    let base = match s {
        System::Windows => abs("LOCALAPPDATA").or_else(|| abs("APPDATA"))?,
        System::MacOs => abs("HOME")?.join("Library").join("Application Support"),
        System::Unix => abs("XDG_DATA_HOME").or_else(|| abs("HOME").map(|h| h.join(".local").join("share")))?,
    };
    Some(base.join("rustyoffice").join("dictionaries"))
}
/// A folder name that can be a language code (`es_ES`, `ca-valencia`): nothing that walks
/// out of the folder or hides.
pub(crate) fn plain_code(n: &str) -> bool {
    !n.is_empty() && n.len() <= 32 && n.as_bytes()[0].is_ascii_alphabetic() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') && !windows_device(n)
}
/// A name Windows takes for a device whatever the folder or extension (`COM1.dic`, `nul.aff`):
/// opening it would write to a port or wait forever.
pub(crate) fn windows_device(n: &str) -> bool {
    let stem = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    let numbered = |p: &str| stem.strip_prefix(p).is_some_and(|d| matches!(d, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"));
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}
/// The language subfolders of the user's dictionaries folder, sorted.
pub fn user_dirs_in(root: &Path) -> Vec<PathBuf> {
    let Ok(l) = std::fs::read_dir(root) else { return vec![] };
    let mut v: Vec<PathBuf> = l
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| e.file_name().to_str().is_some_and(plain_code))
        .map(|e| e.path())
        .take(500)
        .collect();
    v.sort_unstable();
    v
}
/// The user's language folders, or none in tests that give their own folders.
pub fn user_dirs() -> Vec<PathBuf> {
    if crate::test_folders().is_some() {
        return vec![];
    }
    let Some(r) = user_root() else { return vec![] };
    // Once per run: an installation cut short (power cut) is finished or undone.
    static RECOVER: std::sync::Once = std::sync::Once::new();
    RECOVER.call_once(|| crate::install::recover(&r));
    user_dirs_in(&r)
}

/// Folders to look in, in order of preference.
pub fn folders() -> Vec<PathBuf> {
    // Tests give their own folders and nothing else.
    if crate::test_folders().is_some() {
        return crate::dirs();
    }
    let mut v = user_dirs();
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
        d.light_sort();
        v.extend(d);
    }
    let mut seen = std::collections::HashSet::new();
    v.retain(|p| seen.insert(p.clone()));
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
    found.light_sort();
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
