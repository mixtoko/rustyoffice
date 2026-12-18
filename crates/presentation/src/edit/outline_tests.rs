use super::*;

fn line(l: u8, s: &str) -> (u8, String) {
    (l, s.to_string())
}

#[test]
fn outline_is_read_and_written_by_lines() {
    let mut e = Editor::en_blanco();
    let k = e.nueva_diapositiva(Some(0), 1).unwrap();
    // The first slide: title and subtitle; the new one: title and content.
    assert_eq!(e.outline(0), OutlineSlide { title: Some(String::new()), body: Some(vec![]) });
    let o = OutlineSlide { title: Some("Plan & cifras".into()), body: Some(vec![line(0, "Uno"), line(1, "Uno punto uno"), line(0, "Dos")]) };
    e.set_outline(k, &o, false).unwrap();
    assert_eq!(e.outline(k), o);
    assert_eq!(e.titulo(k), "Plan & cifras");
    // Saved and read again.
    let mut f = Editor::nuevo(e.bytes().unwrap()).unwrap();
    assert_eq!(f.outline(k), o);
    // Typing joins in one undo step; undo goes back.
    let mut o2 = o.clone();
    o2.body.as_mut().unwrap()[1].1.push('!');
    f.set_outline(k, &o2, true).unwrap();
    o2.body.as_mut().unwrap()[1].1.push('!');
    f.set_outline(k, &o2, true).unwrap();
    assert_eq!(f.outline(k), o2);
    f.deshacer(false);
    assert_eq!(f.outline(k), o);
}

#[test]
fn unchanged_paragraphs_keep_their_formatting() {
    let mut e = Editor::en_blanco();
    let k = e.nueva_diapositiva(Some(0), 1).unwrap();
    let o = OutlineSlide { title: Some("T".into()), body: Some(vec![line(0, "Uno"), line(0, "Dos")]) };
    e.set_outline(k, &o, false).unwrap();
    // Bold on "Dos" (second paragraph).
    let (_, forma) = shapes(&e.xml(k).unwrap().0.raiz);
    let forma = forma.unwrap();
    let b = e.xml(k).unwrap().0.raiz.buscar(forma).unwrap().hijo("txBody").unwrap().id;
    e.formatear(k, forma, b, PosT { p: 1, i: 0 }, PosT { p: 1, i: 3 }, &FormatoT::Negrita(true)).unwrap();
    // A line is inserted before it: "Dos" keeps its bold.
    let o2 = OutlineSlide { title: Some("T".into()), body: Some(vec![line(0, "Uno"), line(2, "Nuevo"), line(0, "Dos")]) };
    e.set_outline(k, &o2, false).unwrap();
    assert_eq!(e.outline(k), o2);
    let xml = String::from_utf8(e.xml(k).unwrap().0.escribir()).unwrap();
    assert!(xml.contains("b=\"1\"") && xml.contains("lvl=\"2\""), "{xml}");
    // Everything gone leaves one empty paragraph.
    e.set_outline(k, &OutlineSlide { title: Some("T".into()), body: Some(vec![]) }, false).unwrap();
    assert_eq!(e.outline(k).body, Some(vec![]));
}
