//! Values of slides that are not usual but are right: they are the same after saving, or what the format says
//! they are after a conversion.
use odf::slides::{from_pptx, to_pptx};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0""#;

/// A box with a word, whose style (over `base`) says `shape` of itself, `para` (with `stops`) of its paragraph
/// and `text` of its letters.
fn deck(base: &str, shape: &str, para: &str, stops: &str, text: &str) -> Vec<u8> {
    format!(
        r##"<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:styles><draw:stroke-dash draw:name="D" draw:style="rect" draw:dots1="3" draw:dots1-length="0.07cm" draw:distance="0.05cm"/><style:style style:name="base" style:family="graphic">{base}</style:style></office:styles><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="28cm" fo:page-height="21cm"/></style:page-layout><style:style style:name="g" style:family="graphic" style:parent-style-name="base"><style:graphic-properties {shape}/></style:style><style:style style:name="P" style:family="paragraph"><style:paragraph-properties {para}>{stops}</style:paragraph-properties></style:style><style:style style:name="T" style:family="text"><style:text-properties {text}/></style:style></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM1"/></office:master-styles><office:body><office:presentation><draw:page draw:name="p" draw:master-page-name="M"><draw:custom-shape draw:style-name="g" svg:x="2cm" svg:y="2cm" svg:width="9cm" svg:height="4cm"><text:p text:style-name="P"><text:span text:style-name="T">word</text:span></text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="rectangle" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 0 21600 0 0 Z N"/></draw:custom-shape></draw:page></office:presentation></office:body></office:document>"##
    )
    .into_bytes()
}
fn part(file: &[u8], name: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(file.to_vec()).unwrap().part(name).unwrap()).unwrap()
}
/// The slide in PPTX, and what says the look of the ODP that comes out of it.
fn both(odp: &[u8]) -> (String, String) {
    let p = to_pptx(odp).unwrap().bytes;
    let o = from_pptx(&p).unwrap().bytes;
    (part(&p, "ppt/slides/slide1.xml"), part(&o, "content.xml") + &part(&o, "styles.xml"))
}
fn has(x: &str, all: &[&str]) {
    for a in all {
        assert!(x.contains(a), "{a} in {x}");
    }
}

/// A line of no width is the thinnest one, as `w="0"`; it was one of 0.75 pt.
#[test]
fn the_thinnest_line_stays_so() {
    let (p, o) = both(&deck(r#"<style:graphic-properties svg:stroke-width="0.2cm"/>"#, r##"draw:stroke="solid" svg:stroke-width="0cm" svg:stroke-color="#ff0000""##, "", "", ""));
    has(&p, &["<a:ln w=\"0\""]);
    has(&o, &["svg:stroke-width=\"0cm\""]);
}
#[test]
fn letters_measured_in_other_units() {
    let big = r#"<style:text-properties fo:font-size="20pt"/>"#;
    for (size, sz) in [("1cm", "2835"), ("0.5in", "3600"), ("150%", "3000")] {
        let (p, _) = both(&deck(big, "", "", "", &format!("fo:font-size=\"{size}\"")));
        has(&p, &[&format!("sz=\"{sz}\"")]);
    }
}
#[test]
fn margins_said_together_or_as_a_part() {
    let base = r#"<style:paragraph-properties fo:margin-left="2cm" fo:margin-right="1cm" fo:margin-top="10pt"/>"#;
    let (p, _) = both(&deck(base, "", r#"fo:margin="0.5cm""#, "", ""));
    has(&p, &["marL=\"180000\"", "marR=\"180000\"", "<a:spcBef><a:spcPts val=\"1417\"/>"]);
    let (p, _) = both(&deck(base, "", r#"fo:margin-left="50%""#, "", ""));
    has(&p, &["marL=\"360000\""]);
    // None, over a style that has one.
    let (p, _) = both(&deck(base, "", r#"fo:margin-right="0cm""#, "", ""));
    assert!(!p.contains("marR=\"360000\""), "{p}");
    let (p, _) = both(&deck(r#"<style:paragraph-properties fo:line-height="130%"/>"#, "", r#"fo:line-height="normal""#, "", ""));
    has(&p, &["<a:lnSpc><a:spcPct val=\"100000\"/>"]);
}
/// Those that are not one of the kinds of OOXML went back as the nearest of them.
#[test]
fn dashes_come_back_as_they_were() {
    let (_, o) = both(&deck("", r##"draw:stroke="dash" draw:stroke-dash="D" svg:stroke-width="0.05cm" svg:stroke-color="#ff0000""##, "", "", ""));
    has(&o, &["draw:dots1=\"3\" draw:dots1-length=\"0.07cm\" draw:distance=\"0.05cm\""]);
}
#[test]
fn what_fills_a_tab_comes_back() {
    let stops = r#"<style:tab-stops><style:tab-stop style:position="3cm" style:leader-style="dotted" style:leader-text="."/><style:tab-stop style:position="5cm" style:type="char" style:char="."/><style:tab-stop style:position="7cm" style:type="right"/></style:tab-stops>"#;
    let (p, o) = both(&deck("", "", "", stops, ""));
    has(&p, &["<a:tab pos=\"1080000\" algn=\"l\"/>", "algn=\"dec\""]);
    has(&o, &["style:leader-style=\"dotted\" style:leader-text=\".\"", "style:type=\"char\" style:char=\".\"", "style:position=\"7cm\" style:type=\"right\"/>"]);
    // A text without a style fills nothing, as in LibreOffice.
    let (p, _) = both(&deck("", "", "", &stops.replace("style:leader-style=\"dotted\" ", ""), ""));
    assert!(!p.contains("1080000 ."), "{p}");
}
/// What the letters say that they do not have, over a style that has it.
#[test]
fn letters_without_what_their_style_has() {
    let base = r#"<style:text-properties fo:text-shadow="1pt 1pt" style:text-line-through-style="solid" style:text-line-through-type="double" style:text-position="30% 60%"/>"#;
    let (p, o) = both(&deck(base, "", "", "", r#"fo:text-shadow="none" style:text-line-through-style="solid" style:text-line-through-type="single" style:text-position="0% 100%""#));
    let run = p.split("<a:r>").nth(1).unwrap().split("</a:r>").next().unwrap();
    has(run, &["<a:effectLst></a:effectLst>", "strike=\"sngStrike\""]);
    assert!(!run.contains("baseline"), "{run}");
    has(&o, &["style:text-line-through-type=\"single\"", "style:text-position=\"0% 100%\""]);
}
/// Each thing said of a line is of its own: the rest is that of the style.
#[test]
fn a_part_of_an_underline_leaves_the_rest() {
    let base = r##"<style:text-properties style:text-underline-style="dotted" style:text-underline-type="single" style:text-underline-width="bold" style:text-underline-color="#0000ff" style:text-line-through-style="solid" style:text-line-through-type="double"/>"##;
    let run = |text: &str| both(&deck(base, "", "", "", text)).0.split("<a:r>").nth(1).unwrap().split("</a:r>").next().unwrap().to_string();
    has(&run(r##"style:text-underline-color="#ff0000" style:text-line-through-type="single""##), &["u=\"dottedHeavy\"", "strike=\"sngStrike\"", "<a:uFill><a:solidFill><a:srgbClr val=\"FF0000\"/>"]);
    has(&run(r#"style:text-underline-style="wave""#), &["u=\"wavyHeavy\"", "strike=\"dblStrike\"", "0000FF"]);
    let plain = run(r#"style:text-underline-color="font-color" style:text-underline-width="auto""#);
    assert!(plain.contains("u=\"dotted\"") && !plain.contains("0000FF"), "{plain}");
}
/// LibreOffice looks at the settings for how far a tab goes, and at a property of its own for a paragraph.
#[test]
fn tabs_go_as_far_as_they_say() {
    let odp = String::from_utf8(deck("", "", r#"loext:tab-stop-distance="4cm""#, "", "")).unwrap().replacen("<office:document ", r#"<office:document xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0" "#, 1);
    let all = |settings: &str| to_pptx(odp.replacen("<office:styles>", &format!("{settings}<office:styles>"), 1).as_bytes()).unwrap().bytes;
    let p = all("");
    // The 1.25 cm of LibreOffice, and not the inch of PowerPoint.
    has(&part(&p, "ppt/presentation.xml"), &["<a:lvl1pPr defTabSz=\"450000\"", "<a:lvl2pPr defTabSz=\"450000\""]);
    has(&part(&p, "ppt/slideMasters/slideMaster1.xml"), &["defTabSz=\"450000\""]);
    has(&part(&p, "ppt/slides/slide1.xml"), &["defTabSz=\"1440000\""]);
    let o = from_pptx(&p).unwrap().bytes;
    has(&part(&o, "settings.xml"), &["\"DefaultTabStop\" config:type=\"int\">1250<"]);
    has(&part(&o, "content.xml"), &["loext:tab-stop-distance=\"4cm\""]);
    let p = all(r#"<office:settings><config:config-item-set config:name="ooo:configuration-settings"><config:config-item config:name="DefaultTabStop" config:type="int">2000</config:config-item></config:config-item-set></office:settings>"#);
    has(&part(&p, "ppt/presentation.xml"), &["<a:lvl1pPr defTabSz=\"720000\""]);
}
/// In columns from right to left, what is above for the letters is at the right of the shape.
#[test]
fn text_in_columns_goes_to_its_side() {
    for (side, up, anchor) in [("right", "top", "anchor=\"t\""), ("center", "top", "anchor=\"ctr\""), ("left", "middle", "anchor=\"b\" anchorCtr=\"1\"")] {
        let shape = format!("draw:textarea-horizontal-align=\"{side}\" draw:textarea-vertical-align=\"{up}\"");
        let b = String::from_utf8(deck("", &shape, "", "", "")).unwrap().replacen(&format!("{shape}/>"), &format!("{shape}/><style:paragraph-properties style:writing-mode=\"tb-rl\"/>"), 1);
        let (p, o) = both(b.as_bytes());
        let body = p.split("<a:bodyPr").nth(1).unwrap().split('>').next().unwrap();
        assert!(body.contains("vert=\"eaVert\"") && body.contains(anchor) && (up == "middle") == body.contains("anchorCtr"), "{side}: {body}");
        has(&o, &[&shape.replace(" draw:textarea-v", "\u{0}").split('\u{0}').next().unwrap(), &format!("draw:textarea-vertical-align=\"{up}\"")]);
    }
}
/// Parts of parts of a margin and of a size, as big as they can be said.
#[test]
fn parts_without_measure_are_not_believed() {
    let base = r#"<style:paragraph-properties fo:margin="9000cm" fo:text-indent="-9000cm"/><style:text-properties fo:font-size="4000pt"/>"#;
    for v in ["99999999999999999999999999999999999999%", "-99999999999999999999999999999999999999%", "nan%", "inf%"] {
        let (p, _) = both(&deck(base, "", &format!("fo:margin=\"{v}\" fo:text-indent=\"{v}\""), "<style:tab-stop style:position=\"1cm\"/>", &format!("fo:font-size=\"{v}\"")));
        assert!(!p.contains("9223372036854775807") && !p.contains("NaN"), "{v}: {p}");
        presentation_opens(&deck(base, "", &format!("fo:margin=\"{v}\""), "", ""));
    }
}
fn presentation_opens(odp: &[u8]) {
    let p = to_pptx(odp).unwrap().bytes;
    assert!(from_pptx(&p).is_ok());
}
