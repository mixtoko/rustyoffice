//! The cursor inside a shape: in its text or, if it has none, where it will be.
use super::*;
use document::edit::Writable;
use std::sync::Arc;

/// Room at the edges of a shape, in the window, that takes the shape and not its text.
const EDGE: f32 = 5.;

/// A shape without text that is written in. The document does not have that text until there is a
/// letter of it.
#[derive(Clone, Copy)]
pub(super) struct Hollow {
    ov: ObjectView,
    shape: u32,
    /// It lasts while nothing changes nor the cursor goes elsewhere.
    version: u64,
    sel: (Pos, Pos),
}

fn turned([x, y, w, h]: [f32; 4], turn: f32, p: (f32, f32)) -> (f32, f32) {
    let (sin, cos) = turn.to_radians().sin_cos();
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let (dx, dy) = (p.0 - cx, p.1 - cy);
    (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
}
fn holds([x, y, w, h]: [f32; 4], p: (f32, f32), edge: f32) -> bool {
    let (ex, ey) = (edge.min(w / 4.), edge.min(h / 4.));
    p.0 >= x + ex && p.0 <= x + w - ex && p.1 >= y + ey && p.1 <= y + h - ey
}

impl WordView {
    pub(super) fn hollow(&self) -> Option<&Hollow> {
        let e = self.editing.as_ref()?;
        e.hollow.as_ref().filter(|h| h.version == e.ed.version() && Some(h.sel) == self.sel)
    }
    pub fn in_hollow_shape(&self) -> bool {
        self.hollow().is_some()
    }
    /// Its shapes that take text, from the one at the back.
    fn writable(&self, ov: &ObjectView) -> Vec<Writable> {
        self.with_editor(|e| e.writable_shapes(ov.id, (ov.bbox[2], ov.bbox[3]))).unwrap_or_default()
    }
    /// The one of an object at a point of the page, that far from its edges.
    fn writable_at(&self, ov: &ObjectView, p: (f32, f32), edge: f32) -> Option<Writable> {
        let p = turned(ov.bbox, -ov.turn, p);
        let p = (p.0 - ov.bbox[0], p.1 - ov.bbox[1]);
        // Of a single shape the turn is that of the object.
        self.writable(ov).into_iter().rev().find(|w| holds(w.bbox, turned(w.bbox, -w.turn, p), edge))
    }
    /// Puts the cursor in the text of an object, at a point of the window or at the end. `false` if
    /// it has nowhere to write.
    pub fn enter_shape(&mut self, ov: ObjectView, at: Option<(f32, f32)>) -> bool {
        if self.with_editor(|e| e.drawing_is_struck(ov.position.p, ov.id)).unwrap_or(true) {
            return false;
        }
        let point = at.and_then(|(x, y)| self.in_page(x, y)).filter(|p| p.0 == ov.page_idx);
        let w = match point {
            Some((_, x, y)) => self.writable_at(&ov, (x, y), 0.),
            None => {
                let v = self.writable(&ov);
                v.iter().find(|w| w.text.is_some_and(|t| t.0 != t.1)).or(v.first()).copied()
            }
        };
        let Some(w) = w else { return false };
        let Some(text) = w.text else {
            self.cursor_at(ov.position);
            let Some((sel, e)) = self.sel.zip(self.editing.as_mut()) else { return false };
            e.hollow = Some(Hollow { ov, shape: w.shape, version: e.ed.version(), sel });
            return true;
        };
        // What is not on the page cannot be written in there.
        if self.pos_of(text.1).is_none_or(|p| self.position(p).is_none_or(|s| s.p != text.1.p)) {
            return false;
        }
        let near = at.and_then(|(x, y)| self.pos_with(x, y, true, Some(text.0.p))).and_then(|p| self.position(p));
        let s = near.filter(|s| self.with_editor(|e| e.box_of(s.p) == e.box_of(text.0.p)).unwrap_or(false)).unwrap_or(text.1);
        self.go_to_pos((s, s));
        true
    }
    /// The object whose text has the cursor.
    pub fn shape_written_in(&self) -> Option<u32> {
        if let Some(h) = self.hollow() {
            return Some(h.ov.id);
        }
        let p = self.sel.and_then(|s| self.position(s.1))?.p;
        self.with_editor(|e| e.drawing_around(p).filter(|_| e.box_of(p) != 0)).flatten()
    }
    /// Whether the text that is being written does not fit in its box.
    pub fn writes_out_of_box(&self) -> bool {
        // It is asked after every letter: what is on the page says no almost always.
        let Some(s) = self.sel.filter(|s| self.pages.get(s.1.page_idx).is_some_and(|g| g.objects.iter().any(|o| o.spills))) else { return false };
        let ov = self.shape_written_in().and_then(|id| self.find_object(id, s.1.page_idx));
        ov.is_some_and(|ov| self.pages[ov.page_idx].objects.iter().any(|o| o.spills && o.source.p == ov.position.p && o.source.begin == ov.position.i))
    }
    /// The paragraph where the text at a point of the window begins, if that is inside the object the
    /// cursor is in; zero if it has none yet. Near the edges a click is for the object.
    pub fn inside_written(&self, x: f32, y: f32) -> Option<u32> {
        let id = self.shape_written_in()?;
        let ov = self.object_below(x, y, None, true).filter(|o| o.id == id)?;
        let (_, px, py) = self.in_page(x, y)?;
        let w = self.writable_at(&ov, (px, py), EDGE / self.k().max(0.01))?;
        match (w.text, self.hollow()) {
            (Some(t), _) => Some(t.0.p),
            (None, Some(h)) if h.shape == w.shape => Some(0),
            _ => None,
        }
    }
    /// Where the first letter will be.
    pub(super) fn hollow_cursor(&self) -> Option<(usize, Rect)> {
        const HEIGHT: f32 = 14.;
        const MARGIN: f32 = 3.6;
        let h = self.hollow()?;
        let ov = self.object_now(h.ov)?;
        let w = self.writable(&ov).into_iter().find(|w| w.shape == h.shape)?;
        let [bx, by, bw, bh] = w.bbox;
        // Turned, in the middle: it will be straight as soon as there is something.
        let level = w.turn == 0. && ov.turn == 0.;
        let free = (bh - HEIGHT - 2. * MARGIN).max(0.);
        let top = if level && free > 0. { by + MARGIN + free * w.anchor } else { by + (bh - HEIGHT) / 2. };
        let middle = turned([0., 0., ov.bbox[2], ov.bbox[3]], ov.turn, (bx + bw / 2., top + HEIGHT / 2.));
        Some((ov.page_idx, [ov.bbox[0] + middle.0, ov.bbox[1] + middle.1 - HEIGHT / 2., 0., HEIGHT]))
    }
    /// What is done in a shape without text is done to the one that is made for it.
    pub(super) fn in_hollow<'a>(&self, op: Operation<'a>) -> Operation<'a> {
        let Some((id, shape)) = self.hollow().map(|h| (h.ov.id, h.shape)) else { return op };
        Box::new(move |e, s| e.write_first(s, id, shape, op))
    }
    /// How letters are where there are none yet.
    pub(super) fn hollow_look(&self, p: &document::Paragraph) -> document::Paragraph {
        let end = PropC { bold: false, italic: false, underline: None, strike: false, double_strike: false, background: None, position: 0, ..(*p.end).clone() };
        document::Paragraph { prop: document::PropP { align: Align::Center, style: p.prop.style.clone(), ..Default::default() }, end: Arc::new(end), ..Default::default() }
    }
}
