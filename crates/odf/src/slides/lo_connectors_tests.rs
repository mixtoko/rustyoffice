//! Connectors of LibreOffice, that say in `svg:d` the way they were drawn (paths taken from files it saved).
use super::connectors;
use super::draw_tests::{odg, part};
use super::model::{Kind, Rect, Shape};
use super::*;

/// The slide of a page with a connector between two rectangles, and what is written back in ODG and in ODP.
fn between(attr: &str, ends: [&str; 4], style: &str) -> (String, [String; 2]) {
    let auto = format!(r##"<style:style style:name="c" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#000000" {style}/></style:style><style:style style:name="r" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="0.106cm" svg:stroke-color="#000000"/></style:style>"##);
    let [x1, y1, x2, y2] = ends;
    let rect = |id: &str, x: &str| format!(r#"<draw:rect xml:id="{id}" draw:id="{id}" draw:style-name="r" svg:x="{x}" svg:y="1cm" svg:width="1cm" svg:height="1cm"/>"#);
    let page = format!(r#"{}{}<draw:connector draw:name="K" draw:style-name="c" {attr} draw:start-shape="a" draw:end-shape="b" svg:x1="{x1}cm" svg:y1="{y1}cm" svg:x2="{x2}cm" svg:y2="{y2}cm"><text:p>Una etiqueta</text:p></draw:connector>"#, rect("a", "1cm"), rect("b", "25cm"));
    let pptx = to_pptx(&odg("", "", &auto, &page)).unwrap().bytes;
    let back = [from_pptx_drawing(&pptx).unwrap().bytes, from_pptx(&pptx).unwrap().bytes].map(|b| {
        let c = part(&b, "content.xml");
        let i = c.find("<draw:connector").unwrap();
        // With its style, which goes before.
        let k = c[i..].split_once("draw:style-name=\"").unwrap().1.split('"').next().unwrap();
        let s = c.split_once(&format!("style:name=\"{k}\"")).unwrap().1.split("</style:style>").next().unwrap();
        format!("{s}\n{}", c[i..].split("</draw:connector>").next().unwrap())
    });
    (part(&pptx, "ppt/slides/slide1.xml"), back)
}
/// The preset of the connector, and its values in thousandths of its box.
fn route(slide: &str) -> (String, Vec<i64>) {
    let g = slide.split_once("name=\"K\"").unwrap().1.split_once("<a:prstGeom prst=\"").unwrap().1.split("</a:prstGeom>").next().unwrap();
    (g.split('"').next().unwrap().into(), g.split("fmla=\"val ").skip(1).map(|v| (v.split('"').next().unwrap().parse::<f64>().unwrap() / 100.).round() as i64).collect())
}
const GLUE: &str = r#"draw:start-glue-point="1" draw:end-glue-point="3""#;

#[test]
fn an_elbow_goes_round_its_shapes_as_it_was_drawn() {
    let (slide, _) = between(r#"draw:start-glue-point="3" draw:end-glue-point="1" svg:d="M15200 6850h-553v-1053h5706v3053h-553""#, ["15.2", "6.85", "19.8", "8.85"], "");
    assert_eq!(route(&slide), ("bentConnector5".into(), vec![-120, -527, 1120]));
    let (slide, _) = between(r#"draw:start-glue-point="0" draw:end-glue-point="3" svg:d="M8900 11600v-553h1600v3053h900""#, ["8.9", "11.6", "11.4", "14.1"], "");
    // Up first, and in the box that is turned across is down.
    assert_eq!(route(&slide), ("bentConnector4".into(), vec![-221, 640]));
}

#[test]
fn a_curve_goes_round_its_shapes_as_it_was_drawn() {
    let (slide, back) = between(&format!(r#"draw:type="curve" {GLUE} svg:d="M23600 1600c1350 0 450 2000 1800 2000""#), ["23.6", "1.6", "25.4", "3.6"], "");
    assert_eq!(route(&slide), ("curvedConnector3".into(), vec![]));
    // Without its path LibreOffice would draw it as PowerPoint does.
    assert!(back.iter().all(|c| c.contains("svg:d=\"M23600 1600c1350 0 450 2000 1800 2000\"")), "{back:?}");
    let (slide, _) = between(r#"draw:type="curve" draw:start-glue-point="3" draw:end-glue-point="1" svg:d="M22200 6850c-829 0-553-1053 2300-1053s3129 3053 2300 3053""#, ["22.2", "6.85", "26.8", "8.85"], "");
    assert_eq!(route(&slide), ("curvedConnector5".into(), vec![-120, -527, 1120]));
}

/// LibreOffice writes a path without what was moved right or down, and with what was moved left or up.
#[test]
fn a_leg_moved_by_hand_is_where_it_was_put_and_is_written_as_it_was() {
    for (skew, d, wanted) in [("0.7cm", "M2600 17350h900v2000h900", 889), ("-0.7cm", "M2600 17350h200v2000h1600", 111)] {
        let (slide, back) = between(&format!(r#"draw:line-skew="{skew}" {GLUE} svg:d="{d}""#), ["2.6", "17.35", "4.4", "19.35"], "");
        assert_eq!(route(&slide), ("bentConnector3".into(), vec![wanted]), "{skew}");
        for c in back {
            assert!(c.contains(&format!("draw:line-skew=\"{skew}\"")), "{c}");
        }
    }
    // Both legs of one that leaves up and arrives from the left.
    let (slide, back) = between(r#"draw:line-skew="0.3cm 0.5cm" draw:start-glue-point="0" draw:end-glue-point="3" svg:d="M8900 11600v-553h1600v3053h900""#, ["8.9", "11.6", "11.4", "14.1"], "");
    assert_eq!(route(&slide), ("bentConnector4".into(), vec![-101, 840]));
    assert!(back.iter().all(|c| c.contains("draw:line-skew=\"0.3cm 0.5cm\"")), "{back:?}");
}

#[test]
fn what_was_moved_is_not_written_for_another_way() {
    let mut f = Shape::fresh(Kind::Connector("bentConnector3".into()));
    f.bbox = Rect { x: 2600 * 360, y: 17350 * 360, w: 1800 * 360, h: 2000 * 360, ..Default::default() };
    connectors::drawn(&mut f, "M2600 17350h900v2000h900", "0.7cm", [0.; 2]);
    connectors::keep_skew(&mut f, "0.7cm", "M2600 17350h900v2000h900");
    assert_eq!(connectors::written_skew(&f, [0.; 2]), " draw:line-skew=\"0.7cm\" svg:d=\"M2600 17350h900v2000h900\"");
    // Both shapes moved a centimetre: the same way from another place.
    f.bbox.x += 360_000;
    assert_eq!(connectors::written_skew(&f, [0.; 2]), " draw:line-skew=\"0.7cm\" svg:d=\"M3600 17350h900v2000h900\"");
    // One of its shapes was moved: twice as wide, the same part of it is another distance.
    f.bbox.w *= 2;
    assert_eq!(connectors::written_skew(&f, [0.; 2]), " draw:line-skew=\"1.4cm\"");
}

#[test]
fn connectors_of_lines_and_their_distances_survive() {
    let far = r#"draw:start-line-spacing-horizontal="1cm" draw:start-line-spacing-vertical="0.5cm" draw:end-line-spacing-horizontal="0.2cm" draw:end-line-spacing-vertical="0.1cm""#;
    let (slide, back) = between(&format!(r#"draw:type="lines" {GLUE} svg:d="M9600 17350h553l694 2000h553""#), ["9.6", "17.35", "11.4", "19.35"], far);
    assert_eq!(route(&slide).0, "straightConnector1");
    for c in back {
        assert!(c.contains("draw:type=\"lines\"") && far.split(' ').all(|k| c.contains(k)) && c.contains("Una etiqueta"), "{c}");
    }
}

/// The path says half a centimetre; its style, one or none.
#[test]
fn a_connector_with_its_own_distances_goes_round_as_far() {
    let rect = |id: &str, x: &str, y: &str| format!(r#"<draw:rect xml:id="{id}" draw:id="{id}" svg:x="{x}cm" svg:y="{y}cm" svg:width="1.4cm" svg:height="1cm"/>"#);
    let of = |far: &str, more: &str| {
        let far: String = ["start-line-spacing-horizontal", "start-line-spacing-vertical", "end-line-spacing-horizontal", "end-line-spacing-vertical"].iter().map(|k| format!(" draw:{k}=\"{far}\"")).collect();
        let auto = format!(r##"<style:style style:name="c" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="solid"{far}/></style:style>"##);
        let page = format!(r#"{}{}<draw:connector draw:name="K" draw:style-name="c" {GLUE} {more} draw:start-shape="a" draw:end-shape="b" svg:x1="4cm" svg:y1="1.6cm" svg:x2="5.8cm" svg:y2="3.6cm" svg:d="M4000 1600h900v2000h900"/>"#, rect("a", "2.6", "1.1"), rect("b", "5.8", "3.1"));
        let pptx = to_pptx(&odg("", "", &auto, &page)).unwrap().bytes;
        (route(&part(&pptx, "ppt/slides/slide1.xml")), part(&from_pptx_drawing(&pptx).unwrap().bytes, "content.xml"))
    };
    assert_eq!(of("0.5cm", "").0, ("bentConnector3".into(), vec![]));
    let (way, back) = of("1cm", "");
    assert_eq!(way, ("bentConnector5".into(), vec![585, -777, -1363]));
    // LibreOffice looks for the way again: what it said is given back.
    assert!(back.contains("svg:d=\"M4000 1600h900v2000h900\"") && back.contains("draw:end-line-spacing-vertical=\"1cm\""), "{back}");
    // Moved by hand, it is where it was put.
    assert_eq!(of("1cm", "draw:line-skew=\"0.7cm\"").0, ("bentConnector3".into(), vec![889]));
    // And the way that this program wrote is that one.
    assert_eq!(of("1cm", "xmlns:ro=\"urn:rustyoffice:odf\" ro:route=\"bentConnector3 0 70000\"").0, ("bentConnector3".into(), vec![700]));
}

#[test]
fn a_path_that_is_not_of_its_ends_is_left_alone() {
    let long = "l1 1".repeat(3000);
    for d in ["", "M", "M0 0", "M0 0h1", "M2600 17350", "M2600 17350h9e99v1h1", "M2600 17350hNaN", "M1 1h900v2000h900", "M2600 17350h900v2000h90000", "M2600 17350l9 9l9 -9l9 9", "M2600 17350c1 1", &long] {
        let (slide, _) = between(&format!(r#"{GLUE} svg:d="{d}""#), ["2.6", "17.35", "4.4", "19.35"], "");
        assert_eq!(route(&slide), ("bentConnector3".into(), vec![]), "{}", &d[..d.len().min(40)]);
    }
}

/// Moved in the editor, the connector follows its shape, and the path it had is not written.
#[test]
fn a_connector_of_a_shape_that_moves_goes_with_it() {
    let rect = |id: &str, x: &str, y: &str| format!(r#"<draw:rect xml:id="{id}" draw:id="{id}" svg:x="{x}cm" svg:y="{y}cm" svg:width="2cm" svg:height="1cm"/>"#);
    for (kind, d) in [("standard", "M3000 1500h1000v3000h1000"), ("curve", "M3000 1500c1500 0 500 3000 2000 3000"), ("line", "M3000 1500l2000 3000"), ("lines", "M3000 1500h500l1000 3000h500")] {
        for label in ["", "<text:p>Una etiqueta</text:p>"] {
            let page = format!(r#"{}{}<draw:connector draw:name="K" draw:type="{kind}" {GLUE} draw:start-shape="a" draw:end-shape="b" svg:x1="3cm" svg:y1="1.5cm" svg:x2="5cm" svg:y2="4.5cm" svg:d="{d}">{label}</draw:connector>"#, rect("a", "1", "1"), rect("b", "5", "4"));
            let mut e = presentation::edit::Editor::new(to_pptx(&odg("", "", "", &page)).unwrap().bytes).unwrap();
            let id = e.draw(0, &mut render::Fonts::default()).unwrap().1.iter().filter(|s| !s.line).nth(1).unwrap().id;
            let cm = |v: f32| v * 72. / 2.54;
            e.set_boxes(0, &[(id, [cm(9.), cm(8.), cm(2.), cm(1.)])]).unwrap();
            let pptx = e.bytes().unwrap();
            for b in [from_pptx_drawing(&pptx).unwrap().bytes, from_pptx(&pptx).unwrap().bytes] {
                let c = part(&b, "content.xml");
                let c = c.split_once("<draw:connector").unwrap().1.split("</draw:connector>").next().unwrap();
                let at = |k: &str| c.split_once(&format!("svg:{k}=\"")).unwrap().1.split("cm").next().unwrap().parse::<f64>().unwrap();
                assert!((at("x1") - 3.).abs() < 0.01 && (at("y1") - 1.5).abs() < 0.01 && (at("x2") - 9.).abs() < 0.01 && (at("y2") - 8.5).abs() < 0.01, "{kind} {c}");
                // Any path is enough for LibreOffice to draw a curve in its own way, after looking for it again.
                let path = c.split_once("svg:d=\"").map(|v| v.1.split('"').next().unwrap());
                assert!(path == (kind == "curve").then_some("M3000 1500") && c.contains(&format!("draw:type=\"{kind}\"")) && c.contains("draw:end-shape=") && c.contains("Una etiqueta") != label.is_empty(), "{kind} {c}");
                // And it still has it when that is opened and saved.
                let again = part(&from_pptx_drawing(&to_pptx(&b).unwrap().bytes).unwrap().bytes, "content.xml");
                assert_eq!(again.contains("svg:d=\"M3000 1500\""), kind == "curve", "{again}");
            }
        }
    }
}

#[test]
fn the_text_of_a_line_goes_along_it() {
    for ([x1, y1, x2, y2], turn) in [([2, 2, 2, 6], "5400000"), ([6, 6, 2, 2], "13500000"), ([2, 3, 6, 3], "0")] {
        let line = |text: &str| format!(r#"<draw:line draw:name="K" svg:x1="{x1}cm" svg:y1="{y1}cm" svg:x2="{x2}cm" svg:y2="{y2}cm">{text}</draw:line>"#);
        let pptx = to_pptx(&odg("", "", "", &line("<text:p>Una</text:p>"))).unwrap().bytes;
        let slide = part(&pptx, "ppt/slides/slide1.xml");
        assert_eq!(slide.contains(&format!("rot=\"{turn}\"")), turn != "0", "{slide}");
        assert!(!slide.contains("upright=\"1\""), "{slide}");
        // The one that has no text is as it was.
        assert!(!part(&to_pptx(&odg("", "", "", &line(""))).unwrap().bytes, "ppt/slides/slide1.xml").contains("rot=\""));
        let back = part(&from_pptx_drawing(&pptx).unwrap().bytes, "content.xml");
        let tag = back.split_once("<draw:line").unwrap().1.split('>').next().unwrap().to_string();
        for (k, v) in [("x1", x1), ("y1", y1), ("x2", x2), ("y2", y2)] {
            let said: f64 = tag.split_once(&format!("svg:{k}=\"")).unwrap().1.split("cm").next().unwrap().parse().unwrap();
            assert!((said - v as f64).abs() < 0.002, "{k} {tag}");
        }
        // Its end is moved: the text still goes along it.
        if turn != "0" {
            let mut e = presentation::edit::Editor::new(pptx).unwrap();
            let id = e.draw(0, &mut render::Fonts::default()).unwrap().1[0].id;
            e.set_ends(0, id, (100., 100.), (100., 40.), [None; 2]).unwrap();
            assert!(part(&e.bytes().unwrap(), "ppt/slides/slide1.xml").contains("rot=\"16200000\""));
        }
    }
}

#[test]
fn the_text_of_a_line_of_powerpoint_stays_level() {
    let page = r#"<draw:rect draw:name="K" svg:x="2cm" svg:y="2cm" svg:width="4cm" svg:height="4cm"><text:p>Una</text:p></draw:rect>"#;
    let mut q = ooxml::Package::from_bytes(to_pptx(&odg("", "", "", page)).unwrap().bytes).unwrap();
    let slide = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    assert!(slide.contains("prst=\"rect\""), "{slide}");
    q.set("ppt/slides/slide1.xml", slide.replace("prst=\"rect\"", "prst=\"line\"").into_bytes());
    let mut e = presentation::edit::Editor::new(q.write().unwrap()).unwrap();
    let id = e.draw(0, &mut render::Fonts::default()).unwrap().1[0].id;
    e.set_ends(0, id, (60., 60.), (170., 170.), [None; 2]).unwrap();
    let pptx = e.bytes().unwrap();
    assert!(!part(&pptx, "ppt/slides/slide1.xml").contains("rot=\""));
    // LibreOffice would turn it in a line, not in a connector.
    let back = part(&from_pptx_drawing(&pptx).unwrap().bytes, "content.xml");
    assert!(back.contains("<draw:connector") && back.contains("draw:type=\"line\"") && !back.contains("<draw:line"), "{back}");
}

/// LibreOffice counts the lines of the shapes to go round them, and says the path with what was moved: what it
/// says is neither added again nor taken for something moved.
#[test]
fn a_connector_round_two_shapes_does_not_go_further_each_time() {
    let line = |k: &str, w: &str| format!(r##"<style:style style:name="{k}" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-width="{w}" svg:stroke-color="#000000"/></style:style>"##);
    // The width of their lines, what was moved, where the path goes, and where LibreOffice would take it by itself.
    for (wide, thin, skew, d, by_itself) in [
        ("0.106cm", "0.106cm", "", 553, 553),
        ("0.106cm", "0.106cm", "0.05cm", 603, 553),
        ("0.106cm", "0.106cm", "-0.05cm", 503, 553),
        ("0.106cm", "0.106cm", "-0.004cm", 549, 553),
        ("0.2cm", "0cm", "", 600, 600),
        ("0cm", "0.2cm", "0.05cm", 650, 600),
        // One that says it without it.
        ("0.106cm", "0.106cm", "0.3cm", 553, 553),
    ] {
        let rect = |id: &str, k: &str, y: &str| format!(r#"<draw:rect xml:id="{id}" draw:id="{id}" draw:style-name="{k}" svg:x="5cm" svg:y="{y}cm" svg:width="1.4cm" svg:height="1cm"/>"#);
        let said = if skew.is_empty() { String::new() } else { format!("draw:line-skew=\"{skew}\"") };
        let page = format!(r#"{}{}<draw:connector draw:name="K" {said} draw:start-glue-point="1" draw:end-glue-point="1" draw:start-shape="a" draw:end-shape="b" svg:x1="6.4cm" svg:y1="8.5cm" svg:x2="6.4cm" svg:y2="12.5cm" svg:d="M6400 8500h{d}v4000h-{d}"/>"#, rect("a", "one", "8"), rect("b", "two", "12"));
        let mut pptx = to_pptx(&odg("", "", &(line("one", wide) + &line("two", thin)), &page)).unwrap().bytes;
        let moved: f64 = if skew.is_empty() { 0. } else { skew.trim_end_matches("cm").parse::<f64>().unwrap() * 1000. };
        for turn in 0..3 {
            let slide = part(&pptx, "ppt/slides/slide1.xml");
            let bend: f64 = slide.split_once("name=\"K\"").unwrap().1.split_once("fmla=\"val ").unwrap().1.split('"').next().unwrap().parse().unwrap();
            let leg = bend / 100_000. * 1270. / 360.;
            assert!((leg - by_itself as f64 - moved).abs() < 1.5, "{wide} {thin} {skew} {turn}: {leg}");
            // As it is after something of it changes: only its way is known.
            let mut q = ooxml::Package::from_bytes(pptx).unwrap();
            if let Some((before, after)) = slide.split_once(" skews=\"") {
                q.set("ppt/slides/slide1.xml", format!("{before}{}", after.split_once('"').unwrap().1).into_bytes());
            }
            let odg = from_pptx_drawing(&q.write().unwrap()).unwrap().bytes;
            let c = part(&odg, "content.xml");
            let c = c.split_once("<draw:connector").unwrap().1.split('>').next().unwrap();
            let wrote = c.split_once("line-skew=\"").map_or(0., |v| v.1.split("cm").next().unwrap().parse::<f64>().unwrap() * 1000.);
            let wanted = if moved.abs() < 3. { 0. } else { moved };
            assert!((wrote - wanted).abs() < 1.5 && !c.contains("svg:d="), "{wide} {thin} {skew} {turn}: {c}");
            pptx = to_pptx(&odg).unwrap().bytes;
        }
    }
}

/// Without a path, or with one that goes along the legs, LibreOffice draws a curve as PowerPoint does, and so it is
/// kept: what it says was moved is in that path already.
#[test]
fn a_curve_as_that_of_powerpoint_is_where_it_was_drawn() {
    let ends = ["9.2", "6.15", "9.2", "8.15"];
    let glue = r#"draw:type="curve" draw:start-glue-point="3" draw:end-glue-point="3""#;
    let leg = |slide: &str| slide.split_once("name=\"K\"").unwrap().1.split_once("fmla=\"val ").unwrap().1.split('"').next().unwrap().parse::<f64>().unwrap() / 100_000. * 1270. / 360.;
    for (d, rounded) in [("M9200 6150c-240 0-480 500-480 1000s240 1000 480 1000", true), ("M9200 6150c-720 0-720 2000 0 2000", false)] {
        let (slide, back) = between(&format!(r#"draw:line-skew="0.073cm" {glue} svg:d="{d}""#), ends, "");
        assert!((leg(&slide) + 480.).abs() < 1., "{d}: {}", leg(&slide));
        assert_eq!(slide.contains(" rounded=\"1\""), rounded, "{d}");
        assert!(back.iter().all(|c| c.contains(&format!("svg:d=\"{d}\""))), "{back:?}");
    }
    assert!(between(glue, ends, "").0.contains(" rounded=\"1\""));
    // One of five legs.
    let d = "M1900 1850c300 0 600 259 600 519 0 259-57 518-114 518-56 0-113 241-113 482 0 240 264 481 527 481";
    let (slide, _) = between(&format!(r#"draw:type="curve" {GLUE} svg:d="{d}""#), ["1.9", "1.85", "2.8", "3.85"], "");
    assert_eq!(route(&slide), ("curvedConnector5".into(), vec![667, 519, 414]));
}

/// The shapes of a master page have nobody else to look at them.
#[test]
fn a_connector_of_a_master_page_goes_as_it_was_drawn() {
    let own = |k: &str, skew: &str, d: &str| format!(r#"<draw:connector draw:name="{k}" draw:style-name="c" {skew} svg:x1="2.6cm" svg:y1="17.35cm" svg:x2="4.4cm" svg:y2="19.35cm" svg:d="{d}"/>"#);
    let masters = format!(r#"<style:master-page style:name="M" style:page-layout-name="PM1">{}{}</style:master-page>"#, own("K", "", "M2600 17350h400v2000h1400"), own("L", r#"draw:line-skew="0.7cm""#, "M2600 17350h900v2000h900"));
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(odg("", "", "", ""))).unwrap();
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for k in 0..z.len() {
        let mut f = z.by_index(k).unwrap();
        let (n, mut b) = (f.name().unwrap().to_string(), vec![]);
        std::io::Read::read_to_end(&mut f, &mut b).unwrap();
        if n == "styles.xml" {
            let s = String::from_utf8(b).unwrap();
            let (before, after) = s.split_once("<style:master-page").unwrap();
            let after = after.split_once("</office:master-styles>").unwrap().1;
            b = format!("{before}{masters}</office:master-styles>{after}").into_bytes();
        }
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        std::io::Write::write_all(&mut w, &b).unwrap();
    }
    let pptx = to_pptx(&w.finish().unwrap().into_inner()).unwrap().bytes;
    let m = part(&pptx, "ppt/slideMasters/slideMaster1.xml");
    assert_eq!(route(&m), ("bentConnector3".into(), vec![222]));
    assert_eq!(route(&m.replace("name=\"K\"", "").replace("name=\"L\"", "name=\"K\"")), ("bentConnector3".into(), vec![889]));
    let back = part(&from_pptx_drawing(&pptx).unwrap().bytes, "styles.xml");
    assert!(back.contains("draw:line-skew=\"0.7cm\""), "{back}");
}

/// A shape has points of its own that are not written: the end that is glued to one stays there.
#[test]
fn a_connector_at_a_point_without_a_name_begins_where_it_did() {
    let page = r#"<draw:ellipse xml:id="a" draw:id="a" draw:name="A" svg:x="2cm" svg:y="2cm" svg:width="10cm" svg:height="4cm"/><draw:connector draw:name="K" draw:type="line" draw:start-shape="a" draw:start-glue-point="5" svg:x1="3.4645cm" svg:y1="2.5858cm" svg:x2="20cm" svg:y2="12cm"><text:p/></draw:connector>"#;
    let mut b = odg("", "", "", page);
    for _ in 0..2 {
        let pptx = to_pptx(&b).unwrap().bytes;
        b = from_pptx_drawing(&pptx).unwrap().bytes;
        let c = part(&b, "content.xml");
        assert!(c.contains("draw:start-glue-point=\"4\"") && c.contains("draw:id=\"4\" svg:x=\"-3.53") && c.contains("svg:y=\"-3.53"), "{c}");
        assert!(part(&pptx, "ppt/slides/slide1.xml").contains("idx=\"1\""));
    }
}

/// Glued to one of the eight sites of an ellipse that is made a rectangle, which has four.
#[test]
fn a_connector_of_a_shape_that_is_another_one() {
    use presentation::edit::{Editor, Union};
    let mut e = Editor::blank_drawing();
    let [a, b] = [50., 300.].map(|x| e.insert_shape(0, 0, [x, 50., 100., 100.]).unwrap());
    e.change_outline(0, &[a], "ellipse").unwrap();
    let to = |shape, position| Some(Union { shape, position });
    e.insert_line(0, (150., 100.), (300., 100.), ["none", "none"], [to(a, 3), to(b, 1)]).unwrap();
    for prst in ["ellipse", "rect"] {
        e.change_outline(0, &[a], prst).unwrap();
        let odp = from_pptx(&e.bytes().unwrap()).unwrap().bytes;
        let c = part(&odp, "content.xml");
        let c = c.split_once("<draw:connector").unwrap().1.split('>').next().unwrap();
        let point = c.split_once("draw:start-glue-point=\"").unwrap().1.split('"').next().unwrap().parse::<u8>().unwrap();
        assert!(c.contains("draw:start-shape=") && (point < 4 || prst == "ellipse"), "{prst} {c}");
        let slide = part(&to_pptx(&odp).unwrap().bytes, "ppt/slides/slide1.xml");
        let idx = slide.split_once("<a:stCxn").unwrap().1.split_once("idx=\"").unwrap().1.split('"').next().unwrap().to_string();
        assert_eq!(idx, if prst == "rect" { "3" } else { "6" }, "{slide}");
    }
}
