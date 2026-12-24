//! The text that LibreOffice puts along the outline of a shape ("Fontwork" of the text, older than the shapes of
//! its gallery): `drawooo:fontwork-…` in its style. Nothing in OOXML is like it: it goes along with the shape
//! (`extras::CURVED`), which `presentation::along` draws.
use super::dom::El;
use super::extras::CURVED;
use super::letters::valid_value;
use super::model::{Emu, Shape};
use super::read_odp::length;

/// What an attribute may say: one of some words, a colour or a percentage, or a length.
enum Says {
    One(&'static [&'static str]),
    Text,
    Length,
}
const YES: Says = Says::One(&["true", "false"]);
/// The rest of the name of each one, and what it may say. The first one has to be there.
const KEPT: [(&str, Says); 12] = [
    (
        "style",
        Says::One(&["rotate", "upright", "slant-x", "slant-y"]),
    ),
    (
        "adjust",
        Says::One(&["left", "right", "autosize", "center"]),
    ),
    ("distance", Says::Length),
    ("start", Says::Length),
    ("mirror", YES),
    ("outline", YES),
    ("hide-form", YES),
    // In LibreOffice "normal" is none, "slant" one that is only moved, and "none" a slanted one.
    ("shadow", Says::One(&["normal", "slant", "none"])),
    ("shadow-color", Says::Text),
    ("shadow-transparence", Says::Text),
    ("shadow-offset-x", Says::Length),
    ("shadow-offset-y", Says::Length),
];
const PREFIX: &str = "drawooo:fontwork-";

/// What the styles say, the nearest one first: `name=value;…`, with the lengths in EMU.
pub(super) fn from_odf(styles: &[&El]) -> Option<String> {
    let mut found: [Option<&str>; KEPT.len()] = [None; KEPT.len()];
    for p in styles.iter().flat_map(|e| {
        e.elems().filter(|p| {
            matches!(
                &*p.n,
                "style:graphic-properties" | "loext:graphic-properties"
            )
        })
    }) {
        for (n, v) in p.a.iter().filter(|a| a.0.starts_with(PREFIX)) {
            if let Some(k) = KEPT.iter().position(|k| k.0 == &n[PREFIX.len()..]) {
                found[k] = found[k].or(Some(v.trim()));
            }
        }
    }
    let said = |(k, v): (usize, &str)| {
        let v = match KEPT[k].1 {
            Says::One(some) => some.contains(&v).then(|| v.to_string()),
            Says::Text => valid_value(v).then(|| v.to_string()),
            Says::Length => length(v).map(|v| v.to_string()),
        }?;
        Some(format!("{}={v}", KEPT[k].0))
    };
    said((0, found[0]?))?;
    Some(
        found
            .iter()
            .enumerate()
            .filter_map(|(k, v)| said((k, (*v)?)))
            .collect::<Vec<_>>()
            .join(";"),
    )
}
/// Puts it among the attributes `s` of the shape.
pub(super) fn to_odf(s: &mut String, f: &Shape) {
    let Some(v) = super::extras::get(&f.extras, CURVED).filter(|_| f.text.is_some()) else {
        return;
    };
    for (n, v) in v
        .split(';')
        .filter_map(|p| p.split_once('='))
        .filter(|p| valid_value(p.1))
    {
        let Some(k) = KEPT.iter().find(|k| k.0 == n) else {
            continue;
        };
        let v = match (&k.1, v.parse::<Emu>()) {
            (Says::Length, Ok(v)) => super::write_odp::cm(v),
            (Says::Length, _) => continue,
            _ => v.to_string(),
        };
        super::letters::put(s, &format!("{PREFIX}{n}"), &v);
    }
}
