//! What the rulers need to know: the page, its margins and the paragraph with the cursor.
use super::*;

/// The page the rulers measure, on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RuledPage {
    pub page_idx: usize,
    /// Corner of the page in the window, and pixels per point.
    pub x: f32,
    pub y: f32,
    pub k: f32,
    pub width: f32,
    pub height: f32,
    /// Where what is seen of it begins and how much it is, from its corner on the screen.
    pub seen: [f32; 2],
    /// Top, right, bottom, left.
    pub margin: [f32; 4],
    /// Paragraph with the cursor and where its line is, if it is on this page.
    pub cursor: Option<(u32, f32, f32)>,
}

impl WordView {
    /// The page with the cursor, or the one in the middle if that one cannot be seen.
    pub fn ruled_page(&self) -> Option<RuledPage> {
        let k = self.k();
        let seen = |i: usize| {
            let [from, h] = self.blank.seen(i, self.pages[i].height).map(|v| v * k);
            let y = self.origin(i).1 + from;
            y < self.area[1] + self.area[3] && y + h > self.area[1]
        };
        let at = self.sel.map(|s| s.1).filter(|p| p.page_idx < self.pages.len() && seen(p.page_idx));
        let page_idx = at.map_or_else(|| self.page_at(self.y + self.area[3] as f64 / 2.), |p| p.page_idx);
        let g = self.pages.get(page_idx)?;
        let (x, y) = self.origin(page_idx);
        let cursor = at.and_then(|p| g.texts.get(p.txt)).filter(|t| t.source.p != 0).map(|t| (t.source.p, t.x + t.w / 2., t.y + t.h / 2.));
        Some(RuledPage { page_idx, x, y, k, width: g.width, height: g.height, seen: self.blank.seen(page_idx, g.height).map(|v| v * k), margin: g.margin, cursor })
    }
    /// Sides, in points of the page, of what the indents of the paragraph with the cursor count
    /// from: a cell of a table or a column of the text (`n`, their gap and their widths).
    /// Inside a shape there is no ruler.
    pub fn ruled_box(&self, r: &RuledPage, n: usize, gap: f32, widths: &[(f32, f32)], rtl: bool) -> Option<(f32, f32)> {
        let (_, x, y) = r.cursor?;
        let g = self.pages.get(r.page_idx)?;
        let within = |b: &[f32; 4]| x >= b[0] - 1. && x <= b[0] + b[2] + 1. && y >= b[1] - 1. && y <= b[1] + b[3] + 1.;
        // The innermost one.
        let table = g.tables.iter().filter(|t| within(&t.bbox)).min_by(|a, b| a.bbox[2].total_cmp(&b.bbox[2]));
        if let Some(t) = table {
            /// Margin of the cells, both in Word and here.
            const CELL: f32 = 5.4;
            let from = if t.rtl { t.bbox[0] + t.bbox[2] - x } else { x - t.bbox[0] };
            let i = t.borders.iter().skip(1).position(|b| from <= *b)?;
            let (a, b) = (t.borders[i] + CELL, t.borders[i + 1] - CELL);
            return Some(if t.rtl { (t.bbox[0] + t.bbox[2] - b, t.bbox[0] + t.bbox[2] - a) } else { (t.bbox[0] + a, t.bbox[0] + b) });
        }
        if g.objects.iter().any(|o| !o.of_story && within(&o.bbox)) {
            return None;
        }
        let w = r.width - r.margin[1] - r.margin[3];
        let boxes = (0..n.max(1)).map(|i| {
            let i = if rtl { n.max(1) - 1 - i } else { i };
            let (a, c) = document::typography::column_box(widths, n.max(1), gap, w, i);
            (if rtl { w - a - c } else { a }, c)
        });
        let (a, w) = boxes.take_while(|c| r.margin[3] + c.0 <= x + 1.).last().or((n <= 1).then_some((0., w)))?;
        Some((r.margin[3] + a, r.margin[3] + a + w))
    }
}
