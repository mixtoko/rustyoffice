//! Objects with a document inside: the file one is opened in, who has it, and its picture.
//!
//! Opening one leaves its content in a private file of the cache, with the program that has the
//! object written beside it (`HOLDER`). Saving that file hands its path back to that program
//! (`RETURN`), which puts what it has now in the document.
use crate::component::Component;
use crate::{platform, sheet_view::SheetView};
use ooxml::embedded::{by_ext, Format, Kind, MAX_BYTES};
use ooxml::stand_in;
use render::Fonts;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

/// What goes before the path of an object that was saved, in the list of files to open.
pub const RETURN: &str = "+objeto:";
const HOLDER: &str = "holder";

fn base() -> Option<PathBuf> {
    crate::libreoffice::cache().map(|d| d.join("embedded"))
}
/// The folder of an object, if the file is one: also when nobody has it any longer.
fn folder_of(p: &Path) -> Option<&Path> {
    let d = p.parent()?;
    // One of those that `leave` makes, and not a way up from there: it is deleted afterwards.
    let (a, b) = d.file_name()?.to_str()?.split_once('-')?;
    let number = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    (number(a) && number(b) && p.file_name().is_some() && d.parent()? == base()?).then_some(d)
}
pub fn is_child(p: &Path) -> bool {
    folder_of(p).is_some()
}
/// The program that has the object of a file, while it has it.
pub fn holder(p: &Path) -> Option<Component> {
    let s = std::fs::read_to_string(folder_of(p)?.join(HOLDER)).ok()?;
    Component::from_id(&s)
}
/// Leaves a content in a file to open it. `title` is what is shown of its name.
pub fn leave(b: &[u8], f: &Format, title: &str, holder: Component) -> std::io::Result<PathBuf> {
    static N: AtomicU32 = AtomicU32::new(0);
    let base = base().ok_or_else(|| std::io::Error::other("no hay carpeta de caché"))?;
    let d = base.join(format!("{}-{}", ooxml::own_number(), N.fetch_add(1, Relaxed)));
    let _ = std::fs::remove_dir_all(&d);
    platform::private_dir(&d)?;
    let name = ooxml::embedded::clean_name(title);
    let p = d.join(format!("{}.{}", if name.is_empty() { "objeto" } else { &name }, f.ext));
    std::fs::write(&p, b)?;
    platform::make_private(&p);
    std::fs::write(d.join(HOLDER), holder.id())?;
    Ok(p)
}
/// Whoever has the object closes: what is saved in the file no longer goes anywhere.
pub fn release(p: &Path) {
    if let Some(d) = folder_of(p) {
        let _ = std::fs::remove_file(d.join(HOLDER));
    }
}
/// The file was closed.
pub fn remove(p: &Path) {
    if let Some(d) = folder_of(p) {
        let _ = std::fs::remove_dir_all(d);
    }
}
/// As a program starts: nobody has the objects it had when it ended, and old files go.
pub fn clear(own: Component) {
    let Some(d) = base().and_then(|b| std::fs::read_dir(b).ok()) else { return };
    for d in d.flatten().filter(|d| d.file_type().is_ok_and(|t| t.is_dir())).map(|d| d.path()) {
        let mark = d.join(HOLDER);
        if std::fs::read_to_string(&mark).is_ok_and(|s| s == own.id()) {
            let _ = std::fs::remove_file(&mark);
        }
        let age = std::fs::metadata(&d).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if !mark.exists() && age.is_some_and(|t| t.as_secs() > 86_400) {
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}
/// What is handed to a program to tell it that an object was saved.
pub fn message(p: &Path) -> PathBuf {
    let mut m = std::ffi::OsString::from(RETURN);
    m.push(p);
    m.into()
}
/// The file such a message is about.
pub fn returned(p: &Path) -> Option<PathBuf> {
    let b = platform::path_to_bytes(p)?;
    platform::path_from_bytes(b.strip_prefix(RETURN.as_bytes())?).filter(|p| is_child(p))
}
/// Of ours, also the empty one that only asks whether there is somebody.
pub fn is_message(p: &Path) -> bool {
    p.as_os_str().as_encoded_bytes().starts_with(RETURN.as_bytes())
}
/// Whether there is nothing else to open: the window does not come forward for them.
pub fn only_returned(v: &[PathBuf]) -> bool {
    !v.is_empty() && v.iter().all(|p| is_message(p))
}

fn odf_kind(k: Kind) -> odf::Kind {
    match k {
        Kind::Text => odf::Kind::Text,
        Kind::Sheet => odf::Kind::Sheet,
        Kind::Slides => odf::Kind::Presentation,
        Kind::Drawing => odf::Kind::Drawing,
    }
}
/// A new one, with nothing in it.
pub fn blank(k: Kind) -> Result<(Vec<u8>, Format), String> {
    let b = crate::formats::blank(odf_kind(k))?;
    let (b, ext) = match k {
        Kind::Text => (b, "docx"),
        Kind::Sheet => (b, "xlsx"),
        Kind::Slides => (b, "pptx"),
        Kind::Drawing => (odf::slides::from_pptx_drawing(&b)?.bytes, "odg"),
    };
    Ok((b, by_ext(ext).ok_or("no se ha podido leer")?))
}
/// A sheet with those cells and nothing else.
pub fn of_cells(t: &spreadsheet::clip_table::Pasted) -> Result<(Vec<u8>, Format), String> {
    let (b, f) = blank(Kind::Sheet)?;
    let q = || ooxml::Package::from_bytes(b.clone()).map_err(|e| e.to_string());
    let mut l = spreadsheet::Workbook::from_package(&mut q()?, &mut |_| {}).map_err(|e| e.to_string())?;
    let mut e = spreadsheet::edit::Editor::from_package(q()?).map_err(|e| e.to_string())?;
    e.paste_table(&mut l, 0, (0, 0), t, true)?;
    Ok((e.bytes(&l)?, f))
}
/// A file as an object: as it is if it can be inside another, or else translated.
pub fn from_file(p: &Path) -> Result<(Vec<u8>, Format), String> {
    const FOREIGN: &str = "solo se pueden insertar textos, hojas de cálculo, presentaciones y dibujos";
    let m = std::fs::metadata(p).map_err(ooxml::why_not_read)?;
    if !m.is_file() || m.len() > MAX_BYTES as u64 {
        return Err("el objeto es demasiado grande".into());
    }
    let b = std::fs::read(p).map_err(ooxml::why_not_read)?;
    if let Some(f) = ooxml::embedded::format(&b) {
        return Ok((b, f));
    }
    if p.extension().is_some_and(|e| ["csv", "tsv", "tab"].iter().any(|x| e.eq_ignore_ascii_case(x))) {
        let o = spreadsheet::csv::detect(&b).0;
        let (l, mut e) = spreadsheet::csv::import(&b, &o, &p.file_stem().unwrap_or_default().to_string_lossy())?;
        return Ok((e.bytes(&l)?, by_ext("xlsx").ok_or(FOREIGN)?));
    }
    let k = match crate::formats::kind(p) {
        Some(odf::Kind::Text) => Kind::Text,
        Some(odf::Kind::Sheet) => Kind::Sheet,
        Some(odf::Kind::Presentation) => Kind::Slides,
        _ => return Err(FOREIGN.into()),
    };
    let b = crate::formats::read(p).map_err(|e| crate::formats::foreign(&e).unwrap_or(e))?.0;
    match ooxml::embedded::format(&b) {
        // Whoever opens the document may open the object with another program.
        Some(f) if f.kind == k => Ok((document::edit::for_word(b)?.0, f)),
        _ => Err(FOREIGN.into()),
    }
}

/// How an object looks: its PNG and its size in points.
pub struct Look {
    pub png: Vec<u8>,
    pub size: (f32, f32),
}
/// Paints a content. `before` is the one it takes the place of, to show the same part of it.
pub fn look(b: &[u8], f: &Format, before: Option<&[u8]>, fonts: &mut Fonts) -> Result<Look, String> {
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| paint(b, f, before, fonts)));
    r.unwrap_or_else(|_| Err("no se ha podido leer".into()))
}
fn as_ooxml(b: &[u8], f: &Format) -> Result<Arc<Vec<u8>>, String> {
    if !f.is_odf() {
        return Ok(Arc::new(b.to_vec()));
    }
    Ok(Arc::new(match f.kind {
        Kind::Text => odf::text::to_docx(b),
        Kind::Sheet => odf::sheets::to_xlsx(b),
        Kind::Slides | Kind::Drawing => odf::slides::to_pptx(b),
    }?
    .bytes))
}
/// How the picture of an object that has none we understand is painted.
fn seen(b: &[u8], size: (f32, f32)) -> Option<Vec<u8>> {
    let f = ooxml::embedded::format(b)?;
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fitted(b, &f, size, &mut Fonts::default()))).ok()?.ok()
}
/// Those pictures, painted, for the formats that others read.
/// If some cannot be, it is among the warnings.
pub fn painted(b: Vec<u8>, warnings: &mut Vec<String>) -> Vec<u8> {
    let b = Arc::new(b);
    let new = stand_in::painted(&b, &seen);
    if new.unseen && !warnings.iter().any(|w| w == odf::objects::UNSEEN) {
        warnings.push(odf::objects::UNSEEN.into());
    }
    new.bytes.unwrap_or_else(|| Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()))
}
/// The number of a tab that is going to show a document, and whether it was closed meanwhile.
pub type Shown<'a> = (u64, &'a std::sync::atomic::AtomicBool);
/// The objects of that document are painted as they are seen, until the tab is `closed`.
pub fn shown((id, closed): Shown, package: &Arc<Vec<u8>>) {
    stand_in::PAINT.get_or_init(|| seen);
    stand_in::open(id, package, &|| closed.load(std::sync::atomic::Ordering::SeqCst));
}
/// The same for one that comes from no file, with the number of its tab.
pub fn shown_copy(id: u64, package: &[u8]) {
    if !ooxml::archive(package).is_ok_and(|z| z.file_names().any(|n| n.is_ok_and(|n| n.contains("/embeddings/")))) {
        return;
    }
    stand_in::PAINT.get_or_init(|| seen);
    stand_in::open(id, &Arc::new(package.to_vec()), &|| false);
}
/// The tab is gone, and said so before in what `shown` looks at.
pub fn closed(id: u64) {
    stand_in::close(id);
}
/// Whether the windows are told when an object is ready, and so do not wait for it.
pub fn later() -> bool {
    stand_in::WAKE.get().is_some()
}
pub fn wake_with(e: crate::ui::EventSender) {
    stand_in::WAKE.get_or_init(|| Box::new(move || e(crate::ui::Event::Painted)));
}
/// The PNG of a content for a frame of that size: as big as it is, and smaller if it does not fit.
pub fn fitted(b: &[u8], f: &Format, (w, h): (f32, f32), fonts: &mut Fonts) -> Result<Vec<u8>, String> {
    let (commands, mut a, inside) = drawn(b, f, None, fonts)?;
    if f.kind == Kind::Text {
        // Its lines are as wide as they are, not as the page.
        let seen: Vec<_> = commands.iter().filter(|c| within(c, a[1], a[1] + a[3])).cloned().collect();
        a[2] = render::sprite::bounds(&seen).map_or(a[2], |b| (b[2] - a[0]).clamp(1., a[2]));
    }
    if !matches!(f.kind, Kind::Slides | Kind::Drawing) {
        let k = (a[2] / w).max(a[3] / h).max(1.);
        (a[2], a[3]) = (w * k, h * k);
    }
    Ok(stand_in::within(&inside, || crate::ui::clip_io::paint_png(&commands, a, 72.)).ok_or("no se ha podido leer")?)
}
fn paint(b: &[u8], f: &Format, before: Option<&[u8]>, fonts: &mut Fonts) -> Result<Look, String> {
    let (commands, area, inside) = drawn(b, f, before, fonts)?;
    let png = stand_in::within(&inside, || crate::ui::clip_io::paint_png(&commands, area, 72.)).ok_or("no se ha podido leer")?;
    Ok(Look { png, size: (area[2], area[3]) })
}
/// What a content has to paint, the part of it that is seen, and the package where its own objects are.
type Drawn = (Vec<render::Command>, [f32; 4], Arc<Vec<u8>>);
fn drawn(b: &[u8], f: &Format, before: Option<&[u8]>, fonts: &mut Fonts) -> Result<Drawn, String> {
    let package = as_ooxml(b, f)?;
    let x = package.clone();
    let e = |e: ooxml::Error| e.to_string();
    let (mut commands, area) = match f.kind {
        Kind::Text => {
            let mut q = ooxml::Package::from_shared(x).map_err(e)?;
            let d = document::Document::from_package(&mut q).map_err(e)?;
            let mut pages = vec![];
            let _ = layout::layout_first(&d, fonts, 1, &mut pages);
            let p = match pages.into_iter().next() {
                Some(p) => p,
                None => layout::layout(&d, fonts).into_iter().next().ok_or("no se ha podido leer")?,
            };
            let [top, right, bottom, left] = p.margin;
            let (w, h) = ((p.width - left - right).max(20.), (p.height - top - bottom).max(20.));
            // As tall as what it has, up to the page.
            let end = render::sprite::bounds(&p.commands.iter().filter(|c| within(c, top, top + h)).cloned().collect::<Vec<_>>()).map_or(0., |b| b[3] - top);
            (p.commands, [left, top, w, end.max(28.).min(h)])
        }
        Kind::Sheet => {
            let read = |x: Arc<Vec<u8>>| -> Result<spreadsheet::Workbook, String> {
                let mut q = ooxml::Package::from_shared(x).map_err(e)?;
                spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).map_err(e)
            };
            let old = before.and_then(|b| read(as_ooxml(b, &ooxml::embedded::format(b)?).ok()?).ok());
            let shown = shown_cells(&x);
            let (c, w, h) = SheetView::as_object(read(x)?, shown, old, fonts).ok_or("no se ha podido leer")?;
            (c, [0., 0., w, h])
        }
        Kind::Slides | Kind::Drawing => {
            let mut e = presentation::edit::Editor::new(x.to_vec())?;
            let mut p = e.draw(0, fonts)?.0;
            let all = [0., 0., p.width, p.height];
            // The page of a drawing is not part of it, unless it has a color of its own.
            if f.kind == Kind::Drawing && matches!(p.commands.first(), Some(render::Command::Rect { color: 0xFFFFFF, w, h, .. }) if [*w, *h] == all[2..]) {
                p.commands.remove(0);
            }
            let area = render::sprite::bounds(&p.commands).filter(|_| f.kind == Kind::Drawing).map_or(all, |b| {
                let (x, y) = (b[0].max(0.), b[1].max(0.));
                let (w, h) = (b[2].min(p.width) - x, b[3].min(p.height) - y);
                if w > 1. && h > 1. { [x, y, w, h] } else { all }
            });
            (p.commands, area)
        }
    };
    render::for_paper(&mut commands);
    Ok((commands, area, package))
}
/// Whether something is in the body of the page, and not in its header or footer.
fn within(c: &render::Command, top: f32, bottom: f32) -> bool {
    render::sprite::bounds(std::slice::from_ref(c)).is_none_or(|b| b[1] < bottom && b[3] > top + 1.)
}
/// The cells a workbook says it shows when it is inside another document.
fn shown_cells(x: &[u8]) -> Option<spreadsheet::Range> {
    let mut q = ooxml::Package::from_bytes(x.to_vec()).ok()?;
    let part = q.primary().ok()?;
    spreadsheet::Range::read(&q.xml(&part).ok()?.child("oleSize")?.attr("ref")?.replace('$', ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_for_an_object_says_who_has_it() {
        let f = by_ext("xlsx").unwrap();
        let p = leave(b"PK", &f, "Objeto de ../Informe: 1", Component::Writer).unwrap();
        assert!(is_child(&p) && p.file_name().unwrap().to_string_lossy().ends_with("Informe 1.xlsx"), "{p:?}");
        assert_eq!(holder(&p), Some(Component::Writer));
        assert_eq!(returned(&message(&p)), Some(p.clone()));
        // Only what is ours comes back.
        assert_eq!(returned(Path::new("+objeto:/etc/passwd")), None);
        assert_eq!(returned(&p), None);
        release(&p);
        assert!(holder(&p).is_none() && is_child(&p) && p.exists());
        remove(&p);
        assert!(!p.exists());
        assert!(!is_child(Path::new("/tmp/a.xlsx")) && holder(Path::new("/a")).is_none());
    }

    /// What goes up from the folder of the objects is not the folder of an object: closing it
    /// would take the whole cache away.
    #[test]
    fn only_the_folders_made_here_are_ours() {
        let b = base().unwrap();
        for p in ["../a.docx", "./a.docx", "otra/a.docx", "12-x/a.docx", "a.docx", "12-3/b/a.docx"] {
            assert!(!is_child(&b.join(p)), "{p}");
        }
        assert!(is_child(&b.join("12-3/a.docx")));
    }

    #[test]
    fn names_that_are_long_in_bytes_can_be_written() {
        let f = by_ext("docx").unwrap();
        let p = leave(b"PK", &f, &"\u{65e5}".repeat(200), Component::Writer).unwrap();
        remove(&p);
    }

    /// With hardly any room for text, with everything out of its page, and a small drawing.
    #[test]
    fn odd_pages_have_a_picture_too() {
        let mut fonts = Fonts::default();
        let mut q = ooxml::Package::from_bytes(blank(Kind::Text).unwrap().0).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        let i = x.find("<w:pgSz").unwrap();
        let j = x[i..].find("</w:sectPr>").unwrap() + i;
        let x = format!("{}<w:pgSz w:w=\"900\" w:h=\"900\"/><w:pgMar w:top=\"1440\" w:bottom=\"1440\" w:left=\"200\" w:right=\"200\"/>{}", &x[..i], &x[j..]);
        q.set("word/document.xml", x.into_bytes());
        look(&q.write().unwrap(), &by_ext("docx").unwrap(), None, &mut fonts).unwrap();

        let mut e = presentation::edit::Editor::new(crate::formats::blank(odf::Kind::Drawing).unwrap()).unwrap();
        let id = e.insert_embedded(0, b"PK".to_vec(), &by_ext("xlsx").unwrap(), paint_one(), (90., 40.)).unwrap();
        e.set_boxes(0, &[(id, [-900., -900., 90., 40.])]).unwrap();
        let odg = odf::slides::from_pptx_drawing(&e.bytes().unwrap()).unwrap().bytes;
        look(&odg, &by_ext("odg").unwrap(), None, &mut fonts).unwrap();
        // Only what is drawn, not its page.
        e.set_boxes(0, &[(id, [100., 100., 90., 40.])]).unwrap();
        let odg = odf::slides::from_pptx_drawing(&e.bytes().unwrap()).unwrap().bytes;
        let l = look(&odg, &by_ext("odg").unwrap(), None, &mut fonts).unwrap();
        assert!(l.size.0 < 120. && l.size.1 < 60., "{:?}", l.size);
    }
    fn paint_one() -> Vec<u8> {
        crate::ui::clip_io::paint_png(&[], [0., 0., 10., 10.], 72.).unwrap()
    }

    #[test]
    fn every_kind_has_a_picture_even_blank() {
        let mut fonts = Fonts::default();
        for k in [Kind::Text, Kind::Sheet, Kind::Slides, Kind::Drawing] {
            let (b, f) = blank(k).unwrap();
            assert_eq!(f.kind, k);
            assert_eq!(ooxml::embedded::format(&b), Some(f));
            let l = look(&b, &f, None, &mut fonts).unwrap();
            assert!(l.size.0 > 20. && l.size.1 > 20. && l.png.starts_with(b"\x89PNG"), "{k:?} {:?}", l.size);
        }
        let docx = by_ext("docx").unwrap();
        assert!(look(b"PK broken", &docx, None, &mut fonts).is_err());
    }
}
