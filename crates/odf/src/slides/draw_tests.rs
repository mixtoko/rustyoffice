//! ODG features added for RustyDraw: layers, hatches, dimension lines; each read, carried through
//! the in-memory PPTX and written back.
use super::*;
use std::io::{Read, Write};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3""#;
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";

/// A one-page ODG: `objects` go in `office:styles`, `layers` in the master styles, `auto` are
/// the automatic styles of the content and `page` its shapes.
pub(super) fn odg(objects: &str, layers: &str, auto: &str, page: &str) -> Vec<u8> {
    let styles = format!(r#"{HEADER}<office:document-styles {NS}><office:styles>{objects}<style:style style:name="standard" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none"/></style:style></office:styles><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="29.7cm" fo:page-height="21cm"/></style:page-layout></office:automatic-styles><office:master-styles>{layers}<style:master-page style:name="M" style:page-layout-name="PM1"/></office:master-styles></office:document-styles>"#);
    let content = format!(r#"{HEADER}<office:document-content {NS}><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:drawing><draw:page draw:name="P" draw:master-page-name="M">{page}</draw:page></office:drawing></office:body></office:document-content>"#);
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("mimetype", &b"application/vnd.oasis.opendocument.graphics"[..]), ("content.xml", content.as_bytes()), ("styles.xml", styles.as_bytes())] {
        w.start_file(n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}
pub(super) fn part(b: &[u8], n: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut s = String::new();
    z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
    s
}
/// The same file as if `generator` had saved it, with `from` in its content changed to `to`.
pub(super) fn saved_by(b: &[u8], generator: &str, from: &str, to: &str) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for k in 0..z.len() {
        let mut f = z.by_index(k).unwrap();
        let (n, mut v) = (f.name().unwrap().to_string(), vec![]);
        f.read_to_end(&mut v).unwrap();
        if n == "content.xml" {
            let s = String::from_utf8(v).unwrap();
            assert!(s.contains(from), "{from}: {s}");
            v = s.replace(from, to).into_bytes();
        }
        if n != "meta.xml" {
            w.start_file(n, o).unwrap();
            w.write_all(&v).unwrap();
        }
    }
    w.start_file("meta.xml", o).unwrap();
    write!(w, r#"{HEADER}<office:document-meta xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0"><office:meta><meta:generator>{generator}</meta:generator></office:meta></office:document-meta>"#).unwrap();
    w.finish().unwrap().into_inner()
}
/// ODG to PPTX and back to ODG.
pub(super) fn round_trip(b: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let pptx = to_pptx(b).unwrap().bytes;
    let back = from_pptx_drawing(&pptx).unwrap().bytes;
    (pptx, back)
}

#[test]
fn layers_survive_the_round_trip() {
    let layers = r#"<draw:layer-set><draw:layer draw:name="layout"/><draw:layer draw:name="background"/><draw:layer draw:name="backgroundobjects"/><draw:layer draw:name="controls"/><draw:layer draw:name="measurelines"/><draw:layer draw:name="Notas" draw:display="screen"/><draw:layer draw:name="Oculta" draw:display="none" draw:protected="true"/></draw:layer-set>"#;
    let page = r#"<draw:rect draw:name="A" draw:layer="layout" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/><draw:rect draw:name="B" draw:layer="Notas" svg:x="4cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/><draw:ellipse draw:name="C" draw:layer="Oculta" svg:x="7cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/>"#;
    let (pptx, back) = round_trip(&odg("", layers, "", page));
    let slide = part(&pptx, "ppt/slides/slide1.xml");
    assert!(slide.contains("layer=\"Notas\"") && slide.contains("layer=\"Oculta\""), "{slide}");
    assert!(part(&pptx, "ppt/presentation.xml").contains("<ro:layer name=\"Oculta\" visible=\"0\" printable=\"0\" locked=\"1\"/>"));
    let content = part(&back, "content.xml");
    assert!(content.contains("draw:name=\"B\"") && content.contains("draw:layer=\"Notas\""), "{content}");
    assert!(content.contains("draw:layer=\"Oculta\""));
    let styles = part(&back, "styles.xml");
    assert!(styles.contains("<draw:layer draw:name=\"Notas\" draw:display=\"screen\"/>") && styles.contains("<draw:layer draw:name=\"Oculta\" draw:display=\"none\" draw:protected=\"true\"/>"), "{styles}");
    // A third pass changes nothing.
    let (_, again) = round_trip(&back);
    assert_eq!(part(&again, "styles.xml").matches("draw:layer ").count(), styles.matches("draw:layer ").count());
}

#[test]
fn hatches_are_kept_exactly() {
    let objects = r##"<draw:hatch draw:name="H1" draw:style="triple" draw:color="#ff0000" draw:distance="0.15cm" draw:rotation="300"/><draw:hatch draw:name="H2" draw:style="single" draw:color="#000080" draw:distance="0.1cm" draw:rotation="900"/>"##;
    let auto = r##"<style:style style:name="g1" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="hatch" draw:fill-hatch-name="H1" draw:fill-hatch-solid="true" draw:fill-color="#ffff00"/></style:style><style:style style:name="g2" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="hatch" draw:fill-hatch-name="H2"/></style:style>"##;
    let page = r#"<draw:rect draw:name="A" draw:style-name="g1" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="3cm"/><draw:ellipse draw:name="B" draw:style-name="g2" svg:x="6cm" svg:y="1cm" svg:width="4cm" svg:height="3cm"/>"#;
    let b = odg(objects, "", auto, page);
    let c = to_pptx(&b).unwrap();
    assert!(c.warnings.iter().all(|a| !a.contains("tramas")), "{:?}", c.warnings);
    let slide = part(&c.bytes, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:pattFill prst=\"diagCross\"><a:fgClr><a:srgbClr val=\"FF0000\"/></a:fgClr><a:bgClr><a:srgbClr val=\"FFFF00\"/>"), "{slide}");
    assert!(slide.contains("<a:pattFill prst=\"vert\">") && slide.contains("<a:alpha val=\"0\"/>"));
    let back = from_pptx_drawing(&c.bytes).unwrap().bytes;
    let styles = part(&back, "styles.xml");
    assert!(styles.contains("draw:style=\"triple\" draw:color=\"#ff0000\" draw:distance=\"0.150cm\" draw:rotation=\"300\""), "{styles}");
    assert!(styles.contains("draw:style=\"single\" draw:color=\"#000080\" draw:distance=\"0.100cm\" draw:rotation=\"900\""));
    let content = part(&back, "content.xml");
    assert!(content.contains("draw:fill=\"hatch\"") && content.contains("draw:fill-hatch-solid=\"true\" draw:fill-color=\"#ffff00\"") && content.contains("draw:fill-hatch-solid=\"false\""), "{content}");
}

/// What RustyDraw's editor changes (page size and name, layers, fill styles) reaches the ODG.
#[test]
fn editor_changes_reach_the_odg() {
    use presentation::edit::{Editor, FillStyle, Layer};
    let page = r#"<draw:rect draw:name="A" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="3cm"/><draw:rect draw:name="B" svg:x="6cm" svg:y="1cm" svg:width="4cm" svg:height="3cm"/><draw:rect draw:name="C" svg:x="11cm" svg:y="1cm" svg:width="4cm" svg:height="3cm"/>"#;
    let auto = "";
    let pptx = to_pptx(&odg("", "", auto, page)).unwrap().bytes;
    let mut e = Editor::new(pptx).unwrap();
    let ids: Vec<u32> = e.draw(0, &mut render::Fonts::default()).unwrap().1.iter().map(|f| f.id).collect();
    assert_eq!(ids.len(), 3);
    // A4 portrait, in points.
    e.poner_tamano(595.3, 841.9).unwrap();
    e.poner_nombre_pagina(0, "Planta").unwrap();
    e.poner_capas(vec![Layer { name: "Cotas".into(), visible: true, printable: false, locked: true, says: ["Las <cotas>".into(), "De obra\ny reforma".into()] }]).unwrap();
    e.poner_estilo_relleno(0, &ids[..1], FillStyle::Gradient(3)).unwrap();
    e.poner_capa(0, &ids[..1], Some("Cotas")).unwrap();
    e.poner_estilo_relleno(0, &ids[1..2], FillStyle::Hatch("cross")).unwrap();
    e.poner_estilo_relleno(0, &ids[2..], FillStyle::Transparency(50)).unwrap();
    let saved = e.bytes().unwrap();
    assert_eq!(Editor::new(saved.clone()).unwrap().layers(), e.layers());
    let back = from_pptx_drawing(&saved).unwrap().bytes;
    let (content, styles) = (part(&back, "content.xml"), part(&back, "styles.xml"));
    assert!(styles.contains("fo:page-width=\"21cm\"") || styles.contains("fo:page-width=\"21.0"), "{styles}");
    assert!(content.contains("draw:name=\"Planta\""), "{content}");
    assert!(styles.contains("<draw:layer draw:name=\"Cotas\" draw:display=\"screen\" draw:protected=\"true\"><svg:title>Las &lt;cotas&gt;</svg:title><svg:desc>De obra\ny reforma</svg:desc></draw:layer>"), "{styles}");
    assert!(styles.contains("draw:style=\"radial\"") && styles.contains("<draw:hatch "), "{styles}");
    assert!(content.contains("draw:opacity=\"50%\""), "{content}");
    assert_eq!(content.matches("draw:layer=\"Cotas\"").count(), 1, "{content}");
}

#[test]
fn dimension_lines_are_kept_and_drawn_with_their_length() {
    let objects = r#"<draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>"#;
    let auto = r##"<style:style style:name="g1" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#000000" draw:marker-start="Arrow" draw:marker-end="Arrow"/></style:style>"##;
    let page = r#"<draw:measure draw:name="M" draw:style-name="g1" draw:layer="measurelines" svg:x1="2cm" svg:y1="9cm" svg:x2="8cm" svg:y2="9cm"><text:p/></draw:measure>"#;
    let b = odg(objects, "", auto, page);
    let c = to_pptx(&b).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    // Drawn with its length.
    let mut e = presentation::edit::Editor::new(c.bytes.clone()).unwrap();
    let p = e.page(0, &mut render::Fonts::default()).unwrap();
    assert!(p.commands.iter().any(|o| matches!(o, render::Command::Text { shape, .. } if &*shape.text == "6")), "as LibreOffice shows one that says nothing else");
    let back = from_pptx_drawing(&c.bytes).unwrap().bytes;
    let content = part(&back, "content.xml");
    assert!(content.contains("<draw:measure draw:name=\"M\"") && content.contains("draw:layer=\"measurelines\"") && content.contains("svg:x1=\"2cm\""), "{content}");
    assert!(content.contains("svg:x2=\"8cm\""), "{content}");
    // With the fields LibreOffice needs to show it.
    assert!(content.contains("<text:measure text:kind=\"value\">6</text:measure><text:measure text:kind=\"unit\">cm</text:measure>"), "{content}");
}

#[test]
fn how_a_dimension_line_is_written_survives() {
    let auto = |n: &str, more: &str| format!(r##"<style:style style:name="{n}" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#000000" {more}/></style:style>"##);
    let line = |n: &str, y: u8| format!(r#"<draw:measure draw:name="{n}" draw:style-name="{n}" svg:x1="2cm" svg:y1="{y}cm" svg:x2="8cm" svg:y2="{y}cm"><text:p/></draw:measure>"#);
    let styles = auto("a", r#"draw:unit="cm" draw:show-unit="true" draw:decimal-places="2""#) + &auto("b", r#"draw:unit="mm" draw:show-unit="false" draw:decimal-places="0" draw:measure-vertical-align="center" draw:line-distance="-1cm""#) + &auto("c", "");
    let b = odg("", "", &styles, &(line("a", 3) + &line("b", 6) + &line("c", 9)));
    let (pptx, back) = round_trip(&b);
    let slide = part(&pptx, "ppt/slides/slide1.xml");
    assert!(slide.contains("prst=\"line\"") && !slide.contains("bentConnector"), "straight, not an elbow: {slide}");
    for m in ["measure=\"2 - 1 0 22.677\"", "measure=\"0 mm 0 1 -28.346\"", "measure=\"2 - 0 0 22.677\""] {
        assert!(slide.contains(m), "{m}: {slide}");
    }
    let c = part(&back, "content.xml");
    for s in ["draw:line-distance=\"-1cm\"", "draw:measure-vertical-align=\"center\"", "draw:decimal-places=\"0\"", "draw:show-unit=\"false\"", "draw:unit=\"mm\"", ">60</text:measure>", "draw:line-distance=\"0.8cm\"", ">6</text:measure><text:s/><text:measure text:kind=\"unit\">cm"] {
        assert!(c.contains(s), "{s}: {c}");
    }
    assert!(!c.contains("draw:line-distance=\"0cm\""), "{c}");
    // Of one that does not say how far it is, who saved it decides: ours drew it over the points.
    let first = |g: &str| {
        let slide = part(&to_pptx(&saved_by(&b, g, "", "")).unwrap().bytes, "ppt/slides/slide1.xml");
        slide.split("measure=\"").nth(1).unwrap().split('"').next().unwrap().to_string()
    };
    assert_eq!(first("LibreOffice/26.8.3.1$Linux_X86_64 LibreOffice_project/680$Build-1"), "2 - 1 0 22.677");
    assert_eq!((first("RustyOffice/0.4.4"), first("RustyOffice")), ("1".into(), "1".into()));
}

#[test]
fn the_bend_of_a_connector_survives() {
    let page = r#"<draw:connector draw:name="C" draw:type="standard" svg:x1="1cm" svg:y1="1cm" svg:x2="11cm" svg:y2="5cm" draw:line-skew="2cm"/><draw:connector draw:name="D" draw:type="standard" svg:x1="11cm" svg:y1="1cm" svg:x2="1cm" svg:y2="5cm" draw:line-skew="2cm"/>"#;
    let (pptx, back) = round_trip(&odg("", "", "", page));
    let slide = part(&pptx, "ppt/slides/slide1.xml");
    assert!(slide.contains("fmla=\"val 70000\"") && slide.contains("fmla=\"val 30000\""), "{slide}");
    let c = part(&back, "content.xml");
    assert_eq!(c.matches("draw:line-skew=\"2cm\"").count(), 2, "{c}");
}

#[test]
fn title_and_description_are_two_things() {
    let page = r#"<draw:rect draw:name="A" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"><svg:title>Plano &amp; 1</svg:title><svg:desc>La planta</svg:desc></draw:rect><draw:line draw:name="B" svg:x1="1cm" svg:y1="1cm" svg:x2="5cm" svg:y2="2cm"><svg:title>Solo título</svg:title></draw:line><draw:g draw:name="G"><svg:title>Grupo</svg:title><svg:desc>Dos cosas</svg:desc><draw:rect svg:x="1cm" svg:y="5cm" svg:width="2cm" svg:height="2cm"/><draw:rect svg:x="4cm" svg:y="5cm" svg:width="2cm" svg:height="2cm"/></draw:g>"#;
    let (pptx, back) = round_trip(&odg("", "", "", page));
    let slide = part(&pptx, "ppt/slides/slide1.xml");
    assert!(slide.contains("name=\"A\" descr=\"La planta\" title=\"Plano &amp; 1\"") && slide.contains("name=\"B\" title=\"Solo título\"") && slide.contains("name=\"G\" descr=\"Dos cosas\" title=\"Grupo\""), "{slide}");
    let c = part(&back, "content.xml");
    assert!(c.contains("<svg:title>Plano &amp; 1</svg:title><svg:desc>La planta</svg:desc>") && c.contains("<svg:title>Solo título</svg:title>") && c.contains("<svg:title>Grupo</svg:title><svg:desc>Dos cosas</svg:desc>"), "{c}");
}

#[test]
fn only_decoration_both_ways() {
    let styles = r#"<style:style style:name="d" style:family="graphic"><style:graphic-properties loext:decorative="true" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0"/></style:style>"#;
    let page = r#"<draw:rect draw:name="A" draw:style-name="d" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/><draw:g draw:name="G" draw:style-name="d"><draw:rect svg:x="1cm" svg:y="5cm" svg:width="2cm" svg:height="2cm"/><draw:rect svg:x="4cm" svg:y="5cm" svg:width="2cm" svg:height="2cm"/></draw:g><draw:line draw:name="L" draw:style-name="d" svg:x1="1cm" svg:y1="1cm" svg:x2="5cm" svg:y2="2cm"/>"#;
    let (pptx, back) = round_trip(&odg("", "", styles, page));
    let slide = part(&pptx, "ppt/slides/slide1.xml");
    assert_eq!(slide.matches("decorative\" val=\"1\"").count(), 3, "{slide}");
    let mut editor = presentation::edit::Editor::new(pptx).unwrap();
    let ids: Vec<u32> = editor.draw(0, &mut render::Fonts::default()).unwrap().1.iter().map(|f| f.id).collect();
    assert!(ids.len() == 3 && ids.iter().all(|k| editor.decorative(0, *k)));
    let c = part(&back, "content.xml");
    let styled = c.split("<style:style ").filter(|s| s.contains("loext:decorative=\"true\"")).filter_map(|s| s.split("style:name=\"").nth(1)?.split('"').next()).map(|n| c.matches(&format!("draw:style-name=\"{n}\"")).count()).sum::<usize>();
    assert_eq!(styled, 3, "{c}");
}
#[test]
fn a_connector_with_a_label_stays_glued() {
    let page = r#"<draw:rect draw:id="a" draw:name="A" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/><draw:rect draw:id="b" draw:name="B" svg:x="8cm" svg:y="6cm" svg:width="2cm" svg:height="2cm"/><draw:connector draw:name="C" draw:type="standard" draw:start-shape="a" draw:start-glue-point="1" draw:end-shape="b" draw:end-glue-point="3" svg:x1="3cm" svg:y1="2cm" svg:x2="8cm" svg:y2="7cm" draw:line-skew="1cm" xmlns:ro="urn:rustyoffice:odf" ro:sides=",1"><text:p>Yes</text:p></draw:connector>"#;
    let (pptx, back) = round_trip(&odg("", "", "", page));
    let slide = part(&pptx, "ppt/slides/slide1.xml");
    assert!(slide.contains(" ends=\"") && slide.contains(" sides=\",1\"") && slide.contains("fmla=\"val ") && !slide.contains("cxnSp"), "{slide}");
    let c = part(&back, "content.xml");
    let c = &c[c.find("<draw:connector").unwrap()..];
    for s in ["draw:start-shape=", "draw:start-glue-point=\"1\"", "draw:end-shape=", "draw:end-glue-point=\"3\"", "draw:line-skew=\"1cm\"", "ro:sides=\",1\"", "Yes"] {
        assert!(c.contains(s), "{s}: {c}");
    }
    // Without our note, an end with its point keeps the side and one without it does not.
    let sides = |start: &str, end: &str| {
        let p = page.replace("ro:sides=\",1\"", "").replace("draw:start-glue-point=\"1\"", start).replace("draw:end-glue-point=\"3\"", end);
        let (pptx, back) = round_trip(&odg("", "", "", &p));
        let (slide, c) = (part(&pptx, "ppt/slides/slide1.xml"), part(&back, "content.xml"));
        let of = |t: &str| t.split_once("sides=\"").map(|x| x.1.split('"').next().unwrap().to_string());
        assert_eq!(of(&slide), of(&c));
        of(&slide)
    };
    let (one, three) = ("draw:start-glue-point=\"1\"", "draw:end-glue-point=\"3\"");
    assert_eq!(sides(one, three), None);
    assert_eq!(sides(one, "").as_deref(), Some("1,"));
    assert_eq!(sides("", "").as_deref(), Some(","));
}

#[test]
fn a_drawing_to_scale() {
    let page = r#"<draw:measure draw:name="M" svg:x1="2cm" svg:y1="9cm" svg:x2="8cm" svg:y2="9cm"><text:p/></draw:measure>"#;
    let pptx = to_pptx(&odg("", "", "", page)).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(pptx).unwrap();
    let pres = String::from_utf8(q.part("ppt/presentation.xml").unwrap()).unwrap();
    assert!(!pres.contains("scale="), "{pres}");
    q.set("ppt/presentation.xml", pres.replace("<p:extLst>", "<p:extLst><p:ext uri=\"urn:rustyoffice:odf\"><ro:layers xmlns:ro=\"urn:rustyoffice:odf\" scale=\"1:100 m\"/></p:ext>").into_bytes());
    let back = from_pptx_drawing(&q.write().unwrap()).unwrap().bytes;
    let (c, s) = (part(&back, "content.xml"), part(&back, "settings.xml"));
    assert!(c.contains("draw:unit=\"m\"") && c.contains(">6<") && c.contains(">m<"), "{c}");
    assert!(s.contains("\"ScaleDenominator\" config:type=\"int\">100<"), "{s}");
    let again = to_pptx(&back).unwrap().bytes;
    assert!(part(&again, "ppt/presentation.xml").contains("scale=\"1:100 m\""));
}

/// OOXML has no skew: the points of the shape take it, turned or not.
#[test]
fn a_skewed_line_leans() {
    let k = 1f64.atan();
    let line = |t: &str| format!(r#"<draw:polyline draw:name="L" svg:width="4cm" svg:height="2cm" draw:transform="{t}" svg:viewBox="0 0 4000 2000" draw:points="0,0 4000,2000"/>"#);
    let ends = |t: &str| {
        let slide = part(&round_trip(&odg("", "", "", &line(t))).0, "ppt/slides/slide1.xml");
        let shape = &slide[slide.find("name=\"L\"").unwrap()..];
        // The number of an attribute of the first such element.
        let n = |tag: &str, k: &str| {
            let e = &shape[shape.find(tag).unwrap()..];
            let e = &e[..e.find('>').unwrap()];
            e.find(&format!(" {k}=\"")).map_or(0., |i| e[i + k.len() + 3..].split('"').next().unwrap().parse::<f64>().unwrap())
        };
        let (x, y, w, h) = (n("<a:off", "x") / 360_000., n("<a:off", "y") / 360_000., n("<a:ext", "cx") / 360_000., n("<a:ext", "cy") / 360_000.);
        let (pw, ph) = (n("<a:path ", "w"), n("<a:path ", "h"));
        let (s, c) = (n("<a:xfrm", "rot") / 60_000.).to_radians().sin_cos();
        shape.split("<a:pt x=\"").skip(1).map(|p| {
            let mut v = p.split('"');
            let (px, py): (f64, f64) = (v.next().unwrap().parse().unwrap(), v.nth(1).unwrap().parse().unwrap());
            let (px, py) = ((px / pw - 0.5) * w, (py / ph - 0.5) * h);
            (x + w / 2. + px * c - py * s, y + h / 2. + px * s + py * c)
        }).collect::<Vec<_>>()
    };
    let near = |v: Vec<(f64, f64)>, w: [(f64, f64); 2]| assert!(v.len() == 2 && v.iter().zip(w).all(|(a, b)| (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02), "{v:?} {w:?}");
    near(ends(&format!("skewX ({}) translate (1cm 1cm)", -k)), [(1., 1.), (7., 3.)]);
    near(ends(&format!("skewX ({k}) translate (5cm 1cm)")), [(5., 1.), (7., 3.)]);
    // A quarter turn to the left.
    near(ends(&format!("skewX ({}) rotate (1.5707963267949) translate (1cm 9cm)", -k)), [(1., 9.), (3., 3.)]);
    for bad in ["skewX (1.5707963267949)", "skewX (NaN)", "skewX (1e300) scale (1e300)", "skewX"] {
        round_trip(&odg("", "", "", &line(bad)));
    }
}

/// A style that says no kind of fill nor line has both, as LibreOffice shows it: one without a
/// parent, with its colours. One of a shape alone, or none at all, has what `standard` says.
#[test]
fn a_style_that_says_no_fill_has_one() {
    let objects = r##"<style:style style:name="Box" style:family="graphic"><style:graphic-properties draw:fill-color="#ffe08a" svg:stroke-color="#b06000" svg:stroke-width="0.08cm"/></style:style>"##;
    let auto = r#"<style:style style:name="g1" style:family="graphic" style:parent-style-name="Box"/><style:style style:name="g2" style:family="graphic"/>"#;
    let one = |n: &str, style: &str| format!(r#"<draw:rect draw:name="{n}" {style} svg:x="1cm" svg:y="1cm" svg:width="3cm" svg:height="2cm"/>"#);
    let page = one("A", r#"draw:style-name="g1""#) + &one("B", r#"draw:style-name="g2""#) + &one("C", "");
    let c = to_pptx(&odg(objects, "", auto, &page)).unwrap();
    let x = part(&c.bytes, "ppt/slides/slide1.xml");
    let shape = |n: &str| x.split("<p:sp>").find(|s| s.contains(&format!("name=\"{n}\""))).unwrap().to_ascii_lowercase();
    assert!(shape("A").contains("ffe08a") && shape("A").contains("b06000"), "{x}");
    for n in ["B", "C"] {
        assert!(!shape(n).contains("<a:solidfill"), "{x}");
    }
}

/// LibreOffice writes their angles in degrees without saying so: they were read as a tenth.
#[test]
fn slices_and_arcs_go_as_far_as_they_say() {
    let one = |kind: &str| format!(r#"<draw:ellipse draw:name="{kind}" draw:kind="{kind}" draw:start-angle="30" draw:end-angle="120" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/>"#);
    let wide = one("section").replace("name=\"section\"", "name=\"wide\"").replace("width=\"2cm\"", "width=\"4cm\"");
    let c = to_pptx(&odg("", "", "", &(["section", "cut", "arc"].map(one).concat() + &wide))).unwrap();
    let x = part(&c.bytes, "ppt/slides/slide1.xml");
    let shape = |n: &str| x.split("<p:sp>").find(|s| s.contains(&format!("name=\"{n}\""))).unwrap();
    for (n, preset) in [("section", "pie"), ("cut", "chord"), ("arc", "arc")] {
        let s = shape(n);
        assert!(s.contains(&format!("prst=\"{preset}\"")) && s.contains("val 14400000") && s.contains("val 19800000"), "{s}");
    }
    assert!(shape("arc").contains("<a:noFill/>"));
    // Twice as wide as it is tall: 30 degrees of its circle are seen as 16.
    assert!(shape("wide").contains(&format!("val {}", ((360. - 0.5f64.atan2(3f64.sqrt()).to_degrees()) * 60_000.).round())), "{}", shape("wide"));
}

/// A number with a million digits in a style is not read once and again for each shape that has it.
#[test]
fn endless_numbers_in_a_style() {
    let n = "9".repeat(1_000_000);
    let all = |names: &[&str]| names.iter().map(|k| format!(" {k}=\"{n}\"")).collect::<String>();
    let auto = format!(r#"<style:style style:name="g" style:family="graphic" style:parent-style-name="{n}"><style:graphic-properties{}/><style:paragraph-properties{}/><style:text-properties{}/></style:style>"#, all(&["fo:padding-left", "draw:opacity", "svg:stroke-width", "fo:min-height", "draw:shadow-offset-x", "draw:shadow", "draw:fill-image-width"]), all(&["fo:margin-left", "fo:line-height"]), all(&["fo:font-size", "style:text-scale", "fo:font-family"]));
    let page = r#"<draw:custom-shape draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="3cm" svg:height="1cm"><text:p>b</text:p><draw:enhanced-geometry draw:type="rectangle"/></draw:custom-shape>"#.repeat(2000);
    let t = testdir::CpuTimer::start();
    let pptx = super::to_pptx(&odg("", "", &auto, &page)).unwrap().bytes;
    assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
    assert_eq!(part(&pptx, "ppt/slides/slide1.xml").matches("<p:sp>").count(), 2000);
}
/// LibreOffice says a font in the style of reserve that nobody sees: the letters of a drawing are those of `standard`.
#[test]
fn the_theme_of_a_drawing_has_its_ordinary_letters() {
    let reserve = r#"<style:default-style style:family="graphic"><style:text-properties fo:font-family="Liberation Serif"/></style:default-style>"#;
    let b = odg(reserve, "", "", "");
    let minor = |b: &[u8]| {
        let t = part(&to_pptx(b).unwrap().bytes, "ppt/theme/theme1.xml");
        ["majorFont", "minorFont"].map(|k| t.split_once(&format!("<a:{k}><a:latin typeface=\"")).unwrap().1.split('"').next().unwrap().to_string())
    };
    assert_eq!(minor(&b), ["Liberation Serif"; 2]);
    let standard = r#"<style:style style:name="standard" style:family="graphic">"#;
    let own = super::tests::relayout(&b, &|_, t| t.replace(standard, &format!(r#"{standard}<style:text-properties fo:font-family="Carlito"/>"#)));
    assert_eq!(minor(&own), ["Carlito"; 2]);
}
