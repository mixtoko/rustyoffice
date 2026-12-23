//! Finds again the curves that an outline was made of.
//!
//! What draws works with points: whatever bends, cuts or joins an outline does it to them. In a file
//! that is enlarged those points are seen, and they take several times the room of the curve. Here
//! each stretch of points that a cubic goes through becomes that cubic. It only looks at the points,
//! so an outline cut around a redacted area gives nothing but what is left of it.

pub type Point = (f32, f32);
/// Where the pen goes from where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line(Point),
    Curve(Point, Point, Point),
}

/// How far a point may be from its curve, in points of the page.
const NEAR: f64 = 0.01;
/// How far the curve may go from the straight line between two of its points: in points, and for
/// each one of its length. What draws leaves less than this.
const BULGE: (f64, f64) = (0.1, 0.066);
/// More only with many sides that turn little, as large letters have: a shape of twelve sides that
/// is stretched has four in a row that could be a curve.
const WIDE_BULGE: (f64, f64) = (0.5, 0.035);
const MANY: usize = 6;
/// Cosine of the widest turn at a point of a curve, 28.8 degrees. Small circles turn 27.7, and
/// a shape of twelve sides, 30.
const TURN: f64 = 0.8763;
/// Two sides in a row of a curve are of about the same length: from this many times to its inverse.
const UNEVEN: f64 = 3.;
/// Fewer sides than these are not worth it, and many things would fit in them.
const FEWEST: usize = 4;
const MOST: usize = 256;

type P = [f64; 2];
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// The outline from its second point on, in lines and curves.
pub fn trace(points: &[Point], mut out: impl FnMut(Piece)) {
    let mut fit = Fit::default();
    let mut i = 0;
    // Up to where the sides follow each other as those of a curve do, from the last place looked at.
    let mut smooth = 0;
    while i + 1 < points.len() {
        if smooth <= i {
            smooth = stretch(points, i);
        }
        let n = (smooth - i).min(MOST);
        if n >= FEWEST {
            if let Some((k, a, b)) = fit.longest(&points[i..=i + n]) {
                i += k;
                let at = |p: P| (p[0] as f32, p[1] as f32);
                out(if fit.straight { Piece::Line(points[i]) } else { Piece::Curve(at(a), at(b), points[i]) });
                continue;
            }
        }
        i += 1;
        out(Piece::Line(points[i]));
    }
}
/// The last point of the smooth stretch that starts at `i`.
fn stretch(v: &[Point], i: usize) -> usize {
    let side = |k: usize| {
        let d = [v[k + 1].0 as f64 - v[k].0 as f64, v[k + 1].1 as f64 - v[k].1 as f64];
        (d, dot(d, d))
    };
    let mut last = side(i);
    let mut k = i + 1;
    while k + 1 < v.len() {
        let next = side(k);
        let (c, l) = (dot(last.0, next.0), last.1 * next.1);
        // Also false when it is not a number or the points are the same.
        let goes_on = c > 0. && l > 0. && c * c >= TURN * TURN * l && last.1 <= next.1 * UNEVEN * UNEVEN && next.1 <= last.1 * UNEVEN * UNEVEN;
        if !goes_on {
            break;
        }
        last = next;
        k += 1;
    }
    k
}

#[derive(Default)]
struct Fit {
    p: Vec<P>,
    /// Where each point is on the curve, from 0 to 1.
    t: Vec<f64>,
    /// The last curve found is a straight line.
    straight: bool,
}
impl Fit {
    /// How many sides, from the first, a single curve goes through, and its two controls. It does
    /// not look for the longest there may be, but for a quarter turn, or as near to it as it gets.
    fn longest(&mut self, v: &[Point]) -> Option<(usize, P, P)> {
        self.p.clear();
        let mut turned = 0.;
        let mut last = [0.; 2];
        for (i, q) in v.iter().enumerate() {
            let q = [q.0 as f64, q.1 as f64];
            if i > 0 {
                let side = sub(q, self.p[i - 1]);
                if i > 1 {
                    // The sine is enough: they turn little.
                    turned += (last[0] * side[1] - last[1] * side[0]).abs() / (dot(last, last) * dot(side, side)).sqrt();
                    if turned > 1.6 && i > FEWEST {
                        break;
                    }
                }
                last = side;
            }
            self.p.push(q);
        }
        let mut n = self.p.len() - 1;
        loop {
            if let Some((a, b)) = self.curve(n) {
                return Some((n, a, b));
            }
            if n <= FEWEST {
                return None;
            }
            n = (n * 3 / 4).max(FEWEST);
        }
    }
    /// The curve that goes through the first `n` sides.
    fn curve(&mut self, n: usize) -> Option<(P, P)> {
        // Most were taken at even steps of the curve itself; for the rest it is a start.
        self.t.clear();
        self.t.extend((0..=n).map(|i| i as f64 / n as f64));
        let mut c = self.solve(n)?;
        for k in 0..3 {
            if k > 0 {
                c = self.refine(n, c)?;
            }
            if self.through(n, c) {
                self.straight = flat(c);
                return Some((c[1], c[2]));
            }
            // Each one to the nearest place, and again if it may be enough.
            let mut off = 0f64;
            for i in 1..n {
                let t = self.t[i];
                let (d, v, a) = (sub(at(&c, t), self.p[i]), speed(&c, t), bend(&c, t));
                let along = dot(d, v);
                off = off.max(dot(d, d) - along * along / dot(v, v));
                let under = dot(v, v) + dot(d, a);
                if under > 0. {
                    self.t[i] = t - along / under;
                }
            }
            if !(1..=n).all(|i| self.t[i] > self.t[i - 1]) || k > 0 && off > 4. * NEAR * NEAR {
                return None;
            }
        }
        None
    }
    /// The controls that leave the points nearest to where they should be (least squares).
    fn solve(&self, n: usize) -> Option<[P; 4]> {
        let (from, to) = (self.p[0], self.p[n]);
        let (mut aa, mut ab, mut bb, mut x, mut y) = (0., 0., 0., [0.; 2], [0.; 2]);
        for i in 1..n {
            let t = self.t[i];
            let u = 1. - t;
            let (a, b) = (3. * u * u * t, 3. * u * t * t);
            let (s, e) = (u * u * u + a, t * t * t + b);
            aa += a * a;
            ab += a * b;
            bb += b * b;
            for k in 0..2 {
                // The controls are looked for from the ends of the curve.
                let r = self.p[i][k] - s * from[k] - e * to[k];
                x[k] += a * r;
                y[k] += b * r;
            }
        }
        let det = aa * bb - ab * ab;
        if !(det > 1e-12) {
            return None;
        }
        let a = [0, 1].map(|k| from[k] + (x[k] * bb - y[k] * ab) / det);
        let b = [0, 1].map(|k| to[k] + (y[k] * aa - x[k] * ab) / det);
        Some([from, a, b, to])
    }
    /// The same once the points are at their nearest places of `c`: what counts is how far they are
    /// across the curve, and hardly how far along it, which only says that they are elsewhere on it.
    fn refine(&self, n: usize, c: [P; 4]) -> Option<[P; 4]> {
        const ALONG: f64 = 0.01;
        // How much to move both controls: four unknowns, x and y of each.
        let mut m = [[0f64; 5]; 4];
        for i in 1..n {
            let t = self.t[i];
            let u = 1. - t;
            let k = [3. * u * u * t, 3. * u * t * t];
            let (d, v) = (sub(self.p[i], at(&c, t)), speed(&c, t));
            let l = dot(v, v);
            if !(l > 0.) {
                return None;
            }
            let across = |a: usize, b: usize| (if a == b { 1. } else { 0. }) - (1. - ALONG) * v[a] * v[b] / l;
            for (r, row) in m.iter_mut().enumerate() {
                for (q, x) in row[..4].iter_mut().enumerate() {
                    *x += k[r / 2] * k[q / 2] * across(r % 2, q % 2);
                }
                row[4] += k[r / 2] * (across(r % 2, 0) * d[0] + across(r % 2, 1) * d[1]);
            }
        }
        for a in 0..4 {
            let best = (a..4).max_by(|x, y| m[*x][a].abs().total_cmp(&m[*y][a].abs()))?;
            m.swap(a, best);
            if !(m[a][a].abs() > 1e-9) {
                return None;
            }
            for b in a + 1..4 {
                let k = m[b][a] / m[a][a];
                for q in a..5 {
                    m[b][q] -= k * m[a][q];
                }
            }
        }
        let mut x = [0f64; 4];
        for a in (0..4).rev() {
            x[a] = (m[a][4] - (a + 1..4).map(|q| m[a][q] * x[q]).sum::<f64>()) / m[a][a];
        }
        Some([c[0], [c[1][0] + x[0], c[1][1] + x[1]], [c[2][0] + x[2], c[2][1] + x[3]], c[3]])
    }
    /// The curve goes by all the points and does nothing of its own between them.
    fn through(&self, n: usize, c: [P; 4]) -> bool {
        (1..=n).all(|i| {
            let (a, b) = (self.p[i - 1], self.p[i]);
            let side = dot(sub(b, a), sub(b, a)).sqrt();
            // What it is away from the curve; along it, it only has to be about there.
            let (d, v) = (sub(at(&c, self.t[i]), b), speed(&c, self.t[i]));
            let along = dot(d, v);
            if !(dot(d, d) <= side * side / 16. && dot(d, d) - along * along / dot(v, v).max(1e-12) <= NEAR * NEAR) {
                return false;
            }
            let m = at(&c, (self.t[i - 1] + self.t[i]) / 2.);
            let far = sub(m, [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.]);
            let across = ((b[0] - a[0]) * far[1] - (b[1] - a[1]) * far[0]).abs() / side;
            (across <= BULGE.0.min(BULGE.1 * side + 2. * NEAR) || n >= MANY && across <= WIDE_BULGE.0.min(WIDE_BULGE.1 * side)) && dot(far, far) <= side * side / 4.
        })
    }
}
/// It is a straight line.
fn flat(c: [P; 4]) -> bool {
    let d = sub(c[3], c[0]);
    let l = dot(d, d).sqrt();
    [c[1], c[2]].iter().all(|q| {
        let e = sub(*q, c[0]);
        (d[0] * e[1] - d[1] * e[0]).abs() <= NEAR / 2. * l && (0. ..=l * l).contains(&dot(d, e))
    })
}
fn mix(c: &[P; 4], k: [f64; 4]) -> P {
    [0, 1].map(|i| k[0] * c[0][i] + k[1] * c[1][i] + k[2] * c[2][i] + k[3] * c[3][i])
}
fn at(c: &[P; 4], t: f64) -> P {
    let u = 1. - t;
    mix(c, [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t])
}
fn speed(c: &[P; 4], t: f64) -> P {
    let u = 1. - t;
    mix(c, [-3. * u * u, 3. * u * u - 6. * u * t, 6. * u * t - 3. * t * t, 3. * t * t])
}
fn bend(c: &[P; 4], t: f64) -> P {
    let u = 1. - t;
    mix(c, [6. * u, 6. * t - 12. * u, 6. * u - 12. * t, 6. * t])
}

#[cfg(test)]
mod tests {
    use super::*;
    use render::geometry::preset;

    fn pieces(v: &[Point]) -> Vec<Piece> {
        let mut o = vec![];
        trace(v, |p| o.push(p));
        o
    }
    fn shape(name: &str, w: f32, h: f32) -> Vec<Piece> {
        preset(name, &|_| None, w, h).unwrap().iter().flat_map(|g| &g.contours).flat_map(|c| pieces(&c.0)).collect()
    }
    fn curves(v: &[Piece]) -> usize {
        v.iter().filter(|p| matches!(p, Piece::Curve(..))).count()
    }
    /// The pieces in many points, to compare.
    fn walk(from: Point, v: &[Piece]) -> Vec<Point> {
        let mut o = vec![from];
        for p in v {
            let a = *o.last().unwrap();
            match *p {
                Piece::Line(b) => o.push(b),
                Piece::Curve(b, c, d) => {
                    let q = [a, b, c, d].map(|p| [p.0 as f64, p.1 as f64]);
                    o.extend((1..=200).map(|i| at(&q, i as f64 / 200.)).map(|p| (p[0] as f32, p[1] as f32)));
                }
            }
        }
        o
    }

    #[test]
    fn circles_are_a_few_curves_and_truer_than_their_points() {
        for (w, most) in [(3., 6), (20., 6), (100., 6), (600., 10), (2000., 16), (4000., 20)] {
            let c = preset("ellipse", &|_| None, w, w).unwrap().remove(0).contours.remove(0).0;
            let v = pieces(&c);
            assert!(curves(&v) + (w < 9.) as usize >= v.len() && v.len() <= most, "{w}: {} of {}", v.len(), c.len());
            let r = w / 2.;
            let off = walk(c[0], &v).iter().map(|p| ((p.0 - r).hypot(p.1 - r) - r).abs()).fold(0., f32::max);
            assert!(off < 0.012, "{w}: {off}");
        }
        assert!(curves(&shape("ellipse", 300., 40.)) >= 4);
    }
    #[test]
    fn rounded_corners_leave_the_sides_straight() {
        for (w, h) in [(200., 100.), (40., 30.), (12., 8.)] {
            let v = shape("roundRect", w, h);
            assert_eq!((curves(&v), v.len()), (4, 7), "{w} {v:?}");
        }
    }
    #[test]
    fn what_has_corners_stays_as_it_is() {
        for n in ["rect", "star5", "star32", "hexagon", "octagon", "dodecagon", "chevron", "irregularSeal1", "mathPlus", "quadArrow"] {
            for w in [6., 90.] {
                if n == "dodecagon" && w < 90. {
                    continue;
                }
                let v = shape(n, w, w * 0.8);
                assert_eq!(curves(&v), 0, "{n}");
                assert_eq!(curves(&shape(n, w * 2., w / 2.)), 0, "{n}");
            }
        }
        // The points of a chart that go up and down, and a step.
        let v: Vec<Point> = (0..500).map(|i| (i as f32, ((i * 7919) % 101) as f32 / 4.)).collect();
        assert_eq!(pieces(&v).len(), 499);
    }
    #[test]
    fn letters_of_fontwork_are_curves() {
        let (_, c) = render::fontwork::text_outline(&mut render::Fonts::default(), "Carlito", false, false, "SO").unwrap();
        for size in [12., 72., 300.] {
            let v: Vec<Vec<Point>> = c.iter().map(|c| c.0.iter().map(|p| (p.0 * size, -p.1 * size)).collect()).collect();
            let o: usize = v.iter().map(|v| pieces(v).len()).sum();
            assert!(o * 3 < v.iter().map(|v| v.len()).sum::<usize>(), "{size}: {o}");
        }
    }
    #[test]
    fn it_never_goes_far_from_the_points() {
        let dist = |p: Point, a: Point, b: Point| {
            let d = (b.0 - a.0, b.1 - a.1);
            let k = (((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / (d.0 * d.0 + d.1 * d.1).max(1e-9)).clamp(0., 1.);
            (p.0 - a.0 - d.0 * k).hypot(p.1 - a.1 - d.1 * k)
        };
        // Any smooth walk, some with a tremble.
        let mut seed = 7u32;
        let mut any = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / (1 << 24) as f32 - 0.5
        };
        let mut found = 0;
        for k in 0..400 {
            let (mut p, mut a, mut turn) = ((0f32, 0f32), 0f32, 0f32);
            let tremble = if k % 3 == 0 { 0.2 } else { 0. };
            let v: Vec<Point> = (0..60)
                .map(|_| {
                    turn = (turn + any() * 0.1).clamp(-0.4, 0.4);
                    a += turn;
                    p = (p.0 + a.cos() * 3. + any() * tremble, p.1 + a.sin() * 3. + any() * tremble);
                    p
                })
                .collect();
            let o = pieces(&v);
            found += curves(&o);
            for q in walk(v[0], &o) {
                let d = v.windows(2).map(|w| dist(q, w[0], w[1])).fold(f32::MAX, f32::min);
                assert!(d <= 0.51, "{k}: {d}");
            }
            // Every point is still on it.
            let w = walk(v[0], &o);
            assert!(v.iter().all(|p| w.windows(2).any(|w| dist(*p, w[0], w[1]) < 0.03)), "{k}");
        }
        assert!(found > 0);
    }
    #[test]
    fn points_of_any_kind() {
        let bad = [f32::NAN, f32::INFINITY, f32::MAX, 0.];
        let v: Vec<Point> = (0..64).map(|i| (bad[i % 4], bad[i / 4 % 4])).collect();
        assert_eq!(pieces(&v).len(), 63);
        assert_eq!(pieces(&[(1., 1.); 50]).len(), 49);
        assert!(pieces(&[]).is_empty() && pieces(&[(0., 0.)]).is_empty());
        // A straight line with many points is one line.
        let v: Vec<Point> = (0..100).map(|i| (i as f32, i as f32 * 0.5)).collect();
        assert_eq!(pieces(&v), [Piece::Line((99., 49.5))]);
        // Back over its own steps.
        let v: Vec<Point> = (0..100).map(|i| (if i < 50 { i } else { 100 - i } as f32, 0.)).collect();
        assert_eq!(pieces(&v).last(), Some(&Piece::Line((1., 0.))));
    }
}
