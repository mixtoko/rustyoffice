//! Several shapes sized and turned together by the handles of the box around them, and what Shift,
//! Alt and Ctrl do while dragging: keep proportions or right angles, grow from the centre, copy.
use super::mouse::{resized_box, ROTATION_HANDLE};
use super::*;
use super::stroke::Herr;
use render::Dash;

/// The box around several boxes.
pub(super) fn around(v: impl Iterator<Item = [f32; 4]>) -> Option<[f32; 4]> {
    v.map(|c| [c[0], c[1], c[0] + c[2], c[1] + c[3]]).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).map(|c| [c[0], c[1], c[2] - c[0], c[3] - c[1]])
}
/// The box a turned shape takes up.
pub(super) fn extent(c: [f32; 4], rotation: f32) -> [f32; 4] {
    if rotation == 0. {
        return c;
    }
    let (s, k) = rotation.to_radians().sin_cos();
    let (w, h) = (c[2] * k.abs() + c[3] * s.abs(), c[2] * s.abs() + c[3] * k.abs());
    [c[0] + (c[2] - w) / 2., c[1] + (c[3] - h) / 2., w, h]
}
/// Where a shape ends up when the box `a` around it becomes `b`.
fn carried(c: [f32; 4], rotation: f32, a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let (kx, ky) = (if a[2] > 0.01 { b[2] / a[2] } else { 1. }, if a[3] > 0.01 { b[3] / a[3] } else { 1. });
    // A turned shape grows along its own sides.
    let (s, k) = rotation.to_radians().sin_cos();
    let (w, h) = (c[2] * (kx * k * k + ky * s * s), c[3] * (ky * k * k + kx * s * s));
    let (cx, cy) = (b[0] + (c[0] + c[2] / 2. - a[0]) * kx, b[1] + (c[1] + c[3] / 2. - a[1]) * ky);
    [cx - w / 2., cy - h / 2., w, h]
}
/// Where a drag ends with Shift: a square box, or a line in steps of 45 degrees.
pub(in crate::ui) fn straight(from: (f32, f32), p: (f32, f32), linear: bool) -> (f32, f32) {
    let (dx, dy) = (p.0 - from.0, p.1 - from.1);
    if linear {
        let step = std::f32::consts::FRAC_PI_4;
        let a = (dy.atan2(dx) / step).round() * step;
        // The end stays level with the mouse.
        let l = dx * a.cos() + dy * a.sin();
        return (from.0 + l * a.cos(), from.1 + l * a.sin());
    }
    let l = dx.abs().max(dy.abs());
    (from.0 + l.copysign(dx), from.1 + l.copysign(dy))
}
/// `resized_box`, or the same on both sides of the centre.
pub(super) fn resized(c: [f32; 4], handle: u8, d: (f32, f32), ratio: bool, centered: bool) -> [f32; 4] {
    if !centered {
        return resized_box(c, handle, d, ratio);
    }
    let [_, _, w, h] = resized_box(c, handle, (d.0 * 2., d.1 * 2.), ratio);
    [c[0] + (c[2] - w) / 2., c[1] + (c[3] - h) / 2., w, h]
}

impl SlidesView {
    /// Shapes chosen when there are several, with their box and turn.
    fn together(&self) -> Vec<(u32, [f32; 4], f32)> {
        if self.sel.len() < 2 || self.text.is_some() || self.editor.is_none() || self.editing_points() {
            return vec![];
        }
        self.sel.iter().filter_map(|id| self.shape(*id)).map(|f| (f.id, f.bbox, f.rotation)).collect()
    }
    fn box_of_all(&self) -> Option<[f32; 4]> {
        let v = self.together();
        around(v.iter().map(|f| extent(f.1, f.2)))
    }
    /// The eight handles of a box and the one that turns it, on the screen.
    fn box_handles(&self, [x, y, w, h]: [f32; 4]) -> [(f32, f32); 9] {
        let up = 22. / self.position.k.max(0.01);
        [(x, y), (x + w / 2., y), (x + w, y), (x + w, y + h / 2.), (x + w, y + h), (x + w / 2., y + h), (x, y + h), (x, y + h / 2.), (x + w / 2., y - up)].map(|p| self.to_screen(None, p))
    }
    /// Whether all of what is chosen can turn: tables do not.
    fn all_turn(&self) -> bool {
        self.sel.iter().filter_map(|id| self.shape(*id)).all(|f| f.cells.is_empty())
    }
    /// Taking a handle of the box around several shapes, at a point of the screen.
    pub(super) fn together_grip(&self, x: f32, y: f32) -> Option<Gesture> {
        let box0 = self.box_of_all().filter(|_| !self.all_held())?;
        let k = self.box_handles(box0).iter().position(|p| (p.0 - x).abs() <= 6. && (p.1 - y).abs() <= 6.)?;
        if k == 8 {
            return self.all_turn().then_some(Gesture::TurnAll { box0, g: 0. });
        }
        if self.extra.mods.ctrl {
            if let Some(g) = self.slant_grip(k as u8, x, y) {
                return Some(g);
            }
        }
        Some(Gesture::SizeAll { handle: k as u8, box0, bbox: box0, from: self.to_slide(x, y) })
    }
    pub(super) fn together_drag(&mut self, sx: f32, sy: f32) -> Cursor {
        let m = self.extra.mods;
        match self.gesture {
            Gesture::SizeAll { handle, box0, from, .. } => {
                let bbox = self.snap_box(resized(box0, handle, (sx - from.0, sy - from.1), m.shift, m.alt), handle);
                self.gesture = Gesture::SizeAll { handle, box0, bbox, from };
                Cursor::Crosshair
            }
            Gesture::TurnAll { box0, .. } => {
                let (cx, cy) = (box0[0] + box0[2] / 2., box0[1] + box0[3] / 2.);
                let step = if m.shift || self.grid() { 15. } else { 1. };
                let g = ((sx - cx).atan2(cy - sy).to_degrees() / step).round() * step;
                self.gesture = Gesture::TurnAll { box0, g };
                Cursor::Hand
            }
            _ => Cursor::Arrow,
        }
    }
    /// Where each shape goes with the gesture under way.
    pub(super) fn together_now(&self) -> Vec<(u32, [f32; 4], f32)> {
        let mut v = self.together();
        match self.gesture {
            Gesture::SizeAll { box0, bbox, .. } => v.iter_mut().for_each(|f| f.1 = carried(f.1, f.2, box0, bbox)),
            Gesture::TurnAll { box0, g } => {
                let c = (box0[0] + box0[2] / 2., box0[1] + box0[3] / 2.);
                let (s, k) = g.to_radians().sin_cos();
                for f in &mut v {
                    let (dx, dy) = (f.1[0] + f.1[2] / 2. - c.0, f.1[1] + f.1[3] / 2. - c.1);
                    f.1[0] = c.0 + dx * k - dy * s - f.1[2] / 2.;
                    f.1[1] = c.1 + dx * s + dy * k - f.1[3] / 2.;
                    f.2 = (f.2 + g).rem_euclid(360.);
                }
            }
            _ => {}
        }
        v
    }
    /// The box around several shapes with its handles, moved by `d` while they are.
    pub(super) fn together_marks(&self, o: &mut Vec<Command>, d: (f32, f32), t: &Theme) {
        let line = |o: &mut Vec<Command>, a: (f32, f32), b: (f32, f32), dash: Dash| o.push(Command::Line { x0: a.0, y0: a.1, x1: b.0, y1: b.1, thickness: 1.2, color: t.accent, dash });
        match self.gesture {
            Gesture::SizeAll { .. } | Gesture::TurnAll { .. } => {
                for (id, [x, y, w, h], g) in self.together_now() {
                    let Some(f) = self.shape(id) else { continue };
                    let now = ShapeView { bbox: [x, y, w, h], rotation: g, flip: f.flip, ..Default::default() };
                    let p = |x: f32, y: f32| self.to_screen(Some(&now), (x, y));
                    if f.line && f.connector_preset.is_none() {
                        let (a, b) = if f.flip.0 == f.flip.1 { ((x, y), (x + w, y + h)) } else { ((x + w, y), (x, y + h)) };
                        line(o, p(a.0, a.1), p(b.0, b.1), Dash::Dashed);
                        continue;
                    }
                    let c = [p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)];
                    for k in 0..4 {
                        line(o, c[k], c[(k + 1) % 4], Dash::Dashed);
                    }
                }
            }
            Gesture::Nothing | Gesture::Move { .. } => {
                let Some(c) = self.box_of_all() else { return };
                let hs = self.box_handles([c[0] + d.0, c[1] + d.1, c[2], c[3]]);
                if self.all_held() {
                    return protect::marks(o, &hs[..8], t);
                }
                for (px, py) in &hs[..8] {
                    o.push(Command::Rect { x: px - 4., y: py - 4., w: 8., h: 8., color: t.accent });
                    o.push(Command::Rect { x: px - 3., y: py - 3., w: 6., h: 6., color: 0xFFFFFF });
                }
                if self.all_turn() {
                    line(o, hs[1], hs[8], Dash::Solid);
                    o.push(Command::Polygon { points: paint::circle(hs[8].0, hs[8].1, 5.), color: t.accent });
                    o.push(Command::Polygon { points: paint::circle(hs[8].0, hs[8].1, 3.5), color: 0xFFFFFF });
                }
            }
            _ => {}
        }
    }
    /// Cursor over a handle of the box around several shapes.
    pub(super) fn together_cursor(&self, x: f32, y: f32) -> Option<Cursor> {
        Some(match self.together_grip(x, y)? {
            Gesture::SizeAll { handle, .. } if handle % 4 == 1 => Cursor::RowResize,
            Gesture::SizeAll { handle, .. } if handle % 4 == 3 => Cursor::ColResize,
            Gesture::SizeAll { .. } => Cursor::Crosshair,
            _ => Cursor::Hand,
        })
    }
    /// What is being drawn, from its first corner to the last; with Alt, from its centre.
    pub(super) fn created(&self, from: (f32, f32), until: (f32, f32)) -> ((f32, f32), (f32, f32)) {
        if self.extra.mods.alt && self.tool() != Some(Herr::Connector) {
            return ((2. * from.0 - until.0, 2. * from.1 - until.1), until);
        }
        (from, until)
    }
}

impl App {
    /// Shift, Alt or Ctrl pressed or let go in the middle of a drag.
    pub(in crate::ui) fn slides_modifiers(&mut self, m: Mods) {
        let (x, y) = self.mouse;
        let Some(v) = self.slides() else { return };
        v.extra.mods = m;
        if matches!(v.gesture, Gesture::Size { .. } | Gesture::SizeAll { .. } | Gesture::TurnAll { .. } | Gesture::Create { .. } | Gesture::Move { .. } | Gesture::Endpoint { .. } | Gesture::Slant { .. }) {
            self.slides_drag(x, y);
        }
    }
    pub(super) fn together_release(&mut self, g: Gesture) {
        let Some(v) = self.slides() else { return };
        let turn = match g {
            Gesture::SizeAll { box0, bbox, .. } if box0 != bbox => false,
            Gesture::TurnAll { g, .. } if g.abs() > 0.01 => true,
            _ => return,
        };
        v.gesture = g;
        let now = v.together_now();
        v.gesture = Gesture::Nothing;
        let boxes: Vec<(u32, [f32; 4])> = now.iter().map(|f| (f.0, f.1)).collect();
        self.with_slides(|v, _| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                e.set_boxes(i, &boxes)?;
                if turn { e.rotate_shapes(i, &now) } else { Ok(()) }
            })
        });
    }
    /// Several shapes mirrored as one, about the middle of the box around them.
    pub(super) fn flip_together(&mut self, ids: &[u32], across: bool) {
        self.with_slides(|v, _| {
            let s: Vec<&ShapeView> = ids.iter().filter_map(|id| v.shape(*id)).collect();
            let Some(all) = around(s.iter().map(|f| extent(f.bbox, f.rotation))) else { return Ok(()) };
            let k = !across as usize;
            let boxes: Vec<(u32, [f32; 4])> = s.iter().map(|f| {
                let mut b = f.bbox;
                b[k] = 2. * all[k] + all[k + 2] - b[k] - b[k + 2];
                (f.id, b)
            }).collect();
            let turned: Vec<(u32, [f32; 4], f32)> = s.iter().zip(&boxes).filter(|(f, _)| f.rotation != 0. && f.track.is_empty()).map(|(f, b)| (f.id, b.1, (360. - f.rotation).rem_euclid(360.))).collect();
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                // One in the place that its layout gives it has none of its own to be mirrored.
                if boxes.len() > 1 || boxes.iter().any(|b| e.site_of(i, b.0).is_none()) {
                    e.set_boxes(i, &boxes)?;
                }
                e.flip_shapes(i, ids, across)?;
                // In a mirror what leans to one side leans to the other.
                if turned.is_empty() { Ok(()) } else { e.rotate_shapes(i, &turned) }
            })
        });
    }
    /// Turns what is chosen as one, if it is several shapes. Whether it was.
    pub(super) fn turn_together(&mut self, g: f32) -> bool {
        let Some(box0) = self.slides().filter(|v| v.all_turn()).and_then(|v| v.box_of_all()) else { return false };
        self.together_release(Gesture::TurnAll { box0, g });
        true
    }
    /// The chosen shapes, each one over the next that covers it, or under the next it covers; with
    /// none, all the way: one place more would not be seen.
    pub(super) fn step_in_stack(&mut self, up: bool) {
        let ids = self.affected();
        self.with_slides(|v, _| {
            let mut s: Vec<(u32, [f32; 4])> = v.shapes().iter().map(|f| (f.id, extent(f.bbox, f.rotation))).collect();
            if !up {
                s.reverse();
            }
            let touch = |a: [f32; 4], b: [f32; 4]| (0..2).all(|k| a[k] <= b[k] + b[k + 2] + 1. && b[k] <= a[k] + a[k + 2] + 1.);
            // Up to where each can go: under the chosen ones that went first.
            let mut limit = s.len();
            for k in (0..s.len()).rev().filter(|k| ids.contains(&s[*k].0)).collect::<Vec<_>>() {
                let one = s[k];
                let to = (k + 1..limit).find(|j| touch(s[*j].1, one.1)).unwrap_or(limit - 1);
                s.remove(k);
                s.insert(to, one);
                limit = to;
            }
            if !up {
                s.reverse();
            }
            let order: Vec<u32> = s.iter().map(|x| x.0).collect();
            if v.shapes().iter().map(|f| f.id).eq(order.iter().copied()) {
                return Ok(());
            }
            v.editor.as_mut().ok_or("no se puede editar")?.stack(v.current, &order)
        });
    }
    /// What was dragged with Ctrl is left where it was, and a copy goes where it was taken.
    pub(super) fn copy_dragged(&mut self, d: (f32, f32)) {
        self.with_slides(|v, _| {
            let s: Vec<(u32, [f32; 4], f32)> = v.sel.iter().filter_map(|id| v.shape(*id)).map(|f| (f.id, f.bbox, f.rotation)).collect();
            v.sel = v.editor.as_mut().ok_or("no se puede editar")?.duplicate_shapes(v.current, &s, 1, d, 0.)?;
            Ok(())
        });
    }
}
const _: () = assert!(ROTATION_HANDLE as usize == 8);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_and_lines_kept_straight() {
        assert_eq!(straight((10., 10.), (40., -5.), false), (40., -20.));
        let p = straight((0., 0.), (100., 8.), true);
        assert!((p.0 - 100.).abs() < 0.01 && p.1.abs() < 0.01);
        let p = straight((0., 0.), (-50., 60.), true);
        assert!((p.0 + 55.).abs() < 0.01 && (p.1 - 55.).abs() < 0.01, "{p:?}");
        assert_eq!(resized([100., 100., 50., 20.], 4, (10., 5.), false, true), [90., 95., 70., 30.]);
    }
    #[test]
    fn what_is_turned_grows_along_its_sides() {
        let (a, b) = ([0., 0., 100., 100.], [0., 0., 200., 100.]);
        assert_eq!(carried([10., 20., 30., 40.], 0., a, b), [20., 20., 60., 40.]);
        let c = carried([10., 20., 30., 40.], 90., a, b);
        assert!((c[2] - 30.).abs() < 0.01 && (c[3] - 80.).abs() < 0.01, "{c:?}");
        assert_eq!(extent([0., 0., 10., 30.], 0.), [0., 0., 10., 30.]);
    }
}
