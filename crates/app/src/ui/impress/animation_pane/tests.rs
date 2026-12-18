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
    assert_eq!(choice_of(Effect::FlyIn(Direction::Right), true), Some(7));
    assert_eq!(choice_of(Effect::MotionPath(-10, 300), false), Some(14));
    let e = PaneEffect { shape: None, name: String::new(), effect: None, output: false, start: Start::AfterPrevious, delay_ms: 0, dur_ms: 500 };
    assert!(label(0, &e).starts_with("1.  →"));
}
