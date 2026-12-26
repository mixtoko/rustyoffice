//! Figures with several contours, fills of any kind and a stroke.
pub use pixels::oval_way;
use crate::{Color, Dash};
use std::sync::Arc;
use swash::zeno::{Cap, Command, Join, PathBuilder, Stroke as ZenoStroke, Style, Vector};

/// Position (0 to 1), colour and opacity.
pub type GradientStop = (f32, Color, f32);
#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Color, f32),
    Linear { a: (f32, f32), b: (f32, f32), stops: Vec<GradientStop> },
    Radial { center: (f32, f32), radio: f32, stops: Vec<GradientStop> },
    /// Out to the edge of an ellipse, which the matrix makes of a circle of radius 1 around the origin,
    /// from the line in its middle (`pixels::oval_way`).
    Oval { m: [f32; 6], stops: Vec<GradientStop> },
    /// From a rectangle inside a box out to its sides. The matrix takes the unit square to the box,
    /// as that of a picture; `focus` (left, top, right, bottom) is the rectangle, in that square.
    Rectangular { m: [f32; 6], focus: [f32; 4], stops: Vec<GradientStop> },
    /// The matrix takes the unit square to its place: x = m0·u + m2·v + m4, y = m1·u + m3·v + m5.
    Image { data: Arc<Vec<u8>>, clip: [f32; 4], m: [f32; 6], alpha: f32, look: crate::look::Filter },
    /// A picture repeated in rows and columns.
    Tiled(Box<crate::tiles::Tiled>),
}
impl Paint {
    /// Lighter (`k` above 0) or darker (below). A picture stays as it is.
    pub fn shaded(mut self, k: f32) -> Paint {
        match &mut self {
            Paint::Solid(c, _) => *c = shaded(*c, k),
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Oval { stops, .. } | Paint::Rectangular { stops, .. } => stops.iter_mut().for_each(|s| s.1 = shaded(s.1, k)),
            Paint::Image { .. } | Paint::Tiled(_) => {}
        }
        self
    }
    /// The colours of a gradient.
    pub fn stops(&self) -> Option<&[GradientStop]> {
        match self {
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Oval { stops, .. } | Paint::Rectangular { stops, .. } => Some(stops),
            _ => None,
        }
    }
    /// A rectangular gradient as straight ones, one towards each side, for the formats that have
    /// no other: the outline of each and where its colours start and end, between `t0` and `t1` of
    /// the way out. They touch but do not overlap; with `under`, for opaque colours, the first ones
    /// go on under the others and no line is seen where they meet. What is inside `focus` is
    /// left out, and the sides it is already at.
    pub fn sides(m: &[f32; 6], focus: &[f32; 4], t0: f32, t1: f32, under: bool) -> Vec<([(f32, f32); 4], (f32, f32), (f32, f32))> {
        let at = |u: f32, v: f32| (m[0] * u + m[2] * v + m[4], m[1] * u + m[3] * v + m[5]);
        let [l, t, r, b] = *focus;
        let (cu, cv) = ((l + r) / 2., (t + b) / 2.);
        // The four corners of the rectangle that is that part of the way out.
        let ring = |k: f32| [(l - l * k, t - t * k), (r + (1. - r) * k, t - t * k), (r + (1. - r) * k, b + (1. - b) * k), (l - l * k, b + (1. - b) * k)];
        let (inner, outer) = (ring(t0), ring(t1));
        let axis = [((cu, t), (cu, 0.)), ((r, cv), (1., cv)), ((cu, b), (cu, 1.)), ((l, cv), (0., cv))];
        // Above and below first, which do not touch each other; the ones on the sides, over them.
        [0, 2, 1, 3]
            .into_iter()
            .filter(|k| axis[*k].0 != axis[*k].1)
            .map(|k| {
                let n = (k + 1) % 4;
                let v = match (under, k) {
                    (true, 0 | 2) => [(outer[k].0, inner[k].1), outer[k], outer[n], (outer[n].0, inner[n].1)],
                    _ => [inner[k], outer[k], outer[n], inner[n]],
                };
                (v.map(|p| at(p.0, p.1)), at(axis[k].0 .0, axis[k].0 .1), at(axis[k].1 .0, axis[k].1 .1))
            })
            .collect()
    }
}
/// The colour mixed with white (`k` above 0) or black (below).
pub fn shaded(c: Color, k: f32) -> Color {
    let end = if k > 0. { 255. } else { 0. };
    [16, 8, 0].iter().fold(0, |o, b| {
        let v = (c >> b & 255) as f32;
        o | ((v + (end - v) * k.abs().min(1.)).round() as Color) << b
    })
}
/// How the ends of a line, and of each of its dashes, are finished.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineCap {
    #[default]
    Flat,
    Round,
    Square,
}
pub use ooxml::shapes::LineJoin;
#[derive(Clone, Copy, Debug)]
pub struct Stroke {
    pub thickness: f32,
    pub color: Color,
    pub alpha: f32,
    pub dash: Dash,
    pub cap: LineCap,
    pub join: LineJoin,
}
impl Stroke {
    /// Whether there is a corner sharper than a right one.
    pub fn has_sharp(&self, c: &[(Vec<(f32, f32)>, bool)]) -> bool {
        let mut any = false;
        tips(c, self.thickness, LineJoin::Miter(u16::MAX), &[], &mut |_| any = true);
        any
    }
    /// How far the points of its corners stick out, those that go beyond half its width.
    pub fn tips(&self, c: &[(Vec<(f32, f32)>, bool)], put: &mut dyn FnMut((f32, f32))) {
        tips(c, self.thickness, self.join, &[], &mut |p| put(p[2]));
    }
    /// The lengths drawn and skipped, one after another; none if it is whole. Ends that stick out
    /// are part of the dash, or dots would touch each other.
    pub fn dashes(&self, thickness: f32) -> Vec<f32> {
        let mut v = match self.dash {
            Dash::Solid => vec![],
            Dash::Points => vec![thickness, thickness],
            Dash::Dashed => vec![thickness * 4., thickness * 3.],
            Dash::Pattern(v) => v.iter().map(|k| thickness * *k as f32).collect(),
            Dash::Own(long, gap) => vec![thickness * long as f32 / 100., thickness * gap as f32 / 100.],
        };
        if self.cap != LineCap::Flat {
            for (i, k) in v.iter_mut().enumerate() {
                *k = if i % 2 == 0 { (*k - thickness).max(thickness * 0.01) } else { *k + thickness };
            }
        }
        v
    }
}
#[derive(Clone, Debug, Default)]
pub struct Figure {
    /// Points, and whether it is closed.
    pub contours: Vec<(Vec<(f32, f32)>, bool)>,
    pub fill: Option<Paint>,
    pub stroke: Option<Stroke>,
}

impl Figure {
    /// Only a picture, not turned nor cut by its outline.
    pub fn is_upright_picture(&self) -> bool {
        let (Some(Paint::Image { m: [w, a, b, h, x, y], .. }), [(c, true)]) = (&self.fill, &self.contours[..]) else { return false };
        let near = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).abs() < 0.05 && (p.1 - q.1).abs() < 0.05;
        *a == 0. && *b == 0. && *w > 0. && *h > 0. && c.len() == 4 && c.iter().zip([(*x, *y), (x + w, *y), (x + w, y + h), (*x, y + h)]).all(|(p, q)| near(*p, q))
    }
    /// Moves all the points.
    pub fn transform(&mut self, f: &dyn Fn((f32, f32)) -> (f32, f32)) {
        self.contours.iter_mut().flat_map(|c| &mut c.0).for_each(|p| *p = f(*p));
        match &mut self.fill {
            Some(Paint::Linear { a, b, .. }) => (*a, *b) = (f(*a), f(*b)),
            Some(Paint::Radial { center, .. }) => *center = f(*center),
            Some(Paint::Image { m, .. } | Paint::Oval { m, .. } | Paint::Rectangular { m, .. }) => place(m, f),
            Some(Paint::Tiled(t)) => place(&mut t.m, f),
            _ => {}
        }
    }
}

/// Moves where a matrix takes the unit square, or the circle.
fn place(m: &mut [f32; 6], f: &dyn Fn((f32, f32)) -> (f32, f32)) {
    let (o, u, v) = (f((m[4], m[5])), f((m[0] + m[4], m[1] + m[5])), f((m[2] + m[4], m[3] + m[5])));
    *m = [u.0 - o.0, u.1 - o.1, v.0 - o.0, v.1 - o.1, o.0, o.1];
}

/// Colour and opacity at a position of the gradient.
pub fn color_at(v: &[GradientStop], t: f32) -> (Color, f32) {
    let Some(i) = v.iter().position(|p| p.0 >= t) else { return v.last().map_or((0, 0.), |p| (p.1, p.2)) };
    if i == 0 {
        return (v[0].1, v[0].2);
    }
    let (a, b) = (v[i - 1], v[i]);
    let k = if b.0 > a.0 { (t - a.0) / (b.0 - a.0) } else { 1. };
    (ooxml::theme::mix(a.1, b.1, k as f64), a.2 + (b.2 - a.2) * k)
}

/// Outline of the stroke, to fill it with the non-zero rule.
pub(crate) fn stroke_outline(c: &[(Vec<(f32, f32)>, bool)], thickness: f32, look: &Stroke) -> Vec<Vec<(f32, f32)>> {
    let mut path: Vec<Command> = vec![];
    for (v, closes) in c {
        // Repeated points spoil the corners.
        let mut ant = None;
        for q in v.iter().filter(|q| q.0.is_finite() && q.1.is_finite()) {
            if ant.is_none() {
                path.move_to(Vector::new(q.0, q.1));
            } else if ant != Some(*q) {
                path.line_to(Vector::new(q.0, q.1));
            }
            ant = Some(*q);
        }
        if *closes && ant.is_some() {
            path.close();
        }
    }
    let dashes = look.dashes(thickness);
    // With so many dashes they could not be told apart, and stroking them one by one would never finish.
    let len: f64 = c.iter().flat_map(|(v, _)| v.windows(2)).map(|w| ((w[1].0 - w[0].0) as f64).hypot((w[1].1 - w[0].1) as f64)).filter(|x| x.is_finite()).sum();
    let dashes = if len > 10_000. * dashes.iter().sum::<f32>() as f64 { vec![] } else { dashes };
    let mut s = ZenoStroke::new(thickness);
    let join = match look.join {
        LineJoin::Miter(limit) => {
            s.miter_limit(limit as f32 / 100.);
            Join::Miter
        }
        LineJoin::Round => Join::Round,
        LineJoin::Bevel => Join::Bevel,
    };
    let cap = match look.cap {
        LineCap::Flat => Cap::Butt,
        LineCap::Round => Cap::Round,
        LineCap::Square => Cap::Square,
    };
    s.join(join).cap(cap).dash(&dashes, 0.);
    let mut outside: Vec<Command> = vec![];
    swash::zeno::apply(&path[..], Style::Stroke(s), None, &mut outside);
    let mut o: Vec<Vec<(f32, f32)>> = vec![];
    let curve = |o: &mut Vec<Vec<(f32, f32)>>, a: Vector, b: Vector, c: Vector| {
        let Some(u) = o.last_mut() else { return };
        let p = *u.last().unwrap_or(&(c.x, c.y));
        for i in 1..=4 {
            let t = i as f32 / 4.;
            let k = 1. - t;
            let e = [k * k * k, 3. * k * k * t, 3. * k * t * t, t * t * t];
            u.push((e[0] * p.0 + e[1] * a.x + e[2] * b.x + e[3] * c.x, e[0] * p.1 + e[1] * a.y + e[2] * b.y + e[3] * c.y));
        }
    };
    for c in outside {
        match c {
            Command::MoveTo(p) => o.push(vec![(p.x, p.y)]),
            Command::LineTo(p) => {
                if let Some(u) = o.last_mut() {
                    u.push((p.x, p.y))
                }
            }
            Command::QuadTo(a, p) => curve(&mut o, a, a, p),
            Command::CurveTo(a, b, p) => curve(&mut o, a, b, p),
            Command::Close => {}
        }
    }
    tips(c, thickness, look.join, &dashes, &mut |p| o.push(p.to_vec()));
    o
}

/// Corners sharper than a right one, which what strokes the lines always cuts: from the corner, the
/// piece up to its point, if it is within the limit. All turn the same way as the rest of the line.
fn tips(c: &[(Vec<(f32, f32)>, bool)], thickness: f32, join: LineJoin, dashes: &[f32], put: &mut dyn FnMut([(f32, f32); 4])) {
    let LineJoin::Miter(limit) = join else { return };
    let (least, r) = (100. / limit.max(100) as f32, thickness.max(0.01) / 2.);
    // Up to this one there are only corners that are already done.
    if least > 0.7 {
        return;
    }
    let whole: f32 = dashes.iter().sum();
    // Whether a dash goes over that point of the way.
    let drawn = |at: f32| {
        let mut left = at.rem_euclid(whole);
        dashes.iter().enumerate().any(|(i, d)| {
            let on = i % 2 == 0 && left > 0. && left < *d;
            left -= d;
            on
        })
    };
    for (v, closes) in c {
        // The last two points that are not the same, and how far along the last one is.
        let (mut a, mut b, mut at) = (None, None, 0f32);
        let mut corner = |a: (f32, f32), b: (f32, f32), c: (f32, f32), at: f32| {
            let (u, w) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
            if u.0 * w.0 + u.1 * w.1 >= 0. {
                return;
            }
            let (lu, lw) = (u.0.hypot(u.1), w.0.hypot(w.1));
            let (u, w) = ((u.0 / lu, u.1 / lu), (w.0 / lw, w.1 / lw));
            let sin = ((1. + u.0 * w.0 + u.1 * w.1) / 2.).max(0.).sqrt();
            if sin < least || whole > 0. && !drawn(at) {
                return;
            }
            // Towards the outside of the turn.
            let side = if u.0 * w.1 - u.1 * w.0 > 0. { r } else { -r };
            let (n, m) = ((u.1 * side, -u.0 * side), (w.1 * side, -w.0 * side));
            let k = 1. / (2. * sin * sin);
            let mut p = [b, (b.0 + n.0, b.1 + n.1), (b.0 + (n.0 + m.0) * k, b.1 + (n.1 + m.1) * k), (b.0 + m.0, b.1 + m.1)];
            if side < 0. {
                p.swap(1, 3);
            }
            put(p);
        };
        let start = v.iter().position(|q| q.0.is_finite() && q.1.is_finite()).unwrap_or(0);
        let mut second = None;
        for q in v[start.min(v.len())..].iter().filter(|q| q.0.is_finite() && q.1.is_finite()) {
            if b == Some(*q) {
                continue;
            }
            if let Some(p) = b {
                second.get_or_insert(*q);
                if let Some(a) = a {
                    corner(a, p, *q, at);
                }
                if whole > 0. {
                    at += (q.0 - p.0).hypot(q.1 - p.1);
                }
            }
            (a, b) = (b, Some(*q));
        }
        // The corner where it closes, and the one before it if the first point is not repeated.
        if let (true, Some(first), Some(second), Some(mut a), Some(b)) = (*closes, v.get(start), second, a, b) {
            if b != *first {
                corner(a, b, *first, at);
                at += (first.0 - b.0).hypot(first.1 - b.1);
                a = b;
            }
            // It is seen if a dash ends there and another one begins.
            if whole == 0. || drawn(at) {
                corner(a, *first, second, dashes.first().map_or(0., |d| d / 2.));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ends_and_corners_of_a_line() {
        let corner = [(vec![(0., 0.), (100., 0.), (100., 100.)], false)];
        let out = |cap, join, dash| {
            let v = stroke_outline(&corner, 20., &Stroke { thickness: 20., color: 0, alpha: 1., dash, cap, join });
            let of = |f: fn(&(f32, f32)) -> f32| v.iter().flatten().map(f).fold(f32::MIN, f32::max);
            // How far it goes to the left, below, and towards the corner; and how many pieces.
            (of(|p| -p.0), of(|p| p.1), of(|p| p.0 - p.1), v.len())
        };
        let near = |a: f32, b: f32| (a - b).abs() < 0.6;
        let (a, b, c, _) = out(LineCap::Flat, LineJoin::SHARP, Dash::Solid);
        assert!(near(a, 0.) && near(b, 100.) && near(c, 120.), "{a} {b} {c}");
        let (a, b, c, _) = out(LineCap::Round, LineJoin::Round, Dash::Solid);
        assert!(near(a, 10.) && near(b, 110.) && near(c, 100. + 10. * 2f32.sqrt()), "{a} {b} {c}");
        let (a, _, c, _) = out(LineCap::Square, LineJoin::Bevel, Dash::Solid);
        assert!(near(a, 10.) && near(c, 110.), "{a} {c}");
        // As many round dots as square ones, and apart.
        let flat = out(LineCap::Flat, LineJoin::SHARP, Dash::Points).3;
        assert!(flat >= 5 && out(LineCap::Round, LineJoin::Round, Dash::Points).3.abs_diff(flat) <= 1);
    }
    /// How many times around a point go some contours.
    fn turns(v: &[Vec<(f32, f32)>], (x, y): (f32, f32)) -> i32 {
        v.iter().map(|c| (0..c.len()).map(|i| (c[i], c[(i + 1) % c.len()])).map(|(a, b)| {
            if (a.1 <= y) == (b.1 <= y) || a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0) < x { 0 } else if a.1 <= y { 1 } else { -1 }
        }).sum::<i32>()).sum()
    }
    #[test]
    fn sharp_corners_end_in_a_point() {
        let line = |dash, join| Stroke { thickness: 10., color: 0, alpha: 1., dash, cap: LineCap::Flat, join };
        // 45 degrees to the right, going either way, closed or not: its point is 13 further.
        let v = [(0., 0.), (100., 0.), (0., 100.)];
        let back = [(0., 100.), (100., 0.), (0., 0.)];
        for (v, closes) in [(v, false), (back, false), (v, true), (back, true)] {
            for (limit, there) in [(2.5, false), (2.7, true), (8., true)] {
                let o = stroke_outline(&[(v.to_vec(), closes)], 10., &line(Dash::Solid, LineJoin::miter(limit)));
                assert_eq!(turns(&o, (110., -4.)) != 0, there, "{v:?} {closes} {limit}");
                // All that has the line goes on having it, also under the piece added.
                for p in [(100.2, -4.), (100.1, 0.1), (101., -1.), (50., 0.1), (50., 50.)] {
                    assert_ne!(turns(&o, p), 0, "{v:?} {closes} {limit} {p:?}");
                }
                assert_eq!(turns(&o, (115., -4.)), 0);
            }
        }
        // The corner where it closes, with the first point repeated or not.
        for v in [vec![(100., 0.), (0., 100.), (0., 0.)], vec![(100., 0.), (0., 100.), (0., 0.), (100., 0.)]] {
            assert_ne!(turns(&stroke_outline(&[(v.clone(), true)], 10., &line(Dash::Solid, LineJoin::SHARP)), (110., -4.)), 0);
            assert_eq!(turns(&stroke_outline(&[(v, false)], 10., &line(Dash::Solid, LineJoin::SHARP)), (110., -4.)), 0);
        }
        // Dashes of 40 and gaps of 30: the corner at 100 is in one and that at 60 is not.
        for (x, there) in [(100., true), (60., false)] {
            let o = stroke_outline(&[(vec![(0., 0.), (x, 0.), (0., x)], false)], 10., &line(Dash::Dashed, LineJoin::SHARP));
            assert_eq!(turns(&o, (x + 10., -4.)) != 0, there, "{x}");
        }
        // Back over itself, nothing, or what is not a number.
        for v in [vec![], vec![(1., 1.)], vec![(0., 0.), (9., 0.), (0., 0.)], vec![(0., 0.), (f32::NAN, 0.), (9., 0.), (0., 0.1)], vec![(1e30, 0.), (-1e30, 1.), (1e30, 2.)]] {
            for closes in [false, true] {
                let s = line(Dash::Dashed, LineJoin::miter(f64::INFINITY));
                stroke_outline(&[(v.clone(), closes)], 10., &s);
                s.has_sharp(&[(v.clone(), closes)]);
            }
        }
    }
    #[test]
    fn the_sides_of_a_rectangular_gradient_fill_its_box() {
        let area = |v: &[(f32, f32); 4]| (0..4).map(|i| v[i].0 * v[(i + 1) % 4].1 - v[(i + 1) % 4].0 * v[i].1).sum::<f32>().abs() / 2.;
        let m = [200., 0., 0., 100., 10., 20.];
        for focus in [[0.5, 0.5, 0.5, 0.5], [0.2, 0.3, 0.6, 0.4], [0., 0., 0., 0.], [1., 0., 1., 0.]] {
            let inside = (focus[2] - focus[0]) * (focus[3] - focus[1]) * 20_000.;
            // In bands, as when the opacity changes: they fill the box and never overlap.
            let all: f32 = (0..4).flat_map(|i| Paint::sides(&m, &focus, i as f32 / 4., (i + 1) as f32 / 4., false)).map(|s| area(&s.0)).sum();
            assert!((all + inside - 20_000.).abs() < 1., "{focus:?}: {all} {inside}");
            for (v, a, b) in Paint::sides(&m, &focus, 0., 1., true) {
                assert!(a != b && v.iter().all(|p| (9.9..=210.1).contains(&p.0) && (19.9..=120.1).contains(&p.1)), "{focus:?}");
            }
        }
        // From a corner there are only two ways out.
        assert_eq!(Paint::sides(&m, &[0., 0., 0., 0.], 0., 1., true).len(), 2);
    }
}
