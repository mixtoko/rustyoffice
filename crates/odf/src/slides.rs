//! ODP ↔ PPTX.
//!
//! Each format is read into a common model (`model`) and written from it. Images are not
//! decompressed: they are copied as they are from one ZIP to the other.
mod animations;
pub(crate) mod auto_color;
pub(crate) mod connectors;
mod comments;
mod charts;
pub(crate) mod dom;
pub mod extras;
pub mod svg_import;
pub(crate) mod write_odp;
pub(crate) mod write_pptx;
mod geometry;
pub(crate) mod fontwork;
pub(crate) mod embedded;
pub(crate) mod equations;
pub(crate) mod glue;
mod fields;
mod groups;
pub(crate) use groups::mirrored_turn;
mod guides;
mod hatch;
pub(crate) mod cell_fill;
mod native;
pub(crate) mod language;
pub(crate) mod links;
mod curved;
mod frame;
mod letters;
pub(crate) mod ppt_kept;
mod caption;
pub mod measured;
mod tips;
mod tabs;
pub(crate) mod look;
pub(crate) mod outlines;
pub(crate) mod page_sizes;
pub(crate) mod pictures;
mod table_style;
pub(crate) mod read_odp;
pub(crate) mod read_pptx;
pub(crate) mod model;
mod sections;
mod show;
pub mod to_sheet;
pub mod to_writer;
mod new_shapes;
mod object_styles;
pub(crate) use new_shapes::NewShapes;
mod notes_master;
mod media;
mod dates;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod objects_tests;
#[cfg(test)]
mod designs_tests;
#[cfg(test)]
mod fidelity_tests;
#[cfg(test)]
mod look_tests;
#[cfg(test)]
mod round_trip_tests;
#[cfg(test)]
mod turns_tests;
#[cfg(test)]
mod drawing_tests;
#[cfg(test)]
mod draw_tests;
#[cfg(test)]
mod unsaid_tests;
mod unsaid;
#[cfg(test)]
mod embedded_tests;
#[cfg(test)]
mod lo_connectors_tests;
#[cfg(test)]
mod lo_shapes_tests;
#[cfg(test)]
mod transitions_tests;

use crate::{Converted, ConvResult};
use model::Transition;
use std::collections::HashMap;
use std::io::{Cursor, Read};

/// Maximum read from one XML part (huge ODP files are almost always images).
const MAX_XML: u64 = 256 << 20;
/// Of one text: those after them are lost.
const MAX_PARAGRAPHS: usize = 200_000;

/// ODP (or its template) to PPTX, in memory.
pub fn to_pptx(odf: &[u8]) -> ConvResult {
    crate::allowance::whole_of(odf, || to_pptx_inside(odf))
}
fn to_pptx_inside(odf: &[u8]) -> ConvResult {
    if is_flat(odf) {
        return flat_to_pptx(odf);
    }
    let mut z = Zip::from_bytes(odf)?;
    let mut p = read_odp::read(&mut z)?;
    equations::draw(&mut p, &mut z);
    let bytes = write_pptx::write(&p, &mut z)?;
    Ok(Converted { bytes, warnings: told(p) })
}

/// Said of pictures cut with a shape that go in a frame: kept, but only seen by RustyOffice.
const SHAPED_PICTURE: &str = "las imágenes con esquinas redondeadas u otra forma se ven rectangulares en otros programas";
/// Whether a warning is that one, as it comes out of here.
pub fn is_shaped_picture(w: &str) -> bool {
    w.trim_end_matches('.').eq_ignore_ascii_case(SHAPED_PICTURE)
}

/// Said of a slide with more shapes than are read.
const TOO_MANY: &str = "hay demasiadas formas en una diapositiva";
/// Whether a warning, as it comes out of here, says that something was left out for being too much.
pub fn is_left_out(w: &str) -> bool {
    [TOO_MANY, crate::CUT].iter().any(|x| w.trim_end_matches('.').to_lowercase() == x.trim_end_matches('.').to_lowercase())
}

/// Said of a picture cut with a path of its own.
const FREE_PICTURE: &str = "las imágenes recortadas con una forma libre quedan rectangulares";
/// The same of a slide, that goes with them for this program.
pub(crate) const KEPT_EFFECTS: &str = "algunos efectos se guardan, pero otros programas no los enseñan (reflejos, relieves, sombras interiores o imágenes en dos tonos)";
const EFFECTS: &str = "algunos efectos se pierden (reflejos, relieves, sombras interiores o imágenes en dos tonos)";
pub(crate) fn effects_lost() -> String {
    capitalize(EFFECTS.into())
}
/// What is only so in a presentation: in a text such a picture is a shape, that is seen everywhere, and
/// one in two tones has them in its pixels. `loses` tells whether it has other effects.
pub fn only_in_slides(w: &str, loses: bool) -> bool {
    w == SHAPED_PICTURE || w == FREE_PICTURE || w == EFFECTS && !loses
}
/// In ODF the letters of a fontwork are painted with the fill of its shape.
const ONE_PAINT: &str = "los rótulos de Fontwork se quedan con un solo color y sin el fondo ni el borde de su recuadro";

/// LibreOffice turns their lines and not their text: they are written as upright ones that say their turn.
const UPRIGHT: &str = "otros programas verán derechas las tablas giradas";
/// How much a table is turned, in degrees clockwise.
const TURN: &str = "ro:turn";

/// PPTX to ODP, in memory.
pub fn from_pptx(ooxml: &[u8]) -> ConvResult {
    crate::allowance::whole(|| from_pptx_inside(ooxml))
}
fn from_pptx_inside(ooxml: &[u8]) -> ConvResult {
    let work = crate::objects::Work::begin();
    let mut z = Zip::from_bytes(ooxml)?;
    let mut p = read_pptx::read(&mut z)?;
    fields::name_by_title(&mut p);
    equations::to_objects(&mut p);
    if pictures::some_rectangle(&p) {
        p.warnings.insert(SHAPED_PICTURE.into());
    }
    let bytes = write_odp::write(&p, &mut z, false)?;
    Ok(Converted { bytes, warnings: work.with_lost(told(p)) })
}

/// PPTX to ODG (OpenDocument Drawing), in memory: the slides become drawing pages.
pub fn from_pptx_drawing(ooxml: &[u8]) -> ConvResult {
    crate::allowance::whole(|| from_pptx_drawing_inside(ooxml))
}
fn from_pptx_drawing_inside(ooxml: &[u8]) -> ConvResult {
    let work = crate::objects::Work::begin();
    let mut z = Zip::from_bytes(ooxml)?;
    let mut p = read_pptx::read(&mut z)?;
    drawing_warnings(&mut p);
    fields::name_by_title(&mut p);
    equations::to_objects(&mut p);
    if pictures::some_rectangle(&p) {
        p.warnings.insert(SHAPED_PICTURE.into());
    }
    let bytes = write_odp::write(&p, &mut z, true)?;
    Ok(Converted { bytes, warnings: work.with_lost(told(p)) })
}

/// What a drawing lacks and is lost when going from slides to pages.
fn drawing_warnings(p: &mut model::Pres) {
    let mut warns = |s: &str| {
        p.warnings.insert(s.into());
    };
    let (mut hidden_items, mut trans, mut notes) = (false, false, false);
    for l in &p.slides {
        hidden_items |= l.hidden;
        trans |= l.transition.is_some();
        notes |= l.notes.iter().any(|n| !n.runs.is_empty());
    }
    if hidden_items {
        warns("un dibujo no tiene páginas ocultas: se ven todas");
    }
    if trans {
        warns("las transiciones no se guardan en un dibujo");
    }
    if notes {
        warns("las notas del orador no se guardan en un dibujo");
    }
}

/// Maximum accepted for a flat ODF (`.fodg`, `.fodp`), with its images in base64.
const MAX_FLAT: usize = 512 << 20;
/// Maximum decoded from the images of a flat ODF.
const MAX_BINARIES: usize = 256 << 20;

/// Is it XML and not a ZIP? A flat ODF starts with `<` (or the byte order mark and `<`).
pub(crate) fn is_flat(b: &[u8]) -> bool {
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b);
    b.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'<')
}

/// FODG or FODP: the same models are read, with the images extracted into an in-memory ZIP.
fn flat_to_pptx(odf: &[u8]) -> ConvResult {
    if odf.len() > MAX_FLAT {
        return Err("El archivo es demasiado grande.".into());
    }
    let (mut root, cut) = dom::read_whole(odf)?;
    if !root.is("office:document") {
        return Err("No es un dibujo ni una presentación de ODF.".into());
    }
    let mut images = vec![];
    let mut total = 0;
    extract_binaries(&mut root, &mut images, &mut total)?;
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let op = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (n, b) in &images {
        std::io::Write::write_all({ w.start_file(n.as_str(), op).map_err(|e| e.to_string())?; &mut w }, b).map_err(|e| e.to_string())?;
    }
    let package = w.finish().map_err(|e| e.to_string())?.into_inner();
    let mut z = Zip::from_bytes(&package)?;
    let themes = read_odp::themes(&root);
    read_odp::settle_theme(&mut root, &themes);
    let mut p = read_odp::read_trees(&root, &root, Some(&root), &mut z)?;
    p.about = crate::text::properties::Data::of_flat(odf);
    if cut {
        p.warnings.insert(crate::CUT.trim_end_matches('.').into());
    }
    equations::draw(&mut p, &mut z);
    let bytes = write_pptx::write(&p, &mut z)?;
    Ok(Converted { bytes, warnings: told(p) })
}

/// Replaces each `office:binary-data` with a separate image (`Pictures/planoN.ext`) pointed to by
/// the `xlink:href` of its element, as in a packaged ODF.
pub(crate) fn extract_binaries(e: &mut dom::El, outside: &mut Vec<(String, Vec<u8>)>, total: &mut usize) -> Result<(), String> {
    if let Some(i) = e.h.iter().position(|h| matches!(h, dom::Node::E(x) if x.is("office:binary-data"))) {
        if let dom::Node::E(b) = e.h.remove(i) {
            if let Some(data) = crate::text::base64(&b.text()).filter(|d| !d.is_empty()) {
                *total += data.len();
                if *total > MAX_BINARIES || outside.len() >= 20_000 {
                    return Err("El archivo tiene demasiadas imágenes incrustadas.".into());
                }
                let n = format!("Pictures/plano{}.{}", outside.len() + 1, crate::text::extension(&data).unwrap_or("png"));
                e.a.retain(|(k, _)| &**k != "xlink:href");
                e.a.push(("xlink:href".into(), n.clone()));
                outside.push((n, data));
            }
        }
    }
    for h in &mut e.h {
        if let dom::Node::E(x) = h {
            extract_binaries(x, outside, total)?;
        }
    }
    Ok(())
}

/// All that is said of a conversion.
fn told(p: model::Pres) -> Vec<String> {
    p.warnings.into_iter().map(capitalize).chain(p.fonts_told.into_iter().map(String::from)).collect()
}

fn capitalize(s: String) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().chain(c).collect::<String>() + ".",
        None => s,
    }
}

/// Source ZIP: reads parts with limits and copies entries without decompressing them.
pub(crate) struct Zip<'b> {
    z: ooxml::Archive<'b>,
    pub names: Vec<String>,
    remaining: u64,
    /// Pictures that were not in it, by a name that no entry of a file can have.
    made: HashMap<String, Made>,
    patterns: usize,
    clearing: render::look::Clearing,
    /// Of those that stand for an object, what they are: whether they say nothing here, their size
    /// and their extension. And what may still be taken by the same one for several objects.
    stands: HashMap<String, Stand>,
    copies: usize,
    /// The names in small letters, once one has been looked for so.
    lower: Option<HashMap<String, usize>>,
}
enum Made {
    Whole(Vec<u8>),
    /// A part with something behind.
    Marked(String, Vec<u8>),
}
#[derive(Clone, Copy)]
pub(crate) struct Stand {
    pub nothing: bool,
    pub ext: Option<&'static str>,
    len: usize,
    /// Whether it already is of an object.
    used: bool,
}

/// Most patterns drawn as pictures.
const MAX_MADE: usize = 200;

/// How the picture of a pattern is called (`Medium::pattern` reads it): no entry of a file can be called so.
pub fn pattern_name(prst: &str, front: render::Color, behind: Option<render::Color>) -> String {
    format!("\0{prst} {front:06x} {behind:06x?}.png")
}
impl<'b> Zip<'b> {
    pub(crate) fn from_bytes(b: &'b [u8]) -> Result<Zip<'b>, String> {
        let z = ooxml::archive(b).map_err(|_| "El archivo está dañado o no es una presentación.".to_string())?;
        let mut names = vec![];
        for i in 0..z.len().min(100_000) {
            if let Some(Ok(n)) = z.name_for_index(i) {
                names.push(n.to_string());
            }
        }
        Ok(Zip { z, names, remaining: 2 << 30, made: HashMap::new(), patterns: 0, clearing: Default::default(), stands: HashMap::new(), copies: crate::objects::MAX_COPIES, lower: None })
    }
    /// The pattern as a picture to repeat, and the name it goes by from here on.
    pub fn pattern(&mut self, prst: &str, front: render::Color, behind: Option<render::Color>) -> Option<String> {
        let name = pattern_name(prst, front, behind);
        if !self.made.contains_key(&name) {
            let b = render::pattern::picture(prst, front, behind).filter(|_| self.patterns < MAX_MADE)?;
            self.patterns += 1;
            self.made.insert(name.clone(), Made::Whole(b.to_vec()));
        }
        Some(name)
    }
    /// The name of the pattern that a picture of the file is, made here or by another program.
    pub fn as_pattern(&mut self, part: &str, own: Option<(i64, i64)>) -> Option<String> {
        let side = (render::pattern::SIDE * 2. * 12_700.) as i64;
        own.filter(|o| (o.0 - side).abs() < 12_700 && (o.1 - side).abs() < 12_700)?;
        let (prst, front, behind) = render::pattern::of_picture(&self.read(part)?)?;
        self.pattern(prst, front, behind)
    }
    /// A picture without its transparent colour, and the name it goes by from here on.
    pub fn cleared(&mut self, part: &str, colour: [u8; 3]) -> Option<String> {
        let name = format!("\0clear {colour:02x?} {part}.png");
        if !self.made.contains_key(&name) {
            let b = self.read(part)?;
            self.made.insert(name.clone(), Made::Whole(self.clearing.of(&b, colour)?));
        }
        Some(name)
    }
    /// The part that is seen of a picture that fills a shape: ODF does not know how to crop those.
    pub fn cut(&mut self, part: &str, clip: [f32; 4]) -> Option<String> {
        let name = format!("\0cut {clip:?} {part}.png");
        if !self.made.contains_key(&name) {
            let b = self.read(part)?;
            self.made.insert(name.clone(), Made::Whole(self.clearing.seen(&b, clip, Default::default())?));
        }
        Some(name)
    }
    /// A picture made here, and the name it goes by.
    pub fn drawn(&mut self, what: &str, png: Vec<u8>) -> String {
        let name = format!("\0{what}.png");
        self.made.insert(name.clone(), Made::Whole(png));
        name
    }
    /// The same of one that many may share: it is made only the first time.
    pub fn drawn_once(&mut self, what: &str, png: impl FnOnce() -> Option<Vec<u8>>) -> Option<String> {
        let name = format!("\0{what}.png");
        if !self.made.contains_key(&name) {
            self.made.insert(name.clone(), Made::Whole(png()?));
        }
        Some(name)
    }
    /// The name of what stands here for something outside of the file, which ends as said.
    pub fn outside(&mut self, stand: Option<crate::outside::Stand>, ext: &str) -> Option<String> {
        let (i, b) = stand?;
        let name = format!("\0outside {i}.{ext}");
        self.made.entry(name.clone()).or_insert(Made::Whole(b));
        Some(name)
    }
    /// What the picture of an object is.
    pub fn stand(&mut self, part: &str) -> Stand {
        if let Some(s) = self.stands.get(part) {
            return *s;
        }
        let b = self.read(part).unwrap_or_default();
        let ext = crate::objects::is_metafile(&b).then_some(crate::objects::METAFILE_EXT).or(crate::text::extension(&b));
        let s = Stand { nothing: ooxml::stand_in::is(&b), ext, len: b.len(), used: false };
        self.stands.insert(part.into(), s);
        s
    }
    /// The picture of an object in a frame, when it has none or it says nothing here, to paint it
    /// from what it is of. One that comes stretches to the size of each frame: it is there once.
    pub fn of_object(&mut self, k: &ooxml::stand_in::Key, part: Option<&str>) -> String {
        let of_part = part.map(|p| (p, self.stand(p)));
        if let Some((p, s)) = of_part {
            let name = format!("\0object {:032x} {p}.{}", k.content, s.ext.unwrap_or("png"));
            if self.made.contains_key(&name) {
                return name;
            }
            if !s.used || s.len <= self.copies {
                if s.used {
                    self.copies -= s.len;
                }
                self.stands.insert(p.into(), Stand { used: true, ..s });
                self.made.insert(name.clone(), Made::Marked(p.into(), ooxml::stand_in::mark(k)));
                return name;
            }
        }
        let name = format!("\0object {:032x} {:?}.png", k.content, k.size());
        self.made.entry(name.clone()).or_insert_with(|| Made::Whole(ooxml::stand_in::marked(ooxml::stand_in::NO_PICTURE, k)));
        name
    }
    fn made(&mut self, n: &str) -> Option<Vec<u8>> {
        match self.made.get(n)? {
            Made::Whole(b) => Some(b.clone()),
            Made::Marked(p, behind) => {
                let (p, behind) = (p.clone(), behind.clone());
                let mut b = self.read(&p)?;
                b.extend(behind);
                Some(b)
            }
        }
    }
    /// Contents of a part (without the leading slash), or nothing if it is missing, encrypted or huge.
    pub fn read(&mut self, n: &str) -> Option<Vec<u8>> {
        if self.made.contains_key(n) {
            return self.made(n);
        }
        let n = n.trim_start_matches('/');
        let i = match self.z.index_for_name(n) {
            Some(i) => i,
            None => {
                let all = self.lower.get_or_insert_with(|| {
                    let mut o = HashMap::new();
                    for (i, n) in self.names.iter().enumerate() {
                        o.entry(n.to_ascii_lowercase()).or_insert(i);
                    }
                    o
                });
                self.z.index_for_name(&self.names[*all.get(&n.to_ascii_lowercase())?])?
            }
        };
        let e = self.z.by_index(i).ok()?;
        if e.encrypted() || e.size() > MAX_XML.max(self.remaining.min(1 << 30)) {
            return None;
        }
        // The declared size is the file's word: beyond a little, room is made as bytes come.
        let mut v = Vec::with_capacity(e.size().min(1 << 20) as usize);
        let lim = MAX_XML.min(self.remaining);
        e.take(lim + 1).read_to_end(&mut v).ok()?;
        if v.len() as u64 > lim {
            return None;
        }
        self.remaining = self.remaining.saturating_sub(v.len() as u64);
        Some(v)
    }
    /// The first `most` bytes of a part, which may have more: none if it is not there.
    pub fn start(&mut self, n: &str, most: usize) -> Option<Vec<u8>> {
        let mut v = vec![];
        let Some(i) = self.z.index_for_name(n.trim_start_matches('/')) else { return Some(v) };
        self.z.by_index(i).ok()?.take((most as u64).min(self.remaining)).read_to_end(&mut v).ok()?;
        self.remaining -= v.len() as u64;
        Some(v)
    }
    pub fn exists(&self, n: &str) -> bool {
        self.made.contains_key(n) || self.z.index_for_name(n.trim_start_matches('/')).is_some()
    }
    /// Copies an entry to the output ZIP under another name, without decompressing it.
    pub fn copy(&mut self, n: &str, a: &str, w: &mut zip::ZipWriter<Cursor<Vec<u8>>>) -> bool {
        if let Some(m) = self.made.get(n) {
            // In a PNG there is nothing left to compress.
            let method = if matches!(m, Made::Whole(_)) { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
            let o = zip::write::SimpleFileOptions::default().compression_method(method).compression_level(matches!(m, Made::Marked(..)).then_some(1));
            return self.made(n).is_some_and(|b| w.start_file(a, o).is_ok() && std::io::Write::write_all(w, &b).is_ok());
        }
        let Some(i) = self.z.index_for_name(n.trim_start_matches('/')) else { return false };
        match self.z.by_index_raw(i) {
            Ok(e) if !e.encrypted() => w.raw_copy_file_rename(e, a).is_ok(),
            _ => false,
        }
    }
    /// Natural size of an image in EMU, from its header and its resolution (96 dpi if it does not say).
    pub fn natural_size(&mut self, n: &str) -> Option<(i64, i64)> {
        let mut b = self.made(n).unwrap_or_default();
        if b.is_empty() {
            let i = self.z.index_for_name(n)?;
            self.z.by_index(i).ok()?.take(4 << 20).read_to_end(&mut b).ok()?;
        }
        if ooxml::parts::is_svg(&b) {
            let (w, h) = render::metafile::size(&b)?;
            return Some(((w * 9_525.) as i64, (h * 9_525.) as i64));
        }
        let (w, h, dx, dy) = dimensions(&b)?;
        let emu = |px: u32, dpi: f64| (px as f64 / dpi * 914_400.) as i64;
        Some((emu(w, dx), emu(h, dy)))
    }
}

pub(crate) use ooxml::picture::dimensions;

/// Common transitions: OOXML element with its attribute, SMIL type and subtype, and whether it is reversed.
const TRANSITIONS: &[(&str, &str, &str, &str, &str, bool)] = &[
    ("fade", "", "", "fade", "crossfade", false),
    ("fade", "thruBlk", "1", "fade", "fadeOverColor", false),
    ("push", "dir", "l", "pushWipe", "fromRight", false),
    ("push", "dir", "u", "pushWipe", "fromBottom", false),
    ("push", "dir", "d", "pushWipe", "fromTop", false),
    ("push", "dir", "r", "pushWipe", "fromLeft", false),
    ("wipe", "dir", "l", "barWipe", "leftToRight", true),
    ("wipe", "dir", "r", "barWipe", "leftToRight", false),
    ("wipe", "dir", "d", "barWipe", "topToBottom", false),
    ("wipe", "dir", "u", "barWipe", "topToBottom", true),
    ("cover", "dir", "l", "slideWipe", "fromRight", false),
    ("cover", "dir", "r", "slideWipe", "fromLeft", false),
    ("cover", "dir", "u", "slideWipe", "fromBottom", false),
    ("cover", "dir", "d", "slideWipe", "fromTop", false),
    ("cover", "dir", "lu", "slideWipe", "fromBottomRight", false),
    ("cover", "dir", "ru", "slideWipe", "fromBottomLeft", false),
    ("cover", "dir", "ld", "slideWipe", "fromTopRight", false),
    ("cover", "dir", "rd", "slideWipe", "fromTopLeft", false),
    // Uncover: the old slide leaves towards that side, which is where a new one from the opposite would go.
    ("pull", "dir", "l", "slideWipe", "fromRight", true),
    ("pull", "dir", "r", "slideWipe", "fromLeft", true),
    ("pull", "dir", "u", "slideWipe", "fromBottom", true),
    ("pull", "dir", "d", "slideWipe", "fromTop", true),
    ("pull", "dir", "lu", "slideWipe", "fromBottomRight", true),
    ("pull", "dir", "ru", "slideWipe", "fromBottomLeft", true),
    ("pull", "dir", "ld", "slideWipe", "fromTopRight", true),
    ("pull", "dir", "rd", "slideWipe", "fromTopLeft", true),
    ("split", "orient", "horz", "barnDoorWipe", "horizontal", false),
    ("split", "orient", "vert", "barnDoorWipe", "vertical", false),
    ("dissolve", "", "", "dissolve", "default", false),
    ("blinds", "dir", "horz", "blindsWipe", "horizontal", false),
    ("blinds", "dir", "vert", "blindsWipe", "vertical", false),
    ("checker", "dir", "horz", "checkerBoardWipe", "across", false),
    ("checker", "dir", "vert", "checkerBoardWipe", "down", false),
    ("circle", "", "", "ellipseWipe", "circle", false),
    ("diamond", "", "", "irisWipe", "diamond", false),
    ("plus", "", "", "fourBoxWipe", "cornersOut", false),
    ("wedge", "", "", "fanWipe", "centerTop", false),
    ("wheel", "spokes", "4", "pinWheelWipe", "fourBlade", false),
    ("wheel", "spokes", "1", "pinWheelWipe", "oneBlade", false),
    ("wheel", "spokes", "2", "pinWheelWipe", "twoBladeVertical", false),
    ("randomBar", "dir", "horz", "randomBarWipe", "horizontal", false),
    ("randomBar", "dir", "vert", "randomBarWipe", "vertical", false),
    ("random", "", "", "random", "", false),
    ("zoom", "", "", "irisWipe", "rectangle", false),
    ("zoom", "dir", "in", "irisWipe", "rectangle", true),
    // As it was written once.
    ("zoom", "", "", "zoom", "", false),
    ("zoom", "dir", "in", "zoom", "", true),
    ("strips", "dir", "lu", "waterfallWipe", "horizontalLeft", true),
    ("strips", "dir", "rd", "waterfallWipe", "horizontalLeft", false),
    ("strips", "dir", "ld", "waterfallWipe", "horizontalRight", false),
    ("strips", "dir", "ru", "waterfallWipe", "horizontalRight", true),
    ("comb", "dir", "horz", "pushWipe", "combHorizontal", false),
    ("comb", "dir", "vert", "pushWipe", "combVertical", false),
    ("newsflash", "", "", "zoom", "rotateIn", false),
    ("wheel", "spokes", "3", "pinWheelWipe", "threeBlade", false),
    ("wheel", "spokes", "8", "pinWheelWipe", "eightBlade", false),
    ("cut", "thruBlk", "1", "barWipe", "fadeOverColor", false),
];

/// Those of ODF that only PowerPoint 2010 and later have: element, its attributes, type, subtype and colour.
pub(crate) const LATER: &[(&str, &str, &str, &str, &str)] = &[
    ("p14:vortex", "", "miscShapeWipe", "vertical", ""),
    ("p14:ripple", "", "miscShapeWipe", "horizontal", ""),
    ("p14:glitter", " pattern=\"hexagon\"", "miscShapeWipe", "diamond", ""),
    ("p14:honeycomb", "", "miscShapeWipe", "heart", ""),
    ("p14:prism", " isInverted=\"1\"", "miscShapeWipe", "cornersIn", ""),
    ("p14:prism", "", "miscShapeWipe", "cornersOut", ""),
    ("p14:flip", " dir=\"l\"", "miscShapeWipe", "topToBottom", ""),
    ("p14:switch", " dir=\"r\"", "miscShapeWipe", "bottomRight", ""),
    ("p14:flash", "", "fade", "fadeOverColor", "#ffffff"),
    ("p15:prstTrans", " prst=\"fallOver\"", "miscShapeWipe", "leftToRight", ""),
];

/// ODF transition (`smil:type`, `smil:subtype`, `smil:direction`, `smil:fadeColor`) to the model.
pub(crate) fn transition_from_smil(kind: Option<&str>, sub: Option<&str>, dir: Option<&str>, color: Option<&str>) -> Option<Transition> {
    let kind = kind?;
    let reverse = dir == Some("reverse");
    let color = color.filter(|c| sub == Some("fadeOverColor") && *c != "#000000").unwrap_or_default().to_lowercase();
    let exact = TRANSITIONS.iter().find(|t| color.is_empty() && t.3 == kind && sub.unwrap_or_default() == t.4 && (t.5 == reverse || t.0 == "split"));
    let row = exact
        .or_else(|| TRANSITIONS.iter().find(|t| color.is_empty() && t.3 == kind && sub.is_none_or(|s| s == t.4)))
        .or_else(|| TRANSITIONS.iter().find(|t| t.3 == kind))
        .or_else(|| TRANSITIONS.iter().find(|t| kind == "clockWipe" && t.4 == "oneBlade"))
        .unwrap_or(&TRANSITIONS[0]);
    let mut attrs = if row.1.is_empty() { vec![] } else { vec![(row.1.to_string(), row.2.to_string())] };
    // Split closes in when reversed.
    if row.0 == "split" {
        attrs.push(("dir".into(), if reverse { "in" } else { "out" }.into()));
    }
    let smil = exact.is_none().then(|| [kind.to_string(), sub.unwrap_or_default().to_string(), if reverse { "reverse" } else { "" }.to_string(), color]);
    Some(Transition { name: row.0.into(), attrs, smil, ..Default::default() })
}

/// Model transition to SMIL: type, subtype and whether it is reversed.
pub(crate) fn smil_from_transition(t: &Transition) -> (&'static str, &'static str, bool) {
    let attr = |k: &str| t.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str());
    if t.name == "morph" {
        return ("fade", "crossfade", false);
    }
    let f = TRANSITIONS
        .iter()
        .find(|f| f.0 == t.name && !f.1.is_empty() && (attr(f.1) == Some(f.2) || f.2 == "1" && attr(f.1) == Some("true")))
        .or_else(|| TRANSITIONS.iter().find(|f| f.0 == t.name && f.1.is_empty()))
        .or_else(|| TRANSITIONS.iter().find(|f| f.0 == t.name && (f.1.is_empty() || attr(f.1).is_none())))
        .or_else(|| TRANSITIONS.iter().find(|f| f.0 == t.name))
        .unwrap_or(&TRANSITIONS[0]);
    if t.name == "split" {
        return (f.3, f.4, attr("dir") == Some("in"));
    }
    (f.3, f.4, f.5)
}
