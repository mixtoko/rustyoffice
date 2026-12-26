//! The text of a turned shape turns with it.
use super::*;
use document::edit::Editor;
use render::Paint;

const NS: &str = "xmlns:w='http://schemas.openxmlformats.org/wordprocessingml/2006/main' xmlns:wp='http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing' xmlns:a='http://schemas.openxmlformats.org/drawingml/2006/main' xmlns:wps='http://schemas.microsoft.com/office/word/2010/wordprocessingShape' xmlns:wpg='http://schemas.microsoft.com/office/word/2010/wordprocessingGroup' xmlns:r='http://schemas.openxmlformats.org/officeDocument/2006/relationships'";
const PT: f32 = 12_700.;

fn doc(body: &str) -> Document {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    q.set("word/document.xml", format!("<w:document {NS}><w:body>{body}<w:sectPr><w:pgSz w:w='12000' w:h='16000'/><w:pgMar w:top='1000' w:right='1000' w:bottom='1000' w:left='1000'/></w:sectPr></w:body></w:document>").into_bytes());
    Document::from_package(&mut q).unwrap()
}
fn para(t: &str) -> String {
    format!("<w:p><w:r><w:t xml:space='preserve'>{t}</w:t></w:r></w:p>")
}
fn xfrm([x, y, w, h]: [f32; 4], how: &str) -> String {
    let [x, y, w, h] = [x, y, w, h].map(|v| (v * PT) as i64);
    format!("<a:xfrm {how}><a:off x='{x}' y='{y}'/><a:ext cx='{w}' cy='{h}'/><a:chOff x='0' y='0'/><a:chExt cx='{w}' cy='{h}'/></a:xfrm>")
}
fn shape(bbox: [f32; 4], how: &str, body: &str, inside: &str) -> String {
    format!("<wps:wsp><wps:spPr>{}<a:prstGeom prst='rect'/><a:solidFill><a:srgbClr val='FF0000'/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent>{inside}</w:txbxContent></wps:txbx><wps:bodyPr lIns='0' tIns='0' rIns='0' bIns='0' {body}/></wps:wsp>", xfrm(bbox, how))
}
/// On the page at 100, 200, of 200 × 80.
fn drawing(what: &str) -> String {
    let e = |v: f32| (v * PT) as i64;
    format!("<w:p><w:r><w:drawing><wp:anchor><wp:positionH relativeFrom='page'><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom='page'><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx='{}' cy='{}'/><wp:wrapNone/><wp:docPr id='1' name='a'/><a:graphic><a:graphicData>{what}</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>", e(100.), e(200.), e(200.), e(80.))
}
fn one(how: &str, body: &str, inside: &str) -> Page {
    layout(&doc(&drawing(&shape([0., 0., 200., 80.], how, body, inside))), &mut Fonts::default()).remove(0)
}
fn text<'a>(p: &'a Page, s: &str) -> &'a PageText {
    p.texts.iter().find(|t| t.shape.text.trim() == s).unwrap_or_else(|| panic!("{s}: {:?}", p.texts))
}
/// Where the letters of a text are drawn, and their turn, clockwise.
fn drawn(p: &Page, s: &str) -> (f32, f32, f32) {
    p.commands.iter().find_map(|c| match c {
        Command::Text { x, y, rotation, shape, .. } if shape.text.trim() == s => Some((*x, *y, (-rotation).rem_euclid(360.))),
        _ => None,
    }).unwrap()
}
fn near(a: (f32, f32), b: (f32, f32)) {
    assert!((a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02, "{a:?} {b:?}");
}
/// A point of the shape, turned with it.
fn turned(x: f32, y: f32, turn: f32) -> (f32, f32) {
    let (s, c) = turn.to_radians().sin_cos();
    let (x, y) = (x - 200., y - 240.);
    (x * c - y * s + 200., x * s + y * c + 240.)
}

#[test]
fn letters_turn_with_their_shape() {
    let level = one("", "", &para("Uno"));
    let (t0, d0) = (text(&level, "Uno").clone(), drawn(&level, "Uno"));
    assert!(t0.is_level() && d0.2 == 0.);
    for turn in [30., 90., 135., 180., 200., 270., 359.] {
        let p = one(&format!("rot='{}'", turn * 60_000.), "", &para("Uno"));
        let (t, d) = (text(&p, "Uno"), drawn(&p, "Uno"));
        near((d.0, d.1), turned(d0.0, d0.1, turn));
        assert!((d.2 - turn).abs() < 0.01 && t.angle.degrees() == turn && (t.w, t.h) == (t0.w, t0.h));
        // Each byte of the text is found where it is seen, and its boxes are over it.
        for b in 0..3 {
            let x = t0.shape.x_of(b) * t0.size;
            let at = turned(t0.x + x, t0.y + t0.h / 2., turn);
            near(t.at(x), at);
            assert!((t.along(at.0, at.1) - x).abs() < 0.02 && t.holds(at.0, at.1));
        }
        let out = turned(t0.x - 5., t0.y + t0.h / 2., turn);
        assert!(!t.holds(out.0, out.1) && p.objects[0].turn == turn);
    }
}

#[test]
fn letters_that_stay_level_and_those_upside_down() {
    let seen = |how: &str, body: &str| {
        let p = one(how, body, &para("Uno"));
        (drawn(&p, "Uno"), text(&p, "Uno").clone())
    };
    let (d0, _) = seen("", "");
    // Level: where they were, whatever the shape does; on its side, in a box as wide as it is high.
    let (d, t) = seen("rot='1800000'", "upright='1'");
    near((d.0, d.1), (d0.0, d0.1));
    assert!(t.is_level() && d.2 == 0.);
    let (d, _) = seen("rot='5400000'", "upright='1'");
    near((d.0, d.1), (160., 140. + d0.1 - 200.));
    // Without a turn, it says nothing.
    assert_eq!(seen("", "upright='1'").0, d0);
    // Upside down, they are turned over, and not seen in a mirror; from side to side they stay.
    let (d, _) = seen("flipV='1'", "");
    near((d.0, d.1), turned(d0.0, d0.1, 180.));
    assert!((d.2 - 180.).abs() < 0.01);
    assert_eq!(seen("flipH='1'", "").0, d0);
    // Text that reads up or down adds its quarter to the turn.
    let quarter = seen("", "vert='vert270'").0;
    let (d, t) = seen("rot='1800000'", "vert='vert270'");
    near((d.0, d.1), turned(quarter.0, quarter.1, 30.));
    assert!((d.2 - 300.).abs() < 0.01 && (t.turn, t.angle.degrees()) == (-1, 30.));
}

#[test]
fn groups_take_their_letters() {
    let group = |how: &str, inside: &str| {
        let g = format!("<wpg:wgp><wpg:grpSpPr>{}</wpg:grpSpPr>{inside}</wpg:wgp>", xfrm([0., 0., 200., 80.], how));
        layout(&doc(&drawing(&g)), &mut Fonts::default()).remove(0)
    };
    let two = |a: &str, b: &str| shape([0., 0., 80., 40.], a, "", &para("Uno")) + &shape([120., 40., 80., 40.], b, "", &para("Dos"));
    let p0 = group("", &two("", ""));
    let (u, d) = (drawn(&p0, "Uno"), drawn(&p0, "Dos"));
    let p = group("rot='1800000'", &two("", "rot='1200000'"));
    near((drawn(&p, "Uno").0, drawn(&p, "Uno").1), turned(u.0, u.1, 30.));
    assert!((drawn(&p, "Dos").2 - 50.).abs() < 0.01 && p.objects[0].turn == 30.);
    // In a mirror the shapes change places, and what was turned to one side is to the other.
    let p = group("flipH='1'", &two("", "rot='1200000'"));
    near((drawn(&p, "Uno").0, drawn(&p, "Uno").1), (u.0 + 120., u.1));
    assert!((drawn(&p, "Dos").2 - 340.).abs() < 0.01);
    let p = group("flipV='1'", &two("", "flipV='1'"));
    // The box goes from the top to the bottom, with its letters turned over inside; those that already were, twice.
    near((drawn(&p, "Uno").0, drawn(&p, "Uno").1), (180. - (u.0 - 100.), 280. - (u.1 - 200.)));
    near((drawn(&p, "Dos").0, drawn(&p, "Dos").1), (d.0, d.1 - 40.));
    // Level ones stay level in a turned group.
    let p = group("rot='1800000'", &shape([0., 0., 200., 80.], "", "upright='1'", &para("Uno")));
    near((drawn(&p, "Uno").0, drawn(&p, "Uno").1), (u.0, u.1));
}

#[test]
fn what_goes_with_the_text_turns_too() {
    let table = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w='1200'/></w:tblGrid><w:tr><w:trPr><w:trHeight w:val='400' w:hRule='exact'/></w:trPr><w:tc><w:tcPr><w:shd w:val='clear' w:fill='00FF00'/></w:tcPr><w:p><w:r><w:t>celda</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let link = "<w:p><w:hyperlink w:anchor='x'><w:r><w:t>enlace</w:t></w:r></w:hyperlink></w:p>";
    let small = "<w:p><w:r><w:drawing><wp:inline><wp:extent cx='127000' cy='127000'/><wp:docPr id='2' name='b'/><a:graphic><a:graphicData><wps:wsp><wps:spPr><a:xfrm><a:off x='0' y='0'/><a:ext cx='127000' cy='127000'/></a:xfrm><a:prstGeom prst='rect'/></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>";
    let inside = format!("{link}{small}{table}");
    let (p0, p) = (one("", "", &inside), one("rot='2700000'", "", &inside));
    let (l0, l) = (&p0.links[0], &p.links[0]);
    let middle = |b: [f32; 4]| (b[0] + b[2] / 2., b[1] + b[3] / 2.);
    let (cx, cy) = middle(l0.bbox);
    let at = turned(cx, cy, 45.);
    near(middle(l.bbox), at);
    assert!(l.holds(at.0, at.1) && l.turn == 45.);
    near(l.corners()[0], turned(l0.bbox[0], l0.bbox[1], 45.));
    // In the box around it, but not on it.
    let b = l.around();
    assert!(!l.holds(b[0] + 1., b[1] + 1.) && b[2] < l0.bbox[2] + l0.bbox[3]);
    let inner = |p: &Page| *p.objects.iter().find(|o| !o.floating).unwrap();
    near(middle(inner(&p).bbox), { let c = middle(inner(&p0).bbox); turned(c.0, c.1, 45.) });
    assert_eq!((inner(&p0).turn, inner(&p).turn), (0., 45.));
    // The colour of the cell is a turned figure, and nothing of the shape is left level.
    let green = p.commands.iter().find_map(|c| match c {
        Command::Figure(f) if matches!(f.fill, Some(Paint::Solid(0x00FF00, _))) => Some(f.contours[0].0.clone()),
        _ => None,
    }).unwrap();
    assert!((green[0].1 - green[1].1).abs() > 5.);
    assert!(!p.commands.iter().any(|c| matches!(c, Command::Rect { .. } | Command::Image { .. })));
    assert!(p.tables.is_empty());
    // What cuts the row has all of it inside.
    let clip = p.commands.iter().find_map(|c| if let Command::Clip { x, y, w, h } = c { Some([*x, *y, *w, *h]) } else { None }).unwrap();
    assert!(green.iter().all(|q| q.0 > clip[0] - 1. && q.1 > clip[1] - 1. && q.0 < clip[0] + clip[2] + 1. && q.1 < clip[1] + clip[3] + 1.));
}

#[test]
fn odd_numbers_do_not_matter() {
    for how in ["rot='NaN'", "rot='99999999999999999999999999999999999999999'", "rot='-1e38'", "rot='x' flipV='1'"] {
        for body in ["rot='1e39'", "rot='-1e38' upright='1'"] {
            let p = one(how, body, &para("Uno"));
            assert!(p.texts.iter().all(|t| [t.x, t.y, t.w, t.h, t.angle.degrees()].iter().all(|v| v.is_finite())));
        }
    }
}

/// Whole turns are none, and a long document pays for each byte of its texts.
#[test]
fn angles_are_small() {
    use crate::Angle;
    for (given, kept) in [(0., 0.), (30., 30.), (-90., 270.), (360., 0.), (725.5, 5.5), (359.999, 0.), (-0.001, 0.), (12.34, 12.34), (f32::NAN, 0.), (f32::INFINITY, 0.)] {
        assert_eq!(Angle::new(given).degrees(), kept, "{given}");
    }
    assert!(Angle::new(0.) == Angle::NONE && std::mem::size_of::<PageText>() <= 48);
}

/// The margins are the room between the edge of the paper and the text; that of inside is on the left
/// in the odd pages, and on the right in the even ones.
#[test]
fn an_object_in_a_margin_of_the_page() {
    let place = |k: &str, from: &str, at: &str| format!("<wp:position{k} relativeFrom='{from}'>{at}</wp:position{k}>");
    let off = |v: f32| format!("<wp:posOffset>{}</wp:posOffset>", (v * PT) as i64);
    let boxed = |h: String, v: String| {
        let d = drawing(&shape([0., 0., 200., 80.], "", "", &para("In")));
        let i = d.find("<wp:positionH").unwrap();
        let j = d.find("<wp:extent").unwrap();
        format!("{}{h}{v}{}", &d[..i], &d[j..])
    };
    // 600 × 800 points, with margins of 50.
    let at = |body: &str, page: usize| {
        let p = layout(&doc(body), &mut Fonts::default());
        let b = p[page].objects.iter().find(|o| o.floating).unwrap().bbox;
        (b[0], b[1])
    };
    for (h, v, x, y) in [
        ("leftMargin", "topMargin", 10., 20.),
        ("rightMargin", "bottomMargin", 560., 720.),
        ("insideMargin", "insideMargin", 10., 20.),
        ("outsideMargin", "outsideMargin", 560., 720.),
    ] {
        // One at the foot is brought back to the paper.
        let up = if y > 700. { -50. } else { 20. };
        let y = if y > 700. { 700. } else { y };
        near(at(&boxed(place("H", h, &off(10.)), place("V", v, &off(up))), 0), (x, y));
    }
    let centred = boxed(place("H", "rightMargin", "<wp:align>center</wp:align>"), place("V", "topMargin", "<wp:align>bottom</wp:align>"));
    near(at(&centred, 0), (475., -30.));
    let second = |from: &str| format!("<w:p><w:r><w:br w:type='page'/></w:r></w:p>{}", boxed(place("H", from, &off(10.)), place("V", "page", &off(100.))));
    near(at(&second("insideMargin"), 1), (560., 100.));
    near(at(&second("outsideMargin"), 1), (10., 100.));
}
