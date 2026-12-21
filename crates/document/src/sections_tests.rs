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
    assert_eq!(e.note_numbering(false), NoteNumbering { format: "decimal".into(), start: 1 });
    let n = NoteNumbering { format: "upperLetter".into(), start: 3 };
    e.set_note_numbering(s, false, &n).unwrap();
    assert_eq!(e.note_numbering(false), n);
    assert_eq!(e.doc.notes[0].mark, "C");
    let x = part(&mut e, "word/settings.xml");
    assert!(x.contains("<w:numFmt w:val=\"upperLetter\"/><w:numStart w:val=\"3\"/>"), "{x}");
    e.undo(false);
    assert_eq!(e.doc.notes[0].mark, "1");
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
