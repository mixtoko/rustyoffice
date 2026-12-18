use super::*;
use crate::interfaz::pruebas::Banco;

fn type_text(b: &mut Banco, s: &str) {
    for c in s.chars() {
        let t = c.to_string();
        let k = match c {
            '\n' => Tecla::Intro,
            c => Tecla::Letra(c.to_lowercase().next().unwrap()),
        };
        b.app.tecla(k, Mods::default(), Some(&t));
    }
    b.pintar();
}
fn key(b: &mut Banco, k: Tecla, mayus: bool) {
    b.app.tecla(k, Mods { mayus, ..Default::default() }, None);
    b.pintar();
}
fn outlines(b: &mut Banco) -> Vec<OutlineSlide> {
    let v = b.app.laminas().unwrap();
    let n = v.num();
    let e = v.editor.as_mut().unwrap();
    (0..n).map(|k| e.outline(k)).collect()
}
fn body(v: &[(u8, &str)]) -> Option<Vec<(u8, String)>> {
    Some(v.iter().map(|(l, s)| (*l, s.to_string())).collect())
}

#[test]
fn typing_an_outline_builds_slides() {
    let mut b = Banco::nuevo();
    b.app.nueva_presentacion();
    b.pintar();
    b.app.hacer(Accion::Proyector(Op::Modo(3)));
    b.pintar();
    assert_eq!(b.app.laminas().unwrap().extra.modo, Modo::Outline);
    // Title of the first slide, then a new slide whose title is demoted into... nothing (no
    // slide before): it stays a slide.
    type_text(&mut b, "Plan\nObjetivos");
    assert_eq!(b.app.laminas().unwrap().num(), 2);
    // Enter, Tab: the new title becomes a line of "Objetivos".
    type_text(&mut b, "\n");
    key(&mut b, Tecla::Tab, false);
    type_text(&mut b, "Vender más\nGastar menos");
    key(&mut b, Tecla::Tab, false);
    let o = outlines(&mut b);
    assert_eq!(o.len(), 2);
    assert_eq!(o[1], OutlineSlide { title: Some("Objetivos".into()), body: body(&[(0, "Vender más"), (1, "Gastar menos")]) });
    // Shift+Tab twice: back to the first level, then a slide of its own.
    key(&mut b, Tecla::Tab, true);
    key(&mut b, Tecla::Tab, true);
    let o = outlines(&mut b);
    assert_eq!(o.len(), 3);
    assert_eq!(o[2].title.as_deref(), Some("Gastar menos"));
    assert_eq!(o[1].body, body(&[(0, "Vender más")]));
    // Backspace at the start of an empty line removes it; undo takes the slide back.
    key(&mut b, Tecla::Esc, false);
    assert_eq!(b.app.laminas().unwrap().extra.modo, Modo::Normal);
    assert_eq!(b.app.laminas().unwrap().actual, 2, "the slide of the cursor");
    b.app.hacer(Accion::Deshacer);
    assert_eq!(outlines(&mut b).len(), 2);
}

#[test]
fn editing_lines_and_clicks() {
    let mut b = Banco::nuevo();
    b.app.nueva_presentacion();
    b.pintar();
    b.app.hacer(Accion::Proyector(Op::Modo(3)));
    b.pintar();
    type_text(&mut b, "Uno\nDos\n");
    key(&mut b, Tecla::Tab, false);
    type_text(&mut b, "ab");
    key(&mut b, Tecla::Izq, false);
    type_text(&mut b, "\n");
    assert_eq!(outlines(&mut b)[1].body, body(&[(0, "a"), (0, "b")]));
    // Backspace at the start joins the lines again.
    key(&mut b, Tecla::Borrar, false);
    assert_eq!(outlines(&mut b)[1].body, body(&[(0, "ab")]));
    // A click on the first title puts the cursor there.
    let (_, y, h) = b.app.laminas().unwrap().extra.outline.tops[0];
    let x = b.app.laminas().unwrap().extra.outline.area[0] + 300.;
    b.app.pulsar(x, y + h / 2., Mods::default(), 1);
    b.app.soltar(x, y + h / 2.);
    b.pintar();
    assert_eq!(b.app.laminas().unwrap().extra.outline.cur, (0, 3));
    type_text(&mut b, "!");
    assert_eq!(outlines(&mut b)[0].title.as_deref(), Some("Uno!"));
}

#[test]
fn notes_page_places_slide_and_notes_on_a_page() {
    let mut b = Banco::nuevo();
    b.app.nueva_presentacion();
    b.pintar();
    b.app.hacer(Accion::Proyector(Op::Modo(4)));
    b.pintar();
    let s = b.app.laminas().unwrap().sitio;
    let page = s.lienzo;
    assert!(page[3] > page[2], "portrait page");
    assert!(s.notas[1] > s.oy && s.notas[1] + s.notas[3] <= page[1] + page[3]);
    // A click on the notes edits them, as in the normal view.
    let (x, y) = (s.notas[0] + 20., s.notas[1] + 20.);
    b.app.mover(x, y);
    b.app.pulsar(x, y, Mods::default(), 1);
    b.app.soltar(x, y);
    b.pintar();
    type_text(&mut b, "Hola");
    b.app.hacer(Accion::Proyector(Op::Modo(0)));
    assert_eq!(b.app.laminas().unwrap().editor.as_mut().unwrap().notas(0), "Hola");
}
