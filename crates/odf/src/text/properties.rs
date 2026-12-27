//! The properties of the document and the fields that show them, between Word and OpenDocument.
use super::dom::{xml_escape, E};
use super::model::Doc;
use std::fmt::Write;

/// Name in `docProps/core.xml` and in `office:meta`. The title and the author go apart.
const CORE: [(&str, &str); 9] = [
    ("dc:subject", "dc:subject"),
    ("cp:keywords", "meta:keyword"),
    ("dc:description", "dc:description"),
    ("cp:lastModifiedBy", "dc:creator"),
    ("dcterms:created", "meta:creation-date"),
    ("dcterms:modified", "dc:date"),
    ("cp:lastPrinted", "meta:print-date"),
    ("cp:revision", "meta:editing-cycles"),
    ("dc:language", "dc:language"),
];
/// Not in ODF: LibreOffice keeps the first one among those of the user, with that name.
/// Those of `app:` are in `docProps/app.xml`.
const OTHERS: [(&str, &str); 6] =
    [("cp:category", "Category"), ("cp:contentStatus", "ContentStatus"), ("cp:version", "DocumentVersion"), ("app:Company", "Company"), ("app:Manager", "Manager"), ("app:HyperlinkBase", "HyperlinkBase")];
const MAX: usize = 32_000;

fn put(d: &mut Doc, k: &'static str, v: &str) {
    let v: String = v.chars().filter(|c| !c.is_control() || *c == '\n').take(MAX).collect();
    if !v.trim().is_empty() {
        d.core.push((k, v));
    }
}
fn is_date(k: &str) -> bool {
    k.starts_with("dcterms:") || k == "cp:lastPrinted"
}
/// `2024-01-02T03:04:05`, without fractions or time zone.
fn date(v: &str) -> Option<&str> {
    let v = v.trim();
    let ok = v.len() >= 10 && v.bytes().take(19).enumerate().all(|(i, b)| match i {
        4 | 7 => b == b'-',
        10 => b == b'T',
        13 | 16 => b == b':',
        _ => b.is_ascii_digit(),
    });
    if ok { v.get(..v.len().min(19)).filter(|v| matches!(v.len(), 10 | 19)) } else { None }
}
fn read_docx(core: &E, d: &mut Doc) {
    for k in CORE.iter().map(|x| x.0).chain(OTHERS.iter().map(|x| x.0)) {
        if let Some(x) = core.child(k) {
            put(d, k, &x.text());
        }
    }
}
fn docx(d: &Doc) -> String {
    let mut o = String::new();
    for (k, v) in &d.core {
        if k.starts_with("app:") {
            continue;
        }
        if !is_date(k) {
            let _ = write!(o, "<{k}>{}</{k}>", xml_escape(v));
        } else if let Some(v) = date(v) {
            let v = if v.len() == 10 { format!("{v}T00:00:00") } else { v.to_string() };
            let kind = if k.starts_with("dcterms:") { " xsi:type=\"dcterms:W3CDTF\"" } else { "" };
            let _ = write!(o, "<{k}{kind}>{v}Z</{k}>");
        }
    }
    o
}
/// Of `docProps/app.xml`.
pub fn read_app(c: &E, d: &mut Doc) {
    for (k, _) in OTHERS {
        if let Some(x) = k.strip_prefix("app:").and_then(|n| c.elems().find(|x| x.n.rsplit(':').next() == Some(n))) {
            put(d, k, &x.text());
        }
    }
}
/// What goes in `docProps/app.xml`.
pub fn app(d: &Doc) -> String {
    d.core.iter().filter_map(|(k, v)| k.strip_prefix("app:").map(|k| format!("<{k}>{}</{k}>", xml_escape(v)))).collect()
}
pub const APP: &str = "docProps/app.xml";
pub const APP_TYPE: &str = "application/vnd.openxmlformats-officedocument.extended-properties+xml";
pub const APP_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties";
/// That part, with those elements.
pub fn app_xml(inside: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>RustyOffice</Application>{inside}</Properties>")
}
fn read_odt(meta: &E, d: &mut Doc) {
    for (k, odf) in CORE {
        let v: Vec<String> = meta.children(odf).take(200).map(|x| x.text()).filter(|t| !t.trim().is_empty()).collect();
        put(d, k, &v.join(", "));
    }
    // A number or a date called like that is a property of the user.
    for (k, name) in OTHERS {
        let text = meta.children("meta:user-defined").any(|p| p.attr("meta:name") == Some(name) && matches!(p.attr("meta:value-type"), None | Some("string")));
        if let Some(i) = d.properties.iter().position(|p| text && p.name == name && p.kind == ooxml::custom::Kind::Text) {
            let v = d.properties.remove(i).value;
            put(d, k, &v);
        }
    }
}
fn odt(d: &Doc) -> String {
    let mut o = String::new();
    for (k, v) in &d.core {
        let Some(odf) = CORE.iter().find(|x| x.0 == *k).map(|x| x.1) else {
            let name = OTHERS.iter().find(|x| x.0 == *k).map_or("Category", |x| x.1);
            let _ = write!(o, "<meta:user-defined meta:name=\"{name}\">{}</meta:user-defined>", xml_escape(v));
            continue;
        };
        if *k == "cp:keywords" {
            for w in v.split([',', ';']).map(str::trim).filter(|w| !w.is_empty()).take(200) {
                let _ = write!(o, "<{odf}>{}</{odf}>", xml_escape(w));
            }
        } else if let Some(v) = if is_date(k) { date(v) } else { Some(v.as_str()) } {
            let _ = write!(o, "<{odf}>{}</{odf}>", xml_escape(v));
        }
    }
    o
}
/// The data of a workbook or a presentation, which are those of a text document.
#[derive(Clone, Debug, Default)]
pub(crate) struct Data(Doc);
const CORE_TYPE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
const CORE_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
impl Data {
    pub fn of_package(q: &mut ooxml::Package) -> Data {
        let own = ooxml::custom::read(q);
        Data::of_core(q.part("docProps/core.xml").ok().as_deref(), q.part(APP).ok().as_deref(), own)
    }
    /// From `docProps/core.xml`, `docProps/app.xml` and `docProps/custom.xml`.
    pub fn of_parts(core: Option<&[u8]>, app: Option<&[u8]>, own: Option<&[u8]>) -> Data {
        Data::of_core(core, app, own.and_then(|b| ooxml::xml::Node::read(b).ok()).map(|n| ooxml::custom::from_node(&n)).unwrap_or_default())
    }
    fn of_core(core: Option<&[u8]>, app: Option<&[u8]>, properties: Vec<ooxml::custom::Property>) -> Data {
        let mut d = Doc { properties, ..Default::default() };
        if let Some(c) = core.and_then(|b| super::dom::read(b).ok()) {
            read_core(&c, &mut d);
        }
        if let Some(c) = app.and_then(|b| super::dom::read(b).ok()) {
            read_app(&c, &mut d);
        }
        Data(d)
    }
    /// From a `meta.xml`.
    pub fn of_meta(b: &[u8]) -> Data {
        let mut d = Doc::default();
        if let Ok(m) = super::dom::read(b) {
            read_meta(&m, m.child("office:meta").unwrap_or(&m), &mut d);
        }
        Data(d)
    }
    /// From a document in only one file: they go at its start.
    pub fn of_flat(b: &[u8]) -> Data {
        const HEAD: usize = 1 << 20;
        let find = |b: &[u8], x: &[u8]| b.windows(x.len()).position(|w| w == x);
        let head = &b[..b.len().min(HEAD)];
        const END: &[u8] = b"</office:meta>";
        let part = find(head, b"<office:meta>").and_then(|i| Some(&head[i..i + find(&head[i..], END)? + END.len()]));
        part.map(Data::of_meta).unwrap_or_default()
    }
    /// What goes in `office:meta`.
    pub fn odf(&self) -> String {
        meta(&self.0)
    }
    /// What goes in `docProps/app.xml`.
    pub fn app(&self) -> String {
        app(&self.0)
    }
    /// Path, content type, relationship and content of each part of an OOXML.
    pub fn parts(&self) -> Vec<(&'static str, &'static str, &'static str, String)> {
        use ooxml::custom;
        let d = &self.0;
        let mut v = vec![];
        if d.title.is_some() || d.author.is_some() || d.core.iter().any(|k| !k.0.starts_with("app:")) {
            v.push(("docProps/core.xml", CORE_TYPE, CORE_REL, core(d)));
        }
        if !d.properties.is_empty() {
            v.push((custom::PART, custom::CONTENT_TYPE, custom::REL, custom::to_xml(&d.properties)));
        }
        v
    }
}
/// `docProps/core.xml`, read and written whole.
pub fn read_core(c: &E, d: &mut Doc) {
    d.title = c.child("dc:title").map(|t| t.text()).filter(|t| !t.is_empty());
    d.author = c.child("dc:creator").map(|t| t.text()).filter(|t| !t.is_empty());
    read_docx(c, d);
}
pub fn core(d: &Doc) -> String {
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">");
    for (k, v) in [("dc:title", &d.title), ("dc:creator", &d.author)] {
        if let Some(t) = v {
            let _ = write!(o, "<{k}>{}</{k}>", xml_escape(t));
        }
    }
    o + &docx(d) + "</cp:coreProperties>"
}
/// `office:meta`, read and written whole. `content`: where the variables are declared.
pub fn read_meta(content: &E, meta: &E, d: &mut Doc) {
    d.title = meta.child("dc:title").map(|t| t.text()).filter(|t| !t.is_empty());
    d.author = meta.child("meta:initial-creator").or_else(|| meta.child("dc:creator")).map(|t| t.text()).filter(|t| !t.is_empty());
    super::user_fields::read_declared(content, meta, d);
    read_odt(meta, d);
}
pub fn meta(d: &Doc) -> String {
    let mut o = String::new();
    for (k, v) in [("dc:title", &d.title), ("meta:initial-creator", &d.author)] {
        if let Some(t) = v {
            let _ = write!(o, "<{k}>{}</{k}>", xml_escape(t));
        }
    }
    o + &odt(d) + &super::user_fields::odf_properties(d)
}
/// The rest of RTF's `\\info`. `text` escapes it.
pub fn rtf(d: &Doc, text: &dyn Fn(&str) -> String) -> String {
    let mut o = String::new();
    for (k, v) in &d.core {
        let tag = match *k {
            "dc:subject" => "subject",
            "cp:keywords" => "keywords",
            "dc:description" => "doccomm",
            "cp:category" => "category",
            "cp:lastModifiedBy" => "operator",
            "dcterms:created" | "dcterms:modified" => {
                let n = |r: std::ops::Range<usize>| date(v).and_then(|v| v.get(r)?.parse::<u32>().ok());
                if let (Some(y), Some(m), Some(d)) = (n(0..4), n(5..7), n(8..10)) {
                    let _ = write!(o, "{{\\{}\\yr{y}\\mo{m}\\dy{d}\\hr{}\\min{}}}", if *k == "dcterms:created" { "creatim" } else { "revtim" }, n(11..13).unwrap_or(0), n(14..16).unwrap_or(0));
                }
                continue;
            }
            _ => continue,
        };
        let _ = write!(o, "{{\\{tag} {}}}", text(v));
    }
    o
}

/// The fields that show a property: Word's name and ODF's element.
const FIELDS: [(&str, &str); 7] = [("PRINTDATE", "text:print-date"), ("EDITTIME", "text:editing-duration"), ("COMMENTS", "text:description"), ("KEYWORDS", "text:keywords"), ("LASTSAVEDBY", "text:creator"), ("REVNUM", "text:editing-cycles"), ("NUMCHARS", "text:character-count")];
pub fn word_field(name: &str) -> Option<&'static str> {
    FIELDS.iter().find(|f| f.0 == name).map(|f| f.0)
}
pub fn odf_element(name: &str) -> &'static str {
    FIELDS.iter().find(|f| f.0 == name).map_or("text:description", |f| f.1)
}
pub fn odf_field(element: &str) -> Option<&'static str> {
    FIELDS.iter().find(|f| f.1 == element).map(|f| f.0)
}
/// Whether the document says when it was made or saved: without it, LibreOffice shows nothing.
pub fn has_date(d: &Doc, saved: bool) -> bool {
    let k = if saved { "dcterms:modified" } else { "dcterms:created" };
    d.core.iter().any(|x| x.0 == k)
}

pub use ooxml::word_fields::{number_switch, page_instruction};
/// `CREATEDATE` or `SAVEDATE`, with its picture.
pub fn made_instruction(saved: bool, picture: Option<&str>) -> String {
    let p = picture.map(|p| format!(" \\@ \"{}\"", p.replace('"', ""))).unwrap_or_default();
    format!(" {}{p} ", if saved { "SAVEDATE" } else { "CREATEDATE" })
}
