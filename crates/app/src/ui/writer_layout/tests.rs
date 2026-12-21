use super::super::tests::Bench;
use super::*;
use document::edit::ParaFormat;

fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b
}
fn vw(b: &mut Bench) -> &mut WordView {
    match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
        Some(View::Word(v)) => v,
        _ => panic!("no es un documento"),
    }
}
fn typed(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}
fn key(b: &mut Bench, k: Key, m: Mods) {
    b.app.key(k, m, None);
    b.paint();
}

#[test]
fn styles_panel_creates_applies_and_deletes() {
    let mut b = bench();
    typed(&mut b, "Hola");
    key(&mut b, Key::F11, Mods::default());
    assert!(b.app.writer_layout.styles.is_some());
    assert!(b.app.style_names().iter().any(|e| e.0 == "Normal"));
    b.app.writer_layout_cmd(Am::NewStyle);
    assert!(b.app.writer_layout.dialog.is_some());
    typed(&mut b, "Mío");
    key(&mut b, Key::Enter, Mods::default());
    assert!(b.app.writer_layout.dialog.is_none());
    let n = b.app.style_names();
    let i = n.iter().position(|e| e.0 == "Mío").expect("el estilo nuevo");
    assert_eq!(n[i].1, 1, "se aplica al párrafo");
    // Changed: bigger, and every paragraph with it changes at once.
    b.app.writer_layout_cmd(Am::Modify(i as u16));
    let d = b.app.writer_layout.dialog.as_mut().unwrap();
    d.focus = 2;
    typed(&mut b, "");
    if let Some((_, dialog::Value::Combo(c, _))) = b.app.writer_layout.dialog.as_mut().unwrap().fields.get_mut(2) {
        *c = TextField::new("30");
    }
    key(&mut b, Key::Enter, Mods::default());
    assert!(vw(&mut b).pages[0].texts.iter().any(|t| t.size == 30.));
    let i = b.app.style_names().iter().position(|e| e.0 == "Mío").unwrap();
    b.app.writer_layout_cmd(Am::Backspace(i as u16));
    assert!(!b.app.style_names().iter().any(|e| e.0 == "Mío"));
    b.app.make(Action::Undo);
    b.app.refresh_styles_panel();
    assert!(b.app.style_names().iter().any(|e| e.0 == "Mío"));
    key(&mut b, Key::F11, Mods::default());
    assert!(b.app.writer_layout.styles.is_none());
}

#[test]
fn navigator_refreshes_and_jumps() {
    let mut b = bench();
    typed(&mut b, "Uno");
    b.app.edit_word(|e, s| e.paragraphs_with(s, &ParaFormat::Style("+heading 1".into())));
    key(&mut b, Key::Enter, Mods::default());
    typed(&mut b, "texto");
    key(&mut b, Key::F5, Mods { ctrl: true, ..Default::default() });
    assert_eq!(b.app.nav_texts(), ["Uno"]);
    // Writing in the heading changes its entry.
    let s = vw(&mut b).with_editor(|e| e.outline()[0].position).unwrap();
    b.app.writer_layout_cmd(Am::GoTo(0));
    assert_eq!(vw(&mut b).cursor_pos().map(|x| x.p), Some(s.p));
    key(&mut b, Key::End, Mods::default());
    typed(&mut b, "s");
    assert_eq!(b.app.nav_texts(), ["Unos"]);
    key(&mut b, Key::F5, Mods { ctrl: true, ..Default::default() });
    assert!(b.app.writer_layout.nav.is_none());
}

#[test]
fn shapes_are_selected_moved_and_deleted() {
    let mut b = bench();
    typed(&mut b, "Texto");
    b.app.writer_layout_cmd(Am::Shape(1));
    key(&mut b, Key::Enter, Mods::default());
    let o = vw(&mut b).pages[0].objects.clone();
    assert_eq!(o.len(), 1);
    let c = vw(&mut b).to_screen(0, o[0].bbox);
    let (x, y) = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
    b.app.move_to(x, y);
    b.app.press(x, y, Mods::default(), 1);
    b.app.move_to(x + 40., y + 30.);
    b.app.release(x + 40., y + 30.);
    b.paint();
    assert!(b.app.object_selected());
    let k = vw(&mut b).scale();
    let n = vw(&mut b).pages[0].objects[0].bbox;
    let note = b.app.tabs[0].note.clone();
    assert!((n[0] - o[0].bbox[0] - 40. / k).abs() < 1., "{n:?} {:?} {note:?}", o[0].bbox);
    key(&mut b, Key::Delete, Mods::default());
    assert!(vw(&mut b).pages[0].objects.is_empty());
    b.app.make(Action::Undo);
    assert_eq!(vw(&mut b).pages[0].objects.len(), 1);
}

#[test]
fn tables_from_menu_and_widths_by_dragging() {
    let mut b = bench();
    for (i, t) in ["a", "b", "c", "d"].iter().enumerate() {
        typed(&mut b, t);
        key(&mut b, if i == 1 { Key::Enter } else if i < 3 { Key::Tab } else { Key::End }, Mods::default());
    }
    key(&mut b, Key::Home, Mods { ctrl: true, shift: true, ..Default::default() });
    b.app.writer_layout_cmd(Am::TextToTable);
    b.paint();
    let t = vw(&mut b).pages[0].tables.clone();
    assert_eq!(t.len(), 1, "one table on the page");
    assert_eq!(t[0].borders.len(), 3);
    // Dragging the middle edge 40 pixels to the right.
    let c = vw(&mut b).to_screen(0, t[0].bbox);
    let k = vw(&mut b).scale();
    let (x, y) = (c[0] + t[0].borders[1] * k, c[1] + c[3] / 2.);
    assert_eq!(b.app.move_to(x, y).1, Cursor::ColResize);
    b.app.press(x, y, Mods::default(), 1);
    b.app.move_to(x + 40., y);
    b.app.release(x + 40., y);
    b.paint();
    let n = vw(&mut b).pages[0].tables[0].borders.clone();
    assert!((n[1] - t[0].borders[1] - 40. / k).abs() < 1., "{n:?} {:?}", t[0].borders);
    assert!((n[2] - t[0].borders[2]).abs() < 0.5, "the table keeps its width");
    b.app.writer_layout_cmd(Am::TableBefore(false));
    b.app.writer_layout_cmd(Am::TableToText);
    b.paint();
    assert!(vw(&mut b).pages[0].tables.is_empty());
    assert!(vw(&mut b).pages[0].text().contains("c\td"));
    for _ in 0..3 {
        b.app.make(Action::Undo);
    }
    b.paint();
    assert_eq!(vw(&mut b).pages[0].tables.len(), 1);
}
