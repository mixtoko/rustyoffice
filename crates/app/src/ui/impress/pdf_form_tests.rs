use super::super::super::tests::Bench;
use super::super::super::{Key, Mods};
use super::*;

fn opened(name: &str) -> (testdir::TempDir, PathBuf, Bench) {
    let d = testdir::TempDir::new(name);
    let p = d.path().join("form.pdf");
    std::fs::write(&p, pdf_import::hostile::form()).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    (d, p, b)
}
fn ask(b: &mut Bench) {
    b.app.make(Action::PdfForm);
    b.wait_for(|e| matches!(e, Event::PdfForm(..)));
    b.paint();
}
fn typed(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}

#[test]
fn a_form_is_offered_and_filled_in_with_the_keyboard() {
    let (_d, p, mut b) = opened("pdf-form");
    let before = std::fs::read(&p).unwrap();
    assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.contains("formulario")), "{:?}", b.app.tabs[0].note);
    ask(&mut b);
    // The first field has the focus; its text is changed for another.
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
    typed(&mut b, "Grace");
    // To the box, and it is unticked.
    b.app.key(Key::Tab, Mods::default(), None);
    b.app.key(Key::Char(' '), Mods::default(), Some(" "));
    b.app.make(Action::Dialog(Act::Choose(FIRST + 2, 0)));
    b.app.make(Action::Dialog(Act::Choose(FIRST + 3, 3)));
    b.paint();
    b.app.make(Action::Dialog(Act::Accept));
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    b.wait_for(|e| matches!(e, Event::PdfForm(..)));
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("Formulario guardado en el PDF"));
    b.wait();
    let after = std::fs::read(&p).unwrap();
    assert!(after.starts_with(&before) && after.len() > before.len());
    let v: Vec<_> = forms::read(&after, None).unwrap().fields.into_iter().map(|f| f.value).collect();
    assert_eq!(v, [Value::Text("Grace".into()), Value::On(false), Value::Chosen(vec![0]), Value::Chosen(vec![2]), Value::Text("A long €".into())]);
    assert!(!b.app.tabs[0].is_modified());
}

#[test]
fn letters_that_the_font_does_not_have_are_drawn() {
    let (_d, p, _) = opened("pdf-form-griego");
    let form = read(&p).unwrap();
    let b = fill(&p, &[(form.fields[0].id, Value::Text("Ωμέγα".into()))]).unwrap();
    assert_eq!(forms::read(&b, None).unwrap().fields[0].value, Value::Text("Ωμέγα".into()));
}

#[test]
fn what_cannot_be_saved_comes_back() {
    let (_d, p, mut b) = opened("pdf-form-cambiado");
    ask(&mut b);
    // Longer than the field takes.
    typed(&mut b, &"x".repeat(60));
    b.app.make(Action::Dialog(Act::Accept));
    let note = b.app.dialog.as_ref().and_then(|d| d.note.clone());
    assert!(note.as_deref().is_some_and(|n| n.contains("40")), "{note:?}");
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    b.app.make(Action::Dialog(Act::Accept));
    assert!(b.app.dialog.is_none());
    // Another program writes the file before it is saved.
    std::fs::write(&p, b"%PDF-other").unwrap();
    b.wait_for(|e| matches!(e, Event::PdfForm(..)));
    assert_eq!(std::fs::read(&p).unwrap(), b"%PDF-other");
    let d = b.app.dialog.as_ref().expect("what was typed is not lost");
    assert!(d.note.is_some() && d.text(FIRST) == "Grace", "{:?}", d.note);
}

#[test]
fn a_pdf_without_fields_says_so() {
    let d = testdir::TempDir::new("pdf-sin-form");
    let p = d.path().join("a.pdf");
    std::fs::write(&p, include_bytes!("../../../../pdf_import/tests/fixtures/libreoffice-draw.pdf")).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert!(b.app.tabs[0].note.is_none());
    ask(&mut b);
    assert!(b.app.dialog.is_none() && b.app.tabs[0].note.as_deref() == Some("El PDF no tiene campos que rellenar"));
}

#[test]
fn many_fields_go_by_pages() {
    let d = testdir::TempDir::new("pdf-form-largo");
    let p = d.path().join("largo.pdf");
    std::fs::write(&p, pdf_import::hostile::heavy_fields(24, 3, 40)).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    ask(&mut b);
    b.app.dialog.as_mut().expect("it has fields").set(FIRST, "one");
    b.app.make(Action::Dialog(Act::Button(NEXT)));
    b.paint();
    let d = b.app.dialog.as_mut().unwrap();
    assert!(d.text(FIRST).starts_with("a b"));
    d.set(FIRST + 1, "ten");
    b.app.make(Action::Dialog(Act::Button(NEXT)));
    b.app.make(Action::Dialog(Act::Button(PREVIOUS)));
    let d = b.app.dialog.as_ref().unwrap();
    assert_eq!((d.text(FIRST), d.text(FIRST + 1)), ("one", "a b a b a b a b a b a b a b a b a b a b "));
    // This one has no table of its objects: it is not written.
    b.app.make(Action::Dialog(Act::Accept));
    b.wait_for(|e| matches!(e, Event::PdfForm(..)));
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some() && d.text(FIRST) == "one"));
}

/// The form with another name typed, being saved: what comes of it has not been told yet.
fn saving(name: &str) -> (testdir::TempDir, PathBuf, Bench) {
    let (d, p, mut b) = opened(name);
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    b.app.make(Action::Dialog(Act::Accept));
    assert!(b.app.dialog.is_none() && b.app.unsaved());
    (d, p, b)
}
/// Waits for the form to be saved, and what the app does then.
fn saved(b: &mut Bench) -> Option<WindowCommand> {
    b.wait_for(|e| matches!(e, Event::PdfForm(..)))
}
fn name_in(p: &Path) -> Value {
    read(p).unwrap().fields[0].value.clone()
}

#[test]
fn closing_or_quitting_waits_for_the_form() {
    use super::super::super::file::After;
    for then in [After::Close, After::Quit, After::CloseAll] {
        let (_d, p, mut b) = saving("pdf-form-cerrar");
        let r = match then {
            After::Close => b.app.make(Action::CloseCurrent),
            After::Quit => b.app.quit(),
            _ => b.app.close_all(),
        };
        assert!(r.is_none() && b.app.tabs.len() == 1 && b.app.prompt.is_some());
        // Reading it again, or filling it in again, would not be the same tab.
        b.app.reload();
        assert!(b.app.tabs[0].filling.is_busy());
        assert!(b.app.reply(Action::PrintEnd(then, false)).is_none() && b.app.tabs.len() == 1);
        let r = saved(&mut b);
        assert_eq!(r, (then == After::Quit).then_some(WindowCommand::Quit));
        assert!(then == After::Quit || b.app.tabs.is_empty());
        assert_eq!(name_in(&p), Value::Text("Grace".into()));
    }
    // It was saved while the question was there.
    let (_d, p, mut b) = saving("pdf-form-tarde");
    assert!(b.app.quit().is_none());
    assert!(saved(&mut b).is_none());
    assert_eq!(b.app.reply(Action::PrintEnd(After::Quit, false)), Some(WindowCommand::Quit));
    assert_eq!(name_in(&p), Value::Text("Grace".into()));
}

#[test]
fn a_form_that_fails_while_closing_is_not_lost() {
    use super::super::super::file::After;
    for answered in [false, true] {
        let (_d, p, mut b) = saving("pdf-form-falla");
        std::fs::write(&p, b"%PDF-other").unwrap();
        assert!(b.app.quit().is_none());
        if answered {
            b.app.reply(Action::PrintEnd(After::Quit, false));
        }
        assert!(saved(&mut b).is_none() && b.app.prompt.is_none());
        let d = b.app.dialog.as_ref().expect("it is shown again");
        assert!(d.note.is_some() && d.text(FIRST) == "Grace");
    }
    // With something else in front it waits, and quitting shows it before anything is lost.
    let (_d, p, mut b) = saving("pdf-form-luego");
    std::fs::write(&p, b"%PDF-other").unwrap();
    b.app.make(Action::NewDocument);
    assert!(saved(&mut b).is_none());
    assert!(b.app.dialog.is_none() && b.app.unsaved() && b.app.tabs[0].note.is_some());
    assert!(b.app.quit().is_none());
    assert!(b.app.current == 0 && b.app.dialog.as_ref().is_some_and(|d| d.note.is_some() && d.text(FIRST) == "Grace"));
    // Seen and left: now it goes.
    b.app.key(Key::Esc, Mods::default(), None);
    assert!(b.app.dialog.is_none() && !b.app.unsaved());
    assert_eq!(b.app.quit(), Some(WindowCommand::Quit));
}
