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
