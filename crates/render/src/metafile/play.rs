//! What the three formats share: the device context, the objects and drawing with them.
use super::bitmap::{Bitmap, Source};
use crate::figure::GradientStop;
use crate::fonts::Glyph;
use crate::{Color, Command, Dash, Face, Figure, Fonts, Paint, Shape, Stroke};
use std::sync::Arc;

pub type P = (f64, f64);
/// Points and whether they are closed.
pub type Contour = (Vec<P>, bool);
/// x' = m0·x + m2·y + m4, y' = m1·x + m3·y + m5.
pub type Matrix = [f64; 6];
pub const IDENTITY: Matrix = [1., 0., 0., 1., 0., 0.];

/// Records looked at in a file.
pub const MAX_RECORDS: usize = 2_000_000;
const MAX_COMMANDS: usize = 200_000;
const MAX_POINTS: usize = 4_000_000;
const MAX_SAVED: usize = 1000;
/// Bytes of pictures kept in the commands.
const MAX_PICTURES: usize = 256 << 20;
/// Letters in a single text record.
const MAX_LETTERS: usize = 20_000;
/// Times the whole picture may be painted over: more only wastes time.
const MAX_COVER: f64 = 1000.;

/// `a` first and then `b`.
pub fn then(a: &Matrix, b: &Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}
pub fn apply(m: &Matrix, p: P) -> P {
    (m[0] * p.0 + m[2] * p.1 + m[4], m[1] * p.0 + m[3] * p.1 + m[5])
}

#[derive(Clone)]
pub struct Pen {
    /// In units of the drawing; 0 is the thinnest line there is.
    pub width: f64,
    pub color: Color,
    pub alpha: f32,
    pub dash: Dash,
    /// The width is in pixels of the device, whatever the transform says.
    pub fixed: bool,
}
#[derive(Clone)]
pub enum Brush {
    Solid(Color, f32),
    /// Lines of this colour; the rest is the background colour if it is opaque.
    Hatch(Color),
    /// From one point to another, in units of the drawing.
    Linear(P, P, Vec<GradientStop>),
    Radial(P, f64, Vec<GradientStop>),
}
#[derive(Clone)]
pub struct Font {
    pub name: String,
    /// Height of the letter if it is negative, of the whole line if it is positive.
    pub height: f64,
    /// Average width of the letters; 0, the usual one of that height.
    pub width: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Tenths of a degree, counterclockwise.
    pub angle: f64,
    pub charset: u8,
}
impl Default for Font {
    fn default() -> Font {
        Font { name: "Arial".into(), height: 0., width: 0., bold: false, italic: false, underline: false, strike: false, angle: 0., charset: 0 }
    }
}
#[derive(Clone)]
pub enum Object {
    Pen(Option<Pen>),
    Brush(Option<Brush>),
    Font(Font),
    /// Rectangle around it.
    Region([f64; 4]),
    Other,
}

/// Device context.
#[derive(Clone)]
pub struct Dc {
    pub world: Matrix,
    pub mode: u32,
    pub window: [f64; 4],
    pub viewport: [f64; 4],
    pub pen: Option<Pen>,
    pub brush: Option<Brush>,
    pub font: Font,
    pub text_color: Color,
    pub back_color: Color,
    pub opaque: bool,
    pub align: u32,
    pub at: P,
    /// Clip, already in units of the output: left, top, right and bottom.
    pub clip: Option<[f64; 4]>,
    pub rop: u32,
    /// Arcs go clockwise.
    pub clockwise: bool,
}
impl Default for Dc {
    fn default() -> Dc {
        Dc {
            world: IDENTITY,
            mode: 1,
            window: [0., 0., 1., 1.],
            viewport: [0., 0., 1., 1.],
            pen: Some(Pen { width: 0., color: 0, alpha: 1., dash: Dash::Solid, fixed: true }),
            brush: Some(Brush::Solid(0xFF_FFFF, 1.)),
            font: Font::default(),
            text_color: 0,
            back_color: 0xFF_FFFF,
            opaque: true,
            align: 0,
            at: (0., 0.),
            clip: None,
            rop: 13,
            clockwise: false,
        }
    }
}

/// A bitmap that was just put, in case what follows completes it.
struct Last {
    place: [f64; 4],
    rop: u32,
    mask: Option<Bitmap>,
    /// How many commands there were before it.
    commands: usize,
}

pub struct Player<'f> {
    pub fonts: &'f mut Fonts,
    pub dc: Dc,
    pub saved: Vec<Dc>,
    /// From device pixels to the output.
    pub base: Matrix,
    /// Pixels per millimetre of the device.
    pub per_mm: P,
    pub out: Vec<Command>,
    pub size: P,
    clip: Option<[f64; 4]>,
    /// The path being recorded, and the one that is ready.
    pub recording: bool,
    pub path: Vec<Contour>,
    /// State changes are followed but nothing is painted.
    pub mute: bool,
    pub pixels_left: usize,
    points_left: usize,
    bytes_left: usize,
    cover: f64,
    last: Option<Last>,
    pub full: bool,
}

/// Raster operations of bitmaps.
pub const COPY: u32 = 0xCC_0020;
const AND: u32 = 0x88_00C6;
const PAINT: u32 = 0xEE_0086;
const INVERT: u32 = 0x66_0046;
const NOT_COPY: u32 = 0x33_0008;

impl<'f> Player<'f> {
    pub fn new(fonts: &'f mut Fonts, w: f64, h: f64) -> Player<'f> {
        Player {
            fonts,
            dc: Dc::default(),
            saved: vec![],
            base: IDENTITY,
            per_mm: (96. / 25.4, 96. / 25.4),
            out: vec![],
            size: (w, h),
            clip: None,
            recording: false,
            path: vec![],
            mute: false,
            pixels_left: super::bitmap::MAX_PIXELS,
            points_left: MAX_POINTS,
            bytes_left: MAX_PICTURES,
            cover: 0.,
            last: None,
            full: false,
        }
    }
    pub fn finish(mut self) -> Vec<Command> {
        if self.clip.is_some() {
            self.out.push(Command::EndClip);
        }
        self.out
    }

    pub fn save(&mut self) {
        if self.saved.len() < MAX_SAVED {
            self.saved.push(self.dc.clone());
        }
    }
    /// Back to a saved context: from the last one if it is negative.
    pub fn restore(&mut self, n: i32) {
        let k = if n < 0 { self.saved.len() as i64 + n as i64 } else { n as i64 - 1 };
        if let Some(d) = usize::try_from(k).ok().and_then(|k| self.saved.get(k)).cloned() {
            self.dc = d;
            self.saved.truncate(k as usize);
        }
    }

    /// From the units of the page to device pixels.
    fn page(&self) -> Matrix {
        let (w, v) = (self.dc.window, self.dc.viewport);
        let ratio = |a: f64, b: f64| if b == 0. || !(a / b).is_finite() { 1. } else { a / b };
        let (mut x, mut y) = match self.dc.mode {
            // Metric modes: y grows upwards.
            m @ 2..=6 => {
                let mm = [0.1, 0.01, 0.254, 0.0254, 25.4 / 1440.][m as usize - 2];
                (self.per_mm.0 * mm, -self.per_mm.1 * mm)
            }
            1 => (1., 1.),
            _ => (ratio(v[2], w[2]), ratio(v[3], w[3])),
        };
        if self.dc.mode == 7 {
            // The same scale both ways: the smallest.
            let k = x.abs().min(y.abs());
            (x, y) = (k * x.signum(), k * y.signum());
        }
        [x, 0., 0., y, v[0] - w[0] * x, v[1] - w[1] * y]
    }
    /// From the units of the drawing to the output.
    pub fn matrix(&self) -> Matrix {
        then(&then(&self.dc.world, &self.page()), &self.base)
    }
    pub fn map(&self, p: P) -> P {
        apply(&self.matrix(), p)
    }
    pub fn map_all(&self, v: &[P]) -> Vec<P> {
        let m = self.matrix();
        v.iter().map(|p| apply(&m, *p)).collect()
    }

    /// Clip to a rectangle of the output, on top of the current one or in its place.
    pub fn clip_to(&mut self, v: &[P], replace: bool) {
        let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in v.iter().filter(|p| p.0.is_finite() && p.1.is_finite()) {
            r = [r[0].min(p.0), r[1].min(p.1), r[2].max(p.0), r[3].max(p.1)];
        }
        if v.is_empty() || r[0] > r[2] {
            r = [0.; 4];
        }
        if let Some(c) = self.dc.clip.filter(|_| !replace) {
            r = [r[0].max(c[0]), r[1].max(c[1]), r[2].min(c[2]), r[3].min(c[3])];
            if r[0] > r[2] || r[1] > r[3] {
                r = [0.; 4];
            }
        }
        self.dc.clip = Some(r);
    }

    /// Room for one more command that covers this box; also puts the clip.
    fn ready(&mut self, b: [f64; 4]) -> bool {
        if self.mute || self.dc.rop == 11 || self.full {
            return false;
        }
        let side = |a: f64, b: f64, max: f64| (b.min(max) - a.max(0.)).max(0.);
        self.cover += side(b[0], b[2], self.size.0) * side(b[1], b[3], self.size.1) / (self.size.0 * self.size.1);
        if self.out.len() >= MAX_COMMANDS || self.cover > MAX_COVER {
            self.full = true;
            return false;
        }
        self.last = None;
        if self.clip != self.dc.clip {
            if self.clip.is_some() {
                self.out.push(Command::EndClip);
            }
            if let Some(c) = self.dc.clip {
                self.out.push(Command::Clip { x: f(c[0]), y: f(c[1]), w: f(c[2] - c[0]), h: f(c[3] - c[1]) });
            }
            self.clip = self.dc.clip;
        }
        true
    }

    /// Fills and strokes points of the output, or adds them to the path being recorded.
    pub fn draw(&mut self, v: Vec<Contour>, fill: bool, stroke: bool) {
        let n: usize = v.iter().map(|c| c.0.len()).sum();
        if n > self.points_left {
            self.full = true;
            return;
        }
        self.points_left -= n;
        if self.recording {
            self.path.extend(v);
            return;
        }
        let brush = if fill { self.dc.brush.clone() } else { None };
        let pen = if stroke { self.dc.pen.clone() } else { None };
        self.paint(v, brush.as_ref(), pen.as_ref());
    }

    pub fn paint(&mut self, mut v: Vec<Contour>, brush: Option<&Brush>, pen: Option<&Pen>) {
        v.iter_mut().for_each(|c| c.0.retain(|p| p.0.is_finite() && p.1.is_finite()));
        v.retain(|c| c.0.len() > 1);
        if v.is_empty() || brush.is_none() && pen.is_none() {
            return;
        }
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in v.iter().flat_map(|c| &c.0) {
            b = [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)];
        }
        let m = self.matrix();
        let scale = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        let stroke = pen.map(|p| {
            let k = if p.fixed { (self.base[0] * self.base[3]).abs().sqrt() } else { scale };
            Stroke { thickness: f(p.width * k).clamp(0., 1e4), color: p.color, alpha: p.alpha, dash: p.dash, cap: Default::default(), join: Default::default() }
        });
        let half = stroke.map_or(0., |s| s.thickness as f64 / 2.);
        if !self.ready([b[0] - half, b[1] - half, b[2] + half, b[3] + half]) {
            return;
        }
        let contours = |v: &[Contour]| -> Vec<(Vec<(f32, f32)>, bool)> { v.iter().map(|(p, c)| (p.iter().map(|p| (f(p.0), f(p.1))).collect(), *c)).collect() };
        let fill = match brush {
            None => None,
            Some(Brush::Solid(c, a)) => Some(Paint::Solid(*c, *a)),
            Some(Brush::Hatch(c)) => {
                if self.dc.opaque {
                    self.out.push(Command::Figure(Box::new(Figure { contours: contours(&v), fill: Some(Paint::Solid(self.dc.back_color, 1.)), stroke: None })));
                }
                // The lines are finer than what can be told apart at most sizes.
                Some(Paint::Solid(*c, 0.35))
            }
            Some(Brush::Linear(p, q, s)) => {
                let (p, q) = (apply(&m, *p), apply(&m, *q));
                Some(Paint::Linear { a: (f(p.0), f(p.1)), b: (f(q.0), f(q.1)), stops: s.clone() })
            }
            Some(Brush::Radial(p, r, s)) => {
                let p = apply(&m, *p);
                Some(Paint::Radial { center: (f(p.0), f(p.1)), radio: f(r * scale), stops: s.clone() })
            }
        };
        // Plain rectangles go to whole pixels: bands side by side leave no seam.
        if let (Some(Paint::Solid(color, a)), None, [(p, _)]) = (&fill, &stroke, &v[..]) {
            let corners = p.len() == 4 || p.len() == 5 && p[0] == p[4];
            let straight = p.windows(2).all(|w| w[0].0 == w[1].0 || w[0].1 == w[1].1) && p.first().zip(p.last()).is_some_and(|(a, b)| a.0 == b.0 || a.1 == b.1);
            if *a >= 1. && corners && straight && b[2] - b[0] >= 1. && b[3] - b[1] >= 1. {
                self.out.push(Command::Rect { x: f(b[0]), y: f(b[1]), w: f(b[2] - b[0]), h: f(b[3] - b[1]), color: *color });
                return;
            }
        }
        self.out.push(Command::Figure(Box::new(Figure { contours: contours(&v), fill, stroke })));
    }

    /// Fills and strokes the recorded path.
    pub fn draw_path(&mut self, fill: bool, stroke: bool) {
        self.recording = false;
        let v = std::mem::take(&mut self.path);
        self.draw(v, fill, stroke);
    }

    // Shapes, in units of the drawing.
    pub fn poly(&mut self, v: &[P], closed: bool) {
        if v.len() > 1 {
            let c = vec![(self.map_all(v), closed)];
            self.draw(c, closed, true);
        }
    }
    /// A line from the current position through these points (already in the output).
    pub fn line_to(&mut self, v: Vec<P>, end: P) {
        let from = self.map(self.dc.at);
        self.dc.at = end;
        if self.recording {
            // It goes on with the open figure if that ends where this begins.
            if let Some((p, false)) = self.path.last_mut() {
                if p.last().is_some_and(|q| (q.0 - from.0).abs() + (q.1 - from.1).abs() < 1e-6) && v.len() <= self.points_left {
                    self.points_left -= v.len();
                    p.extend(v);
                    return;
                }
            }
        }
        let mut p = vec![from];
        p.extend(v);
        self.draw(vec![(p, false)], false, true);
    }
    pub fn rect(&mut self, r: [f64; 4]) {
        self.poly(&corners(r), true);
    }
    pub fn round_rect(&mut self, r: [f64; 4], w: f64, h: f64) {
        let (x0, x1, y0, y1) = (r[0].min(r[2]), r[0].max(r[2]), r[1].min(r[3]), r[1].max(r[3]));
        let (rx, ry) = ((w.abs() / 2.).min((x1 - x0) / 2.), (h.abs() / 2.).min((y1 - y0) / 2.));
        let mut v = vec![];
        for (cx, cy, a) in [(x1 - rx, y0 + ry, 270f64), (x1 - rx, y1 - ry, 0.), (x0 + rx, y1 - ry, 90.), (x0 + rx, y0 + ry, 180.)] {
            for k in 0..=8 {
                let t = (a + k as f64 * 11.25).to_radians();
                v.push((cx + rx * t.cos(), cy + ry * t.sin()));
            }
        }
        self.poly(&v, true);
    }
    /// Points of an ellipse from an angle (radians, in its own proportions) on.
    pub fn arc_points(r: [f64; 4], from: f64, sweep: f64) -> Vec<P> {
        let (cx, cy, rx, ry) = ((r[0] + r[2]) / 2., (r[1] + r[3]) / 2., (r[2] - r[0]).abs() / 2., (r[3] - r[1]).abs() / 2.);
        let n = (sweep.abs() / std::f64::consts::TAU * 72.).ceil().clamp(2., 72.) as usize;
        (0..=n).map(|k| { let t = from + sweep * k as f64 / n as f64; (cx + rx * t.cos(), cy + ry * t.sin()) }).collect()
    }
    pub fn ellipse(&mut self, r: [f64; 4]) {
        let mut v = Self::arc_points(r, 0., std::f64::consts::TAU);
        v.pop();
        self.poly(&v, true);
    }
    /// Arc between the directions of two points. `kind`: 0 open, 1 chord, 2 pie, 3 from the
    /// current position.
    pub fn arc(&mut self, r: [f64; 4], a: P, b: P, kind: u8) {
        use std::f64::consts::TAU;
        let (cx, cy, rx, ry) = ((r[0] + r[2]) / 2., (r[1] + r[3]) / 2., (r[2] - r[0]).abs() / 2., (r[3] - r[1]).abs() / 2.);
        if rx == 0. || ry == 0. {
            return;
        }
        let angle = |p: P| ((p.1 - cy) / ry).atan2((p.0 - cx) / rx);
        let (a, b) = (angle(a), angle(b));
        let m = self.matrix();
        // On screen it always turns the same way: where y grows upwards the angles do the opposite.
        let grows = (m[0] * m[3] - m[1] * m[2] < 0.) != self.dc.clockwise;
        let mut sweep = (b - a).rem_euclid(TAU);
        if !grows {
            sweep -= TAU;
        } else if sweep == 0. {
            sweep = TAU;
        }
        let mut v = Self::arc_points(r, a, sweep);
        match kind {
            1 => self.poly(&v, true),
            2 => {
                v.push((cx, cy));
                self.poly(&v, true);
            }
            3 => {
                let end = v[v.len() - 1];
                let v = self.map_all(&v);
                self.line_to(v, end);
            }
            _ => self.poly(&v, false),
        }
    }
    /// Curve through control points of the output: the first one and then three per stretch.
    pub fn curve(&self, v: &[P]) -> Vec<P> {
        let mut o: Vec<P> = v.first().copied().into_iter().collect();
        for (k, c) in v.get(1..).unwrap_or(&[]).chunks_exact(3).enumerate() {
            if o.len() >= self.points_left {
                break;
            }
            let p = v[3 * k];
            let len = (c[0].0 - p.0).hypot(c[0].1 - p.1) + (c[1].0 - c[0].0).hypot(c[1].1 - c[0].1) + (c[2].0 - c[1].0).hypot(c[2].1 - c[1].1);
            let n = if len.is_finite() { (len.sqrt() * 1.5).clamp(4., 48.) as usize } else { 1 };
            for i in 1..=n {
                let t = i as f64 / n as f64;
                let u = 1. - t;
                let e = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
                o.push((e[0] * p.0 + e[1] * c[0].0 + e[2] * c[1].0 + e[3] * c[2].0, e[0] * p.1 + e[1] * c[0].1 + e[2] * c[1].1 + e[3] * c[2].1));
            }
        }
        o
    }

    /// A bitmap in the rectangle with a corner at (`x`, `y`).
    pub fn bitmap(&mut self, s: Source, x: f64, y: f64, w: f64, h: f64, rop: u32) {
        let place = [x, y, x + w, y + h];
        let v = self.map_all(&[(x, y), (x + w, y), (x, y + h)]);
        let mut b = match s {
            Source::File(d) => return self.picture(d, v[0], v[1], v[2], 1., [0.; 4]),
            Source::Pixels(b) => b,
        };
        if self.mute {
            return;
        }
        // The previous one, if it went to the same place: a picture and its mask come in pairs.
        let last = self.last.take().filter(|l| l.place == place);
        let mut mask = None;
        match rop {
            AND => {
                if let Some(l) = last.as_ref().filter(|l| l.rop == INVERT) {
                    // Picture, mask, picture: the first one is undone by the last.
                    self.out.truncate(l.commands);
                }
                mask = Some(b.clone());
                b.each(|p| [p[0], p[1], p[2], 255 - p[0].min(p[1]).min(p[2])]);
            }
            PAINT | INVERT => match last.as_ref().and_then(|l| l.mask.as_ref().map(|m| (l, m))) {
                Some((l, m)) if (m.w, m.h) == (b.w, b.h) => {
                    self.out.truncate(l.commands);
                    b.px.chunks_exact_mut(4).zip(m.px.chunks_exact(4)).for_each(|(p, m)| p[3] = 255 - m[0]);
                    b.alpha = true;
                }
                _ => b.each(|p| [p[0], p[1], p[2], p[0].max(p[1]).max(p[2])]),
            },
            NOT_COPY => b.each(|p| [255 - p[0], 255 - p[1], 255 - p[2], p[3]]),
            _ => {}
        }
        // The clip goes before, so that undoing the bitmap does not touch it.
        if !self.ready([0.; 4]) {
            return;
        }
        let commands = self.out.len();
        if let Some(d) = b.png() {
            self.picture(d, v[0], v[1], v[2], 1., [0.; 4]);
            self.last = Some(Last { place, rop, mask, commands });
        }
    }

    /// An image file with three of its corners (top left, top right and bottom left) in the output.
    pub fn picture(&mut self, d: Vec<u8>, o: P, x: P, y: P, alpha: f32, clip: [f32; 4]) {
        let Some(left) = self.bytes_left.checked_sub(d.len()) else { return };
        let b = [o, x, y, (x.0 + y.0 - o.0, x.1 + y.1 - o.1)];
        if !b.iter().all(|p| p.0.is_finite() && p.1.is_finite()) {
            return;
        }
        let e = |k: fn(f64, f64) -> f64, g: fn(&P) -> f64| b.iter().map(g).reduce(k).unwrap_or(0.);
        if !self.ready([e(f64::min, |p| p.0), e(f64::min, |p| p.1), e(f64::max, |p| p.0), e(f64::max, |p| p.1)]) {
            return;
        }
        self.bytes_left = left;
        let data = Arc::new(d);
        let m = [x.0 - o.0, x.1 - o.1, y.0 - o.0, y.1 - o.1, o.0, o.1].map(f);
        if m[1].abs() < 1e-3 && m[2].abs() < 1e-3 && m[0] > 0. && m[3] > 0. && alpha >= 1. {
            self.out.push(Command::Image { x: m[4], y: m[5], w: m[0], h: m[3], data, clip });
        } else {
            let contours = vec![([b[0], b[1], b[3], b[2]].map(|p| (f(p.0), f(p.1))).to_vec(), true)];
            self.out.push(Command::Figure(Box::new(Figure { contours, fill: Some(Paint::Image { data, clip, m, alpha, look: Default::default() }), stroke: None })));
        }
    }

    /// Fills a rectangle of the drawing with the brush, without a stroke.
    pub fn fill_rect(&mut self, r: [f64; 4], brush: Option<Brush>) {
        let v = vec![(self.map_all(&corners(r)), true)];
        self.paint(v, brush.as_ref(), None);
    }
    /// What `PatBlt` does with a raster operation that uses no bitmap.
    pub fn pattern(&mut self, r: [f64; 4], rop: u32) {
        let brush = match rop {
            0xF0_0021 => self.dc.brush.clone(),
            0x00_0042 => Some(Brush::Solid(0, 1.)),
            0xFF_0062 => Some(Brush::Solid(0xFF_FFFF, 1.)),
            _ => return,
        };
        self.fill_rect(r, brush);
    }

    /// Text at a point of the drawing, with the font and the alignment of the context.
    /// `advance`: distance to the next letter, one for each UTF-16 unit.
    pub fn text(&mut self, t: &str, at: P, advance: Option<&[f64]>, back: Option<[f64; 4]>) {
        if let Some(r) = back {
            let c = self.dc.back_color;
            self.fill_rect(r, Some(Brush::Solid(c, 1.)));
        }
        let updates = self.dc.align & 1 != 0;
        let at = if updates { self.dc.at } else { at };
        let m = self.matrix();
        let (sx, sy) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
        let font = self.dc.font.clone();
        let angle = font.angle / 10. - self.dc.world[1].atan2(self.dc.world[0]).to_degrees();
        let (color, align) = (self.dc.text_color, self.dc.align);
        let face = self.face(&font);
        let (up, down) = (face.ascent as f64, face.descent as f64);
        let em = match font.height {
            h if h < 0. => -h * sy,
            h if h > 0. => h * sy / (up + down).max(0.1),
            // The font of the system.
            _ => 13. * self.base[3].abs(),
        };
        // Taller or wider letters than usual, such as the brackets of a formula.
        let usual = face.average_width() as f64 * em;
        let stretch = if font.width > 0. && usual > 0. { (font.width * sx / usual).clamp(0.05, 20.) } else { 1. };
        let stretch = if (stretch - 1.).abs() < 0.08 { 1. } else { stretch };
        let steps: Option<Vec<f64>> = advance.map(|v| v.iter().map(|d| d.abs() * sx).collect());
        let stretch = match &steps {
            // A drawing made narrower than it was: its letters too, instead of one over another.
            Some(s) if font.width == 0. && sx < sy * 0.9 && t.len() < MAX_LETTERS => {
                let (given, own) = (s.iter().sum::<f64>(), self.fonts.shape_text(&face, t).width as f64 * em);
                if given > 0. && given < own * 0.85 { (given / own).max(0.05) } else { stretch }
            }
            _ => stretch,
        };
        let back = self.dc.opaque.then_some(self.dc.back_color);
        let o = apply(&m, at);
        let width = self.letters(t, &font, &face, em, o, (angle, stretch), steps.as_deref(), align, (color, 1.), back);
        if updates && sx > 0. {
            self.dc.at = (at.0 + width / sx, at.1);
        }
    }

    pub fn face(&mut self, font: &Font) -> Arc<Face> {
        self.fonts.find(&font.name, font.bold, font.italic)
    }

    /// Draws letters of `em` units of the output, turned and `stretch` times as wide as usual.
    /// Returns how wide they are.
    #[allow(clippy::too_many_arguments)]
    pub fn letters(&mut self, t: &str, font: &Font, face: &Arc<Face>, em: f64, at: P, (angle, stretch): (f64, f64), steps: Option<&[f64]>, align: u32, (color, alpha): (Color, f32), back: Option<Color>) -> f64 {
        let t: String = t.chars().filter(|c| !c.is_control()).take(MAX_LETTERS).collect();
        let n = t.len();
        if t.is_empty() || !(em > 0.05 && em < 1e5) || n > self.points_left || self.mute || alpha <= 0. {
            return 0.;
        }
        self.points_left -= n;
        let t = if symbolic(font) { t.chars().map(symbol).collect() } else { t };
        let mut shape = self.fonts.shape_text(face, &t);
        if let Some(s) = steps.and_then(|s| spaced(&shape, s, em)) {
            shape = Arc::new(s);
        }
        // The distances that the file gives are already those of the stretched letters.
        let along = if steps.is_some() { 1. } else { stretch };
        let w = shape.width as f64 * em * along;
        let (up, down) = (face.ascent as f64 * em, face.descent as f64 * em);
        let dx = match align & 6 {
            6 => -w / 2.,
            2 => -w,
            _ => 0.,
        };
        let dy = match align & 24 {
            24 => 0.,
            8 => -down,
            _ => up,
        };
        let (s, c) = angle.to_radians().sin_cos();
        // From the baseline (right, down) to the output.
        let place = |x: f64, y: f64| (at.0 + (dx + x) * c + (dy + y) * s, at.1 - (dx + x) * s + (dy + y) * c);
        let bar = |y0: f64, y1: f64| vec![(vec![place(0., y0), place(w, y0), place(w, y1), place(0., y1)], true)];
        if let Some(b) = back {
            self.paint(bar(-up, down), Some(&Brush::Solid(b, 1.)), None);
        }
        let o = place(0., 0.);
        if o.0.is_finite() && o.1.is_finite() && self.ready([o.0, o.1, o.0, o.1]) {
            if stretch == 1. {
                self.out.push(Command::Text { x: f(o.0), y: f(o.1), size: f(em), color, shape, rotation: f(angle) });
            } else {
                let mut v: Vec<Contour> = vec![];
                for g in &shape.glyphs {
                    let Some(face) = shape.faces.get(g.face as usize) else { continue };
                    let letter = crate::fontwork::outline(&mut self.fonts.fontwork, face, g.id);
                    v.extend(letter.iter().map(|(p, closed)| (p.iter().map(|p| place((g.x as f64 * along + p.0 as f64 * stretch) * em, -(g.y + p.1) as f64 * em)).collect(), *closed)));
                }
                self.points_left = self.points_left.saturating_sub(v.iter().map(|c| c.0.len()).sum());
                self.paint(v, Some(&Brush::Solid(color, alpha)), None);
            }
            for (on, y) in [(font.underline, 0.1), (font.strike, -0.28)] {
                if on {
                    self.paint(bar(y * em, (y + 0.06) * em), Some(&Brush::Solid(color, alpha)), None);
                }
            }
        }
        w
    }
}

fn f(v: f64) -> f32 {
    v.clamp(-1e6, 1e6) as f32
}
pub fn corners(r: [f64; 4]) -> [P; 4] {
    [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])]
}

/// The same glyphs at the distances the file gives (one per UTF-16 unit).
fn spaced(s: &Shape, steps: &[f64], em: f64) -> Option<Shape> {
    if s.glyphs.windows(2).any(|w| w[0].byte > w[1].byte) {
        return None;
    }
    // Where each byte starts.
    let mut x = vec![0f64; s.text.len() + 1];
    let (mut at, mut unit) = (0., 0);
    for (i, c) in s.text.char_indices() {
        x[i..i + c.len_utf8()].fill(at);
        for _ in 0..c.len_utf16() {
            at += steps.get(unit).copied()? / em;
            unit += 1;
        }
    }
    *x.last_mut()? = at;
    let ends: Vec<u32> = s.glyphs.iter().map(|g| g.byte).skip(1).chain([s.text.len() as u32]).collect();
    let (mut natural, mut cluster) = (0f32, (u32::MAX, 0f32));
    let mut glyphs = Vec::with_capacity(s.glyphs.len());
    for (g, end) in s.glyphs.iter().zip(ends) {
        if cluster.0 != g.byte {
            cluster = (g.byte, natural);
        }
        let from = *x.get(g.byte as usize)? as f32;
        let advance = (*x.get(end as usize)? as f32 - from).max(0.);
        glyphs.push(Glyph { x: from + g.x - cluster.1, advance, ..*g });
        natural += g.advance;
    }
    Some(Shape { text: s.text.clone(), faces: s.faces.clone(), glyphs, width: at as f32, rtl: s.rtl, look: s.look })
}

fn symbolic(f: &Font) -> bool {
    f.name.eq_ignore_ascii_case("symbol")
}
/// Letters of the Symbol font, as they are in Unicode.
fn symbol(c: char) -> char {
    const UPPER: &str = "ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ";
    const LOWER: &str = "αβχδεφγηιϕκλμνοπθρστυϖωξψζ";
    let v = match c as u32 {
        v @ 0xF000..=0xF0FF => v - 0xF000,
        v => v,
    };
    let letter = |s: &str, a: u32| s.chars().nth((v - a) as usize).unwrap_or(c);
    match v {
        0x41..=0x5A => letter(UPPER, 0x41),
        0x61..=0x7A => letter(LOWER, 0x61),
        0x22 => '∀',
        0x24 => '∃',
        0x27 => '∋',
        0x2A => '∗',
        0x2D => '−',
        0x40 => '≅',
        0x5C => '∴',
        0x5E => '⊥',
        0xA3 => '≤',
        0xA5 => '∞',
        0xAB => '↔',
        0xAC => '←',
        0xAD => '↑',
        0xAE => '→',
        0xAF => '↓',
        0xB0 => '°',
        0xB1 => '±',
        0xB3 => '≥',
        0xB4 => '×',
        0xB5 => '∝',
        0xB6 => '∂',
        0xB7 => '•',
        0xB8 => '÷',
        0xB9 => '≠',
        0xBA => '≡',
        0xBB => '≈',
        0xBC => '…',
        0xC5 => '⊕',
        0xC6 => '∅',
        0xC7 => '∩',
        0xC8 => '∪',
        0xCE => '∈',
        0xD0 => '∠',
        0xD1 => '∇',
        0xD5 => '∏',
        0xD6 => '√',
        0xD7 => '⋅',
        0xDB => '⇔',
        0xDE => '⇒',
        0xE5 => '∑',
        0xF2 => '∫',
        v => char::from_u32(v).unwrap_or(c),
    }
}

/// Text in the code page of a font's character set.
pub fn decode(b: &[u8], charset: u8) -> String {
    const WEST: [u16; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018,
        0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    b.iter()
        .map(|&c| {
            let u = match (charset, c) {
                // Russian and Greek: the letters are in the order of Unicode.
                (204, 0xC0..=0xFF) => 0x410 + (c - 0xC0) as u32,
                (204, 0xA8) => 0x401,
                (204, 0xB8) => 0x451,
                (161, 0xB8..=0xBA | 0xBC | 0xBE..=0xFE) => 0x388 + (c - 0xB8) as u32,
                (_, 0x80..=0x9F) => WEST[(c - 0x80) as usize] as u32,
                _ => c as u32,
            };
            char::from_u32(u).unwrap_or('?')
        })
        .collect()
}

/// Pen of a style number of GDI.
pub fn pen(style: u32, width: f64, color: Color) -> Option<Pen> {
    let dash = match style & 0xF {
        5 => return None,
        1 | 3 | 4 | 7 => Dash::Dashed,
        2 | 8 => Dash::Points,
        _ => Dash::Solid,
    };
    Some(Pen { width: width.abs(), color, alpha: 1., dash, fixed: width == 0. })
}
