use super::super::common::{self, Op as C};
use super::super::file::After;
use super::super::password::Op;
use super::super::tests::Bench;
use super::*;
use crate::encrypted::Protection;
use crate::recovery::Store;
use encryption::office;

macro_rules! file {
    ($n:literal) => {
        include_bytes!(concat!("../../../../encryption/tests/fixtures/modify/", $n))
    };
}
/// Written by LibreOffice with the password to modify «clave».
const FILES: [(&str, &[u8]); 7] = [
    ("a.docx", file!("password.docx")),
    ("a.xlsx", file!("password.xlsx")),
    ("a.pptx", file!("password.pptx")),
    ("a.odt", file!("password.odt")),
    ("a.ods", file!("password.ods")),
    ("a.odp", file!("password.odp")),
    ("a.odg", file!("password.odg")),
];

fn folder(n: &str) -> testdir::TempDir {
    let d = testdir::TempDir::new(&format!("modify-{n}"));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn said(b: &[u8]) -> Modify {
    encryption::modify::read(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap())
}
fn with(b: &[u8], m: &Modify) -> Vec<u8> {
    encryption::modify::apply(b.to_vec(), m, None).unwrap().0
}
fn pass(s: &str) -> Password {
    Password::take(&mut s.to_string())
}
fn type_in(b: &mut Bench, s: &str) {
    b.paint();
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
fn press(b: &mut Bench, k: Key) {
    b.app.key(k, Mods::default(), None);
    settle(b);
}
/// Until a password being checked has its answer.
fn settle(b: &mut Bench) {
    while b.app.tabs.iter().any(|t| t.modify.checking.is_some()) {
        b.wait_event();
    }
    b.paint();
}
fn open(b: &mut Bench, p: &Path) {
    b.app.open(p.to_path_buf());
    b.wait();
}
fn tab(b: &Bench) -> &Tab {
    &b.app.tabs[b.app.current]
}
fn note(b: &Bench) -> &str {
    tab(b).note.as_deref().unwrap_or("")
}
/// Changes something, whatever the document is.
fn change(b: &mut Bench) {
    if tab(b).editor.is_none() && !matches!(tab(b).view, View::Sheet(_)) {
        b.app.can_edit();
    }
    match b.app.view() {
        Some(View::Word(_)) => {
            if let Some(View::Word(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
                v.to_start();
            }
            b.app.edit_word(|e, _| {
                let s = e.start();
                e.write((s, s), "Más ", &[])
            });
        }
        Some(View::Sheet(_)) => {
            type_in(b, "9");
            press(b, Key::Enter);
        }
        _ => {
            b.app.with_slides(|v, _| {
                let n = v.current;
                v.editor.as_mut().ok_or("no")?.duplicate(n).map(|_| ())
            });
        }
    }
}

#[test]
fn opens_locked_and_unlocks_with_the_password() {
    let d = folder("unlock");
    for (n, bytes) in FILES {
        let p = d.join(n);
        std::fs::write(&p, bytes).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert!(b.app.dialog.is_some() && tab(&b).modify.locked, "{n}");
        // Without it: read-only, and it says so.
        press(&mut b, Key::Esc);
        assert!(b.app.dialog.is_none());
        assert!(b.app.title().contains("(solo lectura)"));
        change(&mut b);
        assert!(!tab(&b).is_modified() && tab(&b).editor.is_none(), "{n}");
        assert_eq!(note(&b), LOCKED, "{n}");
        for a in [Action::Bold, Action::Undo, Action::Cut, Action::Backspace, Action::All, Action::HAlign(1), Action::Table(2, 2), Action::NewSheet] {
            b.app.make(a);
        }
        for k in [Key::Delete, Key::Enter, Key::Tab, Key::Char('x')] {
            b.app.key(k, Mods::default(), Some("x"));
        }
        b.app.key(Key::Char('m'), Mods { ctrl: true, ..Default::default() }, None);
        assert!(!tab(&b).is_modified(), "{n}");
        b.app.make(Action::Save);
        assert!(std::fs::read(&p).unwrap() == bytes, "{n}");
        // From the menu, a wrong one and then the right one.
        assert!(b.app.password_menu().iter().any(|o| o.order == Some(Action::Password(Op::AskUnlock))));
        b.app.make(Action::Password(Op::AskUnlock));
        type_in(&mut b, "Clave");
        press(&mut b, Key::Enter);
        assert_eq!(b.app.dialog.as_ref().and_then(|d| d.note.clone()).as_deref(), Some(WRONG_TEXT), "{n}");
        type_in(&mut b, "clave");
        press(&mut b, Key::Enter);
        assert!(b.app.dialog.is_none() && !tab(&b).modify.locked && !b.app.title().contains("(solo"), "{n}");
        change(&mut b);
        assert!(tab(&b).is_modified(), "{n}: {}", note(&b));
        b.app.make(Action::Save);
        assert!(!tab(&b).is_modified(), "{n}: {}", note(&b));
        // Saved with what it had, and nothing asks again.
        assert_eq!(said(&std::fs::read(&p).unwrap()), said(bytes), "{n}");
        b.app.reload();
        b.wait();
        assert!(b.app.dialog.is_none() && !tab(&b).modify.locked, "{n}");
    }
}

#[test]
fn a_locked_document_is_copied_without_the_lock() {
    let d = folder("copy");
    for (n, bytes) in FILES {
        let p = d.join(n);
        std::fs::write(&p, bytes).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        press(&mut b, Key::Esc);
        let id = tab(&b).id;
        // Not over itself, whatever the path looks like.
        b.app.save_to(id, d.join(".").join(n));
        assert_eq!(note(&b), SAME_FILE);
        assert!(std::fs::read(&p).unwrap() == bytes, "{n}");
        let q = d.join(format!("copia-{n}"));
        b.app.save_to(id, q.clone());
        assert_eq!(said(&std::fs::read(&q).unwrap()), Modify::default(), "{n}: {}", note(&b));
        assert_eq!(tab(&b).path, q);
        assert!(!tab(&b).modify.locked, "{n}");
        change(&mut b);
        assert!(tab(&b).is_modified(), "{n}: {}", note(&b));
        assert!(std::fs::read(&p).unwrap() == bytes, "{n}");
    }
    // A copy as text leaves the document as it was: locked, and without an editor.
    let p = d.join("a.docx");
    let mut b = Bench::new();
    open(&mut b, &p);
    press(&mut b, Key::Esc);
    let txt = d.join("a.txt");
    b.app.save_to(tab(&b).id, txt.clone());
    assert!(txt.exists() && tab(&b).modify.locked);
    change(&mut b);
    assert!(!tab(&b).is_modified());
}

#[test]
fn recommended_read_only_is_a_question() {
    let d = folder("recommended");
    let m = Modify { recommended: true, verifier: None };
    for (n, bytes) in FILES {
        let p = d.join(n);
        std::fs::write(&p, with(bytes, &m)).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert!(b.app.prompt.is_some() && tab(&b).modify.locked, "{n}");
        press(&mut b, Key::Enter);
        assert!(b.app.prompt.is_none() && tab(&b).modify.locked, "{n}");
        b.app.make(Action::Password(Op::AskUnlock));
        b.app.reply(Action::Password(Op::Unlock));
        change(&mut b);
        b.app.make(Action::Save);
        assert_eq!(said(&std::fs::read(&p).unwrap()), m, "{n}: {}", note(&b));
        // And taken away.
        assert!(b.app.password_menu().iter().any(|o| o.order == Some(Action::Password(Op::Unrestrict))));
        b.app.make(Action::Password(Op::Unrestrict));
        assert_eq!(said(&std::fs::read(&p).unwrap()), Modify::default(), "{n}: {}", note(&b));
        assert!(b.app.password_menu().iter().all(|o| o.order != Some(Action::Password(Op::Unrestrict))));
    }
}

#[test]
fn an_unknown_method_only_reads() {
    let d = folder("unknown");
    let mut q = ooxml::Package::from_bytes(file!("password.docx").to_vec()).unwrap();
    let s = String::from_utf8(q.part("word/settings.xml").unwrap()).unwrap();
    q.set("word/settings.xml", s.replace("cryptAlgorithmSid=\"14\"", "cryptAlgorithmSid=\"99\"").into_bytes());
    let p = d.join("a.docx");
    std::fs::write(&p, q.write().unwrap()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &p);
    assert!(b.app.dialog.is_none() && b.app.prompt.is_none());
    assert_eq!(note(&b), LOCKED_UNKNOWN);
    b.app.make(Action::Password(Op::AskUnlock));
    assert!(b.app.dialog.is_none() && tab(&b).modify.locked);
}

/// Fills in the dialog of «Guardar con contraseña…».
fn set(b: &mut Bench, to: &Path, open: &str, modify: &str, recommend: bool) {
    let id = tab(b).id;
    b.app.handle_event(Event::SaveFor(id, SavePurpose::SetPassword, Some(to.to_path_buf())));
    for s in [open, open, modify, modify] {
        type_in(b, s);
        press(b, Key::Tab);
    }
    if recommend {
        press(b, Key::Char(' '));
    }
    press(b, Key::Enter);
}

#[test]
fn set_changed_and_kept() {
    let d = folder("set");
    for ext in ["docx", "xlsx", "odt", "ods", "pptx", "odp"] {
        let mut b = Bench::new();
        match ext {
            "docx" | "odt" => b.app.new_document(),
            "pptx" | "odp" => b.app.new_presentation(),
            _ => b.app.new_workbook(),
        }
        let p = d.join(format!("a.{ext}"));
        // Nothing typed and nothing chosen is not an answer.
        set(&mut b, &p, "", "", false);
        assert!(b.app.dialog.is_some() && !p.exists());
        press(&mut b, Key::Esc);
        set(&mut b, &p, "", "cambios", true);
        assert!(b.app.dialog.is_none(), "{ext}: {:?}", b.app.dialog.as_ref().map(|d| d.note.clone()));
        let m = said(&std::fs::read(&p).unwrap());
        assert!(m.recommended && m.verifier.as_ref().unwrap().check("cambios"), "{ext}: {}", note(&b));
        assert!(!tab(&b).modify.locked && !tab(&b).modify.info.verifier.as_ref().unwrap().check("x"));
        // With one to open too: blank leaves the other as it was.
        set(&mut b, &p, "abrir", "", false);
        let f = std::fs::read(&p).unwrap();
        let plain = if ext.starts_with("od") { encryption::odf::decrypt(&f, "abrir").unwrap().bytes } else { office::decrypt(&f, "abrir").unwrap() };
        assert_eq!(said(&plain), m, "{ext}: {}", note(&b));
        b.app.close(0);
        // Read again: first one password, then the other.
        open(&mut b, &p);
        type_in(&mut b, "abrir");
        press(&mut b, Key::Enter);
        b.wait();
        assert!(tab(&b).modify.locked && b.app.dialog.is_some(), "{ext}");
        type_in(&mut b, "cambios");
        press(&mut b, Key::Enter);
        assert!(!tab(&b).modify.locked, "{ext}");
    }
}

#[test]
fn from_one_format_to_another() {
    let d = folder("formats");
    for (from, to) in [("a.ods", "b.xlsx"), ("a.xlsx", "b.ods"), ("a.odt", "b.docx"), ("a.pptx", "b.odp"), ("a.odp", "b.pptx")] {
        let p = d.join(from);
        std::fs::write(&p, FILES.iter().find(|f| f.0 == from).unwrap().1).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        type_in(&mut b, "clave");
        press(&mut b, Key::Enter);
        let q = d.join(to);
        b.app.save_to(tab(&b).id, q.clone());
        let v = said(&std::fs::read(&q).unwrap()).verifier.expect(to);
        assert!(v.check("clave") && !v.check("x"), "{to}");
        std::fs::remove_file(&q).unwrap();
    }
    // An old workbook, whose password is not known, and a copy of it.
    let p = d.join("a.xls");
    std::fs::write(&p, file!("password.xls")).unwrap();
    let mut b = Bench::new();
    open(&mut b, &p);
    assert!(tab(&b).modify.locked && b.app.dialog.is_some());
    press(&mut b, Key::Esc);
    let q = d.join("c.xlsx");
    b.app.save_to(tab(&b).id, q.clone());
    assert_eq!(said(&std::fs::read(&q).unwrap()), Modify::default());
}

#[test]
fn a_locked_presentation_is_shown() {
    let d = folder("show");
    let p = d.join("a.pptx");
    std::fs::write(&p, file!("password.pptx")).unwrap();
    let mut b = Bench::new();
    open(&mut b, &p);
    press(&mut b, Key::Esc);
    b.app.make(Action::Present);
    assert!(b.app.show.is_some());
    b.app.end_show();
    b.paint();
    assert!(b.app.slides().unwrap().editor.is_none());
    change(&mut b);
    assert!(!tab(&b).is_modified());
}

#[test]
fn changed_on_disk() {
    let d = folder("disk");
    let p = d.join("a.docx");
    std::fs::write(&p, file!("password.docx")).unwrap();
    let mut b = Bench::new();
    open(&mut b, &p);
    type_in(&mut b, "clave");
    press(&mut b, Key::Enter);
    let mut again = |m: &Modify| {
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&p, with(file!("password.docx"), m)).unwrap();
        b.app.check();
        b.wait();
        settle(&mut b);
        tab(&b).modify.locked
    };
    // The same password with another hash: still open. Another password: locked.
    assert!(!again(&Modify { recommended: false, verifier: Some(Verifier::new("clave", false).unwrap()) }));
    assert!(again(&Modify { recommended: false, verifier: Some(Verifier::new("otra", false).unwrap()) }));
    assert!(!again(&Modify::default()));
}

/// The file says how many rounds a password takes: they never hold the interface.
#[test]
fn passwords_are_checked_in_another_thread() {
    let d = folder("thread");
    let p = d.join("a.docx");
    let mut q = ooxml::Package::from_bytes(file!("password.docx").to_vec()).unwrap();
    let x = String::from_utf8(q.part("word/settings.xml").unwrap()).unwrap();
    let slow = x.replace("cryptSpinCount=\"1000\"", "cryptSpinCount=\"10000000\"");
    assert_ne!(x, slow);
    q.set("word/settings.xml", slow.into_bytes());
    std::fs::write(&p, q.write().unwrap()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &p);
    let dialog = |b: &Bench| b.app.dialog.as_ref().and_then(|d| d.note.clone());
    type_in(&mut b, "clave");
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(dialog(&b).as_deref() == Some(CHECKING) && tab(&b).modify.locked);
    // Once is enough, and what is typed meanwhile stays.
    let n = tab(&b).modify.checking;
    type_in(&mut b, "x");
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(n.is_some() && tab(&b).modify.checking == n && b.app.dialog.as_ref().unwrap().text(FIELD) == "x");
    // Cancelled: the answer, whatever it is, changes nothing.
    b.app.key(Key::Esc, Mods::default(), None);
    let id = tab(&b).id;
    b.app.handle_event(Event::ModifyChecked(id, n.unwrap(), Some(pass("clave"))));
    assert!(tab(&b).modify.locked && b.app.dialog.is_none());
    // Nor does one for a tab that is gone.
    b.app.close(0);
    b.app.handle_event(Event::ModifyChecked(id, n.unwrap(), Some(pass("clave"))));
}

/// Written over by another program: asked first, and the answers do what was being done.
#[test]
fn removing_the_lock_asks_if_the_file_changed() {
    let d = folder("stamp");
    for (n, bytes) in [("a.docx", FILES[0].1), ("a.ods", FILES[4].1)] {
        let p = d.join(n);
        std::fs::write(&p, bytes).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        type_in(&mut b, "clave");
        press(&mut b, Key::Enter);
        change(&mut b);
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&p, b"otro").unwrap();
        let unrestrict = Action::Password(Op::Unrestrict);
        b.app.make(unrestrict);
        assert!(b.app.prompt.is_some() && std::fs::read(&p).unwrap() == b"otro", "{n}");
        b.app.reply(Action::Cancelled);
        assert!(tab(&b).modify.info.verifier.is_some() && tab(&b).is_modified(), "{n}");
        // In another file.
        b.app.make(unrestrict);
        let elsewhere = b.app.prompt.as_ref().unwrap().buttons[0].1;
        let Some(WindowCommand::SaveAs { id, purpose, .. }) = b.app.reply(elsewhere) else { panic!("{n}") };
        let q = d.join(format!("otro-{n}"));
        b.app.handle_event(purpose.answer(id, Some(q.clone())));
        assert_eq!(said(&std::fs::read(&q).unwrap()), Modify::default(), "{n}: {}", note(&b));
        assert!(tab(&b).path == q && !tab(&b).modify.info.any() && std::fs::read(&p).unwrap() == b"otro", "{n}");
        // Over it.
        set(&mut b, &q, "", "nueva", false);
        assert!(tab(&b).modify.info.any());
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&q, b"otro").unwrap();
        b.app.make(unrestrict);
        let over = b.app.prompt.as_ref().unwrap().buttons[1].1;
        b.app.reply(over);
        assert_eq!(said(&std::fs::read(&q).unwrap()), Modify::default(), "{n}: {}", note(&b));
        assert!(!tab(&b).modify.info.any(), "{n}");
    }
}

#[test]
fn a_tab_behind_is_asked_about_when_edited() {
    let mut b = Bench::new();
    b.app.new_document();
    let d = folder("behind");
    let p = d.join("a.docx");
    std::fs::write(&p, file!("password.docx")).unwrap();
    b.app.open(p);
    b.app.choose(0);
    b.wait();
    assert!(b.app.dialog.is_none() && b.app.tabs[1].modify.locked);
    b.app.choose(1);
    b.app.can_edit();
    assert!(b.app.dialog.is_some());
}

#[test]
fn templates_and_properties() {
    let mut b = Bench::new();
    b.open("a.docx", file!("password.docx"));
    press(&mut b, Key::Esc);
    // The properties can be seen, not changed.
    b.app.open_properties();
    type_in(&mut b, "Otro");
    press(&mut b, Key::Enter);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    assert!(!tab(&b).is_modified());
    let (t, _) = crate::templates::to_template(file!("password.docx").to_vec(), "docx").unwrap();
    assert_eq!(said(&t), Modify::default());
}

#[test]
fn excel_default_password_opens_without_asking() {
    let d = folder("default");
    let p = d.join("a.xlsx");
    let plain = with(file!("password.xlsx"), &Modify::default());
    std::fs::write(&p, office::encrypt(&plain, encryption::legacy::DEFAULT_PASSWORD).unwrap()).unwrap();
    let mut b = Bench::new();
    open(&mut b, &p);
    assert!(b.app.dialog.is_none() && matches!(b.app.view(), Some(View::Sheet(_))) && tab(&b).password.is_none());
    change(&mut b);
    assert!(tab(&b).is_modified(), "{}", note(&b));
}

/// PowerPoint encrypts a .ppt with a password to modify, with one everybody knows.
#[test]
fn an_old_presentation_asks_for_the_password_to_modify() {
    use encryption::legacy::{writer, DEFAULT_PASSWORD_SLIDES};
    let ppt = writer::ppt_to_modify(include_bytes!("../../../../binary/tests/fixtures/mixed.ppt"), "clave").unwrap();
    let d = folder("ppt");
    for (n, bytes) in [("a.ppt", ppt.clone()), ("b.ppt", writer::protect(&ppt, writer::Scheme::Api(128), DEFAULT_PASSWORD_SLIDES).unwrap())] {
        let p = d.join(n);
        std::fs::write(&p, bytes).unwrap();
        let mut b = Bench::new();
        open(&mut b, &p);
        assert!(b.app.is_presentation() && tab(&b).modify.locked && b.app.dialog.is_some() && tab(&b).password.is_none(), "{n}: {}", note(&b));
        type_in(&mut b, "otra");
        press(&mut b, Key::Enter);
        assert!(tab(&b).modify.locked, "{n}");
        type_in(&mut b, "clave");
        press(&mut b, Key::Enter);
        assert!(!tab(&b).modify.locked, "{n}");
    }
}

fn wait_disk(b: &mut Bench) {
    b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(std::time::Duration::from_secs(20));
}
fn tick(b: &mut Bench) {
    b.app.common.recovery.activity = None;
    b.app.handle_event(Event::Recover);
    wait_disk(b);
}

/// Recovery copies of a protected document: nothing in the clear, and back with its password.
#[test]
fn recovery_copies_are_encrypted() {
    let d = folder("recovery");
    let store = d.join("copies");
    let secret = "Texto muy secreto";
    for ext in ["docx", "odt"] {
        let p = d.join(format!("a.{ext}"));
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::with_pid(store.clone(), 4_000_000, 1));
        b.app.new_document();
        set(&mut b, &p, "abrir", "cambios", false);
        b.app.edit_word(|e, s| e.write(s, secret, &[]));
        tick(&mut b);
        let copy = store.join(format!("4000000-{}.docx", tab(&b).id));
        let f = std::fs::read(&copy).unwrap();
        assert!(office::is_encrypted_package(&f), "{ext}");
        let plain = office::decrypt(&f, "abrir").unwrap();
        assert!(said(&plain).verifier.unwrap().check("cambios"), "{ext}");
        // Neither password in what goes with it, and no other file.
        let info = std::fs::read_to_string(copy.with_extension("info")).unwrap();
        assert!(!info.contains("abrir") && !info.contains("cambios"), "{info}");
        assert_eq!(std::fs::read_dir(&store).unwrap().count(), 3);
        // The next copy uses the same key.
        let k = tab(&b).password.clone().unwrap();
        assert!(k.is_ready(false));
        // The session ends badly: another one offers the copy.
        std::mem::forget(std::mem::take(&mut b.app.common.recovery.storage));
        crate::encrypted::forget(&p);
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::with_pid(store.clone(), 4_000_001, 1));
        b.app.answer_recovery(C::RecoverAll);
        assert!(b.app.dialog.is_some() && b.app.tabs.is_empty(), "{ext}");
        type_in(&mut b, "mala");
        press(&mut b, Key::Enter);
        assert_eq!(b.app.dialog.as_ref().and_then(|d| d.note.clone()).as_deref(), Some(WRONG_TEXT));
        // Cancelled, it is offered again.
        press(&mut b, Key::Esc);
        assert!(matches!(&b.app.common.dialog, Some(common::Dialog::Recover(v)) if v.len() == 1));
        b.app.answer_recovery(C::Recover(0));
        type_in(&mut b, "abrir");
        press(&mut b, Key::Enter);
        assert!(b.app.common.dialog.is_none() && b.app.dialog.is_none());
        let t = tab(&b);
        assert!(t.is_modified() && t.path == p && t.password.is_some() && !t.modify.locked, "{ext}");
        b.app.make(Action::Save);
        let f = std::fs::read(&p).unwrap();
        let plain = if ext == "odt" { encryption::odf::decrypt(&f, "abrir").unwrap().bytes } else { office::decrypt(&f, "abrir").unwrap() };
        assert!(said(&plain).verifier.unwrap().check("cambios"), "{ext}: {}", note(&b));
        let part = if ext == "odt" { "content.xml" } else { "word/document.xml" };
        assert!(String::from_utf8(ooxml::Package::from_bytes(plain).unwrap().part(part).unwrap()).unwrap().contains(secret));
        wait_disk(&mut b);
        assert!(!copy.exists());
        b.app.close(0);
    }
}

/// A copy of a locked document, or one whose lock was removed, is still edited in the package of
/// the original: its recovery copy must not bring the lock back.
#[test]
fn recovery_copies_do_not_bring_the_lock_back() {
    let d = folder("recovery-lock");
    let store = d.join("copies");
    for (n, bytes) in FILES {
        for unlocked in [false, true] {
            let (p, q) = (d.join(n), d.join(format!("copia-{n}")));
            let _ = std::fs::remove_file(&q);
            std::fs::write(&p, bytes).unwrap();
            let mut b = Bench::new();
            b.app.start_recovery_with(Store::with_pid(store.clone(), 4_000_000, 1));
            open(&mut b, &p);
            if unlocked {
                type_in(&mut b, "clave");
                press(&mut b, Key::Enter);
                b.app.make(Action::Password(Op::Unrestrict));
            } else {
                press(&mut b, Key::Esc);
                b.app.save_to(tab(&b).id, q.clone());
            }
            let own = if unlocked { &p } else { &q };
            assert_eq!(said(&std::fs::read(own).unwrap()), Modify::default(), "{n}: {}", note(&b));
            change(&mut b);
            tick(&mut b);
            let copy = std::fs::read_dir(&store).unwrap().map(|f| f.unwrap().path()).find(|f| f.extension().is_some_and(|e| e != "info") && f.file_name().unwrap().to_string_lossy().starts_with("4000000-")).expect(n);
            assert_eq!(said(&std::fs::read(&copy).unwrap()), Modify::default(), "{n} {unlocked}");
            std::mem::forget(std::mem::take(&mut b.app.common.recovery.storage));
            let mut b = Bench::new();
            b.app.start_recovery_with(Store::with_pid(store.clone(), 4_000_001, 1));
            b.app.answer_recovery(C::RecoverAll);
            assert!(tab(&b).is_modified() && !tab(&b).modify.info.any() && !tab(&b).modify.locked, "{n}");
            b.app.make(Action::Save);
            assert!(!tab(&b).is_modified(), "{n}: {}", note(&b));
            assert_eq!(said(&std::fs::read(own).unwrap()), Modify::default(), "{n} {unlocked}");
            wait_disk(&mut b);
            b.app.close(0);
        }
    }
}

#[test]
fn several_protected_copies_in_a_row() {
    let d = folder("several");
    let store = d.join("copies");
    let mut a = Store::with_pid(store.clone(), 4_000_000, 1);
    let docx = with(file!("password.docx"), &Modify::default());
    let info = |t: &str, protected| crate::recovery::Info { path: PathBuf::new(), title: t.into(), ext: "docx".into(), date: 5, stamp: None, protected };
    a.save(1, info("uno", None), docx.clone());
    a.save(2, info("dos", Some(false)), office::encrypt(&docx, "dos").unwrap());
    a.save(3, info("tres", Some(false)), office::encrypt(&docx, "tres").unwrap());
    a.wait(std::time::Duration::from_secs(20));
    let mut b = Bench::new();
    b.app.start_recovery_with(Store::with_pid(store, 4_000_001, 1));
    b.app.answer_recovery(C::RecoverAll);
    assert_eq!(b.app.tabs.len(), 1);
    for n in ["dos", "tres"] {
        while b.app.dialog.is_none() {
            b.wait_event();
        }
        type_in(&mut b, n);
        press(&mut b, Key::Enter);
    }
    assert_eq!(b.app.tabs.len(), 3);
    assert!(b.app.dialog.is_none() && b.app.common.dialog.is_none());
    assert_eq!(b.app.tabs.iter().filter(|t| t.password.is_some()).count(), 2);
    b.app.request_close(0);
    b.app.make(Action::DontSave(After::Close));
}

#[test]
fn copies_are_not_made_when_they_cannot_be_encrypted() {
    // Text is not a package: nothing is written rather than something in the clear.
    let k = Protection::new(pass("x"), false);
    assert!(crate::encrypted::seal(Some(&k), State::default().for_copy()(b"a;b".to_vec())).is_err());
}

/// Automatic saving of a protected document: the key is worked out in another thread first.
#[test]
fn saves_itself_encrypted() {
    let d = folder("autosave");
    let p = d.join("a.docx");
    let mut b = Bench::new();
    b.app.start_recovery_with(Store::with_pid(d.join("copies"), 4_000_000, 1));
    b.app.common.recovery.autosave = Some(true);
    b.app.new_document();
    set(&mut b, &p, "abrir", "", true);
    b.app.close(0);
    open(&mut b, &p);
    type_in(&mut b, "abrir");
    press(&mut b, Key::Enter);
    b.wait();
    b.app.reply(Action::Password(Op::Unlock));
    change(&mut b);
    assert!(tab(&b).is_modified(), "{}", note(&b));
    let before = std::fs::read(&p).unwrap();
    tick(&mut b);
    assert!(tab(&b).is_modified() && std::fs::read(&p).unwrap() == before);
    while !tab(&b).password.as_ref().unwrap().is_ready(false) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    tick(&mut b);
    assert!(!tab(&b).is_modified(), "{}", note(&b));
    let f = office::decrypt(&std::fs::read(&p).unwrap(), "abrir").unwrap();
    assert!(said(&f).recommended);
}
