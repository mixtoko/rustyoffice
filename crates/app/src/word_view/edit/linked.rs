//! The cursor in text boxes whose text goes on in others: they may be anywhere, so up and down
//! follow the text and not the page.
use super::*;

/// Room at the edges of a box that takes the box, not its text.
const EDGE: f32 = 5.;

fn holds(b: [f32; 4], x: f32, y: f32) -> bool {
    x >= b[0] && x <= b[0] + b[2] && y >= b[1] && y <= b[1] + b[3]
}

impl WordView {
    /// The editor, if some box of the document goes on in another one.
    fn with_links(&self) -> Option<&Editor> {
        self.editing.as_ref().map(|e| &e.ed).filter(|e| e.doc.linked_boxes)
    }
    pub(super) fn in_linked_box(&self, p: u32) -> bool {
        self.with_links().is_some_and(|e| e.in_linked_box(p))
    }
    /// Left edge of the box a text is in.
    fn box_left(&self, p: Pos) -> f32 {
        let g = &self.pages[p.page_idx];
        let t = &g.texts[p.txt];
        g.objects.iter().rev().find(|o| holds(o.bbox, t.x, t.y + t.h / 2.)).map_or(0., |o| o.bbox[0])
    }
    /// The line above or below in a chain, also in another box, and the column there. Nothing at
    /// the ends of the chain.
    pub(super) fn linked_line(&self, b: Pos, x: f32, d: i32) -> Option<(Pos, f32)> {
        let e = self.with_links()?;
        let t = self.pages.get(b.page_idx)?.texts.get(b.txt)?;
        let p = t.source.p;
        if !e.in_linked_box(p) {
            return None;
        }
        let line = self.line(b);
        let v = &self.pages[b.page_idx].texts;
        let other = |d: i32| e.neighbor(p, d).filter(|q| e.same_box(p, *q));
        let to = if d < 0 {
            match line.iter().map(|i| v[*i].source.begin).min()? {
                0 => other(-1).map(|q| TextPos { p: q, i: e.len(q) })?,
                i => TextPos { p, i: i - 1 },
            }
        } else {
            let i = line.iter().map(|i| v[*i].until()).max()?;
            if i >= e.len(p) { TextPos { p: other(1)?, i: 0 } } else { TextPos { p, i } }
        };
        let to = self.pos_of(to)?;
        let x = x - self.box_left(b) + self.box_left(to);
        let v = &self.pages[to.page_idx].texts;
        let far = |t: &PageText| if x < t.x { t.x - x } else { (x - t.x - t.w).max(0.) };
        let txt = self.line(to).into_iter().min_by(|a, b| far(&v[*a]).total_cmp(&far(&v[*b]))).unwrap_or(to.txt);
        let m = v[txt].y + v[txt].h / 2.;
        Some((Pos { page_idx: to.page_idx, txt, byte: self.byte_at(&v[txt], x, m) }, x))
    }
    /// Whether a point of the window is on the text of a linked box: there a click puts the
    /// cursor, and near its edges it chooses the box.
    pub fn on_linked_text(&self, x: f32, y: f32) -> bool {
        if self.with_links().is_none() {
            return false;
        }
        let Some((page_idx, px, py)) = self.in_page(x, y) else { return false };
        let Some(g) = self.pages.get(page_idx) else { return false };
        let on = |o: &layout::PageObject, x: f32, y: f32| {
            let (x, y) = o.flat(x, y);
            holds(o.bbox, x, y).then_some((x, y))
        };
        let Some((o, (ox, oy))) = g.objects.iter().rev().filter(|o| self.reachable(o)).find_map(|o| Some((o, on(o, px, py)?))) else { return false };
        let [bx, by, bw, bh] = o.bbox;
        let edge = EDGE / self.k().max(0.01);
        holds([bx + edge, by + edge, bw - 2. * edge, bh - 2. * edge], ox, oy)
            && g.texts.iter().any(|t| t.source.p != 0 && self.accepts(t.source.p) && (t.y..=t.y + t.h).contains(&t.flat(px, py).1) && { let c = t.at(0.); on(o, c.0, c.1).is_some() } && self.in_linked_box(t.source.p))
    }
    /// The cursor on its page.
    #[cfg(test)]
    pub fn cursor_box(&self) -> Option<Rect> {
        self.cursor().map(|c| c.1)
    }
}
