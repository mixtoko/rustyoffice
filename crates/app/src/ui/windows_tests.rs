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
    v[1].app.tabs[0].filling = impress::pdf_form::Filling::saving();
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
    // Nor with a copy of it, or that of a form.
    v[1].app.save_copy_to(id, f.clone());
    assert_eq!(std::fs::read(&f).unwrap(), b"hola");
    let pdf = d.join("a.pdf");
    std::fs::write(&pdf, "").unwrap();
    v[0].app.tabs[0].path = pdf.clone();
    v[0].app.publish();
    assert!(v[1].app.copy_target(id, pdf).is_err());
    v[0].app.tabs[0].path = f.clone();
    v[0].app.publish();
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
    let mut o = v[1].app.windows_options();
    o.retain(|c| matches!(c.order, Some(Action::Windows(Win::Show(_)))));
    assert_eq!(o.len(), 2);
    assert!(!o[0].text.starts_with('✓') && o[1].text.starts_with('✓') && o[1].text.contains(&v[1].app.tabs[0].title), "{} {}", o[0].text, o[1].text);
    assert_eq!(v[0].app.windows_cmd(Win::New), None);
    assert!(matches!(v[1].app.program.asked()[..], [Ask::New]));
    let id = v[1].app.tabs[0].id;
    assert_eq!(v[0].app.program.home(id), Some(v[1].app.window));
    Screen::close_down(&mut v[1].app);
    assert_eq!(v[0].app.program.home(id), None);
    assert_eq!(v[0].app.windows_options().len(), 2, "to move the document, and itself");
    // What is ignored in one window is so in the others: the dictionaries are the same.
    assert!(Arc::ptr_eq(&v[0].app.spell.rev, &v[1].app.spell.rev));
}

// ---------- Moving a tab ----------

/// What the loop does with what the windows ask: only the tabs that move.
fn attend(v: &mut [Bench]) -> Vec<bool> {
    v.iter().for_each(|b| b.app.publish());
    let mut went = vec![];
    for a in v[0].app.program.asked() {
        if let Ask::Place(to, m) = a {
            went.push(crate::window::place(v, |b| (b.app.window, &mut b.app), to, m));
        }
    }
    v.iter().for_each(|b| b.app.publish());
    went
}
/// An event reaches the window that has its tab, as in the loop.
fn deliver(v: &mut [Bench], e: Event) {
    let home = e.tab().and_then(|t| v[0].app.program.home(t)).expect("a window has it");
    v.iter_mut().find(|b| b.app.window == home).unwrap().app.handle_event(e);
}
fn move_to(v: &mut [Bench], from: usize, to: usize) -> bool {
    let n = v[to].app.window;
    v[from].app.windows_cmd(Win::Move(Some(n)));
    attend(v).first() == Some(&true)
}

/// The document goes whole: what was typed, what can be undone, and its password.
#[test]
fn a_tab_moves() {
    let mut v = windows(2);
    write(&mut v[0], "uno");
    write(&mut v[0], "dos");
    let (id, title) = (v[0].app.tabs[1].id, v[0].app.tabs[1].title.clone());
    v[0].app.tabs[1].password = Some(crate::encrypted::Protection::new(encryption::Password::take(&mut "clave".to_string()), false));
    assert!(move_to(&mut v, 0, 1));
    assert!(v[0].app.tabs.len() == 1 && v[0].app.current == 0);
    let p = &v[1].app.tabs[0];
    assert!(p.id == id && p.title == title && p.is_modified() && p.password.is_some());
    assert_eq!(v[0].app.program.home(id), Some(v[1].app.window));
    v[1].paint();
    v[1].app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
    assert!(!v[1].app.tabs[0].is_modified(), "it is undone there");
    // The last one goes too, and leaves its window empty: the loop closes it.
    assert!(move_to(&mut v, 0, 1));
    assert!(Screen::empty(&v[0].app) && v[1].app.tabs.len() == 2 && v[1].app.current == 1);
}
/// Nothing leaves halfway through something, and nothing gets under a dialog.
#[test]
fn a_tab_that_cannot_move() {
    let mut v = windows(2);
    write(&mut v[0], "uno");
    write(&mut v[0], "dos");
    v[0].app.tabs[1].printing = true;
    assert!(!move_to(&mut v, 0, 1));
    assert_eq!(v[0].app.tabs.len(), 2);
    v[0].app.tabs[1].printing = false;
    v[0].app.tabs[1].filling = impress::pdf_form::Filling::saving();
    assert!(!move_to(&mut v, 0, 1));
    v[0].app.tabs[1].filling = Default::default();
    // The other one asks something.
    write(&mut v[1], "tres");
    v[1].app.start_closing();
    assert!(v[1].app.prompt.is_some());
    assert!(!move_to(&mut v, 0, 1));
    assert!(v[0].app.tabs.len() == 2 && v[1].app.tabs.len() == 1);
    assert!(v[0].app.tabs.iter().all(|p| p.is_modified()));
    // To one that has closed since, neither.
    v[0].app.windows_cmd(Win::Move(Some(9999)));
    assert_eq!(attend(&mut v), [false]);
    assert_eq!(v[0].app.tabs.len(), 2);
}
/// Neither while the workbooks that it reads are being read, which this window waits for.
#[test]
fn a_tab_that_reads_others() {
    let mut v = windows(2);
    write(&mut v[0], "uno");
    write(&mut v[0], "dos");
    let id = v[0].app.tabs[1].id;
    v[0].app.books.busy = Some(id);
    assert!(!move_to(&mut v, 0, 1));
    // That of another one does not matter; and the end goes to the window that has the tab.
    v[0].app.books.busy = Some(v[0].app.tabs[0].id);
    assert!(move_to(&mut v, 0, 1));
    assert_eq!(v[1].app.tabs[0].id, id);
    assert_eq!(Event::Books((id, 0, None)).tab(), Some(id));
}
/// What was on its way for the tab reaches it where it is now.
#[test]
fn events_follow_the_tab() {
    let mut v = windows(2);
    write(&mut v[0], "uno");
    write(&mut v[0], "dos");
    let id = v[0].app.tabs[1].id;
    assert!(move_to(&mut v, 0, 1));
    let signed = |e: &mut [Bench], problem: Option<&str>| deliver(e, Event::Signatures(id, signing::Message::Checked(::signatures::report::Report { problem: problem.map(String::from), ..Default::default() })));
    signed(&mut v, Some("a"));
    assert!(v[1].app.tabs[0].note.is_some() && v[0].app.tabs[0].note.is_none());
    deliver(&mut v, Event::Ready(id, vec!["aviso".into()]));
    assert_eq!(v[1].app.tabs[0].warnings, ["aviso"]);
    signed(&mut v, None);
    // How a job ended, had it been under way.
    deliver(&mut v, Event::Pdf(id, Err("disco lleno".into()), false));
    assert_eq!(v[1].app.tabs[0].note.as_deref(), Some("PDF: disco lleno"));
    assert!(v[0].app.tabs[0].note.is_none());
    deliver(&mut v, Event::Printer(print::Warning::Printed(id, Err("sin papel".into()))));
    assert_eq!(v[1].app.tabs[0].note.as_deref(), Some("No se ha impreso: sin papel"));
    // The answer to «Guardar como» asked in the first window.
    let d = testdir::TempDir::new("windows-events");
    let f = d.join("dos.docx");
    deliver(&mut v, Event::Save(id, Some(f.clone())));
    assert!(f.exists() && !v[1].app.tabs[0].is_modified() && v[0].app.tabs[0].is_modified());
    // And back.
    write(&mut v[1], "tres");
    v[1].app.choose(0);
    assert!(move_to(&mut v, 1, 0));
    deliver(&mut v, Event::Ready(id, vec![]));
    assert!(v[0].app.tabs[1].warnings.is_empty());
}
/// The menu greys out what makes no sense: the only document of a window, to a new one.
#[test]
fn where_it_can_go() {
    let mut a = Bench::new();
    write(&mut a, "uno");
    assert!(a.app.move_choice("x").off);
    a.app.windows_cmd(Win::Move(None));
    assert!(a.app.program.asked().is_empty() && a.app.tabs.len() == 1);
    write(&mut a, "dos");
    let c = a.app.move_choice("x");
    assert!(!c.off && c.order == Some(Action::Windows(Win::Move(None))));
    let mut v = vec![a.beside()];
    write(&mut v[0], "tres");
    a.app.publish();
    assert_eq!(v[0].app.move_choice("x").order, Some(Action::Windows(Win::MoveMenu)));
    let o = v[0].app.move_options();
    assert!(o.len() == 3 && o[0].text == a.app.tabs[1].title && !o[0].off && o[2].off);
    // Both menus have it.
    for b in [&mut a, &mut v[0]] {
        b.paint();
        let rows: Vec<_> = (0..b.app.menus_count()).flat_map(|i| b.app.entries_of(Action::Menus(menus::Go::Top(i)))).filter_map(|c| c.order).collect();
        assert!(rows.contains(&Action::Windows(Win::MoveMenu)) && !rows.contains(&Action::Windows(Win::Move(None))));
    }
}

// ---------- Closing with something under way ----------

fn note(b: &Bench) -> &str {
    b.app.tabs[0].note.as_deref().unwrap_or_default()
}
/// A PDF being exported: the window closes when it is done, and not if it failed.
#[test]
fn closing_waits_for_an_export() {
    let mut b = Bench::new();
    b.app.new_document();
    let id = b.app.tabs[0].id;
    let stop = Arc::new(AtomicBool::new(false));
    let start = |b: &mut Bench| (b.app.tabs[0].conversion, b.app.tabs[0].pdf) = (Some(stop.clone()), true);
    start(&mut b);
    assert_eq!(b.app.start_closing(), None);
    assert_eq!(b.app.prompt.as_ref().unwrap().buttons.len(), 3);
    // It fails while the question is there, or after answering: it stays, and says why.
    assert_eq!(b.app.reply(Action::PrintEnd(After::Window, false)), None);
    assert_eq!(b.app.handle_event(Event::Pdf(id, Err("disco lleno".into()), false)), None);
    assert!(b.app.tabs.len() == 1 && note(&b) == "PDF: disco lleno");
    // Without waiting for anything, nor does it close later.
    start(&mut b);
    assert_eq!(b.app.handle_event(Event::Pdf(id, Ok(("a.pdf".into(), false)), false)), None);
    // Done: it closes.
    start(&mut b);
    b.app.start_closing();
    b.app.reply(Action::PrintEnd(After::Window, false));
    assert!(!stop.load(Relaxed));
    assert_eq!(b.app.handle_event(Event::Pdf(id, Ok(("a.pdf".into(), false)), false)), Some(WindowCommand::CloseWindow));
    // Told to stop.
    start(&mut b);
    b.app.start_closing();
    b.app.reply(Action::PrintEnd(After::Window, true));
    assert!(stop.load(Relaxed));
    assert_eq!(b.app.handle_event(Event::Pdf(id, Err("cancelado".into()), false)), Some(WindowCommand::CloseWindow));
}
/// The same with a real one, from start to finish.
#[test]
fn the_pdf_is_there_when_the_window_closes() {
    let d = testdir::TempDir::new("windows-pdf");
    let mut b = Bench::new();
    write(&mut b, "hola");
    let id = b.app.tabs[0].id;
    b.app.save_to(id, d.join("a.docx"));
    let pdf = d.join("a.pdf");
    b.app.export_pdf(pdf.clone());
    assert_eq!(b.app.start_closing(), None, "it asks");
    let mut o = b.app.reply(Action::PrintEnd(After::Window, false));
    while o.is_none() {
        let e = b.rx.recv_timeout(std::time::Duration::from_secs(60)).expect("the export ends");
        o = b.app.handle_event(e);
    }
    assert_eq!(o, Some(WindowCommand::CloseWindow));
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
}
/// A signature under way cannot be stopped, and one that fails is told.
#[test]
fn closing_waits_for_a_signature() {
    let mut b = Bench::new();
    b.app.new_document();
    let id = b.app.tabs[0].id;
    b.app.signing.signing = Some(id);
    assert_eq!(b.app.start_closing(), None);
    assert_eq!(b.app.prompt.as_ref().unwrap().buttons.len(), 2);
    assert_eq!(b.app.reply(Action::PrintEnd(After::Window, false)), None);
    let failed = Event::Signatures(id, signing::Message::Signed(Err("caducado".into()), String::new(), PathBuf::new()));
    assert_eq!(b.app.handle_event(failed), None);
    assert!(b.app.tabs.len() == 1 && note(&b) == "No se ha firmado: caducado");
    assert_eq!(b.app.start_closing(), Some(WindowCommand::CloseWindow));
}
/// The same signature, whole: what is on the disk when the window closes is signed.
#[test]
fn it_is_signed_when_the_window_closes() {
    let d = testdir::TempDir::new("windows-sign");
    let mut b = Bench::new();
    write(&mut b, "hola");
    let id = b.app.tabs[0].id;
    let f = d.join("a.docx");
    b.app.save_to(id, f.clone());
    b.app.signing.signing = Some(id);
    b.app.start_closing();
    b.app.reply(Action::PrintEnd(After::Window, false));
    // What the thread sends is the file to write.
    let signed = std::fs::read(&f).unwrap();
    std::fs::write(&f, &signed).unwrap();
    b.app.tabs[0].stamp = stamp(&f);
    let o = b.app.handle_event(Event::Signatures(id, signing::Message::Signed(Ok(signed), "Ana".into(), PathBuf::new())));
    assert_eq!(o, Some(WindowCommand::CloseWindow), "{}", note(&b));
}
