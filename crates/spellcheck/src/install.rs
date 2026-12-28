//! Dictionaries manager: which dictionaries each language has (spelling, hyphenation,
//! thesaurus) and where from, and installing or removing the user's own.
//!
//! Downloads come only from the official LibreOffice dictionaries repository (its GitHub
//! mirror), pinned to the commit in `catalog.tsv`, over HTTPS, and only when the user asks.
//! Every file must have the size and SHA-256 the catalog says, and only dictionary data and
//! their licence texts are written: nothing is ever executed. A LibreOffice extension (`.oxt`)
//! the user already has can be installed too; from it only dictionary files with plain names are
//! taken. Each language goes to `user_root()/<code>/`, written aside first and moved into place
//! whole, so a failure never leaves half a dictionary.
use ooxml::light_sort::LightSort;
use crate::dictionaries::{self, plain_code};
use crate::{normalize, MAX_FILE};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Where the dictionaries come from, for the dialog.
pub const REPOSITORY: &str = "https://github.com/LibreOffice/dictionaries";
const RAW: &str = "https://raw.githubusercontent.com/LibreOffice/dictionaries";
/// Largest `.oxt` accepted (the biggest LibreOffice ships is far smaller; a bigger central
/// directory would be indexed whole before its entries are counted), and the most it may unpack to.
const MAX_ARCHIVE: u64 = 96 << 20;
const MAX_UNPACKED: u64 = 400 << 20;
const MAX_ENTRIES: usize = 5000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub enum Kind {
    Spelling,
    Hyphenation,
    Thesaurus,
    /// Licence and read-me texts, kept next to the data.
    Document,
}

#[derive(Clone, Debug)]
pub struct CatalogFile {
    pub kind: Kind,
    /// Path inside the language's folder of the repository.
    pub src: String,
    /// Name once installed.
    pub dst: String,
    pub size: u64,
    pub sha256: [u8; 32],
}
#[derive(Clone, Debug)]
pub struct Package {
    /// Language code (`es_ES`) and folder of the repository it comes from.
    pub code: String,
    pub folder: String,
    /// Licences of the spelling, hyphenation and thesaurus data (empty when there is none).
    pub licences: [String; 3],
    pub files: Vec<CatalogFile>,
}
impl Package {
    /// Bytes to download.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
    pub fn has(&self, k: Kind) -> bool {
        self.files.iter().any(|f| f.kind == k)
    }
}
pub struct Catalog {
    pub commit: String,
    pub packages: Vec<Package>,
}
impl Catalog {
    pub fn url(&self, p: &Package, f: &CatalogFile) -> String {
        format!("{RAW}/{}/{}/{}", self.commit, p.folder, f.src)
    }
    pub fn package(&self, code: &str) -> Option<&Package> {
        self.packages.iter().find(|p| p.code == code)
    }
}

/// The dictionaries offered for download (read once, when first asked for).
pub fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| parse_catalog(include_str!("catalog.tsv")).unwrap_or(Catalog { commit: String::new(), packages: vec![] }))
}

fn hex32(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut o = [0u8; 32];
    for (i, b) in o.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(o)
}
/// A name that stays in its folder: letters, digits, `_`, `-` and `.`, not hidden.
fn plain_file(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 100
        && !n.starts_with('.')
        && !n.contains("..")
        && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        && !dictionaries::windows_device(n)
}
/// A path inside the repository folder: plain names separated by `/`.
fn plain_path(n: &str) -> bool {
    n.split('/').all(plain_file)
}

pub fn parse_catalog(s: &str) -> Result<Catalog, String> {
    let mut c = Catalog { commit: String::new(), packages: vec![] };
    for (i, l) in s.lines().enumerate() {
        let bad = || format!("catálogo: línea {} no válida", i + 1);
        let f: Vec<&str> = l.split('\t').collect();
        match f.first().copied() {
            Some("commit") if f.len() == 2 && f[1].len() == 40 && f[1].bytes().all(|b| b.is_ascii_hexdigit()) => c.commit = f[1].to_string(),
            Some("package") if f.len() == 6 && plain_code(f[1]) && plain_path(f[2]) => {
                c.packages.push(Package { code: f[1].into(), folder: f[2].into(), licences: [f[3].into(), f[4].into(), f[5].into()], files: vec![] })
            }
            Some("file") if f.len() == 6 => {
                let kind = match f[1] {
                    "spell" => Kind::Spelling,
                    "hyph" => Kind::Hyphenation,
                    "thes" => Kind::Thesaurus,
                    "doc" => Kind::Document,
                    _ => return Err(bad()),
                };
                let (Ok(size), Some(sha256)) = (f[4].parse::<u64>(), hex32(f[5])) else { return Err(bad()) };
                if !plain_path(f[2]) || !plain_file(f[3]) || size > MAX_FILE {
                    return Err(bad());
                }
                let p = c.packages.last_mut().ok_or_else(bad)?;
                p.files.push(CatalogFile { kind, src: f[2].into(), dst: f[3].into(), size, sha256 });
            }
            Some(x) if x.starts_with('#') || x.is_empty() => {}
            _ => return Err(bad()),
        }
    }
    if c.commit.is_empty() {
        return Err("catálogo sin versión".into());
    }
    Ok(c)
}

/// Gets the bytes of an address, refusing more than `max`.
pub type Fetch<'a> = &'a dyn Fn(&str, u64) -> Result<Vec<u8>, String>;

/// Downloads a language from the catalog and installs it in `root/<code>`. `progress` gets the
/// bytes done and the total. Returns the folder.
pub fn install(c: &Catalog, p: &Package, root: &Path, fetch: Fetch, progress: &dyn Fn(u64, u64)) -> Result<PathBuf, String> {
    if !plain_code(&p.code) || p.files.is_empty() {
        return Err("paquete no válido".into());
    }
    let total = p.size();
    let mut done = 0;
    let mut files: Vec<(Kind, String, Vec<u8>)> = vec![];
    for f in &p.files {
        progress(done, total);
        let b = fetch(&c.url(p, f), f.size)?;
        if b.len() as u64 != f.size || Sha256::digest(&b).as_slice() != f.sha256 {
            return Err(format!("{} no coincide con el catálogo: descarga dañada o cambiada", f.src));
        }
        done += f.size;
        files.push((f.kind, f.dst.clone(), b));
    }
    progress(done, total);
    put(root, &p.code, files)
}

/// Installs the dictionaries of a LibreOffice extension (`.oxt`). Returns the folder.
pub fn install_oxt(file: &Path, root: &Path) -> Result<PathBuf, String> {
    let m = std::fs::metadata(file).map_err(|e| e.to_string())?;
    if m.len() > MAX_ARCHIVE {
        return Err("el archivo es demasiado grande".into());
    }
    let b = std::fs::read(file).map_err(|e| e.to_string())?;
    let mut z = ooxml::archive(&b).map_err(|_| "no es una extensión de LibreOffice (.oxt) válida".to_string())?;
    if z.len() > MAX_ENTRIES {
        return Err("la extensión tiene demasiados archivos".into());
    }
    let mut files: Vec<(Kind, String, Vec<u8>)> = vec![];
    let mut unpacked = 0u64;
    for i in 0..z.len() {
        let Ok(mut e) = z.by_index(i) else { continue };
        if e.is_dir() {
            continue;
        }
        let Ok(name) = e.name() else { continue };
        let path = name.replace('\\', "/");
        let base = path.rsplit('/').next().unwrap_or("").to_string();
        let Some(kind) = classify(&base) else { continue };
        if e.size() > MAX_FILE {
            return Err(format!("{base} es demasiado grande"));
        }
        let mut b = Vec::new();
        (&mut e).take(MAX_FILE + 1).read_to_end(&mut b).map_err(|_| format!("{base} está dañado"))?;
        unpacked += b.len() as u64;
        if b.len() as u64 > MAX_FILE || unpacked > MAX_UNPACKED {
            return Err("la extensión es demasiado grande".into());
        }
        // The same name twice (in different folders): the first one stays.
        if !files.iter().any(|x| x.1 == base) {
            files.push((kind, base, b));
        }
    }
    let code = main_code(&files).ok_or("la extensión no contiene diccionarios")?;
    put(root, &code, files)
}

/// What a file of an extension is, by its name; `None` for anything that is not dictionary
/// data or a licence text (code, settings, images…), which is never written.
fn classify(n: &str) -> Option<Kind> {
    if !plain_file(n) {
        return None;
    }
    let l = n.to_ascii_lowercase();
    if l.starts_with("hyph") && l.ends_with(".dic") {
        Some(Kind::Hyphenation)
    } else if (l.starts_with("th_") || l.starts_with("thes")) && l.ends_with(".dat") {
        Some(Kind::Thesaurus)
    } else if l.ends_with(".aff") || l.ends_with(".dic") {
        Some(Kind::Spelling)
    } else if ["readme", "license", "licence", "copying", "licenses", "licences"].iter().any(|p| l.starts_with(p)) && (l.ends_with(".txt") || l.ends_with(".md") || !l.contains('.')) {
        Some(Kind::Document)
    } else {
        None
    }
}
/// The language a set of files is for: its main spelling pair (`es_ES` over `es_MX`), else the
/// language of its hyphenation patterns or thesaurus.
fn main_code(files: &[(Kind, String, Vec<u8>)]) -> Option<String> {
    let has = |n: &str| files.iter().any(|f| f.1 == n);
    let mut pairs: Vec<String> = files
        .iter()
        .filter_map(|f| f.1.strip_suffix(".aff"))
        .filter(|s| has(&format!("{s}.dic")))
        .map(normalize)
        .filter(|c| plain_code(c))
        .collect();
    pairs.light_sort_by_key(|c| {
        let l = c.split('_').next().unwrap_or("");
        (*c != format!("{l}_{}", l.to_ascii_uppercase()), c.clone())
    });
    if let Some(c) = pairs.into_iter().next() {
        return Some(c);
    }
    files.iter().filter(|f| matches!(f.0, Kind::Hyphenation | Kind::Thesaurus)).find_map(|f| {
        let stem = f.1.split('.').next()?;
        let code = stem.split_once('_')?.1;
        let code = normalize(code.strip_suffix("_v2").unwrap_or(code));
        plain_code(&code).then_some(code)
    })
}

/// Checks the files and moves them into `root/<code>` in one step.
fn put(root: &Path, code: &str, mut files: Vec<(Kind, String, Vec<u8>)>) -> Result<PathBuf, String> {
    if !plain_code(code) {
        return Err("código de idioma no válido".into());
    }
    // Thesauri get the name the lookup expects (`th_…`) and an index, which LibreOffice builds
    // when packaging and the repository does not keep.
    let mut extra = vec![];
    for f in files.iter_mut().filter(|f| f.0 == Kind::Thesaurus) {
        if !f.1.starts_with("th_") {
            f.1 = format!("th_{code}.dat");
        }
        let idx = crate::thesaurus::build_index(&f.2)?;
        extra.push((Kind::Document, f.1.replace(".dat", ".idx"), idx));
    }
    files.extend(extra);
    for f in &files {
        check(f.0, &f.1, &f.2)?;
    }
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    recover(root);
    let tmp = root.join(format!(".partial-{code}-{}", ooxml::own_number()));
    let _ = std::fs::remove_dir_all(&tmp);
    let r = (|| {
        std::fs::create_dir(&tmp).map_err(|e| e.to_string())?;
        for (_, n, b) in &files {
            std::fs::write(tmp.join(n), b).map_err(|e| e.to_string())?;
        }
        // The main pair must load: a broken dictionary is never left in place.
        let main = files.iter().filter_map(|f| f.1.strip_suffix(".aff")).find(|s| normalize(s) == code).or_else(|| files.iter().filter_map(|f| f.1.strip_suffix(".aff")).next());
        if let Some(s) = main {
            let (a, d) = (tmp.join(format!("{s}.aff")), tmp.join(format!("{s}.dic")));
            if d.is_file() {
                std::panic::catch_unwind(|| crate::Dictionary::from_files(&a, &d)).map_err(|_| "diccionario dañado".to_string())??;
            }
        }
        let dest = root.join(code);
        let old = root.join(format!(".old-{code}-{}", ooxml::own_number()));
        let _ = std::fs::remove_dir_all(&old);
        if std::fs::symlink_metadata(&dest).is_ok() {
            std::fs::rename(&dest, &old).map_err(|e| e.to_string())?;
        }
        if let Err(e) = std::fs::rename(&tmp, &dest) {
            let _ = std::fs::rename(&old, &dest);
            return Err(e.to_string());
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(dest)
    })();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    r
}

/// Cleans up after an installation that was interrupted: half-written folders go, and a
/// language whose old copy was moved aside but not yet replaced is put back.
pub fn recover(root: &Path) {
    let Ok(l) = std::fs::read_dir(root) else { return };
    for e in l.flatten().take(1000) {
        let Some(n) = e.file_name().to_str().map(str::to_string) else { continue };
        if n.starts_with(".partial-") {
            let _ = std::fs::remove_dir_all(e.path());
        } else if let Some(code) = n.strip_prefix(".old-").and_then(|r| r.rsplit_once('-')).map(|x| x.0) {
            let dest = root.join(code);
            if plain_code(code) && std::fs::symlink_metadata(&dest).is_err() {
                let _ = std::fs::rename(e.path(), &dest);
            } else {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}

/// The content looks like what its name says: text where text is expected, a word count at the
/// top of a word list, patterns that parse.
fn check(kind: Kind, name: &str, b: &[u8]) -> Result<(), String> {
    let bad = || Err(format!("{name} no es un archivo de diccionario válido"));
    if b.len() as u64 > MAX_FILE {
        return bad();
    }
    // Licence texts are only kept, never read.
    if kind == Kind::Document {
        return Ok(());
    }
    if b.is_empty() || b.contains(&0) {
        return bad();
    }
    match kind {
        Kind::Spelling if name.ends_with(".dic") => {
            let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
            let first = b.split(|c| *c == b'\n').next().unwrap_or(b"");
            let n = String::from_utf8_lossy(first);
            if n.split_whitespace().next().is_none_or(|x| x.parse::<u64>().is_err()) {
                return bad();
            }
        }
        Kind::Hyphenation => {
            if crate::hyphen::Hyphenator::parse(b.to_vec()).is_err() {
                return bad();
            }
        }
        _ => {}
    }
    Ok(())
}

/// Removes a language the user installed.
pub fn remove(root: &Path, code: &str) -> Result<(), String> {
    if !plain_code(code) {
        return Err("código de idioma no válido".into());
    }
    let p = root.join(code);
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.file_type().is_symlink() => std::fs::remove_file(&p),
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(&p),
        Ok(_) => return Err("no es una carpeta de diccionarios".into()),
        Err(e) => Err(e),
    }
    .map_err(|e| e.to_string())
}

/// Where one kind of dictionary of a language comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    /// Installed by the user, in this folder of `user_root`.
    User(String),
    /// Files elsewhere on the machine (the system's, LibreOffice's).
    Files(PathBuf),
    /// The operating system's spell checker.
    System,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub code: String,
    pub spelling: Option<Origin>,
    pub hyphenation: Option<Origin>,
    pub thesaurus: Option<Origin>,
}

/// Every language with some dictionary, and what it has. Reads the folders once.
pub fn installed() -> Vec<Installed> {
    let user = dictionaries::user_root();
    let folders = dictionaries::folders();
    installed_in(&folders, user.as_deref(), crate::system::languages())
}
pub fn installed_in(folders: &[PathBuf], user: Option<&Path>, system: &[String]) -> Vec<Installed> {
    // Kind, code and where, in the order of preference of the folders.
    let mut found: Vec<(Kind, String, PathBuf)> = vec![];
    for dir in folders {
        let Ok(l) = std::fs::read_dir(dir) else { continue };
        let mut names: Vec<String> = l.flatten().filter_map(|e| e.file_name().to_str().map(str::to_string)).take(5000).collect();
        names.light_sort();
        for n in &names {
            let (kind, stem) = if let Some(s) = n.strip_prefix("hyph_").and_then(|s| s.strip_suffix(".dic")) {
                (Kind::Hyphenation, s)
            } else if let Some(s) = n.strip_prefix("th_").and_then(|s| s.strip_suffix(".idx")) {
                (Kind::Thesaurus, s.strip_suffix("_v2").unwrap_or(s))
            } else if let Some(s) = n.strip_suffix(".dic").filter(|s| !s.starts_with("th_") && !s.starts_with("hyph") && names.contains(&format!("{s}.aff"))) {
                (Kind::Spelling, s)
            } else {
                continue;
            };
            let code = normalize(stem);
            if plain_code(&code) {
                found.push((kind, code, dir.clone()));
            }
        }
    }
    let origin = |d: &Path| match user.and_then(|u| d.strip_prefix(u).ok()).and_then(|r| r.to_str()).filter(|r| !r.is_empty()) {
        Some(r) => Origin::User(r.to_string()),
        None => Origin::Files(d.to_path_buf()),
    };
    let mut codes: Vec<String> = found.iter().map(|f| f.1.clone()).collect();
    codes.extend(system.iter().map(|t| normalize(t)));
    codes.light_sort();
    codes.dedup();
    // A bare language (`hyph_es`) serves its variants: listed only when it has none.
    let all = codes.clone();
    codes.retain(|c| c.contains('_') || !all.iter().any(|o| o.split('_').next() == Some(c.as_str()) && o != c));
    // Best match for a language, as the lookups rank it: same code, main variant, bare
    // language, another variant; then the folder order.
    let best = |kind: Kind, code: &str, only_user: bool| -> Option<Origin> {
        let lang = code.split('_').next().unwrap_or("");
        let main = format!("{lang}_{}", lang.to_ascii_uppercase());
        let rank = |c: &str| {
            if c == code {
                Some(0)
            } else if c == main {
                Some(1)
            } else if c == lang {
                Some(2)
            } else if c.split('_').next() == Some(lang) {
                Some(3)
            } else {
                None
            }
        };
        found
            .iter()
            .enumerate()
            .filter(|f| f.1 .0 == kind)
            .map(|(i, f)| (i, origin(&f.2), rank(&f.1)))
            .filter(|f| !only_user || matches!(f.1, Origin::User(_)))
            .filter_map(|(i, o, r)| Some(((r?, i), o)))
            .min_by_key(|x| x.0)
            .map(|x| x.1)
    };
    codes
        .into_iter()
        .map(|code| {
            // As `resolve`: the user's own files, then the system, then any other files.
            let spelling = best(Kind::Spelling, &code, true)
                .or_else(|| crate::system::best_in(system, &code).map(|_| Origin::System))
                .or_else(|| best(Kind::Spelling, &code, false));
            Installed { hyphenation: best(Kind::Hyphenation, &code, false), thesaurus: best(Kind::Thesaurus, &code, false), spelling, code }
        })
        .collect()
}

/// Downloads with the system's `curl` (Windows 10 and later, macOS and nearly every Linux have
/// it): HTTPS only, also after redirects, with time and size limits. No TLS stack of our own.
pub fn curl(url: &str, max: u64) -> Result<Vec<u8>, String> {
    curl_cancellable(url, max, &AtomicBool::new(false))
}
/// The same, stopped as soon as `cancel` is set (from any thread).
pub fn curl_cancellable(url: &str, max: u64, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    // A stalled server gives up after a minute below 1 KB/s, instead of holding the job.
    let options = ["--location", "--max-redirs", "5", "--connect-timeout", "20", "--speed-limit", "1024", "--speed-time", "60", "--max-time", "900"];
    curl_with(&options, url, max, cancel, &|_| ()).map_err(|f| f.text)
}
/// The same from that address and no other: where it sends to is not followed. `seconds` in all,
/// and nothing about this program nor this system goes in what is asked.
pub fn curl_direct(url: &str, max: u64, seconds: u32, cancel: &AtomicBool) -> Result<Vec<u8>, Failed> {
    curl_with(&["--user-agent", "curl", "--connect-timeout", "10", "--max-time", &seconds.to_string()], url, max, cancel, &|_| ())
}
/// The same from an address that sends to another one, which has to be of one of these servers, by its
/// exact name, and is where it ends. `got` is told how many bytes are here.
pub fn curl_sent(url: &str, servers: &[&str], max: u64, cancel: &AtomicBool, got: &dyn Fn(u64)) -> Result<Vec<u8>, Failed> {
    // Only where it sends to, without what comes with it.
    let nowhere = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let to = curl_with(&["--user-agent", "curl", "--head", "--output", nowhere, "--write-out", "%{redirect_url}", "--connect-timeout", "20", "--max-time", "60"], url, 8192, cancel, &|_| ())?;
    let to = String::from_utf8(to).ok().filter(|t| is_of(t, servers)).ok_or("la descarga lleva a un servidor que no es de GitHub")?;
    curl_with(&["--user-agent", "curl", "--connect-timeout", "20", "--speed-limit", "1024", "--speed-time", "60", "--max-time", "7200"], &to, max, cancel, got)
}
/// Whether an address is of one of the servers: with nothing before its name, nor a port.
fn is_of(url: &str, servers: &[&str]) -> bool {
    let plain = url.len() <= 8000 && url.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'\\' | b'"'));
    plain && url.strip_prefix("https://").and_then(|r| r.split_once('/')).is_some_and(|(s, _)| servers.contains(&s))
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// There is no connection: nobody was asked.
    Unreached,
    /// It answers no more questions for now (403, 429): many come from the same address, as in an office.
    Busy,
    /// It is not there.
    Missing,
    Other,
}
/// Why something was not downloaded.
#[derive(Debug, PartialEq)]
pub struct Failed {
    pub why: Why,
    pub text: String,
}
/// What the server answered, from what `curl --fail` says.
fn refused(said: &str) -> Why {
    match said.rsplit_once("returned error: ").map(|x| x.1.trim()) {
        Some("403" | "429") => Why::Busy,
        Some("404" | "410") => Why::Missing,
        _ => Why::Other,
    }
}
impl From<String> for Failed {
    fn from(text: String) -> Failed {
        Failed { why: Why::Other, text }
    }
}
impl From<&str> for Failed {
    fn from(text: &str) -> Failed {
        text.to_string().into()
    }
}
fn curl_with(options: &[&str], url: &str, max: u64, cancel: &AtomicBool, got: &dyn Fn(u64)) -> Result<Vec<u8>, Failed> {
    if !url.starts_with("https://") || url.bytes().any(|b| b <= b' ' || b == b'"') {
        return Err("dirección no válida".into());
    }
    if cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    let exe = curl_path().ok_or("no se encuentra el programa curl para descargar")?;
    let mut c = Command::new(exe);
    // `-q` first: no `.curlrc` can add options (verbose output, other protocols, a proxy).
    c.args(["-q", "--globoff", "--fail", "--silent", "--show-error", "--proto", "=https", "--proto-redir", "=https", "--tlsv1.2"])
        .args(options)
        .arg("--max-filesize")
        .arg(max.to_string())
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        c.creation_flags(0x0800_0000);
    }
    let mut ch = c.spawn().map_err(|e| Failed::from(format!("no se pudo descargar: {e}")))?;
    let (stdout, stderr) = (ch.stdout.take(), ch.stderr.take());
    // Its messages on a thread of their own, so a full pipe can never stop it; only the start
    // is kept.
    let err = std::thread::spawn(move || {
        let mut keep = Vec::new();
        if let Some(mut e) = stderr {
            let mut buf = [0u8; 4096];
            while let Ok(n) = e.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let room = 4096usize.saturating_sub(keep.len());
                keep.extend_from_slice(&buf[..n.min(room)]);
            }
        }
        String::from_utf8_lossy(&keep).into_owned()
    });
    // Cancelling kills it, which ends the read below.
    let ch = Arc::new(Mutex::new(ch));
    let done = Arc::new(AtomicBool::new(false));
    let (ch2, done2) = (ch.clone(), done.clone());
    let watcher = std::thread::scope(|s| {
        let w = s.spawn(move || {
            while !done2.load(Ordering::Relaxed) {
                if cancel.load(Ordering::Relaxed) {
                    if let Ok(mut c) = ch2.lock() {
                        let _ = c.kill();
                    }
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            false
        });
        let mut out = Vec::new();
        let read = stdout.map(|o| {
            let mut o = o.take(max + 1);
            let mut b = vec![0; 1 << 16];
            loop {
                match o.read(&mut b) {
                    Ok(0) => return Ok(()),
                    Ok(n) => out.extend_from_slice(&b[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => return Err(e),
                }
                got(out.len() as u64);
            }
        });
        if out.len() as u64 > max {
            if let Ok(mut c) = ch.lock() {
                let _ = c.kill();
            }
        }
        done.store(true, Ordering::Relaxed);
        (w.join().unwrap_or(false), out, read)
    });
    let (killed, out, read) = watcher;
    let st = ch.lock().map_err(|_| "error interno".to_string())?.wait().map_err(|e| e.to_string())?;
    let err = err.join().unwrap_or_default();
    if killed || cancel.load(Ordering::Relaxed) {
        return Err(CANCELLED.into());
    }
    if out.len() as u64 > max {
        return Err("la descarga es más grande de lo esperado".into());
    }
    if let Some(Err(e)) = read {
        return Err(e.to_string().into());
    }
    match st.code() {
        Some(0) => Ok(out),
        Some(6 | 7) => Err(Failed { why: Why::Unreached, text: "sin conexión: no se puede llegar al servidor de diccionarios".into() }),
        Some(28) => Err("la descarga tardó demasiado o se quedó parada".into()),
        Some(22) => match refused(&err) {
            Why::Busy => Err(Failed { why: Why::Busy, text: "el servidor no admite más descargas por ahora: inténtalo más tarde".into() }),
            why => Err(Failed { why, text: format!("el servidor no tiene ese archivo ({})", err.trim()) }),
        },
        Some(35 | 51 | 58 | 60) => Err("conexión segura rechazada (certificado)".into()),
        Some(63) => Err("la descarga es más grande de lo esperado".into()),
        _ => Err(format!("no se pudo descargar: {}", err.trim()).into()),
    }
}
/// What a cancelled download says.
pub const CANCELLED: &str = "cancelado";
fn curl_path() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        if let Some(r) = std::env::var_os("SystemRoot").map(PathBuf::from).filter(|p| p.is_absolute()) {
            v.push(r.join("System32").join("curl.exe"));
        }
    } else {
        v.extend(["/usr/bin/curl", "/bin/curl", "/usr/local/bin/curl", "/opt/homebrew/bin/curl"].map(PathBuf::from));
        if let Some(p) = std::env::var_os("PATH") {
            v.extend(std::env::split_paths(&p).filter(|d| d.is_absolute()).map(|d| d.join("curl")));
        }
    }
    v.into_iter().find(|p| p.is_file())
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;
