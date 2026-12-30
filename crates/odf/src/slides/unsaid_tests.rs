//! What a PPTX loses on its way to ODP is told, and what only this program shows of it.
use super::from_pptx;
use presentation::edit::Editor;

const SLIDE: &str = "ppt/slides/slide1.xml";
fn told(shape: &str, text: &str) -> Vec<String> {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let s = String::from_utf8(q.part(SLIDE).unwrap()).unwrap();
    let sp = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"90\" name=\"F\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{shape}</p:spPr><p:txBody><a:bodyPr/>{text}</p:txBody></p:sp>");
    q.set(SLIDE, s.replacen("</p:spTree>", &format!("{sp}</p:spTree>"), 1).into_bytes());
    from_pptx(&q.write().unwrap()).unwrap().warnings
}

#[test]
fn what_an_odp_goes_without_is_told() {
    let text = |p: &str, r: &str| format!("<a:p><a:pPr {p}/><a:r><a:rPr lang=\"es-ES\"{r}</a:rPr><a:t>uno</a:t></a:r></a:p>");
    let plain = || text("", ">");
    let stops = "<a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst>";
    let red = "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>";
    for (shape, text, what) in [
        (format!("<a:ln w=\"50000\" cmpd=\"dbl\">{red}</a:ln>"), plain(), "dobles"),
        (format!("<a:ln w=\"50000\"><a:gradFill>{stops}</a:gradFill></a:ln>"), plain(), "degradado o con trama se guardan"),
        (String::new(), text("", &format!("><a:gradFill>{stops}</a:gradFill>")), "degradado o con trama se guardan"),
        (String::new(), text("", "><a:blipFill><a:tile/></a:blipFill>"), "con una imagen"),
        (String::new(), text("", &format!("><a:ln w=\"12700\">{red}</a:ln>")), "borde de color"),
        (String::new(), text("algn=\"dist\"", ">"), "distribuidos"),
        (format!("<a:gradFill>{stops}<a:path path=\"circle\"><a:fillToRect r=\"100000\" b=\"100000\"/></a:path></a:gradFill>"), plain(), "del centro"),
    ] {
        let w = told(&shape, &text);
        assert!(w.len() == 1 && w[0].contains(what), "{what}: {w:?}");
    }
    let centred = format!("<a:gradFill>{stops}<a:path path=\"circle\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path></a:gradFill><a:ln cmpd=\"sng\">{red}</a:ln>");
    // Letters that are only their outline are so in ODF too, and a line of nothing is none.
    for ln in [format!("><a:ln w=\"12700\">{red}</a:ln><a:noFill/>"), "><a:ln w=\"12700\"><a:noFill/></a:ln>".into()] {
        let w = told("", &text("", &ln));
        assert!(w.is_empty(), "{w:?}");
    }
    let w = told(&centred, &text("algn=\"just\"", &format!(" u=\"sng\"><a:uFill>{red}</a:uFill>")));
    assert!(w.is_empty(), "{w:?}");
}
#[test]
fn a_zoom_is_told() {
    let mut e = Editor::new(Editor::blank().bytes().unwrap()).unwrap();
    e.new_slide(Some(0), 0).unwrap();
    assert!(from_pptx(&e.bytes().unwrap()).unwrap().warnings.is_empty());
    e.insert_zooms(0, &[(1, b"\x89PNG\r\n\x1a\n".to_vec())], true).unwrap();
    let w = from_pptx(&e.bytes().unwrap()).unwrap().warnings;
    assert!(w.len() == 1 && w[0].contains("zooms"), "{w:?}");
}

/// What is drawn where only PowerPoint keeps it, with something `inside` the tree of a part.
fn told_with(q: &mut ooxml::Package, part: &str, inside: &str) -> Vec<String> {
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    q.set(part, s.replacen("</p:spTree>", &format!("{inside}</p:spTree>"), 1).into_bytes());
    from_pptx(&q.write().unwrap()).unwrap().warnings
}
#[test]
fn what_becomes_a_picture_or_goes_with_the_notes_master_is_told() {
    let package = || {
        let mut e = Editor::blank();
        e.set_notes(0, "a note").unwrap();
        ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap()
    };
    let sp = "<p:sp><p:nvSpPr><p:cNvPr id=\"90\" name=\"F\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:sp>";
    let two = |choice: &str| format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice Requires=\"p14\">{choice}</mc:Choice><mc:Fallback>{sp}</mc:Fallback></mc:AlternateContent>");
    assert!(from_pptx(&package().write().unwrap()).unwrap().warnings.is_empty());
    let ink = "<p:contentPart r:id=\"rId90\"/>";
    let model = "<p:graphicFrame><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/drawing/2017/model3d\"><am3d:model3d xmlns:am3d=\"http://schemas.microsoft.com/office/drawing/2017/model3d\" r:embed=\"rId91\"/></a:graphicData></a:graphic></p:graphicFrame>";
    for (part, inside, what) in [(SLIDE, two(ink), "tinta y los modelos 3D"), (SLIDE, two(model), "tinta y los modelos 3D"), ("ppt/notesMasters/notesMaster1.xml", sp.to_string(), "patrones de notas")] {
        let w = told_with(&mut package(), part, &inside);
        assert!(w.len() == 1 && w[0].contains(what), "{what}: {w:?}");
    }
}
#[test]
fn the_controls_of_a_slide_are_told() {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let s = String::from_utf8(q.part(SLIDE).unwrap()).unwrap();
    q.set(SLIDE, s.replacen("</p:spTree>", "</p:spTree><p:controls><p:control name=\"TextBox1\" r:id=\"rId90\" imgW=\"100\" imgH=\"100\"/></p:controls>", 1).into_bytes());
    let w = from_pptx(&q.write().unwrap()).unwrap().warnings;
    assert!(w.len() == 1 && w[0].contains("ActiveX"), "{w:?}");
}
#[test]
fn what_add_ins_put_and_the_guides_of_a_master_are_told() {
    let tags = "las etiquetas y los datos que los complementos ponen en la presentación se pierden";
    let list = "<p:custDataLst><p:tags r:id=\"rId99\"/></p:custDataLst>";
    let of = |part: &str, before: &str, x: &str| {
        let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
        let s = String::from_utf8(q.part(part).unwrap()).unwrap();
        assert!(s.contains(before), "{s}");
        q.set(part, s.replacen(before, &format!("{x}{before}"), 1).into_bytes());
        from_pptx(&q.write().unwrap()).unwrap().warnings
    };
    let shape = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"90\" name=\"F\"/><p:cNvSpPr/><p:nvPr>{list}</p:nvPr></p:nvSpPr><p:spPr/></p:sp>");
    let master = "ppt/slideMasters/slideMaster1.xml";
    let full = |s: &str| format!("{}{}.", s[..1].to_uppercase(), &s[1..]);
    for (part, before, x) in [("ppt/presentation.xml", "<p:defaultTextStyle", list), (SLIDE, "</p:cSld>", list), (SLIDE, "</p:spTree>", &shape), (master, "</p:spTree>", &shape), ("ppt/slideLayouts/slideLayout1.xml", "</p:spTree>", &shape)] {
        let w = of(part, before, x);
        assert!(w.iter().any(|w| *w == full(tags) || w == tags), "{part}: {w:?}");
    }
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    ooxml::parts::add_part(&mut q, "ppt/presentation.xml", "customXml/item1.xml", b"<a xmlns='urn:x'><b>1</b></a>".to_vec(), "customXml", "application/xml").unwrap();
    let w = from_pptx(&q.write().unwrap()).unwrap().warnings;
    assert!(w.len() == 1 && w[0].contains("customXml"), "{w:?}");
    let guides = "<p:extLst><p:ext uri=\"{27BBF7A9-308A-43DC-89C8-2F10F3537804}\"><p15:sldGuideLst xmlns:p15=\"http://schemas.microsoft.com/office/powerpoint/2012/main\"><p15:guide id=\"1\" pos=\"800\"/></p15:sldGuideLst></p:ext></p:extLst>";
    for (part, before) in [(master, "</p:sldMaster>"), (SLIDE, "</p:sld>")] {
        let w = of(part, before, guides);
        assert!(w.len() == 1 && w[0].to_lowercase().contains("las guías propias de una diapositiva"), "{w:?}");
    }
    assert!(from_pptx(&Editor::blank().bytes().unwrap()).unwrap().warnings.is_empty());
}

/// The way back: what only LibreOffice has went with nothing said.
#[test]
fn what_only_a_presentation_of_libreoffice_has_is_told() {
    const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:script="urn:oasis:names:tc:opendocument:xmlns:script:1.0""#;
    let told = |inside: &str, geometry: &str| {
        let shape = format!(r#"<draw:custom-shape svg:x="1cm" svg:y="1cm" svg:width="5cm" svg:height="3cm"><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle"{geometry}/>{inside}</draw:custom-shape>"#);
        let b = format!(r#"<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:body><office:presentation><draw:page draw:name="p">{shape}</draw:page></office:presentation></office:body></office:document>"#);
        crate::slides::to_pptx(b.as_bytes()).unwrap().warnings
    };
    let does = |x: &str| format!("<office:event-listeners>{x}</office:event-listeners>");
    assert!(told(&does(r#"<presentation:event-listener script:event-name="dom:click" presentation:action="next-page"/>"#), "").is_empty());
    for (inside, geometry, what) in [
        (does(r#"<presentation:event-listener script:event-name="dom:click" presentation:action="fade-out"/>"#), "", "Las formas que se ocultan o se mueven al pulsarlas dejan de hacerlo."),
        (does(r#"<script:event-listener script:event-name="dom:click" script:language="ooo:script"/>"#), "", "Lo que ejecuta una macro al pulsarlo deja de hacerlo."),
        (String::new(), " draw:extrusion=\"true\"", "Las formas con volumen (extrusión) de LibreOffice quedan planas."),
    ] {
        assert_eq!(told(&inside, geometry), [what]);
    }
}
