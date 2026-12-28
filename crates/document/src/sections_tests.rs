//! Turned pages, columns, whole documents and the numbers of the notes.
use crate::compare::{run, Task};
use crate::edit::*;
use crate::index_tests::{editor_with, part};

fn at(e: &Editor, s: &str) -> TextPos {
    let mut p = e.start().p;
    loop {
        if e.logical(p) == s {
            return TextPos { p, i: 0 };
        }
        p = e.neighbor(p, 1).expect("ese texto no está");
    }
}
fn lines(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.sections {
        crate::paragraphs(&s.blocks, &mut |p| v.push(p.text()));
    }
    v
}
fn paragraphs(v: &[&str]) -> String {
    v.iter().map(|t| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>")).collect()
}
fn wide(e: &Editor) -> Vec<bool> {
    e.doc.sections.iter().map(|s| s.width > s.height).collect()
}

#[test]
fn a_turned_page_in_the_middle() {
    let mut e = editor_with(&paragraphs(&["a", "b", "c", "d"]));
    let before = lines(&e);
    e.turned_page((at(&e, "b"), at(&e, "c"))).unwrap();
    assert_eq!((wide(&e), lines(&e)), (vec![false, true, false], before.clone()));
    assert_eq!(e.doc.sections[1].width, e.doc.sections[0].height);
    e.undo(false);
    assert_eq!(wide(&e), [false]);
    // At the start, at the end, and all of it.
    e.turned_page((at(&e, "a"), at(&e, "a"))).unwrap();
    assert_eq!(wide(&e), [true, false]);
    e.undo(false);
    e.turned_page((at(&e, "d"), at(&e, "d"))).unwrap();
    assert_eq!(wide(&e), [false, true]);
    // And back, now that it is a section of its own.
    e.turned_page((at(&e, "d"), at(&e, "d"))).unwrap();
    assert_eq!((wide(&e), lines(&e)), (vec![false, false], before));
    assert!(e.turned_page((at(&e, "a"), at(&e, "d"))).is_err());
}
#[test]
fn a_table_on_a_turned_page() {
    let t = "<w:tbl><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let mut e = editor_with(&format!("{t}{}", paragraphs(&["a"])));
    e.turned_page((at(&e, "x"), at(&e, "x"))).unwrap();
    assert_eq!((wide(&e), lines(&e)), (vec![true, false], vec!["x".into(), "".into(), "a".into()]));
}
#[test]
fn columns_of_any_width() {
    let mut e = editor_with(&paragraphs(&["a"]));
    let s = (e.start(), e.start());
    let room = e.doc.sections[0].width - e.doc.sections[0].margin[1] - e.doc.sections[0].margin[3];
    e.set_column_layout(s, &ColumnLayout { count: 5, gap: 10., line: true, widths: vec![] }).unwrap();
    assert_eq!(e.column_layout(s.0.p), ColumnLayout { count: 5, gap: 10., line: true, widths: vec![] });
    e.set_column_layout(s, &ColumnLayout { count: 2, gap: 20., line: false, widths: vec![100., 0.] }).unwrap();
    let c = e.column_layout(s.0.p);
    assert_eq!((c.count, c.gap, c.widths[0]), (2, 20., 100.));
    assert!((c.widths[1] - (room - 120.)).abs() < 0.1, "{c:?}");
    assert!(e.set_column_layout(s, &ColumnLayout { count: 2, gap: 20., line: false, widths: vec![5000., 0.] }).is_err());
}
#[test]
fn numbers_of_the_notes() {
    let mut e = editor_with(&paragraphs(&["a", "b"]));
    e.insert_note((at(&e, "a"), at(&e, "a")), false).unwrap();
    let s = (e.start(), e.start());
    assert_eq!(e.note_numbering(false), NoteNumbering::default());
    let n = NoteNumbering { format: "upperLetter".into(), start: 3, ..Default::default() };
    e.set_note_numbering(s, false, &n).unwrap();
    assert_eq!(e.note_numbering(false), n);
    assert_eq!(e.doc.notes[0].mark, "C");
    let x = part(&mut e, "word/settings.xml");
    assert!(x.contains("<w:numFmt w:val=\"upperLetter\"/><w:numStart w:val=\"3\"/>"), "{x}");
    e.undo(false);
    assert_eq!(e.doc.notes[0].mark, "1");
}
#[test]
fn notes_that_start_again_and_their_place() {
    let sect = "<w:p><w:pPr><w:sectPr/></w:pPr><w:r><w:t>b</w:t></w:r></w:p>";
    let mut e = editor_with(&format!("{}{sect}{}", paragraphs(&["a"]), paragraphs(&["c"])));
    for t in ["c", "b", "a"] {
        let p = at(&e, t).p;
        e.insert_note((TextPos { p, i: 1 }, TextPos { p, i: 1 }), false).unwrap();
    }
    let s = (e.start(), e.start());
    let marks = |e: &Editor| e.doc.notes.iter().map(|n| n.mark.clone()).collect::<Vec<_>>();
    assert_eq!(marks(&e), ["1", "2", "3"]);
    let n = NoteNumbering { start: 5, restart: crate::NoteRestart::Section, place: crate::NotePlace::Beneath, ..Default::default() };
    e.set_note_numbering(s, false, &n).unwrap();
    assert_eq!((marks(&e), e.note_numbering(false)), (vec!["5".into(), "6".into(), "5".into()], n));
    let x = part(&mut e, "word/settings.xml");
    assert!(x.contains("<w:pos w:val=\"beneathText\"/>") && x.contains("<w:numStart w:val=\"5\"/><w:numRestart w:val=\"eachSect\"/>"), "{x}");
    let n = NoteNumbering { restart: crate::NoteRestart::Page, ..Default::default() };
    e.set_note_numbering(s, false, &n).unwrap();
    assert!(e.doc.notes_by_page() && !part(&mut e, "word/settings.xml").contains("w:pos "));
    e.undo(false);
    e.undo(false);
    assert_eq!((marks(&e), e.note_numbering(false)), (vec!["1".into(), "2".into(), "3".into()], NoteNumbering::default()));
}
#[test]
fn signs_and_line_of_the_notes() {
    let mut e = editor_with(&paragraphs(&["a", "b"]));
    let s = (e.start(), e.start());
    assert_eq!(e.note_signs(false), None);
    assert!(e.set_note_signs(s, false, &["(".into(), ")".into()]).is_err());
    let p = at(&e, "a").p;
    e.insert_note((TextPos { p, i: 1 }, TextPos { p, i: 1 }), false).unwrap();
    assert_eq!(e.note_signs(false), Some(Default::default()));
    e.set_note_signs(s, false, &["[".into(), " ]\n".into()]).unwrap();
    let p = at(&e, "b").p;
    let r = e.insert_note((TextPos { p, i: 1 }, TextPos { p, i: 1 }), false).unwrap();
    // The new ones are like those there were, and are typed in as always.
    e.write(r, "texto", &[]).unwrap();
    let texts = |d: &crate::Document| d.notes.iter().map(|n| { let mut s = String::new(); crate::paragraphs(&n.blocks, &mut |p| s += &p.text()); s }).collect::<Vec<_>>();
    assert_eq!(texts(&e.doc), ["[1 ] ", "[2 ] texto"]);
    let line = crate::NoteLine { width: 0.5, thickness: 1.5, color: 0xC00000, side: 0 };
    e.set_note_line(s, Some(line)).unwrap();
    let near = |l: Option<crate::NoteLine>| l.is_some_and(|l| (l.width - 0.5).abs() < 0.01 && l.thickness == 1.5 && l.color == 0xC00000 && l.side == 0);
    assert!(near(e.doc.note_line), "{:?}", e.doc.note_line);
    let x = part(&mut e, "word/settings.xml");
    assert!(x.contains("<w:footnote w:id=\"-1\"/><w:footnote w:id=\"0\"/></w:footnotePr>"), "{x}");
    let d = crate::Document::from_package(&mut ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap()).unwrap();
    assert!(near(d.note_line) && texts(&d) == texts(&e.doc));
    e.set_note_line(s, Some(crate::NoteLine::NONE)).unwrap();
    assert_eq!(e.doc.note_line, Some(crate::NoteLine::NONE));
    e.set_note_line(s, None).unwrap();
    assert!(e.doc.note_line.is_none() && part(&mut e, "word/footnotes.xml").contains("<w:separator/>"));
    e.undo(false);
    e.undo(false);
    assert!(near(e.doc.note_line));
    e.set_note_signs(s, false, &["Nota ".into(), ":".into()]).unwrap();
    assert_eq!(texts(&e.doc), ["Nota 1: ", "Nota 2: texto"]);
    let r = e.insert_note(s, false).unwrap();
    e.write(r, "otra", &[]).unwrap();
    assert_eq!(texts(&e.doc), ["Nota 1: otra", "Nota 2: ", "Nota 3: texto"]);
    e.undo(false);
    e.undo(false);
    e.set_note_signs(s, false, &Default::default()).unwrap();
    assert_eq!(texts(&e.doc), ["1 ", "2 texto"]);
}
#[test]
fn signs_of_the_notes_do_not_take_their_text() {
    let mut e = editor_with(&paragraphs(&["a", "b", "c"]));
    for t in ["a", "b", "c"] {
        let p = at(&e, t).p;
        e.insert_note((TextPos { p, i: 1 }, TextPos { p, i: 1 }), false).unwrap();
    }
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = part(&mut e, "word/footnotes.xml");
    let mut parts = x.split("<w:footnoteRef/>");
    let mut x = parts.next().unwrap().to_string();
    let long = "Véase la obra completa del autor";
    for (p, t) in parts.zip([format!(" {long}"), ")".into(), ")Ibíd.".into()]) {
        x += &format!("<w:footnoteRef/><w:t xml:space=\"preserve\">{t}</w:t>{p}");
    }
    q.set("word/footnotes.xml", x.into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let s = (e.start(), e.start());
    assert_eq!(e.note_signs(false), Some([String::new(), ")".into()]));
    let texts = |d: &crate::Document| d.notes.iter().map(|n| { let mut s = String::new(); crate::paragraphs(&n.blocks, &mut |p| s += &p.text()); s }).collect::<Vec<_>>();
    for (new, want) in [(["[", "]"], ["[1] ", "[2] ", "[3]Ibíd. "]), (["", ""], ["1 ", "2 ", "3Ibíd. "]), (["", "."], ["1. ", "2. ", "3.Ibíd. "])] {
        e.set_note_signs(s, false, &new.map(String::from)).unwrap();
        let want = want.map(|w| w.to_string());
        assert_eq!(texts(&e.doc), [want[0].trim_end().to_string() + &format!(" {long} "), want[1].clone(), want[2].clone()]);
    }
    assert!(e.set_note_signs(s, false, &["nota 2".into(), String::new()]).is_err());
    let d = crate::Document::from_package(&mut ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap()).unwrap();
    assert_eq!(texts(&d), texts(&e.doc));
    e.undo(false);
    e.undo(false);
    e.undo(false);
    assert_eq!(texts(&e.doc)[2], "3)Ibíd. ");
}
/// The separators may have other numbers, and none is written twice.
#[test]
fn separators_with_other_numbers() {
    let mut e = editor_with(&paragraphs(&["a"]));
    e.insert_note((e.start(), e.start()), false).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = part(&mut e, "word/footnotes.xml");
    let x = x.replace("w:id=\"1\"", "w:id=\"2\"").replace("w:id=\"0\"", "w:id=\"1\"").replace("w:id=\"-1\"", "w:id=\"0\"");
    q.set("word/footnotes.xml", x.into_bytes());
    let main = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    q.set("word/document.xml", main.replace("footnoteReference w:id=\"1\"", "footnoteReference w:id=\"2\"").into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    e.set_note_line((e.start(), e.start()), Some(crate::NoteLine::NONE)).unwrap();
    let x = part(&mut e, "word/settings.xml");
    assert!(x.contains("<w:footnote w:id=\"0\"/><w:footnote w:id=\"1\"/></w:footnotePr>") && x.matches("<w:footnote ").count() == 2, "{x}");
}
#[test]
fn absurd_note_lines() {
    for (sz, ind) in [("-9", "-5000"), ("99999999", "99999999"), ("nan", "x"), ("0", "0")] {
        let mut e = editor_with(&paragraphs(&["a"]));
        e.insert_note((e.start(), e.start()), false).unwrap();
        let x = part(&mut e, "word/footnotes.xml").replace("<w:r><w:separator/></w:r>", "").replacen("<w:pPr>", &format!("<w:pPr><w:pBdr><w:top w:val=\"single\" w:sz=\"{sz}\" w:color=\"auto\"/></w:pBdr><w:ind w:left=\"{ind}\" w:right=\"{ind}\"/>"), 1);
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        q.set("word/footnotes.xml", x.into_bytes());
        let l = crate::Document::from_package(&mut q).unwrap().note_line.unwrap();
        assert!((0. ..=1.).contains(&l.width) && (0. ..=12.).contains(&l.thickness), "{l:?}");
    }
}
#[test]
fn a_whole_document() {
    let mut other = editor_with(&paragraphs(&["uno", "dos"]));
    other.insert_note((at(&other, "uno"), at(&other, "uno")), false).unwrap();
    let bytes = other.bytes().unwrap();
    let insert = |e: &mut Editor, at: TextPos| {
        let s = e.snapshot();
        let q = ooxml::Package::from_bytes(bytes.clone()).unwrap();
        e.insert_document((at, at), run(s, q, Task::Insert).unwrap())
    };
    let mut e = editor_with(&paragraphs(&["ab", "c"]));
    e.insert_note((at(&e, "c"), at(&e, "c")), false).unwrap();
    let before = lines(&e);
    let p = at(&e, "ab").p;
    insert(&mut e, TextPos { p, i: 1 }).unwrap();
    let v = lines(&e);
    assert_eq!((v.len(), &*v[0], &*v[2], &*v[3]), (5, "a", "dos", "b"), "{v:?}");
    assert!(v[1].contains("uno") && e.doc.sections[0].blocks.len() == 5);
    e.undo(false);
    assert_eq!(lines(&e), before);
    // At the end of a paragraph, and in place of an empty one.
    insert(&mut e, TextPos { p, i: 2 }).unwrap();
    assert_eq!((&*lines(&e)[0], &*lines(&e)[2]), ("ab", "dos"));
    e.undo(false);
    let mut e = editor_with("<w:p/>");
    let s = e.start();
    insert(&mut e, s).unwrap();
    assert_eq!(lines(&e).len(), 2);
    Editor::new(e.bytes().unwrap()).unwrap();
}
/// One that goes in while the changes are noted down is a change more: it can be taken out again.
#[test]
fn a_whole_document_as_a_change() {
    let bytes = editor_with(&paragraphs(&["one", "two"])).bytes().unwrap();
    for (accept, says) in [(true, vec!["ab", "one", "two", "c"]), (false, vec!["ab", "c"])] {
        let mut e = editor_with(&paragraphs(&["ab", "c"]));
        e.doc.track_changes = true;
        let p = TextPos { p: at(&e, "ab").p, i: 2 };
        let q = ooxml::Package::from_bytes(bytes.clone()).unwrap();
        let new = run(e.snapshot(), q, Task::Insert).unwrap();
        e.insert_document((p, p), new).unwrap();
        assert_eq!(lines(&e), ["ab", "one", "two", "c"]);
        let s = (e.start(), e.start());
        e.resolve_all_changes(s, accept).unwrap();
        assert_eq!(lines(&e), says);
        assert_eq!(lines(&Editor::new(e.bytes().unwrap()).unwrap()), says);
    }
}
#[test]
fn styles_by_name() {
    let mut e = editor_with(&paragraphs(&["a"]));
    let s = (e.start(), e.start());
    let id = e.style_called("heading 1").unwrap();
    e.paragraphs_with(s, &ParaFormat::Style(id)).unwrap();
    assert!(e.style_called("Heading 1").is_some_and(|i| !i.starts_with('+')));
    assert_eq!(e.style_called("nothing like it"), None);
}
#[test]
fn text_taken_elsewhere() {
    let mut e = editor_with(&paragraphs(&["uno dos tres", "cuatro", "cinco"]));
    let before = lines(&e);
    let (p, q, r) = (at(&e, "uno dos tres").p, at(&e, "cuatro").p, at(&e, "cinco").p);
    let s = |p, a, b| (TextPos { p, i: a }, TextPos { p, i: b });
    let t = |p, i| TextPos { p, i };
    // Within a paragraph, forwards and backwards.
    let n = e.move_text(s(p, 0, 4), t(p, 8), false).unwrap();
    assert_eq!((&*lines(&e)[0], n), ("dos uno tres", s(p, 4, 8)));
    e.undo(false);
    e.move_text(s(p, 8, 12), t(p, 0), false).unwrap();
    assert_eq!(lines(&e)[0], "tresuno dos ");
    e.undo(false);
    assert_eq!(lines(&e), before);
    // Between paragraphs, several at once, and what follows in the last one.
    e.move_text((t(p, 4), t(q, 2)), t(r, 5), false).unwrap();
    assert_eq!(lines(&e), ["uno atro", "cincodos tres", "cu"]);
    e.undo(false);
    e.move_text((t(p, 4), t(q, 2)), t(q, 6), false).unwrap();
    assert_eq!(lines(&e), ["uno atrodos tres", "cu", "cinco"]);
    e.undo(false);
    e.move_text(s(q, 0, 6), t(r, 0), true).unwrap();
    assert_eq!(lines(&e), ["uno dos tres", "cuatro", "cuatrocinco"]);
    e.undo(false);
    // Onto itself nothing happens.
    e.move_text(s(p, 0, 7), t(p, 3), false).unwrap();
    assert_eq!(lines(&e), before);
    assert!(!e.undo(false).is_some());
}
fn marks(e: &Editor) -> Vec<(String, String)> {
    let mut v = vec![];
    for s in &e.doc.sections {
        crate::paragraphs(&s.blocks, &mut |p| v.push((p.list_mark().map_or(String::new(), |m| m.text.trim().into()), p.text())));
    }
    v
}
/// Items that go beside a list are of it, with its look; those that do not touch it have their own numbers.
#[test]
fn items_beside_a_list_go_on_with_it() {
    let with = |texts: &[&str], items: std::ops::Range<usize>, numbers: bool| {
        let mut e = editor_with(&paragraphs(texts));
        let s = (at(&e, texts[items.start]), at(&e, texts[items.end - 1]));
        e.paragraphs_with(s, &ParaFormat::List(Some(numbers))).unwrap();
        e
    };
    let put = |e: &mut Editor, after: &str, texts: &[&str], numbers: bool| {
        let b = with(texts, 0..texts.len(), numbers).bytes().unwrap();
        let new = run(e.snapshot(), ooxml::Package::from_bytes(b).unwrap(), Task::Insert).unwrap();
        let p = at(e, after).p;
        let i = e.len(p);
        e.insert_document_in_list((TextPos { p, i }, TextPos { p, i }), new).unwrap();
    };
    let said = |e: &Editor| marks(e).iter().map(|x| format!("{}{}", x.0, x.1)).collect::<Vec<_>>().join(" ");
    for tracked in [false, true] {
        let mut e = with(&["a", "b", "c", "d", "e"], 1..3, true);
        let s = (at(&e, "b"), at(&e, "c"));
        e.paragraphs_with(s, &ParaFormat::Align(crate::Align::Justified)).unwrap();
        e.doc.track_changes = tracked;
        let before = said(&e);
        assert_eq!(before, "a 1.b 2.c d e");
        put(&mut e, "b", &["x", "y"], true);
        assert_eq!(said(&e), "a 1.b 2.x 3.y 4.c d e");
        // From before its first one too.
        put(&mut e, "a", &["z"], true);
        assert_eq!(said(&e), "a 1.z 2.b 3.x 4.y 5.c d e");
        for t in ["x", "z"] {
            let p = at(&e, t).p;
            assert!(matches!(e.paragraph(p).unwrap().prop.align, crate::Align::Justified));
        }
        // Not touching it, and of another kind.
        put(&mut e, "d", &["n", "m"], true);
        put(&mut e, "c", &["k"], false);
        assert_eq!(said(&e), "a 1.z 2.b 3.x 4.y 5.c •k d 1.n 2.m e");
        let mut again = Editor::new(e.bytes().unwrap()).unwrap();
        assert_eq!(said(&again), said(&e));
        // One step each.
        for _ in 0..4 {
            e.undo(false);
        }
        assert_eq!(said(&e), before);
        if tracked {
            let s = (again.start(), again.start());
            again.resolve_all_changes(s, false).unwrap();
            assert_eq!(said(&again), before);
        }
    }
    // Those that were there and are made items.
    let mut e = with(&["a", "b", "c", "d"], 1..3, true);
    let p = at(&e, "d");
    e.paragraphs_with((p, p), &ParaFormat::List(Some(true))).unwrap();
    let p = at(&e, "a");
    e.paragraphs_with((p, p), &ParaFormat::List(Some(true))).unwrap();
    assert_eq!(said(&e), "1.a 1.b 2.c 3.d");
    e.join_beside((p, p), &[p.p]).unwrap();
    assert_eq!(said(&e), "1.a 2.b 3.c 4.d");
}
