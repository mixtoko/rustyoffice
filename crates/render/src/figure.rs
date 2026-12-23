//! Figures with several contours, fills of any kind and a stroke.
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
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Rectangular { stops, .. } => stops.iter_mut().for_each(|s| s.1 = shaded(s.1, k)),
            Paint::Image { .. } | Paint::Tiled(_) => {}
        }
        self
    }
    /// The colours of a gradient.
    pub fn stops(&self) -> Option<&[GradientStop]> {
        match self {
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } | Paint::Rectangular { stops, .. } => Some(stops),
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
/// How its corners are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineJoin {
    #[default]
    Miter,
    Round,
    Bevel,
}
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
    /// The lengths drawn and skipped, one after another; none if it is whole. Ends that stick out
    /// are part of the dash, or dots would touch each other.
    pub fn dashes(&self, thickness: f32) -> Vec<f32> {
        let mut v = match self.dash {
            Dash::Solid => vec![],
            Dash::Points => vec![thickness, thickness],
            Dash::Dashed => vec![thickness * 4., thickness * 3.],
            Dash::Pattern(v) => v.iter().map(|k| thickness * *k as f32).collect(),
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
            Some(Paint::Image { m, .. } | Paint::Rectangular { m, .. }) => place(m, f),
            Some(Paint::Tiled(t)) => place(&mut t.m, f),
            _ => {}
        }
    }
}

/// Moves where a matrix takes the unit square.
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
        LineJoin::Miter => Join::Miter,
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
    o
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
        let (a, b, c, _) = out(LineCap::Flat, LineJoin::Miter, Dash::Solid);
        assert!(near(a, 0.) && near(b, 100.) && near(c, 120.), "{a} {b} {c}");
        let (a, b, c, _) = out(LineCap::Round, LineJoin::Round, Dash::Solid);
        assert!(near(a, 10.) && near(b, 110.) && near(c, 100. + 10. * 2f32.sqrt()), "{a} {b} {c}");
        let (a, _, c, _) = out(LineCap::Square, LineJoin::Bevel, Dash::Solid);
        assert!(near(a, 10.) && near(c, 110.), "{a} {c}");
        // As many round dots as square ones, and apart.
        let flat = out(LineCap::Flat, LineJoin::Miter, Dash::Points).3;
        assert!(flat >= 5 && out(LineCap::Round, LineJoin::Round, Dash::Points).3.abs_diff(flat) <= 1);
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
