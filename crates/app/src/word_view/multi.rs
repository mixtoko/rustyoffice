//! Several selections at once: with Ctrl, one more each time; with Alt, a block of lines cut by the
//! same two columns. The main selection is the last one, and the others go with it: as soon as it is
//! somewhere else, they are gone.
use ooxml::light_sort::LightSort as _;
use super::*;
use document::edit::{Selection, TextPos};
use std::collections::HashMap;

type Range = (Pos, Pos);
/// More lines than these are not taken in a block.
const MAX_RANGES: usize = 5000;

#[derive(Default)]
pub(super) struct Multi {
    main: Option<Range>,
    /// In order, each from its start to its end.
    more: Vec<Range>,
    /// Where a block started: page and point on it.
    corner: Option<(usize, f32, f32)>,
    /// Words of `more`.
    count: Option<more::Count>,
}

impl Multi {
    /// They go with this main selection, or a block does.
    pub fn is_of(&self, s: Option<Range>) -> bool {
        s.is_some() && self.main == s && (self.corner.is_some() || !self.more.is_empty())
    }
}

impl WordView {
    /// The selections besides the main one.
    pub(super) fn more(&self) -> &[Range] {
        if self.sel.is_some() && self.multi.main == self.sel { &self.multi.more } else { &[] }
    }
    pub fn has_ranges(&self) -> bool {
        !self.more().is_empty()
    }
    pub(super) fn set_ranges(&mut self, v: Vec<Range>, corner: Option<(usize, f32, f32)>) {
        self.multi = Multi { main: self.sel, more: v, corner, count: None };
    }
    /// Another selection starts here, and those there were stay.
    pub fn press_more(&mut self, x: f32, y: f32, times: u32) {
        let mut v = self.more().to_vec();
        v.extend(self.ordered_sel());
        v.light_sort();
        self.press(x, y, false, times);
        self.set_ranges(v, None);
    }
    /// A block starts here.
    pub fn press_block(&mut self, x: f32, y: f32) {
        self.press(x, y, false, 1);
        let corner = self.in_page(x, y);
        self.set_ranges(vec![], corner);
    }
    /// The end of the main selection has moved, and with it the block.
    pub(super) fn drag_ranges(&mut self, x: f32, y: f32) {
        if let Some((from, to)) = self.multi.corner.zip(self.in_page(x, y)) {
            let mut v = self.block(from, to);
            if let Some(last) = v.pop() {
                self.sel = Some(last);
            } else if let Some(s) = &mut self.sel {
                s.0 = s.1;
            }
            self.multi.more = v;
            self.multi.count = None;
        }
        self.multi.main = self.sel;
    }
    /// What each line has between two corners.
    fn block(&self, a: (usize, f32, f32), b: (usize, f32, f32)) -> Vec<Range> {
        let (top, bottom) = if (a.0, a.2) <= (b.0, b.2) { (a, b) } else { (b, a) };
        let (left, right) = (a.1.min(b.1), a.1.max(b.1));
        let mut o: Vec<Range> = vec![];
        for page_idx in top.0..=bottom.0.min(self.pages.len().saturating_sub(1)) {
            let v = &self.pages[page_idx].texts;
            for (txt, t) in v.iter().enumerate() {
                let (y0, y1) = (t.y, t.y + t.h);
                if t.source.p == 0 || !self.accepts(t.source.p) || page_idx == top.0 && y1 <= top.2 || page_idx == bottom.0 && y0 >= bottom.2 {
                    continue;
                }
                let m = (y0 + y1) / 2.;
                let (i, j) = (self.byte_at(t, left, m), self.byte_at(t, right, m));
                let (i, j) = (i.min(j), i.max(j));
                if i == j {
                    continue;
                }
                let end = Pos { page_idx, txt, byte: j };
                let full = o.len() >= MAX_RANGES;
                match o.last_mut() {
                    // The same line goes on in another piece.
                    Some((_, u)) if i == 0 && u.page_idx == page_idx && u.txt + 1 == txt && u.byte >= v[u.txt].shape.text.len() && v[u.txt].source.p == t.source.p && (v[u.txt].y + v[u.txt].h / 2. - m).abs() < t.h / 2. => *u = end,
                    _ if full => return o,
                    _ => o.push((Pos { page_idx, txt, byte: i }, end)),
                }
            }
        }
        o
    }
    /// The button was let go. A click that selects nothing takes away the one under it.
    pub fn settle_ranges(&mut self) {
        let Some((p, _)) = self.sel.filter(|s| s.0 == s.1 && self.has_ranges()) else { return };
        let mut v = std::mem::take(&mut self.multi.more);
        v.retain(|(a, b)| !(*a <= p && p <= *b));
        if let Some(last) = v.pop() {
            self.sel = Some(last);
        }
        self.set_ranges(v, None);
    }
    pub(super) fn in_more(&self, p: Pos) -> bool {
        self.more().iter().any(|(a, b)| *a <= p && p <= *b)
    }
    /// The text of all of them, a line each.
    pub(super) fn ranges_text(&self) -> String {
        let mut v = self.more().to_vec();
        v.extend(self.ordered_sel());
        v.light_sort();
        let mut ends = None;
        v.iter().map(|(a, b)| self.text_with(*a, *b, &mut ends)).collect::<Vec<_>>().join("\n")
    }
    /// What they add to the words and characters selected.
    pub(super) fn count_ranges(&mut self) -> more::Count {
        if !self.has_ranges() {
            return more::Count::default();
        }
        if self.multi.count.is_none() {
            let mut c = more::Count::default();
            let mut ends = None;
            self.more().iter().for_each(|(a, b)| c += more::tally(&self.text_with(*a, *b, &mut ends)));
            self.multi.count = Some(c);
        }
        self.multi.count.unwrap_or_default()
    }

    // ---------- In the document ----------

    pub(super) fn more_texts(&self) -> Vec<Selection> {
        self.more().iter().filter_map(|(a, b)| Some((self.pos_near(*a, false)?, self.pos_near(*b, true)?))).collect()
    }
    /// Puts them back over the new pages.
    pub(super) fn keep_ranges(&mut self, v: Vec<Selection>) {
        if v.is_empty() {
            return;
        }
        let mut places: HashMap<u32, Vec<Pos>> = v.iter().flat_map(|s| [(s.0.p, vec![]), (s.1.p, vec![])]).collect();
        for (page_idx, g) in self.pages.iter().enumerate() {
            for (txt, t) in g.texts.iter().enumerate() {
                if let Some(x) = places.get_mut(&t.source.p) {
                    x.push(Pos { page_idx, txt, byte: 0 });
                }
            }
        }
        // The start of one at the end of a line belongs to the next, and its end to the one before.
        let find = |s: TextPos, end: bool| {
            let v = places.get(&s.p)?;
            let mut last = None;
            for p in v {
                let t = &self.pages[p.page_idx].texts[p.txt];
                let (a, b) = (t.source.begin, t.until());
                if a <= s.i && (s.i < b || end && s.i == b) {
                    return Some(Pos { byte: t.byte_of(s.i), ..*p });
                }
                if b <= s.i {
                    last = Some(Pos { byte: t.byte_of(b), ..*p });
                }
            }
            last
        };
        let v = v.into_iter().filter_map(|s| Some((find(s.0, false)?, find(s.1, true)?))).filter(|s| s.0 < s.1).collect();
        self.set_ranges(v, self.multi.corner);
    }
    /// Point of the screen where a position of the document is.
    #[cfg(test)]
    pub fn screen_point(&self, s: TextPos) -> (f32, f32) {
        let p = self.pos_of(s).unwrap();
        let (t, (x, y), k) = (&self.pages[p.page_idx].texts[p.txt], self.origin(p.page_idx), self.k());
        (x + (t.x + edit::x_of(t, p.byte)) * k, y + (t.y + t.h / 2.) * k)
    }
}
