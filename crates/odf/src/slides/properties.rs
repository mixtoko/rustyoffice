//! The properties of the document, those of its own included, between PPTX and ODF.
use super::dom::{xml_escape, El};
use super::model::Pres;
use ooxml::custom::{self, Kind, Property};
use ooxml::properties::{from_core, Properties};
use ooxml::xml::Node;
use std::fmt::Write;

/// ODF has none, so it is one of the document's own, with this name.
const CATEGORY: &str = "Category";

fn some(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

pub fn from_pptx(core: Option<&[u8]>, own: Option<&[u8]>, p: &mut Pres) {
    let a = core.map(from_core).unwrap_or_default();
    (p.title, p.author) = (some(&a.title), some(&a.author));
    p.about = a;
    p.own = own.and_then(|b| Node::read(b).ok()).map(|n| custom::from_node(&n)).unwrap_or_default();
    p.own.truncate(custom::MAX);
}
/// From `office:meta`.
pub fn from_odf(m: &El, p: &mut Pres) {
    let t = |k: &str| m.child(k).map(|t| custom::cut(t.text().trim(), custom::MAX_VALUE)).unwrap_or_default();
    let words: Vec<String> = m.all_items("meta:keyword").map(|k| k.text().trim().to_string()).filter(|k| !k.is_empty()).take(200).collect();
    let last = t("dc:creator");
    p.title = some(&t("dc:title"));
    p.author = some(&t("meta:initial-creator")).or_else(|| some(&last));
    p.about = Properties { subject: t("dc:subject"), words: custom::cut(&words.join(", "), custom::MAX_VALUE), comments: t("dc:description"), created: t("meta:creation-date"), modified: t("dc:date"), last, ..Default::default() };
    for d in m.all_items("meta:user-defined").take(custom::MAX) {
        let (Some(name), v) = (d.attr("meta:name"), d.text()) else { continue };
        if name == CATEGORY {
            p.about.category = custom::cut(v.trim(), custom::MAX_VALUE);
            continue;
        }
        let kind = match d.attr("meta:value-type") {
            Some("float") => Kind::Number,
            Some("boolean") => Kind::YesNo,
            Some("date") => Kind::Date,
            _ => Kind::Text,
        };
        p.own.extend(Property::new(name, kind, &v));
    }
}
/// A date with or without its time, without parts of a second or a zone other than none.
fn moment(s: &str) -> Option<String> {
    custom::date(s)?;
    let time = s.get(10..19).filter(|t| t.bytes().enumerate().all(|(i, c)| match i { 0 => c == b'T', 3 | 6 => c == b':', _ => c.is_ascii_digit() }));
    Some(format!("{}{}", &s[..10], time.unwrap_or("T00:00:00")))
}
/// The whole of `docProps/core.xml`, and of `docProps/custom.xml` if there are any.
pub fn to_pptx(header: &str, p: &Pres) -> (String, Option<String>) {
    let mut x = format!("{header}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">");
    let a = &p.about;
    for (k, v) in [("dc:title", p.title.as_deref().unwrap_or("")), ("dc:subject", &a.subject), ("dc:creator", p.author.as_deref().unwrap_or("")), ("cp:keywords", &a.words), ("dc:description", &a.comments), ("cp:lastModifiedBy", &a.last), ("cp:category", &a.category)] {
        if !v.is_empty() {
            let _ = write!(x, "<{k}>{}</{k}>", xml_escape(v));
        }
    }
    for (k, v) in [("created", &a.created), ("modified", &a.modified)] {
        if let Some(d) = moment(v) {
            let _ = write!(x, "<dcterms:{k} xsi:type=\"dcterms:W3CDTF\">{d}Z</dcterms:{k}>");
        }
    }
    x += "</cp:coreProperties>";
    (x, (!p.own.is_empty()).then(|| custom::to_xml(&p.own)))
}
/// What goes inside `office:meta`.
pub fn to_odf(p: &Pres) -> String {
    let a = &p.about;
    let mut x = String::new();
    let author = p.author.as_deref().unwrap_or("");
    let last = if a.last.is_empty() { author } else { &a.last };
    for (k, v) in [("dc:title", p.title.as_deref().unwrap_or("")), ("dc:subject", &a.subject), ("dc:description", &a.comments), ("meta:initial-creator", author), ("dc:creator", last)] {
        if !v.is_empty() {
            let _ = write!(x, "<{k}>{}</{k}>", xml_escape(v));
        }
    }
    for k in a.words.split([',', ';']).map(str::trim).filter(|k| !k.is_empty()) {
        let _ = write!(x, "<meta:keyword>{}</meta:keyword>", xml_escape(k));
    }
    for (k, v) in [("meta:creation-date", &a.created), ("dc:date", &a.modified)] {
        if let Some(d) = moment(v) {
            let _ = write!(x, "<{k}>{d}</{k}>");
        }
    }
    if !a.category.is_empty() {
        let _ = write!(x, "<meta:user-defined meta:name=\"{CATEGORY}\">{}</meta:user-defined>", xml_escape(&a.category));
    }
    x + &crate::text::user_fields::odf_properties(&p.own)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_property_comes_back() {
        let core = br#"<cp:coreProperties xmlns:cp="c" xmlns:dc="d" xmlns:dcterms="t"><dc:title>T &amp; t</dc:title><dc:subject>S</dc:subject><dc:creator>A</dc:creator><cp:keywords>one, two</cp:keywords><dc:description>D</dc:description><cp:lastModifiedBy>B</cp:lastModifiedBy><cp:category>C</cp:category><dcterms:created>2026-01-02T03:04:05Z</dcterms:created><dcterms:modified>2026-02-03T04:05:06.5Z</dcterms:modified></cp:coreProperties>"#;
        let own = custom::to_xml(&[Property::new("Client", Kind::Text, "X").unwrap(), Property::new("Done", Kind::YesNo, "true").unwrap(), Property::new("Copies", Kind::Number, "3").unwrap()]);
        let mut p = Pres::default();
        from_pptx(Some(core), Some(own.as_bytes()), &mut p);
        assert_eq!((p.own.len(), p.about.category.as_str(), p.about.last.as_str()), (3, "C", "B"));
        let odf = to_odf(&p);
        assert!(odf.contains("<meta:keyword>two</meta:keyword>") && odf.contains("<meta:creation-date>2026-01-02T03:04:05</meta:creation-date>"), "{odf}");
        let root = super::super::dom::read(format!("<office:meta>{odf}</office:meta>").as_bytes()).unwrap();
        let mut q = Pres::default();
        from_odf(&root, &mut q);
        assert_eq!((&q.title, &q.author, &q.own), (&p.title, &p.author, &p.own));
        assert_eq!(to_pptx("", &q), to_pptx("", &p));
        assert!(to_pptx("", &q).0.contains("<dcterms:modified xsi:type=\"dcterms:W3CDTF\">2026-02-03T04:05:06Z<"));
    }
    #[test]
    fn a_damaged_date_is_left_out() {
        for (a, b) in [("2026-13-01", None), ("", None), ("2026-01-02", Some("2026-01-02T00:00:00")), ("2026-01-02Tx1:00:00", Some("2026-01-02T00:00:00")), ("2026-01-0\u{e9}", None)] {
            assert_eq!(moment(a).as_deref(), b, "{a}");
        }
    }
}
