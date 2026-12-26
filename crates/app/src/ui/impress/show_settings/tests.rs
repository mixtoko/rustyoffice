use super::*;
use std::time::Duration;
use crate::ui::tests::Bench;

fn four() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.prepare_slides().unwrap();
    for _ in 0..3 {
        b.app.make(Action::Impress(Op::New(1)));
    }
    b.paint();
    b
}
fn settings(b: &mut Bench) -> ShowSettings {
    b.app.slides().unwrap().editor.as_mut().unwrap().show_settings()
}

#[test]
fn slides_typed_as_lists_and_ranges() {
    assert_eq!(parse_slides("1, 3, 5-7", 9).unwrap(), vec![0, 2, 4, 5, 6]);
    assert_eq!(parse_slides("4-2;1", 9).unwrap(), vec![3, 2, 1, 0]);
    assert!(parse_slides("0", 9).is_err() && parse_slides("10", 9).is_err() && parse_slides("", 9).is_err() && parse_slides("a-b", 9).is_err());
    assert_eq!(format_slides(&[0, 2, 4, 5, 6]), "1, 3, 5-7");
    assert_eq!(format_slides(&[3, 4]), "4, 5");
}

#[test]
fn custom_shows_from_the_dialog_and_presented() {
    let mut b = four();
    b.app.make(Action::Impress(Op::Extra(OpX::CustomShows)));
    let d = b.app.dialog.as_mut().unwrap();
    d.set(NAME, "Corta");
    d.set(SLIDES, "4, 2");
    b.app.dialog_action(Act::Button(NEW));
    assert_eq!(settings(&mut b).custom, vec![CustomShow { name: "Corta".into(), slides: vec![3, 1] }]);
    b.paint();
    // A wrong list is said and changes nothing.
    b.app.dialog.as_mut().unwrap().set(SLIDES, "9");
    b.app.dialog_action(Act::Button(SAVE));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.close_dialog();
    // From the Slide Show menu it is presented with only its slides.
    b.app.make(Action::Impress(Op::Extra(OpX::MenuShow)));
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    assert_eq!(b.app.make(Action::Impress(Op::Extra(OpX::PresentCustom(0)))), Some(WindowCommand::Fullscreen(true)));
    assert_eq!(b.app.show.as_ref().unwrap().order, vec![3, 1]);
}

/// The two lists: what is put, taken out and moved is what is typed.
#[test]
fn a_custom_show_from_the_lists() {
    let mut b = four();
    b.app.make(Action::Impress(Op::Extra(OpX::CustomShows)));
    b.paint();
    b.app.dialog.as_mut().unwrap().set(NAME, "Corta");
    let typed = |b: &Bench| b.app.dialog.as_ref().unwrap().text(SLIDES).to_string();
    b.app.dialog_action(Act::Choose(EVERY, 2));
    for _ in 0..3 {
        b.app.dialog_action(Act::Button(PUT));
        b.paint();
    }
    // The last one again: the same slide may be twice.
    assert_eq!(typed(&b), "3, 4, 4");
    b.app.dialog_action(Act::Choose(CHOSEN, 0));
    b.app.dialog_action(Act::Button(DOWN));
    b.app.dialog_action(Act::Button(DOWN));
    b.app.dialog_action(Act::Button(DOWN));
    assert_eq!(typed(&b), "4, 4, 3");
    b.app.dialog_action(Act::Button(UP));
    b.app.dialog_action(Act::Choose(CHOSEN, 0));
    b.app.dialog_action(Act::Button(DROP));
    b.app.dialog_action(Act::Choose(EVERY, 0));
    b.app.dialog_action(Act::Button(PUT));
    assert_eq!(typed(&b), "3, 1, 4");
    // What cannot be read is said, and is not lost.
    b.app.dialog.as_mut().unwrap().set(SLIDES, "3, x");
    b.app.dialog_action(Act::Button(PUT));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some() && typed(&b) == "3, x");
    b.app.dialog.as_mut().unwrap().set(SLIDES, "3, 1");
    b.app.dialog_action(Act::Button(NEW));
    assert_eq!(settings(&mut b).custom, vec![CustomShow { name: "Corta".into(), slides: vec![2, 0] }]);
}

#[test]
fn enter_keeps_the_custom_show_that_is_written() {
    let mut b = four();
    b.app.make(Action::Impress(Op::Extra(OpX::CustomShows)));
    b.paint();
    let mut write = |id: u8, s: &str| {
        b.app.dialog.as_mut().unwrap().focus = id;
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
    };
    write(NAME, "Corta");
    write(SLIDES, "42");
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "there is no slide 42");
    b.app.key(Key::Backspace, Mods::default(), None);
    b.app.key(Key::Enter, Mods::default(), None);
    assert_eq!(settings(&mut b).custom, vec![CustomShow { name: "Corta".into(), slides: vec![3] }]);
    b.paint();
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(b.app.dialog.is_none());
}

#[test]
fn settings_dialog_loop_and_start() {
    let mut b = four();
    b.app.make(Action::Impress(Op::Extra(OpX::ShowSettings)));
    b.app.dialog_action(Act::Choose(RANGE, 1));
    b.app.dialog.as_mut().unwrap().set(FROM, "3");
    b.app.dialog_action(Act::Toggle(LOOP));
    b.paint();
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    let s = settings(&mut b);
    assert_eq!((s.range, s.looping), (ShowRange::From(2), true));
    // F5 starts at the third slide; after the last one comes the first again.
    assert_eq!(b.app.key(Key::F5, Mods::default(), None), Some(WindowCommand::Fullscreen(true)));
    assert_eq!(b.app.show.as_ref().unwrap().i, 2);
    b.app.key(Key::Right, Mods::default(), None);
    b.app.key(Key::Right, Mods::default(), None);
    assert_eq!(b.app.show.as_ref().unwrap().i, 0);
    b.app.key(Key::Esc, Mods::default(), None);
    // With a pause, a black screen before, which goes on by itself.
    b.app.make(Action::Impress(Op::Extra(OpX::ShowSettings)));
    b.paint();
    b.app.dialog.as_mut().unwrap().set(PAUSE, "4000");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.dialog.as_mut().unwrap().set(PAUSE, "7");
    b.app.dialog_action(Act::Accept);
    assert_eq!(settings(&mut b).pause, 7);
    b.app.key(Key::F5, Mods::default(), None);
    b.app.key(Key::Right, Mods::default(), None);
    b.app.key(Key::Right, Mods::default(), None);
    let mut px = vec![0u32; 320 * 180];
    let mut l = Canvas::new(&mut px, 320, 180);
    b.app.paint_show(&mut l, 320, 180, 1.);
    let p = b.app.show.as_mut().unwrap();
    assert_eq!(p.i, 4);
    let a = p.arrival.as_mut().unwrap();
    assert_eq!(a.2, Some(Duration::from_secs(7)));
    a.1 -= Duration::from_secs(8);
    b.app.paint_show(&mut l, 320, 180, 1.);
    assert_eq!(b.app.show.as_ref().unwrap().i, 0);
}

#[test]
fn rehearsal_records_the_time_of_each_slide() {
    let mut b = four();
    assert_eq!(b.app.make(Action::Impress(Op::Extra(OpX::Rehearse))), Some(WindowCommand::Fullscreen(true)));
    let mut px = vec![0u32; 320 * 180];
    let mut l = Canvas::new(&mut px, 320, 180);
    b.app.paint_show(&mut l, 320, 180, 1.);
    assert!(b.app.show_next_tick().is_some(), "the clock ticks");
    b.app.key(Key::Right, Mods::default(), None);
    b.app.paint_show(&mut l, 320, 180, 1.);
    b.app.key(Key::Esc, Mods::default(), None);
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    assert_eq!((e.advance(0), e.advance(1), e.advance(2)), (Some(1000), Some(1000), None));
    // One undo step takes them all back.
    b.app.make(Action::Undo);
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    assert_eq!((e.advance(0), e.advance(1)), (None, None));
}

#[test]
fn a_show_that_clicks_do_not_move_and_its_pointer() {
    let mut b = four();
    b.app.make(Action::Impress(Op::Extra(OpX::ShowSettings)));
    b.app.dialog_action(Act::Toggle(BY_CLICK));
    b.app.dialog_action(Act::Choose(POINTER, 2));
    b.app.dialog_action(Act::Accept);
    let s = settings(&mut b);
    assert_eq!((s.by_click, s.pointer), (false, Pointer::Never));
    b.app.key(Key::F5, Mods::default(), None);
    let mut px = vec![0u32; 320 * 180];
    b.app.paint_show(&mut Canvas::new(&mut px, 320, 180), 320, 180, 1.);
    b.app.show_mouse_move(100., 100.);
    b.app.show_click(100., 100.);
    assert_eq!((b.app.show.as_ref().unwrap().i, b.app.show_cursor_hidden()), (0, true));
    b.app.key(Key::Right, Mods::default(), None);
    assert_eq!(b.app.show.as_ref().unwrap().i, 1);
    let p = b.app.show.as_mut().unwrap();
    (p.extra.pointer, p.moved_at) = (Pointer::Always, std::time::Instant::now() - std::time::Duration::from_secs(60));
    assert!(!b.app.show_cursor_hidden());
}

#[test]
fn a_kiosk_only_moves_by_itself_and_starts_again() {
    let mut b = four();
    b.app.make(Action::Impress(Op::Extra(OpX::ShowSettings)));
    b.app.dialog_action(Act::Toggle(KIOSK));
    b.paint();
    b.app.dialog.as_mut().unwrap().set(RESTART, "0");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.dialog.as_mut().unwrap().set(RESTART, "30");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    let s = settings(&mut b);
    assert_eq!((s.kiosk, s.looping), (Some(30_000), true));

    b.app.key(Key::F5, Mods::default(), None);
    let mut px = vec![0u32; 320 * 180];
    let mut paint = |b: &mut Bench| b.app.paint_show(&mut Canvas::new(&mut px, 320, 180), 320, 180, 1.);
    paint(&mut b);
    let place = |b: &Bench| b.app.show.as_ref().map(|p| p.i);
    for k in [Key::Right, Key::Enter, Key::Char(' '), Key::End, Key::Char('b')] {
        b.app.key(k, Mods::default(), None);
    }
    b.app.show_click(100., 100.);
    b.app.show_wheel(1.);
    b.app.show_right_click(100., 100.);
    let p = b.app.show.as_ref().unwrap();
    assert!((p.i, p.click) == (0, 0) && p.menu.is_none() && p.screen.is_none());
    // Taken by a link to the third slide and left there.
    b.app.go_to_show_slide(2);
    paint(&mut b);
    assert_eq!(place(&b), Some(2));
    assert!(b.app.show.as_ref().unwrap().abandoned_at().is_some());
    paint(&mut b);
    assert_eq!(place(&b), Some(2));
    let p = b.app.show.as_mut().unwrap();
    p.arrival.as_mut().unwrap().1 -= Duration::from_secs(31);
    p.extra.used = None;
    paint(&mut b);
    assert_eq!(place(&b), Some(0));
    b.app.key(Key::Esc, Mods::default(), None);
    assert!(b.app.show.is_none());
}

/// The screens of this computer, also one that was chosen and is not connected now.
#[test]
fn the_screen_of_the_show_is_chosen() {
    use crate::screens::{known, set_known, take_ask};
    let mut b = four();
    take_ask();
    b.app.make(Action::Impress(Op::Extra(OpX::ShowSettings)));
    assert!(take_ask(), "the window is asked for them");
    set_known(["DP-1", "HDMI-1"].iter().enumerate().map(|(i, n)| ScreenInfo::new(Some(n.to_string()), i, (1920, 1080))).collect());
    b.paint();
    let s = settings(&mut b);
    let mut c = SettingsDialog { s, n: 4, screens: Preference { screen: Some("DP-9".into()), console: true }, fixed: false };
    let offered = |c: &SettingsDialog, d: &Dialog| c.rows(d).into_iter().flatten().find_map(|x| if let Control::Dropdown { id: SCREEN, options, selected, .. } = x { Some((options, selected)) } else { None }).unwrap();
    let mut d = b.app.dialog.take().unwrap();
    let (options, selected) = offered(&c, &d);
    assert_eq!((options.len(), selected), (4, 3));
    assert!(options[3].starts_with("DP-9"));
    // It stays as it was, or another one is taken.
    c.touch(&mut b.app, &mut d, Act::Choose(SCREEN, 3));
    assert_eq!(c.screens.screen.as_deref(), Some("DP-9"));
    c.touch(&mut b.app, &mut d, Act::Choose(SCREEN, 2));
    c.touch(&mut b.app, &mut d, Act::Toggle(CONSOLE));
    assert_eq!(c.screens, Preference { screen: Some("HDMI-1".into()), console: false });
    assert_eq!((offered(&c, &d).0.len(), offered(&c, &d).1), (3, 2));
    assert_eq!(c.screens.places(&known(), 0), crate::screens::Places { show: Some(1), console: None });
    c.touch(&mut b.app, &mut d, Act::Choose(SCREEN, 0));
    assert_eq!(c.screens.screen, None);
}

/// Of a read-only presentation nothing changes, but the screen is of the computer.
#[test]
fn a_read_only_presentation_lets_choose_the_screen() {
    let mut b = four();
    b.app.tabs[0].modify.locked = true;
    b.app.make(Action::Impress(Op::Extra(OpX::ShowSettings)));
    b.paint();
    let d = b.app.dialog.as_ref().unwrap();
    assert_eq!(d.focus, SCREEN);
    let was = Preference::current();
    let mut c = SettingsDialog { s: ShowSettings::default(), n: 0, screens: Preference { screen: None, console: !was.console }, fixed: true };
    assert_eq!(c.rows(d).len(), 3);
    let mut d = b.app.dialog.take().unwrap();
    // Tests do not keep the settings: what matters is that the presentation is not asked for.
    c.accept(&mut b.app, &mut d).unwrap();
}
