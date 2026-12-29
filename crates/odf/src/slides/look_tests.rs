//! Colours, indents and gradients that LibreOffice works out and the file does not say.
use super::drawing_tests::part;
use super::model::*;

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#;

/// A flat presentation with these styles, page background and shapes, on a master called `M`.
fn deck(styles: &str, page: &str, shapes: &str) -> Vec<u8> {
    format!(
        r##"<office:document {NS} office:mimetype="application/vnd.oasis.opendocument.presentation"><office:styles>{styles}</office:styles><office:automatic-styles><style:page-layout style:name="PM1"><style:page-layout-properties fo:page-width="28cm" fo:page-height="15.75cm"/></style:page-layout><style:style style:name="dp0" style:family="drawing-page"><style:drawing-page-properties {page}/></style:style><style:style style:name="black" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#101010"/></style:style><style:style style:name="marked" style:family="text"><style:text-properties fo:background-color="#ffff00"/></style:style></office:automatic-styles><office:master-styles><style:master-page style:name="M" style:page-layout-name="PM1" draw:style-name="dp0"><draw:frame presentation:style-name="M-title" svg:x="1cm" svg:y="1cm" svg:width="20cm" svg:height="2cm" presentation:class="title"><draw:text-box/></draw:frame><draw:frame presentation:style-name="M-outline1" svg:x="1cm" svg:y="4cm" svg:width="20cm" svg:height="9cm" presentation:class="outline"><draw:text-box/></draw:frame></style:master-page></office:master-styles><office:body><office:presentation><draw:page draw:name="p" draw:master-page-name="M">{shapes}</draw:page></office:presentation></office:body></office:document>"##
    )
    .into_bytes()
}
/// Those of `deck`, which bring no pictures.
fn read(b: &[u8]) -> Pres {
    let x = super::dom::read(b).unwrap();
    let mut empty = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    empty.start_file("a", zip::write::SimpleFileOptions::default()).unwrap();
    let empty = empty.finish().unwrap().into_inner();
    let mut z = super::Zip::from_bytes(&empty).unwrap();
    super::read_odp::read_trees(&x, &x, None, &mut z).unwrap()
}
const AUTOMATIC: &str = r#"<style:style style:name="M-title" style:family="presentation"><style:text-properties style:use-window-font-color="true"/></style:style><style:style style:name="M-outline1" style:family="presentation"><style:graphic-properties><text:list-style><text:list-level-style-bullet text:level="1" text:bullet-char="•"><style:list-level-properties text:space-before="0.3cm" text:min-label-width="0.9cm"/></text:list-level-style-bullet></text:list-style></style:graphic-properties><style:paragraph-properties fo:margin-left="0cm" fo:text-indent="0cm"/><style:text-properties style:use-window-font-color="true"/></style:style>"#;
const SHAPES: &str = r#"<draw:frame presentation:style-name="M-title" svg:x="1cm" svg:y="1cm" svg:width="20cm" svg:height="2cm" presentation:class="title"><draw:text-box><text:p>Título</text:p></draw:text-box></draw:frame><draw:rect svg:x="1cm" svg:y="4cm" svg:width="5cm" svg:height="2cm"><text:p>Sola <text:span text:style-name="marked">marcada</text:span></text:p></draw:rect><draw:rect draw:style-name="black" svg:x="9cm" svg:y="4cm" svg:width="5cm" svg:height="2cm"><text:p>Sobre negro</text:p></draw:rect>"#;

fn colors(page: &str) -> (Option<u32>, Vec<(String, Option<u32>)>) {
    let p = read(&deck(AUTOMATIC, page, SHAPES));
    let texts = p.slides[0].shapes.iter().filter_map(|f| f.text.as_ref()).flat_map(|b| &b.paragraphs).flat_map(|p| &p.runs);
    let texts = texts.filter_map(|r| match r {
        Run::Text(t, c) => Some((t.trim().to_string(), c.color.map(|c| c.rgb))),
        _ => None,
    });
    (p.masters[0].title.end.color.map(|c| c.rgb), texts.collect())
}

#[test]
fn automatic_text_is_white_over_something_dark() {
    let of = |v: &[(String, Option<u32>)], t: &str| v.iter().find(|x| x.0 == t).unwrap().1;
    for page in [r##"draw:fill="solid" draw:fill-color="#000040""##, r##"draw:fill="solid" draw:fill-color="#729fcf""##] {
        let (title, v) = colors(page);
        let dark = page.contains("000040");
        assert_eq!(title, dark.then_some(0xFFFFFF));
        // The title takes it from its master.
        assert_eq!(of(&v, "Título"), None);
        assert_eq!(of(&v, "Sola"), dark.then_some(0xFFFFFF));
        // What is right behind the letters counts first, and then the shape.
        assert_eq!(of(&v, "marcada"), None);
        assert_eq!(of(&v, "Sobre negro"), Some(0xFFFFFF));
    }
    assert_eq!(colors(r#"draw:fill="none""#).0, None);
}

#[test]
fn a_dark_picture_behind_the_text_is_looked_at() {
    let one = |body: &[u8]| {
        let mut p = Pres { media: vec![Medium { origin: "a".into(), ext: "png".into(), name: None }], masters: vec![Master::default()], ..Default::default() };
        p.masters[0].background = Some(Fill::Image { middle: 0, tile: None, alpha: 1. });
        p.slides.push(Slide::default());
        super::auto_color::settle(&mut p, &mut |_| Some(body.to_vec()));
        p.masters[0].title.end.color.map(|c| c.rgb)
    };
    // A BMP of one pixel; and something that is not a picture.
    let bmp = |v: u8| {
        let mut b = b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x01\0\0\0\x01\0\x18\0".to_vec();
        b.extend([0; 24]);
        b.extend([v, v, v, 0]);
        b
    };
    assert_eq!(one(&bmp(10)), Some(0xFFFFFF));
    assert_eq!(one(&bmp(250)), None);
    assert_eq!(one(b"nada"), None);
}

/// Of many pictures only some are looked at: the text over the others is black.
#[test]
fn the_pictures_that_are_looked_at_have_a_limit() {
    // Black, of 4000 by 3000 with one bit per pixel.
    let mut b = b"BM\0\0\0\0\0\0\0\0\x3e\0\0\0\x28\0\0\0".to_vec();
    b.extend(4000u32.to_le_bytes());
    b.extend(3000u32.to_le_bytes());
    b.extend([1, 0, 1, 0]);
    b.extend([0; 24]);
    b.extend([0, 0, 0, 0, 255, 255, 255, 0]);
    b.resize(b.len() + 500 * 3000, 0);
    let n = 12;
    let mut p = Pres::default();
    for k in 0..n {
        p.media.push(Medium { origin: k.to_string(), ext: "bmp".into(), name: None });
        p.masters.push(Master { background: Some(Fill::Image { middle: k, tile: None, alpha: 1. }), ..Default::default() });
        p.slides.push(Slide { master: k, ..Default::default() });
    }
    super::auto_color::settle(&mut p, &mut |_| Some(b.clone()));
    let white = p.masters.iter().filter(|m| m.title.end.color.map(|c| c.rgb) == Some(0xFFFFFF)).count();
    assert_eq!(white, 4);
}

#[test]
fn a_paragraph_outside_the_list_does_not_hang() {
    let list = r#"<text:list-style style:name="L1"><text:list-level-style-bullet text:level="1" text:bullet-char="•"><style:list-level-properties text:space-before="0.3cm" text:min-label-width="0.9cm"/></text:list-level-style-bullet></text:list-style>"#;
    let shape = r#"<draw:frame presentation:style-name="M-outline1" svg:x="1cm" svg:y="4cm" svg:width="20cm" svg:height="9cm" presentation:class="outline"><draw:text-box><text:p>Suelto</text:p><text:list text:style-name="L1"><text:list-item><text:p>Punto</text:p></text:list-item></text:list></draw:text-box></draw:frame>"#;
    let b = super::to_pptx(&deck(&format!("{AUTOMATIC}{list}"), "", shape)).unwrap().bytes;
    let x = part(&b, "ppt/slides/slide1.xml");
    let of = |t: &str| {
        let end = x.find(t).unwrap();
        let i = x[..end].rfind("<a:p>").unwrap();
        x[i..end].to_string()
    };
    assert!(of("Suelto").contains(r#"marL="0" indent="0""#), "{}", of("Suelto"));
    assert!(!of("Punto").contains("marL=\"0\""), "{x}");
}

/// What a level of the master does not say is not taken from the ordinary text, as PPTX would.
#[test]
fn the_ordinary_text_does_not_reach_the_placeholders() {
    let ordinary = r##"<style:style style:name="standard" style:family="graphic"><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:color="#ffffff"/></style:style>"##;
    let p = read(&deck(&format!("{ordinary}{AUTOMATIC}"), "", SHAPES));
    let m = &p.masters[0];
    assert_eq!((m.other.align, m.body[0].align), (Some(Align::Center), Some(Align::Left)));
    assert_eq!(m.body[0].end.color.map(|c| c.rgb), Some(0));
}

/// The circles of ODF end at half the diagonal of the shape, and those of OOXML at the farthest corner.
#[test]
fn a_circular_gradient_goes_and_comes_back() {
    let g = |cx: i32| {
        format!(r##"<draw:gradient draw:name="G" draw:style="radial" draw:cx="{cx}%" draw:cy="50%" draw:start-color="#000000" draw:end-color="#ffffff" draw:border="0%"/><style:style style:name="s" style:family="graphic"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G"/></style:style>"##)
    };
    let shape = r#"<draw:rect draw:style-name="s" svg:x="1cm" svg:y="4cm" svg:width="5cm" svg:height="5cm"/>"#;
    let last = |b: &[u8]| {
        let x = part(b, "ppt/slides/slide1.xml");
        let i = x.rfind("<a:gs pos=\"").unwrap() + 11;
        let first = x[x.find("<a:gs pos=\"").unwrap() + 11..].split('"').next().unwrap().parse::<f32>().unwrap();
        (first, x[i..].split('"').next().unwrap().parse::<f32>().unwrap())
    };
    let centred = super::to_pptx(&deck(&g(50), "", shape)).unwrap().bytes;
    let aside = super::to_pptx(&deck(&g(0), "", shape)).unwrap().bytes;
    assert_ne!(last(&centred), (0., 0.));
    let back = super::from_pptx(&aside).unwrap().bytes;
    let (a, b) = (last(&aside), last(&super::to_pptx(&back).unwrap().bytes));
    assert!((a.0 - b.0).abs() < 2500. && (a.1 - b.1).abs() < 2500., "{a:?} {b:?}");
}

/// The subtitles of a master have no place in it: what LibreOffice says of them is only in their style.
#[test]
fn a_subtitle_has_the_look_of_its_style() {
    let look = r##"<style:style style:name="M-subtitle" style:family="presentation"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.1cm" svg:stroke-color="#0d84a1" draw:fill="solid" draw:fill-color="#ffee99"/></style:style>"##;
    let page = r#"<draw:frame presentation:style-name="M-subtitle" svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="3cm" presentation:class="subtitle"><draw:text-box><text:p>Box</text:p></draw:text-box></draw:frame>"#;
    let slide = part(&crate::slides::to_pptx(&deck(look, "", page)).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(slide.contains("FFEE99") && slide.contains("0D84A1"), "{slide}");
}

/// A picture that is only once, or that has a part of the size of the page, and the lines of a hatch.
#[test]
fn the_background_is_as_it_says_and_stays_so() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let styles = format!(r##"<draw:fill-image draw:name="Foto"><office:binary-data>{png}</office:binary-data></draw:fill-image><draw:hatch draw:name="Rayas" draw:style="double" draw:color="#208020" draw:distance="0.4cm" draw:rotation="300"/>"##);
    let mut found = vec![];
    for page in [
        r#"draw:fill="bitmap" draw:fill-image-name="Foto" style:repeat="no-repeat" draw:fill-image-width="14cm" draw:fill-image-height="50%" draw:fill-image-ref-point="center""#,
        r#"draw:fill="hatch" draw:fill-hatch-name="Rayas""#,
    ] {
        let pptx = crate::slides::to_pptx(&deck(&styles, page, "")).unwrap().bytes;
        let p = super::read_pptx::read(&mut super::Zip::from_bytes(&pptx).unwrap()).unwrap();
        found.push((p.masters[0].background.clone().unwrap(), part(&pptx, "ppt/slideMasters/slideMaster1.xml")));
    }
    assert!(found[0].1.contains(r#"<a:fillRect l="25000" t="25000" r="25000" b="25000"/>"#), "{}", found[0].1);
    assert!(matches!(found[0].0, Fill::Image { tile: Some(Tile { once: true, corner: 4, size: Some([5_040_000, 2_835_000]), .. }), .. }), "{:?}", found[0].0);
    // Nor is a circle of the master one of a page without size.
    let of = |place: &str| {
        let round = r##"<draw:gradient draw:name="R" draw:style="radial" draw:cx="30%" draw:cy="40%" draw:start-color="#c02020" draw:end-color="#ffff80" draw:border="0%"/>"##;
        let b = String::from_utf8(deck(round, if place == "master" { r#"draw:fill="gradient" draw:fill-gradient-name="R""# } else { "" }, "")).unwrap();
        let own = r#"<style:style style:name="own" style:family="drawing-page"><style:drawing-page-properties draw:fill="gradient" draw:fill-gradient-name="R"/></style:style></office:automatic-styles>"#;
        let b = if place == "master" { b } else { b.replacen("</office:automatic-styles>", own, 1).replacen("<draw:page ", "<draw:page draw:style-name=\"own\" ", 1) };
        let p = read(b.as_bytes());
        p.slides[0].background.clone().or(p.masters[0].background.clone())
    };
    assert!(matches!(of("master"), Some(Fill::Gradient(_))));
    assert_eq!(of("master"), of("page"));
    assert!(matches!(found[1].0, Fill::Trama(Hatch { distance: 144_000, lines: 2, angle, .. }) if angle == 30.), "{:?}", found[1].0);
}

/// Nothing is said of what LibreOffice puts in every handout master.
#[test]
fn a_drawing_in_the_handouts_is_said_to_be_lost() {
    let lost = |inside: &str| {
        let handout = format!("<office:master-styles><style:handout-master><draw:page-thumbnail/><draw:frame presentation:class=\"header\"/>{inside}</style:handout-master>");
        let b = String::from_utf8(deck("", "", "")).unwrap().replacen("<office:master-styles>", &handout, 1);
        read(b.as_bytes()).warnings.iter().any(|w| w.contains("patrones de notas"))
    };
    assert_eq!((lost(""), lost("<draw:rect/>")), (false, true));
}
