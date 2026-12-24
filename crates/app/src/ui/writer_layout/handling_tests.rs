//! What everybody does with an object without thinking: another one like it, the next one, dragging it
//! with Shift, Ctrl or Alt, and choosing the one behind.
use super::super::tests::Bench;
use super::tools_tests::{bench, texts, vw};
use super::*;
use document::edit::{NewShape, ShapeKind, Wrapper};

const NO: Mods = Mods { ctrl: false, shift: false, alt: false };
const SHIFT: Mods = Mods { shift: true, ..NO };
const CTRL: Mods = Mods { ctrl: true, ..NO };
const ALT: Mods = Mods { alt: true, ..NO };

fn put(b: &mut Bench, kind: ShapeKind, [x, y, width, height]: [f32; 4], text: &str) {
    let f = NewShape { kind, fill: Some(0x00FF00), shape_outline: Some((1., 0)), text: text.into(), width, height, x: Some(x), y };
    b.app.edit_word(|e, s| e.insert_shape(s, &f));
    b.paint();
}
/// A box, an ellipse and a rectangle over each other, in the first of three paragraphs.
fn three() -> Bench {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.paste_text(s, "first\nsecond\nthird"));
    let start = vw(&mut b).editor().unwrap().start();
    vw(&mut b).go_to_pos((start, start));
    for (kind, c, text) in [(ShapeKind::TextBox, [150., 60., 80., 40.], "in a box"), (ShapeKind::Ellipse, [300., 90., 60., 60.], ""), (ShapeKind::Rectangle, [320., 110., 60., 60.], "")] {
        put(&mut b, kind, c, text);
    }
    b
}
/// Those there are, from the top and the left.
fn all(b: &mut Bench) -> Vec<ObjectView> {
    let v = vw(b);
    let mut o: Vec<ObjectView> = vec![];
    for g in &v.pages {
        for x in &g.objects {
            let id = v.editor().unwrap().object_at(document::edit::TextPos { p: x.source.p, i: x.source.begin });
            o.extend(id.and_then(|id| v.find_object(id, 0)));
        }
    }
    o.sort_by(|a, b| (a.page_idx, a.bbox[1].round() as i32, a.bbox[0].round() as i32).cmp(&(b.page_idx, b.bbox[1].round() as i32, b.bbox[0].round() as i32)));
    o
}
fn boxes(b: &mut Bench) -> Vec<[i32; 4]> {
    all(b).iter().map(|o| o.bbox.map(|v| v.round() as i32)).collect()
}
/// A point of an object in the window: from 0 to 1 of its width and its height.
fn at(b: &mut Bench, o: ObjectView, x: f32, y: f32) -> (f32, f32) {
    let c = vw(b).to_screen(o.page_idx, o.bbox);
    (c[0] + c[2] * x, c[1] + c[3] * y)
}
/// Drags that much, in points; the keys are pressed once it is held if `late`.
fn drag(b: &mut Bench, from: (f32, f32), d: (f32, f32), m: Mods, late: bool) {
    let k = vw(b).scale();
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, if late { NO } else { m }, 1);
    if late {
        b.app.modifiers(m);
    }
    for k in [k / 2., k] {
        b.app.move_to(from.0 + d.0 * k, from.1 + d.1 * k);
        b.paint();
    }
    b.app.release(from.0 + d.0 * k, from.1 + d.1 * k);
    b.app.modifiers(NO);
    b.paint();
}
fn click(b: &mut Bench, p: (f32, f32), m: Mods) {
    drag(b, p, (0., 0.), m, false);
}
fn key(b: &mut Bench, k: Key, m: Mods) {
    b.app.key(k, m, if let Key::Char(_) = k { Some("d") } else { None });
    b.paint();
}
fn chosen(b: &mut Bench) -> Vec<[i32; 4]> {
    b.app.all_chosen().iter().map(|o| o.bbox.map(|v| v.round() as i32)).collect()
}
fn near(a: &[i32], b: &[i32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1)
}
/// The identifiers that the file has, none twice.
fn saved(b: &mut Bench) -> document::Document {
    let bytes = vw(b).editor_mut().unwrap().bytes().unwrap();
    testdir::package::check("handling", &bytes);
    let mut q = ooxml::Package::from_bytes(bytes).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let mut ids: Vec<&str> = x.split("docPr ").skip(1).filter_map(|s| s.split("id=\"").nth(1)?.split('"').next()).collect();
    let n = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), n, "repeated");
    document::Document::from_package(&mut q).unwrap()
}

#[test]
fn another_one_like_it() {
    let mut b = three();
    let was = boxes(&mut b);
    let o = all(&mut b)[0];
    let p = at(&mut b, o, 0.1, 0.02);
    click(&mut b, p, NO);
    key(&mut b, Key::Char('d'), CTRL);
    let one = chosen(&mut b);
    assert!(near(&one[0], &[was[0][0] + 18, was[0][1] + 18, was[0][2], was[0][3]]), "{one:?} {was:?}");
    // The copy stays chosen: again, one more step away.
    key(&mut b, Key::Char('d'), CTRL);
    assert!(near(&chosen(&mut b)[0], &[was[0][0] + 36, was[0][1] + 36, was[0][2], was[0][3]]));
    assert_eq!(boxes(&mut b).len(), 5);
    let ids: Vec<u32> = all(&mut b).iter().map(|o| o.id).collect();
    let boxes_with_text = ids.iter().filter(|id| vw(&mut b).editor().unwrap().shape_text(**id).as_deref() == Some("in a box")).count();
    assert_eq!(boxes_with_text, 3);
    saved(&mut b);
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(boxes(&mut b), was);
    // Several: all, and they are left chosen.
    let v = all(&mut b);
    b.app.leave_chosen(v);
    key(&mut b, Key::Char('d'), CTRL);
    assert_eq!((boxes(&mut b).len(), chosen(&mut b).len()), (6, 3));
    saved(&mut b);
    // On the text, it is still the double underline.
    b.app.leave_chosen(vec![]);
    b.app.make(Action::All);
    key(&mut b, Key::Char('d'), CTRL);
    assert_eq!(boxes(&mut b).len(), 6);
}
#[test]
fn in_line_goes_next_to_it() {
    let mut b = three();
    let id = all(&mut b)[0].id;
    b.app.edit_word(|e, s| e.wrap(s, id, Wrapper::Inline));
    b.paint();
    b.app.choose_object(id);
    key(&mut b, Key::Char('d'), CTRL);
    assert_eq!(all(&mut b).iter().filter(|o| !o.floating).count(), 2);
    assert!(b.app.object_selected());
    // Dragged with Ctrl, the copy goes to where it is let go.
    b.app.choose_object(id);
    let o = vw(&mut b).find_object(id, 0).unwrap();
    let p = at(&mut b, o, 0.3, 0.02);
    drag(&mut b, p, (0., 150.), CTRL, false);
    assert_eq!(all(&mut b).iter().filter(|o| !o.floating).count(), 3);
    let last = all(&mut b).into_iter().filter(|o| !o.floating).map(|o| o.position.p).collect::<std::collections::HashSet<_>>();
    assert_eq!(last.len(), 2);
    saved(&mut b);
}
#[test]
fn the_next_one_with_tab() {
    let mut b = three();
    let text = texts(&mut b);
    let v = all(&mut b);
    b.app.choose_object(v[0].id);
    for k in [1, 2, 0, 1] {
        key(&mut b, Key::Tab, NO);
        assert_eq!(b.app.selected_object_id(), Some(v[k].id));
    }
    key(&mut b, Key::Tab, SHIFT);
    assert_eq!(b.app.selected_object_id(), Some(v[0].id));
    // Enter asks for its text, as a double click does, and nothing is written in the document.
    key(&mut b, Key::Enter, NO);
    assert!(b.app.layout_dialog_open());
    key(&mut b, Key::Esc, NO);
    assert_eq!(texts(&mut b), text);
}
#[test]
fn far_away_it_is_seen() {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.paste_text(s, &"line\n".repeat(400)));
    put(&mut b, ShapeKind::Rectangle, [200., 10., 50., 50.], "");
    let start = vw(&mut b).editor().unwrap().start();
    vw(&mut b).go_to_pos((start, start));
    put(&mut b, ShapeKind::Ellipse, [200., 10., 50., 50.], "");
    let v = all(&mut b);
    assert!(v[1].page_idx > v[0].page_idx);
    b.app.choose_object(v[0].id);
    key(&mut b, Key::Tab, NO);
    let c = vw(&mut b).to_screen(v[1].page_idx, v[1].bbox);
    let area = b.app.content;
    assert!(b.app.selected_object_id() == Some(v[1].id) && c[1] >= area[1] && c[1] + c[3] <= area[1] + area[3], "{c:?} {area:?}");
}
#[test]
fn dragged_with_shift_and_ctrl() {
    // Also when the keys come once it is held.
    for late in [false, true] {
        let mut b = three();
        let was = boxes(&mut b);
        let o = all(&mut b)[0];
        let p = at(&mut b, o, 0.1, 0.02);
        drag(&mut b, p, (30., 12.), SHIFT, late);
        assert!(near(&boxes(&mut b)[0], &[was[0][0] + 30, was[0][1], was[0][2], was[0][3]]), "{late} {:?}", boxes(&mut b));
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(boxes(&mut b), was);
        drag(&mut b, p, (-30., 100.), CTRL, late);
        let now = boxes(&mut b);
        assert!(now.len() == 4 && now.contains(&was[0]), "{late} {now:?}");
        assert!(near(&chosen(&mut b)[0], &[was[0][0] - 30, was[0][1] + 100, was[0][2], was[0][3]]), "{late} {:?}", chosen(&mut b));
        saved(&mut b);
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(boxes(&mut b), was);
    }
}
#[test]
fn several_are_dragged_together() {
    let mut b = three();
    let was = boxes(&mut b);
    let v = all(&mut b);
    let first = at(&mut b, v[0], 0.1, 0.02);
    let last = at(&mut b, v[2], 0.95, 0.95);
    click(&mut b, first, NO);
    click(&mut b, last, SHIFT);
    assert_eq!(chosen(&mut b).len(), 2);
    drag(&mut b, last, (20., 15.), NO, false);
    let now = boxes(&mut b);
    for (k, d) in [(0, (20, 15)), (1, (0, 0)), (2, (20, 15))] {
        let c = was[k];
        assert!(now.iter().any(|n| near(n, &[c[0] + d.0, c[1] + d.1, c[2], c[3]])), "{k} {was:?} {now:?}");
    }
    assert_eq!(chosen(&mut b).len(), 2);
    // Copies of both.
    let o = b.app.all_chosen()[1];
    let last = at(&mut b, o, 0.95, 0.95);
    drag(&mut b, last, (20., 15.), CTRL, false);
    assert_eq!((boxes(&mut b).len(), chosen(&mut b).len()), (5, 2));
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(boxes(&mut b), was);
    // A click leaves only that one, and with Shift takes it out.
    b.app.leave_chosen(v.clone());
    let last = at(&mut b, v[2], 0.95, 0.95);
    click(&mut b, last, SHIFT);
    assert_eq!(chosen(&mut b), [was[0], was[1]]);
    let first = at(&mut b, v[0], 0.1, 0.02);
    click(&mut b, first, NO);
    assert_eq!(chosen(&mut b), [was[0]]);
}
#[test]
fn to_another_page_together() {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.paste_text(s, &"line\n".repeat(120)));
    let start = vw(&mut b).editor().unwrap().start();
    vw(&mut b).go_to_pos((start, start));
    for x in [150., 300.] {
        put(&mut b, ShapeKind::Rectangle, [x, 20., 50., 50.], "");
    }
    let v = all(&mut b);
    b.app.leave_chosen(v.clone());
    let p = at(&mut b, v[0], 0.5, 0.5);
    let page = vw(&mut b).to_screen(1, [0.; 4])[1] - vw(&mut b).to_screen(0, [0.; 4])[1];
    let k = vw(&mut b).scale();
    drag(&mut b, p, (10., page / k), NO, false);
    let now = all(&mut b);
    for (a, z) in v.iter().zip(&now) {
        assert_eq!(z.page_idx, 1);
        assert!((z.bbox[0] - a.bbox[0] - 10.).abs() < 1.5 && (z.bbox[1] - a.bbox[1]).abs() < 1.5, "{:?} {:?}", a.bbox, z.bbox);
    }
    assert_eq!(chosen(&mut b).len(), 2);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(all(&mut b).iter().map(|o| o.bbox).collect::<Vec<_>>(), v.iter().map(|o| o.bbox).collect::<Vec<_>>());
}
#[test]
fn sized_with_the_keys() {
    // The corner at the bottom right, and the side on the right.
    for (x, y, m, to) in [
        (1., 1., NO, [0, 0, 20, 5]),
        (1., 1., SHIFT, [0, 0, 20, 10]),
        (1., 1., ALT, [-20, -5, 40, 10]),
        (1., 0.5, NO, [0, 0, 20, 0]),
        (1., 0.5, SHIFT, [0, -5, 20, 10]),
        (0., 0.5, NO, [20, 0, -20, 0]),
        (0., 0., NO, [20, 5, -20, -5]),
    ] {
        let mut b = three();
        let was = boxes(&mut b)[0];
        let o = all(&mut b)[0];
        b.app.choose_object(o.id);
        b.paint();
        let p = at(&mut b, o, x, y);
        drag(&mut b, p, (20., 5.), m, true);
        let now = chosen(&mut b)[0];
        let want: Vec<i32> = was.iter().zip(to).map(|(a, d)| a + d).collect();
        assert!(near(&now, &want), "{x} {y} {m:?}: {was:?} {now:?} {want:?}");
    }
}
#[test]
fn turned_by_the_handle() {
    for (m, turn) in [(NO, 50.), (SHIFT, 45.)] {
        let mut b = three();
        let o = all(&mut b)[2];
        b.app.choose_object(o.id);
        b.paint();
        let c = vw(&mut b).to_screen(0, o.bbox);
        let centre = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
        let from = (centre.0, c[1] - 22.);
        let (s, k) = 50f32.to_radians().sin_cos();
        let scale = vw(&mut b).scale();
        drag(&mut b, from, ((centre.0 + 100. * s - from.0) / scale, (centre.1 - 100. * k - from.1) / scale), m, true);
        assert_eq!(b.app.all_chosen()[0].turn, turn);
    }
}
#[test]
fn the_one_behind() {
    let mut b = three();
    let v = all(&mut b);
    // Where the ellipse and the rectangle are both.
    let p = at(&mut b, v[2], 0.2, 0.2);
    click(&mut b, p, NO);
    assert_eq!(b.app.selected_object_id(), Some(v[2].id));
    for k in [1, 2, 1] {
        click(&mut b, p, ALT);
        assert_eq!(b.app.selected_object_id(), Some(v[k].id));
    }
}
/// The text over an object is for the cursor, and Ctrl takes the object.
#[test]
fn behind_the_text() {
    let mut b = three();
    let id = all(&mut b)[0].id;
    let paragraph = vw(&mut b).editor().unwrap().start().p;
    let t = vw(&mut b).pages[0].texts.iter().find(|t| t.source.p == paragraph).map(|t| [t.x, t.y, t.w, t.h]).unwrap();
    b.app.edit_word(|e, s| {
        let s = e.wrap(s, id, Wrapper::Behind)?;
        e.move_object(s, id, t[0] - 20., paragraph, -20.)
    });
    b.paint();
    b.app.leave_chosen(vec![]);
    let c = vw(&mut b).to_screen(0, [t[0] + 4., t[1] + t[3] / 2., 0., 0.]);
    click(&mut b, (c[0], c[1]), NO);
    assert!(!b.app.object_selected());
    click(&mut b, (c[0], c[1]), CTRL);
    assert_eq!(b.app.selected_object_id(), Some(id));
    b.app.leave_chosen(vec![]);
    let c = vw(&mut b).to_screen(0, [t[0] - 10., t[1] + 10., 0., 0.]);
    click(&mut b, (c[0], c[1]), NO);
    assert_eq!(b.app.selected_object_id(), Some(id));
}
/// A line has no height: it is taken from nearby, and does not get one when it is made longer.
#[test]
fn a_straight_line() {
    let mut b = three();
    put(&mut b, ShapeKind::Line, [150., 160., 100., 0.], "");
    let o = all(&mut b).pop().unwrap();
    b.app.leave_chosen(vec![]);
    let p = at(&mut b, o, 0.4, 0.5);
    click(&mut b, (p.0, p.1 + 1.), NO);
    assert_eq!(b.app.selected_object_id(), Some(o.id));
    let p = at(&mut b, o, 1., 0.5);
    drag(&mut b, p, (30., 0.), NO, false);
    let now = chosen(&mut b)[0];
    assert!((now[2] - 130).abs() <= 1 && now[3] == 0, "{now:?}");
}
#[test]
fn let_go_with_esc() {
    let mut b = three();
    let was = boxes(&mut b);
    let o = all(&mut b)[0];
    let p = at(&mut b, o, 0.1, 0.02);
    b.app.press(p.0, p.1, NO, 1);
    b.app.move_to(p.0 + 50., p.1 + 50.);
    key(&mut b, Key::Esc, NO);
    b.app.release(p.0 + 50., p.1 + 50.);
    b.paint();
    assert_eq!((boxes(&mut b), b.app.selected_object_id()), (was, Some(o.id)));
}
/// The text of a shape is only for a click inside of it: under the text of the page, and beside the
/// shape, the cursor went into it and what was typed too.
#[test]
fn a_click_out_of_a_shape_is_for_the_text() {
    let mut b = bench("body");
    for x in [150., 320.] {
        put(&mut b, ShapeKind::Rectangle, [x, 60., 110., 60.], "in it");
    }
    b.app.leave_chosen(vec![]);
    let body = vw(&mut b).editor().unwrap().start().p;
    let v = all(&mut b);
    // On the left and under them, between them, on the right, over them, and far below.
    for (o, x, y) in [(0, -0.4, 1.3), (0, -0.4, 0.5), (0, 1.2, 0.5), (1, 1.3, 0.5), (0, 0.5, 1.4), (0, 0.5, -0.4), (0, 0.5, 4.)] {
        let p = at(&mut b, v[o], x, y);
        click(&mut b, p, NO);
        assert_eq!(vw(&mut b).cursor_pos().unwrap().p, body, "{o} {x} {y}");
        assert!(!b.app.object_selected());
    }
    b.app.key(Key::Char('z'), NO, Some("z"));
    assert!(vw(&mut b).editor().unwrap().logical(body).contains('z'));
    // A selection that begins in the text goes on in it.
    let c = vw(&mut b).to_screen(0, [86., 78., 0., 0.]);
    b.app.press(c[0], c[1], NO, 1);
    let to = at(&mut b, v[0], 0.5, 1.2);
    b.app.move_to(to.0, to.1);
    b.app.release(to.0, to.1);
    let s = vw(&mut b).current_selection().unwrap();
    assert_eq!((s.0.p, s.1.p), (body, body));
}
