//! Shapes over the cells: from `xdr:sp` and `xdr:cxnSp` to `draw:custom-shape` and `draw:line`,
//! and back.
use super::{color_hex, escaped, points, shape_letters, short};
use crate::slides::cell_fill;
use crate::slides::model::{dash_called, DashStyle, Rect, TextWarp, DASHES};
use crate::slides::read_odp::dash_of as dash_said;
use crate::slides::write_odp::{dash_def, dash_name};
use crate::slides::{equations as eq, fontwork, outlines};
use crate::slides::model::Align;
use equations::Equation;
use ooxml::math_run;
use ooxml::theme::{Color, Theme};
use ooxml::xml::Node;
use ooxml::word_art::Warp;
use std::collections::BTreeMap;
use std::fmt::Write;

const DML: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub const EMU: f64 = 12_700.;
/// The tip of the lines with an arrow.
pub const MARKER: &str = "<draw:marker draw:name=\"Arrow\" svg:viewBox=\"0 0 20 30\" svg:d=\"M10 0l-10 30h20z\"/>";

pub fn cm(pt: f64) -> String {
    format!("{}cm", short(pt / 72. * 2.54))
}
pub fn hex(c: Color) -> String {
    format!("#{:06x}", c & 0xFFFFFF)
}
pub fn yes(n: Option<&Node>, k: &str) -> bool {
    n.and_then(|n| n.attr(k)).is_some_and(|v| v == "1" || v == "true")
}

/// What says of an object that it is hidden, by what names it in the XLSX.
pub(super) fn veiled(names: Option<&Node>) -> &'static str {
    if names.and_then(|n| n.attr("hidden")).is_some_and(|v| matches!(v, "1" | "true")) { " drawooo:display=\"none\"" } else { "" }
}

/// Where a shape goes, in points from its cell or from the corner of the sheet.
pub struct Spot<'a> {
    pub at: (f64, f64),
    pub size: (f64, f64),
    /// Attributes with the cell where it ends.
    pub end: String,
    pub index: usize,
    /// With the lines that are glued to it.
    pub glued: &'a super::connectors::Glued,
    /// Those of its drawing, with where its links lead.
    pub rels: &'a ooxml::Relationships,
    /// The picture that fills it: where it is in the ODS, and its size.
    pub filling: Option<(String, Option<(i64, i64)>)>,
}

/// Whether a shape is a line with no bends, that may have no height or no width.
pub fn is_line(x: &Node) -> bool {
    matches!(x.path(&["spPr", "prstGeom"]).and_then(|g| g.attr("prst")), Some("line" | "straightConnector1"))
}
/// How wide the outline of a shape is, in points, if it has one.
pub fn outline(x: &Node, theme: &Theme) -> Option<f64> {
    let ln = x.path(&["spPr", "ln"]);
    let r = x.path(&["style", "lnRef"]);
    let some = if ln.is_some_and(|l| l.child("noFill").is_some()) { false } else { ln.is_some() || r.is_some_and(|r| r.attr("idx") != Some("0")) };
    some.then(|| ln.and_then(|l| l.num::<f64>("w")).map(|w| w / EMU).or_else(|| theme.line_width(r).map(f64::from)).filter(|w| w.is_finite()).unwrap_or(1.).clamp(0., 200.))
}
/// The dashes of an `a:ln`, if it has any.
fn dash_of(ln: &Node) -> Option<DashStyle> {
    Some(ooxml::dash::own(ln).map_or_else(|| ooxml::dash::of(ln).map_or(DashStyle::Solid, dash_called), |(a, b)| DashStyle::Own(a, b))).filter(|d| *d != DashStyle::Solid)
}
/// The shape in ODF, and the automatic styles it needs, whose names start with `sh` and its index.
/// `named`: the gradients and the dashes that it uses, by name, for the common styles.
pub fn odf(x: &Node, theme: &Theme, name: &str, p: &Spot, named: &mut BTreeMap<String, String>) -> (String, String) {
    let sp = x.child("spPr");
    let ln = sp.and_then(|s| s.child("ln"));
    let clear = |n: Option<&Node>| n.and_then(|s| s.child("solidFill")).and_then(|f| theme.color_alpha(f, None));
    let solid = |n: Option<&Node>| clear(n).map(|c| c.0);
    let none = |n: Option<&Node>| n.is_some_and(|s| s.child("noFill").is_some());
    let of_style = |k: &str| x.path(&["style", k]).filter(|r| r.attr("idx") != Some("0")).and_then(|f| theme.color_dml(f));
    let gradient = sp.and_then(|s| s.path(&["gradFill", "gsLst", "gs"])).and_then(|f| theme.color_dml(f));
    let line = x.is("cxnSp") || is_line(x);
    let fill = if none(sp) || line { None } else { solid(sp).or(gradient).or_else(|| of_style("fillRef")) };
    let border = if none(ln) { None } else { solid(ln).or_else(|| of_style("lnRef")).or((ln.is_some() || line).then_some(0)) };
    let width = ln.and_then(|l| l.num::<f64>("w")).map(|w| w / EMU).or_else(|| theme.line_width(x.path(&["style", "lnRef"])).map(f64::from)).unwrap_or(1.).clamp(0., 200.);
    let head = |k: &str| ln.and_then(|l| l.child(k)).and_then(|h| h.attr("type")).is_some_and(|t| t != "none");

    let id = p.index;
    let mut g = String::new();
    // The paint of a fontwork is that of its letters.
    let bent = x.path(&["txBody", "bodyPr"]).filter(|_| !line).and_then(|b| {
        let run = x.child("txBody").and_then(|t| t.find("rPr").or(t.find("endParaRPr")));
        let color = solid(run).or_else(|| of_style("fontRef")).unwrap_or(0);
        Warp::read(b, run, color, theme).filter(|w| render::fontwork::is_warp(&w.preset))
    });
    let (fill, border, width) = match &bent {
        Some(w) => (w.fill.map(|f| f.0), w.outline.map(|o| o.0), w.outline.map_or(1., |o| o.1 as f64 * 0.75)),
        None => (fill, border, width),
    };
    if let Some(s) = bent.as_ref().and_then(|w| w.shadow) {
        let _ = write!(g, " draw:shadow=\"visible\" draw:shadow-offset-x=\"{}\" draw:shadow-offset-y=\"{}\" draw:shadow-color=\"{}\" draw:shadow-opacity=\"{}%\"", cm(s.offset.0 as f64 * 0.75), cm(s.offset.1 as f64 * 0.75), hex(s.color), (s.alpha * 100.).round());
    }
    let (effects, kept) = super::effects::odf(x, theme);
    if bent.is_none() {
        g += &effects;
    }
    let seen = |c: Option<(Color, f64)>| c.map(|c| c.1).filter(|a| *a < 0.999 && bent.is_none()).map(|a| (a * 100.).round());
    match border {
        Some(c) => {
            let dash = ln.filter(|_| bent.is_none()).and_then(dash_of);
            let kind = dash.map_or_else(|| "solid".into(), |d| format!("dash\" draw:stroke-dash=\"{}", dash_name(d)));
            if let Some(d) = dash {
                named.insert(dash_name(d).into_owned(), dash_def(d));
            }
            if let Some(a) = seen(clear(ln)) {
                let _ = write!(g, " svg:stroke-opacity=\"{a}%\"");
            }
            let _ = write!(g, " draw:stroke=\"{kind}\" svg:stroke-width=\"{}\" svg:stroke-color=\"{}\"", cm(width), hex(c));
        }
        None => g += " draw:stroke=\"none\"",
    }
    for (k, on) in [("start", head("headEnd")), ("end", head("tailEnd"))] {
        if on {
            let _ = write!(g, " draw:marker-{k}=\"Arrow\" draw:marker-{k}-width=\"{}\"", cm((width * 4.).max(6.)));
        }
    }
    let own = sp.filter(|_| bent.is_none() && !line);
    let rich = own.and_then(|s| {
        let e = |v: f64| (v * EMU).round() as i64;
        let f = s.child("xfrm");
        let on = |k: &str| f.is_some_and(|f| matches!(f.attr(k), Some("1" | "true")));
        let rot = f.and_then(|f| f.num::<f64>("rot")).filter(|r| r.is_finite()).unwrap_or(0.) / 60_000.;
        let b = Rect { x: 0, y: 0, w: e(p.size.0), h: e(p.size.1), rot, fh: on("flipH"), fv: on("flipV") };
        match (&p.filling, s.child("blipFill")) {
            (Some((path, own)), Some(f)) => Some(cell_fill::picture_to_odf(f, &b, path, *own, named)),
            _ => cell_fill::to_odf(s, theme, &b, named),
        }
    });
    match (fill, bent.as_ref().and_then(|w| w.fill).filter(|f| f.0 != f.1)) {
        _ if rich.is_some() => g += rich.as_deref().unwrap_or_default(),
        (_, Some((a, b))) => {
            let name = format!("Letras_{:06x}_{:06x}", a & 0xFFFFFF, b & 0xFFFFFF);
            let _ = write!(g, " draw:fill=\"gradient\" draw:fill-color=\"{}\" draw:fill-gradient-name=\"{name}\"", hex(a));
            let xml = format!("<draw:gradient draw:name=\"{name}\" draw:style=\"linear\" draw:start-color=\"{}\" draw:end-color=\"{}\" draw:start-intensity=\"100%\" draw:end-intensity=\"100%\" draw:angle=\"0deg\" draw:border=\"0%\"/>", hex(a), hex(b));
            named.insert(name, xml);
        }
        (Some(c), _) => {
            let _ = write!(g, " draw:fill=\"solid\" draw:fill-color=\"{}\"", hex(c));
            if let Some(a) = seen(clear(sp)) {
                let _ = write!(g, " draw:opacity=\"{a}%\"");
            }
        }
        (None, _) => g += " draw:fill=\"none\"",
    }
    let body = x.child("txBody");
    let inside = body.and_then(|b| b.child("bodyPr"));
    let place = match inside.and_then(|b| b.attr("anchor")) {
        Some("ctr") => "middle",
        Some("b") => "bottom",
        _ => "top",
    };
    let _ = write!(g, " draw:textarea-horizontal-align=\"justify\" draw:textarea-vertical-align=\"{place}\" draw:auto-grow-height=\"{}\" fo:wrap-option=\"{}\"", inside.is_some_and(|b| b.child("spAutoFit").is_some()), if inside.and_then(|b| b.attr("wrap")) == Some("none") { "no-wrap" } else { "wrap" });
    for (k, side, usual) in [("tIns", "top", "0.125cm"), ("bIns", "bottom", "0.125cm"), ("lIns", "left", "0.25cm"), ("rIns", "right", "0.25cm")] {
        let own = inside.and_then(|b| b.num::<f64>(k)).filter(|v| v.is_finite()).map(|v| cm((v / EMU).clamp(0., 1000.)));
        let _ = write!(g, " fo:padding-{side}=\"{}\"", own.as_deref().unwrap_or(usual));
    }
    // LibreOffice cuts the text of a turned one by its box before turning.
    let level = sp.and_then(|s| s.path(&["xfrm"])).and_then(|f| f.attr("rot")).is_none_or(|r| r == "0");
    if level && inside.and_then(|b| b.attr("vertOverflow")) == Some("clip") {
        g += " style:overflow-behavior=\"clip\"";
    }
    g += match inside.and_then(|b| b.attr("vert")) {
        Some("vert270") => " loext:writing-mode=\"bt-lr\"",
        Some("vert" | "eaVert" | "wordArtVert" | "wordArtVertRtl" | "mongolianVert") => " loext:writing-mode=\"tb-rl90\"",
        _ => "",
    };
    let mut styles = format!("<style:style style:name=\"sh{id}\" style:family=\"graphic\"><style:graphic-properties{g}/>");
    // LibreOffice bends the letters with the look of the shape, not with that of their runs.
    let whole = styles.len();
    let mut letters = None;
    styles += "</style:style>";

    let font_ref = x.path(&["style", "fontRef"]);
    let (usual, major) = (font_ref.and_then(|f| theme.color_dml(f)), font_ref.is_some_and(|f| f.attr("idx") == Some("major")));
    let mut text = String::new();
    let mut last = String::new();
    let mut n = 0;
    // The list that is open: how its level is, and its style.
    let mut list: Option<(String, usize)> = None;
    for para in body.into_iter().flat_map(|b| b.all_items("p")).take(2000) {
        let props = para.child("pPr");
        // One without text is seen without its bullet.
        let says = |r: &&Node| r.child("t").is_some() || math_run::of_node(r).is_some();
        let level = shape_letters::list(props, theme).filter(|_| para.children.iter().any(|r| says(&r)));
        if list.as_ref().map(|l| &l.0) != level.as_ref() {
            if list.take().is_some() {
                text += "</text:list>";
            }
            if let Some(l) = level {
                n += 1;
                let _ = write!(styles, "<text:list-style style:name=\"sh{id}p{n}\">{l}</text:list-style>");
                let _ = write!(text, "<text:list text:style-name=\"sh{id}p{n}\">");
                list = Some((l, n));
            }
        }
        if list.is_some() {
            text += "<text:list-item>";
        }
        let look_of = |r: &'_ Node| math_run::of_node(r).map_or_else(|| r.child("rPr"), math_run::letters).cloned();
        let first = para.children.iter().find_map(look_of);
        let first = first.as_ref().or(para.child("endParaRPr"));
        let size = first.and_then(|f| f.num::<f64>("sz")).map_or(11., |s| s / 100.);
        let look = shape_letters::paragraph(props, size, list.is_some());
        // One without text is as tall as its end says. What its letters do not say would come from here.
        let empty = !para.children.iter().any(|r| says(&r));
        let end = para.child("endParaRPr").or(first).filter(|_| empty).map_or(String::new(), |f| format!("<style:text-properties{}/>", shape_letters::letters(Some(f), usual, major, theme)));
        // What is written after its last letters is as its end says. ODF has no place for it.
        let after = para.child("endParaRPr").filter(|_| !empty).map(|f| shape_letters::letters(Some(f), usual, major, theme));
        let after = after.filter(|a| para.children.iter().rfind(says).is_none_or(|r| *a != shape_letters::letters(look_of(r).as_ref(), usual, major, theme)));
        let after = after.map_or(String::new(), |a| {
            n += 1;
            let _ = write!(styles, "<style:style style:name=\"sh{id}p{n}\" style:family=\"text\"><style:text-properties{a}/></style:style>");
            format!(" ro:end=\"sh{id}p{n}\"")
        });
        n += 1;
        let _ = write!(styles, "<style:style style:name=\"sh{id}p{n}\" style:family=\"paragraph\"><style:paragraph-properties{look}/>{end}</style:style>");
        let _ = write!(text, "<text:p text:style-name=\"sh{id}p{n}\"{after}>");
        for r in para.children.iter().take(2000) {
            let t = r.child("t").map(|t| &t.text);
            // LibreOffice has no place for an equation among words: there it is the letters it says.
            let math = eq::from_pptx(r).map(|x| x.0);
            if t.is_none() && !r.is("br") && math.is_none() {
                continue;
            }
            let a = shape_letters::letters(look_of(r).as_ref(), usual, major, theme);
            if bent.is_some() && letters.is_none() && t.is_some() {
                letters = Some(format!("<style:paragraph-properties{look}/><style:text-properties{a}/>"));
            }
            // Runs that look the same share a style.
            if a != last {
                n += 1;
                let _ = write!(styles, "<style:style style:name=\"sh{id}p{n}\" style:family=\"text\"><style:text-properties{a}/></style:style>");
                last = a;
            }
            if let Some(e) = &math {
                let _ = write!(text, "<text:span text:style-name=\"sh{id}p{n}\"{}>", eq::behind(e));
                super::write_ods::odf_text(&mut text, &eq::said(e));
                text += "</text:span>";
                continue;
            }
            let _ = write!(text, "<text:span text:style-name=\"sh{id}p{n}\">");
            match t {
                Some(t) => match r.path(&["rPr", "hlinkClick"]).and_then(|h| Some((h, p.rels.get(h.rel("id")?)?))).filter(|h| h.1.external || h.1.target.starts_with('#')) {
                    // Inside of the span: LibreOffice only keeps the bare text of a link.
                    Some((h, to)) => {
                        let _ = write!(text, "<text:a xlink:type=\"simple\" xlink:href=\"{}\"", escaped(&super::write_ods::link_target(&to.target)));
                        if let Some(tip) = h.attr("tooltip").filter(|t| !t.is_empty()) {
                            let _ = write!(text, " office:title=\"{}\"", escaped(tip));
                        }
                        text.push('>');
                        super::write_ods::odf_text(&mut text, t);
                        text += "</text:a>";
                    }
                    None => super::write_ods::odf_text(&mut text, t),
                },
                None => text += "<text:line-break/>",
            }
            text += "</text:span>";
        }
        last.clear();
        text += "</text:p>";
        if list.is_some() {
            text += "</text:list-item>";
        }
    }
    if list.is_some() {
        text += "</text:list>";
    }
    styles.insert_str(whole, letters.as_deref().unwrap_or(""));
    let xfrm = sp.and_then(|s| s.child("xfrm"));
    let (fh, fv) = (yes(xfrm, "flipH"), yes(xfrm, "flipV"));
    let ((x0, y0), (w, h)) = (p.at, p.size);
    let (named, points) = p.glued.named(Some(x));
    let who = format!("draw:z-index=\"{id}\" draw:style-name=\"sh{id}\" draw:name=\"{}\"{named}{}{kept}{}", escaped(name), p.end, veiled(x.find("cNvPr")));
    let rot = xfrm.and_then(|f| f.num::<f64>("rot")).filter(|r| r.is_finite()).map_or(0., |r| r / 60_000. % 360.);
    if let Some(c) = p.glued.connector(x, &who, p.at, p.size, rot) {
        return (c, styles);
    }
    if line {
        let (xa, xb) = if fh { (x0 + w, x0) } else { (x0, x0 + w) };
        let (ya, yb) = if fv { (y0 + h, y0) } else { (y0, y0 + h) };
        // Turned around its centre.
        let (s, c) = rot.to_radians().sin_cos();
        let (mx, my) = ((xa + xb) / 2., (ya + yb) / 2.);
        let (dx, dy) = ((xb - xa) / 2. * c - (yb - ya) / 2. * s, (xb - xa) / 2. * s + (yb - ya) / 2. * c);
        let (xa, ya, xb, yb) = if rot == 0. { (xa, ya, xb, yb) } else { (mx - dx, my - dy, mx + dx, my + dy) };
        return (format!("<draw:line {who} svg:x1=\"{}\" svg:y1=\"{}\" svg:x2=\"{}\" svg:y2=\"{}\">{}</draw:line>", cm(xa), cm(ya), cm(xb), cm(yb), if text.is_empty() { "<text:p/>" } else { &text }), styles);
    }
    let turn = crate::slides::mirrored_turn(rot, fh != fv);
    let spot = spot((x0, y0), (w, h), turn);
    let empty = Node::default();
    let geometry = match bent {
        Some(k) => fontwork::write(&TextWarp { preset: k.preset, adj: k.adjust.into_iter().map(|(n, v)| (n, v.round() as i64)).collect(), odf_type: None, mode: None, scale: None, same_heights: false }, ""),
        None => {
            let mut geometry = outlines::to_odf(sp.unwrap_or(&empty), (w, h), (fh, fv));
            // Letters that turn on their own, or that stay level when the shape turns.
            let own = if yes(inside, "upright") { turn } else { -inside.and_then(|b| b.num::<f64>("rot")).filter(|r| r.is_finite()).map_or(0., |r| r / 60_000. % 360.) };
            if own != 0. {
                geometry = geometry.replacen("<draw:enhanced-geometry", &format!("<draw:enhanced-geometry draw:text-rotate-angle=\"{}\"", short(own)), 1);
            }
            geometry
        }
    };
    let geometry = p.glued.in_geometry(x, geometry);
    (format!("<draw:custom-shape {who} svg:width=\"{}\" svg:height=\"{}\" {spot}>{points}{text}{geometry}</draw:custom-shape>", cm(w), cm(h)), styles)
}

/// Where a box goes, turned that many degrees about its centre.
pub fn spot((x, y): (f64, f64), (w, h): (f64, f64), turn: f64) -> String {
    if turn == 0. {
        return format!("svg:x=\"{}\" svg:y=\"{}\"", cm(x), cm(y));
    }
    // Turned around its corner and then moved, so that the centre stays.
    let a = -turn.to_radians();
    let (s, c) = a.sin_cos();
    let (cx, cy) = (w / 2., h / 2.);
    let (tx, ty) = (x + cx - (cx * c + cy * s), y + cy - (-cx * s + cy * c));
    format!("draw:transform=\"rotate ({a}) translate ({} {})\"", cm(tx), cm(ty))
}
/// What a `draw:transform` does to a box: where its corner would be without turning it, and how many
/// degrees it is turned about its centre.
pub fn turned(t: &str, at: (f64, f64), size: (f64, f64)) -> ((f64, f64), f64) {
    let (a, x, y) = transform(t);
    let (s, c) = a.sin_cos();
    let (cx, cy) = (at.0 + size.0 / 2., at.1 + size.1 / 2.);
    let turn = (-a.to_degrees()).rem_euclid(360.);
    ((cx * c + cy * s + x - size.0 / 2., -cx * s + cy * c + y - size.1 / 2.), if (0.01..359.99).contains(&turn) { turn } else { 0. })
}

/// A shape read from ODF: its place in points, and its XML with `{who}` where the name goes.
pub struct Read {
    pub at: (f64, f64),
    pub size: (f64, f64),
    /// In degrees.
    pub turn: f64,
    pub xml: String,
    /// How wide its outline is, in points.
    pub line: Option<f64>,
    /// Where the links of its text lead, by the number they have in it.
    pub links: Vec<(String, String)>,
    /// Its equations as they are written in it, and what is seen of each where they are not known.
    pub maths: Vec<(String, String)>,
}
/// Finds a property of a style and its parents: family, name, element and attribute. With no element, whether it
/// comes from a named style. Of a `font`, its family.
pub type Find<'a> = dyn Fn(&str, &str, &str, &str) -> Option<String> + 'a;

/// `text`: with the pieces of text in order, as `mixed_node` leaves them.
pub fn xlsx(m: &Node, find: &Find) -> Option<Read> {
    let pt = |k: &str| m.attr(k).and_then(points).unwrap_or(0.);
    let style = m.attr("style-name").unwrap_or("");
    let g = |k: &str| find("graphic", style, "graphic-properties", k);
    let is_line = m.is("line") || m.is("connector") || m.is("measure");
    let (mut at, mut size, mut flip, mut turn) = ((pt("x"), pt("y")), (pt("width").max(0.), pt("height").max(0.)), (false, false), 0.);
    let bent = m.child("enhanced-geometry").filter(|_| m.is("custom-shape")).and_then(|e| fontwork::read_from(&|k| e.attr(k)));
    let geometry = match &*m.name {
        "custom-shape" if bent.is_some() => "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>".into(),
        "custom-shape" => match m.child("enhanced-geometry") {
            Some(e) => {
                let (x, f) = outlines::from_odf(e, size);
                flip = f;
                x
            }
            None => "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>".into(),
        },
        "rect" if pt("corner-radius") > 0. => {
            let k = (pt("corner-radius") / size.0.min(size.1).max(0.1) * 100_000.).clamp(0., 50_000.) as i64;
            format!("<a:prstGeom prst=\"roundRect\"><a:avLst><a:gd name=\"adj\" fmla=\"val {k}\"/></a:avLst></a:prstGeom>")
        }
        "rect" | "text-box" | "frame" => "<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>".into(),
        "ellipse" | "circle" => {
            if m.attr("width").is_none() {
                let (rx, ry) = if m.is("circle") { (pt("r"), pt("r")) } else { (pt("rx"), pt("ry")) };
                (at, size) = ((pt("cx") - rx, pt("cy") - ry), (2. * rx, 2. * ry));
            }
            let prst = match m.attr("kind") {
                Some("section") => "pie",
                Some("cut") => "chord",
                Some("arc") => "arc",
                _ => "ellipse",
            };
            if prst == "ellipse" {
                "<a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom>".into()
            } else {
                // Here an angle is that of the circle before it is squashed, and goes the other way.
                let angle = |k: &str| {
                    let a = m.attr(k).and_then(|a| a.trim().trim_end_matches("deg").trim().parse::<f64>().ok()).unwrap_or(0.).to_radians();
                    let seen = (size.1 * a.sin()).atan2(size.0 * a.cos()).to_degrees();
                    ((-seen).rem_euclid(360.) * 60_000.).round() as i64 % 21_600_000
                };
                format!("<a:prstGeom prst=\"{prst}\"><a:avLst><a:gd name=\"adj1\" fmla=\"val {}\"/><a:gd name=\"adj2\" fmla=\"val {}\"/></a:avLst></a:prstGeom>", angle("end-angle"), angle("start-angle"))
            }
        }
        // Its line goes from the middle of the nearest side to where it points.
        "caption" => {
            let of = |v: f64, whole: f64| (v / whole.max(0.1) * 100_000.).round().clamp(-1e7, 1e7) as i64;
            let (x, y) = (of(pt("caption-point-x"), size.0), of(pt("caption-point-y"), size.1));
            let (x1, y1) = if x < 0 { (0, 50_000) } else if x > 100_000 { (100_000, 50_000) } else if y < 0 { (50_000, 0) } else { (50_000, 100_000) };
            format!("<a:prstGeom prst=\"borderCallout1\"><a:avLst><a:gd name=\"adj1\" fmla=\"val {y1}\"/><a:gd name=\"adj2\" fmla=\"val {x1}\"/><a:gd name=\"adj3\" fmla=\"val {y}\"/><a:gd name=\"adj4\" fmla=\"val {x}\"/></a:avLst></a:prstGeom>")
        }
        "path" => outlines::from_path(m.attr("d")?, m.attr("viewBox")?)?,
        "line" | "connector" | "measure" => {
            let (a, b) = ((pt("x1"), pt("y1")), (pt("x2"), pt("y2")));
            (at, size) = ((a.0.min(b.0), a.1.min(b.1)), ((a.0 - b.0).abs(), (a.1 - b.1).abs()));
            flip = (b.0 < a.0, b.1 < a.1);
            let prst = match m.attr("type") {
                Some("curve") => "curvedConnector3",
                Some("standard" | "lines") => "bentConnector3",
                None if m.is("connector") => "bentConnector3",
                _ => "straightConnector1",
            };
            format!("<a:prstGeom prst=\"{prst}\"><a:avLst/></a:prstGeom>")
        }
        "polygon" | "polyline" => outlines::from_points(m.attr("points")?, m.attr("viewBox")?, m.is("polygon"))?,
        _ => return None,
    };
    if let Some(t) = m.attr("transform") {
        (at, turn) = turned(t, at, size);
        turn = crate::slides::mirrored_turn(turn, flip.0 != flip.1);
    }
    let on = |c: Option<String>| c.as_deref().and_then(color_hex);
    // A shape with no style of its own has a fill and an outline; a text box has none.
    let boxed = m.is("text-box") || m.is("frame");
    let fill = match g("fill").as_deref() {
        Some("none") => None,
        None if boxed => None,
        _ if m.attr("kind") == Some("arc") => None,
        Some("gradient" | "hatch" | "bitmap") | Some("solid") | None => Some(on(g("fill-color")).unwrap_or_else(|| "729FCF".into())),
        _ => None,
    };
    let solid = |c: &str| format!("<a:solidFill><a:srgbClr val=\"{c}\"/></a:solidFill>");
    let seen = |k: &str| g(k).and_then(|v| v.trim().strip_suffix('%')?.trim().parse::<f64>().ok()).filter(|a| (0. ..99.9).contains(a) && bent.is_none());
    let clear = |c: &str, k: &str| seen(k).map_or_else(|| solid(c), |a| format!("<a:solidFill><a:srgbClr val=\"{c}\"><a:alpha val=\"{}\"/></a:srgbClr></a:solidFill>", (a * 1000.).round() as i64));
    let stroke = match g("stroke").as_deref() {
        Some("none") => None,
        None if boxed => None,
        _ => Some(on(g("stroke-color")).unwrap_or_else(|| "3465A4".into())),
    };
    let width = g("stroke-width").and_then(|w| points(&w)).filter(|w| *w > 0.).unwrap_or(0.75).clamp(0., 200.);
    let tip = |k: &str, tag: &str| if stroke.is_some() && (m.is("measure") || g(k).is_some_and(|v| !v.is_empty())) { format!("<a:{tag} type=\"triangle\"/>") } else { String::new() };
    let dash = g("stroke").filter(|s| s == "dash" && bent.is_none()).and_then(|_| g("stroke-dash")).filter(|n| find("stroke-dash", n, "", "name").is_some()).map(|n| {
        let said = ["dots1", "dots1-length", "dots2", "dots2-length", "distance"].map(|k| find("stroke-dash", &n, "", k));
        let of = |k: &str| said[["draw:dots1", "draw:dots1-length", "draw:dots2", "draw:dots2-length", "draw:distance"].iter().position(|x| *x == k)?].as_deref();
        match dash_said(&of, (width * EMU) as i64) {
            DashStyle::Own(a, b) => ooxml::dash::own_xml("a", (a, b)),
            d => DASHES.iter().find(|x| x.0 == d).map_or(String::new(), |x| format!("<a:prstDash val=\"{}\"/>", x.1)),
        }
    });
    let ln = match &stroke {
        Some(c) => format!("<a:ln w=\"{}\">{}{}{}{}</a:ln>", (width * EMU) as i64, clear(c, "stroke-opacity"), dash.unwrap_or_default(), tip("marker-start", "headEnd"), tip("marker-end", "tailEnd")),
        None => "<a:ln><a:noFill/></a:ln>".into(),
    };
    // The paint of a fontwork goes to its letters.
    let paint = bent.as_ref().map(|_| {
        let mut o = if stroke.is_some() { ln.clone() } else { String::new() };
        let of = |k: &str| g("fill-gradient-name").and_then(|n| find("gradient", &n, "", k)).as_deref().and_then(color_hex);
        match (&fill, of("start-color"), of("end-color")) {
            (Some(_), Some(a), Some(b)) if g("fill").as_deref() == Some("gradient") => {
                let turned = g("fill-gradient-name").and_then(|n| find("gradient", &n, "", "angle")).is_some_and(|a| a.starts_with("180"));
                let (a, b) = if turned { (b, a) } else { (a, b) };
                let _ = write!(o, "<a:gradFill rotWithShape=\"1\"><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"{a}\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"{b}\"/></a:gs></a:gsLst><a:lin ang=\"5400000\" scaled=\"0\"/></a:gradFill>");
            }
            (Some(c), ..) => o += &solid(c),
            (None, ..) => o += "<a:noFill/>",
        }
        if g("shadow").as_deref() == Some("visible") {
            let far = |k: &str| g(k).and_then(|v| points(&v)).unwrap_or(0.).clamp(-200., 200.);
            let (dx, dy) = (far("shadow-offset-x"), far("shadow-offset-y"));
            let alpha = g("shadow-opacity").and_then(|v| v.trim_end_matches('%').parse::<f64>().ok()).unwrap_or(100.).clamp(0., 100.);
            let _ = write!(o, "<a:effectLst><a:outerShdw dist=\"{}\" dir=\"{}\" algn=\"tl\" rotWithShape=\"0\"><a:srgbClr val=\"{}\"><a:alpha val=\"{}\"/></a:srgbClr></a:outerShdw></a:effectLst>", (dx.hypot(dy) * EMU) as i64, (dy.atan2(dx).to_degrees().rem_euclid(360.) * 60_000.) as i64, on(g("shadow-color")).unwrap_or_else(|| "808080".into()), (alpha * 1000.) as i64);
        }
        o
    });
    let usual = if fill.as_deref().and_then(|c| u32::from_str_radix(c, 16).ok()).is_some_and(crate::slides::auto_color::is_dark) { "FFFFFF" } else { "000000" };
    let (fill, ln) = if bent.is_some() { (None, "<a:ln><a:noFill/></a:ln>".into()) } else { (fill, ln) };
    let flag = |on: bool, k: &str| if on { format!(" {k}=\"1\"") } else { String::new() };
    let rot = if turn == 0. { String::new() } else { format!(" rot=\"{}\"", (turn * 60_000.).round() as i64) };
    let e = |v: f64| (v.clamp(-1e7, 1e7) * EMU).round() as i64;
    let sp = format!(
        "<xdr:spPr xmlns:a=\"{DML}\"><a:xfrm{rot}{}{}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>{geometry}{}{ln}{effects}</xdr:spPr>",
        flag(flip.0, "flipH"),
        flag(flip.1, "flipV"),
        e(at.0),
        e(at.1),
        e(size.0),
        e(size.1),
        if is_line { String::new() } else { fill.map_or("<a:noFill/>".into(), |c| cell_fill::from_odf(&g, &|kind, name| find(kind, name, "", ""), &Rect { x: 0, y: 0, w: e(size.0), h: e(size.1), rot: turn, fh: flip.0, fv: flip.1 }).unwrap_or_else(|| clear(&c, "opacity"))) },
        effects = super::effects::xlsx(m, &g, bent.is_none()),
    );
    // A line of Excel that is not a connector may have a text.
    let mut said = String::new();
    if is_line && !m.is("connector") {
        m.children.iter().filter(|h| h.is("p") || h.is("list")).for_each(|h| runs(h, None, None, &mut |_, _, t, _| said.push_str(t)));
    }
    if is_line && said.trim().is_empty() {
        return Some(Read { at, size, turn, line: None, links: vec![], maths: vec![], xml: format!("<xdr:cxnSp macro=\"\"><xdr:nvCxnSpPr>{{who}}<xdr:cNvCxnSpPr/></xdr:nvCxnSpPr>{sp}</xdr:cxnSp>") });
    }
    let inner = m.child("text-box").unwrap_or(m);
    let no_wrap = m.is("custom-shape") && g("wrap-option").as_deref() == Some("no-wrap");
    let mut body = String::new();
    let (mut links, mut maths) = (vec![], vec![]);
    let mut found = vec![];
    shape_letters::paragraphs(inner, None, &mut found);
    for (p, list) in found {
        let ps = p.attr("style-name").unwrap_or("");
        let said = |k: &str| find("paragraph", ps, "paragraph-properties", k).or_else(|| find("graphic", style, "paragraph-properties", k));
        // Without anything said, the text of a shape is centered and that of a box is not. LibreOffice says
        // it when it is not so.
        let align = match said("text-align").as_deref() {
            Some("center") => "ctr",
            Some("end" | "right") => "r",
            Some("justify") => "just",
            None if !boxed => "ctr",
            _ => "l",
        };
        body += "<a:p>";
        body += &shape_letters::read_paragraph(&said, align, list.as_ref(), find);
        let look = |tag: &str, span: Option<&str>| {
            let of = |k: &str| span.and_then(|s| find("text", s, "text-properties", k)).or_else(|| find("paragraph", ps, "text-properties", k)).or_else(|| find("graphic", style, "text-properties", k));
            shape_letters::read_letters(tag, &of, paint.as_deref(), usual)
        };
        let mut some = false;
        runs(p, None, None, &mut |span, link, t, math| {
            if let Some(e) = math {
                let look = look("rPr", span) + "</a:rPr>";
                let side = match align { "ctr" => Align::Center, "r" => Align::Right, _ => Align::Left };
                let m = eq::to_pptx(e, Some(side), &|_| look.clone());
                body += &m;
                maths.push((m, format!("<a:r>{look}<a:t>{}</a:t></a:r>", escaped(&eq::said(e)))));
                some = true;
                return;
            }
            let mut leads = String::new();
            if let Some((to, tip)) = link.and_then(|a| Some((link_from(a.attr("href")?)?, a.attr("title")))) {
                let id = link_id(&to);
                // Its letters are already of the colour that the file says.
                let _ = write!(leads, "<a:hlinkClick r:id=\"{id}\"{}>{}</a:hlinkClick>", tip.filter(|t| !t.is_empty()).map_or(String::new(), |t| format!(" tooltip=\"{}\"", escaped(t))), ooxml::link::keeps_colour("a"));
                links.push((id, to));
            }
            for (i, part) in t.split('\n').enumerate() {
                if i > 0 {
                    let _ = write!(body, "<a:br>{}</a:rPr></a:br>", look("rPr", span));
                }
                if !part.is_empty() {
                    let _ = write!(body, "<a:r>{}{leads}</a:rPr><a:t>{}</a:t></a:r>", look("rPr", span), escaped(part));
                    some = true;
                }
            }
        });
        // How tall one without text is.
        if !some && !ps.is_empty() {
            let _ = write!(body, "{}</a:endParaRPr>", look("endParaRPr", None));
        } else if let Some(end) = p.attr("ro:end") {
            let _ = write!(body, "{}</a:endParaRPr>", look("endParaRPr", Some(end)));
        }
        body += "</a:p>";
    }
    if body.is_empty() {
        body += "<a:p/>";
    }
    let anchor = match g("textarea-vertical-align").as_deref() {
        Some("middle" | "center") => "ctr",
        Some("bottom") => "b",
        None if !boxed => "ctr",
        _ => "t",
    };
    let inside = match &bent {
        Some(w) => format!("<a:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"{anchor}\">{}<a:noAutofit/></a:bodyPr>", fontwork::pptx(w)),
        None => {
            // A named style that says nothing of the space around the text leaves none.
            let unsaid = if find("graphic", style, "", "").is_some() { 0. } else { -1. };
            let side = |k: &str, k2: &str| {
                let v = g(k2).or_else(|| g("padding")).and_then(|v| points(&v)).unwrap_or(unsaid);
                if v < 0. { String::new() } else { format!(" {k}=\"{}\"", (v.min(1000.) * EMU).round() as i64) }
            };
            let sides = side("lIns", "padding-left") + &side("tIns", "padding-top") + &side("rIns", "padding-right") + &side("bIns", "padding-bottom");
            let vert = match g("writing-mode").as_deref() {
                Some("bt-lr") => " vert=\"vert270\"",
                Some("tb-rl90" | "tb-rl" | "tb") => " vert=\"vert\"",
                _ => "",
            };
            let own = m.child("enhanced-geometry").and_then(|g| g.attr("text-rotate-angle")).and_then(|a| a.trim().trim_end_matches("deg").trim().parse::<f64>().ok()).filter(|a| a.is_finite() && a % 360. != 0.);
            let own = own.map_or(String::new(), |a| {
                // Turned back as much as the shape, they stay level.
                if ((a - turn + 180.).rem_euclid(360.) - 180.).abs() < 0.5 { " upright=\"1\"".into() } else { format!(" rot=\"{}\"", (-a % 360. * 60_000.).round() as i64) }
            });
            let cut = if g("overflow-behavior").as_deref() == Some("clip") { " vertOverflow=\"clip\" horzOverflow=\"clip\"" } else { "" };
            let grows = m.is("custom-shape") && g("auto-grow-height").as_deref() == Some("true");
            format!("<a:bodyPr{own}{cut}{vert} wrap=\"{}\"{sides} anchor=\"{anchor}\"{}", if no_wrap { "none" } else { "square" }, if grows { "><a:spAutoFit/></a:bodyPr>" } else { "/>" })
        }
    };
    let xml = format!("<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr>{{who}}<xdr:cNvSpPr{}/></xdr:nvSpPr>{sp}<xdr:txBody>{inside}<a:lstStyle/>{body}</xdr:txBody></xdr:sp>", if boxed { " txBox=\"1\"" } else { "" });
    Some(Read { at, size, turn, xml, line: stroke.as_ref().filter(|_| !is_line).map(|_| width), links, maths })
}
/// How the relationship of a link is called: there is one for each place.
pub fn link_id(to: &str) -> String {
    format!("link{:016x}", ooxml::fingerprint(to.as_bytes()))
}
/// Where a link leads, as a workbook says it, if it can be kept.
pub fn link_from(to: &str) -> Option<String> {
    let to = match to.strip_prefix('#') {
        // `#Sheet2.A1` or `#Sheet2!A1`.
        Some(d) => format!("#{}", super::formulas::address_to_excel(d).unwrap_or_else(|_| d.to_string())),
        None => to.to_string(),
    };
    ooxml::link::kept_target(&to)
}
/// The pieces of a paragraph with the style of their `span` and the link they are in.
fn runs<'a>(p: &'a Node, span: Option<&'a str>, link: Option<&'a Node>, f: &mut dyn FnMut(Option<&str>, Option<&Node>, &str, Option<&Equation>)) {
    let mixed = p.children.iter().any(|h| h.is("#"));
    for h in &p.children {
        match &*h.name {
            "#" => f(span, link, &h.text, None),
            "s" => f(span, link, &" ".repeat(h.num::<usize>("c").unwrap_or(1).min(1000)), None),
            "tab" => f(span, link, "\t", None),
            "line-break" => f(span, link, "\n", None),
            "span" if h.attr("ro:math").is_some_and(|x| math_of(x, h, f, h.attr("style-name").or(span), link)) => {}
            "span" => runs(h, h.attr("style-name").or(span), link, f),
            "a" => runs(h, span, Some(h), f),
            _ => runs(h, span, link, f),
        }
    }
    if !mixed && !p.text.trim().is_empty() {
        f(span, link, &p.text, None);
    }
}
/// Gives the equation behind a `span`. False if it is not one, or if what is written is another thing already.
fn math_of(x: &str, h: &Node, f: &mut dyn FnMut(Option<&str>, Option<&Node>, &str, Option<&Equation>), span: Option<&str>, link: Option<&Node>) -> bool {
    // Its letters, with those of any other in it: that one is not looked at here, or each one inside of
    // another would be read twice as many times.
    fn letters(n: &Node, o: &mut String) {
        for h in &n.children {
            match &*h.name {
                "#" => o.push_str(&h.text),
                "line-break" => o.push('\n'),
                "s" | "tab" => o.push(' '),
                _ => letters(h, o),
            }
        }
        if !n.children.iter().any(|h| h.is("#")) {
            o.push_str(&n.text);
        }
    }
    let mut text = String::new();
    letters(h, &mut text);
    let Some(e) = eq::behind_of(x, &text) else { return false };
    f(span, link, &text, Some(&e));
    true
}
/// Rotation in radians and movement in points of a `draw:transform`.
fn transform(t: &str) -> (f64, f64, f64) {
    let (mut a, mut x, mut y) = (0f64, 0f64, 0f64);
    for op in t.split(')').take(20) {
        let Some((name, args)) = op.split_once('(') else { continue };
        let v: Vec<&str> = args.split([' ', ',']).filter(|s| !s.is_empty()).collect();
        match name.trim().trim_start_matches(',').trim() {
            "rotate" => {
                let r = v.first().and_then(|s| s.parse::<f64>().ok()).filter(|r| r.is_finite()).unwrap_or(0.);
                let (s, c) = r.sin_cos();
                (a, x, y) = (a + r, x * c + y * s, -x * s + y * c);
            }
            "translate" => {
                x += v.first().and_then(|s| points(s)).unwrap_or(0.);
                y += v.get(1).and_then(|s| points(s)).unwrap_or(0.);
            }
            _ => {}
        }
    }
    (a, x, y)
}
