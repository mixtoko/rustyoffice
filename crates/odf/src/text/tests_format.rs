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
