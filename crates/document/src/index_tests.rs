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

fn table_xml(rows: &[&[&str]]) -> String {
    let mut s = String::from("<w:tbl><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"2000\"/></w:tblGrid>");
    for r in rows {
        s.push_str("<w:tr>");
        for c in *r {
            s.push_str(&format!("<w:tc>{}</w:tc>", p(c)));
        }
        s.push_str("</w:tr>");
    }
    s + "</w:tbl>"
}
/// Paragraph of each cell, by rows.
fn cells(e: &Editor) -> Vec<u32> {
    let mut v = vec![];
    let mut q = Some(e.start().p);
    while let Some(x) = q {
        if e.in_table(x) {
            v.push(x);
        }
        q = e.neighbor(x, 1);
    }
    v
}

#[test]
fn formulas_in_cells() {
    let mut e = editor_with(&format!("{}{}", table_xml(&[&["Concepto", "Importe"], &["Pan", "1,50"], &["Leche", "2,25"], &["Total", ""]]), p("fin")));
    let c = cells(&e);
    let total = c[7];
    let s = e.insert_table_formula(at(total, 0), "=SUM(ABOVE)", None).unwrap();
    assert_eq!(e.paragraph(total).unwrap().text(), "3,75");
    // A picture for the number; the cell's formula is replaced.
    e.insert_table_formula(s, "SUM(ABOVE)*2", Some("#,##0.00 €")).unwrap();
    assert_eq!(e.paragraph(total).unwrap().text(), "7,50 €");
    // The label cell can have its own: the number of rows above.
    e.insert_table_formula(at(c[6], 5), "COUNT(B1:B3)", None).unwrap();
    assert_eq!(e.paragraph(c[6]).unwrap().text(), "Total2");
    // Outside a table it says so.
    let last = e.neighbor(total, 1).unwrap();
    assert!(e.insert_table_formula(at(last, 0), "1+1", None).is_err());
    // Change a number and update: both formulas follow.
    let milk = c[5];
    e.replace("2,25", "3,25", Some(TextPos { p: milk, i: 0 }), at(milk, 0)).unwrap();
    assert_eq!(e.paragraph(milk).unwrap().text(), "3,25");
    let (_, n) = e.update_table_formulas(at(milk, 0)).unwrap();
    assert_eq!(n, 2);
    assert_eq!(e.paragraph(total).unwrap().text(), "9,50 €");
    // Kept in the file as fields; one undo step takes the update back.
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("=SUM(ABOVE)") && x.contains("\\# &quot;#,##0.00 €&quot;"), "{x}");
    e.undo(false);
    assert_eq!(e.paragraph(total).unwrap().text(), "7,50 €");
    let f = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(f.paragraph(cells(&f)[7]).unwrap().text(), "7,50 €");
}
