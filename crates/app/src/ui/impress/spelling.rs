//! Spelling on the slides: the words of each page as the Writer checker sees them, and the
//! way back from a page position to the shape and paragraph that hold it.
use super::*;
use crate::word_view::spelling::{paint_in, misspelling_spans, Misspelling};
use presentation::edit::BodyPos;

/// The texts of a shape: its own, or those of the cells of a table.
fn bodies(f: &ShapeView) -> impl Iterator<Item = &presentation::TextView> {
    f.text.iter().chain(f.cells.iter().map(|c| &c.text))
}

impl SlidesView {
    /// Page position of a place in a shape's text: text index and byte.
    fn in_page(&self, page_idx: &Page, id: u32, p: BodyPos) -> Option<(usize, usize)> {
        // Of a table, the cell being written in.
        let body = self.text.as_ref().filter(|t| t.shape == id).map(|t| t.body);
        let f = self.shape(id)?;
        let tv = bodies(f).find(|t| f.cells.is_empty() || Some(t.body) == body)?;
        let h = tv.checkpoints.iter().filter(|h| h.para == p.p && h.begin <= p.i && p.i <= h.end).last()?;
        if h.log.len() != h.shape.text.len() {
            return None;
        }
        let q = page_idx.texts.iter().position(|t| Arc::ptr_eq(&t.shape, &h.shape))?;
        Some((q, p.i - h.begin))
    }
    /// Shape, text body and paragraph positions of a page position.
    fn in_shape(&self, page_idx: &Page, q: usize, byte: usize) -> Option<(u32, u32, BodyPos)> {
        let t = page_idx.texts.get(q)?;
        for (f, tv) in self.shapes().iter().flat_map(|f| bodies(f).map(move |t| (f, t))) {
            if let Some(h) = tv.checkpoints.iter().find(|h| Arc::ptr_eq(&h.shape, &t.shape)) {
                if h.log.len() != h.shape.text.len() {
                    return None;
                }
                return Some((f.id, tv.body, BodyPos { p: h.para, i: h.begin + byte }));
            }
        }
        None
    }
    /// The page of the slide being edited, drawn for editing (with its shapes known).
    pub(in crate::ui) fn edited_page(&mut self, f: &mut Fonts) -> Option<Arc<Page>> {
        self.ensure(f);
        self.sheet.as_ref().filter(|h| h.i == self.current).map(|h| h.page.clone())
    }
    /// Shape, text body and range of a misspelled word on the current slide.
    pub(in crate::ui) fn locate(&mut self, e: &Misspelling, f: &mut Fonts) -> Option<(u32, u32, BodyPos, BodyPos)> {
        let page_idx = self.edited_page(f)?;
        let (ida, body, a) = self.in_shape(&page_idx, e.a.0, e.a.1)?;
        let (idb, _, b) = self.in_shape(&page_idx, e.b.0, e.b.1)?;
        (ida == idb && a.p == b.p).then_some((ida, body, a, b))
    }
    /// Misspelled word under a point of the screen, on the current slide.
    pub(in crate::ui) fn misspelling_at(&mut self, x: f32, y: f32, f: &mut Fonts) -> Option<Misspelling> {
        if self.current >= presentation::edit::MASTER {
            return None;
        }
        let page_idx = self.edited_page(f).or_else(|| self.page(self.current, f))?;
        let s = self.position;
        if s.k <= 0. {
            return None;
        }
        let (px, py) = ((x - s.ox) / s.k, (y - s.oy) / s.k);
        let v = self.misspellings.from_page(self.current, &page_idx)?;
        v.iter().find(|e| misspelling_spans(&page_idx, e).iter().any(|&(q, x0, x1)| crate::inside([x0, page_idx.texts[q].y, x1 - x0, page_idx.texts[q].h], px, py))).cloned()
    }
    /// Red wavy lines under the unknown words of the slide, in page units.
    pub(in crate::ui) fn underline(&mut self, page_idx: &Page, ke: f32) -> Vec<Command> {
        let mut o = vec![];
        // Masters are not checked (and their index would not fit the per-slide list).
        if self.misspellings.rev.is_none() || self.current >= presentation::edit::MASTER {
            return o;
        }
        // The word that ends at the cursor is still being typed.
        let end = self.text.as_ref().filter(|t| t.cur == t.anchor).and_then(|t| self.in_page(page_idx, t.shape, t.cur));
        let i = self.current;
        paint_in(&mut self.misspellings, i, page_idx, &|e| Some(e.b) == end, ke, &mut o);
        o
    }
    /// Notes of a slide with a word changed; while they are being written, in the field.
    pub(in crate::ui) fn change_notes(&mut self, i: usize, a: usize, b: usize, w: &str, fresh: &str) -> Result<(), String> {
        if i != self.current {
            self.go_to(i)?;
        }
        if let Some(c) = &mut self.notes_field {
            if c.text.get(a..b) != Some(w) {
                return Err("las notas han cambiado".into());
            }
            c.text.replace_range(a..b, fresh);
            c.set(a + fresh.len(), false);
            return Ok(());
        }
        let mut s = self.notes_of(i);
        if s.get(a..b) != Some(w) {
            return Err("las notas han cambiado".into());
        }
        s.replace_range(a..b, fresh);
        self.editor.as_mut().ok_or("no se puede editar")?.set_notes(i, &s)?;
        self.shown_notes = None;
        Ok(())
    }
}

/// After one shape was laid out again: its texts on the page, for the spell checker.
pub(super) fn replace_texts(p: &mut Page, before: &ShapeView, new_ones: Vec<layout::PageText>) {
    let old: Vec<&Arc<render::Shape>> = bodies(before).flat_map(|t| t.checkpoints.iter().map(|h| &h.shape)).collect();
    let is_old = |t: &layout::PageText| old.iter().any(|v| Arc::ptr_eq(v, &t.shape));
    let position = p.texts.iter().position(is_old).unwrap_or(p.texts.len());
    p.texts.retain(|t| !is_old(t));
    let position = position.min(p.texts.len());
    p.texts.splice(position..position, new_ones);
}
