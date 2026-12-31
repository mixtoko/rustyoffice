//! PDF import for RustyDraw: each page of a PDF becomes a drawing page of an ODG package, with
//! its text in editable boxes, its vector paths as shapes and its pictures. The ODG is then read
//! like any other (`odf::slides::to_pptx`).
//!
//! The file is untrusted: sizes, counts, nesting and decompression are bounded, nothing panics
//! and nothing is fetched. The text uses the fonts of the file, which go in the drawing
//! (`embed`), or installed ones chosen by name and flags.
mod annots;
mod bilevel;
mod clip;
mod cmap;
mod color;
mod content;
mod embed;
pub mod field_look;
mod file;
mod filters;
mod font;
pub mod forms;
mod image;
mod jpx;
mod object;
mod odg;
mod rebuilt;
mod shade;
pub mod signed;
mod tables;
mod text;
mod update;
mod write;
#[doc(hidden)]
pub use write::{check_kept, check_signed};

use content::{Interp, Item, Letters, M};
use object::{Dict, Obj};
use std::rc::Rc;

pub use file::MAX_FILE;

/// Most pages read.
const MAX_PAGES: usize = 20_000;
/// Streams that the content of a page is made of.
const MAX_CONTENTS: usize = 10_000;
/// Bytes of the content of a page that are the same stream once more.
const MAX_AGAIN: usize = 16 << 20;
/// Longest side of a page of a drawing, in points (56 inches, what the slide engine takes).
const MAX_SIDE: f64 = 4032.;

#[derive(Debug, PartialEq)]
pub enum Error {
    /// Not a PDF file.
    NotPdf,
    /// Encrypted: the password is needed (`wrong`: the one given does not open it).
    Password { wrong: bool },
    TooLarge,
    Unsupported(String),
    Damaged(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::NotPdf => write!(f, "no es un archivo PDF"),
            Error::Password { .. } => write!(f, "el PDF está protegido con contraseña"),
            Error::TooLarge => write!(f, "el PDF es demasiado grande"),
            Error::Unsupported(s) => write!(f, "el PDF usa algo que no se puede leer: {s}"),
            Error::Damaged(s) => write!(f, "el PDF está dañado: {s}"),
        }
    }
}

impl From<file::Error> for Error {
    fn from(e: file::Error) -> Error {
        match e {
            file::Error::NotPdf => Error::NotPdf,
            file::Error::TooLarge => Error::TooLarge,
            file::Error::Password(wrong) => Error::Password { wrong },
            file::Error::Unsupported(s) => Error::Unsupported(s),
            file::Error::Damaged(s) => Error::Damaged(s),
        }
    }
}

/// Whether the bytes are a PDF: the header at the start, or, for a file named `.pdf`
/// (`named`), after some junk in the first kilobyte, as readers accept.
pub fn is_pdf(b: &[u8], named: bool) -> bool {
    b.starts_with(b"%PDF-") || (named && b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-"))
}

struct PageRef {
    /// Its object, if it is one of its own.
    at: Option<(u32, u16)>,
    resources: Option<Rc<Dict>>,
    contents: Option<Obj>,
    annots: Option<Obj>,
    /// Visible box, in default user space.
    bbox: [f64; 4],
    rotate: i64,
}

/// An open PDF: its structure and the list of pages; the content of a page is only read when
/// it is converted.
pub struct Document {
    file: file::File,
    pages: Vec<PageRef>,
    /// The page tree had more pages than are read.
    pages_cut: bool,
}

fn rect(f: &file::File, o: Option<&Obj>) -> Option<[f64; 4]> {
    let o = f.resolve(o?);
    let a: Vec<f64> = o.as_array()?.iter().map(|x| f.resolve(x).as_f64().unwrap_or(0.)).collect();
    if a.len() != 4 {
        return None;
    }
    let r = [a[0].min(a[2]), a[1].min(a[3]), a[0].max(a[2]), a[1].max(a[3])];
    (r[2] - r[0] >= 1. && r[3] - r[1] >= 1. && r.iter().all(|v| v.abs() < 1e6)).then_some(r)
}

impl Document {
    pub fn open(data: Vec<u8>, password: Option<&str>) -> Result<Document, Error> {
        let file = file::File::open(data, password)?;
        let mut d = Document { file, pages: vec![], pages_cut: false };
        d.collect_pages();
        if d.pages.is_empty() {
            return Err(Error::Damaged("no tiene páginas".into()));
        }
        Ok(d)
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }
    pub fn encrypted(&self) -> bool {
        self.file.encrypted()
    }
    /// Whether its permissions let the form be filled in.
    pub fn may_fill(&self) -> bool {
        self.file.may_fill()
    }

    fn collect_pages(&mut self) {
        let f = &self.file;
        let cat = f.catalog();
        let Some(root) = cat.get(b"Pages").cloned() else { return };
        // (node, inherited resources, media box, crop box, rotation)
        type Inherited = (Option<Rc<Dict>>, Option<[f64; 4]>, Option<[f64; 4]>, i64);
        // Resources read once, shared by the pages that use them.
        let mut shared: std::collections::HashMap<u32, Rc<Dict>> = Default::default();
        let mut stack: Vec<(Obj, Inherited, usize)> = vec![(root, (None, None, None, 0), 0)];
        let mut seen: std::collections::HashSet<u32> = Default::default();
        let mut pages = vec![];
        let mut visits = 0;
        let mut cut = false;
        while let Some((node, inh, depth)) = stack.pop() {
            visits += 1;
            if visits > 4 * MAX_PAGES || pages.len() >= MAX_PAGES || depth > 64 {
                cut = true;
                break;
            }
            if let Obj::Ref(n, _) = node {
                if !seen.insert(n) {
                    continue;
                }
            }
            let o = f.resolve(&node);
            let Some(d) = o.as_dict() else { continue };
            let res = match d.get(b"Resources") {
                Some(r @ Obj::Ref(n, _)) => match shared.get(n) {
                    Some(x) => Some(x.clone()),
                    None => {
                        let x = f.resolve(r).as_dict().cloned().map(Rc::new);
                        if let Some(x) = &x {
                            shared.insert(*n, x.clone());
                        }
                        x
                    }
                },
                Some(r) => r.as_dict().cloned().map(Rc::new),
                None => inh.0.clone(),
            };
            let media = rect(f, d.get(b"MediaBox")).or(inh.1);
            let crop = rect(f, d.get(b"CropBox")).or(inh.2);
            let rotate = d.get(b"Rotate").and_then(|x| f.resolve(x).as_i64()).unwrap_or(inh.3);
            let kids = d.get(b"Kids").map(|k| f.resolve(k));
            let is_page = d.get(b"Type").and_then(|t| t.as_name()) == Some(b"Page") || kids.as_ref().and_then(|k| k.as_array()).is_none();
            if is_page {
                let media = media.unwrap_or([0., 0., 612., 792.]);
                let bbox = crop.map(|c| content::intersect(c, media)).filter(|c| c[2] - c[0] >= 1. && c[3] - c[1] >= 1.).unwrap_or(media);
                let at = if let Obj::Ref(n, g) = node { Some((n, g)) } else { None };
                pages.push(PageRef { at, resources: res, contents: d.get(b"Contents").cloned(), annots: d.get(b"Annots").cloned(), bbox, rotate: rotate.rem_euclid(360) / 90 * 90 });
            } else if let Some(k) = kids.as_ref().and_then(|k| k.as_array()) {
                // Of those that do not fit, the last ones are left out, as when there are too many pages.
                cut |= k.len() > MAX_PAGES;
                for kid in k.iter().take(MAX_PAGES).rev() {
                    stack.push((kid.clone(), (res.clone(), media, crop, rotate), depth + 1));
                }
            }
        }
        self.pages = pages;
        self.pages_cut = cut;
    }

    /// It has a form of the kind that only some programs draw, in place of the pages.
    fn has_xfa(&self) -> bool {
        self.file.catalog().get(b"AcroForm").is_some_and(|a| self.file.resolve(a).as_dict().is_some_and(|d| d.get(b"XFA").is_some()))
    }

    /// The size of page `i` as shown, in points.
    pub fn page_size(&self, i: usize) -> Option<(f64, f64)> {
        let p = self.pages.get(i)?;
        let (w, h) = (p.bbox[2] - p.bbox[0], p.bbox[3] - p.bbox[1]);
        Some(if p.rotate % 180 == 0 { (w, h) } else { (h, w) })
    }

    /// The items of page `i`, in points from its top left corner, the notes on it and what was
    /// left out.
    fn items(&self, i: usize, embed: &std::cell::RefCell<embed::Embed>) -> (Vec<Item>, Vec<annots::Note>, Vec<&'static str>, Letters) {
        let Some(p) = self.pages.get(i) else { return Default::default() };
        let [x0, y0, x1, y1] = p.bbox;
        let (w, h) = (x1 - x0, y1 - y0);
        // Default user space to the page, y down, after the rotation.
        let m: M = match p.rotate {
            90 => [0., 1., 1., 0., -y0, -x0],
            180 => [-1., 0., 0., 1., x1, -y0],
            270 => [0., -1., -1., 0., y1, x1],
            _ => [1., 0., 0., -1., -x0, y1],
        };
        let size = if p.rotate % 180 == 0 { (w, h) } else { (h, w) };
        let mut it = Interp::new(&self.file, embed, m, [0., 0., size.0, size.1]);
        let f = &self.file;
        let contents: Vec<Obj> = match p.contents.as_ref().map(|c| f.resolve(c)).as_deref() {
            Some(Obj::Array(a)) => a.to_vec(),
            // By reference, so that pages sharing it decode it once.
            Some(Obj::Stream(_)) => p.contents.iter().cloned().collect(),
            _ => vec![],
        };
        // One that is there and does not give anything.
        let unread = |c: &Obj| f.resolve(c).as_stream().is_some();
        // The streams of a page are one content: joined with a space between them.
        // A single stream is played as it is (and kept, when pages share it).
        let mut data = vec![];
        if let [c] = &contents[..] {
            if let Some(b) = f.decode_shared(c) {
                it.run(&b, p.resources.as_ref(), 0);
            } else if unread(c) {
                it.warnings.push(content::LOST);
            }
        } else {
            let mut seen = std::collections::HashSet::new();
            let mut again = 0;
            if contents.len() > MAX_CONTENTS {
                it.warnings.push("too much work");
            }
            for c in contents.iter().take(MAX_CONTENTS) {
                if let Some(b) = f.decode_shared(c) {
                    if matches!(c, Obj::Ref(n, _) if !seen.insert(*n)) {
                        again += b.len();
                    }
                    if data.len() + b.len() > filters::MAX_OUTPUT || again > MAX_AGAIN {
                        it.warnings.push("too much work");
                        break;
                    }
                    data.extend_from_slice(&b);
                    data.push(b'\n');
                } else if unread(c) {
                    it.warnings.push(content::LOST);
                }
            }
            it.run(&data, p.resources.as_ref(), 0);
        }
        let notes = p.annots.as_ref().map(|a| annots::draw(f, &mut it, a, &m, p.rotate)).unwrap_or_default();
        (std::mem::take(&mut it.items), notes, it.warnings, it.letters)
    }
}

/// How fonts are chosen.
#[derive(Default)]
pub struct Options<'a> {
    /// Whether a family is installed; without it, the names of the file (or their usual
    /// replacements) are used as they are.
    pub installed: Option<&'a dyn Fn(&str) -> bool>,
    /// Set to stop the conversion (the tab was closed): what is left is not read.
    pub cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Bytes of pictures a drawing may hold, in place of `odg::MAX_PICTURES` (0: that).
    #[cfg(test)]
    pub picture_budget: usize,
}

pub struct Converted {
    /// The drawing (empty if the conversion was cancelled).
    pub odg: Vec<u8>,
    pub warnings: Vec<String>,
    /// Something of the file is not in the drawing, whatever it is: pages, objects, annotations, or content that
    /// could not be read. Not what is only drawn in a simpler way, nor letters with another font.
    pub incomplete: bool,
}

/// Elements and attributes of the drawing after which no more pages are read (the writer also
/// leaves out a page that would not fit in what the ODG reader takes).
const MAX_NODES: usize = 3_000_000;
/// Most bytes of drawing XML of a whole document (the editor reads it all at once).
const MAX_XML: usize = 96 << 20;
/// What `convert` says when it could not read all of it.
const TOO_MUCH: &str = "el PDF es demasiado grande o complejo: se ha dejado fuera una parte";

/// Pages `pages` of the document as an ODG drawing.
pub fn convert(doc: &Document, pages: std::ops::Range<usize>, opts: &Options) -> Converted {
    *doc.file.cancel.borrow_mut() = opts.cancel.clone();
    let mut w = odg::Writer::new(opts);
    let embed = std::cell::RefCell::new(embed::Embed::default());
    let mut warnings: Vec<String> = vec![];
    let mut warn = |s: &str| {
        if !warnings.iter().any(|x| x == s) {
            warnings.push(s.to_string());
        }
    };
    if doc.file.rebuilt {
        warn("el PDF estaba dañado y se ha leído como se ha podido");
    }
    if doc.has_xfa() {
        warn(annots::XFA);
    }
    let end = pages.end.min(doc.page_count());
    let mut incomplete = pages.start > 0 || end < doc.page_count() || doc.pages_cut;
    if doc.pages_cut {
        warn(TOO_MUCH);
    }
    let mut letters = Letters::default();
    for i in pages.start..end {
        if doc.file.cancelled() {
            break;
        }
        w.pages_left = end - i;
        if w.full || w.nodes() >= MAX_NODES || w.xml_len() >= MAX_XML {
            warn(TOO_MUCH);
            incomplete = true;
            break;
        }
        let size = doc.page_size(i).unwrap_or((612., 792.));
        if size.0 > MAX_SIDE || size.1 > MAX_SIDE {
            warn("alguna página del PDF es más grande de lo que admite un dibujo y no cabe entera");
            incomplete = true;
        }
        let (items, notes, left_out, l) = doc.items(i, &embed);
        letters.all += l.all;
        letters.unknown += l.unknown;
        letters.lost += l.lost;
        letters.replaced += l.replaced;
        for n in left_out {
            incomplete |= content::loses(n);
            warn(match n {
                "gradients become plain colours" | content::CELLS => "algunos degradados y tramas del PDF se convierten en colores lisos",
                "clipping is not exact" => "algunos recortes del PDF son aproximados",
                "too many objects" => "una página del PDF tiene demasiados objetos: se han dejado algunos fuera",
                "too much work" => TOO_MUCH,
                n @ (annots::ATTACHED | annots::UNKNOWN | annots::VALUES | annots::MANY | annots::LINKS) => n,
                _ => "una parte del contenido del PDF no se ha podido leer",
            });
        }
        for n in w.page(&doc.file, &embed.borrow(), size, items, &notes) {
            warn(n);
            incomplete = true;
        }
    }
    // Told before anybody tries to correct them. A bullet here and there is not worth it.
    if letters.unknown > 20 || letters.unknown * 20 > letters.all {
        warn("algunas letras del PDF se ven, pero el archivo no dice cuáles son: no se pueden buscar ni corregir");
    }
    if letters.lost > 0 {
        warn("faltan letras del PDF: el archivo no trae su dibujo ni dice cuáles son");
        incomplete = true;
    }
    if embed.borrow().full || letters.replaced > 0 {
        warn("algunas letras del PDF se ven con una fuente instalada en lugar de la suya");
    }
    if doc.file.exhausted.get() {
        warn(TOO_MUCH);
        incomplete = true;
    }
    if doc.file.cut_picture.get() {
        warn("a una imagen del PDF le falta el final: se ve con menos detalle o con otros colores");
        incomplete = true;
    }
    if w.downscaled {
        warn("algunas imágenes del PDF se han guardado con menos resolución para que quepan");
    }
    if doc.file.cancelled() {
        // Nobody will read it.
        return Converted { odg: vec![], warnings, incomplete: true };
    }
    Converted { odg: w.finish(embed.into_inner().finish(&doc.file)), warnings, incomplete }
}

/// A whole PDF file as an ODG drawing.
pub fn to_odg(data: Vec<u8>, password: Option<&str>, opts: &Options) -> Result<Converted, Error> {
    let d = Document::open(data, password)?;
    Ok(convert(&d, 0..d.page_count(), opts))
}

#[doc(hidden)]
pub mod hostile;
#[cfg(test)]
mod look_tests;
#[cfg(test)]
mod tests;
