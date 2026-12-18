use super::*;

fn four() -> Editor {
    let mut e = Editor::en_blanco();
    for k in 0..3 {
        e.nueva_diapositiva(Some(k), 1).unwrap();
    }
    e
}

#[test]
fn settings_and_custom_shows_are_saved_and_read_back() {
    let mut e = four();
    assert_eq!(e.show_settings(), ShowSettings::default());
    let s = ShowSettings { looping: true, use_timings: false, range: ShowRange::Custom(1), custom: vec![CustomShow { name: "Corta".into(), slides: vec![0, 2] }, CustomShow { name: "Al revés".into(), slides: vec![3, 1] }] };
    e.set_show_settings(&s).unwrap();
    assert_eq!(e.show_settings(), s);
    let b = e.bytes().unwrap();
    let mut f = Editor::nuevo(b).unwrap();
    assert_eq!(f.show_settings(), s);
    // Starting from a slide.
    let s2 = ShowSettings { range: ShowRange::From(2), ..s.clone() };
    f.set_show_settings(&s2).unwrap();
    let mut g = Editor::nuevo(f.bytes().unwrap()).unwrap();
    assert_eq!(g.show_settings(), s2);
    // Undo goes back to what the file had.
    f.deshacer(false);
    assert_eq!(f.show_settings(), s);
}

#[test]
fn slides_moved_or_deleted_keep_the_lists_right() {
    let mut e = four();
    let s = ShowSettings { custom: vec![CustomShow { name: "Dos".into(), slides: vec![1, 3] }], ..Default::default() };
    e.set_show_settings(&s).unwrap();
    let mut e = Editor::nuevo(e.bytes().unwrap()).unwrap();
    // Without touching the settings: a deleted slide leaves the list, also in the file.
    e.borrar_diapositiva(1).unwrap();
    assert_eq!(e.show_settings().custom[0].slides, vec![2]);
    let mut f = Editor::nuevo(e.bytes().unwrap()).unwrap();
    assert_eq!(f.show_settings().custom[0].slides, vec![2]);
    f.mover_diapositiva(2, 0).unwrap();
    assert_eq!(f.show_settings().custom[0].slides, vec![0]);
}

#[test]
fn a_custom_show_needs_a_name() {
    let mut e = four();
    let s = ShowSettings { custom: vec![CustomShow { name: " ".into(), slides: vec![0] }], ..Default::default() };
    assert!(e.set_show_settings(&s).is_err());
    assert_eq!(e.show_settings(), ShowSettings::default());
}
