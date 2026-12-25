//! Document properties (File > Properties): title, subject, author, keywords, comments and
//! category, read from and written to `docProps/core.xml` (OOXML) or `meta.xml`
//! (OpenDocument). Writing changes only those elements: everything else in the part, and
//! every other part, stays byte for byte.
use crate::xml::Node;
use crate::Package;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Properties {
    pub title: String,
    pub subject: String,
    pub author: String,
    /// Separated by commas.
    pub words: String,
    pub comments: String,
    pub category: String,
    /// Changes in the properties that the document makes up, for when it is saved.
    pub own: Vec<crate::custom::Change>,
    /// Read only: ISO 8601 dates, and who saved it last.
    pub created: String,
    pub modified: String,
    pub last: String,
}

/// Longest text kept from a damaged or hostile file, per field.
const MAX_FIELD: usize = 4000;
const CORE: &str = "docProps/core.xml";
const CORE_CONTENT_TYPE: &str = "application/vnd.openxmlformats-package.core-properties+xml";
/// The category in ODF, among the properties of the user.
const CATEGORY: &str = "Category";
const CORE_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties";
const NS: &[(&str, &str)] = &[
    ("cp", "http://schemas.openxmlformats.org/package/2006/metadata/core-properties"),
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("dcterms", "http://purl.org/dc/terms/"),
    ("meta", "urn:oasis:names:tc:opendocument:xmlns:meta:1.0"),
];

fn short(s: &str) -> String {
    s.trim().chars().take(MAX_FIELD).collect()
}
fn child(n: &Node, k: &str) -> String {
    n.child(k).map(|x| short(&x.text)).unwrap_or_default()
}

/// From the text of `docProps/core.xml`.
pub fn from_core(b: &[u8]) -> Properties {
    let Ok(n) = Node::read(b) else { return Properties::default() };
    Properties {
        title: child(&n, "title"),
        subject: child(&n, "subject"),
        author: child(&n, "creator"),
        words: child(&n, "keywords"),
        comments: child(&n, "description"),
        category: child(&n, "category"),
        created: child(&n, "created"),
        modified: child(&n, "modified"),
        last: child(&n, "lastModifiedBy"),
        ..Default::default()
    }
}
/// From the text of an OpenDocument `meta.xml`.
pub fn from_meta(b: &[u8]) -> Properties {
    let Ok(n) = Node::read(b) else { return Properties::default() };
    let Some(m) = n.child("meta") else { return Properties::default() };
    // A number or a date with that name is a property of the user, and stays one.
    let own = m.all_items("user-defined").find(|p| p.attr("name") == Some(CATEGORY) && matches!(p.attr("value-type"), None | Some("string")));
    let category = own.map(|p| short(&p.text)).unwrap_or_default();
    let words: Vec<String> = m.all_items("keyword").map(|k| short(&k.text)).filter(|k| !k.is_empty()).take(200).collect();
    Properties {
        title: child(m, "title"),
        subject: child(m, "subject"),
        author: child(m, "initial-creator"),
        words: short(&words.join(", ")),
        comments: child(m, "description"),
        // ODF has none: LibreOffice and we keep it as one of the user.
        category,
        created: child(m, "creation-date"),
        modified: child(m, "date"),
        last: child(m, "creator"),
        ..Default::default()
    }
}
/// From a package of either kind.
pub fn read(q: &mut Package) -> Properties {
    if let Some(r) = core_path(q) {
        if let Ok(b) = q.part(&r) {
            return from_core(&b);
        }
    }
    match q.part("meta.xml") {
        Ok(b) => from_meta(&b),
        Err(_) => Properties::default(),
    }
}

/// Those that the document makes up, from a package of either kind.
pub fn own(q: &mut Package) -> Vec<crate::custom::Property> {
    match q.part("meta.xml") {
        Ok(b) if core_path(q).is_none() => crate::custom::from_meta(&b),
        _ => crate::custom::read(q),
    }
}
/// Where the package keeps its core properties, by its relationships.
pub(crate) fn core_path(q: &mut Package) -> Option<String> {
    let rels = String::from_utf8(q.part("_rels/.rels").ok()?).ok()?;
    let mut i = 0;
    while let Some((a, end, _, _)) = element(&rels, "Relationship", i) {
        let tag = &rels[a..end];
        if attribute(tag, "Type").is_some_and(|t| t == CORE_REL) {
            let r = attribute(tag, "Target")?;
            return Some(r.trim_start_matches('/').to_string());
        }
        i = end;
    }
    q.exists(CORE).then(|| CORE.to_string())
}

/// Writes the editable fields into an OOXML package (creating `core.xml` if it has none).
pub fn set_in_ooxml(b: Vec<u8>, p: &Properties) -> Result<Vec<u8>, String> {
    let mut q = Package::from_bytes(b).map_err(|e| e.to_string())?;
    let path = match core_path(&mut q) {
        Some(r) => r,
        None => {
            add_relationship(&mut q)?;
            CORE.to_string()
        }
    };
    let mut x = match q.part(&path) {
        Ok(b) => String::from_utf8(b).map_err(|_| "docProps/core.xml no es texto")?,
        Err(_) => "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\"></cp:coreProperties>".into(),
    };
    for (local, name, v) in [("title", "dc:title", &p.title), ("subject", "dc:subject", &p.subject), ("creator", "dc:creator", &p.author), ("keywords", "cp:keywords", &p.words), ("description", "dc:description", &p.comments), ("category", "cp:category", &p.category)] {
        x = set(&x, None, local, name, v)?;
    }
    q.set(&path, x.into_bytes());
    if !p.own.is_empty() {
        crate::custom::change(&mut q, &p.own).map_err(|e| e.to_string())?;
    }
    q.write().map_err(|e| e.to_string())
}
fn add_relationship(q: &mut Package) -> Result<(), String> {
    let rels = q.part("_rels/.rels").ok().and_then(|b| String::from_utf8(b).ok()).ok_or("al paquete le faltan sus relaciones")?;
    let mut n = 1;
    while rels.contains(&format!("Id=\"rIdP{n}\"")) {
        n += 1;
    }
    let r = format!("<Relationship Id=\"rIdP{n}\" Type=\"{CORE_REL}\" Target=\"{CORE}\"/>");
    q.set("_rels/.rels", before_root_close(&rels, &r)?.into_bytes());
    let kinds = q.part("[Content_Types].xml").ok().and_then(|b| String::from_utf8(b).ok()).ok_or("al paquete le faltan sus tipos")?;
    if !kinds.contains("PartName=\"/docProps/core.xml\"") {
        let o = format!("<Override PartName=\"/{CORE}\" ContentType=\"{CORE_CONTENT_TYPE}\"/>");
        q.set("[Content_Types].xml", before_root_close(&kinds, &o)?.into_bytes());
    }
    Ok(())
}

/// Writes the editable fields into an OpenDocument package's `meta.xml`.
pub fn set_in_odf(b: Vec<u8>, p: &Properties) -> Result<Vec<u8>, String> {
    let mut q = Package::from_bytes(b).map_err(|e| e.to_string())?;
    let mut x = match q.part("meta.xml") {
        Ok(b) => String::from_utf8(b).map_err(|_| "meta.xml no es texto")?,
        Err(_) => {
            let m = q.part("META-INF/manifest.xml").ok().and_then(|b| String::from_utf8(b).ok()).ok_or("al paquete le falta su manifiesto")?;
            let e = "<manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>";
            q.set("META-INF/manifest.xml", before_root_close(&m, e)?.into_bytes());
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.3\"><office:meta></office:meta></office:document-meta>".into()
        }
    };
    if element(&x, "meta", 0).is_none() {
        x = before_root_close(&x, "<office:meta></office:meta>")?;
    }
    for (local, name, v) in [("title", "dc:title", &p.title), ("subject", "dc:subject", &p.subject), ("initial-creator", "meta:initial-creator", &p.author), ("description", "dc:description", &p.comments)] {
        x = set(&x, Some("meta"), local, name, v)?;
    }
    // One that is not touched stays as the file has it, whatever its kind.
    let category = p.category.trim();
    if from_meta(x.as_bytes()).category.trim() != category {
        x = without(x, "user-defined", &|t| attribute(t, "meta:name") == Some(CATEGORY) && matches!(attribute(t, "meta:value-type"), None | Some("string")))?;
        if !category.is_empty() {
            x = declare(&inside_of(&x, "meta", &format!("<meta:user-defined meta:name=\"{CATEGORY}\">{}</meta:user-defined>", xml_escape(category)))?, "meta");
        }
    }
    for c in &p.own {
        let named = |t: &str| Node::read(format!("{}/>", t.trim_end_matches(['>', '/'])).as_bytes()).is_ok_and(|n| n.attr("name").is_some_and(|n| crate::custom::same(n, &c.name)));
        x = without(x, "user-defined", &named)?;
        if let Some(n) = &c.to {
            x = declare(&inside_of(&x, "meta", &n.to_meta())?, "meta");
        }
    }
    // One element per keyword.
    x = without(x, "keyword", &|_| true)?;
    let words: String = p.words.split([',', ';']).map(str::trim).filter(|k| !k.is_empty()).map(|k| format!("<meta:keyword>{}</meta:keyword>", xml_escape(k))).collect();
    if !words.is_empty() {
        x = inside_of(&x, "meta", &words)?;
        x = declare(&x, "meta");
    }
    q.set("meta.xml", x.into_bytes());
    q.write().map_err(|e| e.to_string())
}

// ---------- Editing XML text in place ----------

pub(crate) fn xml_escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o += "&amp;",
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '"' => o += "&quot;",
            c if c.is_control() && c != '\n' && c != '\t' => {}
            c => o.push(c),
        }
    }
    o
}

/// The first element called `local` (any prefix) from byte `from`: where its start tag
/// begins and ends, whether it is empty (`<a/>`), and its qualified name.
fn element(x: &str, local: &str, from: usize) -> Option<(usize, usize, bool, String)> {
    let mut i = from;
    while let Some(k) = x.get(i..)?.find('<') {
        let a = i + k;
        let rest = &x[a + 1..];
        let end = a + x[a..].find('>')? + 1;
        if !rest.starts_with(['/', '?', '!']) {
            let n = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(rest.len());
            let q = &rest[..n];
            if q.rsplit(':').next() == Some(local) {
                return Some((a, end, x[..end - 1].ends_with('/'), q.to_string()));
            }
        }
        i = end;
    }
    None
}
fn attribute<'a>(tag: &'a str, n: &str) -> Option<&'a str> {
    let k = tag.find(&format!(" {n}=\""))? + n.len() + 3;
    let end = tag[k..].find('"')?;
    Some(&tag[k..k + end])
}
/// `s` just before the last closing tag (the root's).
fn before_root_close(x: &str, s: &str) -> Result<String, String> {
    let k = x.rfind("</").ok_or("XML sin cierre")?;
    Ok(format!("{}{s}{}", &x[..k], &x[k..]))
}
/// `s` at the end of the element called `parent`.
fn inside_of(x: &str, parent: &str, s: &str) -> Result<String, String> {
    let (a, end, empty, q) = element(x, parent, 0).ok_or("falta el elemento")?;
    if empty {
        let opener = x[a..end - 2].trim_end();
        return Ok(format!("{}{opener}>{s}</{q}>{}", &x[..a], &x[end..]));
    }
    let k = end + x[end..].find(&format!("</{q}>")).ok_or("XML dañado")?;
    Ok(format!("{}{s}{}", &x[..k], &x[k..]))
}
/// Without the elements called `local` whose start tag is one of those.
fn without(mut x: String, local: &str, which: &dyn Fn(&str) -> bool) -> Result<String, String> {
    let mut i = 0;
    while let Some((a, end, empty, q)) = element(&x, local, i) {
        if !which(&x[a..end]) {
            i = end;
            continue;
        }
        let b = if empty { end } else { x[end..].find(&format!("</{q}>")).map(|k| end + k + q.len() + 3).ok_or("meta.xml dañado")? };
        x.replace_range(a..b, "");
        i = a;
    }
    Ok(x)
}
/// Declares the namespace of `prefix` on the root element if it is not there.
fn declare(x: &str, prefix: &str) -> String {
    let Some(uri) = NS.iter().find(|n| n.0 == prefix).map(|n| n.1) else { return x.into() };
    let mut i = 0;
    while let Some(k) = x[i..].find('<') {
        let a = i + k;
        if x[a + 1..].starts_with(['?', '!']) {
            i = a + 1;
            continue;
        }
        let Some(end) = x[a..].find('>').map(|f| a + f) else { return x.into() };
        if x[a..end].contains(&format!("xmlns:{prefix}=")) {
            return x.into();
        }
        let k = if x[..end].ends_with('/') { end - 1 } else { end };
        return format!("{} xmlns:{prefix}=\"{uri}\"{}", &x[..k], &x[k..]);
    }
    x.into()
}
/// Sets the text of the element `local`, inside `parent` if given. An element that does not
/// exist is only created for a value that is not empty.
fn set(x: &str, parent: Option<&str>, local: &str, name: &str, value: &str) -> Result<String, String> {
    let v = xml_escape(value.trim());
    let from = match parent {
        Some(p) => element(x, p, 0).map_or(0, |e| e.1),
        None => 0,
    };
    match element(x, local, from) {
        Some((a, end, true, q)) => {
            let opener = x[a..end - 2].trim_end();
            Ok(format!("{}{opener}>{v}</{q}>{}", &x[..a], &x[end..]))
        }
        Some((_, end, false, q)) => {
            let k = end + x[end..].find(&format!("</{q}>")).ok_or("XML dañado")?;
            Ok(format!("{}{v}{}", &x[..end], &x[k..]))
        }
        None if v.is_empty() => Ok(x.into()),
        None => {
            let e = format!("<{name}>{v}</{name}>");
            let x = match parent {
                Some(p) => inside_of(x, p, &e)?,
                None => before_root_close(x, &e)?,
            };
            Ok(declare(&x, name.split(':').next().unwrap_or("")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(parts: &[(&str, &str)]) -> Vec<u8> {
        Package::new(parts).write().unwrap()
    }
    fn part(b: &[u8], n: &str) -> String {
        String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
    }
    const RELS: &str = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>";
    const KINDS: &str = "<?xml version=\"1.0\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"></Types>";

    #[test]
    fn existing_core_changes_only_its_own() {
        let core = "<?xml version=\"1.0\"?><cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\"><dc:title>Viejo</dc:title><dc:subject/><dc:creator>Ana</dc:creator><cp:revision>7</cp:revision><dcterms:created>2020-01-02T03:04:05Z</dcterms:created><dc:language>es-ES</dc:language></cp:coreProperties>";
        let rels = RELS.replace("</Relationships>", &format!("<Relationship Id=\"rId9\" Type=\"{CORE_REL}\" Target=\"docProps/core.xml\"/></Relationships>"));
        let b = package(&[("_rels/.rels", &rels), ("[Content_Types].xml", KINDS), (CORE, core), ("word/document.xml", "<w:document/>")]);
        let mut q = Package::from_bytes(b.clone()).unwrap();
        let p = read(&mut q);
        assert_eq!((p.title.as_str(), p.author.as_str(), p.created.as_str()), ("Viejo", "Ana", "2020-01-02T03:04:05Z"));
        let n = Properties { title: "Nuevo & <bueno>".into(), subject: "Cuentas".into(), words: "a, b".into(), ..p.clone() };
        let b2 = set_in_ooxml(b, &n).unwrap();
        let x = part(&b2, CORE);
        assert!(x.contains("<dc:title>Nuevo &amp; &lt;bueno&gt;</dc:title><dc:subject>Cuentas</dc:subject>"), "{x}");
        // What is not ours stays.
        assert!(x.contains("<cp:revision>7</cp:revision>") && x.contains("<dc:language>es-ES</dc:language>"));
        assert!(x.contains("<cp:keywords>a, b</cp:keywords>"));
        assert!(!x.contains("description") && !x.contains("category"), "empty fields are not created");
        assert_eq!(part(&b2, "word/document.xml"), "<w:document/>");
        let mut q = Package::from_bytes(b2).unwrap();
        assert_eq!(read(&mut q), Properties { modified: String::new(), last: String::new(), ..n });
    }

    #[test]
    fn missing_core_is_created_with_relationship() {
        let b = package(&[("_rels/.rels", RELS), ("[Content_Types].xml", KINDS), ("word/document.xml", "<w:document/>")]);
        let p = Properties { title: "T".into(), comments: "Dos\nlíneas".into(), category: "Informe".into(), ..Default::default() };
        let b2 = set_in_ooxml(b, &p).unwrap();
        assert!(part(&b2, "_rels/.rels").contains(CORE_REL));
        assert!(part(&b2, "[Content_Types].xml").contains("PartName=\"/docProps/core.xml\""));
        let mut q = Package::from_bytes(b2.clone()).unwrap();
        assert_eq!(read(&mut q), p);
        // A second time it is changed in place, not added again.
        let b3 = set_in_ooxml(b2, &Properties { title: "U".into(), ..p }).unwrap();
        assert_eq!(part(&b3, "_rels/.rels").matches(CORE_REL).count(), 1);
        assert_eq!(part(&b3, CORE).matches("dc:title>").count(), 2);
    }

    #[test]
    fn opendocument_meta() {
        let meta = "<?xml version=\"1.0\"?><office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.3\"><office:meta><meta:generator xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\">LO</meta:generator><dc:title>Antes</dc:title><meta:keyword xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\">x</meta:keyword></office:meta></office:document-meta>";
        let b = package(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("meta.xml", meta), ("content.xml", "<c/>"), ("META-INF/manifest.xml", "<manifest:manifest></manifest:manifest>")]);
        let mut q = Package::from_bytes(b.clone()).unwrap();
        assert_eq!((read(&mut q).title.as_str(), read(&mut q).words.as_str()), ("Antes", "x"));
        let p = Properties { title: "Después".into(), author: "Luis".into(), words: "uno; dos, tres".into(), comments: "c".into(), ..Default::default() };
        let b2 = set_in_odf(b, &p).unwrap();
        let x = part(&b2, "meta.xml");
        assert!(x.contains("<meta:generator") && x.contains("LO</meta:generator>"), "{x}");
        assert_eq!(x.matches("<meta:keyword>").count(), 3);
        assert!(x.contains("xmlns:meta="), "the prefix is declared on the root");
        let mut q = Package::from_bytes(b2).unwrap();
        let l = read(&mut q);
        assert_eq!((l.title.as_str(), l.author.as_str(), l.words.as_str(), l.comments.as_str()), ("Después", "Luis", "uno, dos, tres", "c"));
        // Without meta.xml: created, and listed in the manifest.
        let b = package(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("content.xml", "<c/>"), ("META-INF/manifest.xml", "<manifest:manifest></manifest:manifest>")]);
        let b2 = set_in_odf(b, &p).unwrap();
        assert!(part(&b2, "META-INF/manifest.xml").contains("full-path=\"meta.xml\""));
        assert_eq!(read(&mut Package::from_bytes(b2).unwrap()).title, "Después");
    }

    /// A number, a date or a yes or no called as the category is a property of the user.
    #[test]
    fn a_category_that_is_not_text_is_left_alone() {
        let of = |inside: &str| {
            let meta = format!("<office:document-meta xmlns:office=\"o\" xmlns:meta=\"m\" xmlns:dc=\"d\"><office:meta>{inside}</office:meta></office:document-meta>");
            package(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("meta.xml", &meta), ("META-INF/manifest.xml", "<manifest:manifest></manifest:manifest>")])
        };
        for (kind, v) in [("float", "3.5"), ("date", "2026-12-24"), ("boolean", "true"), ("time", "PT1H")] {
            let own = format!("<meta:user-defined meta:name=\"Category\" meta:value-type=\"{kind}\">{v}</meta:user-defined>");
            let b = of(&own);
            let p = read(&mut Package::from_bytes(b.clone()).unwrap());
            assert_eq!(p.category, "");
            let b = set_in_odf(b, &Properties { title: "T".into(), ..p.clone() }).unwrap();
            assert!(part(&b, "meta.xml").contains(&own), "{kind}");
            // One that is written goes beside it.
            let b = set_in_odf(b, &Properties { category: "C".into(), ..p }).unwrap();
            assert!(part(&b, "meta.xml").contains(&own) && read(&mut Package::from_bytes(b).unwrap()).category == "C", "{kind}");
        }
        // A text that is not touched stays as it is, with its type.
        let own = "<meta:user-defined meta:name=\"Category\" meta:value-type=\"string\">C</meta:user-defined>";
        let b = set_in_odf(of(own), &Properties { title: "T".into(), category: "C".into(), ..Default::default() }).unwrap();
        assert!(part(&b, "meta.xml").contains(own));
    }
    #[test]
    fn those_of_the_user_in_opendocument() {
        use crate::custom::{Change, Kind, Property};
        let meta = "<office:document-meta xmlns:office=\"o\" xmlns:meta=\"m\"><office:meta><meta:user-defined meta:name=\"A &amp; B\">x</meta:user-defined><meta:user-defined meta:name=\"Dura\" meta:value-type=\"time\">PT1H</meta:user-defined><meta:user-defined meta:name=\"Category\">C</meta:user-defined></office:meta></office:document-meta>";
        let b = package(&[("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("meta.xml", meta), ("META-INF/manifest.xml", "<manifest:manifest></manifest:manifest>")]);
        let mut p = read(&mut Package::from_bytes(b.clone()).unwrap());
        assert_eq!(own(&mut Package::from_bytes(b.clone()).unwrap()).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["A & B"]);
        p.own = vec![Change { name: "a & b".into(), to: None }, Change { name: "Total".into(), to: Property::new("Total", Kind::Number, "2.5") }];
        // Twice is the same as once.
        let b = set_in_odf(set_in_odf(b, &p).unwrap(), &p).unwrap();
        let x = part(&b, "meta.xml");
        assert!(!x.contains("A &amp; B") && x.contains("PT1H") && x.contains(">C<") && x.matches("meta:value-type=\"float\">2.5<").count() == 1, "{x}");
        assert_eq!(own(&mut Package::from_bytes(b).unwrap()), [Property::new("Total", Kind::Number, "2.5").unwrap()]);
    }
    #[test]
    fn broken_data_does_not_fail() {
        assert_eq!(from_core(b"<no"), Properties::default());
        assert_eq!(from_meta(b""), Properties::default());
        let len = format!("<cp:coreProperties><dc:title>{}</dc:title></cp:coreProperties>", "x".repeat(100_000));
        assert_eq!(from_core(len.as_bytes()).title.len(), MAX_FIELD);
        assert!(set("<a><b>sin cierre", None, "b", "b", "x").is_err());
    }
}
