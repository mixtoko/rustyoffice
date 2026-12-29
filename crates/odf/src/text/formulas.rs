//! Equations between ODF and Word through the model of the `equations` crate.
//!
//! ODF keeps each formula as MathML in an embedded object (`Object N/content.xml`, or inline in a
//! `.fodt`); Word keeps it as OMML inside the paragraph.
use super::dom::{xml_escape, E, H};
use super::model::{Align, Ins, Paragraph, PropP};
use equations::{mathml, omml, Equation};
use ooxml::xml::Node;
use std::fmt::Write;

/// The element as XML. The readers of `equations` only look at local names, so prefixes stay
/// as they are and no namespaces are declared.
fn xml(e: &E, o: &mut String) {
    o.push('<');
    o.push_str(&e.n);
    for (k, v) in &e.a {
        let _ = write!(o, " {k}=\"{}\"", xml_escape(v));
    }
    o.push('>');
    for h in &e.h {
        match h {
            H::E(x) => xml(x, o),
            H::T(t) => o.push_str(&xml_escape(t)),
        }
    }
    let _ = write!(o, "</{}>", e.n);
}

pub(super) fn node(e: &E) -> Option<Node> {
    let mut s = String::new();
    xml(e, &mut s);
    Node::read(s.as_bytes()).ok()
}

/// `m:oMath` or `m:oMathPara` of a DOCX. False if it could not be read.
pub(super) fn from_omml(x: &E, o: &mut Vec<Ins>) -> bool {
    let Some(n) = node(x) else { return false };
    if n.is("oMath") {
        o.push(Ins::Formula(Box::new(omml::read(&n))));
        return true;
    }
    for m in n.all_items("oMath") {
        let mut e = omml::read(m);
        e.block = true;
        o.push(Ins::Formula(Box::new(e)));
    }
    true
}

/// The formula of a `draw:frame` of an ODT, if it holds one: inline MathML in a flat ODT,
/// or the `content.xml` of the embedded object.
pub(super) fn from_frame(f: &E, q: Option<&mut ooxml::Package>) -> Option<Ins> {
    let obj = f.child("draw:object")?;
    let local = |e: &E| e.n.rsplit(':').next() == Some("math");
    if let Some(m) = obj.elems().find(|e| local(e)) {
        return Some(Ins::Formula(Box::new(mathml::read(&node(m)?))));
    }
    let href = obj.attr("xlink:href")?.trim_start_matches("./").trim_end_matches('/');
    if href.is_empty() || href.contains("://") || href.starts_with('/') || href.contains("..") {
        return None;
    }
    let q = q?;
    let path = format!("{href}/content.xml");
    if !q.exists(&path) {
        return None;
    }
    // A chart is read later, perhaps twice, and a file has a limit of what can be read of it.
    let head = q.head(&path, 64 << 10).ok()?;
    if crate::chart::begins(&head) {
        return None;
    }
    let b = q.part(&path).ok()?;
    mathml::read_xml(&b).map(|e| Ins::Formula(Box::new(e)))
}

/// OMML for the DOCX paragraph that has all that. LibreOffice says of every formula that it is a
/// block, and Word would take the one among some text to a line of its own.
pub(super) fn to_omml(e: &Equation, around: &[Ins]) -> String {
    let text = around.iter().any(|i| matches!(i, Ins::Text { t, .. } if !t.trim().is_empty()));
    if e.block && text && !around.iter().any(|i| matches!(i, Ins::Break(..))) {
        return omml::write(&Equation { block: false, ..e.clone() });
    }
    omml::write(e)
}
/// One in a line of its own has its side, whatever its paragraph says; in ODF it is the one of the
/// paragraph.
pub(super) fn align(x: &E, p: &mut Paragraph) {
    let Some(m) = x.child("m:oMathPara") else { return };
    if !p.ins.iter().any(|i| matches!(i, Ins::Formula(_))) || p.ins.iter().any(|i| !matches!(i, Ins::Formula(_) | Ins::BookmarkStart(_) | Ins::BookmarkEnd(_))) {
        return;
    }
    p.pp.align = Some(match m.path(&["m:oMathParaPr", "m:jc"]).and_then(|j| j.attr("m:val")) {
        Some("left") => Align::Left,
        Some("right") => Align::Right,
        _ => Align::Center,
    });
}
/// The same, on the way back.
pub(super) fn aligned(x: String, p: &PropP) -> String {
    let side = match p.align {
        Some(Align::Left | Align::Just | Align::JustAll | Align::JustThai) => "left",
        Some(Align::Right) => "right",
        _ => return x,
    };
    let Some(end) = x.starts_with("<m:oMathPara").then(|| x.find('>')).flatten() else { return x };
    let (a, b) = x.split_at(end + 1);
    format!("{a}<m:oMathParaPr><m:jc m:val=\"{side}\"/></m:oMathParaPr>{b}")
}

/// The `draw:frame` of the `n`-th formula and the MathML of its `Object n/content.xml`.
pub(super) fn to_odf(e: &Equation, n: usize, style: &str) -> (String, Vec<u8>) {
    // Without a size LibreOffice lays the formula out itself; a guessed one would stretch it.
    let frame = format!(
        "<draw:frame draw:style-name=\"{style}\" draw:name=\"Fórmula{n}\" text:anchor-type=\"as-char\" draw:z-index=\"0\"><draw:object xlink:href=\"./Object {n}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>"
    );
    // `mathml::write` gives a whole XML document, declaration included.
    (frame, mathml::write(e).into_bytes())
}

/// Frame style of the formulas: centred on the text, as LibreOffice does.
pub(super) const STYLE: &str = "<style:graphic-properties style:vertical-pos=\"middle\" style:vertical-rel=\"text\" draw:ole-draw-aspect=\"1\"/>";

/// Manifest entries and parts of the formula objects.
pub(super) fn parts(formulas: Vec<Vec<u8>>, manifest: &mut String, parts: &mut Vec<(String, Vec<u8>)>) {
    for (i, x) in formulas.into_iter().enumerate() {
        let n = i + 1;
        let _ = write!(
            manifest,
            "<manifest:file-entry manifest:full-path=\"Object {n}/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.formula\"/><manifest:file-entry manifest:full-path=\"Object {n}/content.xml\" manifest:media-type=\"text/xml\"/>"
        );
        parts.push((format!("Object {n}/content.xml"), x));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::odt;
    use super::super::{to_docx, from_docx};
    use document::{RunContent, Document};

    fn equations(b: &[u8]) -> Vec<(String, bool)> {
        let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
        let part = q.primary().unwrap();
        let n = q.xml(&part).unwrap();
        let d = Document::read(&mut q, &part, &n, &mut Default::default()).unwrap();
        let mut v = vec![];
        for s in &d.sections {
            document::paragraphs(&s.blocks, &mut |p| {
                for t in &p.chunks {
                    if let RunContent::Equation(e) = &t.content {
                        v.push((equations::syntax::write(&e.root), e.block));
                    }
                }
            });
        }
        v
    }
    const MATH: &str = "http://www.w3.org/1998/Math/MathML";

    #[test]
    fn flat_and_packed_odt_to_docx_and_back() {
        // Flat ODT: MathML inside the object, with the StarMath annotation LibreOffice writes.
        let fodt = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:body><office:text><text:p>Sea <draw:frame text:anchor-type="as-char"><draw:object><math xmlns="{MATH}"><semantics><mrow><mi>x</mi></mrow><annotation encoding="StarMath 5.0">{{a}} over {{b}} + sqrt{{x}}</annotation></semantics></math></draw:object></draw:frame> fin.</text:p></office:text></office:body></office:document>"#
        );
        let c = to_docx(fodt.as_bytes()).unwrap();
        assert_eq!(equations(&c.bytes), vec![("a over b + sqrt{x}".into(), false)]);
        // Packed ODT: the object is a subdocument, written here without annotation.
        let body = r#"<text:p>Sea <draw:frame text:anchor-type="as-char" svg:width="1cm" svg:height="1cm"><draw:object xlink:href="./Object 1" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/><draw:image xlink:href="./ObjectReplacements/Object 1"/></draw:frame></text:p>"#;
        let mut q = ooxml::Package::from_bytes(odt("", "", body, "")).unwrap();
        q.set("Object 1/content.xml", format!(r#"<math xmlns="{MATH}"><msup><mi>x</mi><mn>2</mn></msup></math>"#).into_bytes());
        let c = to_docx(&q.write().unwrap()).unwrap();
        assert_eq!(equations(&c.bytes), vec![("x^2".into(), false)]);
        // And back: DOCX to ODT writes the object, which reads again the same.
        let o = from_docx(&c.bytes).unwrap();
        let mut q = ooxml::Package::from_bytes(o.bytes.clone()).unwrap();
        let m = String::from_utf8(q.part("META-INF/manifest.xml").unwrap()).unwrap();
        assert!(m.contains("Object 1/content.xml") && m.contains("opendocument.formula"), "{m}");
        let x = String::from_utf8(q.part("Object 1/content.xml").unwrap()).unwrap();
        assert!(x.contains("<msup>") && x.contains("StarMath"), "{x}");
        assert_eq!(x.matches("<?xml").count(), 1, "{x}");
        let c = to_docx(&o.bytes).unwrap();
        assert_eq!(equations(&c.bytes), vec![("x^2".into(), false)]);
    }

    #[test]
    fn docx_keeps_display_equations() {
        let m = "http://schemas.openxmlformats.org/officeDocument/2006/math";
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let doc = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{w}" xmlns:m="{m}"><w:body><w:p><m:oMathPara><m:oMath><m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr><m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:r><m:t>i</m:t></m:r></m:e></m:nary></m:oMath></m:oMathPara></w:p></w:body></w:document>"#
        );
        let mut q = ooxml::Package::new(&[]);
        q.set("[Content_Types].xml", br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_vec());
        q.set("_rels/.rels", br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_vec());
        q.set("word/document.xml", doc.into_bytes());
        let docx = q.write().unwrap();
        assert_eq!(equations(&docx), vec![("sum from{i = 1} to{n} {i}".into(), true)]);
        let o = from_docx(&docx).unwrap();
        assert!(o.warnings.iter().all(|a| !a.contains("ecuaciones")), "{:?}", o.warnings);
        let c = to_docx(&o.bytes).unwrap();
        assert_eq!(equations(&c.bytes).len(), 1);
    }
}
