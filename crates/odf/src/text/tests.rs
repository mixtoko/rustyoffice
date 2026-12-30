//! ODT ↔ DOCX tests with documents built here.
use super::*;
use document::{Block as B, RunContent, Document};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;

/// 1×1 PNG.
pub const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

pub fn odt(styles: &str, autos: &str, body: &str, master_pages: &str) -> Vec<u8> {
    let content = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS} office:version="1.3"><office:font-face-decls><style:font-face style:name="Liberation Serif" svg:font-family="'Liberation Serif'"/></office:font-face-decls><office:automatic-styles>{autos}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"#);
    let est = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document-styles {NS} office:version="1.3"><office:styles><style:default-style style:family="paragraph"><style:paragraph-properties style:tab-stop-distance="1.25cm"/><style:text-properties style:font-name="Liberation Serif" fo:font-size="12pt"/></style:default-style><style:style style:name="Standard" style:family="paragraph"/><style:style style:name="Heading_20_1" style:display-name="Heading 1" style:family="paragraph" style:parent-style-name="Standard" style:default-outline-level="1"><style:text-properties fo:font-size="130%" fo:font-weight="bold"/></style:style><style:style style:name="Enfasis" style:family="text"><style:text-properties fo:font-style="italic"/></style:style>{styles}</office:styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" style:print-orientation="portrait" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm"/><style:header-style><style:header-footer-properties fo:min-height="0cm" fo:margin-bottom="0.5cm"/></style:header-style></style:page-layout><style:page-layout style:name="pm2"><style:page-layout-properties fo:page-width="29.7cm" fo:page-height="21cm" style:print-orientation="landscape" fo:margin-top="1cm" fo:margin-bottom="1cm" fo:margin-left="1cm" fo:margin-right="1cm"/></style:page-layout></office:automatic-styles><office:master-styles>{master_pages}</office:master-styles></office:document-styles>"#);
    let mut q = ooxml::Package::new(&[]);
    q.set("mimetype", b"application/vnd.oasis.opendocument.text".to_vec());
    q.set("content.xml", content.into_bytes());
    q.set("styles.xml", est.into_bytes());
    q.set("meta.xml", format!(r#"<office:document-meta {NS}><office:meta><dc:title>Prueba</dc:title></office:meta></office:document-meta>"#).into_bytes());
    q.set("Pictures/a.png", PNG.to_vec());
    q.write().unwrap()
}

const MASTER_PAGES: &str = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Cabecera <text:page-number text:select-page="current">1</text:page-number> de <text:page-count>3</text:page-count></text:p></style:header></style:master-page><style:master-page style:name="Apaisada" style:page-layout-name="pm2"/>"#;

fn rich() -> Vec<u8> {
    let autos = r##"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:text-align="center" fo:margin-left="1cm" fo:text-indent="-0.5cm" fo:line-height="150%"><style:tab-stops><style:tab-stop style:position="2cm" style:type="right" style:leader-text="."/></style:tab-stops></style:paragraph-properties></style:style>
<style:style style:name="P2" style:family="paragraph" style:parent-style-name="Standard" style:master-page-name="Apaisada"><style:paragraph-properties style:page-number="5"/></style:style>
<style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold" fo:color="#ff0000" style:text-underline-style="solid" style:text-underline-width="auto"/></style:style>
<style:style style:name="T2" style:family="text"><style:text-properties style:text-position="super 58%" fo:background-color="#ffff00" style:text-line-through-style="solid" fo:font-size="8pt"/></style:style>
<style:style style:name="Tabla1.A1" style:family="table-cell"><style:table-cell-properties fo:background-color="#cccccc" fo:border="0.5pt solid #000000" style:vertical-align="middle"/></style:style>
<style:style style:name="Tabla1.A" style:family="table-column"><style:table-column-properties style:column-width="4cm"/></style:style>
<style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="parallel" style:horizontal-pos="center" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="paragraph"/></style:style>
<text:list-style style:name="L1"><text:list-level-style-number text:level="1" style:num-suffix="." style:num-format="1"><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" text:list-tab-stop-position="1.27cm" fo:text-indent="-0.635cm" fo:margin-left="1.27cm"/></style:list-level-properties></text:list-level-style-number><text:list-level-style-bullet text:level="2" text:bullet-char="◦"><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.635cm" fo:margin-left="1.905cm"/></style:list-level-properties></text:list-level-style-bullet></text:list-style>"##;
    let body = r#"<text:h text:style-name="Heading_20_1" text:outline-level="1">Título <text:span text:style-name="Enfasis">uno</text:span></text:h>
<text:p text:style-name="P1">Hola   <text:span text:style-name="T1">negrita roja</text:span> y<text:s text:c="2"/>más<text:tab/>tab<text:line-break/>línea <text:span text:style-name="T2">sup</text:span><text:note text:id="n1" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>Nota al pie</text:p></text:note-body></text:note></text:p>
<text:p>Enlace a <text:a xlink:type="simple" xlink:href="https://ejemplo.org/">la web</text:a> y <text:bookmark-start text:name="m1"/>marca<text:bookmark-end text:name="m1"/>.<office:annotation><dc:creator>Ana</dc:creator><dc:date>2026-01-02T03:04:05</dc:date><text:p>Comentario</text:p></office:annotation></text:p>
<text:list text:style-name="L1"><text:list-item><text:p>uno</text:p><text:list><text:list-item><text:p>uno.a</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>dos</text:p></text:list-item></text:list>
<text:p>entre listas</text:p>
<text:list text:style-name="L1" text:continue-numbering="true"><text:list-item><text:p>tres</text:p></text:list-item></text:list>
<text:list text:style-name="L1"><text:list-item><text:p>otra vez uno</text:p></text:list-item></text:list>
<table:table table:name="Tabla1"><table:table-column table:style-name="Tabla1.A" table:number-columns-repeated="3"/><table:table-header-rows><table:table-row><table:table-cell table:style-name="Tabla1.A1" table:number-columns-spanned="2"><text:p>cab</text:p></table:table-cell><table:covered-table-cell/><table:table-cell><text:p>c3</text:p></table:table-cell></table:table-row></table:table-header-rows><table:table-row><table:table-cell table:number-rows-spanned="2"><text:p>alta</text:p></table:table-cell><table:table-cell><text:p>b2</text:p></table:table-cell><table:table-cell><text:p>b3</text:p></table:table-cell></table:table-row><table:table-row><table:covered-table-cell/><table:table-cell><text:p>c2</text:p></table:table-cell><table:table-cell><text:p>c3b</text:p></table:table-cell></table:table-row></table:table>
<text:p>Imagen <draw:frame draw:style-name="fr1" text:anchor-type="as-char" svg:width="2cm" svg:height="1cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame> y anclada <draw:frame draw:style-name="fr1" text:anchor-type="paragraph" svg:width="3cm" svg:height="3cm" svg:y="0.5cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>
<text:p>Cuadro <draw:frame text:anchor-type="as-char" svg:width="4cm"><draw:text-box fo:min-height="1cm"><text:p>dentro del cuadro</text:p></draw:text-box></draw:frame></text:p>
<text:p text:style-name="P2">Página apaisada</text:p>
<text:section text:style-name="S1" text:name="Sección1"><text:p>en columnas</text:p></text:section>"#;
    let autos = format!(r##"{autos}<style:style style:name="S1" style:family="section"><style:section-properties><style:columns fo:column-count="2" fo:column-gap="0.5cm"/></style:section-properties></style:style>"##);
    odt("", &autos, body, MASTER_PAGES)
}

/// Every XML part parses and no element repeats an attribute.
pub fn well_formed(b: &[u8]) {
    testdir::package::check("the document", b);
}

fn doc_texts(d: &Document) -> Vec<String> {
    let mut v = vec![];
    for s in &d.sections {
        document::paragraphs(&s.blocks, &mut |p| v.push(p.text()));
    }
    v
}
pub(super) fn open_docx(b: &[u8]) -> Document {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    let part = q.primary().unwrap();
    let n = q.xml(&part).unwrap();
    Document::read(&mut q, &part, &n, &mut Default::default()).unwrap()
}

#[test]
fn odt_to_docx_common_case() {
    let c = to_docx(&rich()).unwrap();
    let d = open_docx(&c.bytes);
    let t = doc_texts(&d);
    assert!(t.contains(&"Título uno".to_string()), "{t:?}");
    assert!(t.iter().any(|x| x == "Hola negrita roja y  más\ttab\nlínea sup"), "{t:?}");
    for s in ["uno", "uno.a", "dos", "tres", "otra vez uno", "cab", "alta", "c3b", "Página apaisada", "en columnas", "dentro del cuadro"] {
        assert!(t.iter().any(|x| x == s), "falta {s}: {t:?}");
    }
    // Two different pages and a section in columns.
    assert!(d.sections.len() >= 3, "{}", d.sections.len());
    let s0 = &d.sections[0];
    assert!((s0.width - 595.3).abs() < 1., "{}", s0.width);
    assert!(s0.headers.iter().any(|c| c.is_some()), "con encabezado");
    let ap = d.sections.iter().find(|s| s.width > s.height).expect("apaisada");
    assert_eq!(ap.page_num_start, Some(5));
    assert!(d.sections.iter().any(|s| s.columns == 2));
    assert_eq!(d.notes.len(), 1);
    // Character formatting.
    let mut bold = false;
    let mut sup = false;
    let mut link = false;
    for s in &d.sections {
        document::paragraphs(&s.blocks, &mut |p| {
            for x in &p.chunks {
                if let RunContent::Text(t) = &x.content {
                    if t.contains("negrita roja") {
                        bold = x.prop.bold && x.prop.underline.is_some() && x.prop.color.is_some();
                    }
                    if t == "sup" {
                        sup = x.prop.position > 0 && x.prop.strike && x.prop.background.is_some();
                    }
                    if t == "la web" {
                        link = x.prop.link.as_deref() == Some("https://ejemplo.org/");
                    }
                }
            }
        });
    }
    assert!(bold && sup && link, "{bold} {sup} {link}");
    // Lists: numbering that continues and that starts over.
    let mut marks = vec![];
    for s in &d.sections {
        document::paragraphs(&s.blocks, &mut |p| {
            if let Some(m) = &p.mark {
                marks.push((p.text(), m.text.clone()));
            }
        });
    }
    let m = |t: &str| marks.iter().find(|x| x.0 == t).map(|x| x.1.clone()).unwrap_or_default();
    assert_eq!((m("uno"), m("dos"), m("tres"), m("otra vez uno")), ("1.".into(), "2.".into(), "3.".into(), "1.".into()), "{marks:?}");
    assert_eq!(m("uno.a"), "◦");
    // Table with merged cells and a header.
    let table = d.sections.iter().flat_map(|s| &s.blocks).find_map(|b| if let B::Table(t) = b { Some(t) } else { None }).unwrap();
    assert_eq!(table.rows.len(), 3);
    assert!(table.rows[0].header);
    assert_eq!(table.rows[0].cells[0].columns, 2);
    assert!(table.rows[0].cells[0].background.is_some());
    assert_eq!(table.grid.len(), 3);
    assert!((table.grid[0] - 113.4).abs() < 1.);
    // Images: one inline and one anchored.
    let mut objects = vec![];
    for s in &d.sections {
        document::paragraphs(&s.blocks, &mut |p| {
            for x in &p.chunks {
                if let RunContent::Object(o) = &x.content {
                    objects.push(o.anchor.is_some());
                }
            }
        });
    }
    assert!(objects.contains(&true) && objects.contains(&false), "{objects:?}");
}

#[test]
fn round_trip_odt_docx_odt() {
    let original = odt_read::read(&rich()).unwrap();
    let docx = to_docx(&rich()).unwrap().bytes;
    well_formed(&docx);
    let odt2 = from_docx(&docx).unwrap().bytes;
    well_formed(&odt2);
    let roundtrip = odt_read::read(&odt2).unwrap();
    assert_eq!(original.texts(), roundtrip.texts());
    // And again: stable.
    let docx2 = to_docx(&odt2).unwrap().bytes;
    let d = open_docx(&docx2);
    assert_eq!(doc_texts(&d), doc_texts(&open_docx(&docx)));
    // Basic formatting survives.
    let query = |doc: &model::Doc, what: &str| -> Option<model::PropC> {
        let mut r = None;
        for s in &doc.sections {
            for b in &s.blocks {
                if let model::Block::P(p) = b {
                    for i in &p.ins {
                        if let model::Ins::Text { t, pc, .. } = i {
                            if t.contains(what) {
                                r = Some(pc.clone());
                            }
                        }
                    }
                }
            }
        }
        r
    };
    let a = query(&original, "negrita roja").unwrap();
    let b = query(&roundtrip, "negrita roja").unwrap();
    assert_eq!((a.bold, a.color.clone(), a.underline), (b.bold, b.color.clone(), b.underline));
    assert_eq!(roundtrip.sections.len(), original.sections.len());
    assert_eq!(roundtrip.comments.len(), 1);
    assert_eq!(roundtrip.media.len(), 1);
}

#[test]
fn docx_to_odt_and_back() {
    // A Word document made by our own editor.
    let mut e = document::edit::Editor::blank();
    let s = e.start();
    let s = e.write((s, s), "Primero  con dos espacios\tY tab", &[]).unwrap();
    let _ = s;
    let docx = e.bytes().unwrap();
    let odt = from_docx(&docx).unwrap();
    assert_eq!(odf_kind(&odt.bytes), Some(crate::Kind::Text));
    // Where its tabs go is said: a new document does not, and it is half an inch.
    let mut q = ooxml::Package::from_bytes(odt.bytes.clone()).unwrap();
    assert!(String::from_utf8_lossy(&q.part("styles.xml").unwrap()).contains("style:tab-stop-distance=\"36pt\""));
    let roundtrip = to_docx(&odt.bytes).unwrap();
    assert_eq!(doc_texts(&open_docx(&roundtrip.bytes)), doc_texts(&open_docx(&docx)));
}
fn odf_kind(b: &[u8]) -> Option<crate::Kind> {
    crate::kind(b)
}

#[test]
fn spaces_as_odf_reads_them() {
    let mut p = model::Paragraph::default();
    p.ins.push(model::Ins::Text { t: "  a  b ".into(), style: None, pc: Default::default() });
    p.ins.push(model::Ins::Text { t: " c".into(), style: None, pc: model::PropC { bold: Some(true), ..Default::default() } });
    let mut d = model::Doc::default();
    d.sections.push(model::Section { blocks: vec![model::Block::P(p)], ..Default::default() });
    let b = odt_write::write(&d).unwrap();
    let v = odt_read::read(&b).unwrap();
    assert_eq!(v.texts(), vec!["  a  b  c".to_string()]);
}

#[test]
fn page_breaks_between_paras() {
    let mut d = model::Doc::default();
    let t = |s: &str| model::Ins::Text { t: s.into(), style: None, pc: Default::default() };
    let p = model::Paragraph { ins: vec![t("a"), model::Ins::Break(model::Break::Page, None), t("b")], ..Default::default() };
    let q = model::Paragraph { ins: vec![model::Ins::Break(model::Break::Page, None)], ..Default::default() };
    let r = model::Paragraph { ins: vec![t("c")], ..Default::default() };
    d.sections.push(model::Section { blocks: vec![model::Block::P(p), model::Block::P(q), model::Block::P(r)], ..Default::default() });
    let b = odt_write::write(&d).unwrap();
    let v = odt_read::read(&b).unwrap();
    assert_eq!(v.texts(), d.texts());
    // That of `q` is at its end, where it was.
    let breaks: Vec<_> = v.sections[0].blocks.iter().filter_map(|b| if let model::Block::P(p) = b { Some((p.pp.page_break_before == Some(true), matches!(p.ins[..], [model::Ins::Break(model::Break::Page, _)]))) } else { None }).collect();
    assert_eq!(breaks, [(false, false), (true, false), (false, true), (false, false)]);
}

#[test]
fn broken_inputs_do_not_crash() {
    for b in [&b""[..], b"PK\x03\x04", b"<office:document", b"<?xml version='1.0'?><x/>"] {
        assert!(to_docx(b).is_err());
        assert!(from_docx(b).is_err());
    }
    // Excessive depth and huge repetitions.
    let depth = format!("<text:p>{}x{}</text:p>", "<text:span>".repeat(300), "</text:span>".repeat(300));
    assert!(to_docx(&odt("", "", &depth, MASTER_PAGES)).is_err());
    let huge = r#"<table:table><table:table-column table:number-columns-repeated="1000000000"/><table:table-row table:number-rows-repeated="1000000000"><table:table-cell table:number-columns-repeated="1000000000"/></table:table-row></table:table>"#;
    let c = to_docx(&odt("", "", huge, MASTER_PAGES));
    assert!(c.is_ok());
    // Truncations at any point of the file.
    let good = rich();
    for n in (0..good.len()).step_by(997) {
        let _ = to_docx(&good[..n]);
    }
}

#[test]
fn flat_odt() {
    let fodt = format!(r#"<?xml version="1.0" encoding="UTF-8"?><office:document {NS} office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:styles><style:style style:name="Standard" style:family="paragraph"/></office:styles><office:automatic-styles><style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style></office:automatic-styles><office:body><office:text><text:p>plano <text:span text:style-name="T1">negrita</text:span><draw:frame text:anchor-type="as-char" svg:width="1cm" svg:height="1cm"><draw:image><office:binary-data>iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==</office:binary-data></draw:image></draw:frame></text:p></office:text></office:body></office:document>"#);
    let c = to_docx(fodt.as_bytes()).unwrap();
    let d = open_docx(&c.bytes);
    assert_eq!(doc_texts(&d), vec!["plano negrita"]);
    let m = odt_read::read(fodt.as_bytes()).unwrap();
    assert_eq!(m.media.len(), 1);
    assert!(m.media[0].1.starts_with(b"\x89PNG"));
}

#[test]
fn tabs_from_margin() {
    let o = rich();
    let docx = to_docx(&o).unwrap().bytes;
    let tab = |d: &model::Doc| -> Vec<f32> {
        d.sections.iter().flat_map(|s| &s.blocks).filter_map(|b| if let model::Block::P(p) = b { p.pp.tabs.clone() } else { None }).flatten().map(|t| t.pos).collect()
    };
    let a = tab(&odt_read::read(&o).unwrap());
    // 2 cm of tab plus 1 cm of paragraph indent.
    assert!(a.iter().any(|p| (p - 85.04).abs() < 0.1), "{a:?}");
    let roundtrip = odt_read::read(&from_docx(&docx).unwrap().bytes).unwrap();
    let b = tab(&roundtrip);
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(&b) {
        assert!((x - y).abs() < 0.1, "{a:?} {b:?}");
    }
}

#[test]
fn same_texts_after_round_trip() {
    let docx = to_docx(&rich()).unwrap().bytes;
    let d = docx_read::read(&docx).unwrap();
    let b = odt_write::write(&d).unwrap();
    let v = odt_read::read(&b).unwrap();
    let (a, c) = (d.texts(), v.texts());
    for i in 0..a.len().max(c.len()) {
        if a.get(i) != c.get(i) {
            panic!("{i}: {:?} != {:?}\n{:?}\n{:?}", a.get(i), c.get(i), a, c);
        }
    }
}

#[test]
fn field_after_text_unchanged() {
    // How LibreOffice writes page numbers in DOCX.
    let footer = r#"<w:p><w:r><w:t xml:space="preserve">Página </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    let mut e = document::edit::Editor::blank();
    let _ = e.start();
    let docx = e.bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let i = x.find("<w:body>").unwrap() + 8;
    let x = format!("{}{footer}{}", &x[..i], &x[i..]);
    q.set("word/document.xml", x.into_bytes());
    let d = docx_read::read(&q.write().unwrap()).unwrap();
    let model::Block::P(p) = &d.sections[0].blocks[0] else { panic!() };
    assert!(matches!(&p.ins[..], [model::Ins::Text { t, .. }, model::Ins::Field { field: model::Field::Page, .. }] if t == "Página "), "{:?}", p.ins.len());
}

#[test]
fn warns_about_macros() {
    let mut q = ooxml::Package::from_bytes(odt("", "", "<text:p>x</text:p>", MASTER_PAGES)).unwrap();
    q.set("Basic/Standard/M.xml", b"<x/>".to_vec());
    let c = to_docx(&q.write().unwrap()).unwrap();
    assert!(c.warnings.iter().any(|a| a == crate::macros::NOTICE), "{:?}", c.warnings);
}

/// A chart goes from ODT to Word as a chart, with its workbook, and comes back.
#[test]
fn charts_round_trip() {
    let object = crate::chart::sample_object().replacen("<chart:plot-area ", "<chart:plot-area chart:distance=\"4.2cm\" ", 1);
    let frame = |anchor: &str| format!(r#"<text:p>Uno <draw:frame draw:style-name="fr1" {anchor} svg:width="10cm" svg:height="6cm"><draw:object xlink:href="./Object 1"/><draw:image xlink:href="./ObjectReplacements/Object 1"/><svg:desc>Resumen</svg:desc></draw:frame></text:p>"#);
    let content = format!(
        r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink"><office:automatic-styles><style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="parallel" style:vertical-rel="paragraph"/></style:style></office:automatic-styles><office:body><office:text>{}{}</office:text></office:body></office:document-content>"#,
        frame(r#"text:anchor-type="as-char""#),
        frame(r#"text:anchor-type="paragraph" svg:x="1cm" svg:y="2cm""#)
    );
    let mut q = ooxml::Package::new(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("content.xml", &content), ("Object 1/content.xml", &object), ("Object 1/styles.xml", crate::chart::SAMPLE_STYLES)]);
    let check = |b: &[u8]| {
        let r = super::to_docx(b).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let mut q = ooxml::Package::from_bytes(r.bytes.clone()).unwrap();
        let mut v: Vec<String> = q.relationships("word/document.xml").into_values().filter(|r| r.kind == "chart").map(|r| r.target).collect();
        v.sort();
        assert_eq!(v, ["word/charts/chart1.xml", "word/charts/chart2.xml"]);
        for part in v {
            let g = ooxml::chart::read(&q.xml(&part).unwrap(), &Default::default());
            crate::chart::check_sample(&g);
            let book = q.relationships(&part).into_values().next().unwrap().target;
            assert!(q.exists(&book), "{book}");
        }
        let d = q.xml("word/document.xml").unwrap();
        for k in ["inline", "anchor"] {
            let f = d.find(k).unwrap();
            assert!((f.child("extent").unwrap().num::<f64>("cx").unwrap() - 3_600_000.).abs() < 8_000.);
            assert_eq!(f.child("docPr").and_then(|n| n.attr("descr")), Some("Resumen"));
        }
        assert!(d.find("anchor").unwrap().child("wrapSquare").is_some());
        r.bytes
    };
    let docx = check(&q.write().unwrap());
    let odt = super::from_docx(&docx).unwrap();
    assert!(odt.warnings.is_empty(), "{:?}", odt.warnings);
    check(&odt.bytes);
    // As it was, with what Office does not have.
    let mut q = ooxml::Package::from_bytes(odt.bytes.clone()).unwrap();
    let mut part = |n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    assert_eq!((part("Chart 1/content.xml"), part("Chart 1/styles.xml")), (object, crate::chart::SAMPLE_STYLES.to_string()));
    assert!(part("META-INF/manifest.xml").contains("Chart 1/styles.xml"));
}

/// Word names the identifiers of its styles in its own language: they are still the known ones.
#[test]
fn styles_of_word_in_another_language() {
    let docx = to_docx(&odt("", "", r#"<text:h text:style-name="Heading_20_1" text:outline-level="1">Uno</text:h>"#, "")).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    for part in ["word/styles.xml", "word/document.xml"] {
        let x = String::from_utf8(q.part(part).unwrap()).unwrap();
        q.set(part, x.replace("\"Heading1\"", "\"Ttulo1\"").into_bytes());
    }
    let mut q = ooxml::Package::from_bytes(from_docx(&q.write().unwrap()).unwrap().bytes).unwrap();
    let x = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
    assert!(x.contains("style:name=\"Heading_20_1\" style:display-name=\"Heading 1\"") && !x.contains("Ttulo1"), "{x}");
}
/// The limit is for a row that says it is repeated, not for those written one by one.
#[test]
fn a_table_with_thousands_of_rows_is_read_whole() {
    let rows = |n: usize| -> String { (0..n).map(|i| format!("<table:table-row><table:table-cell><text:p>f{i}</text:p></table:table-cell></table:table-row>")).collect() };
    let read = |rows: &str| {
        let d = odt_read::read(&odt("", "", &format!("<table:table><table:table-column/>{rows}</table:table>"), "")).unwrap();
        let n = d.sections.iter().flat_map(|s| &s.blocks).find_map(|b| if let model::Block::T(t) = b { Some(t.rows.len()) } else { None });
        (n.unwrap(), d.warnings.len())
    };
    assert_eq!(read(&rows(9000)), (9000, 0));
    let bomb = "<table:table-row table:number-rows-repeated=\"4294967295\"><table:table-cell/></table:table-row>".repeat(20);
    let (n, warned) = read(&bomb);
    assert!(n < 9000 && warned == 1, "{n} {warned}");
}

/// A number with a million digits in a style is not read once and again for each one that has it.
#[test]
fn endless_numbers_in_a_style() {
    let n = "9".repeat(1_000_000);
    let all = |names: &[&str]| names.iter().map(|k| format!(" {k}=\"{n}\"")).collect::<String>();
    let paragraph = all(&["fo:margin-bottom", "fo:margin-left", "fo:text-indent", "fo:line-height", "fo:padding"]);
    let letters = all(&["fo:font-size", "style:text-position", "style:text-scale", "fo:letter-spacing", "style:font-name", "fo:language"]);
    let autos = format!(r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="{n}"><style:paragraph-properties{paragraph}><style:tab-stops><style:tab-stop style:position="{n}"/></style:tab-stops></style:paragraph-properties><style:text-properties{letters}/></style:style><style:style style:name="T1" style:family="text"><style:text-properties{letters}/></style:style><style:style style:name="g" style:family="graphic"><style:graphic-properties{}/></style:style>"#, all(&["fo:margin-left", "fo:padding", "draw:opacity", "svg:stroke-width", "fo:min-height", "draw:shadow-offset-x"]));
    let shape = r#"<draw:custom-shape text:anchor-type="paragraph" draw:style-name="g" svg:width="3cm" svg:height="1cm"><text:p text:style-name="P1">b</text:p><draw:enhanced-geometry draw:type="rectangle"/></draw:custom-shape>"#;
    let body = format!(r#"<text:p text:style-name="P1">a<text:span text:style-name="T1">b</text:span>{shape}</text:p>"#).repeat(2000);
    let t = testdir::CpuTimer::start();
    let docx = to_docx(&odt("", &autos, &body, MASTER_PAGES)).unwrap().bytes;
    assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
    let document = ooxml::Package::from_bytes(docx).unwrap().part("word/document.xml").unwrap().to_vec();
    assert_eq!(String::from_utf8_lossy(&document).matches("<wps:wsp>").count(), 2000);
}

/// A picture of 40 × 20 that is only seen in its left half.
fn half() -> Vec<u8> {
    render::image_write::png_of(&image::RgbaImage::from_fn(40, 20, |x, _| image::Rgba([200, 0, 0, if x < 20 { 255 } else { 0 }])).into()).unwrap()
}
fn first_object(e: &document::edit::Editor) -> u32 {
    let s = e.start();
    (0..9).find_map(|i| e.object_at(document::edit::TextPos { p: s.p, i })).expect("an object")
}
#[test]
fn the_outline_the_text_follows_goes_and_comes_back() {
    use document::edit::{Editor, NewShape, ShapeKind, Wrapper};
    let peak = vec![[0.5, 0.], [0.1, 0.9], [0.9, 0.9]];
    let near = |a: &[[f32; 2]], b: &[[f32; 2]]| a.len() == b.len() && a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 2e-3);
    let shape = NewShape { kind: ShapeKind::Ellipse, fill: Some(0xFF), shape_outline: None, text: String::new(), width: 80., height: 60., x: Some(50.), y: 0. };
    for (what, clip) in [("picture", [0.; 4]), ("picture", [0.25, 0., 0.25, 0.]), ("shape", [0.; 4])] {
        let mut e = Editor::blank();
        let s = (e.start(), e.start());
        if what == "shape" {
            e.insert_shape(s, &shape).unwrap();
        } else {
            e.insert_image(s, half(), "png", 40, 20).unwrap();
        }
        let id = first_object(&e);
        if clip != [0.; 4] {
            e.crop_object(s, id, clip).unwrap();
        }
        e.wrap(s, id, Wrapper::Narrow).unwrap();
        e.wrap_round(s, id, Some(peak.clone())).unwrap();
        assert!(near(&e.contour(id).unwrap().points, &peak), "{what} {clip:?}");
        let odt = super::from_docx(&e.bytes().unwrap()).unwrap();
        let x = String::from_utf8(ooxml::Package::from_bytes(odt.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
        assert!(what == "shape" || x.contains("style:wrap-contour=\"true\"") && x.contains("draw:contour-polygon"), "{x}");
        let e = Editor::new(super::to_docx(&odt.bytes).unwrap().bytes).unwrap();
        let c = e.contour(first_object(&e)).unwrap_or_else(|| panic!("{what} {clip:?}: no outline"));
        assert!(what == "shape" || near(&c.points, &peak), "{what} {clip:?}: {c:?}");
        assert!(!c.is_whole());
    }
}
/// As LibreOffice writes it, in pixels; and without one, that LibreOffice finds in the picture.
#[test]
fn the_outline_of_other_programs() {
    let read = |own: &str, mode: &str| {
        let style = format!(r#"<style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="parallel" style:wrap-contour="true" style:wrap-contour-mode="{mode}" style:horizontal-pos="from-left" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="paragraph"/></style:style>"#);
        let body = format!(r#"<text:p>uno <draw:frame draw:style-name="fr1" text:anchor-type="paragraph" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/m.png"/>{own}</draw:frame></text:p>"#);
        let mut q = ooxml::Package::from_bytes(odt("", &style, &body, "")).unwrap();
        q.set("Pictures/m.png", half());
        let e = document::edit::Editor::new(super::to_docx(&q.write().unwrap()).unwrap().bytes).unwrap();
        e.contour(first_object(&e)).unwrap()
    };
    let c = read(r#"<draw:contour-polygon svg:width="1.058cm" svg:height="0.529cm" svg:viewBox="0 0 40 20" draw:points="20,0 0,20 40,20 20,0" draw:recreate-on-edit="false"/>"#, "full");
    assert_eq!((c.points, c.through, c.edited), (vec![[0.5, 0.], [0., 1.], [1., 1.]], true, true));
    let c = read("", "outside");
    assert!(!c.through && c.points.iter().all(|p| p[0] <= 0.501), "{c:?}");
}

/// A picture cut to a shape, with a shadow, cropped and in two tones, as Word has it.
#[test]
fn a_picture_cut_to_a_shape() {
    let whole = |geometry: &str, more: &str, blip: &str, clip: &str| {
        let mut e = document::edit::Editor::blank();
        let s = (e.start(), e.start());
        e.insert_image(s, render::image_write::png_of(&image::RgbaImage::from_fn(40, 20, |x, _| image::Rgba([x as u8 * 6; 3].into_iter().chain([255]).collect::<Vec<_>>().try_into().unwrap())).into()).unwrap(), "png", 40, 20).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        let cut = |s: &str, a: &str, b: &str| s.split_once(a).unwrap().1.split_once(b).unwrap().0.to_string();
        let geo = format!("<a:prstGeom{}</a:prstGeom>", cut(&x, "<a:prstGeom", "</a:prstGeom>"));
        let id = cut(&x, "r:embed=\"", "\"");
        let fill = cut(&x, "<pic:blipFill>", "</pic:blipFill>");
        let x = x.replace(&fill, &format!("<a:blip r:embed=\"{id}\">{blip}</a:blip>{clip}<a:stretch><a:fillRect/></a:stretch>")).replace(&geo, &format!("{geometry}{more}"));
        q.set("word/document.xml", x.into_bytes());
        q.write().unwrap()
    };
    let art = |b: &[u8]| {
        let d = open_docx(b);
        let mut v = vec![];
        document::paragraphs(&d.sections[0].blocks, &mut |p| v.extend(p.chunks.iter().filter_map(|c| if let RunContent::Object(o) = &c.content { Some(o.drawing.clone()) } else { None })));
        let document::Drawing::Art(a) = v.remove(0) else { panic!("{v:?}") };
        a
    };
    let inside = |a: &document::art::Art| match a.inside.as_deref() {
        Some(document::Drawing::Image { data, clip, look }) => (render::image_read::dimensions(data).unwrap(), *clip, *look),
        x => panic!("{x:?}"),
    };
    let shadow = r#"<a:effectLst><a:outerShdw blurRad="50800" dist="38100" dir="2700000"><a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw></a:effectLst>"#;
    let two = r#"<a:duotone><a:srgbClr val="000060"/><a:srgbClr val="FFE0C0"/></a:duotone>"#;
    let crop = r#"<a:srcRect l="25000" r="25000"/>"#;
    let docx = whole(r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val 30000"/></a:avLst></a:prstGeom>"#, shadow, two, crop);
    let a = art(&docx);
    let (size, clip, look) = inside(&a);
    assert_eq!((size, clip, a.geometry.attr("prst")), ((40, 20), [0.25, 0., 0.25, 0.], Some("roundRect")));
    assert!(a.effects.is_some() && matches!(look.tone, ooxml::picture::Tone::Two([0, 0, 0x60], _)));

    let odt = super::from_docx(&docx).unwrap();
    assert!(odt.warnings.is_empty(), "{:?}", odt.warnings);
    well_formed(&odt.bytes);
    let x = String::from_utf8(ooxml::Package::from_bytes(odt.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    for k in ["<draw:custom-shape", "draw:fill=\"bitmap\"", "draw:shadow=\"visible\"", "ro:picture"] {
        assert!(x.contains(k), "{k}: {x}");
    }
    // Used many times, it is there once; cropped in another way, twice.
    let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
    let d = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let run = format!("<w:r><w:drawing>{}</w:drawing></w:r>", d.split_once("<w:drawing>").unwrap().1.split_once("</w:drawing>").unwrap().0);
    let d = d.replacen("</w:p>", &format!("{}{}</w:p>", run.repeat(6), run.replace("l=\"25000\"", "l=\"50000\"").repeat(3)), 1);
    q.set("word/document.xml", d.into_bytes());
    let many = super::from_docx(&q.write().unwrap()).unwrap();
    let names: Vec<String> = ooxml::Package::from_bytes(many.bytes).unwrap().names().filter(|n| n.to_lowercase().starts_with("pictures/")).map(String::from).collect();
    assert_eq!(names.len(), 2, "{names:?}");

    // It is again a picture: of what is seen, with its colours in it.
    let a = art(&super::to_docx(&odt.bytes).unwrap().bytes);
    let (size, clip, look) = inside(&a);
    assert_eq!((size, clip, a.geometry.attr("prst"), look.tone), ((20, 20), [0.; 4], Some("roundRect"), Default::default()));
    assert!(a.effects.is_some());

    // With a path of its own it is a shape, and what is not in ODF is told.
    let own = r#"<a:custGeom><a:avLst/><a:pathLst><a:path w="10" h="10"><a:moveTo><a:pt x="5" y="0"/></a:moveTo><a:lnTo><a:pt x="10" y="10"/></a:lnTo><a:lnTo><a:pt x="0" y="10"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom>"#;
    let odt = super::from_docx(&whole(own, "", "", "")).unwrap();
    assert!(odt.warnings.is_empty(), "{:?}", odt.warnings);
    assert!(art(&super::to_docx(&odt.bytes).unwrap().bytes).geometry.is("custGeom"));
    let inner = shadow.replace("outerShdw", "innerShdw");
    let odt = super::from_docx(&whole(r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#, &inner, two, "")).unwrap();
    assert_eq!(odt.warnings.len(), 1, "{:?}", odt.warnings);
}
/// ODF does not crop what fills a shape: it takes what is seen of it.
#[test]
fn the_picture_of_a_shape_stays_cropped() {
    use document::edit::{Editor, NewShape, ShapeKind};
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    e.insert_shape(s, &NewShape { kind: ShapeKind::Ellipse, fill: Some(0xFF), shape_outline: None, text: String::new(), width: 80., height: 60., x: Some(50.), y: 0. }).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let fill = format!("<a:solidFill>{}</a:solidFill>", x.split_once("<a:solidFill>").unwrap().1.split_once("</a:solidFill>").unwrap().0);
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let new = x.replacen(&fill, &format!("<a:blipFill><a:blip r:embed=\"rId77\"/><a:srcRect l=\"50000\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"), 1);
    q.set("word/document.xml", new.into_bytes());
    let part = "word/_rels/document.xml.rels";
    let rels = String::from_utf8(q.part(part).unwrap()).unwrap();
    q.set(part, rels.replace("</Relationships>", &format!("<Relationship Id=\"rId77\" Type=\"{r}/image\" Target=\"media/half.png\"/></Relationships>")).into_bytes());
    q.set("word/media/half.png", half());
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    if !types.contains("Extension=\"png\"") {
        q.set("[Content_Types].xml", types.replacen("<Default", "<Default Extension=\"png\" ContentType=\"image/png\"/><Default", 1).into_bytes());
    }
    let b = q.write().unwrap();
    let odt = super::from_docx(&b).unwrap();
    let mut q = ooxml::Package::from_bytes(odt.bytes).unwrap();
    let names: Vec<String> = q.names().filter(|n| n.to_lowercase().starts_with("pictures/")).map(String::from).collect();
    let sizes: Vec<_> = names.iter().filter_map(|n| render::image_read::dimensions(&q.part(n).unwrap())).collect();
    assert_eq!(sizes, [(20, 20)], "{names:?}");
}
