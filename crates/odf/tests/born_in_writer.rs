//! What LibreOffice Writer makes from its menus and has no equal in Word: after going through here
//! it is still in the ODT, and it is seen as there.
use odf::text::{from_docx, to_docx};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" xmlns:ooow="http://openoffice.org/2004/writer" xmlns:math="http://www.w3.org/1998/Math/MathML""#;

fn odt(autos: &str, body: &str) -> Vec<u8> {
    let content = format!(r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{autos}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"#);
    let styles = format!(r##"<office:document-styles {NS} office:version="1.3"><office:styles><style:default-style style:family="graphic"><style:graphic-properties svg:stroke-color="#3465a4" draw:fill-color="#729fcf" fo:wrap-option="no-wrap"/></style:default-style><style:style style:name="Standard" style:family="paragraph"/><style:style style:name="Frame" style:family="graphic"><style:graphic-properties draw:fill="none" fo:padding="0.15cm" fo:border="0.06pt solid #000000"/></style:style></office:styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="2cm" fo:margin-right="2cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="pm1"/></office:master-styles></office:document-styles>"##);
    let mut q = ooxml::Package::new(&[]);
    q.set("mimetype", b"application/vnd.oasis.opendocument.text".to_vec());
    q.set("content.xml", content.into_bytes());
    q.set("styles.xml", styles.into_bytes());
    q.write().unwrap()
}
fn part(file: &[u8], name: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(file.to_vec()).unwrap().part(name).unwrap()).unwrap()
}
/// The DOCX and the ODT it goes back to, both as text.
fn there_and_back(autos: &str, body: &str) -> (Vec<u8>, String, String) {
    let docx = to_docx(&odt(autos, body)).unwrap().bytes;
    let back = part(&from_docx(&docx).unwrap().bytes, "content.xml");
    let word = part(&docx, "word/document.xml");
    (docx, word, back)
}
fn all_in(x: &str, wanted: &[&str]) {
    for w in wanted {
        assert!(x.contains(w), "{w} in {x}");
    }
}

/// The text of a shape begins at its side, and goes past the other one if it does not fit.
#[test]
fn the_text_of_a_drawn_shape_has_no_room_around_nor_wraps() {
    let autos = r#"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:textarea-vertical-align="middle" style:wrap="run-through" style:horizontal-pos="from-left" style:horizontal-rel="paragraph" style:vertical-pos="from-top" style:vertical-rel="paragraph"/></style:style>"#;
    let body = r#"<text:p>x<draw:custom-shape text:anchor-type="paragraph" draw:style-name="g" svg:x="5cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"><text:p>several words that need more than one line</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 0 0 Z N"/></draw:custom-shape></text:p>"#;
    let (docx, word, back) = there_and_back(autos, body);
    all_in(&word, &[r#"lIns="0" tIns="0" rIns="0" bIns="0""#, r#"wrap="none""#]);
    all_in(&back, &[r#"fo:padding-left="0cm""#, r#"fo:wrap-option="no-wrap""#]);
    let d = document::Document::from_package(&mut ooxml::Package::from_bytes(docx.clone()).unwrap()).unwrap();
    let pages = layout::layout(&d, &mut render::Fonts::default());
    let v: Vec<_> = pages[0].texts.iter().filter(|t| t.shape.text.contains("several") || t.shape.text.contains("line")).map(|t| (t.x, t.y)).collect();
    let (x, y) = v[0];
    assert!((x - 7. * 28.35).abs() < 1., "{v:?}");
    assert!(v.iter().all(|t| (t.1 - y).abs() < 0.1), "{v:?}");
}

/// A drawn text goes over the shapes without hiding them. LibreOffice paints a frame that only says
/// that it has no fill as the page.
#[test]
fn what_is_behind_a_drawn_text_is_seen() {
    let clear = r#"style:background-transparency="100%""#;
    let frame = |parent: &str| {
        let autos = format!(r#"<style:style style:name="f" style:family="graphic"{parent}><style:graphic-properties draw:stroke="none" draw:fill="none" style:wrap="run-through"/></style:style>"#);
        there_and_back(&autos, r#"<text:p>x<draw:frame draw:style-name="f" text:anchor-type="paragraph" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><draw:text-box><text:p>over</text:p></draw:text-box></draw:frame></text:p>"#).2
    };
    assert!(frame("").contains(clear));
    // Those of the text are as they were.
    assert!(!frame(r#" style:parent-style-name="Frame""#).contains(clear));
}

#[test]
fn a_frame_keeps_its_columns_and_its_colour() {
    let columns = r##"<style:columns fo:column-count="2" fo:column-gap="0.5cm"><style:column-sep style:width="0.009cm" style:color="#ff0000" style:height="80%"/><style:column style:rel-width="1000*" fo:start-indent="0cm" fo:end-indent="0.25cm"/><style:column style:rel-width="3000*" fo:start-indent="0.25cm" fo:end-indent="0cm"/></style:columns>"##;
    let autos = format!(r##"<style:style style:name="f" style:family="graphic" style:parent-style-name="Frame"><style:graphic-properties fo:border-left="2pt solid #0000ff" fo:border-right="2pt solid #0000ff" fo:border-top="2pt solid #0000ff" fo:border-bottom="4pt double #0000ff">{columns}</style:graphic-properties></style:style>"##);
    let (_, word, back) = there_and_back(&autos, r#"<text:p>x<draw:frame draw:style-name="f" text:anchor-type="paragraph" svg:width="8cm" svg:height="2cm"><draw:text-box><text:p>in columns</text:p></draw:text-box></draw:frame></text:p>"#);
    all_in(&back, &[columns, r##"fo:border-bottom="4pt double #0000ff""##]);
    all_in(&word, &[r#"<a:srgbClr val="0000FF"/>"#]);
}

#[test]
fn fields_that_word_does_not_have_stay() {
    let fields = [
        r#"<text:placeholder text:description="hint" text:placeholder-type="image">&lt;Picture&gt;</text:placeholder>"#,
        r#"<text:title text:fixed="true">Old title</text:title>"#,
        r#"<text:author-name text:fixed="false">Zoe</text:author-name>"#,
        r#"<text:database-row-select text:condition="ooow:TRUE" text:table-name="t" text:table-type="table" text:database-name="b" text:row-number="3">"#,
        r#"<text:alphabetical-index-mark text:string-value="Word, the" text:key1="Things" text:key2="Small"/>"#,
        r#"<text:reference-ref text:reference-format="chapter" text:ref-name="here">2</text:reference-ref>"#,
    ];
    let body: String = fields.iter().map(|f| format!("<text:p>{f}{}</text:p>", if f.contains("row-select") { "</text:database-row-select>" } else { "" })).collect();
    let (_, word, back) = there_and_back("", &format!("{body}<text:p><text:reference-mark-start text:name=\"here\"/>x<text:reference-mark-end text:name=\"here\"/></text:p>"));
    all_in(&word, &["XE &quot;Things:Small:Word, the&quot;"]);
    // The order of what they say does not matter.
    for f in fields {
        let own = |x: &str| x.split('>').next().unwrap().split("\" ").map(|a| a.trim_end_matches('/').trim_end_matches('"').to_string()).collect::<std::collections::BTreeSet<_>>();
        let name = f.split(' ').next().unwrap();
        let strip = |x: &str| own(x.strip_prefix(name).unwrap().trim_start());
        assert!(back.match_indices(name).any(|(i, _)| strip(&back[i..]) == strip(f)), "{f} in {back}");
    }
}

#[test]
fn a_source_keeps_what_word_does_not_have() {
    let marks = [
        r#"text:identifier="KN84" text:bibliography-type="manual" text:author="Knuth, D." text:title="TeXbook" text:year="1984""#,
        r#"text:identifier="PH" text:bibliography-type="phdthesis" text:author="Roe, J." text:title="Thesis" text:school="Uni""#,
    ];
    let more = [r#"text:isbn="0-201""#, r#"text:chapter="7""#, r#"text:note="a note""#, r#"text:custom1="own""#, r#"text:series="A series""#];
    let body = format!("<text:p><text:bibliography-mark {} {}>[KN84]</text:bibliography-mark> <text:bibliography-mark {}>[PH]</text:bibliography-mark></text:p>", marks[0], more.join(" "), marks[1]);
    let docx = to_docx(&odt("", &body)).unwrap().bytes;
    all_in(&part(&docx, "customXml/item1.xml"), &["<b:StandardNumber>0-201</b:StandardNumber>", "<b:ChapterNumber>7</b:ChapterNumber>", "<b:Comments>a note ["]);
    let mut d = document::edit::Editor::new(docx.clone()).unwrap();
    // Changing it there loses nothing either.
    let start = document::edit::TextPos { p: d.start().p, i: 0 };
    let mut s = d.sources().into_iter().find(|s| s.tag == "KN84").unwrap();
    s.year = "1986".into();
    d.set_source((start, start), &s).unwrap();
    for (file, year) in [(docx, "1984"), (d.bytes().unwrap(), "1986")] {
        let back = part(&from_docx(&file).unwrap().bytes, "content.xml");
        all_in(&back, &more);
        all_in(&back, &[r#"text:bibliography-type="manual""#, r#"text:bibliography-type="phdthesis""#, r#"text:school="Uni""#, &format!("text:year=\"{year}\"")]);
        assert_eq!(back.matches("0-201").count(), 1, "{back}");
        assert!(!back.contains("booktitle"), "{back}");
    }
}

#[test]
fn tables_keep_their_place_their_locks_and_their_formulas() {
    let autos = r##"<style:style style:name="T" style:family="table"><style:table-properties style:width="13cm" fo:margin-left="2cm" fo:margin-right="2cm" table:align="margins" fo:background-color="#f0f0ff"/></style:style><style:style style:name="C" style:family="table-column"><style:table-column-properties style:column-width="6.5cm" style:rel-column-width="32767*"/></style:style><style:style style:name="Own" style:family="table-cell"><style:table-cell-properties fo:background-color="#ccffcc"/></style:style>"##;
    let body = r#"<table:table table:name="T" table:style-name="T"><table:table-column table:style-name="C" table:number-columns-repeated="2"/><table:table-row><table:table-cell table:style-name="Own" table:protected="true" office:value-type="float" office:value="4"><text:p>4</text:p></table:table-cell><table:table-cell table:formula="ooow:sqrt &lt;A1&gt; + 10 phd" office:value-type="float" office:value="2.4"><text:p>2.4</text:p></table:table-cell></table:table-row></table:table><text:p/>"#;
    let (_, word, back) = there_and_back(autos, body);
    // The text is 17 cm wide.
    all_in(&word, &[r#"<w:gridCol w:w="3685"/>"#, r#"w:fill="F0F0FF""#, r#"w:fill="CCFFCC""#]);
    all_in(&back, &[r#"table:protected="true""#, r#"table:formula="ooow:sqrt &lt;A1&gt; + 10 phd""#, r#"fo:margin-left="2cm""#]);
    // It is the one of the table, and not of each cell.
    assert_eq!(back.to_lowercase().matches("#f0f0ff").count(), 1, "{back}");
    let cell = word.split("<w:tcPr").nth(2).unwrap().split("</w:tcPr>").next().unwrap();
    assert!(cell.contains("F0F0FF"), "{cell}");
}

/// `left` and `right` are sides of the page also from right to left; `start` and `end` are not.
#[test]
fn the_side_of_a_paragraph_from_right_to_left() {
    let style = |n: &str, a: &str| format!(r#"<style:style style:name="{n}" style:family="paragraph"><style:paragraph-properties fo:text-align="{a}" style:writing-mode="rl-tb"/></style:style>"#);
    let autos = [("L", "left"), ("R", "right"), ("S", "start"), ("E", "end")].map(|(n, a)| style(n, a)).concat();
    let (docx, _, back) = there_and_back(&autos, r#"<text:p text:style-name="L">אב</text:p><text:p text:style-name="R">אב</text:p><text:p text:style-name="S">אב</text:p><text:p text:style-name="E">אב</text:p>"#);
    let d = document::Document::from_package(&mut ooxml::Package::from_bytes(docx.clone()).unwrap()).unwrap();
    let mut v = vec![];
    document::paragraphs(&d.sections[0].blocks, &mut |p| v.push(p.prop.align));
    use document::Align::{Left, Right};
    assert_eq!(v, [Right, Left, Left, Right]);
    all_in(&back, &[r#"fo:text-align="left""#, r#"fo:text-align="right""#]);
}

/// A formula between words stays in its line, though LibreOffice says of all of them that they are blocks.
#[test]
fn a_formula_among_words_is_not_a_line_of_its_own() {
    let f = r#"<draw:frame text:anchor-type="as-char" svg:width="1cm" svg:height="1cm"><draw:object><math:math display="block"><math:mi>x</math:mi></math:math></draw:object></draw:frame>"#;
    let (_, word, _) = there_and_back("", &format!("<text:p>if {f}</text:p>"));
    assert!(word.contains("<m:oMath") && !word.contains("oMathPara"), "{word}");
    let (_, word, _) = there_and_back("", &format!("<text:p>{f}</text:p>"));
    assert!(word.contains("oMathPara"), "{word}");
}
