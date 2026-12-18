//! Alphabetical index, table formulas and frames through ODT.
use super::tests::{odt, well_formed};
use super::*;
use document::edit::{Editor, TextPos};

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn editor(b: &[u8]) -> Editor {
    Editor::new(b.to_vec()).unwrap()
}

#[test]
fn index_from_word_to_odt_and_back() {
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Las manzanas", &[]).unwrap();
    e.insert_index_entry(s, "Fruta", "manzana").unwrap();
    e.insert_index_entry(s, "Árbol", "").unwrap();
    let start = e.start().p;
    let at = (TextPos { p: start, i: 0 }, TextPos { p: start, i: 0 });
    e.insert_alphabetical_index(at, "Índice alfabético", true, &|_| Some(2)).unwrap();
    let docx = e.bytes().unwrap();
    let o = from_docx(&docx).unwrap();
    well_formed(&o.bytes);
    let c = part(&o.bytes, "content.xml");
    assert!(c.contains("<text:alphabetical-index-mark text:string-value=\"manzana\" text:key1=\"Fruta\"/>"), "{c}");
    assert!(c.contains("<text:alphabetical-index-mark text:string-value=\"Árbol\"/>"), "{c}");
    assert!(c.contains("<text:alphabetical-index ") && c.contains("text:alphabetic-separators=\"true\""), "{c}");
    assert!(c.contains(">manzana, 2<"), "{c}");
    // Back to Word: the entries and the index are still there.
    let back = to_docx(&o.bytes).unwrap().bytes;
    let f = editor(&back);
    assert!(f.has_alphabetical_index());
    let mut v: Vec<(String, String)> = f.index_entries().into_iter().map(|(_, a, b)| (a, b)).collect();
    v.sort();
    assert_eq!(v, [("Fruta".to_string(), "manzana".to_string()), ("Árbol".into(), String::new())]);
    let x = part(&back, "word/document.xml");
    assert_eq!(x.matches("INDEX \\h").count(), 1, "{x}");
}

#[test]
fn index_from_libreoffice() {
    let body = r#"<text:alphabetical-index text:name="Índice alfabético1"><text:alphabetical-index-source text:alphabetic-separators="true"><text:index-title-template>Índice</text:index-title-template></text:alphabetical-index-source><text:index-body><text:index-title><text:p>Índice</text:p></text:index-title><text:p>A</text:p><text:p>agua, 1</text:p></text:index-body></text:alphabetical-index><text:p>El <text:alphabetical-index-mark text:string-value="agua"/>agua y la <text:alphabetical-index-mark-start text:id="m1" text:key1="Frutas"/>pera<text:alphabetical-index-mark-end text:id="m1"/>.</text:p>"#;
    let b = odt("", "", body, r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#);
    let x = to_docx(&b).unwrap().bytes;
    let e = editor(&x);
    assert!(e.has_alphabetical_index());
    let v: Vec<(String, String)> = e.index_entries().into_iter().map(|(_, a, b)| (a, b)).collect();
    assert_eq!(v, [("agua".to_string(), String::new()), ("Frutas".into(), "pera".into())]);
    let t: Vec<String> = e.doc.sections[0].blocks.iter().filter_map(|b| if let document::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect();
    assert_eq!(t, ["Índice", "A", "agua, 1", "El agua y la pera."]);
}

#[test]
fn hyphenation_options_both_ways() {
    use document::typography::HyphenOptions;
    let mut e = Editor::blank();
    let s = (e.start(), e.start());
    let s = e.write(s, "Hola\u{AD}mundo", &[]).unwrap();
    e.set_hyphenation(s, true).unwrap();
    e.set_hyphen_options(s, HyphenOptions { zone: 12., limit: 3, no_caps: true }).unwrap();
    let o = from_docx(&e.bytes().unwrap()).unwrap();
    well_formed(&o.bytes);
    let st = part(&o.bytes, "styles.xml");
    assert!(st.contains("fo:hyphenation-ladder-count=\"3\"") && st.contains("loext:hyphenation-zone=\"12pt\"") && st.contains("loext:hyphenation-no-caps=\"true\""), "{st}");
    assert!(part(&o.bytes, "content.xml").contains("Hola\u{AD}mundo"));
    let f = editor(&to_docx(&o.bytes).unwrap().bytes);
    assert_eq!(f.doc.hyphen_options, HyphenOptions { zone: 12., limit: 3, no_caps: true });
    // A LibreOffice file without a zone keeps LibreOffice's, which is none.
    let styles = r#"<style:default-style style:family="paragraph"><style:paragraph-properties fo:hyphenation-ladder-count="no-limit"/><style:text-properties fo:hyphenate="true"/></style:default-style>"#;
    let b = odt(styles, "", "<text:p>Hola</text:p>", r#"<style:master-page style:name="Standard" style:page-layout-name="pm1"/>"#);
    let f = editor(&to_docx(&b).unwrap().bytes);
    assert_eq!(f.doc.hyphen_options, HyphenOptions { zone: 0., limit: 0, no_caps: false });
}
