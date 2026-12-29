//! Drawing shapes that need more than a flat rectangle, ellipse or preset outline: custom
//! geometry, adjust values, turns, flips, gradients, dashes, arrowheads and see-through colours.
use ooxml::light_sort::LightSort as _;
use crate::Drawing;
use ooxml::shapes::LineJoin;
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
    /// A picture inside is what fills the shape.
    pub inside: Option<Box<Drawing>>,
    /// The text is bent (WordArt): then `fill` and `line` are those of its letters.
    pub warp: Option<Arc<Warp>>,
    pub letters: Letters,
    pub effects: Option<Arc<Effects>>,
}
/// Its shadow, its glow and the others, as the file says them, and the colours they name.
#[derive(Clone, Debug)]
pub struct Effects {
    /// `a:effectLst`.
    pub list: Node,
    pub theme: Theme,
}
/// How the text of a shape is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Letters {
    /// Degrees over the centre of the shape, clockwise, as they are seen: with those of the shape.
    pub turn: f32,
    /// They stay level however the shape is turned (`upright`).
    pub level: bool,
    /// Their box is as wide as the shape is high.
    pub across: bool,
}
impl Letters {
    /// Of a shape turned `turn` degrees and mirrored, inside groups that are turned `around` degrees,
    /// which take all they have with them.
    pub(crate) fn of(body: Option<&Node>, turn: f32, flip: (bool, bool), around: f32) -> Letters {
        let quarter = |a: f32| (a.rem_euclid(180.) - 90.).abs() < 45.;
        let level = on(body, "upright");
        let more = body.and_then(|b| b.num::<f32>("rot")).filter(|r| r.is_finite()).unwrap_or(0.) / 60_000.;
        // Upside down, the letters are turned over; they are never seen in a mirror.
        let own = more + if flip.1 { 180. } else { 0. };
        let seen = if level { own - around } else { own + turn };
        Letters { turn: seen.rem_euclid(360.), level, across: quarter(more) != (level && quarter(turn + around)) }
    }
}
/// Text bent along a text warp preset of DrawingML.
#[derive(Clone, Debug, PartialEq)]
pub struct Warp {
    pub preset: String,
    pub adj: Vec<(String, f64)>,
    /// The lines of text, each in pieces with their letter.
    pub lines: Vec<Vec<Piece>>,
    /// 0 left, 0.5 centre, 1 right.
    pub align: f32,
    pub shadow: Option<Shadow>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub text: String,
    pub font: Arc<str>,
    pub size: f32,
    pub bold: bool,
    pub italic: bool,
}
/// Points it falls to the right and down, colour and opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub dx: f32,
    pub dy: f32,
    pub color: Color,
    pub alpha: f32,
}
#[derive(Clone)]
pub enum Fill {
    Solid(Color, f32),
    /// Position, colour and opacity; degrees as in DrawingML (0 to the right, 90 downwards).
    Gradient { stops: Vec<(f32, Color, f32)>, angle: f32, radial: bool },
    /// Out from a rectangle in the shape (left, top, right and bottom, as parts of it) or from the middle of it, in a circle.
    Rayed { stops: Vec<(f32, Color, f32)>, from: [f32; 4], square: bool },
    /// The name of a `pattFill` and its colours, in front and behind.
    Pattern(Arc<str>, Color, Color),
    /// And the fill it comes from, if it says more than to stretch it over the shape.
    Picture(Arc<Vec<u8>>, Option<Arc<Node>>),
}
impl std::fmt::Debug for Fill {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Fill::Solid(c, a) => write!(f, "Solid({c:?}, {a:?})"),
            Fill::Gradient { stops, angle, radial } => write!(f, "Gradient({stops:?}, {angle:?}, {radial})"),
            Fill::Rayed { stops, from, square } => write!(f, "Rayed({stops:?}, {from:?}, {square})"),
            Fill::Pattern(p, a, b) => write!(f, "Pattern({p}, {a:?}, {b:?})"),
            Fill::Picture(b, _) => write!(f, "Picture({:?})", crate::Bytes(b)),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Line {
    pub thickness: f32,
    pub color: Color,
    pub alpha: f32,
    /// By its DrawingML name, or the nearest one.
    pub dash: String,
    /// The dash and the gap that are of its own, in hundredths of its thickness.
    pub own_dash: Option<(u16, u16)>,
    pub join: LineJoin,
    pub cap: Cap,
    /// At the start and at the end.
    pub heads: [Option<Head>; 2],
}
/// How its ends, and those of its dashes, are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Cap {
    #[default]
    Flat,
    Round,
    Square,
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
pub(crate) fn needed(sp: &Node, theme: &Theme, styled: bool) -> bool {
    let xf = sp.child("xfrm");
    let line = sp.child("prstGeom").and_then(|g| g.attr("prst")).is_some_and(ooxml::shapes::is_line);
    let turned = xf.and_then(|x| x.num::<f32>("rot")).is_some_and(|r| r != 0.);
    let flipped = !line && (on(xf, "flipH") || on(xf, "flipV"));
    let adjusted = sp.path(&["prstGeom", "avLst"]).is_some_and(|a| !a.children.is_empty());
    let clear = |f: Option<&Node>| f.and_then(|f| f.child("solidFill")).and_then(|f| theme.color_alpha(f, None)).is_some_and(|c| c.1 < 1.);
    let ln = sp.child("ln");
    let dashed = ln.is_some_and(|l| ooxml::dash::of(l).is_some_and(|d| d != "solid") || ["headEnd", "tailEnd"].iter().any(|k| l.child(k).is_some_and(|e| e.attr("type").is_some_and(|t| t != "none"))));
    // Only connectors that are drawn with corners or curves.
    let routed = line && sp.child("prstGeom").and_then(|g| g.attr("prst")).is_some_and(|p| !matches!(p, "line" | "straightConnector1"));
    // Corners that are not pointed, where that can be seen; but text boxes are not only a drawing.
    let blunt = !line && ln.is_some_and(|l| l.num::<f32>("w").is_some_and(|w| w >= 19_050.) && !matches!(LineJoin::of_shape(ln, styled), LineJoin::Miter(_)));
    let blunt = blunt && sp.child("prstGeom").and_then(|g| g.attr("prst")).is_some_and(|p| !matches!(p, "rect" | "ellipse"));
    let shines = effects(sp).is_some();
    let capped = line && matches!(ln.and_then(|l| l.attr("cap")), Some("rnd" | "sq"));
    shines || capped || has(sp, "pattFill") || blunt || has(sp, "custGeom") || turned || flipped || adjusted || clear(Some(sp)) || clear(ln) || dashed || routed || has(sp, "gradFill") || has(sp, "blipFill")
}

/// Is a picture seen in another way than in its box and nothing else?
pub(crate) fn dressed(sp: &Node) -> bool {
    has(sp, "custGeom") || sp.child("prstGeom").and_then(|g| g.attr("prst")).is_some_and(|p| p != "rect") || effects(sp).is_some()
}
/// Its list of effects, if it says any.
fn effects(sp: &Node) -> Option<&Node> {
    sp.child("effectLst").filter(|l| l.children.iter().any(|e| matches!(&*e.name, "outerShdw" | "innerShdw" | "glow" | "softEdge" | "reflection")))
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
        stops.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        if stops.is_empty() {
            return None;
        }
        let angle = g.child("lin").and_then(|l| l.num::<f32>("ang")).filter(|a| a.is_finite()).unwrap_or(0.) / 60_000.;
        if let Some((p, r)) = g.child("path").and_then(|p| Some((p, p.child("fillToRect")?))) {
            let n = |k: &str| r.num::<f32>(k).filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 100_000.) / 100_000.;
            let (l, t) = (n("l"), n("t"));
            let from = [l, t, (1. - n("r")).max(l), (1. - n("b")).max(t)];
            let square = matches!(p.attr("path"), Some("rect" | "shape"));
            if square || ((from[0] + from[2]) / 2. - 0.5).abs() > 0.001 || ((from[1] + from[3]) / 2. - 0.5).abs() > 0.001 {
                return Some(Fill::Rayed { stops, from, square });
            }
        }
        return Some(Fill::Gradient { stops, angle, radial: has(g, "path") });
    }
    if let Some(d) = sp.path(&["blipFill", "blip"]).and_then(|b| b.rel("embed")).and_then(picture) {
        let f = sp.child("blipFill").filter(|f| {
            f.child("tile").is_some() || f.child("srcRect").is_some_and(|r| ["l", "t", "r", "b"].iter().any(|k| r.attr(k).is_some())) || f.path(&["stretch", "fillRect"]).is_some_and(|r| ["l", "t", "r", "b"].iter().any(|k| r.num::<f32>(k).is_some_and(|v| v != 0.))) || f.child("blip").is_some_and(|b| b.child("alphaModFix").is_some())
        });
        return Some(Fill::Picture(d, f.map(|f| Arc::new(f.clone()))));
    }
    // One that is not known is seen as its background.
    if let Some(c) = sp.path(&["pattFill", "bgClr"]).and_then(|c| theme.color_alpha(c, None)) {
        let p = sp.child("pattFill");
        if let (Some(name), Some(front)) = (p.and_then(|p| p.attr("prst")), p.and_then(|p| p.child("fgClr")).and_then(|c| theme.color_alpha(c, None))) {
            return Some(Fill::Pattern(name.into(), front.0, c.0));
        }
        return Some(Fill::Solid(c.0, c.1 as f32));
    }
    sp.child("solidFill").and_then(|f| theme.color_alpha(f, None)).map(|(c, a)| Fill::Solid(c, a as f32)).or(style.map(|c| Fill::Solid(c, 1.)))
}

pub(crate) fn line(ln: Option<&Node>, theme: &Theme, thickness: f32, color: Option<Color>, styled: bool) -> Option<Line> {
    let (color, alpha) = ln.and_then(|l| l.child("solidFill")).and_then(|f| theme.color_alpha(f, None)).or(color.map(|c| (c, 1.)))?;
    let dash = ln.and_then(ooxml::dash::of).unwrap_or("solid").to_string();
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
    let cap = match ln.and_then(|l| l.attr("cap")) {
        Some("rnd") => Cap::Round,
        Some("sq") => Cap::Square,
        _ => Cap::Flat,
    };
    Some(Line { thickness, color, alpha: alpha as f32, dash, own_dash: ln.and_then(ooxml::dash::own), cap, join: LineJoin::of_shape(ln, styled), heads: [head("headEnd"), head("tailEnd")] })
}

/// A shape that is not in a text, such as one over the cells of a sheet, from its `spPr`. `color`: that of its
/// fill and that of its line, if it does not say them; `picture`: the one it is filled with; `styled`, whether a style gives it its line.
pub fn alone(sp: &Node, theme: &Theme, color: (Option<Color>, Option<Color>), picture: Option<Arc<Vec<u8>>>, thickness: f32, styled: bool) -> Art {
    let line = line(sp.child("ln"), theme, thickness, color.1, styled);
    art(sp, theme, fill(sp, theme, color.0, |_| picture), line, None, Letters::default())
}

/// The degrees an `spPr` is turned, clockwise, and how it is mirrored.
pub(crate) fn placed(sp: Option<&Node>) -> (f32, (bool, bool)) {
    let xf = sp.and_then(|s| s.child("xfrm"));
    let turn = xf.and_then(|x| x.num::<f32>("rot")).filter(|r| r.is_finite()).unwrap_or(0.) / 60_000.;
    (turn % 360., (on(xf, "flipH"), on(xf, "flipV")))
}

/// The width and height that a box of `w` × `h` takes once turned these degrees over its centre.
pub fn turned_size(turn: f32, w: f32, h: f32) -> (f32, f32) {
    let turn = turn.rem_euclid(180.);
    // Not turned, exactly the same numbers.
    if turn == 0. || !turn.is_finite() {
        return (w, h);
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    (w * cos.abs() + h * sin, w * sin + h * cos.abs())
}

/// `inside` is what the shape carries.
pub(crate) fn art(sp: &Node, theme: &Theme, fill: Option<Fill>, line: Option<Line>, inside: Option<Box<Drawing>>, letters: Letters) -> Art {
    let geometry = sp.child("custGeom").or_else(|| sp.child("prstGeom")).cloned().unwrap_or_default();
    let (rotation, flip) = placed(Some(sp));
    Art { geometry: Arc::new(geometry), rotation, flip, fill, line, inside, warp: None, letters, effects: effects(sp).map(|l| Arc::new(Effects { list: l.clone(), theme: theme.clone() })) }
}

/// Most characters of a WordArt.
const MAX_CHARS: usize = 2000;

/// The text warp of a text box of Word (`wps:bodyPr`), with its text, and the paint of its
/// letters: from the `w:rPr` of the first run that says it.
pub(crate) fn warp(body: Option<&Node>, blocks: &[crate::Block], txbx: Option<&Node>, theme: &Theme) -> Option<(Warp, Option<Fill>, Option<Line>)> {
    let w = body?.child("prstTxWarp")?;
    let preset = w.attr("prst").filter(|p| *p != "textNoShape")?.to_string();
    let adj = w
        .child("avLst")
        .into_iter()
        .flat_map(|l| l.all_items("gd"))
        .take(8)
        .filter_map(|g| Some((g.attr("name")?.to_string(), g.attr("fmla")?.strip_prefix("val ")?.trim().parse::<f64>().ok().filter(|v| v.is_finite())?)))
        .collect();
    let mut lines = vec![];
    let mut align = 0.5;
    let mut left = MAX_CHARS;
    for b in blocks.iter().take(64) {
        let crate::Block::Paragraph(p) = b else { continue };
        if lines.is_empty() {
            align = match p.prop.align {
                crate::Align::Left => 0.,
                crate::Align::Right => 1.,
                _ => 0.5,
            };
        }
        let mut line = vec![];
        for r in &p.chunks {
            let text = match &r.content {
                crate::RunContent::Text(t) => t.as_str(),
                crate::RunContent::Tab => " ",
                _ => continue,
            };
            let text: String = text.chars().filter(|c| !c.is_control()).take(left).collect();
            left -= text.chars().count();
            let c = &r.prop;
            line.push(Piece { text, font: c.font.clone(), size: c.size, bold: c.bold, italic: c.italic });
        }
        lines.push(line);
    }
    let rpr = txbx.into_iter().flat_map(|t| t.all_items("p")).flat_map(|p| p.all_items("r")).filter_map(|r| r.child("rPr")).find(|r| r.child("textFill").is_some() || r.child("color").is_some());
    let fill = match rpr.and_then(|r| r.child("textFill")) {
        Some(f) => self::fill(f, theme, None, |_| None),
        None => rpr.and_then(|r| r.child("color")).and_then(|c| c.attr("val")).and_then(|v| u32::from_str_radix(v, 16).ok()).map(|c| Fill::Solid(c, 1.)).or(Some(Fill::Solid(0, 1.))),
    };
    let outline = rpr.and_then(|r| r.child("textOutline"));
    let thickness = outline.and_then(|l| l.num::<f32>("w")).filter(|w| w.is_finite()).map_or(0.75, |w| (w / 12_700.).clamp(0.1, 20.));
    let line = outline.and_then(|l| self::line(Some(l), theme, thickness, None, false));
    let shadow = rpr.and_then(|r| r.child("shadow")).and_then(|d| {
        let (color, alpha) = theme.color_alpha(d, None)?;
        let n = |k: &str| d.num::<f32>(k).filter(|v| v.is_finite()).unwrap_or(0.);
        let (dist, dir) = ((n("dist") / 12_700.).clamp(0., 200.), (n("dir") / 60_000.).to_radians());
        Some(Shadow { dx: dist * dir.cos(), dy: dist * dir.sin(), color, alpha: alpha as f32 })
    });
    Some((Warp { preset, adj, lines, align, shadow }, fill, line))
}

/// Margins of the text, with the part of the shape where it does not fit.
pub(crate) fn text_margin(shape: &str, mut m: [f32; 4], sp: &Node, letters: Letters) -> [f32; 4] {
    let ext = sp.path(&["xfrm", "ext"]);
    let size = |k: &str| ext.and_then(|e| e.num::<f32>(k)).filter(|v| v.is_finite()).unwrap_or(0.).clamp(0., 5e7) / 12_700.;
    let (w, h) = (size("cx"), size("cy"));
    let [l, t, r, b] = if has(sp, "custGeom") { [0.; 4] } else { ooxml::shapes::text_area(shape) };
    let mut more = [t * h, r * w, b * h, l * w];
    let (turn, flip) = placed(Some(sp));
    if flip.0 {
        more.swap(1, 3);
    }
    if flip.1 {
        more.swap(0, 2);
    }
    // They are those of the shape: here, of its text, which may not be turned as it is.
    let quarters = ((letters.turn - turn) / 90.).round().rem_euclid(4.) as usize;
    more.rotate_left(quarters);
    for (m, more) in m.iter_mut().zip(more) {
        *m += more;
    }
    m
}

/// A shape or group of a group that is mirrored: it is as if it were mirrored itself.
pub(crate) fn mirrored(n: &Node, flip: (bool, bool)) -> Node {
    let mut n = n.clone();
    let xf = match &*n.name {
        "graphicFrame" => n.children.iter_mut().find(|c| c.is("xfrm")),
        _ => n.children.iter_mut().find(|c| c.is("spPr") || c.is("grpSpPr")).and_then(|p| p.children.iter_mut().find(|c| c.is("xfrm"))),
    };
    if let Some(xf) = xf {
        let (turn, own) = (xf.num::<f64>("rot").filter(|r| r.is_finite()).unwrap_or(0.), (on(Some(xf), "flipH"), on(Some(xf), "flipV")));
        let turn = if flip.0 != flip.1 { -turn } else { turn };
        let flips = |f: bool| if f { "1" } else { "0" };
        xf.set_attr("rot", &turn.to_string());
        xf.set_attr("flipH", flips(own.0 != flip.0));
        xf.set_attr("flipV", flips(own.1 != flip.1));
    }
    n
}
