//! The old drawings (VML), which DOCX files still have, as the shapes of DrawingML that stand for them:
//! their outline, their line and their fill. What they hold is read by whom asks for it.
use crate::shapes::{is_line, preset};
use crate::xml::{escape, Node};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

/// Points of an outline, and of all those that are worked out from a type for the shapes that use it.
const MAX_POINTS: usize = 20_000;
const MAX_OF_TYPES: usize = 400_000;
const MAX_FORMULAS: usize = 256;
const MAX_TYPES: usize = 2000;

/// The types (`v:shapetype`) that shapes are made from, by their id.
#[derive(Clone, Debug)]
pub struct Types {
    known: Arc<HashMap<Box<str>, Arc<Node>>>,
    left: usize,
}
impl Default for Types {
    fn default() -> Types {
        Types { known: Default::default(), left: MAX_OF_TYPES }
    }
}
impl Types {
    /// Those that a drawing or a group brings, for it and for the ones after it.
    pub fn learn(&mut self, n: &Node) {
        for t in n.all_items("shapetype") {
            if let Some(id) = t.plain_attr("id").filter(|i| self.known.len() < MAX_TYPES && !self.known.contains_key(*i)) {
                Arc::make_mut(&mut self.known).insert(id.into(), Arc::new(t.clone()));
            }
        }
    }
    fn of(&self, shape: &Node) -> Option<Arc<Node>> {
        self.known.get(shape.plain_attr("type")?.trim_start_matches('#')).cloned()
    }
    /// The number that Office gives to the type of a shape, also if the type is not in the file.
    fn number(&self, shape: &Node, of: Option<&Node>) -> Option<u16> {
        let said = |n: &Node| n.attributes().find(|a| a.0.ends_with(":spt")).and_then(|a| a.1.trim().parse::<f32>().ok()).map(|v| v as u16);
        said(shape).or_else(|| of.and_then(said)).or_else(|| shape.plain_attr("type")?.rsplit_once("_t")?.1.parse().ok())
    }
}

/// One thing of a `style` attribute.
fn styled<'a>(shape: &'a Node, name: &str) -> Option<&'a str> {
    styled_text(shape.plain_attr("style")?, name)
}
pub fn styled_text<'a>(style: &'a str, name: &str) -> Option<&'a str> {
    style.split(';').filter_map(|p| p.split_once(':')).find(|p| p.0.trim() == name).map(|p| p.1.trim())
}
fn numeric(v: &str) -> (Option<f64>, &str) {
    let v = v.trim();
    let end = v.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || (*c == '-' || *c == '+') && *i == 0)).map_or(v.len(), |x| x.0);
    (v[..end].parse::<f64>().ok().filter(|x| x.is_finite()), v[end..].trim())
}
/// A length in points; without a unit, `bare` of them.
fn length(v: &str, bare: f64) -> Option<f64> {
    let (x, unit) = numeric(v);
    let k = match unit {
        "" => bare,
        "pt" => 1.,
        "in" => 72.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "pc" | "pi" => 12.,
        "px" => 0.75,
        "emu" => 1. / 12_700.,
        _ => return None,
    };
    Some((x? * k).clamp(-4000., 4000.))
}
/// `.5`, `50%` or `32768f` (in 65536ths).
pub fn fraction(v: &str) -> Option<f64> {
    let (x, unit) = numeric(v);
    Some(match unit {
        "%" => x? / 100.,
        "f" | "fd" => x? / 65_536.,
        _ => x?,
    })
}
/// Degrees, or 65536ths of them (`fd`).
fn degrees(v: &str) -> Option<f64> {
    let (x, unit) = numeric(v);
    Some((if unit.starts_with("fd") { x? / 65_536. } else { x? }).rem_euclid(360.))
}
fn no(v: Option<&str>) -> bool {
    matches!(v, Some("f" | "false" | "0" | "no"))
}

/// A colour: `#rgb`, `#rrggbb` or a name, with what may go after it (`#4472c4 [3204]`).
pub fn color(v: &str) -> Option<u32> {
    let c = v.split_whitespace().next()?;
    if let Some(h) = c.strip_prefix('#') {
        if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(h, 16).ok()?;
        return match h.len() {
            6 => Some(v),
            3 => Some((v >> 8 & 0xF) * 0x11_0000 | (v >> 4 & 0xF) * 0x1100 | (v & 0xF) * 0x11),
            _ => None,
        };
    }
    Some(match c.to_ascii_lowercase().as_str() {
        "black" | "windowtext" | "menutext" | "captiontext" | "btntext" | "buttontext" => 0,
        "white" | "window" | "highlighttext" => 0xFFFFFF,
        "gray" | "grey" | "graytext" | "buttonshadow" | "threedshadow" => 0x808080,
        "silver" => 0xC0C0C0,
        "red" => 0xFF0000,
        "green" => 0x008000,
        "lime" => 0x00FF00,
        "blue" => 0x0000FF,
        "navy" => 0x000080,
        "yellow" => 0xFFFF00,
        "maroon" => 0x800000,
        "olive" => 0x808000,
        "purple" => 0x800080,
        "fuchsia" | "magenta" => 0xFF00FF,
        "teal" => 0x008080,
        "aqua" | "cyan" => 0x00FFFF,
        "orange" => 0xFFA500,
        "infobackground" => 0xFFFFE1,
        "buttonface" | "threedface" | "menu" => 0xF0F0F0,
        _ => return None,
    })
}
/// The second colour of a gradient, which may be the first one made darker or lighter.
fn second_color(v: Option<&str>, first: u32) -> u32 {
    let Some(v) = v else { return 0xFFFFFF };
    let Some(rest) = v.trim().strip_prefix("fill") else { return color(v).unwrap_or(0xFFFFFF) };
    let Some((how, k)) = rest.trim().split_once('(') else { return first };
    let k = k.trim_end_matches(')').trim().parse::<u32>().unwrap_or(255).min(255);
    let part = |s: u32| {
        let c = first >> s & 0xFF;
        (if how.trim() == "lighten" { 255 - (255 - c) * k / 255 } else { c * k / 255 }) << s
    };
    part(16) | part(8) | part(0)
}

/// Where a line, a polyline or a curve is, by its own points: left, top, width and height. In points,
/// or in the units of its group. The other shapes say it in their style.
pub fn own_box(s: &Node, grouped: bool) -> Option<[f64; 4]> {
    let p = own_points(s, if grouped { 1. } else { 0.75 })?;
    let far = |f: &dyn Fn(&(f64, f64)) -> f64| p.iter().map(f).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
    let ((x0, x1), (y0, y1)) = (far(&|p| p.0), far(&|p| p.1));
    Some([x0, y0, x1 - x0, y1 - y0])
}
fn own_points(s: &Node, bare: f64) -> Option<Vec<(f64, f64)>> {
    let one = |k: &str, d: (f64, f64)| s.plain_attr(k).map_or(d, |v| {
        let mut v = v.split(',').map(|x| length(x, bare).unwrap_or(0.));
        (v.next().unwrap_or(0.), v.next().unwrap_or(0.))
    });
    Some(match &*s.name {
        "line" => vec![one("from", (0., 0.)), one("to", (10. * bare, 10. * bare))],
        "curve" => vec![one("from", (0., 0.)), one("control1", (10. * bare, 10. * bare)), one("control2", (20. * bare, 0.)), one("to", (30. * bare, 20. * bare))],
        "polyline" => {
            let v: Vec<f64> = s.plain_attr("points")?.split([',', ' ', '\n', '\t', '\r']).filter(|x| !x.is_empty()).take(2 * MAX_POINTS).map(|x| length(x, bare).unwrap_or(0.)).collect();
            let v: Vec<_> = v.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect();
            if v.len() < 2 {
                return None;
            }
            v
        }
        _ => return None,
    })
}

/// Whether it has a line and no inside.
pub fn is_open(s: &Node, types: &Types) -> bool {
    matches!(&*s.name, "line" | "curve") || s.is("shape") && types.number(s, types.of(s).as_deref()).is_some_and(|n| is_line(preset(n)))
}

/// Its outline, fill and line as the inside of a `spPr`, for a box of `size` points.
pub fn properties(s: &Node, types: &mut Types, size: (f64, f64)) -> String {
    let own = types.of(s);
    let of = own.as_deref();
    let number = types.number(s, of);
    let said = |k: &str| s.plain_attr(k).or_else(|| of.and_then(|t| t.plain_attr(k)));
    let (mut flip, turn) = {
        let f = styled(s, "flip").unwrap_or("");
        ((f.contains('x'), f.contains('y')), styled(s, "rotation").and_then(degrees).unwrap_or(0.))
    };
    let mut path = Path::default();
    let mut geometry = String::new();
    match &*s.name {
        "line" => {
            let p = own_points(s, 0.75).unwrap_or_default();
            if let [a, b, ..] = p[..] {
                flip = (flip.0 != (b.0 < a.0), flip.1 != (b.1 < a.1));
            }
            geometry = "<a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom>".into();
        }
        "polyline" | "curve" => {
            if let (Some(p), Some([x, y, w, h])) = (own_points(s, 0.75), own_box(s, false)) {
                let at = |k: usize| (p[k].0 - x, p[k].1 - y);
                path.go(at(0));
                if s.is("curve") {
                    path.bend([at(1), at(2), at(3)]);
                } else {
                    (1..p.len()).for_each(|k| path.line(at(k)));
                    if p.first() == p.last() {
                        path.close();
                    }
                }
                geometry = path.write(w, h);
            }
        }
        "rect" | "image" => geometry = "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>".into(),
        "oval" => geometry = "<a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom>".into(),
        "roundrect" => {
            let k = s.plain_attr("arcsize").and_then(fraction).unwrap_or(0.2).clamp(0., 0.5);
            geometry = format!("<a:prstGeom prst=\"roundRect\"><a:avLst><a:gd name=\"adj\" fmla=\"val {}\"/></a:avLst></a:prstGeom>", (k * 1e5).round());
        }
        "arc" => {
            // From the top here, and from the right there.
            let a = |k: &str, d: f64| ((s.plain_attr(k).and_then(degrees).unwrap_or(d) + 270.) % 360. * 60_000.).round();
            geometry = format!("<a:prstGeom prst=\"arc\"><a:avLst><a:gd name=\"adj1\" fmla=\"val {}\"/><a:gd name=\"adj2\" fmla=\"val {}\"/></a:avLst></a:prstGeom>", a("startangle", 0.), a("endangle", 90.));
        }
        _ => {
            let own_path = s.plain_attr("path").or_else(|| s.child("path")?.plain_attr("v"));
            let usual = number.map(preset).filter(|p| *p != "rect" || matches!(number, Some(1 | 75 | 202)));
            // Without anything moved from its place, the one that everybody knows.
            let moved = s.plain_attr("adj").is_some_and(|a| of.and_then(|t| t.plain_attr("adj")) != Some(a));
            let text = own_path.or_else(|| of.filter(|_| types.left > 0 && (usual.is_none() || moved)).and_then(|t| t.plain_attr("path")));
            if let Some(text) = text {
                let pair = |k: &str, d: (f64, f64)| said(k).map_or(d, |v| {
                    let mut v = v.split(',').map(|x| numeric(x).0.unwrap_or(0.));
                    (v.next().unwrap_or(d.0), v.next().unwrap_or(d.1))
                });
                let (w, h) = pair("coordsize", (1000., 1000.));
                let (w, h) = (if w > 0. { w } else { 1000. }, if h > 0. { h } else { 1000. });
                let origin = pair("coordorigin", (0., 0.));
                let adjust: Vec<f64> = said("adj").unwrap_or("").split(',').take(16).map(|x| x.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.)).collect();
                let usual_adjust: Vec<f64> = of.and_then(|t| t.plain_attr("adj")).unwrap_or("").split(',').take(16).map(|x| x.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.)).collect();
                // One that is left out is that of the type.
                let written: Vec<bool> = said("adj").unwrap_or("").split(',').take(16).map(|x| !x.trim().is_empty()).collect();
                let adjust: Vec<f64> = (0..adjust.len().max(usual_adjust.len())).map(|k| if written.get(k) == Some(&true) { adjust[k] } else { usual_adjust.get(k).copied().unwrap_or(0.) }).collect();
                let formulas = s.child("formulas").or_else(|| of?.child("formulas"));
                let values = worked_out(formulas, &adjust, (w, h), size);
                path.origin = origin;
                path.trace(text, &values, &adjust);
                if own_path.is_none() {
                    types.left = types.left.saturating_sub(path.points + text.len() / 4 + 1);
                }
                geometry = path.write(w, h);
            }
            if geometry.is_empty() {
                geometry = format!("<a:prstGeom prst=\"{}\"><a:avLst/></a:prstGeom>", usual.unwrap_or("rect"));
            }
        }
    }
    let mut o = String::from("<a:xfrm");
    if turn != 0. {
        let _ = write!(o, " rot=\"{}\"", (turn * 60_000.).round());
    }
    for (k, on) in [("flipH", flip.0), ("flipV", flip.1)] {
        if on {
            let _ = write!(o, " {k}=\"1\"");
        }
    }
    let _ = write!(o, "><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>{geometry}", (size.0 * 12_700.).round(), (size.1 * 12_700.).round());
    // The frame of a picture has nothing of its own, also if its type is not there to say it.
    let frame = number == Some(75) && of.is_none();
    let open = is_open(s, types) || frame && filled(s).is_none();
    fill(s, of, open, &mut o);
    stroke(s, of, frame, &mut o);
    o
}
fn painted(c: u32, alpha: f64) -> String {
    if alpha < 0.999 { format!("<a:srgbClr val=\"{c:06X}\"><a:alpha val=\"{}\"/></a:srgbClr>", (alpha.clamp(0., 1.) * 1e5) as u32) } else { format!("<a:srgbClr val=\"{c:06X}\"/>") }
}
/// What a shape or a type says of its fill, and of its line.
fn filled(n: &Node) -> Option<&str> {
    let own = n.plain_attr("filled");
    n.child("path").and_then(|p| p.plain_attr("fillok")).filter(|v| no(Some(v))).or(own)
}
fn stroked(n: &Node) -> Option<&str> {
    n.plain_attr("stroked")
}
fn fill(s: &Node, of: Option<&Node>, open: bool, o: &mut String) {
    let own = s.child("fill").or_else(|| of?.child("fill"));
    let has = !open && !no(own.and_then(|f| f.plain_attr("on"))) && !no(filled(s).or_else(|| of.and_then(filled)));
    if !has {
        *o += "<a:noFill/>";
        return;
    }
    let first = own.and_then(|f| f.plain_attr("color")).or_else(|| s.plain_attr("fillcolor")).or_else(|| of?.plain_attr("fillcolor")).and_then(color).unwrap_or(0xFFFFFF);
    let part = |k: &str| own.and_then(|f| f.attributes().find(|a| a.0 == k || a.0.ends_with(&format!(":{k}"))).map(|a| a.1));
    let alpha = part("opacity").and_then(fraction).unwrap_or(1.);
    match part("type") {
        Some(kind @ ("gradient" | "gradientRadial" | "gradientradial")) => {
            let second = second_color(part("color2"), first);
            let alpha2 = part("opacity2").and_then(fraction).unwrap_or(1.);
            let focus = part("focus").and_then(fraction).unwrap_or(0.).clamp(-1., 1.);
            let angle = part("angle").map_or(0., |v| numeric(v).0.unwrap_or(0.));
            let (a, b) = ((first, alpha), (second, alpha2));
            let radial = kind != "gradient";
            let mut stops = vec![(0., a), (1., b)];
            let mut reverse = false;
            if radial {
                reverse = focus.abs() < 1.;
            } else if focus.abs() >= 1. {
                reverse = focus > 0.;
            } else if focus != 0. {
                let (a, b) = if focus > 0. { (b, a) } else { (a, b) };
                stops = vec![(0., a), (focus.abs(), b), (1., a)];
            }
            // With a negative angle, it starts from the other side.
            if reverse != (!radial && angle < 0.) {
                stops = stops.iter().rev().map(|s| (1. - s.0, s.1)).collect();
            }
            *o += "<a:gradFill rotWithShape=\"1\"><a:gsLst>";
            for (t, (c, a)) in stops {
                let _ = write!(o, "<a:gs pos=\"{}\">{}</a:gs>", (t * 1e5) as u32, painted(c, a));
            }
            *o += "</a:gsLst>";
            if radial {
                *o += "<a:path path=\"rect\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path>";
            } else {
                let _ = write!(o, "<a:lin ang=\"{}\" scaled=\"0\"/>", ((270. - angle).rem_euclid(360.) * 60_000.) as u32);
            }
            *o += "</a:gradFill>";
        }
        Some(kind @ ("frame" | "tile")) if own.and_then(|f| f.rel("id")).is_some() => {
            let id = own.and_then(|f| f.rel("id")).unwrap_or("");
            let how = if kind == "tile" { "<a:tile/>" } else { "<a:stretch><a:fillRect/></a:stretch>" };
            let _ = write!(o, "<a:blipFill><a:blip r:embed=\"{}\"/>{how}</a:blipFill>", escape(id));
        }
        _ => {
            let _ = write!(o, "<a:solidFill>{}</a:solidFill>", painted(first, alpha));
        }
    }
}
fn stroke(s: &Node, of: Option<&Node>, frame: bool, o: &mut String) {
    let own = s.child("stroke").or_else(|| of?.child("stroke"));
    let part = |k: &str| s.child("stroke").and_then(|x| x.plain_attr(k)).or_else(|| of?.child("stroke")?.plain_attr(k));
    if frame && stroked(s).is_none() || no(own.and_then(|f| f.plain_attr("on"))) || no(stroked(s).or_else(|| of.and_then(stroked))) {
        *o += "<a:ln><a:noFill/></a:ln>";
        return;
    }
    let of_shape = |k: &str| s.plain_attr(k).or_else(|| of?.plain_attr(k));
    let c = part("color").or_else(|| of_shape("strokecolor")).and_then(color).unwrap_or(0);
    let w = part("weight").or_else(|| of_shape("strokeweight")).and_then(|v| length(v, 1.)).unwrap_or(0.75).clamp(0., 200.);
    let alpha = part("opacity").and_then(fraction).unwrap_or(1.);
    let _ = write!(o, "<a:ln w=\"{}\"><a:solidFill>{}</a:solidFill>", (w * 12_700.).round(), painted(c, alpha));
    let dash = match part("dashstyle").unwrap_or("").to_ascii_lowercase().as_str() {
        "shortdash" | "3 1" => "sysDash",
        "shortdot" | "1 1" => "sysDot",
        "shortdashdot" | "3 1 1 1" => "sysDashDot",
        "shortdashdotdot" | "3 1 1 1 1 1" => "sysDashDotDot",
        "dot" | "1 3" | "1 2" => "dot",
        "dash" | "4 3" => "dash",
        "longdash" | "8 3" => "lgDash",
        "dashdot" | "4 3 1 3" => "dashDot",
        "longdashdot" | "8 3 1 3" => "lgDashDot",
        "longdashdotdot" | "8 3 1 3 1 3" => "lgDashDotDot",
        "" | "solid" => "",
        _ => "dash",
    };
    if !dash.is_empty() {
        let _ = write!(o, "<a:prstDash val=\"{dash}\"/>");
    }
    *o += match part("joinstyle") {
        Some("round") => "<a:round/>",
        Some("bevel") => "<a:bevel/>",
        _ => "<a:miter lim=\"800000\"/>",
    };
    for (name, at) in [("headEnd", "startarrow"), ("tailEnd", "endarrow")] {
        let kind = match part(at) {
            Some("block") => "triangle",
            Some("classic") => "stealth",
            Some("open") => "arrow",
            Some("oval") => "oval",
            Some("diamond") => "diamond",
            _ => continue,
        };
        let size = |k: &str| match part(&format!("{at}{k}")) {
            Some("narrow" | "short") => "sm",
            Some("wide" | "long") => "lg",
            _ => "med",
        };
        let _ = write!(o, "<a:{name} type=\"{kind}\" w=\"{}\" len=\"{}\"/>", size("width"), size("length"));
    }
    *o += "</a:ln>";
}

/// The value of each formula, which may ask for those before it.
fn worked_out(f: Option<&Node>, adjust: &[f64], (w, h): (f64, f64), size: (f64, f64)) -> Vec<f64> {
    let mut v: Vec<f64> = vec![];
    for x in f.into_iter().flat_map(|f| f.all_items("f")).take(MAX_FORMULAS) {
        let mut parts = x.plain_attr("eqn").unwrap_or("").split_whitespace();
        let op = parts.next().unwrap_or("");
        let mut arg = || value(parts.next().unwrap_or("0"), &v, adjust, (w, h), size);
        let (a, b, c) = (arg(), arg(), arg());
        let over = |x: f64, y: f64| if y == 0. { 0. } else { x / y };
        let angle = |x: f64| (x / 65_536.).to_radians();
        let r = match op {
            "val" => a,
            "sum" => a + b - c,
            "product" => over(a * b, c),
            "mid" => (a + b) / 2.,
            "abs" => a.abs(),
            "min" => a.min(b),
            "max" => a.max(b),
            "if" => if a > 0. { b } else { c },
            "sqrt" => a.max(0.).sqrt(),
            "mod" => (a * a + b * b + c * c).sqrt(),
            "sin" => a * angle(b).sin(),
            "cos" => a * angle(b).cos(),
            "tan" => a * angle(b).tan(),
            "atan2" => b.atan2(a).to_degrees() * 65_536.,
            "sinatan2" => a * c.atan2(b).sin(),
            "cosatan2" => a * c.atan2(b).cos(),
            "sumangle" => a + b * 65_536. - c * 65_536.,
            "ellipse" => c * (1. - over(a, b).powi(2)).max(0.).sqrt(),
            _ => 0.,
        };
        v.push(if r.is_finite() { r.clamp(-1e12, 1e12) } else { 0. });
    }
    v
}
fn value(s: &str, formulas: &[f64], adjust: &[f64], (w, h): (f64, f64), size: (f64, f64)) -> f64 {
    let at = |v: &[f64], k: &str| k.parse::<usize>().ok().and_then(|k| v.get(k)).copied().unwrap_or(0.);
    if let Some(k) = s.strip_prefix('@') {
        return at(formulas, k);
    }
    if let Some(k) = s.strip_prefix('#') {
        return at(adjust, k);
    }
    match s {
        "width" => w,
        "height" => h,
        "xcenter" => w / 2.,
        "ycenter" => h / 2.,
        "pixelWidth" => size.0 / 0.75,
        "pixelHeight" => size.1 / 0.75,
        "emuWidth" => size.0 * 12_700.,
        "emuHeight" => size.1 * 12_700.,
        "emuWidth2" => size.0 * 6350.,
        "emuHeight2" => size.1 * 6350.,
        "lineDrawn" | "pixelLineWidth" => 1.,
        _ => s.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.),
    }
}

type Point = (f64, f64);
/// An outline as it is traced: each stretch has its own points, and may have no fill or no line.
#[derive(Default)]
struct Path {
    origin: Point,
    /// The commands of each stretch, and whether it is filled and has a line.
    parts: Vec<(String, bool, bool)>,
    now: String,
    unfilled: bool,
    unlined: bool,
    at: Point,
    begin: Point,
    open: bool,
    points: usize,
}
impl Path {
    fn pt(&mut self, p: Point) {
        self.points += 1;
        let v = |v: f64| if v.is_finite() { v.clamp(-2e9, 2e9).round() } else { 0. };
        // Finer than the units, which may be few.
        let _ = write!(self.now, "<a:pt x=\"{}\" y=\"{}\"/>", v((p.0 - self.origin.0) * FINE), v((p.1 - self.origin.1) * FINE));
        self.at = p;
    }
    fn go(&mut self, p: Point) {
        self.now += "<a:moveTo>";
        self.pt(p);
        self.now += "</a:moveTo>";
        (self.begin, self.open) = (p, true);
    }
    /// After closing, what follows begins where the last one did.
    fn begun(&mut self) {
        if !self.open {
            self.go(self.at);
        }
    }
    fn line(&mut self, p: Point) {
        self.begun();
        self.now += "<a:lnTo>";
        self.pt(p);
        self.now += "</a:lnTo>";
    }
    fn bend(&mut self, p: [Point; 3]) {
        self.begun();
        self.now += "<a:cubicBezTo>";
        p.into_iter().for_each(|p| self.pt(p));
        self.now += "</a:cubicBezTo>";
    }
    fn close(&mut self) {
        if self.open {
            self.now += "<a:close/>";
            (self.at, self.open) = (self.begin, false);
        }
    }
    /// The end of a stretch.
    fn end(&mut self) {
        if !self.now.is_empty() {
            self.parts.push((std::mem::take(&mut self.now), !self.unfilled, !self.unlined));
        }
        (self.unfilled, self.unlined, self.open) = (false, false, false);
    }
    /// An arc of an ellipse, from and to these angles (clockwise, in radians); `joined` with a line to
    /// where it begins.
    fn arc(&mut self, c: Point, r: Point, from: f64, sweep: f64, joined: bool) {
        let on = |a: f64| (c.0 + r.0 * a.cos(), c.1 + r.1 * a.sin());
        if joined && self.open { self.line(on(from)) } else { self.go(on(from)) }
        let sweep = sweep.clamp(-std::f64::consts::TAU, std::f64::consts::TAU);
        let n = (sweep.abs() / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().clamp(1., 4.);
        let step = sweep / n;
        let k = 4. / 3. * (step / 4.).tan();
        for i in 0..n as usize {
            let (a, b) = (from + step * i as f64, from + step * (i + 1) as f64);
            let ((x0, y0), (x1, y1)) = (on(a), on(b));
            self.bend([(x0 - k * r.0 * a.sin(), y0 + k * r.1 * a.cos()), (x1 + k * r.0 * b.sin(), y1 - k * r.1 * b.cos()), (x1, y1)]);
        }
    }
    /// Follows a `path` of VML.
    fn trace(&mut self, text: &str, formulas: &[f64], adjust: &[f64]) {
        let b = text.as_bytes();
        let mut i = 0;
        while i < b.len() && self.points < MAX_POINTS {
            let letter = |k: usize| b.get(k).copied().unwrap_or(0).to_ascii_lowercase();
            let c = letter(i);
            if !c.is_ascii_alphabetic() {
                i += 1;
                continue;
            }
            let two = [c, letter(i + 1)];
            let double = matches!(&two, b"nf" | b"ns" | b"ae" | b"al" | b"at" | b"ar" | b"wa" | b"wr" | b"qx" | b"qy" | b"qb") || c == b'h' && (b'a'..=b'i').contains(&two[1]);
            i += 1 + double as usize;
            let end = b[i..].iter().position(u8::is_ascii_alphabetic).map_or(b.len(), |k| i + k);
            // Commands and what they are given are ASCII; the rest means nothing.
            let v = arguments(text.get(i..end).unwrap_or(""), formulas, adjust);
            i = end;
            self.command(if double { &two[..] } else { &two[..1] }, &v);
        }
        self.end();
    }
    fn command(&mut self, c: &[u8], v: &[f64]) {
        let full = |s: &Self| s.points >= MAX_POINTS;
        let (pairs, eights) = (v.as_chunks::<2>().0, v.as_chunks::<8>().0);
        let from = |s: &Self, p: &[f64; 2]| (s.at.0 + p[0], s.at.1 + p[1]);
        match c {
            b"m" => self.go(pairs.first().map_or((0., 0.), |p| (p[0], p[1]))),
            b"t" => {
                let p = pairs.first().map_or(self.at, |p| from(self, p));
                self.go(p)
            }
            b"l" | b"r" => {
                for p in pairs {
                    if full(self) {
                        return;
                    }
                    let p = if c == b"l" { (p[0], p[1]) } else { from(self, p) };
                    self.line(p);
                }
            }
            b"c" | b"v" => {
                for p in v.as_chunks::<6>().0 {
                    if full(self) {
                        return;
                    }
                    let o = if c == b"v" { self.at } else { (0., 0.) };
                    self.bend([(o.0 + p[0], o.1 + p[1]), (o.0 + p[2], o.1 + p[3]), (o.0 + p[4], o.1 + p[5])]);
                }
            }
            b"x" => self.close(),
            b"e" => self.end(),
            b"nf" => self.unfilled = true,
            b"ns" => self.unlined = true,
            b"ae" | b"al" => {
                for p in v.as_chunks::<6>().0 {
                    if full(self) {
                        return;
                    }
                    let a = |v: f64| (v / 65_536. % 720.).to_radians();
                    self.arc((p[0], p[1]), (p[2], p[3]), a(p[4]), a(p[5]), c == b"al");
                }
            }
            b"at" | b"ar" | b"wa" | b"wr" => {
                for p in eights {
                    if full(self) {
                        return;
                    }
                    let (m, r) = (((p[0] + p[2]) / 2., (p[1] + p[3]) / 2.), ((p[2] - p[0]).abs() / 2., (p[3] - p[1]).abs() / 2.));
                    let side = |v: f64, r: f64| if r > 0. { v / r } else { 0. };
                    let a = |x: f64, y: f64| side(y - m.1, r.1).atan2(side(x - m.0, r.0));
                    let (from, to) = (a(p[4], p[5]), a(p[6], p[7]));
                    let around = (to - from).rem_euclid(std::f64::consts::TAU);
                    // The same place at both ends is all of it.
                    let around = if around < 1e-9 { std::f64::consts::TAU } else { around };
                    let clockwise = c[0] == b'w';
                    let sweep = if clockwise || around >= std::f64::consts::TAU { around } else { around - std::f64::consts::TAU };
                    self.arc(m, r, from, sweep, matches!(c, b"at" | b"wa"));
                }
            }
            b"qx" | b"qy" => {
                const K: f64 = 0.552_284_75;
                for (n, p) in pairs.iter().enumerate() {
                    if full(self) {
                        return;
                    }
                    let (a, b) = (self.at, (p[0], p[1]));
                    let flat = (c == b"qx") == (n % 2 == 0);
                    let mid = if flat { (b.0, a.1) } else { (a.0, b.1) };
                    let near = |a: Point| (a.0 + (mid.0 - a.0) * K, a.1 + (mid.1 - a.1) * K);
                    self.bend([near(a), near(b), b]);
                }
            }
            b"qb" => {
                // Between one control point and the next, the curve goes through the middle.
                for k in 0..pairs.len().saturating_sub(1) {
                    if full(self) {
                        return;
                    }
                    let (a, q, n) = (self.at, pairs[k], pairs[k + 1]);
                    let b = if k + 2 == pairs.len() { (n[0], n[1]) } else { ((q[0] + n[0]) / 2., (q[1] + n[1]) / 2.) };
                    let near = |a: Point| (a.0 + (q[0] - a.0) * 2. / 3., a.1 + (q[1] - a.1) * 2. / 3.);
                    self.bend([near(a), near(b), b]);
                }
            }
            _ => {}
        }
    }
    /// As a `custGeom` of a box of `w` × `h` of its units; nothing, if nothing was traced.
    fn write(mut self, w: f64, h: f64) -> String {
        self.end();
        if self.parts.is_empty() {
            return String::new();
        }
        let side = |v: f64| (v * FINE).round().clamp(0., 2e9);
        let mut o = String::from("<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst>");
        for (c, filled, lined) in &self.parts {
            let _ = write!(o, "<a:path w=\"{}\" h=\"{}\"{}{}>{c}</a:path>", side(w), side(h), if *filled { "" } else { " fill=\"none\"" }, if *lined { "" } else { " stroke=\"0\"" });
        }
        o + "</a:pathLst></a:custGeom>"
    }
}
/// How many parts each unit of an outline is written in.
const FINE: f64 = 100.;

/// The numbers after a command: one that is left out is zero, and a sign may begin the next.
fn arguments(s: &str, formulas: &[f64], adjust: &[f64]) -> Vec<f64> {
    let mut v = vec![];
    let mut add = |x: &str| v.push(value(x, formulas, adjust, (0., 0.), (0., 0.)));
    let mut begin = None;
    // Whether there must be a number before the next comma, and there has been one.
    let (mut wanted, mut comma) = (true, false);
    for (i, c) in s.char_indices() {
        let ends = c == ',' || c.is_whitespace() || matches!(c, '@' | '#' | '-');
        if ends {
            if let Some(b) = begin.take() {
                add(&s[b..i]);
                wanted = false;
            }
        }
        match c {
            ',' => {
                if wanted {
                    add("0");
                }
                (wanted, comma) = (true, true);
            }
            c if c.is_whitespace() => {}
            _ => begin = begin.or(Some(i)),
        }
    }
    match begin {
        Some(b) => add(&s[b..]),
        None if wanted && comma => add("0"),
        None => {}
    }
    v
}

#[cfg(test)]
#[path = "vml_tests.rs"]
mod tests;
