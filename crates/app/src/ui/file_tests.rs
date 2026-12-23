//! Files that are not as one would like: gone, empty, that cannot be written, or open somewhere else.
use super::tests::Bench;
use super::*;

fn answers(b: &Bench) -> Vec<Action> {
    b.app.prompt.as_ref().map(|p| p.buttons.iter().map(|x| x.1).collect()).unwrap_or_default()
}
fn edited(b: &mut Bench) {
    for c in ["7", "8"] {
        b.app.key(Key::Char(c.chars().next().unwrap()), Mods::default(), Some(c));
    }
    b.app.key(Key::Enter, Mods::default(), None);
    b.paint();
}
/// Files of each kind that is edited, made by the program.
fn samples(d: &testdir::TempDir) -> Vec<PathBuf> {
    let new: [(&str, fn(&mut App)); 5] = [("a.docx", App::new_document), ("a.odt", App::new_document), ("a.xlsx", App::new_workbook), ("a.ods", App::new_workbook), ("a.pptx", App::new_presentation)];
    new.into_iter()
        .map(|(name, make)| {
            let mut b = Bench::new();
            make(&mut b.app);
            b.wait();
            let (id, p) = (b.app.tabs[0].id, d.join(name));
            b.app.save_to(id, p.clone());
            assert!(p.exists(), "{name}: {:?}", b.app.tabs[0].note);
            p
        })
        .collect()
}

/// An attachment that the mail program deletes, or a file renamed meanwhile.
#[test]
#[cfg(unix)]
fn a_file_that_goes_away_after_opening_can_still_be_edited_and_saved() {
    let d = testdir::TempDir::new("file-gone");
    let mut files = samples(&d);
    files.push(d.join("a.csv"));
    std::fs::write(&files[5], "a;b\n1;2\n").unwrap();
    for p in files {
        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        std::fs::rename(&p, d.join("elsewhere")).unwrap();
        assert!(b.app.load_editing(), "{p:?}: {:?}", b.app.tabs[0].note);
        if !matches!(b.app.view(), Some(View::Slides(_))) {
            edited(&mut b);
            assert!(b.app.tabs[0].is_modified(), "{p:?}");
        }
        let (id, to) = (b.app.tabs[0].id, d.join("saved").with_extension(p.extension().unwrap()));
        b.app.save_to(id, to.clone());
        if b.app.prompt.is_some() || !to.exists() {
            // What a CSV leaves out is asked first.
            b.app.write_to(to.clone());
        }
        assert!(to.exists(), "{p:?}: {:?}", b.app.tabs[0].note);
    }
    // Another file in its place is not the one that was read.
    let p = samples(&d).remove(0);
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    std::fs::rename(d.join("a.odt"), &p).unwrap();
    assert!(!b.app.load_editing());
}

#[test]
fn a_save_that_fails_is_asked_about() {
    let d = testdir::TempDir::new("file-fails");
    let p = samples(&d).remove(0);
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    edited(&mut b);
    let before = std::fs::read(&p).unwrap();
    let mut m = std::fs::metadata(&p).unwrap().permissions();
    let free = m.clone();
    m.set_readonly(true);
    std::fs::set_permissions(&p, m).unwrap();
    b.app.make(Action::Save);
    assert_eq!(answers(&b), [Action::SaveAs, Action::Save, Action::Cancelled]);
    assert_eq!(b.app.prompt.as_ref().unwrap().detail, "el archivo es de solo lectura");
    assert!(b.app.tabs[0].is_modified());
    assert_eq!(std::fs::read(&p).unwrap(), before);
    // Told on opening it, too.
    let mut c = Bench::new();
    c.app.open(p.clone());
    c.wait();
    assert_eq!(c.app.tabs[0].note.as_deref(), Some("Archivo de solo lectura: para guardar cambios usa Guardar como"));
    // Trying again once it can be written.
    std::fs::set_permissions(&p, free).unwrap();
    b.app.reply(Action::Save);
    assert!(b.app.prompt.is_none() && !b.app.tabs[0].is_modified(), "{:?}", b.app.tabs[0].note);
    assert_ne!(std::fs::read(&p).unwrap(), before);
    // To a folder that is not there there is nothing to try again.
    let id = b.app.tabs[0].id;
    b.app.save_to(id, d.join("no").join("a.docx"));
    assert_eq!(answers(&b), [Action::SaveAs, Action::Cancelled]);
}

/// Somebody else saves it while it could not be written here.
#[test]
fn trying_again_looks_at_the_file() {
    let d = testdir::TempDir::new("file-again");
    let p = samples(&d).remove(0);
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    edited(&mut b);
    let theirs = [std::fs::read(&p).unwrap(), b"theirs".to_vec()].concat();
    let free = std::fs::metadata(&p).unwrap().permissions();
    let mut m = free.clone();
    m.set_readonly(true);
    std::fs::set_permissions(&p, m).unwrap();
    b.app.make(Action::Save);
    assert!(b.app.prompt.is_some());
    std::fs::set_permissions(&p, free).unwrap();
    std::fs::write(&p, &theirs).unwrap();
    b.app.reply(answers(&b)[1]);
    assert_eq!(std::fs::read(&p).unwrap(), theirs);
    assert_eq!(b.app.prompt.as_ref().unwrap().text, "Otro programa ha cambiado el archivo");
    // Enter does not write over it either.
    assert_eq!(answers(&b), [Action::SaveAs, Action::Overwrite, Action::Cancelled]);
    b.app.key(Key::Enter, Mods::default(), None);
    assert_eq!(std::fs::read(&p).unwrap(), theirs);
}

#[test]
fn a_file_that_libreoffice_has_open_is_told() {
    let d = testdir::TempDir::new("file-shared");
    let p = samples(&d).remove(1);
    let lock = d.join(".~lock.a.odt#");
    std::fs::write(&lock, ",ana,pc1,23.12.2026 11:03,file:///home/ana/x;").unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("LibreOffice tiene abierto este archivo (ana, pc1)"));
    edited(&mut b);
    let before = std::fs::read(&p).unwrap();
    b.app.make(Action::Save);
    assert_eq!(answers(&b), [Action::SaveAs, Action::Overwrite, Action::Cancelled]);
    assert_eq!(std::fs::read(&p).unwrap(), before);
    b.app.reply(Action::Overwrite);
    assert_ne!(std::fs::read(&p).unwrap(), before);
    // Once is enough.
    edited(&mut b);
    b.app.make(Action::Save);
    assert!(b.app.prompt.is_none() && !b.app.tabs[0].is_modified());
    assert!(lock.exists());
    // Another file, chosen in Save As: asked every time, before writing.
    let to = d.join("b.odt");
    std::fs::write(&to, "theirs").unwrap();
    std::fs::write(d.join(".~lock.b.odt#"), ",eva,pc2,,;").unwrap();
    let id = b.app.tabs[0].id;
    for _ in 0..2 {
        b.app.handle_event(Event::Save(id, Some(to.clone())));
        assert!(b.app.prompt.as_ref().unwrap().text.contains("eva, pc2"));
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(b.app.prompt.is_none() && std::fs::read(&to).unwrap() == b"theirs");
    }
    b.app.handle_event(Event::Save(id, Some(to.clone())));
    b.app.reply(answers(&b)[1]);
    assert!(b.app.prompt.is_none() && b.app.tabs[0].path == to, "{:?}", b.app.tabs[0].note);
    assert_ne!(std::fs::read(&to).unwrap(), b"theirs");
}

#[test]
fn empty_files_open_as_new_ones() {
    let d = testdir::TempDir::new("file-empty");
    for name in ["a.doc", "a.rtf", "a.xls", "a.ppt", "a.ppsx", "a.odt"] {
        let p = d.join(name);
        std::fs::write(&p, "").unwrap();
        let mut b = Bench::new();
        b.app.open(p);
        b.wait();
        assert!(matches!(b.app.view(), Some(View::Word(_) | View::Sheet(_) | View::Slides(_))), "{name}");
    }
    for name in ["a.pdf", "a.zzz"] {
        let p = d.join(name);
        std::fs::write(&p, "").unwrap();
        let mut b = Bench::new();
        b.app.open(p);
        b.wait();
        assert!(matches!(b.app.view(), Some(View::Error(e)) if e == "El archivo está vacío."), "{name}");
    }
}
