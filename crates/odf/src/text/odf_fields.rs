//! Fields of OpenDocument that Word does not have (a date some days from now, the variables of a
//! text, details of the sender…): kept in one that Word does not touch, with the text they show.
use super::dom::{xml_escape, E};
use ooxml::word_fields::{odf_field, words_up_to, ODF_FIELD as KEPT, ODF_UNSEEN as INSIDE, ODF_WORDS as MAX_WORDS};
use std::fmt::Write;

/// Longest instruction read, and how many things it says.
const MAX: usize = 16 << 10;

/// The elements, and whether the text inside is not what is seen.
const ELEMENTS: [(&str, bool); 50] = [
    ("text:date", false),
    ("text:time", false),
    ("text:page-number", false),
    ("text:page-count", false),
    ("text:author-name", false),
    ("text:author-initials", false),
    ("text:file-name", false),
    ("text:chapter", false),
    ("text:paragraph-count", false),
    ("text:table-count", false),
    ("text:image-count", false),
    ("text:object-count", false),
    ("text:template-name", false),
    ("text:printed-by", false),
    ("text:print-date", false),
    ("text:print-time", false),
    ("text:hidden-text", false),
    ("text:hidden-paragraph", false),
    ("text:text-input", false),
    ("text:drop-down", false),
    ("text:script", true),
    ("text:variable-set", false),
    ("text:variable-get", false),
    ("text:variable-input", false),
    ("text:expression", false),
    ("text:page-variable-set", false),
    ("text:page-variable-get", false),
    ("text:page-continuation", false),
    ("text:database-name", false),
    ("text:database-row-number", false),
    ("text:database-row-select", true),
    ("text:placeholder", false),
    ("text:title", false),
    ("text:subject", false),
    ("text:bookmark-ref", false),
    // Those of the user of LibreOffice, which are not the ones of whoever wrote the file: without
    // them it shows nothing.
    ("text:sender-company", true),
    ("text:sender-firstname", true),
    ("text:sender-lastname", true),
    ("text:sender-initials", true),
    ("text:sender-street", true),
    ("text:sender-country", true),
    ("text:sender-postal-code", true),
    ("text:sender-city", true),
    ("text:sender-title", true),
    ("text:sender-position", true),
    ("text:sender-email", true),
    ("text:sender-phone-private", true),
    ("text:sender-phone-work", true),
    ("text:sender-fax", true),
    ("text:sender-state-or-province", true),
];
const ATTRIBUTES: [&str; 40] = [
    "text:date-value", "text:time-value", "text:date-adjust", "text:time-adjust", "text:fixed", "text:select-page", "text:page-adjust", "style:num-format", "style:num-letter-sync", "text:display",
    "text:outline-level", "text:condition", "text:string-value", "text:is-hidden", "text:description", "text:name", "text:help", "text:hint", "text:formula", "office:value-type", "office:value",
    "office:string-value", "office:date-value", "office:time-value", "office:boolean-value", "office:currency", "text:reference-format", "text:ref-name", "text:table-name", "text:table-type",
    "text:database-name", "text:value", "text:active", "text:row-number", "text:placeholder-type", "script:language", FORMAT, PICTURE, INSIDE, LABEL,
];
/// The code of its number format, and the picture of its date.
pub const FORMAT: &str = "ro:format";
pub const PICTURE: &str = "ro:picture";
/// The text inside, when it is not seen.
/// One of its choices; the one after `*` is the chosen one.
const LABEL: &str = "ro:label";

#[derive(Clone, Debug, PartialEq)]
pub struct OdfField {
    pub element: &'static str,
    pub attrs: Vec<(&'static str, String)>,
}

impl OdfField {
    /// `e`, if it is one that has nothing like it in Word, and what is seen of it.
    pub fn read(e: &E) -> Option<(OdfField, String)> {
        let is = |k: &str, v: &str| e.attr(k) == Some(v);
        let own = match e.n.as_str() {
            "text:date" | "text:time" => is("text:fixed", "true") || e.attr("text:date-adjust").or(e.attr("text:time-adjust")).is_some(),
            "text:page-number" => e.attr("text:page-adjust").is_some_and(|a| a != "0") || e.attr("text:select-page").is_some_and(|p| p != "current"),
            "text:page-count" => e.attr("style:num-format").is_some_and(|f| !matches!(f, "" | "1" | "I" | "i" | "A" | "a")),
            // It is the name of whoever uses LibreOffice, not the one of who made the document.
            "text:author-name" => is("text:fixed", "true") || !e.text().is_empty(),
            "text:title" | "text:subject" => is("text:fixed", "true"),
            // The one for a text is a field of Word.
            "text:placeholder" => e.attr("text:placeholder-type").is_some_and(|t| t != "text"),
            "text:file-name" => !is("text:display", "name-and-extension") && !e.text().is_empty(),
            "text:chapter" => !is("text:display", "name"),
            "text:bookmark-ref" | "text:reference-ref" => e.attr("text:reference-format").is_some_and(|f| matches!(f, "chapter" | "category-and-value" | "caption" | "value")),
            n => super::properties::odf_field(n).is_none(),
        };
        // The marks of a reference are bookmarks here.
        let name = if e.is("text:reference-ref") { "text:bookmark-ref" } else { e.n.as_str() };
        let (element, unseen) = *ELEMENTS.iter().find(|x| own && x.0 == name)?;
        let unseen = unseen && !is("text:fixed", "true");
        let mut attrs: Vec<(&'static str, String)> = ATTRIBUTES.iter().filter_map(|k| Some((*k, e.attr(k).filter(|_| !k.starts_with("ro:"))?.to_string()))).collect();
        let text = e.text();
        if unseen && !text.is_empty() {
            attrs.push((INSIDE, text.clone()));
        }
        for l in e.children("text:label").take(200) {
            attrs.push((LABEL, format!("{}{}", if l.attr("text:current-selected") == Some("true") { '*' } else { ' ' }, l.attr("text:value").unwrap_or(""))));
        }
        let hidden = unseen || e.is("text:hidden-text") && is("text:is-hidden", "true");
        let f = OdfField { element, attrs };
        (f.word().len() <= MAX).then(|| (f, if hidden { String::new() } else { text }))
    }
    pub fn told(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str())
    }
    /// The instruction of the Word field.
    pub fn word(&self) -> String {
        odf_field(self.element, self.attrs.iter().map(|(k, v)| (k.to_string(), v.clone())))
    }
    pub fn from_word(instr: &str) -> Option<OdfField> {
        if instr.len() > 2 * MAX || !instr.contains(KEPT) {
            return None;
        }
        let w = words_up_to(instr, MAX_WORDS);
        if !w.first()?.eq_ignore_ascii_case("ADDIN") || w.get(1)? != KEPT {
            return None;
        }
        let element = ELEMENTS.iter().find(|e| Some(e.0) == w.get(2).map(String::as_str))?.0;
        let mut attrs: Vec<(&'static str, String)> = vec![];
        for (k, v) in w.iter().skip(3).take(MAX_WORDS).filter_map(|x| x.split_once('=')) {
            if let Some(k) = ATTRIBUTES.iter().find(|a| **a == k).filter(|a| **a == LABEL || !attrs.iter().any(|x| x.0 == **a)) {
                attrs.push((k, v.to_string()));
            }
        }
        Some(OdfField { element, attrs })
    }
    /// In the ODT, showing `text`; `style` is the name of its format.
    pub fn odf(&self, text: &str, style: Option<&str>) -> String {
        let mut o = format!("<{}", self.element);
        for (k, v) in self.attrs.iter().filter(|a| !a.0.starts_with("ro:")) {
            let _ = write!(o, " {k}=\"{}\"", xml_escape(v));
        }
        if let Some(s) = style {
            let _ = write!(o, " style:data-style-name=\"{s}\"");
        }
        o.push('>');
        for (_, l) in self.attrs.iter().filter(|a| a.0 == LABEL) {
            let chosen = l.starts_with('*');
            let _ = write!(o, "<text:label{} text:value=\"{}\"/>", if chosen { " text:current-selected=\"true\"" } else { "" }, xml_escape(l.get(1..).unwrap_or("")));
        }
        let _ = write!(o, "{}</{}>", xml_escape(self.told(INSIDE).unwrap_or(text)), self.element);
        o
    }
    /// Its name, if it is a variable that has to be declared, and of what type.
    pub fn declares(&self) -> Option<(&str, &str)> {
        let sets = matches!(self.element, "text:variable-set" | "text:variable-input");
        Some((self.told("text:name").filter(|_| sets)?, self.told("office:value-type").unwrap_or("string")))
    }
}
