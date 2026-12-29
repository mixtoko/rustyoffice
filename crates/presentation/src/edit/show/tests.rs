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
fn custom_shows_keep_the_identifier_that_links_have() {
    let mut e = four();
    let show = |name: &str, slides: &[usize]| CustomShow { name: name.into(), slides: slides.to_vec() };
    e.set_show_settings(&ShowSettings { custom: vec![show("A", &[0]), show("B", &[1]), show("C", &[2])], ..Default::default() }).unwrap();
    let mut q = Package::from_bytes(e.bytes().unwrap()).unwrap();
    let p = e.pres_part.clone();
    let x = String::from_utf8(q.part(&p).unwrap()).unwrap();
    // As PowerPoint leaves them once others have been deleted.
    q.set(&p, x.replace("name=\"A\" id=\"0\"", "name=\"A\" id=\"5\"").replace("name=\"B\" id=\"1\"", "name=\"B\" id=\"0\"").replace("name=\"C\" id=\"2\"", "name=\"C\" id=\"3\"").into_bytes());
    let b = q.write_linked().unwrap();
    type Change = fn(&mut ShowSettings);
    let all: [(Change, &str, Option<&str>); 6] = [
        (|s| s.looping = true, "A 5, B 0, C 3", None),
        (|s| { s.custom.remove(0); }, "B 0, C 3", None),
        (|s| s.custom.swap(0, 2), "C 3, B 0, A 5", None),
        (|s| s.custom[1].name = "New".into(), "A 5, New 0, C 3", None),
        (|s| s.custom.insert(0, CustomShow { name: "New".into(), slides: vec![3] }), "New 6, A 5, B 0, C 3", None),
        (|s| s.range = ShowRange::Custom(2), "A 5, B 0, C 3", Some("custShow id=\"3\"")),
    ];
    for (change, want, range) in all {
        let mut e = Editor::new(b.clone()).unwrap();
        let mut s = e.show_settings();
        change(&mut s);
        e.set_show_settings(&s).unwrap();
        let b = e.bytes().unwrap();
        assert_eq!(Editor::new(b.clone()).unwrap().show_settings(), s);
        let mut q = Package::from_bytes(b).unwrap();
        let x = q.xml(&p).unwrap();
        let got: Vec<String> = x.child("custShowLst").unwrap().children.iter().map(|c| format!("{} {}", c.attr("name").unwrap(), c.attr("id").unwrap())).collect();
        assert_eq!(got.join(", "), want);
        if let Some(r) = range {
            assert!(String::from_utf8(q.part("ppt/presProps.xml").unwrap()).unwrap().contains(r));
        }
    }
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
