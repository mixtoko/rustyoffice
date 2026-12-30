//! What each feature of a slide is in ODP, as LibreOffice reads it, and that it comes back.
use super::drawing_tests::part;
use super::tests::relayout;

const RECT: &str = r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#;
const PLACE: &str = r#"<a:xfrm><a:off x="360000" y="360000"/><a:ext cx="3600000" cy="1800000"/></a:xfrm>"#;

fn deck(shapes: &str) -> Vec<u8> {
    let b = presentation::edit::Editor::blank().bytes().unwrap();
    relayout(&b, &|n, x| {
        if n != "ppt/slides/slide1.xml" {
            return x;
        }
        let at = x.find("</p:spTree>").unwrap();
        format!("{}{shapes}{}", &x[..at], &x[at..])
    })
}
/// The slide in ODP (its content and its styles) and back in PPTX.
fn both(shapes: &str) -> (String, String) {
    let o = super::from_pptx(&deck(shapes)).unwrap().bytes;
    let odp = part(&o, "content.xml") + &part(&o, "styles.xml");
    (odp, part(&super::to_pptx(&o).unwrap().bytes, "ppt/slides/slide1.xml"))
}
fn shape(cnv: &str, pr: &str, body: &str, content: &str) -> String {
    format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="7" name="S"{cnv}/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{PLACE}{pr}</p:spPr><p:txBody><a:bodyPr{body}/><a:lstStyle/><a:p>{content}</a:p></p:txBody></p:sp>"#)
}
fn letters(rpr: &str) -> String {
    shape("", RECT, "", &format!("<a:r>{rpr}<a:t>Words here</a:t></a:r>"))
}
/// Each of these is in the ODP and in the PPTX that comes back.
fn kept(shapes: &str, odp: &[&str], pptx: &[&str]) {
    let (o, p) = both(shapes);
    for x in odp {
        assert!(o.contains(x), "{x} not in the ODP: {o}");
    }
    for x in pptx {
        assert!(p.contains(x), "{x} did not come back: {p}");
    }
}

#[test]
fn the_fill_of_a_group_is_that_of_its_shapes() {
    let inside = shape("", &format!("{RECT}<a:grpFill/>"), "", "");
    let g = format!(r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="9" name="G"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="4000000" cy="4000000"/><a:chOff x="0" y="0"/><a:chExt cx="4000000" cy="4000000"/></a:xfrm><a:solidFill><a:srgbClr val="12AB34"/></a:solidFill></p:grpSpPr>{inside}</p:grpSp>"#);
    kept(&g, &["draw:fill-color=\"#12ab34\""], &["<a:srgbClr val=\"12AB34\""]);
}

/// As those that PowerPoint's Designer puts under a slide: they have the colour of the background, not that of their style.
#[test]
fn a_shape_filled_with_the_background_has_its_colour() {
    let style = r#"</p:spPr><p:style><a:lnRef idx="0"><a:srgbClr val="AB12CD"/></a:lnRef><a:fillRef idx="1"><a:srgbClr val="AB12CD"/></a:fillRef><a:effectRef idx="0"><a:srgbClr val="AB12CD"/></a:effectRef><a:fontRef idx="minor"><a:srgbClr val="AB12CD"/></a:fontRef></p:style>"#;
    let s = shape("", RECT, "", "").replacen("</p:spPr>", style, 1);
    let odp = |bg: &str, s: &str| {
        let b = relayout(&deck(s), &|n, x| if n == "ppt/slides/slide1.xml" { x.replacen("<p:cSld>", &format!("<p:cSld>{bg}"), 1) } else { x });
        part(&super::from_pptx(&b).unwrap().bytes, "content.xml")
    };
    let bg = r#"<p:bg><p:bgPr><a:solidFill><a:srgbClr val="12AB34"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>"#;
    let with = s.replacen("<p:sp>", r#"<p:sp useBgFill="1">"#, 1);
    let (plain, own) = (odp(bg, &s), odp(bg, &with));
    assert!(plain.contains("draw:fill-color=\"#ab12cd\""), "{plain}");
    assert!(!own.contains("draw:fill-color=\"#ab12cd\"") && own.matches("draw:fill-color=\"#12ab34\"").count() > plain.matches("draw:fill-color=\"#12ab34\"").count(), "{own}");
}

#[test]
fn hidden_shapes_and_groups_stay_hidden() {
    kept(&shape(r#" hidden="1""#, RECT, "", ""), &["draw:name=\"S\" drawooo:display=\"none\""], &["name=\"S\" hidden=\"1\""]);
    let g = format!(r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="9" name="G" hidden="1"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{}</p:grpSp>"#, shape("", RECT, "", ""));
    // LibreOffice only looks at that of the shapes; coming back it is only the group's.
    kept(&g, &["draw:name=\"G\" drawooo:display=\"none\"", "draw:name=\"S\" drawooo:display=\"none\""], &["name=\"G\" hidden=\"1\"", "name=\"S\"/>"]);
}

#[test]
fn a_gradient_fades_stop_by_stop() {
    let stop = |at: u32, c: &str, a: u32| format!(r#"<a:gs pos="{at}"><a:srgbClr val="{c}"><a:alpha val="{a}"/></a:srgbClr></a:gs>"#);
    let f = |stops: String| format!(r#"{RECT}<a:gradFill><a:gsLst>{stops}</a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>"#);
    let s = shape("", &f(stop(0, "FF0000", 100_000) + &stop(100_000, "0000FF", 20_000)), "", "");
    kept(&s, &["draw:opacity-name=\"Transparencia1\"", "svg:stop-opacity=\"0.2\""], &["FF0000", "<a:srgbClr val=\"0000FF\"><a:alpha val=\"20000\"/>"]);
    // The same all over: the plain attribute.
    kept(&shape("", &f(stop(0, "FF0000", 50_000) + &stop(100_000, "0000FF", 50_000)), "", ""), &["draw:opacity=\"50%\""], &["<a:alpha val=\"50000\"/>"]);
}

#[test]
fn letters_keep_what_they_look_like() {
    kept(&letters(r#"<a:rPr><a:solidFill><a:srgbClr val="AA0000"><a:alpha val="40000"/></a:srgbClr></a:solidFill></a:rPr>"#), &["loext:opacity=\"40%\""], &["AA0000\"><a:alpha val=\"40000\"/>"]);
    kept(&letters(r#"<a:rPr><a:ln w="9525"><a:solidFill><a:srgbClr val="AA0011"/></a:solidFill></a:ln><a:noFill/></a:rPr>"#), &["style:text-outline=\"true\"", "fo:color=\"#aa0011\""], &["<a:ln w=\"9525\"><a:solidFill><a:srgbClr val=\"AA0011\"/></a:solidFill></a:ln><a:noFill/>"]);
    kept(&letters(r#"<a:rPr><a:effectLst><a:outerShdw blurRad="1" dist="1" dir="0"><a:srgbClr val="000000"/></a:outerShdw></a:effectLst></a:rPr>"#), &["fo:text-shadow=\"1pt 1pt\""], &["<a:outerShdw"]);
    kept(&letters(r#"<a:rPr><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="AA0022"/></a:gs><a:gs pos="100000"><a:srgbClr val="FFFFFF"/></a:gs></a:gsLst></a:gradFill></a:rPr>"#), &["fo:color=\"#aa0022\""], &["AA0022"]);
    for u in ["words", "dottedHeavy", "dashLong", "dotDotDashHeavy", "wavyDbl", "wavyHeavy", "sng", "dbl", "heavy"] {
        kept(&letters(&format!("<a:rPr u=\"{u}\"/>")), &[], &[&format!("u=\"{u}\"")]);
    }
}

#[test]
fn other_scripts_have_their_own_size() {
    let s = shape("", RECT, "", r#"<a:r><a:rPr sz="3300" b="1"><a:latin typeface="Carlito"/><a:ea typeface="Noto Sans CJK JP"/></a:rPr><a:t>漢字</a:t></a:r>"#);
    let (o, _) = both(&s);
    for x in ["style:font-size-asian=\"33pt\"", "style:font-weight-asian=\"bold\"", "style:font-family-asian=\"'Noto Sans CJK JP'\"", "style:font-size-complex=\"33pt\""] {
        assert!(o.contains(x), "{x}: {o}");
    }
    assert!(!both(&letters("<a:rPr sz=\"3300\"/>")).0.contains("size-asian"));
}

#[test]
fn an_outline_with_formulas_and_its_text() {
    let g = r#"<a:custGeom><a:avLst><a:gd name="a" fmla="val 25000"/></a:avLst><a:gdLst><a:gd name="x1" fmla="*/ w a 100000"/></a:gdLst><a:ahLst/><a:cxnLst/><a:rect l="x1" t="t" r="r" b="vc"/><a:pathLst><a:path><a:moveTo><a:pt x="x1" y="t"/></a:moveTo><a:lnTo><a:pt x="r" y="vc"/></a:lnTo><a:lnTo><a:pt x="x1" y="b"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom>"#;
    let s = shape("", g, "", "<a:r><a:t>a</a:t></a:r>");
    kept(&s, &["svg:viewBox=\"0 0 10000 5000\" draw:text-areas=\"2500 0 10000 2500\"", "M 2500 0 L 10000 2500 L 2500 5000"], &["fmla=\"*/ w 25000 100000\"", "fmla=\"*/ h 50000 100000\"", "l=\"wa\" t=\"ha\" r=\"we\" b=\"he\""]);
}

#[test]
fn lines_with_their_ends_and_dashes() {
    let line = |x: &str| shape("", &format!(r#"{RECT}<a:ln w="38100" cap="rnd"><a:solidFill><a:srgbClr val="010203"/></a:solidFill>{x}</a:ln>"#), "", "");
    for d in super::model::DASHES {
        kept(&line(&format!("<a:prstDash val=\"{}\"/>", d.1)), &[], &[&format!("<a:prstDash val=\"{}\"/>", d.1)]);
    }
    kept(&line(r#"<a:bevel/><a:headEnd type="triangle" w="sm" len="sm"/><a:tailEnd type="triangle" w="lg" len="lg"/>"#), &["svg:stroke-linecap=\"round\"", "draw:stroke-linejoin=\"bevel\""], &["cap=\"rnd\"", "<a:bevel/>", "<a:headEnd type=\"triangle\" w=\"sm\" len=\"sm\"/>", "<a:tailEnd type=\"triangle\" w=\"lg\" len=\"lg\"/>"]);
    kept(&line(r#"<a:custDash><a:ds d="300000" sp="100000"/><a:ds d="100000" sp="100000"/></a:custDash>"#), &[], &["sysDashDot"]);
    // With lengths of its own, in hundredths of its width; without a gap it is a line.
    let own = |d: u32, sp: u32| format!("<a:custDash><a:ds d=\"{d}\" sp=\"{sp}\"/></a:custDash>");
    for (d, sp) in [(600_000, 250_000), (50_000, 1_250_000)] {
        kept(&line(&own(d, sp)), &[&format!("draw:dots1-length=\"{}%\" draw:distance=\"{}%\"", d / 1000, sp / 1000)], &[&own(d, sp)]);
    }
}

#[test]
fn cells_with_borders_and_turned_text() {
    let b = r#"<a:lnL w="19050"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill><a:prstDash val="dash"/></a:lnL>"#;
    let t = format!(r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="T"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="3600000" cy="7200000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr/><a:tblGrid><a:gridCol w="3600000"/></a:tblGrid><a:tr h="720000"><a:tc><a:txBody><a:bodyPr/><a:p><a:r><a:t>a</a:t></a:r></a:p></a:txBody><a:tcPr vert="vert270">{b}</a:tcPr></a:tc></a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#);
    // The frame is as tall as its rows: LibreOffice would stretch them.
    kept(&t, &["fo:border-left=\"0.75pt dashed #c00000\"", "style:rotation-angle=\"90\"", "svg:height=\"2cm\""], &["vert=\"vert270\"", "<a:prstDash val=\"dash\"/>", "{2D5ABB26-0587-4C30-8999-92F81FD0307C}"]);
    // In one that is taller, its rows are stretched.
    let taller = relayout(&super::from_pptx(&deck(&t)).unwrap().bytes, &|n, x| if n == "content.xml" { x.replace("svg:height=\"2cm\"", "svg:height=\"5cm\"") } else { x });
    assert!(part(&super::to_pptx(&taller).unwrap().bytes, "ppt/slides/slide1.xml").contains("<a:tr h=\"1800000\""));
    let d = t.replace("lnL", "lnTlToBr");
    assert!(super::from_pptx(&deck(&d)).unwrap().warnings.iter().any(|w| w.contains("diagonales")));
    assert!(super::from_pptx(&deck(&t)).unwrap().warnings.is_empty());
    // Before, the width was written as it is: those files do not get thicker lines.
    let odp = super::from_pptx(&deck(&t)).unwrap().bytes;
    let old = relayout(&odp, &|n, x| if n == "meta.xml" { x.replace(&format!("RustyOffice/{}<", env!("CARGO_PKG_VERSION")), "RustyOffice<") } else { x });
    let width = |b: &[u8]| part(&super::to_pptx(b).unwrap().bytes, "ppt/slides/slide1.xml").split("<a:lnL w=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    assert_eq!((width(&odp), width(&old)), ("19050".into(), "9525".into()));
}
/// Thousands of gradients, all different, in one slide.
#[test]
fn many_gradients() {
    let one = |k: u32| shape("", &format!(r#"{RECT}<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="{k:06X}"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"><a:alpha val="20000"/></a:srgbClr></a:gs></a:gsLst><a:lin ang="{}" scaled="0"/></a:gradFill>"#, k * 100), "", "");
    let b = deck(&(1..=20_000).map(one).collect::<String>());
    let t = testdir::CpuTimer::start();
    let x = part(&super::from_pptx(&b).unwrap().bytes, "styles.xml");
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    assert!(x.contains("draw:name=\"Degradado20000\""));
}

#[test]
fn paragraphs_and_boxes() {
    kept(&shape("", RECT, "", r#"<a:pPr marR="720000"/><a:r><a:t>a</a:t></a:r>"#), &["fo:margin-right=\"2cm\""], &["marR=\"720000\""]);
    kept(&shape("", &format!("{RECT}<a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill>"), r#" rot="2700000" anchorCtr="1""#, "<a:r><a:t>a</a:t></a:r>"), &["draw:text-rotate-angle=\"-45\"", "draw:textarea-horizontal-align=\"center\""], &["rot=\"2700000\"", "anchorCtr=\"1\""]);
    let turned = shape("", &format!("{RECT}<a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill>"), r#" upright="1""#, "<a:r><a:t>a</a:t></a:r>").replace("<a:xfrm>", "<a:xfrm rot=\"5400000\">");
    kept(&shape("", RECT, r#" vert="wordArtVert""#, "<a:r><a:t>a</a:t></a:r>"), &["loext:writing-mode=\"tb-rl90\""], &["vert=\"wordArtVert\""]);
    // LibreOffice looks for it among what is drawn, and only in shapes, not in boxes of text.
    for (way, odf) in [("vert", "tb-rl90"), ("vert270", "bt-lr")] {
        kept(&shape("", RECT, &format!(" vert=\"{way}\""), "<a:r><a:t>a</a:t></a:r>"), &["<draw:custom-shape", &format!("loext:writing-mode=\"{odf}\"")], &[&format!("vert=\"{way}\"")]);
        // It makes one that grows with its text too low, and breaks its words.
        let grows = shape("", RECT, &format!(" vert=\"{way}\""), "<a:r><a:t>a</a:t></a:r>").replace("<a:lstStyle", "<a:spAutoFit/><a:lstStyle").replacen("/><a:spAutoFit/>", "><a:spAutoFit/></a:bodyPr>", 1);
        kept(&grows, &["draw:auto-grow-height=\"false\""], &["<a:spAutoFit/>"]);
    }
    kept(&turned, &["draw:text-rotate-angle=\"90\""], &["upright=\"1\""]);
}

#[test]
fn a_master_says_what_powerpoint_takes_for_granted() {
    let o = super::from_pptx(&deck("")).unwrap().bytes;
    let x = part(&o, "styles.xml");
    let title = &x[x.find("-title\" style:display-name").unwrap()..];
    let title = &title[..title.find("</style:style>").unwrap()];
    assert!(title.contains("fo:padding-left=\"0.254cm\"") && title.contains("fo:font-family"), "{title}");
}

#[test]
fn the_space_around_the_text_that_no_style_says() {
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;
    let d = |own: &str| format!(r#"<office:document {ns} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:styles><style:style style:name="p" style:family="graphic"><style:graphic-properties fo:padding-top="1cm" fo:padding-left="1cm"/></style:style><style:style style:name="q" style:family="graphic"/></office:styles><office:automatic-styles><style:style style:name="g" style:family="graphic"{own}</style:style></office:automatic-styles><office:master-styles/><office:body><office:presentation><draw:page><draw:rect draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="9cm" svg:height="9cm"><text:p>a</text:p></draw:rect></draw:page></office:presentation></office:body></office:document>"#);
    let read = |x: String| part(&super::to_pptx(x.as_bytes()).unwrap().bytes, "ppt/slides/slide1.xml");
    let slide = |own: &str| read(d(own));
    assert!(slide(r#" style:parent-style-name="q">"#).contains("lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\""));
    // With no named style it has the standard one: that of the file, or that of LibreOffice.
    assert!(slide(">").contains("lIns=\"90000\" tIns=\"45000\" rIns=\"90000\" bIns=\"45000\""));
    assert!(read(d(">").replace("style:name=\"p\"", "style:name=\"standard\"")).contains("lIns=\"360000\" tIns=\"360000\" rIns=\"0\" bIns=\"0\""));
    // One side here and the others where they are said.
    assert!(slide(r#" style:parent-style-name="p"><style:graphic-properties fo:padding-left="0.5cm"/>"#).contains("lIns=\"180000\" tIns=\"360000\" rIns=\"0\" bIns=\"0\""));
}

#[test]
fn dates_and_times_keep_their_format() {
    let f = |n: u8| letters("").replace("<a:r><a:t>Words here</a:t></a:r>", &format!("<a:fld id=\"{{1D8BD707-D9CF-40AE-B4C6-C98DA3205C09}}\" type=\"datetime{n}\"><a:t>now</a:t></a:fld>"));
    kept(&f(3), &["<text:date style:data-style-name=\"Fecha3\"", "<number:date-style style:name=\"Fecha3\"><number:day/><number:text>. </number:text><number:month number:style=\"long\" number:textual=\"true\"/>"], &["type=\"datetime3\""]);
    kept(&f(13), &["<text:time style:data-style-name=\"Hora13\"", "<number:am-pm/>"], &["type=\"datetime13\""]);
}

/// A presentation of three slides with sections and a slide that only goes on by itself.
#[test]
fn sections_and_how_a_slide_goes_on() {
    let mut e = presentation::edit::Editor::blank();
    e.new_slide(Some(0), 0).unwrap();
    e.new_slide(Some(1), 0).unwrap();
    let b = e.bytes().unwrap();
    let ids: Vec<String> = part(&b, "ppt/presentation.xml").split("<p:sldId ").skip(1).map(|x| x.split('"').nth(1).unwrap().to_string()).collect();
    let b = relayout(&b, &|n, x| match n {
        "ppt/presentation.xml" => {
            let l = |k: usize| format!("<p14:sldId id=\"{}\"/>", ids[k]);
            let s = format!("<p:ext uri=\"{{521415D9-36F7-43E2-AB2F-B90AF26B5E84}}\"><p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\"><p14:section name=\"One &amp; two\" id=\"{{A}}\"><p14:sldIdLst>{}{}</p14:sldIdLst></p14:section><p14:section name=\"Last\" id=\"{{B}}\"><p14:sldIdLst>{}</p14:sldIdLst></p14:section></p14:sectionLst></p:ext>", l(0), l(1), l(2));
            if x.contains("</p:extLst>") { x.replacen("</p:extLst>", &(s + "</p:extLst>"), 1) } else { x.replacen("</p:presentation>", &format!("<p:extLst>{s}</p:extLst></p:presentation>"), 1) }
        }
        "ppt/slides/slide1.xml" => x.replacen("</p:sld>", "<p:transition advClick=\"0\" advTm=\"2000\"><p:gallery/></p:transition></p:sld>", 1),
        _ => x,
    });
    let o = super::from_pptx(&b).unwrap();
    assert!(o.warnings.iter().any(|w| w.contains("transiciones")), "{:?}", o.warnings);
    let back = super::to_pptx(&o.bytes).unwrap().bytes;
    let p = part(&back, "ppt/presentation.xml");
    assert!(p.contains("<p14:section name=\"One &amp; two\"") && p.contains("<p14:sldId id=\"256\"/><p14:sldId id=\"257\"/></p14:sldIdLst></p14:section><p14:section name=\"Last\""), "{p}");
    assert!(part(&back, "ppt/slides/slide1.xml").contains("advClick=\"0\" advTm=\"2000\""));
    // For LibreOffice, by the names of the slides, which it needs. They are not theirs here.
    let c = part(&o.bytes, "content.xml");
    let list = c.split("<loext:section-list>").nth(1).unwrap();
    assert!(list.starts_with("<loext:section loext:name=\"One &amp; two\"") && list.contains("<loext:section-slide loext:name=\"Slide 2\"/></loext:section><loext:section loext:name=\"Last\"") && list.contains("<loext:section-slide loext:name=\"Slide 3\"/></loext:section></loext:section-list>"), "{list}");
    assert!(c.contains("draw:name=\"Slide 3\"") && c.matches(" ro:title=").count() == 3);
    assert!(!part(&back, "ppt/slides/slide3.xml").contains("Slide 3"));
    // Saved by LibreOffice, in its language, with the slides before the first section in none.
    let q = relayout(&o.bytes, &|n, x| match n {
        "content.xml" => {
            let mut x = x.replace(" ro:section=\"One &amp; two\"", "").replace(" ro:section=\"Last\"", "");
            for k in 1..4 {
                x = x.replace(&format!(" ro:title=\"Slide {k}\""), "").replace(&format!("draw:name=\"Slide {k}\""), &format!("draw:name=\"page{k}\"")).replace(&format!("loext:name=\"Slide {k}\""), &format!("loext:name=\"Diapositiva {k}\""));
            }
            x.replace("<loext:section-slide loext:name=\"Diapositiva 1\"/>", "")
        }
        _ => x,
    });
    let p = part(&super::to_pptx(&q).unwrap().bytes, "ppt/presentation.xml");
    assert!(p.contains("<p14:section name=\"One &amp; two\"") && p.contains("<p14:sldId id=\"257\"/></p14:sldIdLst></p14:section><p14:section name=\"Last\"") && p.contains("<p14:sldId id=\"256\"/></p14:sldIdLst></p14:section>"), "{p}");
}

fn connector(prst: &str, at: &str, adjust: &str, ends: &str) -> String {
    format!(r#"<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="20" name="C"/><p:cNvCxnSpPr>{ends}</p:cNvCxnSpPr><p:nvPr/></p:nvCxnSpPr><p:spPr><a:xfrm{at}><a:off x="4000000" y="2000000"/><a:ext cx="2000000" cy="1000000"/></a:xfrm><a:prstGeom prst="{prst}"><a:avLst>{adjust}</a:avLst></a:prstGeom><a:ln w="12700"/></p:spPr></p:cxnSp>"#)
}

#[test]
fn connectors_keep_their_way() {
    let g = |n: u32, v: i32| format!("<a:gd name=\"adj{n}\" fmla=\"val {v}\"/>");
    for (prst, at, adjust) in [("bentConnector2", "", String::new()), ("bentConnector4", " rot=\"5400000\" flipV=\"1\"", g(1, 20000) + &g(2, 130000)), ("bentConnector5", " flipH=\"1\"", g(1, -20000) + &g(2, 40000) + &g(3, 120000)), ("curvedConnector4", " rot=\"16200000\"", g(1, 10) + &g(2, 20)), ("bentConnector3", " rot=\"10800000\"", g(1, 30000))] {
        let (o, p) = both(&connector(prst, at, &adjust, ""));
        assert!(o.contains(&format!("ro:route=\"{prst} ")), "{o}");
        let c = &p[p.find("<p:cxnSp>").unwrap()..];
        assert!(c.contains(&format!("<a:xfrm{at}>")) && c.contains(&format!("prst=\"{prst}\"")) && c.contains("x=\"4000") | c.contains("x=\"3999") && c.contains("<a:ext cx=\"200") | c.contains("<a:ext cx=\"199"), "{c}");
        for a in adjust.split("/>").filter(|a| !a.is_empty()) {
            assert!(c.contains(a), "{a}: {c}");
        }
    }
    assert!(!both(&connector("bentConnector3", "", "", "")).0.contains("ro:route"));
}

#[test]
fn connectors_join_a_round_shape_where_they_did() {
    let round = shape("", r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#, "", "");
    let to = |k: u32| round.clone() + &connector("straightConnector1", "", "", &format!("<a:stCxn id=\"7\" idx=\"{k}\"/>"));
    // Down: 4 of 8 there, 2 of 4 in ODF.
    kept(&to(4), &["draw:start-glue-point=\"2\""], &["idx=\"4\""]);
    kept(&to(6), &["draw:start-glue-point=\"1\""], &["idx=\"6\""]);
    // Between two sides it is a point of the shape.
    kept(&to(5), &["draw:start-glue-point=\"4\"", "<draw:glue-point draw:id=\"4\" svg:x=\"3.536cm\" svg:y=\"3.536cm\"/>", "draw:glue-points=\""], &["idx=\"5\""]);
}

/// A subtitle has no bullets, neither in its first level nor in the ones it is moved to.
#[test]
fn a_subtitle_has_no_bullets_in_any_level() {
    let o = super::from_pptx(&presentation::edit::Editor::blank().bytes().unwrap()).unwrap().bytes;
    let l = part(&super::to_pptx(&o).unwrap().bytes, "ppt/slideLayouts/slideLayout1.xml");
    let l = l.split("type=\"subTitle\"").nth(1).unwrap();
    for i in 1..10 {
        let level = l.split(&format!("<a:lvl{i}pPr")).nth(1).unwrap_or_else(|| panic!("{i}: {l}")).split("</a:lvl").next().unwrap();
        assert!(level.contains("<a:buNone/>") && level.contains("algn=\"ctr\"") && level.contains("indent=\"0\""), "{i}: {level}");
    }
}

/// A fontwork that only has a field, such as the date, is painted as the field was.
#[test]
fn a_field_paints_its_fontwork() {
    let paint = r#"<a:rPr lang="es-ES"><a:ln w="12700"><a:solidFill><a:srgbClr val="112233"/></a:solidFill></a:ln><a:solidFill><a:srgbClr val="C9211E"/></a:solidFill></a:rPr>"#;
    let field = format!(r#"<a:fld id="{{1D8BD707-D9CF-40AE-B4C6-C98DA3205C09}}" type="datetime1">{paint}<a:t>1/1/2026</a:t></a:fld>"#);
    let art = shape("", RECT, "", &field).replace("<a:bodyPr/>", r#"<a:bodyPr><a:prstTxWarp prst="textCircle"><a:avLst/></a:prstTxWarp></a:bodyPr>"#);
    kept(&art, &["draw:fill-color=\"#c9211e\"", "svg:stroke-color=\"#112233\""], &["<a:srgbClr val=\"C9211E\"/>", "<a:srgbClr val=\"112233\"/>"]);
}

/// The words of a line stay in its middle whatever the side of their paragraph.
#[test]
fn the_text_of_a_line_stays_in_its_middle() {
    let line = |side: &str| shape("", r#"<a:prstGeom prst="line"><a:avLst/></a:prstGeom>"#, r#" wrap="none" anchorCtr="1""#, &format!(r#"<a:pPr algn="{side}"/><a:r><a:t>Words here</a:t></a:r>"#));
    for side in ["l", "ctr", "r"] {
        kept(&line(side), &["Words here"], &["anchorCtr=\"1\"", "wrap=\"none\"", &format!("algn=\"{side}\"")]);
    }
}

#[test]
fn a_group_gradient_goes_across_its_shapes() {
    let half = |x: u32| format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{0}" name="H"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="0"/><a:ext cx="1000000" cy="1000000"/></a:xfrm>{RECT}<a:grpFill/></p:spPr></p:sp>"#, x / 1000 + 5);
    let g = format!(r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="4" name="G"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="2000000" cy="1000000"/><a:chOff x="0" y="0"/><a:chExt cx="2000000" cy="1000000"/></a:xfrm><a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="000000"/></a:gs><a:gs pos="100000"><a:srgbClr val="FEFEFE"/></a:gs></a:gsLst><a:lin ang="0" scaled="0"/></a:gradFill></p:grpSpPr>{}{}</p:grpSp>"#, half(0), half(1_000_000));
    let (o, p) = both(&g);
    assert!(o.contains("#7f7f7f"), "{o}");
    // Coming back it is that of the group again.
    let stops: Vec<&str> = p.split("<a:gs pos=").skip(1).map(|x| x.split("val=\"").nth(1).unwrap().get(..6).unwrap()).collect();
    assert_eq!((stops, p.matches("<a:grpFill/>").count()), (vec!["000000", "FEFEFE"], 2));
}

#[test]
fn effects_go_and_what_does_not_is_said() {
    let of = |e: &str| shape("", &format!("{RECT}<a:effectLst>{e}</a:effectLst>"), "", "");
    let glow = "<a:glow rad=\"144000\"><a:srgbClr val=\"C00000\"><a:alpha val=\"60000\"/></a:srgbClr></a:glow>";
    kept(&of(&format!("{glow}<a:softEdge rad=\"72000\"/>")), &["loext:glow-radius=\"0.400cm\" loext:glow-color=\"#c00000\" loext:glow-transparency=\"40%\"", "loext:softedge-radius=\"0.200cm\""], &[glow, "<a:softEdge rad=\"72000\"/>"]);
    let warned = |e: &str| super::from_pptx(&deck(&of(e))).unwrap().warnings.iter().filter(|w| w.contains("efectos")).count();
    assert_eq!((warned(glow), warned("<a:reflection/>")), (0, 1));
}

#[test]
fn text_made_to_fit_keeps_its_scale() {
    let s = shape("", RECT, "", "<a:r><a:t>a</a:t></a:r>").replace("<a:bodyPr/>", "<a:bodyPr><a:normAutofit fontScale=\"70000\" lnSpcReduction=\"20000\"/></a:bodyPr>");
    kept(&s, &["ro:font-scale=\"70\" ro:line-reduction=\"20\""], &["<a:normAutofit fontScale=\"70000\" lnSpcReduction=\"20000\"/>"]);
}

#[test]
fn a_gradient_from_the_centre_keeps_its_shape() {
    let f = |path: &str| format!(r#"{RECT}<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="FF0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000FF"/></a:gs></a:gsLst><a:path path="{path}"><a:fillToRect l="50000" t="50000" r="50000" b="50000"/></a:path></a:gradFill>"#);
    kept(&shape("", &f("rect"), "", ""), &["draw:style=\"rectangular\""], &["<a:path path=\"rect\">"]);
    kept(&shape("", &f("circle"), "", ""), &["draw:style=\"radial\""], &["<a:path path=\"circle\">"]);
}

/// The start colour of an axial gradient is the one in the middle, and its border is outside.
#[test]
fn an_axial_gradient_starts_in_the_middle() {
    let o = super::from_pptx(&deck(&shape("", &format!(r#"{RECT}<a:gradFill><a:gsLst><a:gs pos="0"><a:srgbClr val="AA0000"/></a:gs><a:gs pos="100000"><a:srgbClr val="0000AA"/></a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>"#), "", ""))).unwrap().bytes;
    let o = relayout(&o, &|_, x| match (x.find("<loext:gradient-stop"), x.find("</draw:gradient>")) {
        (Some(a), Some(b)) if a < b => (x[..a].to_string() + &x[b..]).replace("draw:style=\"linear\" draw:start", "draw:style=\"axial\" draw:start").replace("draw:border=\"0%\"", "draw:border=\"20%\""),
        _ => x,
    });
    let p = part(&super::to_pptx(&o).unwrap().bytes, "ppt/slides/slide1.xml");
    let stops: Vec<&str> = p.split("<a:gs pos=\"").skip(1).map(|t| &t[..t.find("\"/>").unwrap()]).collect();
    assert_eq!(stops, ["10000\"><a:srgbClr val=\"0000AA", "50000\"><a:srgbClr val=\"AA0000", "50000\"><a:srgbClr val=\"AA0000", "90000\"><a:srgbClr val=\"0000AA"]);
}

#[test]
fn a_caption_keeps_what_it_points_at() {
    let o = super::from_pptx(&deck(&shape("", RECT, "", ""))).unwrap().bytes;
    let caption = r#"<draw:caption svg:x="5cm" svg:y="5cm" svg:width="4cm" svg:height="2cm" draw:caption-point-x="-2cm" draw:caption-point-y="1cm"><text:p>Here</text:p></draw:caption></draw:page>"#;
    let o = relayout(&o, &|n, x| if n == "content.xml" { x.replacen("</draw:page>", caption, 1) } else { x });
    let p = part(&super::to_pptx(&o).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(p.contains(r#"<a:prstGeom prst="borderCallout2"><a:avLst><a:gd name="adj1" fmla="val 50000"/><a:gd name="adj2" fmla="val 0"/><a:gd name="adj3" fmla="val 50000"/><a:gd name="adj4" fmla="val -25000"/><a:gd name="adj5" fmla="val 50000"/><a:gd name="adj6" fmla="val -50000"/>"#), "{p}");
}

/// What a link does that no other program does from an ODP is kept and said, and playing a video is not lost.
#[test]
fn actions_of_powerpoint_are_said() {
    let lost = |cnv: &str| {
        let s = shape("", RECT, "", "").replace("name=\"S\"/>", &format!("name=\"S\">{cnv}</p:cNvPr>"));
        super::from_pptx(&deck(&s)).unwrap().warnings.iter().any(|w| w.contains("acciones al pasar"))
    };
    assert!(lost(r#"<a:hlinkClick r:id="" action="ppaction://macro?name=Go"/>"#));
    assert!(lost(r#"<a:hlinkHover r:id="" action="ppaction://hlinkshowjump?jump=nextslide"/>"#));
    assert!(!lost(r#"<a:hlinkClick r:id="" action="ppaction://hlinkshowjump?jump=nextslide"/>"#));
    assert!(!lost(r#"<a:hlinkClick r:id="" action="ppaction://media"/>"#));
}

/// The notes keep their text; what is drawn around it is said to be lost.
#[test]
fn shapes_on_the_notes_are_said() {
    let o = super::from_pptx(&deck(&shape("", RECT, "", ""))).unwrap().bytes;
    let lost = |more: &str| {
        let o = relayout(&o, &|n, x| if n == "content.xml" { x.replacen("</presentation:notes>", &format!("{more}</presentation:notes>"), 1) } else { x });
        super::to_pptx(&o).unwrap().warnings.iter().any(|w| w.contains("páginas de notas"))
    };
    assert_eq!((lost(""), lost("<draw:custom-shape/>")), (false, true));
}

#[test]
fn what_the_presentation_says_of_itself_comes_back() {
    const CORE: &str = r#"<cp:coreProperties xmlns:cp="c" xmlns:dc="d" xmlns:dcterms="t"><dc:title>T &amp; t</dc:title><dc:subject>S</dc:subject><dc:creator>A</dc:creator><cp:keywords>one, two</cp:keywords><dc:description>D</dc:description><cp:lastModifiedBy>B</cp:lastModifiedBy><cp:category>C</cp:category><dcterms:created>2026-01-02T03:04:05Z</dcterms:created></cp:coreProperties>"#;
    let b = relayout(&deck(""), &|n, x| if n == "docProps/core.xml" { CORE.into() } else { x });
    let o = super::from_pptx(&b).unwrap().bytes;
    assert!(part(&o, "meta.xml").contains("<meta:keyword>two</meta:keyword>"));
    let c = part(&super::to_pptx(&o).unwrap().bytes, "docProps/core.xml");
    for x in ["<dc:title>T &amp; t<", "<dc:creator>A<", "<dc:subject>S<", ">one, two<", ">D<", ">B<", ">C<", "2026-01-02T03:04:05Z<"] {
        assert!(c.contains(x), "{x} did not come back: {c}");
    }
}

/// PowerPoint names in the build list the shapes with text that are animated whole.
#[test]
fn animated_text_is_in_the_build_list() {
    let mut e = presentation::edit::Editor::new(deck(&letters("<a:rPr/>"))).unwrap();
    let id = e.draw(0, &mut render::Fonts::default()).unwrap().1.last().unwrap().id;
    e.set_effect(0, &[id], Some((presentation::animation::Effect::Fade, false))).unwrap();
    let p = part(&super::to_pptx(&super::from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes, "ppt/slides/slide1.xml");
    let id = p.split("spid=\"").nth(1).unwrap().split('"').next().unwrap();
    assert!(p.contains(&format!("<p:bldLst><p:bldP spid=\"{id}\" grpId=\"0\" animBg=\"1\"/></p:bldLst>")), "{p}");
}

/// Saving after a small change leaves the rest of the file as it was.
#[test]
fn a_small_change_only_touches_its_slide() {
    let parts = |b: &[u8]| -> std::collections::BTreeMap<String, Vec<u8>> {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(b.to_vec())).unwrap();
        (0..z.len()).map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut v = vec![];
            std::io::Read::read_to_end(&mut f, &mut v).unwrap();
            (f.name().unwrap().to_string(), v)
        }).collect()
    };
    let changed = |a: &[u8], b: &[u8]| {
        let (a, b) = (parts(a), parts(b));
        let names: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();
        names.into_iter().filter(|n| a.get(*n) != b.get(*n)).cloned().collect::<Vec<_>>()
    };
    let fixed = |n: &str| std::fs::read(format!("{}/tests/fixtures/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    for before in [fixed("slides.pptx"), super::to_pptx(&fixed("slides.odp")).unwrap().bytes] {
        let mut e = presentation::edit::Editor::new(before.clone()).unwrap();
        e.insert_shape(0, 0, [20., 60., 80., 60.]).unwrap();
        let after = e.bytes().unwrap();
        assert!(parts(&before).keys().eq(parts(&after).keys()));
        // The list of slides and the relationships may be written again, with the same in them.
        let same = |n: &String| n.ends_with(".rels") || n == "[Content_Types].xml" || n == "ppt/presentation.xml";
        assert_eq!(changed(&before, &after).into_iter().filter(|n| !same(n)).collect::<Vec<_>>(), ["ppt/slides/slide1.xml"]);
        let odp = |b: &[u8]| super::from_pptx(b).unwrap().bytes;
        assert_eq!(changed(&odp(&before), &odp(&after)), ["content.xml"]);
        e.undo(false);
        assert!(changed(&before, &e.bytes().unwrap()).iter().all(same));
    }
}

#[test]
fn small_things_are_kept_too() {
    // The text of a link under the pointer, in a text and in a whole shape.
    let click = |tip: &str| format!("<a:hlinkClick r:id=\"\" action=\"ppaction://hlinkshowjump?jump=nextslide\" tooltip=\"{tip}\"/>");
    let s = shape("", RECT, "", &format!("<a:r><a:rPr>{}</a:rPr><a:t>go</a:t></a:r>", click("On &amp; &quot;on&quot;")));
    kept(&s, &["office:title=\"On &amp; &quot;on&quot;\""], &["tooltip=\"On &amp; &quot;on&quot;\""]);
    let whole = shape("", RECT, "", "").replacen("/><p:cNvSpPr", &format!(">{}</p:cNvPr><p:cNvSpPr", click("Next")), 1);
    kept(&whole, &["ro:tooltip=\"Next\""], &["tooltip=\"Next\""]);
    // The size of a bullet in points; the colour and the size of a number.
    let p = |b: &str| shape("", RECT, "", &format!("<a:pPr marL=\"342900\" indent=\"-342900\">{b}</a:pPr><a:r><a:rPr sz=\"2400\"/><a:t>a</a:t></a:r>"));
    kept(&p("<a:buSzPts val=\"1200\"/><a:buChar char=\"-\"/>"), &["fo:font-size=\"50%\" ro:size=\"12pt\""], &["<a:buSzPts val=\"1200\"/>"]);
    kept(&p("<a:buClr><a:srgbClr val=\"CC0011\"/></a:buClr><a:buSzPct val=\"150000\"/><a:buAutoNum type=\"arabicPeriod\"/>"), &["fo:color=\"#cc0011\"", "fo:font-size=\"150%\""], &["<a:buClr><a:srgbClr val=\"CC0011\"", "<a:buSzPct val=\"150000\"/><a:buFontTx/><a:buAutoNum"]);
}

#[test]
fn a_kiosk_and_closed_conversations_are_kept() {
    use super::{comments, show};
    use ooxml::xml::Node;
    let props = |x: &str| Node::read(format!("<presentationPr>{x}</presentationPr>").as_bytes()).unwrap();
    let pres = Node::read(b"<presentation/>").unwrap();
    let s = show::from_pptx(&pres, &[], Some(&props("<showPr><kiosk restart=\"60000\"/><sldAll/></showPr>")));
    assert!(s.looping && s.kiosk == Some(60_000));
    let odf = show::to_odp(&s, &|_| None);
    let e = super::dom::read(format!("<office:presentation xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:presentation=\"urn:oasis:names:tc:opendocument:xmlns:presentation:1.0\" xmlns:ro=\"{}\">{odf}</office:presentation>", super::extras::URI).as_bytes()).unwrap();
    let back = show::from_odp(&e, &[], true);
    assert_eq!(back, s, "{odf}");
    assert!(show::pptx_show_pr(&back, 1).contains("<p:kiosk restart=\"60000\"/><p:sldAll/>"));

    let cm = Node::read(b"<cmLst><cm id=\"1\" authorId=\"A\" status=\"resolved\" created=\"2026-05-04T10:00:00.000\"><pos x=\"360000\" y=\"720000\"/><txBody><p><r><t>done</t></r></p></txBody><replyLst><reply id=\"2\"><txBody><p><r><t>ok</t></r></p></txBody></reply></replyLst></cm><cm id=\"3\" status=\"active\"/></cmLst>").unwrap();
    let v = comments::from_pptx(&cm, &vec![]);
    let states = |v: &[comments::Comment]| v.iter().map(|c| c.resolved).collect::<Vec<_>>();
    assert_eq!(states(&v), [true, true, false]);
    // Where the first one is, and by the clock of the place.
    assert!(v[0].at == (360_000, 720_000) && v[1].at == v[0].at && v[1].answer && !v[2].answer);
    assert_eq!(v[0].date, ooxml::when::to_local("2026-05-04T10:00:00"));
    assert_eq!(comments::to_odf(&v).matches("loext:resolved=\"true\"").count(), 2);
    let part = comments::to_pptx([&v[..]].into_iter()).1.remove(0).unwrap();
    assert_eq!(states(&comments::from_pptx(&Node::read(part.as_bytes()).unwrap(), &vec![])), [true, true, false]);
}

#[test]
fn a_picture_with_round_corners_keeps_them_and_it_is_said() {
    let png = render::image_write::fast_png(&[200; 16], 2, 2).unwrap();
    let mut e = presentation::edit::Editor::blank();
    let id = e.insert_image(0, png, "png", 100, 100).unwrap();
    let said = |b: &[u8]| super::from_pptx(b).unwrap().warnings.iter().filter(|w| super::is_shaped_picture(w)).count();
    assert_eq!(said(&e.bytes().unwrap()), 0);
    e.set_corner(0, &[(id, [0., 0., 100., 100.])], 20.).unwrap();
    let b = e.bytes().unwrap();
    // Other programs see it cut too: it is a shape filled with the picture. One that is mirrored is not.
    assert_eq!(said(&b), 0);
    e.flip_shapes(0, &[id], true).unwrap();
    assert_eq!(said(&e.bytes().unwrap()), 1);
    let odp = super::from_pptx(&b).unwrap().bytes;
    let there = part(&odp, "content.xml");
    assert!(there.contains("<draw:custom-shape") && there.contains("draw:fill=\"bitmap\"") && !there.contains("<draw:image"), "{there}");
    let back = part(&super::to_pptx(&odp).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(back.contains("<a:prstGeom prst=\"roundRect\"><a:avLst><a:gd name=\"adj\" fmla=\"val 20000\"/>"), "{back}");
}
#[test]
fn fontwork_with_a_highlight_comes_back_without_a_box() {
    use presentation::edit::{BodyPos, Editor, TextFormat};
    let mut f = render::Fonts::default();
    let mut kinds = |b: Vec<u8>| -> Vec<_> { Editor::new(b).unwrap().draw(0, &mut f).unwrap().0.commands.iter().map(std::mem::discriminant).collect() };
    for style in render::fontwork::GALLERY.iter().filter(|s| !s.shadow) {
        let mut e = Editor::blank();
        let id = e.insert_fontwork(0, style, "Hola", [100., 100., 400., 150.]).unwrap();
        let body = e.draw(0, &mut render::Fonts::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().text.as_ref().unwrap().body;
        e.format_values(0, id, body, BodyPos { p: 0, i: 0 }, BodyPos { p: 0, i: 4 }, &[TextFormat::Highlight(Some(0xFFFF00))]).unwrap();
        let a = e.bytes().unwrap();
        let back = [super::from_pptx(&a), super::from_pptx_drawing(&a)].map(|o| kinds(super::to_pptx(&o.unwrap().bytes).unwrap().bytes));
        let own = kinds(a);
        assert!(back.iter().all(|b| *b == own), "{}", style.preset);
    }
}

/// The outline says only its colour or its corners: the rest is that of the style of the shape.
#[test]
fn an_outline_takes_from_its_style_what_it_does_not_say() {
    let style = r#"</p:spPr><p:style><a:lnRef idx="2"><a:srgbClr val="AB12CD"/></a:lnRef><a:fillRef idx="0"><a:srgbClr val="AB12CD"/></a:fillRef><a:effectRef idx="0"><a:srgbClr val="AB12CD"/></a:effectRef><a:fontRef idx="minor"/></p:style>"#;
    let of = |ln: &str| shape("", &format!("{RECT}{ln}"), "", "").replacen("</p:spPr>", style, 1);
    let attribute = |x: &str, k: &str| x.split(&format!("{k}=\"")).nth(1).map(|v| v.split('"').next().unwrap().to_string());
    let line = |ln: &str| {
        let content = part(&super::from_pptx(&deck(&of(ln))).unwrap().bytes, "content.xml");
        ["svg:stroke-width", "svg:stroke-color", "draw:stroke-linejoin"].map(|k| attribute(&content, k))
    };
    let [width, color, _] = line("");
    assert!(width.is_some() && color.as_deref() == Some("#ab12cd"));
    assert_eq!(line(r#"<a:ln><a:solidFill><a:srgbClr val="12AB34"/></a:solidFill></a:ln>"#)[..2], [width.clone(), Some("#12ab34".into())]);
    for join in ["round", "bevel"] {
        assert_eq!(line(&format!("<a:ln><a:{join}/></a:ln>")), [width.clone(), color.clone(), Some(join.into())]);
    }
    assert_ne!(line(r#"<a:ln w="50800"/>"#)[0], width);
}
/// How the text will go is there before there is any.
#[test]
fn a_shape_without_text_keeps_how_it_goes() {
    let of = |body: &str| both(&shape("", &format!("{RECT}<a:solidFill><a:srgbClr val=\"12AB34\"/></a:solidFill>"), body, ""));
    for body in [r#" anchor="b""#, r#" anchor="t""#, r#" wrap="none""#, r#" vert="vert""#, r#" numCol="2" spcCol="360000""#, r#" lIns="360000" tIns="180000" rIns="36000" bIns="72000""#] {
        let (odp, back) = of(body);
        for a in body.trim().split(' ') {
            assert!(back.contains(a), "{a}: {odp} {back}");
        }
    }
}
#[test]
fn a_pattern_is_still_a_pattern() {
    for prst in ["pct50", "lgCheck", "horzBrick"] {
        let fill = |bg: &str| format!(r#"{RECT}<a:pattFill prst="{prst}"><a:fgClr><a:srgbClr val="12AB34"/></a:fgClr><a:bgClr>{bg}</a:bgClr></a:pattFill>"#);
        let of = |bg: &str| {
            let odp = super::from_pptx(&deck(&shape("", &fill(bg), "", ""))).unwrap().bytes;
            // Another program writes the picture again, with another name.
            assert!(part(&odp, "content.xml").contains("draw:fill=\"bitmap\""));
            super::to_pptx(&odp).unwrap().bytes
        };
        let back = of(r#"<a:srgbClr val="FFEE00"/>"#);
        let slide = part(&back, "ppt/slides/slide1.xml");
        assert!(slide.contains(&format!("<a:pattFill prst=\"{prst}\"><a:fgClr><a:srgbClr val=\"12AB34\"/></a:fgClr><a:bgClr><a:srgbClr val=\"FFEE00\"/>")), "{slide}");
        assert!(ooxml::Package::from_bytes(back).unwrap().names().all(|n| !n.contains("/media/")));
        assert!(part(&of(r#"<a:srgbClr val="FFEE00"><a:alpha val="0"/></a:srgbClr>"#), "ppt/slides/slide1.xml").contains("<a:alpha val=\"0\"/>"));
    }
}
#[test]
fn proportions_and_reflections_that_odf_lacks() {
    let effects = r#"<a:effectLst><a:reflection blurRad="6350" stA="52000" endPos="35000" dir="5400000" sy="-100000" algn="bl" rotWithShape="0"/></a:effectLst>"#;
    kept(&shape("", &format!("{RECT}{effects}"), "", ""), &["ro:reflection="], &[effects]);
    let line = format!(r#"<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="7" name="L"/><p:cNvCxnSpPr><a:cxnSpLocks noChangeAspect="1"/></p:cNvCxnSpPr><p:nvPr/></p:nvCxnSpPr><p:spPr>{PLACE}<a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="12700"><a:solidFill><a:srgbClr val="12AB34"/></a:solidFill></a:ln></p:spPr></p:cxnSp>"#);
    kept(&line, &[], &["<a:cxnSpLocks noChangeAspect=\"1\""]);
    let inside = shape("", RECT, "", "");
    let group = format!(r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="9" name="G"/><p:cNvGrpSpPr><a:grpSpLocks noChangeAspect="1"/></p:cNvGrpSpPr><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="4000000" cy="4000000"/><a:chOff x="0" y="0"/><a:chExt cx="4000000" cy="4000000"/></a:xfrm></p:grpSpPr>{inside}</p:grpSp>"#);
    kept(&group, &[], &["<a:grpSpLocks noChangeAspect=\"1\""]);
}

/// The box of a shape of the slide, with its turn and its flips.
fn transform(slide: &str, name: &str) -> String {
    slide.split_once(&format!("name=\"{name}\"")).unwrap().1.split_once("<a:xfrm").unwrap().1.split("</a:xfrm>").next().unwrap().to_string()
}
#[test]
fn a_line_with_words_in_a_turned_group_comes_back_turned() {
    let line = |turn: &str| format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="7" name="S"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm{turn}><a:off x="360000" y="360000"/><a:ext cx="3600000" cy="1800000"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom><a:ln w="9525"><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Words</a:t></a:r></a:p></p:txBody></p:sp>"#);
    for turn in ["", " flipV=\"1\"", " rot=\"1200000\""] {
        let group = format!(r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="9" name="G"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm rot="1800000"><a:off x="0" y="0"/><a:ext cx="4000000" cy="4000000"/><a:chOff x="0" y="0"/><a:chExt cx="4000000" cy="4000000"/></a:xfrm></p:grpSpPr>{}</p:grpSp>"#, line(turn));
        let (odp, back) = both(&group);
        assert!(odp.contains("ro:route=\"line "), "{odp}");
        let once = transform(&back, "S");
        assert!(once.contains("rot=\""), "{once}");
        // It is the same however many times it goes.
        let again = both(&line("").replace(&transform(&line(""), "S"), &once)).1;
        assert_eq!(transform(&again, "S"), once);
    }
    // A level one says nothing.
    assert!(!both(&line("")).0.contains("ro:route"));
}

#[test]
fn letters_given_to_an_empty_placeholder_are_kept() {
    let b = presentation::edit::Editor::blank().bytes().unwrap();
    let place = r#"<p:sp><p:nvSpPr><p:cNvPr id="7" name="T"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="en-US" sz="2700" b="1"/></a:p></p:txBody></p:sp>"#;
    let b = relayout(&b, &|n, x| if n == "ppt/slides/slide1.xml" { x.replace("</p:spTree>", &format!("{place}</p:spTree>")) } else { x });
    let o = super::from_pptx(&b).unwrap().bytes;
    let odp = part(&o, "content.xml");
    assert!(odp.contains("presentation:placeholder=\"true\"") && odp.contains("fo:font-size=\"27pt\"") && odp.contains("fo:font-weight=\"bold\""), "{odp}");
    let back = super::to_pptx(&o).unwrap().bytes;
    let slide = part(&back, "ppt/slides/slide1.xml");
    let end = slide.split("<a:endParaRPr").skip(1).map(|x| x.split('>').next().unwrap()).find(|x| x.contains("sz=\"2700\"")).unwrap_or_else(|| panic!("{slide}"));
    assert!(end.contains("b=\"1\""), "{end}");
    // And the second time.
    assert!(part(&super::from_pptx(&back).unwrap().bytes, "content.xml").contains("fo:font-size=\"27pt\""));
}

/// What is typed later in an empty title is placed and made to fit as it says now.
#[test]
fn the_box_of_an_empty_placeholder_is_kept() {
    let b = presentation::edit::Editor::blank().bytes().unwrap();
    for end in ["<a:p/>", r#"<a:p><a:endParaRPr lang="en-US" sz="2700"/></a:p>"#] {
        let place = format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="7" name="T"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr anchor="b"><a:normAutofit/></a:bodyPr><a:lstStyle/>{end}</p:txBody></p:sp>"#);
        let mut b = relayout(&b, &|n, x| if n == "ppt/slides/slide1.xml" { x.replace("</p:spTree>", &format!("{place}</p:spTree>")) } else { x });
        for turn in 0..3 {
            b = super::to_pptx(&super::from_pptx(&b).unwrap().bytes).unwrap().bytes;
            let slide = part(&b, "ppt/slides/slide1.xml");
            let own = slide.split("name=\"T\"").nth(1).unwrap().split("</a:bodyPr>").next().unwrap();
            assert!(own.contains("anchor=\"b\"") && own.contains("<a:normAutofit/>"), "{turn}: {own}");
        }
    }
}

/// The master of an ODP has one style for texts, the first of the layout: that of the headings of a comparison
/// is not that of the lists under them.
#[test]
fn the_lists_of_a_comparison_are_not_as_their_headings() {
    let mut e = presentation::edit::Editor::blank();
    let k = e.layouts().iter().position(|n| n.contains("Comparación")).unwrap();
    e.new_slide(Some(0), k).unwrap();
    let b = relayout(&e.bytes().unwrap(), &|f, x| {
        if f != "ppt/slides/slide2.xml" {
            return x;
        }
        let mut parts = x.split("<p:txBody>");
        let mut o = parts.next().unwrap().to_string();
        for (i, p) in parts.enumerate() {
            let rest = &p[p.find("</p:txBody>").unwrap()..];
            o += &format!("<p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Text{i}</a:t></a:r></a:p>{rest}");
        }
        o
    });
    let odp = super::from_pptx(&b).unwrap().bytes;
    let c = part(&odp, "content.xml");
    let style = |t: &str| {
        let before = &c[..c.find(t).unwrap()];
        let p = &before[before.rfind("<text:p").unwrap()..];
        let list = before.rfind("<text:list ").is_some_and(|l| l > before.rfind("<draw:text-box").unwrap());
        let names: Vec<&str> = p.split("text:style-name=\"").skip(1).map(|x| x.split('"').next().unwrap()).collect();
        let light = names.iter().any(|n| c.split(&format!("style:name=\"{n}\"")).nth(1).unwrap().split("</style:style>").next().unwrap().contains("fo:font-weight=\"normal\""));
        (list, light)
    };
    assert_eq!([style("Text1<"), style("Text2<"), style("Text3<"), style("Text4<")], [(false, false), (true, true), (false, false), (true, true)], "{c}");
}

/// An answer is still one in an ODP and in an ODG, also in the wrong order and when it was of a newer program.
#[test]
fn answers_to_comments_are_still_answers() {
    use presentation::edit::Editor;
    let of = |e: &mut Editor| e.comments(0).iter().map(|c| (c.text.clone(), c.reply, c.author.clone())).collect::<Vec<_>>();
    let mut e = Editor::blank();
    for (who, text) in [("Ana", "One"), ("Luis", "Two")] {
        e.add_comment(0, who, text, (72., 36.)).unwrap();
    }
    e.reply_comment(0, 0, "Luis", "To one").unwrap();
    e.reply_comment(0, 1, "Ana", "To one again").unwrap();
    e.reply_comment(0, 3, "Ana", "To two").unwrap();
    let was = of(&mut e);
    assert_eq!(was.iter().map(|c| c.1).collect::<Vec<_>>(), [false, true, true, false, true]);
    let mut b = e.bytes().unwrap();
    for drawing in [false, true, false] {
        let out = if drawing { super::from_pptx_drawing(&b) } else { super::from_pptx(&b) }.unwrap();
        if let Some(d) = std::env::var_os("ODF_VOLCAR") {
            std::fs::write(std::path::Path::new(&d).join("answers.pptx"), &b).unwrap();
            std::fs::write(std::path::Path::new(&d).join("answers.odp"), &out.bytes).unwrap();
        }
        assert_eq!(part(&out.bytes, "content.xml").matches(" ro:answer=\"true\"").count(), 3);
        b = super::to_pptx(&out.bytes).unwrap().bytes;
        testdir::package::check("answers", &b);
        let mut e = Editor::new(b).unwrap();
        assert_eq!(of(&mut e), was);
        // One more is written with the others.
        e.reply_comment(0, 0, "Eva", "Late").unwrap();
        e.delete_comment(0, 3).unwrap();
        b = e.bytes().unwrap();
    }
}

/// Sections without slides, the colours of the guides, that of the laser and the controls of the videos.
#[test]
fn what_only_a_presentation_of_powerpoint_has() {
    let ext = |uri: &str, x: &str| format!("<p:ext uri=\"{uri}\">{x}</p:ext>");
    let section = |n: &str, ids: &str| format!("<p14:section name=\"{n}\" id=\"{{00000000-0000-0000-0000-000000000000}}\"><p14:sldIdLst>{ids}</p14:sldIdLst></p14:section>");
    let slide = |n: u32| format!("<p14:sldId id=\"{n}\"/>");
    let list = [section("Empty &amp; first", ""), section("One", &slide(256)), section("Second", ""), section("Third", ""), section("Two", &slide(257)), section("Last", "")].concat();
    let guides = "<p15:guide id=\"1\" pos=\"800\"><p15:clr><a:srgbClr val=\"12AB34\"/></p15:clr></p15:guide><p15:guide id=\"2\" orient=\"horz\" pos=\"1600\"/><p15:guide id=\"3\" pos=\"2400\"><p15:clr><a:schemeClr val=\"accent2\"/></p15:clr></p15:guide>";
    let lists = ext("{521415D9-36F7-43E2-AB2F-B90AF26B5E84}", &format!("<p14:sectionLst xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\">{list}</p14:sectionLst>"))
        + &ext("{EFAFB233-063F-42B5-8137-9DF3F51BA10A}", &format!("<p15:sldGuideLst xmlns:p15=\"http://schemas.microsoft.com/office/powerpoint/2012/main\">{guides}</p15:sldGuideLst>"));
    let laser = ext("{EC167BDD-8182-4AB7-AECC-EB403E3ABB37}", "<p14:laserClr xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\"><a:srgbClr val=\"00B050\"/></p14:laserClr>")
        + &ext("{2FDB2607-1784-4EEB-B798-7EB5836EED8A}", "<p14:showMediaCtrls xmlns:p14=\"http://schemas.microsoft.com/office/powerpoint/2010/main\" val=\"0\"/>");
    let mut e = presentation::edit::Editor::blank();
    e.new_slide(Some(0), 0).unwrap();
    let b = relayout(&e.bytes().unwrap(), &|n, x| match n {
        "ppt/presentation.xml" => {
            let x = match x.find("<p:extLst>") {
                Some(i) => x[..i].to_string() + "</p:presentation>",
                None => x,
            };
            x.replace("</p:presentation>", &format!("<p:extLst>{lists}</p:extLst></p:presentation>"))
        }
        "ppt/presProps.xml" => {
            let head = &x[..x.find("<p:presentationPr").unwrap()];
            format!("{head}<p:presentationPr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:showPr showNarration=\"1\"><p:present/><p:sldAll/><p:penClr><a:srgbClr val=\"0000FF\"/></p:penClr><p:extLst>{laser}</p:extLst></p:showPr></p:presentationPr>")
        }
        _ => x,
    });
    let ids: Vec<String> = part(&b, "ppt/presentation.xml").split("<p:sldId id=\"").skip(1).map(|x| x.split('"').next().unwrap().to_string()).collect();
    assert_eq!(ids, ["256", "257"]);
    let mut b = super::from_pptx(&b).unwrap();
    assert!(b.warnings.is_empty(), "{:?}", b.warnings);
    // And again, as it goes when an ODP is opened and saved.
    for _ in 0..2 {
        let back = super::to_pptx(&b.bytes).unwrap().bytes;
        let p = part(&back, "ppt/presentation.xml");
        let names: Vec<&str> = p.split("<p14:section name=\"").skip(1).map(|x| x.split('"').next().unwrap()).collect();
        assert_eq!(names, ["Empty &amp; first", "One", "Second", "Third", "Two", "Last"], "{p}");
        assert_eq!(p.matches("<p14:sldIdLst/>").count(), 4, "{p}");
        for s in ["pos=\"800\" userDrawn=\"1\"><p15:clr><a:srgbClr val=\"12AB34\"/></p15:clr></p15:guide>", "pos=\"1600\" userDrawn=\"1\"/>", "<a:schemeClr val=\"accent2\"/>"] {
            assert!(p.contains(s), "without {s}: {p}");
        }
        let p = part(&back, "ppt/presProps.xml");
        for s in ["<a:srgbClr val=\"00B050\"/></p14:laserClr>", "showMediaCtrls", "<p:penClr><a:srgbClr val=\"0000FF\"/></p:penClr><p:extLst>"] {
            assert!(p.contains(s), "without {s}: {p}");
        }
        ooxml::xml::Node::read(p.as_bytes()).unwrap();
        b = super::from_pptx(&back).unwrap();
    }
}
/// The shape `S`, as it comes back from an ODP and from an ODG.
fn returned(s: &str) -> [String; 2] {
    let d = deck(s);
    [super::from_pptx(&d), super::from_pptx_drawing(&d)].map(|o| {
        let x = part(&super::to_pptx(&o.unwrap().bytes).unwrap().bytes, "ppt/slides/slide1.xml");
        x.split("<p:sp>").find(|s| s.contains("name=\"S\"")).unwrap_or_else(|| panic!("no shape in {s}: {x}")).to_string()
    })
}
/// The text as a block in the middle of what has none yet, and of a place of the layout.
#[test]
fn a_block_in_the_middle() {
    let filled = format!("{RECT}<a:solidFill><a:srgbClr val=\"FFCC00\"/></a:solidFill>");
    let one = |ph: &str, body: &str, t: &str| shape("", if ph.is_empty() { &filled } else { "" }, body, t).replace("<p:nvPr/>", &format!("<p:nvPr>{ph}</p:nvPr>"));
    let (words, on) = ("<a:r><a:t>Hi</a:t></a:r>", " anchorCtr=\"1\"");
    let (title, text) = ("<p:ph type=\"title\"/>", "<p:ph type=\"body\" idx=\"1\"/>");
    for (ph, t) in [("", ""), ("", words), (title, words), (text, words)] {
        for (k, x) in returned(&one(ph, on, t)).into_iter().enumerate() {
            assert!(x.contains(on), "{ph} {t} {k}: {x}");
        }
        // The one that did not ask for it does not get it.
        for x in returned(&one(ph, "", t)) {
            assert!(!x.contains("anchorCtr"), "{ph} {t}: {x}");
        }
    }
    // A drawing has no places without anything in them.
    kept(&one(text, on, ""), &["draw:textarea-horizontal-align=\"center\""], &[on]);
}

/// What is said of a place that is still empty is for what is written in it.
#[test]
fn an_empty_place_keeps_its_paragraph_and_its_letters() {
    let mut e = presentation::edit::Editor::blank();
    e.new_slide(Some(0), 1).unwrap();
    let b = e.bytes().unwrap();
    // The title or the body of the second slide, and what is read of it.
    let of = |body: bool, ppr: &str, rpr: &str| {
        let b = relayout(&b, &|n, x| {
            if n != "ppt/slides/slide2.xml" {
                return x;
            }
            let at = if body { x.rfind("<a:p>") } else { x.find("<a:p>") }.unwrap();
            let end = at + x[at..].find("</a:p>").unwrap();
            format!("{}<a:p>{ppr}<a:endParaRPr lang=\"es-ES\"{rpr}/>{}", &x[..at], &x[end..])
        });
        let x = part(&super::to_pptx(&super::from_pptx(&b).unwrap().bytes).unwrap().bytes, "ppt/slides/slide2.xml");
        let at = if body { x.rfind("<a:p>") } else { x.find("<a:p>") }.unwrap();
        x[at..at + x[at..].find("</a:p>").unwrap()].to_string()
    };
    let x = of(true, "<a:pPr algn=\"r\"/>", " sz=\"3300\" b=\"1\"");
    for w in ["algn=\"r\"", "sz=\"3300\"", "b=\"1\""] {
        assert!(x.contains(w), "{w}: {x}");
    }
    // It has the bullet of its master, and it is not said to have none.
    assert!(!x.contains("buNone") && !x.contains("marL"), "{x}");
    let x = of(false, "<a:pPr algn=\"r\"><a:lnSpc><a:spcPct val=\"150000\"/></a:lnSpc></a:pPr>", "");
    assert!(x.contains("algn=\"r\"") && x.contains("<a:spcPct val=\"150000\"/>"), "{x}");
    let x = of(true, "<a:pPr><a:buNone/></a:pPr>", "");
    assert!(x.contains("<a:buNone/>"), "{x}");
    let x = of(true, "<a:pPr lvl=\"1\"><a:buChar char=\"→\"/></a:pPr>", "");
    assert!(x.contains("lvl=\"1\"") && x.contains("<a:buChar char=\"→\"/>"), "{x}");
    let x = of(true, "", "");
    assert!(!x.contains("<a:pPr"), "{x}");
}

/// The letters of the notes are chosen before writing any, and a drawing counts its pages from where it is told.
#[test]
fn what_is_said_once_for_all_of_them() {
    let mut e = presentation::edit::Editor::blank();
    let mut n = e.notes_page();
    (n.letters, n.font) = (16., Some("Georgia".into()));
    e.set_notes_page(&n).unwrap();
    let back = super::to_pptx(&super::from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes;
    let n = presentation::edit::Editor::new(back).unwrap().notes_page();
    assert_eq!((n.letters, n.font.as_deref()), (16., Some("Georgia")));
    let b = relayout(&presentation::edit::Editor::blank().bytes().unwrap(), &|n, x| if n == "ppt/presentation.xml" { x.replacen("<p:presentation ", "<p:presentation firstSlideNum=\"7\" ", 1) } else { x });
    for o in [super::from_pptx(&b), super::from_pptx_drawing(&b)] {
        let x = part(&super::to_pptx(&o.unwrap().bytes).unwrap().bytes, "ppt/presentation.xml");
        assert!(x.contains("firstSlideNum=\"7\""), "{x}");
    }
}

/// The same of a shape, for what is typed in it later.
#[test]
fn a_shape_without_words_says_how_they_will_be() {
    let round = "<a:prstGeom prst=\"roundRect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"FFCC00\"/></a:solidFill>";
    let path = "<a:custGeom><a:avLst/><a:pathLst><a:path w=\"10\" h=\"10\"><a:moveTo><a:pt x=\"0\" y=\"0\"/></a:moveTo><a:lnTo><a:pt x=\"10\" y=\"0\"/></a:lnTo><a:lnTo><a:pt x=\"5\" y=\"10\"/></a:lnTo><a:close/></a:path></a:pathLst></a:custGeom><a:solidFill><a:srgbClr val=\"FFCC00\"/></a:solidFill>";
    for (n, pr) in [("rect", RECT.to_string()), ("round", round.to_string()), ("path", path.to_string()), ("box", format!("{RECT}<a:noFill/><a:ln><a:noFill/></a:ln>"))] {
        for (ppr, rpr, back) in [
            ("<a:pPr algn=\"ctr\"/>", " b=\"1\"", &["algn=\"ctr\"", " b=\"1\""][..]),
            ("<a:pPr algn=\"r\"><a:lnSpc><a:spcPct val=\"150000\"/></a:lnSpc></a:pPr>", "", &["algn=\"r\"", "<a:spcPct val=\"150000\"/>"]),
            ("", " sz=\"3300\" i=\"1\"", &["algn=\"l\"", " sz=\"3300\"", " i=\"1\""]),
            ("", "", &["algn=\"l\""]),
            ("<a:pPr lvl=\"1\" algn=\"l\"><a:buChar char=\"→\"/></a:pPr>", "", &["lvl=\"1\"", "<a:buChar char=\"→\"/>"]),
        ] {
            for (k, x) in returned(&shape("", &pr, " anchor=\"ctr\"", &format!("{ppr}<a:endParaRPr lang=\"es-ES\"{rpr}/>"))).into_iter().enumerate() {
                for w in back {
                    assert!(x.contains(w), "{n} {k} {w}: {x}");
                }
                assert!(x.contains("anchor=\"ctr\"") && !x.contains("<a:r>"), "{n} {k}: {x}");
            }
        }
        // What every new shape says is not written.
        for x in returned(&shape("", &pr, " anchor=\"ctr\"", "<a:pPr algn=\"ctr\"/><a:endParaRPr lang=\"es-ES\" dirty=\"0\"/>")) {
            assert!(!x.contains("txBody"), "{n}: {x}");
        }
    }
}

/// And of a line or a connector, which are asked for them in the same way.
#[test]
fn a_line_without_words_says_how_they_will_be() {
    use presentation::edit::{ConnectorKind, Editor};
    let words = "<a:pPr algn=\"r\"/><a:endParaRPr lang=\"es-ES\" sz=\"3300\" b=\"1\"/>";
    for prst in ["line", "straightConnector1", "bentConnector3", "curvedConnector3"] {
        let pr = format!("<a:prstGeom prst=\"{prst}\"><a:avLst/></a:prstGeom><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></a:ln>");
        let label = " wrap=\"none\" lIns=\"0\" tIns=\"0\" rIns=\"0\" bIns=\"0\" anchor=\"ctr\"";
        for (k, x) in returned(&shape("", &pr, label, words)).into_iter().enumerate() {
            for w in ["algn=\"r\"", " sz=\"3300\"", " b=\"1\"", " lIns=\"0\"", "wrap=\"none\"", "anchor=\"ctr\"", prst] {
                assert!(x.contains(w), "{prst} {k} {w}: {x}");
            }
            assert!(!x.contains("<a:r>"), "{prst} {k}: {x}");
        }
    }
    // As the program does it, and what is typed after opening it again.
    for kind in [ConnectorKind::Standard, ConnectorKind::Straight, ConnectorKind::Curved] {
        let mut e = Editor::blank();
        let c = e.insertar_conector(0, (150., 90.), (250., 250.), ["none", "triangle"], [None, None], kind).unwrap();
        e.format_value(0, c, 0, Default::default(), Default::default(), &presentation::edit::TextFormat::Bold(true)).unwrap();
        for o in [super::from_pptx(&e.bytes().unwrap()), super::from_pptx_drawing(&e.bytes().unwrap())] {
            let x = part(&super::to_pptx(&o.unwrap().bytes).unwrap().bytes, "ppt/slides/slide1.xml");
            assert!(x.contains(" b=\"1\"") && x.contains("onnector"), "{kind:?}: {x}");
        }
    }
}

/// Just appearing lasts a millisecond: a part of that between one letter and the next is not nothing.
#[test]
fn the_wait_between_letters_of_what_just_appears() {
    let mut e = presentation::edit::Editor::new(deck(&shape("", RECT, "", "<a:r><a:t>Some words</a:t></a:r>"))).unwrap();
    use presentation::anim::options::{Options, TextBy};
    let id = e.insert_shape(0, 0, [100., 100., 200., 100.]).unwrap();
    for effect in [presentation::animation::Effect::Appear, presentation::animation::Effect::Fade] {
        e.animate(0, &[id], Some((effect, false))).unwrap();
        let o = e.animation_list(0)[0].options;
        for (text, gap) in [(TextBy::Letter, 10), (TextBy::Word, 1), (TextBy::Letter, 0)] {
            e.set_animation_options(0, 0, &Options { text, gap, ..o }).unwrap();
            let back = super::to_pptx(&super::from_pptx(&e.bytes().unwrap()).unwrap().bytes).unwrap().bytes;
            let b = presentation::edit::Editor::new(back).unwrap().animation_list(0)[0].options;
            assert_eq!((b.text, b.gap), (text, gap), "{effect:?}");
        }
    }
}
/// The set of colours and letters that was chosen, and the letters of the headings of a drawing.
#[test]
fn a_theme_is_called_as_it_was() {
    let mut e = presentation::edit::Editor::blank();
    e.set_colors_and_fonts("A & «B»", [0x102030; 12], "Georgia", "Verdana").unwrap();
    let b = e.bytes().unwrap();
    for o in [super::from_pptx(&b), super::from_pptx_drawing(&b)] {
        let back = super::to_pptx(&o.unwrap().bytes).unwrap().bytes;
        let x = part(&back, "ppt/theme/theme1.xml");
        for w in ["<a:clrScheme name=\"A &amp; «B»\">", "<a:fontScheme name=\"A &amp; «B»\">"] {
            assert!(x.contains(w), "{w}: {x}");
        }
        assert_eq!(presentation::edit::Editor::new(back).unwrap().colors_and_fonts(0), Some(([0x102030; 12], "Georgia".into(), "Verdana".into())));
    }
    // Of a drawing that was one already, too.
    let again = |b: &[u8]| super::to_pptx(&super::from_pptx_drawing(b).unwrap().bytes).unwrap().bytes;
    let mut e = presentation::edit::Editor::new(again(&presentation::edit::Editor::blank().bytes().unwrap())).unwrap();
    e.set_colors_and_fonts("Grays", [0x102030; 12], "Georgia", "Verdana").unwrap();
    let back = again(&again(&e.bytes().unwrap()));
    assert_eq!(presentation::edit::Editor::new(back).unwrap().colors_and_fonts(0), Some(([0x102030; 12], "Georgia".into(), "Verdana".into())));
}
/// A transparency of less than one in a hundred, or between two of them.
#[test]
fn a_transparency_has_its_decimals() {
    let paint = |a: u32| format!("<a:solidFill><a:srgbClr val=\"FF0000\"><a:alpha val=\"{a}\"/></a:srgbClr></a:solidFill>");
    let slope = "<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"><a:alpha val=\"31400\"/></a:srgbClr></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"><a:alpha val=\"31400\"/></a:srgbClr></a:gs></a:gsLst><a:lin ang=\"0\"/></a:gradFill>";
    let look = format!("{RECT}{}<a:ln w=\"12700\">{}</a:ln><a:effectLst><a:outerShdw dist=\"50800\"><a:srgbClr val=\"000000\"><a:alpha val=\"40250\"/></a:srgbClr></a:outerShdw></a:effectLst>", paint(99_650), paint(64_350));
    let one = shape("", &look, "", &format!("<a:r><a:rPr>{}</a:rPr><a:t>Hi</a:t></a:r>", paint(12_340)));
    for x in returned(&one) {
        for a in ["99650", "64350", "40250", "12340"] {
            assert!(x.contains(&format!("<a:alpha val=\"{a}\"/>")), "{a}: {x}");
        }
    }
    for x in returned(&shape("", &format!("{RECT}{slope}"), "", "")) {
        assert_eq!(x.matches("<a:alpha val=\"31400\"/>").count(), 2, "{x}");
    }
    // Two that are nearly the same are two.
    for x in returned(&shape("", &format!("{RECT}{}", slope.replacen("31400", "31750", 1)), "", "")) {
        let at = |a: &str| x.find(&format!("<a:alpha val=\"{a}\"/>"));
        assert!(at("31750").is_some() && at("31750") < at("31400"), "{x}");
    }
}
