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

/// Of a protected document only what is marked for everybody is changed, whatever the order; it is
/// painted, and there is an order to go to the next one.
#[test]
fn the_parts_that_may_be_changed() {
    let mut b = bench("uno dos tres");
    let bytes = b.app.tabs[b.app.current].bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(bytes).unwrap();
    let part = q.primary().unwrap();
    let r = |s: &str| format!("<w:r><w:t xml:space=\"preserve\">{s}</w:t></w:r>");
    let zone = |id: u32, s: &str| format!("<w:permStart w:id=\"{id}\" w:edGrp=\"everyone\"/>{}<w:permEnd w:id=\"{id}\"/>", r(s));
    q.set(&part, format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body><w:p>{}{}{}</w:p><w:p>{}{}</w:p><w:sectPr/></w:body></w:document>", r("uno "), zone(1, "dos"), r(" tres"), r("cuatro "), zone(2, "cinco")).into_bytes());
    b.open("zones.docx", &q.write().unwrap());
    b.paint();
    let marked = |b: &mut Bench| [0xF8EB_C6, 0xF8EB_C7, 0xF8EC_C6, 0xF8EC_C7, 0xF8EC_C8].map(|c| b.pixels_of(c)).iter().sum::<usize>();
    keys(&mut b, "x");
    b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
    assert_eq!(texts(&mut b), ["uno dos tres", "cuatro cinco"]);
    assert_eq!(marked(&mut b), 0);
    // Without protection there is nowhere to go, and it is said.
    b.app.writer_layout_cmd(Am::NextZone);
    assert!(b.app.tabs[b.app.current].note.is_some());
    open(&mut b);
    press(&mut b, Key::Enter);
    b.paint();
    assert!(marked(&mut b) > 0);
    keys(&mut b, "x");
    assert_eq!(texts(&mut b), ["uno dos tres", "cuatro cinco"]);
    b.app.writer_layout_cmd(Am::NextZone);
    keys(&mut b, "dós");
    b.app.writer_layout_cmd(Am::NextZone);
    keys(&mut b, "seis");
    assert_eq!(texts(&mut b), ["uno dós tres", "cuatro seis"]);
    // Round to the first one.
    b.app.writer_layout_cmd(Am::NextZone);
    let s = vw(&mut b).current_selection().unwrap();
    assert_eq!((s.0.i, s.1.i), (4, 8));
    // Everything is selected: nothing goes.
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    press(&mut b, Key::Delete);
    keys(&mut b, "x");
    assert_eq!(texts(&mut b), ["uno dós tres", "cuatro seis"]);
}
