//! What LibreOffice shows of the footer area, and the texts inside shapes.
use super::drawing_tests::part;

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0""#;

/// A flat presentation: a master with a date frame, a declaration and a page.
fn deck(date: &str, declaration: &str, attributes: &str, shapes: &str) -> Vec<u8> {
    format!(
        r#"<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="28cm" fo:page-height="15.75cm"/></style:page-layout><style:style style:name="dp1" style:family="drawing-page"><style:drawing-page-properties presentation:display-date-time="true"/></style:style><style:style style:name="P1" style:family="paragraph"><style:paragraph-properties fo:text-align="end"/></style:style></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM1"><draw:frame svg:x="1cm" svg:y="14cm" svg:width="6cm" svg:height="1cm" presentation:class="date-time"><draw:text-box><text:p text:style-name="P1">{date}</text:p></draw:text-box></draw:frame></style:master-page></office:master-styles><office:body><office:presentation>{declaration}<draw:page draw:name="p" draw:style-name="dp1" draw:master-page-name="M"{attributes}>{shapes}</draw:page></office:presentation></office:body></office:document>"#
    )
    .into_bytes()
}

#[test]
fn the_date_is_shown_only_if_there_is_one() {
    let slide = |date: &str, declaration: &str, attributes: &str| {
        let p = super::to_pptx(&deck(date, declaration, attributes, "")).unwrap().bytes;
        part(&p, "ppt/slides/slide1.xml")
    };
    let field = "<presentation:date-time/>";
    let quoted = r#" presentation:use-date-time-name="d1""#;
    // Marked as shown, with nothing declared: LibreOffice leaves it empty.
    assert!(!slide(field, "", "").contains("type=\"dt\""));
    let x = slide(field, r#"<presentation:date-time-decl presentation:name="d1" presentation:source="current-date"/>"#, quoted);
    assert!(x.contains("type=\"dt\"") && x.contains("datetime1"), "{x}");
    let x = slide(field, r#"<presentation:date-time-decl presentation:name="d1" presentation:source="fixed">Mayo</presentation:date-time-decl>"#, quoted);
    assert!(x.contains("Mayo") && x.contains("algn=\"r\"") && !x.contains("datetime1"), "{x}");
    // The master's own text, which is not a field.
    assert!(slide("7 de mayo", "", "").contains("7 de mayo"));
}

#[test]
fn the_current_date_is_declared() {
    let b = deck("<presentation:date-time/>", r#"<presentation:date-time-decl presentation:name="d1" presentation:source="current-date"/>"#, r#" presentation:use-date-time-name="d1""#, "");
    let o = super::from_pptx(&super::to_pptx(&b).unwrap().bytes).unwrap().bytes;
    assert!(part(&o, "content.xml").contains("presentation:source=\"current-date\""));
}

/// Without the box of the text, LibreOffice takes that of its own shape in other units.
#[test]
fn shapes_say_where_their_text_goes() {
    let shape = r#"<draw:custom-shape svg:x="2cm" svg:y="2cm" svg:width="4cm" svg:height="2cm"><text:p>a</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="flowchart-decision"/></draw:custom-shape>"#;
    let o = super::from_pptx(&super::to_pptx(&deck("", "", "", shape)).unwrap().bytes).unwrap().bytes;
    let x = part(&o, "content.xml");
    assert!(x.contains("svg:viewBox=\"0 0 4000 2000\" draw:text-areas=\"1000 500 3000 1500\""), "{x}");
}

#[test]
fn only_a_box_that_grows_sideways_does_not_wrap() {
    let boxed = |grows: &str| {
        let shape = r#"<draw:frame draw:style-name="g" svg:x="2cm" svg:y="2cm" svg:width="4cm" svg:height="2cm"><draw:text-box><text:p>a</text:p></draw:text-box></draw:frame>"#;
        let style = format!(r#"<office:automatic-styles><style:style style:name="g" style:family="graphic"><style:graphic-properties fo:wrap-option="no-wrap"{grows}/></style:style>"#);
        let d = String::from_utf8(deck("", "", "", shape)).unwrap().replacen("<office:automatic-styles>", &style, 1);
        super::to_pptx(d.as_bytes()).unwrap().bytes
    };
    assert!(part(&boxed(""), "ppt/slides/slide1.xml").contains("wrap=\"square\""));
    let grows = boxed(r#" draw:auto-grow-width="true""#);
    assert!(part(&grows, "ppt/slides/slide1.xml").contains("wrap=\"none\""));
    assert!(part(&super::from_pptx(&grows).unwrap().bytes, "content.xml").contains("draw:auto-grow-width=\"true\""));
}

#[test]
fn a_drawing_without_page_size_is_a4() {
    let d = format!(r#"<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.graphics"><office:master-styles><style:master-page style:name="M"/></office:master-styles><office:body><office:drawing><draw:page draw:master-page-name="M"/></office:drawing></office:body></office:document>"#);
    assert!(part(&super::to_pptx(d.as_bytes()).unwrap().bytes, "ppt/presentation.xml").contains(r#"cx="7560000" cy="10692000""#));
}
