//! Links in a document to files of this computer: which ones can be opened, after asking.
//!
//! The document decides the target, so everything is checked: only documents, pictures, sound and
//! video, never programs or scripts, and nothing that could make this computer talk to another
//! one (on Windows, just looking at `\\server\file` sends the user's credentials there). What is
//! in the text of the target is checked first, then each folder and link on the way before
//! following it, and at the end the file itself.
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Besides the documents this program opens. Nothing that a browser would run (HTML, SVG), nor
/// archives, nor anything with a language inside (PostScript).
const OTHERS: &[&str] = &[
    "pdf", "txt", "md", "epub", "png", "jpg", "jpeg", "gif", "bmp", "webp", "tif", "tiff", "heic", "avif", "mp3", "wav", "ogg", "oga", "opus", "flac", "m4a", "aac", "mp4", "m4v", "mov", "mkv", "webm", "avi", "mpg", "mpeg", "ogv",
];
const MAX_LINKS: usize = 40;

/// The address of a link as it is read in a dialog: one to a file, with its spaces.
pub fn seen(address: &str) -> String {
    if !ooxml::is_safe_link(address) && ooxml::is_file_link(address) { address.replace("%20", " ") } else { address.to_string() }
}
/// What was written in a dialog that began with `was`, as it is kept: what was not touched stays as it came.
pub fn written(typed: &str, was: &str) -> String {
    let typed = typed.trim();
    if !was.is_empty() && typed == seen(was).trim() {
        was.to_string()
    } else if !ooxml::is_safe_link(typed) && ooxml::is_file_link(typed) {
        typed.replace(' ', "%20")
    } else {
        typed.to_string()
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum Refusal {
    /// It is not something that points to a file.
    NotAFile,
    Kind,
    Network,
    /// A name with tricks: control characters, streams, devices…
    Name,
    /// Relative to a document that has not been saved.
    NoFolder,
    Missing,
    /// What it has inside is a program, whatever it is called.
    Program,
    /// Its path does not fit in the question.
    Long,
}
impl Refusal {
    pub fn message(&self) -> &'static str {
        match self {
            Refusal::NotAFile => "Este enlace no se abre por seguridad",
            Refusal::Kind => "Este enlace no se abre por seguridad: solo se abren documentos, imágenes, sonido y vídeo",
            Refusal::Network => "Este enlace no se abre por seguridad: lleva a otro equipo de la red",
            Refusal::Name => "Este enlace no se abre por seguridad: la ruta no es normal",
            Refusal::NoFolder => "Guarda antes el documento: el enlace depende de su carpeta",
            Refusal::Missing => "El archivo del enlace no existe",
            Refusal::Program => "Este enlace no se abre por seguridad: el archivo es un programa",
            Refusal::Long => "Este enlace no se abre por seguridad: la ruta es demasiado larga para enseñarla entera",
        }
    }
}

fn extension(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}
/// Whether this program opens it, and not another one.
pub fn own(p: &Path) -> bool {
    crate::component::all_extensions().contains(&extension(p).as_str())
}
fn allowed(p: &Path) -> bool {
    // A web page can carry scripts: it is only opened by hand.
    if matches!(extension(p).as_str(), "html" | "htm" | "xhtml") {
        return false;
    }
    own(p) || OTHERS.contains(&extension(p).as_str())
}

/// Files whose tables a workbook reads again: only as data, after its path has been accepted.
pub const DATA: &[&str] = &["html", "htm", "xhtml", "xml", "rss", "atom", "gpx", "kml"];
fn is_data(p: &Path) -> bool {
    DATA.contains(&extension(p).as_str())
}

/// `%20` and the like, only once.
fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(h), Some(l)) => {
                o.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, ..) => {
                o.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(o).ok()
}
fn is_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}
/// Names that Windows takes for devices, with any extension.
fn is_device(name: &str) -> bool {
    let n = name.split('.').next().unwrap_or("").trim_end().to_uppercase();
    matches!(n.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$") || ["COM", "LPT"].iter().any(|p| n.strip_prefix(p).is_some_and(|d| matches!(d.chars().next(), Some('0'..='9' | '¹' | '²' | '³')) && d.chars().count() == 1))
}
/// Names that on Windows are not what they seem: streams, devices, and those that lose their end.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn bad_on_windows(n: &str) -> bool {
    n.contains([':', '*', '?', '"', '<', '>', '|', '\\']) || n.ends_with(['.', ' ']) || is_device(n)
}
/// Characters that are not seen or that change the order of the others.
pub fn is_hidden_mark(c: char) -> bool {
    c.is_control() || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}') || (0xfff9..=0xfffb).contains(&(c as u32))
}

/// The path in a target, with `/` between folders, from what it says alone: nothing is touched.
#[cfg(test)]
fn parse(target: &str, windows: bool) -> Result<String, Refusal> {
    parse_as(target, windows, allowed)
}
fn parse_as(target: &str, windows: bool, kind: fn(&Path) -> bool) -> Result<String, Refusal> {
    let t = target.trim();
    if t.is_empty() || t.len() > 4096 || t.starts_with('#') {
        return Err(Refusal::NotAFile);
    }
    let lower = t.get(..5).map(str::to_ascii_lowercase);
    let from_url = lower.as_deref() == Some("file:");
    let raw = if from_url { &t[5..] } else { t };
    if !from_url && !is_drive(raw) {
        // Any other scheme: `javascript:`, `smb:`, `ms-word:`…
        let head = raw.split(['/', '\\', '#', '?']).next().unwrap_or("");
        if head.contains(':') {
            return Err(Refusal::NotAFile);
        }
    }
    let raw = raw.split('#').next().unwrap_or("");
    let s = decode(raw).ok_or(Refusal::Name)?.replace('\\', "/");
    if s.chars().any(is_hidden_mark) {
        return Err(Refusal::Name);
    }
    let mut s = s.as_str();
    if from_url {
        // `file:///folder/x`, `file:/folder/x` or `file://localhost/folder/x`; anything else in
        // the place of the host, even empty after it, is another computer.
        if let Some(r) = s.strip_prefix("//") {
            let host = r.split('/').next().unwrap_or("");
            if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
                return Err(Refusal::Network);
            }
            s = &r[host.len()..];
        }
        // `/C:/folder/x`
        if s.get(1..).is_some_and(is_drive) {
            s = &s[1..];
        }
    }
    if s.starts_with("//") {
        return Err(Refusal::Network);
    }
    let (drive, rest) = if is_drive(s) { s.split_at(2) } else { ("", s) };
    // A drive only means something on Windows, and there with its folder: `C:x` depends on
    // where the program is, and `/x` on the drive in use.
    let whole = windows && rest.starts_with('/');
    if drive.is_empty() == whole {
        return Err(Refusal::Name);
    }
    if rest.starts_with("//") {
        return Err(Refusal::Name);
    }
    let mut last = "";
    for n in rest.split('/').filter(|n| !n.is_empty() && *n != ".") {
        last = n;
        if n == ".." {
            continue;
        }
        // Windows drops the final dots and spaces: `x.exe .` would be `x.exe`.
        if n.contains([':', '*', '?', '"', '<', '>', '|']) || n.ends_with(['.', ' ']) || is_device(n) {
            return Err(Refusal::Name);
        }
    }
    if last.is_empty() || last == ".." || !kind(Path::new(last)) {
        return Err(Refusal::Kind);
    }
    Ok(s.to_string())
}

/// Folders that bring files from other computers just by looking into them, or that are not of files.
#[cfg(unix)]
fn special(p: &Path) -> bool {
    ["/net", "/proc", "/dev", "/sys", "/afs", "/misc", "/Network"].iter().any(|d| p.starts_with(d)) || p.components().any(|c| matches!(c.as_os_str().to_str(), Some("gvfs" | ".gvfs")))
}
#[cfg(not(unix))]
fn special(_: &Path) -> bool {
    false
}

/// Goes to the file folder by folder, looking at each link before following it.
/// `by_name` says that `remote` does not touch the path: then it goes before anything else.
/// Otherwise it follows links itself, so it is only asked about what is not one; the folder it
/// is in has already been looked at.
fn resolve(path: &Path, remote: &dyn Fn(&Path) -> bool, by_name: bool) -> Result<PathBuf, Refusal> {
    let mut left: Vec<PathBuf> = path.components().rev().map(|c| PathBuf::from(c.as_os_str())).collect();
    let mut at = PathBuf::new();
    let mut links = 0;
    while let Some(c) = left.pop() {
        match c.components().next() {
            Some(Component::ParentDir) => {
                at.pop();
                continue;
            }
            Some(Component::CurDir) | None => continue,
            Some(Component::Prefix(_)) => {
                at.push(&c);
                continue;
            }
            Some(Component::RootDir) => at.push(&c),
            Some(Component::Normal(_)) => at.push(&c),
        }
        if special(&at) || by_name && remote(&at) {
            return Err(Refusal::Network);
        }
        let m = at.symlink_metadata().map_err(|_| Refusal::Missing)?;
        if m.file_type().is_symlink() {
            links += 1;
            // On Windows a link can lead to a server: they are not followed.
            if cfg!(windows) || links > MAX_LINKS {
                return Err(Refusal::Name);
            }
            let to = std::fs::read_link(&at).map_err(|_| Refusal::Missing)?;
            at.pop();
            if to.is_absolute() {
                at = PathBuf::new();
            }
            left.extend(to.components().rev().map(|c| PathBuf::from(c.as_os_str())));
        } else if !by_name && remote(&at) {
            return Err(Refusal::Network);
        }
    }
    Ok(at)
}

/// Starts like a program or a launcher.
fn is_program(b: &[u8]) -> bool {
    let start = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b);
    let magics: [&[u8]; 10] = [b"#!", b"\x7fELF", b"MZ", b"\xfe\xed\xfa\xce", b"\xfe\xed\xfa\xcf", b"\xce\xfa\xed\xfe", b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"L\0\0\0\x01\x14\x02\0", b"\0asm"];
    magics.iter().any(|m| start.starts_with(m)) || String::from_utf8_lossy(start).to_ascii_lowercase().contains("[desktop entry]")
}

/// The file a link leads to, if it can be opened. `base` is the folder of the document.
pub fn check(target: &str, base: Option<&Path>) -> Result<PathBuf, Refusal> {
    check_with(target, base, &crate::platform::is_remote)
}
/// The path of a page or an XML that is read as data and never opened, whole and from what the target
/// says alone: nothing is touched. It is what is shown before `check_data` reads that same path, so
/// one that goes up from where it seems to be is not taken.
pub fn data_path(target: &str) -> Result<PathBuf, Refusal> {
    let s = parse_as(target, cfg!(windows), is_data)?;
    let p = Path::new(&s);
    if !p.is_absolute() || p.components().any(|c| c == Component::ParentDir) {
        return Err(Refusal::Name);
    }
    Ok(p.components().collect())
}
pub fn check_data(p: &Path) -> Result<PathBuf, Refusal> {
    verify(p, &crate::platform::is_remote, is_data)
}
fn check_with(target: &str, base: Option<&Path>, remote: &dyn Fn(&Path) -> bool) -> Result<PathBuf, Refusal> {
    let p = PathBuf::from(parse_as(target, cfg!(windows), allowed)?);
    let p = if p.is_absolute() { p } else { base.filter(|b| b.is_absolute()).ok_or(Refusal::NoFolder)?.join(p) };
    verify(&p, remote, allowed)
}
/// The file itself, once followed.
fn verify(p: &Path, remote: &dyn Fn(&Path) -> bool, kind: fn(&Path) -> bool) -> Result<PathBuf, Refusal> {
    let real = resolve(p, remote, cfg!(not(target_os = "macos")))?;
    // A link can have another name than the file.
    if !kind(&real) {
        return Err(Refusal::Kind);
    }
    if !real.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(Refusal::Kind);
    }
    let mut b = vec![];
    std::fs::File::open(&real).and_then(|f| f.take(4096).read_to_end(&mut b)).map_err(|_| Refusal::Missing)?;
    if is_program(&b) {
        return Err(Refusal::Program);
    }
    Ok(real)
}

/// The mount table of Linux: whether the file system where `p` is comes from another computer.
/// The path itself is not touched. If it is not known, it counts as if it did.
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
pub fn remote_in(table: &str, p: &Path) -> bool {
    let mut best: Option<(usize, &str)> = None;
    for l in table.lines() {
        let Some((a, b)) = l.split_once(" - ") else { continue };
        let (Some(point), Some(kind)) = (a.split(' ').nth(4), b.split(' ').next()) else { continue };
        let point = unescape(point);
        // The last one mounted on the same place is the one that is seen.
        if p.starts_with(&point) && best.is_none_or(|m| point.len() >= m.0) {
            best = Some((point.len(), kind));
        }
    }
    let Some((_, k)) = best else { return true };
    k.starts_with("nfs") || k.starts_with("smb") || k.starts_with("fuse.") || matches!(k, "cifs" | "fuse" | "afs" | "ceph" | "9p" | "coda" | "ncpfs" | "davfs" | "autofs" | "lustre" | "beegfs" | "ocfs2" | "gfs2")
}
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn unescape(s: &str) -> String {
    [("\\040", " "), ("\\011", "\t"), ("\\012", "\n"), ("\\134", "\\")].iter().fold(s.to_string(), |s, (a, b)| s.replace(a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file is read with its spaces and kept as an address; what nobody touched, as it came.
    #[test]
    fn read_and_kept() {
        for (was, read) in [("sub%20dir/a%20b.pdf", "sub dir/a b.pdf"), ("a b.pdf", "a b.pdf"), ("file:///x/a%2520b%23.pdf", "file:///x/a%2520b%23.pdf"), ("https://a.example/x%20y", "https://a.example/x%20y"), ("mailto:ana@a.example?subject=a%20b", "mailto:ana@a.example?subject=a%20b")] {
            assert_eq!((seen(was).as_str(), written(read, was).as_str()), (read, was));
        }
        assert_eq!(written(" other dir/c.pdf ", "a%20b.pdf"), "other%20dir/c.pdf");
        assert_eq!(written("https://a.example/x y", ""), "https://a.example/x y");
    }

    /// What is shown is what is read, or it is not read.
    #[cfg(unix)]
    #[test]
    fn the_path_of_data() {
        for (t, r) in [
            ("file:///home/u/a.html#/otra/carpeta/b.html", Ok("/home/u/a.html")),
            ("file:///home/u/a%23/b.html", Ok("/home/u/a#/b.html")),
            ("file:///home/u/a.html%23/b.html", Ok("/home/u/a.html#/b.html")),
            ("file://localhost/home/u/./b.html", Ok("/home/u/b.html")),
            ("FILE:/home//u/b.html", Ok("/home/u/b.html")),
            ("file:\\home\\u\\b.html", Ok("/home/u/b.html")),
            ("file:///home/u%5Cb.html", Ok("/home/u/b.html")),
            ("file:///home/a%2520b.html", Ok("/home/a%20b.html")),
            ("file:///home/u/../v/b.html", Err(Refusal::Name)),
            ("file:///home/u/%2e%2e/v/b.html", Err(Refusal::Name)),
            ("file:///home/u/..%5Cv/b.html", Err(Refusal::Name)),
            ("u/b.html", Err(Refusal::Name)),
            ("file:///home/%E2%80%AElmth.html", Err(Refusal::Name)),
            ("file:///home/a%0Ab.html", Err(Refusal::Name)),
            ("file:///home/u/b.html#x/../../c.html", Ok("/home/u/b.html")),
            ("file://server/u/b.html", Err(Refusal::Network)),
            ("file://localhost%2Fserver/b.html", Ok("/server/b.html")),
            ("file:///home/u/b.docx", Err(Refusal::Kind)),
        ] {
            assert_eq!(data_path(t), r.map(PathBuf::from), "{t}");
        }
    }
    #[test]
    fn what_the_target_says() {
        use Refusal::*;
        let unix = |t: &str| parse(t, false);
        for (t, r) in [
            ("a.docx", "a.docx"),
            ("../otra%20carpeta/a.PDF", "../otra carpeta/a.PDF"),
            ("..\\hojas\\b.xlsx#Hoja1!A1", "../hojas/b.xlsx"),
            ("file:///home/ana/a.odt", "/home/ana/a.odt"),
            ("FILE:/home/ana/a.odt", "/home/ana/a.odt"),
            ("file://localhost/home/a.png", "/home/a.png"),
            ("/home/ana/c%C3%B1.docx", "/home/ana/cñ.docx"),
        ] {
            assert_eq!(unix(t).as_deref(), Ok(r), "{t}");
        }
        for t in ["\\\\server\\x\\a.docx", "//server/x/a.docx", "file://server/x/a.docx", "file://///server/a.docx", "file:////server/a.docx", "%5C%5Cserver%5Ca.docx", "/%2Fserver/a.docx", "\\/server/a.docx", "\\\\?\\UNC\\server\\a.docx", "\\\\.\\pipe\\a.txt", "file://127.0.0.1/a.docx", "file:\\\\server\\a.docx", "file://user@server/a.docx"] {
            for windows in [false, true] {
                assert_eq!(parse(t, windows), Err(Network), "{t}");
            }
        }
        for t in ["a.exe", "a.docx.exe", "a.sh", "a.desktop", "a", "x/", "..", "a.lnk", "a.html", "a.svg", "a.bat", "a.jar", "a.scf", "a.url", "a.app/", "a.docx/..", "a.docx%2F..%2Fb.exe", "a.docx?.exe"] {
            assert!(matches!(unix(t), Err(Kind | Name)), "{t}");
        }
        for t in ["a.exe:x.docx", "x/a.exe:b.docx", "a.docx::$DATA", "a.docx.", "a.docx%20.", "x/a.docx%00.exe", "a%0A.docx", "nul.txt", "x/CON.docx", "com1.pdf", "a\u{202e}xcod.docx", "x /a.docx", "%FF.docx", "LPT¹.txt"] {
            for windows in [false, true] {
                assert!(matches!(parse(t, windows), Err(Name | NotAFile)), "{t}");
            }
        }
        for t in ["javascript:alert(1)//a.docx", "smb://server/a.docx", "smb:a.docx", "ms-word:ofe|u|https://a/a.docx", "data:x,a.docx", "vnd.x:a.docx", "", "#sitio", "http://a/a.docx"] {
            assert_eq!(unix(t), Err(NotAFile), "{t}");
        }
        // Drives, only on Windows and complete.
        for t in ["C:\\a\\b.docx", "file:///C:/a/b.docx", "file:C:/a/b.docx"] {
            assert_eq!(parse(t, true).as_deref(), Ok("C:/a/b.docx"), "{t}");
            assert_eq!(parse(t, false), Err(Name), "{t}");
        }
        for t in ["C:b.docx", "/a/b.docx", "\\a\\b.docx", "C://server/b.docx", "file:///a/b.docx"] {
            assert!(parse(t, true).is_err(), "{t}");
        }
        assert!(parse("b.docx", true).is_ok() && parse("a\\b.docx", true).is_ok());
    }

    #[test]
    fn what_there_is_on_disk() {
        let t = testdir::TempDir::new("file-link");
        // The temporary folder can be itself behind a link (macOS).
        let base = t.canonicalize().unwrap();
        #[cfg(windows)]
        let base = PathBuf::from(base.to_string_lossy().trim_start_matches(r"\\?\"));
        std::fs::create_dir_all(base.join("d")).unwrap();
        for (n, b) in [("a.pdf", &b"%PDF-1.7"[..]), ("d/b.txt", b"hola"), ("c.pdf", b"#!/bin/sh\n"), ("e.txt", b"\n[Desktop Entry]\nExec=x"), ("f.png", b"MZ\x90"), ("prog.sh", b"hola")] {
            std::fs::write(base.join(n), b).unwrap();
        }
        std::fs::create_dir_all(base.join("carpeta.pdf")).unwrap();
        let go = |s: &str| check_with(s, Some(&base), &|_| false);
        assert_eq!(go("a.pdf"), Ok(base.join("a.pdf")));
        assert_eq!(go("d/../d/b.txt"), Ok(base.join("d").join("b.txt")));
        assert_eq!((go("c.pdf"), go("e.txt"), go("f.png")), (Err(Refusal::Program), Err(Refusal::Program), Err(Refusal::Program)));
        assert_eq!((go("carpeta.pdf"), go("no.pdf")), (Err(Refusal::Kind), Err(Refusal::Missing)));
        assert_eq!(check_with("a.pdf", None, &|_| false), Err(Refusal::NoFolder));
        assert_eq!(check_with("d/b.txt", Some(&base), &|p| p.ends_with("d")), Err(Refusal::Network));
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink("prog.sh", base.join("bueno.pdf")).unwrap();
            symlink("/net/server/a.pdf", base.join("red.pdf")).unwrap();
            symlink("vuelta.pdf", base.join("vuelta.pdf")).unwrap();
            symlink("d", base.join("otra")).unwrap();
            symlink("/dev/zero", base.join("cero.txt")).unwrap();
            assert_eq!(go("bueno.pdf"), Err(Refusal::Kind));
            assert_eq!((go("red.pdf"), go("cero.txt")), (Err(Refusal::Network), Err(Refusal::Network)));
            assert_eq!(go("vuelta.pdf"), Err(Refusal::Name));
            assert_eq!(go("otra/b.txt"), Ok(base.join("d/b.txt")));
        }
    }

    #[test]
    fn mount_table() {
        const T: &str = "21 1 8:1 / / rw - ext4 /dev/sda1 rw\n22 21 0:5 / /mnt/mi\\040nas rw shared:1 - cifs //nas/x rw\n23 21 8:2 / /mnt/disco rw - fuseblk /dev/sdb1 rw\n24 21 0:6 / /home/a/remoto rw - fuse.sshfs a@b: rw\n25 21 0:7 / /mnt/auto rw - autofs x rw\n26 25 0:8 / /mnt/auto rw - ext4 /dev/sdc1 rw";
        for (p, r) in [("/home/a/x.pdf", false), ("/mnt/mi nas/x.pdf", true), ("/mnt/mi nasa.pdf", false), ("/mnt/disco/x", false), ("/home/a/remoto/x", true), ("/mnt/auto/x", false)] {
            assert_eq!(remote_in(T, Path::new(p)), r, "{p}");
        }
        assert!(remote_in("", Path::new("/a")));
    }
    #[cfg(unix)]
    #[test]
    fn links_are_not_followed_to_ask() {
        let t = testdir::TempDir::new("file-link-order");
        let base = std::fs::canonicalize(&*t).unwrap();
        std::fs::create_dir_all(base.join("share")).unwrap();
        std::fs::write(base.join("share/a.pdf"), b"%PDF").unwrap();
        std::os::unix::fs::symlink(base.join("share"), base.join("link")).unwrap();
        let asked = std::cell::RefCell::new(vec![]);
        let remote = |p: &Path| {
            asked.borrow_mut().push(p.to_path_buf());
            p.ends_with("share")
        };
        assert_eq!(resolve(&base.join("link/a.pdf"), &remote, false), Err(Refusal::Network));
        assert!(!asked.borrow().iter().any(|p| p.is_symlink() || p.ends_with("a.pdf")), "{asked:?}");
        assert_eq!(resolve(&base.join("link/a.pdf"), &|_| false, false).unwrap(), base.join("share/a.pdf"));
    }
}
