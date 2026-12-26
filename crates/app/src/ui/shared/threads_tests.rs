use super::*;
use crate::ui::dialog::Open;
use crate::ui::tests::Bench;

fn act(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}
fn write(b: &mut Bench, s: &str) {
    b.app.dialog.as_mut().unwrap().set(TEXT, s);
    act(b, Act::Accept);
}
fn text(b: &Bench) -> String {
    b.app.dialog.as_ref().unwrap().text(TEXT).to_string()
}
fn said(b: &mut Bench) -> Vec<String> {
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    h.threads.get(&(0, 0)).map(|t| t.said.iter().map(|r| r.text.clone()).collect()).unwrap_or_default()
}
fn open(b: &mut Bench, o: Open) {
    b.action(Action::Dialog(Act::Open(o)));
    b.paint();
}

#[test]
fn a_conversation_in_a_cell() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.paint();
    b.app.key(Key::Char('c'), Mods { ctrl: true, alt: true, shift: false }, None);
    write(&mut b, "first");
    assert!(b.app.dialog.is_none());
    assert_eq!(said(&mut b), ["first"]);
    open(&mut b, Open::Reply);
    write(&mut b, "second\nwith two lines");
    // Nothing written is nothing answered.
    open(&mut b, Open::Reply);
    act(&mut b, Act::Accept);
    assert_eq!(said(&mut b).len(), 2);
    // The conversation: what is changed stays when another one is chosen, or when one is answered.
    open(&mut b, Open::Thread);
    assert_eq!(text(&b), "first");
    b.app.dialog.as_mut().unwrap().set(TEXT, "first, changed");
    act(&mut b, Act::Choose(LIST, 1));
    assert_eq!((text(&b).as_str(), said(&mut b)[0].as_str()), ("second\nwith two lines", "first, changed"));
    act(&mut b, Act::Button(REPLY));
    write(&mut b, "third");
    assert_eq!(text(&b), "third");
    act(&mut b, Act::Button(DONE));
    let done = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().threads[&(0, 0)].done;
    assert!(done(&mut b));
    act(&mut b, Act::Button(DELETE));
    assert_eq!(said(&mut b).len(), 2);
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let t = b.app.sheet_view().unwrap().sheet().unwrap().threads[&(0, 0)].clone();
    let t = told(&t);
    assert!(t.contains("\nfirst, changed\n\n↳ ") && t.ends_with("\n\nResuelto"), "{t}");
    // Each thing is a step.
    b.app.make(Action::Undo);
    assert_eq!(said(&mut b).len(), 3);
    b.app.make(Action::Undo);
    assert!(!done(&mut b));
    open(&mut b, Open::Thread);
    act(&mut b, Act::Button(DELETE));
    assert!(b.app.dialog.is_none() && said(&mut b).is_empty());
}
#[test]
fn a_note_is_still_a_note() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.paint();
    open(&mut b, Open::Note);
    write(&mut b, "a note");
    // With the order for comments too.
    act(&mut b, Act::Open(Open::Thread));
    assert_eq!(text(&b), "a note");
    write(&mut b, "another");
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    assert_eq!((h.comments[&(0, 0)].as_str(), h.threads.len()), ("another", 0));
}
#[test]
fn dates() {
    assert_eq!(when("2026-02-01T09:30:12.00"), "01/02/2026 09:30");
    assert_eq!((when(""), when("ñ")), (String::new(), String::new()));
}
