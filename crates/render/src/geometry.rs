//! Outlines of Office shapes, preset or custom.
use crate::figure::{shaded, Paint};
use crate::Color;
use ooxml::xml::Node;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

pub type Point = (f32, f32);
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeomPath {
    /// Points, and whether it is closed.
    pub contours: Vec<(Vec<Point>, bool)>,
    pub fill: bool,
    pub line: bool,
    /// Only from `preset_curves` and `custom_curves`: contour and position of the first of the
    /// three points (two controls and the end) of each cubic curve. The rest are straight.
    pub curves: Vec<(usize, usize)>,
    /// How much lighter (above 0) or darker (below) than the fill of the shape it is: the faces
    /// of a cube, the lid of a can.
    pub shade: f32,
}
impl GeomPath {
    /// The paint `p` for this path.
    pub fn shaded(&self, p: Paint) -> Paint {
        if self.shade == 0. { p } else { p.shaded(self.shade) }
    }
    /// A solid colour for this path.
    pub fn tint(&self, c: Color) -> Color {
        if self.shade == 0. { c } else { shaded(c, self.shade) }
    }
}
const MAX_POINTS: usize = 60_000;

/// Records contours as it goes, with curves already flattened into straight lines.
#[derive(Default)]
pub(crate) struct Pen {
    v: Vec<(Vec<Point>, bool)>,
    n: usize,
    /// Curves are kept as they are (`GeomPath::curves`) instead of flattened.
    exact: bool,
    curves: Vec<(usize, usize)>,
}
impl Pen {
    pub(crate) fn new(exact: bool) -> Pen {
        Pen { exact, ..Default::default() }
    }
    fn pos(&self) -> Point {
        self.v.last().and_then(|c| c.0.last()).copied().unwrap_or((0., 0.))
    }
    pub(crate) fn move_to(&mut self, x: f32, y: f32) {
        self.v.push((vec![(x, y)], false));
    }
    pub(crate) fn line(&mut self, x: f32, y: f32) {
        self.n += 1;
        if self.n > MAX_POINTS || !x.is_finite() || !y.is_finite() {
            return;
        }
        match self.v.last_mut() {
            Some((c, false)) => c.push((x, y)),
            // After closing, it continues from where it started.
            Some((c, true)) => {
                let a = c[0];
                self.v.push((vec![a, (x, y)], false));
            }
            None => self.move_to(x, y),
        }
    }
    pub(crate) fn cubic(&mut self, a: Point, b: Point, c: Point) {
        if self.exact {
            if self.n + 3 > MAX_POINTS || ![a, b, c].iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
                return;
            }
            if self.v.is_empty() {
                self.move_to(0., 0.);
            }
            self.line(a.0, a.1);
            let k = self.v.len() - 1;
            self.curves.push((k, self.v[k].0.len() - 1));
            self.line(b.0, b.1);
            self.line(c.0, c.1);
            return;
        }
        let o = self.pos();
        let len = (a.0 - o.0).hypot(a.1 - o.1) + (b.0 - a.0).hypot(b.1 - a.1) + (c.0 - b.0).hypot(c.1 - b.1);
        // Fine enough for a big screen and for paper, where it is seen several times larger.
        let n = (len.sqrt() * 2.6).ceil().clamp(8., 128.) as usize;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1. - t;
            let k = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
            self.line(k[0] * o.0 + k[1] * a.0 + k[2] * b.0 + k[3] * c.0, k[0] * o.1 + k[1] * a.1 + k[2] * b.1 + k[3] * c.1);
        }
    }
    /// Arc from the current position. Angles in radians, clockwise.
    pub(crate) fn arc(&mut self, rx: f32, ry: f32, from: f32, rotation: f32) {
        self.arc_scaled((rx, ry), (1., 1.), from, rotation);
    }
    /// One of a path with its own size, that is stretched afterwards: the angles are those before.
    pub(crate) fn arc_scaled(&mut self, (rx, ry): Point, by: Point, from: f32, rotation: f32) {
        // Office angles are the visible ones, not those of the ellipse parameter.
        let real = |a: f32| if rx == 0. || ry == 0. { a } else { let v = (a.sin() * rx).atan2(a.cos() * ry); v + ((a - v) / TAU).round() * TAU };
        let (a, b) = (real(from), real(from + rotation));
        let (rx, ry) = (rx * by.0, ry * by.1);
        let (x, y) = self.pos();
        let (cx, cy) = (x - rx * a.cos(), y - ry * a.sin());
        if self.exact {
            // A curve for each quarter turn at most.
            let n = ((b - a).abs() / (PI / 2.) - 1e-3).ceil().clamp(1., 16.) as usize;
            let step = (b - a) / n as f32;
            let k = 4. / 3. * (step / 4.).tan();
            for i in 0..n {
                let (s0, c0) = (a + step * i as f32).sin_cos();
                let (s1, c1) = (a + step * (i + 1) as f32).sin_cos();
                self.cubic((cx + rx * (c0 - k * s0), cy + ry * (s0 + k * c0)), (cx + rx * (c1 + k * s1), cy + ry * (s1 - k * c1)), (cx + rx * c1, cy + ry * s1));
            }
            return;
        }
        // Less than a tenth of a point away from the curve, up to a radius of some 800.
        let n = ((b - a).abs() * (rx.abs().max(ry.abs()) * 2.).sqrt().clamp(2., 32.)).ceil().clamp(1., 256.) as usize;
        for i in 1..=n {
            let t = a + (b - a) * i as f32 / n as f32;
            self.line(cx + rx * t.cos(), cy + ry * t.sin());
        }
    }
    pub(crate) fn quad(&mut self, a: Point, b: Point) {
        let o = self.pos();
        let t = |x: Point, y: Point| (x.0 + (y.0 - x.0) * 2. / 3., x.1 + (y.1 - x.1) * 2. / 3.);
        self.cubic(t(o, a), t(b, a), b);
    }
    pub(crate) fn close(&mut self) {
        if let Some(c) = self.v.last_mut() {
            c.1 = true;
        }
    }
    fn poly(&mut self, p: &[Point]) {
        self.v.push((p.to_vec(), true));
    }
    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32) {
        self.move_to(cx - rx, cy);
        self.arc(rx, ry, PI, TAU);
        self.close();
    }
    /// Rectangle with one radius per corner, starting top left. Negative: straight cut.
    fn rounded(&mut self, x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) {
        let corners = [(x, y, 0., 1., 1., 0.), (x + w, y, -1., 0., 0., 1.), (x + w, y + h, 0., -1., -1., 0.), (x, y + h, 1., 0., 0., -1.)];
        let mut first_line = true;
        for (i, (ex, ey, ax, ay, bx, by)) in corners.into_iter().enumerate() {
            let q = r[i].abs();
            let a = (ex + ax * q, ey + ay * q);
            if first_line {
                self.move_to(a.0, a.1);
                first_line = false;
            } else {
                self.line(a.0, a.1);
            }
            if r[i] > 0. {
                self.arc(q, q, PI + i as f32 * PI / 2., PI / 2.);
            } else if r[i] < 0. {
                self.line(ex + bx * q, ey + by * q);
            }
        }
        self.close();
    }
    pub(crate) fn end(self, fill: bool, line: bool) -> GeomPath {
        GeomPath { contours: self.v, fill, line, curves: self.curves, shade: 0. }
    }
    /// A face of the shape, over its fill. Not when its points are edited: they are those of the outline.
    fn face(self, shade: f32) -> Option<GeomPath> {
        (!self.exact && shade != 0.).then(|| GeomPath { shade, ..self.end(true, false) })
    }
}
/// The shades Office gives to the faces of its shapes (`lighten`, `lightenLess`, `darkenLess` and `darken`).
pub(crate) const LIGHTER: f32 = 0.4;
pub(crate) const LESS_LIGHT: f32 = 0.2;
pub(crate) const LESS_DARK: f32 = -0.2;
pub(crate) const DARKER: f32 = -0.4;

fn regular(p: &mut Pen, w: f32, h: f32, n: usize, depth: Option<f32>) {
    let k = if depth.is_some() { n * 2 } else { n };
    let v: Vec<Point> = (0..k)
        .map(|i| {
            let a = -PI / 2. + TAU * i as f32 / k as f32;
            let r = if i % 2 == 1 { depth.unwrap_or(1.) } else { 1. };
            (w / 2. + a.cos() * r * w / 2., h / 2. + a.sin() * r * h / 2.)
        })
        .collect();
    // It is stretched to fill its box, as Office does.
    let lim = |f: fn(&Point) -> f32| v.iter().map(f).fold((f32::MAX, f32::MIN), |a, b| (a.0.min(b), a.1.max(b)));
    let ((x0, x1), (y0, y1)) = (lim(|p| p.0), lim(|p| p.1));
    let (dx, dy) = ((x1 - x0).max(1e-3), (y1 - y0).max(1e-3));
    let v: Vec<_> = v.into_iter().map(|p| ((p.0 - x0) / dx * w, (p.1 - y0) / dy * h)).collect();
    p.poly(&v);
}

/// Preset shape. `aj` are its adjust values; `None` if unknown.
pub fn preset(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<Vec<GeomPath>> {
    preset_with(name, aj, w, h, false)
}
/// The same with its curves (`GeomPath::curves`), to edit its points.
pub fn preset_curves(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<Vec<GeomPath>> {
    preset_with(name, aj, w, h, true)
}
fn preset_with(name: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32, exact: bool) -> Option<Vec<GeomPath>> {
    let s = w.min(h);
    let a = |n: &str, d: f32| aj(n).unwrap_or(d) / 100_000.;
    // The first adjust value has two names.
    let a1 = |d: f32| aj("adj").or(aj("adj1")).unwrap_or(d) / 100_000.;
    let angle = |n: &str, d: f32| aj(n).unwrap_or(d) / 60_000. * PI / 180.;
    let mut p = Pen::new(exact);
    let (cx, cy) = (w / 2., h / 2.);
    match name {
        "rect" | "flowChartProcess" | "actionButtonBlank" => p.poly(&[(0., 0.), (w, 0.), (w, h), (0., h)]),
        "roundRect" => p.rounded(0., 0., w, h, [s * a1(16667.).clamp(0., 0.5); 4]),
        "flowChartAlternateProcess" => p.rounded(0., 0., w, h, [s / 6.; 4]),
        "flowChartTerminator" => {
            // Its ends are not half a circle: they are always as wide.
            let r = w * 3475. / 21600.;
            p.move_to(r, 0.);
            p.line(w - r, 0.);
            p.arc(r, cy, -PI / 2., PI);
            p.line(r, h);
            p.arc(r, cy, PI / 2., PI);
            p.close();
        }
        "plaque" => {
            let r = s * a1(16667.).clamp(0., 0.5);
            for (i, (x, y)) in [(0., r), (w - r, 0.), (w, h - r), (r, h)].into_iter().enumerate() {
                if i == 0 { p.move_to(x, y) } else { p.line(x, y) }
                p.arc(r, r, PI / 2. * (1. + i as f32), -PI / 2.);
            }
            p.close();
        }
        "round1Rect" => p.rounded(0., 0., w, h, [0., s * a1(16667.).clamp(0., 0.5), 0., 0.]),
        "round2SameRect" => {
            let (r, q) = (s * a1(16667.).clamp(0., 0.5), s * a("adj2", 0.).clamp(0., 0.5));
            p.rounded(0., 0., w, h, [r, r, q, q])
        }
        "round2DiagRect" => {
            let (r, q) = (s * a1(16667.).clamp(0., 0.5), s * a("adj2", 0.).clamp(0., 0.5));
            p.rounded(0., 0., w, h, [r, q, r, q])
        }
        "snip1Rect" => p.rounded(0., 0., w, h, [0., -s * a1(16667.).clamp(0., 0.5), 0., 0.]),
        "snip2SameRect" => {
            let (r, q) = (-s * a1(16667.).clamp(0., 0.5), -s * a("adj2", 0.).clamp(0., 0.5));
            p.rounded(0., 0., w, h, [r, r, q, q])
        }
        "snip2DiagRect" => {
            let (r, q) = (-s * a1(0.).clamp(0., 0.5), -s * a("adj2", 16667.).clamp(0., 0.5));
            p.rounded(0., 0., w, h, [r, q, r, q])
        }
        "snipRoundRect" => p.rounded(0., 0., w, h, [s * a1(16667.).clamp(0., 0.5), -s * a("adj2", 16667.).clamp(0., 0.5), 0., 0.]),
        "flowChartPunchedCard" => p.poly(&[(0., h / 5.), (w / 5., 0.), (w, 0.), (w, h), (0., h)]),
        "ellipse" | "flowChartConnector" | "flowChartOr" | "flowChartSummingJunction" => p.ellipse(cx, cy, cx, cy),
        "triangle" | "flowChartExtract" => p.poly(&[(w * a1(50000.).clamp(0., 1.), 0.), (w, h), (0., h)]),
        "flowChartMerge" => p.poly(&[(0., 0.), (w, 0.), (cx, h)]),
        "rtTriangle" => p.poly(&[(0., 0.), (w, h), (0., h)]),
        "diamond" | "flowChartDecision" => p.poly(&[(cx, 0.), (w, cy), (cx, h), (0., cy)]),
        "parallelogram" | "flowChartInputOutput" => {
            let d = if name == "parallelogram" { (s * a1(25000.)).clamp(0., w) } else { w / 5. };
            p.poly(&[(d, 0.), (w, 0.), (w - d, h), (0., h)])
        }
        "trapezoid" => {
            let d = (s * a1(25000.)).clamp(0., cx);
            p.poly(&[(d, 0.), (w - d, 0.), (w, h), (0., h)])
        }
        "flowChartManualOperation" => p.poly(&[(0., 0.), (w, 0.), (w * 0.8, h), (w * 0.2, h)]),
        "flowChartManualInput" => p.poly(&[(0., h / 5.), (w, 0.), (w, h), (0., h)]),
        "flowChartOffpageConnector" => p.poly(&[(0., 0.), (w, 0.), (w, h * 0.8), (cx, h), (0., h * 0.8)]),
        "flowChartPreparation" => p.poly(&[(w / 5., 0.), (w * 0.8, 0.), (w, cy), (w * 0.8, h), (w / 5., h), (0., cy)]),
        "flowChartOnlineStorage" => {
            let x = w / 6.;
            p.move_to(x, 0.);
            p.line(w, 0.);
            p.arc(x, cy, -PI / 2., -PI);
            p.line(x, h);
            p.arc(x, cy, PI / 2., PI);
            p.close();
        }
        "flowChartOfflineStorage" => {
            p.poly(&[(0., 0.), (w, 0.), (cx, h)]);
            let mut q = Pen::new(exact);
            q.move_to(w * 0.4, h * 0.8);
            q.line(w * 0.6, h * 0.8);
            return Some(vec![p.end(true, true), q.end(false, true)]);
        }
        "flowChartMagneticDrum" => {
            let x = w / 6.;
            p.move_to(x, 0.);
            p.line(w - x, 0.);
            p.arc(x, cy, -PI / 2., PI);
            p.line(x, h);
            p.arc(x, cy, PI / 2., PI);
            p.close();
            let mut q = Pen::new(exact);
            q.move_to(w - x, h);
            q.arc(x, cy, PI / 2., PI);
            return Some(vec![p.end(true, true), q.end(false, true)]);
        }
        "flowChartMagneticTape" => {
            p.move_to(cx, h);
            p.arc(cx, cy, PI / 2., TAU - PI / 4.);
            p.line(w, cy + cy * (PI / 4.).sin());
            p.line(w, h);
            p.close();
        }
        "flowChartDisplay" => {
            let x = w / 6.;
            p.move_to(0., cy);
            p.line(x, 0.);
            p.line(w - x, 0.);
            p.arc(x, cy, -PI / 2., PI);
            p.line(x, h);
            p.close();
        }
        "flowChartSort" => {
            p.poly(&[(cx, 0.), (w, cy), (cx, h), (0., cy)]);
            let mut q = Pen::new(exact);
            q.move_to(0., cy);
            q.line(w, cy);
            return Some(vec![p.end(true, true), q.end(false, true)]);
        }
        "flowChartMultidocument" => {
            // The one behind first, each covering part of the next.
            let at = |x: f32, y: f32| (x / 21600. * w, y / 21600. * h);
            let sheet = |v: [(f32, f32); 5], c: [(f32, f32); 2]| {
                let mut p = Pen::new(exact);
                let v = v.map(|q| at(q.0, q.1));
                p.move_to(v[0].0, v[0].1);
                p.line(v[1].0, v[1].1);
                p.line(v[2].0, v[2].1);
                p.line(v[3].0, v[3].1);
                p.cubic(at(c[0].0, c[0].1), at(c[1].0, c[1].1), v[4]);
                p.close();
                p.end(true, true)
            };
            return Some(vec![
                sheet([(2972., 14467.), (2972., 0.), (21600., 0.), (21600., 14392.), (20000., 14467.)], [(20800., 14392.), (20000., 14467.)]),
                sheet([(1532., 16352.), (1532., 1815.), (20000., 1815.), (20000., 16252.), (18595., 16352.)], [(19298., 16252.), (18595., 16352.)]),
                sheet([(0., 20782.), (0., 3675.), (18595., 3675.), (18595., 18022.), (0., 20782.)], [(9298., 18022.), (9298., 23542.)]),
            ]);
        }
        "pieWedge" => {
            p.move_to(0., h);
            p.arc(w, h, PI, PI / 2.);
            p.line(w, h);
            p.close();
        }
        "mathDivide" => {
            let (bar, gap, r) = (h * a1(23520.).clamp(0., 0.73) / 2., h * a("adj2", 5880.).clamp(0., 0.4), h * a("adj3", 11760.).clamp(0.01, 0.4));
            let (dx, y) = (w * 0.73490 / 2., bar + gap + r);
            p.poly(&[(cx - dx, cy - bar), (cx + dx, cy - bar), (cx + dx, cy + bar), (cx - dx, cy + bar)]);
            p.ellipse(cx, cy - y, r, r);
            p.ellipse(cx, cy + y, r, r);
        }
        "doubleWave" => {
            let d = h * a1(6250.).clamp(0., 0.125);
            let k = d * 10. / 3.;
            p.move_to(0., d);
            p.cubic((w / 6., d - k), (w / 3., d + k), (cx, d));
            p.cubic((w * 2. / 3., d - k), (w * 5. / 6., d + k), (w, d));
            let y = h - d;
            p.line(w, y);
            p.cubic((w * 5. / 6., y + k), (w * 2. / 3., y - k), (cx, y));
            p.cubic((w / 3., y + k), (w / 6., y - k), (0., y));
            p.close();
        }
        "leftUpArrow" => {
            let (c, d, t) = (s * a1(25000.).clamp(0., 1.) / 2., s * a("adj2", 25000.).clamp(0., 0.5), s * a("adj3", 25000.).clamp(0., 1.));
            let (x, y) = (w - d, h - d);
            p.poly(&[(0., y), (t, h - 2. * d), (t, y - c), (x - c, y - c), (x - c, t), (w - 2. * d, t), (x, 0.), (w, t), (x + c, t), (x + c, y + c), (t, y + c), (t, h)]);
        }
        "leftRightUpArrow" => {
            let (c, d, t) = (s * a1(25000.).clamp(0., 1.) / 2., s * a("adj2", 25000.).clamp(0., 0.5), s * a("adj3", 25000.).clamp(0., 0.5));
            let y = h - d;
            p.poly(&[(0., y), (t, h - 2. * d), (t, y - c), (cx - c, y - c), (cx - c, t), (cx - d, t), (cx, 0.), (cx + d, t), (cx + c, t), (cx + c, y - c), (w - t, y - c), (w - t, h - 2. * d), (w, y), (w - t, h), (w - t, y + c), (t, y + c), (t, h)]);
        }
        "flowChartDelay" => {
            p.move_to(0., 0.);
            p.line(cx, 0.);
            p.arc(cx, cy, -PI / 2., PI);
            p.line(0., h);
            p.close();
        }
        "flowChartDocument" => {
            p.move_to(0., 0.);
            p.line(w, 0.);
            p.line(w, h * 0.8);
            p.cubic((cx, h * 0.8), (cx, h * 1.1), (0., h * 0.94));
            p.close();
        }
        "pentagon" => regular(&mut p, w, h, 5, None),
        "heptagon" => regular(&mut p, w, h, 7, None),
        "decagon" => regular(&mut p, w, h, 10, None),
        "dodecagon" => regular(&mut p, w, h, 12, None),
        "hexagon" => {
            let d = (s * a1(25000.)).clamp(0., cx);
            p.poly(&[(d, 0.), (w - d, 0.), (w, cy), (w - d, h), (d, h), (0., cy)])
        }
        "octagon" => p.rounded(0., 0., w, h, [-s * a1(29289.).clamp(0., 0.5); 4]),
        "homePlate" => {
            let d = (s * a1(50000.)).clamp(0., w);
            p.poly(&[(0., 0.), (w - d, 0.), (w, cy), (w - d, h), (0., h)])
        }
        "chevron" => {
            let d = (s * a1(50000.)).clamp(0., w);
            p.poly(&[(0., 0.), (w - d, 0.), (w, cy), (w - d, h), (0., h), (d, cy)])
        }
        "star4" => regular(&mut p, w, h, 4, Some(a1(12500.).clamp(0., 0.5) * 2.)),
        "star5" => regular(&mut p, w, h, 5, Some(a1(19098.).clamp(0., 0.5) * 2.)),
        "star6" => regular(&mut p, w, h, 6, Some(a1(28868.).clamp(0., 0.5) * 2.)),
        "star7" => regular(&mut p, w, h, 7, Some(a1(34601.).clamp(0., 0.5) * 2.)),
        "star8" | "star10" | "star12" | "star16" | "star24" | "star32" => {
            let n = name[4..].parse().unwrap_or(8);
            regular(&mut p, w, h, n, Some(a1(if n == 10 { 42533. } else { 37500. }).clamp(0., 0.5) * 2.))
        }
        "irregularSeal1" | "irregularSeal2" => regular(&mut p, w, h, 12, Some(0.6)),
        "rightArrow" | "leftArrow" | "notchedRightArrow" | "stripedRightArrow" | "upArrow" | "downArrow" => {
            let vert = matches!(name, "upArrow" | "downArrow");
            let (l, g) = if vert { (h, w) } else { (w, h) };
            let (c, d) = (g * a1(50000.).clamp(0., 1.) / 2., (s * a("adj2", 50000.)).clamp(0., l));
            let m = g / 2.;
            let mut v = vec![(0., m - c), (l - d, m - c), (l - d, 0.), (l, m), (l - d, g), (l - d, m + c), (0., m + c)];
            if name == "notchedRightArrow" {
                v.push((c * d / m.max(1e-3), m));
            }
            let v: Vec<_> = v
                .into_iter()
                .map(|(x, y)| match name {
                    "leftArrow" => (w - x, y),
                    "downArrow" => (y, x),
                    "upArrow" => (y, h - x),
                    _ => (x, y),
                })
                .collect();
            p.poly(&v);
        }
        "leftRightArrow" | "upDownArrow" => {
            let vert = name == "upDownArrow";
            let (l, g) = if vert { (h, w) } else { (w, h) };
            let (c, d) = (g * a1(50000.).clamp(0., 1.) / 2., (s * a("adj2", 50000.)).clamp(0., l / 2.));
            let m = g / 2.;
            let v = [(0., m), (d, 0.), (d, m - c), (l - d, m - c), (l - d, 0.), (l, m), (l - d, g), (l - d, m + c), (d, m + c), (d, g)];
            p.poly(&v.map(|(x, y)| if vert { (y, x) } else { (x, y) }));
        }
        "rightArrowCallout" | "leftArrowCallout" | "upArrowCallout" | "downArrowCallout" => {
            let vert = name.starts_with("up") || name.starts_with("down");
            let (l, g) = if vert { (h, w) } else { (w, h) };
            let (c, d, t, k) = (s * a1(25000.) / 2., s * a("adj2", 25000.), s * a("adj3", 25000.), l * a("adj4", 64977.));
            let m = g / 2.;
            let v = [(0., 0.), (k, 0.), (k, m - c), (l - t, m - c), (l - t, m - d), (l, m), (l - t, m + d), (l - t, m + c), (k, m + c), (k, g), (0., g)];
            p.poly(&v.map(|(x, y)| match &name[..2] {
                "le" => (w - x, y),
                "do" => (y, x),
                "up" => (y, h - x),
                _ => (x, y),
            }))
        }
        "quadArrow" => {
            let (c, d, t) = (s * a1(22500.) / 2., s * a("adj2", 22500.), s * a("adj3", 22500.));
            p.poly(&[
                (0., cy), (t, cy - d), (t, cy - c), (cx - c, cy - c), (cx - c, t), (cx - d, t), (cx, 0.), (cx + d, t), (cx + c, t), (cx + c, cy - c), (w - t, cy - c), (w - t, cy - d),
                (w, cy), (w - t, cy + d), (w - t, cy + c), (cx + c, cy + c), (cx + c, h - t), (cx + d, h - t), (cx, h), (cx - d, h - t), (cx - c, h - t), (cx - c, cy + c), (t, cy + c), (t, cy + d),
            ])
        }
        "bentArrow" => {
            let (g, c, l, r) = (s * a1(25000.), s * a("adj2", 25000.), s * a("adj3", 25000.), s * a("adj4", 43750.));
            p.move_to(0., h);
            p.line(0., c - g / 2. + r);
            p.arc(r, r, PI, PI / 2.);
            p.line(w - l, c - g / 2.);
            p.line(w - l, 0.);
            p.line(w, c);
            p.line(w - l, c * 2.);
            p.line(w - l, c + g / 2.);
            let q = (r - g).max(0.);
            p.line(g + q, c + g / 2.);
            p.arc(q, q, -PI / 2., -PI / 2.);
            p.line(g, h);
            p.close();
        }
        "bentUpArrow" => {
            let (g, c, l) = (s * a1(25000.), s * a("adj2", 25000.), s * a("adj3", 25000.));
            p.poly(&[(0., h - g), (w - c - g / 2., h - g), (w - c - g / 2., l), (w - 2. * c, l), (w - c, 0.), (w, l), (w - c + g / 2., l), (w - c + g / 2., h), (0., h)])
        }
        "mathPlus" | "plus" | "flowChartCollate" if name != "flowChartCollate" => {
            let (g, m) = if name == "plus" { let q = s * a1(25000.).clamp(0., 0.5); ((w - 2. * q, h - 2. * q), 0.) } else { let q = s * a1(23520.); ((q, q), w * 0.13255) };
            let (x0, x1, y0, y1) = (cx - g.0 / 2., cx + g.0 / 2., cy - g.1 / 2., cy + g.1 / 2.);
            let n = if m == 0. { 0. } else { h * 0.13255 };
            p.poly(&[(x0, n), (x1, n), (x1, y0), (w - m, y0), (w - m, y1), (x1, y1), (x1, h - n), (x0, h - n), (x0, y1), (m, y1), (m, y0), (x0, y0)])
        }
        "flowChartCollate" => p.poly(&[(0., 0.), (w, 0.), (0., h), (w, h)]),
        "mathMinus" => {
            let (g, m) = (h * a1(23520.) / 2., w * 0.13255);
            p.poly(&[(m, cy - g), (w - m, cy - g), (w - m, cy + g), (m, cy + g)])
        }
        "mathMultiply" => {
            let g = s * a1(23520.) / 2.;
            let l = w.hypot(h);
            let (ux, uy) = (w / l, h / l);
            let (nx, ny) = (uy * g, ux * g);
            let m = 0.2;
            let k = g / (2. * ux * uy).max(0.05);
            p.poly(&[
                (w * m - nx, h * m + ny), (w * m + nx, h * m - ny), (cx, cy - k * 2. * uy * 1.), (w * (1. - m) - nx, h * m - ny), (w * (1. - m) + nx, h * m + ny), (cx + k * 2. * ux, cy),
                (w * (1. - m) + nx, h * (1. - m) - ny), (w * (1. - m) - nx, h * (1. - m) + ny), (cx, cy + k * 2. * uy), (w * m + nx, h * (1. - m) + ny), (w * m - nx, h * (1. - m) - ny), (cx - k * 2. * ux, cy),
            ])
        }
        "mathEqual" => {
            let (g, d, m) = (h * a1(23520.), h * a("adj2", 11760.) / 2., w * 0.13255);
            p.poly(&[(m, cy - d - g), (w - m, cy - d - g), (w - m, cy - d), (m, cy - d)]);
            p.poly(&[(m, cy + d), (w - m, cy + d), (w - m, cy + d + g), (m, cy + d + g)]);
        }
        "wedgeRectCallout" | "wedgeRoundRectCallout" | "wedgeEllipseCallout" => {
            let (px, py) = (cx + w * a("adj1", -20833.), cy + h * a("adj2", 62500.));
            if name == "wedgeEllipseCallout" {
                let t = ((py - cy) * cx).atan2((px - cx) * cy);
                let d = 11f32.to_radians();
                let e = |t: f32| (cx + cx * t.cos(), cy + cy * t.sin());
                p.move_to(px, py);
                let n = 60;
                for i in 0..=n {
                    let q = e(t + d + (TAU - 2. * d) * i as f32 / n as f32);
                    p.line(q.0, q.1);
                }
                p.close();
            } else {
                let r = if name == "wedgeRoundRectCallout" { s * a("adj3", 16667.).clamp(0., 0.5) } else { 0. };
                p.rounded(0., 0., w, h, [r; 4]);
                // The pointer comes out of the side it points to.
                let (dx, dy) = ((px - cx) / w.max(1e-3), (py - cy) / h.max(1e-3));
                let c = &mut p.v[0].0;
                let (side, en) = if dy.abs() >= dx.abs() { (if dy > 0. { 2 } else { 0 }, if dx < 0. { (w * 7. / 24., w / 2.4 * 0.4) } else { (w * 17. / 24., w / 6.) }) } else { (if dx > 0. { 1 } else { 3 }, if dy < 0. { (h * 7. / 24., h / 6.) } else { (h * 17. / 24., h / 6.) }) };
                let (m, g) = (en.0, en.1 / 1.5);
                let t = match side {
                    0 => [(m - g, 0.), (px, py), (m + g, 0.)],
                    1 => [(w, m - g), (px, py), (w, m + g)],
                    2 => [(m + g, h), (px, py), (m - g, h)],
                    _ => [(0., m + g), (px, py), (0., m - g)],
                };
                if (px < 0. || px > w || py < 0. || py > h) && w > 0. && h > 0. {
                    // It is inserted into the straight stretch of that side.
                    let touches = |q: Point| match side { 0 => q.1 == 0., 1 => q.0 == w, 2 => q.1 == h, _ => q.0 == 0. };
                    let n = c.len();
                    if let Some(i) = (0..n).find(|i| {
                        let (q, z) = (c[*i], c[(*i + 1) % n]);
                        touches(q) && touches(z) && (q.0 - z.0).hypot(q.1 - z.1) > 2. * g && !p.curves.iter().any(|k| (k.1 - 1..k.1 + 2).contains(i))
                    }) {
                        c.splice(i + 1..i + 1, t);
                        p.curves.iter_mut().filter(|k| k.1 > i).for_each(|k| k.1 += 3);
                    }
                }
            }
        }
        "cloud" => {
            let n = 11;
            let c: Vec<Point> = (0..=n).map(|i| { let t = PI * 0.85 + TAU * i as f32 / n as f32; (cx + w * 0.4 * t.cos(), cy + h * 0.38 * t.sin()) }).collect();
            p.move_to(c[0].0, c[0].1);
            for k in c.windows(2) {
                let (dx, dy) = (k[1].0 - k[0].0, k[1].1 - k[0].1);
                // Each bump bulges outwards.
                let (nx, ny) = (dy * 0.75, -dx * 0.75);
                p.cubic((k[0].0 + nx, k[0].1 + ny), (k[1].0 + nx, k[1].1 + ny), k[1]);
            }
            p.close();
        }
        "pie" | "chord" | "arc" => {
            let (i, f) = if name == "arc" { (angle("adj1", 16_200_000.), angle("adj2", 0.)) } else { (angle("adj1", if name == "pie" { 0. } else { 2_700_000. }), angle("adj2", 16_200_000.)) };
            let g = (f - i).rem_euclid(TAU);
            let begin = { let t = (i.sin() * cx).atan2(i.cos() * cy); (cx + cx * t.cos(), cy + cy * t.sin()) };
            if name == "arc" {
                // The fill reaches the centre; the line is only the arc.
                let mut q = Pen::new(exact);
                q.move_to(begin.0, begin.1);
                q.arc(cx, cy, i, g);
                let (line, curves) = (q.v.clone(), q.curves.clone());
                q.line(cx, cy);
                q.close();
                return Some(vec![q.end(true, false), GeomPath { contours: line, fill: false, line: true, curves, shade: 0. }]);
            }
            p.move_to(begin.0, begin.1);
            p.arc(cx, cy, i, g);
            if name == "pie" {
                p.line(cx, cy);
            }
            p.close();
        }
        "blockArc" => {
            let (i, f, g) = (angle("adj1", 10_800_000.), angle("adj2", 0.), s * a("adj3", 25000.).clamp(0., 0.5));
            let rotation = (f - i).rem_euclid(TAU);
            let e = |t: f32, rx: f32, ry: f32| { let q = (t.sin() * rx).atan2(t.cos() * ry); (cx + rx * q.cos(), cy + ry * q.sin()) };
            let a = e(i, cx, cy);
            p.move_to(a.0, a.1);
            p.arc(cx, cy, i, rotation);
            let (rx, ry) = (cx - g, cy - g);
            let b = e(f, rx, ry);
            p.line(b.0, b.1);
            p.arc(rx, ry, f, -rotation);
            p.close();
        }
        "donut" => {
            let g = s * a1(25000.).clamp(0., 0.5);
            p.ellipse(cx, cy, cx, cy);
            p.ellipse(cx, cy, cx - g, cy - g);
        }
        "noSmoking" => {
            let g = s * a1(18750.).clamp(0., 0.5);
            p.ellipse(cx, cy, cx, cy);
            let (rx, ry) = (cx - g, cy - g);
            let d = (g / 2. / rx.max(1e-3)).clamp(0., 1.).asin();
            for k in [0., PI] {
                let i = PI / 4. + k + d;
                let rotation = PI - 2. * d;
                let t = (i.sin() * rx).atan2(i.cos() * ry);
                p.move_to(cx + rx * t.cos(), cy + ry * t.sin());
                p.arc(rx, ry, i, rotation);
                p.close();
            }
        }
        "frame" => {
            let g = s * a1(12500.).clamp(0., 0.5);
            p.poly(&[(0., 0.), (w, 0.), (w, h), (0., h)]);
            p.poly(&[(g, g), (w - g, g), (w - g, h - g), (g, h - g)]);
        }
        "halfFrame" => {
            let (g, d) = (s * a1(33333.), s * a("adj2", 33333.));
            p.poly(&[(0., 0.), (w, 0.), (w - g * w / h.max(1e-3), g), (d, g), (d, h - d * h / w.max(1e-3)), (0., h)])
        }
        "corner" => {
            let (g, d) = (s * a1(50000.), s * a("adj2", 50000.));
            p.poly(&[(0., 0.), (d, 0.), (d, h - g), (w, h - g), (w, h), (0., h)])
        }
        "diagStripe" => {
            let k = a1(50000.);
            p.poly(&[(0., h * k), (w * k, 0.), (w, 0.), (0., h)])
        }
        "teardrop" => {
            let k = a1(100_000.);
            p.move_to(0., cy);
            p.arc(cx, cy, PI, PI / 2.);
            let t = (cx + cx * k, cy - cy * k);
            p.cubic((cx + cx * k * 0.5, 0.), t, t);
            p.cubic(t, (w, cy - cy * k * 0.5), (w, cy));
            p.arc(cx, cy, 0., PI);
            p.close();
        }
        "heart" => {
            p.move_to(cx, h / 4.);
            p.cubic((w * 0.708, -h / 3.), (w * 1.5, h / 4.), (cx, h));
            p.cubic((-w * 0.5, h / 4.), (w * 0.292, -h / 3.), (cx, h / 4.));
            p.close();
        }
        "sun" => {
            p.ellipse(cx, cy, w * 0.25, h * 0.25);
            for i in 0..8 {
                let a = TAU * i as f32 / 8.;
                let e = |a: f32, r: f32| (cx + a.cos() * r * w, cy + a.sin() * r * h);
                p.poly(&[e(a, 0.5), e(a + 0.22, 0.34), e(a - 0.22, 0.34)]);
            }
        }
        "moon" => {
            let k = a1(50000.);
            p.move_to(w, 0.);
            p.arc(w, cy, -PI / 2., -PI);
            p.arc(w * (1. - k), cy, PI / 2., PI);
            p.close();
        }
        "lightningBolt" => {
            let v = [(8472., 0.), (12860., 6080.), (11050., 6797.), (16577., 12007.), (14767., 12877.), (21600., 21600.), (10012., 14915.), (12222., 13987.), (5022., 9705.), (7602., 8382.), (0., 3890.)];
            p.poly(&v.map(|(x, y)| (x / 21600. * w, y / 21600. * h)))
        }
        "wave" | "flowChartPunchedTape" => {
            let d = h * a1(12500.).clamp(0., 0.2);
            p.move_to(0., d);
            p.cubic((w / 3., -d * 2.3), (w * 2. / 3., d * 4.3), (w, d));
            p.line(w, h - d);
            p.cubic((w * 2. / 3., h + d * 2.3), (w / 3., h - d * 4.3), (0., h - d));
            p.close();
        }
        "can" | "flowChartMagneticDisk" => {
            let d = if name == "can" { (s * a1(25000.) / 2.).min(h / 2.) } else { h / 6. };
            p.move_to(0., d);
            p.arc(cx, d, PI, PI);
            p.line(w, h - d);
            p.arc(cx, d, 0., PI);
            p.close();
            let mut q = Pen::new(exact);
            q.move_to(0., d);
            q.arc(cx, d, PI, -PI);
            let mut lid = Pen::new(exact);
            lid.ellipse(cx, d, cx, d);
            let lid = lid.face(if name == "can" { LIGHTER } else { 0. });
            return Some([p.end(true, true)].into_iter().chain(lid).chain([q.end(false, true)]).collect());
        }
        "cube" => {
            let d = s * a1(25000.).clamp(0., 1.);
            p.poly(&[(0., d), (d, 0.), (w, 0.), (w, h - d), (w - d, h), (0., h)]);
            let mut q = Pen::new(exact);
            q.move_to(0., d);
            q.line(w - d, d);
            q.line(w, 0.);
            q.move_to(w - d, d);
            q.line(w - d, h);
            let face = |v: &[Point], k: f32| {
                let mut f = Pen::new(exact);
                f.poly(v);
                f.face(k)
            };
            let faces = [face(&[(0., d), (d, 0.), (w, 0.), (w - d, d)], LESS_LIGHT), face(&[(w - d, d), (w, 0.), (w, h - d), (w - d, h)], LESS_DARK)];
            return Some([p.end(true, true)].into_iter().chain(faces.into_iter().flatten()).chain([q.end(false, true)]).collect());
        }
        "bevel" | "foldedCorner" | "flowChartPredefinedProcess" | "flowChartInternalStorage" => {
            p.poly(&[(0., 0.), (w, 0.), (w, h), (0., h)]);
            let mut q = Pen::new(exact);
            let mut faces = vec![];
            let mut face = |v: &[Point], k: f32| {
                let mut f = Pen::new(exact);
                f.poly(v);
                faces.extend(f.face(k));
            };
            match name {
                "bevel" => {
                    let d = s * a1(12500.).clamp(0., 0.5);
                    q.poly(&[(d, d), (w - d, d), (w - d, h - d), (d, h - d)]);
                    for (x, y, i, j) in [(0., 0., d, d), (w, 0., w - d, d), (w, h, w - d, h - d), (0., h, d, h - d)] {
                        q.move_to(x, y);
                        q.line(i, j);
                    }
                    let (r, b) = (w - d, h - d);
                    face(&[(0., 0.), (w, 0.), (r, d), (d, d)], LESS_LIGHT);
                    face(&[(0., h), (d, b), (r, b), (w, h)], LESS_DARK);
                    face(&[(0., 0.), (d, d), (d, b), (0., h)], LIGHTER);
                    face(&[(w, 0.), (w, h), (r, b), (r, d)], DARKER);
                }
                "foldedCorner" => {
                    let d = s * a1(16667.).clamp(0., 0.5);
                    p.v = vec![(vec![(0., 0.), (w, 0.), (w, h - d), (w - d, h), (0., h)], true)];
                    q.move_to(w - d, h);
                    q.line(w - d * 0.8, h - d * 0.8);
                    q.line(w, h - d);
                    face(&[(w - d, h), (w - d * 0.8, h - d * 0.8), (w, h - d)], LESS_DARK);
                }
                "flowChartPredefinedProcess" => {
                    for x in [w / 8., w * 7. / 8.] {
                        q.move_to(x, 0.);
                        q.line(x, h);
                    }
                }
                _ => {
                    q.move_to(w / 8., 0.);
                    q.line(w / 8., h);
                    q.move_to(0., h / 8.);
                    q.line(w, h / 8.);
                }
            }
            return Some([p.end(true, true)].into_iter().chain(faces).chain([q.end(false, true)]).collect());
        }
        "smileyFace" => {
            p.ellipse(cx, cy, cx, cy);
            let mut q = Pen::new(exact);
            q.ellipse(w * 0.35, h * 0.35, w * 0.05, h * 0.05);
            q.ellipse(w * 0.65, h * 0.35, w * 0.05, h * 0.05);
            let mut eyes = Pen::new(exact);
            eyes.ellipse(w * 0.35, h * 0.35, w * 0.05, h * 0.05);
            eyes.ellipse(w * 0.65, h * 0.35, w * 0.05, h * 0.05);
            let k = h * a1(4653.);
            q.move_to(w * 0.24, h * 0.72 - k);
            q.cubic((w * 0.35, h * 0.72 + k * 1.7), (w * 0.65, h * 0.72 + k * 1.7), (w * 0.76, h * 0.72 - k));
            return Some([p.end(true, true)].into_iter().chain(eyes.face(LESS_DARK)).chain([q.end(false, true)]).collect());
        }
        "leftBracket" | "rightBracket" | "leftBrace" | "rightBrace" | "bracketPair" | "bracePair" => {
            // The right half is the left one mirrored.
            let brace = name.contains("rac") && name.contains("Brace") || name == "bracePair";
            let para = name.ends_with("Pair");
            let g = if brace && !para { (s * a1(8333.)).min(h / 4.) } else if brace { s * a1(8333.) } else { s * a1(if para { 16667. } else { 8333. }) };
            let an = if para { if brace { 2. * g } else { g } } else { w };
            let middle = if brace && !para { h * a("adj2", 50000.) } else { cy };
            let mut left = Pen::new(exact);
            left.move_to(an, h);
            if brace {
                let m = an / 2.;
                left.arc(m, g, PI / 2., PI / 2.);
                left.line(m, middle + g);
                left.arc(m, g, 0., -PI / 2.);
                left.arc(m, g, PI / 2., -PI / 2.);
                left.line(m, g);
                left.arc(m, g, PI, PI / 2.);
            } else {
                left.arc(an, g, PI / 2., PI / 2.);
                left.line(0., g);
                left.arc(an, g, PI, PI / 2.);
            }
            let right: Vec<Point> = left.v[0].0.iter().map(|q| (w - q.0, q.1)).collect();
            if para || name.starts_with("left") {
                p.curves.extend(&left.curves);
                p.v.push((left.v.remove(0).0, false));
            }
            if para || name.starts_with("right") {
                p.curves.extend(left.curves.iter().map(|c| (p.v.len(), c.1)));
                p.v.push((right, false));
            }
            // What they enclose has the fill, without a line.
            let inside = (!exact).then(|| {
                let mut f = Pen::new(false);
                if para {
                    f.poly(&p.v[0].0.iter().chain(p.v[1].0.iter().rev()).copied().collect::<Vec<_>>());
                } else {
                    f.poly(&p.v[0].0);
                }
                f.end(true, false)
            });
            return Some(inside.into_iter().chain([p.end(false, true)]).collect());
        }
        "line" | "straightConnector1" => {
            p.move_to(0., 0.);
            p.line(w, h);
            return Some(vec![p.end(false, true)]);
        }
        "bentConnector2" => {
            p.move_to(0., 0.);
            p.line(w, 0.);
            p.line(w, h);
            return Some(vec![p.end(false, true)]);
        }
        "bentConnector3" | "bentConnector4" | "bentConnector5" => {
            let x = w * a1(50000.);
            p.move_to(0., 0.);
            p.line(x, 0.);
            if name == "bentConnector3" {
                p.line(x, h);
            } else {
                let y = h * a("adj2", 50000.);
                p.line(x, y);
                let end = if name == "bentConnector5" { w * a("adj3", 50000.) } else { w };
                p.line(end, y);
                p.line(end, h);
            }
            p.line(w, h);
            return Some(vec![p.end(false, true)]);
        }
        "curvedConnector2" => {
            p.move_to(0., 0.);
            p.cubic((cx, 0.), (w, cy), (w, h));
            return Some(vec![p.end(false, true)]);
        }
        "curvedConnector3" => {
            let x = w * a1(50000.);
            p.move_to(0., 0.);
            p.cubic((x * 0.5, 0.), (x, h / 4.), (x, cy));
            p.cubic((x, h * 0.75), ((x + w) / 2., h), (w, h));
            return Some(vec![p.end(false, true)]);
        }
        _ => return crate::presets::paths(name, aj, w, h, exact),
    }
    Some(vec![p.end(true, true)])
}

/// Custom shape: paths with formulas.
pub fn custom(g: &Node, w: f32, h: f32) -> Vec<GeomPath> {
    custom_with(g, w, h, false)
}
/// The same with its curves (`GeomPath::curves`), to edit its points.
pub fn custom_curves(g: &Node, w: f32, h: f32) -> Vec<GeomPath> {
    custom_with(g, w, h, true)
}
fn custom_with(g: &Node, w: f32, h: f32, exact: bool) -> Vec<GeomPath> {
    // The numbers of its formulas are in EMU.
    let (we, he) = (w * EMU, h * EMU);
    let v = sized_guides(g, we, he);
    let mut o = paths(g, &v, we, he, exact);
    for p in o.iter_mut().flat_map(|p| &mut p.contours).flat_map(|c| &mut c.0) {
        *p = (p.0 / EMU, p.1 / EMU);
    }
    o
}
const EMU: f32 = 12_700.;
/// Where the text of a custom shape goes (left, top, right and bottom), if it says and there is room.
pub fn custom_text_area(g: &Node, w: f32, h: f32) -> Option<[f32; 4]> {
    let r = g.child("rect")?;
    let at = |k: &str| r.attr(k);
    if (at("l"), at("t"), at("r"), at("b")) == (Some("l"), Some("t"), Some("r"), Some("b")) {
        return None;
    }
    let v = sized_guides(g, w * EMU, h * EMU);
    let n = |k: &str| at(k).map(|t| guide_value(&v, t) as f32 / EMU);
    let a = [n("l")?, n("t")?, n("r")?, n("b")?];
    (a[2] - a[0] > 1. && a[3] - a[1] > 1. && a.iter().all(|x| x.abs() <= 2. * w.max(h))).then_some(a)
}
/// Every guide of a custom shape; the size, in EMU.
pub fn sized_guides(g: &Node, w: f32, h: f32) -> HashMap<String, f64> {
    guides(g, w, h, &|_| None)
}
/// Value of a guide or a number written in a formula.
pub fn guide_value(v: &HashMap<String, f64>, t: &str) -> f64 {
    t.parse::<f64>().ok().or_else(|| v.get(t).copied()).filter(|x| x.is_finite()).unwrap_or(0.)
}
/// The result of one of the operations of the guides.
pub(crate) fn formula(op: &str, x: f64, y: f64, z: f64) -> f64 {
    let rad = |a: f64| (a / 60_000.).to_radians();
    let r = match op {
        "*/" => if z == 0. { 0. } else { x * y / z },
        "+-" => x + y - z,
        "+/" => if z == 0. { 0. } else { (x + y) / z },
        "?:" => if x > 0. { y } else { z },
        "abs" => x.abs(),
        "at2" => y.atan2(x).to_degrees() * 60_000.,
        "cat2" => x * z.atan2(y).cos(),
        "sat2" => x * z.atan2(y).sin(),
        "cos" => x * rad(y).cos(),
        "sin" => x * rad(y).sin(),
        "tan" => x * rad(y).tan(),
        "max" => x.max(y),
        "min" => x.min(y),
        "mod" => (x * x + y * y + z * z).sqrt(),
        "pin" => y.max(x).min(z),
        "sqrt" => x.max(0.).sqrt(),
        _ => x,
    };
    if r.is_finite() { r } else { 0. }
}
/// An angle of a guide in radians, a whole turn at most.
pub(crate) fn turn(a: f64) -> f32 {
    (a / 60_000.).to_radians().clamp(-std::f64::consts::TAU, std::f64::consts::TAU) as f32
}
/// Every guide of a geometry, its adjust values replaced by those `aj` gives.
pub(crate) fn guides(g: &Node, w: f32, h: f32, aj: &dyn Fn(&str) -> Option<f64>) -> HashMap<String, f64> {
    let mut v: HashMap<String, f64> = HashMap::new();
    let (wd, hd) = (w as f64, h as f64);
    let s = wd.min(hd);
    for (k, x) in [
        ("w", wd), ("h", hd), ("l", 0.), ("t", 0.), ("r", wd), ("b", hd), ("hc", wd / 2.), ("vc", hd / 2.), ("ss", s), ("ls", wd.max(hd)),
        ("cd2", 10_800_000.), ("cd4", 5_400_000.), ("cd8", 2_700_000.), ("3cd4", 16_200_000.), ("3cd8", 8_100_000.), ("5cd8", 13_500_000.), ("7cd8", 18_900_000.),
    ] {
        v.insert(k.into(), x);
    }
    for n in [2, 3, 4, 5, 6, 8, 10, 12, 16, 32] {
        v.insert(format!("wd{n}"), wd / n as f64);
        v.insert(format!("hd{n}"), hd / n as f64);
        v.insert(format!("ssd{n}"), s / n as f64);
    }
    let val = guide_value;
    for list in ["avLst", "gdLst"] {
        for d in g.child(list).into_iter().flat_map(|l| l.all_items("gd")).take(2000) {
            let (Some(n), Some(f)) = (d.attr("name"), d.attr("fmla")) else { continue };
            if list == "avLst" {
                if let Some(x) = aj(n).filter(|x| x.is_finite()) {
                    v.insert(n.into(), x);
                    continue;
                }
            }
            let mut t = f.split_whitespace();
            let op = t.next().unwrap_or("");
            let a: Vec<f64> = t.map(|x| val(&v, x)).collect();
            let (x, y, z) = (a.first().copied().unwrap_or(0.), a.get(1).copied().unwrap_or(0.), a.get(2).copied().unwrap_or(0.));
            v.insert(n.into(), formula(op, x, y, z));
        }
    }
    v
}
/// The paths of a geometry with its guides already worked out.
pub(crate) fn paths(g: &Node, v: &HashMap<String, f64>, w: f32, h: f32, exact: bool) -> Vec<GeomPath> {
    let (wd, hd) = (w as f64, h as f64);
    let val = guide_value;
    let mut o = vec![];
    for c in g.child("pathLst").into_iter().flat_map(|l| l.all_items("path")).take(500) {
        let dim = |k: &str, d: f64| c.num::<f64>(k).filter(|x| *x > 0.).map_or(1., |x| d / x);
        let (ex, ey) = (dim("w", wd), dim("h", hd));
        let mut p = Pen::new(exact);
        for m in &c.children {
            let q: Vec<Point> = m.all_items("pt").map(|t| ((val(v, t.attr("x").unwrap_or("0")) * ex) as f32, (val(v, t.attr("y").unwrap_or("0")) * ey) as f32)).collect();
            match (&*m.name, &q[..]) {
                ("moveTo", [a]) => p.move_to(a.0, a.1),
                ("lnTo", [a]) => p.line(a.0, a.1),
                ("cubicBezTo", [a, b, c]) => p.cubic(*a, *b, *c),
                ("quadBezTo", [a, b]) => p.quad(*a, *b),
                ("arcTo", _) => {
                    let n = |k: &str| val(v, m.attr(k).unwrap_or("0"));
                    p.arc_scaled((n("wR") as f32, n("hR") as f32), (ex as f32, ey as f32), turn(n("stAng")), turn(n("swAng")));
                }
                ("close", _) => p.close(),
                _ => {}
            }
        }
        let shade = match c.attr("fill") {
            Some("lighten") => LIGHTER,
            Some("lightenLess") => LESS_LIGHT,
            Some("darkenLess") => LESS_DARK,
            Some("darken") => DARKER,
            _ => 0.,
        };
        o.push(GeomPath { shade, ..p.end(c.attr("fill") != Some("none"), !matches!(c.attr("stroke"), Some("0" | "false"))) });
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_fit_their_box() {
        for n in ["rect", "roundRect", "ellipse", "triangle", "hexagon", "star5", "rightArrow", "donut", "pie", "blockArc", "can", "leftBrace", "bracePair", "chevron", "noSmoking", "octagon", "flowChartOnlineStorage", "flowChartOfflineStorage", "flowChartMagneticDrum", "flowChartMagneticTape", "flowChartDisplay", "flowChartSort", "pieWedge", "mathDivide", "leftUpArrow", "leftRightUpArrow"] {
            let t = preset(n, &|_| None, 200., 100.).unwrap();
            for q in t.iter().flat_map(|t| &t.contours).flat_map(|c| &c.0) {
                assert!((-0.5..=200.5).contains(&q.0) && (-0.5..=100.5).contains(&q.1), "{n}: {q:?}");
            }
        }
        assert!(preset("nada", &|_| None, 1., 1.).is_none());
        // Absurd measurements do not fail.
        for (w, h) in [(0., 0.), (0., 50.), (1e6, 1.)] {
            for n in ["mathDivide", "doubleWave", "leftUpArrow", "flowChartMultidocument", "wedgeRectCallout", "noSmoking", "mathMultiply", "cloud", "arc", "bentArrow"] {
                preset(n, &|_| Some(-9e9), w, h);
            }
        }
    }
    /// The lid of a cylinder is lighter, and a brace is filled without joining its ends.
    #[test]
    fn the_ends_of_a_terminator_are_a_part_of_its_width() {
        for h in [50., 200.] {
            let v = preset("flowChartTerminator", &|_| None, 216., h).unwrap();
            let top: Vec<f32> = v[0].contours[0].0.iter().filter(|p| p.1.abs() < 0.01).map(|p| p.0).collect();
            let (a, b) = (top.iter().copied().fold(f32::MAX, f32::min), top.iter().copied().fold(0., f32::max));
            assert!((a - 34.75).abs() < 0.1 && (b - 181.25).abs() < 0.1, "{h}: {a} {b}");
        }
    }
    #[test]
    fn faces_have_their_shade() {
        let shades = |n: &str| preset(n, &|_| None, 200., 100.).unwrap().iter().filter(|g| g.fill && g.shade != 0.).map(|g| g.shade > 0.).collect::<Vec<_>>();
        assert_eq!(shades("can"), [true]);
        assert_eq!(shades("cube"), [true, false]);
        assert!(shades("rect").is_empty() && preset_curves("can", &|_| None, 200., 100.).unwrap().iter().all(|g| g.shade == 0.));
        assert!(preset("leftBrace", &|_| None, 20., 100.).unwrap().iter().any(|g| g.fill && !g.line));
        let x = b"<a:custGeom><a:pathLst><a:path w='1' h='1' fill='darkenLess'><a:moveTo><a:pt x='0' y='0'/></a:moveTo><a:lnTo><a:pt x='1' y='1'/></a:lnTo></a:path></a:pathLst></a:custGeom>";
        assert_eq!(custom(&Node::read(x).unwrap(), 10., 10.)[0].shade, LESS_DARK);
    }
    #[test]
    fn curves_of_presets() {
        let flat = |g: &GeomPath| -> f32 { g.contours.iter().map(|c| (0..c.0.len()).map(|i| { let (a, b) = (c.0[i], c.0[(i + 1) % c.0.len()]); a.0 * b.1 - b.0 * a.1 }).sum::<f32>().abs()).sum() };
        for n in ["rect", "roundRect", "ellipse", "pie", "chord", "arc", "blockArc", "can", "leftBrace", "bracePair", "heart", "cloud", "wedgeRoundRectCallout", "wedgeEllipseCallout", "smileyFace", "wave", "noSmoking", "curvedConnector3"] {
            let (a, b) = (preset(n, &|_| None, 200., 100.).unwrap(), preset_curves(n, &|_| None, 200., 100.).unwrap());
            // The faces and the inside of a brace are only painted: they have no points to edit.
            let a: Vec<_> = a.into_iter().filter(|g| g.shade == 0. && (g.line || !n.contains("brace") && !n.contains("Brace"))).collect();
            assert_eq!(a.len(), b.len(), "{n}");
            for (a, b) in a.iter().zip(&b) {
                assert!(a.curves.is_empty());
                // Flattened again, both enclose the same.
                let mut p = Pen::default();
                for (k, c) in b.contours.iter().enumerate() {
                    p.move_to(c.0[0].0, c.0[0].1);
                    let mut i = 1;
                    while i < c.0.len() {
                        if b.curves.contains(&(k, i)) {
                            p.cubic(c.0[i], c.0[i + 1], c.0[i + 2]);
                            i += 3;
                        } else {
                            p.line(c.0[i].0, c.0[i].1);
                            i += 1;
                        }
                    }
                }
                let (x, y) = (flat(a), flat(&p.end(true, true)));
                assert!((x - y).abs() <= x * 0.02 + 1., "{n}: {x} {y}");
            }
        }
        let e = preset_curves("ellipse", &|_| None, 200., 100.).unwrap();
        assert_eq!((e[0].curves.len(), e[0].contours[0].0.len()), (4, 13));
    }
    #[test]
    fn custom_with_formulas() {
        let x = "<a:custGeom xmlns:a='x'><a:gdLst><a:gd name='m' fmla='*/ w 1 2'/><a:gd name='z' fmla='*/ w 1 0'/></a:gdLst><a:pathLst><a:path><a:moveTo><a:pt x='z' y='0'/></a:moveTo><a:lnTo><a:pt x='m' y='h'/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom>";
        let t = custom(&Node::read(x.as_bytes()).unwrap(), 10., 20.);
        assert_eq!(t[0].contours, [(vec![(0., 0.), (5., 20.)], true)]);
    }
}
