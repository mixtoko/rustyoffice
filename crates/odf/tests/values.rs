//! Values that are not usual but are right: they are the same after saving, or what the format says they
//! are after a conversion.
use odf::text::{from_docx, to_docx};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const ODF: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0""#;

fn docx(styles: &str, lists: &str, body: &str) -> Vec<u8> {
    let rels = |v: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{v}</Relationships>");
    let mut q = ooxml::Package::new(&[
        ("_rels/.rels", &rels(&format!("<Relationship Id=\"a\" Type=\"{R}/officeDocument\" Target=\"word/document.xml\"/>"))),
        ("word/_rels/document.xml.rels", &rels(&format!("<Relationship Id=\"s\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"n\" Type=\"{R}/numbering\" Target=\"numbering.xml\"/>"))),
        ("word/styles.xml", &format!("<w:styles {W}>{styles}</w:styles>")),
        ("word/numbering.xml", &format!("<w:numbering {W}>{lists}</w:numbering>")),
        ("word/document.xml", &format!("<w:document {W}><w:body>{body}</w:body></w:document>")),
    ]);
    q.write().unwrap()
}
fn odt(styles: &str, autos: &str, body: &str) -> Vec<u8> {
    let mut q = ooxml::Package::new(&[]);
    q.set("mimetype", b"application/vnd.oasis.opendocument.text".to_vec());
    q.set("content.xml", format!("<office:document-content {ODF} office:version=\"1.3\"><office:automatic-styles>{autos}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>").into_bytes());
    q.set("styles.xml", format!("<office:document-styles {ODF} office:version=\"1.3\"><office:styles>{styles}</office:styles></office:document-styles>").into_bytes());
    q.write().unwrap()
}
fn part(file: &[u8], name: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(file.to_vec()).unwrap().part(name).unwrap()).unwrap()
}
fn open(file: &[u8]) -> document::Document {
    document::Document::from_package(&mut ooxml::Package::from_bytes(file.to_vec()).unwrap()).unwrap()
}
fn paragraphs(d: &document::Document) -> Vec<document::Paragraph> {
    let mut v = vec![];
    document::all_paragraphs(d, &mut |p| v.push(p.clone()));
    v
}
/// The style that the paragraph with that text has in an ODT.
fn style_of(odt: &[u8], text: &str) -> String {
    let c = part(odt, "content.xml");
    let at = c.find(&format!(">{text}<")).unwrap_or_else(|| panic!("{text} in {c}"));
    let name = c[..at].rsplit("text:style-name=\"").next().unwrap().split('"').next().unwrap();
    c.split("<style:style ").find(|s| s.starts_with(&format!("style:name=\"{name}\""))).unwrap_or_default().to_string()
}
fn resaved(b: &[u8]) -> Vec<u8> {
    from_docx(&to_docx(b).unwrap().bytes).unwrap().bytes
}

/// Each time it is saved a paragraph with a border is where it was: what the border and its padding take
/// goes and comes back.
#[test]
fn saving_again_and_again_moves_no_paragraph() {
    let boxed = r##"<style:style style:name="Box" style:family="paragraph"><style:paragraph-properties fo:margin-left="2cm" fo:margin-right="1.5cm" fo:margin-top="0.6cm" fo:margin-bottom="0.4cm" fo:border="1.5pt solid #aa0000" fo:padding="0.2cm"/></style:style>"##;
    for own in [
        r##"fo:border="0.06pt solid #000000""##,
        r##"fo:border="0.06pt solid #000000" fo:padding="0.049cm""##,
        r##"fo:border="2pt double-thin #000000""##,
        r##"fo:border="1pt solid #000000" fo:padding="0.1mm""##,
        r##"fo:border-top="none" fo:padding-top="2mm""##,
        r##"fo:border-top="hidden""##,
        r##"fo:border-bottom="none" fo:margin-bottom="1cm""##,
        r##"fo:margin="0.5cm" fo:border-top="none""##,
    ] {
        let first = odt(boxed, &format!("<style:style style:name=\"P1\" style:family=\"paragraph\" style:parent-style-name=\"Box\"><style:paragraph-properties {own}/></style:style>"), "<text:p text:style-name=\"P1\">uno</text:p>");
        let place = |b: &[u8]| {
            let d = open(&to_docx(b).unwrap().bytes);
            let p = paragraphs(&d).remove(0).prop;
            [p.left, p.right, p.before, p.after].map(|v| (v * 10.).round() / 10.)
        };
        let mut now = first.clone();
        for _ in 0..4 {
            now = resaved(&now);
        }
        assert_eq!(place(&now), place(&first), "{own}\n{}", style_of(&now, "uno"));
    }
}

/// Of a paragraph whose space has changed, the new one is what is seen when it is opened again.
#[test]
fn a_space_that_changes_is_the_one_that_was_asked_for() {
    let boxed = r##"<style:style style:name="Box" style:family="paragraph"><style:paragraph-properties fo:margin-top="12pt" fo:border-bottom="1pt solid #aa0000" fo:border-top="none" fo:padding="8pt"/></style:style>"##;
    let auto = r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="Box"><style:paragraph-properties fo:margin-top="10pt"/></style:style>"#;
    let d = to_docx(&odt(boxed, auto, "<text:p text:style-name=\"P1\">uno</text:p>")).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(d.clone()).unwrap();
    let x = part(&d, "word/document.xml");
    assert!(x.contains("w:before=\"360\""), "{x}");
    q.set("word/document.xml", x.replace("w:before=\"360\"", "w:before=\"600\"").into_bytes());
    let back = to_docx(&from_docx(&q.write().unwrap()).unwrap().bytes).unwrap().bytes;
    assert_eq!(paragraphs(&open(&back))[0].prop.before, 30.);
}

/// What a style has and a paragraph or some words take away.
#[test]
fn nothing_said_over_a_style_is_nothing() {
    let styles = r##"<w:style w:type="paragraph" w:styleId="S"><w:name w:val="S"/><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="EEEEEE"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:position w:val="8"/><w:shd w:val="clear" w:color="auto" w:fill="DDDDDD"/></w:rPr></w:style>"##;
    let none = r#"<w:shd w:val="clear" w:color="auto" w:fill="auto"/>"#;
    let body = format!(r#"<w:p><w:pPr><w:pStyle w:val="S"/></w:pPr><w:r><w:t>as it is</w:t></w:r></w:p><w:p><w:pPr><w:pStyle w:val="S"/>{none}<w:outlineLvl w:val="9"/></w:pPr><w:r><w:rPr><w:position w:val="0"/>{none}</w:rPr><w:t>without</w:t></w:r></w:p>"#);
    let first = docx(styles, "", &body);
    let odt = from_docx(&first).unwrap().bytes;
    let c = part(&odt, "content.xml");
    assert!(c.contains("text:p ") && c.contains("text:h "), "{c}");
    for b in [&first, &to_docx(&odt).unwrap().bytes, &to_docx(&resaved(&odt)).unwrap().bytes] {
        let seen: Vec<_> = paragraphs(&open(b)).iter().map(|p| (p.prop.background, p.prop.outline, p.chunks[0].prop.background, p.chunks[0].prop.raise.round())).collect();
        assert_eq!(seen, [(Some(0xEEEEEE), Some(2), Some(0xDDDDDD), 4.), (None, None, None, 0.)]);
    }
}
#[test]
fn transparent_over_a_colour_is_kept_in_an_odt() {
    let styles = r##"<style:style style:name="S" style:family="paragraph"><style:paragraph-properties fo:background-color="#eeeeee" fo:padding="4pt"/><style:text-properties fo:background-color="#00ffff"/></style:style>"##;
    let autos = r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="S"><style:paragraph-properties fo:background-color="transparent"/></style:style><style:style style:name="T1" style:family="text"><style:text-properties fo:background-color="transparent"/></style:style>"#;
    let first = odt(styles, autos, r#"<text:p text:style-name="P1"><text:span text:style-name="T1">uno</text:span></text:p><text:p text:style-name="S">dos</text:p>"#);
    for b in [first.clone(), resaved(&first)] {
        let v = paragraphs(&open(&to_docx(&b).unwrap().bytes));
        assert_eq!((v[0].prop.background, v[0].chunks[0].prop.background), (None, None));
        assert!(v[0].prop.borders.iter().all(Option::is_none), "{:?}", v[0].prop.borders);
        assert_eq!((v[1].prop.background, v[1].chunks[0].prop.background), (Some(0xEEEEEE), Some(0xFFFF)));
    }
    assert_eq!(part(&resaved(&first), "content.xml").matches("fo:background-color=\"transparent\"").count(), 2);
}
/// Only a heading (`text:h`) has the level of its style.
#[test]
fn a_paragraph_with_the_style_of_a_heading_is_not_one() {
    let styles = r#"<style:style style:name="H" style:family="paragraph" style:default-outline-level="2"/>"#;
    let b = odt(styles, "", r#"<text:h text:style-name="H" text:outline-level="2">one</text:h><text:p text:style-name="H">two</text:p>"#);
    for b in [b.clone(), resaved(&b)] {
        assert_eq!(paragraphs(&open(&to_docx(&b).unwrap().bytes)).iter().map(|p| p.prop.outline).collect::<Vec<_>>(), [Some(1), None]);
    }
}

/// Highlighting is seen over shading, and taking it away leaves the shading.
#[test]
fn highlighting_goes_over_shading() {
    let styles = r##"<w:style w:type="character" w:styleId="M"><w:name w:val="M"/><w:rPr><w:highlight w:val="yellow"/><w:shd w:val="clear" w:color="auto" w:fill="112233"/></w:rPr></w:style>"##;
    let run = |x: &str| format!("<w:r><w:rPr><w:rStyle w:val=\"M\"/>{x}</w:rPr><w:t>a{}</w:t></w:r>", x.len());
    let shade = |c: &str| format!(r#"<w:shd w:val="clear" w:color="auto" w:fill="{c}"/>"#);
    let body = ["".to_string(), r#"<w:highlight w:val="none"/>"#.into(), format!(r#"<w:highlight w:val="none"/>{}"#, shade("445566")), shade("auto"), r#"<w:highlight w:val="white"/>"#.into(), format!(r#"<w:highlight w:val="none"/>{}"#, shade("auto"))].map(|x| run(&x)).concat();
    let d = open(&docx(styles, "", &format!("<w:p>{body}</w:p>")));
    let v: Vec<_> = paragraphs(&d)[0].chunks.iter().map(|c| c.prop.background).collect();
    assert_eq!(v, [Some(0xFFFF00), Some(0x112233), Some(0x445566), Some(0xFFFF00), Some(0xFFFFFF), None]);
}

/// A length may say its unit, and the strict variant of the format always does.
#[test]
fn lengths_with_their_unit() {
    let body = r#"<w:p><w:pPr><w:spacing w:before="6pt" w:line="18pt" w:lineRule="exact"/><w:ind w:left="1in" w:firstLine="1pc"/></w:pPr><w:r><w:rPr><w:spacing w:val="1.5pt"/><w:position w:val="3pt"/><w:sz w:val="11.5pt"/></w:rPr><w:t>uno</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="21cm" w:h="29.7cm"/><w:pgMar w:top="1in" w:right="25.4mm" w:bottom="72pt" w:left="6pc" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr>"#;
    let first = docx("", "", body);
    for b in [first.clone(), to_docx(&from_docx(&first).unwrap().bytes).unwrap().bytes] {
        let d = open(&b);
        let p = &paragraphs(&d)[0];
        let (q, c) = (&p.prop, &p.chunks[0].prop);
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.3, "{a} {b}");
        for (a, b) in [(q.before, 6.), (q.left, 72.), (q.first_line, 12.), (c.char_spacing, 1.5), (c.raise, 3.), (c.size, 11.5)] {
            near(a, b);
        }
        assert!(matches!(q.line_spacing, document::LineRule::Exact(v) if (v - 18.).abs() < 0.1), "{:?}", q.line_spacing);
        let s = &d.sections[0];
        near(s.width, 595.3);
        near(s.height, 841.9);
        s.margin.iter().for_each(|m| near(*m, 72.));
    }
}

/// `fo:margin` is the four sides, and a part of a hundred is of the margin of the style.
#[test]
fn margins_of_four_sides_and_in_parts_of_the_style() {
    let styles = r#"<style:style style:name="A" style:family="paragraph"><style:paragraph-properties fo:margin-left="40pt" fo:margin-right="20pt" fo:margin-top="10pt" fo:margin-bottom="30pt" fo:text-indent="6pt"/></style:style><style:style style:name="B" style:family="paragraph" style:parent-style-name="A"><style:paragraph-properties fo:margin-left="50%"/></style:style>"#;
    let auto = |parent: &str, x: &str| odt(styles, &format!(r#"<style:style style:name="P1" style:family="paragraph" style:parent-style-name="{parent}"><style:paragraph-properties {x}/></style:style>"#), r#"<text:p text:style-name="P1">uno</text:p>"#);
    for (parent, x, wanted) in [
        ("A", r#"fo:margin="0.5cm""#, [14.2, 14.2, 14.2, 14.2, 6.]),
        ("A", r#"fo:margin="5pt" fo:margin-left="8pt""#, [8., 5., 5., 5., 6.]),
        ("A", r#"fo:margin-left="200%" fo:margin-top="10%" fo:text-indent="50%""#, [80., 20., 1., 30., 3.]),
        ("B", r#"fo:margin-left="50%""#, [10., 20., 10., 30., 6.]),
        ("B", r#"fo:margin-top="0pt""#, [20., 20., 0., 30., 6.]),
    ] {
        let first = auto(parent, x);
        for b in [first.clone(), resaved(&first)] {
            let p = paragraphs(&open(&to_docx(&b).unwrap().bytes)).remove(0).prop;
            let v = [p.left, p.right, p.before, p.after, p.first_line];
            assert!(v.iter().zip(wanted).all(|(a, b): (&f32, f32)| (a - b).abs() < 0.11), "{x}: {v:?} {wanted:?}");
        }
        assert!(!x.contains('%') || style_of(&resaved(&first), "uno").contains('%'));
    }
}

/// The levels of a list: one without text has no number, its indent may go forward, and a bullet of
/// Wingdings is its drawing.
#[test]
fn levels_of_lists_that_are_not_usual() {
    let level = |fmt: &str, text: &str, more: &str| format!(r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="{fmt}"/><w:lvlText w:val="{text}"/><w:lvlJc w:val="left"/>{more}</w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#);
    let to = |l: &str| from_docx(&docx("", l, r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>uno</w:t></w:r></w:p>"#)).unwrap().bytes;
    let c = |b: &[u8]| part(b, "content.xml") + &part(b, "styles.xml");
    let x = c(&to(&level("decimal", "", "")));
    assert!(x.contains("text:level=\"1\"") && x.contains("style:num-format=\"\""), "{x}");
    let b = to(&level("decimal", "%1.", r#"<w:pPr><w:ind w:left="720" w:firstLine="200"/></w:pPr>"#));
    let n = part(&to_docx(&b).unwrap().bytes, "word/numbering.xml");
    assert!(n.contains(r#"w:left="720" w:firstLine="200""#) && !n.contains("\"-"), "{n}");
    for (font, sign, seen) in [("Wingdings", '\u{F0E0}', '→'), ("Wingdings", '\u{F0A8}', '◻'), ("Wingdings", '\u{F0FE}', '☑'), ("Symbol", '\u{F0B7}', '•'), ("Unknown", '\u{F0E0}', '•')] {
        let x = c(&to(&level("bullet", &sign.to_string(), &format!(r#"<w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}"/></w:rPr>"#))));
        assert!(x.contains(&format!("text:bullet-char=\"{seen}\"")), "{font} {seen}\n{x}");
    }
}

/// Languages of more than two parts.
#[test]
fn the_writing_and_the_variant_of_a_language() {
    for (attrs, tag) in [
        (r#"fo:language="sr" fo:script="Latn" fo:country="RS""#, "sr-Latn-RS"),
        (r#"style:rfc-language-tag="ca-ES-valencia" fo:language="ca" fo:country="ES""#, "ca-ES-valencia"),
        (r#"fo:language="fr" fo:country="CA""#, "fr-CA"),
    ] {
        let b = odt("", &format!(r#"<style:style style:name="T1" style:family="text"><style:text-properties {attrs}/></style:style>"#), r#"<text:p><text:span text:style-name="T1">uno</text:span></text:p>"#);
        let x = part(&to_docx(&b).unwrap().bytes, "word/document.xml");
        assert!(x.contains(&format!("<w:lang w:val=\"{tag}\"")), "{x}");
        let c = part(&resaved(&b), "content.xml");
        assert!(attrs.split(' ').all(|a| c.contains(a)), "{attrs}\n{c}");
        // One that comes from Word.
        let w = docx("", "", &format!(r#"<w:p><w:r><w:rPr><w:lang w:val="{tag}"/></w:rPr><w:t>uno</w:t></w:r></w:p>"#));
        let o = from_docx(&w).unwrap().bytes;
        let c = part(&o, "content.xml");
        assert!(c.contains(&format!("fo:country=\"{}\"", &tag[tag.find(|c: char| c == '-').map(|_| if tag.starts_with("sr") { 8..10 } else { 3..5 }).unwrap()])), "{c}");
        assert!(part(&to_docx(&o).unwrap().bytes, "word/document.xml").contains(&format!("w:val=\"{tag}\"")));
    }
}

/// Paragraphs that are said not to share their border.
#[test]
fn borders_that_are_not_joined_stay_so() {
    let b = odt("", r##"<style:style style:name="P1" style:family="paragraph"><style:paragraph-properties style:join-border="false"/></style:style>"##, r#"<text:p text:style-name="P1">uno</text:p>"#);
    assert!(style_of(&resaved(&b), "uno").contains("style:join-border=\"false\""));
}
/// A height of the lines that no number holds in points is still a number.
#[test]
fn a_line_height_without_measure() {
    for rule in ["auto", "exact", "atLeast"] {
        for v in ["1e38pt", "3e38", "-1e38in", "nan"] {
            let b = docx("", "", &format!("<w:p><w:pPr><w:spacing w:line=\"{v}\" w:lineRule=\"{rule}\"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"));
            let said = format!("{:?}", paragraphs(&open(&b))[0].prop.line_spacing);
            assert!(!said.contains("inf") && !said.contains("NaN"), "{v} {rule}: {said}");
            let o = part(&from_docx(&b).unwrap().bytes, "content.xml");
            assert!(!o.contains("inf") && !o.contains("NaN"), "{v} {rule}: {o}");
        }
    }
}
