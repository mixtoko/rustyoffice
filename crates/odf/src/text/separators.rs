//! What Word has between the text and its notes when it is not its usual line: a text of its own, the
//! one that says that a note goes on in the next page, or nothing at all. ODF only has the line above
//! the footnotes (`NoteLine`): the rest goes through an ODT as an item of its settings.
use super::dom::{xml_escape, E, H};
use super::model::Doc;
use std::fmt::Write as _;

const ITEM: &str = "WordNoteSeparators";
pub(super) const KEPT: &str = "Los textos propios de Word en los separadores de las notas se guardan en ODT, pero otros programas no los enseñan.";
pub(super) const LOST: &str = "Los textos propios de Word en los separadores de las notas no se guardan en RTF.";
const PICTURES: &str = "Las imágenes de los separadores de las notas no se guardan en ODT.";
/// The note that each one is, and the sign that it usually has.
const KINDS: [(&str, &str); 3] = [("separator", "w:separator"), ("continuationSeparator", "w:continuationSeparator"), ("continuationNotice", "")];
const NOTES: [&str; 2] = ["footnote", "endnote"];
/// The most that is kept of each one.
const MAX: usize = 8000;
const MAX_VALUE: usize = 200;

/// The paragraphs of those that are not the usual ones: three of the footnotes and three of the endnotes.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Separators([[Option<String>; 3]; 2]);

/// What may be inside each element, in the order of Word. What is not here is not kept: it could name
/// another part of the file, or not be right in what is written.
#[rustfmt::skip]
const INSIDE: [(&str, &[&str]); 6] = [
    ("w:p", &["w:pPr"]),
    ("w:pPr", &["w:pBdr", "w:shd", "w:tabs", "w:bidi", "w:spacing", "w:ind", "w:jc"]),
    ("w:pBdr", &["w:top", "w:left", "w:bottom", "w:right"]),
    ("w:r", &["w:rPr"]),
    ("w:rPr", &["w:rFonts", "w:b", "w:bCs", "w:i", "w:iCs", "w:caps", "w:smallCaps", "w:strike", "w:color", "w:spacing", "w:sz", "w:szCs", "w:highlight", "w:u", "w:vertAlign", "w:rtl", "w:lang"]),
    ("w:tabs", &[]),
];

fn tag(x: &E, o: &mut String) {
    let _ = write!(o, "<{}", x.n);
    let mut said: Vec<&str> = vec![];
    for (n, v) in x.a.iter().filter(|(n, v)| n.strip_prefix("w:").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric())) && v.len() <= MAX_VALUE).take(20) {
        // A damaged file may say one twice.
        if !said.contains(&n.as_str()) {
            said.push(n);
            let _ = write!(o, " {n}=\"{}\"", xml_escape(v));
        }
    }
}
/// How a paragraph or its letters are.
fn look(x: &E, o: &mut String) {
    let of = INSIDE.iter().find(|i| i.0 == x.n).map_or(&[][..], |i| i.1);
    let mut v = String::new();
    of.iter().filter_map(|n| x.child(n)).for_each(|c| look(c, &mut v));
    if x.is("w:tabs") {
        for t in x.children("w:tab").take(50) {
            tag(t, &mut v);
            v.push_str("/>");
        }
    }
    // Those that only have others inside say nothing without them.
    if v.is_empty() && (!of.is_empty() || x.is("w:tabs")) {
        return;
    }
    tag(x, o);
    if v.is_empty() {
        o.push_str("/>");
    } else {
        let _ = write!(o, ">{v}</{}>", x.n);
    }
}
/// The runs of a paragraph, also those inside a link, a control or a tracked insertion.
fn runs(p: &E, deep: usize, o: &mut String) {
    for x in p.elems() {
        match x.n.as_str() {
            "w:r" => {
                o.push_str("<w:r>");
                x.child("w:rPr").into_iter().for_each(|c| look(c, o));
                for c in x.elems() {
                    match c.n.as_str() {
                        "w:t" => {
                            let _ = write!(o, "<w:t xml:space=\"preserve\">{}</w:t>", xml_escape(&c.text()));
                        }
                        "w:tab" | "w:br" | "w:cr" | "w:noBreakHyphen" | "w:softHyphen" | "w:separator" | "w:continuationSeparator" => {
                            let _ = write!(o, "<{}/>", c.n);
                        }
                        "w:sym" => {
                            tag(c, o);
                            o.push_str("/>");
                        }
                        _ => {}
                    }
                }
                o.push_str("</w:r>");
            }
            "w:hyperlink" | "w:ins" | "w:moveTo" | "w:smartTag" | "w:customXml" | "w:sdt" | "w:sdtContent" | "w:fldSimple" if deep < 8 => runs(x, deep + 1, o),
            _ => {}
        }
    }
}
fn paragraphs(n: &E) -> Option<String> {
    let mut o = String::new();
    for p in n.children("w:p") {
        o.push_str("<w:p>");
        p.child("w:pPr").into_iter().for_each(|c| look(c, &mut o));
        runs(p, 0, &mut o);
        o.push_str("</w:p>");
        if o.len() > MAX {
            return None;
        }
    }
    (!o.is_empty()).then_some(o)
}
fn any(e: &E, f: &dyn Fn(&E) -> bool) -> bool {
    let mut left = vec![e];
    while let Some(x) = left.pop() {
        if f(x) {
            return true;
        }
        left.extend(x.elems());
    }
    false
}
fn has_text(n: &E) -> bool {
    any(n, &|x| x.is("w:sym") || x.is("w:t") && !x.text().trim().is_empty())
}

/// Of `w:footnotes` and `w:endnotes`; `endnotes` says which.
pub fn from_docx(notes: &E, endnotes: bool, d: &mut Doc) {
    for (k, (kind, sign)) in KINDS.iter().enumerate() {
        let Some(n) = notes.elems().find(|n| n.attr("w:type") == Some(kind)) else { continue };
        let texts = has_text(n);
        if any(n, &|x| matches!(x.n.as_str(), "w:drawing" | "w:pict" | "w:object")) {
            d.warn(PICTURES);
        }
        // The line above the footnotes is another thing, that an ODT has.
        let without = !sign.is_empty() && (endnotes || k > 0) && !any(n, &|x| x.is(sign));
        if !texts && !without {
            continue;
        }
        d.separators.0[endnotes as usize][k] = paragraphs(n);
        if texts {
            d.warn(if d.separators.0[endnotes as usize][k].is_some() { KEPT } else { TOO_LONG });
        }
    }
}
const TOO_LONG: &str = "Algún separador de las notas es demasiado largo y no se guarda en ODT.";

impl Separators {
    pub fn any(&self, endnotes: bool) -> bool {
        self.0[endnotes as usize].iter().any(|s| s.is_some())
    }
    /// The special notes at the beginning of their part: `line` is the one of the footnotes, as the document has
    /// it, and `free` a number that no note has.
    pub fn docx(&self, endnotes: bool, line: &str, free: u32) -> String {
        let (own, tag) = (&self.0[endnotes as usize], NOTES[endnotes as usize]);
        let usual = [line, "<w:p><w:r><w:continuationSeparator/></w:r></w:p>"];
        let mut o = String::new();
        for (k, line) in usual.iter().enumerate() {
            let _ = write!(o, "<w:{tag} w:type=\"{}\" w:id=\"{}\">{}</w:{tag}>", KINDS[k].0, k as i32 - 1, own[k].as_deref().unwrap_or(line));
        }
        if let Some(x) = &own[2] {
            let _ = write!(o, "<w:{tag} w:type=\"{}\" w:id=\"{free}\">{x}</w:{tag}>", KINDS[2].0);
        }
        o
    }
    /// The same ones in the settings.
    pub fn docx_settings(&self, endnotes: bool, free: u32) -> String {
        let tag = NOTES[endnotes as usize];
        let more = if self.0[endnotes as usize][2].is_some() { format!("<w:{tag} w:id=\"{free}\"/>") } else { String::new() };
        format!("<w:{tag} w:id=\"-1\"/><w:{tag} w:id=\"0\"/>{more}")
    }
    /// The item of the settings of an ODT.
    pub fn odt(&self) -> String {
        let mut o = String::new();
        for (tag, own) in NOTES.iter().zip(&self.0) {
            for ((kind, _), x) in KINDS.iter().zip(own).filter_map(|(k, x)| Some((k, x.as_ref()?))) {
                let _ = write!(o, "<w:{tag} w:type=\"{kind}\">{x}</w:{tag}>");
            }
        }
        if o.is_empty() { o } else { format!("<config:config-item config:name=\"{ITEM}\" config:type=\"string\">{}</config:config-item>", xml_escape(&o)) }
    }
    /// Read as if it were of a DOCX: a file can have anything written in there.
    pub fn from_odt(item: &dyn Fn(&str) -> Option<String>) -> Separators {
        let mut o = Separators::default();
        let Some(s) = item(ITEM).filter(|s| s.len() < 20 * MAX) else { return o };
        let whole = format!("<x xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{}</x>", ooxml::xml::unescape(s.as_bytes()));
        let Ok(x) = super::dom::read(whole.as_bytes()) else { return o };
        for (tag, own) in NOTES.iter().zip(&mut o.0) {
            let of: Vec<&E> = x.h.iter().filter_map(|h| if let H::E(e) = h { Some(e) } else { None }).filter(|e| e.n.strip_prefix("w:") == Some(tag)).collect();
            for ((kind, _), to) in KINDS.iter().zip(own) {
                *to = of.iter().find(|n| n.attr("w:type") == Some(kind)).and_then(|n| paragraphs(n));
            }
        }
        o
    }
}

#[cfg(test)]
#[path = "separators_tests.rs"]
mod tests;
