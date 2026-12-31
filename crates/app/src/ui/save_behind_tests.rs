use super::super::tests::Bench;
use super::*;
use crate::recovery::Store;
use std::time::Duration;

const KINDS: [&str; 7] = ["docx", "odt", "xlsx", "ods", "csv", "pptx", "odp"];

/// A document of each kind, big enough to be saved behind.
fn big(ext: &str) -> Vec<u8> {
    if ext == "csv" {
        return (0..6000).map(|i| format!("{i};\"a; b\";{}\r\n", i * 2)).collect::<String>().into_bytes();
    }
    let ooxml = match ext {
        "docx" | "odt" => {
            let mut e = document::edit::Editor::blank();
            let s = (e.start(), e.start());
            e.write(s, &"some words of a paragraph\n".repeat(2600), &[]).unwrap();
            e.bytes().unwrap()
        }
        "xlsx" | "ods" => {
            let b = crate::formats::blank(odf::Kind::Sheet).unwrap();
            let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
            let mut e = ::spreadsheet::edit::Editor::new(b, false).unwrap();
            e.write(&mut l, 0, (0..6000).map(|i| (i / 6, i % 6 + 1, if i % 6 == 5 { format!("=B{}*2", i / 6 + 1) } else { i.to_string() })).collect()).unwrap();
            e.bytes(&l).unwrap()
        }
        _ => {
            let mut e = presentation::edit::Editor::new(crate::formats::blank(odf::Kind::Presentation).unwrap()).unwrap();
            if e.num() == 0 {
                e.new_slide(None, 0).unwrap();
            }
            for _ in 0..41 {
                e.duplicate(0).unwrap();
            }
            e.bytes().unwrap()
        }
    };
    let name = format!("a.{ext}");
    crate::formats::for_saving(Path::new(&name), Path::new(""), ooxml).unwrap().0
}
/// The program with a file open, and with copies as in its window.
fn opened(name: &str, ext: &str) -> (testdir::TempDir, PathBuf, Bench) {
    let t = testdir::TempDir::new(name);
    let p = t.join(&format!("a.{ext}"));
    std::fs::write(&p, big(ext)).unwrap();
    let mut b = Bench::new();
    b.app.start_recovery_with(Store::new(t.join("copies")));
    b.app.common.recovery.autosave = Some(false);
    b.app.open(p.clone());
    b.wait();
    b.paint();
    (t, p, b)
}
/// Changes something small, without orders that would wait for what is being saved.
fn change(b: &mut Bench, k: usize) {
    match b.app.tabs[0].view {
        View::Word(_) => _ = b.app.key(Key::Char('x'), Mods::default(), Some("x")),
        View::Sheet(_) => {
            let p = &mut b.app.tabs[0];
            if p.editor.is_none() {
                assert!(b.app.load_editing());
            }
            let p = &mut b.app.tabs[0];
            let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { unreachable!() };
            e.write(&mut v.workbook, 0, vec![(k as u32, 0, format!("change {k}"))]).unwrap();
        }
        _ => {
            b.app.prepare_slides().unwrap();
            b.app.slides().unwrap().editor.as_mut().unwrap().duplicate(0).unwrap();
        }
    }
    b.paint();
}
/// What a file says, without the numbers that each program gives to its parts.
fn said(p: &Path) -> String {
    if p.extension().is_some_and(|e| e == "csv") {
        return std::fs::read_to_string(p).unwrap();
    }
    let b = crate::formats::read(p).unwrap().0;
    match odf::kind(&std::fs::read(p).unwrap()).map_or(p.extension().unwrap().to_string_lossy().into_owned(), |k| format!("{k:?}")).as_str() {
        "docx" | "Text" => {
            let e = document::edit::Editor::new(b).unwrap();
            let mut v = vec![];
            e.doc.sections.iter().for_each(|s| document::paragraphs(&s.blocks, &mut |p| v.push(p.text())));
            v.join("\n")
        }
        "xlsx" | "Sheet" => {
            let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
            (0..1000).map(|f| l.sheets[0].cell(f, 0).map(|c| l.raw(&l.sheets[0], c).to_string()).unwrap_or_default()).collect::<Vec<_>>().join("\n")
        }
        _ => presentation::edit::Editor::new(b).unwrap().num().to_string(),
    }
}
fn saving(b: &Bench) -> bool {
    b.app.tabs[0].saving.is_some()
}

/// What is typed while the file is being written is not in it and is still to be saved; and the file
/// is the one that saving here makes.
#[test]
fn what_changes_meanwhile_is_not_lost() {
    for ext in KINDS {
        let (_t, p, mut b) = opened("behind", ext);
        let (_u, q, mut c) = opened("here", ext);
        for b in [&mut b, &mut c] {
            change(b, 1);
            assert!(b.app.tabs[0].is_modified(), "{ext}");
        }
        b.action(Action::Save);
        assert!(saving(&b) && b.app.tabs[0].is_modified(), "{ext}");
        c.app.write_to(q.clone());
        change(&mut b, 2);
        b.wait_for(|e| matches!(e, Event::Saved));
        b.paint();
        assert!(!saving(&b) && b.app.tabs[0].is_modified(), "{ext}: {:?}", b.app.tabs[0].note);
        assert!(!c.app.tabs[0].is_modified());
        assert!(std::fs::read(&p).unwrap() == std::fs::read(&q).unwrap(), "{ext}: another file");
        // Undoing what came after leaves what is in the file.
        b.action(Action::Undo);
        assert!(!b.app.tabs[0].is_modified(), "{ext}");
        b.action(Action::Redo);
        change(&mut c, 2);
        b.action(Action::Save);
        // Somebody that needs the file waits for it.
        b.app.finish_saving();
        assert!(!saving(&b) && !b.app.tabs[0].is_modified() && b.app.prompt.is_none(), "{ext}");
        c.app.write_to(q.clone());
        assert_eq!(said(&p), said(&q), "{ext}");
        // Nobody else has changed it.
        b.app.check();
        assert!(!b.app.tabs[0].is_loading);
    }
}

/// Closing, or leaving the program, waits for the file.
#[test]
fn closing_while_it_is_written() {
    for (ext, leave) in [("docx", false), ("xlsx", true), ("pptx", false), ("xlsx", false), ("docx", true)] {
        let (_t, p, mut b) = opened("closing", ext);
        let before = said(&p);
        change(&mut b, 1);
        b.action(Action::Save);
        assert!(saving(&b));
        if leave {
            assert!(matches!(b.app.quit(), Some(WindowCommand::Quit)), "{ext}");
        } else {
            b.app.request_close(0);
            assert!(b.app.tabs.is_empty(), "{ext}");
        }
        assert!(b.app.prompt.is_none());
        assert_ne!(said(&p), before, "{ext}");
        // With something else changed meanwhile, it asks.
        let (_t, _, mut b) = opened("asking", ext);
        change(&mut b, 1);
        b.action(Action::Save);
        change(&mut b, 2);
        if leave {
            assert!(b.app.quit().is_none());
        } else {
            b.app.request_close(0);
        }
        assert!(b.app.tabs.len() == 1 && b.app.prompt.is_some(), "{ext}");
    }
}

/// What cannot be written is still to be saved, and it is told.
#[test]
fn a_file_that_cannot_be_written() {
    let (_t, p, mut b) = opened("cannot", "docx");
    let before = std::fs::read(&p).unwrap();
    let mode = |on| {
        let mut m = std::fs::metadata(&p).unwrap().permissions();
        m.set_readonly(on);
        std::fs::set_permissions(&p, m).unwrap();
    };
    change(&mut b, 1);
    mode(true);
    b.action(Action::Save);
    assert!(saving(&b));
    b.wait_for(|e| matches!(e, Event::Saved));
    assert!(!saving(&b) && b.app.tabs[0].is_modified() && b.app.prompt.is_some());
    assert!(std::fs::read(&p).unwrap() == before);
    // By itself nothing is asked, but it is said.
    b.app.prompt = None;
    assert!(b.app.save_behind(true, b.app.tabs[0].stamp));
    b.app.finish_saving();
    assert!(b.app.prompt.is_none() && b.app.tabs[0].is_modified());
    mode(false);
    b.action(Action::Save);
    b.app.finish_saving();
    assert!(!b.app.tabs[0].is_modified() && std::fs::read(&p).unwrap() != before);
    // Somebody else writes it at the last moment: theirs stays.
    change(&mut b, 2);
    b.app.tabs[0].stamp = None;
    assert!(b.app.save_behind(true, b.app.tabs[0].stamp));
    let theirs = std::fs::read(&p).unwrap();
    b.app.finish_saving();
    assert!(b.app.tabs[0].is_modified() && std::fs::read(&p).unwrap() == theirs);
}

/// «Sobrescribir» what somebody else changed, and «Guardar» what is no longer there: it was asked with
/// the file as it is now, and not as it was read.
#[test]
fn writing_over_what_somebody_changed() {
    for gone in [false, true] {
        let (_t, p, mut b) = opened("over", "docx");
        change(&mut b, 1);
        if gone {
            std::fs::remove_file(&p).unwrap();
        } else {
            std::fs::write(&p, b"somebody else wrote this").unwrap();
        }
        b.app.save(After::Nothing);
        assert!(!saving(&b) && b.app.prompt.take().is_some());
        b.app.overwrite();
        assert!(saving(&b));
        b.app.finish_saving();
        assert!(b.app.prompt.is_none() && !b.app.tabs[0].is_modified(), "{gone}: {:?}", b.app.tabs[0].note);
        assert!(said(&p).contains('x') && b.app.tabs[0].stamp == stamp(&p));
        // But not over what is written after it was asked.
        change(&mut b, 2);
        assert!(b.app.save(After::Nothing).is_none() && saving(&b));
        b.app.finish_saving();
        assert!(!b.app.tabs[0].is_modified());
    }
}

/// When the file cannot be saved by itself there is a copy at once, with the last that was typed.
#[test]
fn a_copy_of_what_does_not_save_itself() {
    let (t, p, mut b) = opened("itself", "docx");
    let store = b.app.common.recovery.storage.clone().unwrap();
    b.app.common.recovery.autosave = Some(true);
    let copy = t.join("copies").join(format!("{}-{}.docx", b.app.common.recovery.storage.as_ref().unwrap().borrow().key, b.app.tabs[0].id));
    let mode = |on| {
        let mut m = std::fs::metadata(&p).unwrap().permissions();
        m.set_readonly(on);
        std::fs::set_permissions(&p, m).unwrap();
    };
    mode(true);
    for k in 1..3 {
        change(&mut b, k);
        b.app.common.recovery.activity = None;
        b.app.recovery_tick();
        assert!(saving(&b));
        // Also what is typed while it fails.
        change(&mut b, k);
        b.wait_for(|e| matches!(e, Event::Saved));
        store.borrow_mut().wait(Duration::from_secs(60));
        assert!(!saving(&b) && b.app.tabs[0].is_modified() && copy.exists(), "{k}");
        assert!(said(&copy).starts_with(&"x".repeat(2 * k)), "{k}");
        // It is not tried in a loop.
        b.app.recovery_tick();
        assert!(!saving(&b));
    }
    mode(false);
}

/// Somebody else writes the file when it has just been written from here, before the window knows.
#[test]
fn somebody_writes_right_after() {
    let (_t, p, mut b) = opened("after", "docx");
    change(&mut b, 1);
    b.app.save(After::Nothing);
    // Written, but not told yet.
    while !matches!(b.rx.recv_timeout(Duration::from_secs(60)).unwrap(), Event::Saved) {}
    let ours = b.app.tabs[0].stamp;
    std::fs::write(&p, b"somebody else wrote this").unwrap();
    b.app.receive_saved();
    assert!(!saving(&b) && b.app.tabs[0].stamp != ours && b.app.tabs[0].stamp != stamp(&p));
    change(&mut b, 2);
    b.app.save(After::Nothing);
    assert!(!saving(&b) && b.app.prompt.is_some(), "it has to ask");
    assert!(std::fs::read(&p).unwrap() == b"somebody else wrote this");
}

/// The system ends the program: what is being written gets to the disk, and what does not leaves a copy.
#[test]
fn the_program_ends_while_it_is_written() {
    for fails in [false, true] {
        let (t, p, mut b) = opened("ends", "docx");
        let before = said(&p);
        change(&mut b, 1);
        if fails {
            b.app.tabs[0].stamp = None;
        }
        assert!(b.app.save_behind(true, b.app.tabs[0].stamp));
        let id = b.app.tabs[0].id;
        crate::window::end([&mut b.app].into_iter(), false);
        let copy = t.join("copies").join(format!("{}-{}.docx", b.app.common.recovery.storage.as_ref().unwrap().borrow().key, id));
        assert_eq!((said(&p) != before, copy.exists()), (!fails, fails));
        if fails {
            assert!(said(&copy).starts_with('x'));
        }
    }
}

/// Saving twice in a row, typing in between, with the first one already in the disk and the window not
/// told of it: that is not another program.
#[test]
fn twice_in_a_row() {
    for ext in ["docx", "xlsx", "csv", "pptx"] {
        let (_t, p, mut b) = opened("twice", ext);
        let mut c = opened("once", ext);
        change(&mut b, 1);
        b.app.save(After::Nothing);
        change(&mut b, 2);
        while !matches!(b.rx.recv_timeout(Duration::from_secs(60)).unwrap(), Event::Saved) {}
        assert!(saving(&b));
        b.app.save(After::Nothing);
        assert!(b.app.prompt.is_none() && saving(&b), "{ext}: {:?}", b.app.prompt.as_ref().map(|p| p.text.clone()));
        b.app.finish_saving();
        assert!(b.app.prompt.is_none() && !b.app.tabs[0].is_modified(), "{ext}");
        change(&mut c.2, 1);
        change(&mut c.2, 2);
        c.2.app.write_to(c.1.clone());
        assert_eq!(said(&p), said(&c.1), "{ext}");
    }
}

/// The password is taken away in the answer of a dialog, while the file is being saved with it.
#[test]
fn without_password_while_it_is_written() {
    let (_t, p, mut b) = opened("unprotected", "docx");
    let key = crate::encrypted::Protection::new(Password::take(&mut "secret".to_string()), false);
    crate::encrypted::remember(&p, key.clone());
    b.app.tabs[0].password = Some(key);
    change(&mut b, 1);
    assert!(b.app.save_behind(true, b.app.tabs[0].stamp));
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::SaveFor(id, SavePurpose::RemovePassword, Some(p.clone())));
    b.app.finish_saving();
    assert!(b.app.tabs[0].password.is_none() && !crate::encrypted::is_known(&p), "{:?}", b.app.tabs[0].note);
    assert!(std::fs::read(&p).unwrap().starts_with(b"PK"));
}

/// A recovery copy has the document as it was when it was taken, whatever is done while it is made,
/// and there is none of what is already in the file.
#[test]
fn copies_of_one_moment() {
    for ext in ["docx", "xlsx", "pptx"] {
        let (t, p, mut b) = opened("moment", ext);
        let store = b.app.common.recovery.storage.clone().unwrap();
        let (go, wait) = channel::<()>();
        // The thread of the copies is busy: the copy is made after what changes next.
        store.borrow_mut().hold(wait);
        change(&mut b, 1);
        let c = t.join(&format!("one.{ext}"));
        std::fs::write(&c, b.app.tabs[0].later(None).unwrap()().unwrap().0).unwrap();
        let tick = |b: &mut Bench| {
            b.app.common.recovery.activity = None;
            b.app.recovery_tick();
        };
        tick(&mut b);
        change(&mut b, 2);
        go.send(()).unwrap();
        store.borrow_mut().wait(Duration::from_secs(60));
        let copy = t.join("copies").join(format!("{}-{}.{ext}", b.app.common.recovery.storage.as_ref().unwrap().borrow().key, b.app.tabs[0].id));
        assert!(std::fs::read(&copy).unwrap() == std::fs::read(&c).unwrap(), "{ext}");
        // While the file is written there is no copy to make, and then the last one goes.
        b.action(Action::Save);
        assert!(saving(&b));
        tick(&mut b);
        assert!(b.app.common.recovery.last.is_some() && saving(&b));
        b.app.finish_saving();
        store.borrow_mut().wait(Duration::from_secs(60));
        assert!(!copy.exists() && !b.app.tabs[0].is_modified() && p.exists(), "{ext}");
    }
}

/// Begins a change of the workbook in another thread, that goes on when it is told to.
fn begin_apart(b: &mut Bench, row: u32, breaks: bool) -> std::sync::mpsc::Sender<()> {
    let (go, wait) = channel::<()>();
    let went = b.app.edit_apart(
        1 << 20,
        move |e, l| {
            let r = e.write(l, 0, vec![(row, 0, "apart".into())]);
            let _ = wait.recv();
            assert!(!breaks, "on purpose");
            r
        },
        |_, _| {},
    );
    assert_eq!(went, super::super::apart::Went::Apart);
    go
}
fn end_apart(b: &mut Bench, go: std::sync::mpsc::Sender<()>) {
    drop(go);
    b.wait_for(|e| matches!(e, Event::Apart(_)));
    b.paint();
    assert!(!b.app.is_loading() && b.app.dialog.is_none());
}
/// While a change is made in another thread nothing is written, whoever asks for it, and nothing counts as saved.
#[test]
fn nothing_is_saved_in_the_middle_of_a_change() {
    for ext in ["xlsx", "ods", "csv"] {
        let (t, p, mut b) = opened("apart", ext);
        let store = b.app.common.recovery.storage.clone().unwrap();
        change(&mut b, 1);
        let (first, id) = (std::fs::read(&p).unwrap(), b.app.tabs[0].id);
        let go = begin_apart(&mut b, 2, false);
        let other = t.join(&format!("other.{ext}"));
        b.action(Action::Save);
        b.app.write_to(p.clone());
        b.app.write_to(other.clone());
        b.app.save_to(id, other.clone());
        for autosave in [true, false] {
            b.app.common.recovery.autosave = Some(autosave);
            b.app.common.recovery.activity = None;
            b.app.recovery_tick();
        }
        assert!(b.app.is_loading() && !saving(&b) && b.app.tabs[0].is_modified(), "{ext}");
        assert!(std::fs::read(&p).unwrap() == first && !other.exists() && !store.borrow().has(id), "{ext}");
        end_apart(&mut b, go);
        assert!(b.app.tabs[0].is_modified(), "{ext}: {:?}", b.app.tabs[0].note);
        // Now it is, with everything.
        b.app.common.recovery.activity = None;
        b.app.recovery_tick();
        assert!(store.borrow().has(id), "{ext}");
        b.app.write_to(p.clone());
        assert!(!b.app.tabs[0].is_modified(), "{ext}: {:?}", b.app.tabs[0].note);
        let s = said(&p);
        assert!(s.contains("change 1") && s.contains("apart"), "{ext}");
    }
}
/// The file that was being written when the change began has what there was then, and is told when it ends.
#[test]
fn a_change_after_the_saving_began() {
    for (ext, breaks, cancelled) in [("xlsx", false, false), ("csv", false, false), ("xlsx", false, true), ("ods", true, false)] {
        let (_t, p, mut b) = opened("apart-late", ext);
        change(&mut b, 1);
        b.action(Action::Save);
        assert!(saving(&b), "{ext}");
        let go = begin_apart(&mut b, 2, breaks);
        b.wait_for(|e| matches!(e, Event::Saved));
        assert!(b.app.is_loading() && b.app.tabs[0].is_modified(), "{ext}");
        if cancelled {
            b.key(Key::Esc, false);
        }
        end_apart(&mut b, go);
        b.app.receive_saved();
        assert!(!saving(&b), "{ext}");
        let s = said(&p);
        assert!(s.contains("change 1") && !s.contains("apart"), "{ext}");
        // Only what came after is still to be saved.
        assert_eq!(b.app.tabs[0].is_modified(), !breaks && !cancelled, "{ext} {breaks} {cancelled}: {:?}", b.app.tabs[0].note);
    }
}
/// If the thread breaks, the workbook is the one there was: it is said, and it goes on being edited and saved.
#[test]
fn a_change_that_breaks_leaves_the_workbook() {
    let (_t, p, mut b) = opened("apart-broken", "xlsx");
    change(&mut b, 1);
    let go = begin_apart(&mut b, 2, true);
    end_apart(&mut b, go);
    assert!(b.app.tabs[0].note.as_ref().unwrap().contains("deshacer") && b.app.tabs[0].is_modified());
    assert!(b.app.can_edit() && b.app.tabs[0].editor.as_ref().unwrap().can() == (false, false));
    change(&mut b, 5);
    b.app.write_to(p.clone());
    assert!(!b.app.tabs[0].is_modified());
    let s = said(&p);
    assert!(s.contains("change 1") && s.contains("change 5") && !s.contains("apart"));
}
/// If the file did not say the same as the workbook, all the results are written before giving up; if that is not
/// enough nothing is saved, and the copy to be recovered has what is seen.
#[test]
fn a_file_that_does_not_say_the_same() {
    use ::spreadsheet::edit::Editor;
    let shown = |b: Vec<u8>, c: u32| {
        let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        l.visible(&l.sheets[0], 0, c)
    };
    for behind in [false, true] {
        let (t, p, mut b) = opened("not-the-same", "xlsx");
        let save = |b: &mut Bench| if behind { b.action(Action::Save); b.app.finish_saving() } else { _ = b.app.write_to(p.clone()) };
        // The result of G1 is the one of G2, and only what is seen knows it.
        change(&mut b, 1);
        b.app.edit(|_, v| { Editor::spoil(&mut v.workbook, 0, (1, 6), (0, 6)); Ok(()) });
        save(&mut b);
        assert!(!b.app.tabs[0].is_modified(), "{behind}: {:?}", b.app.tabs[0].note);
        assert_eq!(shown(std::fs::read(&p).unwrap(), 6), "12", "{behind}");
        // B1 is not even a formula.
        change(&mut b, 2);
        b.app.edit(|_, v| { Editor::spoil(&mut v.workbook, 0, (1, 1), (0, 1)); Ok(()) });
        let was = std::fs::read(&p).unwrap();
        save(&mut b);
        assert!(b.app.tabs[0].is_modified() && b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("comprobación")), "{behind}: {:?}", b.app.tabs[0].note);
        assert!(std::fs::read(&p).unwrap() == was, "{behind}");
        // The copy waits for whoever reads that.
        b.app.reply(Action::Cancelled);
        b.app.tabs[0].note = None;
        b.app.common.recovery.activity = None;
        b.app.recovery_tick();
        b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(20));
        b.paint();
        let copy = std::fs::read_dir(t.join("copies")).unwrap().flatten().find(|e| e.path().extension().is_some_and(|x| x == "xlsx")).expect("a copy").path();
        assert_eq!(shown(std::fs::read(copy).unwrap(), 1), "6", "{behind}");
        assert_eq!(b.app.tabs[0].note, None, "{behind}");
    }
}

/// Whoever cannot save because of something in the document is told where it is and what can be done, has a copy to
/// be recovered already, and can save another one that has all the rest.
#[test]
fn what_cannot_be_saved_can_be_copied() {
    let anyway = Action::Shared(super::super::shared::Cmd::File(super::super::shared::files::Op::CopyAnyway));
    for ext in KINDS.into_iter().filter(|e| *e != "csv") {
        for behind in [false, true] {
            let what = format!("{ext} {behind}");
            let (t, p, mut b) = opened("refused", ext);
            change(&mut b, 1);
            let place = match &mut b.app.tabs[0].view {
                View::Word(v) => {
                    v.editor_mut().unwrap().spoil("nothing like it");
                    "«nothing like it "
                }
                View::Slides(v) => {
                    v.editor.as_mut().unwrap().spoil(1);
                    "la diapositiva 2;"
                }
                _ => {
                    b.app.edit(|_, v| { ::spreadsheet::edit::Editor::spoil(&mut v.workbook, 0, (1, 1), (0, 1)); Ok(()) });
                    "la celda B1 de «"
                }
            };
            let was = std::fs::read(&p).unwrap();
            if behind {
                b.action(Action::Save);
                b.app.finish_saving();
            } else {
                b.app.write_to(p.clone());
            }
            assert!(std::fs::read(&p).unwrap() == was && b.app.tabs[0].is_modified(), "{what}");
            let q = b.app.prompt.as_ref().expect("it is told");
            assert_eq!(q.buttons.iter().map(|x| x.1).collect::<Vec<_>>(), [anyway, Action::SaveAs, Action::Cancelled], "{what}: {}", q.detail);
            assert!(q.detail.contains(place) && q.detail.contains("sigue abierto") && q.detail.contains(".\nLo que"), "{what}: {}", q.detail);
            // The copy may take longer than whoever reads that waits for it.
            b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(60));
            let end = if ext.starts_with('o') { ["docx", "xlsx", "pptx"][["odt", "ods", "odp"].iter().position(|x| *x == ext).unwrap()] } else { ext };
            let copy = std::fs::read_dir(t.join("copies")).unwrap().flatten().map(|e| e.path()).find(|e| e.extension().is_some_and(|x| x == end)).expect("a copy");
            let all = |s: &str| match end {
                "docx" => s.contains("x") && s.matches("some words").count() > 2500,
                "xlsx" => s.contains("change 1"),
                _ => s == "43",
            };
            assert!(all(&said(&copy)), "{what}");
            // And one where it is wanted.
            let id = b.app.tabs[0].id;
            let Some(WindowCommand::SaveAs { purpose, .. }) = b.app.reply(anyway) else { panic!("{what}") };
            let other = t.join(&format!("b.{ext}"));
            b.app.handle_event(purpose.answer(id, Some(other.clone())));
            b.app.finish_saving();
            assert!(b.app.prompt.is_none() && all(&said(&other)), "{what}: {:?}", b.app.tabs[0].note);
            assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("falló la comprobación")), "{what}: {:?}", b.app.tabs[0].note);
            // The document is still to be saved, and the next copy is one that is checked.
            assert!(b.app.tabs[0].is_modified() && b.app.tabs[0].path == p, "{what}");
            b.app.handle_event(SavePurpose::Copy.answer(id, Some(t.join(&format!("c.{ext}")))));
            assert!(!t.join(&format!("c.{ext}")).exists(), "{what}");
            assert_eq!(b.app.prompt.as_ref().map(|q| q.buttons.len()), Some(1), "{what}");
        }
    }
}
/// What only a format does not take says that others do; with a disk that fails there is nothing to change.
#[test]
fn what_can_be_done_depends_on_what_failed() {
    let (_t, p, mut b) = opened("why", "odt");
    change(&mut b, 1);
    let mut told = |e: &str| {
        b.app.is_not_written(0, &p, e, false);
        let q = b.app.prompt.take().unwrap();
        (q.detail, q.buttons.iter().map(|x| x.1).collect::<Vec<_>>())
    };
    for e in ["La conversión a ODT perdería texto en «uno»: no se ha guardado.", "La conversión a ODT perdería texto: no se ha guardado.", "El ODT escrito no se puede releer: roto"] {
        let (detail, buttons) = told(e);
        assert!(detail.contains("DOCX"), "{detail}");
        assert_eq!(buttons, [Action::SaveAs, Action::Cancelled]);
    }
    assert_eq!(told("no queda espacio"), ("No queda espacio".into(), vec![Action::SaveAs, Action::Save, Action::Cancelled]));
}
