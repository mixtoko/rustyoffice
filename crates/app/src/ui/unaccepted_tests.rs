use super::super::tests::Bench;
use super::*;
use crate::recovery::Store;
use std::time::Duration;

/// A window whose recovery copies are those of another process, that is no longer there.
fn window(d: &Path) -> Bench {
    let mut b = Bench::new();
    b.app.start_recovery_with(Store::with_pid(d.into(), 4_000_000, 1));
    b
}
fn copied(b: &mut Bench) {
    b.paint();
    b.app.common.recovery.activity = None;
    b.app.handle_event(Event::Recover);
    b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
}
fn write(b: &mut Bench, s: &str) {
    b.paint();
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
/// What a session after that one shows, once everything is recovered.
fn after(d: &Path) -> (Bench, Option<String>) {
    let mut b = Bench::new();
    b.app.start_recovery_with(Store::new(d.into()));
    if b.app.common.dialog.is_some() {
        b.app.common_op(common::Op::RecoverAll);
    }
    b.wait();
    b.paint();
    let t = b.app.dialog.as_ref().map(|x| x.fields.get(&TEXT).map_or(String::new(), |c| c.text.clone()));
    (b, t)
}

#[test]
fn a_comment_that_was_not_accepted_is_recovered() {
    let t = testdir::TempDir::new("unaccepted-word");
    let d = t.join("copies");
    let mut b = window(&d);
    b.app.new_document();
    write(&mut b, "hola");
    b.action(Action::Writer(writer::Extra::Comment));
    write(&mut b, "Esto no");
    b.app.key(Key::Enter, Mods { shift: true, ..Default::default() }, None);
    write(&mut b, "se pierde");
    copied(&mut b);
    let (mut c, text) = after(&d);
    assert_eq!(text.as_deref(), Some("Esto no\nse pierde"));
    // It is not in the document, nor is its part in what is saved.
    let p = t.join("a.docx");
    c.app.save_to(c.app.tabs[0].id, p.clone());
    let mut q = ooxml::Package::open(&p).unwrap();
    assert!(!q.exists(PART) && !q.exists("word/comments.xml"));
    assert!(String::from_utf8(q.part("word/document.xml").unwrap()).unwrap().contains("hola"));
}

#[test]
fn a_note_of_a_cell_is_recovered_and_goes_once_accepted() {
    let t = testdir::TempDir::new("unaccepted-note");
    let d = t.join("copies");
    let mut b = window(&d);
    b.app.new_workbook();
    b.paint();
    b.action(Action::Dialog(dialog::Act::Open(dialog::Open::Note)));
    // With nothing written there is nothing to copy.
    copied(&mut b);
    assert!(std::fs::read_dir(&d).is_err());
    write(&mut b, "Preguntar a Marta");
    copied(&mut b);
    let kept = |d: &Path| {
        let p = std::fs::read_dir(d).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "xlsx")).unwrap();
        take(std::fs::read(p).unwrap()).1
    };
    assert_eq!(kept(&d).as_deref(), Some("Preguntar a Marta"));
    b.app.key(Key::Enter, Mods { ctrl: true, ..Default::default() }, None);
    assert!(b.app.dialog.is_none());
    copied(&mut b);
    assert_eq!(kept(&d), None, "it is in the workbook now");
}

#[test]
fn cancelled_it_leaves_no_copy() {
    let t = testdir::TempDir::new("unaccepted-cancelled");
    let d = t.join("copies");
    let mut b = window(&d);
    b.app.new_workbook();
    b.paint();
    b.action(Action::Dialog(dialog::Act::Open(dialog::Open::Note)));
    write(&mut b, "algo");
    copied(&mut b);
    b.app.key(Key::Esc, Mods::default(), None);
    copied(&mut b);
    assert!(after(&d).0.app.tabs.is_empty());
}

#[test]
fn a_password_is_never_in_a_copy() {
    let t = testdir::TempDir::new("unaccepted-password");
    let d = t.join("copies");
    let mut b = window(&d);
    b.app.new_document();
    write(&mut b, "hola");
    let id = b.app.tabs[0].id;
    b.app.ask_new_password(id, &d.join("a.docx"));
    assert!(b.app.dialog.is_some());
    write(&mut b, "una contraseña muy larga, de más de treinta letras");
    assert_eq!(b.app.unaccepted(b.app.tabs[0].id), None);
    b.app.paste("otra contraseña muy larga, de más de treinta letras");
    assert_eq!(b.app.unaccepted(b.app.tabs[0].id), None);
}

#[test]
fn what_is_kept_has_an_end() {
    let long = "ñ".repeat(MOST);
    let t = join(Some("uno".into()), &long);
    assert!(t.len() <= MOST && t.starts_with("uno\n\nñ"));
    let b = ooxml::Package::new(&[("a.xml", "<a/>")]).write().unwrap();
    let with = put(b.clone(), &t);
    let (back, text) = take(with);
    assert_eq!(text, Some(t));
    assert!(!ooxml::Package::from_bytes(back).unwrap().exists(PART));
    // What is not a package is left alone.
    assert_eq!(put(b"a;b".to_vec(), "x"), b"a;b");
    assert_eq!(take(b"PK broken".to_vec()), (b"PK broken".to_vec(), None));
}

#[test]
fn closing_asks_about_what_is_being_written() {
    let start = |s: &str| {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.paint();
        b.action(Action::Dialog(dialog::Act::Open(dialog::Open::Note)));
        write(&mut b, s);
        b
    };
    let mut b = start("Preguntar a Marta");
    assert_eq!(b.app.start_closing(), None);
    assert!(b.app.prompt.take().is_some());
    // Cancelled, all goes on as it was, and it asks again.
    assert!(b.app.dialog.is_some());
    b.app.request_close(0);
    assert!(b.app.prompt.take().is_some() && b.app.tabs.len() == 1);
    assert_eq!(b.app.start_closing(), None);
    assert_eq!(b.app.reply(Action::Windows(windows::Win::Drop(file::After::Window))), Some(WindowCommand::CloseWindow));
    b.app.request_close(0);
    b.app.reply(Action::Windows(windows::Win::Drop(file::After::Close)));
    assert!(b.app.tabs.is_empty());
    // With nothing written it does not ask.
    assert_eq!(start("").app.start_closing(), Some(WindowCommand::CloseWindow));
}
