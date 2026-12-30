use super::*;
use crate::ui::tests::Bench;
use presentation::animation::Effect;

/// A presentation with three animated shapes: the title (fade), a text box (fly in) and another
/// text box (spin).
fn animated() -> (Bench, Vec<u32>) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    b.paint();
    let v = b.app.slides().unwrap();
    let e = v.editor.as_mut().unwrap();
    let a = e.insert_text_box(0, [50., 50., 200., 60.]).unwrap();
    let c = e.insert_text_box(0, [50., 150., 200., 60.]).unwrap();
    e.set_effect(0, &[a], Some((Effect::Fade, false))).unwrap();
    e.set_effect(0, &[c], Some((Effect::FlyIn(Direction::Left), false))).unwrap();
    e.set_effect(0, &[a], Some((Effect::Rotate, false))).unwrap();
    b.paint();
    (b, vec![a, c])
}
fn pane(b: &mut Bench) -> Vec<PaneEffect> {
    b.app.slides().unwrap().editor.as_mut().unwrap().animation_list(0)
}

#[test]
fn opens_from_the_animation_menu_without_a_shape() {
    let (mut b, _) = animated();
    b.app.slides().unwrap().sel.clear();
    b.app.make(Action::Impress(Op::AnimationMenu));
    assert!(b.app.menu.is_some(), "the menu offers the pane");
    b.app.menu = None;
    b.app.make(Action::Impress(Op::Extra(super::super::OpX::AnimationPane)));
    assert!(b.app.dialog.is_some());
    b.paint();
}

#[test]
fn reorder_remove_and_retime_from_the_dialog() {
    let (mut b, ids) = animated();
    b.app.make(Action::Impress(Op::Extra(super::super::OpX::AnimationPane)));
    b.app.dialog_action(Act::Button(DOWN));
    assert_eq!(pane(&mut b).iter().map(|e| e.shape.unwrap()).collect::<Vec<_>>(), [ids[1], ids[0], ids[0]]);
    // The moved effect stays chosen: start it with the previous one, then after it.
    b.app.dialog_action(Act::Choose(START, 2));
    let l = pane(&mut b);
    assert_eq!(l[1].start, Start::AfterPrevious);
    // Delay and duration typed in seconds, with a comma.
    let d = b.app.dialog.as_mut().unwrap();
    d.set(DELAY, "0,25");
    d.set(DURATION, "1,5");
    b.app.dialog_action(Act::Button(APPLY));
    let l = pane(&mut b);
    assert_eq!((l[1].delay_ms, l[1].dur_ms), (250, 1500));
    // Wrong numbers are said, not applied.
    b.app.dialog.as_mut().unwrap().set(DELAY, "pronto");
    b.app.dialog_action(Act::Button(APPLY));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.dialog.as_mut().unwrap().set(DELAY, "0,25");
    // Another effect and another side, keeping the timing.
    b.app.dialog_action(Act::Choose(EFFECT, 3));
    b.app.dialog_action(Act::Choose(DIRECTION, 3));
    let l = pane(&mut b);
    assert_eq!((l[1].effect, l[1].dur_ms), (Some(Effect::Wipe(Direction::Up)), 1500));
    b.app.dialog_action(Act::Button(REMOVE));
    assert_eq!(pane(&mut b).len(), 2);
    // Every change is one undo step.
    b.app.close_dialog();
    b.app.make(Action::Undo);
    assert_eq!(pane(&mut b).len(), 3);
    b.paint();
}

#[test]
fn preview_plays_the_slide_and_leaves() {
    let (mut b, _) = animated();
    b.app.make(Action::Impress(Op::Extra(super::super::OpX::AnimationPane)));
    b.app.dialog_action(Act::Button(PREVIEW));
    assert!(b.app.dialog.is_none());
    assert_eq!(b.app.show_command(), Some(WindowCommand::Fullscreen(true)));
    let mut px = vec![0u32; 320 * 180];
    let mut l = Canvas::new(&mut px, 320, 180);
    // Each step goes on by itself; at the end the show closes.
    for _ in 0..400 {
        b.app.paint_show(&mut l, 320, 180, 1.);
        if let Some(o) = b.app.show_command() {
            assert_eq!(o, WindowCommand::Fullscreen(false));
            assert!(b.app.show.is_none());
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("the preview did not end");
}

#[test]
fn labels_and_choices() {
    assert_eq!(seconds(500), "0,5");
    assert_eq!(seconds(2000), "2");
    assert_eq!(choice_of(Effect::FlyIn(Direction::Right), true), (EXIT, Some(2)));
    assert_eq!(choice_of(Effect::MotionPath(0, 300), false), (PATH, Some(2)));
    let e = PaneEffect { shape: None, name: String::new(), effect: None, output: false, start: Start::AfterPrevious, delay_ms: 0, dur_ms: 500, para: None, trigger: None, trigger_name: String::new(), has_text: false, build_level: None, options: Default::default(), sound: None, node: 0 };
    assert!(label(0, &e).starts_with("1.  →"));
}

/// A slide with a three-line list (fading in as one piece) and two shapes, the second one a
/// button; the list's slide is in view.
fn list_slide() -> (Bench, usize, u32, u32, u32) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    let v = b.app.slides().unwrap();
    let e = v.editor.as_mut().unwrap();
    let k = e.new_slide(Some(0), 1).unwrap();
    let o = presentation::edit::OutlineSlide { title: Some("Plan".into()), body: Some(vec![(0, "Uno".into()), (1, "Uno a".into()), (0, "Dos".into())]) };
    e.set_outline(k, &o, false).unwrap();
    let body = e.outline_shapes(k).1.unwrap();
    e.set_effect(k, &[body], Some((Effect::Fade, false))).unwrap();
    let star = e.insert_shape(k, 0, [500., 300., 80., 60.]).unwrap();
    let button = e.insert_shape(k, 0, [500., 400., 120., 60.]).unwrap();
    e.set_effect(k, &[star], Some((Effect::Appear, false))).unwrap();
    v.go_to(k).unwrap();
    v.sel = vec![body];
    b.paint();
    (b, k, body, star, button)
}
/// With `here`, Shift: F5 then starts from the slide in view.
fn key(b: &mut Bench, k: Key, here: bool) {
    b.app.key(k, Mods { ctrl: false, shift: here, alt: false }, Some(""));
    b.paint();
}
fn list_of(b: &mut Bench, k: usize) -> Vec<PaneEffect> {
    b.app.slides().unwrap().editor.as_mut().unwrap().animation_list(k)
}

#[test]
fn text_comes_in_paragraph_by_paragraph_in_the_show() {
    let (mut b, k, body, ..) = list_slide();
    b.app.make(Action::Impress(Op::Extra(super::super::OpX::AnimationPane)));
    b.paint();
    b.app.dialog_action(Act::Choose(TEXT, 1));
    let l = list_of(&mut b, k);
    assert_eq!(l.iter().filter(|e| e.shape == Some(body)).map(|e| e.para).collect::<Vec<_>>(), [Some(0), Some(1), Some(2)]);
    assert!(label(0, &l[0]).contains("¶1"));
    b.app.close_dialog();
    key(&mut b, Key::F5, true);
    // Two clicks for the list (the second-level line comes with its parent), one for the star.
    assert_eq!(b.app.show_steps(k), 3);
    let n = |b: &mut Bench, c: usize| b.app.show_page(k, c).unwrap().commands.len();
    assert!(n(&mut b, 0) < n(&mut b, 1) && n(&mut b, 1) < n(&mut b, 2) && n(&mut b, 2) < n(&mut b, 3));
    // The box of the list is there from the start; only its lines wait.
    let p0 = b.app.show_page(k, 0).unwrap();
    assert!(p0.commands.len() > 0);
    key(&mut b, Key::Esc, false);
    // Back to one piece.
    b.app.make(Action::Impress(Op::Extra(super::super::OpX::AnimationPane)));
    b.app.dialog_action(Act::Choose(LIST, 0));
    b.app.dialog_action(Act::Choose(TEXT, 0));
    assert_eq!(list_of(&mut b, k).len(), 2);
}

#[test]
fn a_click_on_the_trigger_plays_its_effect() {
    let (mut b, k, _, star, button) = list_slide();
    b.app.slides().unwrap().sel = vec![star];
    b.app.make(Action::Impress(Op::Extra(super::super::OpX::AnimationPane)));
    b.paint();
    let names = b.app.slides().unwrap().editor.as_mut().unwrap().shape_names(k);
    let pos = names.iter().position(|s| s.0 == button).unwrap();
    b.app.dialog_action(Act::Choose(TRIGGER, pos as u16 + 1));
    let l = list_of(&mut b, k);
    assert_eq!((l[1].shape, l[1].trigger), (Some(star), Some(button)));
    b.app.close_dialog();
    key(&mut b, Key::F5, true);
    let mut px = vec![0u32; 320 * 180];
    let mut c = Canvas::new(&mut px, 320, 180);
    b.app.paint_show(&mut c, 320, 180, 1.);
    // Only the list's click goes on by clicks; the star waits for the button.
    assert_eq!(b.app.show_steps(k), 1);
    let hidden = b.app.show_page(k, 0).unwrap().commands.len();
    let (sw, sh) = b.app.slides().unwrap().sizes();
    let s = (320. / sw).min(180. / sh);
    let (ox, oy) = ((320. - sw * s) / 2., (180. - sh * s) / 2.);
    b.app.show_click(ox + 560. * s, oy + 430. * s);
    assert_eq!(b.app.show.as_ref().map(|p| (p.i, p.click)), Some((k, 1)), "the button played the star");
    assert!(b.app.show_page(k, 1).unwrap().commands.len() > hidden);
    // A click elsewhere plays the list, then leaves the slide.
    b.app.show_click(ox + 10. * s, oy + 10. * s);
    assert_eq!(b.app.show.as_ref().map(|p| p.click), Some(2));
    b.app.show_click(ox + 10. * s, oy + 10. * s);
    assert_eq!(b.app.show.as_ref().map(|p| (p.i, p.click)), Some((k + 1, 0)));
    key(&mut b, Key::Esc, false);
}

#[test]
fn a_list_comes_point_by_point_from_the_menu() {
    let (mut b, k, body, star, _) = list_slide();
    let menu = |b: &mut Bench| {
        b.app.make(Action::Impress(Op::AnimationMenu));
        let bar::List::Options(m) = &b.app.menu.as_ref().unwrap().what else { panic!() };
        let v: Vec<Action> = m.iter().filter_map(|o| o.order.clone()).collect();
        b.app.menu = None;
        v
    };
    let by = |on: bool| Action::Impress(Op::Extra(super::super::OpX::ByParagraphs(on)));
    assert!(menu(&mut b).contains(&by(true)));
    b.app.make(by(true));
    let l: Vec<PaneEffect> = list_of(&mut b, k).into_iter().filter(|e| e.shape == Some(body)).collect();
    assert_eq!(l.iter().map(|e| (e.para, e.effect)).collect::<Vec<_>>(), [0, 1, 2].map(|p| (Some(p), Some(Effect::Fade))));
    assert!(menu(&mut b).contains(&by(false)));
    b.app.make(by(false));
    assert_eq!(list_of(&mut b, k).iter().filter(|e| e.shape == Some(body)).count(), 1);
    // Without an entrance it just appears, and it is all one step.
    let ed = b.app.slides().unwrap().editor.as_mut().unwrap();
    ed.set_effect(k, &[body], None).unwrap();
    b.app.make(by(true));
    let l: Vec<PaneEffect> = list_of(&mut b, k).into_iter().filter(|e| e.shape == Some(body)).collect();
    assert_eq!(l.iter().map(|e| e.effect).collect::<Vec<_>>(), [Some(Effect::Appear); 3]);
    b.app.make(Action::Undo);
    assert!(list_of(&mut b, k).iter().all(|e| e.shape != Some(body)));
    // What has no list says nothing of it.
    b.app.slides().unwrap().sel = vec![star];
    assert!(!menu(&mut b).contains(&by(true)));
}
#[test]
fn the_triggers_say_what_is_written_in_them() {
    let (mut b, k, body, _, button) = list_slide();
    let names = b.app.slides().unwrap().editor.as_mut().unwrap().shape_names(k);
    let of = |id: u32| names.iter().find(|n| n.0 == id).unwrap().1.clone();
    assert!(of(body).ends_with(": Uno Uno a Dos"), "{}", of(body));
    assert!(!of(button).contains(':'));
}
#[test]
fn a_name_with_spaces_is_spelled_in_a_list() {
    let mut s = crate::ui::dialog::Spelled::default();
    let v = ["Una página", "Una diapositiva", "Otra"];
    let mut now = 2;
    assert!(!s.going_on(1));
    for c in ["u", "n", "a", " ", "d"] {
        now = s.find(1, c, &v, now).unwrap();
        assert!(s.going_on(1) && !s.going_on(2));
    }
    assert_eq!(now, 1);
}
/// The list of what several shapes do not share: a letter closed the program.
#[test]
fn a_list_with_nothing_chosen_is_spelled() {
    let v = ["None", "Solid colour", "Gradient"];
    let of = |keys: &[&str]| {
        let mut s = crate::ui::dialog::Spelled::default();
        keys.iter().map(|c| s.find(1, c, &v, usize::MAX)).collect::<Vec<_>>()
    };
    assert_eq!(of(&["3"]), [None]);
    assert_eq!(of(&["n"]), [Some(0)]);
    assert_eq!(of(&["s", "o"]), [Some(1), Some(1)]);
    assert_eq!(of(&["g", "g"]), [Some(2), Some(2)]);
}
