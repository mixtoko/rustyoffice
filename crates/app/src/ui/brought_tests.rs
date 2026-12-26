//! Data > From HTML or XML, and Refresh All: what is read, when, and what is asked before.
use super::data::DataAction;
use super::dialog::Act;
use super::tests::Bench;
use super::*;

const PAGE: &str = "<html><body><table><tr><td>menu</td></tr></table><table id=t><caption>Precios</caption><tr><th>Código</th><th>Precio</th></tr><tr><td>007</td><td>1,5</td></tr></table></body></html>";

fn act(b: &mut Bench, a: Action) -> Option<WindowCommand> {
    let r = b.app.make(a);
    b.paint();
    r
}
fn done(b: &mut Bench) {
    b.wait_for(|e| matches!(e, Event::Brought(m) if !matches!(*m.2, dialog::brought::Read::Slow)));
    b.paint();
}
fn see(b: &mut Bench, i: usize, f: u32, c: u32) -> String {
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.workbook.sheets[i], f, c)
}
fn note(b: &Bench) -> String {
    b.app.tabs[b.app.current].note.clone().unwrap_or_default()
}
/// Chooses the file, and leaves its dialog open.
fn choose(b: &mut Bench, f: PathBuf) {
    let Some(WindowCommand::Files(id, what @ FilesFor::Data)) = act(b, Action::Data(DataAction::FromFile)) else { panic!("asks for a file") };
    b.app.handle_event(Event::Files(id, what, vec![f]));
    done(b);
}
fn refresh(b: &mut Bench) {
    act(b, Action::Data(DataAction::RefreshAll(false)));
}
fn write(b: &mut Bench, f: u32, c: u32, t: &str) {
    b.app.sheet_view().unwrap().go_to_cell(f, c);
    b.write(t);
    b.key(Key::Enter, false);
}

/// The list of where the data came from: another file, one updated alone, and none.
#[test]
fn origins_of_the_data() {
    let dir = testdir::TempDir::new("brought-origins");
    let (one, two) = (dir.join("one.html"), dir.join("two.html"));
    std::fs::write(&one, PAGE).unwrap();
    std::fs::write(&two, PAGE.replace("007", "2002")).unwrap();
    let mut b = Bench::new();
    b.action(Action::New);
    let open = Action::Dialog(Act::Open(dialog::Open::Sources));
    // With nothing to show, it says so.
    act(&mut b, open.clone());
    assert!(b.app.dialog.is_some());
    b.key(Key::Esc, false);
    choose(&mut b, one.clone());
    b.key(Key::Enter, false);
    done(&mut b);
    let id = b.app.tabs[b.app.current].id;
    b.app.save_to(id, dir.join("x.xlsx"));
    let mut b = Bench::new();
    b.app.open(dir.join("x.xlsx"));
    b.wait();
    act(&mut b, open.clone());
    let texts = |b: &Bench| b.app.dialog.as_ref().unwrap().content().rows(b.app.dialog.as_ref().unwrap()).iter().flatten().filter_map(|c| match c {
        super::dialog::Control::Text(t) => Some(t.clone()),
        super::dialog::Control::List { options, .. } => Some(options.join("|")),
        _ => None,
    }).collect::<Vec<_>>().join("\n");
    assert!(texts(&b).contains("A1:B2") && texts(&b).contains(&*one.to_string_lossy()), "{}", texts(&b));
    // Not read yet: its path is seen and accepted, and the list is there again.
    act(&mut b, Action::Dialog(Act::Button(3)));
    assert!(b.app.brought.busy.is_none());
    act(&mut b, Action::Dialog(Act::Accept));
    done(&mut b);
    assert!(b.app.dialog.as_ref().unwrap().note.as_ref().unwrap().contains("1 tabla"));
    // From another file, that has just been chosen: without asking.
    let Some(WindowCommand::Files(id, what @ FilesFor::Link)) = act(&mut b, Action::Dialog(Act::Button(4))) else { panic!("asks for a file") };
    b.app.handle_event(Event::Files(id, what, vec![two.clone()]));
    b.paint();
    assert_eq!(see(&mut b, 0, 1, 0), "007");
    assert!(texts(&b).contains("two.html"));
    act(&mut b, Action::Dialog(Act::Button(3)));
    done(&mut b);
    assert_eq!(see(&mut b, 0, 1, 0), "2002");
    // What is not a page or an XML, and a bad address, are not taken.
    std::fs::write(dir.join("no.txt"), "x").unwrap();
    act(&mut b, Action::Dialog(Act::Button(4)));
    b.app.handle_event(Event::Files(id, FilesFor::Link, vec![dir.join("no.txt")]));
    assert!(texts(&b).contains("two.html") && b.app.dialog.as_ref().unwrap().note.is_some());
    for (typed, taken) in [("http://a.example/", false), ("a.example/x y", true)] {
        b.app.dialog.as_mut().unwrap().set(2, typed);
        act(&mut b, Action::Dialog(Act::Button(5)));
        assert_eq!(texts(&b).contains("https://a.example/x%20y"), taken);
    }
    // An address is asked about each time, and left here.
    act(&mut b, Action::Dialog(Act::Button(3)));
    assert!(b.app.brought.busy.is_none());
    b.key(Key::Esc, false);
    act(&mut b, Action::Dialog(Act::Button(6)));
    assert!(texts(&b).is_empty() && see(&mut b, 0, 1, 0) == "2002");
    b.key(Key::Esc, false);
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    act(&mut b, open);
    assert!(texts(&b).contains("two.html"), "{}", texts(&b));
}
/// LibreOffice says the way from the workbook: it is seen whole before it is read.
#[test]
fn a_page_beside_the_workbook() {
    let dir = testdir::TempDir::new("brought-beside");
    std::fs::write(dir.join("one.html"), PAGE).unwrap();
    let mut b = Bench::new();
    b.action(Action::New);
    choose(&mut b, dir.join("one.html"));
    b.key(Key::Enter, false);
    done(&mut b);
    b.app.edit(|e, v| {
        let k = e.brought(&v.workbook).0.remove(0);
        e.change_brought(&mut v.workbook, &k, "../one.html")
    }).unwrap();
    let id = b.app.tabs[b.app.current].id;
    b.app.save_to(id, dir.join("x.ods"));
    std::fs::write(dir.join("one.html"), PAGE.replace("007", "2002")).unwrap();
    let mut b = Bench::new();
    b.app.open(dir.join("x.ods"));
    b.wait();
    refresh(&mut b);
    let said = b.app.dialog.as_ref().unwrap().content().rows(b.app.dialog.as_ref().unwrap()).iter().flatten().filter_map(|c| match c {
        super::dialog::Control::Text(t) => Some(t.clone()),
        _ => None,
    }).collect::<Vec<_>>().join("\n");
    assert!(said.contains(&*dir.join("one.html").to_string_lossy()), "{said}");
    act(&mut b, Action::Dialog(Act::Accept));
    done(&mut b);
    assert_eq!(see(&mut b, 0, 1, 0), "2002", "{}", note(&b));
}
#[test]
fn brought_and_read_again() {
    let dir = testdir::TempDir::new("brought-ui");
    let page = dir.join("la página.html");
    std::fs::write(&page, PAGE).unwrap();
    let mut b = Bench::new();
    b.action(Action::New);
    choose(&mut b, page.clone());
    assert!(b.app.dialog.is_some(), "{}", note(&b));
    b.key(Key::Enter, false);
    done(&mut b);
    assert!(b.app.dialog.is_none());
    assert_eq!((see(&mut b, 0, 0, 0), see(&mut b, 0, 1, 0), see(&mut b, 0, 1, 1)), ("Código".into(), "007".into(), "1,5".into()));
    // Chosen here, it is read again without asking.
    std::fs::write(&page, PAGE.replace("007", "008")).unwrap();
    refresh(&mut b);
    assert!(b.app.dialog.is_none());
    done(&mut b);
    assert_eq!(see(&mut b, 0, 1, 0), "008");
    b.key(Key::Char('z'), true);
    assert_eq!(see(&mut b, 0, 1, 0), "007");
    let id = b.app.tabs[b.app.current].id;
    b.app.save_to(id, dir.join("uno.xlsx"));

    // Opened later, nothing is read until its path has been seen and accepted.
    let mut b = Bench::new();
    b.app.open(dir.join("uno.xlsx"));
    b.wait();
    assert_eq!(see(&mut b, 0, 1, 0), "007");
    refresh(&mut b);
    let said = b.app.dialog.as_ref().unwrap().content().rows(b.app.dialog.as_ref().unwrap()).iter().flatten().filter_map(|c| match c {
        super::dialog::Control::Text(t) => Some(t.clone()),
        _ => None,
    }).collect::<Vec<_>>().join("\n");
    assert!(said.contains("la página.html") && said.contains(&dir.path().file_name().unwrap().to_string_lossy().into_owned()), "{said}");
    b.key(Key::Esc, false);
    assert!(b.app.dialog.is_none() && b.app.brought.busy.is_none());
    refresh(&mut b);
    act(&mut b, Action::Dialog(Act::Accept));
    done(&mut b);
    assert_eq!(see(&mut b, 0, 1, 0), "008");
    // It has grown over something: it is asked, and «no» leaves everything as it was.
    write(&mut b, 2, 0, "mío");
    std::fs::write(&page, PAGE.replace("<tr><td>007", "<tr><td>a</td><td>b</td></tr><tr><td>009")).unwrap();
    refresh(&mut b);
    done(&mut b);
    assert!(b.app.prompt.is_some());
    act(&mut b, Action::Cancelled);
    assert_eq!((see(&mut b, 0, 1, 0), see(&mut b, 0, 2, 0)), ("008".into(), "mío".into()));
    refresh(&mut b);
    done(&mut b);
    b.app.prompt = None;
    act(&mut b, Action::Data(DataAction::RefreshAll(true)));
    assert_eq!((see(&mut b, 0, 1, 0), see(&mut b, 0, 2, 0)), ("a".into(), "009".into()));
    b.key(Key::Char('z'), true);
    assert_eq!(see(&mut b, 0, 2, 0), "mío");
    // The file is no longer there, or no longer has it.
    std::fs::write(&page, "<p>nada</p>").unwrap();
    refresh(&mut b);
    done(&mut b);
    assert!(note(&b).contains("la página.html"), "{}", note(&b));
    std::fs::remove_file(&page).unwrap();
    refresh(&mut b);
    done(&mut b);
    assert!(note(&b).contains("no existe"), "{}", note(&b));
    assert_eq!(see(&mut b, 0, 1, 0), "008");
}
#[test]
fn to_a_new_sheet_and_over_others() {
    let dir = testdir::TempDir::new("brought-ui-apart");
    std::fs::write(dir.join("d.xml"), "<r><s a='1'><b>x</b></s><s a='2'><b>y</b></s></r>").unwrap();
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, 1, 0, "mío");
    b.app.sheet_view().unwrap().go_to_cell(0, 0);
    // With something in the sheet, a new one is proposed.
    choose(&mut b, dir.join("d.xml"));
    act(&mut b, Action::Dialog(Act::Accept));
    done(&mut b);
    assert_eq!(b.app.sheet_view().unwrap().workbook.sheets[1].name, "d");
    assert_eq!((see(&mut b, 1, 0, 1), see(&mut b, 1, 2, 1)), ("b".into(), "y".into()));
    b.key(Key::Char('z'), true);
    assert_eq!(b.app.sheet_view().unwrap().workbook.sheets.len(), 1);
    // In the active cell, over what is written only if it is accepted.
    choose(&mut b, dir.join("d.xml"));
    act(&mut b, Action::Dialog(Act::Choose(2, 0)));
    act(&mut b, Action::Dialog(Act::Accept));
    done(&mut b);
    assert!(b.app.prompt.is_some() && b.app.dialog.is_some());
    assert_eq!(see(&mut b, 0, 1, 0), "mío");
    b.app.prompt = None;
    act(&mut b, Action::Dialog(Act::Button(4)));
    assert!(b.app.dialog.is_none());
    assert_eq!(see(&mut b, 0, 1, 0), "1");
}
/// What the network would answer.
fn answer(url: &str, _: u64, _: &std::sync::atomic::AtomicBool) -> Result<Vec<u8>, String> {
    match url {
        "https://example.org/a%C3%B1o?x=1" => Ok(PAGE.into()),
        "https://example.org/roto" => Err("404".into()),
        u => panic!("asks for {u}"),
    }
}
#[test]
fn from_an_address() {
    let dir = testdir::TempDir::new("brought-ui-web");
    let mut b = Bench::new();
    b.app.brought.fetch = Some(answer);
    b.action(Action::New);
    act(&mut b, Action::Data(DataAction::FromWeb));
    let say = |b: &mut Bench, t: &str| {
        b.app.dialog.as_mut().unwrap().set(5, t);
        act(b, Action::Dialog(Act::Accept));
    };
    // Nothing is asked for with these.
    for bad in ["http://example.org/a", "ftp://example.org/a", "file:///etc/hosts", "https://", "https://a@example.org/", "https://ex\u{430}mple.org/", "https://example.org\\@b/", "https://example.org:x/", "https://-o/x", "https://[::1]/"] {
        say(&mut b, bad);
        assert!(b.app.brought.busy.is_none() && b.app.dialog.as_ref().unwrap().note.is_some(), "{bad}");
    }
    say(&mut b, "example.org/roto");
    done(&mut b);
    assert_eq!(b.app.dialog.as_ref().unwrap().note.as_deref(), Some("404"));
    say(&mut b, " https://Example.org/a\u{f1}o?x=1#b ");
    done(&mut b);
    act(&mut b, Action::Dialog(Act::Accept));
    done(&mut b);
    assert!(b.app.dialog.is_none());
    assert_eq!(see(&mut b, 0, 1, 0), "007");
    // Closed while it was coming, nothing appears later.
    act(&mut b, Action::Data(DataAction::FromWeb));
    say(&mut b, "https://example.org/a\u{f1}o?x=1");
    b.key(Key::Esc, false);
    done(&mut b);
    assert!(b.app.dialog.is_none());
    // Each time it asks, also in the same session; and never by opening it.
    for _ in 0..2 {
        refresh(&mut b);
        assert!(b.app.dialog.is_some() && b.app.brought.busy.is_none());
        act(&mut b, Action::Dialog(Act::Accept));
        done(&mut b);
        assert_eq!(note(&b), "1 tabla actualizada");
    }
    let id = b.app.tabs[b.app.current].id;
    let book = dir.join("w.xlsx");
    b.app.save_to(id, book.clone());
    let good = std::fs::read(&book).unwrap();
    // One that is not what it seems is not asked for.
    for (t, ok) in [("https://example.org/a%C3%B1o?x=1", true), ("https://good.org@example.org/a", false), ("HTTPS://example.org/a", false), ("https://example.org/ a", false)] {
        let mut q = ooxml::Package::from_bytes(good.clone()).unwrap();
        let x = String::from_utf8(q.part("xl/connections.xml").unwrap()).unwrap();
        q.set("xl/connections.xml", x.replace("https://example.org/a%C3%B1o?x=1", t).into_bytes());
        std::fs::write(&book, q.write().unwrap()).unwrap();
        let mut b = Bench::new();
        b.app.brought.fetch = Some(answer);
        b.app.open(book.clone());
        b.wait();
        assert!(b.app.brought.busy.is_none());
        refresh(&mut b);
        assert_eq!(b.app.dialog.is_some(), ok, "{t}");
        if ok {
            act(&mut b, Action::Dialog(Act::Accept));
        }
        done(&mut b);
        assert_eq!(note(&b) == "1 tabla actualizada", ok, "{t}: {}", note(&b));
    }
}
/// A server that does not answer until it is left.
fn never(_: &str, _: u64, stop: &std::sync::atomic::AtomicBool) -> Result<Vec<u8>, String> {
    LEFT.store(false, std::sync::atomic::Ordering::SeqCst);
    for _ in 0..3000 {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            LEFT.store(true, std::sync::atomic::Ordering::SeqCst);
            return Err("left".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    Ok(PAGE.into())
}
static LEFT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[test]
fn what_takes_too_long_can_be_left() {
    let left = |b: &mut Bench| {
        assert!(b.app.dialog.is_none() && b.app.brought.busy.is_none());
        // Its job ends, and what comes of it is for nobody.
        done(b);
        assert!(LEFT.load(std::sync::atomic::Ordering::SeqCst) && b.app.dialog.is_none());
        assert_eq!(note(b), "");
    };
    let mut b = Bench::new();
    b.app.brought.fetch = Some(never);
    b.action(Action::New);
    act(&mut b, Action::Data(DataAction::FromWeb));
    b.app.dialog.as_mut().unwrap().set(5, "https://example.org/a%C3%B1o?x=1");
    act(&mut b, Action::Dialog(Act::Accept));
    assert!(b.app.brought.busy.is_some());
    act(&mut b, Action::Dialog(Act::Cancel));
    left(&mut b);
    // And it can be used again at once.
    b.app.brought.fetch = Some(answer);
    act(&mut b, Action::Data(DataAction::FromWeb));
    b.app.dialog.as_mut().unwrap().set(5, "https://example.org/a%C3%B1o?x=1");
    act(&mut b, Action::Dialog(Act::Accept));
    done(&mut b);
    act(&mut b, Action::Dialog(Act::Accept));
    done(&mut b);
    assert_eq!(see(&mut b, 0, 1, 0), "007");
    // Reading again has no dialog of its own: one appears when it takes long.
    b.app.brought.fetch = Some(never);
    b.app.tabs[0].note = None;
    refresh(&mut b);
    act(&mut b, Action::Dialog(Act::Accept));
    b.wait_for(|e| matches!(e, Event::Brought(m) if matches!(*m.2, dialog::brought::Read::Slow)));
    b.paint();
    assert!(b.app.dialog.is_some());
    act(&mut b, Action::Dialog(Act::Cancel));
    left(&mut b);
    assert_eq!(see(&mut b, 0, 1, 0), "007");
}
/// A workbook made to read what it should not.
#[test]
fn what_a_workbook_cannot_read() {
    let dir = testdir::TempDir::new("brought-ui-no");
    let page = dir.join("p.html");
    std::fs::write(&page, PAGE).unwrap();
    std::fs::write(dir.join("secreto.txt"), PAGE).unwrap();
    std::fs::write(dir.join("programa.html"), format!("#!/bin/sh\n{PAGE}")).unwrap();
    std::fs::create_dir(dir.join("carpeta.html")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/dev/zero", dir.join("cero.html")).unwrap();
        std::os::unix::fs::symlink(dir.join("secreto.txt"), dir.join("enlace.html")).unwrap();
    }
    let mut b = Bench::new();
    b.action(Action::New);
    choose(&mut b, page.clone());
    b.key(Key::Enter, false);
    done(&mut b);
    let id = b.app.tabs[b.app.current].id;
    let book = dir.join("uno.xlsx");
    b.app.save_to(id, book.clone());
    let good = std::fs::read(&book).unwrap();
    let own = ::spreadsheet::books::target_of(&page).unwrap();
    let at = |n: &str| ::spreadsheet::books::target_of(&dir.join(n)).unwrap();
    let mut all = vec![at("secreto.txt"), at("programa.html"), at("carpeta.html"), at("falta.html"), format!("{}/../p.html", ::spreadsheet::books::target_of(&dir.path().join("carpeta.html")).unwrap()), "file://servidor/x/p.html".into(), "\\\\servidor\\x\\p.html".into(), "file:///proc/self/p.html".into(), "http://example.invalid/p.html".into(), "javascript:p.html".into(), "p.html".into()];
    #[cfg(unix)]
    all.extend([at("cero.html"), at("enlace.html")]);
    // One too long to be seen whole is not asked about, nor read.
    let long = format!("file:///{}{}secreto.html", if cfg!(windows) { "C:/" } else { "" }, "carpeta/".repeat(60));
    for t in all {
        let mut q = ooxml::Package::from_bytes(good.clone()).unwrap();
        let x = String::from_utf8(q.part("xl/connections.xml").unwrap()).unwrap();
        assert!(x.contains(&own), "{x}");
        q.set("xl/connections.xml", x.replace(&own, &t).into_bytes());
        std::fs::write(&book, q.write().unwrap()).unwrap();
        let mut b = Bench::new();
        b.app.open(book.clone());
        b.wait();
        refresh(&mut b);
        // What its text alone says that is not read, is not asked about.
        if b.app.dialog.is_some() {
            act(&mut b, Action::Dialog(Act::Accept));
        }
        done(&mut b);
        assert!(note(&b).contains("No se ha podido leer"), "{t}: {}", note(&b));
        assert_eq!(see(&mut b, 0, 1, 0), "007", "{t}");
    }
    let mut q = ooxml::Package::from_bytes(good).unwrap();
    let x = String::from_utf8(q.part("xl/connections.xml").unwrap()).unwrap();
    q.set("xl/connections.xml", x.replace(&own, &long).into_bytes());
    std::fs::write(&book, q.write().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(book);
    b.wait();
    refresh(&mut b);
    assert!(b.app.dialog.is_none());
    done(&mut b);
    assert!(note(&b).contains("demasiado larga"), "{}", note(&b));
}
