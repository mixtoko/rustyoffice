//! What ODF says of a dimension line and is not drawn here: it goes along with the shape while its look is
//! the one that was read.
use super::dom::{El, Node};
use super::extras::{BESIDE, FIGURES, MEASURED};
use super::letters::{put, valid_value};
use super::model::{Char, Color, Shape, Under};
use ooxml::drawing_scale::{MeasureLetters, Unit};
use std::io::{Read, Seek};

/// What is said of them in a file of Office.
pub const ONLY_HERE: &str = "en un PPTX las líneas de cota solo tienen su medida en este programa: en los demás son flechas sin cifra";
pub const LEAN_ONLY_HERE: &str = "en un PPTX la inclinación de las imágenes solo la enseña este programa: en los demás salen derechas";
/// The attribute that says each in an extension of ours, and what is said of it.
const SAID: [(&[u8], &str); 2] = [(b" measure=\"", ONLY_HERE), (b" leans=\"", LEAN_ONLY_HERE)];
/// What the slides of a PPTX have and other programs do not see.
pub fn any_in_pptx(b: &[u8]) -> Vec<&'static str> {
    ooxml::archive(b).map(|mut z| told(any_in(&mut z, &[]))).unwrap_or_default()
}
/// The same, but for what there was `before` too.
pub fn first_in_pptx(b: &[u8], before: &std::path::Path) -> Vec<&'static str> {
    let (Ok(mut now), before) = (ooxml::archive(b), std::fs::File::open(before).map(zip::ZipArchive::new)) else { return vec![] };
    let Ok(Ok(mut before)) = before else { return told(any_in(&mut now, &[])) };
    // The slides that are as they were have nothing new, and almost all are: they are not read.
    let there: Vec<(u32, u64)> = slides(&before).into_iter().filter_map(|k| before.by_index_raw(k).ok().map(|p| (p.crc32(), p.size()))).collect();
    let now = any_in(&mut now, &there);
    if now == [false; 2] {
        return vec![];
    }
    let had = any_in(&mut before, &[]);
    told([0, 1].map(|k| now[k] && !had[k]))
}
fn told(any: [bool; 2]) -> Vec<&'static str> {
    SAID.iter().zip(any).filter(|x| x.1).map(|x| x.0 .1).collect()
}
fn slides<R: Read + Seek>(z: &zip::ZipArchive<R>) -> Vec<usize> {
    (0..z.len()).filter(|k| z.name_for_index(*k).is_some_and(|n| n.is_ok_and(|n| n.starts_with("ppt/slides/") && n.ends_with(".xml")))).collect()
}
/// Looks in the slides that are not among those `known`.
fn any_in<R: Read + Seek>(z: &mut zip::ZipArchive<R>, known: &[(u32, u64)]) -> [bool; 2] {
    let mut any = [false; 2];
    for k in slides(z) {
        if !known.is_empty() && z.by_index_raw(k).is_ok_and(|p| known.contains(&(p.crc32(), p.size()))) {
            continue;
        }
        let mut x = vec![];
        let read = z.by_index(k).is_ok_and(|p| p.take(MOST).read_to_end(&mut x).is_ok());
        if read && memchr::memmem::find(&x, b"urn:rustyoffice:odf").is_some() {
            any.iter_mut().zip(SAID).for_each(|(a, s)| *a |= memchr::memmem::find(&x, s.0).is_some());
        }
    }
    any
}
/// Bytes looked at in each slide.
const MOST: u64 = 256 << 20;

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

const AUTOMATIC: &str = "automatic";

/// The letters of the length, unless they are those of here: small ones in the colour of the `line`.
pub(super) fn letters_from_odf(c: &Char, line: u32) -> Option<String> {
    let has = |v: Option<bool>| v == Some(true);
    let l = MeasureLetters {
        size: c.size.unwrap_or(18.),
        bold: has(c.bold),
        italic: has(c.italic),
        underlined: c.underline.is_some_and(|u| u.kind.is_some()),
        struck: c.strike.is_some_and(|s| s > 0),
        capitals: c.caps == Some(1),
        outline: has(c.outline),
        shadow: has(c.shadow),
        color: c.color.as_ref().map(|c| c.rgb & 0xFF_FFFF),
        background: c.fill,
        font: c.font.clone().unwrap_or_default(),
    };
    (l != MeasureLetters::usual(line)).then(|| l.written())
}
/// The letters to write it with: as they are drawn here if nothing is said.
pub(super) fn letters(f: &Shape) -> Char {
    let line = f.line.as_ref().and_then(|l| l.color.as_ref()).map_or(0, |c| c.rgb & 0xFF_FFFF);
    let l = super::extras::get(&f.extras, FIGURES).and_then(MeasureLetters::read).unwrap_or_else(|| MeasureLetters::usual(line));
    Char {
        size: Some(l.size),
        bold: Some(l.bold),
        italic: Some(l.italic),
        underline: l.underlined.then_some(Under { kind: Some("sng"), color: None }),
        strike: l.struck.then_some(1),
        caps: l.capitals.then_some(1),
        outline: l.outline.then_some(true),
        shadow: l.shadow.then_some(true),
        color: l.color.map(Color::from_rgb),
        fill: l.background,
        font: Some(l.font).filter(|f| !f.is_empty()),
        ..Default::default()
    }
}

/// What is written beside the length, with it said as `LENGTH`; or instead of it, without.
pub(super) fn words_from_odf(e: &El) -> Option<String> {
    fn walk(e: &El, o: &mut String) {
        for n in &e.h {
            match n {
                Node::T(t) => t.chars().for_each(|c| match c {
                    LENGTH | PARAGRAPH => {}
                    ' ' | '\t' | '\n' | '\r' if o.ends_with([' ', PARAGRAPH]) || o.is_empty() => {}
                    ' ' | '\t' | '\n' | '\r' => o.push(' '),
                    c => o.push(c),
                }),
                Node::E(x) if x.is("text:measure") => o.push(LENGTH),
                Node::E(x) if x.is("text:s") => o.extend(std::iter::repeat_n(' ', x.attr("text:c").and_then(|c| c.parse().ok()).unwrap_or(1).min(100))),
                Node::E(x) if x.is("text:tab") || x.is("text:line-break") => o.push(' '),
                Node::E(x) => walk(x, o),
            }
        }
    }
    let mut o = String::new();
    for (k, p) in e.h.iter().filter_map(|n| if let Node::E(p) = n { Some(p) } else { None }).filter(|p| p.is("text:p")).enumerate() {
        if k > 0 {
            o.push(PARAGRAPH);
        }
        walk(p, &mut o);
        if o.len() > MOST_WORDS {
            return None;
        }
    }
    // The number and its unit are two fields, with a blank between them: they are said again.
    if let (Some(a), Some(b)) = (o.find(LENGTH), o.rfind(LENGTH)) {
        let between = o[a..b].replace(LENGTH, "");
        o.replace_range(a..b + LENGTH.len_utf8(), &(LENGTH.to_string() + between.trim()));
    }
    (!o.replace(LENGTH, "").trim().is_empty()).then_some(o)
}
/// The paragraphs of the length: `field` is how it is said.
pub(super) fn words_to_odf(f: &Shape, field: &str) -> String {
    let words = super::extras::get(&f.extras, BESIDE).unwrap_or("\u{2063}");
    words.split(PARAGRAPH).map(|p| format!("<text:p>{}</text:p>", p.split(LENGTH).enumerate().map(|(k, t)| super::write_odp::odf_text(t, &mut (k == 0))).collect::<Vec<_>>().join(field))).collect()
}
const LENGTH: char = ooxml::drawing_scale::LENGTH;
const PARAGRAPH: char = '\u{2029}';
const MOST_WORDS: usize = 1000;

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
            // One that does not say it goes as LibreOffice is set.
            "draw:unit" => v.or(Some(AUTOMATIC)).filter(|v| Unit::read(v).is_none()),
            "draw:line-distance" => below.then(|| v.unwrap_or("0.8cm")),
            _ => v,
        };
        if let Some(v) = v.filter(|v| valid_value(v)) {
            o += &format!(";{k}={v}");
        }
    }
    (o.len() > look.len()).then_some(o)
}
/// `unit` is the one it is shown in.
pub(super) fn to_odf(g: &mut String, f: &Shape, look: &str, unit: Unit) {
    let Some((had, kept)) = super::extras::get(&f.extras, MEASURED).and_then(|v| v.split_once(';')) else { return };
    if had != look {
        return;
    }
    for (k, v) in kept.split(';').filter_map(|p| p.split_once('=')).filter(|p| KEPT.contains(&p.0) && valid_value(p.1)).take(KEPT.len()) {
        // Read in centimetres: in another one, somebody chose it.
        if (k, v) != ("draw:unit", AUTOMATIC) || unit == Unit::default() {
            put(g, k, v);
        }
    }
}
