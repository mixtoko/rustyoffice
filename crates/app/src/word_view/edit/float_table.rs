//! The handle of the table that the cursor is in, and what a table with its own place hangs from.
use super::*;

/// The side of the handle, and what there is between it and the table.
const HANDLE: f32 = 14.;
const APART: f32 = 3.;

/// A table as it is seen where it begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TableBox {
    /// One of its own paragraphs, not of a table inside of it.
    pub p: u32,
    pub page_idx: usize,
    /// In points of the page.
    pub bbox: [f32; 4],
}

impl WordView {
    /// The table that has a paragraph, the outermost one: its part on the first page it is on.
    /// `near`: a page it is on.
    pub fn table_box(&self, p: u32, near: usize) -> Option<TableBox> {
        let e = self.editor()?;
        let own = *e.tables_around(p).first()?;
        let on = |i: usize| self.pages.get(i)?.tables.iter().find(|t| e.tables_around(t.p).first() == Some(&own));
        let mut i = if on(near).is_some() { near } else { (0..self.pages.len()).find(|i| on(*i).is_some())? };
        while i > 0 && on(i - 1).is_some() {
            i -= 1;
        }
        let t = on(i)?;
        let g = &self.pages[i];
        let own = |p: u32| p != 0 && e.tables_around(p).as_slice() == [own];
        let p = Some(t.p).filter(|p| own(*p)).or_else(|| g.texts.iter().map(|t| t.source.p).find(|p| own(*p)))?;
        Some(TableBox { p, page_idx: i, bbox: t.bbox })
    }
    /// The one the cursor is in, and its handle on the screen.
    pub fn table_handle(&self) -> Option<(TableBox, [f32; 4])> {
        // The usual case, without looking at the pages.
        let (_, b) = self.sel.filter(|_| self.in_table() && !self.is_reading())?;
        let t = self.table_box(self.cursor_pos()?.p, b.page_idx)?;
        let c = self.to_screen(t.page_idx, t.bbox);
        Some((t, [c[0] - HANDLE - APART, c[1] - HANDLE - APART, HANDLE, HANDLE]))
    }
    /// The paragraph of the text that a table left at a point of a page hangs from: the closest one
    /// that begins there, better above than below, and the top of its text.
    pub fn table_anchor(&self, table: u32, (page_idx, x, y): (usize, f32, f32)) -> Option<(u32, f32)> {
        let e = self.editor()?;
        let g = self.pages.get(page_idx)?;
        let mut best: Option<(f32, u32, f32)> = None;
        for t in g.texts.iter().filter(|t| t.source.p != 0 && t.source.begin == 0) {
            let across = if x < t.x - 40. { t.x - x } else { 0. };
            let far = across * 10. + if t.y <= y + 1. { y - t.y } else { 2000. + t.y - y };
            if best.is_some_and(|b| b.0 <= far) {
                continue;
            }
            let p = t.source.p;
            let free = e.same_text(table, p) && e.box_of(p) == 0 && e.tables_around(p).is_empty() && e.paragraph(p).is_some_and(|p| p.prop.frame.is_none());
            if free {
                best = Some((far, p, t.y));
            }
        }
        best.map(|b| (b.1, b.2))
    }
}
