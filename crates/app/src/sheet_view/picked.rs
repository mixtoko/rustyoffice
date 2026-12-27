//! What is chosen of the objects and controls over the cells: one or several, where they can be
//! held, and where they would go.
use ooxml::light_sort::LightSort as _;
use super::*;
use spreadsheet::objects_many::{around, Item};

/// The side of the frame that is held, for each axis: -1 the first, 1 the last. With neither, it
/// is moved.
pub type Grip = (i8, i8);
const GRIPS: [Grip; 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

/// What is held to turn a shape or a picture, above its frame and turned with it, and how far.
pub const TURNS: Grip = (0, -2);
const AWAY: f32 = 20.;
/// The ends of a line, that it has instead of a frame.
pub const ENDS: [Grip; 2] = [(2, 0), (3, 0)];
/// Which end of a line is held.
pub fn end_of(g: Grip) -> Option<usize> {
    ENDS.iter().position(|e| *e == g)
}

/// What there is besides `SheetView::selected` and the control being arranged.
#[derive(Default)]
pub struct Picked {
    /// They count while one of them is still the chosen one, and there are as many things.
    several: Vec<Item>,
    of: (usize, usize),
    /// The frame around them in each part of the window, and that part.
    frames: Vec<(Rect, Rect)>,
    /// Where they would land when released, in pixels of the sheet, and how much each is turned.
    pub ghosts: Vec<([f64; 4], f32)>,
    /// The ends of a line that is being drawn, in pixels of the sheet.
    pub line: Option<((f64, f64), (f64, f64))>,
    /// Where it can be glued, near the mouse.
    pub sites: Vec<(f64, f64)>,
    /// The ends of the line that is chosen in each part of the window, and that part.
    ends: Vec<([(f32, f32); 2], Rect)>,
}

impl SheetView {
    fn things(&self) -> (usize, usize) {
        (self.idx, self.workbook.sheets.get(self.idx).map_or(0, |h| h.objects.len() * 100_000 + h.controls.len()))
    }
    /// The line that is chosen, alone.
    pub fn lone_line(&self) -> Option<usize> {
        let [Item::Object(k)] = self.picks()[..] else { return None };
        matches!(&self.workbook.sheets.get(self.idx)?.objects.get(k)?.content, Content::Shape(s) if s.line).then_some(k)
    }
    /// How near of something, in pixels of the sheet, is on it for who draws a line.
    pub fn sticks(&self) -> f64 {
        10. / f64::from(self.zoom())
    }
    /// The one that was chosen last.
    pub fn main_pick(&self) -> Option<Item> {
        match self.selected {
            Some(k) => (k < self.workbook.sheets.get(self.idx)?.objects.len()).then_some(Item::Object(k)),
            None => self.held_control().filter(|c| c.1).map(|c| Item::Control(c.0)),
        }
    }
    /// All that are chosen, the last one at the end.
    pub fn picks(&self) -> Vec<Item> {
        let Some(m) = self.main_pick() else { return vec![] };
        if self.picked.several.contains(&m) && self.picked.of == self.things() { self.picked.several.clone() } else { vec![m] }
    }
    /// Chooses these, and nothing else.
    pub fn pick(&mut self, v: Vec<Item>) {
        self.selected = None;
        if self.held.focus.is_some_and(|f| f.2) {
            self.held.focus = None;
        }
        match v.last() {
            Some(Item::Object(k)) => self.selected = Some(*k),
            Some(Item::Control(k)) => {
                self.held.focus = Some((self.idx, *k, true));
                self.held.sliding = None;
            }
            None => {}
        }
        self.picked.of = self.things();
        self.picked.several = v;
    }
    /// Whether that control is a document inside of the sheet.
    pub fn is_object(&self, k: usize) -> bool {
        self.workbook.sheets.get(self.idx).and_then(|h| h.controls.get(k)).is_some_and(|c| c.kind == spreadsheet::controls::Kind::Object)
    }
    /// Whether it is only seen, and a click chooses it: an object or a line to sign on.
    pub fn is_picture(&self, k: usize) -> bool {
        self.workbook.sheets.get(self.idx).and_then(|h| h.controls.get(k)).is_some_and(|c| c.kind.is_picture())
    }
    /// Everything that is seen over the cells, from the back to the front.
    pub fn all_items(&self) -> Vec<Item> {
        let Some(h) = self.workbook.sheets.get(self.idx) else { return vec![] };
        (0..h.objects.len()).filter(|k| !h.objects[*k].hidden).map(Item::Object).chain((0..h.controls.len()).map(Item::Control)).collect()
    }
    /// The box around some, in pixels of the sheet.
    pub fn box_of(&self, v: &[Item]) -> Option<[f64; 4]> {
        let h = self.workbook.sheets.get(self.idx)?;
        around(v.iter().filter_map(|x| h.item_box(*x)))
    }
    /// What there is under a point. A box with cells in it, only by its edge.
    pub fn item_at(&self, x: f32, y: f32) -> Option<Item> {
        self.item_below(x, y, None)
    }
    /// Whether that one is under a point.
    pub fn holds(&self, i: Item, x: f32, y: f32) -> bool {
        match i {
            Item::Object(k) => self.bboxes.iter().any(|b| b.1 == k && b.holds(x, y)),
            Item::Control(k) => self.control_boxes.iter().any(|b| b.1 == k && b.holds(x, y)),
        }
    }
    /// The same under `top`, if it is one of them. The controls are always in front.
    pub fn item_below(&self, x: f32, y: f32, top: Option<Item>) -> Option<Item> {
        if let Some(Item::Object(k)) = top {
            return self.bboxes.iter().rev().filter(|b| b.1 < k).find(|b| b.holds(x, y)).map(|b| Item::Object(b.1));
        }
        if top.is_some() {
            return self.object_at(x, y).map(Item::Object);
        }
        let boxed = |k: usize| self.workbook.sheets[self.idx].controls.get(k).is_some_and(|c| c.kind == spreadsheet::controls::Kind::Group);
        let control = self.control_at(x, y).filter(|k| !boxed(*k) || self.on_group_edge(*k, x, y));
        control.map(Item::Control).or_else(|| self.object_at(x, y).map(Item::Object))
    }
    /// How much something is turned over the cells, as the sheet has it: from right to left it is
    /// seen the other way round, as all of it.
    pub fn leans(&self, i: Item) -> f32 {
        let Some((h, k)) = self.workbook.sheets.get(self.idx).zip(i.object()) else { return 0. };
        let turn = h.objects.get(k).and_then(|o| o.content.turn()).unwrap_or(0.);
        if h.rtl { -turn } else { turn }
    }
    /// The same of all that is chosen: several stand level.
    pub fn lean(&self) -> f32 {
        if let [i] = self.picks()[..] { self.leans(i) } else { 0. }
    }
    /// What is chosen alone, if it can be turned, and how much it is.
    pub fn turnable(&self) -> Option<(usize, f32)> {
        let [Item::Object(k)] = self.picks()[..] else { return None };
        Some((k, self.workbook.sheets.get(self.idx)?.objects.get(k)?.content.turn()?))
    }
    /// Several that can be turned all together.
    pub fn turnable_together(&self) -> Option<Vec<usize>> {
        let (v, h) = (self.picks(), self.workbook.sheets.get(self.idx)?);
        let v: Vec<usize> = v.iter().map(|i| i.object()).collect::<Option<_>>()?;
        (v.len() > 1 && v.iter().all(|k| h.objects.get(*k).is_some_and(|o| o.content.turns_with_others()))).then_some(v)
    }
    fn turns(&self) -> bool {
        self.lone_line().is_none() && self.turnable().is_some() || self.turnable_together().is_some()
    }
    /// The angle that leaves the handle that turns towards a point: whole degrees, or every 15.
    pub fn angle_to(&self, x: f32, y: f32, coarse: bool) -> Option<f32> {
        let b = self.picked.frames.iter().find(|f| inside(f.1, x, y)).or(self.picked.frames.first())?.0;
        let turn = crate::ui::angle_to(b, x, y, coarse);
        Some(if self.rtl() { (-turn).rem_euclid(360.) } else { turn })
    }
    /// The handle of what is chosen that is under a point.
    pub fn grip_at(&self, x: f32, y: f32) -> Option<Grip> {
        if !inside(self.body(), x, y) {
            return None;
        }
        let near = HANDLE_SIZE / 2. + 2.;
        if !self.picked.ends.is_empty() {
            let on = |p: (f32, f32)| (x - p.0).abs() <= near && (y - p.1).abs() <= near;
            return self.picked.ends.iter().filter(|e| inside(e.1, x, y)).find_map(|(e, _)| (0..2).rev().find(|k| on(e[*k]))).map(|k| ENDS[k]);
        }
        let turn = self.lean();
        if self.turns() {
            let far = |b: &Rect| (turning(*b, turn).0 - x).hypot(turning(*b, turn).1 - y);
            if self.picked.frames.iter().any(|f| inside(f.1, x, y) && far(&f.0) <= near + 1.) {
                return Some(TURNS);
            }
        }
        self.picked.frames.iter().filter(|f| inside(f.1, x, y)).find_map(|(b, _)| handles(*b, turn).rev().find(|(_, (px, py))| (x - px).abs() <= near && (y - py).abs() <= near).map(|h| h.0))
    }
    /// Where what is chosen goes when it is dragged by `d`, in pixels of the sheet. With `keep`,
    /// a corner keeps the proportion.
    pub fn drag_items(&self, grip: Grip, d: (f32, f32), keep: bool) -> Vec<(Item, [f64; 4])> {
        self.drag_along(grip, d, keep, false)
    }
    /// The same with the mouse; `centered`, it grows from its centre. What is turned grows along
    /// its own sides.
    pub fn drag_from(&self, grip: Grip, d: (f32, f32), keep: bool, centered: bool) -> Vec<(Item, [f64; 4])> {
        self.drag_along(grip, if grip == (0, 0) { d } else { turned(d, (0., 0.), -self.lean()) }, keep, centered)
    }
    fn drag_along(&self, grip: Grip, d: (f32, f32), keep: bool, centered: bool) -> Vec<(Item, [f64; 4])> {
        let mut to = self.drag_level(grip, d, keep, centered);
        let lean = self.lean();
        if let (true, Some(b), [(_, n)]) = (grip != (0, 0) && lean != 0., self.box_of(&self.picks()), &mut to[..]) {
            // The side or the corner in front stays where it is seen.
            let (dx, dy) = (n[0] + n[2] / 2. - b[0] - b[2] / 2., n[1] + n[3] / 2. - b[1] - b[3] / 2.);
            let (sin, cos) = f64::from(lean).to_radians().sin_cos();
            n[0] += dx * cos - dy * sin - dx;
            n[1] += dx * sin + dy * cos - dy;
        }
        to
    }
    fn drag_level(&self, (gx, gy): Grip, d: (f32, f32), keep: bool, centered: bool) -> Vec<(Item, [f64; 4])> {
        let v = self.picks();
        let (Some(h), Some([x, y, w, t])) = (self.sheet(), self.box_of(&v)) else { return vec![] };
        let z = f64::from(self.geo(&h).z);
        let d = (f64::from(d.0) / z, f64::from(d.1) / z);
        if (gx, gy) == (0, 0) {
            let (dx, dy) = (d.0.max(-x), d.1.max(-y));
            return v.iter().filter_map(|i| h.item_box(*i).map(|b| (*i, [b[0] + dx, b[1] + dy, b[2], b[3]]))).collect();
        }
        // From the centre, what is dragged on one side also happens on the other, up to the
        // beginning of the sheet.
        let d = if centered { ((d.0 * f64::from(gx)).min(x) * f64::from(gx) * 2., (d.1 * f64::from(gy)).min(y) * f64::from(gy) * 2.) } else { d };
        // Not smaller than can be held, unless it was already.
        let side = |len: f64, begin: f64, g: i8, d: f64| match g {
            1 => (len + d).max(len.min(12.)),
            -1 => (len - if centered { d } else { d.max(-begin) }).max(len.min(12.)),
            _ => len,
        };
        let (mut nw, mut nt) = (side(w, x, gx, d.0), side(t, y, gy, d.1));
        if keep && gx != 0 && gy != 0 && w > 0. && t > 0. {
            let k = if (nw / w - 1.).abs() > (nt / t - 1.).abs() { nw / w } else { nt / t };
            // What grows to the beginning of the sheet stops there.
            let k = if centered { k.min(1. + 2. * x / w).min(1. + 2. * y / t) } else { k };
            let k = if centered { k } else { k.min(if gx < 0 { (x + w) / w } else { f64::MAX }).min(if gy < 0 { (y + t) / t } else { f64::MAX }) };
            (nw, nt) = (w * k, t * k);
        } else if keep && (gx == 0) != (gy == 0) && w > 0. && t > 0. {
            // From a side, the other two grow evenly.
            let k = if gx != 0 { nw / w } else { nt / t };
            let k = if gx != 0 { k.min(1. + 2. * y / t) } else { k.min(1. + 2. * x / w) };
            let to = [if gx == 0 || centered { x - w * (k - 1.) / 2. } else if gx < 0 { x + w - w * k } else { x }, if gy == 0 || centered { y - t * (k - 1.) / 2. } else if gy < 0 { y + t - t * k } else { y }];
            return self.fit_items(&v, [to[0], to[1], w * k, t * k]);
        }
        if centered {
            return self.fit_items(&v, [x - (nw - w) / 2., y - (nt - t) / 2., nw, nt]);
        }
        let begin = [if gx < 0 { x + w - nw } else { x }, if gy < 0 { y + t - nt } else { y }];
        self.fit_items(&v, [begin[0], begin[1], nw, nt])
    }
    /// What some would be if the box around them were that one.
    pub fn fit_items(&self, v: &[Item], to: [f64; 4]) -> Vec<(Item, [f64; 4])> {
        let (Some(h), Some([x, y, w, t])) = (self.sheet(), self.box_of(v)) else { return vec![] };
        if v.len() == 1 {
            return vec![(v[0], to)];
        }
        let (sx, sy) = (if w > 0. { to[2] / w } else { 1. }, if t > 0. { to[3] / t } else { 1. });
        v.iter().filter_map(|i| h.item_box(*i).map(|b| (*i, [to[0] + (b[0] - x) * sx, to[1] + (b[1] - y) * sy, b[2] * sx, b[3] * sy]))).collect()
    }
    /// What is whole inside of a box of the screen, from the back to the front.
    pub fn items_inside(&self, [x, y, w, h]: Rect) -> Vec<Item> {
        let on = |b: &Rect| b[0] >= x - 0.5 && b[1] >= y - 0.5 && b[0] + b[2] <= x + w + 0.5 && b[1] + b[3] <= y + h + 0.5;
        let mut v: Vec<Item> = self.bboxes.iter().filter(|b| on(&b.seen())).map(|b| Item::Object(b.1)).chain(self.control_boxes.iter().filter(|b| on(&b.0)).map(|b| Item::Control(b.1))).collect();
        // In a frozen part and beside it there are two of each.
        v.light_sort();
        v.dedup();
        v
    }
    /// The one that follows with the keyboard, and it is seen.
    pub fn next_item(&mut self, back: bool) {
        let v = self.all_items();
        let Some(at) = self.main_pick().and_then(|m| v.iter().position(|x| *x == m)) else { return };
        let to = v[(at + if back { v.len() - 1 } else { 1 }) % v.len()];
        self.pick(vec![to]);
        self.reveal_picks();
    }
    pub fn reveal_picks(&mut self) {
        if let Some((h, b)) = self.sheet().zip(self.box_of(&self.picks())) {
            self.reveal_box(&h, b);
        }
    }
    /// They drawn together, with the corner of the box around them at the origin, and its size.
    pub fn drawn_items(&mut self, items: &[Item], f: &mut Fonts) -> (Vec<Command>, f32, f32) {
        let mut o = vec![];
        let (Some(h), Some([x, y, w, t])) = (self.sheet(), self.box_of(items)) else { return (o, 0., 0.) };
        let mut v = items.to_vec();
        v.light_sort();
        for i in v {
            let Some(b) = h.item_box(i) else { continue };
            let b = [(b[0] - x) as f32, (b[1] - y) as f32, b[2] as f32, b[3] as f32];
            match i {
                Item::Object(k) => self.object(k, &h.objects[k].content, b, 1., f, &mut o),
                Item::Control(k) => self.paint_control(k, &h.controls[k], b, 1., f, &mut o),
            }
        }
        (o, w as f32, t as f32)
    }
    pub(super) fn forget_frames(&mut self) {
        self.picked.frames.clear();
        self.picked.ends.clear();
    }
    /// The frames of what is chosen and where it would go. `xd` and `yd` say where a pixel of the
    /// sheet is on the screen.
    pub(super) fn paint_picks(&mut self, h: &Sheet, xd: &dyn Fn(f64) -> f32, yd: &dyn Fn(f64) -> f32, [x0, y0, x1, y1]: Rect, o: &mut Vec<Command>, t: &Theme) {
        let on = |b: [f64; 4]| {
            let (x, y) = (xd(b[0]), yd(b[1]));
            [x, y, xd(b[0] + b[2]) - x, yd(b[1] + b[3]) - y]
        };
        let seen = |b: &Rect| b[0] - HANDLE_SIZE <= x1 && b[1] - HANDLE_SIZE <= y1 && b[0] + b[2] + HANDLE_SIZE >= x0 && b[1] + b[3] + HANDLE_SIZE >= y0;
        for (b, turn) in self.picked.ghosts.iter().map(|b| (on(b.0), b.1)).filter(|b| seen(&around_turned(b.0, b.1))) {
            if turn == 0. {
                o.push(Command::Overlay { x: b[0], y: b[1], w: b[2], h: b[3], color: t.accent, alpha: 0.12 });
            }
            outline(o, b, turn, 1.5, t.accent);
        }
        if let Some((a, b)) = self.picked.line {
            o.push(Command::Line { x0: xd(a.0), y0: yd(a.1), x1: xd(b.0), y1: yd(b.1), thickness: 1.5, color: t.accent, dash: render::Dash::Solid });
        }
        for (x, y) in self.picked.sites.iter().map(|p| (xd(p.0), yd(p.1))) {
            o.push(Command::Rect { x: x - 3., y: y - 3., w: 6., h: 6., color: 0xD9622B });
        }
        if let Some(ends) = self.lone_line().and_then(|k| h.line_ends(k)) {
            let ends = ends.map(|p| (xd(p.0), yd(p.1)));
            for (x, y) in ends {
                handle(o, x, y, t.accent);
            }
            self.picked.ends.push((ends, [x0, y0, x1 - x0, y1 - y0]));
            return;
        }
        let v = self.picks();
        let boxes: Vec<([f64; 4], f32)> = v.iter().filter_map(|i| Some((h.item_box(*i)?, self.leans(*i)))).collect();
        let wider = |[x, y, w, h]: Rect| [x - 1., y - 1., w + 2., h + 2.];
        if boxes.len() > 1 {
            for (b, turn) in boxes.iter().map(|b| (on(b.0), b.1)).filter(|b| seen(&around_turned(b.0, b.1))) {
                outline(o, wider(b), turn, 1., t.accent);
            }
        }
        let turn = self.lean();
        let Some(b) = around(boxes.into_iter().map(|b| b.0)).map(on).filter(|b| seen(&around_turned(*b, turn))) else { return };
        outline(o, wider(b), turn, 2., t.accent);
        for (_, (x, y)) in handles(b, turn) {
            handle(o, x, y, t.accent);
        }
        if self.turns() {
            let (x, y) = turning(b, turn);
            let edge = turned((b[0] + b[2] / 2., b[1]), (b[0] + b[2] / 2., b[1] + b[3] / 2.), turn);
            o.push(Command::Line { x0: edge.0, y0: edge.1, x1: x, y1: y, thickness: 1., color: t.accent, dash: render::Dash::Solid });
            for (r, color) in [(HANDLE_SIZE / 2. + 1.5, 0xFFFFFF), (HANDLE_SIZE / 2., t.accent)] {
                o.push(Command::Polygon { points: (0..16).map(|k| (k as f32 * std::f32::consts::TAU / 16.).sin_cos()).map(|(s, k)| (x + r * k, y + r * s)).collect(), color });
            }
        }
        self.picked.frames.push((b, [x0, y0, x1 - x0, y1 - y0]));
    }
}
fn handle(o: &mut Vec<Command>, x: f32, y: f32, color: u32) {
    let (x, y) = (x - HANDLE_SIZE / 2., y - HANDLE_SIZE / 2.);
    o.push(Command::Rect { x: x - 1., y: y - 1., w: HANDLE_SIZE + 2., h: HANDLE_SIZE + 2., color: 0xFFFFFF });
    o.push(Command::Rect { x, y, w: HANDLE_SIZE, h: HANDLE_SIZE, color });
}
fn turning([x, y, w, h]: Rect, turn: f32) -> (f32, f32) {
    turned((x + w / 2., y - AWAY), (x + w / 2., y + h / 2.), turn)
}
/// The outline of a box, turned as it is.
fn outline(o: &mut Vec<Command>, b: Rect, turn: f32, thickness: f32, color: u32) {
    let [x, y, w, h] = b;
    if turn == 0. {
        return o.extend(frame(x, y, w, h, thickness, color));
    }
    let p = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|p| turned(p, (x + w / 2., y + h / 2.), turn));
    o.extend((0..4).map(|k| (p[k], p[(k + 1) % 4])).map(|(a, b)| Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness, color, dash: render::Dash::Solid }));
}
/// The handles of a frame that is turned, and where they are. In a small one, only those that fit; the last
/// corner always is.
fn handles([x, y, w, h]: Rect, turn: f32) -> impl DoubleEndedIterator<Item = (Grip, (f32, f32))> {
    let room = 3. * HANDLE_SIZE;
    // Those of a line that goes straight are at its ends: between them it is moved.
    let fits = move |(gx, gy): Grip| (gx, gy) == (1, 1) || !(h < 1. && gx == 0 || w < 1. && gy == 0) && (gx == 1 || w >= if gx == 0 { 2. * room } else { room }) && (gy == 1 || h >= if gy == 0 { 2. * room } else { room });
    let at = |g: i8, a: f32, len: f32| a + len * f32::from(g + 1) / 2.;
    GRIPS.into_iter().filter(move |g| fits(*g)).map(move |g| (g, turned((at(g.0, x, w), at(g.1, y, h)), (x + w / 2., y + h / 2.), turn)))
}
