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

/// Rich Text Format, by content: read like the legacy formats. It is written again once it has been
/// said what it loses (`rtf_losses`).
pub fn is_rtf(p: &Path) -> bool {
    let mut begin = vec![];
    std::fs::File::open(p).and_then(|f| f.take(128).read_to_end(&mut begin)).is_ok() && binary::rtf::is_rtf(&begin)
}
/// An `.rtf` that is one. One that is gone from its place was: whoever had it open read it.
pub fn own_rtf(p: &Path) -> bool {
    extension(p) == "rtf" && (is_rtf(p) || std::fs::metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound))
}
/// What was in the RTF of a tab, as it was when it was read, and is not in what is on screen.
pub fn rtf_losses(p: &Path, was: Option<crate::kept::Stamp>) -> Vec<String> {
    let there = || std::fs::read(p).ok().filter(|_| crate::kept::stamp(p) == was);
    // Of one that is not there any more nobody knows, and it is said.
    there().or_else(|| crate::kept::held(p, was?)).map_or_else(|| vec!["ya no se puede comprobar si el archivo original tenía algo más".into()], |b| binary::rtf::losses(&b))
}
/// Formats the app opens but does not save its edits to.
pub fn read_only(p: &Path) -> bool {
    legacy(p) || crate::misnamed::really(p).is_some() || extension(p) == "pdf" || extension(p) == "rtf" && !own_rtf(p) || pdf(p) || crate::master::is_master(p)
}

/// A PDF, by content: opened in RustyDraw as a drawing, never written over.
/// The header must be at the start, unless the name says `.pdf` (then junk may come before it).
pub fn pdf(p: &Path) -> bool {
    let mut begin = vec![];
    std::fs::File::open(p).and_then(|f| f.take(1024).read_to_end(&mut begin)).is_ok() && pdf_import::is_pdf(&begin, extension(p) == "pdf")
}

/// Plain text, Markdown or a web page: by extension, unless the content is of another format.
pub fn plain(p: &Path) -> Option<document::plain::Format> {
    document::plain::Format::from_extension(&extension(p))?;
    let mut begin = vec![];
    if let Err(e) = std::fs::File::open(p).and_then(|x| x.take(8).read_to_end(&mut begin)) {
        // Deleted while it was open: the name still says how to write it.
        return if e.kind() == std::io::ErrorKind::NotFound { plain_in(p, &[]) } else { None };
    }
    plain_in(p, &begin)
}
/// The same, knowing how the file begins.
fn plain_in(p: &Path, begin: &[u8]) -> Option<document::plain::Format> {
    let f = document::plain::Format::from_extension(&extension(p))?;
    let other = [&b"PK\x03\x04"[..], &binary::CFB_MAGIC, b"{\\rtf", b"%PDF-"].iter().any(|m| begin.starts_with(m));
    (!other).then_some(f)
}

/// An empty file with the extension of a document, as a file manager's "New document" leaves
/// it: it opens as a blank document of that kind, as in LibreOffice.
fn empty(p: &Path) -> Option<odf::Kind> {
    if !std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() == 0) {
        return None;
    }
    empty_as(p)
}
/// What an empty file with this name is.
fn empty_as(p: &Path) -> Option<odf::Kind> {
    match extension(p).as_str() {
        "odt" | "ott" | "docx" | "docm" | "dotx" | "dotm" | "doc" | "dot" | "rtf" => Some(odf::Kind::Text),
        "ods" | "ots" | "xlsx" | "xlsm" | "xltx" | "xltm" | "xls" | "xlt" => Some(odf::Kind::Sheet),
        "odp" | "otp" | "pptx" | "pptm" | "potx" | "potm" | "ppsx" | "ppsm" | "ppt" | "pps" => Some(odf::Kind::Presentation),
        "odg" | "otg" => Some(odf::Kind::Drawing),
        _ => None,
    }
}

/// The OOXML of a blank document of a kind.
pub fn blank(k: odf::Kind) -> Result<Vec<u8>, String> {
    let mut q = match k {
        odf::Kind::Text => crate::templates::blank_document(&crate::settings::current()),
        odf::Kind::Sheet => crate::templates::blank_workbook(&crate::settings::current()),
        odf::Kind::Presentation => presentation::template::fresh(),
        odf::Kind::Drawing => presentation::template::drawing(),
    };
    q.write().map_err(|e| e.to_string())
}

/// The one of its name, unless it is known that it is something else.
pub fn extension(p: &Path) -> String {
    if let Some(e) = crate::misnamed::really(p) {
        return e.into();
    }
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Whether the workbooks of this kind say the width of their columns in centimetres and not in digits.
pub fn measures_columns(p: &Path) -> bool {
    matches!(extension(p).as_str(), "ods" | "ots" | "fods")
}

/// OpenDocument type by content (or flat ODF, by its root), or `None` if it is not one.
pub fn odf(p: &Path) -> Option<odf::Kind> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut begin = vec![0u8; 512];
    let n = f.read(&mut begin).ok()?;
    begin.truncate(n);
    odf_in(p, &begin, || Package::open(p).ok())
}
/// The same, knowing how the file begins; `whole` opens it, if that is not enough.
fn odf_in(p: &Path, begin: &[u8], whole: impl FnOnce() -> Option<Package>) -> Option<odf::Kind> {
    if let Some(t) = odf::kind(begin) {
        return Some(t);
    }
    let ext = extension(p);
    if begin.starts_with(b"PK") && matches!(ext.as_str(), "odt" | "ott" | "odm" | "ods" | "ots" | "odp" | "otp" | "odg" | "otg") {
        // `mimetype` compressed, or not first: the ZIP has to be opened.
        let m = whole()?.part("mimetype").ok()?;
        let m = String::from_utf8_lossy(&m);
        return [("text", odf::Kind::Text), ("spreadsheet", odf::Kind::Sheet), ("presentation", odf::Kind::Presentation), ("graphics", odf::Kind::Drawing)]
            .into_iter()
            .find(|(k, _)| m.trim().starts_with(&format!("application/vnd.oasis.opendocument.{k}")))
            .map(|x| x.1);
    }
    if FLAT_ODF.contains(&ext.as_str()) {
        let s = String::from_utf8_lossy(begin);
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
    if extension(p) == "xlsb" || page_workbook(p) {
        return Some(odf::Kind::Sheet);
    }
    odf(p).or_else(|| plain(p).map(|_| odf::Kind::Text))
}

/// Whether a file with the extension of a workbook is a page: many programs give their tables like that.
fn page_workbook(p: &Path) -> bool {
    let mut begin = vec![];
    named_workbook(p) && std::fs::File::open(p).and_then(|f| f.take(1024).read_to_end(&mut begin)).is_ok() && spreadsheet::brought::is_page_inside(&begin)
}
fn named_workbook(p: &Path) -> bool {
    matches!(extension(p).as_str(), "xls" | "xlt")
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
    let (b, mut warnings) = read_unpainted(p, false)?;
    Ok((if odf(p).is_some() { crate::embedded::painted(b, &mut warnings) } else { b }, warnings))
}
/// The same without painting the objects inside whose picture nobody else understands: for who
/// shows them (`embedded::shown`) or does not look at them.
/// `once`: it is only read, and big sheets do not have to be compressed.
fn read_unpainted(p: &Path, once: bool) -> Result<(Vec<u8>, Vec<String>), String> {
    interpret(p, std::fs::read(p).map_err(|e| e.to_string())?, once)
}
/// The warning of a file that is not whole. It is not written over, in case somebody can get more from it.
pub const CUT: &str = "el archivo está cortado: falta el final, y aquí está lo que se ha podido leer. El original no se cambia: guárdalo con otro nombre";
/// The same of one that has its end and is damaged somewhere else.
pub const DAMAGED: &str = "el archivo está dañado: aquí está lo que se ha podido leer. El original no se cambia: guárdalo con otro nombre";
/// Files larger than this are not salvaged: it takes having them whole in memory.
pub const MOST_SALVAGED: u64 = 1 << 30;
/// Damaged files that it has been asked to read as they are.
static SALVAGED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// From now on, of that file what can be read is read, or no longer.
pub fn salvage(p: &Path, yes: bool) {
    let mut v = SALVAGED.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|x| x != p);
    if yes {
        v.push(p.to_path_buf());
    }
}
fn is_salvaged(p: &Path) -> bool {
    SALVAGED.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|x| x == p)
}
/// What can be read of a DOCX, XLSX, PPTX, ODT, ODS or ODP without its end, or damaged if it was asked for, and what is
/// to be said; `None` if it is whole or there is nothing.
fn cut(p: &Path, b: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    if !b.starts_with(b"PK\x03\x04") {
        return None;
    }
    let why = if ooxml::archive(b).is_err() { CUT } else { is_salvaged(p).then_some(DAMAGED)? };
    Some((ooxml::salvage::salvage(b)?, why))
}
/// What the file `p` has, as OOXML. It may not be there any more: only its name and its folder count.
/// A presentation without slides comes with a blank one.
fn interpret(p: &Path, b: Vec<u8>, once: bool) -> Result<(Vec<u8>, Vec<String>), String> {
    let (b, why) = match cut(p, &b) {
        Some((left, why)) => (left, Some(why)),
        None => (b, None),
    };
    let (b, mut warnings) = as_it_is(p, b, once)?;
    warnings.extend(why.map(String::from));
    let b = std::sync::Arc::new(b);
    let filled = Package::from_shared(b.clone()).ok().and_then(|mut q| presentation::edit::empty::with_a_slide(&mut q));
    Ok((filled.unwrap_or_else(|| std::sync::Arc::unwrap_or_clone(b)), warnings))
}
fn as_it_is(p: &Path, b: Vec<u8>, once: bool) -> Result<(Vec<u8>, Vec<String>), String> {
    if b.is_empty() {
        if let Some(k) = empty_as(p) {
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
    match odf_in(p, &b[..b.len().min(512)], || Package::from_bytes(b.clone()).ok()) {
        None => match plain_in(p, &b) {
            Some(f) => document::plain::to_docx(&b, f),
            None if named_workbook(p) && spreadsheet::brought::is_page_inside(&b) => spreadsheet::brought::page_to_xlsx(&b, &p.file_stem().unwrap_or_default().to_string_lossy()),
            None => xlsb(p, b, vec![]),
        },
        Some(t) => {
            let b = crate::encrypted::open_odf(p, b)?;
            crate::modify::note(|| encryption::modify::Modify::from_odf(&b));
            let c = match t {
                odf::Kind::Text if is_master(p, &b) => return crate::master::read(p, &b).map_err(|e| format!("{FOREIGN}{e}")),
                odf::Kind::Text => odf::text::to_docx(&b),
                odf::Kind::Sheet if once => odf::sheets::to_xlsx_to_read(&b),
                odf::Kind::Sheet => odf::sheets::to_xlsx(&b),
                odf::Kind::Presentation | odf::Kind::Drawing => odf::slides::to_pptx(&b),
            }
            .map_err(|e| format!("{FOREIGN}{e}"))?;
            Ok((c.bytes, c.warnings))
        }
    }
}

fn is_master(p: &Path, b: &[u8]) -> bool {
    extension(p) == "odm" || odf::text::is_master(b)
}

/// OOXML package for the readers: the file as is, or its in-memory translation.
pub fn package(p: &Path) -> Result<(Package, Vec<String>), String> {
    package_for(p, None)
}
/// The same for a tab, which paints the objects it has inside as it shows them, until it is closed
/// (`embedded::closed`).
pub fn package_to_show(p: &Path, tab: crate::embedded::Shown) -> Result<(Package, Vec<String>), String> {
    package_for(p, Some(tab))
}
fn package_for(p: &Path, shown: Option<crate::embedded::Shown>) -> Result<(Package, Vec<String>), String> {
    if !translated(p) {
        let mut warnings = vec![];
        let whole = if is_salvaged(p) { Err(ooxml::Error::Corrupt(String::new())) } else { Package::open(p) };
        let mut q = match whole {
            Err(e) => {
                let fits = std::fs::metadata(p).is_ok_and(|m| m.len() <= MOST_SALVAGED);
                let (x, why) = fits.then(|| std::fs::read(p).ok()).flatten().and_then(|b| cut(p, &b)).ok_or_else(|| e.to_string())?;
                warnings.push(why.into());
                Package::from_bytes(x).map_err(|e| e.to_string())?
            }
            Ok(q) => q,
        };
        if let Some(b) = presentation::edit::empty::with_a_slide(&mut q) {
            q = Package::from_bytes(b).map_err(|e| e.to_string())?;
        }
        return Ok((noted(q, p), warnings));
    }
    let (before, start) = (crate::kept::stamp(p), std::time::Instant::now());
    let (b, warnings) = if shown.is_some() { read_unpainted(p, true) } else { read(p) }?;
    let mut b = std::sync::Arc::new(b);
    // For its objects, it is kept for as long as the tab is open.
    if ooxml::stand_in::has_objects(&b) {
        if let Some(x) = odf::sheets::packed_sheets(&b) {
            b = std::sync::Arc::new(x);
        }
    }
    if let Some(tab) = shown.filter(|_| odf(p).is_some()) {
        crate::embedded::shown(tab, &b);
    }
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
    crate::kept::take(p).map_or_else(|| read_unpainted(p, false).map(|x| x.0), Ok)
}

/// The same, if the file is the one that was read, being as `was` says. One that has been moved, renamed or
/// deleted since then is still read; `None` if there is another one in its place, or there is no way to it.
pub fn read_unchanged(p: &Path, was: Option<crate::kept::Stamp>) -> Option<Result<Vec<u8>, String>> {
    let before = crate::kept::stamp(p);
    let b = match before {
        None => {
            let b = crate::kept::held(p, was?)?;
            // The chapters of a master document may have gone with it: it is not edited without them.
            let master = is_master(p, &b);
            interpret(p, b, false).and_then(|(b, w)| match w.into_iter().find(|w| master && !crate::kept::was_said(p, w)) {
                Some(w) => Err(w),
                None => Ok(b),
            })
        }
        Some(_) => {
            let b = read_again(p);
            if before != was || before != crate::kept::stamp(p) {
                return None;
            }
            b
        }
    };
    // What an RTF has and is not read is looked for when it is written over.
    if b.is_ok() && !own_rtf(p) {
        crate::kept::release(p);
    }
    // Its marks are for whoever opens the file, not to be read.
    Some(b.map_err(|e| crate::encrypted::prompt(&e).map(|x| x.0.to_string()).or_else(|| foreign(&e)).unwrap_or(e)))
}

/// A package about to be read by a tab: what it says about changing it is noted, and where it is.
fn noted(mut q: Package, p: &Path) -> Package {
    q.path = Some(p.to_string_lossy().into());
    crate::modify::note(|| encryption::modify::read(&mut q));
    q
}

/// Whether what the tab holds is a translation and not the file itself.
pub fn translated(p: &Path) -> bool {
    extension(p) == "xlsb" || empty(p).is_some() || is_compound_file(p) || is_rtf(p) || odf(p).is_some() || plain(p).is_some() || pdf(p) || page_workbook(p)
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

/// What a document loses when it is saved as a text or a page again in its file, `own`.
pub fn plain_losses(d: &document::Document, f: document::plain::Format, own: &Path) -> Vec<String> {
    let before = std::fs::read(own).ok().filter(|_| f == document::plain::Format::Html);
    document::plain::from_document(d, f, before.as_deref(), "").1
}
/// What has to be written to `target` from the tab's OOXML, and what is lost.
pub fn for_saving(target: &Path, own: &Path, ooxml: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), String> {
    let macros = if target_kind(target, own).is_some() && odf(own).is_none() { crate::said_kind::macros_in_odf(&ooxml) } else { vec![] };
    let (b, mut lost) = in_its_format(target, own, ooxml)?;
    lost.extend(macros);
    Ok((crate::said_kind::as_named(target, own, b, &mut lost)?, lost))
}
fn in_its_format(target: &Path, own: &Path, ooxml: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), String> {
    if legacy(target) {
        return Err("los formatos antiguos de Office no se escriben: usa Guardar como".into());
    }
    // Its chapters are other files: written here, they would be lost.
    if crate::master::is_master(target) {
        return Err("un documento maestro no se cambia: usa Guardar como para hacer otro documento".into());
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
    // Only ODF keeps the pictures that nobody else understands.
    let mut lost = vec![];
    let ooxml = if target_kind(target, own).is_none() { crate::embedded::painted(ooxml, &mut lost) } else { ooxml };
    match target_kind(target, own) {
        Some(t) => {
            let c = match t {
                odf::Kind::Text => {
                    let own = document::alt_chunk::dissolved(&ooxml);
                    crate::rtf::to_odt(own.as_ref().unwrap_or(&ooxml))
                }
                odf::Kind::Sheet => {
                    let (b, unsaid) = spreadsheet::for_ods_and(&ooxml)?;
                    odf::sheets::from_xlsx(b.as_ref().unwrap_or(&ooxml)).map(|mut c| {
                        c.warnings.extend(unsaid);
                        c
                    })
                }
                odf::Kind::Presentation => odf::slides::from_pptx(&ooxml),
                odf::Kind::Drawing => odf::slides::from_pptx_drawing(&ooxml),
            }?;
            let mut warnings = c.warnings;
            if t == odf::Kind::Sheet && spreadsheet::slicers::any(&ooxml) {
                warnings.push("OpenDocument no tiene segmentaciones de datos ni escalas de tiempo: el filtro se guarda, sus botones no".into());
            }
            // It was already so in the file.
            if odf(own) == Some(t) {
                warnings.retain(|w| !odf::slides::is_shaped_picture(w));
            }
            // Whatever was not translated on opening does not reach the new file either.
            let known = crate::kept::warnings(own).or_else(|| odf(own).and_then(|_| read_unpainted(own, true).ok()).map(|x| x.1));
            if let Some(mut before) = known {
                before.retain(|a| !warnings.contains(a));
                warnings.splice(0..0, before);
            }
            let mut b = odf::vector::with_png(c.bytes);
            // The macros go on in a file of the same kind.
            warnings.retain(|w| w != odf::macros::NOTICE);
            let had = Had::of(own);
            if let Some(f) = had.with(|f| odf::macros::any(f)) {
                if odf(own) == Some(t) {
                    match odf::macros::carry(f, &b) {
                        Ok(c) => b = c.bytes,
                        Err(e) => warnings.push(e),
                    }
                } else {
                    warnings.push(odf::macros::NOTICE.into());
                }
            } else if crate::kept::was_said(own, odf::macros::NOTICE) {
                // The file they were in is another one now, or is gone.
                warnings.push(odf::macros::LOST.into());
            }
            // And so do the versions it keeps.
            if let Some(f) = had.with(|f| odf::versions::any(f)) {
                if odf(own) == Some(t) {
                    match odf::versions::carry(f, &b) {
                        Ok(c) => b = c,
                        Err(e) => warnings.push(e),
                    }
                } else {
                    warnings.push(odf::versions::NOTICE.into());
                }
            }
            // And what others put in it.
            if let Some(f) = had.with(|f| odf::unknown::any(f)).filter(|_| odf(own) == Some(t)) {
                // Nobody can tell whose names are in them, if those are to go.
                let nameless = crate::settings::private() || Package::from_bytes(ooxml.clone()).is_ok_and(|mut q| ooxml::private::asked(&mut q).is_some());
                match odf::unknown::carry(f, &b) {
                    Ok(Some(_)) if nameless => warnings.push(odf::unknown::LOST.into()),
                    Ok(c) => b = c.unwrap_or(b),
                    Err(e) => warnings.push(e),
                }
            }
            Ok((b, warnings))
        }
        // What was translated on opening is stored uncompressed, to open fast; on disk, compressed.
        None if translated(own) => {
            let mut warnings = crate::kept::warnings(own).unwrap_or_default();
            // Once saved, nothing is said of the file any more, and they are still in it.
            if !warnings.iter().any(|w| w == odf::macros::NOTICE) && with_macros(own).is_some() {
                warnings.push(odf::macros::NOTICE.into());
            }
            if odf(own) == Some(odf::Kind::Sheet) && ::spreadsheet::changes::in_file(&ooxml) {
                warnings.push("en un XLSX los cambios registrados solo los ve RustyCalc: en otros programas las celdas están como ahora, sin su historial".into());
            }
            if with_versions(own).is_some() {
                warnings.push(odf::versions::NOTICE.into());
            }
            office_passwords(&ooxml, &mut warnings);
            if odf::text::controls::any_in_docx(&ooxml) {
                warnings.push(odf::text::controls::PICTURES.into());
            }
            if odf(own) == Some(odf::Kind::Sheet) && odf::sheets::controls::own_lines(&ooxml) {
                warnings.push(odf::sheets::controls::OWN_LINES.into());
            }
            let (ooxml, moved) = document::edit::for_word(ooxml)?;
            if moved {
                warnings.push("un DOCX no tiene notas en encabezados, pies y cuadros de texto, ni comentarios en encabezados y pies: lo que decían está en el texto".into());
            }
            if own_page_sizes(&ooxml) {
                warnings.push("en PPTX todas las diapositivas son del mismo tamaño: otros programas verán las que tenían otro con el de las demás".into());
            }
            if odf::slides::measured::any_in_pptx(&ooxml) {
                warnings.push(odf::slides::measured::ONLY_HERE.into());
            }
            if odf::text::uneven_in_docx(&ooxml) {
                warnings.push(odf::text::SOME_SIDES.into());
            }
            let ooxml = inside_for_office(ooxml, &mut lost);
            lost.retain(|w| !warnings.contains(w));
            warnings.extend(lost);
            Ok((recompress(&ooxml)?, warnings))
        }
        // It may have come from OpenDocument, and been saved as this since.
        None => {
            // It is said once: not when the file has them already.
            if odf::slides::measured::first_in_pptx(&ooxml, own) {
                lost.push(odf::slides::measured::ONLY_HERE.into());
            }
            if odf::text::first_uneven_in_docx(&ooxml, own) {
                lost.push(odf::text::SOME_SIDES.into());
            }
            Ok((inside_for_office(document::edit::for_word(ooxml)?.0, &mut lost), lost))
        }
    }
}

/// Says what passwords of OpenDocument only this program asks for in a file of Office.
fn office_passwords(b: &[u8], lost: &mut Vec<String>) {
    let Ok(mut q) = Package::from_bytes(b.to_vec()) else { return };
    let sheets: Vec<String> = q.names().filter(|n| n.starts_with("xl/worksheets/") && n.ends_with(".xml") || *n == "xl/workbook.xml").map(String::from).collect();
    let mut say = |t: &str| lost.push(t.into());
    if q.part("word/document.xml").is_ok_and(|x| ooxml::named_section::any_key(&x)) {
        say("un DOCX no tiene dónde poner la contraseña de una sección protegida: solo la pide este programa");
    }
    if sheets.iter().any(|n| q.part(n).is_ok_and(|x| ooxml::key::only_odf(&x))) {
        say("la contraseña de una hoja o de la estructura del libro es de un tipo que Excel no entiende: en él se quita la protección sin ella");
    }
}

/// A file of Office that is not saved from a tab but goes to other programs too.
pub fn for_others(b: Vec<u8>) -> Vec<u8> {
    inside_for_office(b, &mut vec![])
}

/// What it has inside goes in the formats of Office too, and nothing that only this program sees.
fn inside_for_office(b: Vec<u8>, lost: &mut Vec<String>) -> Vec<u8> {
    let b = std::sync::Arc::new(b);
    let new = odf::objects::for_office(&b).map(|c| {
        lost.extend(c.warnings);
        c.bytes
    });
    new.unwrap_or_else(|| std::sync::Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
}

/// An OpenDocument file as it is, without its password.
pub fn opendocument(p: &Path) -> Result<Vec<u8>, String> {
    crate::encrypted::open_odf(p, std::fs::read(p).map_err(|e| e.to_string())?)
}
/// One that is not in the disk, like the version another keeps, as OOXML and with the extension that says its kind.
pub fn from_opendocument(b: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    let (c, ext) = match odf::kind(b).ok_or("No se reconoce el contenido de este archivo.")? {
        odf::Kind::Text => (odf::text::to_docx(b), "docx"),
        odf::Kind::Sheet => (odf::sheets::to_xlsx(b), "xlsx"),
        odf::Kind::Presentation => (odf::slides::to_pptx(b), "pptx"),
        odf::Kind::Drawing => (odf::slides::to_pptx(b), "odg"),
    };
    c.map(|c| (c.bytes, ext))
}

/// The OpenDocument file a tab comes from, without its password, if it has macros.
pub fn with_macros(own: &Path) -> Option<Box<dyn ooxml::Font>> {
    Had::of(own).with(|f| odf::macros::any(f))
}
/// The same if it keeps versions of itself.
pub fn with_versions(own: &Path) -> Option<Box<dyn ooxml::Font>> {
    Had::of(own).with(|f| odf::versions::any(f))
}
/// The OpenDocument file a tab comes from, to look for several things in it.
struct Had<'a> {
    own: &'a Path,
    /// One with a password, without it.
    clear: std::cell::OnceCell<Option<std::sync::Arc<[u8]>>>,
}
impl Had<'_> {
    fn of(own: &Path) -> Had<'_> {
        Had { own, clear: Default::default() }
    }
    /// The file, if it has that.
    fn with(&self, any: fn(Box<dyn ooxml::Font + '_>) -> bool) -> Option<Box<dyn ooxml::Font>> {
        odf(self.own)?;
        if crate::encrypted::is_known(self.own) {
            if self.clear.get().is_none() {
                // The password takes long to try: only if its names say so, or do not let themselves be seen.
                let b = std::fs::read(self.own).ok()?;
                if !any(Box::new(std::io::Cursor::new(&b[..]))) && !odf::macros::is_sealed(&b) {
                    return None;
                }
                let _ = self.clear.set(crate::encrypted::open_odf(self.own, b).ok().map(Into::into));
            }
            let b = self.clear.get()?.clone()?;
            return any(Box::new(std::io::Cursor::new(&b[..]))).then(|| Box::new(std::io::Cursor::new(b)) as Box<dyn ooxml::Font>);
        }
        let open = || Some(Box::new(std::io::BufReader::new(std::fs::File::open(self.own).ok()?)) as Box<dyn ooxml::Font>);
        any(open()?).then(open)?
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
        "odt" | "ott" | "fodt" | "odm" | "dotx" | "doc" | "dot" | "rtf" | "txt" | "text" | "log" | "md" | "markdown" | "mkd" | "html" | "htm" | "xhtml" => format!("{base}.docx"),
        "ods" | "ots" | "fods" | "xltx" | "xls" | "xlt" | "xlsb" => format!("{base}.xlsx"),
        "odp" | "otp" | "fodp" | "potx" | "ppsx" | "ppt" | "pps" | "pot" => format!("{base}.pptx"),
        _ => name.to_string(),
    }
}

/// What is said each time that it happens: somebody asked for them not to be there.
pub const STILL_THERE: &str = "parte de los datos personales no se ha podido quitar: el archivo los lleva";
/// The same, of what could not be opened.
pub const UNSEEN: &str = "lleva dentro objetos en los que no se ha podido mirar si hay datos personales";
/// And of the paths of other files, which are not taken out: without them they could not be found.
pub const PATHS: &str = "las rutas de los archivos que enlaza o de los que trae datos se quedan: pueden decir nombres de carpetas de este equipo";
/// Those of them that there are.
pub fn of_people(warnings: &[String]) -> Vec<String> {
    warnings.iter().filter(|w| *w == STILL_THERE || *w == UNSEEN || *w == PATHS).cloned().collect()
}
/// Losses from saving in a format are reported once per file and session.
pub fn warn_once(target: &Path, warnings: &[String]) -> Option<String> {
    static SEEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
    if warnings.is_empty() {
        return None;
    }
    let mut v = SEEN.lock().ok()?;
    if v.iter().any(|x| x == target) {
        // This one is of what is in the file now.
        return warnings.iter().any(|w| w == STILL_THERE).then(|| joined(&[STILL_THERE.to_string()]));
    }
    v.push(target.to_path_buf());
    Some(joined(warnings))
}

/// The losses in one line: some are written with their full stop.
pub fn joined(warnings: &[String]) -> String {
    warnings.iter().map(|w| crate::lang::message(w).trim_end_matches('.').to_string()).collect::<Vec<_>>().join("; ")
}

/// The extension of OpenDocument for what one of Office has.
pub fn odf_of(ext: &str) -> Option<&'static str> {
    [("docx", "odt"), ("xlsx", "ods"), ("pptx", "odp")].iter().find(|x| x.0 == ext).map(|x| x.1)
}
/// Formats each kind of tab can be saved in with Save As: the first one, if nothing says which.
pub const TEXT_EXTS: &[&str] = &["docx", "odt", "txt", "html", "htm", "md", "rtf", "epub", "dotx", "ott", "docm", "dotm"];
pub const SHEET_EXTS: &[&str] = &["xlsx", "ods", "csv", "tsv", "tab", "xltx", "ots", "xlsm", "xltm"];
/// What each component also opens. The packages offer it in "Open with", never as the default;
/// on Linux web pages are left out, where the first program found can end up being the default.
pub const PLAIN_TEXT_EXTS: &[&str] = &["txt", "text", "log", "md", "markdown", "mkd", "html", "htm", "xhtml"];
pub const SLIDES_EXTS: &[&str] = &["pptx", "odp", "potx", "otp", "ppsx", "pptm", "potm", "ppsm"];
/// Drawings only save as ODG; PDF, PNG and SVG go through export.
pub const DRAWING_EXTS: &[&str] = &["odg", "otg"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn losses_in_one_line() {
        assert_eq!(joined(&["Uno.".into(), "Dos".into(), "Tres.".into()]), "Uno; Dos; Tres");
    }

    fn minimal_odt() -> Vec<u8> {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), "Hola desde ODT", &[]).unwrap();
        odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes
    }

    /// Word has one border for the four sides: it is said when a DOCX is made, once, and not on opening the ODT.
    #[test]
    fn uneven_borders_of_letters_are_said_in_a_docx() {
        let d = testdir::TempDir::new("uneven-borders");
        let (odt, out) = (d.join("a.odt"), d.join("b.docx"));
        let mut q = Package::from_bytes(minimal_odt()).unwrap();
        let x = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
        let style = r##"<office:automatic-styles><style:style style:name="Uneven" style:family="text"><style:text-properties fo:border-bottom="1pt solid #ff0000"/></style:style>"##;
        let x = x.replacen("<office:automatic-styles>", style, 1).replacen("Hola", "<text:span text:style-name=\"Uneven\">Hola</text:span>", 1);
        assert!(x.contains("Uneven\">Hola"), "{x}");
        q.set("content.xml", x.into_bytes());
        std::fs::write(&odt, q.write().unwrap()).unwrap();
        let said = |v: &[String]| v.iter().filter(|w| *w == odf::text::SOME_SIDES).count();
        let (b, opening) = read(&odt).unwrap();
        assert_eq!(said(&opening), 0);
        assert_eq!(said(&for_saving(&odt, &odt, b.clone()).unwrap().1), 0);
        let (docx, lost) = for_saving(&out, &odt, b).unwrap();
        assert_eq!(said(&lost), 1);
        std::fs::write(&out, &docx).unwrap();
        assert_eq!(said(&for_saving(&out, &out, docx).unwrap().1), 0);
    }

    /// Other programs see an arrow without the figure.
    #[test]
    fn dimension_lines_are_said_in_a_pptx() {
        let d = testdir::TempDir::new("dimensions");
        let mut e = presentation::edit::Editor::blank_drawing();
        let line = e.insert_line(0, (10., 50.), (200., 50.), ["triangle", "none"], [None, None]).unwrap();
        let odg = d.join("a.odg");
        let out = d.join("b.pptx");
        let from_odg = |e: &mut presentation::edit::Editor| {
            std::fs::write(&odg, odf::slides::from_pptx_drawing(&e.bytes().unwrap()).unwrap().bytes).unwrap();
            for_saving(&out, &odg, read(&odg).unwrap().0).unwrap()
        };
        let said = |v: &[String]| v.iter().filter(|w| *w == odf::slides::measured::ONLY_HERE).count();
        assert_eq!(said(&from_odg(&mut e).1), 0);
        // One that has no file yet.
        assert_eq!(said(&for_saving(&out, &out, e.bytes().unwrap()).unwrap().1), 0);
        e.delete_shapes(0, &[line]).unwrap();
        e.insertar_cota(0, (10., 50.), (200., 50.)).unwrap();
        assert_eq!(said(&for_saving(&out, &out, e.bytes().unwrap()).unwrap().1), 1);
        let (b, v) = from_odg(&mut e);
        assert_eq!(said(&v), 1, "{v:?}");
        // In its own format it is what it was, and it is not said again of a file that has them.
        assert_eq!(said(&for_saving(&odg, &odg, e.bytes().unwrap()).unwrap().1), 0);
        std::fs::write(&out, &b).unwrap();
        assert_eq!(said(&for_saving(&out, &out, b).unwrap().1), 0);
        // One that comes to a file that had none, and is only in the slide that changed.
        let mut e = presentation::edit::Editor::blank();
        e.new_slide(Some(0), 0).unwrap();
        std::fs::write(&out, e.bytes().unwrap()).unwrap();
        let mut e = presentation::edit::Editor::new(std::fs::read(&out).unwrap()).unwrap();
        e.set_notes(0, "a note").unwrap();
        assert_eq!(said(&for_saving(&out, &out, e.bytes().unwrap()).unwrap().1), 0);
        e.insertar_cota(1, (10., 50.), (200., 50.)).unwrap();
        assert_eq!(said(&for_saving(&out, &out, e.bytes().unwrap()).unwrap().1), 1);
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

/// The macros of LibreOffice, through the way the program opens and saves.
#[cfg(test)]
mod password_tests {
    use super::*;

    /// A password only OpenDocument has is said when saving for Office, and one Excel has is not.
    #[test]
    fn passwords_that_office_does_not_ask_for() {
        let d = testdir::TempDir::new("section-key");
        let save = |own: &str, ods: Vec<u8>, to: &str| {
            let own = d.join(own);
            std::fs::write(&own, ods).unwrap();
            for_saving(&d.join(to), &own, read(&own).unwrap().0).unwrap().1
        };
        let mut e = document::edit::Editor::blank();
        let at = e.start();
        let at = e.write((at, at), "uno", &[]).unwrap();
        e.insert_named_section(at, &document::NamedSection { name: "S".into(), protected: true, key: Some(document::SectionKey::new("a")), ..Default::default() }).unwrap();
        let odt = odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes;
        let said = |w: Vec<String>| w.iter().filter(|w| w.contains("contraseña")).count();
        assert_eq!(said(save("a.odt", odt.clone(), "b.docx")), 1);
        assert_eq!(said(save("a.odt", odt, "b.odt")), 0);
        let sheet = |key: &str| {
            let mut q = Package::from_bytes(odf::sheets::from_xlsx(&blank(odf::Kind::Sheet).unwrap()).unwrap().bytes).unwrap();
            let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
            assert!(x.contains("<table:table "));
            q.set("content.xml", x.replacen("<table:table ", &format!("<table:table table:protected=\"true\" {key} "), 1).into_bytes());
            q.write().unwrap()
        };
        let excel = r#"table:protection-key="85XPMNCnG9oA3Tx2bJ/vK2cM0Bc=" table:protection-key-digest-algorithm="http://docs.oasis-open.org/office/ns/table/legacy-hash-excel" loext:protection-key-digest-algorithm-2="http://www.w3.org/2000/09/xmldsig#sha1""#;
        assert_eq!(said(save("a.ods", sheet(excel), "b.xlsx")), 0);
        let own = format!(r#"table:protection-key="{}" table:protection-key-digest-algorithm="{}""#, ooxml::key::odf("a"), ooxml::key::ODF_SHA256);
        assert_eq!(said(save("a.ods", sheet(&own), "b.xlsx")), 1);
    }
}
#[cfg(test)]
pub(crate) mod macro_tests {
    use super::*;

    /// An ODT can have a note in a frame, and keeps it; a DOCX with it there is not opened.
    #[test]
    fn a_note_in_a_frame_goes_to_the_text_only_in_a_docx() {
        let d = testdir::TempDir::new("note-in-frame");
        let own = d.join("a.odt");
        let mut q = Package::from_bytes(odf::text::from_docx(&blank(odf::Kind::Text).unwrap()).unwrap().bytes).unwrap();
        let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        let k = c.rfind("</office:text>").unwrap();
        let more = r#"<text:p>Uno<draw:frame text:anchor-type="paragraph" svg:width="5cm" svg:height="2cm"><draw:text-box><text:p>Caja<text:note text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>la nota</text:p></text:note-body></text:note></text:p></draw:text-box></draw:frame></text:p>"#;
        q.set("content.xml", format!("{}{more}{}", &c[..k], &c[k..]).into_bytes());
        std::fs::write(&own, q.write().unwrap()).unwrap();
        let held = read(&own).unwrap().0;
        let part = |b: Vec<u8>, n: &str| String::from_utf8(Package::from_bytes(b).unwrap().part(n).unwrap()).unwrap();
        let (b, lost) = for_saving(&own, &own, held.clone()).unwrap();
        assert_eq!(part(b, "content.xml").matches("<text:note ").count(), 1);
        assert!(lost.is_empty(), "{lost:?}");
        // The file itself, and a tab that already is a DOCX and was read from it.
        for own in [own.clone(), d.join("b.docx")] {
            let (b, lost) = for_saving(&d.join("b.docx"), &own, held.clone()).unwrap();
            testdir::package::check("b.docx", &b);
            let x = part(b, "word/document.xml");
            assert!(x.contains(" (la nota)") && !x.contains("footnoteReference"), "{x}");
            assert_eq!(lost.iter().filter(|w| w.starts_with("un DOCX no tiene notas")).count(), usize::from(own.extension().unwrap() == "odt"));
        }
    }

    const MODULE: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE script:module PUBLIC \"-//OpenOffice.org//DTD OfficeDocument 1.0//EN\" \"module.dtd\">\n<script:module xmlns:script=\"http://openoffice.org/2000/script\" script:name=\"Module1\" script:language=\"StarBasic\">Sub Main\nMsgBox &quot;hi&quot;\nEnd Sub</script:module>";
    const LIBRARIES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE library:libraries PUBLIC \"-//OpenOffice.org//DTD OfficeDocument 1.0//EN\" \"libraries.dtd\">\n<library:libraries xmlns:library=\"http://openoffice.org/2000/library\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"><library:library library:name=\"Standard\" library:link=\"false\"/></library:libraries>";
    const LIBRARY: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE library:library PUBLIC \"-//OpenOffice.org//DTD OfficeDocument 1.0//EN\" \"library.dtd\">\n<library:library xmlns:library=\"http://openoffice.org/2000/library\" library:name=\"Standard\" library:readonly=\"false\" library:passwordprotected=\"false\"><library:element library:name=\"Module1\"/></library:library>";
    const EVENTS: &str = "<office:scripts><office:event-listeners><script:event-listener xmlns:script=\"urn:oasis:names:tc:opendocument:xmlns:script:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dom=\"http://www.w3.org/2001/xml-events\" xmlns:ooo=\"http://openoffice.org/2004/office\" script:language=\"ooo:script\" script:event-name=\"dom:load\" xlink:href=\"vnd.sun.star.script:Standard.Module1.Main?language=Basic&amp;location=document\" xlink:type=\"simple\"/></office:event-listeners></office:scripts>";

    /// A blank document of a kind, as OpenDocument, with a macro that starts when it is opened.
    fn with_macro(k: odf::Kind) -> Vec<u8> {
        let b = blank(k).unwrap();
        let b = match k {
            odf::Kind::Text => odf::text::from_docx(&b),
            odf::Kind::Sheet => odf::sheets::from_xlsx(&b),
            odf::Kind::Presentation => odf::slides::from_pptx(&b),
            odf::Kind::Drawing => odf::slides::from_pptx_drawing(&b),
        }
        .unwrap()
        .bytes;
        let mut q = Package::from_bytes(b).unwrap();
        let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
        let c = text(&mut q, "content.xml").replace("<office:scripts/>", "").replacen("<office:font-face-decls", &format!("{EVENTS}<office:font-face-decls"), 1);
        assert!(c.contains("dom:load"));
        let parts = [("Basic/script-lc.xml", LIBRARIES.as_bytes()), ("Basic/Standard/script-lb.xml", LIBRARY.as_bytes()), ("Basic/Standard/Module1.xml", MODULE)];
        let lines: String = parts.iter().map(|p| format!("<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"text/xml\"/>", p.0)).collect();
        let m = text(&mut q, "META-INF/manifest.xml").replace("</manifest:manifest>", &format!("{lines}</manifest:manifest>"));
        q.set("content.xml", c.into_bytes());
        q.set("META-INF/manifest.xml", m.into_bytes());
        parts.iter().for_each(|p| q.set(p.0, p.1.to_vec()));
        q.write().unwrap()
    }
    const KINDS: [(odf::Kind, &str, &str); 4] = [(odf::Kind::Text, "odt", "docx"), (odf::Kind::Sheet, "ods", "xlsx"), (odf::Kind::Presentation, "odp", "pptx"), (odf::Kind::Drawing, "odg", "pptx")];

    #[test]
    fn macros_stay_in_the_same_kind_of_file() {
        let d = testdir::TempDir::new("macros");
        for (k, ext, office) in KINDS {
            let p = d.join(format!("a.{ext}"));
            std::fs::write(&p, with_macro(k)).unwrap();
            let (ooxml, said) = read(&p).unwrap();
            assert!(said.iter().any(|w| w == odf::macros::NOTICE), "{ext}: {said:?}");
            let copy = d.join(format!("b.{ext}"));
            let (b, lost) = for_saving(&copy, &p, ooxml.clone()).unwrap();
            assert!(lost.is_empty(), "{ext}: {lost:?}");
            testdir::package::check(ext, &b);
            // The properties are written after them.
            let b = ooxml::properties::set_in_odf(b, &Default::default()).unwrap();
            assert!(ooxml::archive(&b).unwrap().by_name("Basic/Standard/Module1.xml").is_ok());
            let mut q = Package::from_bytes(b.clone()).unwrap();
            assert_eq!(q.part("Basic/Standard/Module1.xml").unwrap(), MODULE);
            assert!(String::from_utf8(q.part("content.xml").unwrap()).unwrap().contains("Standard.Module1.Main?language=Basic&amp;location=document"));
            // Of what is saved, nothing is remembered: they are looked for in the file.
            std::fs::write(&copy, &b).unwrap();
            crate::kept::written(&copy, crate::kept::stamp(&copy));
            assert!(for_saving(&copy, &copy, ooxml.clone()).unwrap().1.is_empty());
            let (b, lost) = for_saving(&d.join(format!("c.{office}")), &copy, ooxml).unwrap();
            assert_eq!(lost.iter().filter(|w| *w == odf::macros::NOTICE).count(), 1, "{ext}: {lost:?}");
            assert!(Package::from_bytes(b).unwrap().names().all(|n| !n.contains("basic")));
        }
    }

    /// A button of a form goes back to its ODT with what it did; in a DOCX it is a picture, and it is said.
    #[test]
    fn a_control_keeps_its_macro_in_an_odt() {
        let d = testdir::TempDir::new("control-macro");
        let p = d.join("a.odt");
        let mut q = Package::from_bytes(with_macro(odf::Kind::Text)).unwrap();
        let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        let listener = r#"<office:event-listeners><script:event-listener script:language="ooo:script" script:event-name="form:performaction" xlink:href="vnd.sun.star.script:Standard.Module1.Main?language=Basic&amp;location=document"/></office:event-listeners>"#;
        let forms = format!(r#"<office:text><office:forms><form:form form:name="F"><form:button form:name="go" xml:id="c1" form:label="Go">{listener}</form:button></form:form></office:forms><text:p>x<draw:control text:anchor-type="as-char" svg:width="3cm" svg:height="1cm" draw:control="c1"/></text:p>"#);
        assert!(c.contains("<office:text>") && c.contains("xmlns:form=") && c.contains("xmlns:script="));
        q.set("content.xml", c.replacen("<office:text>", &forms, 1).into_bytes());
        std::fs::write(&p, q.write().unwrap()).unwrap();
        let (ooxml, said) = read(&p).unwrap();
        assert_eq!(said, [odf::macros::NOTICE]);
        let (b, lost) = for_saving(&d.join("b.odt"), &p, ooxml.clone()).unwrap();
        assert!(lost.is_empty(), "{lost:?}");
        let x = String::from_utf8(Package::from_bytes(b).unwrap().part("content.xml").unwrap()).unwrap();
        let button = x.split("<form:button ").nth(1).unwrap().split("</form:button>").next().unwrap();
        assert!(button.contains("form:performaction") && button.contains("Standard.Module1.Main"), "{x}");
        let (b, lost) = for_saving(&d.join("b.docx"), &p, ooxml).unwrap();
        testdir::package::check("b.docx", &b);
        assert!(lost.iter().any(|w| w == odf::text::controls::PICTURES), "{lost:?}");
    }

    /// The lines of a list that are not of cells have no place in an XLSX, and it is said; in the ODS they stay.
    #[test]
    fn a_list_with_its_own_lines_is_said() {
        let d = testdir::TempDir::new("own-lines");
        let p = d.join("a.ods");
        for (more, says) in [("", true), (" form:source-cell-range=\"Sheet1.A1:Sheet1.A3\"", false)] {
            let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:form="urn:oasis:names:tc:opendocument:xmlns:form:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;
            let x = format!(r#"<office:document-content {ns} office:version="1.3"><office:body><office:spreadsheet><table:table table:name="Sheet1"><office:forms><form:form form:name="F"><form:listbox form:name="l" xml:id="c1" form:id="c1"{more}><form:option form:label="One"/><form:option form:label="Two"/></form:listbox></form:form></office:forms><table:shapes><draw:control svg:x="1cm" svg:y="1cm" svg:width="3cm" svg:height="2cm" draw:control="c1"/></table:shapes><table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#);
            let mut q = Package::new(&[]);
            q.set("mimetype", b"application/vnd.oasis.opendocument.spreadsheet".to_vec());
            q.set("content.xml", x.into_bytes());
            std::fs::write(&p, q.write().unwrap()).unwrap();
            let (ooxml, _) = read(&p).unwrap();
            let (b, lost) = for_saving(&d.join("b.ods"), &p, ooxml.clone()).unwrap();
            assert!(!lost.iter().any(|w| w == odf::sheets::controls::OWN_LINES), "{lost:?}");
            assert!(String::from_utf8(Package::from_bytes(b).unwrap().part("content.xml").unwrap()).unwrap().contains("form:label=\"Two\""));
            let (_, lost) = for_saving(&d.join("b.xlsx"), &p, ooxml).unwrap();
            assert_eq!(lost.iter().any(|w| w == odf::sheets::controls::OWN_LINES), says, "{lost:?}");
        }
    }

    /// Of every kind, with a password and without it; not in a file of Office.
    #[test]
    fn what_others_put_in_a_file_stays_in_it() {
        let d = testdir::TempDir::new("unknown-parts");
        for (k, ext, office) in KINDS {
            for sealed in [false, true] {
                let p = d.join(format!("{sealed}.{ext}"));
                let mut q = Package::from_bytes(with_macro(k)).unwrap();
                q.set("Things/odd.bin", b"\0odd".to_vec());
                let mut b = q.write().unwrap();
                if sealed {
                    b = encryption::odf::encrypt_with_cost(&b, "p", encryption::odf::Scheme::WholePackage, 1000, (1, 64, 1)).unwrap();
                    crate::encrypted::remember(&p, crate::encrypted::Protection::new(encryption::Password::take(&mut "p".to_string()), false));
                }
                std::fs::write(&p, b).unwrap();
                let (ooxml, _) = read(&p).unwrap();
                let (b, lost) = for_saving(&d.join(format!("other.{ext}")), &p, ooxml.clone()).unwrap();
                assert!(lost.is_empty(), "{ext}: {lost:?}");
                testdir::package::check(ext, &b);
                let mut q = Package::from_bytes(b).unwrap();
                assert_eq!(q.part("Things/odd.bin").unwrap(), b"\0odd");
                assert_eq!(q.part("Basic/Standard/Module1.xml").unwrap(), MODULE);
                let m = String::from_utf8(q.part("META-INF/manifest.xml").unwrap()).unwrap();
                assert_eq!(m.matches("\"Things/odd.bin\"").count(), 1, "{m}");
                let without = |b: Vec<u8>| Package::from_bytes(b).unwrap().names().all(|n| !n.contains("odd.bin"));
                assert!(without(for_saving(&d.join(format!("c.{office}")), &p, ooxml.clone()).unwrap().0));
                // Nor when the names of people have to go: who knows what is in it.
                crate::settings::PRIVATE_HERE.set(true);
                let (b, lost) = for_saving(&p, &p, ooxml).unwrap();
                crate::settings::PRIVATE_HERE.set(false);
                assert!(without(b) && lost.iter().any(|w| w == odf::unknown::LOST), "{lost:?}");
                crate::encrypted::forget(&p);
            }
        }
    }

    /// Whether something is written in any part of a file.
    pub(crate) fn has(b: &[u8], what: &str) -> bool {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        let all: Vec<String> = q.names().map(String::from).collect();
        all.iter().any(|n| q.part(n).unwrap().windows(what.len()).any(|w| w == what.as_bytes()))
    }
    /// A document with a chart of LibreOffice that says `SECRET` where no other program has a place.
    pub(crate) fn with_chart(k: odf::Kind) -> Vec<u8> {
        const NAMES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:chart=\"urn:oasis:names:tc:opendocument:xmlns:chart:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"";
        let value = |k: &str, v: &str| format!("<table:table-cell office:value-type=\"{k}\" office:value=\"{v}\"><text:p>{v}</text:p></table:table-cell>");
        let row = |a: &str, b: &str| format!("<table:table-row>{}{}</table:table-row>", value("string", a), value(if a == "x" { "string" } else { "float" }, b));
        let chart = format!(
            "<office:document-content {NAMES} office:version=\"1.3\"><office:automatic-styles/><office:body><office:chart><chart:chart svg:width=\"8cm\" svg:height=\"6cm\" chart:class=\"chart:bar\"><chart:plot-area chart:data-source-has-labels=\"both\" chart:only-here=\"SECRET\"><chart:axis chart:dimension=\"x\" chart:name=\"primary-x\"/><chart:axis chart:dimension=\"y\" chart:name=\"primary-y\"/><chart:series chart:values-cell-range-address=\"local-table.$B$2:.$B$3\" chart:label-cell-address=\"local-table.$B$1\" chart:class=\"chart:bar\"><chart:data-point chart:repeated=\"2\"/></chart:series></chart:plot-area><table:table table:name=\"local-table\"><table:table-header-columns><table:table-column/></table:table-header-columns><table:table-columns><table:table-column/></table:table-columns><table:table-header-rows>{}</table:table-header-rows><table:table-rows>{}{}</table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>",
            row("x", "Sales"),
            row("a", "3"),
            row("b", "5")
        );
        let b = blank(k).unwrap();
        let b = match k {
            odf::Kind::Text => odf::text::from_docx(&b),
            odf::Kind::Sheet => odf::sheets::from_xlsx(&b),
            _ => odf::slides::from_pptx(&b),
        };
        let mut q = Package::from_bytes(b.unwrap().bytes).unwrap();
        let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        let frame = "<draw:frame text:anchor-type=\"paragraph\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"6cm\"><draw:object xlink:href=\"./Object 1\" xlink:type=\"simple\"/></draw:frame>";
        let (at, frame) = match k {
            odf::Kind::Text => (c.find("</office:text>").unwrap(), format!("<text:p>{frame}</text:p>")),
            odf::Kind::Sheet => (c.find("<table:table ").and_then(|i| Some(i + c[i..].find('>')? + 1)).unwrap(), format!("<table:shapes>{frame}</table:shapes>")),
            _ => (c.find("<draw:page ").and_then(|i| Some(i + c[i..].find('>')? + 1)).unwrap(), frame.into()),
        };
        q.set("content.xml", format!("{}{frame}{}", &c[..at], &c[at..]).into_bytes());
        q.set("Object 1/content.xml", chart.clone().into_bytes());
        q.write().unwrap()
    }
    /// Nor in a file that is inside another one.
    #[test]
    fn charts_as_they_were_do_not_go_inside_others() {
        let d = testdir::TempDir::new("chart-inside");
        let p = d.join("a.ods");
        std::fs::write(&p, with_chart(odf::Kind::Sheet)).unwrap();
        let sheet = read(&p).unwrap().0;
        assert!(has(&sheet, "SECRET"));
        let around = |b: Vec<u8>, name: &str| {
            let mut q = Package::from_bytes(blank(odf::Kind::Text).unwrap()).unwrap();
            q.set(name, b);
            q.write().unwrap()
        };
        let inside = |b: &[u8], name: &str| Package::from_bytes(b.to_vec()).unwrap().part(name).unwrap();
        let (one, two) = ("word/embeddings/oleobject1.xlsx", "word/embeddings/oleobject2.docx");
        let b = around(around(sheet, one), two);
        assert!(has(&inside(&inside(&b, two), one), "SECRET"));
        let to = d.join("b.docx");
        for b in [for_others(b.clone()), for_saving(&to, &to, b).unwrap().0] {
            let x = inside(&inside(&b, two), one);
            assert!(has(&x, "Sales") && !has(&x, "SECRET"));
        }
        // With nothing to take away, it is the same file.
        let plain = around(blank(odf::Kind::Sheet).unwrap(), one);
        assert_eq!(for_others(plain.clone()), plain);
        // Thousands of files inside, each one with a chart.
        let one = Package::new(&[("xl/charts/chart1.xml", "<c:chartSpace xmlns:c=\"c\"><c:extLst><c:ext uri=\"urn:rustyoffice:odf\" xmlns:ro=\"urn:rustyoffice:odf\"><ro:original>SECRET</ro:original></c:ext></c:extLst></c:chartSpace>")]).write().unwrap();
        let mut q = Package::from_bytes(blank(odf::Kind::Text).unwrap()).unwrap();
        let name = |i: usize| format!("word/embeddings/x{i}.xlsx");
        (0..3_000).for_each(|i| q.set(&name(i), one.clone()));
        let b = q.write().unwrap();
        let t = testdir::CpuTimer::start();
        let b = for_others(b);
        assert!(t.elapsed().as_secs_f32() < 8., "{:?}", t.elapsed());
        assert!((0..3_000).step_by(500).all(|i| !has(&inside(&b, &name(i)), "SECRET")));
    }
    /// A chart as LibreOffice had it goes back to a file of its kind, and to nobody else.
    #[test]
    fn charts_as_they_were_are_only_for_opendocument() {
        let d = testdir::TempDir::new("chart-looks");
        for (k, ext, office) in &KINDS[..3] {
            let p = d.join(format!("a.{ext}"));
            std::fs::write(&p, with_chart(*k)).unwrap();
            let (ooxml, _) = read(&p).unwrap();
            assert!(has(&ooxml, "SECRET"), "{ext}");
            assert!(has(&for_saving(&p, &p, ooxml.clone()).unwrap().0, "SECRET"), "{ext}");
            // Saved as a file of Office, and saved again once it is that one.
            let to = d.join(format!("b.{office}"));
            for own in [&p, &to] {
                let (b, _) = for_saving(&to, own, ooxml.clone()).unwrap();
                testdir::package::check(office, &b);
                assert!(has(&b, "Sales") && has(&b, "c:barChart"), "{office}");
                assert!(!has(&b, "SECRET") && !has(&b, ":original"), "{office}");
            }
            assert!(!has(&for_others(ooxml.clone()), "SECRET"), "{office}");
        }
    }

    fn with_version(b: &[u8]) -> Vec<u8> {
        let v = odf::versions::Version { comment: "one".into(), date: "2026-01-31T10:20:30".into(), ..Default::default() };
        odf::versions::change(b, &odf::versions::Change::Add(v)).unwrap()
    }
    /// With a password too, however it is encrypted; and it is said if the file is gone.
    #[test]
    fn macros_and_versions_stay_in_a_file_with_a_password() {
        use encryption::odf::{decrypt, encrypt_with_cost, Scheme};
        let d = testdir::TempDir::new("macros-password");
        for scheme in [Scheme::PerEntry, Scheme::WholePackage] {
            let p = d.join("a.odt");
            let sealed = |b: &[u8]| encrypt_with_cost(b, "p", scheme, 1000, (1, 64, 1)).unwrap();
            std::fs::write(&p, sealed(&with_version(&with_macro(odf::Kind::Text)))).unwrap();
            crate::encrypted::remember(&p, crate::encrypted::Protection::new(encryption::Password::take(&mut "p".to_string()), false));
            let before = crate::kept::stamp(&p);
            let (ooxml, said) = read(&p).unwrap();
            crate::kept::said(&p, before, &said);
            let (b, lost) = for_saving(&p, &p, ooxml.clone()).unwrap();
            assert!(lost.is_empty(), "{lost:?}");
            let back = decrypt(&sealed(&b), "p").unwrap().bytes;
            assert_eq!(odf::versions::list(&back).unwrap().0.iter().map(|v| &*v.comment).collect::<Vec<_>>(), ["one"]);
            assert!(odf::kind(&odf::versions::open(&back, "Version1").unwrap()).is_some());
            assert_eq!(Package::from_bytes(back).unwrap().part("Basic/Standard/Module1.xml").unwrap(), MODULE);
            std::fs::remove_file(&p).unwrap();
            let lost = for_saving(&p, &p, ooxml).unwrap().1;
            assert_eq!(lost, [odf::macros::LOST]);
            crate::encrypted::forget(&p);
            crate::kept::forget(&p);
        }
    }

    /// LibreOffice, with macros turned off, opens what is saved and still has them.
    #[test]
    #[ignore]
    fn libreoffice_opens_the_macros_saved() {
        let d = testdir::TempDir::new("macros-lo");
        for (k, ext, _) in KINDS {
            let p = d.join(format!("a.{ext}"));
            std::fs::write(&p, with_macro(k)).unwrap();
            let saved = d.join(format!("b.{ext}"));
            std::fs::write(&saved, for_saving(&saved, &p, read(&p).unwrap().0).unwrap().0).unwrap();
            let profile = d.join("profile");
            std::fs::create_dir_all(profile.join("user")).unwrap();
            std::fs::write(profile.join("user/registrymodifications.xcu"), "<?xml version=\"1.0\" encoding=\"UTF-8\"?><oor:items xmlns:oor=\"http://openoffice.org/2001/registry\"><item oor:path=\"/org.openoffice.Office.Common/Security/Scripting\"><prop oor:name=\"DisableMacrosExecution\" oor:op=\"fuse\"><value>true</value></prop></item><item oor:path=\"/org.openoffice.Office.Common/Security/Scripting\"><prop oor:name=\"MacroSecurityLevel\" oor:op=\"fuse\"><value>3</value></prop></item></oor:items>").unwrap();
            let out = d.join("out");
            let s = std::process::Command::new("timeout")
                .args(["120", "soffice", &format!("-env:UserInstallation=file://{}", profile.display()), "--headless", "--convert-to", ext, "--outdir"])
                .args([&out, &saved])
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_DISPLAY")
                .output()
                .unwrap();
            assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stderr));
            let mut q = Package::open(&out.join(format!("b.{ext}"))).unwrap();
            let m = String::from_utf8(q.part("Basic/Standard/Module1.xml").unwrap()).unwrap();
            assert!(m.contains("Sub Main") && m.contains("MsgBox"), "{m}");
            assert!(String::from_utf8(q.part("content.xml").unwrap()).unwrap().contains("Standard.Module1.Main"), "{ext}");
        }
    }
}
