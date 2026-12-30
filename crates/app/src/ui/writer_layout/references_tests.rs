//! Cross-references, contents options and citations, from the interface.
use super::super::tests::Bench;
use super::dialog::{Target, Value};
use super::tools_tests::{accept, bench, set, texts, vw};
use super::*;

fn key(b: &mut Bench, k: Key) {
    b.app.key(k, Mods::default(), None);
}
fn write(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
/// Two headings and a paragraph, with the cursor at its end.
fn headings() -> Bench {
    let mut b = bench("Uno");
    let h = vw(&mut b).editor_mut().unwrap().styles().into_iter().find(|s| s.1 == "Título 1").unwrap().0;
    for t in ["Dos", "Ver "] {
        let h = h.clone();
        b.app.edit_word(|e, s| e.paragraphs_with(s, &document::edit::ParaFormat::Style(h)));
        key(&mut b, Key::Enter);
        write(&mut b, t);
    }
    b.paint();
    b
}
fn tick(b: &mut Bench, i: usize) {
    if let Value::Check(x) = &mut b.app.writer_layout.dialog.as_mut().unwrap().fields[i].1 {
        *x = !*x;
    }
}
fn choose(b: &mut Bench, i: usize, n: usize) {
    if let Value::Choose(x, _) = &mut b.app.writer_layout.dialog.as_mut().unwrap().fields[i].1 {
        *x = n;
    }
}
fn change(b: &mut Bench, i: u8) {
    b.app.writer_layout_cmd(Am::Change(i, 1));
}

#[test]
fn cross_reference_from_the_dialog() {
    let mut b = headings();
    b.app.writer_layout_cmd(Am::Reference);
    b.paint();
    // Typing looks for it in the list.
    write(&mut b, "do");
    b.paint();
    accept(&mut b);
    assert_eq!(texts(&mut b)[2], "Ver Dos");
    b.app.make(Action::Undo);
    assert_eq!(texts(&mut b)[2], "Ver ");
    b.app.writer_layout_cmd(Am::Reference);
    key(&mut b, Key::Down);
    change(&mut b, 2);
    accept(&mut b);
    assert_eq!(texts(&mut b)[2], "Ver 1");
    // A heading without a number says so and the dialog stays.
    b.app.writer_layout_cmd(Am::Reference);
    change(&mut b, 2);
    change(&mut b, 2);
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().unwrap().error.is_some());
    key(&mut b, Key::Esc);
}
#[test]
fn another_kind_changes_the_list() {
    let mut b = headings();
    b.app.edit_word(|e, s| e.insert_caption(s, "Figura", "Mapa"));
    b.app.writer_layout_cmd(Am::Reference);
    let shown = |b: &Bench| match &b.app.writer_layout.dialog.as_ref().unwrap().fields[1].1 {
        Value::List(l) => l.items.iter().map(|x| x.1.clone()).collect::<Vec<_>>(),
        _ => vec![],
    };
    assert_eq!(shown(&b), ["Uno", "Dos"]);
    change(&mut b, 0);
    assert_eq!(shown(&b), ["Figura 1. Mapa".to_string()].map(|s| shown(&b).first().filter(|x| x.starts_with("Figura 1")).cloned().unwrap_or(s)));
    accept(&mut b);
    assert!(texts(&mut b).iter().any(|t| t.contains("Figura 1")));
}
/// One that lists what is marked in the text and no heading has none either after its dialog.
#[test]
fn contents_without_headings_go_on_without_them() {
    for (styles, marks) in [(vec![], Some(ooxml::word_fields::TocMarks { name: None, levels: [1, 9] })), (vec![("Nadie".to_string(), 1)], None)] {
        let mut b = headings();
        let o = document::edit::TocOptions { levels: 0, styles, marks, ..Default::default() };
        b.app.edit_with_pages(|e, s, page| Ok((e.put_toc(s, &o, page)?, ())));
        for levels in [0, 1] {
            b.app.writer_layout_cmd(Am::Contents);
            b.paint();
            assert_eq!(b.app.writer_layout.dialog.as_ref().unwrap().selected(1), 0);
            for _ in 0..levels {
                b.app.writer_layout_cmd(Am::Change(1, 1));
            }
            accept(&mut b);
            assert_eq!(vw(&mut b).editor().unwrap().toc_options().unwrap().levels, levels);
            assert_eq!(texts(&mut b).iter().any(|t| t == "Dos\t1"), levels > 0);
        }
    }
}
#[test]
fn contents_with_options_and_f9() {
    let mut b = headings();
    b.app.writer_layout_cmd(Am::Contents);
    b.paint();
    set(&mut b, 0, "Contenido");
    b.app.writer_layout_cmd(Am::Change(1, -1));
    accept(&mut b);
    let t = texts(&mut b);
    assert!(t.iter().any(|t| t == "Contenido") && t.iter().any(|t| t == "Dos\t1"), "{t:?}");
    // The dialog shows the options of the one there is.
    b.app.writer_layout_cmd(Am::Contents);
    let d = b.app.writer_layout.dialog.as_ref().unwrap();
    assert_eq!((d.text(0).as_str(), d.selected(1)), ("Contenido", 1));
    key(&mut b, Key::Esc);
    // A new heading is there after F9, and one undo takes it all back.
    b.app.edit_word(|e, _| {
        let p = e.titles()[0].0;
        let at = document::edit::TextPos { p, i: 3 };
        e.write((at, at), "XX", &[])
    });
    let before = texts(&mut b);
    key(&mut b, Key::F9);
    assert!(texts(&mut b).iter().any(|t| t == "UnoXX\t1"));
    b.app.make(Action::Undo);
    assert_eq!(texts(&mut b), before);
    // The number each page has, not its place.
    b.app.edit_word(|e, s| {
        let mut p = document::edit::PageSetup::from_section(&e.doc.sections[0]);
        p.page_num_start = Some(7);
        e.page_format(s, &p)
    });
    key(&mut b, Key::F9);
    assert!(texts(&mut b).iter().any(|t| t == "Dos\t7"));
    // And written as its section does.
    b.app.edit_word(|e, s| {
        let mut p = document::edit::PageSetup::from_section(&e.doc.sections[0]);
        p.page_num_format = "lowerRoman".into();
        e.page_format(s, &p)
    });
    key(&mut b, Key::F9);
    assert!(texts(&mut b).iter().any(|t| t == "Dos\tvii"));
}
#[test]
fn cite_with_a_new_source() {
    let mut b = bench("Hola ");
    b.app.writer_layout_cmd(Am::Citation);
    // There are none: the form of a new one.
    assert!(matches!(b.app.writer_layout.dialog.as_ref().unwrap().para, Target::Source(..)));
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().unwrap().error.is_some());
    set(&mut b, 1, "Pérez, Ana");
    set(&mut b, 2, "Mapas");
    set(&mut b, 3, "2020");
    accept(&mut b);
    assert_eq!(texts(&mut b), ["Hola (Pérez, 2020)"]);
    b.app.make(Action::Undo);
    assert_eq!(texts(&mut b), ["Hola "]);
    b.app.make(Action::Redo);
    b.app.writer_layout_cmd(Am::Bibliography);
    assert_eq!(texts(&mut b).len(), 3);
    // By number.
    b.app.writer_layout_cmd(Am::Sources);
    b.paint();
    change(&mut b, 1);
    change(&mut b, 1);
    change(&mut b, 2);
    accept(&mut b);
    assert!(texts(&mut b).iter().any(|t| t == "Hola [1]"), "{:?}", texts(&mut b));
    // Citing the one there is.
    b.app.writer_layout_cmd(Am::Citation);
    set(&mut b, 1, "7");
    accept(&mut b);
    assert!(texts(&mut b).iter().any(|t| t == "Hola [1] [1, p. 7]"), "{:?}", texts(&mut b));
}
#[test]
fn table_size_borders_and_sharing_out() {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.insert_table(s, 2, 3));
    b.paint();
    b.app.writer_layout_cmd(Am::TableSize);
    b.paint();
    set(&mut b, 0, "3");
    set(&mut b, 1, "2");
    accept(&mut b);
    let measures = |b: &mut Bench| {
        let v = vw(b);
        let p = v.current_selection().unwrap().1.p;
        (v.table_measures(p).unwrap(), v.editor().unwrap().row_height(p))
    };
    let ((w, _), h) = measures(&mut b);
    assert!((w[0] - 3. * CM).abs() < 0.2 && (w[1] - w[0]).abs() > 10., "{w:?}");
    assert!((h.unwrap().0 - 2. * CM).abs() < 0.2);
    // One that does not fit is kept, and it says how much of it is seen.
    let note = |b: &Bench| b.app.tabs[b.app.current].note.clone().unwrap_or_default();
    assert!(!note(&b).contains("cm"), "{}", note(&b));
    b.app.writer_layout_cmd(Am::TableSize);
    set(&mut b, 0, "40");
    accept(&mut b);
    let ((w, _), _) = measures(&mut b);
    assert!(w[0] < 20. * CM && note(&b).contains(&cm(w[0])), "{w:?} {}", note(&b));
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!(measures(&mut b).1, None);
    b.app.make(Action::Redo);
    b.app.writer_layout_cmd(Am::Distribute(true));
    let ((w, _), _) = measures(&mut b);
    assert!(w.iter().all(|x| (x - w[0]).abs() < 0.2), "{w:?}");
    b.app.writer_layout_cmd(Am::Distribute(false));
    b.app.writer_layout_cmd(Am::TableBorders);
    b.paint();
    b.app.writer_layout_cmd(Am::Color(3, Some(0xC00000)));
    accept(&mut b);
    let bare = |b: &mut Bench| {
        b.paint();
        vw(b).pages.iter().flat_map(|g| &g.tables).flat_map(|t| &t.cells).flat_map(|c| c.bare).filter(|x| *x).count()
    };
    assert_eq!(bare(&mut b), 0);
    // With only a cursor it is for the whole table, and every edge is hinted once.
    b.app.writer_layout_cmd(Am::TableBorders);
    b.paint();
    b.app.writer_layout_cmd(Am::Change(1, -1));
    // The room to the text too, in the same step.
    let room = |b: &mut Bench| {
        let v = vw(b);
        let p = v.current_selection().unwrap().1.p;
        v.editor().unwrap().cell_text(p).unwrap().margin
    };
    let was = room(&mut b);
    set(&mut b, 5, "0,4");
    accept(&mut b);
    assert_eq!(bare(&mut b), 4 * 2 + 3 * 3);
    assert!(room(&mut b).iter().all(|m| (m - 0.4 * CM).abs() < 0.1), "{:?}", room(&mut b));
    b.app.make(Action::Undo);
    assert_eq!((bare(&mut b), room(&mut b)), (0, was));
    b.app.make(Action::Redo);
    // Out of a table it says so.
    b.app.edit_word(|e, s| e.remove_table(s.1));
    b.app.writer_layout_cmd(Am::TableBorders);
    assert!(b.app.writer_layout.dialog.is_none());
}
#[test]
fn named_sections_from_their_dialog() {
    let mut b = bench("Uno");
    let names = |b: &mut Bench| vw(b).with_editor(|e| e.named_sections()).unwrap();
    // The first one goes straight to its form.
    b.app.writer_layout_cmd(Am::NamedSections);
    b.paint();
    set(&mut b, 0, "Resumen");
    tick(&mut b, 1);
    accept(&mut b);
    assert_eq!(names(&mut b), [document::NamedSection { name: "Resumen".into(), hidden: false, protected: true, ..Default::default() }]);
    let before = vw(&mut b).with_editor(|e| e.start().p).unwrap();
    b.app.edit_word(|e, s| e.write((e.start(), e.start()), "x", &[]).or(Ok(s)));
    assert_eq!(vw(&mut b).with_editor(|e| e.paragraph(before).unwrap().text()).unwrap(), "Uno");
    // Then they are listed, the one with the cursor chosen.
    b.app.writer_layout_cmd(Am::NamedSections);
    b.paint();
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.fields.len() == 8));
    set(&mut b, 0, " ");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 0, "Otra");
    tick(&mut b, 2);
    accept(&mut b);
    assert!(names(&mut b)[0].hidden && names(&mut b)[0].name == "Otra");
    b.paint();
    b.app.make(Action::Undo);
    b.app.writer_layout_cmd(Am::NamedSections);
    b.app.writer_layout_cmd(Am::Accept);
    tick(&mut b, 7);
    accept(&mut b);
    assert!(names(&mut b).is_empty());
}
/// A file is only read once its path has been seen and accepted, and a condition says whether it is hidden.
#[test]
fn a_section_with_a_file_and_a_condition() {
    let dir = testdir::TempDir::new("linked-section");
    let docx = |t: &str| {
        let mut e = document::edit::Editor::blank();
        let s = e.start();
        e.write((s, s), t, &[]).unwrap();
        e.bytes().unwrap()
    };
    std::fs::write(dir.join("other one.docx"), docx("from the file")).unwrap();
    std::fs::write(dir.join("own.docx"), docx("Uno")).unwrap();
    std::fs::write(dir.join("notes.csv"), "a").unwrap();
    let mut b = Bench::new();
    b.app.open(dir.join("own.docx"));
    b.wait();
    b.paint();
    let body = |b: &mut Bench| vw(b).with_editor(|e| e.doc.sections[0].blocks.iter().filter_map(|x| if let document::Block::Paragraph(p) = x { Some(p.text()) } else { None }).collect::<Vec<_>>()).unwrap();
    let answer = |b: &mut Bench| b.app.make(Action::Dialog(crate::ui::dialog::Act::Accept));
    b.app.writer_layout_cmd(Am::NamedSections);
    b.paint();
    set(&mut b, 5, "other one.docx");
    accept(&mut b);
    assert!(b.app.dialog.is_some() && body(&mut b)[0] == "Uno");
    let s = vw(&mut b).with_editor(|e| e.named_sections()).unwrap().remove(0);
    assert_eq!((s.link.as_ref().unwrap().href.as_str(), section_file::shown(&s)), ("../other%20one.docx", "other one.docx".to_string()));
    answer(&mut b);
    b.wait_for(|e| matches!(e, Event::Compare(crate::ui::compare::Message::Done { .. })));
    assert_eq!(body(&mut b)[0], "from the file");
    // Nothing is asked if it is not touched, nor read if it is not a text.
    let open = |b: &mut Bench, k: usize, t: &str| {
        b.app.writer_layout_cmd(Am::NamedSections);
        b.paint();
        // The list first, with the one chosen in it.
        b.app.writer_layout_cmd(Am::Row(0, 1));
        b.app.writer_layout_cmd(Am::Accept);
        if !t.is_empty() {
            set(b, k, t);
        }
        accept(b);
    };
    open(&mut b, 0, "");
    assert!(b.app.dialog.is_none());
    for bad in ["notes.csv", "no.docx", "own.docx"] {
        open(&mut b, 5, bad);
        assert!(b.app.dialog.is_none(), "{bad}");
        b.app.make(Action::Undo);
    }
    // Nor from another machine: that is not even written.
    b.app.writer_layout_cmd(Am::NamedSections);
    b.paint();
    b.app.writer_layout_cmd(Am::Row(0, 1));
    b.app.writer_layout_cmd(Am::Accept);
    set(&mut b, 5, "//server/x.docx");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()) && b.app.dialog.is_none());
    b.app.writer_layout.dialog = None;
    open(&mut b, 4, "1 == 1");
    assert!(vw(&mut b).with_editor(|e| e.named_sections()).unwrap()[0].hidden && !body(&mut b).concat().contains("file"));
    // Shown by hand, there is no condition any more.
    b.app.writer_layout_cmd(Am::NamedSections);
    b.paint();
    b.app.writer_layout_cmd(Am::Row(0, 1));
    b.app.writer_layout_cmd(Am::Accept);
    tick(&mut b, 2);
    accept(&mut b);
    let s = vw(&mut b).with_editor(|e| e.named_sections()).unwrap().remove(0);
    assert!(!s.hidden && s.condition.is_none() && s.link.is_some(), "{s:?}");
}
#[test]
fn password_of_a_named_section() {
    let mut b = bench("Uno");
    let section = |b: &mut Bench| vw(b).with_editor(|e| e.named_sections()).unwrap().remove(0);
    let title = |b: &Bench| b.app.dialog.as_ref().map(|_| ());
    b.app.writer_layout_cmd(Am::NamedSections);
    b.paint();
    set(&mut b, 0, "Resumen");
    tick(&mut b, 3);
    b.app.writer_layout_cmd(Am::Accept);
    // Typed twice, and the same.
    assert!(b.app.writer_layout.dialog.is_none() && title(&b).is_some());
    let fill = |b: &mut Bench, v: &[(u8, &str)]| {
        for (id, t) in v {
            b.app.dialog.as_mut().unwrap().set(*id, t);
        }
        b.app.make(Action::Dialog(crate::ui::dialog::Act::Accept));
    };
    fill(&mut b, &[(1, "")]);
    fill(&mut b, &[(1, "clavé"), (2, "clave")]);
    assert!(title(&b).is_some() && vw(&mut b).with_editor(|e| e.named_sections()).unwrap().is_empty());
    fill(&mut b, &[(1, "clavé"), (2, "clavé")]);
    assert!(title(&b).is_none());
    let s = section(&mut b);
    assert!(s.protected && s.key.as_ref().unwrap().opens("clavé") == Some(true));
    // Changing it asks for it.
    let open = |b: &mut Bench, with: &str| {
        b.app.writer_layout_cmd(Am::NamedSections);
        b.paint();
        b.app.writer_layout_cmd(Am::Accept);
        assert!(b.app.writer_layout.dialog.is_none() && title(b).is_some());
        fill(b, &[(1, "mala")]);
        assert!(b.app.writer_layout.dialog.is_none() && title(b).is_some());
        fill(b, &[(1, with)]);
        assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.fields.len() == 8) && title(b).is_none());
    };
    open(&mut b, "clavé");
    set(&mut b, 0, "Otra");
    accept(&mut b);
    let t = section(&mut b);
    assert!(t.name == "Otra" && t.key == s.key);
    // Without protection there is no password.
    open(&mut b, "clavé");
    tick(&mut b, 1);
    accept(&mut b);
    let t = section(&mut b);
    assert!(!t.protected && t.key.is_none());
}
#[test]
fn turned_page_columns_notes_and_shapes() {
    let mut b = bench("Uno");
    b.app.writer_layout_cmd(Am::TurnPage);
    let section = |b: &mut Bench| vw(b).section().unwrap().clone();
    assert!(section(&mut b).width > section(&mut b).height);
    b.app.make(Action::Undo);
    b.app.writer_layout_cmd(Am::ColumnsDialog);
    b.paint();
    set(&mut b, 0, "3");
    set(&mut b, 2, "2; 4,5");
    accept(&mut b);
    let w = section(&mut b).column_widths;
    assert!(w.len() == 3 && (w[1].0 - 4.5 * CM).abs() < 0.2, "{w:?}");
    // The same widths again change nothing; more columns than widths are not accepted.
    b.app.writer_layout_cmd(Am::ColumnsDialog);
    set(&mut b, 0, "7");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.is_some());
    set(&mut b, 2, "");
    accept(&mut b);
    let s = section(&mut b);
    assert!(s.columns == 7 && s.column_widths.is_empty(), "{}", s.columns);
    b.app.writer_layout_cmd(Am::NotesDialog);
    b.paint();
    set(&mut b, 1, "5");
    accept(&mut b);
    assert_eq!(vw(&mut b).with_editor_mut(|e| (e.note_numbering(false).start, e.note_numbering(true).start)).unwrap(), (5, 1));
    b.app.writer_layout_cmd(Am::NotesDialog);
    choose(&mut b, 2, 2);
    choose(&mut b, 3, 1);
    choose(&mut b, 8, 1);
    accept(&mut b);
    let n = |b: &mut Bench, end| vw(b).with_editor_mut(|e| e.note_numbering(end)).unwrap();
    let (f, g) = (n(&mut b, false), n(&mut b, true));
    assert_eq!((f.start, f.restart, f.place), (5, document::NoteRestart::Page, document::NotePlace::Beneath));
    assert_eq!((g.start, g.restart, g.place), (1, document::NoteRestart::Section, document::NotePlace::Foot));
    // The signs go in the notes there are, and the line above them has its own dialog.
    b.app.writer_layout_cmd(Am::NotesDialog);
    set(&mut b, 5, ")");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    b.app.writer_layout.dialog = None;
    b.app.edit_word(|e, _| {
        let at = e.start();
        e.insert_note((at, at), false)?;
        Ok((at, at))
    });
    b.app.writer_layout_cmd(Am::NotesDialog);
    set(&mut b, 5, ")");
    accept(&mut b);
    assert_eq!(vw(&mut b).with_editor_mut(|e| e.note_signs(false)).unwrap().unwrap(), ["", ")"]);
    let line = |b: &mut Bench| vw(b).with_editor(|e| e.doc.note_line).unwrap();
    b.app.writer_layout_cmd(Am::NoteLineDialog);
    b.paint();
    accept(&mut b);
    assert_eq!(line(&mut b), None);
    b.app.writer_layout_cmd(Am::NoteLineDialog);
    set(&mut b, 1, "0");
    b.app.writer_layout_cmd(Am::Accept);
    assert!(b.app.writer_layout.dialog.as_ref().is_some_and(|d| d.error.is_some()));
    set(&mut b, 1, "50 %");
    set(&mut b, 2, "1,5");
    choose(&mut b, 4, 2);
    accept(&mut b);
    let l = line(&mut b).unwrap();
    assert!((l.width - 0.5).abs() < 0.01 && l.thickness == 1.5 && l.side == 1, "{l:?}");
    b.app.writer_layout_cmd(Am::NoteLineDialog);
    tick(&mut b, 0);
    accept(&mut b);
    assert_eq!(line(&mut b).unwrap().thickness, 0.);
    b.app.make(Action::Undo);
    assert_eq!(line(&mut b).unwrap().thickness, 1.5);
    b.app.writer_layout_cmd(Am::MoreShapes);
    b.paint();
    accept(&mut b);
    assert!(b.app.writer_layout.dialog.is_none() && b.app.draws_shape());
    b.key(Key::Enter, false);
    let x = vw(&mut b).with_editor_mut(|e| e.bytes().unwrap()).unwrap();
    let x = ooxml::Package::from_bytes(x).unwrap().part("word/document.xml").unwrap();
    assert!(String::from_utf8_lossy(&x).contains("<a:prstGeom prst="));
}
#[test]
fn selected_text_is_dragged() {
    let mut b = bench("uno dos");
    let select = |b: &mut Bench, i: u32, j: u32| {
        let v = vw(b);
        let p = v.editor().unwrap().start().p;
        v.go_to_pos((document::edit::TextPos { p, i }, document::edit::TextPos { p, i: j }));
        b.paint();
    };
    let text = |b: &mut Bench| texts(b).join("|");
    // Where the selected text is on the screen: the points that hold it.
    let held = |b: &mut Bench| {
        let v = vw(b);
        (100..500).step_by(4).flat_map(|y| (0..1000).step_by(3).map(move |x| (x as f32, y as f32))).filter(|p| v.holds_selection(p.0, p.1)).collect::<Vec<_>>()
    };
    let drag = |b: &mut Bench, from: (f32, f32), to: (f32, f32), ctrl: bool| {
        b.app.press(from.0, from.1, Mods { ctrl, ..Default::default() }, 1);
        b.app.move_to(to.0, to.1);
        b.paint();
        b.app.release(to.0, to.1);
        b.paint();
    };
    select(&mut b, 4, 7);
    let end = *held(&mut b).last().unwrap();
    select(&mut b, 0, 4);
    let start = held(&mut b)[0];
    drag(&mut b, start, (end.0 + 30., end.1), false);
    assert_eq!(text(&mut b), "dosuno ");
    b.app.make(Action::Undo);
    assert_eq!(text(&mut b), "uno dos");
    select(&mut b, 0, 4);
    drag(&mut b, start, (end.0 + 30., end.1), true);
    assert_eq!(text(&mut b), "uno dosuno ");
    b.app.make(Action::Undo);
    // A click without moving only puts the cursor there.
    select(&mut b, 0, 4);
    drag(&mut b, start, start, false);
    assert!(text(&mut b) == "uno dos" && !vw(&mut b).has_selection());
}
#[test]
fn autotext_kept_and_written() {
    let mut b = bench("Un saludo");
    let ctrl_f3 = |b: &mut Bench| b.app.key(Key::F3, Mods { ctrl: true, ..Default::default() }, None);
    b.app.make(Action::All);
    b.app.make(Action::Bold);
    ctrl_f3(&mut b);
    b.paint();
    set(&mut b, 0, "El saludo");
    set(&mut b, 1, "sal");
    accept(&mut b);
    let _ = b.app.in_word(|v, _| {
        let s = document::edit::TextPos { i: 9, ..v.editor().unwrap().start() };
        v.go_to_pos((s, s));
        Ok(())
    });
    b.app.edit_word(|e, s| e.write(s, " y sal", &[]));
    // F3 does the same with a name.
    b.app.key(Key::F3, Mods::default(), None);
    assert_eq!(texts(&mut b), ["Un saludo y Un saludo"]);
    b.app.make(Action::Undo);
    ctrl_f3(&mut b);
    assert_eq!(texts(&mut b), ["Un saludo y Un saludo"]);
    // Nothing with that name: the list, to put one in or take it off.
    ctrl_f3(&mut b);
    b.paint();
    accept(&mut b);
    assert_eq!(texts(&mut b), ["Un saludo y Un saludoUn saludo"]);
    ctrl_f3(&mut b);
    b.app.writer_layout_cmd(Am::Change(1, 1));
    accept(&mut b);
    ctrl_f3(&mut b);
    assert!(b.app.writer_layout.dialog.is_none());
}
#[test]
fn a_click_in_the_empty_part_of_a_cell_stays_in_it() {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.insert_table(s, 2, 2));
    // The first cell has five lines; the one beside, none.
    b.app.edit_word(|e, s| e.paste_text(s, "a\nb\nc\nd\ne"));
    b.paint();
    let v = vw(&mut b);
    let cells: Vec<_> = v.pages[0].tables[0].cells.iter().map(|c| c.bbox).collect();
    let texts: Vec<_> = v.pages[0].texts.iter().map(|t| (t.x, t.y, t.source.p)).collect();
    let [x, y, w, h] = cells[1];
    let own = texts.iter().find(|t| t.0 >= x && t.1 < y + h).unwrap().2;
    let ((ox, oy), k) = (v.origin(0), v.k());
    v.press(ox + (x + w / 2.) * k, oy + (y + h - 3.) * k, false, 1);
    assert_eq!(v.current_selection().unwrap().1.p, own);
}
#[test]
fn moving_a_chapter_brings_the_references_up_to_date() {
    use document::edit::{chapter_library, RefShow};
    let mut b = headings();
    b.app.edit_word(|e, s| {
        let s = e.set_chapters(s, Some(&chapter_library("Capítulo")[0]))?;
        let one = e.reference_targets().into_iter().find(|t| t.text == "Uno").ok_or("")?;
        e.insert_cross_reference(s, &one, RefShow::Number, true, &|_| None)
    });
    assert_eq!(texts(&mut b), ["Uno", "Dos", "Ver 1"]);
    let one = vw(&mut b).editor().unwrap().start();
    vw(&mut b).go_to(one);
    b.app.writer_layout_cmd(Am::Navigator);
    b.paint();
    b.app.writer_layout_cmd(Am::Chapter(false));
    assert_eq!(texts(&mut b), ["Dos", "Ver 2", "Uno"]);
    b.app.make(Action::Undo);
    assert_eq!(texts(&mut b), ["Uno", "Dos", "Ver 1"]);
}
#[test]
fn the_caption_of_a_table_goes_above_it() {
    let mut b = bench("");
    b.app.edit_word(|e, s| e.insert_table(s, 2, 1));
    b.app.writer_layout_cmd(Am::Legend);
    set(&mut b, 1, "Ventas");
    accept(&mut b);
    assert_eq!(texts(&mut b)[..3], ["Tabla 1: Ventas", "", ""]);
}
/// What each entry is made of is typed or chosen, level by level, and the box of the page numbers follows it.
#[test]
fn contents_with_entries_made_by_hand() {
    use super::contents_ui::{ADD_PART, ENTRY, LEVEL, PAGES};
    let mut b = headings();
    b.app.edit_word(|e, s| {
        let at = document::edit::TextPos { p: e.titles()[1].0, i: 0 };
        let h = e.styles().into_iter().find(|s| s.1 == "Título 2").unwrap().0;
        e.paragraphs_with((at, at), &document::edit::ParaFormat::Style(h)).map(|_| s)
    });
    b.app.writer_layout_cmd(Am::Contents);
    b.paint();
    let said = |b: &Bench| b.app.writer_layout.dialog.as_ref().unwrap().text(ENTRY);
    let pages = |b: &Bench| b.app.writer_layout.dialog.as_ref().unwrap().is_checked(PAGES);
    assert_eq!((said(&b).as_str(), pages(&b)), ("{número}{texto}{tabulación}{página}", true));
    set(&mut b, ENTRY, "{texto} (");
    b.app.form_changed();
    assert!(!pages(&b));
    // The last of the list to choose from: the page.
    b.app.writer_layout_cmd(Am::Change(ADD_PART as u8, -1));
    assert_eq!((said(&b).as_str(), pages(&b)), ("{texto} ({página}", true));
    set(&mut b, ENTRY, "{texto} ({página})");
    // Another level has its own; one that is not understood stays there.
    b.app.writer_layout_cmd(Am::Change(LEVEL as u8, 1));
    b.app.writer_layout_cmd(Am::Change(LEVEL as u8, 1));
    set(&mut b, ENTRY, "{nada}");
    b.app.writer_layout_cmd(Am::Change(LEVEL as u8, -1));
    let d = b.app.writer_layout.dialog.as_ref().unwrap();
    assert!(d.selected(LEVEL) == 2 && d.error.as_ref().is_some_and(|e| e.contains("nada")));
    set(&mut b, ENTRY, "– {tabulación 1,5}{texto}");
    b.app.writer_layout_cmd(Am::Change(LEVEL as u8, -1));
    assert_eq!(said(&b), "{texto} ({página})");
    accept(&mut b);
    let t = texts(&mut b);
    assert!(t.iter().any(|t| t == "Uno (1)") && t.iter().any(|t| t == "– \tDos"), "{t:?}");
    // It is all there the next time, and without page numbers it goes on being so.
    b.app.writer_layout_cmd(Am::Contents);
    assert_eq!(said(&b), "{texto} ({página})");
    b.app.writer_layout_cmd(Am::Focus(PAGES as u8));
    assert_eq!((said(&b).as_str(), pages(&b)), ("{texto} ()", false));
    key(&mut b, Key::Esc);
}
/// A second one, of its chapter only, is put once, and each one is changed apart.
#[test]
fn another_table_of_contents_of_its_chapter() {
    use super::contents_ui::{SCOPE, WHICH};
    let mut b = headings();
    b.app.writer_layout_cmd(Am::Contents);
    b.paint();
    accept(&mut b);
    let count = |b: &mut Bench| vw(b).editor().unwrap().toc_count();
    assert_eq!(count(&mut b), 1);
    // In the text of the chapter.
    b.app.edit_word(|e, _| {
        let p = e.titles()[0].0;
        let at = document::edit::TextPos { p, i: 3 };
        e.split((at, at))
    });
    b.app.writer_layout_cmd(Am::Contents);
    b.paint();
    set(&mut b, 0, "Otro");
    b.app.writer_layout_cmd(Am::Change(WHICH as u8, 1));
    let d = b.app.writer_layout.dialog.as_ref().unwrap();
    assert_eq!((d.selected(WHICH), d.text(0).as_str()), (1, "Índice"));
    set(&mut b, 0, "En este capítulo");
    b.app.writer_layout_cmd(Am::Change(SCOPE as u8, 1));
    accept(&mut b);
    assert_eq!(count(&mut b), 2);
    assert_eq!(texts(&mut b).iter().filter(|t| *t == "En este capítulo").count(), 1);
    b.app.writer_layout_cmd(Am::Contents);
    let d = b.app.writer_layout.dialog.as_ref().unwrap();
    assert_eq!((d.selected(WHICH), d.text(0).as_str(), d.selected(SCOPE)), (0, "En este capítulo", 1));
    // They go in the order of the text.
    b.app.writer_layout_cmd(Am::Change(WHICH as u8, 1));
    let d = b.app.writer_layout.dialog.as_ref().unwrap();
    assert_eq!((d.text(0).as_str(), d.selected(SCOPE)), ("Índice", 0));
    key(&mut b, Key::Esc);
    b.app.make(Action::Undo);
    assert_eq!(count(&mut b), 1);
}
/// The bookmarks are among what is referred to, also when there is nothing else.
#[test]
fn a_bookmark_is_referred_to() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.prepare_word().unwrap();
    b.app.edit_word(|e, s| {
        e.write(s, "Hola", &[])?;
        let a = e.start();
        e.set_bookmark((a, document::edit::TextPos { i: 4, ..a }), "sitio")?;
        e.split((document::edit::TextPos { i: 4, ..a }, document::edit::TextPos { i: 4, ..a }))
    });
    b.app.writer_layout_cmd(Am::Reference);
    assert_eq!(b.app.writer_layout.dialog.as_ref().unwrap().selected(0), 0);
    accept(&mut b);
    assert_eq!(texts(&mut b), ["Hola", "Hola"]);
    b.app.writer_layout_cmd(Am::Reference);
    change(&mut b, 2);
    accept(&mut b);
    assert_eq!(texts(&mut b), ["Hola", "Hola1"]);
}
/// In a long document the pages after the contents come later: their numbers wait for them.
#[test]
fn contents_of_a_long_document_have_the_pages_it_leaves() {
    let mut b = bench("Uno");
    let h = vw(&mut b).editor_mut().unwrap().styles().into_iter().find(|s| s.1 == "Título 1").unwrap().0;
    b.app.edit_word(|e, s| {
        let mut s = e.paragraphs_with(s, &document::edit::ParaFormat::Style(h.clone()))?;
        for i in 0..70 {
            s = e.page_break(s)?;
            s = e.write(s, &format!("Capítulo {i}"), &[])?;
            s = e.paragraphs_with(s, &document::edit::ParaFormat::Style(h.clone()))?;
        }
        Ok(s)
    });
    b.paint();
    vw(&mut b).finish_layout();
    assert!(vw(&mut b).pages.len() > 60);
    key(&mut b, Key::Home);
    b.app.key(Key::Home, Mods { ctrl: true, ..Default::default() }, None);
    let o = document::edit::TocOptions { levels: 1, ..Default::default() };
    b.app.edit_with_pages(|e, s, page| Ok((e.put_toc(s, &o, page)?, ())));
    vw(&mut b).finish_layout();
    let pages = vw(&mut b).pages.len();
    let t = texts(&mut b);
    let last = t.iter().find(|t| t.starts_with("Capítulo 69\t")).unwrap();
    assert_eq!(last, &format!("Capítulo 69\t{pages}"));
    assert!(!t.iter().any(|t| t.ends_with("\t?")));
}
/// A heading with a page break before its words is in the page of its words, for the contents and for a
/// reference to its page.
#[test]
fn a_heading_after_a_break_of_its_own_is_in_the_next_page() {
    let mut b = headings();
    b.app.edit_word(|e, s| {
        let p = e.titles()[1].0;
        let at = document::edit::TextPos { p, i: 0 };
        e.write((at, at), "\u{c}", &[])?;
        Ok(s)
    });
    b.paint();
    assert_eq!(vw(&mut b).pages.len(), 2);
    b.app.writer_layout_cmd(Am::Reference);
    b.paint();
    write(&mut b, "do");
    change(&mut b, 2);
    b.paint();
    accept(&mut b);
    let said = |b: &mut Bench| texts(b).into_iter().find(|t| t.starts_with("Ver ")).unwrap();
    assert_eq!(said(&mut b), "Ver 2");
    let o = document::edit::TocOptions { levels: 1, ..Default::default() };
    b.app.edit_with_pages(|e, s, page| Ok((e.put_toc(s, &o, page)?, ())));
    key(&mut b, Key::F9);
    let t = texts(&mut b);
    assert!(t.iter().any(|t| t.ends_with("Dos\t2")), "{t:?}");
}
