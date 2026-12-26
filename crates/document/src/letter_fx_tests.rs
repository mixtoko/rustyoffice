//! Outline, shadow, relief and width of the letters.
use crate::edit::*;
use crate::{index_tests::part, Document, LetterFx, RunContent};

fn looks(d: &Document) -> Vec<(String, LetterFx)> {
    let mut v = vec![];
    crate::all_paragraphs(d, &mut |p| v.extend(p.chunks.iter().filter_map(|c| if let RunContent::Text(t) = &c.content { Some((t.to_string(), c.prop.fx)) } else { None })));
    v
}
fn open(b: Vec<u8>) -> Document {
    Document::from_package(&mut ooxml::Package::from_bytes(b).unwrap()).unwrap()
}

#[test]
fn they_are_put_taken_away_and_kept() {
    let mut e = Editor::blank();
    e.write((e.start(), e.start()), "one two", &[]).unwrap();
    let p = e.start().p;
    let at = |a, b| (TextPos { p, i: a }, TextPos { p, i: b });
    let all = LetterFx { stretch: 150, outline: true, shadow: true, relief: -1, emphasis: crate::Emphasis::Comma, ..Default::default() };
    e.format_value(at(0, 3), &[CharFormat::Relief(1)]).unwrap();
    e.format_value(at(0, 3), &[CharFormat::Stretch(150), CharFormat::Outline(true), CharFormat::Shadow(true), CharFormat::Relief(-1), CharFormat::Emphasis(crate::Emphasis::Comma)]).unwrap();
    let want = vec![("one".to_string(), all), (" two".to_string(), LetterFx::default())];
    assert_eq!(looks(&e.doc), want);
    assert_eq!(looks(&open(e.bytes().unwrap())), want);
    let brush = e.pick_format(at(0, 3)).unwrap();
    e.brush(at(4, 7), &brush).unwrap();
    assert_eq!(looks(&e.doc).last().unwrap().1, all);
    let brush = e.pick_format(at(3, 4)).unwrap();
    e.brush(at(0, 7), &brush).unwrap();
    assert!(looks(&e.doc).iter().all(|x| x.1 == LetterFx::default()), "{}", part(&mut e, "word/document.xml"));
    e.undo(false);
    e.undo(false);
    assert_eq!(looks(&e.doc), want);
    // Out of what Word takes.
    e.format_value(at(0, 3), &[CharFormat::Stretch(0)]).unwrap();
    assert_eq!(looks(&e.doc)[0].1.stretch, 1);
}
#[test]
fn marks_of_emphasis_by_their_names() {
    for (name, want) in crate::Emphasis::ALL.into_iter().chain([("sesame", crate::Emphasis::None)]) {
        let mut e = Editor::blank();
        e.write((e.start(), e.start()), "one", &[]).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        q.set("word/document.xml", x.replacen("<w:t", &format!("<w:rPr><w:em w:val=\"{name}\"/></w:rPr><w:t"), 1).into_bytes());
        let d = Document::from_package(&mut q).unwrap();
        assert_eq!(looks(&d)[0].1.emphasis, want, "{name}");
        assert_eq!(crate::export::html(&d, "").contains("text-emphasis"), want != crate::Emphasis::None);
    }
}
#[test]
fn absurd_widths_have_a_limit() {
    for (w, want) in [("0", 100), ("-50", 100), ("99999999999", 600), ("nan", 100), ("x", 100), ("33", 33), ("150%", 150)] {
        let mut e = Editor::blank();
        e.write((e.start(), e.start()), "one", &[]).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        let x = x.replacen("<w:t", &format!("<w:rPr><w:w w:val=\"{w}\"/><w:emboss/><w:imprint w:val=\"0\"/></w:rPr><w:t"), 1);
        q.set("word/document.xml", x.into_bytes());
        let d = Document::from_package(&mut q).unwrap();
        assert_eq!(looks(&d)[0].1, LetterFx { stretch: want, relief: 1, ..Default::default() }, "{w}");
    }
}
