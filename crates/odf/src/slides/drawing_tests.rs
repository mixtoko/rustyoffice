//! ODG (drawing) and flat ODF: reading, writing and round trip, with files built in code.
use super::model::*;
use super::tests::{open, fixed, pptx_model, native_odp, regex_simple, relayout};
use super::*;
use std::io::{Read, Write};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:smil="urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0" office:version="1.3""#;
const HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
/// 1x1 pixel PNG.
const PNG64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";

const COMMON: &str = r##"<draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>
<draw:stroke-dash draw:name="Raya" draw:style="rect" draw:dots1="1" draw:dots1-length="0.6cm" draw:distance="0.3cm"/>
<style:style style:name="standard" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="none"/></style:style>"##;

fn auto_page(width: &str, height: &str) -> String {
    let n = |s: &str| s.trim_end_matches("cm").parse::<f64>().unwrap();
    let o = if n(width) >= n(height) { "landscape" } else { "portrait" };
    format!(r#"<style:page-layout style:name="PM1"><style:page-layout-properties fo:margin-top="0cm" fo:margin-left="0cm" fo:page-width="{width}" fo:page-height="{height}" style:print-orientation="{o}"/></style:page-layout>"#)
}

const MASTER_PAGES: &str = r##"<style:master-page style:name="Maestra" style:page-layout-name="PM1"><draw:rect draw:name="Marca" draw:style-name="gr2" svg:x="0cm" svg:y="0cm" svg:width="1cm" svg:height="1cm"/></style:master-page>"##;

const AUTO_CONTENT: &str = r##"<style:style style:name="gr1" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000" draw:stroke="solid" svg:stroke-color="#000000" svg:stroke-width="0.1cm"/></style:style>
<style:style style:name="gr2" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="solid" draw:fill-color="#0000ff" draw:stroke="none"/></style:style>
<style:style style:name="gr3" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="dash" draw:stroke-dash="Raya" svg:stroke-color="#008000" svg:stroke-width="0.2cm" draw:marker-start="Arrow" draw:marker-start-width="0.5cm" draw:marker-end="Arrow" draw:marker-end-width="0.5cm"/></style:style>
<style:style style:name="gr4" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#800000" svg:stroke-width="0.1cm" draw:marker-end="Arrow" draw:marker-end-width="0.3cm"/></style:style>
<style:style style:name="gr5" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="none" draw:stroke="solid" svg:stroke-color="#000000" svg:stroke-width="0.05cm"/></style:style>"##;

/// Pages of a drawing; `image` is what follows `<draw:image` up to its end.
fn pages(image: &str) -> String {
    format!(
        r##"<draw:page draw:name="Uno" draw:master-page-name="Maestra">
<draw:rect draw:id="r1" draw:name="Caja" draw:style-name="gr1" draw:layer="layout" svg:x="2cm" svg:y="2cm" svg:width="5cm" svg:height="3cm"><text:p>Hola caja</text:p></draw:rect>
<draw:ellipse draw:id="e1" draw:name="Elipse" draw:style-name="gr2" svg:width="4cm" svg:height="2cm" draw:transform="rotate (-0.5235988) translate (3cm 4cm)"/>
<draw:custom-shape draw:id="s1" draw:name="Estrella" draw:style-name="gr1" svg:x="12cm" svg:y="2cm" svg:width="3cm" svg:height="3cm"><text:p>Est</text:p><draw:enhanced-geometry draw:type="ooxml-star5" svg:viewBox="0 0 21600 21600" draw:enhanced-path="M 0 0 L 21600 21600 Z N"/></draw:custom-shape>
<draw:line draw:name="Linea" draw:style-name="gr3" svg:x1="2cm" svg:y1="12cm" svg:x2="10cm" svg:y2="13cm"/>
<draw:polyline draw:name="Poli" draw:style-name="gr5" svg:x="12cm" svg:y="8cm" svg:width="3cm" svg:height="2cm" svg:viewBox="0 0 3000 2000" draw:points="0,2000 1500,0 3000,2000"/>
<draw:polygon draw:name="Poligono" draw:style-name="gr1" svg:x="16cm" svg:y="8cm" svg:width="3cm" svg:height="3cm" svg:viewBox="0 0 3000 3000" draw:points="0,3000 1500,0 3000,3000"/>
<draw:path draw:name="Curva" draw:style-name="gr5" svg:x="20cm" svg:y="8cm" svg:width="3cm" svg:height="3cm" svg:viewBox="0 0 3000 3000" svg:d="M0 0C1000 3000 2000 0 3000 3000"/>
<draw:g draw:name="Grupo"><draw:rect draw:name="G1" draw:style-name="gr2" svg:x="2cm" svg:y="15cm" svg:width="1cm" svg:height="1cm"/><draw:rect draw:name="G2" draw:style-name="gr1" svg:x="4cm" svg:y="16cm" svg:width="1cm" svg:height="1cm"/></draw:g>
<draw:frame draw:name="Texto" svg:x="8cm" svg:y="15cm" svg:width="6cm" svg:height="2cm"><draw:text-box><text:p>Texto libre</text:p></draw:text-box></draw:frame>
<draw:frame draw:name="Imagen" svg:x="16cm" svg:y="15cm" svg:width="2cm" svg:height="2cm"><draw:image{image}</draw:image></draw:frame>
<draw:connector draw:name="Con1" draw:style-name="gr4" draw:type="standard" draw:start-shape="r1" draw:start-glue-point="2" draw:end-shape="e1" draw:end-glue-point="1" svg:x1="4.5cm" svg:y1="5cm" svg:x2="6cm" svg:y2="9cm"/>
<draw:connector draw:name="Con2" draw:style-name="gr4" draw:type="line" draw:start-shape="r1" draw:end-shape="s1" svg:x1="7cm" svg:y1="3.5cm" svg:x2="12cm" svg:y2="3.5cm"/>
</draw:page>
<draw:page draw:name="Dos" draw:master-page-name="Maestra">
<draw:rect draw:name="Segunda" draw:style-name="gr1" svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="2cm"><text:p>Segunda página</text:p></draw:rect>
</draw:page>"##
    )
}

fn odg_with(width: &str, height: &str) -> Vec<u8> {
    let styles = format!(r#"{HEADER}<office:document-styles {NS}><office:styles>{COMMON}</office:styles><office:automatic-styles>{}{AUTO_CONTENT}</office:automatic-styles><office:master-styles>{MASTER_PAGES}</office:master-styles></office:document-styles>"#, auto_page(width, height));
    let content = format!(r#"{HEADER}<office:document-content {NS}><office:automatic-styles>{AUTO_CONTENT}</office:automatic-styles><office:body><office:drawing>{}</office:drawing></office:body></office:document-content>"#, pages(" xlink:href=\"Pictures/p.png\">"));
    let png = crate::text::base64(PNG64).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("mimetype", &b"application/vnd.oasis.opendocument.graphics"[..]), ("content.xml", content.as_bytes()), ("styles.xml", styles.as_bytes()), ("Pictures/p.png", &png)] {
        w.start_file(n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}
fn odg() -> Vec<u8> {
    odg_with("29.7cm", "21cm")
}

fn fodg() -> String {
    format!(
        r#"{HEADER}<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.graphics"><office:styles>{COMMON}</office:styles><office:automatic-styles>{}{AUTO_CONTENT}</office:automatic-styles><office:master-styles>{MASTER_PAGES}</office:master-styles><office:body><office:drawing>{}</office:drawing></office:body></office:document>"#,
        auto_page("29.7cm", "21cm"),
        pages(&format!("><office:binary-data>{PNG64}</office:binary-data>"))
    )
}

pub fn part(b: &[u8], n: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut s = String::new();
    z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
    s
}

/// No element repeats an attribute (LibreOffice would read the XML wrongly).
fn no_repeated_attrs(xml: &str) {
    for tag in xml.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let mut seen: Vec<&str> = vec![];
        let mut rest = tag;
        while let Some(i) = rest.find("=\"") {
            let name = rest[..i].rsplit(char::is_whitespace).next().unwrap_or("");
            assert!(!seen.contains(&name), "atributo repetido {name} en <{tag}");
            seen.push(name);
            let value = &rest[i + 2..];
            rest = &value[value.find('"').map_or(value.len(), |f| f + 1)..];
        }
    }
}

fn query<'a>(v: &'a [Shape], n: &str) -> Option<&'a Shape> {
    v.iter().find_map(|f| if f.name == n { Some(f) } else if let Kind::Group(h) = &f.kind { query(h, n) } else { None })
}
fn shape<'a>(m: &'a Pres, page_idx: usize, n: &str) -> &'a Shape {
    query(&m.slides[page_idx].shapes, n).unwrap_or_else(|| panic!("falta la forma {n}: {:?}", m.slides[page_idx].shapes.iter().map(|f| &f.name).collect::<Vec<_>>()))
}
fn cm(v: f64) -> Emu {
    (v * CM).round() as Emu
}

/// Each shape on one line: what must survive the round trip, without rounding differences.
fn summary(m: &Pres) -> Vec<String> {
    fn name_of(v: &[Shape], id: u32) -> Option<String> {
        v.iter().find_map(|f| if f.id == Some(id) { Some(f.name.clone()) } else if let Kind::Group(h) = &f.kind { name_of(h, id) } else { None })
    }
    fn one(m: &Pres, page_idx: usize, f: &Shape, o: &mut Vec<String>) {
        let c = f.bbox;
        let r = |v: Emu| (v as f64 / 3600.).round();
        let kind = match &f.kind {
            Kind::Geom { prst, .. } => format!("geom:{prst}"),
            Kind::Custom(v) => format!("caminos:{}:{}", v.len(), v[0].cmds.iter().map(|c| match c { Cmd::M(..) => 'M', Cmd::L(..) => 'L', Cmd::C(..) | Cmd::Q(..) => 'C', Cmd::Z => 'Z' }).collect::<String>()),
            Kind::Chart(_) => "chart".into(),
        Kind::Formula(_) => "formula".into(),
            Kind::Image { .. } => "imagen".into(),
            Kind::Table(_) => "tabla".into(),
            Kind::Group(h) => format!("grupo:{}", h.len()),
            Kind::Connector(p) => format!("conector:{}", if p == "line" { "straightConnector1" } else { p }),
        };
        let text = f.text.as_ref().map(|t| t.paragraphs.iter().map(|p| p.text()).collect::<Vec<_>>().join("|")).unwrap_or_default();
        let l = f.line.as_ref().map(|l| format!("{:?}/{}/{:?}/{:?}/{:?}", l.color.map(|c| c.rgb), (l.width as f64 / 3600.).round(), l.dash, l.begin, l.end)).unwrap_or_default();
        let label = |x: Option<(u32, u32)>| x.map(|x| (name_of(&m.slides[page_idx].shapes, x.0).unwrap_or_default(), x.1));
        let e = f.link.map(|e| format!("{:?}->{:?}", label(e.begin), label(e.end))).unwrap_or_default();
        o.push(format!("{} {kind} [{} {} {} {}] rot={:.1} fh={} fv={} relleno={:?} linea={l} texto={text} enlace={e}", f.name, r(c.x), r(c.y), r(c.w), r(c.h), c.rot, c.fh, c.fv, f.fill));
        if let Kind::Group(h) = &f.kind {
            for x in h {
                one(m, page_idx, x, o);
            }
        }
    }
    let mut o = vec![];
    for (i, l) in m.slides.iter().enumerate() {
        o.push(format!("-- pagina {i}"));
        for f in &l.shapes {
            one(m, i, f, &mut o);
        }
    }
    o
}

#[test]
fn odg_to_pptx_keeps_shapes() {
    let c = to_pptx(&odg()).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let m = pptx_model(&c.bytes);
    assert_eq!((m.width, m.height), (cm(29.7), cm(21.)));
    assert_eq!(m.slides.len(), 2);
    let mark = m.masters[0].shapes.iter().find(|f| f.name == "Marca").expect("forma del patrón");
    assert_eq!(mark.fill, Some(Fill::Solid(Color::from_rgb(0x0000FF))));

    // The presentation engine opens it and draws it.
    let p = open(&c.bytes, "dg_dibujo.pptx");
    assert_eq!(p.pages.len(), 2);
    let t0 = p.pages[0].text();
    for s in ["Hola caja", "Est", "Texto libre"] {
        assert!(t0.contains(s), "{s}: {t0}");
    }
    assert!(p.pages[1].text().contains("Segunda página"));

    let bbox = shape(&m, 0, "Caja");
    assert_eq!((bbox.bbox.x, bbox.bbox.y, bbox.bbox.w, bbox.bbox.h), (cm(2.), cm(2.), cm(5.), cm(3.)));
    assert_eq!(bbox.fill, Some(Fill::Solid(Color::from_rgb(0xFF0000))));
    assert_eq!(bbox.line.as_ref().unwrap().color.unwrap().rgb, 0);
    assert_eq!(bbox.text.as_ref().unwrap().paragraphs[0].text(), "Hola caja");
    assert!(matches!(&bbox.kind, Kind::Geom { prst, .. } if prst == "rect"));

    // Rotation of 30 degrees clockwise: ODF's "rotate (-a)", and the centre is that of the rotated shape.
    let el = shape(&m, 0, "Elipse");
    assert!(matches!(&el.kind, Kind::Geom { prst, .. } if prst == "ellipse"));
    assert!((el.bbox.rot - 30.).abs() < 0.05, "{}", el.bbox.rot);
    assert_eq!((el.bbox.w, el.bbox.h), (cm(4.), cm(2.)));
    // ODF rotates the shape about its corner and then translates it: the centre is the translation plus
    // half the width and half the height, rotated.
    let a = -0.5235988f64;
    let (cx, cy) = (3. + 2. * a.cos() + 1. * a.sin(), 4. - 2. * a.sin() + 1. * a.cos());
    let center = ((el.bbox.x + el.bbox.w / 2) as f64 / CM, (el.bbox.y + el.bbox.h / 2) as f64 / CM);
    assert!((center.0 - cx).abs() < 0.01 && (center.1 - cy).abs() < 0.01, "{center:?} frente a {:?}", (cx, cy));

    assert!(matches!(&shape(&m, 0, "Estrella").kind, Kind::Geom { prst, .. } if prst == "star5"));

    let ln = shape(&m, 0, "Linea");
    assert!(matches!(&ln.kind, Kind::Connector(p) if p == "line"));
    assert_eq!((ln.bbox.x, ln.bbox.y, ln.bbox.w, ln.bbox.h, ln.bbox.fh, ln.bbox.fv), (cm(2.), cm(12.), cm(8.), cm(1.), false, false));
    let l = ln.line.as_ref().unwrap();
    assert_eq!((l.begin, l.end, l.dash, l.width, l.color.unwrap().rgb), (Some(ArrowHead::Triangle), Some(ArrowHead::Triangle), DashStyle::Own(300, 150), cm(0.2), 0x008000));

    let cam = |n: &str| match &shape(&m, 0, n).kind {
        Kind::Custom(v) => v[0].clone(),
        t => panic!("{n}: {t:?}"),
    };
    let poly = cam("Poli");
    assert!(!poly.fill && poly.cmds.len() == 3 && !poly.cmds.contains(&Cmd::Z));
    assert!(cam("Poligono").cmds.contains(&Cmd::Z));
    assert!(cam("Curva").cmds.iter().any(|c| matches!(c, Cmd::C(_))));

    let g = shape(&m, 0, "Grupo");
    assert!(matches!(&g.kind, Kind::Group(h) if h.len() == 2));
    assert_eq!((g.bbox.x, g.bbox.y, g.bbox.w, g.bbox.h), (cm(2.), cm(15.), cm(3.), cm(2.)));
    assert!(query(&m.slides[0].shapes, "G2").is_some());

    let t = shape(&m, 0, "Texto");
    assert_eq!(t.text.as_ref().unwrap().paragraphs[0].text(), "Texto libre");
    assert_eq!(t.fill, Some(Fill::Nothing));
    assert!(matches!(shape(&m, 0, "Imagen").kind, Kind::Image { .. }));

    // Glued connectors: shape ids and OOXML connection points (0 top, 1 left,
    // 2 bottom, 3 right). ODF point 1 (right) is OOXML's 3.
    let id = |n: &str| shape(&m, 0, n).id.unwrap();
    assert_ne!(id("Caja"), id("Elipse"));
    let c1 = shape(&m, 0, "Con1");
    // Down from the bottom, then across to the right side: one bend, turned a quarter.
    assert!(matches!(&c1.kind, Kind::Connector(p) if p == "bentConnector2"));
    assert_eq!(c1.bbox.rot, 90.);
    assert_eq!(c1.link, Some(Link { begin: Some((id("Caja"), 2)), end: Some((id("Elipse"), 3)) }));
    // Without a connection point, the side nearest to each end.
    let c2 = shape(&m, 0, "Con2");
    assert!(matches!(&c2.kind, Kind::Connector(p) if p == "straightConnector1"));
    assert_eq!(c2.link, Some(Link { begin: Some((id("Caja"), 3)), end: Some((id("Estrella"), 1)) }));
    let xml = part(&c.bytes, "ppt/slides/slide1.xml");
    assert!(xml.contains(&format!("<a:stCxn id=\"{}\" idx=\"2\"/>", id("Caja"))) && xml.contains(&format!("<a:endCxn id=\"{}\" idx=\"6\"/>", id("Elipse"))), "{xml}");
}

#[test]
fn editing_engine_accepts_drawing_pptx() {
    let c = to_pptx(&odg()).unwrap();
    let mut ed = presentation::edit::Editor::new(c.bytes.clone()).unwrap();
    assert_eq!(ed.num(), 2);
    let (_, shapes) = ed.draw(0, &mut render::Fonts::default()).unwrap();
    assert!(shapes.len() >= 12, "{}", shapes.len());
    let (_, shapes) = ed.draw(1, &mut render::Fonts::default()).unwrap();
    assert_eq!(shapes.len(), 1);
}

#[test]
fn pptx_to_odg_and_back() {
    let c = to_pptx(&odg()).unwrap();
    let d = from_pptx_drawing(&c.bytes).unwrap();
    // To inspect it by hand: RUSTYOFFICE_ODF_DUMP=folder cargo test.
    if let Ok(c) = std::env::var("RUSTYOFFICE_ODF_DUMP") {
        let _ = std::fs::write(std::path::PathBuf::from(c).join("dibujo.odg"), &d.bytes);
    }
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
    assert_eq!(crate::kind(&d.bytes), Some(crate::Kind::Drawing));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&d.bytes[..])).unwrap();
    let first = z.by_index(0).unwrap();
    assert_eq!((first.name().unwrap().to_string(), first.compression()), ("mimetype".into(), zip::CompressionMethod::Stored));
    drop(first);
    assert_eq!(part(&d.bytes, "mimetype"), "application/vnd.oasis.opendocument.graphics");
    assert!(part(&d.bytes, "META-INF/manifest.xml").contains("manifest:media-type=\"application/vnd.oasis.opendocument.graphics\""));
    let content = part(&d.bytes, "content.xml");
    for n in ["content.xml", "styles.xml", "meta.xml", "META-INF/manifest.xml"] {
        no_repeated_attrs(&part(&d.bytes, n));
        dom::read(part(&d.bytes, n).as_bytes()).unwrap();
    }
    assert!(content.contains("<office:drawing>") && !content.contains("<office:presentation>"));
    for no in ["presentation:notes", "presentation:class", "presentation:footer-decl", "presentation:settings", "smil:", "anim:", "presentation:placeholder"] {
        assert!(!content.contains(no), "{no}");
    }
    for snippet in ["<draw:polyline", "<draw:polygon", "<draw:path", "<draw:g", "<draw:connector", "draw:start-shape=", "draw:end-shape=", "draw:marker-start=", "<draw:line"] {
        assert!(content.contains(snippet), "{snippet}");
    }
    // Con1: bottom (2) to OOXML right (3 = ODF 1); Con2: right (3 = 1) to left (1 = 3).
    assert!(content.contains("draw:start-glue-point=\"2\"") && content.contains("draw:end-glue-point=\"1\"") && content.contains("draw:start-glue-point=\"1\"") && content.contains("draw:end-glue-point=\"3\""), "{content}");
    let est = part(&d.bytes, "styles.xml");
    assert!(est.contains("fo:page-width=\"29.7cm\"") && est.contains("fo:page-height=\"21cm\"") && est.contains("style:print-orientation=\"landscape\""));
    assert!(!est.contains("presentation:notes") && !est.contains("presentation:class"));

    // And to PPTX again: the same, shape by shape.
    let c2 = to_pptx(&d.bytes).unwrap();
    assert!(c2.warnings.is_empty(), "{:?}", c2.warnings);
    let (a, b) = (summary(&pptx_model(&c.bytes)), summary(&pptx_model(&c2.bytes)));
    assert_eq!(a, b);
    assert!(a.iter().any(|l| l.starts_with("Con1") && l.contains("enlace=(\"Caja\", 2)")) || a.iter().any(|l| l.starts_with("Con1") && l.contains("Caja")), "{a:#?}");
    assert_eq!(open(&c2.bytes, "dg_vuelta.pptx").pages.len(), 2);
}

#[test]
fn portrait_page_and_size() {
    let c = to_pptx(&odg_with("21cm", "29.7cm")).unwrap();
    let m = pptx_model(&c.bytes);
    assert_eq!((m.width, m.height), (cm(21.), cm(29.7)));
    let d = from_pptx_drawing(&c.bytes).unwrap();
    let est = part(&d.bytes, "styles.xml");
    assert!(est.contains("fo:page-width=\"21cm\"") && est.contains("fo:page-height=\"29.7cm\"") && est.contains("style:print-orientation=\"portrait\""), "{est}");
    // Larger than the engine can hold: it is clamped and a warning is given.
    let large = to_pptx(&odg_with("400cm", "21cm")).unwrap();
    assert!(large.warnings.iter().any(|a| a.contains("tamaño de la página")), "{:?}", large.warnings);
}

#[test]
fn flat_odg_matches_packaged() {
    let plain = to_pptx(fodg().as_bytes()).unwrap();
    let packed = to_pptx(&odg()).unwrap();
    assert!(plain.warnings.is_empty(), "{:?}", plain.warnings);
    assert_eq!(summary(&pptx_model(&plain.bytes)), summary(&pptx_model(&packed.bytes)));
    // The base64 image reaches the PPTX as a file.
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&plain.bytes[..])).unwrap();
    let png = (0..z.len()).filter_map(|i| z.name_for_index(i)?.ok().map(|n| n.to_string())).find(|n| n.starts_with("ppt/media/")).expect("la imagen");
    let mut b = vec![];
    z.by_name(&png).unwrap().read_to_end(&mut b).unwrap();
    assert!(b.starts_with(b"\x89PNG"));
    // Also with a byte order mark and leading spaces.
    let with_bom = format!("\u{feff}\n  {}", fodg());
    assert!(to_pptx(with_bom.as_bytes()).is_ok());
}

#[test]
fn flat_odp() {
    let f = format!(
        r#"{HEADER}<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="28cm" fo:page-height="15.75cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Fondo" style:page-layout-name="PM1"/></office:master-styles><office:body><office:presentation><draw:page draw:name="a" draw:master-page-name="Fondo"><draw:frame presentation:class="title" svg:x="1cm" svg:y="1cm" svg:width="20cm" svg:height="3cm"><draw:text-box><text:p>Título plano</text:p></draw:text-box></draw:frame></draw:page></office:presentation></office:body></office:document>"#
    );
    let c = to_pptx(f.as_bytes()).unwrap();
    let m = pptx_model(&c.bytes);
    assert_eq!((m.width, m.height), (cm(28.), cm(15.75)));
    assert!(open(&c.bytes, "dg_plano.pptx").pages[0].text().contains("Título plano"));
}

#[test]
fn pptx_placeholders_become_plain_shapes() {
    // A PPTX with title, body, notes, hidden slides and transitions (the native ODP, converted to PPTX).
    let pptx = to_pptx(&native_odp()).unwrap().bytes;
    let d = from_pptx_drawing(&pptx).unwrap();
    for a in ["Las transiciones no se guardan en un dibujo.", "Las notas del orador no se guardan en un dibujo.", "Un dibujo no tiene páginas ocultas: se ven todas."] {
        assert!(d.warnings.iter().any(|x| x == a), "{a}: {:?}", d.warnings);
    }
    let content = part(&d.bytes, "content.xml");
    no_repeated_attrs(&content);
    no_repeated_attrs(&part(&d.bytes, "styles.xml"));
    assert!(!content.contains(" presentation:") && !content.contains("<presentation:") && !content.contains(" smil:"), "{content}");
    let roundtrip = to_pptx(&d.bytes).unwrap();
    let (a, b) = (open(&pptx, "dg_a.pptx"), open(&roundtrip.bytes, "dg_b.pptx"));
    assert_eq!(a.pages.len(), b.pages.len());
    for (x, y) in a.pages.iter().zip(&b.pages) {
        let (mut p, mut q): (Vec<_>, Vec<_>) = (x.text().split_whitespace().map(String::from).collect(), y.text().split_whitespace().map(String::from).collect());
        p.sort();
        q.sort();
        assert_eq!(p, q);
    }
    // Also with LibreOffice's PPTX from the tests.
    let orig = fixed("slides.pptx");
    let d = from_pptx_drawing(&orig).unwrap();
    assert!(!part(&d.bytes, "content.xml").contains("presentation:class"));
    let v = to_pptx(&d.bytes).unwrap();
    assert_eq!(open(&v.bytes, "dg_c.pptx").pages.len(), open(&orig, "dg_d.pptx").pages.len());
}

#[test]
fn pptx_flips_to_odg_and_back() {
    // The line flipped on both axes, as the editor would leave it.
    let pptx = to_pptx(&odg()).unwrap().bytes;
    let relaid_out = relayout(&pptx, &|n, s| {
        if n != "ppt/slides/slide1.xml" {
            return s;
        }
        s.replacen("<a:xfrm><a:off x=\"720000\" y=\"4320000\"/>", "<a:xfrm flipH=\"1\" flipV=\"1\"><a:off x=\"720000\" y=\"4320000\"/>", 1)
    });
    let a = pptx_model(&relaid_out);
    let ln = shape(&a, 0, "Linea");
    assert!(ln.bbox.fh && ln.bbox.fv, "{:?}", ln.bbox);
    let d = from_pptx_drawing(&relaid_out).unwrap();
    let content = part(&d.bytes, "content.xml");
    // Flipping on both axes swaps the ends: it starts at (10, 13) and ends at (2, 12).
    assert!(content.contains("svg:x1=\"10cm\" svg:y1=\"13cm\" svg:x2=\"2cm\" svg:y2=\"12cm\""), "{content}");
    let b = pptx_model(&to_pptx(&d.bytes).unwrap().bytes);
    let ln2 = shape(&b, 0, "Linea");
    assert_eq!((ln2.bbox.x, ln2.bbox.y, ln2.bbox.w, ln2.bbox.h, ln2.bbox.fh, ln2.bbox.fv), (ln.bbox.x, ln.bbox.y, ln.bbox.w, ln.bbox.h, true, true));
}

#[test]
fn box_ends_and_connections() {
    let c = Rect { x: 100, y: 200, w: 40, h: 20, ..Default::default() };
    assert_eq!(c.ends(), ((100., 200.), (140., 220.)));
    assert_eq!(Rect { fh: true, ..c }.ends(), ((140., 200.), (100., 220.)));
    assert_eq!([0, 1, 2, 3].map(|i| c.connection(i).unwrap()), [(120., 200.), (100., 210.), (120., 220.), (140., 210.)]);
    assert_eq!(c.connection(4), None);
    // Rotated 90 degrees clockwise, the top point moves to the right.
    let g = Rect { rot: 90., ..c };
    let (x, y) = g.connection(0).unwrap();
    assert!((x - 130.).abs() < 1e-9 && (y - 210.).abs() < 1e-9, "{x} {y}");
}

#[test]
fn hostile_inputs_do_not_crash() {
    for b in [&b""[..], b"<", b"<office:document", b"<a/>", b"<?xml version='1.0'?><office:document/>", b"<!DOCTYPE a><office:document/>", b"\xEF\xBB\xBF<", b"   <!-- sin cerrar"] {
        assert!(to_pptx(b).is_err(), "{:?}", String::from_utf8_lossy(b));
    }
    assert!(to_pptx("<a>".repeat(100_000).as_bytes()).is_err());
    assert!(to_pptx(format!("<office:document>{}", "<draw:g>".repeat(5_000)).as_bytes()).is_err());
    let f = fodg();
    // Broken and empty binaries.
    for bad in ["!!!!", "", "iVBOR", "=====", "AAAA\u{0}AAAA"] {
        let r = f.replace(PNG64, bad);
        let _ = to_pptx(r.as_bytes());
    }
    // Absurd references: missing shapes, to itself, nonsensical points.
    for (de, a) in [("draw:start-shape=\"r1\"", "draw:start-shape=\"nada\""), ("draw:end-shape=\"e1\"", "draw:end-shape=\"Con1\" draw:id=\"Con1\""), ("draw:start-glue-point=\"2\"", "draw:start-glue-point=\"99999999999\""), ("draw:end-glue-point=\"1\"", "draw:end-glue-point=\"-1\""), ("draw:id=\"r1\"", "draw:id=\"\"")] {
        let r = f.replace(de, a);
        let c = to_pptx(r.as_bytes()).unwrap();
        let _ = from_pptx_drawing(&c.bytes).unwrap();
    }
    // Repeated ids: they must not produce repeated ids in the PPTX.
    let r = f.replace("draw:id=\"e1\"", "draw:id=\"r1\"");
    let c = to_pptx(r.as_bytes()).unwrap();
    let xml = part(&c.bytes, "ppt/slides/slide1.xml");
    let mut ids: Vec<&str> = xml.split("<p:cNvPr id=\"").skip(1).filter_map(|x| x.split('"').next()).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(n, ids.len(), "ids repetidos");
    // Truncations at several places and nonsensical numbers, in the flat and in the packaged file.
    for k in 1..24 {
        let mut c = f.len() * k / 24;
        while !f.is_char_boundary(c) {
            c -= 1;
        }
        let _ = to_pptx(f[..c].as_bytes());
    }
    let pptx = to_pptx(&odg()).unwrap().bytes;
    for k in 1..12 {
        let cut = |_: &str, s: String| {
            let mut c = s.len() * k / 12;
            while !s.is_char_boundary(c) {
                c -= 1;
            }
            s[..c].to_string()
        };
        let _ = to_pptx(&relayout(&odg(), &cut));
        let _ = from_pptx_drawing(&relayout(&pptx, &cut));
    }
    for d in ["99999999999999cm", "-1e308cm", "NaN", "1e400", "-99999999999999999999", "0", "inf"] {
        let _ = to_pptx(regex_simple(&f, d).as_bytes());
        let _ = to_pptx(&relayout(&odg(), &|_, s| regex_simple(&s, d)));
        let _ = from_pptx_drawing(&relayout(&pptx, &|_, s| regex_simple(&s, d)));
    }
    assert!(from_pptx_drawing(b"").is_err() && from_pptx_drawing(b"no es un zip").is_err());
}

/// The lighter faces of a shape go to ODP and come back.
#[test]
fn shades_of_paths_survive() {
    let p = "M 0 0 L 100 0 100 50 0 50 Z N K M 0 50 L 100 50 100 100 0 100 Z N";
    let x = format!(r#"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:mimetype="application/vnd.oasis.opendocument.presentation"><office:body><office:presentation><draw:page draw:name="a"><draw:custom-shape svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="4cm"><draw:enhanced-geometry svg:viewBox="0 0 100 100" draw:type="non-primitive" draw:enhanced-path="{p}"/></draw:custom-shape></draw:page></office:presentation></office:body></office:document>"#);
    let c = to_pptx(x.as_bytes()).unwrap();
    let mut q = ooxml::Package::from_bytes(c.bytes.clone()).unwrap();
    let slide = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert_eq!(slide.matches("fill=\"lightenLess\"").count(), 1, "{slide}");
    let mut q = ooxml::Package::from_bytes(from_pptx(&c.bytes).unwrap().bytes).unwrap();
    let back = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(back.contains("Z K N") && back.matches("K N").count() == 1, "{back}");
}

#[test]
fn warns_about_macros() {
    let mut q = ooxml::Package::from_bytes(odg_with("21cm", "29.7cm")).unwrap();
    q.set("Basic/Standard/M.xml", b"<x/>".to_vec());
    let c = to_pptx(&q.write().unwrap()).unwrap();
    assert!(c.warnings.iter().any(|a| a.contains("macros")), "{:?}", c.warnings);
}
