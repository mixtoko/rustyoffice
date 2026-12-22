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
                let side = (17. * z).min(w / 2.);
                let bar = [x + w - side, y, side, h];
                let chosen = self.workbook.control_choice(self.idx, c);
                let room = [x + 4. * z, y, (w - side - 6. * z).max(1.), line];
                if c.kind == What::Drop {
                    plate(o, bar, FACE);
                    arrow(o, bar, (0., 1.));
                    if let Some(t) = chosen.checked_sub(1).and_then(|n| self.workbook.control_items(self.idx, c, n, 1).pop()) {
                        write(f, o, &t, [room[0], y, room[2], h], false, INK, size, false);
                    }
                    return;
                }
                let n = ((h / line) as u32).clamp(1, 200);
                // The chosen one is always in view.
                let first = chosen.saturating_sub(n);
                for (i, t) in self.workbook.control_items(self.idx, c, first, n).iter().enumerate() {
                    let up = y + 1. + i as f32 * line;
                    let on = first + i as u32 + 1 == chosen;
                    if on {
                        o.push(Command::Rect { x: x + 1., y: up, w: w - side - 1., h: line.min(h - 2.), color: 0x3875D7 });
                    }
                    write(f, o, t, [room[0], up, room[2], line.min(h)], false, if on { 0xFFFFFF } else { INK }, size, false);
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
                let tall = h > w;
                let (long, side) = if tall { (h, w.min(h / 3.)) } else { (w, h.min(w / 3.)) };
                let part = |at: f32| if tall { [x, y + at, w, side] } else { [x + at, y, side, h] };
                let d = |s: f32| if tall { (0., s) } else { (s, 0.) };
                for (at, s) in [(0., -1.), (long - side, 1.)] {
                    plate(o, part(at), FACE);
                    arrow(o, part(at), d(s));
                }
                let [val, min, max] = c.value.map(f64::from);
                let val = self.workbook.control_number(self.idx, c).unwrap_or(val);
                let k = if max > min { ((val - min) / (max - min)).clamp(0., 1.) as f32 } else { 0. };
                plate(o, part(side + k * (long - 3. * side).max(0.)), FACE);
            }
        }
    }
    /// The controls in view that take a click, where they are seen.
    pub fn control_spots(&self) -> Vec<(Rect, usize)> {
        if self.control_boxes.is_empty() {
            return vec![];
        }
        let body = self.body();
        self.control_boxes.iter().filter_map(|(b, k)| Some((self.seen(cut(*b, body)?), *k))).collect()
    }
}
