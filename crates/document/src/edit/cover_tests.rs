use super::*;
use crate::edit_tests::{editor_with, texts};
use crate::layout_tests::{p, reread};

fn said(v: [&str; 4]) -> CoverText {
    v.map(String::from)
}
fn last(e: &Editor) -> TextPos {
    let p = *e.ids.last().unwrap();
    TextPos { p, i: e.len(p) }
}
fn all() -> CoverText {
    said(["Informe anual", "Ventas & compras", "Ana", "3 de mayo"])
}

#[test]
fn a_cover_goes_first_and_is_changed_and_taken_away() {
    let mut e = editor_with(&p("Texto"));
    let sel = (e.start(), e.start());
    assert!(e.put_cover(sel, 0, &said(["", " ", "", ""])).is_err() && e.undo(false).is_none());
    let before = texts(&e);
    for k in 0..COVERS.len() {
        let s = e.put_cover(sel, k, &all()).unwrap();
        assert_eq!(s.1.p, sel.1.p);
        assert_eq!(e.cover_text(), Some(all()));
        let t = texts(&e);
        assert_eq!((t.len(), t[0].as_str(), t[1].as_str(), t[5].as_str()), (6, "Informe anual", "Ventas & compras", "Texto"), "{k}");
        let (f, x) = reread(&mut e, "word/document.xml");
        assert!(f.has_cover() && x.matches("Cover Pages").count() == 1);
        testdir::package::check("cover", &e.bytes().unwrap());
    }
    // Without all of them only the title is known.
    e.put_cover(sel, 1, &said(["Uno", "", "Dos", ""])).unwrap();
    assert_eq!(e.cover_text(), Some(said(["Uno", "", "", ""])));
    e.remove_cover(sel).unwrap();
    assert!(!e.has_cover() && e.remove_cover(sel).is_err());
    assert_eq!(texts(&e), before);
    // Each one is a step.
    for _ in 0..COVERS.len() + 1 {
        assert!(e.undo(false).is_some());
        assert!(e.has_cover());
    }
    e.undo(false);
    assert!(!e.has_cover() && e.undo(false).is_none());
}
#[test]
fn the_header_of_the_document_is_not_on_its_cover() {
    let mut e = editor_with(&p("Texto"));
    let sel = (e.start(), e.start());
    e.put_cover(sel, 0, &all()).unwrap();
    assert!(!e.doc.sections[0].title_page);
    e.undo(false);
    e.set_header_text(sel, false, &crate::edit::header_text::HeaderText { zones: ["Arriba".into(), String::new(), String::new()], more: false }).unwrap();
    {
        e.put_cover(sel, 0, &all()).unwrap();
        assert!(e.doc.sections[0].title_page);
        e.undo(false);
        assert!(!e.doc.sections[0].title_page && !e.has_cover());
    }
}
#[test]
fn with_tracked_changes_it_is_accepted_or_rejected() {
    for accept in [true, false] {
        let mut e = editor_with(&p("Texto"));
        e.doc.track_changes = true;
        let sel = (e.start(), e.start());
        e.put_cover(sel, 2, &all()).unwrap();
        assert!(e.doc.has_changes);
        e.decide((e.start(), last(&e)), accept).unwrap();
        assert_eq!(texts(&e).len(), if accept { 6 } else { 1 });
    }
}
#[test]
fn a_blank_page_is_undone_at_once() {
    let mut e = editor_with(&p("Uno dos"));
    let a = TextPos { i: 3, ..e.start() };
    let s = e.blank_page((a, a)).unwrap();
    let t = texts(&e);
    assert_eq!(t.iter().filter(|x| x.contains('\u{c}')).count(), 2, "{t:?}");
    assert_eq!((t.first().unwrap().trim_end(), t.last().unwrap().trim_start()), ("Uno", "dos"));
    assert_eq!(s.1.p, last(&e).p);
    e.undo(false);
    assert_eq!(texts(&e), ["Uno dos"]);
}
/// With nothing else in the text, it is not left without a place to write.
#[test]
fn a_text_that_is_only_its_cover() {
    let mut e = editor_with(&p("Texto"));
    let sel = (e.start(), e.start());
    e.put_cover(sel, 0, &all()).unwrap();
    let x = reread(&mut e, "word/document.xml").1;
    let control = &x[x.find("<w:sdt>").unwrap()..x.find("</w:sdt>").unwrap() + 8];
    let mut e = editor_with(control);
    let sel = (e.start(), e.start());
    let s = e.remove_cover(sel).unwrap();
    assert!(!e.has_cover() && texts(&e) == [""], "{:?}", texts(&e));
    e.write(s, "a", &[]).unwrap();
    assert_eq!(texts(&e), ["a"]);
}
/// Taking it away gives back the header that was hidden for it, and only then.
#[test]
fn without_the_cover_the_first_page_has_its_header() {
    for own in [false, true] {
        let mut e = editor_with(&p("Texto"));
        let sel = (e.start(), e.start());
        e.set_header_text(sel, false, &crate::edit::header_text::HeaderText { zones: ["Arriba".into(), String::new(), String::new()], more: false }).unwrap();
        if own {
            e.title_page(sel, true).unwrap();
        }
        e.put_cover(sel, 0, &all()).unwrap();
        e.put_cover(sel, 1, &all()).unwrap();
        let mut e = Editor::from_package(ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap()).unwrap();
        let sel = (e.start(), e.start());
        e.remove_cover(sel).unwrap();
        assert_eq!(e.doc.sections[0].title_page, own);
        e.undo(false);
        assert!(e.has_cover() && e.doc.sections[0].title_page, "one step");
    }
}
/// Without a theme it goes in the letters of the document, which is what is kept in ODT.
#[test]
fn the_letters_are_those_of_the_theme_if_there_is_one() {
    let mut e = editor_with(&p("Texto"));
    let sel = (e.start(), e.start());
    e.put_cover(sel, 0, &all()).unwrap();
    let themed = e.q.relationships(&e.part).values().any(|r| r.kind == "theme");
    assert_eq!(reread(&mut e, "word/document.xml").1.contains("asciiTheme"), themed);
    e.undo(false);
    e.set_colors_and_fonts(sel, "Own", ooxml::theme::Theme::default().colors, "Georgia", "Verdana").unwrap();
    e.put_cover(sel, 0, &all()).unwrap();
    assert!(reread(&mut e, "word/document.xml").1.contains("w:ascii=\"Georgia\" w:hAnsi=\"Georgia\" w:asciiTheme=\"majorHAnsi\""));
}
