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

#[test]
fn curves_that_go_on_from_the_previous_one() {
    let shape = r#"<draw:path svg:x="0cm" svg:y="0cm" svg:width="1cm" svg:height="1cm" svg:viewBox="0 0 1000 1000" svg:d="M1000 500c0-276-224-500-500-500s-500 224-500 500 224 500 500 500 500-224 500-500z"/>"#;
    let x = part(&super::to_pptx(&deck("", "", "", shape)).unwrap().bytes, "ppt/slides/slide1.xml");
    assert_eq!(x.matches("<a:cubicBezTo>").count(), 4, "{x}");
}

#[test]
fn the_nearest_style_gives_the_colour_of_the_text() {
    let shape = r#"<draw:custom-shape draw:style-name="g" svg:x="0cm" svg:y="0cm" svg:width="1cm" svg:height="1cm"><text:p text:style-name="C">a</text:p><text:p>b</text:p></draw:custom-shape>"#;
    let style = r##"<office:styles><style:style style:name="far" style:family="graphic"><style:text-properties style:use-window-font-color="true"/></style:style></office:styles><office:automatic-styles><style:style style:name="C" style:family="paragraph"><style:text-properties fo:color="#62cf51"/></style:style><style:style style:name="g" style:family="graphic" style:parent-style-name="far"/>"##;
    let d = String::from_utf8(deck("", "", "", shape)).unwrap().replacen("<office:automatic-styles>", style, 1);
    let x = part(&super::to_pptx(d.as_bytes()).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(x.matches("62CF51").count() >= 1 && !x[x.find(">b<").unwrap() - 60..].contains("62CF51"), "{x}");
}

#[test]
fn open_paths_have_no_inside() {
    let path = |d: &str| {
        let shape = format!(r#"<draw:path svg:x="0cm" svg:y="0cm" svg:width="1cm" svg:height="1cm" svg:viewBox="0 0 10 10" svg:d="{d}"/>"#);
        part(&super::to_pptx(&deck("", "", "", &shape)).unwrap().bytes, "ppt/slides/slide1.xml").contains("fill=\"none\"")
    };
    assert!(path("M0 0l10 0l0 10") && path("M0 0l10 0l0 10zM1 1l3 3"));
    assert!(!path("M0 0l10 0l0 10z") && !path("M0 0L10 0L0 10L0 0"));
}

#[test]
fn transparency_that_runs_like_a_gradient() {
    let shape = r#"<draw:rect draw:style-name="g" svg:x="0cm" svg:y="0cm" svg:width="1cm" svg:height="1cm"/>"#;
    let style = r##"<office:styles><draw:opacity draw:name="o" draw:style="linear" draw:start="80%" draw:end="20%"/></office:styles><office:automatic-styles><style:style style:name="g" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000" draw:opacity-name="o"/></style:style>"##;
    let d = String::from_utf8(deck("", "", "", shape)).unwrap().replacen("<office:automatic-styles>", style, 1);
    let x = part(&super::to_pptx(d.as_bytes()).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(x.contains("gradFill") && x.contains("<a:alpha val=\"80000\"/>") && x.contains("<a:alpha val=\"20000\"/>"), "{x}");
}

#[test]
fn a_box_is_made_to_fit_as_its_master_says() {
    let frame = |style: &str| format!(r#"<draw:frame presentation:style-name="{style}" presentation:class="outline" svg:x="2cm" svg:y="2cm" svg:width="4cm" svg:height="2cm"><draw:text-box><text:p>a</text:p></draw:text-box></draw:frame>"#);
    let fit = |how: &str, own: &str| {
        let styles = format!(r#"<office:styles><style:style style:name="fits" style:family="presentation"><style:graphic-properties {how}/></style:style></office:styles><office:automatic-styles><style:style style:name="says-nothing" style:family="presentation"><style:graphic-properties {own}/></style:style></office:automatic-styles>"#);
        let d = format!(r#"<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.presentation">{styles}<office:master-styles><style:master-page style:name="M">{}</style:master-page></office:master-styles><office:body><office:presentation><draw:page draw:master-page-name="M">{}</draw:page></office:presentation></office:body></office:document>"#, frame("fits"), frame("says-nothing"));
        let x = part(&super::to_pptx(d.as_bytes()).unwrap().bytes, "ppt/slides/slide1.xml"); x.contains("<a:normAutofit/>")
    };
    let (shrinks, not) = (r#"draw:fit-to-size="shrink-to-fit""#, r#"draw:auto-grow-height="false""#);
    assert!(fit(shrinks, "") && fit(shrinks, not));
    assert!(!fit(not, "") && !fit(shrinks, r#"draw:fit-to-size="false""#));
}

/// The old background of a master, in its "-background" style, even if the page says none.
#[test]
fn the_old_master_background_wins_over_no_fill() {
    let d = String::from_utf8(deck("", "", "", "")).unwrap();
    let d = d.replacen("<office:automatic-styles>", r##"<office:styles><style:style style:name="M-background" style:family="presentation"><style:graphic-properties draw:fill="solid" draw:fill-color="#666666"/></style:style></office:styles><office:automatic-styles><style:style style:name="Mdp" style:family="drawing-page"><style:drawing-page-properties draw:fill="none"/></style:style>"##, 1);
    let d = d.replacen(r#"style:page-layout-name="PM1">"#, r#"style:page-layout-name="PM1" draw:style-name="Mdp">"#, 1);
    let p = super::to_pptx(d.as_bytes()).unwrap().bytes;
    let m = part(&p, "ppt/slideMasters/slideMaster1.xml");
    assert!(m.contains("666666"), "{m}");
}

/// The declarations of the slides are only seen where the master has their fields.
#[test]
fn a_fixed_date_and_a_footer_are_still_seen() {
    let d = String::from_utf8(deck("<presentation:date-time/>", r#"<presentation:footer-decl presentation:name="f1">Helios</presentation:footer-decl><presentation:date-time-decl presentation:name="d1" presentation:source="fixed">Mayo</presentation:date-time-decl>"#, r#" presentation:use-date-time-name="d1" presentation:use-footer-name="f1""#, "")).unwrap();
    let footer = r#"<draw:frame svg:x="9cm" svg:y="14cm" svg:width="6cm" svg:height="1cm" presentation:class="footer"><draw:text-box><text:p><presentation:footer/></text:p></draw:text-box></draw:frame></style:master-page>"#;
    let d = d.replace("</style:master-page>", footer).replace("presentation:display-date-time=", "presentation:display-footer=\"true\" presentation:display-date-time=");
    let o = super::from_pptx(&super::to_pptx(d.as_bytes()).unwrap().bytes).unwrap().bytes;
    let (c, m) = (part(&o, "content.xml"), part(&o, "styles.xml"));
    assert!(c.contains(">Helios</presentation:footer-decl>") && c.contains(">Mayo</presentation:date-time-decl>"), "{c}");
    assert!(m.contains("<presentation:date-time/>") && m.contains("<presentation:footer/>") && !m.contains("<text:date"), "{m}");
}

#[test]
fn right_to_left_paragraphs_both_ways() {
    let deck = format!(
        r#"<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="28cm" fo:page-height="15.75cm"/></style:page-layout><style:style style:name="P1" style:family="paragraph"><style:paragraph-properties style:writing-mode="rl-tb" fo:text-align="start"/></style:style></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM1"/></office:master-styles><office:body><office:presentation><draw:page draw:name="p" draw:master-page-name="M"><draw:frame svg:x="1cm" svg:y="1cm" svg:width="10cm" svg:height="3cm"><draw:text-box><text:p text:style-name="P1">שלום עולם</text:p><text:p>abc</text:p></draw:text-box></draw:frame></draw:page></office:presentation></office:body></office:document>"#
    );
    let p = super::to_pptx(deck.as_bytes()).unwrap().bytes;
    let x = part(&p, "ppt/slides/slide1.xml");
    assert_eq!(x.matches("rtl=\"1\"").count(), 1, "{x}");
    // In DrawingML the side is the one seen.
    assert_eq!(x.matches("algn=\"r\"").count(), 1, "{x}");
    let o = super::from_pptx(&p).unwrap().bytes;
    let c = part(&o, "content.xml");
    assert!(c.contains("fo:text-align=\"start\" style:writing-mode=\"rl-tb\""), "{c}");
}
