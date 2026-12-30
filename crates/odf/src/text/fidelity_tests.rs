//! What LibreOffice and Word understand of a page and of its spaces, kept from one format to the other.
use super::tests::{odt, well_formed};
use super::*;
use document::edit::Editor;
use document::{Document, RunContent};

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn open(b: &[u8]) -> Document {
    Document::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap()).unwrap()
}
/// An ODT whose header area has these properties.
fn with_header(properties: &str) -> Document {
    let b = odt("", "", "<text:p>Cuerpo</text:p>", r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Cabecera</text:p></style:header></style:master-page>"#);
    let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap();
    let old = r#"<style:header-footer-properties fo:min-height="0cm" fo:margin-bottom="0.5cm"/>"#;
    assert!(s.contains(old));
    q.set("styles.xml", s.replace(old, &format!("<style:header-footer-properties {properties}/>")).into_bytes());
    open(&to_docx(&q.write().unwrap()).unwrap().bytes)
}

/// The places measured in what LibreOffice draws: the height of the area counts the gap.
#[test]
fn header_height_includes_the_gap_to_the_text() {
    let top = |p: &str| (with_header(p).sections[0].margin[0] - 56.7) / 28.35;
    assert!((top(r#"fo:min-height="2cm" fo:margin-bottom="0.5cm""#) - 2.).abs() < 0.02);
    assert!((top(r#"fo:min-height="1.251cm" fo:margin-bottom="1.15cm" style:dynamic-spacing="true""#) - 1.251).abs() < 0.02);
    // The text does not fit in the minimum: one line and the gap.
    assert!((top(r#"fo:min-height="0cm" fo:margin-bottom="0.5cm""#) - 1.).abs() < 0.1);
}

/// A taller header in the even pages pushes the text of those, with its gap, and not that of the others.
#[test]
fn the_header_of_the_even_pages_only_pushes_their_text() {
    let left = format!("<style:header-left>{}</style:header-left>", "<text:p>Par</text:p>".repeat(6));
    let master = format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Impar</text:p></style:header>{left}</style:master-page>"#);
    let tops = |master: &str| {
        let d = open(&to_docx(&odt("", "", &"<text:p>Cuerpo</text:p>".repeat(150), master)).unwrap().bytes);
        let p = layout::layout(&d, &mut render::Fonts::default());
        [0, 1, 2].map(|k: usize| p[k].texts.iter().filter(|t| &*t.shape.text == "Cuerpo").map(|t| t.y).fold(f32::MAX, f32::min))
    };
    let (plain, with) = (tops(&master.replace(&left, "")), tops(&master));
    assert!((plain[0] - with[0]).abs() < 0.1 && (plain[2] - with[2]).abs() < 0.1, "{plain:?} {with:?}");
    // Five lines more than the other one, which has the same gap.
    assert!(with[1] - with[0] > 40., "{with:?}");
    let short = tops(&master.replace(&left, "<style:header-left><text:p>Par</text:p></style:header-left>"));
    assert!((short[1] - with[0]).abs() < 0.1, "{short:?}");
}

#[test]
fn a_column_break_after_a_page_break_is_a_single_attribute() {
    let mut e = Editor::blank();
    let s = e.write((e.start(), e.start()), "uno", &[]).unwrap();
    e.columns(s, 2).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    let i = x.find("<w:p>").or_else(|| x.find("<w:p ")).unwrap();
    let extra = r#"<w:p><w:pPr><w:pageBreakBefore/></w:pPr><w:r><w:t>a</w:t></w:r><w:r><w:br w:type="column"/></w:r><w:r><w:t>b</w:t></w:r></w:p>"#;
    q.set("word/document.xml", format!("{}{extra}{}", &x[..i], &x[i..]).into_bytes());
    let o = from_docx(&q.write().unwrap()).unwrap().bytes;
    well_formed(&o);
    assert!(part(&o, "content.xml").contains("fo:break-before=\"column\""));
}

#[test]
fn compatibility_settings_go_and_come_back() {
    let settings = |add: &str, still: &str| {
        let mut q = ooxml::Package::from_bytes(odt("", "", "<text:p>a</text:p>", "")).unwrap();
        q.set("settings.xml", format!(r#"<office:document-settings xmlns:office="o" xmlns:config="c"><config:config-item config:name="AddParaTableSpacing" config:type="boolean">{add}</config:config-item><config:config-item config:name="DoNotJustifyLinesWithManualBreak" config:type="boolean">{still}</config:config-item></office:document-settings>"#).into_bytes());
        q.write().unwrap()
    };
    for (add, still) in [(true, false), (false, true)] {
        let docx = to_docx(&settings(&add.to_string(), &still.to_string())).unwrap().bytes;
        let d = open(&docx);
        assert_eq!((d.add_spacing, d.no_expand_break), (add, still));
        let d = open(&to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes);
        assert_eq!((d.add_spacing, d.no_expand_break), (add, still));
    }
}

#[test]
fn a_template_with_only_styles_opens_blank() {
    let b = odt("", "", "<text:p>a</text:p>", "");
    let mut old = ooxml::Package::from_bytes(b).unwrap();
    let mut q = ooxml::Package::new(&[]);
    for n in ["mimetype", "styles.xml"] {
        q.set(n, old.part(n).unwrap().to_vec());
    }
    let d = open(&to_docx(&q.write().unwrap()).unwrap().bytes);
    let mut texts = 0;
    for s in &d.sections {
        document::paragraphs(&s.blocks, &mut |p| texts += p.chunks.iter().filter(|c| matches!(c.content, RunContent::Text(_))).count());
    }
    assert_eq!(texts, 0);
}

#[test]
fn the_room_above_the_footnotes_is_kept() {
    let body = r#"<text:p>a<text:note text:id="n" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>nota</text:p></text:note-body></text:note></text:p>"#;
    let docx = to_docx(&odt("", "", body, "")).unwrap().bytes;
    assert!((open(&docx).note_gap.unwrap() - 6.2).abs() < 0.1);
    let odt = from_docx(&docx).unwrap().bytes;
    // And its number does not touch the text of the note.
    assert!(part(&odt, "styles.xml").contains("text:note-class=\"footnote\" style:num-suffix=\" \""));
    // A document that does not say how its notes are numbered: those at the end go in roman numbers.
    let plain = odt_write::write(&model::Doc::default()).unwrap();
    let styles = part(&plain, "styles.xml");
    assert!(styles.contains("note-class=\"footnote\" style:num-suffix=\" \"  style:num-format=\"1\"") && styles.contains("note-class=\"endnote\" style:num-suffix=\" \"  style:num-format=\"i\""), "{styles}");
    let back = to_docx(&odt).unwrap().bytes;
    assert!((open(&back).note_gap.unwrap() - 6.2).abs() < 0.1);
}

#[test]
fn a_text_from_word_leaves_a_line_above_the_footnotes() {
    let sep = r#"<style:footnote-sep style:width="0.018cm" style:distance-before-sep="0.101cm" style:distance-after-sep="0.101cm"/></style:page-layout-properties>"#;
    let body = r#"<text:p>a<text:note text:id="n" text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>nota</text:p></text:note-body></text:note></text:p>"#;
    let master = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#;
    for (word, gap) in [(true, 13.4), (false, 6.2)] {
        let mut q = ooxml::Package::from_bytes(odt("", "", body, master)).unwrap();
        let s = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
        let s = s.replacen("fo:margin-right=\"2cm\"/>", &format!("fo:margin-right=\"2cm\">{sep}"), 1);
        q.set("styles.xml", s.into_bytes());
        q.set("settings.xml", format!(r#"<office:document-settings xmlns:office="o" xmlns:config="c"><config:config-item config:name="ContinuousEndnotes" config:type="boolean">{word}</config:config-item></office:document-settings>"#).into_bytes());
        let d = open(&to_docx(&q.write().unwrap()).unwrap().bytes);
        assert!((d.note_gap.unwrap_or(13.4) - gap).abs() < 0.2, "{word} {:?}", d.note_gap);
    }
}

#[test]
fn double_borders_say_the_whole_width() {
    let b = super::odt_read::border("3pt double #112233").unwrap();
    assert_eq!((b.width, b.style), (1., super::model::BorderStyle::Double));
    assert_eq!(super::odt_read::border("3pt solid #112233").unwrap().width, 3.);
}

#[test]
fn a_text_from_word_keeps_its_rules_in_odt() {
    let rules = |add: bool, more: &str| {
        let mut q = ooxml::Package::from_bytes(odt("", "", "<text:p>a</text:p>", "")).unwrap();
        q.set("settings.xml", format!(r#"<office:document-settings xmlns:office="o" xmlns:config="c"><config:config-item config:name="AddParaTableSpacing" config:type="boolean">{add}</config:config-item>{more}</office:document-settings>"#).into_bytes());
        let docx = to_docx(&q.write().unwrap()).unwrap().bytes;
        let mut q = ooxml::Package::from_bytes(from_docx(&docx).unwrap().bytes).unwrap();
        String::from_utf8(q.part("settings.xml").unwrap()).unwrap()
    };
    let on = |s: &str, k: &str| s.contains(&format!("\"{k}\" config:type=\"boolean\">true<"));
    let (word, own) = (rules(false, ""), rules(true, ""));
    assert!(on(&word, "ContinuousEndnotes") && !on(&own, "ContinuousEndnotes"));
    // What the document says is kept.
    let said = rules(false, r#"<config:config-item config:name="TabOverflow" config:type="boolean">true</config:config-item>"#);
    assert!(on(&said, "TabOverflow") && !on(&said, "ContinuousEndnotes"));
    // Without it LibreOffice ignores them all.
    assert!(word.contains("xmlns:ooo="));
}

#[test]
fn the_colour_of_the_pages_goes_and_comes_back() {
    let styles = r##"<style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:background-color="#fffdf5"/></style:page-layout>"##;
    let d = format!(r#"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" office:mimetype="application/vnd.oasis.opendocument.text"><office:automatic-styles>{styles}</office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"/></office:master-styles><office:body><office:text><text:p>a</text:p></office:text></office:body></office:document>"#);
    let docx = to_docx(d.as_bytes()).unwrap().bytes;
    assert_eq!(open(&docx).background, Some(0xFFFDF5));
    let mut q = ooxml::Package::from_bytes(from_docx(&docx).unwrap().bytes).unwrap();
    assert!(String::from_utf8(q.part("styles.xml").unwrap()).unwrap().contains("fo:background-color=\"#FFFDF5\""));
}

#[test]
fn each_side_of_a_picture_keeps_its_distance_to_the_text() {
    let props = r#"style:wrap="parallel" style:vertical-pos="from-top" style:vertical-rel="paragraph" fo:margin-left="0.3cm" fo:margin-right="0.5cm" fo:margin-top="0cm" fo:margin-bottom="0.1cm""#;
    let styles = format!(r#"<style:style style:name="f" style:family="graphic"><style:graphic-properties {props}/></style:style>"#);
    let body = r#"<text:p><draw:frame draw:style-name="f" text:anchor-type="paragraph" svg:x="0cm" svg:y="0cm" svg:width="5cm" svg:height="3cm"><draw:text-box><text:p>a</text:p></draw:text-box></draw:frame>b</text:p>"#;
    let docx = to_docx(&odt(&styles, "", body, "")).unwrap().bytes;
    let part = |b: &[u8], n: &str| String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap();
    let x = part(&docx, "word/document.xml");
    assert!(x.contains(r#"distT="0" distB="36000" distL="108000" distR="180000""#), "{x}");
    let x = part(&from_docx(&docx).unwrap().bytes, "content.xml");
    assert!(x.contains(r#"fo:margin-top="0pt" fo:margin-bottom="2.83pt""#) && x.contains(r#"fo:margin-right="14.17pt""#), "{x}");
}

#[test]
fn turned_text_goes_and_comes_back() {
    let cell = |d: &str| format!(r#"<w:tc><w:tcPr><w:tcW w:w="1000" w:type="dxa"/><w:textDirection w:val="{d}"/></w:tcPr><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc>"#);
    let shape = |d: &str| format!(r#"<w:p><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"><wp:extent cx="900000" cy="900000"/><wp:docPr id="1" name="s"/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>s</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr vert="{d}"/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#);
    let body = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"1000\"/><w:gridCol w:w=\"1000\"/></w:tblGrid><w:tr>{}{}</w:tr></w:tbl>{}{}", cell("btLr"), cell("tbRl"), shape("vert"), shape("vert270"));
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let i = x.find("<w:body>").unwrap() + 8;
    q.set("word/document.xml", format!("{}{body}{}", &x[..i], &x[i..]).into_bytes());
    let odt = from_docx(&q.write().unwrap()).unwrap().bytes;
    // LibreOffice looks at what is drawn: among what is said of the paragraphs it left them out of their place.
    let x = part(&odt, "content.xml");
    for k in [r#"loext:writing-mode="tb-rl90""#, r#"loext:writing-mode="bt-lr""#] {
        assert!(x.split("<style:graphic-properties ").skip(1).any(|g| g.split('>').next().unwrap().contains(k)), "{k} {x}");
    }
    let docx = to_docx(&odt).unwrap().bytes;
    let x = part(&docx, "word/document.xml");
    for k in [r#"textDirection w:val="btLr""#, r#"textDirection w:val="tbRl""#, r#"vert="vert""#, r#"vert="vert270""#] {
        assert_eq!(x.matches(k).count(), 1, "{k} {x}");
    }
}

/// What a letter template shows when LibreOffice opens it: the sender comes from the user's
/// settings, and the fixed date of the template is the date it is opened.
#[test]
fn templates_show_todays_date_and_no_stale_sender() {
    let body = r#"<text:p><text:sender-firstname>Someone</text:sender-firstname>, <text:sender-city text:fixed="true">Kept</text:sender-city></text:p><text:p><text:date text:fixed="true">1/1/2000</text:date></text:p>"#;
    let b = odt("", "", body, "");
    let p = |b: &[u8]| {
        let d = open(&to_docx(b).unwrap().bytes);
        let v: Vec<_> = d.sections.iter().flat_map(|s| s.blocks.iter()).filter_map(|x| if let document::Block::Paragraph(p) = x { Some(p.clone()) } else { None }).collect();
        (v[0].text(), v[1].chunks.iter().any(|t| matches!(t.content, RunContent::Field(_))), v[1].text())
    };
    let (sender, live, date) = p(&b);
    assert_eq!(sender, ", Kept");
    // In a document the fixed date stays.
    assert!(!live && date.contains("1/1/2000"));
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    q.set("mimetype", b"application/vnd.oasis.opendocument.text-template".to_vec());
    let (_, live, _) = p(&q.write().unwrap());
    assert!(live);
}

/// A page break before a table, which Word keeps in the first paragraph of the table.
#[test]
fn a_page_break_before_a_table_survives_both_ways() {
    let autos = r#"<style:style style:name="Tb" style:family="table"><style:table-properties style:width="10cm" fo:break-before="page"/></style:style>"#;
    let body = r#"<text:p>Antes</text:p><table:table table:style-name="Tb"><table:table-column/><table:table-row><table:table-cell><text:p>Celda</text:p></table:table-cell></table:table-row></table:table>"#;
    let x = to_docx(&odt("", autos, body, "")).unwrap().bytes;
    let d = open(&x);
    let Some(document::Block::Table(t)) = d.sections[0].blocks.get(1) else { panic!() };
    let Some(document::Block::Paragraph(p)) = t.rows[0].cells[0].blocks.first() else { panic!() };
    assert!(p.prop.page_break_before);
    // And back to ODT, on the table, where LibreOffice looks for it.
    let o = from_docx(&x).unwrap().bytes;
    assert!(part(&o, "content.xml").contains("fo:break-before=\"page\""));
}

/// A date field keeps the format of its ODF style, in Word's picture and back.
#[test]
fn date_fields_keep_their_format() {
    let autos = r#"<number:date-style style:name="N9"><number:month number:textual="true" number:style="long"/><number:text/><number:day/><number:text>, </number:text><number:year number:style="long"/></number:date-style>"#;
    let body = r#"<text:p><text:date style:data-style-name="N9">December 22, 2026</text:date></text:p>"#;
    let x = to_docx(&odt("", autos, body, "")).unwrap().bytes;
    assert!(part(&x, "word/document.xml").contains(r#"DATE \@ &quot;MMMM d, yyyy&quot;"#), "{}", part(&x, "word/document.xml"));
    let d = open(&x);
    let f = d.sections[0].blocks.iter().find_map(|b| match b {
        document::Block::Paragraph(p) => p.chunks.iter().find_map(|t| if let RunContent::Field(f) = &t.content { Some(f.kind.clone()) } else { None }),
        _ => None,
    });
    assert_eq!(f, Some(document::fields::LiveField::Date { picture: Some("MMMM d, yyyy".into()), time: false }));
    let o = part(&from_docx(&x).unwrap().bytes, "content.xml");
    assert!(o.contains(r#"<number:month number:textual="true" number:style="long"/><number:text> </number:text><number:day/><number:text>, </number:text><number:year number:style="long"/>"#), "{o}");
}

/// LibreOffice puts the endnotes of its own texts on a page of their own, unless the text says
/// `ContinuousEndnotes` (as those from Word do).
#[test]
fn endnotes_apart_unless_continuous() {
    let body = r#"<text:p>a<text:note text:id="n" text:note-class="endnote"><text:note-citation>i</text:note-citation><text:note-body><text:p>nota</text:p></text:note-body></text:note></text:p>"#;
    for (continuous, apart) in [(None, true), (Some(true), false), (Some(false), true)] {
        let mut q = ooxml::Package::from_bytes(odt("", "", body, "")).unwrap();
        if let Some(c) = continuous {
            q.set("settings.xml", format!(r#"<office:document-settings xmlns:office="o" xmlns:config="c"><config:config-item config:name="ContinuousEndnotes" config:type="boolean">{c}</config:config-item></office:document-settings>"#).into_bytes());
        }
        let x = to_docx(&q.write().unwrap()).unwrap().bytes;
        assert_eq!(open(&x).endnotes_apart, apart, "{continuous:?}");
        // And so it is saved again in ODT.
        let s = part(&from_docx(&x).unwrap().bytes, "settings.xml");
        assert_eq!(s.contains(r#""ContinuousEndnotes" config:type="boolean">true<"#), !apart, "{continuous:?}");
    }
}

/// A frame that only says the least it is wide is as wide as its text: LibreOffice writes so those of
/// the headers of a DOCX. They came out with a letter in each line.
#[test]
fn a_frame_as_wide_as_its_text() {
    let width = |least: &str, text: &str| {
        let body = format!(r#"<text:p>a<draw:frame draw:name="F" text:anchor-type="paragraph" draw:z-index="0"><draw:text-box fo:min-height="0.041cm" {least}>{text}</draw:text-box></draw:frame></text:p>"#);
        let x = part(&to_docx(&odt("", "", &body, "")).unwrap().bytes, "word/document.xml");
        x.split("<wp:extent cx=\"").nth(1).unwrap().split('"').next().unwrap().parse::<f32>().unwrap() / 12_700.
    };
    let least = r#"fo:min-width="0.041cm""#;
    let (short, long) = (width(least, "<text:p>Header</text:p>"), width(least, "<text:p>Header</text:p><text:p>Header Header Header</text:p>"));
    assert!(short > 25. && short < 80. && long > short * 2.5 && long < 200., "{short} {long}");
    // No wider than a page, and at least what it says.
    assert!(width(least, &format!("<text:p>{}</text:p>", "word ".repeat(9000))) < 460.);
    assert!((width(r#"fo:min-width="5cm""#, "<text:p>a</text:p>") - 141.7).abs() < 0.5);
}

/// Two frames on the page, one after the other: the second does not take in the first.
#[test]
fn frames_on_the_page_stay_apart() {
    let frame = |name: &str, y: &str, text: &str| format!(r#"<draw:frame draw:name="{name}" text:anchor-type="page" text:anchor-page-number="1" svg:x="2cm" svg:y="{y}" svg:width="10cm"><draw:text-box fo:min-height="1cm"><text:p>{text}</text:p></draw:text-box></draw:frame>"#);
    let body = format!("{}{}<text:p>Cuerpo</text:p>", frame("A", "2cm", "Primero"), frame("B", "5cm", "Segundo"));
    let x = to_docx(&odt("", "", &body, "")).unwrap().bytes;
    let all: String = ooxml::Package::from_bytes(x.clone()).unwrap().names().filter(|n| n.starts_with("word/") && n.ends_with(".xml")).map(String::from).collect::<Vec<_>>().iter().map(|n| part(&x, n)).collect();
    let boxes: Vec<&str> = all.split("<w:txbxContent>").skip(1).collect();
    assert_eq!(boxes.len(), 2, "{all}");
    // Neither box holds the other.
    assert!(boxes.iter().all(|b| b[..b.find("</w:txbxContent>").unwrap()].matches("Primero").count() + b[..b.find("</w:txbxContent>").unwrap()].matches("Segundo").count() == 1));
}

/// LibreOffice shows the text of a placeholder on screen and leaves its gap when it prints.
#[test]
fn placeholders_are_for_the_screen_and_survive() {
    let b = odt("", "", r#"<text:p>Dear <text:placeholder text:placeholder-type="text" text:description="Who &amp; co">&lt;name&gt;</text:placeholder>, hello</text:p>"#, "");
    let docx = to_docx(&b).unwrap().bytes;
    let d = open(&docx);
    let mut v = vec![];
    document::paragraphs(&d.sections[0].blocks, &mut |p| v.extend(p.chunks.iter().map(|c| (c.prop.screen_only, format!("{:?}", c.content)))));
    assert_eq!(v.iter().filter(|c| c.0).count(), 1, "{v:?}");
    assert!(v.iter().any(|c| c.0 && c.1.contains("<name>")), "{v:?}");
    let back = part(&from_docx(&docx).unwrap().bytes, "content.xml");
    assert!(back.contains(r#"<text:placeholder text:placeholder-type="text" text:description="Who &amp; co">&lt;name&gt;</text:placeholder>"#), "{back}");
}

/// The "click here" of Word's templates has its text in the instruction, without a result.
#[test]
fn macro_buttons_show_their_text() {
    let mut q = ooxml::Package::from_bytes(to_docx(&odt("", "", "<text:p>x</text:p>", "")).unwrap().bytes).unwrap();
    let x = part(&q.write().unwrap(), "word/document.xml");
    let i = x.find("<w:p>").or_else(|| x.find("<w:p ")).unwrap();
    let extra = r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> MACROBUTTON NoMacro [Click here] </w:instrText></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    q.set("word/document.xml", format!("{}{extra}{}", &x[..i], &x[i..]).into_bytes());
    let b = q.write().unwrap();
    let mut s = String::new();
    document::paragraphs(&open(&b).sections[0].blocks, &mut |p| s += &p.text());
    assert!(s.starts_with("[Click here]"), "{s}");
    assert!(part(&from_docx(&b).unwrap().bytes, "content.xml").contains("[Click here]"));
}

#[test]
fn columns_with_the_same_share_and_a_gap_are_even() {
    let cols = |gap: &str| {
        let c = |a: f32, b: f32| format!("<style:column style:rel-width=\"1*\" fo:start-indent=\"{a}cm\" fo:end-indent=\"{b}cm\"/>");
        let x = format!("<style:columns fo:column-count=\"3\"{gap}>{}{}{}</style:columns>", c(0., 0.4), c(0.4, 0.4), c(0.4, 0.));
        typography::odt_columns(&super::dom::read(x.as_bytes()).unwrap(), 400.).len()
    };
    assert_eq!((cols(" fo:column-gap=\"1.2cm\""), cols("")), (0, 3));
}

/// Three equal columns were written adding up to 65536, which closes LibreOffice.
#[test]
fn relative_column_widths_add_up_to_what_libreoffice_can_hold() {
    for n in 2..9usize {
        for w in [100f32, 163.4, 241.93, 77.7] {
            let p = super::model::Page { col_widths: (0..n).map(|i| (w, if i + 1 == n { 0. } else { 22.7 })).collect(), ..Default::default() };
            let x = typography::odt_columns_xml(&p);
            let v: Vec<u32> = x.split("rel-width=\"").skip(1).map(|r| r.split('*').next().unwrap().parse().unwrap()).collect();
            assert!(v.len() == n && v.iter().sum::<u32>() == 65535 && v.iter().all(|r| *r > 0), "{v:?}");
        }
    }
}

/// A table as wide as a share of the text, whose columns only say their proportion.
#[test]
fn columns_with_only_a_proportion_keep_it() {
    let auto = r#"<style:style style:name="T" style:family="table"><style:table-properties style:rel-width="50%"/></style:style><style:style style:name="T.A" style:family="table-column"><style:table-column-properties style:rel-column-width="100*"/></style:style><style:style style:name="T.B" style:family="table-column"><style:table-column-properties style:rel-column-width="300*"/></style:style>"#;
    let body = r#"<table:table table:style-name="T"><table:table-column table:style-name="T.A"/><table:table-column table:style-name="T.B"/><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row></table:table>"#;
    let d = open(&to_docx(&odt(auto, "", body, "")).unwrap().bytes);
    let s = &d.sections[0];
    let t = s.blocks.iter().find_map(|b| if let document::Block::Table(t) = b { Some(t) } else { None }).unwrap();
    let text = s.width - s.margin[1] - s.margin[3];
    assert!((t.grid[1] / t.grid[0] - 3.).abs() < 0.02 && (t.grid.iter().sum::<f32>() - text / 2.).abs() < 2., "{:?} {text}", t.grid);
}

/// The heading of the page in a header, there and back.
#[test]
fn chapter_fields_survive() {
    let p = r#"<text:p>x<text:chapter text:display="name" text:outline-level="1">One</text:chapter></text:p>"#;
    let x = to_docx(&odt("", "", p, "")).unwrap().bytes;
    let d = open(&x);
    assert!(d.shows_headings);
    let back = from_docx(&x).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(back).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(c.contains(r#"<text:chapter text:display="name" text:outline-level="1">One</text:chapter>"#), "{c}");
}

/// A contract: the clauses under each heading are in the list of the headings, whose numbers have
/// their own format. The list was written only as the numbering of the outline, so the clauses
/// were left with bullets, and the numbers with the format of the text.
#[test]
fn clauses_numbered_with_their_headings_stay_so() {
    let label = r#"<style:style style:name="L" style:family="text"><style:text-properties fo:font-weight="bold" fo:text-transform="uppercase"/></style:style>"#;
    let levels = r#"<text:list-level-style-number text:level="1" text:style-name="L" style:num-prefix="Clause " style:num-suffix="." style:num-format="1"/><text:list-level-style-number text:level="2" style:num-format="1" text:display-levels="2"/>"#;
    let styles = format!(r#"{label}<text:list-style style:name="N">{levels}</text:list-style><style:style style:name="H1" style:family="paragraph" style:default-outline-level="1" style:list-style-name="N"/><style:style style:name="C2" style:family="paragraph" style:parent-style-name="Standard" style:list-style-name="N" style:list-level="2"/>"#);
    let body = r#"<text:list text:style-name="N"><text:list-item><text:h text:style-name="H1" text:outline-level="1">One</text:h><text:list><text:list-item><text:p text:style-name="C2">a</text:p></text:list-item></text:list></text:list-item></text:list>"#;
    let mut b = to_docx(&odt(&styles, "", body, "")).unwrap().bytes;
    for _ in 0..2 {
        let d = open(&b);
        let v: Vec<_> = d.sections[0].blocks.iter().filter_map(|b| if let document::Block::Paragraph(p) = b { p.mark.as_ref() } else { None }).collect();
        assert_eq!(v.iter().map(|m| (m.text.as_str(), m.prop.bold, m.prop.caps)).collect::<Vec<_>>(), [("Clause 1.", true, true), ("1.1", false, false)]);
        let o = from_docx(&b).unwrap().bytes;
        let s = part(&o, "styles.xml");
        let c = part(&o, "content.xml");
        let list = c.split("<text:list ").nth(1).unwrap().split("text:style-name=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(s.contains(&format!("<text:list-style style:name=\"{list}\">")) && s.contains("style:list-level=\"2\""), "{s}");
        assert_eq!(s.matches("style:name=\"Number_5f_label_5f_").count(), 1, "{s}");
        b = to_docx(&o).unwrap().bytes;
    }
}

/// The room above and below a table, there and back.
#[test]
fn the_room_around_a_table_survives() {
    let auto = r#"<style:style style:name="T" style:family="table"><style:table-properties style:width="8cm" table:align="center" fo:margin-top="6pt" fo:margin-bottom="9pt"/></style:style>"#;
    let body = r#"<text:p>x</text:p><table:table table:style-name="T"><table:table-column/><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell></table:table-row></table:table>"#;
    let b = to_docx(&odt("", auto, body, "")).unwrap().bytes;
    let space = open(&b).sections[0].blocks.iter().find_map(|b| if let document::Block::Table(t) = b { Some(t.space) } else { None });
    assert_eq!(space, Some([6., 9.]));
    let c = part(&from_docx(&b).unwrap().bytes, "content.xml");
    assert!(c.contains("fo:margin-top=\"6pt\" fo:margin-bottom=\"9pt\""), "{c}");
}

/// A flat file that says nothing of kerning has it, and one in a package does not.
#[test]
fn flat_documents_kern_their_letters() {
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0""#;
    let flat = |more: &str| format!(r#"<office:document {ns} office:mimetype="application/vnd.oasis.opendocument.text"><office:styles><style:default-style style:family="paragraph"><style:text-properties fo:font-size="12pt"{more}/></style:default-style></office:styles><office:body><office:text><text:p>AVA</text:p></office:text></office:body></office:document>"#);
    let kerned = |b: &[u8]| part(&from_docx(&to_docx(b).unwrap().bytes).unwrap().bytes, "styles.xml").contains("style:letter-kerning=\"true\"");
    assert!(kerned(flat("").as_bytes()) && !kerned(flat(" style:letter-kerning=\"false\"").as_bytes()));
    assert!(!kerned(&odt("", "", "<text:p>AVA</text:p>", "")));
}

/// A table with a width of its own and a share of the text: the share wins, as in LibreOffice.
#[test]
fn the_share_of_the_text_goes_before_the_width() {
    let auto = r#"<style:style style:name="T" style:family="table"><style:table-properties style:width="40cm" style:rel-width="50%" table:align="right"/></style:style><style:style style:name="T.A" style:family="table-column"><style:table-column-properties style:column-width="10cm"/></style:style><style:style style:name="T.B" style:family="table-column"><style:table-column-properties style:column-width="30cm"/></style:style>"#;
    let cells = r#"<table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell><text:p>b</text:p></table:table-cell></table:table-row>"#;
    let body = format!(r#"<table:table table:style-name="T"><table:table-column table:style-name="T.A"/><table:table-column table:style-name="T.B"/>{cells}</table:table>"#);
    let d = open(&to_docx(&odt("", auto, &body, "")).unwrap().bytes);
    let s = &d.sections[0];
    let t = s.blocks.iter().find_map(|b| if let document::Block::Table(t) = b { Some(t) } else { None }).unwrap();
    let text = s.width - s.margin[1] - s.margin[3];
    assert!((t.grid[1] / t.grid[0] - 3.).abs() < 0.02 && (t.grid.iter().sum::<f32>() - text / 2.).abs() < 2., "{:?} {text}", t.grid);
}

/// A space after a field stays, also when there is another one before the field.
#[test]
fn spaces_around_a_field_stay() {
    let b = odt("", "", r#"<text:p>Page <text:page-number>1</text:page-number> of <text:page-count>5</text:page-count> on <text:date text:fixed="true">today</text:date> here</text:p>"#, "");
    let x = part(&to_docx(&b).unwrap().bytes, "word/document.xml");
    for t in ["> of <", "> on ", " here<"] {
        assert!(x.contains(t), "{t}: {x}");
    }
}

#[test]
fn a_section_keeps_the_line_between_its_columns() {
    let section = |sep: &str| {
        let auto = format!(r#"<style:style style:name="S" style:family="section"><style:section-properties><style:columns fo:column-count="2" fo:column-gap="1cm">{sep}</style:columns></style:section-properties></style:style>"#);
        let b = odt("", &auto, r#"<text:section text:style-name="S" text:name="s"><text:p>uno</text:p></text:section><text:p>dos</text:p>"#, "");
        part(&to_docx(&b).unwrap().bytes, "word/document.xml").matches("w:sep=").count()
    };
    assert_eq!((section(r##"<style:column-sep style:width="0.02cm" style:color="#808080"/>"##), section(""), section(r#"<style:column-sep style:style="none"/>"#), section(r#"<style:column-sep style:style="none" style:width="0.0008in"/>"#)), (1, 0, 0, 1));
}

#[test]
fn a_frame_says_whether_it_grows() {
    let frame = |on: &str, inside: &str| {
        let b = odt("", "", &format!(r#"<text:p><draw:frame text:anchor-type="as-char" svg:width="5cm"{on}><draw:text-box{inside}><text:p>uno</text:p></draw:text-box></draw:frame></text:p>"#), "");
        let d = to_docx(&b).unwrap().bytes;
        let back = part(&from_docx(&d).unwrap().bytes, "content.xml");
        let x = part(&d, "word/document.xml");
        // The mark that it does is not an empty extension, which Word would not take.
        assert_eq!(x.contains("<ro:grows "), x.contains("<a:spAutoFit/>"));
        (x.contains("<a:spAutoFit/>"), back.contains("fo:min-height="), back.contains("svg:height="))
    };
    assert_eq!(frame("", r#" fo:min-height="2cm""#), (true, true, false));
    assert_eq!(frame(r#" svg:height="2cm""#, ""), (false, false, true));
}

#[test]
fn padding_and_borders_of_paragraphs_keep_their_place() {
    let auto = |x: &str| format!(r##"<style:style style:name="P" style:family="paragraph"><style:paragraph-properties fo:margin-left="20pt" fo:background-color="#7b2d26" fo:padding="6pt" {x}/></style:style>"##);
    for (x, left) in [(r#"fo:border="none""#, 525), (r##"fo:border="1pt solid #00ff00""##, 540)] {
        let d = to_docx(&odt("", &auto(x), r#"<text:p text:style-name="P">uno</text:p>"#, "")).unwrap().bytes;
        let w = part(&d, "word/document.xml");
        assert!(w.contains(r#"w:space="6""#) && w.contains(&format!("w:left=\"{left}\"")), "{w}");
        let c = part(&from_docx(&d).unwrap().bytes, "content.xml");
        assert!(c.contains(r#"fo:margin-left="20pt""#) && c.contains(r#"fo:padding-left="6pt""#) && c.contains("none") == (left == 525), "{c}");
    }
}

#[test]
fn a_heading_without_number_inside_a_list() {
    let auto = r#"<text:list-style style:name="L"><text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."/></text:list-style>"#;
    let heading = |a: &str| format!(r#"<text:h text:outline-level="1"{a}>head</text:h>"#);
    let off = heading(r#" text:is-list-header="true""#);
    let numbered = |body: &str| {
        let d = to_docx(&odt("", auto, body, "")).unwrap().bytes;
        let back = part(&from_docx(&d).unwrap().bytes, "content.xml");
        let doc = odt_read::read(&from_docx(&d).unwrap().bytes).unwrap();
        let model::Block::P(p) = &doc.sections[0].blocks[1] else { panic!("{back}") };
        p.list.as_ref().is_some_and(|l| !l.unnumbered)
    };
    let list = |x: &str| format!(r#"<text:list text:style-name="L"><text:list-item><text:p>one</text:p></text:list-item><text:list-item>{x}</text:list-item></text:list>"#);
    let alone = |x: &str| format!(r#"<text:p>one</text:p><text:numbered-paragraph text:style-name="L" text:level="1">{x}</text:numbered-paragraph>"#);
    // LibreOffice looks at it only in headings.
    let paragraph = r#"<text:p text:is-list-header="true">two</text:p>"#;
    assert_eq!([list(&off), list(&heading("")), list(paragraph), alone(&off), alone(&heading(""))].map(|b| numbered(&b)), [false, true, true, false, true]);
}

#[test]
fn data_parts_of_word_are_told() {
    let d = to_docx(&odt("", "", "<text:p>uno</text:p>", "")).unwrap().bytes;
    let warned = |x: &str| {
        let mut q = ooxml::Package::from_bytes(d.clone()).unwrap();
        let main = q.primary().unwrap();
        ooxml::parts::add_part(&mut q, &main, "customXml/item1.xml", x.as_bytes().to_vec(), "customXml", "application/xml").unwrap();
        from_docx(&q.write().unwrap()).unwrap().warnings.iter().any(|w| w.contains("customXml"))
    };
    let sources = r#"<b:Sources xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography" SelectedStyle="\APASixthEditionOfficeOnline.xsl" StyleName="APA"/>"#;
    let empty = r#"<CoverPageProperties xmlns="http://schemas.microsoft.com/office/2006/coverPageProps"><Abstract/></CoverPageProperties>"#;
    assert_eq!([r#"<client xmlns="x"><name>Ana</name></client>"#, r#"<client id="7"/>"#, "broken", sources, empty].map(warned), [true, true, true, false, false]);
}

/// With chapters numbered, LibreOffice would number a paragraph that only has a level, and count it.
#[test]
fn a_level_alone_has_no_number() {
    let mut e = document::edit::Editor::blank();
    let s = e.start();
    let mut s = e.write((s, s), "Chapter", &[]).unwrap();
    e.set_chapters(s, Some(&document::edit::chapter_library("Chapter")[0])).unwrap();
    let style = e.styles().into_iter().find(|x| x.0.to_lowercase().contains("heading")).unwrap().0;
    s = e.paragraphs_with(s, &document::edit::ParaFormat::Style(style)).unwrap();
    s = e.split((s.1, s.1)).unwrap();
    s = e.paragraphs_with(s, &document::edit::ParaFormat::Style("Normal".into())).unwrap();
    s = e.write(s, "only a level", &[]).unwrap();
    let c = document::edit::ParaChange { outline: Some(Some(2)), ..Default::default() };
    e.paragraphs_with(s, &document::edit::ParaFormat::Change(Box::new(c))).unwrap();
    let c = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    let heads: Vec<bool> = c.split("<text:h ").skip(1).map(|h| h[..h.find('>').unwrap()].contains("text:is-list-header=\"true\"")).collect();
    assert_eq!(heads, [false, true], "{c}");
}

/// The frames of the page come before the text, not in its header.
#[test]
fn a_frame_of_the_page_is_not_lost_in_the_header() {
    let frame = r#"<draw:frame text:anchor-type="page" text:anchor-page-number="1" svg:x="3cm" svg:y="4cm" svg:width="5cm"><draw:text-box fo:min-height="1cm"><text:p>Marco</text:p></draw:text-box></draw:frame><text:p>Cuerpo</text:p>"#;
    let b = odt("", "", frame, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header><text:p>Cabecera</text:p></style:header></style:master-page>"#);
    let d = to_docx(&b).unwrap().bytes;
    assert!(part(&d, "word/document.xml").contains("Marco"));
    assert!(!part(&d, "word/header1.xml").contains("Marco"));
    assert!(part(&from_docx(&d).unwrap().bytes, "content.xml").contains("Marco"));
}

/// The padding of a text box: each side its own, taken from another style, or none; and there and back.
#[test]
fn a_text_box_keeps_its_padding() {
    let of = |graphic: &str| {
        let auto = format!(r#"<style:style style:name="f1" style:family="graphic" style:parent-style-name="Frame"><style:graphic-properties {graphic}/></style:style>"#);
        let common = r#"<style:style style:name="Frame" style:family="graphic"><style:graphic-properties fo:padding="10pt"/></style:style>"#;
        let body = r#"<text:p><draw:frame draw:style-name="f1" text:anchor-type="paragraph" svg:width="5cm" svg:height="2cm"><draw:text-box><text:p>Marco</text:p></draw:text-box></draw:frame>Cuerpo</text:p>"#;
        let d = to_docx(&odt(&auto, common, body, "")).unwrap().bytes;
        (part(&d, "word/document.xml"), part(&from_docx(&d).unwrap().bytes, "content.xml"))
    };
    for (graphic, word, back) in [
        ("", r#"lIns="127000" tIns="127000" rIns="127000" bIns="127000""#, r#"fo:padding="10pt""#),
        (r#"fo:padding="0in""#, r#"lIns="0" tIns="0" rIns="0" bIns="0""#, r#"fo:padding="0pt""#),
        (r#"fo:padding-left="3pt" fo:padding-top="1pt""#, r#"lIns="38100" tIns="12700" rIns="127000" bIns="127000""#, r#"fo:padding-top="1pt" fo:padding-right="10pt" fo:padding-bottom="10pt" fo:padding-left="3pt""#),
    ] {
        let (d, o) = of(graphic);
        assert!(d.contains(word), "{d}");
        assert!(o.contains(back), "{o}");
    }
}

/// A frame straight inside a header, after its text or without any, stays in the header.
#[test]
fn a_frame_at_the_end_of_a_header_is_kept() {
    let frame = r#"<draw:frame text:anchor-type="page" svg:x="3cm" svg:y="1cm" svg:width="5cm"><draw:text-box fo:min-height="1cm"><text:p>Marco</text:p></draw:text-box></draw:frame>"#;
    for before in ["<text:p>Cabecera</text:p>", ""] {
        let b = odt("", "", "<text:p>Cuerpo</text:p>", &format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header>{before}{frame}</style:header><style:footer><text:p>Pie</text:p></style:footer></style:master-page>"#));
        let d = to_docx(&b).unwrap().bytes;
        let q = ooxml::Package::from_bytes(d.clone()).unwrap();
        let with: Vec<String> = q.names().filter(|n| n.starts_with("word/") && n.ends_with(".xml")).filter(|n| part(&d, n).contains("Marco")).map(|n| n.to_string()).collect();
        assert!(with.len() == 1 && with[0].starts_with("word/header"), "{with:?}");
        assert!(part(&from_docx(&d).unwrap().bytes, "styles.xml").contains("Marco"));
    }
}

/// For LibreOffice, a frame of the page relative to the paragraph is relative to the page.
#[test]
fn the_paragraph_of_a_frame_of_the_page_is_the_page() {
    let x = |anchor: &str| {
        let auto = r#"<style:style style:name="f1" style:family="graphic"><style:graphic-properties style:horizontal-pos="from-left" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="page"/></style:style>"#;
        let f = format!(r#"<draw:frame draw:style-name="f1" text:anchor-type="{anchor}" svg:x="3cm" svg:y="4cm" svg:width="5cm" svg:height="1cm"><draw:text-box><text:p>Marco</text:p></draw:text-box></draw:frame>"#);
        let body = if anchor == "page" { format!("{f}<text:p>Cuerpo</text:p>") } else { format!("<text:p>{f}Cuerpo</text:p>") };
        part(&to_docx(&odt(auto, "", &body, "")).unwrap().bytes, "word/document.xml")
    };
    assert!(x("page").contains(r#"<wp:positionH relativeFrom="page">"#));
    assert!(x("paragraph").contains(r#"<wp:positionH relativeFrom="column">"#));
}

/// The first page has a header of its own and the next ones have none: each text starts where it should.
#[test]
fn only_the_first_page_leaves_room_for_its_header() {
    let masters = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1" style:next-style-name="Next"><style:header><text:p>Cabecera</text:p></style:header></style:master-page><style:master-page style:name="Next" style:page-layout-name="pm3"/>"#;
    let b = odt("", "", &"<text:p>Cuerpo</text:p>".repeat(120), masters);
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap();
    let s = s.replace(r#"fo:min-height="0cm" fo:margin-bottom="0.5cm""#, r#"fo:min-height="4cm" fo:margin-bottom="0.5cm""#);
    let second = r#"<style:page-layout style:name="pm3"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin="1.5cm"/></style:page-layout></office:automatic-styles>"#;
    q.set("styles.xml", s.replacen("</office:automatic-styles>", second, 1).into_bytes());
    let d = open(&to_docx(&q.write().unwrap()).unwrap().bytes);
    let s = &d.sections[0];
    assert!(s.title_page);
    assert!((s.margin[0] - 1.5 * 28.35).abs() < 0.5, "{}", s.margin[0]);
    let p = layout::layout(&d, &mut render::Fonts::default());
    let top = |k: usize| p[k].texts.iter().filter(|t| &*t.shape.text == "Cuerpo").map(|t| t.y).fold(f32::MAX, f32::min) / 28.35;
    assert!((top(0) - 6.).abs() < 0.1 && (top(1) - 1.5).abs() < 0.1, "{} {}", top(0), top(1));
}

/// What a header cannot be: huge pictures and letters, tables without columns.
#[test]
fn an_impossible_header_leaves_a_page() {
    for x in [r#"<text:p><draw:frame text:anchor-type="as-char" svg:width="1cm" svg:height="99999999cm"><draw:text-box/></draw:frame></text:p>"#, r#"<table:table><table:table-row/></table:table>"#, "", &"<text:p/>".repeat(3000)] {
        let b = odt("", "", "<text:p>Cuerpo</text:p>", &format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header>{x}</style:header></style:master-page>"#));
        let d = open(&to_docx(&b).unwrap().bytes);
        assert!(d.sections[0].margin.iter().all(|m| m.is_finite() && *m >= 0.));
        let p = layout::layout(&d, &mut render::Fonts::default());
        assert!(p.len() < 10 && p.iter().any(|p| p.texts.iter().any(|t| &*t.shape.text == "Cuerpo")));
    }
}

/// With a line on some side, the padding of the others also separates the text.
#[test]
fn the_padding_of_a_side_without_a_line_is_space() {
    let styles = r#"<style:style style:name="Rule" style:family="paragraph"><style:paragraph-properties fo:margin-top="10pt" fo:margin-bottom="5pt" fo:padding="8pt" fo:border-left="none" fo:border-right="none" fo:border-top="none" fo:border-bottom="1pt solid #000000"/></style:style><style:style style:name="Child" style:family="paragraph" style:parent-style-name="Rule"><style:paragraph-properties fo:margin-top="20pt"/></style:style><style:style style:name="Plain" style:family="paragraph"><style:paragraph-properties fo:margin-top="10pt" fo:padding="8pt" fo:border="none"/></style:style>"#;
    let d = open(&to_docx(&odt(styles, "", r#"<text:p text:style-name="Rule">a</text:p><text:p text:style-name="Child">b</text:p><text:p text:style-name="Plain">c</text:p>"#, "")).unwrap().bytes);
    let p: Vec<_> = d.sections[0].blocks.iter().filter_map(|b| if let document::Block::Paragraph(p) = b { Some((p.prop.before, p.prop.after)) } else { None }).collect();
    assert_eq!(p[..3], [(18., 5.), (28., 5.), (10., 0.)]);
}

/// The picture or gradient of a page, all over the paper or within its margins, and the colour of its header.
#[test]
fn the_page_has_its_background() {
    let page = |properties: &str, inside: &str, style: &str, header: &str| {
        let master = format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pmX" draw:style-name="dpX">{header}</style:master-page>"#);
        let b = odt(r##"<draw:gradient draw:name="G" draw:style="linear" draw:start-color="#ff0000" draw:end-color="#0000ff" draw:angle="0"/><draw:fill-image draw:name="A" xlink:href="Pictures/a.png"/>"##, "", "<text:p>Cuerpo</text:p>", &master);
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let s = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap();
        let layout = format!(r##"<style:page-layout style:name="pmX"><style:page-layout-properties fo:page-width="20cm" fo:page-height="30cm" fo:margin="2cm" {properties}>{inside}</style:page-layout-properties><style:header-style><style:header-footer-properties fo:min-height="3cm" fo:margin-bottom="1cm" fo:background-color="#123456"/></style:header-style></style:page-layout><style:style style:name="dpX" style:family="drawing-page"><style:drawing-page-properties {style}/></style:style></office:automatic-styles>"##);
        q.set("styles.xml", s.replacen("</office:automatic-styles>", &layout, 1).into_bytes());
        q.write().unwrap()
    };
    let header = "<style:header><text:p>Cabecera</text:p></style:header>";
    let shapes = |b: &[u8]| {
        let x = to_docx(b).unwrap().bytes;
        let h = (1..4).filter_map(|n| Some(String::from_utf8(ooxml::Package::from_bytes(x.clone()).unwrap().part(&format!("word/header{n}.xml")).ok()?.to_vec()).unwrap())).collect::<String>();
        let number = |e: &str, k: &str| (e.split(k).nth(1).unwrap().split('"').next().unwrap().parse::<i64>().unwrap() + 180_000) / 360_000;
        let sizes: Vec<(i64, i64)> = h.split("<wp:extent ").skip(1).map(|e| (number(e, "cx=\""), number(e, "cy=\""))).collect();
        (h, sizes)
    };
    // All over the paper, without a header.
    let (x, s) = shapes(&page("", "", r#"draw:fill="gradient" draw:fill-gradient-name="G" draw:background-size="full""#, ""));
    assert!(x.contains("<a:gradFill") && x.contains(r#"behindDoc="1""#), "{x}");
    assert_eq!(s, [(20, 30)]);
    // A picture within the margins, and the band of the header, 2 cm high.
    let picture = page(r#"draw:fill="bitmap" draw:fill-image-name="A" style:repeat="repeat""#, "", "", header);
    let (x, s) = shapes(&picture);
    assert!(x.contains("<a:tile") && x.contains("123456"), "{x}");
    assert_eq!(s, [(16, 26), (16, 2)]);
    // The old way; a picture that is not there, which is only named; and a page without room.
    let (x, _) = shapes(&page("", r#"<style:background-image xlink:href="Pictures/a.png" style:repeat="no-repeat" style:position="center"/>"#, "", header));
    assert_eq!(x.matches("<a:blip ").count(), 1, "{x}");
    assert_eq!(shapes(&page("", r#"<style:background-image xlink:href="Pictures/no.png"/>"#, "", "")).0.matches("<a:blip r:link=").count(), 1);
    shapes(&page(r#"fo:margin-left="900cm" draw:fill="gradient" draw:fill-gradient-name="G""#, "", "", header));
    // How the copies are drawn: many times, once in its place, and once all over the page.
    let drawn = |b: &[u8]| -> Vec<[f32; 6]> {
        let p = layout::layout(&open(&to_docx(b).unwrap().bytes), &mut render::Fonts::default());
        p[0].commands.iter().flat_map(|c| match c {
            render::Command::Figure(f) => match &f.fill {
                Some(render::Paint::Image { m, .. }) => vec![*m],
                Some(render::Paint::Tiled(t)) => t.places().collect(),
                _ => vec![],
            },
            _ => vec![],
        }).collect()
    };
    let one = |more: &str| page(&format!(r#"draw:fill="bitmap" draw:fill-image-name="A" draw:fill-image-width="2cm" draw:fill-image-height="1cm" {more}"#), "", "", "");
    let cm = |m: &[f32; 6]| [m[0], m[3], m[4], m[5]].map(|v| (v / 28.346).round());
    assert!(drawn(&one(r#"style:repeat="repeat" draw:fill-image-ref-point="top-left""#)).len() >= 8 * 26);
    assert_eq!(drawn(&one(r#"style:repeat="no-repeat" draw:fill-image-ref-point="bottom-right""#)).iter().map(cm).collect::<Vec<_>>(), [[2., 1., 16., 27.]]);
    assert_eq!(drawn(&one(r#"style:repeat="stretch""#)).iter().map(cm).collect::<Vec<_>>(), [[16., 26., 2., 2.]]);
    // It survives being saved as ODT.
    let again = from_docx(&to_docx(&picture).unwrap().bytes).unwrap().bytes;
    let (x, s) = shapes(&again);
    assert!(x.contains("<a:blip ") && s.contains(&(16, 26)), "{s:?}");
    // There it is of the page again, not a drawing in its header, which is not made for it.
    let style = |b: &[u8]| part(&from_docx(&to_docx(b).unwrap().bytes).unwrap().bytes, "styles.xml");
    let x = style(&picture);
    assert!(x.contains(r#"draw:background-size="border""#) && x.contains(r#"draw:fill="bitmap""#) && x.contains("Cabecera") && !x.contains("<draw:custom-shape"), "{x}");
    let x = style(&page("", "", r#"draw:fill="gradient" draw:fill-gradient-name="G" draw:background-size="full""#, ""));
    assert!(x.contains(r#"draw:background-size="full" draw:fill="gradient""#) && !x.contains("<draw:custom-shape") && !x.contains("<style:header>"), "{x}");
}

/// The signs around the number of the notes and the line above them, from one format to the other.
#[test]
fn signs_and_line_of_the_notes() {
    let mut e = Editor::blank();
    let at = (e.start(), e.start());
    e.insert_note(at, false).unwrap();
    e.insert_note(at, true).unwrap();
    e.set_note_signs(at, false, &["[".into(), "]&".into()]).unwrap();
    e.set_note_line(at, Some(document::NoteLine { width: 0.4, thickness: 2., color: 0x2060C0, side: 1 })).unwrap();
    let mut docx = e.bytes().unwrap();
    for _ in 0..2 {
        let odt = from_docx(&docx).unwrap().bytes;
        let s = part(&odt, "styles.xml");
        assert!(s.contains("style:num-prefix=\"[\" style:num-suffix=\"]&amp; \"") && s.contains("note-class=\"endnote\" style:num-suffix=\" \""), "{s}");
        assert!(s.contains("style:line-style=\"solid\" style:adjustment=\"right\" style:rel-width=\"40%\" style:color=\"#2060C0\"") && s.contains("footnote-sep style:width=\"2pt\""), "{s}");
        // They are not in the text too.
        let c = part(&odt, "content.xml");
        assert!(!c.contains("]&amp;"), "{c}");
        docx = to_docx(&odt).unwrap().bytes;
        let d = open(&docx);
        let l = d.note_line.unwrap();
        assert!((l.width - 0.4).abs() < 0.01 && l.thickness == 2. && l.color == 0x2060C0 && l.side == 1, "{l:?}");
        let mut t = vec![];
        for n in &d.notes {
            document::paragraphs(&n.blocks, &mut |p| t.push(p.text()));
        }
        t.sort();
        assert_eq!(t, ["[1]& ", "i "]);
    }
    e.set_note_line(at, Some(document::NoteLine::NONE)).unwrap();
    let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    assert!(part(&odt, "styles.xml").contains("style:line-style=\"none\""));
    assert_eq!(open(&to_docx(&odt).unwrap().bytes).note_line, Some(document::NoteLine::NONE));
}

/// The line between paragraphs of the same box, its shadow and the gap of each side.
#[test]
fn box_of_paragraphs() {
    use document::edit::ParaChange;
    use document::{BorderStyle, Side};
    let line = |space: f32| Some(Side { thickness: 1., color: 0x102030, style: BorderStyle::Simple, space });
    let mut e = Editor::blank();
    let at = (e.start(), e.start());
    let c = ParaChange { borders: Some([line(1.), line(20.), line(9.), line(4.)]), border_between: Some(line(6.)), border_shadow: Some(true), ..Default::default() };
    e.paragraph_format(at, &c, None).unwrap();
    let want = e.doc.sections[0].clone();
    let look = |d: &Document| {
        let mut v = None;
        document::paragraphs(&d.sections[0].blocks, &mut |p| v = Some((p.prop.borders, p.prop.border_between, p.prop.border_shadow)));
        v.unwrap()
    };
    assert!(want.blocks.len() == 1 && look(&e.doc) == (c.borders.unwrap(), line(6.), true));
    let mut docx = e.bytes().unwrap();
    for _ in 0..2 {
        assert_eq!(look(&open(&docx)), look(&e.doc));
        let odt = from_docx(&docx).unwrap().bytes;
        let x = part(&odt, "content.xml") + &part(&odt, "styles.xml");
        assert!(x.contains("style:shadow=\"#808080 3pt 3pt\"") && x.contains("style:join-border=\"false\""), "{x}");
        docx = to_docx(&odt).unwrap().bytes;
    }
    // Away again, one by one.
    e.paragraph_format(at, &ParaChange { border_shadow: Some(false), ..Default::default() }, None).unwrap();
    assert_eq!(look(&e.doc), (c.borders.unwrap(), line(6.), false));
    e.paragraph_format(at, &ParaChange { border_between: Some(None), ..Default::default() }, None).unwrap();
    assert_eq!(look(&open(&e.bytes().unwrap())), (c.borders.unwrap(), None, false));
    e.undo(false);
    e.undo(false);
    assert_eq!(look(&e.doc), (c.borders.unwrap(), line(6.), true));
}

/// A frame at the bottom of the page text, in a footer, is at the bottom of the footer; and a tab in the
/// centre that is beyond the margin takes its text to the margin.
#[test]
fn frames_and_tabs_of_a_footer() {
    let autos = r#"<style:style style:name="fr9" style:family="graphic"><style:graphic-properties style:wrap="parallel" style:vertical-pos="bottom" style:vertical-rel="page-content" style:horizontal-pos="right" style:horizontal-rel="page-content" fo:padding="0cm" fo:border="none"/></style:style><style:style style:name="Tab" style:family="paragraph"><style:paragraph-properties><style:tab-stops><style:tab-stop style:position="9cm" style:type="center"/></style:tab-stops></style:paragraph-properties></style:style>"#;
    let footer = r#"<text:p><draw:frame draw:style-name="fr9" text:anchor-type="paragraph" svg:width="5cm" svg:height="1cm"><draw:text-box><text:p text:style-name="Tab"><text:tab/>Fecha</text:p></draw:text-box></draw:frame>Pie</text:p><text:p>dos</text:p>"#;
    let b = odt(autos, "", "<text:p>Cuerpo</text:p>", &format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:footer>{footer}</style:footer></style:master-page>"#));
    let p = layout::layout(&open(&to_docx(&b).unwrap().bytes), &mut render::Fonts::default());
    let t = |s: &str| p[0].texts.iter().find(|t| &*t.shape.text == s).unwrap();
    let date = t("Fecha");
    // The page ends 2 cm above its edge.
    assert!((date.y / 28.346 - 26.7).abs() < 0.2, "{}", date.y / 28.346);
    assert!(((date.x + date.shape.width * date.size) / 28.346 - 19.).abs() < 0.1, "{}", date.x / 28.346);
}

/// Without `fo:widows` nor `fo:orphans`, a line may be left alone; and those of the default style count.
#[test]
fn loose_lines_are_those_the_file_says() {
    let of = |b: Vec<u8>| open(&to_docx(&b).unwrap().bytes).sections[0].blocks.iter().find_map(|b| if let document::Block::Paragraph(p) = b { Some(p.prop.widow_control) } else { None });
    let b = odt("", "", "<text:p>a</text:p>", "");
    assert_eq!(of(b.clone()), Some(false));
    let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap();
    q.set("styles.xml", s.replacen("<style:paragraph-properties ", r#"<style:paragraph-properties fo:orphans="2" fo:widows="2" "#, 1).into_bytes());
    let kept = q.write().unwrap();
    assert_eq!(of(kept.clone()), Some(true));
    // And both ways survive a trip.
    assert_eq!(of(from_docx(&to_docx(&kept).unwrap().bytes).unwrap().bytes), Some(true));
    let loose = from_docx(&to_docx(&b).unwrap().bytes).unwrap().bytes;
    assert_eq!(of(loose.clone()), Some(false));
    // Ours up to 0.5.0 did not say that there were none.
    let mut q = ooxml::Package::from_bytes(loose).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap().to_vec()).unwrap();
    assert!(s.contains(r#" fo:widows="0" fo:orphans="0""#), "{s}");
    q.set("styles.xml", s.replace(r#" fo:widows="0" fo:orphans="0""#, "").into_bytes());
    assert_eq!(of(q.write().unwrap()), Some(true));
}

/// Two tables in a row are not joined in Word, and are again in a row on the way back.
#[test]
fn tables_in_a_row_stay_apart() {
    let table = |t: &str| format!(r#"<table:table table:style-name="Low"><table:table-column/><table:table-row><table:table-cell office:value-type="string"><text:p>{t}</text:p></table:table-cell></table:table-row></table:table>"#);
    let autos = r#"<style:style style:name="Low" style:family="table"><style:table-properties style:width="8cm" fo:margin-top="0cm" fo:margin-bottom="1cm" table:align="left"/></style:style>"#;
    let body = format!(r#"{}<text:section text:name="S">{}</text:section>{}<text:p>fin</text:p>"#, table("uno"), table("dos"), table("tres"));
    let docx = to_docx(&odt("", autos, &body, "")).unwrap().bytes;
    let d = open(&docx);
    let kinds = |d: &Document| d.sections[0].blocks.iter().map(|b| matches!(b, document::Block::Table(_))).collect::<Vec<_>>();
    assert_eq!(kinds(&d), [true, false, true, false, true, false]);
    let p = layout::layout(&d, &mut render::Fonts::default());
    let y = |s: &str| p[0].texts.iter().find(|t| &*t.shape.text == s).unwrap().y;
    assert!((y("dos") - y("uno") - 28.35 - 13.8).abs() < 1.5, "{}", y("dos") - y("uno"));
    let back = from_docx(&docx).unwrap().bytes;
    let x = part(&back, "content.xml");
    assert_eq!((x.matches("<table:table ").count(), x.matches("<text:p").count()), (3, 4), "{x}");
    // What is typed there stays.
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    let i = x.find("ro:gap").unwrap();
    let j = i + x[i..].find("</w:p>").unwrap();
    q.set("word/document.xml", format!("{}<w:r><w:t>nuevo</w:t></w:r>{}", &x[..j], &x[j..]).into_bytes());
    assert!(part(&from_docx(&q.write().unwrap()).unwrap().bytes, "content.xml").contains("nuevo"));
}

/// A table from margin to margin is as wide as the text, whatever width it says, when read and when saved.
#[test]
fn a_table_from_margin_to_margin_does_not_leave_the_page() {
    let auto = |align: &str| format!(r#"<style:style style:name="T" style:family="table"><style:table-properties style:width="60cm" table:align="{align}"/></style:style><style:style style:name="A" style:family="table-column"><style:table-column-properties style:column-width="15cm" style:rel-column-width="16384*"/></style:style><style:style style:name="B" style:family="table-column"><style:table-column-properties style:column-width="45cm" style:rel-column-width="49151*"/></style:style>"#);
    let cell = "<table:table-cell><text:p>a</text:p></table:table-cell>";
    let body = format!(r#"<table:table table:name="T1" table:style-name="T"><table:table-column table:style-name="A"/><table:table-column table:style-name="B"/><table:table-row>{cell}{cell}</table:table-row></table:table><text:p/>"#);
    let table = |align: &str| {
        let d = open(&to_docx(&odt(&auto(align), "", &body, "")).unwrap().bytes);
        let s = &d.sections[0];
        let document::Block::Table(t) = &s.blocks[0] else { panic!() };
        (t.grid.clone(), s.width - s.margin[1] - s.margin[3])
    };
    let (grid, text) = table("margins");
    assert!((grid[0] - text / 4.).abs() < 1. && (grid[1] - text * 3. / 4.).abs() < 1., "{grid:?} {text}");
    assert!(table("left").0[1] > 1000.);
}

/// LibreOffice writes only in `styles.xml` the format of a date that a header also has, and of a
/// formula of a table.
#[test]
fn formats_written_only_with_the_headers() {
    let body = "<text:p>Hoy <text:date style:data-style-name=\"N9\">x</text:date></text:p><table:table table:name=\"T\"><table:table-column/><table:table-row><table:table-cell table:style-name=\"c\" office:value-type=\"float\" office:value=\"3\" table:formula=\"ooow:1+2\"><text:p>3,00</text:p></table:table-cell></table:table-row></table:table>";
    let autos = "<style:style style:name=\"c\" style:family=\"table-cell\" style:data-style-name=\"N2\"/>";
    let formats = "<office:automatic-styles><number:date-style style:name=\"N9\"><number:day number:style=\"long\"/><number:text>.</number:text><number:month number:style=\"long\"/></number:date-style><number:number-style style:name=\"N2\"><number:number number:decimal-places=\"2\" number:min-decimal-places=\"2\" number:min-integer-digits=\"1\"/></number:number-style>";
    let mut q = ooxml::Package::from_bytes(odt("", autos, body, "")).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
    assert!(s.contains("<office:automatic-styles>"), "{s}");
    q.set("styles.xml", s.replacen("<office:automatic-styles>", formats, 1).into_bytes());
    let doc = part(&to_docx(&q.write().unwrap()).unwrap().bytes, "word/document.xml");
    assert!(doc.contains("dd.MM") && doc.contains("0.00"), "{doc}");
}

#[test]
fn what_is_in_a_line_keeps_its_height_over_it() {
    // A line 2 pt tall with its top 20 pt over the letters, one that hangs from them, one in the middle
    // of them, and two that stand on them.
    let style = |n: &str, p: &str| format!(r#"<style:style style:name="{n}" style:family="graphic"><style:graphic-properties {p}/></style:style>"#);
    let autos = style("up", r#"style:vertical-pos="from-top""#) + &style("mid", r#"style:vertical-pos="middle" style:vertical-rel="baseline""#) + &style("on", r#"style:vertical-pos="top" style:vertical-rel="baseline""#);
    let frame = |s: &str, y: &str, h: &str| format!(r#"<text:p>a<draw:frame draw:style-name="{s}" text:anchor-type="as-char"{y} svg:width="50pt" svg:height="{h}"><draw:text-box><text:p>b</text:p></draw:text-box></draw:frame></text:p>"#);
    let body = frame("up", r#" svg:y="-20pt""#, "2pt") + &frame("up", r#" svg:y="0pt""#, "30pt") + &frame("mid", "", "30pt") + &frame("on", "", "30pt") + &frame("up", "", "30pt") + &frame("up", r#" svg:y="1e30pt""#, "30pt");
    let positions = |d: &[u8]| {
        let x = String::from_utf8(ooxml::Package::from_bytes(d.to_vec()).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
        x.split("<w:position w:val=\"").skip(1).map(|p| p[..p.find('"').unwrap()].parse::<i32>().unwrap()).collect::<Vec<_>>()
    };
    let docx = to_docx(&odt("", &autos, &body, "")).unwrap().bytes;
    let v = positions(&docx);
    assert_eq!(v[..3], [36, -60, -30]);
    assert!(v.len() <= 4 && v.iter().all(|p| p.abs() <= 3200), "{v:?}");
    // And back.
    assert_eq!(positions(&to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes), v);
}

/// What is next to the number of a note is only a sign if it has no letters, and nothing of it is lost.
#[test]
fn text_next_to_the_number_of_a_note_is_not_a_sign() {
    let mut e = Editor::blank();
    let at = (e.start(), e.start());
    for _ in 0..3 {
        e.insert_note(at, false).unwrap();
    }
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(q.part("word/footnotes.xml").unwrap().to_vec()).unwrap();
    let mut parts = x.split("<w:footnoteRef/>");
    let mut x = parts.next().unwrap().to_string();
    for (p, t) in parts.zip([")", " Ibíd.", " "]) {
        x += &format!("<w:footnoteRef/><w:t xml:space=\"preserve\">{t}</w:t>{p}");
    }
    q.set("word/footnotes.xml", x.into_bytes());
    let mut docx = q.write().unwrap();
    for _ in 0..2 {
        let odt = from_docx(&docx).unwrap().bytes;
        assert!(part(&odt, "styles.xml").contains("note-class=\"footnote\" style:num-suffix=\") \""));
        let c = part(&odt, "content.xml");
        assert_eq!((c.matches("Ibíd.").count(), c.matches(')').count()), (1, 0), "{c}");
        docx = to_docx(&odt).unwrap().bytes;
        assert_eq!(part(&docx, "word/footnotes.xml").matches("Ibíd.").count(), 1);
    }
}

/// Words around the number of the notes are seen, and they are still those of all the notes when
/// it is saved.
#[test]
fn words_around_the_number_of_a_note() {
    let note = |t: &str| format!("<text:p>a<text:note text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body><text:p>{t}</text:p></text:note-body></text:note></text:p>");
    for (signs, notes, want, kept) in [
        ("style:num-prefix=\"Nota \" style:num-suffix=\": \"", 1, "Nota 1: uno", "style:num-prefix=\"Nota \" style:num-suffix=\": \""),
        ("style:num-suffix=\"º\"", 1, "1º uno", " style:num-suffix=\"º \""),
        ("style:num-prefix=\"(nota\u{a0}\" style:num-suffix=\" del autor)\"", 2, "(nota\u{a0}1 del autor) uno", "style:num-prefix=\"(nota\u{a0}\" style:num-suffix=\" del autor) \""),
    ] {
        let body: String = ["uno", "dos"][..notes].iter().map(|t| note(t)).collect();
        let styles = format!("<text:notes-configuration text:note-class=\"footnote\" {signs} style:num-format=\"1\" text:start-value=\"0\"/>");
        let mut odt = odt(&styles, "", &body, "");
        for _ in 0..2 {
            let c = to_docx(&odt).unwrap();
            assert!(c.warnings.is_empty(), "{:?}", c.warnings);
            let mut t = String::new();
            document::paragraphs(&open(&c.bytes).notes[0].blocks, &mut |p| t += &p.text());
            assert_eq!(t, want);
            odt = from_docx(&c.bytes).unwrap().bytes;
            assert!(part(&odt, "styles.xml").contains(&format!("note-class=\"footnote\" {}", kept.trim())), "{}", part(&odt, "styles.xml"));
            assert!(part(&odt, "content.xml").contains(">uno<"));
        }
    }
}

/// A text box with a gradient, a picture or a hatch is still a text box, and it is seen.
#[test]
fn the_fill_of_a_frame_is_kept() {
    let common = r##"<draw:gradient draw:name="G" draw:style="linear" draw:start-color="#ff0000" draw:end-color="#0000ff" draw:angle="0"/><draw:hatch draw:name="H" draw:style="single" draw:color="#00ff00" draw:distance="0.2cm" draw:rotation="450"/><draw:fill-image draw:name="A" xlink:href="Pictures/a.png"/><style:style style:name="Frame" style:family="graphic"><style:graphic-properties draw:fill="none"/></style:style>"##;
    for (fill, word, odf) in [
        (r#"draw:fill="gradient" draw:fill-gradient-name="G""#, "<a:gradFill", "draw:fill=\"gradient\""),
        (r#"draw:fill="hatch" draw:fill-hatch-name="H""#, "<a:pattFill", "draw:fill=\""),
        (r#"draw:fill="bitmap" draw:fill-image-name="A" style:repeat="stretch""#, "<a:blipFill", "draw:fill=\"bitmap\""),
    ] {
        let auto = format!(r##"<style:style style:name="fr1" style:family="graphic" style:parent-style-name="Frame"><style:graphic-properties fo:padding="0.1cm" fo:border="1pt solid #112233" {fill}/></style:style>"##);
        let body = r#"<text:p>x<draw:frame draw:style-name="fr1" draw:name="Box" text:anchor-type="paragraph" svg:x="1cm" svg:y="1cm" svg:width="6cm"><draw:text-box fo:min-height="3cm"><text:p>inside</text:p></draw:text-box></draw:frame></text:p>"#;
        let mut b = odt(common, &auto, body, "");
        for _ in 0..2 {
            let docx = to_docx(&b).unwrap().bytes;
            let x = part(&docx, "word/document.xml");
            assert!(x.contains("txBox=\"1\"") && x.contains(word) && x.contains("<a:spAutoFit/>"), "{fill}: {x}");
            let d = open(&docx);
            let figures = layout::layout(&d, &mut render::Fonts::default()).iter().flat_map(|p| p.commands.clone()).filter(|c| matches!(c, render::Command::Figure(f) if !matches!(f.fill, None | Some(render::Paint::Solid(..))))).count();
            assert!(figures > 0 || word == "<a:pattFill", "{fill}: not seen");
            b = from_docx(&docx).unwrap().bytes;
            let c = part(&b, "content.xml");
            let style = c.split("<draw:frame draw:style-name=\"").nth(1).unwrap_or_else(|| panic!("{c}")).split('"').next().unwrap();
            let own = c.split(&format!("style:name=\"{style}\"")).nth(1).unwrap().split("</style:style>").next().unwrap();
            assert!(own.contains(odf) && !own.contains("draw:fill=\"none\"") && own.contains("fo:border=\"1pt solid #112233\""), "{own}");
            assert_eq!(own.matches("draw:fill=\"").count(), 1, "{own}");
        }
    }
}
