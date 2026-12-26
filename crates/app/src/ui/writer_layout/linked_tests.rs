//! Linked text boxes, from the interface.
use super::super::tests::Bench;
use super::tools_tests::{bench, vw};
use super::*;
use document::edit::{NewShape, ShapeKind, TextPos};

/// Two boxes for two lines each, side by side, below a line of text: the first one full.
fn two() -> (Bench, [ObjectView; 2]) {
    let mut b = bench("Body");
    for (x, text) in [(100., "aa\nbb"), (300., "")] {
        let f = NewShape { kind: ShapeKind::TextBox, fill: None, shape_outline: None, text: text.into(), width: 120., height: 45., x: Some(x), y: 40. };
        b.app.edit_word(|e, _| {
            let s = e.start();
            e.insert_shape((s, s), &f)
        });
        b.paint();
    }
    let mut v: Vec<ObjectView> = {
        let v = vw(&mut b);
        let boxes: Vec<_> = v.pages[0].objects.iter().map(|o| o.bbox).collect();
        boxes.iter().map(|c| {
            let c = v.to_screen(0, *c);
            v.object_at_point(c[0] + c[2] / 2., c[1] + c[3] / 2.).unwrap()
        }).collect()
    };
    v.sort_by(|a, b| a.bbox[0].total_cmp(&b.bbox[0]));
    assert_eq!(v.len(), 2);
    (b, [v[0], v[1]])
}
fn middle(b: &mut Bench, o: ObjectView) -> (f32, f32) {
    let c = vw(b).to_screen(o.page_idx, o.bbox);
    (c[0] + c[2] / 2., c[1] + c[3] / 2.)
}
fn offers(b: &mut Bench, o: ObjectView, a: Am) -> bool {
    let (x, y) = middle(b, o);
    b.app.right_click(x, y);
    let r = b.app.menu.as_ref().is_some_and(|m| matches!(&m.what, bar::List::Options(v) if v.iter().any(|o| o.order == Some(Action::WriterLayout(a)))));
    b.app.menu = None;
    r
}
fn link(b: &mut Bench, v: &[ObjectView; 2]) {
    assert!(offers(b, v[0], Am::LinkBox) && !offers(b, v[0], Am::UnlinkBox));
    b.app.writer_layout_cmd(Am::LinkBox);
    let (x, y) = middle(b, v[1]);
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    b.paint();
    assert!(!b.app.links_box());
}
/// The box where the cursor is.
fn cursor_in(b: &mut Bench, v: &[ObjectView; 2]) -> Option<usize> {
    let c = vw(b).cursor_box().unwrap();
    v.iter().position(|o| c[0] >= o.bbox[0] && c[0] <= o.bbox[0] + o.bbox[2] && c[1] >= o.bbox[1] && c[1] < o.bbox[1] + o.bbox[3])
}

#[test]
fn link_with_the_mouse_and_type_on() {
    let (mut b, v) = two();
    link(&mut b, &v);
    assert!(offers(&mut b, v[0], Am::UnlinkBox) && !offers(&mut b, v[0], Am::LinkBox));
    // A click on the text of the linked box puts the cursor in it.
    let t = vw(&mut b).pages[0].texts.iter().find(|t| &*t.shape.text == "bb").map(|t| [t.x, t.y, t.w, t.h]).unwrap();
    let c = vw(&mut b).to_screen(0, t);
    b.app.press(c[0] + c[2] + 20., c[1] + c[3] / 2., Mods::default(), 1);
    b.app.release(c[0] + c[2] + 20., c[1] + c[3] / 2.);
    b.paint();
    assert!(!b.app.object_selected());
    assert_eq!(cursor_in(&mut b, &v), Some(0));
    // What does not fit goes to the other one, and the cursor with it.
    b.app.key(Key::Enter, Mods::default(), None);
    for c in ["c", "d"] {
        b.app.key(Key::Char(c.chars().next().unwrap()), Mods::default(), Some(c));
    }
    b.paint();
    assert_eq!(cursor_in(&mut b, &v), Some(1));
    b.app.key(Key::Enter, Mods::default(), None);
    b.app.key(Key::Char('e'), Mods::default(), Some("e"));
    b.paint();
    // Up three lines, back to the first box and no further; and down again.
    let mut seen = vec![];
    for k in [Key::Up, Key::Up, Key::Up, Key::Down, Key::Down, Key::Down] {
        b.app.key(k, Mods::default(), None);
        let p = vw(&mut b).cursor_pos().unwrap();
        let t = vw(&mut b).editor().unwrap().logical(p.p);
        seen.push((cursor_in(&mut b, &v), t));
    }
    let line = |i: usize, t: &str| (Some(i), t.to_string());
    assert_eq!(seen, [line(1, "cd"), line(0, "bb"), line(0, "aa"), line(0, "bb"), line(1, "cd"), line(1, "e")]);
    // Left and right too.
    let p = vw(&mut b).cursor_pos().unwrap().p;
    let q = vw(&mut b).editor().unwrap().neighbor(p, -1).unwrap();
    let first = vw(&mut b).editor().unwrap().neighbor(q, -1).unwrap();
    vw(&mut b).cursor_at(TextPos { p: q, i: 0 });
    b.app.key(Key::Left, Mods::default(), None);
    assert_eq!((vw(&mut b).cursor_pos().unwrap(), cursor_in(&mut b, &v)), (TextPos { p: first, i: 2 }, Some(0)));
    b.app.key(Key::Right, Mods::default(), None);
    assert_eq!(cursor_in(&mut b, &v), Some(1));
}

#[test]
fn leave_it_and_what_cannot_be() {
    let (mut b, v) = two();
    assert!(offers(&mut b, v[0], Am::LinkBox));
    b.app.writer_layout_cmd(Am::LinkBox);
    // On the paper it goes on waiting, and Esc leaves it.
    let c = vw(&mut b).to_screen(0, [300., 600., 0., 0.]);
    b.app.press(c[0], c[1], Mods::default(), 1);
    b.app.release(c[0], c[1]);
    assert!(b.app.links_box());
    b.app.key(Key::Esc, Mods::default(), None);
    assert!(!b.app.links_box());
    // The second one cannot go on in the first, which has text.
    assert!(offers(&mut b, v[1], Am::LinkBox));
    b.app.writer_layout_cmd(Am::LinkBox);
    let (x, y) = middle(&mut b, v[0]);
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    b.paint();
    assert!(!vw(&mut b).document().unwrap().linked_boxes);
    link(&mut b, &v);
    assert!(vw(&mut b).document().unwrap().linked_boxes);
    // Taken away and undone.
    assert!(offers(&mut b, v[0], Am::UnlinkBox));
    b.app.writer_layout_cmd(Am::UnlinkBox);
    b.paint();
    assert!(!vw(&mut b).document().unwrap().linked_boxes);
    b.app.make(Action::Undo);
    b.paint();
    assert!(vw(&mut b).document().unwrap().linked_boxes);
}

/// A click on the text of a turned box is found where it is seen, and there the chain is straight.
#[test]
fn a_turned_box_is_written_in() {
    let (mut b, v) = two();
    link(&mut b, &v);
    b.app.edit_word(|e, s| e.turn_object(s, v[0].id, 90.));
    b.app.writer_layout.object = None;
    b.paint();
    let t = vw(&mut b).pages[0].texts.iter().find(|t| &*t.shape.text == "aa").unwrap().clone();
    assert_eq!(t.angle.degrees(), 90.);
    let at = t.at(t.w / 2.);
    let c = vw(&mut b).to_screen(0, [at.0, at.1, 0., 0.]);
    assert!(vw(&mut b).on_linked_text(c[0], c[1]));
    b.app.press(c[0], c[1], Mods::default(), 1);
    b.app.release(c[0], c[1]);
    b.paint();
    let v = vw(&mut b);
    assert_eq!(v.cursor_pos().map(|c| c.p), Some(t.source.p));
    assert!(v.pages[0].texts.iter().all(|t| t.is_level()) && v.pages[0].objects.iter().all(|o| o.turn == 0.));
    let start = v.editor().unwrap().start();
    v.cursor_at(start);
    b.paint();
    assert_eq!(vw(&mut b).pages[0].texts.iter().find(|t| &*t.shape.text == "aa").unwrap().angle.degrees(), 90.);
}
