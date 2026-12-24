//! The text of a shape that is turned, from the interface.
use super::super::tests::Bench;
use super::tools_tests::{bench, vw};
use super::*;
use document::edit::{NewShape, ShapeKind, TextPos};

/// A line of text and, below, a box turned those degrees with its own.
fn turned(text: &str, degrees: f32) -> (Bench, ObjectView) {
    let mut b = bench("Body");
    let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: Some((1., 0)), text: text.into(), width: 160., height: 60., x: Some(200.), y: 120. };
    b.app.edit_word(|e, _| {
        let s = e.start();
        e.insert_shape((s, s), &f)
    });
    b.paint();
    let v = vw(&mut b);
    let o = v.pages[0].objects[0].bbox;
    let c = v.to_screen(0, o);
    let o = v.object_at_point(c[0] + c[2] / 2., c[1] + c[3] / 2.).unwrap();
    b.app.edit_word(|e, s| e.turn_object(s, o.id, degrees));
    b.paint();
    let o = vw(&mut b).object_now(o).unwrap();
    assert_eq!(o.turn, degrees);
    (b, o)
}
/// The paragraph of the box, and its first text on the page.
fn inside(b: &mut Bench) -> (u32, layout::PageText) {
    let v = vw(b);
    let t = v.pages[0].texts.iter().find(|t| v.editor().unwrap().box_of(t.source.p) != 0).unwrap().clone();
    (t.source.p, t)
}
/// Where a point of the page is in the window.
fn on_screen(b: &mut Bench, (x, y): (f32, f32)) -> (f32, f32) {
    let c = vw(b).to_screen(0, [x, y, 0., 0.]);
    (c[0], c[1])
}

/// Each letter is found where it is seen, and nowhere else.
#[test]
fn letters_are_found_where_they_are_seen() {
    for degrees in [30., 90., 200.] {
        let (mut b, _) = turned("hipopotamo", degrees);
        let (p, t) = inside(&mut b);
        assert_eq!(t.angle, degrees);
        for i in [0, 3, 7] {
            let (x0, x1) = (t.shape.x_of(i) * t.size, t.shape.x_of(i + 1) * t.size);
            let at = on_screen(&mut b, t.at(x0 + (x1 - x0) * 0.2));
            let v = vw(&mut b);
            assert!(v.over_text(at.0, at.1));
            v.press(at.0, at.1, false, 1);
            assert_eq!(v.cursor_pos(), Some(TextPos { p, i: i as u32 }), "{degrees} {i}");
        }
        // Where it would be if it were level there is nothing of it.
        let level = on_screen(&mut b, (t.x + 1., t.y + t.h / 2.));
        assert!(!vw(&mut b).over_text(level.0, level.1));
    }
}
