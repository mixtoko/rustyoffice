//! What ODF says of a dimension line and is not drawn here: it goes along with the shape while its look is
//! the one that was read.
use super::extras::MEASURED;
use super::letters::{put, valid_value};
use super::model::Shape;
use ooxml::drawing_scale::Unit;

const KEPT: [&str; 10] = [
    "draw:placing",
    "draw:guide-overhang",
    "draw:guide-distance",
    "draw:start-guide",
    "draw:end-guide",
    "draw:measure-align",
    "draw:measure-vertical-align",
    "draw:parallel",
    "draw:unit",
    "draw:line-distance",
];

/// Whether the line goes on the other side of the points it measures.
pub(super) fn is_below<'a>(prop: impl Fn(&str) -> Option<&'a str>) -> bool {
    prop("draw:placing") == Some("below")
}
/// `look` is how the length is said here (`measure`).
pub(super) fn from_odf<'a>(prop: impl Fn(&str) -> Option<&'a str>, look: &str) -> Option<String> {
    let below = is_below(&prop);
    let mut o = look.to_string();
    for k in KEPT {
        let v = prop(k).map(str::trim);
        let v = match k {
            // It chooses the place itself unless it is told.
            "draw:measure-vertical-align" => v.or(Some("automatic")).filter(|v| *v == "automatic"),
            "draw:unit" => v.filter(|v| Unit::read(v).is_none()),
            "draw:line-distance" => below.then(|| v.unwrap_or("0.8cm")),
            _ => v,
        };
        if let Some(v) = v.filter(|v| valid_value(v)) {
            o += &format!(";{k}={v}");
        }
    }
    (o.len() > look.len()).then_some(o)
}
pub(super) fn to_odf(g: &mut String, f: &Shape, look: &str) {
    let Some((had, kept)) = super::extras::get(&f.extras, MEASURED).and_then(|v| v.split_once(';')) else { return };
    if had != look {
        return;
    }
    for (k, v) in kept.split(';').filter_map(|p| p.split_once('=')).filter(|p| KEPT.contains(&p.0) && valid_value(p.1)).take(KEPT.len()) {
        put(g, k, v);
    }
}
