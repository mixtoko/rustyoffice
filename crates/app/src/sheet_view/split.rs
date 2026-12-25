//! Split window: the top and left panes scroll on their own, the bars between the panes can
//! be dragged, and dropping one at the edge removes it. The position lives in the sheet
//! (`Sheet::division`, saved with the file); the panes' scroll, in the view.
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
        let s = &mut self.est[i];
        if d.0 > 0. && before.0 == 0. {
            s.sy = s.y;
            s.y += d.0 as f64;
        } else if d.0 == 0. && before.0 > 0. {
            s.y = s.sy;
        }
        if d.1 > 0. && before.1 == 0. {
            s.sx = s.x;
            s.x += d.1 as f64;
        } else if d.1 == 0. && before.1 > 0. {
            s.x = s.sx;
        }
    }
    /// The mouse wheel scrolls the pane under the mouse.
    pub fn scroll_at(&mut self, (mx, my): (f32, f32), dx: f64, dy: f64) {
        let Some(h) = self.sheet() else { return };
        let mx = if h.rtl { self.mirror_x(mx) } else { mx };
        if !self.is_split() {
            return self.shift(dx, dy);
        }
        let g = self.geo(&h);
        let z = g.z as f64;
        let top = my < self.area[1] + g.header.1 + g.fixed.1;
        let left = mx < self.area[0] + g.header.0 + g.fixed.0;
        let s = &mut self.est[self.idx];
        let (mut mdx, mut mdy) = (dx, dy);
        if top && g.fixed.1 > 0. {
            s.sy = (s.sy + dy / z).clamp(0., h.height.pos(MAX_ROWS - 1));
            mdy = 0.;
        }
        if left && g.fixed.0 > 0. {
            s.sx = (s.sx + dx / z).clamp(0., h.width.pos(MAX_COLS - 1));
            mdx = 0.;
        }
        if mdx != 0. || mdy != 0. {
            self.shift(mdx, mdy);
        }
    }
}
