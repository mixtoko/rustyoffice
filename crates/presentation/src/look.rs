//! The line and the fill a shape shows, once its theme and its layout have had their say: what the
//! dialogs start from. Only when editing.
use crate::hatch;
use ooxml::xml::Node;
use render::figure::{Paint, Stroke};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineLook {
    pub width: f32,
    pub color: u32,
    /// From 0 to 1.
    pub transparency: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FillLook {
    #[default]
    Nothing,
    Solid(u32),
    /// The first and the last colour; radial, from the centre out. The angle in degrees, clockwise
    /// from left to right.
    Gradient { from: u32, to: u32, angle: f32, radial: bool },
    /// Angle in degrees, counterclockwise; distance in points.
    Hatch { color: u32, back: Option<u32>, angle: f32, distance: f32, lines: u8 },
    Picture,
    /// Something these cannot say.
    Other,
}

pub(crate) fn line(s: Option<Stroke>) -> Option<LineLook> {
    s.map(|s| LineLook { width: (s.thickness * 100.).round() / 100., color: s.color, transparency: 1. - s.alpha })
}
pub(crate) fn fill(f: Option<&Paint>, own: Option<&Node>, hatch: Option<&hatch::Hatch>) -> FillLook {
    if let Some(h) = hatch {
        let back = if let Some(Paint::Solid(c, _)) = f { Some(*c) } else { None };
        return FillLook::Hatch { color: h.color, back, angle: h.angles.first().copied().unwrap_or(0.), distance: h.distance, lines: h.angles.len() as u8 };
    }
    match f {
        None => FillLook::Nothing,
        Some(Paint::Solid(c, _)) => FillLook::Solid(*c),
        Some(Paint::Linear { a, b, stops }) => {
            let (Some(from), Some(to)) = (stops.first(), stops.last()) else { return FillLook::Other };
            let said = own.and_then(|p| p.path(&["gradFill", "lin"])).and_then(|l| l.num::<f32>("ang")).map(|a| a / 60_000.);
            FillLook::Gradient { from: from.1, to: to.1, angle: said.unwrap_or_else(|| (b.1 - a.1).atan2(b.0 - a.0).to_degrees()).rem_euclid(360.), radial: false }
        }
        Some(Paint::Radial { stops, .. } | Paint::Rectangular { stops, .. }) => match (stops.first(), stops.last()) {
            (Some(from), Some(to)) => FillLook::Gradient { from: from.1, to: to.1, angle: 0., radial: true },
            _ => FillLook::Other,
        },
        Some(Paint::Image { .. }) => FillLook::Picture,
    }
}
