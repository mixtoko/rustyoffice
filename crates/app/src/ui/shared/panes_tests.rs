use super::super::super::tests::Bench;
use super::*;
use crate::word_view::WordView;

/// A document of several pages, with the cursor at its start.
pub(in crate::ui) fn long(lines: usize) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    let text: Vec<String> = (0..lines).map(|i| format!("Línea número {i}")).collect();
    b.app.paste(&text.join("\n"));
    b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
    b.paint();
    b
}
fn doc(b: &Bench) -> &WordView {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    v
}
fn split(lines: usize) -> Bench {
    let mut b = long(lines);
    b.action(Action::Shared(Cmd::Split));
    b.paint();
    b
}
fn other(b: &Bench) -> (f32, f32) {
    let r = b.app.other_pane().unwrap();
    (r[0] + r[2] / 2., r[1] + r[3] / 2.)
}
fn places(b: &mut Bench) -> (f64, f64) {
    let y = b.app.bar(true).unwrap().0;
    b.app.turn_pane();
    let z = b.app.bar(true).unwrap().0;
    b.app.turn_pane();
    (y, z)
}

#[test]
fn the_wheel_moves_the_pane_under_the_mouse() {
    let mut b = split(200);
    let whole = b.app.whole();
    let (a, o) = (b.app.content, b.app.other_pane().unwrap());
    assert!(a[1] == whole[1] && a[1] + a[3] < o[1] && o[1] + o[3] == whole[1] + whole[3], "{a:?} {o:?} {whole:?}");
    let (x, y) = other(&b);
    b.app.move_to(x, y);
    b.app.wheel(0., 900., Mods::default());
    assert_eq!(places(&mut b), (0., 900.));
    assert!(!doc(&b).is_below(), "the keyboard stays where it was");
    // So does the zoom, and only there.
    let z = b.app.zoom_now();
    b.app.wheel(0., -1., Mods { ctrl: true, ..Default::default() });
    assert_eq!(b.app.zoom_now(), z);
    b.app.turn_pane();
    assert_ne!(b.app.zoom_now(), z);
    b.app.turn_pane();
    // Its bar too, which is not that of the other one.
    b.paint();
    b.click(o[0] + o[2] + 5., o[1] + o[3] - 2.);
    assert!(doc(&b).is_below());
    let (now, first) = places(&mut b);
    assert!(now > 2000. && first == 0., "{now} {first}");
}
#[test]
fn what_is_written_in_one_is_in_the_other() {
    let mut b = split(200);
    // Both see the first page: the same place of the window below, two times.
    let o = b.app.other_pane().unwrap();
    let ink = |b: &Bench, r: Rect| {
        let (x0, x1) = (r[0] as usize, (r[0] + r[2]) as usize);
        (r[1] as usize + 60..(r[1] + r[3]) as usize).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| b.pixel(*x, *y) & 0xFF < 0x60).count()
    };
    b.app.wheel(0., 0., Mods::default());
    let before = ink(&b, o);
    for c in ["M", "M", "M", "M"] {
        b.app.key(Key::Char('m'), Mods::default(), Some(c));
    }
    b.paint();
    assert!(!doc(&b).is_below());
    assert!(ink(&b, o) > before + 60, "{before} {}", ink(&b, o));
    b.action(Action::Undo);
    b.paint();
    assert!(ink(&b, o) < before + 60);
}
#[test]
fn the_keyboard_goes_to_the_pane_that_is_clicked_and_back() {
    let mut b = split(200);
    b.app.key(Key::Right, Mods::default(), None);
    let first = doc(&b).cursor_pos();
    let (x, y) = other(&b);
    b.app.move_to(x, y);
    b.app.wheel(0., 3000., Mods::default());
    b.paint();
    b.click(x, y);
    assert!(doc(&b).is_below());
    let second = doc(&b).cursor_pos();
    assert_ne!(first, second);
    let there = b.app.bar(true).unwrap().0;
    // F6: from the last pane to the bars, and from them to the first pane, where it was.
    for _ in 0..12 {
        b.key(Key::F6, false);
        if !doc(&b).is_below() {
            break;
        }
    }
    assert!(!doc(&b).is_below() && b.app.access.pane.is_none());
    assert_eq!((doc(&b).cursor_pos(), b.app.bar(true).unwrap().0), (first, 0.));
    b.key(Key::F6, false);
    assert_eq!((doc(&b).cursor_pos(), b.app.bar(true).unwrap().0), (second, there));
    b.app.key(Key::F6, Mods { shift: true, ..Default::default() }, None);
    assert_eq!(doc(&b).cursor_pos(), first);
    // Shift and a click in the other pane choose all that there is between.
    b.paint();
    b.app.press(x, y, Mods { shift: true, ..Default::default() }, 1);
    b.app.release(x, y);
    let s = doc(&b).current_selection().unwrap();
    assert_eq!((Some(s.0), Some(s.1)), (first, second));
}
#[test]
fn text_is_taken_to_the_other_pane() {
    let mut b = split(200);
    let (x, y) = other(&b);
    b.app.move_to(x, y);
    b.app.wheel(0., 3000., Mods::default());
    // The first word, held and let go below.
    b.app.key(Key::Right, Mods { ctrl: true, shift: true, alt: false }, None);
    b.paint();
    let (cx, cy) = b.app.keyboard_point();
    b.app.move_to(cx - 12., cy + 6.);
    b.app.press(cx - 12., cy + 6., Mods::default(), 1);
    assert!(b.app.dnd == Drag::Text);
    b.app.move_to(x, y - 20.);
    b.app.move_to(x, y);
    b.app.release(x, y);
    b.paint();
    let texts = doc(&b).with_editor(|e| {
        let mut v = vec![];
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| v.push(p.text()));
        v
    }).unwrap();
    assert_eq!(texts[0], "número 0");
    assert_eq!(texts.iter().filter(|t| t.matches("Línea").count() == 2).count(), 1, "{texts:?}");
}
#[test]
fn the_bar_between_them_moves_and_goes() {
    let mut b = split(200);
    let p = b.app.shared.panes.now.unwrap();
    let (x, y) = (p.divider[0] + 100., p.divider[1] + 3.);
    assert_eq!(b.app.move_to(x, y).1, Cursor::RowResize);
    b.app.press(x, y, Mods::default(), 1);
    b.app.move_to(x, y - 80.);
    b.app.release(x, y - 80.);
    b.paint();
    let q = b.app.shared.panes.now.unwrap();
    assert!((p.divider[1] - q.divider[1] - 80.).abs() <= 1.);
    // Only a click leaves it where it is.
    b.click(x, y - 80.);
    assert_eq!(b.app.shared.panes.now, Some(q));
    // To the edge, and it goes.
    b.app.press(x, y - 80., Mods::default(), 1);
    b.app.move_to(x, 1.);
    b.app.release(x, 1.);
    b.paint();
    assert!(!doc(&b).is_split() && b.app.other_pane().is_none());
    b.action(Action::Shared(Cmd::Split));
    b.paint();
    let d = b.app.shared.panes.now.unwrap().divider;
    b.app.press(d[0] + 50., d[1] + 3., Mods::default(), 2);
    b.app.release(d[0] + 50., d[1] + 3.);
    assert!(!doc(&b).is_split());
}
#[test]
fn what_is_over_the_document_is_of_no_pane() {
    let mut b = split(200);
    let (x, y) = other(&b);
    b.click(x, y);
    b.paint();
    // The find box is over the upper pane, and looks in the one with the keyboard.
    b.action(Action::Find);
    b.paint();
    let f = b.app.areas.iter().find(|z| z.1 == Action::TextField(FieldId::Search)).unwrap().0;
    assert!(f[1] < b.app.content[1]);
    b.click(f[0] + 20., f[1] + 20.);
    assert!(doc(&b).is_below());
}
/// The scroll that is kept with each step may be of the other pane and of another zoom.
#[test]
fn what_was_done_in_one_is_undone_from_the_other() {
    for zoom in [false, true] {
        let mut b = split(200);
        let ctrl = Mods { ctrl: true, ..Default::default() };
        b.app.key(Key::End, ctrl, None);
        b.paint();
        let far = places(&mut b).0;
        b.action(Action::PageBreak);
        b.paint();
        b.app.key(Key::F6, Mods::default(), None);
        if zoom {
            let (x, y) = (b.app.content[0] + 50., b.app.content[1] + 50.);
            b.app.move_to(x, y);
            b.app.wheel(0., -1., ctrl);
        }
        b.paint();
        assert!(doc(&b).is_below());
        let (here, there) = places(&mut b);
        assert!(here < far, "{here} {far}");
        b.action(Action::Undo);
        b.paint();
        // The one with the keyboard goes to what was undone, just enough to see it, and the other stays.
        let (_, c) = doc(&b).cursor().unwrap();
        let v = doc(&b);
        let y = v.origin(v.cursor().unwrap().0).1 + c[1] * v.k();
        let area = b.app.content;
        assert!(y > area[1] && y < area[1] + area[3], "{zoom} {y} {area:?}");
        assert!((places(&mut b).1 - there).abs() < 400., "{zoom} {there} {:?}", places(&mut b));
        b.action(Action::Redo);
        b.paint();
        b.action(Action::Undo);
        assert!(doc(&b).is_below());
    }
}
