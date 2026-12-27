//! What the objects of a text carry, for the formats that have no place for the objects: the text
//! of boxes and shapes, and the pictures, that a web page can take inside.
use crate::art::Fill;
use crate::{Block, Drawing, Object};
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;

/// Boxes inside of one another that are followed.
pub(crate) const MAX_DEPTH: usize = 12;
/// Largest picture written inside a page, and all of them together, in bytes: they take a third
/// more there, and a page of more than `plain::MAX` is not read.
const MAX_PICTURE: usize = 10 << 20;
const MAX_ALL: usize = 32 << 20;

pub(crate) enum Piece<'a> {
    Picture(Picture<'a>),
    Text(&'a [Block]),
    /// Text that has no paragraphs of its own: letters drawn as a shape, the title of a chart.
    Words(String),
}
pub(crate) struct Picture<'a> {
    data: &'a Arc<Vec<u8>>,
    /// Points it takes if it is seen whole.
    size: (f32, f32),
}
/// The pieces of an object, in order.
#[derive(Default)]
pub(crate) struct Carried<'a> {
    pub pieces: Vec<Piece<'a>>,
    /// There is something drawn besides them.
    pub drawn: bool,
    /// Some picture is seen cut, turned or with other colours.
    pub touched: bool,
}
pub(crate) fn of(o: &Object) -> Carried<'_> {
    let mut c = Carried::default();
    c.add(&o.drawing, (o.width, o.height), 0);
    c
}
impl<'a> Carried<'a> {
    fn add(&mut self, d: &'a Drawing, size: (f32, f32), depth: usize) {
        if depth > MAX_DEPTH {
            self.drawn = true;
            return;
        }
        match d {
            Drawing::Hidden => {}
            Drawing::Image { data, clip, look } => {
                self.touched |= *clip != [0.; 4] || !look.is_plain();
                // What is hidden on each side is seen again.
                let whole = |v: f32, a: f32, b: f32| if a + b < 0.99 { v / (1. - a - b) } else { v };
                self.pieces.push(Piece::Picture(Picture { data, size: (whole(size.0, clip[0], clip[2]), whole(size.1, clip[1], clip[3])) }));
            }
            Drawing::Placed(d, ..) | Drawing::Washout(d) => {
                self.touched = true;
                self.add(d, size, depth + 1);
            }
            Drawing::Turned(d, _) | Drawing::Grows(d) => self.add(d, size, depth + 1),
            Drawing::Rect { blocks, .. } => {
                self.drawn = true;
                if blocks.iter().any(has_content) {
                    self.pieces.push(Piece::Text(blocks));
                }
            }
            Drawing::Group(v) => v.iter().for_each(|(b, d)| self.add(d, (b[2], b[3]), depth + 1)),
            Drawing::Figure { inside, .. } => {
                self.drawn = true;
                if let Some(d) = inside {
                    self.add(d, size, depth + 1);
                }
            }
            Drawing::Art(a) => {
                if let Some(p @ Drawing::Image { .. }) = a.inside.as_deref() {
                    self.touched = true;
                    self.add(p, size, depth + 1);
                    return;
                }
                self.drawn = true;
                if let Some(Fill::Picture(data, _)) = &a.fill {
                    self.touched = true;
                    self.pieces.push(Piece::Picture(Picture { data, size }));
                }
                match &a.warp {
                    Some(w) => self.words(w.lines.iter().map(|l| l.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n")),
                    None => {
                        if let Some(d) = &a.inside {
                            self.add(d, size, depth + 1);
                        }
                    }
                }
            }
            Drawing::Chart(c) => {
                self.drawn = true;
                self.words(c.title.clone().unwrap_or_default());
            }
            Drawing::Label(l) => {
                self.drawn = true;
                if !l.watermark {
                    self.words(l.text.clone());
                }
            }
            Drawing::Line { .. } | Drawing::Stub(_) => self.drawn = true,
        }
    }
    fn words(&mut self, s: String) {
        if !s.trim().is_empty() {
            self.pieces.push(Piece::Words(s));
        }
    }
}
/// Whether there is something to say of it.
pub(crate) fn has_content(b: &Block) -> bool {
    match b {
        Block::Paragraph(p) => !p.chunks.is_empty(),
        Block::Table(_) => true,
    }
}

/// The room left in a page for pictures.
pub(crate) struct Room {
    left: usize,
    /// The pictures the page already had, and how many times: they go back whatever they take.
    known: HashMap<(usize, u64), usize>,
    hasher: RandomState,
}
impl Default for Room {
    fn default() -> Room {
        Room { left: MAX_ALL, known: HashMap::new(), hasher: RandomState::new() }
    }
}
impl Room {
    /// That of a page that is written again: what is new cannot make it larger than what is read.
    pub fn of_page(page: &str) -> Room {
        let mut r = Room::default();
        r.left = r.left.min(crate::plain::MAX.saturating_sub(page.len()) / 4 * 3);
        for s in page.split("data:image/").skip(1) {
            if let Some(b) = data(s) {
                *r.known.entry((b.len(), r.hasher.hash_one(&b))).or_default() += 1;
            }
        }
        r
    }
    /// The tag of a picture with it inside, if browsers show it and it fits.
    pub fn tag(&mut self, p: &Picture, alt: &str) -> Option<String> {
        let painted = ooxml::stand_in::of(p.data).and_then(|_| ooxml::stand_in::now(p.data));
        let data = painted.as_ref().unwrap_or(p.data);
        let kind = kind(data)?;
        let known = if self.known.is_empty() { None } else { self.known.get_mut(&(data.len(), self.hasher.hash_one(data.as_slice()))) };
        match known.filter(|n| **n > 0) {
            Some(n) => *n -= 1,
            None if data.len() > MAX_PICTURE.min(self.left) => return None,
            None => self.left -= data.len(),
        }
        let px = |v: f32| (v / 0.75).round().clamp(1., 20_000.);
        Some(format!("<img src=\"data:image/{kind};base64,{}\" alt=\"{}\" width=\"{}\" height=\"{}\">", ooxml::key::base64(data), crate::export::escape(alt).replace('\n', " "), px(p.size.0), px(p.size.1)))
    }
}
/// The tag of a picture with the areas it has, if it is all there is of the object.
pub(crate) fn mapped(mut tag: String, o: &Object, c: &Carried, n: &mut usize) -> String {
    let Some(m) = o.map.as_ref().filter(|_| c.pieces.len() == 1) else { return tag };
    *n += 1;
    let name = format!("map{n}");
    tag.truncate(tag.len() - 1);
    tag + &format!(" usemap=\"#{name}\">{}", m.html(&name, o.width / 0.75, o.height / 0.75))
}
/// The content of a picture inside a page, given what goes after `data:image/`.
pub(crate) fn data(s: &str) -> Option<Vec<u8>> {
    let s = s.split(['"', '\'', ' ', '>']).next()?;
    ooxml::key::from_base64(s.split_once(";base64,")?.1)
}
/// What browsers show, by its first bytes.
pub(crate) fn kind(b: &[u8]) -> Option<&'static str> {
    if ooxml::stand_in::is(b) {
        return None;
    }
    Some(match b {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpeg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'B', b'M', ..] => "bmp",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => return None,
    })
}
/// A description where there is no picture.
pub(crate) fn described(alt: &str) -> String {
    let alt = alt.split_whitespace().collect::<Vec<_>>().join(" ");
    if alt.is_empty() { alt } else { format!("[{alt}]") }
}

/// What the document has and the file will not.
#[derive(Default)]
pub(crate) struct Lost {
    pub images: bool,
    /// Pictures cut, turned or with other colours, that are written as they are.
    pub touched: bool,
    pub shapes: bool,
    pub equations: bool,
    pub format: bool,
    /// Of what a page does not say: see `unsaid`.
    pub looks: bool,
    pub layout: bool,
    pub notes: bool,
    pub merged: bool,
    pub lists: bool,
}
impl Lost {
    pub fn warnings(&self, only_text: bool, hidden: bool) -> Vec<String> {
        [
            (self.images, "hay imágenes que no se guardan: queda su descripción"),
            (self.touched, "las imágenes recortadas, giradas o retocadas se guardan enteras y como eran"),
            (self.shapes, "las formas, los cuadros y los gráficos no se dibujan: solo queda su texto"),
            (self.equations, "las ecuaciones quedan escritas como texto"),
            (self.format, if only_text { "un archivo de texto solo guarda el texto, sin formato ni tablas" } else { "los colores y otros formatos del texto no se guardan" }),
            (self.looks, "algunos formatos de los párrafos, las tablas y las letras no se guardan: sangrías, espacios, bordes, medidas o efectos"),
            (self.layout, "los encabezados, los pies y los saltos de página no se guardan"),
            (self.notes, "las notas quedan como texto al final y los comentarios no se guardan"),
            (self.merged, "las celdas combinadas y las tablas dentro de otras quedan separadas"),
            (hidden, "lo que hay en las secciones ocultas no se guarda"),
            (self.lists, "la numeración de las listas pasa a ser de números"),
        ]
        .into_iter()
        .filter(|x| x.0)
        .map(|x| x.1.to_string())
        .collect()
    }
}
