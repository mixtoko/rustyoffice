//! RustyDraw: while moving shapes their edges and centres snap to those of the other shapes and
//! of the page, with a guide line where they meet; and rulers in centimetres along the top and
//! the left of the canvas, marking the extent of the chosen shapes.
use super::*;

/// Distance, in pixels, at which an edge snaps.
const SNAP_PX: f32 = 6.;
/// Width of the rulers, in pixels.
const RULER: f32 = 16.;
const PT_CM: f32 = 72. / 2.54;

/// Nearest candidate to any of `moving`, within `tol`: the shift and the line.
fn nearest(moving: [f32; 3], candidates: &[f32], tol: f32) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    for m in moving {
        for c in candidates {
            let d = c - m;
            if d.abs() <= tol && best.is_none_or(|b| d.abs() < b.0.abs()) {
                best = Some((d, *c));
            }
        }
    }
    best
}

impl SlidesView {
    /// The move `d` of the chosen shapes, snapped to other shapes and to the page. Leaves the
    /// guide lines to show while moving.
    pub(in crate::ui) fn snap_objects(&mut self, d: (f32, f32)) -> (f32, f32) {
        let Some(drawing) = &self.drawing else { return d };
        if !drawing.snap || drawing.grid {
            return d;
        }
        let (sw, sh) = self.sizes();
        let shapes = self.shapes();
        let selected: Vec<[f32; 4]> = shapes.iter().filter(|f| self.sel.contains(&f.id)).map(|f| f.bbox).collect();
        let Some(b) = selected.iter().map(|c| [c[0], c[1], c[0] + c[2], c[1] + c[3]]).reduce(|a, c| [a[0].min(c[0]), a[1].min(c[1]), a[2].max(c[2]), a[3].max(c[3])]) else { return d };
        let (mut xs, mut ys) = (vec![0., sw / 2., sw], vec![0., sh / 2., sh]);
        // The other shapes; a page with thousands only snaps to the first ones.
        for f in shapes.iter().filter(|f| !self.sel.contains(&f.id)).take(2000) {
            let [x, y, w, h] = f.bbox;
            xs.extend([x, x + w / 2., x + w]);
            ys.extend([y, y + h / 2., y + h]);
        }
        let tol = SNAP_PX / self.position.k.max(0.01);
        let mx = [b[0] + d.0, (b[0] + b[2]) / 2. + d.0, b[2] + d.0];
        let my = [b[1] + d.1, (b[1] + b[3]) / 2. + d.1, b[3] + d.1];
        let (sx, sy) = (nearest(mx, &xs, tol), nearest(my, &ys, tol));
        let guides = sx.map(|g| (true, g.1)).into_iter().chain(sy.map(|g| (false, g.1))).collect();
        if let Some(drawing) = &mut self.drawing {
            drawing.guides = guides;
        }
        (d.0 + sx.map_or(0., |g| g.0), d.1 + sy.map_or(0., |g| g.0))
    }

    /// Guides of the move under way, and the rulers.
    pub(in crate::ui) fn draw_overlays(&self, o: &mut Vec<Command>, f: &mut Fonts, t: &Theme) {
        let Some(drawing) = &self.drawing else { return };
        let s = self.position;
        let l = s.canvas;
        if matches!(self.gesture, Gesture::Move { .. }) {
            for (vertical, at) in &drawing.guides {
                let (x0, y0, x1, y1) = if *vertical { let x = s.ox + at * s.k; (x, l[1], x, l[1] + l[3]) } else { let y = s.oy + at * s.k; (l[0], y, l[0] + l[2], y) };
                o.push(Command::Line { x0, y0, x1, y1, thickness: 1., color: 0xD9622B, dash: Dash::Dashed });
            }
        }
        if !drawing.hide_rulers {
            self.rulers(o, f, t);
        }
    }

    fn rulers(&self, o: &mut Vec<Command>, f: &mut Fonts, t: &Theme) {
        let s = self.position;
        let [lx, ly, lw, lh] = s.canvas;
        let (sw, sh) = self.sizes();
        o.push(Command::Rect { x: lx, y: ly, w: lw, h: RULER, color: t.bar });
        o.push(Command::Rect { x: lx, y: ly, w: RULER, h: lh, color: t.bar });
        // The page, lighter; the chosen shapes, marked.
        let clip = |a: f32, b: f32, lo: f32, hi: f32| (a.max(lo), b.min(hi));
        let (px0, px1) = clip(s.ox, s.ox + sw * s.k, lx + RULER, lx + lw);
        let (py0, py1) = clip(s.oy, s.oy + sh * s.k, ly + RULER, ly + lh);
        if px1 > px0 {
            o.push(Command::Rect { x: px0, y: ly + 2., w: px1 - px0, h: RULER - 4., color: t.field });
        }
        if py1 > py0 {
            o.push(Command::Rect { x: lx + 2., y: py0, w: RULER - 4., h: py1 - py0, color: t.field });
        }
        let sel: Vec<[f32; 4]> = self.shapes().iter().filter(|f| self.sel.contains(&f.id)).map(|f| f.bbox).collect();
        if let Some(b) = sel.iter().map(|c| [c[0], c[1], c[0] + c[2], c[1] + c[3]]).reduce(|a, c| [a[0].min(c[0]), a[1].min(c[1]), a[2].max(c[2]), a[3].max(c[3])]) {
            let (a, z) = clip(s.ox + b[0] * s.k, s.ox + b[2] * s.k, lx + RULER, lx + lw);
            if z > a {
                o.push(Command::Rect { x: a, y: ly + 2., w: z - a, h: RULER - 4., color: t.active_header });
            }
            let (a, z) = clip(s.oy + b[1] * s.k, s.oy + b[3] * s.k, ly + RULER, ly + lh);
            if z > a {
                o.push(Command::Rect { x: lx + 2., y: a, w: RULER - 4., h: z - a, color: t.active_header });
            }
        }
        o.push(Command::Rect { x: lx, y: ly + RULER - 1., w: lw, h: 1., color: t.line });
        o.push(Command::Rect { x: lx + RULER - 1., y: ly, w: 1., h: lh, color: t.line });
        // Numbers every 1, 2, 5 or 10 cm, never closer than 36 pixels; ticks every centimetre
        // (or every number) if they are at least 5 pixels apart.
        let cm = PT_CM * s.k;
        let step = [1., 2., 5., 10., 20., 50.].into_iter().find(|p| p * cm >= 36.).unwrap_or(100.);
        let minor = if cm >= 5. { 1. } else { step };
        let face = f.find("Carlito", false, false);
        let size = 9.;
        for horizontal in [true, false] {
            let (o0, from, until) = if horizontal { (s.ox, lx + RULER, lx + lw) } else { (s.oy, ly + RULER, ly + lh) };
            let (i0, i1) = (((from - o0) / cm / minor).floor() as i64, ((until - o0) / cm / minor).ceil() as i64);
            for i in i0.max(-10_000)..=i1.min(10_000) {
                let v = i as f32 * minor;
                let at = o0 + v * cm;
                if at < from || at > until {
                    continue;
                }
                let number = (v / step).fract().abs() < 1e-4;
                let len = if number { 6. } else { 3. };
                if horizontal {
                    o.push(Command::Rect { x: at, y: ly + RULER - 1. - len, w: 1., h: len, color: t.muted });
                } else {
                    o.push(Command::Rect { x: lx + RULER - 1. - len, y: at, w: len, h: 1., color: t.muted });
                }
                if number && v != 0. || number && i == 0 {
                    let shape = f.shape_text(&face, &format!("{}", v as i64));
                    if horizontal {
                        o.push(Command::Text { x: at + 2., y: ly + 9., size, color: t.muted, shape, rotation: 0. });
                    } else {
                        o.push(Command::Text { x: lx + 9., y: at - 2., size, color: t.muted, shape, rotation: 90. });
                    }
                }
            }
        }
        o.push(Command::Rect { x: lx, y: ly, w: RULER, h: RULER, color: t.bar });
    }
}
