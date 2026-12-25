//! The words of the shapes of a sheet: marked while they are written, and gone through with F7.
use super::super::sheet_text_tests::{click, drawing, key, middle, sheet, types, view, writes};
use super::super::tests::Bench;
use super::*;

fn with_spelling(texts: &[&str]) -> Bench {
    let b = sheet(texts);
    b.app.spell.rev.lock().unwrap().with_dictionary("es-ES", crate::word_view::spelling::tests::dictionary());
    b
}
/// The suggestions of the word of the menu or the panel.
fn suggested(b: &mut Bench) -> Vec<String> {
    while b.app.spell.word.as_ref().is_some_and(|p| p.sugg.is_none()) {
        b.wait_event();
    }
    b.app.spell.word.as_ref().and_then(|p| p.sugg.clone()).unwrap_or_default()
}
fn word(b: &Bench) -> Option<&str> {
    b.app.spell.word.as_ref().map(|p| p.word.as_str())
}
fn choose(b: &mut Bench, s: &str) {
    let k = suggested(b).iter().position(|x| x == s).unwrap();
    // The panel has one button for them all.
    b.app.make(Action::Spell(Oo::Change(k as u8)));
}
/// Where the red lines are, that have to be painted.
fn waves(b: &mut Bench) -> Vec<(f32, f32)> {
    b.paint();
    let v = view(b).marks_of_words();
    let red = |x: usize, y: usize| matches!(b.pixel(x, y).to_le_bytes(), [blue, green, red, _] if red > 200 && green < 160 && blue < 160);
    for (x, y) in &v {
        assert!((0..8).any(|d| (0..5).any(|k| red(*x as usize + k, *y as usize + d - 4))), "{x} {y}");
    }
    v
}

#[test]
fn unknown_words_are_marked_and_changed() {
    let mut b = with_spelling(&["hola camion"]);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    key(&mut b, Key::End, true, false);
    b.paint();
    // Its end is where the cursor is: it is still being written.
    assert!(waves(&mut b).is_empty());
    types(&mut b, " mundo");
    let w = waves(&mut b);
    assert_eq!(w.len(), 1);
    b.app.right_click(w[0].0, w[0].1 - 5.);
    assert_eq!(suggested(&mut b)[0], "camión");
    assert!(writes(&b));
    choose(&mut b, "camión");
    b.paint();
    assert_eq!(view(&mut b).writing.as_ref().unwrap().says(0), "hola camión mundo");
    assert!(waves(&mut b).is_empty());
    key(&mut b, Key::Char('z'), true, false);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().says(0), "hola camion mundo");
    // Elsewhere, the menu is that of the text.
    b.paint();
    b.app.right_click(at.0, at.1 + 25.);
    let Some(bar::Menu { what: bar::List::Options(v), .. }) = &b.app.menu else { panic!("no menu") };
    assert_eq!(v[0].text, "Cortar");
    // Ignored, it is not marked any more.
    b.app.menu = None;
    b.app.spell.rev.lock().unwrap().ignore("camion");
    b.paint();
    assert!(waves(&mut b).is_empty());
}
#[test]
fn f7_goes_through_the_shapes() {
    let mut b = with_spelling(&["hola casaa y camion", "mundo", "casaa"]);
    b.app.edit(|e, v| e.group_items(&mut v.workbook, 0, &[1, 2]));
    b.app.start_cell(Some("uno casaa"));
    b.key(Key::Enter, false);
    b.app.sheet_view().unwrap().go_to_cell(0, 0);
    let chosen = |b: &Bench| if let Some(View::Sheet(v)) = b.app.view() { v.writing.as_ref().map(|w| w.chosen_text()) } else { None };
    b.key(Key::F7, false);
    assert_eq!((word(&b), chosen(&b)), (Some("casaa"), None));
    choose(&mut b, "casa");
    assert_eq!((word(&b), chosen(&b).as_deref()), (Some("casaa"), Some("casaa")));
    // Enter takes the first suggestion.
    suggested(&mut b);
    b.key(Key::Enter, false);
    assert_eq!((word(&b), chosen(&b).as_deref()), (Some("camion"), Some("camion")));
    b.key(Key::F7, false);
    assert_eq!((word(&b), chosen(&b).as_deref()), (Some("casaa"), Some("casaa")));
    choose(&mut b, "casa");
    assert!(word(&b).is_none() && !writes(&b));
    b.action(Action::Spell(Oo::Close));
    let x = drawing(&mut b);
    assert!(!x.contains("casaa") && x.contains("camion"));
    // Each word is a step.
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!(drawing(&mut b).matches("casaa").count(), 2);
    // From the text that is being written.
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    key(&mut b, Key::End, true, false);
    b.key(Key::F7, false);
    assert_eq!(word(&b), Some("casaa"));
    assert_eq!(view(&mut b).selected, Some(1));
}
