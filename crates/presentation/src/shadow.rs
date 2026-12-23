//! Outer shadows: read from the effects of a shape (or of its theme style) and drawn under it.
use crate::effects::Made;
use crate::{is_true, Slide};
use ooxml::theme::{mix, Color};
use ooxml::xml::Node;
use render::geometry::GeomPath;
use render::{Command, Figure, Paint, Stroke};

/// Most figures a soft edge is made of.
const LAYERS: usize = 6;

/// The outer shadow of a shape. Lengths in points; the angle, clockwise from the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub color: Color,
    /// From 0 to 1.
    pub opacity: f32,
    pub blur: f32,
    pub distance: f32,
    pub angle: f32,
}
impl Default for Shadow {
    fn default() -> Self {
        Shadow { color: 0, opacity: 0.4, blur: 4., distance: 3., angle: 45. }
    }
}
/// The other effects of a shape.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shine {
    /// Colour, opacity and how far it gets, in points.
    pub glow: Option<(Color, f32, f32)>,
    /// How wide its faded edge is, in points.
    pub soft: Option<f32>,
    pub mirror: bool,
}
/// What a shape shows besides its geometry, for the dialogs. Only when editing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub shadow: Option<Shadow>,
    pub shine: Shine,
    /// Radius of its corners, in points, if it is a rectangle or a picture.
    pub corner: Option<f32>,
    /// Transparency of its fill or picture, from 0 to 1, if it has one.
    pub transparency: Option<f32>,
    /// What a picture hides on each side (left, top, right, bottom), as a part of itself.
    pub crop: Option<[f32; 4]>,
    pub keep_ratio: bool,
    /// Its line and its fill as shown.
    pub line: Option<crate::look::LineLook>,
    pub fill: crate::look::FillLook,
}

/// Radius of the corners of a rectangle of that size.
pub(crate) fn corner(geo: Option<&Node>, w: f32, h: f32) -> Option<f32> {
    match geo {
        None => Some(0.),
        Some(g) if g.is("prstGeom") => match g.attr("prst") {
            Some("rect") => Some(0.),
            Some("roundRect") => {
                let v = g.child("avLst").and_then(|l| l.all_items("gd").next()).and_then(|d| d.attr("fmla")).and_then(|f| f.strip_prefix("val ")?.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).unwrap_or(16_667.);
                Some(v.clamp(0., 50_000.) / 100_000. * w.min(h))
            }
            _ => None,
        },
        _ => None,
    }
}
pub(crate) fn crop(blip_fill: &Node) -> [f32; 4] {
    let s = blip_fill.child("srcRect");
    ["l", "t", "r", "b"].map(|k| s.and_then(|s| s.num::<f32>(k)).filter(|v| v.is_finite()).map_or(0., |v| (v / 100_000.).clamp(-10., 0.95)))
}

impl Slide<'_, '_> {
    /// The shadow of a shape turned `rotation` degrees: its own, inherited or from its style.
    pub(crate) fn shadow(&self, sp: &[&Node], s: &Node, rotation: f32) -> Option<Shadow> {
        let (list, ph) = self.effect_list(sp, s)?;
        self.shadow_in(list, ph, rotation)
    }
    /// That of a list of effects.
    pub(crate) fn shadow_in(&self, list: &Node, ph: Option<Color>, rotation: f32) -> Option<Shadow> {
        let n = list.child("outerShdw")?;
        let (color, alpha) = self.theme.color_alpha(n, ph)?;
        let length = |k: &str| n.num::<f32>(k).filter(|v| v.is_finite()).map_or(0., |v| (v / crate::EMU).clamp(0., 1000.));
        let angle = n.num::<f32>("dir").filter(|v| v.is_finite()).map_or(0., |v| v / 60_000.);
        // It turns with the shape unless it says otherwise.
        let turn = if matches!(n.attr("rotWithShape"), None) || is_true(n.attr("rotWithShape")) { rotation } else { 0. };
        Some(Shadow { color, opacity: alpha as f32, blur: length("blurRad"), distance: length("dist"), angle: (angle + turn).rem_euclid(360.) })
    }
}
impl Shadow {
    /// How far it falls, in a shape that will be turned `rotation` degrees after being drawn.
    fn offset(&self, rotation: f32) -> (f32, f32) {
        let (s, c) = (self.angle - rotation).to_radians().sin_cos();
        (self.distance * c, self.distance * s)
    }
    /// Draws it for these outlines, filled or only stroked.
    pub(crate) fn draw(&self, v: &[GeomPath], filled: bool, stroke: Option<Stroke>, rotation: f32, made: &mut Made, o: &mut Vec<Command>) {
        if self.opacity <= 0. {
            return;
        }
        let paths: Vec<_> = v.iter().filter(|t| if filled { t.fill } else { t.line }).flat_map(|t| t.contours.iter()).collect();
        let points = || paths.iter().flat_map(|c| &c.0);
        let (x0, y0, x1, y1) = points().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |m, p| (m.0.min(p.0), m.1.min(p.1), m.2.max(p.0), m.3.max(p.1)));
        if x0 > x1 {
            return;
        }
        let (cx, cy, w, h) = ((x0 + x1) / 2., (y0 + y1) / 2., x1 - x0, y1 - y0);
        let (dx, dy) = self.offset(rotation);
        // A wide edge would show its layers, one inside another: a picture of it, blurred.
        if self.blur > 0.7 * LAYERS as f32 {
            let contours = paths.iter().map(|(p, closed)| (p.iter().map(|p| (p.0 + dx, p.1 + dy)).collect(), *closed)).collect();
            let stroke = stroke.map(|s| Stroke { color: self.color, alpha: 1., ..s });
            let whole = [Command::Figure(Box::new(Figure { contours, fill: filled.then_some(Paint::Solid(self.color, 1.)), stroke }))];
            if let Some(c) = made.shade(&whole, self.color, self.opacity, self.blur) {
                o.push(c);
                return;
            }
        }
        let n = if self.blur < 0.5 { 1 } else { ((self.blur / 0.7).ceil() as usize).clamp(2, LAYERS) };
        // Layers on top of each other add up to the opacity in the middle.
        let alpha = 1. - (1. - self.opacity.min(0.999)).powf(1. / n as f32);
        for k in 0..n {
            let soft = if n == 1 { 0. } else { self.blur * (0.5 - k as f32 / (n - 1) as f32) };
            // The border of a filled shape makes its shadow wider too.
            let grow = soft + if filled { stroke.as_ref().map_or(0., |s| s.thickness / 2.) } else { 0. };
            let scale = |side: f32| if side > 0.1 { ((side + 2. * grow) / side).max(0.) } else { 1. };
            let (ex, ey) = if filled { (scale(w), scale(h)) } else { (1., 1.) };
            let contours = paths.iter().map(|(p, closed)| (p.iter().map(|p| (cx + (p.0 - cx) * ex + dx, cy + (p.1 - cy) * ey + dy)).collect(), *closed)).collect();
            let stroke = if filled { None } else { stroke.map(|s| Stroke { thickness: (s.thickness + 2. * grow).max(0.2), color: self.color, alpha, ..s }) };
            o.push(Command::Figure(Box::new(Figure { contours, fill: filled.then_some(Paint::Solid(self.color, alpha)), stroke })));
        }
    }
    /// The shadow of letters: what is drawn from `begin` on gets it underneath.
    pub(crate) fn of_text(&self, begin: usize, background: Color, rotation: f32, o: &mut crate::Batch) {
        let (dx, dy) = self.offset(rotation);
        let ink = mix(background, self.color, self.opacity as f64);
        let v: Vec<Command> = o.cmds[begin..]
            .iter()
            .filter_map(|c| match c.clone() {
                Command::Text { x, y, size, shape, rotation, .. } => Some(Command::Text { x: x + dx, y: y + dy, size, color: ink, shape, rotation }),
                _ => None,
            })
            .collect();
        let n = v.len();
        o.cmds.splice(begin..begin, v);
        for m in &mut o.para_marks {
            if m.1 .0 >= begin {
                m.1 = (m.1 .0 + n, m.1 .1 + n);
            }
        }
    }
}
