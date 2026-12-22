use super::super::deck::{deck, DeckCmd};
use super::*;
use crate::ui::tests::Bench;

fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.app.slides().unwrap().editor.as_mut().unwrap().new_slide(Some(0), 1).unwrap();
    b.paint();
    b
}
fn act(b: &mut Bench, a: Act) {
    b.app.make(Action::Dialog(a));
    b.paint();
}
fn write(b: &mut Bench, id: u8, s: &str) {
    b.app.dialog.as_mut().unwrap().set(id, s);
}

#[test]
fn properties_in_one_step() {
    let mut b = bench();
    b.app.make(deck(DeckCmd::Properties));
    b.paint();
    write(&mut b, NAME, "Portada");
    write(&mut b, FIRST, "5");
    act(&mut b, Act::Choose(SIZE, 1));
    act(&mut b, Act::Toggle(MASTER_SHAPES));
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    let state = |b: &mut Bench| {
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        (e.sizes(), e.nombre_pagina(0), e.first_number(), e.shows_master(0), e.shows_master(1))
    };
    assert_eq!(state(&mut b), ((720., 540.), Some("Portada".into()), 5, false, true));
    b.app.make(Action::Undo);
    assert_eq!(state(&mut b), ((960., 540.), None, 1, true, true));
    // A wrong number changes nothing, not even the name.
    b.app.make(deck(DeckCmd::Properties));
    b.paint();
    write(&mut b, NAME, "Otra");
    write(&mut b, FIRST, "-3");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_some());
    assert_eq!(state(&mut b), ((960., 540.), None, 1, true, true));
}

#[test]
fn goes_by_number_or_name() {
    let mut b = bench();
    b.app.slides().unwrap().editor.as_mut().unwrap().poner_nombre_pagina(1, "Final feliz").unwrap();
    for (s, k) in [("2", Some(1)), ("1", Some(0)), ("feliz", Some(1)), ("7", None), ("nada de eso", None)] {
        let before = b.app.slides().unwrap().current;
        b.app.make(deck(DeckCmd::GoTo));
        b.paint();
        write(&mut b, SLIDE, s);
        b.key(Key::Enter, false);
        assert_eq!((b.app.slides().unwrap().current, b.app.dialog.is_none()), (k.unwrap_or(before), k.is_some()), "{s}");
    }
}

#[test]
fn moves_to_the_ends() {
    let mut b = bench();
    b.app.slides().unwrap().editor.as_mut().unwrap().poner_nombre_pagina(0, "Primera").unwrap();
    b.app.make(deck(DeckCmd::MoveTo(false)));
    let v = b.app.slides().unwrap();
    assert_eq!((v.current, v.editor.as_mut().unwrap().nombre_pagina(1).as_deref()), (1, Some("Primera")));
    b.app.make(deck(DeckCmd::MoveTo(true)));
    let v = b.app.slides().unwrap();
    assert_eq!((v.current, v.editor.as_mut().unwrap().nombre_pagina(0).as_deref()), (0, Some("Primera")));
}

#[test]
fn a_small_widescreen_is_known_and_kept() {
    let mut b = bench();
    b.app.slides().unwrap().editor.as_mut().unwrap().poner_tamano(720., 405.).unwrap();
    b.app.make(deck(DeckCmd::Properties));
    b.paint();
    write(&mut b, NAME, "Una");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    assert_eq!(b.app.slides().unwrap().sizes(), (720., 405.));
}
