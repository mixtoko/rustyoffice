//! The list of tracked changes, from the interface.
use super::super::tests::Bench;
use super::changes_ui::ChangeOp;
use super::tools_tests::{bench, texts, vw};
use super::*;

fn run(b: &mut Bench, c: ChangeOp) {
    b.app.writer_layout_cmd(Am::Changes(c));
    b.paint();
}
/// Writes at the start of the paragraph number `p`, as somebody else.
fn write(b: &mut Bench, author: &str, p: usize, s: &str) {
    let mut at = vw(b).editor().unwrap().start();
    for _ in 0..p {
        at.p = vw(b).editor().unwrap().neighbor(at.p, 1).unwrap();
    }
    vw(b).with_editor_mut(|e| (e.author, e.doc.track_changes) = (author.into(), true));
    b.app.edit_word(|e, _| e.write((at, at), s, &[]));
    b.paint();
}

#[test]
fn list_follows_the_text_and_decides() {
    let mut b = bench("uno\rdos\rtres");
    for _ in 0..2 {
        b.app.edit_word(|e, s| e.split(s));
    }
    write(&mut b, "Ana", 0, "A ");
    assert!(b.app.change_list_option().order == Some(Action::WriterLayout(Am::Changes(ChangeOp::Toggle))));
    run(&mut b, ChangeOp::Toggle);
    assert_eq!(b.app.change_texts(), ["Ana:Insertado:A"]);
    write(&mut b, "Luis", 2, "L");
    write(&mut b, "Ana", 1, "B");
    assert_eq!(b.app.change_texts(), ["Ana:Insertado:A", "Ana:Insertado:B", "Luis:Insertado:L"]);
    // A paragraph cut in two and joined again: the ones after it stay.
    let before = b.app.change_texts();
    let s = vw(&mut b).editor().unwrap().start();
    vw(&mut b).with_editor_mut(|e| e.doc.track_changes = false);
    b.app.edit_word(|e, _| e.split((s, s)));
    b.paint();
    assert_eq!(b.app.change_texts(), before);
    b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, Some("z"));
    b.paint();
    assert_eq!(b.app.change_texts(), before);
    // By author; then only what is seen is decided on.
    run(&mut b, ChangeOp::Author(2));
    assert_eq!(b.app.change_texts(), ["Luis:Insertado:L"]);
    run(&mut b, ChangeOp::Decide(false));
    assert_eq!(b.app.change_texts(), ["Ana:Insertado:A", "Ana:Insertado:B"]);
    run(&mut b, ChangeOp::Kind(2));
    assert!(b.app.change_texts().is_empty());
    run(&mut b, ChangeOp::Kind(0));
    run(&mut b, ChangeOp::Mark(1));
    run(&mut b, ChangeOp::Decide(true));
    assert_eq!(b.app.change_texts(), ["Ana:Insertado:A"]);
    run(&mut b, ChangeOp::GoTo(0));
    assert_eq!(vw(&mut b).copy(), "A ");
    run(&mut b, ChangeOp::One(0, false));
    assert!(b.app.change_texts().is_empty());
    assert_eq!(texts(&mut b).concat().matches(['A', 'B', 'L']).collect::<String>(), "B");
    // The other panel of that side takes its place.
    b.app.writer_layout_cmd(Am::Styles);
    b.paint();
    assert!(b.app.writer_layout.changes.is_none());
}
