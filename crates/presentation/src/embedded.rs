//! Fonts the presentation carries: opened when a text first uses them, and only for it.
use super::Engine;
use ooxml::xml::Node;
use ooxml::{Package, Relationships};
use render::fonts::{Face, Fonts};
use std::sync::Arc;

/// More families than this are not looked at.
const MAX_FAMILIES: usize = 512;
/// Most bytes of fonts read from one presentation.
const MAX_BYTES: usize = 64 << 20;

struct Family {
    /// In lower case.
    name: String,
    generic: Option<&'static str>,
    /// Regular, bold, italic and both: the part, and the font once it is read.
    slots: [Slot; 4],
    /// Whether the installed font of that name is used instead, once known.
    installed: Option<bool>,
}
#[derive(Default)]
struct Slot {
    part: Option<String>,
    /// As asked for: a slot may be opened from the part of another, with false bold or italic.
    face: Option<Option<Arc<Face>>>,
}

#[derive(Default)]
pub(crate) struct Table {
    families: Vec<Family>,
    /// Some of them were taken from a PDF (`fonts::without_mark`).
    pub from_pdf: bool,
    read: usize,
    /// Left to spend on writing them again.
    work: usize,
}

impl Table {
    pub fn new(pres: &Node, rels: &Relationships) -> Table {
        let mut from_pdf = false;
        let read = |e: &Node| {
            let f = e.child("font")?;
            from_pdf |= f.attr("typeface").is_some_and(|n| render::fonts::without_mark(n) != n);
            let generic = match f.num::<u8>("pitchFamily").unwrap_or(0) {
                p if p & 0xF0 == 0x30 || p & 3 == 1 => Some("monospace"),
                p if p & 0xF0 == 0x10 => Some("serif"),
                _ => None,
            };
            let slots = ["regular", "bold", "italic", "boldItalic"].map(|k| {
                let r = e.child(k).and_then(|s| s.rel("id")).and_then(|i| rels.get(i)).filter(|r| !r.external);
                Slot { part: r.map(|r| r.target.clone()), face: None }
            });
            Some(Family { name: f.attr("typeface")?.to_lowercase(), generic, slots, installed: None })
        };
        let families = pres.child("embeddedFontLst").into_iter().flat_map(|l| l.all_items("embeddedFont")).take(MAX_FAMILIES).filter_map(read).collect();
        Table { families, from_pdf, read: 0, work: fontfile::MAX_WORK }
    }
}

impl Engine<'_> {
    /// The font for a text: the one the file carries, or an installed one.
    pub(crate) fn face(&mut self, name: &str, bold: bool, italic: bool) -> Arc<Face> {
        if self.own_fonts.families.is_empty() {
            return self.fonts.find(name, bold, italic);
        }
        self.own_face(name, bold, italic).unwrap_or_else(|| self.fonts.find(name, bold, italic))
    }

    fn own_face(&mut self, name: &str, bold: bool, italic: bool) -> Option<Arc<Face>> {
        self.own_fonts.face(self.fonts, self.q, name, bold, italic)
    }
}

impl Table {
    /// The kind of a family: `serif`, `monospace` or neither.
    pub fn kind(&self, name: &str) -> Option<&'static str> {
        let low = name.to_lowercase();
        self.families.iter().find(|f| f.name == low)?.generic
    }
    /// The font the file carries under that name, unless the installed one is used.
    pub fn face(&mut self, fonts: &mut Fonts, q: &mut Package, name: &str, bold: bool, italic: bool) -> Option<Arc<Face>> {
        let low = name.to_lowercase();
        let t = self;
        let f = t.families.iter_mut().find(|f| f.name == low)?;
        // An installed font is whole; that of the file may have only the letters it uses.
        // Those taken from a PDF have a name of their own and are never installed.
        let installed = *f.installed.get_or_insert_with(|| render::fonts::without_mark(name) == name && fonts.exact(name).is_some());
        if installed {
            return None;
        }
        let k = bold as usize + 2 * italic as usize;
        if let Some(r) = &f.slots[k].face {
            return r.clone();
        }
        // Itself, or a plainer one with the rest imitated.
        let from = [k, k & 1, k & 2, 0].into_iter().find(|k| f.slots[*k].part.is_some());
        let face = from.and_then(|from| {
            let data = fontfile::from_eot(&q.part(f.slots[from].part.as_deref()?).ok()?)?;
            t.read += data.len();
            if t.read > MAX_BYTES {
                return None;
            }
            // Written again: the font engine never opens the bytes of a file.
            let data = fontfile::rebuild(data, name, from & 1 != 0, from & 2 != 0, &mut t.work)?;
            Fonts::embedded(data, name, bold, italic, f.generic)
        });
        f.slots[k].face = Some(face.clone());
        face
    }
}
