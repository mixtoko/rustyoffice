//! Protecting a document and lifting it, from its dialogs.
use super::super::tests::Bench;
use super::tools_tests::{bench, texts, vw};
use super::*;
use ooxml::protection::Allows;

fn open(b: &mut Bench) {
    b.app.writer_layout_cmd(Am::Protect);
    b.paint();
}
fn keys(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
fn press(b: &mut Bench, k: Key) {
    b.app.key(k, Mods::default(), None);
    b.paint();
}
fn allows(b: &mut Bench) -> Option<Allows> {
    vw(b).editor().unwrap().protection().map(|p| p.allows)
}

#[test]
fn protect_with_a_password_and_lift_it() {
    let mut b = bench("uno");
    open(&mut b);
    // The first of its list is read only.
    press(&mut b, Key::Tab);
    keys(&mut b, "Clave");
    press(&mut b, Key::Tab);
    keys(&mut b, "clave");
    press(&mut b, Key::Enter);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some() && allows(&mut b).is_none());
    // Both again, and the same.
    keys(&mut b, "Clave");
    press(&mut b, Key::Tab);
    keys(&mut b, "Clave");
    press(&mut b, Key::Enter);
    assert!(b.app.dialog.is_none());
    assert_eq!(allows(&mut b), Some(Allows::Nothing));
    keys(&mut b, "x");
    assert_eq!(texts(&mut b), ["uno"]);
    // It is not lifted without it.
    open(&mut b);
    keys(&mut b, "otra");
    press(&mut b, Key::Enter);
    assert!(b.app.dialog.is_some() && allows(&mut b).is_some());
    keys(&mut b, "Clave");
    press(&mut b, Key::Enter);
    assert!(b.app.dialog.is_none() && allows(&mut b).is_none());
    keys(&mut b, "x");
    assert_eq!(texts(&mut b).concat().len(), 4);
}

#[test]
fn only_tracked_changes_keeps_them_on() {
    let mut b = bench("uno");
    open(&mut b);
    press(&mut b, Key::Down);
    press(&mut b, Key::Down);
    press(&mut b, Key::Tab);
    press(&mut b, Key::Enter);
    assert_eq!(allows(&mut b), Some(Allows::Tracked));
    keys(&mut b, "dos");
    let e = vw(&mut b).editor().unwrap();
    assert!(e.doc.track_changes && !e.list_changes().is_empty());
    // Without a password it is lifted with a click.
    open(&mut b);
    press(&mut b, Key::Enter);
    assert!(allows(&mut b).is_none());
}
