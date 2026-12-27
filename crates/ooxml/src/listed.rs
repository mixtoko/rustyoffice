//! The objects of a page, a sheet or a slide as a list shows them: what they are called, what they
//! are and whether they are hidden.
use crate::tree::Elem;

/// Characters of the text of an object in the list.
const MAX_TEXT: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Text,
    Shape,
    Line,
    Picture,
    Table,
    Chart,
    Group,
    Other,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub id: u32,
    pub name: String,
    /// How its text starts.
    pub text: String,
    pub kind: ObjectKind,
    pub hidden: bool,
}

pub fn is_on(v: Option<String>) -> bool {
    v.is_some_and(|v| matches!(v.as_str(), "1" | "true" | "on"))
}
/// Whether what names a drawing (`cNvPr`, `docPr`) hides it.
pub fn is_hidden(names: Option<&Elem>) -> bool {
    is_on(names.and_then(|c| c.attr("hidden")))
}
pub fn hide(names: &mut Elem, on: bool) {
    if on { names.set_attr("hidden", "1") } else { names.remove_attr("hidden") }
}
/// What a drawing is, in any of the three programs.
pub fn kind_of(f: &Elem) -> ObjectKind {
    let boxed = |n: Option<&Elem>| is_on(n.and_then(|c| c.attr("txBox")));
    let lies = || f.child("spPr").and_then(|s| s.child("prstGeom")).and_then(|g| g.attr("prst")).is_some_and(|p| crate::shapes::is_line(&p));
    match f.local() {
        "pic" => ObjectKind::Picture,
        "grpSp" | "wgp" | "wpc" => ObjectKind::Group,
        "cxnSp" => ObjectKind::Line,
        "chart" => ObjectKind::Chart,
        "graphicFrame" => match f.child("graphic").and_then(|g| g.child("graphicData")) {
            Some(d) if d.child("tbl").is_some() => ObjectKind::Table,
            Some(d) if d.child("chart").is_some() => ObjectKind::Chart,
            _ => ObjectKind::Other,
        },
        "sp" => {
            let nv = f.child("nvSpPr");
            let holder = nv.and_then(|n| n.child("nvPr")).is_some_and(|n| n.child("ph").is_some());
            if holder || boxed(nv.and_then(|n| n.child("cNvSpPr"))) { ObjectKind::Text } else { ObjectKind::Shape }
        }
        "wsp" if boxed(f.child("cNvSpPr")) => ObjectKind::Text,
        "wsp" if f.child("cNvCnPr").is_some() || lies() => ObjectKind::Line,
        "wsp" => ObjectKind::Shape,
        _ => ObjectKind::Other,
    }
}
/// How the text of a drawing starts, with its paragraphs one after the other.
pub fn start_of_text(f: &Elem) -> String {
    let mut o = String::new();
    let body = f.child("txBody").or_else(|| f.child("txbx").and_then(|t| t.child("txbxContent")));
    for p in body.into_iter().flat_map(|b| b.elems()).filter(|e| e.is("p")) {
        if !o.is_empty() {
            o.push(' ');
        }
        p.walk(&mut |e| {
            if e.is("t") && o.len() < 4 * MAX_TEXT {
                o += &e.text();
            }
        });
        if o.len() >= 4 * MAX_TEXT {
            break;
        }
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect()
}
