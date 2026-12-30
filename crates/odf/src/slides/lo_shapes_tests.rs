//! What LibreOffice writes for its own shapes and that others have no reason to: paths without a box,
//! corners that do not stretch, faces with a shade, and old shapes that never wrap their text.
use super::draw_tests::{odg, part, round_trip};
use super::model::{Kind, Rect, Shape};

const RED: &str = r##"<style:style style:name="g" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000"/></style:style>"##;

/// The slide of a page with a custom shape of 4 x 2 cm, and the content written back.
fn custom(geometry: &str) -> (String, String) {
    let page = format!(r#"<draw:custom-shape draw:name="F" draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><text:p>Ab</text:p><draw:enhanced-geometry {geometry}/></draw:custom-shape>"#);
    let (pptx, back) = round_trip(&odg("", "", RED, &page));
    (part(&pptx, "ppt/slides/slide1.xml"), part(&back, "content.xml"))
}
/// The content written back for a page with one old shape, and its slide.
fn plain(style: &str, shape: &str) -> (String, String) {
    let auto = format!(r##"<style:style style:name="g" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000" {style}/></style:style>"##);
    let (pptx, back) = round_trip(&odg("", "", &auto, shape));
    (part(&pptx, "ppt/slides/slide1.xml"), part(&back, "content.xml"))
}

#[test]
fn a_path_without_its_box_is_in_the_units_of_libreoffice() {
    let (slide, _) = custom(r#"draw:type="mso-spt100" draw:enhanced-path="M 0 0 L 21600 10800 0 21600 Z N""#);
    assert!(slide.contains("<a:path w=\"21600\" h=\"21600\""), "{slide}");
}

#[test]
fn a_path_that_stretches_keeps_its_corners() {
    // Twice as wide as tall: 43200 units across, and the right edge goes with them.
    let (slide, _) = custom(r#"svg:viewBox="0 0 21600 21600" draw:type="non-primitive" draw:path-stretchpoint-x="10800" draw:path-stretchpoint-y="10800" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 5400 21600 Z N""#);
    assert!(slide.contains("<a:path w=\"43200\" h=\"21600\""), "{slide}");
    assert!(slide.contains("<a:pt x=\"43200\" y=\"0\"/>") && slide.contains("<a:pt x=\"5400\" y=\"21600\"/>"), "{slide}");
}

#[test]
fn the_values_of_its_shapes_are_those_of_the_preset() {
    let (slide, _) = custom(r#"svg:viewBox="0 0 21600 21600" draw:type="octagon" draw:modifiers="2160" draw:enhanced-path="M 0 0 L 21600 0 21600 21600 Z N""#);
    assert!(slide.contains("prst=\"octagon\"") && slide.contains("fmla=\"val 10000\""), "{slide}");
}

#[test]
fn shapes_that_libreoffice_would_stretch_are_not_written_as_its_own() {
    for (prst, own) in [("octagon", "octagon"), ("plus", "cross"), ("heart", "heart"), ("sun", "sun"), ("flowChartAlternateProcess", "flowchart-alternate-process")] {
        let (_, back) = custom(&format!(r#"draw:type="ooxml-{prst}""#));
        assert!(back.contains(&format!("draw:type=\"ooxml-{prst}\"")) && !back.contains(&format!("draw:type=\"{own}\"")), "{back}");
    }
}

#[test]
fn the_faces_of_its_shapes_have_their_shade() {
    let faces = r#"draw:enhanced-path="M 0 0 L 21600 0 21600 21600 Z N M 0 0 L 21600 0 10800 10800 Z N M 21600 0 L 21600 21600 10800 10800 Z N M 21600 21600 L 0 21600 10800 10800 Z N M 0 21600 L 0 0 10800 10800 Z N""#;
    let (slide, _) = custom(&format!(r#"svg:viewBox="0 0 21600 21600" draw:type="quad-bevel" {faces}"#));
    assert!(slide.contains("fill=\"lighten") && slide.contains("fill=\"darken"), "{slide}");
    let (slide, _) = custom(&format!(r#"svg:viewBox="0 0 21600 21600" draw:type="non-primitive" {faces}"#));
    assert!(!slide.contains("fill=\"lighten") && !slide.contains("fill=\"darken"), "{slide}");
}

#[test]
fn old_shapes_never_wrap_their_text() {
    for shape in ["rect", "ellipse"] {
        let page = format!(r#"<draw:{shape} draw:name="F" draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="3cm" svg:height="2cm"><text:p>Uno dos tres cuatro cinco seis</text:p></draw:{shape}>"#);
        let (slide, back) = plain(r#"fo:wrap-option="wrap" draw:textarea-horizontal-align="center""#, &page);
        assert!(slide.contains("wrap=\"none\"") && slide.contains("anchorCtr=\"1\""), "{slide}");
        assert!(back.contains(&format!("<draw:{shape} draw:name=\"F\"")), "{back}");
        assert!(back.contains("draw:textarea-horizontal-align=\"center\""), "{back}");
    }
}

/// Its block of text has a side of its own or, when it has none, each paragraph has it in the box.
#[test]
fn text_of_an_old_shape_is_where_its_paragraphs_say() {
    let auto = |across: &str| {
        let pars: String = ["start", "center", "end"].iter().map(|a| format!(r#"<style:style style:name="{a}" style:family="paragraph"><style:paragraph-properties fo:text-align="{a}"/></style:style>"#)).collect();
        format!(r##"<style:style style:name="g" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="solid" draw:fill-color="#ff0000" {across}/></style:style>{pars}"##)
    };
    // What the paragraphs are, whether the block is centred, and what is written back.
    let cases: [(&[&str], bool, &str); 5] = [(&["start"], false, "left"), (&["center"], true, "center"), (&["end"], false, "right"), (&["center", "center"], true, "center"), (&["start", "center", "end"], false, "justify")];
    for across in ["", r#"draw:textarea-horizontal-align="justify""#] {
        for (pars, centred, wanted) in &cases {
            let text: String = pars.iter().map(|a| format!(r#"<text:p text:style-name="{a}">Uno</text:p>"#)).collect();
            let page = format!(r#"<draw:rect draw:name="F" draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="3cm" svg:height="2cm">{text}</draw:rect>"#);
            let (pptx, back) = round_trip(&odg("", "", &auto(across), &page));
            let (slide, back) = (part(&pptx, "ppt/slides/slide1.xml"), part(&back, "content.xml"));
            assert!(slide.contains("wrap=\"none\"") && slide.contains("anchorCtr=\"1\"") == *centred, "{across} {pars:?}: {slide}");
            // What it said is said again; otherwise, what is the same.
            let wanted = if across.is_empty() { wanted } else { "justify" };
            assert!(back.contains(&format!("draw:textarea-horizontal-align=\"{wanted}\"")), "{across} {pars:?}: {back}");
        }
    }
}

#[test]
fn old_shapes_keep_their_corners_and_their_angles() {
    let (_, back) = plain("", r#"<draw:rect draw:name="F" draw:style-name="g" draw:corner-radius="0.5cm" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"/>"#);
    assert!(back.contains("<draw:rect draw:name=\"F\"") && back.contains("draw:corner-radius=\"0.5cm\""), "{back}");
    let (_, back) = plain("", r#"<draw:ellipse draw:name="F" draw:style-name="g" draw:kind="section" draw:start-angle="30" draw:end-angle="200" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"/>"#);
    let angle = |k: &str| -> f64 { back.split_once(&format!("draw:{k}-angle=\"")).unwrap().1.split("deg").next().unwrap().parse().unwrap() };
    assert!(back.contains("<draw:ellipse draw:name=\"F\"") && back.contains("draw:kind=\"section\""), "{back}");
    assert!((angle("start") - 30.).abs() < 0.1 && (angle("end") - 200.).abs() < 0.1, "{back}");
}

/// A size as big as a file can say does not stop the program.
#[test]
fn an_enormous_rounded_rectangle_is_written() {
    let mut f = Shape::fresh(Kind::Geom { prst: "roundRect".into(), aj: vec![("adj".into(), i64::MAX)] });
    f.bbox = Rect { w: i64::MAX, h: i64::MAX, ..Default::default() };
    f.extras.push((super::extras::PLAIN.into(), "1".into()));
    assert!(super::write_odp::plain_shape(&f).is_some_and(|p| p.0 == "draw:rect"));
}

#[test]
fn where_a_shape_is_seen_survives() {
    let rect = |k: &str| format!(r#"<draw:rect xmlns:drawooo="http://openoffice.org/2010/draw" draw:name="F" draw:style-name="g" drawooo:display="{k}" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"/>"#);
    // Only for the printer, LibreOffice does not show it either.
    for (k, hidden) in [("printer", true), ("screen", false), ("none", true)] {
        let (slide, back) = plain("", &rect(k));
        assert_eq!(slide.contains("hidden=\"1\""), hidden, "{k}: {slide}");
        assert!(back.contains(&format!("drawooo:display=\"{k}\"")), "{k}: {back}");
    }
}

/// The same with the shapes of a master page.
#[test]
fn what_is_only_for_the_printer_is_printed_in_a_master_too() {
    let rect = |k: &str, x: u32| format!(r##"<draw:rect xmlns:drawooo="http://openoffice.org/2010/draw" draw:style-name="mg" drawooo:display="{k}" svg:x="{x}cm" svg:y="1cm" svg:width="1cm" svg:height="1cm"/>"##);
    let objects = r##"<style:style style:name="mg" style:family="graphic"><style:graphic-properties draw:stroke="none" draw:fill="solid" draw:fill-color="#ff0000"/></style:style>"##;
    let master = format!(r#"<style:master-page style:name="N" style:page-layout-name="PM1">{}{}{}</style:master-page>"#, rect("printer", 1), rect("screen", 4), rect("always", 8));
    let file = super::draw_tests::saved_by(&super::draw_tests::odg(objects, &master, "", ""), "LibreOffice/26.8", "draw:master-page-name=\"M\"", "draw:master-page-name=\"N\"");
    let mut e = presentation::edit::Editor::new(super::to_pptx(&file).unwrap().bytes).unwrap();
    let mut f = render::Fonts::default();
    // The ones that are not the paper.
    let places = |p: &layout::Page| p.commands.iter().filter_map(|c| if let render::Command::Rect { x, w, .. } = c { (*w < 100.).then_some((x / 72. * 2.54).round() as i32) } else { None }).collect::<Vec<_>>();
    assert_eq!(places(&e.page(0, &mut f).unwrap()), [4, 8]);
    assert!(e.printed(0, false, &mut f).is_none());
    assert_eq!(places(&e.printed(0, true, &mut f).unwrap()), [1, 8]);
}

/// The slide of a shape with that gradient, turned or not, and what is written back.
fn blended(gradient: &str, transform: &str) -> (String, String) {
    let auto = r##"<style:style style:name="g" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G"/></style:style>"##;
    let common = format!(r##"<draw:gradient draw:name="G" draw:start-color="#cc0000" draw:end-color="#ffff80" {gradient}/>"##);
    let page = format!(r#"<draw:rect draw:name="F" draw:style-name="g" svg:width="4cm" svg:height="2cm" {transform}/>"#);
    let (pptx, back) = round_trip(&odg(&common, "", auto, &page));
    (part(&pptx, "ppt/slides/slide1.xml"), part(&back, "styles.xml") + &part(&back, "content.xml"))
}
const STILL: &str = r#"svg:x="1cm" svg:y="1cm""#;
const TURNED: &str = r#"draw:transform="rotate (0.5235987755982988) translate (3cm 5cm)""#;

#[test]
fn a_turned_square_gradient_is_the_same_when_it_comes_back() {
    for (style, at) in [("rectangular", STILL), ("square", TURNED), ("ellipsoid", STILL)] {
        let (_, back) = blended(&format!(r#"draw:style="{style}" draw:cx="20%" draw:cy="70%" draw:angle="30deg" draw:border="25%""#), at);
        for said in [format!("draw:style=\"{style}\""), "draw:cx=\"20%\" draw:cy=\"70%\"".into(), "draw:angle=\"30deg\"".into(), "draw:border=\"25%\"".into()] {
            assert!(back.contains(&said), "{style} {said} {back}");
        }
    }
}

#[test]
fn a_gradient_does_not_turn_with_the_shapes_of_libreoffice() {
    let (slide, back) = blended(r#"draw:style="linear" draw:angle="0deg""#, TURNED);
    assert!(slide.contains("<a:gradFill rotWithShape=\"0\">") && slide.contains("<a:lin ang=\"5400000\""), "{slide}");
    assert!(back.contains("draw:angle=\"0deg\""), "{back}");
    assert!(blended(r#"draw:style="linear" draw:angle="0deg""#, STILL).0.contains("<a:gradFill rotWithShape=\"1\">"));
}

#[test]
fn a_gradient_with_less_intensity_is_darker() {
    let (slide, _) = blended(r#"draw:style="linear" draw:start-intensity="50%" draw:end-intensity="0%""#, STILL);
    assert!(slide.contains("val=\"660000\"") && slide.contains("val=\"000000\"") && !slide.contains("FFFF80"), "{slide}");
}

#[test]
fn a_gradient_chosen_here_is_not_that_of_the_file() {
    use presentation::{edit::Editor, FillLook, Gradient, Spread};
    let auto = r##"<style:style style:name="g" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="gradient" draw:fill-gradient-name="G"/></style:style>"##;
    let common = r##"<draw:gradient draw:name="G" draw:style="ellipsoid" draw:cx="50%" draw:cy="50%" draw:start-color="#cc0000" draw:end-color="#ffff80"/>"##;
    let (pptx, _) = round_trip(&odg(common, "", auto, &format!(r#"<draw:rect draw:name="F" draw:style-name="g" svg:width="4cm" svg:height="2cm" {STILL}/>"#)));
    let mut e = Editor::new(pptx).unwrap();
    let id = e.draw(0, &mut render::Fonts::default()).unwrap().1[0].id;
    e.set_fill(0, &[id], &FillLook::Gradient(Gradient { spread: Spread::Radial, ..Gradient::two(0xFF0000, 0x0000FF) }), 0.).unwrap();
    let back = super::from_pptx_drawing(&e.bytes().unwrap()).unwrap().bytes;
    let x = part(&back, "styles.xml") + &part(&back, "content.xml");
    assert!(x.contains("draw:style=\"radial\"") && !x.contains("ellipsoid"), "{x}");
}

/// The slide of a table of three by three made with a template of LibreOffice, and what is written back.
fn templated(uses: &str, cell: &str) -> (String, String) {
    let part_of = |k: &str, s: &str| format!(r#"<table:{k} table:style-name="{s}"/>"#);
    let parts = [("first-row", "title"), ("last-row", "title"), ("first-column", "title"), ("last-column", "title"), ("body", "normal"), ("odd-rows", "banded"), ("odd-columns", "upright")].map(|p| part_of(p.0, p.1)).concat();
    let style = |n: &str, parent: &str, body: &str| format!(r#"<style:style style:name="{n}" style:family="table-cell"{parent}>{body}</style:style>"#);
    let filled = |c: &str| format!(r##"<loext:graphic-properties draw:fill="solid" draw:fill-color="#{c}"/>"##);
    let of = r#" style:parent-style-name="default""#;
    let common = [
        style("default", "", r##"<loext:graphic-properties fo:padding-left="0.1cm" fo:padding-right="0.1cm" fo:padding-top="0.1cm" fo:padding-bottom="0.1cm"/><style:paragraph-properties fo:border="0.5pt solid #00aa00"/>"##),
        style("title", of, &(filled("111111") + r##"<style:text-properties fo:color="#fefefe"/>"##)),
        style("banded", of, &filled("222222")),
        style("upright", of, &filled("444444")),
        style("normal", of, &filled("333333")),
        format!(r#"<table:table-template table:name="T">{parts}</table:table-template>"#),
    ].concat();
    let auto = style("c1", "", cell);
    let row = r#"<table:table-row>"#.to_string() + &r#"<table:table-cell table:style-name="c1"><text:p>a</text:p></table:table-cell>"#.repeat(3) + "</table:table-row>";
    let page = format!(r#"<draw:frame draw:name="F" svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="3cm"><table:table table:template-name="T" {uses}>{}{}</table:table></draw:frame>"#, "<table:table-column/>".repeat(3), row.repeat(3));
    let (pptx, back) = round_trip(&odg(&common, "", &auto, &page));
    (part(&pptx, "ppt/slides/slide1.xml"), part(&back, "content.xml"))
}
/// The fill of each cell, one digit each.
fn fills(slide: &str) -> String {
    slide.split("<a:tcPr").skip(1).map(|c| {
        let c = c.split("</a:tcPr>").next().unwrap();
        let after = c.rsplit("</a:lnB>").next().unwrap();
        after.split_once("srgbClr val=\"").map_or('-', |x| x.1.chars().next().unwrap())
    }).collect()
}

#[test]
fn a_table_has_the_look_of_its_template() {
    let (slide, back) = templated(r#"table:use-first-row-styles="true" table:use-banding-rows-styles="true""#, "");
    assert_eq!(fills(&slide), "111222333", "{slide}");
    // The letters of the title, the lines and the margins too.
    // In the run and after it.
    assert_eq!(slide.matches("FEFEFE").count(), 3 * 2, "{slide}");
    assert_eq!(slide.matches("00AA00").count(), 9 * 4, "{slide}");
    assert!(slide.contains("marL=\"36000\""), "{slide}");
    assert!(back.contains("draw:fill-color=\"#111111\"") && back.contains("fo:border-left=\"0.5pt solid #00aa00\""), "{back}");
}

#[test]
fn the_parts_of_a_template_go_in_order() {
    let on = |v: &[&str]| fills(&templated(&v.iter().map(|k| format!("table:use-{k}-styles=\"true\" ")).collect::<String>(), "").0);
    assert_eq!(on(&[]), "333333333");
    assert_eq!(on(&["last-row"]), "333333111");
    assert_eq!(on(&["first-column", "last-column"]), "131131131");
    // Where no band of rows says anything, that of columns does.
    assert_eq!(on(&["banding-rows", "banding-columns"]), "343222343");
}

#[test]
fn a_cell_says_more_than_its_template() {
    let (slide, _) = templated(r#"table:use-first-row-styles="true""#, r##"<loext:graphic-properties draw:fill="solid" draw:fill-color="#999999"/><style:paragraph-properties fo:border="2pt solid #0000bb"/>"##);
    assert_eq!(fills(&slide), "999999999", "{slide}");
    assert!(slide.contains("0000BB") && !slide.contains("00AA00") && slide.contains("FEFEFE"), "{slide}");
}

#[test]
fn two_cells_share_the_wider_line() {
    use super::model::{Cell, Color, Line, Table};
    let line = |width| Some(Line { color: Some(Color::from_rgb(width as u32)), width, ..Default::default() });
    let cell = |w: i64| Cell { borders: [line(w), line(w), line(w), line(w)], cols: 1, rows: 1, ..Default::default() };
    let mut t = Table { cols: vec![1, 1], rows: vec![(1, vec![cell(1), cell(5)]), (1, vec![cell(3), Cell { borders: Default::default(), ..cell(1) }])], ..Default::default() };
    super::table_style::share_borders(&mut t);
    let w = |r: usize, c: usize| t.rows[r].1[c].borders.clone().map(|l| l.map_or(0, |l| l.width));
    assert_eq!([w(0, 0), w(0, 1)], [[1, 5, 1, 3], [5, 5, 5, 5]]);
    assert_eq!([w(1, 0), w(1, 1)], [[3, 3, 3, 3], [3, 0, 5, 0]]);
}

/// A rectangle and an ellipse of 4 x 2 cm that lean as much as they are tall.
#[test]
fn a_shape_that_leans_does_so() {
    let k = 1f64.atan();
    let of = |tag: &str| plain("", &format!(r#"<draw:{tag} draw:name="F" draw:style-name="g" svg:width="4cm" svg:height="2cm" draw:transform="skewX ({k}) translate (3cm 1cm)"/>"#));
    let (slide, back) = of("rect");
    // From 1 to 7 cm, with the top at the right.
    assert!(slide.contains("<a:off x=\"360000\" y=\"360000\"/><a:ext cx=\"2160000\" cy=\"720000\"/>"), "{slide}");
    assert!(slide.contains("<a:moveTo><a:pt x=\"720000\" y=\"0\"/></a:moveTo><a:lnTo><a:pt x=\"2160000\" y=\"0\"/></a:lnTo><a:lnTo><a:pt x=\"1440000\" y=\"720000\"/></a:lnTo><a:lnTo><a:pt x=\"0\" y=\"720000\"/>"), "{slide}");
    assert!(!back.contains("<draw:rect"), "{back}");
    let (slide, _) = of("ellipse");
    assert!(slide.contains("cubicBezTo") && slide.contains("cx=\"2160000\""), "{slide}");
}

/// More red and another gamma: OOXML has neither, so they go along with the picture.
#[test]
fn a_picture_keeps_the_colours_only_libreoffice_changes() {
    use presentation::edit::Editor;
    const GREY: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAADklEQVR4nGNIAQMGCAUAIN4EsWejomQAAAAASUVORK5CYII=";
    let mut e = Editor::blank();
    let png = crate::text::base64(GREY).unwrap();
    e.insert_image(0, png, "png", 200, 200).unwrap();
    let odp = super::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let odp = super::tests::relayout(&odp, &|n, t| if n == "content.xml" { t.replacen("<style:graphic-properties ", "<style:graphic-properties draw:red=\"50%\" draw:green=\"0%\" draw:gamma=\"200%\" ", 9) } else { t });
    let mid = super::to_pptx(&odp).unwrap().bytes;
    assert!(part(&mid, "ppt/slides/slide1.xml").contains("tint=\"50 0 0 200\""), "{}", part(&mid, "ppt/slides/slide1.xml"));
    let shown = super::tests::open(&mid, "tint");
    let look = shown.pages[0].commands.iter().find_map(|c| if let render::Command::Figure(f) = c { if let Some(render::Paint::Image { look, .. }) = &f.fill { Some(*look) } else { None } } else { None }).unwrap();
    let mut px = [0xFF646464];
    look.apply(&mut px);
    assert_eq!(px, [0xFFF1A0A0]);
    let content = part(&super::from_pptx(&mid).unwrap().bytes, "content.xml");
    assert!(content.contains("draw:red=\"50%\"") && content.contains("draw:gamma=\"200%\"") && !content.contains("draw:green"), "{content}");
}

/// The pictures of a fill stay upright in ODF, may be a part of their shape and have rows out of step.
#[test]
fn pictures_that_fill_a_shape_do_not_turn_and_keep_their_parts() {
    let with = |attrs: &str, turn: &str| {
        let page = format!(r#"<draw:rect draw:style-name="b" svg:width="4cm" svg:height="2cm" draw:transform="{turn}translate (3cm 4cm)"/>"#);
        let auto = format!(r#"<style:style style:name="b" style:family="graphic"><style:graphic-properties draw:fill="bitmap" draw:fill-image-name="Pic" {attrs}/></style:style>"#);
        super::to_pptx(&super::fidelity_tests::with_picture(&auto, &page)).unwrap().bytes
    };
    let mid = with(r#"style:repeat="repeat" draw:fill-image-width="25%" draw:fill-image-height="50%" draw:tile-repeat-offset="50% vertical""#, "");
    let slide = part(&mid, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:blipFill rotWithShape=\"0\">") && slide.contains("tile=\"25 50 50 vertical\""), "{slide}");
    let content = part(&super::from_pptx(&mid).unwrap().bytes, "content.xml");
    for t in ["draw:fill-image-width=\"25%\"", "draw:fill-image-height=\"50%\"", "draw:tile-repeat-offset=\"50% vertical\""] {
        assert!(content.contains(t), "{t}: {content}");
    }
    // Of another size, it no longer is that part.
    let slide = slide.replacen("cx=\"1440000\"", "cx=\"2880000\"", 1);
    let other = super::tests::relayout(&mid, &|n, t| if n == "ppt/slides/slide1.xml" { slide.clone() } else { t });
    let content = part(&super::from_pptx(&other).unwrap().bytes, "content.xml");
    assert!(content.contains("draw:fill-image-width=\"1.000cm\"") && content.contains("draw:fill-image-height=\"50%\""), "{content}");
    // Once, in the middle of the upright box around a turned shape (2 x 4 cm).
    let once = with(r#"style:repeat="no-repeat" draw:fill-image-width="1cm" draw:fill-image-height="1cm" draw:fill-image-ref-point="center""#, "rotate (1.5707963267949) ");
    let slide = part(&once, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:fillRect l=\"25000\" t=\"37500\" r=\"25000\" b=\"37500\"/>"), "{slide}");
    let content = part(&super::from_pptx(&once).unwrap().bytes, "content.xml");
    assert!(content.contains("draw:fill-image-width=\"1.000cm\" draw:fill-image-height=\"1.000cm\""), "{content}");
    // It is painted upright: its corners go along the axes of the page.
    let shown = super::tests::open(&once, "upright");
    let m = shown.pages[0].commands.iter().find_map(|c| if let render::Command::Figure(f) = c { if let Some(render::Paint::Image { m, .. }) = &f.fill { Some(*m) } else { None } } else { None }).unwrap();
    assert!((m[0] - 28.35).abs() < 0.1 && m[1].abs() < 0.01 && m[2].abs() < 0.01 && (m[3] - 28.35).abs() < 0.1, "{m:?}");
}

/// The line of a picture goes around it, without hiding its edges.
#[test]
fn the_line_of_a_picture_is_outside() {
    let auto = r##"<style:style style:name="b" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.2cm" svg:stroke-color="#ff0000"/></style:style>"##;
    let page = r#"<draw:frame draw:style-name="b" svg:x="2cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#;
    let mid = super::to_pptx(&super::fidelity_tests::with_picture(auto, page)).unwrap().bytes;
    let shown = super::tests::open(&mid, "rim");
    let (first, last) = shown.pages[0].commands.iter().find_map(|c| if let render::Command::Figure(f) = c { f.stroke.map(|_| (f.contours[0].0[0], f.contours[0].0[2])) } else { None }).unwrap();
    // A millimetre further than the picture at each side.
    let cm = 72. / 2.54;
    for (is, should) in [(first.0, 1.9), (first.1, 0.9), (last.0, 6.1), (last.1, 3.1)] {
        assert!((is - should * cm).abs() < 0.05, "{first:?} {last:?}");
    }
    let content = part(&super::from_pptx(&mid).unwrap().bytes, "content.xml");
    assert!(content.contains("svg:stroke-width=\"0.2cm\""), "{content}");
}

/// The glow of the text of a shape, which in PPTX is that of its letters.
#[test]
fn text_with_a_glow_keeps_it() {
    let glow = r##"draw:fill="none"/><style:text-properties loext:glow-text-radius="0.2cm" loext:glow-text-color="#00cc00" loext:glow-text-transparency="30%""##;
    let (slide, content) = plain(glow, r#"<draw:rect draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="2cm"><text:p>One</text:p><text:p>two</text:p></draw:rect>"#);
    assert_eq!(slide.matches("<a:effectLst><a:glow rad=\"72000\"><a:srgbClr val=\"00CC00\"><a:alpha val=\"70000\"/></a:srgbClr></a:glow></a:effectLst>").count(), 2, "{slide}");
    for t in ["loext:glow-text-radius=\"0.200cm\"", "loext:glow-text-color=\"#00cc00\"", "loext:glow-text-transparency=\"30%\""] {
        assert!(content.contains(t), "{t}: {content}");
    }
}

/// LibreOffice kerns the letters of its drawings, and so do we: it has to be said.
#[test]
fn letters_are_kerned() {
    let (_, back) = round_trip(&odg("", "", RED, ""));
    let styles = part(&back, "styles.xml");
    let own = styles.split("<style:default-style style:family=\"graphic\">").nth(1).unwrap().split("</style:default-style>").next().unwrap();
    assert!(own.contains("style:letter-kerning=\"true\""), "{own}");
}

/// What is said of letters that OOXML has no word for goes along with each run.
#[test]
fn letters_keep_what_only_odf_says_of_them() {
    let through = |attrs: &str| {
        let auto = format!(r#"<style:style style:name="t" style:family="text"><style:text-properties {attrs}/></style:style>"#);
        let page = r#"<draw:rect svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="2cm"><text:p>One <text:span text:style-name="t">two</text:span></text:p></draw:rect>"#;
        let (pptx, back) = round_trip(&odg("", "", &auto, page));
        (part(&pptx, "ppt/slides/slide1.xml"), part(&back, "content.xml"))
    };
    for t in [
        r#"style:text-scale="150%""#,
        r#"style:letter-kerning="false""#,
        r#"style:font-relief="embossed""#,
        r#"style:text-emphasize="dot above""#,
        r##"style:text-overline-style="wave" style:text-overline-width="bold" style:text-overline-color="#cc0000""##,
        r#"style:text-position="50% 100%""#,
        r#"fo:font-weight="300""#,
        r#"fo:text-transform="capitalize""#,
    ] {
        let (slide, content) = through(t);
        assert_eq!(slide.matches("letters=").count(), 1, "{t}: {slide}");
        let style = content.split("<style:text-properties").find(|s| s.contains(t)).unwrap_or_else(|| panic!("{t}: {content}"));
        let name = t.split('=').next().unwrap();
        assert_eq!(style.split("/>").next().unwrap().matches(&format!("{name}=")).count(), 1, "{style}");
    }
    let (_, content) = through(r#"style:text-line-through-style="solid" style:text-line-through-text="/""#);
    assert!(content.contains("style:text-line-through-text=\"/\""), "{content}");
    // What is as usual takes nothing.
    let (slide, _) = through(r#"style:text-scale="100%" style:font-relief="none" style:text-emphasize="none" style:letter-kerning="true" fo:font-weight="bold" style:text-line-through-text="/""#);
    assert!(!slide.contains("letters="), "{slide}");
    // Nor does what cannot be.
    let (slide, _) = through(r#"style:text-scale="1&quot;;x=3""#);
    assert!(!slide.contains("letters="), "{slide}");
}
/// Raised letters that are lowered later do not go back.
#[test]
fn letters_that_changed_say_what_they_are_now() {
    let c = |bold, base| super::model::Char { bold, base, more: Some("fo:font-weight=300;style:text-position=50% 100%;style:text-scale=90%".into()), ..Default::default() };
    let odf = |c: super::model::Char, before: &str| {
        let mut s = before.to_string();
        super::letters::to_odf(&mut s, &c);
        s
    };
    assert_eq!(odf(c(Some(true), Some(-20)), " fo:font-weight=\"bold\" style:text-position=\"-20% 58%\""), " fo:font-weight=\"bold\" style:text-position=\"-20% 58%\" style:text-scale=\"90%\"");
    assert_eq!(odf(c(Some(false), Some(50)), " fo:font-weight=\"normal\" style:text-position=\"50% 58%\""), " fo:font-weight=\"300\" style:text-position=\"50% 100%\" style:text-scale=\"90%\"");
}

/// What is typed in LibreOffice in a shape saved without text goes in the middle, and not in a corner.
#[test]
fn a_shape_without_text_has_the_place_of_its_text() {
    for shape in [r#"<draw:rect draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"/>"#, r#"<draw:custom-shape draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><draw:enhanced-geometry draw:type="diamond"/></draw:custom-shape>"#, r#"<draw:polygon draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm" svg:viewBox="0 0 400 200" draw:points="0,0 400,0 200,200"/>"#] {
        let (_, content) = plain("", shape);
        let style = content.split("<style:style style:name=\"gr").nth(1).unwrap().split("</style:style>").next().unwrap();
        for t in ["draw:textarea-horizontal-align=\"center\"", "draw:textarea-vertical-align=\"middle\"", "<style:paragraph-properties fo:text-align=\"center\"/>"] {
            assert_eq!(style.matches(t).count(), 1, "{t}: {style}");
        }
    }
}

/// In LibreOffice the points of a path can be moved, and those of a custom shape cannot.
#[test]
fn the_paths_of_a_presentation_are_still_paths() {
    let shapes = [
        r#"<draw:polyline svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm" svg:viewBox="0 0 400 200" draw:points="0,200 200,0 400,200"/>"#,
        r#"<draw:polygon svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm" svg:viewBox="0 0 400 200" draw:points="0,200 200,0 400,200"><text:p>Ab</text:p></draw:polygon>"#,
        r#"<draw:path svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm" svg:viewBox="0 0 400 200" svg:d="M0 200c0-100 200-200 400-200"/>"#,
    ];
    let mid = super::to_pptx(&super::fidelity_tests::with_picture("", &shapes.concat())).unwrap().bytes;
    let content = part(&super::from_pptx(&mid).unwrap().bytes, "content.xml");
    for t in ["<draw:polyline", "<draw:polygon", "<draw:path"] {
        assert!(content.contains(t), "{t}: {content}");
    }
    assert!(!content.contains("<draw:custom-shape"), "{content}");
}

/// What is not used here of where a text goes is said again, unless the text or the shape changed.
#[test]
fn where_libreoffice_puts_a_text_is_kept() {
    let kept = ["draw:fit-to-size=\"true\"", "style:shrink-to-fit=\"false\"", "draw:textarea-horizontal-align=\"right\"", "text:animation=\"scroll\"", "text:animation-steps=\"0.1cm\"", "fo:min-height=\"1.5cm\""];
    let style = format!(r#"<style:style style:name="k" style:family="graphic"><style:graphic-properties fo:wrap-option="wrap" {}/></style:style>"#, kept.join(" "));
    let shape = |k: &str| format!(r#"<draw:custom-shape draw:style-name="k" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm">{k}<draw:enhanced-geometry draw:type="diamond"/></draw:custom-shape>"#);
    for text in ["<text:p>Ab</text:p>", ""] {
        let mid = super::to_pptx(&super::fidelity_tests::with_picture(&style, &shape(text))).unwrap().bytes;
        let back = |b: &[u8]| part(&super::from_pptx(b).unwrap().bytes, "content.xml");
        let content = back(&mid);
        // It is as if it was not said, where there is no text to shrink.
        for k in kept.into_iter().filter(|k| !text.is_empty() || !k.contains("shrink")) {
            assert_eq!(content.matches(k).count(), 1, "{text:?} {k}: {content}");
        }
        let change = |from: &str, to: &str| {
            let mut q = ooxml::Package::from_bytes(mid.clone()).unwrap();
            let n = "ppt/slides/slide1.xml";
            let x = String::from_utf8(q.part(n).unwrap()).unwrap();
            assert!(x.contains(from), "{x}");
            q.set(n, x.replacen(from, to, 1).into_bytes());
            back(&q.write().unwrap())
        };
        // Smaller: it may be so now.
        let small = change("cy=\"720000\"", "cy=\"360000\"");
        assert!(small.contains(kept[0]) && !small.contains("fo:min-height"), "{small}");
        if !text.is_empty() {
            let center = change("<a:bodyPr", "<a:bodyPr anchorCtr=\"1\"");
            assert!(!kept.iter().any(|k| center.contains(k)), "{center}");
            // On another side, but as stretched as it is seen here.
            let right = change("<a:p>", "<a:p><a:pPr algn=\"r\"/>");
            assert!(right.contains(kept[0]) && right.contains(kept[3]) && right.contains("fo:text-align=\"end\""), "{right}");
        }
    }
}

/// LibreOffice puts a text wider than its shape on the side the shape itself says, not its paragraphs.
#[test]
fn a_text_wider_than_its_shape_stays_on_its_side() {
    let place = r#"svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm""#;
    let geometry = "<draw:enhanced-geometry draw:type=\"rectangle\"/>";
    let shapes = [("rect", "", ""), ("ellipse", "", ""), ("polygon", r#" svg:viewBox="0 0 400 200" draw:points="0,0 400,0 400,200 0,200""#, ""), ("custom-shape", "", geometry)];
    for (tag, more, inside) in shapes {
        // What the shape says of its text, its paragraphs and the shape as if it was one; and what is saved in it.
        for (side, align, own, saved) in [
            ("justify", "center", "center", "center"),
            ("justify", "right", "right", "right"),
            ("justify", "start", "start", ""),
            // It is not a side for LibreOffice, which draws them from the left edge.
            ("justify", "end", "end", ""),
            ("justify", "center", "", ""),
            ("justify", "right", "end", ""),
            ("justify", "end", "right", "right"),
            ("justify", "center", "right", "right"),
            ("center", "center", "center", ""),
            ("center", "end", "end", ""),
            ("right", "center", "center", ""),
        ] {
            let paragraph = |n: &str, v: &str| format!(r#"<style:style style:name="{n}" style:family="paragraph"><style:paragraph-properties fo:text-align="{v}"/></style:style>"#);
            let styles = format!(
                r##"<style:style style:name="k" style:family="graphic"><style:graphic-properties draw:fill="solid" draw:fill-color="#eeeeee" draw:textarea-horizontal-align="{side}" draw:textarea-vertical-align="middle" fo:wrap-option="no-wrap"/></style:style>{}{}"##,
                paragraph("q", align),
                if own.is_empty() { String::new() } else { paragraph("own", own) }
            );
            let whole = if own.is_empty() { "" } else { r#" draw:text-style-name="own""# };
            let body = format!(r#"<draw:{tag} draw:style-name="k"{whole} {place}{more}><text:p text:style-name="q">One two three four</text:p><text:p text:style-name="q">Ab</text:p>{inside}</draw:{tag}>"#);
            let mid = super::to_pptx(&super::fidelity_tests::with_picture(&styles, &body)).unwrap().bytes;
            // What is written in the style of the shape: its side, and that of its text.
            let written = |mid: &[u8]| {
                let content = part(&super::from_pptx(mid).unwrap().bytes, "content.xml");
                let name = content.split_once(&format!("<draw:{tag}")).and_then(|c| c.1.split_once("draw:style-name=\"")).and_then(|c| c.1.split_once('"')).unwrap_or_else(|| panic!("{tag}: {content}")).0;
                let style = content.split_once(&format!("<style:style style:name=\"{name}\"")).unwrap().1.split_once("</style:style>").unwrap().0;
                ["draw:textarea-horizontal-align", "fo:text-align"].map(|n| style.split_once(&format!("{n}=\"")).map_or("", |v| v.1.split_once('"').unwrap().0).to_string())
            };
            let [said, align_said] = written(&mid);
            // Nothing said is as "justify".
            assert!(said == side || side == "justify" && said.is_empty(), "{tag} {side} {align} {own}: {said}");
            assert_eq!(align_said, saved, "{tag} {side} {align} {own}");
            // Without what it was in ODF, as one of a PPTX, a path has the side of its paragraphs.
            if tag == "polygon" && side == "justify" && align != "start" {
                let mut q = ooxml::Package::from_bytes(mid).unwrap();
                let n = "ppt/slides/slide1.xml";
                let x = String::from_utf8(q.part(n).unwrap()).unwrap();
                let (before, after) = x.split_once(" frame=\"").unwrap_or((&x, "\""));
                q.set(n, format!("{before}{}", after.split_once('"').unwrap().1).into_bytes());
                let expected = if align == "center" { ["center", ""] } else { ["", "right"] };
                assert_eq!(written(&q.write().unwrap()), expected, "{align} {own}");
            }
        }
    }
}

/// The default style of LibreOffice says that nothing wraps, and its text boxes do. With a background, that they
/// had or that is given here, they are written as shapes, whose text would be in one line.
#[test]
fn a_text_box_with_a_background_wraps() {
    let default = r#"<style:default-style style:family="graphic"><style:graphic-properties fo:wrap-option="no-wrap"/></style:default-style>"#;
    let page = r#"<draw:frame draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><draw:text-box><text:p>Several words in it</text:p></draw:text-box></draw:frame>"#;
    for fill in ["draw:fill=\"solid\" draw:fill-color=\"#ddffdd\"", "draw:fill=\"none\""] {
        let auto = format!(r#"<style:style style:name="g" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties {fill} draw:auto-grow-height="true" draw:auto-grow-width="false" fo:min-height="1.5cm"/></style:style>"#);
        let mid = super::to_pptx(&odg(default, "", &auto, page)).unwrap().bytes;
        let slide = part(&mid, "ppt/slides/slide1.xml");
        let mut q = ooxml::Package::from_bytes(mid).unwrap();
        // The other one, as after choosing a background.
        q.set("ppt/slides/slide1.xml", slide.replace("<a:noFill/>", "<a:solidFill><a:srgbClr val=\"DDFFDD\"/></a:solidFill>").into_bytes());
        let content = part(&super::from_pptx_drawing(&q.write().unwrap()).unwrap().bytes, "content.xml");
        assert!(content.contains("<draw:custom-shape") && content.contains("fo:wrap-option=\"wrap\"") && !content.contains("no-wrap"), "{content}");
        assert!(content.contains("fo:min-height=\"1.5cm\""), "{content}");
    }
}

/// A text box that gets wider with its text does not stretch it in LibreOffice.
#[test]
fn a_stretched_text_stays_so_without_a_background() {
    let default = r#"<style:default-style style:family="graphic"><style:graphic-properties fo:wrap-option="no-wrap"/></style:default-style>"#;
    let auto = r##"<style:style style:name="g" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:fill="solid" draw:fill-color="#ddffdd" draw:fit-to-size="true" draw:auto-grow-height="false"/></style:style>"##;
    let page = r#"<draw:custom-shape draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><text:p>Ab</text:p><draw:enhanced-geometry draw:type="rectangle"/></draw:custom-shape>"#;
    let mid = super::to_pptx(&odg(default, "", auto, page)).unwrap().bytes;
    let slide = part(&mid, "ppt/slides/slide1.xml");
    let mut q = ooxml::Package::from_bytes(mid).unwrap();
    q.set("ppt/slides/slide1.xml", slide.replace("<a:solidFill><a:srgbClr val=\"DDFFDD\"/></a:solidFill>", "<a:noFill/>").into_bytes());
    let content = part(&super::from_pptx_drawing(&q.write().unwrap()).unwrap().bytes, "content.xml");
    assert!(content.contains("<draw:text-box>") && content.contains("draw:fit-to-size=\"true\"") && !content.contains("draw:auto-grow-width=\"true\""), "{content}");
}

/// Those raised here are written as big as they are drawn (`presentation::text`), and the others as they were.
#[test]
fn raised_letters_are_as_big_as_they_were_seen() {
    let auto = r#"<style:style style:name="T" style:family="text"><style:text-properties style:text-position="33% 58%"/></style:style>"#;
    let page = r#"<draw:custom-shape svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"><text:p><text:span text:style-name="T">Ab</text:span></text:p><draw:enhanced-geometry draw:type="rectangle"/></draw:custom-shape>"#;
    let mid = super::to_pptx(&odg("", "", auto, page)).unwrap().bytes;
    let slide = part(&mid, "ppt/slides/slide1.xml");
    assert!(slide.contains("baseline=\"33000\""), "{slide}");
    for (now, is) in [("33000", "33% 58%"), ("-25000", "-25% 66%")] {
        let mut q = ooxml::Package::from_bytes(mid.clone()).unwrap();
        q.set("ppt/slides/slide1.xml", slide.replace("baseline=\"33000\"", &format!("baseline=\"{now}\"")).into_bytes());
        let content = part(&super::from_pptx_drawing(&q.write().unwrap()).unwrap().bytes, "content.xml");
        assert!(content.contains(&format!("style:text-position=\"{is}\"")), "{is}: {content}");
    }
}

/// The oldest shapes do nothing of what they say of wrapping their text or growing with it.
#[test]
fn what_an_old_shape_cannot_do_is_not_kept() {
    let look = r#"fo:wrap-option="wrap" draw:auto-grow-height="true" draw:textarea-horizontal-align="right""#;
    let (slide, back) = plain(look, r#"<draw:rect draw:name="F" draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="3cm" svg:height="2cm"><text:p>Ab</text:p><text:p>Cd</text:p></draw:rect>"#);
    assert!(slide.contains(";draw:textarea-horizontal-align=right\"") && !slide.contains("auto-grow"), "{slide}");
    assert!(back.contains("draw:textarea-horizontal-align=\"right\""), "{back}");
}

/// An arrowhead is as big as ODF says, not one of three sizes, and a new one is as long as wide.
#[test]
fn arrowheads_are_as_big_as_they_were() {
    let marker = r#"<draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>"#;
    let auto = r##"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.1cm" svg:stroke-color="#000000" draw:marker-start="Arrow" draw:marker-start-width="0.3cm" draw:marker-end="Arrow" draw:marker-end-width="0.9cm" draw:marker-end-center="true"/></style:style>"##;
    let line = r#"<draw:line draw:style-name="g" svg:x1="1cm" svg:y1="1cm" svg:x2="6cm" svg:y2="1cm"/>"#;
    let mid = super::to_pptx(&odg(marker, "", auto, line)).unwrap().bytes;
    let slide = part(&mid, "ppt/slides/slide1.xml");
    assert!(slide.contains("tips=\"36000;0 108000 162000 0;1 324000 486000 1\""), "{slide}");
    let back = |b: &[u8]| {
        let b = super::from_pptx(b).unwrap().bytes;
        (part(&b, "content.xml"), part(&b, "styles.xml"))
    };
    let (content, styles) = back(&mid);
    for t in ["draw:marker-start=\"Arrow\"", "draw:marker-start-width=\"0.3cm\"", "draw:marker-end=\"Arrow\"", "draw:marker-end-width=\"0.9cm\"", "draw:marker-end-center=\"true\""] {
        assert_eq!(content.matches(t).count(), 1, "{t}: {content}");
    }
    assert!(styles.contains("viewBox=\"0 0 20 30\""), "{styles}");
    // Another line, or another size of one of the heads: as here, for what changed.
    let change = |from: &str, to: &str| {
        let mut q = ooxml::Package::from_bytes(mid.clone()).unwrap();
        assert!(slide.contains(from), "{from}: {slide}");
        q.set("ppt/slides/slide1.xml", slide.replacen(from, to, 1).into_bytes());
        back(&q.write().unwrap())
    };
    let (content, styles) = change("w=\"36000\"", "w=\"72000\"");
    assert!(content.contains("draw:marker-start-width=\"0.6cm\"") && content.contains("draw:marker-end-width=\"1cm\"") && content.contains("draw:marker-end=\"Arrow_20_equal\""), "{content}");
    assert!(styles.contains("draw:name=\"Arrow_20_equal\" draw:display-name=\"Arrow equal\" svg:viewBox=\"0 0 20 20\""), "{styles}");
    let (content, _) = change(" w=\"lg\" len=\"lg\"", "");
    assert!(content.contains("draw:marker-start-width=\"0.3cm\"") && content.contains("draw:marker-end-width=\"0.3cm\""), "{content}");
}

/// The line of a caption leaves the box from where LibreOffice traces it, and it is still a caption
/// when it is saved, until its line is another one.
#[test]
fn a_caption_has_the_line_that_libreoffice_traces() {
    let marker = r#"<draw:marker draw:name="Arrow" svg:viewBox="0 0 20 30" svg:d="M10 0l-10 30h20z"/>"#;
    let odg = |more: &str, corner: &str, x: &str, y: &str| {
        let auto = format!(r##"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.1cm" svg:stroke-color="#000000" draw:fill="none" draw:marker-end="Arrow" draw:marker-end-width="0.9cm"{more}/></style:style>"##);
        odg(marker, "", &auto, &format!(r#"<draw:caption draw:style-name="g" svg:x="5cm" svg:y="5cm" svg:width="4cm" svg:height="2cm"{corner} draw:caption-point-x="{x}" draw:caption-point-y="{y}"><text:p>Here</text:p></draw:caption>"#))
    };
    let read = |more: &str, x: &str, y: &str| {
        let mid = super::to_pptx(&odg(more, "", x, y)).unwrap().bytes;
        let s = part(&mid, "ppt/slides/slide1.xml");
        let prst = s.split("prst=\"borderCallout").nth(1).unwrap()[..1].to_string();
        // In hundredths of the box, down and across, from the box to the tip.
        let aj: Vec<i64> = s.split("fmla=\"val ").skip(1).map(|v| v[..v.find('"').unwrap()].parse::<i64>().unwrap() / 1000).collect();
        (prst, aj)
    };
    let kind = |k: &str| format!(" draw:caption-type=\"{k}\"");
    let two = |v: [i64; 4]| ("1".to_string(), v.to_vec());
    let three = |v: [i64; 6]| ("2".to_string(), v.to_vec());
    // It leaves from the side, though the tip is further down than across.
    assert_eq!(read(&kind("angled-line"), "-1cm", "5cm"), two([50, 0, 250, -25]));
    assert_eq!(read("", "-1cm", "5cm"), three([50, 0, 50, -12, 250, -25]));
    assert_eq!(read(&kind("angled-connector-line"), "6cm", "0cm"), three([50, 100, 50, 125, 0, 150]));
    // Along an edge.
    assert_eq!(read(&kind("straight-line"), "-1cm", "5cm"), two([100, 50, 100, -25]));
    assert_eq!(read(&(kind("straight-line") + " draw:caption-escape-direction=\"vertical\""), "-1cm", "5cm"), two([50, 0, 250, 0]));
    // From another side, from the best one, from another place, apart, and with a bend that is not halfway.
    assert_eq!(read(" draw:caption-escape-direction=\"vertical\"", "-1cm", "5cm"), three([100, 50, 175, 50, 250, -25]));
    assert_eq!(read(" draw:caption-escape-direction=\"auto\"", "-1cm", "5cm"), three([50, 0, 50, -12, 250, -25]));
    assert_eq!(read(" draw:caption-escape-direction=\"auto\"", "1cm", "5cm"), three([100, 50, 175, 50, 250, 25]));
    assert_eq!(read(" draw:caption-escape=\"25%\"", "-1cm", "5cm"), three([25, 0, 25, -12, 250, -25]));
    assert_eq!(read(" draw:caption-escape=\"0.2cm\" draw:caption-gap=\"0.4cm\"", "-2cm", "5cm"), three([10, -10, 10, -30, 250, -50]));
    assert_eq!(read(" draw:caption-fit-line-length=\"false\" draw:caption-line-length=\"0.4cm\"", "-1cm", "5cm"), three([50, 0, 50, -10, 250, -25]));
    assert_eq!(read(" draw:caption-fit-line-length=\"false\" draw:caption-line-length=\"0.4cm\"", "6cm", "5cm"), three([50, 100, 50, 110, 250, 150]));
    // Its end is at the box, and is written where it was.
    let mid = super::to_pptx(&odg(" draw:caption-escape=\"25%\" draw:caption-gap=\"0.1cm\"", " draw:corner-radius=\"0.3cm\"", "-1cm", "5cm")).unwrap().bytes;
    let slide = part(&mid, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:headEnd type=\"triangle\"") && !slide.contains("<a:tailEnd type"), "{slide}");
    let back = |x: String| {
        let mut q = ooxml::Package::from_bytes(mid.clone()).unwrap();
        q.set("ppt/slides/slide1.xml", x.into_bytes());
        part(&super::from_pptx(&q.write().unwrap()).unwrap().bytes, "content.xml")
    };
    let o = back(slide.clone());
    for t in ["<draw:caption ", "draw:caption-point-x=\"-1cm\"", "draw:caption-point-y=\"5cm\"", "draw:corner-radius=\"0.3cm\"", "draw:marker-end=\"Arrow\"", "draw:marker-end-width=\"0.9cm\"", "draw:caption-type=\"angled-connector-line\"", "draw:caption-escape=\"25%\"", "draw:caption-gap=\"0.1cm\""] {
        assert_eq!(o.matches(t).count(), 1, "{t}: {o}");
    }
    assert!(!o.contains("draw:marker-start"), "{o}");
    // With its line moved by hand it is a callout.
    let bend = slide.split("adj3\" fmla=\"val ").nth(1).unwrap().split('"').next().unwrap();
    let o = back(slide.replace(&format!("adj3\" fmla=\"val {bend}\""), "adj3\" fmla=\"val 90000\""));
    assert!(o.contains("<draw:custom-shape ") && !o.contains("draw:caption") && o.contains("draw:marker-start=\"Arrow\""), "{o}");
}

/// LibreOffice says the family of the font in the styles with a name, and only its font in what is changed by hand.
#[test]
fn a_text_has_the_font_of_its_nearest_style() {
    let text = |p: &str| format!("<style:text-properties {p}/>");
    let auto = format!(
        r#"<style:style style:name="g" style:family="graphic" style:parent-style-name="named"/><style:style style:name="P" style:family="paragraph">{}</style:style><style:style style:name="T" style:family="text">{}</style:style>"#,
        text(r#"style:font-name="Gentium 1""#), text(r#"style:font-name="Cousine""#)
    );
    let named = format!(r#"<style:style style:name="named" style:family="graphic">{}</style:style>"#, text(r#"style:font-name="Arimo" fo:font-family="Arimo""#));
    let faces = r#"<office:font-face-decls><style:font-face style:name="Gentium 1" svg:font-family="'Gentium Plus'"/></office:font-face-decls>"#;
    let rect = r#"<draw:rect draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="9cm" svg:height="3cm"><text:p>one</text:p><text:p text:style-name="P">two<text:span text:style-name="T">three</text:span></text:p></draw:rect>"#;
    let b = super::draw_tests::saved_by(&odg(&named, "", &auto, rect), "LibreOffice/26.8.3.1$Linux_X86_64", "<office:automatic-styles>", &format!("{faces}<office:automatic-styles>"));
    let mid = super::to_pptx(&b).unwrap().bytes;
    let fonts = |s: &str| s.split("<a:latin typeface=\"").skip(1).map(|v| v.split('"').next().unwrap().to_string()).collect::<Vec<_>>();
    let seen = fonts(part(&mid, "ppt/slides/slide1.xml").split("<p:txBody>").nth(1).unwrap());
    assert_eq!(seen.iter().filter(|f| *f != "Arimo").collect::<Vec<_>>(), ["Gentium Plus", "Cousine", "Gentium Plus"], "with the end of the paragraph: {seen:?}");
    let back = part(&super::from_pptx(&mid).unwrap().bytes, "content.xml");
    assert!(back.contains("Gentium Plus") && back.contains("Cousine"), "{back}");
}

/// A dimension line below its points, and what it says that is not drawn here.
#[test]
fn what_a_dimension_line_says_is_kept() {
    let odg = |more: &str| {
        let auto = format!(r##"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#000000" draw:show-unit="true"{more}/></style:style>"##);
        odg("", "", &auto, r#"<draw:measure draw:style-name="g" svg:x1="1cm" svg:y1="3cm" svg:x2="5cm" svg:y2="3cm"/>"#)
    };
    let of = |more: &str| super::to_pptx(&odg(more)).unwrap().bytes;
    let slide = |b: &[u8]| part(b, "ppt/slides/slide1.xml");
    let distance = |b: &[u8]| slide(b).split(" measure=\"").nth(1).unwrap().split('"').next().unwrap().split(' ').nth(4).unwrap().to_string();
    let said = " draw:placing=\"below\" draw:line-distance=\"1cm\" draw:guide-overhang=\"0.6cm\" draw:start-guide=\"0.8cm\" draw:measure-align=\"inside\" draw:unit=\"pc\"";
    let mid = of(said);
    assert_eq!((distance(&mid), distance(&of(" draw:line-distance=\"1cm\""))), ("-28.346".to_string(), "28.346".to_string()));
    let back = |b: &[u8]| part(&super::from_pptx(b).unwrap().bytes, "content.xml");
    let o = back(&mid);
    for t in said.trim().split(" draw:").map(|t| format!(" draw:{}", t.trim_start_matches("draw:"))).chain([" draw:measure-vertical-align=\"automatic\"".into()]) {
        assert_eq!(o.matches(&t).count(), 1, "{t}: {o}");
    }
    // The inch, however it is called.
    for inch in ["in", "inch"] {
        assert!(back(&of(&format!(" draw:unit=\"{inch}\""))).contains(" draw:unit=\"in\""));
    }
    // Another look is that of here.
    let mut q = ooxml::Package::from_bytes(mid.clone()).unwrap();
    q.set("ppt/slides/slide1.xml", slide(&mid).replace(" measure=\"2 ", " measure=\"3 ").into_bytes());
    let o = back(&q.write().unwrap());
    assert!(o.contains("draw:line-distance=\"-1cm\"") && o.contains("draw:decimal-places=\"3\"") && !o.contains("draw:placing") && !o.contains("guide"), "{o}");
}

/// Each line is as tall as its letters if they need more than the least height, and what is added is not over the first one.
#[test]
fn lines_have_their_least_height_and_what_is_added() {
    use presentation::{edit::ParaFormat, Spacing};
    let run = |style: &str, t: &str| format!("<text:span text:style-name=\"{style}\">{t}</text:span>");
    let of = |says: &str| {
        let size = |n: &str, pt: u8| format!("<style:style style:name=\"{n}\" style:family=\"text\"><style:text-properties fo:font-size=\"{pt}pt\"/></style:style>");
        // Its parent says another height, which is not that of this one.
        let auto = format!("{}{}<style:style style:name=\"Q\" style:family=\"paragraph\"><style:paragraph-properties fo:line-height=\"300%\"/></style:style><style:style style:name=\"P\" style:family=\"paragraph\" style:parent-style-name=\"Q\"><style:paragraph-properties {says}/></style:style>", size("s", 10), size("b", 30));
        let br = "<text:line-break/>";
        let page = format!("<draw:rect draw:name=\"R\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"9cm\" svg:height=\"9cm\"><text:p text:style-name=\"P\">{}{br}{}{br}{}</text:p><text:p text:style-name=\"P\">{}</text:p></draw:rect>", run("s", "one"), run("b", "two"), run("s", "three"), run("s", "four"));
        super::to_pptx(&odg("", "", &auto, &page)).unwrap().bytes
    };
    let rows = |b: &[u8]| -> Vec<f32> { drawn(b.to_vec()).iter().filter_map(|c| if let render::Command::Text { y, .. } = c { Some(*y) } else { None }).collect() };
    let steps = |b: &[u8]| rows(b).windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>();
    let near = |a: &[f32], b: &[f32]| assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.05), "{a:?} {b:?}");
    let (plain, exact) = (of("fo:line-height=\"100%\""), of("fo:line-height=\"20pt\""));
    let (least, added) = (of("style:line-height-at-least=\"20pt\""), of("style:line-spacing=\"6pt\""));
    let (p, x) = (steps(&plain), steps(&exact));
    // The big line needs more, and the small ones less.
    near(&steps(&least), &[p[0], x[1], x[2]]);
    near(&steps(&added), &[p[0] + 6., p[1] + 6., p[2] + 6.]);
    near(&rows(&added)[..1], &rows(&plain)[..1]);
    near(&rows(&least)[..1], &rows(&exact)[..1]);
    near(&steps(&of("style:line-height-at-least=\"2pt\"")), &p);
    let (x_steps, steps_of) = (x.clone(), |b: &[u8]| steps(b));
    // PowerPoint has the closest thing to it.
    let slide = |b: &[u8]| part(b, "ppt/slides/slide1.xml");
    assert!(slide(&least).contains("<a:lnSpc><a:spcPct val=\"100000\"/>") && slide(&of("style:line-height-at-least=\"50pt\"")).contains("<a:lnSpc><a:spcPts val=\"5000\"/>"));
    assert!(slide(&added).contains("<a:lnSpc><a:spcPct val=\"1173"), "{}", slide(&added));
    let mut said = [(&least, "style:line-height-at-least=\"20pt\""), (&added, "style:line-spacing=\"6pt\"")];
    for (b, says) in &mut said {
        let b_was: &[u8] = b;
        for back in [super::from_pptx_drawing(b), super::from_pptx(b)] {
            let c = part(&back.unwrap().bytes, "content.xml");
            assert!(c.contains(&*says) && !c.contains("fo:line-height"), "{c}");
        }
        // Changed by another program that keeps the extension, it is what it says.
        let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
        let x = slide(b);
        let mut v = x.split("<a:lnSpc>");
        let start = v.next().unwrap().to_string();
        let y = v.fold(start, |y, t| y + "<a:lnSpc><a:spcPts val=\"2000\"/></a:lnSpc>" + t.split_once("</a:lnSpc>").unwrap().1);
        q.set("ppt/slides/slide1.xml", y.into_bytes());
        let other = q.write().unwrap();
        near(&steps(&other), &x_steps);
        assert!(part(&super::from_pptx(&other).unwrap().bytes, "content.xml").contains("fo:line-height=\"20pt\""));
        // Changed here, it is what was chosen.
        let mut e = presentation::edit::Editor::new(b.to_vec()).unwrap();
        let (id, body) = e.draw(0, &mut render::Fonts::default()).unwrap().1.iter().find_map(|s| Some((s.id, s.text.as_ref()?.body))).unwrap();
        e.paragraphs(0, id, body, 0, 1, ParaFormat::Spacing { line: Some(Spacing::Lines(1.)), before: None, after: None }, &[(0, 0); 2]).unwrap();
        near(&steps(&e.bytes().unwrap()), &p);
        // Made to fit another size, all is scaled.
        let mut e = presentation::edit::Editor::new(b.to_vec()).unwrap();
        let (w, h) = e.sizes();
        e.set_slide_size(w * 2., h * 2., true).unwrap();
        let b = e.bytes().unwrap();
        near(&steps(&b), &steps_of(b_was).iter().map(|v| v * 2.).collect::<Vec<_>>());
        assert!(!slide(&b).contains("with=\"spcPts 2000\""), "{}", slide(&b));
        assert!(slide(&b).contains("least=\"4000\"") || slide(&b).contains("added=\"1200\""), "{}", slide(&b));
    }
}

/// What is written beside the length of a dimension line, or instead of it, is seen and stays.
#[test]
fn the_words_of_a_dimension_line() {
    let field = "<text:measure text:kind=\"value\">8</text:measure><text:s/><text:measure text:kind=\"unit\">cm</text:measure>";
    for (words, seen, kept) in [
        (format!("<text:p>Width: {field} &amp; more</text:p>"), "Width: 8 cm & more", format!("<text:p>Width: {field} &amp; more</text:p>")),
        (format!("<text:p><text:span>{field}</text:span> net</text:p>"), "8 cm net", format!("<text:p>{field} net</text:p>")),
        ("<text:p>about</text:p><text:p>five</text:p>".into(), "about five", "<text:p>about</text:p><text:p>five</text:p>".into()),
        (format!("<text:p>{field}</text:p>"), "8 cm", format!("<text:p>{field}</text:p>")),
        ("<text:p/>".into(), "8 cm", format!("<text:p>{field}</text:p>")),
    ] {
        let auto = "<style:style style:name=\"g\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"solid\" draw:show-unit=\"true\"/></style:style>";
        let mut b = super::to_pptx(&odg("", "", auto, &format!("<draw:measure draw:style-name=\"g\" svg:x1=\"1cm\" svg:y1=\"3cm\" svg:x2=\"9cm\" svg:y2=\"3cm\">{words}</draw:measure>"))).unwrap().bytes;
        for _ in 0..2 {
            let t = drawn(b.clone()).into_iter().find_map(|c| if let render::Command::Text { shape, .. } = c { Some(shape.text.to_string()) } else { None });
            assert_eq!(t.as_deref(), Some(seen), "{words}");
            let o = super::from_pptx_drawing(&b).unwrap().bytes;
            let c = part(&o, "content.xml");
            assert!(c.contains(&kept), "{kept}: {c}");
            b = super::to_pptx(&o).unwrap().bytes;
        }
    }
}

/// A dimension line has the letters LibreOffice gave it, and the unit it chooses by itself.
#[test]
fn the_length_of_a_dimension_line_has_its_letters() {
    let of = |unit: &str, letters: &str| {
        let auto = format!("<style:style style:name=\"g\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"solid\" svg:stroke-color=\"#0000ff\" draw:show-unit=\"true\"{unit}/></style:style><style:style style:name=\"P\" style:family=\"paragraph\"><style:text-properties {letters}/></style:style>");
        super::to_pptx(&odg("", "", &auto, "<draw:measure draw:style-name=\"g\" svg:x1=\"1cm\" svg:y1=\"3cm\" svg:x2=\"9cm\" svg:y2=\"3cm\"><text:p text:style-name=\"P\"><text:measure text:kind=\"value\">8</text:measure></text:p></draw:measure>")).unwrap().bytes
    };
    let seen = |b: &[u8]| {
        drawn(b.to_vec())
            .into_iter()
            .find_map(|c| if let render::Command::Text { size, color, shape, .. } = c { Some((size, color, shape.text.to_string(), shape.width)) } else { None })
            .unwrap()
    };
    let back = |b: &[u8]| part(&super::from_pptx_drawing(b).unwrap().bytes, "content.xml");
    let big = of("", "fo:font-size=\"18pt\" fo:font-weight=\"bold\" fo:color=\"#cc0000\" fo:text-transform=\"uppercase\" style:text-underline-style=\"solid\" fo:background-color=\"#ffff66\" fo:font-family=\"Carlito\"");
    let thin = of("", "fo:font-size=\"18pt\" fo:text-transform=\"uppercase\" fo:font-family=\"Carlito\"");
    assert_eq!((seen(&big).0, seen(&big).1, &*seen(&big).2), (18., 0xcc0000, "8 CM"));
    assert!(seen(&big).3 != seen(&thin).3, "bold");
    let c = back(&big);
    for t in ["fo:font-size=\"18pt\"", "fo:font-weight=\"bold\"", "fo:color=\"#cc0000\"", "fo:text-transform=\"uppercase\"", "text-underline-style=\"solid\"", "fo:background-color=\"#ffff66\"", "fo:font-family=\"Carlito\"", "draw:unit=\"automatic\""] {
        assert!(c.contains(t), "{t}: {c}");
    }
    assert!(back(&of(" draw:unit=\"cm\"", "fo:font-size=\"9pt\"")).contains("draw:unit=\"cm\""));
    // One that says no colour is black, and one of here has that of its line, there too.
    assert_eq!(seen(&of("", "fo:font-size=\"9pt\"")).1, 0);
    let mut e = presentation::edit::Editor::new(big.clone()).unwrap();
    e.set_scale(ooxml::drawing_scale::Scale::new(1, 1, ooxml::drawing_scale::Unit::Mm).unwrap()).unwrap();
    assert!(back(&e.bytes().unwrap()).contains("draw:unit=\"mm\""), "chosen here");
    let ours = super::to_pptx(&odg("", "", "<style:style style:name=\"g\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"solid\" svg:stroke-color=\"#0000ff\"/></style:style>", "<draw:measure draw:style-name=\"g\" svg:x1=\"1cm\" svg:y1=\"3cm\" svg:x2=\"9cm\" svg:y2=\"3cm\"/>")).unwrap().bytes;
    let first = seen(&ours);
    let b = super::from_pptx_drawing(&ours).unwrap().bytes;
    let again = super::to_pptx(&b).unwrap().bytes;
    assert!((first.0, first.1, &*first.2) == (10., 0x0000ff, "8") && seen(&again) == first && !part(&again, "ppt/slides/slide1.xml").contains("figures="), "{first:?}");
}

/// A margin that goes out of the box is none in a PPTX, and what it was in an ODP.
#[test]
fn margins_that_go_out_are_kept() {
    let auto = r#"<style:style style:name="P" style:family="paragraph"><style:paragraph-properties fo:margin-left="-0.5cm" fo:margin-right="-0.25cm" fo:text-indent="0.1cm"/></style:style>"#;
    let page = r#"<draw:frame svg:x="3cm" svg:y="3cm" svg:width="8cm" svg:height="2cm"><draw:text-box><text:p text:style-name="P">out</text:p></draw:text-box></draw:frame>"#;
    let mid = super::to_pptx(&super::fidelity_tests::with_picture(auto, page)).unwrap().bytes;
    let slide = part(&mid, "ppt/slides/slide1.xml");
    assert!(slide.contains("marL=\"0\"") && slide.contains("marR=\"0\""), "{slide}");
    let of = |b: &[u8]| part(&super::from_pptx(b).unwrap().bytes, "content.xml");
    let back = of(&mid);
    assert!(back.contains("fo:margin-left=\"-0.5cm\"") && back.contains("fo:margin-right=\"-0.25cm\""), "{back}");
    // Another one given since is the one there is.
    let mut q = ooxml::Package::from_bytes(mid).unwrap();
    q.set("ppt/slides/slide1.xml", slide.replace("marL=\"0\"", "marL=\"360000\"").into_bytes());
    let back = of(&q.write().unwrap());
    assert!(back.contains("fo:margin-left=\"1cm\"") && back.contains("fo:margin-right=\"-0.25cm\""), "{back}");
}

/// Of a shape with a name only its box is known: it is said that it does not lean.
#[test]
fn a_shape_that_cannot_lean_says_so() {
    let of = |tag: &str, inside: &str| super::to_pptx(&super::fidelity_tests::with_picture("", &format!(r#"<draw:{tag} svg:width="4cm" svg:height="2cm" draw:transform="skewX (0.4) translate (3cm 4cm)">{inside}</draw:{tag}>"#))).unwrap().warnings;
    assert_eq!(of("custom-shape", r#"<draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:type="diamond" draw:enhanced-path="M 10800 0 L 21600 10800 10800 21600 0 10800 10800 0 Z N"/>"#), ["Algunas formas inclinadas salen derechas."]);
    assert!(of("rect", "").is_empty());
}

/// A slanted picture is drawn slanted, and written back as it was, turned or not.
#[test]
fn a_slanted_picture_stays_slanted() {
    for turn in ["", "rotate (0.5) "] {
        let page = format!(r#"<draw:frame svg:width="4cm" svg:height="2cm" draw:transform="skewX (0.4636476) {turn}translate (3cm 4cm)"><draw:image xlink:href="Pictures/a.png"/></draw:frame>"#);
        let mid = super::to_pptx(&super::fidelity_tests::with_picture("", &page)).unwrap().bytes;
        let mut q = ooxml::Package::from_bytes(mid.clone()).unwrap();
        let shown = presentation::read(&mut q, &mut render::Fonts::default(), &mut |_| {}).unwrap();
        let v = shown.pages[0].commands.iter().find_map(|c| if let render::Command::Figure(f) = c { f.fill.as_ref().map(|_| f.contours[0].0.clone()) } else { None }).unwrap();
        let cm = 72. / 2.54;
        // Its bottom is half its height to the left of its top, whose corner is where it was.
        let (s, c) = if turn.is_empty() { (0f32, 1f32) } else { 0.5f32.sin_cos() };
        for (p, (x, y)) in v.iter().zip([(0., 0.), (4., 0.), (3., 2.), (-1., 2.)]) {
            let want = ((3. + x * c + y * s) * cm, (4. - x * s + y * c) * cm);
            assert!((p.0 - want.0).abs() < 0.2 && (p.1 - want.1).abs() < 0.2, "{turn}{v:?} {want:?}");
        }
        assert_eq!(super::measured::any_in_pptx(&mid), [super::measured::LEAN_ONLY_HERE]);
        let o = part(&super::from_pptx(&mid).unwrap().bytes, "content.xml");
        let t = o.split("draw:transform=\"").nth(1).unwrap().split('"').next().unwrap();
        assert!(t.starts_with("skewX (0.4636") && t.contains("rotate") != turn.is_empty() && t.ends_with("translate (3cm 4cm)"), "{t}");
        assert!(o.contains("svg:width=\"4cm\"") && o.contains("svg:height=\"2cm\""), "{o}");
    }
}

fn drawn(mid: Vec<u8>) -> Vec<render::Command> {
    let mut q = ooxml::Package::from_bytes(mid).unwrap();
    presentation::read(&mut q, &mut render::Fonts::default(), &mut |_| {}).unwrap().pages.remove(0).commands
}
/// Two rows or columns go in each copy of a picture whose rows or columns are out of step.
#[test]
fn rows_out_of_step_are_drawn() {
    let size = |step: &str| {
        let auto = format!(r#"<style:style style:name="b" style:family="graphic"><style:graphic-properties draw:fill="bitmap" draw:fill-image-name="Pic" style:repeat="repeat" draw:fill-image-width="1cm" draw:fill-image-height="1cm" {step}/></style:style>"#);
        let page = r#"<draw:rect draw:style-name="b" svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm"/>"#;
        // That picture is only as far as its size: one that can be drawn instead.
        let mut q = ooxml::Package::from_bytes(super::to_pptx(&super::fidelity_tests::with_picture(&auto, page)).unwrap().bytes).unwrap();
        let name = q.names().find(|n| n.contains("/media/")).unwrap().to_string();
        q.set(&name, render::pattern::picture("pct50", 0, None).unwrap().to_vec());
        let v = drawn(q.write().unwrap());
        let m = v.iter().find_map(|c| if let render::Command::Figure(f) = c { if let Some(render::Paint::Tiled(t)) = &f.fill { Some(t.m) } else { None } } else { None }).unwrap();
        [m[0], m[3]]
    };
    let one = size("");
    assert_eq!(size("draw:tile-repeat-offset=\"50% horizontal\""), [one[0], one[1] * 2.]);
    assert_eq!(size("draw:tile-repeat-offset=\"50% vertical\""), [one[0] * 2., one[1]]);
}
#[test]
fn a_connector_of_lines_is_drawn_with_its_bits() {
    let points = |kind: &str| {
        let auto = r##"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#000000"/></style:style>"##;
        let page = format!(r#"<draw:connector draw:style-name="g" draw:type="{kind}" svg:x1="1cm" svg:y1="1cm" svg:x2="5cm" svg:y2="4cm" svg:d="M1000 1000v500l4000 2000v500"/>"#);
        drawn(super::to_pptx(&odg("", "", auto, &page)).unwrap().bytes).iter().find_map(|c| if let render::Command::Figure(f) = c { Some(f.contours[0].0.iter().map(|p| [p.0, p.1].map(|v| (v * 25.4 / 72.).round() as i32)).collect::<Vec<_>>()) } else { None }).unwrap()
    };
    assert_eq!(points("lines"), [[10, 10], [10, 15], [50, 35], [50, 40]]);
    assert_eq!(points("line"), [[10, 10], [50, 40]]);
}

/// What a table of LibreOffice has besides its cells goes and comes back.
#[test]
fn a_table_keeps_template_shadow_hatch_and_borders() {
    let common = r##"<draw:hatch draw:name="H" draw:style="double" draw:color="#0000aa" draw:distance="0.3cm" draw:rotation="0"/>"##;
    let cell = |n: &str, body: &str| format!(r#"<style:style style:name="{n}" style:family="table-cell">{body}</style:style>"#);
    let border = |n: &str, b: &str| cell(n, &format!(r##"<style:paragraph-properties fo:border="3pt {b} #cc0000"/>"##));
    let auto = [
        r##"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:shadow="visible" draw:shadow-offset-x="0.2cm" draw:shadow-offset-y="0.2cm" draw:shadow-color="#808080"/></style:style>"##.to_string(),
        cell("c0", r#"<loext:graphic-properties draw:fill="hatch" draw:fill-hatch-name="H"/>"#),
        border("c1", "double"),
        border("c2", "dash-dot"),
        border("c3", "dash-dot-dot"),
        border("c4", "fine-dashed"),
        cell("c5", ""),
    ].concat();
    let cells: String = (0..6).map(|k| format!(r#"<table:table-cell table:style-name="c{k}"><text:p>a</text:p></table:table-cell>"#)).collect();
    let page = |template: &str| format!(r#"<draw:frame draw:name="F" draw:style-name="g" draw:layer="Mine" svg:x="1cm" svg:y="1cm" svg:width="12cm" svg:height="1cm"><table:table table:template-name="{template}">{}<table:table-row>{cells}</table:table-row></table:table></draw:frame>"#, "<table:table-column/>".repeat(6));
    let (pptx, back) = round_trip(&odg(common, "", &auto, &page("blue-dark")));
    let (content, styles) = (part(&back, "content.xml"), part(&back, "styles.xml"));
    for t in ["table:template-name=\"blue-dark\"", "draw:shadow=\"visible\"", "draw:shadow-offset-x=\"0.2cm\"", "draw:layer=\"Mine\"", "3pt double #cc0000", "3pt dash-dot #cc0000", "3pt dash-dot-dot #cc0000", "3pt fine-dashed #cc0000", "style:border-line-width-left=\"0.0353cm 0.0353cm 0.0353cm\""] {
        assert!(content.contains(t), "{t}: {content}");
    }
    assert!(styles.contains("draw:distance=\"0.300cm\""), "{styles}");
    // What the last cell does not say, it must not take from the template.
    let last = content.split("<table:table-cell").nth(6).unwrap().split('"').nth(1).unwrap().to_string();
    let last = content.split(&format!("style:name=\"{last}\"")).nth(1).unwrap().split("</style:style>").next().unwrap();
    assert!(last.contains("draw:fill=\"none\"") && last.contains("fo:border-right=\"none\""), "{last}");
    // With a style chosen here, it has no template.
    let slide = part(&pptx, "ppt/slides/slide1.xml").replace(ooxml::table_styles::PLAIN, "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}");
    let other = super::tests::relayout(&pptx, &|n, t| if n == "ppt/slides/slide1.xml" { slide.clone() } else { t });
    let content = part(&super::from_pptx(&other).unwrap().bytes, "content.xml");
    assert!(!content.contains("blue-dark") && content.contains("{5C22544A"), "{content}");
    // A name nobody knows is of no use.
    let (_, back) = round_trip(&odg(common, "", &auto, &page("Mine")));
    assert!(!part(&back, "content.xml").contains("template-name=\"Mine\""));
}

const FONTWORK: [&str; 12] = ["style=\"slant-x\"", "adjust=\"right\"", "distance=\"0.4cm\"", "start=\"1cm\"", "mirror=\"true\"", "outline=\"true\"", "hide-form=\"true\"", "shadow=\"slant\"", "shadow-color=\"#c0c0c0\"", "shadow-transparence=\"30%\"", "shadow-offset-x=\"-0.1cm\"", "shadow-offset-y=\"0.3cm\""];

/// The slide and what is written back of a shape whose text goes along it.
fn curved(says: &str, tag: &str, at: &str) -> (String, String) {
    let text = "<text:p>Along</text:p>";
    plain(says, &format!("<draw:{tag} xmlns:drawooo=\"http://openoffice.org/2010/draw\" draw:name=\"F\" draw:style-name=\"g\" {at}>{text}</draw:{tag}>"))
}
#[test]
fn a_text_along_a_shape_is_the_same_when_it_comes_back() {
    let all = FONTWORK.map(|v| format!(" drawooo:fontwork-{v}")).concat();
    let place = r#"svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm""#;
    for (tag, at) in [("ellipse", place.to_string()), ("rect", place.to_string()), ("path", format!(r#"{place} svg:viewBox="0 0 4000 2000" svg:d="M0 0c1000 0 2000 2000 4000 2000""#)), ("line", r#"svg:x1="1cm" svg:y1="1cm" svg:x2="5cm" svg:y2="3cm""#.into())] {
        let (_, back) = curved(&all, tag, &at);
        for v in FONTWORK {
            assert!(back.contains(&format!(" drawooo:fontwork-{v}")), "{tag} {v}: {back}");
        }
    }
    // What none of them can say is not written, nor is any without the first.
    for says in [r#" drawooo:fontwork-style="none" drawooo:fontwork-start="1cm""#, r#" drawooo:fontwork-start="1cm""#] {
        assert!(!curved(says, "rect", place).1.contains("fontwork-"), "{says}");
    }
    let (_, back) = curved(r#" drawooo:fontwork-style="rotate" drawooo:fontwork-adjust="odd" drawooo:fontwork-shadow-color="a;b=c""#, "rect", place);
    assert!(back.contains("fontwork-style=\"rotate\"") && !back.contains("fontwork-adjust") && !back.contains("fontwork-shadow"), "{back}");
}
/// It is over the page, not over the fill of its shape: so is its automatic colour.
#[test]
fn the_automatic_colour_of_a_text_along_a_shape_is_that_of_the_page() {
    let place = r#"svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm""#;
    assert!(curved("", "rect", place).0.contains("FFFFFF"));
    assert!(!curved(r#" drawooo:fontwork-style="rotate""#, "rect", place).0.contains("FFFFFF"));
}

/// Between two paragraphs LibreOffice puts the greatest of their spaces, and PowerPoint both.
#[test]
fn the_spaces_of_two_paragraphs_are_added_up_only_where_they_are() {
    let of = |says: &str| {
        let auto = format!("<style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties {says}/></style:style>");
        odg("", "", &auto, "<draw:rect svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"9cm\" svg:height=\"9cm\"><text:p text:style-name=\"P\">one</text:p><text:p text:style-name=\"P\">two</text:p></draw:rect>")
    };
    let with = |b: &[u8], n: &str, f: &dyn Fn(String) -> String| {
        let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
        let x = f(q.part(n).map_or(String::new(), |b| String::from_utf8(b.to_vec()).unwrap()));
        q.set(n, x.into_bytes());
        q.write().unwrap()
    };
    let says = |b: &[u8], sum: bool| {
        with(b, "settings.xml", &|_| format!("<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\"><office:settings><config:config-item-set config:name=\"ooo:configuration-settings\"><config:config-item config:name=\"ParagraphSummation\" config:type=\"boolean\">{sum}</config:config-item></config:config-item-set></office:settings></office:document-settings>"))
    };
    let step = |pptx: &[u8]| {
        let y: Vec<f32> = drawn(pptx.to_vec()).iter().filter_map(|c| if let render::Command::Text { y, .. } = c { Some(*y) } else { None }).collect();
        assert_eq!(y.len(), 2);
        y[1] - y[0]
    };
    let mid = |b: &[u8]| super::to_pptx(b).unwrap().bytes;
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.05, "{a} {b}");
    let line = step(&mid(&of("")));
    let spaced = of("fo:margin-top=\"8pt\" fo:margin-bottom=\"12pt\"");
    near(step(&mid(&spaced)), line + 12.);
    near(step(&mid(&of("fo:margin-top=\"12pt\" fo:margin-bottom=\"8pt\""))), line + 12.);
    near(step(&mid(&says(&spaced, false))), line + 12.);
    near(step(&mid(&says(&spaced, true))), line + 20.);
    // What is added between lines is one more of them, and where they are added up it is not there.
    let added = |v: u8| of(&format!("fo:margin-top=\"8pt\" fo:margin-bottom=\"12pt\" style:line-spacing=\"{v}pt\""));
    near(step(&mid(&added(5))), line + 12.);
    near(step(&mid(&added(15))), line + 15.);
    near(step(&mid(&says(&added(15), true))), line + 20.);
    // What we wrote before saying it was seen with both.
    let old = with(&spaced, "content.xml", &|x| x.replacen("<office:drawing>", "<office:drawing xmlns:ro=\"urn:rustyoffice:odf\" ro:lines=\"even\">", 1));
    let sum = |b: &[u8]| ooxml::Package::from_bytes(b.to_vec()).unwrap().part("settings.xml").is_ok_and(|b| String::from_utf8_lossy(&b).contains("\"ParagraphSummation\" config:type=\"boolean\">true<"));
    let (old, both) = (mid(&old), mid(&says(&spaced, true)));
    assert!(step(&old) > step(&mid(&spaced)) + 5.);
    // It comes back as it was, and a presentation of PowerPoint says it, or LibreOffice would not add them up.
    for save in [super::from_pptx, super::from_pptx_drawing] {
        assert!(!sum(&save(&mid(&spaced)).unwrap().bytes));
        assert!(sum(&save(&both).unwrap().bytes) && sum(&save(&old).unwrap().bytes));
        assert!(sum(&save(&presentation::edit::Editor::blank().bytes().unwrap()).unwrap().bytes));
    }
}

/// Measured with 1600 fills of LibreOffice, with and without transparency: how much light the colour gives over white.
#[test]
fn the_automatic_colour_depends_on_the_light_and_on_what_is_seen_through() {
    let white = |fill: &str, opacity: u8| {
        let auto = format!("<style:style style:name=\"g\" style:family=\"graphic\"><style:graphic-properties draw:fill=\"solid\" draw:fill-color=\"#{fill}\" draw:opacity=\"{opacity}%\"/></style:style>");
        let b = super::to_pptx(&odg("", "", &auto, "<draw:rect draw:style-name=\"g\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"9cm\" svg:height=\"9cm\"><text:p>one</text:p></draw:rect>")).unwrap().bytes;
        drawn(b).iter().any(|c| matches!(c, render::Command::Text { color: 0xFFFFFF, .. }))
    };
    for (fill, opacity, is) in [
        ("9d9d9d", 100, true), ("a0a0a0", 100, false), ("79c701", 100, false), ("01bb6e", 100, false), ("cc0000", 100, true),
        ("cc0000", 50, true), ("cc0000", 40, false), ("000000", 40, true), ("000000", 25, false), ("18a303", 90, true), ("18a303", 75, false),
        // The blue that shapes are born with, and the one next to it.
        ("729fcf", 100, false), ("729fce", 100, true), ("729fce", 90, false),
    ] {
        assert_eq!(white(fill, opacity), is, "{fill} {opacity}");
    }
}

/// In PowerPoint an exact height that was enough for the letters is not when they grow.
#[test]
fn what_powerpoint_has_for_a_least_height_follows_the_letters() {
    use presentation::{edit::BodyPos, edit::TextFormat};
    let of = |says: &str| {
        let auto = format!("<style:style style:name=\"s\" style:family=\"text\"><style:text-properties fo:font-size=\"10pt\"/></style:style><style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties {says}/></style:style>");
        let page = "<draw:rect svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"9cm\" svg:height=\"9cm\"><text:p text:style-name=\"P\"><text:span text:style-name=\"s\">one two</text:span></text:p></draw:rect>";
        super::to_pptx(&odg("", "", &auto, page)).unwrap().bytes
    };
    let sized = |b: &[u8], sizes: &[(usize, f32)]| {
        let mut e = presentation::edit::Editor::new(b.to_vec()).unwrap();
        let (id, body) = e.draw(0, &mut render::Fonts::default()).unwrap().1.iter().find_map(|s| Some((s.id, s.text.as_ref()?.body))).unwrap();
        for (to, size) in sizes {
            e.format_value(0, id, body, BodyPos::default(), BodyPos { p: 0, i: *to }, &TextFormat::Size(*size)).unwrap();
        }
        part(&e.bytes().unwrap(), "ppt/slides/slide1.xml")
    };
    let least = of("style:line-height-at-least=\"20pt\"");
    let exact = "<a:spcPts val=\"2000\"/>";
    assert!(part(&least, "ppt/slides/slide1.xml").contains(exact));
    for (sizes, is) in [(&[(7, 12.)][..], true), (&[(3, 40.)], false), (&[(7, 40.)], false), (&[(7, 40.), (7, 12.)], true)] {
        let x = sized(&least, sizes);
        assert!(x.contains(exact) == is && x.contains("<a:spcPct val=\"100000\"/>") != is && x.contains("least=\"2000\""), "{sizes:?} {x}");
        assert!(x.contains(if is { "with=\"spcPts 2000\"" } else { "with=\"spcPct 100000\"" }), "{x}");
    }
    // 6 points are less of a bigger letter.
    let x = sized(&of("style:line-spacing=\"6pt\""), &[(7, 40.)]);
    assert!(x.contains("<a:spcPct val=\"113043\"/>") && x.contains("added=\"600\" with=\"spcPct 113043\""), "{x}");
    // Those of the rest are not known: it stays as it was.
    let added = of("style:line-spacing=\"6pt\"");
    let mut q = ooxml::Package::from_bytes(added.clone()).unwrap();
    q.set("ppt/slides/slide1.xml", part(&added, "ppt/slides/slide1.xml").replace(" sz=\"1000\"", "").into_bytes());
    let x = sized(&q.write().unwrap(), &[(3, 40.)]);
    assert!(x.contains("sz=\"4000\"") && x.contains("<a:spcPct val=\"152174\"/>"), "{x}");
}

/// Taken to RustyWriter: it has a least height too, and of what is added, the closest.
#[test]
fn the_lines_of_a_shape_go_to_a_text() {
    let of = |says: &str| {
        let auto = format!("<style:style style:name=\"s\" style:family=\"text\"><style:text-properties fo:font-size=\"10pt\"/></style:style><style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties {says}/></style:style>");
        let page = "<draw:rect svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"9cm\" svg:height=\"9cm\"><text:p text:style-name=\"P\"><text:span text:style-name=\"s\">one</text:span></text:p></draw:rect>";
        let r = super::to_writer::for_writer(&super::to_pptx(&odg("", "", &auto, page)).unwrap().bytes, 9_000_000, 9_000_000).unwrap();
        let i = r.graphic.find("w:line=").unwrap();
        r.graphic[i..i + r.graphic[i..].find("/>").unwrap()].to_string()
    };
    assert_eq!(of("style:line-height-at-least=\"20pt\""), "w:line=\"400\" w:lineRule=\"atLeast\"");
    assert_eq!(of("fo:line-height=\"20pt\""), "w:line=\"400\" w:lineRule=\"exact\"");
    // 6 points for a line of 11.5.
    assert_eq!(of("style:line-spacing=\"6pt\""), "w:line=\"365\" w:lineRule=\"auto\"");
}

/// A word longer than what the margins of its paragraph leave is broken, as one longer than its box.
#[test]
fn a_long_word_is_broken_where_the_margins_say() {
    let of = |margins: &str, word: &str| {
        let auto = format!("<style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties {margins}/><style:text-properties fo:font-size=\"20pt\"/></style:style><style:style style:name=\"g\" style:family=\"graphic\"><style:graphic-properties fo:wrap-option=\"wrap\" fo:padding=\"0cm\"/></style:style>");
        let page = format!("<draw:custom-shape draw:style-name=\"g\" svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"4cm\" svg:height=\"9cm\"><text:p text:style-name=\"P\">{word}</text:p><draw:enhanced-geometry svg:viewBox=\"0 0 21600 21600\" draw:type=\"rectangle\" draw:enhanced-path=\"M 0 0 L 21600 0 21600 21600 0 21600 0 0 Z N\"/></draw:custom-shape>");
        let mut rows: Vec<f32> = drawn(super::to_pptx(&odg("", "", &auto, &page)).unwrap().bytes).iter().filter_map(|c| if let render::Command::Text { y, .. } = c { Some(*y) } else { None }).collect();
        rows.dedup();
        rows.len()
    };
    // 100 points wide, in a box of 113.
    let word = "mmmmmm";
    assert_eq!(of("", word), 1);
    assert_eq!(of("fo:margin-left=\"1cm\"", word), 2);
    assert_eq!(of("fo:margin-right=\"1cm\"", word), 2);
    assert_eq!(of("fo:margin-left=\"3.9cm\" fo:margin-right=\"3.9cm\"", "mmm"), 3);
}

/// Without wrapping, the margin on the right is part of the block that LibreOffice puts in the middle.
#[test]
fn the_margin_on_the_right_counts_in_a_text_that_is_not_broken() {
    let x = |margin: &str| {
        let auto = format!("<style:style style:name=\"P\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"left\" {margin}/></style:style><style:style style:name=\"g\" style:family=\"graphic\"><style:graphic-properties fo:wrap-option=\"no-wrap\" draw:textarea-horizontal-align=\"center\"/></style:style>");
        let page = "<draw:rect draw:style-name=\"g\" svg:x=\"5cm\" svg:y=\"1cm\" svg:width=\"9cm\" svg:height=\"9cm\"><text:p text:style-name=\"P\">one two</text:p></draw:rect>";
        drawn(super::to_pptx(&odg("", "", &auto, page)).unwrap().bytes).iter().find_map(|c| if let render::Command::Text { x, .. } = c { Some(*x) } else { None }).unwrap()
    };
    assert!((x("") - x("fo:margin-right=\"20pt\"") - 10.).abs() < 0.1, "{} {}", x(""), x("fo:margin-right=\"20pt\""));
}

#[test]
fn lines_that_do_not_depend_on_the_font_stay_so() {
    const SAID: &str = "style:font-independent-line-spacing=\"true\"";
    let look = |of: &str, said: &str| format!(r#"<style:style style:name="{of}" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="solid"/><style:paragraph-properties {said}/></style:style>"#);
    let style = look("g", SAID) + &look("h", &SAID.replace("true", "false"));
    let at = r#"svg:x="1cm" svg:y="1cm" svg:width="4cm" svg:height="2cm""#;
    let geometry = r#"<draw:enhanced-geometry draw:type="rectangle"/>"#;
    let shapes = |g: &str| [
        format!(r#"<draw:rect draw:style-name="{g}" {at}><text:p>Ab</text:p></draw:rect>"#),
        format!(r#"<draw:frame draw:style-name="{g}" {at}><draw:text-box><text:p>Ab</text:p></draw:text-box></draw:frame>"#),
        format!(r#"<draw:custom-shape draw:style-name="{g}" {at}><text:p>Ab</text:p>{geometry}</draw:custom-shape>"#),
        format!(r#"<draw:custom-shape draw:style-name="{g}" {at}>{geometry}</draw:custom-shape>"#),
    ];
    for (g, times) in [("g", 1), ("h", 0)] {
        for (k, shape) in shapes(g).iter().enumerate() {
            // Without text there is nothing to say it of.
            let times = if k == 3 { 0 } else { times };
            let (pptx, back) = round_trip(&odg("", "", &style, shape));
            let (slide, back) = (part(&pptx, "ppt/slides/slide1.xml"), part(&back, "content.xml"));
            assert_eq!((slide.matches(" even=\"1\"").count(), back.matches(SAID).count()), (times, times), "{shape}: {slide} {back}");
            assert!(back.matches("<style:paragraph-properties").count() <= back.matches("<style:style").count(), "{back}");
        }
    }
}

#[test]
fn a_text_written_over_a_picture_is_not_lost() {
    let picture = |text: &str| super::fidelity_tests::with_picture("", &format!(r#"<draw:frame draw:name="F" svg:x="1cm" svg:y="1cm" svg:width="6cm" svg:height="3cm"><draw:image xlink:href="Pictures/a.png">{text}</draw:image></draw:frame>"#));
    let pptx = crate::slides::to_pptx(&picture("<text:p>Over it</text:p>")).unwrap().bytes;
    let (slide, content) = (part(&pptx, "ppt/slides/slide1.xml"), part(&crate::slides::from_pptx(&pptx).unwrap().bytes, "content.xml"));
    assert!(slide.contains("<p:pic>") && slide.contains("<a:t>Over it</a:t>"), "{slide}");
    assert!(content.contains("<draw:image ") && content.contains("Over it") && content.contains("<draw:g draw:name=\"F\""), "{content}");
    // Without letters it is only a picture.
    let slide = part(&crate::slides::to_pptx(&picture("<text:p/>")).unwrap().bytes, "ppt/slides/slide1.xml");
    assert!(slide.contains("<p:pic>") && !slide.contains("<p:grpSp>"), "{slide}");
}
