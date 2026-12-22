//! File formats: what each file is by its content, and translation of OpenDocument and of the
//! legacy binary Office formats.
//!
//! The engines only understand OOXML. ODT, ODS and ODP are translated in memory when opened and
//! when editing starts, and back when saving to an OpenDocument file. Legacy .doc, .xls and .ppt
//! are only read: saving one offers the modern format instead.
use ooxml::Package;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Marker at the start of a read failure: it is not an error, the file has to be viewed outside.
pub const FOREIGN: char = '\u{1}';
pub fn foreign(e: &str) -> Option<String> {
    e.strip_prefix(FOREIGN).map(String::from)
}

const FLAT_ODF: &[&str] = &["fodt", "fods", "fodp", "fodg"];

/// Legacy binary formats: read, never written.
const OLD: &[&str] = &["doc", "dot", "xls", "xlt", "xlsb", "ppt", "pps", "pot"];
pub fn legacy(p: &Path) -> bool {
    OLD.contains(&extension(p).as_str())
}

/// Rich Text Format, by content: read like the legacy formats. Writing it is an export that
/// loses things, so saving offers DOCX.
fn is_rtf(p: &Path) -> bool {
    let mut begin = vec![];
    std::fs::File::open(p).and_then(|f| f.take(128).read_to_end(&mut begin)).is_ok() && binary::rtf::is_rtf(&begin)
}
/// Formats the app opens but does not save its edits to.
pub fn read_only(p: &Path) -> bool {
    legacy(p) || matches!(extension(p).as_str(), "rtf" | "pdf") || pdf(p)
}

/// A PDF, by content: opened in RustyDraw as a drawing, never written over.
/// The header must be at the start, unless the name says `.pdf` (then junk may come before it).
pub fn pdf(p: &Path) -> bool {
    let mut begin = vec![];
    std::fs::File::open(p).and_then(|f| f.take(1024).read_to_end(&mut begin)).is_ok() && pdf_import::is_pdf(&begin, extension(p) == "pdf")
}

/// Plain text, Markdown or a web page: by extension, unless the content is of another format.
pub fn plain(p: &Path) -> Option<document::plain::Format> {
    let f = document::plain::Format::from_extension(&extension(p))?;
    let mut begin = vec![];
    if let Err(e) = std::fs::File::open(p).and_then(|x| x.take(8).read_to_end(&mut begin)) {
        // Deleted while it was open: the name still says how to write it.
        return (e.kind() == std::io::ErrorKind::NotFound).then_some(f);
    }
    let other = [&b"PK\x03\x04"[..], &binary::CFB_MAGIC, b"{\\rtf", b"%PDF-"].iter().any(|m| begin.starts_with(m));
    (!other).then_some(f)
}

/// An empty file with the extension of a document, as a file manager's "New document" leaves
/// it: it opens as a blank document of that kind, as in LibreOffice.
fn empty(p: &Path) -> Option<odf::Kind> {
    if !std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == 0) {
        return None;
    }
    match extension(p).as_str() {
        "odt" | "ott" | "docx" | "docm" | "dotx" | "dotm" => Some(odf::Kind::Text),
        "ods" | "ots" | "xlsx" | "xlsm" | "xltx" | "xltm" => Some(odf::Kind::Sheet),
        "odp" | "otp" | "pptx" | "pptm" | "potx" | "potm" => Some(odf::Kind::Presentation),
        "odg" | "otg" => Some(odf::Kind::Drawing),
        _ => None,
    }
}

/// The OOXML of a blank document of a kind.
fn blank(k: odf::Kind) -> Result<Vec<u8>, String> {
    let mut q = match k {
        odf::Kind::Text => crate::templates::blank_document(&crate::settings::current()),
        odf::Kind::Sheet => crate::templates::blank_workbook(&crate::settings::current()),
        odf::Kind::Presentation => presentation::template::fresh(),
        odf::Kind::Drawing => presentation::template::drawing(),
    };
    q.write().map_err(|e| e.to_string())
}

fn extension(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// OpenDocument type by content (or flat ODF, by its root), or `None` if it is not one.
pub fn odf(p: &Path) -> Option<odf::Kind> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut begin = vec![0u8; 512];
    let n = f.read(&mut begin).ok()?;
    begin.truncate(n);
    if let Some(t) = odf::kind(&begin) {
        return Some(t);
    }
    let ext = extension(p);
    if begin.starts_with(b"PK") && matches!(ext.as_str(), "odt" | "ott" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg") {
        // `mimetype` compressed, or not first: the ZIP has to be opened.
        let m = Package::open(p).ok()?.part("mimetype").ok()?;
        let m = String::from_utf8_lossy(&m);
        return [("text", odf::Kind::Text), ("spreadsheet", odf::Kind::Sheet), ("presentation", odf::Kind::Presentation), ("graphics", odf::Kind::Drawing)]
            .into_iter()
            .find(|(k, _)| m.trim().starts_with(&format!("application/vnd.oasis.opendocument.{k}")))
            .map(|x| x.1);
    }
    if FLAT_ODF.contains(&ext.as_str()) {
        let s = String::from_utf8_lossy(&begin);
        if s.contains("office:document") {
            return Some(match ext.as_str() {
                "fodt" => odf::Kind::Text,
                "fods" => odf::Kind::Sheet,
                "fodg" => odf::Kind::Drawing,
                _ => odf::Kind::Presentation,
            });
        }
    }
    None
}

/// Whether the file is an OLE compound file (legacy Office, or encrypted OOXML).
fn is_compound_file(p: &Path) -> bool {
    let mut begin = [0u8; 8];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut begin)).is_ok() && begin == binary::CFB_MAGIC
}

/// Kind of document by content, for files that are not plain OOXML: OpenDocument or legacy
/// binary. An encrypted OOXML file goes by its extension, so that it opens in the right place and
/// says it has a password.
pub fn kind(p: &Path) -> Option<odf::Kind> {
    if let Some(k) = empty(p) {
        return Some(k);
    }
    if is_compound_file(p) {
        let b = std::fs::read(p).ok().filter(|b| b.len() <= binary::MAX_FILE)?;
        let t = binary::kind(&b)?;
        let legacy = if t == binary::Kind::Encrypted { binary::protected::kind(&b) } else { None };
        return match legacy.unwrap_or(t) {
            binary::Kind::Text => Some(odf::Kind::Text),
            binary::Kind::Sheet => Some(odf::Kind::Sheet),
            binary::Kind::Presentation => Some(odf::Kind::Presentation),
            binary::Kind::Encrypted => Some(match extension(p).as_str() {
                "xls" | "xlt" | "xlsb" | "xlsx" | "xlsm" | "xltx" | "xltm" => odf::Kind::Sheet,
                "ppt" | "pps" | "pot" | "pptx" | "pptm" | "ppsx" | "potx" => odf::Kind::Presentation,
                _ => odf::Kind::Text,
            }),
        };
    }
    if is_rtf(p) {
        return Some(odf::Kind::Text);
    }
    if pdf(p) {
        return Some(odf::Kind::Drawing);
    }
    if extension(p) == "xlsb" {
        return Some(odf::Kind::Sheet);
    }
    odf(p).or_else(|| plain(p).map(|_| odf::Kind::Text))
}

/// An .xlsb as XLSX; any other file, as it is.
fn xlsb(p: &Path, b: Vec<u8>, mut warnings: Vec<String>) -> Result<(Vec<u8>, Vec<String>), String> {
    if extension(p) != "xlsb" || !binary::xlsb::is_xlsb(&b) {
        return Ok((b, warnings));
    }
    let c = binary::xlsb::to_xlsx(&b).map_err(|e| format!("{FOREIGN}{e}"))?;
    warnings.extend(c.warnings);
    Ok((c.bytes, warnings))
}

/// Reads a file as OOXML: the file itself, or its translation if it is OpenDocument; with its warnings.
pub fn read(p: &Path) -> Result<(Vec<u8>, Vec<String>), String> {
    let b = std::fs::read(p).map_err(|e| e.to_string())?;
    if b.is_empty() {
        if let Some(k) = empty(p) {
            return Ok((blank(k)?, vec![]));
        }
    }
    if b.starts_with(&binary::CFB_MAGIC) {
        let mut kind = binary::kind(&b);
        let mut b = b;
        if kind == Some(binary::Kind::Encrypted) {
            if let Some(r) = crate::encrypted::open_office(p, &b) {
                return r.and_then(|(b, w)| xlsb(p, b, w));
            }
            b = crate::encrypted::open_legacy(p, &b)?;
            kind = binary::kind(&b);
        }
        crate::modify::note(|| encryption::modify::Modify::from_legacy(&b));
        let c = match kind {
            Some(binary::Kind::Text) => binary::doc::to_docx(&b),
            Some(binary::Kind::Sheet) => binary::xls::to_xlsx(&b),
            Some(binary::Kind::Presentation) => binary::ppt::to_pptx(&b),
            Some(binary::Kind::Encrypted) | None => Err("No se reconoce el contenido de este archivo.".into()),
        }
        // If the translation fails, LibreOffice may still show it.
        .map_err(|e| format!("{FOREIGN}{e}"))?;
        return Ok((c.bytes, c.warnings));
    }
    if binary::rtf::is_rtf(&b) {
        let c = binary::rtf::to_docx(&b).map_err(|e| format!("{FOREIGN}{e}"))?;
        return Ok((c.bytes, c.warnings));
    }
    if pdf_import::is_pdf(&b, extension(p) == "pdf") {
        return crate::pdf_open::read(p, b);
    }
    match odf(p) {
        None => match plain(p) {
            Some(f) => document::plain::to_docx(&b, f),
            None => xlsb(p, b, vec![]),
        },
        Some(t) => {
            let b = crate::encrypted::open_odf(p, b)?;
            crate::modify::note(|| encryption::modify::Modify::from_odf(&b));
            let c = match t {
                odf::Kind::Text => odf::text::to_docx(&b),
                odf::Kind::Sheet => odf::sheets::to_xlsx(&b),
                odf::Kind::Presentation | odf::Kind::Drawing => odf::slides::to_pptx(&b),
            }
            .map_err(|e| format!("{FOREIGN}{e}"))?;
            Ok((c.bytes, c.warnings))
        }
    }
}

/// OOXML package for the readers: the file as is, or its in-memory translation.
pub fn package(p: &Path) -> Result<(Package, Vec<String>), String> {
    if !translated(p) {
        return Package::open(p).map(|q| (noted(q, p), vec![])).map_err(|e| e.to_string());
    }
    let (before, start) = (crate::kept::stamp(p), std::time::Instant::now());
    let (b, warnings) = read(p)?;
    let b = std::sync::Arc::new(b);
    // One with a password is not left around.
    if odf(p).is_some() && !crate::encrypted::is_known(p) {
        crate::kept::read(p, before, &warnings, &b, start.elapsed());
    } else if translated(p) {
        crate::kept::said(p, before, &warnings);
    }
    Package::from_shared(b).map(|q| (noted(q, p), warnings)).map_err(|e| e.to_string())
}

/// The OOXML of a file that is already open, to start editing it.
pub fn read_again(p: &Path) -> Result<Vec<u8>, String> {
    crate::kept::take(p).map_or_else(|| read(p).map(|x| x.0), Ok)
}

/// A package about to be read by a tab: what it says about changing it is noted, and where it is.
fn noted(mut q: Package, p: &Path) -> Package {
    q.path = Some(p.to_string_lossy().into());
    crate::modify::note(|| encryption::modify::read(&mut q));
    q
}

/// Whether what the tab holds is a translation and not the file itself.
pub fn translated(p: &Path) -> bool {
    extension(p) == "xlsb" || empty(p).is_some() || is_compound_file(p) || is_rtf(p) || odf(p).is_some() || plain(p).is_some() || pdf(p)
}

/// Whether writing to `target` means writing OpenDocument: by the extension or, if it is the tab's
/// own file, by what it was.
pub fn target_kind(target: &Path, own: &Path) -> Option<odf::Kind> {
    match extension(target).as_str() {
        "odt" | "ott" => Some(odf::Kind::Text),
        "ods" | "ots" => Some(odf::Kind::Sheet),
        "odp" | "otp" => Some(odf::Kind::Presentation),
        "odg" | "otg" => Some(odf::Kind::Drawing),
        _ if target == own => odf(own),
        _ => None,
    }
}

/// What has to be written to `target` from the tab's OOXML, and what is lost.
pub fn for_saving(target: &Path, own: &Path, ooxml: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), String> {
    if legacy(target) {
        return Err("los formatos antiguos de Office no se escriben: usa Guardar como".into());
    }
    if FLAT_ODF.contains(&extension(target).as_str()) {
        return Err("no se escribe OpenDocument plano: usa Guardar como para elegir .odt, .ods, .odp u .odg".into());
    }
    if let Some(f) = plain(own).filter(|f| document::plain::Format::from_extension(&extension(target)) == Some(*f)) {
        let before = match std::fs::read(own) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            x => Some(x.map_err(|e| e.to_string())?),
        };
        let mut q = Package::from_bytes(ooxml).map_err(|e| e.to_string())?;
        let d = document::Document::from_package(&mut q).map_err(|e| e.to_string())?;
        let title = target.file_stem().unwrap_or_default().to_string_lossy();
        let (b, warnings) = document::plain::from_document(&d, f, before.as_deref(), &title);
        // What was not understood on opening does not reach the new file either.
        let mut lost = before.and_then(|b| document::plain::to_docx(&b, f).ok()).map(|x| x.1).unwrap_or_default();
        lost.extend(warnings);
        return Ok((b, lost));
    }
    match target_kind(target, own) {
        Some(t) => {
            let c = match t {
                odf::Kind::Text => odf::text::from_docx(&ooxml),
                odf::Kind::Sheet => match spreadsheet::for_ods(&ooxml)? {
                    Some(b) => odf::sheets::from_xlsx(&b),
                    None => odf::sheets::from_xlsx(&ooxml),
                },
                odf::Kind::Presentation => odf::slides::from_pptx(&ooxml),
                odf::Kind::Drawing => odf::slides::from_pptx_drawing(&ooxml),
            }?;
            let mut warnings = c.warnings;
            if t == odf::Kind::Sheet && spreadsheet::slicers::any(&ooxml) {
                warnings.push("OpenDocument no tiene segmentaciones de datos ni escalas de tiempo: el filtro se guarda, sus botones no".into());
            }
            // Whatever was not translated on opening does not reach the new file either.
            let known = crate::kept::warnings(own).or_else(|| odf(own).and_then(|_| read(own).ok()).map(|x| x.1));
            if let Some(mut before) = known {
                before.retain(|a| !warnings.contains(a));
                warnings.splice(0..0, before);
            }
            Ok((odf::vector::with_png(c.bytes), warnings))
        }
        // What was translated on opening is stored uncompressed, to open fast; on disk, compressed.
        None if translated(own) => {
            let mut warnings = crate::kept::warnings(own).unwrap_or_default();
            if own_page_sizes(&ooxml) {
                warnings.push("en PPTX todas las diapositivas son del mismo tamaño: otros programas verán las que tenían otro con el de las demás".into());
            }
            Ok((recompress(&ooxml)?, warnings))
        }
        None => Ok((ooxml, vec![])),
    }
}

/// Whether some slides have a size of their own, that only this program reads in a PPTX.
fn own_page_sizes(b: &[u8]) -> bool {
    let part = Package::from_bytes(b.to_vec()).ok().and_then(|mut q| q.part("ppt/presentation.xml").ok().map(|p| p.to_vec()));
    part.is_some_and(|p| String::from_utf8_lossy(&p).contains("<ro:page "))
}

fn recompress(b: &[u8]) -> Result<Vec<u8>, String> {
    let mut q = Package::from_bytes(b.to_vec()).map_err(|e| e.to_string())?;
    odf::vector::blips_with_png(&mut q);
    let names: Vec<String> = q.names().map(String::from).collect();
    for n in names {
        // Marked as changed, they are written again compressed.
        let v = q.part(&n).map_err(|e| e.to_string())?;
        q.set(&n, v);
    }
    q.write().map_err(|e| e.to_string())
}

/// The name with the OOXML extension that matches an OpenDocument or legacy binary one.
pub fn to_ooxml(name: &str) -> String {
    let (base, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    match ext.to_lowercase().as_str() {
        "odt" | "ott" | "fodt" | "doc" | "dot" | "rtf" | "txt" | "text" | "log" | "md" | "markdown" | "mkd" | "html" | "htm" | "xhtml" => format!("{base}.docx"),
        "ods" | "ots" | "fods" | "xls" | "xlt" | "xlsb" => format!("{base}.xlsx"),
        "odp" | "otp" | "fodp" | "ppt" | "pps" | "pot" => format!("{base}.pptx"),
        _ => name.to_string(),
    }
}

/// Losses from saving in a format are reported once per file and session.
pub fn warn_once(target: &Path, warnings: &[String]) -> Option<String> {
    static SEEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    if warnings.is_empty() {
        return None;
    }
    let mut v = SEEN.lock().ok()?;
    if v.iter().any(|x| x == target) {
        return None;
    }
    v.push(target.to_path_buf());
    Some(warnings.join("; "))
}

/// Formats each kind of tab can be saved in with Save As.
pub const TEXT_EXTS: &[&str] = &["docx", "odt", "txt", "html", "htm", "md", "rtf", "epub"];
pub const SHEET_EXTS: &[&str] = &["xlsx", "ods", "csv", "tsv", "tab"];
/// What each component also opens. The packages offer it in "Open with", never as the default;
/// on Linux web pages are left out, where the first program found can end up being the default.
pub const PLAIN_TEXT_EXTS: &[&str] = &["txt", "text", "log", "md", "markdown", "mkd", "html", "htm", "xhtml"];
pub const SLIDES_EXTS: &[&str] = &["pptx", "odp"];
/// Drawings only save as ODG; PDF, PNG and SVG go through export.
pub const DRAWING_EXTS: &[&str] = &["odg"];

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_odt() -> Vec<u8> {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), "Hola desde ODT", &[]).unwrap();
        odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes
    }

    #[test]
    fn slides_of_different_sizes_are_said_in_a_pptx() {
        let d = testdir::TempDir::new("mixed-sizes");
        let mut e = presentation::edit::Editor::blank();
        e.new_slide(Some(0), 0).unwrap();
        let odp = d.join("a.odp");
        let save = |e: &mut presentation::edit::Editor| {
            std::fs::write(&odp, odf::slides::from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap();
            for_saving(&d.join("b.pptx"), &odp, read(&odp).unwrap().0).unwrap().1
        };
        assert!(save(&mut e).is_empty());
        e.set_page_size(&[1], 540., 960.).unwrap();
        let said = save(&mut e);
        assert!(said.len() == 1 && said[0].contains("mismo tamaño"), "{said:?}");
    }

    #[test]
    fn by_content_and_back() {
        let d = testdir::TempDir::new("formats");
        std::fs::create_dir_all(&d).unwrap();
        let odt = d.join("a.odt");
        std::fs::write(&odt, minimal_odt()).unwrap();
        assert_eq!(odf(&odt), Some(odf::Kind::Text));
        // With another extension, the content decides.
        let unusual = d.join("a.bin");
        std::fs::write(&unusual, minimal_odt()).unwrap();
        assert_eq!(odf(&unusual), Some(odf::Kind::Text));
        let (docx, _) = read(&odt).unwrap();
        assert!(Package::from_bytes(docx.clone()).unwrap().exists("word/document.xml"));
        // Saving to the same .odt writes ODT; as .docx, a compressed DOCX.
        let (b, _) = for_saving(&odt, &odt, docx.clone()).unwrap();
        assert_eq!(odf::kind(&b), Some(odf::Kind::Text));
        let (b, _) = for_saving(&d.join("b.docx"), &odt, docx.clone()).unwrap();
        assert!(odf::kind(&b).is_none() && b.len() < docx.len());
        assert!(for_saving(&d.join("c.fodt"), &odt, docx).is_err());
        // An ODS spreadsheet still without a translator: it is viewed outside.
        let mut q = Package::new(&[]);
        q.set("mimetype", b"application/vnd.oasis.opendocument.spreadsheet".to_vec());
        let ods = d.join("h.ods");
        std::fs::write(&ods, q.write().unwrap()).unwrap();
        assert_eq!(odf(&ods), Some(odf::Kind::Sheet));
        let _ = read(&ods).map_err(|e| assert!(foreign(&e).is_some()));
        assert_eq!(to_ooxml("a.b.ODT"), "a.b.docx");
        assert_eq!(warn_once(&odt, &["x".into()]), Some("x".into()));
        assert_eq!(warn_once(&odt, &["x".into()]), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_empty_file_opens_as_a_blank_document_of_its_kind() {
        let d = testdir::TempDir::new("formats-empty");
        std::fs::create_dir_all(&d).unwrap();
        for (name, k, part) in [
            ("a.odt", odf::Kind::Text, "word/document.xml"),
            ("b.docx", odf::Kind::Text, "word/document.xml"),
            ("c.ods", odf::Kind::Sheet, "xl/workbook.xml"),
            ("d.odp", odf::Kind::Presentation, "ppt/presentation.xml"),
            ("e.odg", odf::Kind::Drawing, "ppt/presentation.xml"),
        ] {
            let p = d.join(name);
            std::fs::write(&p, b"").unwrap();
            assert_eq!(kind(&p), Some(k), "{name}");
            let (b, w) = read(&p).unwrap();
            assert!(w.is_empty() && Package::from_bytes(b.clone()).unwrap().exists(part), "{name}");
            // Saved in the format of its name.
            let (out, _) = for_saving(&p, &p, b).unwrap();
            assert!(Package::from_bytes(out).is_ok(), "{name}");
        }
        // Any other empty file is not a document.
        let t = d.join("f.bin");
        std::fs::write(&t, b"").unwrap();
        assert_eq!(kind(&t), None);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
