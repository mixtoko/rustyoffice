//! The styles of shapes that have a name: in ODF, those of the family `graphic`; in the PPTX in memory, a shape
//! with the look of each one in an extension of `p:presentation`, which PowerPoint skips. A shape says which one
//! is its own in `extras::STYLE`, and besides it has all its look.
//!
//! What a shape has as its style is not written in it in ODF, so that changing the style changes the shape.
use super::dom::{xml_escape, El};
use super::model::*;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

/// The style of all those that have none.
pub(super) const STANDARD: &str = "standard";
pub const URI: &str = "urn:rustyoffice:styles";
/// More would be of a hostile file.
const MOST: usize = 500;
const LONGEST: usize = 200;

#[derive(Clone, Debug)]
pub struct ObjectStyle {
    pub name: String,
    /// The one it takes from what it does not say, if it is not `standard`.
    pub parent: Option<String>,
    /// A shape with its look, and a letter with that of its text.
    pub sample: Shape,
}
impl ObjectStyle {
    pub(super) fn letters(&self) -> Option<&Char> {
        self.sample.text.iter().flat_map(|t| &t.paragraphs).find_map(|p| p.runs.iter().find_map(|r| if let Run::Text(_, c) = r { Some(c) } else { None }))
    }
}
/// What is shown of a style, from its element.
fn shown(e: &El) -> Option<String> {
    let id = e.attr("style:name").filter(|n| *n != STANDARD)?;
    let name = e.attr("style:display-name").filter(|n| !n.is_empty()).map_or_else(|| super::read_odp::decode(id), String::from);
    Some(name.chars().take(LONGEST).collect())
}
/// Those of `office:styles`, in order: `sample` makes the shape of one from an element with that style.
pub(super) fn from_odf<'a>(all: impl Iterator<Item = &'a El>, common: &dyn Fn(&str) -> Option<&'a El>, mut sample: impl FnMut(&El) -> Option<Shape>) -> Vec<ObjectStyle> {
    let mut v: Vec<ObjectStyle> = vec![];
    let mut seen = std::collections::HashSet::new();
    for e in all.filter(|e| e.is("style:style") && e.attr("style:family") == Some("graphic")) {
        let (Some(name), Some(id)) = (shown(e), e.attr("style:name")) else { continue };
        if v.len() == MOST || !seen.insert(name.clone()) {
            continue;
        }
        let parent = e.attr("style:parent-style-name").and_then(common).and_then(shown).filter(|p| *p != name);
        let mut word = El::new("text:p");
        word.h.push(super::dom::Node::T("a".into()));
        let mut one = El::new("draw:custom-shape");
        one.a = [("draw:style-name", id), ("svg:width", "2cm"), ("svg:height", "2cm")].map(|(k, x)| (k.into(), x.to_string())).into();
        one.h.push(super::dom::Node::E(word));
        let Some(mut s) = sample(&one) else { continue };
        s.extras.retain(|x| x.0 != super::extras::STYLE);
        v.push(ObjectStyle { name, parent, sample: s });
    }
    v
}
/// The named style that a shape has, from the chain of them.
pub(super) fn of_shape(e: &El) -> Option<(String, String)> {
    Some((super::extras::STYLE.into(), shown(e)?))
}
/// The extension of `p:presentation`: `one` writes the shape of a style.
pub(super) fn with_ext(ext: String, v: &[ObjectStyle], mut one: impl FnMut(&Shape) -> String) -> String {
    if v.is_empty() {
        return ext;
    }
    let mut o = format!("<p:ext uri=\"{URI}\"><ro:styles xmlns:ro=\"{URI}\">");
    for s in v {
        let parent = s.parent.as_ref().map_or(String::new(), |p| format!(" parent=\"{}\"", xml_escape(p)));
        let _ = write!(o, "<ro:style name=\"{}\"{parent}>{}</ro:style>", xml_escape(&s.name), one(&s.sample));
    }
    o += "</ro:styles></p:ext></p:extLst>";
    ext.strip_suffix("</p:extLst>").unwrap_or("<p:extLst>").to_string() + &o
}
fn listed(pres: &ooxml::xml::Node) -> Option<&ooxml::xml::Node> {
    pres.child("extLst").and_then(|l| l.all_items("ext").find(|e| e.attr("uri") == Some(URI)))?.child("styles")
}
pub(super) fn some_in(pres: &ooxml::xml::Node) -> bool {
    listed(pres).is_some()
}
/// Those of a PPTX: `sample` reads the shape of each one.
pub(super) fn from_pptx(pres: &ooxml::xml::Node, mut sample: impl FnMut(&ooxml::xml::Node) -> Option<Shape>) -> Vec<ObjectStyle> {
    let Some(l) = listed(pres) else { return vec![] };
    let mut seen = std::collections::HashSet::new();
    let named = |e: &ooxml::xml::Node, k: &str| e.attr(k).filter(|n| !n.is_empty()).map(|n| n.chars().take(LONGEST).collect::<String>());
    l.all_items("style").take(MOST).filter_map(|e| {
        let name = named(e, "name").filter(|n| n != STANDARD && seen.insert(n.clone()))?;
        Some(ObjectStyle { parent: named(e, "parent").filter(|p| *p != name), name, sample: sample(e.child("sp")?)? })
    }).collect()
}

type Attrs = Vec<(String, String)>;
/// How one of them is written.
#[derive(Default)]
pub(super) struct Written {
    id: String,
    look: Attrs,
    letters: Attrs,
}
pub(super) type All = HashMap<String, Rc<Written>>;

/// The attributes of a tag, each after a space. A colour of the theme goes with what says so: both are of the
/// style, or both of the shape.
fn attrs(s: &str) -> Attrs {
    let mut v = vec![];
    let mut r = s;
    while let Some((k, rest)) = r.split_once("=\"") {
        let Some((x, rest)) = rest.split_once('"') else { break };
        let k = k.trim();
        match crate::theme_color::colour_of(k) {
            Some(c) => {
                if let Some((_, was)) = v.iter_mut().rev().find(|a: &&mut (String, String)| a.0 == c) {
                    let _ = write!(was, "\" {k}=\"{x}");
                }
            }
            None => v.push((k.to_string(), x.to_string())),
        }
        r = rest;
    }
    v
}
fn put(v: &Attrs) -> String {
    v.iter().map(|(k, x)| format!(" {k}=\"{x}\"")).collect()
}
/// What a style decides of how a shape is drawn; the rest is where its text goes, how it is cropped and such.
fn is_look(k: &str) -> bool {
    ["draw:fill", "draw:opacity", "draw:stroke", "svg:stroke", "draw:marker", "draw:shadow", "draw:tile", "loext:shadow", "loext:glow-", "loext:softedge", "style:repeat"].iter().any(|p| k.starts_with(p))
}
/// What says that there is none of something that the style has.
fn without(k: &str) -> Option<&'static str> {
    Some(match k {
        "draw:fill" | "draw:stroke" => "none",
        "draw:opacity" | "svg:stroke-opacity" | "draw:shadow-opacity" | "loext:opacity" => "100%",
        "draw:shadow" => "hidden",
        "svg:stroke-width" | "loext:shadow-blur" | "loext:glow-radius" | "loext:softedge-radius" => "0cm",
        "draw:marker-start" | "draw:marker-end" | "draw:opacity-name" => "",
        "svg:stroke-linecap" => "butt",
        "draw:stroke-linejoin" => "round",
        "draw:fill-hatch-solid" | "style:text-outline" => "false",
        "fo:font-variant" | "fo:letter-spacing" => "normal",
        "style:text-underline-style" | "style:text-line-through-style" | "fo:text-shadow" => "none",
        "style:text-line-through-type" => "single",
        "fo:background-color" => "transparent",
        k if k.starts_with("fo:font-weight") || k.starts_with("fo:font-style") || k.starts_with("style:font-weight") || k.starts_with("style:font-style") => "normal",
        _ => return super::letters::usual(k),
    })
}
const COLOR: &str = "fo:color";
const BLACK: &str = "style:use-window-font-color";
/// If they say the same thing of the letters.
fn same(a: &(String, String), b: &(String, String)) -> bool {
    a.0 == b.0 || [&a.0, &b.0].iter().all(|k| [COLOR, BLACK].contains(&k.as_str()))
}
/// `v` over a style: only what is not the same, and what it does not have.
fn over(v: &Attrs, style: &Attrs, usual: &Attrs) -> Attrs {
    let mut o: Attrs = v.iter().filter(|a| !style.contains(a)).cloned().collect();
    for (k, x) in style.iter().filter(|a| !v.iter().any(|b| b.0 == a.0)) {
        let none = usual.iter().find(|u| u.0 == *k).map(|u| u.1.as_str()).or_else(|| without(k));
        o.extend(none.filter(|n| n != x).map(|n| (k.clone(), n.to_string())));
    }
    // LibreOffice takes no gradient, picture, hatch or dashes from here if what uses it is only in the parent.
    for (k, uses) in [("draw:fill", &["draw:fill-gradient-name", "draw:fill-image-name", "draw:fill-hatch-name"][..]), ("draw:stroke", &["draw:stroke-dash"])] {
        if o.iter().any(|a| uses.contains(&a.0.as_str())) && !o.iter().any(|a| a.0 == k) {
            o.extend(v.iter().find(|a| a.0 == k).cloned());
        }
    }
    // The colour of the letters is one thing said in two ways.
    let [of_v, of_style, of_usual] = [v, style, usual].map(|x| x.iter().find(|a| [COLOR, BLACK].contains(&a.0.as_str())));
    if of_style.is_some() && of_v.or(of_usual) != of_style {
        o.retain(|a| a.0 != COLOR && a.0 != BLACK);
        let one = of_v.or(of_usual).cloned().unwrap_or_else(|| (BLACK.into(), "true".into()));
        if one.0 == COLOR && of_style.is_some_and(|s| s.0 == BLACK) {
            o.push((BLACK.into(), "false".into()));
        }
        o.push(one);
    }
    o
}

/// The names in the file, and all that each one has.
pub(super) fn written(v: &[ObjectStyle], mut of: impl FnMut(&ObjectStyle) -> (String, String)) -> All {
    let mut ids = std::collections::HashSet::new();
    v.iter().map(|s| {
        let (look, letters) = of(s);
        let mut id = crate::sheets::style_id(&s.name);
        // It is not to be taken for an automatic one (`gr1`), nor for another whose name is written the same.
        let automatic = id.trim_end_matches(|c: char| c.is_ascii_digit());
        if automatic.len() < id.len() && ["gr", "Mgr"].contains(&automatic) {
            id.push('_');
        }
        while !ids.insert(id.clone()) {
            id.push('_');
        }
        (s.name.clone(), Rc::new(Written { id, look: attrs(&look).into_iter().filter(|a| is_look(&a.0)).collect(), letters: attrs(&letters) }))
    }).collect()
}
/// Those styles for `office:styles`. `usual` is what the letters of `standard` have.
pub(super) fn to_odf(v: &[ObjectStyle], all: &All, usual: &Attrs) -> String {
    let parents: HashMap<&str, &str> = v.iter().filter_map(|s| Some((s.name.as_str(), s.parent.as_deref()?))).collect();
    // One that ends in itself has none.
    let endless = |s: &ObjectStyle| std::iter::successors(s.parent.as_deref(), |p| parents.get(p).copied()).take(v.len() + 1).any(|p| p == s.name);
    let mut o = String::new();
    for s in v {
        let Some(w) = all.get(&s.name) else { continue };
        let parent = s.parent.as_ref().filter(|_| !endless(s)).and_then(|p| all.get(p));
        let (look, letters) = match parent {
            Some(p) => (over(&w.look, &p.look, &vec![]), over(&w.letters, &p.letters, usual)),
            None => (w.look.clone(), w.letters.clone()),
        };
        let mut body = format!(" style:parent-style-name=\"{}\"><style:graphic-properties{}/>", parent.map_or(STANDARD, |p| &p.id), put(&look));
        if parent.is_none() {
            body = super::new_shapes::complete(body);
        }
        if !letters.is_empty() {
            let _ = write!(body, "<style:text-properties{}/>", put(&letters));
        }
        let _ = write!(o, "<style:style style:name=\"{}\" style:display-name=\"{}\" style:family=\"graphic\"{body}</style:style>", w.id, xml_escape(&s.name));
    }
    o
}
impl Written {
    /// The automatic style of a shape that has this one, from what it would be with `standard`.
    pub fn under(&self, body: String) -> String {
        const PROPERTIES: &str = "<style:graphic-properties";
        let Some(rest) = body.split_once('>').filter(|b| b.0 == format!(" style:parent-style-name=\"{STANDARD}\"")).map(|b| b.1) else { return body };
        let (own, after) = match rest.strip_prefix(PROPERTIES).and_then(|r| r.split_once('>')) {
            Some((a, after)) if a.ends_with('/') => (&a[..a.len() - 1], format!("/>{after}")),
            Some((a, after)) => (a, format!(">{after}")),
            None => ("", format!("/>{rest}")),
        };
        let (look, other): (Attrs, Attrs) = attrs(own).into_iter().partition(|a| is_look(&a.0));
        format!(" style:parent-style-name=\"{}\">{PROPERTIES}{}{}{after}", self.id, put(&over(&look, &self.look, &vec![])), put(&other))
    }
    /// The letters of a paragraph and of its runs: what is as in the style is not said.
    pub fn paragraph(&self, own: &str, runs: &[String], usual: &Attrs) -> (String, Vec<String>) {
        let own = attrs(own);
        let runs: Vec<Attrs> = runs.iter().map(|r| attrs(r)).collect();
        // What all the runs say needs nothing in the paragraph.
        let mut kept = over(&own, &self.letters, usual);
        kept.retain(|a| own.iter().any(|b| same(b, a)) || !(!runs.is_empty() && runs.iter().all(|r| r.iter().any(|b| same(b, a)))));
        let own = |a: &(String, String)| kept.iter().any(|b| same(b, a)) || !self.letters.contains(a);
        // Those of `letters` are read together: a run that says one says them all.
        let runs = runs.iter().map(|r| {
            let all = r.iter().any(|a| own(a) && super::letters::usual(&a.0).is_some());
            put(&r.iter().filter(|a| own(a) || all && super::letters::usual(&a.0).is_some()).cloned().collect())
        }).collect();
        (put(&kept), runs)
    }
}
/// The attributes of `style:text-properties` in what a style has inside.
pub(super) fn letters_in(body: &str) -> Attrs {
    body.split_once("<style:text-properties").and_then(|b| b.1.split_once('>')).map_or(vec![], |b| attrs(b.0.trim_end_matches('/')))
}

#[cfg(test)]
#[path = "object_styles_tests.rs"]
mod tests;
