use super::*;

fn four() -> Editor {
    let mut e = Editor::blank();
    for k in 0..3 {
        e.new_slide(Some(k), 1).unwrap();
    }
    e
}

#[test]
fn settings_and_custom_shows_are_saved_and_read_back() {
    let mut e = four();
    assert_eq!(e.show_settings(), ShowSettings::default());
    let s = ShowSettings { looping: true, pause: 30, use_timings: false, narration: false, kiosk: None, window: true, by_click: false, pointer: Pointer::Never, range: ShowRange::Custom(1), custom: vec![CustomShow { name: "Corta".into(), slides: vec![0, 2] }, CustomShow { name: "Al revés".into(), slides: vec![3, 1] }] };
    e.set_show_settings(&s).unwrap();
    assert_eq!(e.show_settings(), s);
    let b = e.bytes().unwrap();
    let mut f = Editor::new(b).unwrap();
    assert_eq!(f.show_settings(), s);
    // Starting from a slide.
    let s2 = ShowSettings { range: ShowRange::From(2), ..s.clone() };
    f.set_show_settings(&s2).unwrap();
    let mut g = Editor::new(f.bytes().unwrap()).unwrap();
    assert_eq!(g.show_settings(), s2);
    // Undo goes back to what the file had.
    f.undo(false);
    assert_eq!(f.show_settings(), s);
}

#[test]
fn slides_moved_or_deleted_keep_the_lists_right() {
    let mut e = four();
    let s = ShowSettings { custom: vec![CustomShow { name: "Dos".into(), slides: vec![1, 3] }], ..Default::default() };
    e.set_show_settings(&s).unwrap();
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    // Without touching the settings: a deleted slide leaves the list, also in the file.
    e.delete_slide(1).unwrap();
    assert_eq!(e.show_settings().custom[0].slides, vec![2]);
    let mut f = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(f.show_settings().custom[0].slides, vec![2]);
    f.move_slide(2, 0).unwrap();
    assert_eq!(f.show_settings().custom[0].slides, vec![0]);
}

#[test]
fn a_custom_show_needs_a_name() {
    let mut e = four();
    let s = ShowSettings { custom: vec![CustomShow { name: " ".into(), slides: vec![0] }], ..Default::default() };
    assert!(e.set_show_settings(&s).is_err());
    assert_eq!(e.show_settings(), ShowSettings::default());
}

#[test]
fn a_kiosk_is_read_and_written() {
    let mut e = Editor::blank();
    let s = ShowSettings { kiosk: Some(90_000), looping: true, ..Default::default() };
    e.set_show_settings(&s).unwrap();
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(e.show_settings(), s);
    // It fills the screen, whatever is asked.
    e.set_show_settings(&ShowSettings { window: true, pause: 5, ..s.clone() }).unwrap();
    assert!(!e.show_settings().window);
    e.undo(false);
    // Taken away, it is a show like any other; and a wait out of all measure has a limit.
    e.set_show_settings(&ShowSettings { kiosk: None, ..s.clone() }).unwrap();
    assert_eq!(Editor::new(e.bytes().unwrap()).unwrap().show_settings(), ShowSettings { kiosk: None, ..s.clone() });
    e.set_show_settings(&ShowSettings { kiosk: Some(u32::MAX), ..s }).unwrap();
    assert_eq!(e.show_settings().kiosk, Some(MAX_RESTART));
}
