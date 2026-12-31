//! Page setup, page borders, column line and watermarks through ODT and back.
use super::tests::{well_formed, odt};
use super::*;
use document::edit::{PageSetup, Editor, Watermark};
use document::{RunContent, Drawing, Document, Side, Label, BorderStyle};

fn open(b: &[u8]) -> Document {
    Document::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap()).unwrap()
}
fn labels(d: &Document) -> Vec<Label> {
    let mut v = vec![];
    for s in &d.sections {
        for z in s.headers.iter().flatten() {
            document::paragraphs(z, &mut |p| {
                for t in &p.chunks {
                    if let RunContent::Object(o) = &t.content {
                        if let Drawing::Label(r) = &o.drawing {
                            v.push((**r).clone());
                        }
                    }
                }
            });
        }
    }
    v
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}

#[test]
fn page_borders_columns_and_watermark_round_trip() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Texto", &[]).unwrap();
    let mut d = PageSetup::from_section(&e.doc.sections[0]);
    d.page_num_format = "lowerRoman".into();
    d.page_num_start = Some(3);
    d.margin = [60., 50., 70., 80.];
    e.page_format(s, &d).unwrap();
    e.page_borders(s, Some(Side { thickness: 1., color: 0x1F4E79, style: BorderStyle::Simple, space: 12. })).unwrap();
    e.columns(s, 2).unwrap();
    e.column_line(s, true).unwrap();
    e.even_and_odd_headers(s, true).unwrap();
    e.watermark(s, Some(&Watermark { text: "BORRADOR".into(), font: "Carlito".into(), color: 0xC0C0C0, opacity: 0.5, diagonal: true })).unwrap();
    let docx = e.bytes().unwrap();
    let before = open(&docx);
    let o = from_docx(&docx).unwrap();
    well_formed(&o.bytes);
    let st = part(&o.bytes, "styles.xml");
    assert!(st.contains("style:num-format=\"i\"") && st.contains("fo:border-top=\"1pt solid #1F4E79\"") && st.contains("<style:column-sep") && st.contains("draw:name=\"PowerPlusWaterMarkObject"), "{st}");
    assert!(st.contains("draw:type=\"fontwork-plain-text\"") && st.contains("draw:transform=\"rotate (0.785"), "{st}");
    let roundtrip = open(&to_docx(&o.bytes).unwrap().bytes);
    let (a, b) = (&before.sections[0], &roundtrip.sections[0]);
    assert_eq!((b.page_num_format.as_str(), b.page_num_start), ("lowerRoman", Some(3)));
    for i in 0..4 {
        assert!((a.margin[i] - b.margin[i]).abs() < 0.2, "margen {i}: {:?} {:?}", a.margin, b.margin);
        let (x, y) = (a.borders[i].unwrap(), b.borders[i].expect("borde"));
        assert!((x.space - y.space).abs() < 0.2 && x.color == y.color && (x.thickness - y.thickness).abs() < 0.1, "{x:?} {y:?}");
    }
    assert!(b.text_borders && b.column_line && b.columns == 2);
    assert!(roundtrip.even_and_odd_headers);
    let r = labels(&roundtrip);
    assert!(!r.is_empty() && r.iter().all(|r| r.watermark && r.text == "BORRADOR" && (r.rotation - 45.).abs() < 0.1 && (r.opacity - 0.5).abs() < 0.01 && r.color == 0xC0C0C0 && &*r.font == "Carlito"), "{r:?}");
}

/// Word does not take more than 31 points from the text: beyond, it goes from the edge of the paper.
#[test]
fn wide_padding_of_a_page_border() {
    let mut q = ooxml::Package::from_bytes(odt("", "", "<text:p>Hola</text:p>", "<style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\"/>")).unwrap();
    let st = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
    let layout = "<style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:page-width=\"595pt\" fo:page-height=\"842pt\" fo:margin=\"24pt\" fo:border=\"4.5pt double #7f6000\" style:border-line-width=\"1.5pt 1.5pt 1.5pt\" fo:padding=\"42pt\"/></style:page-layout>";
    let (a, b) = (st.find("<style:page-layout style:name=\"pm1\"").unwrap(), st.rfind("</style:page-layout>").unwrap() + "</style:page-layout>".len());
    q.set("styles.xml", format!("{}{layout}{}", &st[..a], &st[b..]).into_bytes());
    let d = open(&to_docx(&q.write().unwrap()).unwrap().bytes);
    let s = &d.sections[0];
    assert!(!s.text_borders && s.margin.iter().all(|m| (m - 70.5).abs() < 0.1), "{:?}", s.margin);
    assert!(s.borders.iter().flatten().all(|b| (b.space - 24.).abs() < 0.6), "{:?}", s.borders);
}

/// In the middle of the page, said so that LibreOffice puts it there too; between uneven margins, between them.
#[test]
fn a_watermark_in_rtf_is_in_the_middle_of_the_page() {
    let rtf = |margin: [f32; 4]| {
        let mut e = Editor::blank();
        let s = e.write((e.start(), e.start()), "Text", &[]).unwrap();
        let d = PageSetup { margin, ..PageSetup::from_section(&e.doc.sections[0]) };
        e.page_format(s, &d).unwrap();
        e.watermark(s, Some(&Watermark { text: "DRAFT".into(), font: "Carlito".into(), color: 0xC0C0C0, opacity: 0.5, diagonal: true })).unwrap();
        String::from_utf8(to_rtf(&e.bytes().unwrap(), &mut |_, _| None).unwrap().bytes).unwrap()
    };
    let (even, uneven) = (rtf([70., 50., 70., 80.]), rtf([60., 50., 90., 80.]));
    assert!(even.contains(r"{\sn posrelv}{\sv 1}") && even.contains(r"\shpbypage"), "{even}");
    assert!(uneven.contains(r"{\sn posrelv}{\sv 0}") && uneven.contains(r"\shpbymargin"), "{uneven}");
}
#[test]
fn libreoffice_watermark() {
    // As LibreOffice writes it (Format > Watermark).
    let autos = r##"<style:style style:name="Mgr1" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="solid" draw:fill-color="#c9211e" draw:opacity="30%" style:run-through="background" style:wrap="run-through" style:vertical-pos="middle" style:vertical-rel="page-content" style:horizontal-pos="center" style:horizontal-rel="page-content"/></style:style><style:style style:name="MP2" style:family="paragraph"><style:text-properties fo:font-family="Liberation Sans" fo:font-size="1pt"/></style:style>"##;
    let master_pages = r##"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p><draw:custom-shape text:anchor-type="char" draw:z-index="1" draw:name="PowerPlusWaterMarkObject1" draw:style-name="Mgr1" draw:text-style-name="MP2" svg:width="15.876cm" svg:height="3.977cm" draw:transform="rotate (0.785398163397448) translate (0.98cm 16.56cm)"><text:p text:style-name="MP2">SECRETO</text:p><draw:enhanced-geometry draw:text-path="true" draw:type="fontwork-plain-text"/></draw:custom-shape>Cabecera</text:p></style:header></style:master-page>"##;
    let b = odt(autos, "", "<text:p>Hola</text:p>", master_pages);
    // The automatic styles of the header live in styles.xml: put them there too.
    let b = {
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let s = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap().replacen("<office:automatic-styles>", &format!("<office:automatic-styles>{autos}"), 1);
        q.set("styles.xml", s.into_bytes());
        q.write().unwrap()
    };
    let c = to_docx(&b).unwrap();
    assert!(!c.warnings.iter().any(|a| a.contains("formas")), "{:?}", c.warnings);
    let d = open(&c.bytes);
    let r = labels(&d);
    assert_eq!(r.len(), 1, "{r:?}");
    assert!(r[0].watermark && r[0].text == "SECRETO" && (r[0].rotation - 45.).abs() < 0.1 && r[0].color == 0xC9211E && (r[0].opacity - 0.3).abs() < 0.01 && &*r[0].font == "Liberation Sans", "{r:?}");
    // The header text is still there.
    let mut t = String::new();
    document::paragraphs(d.sections[0].headers[0].as_ref().unwrap(), &mut |p| t.push_str(&p.text()));
    assert_eq!(t, "Cabecera");
}

/// Writes the ODT of the round trip into `$PAGINA_ODT`, to look at it in LibreOffice.
#[test]
#[ignore]
fn write_for_libreoffice() {
    let Ok(path) = std::env::var("PAGINA_ODT") else { return };
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, &"Texto de prueba para ver la página. ".repeat(60), &[]).unwrap();
    e.page_borders(s, Some(Side { thickness: 1.5, color: 0x1F4E79, style: BorderStyle::Double, space: 12. })).unwrap();
    e.columns(s, 2).unwrap();
    e.column_line(s, true).unwrap();
    e.watermark(s, Some(&Watermark { text: "BORRADOR".into(), font: "Carlito".into(), color: 0xC00000, opacity: 0.5, diagonal: true })).unwrap();
    std::fs::write(&path, from_docx(&e.bytes().unwrap()).unwrap().bytes).unwrap();
}

#[test]
fn restarted_and_continued_lists_via_odt() {
    use document::edit::{ParaFormat, TextPos};
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for (i, t) in ["a", "b", "medio", "c", "d", "e"].iter().enumerate() {
        if i > 0 {
            s = e.split(s).unwrap();
        }
        s = e.write(s, t, &[]).unwrap();
    }
    let mut ps = vec![];
    let mut q = Some(e.start().p);
    while let Some(x) = q {
        ps.push(x);
        q = e.neighbor(x, 1);
    }
    let s = |p: u32| (TextPos { p, i: 0 }, TextPos { p, i: 0 });
    e.paragraphs_with((s(ps[0]).0, s(ps[1]).1), &ParaFormat::List(Some(true))).unwrap();
    e.paragraphs_with((s(ps[3]).0, s(ps[5]).1), &ParaFormat::List(Some(true))).unwrap();
    e.restart_list(s(ps[3]), None).unwrap();
    e.restart_list(s(ps[5]), Some(9)).unwrap();
    let marks = |d: &Document| {
        let mut v = vec![];
        document::paragraphs(&d.sections[0].blocks, &mut |p| v.push(p.mark.as_ref().map(|m| m.text.clone()).unwrap_or_default()));
        v
    };
    let docx = e.bytes().unwrap();
    let before = marks(&open(&docx));
    assert_eq!(before[..6], ["1.", "2.", "", "3.", "4.", "9."]);
    let roundtrip = open(&to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes);
    assert_eq!(marks(&roundtrip)[..6], before[..6]);
}

#[test]
fn captions_via_odt() {
    use document::edit::TextPos;
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "imagen", &[]).unwrap();
    e.insert_caption(s, "Tabla", "Ventas").unwrap();
    let begin = e.start().p;
    e.insert_table_of_figures((TextPos { p: begin, i: 0 }, TextPos { p: begin, i: 0 }), "Tabla", "Índice de tablas", &|_| Some(1)).unwrap();
    let docx = e.bytes().unwrap();
    let o = from_docx(&docx).unwrap();
    well_formed(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    assert!(c.contains("<text:sequence-decl text:display-outline-level=\"0\" text:name=\"Tabla\"/>") && c.contains("text:name=\"Tabla\" text:formula=\"ooow:Tabla+1\" style:num-format=\"1\">1</text:sequence>"), "{c}");
    let v = to_docx(&o.bytes).unwrap().bytes;
    let x = part(&v, "word/document.xml");
    assert!(x.contains("SEQ Tabla \\* ARABIC"), "{x}");
    let mut t = vec![];
    document::paragraphs(&open(&v).sections[0].blocks, &mut |p| t.push(p.text()));
    assert!(t.iter().any(|t| t == "Tabla 1: Ventas"), "{t:?}");
    assert!(t.iter().any(|t| t == "Tabla 1: Ventas\t1"), "{t:?}");
}

/// The number of the chapter goes in the sequence itself, and its declaration says how.
#[test]
fn captions_with_chapters_via_odt() {
    let field = |i: &str, t: &str| format!("<w:fldSimple w:instr=\" {i} \"><w:r><w:t>{t}</w:t></w:r></w:fldSimple>");
    let text = |t: &str| format!("<w:r><w:t xml:space=\"preserve\">{t}</w:t></w:r>");
    let caption = |n: &str| format!("<w:p>{}{}{}{}{}</w:p>", text("Mapa "), field("STYLEREF 1 \\s", "2"), text("-"), field("SEQ Mapa \\* ROMAN \\s 1", n), text(". Costa"));
    let mut e = document::edit::Editor::blank();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    let i = x.find("<w:body>").unwrap() + 8;
    q.set("word/document.xml", format!("{}{}{}<w:p>{}</w:p>{}", &x[..i], caption("I"), caption("II"), field("STYLEREF 1 \\s", "2"), &x[i..]).into_bytes());
    let docx = q.write().unwrap();
    let odt = from_docx(&docx).unwrap().bytes;
    well_formed(&odt);
    let c = part(&odt, "content.xml");
    assert!(c.contains("<text:sequence-decl text:display-outline-level=\"1\" text:separation-character=\"-\" text:name=\"Mapa\"/>"), "{c}");
    assert!(c.contains("style:num-format=\"I\">2-II</text:sequence>"), "{c}");
    let back = part(&to_docx(&odt).unwrap().bytes, "word/document.xml");
    // The one alone goes as a field that ODF does not have.
    assert_eq!((back.matches("STYLEREF 1 \\s").count(), back.matches("SEQ Mapa \\* ROMAN \\s 1").count()), (3, 2), "{back}");
    let mut t = vec![];
    document::paragraphs(&open(&to_docx(&odt).unwrap().bytes).sections[0].blocks, &mut |p| t.push(p.text()));
    assert_eq!(t[..3], ["Mapa 2-I. Costa", "Mapa 2-II. Costa", "2"]);
}

/// The page styles of an ODT keep their names; one that is changed apart gets another.
#[test]
fn names_of_page_styles() {
    use document::edit::Editor;
    let autos = r#"<style:style style:name="P1" style:family="paragraph" style:master-page-name="Primera"/><style:style style:name="P2" style:family="paragraph" style:master-page-name="Tapa_20_y_20_más"/><style:style style:name="P3" style:family="paragraph" style:master-page-name="Apaisada"/>"#;
    let body = r#"<text:p text:style-name="P2">Tapa</text:p><text:p text:style-name="P1">Uno</text:p><text:p text:style-name="P3">Dos</text:p>"#;
    let master_pages = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/><style:master-page style:name="Tapa_20_y_20_más" style:display-name="Tapa &amp; &quot;más&quot;" style:page-layout-name="pm1"/><style:master-page style:name="Primera" style:page-layout-name="pm1" style:next-style-name="Resto"><style:header><text:p>A</text:p></style:header></style:master-page><style:master-page style:name="Resto" style:page-layout-name="pm1"><style:header><text:p>B</text:p></style:header></style:master-page><style:master-page style:name="Apaisada" style:page-layout-name="pm2"/>"#;
    let docx = crate::text::to_docx(&odt("", autos, body, master_pages)).unwrap().bytes;
    let names = |b: &[u8]| -> Vec<String> { part(b, "styles.xml").split("<style:master-page ").skip(1).map(|x| x.split(" style:page-layout-name").next().unwrap().to_string()).collect() };
    let same = ["style:name=\"Tapa_20__26__20__22_m_e1_s_22_\" style:display-name=\"Tapa &amp; &quot;más&quot;\"", "style:name=\"Resto\"", "style:name=\"Primera\"", "style:name=\"Apaisada\""];
    let b = crate::text::from_docx(&docx).unwrap().bytes;
    assert_eq!(names(&b), same);
    // Again, after going through the editor.
    let mut e = Editor::new(crate::text::to_docx(&b).unwrap().bytes).unwrap();
    let s = e.start();
    e.write((s, s), "x", &[]).unwrap();
    let d = PageSetup::from_section(&e.doc.sections[0]);
    e.page_format((s, s), &PageSetup { margin: [70., 60., 50., 40.], ..d }).unwrap();
    assert_eq!(names(&crate::text::from_docx(&e.bytes().unwrap()).unwrap().bytes), same);
    // Two of the same name that are not alike.
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap().replace("ro:page=\"Apaisada\"", "ro:page=\"Resto\"");
    q.set("word/document.xml", x.into_bytes());
    assert_eq!(names(&crate::text::from_docx(&q.write().unwrap()).unwrap().bytes)[3], "style:name=\"Resto_20_4\" style:display-name=\"Resto 4\"");
}

#[test]
fn overlines_round_trip() {
    use document::edit::{CharFormat, TextPos};
    use document::Underline;
    let mut e = Editor::blank();
    let s = e.write((e.start(), e.start()), "abcd", &[]).unwrap();
    let lines = [(Underline::Simple, None), (Underline::Double, Some(0xFF0000)), (Underline::Wave, None), (Underline::Dashed, Some(0x0000FF))];
    let at = |i: usize| TextPos { p: s.0.p, i: i as u32 };
    for (i, l) in lines.iter().enumerate() {
        e.format_value((at(i), at(i + 1)), &[CharFormat::Overline(Some(*l))]).unwrap();
    }
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let x = part(&o.bytes, "content.xml");
    assert!(x.contains("style:text-overline-style=\"solid\" style:text-overline-type=\"double\"") && x.contains("style:text-overline-color=\"#FF0000\""), "{x}");
    let d = open(&to_docx(&o.bytes).unwrap().bytes);
    let mut v = vec![];
    document::paragraphs(&d.sections[0].blocks, &mut |p| v.extend(p.chunks.iter().map(|c| c.prop.overline)));
    assert_eq!(v, lines.map(Some));
}

#[test]
fn gutter_and_mirrored_margins_via_odt() {
    use document::edit::Editor;
    let mut e = Editor::new(document::blank::template().write().unwrap()).unwrap();
    let s = (e.start(), e.start());
    let s = e.write(s, "hola", &[]).unwrap();
    let was = PageSetup::from_section(&e.doc.sections[0]);
    let s = e.page_format(s, &PageSetup { margin: [70., 60., 50., 40.], gutter: 30., ..was }).unwrap();
    e.mirror_margins(s, true).unwrap();
    let b = crate::text::from_docx(&e.bytes().unwrap()).unwrap().bytes;
    let x = part(&b, "styles.xml");
    assert!(x.contains("style:page-usage=\"mirrored\"") && x.contains("loext:margin-gutter=\"30pt\""), "{x}");
    let e = Editor::new(crate::text::to_docx(&b).unwrap().bytes).unwrap();
    let d = PageSetup::from_section(&e.doc.sections[0]);
    assert!(e.doc.mirrored && d.gutter == 30. && d.margin == [70., 60., 50., 40.], "{d:?}");
}

/// The colour behind a header is drawn for Word, and in the ODT it is of the page again, unless it is not as it was.
#[test]
fn colour_behind_headers_goes_back() {
    let with = |head: &str, foot: &str, more: &str| {
        let master = format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>head</text:p></style:header>{more}<style:footer><text:p>foot</text:p></style:footer></style:master-page>"#);
        let b = odt("", "", r#"<text:p text:style-name="Standard">x</text:p>"#, &master);
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let s = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap();
        let old = r#"<style:header-style><style:header-footer-properties fo:min-height="0cm" fo:margin-bottom="0.5cm"/></style:header-style>"#;
        assert!(s.contains(old));
        let part = |k: &str, side: &str, c: &str| format!(r#"<style:{k}-style><style:header-footer-properties fo:min-height="1cm" fo:margin-{side}="0.5cm"{c}/></style:{k}-style>"#);
        q.set("styles.xml", s.replacen(old, &(part("header", "bottom", head) + &part("footer", "top", foot)), 1).into_bytes());
        to_docx(&q.write().unwrap()).unwrap().bytes
    };
    let color = |c: &str| format!(r##" fo:background-color="#{c}" draw:fill="solid" draw:fill-color="#{c}""##);
    let drawn = |b: &[u8]| {
        let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
        q.names().filter(|n| n.contains("header") || n.contains("footer")).map(String::from).collect::<Vec<_>>().iter().map(|n| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap().matches("<wp:anchor").count()).sum::<usize>()
    };
    let styles = |b: &[u8]| part(&from_docx(b).unwrap().bytes, "styles.xml");
    let left = "<style:header-left><text:p>left</text:p></style:header-left>";
    for more in ["", left] {
        let b = with(&color("ffeedd"), &color("aabbcc"), more);
        assert_eq!(drawn(&b), if more.is_empty() { 2 } else { 3 });
        let x = styles(&b);
        assert!(x.contains(&color("ffeedd")) && x.contains(&color("aabbcc")) && !x.contains("<draw:"), "{x}");
        // And again after the editor has been there.
        let mut e = Editor::new(b).unwrap();
        let s = (e.start(), e.start());
        e.write(s, "more", &[]).unwrap();
        let x = styles(&e.bytes().unwrap());
        assert!(x.contains(&color("ffeedd")) && !x.contains("<draw:"), "{x}");
    }
    // Nothing is behind, or it is no longer the same in the document.
    assert!(!styles(&with("", "", "")).contains("background-color"));
    let b = with(&color("ffeedd"), "", "");
    let changed = |f: &dyn Fn(String) -> String| {
        let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
        for n in q.names().filter(|n| n.contains("header")).map(String::from).collect::<Vec<_>>() {
            let s = f(String::from_utf8(q.part(&n).unwrap().to_vec()).unwrap());
            q.set(&n, s.into_bytes());
        }
        styles(&q.write().unwrap())
    };
    let x = changed(&|s| s.replace("FFEEDD", "112233"));
    assert!(!x.to_lowercase().contains("ffeedd") && x.contains("112233") && x.contains("<draw:"), "{x}");
    // Taller by hand.
    let x = changed(&|s| {
        let old = s.split("cy=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
        s.replace(&format!("cy=\"{old}\""), "cy=\"900000\"")
    });
    assert!(!x.contains(&color("ffeedd")) && x.contains("<draw:"), "{x}");
}

/// A first page of a style that leads to another: each one keeps its name, its margins and its headers.
#[test]
fn a_style_for_the_first_page_stays_apart() {
    let layout = |n: &str, margin: &str, more: &str| format!(r#"<style:page-layout style:name="{n}"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" style:print-orientation="portrait" fo:margin-top="{margin}" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm"{more}/><style:header-style><style:header-footer-properties fo:min-height="1cm" fo:margin-bottom="0.5cm"/></style:header-style><style:footer-style/></style:page-layout>"#);
    let doc = |more: &str, first: &str, rest: &str, [one, two]: [&str; 2]| {
        let masters = format!(r#"<style:master-page style:name="First_20_Page" style:display-name="First Page" style:page-layout-name="pmA" style:next-style-name="Standard">{first}</style:master-page><style:master-page style:name="Standard" style:page-layout-name="pmB">{rest}</style:master-page>"#);
        let autos = r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard" style:master-page-name="First_20_Page"/><style:style style:name="P2" style:family="paragraph" style:parent-style-name="Standard" style:master-page-name="Standard"/>"#;
        let b = odt("", autos, r#"<text:p text:style-name="P1">cover</text:p><text:p text:style-name="P2">other</text:p>"#, &masters);
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let s = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap();
        q.set("styles.xml", s.replacen("</office:automatic-styles>", &(layout("pmA", one, more) + &layout("pmB", two, "") + "</office:automatic-styles>"), 1).into_bytes());
        to_docx(&q.write().unwrap()).unwrap().bytes
    };
    let header = |t: &str| format!("<style:header><text:p>{t}</text:p></style:header>");
    let masters = |b: &[u8]| {
        let x = part(&from_docx(b).unwrap().bytes, "styles.xml");
        x.split("<style:master-page ").skip(1).map(|m| {
            let of = |k: &str| m.split(&format!("{k}=\"")).nth(1).map_or("", |s| s.split('"').next().unwrap()).to_string();
            let l = x.split(&format!("<style:page-layout style:name=\"{}\"", of("style:page-layout-name"))).nth(1).unwrap();
            let top = l.split("fo:margin-top=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
            let m = m.split("</style:master-page>").next().unwrap();
            let paragraphs = m.matches("<text:p").count();
            (of("style:name"), of("style:next-style-name"), top, ["one", "two"].map(|t| m.contains(&format!(">{t}<"))), paragraphs)
        }).collect::<Vec<_>>()
    };
    let page = |n: &str, next: &str, top: &str, texts: [bool; 2]| (n.to_string(), next.to_string(), top.to_string(), texts, texts.iter().filter(|t| **t).count());
    for (a, b) in [(true, true), (true, false), (false, true), (false, false)] {
        let of = |on: bool, t: &str| if on { header(t) } else { String::new() };
        let d = doc("", &of(a, "one"), &of(b, "two"), ["5cm", "2cm"]);
        let expected = [page("Standard", "", "2cm", [false, b]), page("First_20_Page", "Standard", "5cm", [a, false])];
        assert_eq!(masters(&d), expected, "{a} {b}");
        let mut e = Editor::new(d).unwrap();
        let s = (e.start(), e.start());
        e.write(s, "more", &[]).unwrap();
        assert_eq!(masters(&e.bytes().unwrap()), expected, "{a} {b}, edited");
    }
    // With other margins it is one page, as Word has it.
    let mut e = Editor::new(doc("", &header("one"), &header("two"), ["5cm", "2cm"])).unwrap();
    let s = (e.start(), e.start());
    let mut p = PageSetup::from_section(&e.doc.sections[0]);
    p.margin[3] = 100.;
    e.page_format(s, &p).unwrap();
    let v = masters(&e.bytes().unwrap());
    assert!(v.iter().all(|m| m.1.is_empty()) && v.iter().any(|m| m.3 == [true, true]), "{v:?}");
    // With something in the empty line that makes the room of the others, too.
    let mut q = ooxml::Package::from_bytes(doc("", &header("one"), &header("two"), ["2cm", "5cm"])).unwrap();
    let mut done = 0;
    for n in q.names().filter(|n| n.contains("header")).map(String::from).collect::<Vec<_>>() {
        let s = String::from_utf8(q.part(&n).unwrap().to_vec()).unwrap();
        let v: Vec<&str> = s.split_inclusive("</w:p>").collect();
        let room = |p: &&str| p.contains("w:lineRule=\"exact\"") && !p.contains("<w:t");
        done += v.iter().filter(|p| room(p)).count();
        let s: String = v.iter().map(|p| if room(p) { p.replace("</w:p>", "<w:r><w:t>typed</w:t></w:r></w:p>") } else { p.to_string() }).collect();
        q.set(&n, s.into_bytes());
    }
    let v = masters(&q.write().unwrap());
    assert!(done > 0 && v.iter().all(|m| m.1.is_empty()) && v[0].2 != "5cm" && v[0].3 == [true, true], "{v:?}");
    // Only one colour is seen here, so they are not told apart if each one has its own.
    assert!(masters(&doc(r##" fo:background-color="#ffeedd""##, &header("one"), &header("two"), ["5cm", "2cm"])).iter().all(|m| m.1.is_empty()));
}

/// What is written in the header of the other pages is not seen in the first one, that has a style of its own, also
/// when both began empty or with the same.
#[test]
fn a_new_header_is_not_for_a_first_page_with_its_own_style() {
    use document::edit::header_text::Pages;
    for (first, rest) in [("", ""), ("", "<style:footer><text:p>foot</text:p></style:footer>"), ("<style:header><text:p>same</text:p></style:header>", "<style:header><text:p>same</text:p></style:header>")] {
        let masters = format!(r#"<style:master-page style:name="First_20_Page" style:display-name="First Page" style:page-layout-name="pm1" style:next-style-name="Standard">{first}</style:master-page><style:master-page style:name="Standard" style:page-layout-name="pm1">{rest}</style:master-page>"#);
        let autos = r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard" style:master-page-name="First_20_Page"/>"#;
        let b = odt("", autos, r#"<text:p text:style-name="P1">cover</text:p>"#, &masters);
        let mut e = Editor::new(to_docx(&b).unwrap().bytes).unwrap();
        if e.story_start(0, false, Pages::Usual).is_none() {
            e.begin_edge(0, false, Pages::Usual).unwrap();
        }
        let at = e.story_start(0, false, Pages::Usual).unwrap();
        e.write((at, at), "new", &[]).unwrap();
        let seen = |e: &Editor| [Pages::First, Pages::Usual].map(|p| e.story_start(0, false, p).map_or(String::new(), |p| e.text_before(document::edit::TextPos { i: e.len(p.p), ..p })));
        let was = if first.is_empty() { "" } else { "same" };
        let want = [was.to_string(), format!("new{was}")];
        assert_eq!(seen(&e), want);
        let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
        assert_eq!(seen(&Editor::new(to_docx(&odt).unwrap().bytes).unwrap()), want);
        let x = part(&odt, "styles.xml");
        assert!(x.contains("style:next-style-name=") || x.contains("header-first>"), "{x}");
    }
}

/// A section after a cover with a style of its own has no cover: its header and its footer are written for all of its
/// pages, those of the first section stay as they were, and without the break it is all as before.
#[test]
fn a_new_section_after_a_first_page_with_its_own_style() {
    use document::edit::{header_text::Pages, TextPos};
    let masters = r#"<style:master-page style:name="First_20_Page" style:display-name="First Page" style:page-layout-name="pm1" style:next-style-name="Standard"/><style:master-page style:name="Standard" style:page-layout-name="pm1"><style:footer><text:p>foot</text:p></style:footer></style:master-page>"#;
    let autos = r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Standard" style:master-page-name="First_20_Page"/>"#;
    let b = odt("", autos, r#"<text:p text:style-name="P1">cover</text:p><text:p>rest</text:p>"#, masters);
    let read = |e: &mut Editor| from_docx(&e.bytes().unwrap()).unwrap().bytes;
    let seen = |odt: &[u8]| {
        let e = Editor::new(to_docx(odt).unwrap().bytes).unwrap();
        let of = |k: usize, footer: bool, p: Pages| e.story_start(k, footer, p).map_or(String::new(), |p| e.text_before(TextPos { i: e.len(p.p), ..p }));
        e.doc.sections.iter().enumerate().map(|(k, s)| (s.title_page, [false, true].map(|f| if s.title_page { [of(k, f, Pages::First), of(k, f, Pages::Usual)].join("/") } else { of(k, f, Pages::Usual) }))).collect::<Vec<_>>()
    };
    let is = |title: bool, h: &str, f: &str| (title, [h.to_string(), f.to_string()]);
    let mut e = Editor::new(to_docx(&b).unwrap().bytes).unwrap();
    let was = seen(&read(&mut e));
    assert_eq!(was, [is(true, "/", "/foot")]);
    for own in [false, true] {
        let mut e = Editor::new(to_docx(&b).unwrap().bytes).unwrap();
        let end = e.end_of(e.start().p);
        let at = e.section_break((end, end)).unwrap();
        let at = e.write(at, "two", &[]).unwrap();
        if own {
            e.follow_previous(1, false, Pages::Usual, false).unwrap();
            let h = e.story_start(1, false, Pages::Usual).unwrap();
            e.write((h, h), "head", &[]).unwrap();
        }
        let odt = read(&mut e);
        assert_eq!(seen(&odt), [was[0].clone(), is(false, if own { "head" } else { "" }, "foot")], "{own}");
        let x = part(&odt, "styles.xml");
        assert!(x.contains("style:next-style-name=\"Standard\"") && !x.contains("-first>"), "{x}");
        // Saved once more.
        let mut again = Editor::new(to_docx(&odt).unwrap().bytes).unwrap();
        assert_eq!(seen(&read(&mut again)), seen(&odt));
        // The break goes.
        e.delete((end, TextPos { i: 0, ..at.1 })).unwrap();
        let odt = read(&mut e);
        assert_eq!(seen(&odt), [is(true, if own { "/head" } else { "/" }, "/foot")]);
        // With another header its page is not the one that there was.
        assert!(own || part(&odt, "styles.xml").contains("style:next-style-name=\"Standard\""));
    }
    // The first page is no longer apart.
    let mut e = Editor::new(to_docx(&b).unwrap().bytes).unwrap();
    let at = e.start();
    e.title_page((at, at), false).unwrap();
    assert_eq!(seen(&read(&mut e)), [is(false, "", "foot")]);
}

/// Word has only a colour behind a paragraph: that of the middle, with the gradient beside it.
#[test]
fn the_gradient_of_a_paragraph_round_trips() {
    let styles = r##"<draw:gradient draw:name="G" draw:style="linear" draw:start-color="#ff0000" draw:end-color="#0000ff" draw:angle="0deg" draw:border="0%"/><draw:gradient draw:name="R" draw:style="radial" draw:start-color="#ff0000" draw:end-color="#00ff00" draw:cx="25%" draw:cy="50%" draw:border="0%"/><style:style style:name="Base" style:family="paragraph"><loext:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G"/><style:paragraph-properties fo:margin-top="1pt"/></style:style>"##;
    let autos = r##"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Base"><loext:graphic-properties draw:fill="solid" draw:fill-color="#ffff00"/><style:paragraph-properties fo:background-color="#ffff00"/></style:style><style:style style:name="P2" style:family="paragraph"><loext:graphic-properties draw:fill="gradient" draw:fill-gradient-name="R"/><style:paragraph-properties fo:margin-top="1pt"/></style:style>"##;
    let first = odt(styles, autos, r#"<text:p text:style-name="Base">a</text:p><text:p text:style-name="P1">b</text:p><text:p text:style-name="P2">c</text:p>"#, "");
    let docx = to_docx(&first).unwrap().bytes;
    let again = from_docx(&docx).unwrap().bytes;
    well_formed(&again);
    for b in [docx.clone(), to_docx(&again).unwrap().bytes] {
        let d = open(&b);
        let mut v = vec![];
        document::paragraphs(&d.sections[0].blocks, &mut |p| v.push((p.prop.background, p.prop.gradient.as_ref().map(|g| g.word()))));
        let s = |s: &str| Some(s.to_string());
        assert_eq!(v, [(Some(0x800080), s("linear 90 0:FF0000 1:0000FF")), (Some(0xFFFF00), None), (Some(0x808000), s("round 0.25,0.5 0:00FF00 1:FF0000"))]);
    }
    // Another colour takes its place.
    let mut e = Editor::new(docx).unwrap();
    let s = (e.start(), e.start());
    let d = document::edit::ParaChange { background: Some(Some(0x00FF00)), ..Default::default() };
    e.paragraph_format(s, &d, None).unwrap();
    let last = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    assert!(last.contains("fo:background-color=\"#00FF00\"") && last.contains("draw:fill=\"solid\" draw:fill-color=\"#00FF00\""), "{last}");
}

/// With no margin above, the header pushes the text and the margin is still none: a watermark, that goes
/// in the middle of the margins, came back lower.
#[test]
fn a_watermark_with_no_margin_above_stays() {
    let mut e = Editor::new(super::tests_roundtrip::docx(r#"<w:p><w:r><w:t>One</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="8000" w:h="6000"/><w:pgMar w:top="0" w:right="600" w:bottom="0" w:left="600" w:header="0" w:footer="0" w:gutter="0"/></w:sectPr>"#, "", "", "", "")).unwrap();
    let s = (e.start(), e.start());
    e.watermark(s, Some(&Watermark { text: "BORRADOR".into(), font: "Carlito".into(), color: 0xC0C0C0, opacity: 0.5, diagonal: true })).unwrap();
    let docx = e.bytes().unwrap();
    let back = to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes;
    let place = |b: Vec<u8>| {
        let mut e = Editor::new(b).unwrap();
        let pages = layout::layout(&mut e.doc, &mut render::Fonts::default());
        let s = &e.doc.sections[0];
        (s.margin, s.header_dist, format!("{:?}", pages[0].objects.iter().map(|o| o.bbox.map(|v| v.round())).collect::<Vec<_>>()))
    };
    assert_eq!(place(back), place(docx));
}

/// A section that goes on in the same page says its headers beside it: its next page has them, also the
/// one that is different only in the first.
#[test]
fn the_headers_of_a_section_that_goes_on_in_the_page() {
    use document::edit::{header_text::Pages, TextPos};
    let seen = |e: &Editor| {
        let of = |k: usize, p: Pages| e.story_start(k, false, p).map(|p| e.text_before(TextPos { i: e.len(p.p), ..p }));
        e.doc.sections.iter().enumerate().map(|(k, s)| (s.start, s.title_page, s.columns, s.title_page.then(|| of(k, Pages::First).unwrap_or_default()), of(k, Pages::Usual))).collect::<Vec<_>>()
    };
    for (first, second) in [("", "<w:titlePg/>"), ("<w:titlePg/>", ""), ("", r#"<w:cols w:num="2" w:space="400"/><w:titlePg/>"#), (r#"<w:cols w:num="2" w:space="400"/>"#, "<w:titlePg/>"), ("", "")] {
        let page = r#"<w:pgSz w:w="8000" w:h="6000"/><w:pgMar w:top="900" w:right="600" w:bottom="600" w:left="600" w:header="300" w:footer="300" w:gutter="0"/>"#;
        let p = |t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>");
        let body = format!(r#"{}<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId7"/>{page}{first}</w:sectPr></w:pPr><w:r><w:t>one</w:t></w:r></w:p>{}<w:sectPr><w:type w:val="continuous"/>{page}{second}</w:sectPr>"#, p("a"), p("b").repeat(40));
        let docx = super::tests_breaks::with_header(&body);
        let was = seen(&Editor::new(docx.clone()).unwrap());
        assert_eq!(was.len(), 2);
        let odt = from_docx(&docx).unwrap();
        let back = to_docx(&odt.bytes).unwrap().bytes;
        assert_eq!(seen(&Editor::new(back.clone()).unwrap()), was, "{first} {second}");
        // It is only said where others show another thing.
        assert_eq!(odt.warnings.iter().filter(|w| *w == unsaid::OTHER_HEADS).count(), usize::from(second.contains("titlePg")), "{first} {second}: {:?}", odt.warnings);
        assert_eq!(part(&odt.bytes, "content.xml").contains(" ro:heads="), first != second, "{first} {second}");
        // And once more.
        assert_eq!(seen(&Editor::new(to_docx(&from_docx(&back).unwrap().bytes).unwrap().bytes).unwrap()), was, "{first} {second}");
    }
}
/// Only the first block of a section says which headers it has: one that is said in each of thousands of
/// paragraphs is not read each time.
#[test]
fn the_headers_said_in_every_paragraph_are_read_once() {
    let page = r#"<w:pgSz w:w="8000" w:h="6000"/><w:pgMar w:top="900" w:right="600" w:bottom="600" w:left="600" w:header="300" w:footer="300" w:gutter="0"/>"#;
    let p = |t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>");
    let body = format!(r#"<w:p><w:pPr><w:sectPr><w:headerReference w:type="default" r:id="rId7"/>{page}</w:sectPr></w:pPr><w:r><w:t>one</w:t></w:r></w:p>{}<w:sectPr><w:type w:val="continuous"/>{page}<w:titlePg/></w:sectPr>"#, p("b"));
    let odt = from_docx(&super::tests_breaks::with_header(&body)).unwrap().bytes;
    let (c, s) = (part(&odt, "content.xml"), part(&odt, "styles.xml"));
    let said = c.split(" ro:heads=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    // Another page, with a header of thousands of paragraphs.
    let master = s.split("<style:master-page ").nth(1).unwrap().split("</style:master-page>").next().unwrap();
    let layout = master.split("style:page-layout-name=\"").nth(1).unwrap().split('"').next().unwrap();
    let big = format!("<style:master-page style:name=\"Big\" style:page-layout-name=\"{layout}\"><style:header>{}</style:header></style:master-page></office:master-styles>", "<text:p>other</text:p>".repeat(4000));
    let s = s.replace("</office:master-styles>", &big);
    let end = c.rfind("</office:text>").unwrap();
    let with = |attr: &str| {
        let more = format!("<text:p{attr}>c</text:p><text:list><text:list-item><text:p{attr}>d</text:p></text:list-item></text:list>").repeat(1000);
        let mut q = ooxml::Package::from_bytes(odt.clone()).unwrap();
        q.set("content.xml", format!("{}{more}{}", &c[..end], &c[end..]).into_bytes());
        q.set("styles.xml", s.clone().into_bytes());
        q.write().unwrap()
    };
    let read = |b: &[u8]| {
        let t = testdir::CpuTimer::start();
        let o = to_docx(b).unwrap().bytes;
        (t.elapsed(), o)
    };
    let (_, plain) = read(&with(""));
    let (spent, all) = read(&with(" ro:heads=\"Big\""));
    assert_ne!(said, "Big");
    assert!(part(&all, "word/document.xml") == part(&plain, "word/document.xml"));
    let mut q = ooxml::Package::from_bytes(all).unwrap();
    let names: Vec<String> = q.names().filter(|n| n.starts_with("word/header")).map(String::from).collect();
    assert!(!names.is_empty() && names.iter().all(|n| !String::from_utf8_lossy(&q.part(n).unwrap()).contains("other")));
    assert!(spent.as_secs() < 3, "{spent:?}");
}

/// A margin below zero is that of a header or a footer that goes over the text: it stays so in every format, and in
/// ODT it is told that others push the text.
#[test]
fn an_exact_margin_stays_exact() {
    let page = |top: i32, bottom: i32| super::tests_breaks::with_header(&format!(r#"<w:p><w:r><w:t>one</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId7"/><w:footerReference w:type="default" r:id="rId8"/><w:pgSz w:w="8000" w:h="6000"/><w:pgMar w:top="{top}" w:right="600" w:bottom="{bottom}" w:left="600" w:header="300" w:footer="300" w:gutter="0"/></w:sectPr>"#));
    // The header has three lines, and there is room for one.
    for (top, bottom, over) in [(-600, 600, 1), (600, -600, 1), (-600, -600, 1), (600, 600, 0), (-2000, 600, 0)] {
        let docx = page(top, bottom);
        let was = open(&docx).sections[0].clone();
        assert_eq!((was.exact, was.margin[0]), ([top < 0, bottom < 0], top.abs() as f32 / 20.));
        let odt = from_docx(&docx).unwrap();
        well_formed(&odt.bytes);
        assert_eq!(odt.warnings.iter().filter(|w| *w == unsaid::OVER).count(), over, "{top} {bottom} {:?}", odt.warnings);
        let mut back = to_docx(&odt.bytes).unwrap().bytes;
        for _ in 0..2 {
            let s = open(&back).sections[0].clone();
            assert_eq!(s.exact, was.exact);
            assert!((s.margin[0] - was.margin[0]).abs() < 0.1 && (s.margin[2] - was.margin[2]).abs() < 0.1 && (s.header_dist - 15.).abs() < 0.1, "{:?} {}", s.margin, s.header_dist);
            back = to_docx(&from_docx(&back).unwrap().bytes).unwrap().bytes;
        }
        let rtf = to_rtf(&docx, &mut |_, _| None).unwrap();
        let t = String::from_utf8(rtf.bytes).unwrap();
        assert!(t.contains(&format!("\\margtsxn{top}\\")) && t.contains(&format!("\\margbsxn{bottom}\\")), "{t}");
        assert!(!rtf.warnings.iter().any(|w| w.contains("sobre el texto")));
    }
    // Another margin in the dialog is still exact.
    let mut e = Editor::new(page(-600, 600)).unwrap();
    let to = PageSetup { margin: [40., 30., 30., 30.], ..PageSetup::from_section(&e.doc.sections[0]) };
    e.page_format((e.start(), e.start()), &to).unwrap();
    let s = &open(&e.bytes().unwrap()).sections[0];
    assert_eq!((s.exact, s.margin[0]), ([true, false], 40.));
}
