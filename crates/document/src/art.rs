//! Drawing shapes that need more than a flat rectangle, ellipse or preset outline: custom
//! geometry, adjust values, turns, flips, gradients, dashes, arrowheads and see-through colours.
use crate::Drawing;
use ooxml::theme::{Color, Theme};
use ooxml::xml::Node;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Art {
    /// `a:prstGeom` or `a:custGeom`.
    pub geometry: Arc<Node>,
    /// Degrees, clockwise.
    pub rotation: f32,
    pub flip: (bool, bool),
    pub fill: Option<Fill>,
    pub line: Option<Line>,
    pub inside: Option<Box<Drawing>>,
}
#[derive(Clone, Debug)]
pub enum Fill {
    Solid(Color, f32),
    /// Position, colour and opacity; degrees as in DrawingML (0 to the right, 90 downwards).
    Gradient { stops: Vec<(f32, Color, f32)>, angle: f32, radial: bool },
    Picture(Arc<Vec<u8>>),
}
#[derive(Clone, Debug)]
pub struct Line {
    pub thickness: f32,
    pub color: Color,
    pub alpha: f32,
    pub dash: Dash,
    /// At the start and at the end.
    pub heads: [Option<Head>; 2],
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dash {
    Solid,
    Points,
    Dashed,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeadShape {
    Triangle,
    Stealth,
    Diamond,
    Oval,
}
/// Length and width in line thicknesses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub shape: HeadShape,
    pub length: f32,
    pub width: f32,
}

fn on(x: Option<&Node>, k: &str) -> bool {
    x.is_some_and(|x| matches!(x.attr(k), Some("1" | "true")))
}
fn has(n: &Node, k: &str) -> bool {
    n.child(k).is_some()
}

/// Does the shape need `Art`? A plain one keeps the simple drawing.
pub(crate) fn needed(sp: &Node, theme: &Theme) -> bool {
    let xf = sp.child("xfrm");
    let line = sp.child("prstGeom").and_then(|g| g.attr("prst")).is_some_and(|p| p == "line" || p.contains("Connector"));
    let turned = xf.and_then(|x| x.num::<f32>("rot")).is_some_and(|r| r != 0.);
    let flipped = !line && (on(xf, "flipH") || on(xf, "flipV"));
    let adjusted = sp.path(&["prstGeom", "avLst"]).is_some_and(|a| !a.children.is_empty());
    let clear = |f: Option<&Node>| f.and_then(|f| f.child("solidFill")).and_then(|f| theme.color_alpha(f, None)).is_some_and(|c| c.1 < 1.);
    let ln = sp.child("ln");
    let dashed = ln.is_some_and(|l| l.child("prstDash").is_some_and(|d| d.attr("val") != Some("solid")) || ["headEnd", "tailEnd"].iter().any(|k| l.child(k).is_some_and(|e| e.attr("type").is_some_and(|t| t != "none"))));
    // Only connectors that are drawn with corners or curves.
    let routed = line && sp.child("prstGeom").and_then(|g| g.attr("prst")).is_some_and(|p| !matches!(p, "line" | "straightConnector1"));
    has(sp, "custGeom") || turned || flipped || adjusted || clear(Some(sp)) || clear(ln) || dashed || routed || has(sp, "gradFill") || has(sp, "blipFill")
}

pub(crate) fn fill(sp: &Node, theme: &Theme, style: Option<Color>, picture: impl FnOnce(&str) -> Option<Arc<Vec<u8>>>) -> Option<Fill> {
    if has(sp, "noFill") {
        return None;
    }
    if let Some(g) = sp.child("gradFill") {
        let mut stops: Vec<_> = g.child("gsLst")?.children.iter().take(100).filter_map(|s| {
            let (c, a) = theme.color_alpha(s, None)?;
            Some(((s.num::<f32>("pos").filter(|p| p.is_finite()).unwrap_or(0.) / 100_000.).clamp(0., 1.), c, a as f32))
        }).collect();
        stops.sort_by(|a, b| a.0.total_cmp(&b.0));
        if stops.is_empty() {
            return None;
        }
        let angle = g.child("lin").and_then(|l| l.num::<f32>("ang")).filter(|a| a.is_finite()).unwrap_or(0.) / 60_000.;
        return Some(Fill::Gradient { stops, angle, radial: has(g, "path") });
    }
    if let Some(d) = sp.path(&["blipFill", "blip"]).and_then(|b| b.rel("embed")).and_then(picture) {
        return Some(Fill::Picture(d));
    }
    // A pattern is seen as its background.
    if let Some(c) = sp.path(&["pattFill", "bgClr"]).and_then(|c| theme.color_alpha(c, None)) {
        return Some(Fill::Solid(c.0, c.1 as f32));
    }
    sp.child("solidFill").and_then(|f| theme.color_alpha(f, None)).map(|(c, a)| Fill::Solid(c, a as f32)).or(style.map(|c| Fill::Solid(c, 1.)))
}

pub(crate) fn line(ln: Option<&Node>, theme: &Theme, thickness: f32, color: Option<Color>) -> Option<Line> {
    let (color, alpha) = ln.and_then(|l| l.child("solidFill")).and_then(|f| theme.color_alpha(f, None)).or(color.map(|c| (c, 1.)))?;
    let dash = match ln.and_then(|l| l.child("prstDash")).and_then(|d| d.attr("val")) {
        None | Some("solid") => Dash::Solid,
        Some("dot" | "sysDot") => Dash::Points,
        _ => Dash::Dashed,
    };
    let head = |k: &str| {
        let e = ln?.child(k)?;
        let shape = match e.attr("type")? {
            "none" => return None,
            "oval" => HeadShape::Oval,
            "diamond" => HeadShape::Diamond,
            "stealth" => HeadShape::Stealth,
            _ => HeadShape::Triangle,
        };
        let size = |k: &str| match e.attr(k) {
            Some("sm") => 2.,
            Some("lg") => 5.,
            _ => 3.,
        };
        Some(Head { shape, length: size("len"), width: size("w") })
    };
    Some(Line { thickness, color, alpha: alpha as f32, dash, heads: [head("headEnd"), head("tailEnd")] })
}

/// `inside` is what the shape carries.
pub(crate) fn art(sp: &Node, fill: Option<Fill>, line: Option<Line>, inside: Option<Box<Drawing>>) -> Art {
    let xf = sp.child("xfrm");
    let geometry = sp.child("custGeom").or_else(|| sp.child("prstGeom")).cloned().unwrap_or_default();
    let rotation = xf.and_then(|x| x.num::<f32>("rot")).filter(|r| r.is_finite()).unwrap_or(0.) / 60_000.;
    Art { geometry: Arc::new(geometry), rotation: rotation % 360., flip: (on(xf, "flipH"), on(xf, "flipV")), fill, line, inside }
}

/// Margins of the text, with the part of the shape where it does not fit.
pub(crate) fn text_margin(shape: &str, mut m: [f32; 4], sp: &Node) -> [f32; 4] {
    let ext = sp.path(&["xfrm", "ext"]);
    let size = |k: &str| ext.and_then(|e| e.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 5e7) / 12_700.;
    let (w, h) = (size("cx"), size("cy"));
    let [l, t, r, b] = if has(sp, "custGeom") { [0.; 4] } else { ooxml::shapes::text_area(shape) };
    for (m, more) in m.iter_mut().zip([t * h, r * w, b * h, l * w]) {
        *m += more;
    }
    m
}
