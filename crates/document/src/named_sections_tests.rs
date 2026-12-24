//! Named sections: they survive, they are guarded, and each order is undone in one step.
use crate::edit::*;
use crate::index_tests::{editor_with, p, part, texts};
use crate::NamedSection;

fn at(e: &Editor, t: &str) -> TextPos {
    let mut o = None;
    for s in &e.doc.sections {
        crate::paragraphs(&s.blocks, &mut |q| {
            if o.is_none() && q.text() == t {
                o = Some(TextPos { p: q.id, i: 0 });
            }
        });
    }
    o.unwrap_or_else(|| panic!("no está {t}"))
}
fn five() -> Editor {
    editor_with(&["a", "b", "c", "d", "e"].map(p).concat())
}
fn named(name: &str, hidden: bool, protected: bool) -> NamedSection {
    NamedSection { name: name.into(), hidden, protected, key: None, look: None }
}
fn over(e: &Editor, a: &str, b: &str) -> Selection {
    (at(e, a), at(e, b))
}
fn body(e: &mut Editor) -> String {
    part(e, "word/document.xml")
}

#[test]
fn put_renamed_and_taken_away() {
    let mut e = five();
    let before = body(&mut e);
    let s = over(&e, "b", "c");
    let s = e.insert_named_section(s, &named("  Uno  ", false, false)).unwrap();
    assert_eq!(e.named_sections(), [named("Uno", false, false)]);
    assert_eq!(e.named_section_at(s.1.p).unwrap().name, "Uno");
    assert!(e.named_section_at(at(&e, "a").p).is_none() && e.named_section_at(at(&e, "d").p).is_none());
    assert_eq!(texts(&e), ["a", "b", "c", "d", "e"]);
    // One inside another.
    let k = over(&e, "c", "c");
    e.insert_named_section(k, &named("Dos", false, false)).unwrap();
    assert_eq!(e.named_section_at(at(&e, "c").p).unwrap().name, "Dos");
    assert!(e.insert_named_section(k, &named("Uno", false, false)).is_err(), "nombre repetido");
    assert!(e.insert_named_section(k, &named(" ", false, false)).is_err());
    e.change_named_section(k, "Uno", &named("Tres", false, false)).unwrap();
    assert!(e.change_named_section(k, "Tres", &named("Dos", false, false)).is_err());
    assert_eq!(e.named_sections().iter().map(|s| &*s.name).collect::<Vec<_>>(), ["Tres", "Dos"]);
    e.remove_named_section(k, "Tres").unwrap();
    e.remove_named_section(k, "Dos").unwrap();
    assert_eq!(body(&mut e), before);
    for _ in 0..5 {
        assert!(e.undo(false).is_some());
    }
    assert!(e.undo(false).is_none(), "un paso por orden");
    assert_eq!(body(&mut e), before);
}

#[test]
fn hidden_and_shown() {
    let mut e = five();
    let before = body(&mut e);
    let s = over(&e, "b", "c");
    let s = e.insert_named_section(s, &named("Uno", true, false)).unwrap();
    assert_eq!(texts(&e), ["a", "d", "e"]);
    let x = body(&mut e);
    assert!(x.contains("rustyoffice.section.hidden") && x.matches("<w:vanish/>").count() == 4 && x.contains(">b<"), "{x}");
    // It is not lost when everything around it is taken away.
    let all = (e.start(), e.final_());
    assert!(e.delete(all).is_err());
    assert_eq!(texts(&e), ["a", "d", "e"]);
    // Nor by joining the paragraphs at its sides.
    let d = at(&e, "d");
    let _ = e.delete_forward(d, -1, false);
    assert!(body(&mut e).contains(">b<"));
    let s = (e.start(), if e.order_of(s.1.p).is_some() { s.1 } else { e.start() });
    e.change_named_section(s, "Uno", &named("Uno", false, false)).unwrap();
    assert!(texts(&e).concat().contains("bc") && !body(&mut e).contains("vanish"));
    e.undo(false);
    let s = (e.start(), e.start());
    e.remove_named_section(s, "Uno").unwrap();
    assert_eq!(body(&mut e), before);
}

#[test]
fn protected_text_does_not_change() {
    let mut e = editor_with(&["a x", "b x", "c x", "d x"].map(p).concat());
    let s = over(&e, "b x", "c x");
    e.insert_named_section(s, &named("Fija", false, true)).unwrap();
    let b = at(&e, "b x");
    let before = body(&mut e);
    assert!(before.contains("sdtContentLocked"));
    let err = e.write((b, b), "z", &[]).unwrap_err();
    assert!(err.contains("protegida"), "{err}");
    assert!(e.split((b, b)).is_err());
    assert!(e.delete((b, TextPos { i: 1, ..b })).is_err());
    assert!(e.section_break((b, b)).is_err());
    let all = (e.start(), e.final_());
    assert!(e.delete(all).is_err());
    assert_eq!(body(&mut e), before, "nada a medias");
    // Replacing everywhere passes over it.
    let s = (e.start(), e.start());
    assert_eq!(e.replace("x", "y", None, s).unwrap().0, 2);
    assert_eq!(texts(&e)[..4], ["a y", "b x", "c x", "d y"]);
    // Without the lock it can be written.
    e.change_named_section(s, "Fija", &named("Fija", false, false)).unwrap();
    let b = at(&e, "b x");
    e.write((b, b), "z", &[]).unwrap();
    assert_eq!(texts(&e)[1], "zb x");
}

#[test]
fn where_it_cannot_go() {
    let sect = "<w:p><w:pPr><w:sectPr/></w:pPr><w:r><w:t>b</w:t></w:r></w:p>";
    let mut e = editor_with(&format!("{}{sect}{}{}", p("a"), p("c"), p("d")));
    let s = over(&e, "a", "c");
    assert!(e.insert_named_section(s, &named("Uno", false, false)).is_err(), "pasa de una sección de página a otra");
    // The end of the page section stays outside.
    let s = over(&e, "a", "b");
    e.insert_named_section(s, &named("Uno", false, false)).unwrap();
    assert_eq!(e.doc.sections.len(), 2);
    let x = body(&mut e);
    assert!(x.find("</w:sdt>").unwrap() < x.find("<w:sectPr").unwrap(), "{x}");
    // At the end, somewhere to go on writing.
    let s = over(&e, "c", "d");
    e.insert_named_section(s, &named("Dos", false, false)).unwrap();
    assert_eq!(texts(&e).last().unwrap(), "");
    assert!(e.named_section_at(e.final_().p).is_none());
    // Half a field.
    let f = |k: &str| format!("<w:p><w:r><w:fldChar w:fldCharType=\"{k}\"/></w:r><w:r><w:t>{k}</w:t></w:r></w:p>");
    let mut e = editor_with(&format!("{}{}{}", f("begin"), f("end"), p("z")));
    let first = e.start();
    assert!(e.insert_named_section((first, first), &named("Uno", false, false)).is_err());
}

#[test]
fn everything_hidden_still_opens() {
    let mut e = five();
    let s = over(&e, "a", "e");
    e.insert_named_section(s, &named("Todo", true, false)).unwrap();
    assert_eq!(texts(&e), [""]);
    let b = e.bytes().unwrap();
    let e = Editor::new(b).unwrap();
    assert_eq!((texts(&e).len(), e.named_sections().len()), (1, 1));
}

#[test]
fn copies_do_not_repeat_it() {
    let mut e = five();
    let s = over(&e, "b", "c");
    e.insert_named_section(s, &named("Uno", false, true)).unwrap();
    let s = (at(&e, "a"), TextPos { i: 1, ..at(&e, "d") });
    let clip = e.copy(s);
    let end = e.final_();
    if let Some(c) = clip {
        e.paste((end, end), &c).unwrap();
    }
    assert_eq!(e.doc.named_sections.len(), 1);
}

/// Found by the fuzzer: a section cut in a thousand parts went through the whole document several
/// times for each one.
#[test]
fn a_section_in_many_parts() {
    let sdt = |x: &str| format!("<w:sdt><w:sdtPr><w:alias w:val=\"Uno\"/><w:tag w:val=\"rustyoffice.section.hidden\"/></w:sdtPr><w:sdtContent>{x}</w:sdtContent></w:sdt>");
    let part = |i: usize| sdt(&format!("<w:p><w:r><w:rPr><w:vanish/></w:rPr><w:t>t{i}</w:t></w:r></w:p>")) + &p(&format!("x{i}"));
    // One of the parts inside another of the same name, these two in sight.
    let nested = sdt(&format!("{}{}", p("n1"), sdt(&p("n2")))).replace("section.hidden", "section");
    let mut e = editor_with(&((0..3000).map(part).collect::<String>() + &nested + &p("z")));
    let before = body(&mut e);
    let k = over(&e, "x1", "x1");
    let t = testdir::CpuTimer::start();
    e.change_named_section(k, "Uno", &named("Dos", false, false)).unwrap();
    assert_eq!(e.named_sections(), [named("Dos", false, false)]);
    let shown = texts(&e);
    assert_eq!((shown.len(), &*shown[0], &*shown[1], &*shown[6002]), (6003, "t0", "x0", "z"));
    e.remove_named_section(k, "Dos").unwrap();
    assert!(t.elapsed().as_secs_f64() < 5., "{:?}", t.elapsed());
    assert!(e.named_sections().is_empty() && !body(&mut e).contains("w:sdt"));
    assert_eq!(texts(&e), shown);
    assert!(e.undo(false).is_some() && e.undo(false).is_some() && e.undo(false).is_none());
    assert_eq!(body(&mut e), before);
}
