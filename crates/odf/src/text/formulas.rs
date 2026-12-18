//! Equations between ODF and Word through the model of the `ecuaciones` crate.
//!
//! ODF keeps each formula as MathML in an embedded object (`Object N/content.xml`, or inline in a
//! `.fodt`); Word keeps it as OMML inside the paragraph.
use super::dom::{esc, E, H};
use super::modelo::Ins;
use ecuaciones::{mathml, omml, Ecuacion};
use ooxml::xml::Nodo;
use std::fmt::Write;

/// The element as XML. The readers of `ecuaciones` only look at local names, so prefixes stay
/// as they are and no namespaces are declared.
fn xml(e: &E, o: &mut String) {
    o.push('<');
    o.push_str(&e.n);
    for (k, v) in &e.a {
        let _ = write!(o, " {k}=\"{}\"", esc(v));
    }
    o.push('>');
    for h in &e.h {
        match h {
            H::E(x) => xml(x, o),
            H::T(t) => o.push_str(&esc(t)),
        }
    }
    let _ = write!(o, "</{}>", e.n);
}

fn nodo(e: &E) -> Option<Nodo> {
    let mut s = String::new();
    xml(e, &mut s);
    Nodo::leer(s.as_bytes()).ok()
}

/// `m:oMath` or `m:oMathPara` of a DOCX. False if it could not be read.
pub(super) fn de_omml(x: &E, o: &mut Vec<Ins>) -> bool {
    let Some(n) = nodo(x) else { return false };
    if n.es("oMath") {
        o.push(Ins::Formula(Box::new(omml::leer(&n))));
        return true;
    }
    for m in n.todos("oMath") {
        let mut e = omml::leer(m);
        e.bloque = true;
        o.push(Ins::Formula(Box::new(e)));
    }
    true
}

/// The formula of a `draw:frame` of an ODT, if it holds one: inline MathML in a flat ODT,
/// or the `content.xml` of the embedded object.
pub(super) fn de_marco(f: &E, q: Option<&mut ooxml::Paquete>) -> Option<Ins> {
    let obj = f.hijo("draw:object")?;
    let local = |e: &E| e.n.rsplit(':').next() == Some("math");
    if let Some(m) = obj.elems().find(|e| local(e)) {
        return Some(Ins::Formula(Box::new(mathml::leer(&nodo(m)?))));
    }
    let href = obj.atr("xlink:href")?.trim_start_matches("./").trim_end_matches('/');
    if href.is_empty() || href.contains("://") || href.starts_with('/') || href.contains("..") {
        return None;
    }
    let q = q?;
    let ruta = format!("{href}/content.xml");
    if !q.existe(&ruta) {
        return None;
    }
    let b = q.parte(&ruta).ok()?;
    mathml::leer_xml(&b).map(|e| Ins::Formula(Box::new(e)))
}

/// OMML for a DOCX paragraph.
pub(super) fn a_omml(e: &Ecuacion) -> String {
    omml::escribir(e)
}

/// The `draw:frame` of the `n`-th formula and the MathML of its `Object n/content.xml`.
pub(super) fn a_odf(e: &Ecuacion, n: usize, estilo: &str) -> (String, Vec<u8>) {
    // Without a size LibreOffice lays the formula out itself; a guessed one would stretch it.
    let marco = format!(
        "<draw:frame draw:style-name=\"{estilo}\" draw:name=\"Fórmula{n}\" text:anchor-type=\"as-char\" draw:z-index=\"0\"><draw:object xlink:href=\"./Object {n}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>"
    );
    // `mathml::escribir` gives a whole XML document, declaration included.
    (marco, mathml::escribir(e).into_bytes())
}

/// Frame style of the formulas: centred on the text, as LibreOffice does.
pub(super) const ESTILO: &str = "<style:graphic-properties style:vertical-pos=\"middle\" style:vertical-rel=\"text\" draw:ole-draw-aspect=\"1\"/>";

/// Manifest entries and parts of the formula objects.
pub(super) fn partes(formulas: Vec<Vec<u8>>, manifiesto: &mut String, partes: &mut Vec<(String, Vec<u8>)>) {
    for (i, x) in formulas.into_iter().enumerate() {
        let n = i + 1;
        let _ = write!(
            manifiesto,
            "<manifest:file-entry manifest:full-path=\"Object {n}/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.formula\"/><manifest:file-entry manifest:full-path=\"Object {n}/content.xml\" manifest:media-type=\"text/xml\"/>"
        );
        partes.push((format!("Object {n}/content.xml"), x));
    }
}

#[cfg(test)]
mod pruebas {
    use super::super::pruebas::odt;
    use super::super::{a_docx, de_docx};
    use documento::{Cont, Documento};

    fn ecuaciones(b: &[u8]) -> Vec<(String, bool)> {
        let mut q = ooxml::Paquete::de_bytes(b.to_vec()).unwrap();
        let parte = q.principal().unwrap();
        let n = q.xml(&parte).unwrap();
        let d = Documento::leer(&mut q, &parte, &n, &mut Default::default()).unwrap();
        let mut v = vec![];
        for s in &d.secciones {
            documento::parrafos(&s.bloques, &mut |p| {
                for t in &p.trozos {
                    if let Cont::Ecuacion(e) = &t.cont {
                        v.push((ecuaciones::sintaxis::escribir(&e.raiz), e.bloque));
                    }
                }
            });
        }
        v
    }
    const MATH: &str = "http://www.w3.org/1998/Math/MathML";

    #[test]
    fn de_odt_plano_y_empaquetado_a_docx_y_vuelta() {
        // Flat ODT: MathML inside the object, with the StarMath annotation LibreOffice writes.
        let fodt = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:body><office:text><text:p>Sea <draw:frame text:anchor-type="as-char"><draw:object><math xmlns="{MATH}"><semantics><mrow><mi>x</mi></mrow><annotation encoding="StarMath 5.0">{{a}} over {{b}} + sqrt{{x}}</annotation></semantics></math></draw:object></draw:frame> fin.</text:p></office:text></office:body></office:document>"#
        );
        let c = a_docx(fodt.as_bytes()).unwrap();
        assert_eq!(ecuaciones(&c.bytes), vec![("a over b + sqrt{x}".into(), false)]);
        // Packed ODT: the object is a subdocument, written here without annotation.
        let cuerpo = r#"<text:p>Sea <draw:frame text:anchor-type="as-char" svg:width="1cm" svg:height="1cm"><draw:object xlink:href="./Object 1" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/><draw:image xlink:href="./ObjectReplacements/Object 1"/></draw:frame></text:p>"#;
        let mut q = ooxml::Paquete::de_bytes(odt("", "", cuerpo, "")).unwrap();
        q.poner("Object 1/content.xml", format!(r#"<math xmlns="{MATH}"><msup><mi>x</mi><mn>2</mn></msup></math>"#).into_bytes());
        let c = a_docx(&q.escribir().unwrap()).unwrap();
        assert_eq!(ecuaciones(&c.bytes), vec![("x^2".into(), false)]);
        // And back: DOCX to ODT writes the object, which reads again the same.
        let o = de_docx(&c.bytes).unwrap();
        let mut q = ooxml::Paquete::de_bytes(o.bytes.clone()).unwrap();
        let m = String::from_utf8(q.parte("META-INF/manifest.xml").unwrap()).unwrap();
        assert!(m.contains("Object 1/content.xml") && m.contains("opendocument.formula"), "{m}");
        let x = String::from_utf8(q.parte("Object 1/content.xml").unwrap()).unwrap();
        assert!(x.contains("<msup>") && x.contains("StarMath"), "{x}");
        assert_eq!(x.matches("<?xml").count(), 1, "{x}");
        let c = a_docx(&o.bytes).unwrap();
        assert_eq!(ecuaciones(&c.bytes), vec![("x^2".into(), false)]);
    }

    #[test]
    fn de_docx_conserva_las_ecuaciones_en_bloque() {
        let m = "http://schemas.openxmlformats.org/officeDocument/2006/math";
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let doc = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="{w}" xmlns:m="{m}"><w:body><w:p><m:oMathPara><m:oMath><m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr><m:sub><m:r><m:t>i=1</m:t></m:r></m:sub><m:sup><m:r><m:t>n</m:t></m:r></m:sup><m:e><m:r><m:t>i</m:t></m:r></m:e></m:nary></m:oMath></m:oMathPara></w:p></w:body></w:document>"#
        );
        let mut q = ooxml::Paquete::nuevo(&[]);
        q.poner("[Content_Types].xml", br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_vec());
        q.poner("_rels/.rels", br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_vec());
        q.poner("word/document.xml", doc.into_bytes());
        let docx = q.escribir().unwrap();
        assert_eq!(ecuaciones(&docx), vec![("sum from{i = 1} to{n} {i}".into(), true)]);
        let o = de_docx(&docx).unwrap();
        assert!(o.avisos.iter().all(|a| !a.contains("ecuaciones")), "{:?}", o.avisos);
        let c = a_docx(&o.bytes).unwrap();
        assert_eq!(ecuaciones(&c.bytes).len(), 1);
    }
}
