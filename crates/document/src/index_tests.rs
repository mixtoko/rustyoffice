//! Alphabetical index, table formulas and the other everyday tools of the sixth wave.
use crate::edit::*;
use ooxml::Package;

pub(crate) fn editor_with(body: &str) -> Editor {
    let mut q = crate::blank::template();
    q.set("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::new(q.write().unwrap()).unwrap()
}
pub(crate) fn p(s: &str) -> String {
    format!("<w:p><w:r><w:t>{s}</w:t></w:r></w:p>")
}
pub(crate) fn part(e: &mut Editor, n: &str) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Package::from_bytes(b).unwrap().part(n).unwrap().to_vec()).unwrap()
}
pub(crate) fn texts(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    let mut q = Some(e.start().p);
    while let Some(x) = q {
        v.push(e.paragraph(x).unwrap().text());
        q = e.neighbor(x, 1);
    }
    v
}
fn at(p: u32, i: u32) -> Selection {
    (TextPos { p, i }, TextPos { p, i })
}

#[test]
fn index_entries_and_index() {
    let mut e = editor_with(&format!("{}{}{}", p("Intro"), p("Las manzanas son rojas"), p("Las peras")));
    let intro = e.start().p;
    let one = e.neighbor(intro, 1).unwrap();
    let two = e.neighbor(one, 1).unwrap();
    // The entry is not seen and does not change the text.
    e.insert_index_entry((TextPos { p: one, i: 4 }, TextPos { p: one, i: 12 }), "manzana", "").unwrap();
    e.insert_index_entry(at(two, 9), "Fruta", "pera").unwrap();
    e.insert_index_entry(at(one, 0), "Fruta", "manzana").unwrap();
    assert_eq!(texts(&e), ["Intro", "Las manzanas son rojas", "Las peras"]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("XE &quot;Fruta:pera&quot;"), "{x}");
    let mut found: Vec<(String, String)> = e.index_entries().into_iter().map(|(_, a, b)| (a, b)).collect();
    found.sort();
    assert_eq!(found, [("Fruta".to_string(), "manzana".to_string()), ("Fruta".into(), "pera".into()), ("manzana".into(), String::new())]);
    // The index goes before the cursor, with the pages of each entry.
    let pages = |p: u32| Some(if p == two { 3 } else { 2 });
    e.insert_alphabetical_index(at(intro, 0), "Índice alfabético", true, &pages).unwrap();
    let t = texts(&e);
    assert_eq!(t[..7], ["Índice alfabético", "F", "Fruta", "manzana, 2", "pera, 3", "M", "manzana, 2"]);
    assert!(e.has_alphabetical_index());
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("INDEX \\h"), "{x}");
    // Updating replaces it, with no copies.
    let start = e.start().p;
    e.insert_alphabetical_index(at(start, 0), "Índice alfabético", false, &|_| Some(9)).unwrap();
    let t = texts(&e);
    assert_eq!(t, ["Índice alfabético", "Fruta", "manzana, 9", "pera, 9", "manzana, 9", "Intro", "Las manzanas son rojas", "Las peras"]);
    // It survives saving and opening.
    let b = e.bytes().unwrap();
    let f = Editor::new(b).unwrap();
    assert!(f.has_alphabetical_index());
    assert_eq!(f.index_entries().len(), 3);
    // One undo per action.
    e.undo(false);
    assert_eq!(texts(&e)[..2], ["Índice alfabético", "F"]);
}

#[test]
fn index_of_word_with_section_break() {
    // As Word writes it: the field ends in the paragraph that closes the two-column section.
    let fc = |t: &str| format!("<w:r><w:fldChar w:fldCharType=\"{t}\"/></w:r>");
    let body = format!(
        "{}<w:p>{}<w:r><w:instrText xml:space=\"preserve\"> INDEX \\e \"\t\" \\c \"2\" </w:instrText></w:r>{}<w:r><w:t>Viejo, 1</w:t></w:r></w:p><w:p><w:pPr><w:sectPr><w:cols w:num=\"2\"/></w:sectPr></w:pPr>{}</w:p>{}",
        p("Antes"),
        fc("begin"),
        fc("separate"),
        fc("end"),
        format!("<w:p><w:r><w:t>Gato</w:t></w:r>{}<w:r><w:instrText> XE \"gato\" </w:instrText></w:r>{}</w:p>", fc("begin"), fc("end"))
    );
    let mut e = editor_with(&body);
    let start = e.start().p;
    e.insert_alphabetical_index(at(start, 0), "", true, &|_| Some(1)).unwrap();
    assert_eq!(texts(&e), ["Antes", "G", "gato, 1", "Gato"]);
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:num=\"2\""), "{x}");
    assert_eq!(x.matches("INDEX").count(), 1);
}

#[test]
fn hyphenation_options_and_soft_hyphens() {
    use crate::typography::HyphenOptions;
    let mut e = editor_with(&format!("{}<w:p><w:r><w:t>Ca</w:t><w:softHyphen/><w:t>sa</w:t></w:r></w:p>", p("Uno")));
    let s = (e.start(), e.start());
    assert_eq!(e.doc.hyphen_options, HyphenOptions::default());
    e.set_hyphenation(s, true).unwrap();
    e.set_hyphen_options(s, HyphenOptions { zone: 9., limit: 2, no_caps: true }).unwrap();
    assert_eq!(e.doc.hyphen_options, HyphenOptions { zone: 9., limit: 2, no_caps: true });
    let x = part(&mut e, "word/settings.xml");
    let order = ["autoHyphenation", "consecutiveHyphenLimit w:val=\"2\"", "hyphenationZone w:val=\"180\"", "doNotHyphenateCaps"];
    let at: Vec<usize> = order.iter().map(|k| x.find(k).unwrap_or_else(|| panic!("{k} {x}"))).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{x}");
    // Changing them again does not repeat them.
    e.set_hyphen_options(s, HyphenOptions { zone: 18., limit: 0, no_caps: false }).unwrap();
    let x = part(&mut e, "word/settings.xml");
    assert_eq!(x.matches("hyphenationZone").count(), 1);
    assert!(!x.contains("doNotHyphenateCaps") && !x.contains("consecutiveHyphenLimit"), "{x}");
    // Word's soft hyphen is in the text, as a character that is not seen.
    let second = e.neighbor(e.start().p, 1).unwrap();
    assert_eq!(e.paragraph(second).unwrap().text(), "Ca\u{AD}sa");
}
