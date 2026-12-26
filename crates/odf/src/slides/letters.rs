//! What ODF says of letters and neither OOXML nor the rest of this program has: how wide they are,
//! relief, emphasis marks, lines over them. It goes along with each run, in an extension of its
//! `a:rPr`, and what of it is known is painted.
use super::dom::xml_escape;
use super::extras::URI;
use super::model::Char;
use ooxml::xml::Node;
use std::fmt::Write as _;

/// Each attribute of `style:text-properties` and its value when it says nothing.
const KEPT: [(&str, &str); 17] = [
    ("style:text-scale", "100%"),
    ("style:letter-kerning", "true"),
    ("style:font-relief", "none"),
    ("style:text-emphasize", "none"),
    ("style:text-blinking", "false"),
    ("style:text-overline-style", "none"),
    // Only with the one before.
    ("style:text-overline-type", "single"),
    ("style:text-overline-width", "auto"),
    ("style:text-overline-color", "font-color"),
    ("style:text-overline-mode", "continuous"),
    // Only of letters struck through.
    ("style:text-line-through-text", ""),
    ("style:text-line-through-width", "auto"),
    ("style:text-line-through-mode", "continuous"),
    // These are also said, with less detail, by the rest of the letter.
    ("style:text-underline-mode", "continuous"),
    ("style:text-position", "0% 100%"),
    ("fo:font-weight", "normal"),
    ("fo:text-transform", "none"),
];
const MARK: usize = 10;
/// The value with which an attribute of these says nothing.
pub(super) fn usual(k: &str) -> Option<&'static str> {
    KEPT.iter().find(|u| u.0 == k).map(|u| u.1)
}

fn valid(k: usize, v: &str) -> bool {
    if k == MARK {
        return v.chars().count() == 1 && !v.contains([';', '=']) && !v.contains(char::is_control);
    }
    valid_value(v)
}
pub(super) fn valid_value(v: &str) -> bool {
    !v.is_empty() && v.len() <= 40 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b" %-.#".contains(&b))
}
/// Writes an attribute among others, instead of the one of that name.
pub(super) fn put(s: &mut String, name: &str, v: &str) {
    let start = format!(" {name}=\"");
    if let Some(a) = s.find(&start) {
        let end = s[a + start.len()..].find('"').map_or(s.len(), |e| a + start.len() + e + 1);
        s.replace_range(a..end, "");
    }
    let _ = write!(s, "{start}{}\"", xml_escape(v));
}

/// `name=value;...` of what `prop` finds, if there is something. `c` is the rest of the letter.
pub(super) fn from_odf<'a>(prop: impl Fn(&str) -> Option<&'a str>, c: &Char) -> Option<Box<str>> {
    let mut o = String::new();
    for (k, (name, usual)) in KEPT.iter().enumerate() {
        // Before looking for it in all the styles: it is done for every run.
        let may = match k {
            6..=9 => o.contains("overline-style"),
            10..=12 => c.strike.is_some_and(|s| s > 0),
            13 => c.underline.is_some_and(|u| u.kind.is_some_and(|k| k != "words")),
            14 => c.base.is_some_and(|b| b != 0),
            15 => c.bold.is_some(),
            16 => c.caps == Some(0),
            _ => true,
        };
        if !may {
            continue;
        }
        let Some(v) = prop(name).map(str::trim).filter(|v| v != usual && valid(k, v)) else { continue };
        let says = match k {
            15 => !matches!(v, "bold" | "400" | "700"),
            16 => matches!(v, "lowercase" | "capitalize"),
            _ => true,
        };
        if says {
            let _ = write!(o, "{}{name}={v}", if o.is_empty() { "" } else { ";" });
        }
    }
    (!o.is_empty()).then(|| o.into())
}
fn read(v: &str) -> impl Iterator<Item = (usize, &str)> {
    v.split(';').filter_map(|p| p.split_once('=')).filter_map(|(n, v)| Some((KEPT.iter().position(|k| k.0 == n)?, v))).filter(|(k, v)| valid(*k, v))
}
/// Puts it among the attributes `s` of a letter, unless they say something else now.
pub(super) fn to_odf(s: &mut String, c: &Char) {
    let Some(v) = &c.more else { return };
    let mut seen = [false; KEPT.len()];
    for (k, v) in read(v) {
        let still = match k {
            10..=12 => c.strike.is_some_and(|s| s > 0),
            13 => c.underline.is_some_and(|u| u.kind.is_some_and(|k| k != "words")),
            14 => c.base.is_some_and(|b| super::read_odp::rise(v) == b),
            15 => c.bold == Some(super::read_odp::is_bold(v)),
            16 => c.caps == Some(0),
            _ => true,
        };
        if !still || std::mem::replace(&mut seen[k], true) {
            continue;
        }
        put(s, KEPT[k].0, v);
    }
}
/// The extension of the `a:rPr`.
pub(super) fn to_pptx(c: &Char) -> String {
    c.more.as_ref().map_or(String::new(), |v| format!("<a:extLst><a:ext uri=\"{URI}\"><ro:odf xmlns:ro=\"{URI}\" letters=\"{}\"/></a:ext></a:extLst>", xml_escape(v)))
}
pub(super) fn from_pptx(r: &Node) -> Option<Box<str>> {
    let v = r.child("extLst")?.all_items("ext").find(|e| e.attr("uri") == Some(URI))?.child("odf")?.attr("letters")?;
    (v.len() <= 1000 && read(v).next().is_some()).then(|| v.into())
}
