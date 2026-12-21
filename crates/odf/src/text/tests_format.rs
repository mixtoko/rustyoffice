//! Format of letters and lists through ODT.
use super::tests::well_formed;
use super::*;
use document::edit::{CharFormat, Editor, TextPos};
use document::Underline;

#[test]
fn all_the_character_formats() {
    let v = [
        vec![CharFormat::Position(1)],
        vec![CharFormat::Position(-1)],
        vec![CharFormat::SmallCaps(true)],
        vec![CharFormat::Caps(true)],
        vec![CharFormat::Spacing(2.)],
        vec![CharFormat::Size(20.), CharFormat::Raise(4.)],
        vec![CharFormat::Strike(true)],
        vec![CharFormat::DoubleStrike(true)],
        vec![CharFormat::UnderlineKind(Some(Underline::Wave), Some(0xFF0000))],
        vec![CharFormat::UnderlineKind(Some(Underline::Double), None)],
        vec![CharFormat::UnderlineKind(Some(Underline::Thick), Some(0x00FF00))],
        vec![CharFormat::UnderlineKind(Some(Underline::Points), None)],
        vec![CharFormat::UnderlineKind(Some(Underline::Dashed), None)],
    ];
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for (i, _) in v.iter().enumerate() {
        s = e.write(s, &format!("texto {i}"), &[]).unwrap();
        s = e.split(s).unwrap();
    }
    let look = |e: &Editor| {
        let mut p = e.start().p;
        let mut o = vec![];
        for _ in 0..v.len() {
            let c = &e.paragraph(p).unwrap().chunks[0].prop;
            o.push((c.position, c.small_caps, c.caps, c.char_spacing, c.raise, c.strike, c.double_strike, c.underline, c.underline_color));
            p = e.neighbor(p, 1).unwrap();
        }
        o
    };
    let mut p = e.start().p;
    for f in &v {
        e.format_value((TextPos { p, i: 0 }, TextPos { p, i: e.len(p) }), f).unwrap();
        p = e.neighbor(p, 1).unwrap();
    }
    let before = look(&e);
    assert!(before.iter().enumerate().all(|(i, x)| before.iter().position(|y| x == y) == Some(i)), "all different");
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let back = Editor::new(to_docx(&o.bytes).unwrap().bytes).unwrap();
    assert_eq!(look(&back), before);
}

fn marks(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.sections {
        document::paragraphs(&s.blocks, &mut |p| v.push(p.mark.as_ref().map(|m| m.text.clone()).unwrap_or_default()));
    }
    v
}

#[test]
fn lists_and_numbered_headings() {
    use document::edit::{chapter_library, number_library, ParaFormat};
    let mut e = Editor::blank();
    let mut s = (e.start(), e.start());
    for t in ["Uno", "Dos", "primero", "segundo", "dentro", "Tres"] {
        s = e.write(s, t, &[]).unwrap();
        s = e.split(s).unwrap();
    }
    let at = |e: &Editor, n: usize| {
        let mut p = e.start().p;
        for _ in 0..n {
            p = e.neighbor(p, 1).unwrap();
        }
        (TextPos { p, i: 0 }, TextPos { p, i: 0 })
    };
    for (n, name) in [(0, "Título 1"), (1, "Título 2"), (5, "Título 1")] {
        let k = e.styles().into_iter().find(|s| s.1 == name).unwrap().0;
        e.paragraphs_with(at(&e, n), &ParaFormat::Style(k)).unwrap();
    }
    e.set_chapters(at(&e, 0), Some(&chapter_library("Capítulo")[0])).unwrap();
    let mut l = number_library()[1].clone();
    l[1].text = "%1.%2 -".into();
    e.set_list((at(&e, 2).0, at(&e, 4).0), &l).unwrap();
    e.paragraphs_with(at(&e, 4), &ParaFormat::Level(1)).unwrap();
    let before = marks(&e);
    assert_eq!(before, ["1", "1.1", "1)", "2)", "2.a -", "2", ""]);
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let st = String::from_utf8(ooxml::Package::from_bytes(o.bytes.clone()).unwrap().part("styles.xml").unwrap().to_vec()).unwrap();
    assert!(st.contains("<text:outline-style style:name=\"Outline\"><text:outline-level-style text:level=\"1\" style:num-prefix=\"\" style:num-suffix=\"\" style:num-format=\"1\">"), "{st}");
    let mut back = Editor::new(to_docx(&o.bytes).unwrap().bytes).unwrap();
    assert_eq!(marks(&back), before);
    // Still the numbering of the headings, to change it or take it away.
    assert_eq!(back.chapters().unwrap()[..3], chapter_library("Capítulo")[0][..3]);
    back.set_chapters(at(&back, 0), None).unwrap();
    assert_eq!(marks(&back), ["", "", "1)", "2)", "2.a -", "", ""]);
}
