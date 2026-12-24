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
const SIDE: usize = 0;
/// From here on, only while the shape is as big.
const SIZES: usize = 14;
const NOT_PLAIN: [usize; 3] = [2, 3, 6];
const WRAP: usize = 6;
const WIDER: usize = 3;
const STRETCHED: usize = 4;
/// The place in `KEPT`.
fn place_of(n: &str) -> Option<usize> {
    // All of them are asked, for each shape: a `match` looks first at how long they are.
    Some(match n {
        "draw:textarea-horizontal-align" => 0,
        "draw:textarea-vertical-align" => 1,
        "draw:auto-grow-height" => 2,
        "draw:auto-grow-width" => 3,
        "draw:fit-to-size" => 4,
        "style:shrink-to-fit" => 5,
        "fo:wrap-option" => 6,
        "text:animation" => 7,
        "text:animation-direction" => 8,
        "text:animation-start-inside" => 9,
        "text:animation-stop-inside" => 10,
        "text:animation-repeat" => 11,
        "text:animation-delay" => 12,
        "text:animation-steps" => 13,
        "fo:min-height" => 14,
        "fo:min-width" => 15,
        _ => return None,
    })
}

/// The alignment of the shape itself, when it is not that of its paragraphs. LibreOffice looks there to know where a
/// text wider than the shape begins, and only "center" and "right" are a side for it: with "end" it is on the left.
const OWN: &str = "fo:text-align=";
/// The one that its paragraphs would give it.
pub(super) fn implied(t: &Body) -> &'static str {
    let first = t.paragraphs.first().filter(|p| p.rtl != Some(true)).and_then(|p| p.align);
    match first {
        Some(Align::Center | Align::Right) if t.paragraphs.iter().any(|p| p.align != first) => "start",
        Some(Align::Center) => "center",
        Some(Align::Right) => "right",
        _ => "start",
    }
}

/// Which letter of `state` is the alignment of the paragraphs.
const ALIGN: usize = 2;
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
/// What the styles say, the nearest one first, that `written`, what is written of the same shape, does not. `boxed`: it is a
/// text box, and not a shape.
pub(super) fn from_odf(styles: &[&El], f: &Shape, boxed: bool, own: impl FnOnce() -> Option<String>, written: impl FnOnce() -> String) -> Option<String> {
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
    if boxed {
        // LibreOffice says in every file that nothing wraps, and wraps its text boxes. One with a background is
        // written as a shape, that does as it is told.
        found[WRAP] = None;
        // One that gets wider with its text does not stretch it.
        if found[WIDER] == Some("true") && found[STRETCHED].is_some_and(stretches) {
            found[STRETCHED] = None;
        }
    }
    let loose = |t: &&Box<Body>| !boxed && t.wrap == Some(false) && !t.vertical && t.paragraphs.iter().all(|p| p.rtl != Some(true));
    let own = f.text.as_ref().filter(|t| matches!(found[SIDE], None | Some("justify")) && loose(t)).and_then(|t| {
        let own = own().and_then(|v| ["center", "right"].into_iter().find(|k| *k == v)).unwrap_or("start");
        (own != implied(t)).then_some(own)
    });
    if own.is_none() && found.iter().all(|v| v.is_none()) {
        return None;
    }
    // As LibreOffice draws nearly all of them, and as they are written here: not worth writing it to see.
    let middle = f.text.as_ref().is_none_or(|t| t.centered && t.anchor == Some(TextAnchor::Medium) && !t.vertical && t.warp.is_none());
    if middle && found[0] == Some("center") && found[1] == Some("middle") && found[2..].iter().all(|v| v.is_none()) {
        return None;
    }
    let written = written();
    let mut says = KEPT.map(|k| k.1);
    let mut parts = written.split('"');
    while let (Some(n), Some(v)) = (parts.next(), parts.next()) {
        if let Some(k) = place_of(n.trim().trim_end_matches('=')) {
            says[k] = v;
        }
    }
    let mut o = String::new();
    // When nobody says it, what is written here does as well.
    for (k, v) in found.iter().enumerate().filter_map(|(k, v)| Some((k, v.filter(|v| valid_value(v))?))) {
        if v != says[k] {
            let _ = write!(o, ";{}={v}", KEPT[k].0);
        }
    }
    if let Some(v) = own {
        let _ = write!(o, ";{OWN}{v}");
    }
    (!o.is_empty()).then(|| format!("{};{} {}{o}", state(f), f.bbox.w, f.bbox.h))
}
/// Puts it among the attributes `s` of the shape, if its text is as it was. Another alignment of its paragraphs
/// only changes the side the text is on: it is still stretched, or moves.
pub(super) fn to_odf(s: &mut String, f: &Shape) {
    let Some(v) = super::extras::get(&f.extras, FRAME) else { return };
    let mut parts = v.split(';');
    let (now, was) = (state(f), parts.next().unwrap_or(""));
    let aligned = now == was;
    if !aligned && !(now.len() == was.len() && now.bytes().zip(was.bytes()).enumerate().all(|(k, (a, b))| k == ALIGN || a == b)) {
        return;
    }
    let size: Vec<Emu> = parts.next().unwrap_or("").split(' ').filter_map(|v| v.parse().ok()).collect();
    let same = matches!(size[..], [w, h] if (w - f.bbox.w).abs() < 400 && (h - f.bbox.h).abs() < 400);
    let mut seen = [false; KEPT.len()];
    for (n, v) in parts.filter_map(|p| p.split_once('=')).filter(|p| valid_value(p.1)) {
        let Some(k) = KEPT.iter().position(|k| k.0 == n) else { continue };
        if k == SIDE && !aligned || k >= SIZES && (!same || length(v).is_none()) || std::mem::replace(&mut seen[k], true) {
            continue;
        }
        super::letters::put(s, n, v);
        // A shape whose text does not wrap is written as a box that gets wider with it once it has no background.
        if k == STRETCHED && stretches(v) && s.contains(" draw:auto-grow-width=") {
            super::letters::put(s, KEPT[WIDER].0, "false");
        }
    }
}
/// The alignment that the shape itself had, if it was another and its text is as it was.
pub(super) fn own_align(f: &Shape) -> Option<&str> {
    let mut parts = super::extras::get(&f.extras, FRAME)?.split(';');
    (parts.next() == Some(&state(f))).then(|| parts.find_map(|p| p.strip_prefix(OWN)))?
}
fn stretches(v: &str) -> bool {
    matches!(v, "true" | "all")
}

#[test]
fn each_attribute_is_in_its_place() {
    assert!(KEPT.iter().enumerate().all(|(i, k)| place_of(k.0) == Some(i)) && place_of("draw:fill").is_none());
}
