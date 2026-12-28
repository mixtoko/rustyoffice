//! The last line of a justified paragraph and what letters have beyond their font, from one format to another.
use super::tests::{odt, well_formed};
use super::*;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
fn aligned(properties: &str) -> Vec<u8> {
    let auto = format!(r#"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties {properties}/></style:style>"#);
    odt("", &auto, r#"<text:p text:style-name="P1">uno dos tres</text:p>"#, "")
}

#[test]
fn the_last_line_goes_from_one_format_to_another() {
    for (last, word, rtf) in [("justify", "<w:jc w:val=\"distribute\"", "\\qd"), ("center", "<w:jc w:val=\"both\" ro:last=\"center\"", "\\qj"), ("start", "<w:jc w:val=\"both\"/>", "\\qj")] {
        let b = aligned(&format!(r#"fo:text-align="justify" fo:text-align-last="{last}""#));
        let docx = to_docx(&b).unwrap().bytes;
        well_formed(&docx);
        let x = part(&docx, "word/document.xml");
        assert!(x.contains(word), "{last}: {x}");
        let x = part(&from_docx(&docx).unwrap().bytes, "content.xml");
        assert!(x.contains(r#"fo:text-align="justify""#), "{x}");
        assert_eq!(x.contains(&format!(r#"fo:text-align-last="{last}""#)), last != "start", "{last}: {x}");
        let r = String::from_utf8(to_rtf(&docx, &mut |_, _| None).unwrap().bytes).unwrap();
        assert!(r.contains(rtf), "{r}");
    }
}

#[test]
fn a_paragraph_says_it_when_its_style_spreads_the_last_line() {
    let styles = r#"<style:style style:name="S" style:family="paragraph"><style:paragraph-properties fo:text-align="justify" fo:text-align-last="justify"/></style:style>"#;
    let auto = r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="S"><style:paragraph-properties fo:text-align="justify" fo:text-align-last="start"/></style:style>"#;
    let docx = to_docx(&odt(styles, auto, r#"<text:p text:style-name="P1">uno dos</text:p>"#, "")).unwrap().bytes;
    let b = from_docx(&docx).unwrap().bytes;
    assert!(part(&b, "styles.xml").contains(r#"fo:text-align-last="justify""#));
    let x = part(&b, "content.xml");
    assert!(x.contains(r#"fo:text-align-last="start""#), "{x}");
}

fn letters(auto: &str, body: &str) -> Vec<u8> {
    odt("", auto, body, "")
}
fn t(name: &str, properties: &str) -> String {
    format!(r#"<style:style style:name="{name}" style:family="text"><style:text-properties {properties}/></style:style>"#)
}

#[test]
fn what_the_font_is_asked_for_goes_with_its_name_in_odt() {
    let faces = r#"fo:font-family="Carlito:onum&amp;smcp&amp;ss02""#;
    let b = letters(&t("T1", faces), r#"<text:p>uno <text:span text:style-name="T1">12</text:span></text:p>"#);
    let docx = to_docx(&b).unwrap().bytes;
    well_formed(&docx);
    let x = part(&docx, "word/document.xml");
    for s in ["w:ascii=\"Carlito\"", "w14:val=\"oldStyle\"", "<w14:styleSet w14:id=\"2\"/>", "w:val=\"!onum&amp;smcp&amp;ss02\""] {
        assert!(x.contains(s), "{s}: {x}");
    }
    let x = part(&from_docx(&docx).unwrap().bytes, "content.xml");
    assert!(x.contains(r#"style:font-name="Carlito:onum&amp;smcp&amp;ss02""#) && x.contains(r#"svg:font-family="#), "{x}");
    let r = String::from_utf8(to_rtf(&docx, &mut |_, _| None).unwrap().bytes).unwrap();
    assert!(r.contains("Carlito:onum&smcp&ss02{\\*\\falt Carlito};"), "{r}");
}

#[test]
fn features_and_fonts_from_different_places_make_one_name() {
    use document::edit::{CharFormat, Editor};
    use ooxml::font_features::Group;
    // The font is of the style and the features of the text, and the other way round.
    let styles = r#"<style:style style:name="S" style:family="paragraph"><style:text-properties fo:font-family="Caladea"/></style:style>"#;
    let docx = to_docx(&odt(styles, "", r#"<text:p text:style-name="S">uno</text:p>"#, "")).unwrap().bytes;
    let mut e = Editor::new(docx).unwrap();
    let all = (e.start(), e.final_());
    e.format_value(all, &[CharFormat::Features(Group::Widths, "tnum".into())]).unwrap();
    let x = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    assert!(x.contains(r#"style:font-name="Caladea:tnum""#), "{x}");
    e.format_value(all, &[CharFormat::Font("Carlito".into())]).unwrap();
    let x = part(&from_docx(&e.bytes().unwrap()).unwrap().bytes, "content.xml");
    assert!(x.contains(r#"style:font-name="Carlito:tnum""#), "{x}");
}

#[test]
fn transparent_and_turned_letters_from_one_format_to_another() {
    let auto = t("T1", r##"fo:color="#ff0000" loext:opacity="40%""##) + &t("T2", r#"style:text-rotation-angle="90" style:text-rotation-scale="fixed""#) + &t("T3", r#"style:text-rotation-angle="270" style:text-rotation-scale="line-height""#);
    let docx = to_docx(&letters(&auto, r#"<text:p><text:span text:style-name="T1">uno</text:span><text:span text:style-name="T2">dos</text:span><text:span text:style-name="T3">tres</text:span></text:p>"#)).unwrap().bytes;
    well_formed(&docx);
    let x = part(&docx, "word/document.xml");
    for s in ["<w14:srgbClr w14:val=\"FF0000\"><w14:alpha w14:val=\"60000\"/>", "<w:eastAsianLayout w:vert=\"1\" w:vertCompress=\"1\"/>", "<w:eastAsianLayout w:vert=\"1\" ro:turn=\"270\"/>"] {
        assert!(x.contains(s), "{s}: {x}");
    }
    let b = part(&from_docx(&docx).unwrap().bytes, "content.xml");
    for s in [r#"loext:opacity="40%""#, r#"style:text-rotation-angle="90" style:text-rotation-scale="fixed""#, r#"style:text-rotation-angle="270" style:text-rotation-scale="line-height""#] {
        assert!(b.contains(s), "{s}: {b}");
    }
    let r = String::from_utf8(to_rtf(&docx, &mut |_, _| None).unwrap().bytes).unwrap();
    assert!(r.contains("\\rofaint60") && r.contains("\\horzvert1") && r.contains("\\horzvert0\\roturn270"), "{r}");
}

/// LibreOffice does not draw them in a DOCX if their colour is automatic: they say the one of the text, as in Word.
#[test]
fn transparent_letters_without_a_colour_say_which_one_it_is() {
    const BLACK: &str = r#"<w:color w:val="000000" w:themeColor="text1"/>"#;
    let docx = to_docx(&letters(&t("T1", r#"loext:opacity="40%""#), r#"<text:p><text:span text:style-name="T1">uno</text:span></text:p>"#)).unwrap().bytes;
    well_formed(&docx);
    let x = part(&docx, "word/document.xml");
    assert!(x.contains(BLACK) && x.contains("<w14:alpha w14:val=\"60000\"/>"), "{x}");
    assert!(part(&from_docx(&docx).unwrap().bytes, "content.xml").contains(r#"loext:opacity="40%""#));
}

#[test]
fn the_grid_of_the_page_from_one_format_to_another() {
    let auto = r#"<style:style style:name="P1" style:family="paragraph" style:master-page-name="Grid"/><style:style style:name="P2" style:family="paragraph"><style:paragraph-properties style:snap-to-layout-grid="false"/></style:style>"#;
    let b = odt("", auto, r#"<text:p text:style-name="P1">uno</text:p><text:p text:style-name="P2">dos</text:p>"#, r#"<style:master-page style:name="Grid" style:page-layout-name="pm9"/>"#);
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
    let layout = r#"<style:page-layout style:name="pm9"><style:page-layout-properties fo:page-width="21cm" fo:page-height="29.7cm" fo:margin="2cm" style:layout-grid-mode="line" style:layout-grid-base-height="15pt" style:layout-grid-ruby-height="5pt"/></style:page-layout>"#;
    q.set("styles.xml", s.replacen("<style:page-layout ", &format!("{layout}<style:page-layout "), 1).into_bytes());
    let docx = to_docx(&q.write().unwrap()).unwrap().bytes;
    well_formed(&docx);
    let x = part(&docx, "word/document.xml");
    assert!(x.contains(r#"<w:docGrid w:type="lines" w:linePitch="400"/>"#) && x.contains(r#"<w:snapToGrid w:val="0"/>"#), "{x}");
    // As it was while it is the same, and new when it is another.
    let back = |docx: &[u8]| from_docx(docx).unwrap().bytes;
    assert!(part(&back(&docx), "styles.xml").contains(r#"style:layout-grid-ruby-height="5pt""#));
    assert!(part(&back(&docx), "content.xml").contains(r#"style:snap-to-layout-grid="false""#));
    let mut q = ooxml::Package::from_bytes(docx.clone()).unwrap();
    q.set("word/document.xml", x.replace("w:linePitch=\"400\"", "w:linePitch=\"500\"").into_bytes());
    let s = part(&back(&q.write().unwrap()), "styles.xml");
    assert!(s.contains(r#"style:layout-grid-base-height="25pt" style:layout-grid-ruby-height="0pt""#), "{s}");
    let r = String::from_utf8(to_rtf(&docx, &mut |_, _| None).unwrap().bytes).unwrap();
    assert!(r.contains("\\sectlinegrid400\\sectspecifyl") && r.contains("\\nosnaplinegrid"), "{r}");
}

#[test]
fn the_automatic_colour_of_libreoffice_is_seen() {
    let auto = t("T1", r#"style:use-window-font-color="true" loext:opacity="0%""#);
    let of = |more: &str, body: &str| part(&to_docx(&letters(&(auto.clone() + more), body)).unwrap().bytes, "word/document.xml");
    let body = r#"<text:p><text:span text:style-name="T1">uno</text:span></text:p>"#;
    assert!(!of("", body).contains("textFill"));
    let x = of(&t("T2", r##"fo:color="#ff0000" loext:opacity="40%""##), &body.replace("</text:p>", r#"<text:span text:style-name="T2">dos</text:span></text:p>"#));
    assert_eq!((x.matches("<w14:alpha w14:val=\"60000\"/>").count(), x.matches("w14:val=\"100000\"").count()), (1, 0), "{x}");
}

#[test]
fn the_grid_of_the_tables_from_one_format_to_another() {
    let word = "adjustLineHeightInTable";
    let grid = super::model::GRID_IN_TABLES;
    let mut q = ooxml::Package::from_bytes(to_docx(&odt("", "", "<text:p>uno</text:p>", "")).unwrap().bytes).unwrap();
    // An ODT that does not say it has it, as LibreOffice takes it.
    let s = String::from_utf8(q.part("word/settings.xml").unwrap()).unwrap();
    assert!(s.contains(&format!("<w:{word}/>")), "{s}");
    for on in [true, false] {
        let s = if on { s.clone() } else { s.replace(&format!("<w:{word}/>"), "") };
        q.set("word/settings.xml", s.into_bytes());
        let docx = q.write().unwrap();
        well_formed(&docx);
        let odt = from_docx(&docx).unwrap().bytes;
        let x = part(&odt, "settings.xml");
        assert!(x.matches(grid).count() == 1 && x.contains(&format!("config:name=\"{grid}\" config:type=\"boolean\">{on}<")), "{x}");
        assert_eq!(part(&to_docx(&odt).unwrap().bytes, "word/settings.xml").matches(word).count(), on as usize);
        let r = String::from_utf8(to_rtf(&docx, &mut |_, _| None).unwrap().bytes).unwrap();
        assert_eq!(r.contains("\\nolnhtadjtbl"), !on);
    }
}

#[test]
fn thai_paragraphs_and_what_rtf_does_not_have() {
    let docx = |s: &str| {
        let mut q = ooxml::Package::from_bytes(to_docx(&aligned(r#"fo:text-align="justify" fo:text-align-last="center""#)).unwrap().bytes).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap() + &String::from_utf8(q.part("word/styles.xml").unwrap()).unwrap();
        assert!(x.contains("ro:last=\"center\""), "{x}");
        for n in ["word/document.xml", "word/styles.xml"] {
            let x = String::from_utf8(q.part(n).unwrap()).unwrap();
            q.set(n, x.replace("<w:jc w:val=\"both\" ro:last=\"center\"/>", s).into_bytes());
        }
        q.write().unwrap()
    };
    let centred = to_rtf(&docx("<w:jc w:val=\"both\" ro:last=\"center\"/>"), &mut |_, _| None).unwrap();
    assert!(centred.warnings.iter().any(|w| w.contains("última línea centrada")), "{:?}", centred.warnings);
    let thai = docx("<w:jc w:val=\"thaiDistribute\"/>");
    let r = to_rtf(&thai, &mut |_, _| None).unwrap();
    assert!(r.warnings.is_empty() && String::from_utf8(r.bytes).unwrap().contains("\\qt"));
    let odt = from_docx(&thai).unwrap().bytes;
    let x = part(&odt, "content.xml") + &part(&odt, "styles.xml");
    assert!(x.contains("fo:text-align=\"justify\"") && !x.contains("text-align-last=\"justify\""), "{x}");
}

/// LibreOffice leaves beside a colour given by hand the one of the theme that its style has: what is seen is the first.
#[test]
fn a_colour_that_is_not_the_one_of_the_theme_beside_it() {
    let t = |name: &str, color: &str, of: &str| format!(r##"<style:style style:name="{name}" style:family="text"><style:text-properties fo:color="{color}"><loext:char-complex-color loext:theme-type="{of}" loext:color-type="theme"/></style:text-properties></style:style>"##);
    let auto = t("T1", "#ffffff", "dark1") + &t("T2", "#4472c4", "accent1");
    let docx = to_docx(&letters(&auto, r#"<text:p><text:span text:style-name="T1">uno</text:span><text:span text:style-name="T2">dos</text:span></text:p>"#)).unwrap().bytes;
    let x = part(&docx, "word/document.xml");
    let run = |n: &str| x[..x.find(n).unwrap()].rsplit("<w:r>").next().unwrap().to_string();
    assert!(run("uno").to_lowercase().contains("w:val=\"ffffff\"") && !run("uno").contains("themeColor"), "{x}");
    assert!(run("dos").contains("w:themeColor=\"accent1\""), "{x}");
}
