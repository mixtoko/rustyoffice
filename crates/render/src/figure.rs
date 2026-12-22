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
    /// The matrix takes the unit square to its place: x = m0·u + m2·v + m4, y = m1·u + m3·v + m5.
    Image { data: Arc<Vec<u8>>, clip: [f32; 4], m: [f32; 6], alpha: f32, look: crate::look::Filter },
}
impl Paint {
    /// Lighter (`k` above 0) or darker (below). A picture stays as it is.
    pub fn shaded(mut self, k: f32) -> Paint {
        match &mut self {
            Paint::Solid(c, _) => *c = shaded(*c, k),
            Paint::Linear { stops, .. } | Paint::Radial { stops, .. } => stops.iter_mut().for_each(|s| s.1 = shaded(s.1, k)),
            Paint::Image { .. } => {}
        }
        self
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
#[derive(Clone, Copy, Debug)]
pub struct Stroke {
    pub thickness: f32,
    pub color: Color,
    pub alpha: f32,
    pub dash: Dash,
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
            Some(Paint::Image { m, .. }) => {
                let (o, u, v) = (f((m[4], m[5])), f((m[0] + m[4], m[1] + m[5])), f((m[2] + m[4], m[3] + m[5])));
                *m = [u.0 - o.0, u.1 - o.1, v.0 - o.0, v.1 - o.1, o.0, o.1];
            }
            _ => {}
        }
    }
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
pub(crate) fn stroke_outline(c: &[(Vec<(f32, f32)>, bool)], thickness: f32, p: Dash) -> Vec<Vec<(f32, f32)>> {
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
    let dashes = match p {
        Dash::Solid => vec![],
        Dash::Points => vec![thickness, thickness],
        Dash::Dashed => vec![thickness * 4., thickness * 3.],
        Dash::Pattern(v) => v.iter().map(|k| thickness * *k as f32).collect(),
    };
    // With so many dashes they could not be told apart, and stroking them one by one would never finish.
    let len: f64 = c.iter().flat_map(|(v, _)| v.windows(2)).map(|w| ((w[1].0 - w[0].0) as f64).hypot((w[1].1 - w[0].1) as f64)).filter(|x| x.is_finite()).sum();
    let dashes = if len > 10_000. * dashes.iter().sum::<f32>() as f64 { vec![] } else { dashes };
    let mut s = ZenoStroke::new(thickness);
    s.join(Join::Miter).cap(Cap::Butt).dash(&dashes, 0.);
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
