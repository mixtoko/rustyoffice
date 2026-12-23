//! What is not saved yet, when things go wrong: a disk that is full or gone, a file that somebody else changes, several
//! tabs and copies of the program. Nothing is closed nor written over without a word.
use super::tests::Bench;
use super::*;
use crate::recovery::Store;
use crate::ui::file::After;
use std::time::Duration;

fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    if matches!(b.app.view(), Some(View::Sheet(_))) {
        b.app.key(Key::Enter, Mods::default(), None);
    }
    b.paint();
}
/// A tab with changes over a file of its own.
fn opened(b: &mut Bench, p: &Path, s: &str) -> u64 {
    b.app.open(p.into());
    b.wait();
    write(b, s);
    let t = &b.app.tabs[b.app.current];
    assert!(t.path == p && t.is_modified(), "{:?}", t.note);
    t.id
}
fn made(p: &Path, new: fn(&mut App)) {
    let mut b = Bench::new();
    new(&mut b.app);
    b.wait();
    write(&mut b, "antes");
    b.app.save_to(b.app.tabs[0].id, p.into());
    assert!(p.exists(), "{:?}", b.app.tabs[0].note);
}
fn read_only(p: &Path, on: bool) {
    let mut m = std::fs::metadata(p).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    m.set_readonly(on);
    std::fs::set_permissions(p, m).unwrap();
}
fn text(p: &Path) -> String {
    let mut q = ooxml::Package::open(p).unwrap();
    String::from_utf8(q.part("word/document.xml").unwrap()).unwrap()
}

/// Closing the window saves tab after tab: one that cannot be written stops it, and nothing closes.
#[test]
fn a_tab_that_cannot_be_saved_stops_the_closing() {
    let d = testdir::TempDir::new("closing-stops");
    let (one, two) = (d.join("one.docx"), d.join("two.docx"));
    made(&one, App::new_document);
    made(&two, App::new_document);
    let mut b = Bench::new();
    opened(&mut b, &one, "uno");
    opened(&mut b, &two, "dos");
    read_only(&one, true);
    assert_eq!(b.app.start_closing(), None);
    assert_eq!(b.app.reply(Action::SaveThen(After::Window)), None);
    assert!(b.app.prompt.as_ref().unwrap().text.contains("No se ha guardado"));
    assert_eq!(b.app.reply(Action::Cancelled), None);
    assert!(b.app.tabs.len() == 2 && b.app.tabs.iter().all(Tab::is_modified));
    // What was being done is forgotten: saving one later closes nothing.
    read_only(&one, false);
    b.app.choose(0);
    assert_eq!(b.app.make(Action::Save), None);
    assert!(b.app.tabs.len() == 2 && !b.app.tabs[0].is_modified() && b.app.tabs[1].is_modified());
    // And closing again saves what is left.
    assert_eq!(b.app.start_closing(), None);
    assert_eq!(b.app.reply(Action::SaveThen(After::Window)), Some(WindowCommand::CloseWindow));
    assert!(text(&one).contains("uno") && text(&two).contains("dos"));
}

/// Closing a new document, saying to save it, and then not choosing a file.
#[test]
fn a_file_that_is_not_chosen_closes_nothing_later() {
    let d = testdir::TempDir::new("closing-chosen");
    let mut b = Bench::new();
    b.app.new_document();
    write(&mut b, "hola");
    let id = b.app.tabs[0].id;
    b.app.request_close(0);
    assert!(matches!(b.app.reply(Action::SaveThen(After::Close)), Some(WindowCommand::SaveAs { .. })));
    b.app.handle_event(Event::Save(id, None));
    assert!(b.app.tabs.len() == 1 && b.app.tabs[0].is_modified());
    assert!(matches!(b.app.make(Action::SaveAs), Some(WindowCommand::SaveAs { .. })));
    b.app.handle_event(Event::Save(id, Some(d.join("a.docx"))));
    assert!(b.app.tabs.len() == 1 && !b.app.tabs[0].is_modified());
}

/// Two copies of the program with the same file.
#[test]
fn the_second_to_save_is_asked() {
    let d = testdir::TempDir::new("closing-two");
    for (name, new) in [("a.docx", App::new_document as fn(&mut App)), ("a.xlsx", App::new_workbook), ("a.odt", App::new_document), ("a.ods", App::new_workbook)] {
        let p = d.join(name);
        made(&p, new);
        let (mut a, mut b) = (Bench::new(), Bench::new());
        opened(&mut a, &p, "mío");
        opened(&mut b, &p, "suyo");
        b.app.make(Action::Save);
        if b.app.prompt.is_some() {
            b.app.reply(Action::Overwrite);
        }
        assert!(!b.app.tabs[0].is_modified(), "{name}: {:?}", b.app.prompt.as_ref().map(|q| &q.text));
        let theirs = std::fs::read(&p).unwrap();
        // Saving, closing and saving all: always asked, and the file as it was.
        a.app.make(Action::Save);
        assert_eq!(a.app.prompt.take().unwrap().text, "Otro programa ha cambiado el archivo", "{name}");
        a.app.request_close(0);
        a.app.reply(Action::SaveThen(After::Close));
        assert_eq!(a.app.prompt.take().unwrap().text, "Otro programa ha cambiado el archivo", "{name}");
        assert!(a.app.tabs.len() == 1 && a.app.tabs[0].is_modified());
        // Nor does it save itself.
        a.app.start_recovery_with(Store::new(d.join("copies")));
        a.app.common.recovery.autosave = Some(true);
        ticked(&mut a);
        assert!(a.app.tabs[0].is_modified() && std::fs::read(&p).unwrap() == theirs, "{name}");
        assert_eq!(copies(&d.join("copies"), name), 1, "{name}");
        crate::window::Screen::finish(&mut a.app, true);
    }
}
fn ticked(b: &mut Bench) {
    b.paint();
    b.app.common.recovery.activity = None;
    b.app.handle_event(Event::Recover);
    b.app.common.recovery.storage.as_ref().unwrap().borrow_mut().wait(Duration::from_secs(5));
}
fn copies(d: &Path, name: &str) -> usize {
    let ext = if name.ends_with("t") || name.ends_with("docx") { "docx" } else { "xlsx" };
    std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.path().extension().is_some_and(|x| x == ext)).count()
}

/// The file is deleted, or its folder, while it is edited: saving puts it back or says that it cannot.
#[test]
fn a_file_deleted_meanwhile_is_saved_again() {
    let d = testdir::TempDir::new("closing-deleted");
    let p = d.join("in").join("a.docx");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    made(&p, App::new_document);
    let mut b = Bench::new();
    opened(&mut b, &p, "uno");
    std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
    b.app.request_close(0);
    b.app.reply(Action::SaveThen(After::Close));
    for _ in 0..3 {
        if b.app.prompt.as_ref().is_some_and(|q| q.buttons.iter().any(|x| x.1 == Action::Overwrite)) {
            b.app.reply(Action::Overwrite);
        }
    }
    assert!(b.app.tabs.len() == 1 && b.app.tabs[0].is_modified() && b.app.prompt.is_some());
    b.app.reply(Action::Cancelled);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    b.app.make(Action::Save);
    if b.app.prompt.is_some() {
        b.app.reply(Action::Overwrite);
    }
    assert!(text(&p).contains("uno"), "{:?}", b.app.tabs[0].note);
}

/// Whoever trusts the copies has to know that there are none.
#[test]
fn a_recovery_copy_that_cannot_be_written_is_told() {
    let d = testdir::TempDir::new("closing-copies");
    let at = d.join("copies");
    // A file where the folder should be.
    std::fs::write(&at, "x").unwrap();
    let mut b = Bench::new();
    b.app.start_recovery_with(Store::new(at.clone()));
    b.app.new_document();
    write(&mut b, "hola");
    ticked(&mut b);
    b.paint();
    assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.starts_with("No se ha podido hacer la copia de recuperación")), "{:?}", b.app.tabs[0].note);
    // Once is enough, and it goes on trying.
    b.app.tabs[0].note = None;
    ticked(&mut b);
    b.paint();
    assert_eq!(b.app.tabs[0].note, None);
    std::fs::remove_file(&at).unwrap();
    ticked(&mut b);
    b.paint();
    assert_eq!(copies(&at, "a.docx"), 1);
}

/// In a disk of its own, of 1 MB, that `FULL_DISK` says:
/// `unshare -rm sh -c 'mount -t tmpfs -o size=1m none DIR && FULL_DISK=DIR cargo test -p app --lib full_disk -- --ignored'`.
#[test]
#[ignore = "needs a small disk of its own"]
fn a_full_disk_loses_nothing() {
    let d = PathBuf::from(std::env::var_os("FULL_DISK").expect("FULL_DISK"));
    let fill = |leave: usize| {
        let f = d.join("filler");
        let _ = std::fs::remove_file(&f);
        let mut n = 2 << 20;
        while std::fs::write(&f, vec![1; n]).is_err() {
            n -= 4096;
        }
        std::fs::write(&f, vec![1; n.saturating_sub(leave)]).unwrap();
    };
    for (name, new) in [("a.docx", App::new_document as fn(&mut App)), ("a.odt", App::new_document), ("a.rtf", App::new_document), ("a.txt", App::new_document), ("a.xlsx", App::new_workbook), ("a.ods", App::new_workbook), ("a.csv", App::new_workbook), ("a.pptx", App::new_presentation), ("a.odp", App::new_presentation)] {
        let p = d.join(name);
        made(&p, new);
        let mut b = Bench::new();
        b.app.start_recovery_with(Store::new(d.join("copies")));
        b.app.open(p.clone());
        b.wait();
        let slides = matches!(b.app.view(), Some(View::Slides(_)));
        if slides {
            assert!(b.app.load_editing());
            b.action(Action::Impress(impress::Op::Duplicate));
        } else {
            write(&mut b, "nuevo");
        }
        assert!(b.app.tabs[0].is_modified(), "{name}");
        for left in [0, 4096] {
            fill(left);
            let before = std::fs::read(&p).unwrap();
            b.app.request_close(0);
            b.app.reply(Action::SaveThen(After::Close));
            let done = b.app.tabs.is_empty();
            if done {
                // It fitted.
                assert!(left > 0, "{name}");
                break;
            }
            let q = b.app.prompt.take().unwrap();
            assert_eq!(q.detail, "no queda espacio en el disco", "{name}");
            assert!(b.app.tabs[0].is_modified() && std::fs::read(&p).unwrap() == before, "{name}");
            ticked(&mut b);
            let left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains("oficina-") || n.ends_with(".tmp")).collect();
            assert!(left.is_empty(), "{name}: {left:?}");
        }
        let _ = std::fs::remove_file(d.join("filler"));
        if !b.app.tabs.is_empty() {
            assert_eq!(b.app.make(Action::Save), None);
            assert!(!b.app.tabs[0].is_modified(), "{name}: {:?}", b.app.tabs[0].note);
        }
        let mut c = Bench::new();
        c.app.open(p.clone());
        c.wait();
        assert!(matches!(c.app.view(), Some(View::Word(_) | View::Sheet(_) | View::Slides(_))), "{name}");
        std::fs::remove_file(&p).unwrap();
        let _ = std::fs::remove_dir_all(d.join("copies"));
    }
}
