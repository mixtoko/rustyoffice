//! What a file is by its content when its name says something else: a workbook called `.docx`, a page
//! that a web site gave instead of the document. It is opened as what it is, and never written over.
//!
//! It is asked each time that a file is opened, so of a file that is what it says only its first 4 KB
//! are read; the rest is for those that look odd.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;

/// What is read of a file to know what it is.
pub const HEAD: u64 = 4096;

/// Files that are not what they are called, with the extension they should have. Those of the open tabs have
/// to stay, or they would be saved as what they are not: it only grows with files like that.
static REALLY: Mutex<Vec<(PathBuf, &'static str)>> = Mutex::new(Vec::new());
/// There is some: without them nobody waits for the list.
static ANY: AtomicBool = AtomicBool::new(false);

fn all() -> std::sync::MutexGuard<'static, Vec<(PathBuf, &'static str)>> {
    REALLY.lock().unwrap_or_else(|e| e.into_inner())
}
/// The extension that the file should have, if it was seen that its own is not right. The file is not read.
pub fn really(p: &Path) -> Option<&'static str> {
    ANY.load(SeqCst).then(|| all().iter().find(|x| x.0 == p).map(|x| x.1)).flatten()
}
/// Something else has been written there.
pub fn forget(p: &Path) {
    if ANY.load(SeqCst) {
        all().retain(|x| x.0 != p);
    }
}
/// The same, looking at the file. One that cannot be read is what it was.
pub fn look(p: &Path) -> Option<&'static str> {
    let Some(b) = head(p) else { return really(p) };
    let is = what(p, &b);
    forget(p);
    if let Some(e) = is {
        ANY.store(true, SeqCst);
        all().push((p.to_path_buf(), e));
    }
    is
}
/// The first bytes of a file; `None` if it cannot be read. What is not a file, as a pipe, is not opened: it would wait.
pub fn head(p: &Path) -> Option<Vec<u8>> {
    if !std::fs::metadata(p).ok()?.is_file() {
        return None;
    }
    let mut b = vec![];
    std::fs::File::open(p).and_then(|f| f.take(HEAD).read_to_end(&mut b)).ok()?;
    Some(b)
}
/// One of those that Office and LibreOffice leave beside an open document, to say who has it.
pub fn is_mark(p: &Path) -> bool {
    p.file_name().is_some_and(|n| {
        let n = n.to_string_lossy();
        n.starts_with("~$") || n.starts_with(".~lock.") && n.ends_with('#')
    })
}

/// What the first bytes of a file say.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Is {
    Zip,
    /// Of old Office.
    Compound,
    Pdf,
    Rtf,
    Picture(&'static str),
    Page,
    Text,
    Other,
}
pub fn is(b: &[u8]) -> Is {
    const PICTURES: [(&[u8], &str); 7] = [(b"\x89PNG\r\n\x1a\n", "png"), (b"\xff\xd8\xff", "jpg"), (b"GIF87a", "gif"), (b"GIF89a", "gif"), (b"II*\0", "tif"), (b"MM\0*", "tif"), (b"BM", "bmp")];
    if b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") {
        return Is::Zip;
    }
    if b.starts_with(&binary::CFB_MAGIC) {
        return Is::Compound;
    }
    if pdf_import::is_pdf(b, false) {
        return Is::Pdf;
    }
    if binary::rtf::is_rtf(b) {
        return Is::Rtf;
    }
    if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        return Is::Picture("webp");
    }
    if let Some(x) = PICTURES.iter().find(|x| b.starts_with(x.0)) {
        // A text may begin with these two letters: in a picture there are zeros after them.
        if x.1 != "bmp" || b.get(6..10) == Some(&[0; 4]) {
            return Is::Picture(x.1);
        }
    }
    if !is_text(b) {
        return Is::Other;
    }
    if spreadsheet::brought::is_page_inside(b) {
        return Is::Page;
    }
    let s = String::from_utf8_lossy(&b[..b.len().min(1024)]).to_ascii_lowercase();
    let s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if s.starts_with("<svg") || s.starts_with('<') && s.contains("<svg") {
        return Is::Picture("svg");
    }
    // Of a program, and not to be read by people.
    if s.starts_with("<?xml") { Is::Other } else { Is::Text }
}
/// Something that somebody could read, in any of the usual encodings.
fn is_text(b: &[u8]) -> bool {
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        return b.len() > 2;
    }
    if b.is_empty() || b.iter().any(|c| *c < 32 && !matches!(c, b'\t' | b'\n' | b'\r' | 12 | 27) || *c == 127) {
        return false;
    }
    match std::str::from_utf8(b) {
        Ok(_) => true,
        // Cut in the middle of a letter.
        Err(e) if e.error_len().is_none() => true,
        // With an encoding of one byte, most of its letters are still those without accents.
        Err(_) => b.iter().filter(|c| **c >= 128).count() * 10 < b.len() * 3,
    }
}
/// The extension of a ZIP of a document, by the names of its parts that are at the start of the file.
fn of_zip(b: &[u8]) -> Option<&'static str> {
    if let Some(k) = b.starts_with(b"PK\x03\x04").then(|| b.get(30..38) == Some(b"mimetype")).filter(|x| *x).and_then(|_| odf::kind(b)) {
        return Some(of_odf(k));
    }
    memchr::memmem::find_iter(b, b"PK\x03\x04").find_map(|i| of_part(b.get(i + 30..)?))
}
fn of_part(name: &[u8]) -> Option<&'static str> {
    [(&b"word/"[..], "docx"), (b"xl/", "xlsx"), (b"ppt/", "pptx")].iter().find(|x| name.starts_with(x.0)).map(|x| x.1)
}
fn of_odf(k: odf::Kind) -> &'static str {
    match k {
        odf::Kind::Text => "odt",
        odf::Kind::Sheet => "ods",
        odf::Kind::Presentation => "odp",
        odf::Kind::Drawing => "odg",
    }
}
/// The same with the list of all its parts. If it has the main ones of several programs, it is what its name says.
fn of_whole_zip(p: &Path, own: u8) -> Option<&'static str> {
    let mut q = ooxml::Package::open(p).ok()?;
    let all = [("word/document.xml", "docx"), ("xl/workbook.xml", "xlsx"), ("xl/workbook.bin", "xlsb"), ("ppt/presentation.xml", "pptx")];
    let mut there = all.iter().filter(|x| q.exists(x.0)).map(|x| x.1).collect::<Vec<_>>();
    there.sort_by_key(|e| family(e) != own);
    if let Some(e) = there.first() {
        return Some(e);
    }
    let m = q.head("mimetype", 100).ok()?;
    let m = String::from_utf8_lossy(&m);
    let m = m.trim().strip_prefix("application/vnd.oasis.opendocument.")?;
    [("text", "odt"), ("spreadsheet", "ods"), ("presentation", "odp"), ("graphics", "odg")].iter().find(|x| m.starts_with(x.0)).map(|x| x.1)
}
fn of_compound(p: &Path) -> Option<&'static str> {
    std::fs::metadata(p).ok().filter(|m| m.len() <= binary::MAX_FILE as u64)?;
    Some(match binary::kind(&std::fs::read(p).ok()?)? {
        binary::Kind::Text => "doc",
        binary::Kind::Sheet => "xls",
        binary::Kind::Presentation => "ppt",
        // It is not known until it is open, and most are what they say.
        binary::Kind::Encrypted => return None,
    })
}
/// The program of a document by its extension: one saved by one of the kinds of the same program is no surprise.
fn family(e: &str) -> u8 {
    match e {
        "docx" | "docm" | "dotx" | "dotm" => 1,
        "xlsx" | "xlsm" | "xltx" | "xltm" => 2,
        "pptx" | "pptm" | "ppsx" | "ppsm" | "potx" | "potm" => 3,
        "odt" | "ott" | "odm" => 4,
        "ods" | "ots" => 5,
        "odp" | "otp" => 6,
        "odg" | "otg" => 7,
        _ => 0,
    }
}
/// The extension that a file should have, if it is of another kind than its own and it can be opened.
fn what(p: &Path, b: &[u8]) -> Option<&'static str> {
    if b.is_empty() || is_mark(p) {
        return None;
    }
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (ext, own) = (ext.as_str(), family(&ext));
    // What it has if it is what it says, and what a text would be.
    let is = is(b);
    let sheet = matches!(ext, "xlsx" | "xlsm" | "xltx" | "xltm" | "ods" | "ots" | "xls" | "xlt" | "xlsb");
    // Before it there may be a lot of style.
    let table = || {
        let mut b = vec![];
        std::fs::File::open(p).and_then(|f| f.take(1 << 20).read_to_end(&mut b)).is_ok() && memchr::memmem::find(&b.to_ascii_lowercase(), b"<table").is_some()
    };
    let zip = || match of_zip(b) {
        Some(e) if own != 0 && family(e) == own => None,
        Some(e) if own == 0 => Some(e),
        // One part of another program is not enough: some leave theirs in what they write.
        e => of_whole_zip(p, own).or(e).filter(|e| own == 0 || family(e) != own),
    };
    let modern = |t: &'static str| match is {
        Is::Zip => zip(),
        Is::Compound => of_compound(p),
        Is::Pdf => Some("pdf"),
        Is::Rtf => Some("rtf"),
        Is::Picture(e) => Some(e),
        // As those that programs give called .xls.
        Is::Page if sheet && table() => Some("xls"),
        Is::Page => Some("html"),
        Is::Text => Some(t),
        Is::Other => None,
    };
    match ext {
        _ if own != 0 => modern(if sheet { "csv" } else { "txt" }),
        "csv" | "tsv" | "tab" => match is {
            Is::Text | Is::Other => None,
            Is::Page => table().then_some("xls"),
            // Read as a text it would be a sheet of nonsense.
            Is::Zip => zip().or(Some("zip")),
            _ => modern("csv"),
        },
        _ if document::plain::Format::from_extension(ext).is_some() => match is {
            Is::Text | Is::Other | Is::Page | Is::Picture("svg") => None,
            _ => modern("txt"),
        },
        _ if crate::ui::IMAGE_EXTENSIONS.contains(&ext) => match is {
            Is::Text | Is::Other | Is::Picture(_) => None,
            Is::Page if ext == "svg" => None,
            _ => modern("txt"),
        },
        // Something may come before its first bytes.
        "pdf" if pdf_import::is_pdf(b, true) => None,
        "pdf" | "rtf" if is == Is::Pdf || is == Is::Rtf => modern("txt").filter(|e| *e != ext),
        "pdf" | "rtf" => modern("txt"),
        "fodt" | "fods" | "fodp" | "fodg" => match is {
            Is::Text | Is::Other | Is::Page | Is::Picture("svg") => None,
            _ => modern("txt"),
        },
        // These have always been anything inside, and they are not written over.
        "doc" | "dot" | "xls" | "xlt" | "xlsb" | "ppt" | "pps" | "pot" => match is {
            Is::Picture(_) | Is::Text => modern(if sheet { "csv" } else { "txt" }),
            Is::Page if !sheet => Some("html"),
            Is::Page if !table() => Some("html"),
            _ => None,
        },
        // Some are pages or texts inside, and are of use only to their own program.
        _ if crate::ui::trouble::is_known(ext) => None,
        // Nobody knows what it is: what is known by its content goes on without its name.
        _ => match is {
            Is::Picture(_) | Is::Text | Is::Page => modern("txt"),
            _ => None,
        },
    }
}
/// What it is, for whoever opened it: it goes after «es».
pub fn said(e: &str) -> &'static str {
    match e {
        "docx" | "doc" => "un documento de Word",
        "xlsx" | "xls" | "xlsb" => "una hoja de cálculo de Excel",
        "pptx" | "ppt" => "una presentación de PowerPoint",
        "odt" => "un texto de OpenDocument",
        "ods" => "una hoja de cálculo de OpenDocument",
        "odp" => "una presentación de OpenDocument",
        "odg" => "un dibujo de OpenDocument",
        "pdf" => "un PDF",
        "rtf" => "un documento RTF",
        "html" => "una página web",
        "csv" => "una lista de texto (CSV)",
        "txt" => "un archivo de texto",
        _ => "una imagen",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(d: &testdir::TempDir, name: &str, b: &[u8]) -> Option<&'static str> {
        let p = d.join(name);
        std::fs::write(&p, b).unwrap();
        let r = look(&p);
        assert_eq!(really(&p), r, "{name}");
        r
    }
    fn blank(k: odf::Kind) -> Vec<u8> {
        crate::formats::blank(k).unwrap()
    }

    #[test]
    fn what_is_what_it_says_is_left_alone() {
        let d = testdir::TempDir::new("misnamed-right");
        let (w, x, s) = (blank(odf::Kind::Text), blank(odf::Kind::Sheet), blank(odf::Kind::Presentation));
        let odt = odf::text::from_docx(&w).unwrap().bytes;
        for (names, b) in [
            (&["a.docx", "a.docm", "a.dotx", "a.DOCX", "a.doc", "a"][..], &w[..]),
            (&["a.xlsx", "a.xltm", "a.xls"], &x),
            (&["a.pptx", "a.ppsx", "a.ppt"], &s),
            (&["a.odt", "a.ott", "a.doc", "a.zzz"], &odt),
            (&["a.csv", "a.tsv"], b"a;b\n1;2\n"),
            (&["a.txt", "a.md", "a.log", "a.html"], b"hello"),
            (&["a.html", "a.txt"], b"<html><body>x"),
            (&["a.pdf"], b"junk\n%PDF-1.4\n"),
            (&["a.rtf", "a.doc"], b"{\\rtf1 x}"),
            (&["a.png", "a.jpg"], b"\x89PNG\r\n\x1a\n...."),
            (&["a.svg"], b"<?xml version='1.0'?><svg xmlns='http://www.w3.org/2000/svg'/>"),
            (&["a.fodt", "a.xls"], b"<?xml version='1.0'?><office:document/>"),
            (&["a.xls"], b"<html><table><tr><td>1"),
            (&["a.docx", "a.csv", "a.zzz"], b""),
            (&["a.docx", "a.pages"], b"\0\x01\x02\x03"),
            (&["~$a.docx", ".~lock.a.odt#"], b",ana,pc,1;"),
        ] {
            for n in names {
                assert_eq!(seen(&d, n, b), None, "{n}");
            }
        }
        // One that is not there, and a folder.
        assert_eq!((look(&d.join("no.docx")), look(d.path())), (None, None));
    }
    #[test]
    fn what_is_something_else() {
        let d = testdir::TempDir::new("misnamed-wrong");
        let (w, x, s) = (blank(odf::Kind::Text), blank(odf::Kind::Sheet), blank(odf::Kind::Presentation));
        let odt = odf::text::from_docx(&w).unwrap().bytes;
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend("año".encode_utf16().flat_map(u16::to_le_bytes));
        for (name, b, e) in [
            ("a.docx", &x[..], "xlsx"),
            ("a.xlsx", &w, "docx"),
            ("a.docx", &s, "pptx"),
            ("a.docx", &odt, "odt"),
            ("a.odt", &w, "docx"),
            ("a.csv", &x, "xlsx"),
            ("a.txt", &w, "docx"),
            ("a.png", &w, "docx"),
            ("a.pdf", &w, "docx"),
            ("a.csv", b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0", "zip"),
            ("a.docx", b"%PDF-1.7\n", "pdf"),
            ("a.rtf", b"%PDF-1.7\n", "pdf"),
            ("a.docx", b"{\\rtf1 x}", "rtf"),
            ("a.docx", b"<!DOCTYPE html><html>", "html"),
            ("a.pdf", b"\n <html><head>", "html"),
            ("a.doc", b"<html><body>", "html"),
            ("a.xlsx", b"<html><table>", "xls"),
            ("a.xlsx", b"<html><p>", "html"),
            ("a.docx", b"\x89PNG\r\n\x1a\n....", "png"),
            ("a.pptx", b"\xff\xd8\xff\xe0", "jpg"),
            ("a.docx", b"just a text", "txt"),
            ("a.docx", b"caf\xe9 con leche", "txt"),
            ("a.docx", &utf16, "txt"),
            ("a.xls", b"a\tb\n1\t2\n", "csv"),
            ("a.xlsx", b"a;b\n1;2\n", "csv"),
            ("a.zzz", b"BMW and other cars", "txt"),
        ] {
            assert_eq!(seen(&d, name, b), Some(e), "{name}");
        }
        // Another file in its place.
        assert_eq!(seen(&d, "a.docx", &w), None);
    }
    /// Its parts are beyond what is read at first, or it has another one inside.
    #[test]
    fn a_zip_with_its_document_far_away() {
        use std::io::Write;
        let d = testdir::TempDir::new("misnamed-far");
        let zip = |parts: &[(&str, &[u8])]| {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
            let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            for (n, b) in parts {
                z.start_file(*n, o).unwrap();
                z.write_all(b).unwrap();
            }
            z.finish().unwrap().into_inner()
        };
        let far = zip(&[("a.bin", &[7; 9000][..]), ("xl/workbook.xml", b"<a/>")]);
        assert_eq!((seen(&d, "a.docx", &far), seen(&d, "a.xlsx", &far)), (Some("xlsx"), None));
        let inside = zip(&[("word/embeddings/a.xlsx", &zip(&[("xl/workbook.xml", &b"<a/>"[..])])[..]), ("word/document.xml", b"<a/>")]);
        assert_eq!((seen(&d, "b.docx", &inside), seen(&d, "b.xlsx", &inside)), (None, Some("docx")));
        assert_eq!(seen(&d, "c.docx", &zip(&[("photo.txt", &b"x"[..])])), None);
        // Something of another program before its own parts, and even its main one.
        let mixed = zip(&[("word/footnotes.xml", &b"<a/>"[..]), ("xl/workbook.xml", b"<a/>")]);
        assert_eq!((seen(&d, "d.xlsx", &mixed), seen(&d, "d.pptx", &mixed)), (None, Some("xlsx")));
        let both = zip(&[("word/document.xml", &b"<a/>"[..]), ("xl/workbook.xml", b"<a/>")]);
        assert_eq!((seen(&d, "e.xlsx", &both), seen(&d, "e.docx", &both)), (None, None));
    }
    /// Whatever there is, it is known at once.
    #[test]
    fn nothing_takes_long() {
        let d = testdir::TempDir::new("misnamed-hostile");
        let t = testdir::CpuTimer::start();
        let long = |s: &[u8]| s.repeat((8 << 20) / s.len());
        for b in [long(b"PK\x03\x04"), long(b"<"), long(b" "), long(b"<!--"), [&binary::CFB_MAGIC[..], &long(b"\xff\xff\xff\xfe")].concat(), long(b"\xff\xfe"), long(b"{\\rtf"), long(b"\0")] {
            for n in ["a.docx", "a.xlsx", "a.csv", "a.pdf", "a.zzz", "a.png", "a.txt"] {
                seen(&d, n, &b);
            }
        }
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    }
}
