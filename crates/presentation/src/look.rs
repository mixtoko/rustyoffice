//! The line and the fill a shape shows, once its theme and its layout have had their say: what the
//! dialogs start from. Only when editing.
use crate::hatch;
use ooxml::light_sort::LightSort as _;
use ooxml::xml::Node;
use render::figure::{Figure, GradientStop, Paint, Stroke};
use render::Command;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineLook {
    pub width: f32,
    pub color: u32,
    /// From 0 to 1.
    pub transparency: f32,
}
/// Most colours of a gradient that can be edited.
pub const MAX_STOPS: usize = 10;
/// The colours of a gradient: place (0 to 1), colour and opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stops {
    n: usize,
    v: [GradientStop; MAX_STOPS],
}
impl Stops {
    /// In order; `None` without any or with too many.
    pub fn new(s: &[GradientStop]) -> Option<Stops> {
        if s.is_empty() || s.len() > MAX_STOPS {
            return None;
        }
        let mut v = [(0., 0, 0.); MAX_STOPS];
        v[..s.len()].copy_from_slice(s);
        v[..s.len()].light_sort_by(|a, b| a.0.total_cmp(&b.0));
        Some(Stops { n: s.len(), v })
    }
    /// From one colour to another, both opaque.
    pub fn two(from: u32, to: u32) -> Stops {
        let mut v = [(0., 0, 0.); MAX_STOPS];
        (v[0], v[1]) = ((0., from, 1.), (1., to, 1.));
        Stops { n: 2, v }
    }
}
impl std::ops::Deref for Stops {
    type Target = [GradientStop];
    fn deref(&self) -> &[GradientStop] {
        &self.v[..self.n]
    }
}
/// How the colours of a gradient go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spread {
    #[default]
    Linear,
    /// From the middle to both sides.
    Mirrored,
    /// From the centre out.
    Radial,
    /// The same, as a rectangle.
    Rectangular,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub stops: Stops,
    pub spread: Spread,
    /// Degrees, clockwise from left to right.
    pub angle: f32,
    /// Where one that goes from the centre begins: left, top, right and bottom of the rectangle,
    /// as parts of the shape.
    pub focus: [f32; 4],
}
impl Gradient {
    pub fn two(from: u32, to: u32) -> Gradient {
        Gradient { stops: Stops::two(from, to), spread: Spread::Linear, angle: 0., focus: [0.5; 4] }
    }
    /// All its colours in the order the file says them.
    pub(crate) fn written(&self) -> Vec<GradientStop> {
        if self.spread != Spread::Mirrored {
            return self.stops.to_vec();
        }
        let before = self.stops.iter().rev().filter(|s| s.0 > 0.).map(|s| (0.5 - s.0 / 2., s.1, s.2));
        before.chain(self.stops.iter().map(|s| (0.5 + s.0 / 2., s.1, s.2))).collect()
    }
    /// A straight one that is the same from the middle to both sides is a mirrored one.
    pub(crate) fn folded(mut self, v: &[GradientStop]) -> Option<Gradient> {
        let n = v.len();
        let near = |a: f32, b: f32| (a - b).abs() < 0.002;
        let same = |a: &GradientStop, b: &GradientStop| near(a.0, 1. - b.0) && a.1 == b.1 && near(a.2, b.2);
        if self.spread == Spread::Linear && n > 2 && (0..n / 2).all(|k| same(&v[k], &v[n - 1 - k])) {
            let half: Vec<GradientStop> = v[n / 2..].iter().map(|s| (((s.0 - 0.5) * 2.).clamp(0., 1.), s.1, s.2)).collect();
            (self.spread, self.stops) = (Spread::Mirrored, Stops::new(&half)?);
        } else {
            self.stops = Stops::new(v)?;
        }
        Some(self)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FillLook {
    #[default]
    Nothing,
    Solid(u32),
    Gradient(Gradient),
    /// Angle in degrees, counterclockwise; distance in points.
    Hatch { color: u32, back: Option<u32>, angle: f32, distance: f32, lines: u8 },
    /// Points of one colour over another: the `pattFill` preset and both colours.
    Pattern { prst: &'static str, front: u32, back: u32 },
    Picture,
    /// Something these cannot say.
    Other,
}

pub(crate) fn line(s: Option<Stroke>) -> Option<LineLook> {
    s.map(|s| LineLook { width: (s.thickness * 100.).round() / 100., color: s.color, transparency: 1. - s.alpha })
}
pub(crate) fn fill(f: Option<&Paint>, own: Option<&Node>, hatch: Option<&hatch::Hatch>, colors: impl Fn(&Node) -> Option<u32>) -> FillLook {
    if let Some(h) = hatch {
        let back = if let Some(Paint::Solid(c, _)) = f { Some(*c) } else { None };
        return FillLook::Hatch { color: h.color, back, angle: h.angles.first().copied().unwrap_or(0.), distance: h.distance, lines: h.angles.len() as u8 };
    }
    let pattern = own.and_then(|p| p.child("pattFill")).and_then(|p| {
        let of = |k: &str| p.child(k).and_then(&colors);
        Some(FillLook::Pattern { prst: render::pattern::known(p.attr("prst")?)?, front: of("fgClr").unwrap_or(0), back: of("bgClr")? })
    });
    if let Some(p) = pattern {
        return p;
    }
    let way = own.and_then(|p| p.child("gradFill"));
    let gradient = |spread: Spread, angle: f32, focus: [f32; 4], v: &[GradientStop]| Gradient { stops: Stops::two(0, 0), spread, angle, focus }.folded(v).map_or(FillLook::Other, FillLook::Gradient);
    match f {
        None => FillLook::Nothing,
        Some(Paint::Solid(c, _)) => FillLook::Solid(*c),
        Some(Paint::Linear { a, b, stops }) => {
            let said = way.and_then(|p| p.child("lin")).and_then(|l| l.num::<f32>("ang")).map(|a| a / 60_000.);
            gradient(Spread::Linear, said.unwrap_or_else(|| (b.1 - a.1).atan2(b.0 - a.0).to_degrees()).rem_euclid(360.), [0.5; 4], stops)
        }
        Some(Paint::Radial { stops, .. } | Paint::Oval { stops, .. }) => {
            let r = way.and_then(|p| p.path(&["path", "fillToRect"]));
            let n = |k: &str| r.and_then(|r| r.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 100_000.) / 100_000.;
            let c = if r.is_some() { ((n("l") + 1. - n("r")) / 2., (n("t") + 1. - n("b")) / 2.) } else { (0.5, 0.5) };
            gradient(Spread::Radial, 0., [c.0, c.1, c.0, c.1], stops)
        }
        Some(Paint::Rectangular { stops, focus, .. }) => gradient(Spread::Rectangular, 0., *focus, stops),
        Some(Paint::Image { .. } | Paint::Tiled(_)) => FillLook::Picture,
    }
}

/// Most lines of a hatch in a sample, which is small.
const SAMPLE_LINES: f32 = 200.;
/// A box filled that way, to show it in a dialog; empty for a picture, which is not known.
pub fn sample(look: &FillLook, transparency: f32, [x, y, w, h]: [f32; 4]) -> Vec<Command> {
    let contours = vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)];
    let filled = |p: Paint| Command::Figure(Box::new(Figure { contours: contours.clone(), fill: Some(p), stroke: None }));
    match look {
        FillLook::Nothing | FillLook::Picture | FillLook::Other => vec![],
        FillLook::Solid(c) => vec![filled(Paint::Solid(*c, 1. - transparency))],
        FillLook::Gradient(g) => {
            let stops = g.written();
            let (cx, cy) = (x + w * (g.focus[0] + g.focus[2]) / 2., y + h * (g.focus[1] + g.focus[3]) / 2.);
            vec![filled(match g.spread {
                Spread::Linear | Spread::Mirrored => linear([x, y, w, h], g.angle, stops),
                Spread::Radial => Paint::Radial { center: (cx, cy), radio: (cx - x).max(x + w - cx).hypot((cy - y).max(y + h - cy)).max(1.), stops },
                Spread::Rectangular => Paint::Rectangular { m: [w, 0., 0., h, x, y], focus: g.focus, stops },
            })]
        }
        FillLook::Hatch { color, back, angle, distance, lines } => {
            let mut v: Vec<Command> = back.map(|c| filled(Paint::Solid(c, 1.))).into_iter().collect();
            let angles = (0..(*lines).clamp(1, 3)).map(|k| angle + k as f32 * if *lines == 2 { 90. } else { 45. }).collect();
            hatch::lines(&contours, &hatch::Hatch { angles, distance: distance.max((w + h) / SAMPLE_LINES), width: 0.75, color: *color, exact: false }, &mut v);
            v
        }
        FillLook::Pattern { prst, front, back } => {
            let Some(data) = render::pattern::picture(prst, *front, Some(*back)) else { return vec![] };
            let side = render::pattern::SIDE;
            let mut v = vec![Command::Clip { x, y, w, h }];
            let (nx, ny) = ((w / side).ceil().min(20.) as usize, (h / side).ceil().min(20.) as usize);
            v.extend((0..nx * ny).map(|k| Command::Image { x: x + (k % nx) as f32 * side, y: y + (k / nx) as f32 * side, w: side, h: side, data: data.clone(), clip: [0.; 4] }));
            v.push(Command::EndClip);
            v
        }
    }
}
/// A straight gradient in a box, which it crosses from side to side.
/// How a square, a rectangular or an elliptical gradient of LibreOffice runs, which can be turned in its shape.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Square,
    Rectangle,
    Ellipse,
}
pub(crate) struct Runs {
    kind: Kind,
    angle: f32,
    center: (f32, f32),
    border: f32,
}
impl Runs {
    /// What the shape carries, while its fill `f` is as it was written with it.
    pub(crate) fn of(shape: &Node, f: &Node) -> Option<Runs> {
        let (own, written) = crate::layers::odf_ext(shape)?.attr("gradient")?.split_once('|')?;
        if f.attr("rotWithShape") != Some("0") {
            return None;
        }
        let path = f.child("path")?;
        let r = path.child("fillToRect")?;
        if format!("{} {} {}", path.attr("path")?, r.attr("l")?, r.attr("t")?) != written {
            return None;
        }
        let mut v = own.split(' ');
        let kind = match v.next()? {
            "square" => Kind::Square,
            "rectangular" => Kind::Rectangle,
            "ellipsoid" => Kind::Ellipse,
            _ => return None,
        };
        let mut n = || v.next()?.parse::<f32>().ok().filter(|v| v.is_finite());
        Some(Runs { kind, angle: n()?.rem_euclid(360.), center: (n()?.clamp(0., 100.) / 100., n()?.clamp(0., 100.) / 100.), border: n()?.clamp(0., 99.) / 100. })
    }
    /// Where a circle of radius 1 goes to be its outer edge: the ellipse around the box, turned with it.
    /// The border makes it smaller, with the colours where they were.
    pub(crate) fn oval(&self, [x, y, w, h]: [f32; 4], stops: &mut [GradientStop]) -> [f32; 6] {
        let (s, c) = (-self.angle).to_radians().sin_cos();
        let inner = 1. - self.border;
        // They came as those of a circle that gets to the farthest corner.
        let far = |v: f32| v.max(1. - v);
        let reach = 2. * (w * far(self.center.0)).hypot(h * far(self.center.1)) / w.hypot(h).max(1e-3);
        let last = stops.len().saturating_sub(1);
        // What is around has the colour of the last one, also if it changes at the edge itself.
        stops.iter_mut().enumerate().for_each(|(k, p)| p.0 = if k == last { 1. } else { (p.0 * reach / inner).min(0.996) });
        let half = inner * std::f32::consts::FRAC_1_SQRT_2;
        let (a, b) = ((w * half).max(1e-3), (h * half).max(1e-3));
        [a * c, a * s, -b * s, b * c, x + w * self.center.0, y + h * self.center.1]
    }
    /// The matrix of its outer edge for a shape in that box, and where it ends inside: it narrows as much on
    /// all sides, so a long one ends in a line. If the box is not all in it, it is made larger, with the
    /// colours where they were.
    pub(crate) fn over(&self, [x, y, w, h]: [f32; 4], stops: &mut [GradientStop]) -> ([f32; 6], [f32; 4]) {
        let (s, c) = (-self.angle).to_radians().sin_cos();
        let (a, b) = if self.kind == Kind::Square { (w.max(h), w.max(h)) } else { (w, h) };
        // Turned, it still covers the shape; the border makes it smaller, with its shape.
        let inner = 1. - self.border;
        let (a, b) = (((a * c.abs() + b * s.abs()) * inner).max(1e-3), ((b * c.abs() + a * s.abs()) * inner).max(1e-3));
        let (cx, cy) = (x + w * self.center.0, y + h * self.center.1);
        let out = |(px, py): (f32, f32)| {
            let (dx, dy) = (px - cx, py - cy);
            ((dx * c + dy * s).abs() - a / 2.).max((dy * c - dx * s).abs() - b / 2.)
        };
        let more = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(out).into_iter().fold(0., f32::max);
        let half = a.min(b) / 2.;
        stops.iter_mut().for_each(|p| p.0 = (p.0 / inner).min(1.) * half / (half + more));
        let (a, b) = (a + 2. * more, b + 2. * more);
        let (u, v) = ((half + more) / a, (half + more) / b);
        ([a * c, a * s, -b * s, b * c, cx - (a * c - b * s) / 2., cy - (a * s + b * c) / 2.], [u, v, 1. - u, 1. - v])
    }
}
pub(crate) fn linear([x, y, w, h]: [f32; 4], angle: f32, stops: Vec<GradientStop>) -> Paint {
    let (cx, cy) = (x + w / 2., y + h / 2.);
    let (s, c) = angle.to_radians().sin_cos();
    let m = ((w * c).abs() + (h * s).abs()) / 2.;
    Paint::Linear { a: (cx - c * m, cy - s * m), b: (cx + c * m, cy + s * m), stops }
}
