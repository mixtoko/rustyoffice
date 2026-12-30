//! Dragging the selected text to another place.
use super::*;
use document::edit::TextPos;

impl WordView {
    /// Whether pressing here holds the selected text, instead of starting another selection.
    pub fn holds_selection(&self, x: f32, y: f32) -> bool {
        self.editing.is_some() && self.preview.is_none() && self.over_text(x, y) && self.in_selection(x, y) && self.chosen_cells().is_none() && !self.has_ranges()
    }
    /// The text in hand is over this point: shows where it would go, scrolling at the edges.
    pub fn drag_text(&mut self, x: f32, y: f32) {
        let a = self.area;
        if y < a[1] {
            self.shift(0., (y - a[1]) as f64 * 0.6);
        } else if y > a[1] + a[3] {
            self.shift(0., (y - a[1] - a[3]) as f64 * 0.6);
        }
        self.dropping = self.editable_pos(x, y);
    }
    /// It is not taken anywhere.
    pub fn leave_drop(&mut self) {
        self.dropping = None;
    }
    /// It is let go: where it goes. `None` outside the text area.
    pub fn drop_text(&mut self, x: f32, y: f32) -> Option<TextPos> {
        let p = self.dropping.take();
        crate::inside(self.area, x, y).then_some(p).flatten().and_then(|p| self.position(p))
    }
    pub(super) fn paint_drop(&self, page: usize, k: f32, e: f32, o: &mut Vec<Command>) {
        let Some(p) = self.dropping.filter(|p| p.page_idx == page) else { return };
        let Some(t) = self.pages[page].texts.get(p.txt) else { return };
        let w = (2. / k).max(1. / (k * e));
        o.push(Command::Rect { x: t.x + edit::x_of(t, p.byte) - w / 2., y: t.y, w, h: t.h, color: 0x1F2328 });
    }
}
