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
    NamedSection { name: name.into(), hidden, protected, ..Default::default() }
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

/// The big letter is a paragraph of its own in the file, and goes in the section with the rest of it.
#[test]
fn a_drop_cap_goes_in_with_its_paragraph() {
    let mut e = editor_with(&["a", "bcd", "e"].map(p).concat());
    let b = at(&e, "bcd");
    e.set_drop_cap((b, b), Some(DropCapSettings { lines: 3, letters: 1, distance: 4. })).unwrap();
    let before = body(&mut e);
    let (big, rest) = (at(&e, "b"), at(&e, "cd"));
    for s in [(rest, rest), (big, big), (big, rest)] {
        e.insert_named_section(s, &named("Uno", false, false)).unwrap();
        for p in [big.p, rest.p] {
            assert!(e.named_section_at(p).is_some(), "{s:?}");
        }
        assert!(e.named_section_at(at(&e, "a").p).is_none() && e.named_section_at(at(&e, "e").p).is_none());
        e.undo(false).unwrap();
        assert_eq!(body(&mut e), before);
    }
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

#[test]
fn hidden_while_a_variable_says_so() {
    let mut e = five();
    let on = over(&e, "b", "c");
    let s = NamedSection { condition: Some("ooow:Kind EQ \"draft\"".into()), ..named("Uno", false, false) };
    let at = e.insert_named_section(on, &s).unwrap();
    // Nobody knows what it is of: it stays.
    let at = e.work_out_sections(at).unwrap();
    assert_eq!(e.named_sections(), [s.clone()]);
    let at = e.set_named(at, Named::Field, "kind", Some("draft")).unwrap();
    assert_eq!(texts(&e), ["a", "d", "e"]);
    assert_eq!(e.named_sections(), [NamedSection { hidden: true, ..s.clone() }]);
    e.set_named(at, Named::Field, "Kind", Some("final")).unwrap();
    assert_eq!(texts(&e), ["a", "b", "c", "d", "e"]);
    e.undo(false);
    e.undo(false);
    assert_eq!((texts(&e).len(), e.named_sections()), (5, vec![s]));
    for (c, hidden) in [("ooow:1", true), ("0", false), ("TRUE", true), ("2 > 10", false), ("10 > 2", true), ("[a.b.c] == 1", false), ("what?", false)] {
        let now = e.named_sections().remove(0);
        let at = e.change_named_section((e.start(), e.start()), "Uno", &NamedSection { condition: Some(c.into()), hidden: false, ..now }).unwrap();
        e.work_out_sections(at).unwrap();
        assert_eq!(e.named_sections()[0].hidden, hidden, "{c}");
    }
}

#[test]
fn filled_from_its_file() {
    use crate::compare::{run, Task};
    let mut other = editor_with(&format!("{}<w:p><w:pPr><w:sectPr/></w:pPr><w:r><w:t>two</w:t></w:r></w:p><w:tbl><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>", p("one"), p("cell")));
    let other = other.bytes().unwrap();
    for (hidden, protected) in [(false, true), (true, false)] {
        let mut e = five();
        let on = over(&e, "b", "c");
        let s = NamedSection { link: crate::SectionLink::read(Some("../x.docx"), None, None), ..named("Uno", hidden, protected) };
        let at = e.insert_named_section(on, &s).unwrap();
        let before = body(&mut e);
        let read = |e: &mut Editor| run(e.snapshot(), ooxml::Package::from_bytes(other.clone()).unwrap(), Task::Insert).unwrap();
        let patch = read(&mut e);
        assert!(e.fill_section(at, "Dos", patch).is_err());
        let patch = read(&mut e);
        e.fill_section(at, "Uno", patch).unwrap();
        let x = body(&mut e);
        assert!(!x.contains(">b<") && x.contains(">one<") && x.contains(">cell<") && x.matches("<w:sectPr").count() == before.matches("<w:sectPr").count(), "{x}");
        assert_eq!(texts(&e).first().unwrap(), "a");
        assert_eq!(texts(&e).iter().any(|t| t == "one"), !hidden);
        assert_eq!(e.named_sections(), [s]);
        e.undo(false);
        assert_eq!(body(&mut e), before);
    }
    // What it brings has sections of its own, one with the same name: no two are the same, and none leads to another file.
    let mut other = five();
    for (n, a) in [("Uno", "b"), ("Dos", "d")] {
        let on = over(&other, a, a);
        other.insert_named_section(on, &NamedSection { link: crate::SectionLink::read(Some("../y.docx"), None, None), condition: Some("1 == 2".into()), ..named(n, false, false) }).unwrap();
    }
    let other = other.bytes().unwrap();
    let mut e = five();
    let on = over(&e, "b", "c");
    let s = NamedSection { link: crate::SectionLink::read(Some("../x.docx"), None, None), ..named("Uno", false, false) };
    let mut at = e.insert_named_section(on, &s).unwrap();
    for _ in 0..3 {
        let patch = run(e.snapshot(), ooxml::Package::from_bytes(other.clone()).unwrap(), Task::Insert).unwrap();
        at = e.fill_section(at, "Uno", patch).unwrap();
        let v = e.named_sections();
        let names: std::collections::HashSet<_> = v.iter().map(|s| &s.name).collect();
        assert_eq!((v.len(), names.len(), v.iter().filter(|s| s.link.is_some()).count(), v.iter().filter(|s| s.condition.is_some()).count()), (3, 3, 1, 2), "{v:?}");
    }
    Editor::new(e.bytes().unwrap()).unwrap();
}

/// Thousands of sections that change at once, as a file made to be slow can have.
#[test]
fn many_that_a_condition_hides() {
    let one = |k: usize| {
        let s = NamedSection { condition: Some("ooow:1".into()), ..named(&format!("S{k}"), false, false) };
        format!("<w:sdt>{}<w:sdtContent>{}</w:sdtContent></w:sdt>", s.properties(k as u32 + 1), p("x"))
    };
    let mut e = editor_with(&((0..6_000).map(one).collect::<String>() + &p("end")));
    assert_eq!(e.named_sections().len(), 6_000);
    let t = testdir::CpuTimer::start();
    let s = at(&e, "end");
    e.work_out_sections((s, s)).unwrap();
    assert!(t.elapsed().as_secs_f64() < 10., "{:?}", t.elapsed());
    assert_eq!(texts(&e), ["end"]);
    assert!(e.undo(false).is_some() && e.undo(false).is_none());
    assert_eq!(texts(&e).len(), 6_001);
}
