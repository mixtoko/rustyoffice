//! Outlines as TrueType has them: closed contours of points on and off the curve, with
//! quadratic curves. Cubic curves (CFF, Type 1) are split into quadratic ones.

/// Most points of one glyph.
pub const MAX_POINTS: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    pub on: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    pub contours: Vec<Vec<Point>>,
}

impl Outline {
    pub fn is_empty(&self) -> bool {
        self.contours.is_empty()
    }
    pub fn points(&self) -> usize {
        self.contours.iter().map(|c| c.len()).sum()
    }
}

/// Affine map: x' = m0·x + m2·y + m4, y' = m1·x + m3·y + m5.
pub type Matrix = [f64; 6];

/// `a` then `b`.
pub fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

/// Draws with lines and cubic curves, in the units of the program, into an outline in the
/// units of the font written.
pub struct Pen {
    m: Matrix,
    out: Outline,
    contour: Vec<Point>,
    points: usize,
    /// Where the pen is, in the units of the program.
    pub x: f64,
    pub y: f64,
    /// Something did not fit.
    pub full: bool,
}

/// How far a quadratic curve may be from the cubic one it stands for, in units of the font
/// written (2000 to the em).
const TOLERANCE: f64 = 0.4;

impl Pen {
    pub fn new(m: Matrix) -> Pen {
        Pen { m, out: Outline::default(), contour: vec![], points: 0, x: 0., y: 0., full: false }
    }
    fn at(&self, x: f64, y: f64) -> (f64, f64) {
        let m = &self.m;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }
    fn push(&mut self, (x, y): (f64, f64), on: bool) {
        if self.points >= MAX_POINTS || !x.is_finite() || !y.is_finite() {
            self.full = true;
            return;
        }
        self.points += 1;
        self.contour.push(Point { x: x as f32, y: y as f32, on });
    }
    pub fn move_by(&mut self, dx: f64, dy: f64) {
        self.close();
        self.x += dx;
        self.y += dy;
    }
    /// Contours start where they are first drawn from: moves alone leave nothing.
    fn begin(&mut self) {
        if self.contour.is_empty() {
            let p = self.at(self.x, self.y);
            self.push(p, true);
        }
    }
    pub fn line_by(&mut self, dx: f64, dy: f64) {
        self.begin();
        self.x += dx;
        self.y += dy;
        let p = self.at(self.x, self.y);
        self.push(p, true);
    }
    /// Each point relative to the one before, as charstrings give them.
    pub fn curve_by(&mut self, d: [f64; 6]) {
        self.begin();
        let a = (self.x, self.y);
        let b = (a.0 + d[0], a.1 + d[1]);
        let c = (b.0 + d[2], b.1 + d[3]);
        let e = (c.0 + d[4], c.1 + d[5]);
        (self.x, self.y) = e;
        let [p0, p1, p2, p3] = [a, b, c, e].map(|p| self.at(p.0, p.1));
        // The distance between a cubic and its quadratic goes with the third difference.
        let (ex, ey) = (p3.0 - 3. * p2.0 + 3. * p1.0 - p0.0, p3.1 - 3. * p2.1 + 3. * p1.1 - p0.1);
        let err = ex.hypot(ey) * 0.0481;
        let n = (err / TOLERANCE).cbrt().ceil();
        let n = if n.is_finite() { n.clamp(1., 16.) as usize } else { 1 };
        let at = |t: f64| {
            let u = 1. - t;
            let (a, b, c, d) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
            (a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1)
        };
        let slope = |t: f64| {
            let u = 1. - t;
            let (a, b, c) = (3. * u * u, 6. * u * t, 3. * t * t);
            (a * (p1.0 - p0.0) + b * (p2.0 - p1.0) + c * (p3.0 - p2.0), a * (p1.1 - p0.1) + b * (p2.1 - p1.1) + c * (p3.1 - p2.1))
        };
        let mut q0 = p0;
        for k in 0..n {
            let (t0, t1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
            let q3 = if k + 1 == n { p3 } else { at(t1) };
            // The cubic of this piece, and the middle of its two control points extended.
            let h = (t1 - t0) / 3.;
            let (s0, s1) = (slope(t0), slope(t1));
            let (c1, c2) = ((q0.0 + s0.0 * h, q0.1 + s0.1 * h), (q3.0 - s1.0 * h, q3.1 - s1.1 * h));
            let c = ((3. * (c1.0 + c2.0) - q0.0 - q3.0) / 4., (3. * (c1.1 + c2.1) - q0.1 - q3.1) / 4.);
            self.push(c, false);
            self.push(q3, true);
            q0 = q3;
        }
    }
    pub fn close(&mut self) {
        let mut c = std::mem::take(&mut self.contour);
        // Closing is implied: the point it began at is not repeated.
        if c.len() > 1 && c[c.len() - 1].on && (c[0].x - c[c.len() - 1].x).abs() < 0.01 && (c[0].y - c[c.len() - 1].y).abs() < 0.01 {
            c.pop();
        }
        if c.len() > 1 {
            self.out.contours.push(c);
        }
    }
    pub fn finish(mut self) -> Option<Outline> {
        self.close();
        (!self.full).then_some(self.out)
    }
}
