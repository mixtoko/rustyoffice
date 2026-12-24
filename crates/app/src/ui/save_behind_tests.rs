use super::super::tests::Bench;
use super::*;
use crate::recovery::Store;
use std::time::Duration;

const KINDS: [&str; 6] = ["docx", "odt", "xlsx", "ods", "pptx", "odp"];

/// A document of each kind, big enough to be saved behind.
fn big(ext: &str) -> Vec<u8> {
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
    assert!(b.app.save_behind(true));
    b.app.finish_saving();
    assert!(b.app.prompt.is_none() && b.app.tabs[0].is_modified());
    mode(false);
    b.action(Action::Save);
    b.app.finish_saving();
    assert!(!b.app.tabs[0].is_modified() && std::fs::read(&p).unwrap() != before);
    // Somebody else writes it at the last moment: theirs stays.
    change(&mut b, 2);
    b.app.tabs[0].stamp = None;
    assert!(b.app.save_behind(true));
    let theirs = std::fs::read(&p).unwrap();
    b.app.finish_saving();
    assert!(b.app.tabs[0].is_modified() && std::fs::read(&p).unwrap() == theirs);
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
        std::fs::write(&c, b.app.tabs[0].later(For::Copy).unwrap()().unwrap()).unwrap();
        let tick = |b: &mut Bench| {
            b.app.common.recovery.activity = None;
            b.app.recovery_tick();
        };
        tick(&mut b);
        change(&mut b, 2);
        go.send(()).unwrap();
        store.borrow_mut().wait(Duration::from_secs(60));
        let copy = t.join("copies").join(format!("{}-{}.{ext}", std::process::id(), b.app.tabs[0].id));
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
