//! Outlines of Office shapes, preset or custom.
use ooxml::xml::Nodo;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

pub type Punto = (f32, f32);
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trazado {
    /// Points, and whether it is closed.
    pub contornos: Vec<(Vec<Punto>, bool)>,
    pub relleno: bool,
    pub linea: bool,
}
const MAX_PUNTOS: usize = 60_000;

/// Records contours as it goes, with curves already flattened into straight lines.
#[derive(Default)]
struct Pluma {
    v: Vec<(Vec<Punto>, bool)>,
    n: usize,
}
impl Pluma {
    fn pos(&self) -> Punto {
        self.v.last().and_then(|c| c.0.last()).copied().unwrap_or((0., 0.))
    }
    fn mover(&mut self, x: f32, y: f32) {
        self.v.push((vec![(x, y)], false));
    }
    fn linea(&mut self, x: f32, y: f32) {
        self.n += 1;
        if self.n > MAX_PUNTOS || !x.is_finite() || !y.is_finite() {
            return;
        }
        match self.v.last_mut() {
            Some((c, false)) => c.push((x, y)),
            // After closing, it continues from where it started.
            Some((c, true)) => {
                let a = c[0];
                self.v.push((vec![a, (x, y)], false));
            }
            None => self.mover(x, y),
        }
    }
    fn cubica(&mut self, a: Punto, b: Punto, c: Punto) {
        let o = self.pos();
        let largo = (a.0 - o.0).hypot(a.1 - o.1) + (b.0 - a.0).hypot(b.1 - a.1) + (c.0 - b.0).hypot(c.1 - b.1);
        let n = (largo.sqrt() * 1.3).ceil().clamp(8., 64.) as usize;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let u = 1. - t;
            let k = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
            self.linea(k[0] * o.0 + k[1] * a.0 + k[2] * b.0 + k[3] * c.0, k[0] * o.1 + k[1] * a.1 + k[2] * b.1 + k[3] * c.1);
        }
    }
    /// Arc from the current position. Angles in radians, clockwise.
    fn arco(&mut self, rx: f32, ry: f32, desde: f32, giro: f32) {
        // Office angles are the visible ones, not those of the ellipse parameter.
        let real = |a: f32| if rx == 0. || ry == 0. { a } else { let v = (a.sin() * rx).atan2(a.cos() * ry); v + ((a - v) / TAU).round() * TAU };
        let (a, b) = (real(desde), real(desde + giro));
        let (x, y) = self.pos();
        let (cx, cy) = (x - rx * a.cos(), y - ry * a.sin());
        let n = ((b - a).abs() * (rx.abs().max(ry.abs()) / 2.).sqrt().clamp(2., 12.)).ceil().clamp(1., 120.) as usize;
        for i in 1..=n {
            let t = a + (b - a) * i as f32 / n as f32;
            self.linea(cx + rx * t.cos(), cy + ry * t.sin());
        }
    }
    fn cerrar(&mut self) {
        if let Some(c) = self.v.last_mut() {
            c.1 = true;
        }
    }
    fn poli(&mut self, p: &[Punto]) {
        self.v.push((p.to_vec(), true));
    }
    fn elipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32) {
        self.mover(cx - rx, cy);
        self.arco(rx, ry, PI, TAU);
        self.cerrar();
    }
    /// Rectangle with one radius per corner, starting top left. Negative: straight cut.
    fn redondo(&mut self, x: f32, y: f32, w: f32, h: f32, r: [f32; 4]) {
        let esquinas = [(x, y, 0., 1., 1., 0.), (x + w, y, -1., 0., 0., 1.), (x + w, y + h, 0., -1., -1., 0.), (x, y + h, 1., 0., 0., -1.)];
        let mut primera = true;
        for (i, (ex, ey, ax, ay, bx, by)) in esquinas.into_iter().enumerate() {
            let q = r[i].abs();
            let a = (ex + ax * q, ey + ay * q);
            if primera {
                self.mover(a.0, a.1);
                primera = false;
            } else {
                self.linea(a.0, a.1);
            }
            if r[i] > 0. {
                self.arco(q, q, PI + i as f32 * PI / 2., PI / 2.);
            } else if r[i] < 0. {
                self.linea(ex + bx * q, ey + by * q);
            }
        }
        self.cerrar();
    }
    fn fin(self, relleno: bool, linea: bool) -> Trazado {
        Trazado { contornos: self.v, relleno, linea }
    }
}

fn regular(p: &mut Pluma, w: f32, h: f32, n: usize, hondo: Option<f32>) {
    let k = if hondo.is_some() { n * 2 } else { n };
    let v: Vec<Punto> = (0..k)
        .map(|i| {
            let a = -PI / 2. + TAU * i as f32 / k as f32;
            let r = if i % 2 == 1 { hondo.unwrap_or(1.) } else { 1. };
            (w / 2. + a.cos() * r * w / 2., h / 2. + a.sin() * r * h / 2.)
        })
        .collect();
    // It is stretched to fill its box, as Office does.
    let lim = |f: fn(&Punto) -> f32| v.iter().map(f).fold((f32::MAX, f32::MIN), |a, b| (a.0.min(b), a.1.max(b)));
    let ((x0, x1), (y0, y1)) = (lim(|p| p.0), lim(|p| p.1));
    let (dx, dy) = ((x1 - x0).max(1e-3), (y1 - y0).max(1e-3));
    let v: Vec<_> = v.into_iter().map(|p| ((p.0 - x0) / dx * w, (p.1 - y0) / dy * h)).collect();
    p.poli(&v);
}

/// Preset shape. `aj` are its adjust values; `None` if unknown.
pub fn prefijada(nombre: &str, aj: &dyn Fn(&str) -> Option<f32>, w: f32, h: f32) -> Option<Vec<Trazado>> {
    let s = w.min(h);
    let a = |n: &str, d: f32| aj(n).unwrap_or(d) / 100_000.;
    // The first adjust value has two names.
    let a1 = |d: f32| aj("adj").or(aj("adj1")).unwrap_or(d) / 100_000.;
    let ang = |n: &str, d: f32| aj(n).unwrap_or(d) / 60_000. * PI / 180.;
    let mut p = Pluma::default();
    let (cx, cy) = (w / 2., h / 2.);
    match nombre {
        "rect" | "flowChartProcess" | "actionButtonBlank" => p.poli(&[(0., 0.), (w, 0.), (w, h), (0., h)]),
        "roundRect" => p.redondo(0., 0., w, h, [s * a1(16667.).clamp(0., 0.5); 4]),
        "flowChartAlternateProcess" => p.redondo(0., 0., w, h, [s / 6.; 4]),
        "flowChartTerminator" => p.redondo(0., 0., w, h, [s / 2.; 4]),
        "plaque" => {
            let r = s * a1(16667.).clamp(0., 0.5);
            for (i, (x, y)) in [(0., r), (w - r, 0.), (w, h - r), (r, h)].into_iter().enumerate() {
                if i == 0 { p.mover(x, y) } else { p.linea(x, y) }
                p.arco(r, r, PI / 2. * (1. + i as f32), -PI / 2.);
            }
            p.cerrar();
        }
        "round1Rect" => p.redondo(0., 0., w, h, [0., s * a1(16667.).clamp(0., 0.5), 0., 0.]),
        "round2SameRect" => {
            let (r, q) = (s * a1(16667.).clamp(0., 0.5), s * a("adj2", 0.).clamp(0., 0.5));
            p.redondo(0., 0., w, h, [r, r, q, q])
        }
        "round2DiagRect" => {
            let (r, q) = (s * a1(16667.).clamp(0., 0.5), s * a("adj2", 0.).clamp(0., 0.5));
            p.redondo(0., 0., w, h, [r, q, r, q])
        }
        "snip1Rect" => p.redondo(0., 0., w, h, [0., -s * a1(16667.).clamp(0., 0.5), 0., 0.]),
        "snip2SameRect" => {
            let (r, q) = (-s * a1(16667.).clamp(0., 0.5), -s * a("adj2", 0.).clamp(0., 0.5));
            p.redondo(0., 0., w, h, [r, r, q, q])
        }
        "snip2DiagRect" => {
            let (r, q) = (-s * a1(0.).clamp(0., 0.5), -s * a("adj2", 16667.).clamp(0., 0.5));
            p.redondo(0., 0., w, h, [r, q, r, q])
        }
        "snipRoundRect" => p.redondo(0., 0., w, h, [s * a1(16667.).clamp(0., 0.5), -s * a("adj2", 16667.).clamp(0., 0.5), 0., 0.]),
        "flowChartPunchedCard" => p.poli(&[(0., h / 5.), (w / 5., 0.), (w, 0.), (w, h), (0., h)]),
        "ellipse" | "flowChartConnector" | "flowChartOr" | "flowChartSummingJunction" => p.elipse(cx, cy, cx, cy),
        "triangle" | "flowChartExtract" => p.poli(&[(w * a1(50000.).clamp(0., 1.), 0.), (w, h), (0., h)]),
        "flowChartMerge" => p.poli(&[(0., 0.), (w, 0.), (cx, h)]),
        "rtTriangle" => p.poli(&[(0., 0.), (w, h), (0., h)]),
        "diamond" | "flowChartDecision" => p.poli(&[(cx, 0.), (w, cy), (cx, h), (0., cy)]),
        "parallelogram" | "flowChartInputOutput" => {
            let d = if nombre == "parallelogram" { (s * a1(25000.)).clamp(0., w) } else { w / 5. };
            p.poli(&[(d, 0.), (w, 0.), (w - d, h), (0., h)])
        }
        "trapezoid" => {
            let d = (s * a1(25000.)).clamp(0., cx);
            p.poli(&[(d, 0.), (w - d, 0.), (w, h), (0., h)])
        }
        "flowChartManualOperation" => p.poli(&[(0., 0.), (w, 0.), (w * 0.8, h), (w * 0.2, h)]),
        "flowChartManualInput" => p.poli(&[(0., h / 5.), (w, 0.), (w, h), (0., h)]),
        "flowChartOffpageConnector" => p.poli(&[(0., 0.), (w, 0.), (w, h * 0.8), (cx, h), (0., h * 0.8)]),
        "flowChartPreparation" => p.poli(&[(w / 5., 0.), (w * 0.8, 0.), (w, cy), (w * 0.8, h), (w / 5., h), (0., cy)]),
        "flowChartDelay" => {
            p.mover(0., 0.);
            p.linea(cx, 0.);
            p.arco(cx, cy, -PI / 2., PI);
            p.linea(0., h);
            p.cerrar();
        }
        "flowChartDocument" => {
            p.mover(0., 0.);
            p.linea(w, 0.);
            p.linea(w, h * 0.8);
            p.cubica((cx, h * 0.8), (cx, h * 1.1), (0., h * 0.94));
            p.cerrar();
        }
        "pentagon" => regular(&mut p, w, h, 5, None),
        "heptagon" => regular(&mut p, w, h, 7, None),
        "decagon" => regular(&mut p, w, h, 10, None),
        "dodecagon" => regular(&mut p, w, h, 12, None),
        "hexagon" => {
            let d = (s * a1(25000.)).clamp(0., cx);
            p.poli(&[(d, 0.), (w - d, 0.), (w, cy), (w - d, h), (d, h), (0., cy)])
        }
        "octagon" => p.redondo(0., 0., w, h, [-s * a1(29289.).clamp(0., 0.5); 4]),
        "homePlate" => {
            let d = (s * a1(50000.)).clamp(0., w);
            p.poli(&[(0., 0.), (w - d, 0.), (w, cy), (w - d, h), (0., h)])
        }
        "chevron" => {
            let d = (s * a1(50000.)).clamp(0., w);
            p.poli(&[(0., 0.), (w - d, 0.), (w, cy), (w - d, h), (0., h), (d, cy)])
        }
        "star4" => regular(&mut p, w, h, 4, Some(a1(12500.).clamp(0., 0.5) * 2.)),
        "star5" => regular(&mut p, w, h, 5, Some(a1(19098.).clamp(0., 0.5) * 2.)),
        "star6" => regular(&mut p, w, h, 6, Some(a1(28868.).clamp(0., 0.5) * 2.)),
        "star7" => regular(&mut p, w, h, 7, Some(a1(34601.).clamp(0., 0.5) * 2.)),
        "star8" | "star10" | "star12" | "star16" | "star24" | "star32" => {
            let n = nombre[4..].parse().unwrap_or(8);
            regular(&mut p, w, h, n, Some(a1(if n == 10 { 42533. } else { 37500. }).clamp(0., 0.5) * 2.))
        }
        "irregularSeal1" | "irregularSeal2" => regular(&mut p, w, h, 12, Some(0.6)),
        "rightArrow" | "leftArrow" | "notchedRightArrow" | "stripedRightArrow" | "upArrow" | "downArrow" => {
            let vert = matches!(nombre, "upArrow" | "downArrow");
            let (l, g) = if vert { (h, w) } else { (w, h) };
            let (c, d) = (g * a1(50000.).clamp(0., 1.) / 2., (s * a("adj2", 50000.)).clamp(0., l));
            let m = g / 2.;
            let mut v = vec![(0., m - c), (l - d, m - c), (l - d, 0.), (l, m), (l - d, g), (l - d, m + c), (0., m + c)];
            if nombre == "notchedRightArrow" {
                v.push((c * d / m.max(1e-3), m));
            }
            let v: Vec<_> = v
                .into_iter()
                .map(|(x, y)| match nombre {
                    "leftArrow" => (w - x, y),
                    "downArrow" => (y, x),
                    "upArrow" => (y, h - x),
                    _ => (x, y),
                })
                .collect();
            p.poli(&v);
        }
        "leftRightArrow" | "upDownArrow" => {
            let vert = nombre == "upDownArrow";
            let (l, g) = if vert { (h, w) } else { (w, h) };
            let (c, d) = (g * a1(50000.).clamp(0., 1.) / 2., (s * a("adj2", 50000.)).clamp(0., l / 2.));
            let m = g / 2.;
            let v = [(0., m), (d, 0.), (d, m - c), (l - d, m - c), (l - d, 0.), (l, m), (l - d, g), (l - d, m + c), (d, m + c), (d, g)];
            p.poli(&v.map(|(x, y)| if vert { (y, x) } else { (x, y) }));
        }
        "rightArrowCallout" | "leftArrowCallout" | "upArrowCallout" | "downArrowCallout" => {
            let vert = nombre.starts_with("up") || nombre.starts_with("down");
            let (l, g) = if vert { (h, w) } else { (w, h) };
            let (c, d, t, k) = (s * a1(25000.) / 2., s * a("adj2", 25000.), s * a("adj3", 25000.), l * a("adj4", 64977.));
            let m = g / 2.;
            let v = [(0., 0.), (k, 0.), (k, m - c), (l - t, m - c), (l - t, m - d), (l, m), (l - t, m + d), (l - t, m + c), (k, m + c), (k, g), (0., g)];
            p.poli(&v.map(|(x, y)| match &nombre[..2] {
                "le" => (w - x, y),
                "do" => (y, x),
                "up" => (y, h - x),
                _ => (x, y),
            }))
        }
        "quadArrow" => {
            let (c, d, t) = (s * a1(22500.) / 2., s * a("adj2", 22500.), s * a("adj3", 22500.));
            p.poli(&[
                (0., cy), (t, cy - d), (t, cy - c), (cx - c, cy - c), (cx - c, t), (cx - d, t), (cx, 0.), (cx + d, t), (cx + c, t), (cx + c, cy - c), (w - t, cy - c), (w - t, cy - d),
                (w, cy), (w - t, cy + d), (w - t, cy + c), (cx + c, cy + c), (cx + c, h - t), (cx + d, h - t), (cx, h), (cx - d, h - t), (cx - c, h - t), (cx - c, cy + c), (t, cy + c), (t, cy + d),
            ])
        }
        "bentArrow" => {
            let (g, c, l, r) = (s * a1(25000.), s * a("adj2", 25000.), s * a("adj3", 25000.), s * a("adj4", 43750.));
            p.mover(0., h);
            p.linea(0., c - g / 2. + r);
            p.arco(r, r, PI, PI / 2.);
            p.linea(w - l, c - g / 2.);
            p.linea(w - l, 0.);
            p.linea(w, c);
            p.linea(w - l, c * 2.);
            p.linea(w - l, c + g / 2.);
            let q = (r - g).max(0.);
            p.linea(g + q, c + g / 2.);
            p.arco(q, q, -PI / 2., -PI / 2.);
            p.linea(g, h);
            p.cerrar();
        }
        "bentUpArrow" => {
            let (g, c, l) = (s * a1(25000.), s * a("adj2", 25000.), s * a("adj3", 25000.));
            p.poli(&[(0., h - g), (w - c - g / 2., h - g), (w - c - g / 2., l), (w - 2. * c, l), (w - c, 0.), (w, l), (w - c + g / 2., l), (w - c + g / 2., h), (0., h)])
        }
        "mathPlus" | "plus" | "flowChartCollate" if nombre != "flowChartCollate" => {
            let (g, m) = if nombre == "plus" { let q = s * a1(25000.).clamp(0., 0.5); ((w - 2. * q, h - 2. * q), 0.) } else { let q = s * a1(23520.); ((q, q), w * 0.13255) };
            let (x0, x1, y0, y1) = (cx - g.0 / 2., cx + g.0 / 2., cy - g.1 / 2., cy + g.1 / 2.);
            let n = if m == 0. { 0. } else { h * 0.13255 };
            p.poli(&[(x0, n), (x1, n), (x1, y0), (w - m, y0), (w - m, y1), (x1, y1), (x1, h - n), (x0, h - n), (x0, y1), (m, y1), (m, y0), (x0, y0)])
        }
        "flowChartCollate" => p.poli(&[(0., 0.), (w, 0.), (0., h), (w, h)]),
        "mathMinus" => {
            let (g, m) = (h * a1(23520.) / 2., w * 0.13255);
            p.poli(&[(m, cy - g), (w - m, cy - g), (w - m, cy + g), (m, cy + g)])
        }
        "mathMultiply" => {
            let g = s * a1(23520.) / 2.;
            let l = w.hypot(h);
            let (ux, uy) = (w / l, h / l);
            let (nx, ny) = (uy * g, ux * g);
            let m = 0.2;
            let k = g / (2. * ux * uy).max(0.05);
            p.poli(&[
                (w * m - nx, h * m + ny), (w * m + nx, h * m - ny), (cx, cy - k * 2. * uy * 1.), (w * (1. - m) - nx, h * m - ny), (w * (1. - m) + nx, h * m + ny), (cx + k * 2. * ux, cy),
                (w * (1. - m) + nx, h * (1. - m) - ny), (w * (1. - m) - nx, h * (1. - m) + ny), (cx, cy + k * 2. * uy), (w * m + nx, h * (1. - m) + ny), (w * m - nx, h * (1. - m) - ny), (cx - k * 2. * ux, cy),
            ])
        }
        "mathEqual" => {
            let (g, d, m) = (h * a1(23520.), h * a("adj2", 11760.) / 2., w * 0.13255);
            p.poli(&[(m, cy - d - g), (w - m, cy - d - g), (w - m, cy - d), (m, cy - d)]);
            p.poli(&[(m, cy + d), (w - m, cy + d), (w - m, cy + d + g), (m, cy + d + g)]);
        }
        "wedgeRectCallout" | "wedgeRoundRectCallout" | "wedgeEllipseCallout" | "cloudCallout" => {
            let (px, py) = (cx + w * a("adj1", -20833.), cy + h * a("adj2", 62500.));
            if matches!(nombre, "wedgeEllipseCallout" | "cloudCallout") {
                let t = ((py - cy) * cx).atan2((px - cx) * cy);
                let d = 11f32.to_radians();
                let e = |t: f32| (cx + cx * t.cos(), cy + cy * t.sin());
                p.mover(px, py);
                let n = 60;
                for i in 0..=n {
                    let q = e(t + d + (TAU - 2. * d) * i as f32 / n as f32);
                    p.linea(q.0, q.1);
                }
                p.cerrar();
            } else {
                let r = if nombre == "wedgeRoundRectCallout" { s * a("adj3", 16667.).clamp(0., 0.5) } else { 0. };
                p.redondo(0., 0., w, h, [r; 4]);
                // The pointer comes out of the side it points to.
                let (dx, dy) = ((px - cx) / w.max(1e-3), (py - cy) / h.max(1e-3));
                let c = &mut p.v[0].0;
                let (lado, en) = if dy.abs() >= dx.abs() { (if dy > 0. { 2 } else { 0 }, if dx < 0. { (w * 7. / 24., w / 2.4 * 0.4) } else { (w * 17. / 24., w / 6.) }) } else { (if dx > 0. { 1 } else { 3 }, if dy < 0. { (h * 7. / 24., h / 6.) } else { (h * 17. / 24., h / 6.) }) };
                let (m, g) = (en.0, en.1 / 1.5);
                let t = match lado {
                    0 => [(m - g, 0.), (px, py), (m + g, 0.)],
                    1 => [(w, m - g), (px, py), (w, m + g)],
                    2 => [(m + g, h), (px, py), (m - g, h)],
                    _ => [(0., m + g), (px, py), (0., m - g)],
                };
                if (px < 0. || px > w || py < 0. || py > h) && w > 0. && h > 0. {
                    // It is inserted into the straight stretch of that side.
                    let toca = |q: Punto| match lado { 0 => q.1 == 0., 1 => q.0 == w, 2 => q.1 == h, _ => q.0 == 0. };
                    let n = c.len();
                    if let Some(i) = (0..n).find(|i| {
                        let (q, z) = (c[*i], c[(*i + 1) % n]);
                        toca(q) && toca(z) && (q.0 - z.0).hypot(q.1 - z.1) > 2. * g
                    }) {
                        c.splice(i + 1..i + 1, t);
                    }
                }
            }
        }
        "cloud" => {
            let n = 11;
            let c: Vec<Punto> = (0..=n).map(|i| { let t = PI * 0.85 + TAU * i as f32 / n as f32; (cx + w * 0.4 * t.cos(), cy + h * 0.38 * t.sin()) }).collect();
            p.mover(c[0].0, c[0].1);
            for k in c.windows(2) {
                let (dx, dy) = (k[1].0 - k[0].0, k[1].1 - k[0].1);
                // Each bump bulges outwards.
                let (nx, ny) = (dy * 0.75, -dx * 0.75);
                p.cubica((k[0].0 + nx, k[0].1 + ny), (k[1].0 + nx, k[1].1 + ny), k[1]);
            }
            p.cerrar();
        }
        "pie" | "chord" | "arc" => {
            let (i, f) = if nombre == "arc" { (ang("adj1", 16_200_000.), ang("adj2", 0.)) } else { (ang("adj1", if nombre == "pie" { 0. } else { 2_700_000. }), ang("adj2", 16_200_000.)) };
            let g = (f - i).rem_euclid(TAU);
            let ini = { let t = (i.sin() * cx).atan2(i.cos() * cy); (cx + cx * t.cos(), cy + cy * t.sin()) };
            if nombre == "arc" {
                // The fill reaches the centre; the line is only the arc.
                let mut q = Pluma::default();
                q.mover(ini.0, ini.1);
                q.arco(cx, cy, i, g);
                let linea = q.v.clone();
                q.linea(cx, cy);
                q.cerrar();
                return Some(vec![q.fin(true, false), Trazado { contornos: linea, relleno: false, linea: true }]);
            }
            p.mover(ini.0, ini.1);
            p.arco(cx, cy, i, g);
            if nombre == "pie" {
                p.linea(cx, cy);
            }
            p.cerrar();
        }
        "blockArc" => {
            let (i, f, g) = (ang("adj1", 10_800_000.), ang("adj2", 0.), s * a("adj3", 25000.).clamp(0., 0.5));
            let giro = (f - i).rem_euclid(TAU);
            let e = |t: f32, rx: f32, ry: f32| { let q = (t.sin() * rx).atan2(t.cos() * ry); (cx + rx * q.cos(), cy + ry * q.sin()) };
            let a = e(i, cx, cy);
            p.mover(a.0, a.1);
            p.arco(cx, cy, i, giro);
            let (rx, ry) = (cx - g, cy - g);
            let b = e(f, rx, ry);
            p.linea(b.0, b.1);
            p.arco(rx, ry, f, -giro);
            p.cerrar();
        }
        "donut" => {
            let g = s * a1(25000.).clamp(0., 0.5);
            p.elipse(cx, cy, cx, cy);
            p.elipse(cx, cy, cx - g, cy - g);
        }
        "noSmoking" => {
            let g = s * a1(18750.).clamp(0., 0.5);
            p.elipse(cx, cy, cx, cy);
            let (rx, ry) = (cx - g, cy - g);
            let d = (g / 2. / rx.max(1e-3)).clamp(0., 1.).asin();
            for k in [0., PI] {
                let i = PI / 4. + k + d;
                let giro = PI - 2. * d;
                let t = (i.sin() * rx).atan2(i.cos() * ry);
                p.mover(cx + rx * t.cos(), cy + ry * t.sin());
                p.arco(rx, ry, i, giro);
                p.cerrar();
            }
        }
        "frame" => {
            let g = s * a1(12500.).clamp(0., 0.5);
            p.poli(&[(0., 0.), (w, 0.), (w, h), (0., h)]);
            p.poli(&[(g, g), (w - g, g), (w - g, h - g), (g, h - g)]);
        }
        "halfFrame" => {
            let (g, d) = (s * a1(33333.), s * a("adj2", 33333.));
            p.poli(&[(0., 0.), (w, 0.), (w - g * w / h.max(1e-3), g), (d, g), (d, h - d * h / w.max(1e-3)), (0., h)])
        }
        "corner" => {
            let (g, d) = (s * a1(50000.), s * a("adj2", 50000.));
            p.poli(&[(0., 0.), (d, 0.), (d, h - g), (w, h - g), (w, h), (0., h)])
        }
        "diagStripe" => {
            let k = a1(50000.);
            p.poli(&[(0., h * k), (w * k, 0.), (w, 0.), (0., h)])
        }
        "teardrop" => {
            let k = a1(100_000.);
            p.mover(0., cy);
            p.arco(cx, cy, PI, PI / 2.);
            let t = (cx + cx * k, cy - cy * k);
            p.cubica((cx + cx * k * 0.5, 0.), t, t);
            p.cubica(t, (w, cy - cy * k * 0.5), (w, cy));
            p.arco(cx, cy, 0., PI);
            p.cerrar();
        }
        "heart" => {
            p.mover(cx, h / 4.);
            p.cubica((w * 0.708, -h / 3.), (w * 1.5, h / 4.), (cx, h));
            p.cubica((-w * 0.5, h / 4.), (w * 0.292, -h / 3.), (cx, h / 4.));
            p.cerrar();
        }
        "sun" => {
            p.elipse(cx, cy, w * 0.25, h * 0.25);
            for i in 0..8 {
                let a = TAU * i as f32 / 8.;
                let e = |a: f32, r: f32| (cx + a.cos() * r * w, cy + a.sin() * r * h);
                p.poli(&[e(a, 0.5), e(a + 0.22, 0.34), e(a - 0.22, 0.34)]);
            }
        }
        "moon" => {
            let k = a1(50000.);
            p.mover(w, 0.);
            p.arco(w, cy, -PI / 2., -PI);
            p.arco(w * (1. - k), cy, PI / 2., PI);
            p.cerrar();
        }
        "lightningBolt" => {
            let v = [(8472., 0.), (12860., 6080.), (11050., 6797.), (16577., 12007.), (14767., 12877.), (21600., 21600.), (10012., 14915.), (12222., 13987.), (5022., 9705.), (7602., 8382.), (0., 3890.)];
            p.poli(&v.map(|(x, y)| (x / 21600. * w, y / 21600. * h)))
        }
        "wave" | "flowChartPunchedTape" => {
            let d = h * a1(12500.).clamp(0., 0.2);
            p.mover(0., d);
            p.cubica((w / 3., -d * 2.3), (w * 2. / 3., d * 4.3), (w, d));
            p.linea(w, h - d);
            p.cubica((w * 2. / 3., h + d * 2.3), (w / 3., h - d * 4.3), (0., h - d));
            p.cerrar();
        }
        "can" | "flowChartMagneticDisk" => {
            let d = if nombre == "can" { (s * a1(25000.) / 2.).min(h / 2.) } else { h / 6. };
            p.mover(0., d);
            p.arco(cx, d, PI, PI);
            p.linea(w, h - d);
            p.arco(cx, d, 0., PI);
            p.cerrar();
            let mut q = Pluma::default();
            q.mover(0., d);
            q.arco(cx, d, PI, -PI);
            return Some(vec![p.fin(true, true), q.fin(false, true)]);
        }
        "cube" => {
            let d = s * a1(25000.).clamp(0., 1.);
            p.poli(&[(0., d), (d, 0.), (w, 0.), (w, h - d), (w - d, h), (0., h)]);
            let mut q = Pluma::default();
            q.mover(0., d);
            q.linea(w - d, d);
            q.linea(w, 0.);
            q.mover(w - d, d);
            q.linea(w - d, h);
            return Some(vec![p.fin(true, true), q.fin(false, true)]);
        }
        "bevel" | "foldedCorner" | "flowChartPredefinedProcess" | "flowChartInternalStorage" => {
            p.poli(&[(0., 0.), (w, 0.), (w, h), (0., h)]);
            let mut q = Pluma::default();
            match nombre {
                "bevel" => {
                    let d = s * a1(12500.).clamp(0., 0.5);
                    q.poli(&[(d, d), (w - d, d), (w - d, h - d), (d, h - d)]);
                    for (x, y, i, j) in [(0., 0., d, d), (w, 0., w - d, d), (w, h, w - d, h - d), (0., h, d, h - d)] {
                        q.mover(x, y);
                        q.linea(i, j);
                    }
                }
                "foldedCorner" => {
                    let d = s * a1(16667.).clamp(0., 0.5);
                    p.v = vec![(vec![(0., 0.), (w, 0.), (w, h - d), (w - d, h), (0., h)], true)];
                    q.mover(w - d, h);
                    q.linea(w - d * 0.8, h - d * 0.8);
                    q.linea(w, h - d);
                }
                "flowChartPredefinedProcess" => {
                    for x in [w / 8., w * 7. / 8.] {
                        q.mover(x, 0.);
                        q.linea(x, h);
                    }
                }
                _ => {
                    q.mover(w / 8., 0.);
                    q.linea(w / 8., h);
                    q.mover(0., h / 8.);
                    q.linea(w, h / 8.);
                }
            }
            return Some(vec![p.fin(true, true), q.fin(false, true)]);
        }
        "smileyFace" => {
            p.elipse(cx, cy, cx, cy);
            let mut q = Pluma::default();
            q.elipse(w * 0.35, h * 0.35, w * 0.05, h * 0.05);
            q.elipse(w * 0.65, h * 0.35, w * 0.05, h * 0.05);
            let k = h * a1(4653.);
            q.mover(w * 0.24, h * 0.72 - k);
            q.cubica((w * 0.35, h * 0.72 + k * 1.7), (w * 0.65, h * 0.72 + k * 1.7), (w * 0.76, h * 0.72 - k));
            return Some(vec![p.fin(true, true), q.fin(false, true)]);
        }
        "leftBracket" | "rightBracket" | "leftBrace" | "rightBrace" | "bracketPair" | "bracePair" => {
            // The right half is the left one mirrored.
            let llave = nombre.contains("rac") && nombre.contains("Brace") || nombre == "bracePair";
            let par = nombre.ends_with("Pair");
            let g = if llave && !par { (s * a1(8333.)).min(h / 4.) } else if llave { s * a1(8333.) } else { s * a1(if par { 16667. } else { 8333. }) };
            let an = if par { if llave { 2. * g } else { g } } else { w };
            let medio = if llave && !par { h * a("adj2", 50000.) } else { cy };
            let mut izq = Pluma::default();
            izq.mover(an, h);
            if llave {
                let m = an / 2.;
                izq.arco(m, g, PI / 2., PI / 2.);
                izq.linea(m, medio + g);
                izq.arco(m, g, 0., -PI / 2.);
                izq.arco(m, g, PI / 2., -PI / 2.);
                izq.linea(m, g);
                izq.arco(m, g, PI, PI / 2.);
            } else {
                izq.arco(an, g, PI / 2., PI / 2.);
                izq.linea(0., g);
                izq.arco(an, g, PI, PI / 2.);
            }
            let der: Vec<Punto> = izq.v[0].0.iter().map(|q| (w - q.0, q.1)).collect();
            if par || nombre.starts_with("left") {
                p.v.push((izq.v.remove(0).0, false));
            }
            if par || nombre.starts_with("right") {
                p.v.push((der, false));
            }
            return Some(vec![p.fin(false, true)]);
        }
        "line" | "straightConnector1" => {
            p.mover(0., 0.);
            p.linea(w, h);
            return Some(vec![p.fin(false, true)]);
        }
        "bentConnector2" => {
            p.mover(0., 0.);
            p.linea(w, 0.);
            p.linea(w, h);
            return Some(vec![p.fin(false, true)]);
        }
        "bentConnector3" | "bentConnector4" | "bentConnector5" => {
            let x = w * a1(50000.);
            p.mover(0., 0.);
            p.linea(x, 0.);
            if nombre == "bentConnector3" {
                p.linea(x, h);
            } else {
                let y = h * a("adj2", 50000.);
                p.linea(x, y);
                let fin = if nombre == "bentConnector5" { w * a("adj3", 50000.) } else { w };
                p.linea(fin, y);
                p.linea(fin, h);
            }
            p.linea(w, h);
            return Some(vec![p.fin(false, true)]);
        }
        "curvedConnector2" => {
            p.mover(0., 0.);
            p.cubica((cx, 0.), (w, cy), (w, h));
            return Some(vec![p.fin(false, true)]);
        }
        "curvedConnector3" | "curvedConnector4" | "curvedConnector5" => {
            let x = w * a1(50000.);
            p.mover(0., 0.);
            p.cubica((x * 0.5, 0.), (x, h / 4.), (x, cy));
            p.cubica((x, h * 0.75), ((x + w) / 2., h), (w, h));
            return Some(vec![p.fin(false, true)]);
        }
        _ => return None,
    }
    Some(vec![p.fin(true, true)])
}

/// Custom shape: paths with formulas.
pub fn propia(g: &Nodo, w: f32, h: f32) -> Vec<Trazado> {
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
    let val = |v: &HashMap<String, f64>, t: &str| t.parse::<f64>().ok().or_else(|| v.get(t).copied()).filter(|x| x.is_finite()).unwrap_or(0.);
    for lista in ["avLst", "gdLst"] {
        for d in g.hijo(lista).into_iter().flat_map(|l| l.todos("gd")).take(2000) {
            let (Some(n), Some(f)) = (d.atr("name"), d.atr("fmla")) else { continue };
            let mut t = f.split_whitespace();
            let op = t.next().unwrap_or("");
            let a: Vec<f64> = t.map(|x| val(&v, x)).collect();
            let (x, y, z) = (a.first().copied().unwrap_or(0.), a.get(1).copied().unwrap_or(0.), a.get(2).copied().unwrap_or(0.));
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
            v.insert(n.into(), if r.is_finite() { r } else { 0. });
        }
    }
    let mut o = vec![];
    for c in g.hijo("pathLst").into_iter().flat_map(|l| l.todos("path")).take(500) {
        let dim = |k: &str, d: f64| c.num::<f64>(k).filter(|x| *x > 0.).map_or(1., |x| d / x);
        let (ex, ey) = (dim("w", wd), dim("h", hd));
        let mut p = Pluma::default();
        for m in &c.hijos {
            let q: Vec<Punto> = m.todos("pt").map(|t| ((val(&v, t.atr("x").unwrap_or("0")) * ex) as f32, (val(&v, t.atr("y").unwrap_or("0")) * ey) as f32)).collect();
            match (&*m.nombre, &q[..]) {
                ("moveTo", [a]) => p.mover(a.0, a.1),
                ("lnTo", [a]) => p.linea(a.0, a.1),
                ("cubicBezTo", [a, b, c]) => p.cubica(*a, *b, *c),
                ("quadBezTo", [a, b]) => {
                    let o = p.pos();
                    let t = |x: Punto, y: Punto| (x.0 + (y.0 - x.0) * 2. / 3., x.1 + (y.1 - x.1) * 2. / 3.);
                    p.cubica(t(o, *a), t(*b, *a), *b);
                }
                ("arcTo", _) => {
                    let n = |k: &str| val(&v, m.atr(k).unwrap_or("0"));
                    let r = |k: &str| (n(k) / 60_000.).to_radians() as f32;
                    p.arco((n("wR") * ex) as f32, (n("hR") * ey) as f32, r("stAng"), r("swAng").clamp(-TAU, TAU));
                }
                ("close", _) => p.cerrar(),
                _ => {}
            }
        }
        o.push(p.fin(c.atr("fill") != Some("none"), !matches!(c.atr("stroke"), Some("0" | "false"))));
    }
    o
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn prefijadas_caben_en_su_caja() {
        for n in ["rect", "roundRect", "ellipse", "triangle", "hexagon", "star5", "rightArrow", "donut", "pie", "blockArc", "can", "leftBrace", "bracePair", "chevron", "noSmoking", "octagon"] {
            let t = prefijada(n, &|_| None, 200., 100.).unwrap();
            for q in t.iter().flat_map(|t| &t.contornos).flat_map(|c| &c.0) {
                assert!((-0.5..=200.5).contains(&q.0) && (-0.5..=100.5).contains(&q.1), "{n}: {q:?}");
            }
        }
        assert!(prefijada("nada", &|_| None, 1., 1.).is_none());
        // Absurd measurements do not fail.
        for (w, h) in [(0., 0.), (0., 50.), (1e6, 1.)] {
            for n in ["wedgeRectCallout", "noSmoking", "mathMultiply", "cloud", "arc", "bentArrow"] {
                prefijada(n, &|_| Some(-9e9), w, h);
            }
        }
    }
    #[test]
    fn propia_con_formulas() {
        let x = "<a:custGeom xmlns:a='x'><a:gdLst><a:gd name='m' fmla='*/ w 1 2'/><a:gd name='z' fmla='*/ w 1 0'/></a:gdLst><a:pathLst><a:path><a:moveTo><a:pt x='z' y='0'/></a:moveTo><a:lnTo><a:pt x='m' y='h'/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom>";
        let t = propia(&Nodo::leer(x.as_bytes()).unwrap(), 10., 20.);
        assert_eq!(t[0].contornos, [(vec![(0., 0.), (5., 20.)], true)]);
    }
}
