//! The equations over the cells. In an ODS one on its own is an object, a formula of LibreOffice, and in an XLSX it
//! is the text of a shape, written twice: as it is, and what is seen where equations are not known. Among words
//! there is no place for one in LibreOffice: it goes as the letters it says, with the equation behind.
use super::escaped;
use super::shapes::{hex, yes};
use crate::slides::equations::{self as eq, Formula, Formulas, Part, Was, KEY, MAX_PICTURES, MAX_PIXELS, POINT};
use crate::slides::extras::URI;
use crate::slides::model::Align;
use ::equations::Equation;
use ooxml::math_run;
use ooxml::theme::Theme;
use ooxml::xml::Node;
use render::{Fonts, Painter};
use std::collections::HashMap;

/// Of the letters that do not say it.
const SIZE: f32 = 11.;
/// Most text of the shapes made from formulas: a small file may show a big one many times.
const MAX_MADE: usize = 32 << 20;

/// The shapes that come with what is seen in their place, as they are.
pub fn bare(n: &mut Node) {
    fn of(all: &mut [Node]) {
        for x in all {
            if let Some(own) = math_run::in_pair_node(x).cloned() {
                *x = own;
            }
            if x.is("grpSp") {
                of(&mut x.children);
            }
        }
    }
    n.children.iter_mut().for_each(|a| of(&mut a.children));
}

// ---------- To ODS ----------

/// An equation that is all there is in a shape.
pub struct Alone {
    e: Equation,
    size: f32,
    color: u32,
    /// Where it is in the room it has, from 0 to 1.
    at: (f64, f64),
    /// Around it: left, top, right and bottom, in points.
    margins: [f64; 4],
    pub turn: f64,
    was: Option<String>,
}
pub fn alone(x: &Node, theme: &Theme) -> Option<Alone> {
    // Nothing else is seen of it.
    let sp = x.child("spPr")?;
    let nothing = |n: Option<&Node>, of_style: &str| {
        let is = |n: &Node, v: &[&str]| v.iter().any(|k| n.child(k).is_some());
        n.is_some_and(|n| is(n, &["noFill"])) || !n.is_some_and(|n| is(n, &["solidFill", "gradFill", "blipFill", "pattFill", "grpFill"])) && x.path(&["style", of_style]).is_none_or(|r| r.attr("idx") == Some("0"))
    };
    let box_only = sp.child("prstGeom").and_then(|g| g.attr("prst")) == Some("rect") && nothing(Some(sp), "fillRef") && nothing(sp.child("ln"), "lnRef");
    if !x.is("sp") || !box_only || ["effectLst", "effectDag", "scene3d", "sp3d"].iter().any(|k| sp.child(k).is_some_and(|n| !n.children.is_empty())) {
        return None;
    }
    let t = x.child("txBody")?;
    let mut all = t.all_items("p");
    let (p, None) = (all.next()?, all.next()) else { return None };
    let mut found = None;
    for r in &p.children {
        match &*r.name {
            "pPr" | "endParaRPr" => {}
            "r" if r.child("t").is_none_or(|t| t.text.trim().is_empty()) => {}
            _ => match eq::from_pptx(r) {
                Some(m) if found.is_none() => found = Some(m),
                _ => return None,
            },
        }
    }
    let (e, look, side) = found.filter(|m| !m.0.root.is_empty())?;
    let turn = sp.child("xfrm").and_then(|f| f.num::<f64>("rot")).filter(|r| r.is_finite()).map_or(0., |r| (r / 60_000.).rem_euclid(360.));
    let b = t.child("bodyPr");
    let of = |k: &str| b.and_then(|b| b.attr(k));
    if of("vert").is_some_and(|v| v != "horz") || of("rot").is_some_and(|r| r != "0") || yes(b, "upright") && turn != 0. || b.is_some_and(|b| b.child("prstTxWarp").is_some_and(|w| w.attr("prst") != Some("textNoShape"))) {
        return None;
    }
    let props = p.child("pPr");
    let emu = |n: Option<&Node>, k: &str, usual: f64| n.and_then(|n| n.num::<f64>(k)).filter(|v| v.is_finite()).unwrap_or(usual).clamp(-1e9, 1e9) / POINT;
    let across = match (props.and_then(|p| p.attr("algn")), side) {
        (Some("ctr"), _) | (None, Some(Align::Center)) => 0.5,
        (Some("r"), _) | (None, Some(Align::Right)) => 1.,
        _ => 0.,
    };
    let down = match of("anchor") {
        Some("ctr") => 0.5,
        Some("b") => 1.,
        _ => 0.,
    };
    let color = look.and_then(|l| l.child("solidFill")).and_then(|f| theme.color_dml(f)).or_else(|| x.path(&["style", "fontRef"]).and_then(|f| theme.color_dml(f)));
    let kept = x.path(&["nvSpPr", "cNvSpPr", "extLst"]).and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(URI))).and_then(|e| e.child("odf")?.attr(KEY));
    Some(Alone {
        size: look.and_then(|l| l.num::<f32>("sz")).filter(|v| v.is_finite()).map_or(SIZE, |v| v / 100.).clamp(1., 400.),
        color: color.unwrap_or(0) & 0xFF_FFFF,
        at: (across, down),
        margins: [emu(b, "lIns", 91_440.) + emu(props, "marL", 0.), emu(b, "tIns", 45_720.), emu(b, "rIns", 91_440.), emu(b, "bIns", 45_720.)],
        turn,
        was: kept.filter(|v| v.len() <= eq::MAX).map(String::from),
        e,
    })
}
/// The objects of a workbook that is being written.
#[derive(Default)]
pub struct Objects {
    pub parts: Vec<Part>,
    fonts: Fonts,
}
impl Objects {
    /// What a frame has for that one, and its place: the one that comes is that of its shape, in points. Says
    /// whether it is the same place.
    pub fn add(&mut self, a: &Alone, [x, y, w, h]: [&mut f64; 4]) -> (String, bool) {
        let was = a.was.as_deref().and_then(eq::was);
        let (part, same) = eq::part(&a.e, a.size, a.color, was.as_ref());
        self.parts.push(part);
        let object = eq::object(self.parts.len() - 1);
        // What it had went to the cells and back, that have their own rounding.
        let near = |v: i64, now: f64| (v as f64 / POINT - now).abs() < 1.;
        if same && was.is_some_and(|w0: Was| w0.size == a.size && near(w0.w, *w) && near(w0.h, *h)) {
            return (object, true);
        }
        let n = eq::natural(&a.e, a.size, &mut self.fonts);
        let (nw, nh) = (n.0 as f64 / POINT, n.1 as f64 / POINT);
        let [l, t, r, b] = a.margins;
        // Its middle, turned around that of the shape.
        let (dx, dy) = (l + (*w - l - r - nw) * a.at.0 + nw / 2. - *w / 2., t + (*h - t - b - nh) * a.at.1 + nh / 2. - *h / 2.);
        let (s, c) = a.turn.to_radians().sin_cos();
        let (mx, my) = (*x + *w / 2. + dx * c - dy * s, *y + *h / 2. + dx * s + dy * c);
        (*x, *y, *w, *h) = (mx - nw / 2., my - nh / 2., nw, nh);
        (object, false)
    }
}

// ---------- To XLSX ----------

/// A shape with equations, with `{who}` where its name goes.
pub struct Both {
    own: String,
    instead: String,
    /// The part of the picture that is seen where equations are not known, if it is not its letters.
    pub seen: Option<String>,
}
impl Both {
    pub fn of(own: String, maths: &[(String, String)]) -> Both {
        Both { instead: eq::with_letters(&own, maths), own, seen: None }
    }
    /// `rel`: the relationship of its picture.
    pub fn xml(&self, who: &str, rel: &str) -> String {
        let instead = if self.seen.is_some() { self.instead.replacen("{seen}", rel, 1) } else { self.instead.clone() };
        eq::both(&self.own.replacen("{who}", who, 1), &instead.replacen("{who}", who, 1))
    }
}
/// The formulas of a workbook that is being read, and the pictures made of them.
#[derive(Default)]
pub struct Drawn {
    found: Formulas,
    /// How each one is called, and its size in points.
    pictures: HashMap<(u64, u32, u32), Option<(String, (f64, f64))>>,
    fonts: Fonts,
    painter: Painter,
    pixels: usize,
    made: usize,
}
impl Drawn {
    pub fn read(&mut self, m: &Node, own: Option<Vec<u8>>) -> Option<Formula> {
        Some(self.found.read(m, own)).filter(|f| !f.equation.root.is_empty())
    }
    /// The shape of a formula in a frame, in points. Its size is said if it had none.
    pub fn shape(&mut self, f: &Formula, [x, y, w, h]: [f64; 4], turn: f64, images: &mut Vec<(String, Vec<u8>)>) -> Option<Both> {
        if self.made > MAX_MADE {
            return None;
        }
        let emu = |v: f64| (v.clamp(-1e7, 1e7) * POINT).round() as i64;
        let size = f.fitted((emu(w), emu(h)));
        let color = f.color & 0xFF_FFFF;
        let paint = &hex(color)[1..];
        let look = |s: ::equations::Style| {
            use ::equations::Char::*;
            let b = if matches!(s.letter, Bold | BoldItalic) { " b=\"1\"" } else { "" };
            let i = !matches!(s.letter, Bold | Upright) as u8;
            format!("<a:rPr sz=\"{}\"{b} i=\"{i}\"><a:solidFill><a:srgbClr val=\"{paint}\"/></a:solidFill><a:latin typeface=\"Cambria Math\" panose=\"02040503050406030204\" pitchFamily=\"18\" charset=\"0\"/></a:rPr>", (size * 100.).round())
        };
        let m = eq::to_pptx(&f.equation, Some(Align::Center), &look);
        let kept = f.kept(size, (emu(w), emu(h))).map_or(String::new(), |v| format!("<a:extLst><a:ext uri=\"{URI}\"><ro:odf xmlns:ro=\"{URI}\" {KEY}=\"{}\"/></a:ext></a:extLst>", escaped(&v)));
        let rot = if turn == 0. { String::new() } else { format!(" rot=\"{}\"", (turn * 60_000.).round() as i64) };
        let place = format!("<a:xfrm{rot}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>", emu(x), emu(y), emu(w), emu(h));
        let text = |s: &str| format!("<xdr:txBody><a:bodyPr wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"ctr\"/><a:lstStyle/><a:p><a:pPr algn=\"ctr\"/>{s}</a:p></xdr:txBody>");
        let shape = |inside: &str, fill: &str, s: &str| format!("<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr>{{who}}<xdr:cNvSpPr{inside}</xdr:nvSpPr><xdr:spPr>{place}{fill}<a:ln><a:noFill/></a:ln></xdr:spPr>{}</xdr:sp>", text(s));
        let own = shape(&format!(" txBox=\"1\">{kept}</xdr:cNvSpPr>"), "<a:noFill/>", &m);
        self.made += own.len();
        let seen = self.picture(&f.equation, size, color, images);
        let instead = match &seen {
            Some((_, (pw, ph))) => {
                // In the middle of the box, and as big as it is.
                let around = |all: f64, own: f64| ((all - own) / 2. / all.max(1.) * 100_000.).round() as i64;
                let (a, b) = (around(w, *pw), around(h, *ph));
                let fill = format!("<a:blip r:embed=\"{{seen}}\"/><a:stretch><a:fillRect l=\"{a}\" t=\"{b}\" r=\"{a}\" b=\"{b}\"/></a:stretch>");
                if turn == 0. {
                    shape("/>", &format!("<a:blipFill rotWithShape=\"1\">{fill}</a:blipFill>"), "")
                } else {
                    // LibreOffice turns a box and not what fills it.
                    format!("<xdr:pic><xdr:nvPicPr>{{who}}<xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill>{fill}</xdr:blipFill><xdr:spPr>{place}</xdr:spPr></xdr:pic>")
                }
            }
            None => shape("/>", "<a:noFill/>", &format!("<a:r>{}<a:t>{}</a:t></a:r>", look(Default::default()), escaped(&eq::said(&f.equation)))),
        };
        Some(Both { own, instead, seen: seen.map(|s| s.0) })
    }
    fn picture(&mut self, e: &Equation, size: f32, color: u32, images: &mut Vec<(String, Vec<u8>)>) -> Option<(String, (f64, f64))> {
        let key = (e.key(), size.to_bits(), color);
        if let Some(p) = self.pictures.get(&key) {
            return p.clone();
        }
        let mut left = MAX_PIXELS.saturating_sub(self.pixels);
        let free = left;
        let new = (self.pictures.len() < MAX_PICTURES).then(|| eq::picture(e, size, color, &mut self.fonts, &mut self.painter, &mut left)).flatten();
        self.pixels += free - left;
        let new = new.map(|((w, h), png)| {
            let name = format!("xl/media/equation{}.png", self.pictures.len() + 1);
            images.push((name.clone(), png));
            (name, (w as f64 / POINT, h as f64 / POINT))
        });
        self.pictures.insert(key, new.clone());
        new
    }
}
