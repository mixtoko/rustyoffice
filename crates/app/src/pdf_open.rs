//! PDF files in RustyDraw: translated to an ODG drawing (`pdf_import`) and then to the PPTX the
//! slide engine edits. The drawing is never written over the PDF: saving offers ODG.
//!
//! The first page is shown before the rest is converted, and the last translation is kept, so
//! starting to edit or saving a copy does not convert the whole file again.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// Most pages a drawing takes (as many as the slide engine reads).
pub const MAX_PAGES: usize = 5000;

type Stamp = (Option<std::time::SystemTime>, u64);
struct Last {
    path: PathBuf,
    stamp: Stamp,
    pptx: Vec<u8>,
    warnings: Vec<String>,
}
static LAST: Mutex<Option<Last>> = Mutex::new(None);
/// What is kept of each PDF that has been read whole, as more than one may be opened at a time.
struct Known {
    path: PathBuf,
    stamp: Stamp,
    /// It has fields to fill in.
    form: bool,
    /// Something of it is not drawn.
    incomplete: bool,
}
static KNOWN: Mutex<Vec<Known>> = Mutex::new(vec![]);
const MAX_KNOWN: usize = 256;

thread_local! {
    /// Set when the tab whose file this thread reads is closed.
    static CANCEL: std::cell::RefCell<Option<Arc<AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f`, whose conversions of PDFs stop as soon as `closed` is set.
pub fn stopped_by<R>(closed: Arc<AtomicBool>, f: impl FnOnce() -> R) -> R {
    let before = CANCEL.with(|c| c.replace(Some(closed)));
    let r = f();
    CANCEL.with(|c| *c.borrow_mut() = before);
    r
}

/// What the closed tab gets instead of its conversion.
const CANCELLED: &str = "Se ha cancelado la conversión";

fn stamp(p: &Path) -> Stamp {
    std::fs::metadata(p).map(|m| (m.modified().ok(), m.len())).unwrap_or((None, 0))
}

/// Whether a family is installed or bundled, asked once per family by the importer.
fn installed() -> impl Fn(&str) -> bool {
    let fonts = std::cell::RefCell::new(render::Fonts::default());
    move |n: &str| matches!(n.to_ascii_lowercase().as_str(), "carlito" | "caladea") || fonts.borrow_mut().exact(n).is_some()
}

/// The PDF in `b` as PPTX, with what was lost, whether it has a form that may be filled in, and whether something of
/// it is not there.
fn translate(p: &Path, b: Vec<u8>, first_only: bool) -> Result<(Vec<u8>, Vec<String>, bool, bool), String> {
    converted(&crate::encrypted::open_pdf(p, b)?, first_only)
}
fn converted(doc: &pdf_import::Document, first_only: bool) -> Result<(Vec<u8>, Vec<String>, bool, bool), String> {
    let n = doc.page_count();
    let ok = installed();
    let cancel = CANCEL.with(|c| c.borrow().clone());
    let opts = pdf_import::Options { installed: Some(&ok), cancel: cancel.clone() };
    let c = pdf_import::convert(doc, 0..if first_only { 1 } else { n.min(MAX_PAGES) }, &opts);
    if cancel.is_some_and(|c| c.load(Relaxed)) {
        return Err(CANCELLED.into());
    }
    let mut warnings = c.warnings;
    if n > MAX_PAGES && !first_only {
        warnings.push(trf!("el PDF tiene {} páginas: solo se abren las {} primeras", n, MAX_PAGES));
    }
    let x = odf::slides::to_pptx(&c.odg).map_err(|e| format!("{}{e}", crate::formats::FOREIGN))?;
    let incomplete = c.incomplete || x.warnings.iter().any(|w| odf::slides::is_left_out(w));
    warnings.extend(x.warnings);
    Ok((x.bytes, warnings, !first_only && doc.has_form() && doc.may_fill(), incomplete))
}

/// The whole PDF as PPTX (from the last translation if the file has not changed).
pub fn read(p: &Path, b: Vec<u8>) -> Result<(Vec<u8>, Vec<String>), String> {
    let now = stamp(p);
    let path = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    {
        let last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(l) = last.as_ref().filter(|l| now.0.is_some() && l.path == path && l.stamp == now) {
            return Ok((l.pptx.clone(), l.warnings.clone()));
        }
    }
    let (pptx, warnings, form, incomplete) = translate(p, b, false)?;
    {
        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        known.retain(|x| x.path != path);
        if known.len() >= MAX_KNOWN {
            known.remove(0);
        }
        known.push(Known { path: path.clone(), stamp: now, form, incomplete });
    }
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Last { path, stamp: now, pptx: pptx.clone(), warnings: warnings.clone() });
    Ok((pptx, warnings))
}

/// The first page alone, to show it while the rest is converted. `None` if the file is not a
/// PDF of several pages, or the whole of it is already translated.
pub fn first_page(p: &Path) -> Option<ooxml::Package> {
    if !crate::formats::pdf(p) {
        return None;
    }
    let path = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    if LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|l| l.path == path && l.stamp == stamp(p)) {
        return None;
    }
    let b = std::fs::read(p).ok()?;
    let (pptx, ..) = translate(p, b, true).ok()?;
    ooxml::Package::from_bytes(pptx).ok()
}

/// Whether the PDF just read has fields that may be filled in.
pub fn has_form(p: &Path) -> bool {
    if !crate::formats::pdf(p) {
        return false;
    }
    let path = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|x| x.path == path && x.form)
}

/// Whether something of the PDF is not in what is seen of it: what was found on reading the whole file, or, if that
/// is not known of the file as it is now (`b`), what comes out of reading it again. `None` if it cannot be read.
pub fn incomplete(p: &Path, b: Vec<u8>, password: Option<&str>) -> Option<bool> {
    let path = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let now = stamp(p);
    if let Some(k) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|k| now.0.is_some() && k.path == path && k.stamp == now) {
        return Some(k.incomplete);
    }
    Some(converted(&pdf_import::Document::open(b, password).ok()?, false).ok()?.3)
}

/// Forgets the kept translation (the tab was closed).
pub fn forget(p: &Path) {
    let path = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    KNOWN.lock().unwrap_or_else(|e| e.into_inner()).retain(|x| x.path != path);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.as_ref().is_some_and(|l| l.path == path) {
        *last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kept translation is one for the whole program: tests that use it go one at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn closing_the_tab_stops_the_conversion() {
        let _one = one_at_a_time();
        let d = testdir::TempDir::new("pdf-cancel");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("c.pdf");
        std::fs::write(&p, include_bytes!("../../pdf_import/tests/fixtures/libreoffice-draw.pdf")).unwrap();
        let closed = Arc::new(AtomicBool::new(true));
        assert!(stopped_by(closed.clone(), || read(&p, std::fs::read(&p).unwrap())).is_err());
        assert!(stopped_by(closed, || first_page(&p)).is_none());
        // Nothing kept from it, and without the flag it reads.
        assert!(read(&p, std::fs::read(&p).unwrap()).is_ok());
        forget(&p);
    }

    #[test]
    fn a_pdf_opens_as_a_drawing_and_is_never_overwritten() {
        let _one = one_at_a_time();
        let d = testdir::TempDir::new("pdf-open");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.pdf");
        std::fs::write(&p, include_bytes!("../../pdf_import/tests/fixtures/libreoffice-draw.pdf")).unwrap();
        assert!(crate::formats::pdf(&p) && crate::formats::read_only(&p));
        assert_eq!(crate::formats::kind(&p), Some(odf::Kind::Drawing));
        assert_eq!(crate::component::Component::from_path(&p), Some(crate::component::Component::Draw));
        let (pptx, _) = crate::formats::read(&p).unwrap();
        assert!(ooxml::Package::from_bytes(pptx.clone()).unwrap().exists("ppt/presentation.xml"));
        // Kept: the second read is the same bytes, without converting again.
        assert_eq!(read(&p, vec![]).unwrap().0, pptx);
        assert!(first_page(&p).is_none());
        forget(&p);
        assert!(first_page(&p).is_some());
        // Saving goes to ODG and leaves the PDF as it was.
        assert!(crate::formats::for_saving(&p, &p, pptx.clone()).is_err() || crate::formats::read_only(&p));
        let (odg, _) = crate::formats::for_saving(&d.join("a.odg"), &p, pptx).unwrap();
        assert_eq!(odf::kind(&odg), Some(odf::Kind::Drawing));
        // Something else named .pdf is not one.
        let q = d.join("b.pdf");
        std::fs::write(&q, b"not a pdf").unwrap();
        assert!(!crate::formats::pdf(&q));
        // Text that mentions the header near its start is still text; a PDF after some junk,
        // named so, is a PDF.
        let md = d.join("notes.md");
        std::fs::write(&md, b"# Notes\n\nA file starts with %PDF-1.7 and then...\n").unwrap();
        assert!(!crate::formats::pdf(&md) && crate::formats::kind(&md) != Some(odf::Kind::Drawing));
        assert!(crate::formats::read(&md).is_ok());
        let junk = d.join("c.pdf");
        let mut b = b"junk before\n".to_vec();
        b.extend_from_slice(include_bytes!("../../pdf_import/tests/fixtures/libreoffice-draw.pdf"));
        std::fs::write(&junk, b).unwrap();
        assert!(crate::formats::pdf(&junk));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
