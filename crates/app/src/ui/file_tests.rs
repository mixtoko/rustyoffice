//! Files that are not as one would like: gone, empty, that cannot be written, or open somewhere else.
use super::tests::Bench;
use super::*;
use ooxml::Package;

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

/// A download that stopped: what came is seen, and the file stays as it is.
#[test]
fn a_file_that_is_cut_is_read_and_not_written_over() {
    let d = testdir::TempDir::new("file-cut");
    for p in samples(&d) {
        let whole = std::fs::read(&p).unwrap();
        // Without the list of its parts, which is at the end.
        let cut = whole[..whole.windows(4).position(|w| w == b"PK\x01\x02").unwrap()].to_vec();
        assert!(cut.len() < whole.len());
        std::fs::write(&p, &cut).unwrap();
        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        assert!(b.app.tabs[0].is_cut(), "{p:?}: {:?}", b.app.tabs[0].warnings);
        assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains("cortado")));
        assert!(!b.app.tabs[0].is_modified() && b.app.load_editing(), "{p:?}: {:?}", b.app.tabs[0].note);
        if !matches!(b.app.view(), Some(View::Slides(_))) {
            edited(&mut b);
        }
        assert!(matches!(b.app.save(After::Nothing), Some(WindowCommand::SaveAs { .. })), "{p:?}");
        // Not even choosing it, or saying that yes.
        let id = b.app.tabs[0].id;
        b.app.save_to(id, p.clone());
        b.app.write_to(p.clone());
        b.app.overwrite();
        assert_eq!(std::fs::read(&p).unwrap(), cut, "{p:?}");
        let to = d.join("again").with_extension(p.extension().unwrap());
        b.app.save_to(id, to.clone());
        assert!(Package::open(&to).is_ok() && !b.app.tabs[0].is_cut(), "{p:?}: {:?}", b.app.tabs[0].note);
    }
    // Nothing of use in it: it is said, as before.
    let p = d.join("bad.docx");
    std::fs::write(&p, b"PK\x03\x04 and nothing else that can be read").unwrap();
    let mut b = Bench::new();
    b.app.open(p);
    b.wait();
    assert!(!matches!(b.app.tabs[0].view, View::Word(_)));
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
    assert_eq!(b.app.prompt.as_ref().unwrap().detail, "El archivo es de solo lectura");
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
        assert!(matches!(b.app.view(), Some(View::Error(e)) if e.starts_with("El archivo está vacío")), "{name}");
    }
}

/// A new document saved as a text, a page or a CSV is that file from then on.
#[test]
fn a_new_document_becomes_the_text_file_it_is_saved_as() {
    let d = testdir::TempDir::new("file-becomes");
    for (name, new) in [("a.txt", App::new_document as fn(&mut App)), ("a.md", App::new_document), ("a.html", App::new_document), ("a.rtf", App::new_document), ("a.csv", App::new_workbook), ("a.tsv", App::new_workbook)] {
        let p = d.join(name);
        let mut b = Bench::new();
        new(&mut b.app);
        b.wait();
        edited(&mut b);
        let id = b.app.tabs[0].id;
        b.app.save_to(id, p.clone());
        let t = &b.app.tabs[0];
        assert!(b.app.prompt.is_none() && t.path == p && t.title == name && !t.is_modified(), "{name}: {:?} {:?}", t.note, b.app.prompt.as_ref().map(|p| &p.detail));
        let before = std::fs::read(&p).unwrap();
        // Saved again, twice, with nothing to ask.
        for _ in 0..2 {
            edited(&mut b);
            assert!(b.app.tabs[0].is_modified());
            assert!(b.app.make(Action::Save).is_none() && b.app.prompt.is_none(), "{name}");
            assert!(!b.app.tabs[0].is_modified(), "{name}: {:?}", b.app.tabs[0].note);
        }
        let after = std::fs::read(&p).unwrap();
        assert!(after.len() > before.len(), "{name}");
        // And it is read back.
        let mut c = Bench::new();
        c.app.open(p.clone());
        c.wait();
        assert!(matches!(c.app.view(), Some(View::Word(_) | View::Sheet(_))), "{name}");
        // An RTF that was opened is written over too, when nothing in it is lost.
        if name == "a.rtf" {
            edited(&mut c);
            assert!(c.app.make(Action::Save).is_none() && c.app.prompt.is_none());
            assert!(!c.app.tabs[0].is_modified() && std::fs::read(&p).unwrap().len() > after.len());
        }
    }
}

#[test]
fn what_a_text_file_does_not_keep_is_said_before() {
    let d = testdir::TempDir::new("file-becomes-less");
    let p = d.join("a.txt");
    let mut b = Bench::new();
    b.app.new_document();
    b.wait();
    edited(&mut b);
    b.app.make(Action::Bold);
    edited(&mut b);
    let i = b.app.current;
    let id = b.app.tabs[i].id;
    b.app.save_to(id, p.clone());
    let q = b.app.prompt.as_ref().unwrap();
    assert!(q.detail.contains("sin formato") && !p.exists(), "{}", q.detail);
    b.app.reply(Action::Cancelled);
    assert!(b.app.tabs[i].is_modified() && b.app.tabs[i].path.as_os_str().is_empty());
    b.app.save_to(id, p.clone());
    b.app.reply(answers(&b)[1]);
    assert!(p.exists() && b.app.tabs[i].path == p && !b.app.tabs[i].is_modified());
    // A workbook with more sheets than fit is still another thing: a copy.
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    edited(&mut b);
    b.app.make(Action::NewSheet);
    let (id, p) = (b.app.tabs[0].id, d.join("b.csv"));
    b.app.save_to(id, p.clone());
    assert!(p.exists() && b.app.tabs[0].path.as_os_str().is_empty() && b.app.tabs[0].is_modified());
}

/// Whoever else opens a file that is being edited sees it: from the first change until it is closed.
#[test]
fn a_file_being_edited_is_told_to_the_others() {
    let d = testdir::TempDir::new("file-told");
    let there = |name: &str, on: bool| {
        let lock = crate::file_lock::beside(&d.join(name)).unwrap();
        let start = std::time::Instant::now();
        while lock.exists() != on {
            assert!(start.elapsed().as_secs() < 20, "{name} {on}");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    };
    samples(&d);
    let mut b = Bench::new();
    b.app.open(d.join("a.docx"));
    b.wait();
    b.app.say_edited();
    // Looking at it is not editing it, not even for the thread that writes them.
    b.app.open(d.join("a.odt"));
    b.wait();
    edited(&mut b);
    b.app.say_edited();
    there("a.odt", true);
    assert!(!crate::file_lock::beside(&d.join("a.docx")).unwrap().exists());
    // It is ours: nothing is said on saving, and it stays.
    assert!(b.app.make(Action::Save).is_none() && b.app.prompt.is_none() && b.app.tabs[b.app.current].note.as_deref() == Some("Guardado"));
    there("a.odt", true);
    // With another name, it is the other one.
    let id = b.app.tabs[b.app.current].id;
    b.app.save_to(id, d.join("c.odt"));
    there("a.odt", false);
    edited(&mut b);
    b.app.say_edited();
    there("c.odt", true);
    assert!(b.app.make(Action::Save).is_none());
    b.app.close(b.app.current);
    there("c.odt", false);
}

/// The command line has nobody to answer: it writes the file.
#[test]
fn converting_a_document_without_a_file_asks_nothing() {
    let d = testdir::TempDir::new("file-convert-unasked");
    for ext in ["txt", "md", "html", "rtf"] {
        let p = d.join(&format!("a.{ext}"));
        let mut b = Bench::new();
        b.app.new_document();
        b.wait();
        edited(&mut b);
        b.app.make(Action::Bold);
        edited(&mut b);
        b.app.convert_to(&p).unwrap();
        assert!(p.exists() && b.app.prompt.is_none(), "{ext}");
    }
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "=1+1".into())])).unwrap();
    let p = d.join("a.csv");
    b.app.convert_to(&p).unwrap();
    assert_eq!(std::fs::read_to_string(&p).unwrap().trim_start_matches('\u{feff}').trim(), "2");
}

/// What is seen of a number may be less than what there is: a workbook that is left in a CSV leaves all of it,
/// from the first time, in the file the later ones go on with.
#[test]
fn a_new_workbook_leaves_whole_numbers_in_its_csv() {
    let d = testdir::TempDir::new("file-whole-numbers");
    let write = |b: &mut Bench, r: u32, s: &str| b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(r, 0, s.into())])).unwrap();
    for (name, sep) in [("a.csv", ";"), ("a.tsv", "\t")] {
        let p = d.join(name);
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        write(&mut b, 0, "3,14159265358979");
        write(&mut b, 1, "'007");
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 1, "1234,56".into())])).unwrap();
        b.app.sheet_view().unwrap().go_to_cell(0, 1);
        b.app.make(Action::Decimals(-1));
        b.app.make(Action::Decimals(-1));
        let id = b.app.tabs[0].id;
        b.app.save_to(id, p.clone());
        assert!(b.app.tabs[0].path == p && !b.app.tabs[0].is_modified());
        let read = || std::fs::read_to_string(&p).unwrap().trim_start_matches('\u{feff}').to_string();
        let first = read();
        assert!(first.contains("3,14159265358979") && first.contains("1234,56") && first.contains(&format!("007{sep}")), "{first}");
        write(&mut b, 2, "z");
        b.app.make(Action::Save);
        assert_eq!(read(), format!("{first}z{sep}\r\n"));
    }
}

/// What is added later and does not go in the file is asked about on saving again, once for each thing.
#[test]
fn what_a_text_file_loses_later_is_asked_too() {
    let d = testdir::TempDir::new("file-loses-later");
    let equation = |b: &mut Bench| {
        b.app.make(Action::Equation);
        b.app.make(Action::EquationPiece(0));
        b.app.key(Key::Char('x'), Mods::default(), Some("x"));
        b.paint();
        b.app.key(Key::Enter, Mods::default(), None);
    };
    for name in ["a.rtf", "a.txt", "a.md", "a.html"] {
        let p = d.join(name);
        let mut b = Bench::new();
        b.app.new_document();
        b.wait();
        edited(&mut b);
        let id = b.app.tabs[0].id;
        b.app.save_to(id, p.clone());
        assert!(b.app.prompt.is_none() && b.app.tabs[0].path == p, "{name}");
        let before = std::fs::read(&p).unwrap();
        // An RTF keeps the equations: a chart, only as a picture.
        if name == "a.rtf" {
            b.app.make(Action::Dialog(crate::ui::dialog::Act::Open(crate::ui::dialog::Open::NewChart)));
            b.app.dialog_action(crate::ui::dialog::Act::Accept);
            assert!(b.app.dialog.is_none());
        } else {
            equation(&mut b);
        }
        b.app.make(Action::Save);
        let q = b.app.prompt.as_ref().unwrap_or_else(|| panic!("{name}"));
        assert!(!q.detail.is_empty() && std::fs::read(&p).unwrap() == before && b.app.tabs[0].is_modified(), "{name}");
        // Given up: it is asked again, and closing goes on only once it is answered.
        b.app.reply(Action::Cancelled);
        b.app.make(Action::Save);
        b.app.reply(answers(&b)[1]);
        assert!(b.app.prompt.is_none() && !b.app.tabs[0].is_modified() && b.app.tabs[0].path == p, "{name}");
        assert_eq!(b.app.tabs[0].note.as_deref(), Some("Guardado"), "{name}");
        // The same again is known.
        edited(&mut b);
        b.app.make(Action::Save);
        assert!(b.app.prompt.is_none() && !b.app.tabs[0].is_modified(), "{name}");
        // What is written is what there is now, not what was looked at before.
        let after = std::fs::read(&p).unwrap();
        edited(&mut b);
        b.app.make(Action::Save);
        assert!(std::fs::read(&p).unwrap().len() > after.len(), "{name}");
    }
    // One that was opened, and that is saved with another name.
    let p = d.join("b.txt");
    std::fs::write(&p, "hola\n").unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    edited(&mut b);
    b.app.make(Action::Save);
    assert!(b.app.prompt.is_none() && !b.app.tabs[0].is_modified());
    equation(&mut b);
    let id = b.app.tabs[0].id;
    b.app.save_to(id, d.join("c.txt"));
    assert!(b.app.prompt.is_some() && !d.join("c.txt").exists());
    b.app.reply(answers(&b)[1]);
    assert!(b.app.tabs[0].path == d.join("c.txt") && !b.app.tabs[0].is_modified());
    // The command line has nobody to ask, and says it.
    equation(&mut b);
    b.app.tabs[0].told = Default::default();
    let lost = b.app.convert_to(&d.join("e.txt")).unwrap();
    assert!(!lost.is_empty() && b.app.prompt.is_none() && d.join("e.txt").exists());
}

/// 0.5.0 and 0.5.1 wrote twice the attribute of the sheet in front in the workbooks of LibreOffice: it
/// shows that sheet empty. Opening one says so, and saving it, although nothing has changed, mends it.
#[test]
fn saving_mends_a_workbook_with_an_attribute_twice() {
    let d = testdir::TempDir::new("mend-sheet");
    let p = d.join("a.xlsx");
    let sheet = "xl/worksheets/sheet1.xml";
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    edited(&mut b);
    let id = b.app.tabs[0].id;
    b.app.save_to(id, p.clone());
    let mut q = ooxml::Package::from_bytes(std::fs::read(&p).unwrap()).unwrap();
    let x = String::from_utf8(q.part(sheet).unwrap()).unwrap();
    let x = x.replacen("tabSelected=\"1\"", "", 1).replacen("<sheetView ", "<sheetView tabSelected=\"1\" showZeros=\"true\" tabSelected=\"false\" ", 1);
    assert_eq!(x.matches("tabSelected").count(), 2);
    q.set(sheet, x.into_bytes());
    let damaged = q.write().unwrap();
    assert!(!testdir::package::problems(&damaged).is_empty());
    std::fs::write(&p, &damaged).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert_eq!(b.app.tabs[0].warnings, [::spreadsheet::DAMAGED]);
    b.app.make(Action::Save);
    assert!(b.app.tabs[0].warnings.is_empty() && b.app.prompt.is_none(), "{:?}", b.app.tabs[0].note);
    let saved = std::fs::read(&p).unwrap();
    testdir::package::check("mended", &saved);
    let text = String::from_utf8(ooxml::Package::from_bytes(saved).unwrap().part(sheet).unwrap()).unwrap();
    assert!(text.contains("tabSelected=\"1\"") && text.contains("showZeros=\"true\"") && text.contains("78"));
    b.app.make(Action::Save);
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("No hay cambios que guardar"));
}

/// An ODS that versions 0.5.0 to 0.7.0 wrote broken is read whole, and saving it mends it. One
/// that is missing something says so, and is not written over.
#[test]
fn a_broken_ods_is_mended_or_left_alone() {
    let d = testdir::TempDir::new("mend-ods");
    let p = d.join("a.ods");
    std::fs::write(&p, include_bytes!("../../../odf/tests/fixtures/groups.ods")).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert_eq!(b.app.tabs[0].warnings, [odf::sheets::MENDED]);
    b.app.make(Action::Save);
    b.wait();
    assert!(b.app.prompt.is_none(), "{:?}", b.app.tabs[0].note);
    let saved = std::fs::read(&p).unwrap();
    testdir::package::check("mended", &saved);
    assert!(odf::sheets::to_xlsx(&saved).unwrap().warnings.is_empty());

    let p = d.join("b.ods");
    let mut q = ooxml::Package::from_bytes(saved).unwrap();
    let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    q.set("content.xml", x.replacen("</table:table-row>", "</table:table-row></table:table-row-group>", 1).into_bytes());
    let cut = q.write().unwrap();
    std::fs::write(&p, &cut).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert_eq!(b.app.tabs[0].warnings, [odf::sheets::CUT]);
    assert!(!b.app.can_edit());
    b.app.make(Action::Save);
    b.wait();
    assert_eq!(std::fs::read(&p).unwrap(), cut);
}

/// A text or some slides that end too soon say so and are left alone, packed or flat.
#[test]
fn a_text_or_slides_cut_short_are_left_alone() {
    let d = testdir::TempDir::new("cut-short");
    let docx = {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), "one\ntwo", &[]).unwrap();
        e.bytes().unwrap()
    };
    let text = odf::text::from_docx(&docx).unwrap().bytes;
    let slides = presentation::edit::Editor::blank().bytes().unwrap();
    let (deck, drawing) = (odf::slides::from_pptx(&slides).unwrap().bytes, odf::slides::from_pptx_drawing(&slides).unwrap().bytes);
    for (n, whole, part, end) in [
        ("a.odt", text, "content.xml", "</text:p>"),
        ("a.odp", deck, "content.xml", "</draw:page>"),
        ("a.odg", drawing, "content.xml", "</draw:page>"),
        ("a.docx", docx, "word/document.xml", "</w:p>"),
        ("a.pptx", slides, "ppt/slides/slide1.xml", "</p:sp>"),
    ] {
        let mut q = ooxml::Package::from_bytes(whole).unwrap();
        let x = String::from_utf8(q.part(part).unwrap()).unwrap();
        assert!(x.contains(end), "{n}");
        // Those of the formats of Office are read by the names of what they close.
        let closes = match n {
            "a.docx" => "</w:body></w:document>".into(),
            "a.pptx" => "</p:spTree></p:cSld></p:sld>".into(),
            _ => "</office:text>".repeat(3),
        };
        let x = x.replacen(end, &format!("{end}{closes}"), 1).into_bytes();
        q.set(part, x);
        let cut = q.write().unwrap();
        let p = d.join(n);
        std::fs::write(&p, &cut).unwrap();
        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        assert!(b.app.tabs[0].warnings.iter().any(|w| w == odf::CUT), "{n}: {:?}", b.app.tabs[0].warnings);
        assert!(!b.app.can_edit(), "{n}");
        b.app.make(Action::Save);
        b.wait();
        assert_eq!(std::fs::read(&p).unwrap(), cut, "{n}");
    }
}

/// A CSV with more than what a sheet takes is seen, but what is not there would be lost on saving it.
#[test]
fn a_csv_that_does_not_fit_stays_as_it_is() {
    let d = testdir::TempDir::new("csv-cut");
    let wide = |n: usize| format!("{}end\n1;2\n", "1;".repeat(n));
    // The second one is asked about, as its lines have different separators.
    for (n, text, fits) in [("a.csv", wide(17_000), false), ("b.csv", wide(17_000) + "a;b,c\n1,2;3\n\"x;y\n", false), ("c.csv", wide(300), true)] {
        let p = d.join(n);
        std::fs::write(&p, &text).unwrap();
        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        b.app.accept_csv();
        b.wait();
        assert!(matches!(b.app.tabs[0].view, View::Sheet(_)), "{n}");
        assert_eq!(b.app.can_edit(), fits, "{n}");
        edited(&mut b);
        b.app.make(Action::Save);
        b.wait();
        assert_eq!(std::fs::read_to_string(&p).unwrap() == text, !fits, "{n}");
        let to = d.join(format!("{n}.xlsx"));
        assert_eq!(crate::convert(&p, &to, false).is_ok(), fits, "{n}");
        assert_eq!(to.exists(), fits, "{n}");
    }
}

/// What was said of a format is not known of another one that loses the same.
#[test]
fn what_is_lost_is_said_again_in_another_format() {
    let d = testdir::TempDir::new("file-loses-again");
    let docx = {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), "hola", &[]).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
        // One of two paragraphs: neither of them has it.
        q.set("word/document.xml", x.replacen("</w:p>", "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> BARCODE 123 </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>ayer</w:t></w:r></w:p><w:p><w:r><w:t>y hoy</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>", 1).into_bytes());
        q.write().unwrap()
    };
    let mut b = Bench::new();
    std::fs::write(d.join("t.docx"), &docx).unwrap();
    b.app.from_template(&d.join("t.docx"));
    b.wait();
    edited(&mut b);
    let id = b.app.tabs[0].id;
    b.app.save_to(id, d.join("a.rtf"));
    let lost = b.app.prompt.as_ref().unwrap().detail.clone();
    assert!(lost.contains("campos"), "{lost}");
    b.app.reply(answers(&b)[1]);
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("Guardado"));
    b.app.save_to(id, d.join("a.odt"));
    let note = b.app.tabs[0].note.clone().unwrap();
    assert!(b.app.tabs[0].path == d.join("a.odt") && note.contains("puede faltar") && note.contains("campos"), "{note}");
    assert!(b.app.tabs[0].told.lost.is_empty());
}

/// 0.3.0 to 0.7.0 wrote the animations of a slide before its transition. Opening one says so, and saving it,
/// although nothing has changed, mends it.
#[test]
fn saving_mends_a_presentation_with_the_animations_out_of_order() {
    use ::presentation::{animation::Effect, edit::{mend::DAMAGED, Editor}, transition::{Direction, Kind, Transition}};
    let d = testdir::TempDir::new("mend-slides");
    let (p, slide) = (d.join("a.pptx"), "ppt/slides/slide1.xml");
    let mut e = Editor::blank();
    e.set_transition(0, Transition { kind: Kind::Push, dir: Direction::Left, ms: 700 }).unwrap();
    let id = e.insert_shape(0, 0, [10., 10., 50., 50.]).unwrap();
    e.set_effect(0, &[id], Some((Effect::Appear, false))).unwrap();
    let good = e.bytes().unwrap();
    let mut q = ooxml::Package::from_bytes(good.clone()).unwrap();
    let text = |q: &mut ooxml::Package| String::from_utf8(q.part(slide).unwrap()).unwrap();
    let x = text(&mut q);
    let (a, b, end) = (x.find("<mc:AlternateContent").unwrap(), x.find("<p:timing>").unwrap(), x.find("</p:timing>").unwrap() + "</p:timing>".len());
    q.set(slide, [&x[..a], &x[b..end], &x[a..b], &x[end..]].concat().into_bytes());
    std::fs::write(&p, q.write().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    assert_eq!(b.app.tabs[0].warnings, [DAMAGED]);
    b.app.make(Action::Save);
    b.wait();
    assert!(b.app.tabs[0].warnings.is_empty() && b.app.prompt.is_none(), "{:?}", b.app.tabs[0].note);
    let saved = std::fs::read(&p).unwrap();
    testdir::package::check("mended", &saved);
    assert_eq!(text(&mut ooxml::Package::from_bytes(saved).unwrap()), x);
    b.app.make(Action::Save);
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("No hay cambios que guardar"));
}

/// The copy of what there was: the last one, or the first if it is saved on its own.
#[test]
fn what_there_was_is_kept_beside() {
    let d = testdir::TempDir::new("kept-beside");
    let (p, bak) = (d.join("a.odt"), d.join("a.odt.bak"));
    let read = |p: &Path| std::fs::read(p).unwrap();
    // There is nothing to keep yet.
    file::write_over(&p, b"1", file::Keep::Always).unwrap();
    assert!(!bak.exists());
    for (what, keep, kept) in [("2", file::Keep::Once, "1"), ("3", file::Keep::Once, "1"), ("4", file::Keep::Always, "3"), ("5", file::Keep::No, "3"), ("6", file::Keep::Always, "5")] {
        file::write_over(&p, what.as_bytes(), keep).unwrap();
        assert_eq!((read(&p), read(&bak)), (what.into(), kept.into()));
    }
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2, "nothing else is left");
}
#[test]
fn new_ones_in_the_format_that_was_chosen() {
    for (new, office, open) in [(App::new_document as fn(&mut App), "docx", "odt"), (App::new_workbook, "xlsx", "ods"), (App::new_presentation, "pptx", "odp"), (App::new_drawing, "odg", "odg")] {
        let mut b = Bench::new();
        new(&mut b.app);
        b.wait();
        let p = b.app.tabs.last_mut().unwrap();
        assert!(file::suggested(p, false).0.ends_with(&format!(".{office}")) && file::suggested(p, true).0.ends_with(&format!(".{open}")));
        // Those that have a file go on as they are.
        p.path = format!("/x/a.{office}").into();
        assert!(file::suggested(p, true).0.ends_with(&format!(".{office}")));
    }
}

/// Every extension that can be asked for gives a file that is what it says, and the document goes on in it.
#[test]
fn each_extension_is_what_it_says() {
    let d = testdir::TempDir::new("save-as-each");
    let cases: [(fn(&mut App), &[&str], &str); 4] = [
        (App::new_document, crate::formats::TEXT_EXTS, "docx"),
        (App::new_workbook, crate::formats::SHEET_EXTS, "xlsx"),
        (|a| a.new_presentation(), crate::formats::SLIDES_EXTS, "pptx"),
        (|a| a.new_drawing(), crate::formats::DRAWING_EXTS, "odg"),
    ];
    for (new, exts, first) in cases {
        for e in exts.iter().filter(|e| **e != "epub") {
            let mut b = Bench::new();
            new(&mut b.app);
            let id = b.app.tabs[0].id;
            let f = d.join(format!("{first}-acta.{e}"));
            b.app.save_to(id, f.clone());
            assert!(b.app.tabs[0].path == f && !b.app.tabs[0].is_modified(), "{e}: {:?}", b.app.tabs[0].note);
            let bytes = std::fs::read(&f).unwrap();
            let mut lost = vec![];
            assert_eq!(crate::said_kind::as_named(&f, Path::new(""), bytes.clone(), &mut lost).unwrap().len(), bytes.len(), "{e}");
            // A template makes a new document; the others are the file itself.
            let mut b = Bench::new();
            b.app.open(f.clone());
            assert_eq!(b.app.tabs[0].path.as_os_str().is_empty(), crate::templates::is_template(&f), "{e}");
            assert!(!matches!(b.app.tabs[0].view, View::Error(_)), "{e}");
        }
        // One that is not written is changed for one that is, and what is there is asked about.
        let mut b = Bench::new();
        new(&mut b.app);
        let id = b.app.tabs[0].id;
        let (typed, real) = (d.join("nota.wps.doc"), d.join(format!("nota.wps.{first}")));
        b.app.handle_event(Event::Save(id, Some(typed.clone())));
        assert_eq!(b.app.tabs[0].path, real);
        assert!(b.app.tabs[0].note.as_ref().is_some_and(|n| n.contains(".doc")));
        std::fs::write(&real, "de otro").unwrap();
        let mut b = Bench::new();
        new(&mut b.app);
        let id = b.app.tabs[0].id;
        b.app.handle_event(Event::Save(id, Some(typed.clone())));
        assert_eq!(std::fs::read(&real).unwrap(), b"de otro");
        let q = b.app.prompt.as_ref().unwrap();
        assert_eq!(q.buttons[0].1, Action::Cancelled);
        let yes = q.buttons[1].1.clone();
        b.app.reply(Action::Cancelled);
        assert!(b.app.tabs[0].path.as_os_str().is_empty() && std::fs::read(&real).unwrap() == b"de otro");
        b.app.handle_event(Event::Save(id, Some(typed)));
        b.app.reply(yes);
        assert!(b.app.tabs[0].path == real && std::fs::read(&real).unwrap().starts_with(b"PK"));
    }
}

/// With the names taken out, no part of the file says who, in any format, and the changes and comments are still there.
#[test]
fn nobody_is_in_what_is_saved() {
    use super::tools::properties::{for_saving, without_people};
    let w = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";
    let mut q = Package::from_bytes(crate::templates::builtin(crate::templates::Sketch::Letter, &Default::default())).unwrap();
    let main = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let k = main.find("<w:p>").or(main.find("<w:p ")).unwrap();
    let main = format!("{}<w:p><w:ins w:id=\"901\" w:author=\"Zutana Pérez\" w:date=\"2026-03-04T05:06:07Z\"><w:r><w:t>metido</w:t></w:r></w:ins></w:p>{}", &main[..k], &main[k..]);
    q.set("word/document.xml", main.into_bytes());
    let docx = ooxml::properties::set_in_ooxml(q.write().unwrap(), &ooxml::properties::Properties { title: "Acta".into(), author: "Zutana Pérez".into(), ..Default::default() }).unwrap();
    let says = |b: &[u8], what: &str| {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        let names: Vec<String> = q.names().map(String::from).collect();
        names.iter().any(|n| q.part(n).is_ok_and(|p| memchr::memmem::find(&p, what.as_bytes()).is_some()))
    };
    // The file asks for it, as Word leaves it written.
    let mut q = Package::from_bytes(docx.clone()).unwrap();
    q.set("word/settings.xml", format!("<w:settings {w}><w:removePersonalInformation/><w:removeDateAndTime/></w:settings>").into_bytes());
    let asks = q.write().unwrap();
    let d = Path::new("/nowhere");
    for ext in ["docx", "odt"] {
        let to = d.join(format!("a.{ext}"));
        let (b, _) = for_saving(&to, &to, None, docx.clone()).unwrap();
        assert!(says(&b, "Zutana") && says(&b, "2026-03-04"), "{ext}");
        let (b, lost) = for_saving(&to, &to, None, asks.clone()).unwrap();
        assert!(!says(&b, "Zutana") && !says(&b, "2026-03-04") && says(&b, "Author1") && says(&b, "metido") && says(&b, "Acta"), "{ext}");
        assert!(lost.iter().any(|t| t.contains("autores")), "{lost:?}");
    }
    // Nor in an EPUB, though the document says it.
    let doc = document::Document { field_data: document::fields::FieldData { author: "Zutana Pérez".into(), ..Default::default() }, ..Default::default() };
    for nobody in [false, true] {
        let b = document::epub::write(&doc, &document::epub::EpubOptions { nobody, ..Default::default() }).unwrap();
        assert_eq!(says(&b, "Zutana"), !nobody);
    }
    let mut told = vec![];
    let b = without_people(docx, true, &mut None, &mut told);
    assert!(told.is_empty() && !says(&b, "Zutana"));
    // Asked for by the file, with nobody in it: there is nothing to say.
    let mut q = Package::from_bytes(b).unwrap();
    q.set("word/settings.xml", format!("<w:settings {w}><w:removePersonalInformation/></w:settings>").into_bytes());
    without_people(q.write().unwrap(), false, &mut None, &mut told);
    assert!(told.is_empty(), "{told:?}");
    // What stays is told each time, and the rest only once.
    let to = Path::new("/nowhere/told.docx");
    let lost = [crate::formats::STILL_THERE.to_string(), "otra cosa".into()];
    assert!(crate::formats::warn_once(to, &lost).unwrap().contains("otra cosa"));
    assert_eq!(crate::formats::warn_once(to, &lost).as_deref(), Some(crate::formats::STILL_THERE));
    assert!(crate::formats::warn_once(to, &lost[1..]).is_none());
}

/// Nor in a version, whether something else has changed or not, nor in a template.
#[test]
fn nobody_is_in_versions_nor_templates() {
    use odf::versions::{Change, Version};
    let d = testdir::TempDir::new("no-names-versions");
    let who = ooxml::properties::Properties { author: "Zutana Gil".into(), ..Default::default() };
    let docx = ooxml::properties::set_in_ooxml(crate::templates::builtin(crate::templates::Sketch::Letter, &Default::default()), &who).unwrap();
    let odt = odf::text::from_docx(&docx).unwrap().bytes;
    let odt = odf::versions::change(&odt, &Change::Add(Version { author: "Zutana Gil".into(), ..Default::default() })).unwrap();
    fn says(b: &[u8]) -> bool {
        let mut q = Package::from_bytes(b.to_vec()).unwrap();
        let names: Vec<String> = q.names().map(String::from).collect();
        names.iter().any(|n| q.part(n).is_ok_and(|p| if p.starts_with(b"PK") { says(&p) } else { memchr::memmem::find(&p, b"Zutana").is_some() }))
    }
    assert!(says(&odt));
    for modified in [false, true] {
        let p = d.path().join(format!("{modified}.odt"));
        std::fs::write(&p, &odt).unwrap();
        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        crate::settings::PRIVATE_HERE.set(true);
        if modified {
            b.key(Key::Char('7'), false);
        }
        let id = b.app.tabs[0].id;
        b.app.shared.files.version = Some((id, Change::Add(Version { comment: "dos".into(), ..Default::default() })));
        b.app.make(Action::Shared(super::shared::Cmd::File(super::shared::files::Op::ChangeVersions)));
        let (template, ..) = b.app.template_of(0).unwrap();
        crate::settings::PRIVATE_HERE.set(false);
        let b = std::fs::read(&p).unwrap();
        assert_eq!(odf::versions::list(&b).unwrap().0.len(), 2, "{modified}");
        assert!(!says(&b) && !says(&template), "{modified}");
    }
}

/// The changes registered in a workbook are still its own once the names are out, also in an ODS.
#[test]
fn the_changes_of_a_workbook_without_names() {
    let d = testdir::TempDir::new("no-names");
    for ext in ["xlsx", "ods"] {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.paint();
        b.app.edit(|e, v| e.record_changes(&mut v.workbook, true));
        b.key(Key::Char('7'), false);
        b.key(Key::Enter, false);
        let p = d.path().join(format!("a.{ext}"));
        b.app.save_to(b.app.tabs[0].id, p.clone());
        let was = std::fs::read(&p).unwrap();
        let out = ooxml::private::People::new(true).remove(&std::sync::Arc::new(was.clone())).unwrap();
        assert_ne!(was, out);
        std::fs::write(&p, out).unwrap();
        let mut c = Bench::new();
        c.app.open(p);
        c.wait();
        let said = c.app.tabs[0].warnings.clone();
        let v = c.app.sheet_view().unwrap();
        let t = v.workbook.changes.as_ref().unwrap_or_else(|| panic!("{ext}: {said:?}"));
        assert_eq!(t.list().len(), 1, "{ext}");
    }
}

/// With macros in it: `kind` is what it says it is.
fn with_vba(b: Vec<u8>, dir: &str, main: &str, kind: &str) -> Vec<u8> {
    let mut q = Package::from_bytes(b).unwrap();
    let t = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    let k = t.find(&format!("/{dir}/{main}.xml\"")).unwrap();
    let k = k + t[k..].find("ContentType=\"").unwrap() + 13;
    let end = k + t[k..].find('"').unwrap();
    let t = format!("{}{kind}{}", &t[..k], &t[end..]).replace("</Types>", &format!("<Override PartName=\"/{dir}/vbaProject.bin\" ContentType=\"application/vnd.ms-office.vbaProject\"/></Types>"));
    q.set("[Content_Types].xml", t.into_bytes());
    let rels = format!("{dir}/_rels/{main}.xml.rels");
    let r = String::from_utf8(q.part(&rels).unwrap()).unwrap();
    q.set(&rels, r.replace("</Relationships>", "<Relationship Id=\"rVba\" Type=\"http://schemas.microsoft.com/office/2006/relationships/vbaProject\" Target=\"vbaProject.bin\"/></Relationships>").into_bytes());
    q.set(&format!("{dir}/vbaProject.bin"), b"macros".to_vec());
    q.write().unwrap()
}
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
const DOCM: &str = "application/vnd.ms-word.document.macroEnabled.main+xml";

/// The tab goes on with the macros in memory: they are out of the file on every saving, and it is said only on the first.
#[test]
fn macros_left_out_are_told_once() {
    let d = testdir::TempDir::new("macros-once");
    let blank = crate::templates::builtin(crate::templates::Sketch::Letter, &Default::default());
    let (docm, docx) = (d.path().join("a.docm"), d.path().join("b.docx"));
    std::fs::write(&docm, with_vba(blank, "word", "document", DOCM)).unwrap();
    let mut b = Bench::new();
    b.app.open(docm);
    b.wait();
    b.key(Key::Char('x'), false);
    let id = b.app.tabs[0].id;
    b.app.save_to(id, docx.clone());
    let clean = || !Package::open(&docx).unwrap().exists("word/vbaProject.bin");
    let note = |b: &Bench| b.app.tabs[0].note.clone().unwrap_or_default();
    assert!(clean() && note(&b).contains("macros"), "{}", note(&b));
    for alone in [false, false, true] {
        b.key(Key::Char('y'), false);
        assert!(b.app.tabs[0].is_modified());
        b.app.shared.files.alone = alone;
        b.app.tabs[0].note = None;
        b.app.save(After::Nothing);
        b.app.shared.files.alone = false;
        b.app.finish_saving();
        assert!(!b.app.tabs[0].is_modified() && clean() && !note(&b).contains("macros"), "{alone}: {}", note(&b));
    }
}

/// A file that already had what does not go with its extension keeps it: nobody asked to change that.
#[test]
fn what_a_file_already_had_stays() {
    let d = testdir::TempDir::new("macros-odd");
    let blank = crate::templates::builtin(crate::templates::Sketch::Letter, &Default::default());
    for (name, kind) in [("a.docx", DOCX), ("b.docx", DOCM)] {
        let p = d.path().join(name);
        std::fs::write(&p, with_vba(blank.clone(), "word", "document", kind)).unwrap();
        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        for _ in 0..2 {
            b.key(Key::Char('x'), false);
            b.app.save(After::Nothing);
            b.app.finish_saving();
            assert!(!b.app.tabs[0].is_modified());
            let mut q = Package::open(&p).unwrap();
            assert_eq!(q.part("word/vbaProject.bin").unwrap(), b"macros", "{name}");
            assert!(String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap().contains(kind), "{name}");
            assert!(!b.app.tabs[0].note.clone().unwrap_or_default().contains("macros"));
        }
    }
}

/// The sheets of macros of Excel 4 are sheets of the workbook: they stay, and it is said.
#[test]
fn sheets_of_old_macros_are_told() {
    let mut q = crate::templates::blank_workbook(&Default::default());
    q.set("xl/macrosheets/sheet1.xml", b"<xm:macrosheet/>".to_vec());
    let bytes = q.write().unwrap();
    let own = Path::new("/nowhere/a.xlsm");
    for (ext, said) in [("xlsx", crate::said_kind::OLD_MACROS), ("ods", crate::said_kind::OLD_MACROS_ODF)] {
        let (_, lost) = crate::formats::for_saving(&own.with_extension(ext), own, bytes.clone()).unwrap();
        assert!(lost.iter().any(|w| w == said), "{ext}: {lost:?}");
    }
    assert!(crate::formats::for_saving(own, own, bytes).unwrap().1.is_empty());
}

/// Converted to CSV from the command line, a workbook lost what it had with nothing said.
#[test]
fn a_workbook_converted_to_csv_says_what_it_loses() {
    let d = testdir::TempDir::new("file-to-csv");
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "2".into()), (0, 1, "=A1*2".into())])).unwrap();
    let lost = b.app.convert_to(&d.join("a.csv")).unwrap();
    assert_eq!(lost, ["las fórmulas se guardan como valores"]);
}
