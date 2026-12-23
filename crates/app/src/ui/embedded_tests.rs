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
    assert_eq!(b.app.find_object(0, Place::Slide(0, id), &[super::print(&docx)]), Some(Place::Slide(1, id)));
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
                assert!(q.part("Object 1/content.xml").is_ok(), "{name}");
            } else {
                assert!(q.names().any(|n| n.contains("/embeddings/") && n.ends_with(".xlsx")), "{name}: {:?}", q.names().collect::<Vec<_>>());
            }
        }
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
