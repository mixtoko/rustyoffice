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
    // With the date of today, which is all that LibreOffice shows.
    let date = x.split("type=\"datetime1\"").nth(1).and_then(|x| x.split("<a:t>").nth(1)).and_then(|x| x.split('<').next()).unwrap();
    assert!(date.starts_with(|c: char| c.is_ascii_digit()), "{date:?}");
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
    // From the side of its text, not from its middle.
    assert!(part(&super::from_pptx(&grows).unwrap().bytes, "content.xml").contains("draw:textarea-horizontal-align=\"left\""));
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
fn a_pattern_without_lines_goes_to_odp_as_a_picture_repeated() {
    let shape = r#"<draw:rect svg:x="0cm" svg:y="0cm" svg:width="4cm" svg:height="4cm"/>"#;
    let p = super::to_pptx(&deck("", "", "", shape)).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(p).unwrap();
    let x = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    let (a, b) = (x.find("</a:prstGeom>").unwrap() + 13, x.find("</p:spPr>").unwrap());
    let fill = r#"<a:pattFill prst="lgCheck"><a:fgClr><a:srgbClr val="FF0000"/></a:fgClr><a:bgClr><a:srgbClr val="0000FF"/></a:bgClr></a:pattFill>"#;
    q.set("ppt/slides/slide1.xml", format!("{}{fill}{}", &x[..a], &x[b..]).into_bytes());
    let r = super::from_pptx(&q.write().unwrap()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let mut o = ooxml::Package::from_bytes(r.bytes).unwrap();
    let content = String::from_utf8(o.part("content.xml").unwrap()).unwrap();
    assert!(content.contains("draw:fill=\"bitmap\"") && content.contains("style:repeat=\"repeat\""), "{content}");
    assert!(o.part("Pictures/imagen1.png").unwrap().starts_with(b"\x89PNG"));
}

#[test]
fn tab_stops_go_to_odp_and_back() {
    // In ODF, from the margin of the paragraph; in OOXML, from the edge of the text.
    let shape = r#"<draw:custom-shape svg:x="0cm" svg:y="0cm" svg:width="9cm" svg:height="1cm"><text:p text:style-name="T">a<text:tab/>b</text:p></draw:custom-shape>"#;
    let style = r#"<office:automatic-styles><style:style style:name="T" style:family="paragraph"><style:paragraph-properties fo:margin-left="1cm"><style:tab-stops><style:tab-stop style:position="4cm"/><style:tab-stop style:position="7cm" style:type="right"/></style:tab-stops></style:paragraph-properties></style:style>"#;
    let d = String::from_utf8(deck("", "", "", shape)).unwrap().replacen("<office:automatic-styles>", style, 1);
    let p = super::to_pptx(d.as_bytes()).unwrap().bytes;
    let x = part(&p, "ppt/slides/slide1.xml");
    assert!(x.contains(r#"<a:tabLst><a:tab pos="1800000" algn="l"/><a:tab pos="2880000" algn="r"/></a:tabLst>"#), "{x}");
    let o = part(&super::from_pptx(&p).unwrap().bytes, "content.xml");
    assert!(o.contains(r#"<style:tab-stop style:position="4cm"/><style:tab-stop style:position="7cm" style:type="right"/>"#), "{o}");
}

#[test]
fn a_mirrored_picture_stays_so() {
    let shape = r#"<draw:frame draw:style-name="g" svg:x="0cm" svg:y="0cm" svg:width="4cm" svg:height="3cm"><draw:image><office:binary-data>iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==</office:binary-data></draw:image></draw:frame>"#;
    let turned = " flipH=\"1\"";
    for (mirror, flip, back) in [("horizontal", turned, turned), ("vertical", " flipV=\"1\"", " rot=\"10800000\" flipH=\"1\""), ("horizontal vertical", " flipH=\"1\" flipV=\"1\"", " rot=\"10800000\""), ("none", "", "")] {
        let style = format!(r#"<office:automatic-styles><style:style style:name="g" style:family="graphic"><style:graphic-properties style:mirror="{mirror}"/></style:style>"#);
        let d = String::from_utf8(deck("", "", "", shape)).unwrap().replacen("<office:automatic-styles>", &style, 1);
        let p = super::to_pptx(d.as_bytes()).unwrap().bytes;
        let x = part(&p, "ppt/slides/slide1.xml");
        assert!(x.contains(&format!("<a:xfrm{flip}><a:off")) && x.contains("<p:pic>"), "{mirror}: {x}");
        // LibreOffice only sees the horizontal one: it is written as that and a turn.
        let o = super::from_pptx(&p).unwrap().bytes;
        assert!(!part(&o, "content.xml").contains("vertical\""));
        let x = part(&super::to_pptx(&o).unwrap().bytes, "ppt/slides/slide1.xml");
        assert!(x.contains(&format!("<a:xfrm{back}><a:off")), "{mirror}: {x}");
    }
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

/// The footer written in a master is not that of the slides: LibreOffice would show it in all of them.
#[test]
fn a_footer_of_the_master_gives_way_to_that_of_the_slides() {
    let mut q = ooxml::Package::from_bytes(presentation::edit::Editor::blank().bytes().unwrap()).unwrap();
    let layout = "ppt/slideLayouts/slideLayout1.xml";
    let run = |t: &str| format!("<a:r><a:rPr lang=\"es-ES\"/><a:t>{t}</a:t></a:r>");
    let put = |x: String, t: &str| {
        let i = x.find("type=\"ftr\"").unwrap();
        x[..i].to_string() + &x[i..].replacen(&run(" "), &run(t), 1)
    };
    let x = String::from_utf8(q.part(layout).unwrap()).unwrap();
    q.set(layout, put(x, "Pie del patrón").into_bytes());
    let slide = |t: &str| {
        let x = String::from_utf8(ooxml::Package::from_bytes(presentation::edit::Editor::blank().bytes().unwrap()).unwrap().part("ppt/slides/slide1.xml").unwrap()).unwrap();
        let ftr = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"9\" name=\"Pie\"/><p:cNvSpPr/><p:nvPr><p:ph type=\"ftr\" idx=\"11\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p>{}</a:p></p:txBody></p:sp></p:spTree>", run(t));
        x.replacen("</p:spTree>", &ftr, 1).into_bytes()
    };
    for (t, literal) in [("Helios", false), ("Pie del patrón", true)] {
        q.set("ppt/slides/slide1.xml", slide(t));
        let o = super::from_pptx(&q.write().unwrap()).unwrap().bytes;
        let (c, m) = (part(&o, "content.xml"), part(&o, "styles.xml"));
        assert!(c.contains(&format!(">{t}</presentation:footer-decl>")), "{c}");
        assert_eq!(m.contains("Pie del patrón"), literal, "{t}: {m}");
        assert!(literal || m.contains("<presentation:footer/>"), "{m}");
    }
}

/// A bullet with the colour of its text is that colour in LibreOffice too, and still follows it.
#[test]
fn bullets_have_the_colour_of_their_text() {
    let list = r##"<text:list text:style-name="L"><text:list-item><text:p><text:span text:style-name="red">a</text:span></text:p></text:list-item></text:list>"##;
    let styles = r##"<office:automatic-styles><style:style style:name="red" style:family="text"><style:text-properties fo:color="#c00000"/></style:style><text:list-style style:name="L"><text:list-level-style-bullet text:level="1" text:bullet-char="&#xF06C;"><style:text-properties fo:font-family="Wingdings" style:use-window-font-color="true"/></text:list-level-style-bullet></text:list-style>"##;
    let shape = format!(r#"<draw:frame svg:x="0cm" svg:y="0cm" svg:width="9cm" svg:height="5cm"><draw:text-box>{list}</draw:text-box></draw:frame>"#);
    let d = String::from_utf8(deck("", "", "", &shape)).unwrap().replacen("<office:automatic-styles>", styles, 1);
    let p = super::to_pptx(d.as_bytes()).unwrap().bytes;
    let o = super::from_pptx(&p).unwrap().bytes;
    let c = part(&o, "content.xml");
    assert!(c.contains(r##"style:font-charset="x-symbol" fo:color="#c00000" ro:color="text""##), "{c}");
    let x = part(&super::to_pptx(&o).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(x.contains("Wingdings") && !x.contains("buClr"), "{x}");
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

/// A title from right to left whose master says the left is still on the left: in ODF that is where it ends.
#[test]
fn a_right_to_left_title_keeps_the_side_of_its_master() {
    let mut q = ooxml::Package::from_bytes(presentation::edit::Editor::blank().bytes().unwrap()).unwrap();
    let mut set = |n: &str, f: &dyn Fn(String) -> String| {
        let x = f(String::from_utf8(q.part(n).unwrap()).unwrap());
        q.set(n, x.into_bytes());
    };
    let of = |x: &str| x.split_once("<p:titleStyle>").unwrap().1.split_once('>').unwrap().0.to_string();
    set("ppt/slideMasters/slideMaster1.xml", &|x| {
        assert!(of(&x).contains(" algn=\"l\"") && !of(&x).contains("rtl=\"1\""), "{x}");
        x
    });
    set("ppt/slides/_rels/slide1.xml.rels", &|x| x.replace("slideLayout1.xml", "slideLayout2.xml"));
    let title = "<p:sp><p:nvSpPr><p:cNvPr id=\"9\" name=\"T\"/><p:cNvSpPr/><p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr rtl=\"1\"/><a:r><a:rPr/><a:t>abc</a:t></a:r></a:p></p:txBody></p:sp></p:spTree>";
    set("ppt/slides/slide1.xml", &|x| x.split_once("</p:grpSpPr>").unwrap().0.to_string() + "</p:grpSpPr>" + title + x.split_once("</p:spTree>").unwrap().1);
    let o = super::from_pptx(&q.write().unwrap()).unwrap().bytes;
    let c = part(&o, "content.xml");
    assert!(c.contains("fo:text-align=\"end\" style:writing-mode=\"rl-tb\""), "{c}");
    let x = part(&super::to_pptx(&o).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(!x.contains(" algn=\"r\"") && x.contains(" rtl=\"1\""), "{x}");
}

/// An ODP whose page has these styles and shapes, and a picture of 80 x 40.
pub(super) fn with_picture(styles: &str, shapes: &str) -> Vec<u8> {
    use std::io::Write;
    // A PNG as far as its size.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x50\0\0\0\x28\x08\x02\0\0\0".to_vec();
    png.resize(80, 0);
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    let content = format!("<office:document-content {NS}><office:automatic-styles>{styles}</office:automatic-styles><office:body><office:presentation><draw:page draw:master-page-name=\"M\">{shapes}</draw:page></office:presentation></office:body></office:document-content>");
    let common = format!("<office:document-styles {NS}><office:styles><draw:fill-image draw:name=\"Pic\" xlink:href=\"Pictures/a.png\"/></office:styles><office:automatic-styles><style:page-layout style:name=\"PM\"><style:page-layout-properties fo:page-width=\"28cm\" fo:page-height=\"20cm\"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"M\" style:page-layout-name=\"PM\"/></office:master-styles></office:document-styles>");
    for (n, b) in [("mimetype", &b"application/vnd.oasis.opendocument.presentation"[..]), ("content.xml", content.as_bytes()), ("styles.xml", common.as_bytes()), ("Pictures/a.png", &png[..])] {
        z.start_file(n, o).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}

#[test]
fn pictures_that_fill_a_shape_both_ways() {
    let says = [
        ("style:repeat=\"repeat\"", "<a:tile tx=\"0\" ty=\"0\" sx=\"100000\" sy=\"100000\" flip=\"none\" algn=\"ctr\"/>"),
        ("style:repeat=\"repeat\" draw:fill-image-width=\"1cm\" draw:fill-image-height=\"0.5cm\" draw:fill-image-ref-point=\"top-left\" draw:fill-image-ref-point-x=\"50%\"", "<a:tile tx=\"180000\" ty=\"0\" sx=\"47244\" sy=\"47244\" flip=\"none\" algn=\"tl\"/>"),
        ("style:repeat=\"stretch\" draw:opacity=\"40%\"", "<a:alphaModFix amt=\"40000\"/></a:blip><a:stretch><a:fillRect/></a:stretch>"),
        ("style:repeat=\"no-repeat\" draw:fill-image-width=\"3cm\" draw:fill-image-height=\"1cm\" draw:fill-image-ref-point=\"top-right\"", "<a:fillRect l=\"50000\" t=\"0\" r=\"0\" b=\"75000\"/>"),
    ];
    let styles: String = says.iter().enumerate().map(|(k, s)| format!("<style:style style:name=\"g{k}\" style:family=\"graphic\"><style:graphic-properties draw:fill=\"bitmap\" draw:fill-image-name=\"Pic\" {}/></style:style>", s.0)).collect();
    let shapes: String = (0..says.len()).map(|k| format!("<draw:rect draw:style-name=\"g{k}\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"6cm\" svg:height=\"4cm\"/>")).collect();
    let pptx = super::to_pptx(&with_picture(&styles, &shapes)).unwrap().bytes;
    let x = part(&pptx, "ppt/slides/slide1.xml");
    says.iter().for_each(|s| assert!(x.contains(s.1), "{}\n{x}", s.1));
    // And back.
    let x = part(&super::from_pptx(&pptx).unwrap().bytes, "content.xml");
    for t in ["draw:fill-image-ref-point=\"center\"", "draw:fill-image-width=\"1.000cm\" draw:fill-image-height=\"0.500cm\" draw:fill-image-ref-point-x=\"50%\"", "draw:opacity=\"40%\"", "style:repeat=\"no-repeat\" draw:fill-image-ref-point=\"top-right\" draw:fill-image-width=\"3.000cm\""] {
        assert!(x.contains(t), "{t}\n{x}");
    }
}

#[test]
fn picture_bullets_both_ways() {
    let styles = "<text:list-style style:name=\"L\"><text:list-level-style-image text:level=\"1\" xlink:href=\"Pictures/a.png\"><style:list-level-properties text:min-label-width=\"1cm\" fo:width=\"0.988cm\" fo:height=\"0.494cm\"/></text:list-level-style-image><text:list-level-style-image text:level=\"2\" xlink:href=\"Pictures/no.png\"/></text:list-style><style:style style:name=\"T\" style:family=\"paragraph\"><style:text-properties fo:font-size=\"20pt\"/></style:style>";
    let shapes = "<draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"6cm\" svg:height=\"4cm\"><draw:text-box><text:list text:style-name=\"L\"><text:list-item><text:p text:style-name=\"T\">one</text:p><text:list><text:list-item><text:p>two</text:p></text:list-item></text:list></text:list-item></text:list></draw:text-box></draw:frame>";
    let pptx = super::to_pptx(&with_picture(styles, shapes)).unwrap().bytes;
    let x = part(&pptx, "ppt/slides/slide1.xml");
    let k = x.find("<a:buBlip><a:blip r:embed=\"").unwrap_or_else(|| panic!("{x}"));
    let size: i64 = x[..k].rsplit("<a:buSzPct val=\"").next().unwrap().split('"').next().unwrap().parse().unwrap();
    assert!((99_000..=101_000).contains(&size) && x.contains("<a:buBlip><a:blip r:link=\""), "{x}");
    let x = part(&super::from_pptx(&pptx).unwrap().bytes, "content.xml");
    // The one that is not there is still named.
    assert!(x.contains("xlink:href=\"Pictures/no.png\"") && x.contains("<text:list-level-style-image text:level=\"1\" xlink:href=\"Pictures/") && x.contains("fo:width=\"0.98") && x.contains("fo:height=\"0.49"), "{x}");
}

/// Each slide keeps the format of its date, whatever that of its master.
#[test]
fn a_date_with_a_format_unlike_that_of_the_master() {
    use presentation::edit::*;
    let mut e = Editor::blank();
    e.set_footer(&[0], &Footer { date: Some(FooterDate::Auto(3)), ..Default::default() }, false).unwrap();
    let b = e.bytes().unwrap();
    for (n, style) in [(3, "Fecha3"), (13, "Hora13")] {
        let name = "ppt/slides/slide1.xml";
        let b = super::tests::relayout(&b, &|f, x| {
            if f != name {
                return x;
            }
            let k = x.find("type=\"datetime").unwrap();
            let end = k + 14 + x[k + 14..].find('"').unwrap();
            format!("{}type=\"datetime{n}{}", &x[..k], &x[end..])
        });
        let odp = super::from_pptx(&b).unwrap().bytes;
        assert!(part(&odp, "content.xml").contains(&format!("presentation:source=\"current-date\" style:data-style-name=\"{style}\"")));
        let back = super::to_pptx(&odp).unwrap().bytes;
        assert!(part(&back, name).contains(&format!("type=\"datetime{n}\"")), "{n}");
    }
}

/// The letters that the footer of one slide has of its own: ODF has only those of the master, and they were lost.
#[test]
fn the_footer_of_one_slide_keeps_its_own_look() {
    use presentation::edit::*;
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.set_footer(&[0, 1], &Footer { text: Some("Helios".into()), number: true, date: Some(FooterDate::Fixed("May 3".into())) }, false).unwrap();
    let b = e.bytes().unwrap();
    let seen = |b: &[u8]| {
        let mut e = Editor::new(b.to_vec()).unwrap();
        let page = e.page(1, &mut render::Fonts::default()).unwrap();
        let mut v: Vec<_> = page.texts.iter().map(|t| format!("{} {:.0} {:.0} {:?}", t.shape.text, t.x, t.y, t.shape)).collect();
        v.sort();
        let foot = e.footer(1);
        (v, foot)
    };
    let name = "ppt/slides/slide2.xml";
    for (p, r) in [("", "b=\"1\""), ("", "sz=\"2400\""), ("", "u=\"dbl\""), ("", "cap=\"all\""), ("algn=\"r\"", ""), ("lvl=\"0\" marL=\"900000\"", ""), ("lvl=\"1\"", ""), ("", "")] {
        let own = super::tests::relayout(&b, &|f, x| {
            if f != name {
                return x;
            }
            let i = x.find("type=\"ftr\"").unwrap();
            let end = x[i..].find("</p:sp>").unwrap() + i;
            let foot = &x[i..end];
            let at = foot.find("<a:p>").unwrap() + 5;
            let t = "<a:t>Helios</a:t>";
            assert!(foot.contains(t), "{foot}");
            format!("{}{}<a:pPr {p}/><a:r><a:rPr lang=\"es-ES\" {r}/>{t}</a:r></a:p></p:txBody>{}", &x[..i], &foot[..at], &x[end..])
        });
        let odp = super::from_pptx(&own).unwrap();
        assert!(odp.warnings.is_empty(), "{:?}", odp.warnings);
        // With nothing of its own it is still that of the page.
        assert_eq!(part(&odp.bytes, "content.xml").contains("ro:place="), !(p.is_empty() && r.is_empty()), "{p} {r}");
        let back = super::to_pptx(&odp.bytes).unwrap().bytes;
        assert_eq!(seen(&back), seen(&own), "{p} {r}");
        assert!(part(&back, name).contains("type=\"ftr\""), "{p} {r}");
    }
}

/// The footer of a slide given another outline was a rectangle again when an ODP was opened.
#[test]
fn the_footer_of_one_slide_keeps_its_own_outline() {
    use presentation::edit::*;
    let mut e = Editor::blank();
    e.set_footer(&[0], &Footer { text: Some("Helios".into()), number: false, date: None }, false).unwrap();
    let name = "ppt/slides/slide1.xml";
    let own = super::tests::relayout(&e.bytes().unwrap(), &|f, x| {
        if f != name {
            return x;
        }
        let i = x.find("type=\"ftr\"").unwrap();
        let (a, b) = (x[i..].find("<p:spPr").unwrap() + i, x[i..].find("<p:txBody>").unwrap() + i);
        format!("{}<p:spPr><a:prstGeom prst=\"ellipse\"><a:avLst/></a:prstGeom></p:spPr>{}", &x[..a], &x[b..])
    });
    let odp = super::from_pptx(&own).unwrap();
    assert!(odp.warnings.is_empty(), "{:?}", odp.warnings);
    let back = part(&super::to_pptx(&odp.bytes).unwrap().bytes, name);
    let foot = back[..back.find("Helios").unwrap()].rsplit("<p:sp>").next().unwrap();
    assert!(foot.contains("prst=\"ellipse\"") && foot.contains("type=\"ftr\""), "{back}");
}

/// LibreOffice shows the name of the page in the field of its title.
#[test]
fn the_field_of_the_title_shows_it_in_libreoffice() {
    use presentation::edit::*;
    let mut e = Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    e.new_slide(Some(1), 1).unwrap();
    for i in 0..3 {
        let (_, v) = e.draw(i, &mut render::Fonts::default()).unwrap();
        let f = v.iter().find(|f| f.text.is_some()).unwrap();
        let body = f.text.as_ref().unwrap().body;
        let at = BodyPos::default();
        e.write(i, f.id, body, at, at, "Same  title", &[]).unwrap();
        if i > 0 {
            let id = e.insert_text_box(i, [100., 300., 600., 50.]).unwrap();
            e.insert_field(i, id, 0, at, at, TextField::Title, &[]).unwrap();
        }
    }
    let odp = super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let x = part(&odp, "content.xml");
    assert!(x.contains("draw:name=\"page1\"") && x.contains("draw:name=\"Same title\"") && x.contains("draw:name=\"Same title (2)\""), "{x}");
    // It is not a name of its own: with another title, the field follows it.
    let mut e = Editor::new(super::to_pptx(&odp).unwrap().bytes).unwrap();
    assert_eq!((1..3).map(|i| e.nombre_pagina(i)).collect::<Vec<_>>(), [None, None]);
}

/// With only the title slide, which has none, the footer is in the master, as LibreOffice has it, and
/// it is that of the slides that come after it once the ODP is opened again.
#[test]
fn an_odp_with_only_its_title_slide_keeps_the_footer_to_come() {
    use presentation::edit::{Editor, Footer, FooterDate};
    let texts = |e: &mut Editor, i: usize| e.page(i, &mut render::Fonts::default()).unwrap().texts.iter().map(|t| t.shape.text.clone()).collect::<Vec<_>>().join("|");
    let again = |e: &mut Editor| {
        let odp = super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
        (Editor::new(super::to_pptx(&odp).unwrap().bytes).unwrap(), odp)
    };
    let new = |e: &mut Editor, at: usize| {
        // The one with a title and contents.
        e.new_slide(Some(at), 1).unwrap()
    };
    for f in [
        Footer { date: Some(FooterDate::Fixed("May <3>".into())), number: true, text: Some("Helios".into()) },
        Footer { date: Some(FooterDate::Auto(3)), number: false, text: None },
        Footer { date: Some(FooterDate::Auto(12)), number: false, text: None },
        Footer { date: None, number: true, text: None },
        Footer { date: None, number: false, text: Some("Helios".into()) },
    ] {
        let mut e = Editor::blank();
        e.set_footer(&[0], &f, true).unwrap();
        let (mut e, odp) = again(&mut e);
        if f.text.is_some() {
            assert!(part(&odp, "styles.xml").contains("Helios") && !part(&odp, "content.xml").contains("Helios"));
        }
        assert_eq!((e.footer(0), e.footer_to_come()), (Footer::default(), f.clone()));
        // And once more, and to a PPTX.
        let (mut e, _) = again(&mut e);
        assert_eq!(e.footer_to_come(), f);
        assert!(!texts(&mut e, 0).contains("Helios"));
        let one = new(&mut e, 0);
        assert_eq!(e.footer(one), f);
        assert_eq!(texts(&mut e, one).contains("Helios"), f.text.is_some());
        // Those that come after the slides there are, too.
        let (mut e, _) = again(&mut e);
        let two = new(&mut e, 1);
        assert_eq!((e.footer(0), e.footer(two)), (Footer::default(), f.clone()));
    }
    // Asked for in the ODP, and taken away there.
    let (mut e, _) = again(&mut Editor::blank());
    let f = Footer { date: None, number: true, text: Some("Helios".into()) };
    e.set_footer(&[0], &f, true).unwrap();
    let (mut e, _) = again(&mut e);
    assert_eq!(e.footer_to_come(), f);
    e.set_footer(&[0], &Footer::default(), true).unwrap();
    let (mut e, odp) = again(&mut e);
    assert_eq!(e.footer_to_come(), Footer::default());
    assert!(!part(&odp, "styles.xml").contains("Helios"));
    let one = new(&mut e, 0);
    assert_eq!(e.footer(one), Footer::default());
}

/// The colours of a gradient that are of the theme are still of it, whichever way it runs.
#[test]
fn a_gradient_keeps_the_colours_of_the_theme() {
    let stops = r#"<a:gs pos="0"><a:schemeClr val="accent1"/></a:gs><a:gs pos="40000"><a:srgbClr val="12AB34"/></a:gs><a:gs pos="100000"><a:schemeClr val="accent2"><a:lumMod val="75000"/></a:schemeClr></a:gs>"#;
    for (way, turn) in [(r#"<a:lin ang="2700000" scaled="0"/>"#, ""), (r#"<a:path path="circle"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path>"#, ""), (r#"<a:lin ang="0" scaled="0"/>"#, " rot=\"5400000\" flipH=\"1\"")] {
        let mut q = ooxml::Package::from_bytes(presentation::edit::Editor::blank().bytes().unwrap()).unwrap();
        let name = "ppt/slides/slide1.xml";
        let x = String::from_utf8(q.part(name).unwrap()).unwrap();
        let sp = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"9\" name=\"g\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm{turn}><a:off x=\"900000\" y=\"900000\"/><a:ext cx=\"2000000\" cy=\"2000000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:gradFill rotWithShape=\"1\"><a:gsLst>{stops}</a:gsLst>{way}</a:gradFill></p:spPr></p:sp></p:spTree>");
        q.set(name, x.replacen("</p:spTree>", &sp, 1).into_bytes());
        let odp = super::from_pptx(&q.write().unwrap()).unwrap().bytes;
        assert_eq!(part(&odp, "styles.xml").matches(" ro:theme=").count(), 2);
        let back = super::to_pptx(&odp).unwrap().bytes;
        let x = part(&back, name);
        let list = x.split("<a:gsLst>").nth(1).unwrap().split("</a:gsLst>").next().unwrap();
        assert!(list.matches("schemeClr val=\"accent1\"").count() == 1 && list.matches("schemeClr val=\"accent2\"><a:lumMod val=\"75000\"/>").count() == 1 && list.contains("12AB34"), "{list}");
        // One that is seen as another colour is not that of the theme.
        let mut q = ooxml::Package::from_bytes(odp).unwrap();
        let s = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
        let i = s.find(" ro:theme=").unwrap() - 8;
        q.set("styles.xml", format!("{}#00ff00{}", &s[..i], &s[i + 7..]).into_bytes());
        let x = part(&super::to_pptx(&q.write().unwrap()).unwrap().bytes, name);
        assert!(x.contains("<a:srgbClr val=\"00FF00\"/>") && x.matches("<a:schemeClr val=\"accent").count() == 1, "{x}");
    }
}

/// What a slide has and a PPTX has no place for is said.
#[test]
fn what_is_lost_of_a_page_is_said() {
    let decl = r#"<presentation:footer-decl presentation:name="f1">Helios</presentation:footer-decl>"#;
    let page = |decl: &str, attributes: &str, shapes: &str, shown: &str| {
        let d = String::from_utf8(deck("", decl, attributes, shapes)).unwrap().replace("presentation:display-date-time=", &format!("presentation:display-footer=\"{shown}\" presentation:display-date-time="));
        super::to_pptx(d.as_bytes()).unwrap().warnings
    };
    let quoted = r#" presentation:use-footer-name="f1""#;
    let says = |v: &[String], w: &str| v.iter().any(|x| x.contains(w));
    let v = page(decl, quoted, "", "true");
    assert!(says(&v, "pie de las diapositivas"), "{v:?}");
    for v in [page(decl, quoted, "", "false"), page(decl, "", "", "true"), page("", "", "", "true")] {
        assert!(v.is_empty(), "{v:?}");
    }
    let v = page("", "", r#"<draw:page-thumbnail svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="4cm" draw:page-number="1"/>"#, "true");
    assert!(says(&v, "miniaturas"), "{v:?}");
    // That of its notes is not one of those.
    let v = page("", "", r#"<presentation:notes><draw:page-thumbnail svg:width="6cm" svg:height="4cm" draw:page-number="1"/></presentation:notes>"#, "true");
    assert!(v.is_empty(), "{v:?}");
}
