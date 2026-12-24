//! Links to other workbooks: nothing is read until it is asked for, and what does not come.
use super::dialog::{Act, Open};
use super::tests::Bench;
use super::*;

fn csv(dir: &testdir::TempDir, name: &str, t: &str) {
    std::fs::write(dir.join(name), t).unwrap();
}
fn saved(b: &mut Bench, p: PathBuf) {
    let id = b.app.tabs[b.app.current].id;
    b.app.save_to(id, p);
}
fn see(b: &mut Bench, f: u32, c: u32) -> String {
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.workbook.sheets[0], f, c)
}
fn write(b: &mut Bench, f: u32, t: &str) {
    b.app.sheet_view().unwrap().go_to_cell(f, 0);
    b.write(t);
    b.key(Key::Enter, false);
}
fn done(b: &mut Bench) {
    b.wait_for(|e| matches!(e, Event::Books((_, _, None))));
    b.paint();
}
fn act(b: &mut Bench, a: Act) -> Option<WindowCommand> {
    let r = b.app.make(Action::Dialog(a));
    b.paint();
    r
}
fn note(b: &Bench) -> String {
    b.app.tabs[b.app.current].note.clone().unwrap_or_default()
}

#[test]
fn only_when_asked() {
    let dir = testdir::TempDir::new("books-ui");
    csv(&dir, "otro.csv", "5,x\n6,y\n");
    let mut b = Bench::new();
    b.action(Action::New);
    saved(&mut b, dir.join("uno.xlsx"));
    // Typed by hand: it is read then.
    write(&mut b, 0, "=[otro.csv]otro!A1*2");
    done(&mut b);
    assert_eq!(see(&mut b, 0, 0), "10");
    saved(&mut b, dir.join("uno.xlsx"));
    saved(&mut b, dir.join("uno.ods"));
    csv(&dir, "otro.csv", "50,x\n6,y\n");
    for f in ["uno.xlsx", "uno.ods"] {
        let mut b = Bench::new();
        b.app.open(dir.join(f));
        b.wait();
        // Opening shows what was kept, and says so.
        assert_eq!(see(&mut b, 0, 0), "10", "{f}");
        assert!(b.app.tabs[0].warnings.iter().any(|a| a.contains("lee otros libros")), "{f}");
        // Editing something else does not read it either.
        write(&mut b, 5, "=A1+1");
        assert!(see(&mut b, 5, 0) == "11" && !b.app.tabs[0].is_loading);
        act(&mut b, Act::Open(Open::Books));
        assert!(b.app.dialog.is_some());
        assert!(act(&mut b, Act::Button(2)).is_none());
        done(&mut b);
        assert_eq!((see(&mut b, 0, 0), see(&mut b, 5, 0)), ("100".into(), "101".into()), "{f}");
        // Another source, asked for once.
        csv(&dir, "nuevo.csv", "7\n");
        let Some(WindowCommand::Files(id, what @ FilesFor::Link)) = act(&mut b, Act::Button(4)) else { panic!("asks for a file") };
        assert!(act(&mut b, Act::Choose(1, 0)).is_none());
        b.app.handle_event(Event::Files(id, what, vec![dir.join("nuevo.csv")]));
        done(&mut b);
        // Its sheet has another name.
        assert_eq!(see(&mut b, 0, 0), "#¡REF!");
        assert!(note(&b).contains("nuevo.csv"), "{}", note(&b));
        b.key(Key::Esc, false);
        b.key(Key::Char('z'), true);
        assert_eq!(see(&mut b, 0, 0), "100");
        act(&mut b, Act::Open(Open::Books));
        act(&mut b, Act::Button(5));
        b.key(Key::Esc, false);
        let v = b.app.sheet_view().unwrap();
        assert!(v.workbook.books.is_empty() && v.workbook.sheets[0].formula(0, 0).is_none());
    }
}
#[test]
fn what_is_not_read() {
    let dir = testdir::TempDir::new("books-ui-no");
    csv(&dir, "uno.csv", "1\n");
    std::fs::write(dir.join("p.xlsx"), b"#!/bin/sh\n").unwrap();
    std::fs::write(dir.join("t.txt"), b"1").unwrap();
    std::fs::create_dir(dir.join("d.xlsx")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/dev/zero", dir.join("z.xlsx")).unwrap();
    let mut b = Bench::new();
    b.action(Action::New);
    saved(&mut b, dir.join("l.xlsx"));
    for (i, n) in ["p.xlsx", "t.txt", "d.xlsx", "z.xlsx", "falta.xlsx"].iter().enumerate() {
        write(&mut b, i as u32, &format!("=[{n}]H!A1"));
        done(&mut b);
        assert!(note(&b).contains(n), "{n}: {}", note(&b));
        assert_eq!(see(&mut b, i as u32, 0), format!("='[{n}]H'!A1"));
    }
    // Neither can one of the network be written.
    write(&mut b, 8, "='//srv/x/[a.xlsx]H'!A1");
    assert!(note(&b).contains("red"), "{}", note(&b));
}
/// Written before this one has a folder: once saved, accepting the same formula again reads it.
#[test]
fn accepted_again_once_saved() {
    let dir = testdir::TempDir::new("books-ui-again");
    csv(&dir, "otro.csv", "5\n");
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, 0, "=[otro.csv]otro!A1*2");
    done(&mut b);
    assert_ne!(see(&mut b, 0, 0), "10");
    saved(&mut b, dir.join("uno.xlsx"));
    b.app.sheet_view().unwrap().go_to_cell(0, 0);
    b.key(Key::F2, false);
    b.key(Key::Enter, false);
    done(&mut b);
    assert_eq!(see(&mut b, 0, 0), "10");
}
#[test]
fn saved_elsewhere() {
    let dir = testdir::TempDir::new("books-ui-place");
    std::fs::create_dir(dir.join("dentro")).unwrap();
    csv(&dir, "otro.csv", "5\n");
    let mut b = Bench::new();
    b.action(Action::New);
    saved(&mut b, dir.join("uno.xlsx"));
    write(&mut b, 0, "=[otro.csv]otro!A1");
    done(&mut b);
    // A save that fails leaves the link as it was.
    saved(&mut b, dir.join("no/existe/uno.xlsx"));
    assert_eq!(b.app.sheet_view().unwrap().workbook.books.path_text(0), "otro.csv");
    saved(&mut b, dir.join("dentro/uno.xlsx"));
    let mut b = Bench::new();
    b.app.open(dir.join("dentro/uno.xlsx"));
    b.wait();
    csv(&dir, "otro.csv", "6\n");
    act(&mut b, Act::Open(Open::Books));
    act(&mut b, Act::Button(3));
    done(&mut b);
    assert_eq!(see(&mut b, 0, 0), "6");
}
/// A copy in another folder, or a save that fails, and then the file itself: its link still
/// starts from its folder, inside too.
#[test]
fn a_copy_does_not_move_the_link() {
    let dir = testdir::TempDir::new("books-ui-copy");
    std::fs::create_dir(dir.join("dentro")).unwrap();
    csv(&dir, "otro.csv", "5\n");
    let inside = |p: PathBuf, part: &str| String::from_utf8(ooxml::Package::from_bytes(std::fs::read(p).unwrap()).unwrap().part(part).unwrap()).unwrap();
    for (ext, part) in [("xlsx", "xl/externalLinks/_rels/externalLink1.xml.rels"), ("ods", "content.xml")] {
        let own = dir.join(format!("uno.{ext}"));
        let mut b = Bench::new();
        b.action(Action::New);
        saved(&mut b, own.clone());
        write(&mut b, 0, "=[otro.csv]otro!A1");
        done(&mut b);
        saved(&mut b, own.clone());
        let mut b = Bench::new();
        b.app.open(own.clone());
        b.wait();
        let relative = |s: &str| !s.contains("file://") || !s.contains("books-ui-copy");
        let first = inside(own.clone(), part);
        assert!(relative(&first), "{first}");
        write(&mut b, 3, "1");
        let copy = dir.join(format!("dentro/copia.{ext}"));
        b.app.shared.files.copying = true;
        saved(&mut b, copy.clone());
        b.app.shared.files.copying = false;
        assert!(!relative(&inside(copy, part)), "{ext}");
        write(&mut b, 4, "2");
        saved(&mut b, own.clone());
        let s = inside(own.clone(), part);
        assert!(relative(&s) && s.contains("otro.csv"), "{ext}: {s}");
        write(&mut b, 5, "3");
        saved(&mut b, dir.join(format!("no/existe/uno.{ext}")));
        saved(&mut b, own.clone());
        let s = inside(own.clone(), part);
        assert!(relative(&s) && s.contains("otro.csv"), "{ext}: {s}");
        assert_eq!(see(&mut b, 0, 0), "5");
    }
}
/// All of them at once are undone at once.
#[test]
fn all_at_once() {
    let dir = testdir::TempDir::new("books-ui-all");
    let mut b = Bench::new();
    b.action(Action::New);
    saved(&mut b, dir.join("uno.xlsx"));
    for (i, n) in ["a", "b", "c"].iter().enumerate() {
        csv(&dir, &format!("{n}.csv"), "5\n");
        write(&mut b, i as u32, &format!("=[{n}.csv]{n}!A1"));
        done(&mut b);
    }
    for n in ["a", "b"] {
        csv(&dir, &format!("{n}.csv"), "6\n");
    }
    std::fs::remove_file(dir.join("c.csv")).unwrap();
    act(&mut b, Act::Open(Open::Books));
    act(&mut b, Act::Button(3));
    done(&mut b);
    b.key(Key::Esc, false);
    let all = |b: &mut Bench| (0..3).map(|f| see(b, f, 0)).collect::<Vec<_>>().join("/");
    assert_eq!(all(&mut b), "6/6/5");
    assert!(note(&b).contains("c.csv"), "{}", note(&b));
    b.key(Key::Char('z'), true);
    assert_eq!(all(&mut b), "5/5/5");
}

/// It opened at A1: what was typed first replaced what was there.
#[test]
fn a_workbook_opens_where_it_was_left() {
    let dir = testdir::TempDir::new("sheet-cursor");
    for f in ["a.xlsx", "a.ods"] {
        let mut b = Bench::new();
        b.action(Action::New);
        write(&mut b, 0, "uno");
        write(&mut b, 1, "dos");
        b.action(Action::NewSheet);
        saved(&mut b, dir.join(f));
        // Moving is not a change to save.
        b.app.sheet_view().unwrap().go_to_cell(1, 0);
        assert!(!b.app.tabs[0].is_modified());
        let mut b = Bench::new();
        b.app.open(dir.join(f));
        b.wait();
        assert_eq!(b.app.sheet_view().unwrap().idx, 1);
        b.app.sheet_view().unwrap().go_to_sheet(0);
        b.write("tres");
        b.key(Key::Enter, false);
        assert_eq!([0, 1, 2].map(|k| see(&mut b, k, 0)), ["uno", "dos", "tres"], "{f}");
    }
}
