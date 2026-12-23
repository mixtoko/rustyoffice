//! The form controls of the sheet: how each one looks, and where it can be clicked.
use super::slicers::{cut, write};
use super::*;
use spreadsheet::controls::{Control, Kind as What, State};

const INK: u32 = 0x202020;
const EDGE: u32 = 0x808080;
const FACE: u32 = 0xF0F0F0;
/// Letters and lines of a list, in pixels at natural size.
const LETTERS: f32 = 13.;
const LINE: f32 = 17.;

/// What is being done with the controls.
#[derive(Default)]
pub struct Held {
    /// The one that has the keyboard, with its sheet; with `true` it is not used but arranged:
    /// it can be moved, resized and removed.
    pub focus: Option<(usize, usize, bool)>,
    /// The bar whose thumb is held, and where it would stay.
    pub sliding: Option<(usize, i32)>,
    /// Where the keyboard is in a list with several chosen: its place and that of the line, from 1.
    pub line: (usize, u32),
    /// The first line in view of the lists that were moved.
    tops: HashMap<(usize, usize), u32>,
}
/// A part of a control under the mouse.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    /// One of a list, from 1.
    Item(u32),
    /// Its arrows, back or forth.
    Step(i32),
    /// A bar beside its thumb.
    Page(i32),
    /// The thumb, and how far from its beginning it is held.
    Thumb(f32),
    Whole,
}
/// A bar: whether it is upright, its length, the side of its arrows and thumb, and where that is.
fn slide([_, _, w, h]: Rect, c: &Control, value: f64) -> (bool, f32, f32, f32) {
    let tall = h > w;
    let (long, side) = if tall { (h, w.min(h / 3.)) } else { (w, h.min(w / 3.)) };
    let [min, max] = [c.value[1], c.value[2]].map(f64::from);
    let k = if max > min { ((value - min) / (max - min)).clamp(0., 1.) as f32 } else { 0. };
    (tall, long, side, side + k * (long - 3. * side).max(0.))
}
/// Lines that a list shows.
fn lines_of(b: Rect, z: f32) -> u32 {
    ((b[3] / (LINE * z)) as u32).clamp(1, 200)
}
/// The side of the bar of a list, or of the arrow of a drop-down one.
fn list_side(b: Rect, z: f32) -> f32 {
    (17. * z).min(b[2] / 2.)
}

fn plate(o: &mut Vec<Command>, [x, y, w, h]: Rect, color: u32) {
    o.push(Command::Rect { x, y, w, h, color });
    o.extend(frame(x, y, w, h, 1., EDGE));
}
/// An arrow in the middle of a box: up, down, or to the sides.
fn arrow(o: &mut Vec<Command>, c: Rect, (dx, dy): (f32, f32)) {
    let (x, y, u) = (c[0] + c[2] / 2., c[1] + c[3] / 2., c[2].min(c[3]) * 0.22);
    o.push(Command::Polygon { points: vec![(x + dx * u, y + dy * u), (x + dy * u - dx * u * 0.4, y - dx * u - dy * u * 0.4), (x - dy * u - dx * u * 0.4, y + dx * u - dy * u * 0.4)], color: INK });
}

impl SheetView {
    pub(super) fn paint_control(&self, k: usize, c: &Control, b: Rect, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
        let [x, y, w, h] = b;
        let size = LETTERS * z;
        let line = LINE * z;
        // Its text, in the middle of its height.
        let mut lines = |o: &mut Vec<Command>, left: f32, center: bool| {
            let n = c.text.lines().count().clamp(1, 20);
            let up = y + ((h - n as f32 * line) / 2.).max(0.);
            for (i, t) in c.text.lines().take(n).enumerate() {
                let font = f.find("Carlito", false, false);
                let long = if center { f.shape_text(&font, t).width * size } else { 0. };
                let gap = if center { ((w - long) / 2.).max(0.) } else { 0. };
                write(f, o, t, [x + left + gap, up + i as f32 * line, (w - left - gap).max(1.), line.min(h)], false, INK, size, false);
            }
        };
        match c.kind {
            What::Check | What::Radio => {
                let side = (13. * z).min(h).min(w);
                let q = [x + 2. * z, y + (h - side) / 2., side, side];
                let state = self.workbook.control_state(self.idx, k);
                let (cx, cy) = (q[0] + side / 2., q[1] + side / 2.);
                if c.kind == What::Radio {
                    let round = |r: f32| (0..24).map(|i| (i as f32 * std::f32::consts::TAU / 24.).sin_cos()).map(|(s, c)| (cx + c * r, cy + s * r)).collect::<Vec<_>>();
                    o.push(Command::Polygon { points: round(side / 2.), color: EDGE });
                    o.push(Command::Polygon { points: round(side / 2. - 1.), color: 0xFFFFFF });
                    if state == State::On {
                        o.push(Command::Polygon { points: round(side * 0.24), color: INK });
                    }
                } else {
                    plate(o, q, if state == State::Mixed { 0xC0C0C0 } else { 0xFFFFFF });
                    if state == State::On {
                        let at = |a: f32, b: f32| (q[0] + a * side, q[1] + b * side);
                        o.push(Command::Polygon { points: vec![at(0.18, 0.5), at(0.28, 0.4), at(0.43, 0.56), at(0.74, 0.22), at(0.84, 0.32), at(0.43, 0.77)], color: INK });
                    }
                }
                lines(o, side + 6. * z, false);
            }
            What::Button => {
                plate(o, b, FACE);
                lines(o, 0., true);
            }
            What::Label => lines(o, 0., false),
            What::Group => {
                let up = line / 2.;
                o.extend(frame(x, y + up, w, (h - up).max(1.), 1., EDGE));
                let t = c.text.lines().next().unwrap_or("");
                if !t.is_empty() {
                    let font = f.find("Carlito", false, false);
                    let long = f.shape_text(&font, t).width * size;
                    let long = long.min(w - 12. * z).max(1.);
                    o.push(Command::Rect { x: x + 6. * z, y, w: long + 4. * z, h: line, color: 0xFFFFFF });
                    write(f, o, t, [x + 8. * z, y, long, line], false, INK, size, false);
                }
            }
            What::Edit => plate(o, b, 0xFFFFFF),
            What::List | What::Drop => {
                plate(o, b, 0xFFFFFF);
                let side = list_side(b, z);
                let bar = [x + w - side, y, side, h];
                let room = [x + 4. * z, y, (w - side - 6. * z).max(1.), line];
                if c.kind == What::Drop {
                    plate(o, bar, FACE);
                    arrow(o, bar, (0., 1.));
                    if let Some(t) = self.workbook.control_choice(self.idx, c).checked_sub(1).and_then(|n| self.workbook.control_items(self.idx, c, n, 1).pop()) {
                        write(f, o, &t, [room[0], y, room[2], h], false, INK, size, false);
                    }
                    return;
                }
                let n = lines_of(b, z);
                let first = self.list_top(k, c, n);
                for (i, t) in self.workbook.control_items(self.idx, c, first, n).iter().enumerate() {
                    let up = y + 1. + i as f32 * line;
                    let at = first + i as u32 + 1;
                    let on = self.workbook.control_picked(self.idx, c, at);
                    if on {
                        o.push(Command::Rect { x: x + 1., y: up, w: w - side - 1., h: line.min(h - 2.), color: 0x3875D7 });
                    }
                    write(f, o, t, [room[0], up, room[2], line.min(h)], false, if on { 0xFFFFFF } else { INK }, size, false);
                    // The one that the space bar would choose.
                    if !self.paper && c.multi && self.held.focus == Some((self.idx, k, false)) && self.held.line == (k, at) {
                        o.extend(frame(x + 1., up, w - side - 1., line.min(h - 2.), 1., if on { 0xFFFFFF } else { INK }));
                    }
                }
                plate(o, bar, FACE);
                arrow(o, [bar[0], y, side, side.min(h / 2.)], (0., -1.));
                arrow(o, [bar[0], y + h - side.min(h / 2.), side, side.min(h / 2.)], (0., 1.));
            }
            What::Spin => {
                for (up, d) in [(y, -1.), (y + h / 2., 1.)] {
                    let q = [x, up, w, h / 2.];
                    plate(o, q, FACE);
                    arrow(o, q, (0., d));
                }
            }
            What::Scroll => {
                plate(o, b, 0xE4E4E4);
                let (tall, long, side, thumb) = slide(b, c, self.bar_value(k, c));
                let part = |at: f32| if tall { [x, y + at, w, side] } else { [x + at, y, side, h] };
                let d = |s: f32| if tall { (0., s) } else { (s, 0.) };
                for (at, s) in [(0., -1.), (long - side, 1.)] {
                    plate(o, part(at), FACE);
                    arrow(o, part(at), d(s));
                }
                plate(o, part(thumb), FACE);
            }
        }
    }
    /// The first of a list that is seen: where it was left or, if not, so that the chosen one is.
    fn list_top(&self, k: usize, c: &Control, n: u32) -> u32 {
        match self.held.tops.get(&(self.idx, k)) {
            Some(t) => (*t).min(self.workbook.control_count(self.idx, c).saturating_sub(n)),
            None => self.workbook.control_choice(self.idx, c).saturating_sub(n),
        }
    }
    /// Where a bar is, or would be if it was let go of now.
    pub fn bar_value(&self, k: usize, c: &Control) -> f64 {
        match self.held.sliding {
            Some((i, n)) if i == k => n as f64,
            _ => self.workbook.control_number(self.idx, c).unwrap_or(c.value[0] as f64),
        }
    }
    /// The controls in view that take a click, where they are seen.
    pub fn control_spots(&self) -> Vec<(Rect, usize)> {
        if self.control_boxes.is_empty() {
            return vec![];
        }
        let body = self.body();
        let Some(h) = self.sheet() else { return vec![] };
        let used = |k: usize| h.controls.get(k).is_some_and(|c| !matches!(c.kind, What::Label | What::Group | What::Edit));
        self.control_boxes.iter().filter(|x| used(x.1)).filter_map(|(b, k)| Some((self.seen(cut(*b, body)?), *k))).collect()
    }
    /// The control under a point of the sheet: a box only where there is nothing in it.
    pub fn control_at(&self, x: f32, y: f32) -> Option<usize> {
        let on = |b: &Rect| x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3];
        let b = self.body();
        if self.control_boxes.is_empty() || !on(&b) {
            return None;
        }
        let h = self.sheet()?;
        let group = |k: usize| h.controls.get(k).is_some_and(|c| c.kind == What::Group);
        let v: Vec<usize> = self.control_boxes.iter().rev().filter(|c| on(&c.0)).map(|c| c.1).collect();
        v.iter().copied().find(|k| !group(*k)).or(v.first().copied())
    }
    /// Whether a point is on the edge or the title of a box, not on the cells in it.
    pub fn on_group_edge(&self, k: usize, x: f32, y: f32) -> bool {
        let Some(b) = self.control_box(k) else { return false };
        let near = 6.;
        x < b[0] + near || x > b[0] + b[2] - near || y < b[1] + LINE * self.zoom() || y > b[1] + b[3] - near
    }
    /// The control that has the keyboard, and whether it is being arranged.
    pub fn held_control(&self) -> Option<(usize, bool)> {
        let (i, k, arranged) = self.held.focus?;
        (i == self.idx && k < self.sheet()?.controls.len()).then_some((k, arranged))
    }
    fn control_box(&self, k: usize) -> Option<Rect> {
        self.control_boxes.iter().find(|c| c.1 == k).map(|c| c.0)
    }
    /// The corner that resizes the control being arranged.
    pub fn on_control_corner(&self, k: usize, x: f32, y: f32) -> bool {
        self.control_box(k).is_some_and(|b| (x - b[0] - b[2]).abs() <= HANDLE_SIZE && (y - b[1] - b[3]).abs() <= HANDLE_SIZE)
    }
    /// What part of a control is at a point.
    pub fn control_part(&self, k: usize, x: f32, y: f32) -> Part {
        let Some((b, c)) = self.control_box(k).zip(self.sheet().and_then(|h| h.controls.get(k).cloned())) else { return Part::Whole };
        let (z, at) = (self.zoom(), (x - b[0], y - b[1]));
        let half = |back: bool| Part::Step(if back { -1 } else { 1 });
        match c.kind {
            What::List if at.0 >= b[2] - list_side(b, z) => half(at.1 < b[3] / 2.),
            What::List => {
                let n = lines_of(b, z);
                let i = ((at.1 - 1.).max(0.) / (LINE * z)) as u32;
                let i = self.list_top(k, &c, n) + i.min(n - 1) + 1;
                if i <= self.workbook.control_count(self.idx, &c) { Part::Item(i) } else { Part::Whole }
            }
            // The arrow above adds.
            What::Spin => half(at.1 >= b[3] / 2.),
            What::Scroll => {
                let (tall, long, side, thumb) = slide(b, &c, self.bar_value(k, &c));
                let at = if tall { at.1 } else { at.0 };
                match at {
                    a if a < side => half(true),
                    a if a >= long - side => half(false),
                    a if a < thumb => Part::Page(-1),
                    a if a >= thumb + side => Part::Page(1),
                    a => Part::Thumb(a - thumb),
                }
            }
            _ => Part::Whole,
        }
    }
    /// Where the thumb of a bar goes with the mouse.
    pub fn slide_control(&mut self, k: usize, grab: f32, x: f32, y: f32) {
        let Some((b, c)) = self.control_box(k).zip(self.sheet().and_then(|h| h.controls.get(k).cloned())) else { return };
        let (tall, long, side, _) = slide(b, &c, 0.);
        let at = if tall { y - b[1] } else { x - b[0] } - grab - side;
        let part = (at / (long - 3. * side).max(1.)).clamp(0., 1.) as f64;
        let [min, max] = [c.value[1], c.value[2]].map(f64::from);
        self.held.sliding = Some((k, (min + part * (max - min).max(0.)).round() as i32));
    }
    /// Moves the lines of a list. `false` if they all fit.
    pub fn scroll_control(&mut self, k: usize, d: i32) -> bool {
        let Some((b, c)) = self.control_box(k).zip(self.sheet().and_then(|h| h.controls.get(k).cloned())) else { return false };
        let n = lines_of(b, self.zoom());
        let most = self.workbook.control_count(self.idx, &c).saturating_sub(n);
        if c.kind != What::List || most == 0 {
            return false;
        }
        let top = self.list_top(k, &c, n).saturating_add_signed(d).min(most);
        self.held.tops.insert((self.idx, k), top);
        true
    }
    /// After choosing one of a list: it is seen, and the rest moves only if it has to.
    pub fn show_choice(&mut self, k: usize, was: u32) {
        let Some((b, c)) = self.control_box(k).zip(self.sheet().and_then(|h| h.controls.get(k).cloned())) else { return };
        if c.kind != What::List {
            return;
        }
        let n = lines_of(b, self.zoom());
        let now = if c.multi { self.held.line.1 } else { self.workbook.control_choice(self.idx, &c) };
        let top = self.held.tops.get(&(self.idx, k)).copied().unwrap_or(was.saturating_sub(n));
        self.held.tops.insert((self.idx, k), top.clamp(now.saturating_sub(n), now.saturating_sub(1).max(now.saturating_sub(n))));
    }
    /// Where a control goes when it is dragged by `d`: on screen, and its corners.
    pub fn drag_control(&self, k: usize, size: bool, d: (f32, f32)) -> Option<(Rect, [u32; 8])> {
        let h = self.sheet()?;
        let c = self.control_box(k)?;
        let z = self.geo(&h).z;
        let mut r = spreadsheet::controls::place(&h, h.controls.get(k)?);
        let i = if size { 2 } else { 0 };
        let least = if size { 12. } else { 0. };
        let to = |v: f64, d: f32| (v + (d / z) as f64).max(least);
        let (x, y) = (to(r[i], d.0), to(r[i + 1], d.1));
        let moved = ((x - r[i]) as f32 * z, (y - r[i + 1]) as f32 * z);
        (r[i], r[i + 1]) = (x, y);
        let seen = if size { [c[0], c[1], c[2] + moved.0, c[3] + moved.1] } else { [c[0] + moved.0, c[1] + moved.1, c[2], c[3]] };
        Some((seen, spreadsheet::controls::corners(&h, r)))
    }
    /// Scrolls just enough for a control to be seen.
    pub fn reveal_control(&mut self, k: usize) {
        let Some(h) = self.sheet() else { return };
        if let Some(c) = h.controls.get(k) {
            self.reveal_box(&h, spreadsheet::controls::place(&h, c));
        }
    }
    /// The frame of the control that has the keyboard.
    pub(super) fn paint_held(&self, k: usize, [x, y, w, h]: Rect, o: &mut Vec<Command>, t: &Theme) {
        match self.held_control() {
            Some((i, true)) if i == k => {
                o.extend(frame(x - 1., y - 1., w + 2., h + 2., 2., t.accent));
                let (x, y) = (x + w - HANDLE_SIZE / 2., y + h - HANDLE_SIZE / 2.);
                o.push(Command::Rect { x: x - 1., y: y - 1., w: HANDLE_SIZE + 2., h: HANDLE_SIZE + 2., color: 0xFFFFFF });
                o.push(Command::Rect { x, y, w: HANDLE_SIZE, h: HANDLE_SIZE, color: t.accent });
            }
            Some((i, false)) if i == k => o.extend(frame(x - 1., y - 1., w + 2., h + 2., 1., t.accent)),
            _ => {}
        }
    }
}
