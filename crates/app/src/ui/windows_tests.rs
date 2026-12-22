use super::super::tests::Bench;
use super::*;
use crate::window::{who_asks, Screen};

fn windows(n: usize) -> Vec<Bench> {
    let mut v = vec![Bench::new()];
    while v.len() < n {
        v.push(v[0].beside());
    }
    v
}
/// A new document with something typed.
fn write(b: &mut Bench, s: &str) {
    b.app.new_document();
    b.paint();
    b.app.key(Key::Char('h'), Mods::default(), Some(s));
    b.app.publish();
}
fn asks(v: &mut [Bench], from: usize) -> Option<usize> {
    who_asks(v, from, |b| &mut b.app)
}
/// What the loop does when someone wants to quit.
fn wants_to_quit(v: &mut [Bench], from: usize) -> Option<usize> {
    v.iter_mut().for_each(|b| b.app.forget_answers());
    asks(v, from)
}

/// Three windows with changes: the first says not to save, the second cancels. Nothing is
/// closed or lost anywhere, and next time all of them ask again.
#[test]
fn quitting_cancelled_halfway() {
    let mut v = windows(3);
    for (b, s) in v.iter_mut().zip(["uno", "dos", "tres"]) {
        write(b, s);
    }
    assert_eq!(wants_to_quit(&mut v, 0), Some(0));
    assert_eq!(v[0].app.reply(Action::DontSave(After::Quit)), Some(WindowCommand::Quit));
    assert_eq!(asks(&mut v, 0), Some(1), "the second is next");
    assert_eq!(v[1].app.reply(Action::Cancelled), None);
    for b in &v {
        assert!(b.app.tabs.len() == 1 && b.app.tabs[0].is_modified() && b.app.prompt.is_none());
    }
    // From another window, that one is asked first; the answers of before do not count.
    assert_eq!(wants_to_quit(&mut v, 2), Some(2));
    assert_eq!(v[2].app.reply(Action::DontSave(After::Quit)), Some(WindowCommand::Quit));
    assert_eq!(asks(&mut v, 2), Some(0));
    assert_eq!(v[0].app.reply(Action::DontSave(After::Quit)), Some(WindowCommand::Quit));
    assert_eq!(asks(&mut v, 0), Some(1));
    // Meanwhile something else is typed in the one that had answered: it asks again.
    v[2].app.key(Key::Char('x'), Mods::default(), Some("x"));
    assert_eq!(v[1].app.reply(Action::DontSave(After::Quit)), Some(WindowCommand::Quit));
    assert_eq!(asks(&mut v, 1), Some(2));
    assert_eq!(v[2].app.reply(Action::DontSave(After::Quit)), Some(WindowCommand::Quit));
    assert_eq!(asks(&mut v, 2), None);
}

/// Two tabs in a window: not saving the first and cancelling at the second closes neither.
#[test]
fn closing_a_window_cancelled_halfway() {
    let mut b = Bench::new();
    write(&mut b, "uno");
    write(&mut b, "dos");
    assert_eq!(b.app.start_closing(), None);
    assert_eq!(b.app.reply(Action::DontSave(After::Window)), None);
    assert_eq!(b.app.reply(Action::Cancelled), None);
    assert_eq!(b.app.tabs.len(), 2);
    assert_eq!(b.app.start_closing(), None);
    assert_eq!(b.app.reply(Action::DontSave(After::Window)), None);
    assert_eq!(b.app.reply(Action::DontSave(After::Window)), Some(WindowCommand::CloseWindow));
}

/// A window is printing and another saves the form of a PDF: quitting waits for both.
#[test]
fn quitting_with_work_under_way() {
    let mut v = windows(3);
    for (b, s) in v.iter_mut().zip(["uno", "dos", "tres"]) {
        write(b, s);
    }
    v[0].app.tabs[0].printing = true;
    v[1].app.tabs[0].filling = impress::pdf_form::Filling::Busy;
    assert_eq!(wants_to_quit(&mut v, 0), Some(0));
    assert_eq!(v[0].app.reply(Action::PrintEnd(After::Quit, false)), None, "it waits");
    v[0].app.tabs[0].printing = false;
    let id = v[0].app.tabs[0].id;
    // Printed: now it asks about its changes.
    assert_eq!(v[0].app.print_ended(id, true), None);
    assert_eq!(v[0].app.reply(Action::DontSave(After::Quit)), Some(WindowCommand::Quit));
    assert_eq!(asks(&mut v, 0), Some(1));
    assert_eq!(v[1].app.reply(Action::Cancelled), None);
    assert!(v.iter().all(|b| b.app.tabs.len() == 1 && b.app.tabs[0].is_modified()));
    assert!(v[1].app.tabs[0].filling.is_busy());
    // The form ends when nobody waits for it any more: nothing closes.
    v[1].app.tabs[0].filling = Default::default();
    let id = v[1].app.tabs[0].id;
    assert_eq!(v[1].app.print_ended(id, true), None);
}

/// A file is open in one window only, whether it is opened again or saved over.
#[test]
fn a_file_in_one_window() {
    let d = testdir::TempDir::new("windows-file");
    let f = d.join("a.txt");
    std::fs::write(&f, "hola").unwrap();
    let mut v = windows(2);
    v[0].app.open(f.clone());
    v[0].wait();
    v[0].app.publish();
    let same = d.join(".").join("a.txt");
    v[1].app.open(same.clone());
    assert!(v[1].app.tabs.is_empty());
    let n = v[0].app.window;
    assert!(matches!(&v[1].app.program.asked()[..], [Ask::Tell(w, Event::Open(p))] if *w == n && p[..] == [same]));
    // The other one, asked, shows it and nothing else.
    v[0].app.handle_event(Event::Open(vec![f.clone()]));
    assert!(v[0].app.tabs.len() == 1 && v[0].app.program.asked().is_empty());
    write(&mut v[1], "otra cosa");
    let id = v[1].app.tabs[0].id;
    v[1].app.save_to(id, f.clone());
    assert_eq!(v[1].app.tabs[0].note.as_deref(), Some("No se ha guardado: ese archivo está abierto en otra ventana"));
    assert!(v[1].app.tabs[0].is_modified() && std::fs::read(&f).unwrap() == b"hola");
    // Closed there, it can be saved over.
    v[0].app.close(0);
    v[0].app.publish();
    v[1].app.save_to(id, f.clone());
    assert_ne!(v[1].app.tabs[0].note.as_deref(), Some("No se ha guardado: ese archivo está abierto en otra ventana"));
}

/// The menu lists the windows, with this one marked, and closing one takes it away.
#[test]
fn the_menu() {
    let mut v = windows(2);
    write(&mut v[1], "x");
    let o = v[1].app.windows_options();
    assert_eq!(o.len(), 2);
    assert!(!o[0].text.starts_with('✓') && o[1].text.starts_with('✓') && o[1].text.contains(&v[1].app.tabs[0].title), "{} {}", o[0].text, o[1].text);
    assert_eq!(v[0].app.windows_cmd(Win::New), None);
    assert!(matches!(v[1].app.program.asked()[..], [Ask::New]));
    let id = v[1].app.tabs[0].id;
    assert_eq!(v[0].app.program.home(id), Some(v[1].app.window));
    Screen::close_down(&mut v[1].app);
    assert_eq!(v[0].app.program.home(id), None);
    assert_eq!(v[0].app.windows_options().len(), 1);
    // What is ignored in one window is so in the others: the dictionaries are the same.
    assert!(Arc::ptr_eq(&v[0].app.spell.rev, &v[1].app.spell.rev));
}
