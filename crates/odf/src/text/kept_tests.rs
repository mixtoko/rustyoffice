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
        r##"fo:color="#FF0000" loext:opacity="40%""##,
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

/// Word has one border for the four sides of some letters: an ODT with others keeps them, and says so for the rest.
#[test]
fn letters_with_a_border_on_some_sides() {
    for (p, lost) in [
        (r##"loext:border-top="none" loext:border-bottom="1pt solid #ff0000" loext:border-left="none" loext:border-right="none""##, true),
        (r##"fo:border-bottom="1pt solid #ff0000""##, true),
        (r##"loext:border-bottom="1pt solid #ff0000" loext:padding="0.1cm""##, true),
        (r##"loext:border="1pt solid #ff0000""##, false),
        (r##"fo:border="1pt solid #ff0000" fo:padding="0.1cm""##, false),
    ] {
        let auto = format!(r#"<style:style style:name="T1" style:family="text"><style:text-properties {p}/></style:style>"#);
        let docx = to_docx(&odt("", &auto, r#"<text:p>uno <text:span text:style-name="T1">dos</text:span></text:p>"#, "")).unwrap();
        // It is said where it is lost: not on opening it.
        assert!(docx.warnings.is_empty(), "{:?}", docx.warnings);
        assert_eq!(looks::uneven_in_docx(&docx.bytes), lost, "{p}");
        assert_eq!(to_rtf(&docx.bytes, &mut |_, _| None).unwrap().warnings, if lost { vec![looks::SOME_SIDES.to_string()] } else { vec![] }, "{p}");
        let mut e = Editor::new(docx.bytes.clone()).unwrap();
        e.format_value((e.start(), e.final_()), &[CharFormat::Clear]).unwrap();
        assert!(!looks::uneven_in_docx(&e.bytes().unwrap()), "{p}");
        let x = part(&from_docx(&docx.bytes).unwrap().bytes, "content.xml");
        assert!(x.contains(r##"border-bottom="1pt solid #ff0000""##) || !lost, "{x}");
        assert!(x.matches("solid #").count() == 1 || !lost, "{x}");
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

/// Word has nothing that adds to each line: it is as much of the letters of the style as it comes to, and not of
/// letters of a size of its own.
#[test]
fn what_is_added_between_lines_depends_on_the_letters() {
    let line = |styles: &str, own: &str| {
        let auto = format!(r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Big"><style:paragraph-properties style:line-spacing="10pt"/>{own}</style:style>"#);
        let x = part(&to_docx(&odt(styles, &auto, r#"<text:p text:style-name="P1">uno</text:p>"#, "")).unwrap().bytes, "word/document.xml");
        let i = x.find("w:line=\"").unwrap() + 8;
        x[i..i + x[i..].find('"').unwrap()].parse::<f32>().unwrap() / 240.
    };
    let big = r#"<style:style style:name="Big" style:family="paragraph"><style:text-properties fo:font-size="20pt"/></style:style>"#;
    let near = |a: f32, size: f32| assert!((a - (1. + 10. / (size * 1.15))).abs() < 0.01, "{a} {size}");
    near(line(big, ""), 20.);
    near(line(big, r#"<style:text-properties fo:font-size="10pt"/>"#), 10.);
    near(line(big, r#"<style:text-properties fo:font-size="50%"/>"#), 10.);
    // In the style itself.
    let of = r#"<style:style style:name="Big" style:family="paragraph"><style:paragraph-properties style:line-spacing="10pt"/><style:text-properties fo:font-size="30pt"/></style:style>"#;
    let x = part(&to_docx(&odt(of, "", r#"<text:p text:style-name="Big">uno</text:p>"#, "")).unwrap().bytes, "word/styles.xml");
    let i = x.find("w:lineRule=\"auto\"").and_then(|i| x[..i].rfind("w:line=\"")).unwrap() + 8;
    near(x[i..i + x[i..].find('"').unwrap()].parse::<f32>().unwrap() / 240., 30.);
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
/// A broken file can have names that no attribute has: they are not written.
#[test]
fn pages_do_not_keep_broken_attributes() {
    let mut q = ooxml::Package::from_bytes(two_pages()).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
    let bad = s.replacen("style:rel-width=\"60%\"", "style:-idth=\"1\" style:a:b=\"2\" style:rel-width=\"60%\"", 1).replacen("style:layout-grid-mode=", "draw:fill=\"solid\" draw:fill-:olor=\"3\" style:layout-grid-mode=", 1);
    assert!(s.len() + 60 < bad.len());
    q.set("styles.xml", bad.into_bytes());
    let docx = to_docx(&q.write().unwrap()).unwrap().bytes;
    let b = from_docx(&docx).unwrap().bytes;
    well_formed(&b);
    let s = part(&b, "styles.xml");
    assert!(s.contains("style:rel-width=\"60%\"") && !s.contains("style:-idth") && !s.contains("style:a:b") && !s.contains("fill-:olor"), "{s}");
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

/// Two cells of Word share the line between them. An ODT where each one has its own says so by not
/// saying anything, and stays like that.
#[test]
fn cells_share_their_lines_as_in_word() {
    let table = |props: &str| {
        let auto = format!("<style:style style:name=\"T\" style:family=\"table\"><style:table-properties style:width=\"10cm\"{props}/></style:style>");
        let body = r#"<table:table table:style-name="T"><table:table-column/><table:table-row><table:table-cell><text:p>a</text:p></table:table-cell></table:table-row></table:table><text:p/>"#;
        part(&from_docx(&to_docx(&odt("", &auto, body, "")).unwrap().bytes).unwrap().bytes, "content.xml")
    };
    for (said, then) in [("", "separating"), (" table:border-model=\"separating\"", "separating"), (" table:border-model=\"collapsing\"", "collapsing")] {
        assert!(table(said).contains(&format!("table:border-model=\"{then}\"")), "{said}");
    }
    let mut e = Editor::new(to_docx(&odt("", "", "<text:p/>", "")).unwrap().bytes).unwrap();
    let s = e.start();
    e.insert_table((s, s), 2, 2).unwrap();
    assert!(part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml").contains("table:border-model=\"collapsing\""));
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
    assert!(x.contains("<wp:positionH relativeFrom=\"rightMargin\"><wp:posOffset>180000<"), "{x}");
}

#[test]
fn fields_that_word_does_not_have_are_still_fields() {
    let format = r#"<number:date-style style:name="N9"><number:day number:style="long"/><number:text>/</number:text><number:month number:style="long"/></number:date-style>"#;
    for f in [
        r#"<text:date style:data-style-name="N9" text:date-value="2026-12-23T10:00:00" text:date-adjust="PT168H00M00S">30/12</text:date>"#,
        r#"<text:date style:data-style-name="N9" text:date-value="2026-12-23T10:00:00" text:fixed="true">23/12</text:date>"#,
        r#"<text:page-number text:select-page="next" text:page-adjust="1" style:num-format="1">2</text:page-number>"#,
        r#"<text:page-count style:num-format="I">III</text:page-count>"#,
        r#"<text:author-name text:fixed="true">Pepe</text:author-name>"#,
        r#"<text:sender-company></text:sender-company>"#,
        r#"<text:sender-company text:fixed="true">Una &quot;casa&quot; &amp; \otra</text:sender-company>"#,
        r#"<text:file-name text:display="name">carta</text:file-name>"#,
        r#"<text:chapter text:display="number-and-name" text:outline-level="1">1 Uno</text:chapter>"#,
        r#"<text:text-input text:description="pregunta">escrito</text:text-input>"#,
        r#"<text:drop-down text:name="Lista"><text:label text:value="uno"/><text:label text:current-selected="true" text:value="dos"/>dos</text:drop-down>"#,
        r#"<text:variable-set text:name="v" text:formula="ooow:3*4" office:value-type="float" office:value="12">12</text:variable-set>"#,
        r#"<text:variable-get text:name="v">12</text:variable-get>"#,
        r#"<text:hidden-text text:condition="ooow:1" text:string-value="oculto"></text:hidden-text>"#,
    ] {
        let x = odt_with(format, &format!("<text:p>a{f}b</text:p>"));
        let name = &f[1..f.find([' ', '>']).unwrap()];
        let got = x.split(&format!("<{name}")).nth(1).unwrap_or_else(|| panic!("{f}: {x}"));
        let got = got.split(&format!("</{name}>")).next().unwrap();
        let (attrs, inside) = f[1 + name.len()..].split_once('>').unwrap();
        for a in attrs.split("\" ").map(|a| a.trim().trim_end_matches('"')).filter(|a| !a.is_empty() && !a.starts_with("style:data")) {
            assert!(got.contains(a), "{a}: {got}");
        }
        assert_eq!(got.split_once('>').unwrap().1, inside.trim_end_matches(&format!("</{name}>")), "{f}");
        assert_eq!(got.contains("style:data-style-name="), f.contains("data-style-name"), "{got}");
        assert_eq!(x.contains(r#"<text:variable-decl office:value-type="float" text:name="v"/>"#), f.contains("variable-set"), "{x}");
    }
}

#[test]
fn a_field_of_another_that_says_what_is_not_known_is_only_its_text() {
    for i in [r#" ADDIN RustyOffice.OdfField "office:scripts" "text:name=a" "#, " ADDIN RustyOffice.OdfField ", r#" ADDIN Other.OdfField "text:script" "#] {
        assert!(odf_fields::OdfField::from_word(i).is_none(), "{i}");
    }
    let f = odf_fields::OdfField::from_word(r#" ADDIN RustyOffice.OdfField "text:script" "xlink:href=http://x" "text:name=a" "text:name=b" "#).unwrap();
    assert_eq!(f.attrs, [("text:name", "a".to_string())]);
}

/// What an ODT is after somebody changes it: what they do always holds.
fn edited(b: &[u8], change: impl FnOnce(&mut Editor)) -> String {
    let mut e = Editor::new(to_docx(b).unwrap().bytes).unwrap();
    change(&mut e);
    let b = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    part(&b, "content.xml") + &part(&b, "styles.xml")
}
fn one_paragraph(e: &Editor) -> document::edit::Selection {
    let p = e.start().p;
    (e.start(), document::edit::TextPos { p, i: e.len(p) })
}

#[test]
fn letters_without_format_have_none() {
    let auto = r##"<style:style style:name="T1" style:family="text"><style:text-properties style:text-rotation-angle="90" style:text-blinking="true" loext:shadow="#808080 0.1cm 0.1cm" fo:font-weight="300" style:text-emphasize="disc below"/></style:style>"##;
    let b = odt("", auto, r#"<text:p>uno <text:span text:style-name="T1">dos</text:span></text:p>"#, "");
    let has = |x: &str| ["text-rotation-angle=\"90", "text-blinking=\"true", "loext:shadow=\"#", "font-weight=\"300", "disc below"].map(|k| x.contains(k));
    assert_eq!(has(&edited(&b, |_| {})), [true; 5]);
    let x = edited(&b, |e| { let _ = e.format_value(one_paragraph(e), &[CharFormat::Clear]).unwrap(); });
    assert_eq!(has(&x), [false; 5], "{x}");
}
#[test]
fn a_paragraph_with_another_style_or_another_border_has_those() {
    use document::edit::ParaFormat;
    let auto = r##"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Uno"><style:paragraph-properties fo:border="2pt dash-dot #112233" fo:padding="0.33cm" fo:text-align="justify" fo:text-align-last="center"/></style:style>"##;
    let styles = r#"<style:style style:name="Uno" style:family="paragraph"><style:paragraph-properties loext:word-spacing="120%" loext:word-spacing-minimum="80%"/></style:style><style:style style:name="Dos" style:family="paragraph"/>"#;
    let b = odt(styles, auto, r#"<text:p text:style-name="P1">uno</text:p>"#, "");
    let x = edited(&b, |_| {});
    assert!(x.contains("2pt dash-dot #112233") && x.contains(r#"fo:text-align-last="center""#), "{x}");
    let x = edited(&b, |e| {
        let id = e.style_names().into_iter().find(|s| s.name == "Dos").unwrap().id;
        e.paragraphs_with(one_paragraph(e), &ParaFormat::Style(id)).unwrap();
        e.paragraphs_with(one_paragraph(e), &ParaFormat::Align(document::Align::Right)).unwrap();
    });
    assert!(x.contains(r#"style:parent-style-name="Dos""#) && !x.contains(r#"style:parent-style-name="Uno""#) && x.contains(r#"fo:text-align="end""#) && !x.contains("text-align-last=\"center"), "{x}");
    let x = edited(&b, |e| {
        let c = document::edit::ParaChange { borders: Some(Default::default()), ..Default::default() };
        e.paragraphs_with(one_paragraph(e), &ParaFormat::Change(Box::new(c))).unwrap();
    });
    assert!(!x.contains("dash-dot") && !x.contains("#112233"), "{x}");
}
#[test]
fn a_picture_that_is_resized_or_moved_is_as_it_is_left() {
    let image = r#"<draw:image xlink:href="Pictures/a.png" xlink:type="simple"/>"#;
    let auto = r#"<style:style style:name="fr1" style:family="graphic"><style:graphic-properties style:wrap="dynamic" style:horizontal-pos="outside" style:horizontal-rel="page" style:vertical-pos="middle" style:vertical-rel="paragraph"/></style:style>"#;
    let b = odt("", auto, &format!(r#"<text:p>uno<draw:frame draw:style-name="fr1" text:anchor-type="paragraph" svg:width="4cm" style:rel-width="50%" svg:height="2cm">{image}</draw:frame></text:p>"#), "");
    let id = |e: &Editor| {
        let p = e.start().p;
        (0..e.len(p)).find_map(|i| e.object_at(document::edit::TextPos { p, i })).unwrap()
    };
    let x = edited(&b, |_| {});
    assert!(x.contains(r#"style:rel-width="50%""#) && x.contains(r#"style:horizontal-pos="outside""#), "{}", x.split("family=\"graphic").nth(1).unwrap());
    let x = edited(&b, |e| { let _ = e.object_size((e.start(), e.start()), id(e), 200., 90.).unwrap(); });
    assert!(!x.contains(r#"style:rel-width="50%""#) && x.contains(r#"svg:width="200pt""#) && x.contains(r#"svg:height="90pt""#), "{x}");
    let x = edited(&b, |e| { let _ = e.move_object((e.start(), e.start()), id(e), 33., e.start().p, 44.).unwrap(); });
    assert!(!x.contains(r#"style:horizontal-pos="outside""#) && !x.contains(r#"style:vertical-pos="middle""#) && x.contains(r#"svg:x="33pt""#), "{x}");
}
#[test]
fn a_cell_with_other_borders_or_another_long_text_has_those() {
    use document::edit::{CellLine, LineKind, Sides};
    let long = "palabra ".repeat(80);
    let auto = r##"<style:style style:name="C" style:family="table-cell"><style:table-cell-properties fo:border="2pt dash-dot #112233"/></style:style>"##;
    let b = odt("", auto, &format!(r#"<table:table><table:table-column/><table:table-row><table:table-cell table:style-name="C" office:value-type="float" office:value="1234.567"><text:p>{}</text:p></table:table-cell></table:table-row></table:table><text:p/>"#, long.trim_end()), "");
    assert!(edited(&b, |_| {}).contains("2pt dash-dot #112233"));
    let x = edited(&b, |e| { let _ = e.write((e.start(), e.start()), "9", &[]).unwrap(); });
    assert!(!x.contains("1234.567") && x.contains("9palabra"), "{x}");
    let sides = Sides { top: true, bottom: true, left: true, right: true, ..Default::default() };
    let x = edited(&b, |e| { let _ = e.cell_borders((e.start(), e.start()), sides, Some(CellLine { kind: LineKind::Single, width: 1., color: 0x00AA00 })).unwrap(); });
    assert!(!x.contains("dash-dot") && x.to_ascii_lowercase().contains("1pt solid #00aa00"), "{x}");
}
#[test]
fn a_page_gets_the_header_and_the_columns_that_are_put() {
    use document::edit::{ColumnLayout, HeaderText};
    let b = two_pages();
    let x = edited(&b, |e| {
        let end = e.final_();
        e.set_header_text((end, end), false, &HeaderText { zones: ["Nueva".into(), String::new(), String::new()], more: false }).unwrap();
    });
    assert!(x.contains("Nueva") && x.matches("<style:header>").count() == 2, "{x}");
    let x = edited(&b, |e| { let _ = e.set_column_layout((e.start(), e.start()), &ColumnLayout { count: 3, gap: 12., line: false, widths: vec![] }).unwrap(); });
    assert!(x.contains(r#"fo:column-count="3""#), "{x}");
}
#[test]
fn a_page_layout_that_is_too_long_is_not_copied() {
    let long: String = (0..3000).map(|i| format!(" fo:a{i}=\"{}\"", "9".repeat(1000))).collect();
    let e = super::dom::read(format!(r#"<style:page-layout xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"><style:page-layout-properties{long}/></style:page-layout>"#).as_bytes()).unwrap();
    assert!(page_layout::Layout::read(&e).is_none());
    let many = "<style:page-layout-properties/>".repeat(9999);
    let e = super::dom::read(format!(r#"<style:page-layout xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0">{many}</style:page-layout>"#).as_bytes()).unwrap();
    assert!(page_layout::Layout::read(&e).is_none());
}

#[test]
fn what_nobody_sees_is_only_in_an_odt() {
    let hidden = |t: &str, is: bool| format!("<text:hidden-text text:condition=\"ooow:x eq 1\" text:string-value=\"{t}\" text:is-hidden=\"{is}\">{}</text:hidden-text>", if is { "" } else { t });
    let f = |x: &str| format!("<text:p>a<text:sender-phone-work>{x}</text:sender-phone-work>b<text:sender-email text:fixed=\"true\">fijo@a</text:sender-email>{}{}</text:p>", hidden(&format!("oculto{}", &x[6..]), true), hidden("a la vista", false));
    let master = format!(r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"><style:header>{}</style:header></style:master-page>"#, f("600333444"));
    let b = odt("", "", &format!("{}<text:p><text:note text:note-class=\"footnote\"><text:note-citation>1</text:note-citation><text:note-body>{}</text:note-body></text:note></text:p>", f("600111222"), f("600555666")), &master);
    let has = |b: &[u8]| {
        let all: String = testdir::package::parts(b).unwrap().iter().map(|p| String::from_utf8_lossy(&p.1).into_owned()).collect();
        assert!(["fijo@a", "a la vista", "x eq 1"].iter().all(|x| all.contains(x)));
        // A text that is not hidden is both seen and in its field. An inserted document comes without its header.
        let seen = all.matches("a la vista").count();
        assert!(seen == 6 || seen == 4, "{seen}");
        ["600111222", "600333444", "600555666"].map(|n| {
            assert_eq!(all.contains(&format!("oculto{}", &n[6..])), all.contains(n), "{n}");
            all.contains(n)
        })
    };
    let held = to_docx(&b).unwrap().bytes;
    assert_eq!(has(&from_docx(&held).unwrap().bytes), [true; 3]);
    let mut e = Editor::new(held.clone()).unwrap();
    assert_eq!(has(&from_docx(&e.held_bytes().unwrap()).unwrap().bytes), [true; 3]);
    // To others: as it was, changed, inside another file and brought to a DOCX.
    assert_eq!(has(&document::edit::for_word(held.clone()).unwrap().0), [false; 3]);
    assert_eq!(has(&e.bytes().unwrap()), [false; 3]);
    assert_eq!(has(&to_docx_for_others(&b).unwrap().bytes), [false; 3]);
    let mut to = Editor::blank();
    let patch = document::compare::run(to.snapshot(), ooxml::Package::from_bytes(held).unwrap(), document::compare::Task::Insert).unwrap();
    let at = (to.start(), to.start());
    to.insert_document(at, patch).unwrap();
    let b = to.held_bytes().unwrap();
    assert_eq!(has(&b), [false; 3]);
    // They are still fields.
    let b = from_docx(&b).unwrap().bytes;
    assert!(part(&b, "content.xml").contains("<text:sender-phone-work></text:sender-phone-work>"));
}
#[test]
fn a_list_with_many_options_keeps_them() {
    let options: String = (0..150).map(|i| format!("<text:label text:value=\"opción {i}\"/>")).collect();
    let x = odt_with("", &format!("<text:p><text:drop-down text:name=\"L\">{options}opción 3</text:drop-down></text:p>"));
    assert_eq!(x.matches("<text:label ").count(), 150);
}

/// What is read when pointing at a link and its window are also of Word.
#[test]
fn links_keep_their_tip_and_their_window() {
    let to = |m: &str| format!("xlink:type=\"simple\" xlink:href=\"https://example.org/\"{m}");
    let own = to(" office:target-frame-name=\"_blank\" xlink:show=\"new\" office:title=\"One &amp; &quot;two&quot;\"");
    let body = format!("<text:p><text:a {own}>a</text:a><text:a xlink:type=\"simple\" xlink:href=\"#Mark\" office:title=\"There\">b</text:a><text:a {}>c</text:a></text:p>", to(""));
    let docx = to_docx(&odt("", "", &body, "")).unwrap().bytes;
    let d = part(&docx, "word/document.xml");
    for t in [" w:tgtFrame=\"_blank\" w:tooltip=\"One &amp; &quot;two&quot;\">", "<w:hyperlink w:anchor=\"Mark\" w:tooltip=\"There\">"] {
        assert_eq!(d.matches(t).count(), 1, "{t} {d}");
    }
    let o = part(&from_docx(&docx).unwrap().bytes, "content.xml");
    for t in [format!("<text:a {own}"), "xlink:href=\"#Mark\" office:title=\"There\"".into()] {
        assert!(o.contains(&t), "{t} {o}");
    }
    assert_eq!((o.matches("office:title").count(), o.matches("target-frame").count()), (2, 1));
}

#[test]
fn a_list_style_keeps_its_name() {
    let list = r#"<text:list-style style:name="Numbering_20_123" style:display-name="Numbering 123"><text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."/></text:list-style>"#;
    let mut b = odt(list, "", r#"<text:list text:style-name="Numbering_20_123"><text:list-item><text:p>one</text:p></text:list-item></text:list>"#, "");
    for _ in 0..2 {
        b = from_docx(&to_docx(&b).unwrap().bytes).unwrap().bytes;
        let (styles, content) = (part(&b, "styles.xml"), part(&b, "content.xml"));
        assert!(styles.contains(r#"<text:list-style style:name="Numbering_20_123" style:display-name="Numbering 123">"#), "{styles}");
        assert!(content.contains("\"Numbering_20_123\""), "{content}");
    }
}

/// One that keeps the name that we gave to it, and another without a name, whose number is that one.
#[test]
fn two_lists_never_share_a_name() {
    let list = |n: &str, format: &str| format!(r#"<text:list-style style:name="{n}"><text:list-level-style-number text:level="1" style:num-format="{format}" style:num-suffix="."/></text:list-style>"#);
    let item = |n: &str, t: &str| format!(r#"<text:list text:style-name="{n}"><text:list-item><text:p>{t}</text:p></text:list-item></text:list>"#);
    let b = odt(&(list("Lista2", "1") + &list("Other", "a")), "", &(item("Lista2", "one") + &item("Other", "two")), "");
    let mut z = ooxml::Package::from_bytes(to_docx(&b).unwrap().bytes).unwrap();
    let numbering = String::from_utf8(z.part("word/numbering.xml").unwrap()).unwrap();
    assert!(numbering.contains(r#"<w:name w:val="Other"/>"#), "{numbering}");
    z.set("word/numbering.xml", numbering.replace(r#"<w:name w:val="Other"/>"#, "").into_bytes());
    let b = from_docx(&z.write().unwrap()).unwrap().bytes;
    let styles = part(&b, "styles.xml");
    let names: Vec<&str> = styles.split("<text:list-style style:name=\"").skip(1).map(|x| x.split('"').next().unwrap()).collect();
    assert!(names.contains(&"Lista2"), "{names:?}");
    assert_eq!(names.iter().collect::<std::collections::HashSet<_>>().len(), names.len(), "{names:?}");
}

#[test]
fn the_marks_of_the_references_are_not_bookmarks() {
    let body = r#"<text:p><text:reference-mark-start text:name="here"/>words<text:reference-mark-end text:name="here"/><text:reference-mark text:name="point"/><text:bookmark text:name="other"/><text:reference-ref text:reference-format="text" text:ref-name="here">words</text:reference-ref><text:bookmark-ref text:reference-format="page" text:ref-name="other">1</text:bookmark-ref></text:p>"#;
    let mut b = odt("", "", body, "");
    for _ in 0..2 {
        b = from_docx(&to_docx(&b).unwrap().bytes).unwrap().bytes;
        let x = part(&b, "content.xml");
        for t in [r#"<text:reference-mark-start text:name="here"/>"#, r#"<text:reference-mark-end text:name="here"/>"#, r#"<text:reference-mark text:name="point"/>"#, r#"<text:bookmark text:name="other"/>"#, r#"<text:reference-ref text:reference-format="text" text:ref-name="here">"#, r#"<text:bookmark-ref text:reference-format="page" text:ref-name="other">"#] {
            assert!(x.contains(t), "{t}: {x}");
        }
    }
}

/// A line break is as tall as its letters: with none, the lines of small letters were as far apart as those of the
/// document.
#[test]
fn a_line_break_has_its_letters() {
    let auto = r#"<style:style style:name="P1" style:family="paragraph"><style:text-properties fo:font-size="8pt"/></style:style><style:style style:name="T1" style:family="text"><style:text-properties fo:font-size="6pt"/></style:style>"#;
    let docx = to_docx(&odt("", auto, r#"<text:p text:style-name="P1">uno<text:line-break/><text:span text:style-name="T1">dos<text:line-break/>tres</text:span></text:p>"#, "")).unwrap().bytes;
    let x = part(&docx, "word/document.xml");
    let sizes = |x: &str| x.split("<w:br/>").map(|t| t.rsplit("<w:sz w:val=\"").next().unwrap().split('"').next().unwrap().to_string()).take(2).collect::<Vec<_>>();
    assert_eq!(sizes(&x), ["16", "12"], "{x}");
    // And in the ODT saved, where the paragraph has another size: in a span like that of the text before it.
    let c = part(&from_docx(&docx).unwrap().bytes, "content.xml");
    let style = |t: &str| c.split(&format!(">{t}<")).next().unwrap().rsplit("text:style-name=\"").next().unwrap().split('"').next().unwrap().to_string();
    for t in ["uno", "dos"] {
        assert!(c.contains(&format!(">{t}</text:span><text:span text:style-name=\"{}\"><text:line-break/>", style(t))), "{c}");
    }
    assert_eq!(sizes(&part(&to_docx(&from_docx(&docx).unwrap().bytes).unwrap().bytes, "word/document.xml")), ["16", "12"]);
}

/// In RustyWriter it is exactly what the file says, however tall the letters, and it is saved again also when the
/// rest of the paragraph is changed.
#[test]
fn what_is_added_between_lines_is_exact() {
    let auto = r#"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties style:line-spacing="0.3cm"/></style:style>"#;
    let docx = to_docx(&odt("", auto, r#"<text:p text:style-name="P1">uno</text:p>"#, "")).unwrap().bytes;
    let mut e = document::edit::Editor::new(docx).unwrap();
    let p = e.start().p;
    let document::LineRule::Added(v) = e.paragraph(p).unwrap().prop.line_spacing else { panic!("{:?}", e.paragraph(p).unwrap().prop.line_spacing) };
    assert!((v - 8.5).abs() < 0.05, "{v}");
    let change = |e: &mut document::edit::Editor, d: document::edit::ParaChange| {
        let at = e.start();
        e.paragraph_format((at, at), &d, None).unwrap();
        part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml")
    };
    let x = change(&mut e, document::edit::ParaChange { before: Some(12.), ..Default::default() });
    assert!(x.contains("style:line-spacing=\"") && x.contains("fo:margin-top=\"12pt\""), "{x}");
    let x = change(&mut e, document::edit::ParaChange { line_spacing: Some(document::LineRule::Added(20.)), ..Default::default() });
    assert!(x.contains("style:line-spacing=\"20pt\""), "{x}");
    let x = change(&mut e, document::edit::ParaChange { line_spacing: Some(document::LineRule::Multiple(2.)), ..Default::default() });
    assert!(!x.contains("style:line-spacing") && x.contains("fo:line-height=\"200%\""), "{x}");
}

/// How much the spaces of a justified paragraph change, set or taken away here, is in the ODT once.
#[test]
fn the_spaces_between_words_that_are_chosen() {
    use document::edit::{ParaChange, ParaFormat};
    let auto = r#"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties fo:text-align="justify" loext:word-spacing="110%" loext:word-spacing-minimum="80%" loext:word-spacing-maximum="150%"/></style:style>"#;
    let b = odt("", auto, r#"<text:p text:style-name="P1">uno dos</text:p>"#, "");
    let set = |v| move |e: &mut Editor| {
        let c = ParaChange { word_spaces: Some(v), ..Default::default() };
        e.paragraphs_with((e.start(), e.start()), &ParaFormat::Change(Box::new(c))).unwrap();
    };
    let read = document::Document::from_package(&mut ooxml::Package::from_bytes(to_docx(&b).unwrap().bytes).unwrap()).unwrap();
    let mut seen = vec![];
    document::all_paragraphs(&read, &mut |p| seen.push(p.prop.word_spaces));
    assert_eq!(seen[0], Some(document::WordSpaces { min: 80, wanted: 110, max: 150 }));
    let x = edited(&b, set(Some(document::WordSpaces { min: 60, wanted: 90, max: 0 })));
    assert!(x.contains(r#"word-spacing-minimum="60%""#) && x.contains(r#"word-spacing="90%""#) && x.matches("word-spacing=").count() == 1 && !x.contains("150%"), "{x}");
    let x = edited(&b, set(None));
    assert!(!x.contains("110%") && !x.contains("80%"), "{x}");
}

/// A table that recognizes numbers, and one recognized in it, with the format of its cell.
#[test]
fn numbers_recognized_in_a_table() {
    let mut e = Editor::blank();
    let s = e.insert_table((e.start(), e.start()), 1, 2).unwrap();
    e.recognize_numbers(s, true).unwrap();
    e.write(s, "1234.50 €", &[CharFormat::Language("en-US".into())]).unwrap();
    e.recognize_number(s, s.1.p).unwrap();
    let b = from_docx(&e.bytes().unwrap()).unwrap().bytes;
    well_formed(&b);
    let x = part(&b, "content.xml");
    assert!(x.contains(r#"ro:numbers="true""#) && x.contains(r#"office:value="1234.5""#) && x.contains("number:currency-style") && x.contains("1234.50 €"), "{x}");
    let again = Editor::new(to_docx(&b).unwrap().bytes).unwrap();
    let mut first = None;
    document::all_paragraphs(&again.doc, &mut |p| if again.in_cell(p.id) && first.is_none() { first = Some((p.id, p.prop.align)) });
    let (p, align) = first.unwrap();
    assert_eq!((again.recognizes_numbers(p), align), (Some(true), document::Align::Right));
}

#[test]
fn notes_turned_into_the_other_kind() {
    let mut e = Editor::blank();
    let s = e.start();
    e.write((s, s), "uno dos tres", &[]).unwrap();
    let p = e.start().p;
    for (i, t, end) in [(12, "al final", true), (7, "segunda", false), (3, "primera", false)] {
        let at = document::edit::TextPos { p, i };
        let s = e.insert_note((at, at), end).unwrap();
        e.write(s, t, &[]).unwrap();
    }
    for (to_end, notes) in [(true, 2), (false, 3)] {
        let s = (e.start(), e.start());
        assert_eq!(e.convert_notes(s, to_end, None).unwrap().done, notes);
        let odt = from_docx(&e.bytes().unwrap()).unwrap().bytes;
        well_formed(&odt);
        let x = part(&odt, "content.xml");
        let class = |c: &str| x.matches(&format!("text:note-class=\"{c}\"")).count();
        assert_eq!([class("endnote"), class("footnote")], if to_end { [3, 0] } else { [0, 3] });
        let at: Vec<usize> = ["primera", "segunda", "al final"].iter().map(|t| x.find(t).unwrap()).collect();
        assert!(at.is_sorted());
        // And read again.
        let back = Editor::new(to_docx(&odt).unwrap().bytes).unwrap();
        assert_eq!(back.doc.notes.iter().filter(|n| n.final_ == to_end).count(), 3);
    }
}
