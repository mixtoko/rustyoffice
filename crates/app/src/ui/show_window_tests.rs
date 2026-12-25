use super::*;
use crate::ui::tests::Bench;

fn two() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(Op::New(1)));
    b.paint();
    b
}
fn key(b: &mut Bench, k: Key) -> Option<WindowCommand> {
    b.app.key(k, Mods::default(), None)
}

#[test]
fn from_the_menu_from_the_presentation_and_with_f11() {
    let mut b = two();
    assert_eq!(b.app.present_in_window(), Some(WindowCommand::WindowShow));
    b.paint();
    assert_eq!(key(&mut b, Key::F11), Some(WindowCommand::Fullscreen(true)));
    assert_eq!(key(&mut b, Key::F11), Some(WindowCommand::WindowShow));
    // The button that closes the window ends the show, and the next time closes.
    assert_eq!(b.app.start_closing(), Some(WindowCommand::Fullscreen(false)));
    assert!(b.app.show.is_none());
    assert_eq!(key(&mut b, Key::F5), Some(WindowCommand::Fullscreen(true)));
    key(&mut b, Key::Esc);
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    let s = e.show_settings();
    e.set_show_settings(&presentation::edit::ShowSettings { window: true, ..s }).unwrap();
    assert_eq!(key(&mut b, Key::F5), Some(WindowCommand::WindowShow));
    key(&mut b, Key::Esc);
    // A preview too, at the next chance of the window.
    b.app.start_preview();
    assert_eq!(b.app.show_command(), Some(WindowCommand::WindowShow));
}

/// The window changes its size in the middle of a transition: its images too, not its clock.
#[test]
fn a_window_of_another_size_in_the_middle_of_a_step() {
    let mut b = two();
    b.app.slides().unwrap().editor.as_mut().unwrap().set_transition(1, Transition { kind: Kind::Push, dir: Direction::Left, ms: 60_000 }).unwrap();
    b.app.present_in_window();
    b.paint();
    b.app.move_show(1);
    b.paint();
    b.app.advance_step(20_000);
    let mut size = |w: usize, h: usize| {
        let mut px = vec![0x123456; w * h];
        b.app.paint(&mut px, w, h, 1.);
        // The slide fills the width at every size: nothing of an older image is left.
        assert!(px.iter().all(|p| *p != 0x123456), "{w}x{h}");
        match &b.app.show.as_ref().unwrap().step.as_ref().unwrap().run {
            Run::Transition { maps: Some(m), .. } => {
                assert_eq!((m.0.w, m.0.h, m.1.w, m.1.h), (w, h, w, h));
                assert!(m.2.elapsed().as_millis() >= 20_000);
            }
            _ => panic!(),
        }
    };
    size(500, 300);
    size(900, 640);
    size(120, 40);
}
