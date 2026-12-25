//! Drawing shapes and controls over the cells.
use super::controls_tests::{drag_with, tool};
use super::data_tools::Tool;
use super::tests::Bench;
use super::*;
use ::spreadsheet::objects_many::Item;
use ::spreadsheet::shapes::Shape;
use ::spreadsheet::{Content, Range};

const RECTANGLE: u8 = 1;
const LINE: u8 = 14;

fn book() -> Bench {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.paint();
    b
}
/// The corner of the cells in the window.
fn corner(b: &mut Bench) -> (f32, f32) {
    let c = b.app.sheet_view().unwrap().body();
    (c[0], c[1])
}
/// From one point of the sheet to another, as the window shows it at the beginning.
fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32), m: Mods) {
    let c = corner(b);
    drag_with(b, (c.0 + from.0, c.1 + from.1), (c.0 + to.0, c.1 + to.1), m);
}
fn last(b: &mut Bench) -> (Shape, [f64; 4]) {
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    let k = h.objects.len() - 1;
    let Content::Shape(s) = &h.objects[k].content else { panic!() };
    ((**s).clone(), h.item_box(Item::Object(k)).unwrap())
}
fn near(a: [f64; 4], b: [f64; 4]) {
    assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.5), "{a:?} {b:?}");
}
fn count(b: &mut Bench) -> usize {
    b.app.sheet_view().unwrap().sheet().unwrap().objects.len()
}

#[test]
fn a_shape_goes_where_it_is_drawn() {
    let mut b = book();
    let none = Mods::default();
    b.app.make(tool(Tool::Shape(RECTANGLE)));
    assert!(b.app.dialog.is_none() && count(&mut b) == 0);
    drag(&mut b, (300., 200.), (100., 80.), none);
    near(last(&mut b).1, [100., 80., 200., 120.]);
    assert!(b.app.picks() == [Item::Object(0)] && b.app.dialog.is_none() && !b.app.writes_in_shape());
    // Only one: the next drag chooses cells or moves things.
    assert!(!b.app.draws_over());
    // A click leaves one of the usual size.
    b.app.make(tool(Tool::Shape(RECTANGLE)));
    drag(&mut b, (400., 300.), (401., 300.), none);
    near(last(&mut b).1, [400., 300., 150., 80.]);
    // Shift makes it square and Alt draws it from its centre.
    b.app.make(tool(Tool::Shape(RECTANGLE)));
    drag(&mut b, (400., 300.), (460., 330.), Mods { shift: true, alt: true, ..none });
    near(last(&mut b).1, [340., 240., 120., 120.]);
    // Each one is a step.
    for n in [2, 1, 0] {
        b.key(Key::Char('z'), true);
        assert_eq!(count(&mut b), n);
    }
}
#[test]
fn a_line_goes_from_one_end_to_the_other() {
    let mut b = book();
    b.app.make(tool(Tool::Shape(LINE)));
    drag(&mut b, (100., 200.), (260., 90.), Mods::default());
    let (s, c) = last(&mut b);
    near(c, [100., 90., 160., 110.]);
    assert_eq!(s.flip, (false, true));
    b.app.make(tool(Tool::Shape(LINE + 1)));
    drag(&mut b, (300., 200.), (150., 205.), Mods { shift: true, ..Default::default() });
    let (s, c) = last(&mut b);
    near(c, [150., 200., 150., 0.]);
    assert!(s.flip.0 && s.heads == (false, true));
}
/// It is seen as it was drawn also where the sheet goes from right to left.
#[test]
fn a_line_in_a_right_to_left_sheet() {
    let mut b = book();
    b.app.make(super::calc_cells::order(super::calc_cells::CellsOp::RightToLeft));
    b.paint();
    for (from, to, flip) in [((700., 240.), (600., 340.), (true, false)), ((600., 240.), (700., 340.), (false, false)), ((600., 340.), (700., 240.), (false, true))] {
        b.app.make(tool(Tool::Shape(LINE)));
        drag_with(&mut b, from, to, Mods::default());
        assert_eq!(last(&mut b).0.flip, flip, "{from:?} {to:?}");
    }
}
#[test]
fn a_text_box_is_typed_in_at_once() {
    let mut b = book();
    b.app.make(tool(Tool::Shape(0)));
    drag(&mut b, (100., 100.), (300., 160.), Mods::default());
    assert!(b.app.writes_in_shape());
    b.app.key(Key::Char('h'), Mods::default(), Some("hola"));
    b.key(Key::Esc, false);
    assert_eq!(last(&mut b).0.text, "hola");
}
#[test]
fn with_the_keyboard_and_dropping_it() {
    let mut b = book();
    b.app.make(tool(Tool::Shape(RECTANGLE)));
    b.key(Key::Esc, false);
    assert!(!b.app.draws_over() && count(&mut b) == 0);
    // The arrows look for the cell.
    b.app.make(tool(Tool::Shape(RECTANGLE)));
    b.key(Key::Down, false);
    b.key(Key::Down, false);
    b.key(Key::Enter, false);
    let y = b.app.sheet_view().unwrap().sheet().unwrap().height.pos(2);
    near(last(&mut b).1, [8., y + 8., 150., 80.]);
    // Over the chosen cells, if there are several.
    b.app.sheet_view().unwrap().choose(Range { f0: 1, c0: 1, f1: 4, c1: 3 });
    b.app.make(tool(Tool::Shape(RECTANGLE)));
    b.key(Key::Enter, false);
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    let (x, y) = (h.width.pos(1), h.height.pos(1));
    near(last(&mut b).1, [x, y, h.width.pos(4) - x, h.height.pos(5) - y]);
    // What is typed goes to the cell, and there is nothing to draw any more.
    b.key(Key::Esc, false);
    b.app.make(tool(Tool::Shape(RECTANGLE)));
    b.app.key(Key::Char('5'), Mods::default(), Some("5"));
    assert!(b.app.is_editing() && !b.app.draws_over());
    b.key(Key::Enter, false);
    // Esc in the middle of a drag.
    b.app.make(tool(Tool::Shape(RECTANGLE)));
    let c = corner(&mut b);
    b.app.press(c.0 + 50., c.1 + 50., Mods::default(), 1);
    b.app.move_to(c.0 + 150., c.1 + 150.);
    b.key(Key::Esc, false);
    b.app.release(c.0 + 150., c.1 + 150.);
    assert_eq!(count(&mut b), 2);
    assert!(b.app.sheet_view().unwrap().picked.ghosts.is_empty());
}
#[test]
fn a_control_goes_where_it_is_drawn_and_asks_for_its_cells() {
    let mut b = book();
    b.app.make(tool(Tool::NewControl(0)));
    drag(&mut b, (200., 100.), (360., 130.), Mods::default());
    let d = b.app.dialog.as_mut().expect("the dialog");
    d.set(2, "D1");
    b.key(Key::Enter, false);
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    near(h.item_box(Item::Control(0)).unwrap(), [200., 100., 160., 30.]);
    assert_eq!(h.controls[0].link, "$D$1");
}
#[test]
fn what_is_searched_has_the_only_cursor() {
    let mut b = book();
    b.app.make(tool(Tool::Shape(0)));
    drag(&mut b, (100., 100.), (300., 160.), Mods::default());
    b.app.key(Key::Char('h'), Mods::default(), Some("hola"));
    b.paint();
    assert!(b.app.sheet_view().unwrap().writing_caret().is_some());
    b.key(Key::Esc, false);
    b.key(Key::Esc, false);
    b.key(Key::Char('f'), true);
    b.app.key(Key::Char('o'), Mods::default(), Some("ol"));
    b.key(Key::Enter, false);
    b.paint();
    assert!(b.app.writes_in_shape() && b.app.focus == Some(FieldId::Search));
    assert!(b.app.sheet_view().unwrap().writing_caret().is_none());
    // Closing it, the keys and the cursor are of the text.
    b.key(Key::Esc, false);
    b.paint();
    assert!(b.app.sheet_view().unwrap().writing_caret().is_some());
}
/// Two boxes and a line from one to the other, in both senses of the sheet: it follows them, and its ends are moved.
#[test]
fn a_line_glued_to_what_it_joins() {
    for (rtl, kind) in [(false, LINE), (false, LINE + 2), (true, LINE + 1), (true, LINE + 3)] {
        let mut b = book();
        if rtl {
            b.app.make(super::calc_cells::order(super::calc_cells::CellsOp::RightToLeft));
            b.paint();
        }
        // The same place of the sheet, wherever it is seen.
        let at = |b: &mut Bench, x: f32, y: f32| {
            let v = b.app.sheet_view().unwrap();
            let c = v.body();
            let x = c[0] + x;
            (if v.rtl() { v.mirror_x(x) } else { x }, c[1] + y)
        };
        for (x, y) in [(100., 60.), (400., 200.)] {
            b.app.make(tool(Tool::Shape(RECTANGLE)));
            let (p, q) = (at(&mut b, x, y), at(&mut b, x + 100., y + 60.));
            drag_with(&mut b, p, q, Mods::default());
        }
        b.app.make(tool(Tool::Shape(kind)));
        // Near a shape, its sites are seen.
        let (p, q) = (at(&mut b, 160., 90.), at(&mut b, 420., 230.));
        b.app.move_to(p.0, p.1);
        assert_eq!(b.app.sheet_view().unwrap().picked.sites.len(), 4);
        drag_with(&mut b, p, q, Mods::default());
        assert!(b.app.sheet_view().unwrap().picked.sites.is_empty());
        let ends = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().line_ends(2).unwrap().map(|p| (p.0.round() as i32, p.1.round() as i32));
        assert_eq!(ends(&mut b), [(200, 90), (400, 230)], "{rtl} {kind}");
        // Moving one of them.
        let (p, q) = (at(&mut b, 470., 250.), at(&mut b, 470., 330.));
        drag_with(&mut b, p, p, Mods::default());
        drag_with(&mut b, p, q, Mods::default());
        assert_eq!(ends(&mut b), [(200, 90), (400, 310)], "{rtl} {kind}");
        // Its end, to another site.
        let mid = b.app.sheet_view().unwrap().sheet().unwrap().line_ends(2).unwrap();
        b.app.sheet_view().unwrap().pick(vec![Item::Object(2)]);
        b.paint();
        let (p, q) = (at(&mut b, mid[1].0 as f32, mid[1].1 as f32), at(&mut b, 451., 283.));
        drag_with(&mut b, p, q, Mods::default());
        assert_eq!((ends(&mut b), b.app.picks()), ([(200, 90), (450, 280)], vec![Item::Object(2)]), "{rtl} {kind}");
        // And out of everything.
        let (p, q) = (at(&mut b, 450., 280.), at(&mut b, 300., 400.));
        drag_with(&mut b, p, q, Mods::default());
        assert_eq!(ends(&mut b), [(200, 90), (300, 400)]);
        for _ in 0..2 {
            b.key(Key::Char('z'), true);
        }
        assert_eq!(ends(&mut b), [(200, 90), (400, 310)]);
    }
}
