use super::super::tests::Bench;
use super::*;
use crate::dispatch::{FORWARDED, NEW_DOC};
use crate::ui::impress::Op as Im;

fn cmd(o: Op) -> Action {
    Action::Shared(shared::Cmd::Object(o))
}
fn note(b: &Bench) -> String {
    b.app.tabs[b.app.current].note.clone().unwrap_or_default()
}
fn cells(b: &mut Bench, rows: &[(u32, u32, &str)]) {
    let v = rows.iter().map(|r| (r.0, r.1, r.2.to_string())).collect();
    b.app.edit(|e, s| e.write(&mut s.workbook, 0, v)).unwrap();
}
/// The text of the only object of the tab in view, a workbook.
fn cell(b: &mut Bench, r: u32, c: u32) -> String {
    let place = match b.app.tabs[b.app.current].view {
        View::Word(_) => Place::Word(b.app.word_objects()[0]),
        View::Sheet(_) => Place::Sheet(0, 0),
        _ => {
            let e = b.app.slides().unwrap().editor.as_mut().unwrap();
            Place::Slide(0, e.embedded_objects(0)[0])
        }
    };
    let data = b.app.object_at(b.app.current, place).unwrap().1.unwrap();
    let Inside::Document(x, f) = content(data) else { panic!() };
    let x = if f.is_odf() { odf::sheets::to_xlsx(&x).unwrap().bytes } else { x };
    let mut q = ooxml::Package::from_bytes(x).unwrap();
    let l = ::spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let h = l.sheets[0].clone();
    h.cell(r, c).map(|x| l.text(&h, x).formatted.text.to_string()).unwrap_or_default()
}

#[test]
fn a_new_sheet_in_a_text_comes_back_when_it_is_saved() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    b.app.make(cmd(Op::New(Kind::Sheet)));
    b.wait();
    assert_eq!(b.app.tabs.len(), 2, "{}", note(&b));
    let child = b.app.tabs[1].path.clone();
    assert!(embedded::is_child(&child) && b.app.current == 1);
    cells(&mut b, &[(0, 0, "Pan"), (0, 1, "12"), (1, 0, "Total"), (1, 1, "=B1*2")]);
    b.app.make(Action::Save);
    assert_eq!((b.app.current, note(&b).as_str()), (1, "Guardado en el documento que lo contiene"));
    b.app.choose(0);
    b.paint();
    assert_eq!((cell(&mut b, 0, 0), cell(&mut b, 1, 1)), ("Pan".into(), "24".into()));
    assert!(b.app.tabs[0].is_modified());
    // One step back brings the blank one, and it is known again when the other saves.
    b.key(Key::Char('z'), true);
    assert_eq!(cell(&mut b, 0, 0), "");
    b.app.choose(1);
    cells(&mut b, &[(0, 0, "Vino")]);
    b.app.make(Action::Save);
    b.app.choose(0);
    b.paint();
    assert_eq!(cell(&mut b, 0, 0), "Vino");
    // Opened again: it is the same tab.
    let id = b.app.word_objects()[0];
    b.app.choose_object(id);
    b.app.make(cmd(Op::Open));
    assert_eq!((b.app.current, b.app.tabs.len()), (1, 2));
    // Without the document there is nowhere to save it but in another file.
    b.app.close(0);
    cells(&mut b, &[(0, 0, "Agua")]);
    let r = b.app.save(After::Nothing);
    let Some(WindowCommand::SaveAs { folder: None, name, .. }) = r else { panic!("{}", note(&b)) };
    assert!(name.ends_with(".xlsx"), "{name}");
    b.app.close(0);
    assert!(!child.exists());
}

#[test]
fn an_object_deleted_meanwhile_is_not_lost() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    b.app.make(cmd(Op::New(Kind::Sheet)));
    b.wait();
    b.app.choose(0);
    b.paint();
    let id = b.app.word_objects()[0];
    b.app.edit_word(|e, s| e.delete_object(s, id));
    b.app.choose(1);
    cells(&mut b, &[(0, 0, "Pan")]);
    b.app.make(Action::Save);
    let p = b.app.prompt.as_ref().unwrap();
    assert_eq!(p.buttons[0].1, Action::Shared(shared::Cmd::ObjectLost));
    let Some(WindowCommand::SaveAs { id, purpose: SavePurpose::Object, .. }) = b.app.reply(Action::Shared(shared::Cmd::ObjectLost)) else { panic!() };
    let t = testdir::TempDir::new("object-lost");
    // Not saving it is not losing it.
    b.app.handle_event(Event::SaveFor(id, SavePurpose::Object, None));
    b.paint();
    let Some(WindowCommand::SaveAs { id, .. }) = b.app.reply(Action::Shared(shared::Cmd::ObjectLost)) else { panic!() };
    // The name typed without its ending gets it.
    b.app.handle_event(Event::SaveFor(id, SavePurpose::Object, Some(t.join("salvado"))));
    let b2 = std::fs::read(t.join("salvado.xlsx")).unwrap();
    assert_eq!(ooxml::embedded::format(&b2).unwrap().kind, Kind::Sheet);
    b.paint();
    assert!(b.app.prompt.is_none() && b.app.shared.object.is_none() && b.app.shared.lost.is_empty());
}

#[test]
fn what_cannot_go_back_waits_for_its_turn() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    for i in 1..3 {
        b.app.make(cmd(Op::New(Kind::Sheet)));
        b.wait();
        assert_eq!(b.app.tabs.len(), i + 1, "{}", note(&b));
        b.app.choose(0);
        b.paint();
    }
    for id in b.app.word_objects() {
        b.app.edit_word(|e, s| e.delete_object(s, id));
    }
    // Something else is being asked.
    b.app.prompt = Some(Prompt { de: None, text: "otra".into(), detail: String::new(), buttons: vec![("Cancelar", Action::Cancelled)] });
    let files: Vec<PathBuf> = b.app.tabs[1..].iter().map(|t| t.path.clone()).collect();
    for p in &files {
        b.app.object_returned(p.clone());
        assert_eq!(b.app.prompt.as_ref().unwrap().text, "otra");
    }
    b.app.reply(Action::Cancelled);
    assert_eq!(b.app.shared.lost.len(), 2);
    for left in [1, 0] {
        b.paint();
        assert_eq!(b.app.prompt.as_ref().unwrap().buttons[0].1, Action::Shared(shared::Cmd::ObjectLost));
        b.app.reply(Action::Cancelled);
        assert_eq!(b.app.shared.lost.len(), left);
    }
    b.paint();
    assert!(b.app.prompt.is_none());
}

#[test]
fn an_object_in_an_old_format_says_what_it_will_be() {
    const DOC: &[u8] = include_bytes!("../../../binary/tests/fixtures/mixed.doc");
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    let png = crate::clip::encode_png(&image::RgbaImage::new(4, 4)).unwrap();
    let old = Format { prog: "Word.Document.8", ..ooxml::embedded::by_ext("docx").unwrap() };
    b.app.edit_word(|e, s| e.insert_embedded(s, DOC.to_vec(), &old, png, (200., 100.)));
    b.paint();
    let id = b.app.word_objects()[0];
    b.app.choose_object(id);
    b.app.make(cmd(Op::Open));
    let p = b.app.prompt.as_ref().unwrap();
    assert!(b.app.tabs.len() == 1 && p.text.ends_with("DOC") && p.detail.contains("DOCX"), "{} {}", p.text, p.detail);
    // The copy is the original, as it is.
    let Some(WindowCommand::SaveAs { id: tab, name, .. }) = b.app.reply(cmd(Op::Copy)) else { panic!() };
    assert!(name.ends_with(".doc"), "{name}");
    let t = testdir::TempDir::new("object-old");
    b.app.handle_event(Event::SaveFor(tab, SavePurpose::Object, Some(t.join("a.doc"))));
    assert!(std::fs::read(t.join("a.doc")).unwrap() == DOC);
    // Asked again and not saved, it is not kept.
    b.app.make(cmd(Op::Copy));
    b.app.handle_event(Event::SaveFor(tab, SavePurpose::Object, None));
    assert!(b.app.shared.object.is_none());
    b.app.make(cmd(Op::Open));
    b.app.reply(cmd(Op::OpenOld));
    b.wait();
    assert_eq!(b.app.tabs.len(), 2, "{}", note(&b));
    assert!(b.app.tabs[1].path.extension().is_some_and(|e| e == "docx"));
}

#[test]
fn what_is_first_written_in_a_new_one_is_undone_with_it() {
    let mut b = Bench::new();
    b.app.suite.component = Component::Impress;
    b.app.open(NEW_DOC.into());
    b.paint();
    b.app.make(cmd(Op::New(Kind::Text)));
    b.paint();
    let path = b.app.program.objects.borrow()[0].path.clone();
    let id = b.app.slides().unwrap().sel[0];
    let save = |b: &mut Bench, text: &str| {
        let mut e = document::edit::Editor::new(std::fs::read(&path).unwrap()).unwrap();
        let s = (e.start(), e.start());
        e.write(s, text, &[]).unwrap();
        let docx = e.bytes().unwrap();
        std::fs::write(&path, &docx).unwrap();
        b.app.open(embedded::message(&path));
        docx
    };
    let one = save(&mut b, "uno");
    save(&mut b, "dos ");
    let inside = |b: &mut Bench| b.app.slides().unwrap().editor.as_mut().unwrap().embedded_data(0, id);
    // The second time is another step.
    b.app.make(Action::Undo);
    assert!(inside(&mut b).unwrap() == one);
    b.app.make(Action::Undo);
    assert!(inside(&mut b).is_none() && b.app.slides().unwrap().editor.as_ref().unwrap().undo_steps() == 0);
    b.app.make(Action::Redo);
    assert!(inside(&mut b).unwrap() == one);
}
#[test]
fn a_text_in_a_slide_goes_to_its_own_program() {
    let mut b = Bench::new();
    b.app.suite.component = Component::Impress;
    b.app.open(NEW_DOC.into());
    b.paint();
    b.app.make(cmd(Op::New(Kind::Text)));
    b.paint();
    let path = b.app.program.objects.borrow()[0].path.clone();
    let sent = |path: &PathBuf| FORWARDED.lock().unwrap().iter().any(|f| f.0 == Component::Writer && f.1 == [path.clone()]);
    while !sent(&path) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(embedded::holder(&path), Some(Component::Impress));
    let id = b.app.slides().unwrap().sel[0];
    assert!(b.app.object_choices().len() == 3);
    let shown = |b: &mut Bench| b.app.slides().unwrap().shape(id).unwrap().bbox;
    let before = shown(&mut b);
    // What the other program does: write it and say so.
    let docx = {
        let mut e = document::edit::Editor::new(std::fs::read(&path).unwrap()).unwrap();
        let mut s = (e.start(), e.start());
        for _ in 0..6 {
            s = e.write(s, "Una línea más larga del texto de dentro", &[]).unwrap();
            s = e.split(s).unwrap();
        }
        e.bytes().unwrap()
    };
    std::fs::write(&path, &docx).unwrap();
    b.app.open(embedded::message(&path));
    b.paint();
    assert_eq!(b.app.slides().unwrap().editor.as_mut().unwrap().embedded_data(0, id).unwrap(), docx);
    let after = shown(&mut b);
    assert!(after[3] > before[3] * 2. && (after[2] - before[2]).abs() < 1., "{before:?} {after:?}");
    // The same again changes nothing.
    let steps = b.app.slides().unwrap().editor.as_ref().unwrap().version(0);
    b.app.open(embedded::message(&path));
    assert_eq!(b.app.slides().unwrap().editor.as_ref().unwrap().version(0), steps);
    // Something that is not a document does not go in.
    std::fs::write(&path, b"nada").unwrap();
    b.app.open(embedded::message(&path));
    assert!(b.app.prompt.is_some());
    assert_eq!(b.app.slides().unwrap().editor.as_mut().unwrap().embedded_data(0, id).unwrap(), docx);
    b.app.prompt = None;
    // Gone with its slide, and found where it is now.
    b.app.make(Action::Impress(Im::New(1)));
    let i = b.app.slides().unwrap().current;
    b.app.with_slides(|v, _| v.editor.as_mut().unwrap().move_slides(&[i], 0)).unwrap();
    std::fs::write(&path, &docx).unwrap();
    let sought = |b: &Bench| {
        let v = b.app.program.objects.borrow();
        Sought { place: v[0].place, mark: v[0].mark.clone(), others: v[0].others.clone(), known: v[0].known.clone() }
    };
    let o = sought(&b);
    assert_eq!(b.app.find_object(0, &o, 1), Some(Place::Slide(1, id)));
    // With the one before away, a copy of its slide is where it was: it is not the same one.
    b.app.with_slides(|v, _| v.editor.as_mut().unwrap().duplicate(1)).unwrap();
    b.app.with_slides(|v, _| v.editor.as_mut().unwrap().delete_slide(0)).unwrap();
    assert_eq!(b.app.find_object(0, &o, 1), Some(Place::Slide(0, id)));
    let there = b.app.object_places(0).into_iter().map(|x| x.1).collect();
    b.app.with_slides(|v, _| v.editor.as_mut().unwrap().delete_slide(0)).unwrap();
    assert_eq!(b.app.find_object(0, &Sought { others: there, ..o }, 1), None);
}

fn book(text: &str) -> Vec<u8> {
    let mut e = Bench::new();
    e.app.make(Action::New);
    e.paint();
    cells(&mut e, &[(0, 0, text)]);
    let t = e.app.current;
    match &e.app.tabs[t].view {
        View::Sheet(_) => {}
        _ => panic!(),
    }
    let Tab { view: View::Sheet(v), editor: Some(x), .. } = &mut e.app.tabs[t] else { panic!() };
    x.bytes(&v.workbook).unwrap()
}
/// Among copies of the same one, what comes back goes to the one that was opened.
#[test]
fn a_copy_of_it_is_another_one() {
    let (a, new) = (book("a"), book("nuevo"));
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    cells(&mut b, &[(0, 0, "fuera")]);
    let put = |b: &mut Bench, k: usize, d: &[u8]| b.app.edit(|e, v| e.insert_embedded(&mut v.workbook, 0, [100. * k as f64, 40., 80., 40.], d.to_vec(), "Excel.Sheet.12", b"\x89PNG\r\n\x1a\n".to_vec())).unwrap();
    put(&mut b, 0, &book("x"));
    put(&mut b, 1, &a);
    put(&mut b, 2, &a);
    b.paint();
    b.app.sheet_view().unwrap().pick(vec![Item::Control(1)]);
    b.app.make(cmd(Op::Open));
    b.wait();
    b.app.choose(0);
    b.paint();
    let path = b.app.program.objects.borrow()[0].path.clone();
    let has = |b: &mut Bench, k: usize| b.app.object_at(0, Place::Sheet(0, k)).and_then(|o| o.1);
    let back = |b: &mut Bench, d: &[u8]| {
        std::fs::write(&path, d).unwrap();
        b.app.object_returned(path.clone());
    };
    b.app.edit(|e, v| e.remove_control(&mut v.workbook, 0, 0)).unwrap();
    back(&mut b, &new);
    assert!(b.app.prompt.is_none() && has(&mut b, 0).unwrap() == new && has(&mut b, 1).unwrap() == a);
    // The copy is not open, although it is where the other one was.
    b.app.edit(|e, v| e.set_embedded(&mut v.workbook, 0, 0, a.clone(), "Excel.Sheet.12", vec![], None)).unwrap();
    b.app.edit(|e, v| e.remove_control(&mut v.workbook, 0, 0)).unwrap();
    back(&mut b, &new);
    assert!(b.app.prompt.take().is_some() && has(&mut b, 0).unwrap() == a);
    b.app.shared.lost.clear();
    b.app.sheet_view().unwrap().pick(vec![Item::Control(0)]);
    b.app.make(cmd(Op::Open));
    assert_eq!(b.app.program.objects.borrow().len(), 2);
    // Cut and pasted, there is only one it can be.
    b.app.choose(0);
    let path = b.app.program.objects.borrow()[1].path.clone();
    b.app.edit(|e, v| e.remove_control(&mut v.workbook, 0, 0)).unwrap();
    put(&mut b, 3, &book("x"));
    put(&mut b, 4, &a);
    std::fs::write(&path, &new).unwrap();
    b.app.object_returned(path);
    assert!(b.app.prompt.is_none() && has(&mut b, 1).unwrap() == new, "{}", note(&b));
}
/// The document is read again with one of its objects open.
#[test]
fn it_goes_back_to_a_document_read_again() {
    let (a, new) = (book("a"), book("nuevo"));
    let t = testdir::TempDir::new("object-again");
    let p = t.join("fuera.xlsx");
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    cells(&mut b, &[(0, 0, "fuera")]);
    b.app.edit(|e, v| e.insert_embedded(&mut v.workbook, 0, [100., 40., 80., 40.], a.clone(), "Excel.Sheet.12", b"\x89PNG\r\n\x1a\n".to_vec())).unwrap();
    let Tab { view: View::Sheet(v), editor: Some(x), .. } = &mut b.app.tabs[0] else { panic!() };
    std::fs::write(&p, x.bytes(&v.workbook).unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(p.clone());
    b.wait();
    b.paint();
    b.app.sheet_view().unwrap().pick(vec![Item::Control(0)]);
    b.app.make(cmd(Op::Open));
    b.wait();
    b.app.choose(0);
    b.app.reload();
    b.wait();
    let path = b.app.program.objects.borrow()[0].path.clone();
    std::fs::write(&path, &new).unwrap();
    b.app.object_returned(path);
    assert!(b.app.prompt.is_none());
    assert_eq!(b.app.object_at(0, Place::Sheet(0, 0)).unwrap().1.unwrap(), new);
}

#[test]
fn what_is_not_a_document_is_only_told_and_saved() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    let png = crate::clip::encode_png(&image::RgbaImage::new(4, 4)).unwrap();
    let odd = Format { prog: "Visio.Drawing.15", ..ooxml::embedded::by_ext("docx").unwrap() };
    b.app.edit_word(|e, s| e.insert_embedded(s, binary::CFB_MAGIC.repeat(100), &odd, png, (200., 100.)));
    b.paint();
    let id = b.app.word_objects()[0];
    b.app.choose_object(id);
    b.app.make(cmd(Op::Open));
    let p = b.app.prompt.as_ref().unwrap();
    assert!(p.text.contains("Microsoft Visio"), "{}", p.text);
    assert_eq!(b.app.tabs.len(), 1);
    let r = b.app.reply(cmd(Op::Copy));
    let Some(WindowCommand::SaveAs { id, name, purpose: SavePurpose::Object, .. }) = r else { panic!() };
    assert_eq!(name, "objeto.bin");
    let t = testdir::TempDir::new("object-copy");
    b.app.handle_event(Event::SaveFor(id, SavePurpose::Object, Some(t.join(&name))));
    assert_eq!(std::fs::read(t.join(&name)).unwrap(), binary::CFB_MAGIC.repeat(100));
}

#[test]
fn a_file_becomes_an_object() {
    let t = testdir::TempDir::new("object-file");
    std::fs::write(t.join("a.csv"), "uno;dos\n1;2\n").unwrap();
    std::fs::write(t.join("b.bin"), b"\x7fELF").unwrap();
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    let Some(WindowCommand::Files(id, what @ FilesFor::Object)) = b.app.make(cmd(Op::File)) else { panic!() };
    b.app.handle_event(Event::Files(id, what, vec![t.join("b.bin")]));
    assert!(note(&b).starts_with("No se ha insertado"), "{}", note(&b));
    b.app.handle_event(Event::Files(id, what, vec![t.join("a.csv")]));
    b.paint();
    assert_eq!(b.app.word_objects().len(), 1, "{}", note(&b));
}

#[test]
fn an_object_keeps_the_scale_it_was_seen_at() {
    assert_eq!(new_size((100., 50.), (200., 100.), (200., 100.), 470.), None);
    assert_eq!(new_size((100., 50.), (200., 100.), (300., 100.), 470.), Some((150., 50.)));
    // Too wide: made to fit, in proportion.
    assert_eq!(new_size((200., 100.), (200., 100.), (940., 100.), 470.), Some((470., 50.)));
    // It showed something else.
    assert_eq!(new_size((100., 100.), (200., 100.), (300., 100.), 470.), Some((300., 100.)));
    assert_eq!(new_size((100., 100.), (0., 0.), (300., 100.), 470.), Some((300., 100.)));
}

#[test]
fn from_a_format_to_the_other_and_back() {
    let t = testdir::TempDir::new("object-formats");
    for (odf, office) in [("a.odt", "a.docx"), ("b.odp", "b.pptx"), ("c.odg", "d.odg")] {
        let mut b = Bench::new();
        if odf == "a.odt" {
            b.app.make(Action::NewDocument);
        } else {
            b.app.suite.component = if odf == "b.odp" { Component::Impress } else { Component::Draw };
            b.app.open(NEW_DOC.into());
        }
        b.wait();
        b.paint();
        // The object stays in this same program.
        b.app.suite.component = Component::Office;
        b.app.make(cmd(Op::New(Kind::Sheet)));
        b.wait();
        assert_eq!(b.app.tabs.len(), 2, "{}", note(&b));
        cells(&mut b, &[(0, 0, "Pan"), (1, 0, "=2*21")]);
        b.app.make(Action::Save);
        b.app.choose(0);
        b.paint();
        for name in [office, odf, office, odf] {
            let p = t.join(name);
            let _ = std::fs::remove_file(&p);
            let id = b.app.tabs[b.app.current].id;
            b.app.save_to(id, p.clone());
            b.wait();
            assert!(p.exists(), "{name}: {}", note(&b));
            b = Bench::new();
            b.app.open(p.clone());
            b.wait();
            b.paint();
            assert!(b.app.can_edit(), "{name}: {}", note(&b));
            assert_eq!((cell(&mut b, 0, 0), cell(&mut b, 1, 0)), ("Pan".into(), "42".into()), "{name}");
            let mut q = ooxml::Package::open(&p).unwrap();
            if name.contains(".od") {
                assert!(q.part("Embedded 1/content.xml").is_ok(), "{name}");
            } else {
                assert!(q.names().any(|n| n.contains("/embeddings/") && n.ends_with(".xlsx")), "{name}: {:?}", q.names().collect::<Vec<_>>());
            }
        }
    }
}

/// All the parts of the document of the tab in view.
fn parts(b: &mut Bench) -> Vec<(String, Vec<u8>)> {
    let bytes = match b.app.tabs[b.app.current].view {
        View::Word(ref mut v) => v.with_editor_mut(|e| e.bytes()).unwrap().unwrap(),
        _ => b.app.slides().unwrap().editor.as_mut().unwrap().bytes().unwrap(),
    };
    testdir::package::parts(&bytes).unwrap()
}
fn objects(b: &mut Bench) -> usize {
    match b.app.tabs[b.app.current].view {
        View::Word(_) => b.app.word_objects().len(),
        _ => b.app.slides().unwrap().editor.as_mut().unwrap().embedded_objects(0).len(),
    }
}
/// What LibreOffice paints of an object only it understands: it is painted here when it is seen,
/// and it is still in the file while the object is the same one.
#[test]
fn pictures_of_others_are_painted_when_seen_and_kept() {
    let t = testdir::TempDir::new("object-pictures");
    for (odf, office) in [("a.odt", "a.docx"), ("b.odp", "b.pptx")] {
        let mut b = Bench::new();
        b.app.suite.component = Component::Impress;
        if odf == "a.odt" {
            b.app.make(Action::NewDocument);
        } else {
            b.app.open(NEW_DOC.into());
        }
        b.wait();
        b.paint();
        b.app.suite.component = Component::Office;
        b.app.make(cmd(Op::New(Kind::Sheet)));
        b.wait();
        cells(&mut b, &[(0, 0, "Pan")]);
        b.app.make(Action::Save);
        b.app.choose(0);
        b.paint();
        let p = t.join(odf);
        let save = |b: &mut Bench, p: &Path| {
            let id = b.app.tabs[b.app.current].id;
            b.app.save_to(id, p.into());
            b.wait();
            assert!(p.exists(), "{}", note(b));
        };
        save(&mut b, &p);
        let mut q = ooxml::Package::open(&p).unwrap();
        let x = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        let name = x[x.find("<draw:image xlink:href=\"").unwrap() + 24..].split('"').next().unwrap().to_string();
        q.set("content.xml", x.replace(&name, "./ObjectReplacements/Object 1").into_bytes());
        q.set("ObjectReplacements/Object 1", b"VCLMTF-de-otro".to_vec());
        std::fs::write(&p, q.write().unwrap()).unwrap();

        let mut b = Bench::new();
        b.app.open(p.clone());
        b.wait();
        assert!(b.app.can_edit());
        let marked = |b: &mut Bench| parts(b).into_iter().map(|x| x.1).filter(|x| ooxml::stand_in::of(x).is_some()).collect::<Vec<_>>();
        let all = marked(&mut b);
        assert_eq!(all.len(), 1, "{odf}");
        b.paint();
        let seen = ooxml::stand_in::now(&all[0]).expect("painted");
        assert!(seen.starts_with(b"\x89PNG"));
        let all_marked = all[0].clone();
        // Copied, it is what anybody can see.
        if odf == "a.odt" {
            let id = b.app.word_objects()[0];
            b.app.choose_object(id);
        } else {
            let v = b.app.slides().unwrap();
            v.sel = v.editor.as_mut().unwrap().embedded_objects(0);
        }
        let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied of {odf}") };
        let copy = b.app.take_extra();
        if odf == "b.odp" {
            b.key(Key::Delete, false);
        } else {
            let id = b.app.word_objects()[0];
            b.app.edit_word(|e, s| e.delete_object(s, id));
        }
        b.paint();
        assert_eq!(objects(&mut b), 0, "{odf}");
        for (a, n) in [(Action::Undo, 1), (Action::Redo, 0), (Action::Undo, 1)] {
            b.app.make(a);
            b.paint();
            assert_eq!(objects(&mut b), n, "{odf}");
        }
        assert_eq!(marked(&mut b), all);
        for to in [Component::Writer, Component::Impress] {
            let mut other = Bench::new();
            other.app.suite.component = to;
            other.app.open(NEW_DOC.into());
            other.wait();
            other.paint();
            other.app.paste_from(&mut crate::clip::Memory(Some(crate::clip::Offer::new(s.clone(), copy.clone()))));
            other.paint();
            assert_eq!(objects(&mut other), 1, "{odf} {to:?}: {}", note(&other));
            assert!(marked(&mut other).is_empty());
            assert_eq!(cell(&mut other, 0, 0), "Pan");
        }
        // Saved twice, it is the same one.
        for _ in 0..2 {
            if odf == "a.odt" { b.key(Key::Char('x'), false); } else { b.app.make(Action::Impress(Im::New(1))); }
            save(&mut b, &p);
            let all = testdir::package::parts(&std::fs::read(&p).unwrap()).unwrap();
            assert_eq!(all.iter().filter(|x| x.1.starts_with(b"VCLMTF")).map(|x| &x.1[..]).collect::<Vec<_>>(), [b"VCLMTF-de-otro"], "{odf}");
        }
        // For others it is a picture they read.
        save(&mut b, &t.join(office));
        let all = testdir::package::parts(&std::fs::read(t.join(office)).unwrap()).unwrap();
        assert!(all.iter().any(|x| x.0.contains("/media/") && x.1 == **seen), "{:?}", all.iter().map(|x| &x.0).collect::<Vec<_>>());
        assert!(!all.iter().any(|x| x.1.starts_with(b"VCLMTF") || ooxml::stand_in::of(&x.1).is_some()));
        // It is of Office now: saved again, so is what it has inside, and also from a copy that
        // comes from no file.
        b.app.make(Action::Undo);
        save(&mut b, &t.join(office));
        let of_office = |p: &Path| {
            let all = testdir::package::parts(&std::fs::read(p).unwrap()).unwrap();
            let kinds: Vec<&str> = all.iter().filter(|x| x.0.contains("/embeddings/")).filter_map(|x| ooxml::embedded::format(&x.1)).map(|f| f.ext).collect();
            assert_eq!(kinds, ["xlsx"], "{odf}");
        };
        of_office(&t.join(office));
        let mut copy = Bench::new();
        let (held, _) = crate::formats::package(&p).unwrap();
        let held = { let mut q = held; q.set("docProps/x.txt", b"x".to_vec()); q.write().unwrap() };
        copy.app.tab_from_bytes("copia".into(), office.rsplit('.').next().unwrap(), held).unwrap();
        copy.wait();
        save(&mut copy, &t.join(format!("copia-{office}")));
        of_office(&t.join(format!("copia-{office}")));
        // With a password, too.
        let secret = t.join(format!("clave-{odf}"));
        b.app.tabs[0].password = Some(crate::encrypted::Protection::new(encryption::Password::take(&mut "clave".to_string()), false));
        save(&mut b, &secret);
        let bytes = std::fs::read(&secret).unwrap();
        assert!(!testdir::package::parts(&bytes).unwrap().iter().any(|x| x.1.starts_with(b"VCLMTF")));
        let read = testdir::package::parts(&crate::formats::read(&secret).unwrap().0).unwrap();
        assert!(read.iter().any(|x| x.0.contains("/embeddings/") && ooxml::embedded::format(&x.1).is_some_and(|f| f.kind == Kind::Sheet)));
        // Nothing keeps the file once it is closed.
        while !b.app.tabs.is_empty() {
            b.app.close(0);
        }
        drop(copy);
        assert_eq!(ooxml::stand_in::now(&all_marked), None, "{odf}");
    }
}

/// Signed with an object inside: its parts are signed too.
#[test]
fn a_signature_covers_the_objects() {
    const P12: &[u8] = include_bytes!("../../../signatures/tests/data/user-aes.p12");
    let sheet = crate::formats::blank(odf::Kind::Sheet).unwrap();
    let docx = crate::formats::blank(odf::Kind::Text).unwrap();
    let mut e = document::edit::Editor::new(docx).unwrap();
    let f = ooxml::embedded::format(&sheet).unwrap();
    let png = crate::ui::clip_io::paint_png(&[], [0., 0., 40., 20.], 72.).unwrap();
    let at = e.start();
    e.insert_embedded((at, at), sheet, &f, png, (40., 20.)).unwrap();
    let odt = odf::text::from_docx(&e.bytes().unwrap()).unwrap().bytes;
    let (id, now) = (signatures::pkcs12::open(P12, "prueba").unwrap(), signatures::date::now());
    let signed = signatures::sign(&odt, &id, &signatures::odf::Options { now, ..Default::default() }).unwrap();
    let status = |b: &[u8]| signatures::verify(b, None, now).signatures.iter().map(|s| s.status.clone()).collect::<Vec<_>>();
    assert_eq!(status(&signed), [signatures::Status::Valid]);
    let mut q = ooxml::Package::from_bytes(signed.clone()).unwrap();
    let list = String::from_utf8(q.part("META-INF/documentsignatures.xml").unwrap()).unwrap();
    assert!(list.contains("Embedded%201/content.xml") || list.contains("Embedded 1/content.xml"), "{list}");
    let x = String::from_utf8(q.part("Embedded 1/content.xml").unwrap()).unwrap();
    q.set("Embedded 1/content.xml", x.replacen("<office:body>", "<office:body><!--x--><a/>", 1).into_bytes());
    assert_eq!(status(&q.write().unwrap()), [signatures::Status::Changed]);
    // Opened and written again it keeps the object, and the signature goes.
    let docx = odf::text::to_docx(&signed).unwrap().bytes;
    let odt = odf::text::from_docx(&docx).unwrap().bytes;
    assert!(!signatures::is_signed(&odt) && ooxml::Package::from_bytes(odt).unwrap().exists("Embedded 1/content.xml"));
}

/// Of a file whose object nobody can paint, it is said, wherever it is read or written.
#[test]
fn a_picture_that_stays_unseen_is_said() {
    const FRAME: &str = "<text:p><draw:frame text:anchor-type=\"as-char\" svg:width=\"200pt\" svg:height=\"100pt\"><draw:object-ole xlink:href=\"./O\"/><draw:image xlink:href=\"Pictures/a.svm\"/></draw:frame></text:p>";
    let content = format!("<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" office:version=\"1.3\"><office:body><office:text>{FRAME}</office:text></office:body></office:document-content>");
    let mut q = ooxml::Package::new(&[("mimetype", "application/vnd.oasis.opendocument.text"), ("content.xml", &content), ("Pictures/a.svm", "VCLMTF-x")]);
    q.set("O", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1 algo".to_vec());
    let t = testdir::TempDir::new("object-unseen");
    let p = t.join("a.odt");
    std::fs::write(&p, q.write().unwrap()).unwrap();
    let said = |w: &[String]| w.iter().filter(|w| w.contains("no se ven")).count();
    let (b, w) = crate::formats::read(&p).unwrap();
    assert_eq!(said(&w), 1, "{w:?}");
    for own in [&p, &t.join("a.docx")] {
        let (_, w) = crate::formats::for_saving(&t.join("a.docx"), own, b.clone()).unwrap();
        assert_eq!(said(&w), 1, "{w:?}");
    }
}
/// Sheets as the document that has the object.
#[test]
fn in_a_sheet_it_is_the_same() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    cells(&mut b, &[(0, 0, "fuera")]);
    b.app.make(cmd(Op::New(Kind::Sheet)));
    b.wait();
    assert_eq!((b.app.tabs.len(), b.app.current), (2, 1), "{}", note(&b));
    cells(&mut b, &[(0, 0, "Pan"), (1, 0, "=2*21")]);
    b.app.make(Action::Save);
    assert_eq!(note(&b), "Guardado en el documento que lo contiene");
    b.app.choose(0);
    b.paint();
    assert_eq!((cell(&mut b, 0, 0), cell(&mut b, 1, 0)), ("Pan".into(), "42".into()));
    // A click chooses it, and a double one opens it.
    let v = b.app.sheet_view().unwrap();
    v.pick(vec![]);
    let s = v.sheet().unwrap();
    let [x, y, w, h] = s.item_box(Item::Control(0)).unwrap().map(|n| n as f32);
    drop(s);
    let at = v.bbox(::spreadsheet::Range::single(0, 0));
    let (x, y) = (at[0] + x + w / 2., at[1] + y + h / 2.);
    b.click(x, y);
    assert_eq!(b.app.sheet_view().unwrap().picks(), [Item::Control(0)]);
    assert!(b.app.double_click_object(x, y));
    assert_eq!((b.app.current, b.app.tabs.len()), (1, 2));
    b.app.choose(0);
    b.paint();
    // Its menu, copying it, and taking it away and back.
    assert_eq!(b.app.object_choices().len(), 3);
    b.app.make(Action::Copy);
    b.app.sheet_view().unwrap().pick(vec![]);
    let mut m = crate::clip::Memory(None);
    b.app.paste_from(&mut m);
    b.app.sheet_view().unwrap().pick(vec![Item::Control(0)]);
    let n = b.app.sheet_view().unwrap().sheet().unwrap().controls.len();
    b.key(Key::Delete, false);
    assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().controls.len(), n - 1, "{}", note(&b));
    b.key(Key::Char('z'), true);
    assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().controls.len(), n);
    assert_eq!(cell(&mut b, 0, 0), "Pan");
}
#[test]
fn cells_pasted_as_a_sheet_inside() {
    use crate::clip::{Memory, Offer, Ready, HTML};
    let html = "<table><tr><td><b>Mes</b></td><td x:num=\"1234.5\">1.234,50</td></tr></table>";
    for new in [Action::NewDocument, Action::New] {
        let mut b = Bench::new();
        b.app.make(new);
        b.paint();
        assert_eq!(b.app.shared_cmd(shared::Cmd::Object(Op::Paste)), Some(WindowCommand::Paste));
        b.app.paste_from(&mut Memory(Some(Offer::new("Mes\t1.234,50".into(), Some(Arc::new(Ready(HTML, Arc::new(html.as_bytes().to_vec()))))))));
        assert_eq!(cell(&mut b, 0, 0), "Mes", "{}", note(&b));
        assert_eq!(b.app.tabs.len(), 1);
        // With only text there are no cells, and the next paste is a plain one.
        b.app.shared_cmd(shared::Cmd::Object(Op::Paste));
        b.app.paste_from(&mut Memory(Some(Offer::text("hola"))));
        assert!(note(&b).contains("no hay celdas"), "{}", note(&b));
        assert!(!b.app.shared.as_sheet);
    }
}

/// Copied in a sheet, an object is one in a text, in a slide and in the sheet of another window.
#[test]
fn an_object_of_a_sheet_goes_as_an_object() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.paint();
    b.app.make(cmd(Op::New(Kind::Sheet)));
    b.wait();
    cells(&mut b, &[(0, 0, "Pan")]);
    b.app.make(Action::Save);
    b.app.choose(0);
    b.paint();
    b.app.sheet_view().unwrap().pick(vec![Item::Control(0)]);
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    let mut m = crate::clip::Memory(Some(crate::clip::Offer::new(s, b.app.take_extra())));
    let png = m.0.as_ref().unwrap().get(crate::clip::PNG).unwrap();
    assert!(image::load_from_memory(&png).is_ok());
    let size = {
        let h = b.app.sheet_view().unwrap().sheet().unwrap();
        ::spreadsheet::controls::place(&h, &h.controls[0])
    };
    for to in [Component::Writer, Component::Impress, Component::Calc] {
        let mut other = Bench::new();
        other.app.suite.component = to;
        other.app.open(NEW_DOC.into());
        other.wait();
        other.paint();
        other.app.paste_from(&mut m);
        other.paint();
        assert_eq!(cell(&mut other, 0, 0), "Pan", "{to:?}: {}", note(&other));
        let shown = match other.app.view() {
            Some(View::Word(v)) => v.pages[0].objects[0].bbox[2],
            Some(View::Slides(_)) => {
                let v = other.app.slides().unwrap();
                v.shape(v.sel[0]).unwrap().bbox[2]
            }
            Some(View::Sheet(v)) => {
                let h = v.sheet().unwrap();
                ::spreadsheet::controls::place(&h, &h.controls[0])[2] as f32 * 0.75
            }
            _ => panic!(),
        };
        assert!((shown - size[2] as f32 * 0.75).abs() < 1.5, "{to:?}: {shown} {size:?}");
    }
    // In its own window it is copied whole.
    b.app.paste_from(&mut m);
    b.paint();
    assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().controls.len(), 2);
}

/// Copying it is the first thing done with the file: it goes as an object too.
#[test]
fn an_object_of_a_sheet_that_has_just_been_opened() {
    let t = testdir::TempDir::new("object-first");
    let mut b = Bench::new();
    b.action(Action::New);
    b.paint();
    b.app.make(cmd(Op::New(Kind::Sheet)));
    b.wait();
    cells(&mut b, &[(0, 0, "Pan")]);
    b.app.make(Action::Save);
    b.app.choose(0);
    b.paint();
    let p = b.app.tabs.first_mut().unwrap();
    let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { panic!() };
    let bytes = e.bytes(&v.workbook).unwrap();
    let ods = odf::sheets::from_xlsx(&bytes).unwrap().bytes;
    for (name, bytes) in [("a.xlsx", bytes), ("a.ods", ods)] {
        let file = t.join(name);
        std::fs::write(&file, bytes).unwrap();
        let mut b = Bench::new();
        b.app.open(file);
        b.wait();
        assert!(b.app.tabs[0].editor.is_none());
        b.app.sheet_view().unwrap().pick(vec![Item::Control(0)]);
        let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("{name}: nothing copied") };
        let mut m = crate::clip::Memory(Some(crate::clip::Offer::new(s, b.app.take_extra())));
        let mut other = Bench::new();
        other.app.make(Action::NewDocument);
        other.paint();
        other.app.paste_from(&mut m);
        other.paint();
        assert_eq!(cell(&mut other, 0, 0), "Pan", "{name}: {}", note(&other));
    }
}
