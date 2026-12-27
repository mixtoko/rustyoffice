//! Finding and replacing in the whole of a presentation: also in the groups and in the notes.
use super::*;
use crate::ui::tests::Bench;

/// A slide with a group of two shapes and notes, and another one with the notes hidden.
fn bench() -> (Bench, u32) {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    let mut group = 0;
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        let boxes = [[20., 300., 100., 60.], [140., 300., 100., 60.]];
        let mut ids = vec![];
        for (c, t) in boxes.into_iter().zip(["un gato", "otro gato"]) {
            let id = e.insert_shape(0, 0, c)?;
            e.write(0, id, 0, BodyPos::default(), BodyPos::default(), t, &[])?;
            ids.push((id, c));
        }
        group = e.group_shapes(0, &ids)?;
        e.set_notes(0, "Contar\nlo del gato")
    });
    b.paint();
    (b, group)
}
fn type_text(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}

#[test]
fn goes_into_groups_and_notes() {
    let (mut b, group) = bench();
    b.app.slides().unwrap().without_notes = true;
    b.press_key(Key::Char('f'), true, false);
    type_text(&mut b, "gato");
    let v = b.app.slides().unwrap();
    assert_eq!(v.extra.matches.len(), 3);
    assert_eq!(v.editor.as_ref().unwrap().inside_of(), Some((0, &[group][..])));
    assert!(v.text.as_ref().is_some_and(|t| v.shape(t.shape).is_some()));
    // The first time, to the first one.
    (0..3).for_each(|_| drop(b.press_key(Key::F3, false, false)));
    b.paint();
    let v = b.app.slides().unwrap();
    assert!(v.text.is_none() && v.editor.as_ref().unwrap().inside_of().is_none() && !v.without_notes);
    assert_eq!(v.notes_field.as_ref().map(|c| c.selected().to_string()).as_deref(), Some("gato"));
    // What is written goes on being looked for, not into the notes.
    type_text(&mut b, "s");
    assert_eq!(b.app.query.as_ref().unwrap().text, "gatos");
    assert_eq!(b.app.slides().unwrap().notes_of(0), "Contar\nlo del gato");
}

#[test]
fn replaces_in_groups_and_notes() {
    let (mut b, _) = bench();
    b.press_key(Key::Char('f'), true, false);
    type_text(&mut b, "gato");
    b.app.make(Action::ReplaceField);
    type_text(&mut b, "perro");
    // The first one, then those that remain.
    b.app.make(Action::Replace(false));
    b.paint();
    assert_eq!(b.app.slides().unwrap().extra.matches.len(), 2);
    b.press_key(Key::F3, false, false);
    b.paint();
    b.app.make(Action::Replace(false));
    b.paint();
    assert_eq!(b.app.slides().unwrap().notes_of(0), "Contar\nlo del perro");
    b.app.make(Action::Replace(true));
    b.paint();
    let v = b.app.slides().unwrap();
    let e = v.editor.as_mut().unwrap();
    assert_eq!((e.find("gato", false).len(), e.find("perro", false).len()), (0, 3));
    let bytes = e.bytes().unwrap();
    let mut e = Editor::new(bytes).unwrap();
    assert_eq!((e.find("gato", false).len(), e.find("perro", false).len()), (0, 3));
}

/// What PowerPoint writes for a box with an equation: its text is found, and the box is chosen.
#[test]
fn the_text_beside_an_equation_is_found_but_not_changed() {
    let bx = |t: &str| format!("<p:sp><p:nvSpPr><p:cNvPr id=\"20\" name=\"E\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"1270000\" y=\"1270000\"/><a:ext cx=\"2540000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:p>{t}</a:p></p:txBody></p:sp>");
    let both = format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\">{}</mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent></p:spTree>", bx("<a:r><a:t>Área: </a:t></a:r><a14:m/>"), bx("<a:r><a:t> </a:t></a:r>"));
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let slide = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
    q.set("ppt/slides/slide1.xml", slide.replace("</p:spTree>", &both).into_bytes());
    let mut b = Bench::new();
    b.open("e.pptx", &q.write().unwrap());
    b.press_key(Key::Char('f'), true, false);
    type_text(&mut b, "área");
    let v = b.app.slides().unwrap();
    assert_eq!((v.extra.matches.len(), v.sel.len(), v.text.is_none()), (1, 1, true));
    assert!(v.shape(v.sel[0]).is_some());
    b.app.make(Action::ReplaceField);
    type_text(&mut b, "x");
    b.app.make(Action::Replace(false));
    b.paint();
    assert_eq!(b.app.tabs[b.app.current].note.as_deref(), Some("no se puede editar"));
    assert_eq!(b.app.slides().unwrap().extra.matches.len(), 1);
}
