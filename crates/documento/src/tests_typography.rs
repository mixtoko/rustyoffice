use crate::edicion::*;
use crate::typography::{LineNumbers, LineRestart};
use crate::*;
use ooxml::Paquete;

fn with(body: &str) -> Editor {
    let mut q = crate::nuevo::plantilla();
    q.poner("word/document.xml", format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><w:body>{body}<w:sectPr/></w:body></w:document>").into_bytes());
    Editor::nuevo(q.escribir().unwrap()).unwrap()
}
fn part(e: &mut Editor, name: &str) -> String {
    let b = e.bytes().unwrap();
    String::from_utf8(Paquete::de_bytes(b).unwrap().parte(name).unwrap().to_vec()).unwrap()
}
fn texts(e: &Editor) -> Vec<String> {
    let mut v = vec![];
    for s in &e.doc.secciones {
        parrafos(&s.bloques, &mut |p| v.push(p.logico()));
    }
    v
}
fn nth(e: &Editor, n: usize) -> Sitio {
    let mut s = e.inicio();
    for _ in 0..n {
        s.p = e.vecino(s.p, 1).unwrap();
    }
    s
}
fn p(s: &str) -> String {
    format!("<w:p><w:r><w:rPr><w:sz w:val=\"24\"/></w:rPr><w:t xml:space=\"preserve\">{s}</w:t></w:r></w:p>")
}

#[test]
fn drop_cap_made_changed_and_removed() {
    let mut e = with(&(p("Antes") + &p("Erase una vez un rey") + &p("Después")));
    let s = Sitio { i: 3, ..nth(&e, 1) };
    let s = e.set_drop_cap((s, s), Some(DropCapSettings { lines: 3, letters: 1, distance: 6. })).unwrap();
    assert_eq!(texts(&e), ["Antes", "E", "rase una vez un rey", "Después"]);
    // The cursor stays on the same letter.
    assert_eq!((s.1.p, s.1.i), (nth(&e, 2).p, 2));
    let x = part(&mut e, "word/document.xml");
    assert!(x.contains("w:dropCap=\"drop\"") && x.contains("w:lines=\"3\"") && x.contains("w:hSpace=\"120\""), "{x}");
    let frame = nth(&e, 1).p;
    let d = e.parrafo(frame).unwrap().prop.drop_cap.unwrap();
    assert_eq!(d.lines, 3);
    assert_eq!(e.drop_cap_frame(nth(&e, 2).p), Some(frame));
    assert_eq!(e.drop_cap_at(nth(&e, 2).p), Some(DropCapSettings { lines: 3, letters: 1, distance: 6. }));
    // Two letters, from the frame itself.
    let s = e.set_drop_cap((nth(&e, 1), nth(&e, 1)), Some(DropCapSettings { lines: 2, letters: 2, distance: 0. })).unwrap();
    assert_eq!(texts(&e), ["Antes", "Er", "ase una vez un rey", "Después"]);
    assert_eq!(e.drop_cap_at(s.1.p).map(|d| (d.lines, d.letters)), Some((2, 2)));
    // Away: the letters go back with the paragraph's format.
    e.set_drop_cap((nth(&e, 2), nth(&e, 2)), None).unwrap();
    assert_eq!(texts(&e), ["Antes", "Erase una vez un rey", "Después"]);
    assert!(e.parrafo(nth(&e, 1).p).unwrap().trozos.iter().all(|t| t.prop.tam == 12.));
    assert!(!part(&mut e, "word/document.xml").contains("dropCap"));
    // Undo brings everything back, step by step.
    e.deshacer(false).unwrap();
    assert_eq!(texts(&e)[1], "Er");
    e.deshacer(false).unwrap();
    e.deshacer(false).unwrap();
    assert_eq!(texts(&e), ["Antes", "Erase una vez un rey", "Después"]);
}

#[test]
fn hyphenation_switches() {
    let mut e = with(&(p("uno") + &p("dos")));
    assert!(!e.doc.hyphenation);
    let s = (nth(&e, 0), nth(&e, 0));
    e.set_hyphenation(s, true).unwrap();
    assert!(e.doc.hyphenation);
    let x = part(&mut e, "word/settings.xml");
    assert!(x.contains("autoHyphenation"));
    e.set_paragraph_hyphenation((nth(&e, 1), nth(&e, 1)), false).unwrap();
    assert!(e.parrafo(nth(&e, 1).p).unwrap().prop.no_hyphenation);
    assert!(!e.parrafo(nth(&e, 0).p).unwrap().prop.no_hyphenation);
    e.set_paragraph_hyphenation((nth(&e, 1), nth(&e, 1)), true).unwrap();
    assert!(!e.parrafo(nth(&e, 1).p).unwrap().prop.no_hyphenation);
    e.set_hyphenation(s, false).unwrap();
    assert!(!e.doc.hyphenation && !part(&mut e, "word/settings.xml").contains("autoHyphenation"));
}

#[test]
fn line_numbers_in_the_section() {
    let mut e = with(&(p("uno") + &p("dos")));
    let s = (nth(&e, 0), nth(&e, 0));
    let l = LineNumbers { count_by: 5, start: 1, distance: 0., restart: LineRestart::Continuous };
    e.set_line_numbers(s, Some(l)).unwrap();
    assert_eq!(e.doc.secciones[0].line_numbers, Some(l));
    assert!(part(&mut e, "word/document.xml").contains("<w:lnNumType w:countBy=\"5\" w:restart=\"continuous\"/>"));
    e.set_paragraph_line_numbers((nth(&e, 1), nth(&e, 1)), false).unwrap();
    assert!(e.parrafo(nth(&e, 1).p).unwrap().prop.no_line_numbers);
    e.set_line_numbers(s, None).unwrap();
    assert_eq!(e.doc.secciones[0].line_numbers, None);
}

#[test]
fn live_fields_read_and_inserted() {
    let date = "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> DATE \\@ \"yyyy\" </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>1999</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>";
    let simple = "<w:p><w:fldSimple w:instr=\" FILENAME \"><w:r><w:t>viejo.docx</w:t></w:r></w:fldSimple></w:p>";
    let mut e = with(&format!("{date}{simple}"));
    let field = |e: &Editor, n: usize| {
        e.parrafo(nth(e, n).p).unwrap().trozos.iter().find_map(|t| if let Cont::Field(f) = &t.cont { Some((**f).clone()) } else { None })
    };
    let f = field(&e, 0).unwrap();
    assert_eq!(f.cached, "1999");
    let year = f.value(&e.doc.field_data, "es");
    assert!(year.len() == 4 && year != "1999", "{year}");
    assert_eq!(field(&e, 1).unwrap().value(&e.doc.field_data, "es"), "viejo.docx");
    e.doc.field_data.path = Some("/tmp/nuevo.docx".into());
    assert_eq!(field(&e, 1).unwrap().value(&e.doc.field_data, "es"), "nuevo.docx");
    // A field counts as one character, as page numbers do.
    assert_eq!(e.logico(nth(&e, 0).p), "\u{1}");
    let s = (nth(&e, 1), nth(&e, 1));
    e.insert_field(s, FieldKind::Time, 1, 1).unwrap();
    assert!(part(&mut e, "word/document.xml").contains("TIME \\@ &quot;H:mm&quot;") || part(&mut e, "word/document.xml").contains("TIME \\@ \"H:mm\""));
    // The path is kept when the document is read again.
    assert_eq!(e.doc.field_data.path.as_deref(), Some("/tmp/nuevo.docx"));
    assert!(matches!(field(&e, 1).unwrap().kind, crate::fields::LiveField::Date { time: true, .. }));
}

#[test]
fn word_under_the_cursor() {
    let e = with(&p("Hola, mundo bonito"));
    let s = Sitio { i: 8, ..nth(&e, 0) };
    let ((a, b), w) = e.word_at(s).unwrap();
    assert_eq!((a.i, b.i, w.as_str()), (6, 11, "mundo"));
    assert_eq!(e.word_at(Sitio { i: 0, ..s }).unwrap().1, "Hola");
    assert!(e.word_at(Sitio { i: 4, ..s }).is_some_and(|x| x.1 == "Hola"));
    assert!(e.word_at(Sitio { i: 5, ..s }).is_none());
}
