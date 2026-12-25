//! Orders between two states of the same thing.
use super::Object;
use render::figure::{color_at, GradientStop};
use render::{Command, Dash, Figure, Paint, Shape, Stroke};
use std::sync::Arc;

type Point = (f32, f32);
/// Most points of an outline made to go into another one with a different number of them.
const MAX_POINTS: usize = 4000;
/// Most pairs of points looked at to find those that go together; with more, by how far along they are.
const MAX_LOOKS: usize = 200_000;
/// The same in all the slide.
pub(super) const ALL_LOOKS: usize = 20_000_000;

pub(super) fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
fn mid(a: Point, b: Point, k: f32) -> Point {
    (mix(a.0, b.0, k), mix(a.1, b.1, k))
}
fn colour(a: u32, b: u32, k: f32) -> u32 {
    if a == b { a } else { ooxml::theme::mix(a, b, k as f64) }
}

/// The box of something in its two states, and how much it is turned in each.
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    c: [Point; 2],
    size: [Point; 2],
    turned: [f32; 2],
}
/// A turn around a point.
pub(super) struct Turn {
    from: Point,
    to: Point,
    sin: f32,
    cos: f32,
    /// Clockwise.
    degrees: f32,
}
impl Turn {
    pub fn new(from: Point, to: Point, degrees: f32) -> Turn {
        let (sin, cos) = if degrees == 0. { (0., 1.) } else { degrees.to_radians().sin_cos() };
        Turn { from, to, sin, cos, degrees }
    }
    fn point(&self, p: Point) -> Point {
        let (x, y) = (p.0 - self.from.0, p.1 - self.from.1);
        if self.degrees == 0. {
            return (x + self.to.0, y + self.to.1);
        }
        (x * self.cos - y * self.sin + self.to.0, x * self.sin + y * self.cos + self.to.1)
    }
    pub fn order(&self, c: &mut Command) {
        let f = |p: Point| self.point(p);
        match c {
            Command::Text { x, y, rotation, .. } => {
                (*x, *y) = f((*x, *y));
                *rotation -= self.degrees;
            }
            Command::Line { x0, y0, x1, y1, .. } => {
                (*x0, *y0) = f((*x0, *y0));
                (*x1, *y1) = f((*x1, *y1));
            }
            Command::Polygon { points, .. } => points.iter_mut().for_each(|p| *p = f(*p)),
            Command::Figure(g) => g.transform(&f),
            // The others are upright: `pair` makes figures of them if they turn.
            Command::Rect { x, y, .. } | Command::Overlay { x, y, .. } | Command::Image { x, y, .. } | Command::Clip { x, y, .. } => {
                (*x, *y) = (*x - self.from.0 + self.to.0, *y - self.from.1 + self.to.1);
            }
            Command::EndClip | Command::ScreenOnly(_) => {}
        }
    }
}
fn centre(o: &Object) -> Point {
    (o.bbox[0] + o.bbox[2] / 2., o.bbox[1] + o.bbox[3] / 2.)
}
impl Frame {
    pub fn new(a: &Object, b: &Object) -> Frame {
        let way = (b.rotation - a.rotation).rem_euclid(360.);
        // The short way round.
        let way = if way > 180. { way - 360. } else { way };
        Frame { c: [centre(a), centre(b)], size: [(a.bbox[2], a.bbox[3]), (b.bbox[2], b.bbox[3])], turned: [a.rotation, a.rotation + way] }
    }
    fn centre(&self, k: f32) -> Point {
        mid(self.c[0], self.c[1], k)
    }
    fn degrees(&self, k: f32) -> f32 {
        if self.turned[0] == self.turned[1] { self.turned[0] } else { mix(self.turned[0], self.turned[1], k) }
    }
    pub fn upright(&self) -> bool {
        self.turned == [0., 0.]
    }
    /// From how it is without being turned, already between its places, to where it goes.
    pub fn turn(&self, k: f32) -> Turn {
        let c = self.centre(k);
        Turn::new(c, c, self.degrees(k))
    }
    /// From how it is drawn in one of its states to where it goes, without changing its size.
    pub fn carry(&self, k: f32, last: bool) -> Turn {
        let n = last as usize;
        Turn::new(self.c[n], self.centre(k), self.degrees(k) - self.turned[n])
    }
    /// One of its states without being turned.
    fn flat(&self, c: &Command, last: bool) -> Command {
        let n = last as usize;
        let mut c = c.clone();
        if self.turned[n] != 0. {
            // What is drawn upright is not so any more.
            if matches!(c, Command::Rect { .. } | Command::Overlay { .. } | Command::Image { .. }) {
                c = figure(c);
            }
            Turn::new(self.c[n], self.c[n], -self.turned[n]).order(&mut c);
        }
        c
    }
    fn scale(&self, k: f32, last: bool) -> (f32, f32) {
        let (s, z) = (self.size[last as usize], mid(self.size[0], self.size[1], k));
        let k = |z: f32, s: f32| if s > 0.5 { (z / s).clamp(0., 100.) } else { 1. };
        (k(z.0, s.0), k(z.1, s.1))
    }
    /// Takes what is drawn in one of its states to where it goes.
    pub fn matrix(&self, k: f32, last: bool, stretched: bool) -> [f32; 6] {
        let n = last as usize;
        let (sx, sy) = if stretched { self.scale(k, last) } else { (1., 1.) };
        let (c, z) = (self.c[n], self.centre(k));
        let turn = |d: f32| if d == 0. { (0., 1.) } else { d.to_radians().sin_cos() };
        let ((s0, c0), (s1, c1)) = (turn(-self.turned[n]), turn(self.degrees(k)));
        // Turned back, stretched and turned again.
        let (p, q, r, t) = (sx * c0, -sx * s0, sy * s0, sy * c0);
        let m = if sx == sy && self.degrees(k) == self.turned[n] { [sx, 0., 0., sy] } else { [c1 * p - s1 * r, c1 * q - s1 * t, s1 * p + c1 * r, s1 * q + c1 * t] };
        [m[0], m[1], m[2], m[3], z.0 - m[0] * c.0 - m[1] * c.1, z.1 - m[2] * c.0 - m[3] * c.1]
    }
    /// How many times its size in one of its states it gets to have.
    pub fn greatest(&self, last: bool) -> f32 {
        let (x, y) = self.scale(!last as usize as f32, last);
        (x * y).max(1.)
    }
    /// Whether one picture is enough for both sizes, and which: the greatest one.
    pub fn resembles(&self) -> Option<bool> {
        let (x, y) = self.scale(1., false);
        ((0.45..2.2).contains(&x) && (0.45..2.2).contains(&y)).then_some(x * y > 1.)
    }
}

/// The two states of an order, with as many points and colours in one as in the other.
pub(super) struct Pair(Command, Command);

fn solid(points: Vec<Point>, color: u32, alpha: f32) -> Command {
    Command::Figure(Box::new(Figure { contours: vec![(points, true)], fill: Some(Paint::Solid(color, alpha)), stroke: None }))
}
/// As a figure, if it is something that covers.
fn figure(c: Command) -> Command {
    let of = |x: f32, y: f32, w: f32, h: f32| vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    match c {
        Command::Rect { x, y, w, h, color } => solid(of(x, y, w, h), color, 1.),
        Command::Overlay { x, y, w, h, color, alpha } => solid(of(x, y, w, h), color, alpha),
        Command::Polygon { points, color } => solid(points, color, 1.),
        Command::Image { x, y, w, h, data, clip } => {
            let fill = Paint::Image { data, clip, m: [w, 0., 0., h, x, y], alpha: 1., look: Default::default() };
            Command::Figure(Box::new(Figure { contours: vec![(of(x, y, w, h), true)], fill: Some(fill), stroke: None }))
        }
        c => c,
    }
}
/// How far along each point is, from 0 to 1. The last one of a closed outline is where it began.
fn along(v: &[Point], closed: bool) -> Vec<f32> {
    let mut t = vec![0f32];
    let mut sum = 0f32;
    for (a, b) in v.iter().zip(v.iter().skip(1).chain(closed.then_some(v).and_then(|v| v.first()))) {
        sum += (b.0 - a.0).hypot(b.1 - a.1);
        t.push(sum);
    }
    if sum > 0. {
        t.iter_mut().for_each(|x| *x /= sum);
    }
    t
}
fn places(v: &[Point], t: &[f32], at: &[f32]) -> Vec<Point> {
    let mut n = 0;
    at.iter()
        .map(|x| {
            while n + 2 < t.len() && t[n + 1] < *x {
                n += 1;
            }
            let (a, b) = (v[n % v.len()], v[(n + 1) % v.len()]);
            let d = t.get(n + 1).map_or(0., |e| e - t[n]);
            mid(a, b, if d > 0. { ((x - t[n]) / d).clamp(0., 1.) } else { 0. })
        })
        .collect()
}
/// Where each point is in the box of all of them, from 0 to 1, and which way the outline goes there.
fn seen_from_afar(v: &[Point], closed: bool) -> Vec<(Point, Point)> {
    let first = v[0];
    let b = v.iter().fold([first.0, first.1, first.0, first.1], |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]);
    let (w, h) = ((b[2] - b[0]).max(1e-3), (b[3] - b[1]).max(1e-3));
    let at = |p: Point| ((p.0 - b[0]) / w, (p.1 - b[1]) / h);
    let n = v.len();
    (0..n)
        .map(|i| {
            let (p, q) = if closed { (v[(i + n - 1) % n], v[(i + 1) % n]) } else { (v[i.saturating_sub(1)], v[(i + 1).min(n - 1)]) };
            let d = (q.0 - p.0, q.1 - p.1);
            let l = d.0.hypot(d.1).max(1e-6);
            (at(v[i]), (d.0 / l, d.1 / l))
        })
        .collect()
}
/// The points of two outlines that go together, in order and without leaving any out: those in the
/// same place of their box, going the same way. A corner goes to a corner however round each one is.
fn matched(a: &[Point], b: &[Point], closed: bool) -> Vec<(usize, usize)> {
    let (p, q) = (seen_from_afar(a, closed), seen_from_afar(b, closed));
    let far = |i: usize, j: usize| {
        let ((u, d), (v, e)) = (p[i], q[j]);
        let c = (u.0 - v.0).powi(2) + (u.1 - v.1).powi(2) + (1. - d.0 * e.0 - d.1 * e.1) * 0.5;
        if c.is_finite() { c } else { 1e3 }
    };
    let (n, m) = (a.len(), b.len());
    // The best way to each pair, row by row, and where it comes from: both, `a` or `b`.
    let mut from = vec![0u8; n * m];
    let mut row = vec![0f32; m];
    for i in 0..n {
        let mut diagonal = f32::INFINITY;
        for j in 0..m {
            let up = if i > 0 { row[j] } else { f32::INFINITY };
            let left = if j > 0 { row[j - 1] } else { f32::INFINITY };
            let (best, way) = [(diagonal, 0), (up, 1), (left, 2)].into_iter().min_by(|x, y| x.0.total_cmp(&y.0)).unwrap_or((0., 0));
            row[j] = far(i, j) + if i + j == 0 { 0. } else { best };
            from[i * m + j] = way;
            diagonal = up;
        }
    }
    let (mut i, mut j) = (n - 1, m - 1);
    let mut v = vec![(i, j)];
    while i + j > 0 {
        let way = from[i * m + j];
        i -= (way != 2 && i > 0) as usize;
        j -= (way != 1 && j > 0) as usize;
        v.push((i, j));
    }
    v.reverse();
    v
}
/// Two outlines with the points of both, each where it is along them.
fn outlines(a: &mut Vec<Point>, b: &mut Vec<Point>, closed: bool, looks: &mut usize) -> Option<()> {
    if a.len() == b.len() {
        return Some(());
    }
    if a.is_empty() || b.is_empty() || a.len() + b.len() > MAX_POINTS {
        return None;
    }
    let n = a.len() * b.len();
    if n <= MAX_LOOKS && n <= *looks {
        *looks -= n;
        let v = matched(a, b, closed);
        (*a, *b) = (v.iter().map(|p| a[p.0]).collect(), v.iter().map(|p| b[p.1]).collect());
        return Some(());
    }
    let (ta, tb) = (along(a, closed), along(b, closed));
    let mut at: Vec<f32> = ta.iter().chain(&tb).copied().collect();
    if at.iter().any(|t| !t.is_finite()) {
        return None;
    }
    at.sort_by(f32::total_cmp);
    at.dedup_by(|x, y| *x - *y < 1e-5);
    if closed {
        at.pop();
    }
    (*a, *b) = (places(a, &ta, &at), places(b, &tb, &at));
    Some(())
}
fn stops(a: &mut Vec<GradientStop>, b: &mut Vec<GradientStop>) {
    let same = a.len() == b.len() && a.iter().zip(&*b).all(|(p, q)| p.0 == q.0);
    if same {
        return;
    }
    let mut at: Vec<f32> = a.iter().chain(&*b).map(|p| p.0).collect();
    at.sort_by(f32::total_cmp);
    at.dedup();
    let of = |v: &[GradientStop]| at.iter().map(|t| { let c = color_at(v, *t); (*t, c.0, c.1) }).collect();
    (*a, *b) = (of(a), of(b));
}
fn stops_mut(p: &mut Paint) -> Option<&mut Vec<GradientStop>> {
    match p {
        Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Oval { stops, .. } | Paint::Rectangular { stops, .. } => Some(stops),
        _ => None,
    }
}
/// The same paint with only one colour.
fn plain(p: &Paint, c: u32, a: f32) -> Paint {
    let mut p = p.clone();
    if let Some(v) = stops_mut(&mut p) {
        v.iter_mut().for_each(|s| (s.1, s.2) = (c, a));
    }
    p
}
fn clear(p: &Paint) -> Option<Paint> {
    Some(match p {
        Paint::Solid(c, _) => Paint::Solid(*c, 0.),
        Paint::Image { .. } | Paint::Tiled(_) => return None,
        p => {
            let mut p = p.clone();
            stops_mut(&mut p)?.iter_mut().for_each(|s| s.2 = 0.);
            p
        }
    })
}
fn same_data(a: &Arc<Vec<u8>>, b: &Arc<Vec<u8>>) -> bool {
    Arc::ptr_eq(a, b) || a == b
}
fn fills(a: &mut Option<Paint>, b: &mut Option<Paint>) -> Option<()> {
    match (&mut *a, &mut *b) {
        (None, None) => {}
        (None, Some(q)) => *a = Some(clear(q)?),
        (Some(p), None) => *b = Some(clear(p)?),
        (Some(p), Some(q)) => match (&mut *p, &mut *q) {
            (Paint::Solid(..), Paint::Solid(..)) => {}
            (Paint::Solid(c, o), q) if q.stops().is_some() => *p = plain(q, *c, *o),
            (p, Paint::Solid(c, o)) if p.stops().is_some() => *q = plain(p, *c, *o),
            (Paint::Linear { stops: s, .. }, Paint::Linear { stops: t, .. })
            | (Paint::Radial { stops: s, .. }, Paint::Radial { stops: t, .. })
            | (Paint::Oval { stops: s, .. }, Paint::Oval { stops: t, .. })
            | (Paint::Rectangular { stops: s, .. }, Paint::Rectangular { stops: t, .. }) => stops(s, t),
            (Paint::Image { data: d, look: l, .. }, Paint::Image { data: e, look: m, .. }) if l == m && same_data(d, e) => *e = d.clone(),
            _ => return None,
        },
    }
    Some(())
}
fn figures(a: &mut Figure, b: &mut Figure, looks: &mut usize) -> Option<()> {
    if a.contours.len() != b.contours.len() {
        return None;
    }
    for (p, q) in a.contours.iter_mut().zip(&mut b.contours) {
        if p.1 != q.1 {
            return None;
        }
        outlines(&mut p.0, &mut q.0, p.1, looks)?;
    }
    match (&mut a.stroke, &mut b.stroke) {
        (None, None) | (Some(_), Some(_)) => {}
        (p @ None, Some(q)) => *p = Some(Stroke { alpha: 0., ..*q }),
        (Some(p), q @ None) => *q = Some(Stroke { alpha: 0., ..*p }),
    }
    fills(&mut a.fill, &mut b.fill)
}
fn same_face(a: &Shape, b: &Shape) -> bool {
    a.text == b.text && a.glyphs.len() == b.glyphs.len() && a.faces.len() == b.faces.len() && a.faces.iter().zip(&b.faces).all(|(p, q)| Arc::ptr_eq(p, q) || p.key == q.key)
}
/// The letters of both, in the same font: from one place, size and colour to the others.
pub(super) fn letters(a: &Command, b: &Command, f: &Frame) -> Option<Pair> {
    let (Command::Text { shape: p, .. }, Command::Text { shape: q, .. }) = (a, b) else { return None };
    same_face(p, q).then(|| {
        let (x, mut y) = (f.flat(a, false), f.flat(b, true));
        // The same turn said in another way is no turn.
        if let (Command::Text { rotation: r, .. }, Command::Text { rotation: s, .. }) = (&x, &mut y) {
            *s -= ((*s - r) / 360.).round() * 360.;
        }
        Pair(x, y)
    })
}
fn pair(a: &Command, b: &Command, f: &Frame, looks: &mut usize) -> Option<Pair> {
    use Command::*;
    let (x, y) = (f.flat(a, false), f.flat(b, true));
    match (&x, &y) {
        (Text { .. }, Text { .. }) => return letters(a, b, f),
        (Line { .. }, Line { .. }) | (EndClip, EndClip) => return Some(Pair(x, y)),
        (ScreenOnly(p), ScreenOnly(q)) => return (p == q).then_some(Pair(x, y)),
        (Clip { .. }, Clip { .. }) => return f.upright().then_some(Pair(x, y)),
        (Rect { .. }, Rect { .. }) | (Overlay { .. }, Overlay { .. }) if f.upright() => return Some(Pair(x, y)),
        (Polygon { points: p, .. }, Polygon { points: q, .. }) if p.len() == q.len() => return Some(Pair(x, y)),
        (Image { data: p, .. }, Image { data: q, .. }) if f.upright() => return same_data(p, q).then_some(Pair(x, y)),
        _ => {}
    }
    let (mut x, mut y) = (figure(x), figure(y));
    let (Figure(p), Figure(q)) = (&mut x, &mut y) else { return None };
    figures(p, q, looks)?;
    Some(Pair(x, y))
}
/// Each order with its own in the other state, if they are `alike` (the same kind of thing) and go one by one.
pub(super) fn pairs(a: &[Command], b: &[Command], f: &Frame, alike: bool, looks: &mut usize) -> Option<Vec<Pair>> {
    if !alike || a.len() != b.len() {
        return None;
    }
    a.iter().zip(b).map(|(x, y)| pair(x, y, f, looks)).collect()
}

fn matrix(a: &[f32; 6], b: &[f32; 6], k: f32) -> [f32; 6] {
    std::array::from_fn(|i| mix(a[i], b[i], k))
}
fn gradient(a: &[GradientStop], b: &[GradientStop], k: f32) -> Vec<GradientStop> {
    a.iter().zip(b).map(|(p, q)| (p.0, colour(p.1, q.1, k), mix(p.2, q.2, k))).collect()
}
fn paint(a: &Paint, b: &Paint, k: f32) -> Paint {
    match (a, b) {
        (Paint::Solid(c, o), Paint::Solid(d, p)) => Paint::Solid(colour(*c, *d, k), mix(*o, *p, k)),
        (Paint::Linear { a, b, stops: s }, Paint::Linear { a: c, b: d, stops: t }) => Paint::Linear { a: mid(*a, *c, k), b: mid(*b, *d, k), stops: gradient(s, t, k) },
        (Paint::Radial { center: c, radio: r, stops: s }, Paint::Radial { center: d, radio: q, stops: t }) => Paint::Radial { center: mid(*c, *d, k), radio: mix(*r, *q, k), stops: gradient(s, t, k) },
        (Paint::Oval { m, stops: s }, Paint::Oval { m: n, stops: t }) => Paint::Oval { m: matrix(m, n, k), stops: gradient(s, t, k) },
        (Paint::Rectangular { m, focus: f, stops: s }, Paint::Rectangular { m: n, focus: g, stops: t }) => {
            Paint::Rectangular { m: matrix(m, n, k), focus: std::array::from_fn(|i| mix(f[i], g[i], k)), stops: gradient(s, t, k) }
        }
        (Paint::Image { data, clip: c, m, alpha: o, look }, Paint::Image { clip: d, m: n, alpha: p, .. }) => {
            Paint::Image { data: data.clone(), clip: std::array::from_fn(|i| mix(c[i], d[i], k)), m: matrix(m, n, k), alpha: mix(*o, *p, k), look: *look }
        }
        // `fills` lets nothing else go through.
        _ => a.clone(),
    }
}
fn dash(a: Dash, b: Dash, k: f32) -> Dash {
    if k < 0.5 { a } else { b }
}
fn stroke(a: &Stroke, b: &Stroke, k: f32) -> Stroke {
    let near = if k < 0.5 { a } else { b };
    Stroke { thickness: mix(a.thickness, b.thickness, k), color: colour(a.color, b.color, k), alpha: mix(a.alpha, b.alpha, k), ..*near }
}
impl Pair {
    /// Between both states, and turned.
    pub fn at(&self, k: f32, t: &Turn) -> Command {
        let m = |a: &f32, b: &f32| mix(*a, *b, k);
        use Command::*;
        let mut c = match (&self.0, &self.1) {
            (Rect { x, y, w, h, color }, Rect { x: a, y: b, w: c, h: d, color: e }) => Rect { x: m(x, a), y: m(y, b), w: m(w, c), h: m(h, d), color: colour(*color, *e, k) },
            (Overlay { x, y, w, h, color, alpha }, Overlay { x: a, y: b, w: c, h: d, color: e, alpha: f }) => {
                Overlay { x: m(x, a), y: m(y, b), w: m(w, c), h: m(h, d), color: colour(*color, *e, k), alpha: m(alpha, f) }
            }
            (Line { x0, y0, x1, y1, thickness, color, dash: p }, Line { x0: a, y0: b, x1: c, y1: d, thickness: e, color: f, dash: q }) => {
                Line { x0: m(x0, a), y0: m(y0, b), x1: m(x1, c), y1: m(y1, d), thickness: m(thickness, e), color: colour(*color, *f, k), dash: dash(*p, *q, k) }
            }
            (Polygon { points: p, color }, Polygon { points: q, color: d }) => Polygon { points: p.iter().zip(q).map(|(a, b)| mid(*a, *b, k)).collect(), color: colour(*color, *d, k) },
            (Figure(p), Figure(q)) => Figure(Box::new(render::Figure {
                contours: p.contours.iter().zip(&q.contours).map(|(a, b)| (a.0.iter().zip(&b.0).map(|(a, b)| mid(*a, *b, k)).collect(), a.1)).collect(),
                fill: p.fill.as_ref().zip(q.fill.as_ref()).map(|(a, b)| paint(a, b, k)),
                stroke: p.stroke.as_ref().zip(q.stroke.as_ref()).map(|(a, b)| stroke(a, b, k)),
            })),
            (Text { x, y, size, color, shape, rotation }, Text { x: a, y: b, size: c, color: d, shape: s, rotation: r }) => {
                let near = if k < 0.5 { shape } else { s };
                let (o, p) = (shape.look.opacity, s.look.opacity);
                let shape = if o == p { near.clone() } else { lighter(near, mix(o as f32, p as f32, k)) };
                Text { x: m(x, a), y: m(y, b), size: m(size, c), color: colour(*color, *d, k), shape, rotation: m(rotation, r) }
            }
            (Image { x, y, w, h, data, clip }, Image { x: a, y: b, w: c, h: d, clip: e, .. }) => {
                Image { x: m(x, a), y: m(y, b), w: m(w, c), h: m(h, d), data: data.clone(), clip: std::array::from_fn(|i| mix(clip[i], e[i], k)) }
            }
            (Clip { x, y, w, h }, Clip { x: a, y: b, w: c, h: d }) => Clip { x: m(x, a), y: m(y, b), w: m(w, c), h: m(h, d) },
            (c, _) => c.clone(),
        };
        t.order(&mut c);
        c
    }
}

/// The same letters with that opacity, in per cent.
fn lighter(s: &Shape, opacity: f32) -> Arc<Shape> {
    let look = render::LetterLook { opacity: opacity.round().clamp(1., 100.) as u8, ..s.look };
    Arc::new(Shape { text: s.text.clone(), faces: s.faces.clone(), glyphs: s.glyphs.clone(), width: s.width, rtl: s.rtl, look })
}
/// An order of a text carried somewhere, and seen only that much.
pub(super) fn faded(c: &Command, alpha: f32, t: &Turn) -> Command {
    let mut c = c.clone();
    if alpha < 1. {
        match &mut c {
            Command::Text { shape, .. } => {
                *shape = lighter(shape, shape.look.opacity.min(100) as f32 * alpha);
            }
            Command::Rect { x, y, w, h, color } => c = Command::Overlay { x: *x, y: *y, w: *w, h: *h, color: *color, alpha },
            Command::Overlay { alpha: a, .. } => *a *= alpha,
            _ => {
                if let Command::Line { x0, y0, x1, y1, thickness, color, dash } = c {
                    let stroke = Stroke { thickness, color, alpha: 1., dash, cap: Default::default(), join: Default::default() };
                    c = Command::Figure(Box::new(Figure { contours: vec![(vec![(x0, y0), (x1, y1)], false)], fill: None, stroke: Some(stroke) }));
                }
                c = figure(c);
                if let Command::Figure(g) = &mut c {
                    if let Some(s) = &mut g.stroke {
                        s.alpha *= alpha;
                    }
                    match &mut g.fill {
                        Some(Paint::Solid(_, a) | Paint::Image { alpha: a, .. }) => *a *= alpha,
                        Some(Paint::Tiled(t)) => t.alpha *= alpha,
                        Some(p) => stops_mut(p).into_iter().flatten().for_each(|s| s.2 *= alpha),
                        None => {}
                    }
                }
            }
        }
    }
    if t.degrees != 0. && matches!(c, Command::Rect { .. } | Command::Overlay { .. } | Command::Image { .. }) {
        c = figure(c);
    }
    t.order(&mut c);
    c
}

/// Whether both draw one picture alone, the same one and cut in the same way.
pub(super) fn same_picture(a: &[Command], b: &[Command]) -> bool {
    let of = |v: &[Command]| match v {
        [Command::Image { data, clip, .. }] => Some((data.clone(), *clip, 1f32, Default::default(), 4)),
        [Command::Figure(g)] if g.stroke.is_none() => match &g.fill {
            Some(Paint::Image { data, clip, alpha, look, .. }) => Some((data.clone(), *clip, *alpha, *look, g.contours.iter().map(|c| c.0.len()).sum())),
            _ => None,
        },
        _ => None,
    };
    let (Some(p), Some(q)) = (of(a), of(b)) else { return false };
    same_data(&p.0, &q.0) && p.1.iter().zip(&q.1).all(|(a, b)| (a - b).abs() < 1e-3) && (p.2, p.3, p.4) == (q.2, q.3, q.4)
}
/// Whether both draw the same.
pub(super) fn equal(a: &[Command], b: &[Command]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}
fn same_paint(a: &Paint, b: &Paint) -> bool {
    let p = |a: Point, b: Point| near(a.0, b.0) && near(a.1, b.1);
    let m = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| near(*a, *b));
    match (a, b) {
        (Paint::Solid(c, o), Paint::Solid(d, q)) => (c, o) == (d, q),
        (Paint::Linear { a, b, stops: s }, Paint::Linear { a: c, b: d, stops: t }) => p(*a, *c) && p(*b, *d) && s == t,
        (Paint::Radial { center: c, radio: r, stops: s }, Paint::Radial { center: d, radio: q, stops: t }) => p(*c, *d) && near(*r, *q) && s == t,
        (Paint::Oval { m: x, stops: s }, Paint::Oval { m: y, stops: t }) => m(x, y) && s == t,
        (Paint::Rectangular { m: x, focus: f, stops: s }, Paint::Rectangular { m: y, focus: g, stops: t }) => m(x, y) && f == g && s == t,
        (Paint::Image { data, clip, m: x, alpha, look }, Paint::Image { data: e, clip: d, m: y, alpha: o, look: l }) => (clip, alpha, look) == (d, o, l) && m(x, y) && same_data(data, e),
        (Paint::Tiled(s), Paint::Tiled(t)) => (s.clip, s.count, s.flips, s.alpha, s.look) == (t.clip, t.count, t.flips, t.alpha, t.look) && m(&s.m, &t.m) && same_data(&s.data, &t.data),
        _ => false,
    }
}
fn same(a: &Command, b: &Command) -> bool {
    use Command::*;
    let v = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| near(*a, *b));
    match (a, b) {
        (Rect { x, y, w, h, color }, Rect { x: p, y: q, w: r, h: s, color: d }) => color == d && v(&[*x, *y, *w, *h], &[*p, *q, *r, *s]),
        (Overlay { x, y, w, h, color, alpha }, Overlay { x: p, y: q, w: r, h: s, color: d, alpha: o }) => (color, alpha) == (d, o) && v(&[*x, *y, *w, *h], &[*p, *q, *r, *s]),
        (Line { x0, y0, x1, y1, thickness, color, dash }, Line { x0: p, y0: q, x1: r, y1: s, thickness: t, color: d, dash: e }) => {
            (color, dash) == (d, e) && v(&[*x0, *y0, *x1, *y1, *thickness], &[*p, *q, *r, *s, *t])
        }
        (Polygon { points, color }, Polygon { points: q, color: d }) => color == d && points.len() == q.len() && points.iter().zip(q).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1)),
        (Figure(p), Figure(q)) => {
            let lines = p.contours.len() == q.contours.len() && p.contours.iter().zip(&q.contours).all(|(a, b)| a.1 == b.1 && a.0.len() == b.0.len() && a.0.iter().zip(&b.0).all(|(a, b)| near(a.0, b.0) && near(a.1, b.1)));
            let around = match (&p.stroke, &q.stroke) {
                (Some(s), Some(t)) => near(s.thickness, t.thickness) && (s.color, s.alpha, s.dash, s.cap, s.join) == (t.color, t.alpha, t.dash, t.cap, t.join),
                (s, t) => s.is_none() && t.is_none(),
            };
            let inside = match (&p.fill, &q.fill) {
                (Some(s), Some(t)) => same_paint(s, t),
                (s, t) => s.is_none() && t.is_none(),
            };
            lines && around && inside
        }
        (Text { x, y, size, color, shape, rotation }, Text { x: p, y: q, size: r, color: d, shape: s, rotation: t }) => {
            color == d && v(&[*x, *y, *size, *rotation], &[*p, *q, *r, *t]) && (Arc::ptr_eq(shape, s) || same_face(shape, s) && shape.look == s.look && near(shape.width, s.width))
        }
        (Image { x, y, w, h, data, clip }, Image { x: p, y: q, w: r, h: s, data: e, clip: d }) => clip == d && v(&[*x, *y, *w, *h], &[*p, *q, *r, *s]) && same_data(data, e),
        (Clip { x, y, w, h }, Clip { x: p, y: q, w: r, h: s }) => v(&[*x, *y, *w, *h], &[*p, *q, *r, *s]),
        (EndClip, EndClip) => true,
        (ScreenOnly(a), ScreenOnly(b)) => a == b,
        _ => false,
    }
}
#[cfg(test)]
impl Pair {
    pub fn first(&self) -> &Command {
        &self.0
    }
}
