//! Correcting the text of a PDF with letters its fonts do not have.
use super::*;
use pdf_import::hostile::{embedded_font, squares};

/// The drawing of a PDF whose font only has the letters from `a` to `j`.
fn drawing(content: &str) -> Editor {
    let c = pdf_import::to_odg(embedded_font(&squares(12), "FontFile2", "", content.as_bytes()), None, &Default::default()).unwrap();
    Editor::new(odf::slides::to_pptx(&c.odg).unwrap().bytes).unwrap()
}
/// The texts of the page: shape, body, and each piece of a line with its font.
fn texts(e: &mut Editor, f: &mut Fonts) -> Vec<(u32, u32, Vec<(String, String)>)> {
    let views = e.draw(0, f).unwrap().1;
    let of = |v: &presentation::ShapeView| v.text.as_ref().map(|t| (v.id, t.body, t.checkpoints.iter().map(|c| (c.log.trim().to_string(), c.letter.font.clone())).collect()));
    views.iter().filter_map(of).collect()
}
fn at(i: usize) -> BodyPos {
    BodyPos { p: 0, i }
}

const TWO: &str = "BT /F 20 Tf 50 700 Td (abc def) Tj ET BT /F 20 Tf 50 500 Td (abc) Tj ET";

#[test]
fn a_letter_the_font_lacks_changes_its_line_and_no_other() {
    let (mut e, mut f) = (drawing(TWO), Fonts::default());
    let t = texts(&mut e, &mut f);
    let own = t[0].2[0].1.clone();
    assert!(t.len() == 2 && own.ends_with("(PDF)"), "{t:?}");
    // One it has: nothing changes.
    e.write(0, t[0].0, t[0].1, at(3), at(3), "j", &[]).unwrap();
    assert_eq!(e.swapped_fonts(), None);
    e.write(0, t[0].0, t[0].1, at(4), at(4), "z", &[]).unwrap();
    let s = e.swapped_fonts().unwrap();
    assert_eq!((s.from.as_str(), s.lacking.as_str()), ("Squares", "z"));
    let now = texts(&mut e, &mut f);
    assert!(!now[0].2.is_empty() && now[0].2.iter().all(|x| x.1 == s.to), "the whole line, {now:?}");
    assert_eq!(now[0].2.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(" ").replace("  ", " "), "abcjz def");
    assert_eq!(now[1], t[1], "the other stays");
    // What is typed next is already in that font, and there is nothing more to tell.
    e.write(0, t[0].0, t[0].1, at(5), at(5), "w", &[]).unwrap();
    assert_eq!(e.swapped_fonts(), None);
    // Undone with the letters that asked for it, and done again.
    e.undo(false);
    assert_eq!(texts(&mut e, &mut f), t);
    e.undo(true);
    assert!(texts(&mut e, &mut f)[0].2.iter().all(|x| x.1 == s.to));
    // It is still so in the file.
    let odg = odf::slides::from_pptx(&e.bytes().unwrap()).unwrap().bytes;
    let mut back = Editor::new(odf::slides::to_pptx(&odg).unwrap().bytes).unwrap();
    let back = texts(&mut back, &mut f);
    assert!(back[0].2.iter().all(|x| x.1 == s.to) && back[1].2.iter().all(|x| x.1 == own), "{back:?}");
}

#[test]
fn only_the_line_of_a_paragraph_changes() {
    let lines = "BT /F 20 Tf 24 TL 50 700 Td (abc def abc def abc def) Tj T* (ghi abc ghi abc ghi abc) Tj T* (jab cde) Tj ET";
    let (mut e, mut f) = (drawing(lines), Fonts::default());
    let t = texts(&mut e, &mut f);
    assert_eq!(t.len(), 1, "one paragraph: {t:?}");
    let whole: String = e.logical(0, t[0].1, 0);
    let i = whole.find("ghi").unwrap() + 4;
    e.write(0, t[0].0, t[0].1, at(i), at(i + 3), "kz", &[]).unwrap();
    let s = e.swapped_fonts().unwrap();
    assert_eq!(s.lacking, "kz");
    let now = texts(&mut e, &mut f).remove(0).2;
    let of = |new: bool| now.iter().filter(|x| (x.1 == s.to) == new).map(|x| x.0.replace(' ', "")).collect::<String>();
    assert_eq!((of(true).as_str(), of(false).as_str()), ("ghikzghiabcghiabc", "abcdefabcdefabcdefjabcde"), "{now:?}");
    assert_eq!(e.logical(0, t[0].1, 0), whole.replacen("ghi abc", "ghi kz", 1));
}

#[test]
fn replacing_everywhere_looks_at_the_fonts_once() {
    let content: String = (0..300).map(|k| format!("BT /F 9 Tf {} {} Td (abc def) Tj ET\n", 20 + 180 * (k % 3), 30 + 7 * (k / 3))).collect();
    let (mut e, mut f) = (drawing(&content), Fonts::default());
    let before = texts(&mut e, &mut f);
    let p = ::search::Pattern::new("abc", Default::default()).unwrap();
    let found = e.find_pattern(&p);
    assert_eq!(found.len(), 300);
    let t = testdir::CpuTimer::start();
    assert_eq!(e.replace(&found, "xyz").unwrap(), 300);
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    let s = e.swapped_fonts().unwrap();
    let now = texts(&mut e, &mut f);
    assert!(now.iter().flat_map(|x| &x.2).all(|x| x.1 == s.to));
    // One step.
    e.undo(false);
    assert_eq!(texts(&mut e, &mut f), before);
}

#[test]
fn a_letter_without_known_text_keeps_its_font() {
    // Neither the PDF nor the font say what the second code is: it is seen, though nobody knows what it says.
    let (mut e, mut f) = (drawing("BT /G 20 Tf 50 700 Td <0001000B0001> Tj ET"), Fonts::default());
    let t = texts(&mut e, &mut f);
    let text = e.logical(0, t[0].1, 0);
    let odd = text.chars().find(|c| ('\u{e000}'..='\u{f8ff}').contains(c)).unwrap();
    e.write(0, t[0].0, t[0].1, at(0), at(0), "z", &[]).unwrap();
    let s = e.swapped_fonts().unwrap();
    let now = texts(&mut e, &mut f).remove(0).2;
    assert!(now.iter().all(|x| (x.1 == s.to) != x.0.contains(odd)), "{now:?}");
    assert_eq!(e.logical(0, t[0].1, 0), format!("z{text}"));
}

#[test]
fn the_words_that_no_longer_fit_in_the_line_change_with_it() {
    let lines = "BT /F 20 Tf 24 TL 50 700 Td (abc def abc def abc def) Tj T* (ghi abc ghi abc ghi abc) Tj T* (jab cde) Tj ET";
    let (mut e, mut f) = (drawing(lines), Fonts::default());
    let t = texts(&mut e, &mut f);
    let before = e.logical(0, t[0].1, 0);
    let i = before.find("ghi").unwrap();
    // So long that some of what follows goes to the next line.
    e.write(0, t[0].0, t[0].1, at(i), at(i + 3), "kkkkkkkkkkkk", &[]).unwrap();
    let s = e.swapped_fonts().unwrap();
    let now = texts(&mut e, &mut f).remove(0).2;
    let of = |new: bool| now.iter().filter(|x| (x.1 == s.to) == new).map(|x| x.0.replace(' ', "")).collect::<String>();
    assert_eq!((of(true).as_str(), of(false).as_str()), ("kkkkkkkkkkkkabcghiabcghiabc", "abcdefabcdefabcdefjabcde"), "{now:?}");
    e.undo(false);
    assert_eq!(texts(&mut e, &mut f), t);
}

#[test]
fn replacing_and_splitting_a_paragraph_keep_its_words() {
    let lines = "BT /F 20 Tf 24 TL 50 700 Td (abc def abc def abc def) Tj T* (ghi abc ghi abc ghi abc) Tj T* (jab cde) Tj ET";
    let (mut e, mut f) = (drawing(lines), Fonts::default());
    let t = texts(&mut e, &mut f);
    let before = e.logical(0, t[0].1, 0);
    let found = e.find_pattern(&::search::Pattern::new("ghi", Default::default()).unwrap());
    assert_eq!(e.replace(&found, "kkkkkk").unwrap(), 3);
    assert_eq!(e.logical(0, t[0].1, 0), before.replace("ghi", "kkkkkk"));
    let s = e.swapped_fonts().unwrap();
    let now = texts(&mut e, &mut f).remove(0).2;
    assert!(now.iter().filter(|x| x.0.contains('k')).all(|x| x.1 == s.to) && now[0].1 != s.to, "{now:?}");
    e.undo(false);
    assert_eq!(texts(&mut e, &mut f), t);
    // Two paragraphs where there was one: which line it was is not known, and nothing is lost.
    let i = before.find("ghi").unwrap();
    e.write(0, t[0].0, t[0].1, at(i), at(i), "z\nz", &[]).unwrap();
    assert_eq!(e.logical(0, t[0].1, 0) + &e.logical(0, t[0].1, 1), format!("{}zz{}", &before[..i], &before[i..]));
    e.undo(false);
    assert_eq!(texts(&mut e, &mut f), t);
}
