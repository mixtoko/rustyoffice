//! The outside of a table: over a column and beside a row, a click chooses it whole.
use super::*;
use ::document::edit::TablePart;

/// Between two rows or two columns, or after the last: where another one may go.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Gap {
    /// A paragraph of the row or the column before.
    pub p: u32,
    pub column: bool,
    /// The middle of the button, on the screen.
    pub at: (f32, f32),
    /// Where the new one goes, from side to side of the table.
    pub line: [f32; 4],
}
/// How near the edge the mouse has to be, in pixels.
const NEAR: f32 = 5.;

/// How far from the table, in pixels.
const REACH: f32 = 10.;

impl WordView {
    /// The edge between rows or columns that a point outside of the table is beside of.
    pub fn table_gap(&self, x: f32, y: f32) -> Option<Gap> {
        self.editing.as_ref()?;
        let (page_idx, px, py) = self.in_page(x, y)?;
        let k = self.scale().max(0.01);
        let (reach, near) = (2. * REACH / k, NEAR / k);
        let g = self.pages.get(page_idx)?;
        // Over a text, such as the line above the table, a click is for that text.
        if g.texts.iter().any(|t| t.source.p != 0 && px >= t.x && px <= t.x + t.w && py >= t.y && py <= t.y + t.h) {
            return None;
        }
        g.tables.iter().filter(|t| self.accepts(t.p)).find_map(|t| {
            let b = t.bbox;
            let side = if t.rtl { px - b[0] - b[2] } else { b[0] - px };
            let column = py < b[1] && py > b[1] - reach;
            if !column && !(side > 0. && side < reach) {
                return None;
            }
            let after = |c: &[f32; 4]| if !column { c[1] + c[3] } else if t.rtl { c[0] } else { c[0] + c[2] };
            let m = if column { px } else { py };
            let edge = t.cells.iter().map(|c| after(&c.bbox)).filter(|e| (e - m).abs() < near).min_by(|a, b| (a - m).abs().total_cmp(&(b - m).abs()))?;
            // The narrowest of those that end there: one that spans several starts before.
            let size = |c: &[f32; 4]| if column { c[2] } else { c[3] };
            let mut v: Vec<[f32; 4]> = t.cells.iter().map(|c| c.bbox).filter(|c| (after(c) - edge).abs() < 1.).collect();
            v.sort_by(|a, b| size(a).total_cmp(&size(b)));
            let p = v.iter().find_map(|c| g.texts.iter().find(|t| t.source.p != 0 && t.x >= c[0] && t.x <= c[0] + c[2] && t.y + t.h / 2. >= c[1] && t.y + t.h / 2. <= c[1] + c[3]))?.source.p;
            let line = if column { [edge, b[1], 0., b[3]] } else { [b[0], edge, b[2], 0.] };
            let line = self.to_screen(page_idx, line);
            let at = match (column, t.rtl) {
                (true, _) => (line[0], line[1] - REACH),
                (_, true) => (line[0] + line[2] + REACH, line[1]),
                _ => (line[0] - REACH, line[1]),
            };
            Some(Gap { p, column, at, line })
        })
    }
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
