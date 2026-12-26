//! Outer shadows: read from the effects of a shape (or of its theme style) and drawn under it.
use crate::Slide;
pub use render::effects::Shadow;
use ooxml::theme::{mix, Color};
use ooxml::xml::Node;
use render::Command;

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
        Shadow::read(list, ph, &self.theme, rotation)
    }
}
/// The shadow of letters: what is drawn from `begin` on gets it underneath.
pub(crate) fn of_text(d: &Shadow, begin: usize, background: Color, rotation: f32, o: &mut crate::Batch) {
    let (dx, dy) = d.offset(rotation);
    let ink = mix(background, d.color, d.opacity as f64);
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
