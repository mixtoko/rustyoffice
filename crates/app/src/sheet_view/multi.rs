//! Several ranges selected at once with Ctrl: cells, whole columns or whole rows.
use super::*;
use spreadsheet::areas;

/// More than this are not added.
const MAX: usize = spreadsheet::cells::MAX_RANGES;

impl SheetView {
    /// All the selected ranges, the active one last.
    pub fn selections(&self) -> Vec<Range> {
        let (Some(h), Some(s)) = (self.sheet(), self.est.get(self.idx)) else { return vec![] };
        let mut v = s.others.clone();
        v.push(self.extend(&h, range(s)));
        v
    }
    pub fn multi(&self) -> bool {
        self.est.get(self.idx).is_some_and(|s| !s.others.is_empty())
    }
    /// Changes whenever the selection does.
    pub fn selection_key(&self) -> (Range, u64) {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        if let Some(s) = self.est.get(self.idx) {
            s.others.iter().for_each(|r| (r.f0, r.c0, r.f1, r.c1).hash(&mut h));
        }
        (self.selection().map_or(Range::single(0, 0), |s| s.0), h.finish())
    }
    pub fn choose_many(&mut self, v: &[Range]) {
        let Some((last, rest)) = v.split_last() else { return };
        self.choose(*last);
        if let Some(s) = self.est.get_mut(self.idx) {
            s.others = rest.iter().copied().take(MAX).collect();
        }
    }
    fn pressed(&self, x: f32, y: f32) -> Option<Range> {
        let (f, c) = self.place(x, y)?;
        let r = Range { f0: f.unwrap_or(0), c0: c.unwrap_or(0), f1: f.unwrap_or(MAX_ROWS - 1), c1: c.unwrap_or(MAX_COLS - 1) };
        Some(self.sheet().map_or(r, |h| self.extend(&h, r)))
    }
    /// Whether all of what is under the mouse is already selected.
    pub fn is_chosen(&self, x: f32, y: f32) -> bool {
        self.pressed(x, y).is_some_and(|p| self.selections().iter().any(|r| areas::inside(p, *r)))
    }
    /// Ctrl and a click: another range starts here, and the ones there were stay.
    pub fn press_more(&mut self, x: f32, y: f32) {
        let now = self.selection().map(|s| s.0);
        let mut others = self.est.get(self.idx).map(|s| s.others.clone()).unwrap_or_default();
        others.extend(now.filter(|_| others.len() < MAX));
        self.press(x, y, false);
        if let Some(s) = self.est.get_mut(self.idx) {
            s.others = others;
        }
    }
    /// Ctrl and a click on something selected: it no longer is. What is left stays.
    pub fn drop_place(&mut self, x: f32, y: f32) {
        let Some(p) = self.pressed(x, y) else { return };
        let mut v: Vec<Range> = self.selections().into_iter().flat_map(|r| areas::subtract(r, p)).collect();
        // Added by the press that starts this click.
        v.dedup();
        if v.is_empty() || v.len() > MAX {
            v = vec![p];
        }
        self.choose_many(&v);
    }
    /// Rows and columns whose header is highlighted.
    pub(super) fn header_spans(&self, s: &State) -> (Vec<(u32, u32)>, Vec<(u32, u32)>) {
        let mut v = s.others.clone();
        v.push(range(s));
        (areas::spans(&v, true), areas::spans(&v, false))
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_ranges(&self, h: &Sheet, vis: Range, active: Range, bbox: &dyn Fn(&Range) -> Rect, px: f32, o: &mut Vec<Command>, t: &Theme) {
        let mut v: Vec<Range> = vec![active];
        v.extend(self.est[self.idx].others.iter().map(|r| self.extend(h, *r)));
        v.retain(|r| areas::intersect(*r, vis).is_some());
        let overlay: Vec<Range> = v.iter().filter_map(|r| areas::intersect(*r, vis)).collect();
        for r in areas::disjoint(&overlay) {
            let b = bbox(&r);
            o.push(Command::Overlay { x: b[0], y: b[1], w: b[2], h: b[3], color: t.accent, alpha: 0.14 });
        }
        for r in v.iter().filter(|r| **r != active) {
            let b = bbox(r);
            o.extend(frame(b[0] - px, b[1] - px, b[2] + px, b[3] + px, 1., t.accent));
        }
    }
    /// The edge of the selection is under the mouse: it can be dragged from there.
    pub fn on_edge(&self, x: f32, y: f32) -> bool {
        let Some((r, _)) = self.selection().filter(|_| !self.multi()) else { return false };
        if !inside(self.body(), x, y) || r.f1 - r.f0 == MAX_ROWS - 1 && r.c1 - r.c0 == MAX_COLS - 1 {
            return false;
        }
        let b = self.bbox_in(r, self.pane_at(x, y));
        let near = |p: f32, a: f32, len: f32| (p - a).abs() <= 3. || (p - a - len).abs() <= 3.;
        let within = |p: f32, a: f32, len: f32| p >= a - 3. && p <= a + len + 3.;
        near(x, b[0], b[2]) && within(y, b[1], b[3]) || near(y, b[1], b[3]) && within(x, b[0], b[2])
    }
    /// Cell to drag the selection from: its edge or, if it has several cells, any of them.
    pub fn grab_cell(&self, x: f32, y: f32) -> Option<(u32, u32)> {
        let (r, _) = self.selection().filter(|_| !self.multi())?;
        let (Some(f), Some(c)) = self.place(x, y)? else { return None };
        let single = (r.f0, r.c0) == (r.f1, r.c1) || self.sheet()?.merged_at(r.f0, r.c0) == Some(r);
        let whole = r.f1 - r.f0 == MAX_ROWS - 1 && r.c1 - r.c0 == MAX_COLS - 1;
        (self.on_edge(x, y) || !single && !whole && r.contains(f, c)).then_some((f.clamp(r.f0, r.f1), c.clamp(r.c0, r.c1)))
    }
}
