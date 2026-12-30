//! What everybody does with an object without thinking: another one like it, the next one, dragging it
//! with Shift, Ctrl or Alt, and choosing the one behind.
use super::super::tests::Bench;
use super::tools_tests::{bench, texts, vw};
use super::*;
use document::edit::{NewShape, ShapeKind, Wrapper};

pub(super) const NO: Mods = Mods { ctrl: false, shift: false, alt: false };
pub(super) const SHIFT: Mods = Mods { shift: true, ..NO };
pub(super) const CTRL: Mods = Mods { ctrl: true, ..NO };
pub(super) const ALT: Mods = Mods { alt: true, ..NO };

pub(super) fn put(b: &mut Bench, kind: ShapeKind, [x, y, width, height]: [f32; 4], text: &str) {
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
pub(super) fn all(b: &mut Bench) -> Vec<ObjectView> {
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
pub(super) fn boxes(b: &mut Bench) -> Vec<[i32; 4]> {
    all(b).iter().map(|o| o.bbox.map(|v| v.round() as i32)).collect()
}
/// A point of an object in the window: from 0 to 1 of its width and its height.
pub(super) fn at(b: &mut Bench, o: ObjectView, x: f32, y: f32) -> (f32, f32) {
    let c = vw(b).to_screen(o.page_idx, o.bbox);
    (c[0] + c[2] * x, c[1] + c[3] * y)
}
/// Drags that much, in points; the keys are pressed once it is held if `late`.
pub(super) fn drag(b: &mut Bench, from: (f32, f32), d: (f32, f32), m: Mods, late: bool) {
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
pub(super) fn click(b: &mut Bench, p: (f32, f32), m: Mods) {
    drag(b, p, (0., 0.), m, false);
}
pub(super) fn key(b: &mut Bench, k: Key, m: Mods) {
    b.app.key(k, m, if let Key::Char(_) = k { Some("d") } else { None });
    b.paint();
}
pub(super) fn chosen(b: &mut Bench) -> Vec<[i32; 4]> {
    b.app.all_chosen().iter().map(|o| o.bbox.map(|v| v.round() as i32)).collect()
}
pub(super) fn near(a: &[i32], b: &[i32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1)
}
/// The identifiers that the file has, none twice.
pub(super) fn saved(b: &mut Bench) -> document::Document {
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
    // Enter goes to its text, as a double click does, and nothing is written in the document.
    key(&mut b, Key::Enter, NO);
    assert!(!b.app.object_selected() && !b.app.layout_dialog_open());
    assert_eq!(vw(&mut b).shape_written_in(), Some(v[0].id));
    key(&mut b, Key::Esc, NO);
    assert_eq!(b.app.selected_object_id(), Some(v[0].id));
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
/// The same in a cell, in a header, in the second column, and with the changes tracked.
#[test]
fn wherever_it_is() {
    for place in ["cell", "bare cell", "header", "column", "tracked"] {
        let mut b = bench("");
        b.app.edit_word(|e, s| e.paste_text(s, "first\nsecond\nthird"));
        let start = vw(&mut b).editor().unwrap().start();
        vw(&mut b).go_to_pos((start, start));
        match place {
            "cell" | "bare cell" => {
                b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
                if place == "bare cell" {
                    // Its text begins where the cell before ends.
                    b.app.edit_word(|e, s| e.set_cell_margins(s, [0.; 4], true));
                    b.app.edit_word(|e, s| e.column_widths(s.1, &[200., 250.]));
                }
                b.app.key(Key::Tab, NO, None);
                if place == "bare cell" {
                    let first = vw(&mut b).cursor_pos().unwrap();
                    // Tall enough to be dragged inside of it.
                    b.app.edit_word(|e, s| e.paste_text(s, "a\nb\nc\nd\ne\nf"));
                    vw(&mut b).go_to_pos((first, first));
                }
            }
            "header" => {
                let c = vw(&mut b).to_screen(0, [300., 20., 0., 0.]);
                for times in [1, 2] {
                    b.app.press(c[0], c[1], NO, times);
                    b.app.release(c[0], c[1]);
                    b.paint();
                }
                b.app.key(Key::Char('t'), NO, Some("t"));
                let p = vw(&mut b).cursor_pos().unwrap().p;
                assert!(vw(&mut b).editor().unwrap().in_story(p));
            }
            "column" => b.app.edit_word(|e, s| {
                let s = e.section_columns(s, 2)?;
                e.column_break(s)
            }),
            _ => {}
        }
        b.paint();
        put(&mut b, ShapeKind::Rectangle, [20., 10., 60., 30.], "");
        put(&mut b, ShapeKind::Ellipse, [90., 20., 40., 30.], "");
        if place == "tracked" {
            b.app.leave_chosen(vec![]);
            b.app.key(Key::Char('c'), Mods { shift: true, ..CTRL }, None);
            assert!(vw(&mut b).editor().unwrap().doc.track_changes);
        }
        let was = boxes(&mut b);
        assert_eq!(was.len(), 2, "{place}");
        let o = all(&mut b)[0];
        b.app.leave_chosen(vec![o]);
        for (k, d) in [(Key::Right, [28, 0]), (Key::Down, [28, 28]), (Key::Left, [0, 28]), (Key::Up, [0, 0])] {
            key(&mut b, k, SHIFT);
            let now = chosen(&mut b);
            assert!(near(&now[0], &[was[0][0] + d[0], was[0][1] + d[1], was[0][2], was[0][3]]), "{place} {k:?} {now:?} {was:?}");
        }
        let p = at(&mut b, o, 0.3, 0.3);
        drag(&mut b, p, (25., 15.), NO, false);
        let now = chosen(&mut b);
        assert!(near(&now[0], &[was[0][0] + 25, was[0][1] + 15, was[0][2], was[0][3]]), "{place} {now:?} {was:?}");
        key(&mut b, Key::Char('d'), CTRL);
        let now = chosen(&mut b);
        assert!(near(&now[0], &[was[0][0] + 43, was[0][1] + 33, was[0][2], was[0][3]]), "{place} {now:?} {was:?}");
        let id = b.app.selected_object_id();
        // What was struck out where it was dragged from is not one of them.
        for _ in 0..3 {
            assert!(b.app.object_selected(), "{place}");
            key(&mut b, Key::Tab, NO);
        }
        assert_eq!(b.app.selected_object_id(), id, "{place}");
        // The one that waits to be deleted is the same one, with its number, until it is.
        if place != "tracked" {
            saved(&mut b);
        }
        if place == "header" {
            // From the text of the page it is not chosen, as a watermark is not.
            let far = vw(&mut b).to_screen(0, [300., 120., 0., 0.]);
            click(&mut b, (far[0], far[1]), NO);
            let c = vw(&mut b).cursor_pos().unwrap().p;
            assert!(!vw(&mut b).editor().unwrap().in_story(c));
            let p = at(&mut b, o, 0.3, 0.3);
            assert!(vw(&mut b).object_at_point(p.0, p.1).is_none());
        }
    }
}
/// In a cell, what is drawn, made wider from its left or put in a group stays where it is seen: what
/// hangs from there is placed from the cell.
#[test]
fn drawn_sized_and_grouped_in_a_cell() {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
    b.app.key(Key::Tab, NO, None);
    b.app.key(Key::Char('t'), NO, Some("t"));
    b.paint();
    let t = vw(&mut b).pages[0].texts.iter().find(|t| &*t.shape.text == "t").map(|t| (t.x, t.y)).unwrap();
    let mut was = vec![];
    for (k, d) in [(1, [20., 5., 70., 60.]), (3, [110., 15., 60., 60.])] {
        let c = [t.0 + d[0], t.1 + d[1], d[2], d[3]];
        b.app.object_cmd(Am::Draw(k));
        let (p, q) = (vw(&mut b).to_screen(0, c), vw(&mut b).scale());
        b.app.leave_chosen(vec![]);
        drag(&mut b, (p[0], p[1]), (p[2] / q, p[3] / q), NO, false);
        was.push(c.map(|v| v.round() as i32));
        assert!(near(boxes(&mut b).last().unwrap(), was.last().unwrap()), "{:?} {was:?}", boxes(&mut b));
    }
    let o = all(&mut b)[0];
    b.app.leave_chosen(vec![o]);
    b.paint();
    // By the handle on its left.
    let p = at(&mut b, o, 0., 0.5);
    drag(&mut b, p, (-10., 0.), NO, false);
    was[0][0] -= 10;
    was[0][2] += 10;
    assert!(near(&chosen(&mut b)[0], &was[0]), "{:?} {was:?}", chosen(&mut b));
    let v = all(&mut b);
    b.app.leave_chosen(v);
    b.app.writer_layout_cmd(Am::Group);
    b.paint();
    let g = boxes(&mut b);
    assert!(g.len() == 1 && near(&g[0], &[was[0][0], was[0][1], was[1][0] + was[1][2] - was[0][0], was[1][1] + was[1][3] - was[0][1]]), "{g:?} {was:?}");
    b.app.writer_layout_cmd(Am::Ungroup);
    b.paint();
    let g = boxes(&mut b);
    assert!(g.len() == 2 && near(&g[0], &was[0]) && near(&g[1], &was[1]), "{g:?} {was:?}");
    saved(&mut b);
}
/// What is struck out waits for the change to be accepted: it goes nowhere.
#[test]
fn struck_out_it_does_not_move() {
    let mut b = three();
    b.app.leave_chosen(vec![]);
    b.app.key(Key::Char('c'), Mods { shift: true, ..CTRL }, None);
    assert!(vw(&mut b).editor().unwrap().doc.track_changes);
    let o = all(&mut b)[0];
    b.app.leave_chosen(vec![o]);
    b.app.object_cmd(Am::DeleteObject);
    b.paint();
    let was = boxes(&mut b);
    assert_eq!(was.len(), 3);
    let o = all(&mut b)[0];
    b.app.leave_chosen(vec![o]);
    key(&mut b, Key::Right, SHIFT);
    assert_eq!(boxes(&mut b), was);
    let p = at(&mut b, o, 0.3, 0.3);
    drag(&mut b, p, (25., 15.), NO, false);
    assert_eq!(boxes(&mut b), was);
}
/// With shapes chosen, a format of the text is for theirs, and what they have is for all of them.
#[test]
fn what_is_ordered_goes_to_all_that_is_chosen() {
    let mut b = three();
    let v = all(&mut b);
    let (a, c) = (v[0].id, v[1].id);
    b.app.edit_word(|e, s| e.set_shape_text(s, c, "round\ntwo"));
    b.paint();
    let bold = |b: &mut Bench, id: u32| -> Vec<bool> {
        let e = vw(b).editor().unwrap();
        e.texts_in(id).iter().flat_map(|s| e.paragraph(s.0.p).unwrap().chunks.iter().map(|c| c.prop.bold).collect::<Vec<_>>()).collect()
    };
    b.app.choose_objects(&[a, c]);
    b.app.make(Action::Bold);
    b.app.make(Action::HAlign(2));
    b.paint();
    assert_eq!((bold(&mut b, a), bold(&mut b, c)), (vec![true], vec![true]));
    assert_eq!(b.app.all_chosen().len(), 2);
    let e = vw(&mut b).editor().unwrap();
    let [s] = e.texts_in(c)[..] else { panic!() };
    assert!([s.0.p, s.1.p].iter().all(|p| e.paragraph(*p).unwrap().prop.align == document::Align::Right) && s.0.p != s.1.p);
    // Not the text they hang from.
    let p = e.paragraph(e.start().p).unwrap();
    assert!(p.prop.align == document::Align::Left && p.chunks.iter().all(|c| !c.prop.bold));
    // Each is one step.
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!((bold(&mut b, a), bold(&mut b, c)), (vec![false], vec![false]));
    // Without a letter, it is said.
    let empty = v[2].id;
    b.app.choose_objects(&[empty]);
    let n = vw(&mut b).editor().unwrap().texts_in(empty).len();
    b.app.make(Action::Bold);
    assert_eq!(n, 0);
    assert!(b.app.tabs[b.app.current].note.as_deref().is_some_and(|n| n.contains("texto")), "{:?}", b.app.tabs[b.app.current].note);
    // The dialog has their text selected.
    b.app.choose_objects(&[c]);
    b.app.into_chosen_text();
    assert_eq!(vw(&mut b).current_selection().unwrap(), vw(&mut b).editor().unwrap().texts_in(c)[0]);
    // The wrapping of all of them, and only what is for several is offered.
    b.app.choose_objects(&[a, c]);
    b.app.object_cmd(Am::Wrap(1));
    b.paint();
    let e = vw(&mut b).editor().unwrap();
    assert_eq!(e.object_info(a).unwrap().wrapper, e.object_info(c).unwrap().wrapper);
    assert_ne!(e.object_info(a).unwrap().wrapper, e.object_info(empty).unwrap().wrapper);
    b.app.choose_objects(&[a, c]);
    let o = b.app.all_chosen()[0];
    let p = at(&mut b, o, 0.1, 0.05);
    assert!(b.app.object_menu(p.0, p.1));
    let bar::List::Options(m) = &b.app.menu.as_ref().unwrap().what else { panic!() };
    let off = |a: Am| m.iter().find(|c| c.order == Some(Action::WriterLayout(a))).unwrap().off;
    assert!(off(Am::Size) && off(Am::ShapeText) && off(Am::AltText) && !off(Am::WrapMenu) && !off(Am::Border) && !off(Am::Group));
}
/// The cursor may be far from what is dragged: the view stays where it is.
#[test]
fn letting_go_does_not_scroll() {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.paste_text(s, &"line\n".repeat(120)));
    put(&mut b, ShapeKind::Rectangle, [200., -200., 80., 40.], "");
    let start = vw(&mut b).editor().unwrap().start();
    let one = all(&mut b).pop().unwrap();
    for (x, y, d) in [(0.5, 0.5, (30., 40.)), (1., 1., (30., 20.))] {
        vw(&mut b).go_to_pos((start, start));
        let v = vw(&mut b);
        let y0 = v.to_screen(one.page_idx, one.bbox)[1] as f64 + v.scrolled() - 300.;
        v.scroll_to(true, y0);
        b.paint();
        let (was, o) = (vw(&mut b).scrolled(), all(&mut b).pop().unwrap());
        assert!(was > 100.);
        let p = at(&mut b, o, x, y);
        drag(&mut b, p, d, NO, false);
        let now = all(&mut b).pop().unwrap();
        assert!(now.bbox != o.bbox);
        assert_eq!(vw(&mut b).scrolled(), was);
    }
}
/// Placed from the page, the margins, the column, the paragraph or the line, or against one of their sides, and with the
/// text around it in each way: moved, sized and turned it is left where the drag shows it, and undone, where it was.
#[test]
fn anchored_in_each_way() {
    let text = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore. ".repeat(3);
    let base = {
        let mut b = bench("");
        b.app.edit_word(|e, s| e.paste_text(s, &vec![text.as_str(); 9].join("\n")));
        let v = vw(&mut b);
        let mut p = v.editor().unwrap().start();
        for _ in 0..3 {
            p.p = v.editor().unwrap().neighbor(p.p, 1).unwrap();
        }
        v.go_to_pos((p, p));
        put(&mut b, ShapeKind::Rectangle, [200., 10., 90., 50.], "");
        b.app.tabs[0].bytes().unwrap()
    };
    let across = ["page>120", "margin>60", "column>100", "character>20", "leftMargin>90", "rightMargin>-200", "margin=center", "page=right", "column=left", "margin=inside", "page=outside"];
    let down = ["page>300", "margin>200", "paragraph>20", "line>10", "topMargin>250", "bottomMargin>-300", "margin=center", "page=center", "margin=top", "paragraph>-30", "margin=bottom"];
    let around = [r#"<wp:wrapSquare wrapText="bothSides"/>"#, "<wp:wrapTopAndBottom/>", "<wp:wrapNone/>"];
    let mut wrong = vec![];
    for (i, h) in across.iter().enumerate() {
        for (j, d) in down.iter().enumerate() {
            let wrap = around[(i + j) % 3];
            let mut q = ooxml::Package::from_bytes(base.clone()).unwrap();
            let mut x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
            let mut change = |from: &str, to: &str, new: String| {
                let a = x.find(from).unwrap();
                let z = a + x[a..].find(to).unwrap() + to.len();
                x.replace_range(a..z, &new);
            };
            for (k, at) in [("H", h), ("V", d)] {
                let inner = match at.split_once('>') {
                    Some((from, n)) => format!("relativeFrom=\"{from}\"><wp:posOffset>{}</wp:posOffset>", n.parse::<i32>().unwrap() * 12700),
                    None => at.split_once('=').map(|(from, side)| format!("relativeFrom=\"{from}\"><wp:align>{side}</wp:align>")).unwrap(),
                };
                change(&format!("<wp:position{k}"), &format!("</wp:position{k}>"), format!("<wp:position{k} {inner}</wp:position{k}>"));
            }
            change("<wp:wrap", "/>", wrap.into());
            q.set("word/document.xml", x.into_bytes());
            let mut b = Bench::new();
            b.app.tab_from_bytes("a".into(), "docx", q.write().unwrap()).unwrap();
            b.paint();
            for (what, (hx, hy), by) in [("move", (0.4, 0.5), (45., 35.)), ("move back", (0.4, 0.5), (-60., -50.)), ("size", (0., 0.), (-20., -15.)), ("size below", (1., 1.), (30., 25.)), ("turn", (-1., 0.), (40., 30.))] {
                let was = all(&mut b);
                let [o] = was[..] else { panic!("{h} {d}: {} there", was.len()) };
                // In sight, with room around it.
                let v = vw(&mut b);
                let y = f64::from(v.to_screen(o.page_idx, o.bbox)[1]) + v.scrolled() - 250.;
                v.scroll_to(true, y);
                b.paint();
                let mut p = at(&mut b, o, 0.4, 0.5);
                b.app.move_to(p.0, p.1);
                b.app.press(p.0, p.1, NO, 1);
                b.app.release(p.0, p.1);
                b.paint();
                if hx < 0. {
                    let c = vw(&mut b).to_screen(o.page_idx, o.bbox);
                    p = (c[0] + c[2] / 2., c[1] - 22.);
                } else {
                    p = at(&mut b, o, hx, hy);
                }
                b.app.move_to(p.0, p.1);
                b.app.press(p.0, p.1, NO, 1);
                b.app.move_to(p.0 + by.0 / 2., p.1 + by.1 / 2.);
                b.app.move_to(p.0 + by.0, p.1 + by.1);
                b.paint();
                let to = b.app.object_goes();
                b.app.release(p.0 + by.0, p.1 + by.1);
                b.paint();
                let is = b.app.object_is();
                match (to, is) {
                    (Some(a), Some(z)) if a.1.iter().zip(z.1).all(|(a, z)| (a - z).abs() < 1.5) => {}
                    // What the text goes round does not grow below its body: it goes up.
                    _ if *d == "margin=bottom" && what == "size below" => {}
                    _ => wrong.push(format!("{h} {d} {wrap} {what}: to {to:.1?}, and is {is:.1?}")),
                }
                let after = boxes(&mut b);
                b.app.make(Action::Undo);
                b.paint();
                let back = all(&mut b);
                if back.len() != 1 || (0..4).any(|k| (back[0].bbox[k] - o.bbox[k]).abs() > 0.1) {
                    wrong.push(format!("{h} {d} {wrap} {what} undone: {:?} {:?}", o.bbox, back.iter().map(|o| o.bbox).collect::<Vec<_>>()));
                }
                b.app.make(Action::Redo);
                b.paint();
                if boxes(&mut b) != after {
                    wrong.push(format!("{h} {d} {wrap} {what} done again"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}: {:#?}", wrong.len(), &wrong[..wrong.len().min(40)]);
}
