//! What ODF says of where the text of a shape goes and this program has no use for, or would say in
//! another way: that it is stretched to its box, that it moves, how small its box may get. It goes
//! along with the shape, with what was known of its text, and is said again while that is the same.
use super::extras::FRAME;
use super::dom::El;
use super::letters::valid_value;
use super::model::*;
use super::read_odp::length;
use std::fmt::Write as _;

/// Attributes of `style:graphic-properties`, and what they are when nobody says them.
const KEPT: [(&str, &str); 16] = [
    ("draw:textarea-horizontal-align", "justify"),
    ("draw:textarea-vertical-align", "top"),
    ("draw:auto-grow-height", "true"),
    ("draw:auto-grow-width", "false"),
    ("draw:fit-to-size", "false"),
    ("style:shrink-to-fit", "false"),
    ("fo:wrap-option", "wrap"),
    ("text:animation", "none"),
    ("text:animation-direction", "left"),
    ("text:animation-start-inside", "false"),
    ("text:animation-stop-inside", "false"),
    ("text:animation-repeat", "0"),
    ("text:animation-delay", "P0D"),
    ("text:animation-steps", "0cm"),
    ("fo:min-height", "0cm"),
    ("fo:min-width", "0cm"),
];
/// From here on, only while the shape is as big.
const SIZES: usize = 14;
const NOT_PLAIN: [usize; 3] = [2, 3, 6];
fn place_of(n: &str) -> Option<usize> {
    // Most attributes are of something else.
    matches!(n.as_bytes(), [b'd', b'r', b'a', b'w', b':', b't' | b'a' | b'f', ..] | [b's', b't', b'y', b'l', b'e', b':', b's', ..] | [b'f', b'o', b':', b'w' | b'm', ..] | [b't', b'e', b'x', b't', b':', ..]).then(|| KEPT.iter().position(|k| k.0 == n)).flatten()
}

/// What is known of the text, to see if it has changed.
fn state(f: &Shape) -> String {
    let Some(t) = &f.text else { return "-".into() };
    let anchor = match t.anchor {
        None | Some(TextAnchor::Top) => 't',
        Some(TextAnchor::Medium) => 'm',
        Some(TextAnchor::Bottom) => 'b',
    };
    let fitting = match t.fitting {
        Some(Wrap::Shrink(..)) => 's',
        Some(Wrap::Shape) => 'g',
        _ => 'n',
    };
    let align = match t.paragraphs.first().and_then(|p| p.align) {
        None | Some(Align::Left) => 'l',
        Some(Align::Center) => 'c',
        Some(Align::Right) => 'r',
        Some(_) => 'j',
    };
    format!("{anchor}{fitting}{align}{}{}{}", t.centered as u8, (t.wrap == Some(false)) as u8, t.vertical as u8)
}
/// The value of an attribute among those of an element.
fn said<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let start = format!(" {name}=\"");
    let a = attrs.find(&start)? + start.len();
    attrs[a..].split('"').next()
}
/// What the styles say, the nearest one first, that `written`, what is written of the same shape, does not.
pub(super) fn from_odf(styles: &[&El], f: &Shape, written: impl FnOnce() -> String) -> Option<String> {
    let mut found = [None; KEPT.len()];
    // In one go: there are many attributes, and a deck has thousands of shapes.
    for p in styles.iter().flat_map(|e| e.elems().filter(|p| matches!(&*p.n, "style:graphic-properties" | "loext:graphic-properties"))) {
        for (n, v) in &p.a {
            if let Some(k) = place_of(n) {
                found[k] = found[k].or(Some(v.trim()));
            }
        }
    }
    if super::extras::get(&f.extras, super::extras::PLAIN).is_some() {
        // The oldest shapes neither wrap their text nor grow with it, whatever they say.
        NOT_PLAIN.iter().for_each(|k| found[*k] = None);
    }
    if found.iter().all(|v| v.is_none()) {
        return None;
    }
    let written = written();
    let mut o = String::new();
    // When nobody says it, what is written here does as well.
    for (v, (name, usual)) in found.iter().zip(KEPT).filter_map(|(v, k)| Some((v.filter(|v| valid_value(v))?, k))) {
        if v != said(&written, name).unwrap_or(usual) {
            let _ = write!(o, ";{name}={v}");
        }
    }
    (!o.is_empty()).then(|| format!("{};{} {}{o}", state(f), f.bbox.w, f.bbox.h))
}
/// Puts it among the attributes `s` of the shape, if its text is as it was.
pub(super) fn to_odf(s: &mut String, f: &Shape) {
    let Some(v) = super::extras::get(&f.extras, FRAME) else { return };
    let mut parts = v.split(';');
    if parts.next() != Some(&state(f)) {
        return;
    }
    let size: Vec<Emu> = parts.next().unwrap_or("").split(' ').filter_map(|v| v.parse().ok()).collect();
    let same = matches!(size[..], [w, h] if (w - f.bbox.w).abs() < 400 && (h - f.bbox.h).abs() < 400);
    let mut seen = [false; KEPT.len()];
    for (n, v) in parts.filter_map(|p| p.split_once('=')).filter(|p| valid_value(p.1)) {
        let Some(k) = KEPT.iter().position(|k| k.0 == n) else { continue };
        if k >= SIZES && (!same || length(v).is_none()) || std::mem::replace(&mut seen[k], true) {
            continue;
        }
        super::letters::put(s, n, v);
    }
}
