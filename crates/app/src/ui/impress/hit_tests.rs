use super::*;
use crate::ui::tests::Bench;

fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.new_drawing();
    b.app.prepare_slides().unwrap();
    b.paint();
    b
}
fn v(b: &mut Bench) -> &mut SlidesView {
    b.app.slides().expect("slides")
}
fn screen(b: &mut Bench, p: (f32, f32)) -> (f32, f32) {
    v(b).to_screen(None, p)
}
fn put(b: &mut Bench, k: u8, c: [f32; 4]) -> u32 {
    let id = v(b).editor.as_mut().unwrap().insert_shape(0, k as usize, c).unwrap();
    b.paint();
    id
}
fn click(b: &mut Bench, p: (f32, f32), m: Mods) {
    let p = screen(b, p);
    b.app.move_to(p.0, p.1);
    b.app.press(p.0, p.1, m, 1);
    b.app.release(p.0, p.1);
    b.paint();
}
fn drag(b: &mut Bench, a: (f32, f32), z: (f32, f32), m: Mods) {
    let (a, z) = (screen(b, a), screen(b, z));
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, m, 1);
    for k in 1..=4 {
        let t = k as f32 / 4.;
        b.app.move_to(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
        b.paint();
    }
    b.app.release(z.0, z.1);
    b.paint();
}
fn boxed(b: &mut Bench, id: u32) -> [f32; 4] {
    v(b).shape(id).unwrap().bbox
}
fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.)
}
const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };
const NONE: Mods = Mods { shift: false, ctrl: false, alt: false };

#[test]
fn a_shape_is_taken_by_what_it_draws() {
    let mut b = bench();
    let under = put(&mut b, 0, [200., 200., 60., 60.]);
    let frame = put(&mut b, 0, [100., 100., 300., 300.]);
    v(&mut b).editor.as_mut().unwrap().set_color(0, &[frame], false, None).unwrap();
    let oval = put(&mut b, 2, [500., 100., 200., 100.]);
    b.paint();
    // Through an outline, what is behind; its side, itself; and nothing where it draws nothing.
    assert_eq!(v(&mut b).shape_at(230., 230.), Some(under));
    assert_eq!(v(&mut b).shape_at(101., 250.), Some(frame));
    assert_eq!(v(&mut b).shape_at(130., 130.), None);
    // Nor out of the round of an oval.
    assert_eq!(v(&mut b).shape_at(506., 106.), None);
    assert_eq!(v(&mut b).shape_at(600., 150.), Some(oval));
    // Turned, where it is seen.
    let turned = put(&mut b, 0, [500., 300., 200., 40.]);
    v(&mut b).editor.as_mut().unwrap().rotate_shapes(0, &[(turned, [500., 300., 200., 40.], 90.)]).unwrap();
    b.paint();
    assert_eq!(v(&mut b).shape_at(600., 240.), Some(turned));
    assert_eq!(v(&mut b).shape_at(520., 320.), None);
}

#[test]
fn shift_drags_straight_and_only_a_click_leaves_out() {
    let mut b = bench();
    let (p, q) = (put(&mut b, 0, [100., 100., 100., 60.]), put(&mut b, 0, [300., 100., 100., 60.]));
    click(&mut b, (150., 130.), NONE);
    drag(&mut b, (150., 130.), (250., 150.), SHIFT);
    assert!(near(boxed(&mut b, p), [200., 100., 100., 60.]), "{:?}", boxed(&mut b, p));
    assert_eq!(v(&mut b).sel, [p]);
    click(&mut b, (350., 130.), SHIFT);
    assert_eq!(v(&mut b).sel, [p, q]);
    click(&mut b, (250., 130.), SHIFT);
    assert_eq!(v(&mut b).sel, [q]);
}

#[test]
fn a_frame_with_shift_adds() {
    let mut b = bench();
    let (p, q) = (put(&mut b, 0, [100., 100., 100., 60.]), put(&mut b, 0, [300., 100., 100., 60.]));
    drag(&mut b, (80., 80.), (220., 180.), NONE);
    assert_eq!(v(&mut b).sel, [p]);
    drag(&mut b, (280., 80.), (420., 180.), SHIFT);
    assert_eq!(v(&mut b).sel, [p, q]);
    drag(&mut b, (280., 80.), (420., 180.), NONE);
    assert_eq!(v(&mut b).sel, [q]);
}

#[test]
fn a_turned_shape_grows_along_its_sides() {
    let mut b = bench();
    let id = put(&mut b, 0, [200., 200., 200., 100.]);
    v(&mut b).editor.as_mut().unwrap().rotate_shapes(0, &[(id, [200., 200., 200., 100.], 90.)]).unwrap();
    v(&mut b).sel = vec![id];
    b.paint();
    // Its right side is now below, at (300, 350): the opposite one, at (300, 150), does not move.
    drag(&mut b, (300., 350.), (320., 400.), NONE);
    assert!(near(boxed(&mut b, id), [175., 225., 250., 100.]), "{:?}", boxed(&mut b, id));
}

#[test]
fn sides_with_shift_and_past_the_other_side() {
    let mut b = bench();
    let id = put(&mut b, 4, [200., 200., 200., 100.]);
    v(&mut b).sel = vec![id];
    b.paint();
    drag(&mut b, (400., 250.), (500., 260.), SHIFT);
    assert!(near(boxed(&mut b, id), [200., 175., 300., 150.]), "{:?}", boxed(&mut b, id));
    b.key(Key::Char('z'), true);
    v(&mut b).sel = vec![id];
    b.paint();
    drag(&mut b, (400., 250.), (100., 260.), NONE);
    assert!(near(boxed(&mut b, id), [100., 200., 100., 100.]), "{:?}", boxed(&mut b, id));
    assert_eq!(v(&mut b).shape(id).unwrap().flip, (true, false));
    // One step to undo.
    b.key(Key::Char('z'), true);
    assert!(near(boxed(&mut b, id), [200., 200., 200., 100.]) && !v(&mut b).shape(id).unwrap().flip.0);
}

#[test]
fn arrows_move_by_millimetres() {
    let mut b = bench();
    let id = put(&mut b, 0, [100., 100., 100., 60.]);
    let mm = 72. / 25.4;
    let k = v(&mut b).position.k;
    for (m, d) in [(NONE, mm), (SHIFT, 10. * mm), (Mods { alt: true, ..NONE }, 1. / k)] {
        v(&mut b).sel = vec![id];
        let x = boxed(&mut b, id)[0];
        b.app.key(Key::Right, m, None);
        b.paint();
        assert!((boxed(&mut b, id)[0] - x - d).abs() < 0.02, "{m:?} {}", boxed(&mut b, id)[0] - x);
    }
}

#[test]
fn several_are_mirrored_and_turned_as_one() {
    let mut b = bench();
    let (p, q) = (put(&mut b, 0, [100., 100., 100., 60.]), put(&mut b, 0, [300., 200., 50., 60.]));
    v(&mut b).sel = vec![p, q];
    b.app.make(Action::Impress(Op::Drawing(OpD::Flip(true))));
    b.paint();
    assert!(near(boxed(&mut b, p), [250., 100., 100., 60.]) && near(boxed(&mut b, q), [100., 200., 50., 60.]));
    b.key(Key::Char('z'), true);
    assert!(near(boxed(&mut b, p), [100., 100., 100., 60.]));
    v(&mut b).sel = vec![p, q];
    b.app.make(Action::Impress(Op::Rotate(90)));
    b.paint();
    // Around (225, 180): the one on the left goes up.
    let (f, g) = (v(&mut b).shape(p).unwrap().clone(), v(&mut b).shape(q).unwrap().clone());
    assert_eq!((f.rotation, g.rotation), (90., 90.));
    assert!(near(f.bbox, [225. + 50. - 50., 180. - 75. - 30., 100., 60.]), "{:?}", f.bbox);
}

#[test]
fn one_place_up_is_over_the_next_one_it_touches() {
    let mut b = bench();
    let v0: Vec<u32> = [[0., 0., 50., 50.], [100., 0., 50., 50.], [40., 40., 50., 50.], [200., 0., 50., 50.]].into_iter().map(|c| put(&mut b, 0, c)).collect();
    let order = |b: &mut Bench| v(b).shapes().iter().map(|f| v0.iter().position(|x| *x == f.id).unwrap()).collect::<Vec<_>>();
    let step = |b: &mut Bench, k: usize, up: bool| {
        v(b).sel = vec![v0[k]];
        b.app.step_in_stack(up);
        b.paint();
        order(b)
    };
    assert_eq!(step(&mut b, 0, true), [1, 2, 0, 3]);
    assert_eq!(step(&mut b, 0, false), [1, 0, 2, 3]);
    // It touches none: all the way.
    assert_eq!(step(&mut b, 1, true), [0, 2, 3, 1]);
}

#[test]
fn a_second_click_only_writes_on_the_letters() {
    let mut b = bench();
    let id = put(&mut b, 0, [100., 100., 300., 200.]);
    click(&mut b, (120., 120.), NONE);
    click(&mut b, (120., 120.), NONE);
    assert!(v(&mut b).text.is_none());
    b.app.key(Key::Char('a'), NONE, Some("a"));
    b.app.key(Key::Char('b'), NONE, Some("b"));
    b.key(Key::Esc, false);
    b.paint();
    click(&mut b, (120., 120.), NONE);
    assert!(v(&mut b).text.is_none() && v(&mut b).sel == [id]);
    click(&mut b, (250., 200.), NONE);
    assert!(v(&mut b).text.is_some());
}

#[test]
fn alt_takes_the_one_behind() {
    let mut b = bench();
    let v0: Vec<u32> = (0..3).map(|k| put(&mut b, 0, [100. + 10. * k as f32, 100., 100., 60.])).collect();
    let alt = Mods { alt: true, ..NONE };
    click(&mut b, (150., 130.), NONE);
    let mut seen = v(&mut b).sel.clone();
    for _ in 0..3 {
        click(&mut b, (150., 130.), alt);
        seen.extend(v(&mut b).sel.clone());
    }
    assert_eq!(seen, [v0[2], v0[1], v0[0], v0[2]]);
}

#[test]
fn turned_shapes_align_by_what_is_seen() {
    let mut b = bench();
    let id = put(&mut b, 0, [200., 200., 200., 100.]);
    v(&mut b).editor.as_mut().unwrap().rotate_shapes(0, &[(id, [200., 200., 200., 100.], 90.)]).unwrap();
    v(&mut b).sel = vec![id];
    b.paint();
    b.app.make(Action::Impress(Op::Drawing(OpD::Align(0))));
    b.paint();
    assert!(near(boxed(&mut b, id), [-50., 200., 200., 100.]), "{:?}", boxed(&mut b, id));
}

#[test]
fn a_mirror_changes_the_side_it_leans_to() {
    let mut b = bench();
    let id = put(&mut b, 4, [200., 200., 200., 100.]);
    v(&mut b).editor.as_mut().unwrap().rotate_shapes(0, &[(id, [200., 200., 200., 100.], 30.)]).unwrap();
    v(&mut b).sel = vec![id];
    b.paint();
    b.app.make(Action::Impress(Op::Drawing(OpD::Flip(true))));
    b.paint();
    let f = v(&mut b).shape(id).unwrap().clone();
    assert!((f.rotation - 330.).abs() < 0.01 && f.flip == (true, false), "{} {:?}", f.rotation, f.flip);
}

#[test]
fn a_text_box_left_empty_goes_away() {
    let mut b = bench();
    let draw = |b: &mut Bench| {
        v(b).drawing.as_mut().unwrap().herr = stroke::Herr::Text;
        drag(b, (100., 100.), (300., 140.), NONE);
        assert!(v(b).text.is_some());
    };
    let steps = |b: &mut Bench| v(b).editor.as_ref().unwrap().undo_steps();
    let was = steps(&mut b);
    draw(&mut b);
    b.key(Key::Esc, false);
    b.paint();
    assert!(v(&mut b).shapes().is_empty());
    assert_eq!(steps(&mut b), was, "nothing to undo");
    // Nor if something was written and erased.
    draw(&mut b);
    b.app.key(Key::Char('a'), NONE, Some("a"));
    b.key(Key::Backspace, false);
    b.key(Key::Esc, false);
    b.paint();
    assert_eq!((v(&mut b).shapes().len(), steps(&mut b)), (0, was));
    draw(&mut b);
    click(&mut b, (500., 300.), NONE);
    assert!(v(&mut b).shapes().is_empty());
    draw(&mut b);
    b.app.key(Key::Char('a'), NONE, Some("a"));
    b.key(Key::Esc, false);
    b.paint();
    assert_eq!(v(&mut b).shapes().len(), 1);
}

/// Left by going to another page, what is there with the same number is not that box.
#[test]
fn an_empty_text_of_another_page_stays() {
    let mut b = bench();
    let there = v(&mut b).editor.as_mut().unwrap().insert_text_box(0, [100., 100., 200., 40.]).unwrap();
    v(&mut b).editor.as_mut().unwrap().duplicate(0).unwrap();
    b.paint();
    v(&mut b).extra.fresh = Some((0, there, None));
    v(&mut b).go_to(1).unwrap();
    b.paint();
    assert!(v(&mut b).shape(there).is_some(), "the copy has the same numbers");
    b.app.drop_empty_box();
    b.paint();
    assert!(v(&mut b).shape(there).is_some());
}

#[test]
fn letters_go_before_a_line_that_passes_near() {
    let mut b = bench();
    let id = put(&mut b, 0, [100., 100., 300., 200.]);
    click(&mut b, (120., 120.), NONE);
    b.app.key(Key::Char('n'), NONE, Some("nnnnnnnnnn"));
    b.key(Key::Esc, false);
    b.paint();
    let (x, y, h) = v(&mut b).shape(id).unwrap().text.as_ref().map(|t| (t.checkpoints[0].x, t.checkpoints[0].y, t.checkpoints[0].h)).unwrap();
    // Just under the letters, as in the cell of a table.
    let line = v(&mut b).editor.as_mut().unwrap().insert_line(0, (100., y + h), (400., y + h), ["none", "none"], [None, None]).unwrap();
    b.paint();
    let k = v(&mut b).position.k;
    assert_eq!(v(&mut b).shape_at(x + 8., y + h - 3. / k), Some(id));
    assert_eq!(v(&mut b).shape_at(x + 8., y + h), Some(line));
    assert_eq!(v(&mut b).shape_at(102., y + h - 3. / k), Some(line));
}

/// Where a line goes on in the next one, its end is before the space: after it, the cursor and
/// what is typed would be in the next line.
#[test]
fn the_end_of_a_line_that_goes_on() {
    let mut b = bench();
    let id = put(&mut b, 0, [100., 100., 200., 200.]);
    v(&mut b).sel = vec![id];
    b.type_text(&"palabra ".repeat(8));
    b.paint();
    let lines = |b: &mut Bench| {
        let tv = v(b).current_text_view().unwrap().clone();
        let n = tv.checkpoints.iter().map(|h| h.line).max().unwrap() + 1;
        (0..n).map(|k| tv.line_ends(0, k).unwrap()).collect::<Vec<_>>()
    };
    let at = lines(&mut b);
    assert!(at.len() > 2, "{at:?}");
    assert_eq!(at[0].1 + 1, at[1].0, "the space is between them");
    // A click past the end of the first line leaves the cursor in it.
    let h = v(&mut b).current_text_view().unwrap().checkpoints[0].clone();
    click(&mut b, (h.x + h.shape.width * h.size + 4., h.y + h.h / 2.), Mods::default());
    assert_eq!(v(&mut b).text.as_ref().unwrap().cur.i, at[0].1);
    let cur = |b: &mut Bench| v(b).text.as_ref().unwrap().cur.i;
    b.press_key(Key::Right, false, false);
    assert_eq!(cur(&mut b), at[1].0);
    // From the first letter of the second line: its own ends.
    b.press_key(Key::Home, false, false);
    assert_eq!(cur(&mut b), at[1].0);
    b.press_key(Key::End, false, false);
    assert_eq!(cur(&mut b), at[1].1);
    b.press_key(Key::End, false, false);
    assert_eq!(cur(&mut b), at[1].1);
    b.press_key(Key::Home, false, false);
    assert_eq!(cur(&mut b), at[1].0);
    // The last one ends with its space.
    b.press_key(Key::End, true, false);
    b.press_key(Key::End, false, false);
    assert_eq!(cur(&mut b), 64);
}

/// What is done with any object without thinking, in a drawing and in a presentation.
#[test]
fn dragged_copied_and_let_go() {
    const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };
    const ALT: Mods = Mods { shift: false, ctrl: false, alt: true };
    for slides in [false, true] {
        let mut b = if slides { Bench::new() } else { bench() };
        if slides {
            b.app.new_presentation();
            b.app.prepare_slides().unwrap();
            b.paint();
        }
        let id = put(&mut b, 0, [100., 100., 80., 40.]);
        let n = v(&mut b).shapes().len();
        // The keys are pressed once it is held.
        let late = |b: &mut Bench, a: (f32, f32), z: (f32, f32), m: Mods, end: Option<Key>| {
            let (a, z) = (screen(b, a), screen(b, z));
            b.app.move_to(a.0, a.1);
            b.app.press(a.0, a.1, NONE, 1);
            b.app.move_to((a.0 + z.0) / 2., (a.1 + z.1) / 2.);
            b.app.move_to(z.0, z.1);
            b.app.modifiers(m);
            b.paint();
            if let Some(k) = end {
                b.app.key(k, NONE, None);
                b.app.move_to(z.0 + 5., z.1);
            }
            b.app.release(z.0, z.1);
            b.app.modifiers(NONE);
            b.paint();
        };
        late(&mut b, (140., 120.), (240., 220.), NONE, Some(Key::Esc));
        assert!(near(boxed(&mut b, id), [100., 100., 80., 40.]) && v(&mut b).sel == [id], "{slides} {:?}", boxed(&mut b, id));
        late(&mut b, (180., 140.), (240., 220.), NONE, Some(Key::Esc));
        assert!(near(boxed(&mut b, id), [100., 100., 80., 40.]) && v(&mut b).sel == [id], "{slides} {:?}", boxed(&mut b, id));
        late(&mut b, (140., 120.), (240., 130.), SHIFT, None);
        assert!(near(boxed(&mut b, id), [200., 100., 80., 40.]), "{slides} {:?}", boxed(&mut b, id));
        late(&mut b, (280., 140.), (320., 145.), SHIFT, None);
        assert!(near(boxed(&mut b, id), [200., 100., 120., 60.]), "{slides} {:?}", boxed(&mut b, id));
        late(&mut b, (320., 160.), (330., 165.), ALT, None);
        assert!(near(boxed(&mut b, id), [190., 95., 140., 70.]), "{slides} {:?}", boxed(&mut b, id));
        late(&mut b, (260., 130.), (260., 230.), CTRL, None);
        assert_eq!(v(&mut b).shapes().len(), n + 1, "{slides}");
        let copy = v(&mut b).sel[0];
        assert!(copy != id && near(boxed(&mut b, copy), [190., 195., 140., 70.]), "{slides}");
        b.app.key(Key::Char('d'), CTRL, None);
        b.paint();
        assert_eq!((v(&mut b).shapes().len(), v(&mut b).sel.len()), (n + 2, 1), "{slides}");
        let now = v(&mut b).sel[0];
        b.app.key(Key::Tab, NONE, None);
        assert!(v(&mut b).sel.len() == 1 && v(&mut b).sel[0] != now, "{slides}");
    }
}
#[test]
fn ctrl_adds_and_takes_out_and_still_copies() {
    const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };
    let mut b = bench();
    let ids = [0., 150., 300.].map(|x| put(&mut b, 0, [50. + x, 100., 80., 40.]));
    let at = |k: usize| (90. + 150. * k as f32, 120.);
    click(&mut b, at(0), NONE);
    click(&mut b, at(1), CTRL);
    assert_eq!(v(&mut b).sel, ids[..2]);
    click(&mut b, at(2), CTRL);
    click(&mut b, at(0), CTRL);
    assert_eq!(v(&mut b).sel, ids[1..]);
    // Where there is nothing, what was chosen stays.
    click(&mut b, (300., 400.), CTRL);
    assert_eq!(v(&mut b).sel, ids[1..]);
    let mut copy = |k: usize, n: usize| {
        let before = v(&mut b).shapes().len();
        let (a, z) = (screen(&mut b, at(k)), screen(&mut b, (at(k).0, 300.)));
        b.app.move_to(a.0, a.1);
        b.app.press(a.0, a.1, CTRL, 1);
        b.app.move_to(a.0, a.1 + 30.);
        b.app.move_to(z.0, z.1);
        b.app.modifiers(CTRL);
        b.app.release(z.0, z.1);
        b.app.modifiers(NONE);
        b.paint();
        assert_eq!((v(&mut b).shapes().len() - before, v(&mut b).sel.len()), (n, n));
        b.app.make(Action::Undo);
        b.paint();
        assert!(ids.iter().all(|i| boxed(&mut b, *i)[1] == 100.));
        v(&mut b).sel = ids[1..].to_vec();
    };
    // One that was not chosen is copied alone, and those chosen together.
    copy(0, 1);
    copy(1, 2);
}
/// A line that goes straight is taken from nearby.
#[test]
fn a_straight_line_is_taken() {
    let mut b = bench();
    for (a, z, p) in [((100., 300.), (300., 300.), (200., 302.)), ((400., 100.), (400., 300.), (402., 200.))] {
        let id = v(&mut b).editor.as_mut().unwrap().insert_line(0, a, z, ["none"; 2], [None, None]).unwrap();
        b.paint();
        click(&mut b, p, NONE);
        assert_eq!(v(&mut b).sel, [id]);
        assert!(boxed(&mut b, id)[2..].contains(&0.));
    }
}
