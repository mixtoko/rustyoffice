//! The old drawings (VML) as the shapes and groups of DrawingML that stand for them, which are read as
//! any other.
use super::*;
use ooxml::vml;

/// Most depth of groups, and most shapes in one.
const MAX_DEPTH: usize = 30;
const MAX_IN_GROUP: usize = 20_000;

fn is_shape(n: &str) -> bool {
    matches!(n, "v:shape" | "v:rect" | "v:roundrect" | "v:oval" | "v:line" | "v:polyline" | "v:curve" | "v:arc" | "v:image")
}
fn made(n: &str, h: Vec<E>) -> E {
    E { n: n.into(), a: vec![], h: h.into_iter().map(H::E).collect() }
}
/// Its element without the text it holds.
fn bare(s: &E) -> Option<ooxml::xml::Node> {
    let h = s.elems().filter(|x| !matches!(x.n.as_str(), "v:textbox" | "v:group") && !is_shape(&x.n)).cloned().map(H::E).collect();
    super::super::formulas::node(&E { n: s.n.clone(), a: s.a.clone(), h })
}
/// The place and size of a shape that says them by its points, in points.
pub(super) fn own_box(s: &E) -> Option<[f64; 4]> {
    matches!(s.n.as_str(), "v:line" | "v:polyline" | "v:curve").then(|| vml::own_box(&bare(s)?, false))?
}

/// Left, top, right and bottom of the text of a box, where the empty ones are as always.
pub(super) fn padding(shape: &E) -> [f32; 4] {
    let inset: Vec<_> = shape.find("v:textbox").and_then(|b| b.attr("inset")).unwrap_or("").split(',').take(4).map(length).collect();
    let side = |i: usize, d: f32| inset.get(i).copied().flatten().unwrap_or(d).clamp(0., 1000.);
    [side(0, 7.2), side(1, 3.6), side(2, 7.2), side(3, 3.6)]
}

/// A horizontal line of Word, with the width that it is seen with: its own, a part of the one of the
/// text, or all of it if it says neither.
pub(super) fn rule(s: &E, text: f32) -> E {
    let style = s.attr("style").unwrap_or("");
    let own = style.split(';').filter_map(|p| p.split_once(':')).find(|p| p.0.trim() == "width").and_then(|p| length(p.1.trim()));
    let part = s.attr("o:hrpct").and_then(|v| v.parse::<f32>().ok()).filter(|v| *v > 0. && *v <= 1000.).map(|v| text * v / 1000.);
    let width = part.or(own.filter(|v| *v > 0.)).unwrap_or(text);
    let mut s = s.clone();
    s.a.retain(|a| a.0 != "style");
    s.a.push(("style".into(), format!("{};width:{width}pt", style.split(';').filter(|p| p.split(':').next().is_some_and(|k| k.trim() != "width")).collect::<Vec<_>>().join(";"))));
    for (k, v) in [("stroked", "f"), ("fillcolor", "#a0a0a0")] {
        if s.attr(k).is_none() {
            s.a.push((k.into(), v.into()));
        }
    }
    s
}

impl L<'_, '_> {
    /// The types that a drawing brings.
    pub(super) fn learn_vml(&mut self, p: &E) {
        if p.elems().any(|x| x.is("v:shapetype")) {
            let own = E { n: "p".into(), a: vec![], h: p.elems().filter(|x| x.is("v:shapetype")).cloned().map(H::E).collect() };
            if let Some(n) = super::super::formulas::node(&own) {
                self.vml_types.learn(&n);
            }
        }
    }
    /// A shape as a `wps:wsp`, in a box of points.
    pub(super) fn vml_shape(&mut self, s: &E, at: (f64, f64), size: (f64, f64)) -> Option<E> {
        let p = vml::properties(&bare(s)?, &mut self.vml_types, size);
        let emu = |v: f64| (v * 12_700.).round();
        let p = p.replacen("<a:off x=\"0\" y=\"0\"/>", &format!("<a:off x=\"{}\" y=\"{}\"/>", emu(at.0), emu(at.1)), 1);
        let text = s.find("w:txbxContent");
        let said = if text.is_some() { "<wps:cNvSpPr txBox=\"1\"/>" } else { "<wps:cNvSpPr/>" };
        let anchor = match vml::styled_text(s.attr("style").unwrap_or(""), "v-text-anchor") {
            Some(a) if a.starts_with("middle") => "ctr",
            Some(a) if a.starts_with("bottom") => "b",
            _ => "t",
        };
        let [l, t, r, b] = padding(s).map(|v| emu(v as f64));
        let fits = s.find("v:textbox").and_then(|b| b.attr("style")).is_some_and(|b| vml::styled_text(b, "mso-fit-shape-to-text") == Some("t"));
        let body = format!("<wps:bodyPr lIns=\"{l}\" tIns=\"{t}\" rIns=\"{r}\" bIns=\"{b}\" anchor=\"{anchor}\">{}</wps:bodyPr>", if fits { "<a:spAutoFit/>" } else { "" });
        let mut e = dom::read(format!("<wps:wsp>{said}<wps:spPr>{p}</wps:spPr>{body}</wps:wsp>").as_bytes()).ok()?;
        if let Some(t) = text {
            e.h.push(H::E(made("wps:txbx", vec![t.clone()])));
        }
        Some(e)
    }
    /// A group as a `wpg:wgp`, with what it has inside already in points.
    pub(super) fn vml_group(&mut self, g: &E, at: (f64, f64), size: (f64, f64), left: &mut usize, depth: usize) -> Option<E> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.learn_vml(g);
        let emu = |v: f64| (v * 12_700.).round();
        let pair = |k: &str, d: f64| {
            let mut v = g.attr(k).unwrap_or("").split(',').map(|x| x.trim().parse::<f64>().ok().filter(|v| v.is_finite()));
            (v.next().flatten().unwrap_or(d), v.next().flatten().unwrap_or(d))
        };
        let (units, from) = (pair("coordsize", 1000.), pair("coordorigin", 0.));
        let scale = (if units.0 > 0. { size.0 / units.0 } else { 1. }, if units.1 > 0. { size.1 / units.1 } else { 1. });
        let place = format!("x=\"{}\" y=\"{}\"", emu(at.0), emu(at.1));
        let ext = format!("cx=\"{}\" cy=\"{}\"", emu(size.0), emu(size.1));
        let mut o = dom::read(format!("<wpg:wgp><wpg:grpSpPr><a:xfrm><a:off {place}/><a:ext {ext}/><a:chOff {place}/><a:chExt {ext}/></a:xfrm></wpg:grpSpPr></wpg:wgp>").as_bytes()).ok()?;
        for s in g.elems().filter(|s| s.is("v:group") || is_shape(&s.n)) {
            if *left == 0 {
                break;
            }
            *left -= 1;
            let style = s.attr("style").unwrap_or("");
            let n = |k: &str| vml::styled_text(style, k).and_then(|v| v.trim_end_matches(|c: char| c.is_ascii_alphabetic()).parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.);
            let own = matches!(s.n.as_str(), "v:line" | "v:polyline" | "v:curve").then(|| vml::own_box(&bare(s)?, true)).flatten();
            let [x, y, w, h] = own.unwrap_or_else(|| [n("left"), n("top"), n("width"), n("height")]);
            let l = |v: f64| v.clamp(-4000., 4000.);
            let (at, size) = ((at.0 + l((x - from.0) * scale.0), at.1 + l((y - from.1) * scale.1)), (l(w * scale.0), l(h * scale.1)));
            if size.0 < 0. || size.1 < 0. || size.0.max(size.1) <= 0. {
                continue;
            }
            let picture = s.child("v:imagedata").and_then(|i| i.attr("r:id"));
            let e = if s.is("v:group") {
                self.vml_group(s, at, size, left, depth + 1)
            } else if let Some(id) = picture {
                let (x, y, w, h) = (emu(at.0), emu(at.1), emu(size.0), emu(size.1));
                dom::read(format!("<pic:pic><pic:nvPicPr/><pic:blipFill><a:blip r:embed=\"{}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"/></pic:spPr></pic:pic>", dom::xml_escape(id)).as_bytes()).ok()
            } else {
                self.vml_shape(s, at, size)
            };
            o.h.extend(e.map(H::E));
        }
        Some(o)
    }
    /// An old drawing that is neither a picture nor a box with text.
    pub(super) fn vml_drawing(&mut self, s: &E, size: (f32, f32), anchor: Option<Anchor>) -> Option<Ins> {
        let whole = (size.0 as f64, size.1 as f64);
        let e = if s.is("v:group") { self.vml_group(s, (0., 0.), whole, &mut MAX_IN_GROUP.clone(), 0)? } else { self.vml_shape(s, (0., 0.), whole)? };
        self.figure(&e, size, anchor, "", s.attr("alt").unwrap_or("").into())
    }
}
