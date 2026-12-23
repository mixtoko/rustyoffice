//! What Word has no word for goes through a DOCX and back, while nobody changes it.
use super::tests::{odt, well_formed};
use super::*;
use document::edit::{CharFormat, Editor, PageSetup};

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
/// Its content after going through a DOCX, with the styles of its paragraphs first.
fn back(b: &[u8]) -> String {
    let docx = to_docx(b).unwrap().bytes;
    well_formed(&docx);
    part(&from_docx(&docx).unwrap().bytes, "content.xml")
}
fn letters(properties: &str) -> String {
    let auto = format!(r#"<style:style style:name="T1" style:family="text"><style:text-properties {properties}/></style:style>"#);
    odt_with(&auto, r#"<text:p>uno <text:span text:style-name="T1">dos</text:span> tres</text:p>"#)
}
fn odt_with(auto: &str, body: &str) -> String {
    back(&odt("", auto, body, ""))
}

#[test]
fn letters_keep_what_word_does_not_have() {
    for p in [
        r#"fo:font-weight="300""#,
        r#"fo:font-style="oblique""#,
        r#"style:text-underline-style="small-wave" style:text-underline-width="auto" style:text-underline-color="font-color""#,
        r#"style:text-line-through-style="solid" style:text-line-through-text="X""#,
        r#"fo:text-transform="capitalize""#,
        r#"style:text-position="33% 58%""#,
        r##"fo:color="#ff0000" loext:opacity="40%""##,
        r#"fo:font-size="10.3pt""#,
        r#"style:text-rotation-angle="90" style:text-rotation-scale="fixed""#,
        r#"style:text-combine="lines" style:text-combine-start-char="(""#,
        r#"style:text-blinking="true""#,
        r#"style:text-emphasize="disc below""#,
        r##"loext:shadow="#808080 0.1cm 0.1cm""##,
        r#"fo:hyphenate="false""#,
    ] {
        let x = letters(p);
        for a in p.split("\" ") {
            assert!(x.contains(a.trim_end_matches('"')), "{a}: {x}");
        }
    }
}

#[test]
fn what_is_changed_is_not_undone_by_what_was_kept() {
    let auto = r#"<style:style style:name="T1" style:family="text"><style:text-properties fo:font-weight="300" style:text-blinking="true"/></style:style>"#;
    let docx = to_docx(&odt("", auto, r#"<text:p><text:span text:style-name="T1">dos</text:span></text:p>"#, "")).unwrap().bytes;
    let mut e = Editor::new(docx).unwrap();
    let all = (e.start(), e.final_());
    e.format_value(all, &[CharFormat::Bold(true)]).unwrap();
    let x = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    assert!(x.contains(r#"fo:font-weight="bold""#) && !x.contains(r#""300""#), "{x}");
    assert!(x.contains(r#"style:text-blinking="true""#), "{x}");
}

#[test]
fn paragraphs_keep_what_word_does_not_have() {
    for p in [
        r#"fo:text-align="justify" fo:text-align-last="justify" style:justify-single-word="true""#,
        r#"style:auto-text-indent="true""#,
        r#"style:line-spacing="0.3cm""#,
        r#"fo:orphans="4" fo:widows="3""#,
        r#"style:vertical-align="middle""#,
        r##"style:shadow="#ff0000 -0.3cm -0.3cm""##,
        r#"style:register-true="true""#,
        r#"loext:word-spacing="120%""#,
        r#"loext:hyphenation-zone="1cm""#,
        r##"fo:border-top="7.51pt double #ff0000" style:border-line-width-top="0.088cm 0.088cm 0.088cm" fo:padding-top="0.3cm""##,
    ] {
        let x = odt_with(&format!(r#"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties {p}/></style:style>"#), r#"<text:p text:style-name="P1">uno</text:p>"#);
        for a in p.split("\" ") {
            assert!(x.contains(a.trim_end_matches('"')), "{a}: {x}");
        }
    }
}

#[test]
fn tabs_keep_their_sign_and_their_fill() {
    let auto = r#"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties><style:tab-stops><style:tab-stop style:position="4cm" style:type="char" style:char="."/><style:tab-stop style:position="8cm" style:leader-style="dotted" style:leader-text="*"/></style:tab-stops></style:paragraph-properties></style:style>"#;
    let x = odt_with(auto, r#"<text:p text:style-name="P1">uno<text:tab/>1.5</text:p>"#);
    assert!(x.contains(r#"style:char=".""#) && x.contains(r#"style:leader-text="*""#), "{x}");
}

#[test]
fn a_drop_cap_of_a_word_is_still_of_a_word() {
    let auto = r#"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties><style:drop-cap style:lines="3" style:length="word" style:style-name="Mi_20_letra"/></style:paragraph-properties></style:style>"#;
    let styles = r##"<style:style style:name="Mi_20_letra" style:display-name="Mi letra" style:family="text"><style:text-properties fo:color="#ff0000"/></style:style>"##;
    let docx = to_docx(&odt(styles, auto, r#"<text:p text:style-name="P1">Había una vez</text:p>"#, "")).unwrap().bytes;
    let b = from_docx(&docx).unwrap().bytes;
    let x = part(&b, "content.xml");
    let name = part(&b, "styles.xml").split(r#"style:display-name="Mi letra""#).next().unwrap().rsplit("style:name=\"").next().unwrap().split('"').next().unwrap().to_string();
    assert!(x.contains(r#"style:length="word""#) && x.contains(&format!("style:style-name=\"{name}\"")), "{name} {x}");
}

#[test]
fn a_paragraph_that_breaks_its_words_does_not_make_the_others_do_it() {
    let auto = r#"<style:style style:name="P1" style:family="paragraph"><style:text-properties fo:hyphenate="true" fo:hyphenation-remain-char-count="4" fo:hyphenation-push-char-count="3"/></style:style>"#;
    let docx = to_docx(&odt("", auto, r#"<text:p text:style-name="P1">uno</text:p><text:p>dos</text:p>"#, "")).unwrap().bytes;
    let b = from_docx(&docx).unwrap().bytes;
    let default = part(&b, "styles.xml").split("</style:default-style>").next().unwrap().to_string();
    assert!(!default.contains(r#"fo:hyphenate="true""#), "{default}");
    let x = part(&b, "content.xml");
    assert!(x.contains(r#"fo:hyphenate="true""#) && x.contains(r#"fo:hyphenation-remain-char-count="4""#), "{x}");
}

/// A page of a colour, with a header and mirrored, and one with nothing.
fn two_pages() -> Vec<u8> {
    let auto = r#"<style:style style:name="P1" style:family="paragraph" style:master-page-name="Color"/><style:style style:name="P2" style:family="paragraph" style:master-page-name="Standard"/>"#;
    let master = r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/><style:master-page style:name="Color" style:page-layout-name="pm9"><style:header><text:p>Cabecera</text:p></style:header></style:master-page>"#;
    let b = odt("", auto, r#"<text:p text:style-name="P1">uno</text:p><text:p text:style-name="P2">dos</text:p>"#, master);
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
    let layout = r##"<style:page-layout style:name="pm9" style:page-usage="mirrored"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin="2cm" fo:background-color="#ffeecc" style:layout-grid-mode="line"><style:footnote-sep style:width="0.1cm" style:rel-width="60%"/></style:page-layout-properties><style:header-style><style:header-footer-properties svg:height="1.5cm" fo:margin-bottom="0.7cm" fo:margin-left="1cm"/></style:header-style></style:page-layout>"##;
    q.set("styles.xml", s.replacen("<style:page-layout ", &format!("{layout}<style:page-layout "), 1).into_bytes());
    q.write().unwrap()
}
#[test]
fn each_page_keeps_its_color_and_its_layout() {
    let docx = to_docx(&two_pages()).unwrap().bytes;
    well_formed(&docx);
    let s = part(&from_docx(&docx).unwrap().bytes, "styles.xml");
    assert_eq!(s.matches(r##"fo:background-color="#FFEECC""##).count(), 1, "{s}");
    assert_eq!(s.matches("<style:header>").count(), 1, "{s}");
    for a in [r#"style:page-usage="mirrored""#, r#"style:layout-grid-mode="line""#, r#"style:rel-width="60%""#, r#"svg:height="1.5cm""#, r#"fo:margin-left="1cm""#] {
        assert_eq!(s.matches(a).count(), 1, "{a} {s}");
    }
}
#[test]
fn a_page_that_is_changed_is_as_it_is_now() {
    let mut e = Editor::new(to_docx(&two_pages()).unwrap().bytes).unwrap();
    let all = (e.start(), e.final_());
    e.page_color(all, Some(0x00AA00)).unwrap();
    let s = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "styles.xml");
    assert_eq!(s.matches(r##"fo:background-color="#00AA00""##).count(), 2, "{s}");
    let d = PageSetup::from_section(&e.doc.sections[0]);
    e.page_format((e.start(), e.start()), &PageSetup { margin: [72.; 4], ..d }).unwrap();
    let s = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "styles.xml");
    assert!(!s.contains(r#"fo:margin="2cm""#) && s.contains(r#"fo:margin-left="72pt""#), "{s}");
}

fn picture(properties: &str, attrs: &str, inside: &str) -> String {
    let auto = format!(r#"<style:style style:name="fr1" style:family="graphic"><style:graphic-properties {properties}/></style:style>"#);
    odt_with(&auto, &format!(r#"<text:p>uno<draw:frame draw:style-name="fr1" draw:name="Mi marco" text:anchor-type="paragraph" svg:x="1cm" svg:y="1cm" svg:width="4cm" {attrs}>{inside}</draw:frame></text:p>"#))
}
#[test]
fn frames_and_pictures_keep_what_word_does_not_have() {
    let height = r#"svg:height="2cm""#;
    let image = r#"<draw:image xlink:href="Pictures/a.png" xlink:type="simple"/>"#;
    let text = "<draw:text-box><text:p>dentro</text:p></draw:text-box>";
    for (p, only) in [
        (r#"style:vertical-pos="from-top" style:vertical-rel="page-content" style:horizontal-pos="outside" style:horizontal-rel="page-end-margin""#, ""),
        (r#"style:wrap="dynamic" style:number-wrapped-paragraphs="1""#, ""),
        (r##"fo:background-color="#ffeeaa" style:background-transparency="60%""##, ""),
        (r##"style:shadow="#808080 0.2cm 0.2cm""##, ""),
        (r#"style:protect="content size position""#, ""),
        (r#"style:print-content="false""#, ""),
        (r#"loext:decorative="true""#, ""),
        (r##"fo:border-top="0.06pt solid #000000" fo:border-bottom="7.51pt double #ff0000""##, "text"),
        (r#"draw:textarea-vertical-align="middle""#, "text"),
        (r#"draw:gamma="200%" draw:color-inversion="true""#, "image"),
    ] {
        for (kind, inside) in [("text", text), ("image", image)].iter().filter(|k| only.is_empty() || k.0 == only) {
            let x = picture(p, height, inside);
            for a in p.split("\" ") {
                assert!(x.contains(a.trim_end_matches('"')), "{kind} {a}: {x}");
            }
            assert!(x.contains("draw:name=\"Mi marco\""), "{kind}: {x}");
        }
    }
    for inside in [text, image] {
        let x = picture("", r#"svg:height="2cm" style:rel-width="50%""#, &format!("{inside}<svg:title>Título</svg:title><svg:desc>Qué es</svg:desc>"));
        assert!(x.contains(r#"style:rel-width="50%""#) && x.contains("<svg:title>Título</svg:title><svg:desc>Qué es</svg:desc>"), "{x}");
    }
}

#[test]
fn tables_keep_their_name_and_the_values_of_their_cells() {
    let auto = r##"<style:style style:name="T" style:family="table"><style:table-properties style:width="17cm" fo:margin-left="1cm" fo:margin-right="2cm" table:align="margins" style:shadow="#808080 0.2cm 0.2cm"/></style:style><number:number-style style:name="N1"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/></number:number-style><style:style style:name="C" style:family="table-cell" style:data-style-name="N1"><style:table-cell-properties fo:border="0.5pt solid #000000" style:cell-protect="protected"/></style:style>"##;
    let body = r#"<table:table table:name="Ventas" table:style-name="T" table:template-name="Academic"><table:table-column/><table:table-row><table:table-cell table:style-name="C" office:value-type="float" office:value="1234.567"><text:p>1.234,57</text:p></table:table-cell></table:table-row></table:table><text:p/>"#;
    let styles = r#"<style:default-style style:family="table"><style:table-properties table:border-model="collapsing"/></style:default-style>"#;
    let docx = to_docx(&odt(styles, auto, body, "")).unwrap().bytes;
    let x = part(&from_docx(&docx).unwrap().bytes, "content.xml");
    for a in [r#"table:name="Ventas""#, r#"table:template-name="Academic""#, r#"table:align="margins""#, r#"table:border-model="collapsing""#, r#"style:cell-protect="protected""#, r#"office:value-type="float" office:value="1234.567""#, "style:data-style-name="] {
        assert!(x.contains(a), "{a}: {x}");
    }
    // What is typed over it is no longer that number.
    let mut e = Editor::new(docx).unwrap();
    let s = e.start();
    e.write((s, s), "9", &[]).unwrap();
    let x = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    assert!(!x.contains("1234.567") && x.contains("91.234,57") && x.contains(r#"office:value-type="string""#), "{x}");
}

/// LibreOffice takes for a drawing what does not come from `Graphics`: it does not crop it nor turn it
/// upside down, and says nothing of its name.
#[test]
fn a_picture_that_is_cropped_or_turned_is_still_a_picture() {
    let image = r#"<draw:image xlink:href="Pictures/a.png" xlink:type="simple"/>"#;
    for (p, a) in [
        (r#"fo:clip="rect(0.01cm, 0cm, 0cm, 0cm)""#, "fo:clip=\"rect("),
        (r#"style:mirror="vertical""#, "style:mirror=\"vertical\""),
        (r##"fo:border="1.5pt solid #3355aa""##, "1.5pt solid #3355aa"),
    ] {
        let x = picture(&format!("{p} loext:decorative=\"true\""), r#"svg:height="2cm""#, image);
        assert!(x.contains(a) && x.contains("style:parent-style-name=\"Graphics\"") && x.contains("draw:name=\"Mi marco\"") && x.contains("loext:decorative=\"true\""), "{x}");
    }
    let turn = "translate (-2cm -1cm) rotate (1.5707963267949) translate (2cm 1cm)";
    let x = picture("", &format!(r#"svg:height="2cm" draw:transform="{turn}""#), image);
    let said = x.split("draw:transform=\"").nth(1).unwrap();
    assert!(said.starts_with("translate (-56.69pt -28.35pt) rotate (1.57"), "{said}");
    assert!(x.contains("svg:x=\"28.35pt\"") && x.contains("Graphics"), "{x}");
}

#[test]
fn text_beside_a_picture_in_the_middle_goes_before_it() {
    let auto = r#"<style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="dynamic" style:mirror="horizontal" style:horizontal-pos="center" style:horizontal-rel="paragraph" style:vertical-pos="top" style:vertical-rel="paragraph"/></style:style>"#;
    let body = format!(r#"<text:p><draw:frame draw:style-name="fr1" text:anchor-type="paragraph" svg:width="3cm" svg:height="2cm"><draw:image xlink:href="Pictures/a.png" xlink:type="simple"/></draw:frame>{}</text:p>"#, "palabra ".repeat(40));
    let d = document::Document::from_package(&mut ooxml::Package::from_bytes(to_docx(&odt("", auto, &body, "")).unwrap().bytes).unwrap()).unwrap();
    let p = layout::layout(&d, &mut render::Fonts::default());
    let first = p[0].texts.iter().min_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap()).unwrap();
    assert!(first.x < 80., "{}", first.x);
}

#[test]
fn a_place_in_the_right_margin_is_in_the_right_margin() {
    let image = r#"<draw:image xlink:href="Pictures/a.png" xlink:type="simple"/>"#;
    let auto = r#"<style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="run-through" style:horizontal-pos="from-left" style:horizontal-rel="page-end-margin" style:vertical-pos="top" style:vertical-rel="paragraph"/></style:style>"#;
    let body = format!(r#"<text:p>uno<draw:frame draw:style-name="fr1" text:anchor-type="paragraph" svg:x="0.5cm" svg:width="1cm" svg:height="1cm">{image}</draw:frame></text:p>"#);
    let x = part(&to_docx(&odt("", auto, &body, "")).unwrap().bytes, "word/document.xml");
    let at: f64 = x.split("<wp:posOffset>").nth(1).unwrap().split('<').next().unwrap().parse().unwrap();
    assert!((at / 360_000. - 19.5).abs() < 0.02, "{at}");
}
