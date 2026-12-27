//! The outside of a table: over a column and beside a row, a click chooses it whole.
use super::*;
use ::document::edit::TablePart;

/// How far from the table, in pixels.
const REACH: f32 = 10.;

impl WordView {
    /// The row or the column that a point of the screen is beside of, by one of its paragraphs.
    pub fn table_side(&self, x: f32, y: f32) -> Option<(u32, TablePart)> {
        self.editing.as_ref()?;
        let (page_idx, px, py) = self.in_page(x, y)?;
        let r = REACH / self.scale().max(0.01);
        let g = self.pages.get(page_idx)?;
        g.tables.iter().filter(|t| self.accepts(t.p)).find_map(|t| {
            let b = t.bbox;
            let along = |v: f32, from: f32, size: f32| v > from && v < from + size;
            let (at, part) = if along(px, b[0], b[2]) && along(py, b[1] - r, r) {
                ((px, b[1] + 1.), TablePart::Column)
            } else if along(py, b[1], b[3]) && if t.rtl { along(px, b[0] + b[2], r) } else { along(px, b[0] - r, r) } {
                ((if t.rtl { b[0] + b[2] - 1. } else { b[0] + 1. }, py), TablePart::Row)
            } else {
                return None;
            };
            let holds = |c: [f32; 4], x: f32, y: f32| x >= c[0] && x <= c[0] + c[2] && y >= c[1] && y <= c[1] + c[3];
            let c = t.cells.iter().map(|c| c.bbox).find(|c| holds(*c, at.0, at.1))?;
            let text = g.texts.iter().find(|t| t.source.p != 0 && holds(c, t.x, t.y + t.h / 2.))?;
            Some((text.source.p, part))
        })
    }
}
