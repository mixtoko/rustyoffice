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
    b.app.make(Action::Dialog(Act::Button(HERE)));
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
    let form = read(&p, &None).unwrap();
    let b = fill(&p, &None, &[(form.fields[0].id, Value::Text("Ωμέγα".into()))]).unwrap();
    assert_eq!(forms::read(&b, None).unwrap().fields[0].value, Value::Text("Ωμέγα".into()));
}

#[test]
fn what_cannot_be_saved_comes_back() {
    let (_d, p, mut b) = opened("pdf-form-cambiado");
    ask(&mut b);
    // Longer than the field takes.
    typed(&mut b, &"x".repeat(60));
    b.app.make(Action::Dialog(Act::Button(HERE)));
    let note = b.app.dialog.as_ref().and_then(|d| d.note.clone());
    assert!(note.as_deref().is_some_and(|n| n.contains("40")), "{note:?}");
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    b.app.make(Action::Dialog(Act::Button(HERE)));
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
    b.app.make(Action::Dialog(Act::Button(HERE)));
    b.wait_for(|e| matches!(e, Event::PdfForm(..)));
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some() && d.text(FIRST) == "one"));
}

/// The form with another name typed, being saved: what comes of it has not been told yet.
fn saving(name: &str) -> (testdir::TempDir, PathBuf, Bench) {
    let (d, p, mut b) = opened(name);
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    b.app.make(Action::Dialog(Act::Button(HERE)));
    assert!(b.app.dialog.is_none() && b.app.unsaved());
    (d, p, b)
}
/// Waits for the form to be saved, and what the app does then.
fn saved(b: &mut Bench) -> Option<WindowCommand> {
    b.wait_for(|e| matches!(e, Event::PdfForm(..)))
}
fn name_in(p: &Path) -> Value {
    read(p, &None).unwrap().fields[0].value.clone()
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

/// Accepts the form: the name proposed for the copy, and its folder.
fn asked(b: &mut Bench) -> (u64, PathBuf, String) {
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    let Some(WindowCommand::SaveAs { id, name, folder, purpose: SavePurpose::FormCopy, .. }) = b.app.show_command() else { panic!("asks where") };
    // Only once.
    assert!(b.app.show_command().is_none() && b.app.unsaved());
    (id, folder.unwrap_or_default(), name)
}
fn answer(b: &mut Bench, id: u64, to: Option<PathBuf>) -> Option<WindowCommand> {
    b.app.handle_event(SavePurpose::FormCopy.answer(id, to))
}
fn files(d: &Path) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(d).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();
    v
}

#[test]
fn a_copy_is_the_first_choice_and_leaves_the_pdf_alone() {
    let (d, p, mut b) = opened("pdf-form-copia");
    let before = std::fs::read(&p).unwrap();
    std::fs::write(d.path().join("form relleno.pdf"), b"another").unwrap();
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    b.app.make(Action::Dialog(Act::Toggle(FIRST + 1)));
    let (id, folder, name) = asked(&mut b);
    assert_eq!((folder.as_path(), name.as_str()), (p.parent().unwrap(), "form relleno (2).pdf"));
    let to = folder.join(&name);
    assert!(answer(&mut b, id, Some(to.clone())).is_none() && b.app.tabs[0].filling.is_busy());
    assert!(saved(&mut b).is_none());
    // The tab is still that of the original, that has not changed.
    assert_eq!(std::fs::read(&p).unwrap(), before);
    assert!(b.app.tabs.len() == 1 && b.app.tabs[0].path == p && b.app.tabs[0].id == id && !b.app.unsaved());
    assert_eq!(name_in(&to), Value::Text("Grace".into()));
    assert_eq!(files(d.path()), ["form relleno (2).pdf", "form relleno.pdf", "form.pdf"]);
    // Filling in again starts where it was left.
    let q = b.app.prompt.as_ref().expect("it says where it is");
    assert!(q.text.contains(&name) && q.detail.contains(&*folder.to_string_lossy()) && q.buttons[0].0 == "Abrir");
    b.paint();
    b.app.reply(Action::Cancelled);
    ask(&mut b);
    let q = b.app.dialog.as_mut().unwrap();
    assert_eq!(q.text(FIRST), "Grace");
    q.set(FIRST, "Grace H.");
    let (id, folder, name) = asked(&mut b);
    // Without the extension, it gets it.
    assert_eq!(name, "form relleno (3).pdf");
    answer(&mut b, id, Some(folder.join("other")));
    saved(&mut b);
    let v: Vec<_> = read(&folder.join("other.pdf"), &None).unwrap().fields.into_iter().take(2).map(|f| f.value).collect();
    assert_eq!(v, [Value::Text("Grace H.".into()), Value::On(false)]);
    b.app.reply(Action::PdfCopy);
    b.wait();
    assert!(b.app.tabs.len() == 2 && b.app.tabs[1].path == folder.join("other.pdf") && b.app.current == 1);
    // What was typed for a PDF does not go in another one with its name.
    b.app.choose(0);
    std::fs::copy(folder.join("form relleno (2).pdf"), &p).unwrap();
    b.app.reload();
    b.wait();
    ask(&mut b);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(FIRST), "Grace");
}

#[test]
fn a_copy_that_is_not_saved_loses_nothing() {
    use super::super::super::file::After;
    let (d, p, mut b) = opened("pdf-form-copia-mal");
    let before = std::fs::read(&p).unwrap();
    std::fs::write(d.path().join("a.pdf"), b"another").unwrap();
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    let typed_again = |b: &mut Bench, why: &str| {
        let d = b.app.dialog.as_ref().unwrap_or_else(|| panic!("{why}: it is shown again"));
        assert!(d.text(FIRST) == "Grace" && d.note.as_ref().is_some_and(|n| n.contains(why)), "{why}: {:?}", d.note);
        assert!(b.app.prompt.is_none());
    };
    // Without choosing a file; the PDF itself; one that is there, and nobody said to write over it.
    for (to, why) in [(None, "no se ha guardado"), (Some("form.pdf"), "otro archivo"), (Some("a"), "ya existe")] {
        let (id, folder, _) = asked(&mut b);
        // Meanwhile nothing else is done with it, and closing waits.
        b.app.make(Action::PdfForm);
        b.app.reload();
        assert!(b.app.quit().is_none() && b.app.prompt.is_some());
        b.app.reply(Action::PrintEnd(After::Quit, false));
        assert!(answer(&mut b, id, to.map(|f| folder.join(f))).is_none());
        typed_again(&mut b, why);
    }
    // In a folder that is not there.
    let (id, folder, _) = asked(&mut b);
    answer(&mut b, id, Some(folder.join("no/x.pdf")));
    assert!(b.app.quit().is_none());
    b.app.reply(Action::PrintEnd(After::Quit, false));
    assert!(saved(&mut b).is_none());
    typed_again(&mut b, "No se ha guardado");
    // The PDF changes before the copy is made: it would not be the one that was seen.
    let (id, folder, _) = asked(&mut b);
    std::fs::write(&p, b"%PDF-other").unwrap();
    answer(&mut b, id, Some(folder.join("x.pdf")));
    saved(&mut b);
    typed_again(&mut b, "ha cambiado");
    assert_eq!(files(d.path()), ["a.pdf", "form.pdf"]);
    std::fs::write(&p, before).unwrap();
    // A late answer for a tab that is not waiting does nothing.
    answer(&mut b, id, Some(folder.join("x.pdf")));
    assert_eq!(files(d.path()), ["a.pdf", "form.pdf"]);
}

#[test]
fn quitting_waits_for_the_copy() {
    use super::super::super::file::After;
    let (d, _, mut b) = opened("pdf-form-copia-salir");
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    let (id, ..) = asked(&mut b);
    assert!(b.app.quit().is_none());
    b.app.reply(Action::PrintEnd(After::Quit, false));
    let to = d.path().join("x.pdf");
    assert!(answer(&mut b, id, Some(to.clone())).is_none());
    assert_eq!(saved(&mut b), Some(WindowCommand::Quit));
    assert_eq!(name_in(&to), Value::Text("Grace".into()));
}

#[cfg(unix)]
#[test]
fn a_pdf_that_cannot_be_written_only_gives_copies() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path, m: u32| std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
    let (d, p, mut b) = opened("pdf-form-lectura");
    // Whoever may write everywhere sees no difference.
    mode(d.path(), 0o555);
    let all = can_write(d.path());
    mode(d.path(), 0o755);
    if all {
        return;
    }
    for (folder, file) in [(0o755, 0o444), (0o555, 0o644)] {
        mode(&p, file);
        mode(d.path(), folder);
        ask(&mut b);
        b.paint();
        let q = b.app.dialog.as_mut().unwrap();
        assert!(q.content().second_button().is_none());
        q.set(FIRST, "Grace");
        b.app.make(Action::Dialog(Act::Button(HERE)));
        assert!(b.app.dialog.is_some() && !b.app.tabs[0].filling.is_busy());
        let (id, at, _) = asked(&mut b);
        // A folder where nothing can be written is not proposed, and choosing it leaves nothing.
        assert_eq!(at.as_os_str().is_empty(), folder == 0o555);
        answer(&mut b, id, Some(d.path().join("x.pdf")));
        saved(&mut b);
        mode(d.path(), 0o755);
        if folder == 0o555 {
            assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.as_ref().is_some_and(|n| n.contains("permiso"))));
            assert_eq!(files(d.path()), ["form.pdf"]);
        } else {
            assert_eq!(name_in(&d.path().join("x.pdf")), Value::Text("Grace".into()));
            std::fs::remove_file(d.path().join("x.pdf")).unwrap();
            b.app.reply(Action::Cancelled);
        }
    }
}

#[test]
fn the_keyboard_gets_to_the_second_button() {
    let (_d, p, mut b) = opened("pdf-form-tecla");
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    // Back from the first field: Cancel is between them.
    for _ in 0..2 {
        b.app.key(Key::Tab, Mods { shift: true, ..Default::default() }, None);
        b.paint();
    }
    assert_eq!(b.app.dialog.as_ref().unwrap().focus, HERE);
    b.app.key(Key::Char(' '), Mods::default(), Some(" "));
    assert!(b.app.dialog.is_none());
    saved(&mut b);
    assert_eq!(name_in(&p), Value::Text("Grace".into()));
}

#[test]
fn a_protected_form_is_filled_in_if_it_may_be() {
    let d = testdir::TempDir::new("pdf-form-cifrado");
    let way = pdf_import::hostile::WAYS[6];
    let open = |name: &str, user: &str, p: i32| {
        let path = d.path().join(name);
        std::fs::write(&path, pdf_import::hostile::protected(&pdf_import::hostile::form(), way, [user, "dueña"], p)).unwrap();
        let mut b = Bench::new();
        b.app.open(path.clone());
        b.wait();
        (path, b)
    };
    // Its permissions do not let it: it is not offered, and it is told if asked for.
    let (path, mut b) = open("no.pdf", "", !(1 << 5 | 1 << 8));
    assert!(b.app.tabs[0].note.as_deref().is_none_or(|n| !n.contains("formulario")), "{:?}", b.app.tabs[0].note);
    let before = std::fs::read(&path).unwrap();
    ask(&mut b);
    assert!(b.app.dialog.is_none() && b.app.tabs[0].note.as_deref() == Some("Los permisos del PDF no dejan rellenar el formulario"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
    // Without a password to open it, a copy.
    let (path, mut b) = open("sin.pdf", "", !(1 << 5));
    assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.contains("formulario")));
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    let (id, folder, name) = asked(&mut b);
    answer(&mut b, id, Some(folder.join(&name)));
    saved(&mut b);
    assert_eq!(name_in(&folder.join(&name)), Value::Text("Grace".into()));
    assert_eq!(name_in(&path), Value::Text("Ada Lovelace".into()));
    // With one, in the PDF itself, that is read again with it.
    let (path, mut b) = open("con.pdf", "clave", -4);
    b.app.dialog.as_mut().expect("it asks for the password").set(super::super::super::password::FIELD, "clave");
    b.app.make(Action::Dialog(Act::Accept));
    b.wait();
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "Grace");
    b.app.make(Action::Dialog(Act::Button(HERE)));
    saved(&mut b);
    b.wait();
    assert!(matches!(b.app.tabs[0].view, View::Slides(_)) && b.app.dialog.is_none());
    let key = b.app.tabs[0].password.clone();
    assert_eq!(read(&path, &key).unwrap().fields[0].value, Value::Text("Grace".into()));
    assert!(read(&path, &None).is_err());
}

/// A PDF made here with a date, normal and as an archive: what is typed is written as it says.
#[test]
fn dates_are_written_as_the_form_says() {
    let ns = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let body = "<w:p><w:sdt><w:sdtPr><w:alias w:val=\"Alta\"/><w:date><w:dateFormat w:val=\"dd/MM/yyyy\"/><w:lid w:val=\"es-ES\"/></w:date></w:sdtPr><w:sdtContent><w:r><w:t>05/03/2026</w:t></w:r></w:sdtContent></w:sdt></w:p>";
    let mut q = document::blank::template();
    q.set("word/document.xml", format!("<w:document {ns}><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    let e = document::edit::Editor::from_package(q).unwrap();
    let pages = layout::layout(&e.doc, &mut render::Fonts::default());
    let op = |archive| pdf::Options { forms: std::sync::Arc::new(pdf::forms::from_fields(&e.all_forms(), &pages)), archive, ..Default::default() };
    let made = |archive| pdf::create_with(&pages, &op(archive), &Default::default()).unwrap();
    let archive = forms::read(&made(true), None).unwrap();
    assert!(!archive.scripts && archive.fields[0].date.is_none() && archive.fields[0].value == Value::Text("05/03/2026".into()));
    let d = testdir::TempDir::new("pdf-form-date");
    let p = d.path().join("form.pdf");
    std::fs::write(&p, made(false)).unwrap();
    let form = read(&p, &None).unwrap();
    assert!(!form.scripts && form.fields[0].date.as_deref() == Some("dd/mm/yyyy"), "{form:?}");
    assert_eq!(form.fields[0].label, "Alta (dd/mm/yyyy)");
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    ask(&mut b);
    b.app.dialog.as_mut().unwrap().set(FIRST, "31/2/2026");
    b.app.make(Action::Dialog(Act::Button(HERE)));
    let note = b.app.dialog.as_ref().and_then(|d| d.note.clone());
    assert!(note.as_deref().is_some_and(|n| n.contains("31/12/2026")), "{note:?}");
    b.app.dialog.as_mut().unwrap().set(FIRST, "1-4-27");
    b.app.make(Action::Dialog(Act::Button(HERE)));
    b.wait_for(|e| matches!(e, Event::PdfForm(..)));
    b.wait();
    assert_eq!(read(&p, &None).unwrap().fields[0].value, Value::Text("01/04/2027".into()));
}
