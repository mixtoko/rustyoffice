//! The shapes between two others: their outlines are paired point by point, and each one in
//! between is part of the way from one to the other.
use crate::boolean::{self, BoolError};
use crate::curve::{at, lerp, stretch, Contour, Curve, Node, Pt};
use ooxml::light_sort::LightSort as _;

/// Most shapes between two.
pub const MAX_STEPS: usize = 100;
/// Most points in all of them.
const MAX_POINTS: usize = 200_000;
/// Places of an outline compared to find where the other one begins.
const SAMPLES: usize = 128;
/// Points this near, as a part of the way round, are the same one.
const SAME: f64 = 0.004;
/// Most points of an outline that are tried one against another.
const MAX_TRIED: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendError {
    /// One has an inside and the other is a line.
    Kinds,
    TooComplex,
}
/// Two shapes whose contours have as many points.
#[derive(Clone, Debug)]
pub struct Blend {
    pairs: Vec<(Contour, Contour)>,
    closed: bool,
}

impl Blend {
    /// For `steps` shapes between `a` and `b`, in the coordinates of the page.
    pub fn new(a: &Curve, b: &Curve, steps: usize) -> Result<Blend, BlendError> {
        let (mut p, closed) = contours(a)?;
        let (mut q, other) = contours(b)?;
        if closed != other {
            return Err(BlendError::Kinds);
        }
        // The largest one with the largest one.
        for v in [&mut p, &mut q] {
            v.light_sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        }
        let (ab, bb) = (a.bounds(), b.bounds());
        let mut pairs = vec![];
        for k in 0..p.len().max(q.len()) {
            // What only one of them has comes out of a point.
            let pair = match (p.get(k), q.get(k)) {
                (Some(x), Some(y)) if closed => around(&x.0, &if x.1 * y.1 < 0. { turned(&y.0) } else { y.0.clone() }),
                (Some(x), Some(y)) => along(&x.0, &y.0),
                (Some(x), None) => (x.0.clone(), shrunk(&x.0, ab, bb)),
                (None, Some(y)) => (shrunk(&y.0, bb, ab), y.0.clone()),
                (None, None) => break,
            };
            pairs.push(pair);
        }
        if pairs.iter().map(|p| p.0.nodes.len()).sum::<usize>().saturating_mul(steps) > MAX_POINTS {
            return Err(BlendError::TooComplex);
        }
        Ok(Blend { pairs, closed })
    }
    /// The shape at `t` of the way, from 0 to 1.
    pub fn at(&self, t: f64) -> Curve {
        let node = |(a, b): (&Node, &Node)| Node { p: lerp(a.p, b.p, t), before: lerp(a.before, b.before, t), after: lerp(a.after, b.after, t) };
        Curve { contours: self.pairs.iter().map(|(a, b)| Contour { nodes: a.nodes.iter().zip(&b.nodes).map(node).collect(), closed: self.closed, part: 0 }).collect(), parts: vec![(self.closed, true)] }
    }
}

/// The contours of a shape with the area of each one, and whether it has an inside.
fn contours(c: &Curve) -> Result<(Vec<(Contour, f64)>, bool), BlendError> {
    let (v, closed) = match boolean::outline(c) {
        Ok(v) => (v, true),
        Err(BoolError::Empty) if c.is_valid() => (c.contours.clone(), false),
        Err(_) => return Err(BlendError::TooComplex),
    };
    let measured = v.into_iter().filter(|c| c.segments() > 0).map(|c| {
        // Lines go by how long they are.
        let v = c.flat(0.1);
        let size = if closed { (0..v.len()).map(|i| (v[i], v[(i + 1) % v.len()])).map(|(a, b)| a.0 * b.1 - a.1 * b.0).sum::<f64>() / 2. } else { v.windows(2).map(|w| far(w[0], w[1])).sum() };
        (c, size)
    });
    let v: Vec<_> = measured.collect();
    if v.is_empty() { Err(BlendError::Kinds) } else { Ok((v, closed)) }
}
fn far(a: Pt, b: Pt) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn turned(c: &Contour) -> Contour {
    Contour { nodes: c.nodes.iter().rev().map(|n| Node { p: n.p, before: n.after, after: n.before }).collect(), ..c.clone() }
}
/// All its points where its middle would be in the other box.
fn shrunk(c: &Contour, from: [f64; 4], to: [f64; 4]) -> Contour {
    let b = bounds(c);
    let place = |k: usize| {
        let (m, w) = ((b[k] + b[k + 2]) / 2., from[k + 2] - from[k]);
        to[k] + (to[k + 2] - to[k]) * if w > 1e-6 { (m - from[k]) / w } else { 0.5 }
    };
    Contour { nodes: vec![Node::corner((place(0), place(1))); c.nodes.len()], ..c.clone() }
}
fn bounds(c: &Contour) -> [f64; 4] {
    Curve { contours: vec![c.clone()], parts: vec![] }.bounds()
}

/// A contour measured along itself. A place of it is the number of a segment and the parameter
/// there.
struct Way<'a> {
    c: &'a Contour,
    /// How far each end is, and the ends of each segment; as parts of the whole.
    ends: Vec<f64>,
    /// How far some places inside of each curve are, as parts of its length.
    inner: Vec<Option<[f64; INNER + 1]>>,
}
const INNER: usize = 16;
impl Way<'_> {
    fn of(c: &Contour) -> Way<'_> {
        let mut ends = vec![0.];
        let mut inner = vec![];
        for k in 0..c.segments() {
            let (s, straight) = c.segment(k);
            let mut own = [0.; INNER + 1];
            for j in 1..=INNER {
                own[j] = own[j - 1] + far(at(s, (j - 1) as f64 / INNER as f64), at(s, j as f64 / INNER as f64));
            }
            let l = if straight { far(s[0], s[3]) } else { own[INNER] };
            ends.push(ends[k] + l);
            inner.push((!straight && l > 0.).then(|| own.map(|x| x / l)));
        }
        let all = ends[ends.len() - 1];
        let n = c.segments() as f64;
        for (k, e) in ends.iter_mut().enumerate() {
            *e = if all > 0. { *e / all } else { k as f64 / n };
        }
        Way { c, ends, inner }
    }
    /// The place at a part of the way.
    fn place(&self, f: f64) -> f64 {
        let k = self.ends.partition_point(|e| *e <= f).clamp(1, self.ends.len() - 1) - 1;
        let w = self.ends[k + 1] - self.ends[k];
        let u = if w > 0. { ((f - self.ends[k]) / w).clamp(0., 1.) } else { 0. };
        let u = match &self.inner[k] {
            Some(v) => {
                let j = v.partition_point(|e| *e <= u).clamp(1, INNER) - 1;
                let w = v[j + 1] - v[j];
                (j as f64 + if w > 0. { (u - v[j]) / w } else { 0. }) / INNER as f64
            }
            None => u,
        };
        k as f64 + u
    }
    fn point(&self, f: f64) -> Pt {
        let p = self.place(f);
        let k = (p as usize).min(self.c.segments() - 1);
        let (s, straight) = self.c.segment(k);
        if straight { lerp(s[0], s[3], p - k as f64) } else { at(s, p - k as f64) }
    }
}
/// The stretch of a contour between two places of the same segment, and whether it is straight.
fn piece(c: &Contour, from: f64, until: f64) -> ([Pt; 4], bool) {
    let k = (from as usize).min(c.segments() - 1);
    let (s, straight) = c.segment(k);
    let (a, b) = ((from - k as f64).clamp(0., 1.), (until - k as f64).clamp(0., 1.));
    if straight {
        let (p, q) = (lerp(s[0], s[3], a), lerp(s[0], s[3], b));
        return ([p, lerp(p, q, 1. / 3.), lerp(p, q, 2. / 3.), q], true);
    }
    (stretch(s, a, b), false)
}
/// Two contours cut at places that go together; the first place comes again at the end if they
/// are closed.
fn cut(a: &Contour, b: &Contour, places: &[(f64, f64)]) -> (Contour, Contour) {
    let (n, m) = (a.segments() as f64, b.segments() as f64);
    let mut out: [Vec<Node>; 2] = [vec![], vec![]];
    for w in places.windows(2) {
        // A stretch that comes to the end of a closed one stops there.
        let end = |x: f64, y: f64, all: f64| if y < x && y == 0. { all } else { y };
        let (p, q) = (piece(a, w[0].0, end(w[0].0, w[1].0, n)), piece(b, w[0].1, end(w[0].1, w[1].1, m)));
        let straight = p.1 && q.1;
        for (v, s) in out.iter_mut().zip([p.0, q.0]) {
            let (after, before) = if straight { (s[0], s[3]) } else { (s[1], s[2]) };
            match v.last_mut() {
                Some(l) => l.after = after,
                None => v.push(Node { after, ..Node::corner(s[0]) }),
            }
            v.push(Node { before, ..Node::corner(s[3]) });
        }
    }
    let [mut x, mut y] = out;
    if a.closed {
        for v in [&mut x, &mut y] {
            if let (Some(l), Some(f)) = (v.pop(), v.first_mut()) {
                f.before = l.before;
            }
        }
    }
    (Contour { nodes: x, ..a.clone() }, Contour { nodes: y, ..b.clone() })
}
/// How far the points of two contours that go together are, each in its own box.
fn cost((a, b): &(Contour, Contour)) -> f64 {
    let (f, g) = (unit(a), unit(b));
    let mut sum = 0.;
    for k in 0..a.segments() {
        let ((p, sp), (q, sq)) = (a.segment(k), b.segment(k));
        let mid = |s: [Pt; 4], straight: bool| if straight { lerp(s[0], s[3], 0.5) } else { at(s, 0.5) };
        let l = far(f(p[0]), f(p[3])) + far(g(q[0]), g(q[3]));
        sum += l * (far(f(p[0]), g(q[0])).powi(2) + far(f(mid(p, sp)), g(mid(q, sq))).powi(2));
    }
    sum
}
/// Points of a contour as places of its box, from -1 to 1.
fn unit(c: &Contour) -> impl Fn(Pt) -> Pt {
    let b = bounds(c);
    let one = |k: usize| ((b[k] + b[k + 2]) / 2., if b[k + 2] - b[k] > 1e-6 { 2. / (b[k + 2] - b[k]) } else { 0. });
    let (x, y) = (one(0), one(1));
    move |p| ((p.0 - x.0) * x.1, (p.1 - y.0) * y.1)
}
/// Two closed contours that go the same way round.
fn around(a: &Contour, b: &Contour) -> (Contour, Contour) {
    let (f, g) = (unit(a), unit(b));
    let mut best: Option<((Contour, Contour), f64)> = None;
    // With as many points, each with one of the other.
    let n = a.nodes.len();
    if n == b.nodes.len() && n <= MAX_TRIED {
        let (p, q): (Vec<Pt>, Vec<Pt>) = (a.nodes.iter().map(|x| f(x.p)).collect(), b.nodes.iter().map(|x| g(x.p)).collect());
        let away = |s: usize| (0..n).map(|i| far(p[i], q[(i + s) % n]).powi(2)).sum::<f64>();
        let s = (0..n).map(|s| (s, away(s))).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |s| s.0);
        let places: Vec<(f64, f64)> = (0..=n).map(|i| ((i % n) as f64, ((i + s) % n) as f64)).collect();
        let v = cut(a, b, &places);
        let c = cost(&v);
        best = Some((v, c));
    }
    // And each point with the place that is as far along the other.
    let (wa, wb) = (Way::of(a), Way::of(b));
    let part = |k: usize| k as f64 / SAMPLES as f64;
    let (p, q): (Vec<Pt>, Vec<Pt>) = ((0..SAMPLES).map(|k| f(wa.point(part(k)))).collect(), (0..SAMPLES).map(|k| g(wb.point(part(k)))).collect());
    let away = |s: usize| (0..SAMPLES).map(|i| far(p[i], q[(i + s) % SAMPLES]).powi(2)).sum::<f64>();
    let s = (0..SAMPLES).map(|s| (s, away(s))).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0., |s| part(s.0));
    // From one of its points, if there is one there.
    let near = |e: &&f64| ((**e - s + 0.5).rem_euclid(1.) - 0.5).abs() < 1. / SAMPLES as f64;
    let s = wb.ends.iter().filter(near).min_by(|x, y| ((**x - s + 0.5).rem_euclid(1.) - 0.5).abs().total_cmp(&((**y - s + 0.5).rem_euclid(1.) - 0.5).abs())).copied().unwrap_or(s).rem_euclid(1.);
    let v = cut(a, b, &together(&wa, &wb, s));
    let c = cost(&v);
    match best {
        Some((w, d)) if d <= c => w,
        _ => v,
    }
}
/// Two lines, each from the end that is nearest to that of the other.
fn along(a: &Contour, b: &Contour) -> (Contour, Contour) {
    let ends = |c: &Contour| (c.nodes[0].p, c.nodes[c.nodes.len() - 1].p);
    let ((a0, a1), (b0, b1)) = (ends(a), ends(b));
    let b = if far(a0, b1) + far(a1, b0) < far(a0, b0) + far(a1, b1) - 1e-9 { turned(b) } else { b.clone() };
    // A closed contour of something that has no inside is followed as a line.
    let open = |c: &Contour| {
        let mut c = c.clone();
        if c.closed {
            c.nodes.push(c.nodes[0]);
            c.closed = false;
        }
        c
    };
    let (a, b) = (open(a), open(&b));
    if a.nodes.len() == b.nodes.len() {
        return cut(&a, &b, &(0..a.nodes.len()).map(|i| (i as f64, i as f64)).collect::<Vec<_>>());
    }
    cut(&a, &b, &together(&Way::of(&a), &Way::of(&b), 0.))
}
/// The places of all the points of two contours, the second one from `s` of the way on. Those
/// that nearly fall together are one.
fn together(a: &Way, b: &Way, s: f64) -> Vec<(f64, f64)> {
    let (n, m) = (a.c.segments(), b.c.segments());
    let place_b = |f: f64| {
        let f = f + s;
        b.place(if f >= 1. && b.c.closed { f - 1. } else { f })
    };
    // Its own points, by how far they are from where it begins.
    let mut of_b: Vec<(f64, f64)> = (0..m).map(|j| ((b.ends[j] - s).rem_euclid(1.), j as f64)).collect();
    if !b.c.closed {
        of_b.push((1., m as f64));
    }
    of_b.light_sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut v: Vec<(f64, f64, f64)> = vec![];
    let mut j = 0;
    for i in 0..n + !a.c.closed as usize {
        let f = a.ends[i];
        while j < of_b.len() && of_b[j].0 < f - SAME {
            // Not behind the last one, that may have gone with one a little before.
            let g = of_b[j].0.max(v.last().map_or(0., |l| l.0));
            v.push((g, a.place(g), of_b[j].1));
            j += 1;
        }
        // The last one stays apart if the next point is nearer to it.
        if j < of_b.len() && of_b[j].0 <= f + SAME && a.ends.get(i + 1).is_none_or(|g| (g - of_b[j].0).abs() >= (f - of_b[j].0).abs()) {
            v.push((f, i as f64, of_b[j].1));
            j += 1;
        } else {
            v.push((f, i as f64, place_b(f)));
        }
    }
    let last = v.last().map_or(0., |l| l.0);
    v.extend(of_b[j..].iter().map(|x| (x.0, a.place(x.0.max(last)), x.1)));
    let mut o: Vec<(f64, f64)> = v.into_iter().map(|x| (x.1, x.2)).collect();
    if a.c.closed {
        o.extend(o.first().copied());
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(n: &str, x: f64, y: f64, w: f64, h: f64) -> Curve {
        let mut c = Curve::from_paths(&render::geometry::preset_curves(n, &|_| None, w as f32, h as f32).unwrap());
        c.transform(|p| (p.0 + x, p.1 + y));
        c
    }
    fn line(v: &[Pt]) -> Curve {
        Curve { contours: vec![Contour { nodes: v.iter().map(|p| Node::corner(*p)).collect(), closed: false, part: 0 }], parts: vec![(false, true)] }
    }
    fn area(c: &Curve) -> f64 {
        c.contours.iter().map(|c| { let v = c.flat(0.01); (0..v.len()).map(|i| (v[i].0 * v[(i + 1) % v.len()].1 - v[i].1 * v[(i + 1) % v.len()].0) / 2.).sum::<f64>() }).sum::<f64>().abs()
    }

    #[test]
    fn same_kind_stays_so() {
        let b = Blend::new(&preset("rect", 0., 0., 100., 100.), &preset("rect", 300., 100., 200., 40.), 3).unwrap();
        let m = b.at(0.5);
        assert_eq!((m.len(), m.bounds()), (4, [150., 50., 300., 120.]));
        assert!((area(&m) - 150. * 70.).abs() < 0.1);
        let b = Blend::new(&preset("ellipse", 0., 0., 100., 100.), &preset("ellipse", 300., 0., 50., 50.), 3).unwrap();
        assert!((area(&b.at(0.5)) - std::f64::consts::PI * 37.5 * 37.5).abs() < 5.);
    }
    /// The ends are the shapes themselves, and what is in between has an area in between.
    #[test]
    fn from_one_to_another() {
        let all = ["rect", "ellipse", "triangle", "star5", "heart", "roundRect", "donut", "can", "cloud", "rightArrow", "plus"];
        for p in all {
            for q in all {
                let (a, b) = (preset(p, 0., 0., 100., 80.), preset(q, 200., 50., 60., 120.));
                let v = Blend::new(&a, &b, 10).unwrap();
                let whole = |c: &Curve| area(&Curve { contours: boolean::outline(c).unwrap(), parts: vec![] });
                let (x, y, m) = (area(&v.at(0.)), area(&v.at(1.)), area(&v.at(0.5)));
                assert!((x - whole(&a)).abs() < 3. && (y - whole(&b)).abs() < 3., "{p} {q}: {x} {y}");
                assert!(v.at(0.5).is_valid() && m > x.min(y) * 0.6 && m < x.max(y) * 1.25, "{p} {q}: {x} {m} {y}");
                let c = v.at(0.5).bounds();
                // A corner may go to somewhere else than the edge of a round one.
                assert!(c.iter().zip([100., 25., 180., 125.]).all(|(a, b)| (a - b).abs() < 20.), "{p} {q}: {c:?}");
            }
        }
    }
    #[test]
    fn lines_and_what_does_not_go_together() {
        let b = Blend::new(&line(&[(0., 0.), (100., 0.)]), &line(&[(100., 50.), (50., 80.), (0., 50.)]), 4).unwrap();
        let m = b.at(0.5);
        // The second one was drawn from the other side.
        assert_eq!((m.contours[0].nodes.len(), m.contours[0].closed), (3, false));
        assert_eq!((m.contours[0].nodes[0].p, m.contours[0].nodes[1].p, m.contours[0].nodes[2].p), ((0., 25.), (50., 40.), (100., 25.)));
        assert_eq!(Blend::new(&preset("rect", 0., 0., 9., 9.), &line(&[(0., 0.), (9., 9.)]), 2).unwrap_err(), BlendError::Kinds);
        let many = Curve { contours: vec![Contour { nodes: (0..3000).map(|i| Node::corner((i as f64, (i % 2) as f64))).collect(), closed: false, part: 0 }], parts: vec![(false, true)] };
        assert_eq!(Blend::new(&many, &many, 100).unwrap_err(), BlendError::TooComplex);
        assert!(Blend::new(&many, &many, 10).is_ok());
        // Nothing but a point, and all of it in the same place.
        for v in [vec![(5., 5.); 4], vec![(5., 5.), (5., 5.)]] {
            let mut p = line(&v);
            for closed in [true, false] {
                p.contours[0].closed = closed;
                p.parts[0].0 = closed;
                for other in [line(&[(0., 0.), (9., 9.)]), preset("star5", 0., 0., 50., 50.)] {
                    if let Ok(b) = Blend::new(&p, &other, 3) {
                        assert!(b.at(0.5).is_valid());
                    }
                }
            }
        }
    }
}
