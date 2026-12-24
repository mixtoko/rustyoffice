//! Connectors of LibreOffice, that say in `svg:d` the way they were drawn (paths taken from files it saved).
use super::connectors;
use super::draw_tests::{odg, part};
use super::model::{Kind, Rect, Shape};
use super::*;

/// The slide of a page with a connector between two rectangles, and what is written back in ODG and in ODP.
fn between(attr: &str, ends: [&str; 4], style: &str) -> (String, [String; 2]) {
    let auto = format!(r##"<style:style style:name="c" style:family="graphic" style:parent-style-name="standard"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#000000" {style}/></style:style>"##);
    let [x1, y1, x2, y2] = ends;
    let rect = |id: &str, x: &str| format!(r#"<draw:rect xml:id="{id}" draw:id="{id}" svg:x="{x}" svg:y="1cm" svg:width="1cm" svg:height="1cm"/>"#);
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
    connectors::drawn(&mut f, "M2600 17350h900v2000h900", "0.7cm");
    connectors::keep_skew(&mut f, "0.7cm", "M2600 17350h900v2000h900");
    assert_eq!(connectors::written_skew(&f), " draw:line-skew=\"0.7cm\" svg:d=\"M2600 17350h900v2000h900\"");
    // Both shapes moved a centimetre: the same way from another place.
    f.bbox.x += 360_000;
    assert_eq!(connectors::written_skew(&f), " draw:line-skew=\"0.7cm\" svg:d=\"M3600 17350h900v2000h900\"");
    // One of its shapes was moved: twice as wide, the same part of it is another distance.
    f.bbox.w *= 2;
    assert_eq!(connectors::written_skew(&f), " draw:line-skew=\"1.4cm\"");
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
                assert!(!c.contains("svg:d=") && c.contains(&format!("draw:type=\"{kind}\"")) && c.contains("draw:end-shape=") && c.contains("Una etiqueta") != label.is_empty(), "{kind} {c}");
            }
        }
    }
}
