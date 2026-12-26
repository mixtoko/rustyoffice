//! Split window: the top and left panes scroll on their own, the bars between the panes can
//! be dragged, and dropping one at the edge removes it. The position lives in the sheet
//! (`Sheet::division`, saved with the file); the panes' scroll, in the view. One writes and moves
//! in one of them, the last one that was clicked.
use super::*;

/// Thickness of the split bars on screen.
const BAR: f32 = 4.;
/// Dropped this close to an edge, a bar goes away.
const EDGE: f32 = 12.;

fn division(h: &Sheet) -> (f32, f32) {
    if h.frozen == (0, 0) { h.division } else { (0., 0.) }
}

impl SheetView {
    /// Turns the geometry of frozen panes into that of a split window, if the sheet has one.
    pub(super) fn split_geo(&self, h: &Sheet, g: &mut Geo) {
        if h.frozen != (0, 0) {
            return;
        }
        let d = self.division_tmp.unwrap_or(h.division);
        if d == (0., 0.) {
            return;
        }
        let room = ((self.area[2] - g.header.0 - EDGE).max(0.), (self.area[3] - g.header.1 - EDGE).max(0.));
        g.fixed = ((d.1 * g.z).min(room.0), (d.0 * g.z).min(room.1));
        let s = &self.est[self.idx];
        g.begin = (s.sx, s.sy);
        g.cap = (MAX_ROWS, MAX_COLS);
    }
    /// The sheet in view is split (not frozen).
    pub fn is_split(&self) -> bool {
        !self.is_paged() && self.sheet().is_some_and(|h| h.frozen == (0, 0) && self.division_tmp.unwrap_or(h.division) != (0., 0.))
    }
    pub(super) fn paint_split_bars(&self, g: &Geo, o: &mut Vec<Command>) {
        if !self.is_split() {
            return;
        }
        let [ax, ay, aw, ah] = self.area;
        let color = 0xB4B9BF;
        if g.fixed.0 > 0. {
            o.push(Command::Rect { x: ax + g.header.0 + g.fixed.0 - BAR / 2., y: ay, w: BAR, h: ah, color });
        }
        if g.fixed.1 > 0. {
            o.push(Command::Rect { x: ax, y: ay + g.header.1 + g.fixed.1 - BAR / 2., w: aw, h: BAR, color });
        }
    }
    /// The split bar under the mouse: `true` for the one between the top and bottom panes.
    pub fn split_at(&self, x: f32, y: f32) -> Option<bool> {
        if !self.is_split() || !inside(self.area, x, y) {
            return None;
        }
        let h = self.sheet()?;
        let g = self.geo(&h);
        let (bx, by) = (self.area[0] + g.header.0 + g.fixed.0, self.area[1] + g.header.1 + g.fixed.1);
        if g.fixed.1 > 0. && (y - by).abs() <= BAR && x >= self.area[0] + g.header.0 {
            return Some(true);
        }
        if g.fixed.0 > 0. && (x - bx).abs() <= BAR && y >= self.area[1] + g.header.1 {
            return Some(false);
        }
        None
    }
    /// Split position, in sheet pixels, for a bar dragged to (x, y); an axis dropped at the
    /// edge is no longer split.
    pub fn split_drag(&mut self, rows: bool, x: f32, y: f32) -> (f32, f32) {
        let Some(h) = self.sheet() else { return (0., 0.) };
        let g = self.geo(&h);
        let mut d = self.division_tmp.unwrap_or(h.division);
        let (p, room) = if rows { (y - self.area[1] - g.header.1, self.area[3] - g.header.1) } else { (x - self.area[0] - g.header.0, self.area[2] - g.header.0) };
        let v = if p < EDGE || p > room - EDGE { 0. } else { (p / g.z).round() };
        if rows {
            d.0 = v;
        } else {
            d.1 = v;
        }
        self.division_tmp = Some(d);
        d
    }
    /// Where Window > Split divides: at the cell cursor, or in the middle of the window if
    /// the cursor is at the top left corner or out of view.
    pub fn split_here(&self) -> (f32, f32) {
        let Some(h) = self.sheet() else { return (0., 0.) };
        let g = self.geo(&h);
        let s = &self.est[self.idx];
        let room = ((self.area[2] - g.header.0) / g.z, (self.area[3] - g.header.1) / g.z);
        let (y, x) = ((h.height.pos(s.cur.0) - s.y) as f32, (h.width.pos(s.cur.1) - s.x) as f32);
        let inside = |p: f32, r: f32| p > EDGE && p < r - EDGE;
        match (inside(y, room.1), inside(x, room.0)) {
            (false, false) => ((room.1 / 2.).round(), 0.),
            (a, b) => (if a { y.round() } else { 0. }, if b { x.round() } else { 0. }),
        }
    }
    /// Before the split `d` (or none) is applied: the panes keep showing what they showed.
    pub fn prepare_split(&mut self, d: (f32, f32)) {
        let Some(h) = self.sheet() else { return };
        self.follow_split(self.idx, division(&h), d);
        self.division_tmp = None;
    }
    /// How each sheet is split, to follow what undoing does to them.
    pub fn splits(&self) -> Vec<(f32, f32)> {
        self.workbook.sheets.iter().map(|h| division(h)).collect()
    }
    /// The sheet was split as `before` says, and its panes keep showing the same.
    pub fn split_undone(&mut self, i: usize, before: &[(f32, f32)]) {
        if let (Some(h), Some(b)) = (self.workbook.sheets.get(i), before.get(i).filter(|_| before.len() == self.workbook.sheets.len())) {
            self.follow_split(i, *b, division(h));
        }
    }
    fn follow_split(&mut self, i: usize, before: (f32, f32), d: (f32, f32)) {
        let (Some(h), Some(s)) = (self.workbook.sheets.get(i), self.est.get_mut(i)) else { return };
        if d.0 > 0. && before.0 == 0. {
            s.sy = s.y;
            s.y += d.0 as f64;
            // One goes on where the cursor is seen.
            s.panes.top = h.height.pos(s.cur.0) < s.y;
        } else if d.0 == 0. && before.0 > 0. {
            s.y = s.sy;
        }
        if d.1 > 0. && before.1 == 0. {
            s.sx = s.x;
            s.x += d.1 as f64;
            s.panes.left = h.width.pos(s.cur.1) < s.x;
        } else if d.1 == 0. && before.1 > 0. {
            s.x = s.sx;
        }
    }
    // ---------- The pane in use ----------

    /// Whether the pane where one writes is one of the top ones, and one of the left ones.
    pub fn active_pane(&self) -> (bool, bool) {
        let Some(h) = self.sheet().filter(|_| self.is_split()) else { return (false, false) };
        let (d, p) = (self.division_tmp.unwrap_or(h.division), self.est[self.idx].panes);
        (p.top && d.0 > 0., p.left && d.1 > 0.)
    }
    pub(super) fn use_pane(&mut self, (top, left): (bool, bool)) {
        // Seen by pages, the one that was in use is kept for later.
        if self.is_split() {
            let s = &mut self.est[self.idx];
            (s.panes.top, s.panes.left) = (top, left);
        }
    }
    /// The pane under a point; over the headers, that of its column or row and of what is in use.
    pub(super) fn pane_at(&self, x: f32, y: f32) -> (bool, bool) {
        let was = self.active_pane();
        let Some(h) = self.sheet().filter(|_| self.is_split()) else { return was };
        let g = self.geo(&h);
        let (x, y) = (x - self.area[0] - g.header.0, y - self.area[1] - g.header.1);
        (if y < 0. { was.0 } else { y < g.fixed.1 }, if x < 0. { was.1 } else { x < g.fixed.0 })
    }
    /// One writes from now on in the pane that is clicked.
    pub fn press_pane(&mut self, x: f32, y: f32) {
        if self.is_split() && inside(self.area, x, y) && self.split_at(x, y).is_none() {
            self.use_pane(self.pane_at(x, y));
        }
    }
    /// The wheel scrolls the pane under the mouse, whichever is in use.
    pub fn scroll_at(&mut self, (x, y): (f32, f32), dx: f64, dy: f64) {
        if !self.is_split() {
            return self.shift(dx, dy);
        }
        let x = if self.sheet().is_some_and(|h| h.rtl) { self.mirror_x(x) } else { x };
        let was = self.active_pane();
        self.use_pane(self.pane_at(x, y));
        self.shift(dx, dy);
        self.use_pane(was);
    }
    /// The next pane, or the one before, from left to right and from top to bottom. `false` after the last one.
    pub fn next_pane(&mut self, back: bool) -> bool {
        let now = self.active_pane();
        let v = self.all_panes();
        let i = v.iter().position(|p| *p == now).unwrap_or(0);
        let Some(p) = if back { i.checked_sub(1) } else { Some(i + 1) }.and_then(|i| v.get(i)) else { return false };
        self.use_pane(*p);
        true
    }
    /// The first pane, or the last one.
    pub fn end_pane(&mut self, last: bool) {
        let v = self.all_panes();
        self.use_pane(if last { v[v.len() - 1] } else { v[0] });
    }
    fn all_panes(&self) -> Vec<(bool, bool)> {
        let d = self.sheet().filter(|_| self.is_split()).map_or((0., 0.), |h| h.division);
        let sides = |n: f32| if n > 0. { &[true, false][..] } else { &[false][..] };
        sides(d.0).iter().flat_map(|t| sides(d.1).iter().map(move |l| (*t, *l))).collect()
    }
    /// How far the pane in use is scrolled, and where to.
    pub(super) fn scrolled(&self, vertical: bool) -> f64 {
        let first = self.active_pane();
        let Some(s) = self.est.get(self.idx) else { return 0. };
        match vertical {
            true => if first.0 { s.sy } else { s.y },
            false => if first.1 { s.sx } else { s.x },
        }
    }
    pub(super) fn put_scroll(&mut self, vertical: bool, p: f64) {
        let first = self.active_pane();
        let Some(s) = self.est.get_mut(self.idx) else { return };
        *match vertical {
            true => if first.0 { &mut s.sy } else { &mut s.y },
            false => if first.1 { &mut s.sx } else { &mut s.x },
        } = p;
    }
    /// The cells of the pane in use; all of them, if there is only one.
    pub fn pane_body(&self) -> Rect {
        let Some(h) = self.sheet() else { return self.area };
        let (g, first) = (self.geo(&h), self.active_pane());
        let side = |from: f32, len: f32, fixed: f32, first: bool| if first { (from, fixed) } else { (from + fixed, len - fixed) };
        let (x, w) = side(self.area[0] + g.header.0, self.area[2] - g.header.0, g.fixed.0, first.1);
        let (y, t) = side(self.area[1] + g.header.1, self.area[3] - g.header.1, g.fixed.1, first.0);
        [x, y, w, t]
    }
    /// Where a cell can be seen: over the frozen ones too, but not over another pane.
    pub fn cells_area(&self) -> Rect {
        if self.is_split() { self.pane_body() } else { self.body() }
    }
    /// The same with the headers that are beside it: past it, what is dragged scrolls.
    pub(super) fn pane_area(&self) -> Rect {
        if !self.is_split() {
            return self.area;
        }
        let ([x, y, w, t], [ax, ay, ..], b) = (self.pane_body(), self.area, self.body());
        let (x0, y0) = (if x <= b[0] { ax } else { x }, if y <= b[1] { ay } else { y });
        [x0, y0, x + w - x0, y + t - y0]
    }
    /// What is dragged out of the pane scrolls it.
    pub fn pull(&mut self, x: f32, y: f32) {
        let a = self.pane_area();
        let beyond = |p: f32, a: f32, len: f32| if p < a { p - a } else { (p - a - len).max(0.) };
        let (dx, dy) = (beyond(x, a[0], a[2]), beyond(y, a[1], a[3]));
        if (dx, dy) != (0., 0.) {
            self.shift(dx as f64 * 0.6, dy as f64 * 0.6);
        }
    }
    /// Where the panes of a sheet are, for its file.
    pub(super) fn panes(&self, i: usize) -> Panes {
        let (Some(h), Some(s)) = (self.workbook.sheets.get(i), self.est.get(i)) else { return Panes::default() };
        let d = division(h);
        if d == (0., 0.) {
            return Panes::default();
        }
        if s.paged {
            return s.panes;
        }
        Panes { second: Some((h.height.index(s.y, MAX_ROWS), h.width.index(s.x, MAX_COLS))), top: s.panes.top && d.0 > 0., left: s.panes.left && d.1 > 0. }
    }
}
impl State {
    /// How far the top left pane is scrolled, down and across.
    pub(super) fn first(&self, h: &Sheet) -> (f64, f64) {
        let d = division(h);
        (if d.0 > 0. { self.sy } else { self.y }, if d.1 > 0. { self.sx } else { self.x })
    }
    /// With the first pane in its place, the others of a split window go to theirs.
    pub(super) fn place_second(&mut self, h: &Sheet) {
        let d = division(h);
        let second = self.panes.second;
        if d.0 > 0. {
            self.sy = self.y;
            self.y = second.map_or(self.y + d.0 as f64, |c| h.height.pos(c.0));
        }
        if d.1 > 0. {
            self.sx = self.x;
            self.x = second.map_or(self.x + d.1 as f64, |c| h.width.pos(c.1));
        }
    }
}
