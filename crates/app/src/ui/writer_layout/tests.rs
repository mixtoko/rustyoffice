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
    b.app.dialog.as_mut().unwrap().set(crate::ui::dialog::LETTERS_SIZE, "30");
    key(&mut b, Key::Enter, Mods::default());
    assert!(vw(&mut b).pages[0].texts.iter().any(|t| t.size == 30.));
    let i = b.app.style_names().iter().position(|e| e.0 == "Mío").unwrap();
    b.app.writer_layout_cmd(Am::Backspace(i as u16));
    assert!(!b.app.style_names().iter().any(|e| e.0 == "Mío"));
    b.app.make(Action::Undo);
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
    // A heading and the ones below it change level together.
    key(&mut b, Key::Enter, Mods::default());
    typed(&mut b, "Dos");
    b.app.edit_word(|e, s| e.paragraphs_with(s, &ParaFormat::Style("+heading 2".into())));
    b.paint();
    b.app.writer_layout_cmd(Am::GoTo(0));
    b.paint();
    let levels = |b: &mut Bench| vw(b).with_editor(|e| e.titles().iter().map(|t| t.1).collect::<Vec<_>>()).unwrap();
    assert_eq!(levels(&mut b), [0, 1]);
    b.app.writer_layout_cmd(Am::ChapterLevel(false));
    assert_eq!(levels(&mut b), [1, 2]);
    b.app.writer_layout_cmd(Am::ChapterLevel(true));
    b.app.writer_layout_cmd(Am::ChapterLevel(true));
    assert_eq!(levels(&mut b), [0, 1]);
    key(&mut b, Key::F5, Mods::default());
    assert!(b.app.writer_layout.nav.is_none());
}

#[test]
fn shapes_are_selected_moved_and_deleted() {
    let mut b = bench();
    typed(&mut b, "Texto");
    b.app.writer_layout_cmd(Am::Draw(1));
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
fn several_shapes_in_a_group() {
    let mut b = bench();
    typed(&mut b, "Texto");
    let centre = |b: &mut Bench, i: usize| {
        let o = vw(b).pages[0].objects[i].bbox;
        let c = vw(b).to_screen(0, o);
        (c[0] + c[2] / 2., c[1] + c[3] / 2.)
    };
    let shift = Mods { shift: true, ..Default::default() };
    let press = |b: &mut Bench, (x, y): (f32, f32), m| {
        b.app.move_to(x, y);
        b.app.press(x, y, m, 1);
        b.app.release(x, y);
    };
    b.app.writer_layout_cmd(Am::Draw(1));
    key(&mut b, Key::Enter, Mods::default());
    b.paint();
    // The first one, out of the way of the second.
    let (x, y) = centre(&mut b, 0);
    b.app.move_to(x, y);
    b.app.press(x, y, Mods::default(), 1);
    b.app.move_to(x + 200., y + 130.);
    b.app.release(x + 200., y + 130.);
    b.paint();
    b.app.writer_layout.object = None;
    b.app.writer_layout_cmd(Am::Draw(3));
    key(&mut b, Key::Enter, Mods::default());
    b.paint();
    let before: Vec<[f32; 4]> = vw(&mut b).pages[0].objects.iter().map(|o| o.bbox).collect();
    assert_eq!(before.len(), 2);
    let (p, q) = (centre(&mut b, 0), centre(&mut b, 1));
    press(&mut b, p, Mods::default());
    press(&mut b, q, shift);
    b.paint();
    assert_eq!(b.app.more_chosen().len(), 1);
    // The same one again leaves it out.
    press(&mut b, q, shift);
    assert!(b.app.more_chosen().is_empty());
    press(&mut b, q, shift);
    assert!(b.app.object_menu(q.0, q.1) && b.app.group_options().len() == 1);
    key(&mut b, Key::Esc, Mods::default());
    b.app.writer_layout_cmd(Am::Group);
    b.paint();
    let o = vw(&mut b).pages[0].objects.clone();
    let union = |k: usize| before.iter().map(|c| c[k]).fold(f32::MAX, f32::min);
    assert!(o.len() == 1 && (o[0].bbox[0] - union(0)).abs() < 0.5 && (o[0].bbox[1] - union(1)).abs() < 0.5, "{o:?} {before:?} {:?}", b.app.tabs[0].note);
    assert!(b.app.object_selected());
    b.app.writer_layout_cmd(Am::Ungroup);
    b.paint();
    let mut after: Vec<[f32; 4]> = vw(&mut b).pages[0].objects.iter().map(|o| o.bbox).collect();
    let mut before = before;
    for v in [&mut after, &mut before] {
        v.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    assert!(after.len() == 2 && after.iter().flatten().zip(before.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.5), "{after:?} {before:?}");
    assert_eq!(b.app.more_chosen().len(), 1);
    // Deleted together, and back in one step.
    key(&mut b, Key::Delete, Mods::default());
    assert!(vw(&mut b).pages[0].objects.is_empty());
    b.app.make(Action::Undo);
    assert_eq!(vw(&mut b).pages[0].objects.len(), 2);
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
    b.app.writer_layout_cmd(Am::Accept);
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
    b.app.writer_layout_cmd(Am::Accept);
    b.paint();
    assert!(vw(&mut b).pages[0].tables.is_empty());
    assert!(vw(&mut b).pages[0].text().contains("c\td"));
    for _ in 0..3 {
        b.app.make(Action::Undo);
    }
    b.paint();
    assert_eq!(vw(&mut b).pages[0].tables.len(), 1);
}

/// A text box drawn on a page, with the cursor in another one, is where what is typed goes.
#[test]
fn a_drawn_box_takes_what_is_typed() {
    let mut b = bench();
    typed(&mut b, "Portada");
    key(&mut b, Key::Enter, Mods { ctrl: true, ..Default::default() });
    vw(&mut b).scroll_to(true, 0.);
    b.paint();
    let a = vw(&mut b).to_screen(0, [150., 300., 100., 20.]);
    b.app.writer_layout_cmd(Am::Draw(0));
    b.app.press(a[0], a[1], Mods::default(), 1);
    b.app.move_to(a[0] + a[2], a[1] + a[3]);
    b.app.release(a[0] + a[2], a[1] + a[3]);
    b.paint();
    typed(&mut b, "unas palabras");
    let g = &vw(&mut b).pages;
    assert_eq!(g[0].objects.len(), 1);
    let c = g[0].objects[0].bbox;
    assert!((c[1] - 300.).abs() < 1., "{c:?}");
    let t: Vec<&layout::PageText> = g.iter().flat_map(|g| &g.texts).filter(|t| t.shape.text.contains("palabras")).collect();
    assert!(t.len() == 1 && t[0].x > 150. && t[0].y > 300.);
}

/// A shape is drawn by dragging, from any corner, and left chosen; a click gives its usual size.
#[test]
fn shapes_are_drawn_on_the_page() {
    let mut b = bench();
    typed(&mut b, "Texto");
    let k = vw(&mut b).scale();
    let at = vw(&mut b).to_screen(0, [150., 200., 0., 0.]);
    let draw = |b: &mut Bench, a: (f32, f32), z: (f32, f32)| {
        b.app.move_to(a.0, a.1);
        assert!(b.app.draws_shape());
        b.app.press(a.0, a.1, Mods::default(), 1);
        b.app.move_to(z.0, z.1);
        b.paint();
        b.app.release(z.0, z.1);
        b.paint();
        assert!(!b.app.draws_shape());
    };
    b.app.writer_layout_cmd(Am::Draw(1));
    draw(&mut b, (at[0] + 120., at[1] + 60.), (at[0], at[1]));
    let o = vw(&mut b).pages[0].objects.clone();
    assert_eq!(o.len(), 1);
    let c = o[0].bbox;
    assert!([c[0] - 150., c[1] - 200., c[2] - 120. / k, c[3] - 60. / k].iter().all(|d| d.abs() < 1.), "{c:?}");
    assert!(b.app.object_selected() && b.app.writer_layout.dialog.is_none());
    b.app.make(Action::Undo);
    b.paint();
    assert!(vw(&mut b).pages[0].objects.is_empty());
    // A line that goes up keeps its slope, also when it is saved.
    b.app.writer_layout_cmd(Am::Draw(5));
    draw(&mut b, (at[0], at[1] + 50.), (at[0] + 90., at[1]));
    let bytes = vw(&mut b).with_editor_mut(|e| e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(ooxml::Package::from_bytes(bytes).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(x.contains("flipV=\"1\"") && x.contains("prst=\"line\""), "{x}");
    b.app.make(Action::Undo);
    b.paint();
    // A click, and the cursor is in the text of the box.
    b.app.writer_layout_cmd(Am::Draw(0));
    draw(&mut b, (at[0], at[1]), (at[0], at[1]));
    let c = vw(&mut b).pages[0].objects[0].bbox;
    assert!((c[2] - CM * 5.).abs() < 1. && (c[3] - CM * 3.).abs() < 1., "{c:?}");
    assert!(b.app.writer_layout.dialog.is_none() && vw(&mut b).shape_written_in().is_some());
    key(&mut b, Key::Esc, Mods::default());
    assert!(b.app.object_selected());
    // Esc leaves it, and Enter puts it at the cursor.
    b.app.writer_layout_cmd(Am::Draw(2));
    key(&mut b, Key::Esc, Mods::default());
    assert!(!b.app.draws_shape() && b.app.writer_layout.dialog.is_none());
    b.app.writer_layout_cmd(Am::Draw(2));
    key(&mut b, Key::Enter, Mods::default());
    b.paint();
    assert!(!b.app.draws_shape() && b.app.writer_layout.dialog.is_none() && b.app.object_selected());
    let c = vw(&mut b).pages[0].objects.iter().map(|o| o.bbox).find(|c| (c[2] - CM * 5.).abs() < 1.).unwrap();
    assert!((c[3] - CM * 3.).abs() < 1., "{c:?}");
    // With Shift, as wide as high.
    b.app.make(Action::Undo);
    b.paint();
    let n = vw(&mut b).pages[0].objects.len();
    b.app.writer_layout_cmd(Am::Draw(3));
    b.app.press(at[0], at[1], Mods { shift: true, ..Default::default() }, 1);
    b.app.move_to(at[0] + 90., at[1] + 40.);
    b.app.release(at[0] + 90., at[1] + 40.);
    b.paint();
    let c = b.app.chosen_box().unwrap();
    assert!(vw(&mut b).pages[0].objects.len() == n + 1 && (c[2] - c[3]).abs() < 1. && (c[2] - 90. / k).abs() < 1., "{c:?}");
}

#[test]
fn a_style_takes_all_the_format_of_paragraphs_and_letters() {
    use crate::ui::dialog::{paragraph as p, style, Act, LETTERS_FIGURES, LETTERS_UNDERLINE};
    let mut b = bench();
    typed(&mut b, "Hola");
    b.app.edit_word(|e, s| e.new_style(s, "Aviso", false).map(|r| r.0));
    key(&mut b, Key::F11, Mods::default());
    let i = b.app.style_names().iter().position(|e| e.0 == "Aviso").unwrap();
    b.app.writer_layout_cmd(Am::Modify(i as u16));
    b.paint();
    // Every page paints, and what is touched in one is there in the end.
    for page in 0..7 {
        b.app.dialog_action(Act::Choose(100, page));
        b.paint();
        match page {
            0 => b.app.dialog.as_mut().unwrap().set(style::NAME, "Aviso grande"),
            1 => b.app.dialog_action(Act::Choose(LETTERS_UNDERLINE, 2)),
            2 => b.app.dialog_action(Act::Choose(LETTERS_FIGURES, 2)),
            4 => b.app.dialog_action(Act::Toggle(p::KEEP_NEXT)),
            5 => {
                b.app.dialog.as_mut().unwrap().set(p::STOP, "5");
                b.app.dialog_action(Act::Button(p::ADD));
            }
            6 => {
                b.app.dialog_action(Act::Button(p::ALL));
                b.app.dialog_action(Act::Toggle(p::BETWEEN));
                b.app.dialog_action(Act::Toggle(p::BOX_SHADOW));
                b.app.dialog.as_mut().unwrap().set(p::GAPS[1], "20");
            }
            _ => {}
        }
        b.paint();
    }
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    let gaps = |e: &mut document::edit::Editor| {
        let p = &e.paragraph(e.start().p).unwrap().prop;
        (p.borders.map(|b| b.unwrap().space), p.border_between.is_some(), p.border_shadow)
    };
    assert_eq!(vw(&mut b).with_editor_mut(gaps).unwrap(), ([4., 20., 4., 4.], true, true));
    let look = |e: &mut document::edit::Editor| {
        let p = e.paragraph(e.start().p).unwrap();
        (p.prop.keep_next, p.prop.tabs.len(), p.prop.borders.iter().flatten().count(), p.chunks[0].prop.underline)
    };
    let want = (true, 1, 4, Some(document::Underline::Double));
    assert_eq!(vw(&mut b).with_editor_mut(look).unwrap(), want);
    assert!(b.app.style_names().iter().any(|e| e.0 == "Aviso grande"));
    // In the style and not in the paragraph, also through ODT.
    let docx = vw(&mut b).with_editor_mut(|e| e.bytes()).unwrap().unwrap();
    let odt = odf::text::from_docx(&docx).unwrap().bytes;
    for x in [docx, odf::text::to_docx(&odt).unwrap().bytes] {
        let mut e = document::edit::Editor::new(x).unwrap();
        assert_eq!(look(&mut e), want);
        let s = e.list_styles().into_iter().find(|s| s.data.name == "Aviso grande").unwrap();
        assert!(s.para.keep_next && s.letters.underline == want.3 && s.para.tabs.len() == 1);
    }
    b.app.make(Action::Undo);
    assert_eq!(vw(&mut b).with_editor_mut(look).unwrap(), (false, 0, 0, None));
}

/// What is turned is held, sized, turned and moved by where it is seen.
#[test]
fn a_turned_shape_is_held_where_it_is_seen() {
    let mut b = bench();
    typed(&mut b, "Texto");
    let at = vw(&mut b).to_screen(0, [150., 200., 0., 0.]);
    let drag = |b: &mut Bench, a: (f32, f32), z: (f32, f32)| {
        b.app.press(a.0, a.1, Mods::default(), 1);
        b.app.move_to(z.0, z.1);
        b.paint();
        b.app.release(z.0, z.1);
        b.paint();
    };
    b.app.writer_layout_cmd(Am::Draw(1));
    drag(&mut b, (at[0], at[1]), (at[0] + 120., at[1] + 60.));
    let seen = |b: &mut Bench| {
        let o = vw(b).pages[0].objects[0].clone();
        let c = vw(b).to_screen(0, o.bbox);
        (c.map(|v| v.round()), o.turn)
    };
    let (c, _) = seen(&mut b);
    // By the handle over it, to the right: a quarter.
    let (x, y) = (c[0] + 60., c[1] + 30.);
    drag(&mut b, (x, c[1] - 22.), (x + 100., y + 1.));
    assert_eq!(seen(&mut b), (c, 90.));
    // Its first corner is now at the top right, and the one in front of it, below on the left.
    let near = |a: [f32; 4], b: [f32; 4]| (0..4).all(|k| (a[k] - b[k]).abs() < 2.);
    drag(&mut b, (x + 30., y - 60.), (x + 40., y - 80.));
    let (n, turn) = seen(&mut b);
    // 20 more along its width, which goes down, and 10 more of height.
    let want = [x + 5. - 70., y - 10. - 35., 140., 70.];
    assert!(turn == 90. && near(n, want), "{n:?} {want:?}");
    // It is taken from where it is seen, and not from where its box would be.
    b.app.press(n[0] + 3., n[1] + 35., Mods::default(), 1);
    b.app.release(n[0] + 3., n[1] + 35.);
    assert!(!b.app.object_selected());
    drag(&mut b, (x, y + 40.), (x + 30., y + 70.));
    let (m, _) = seen(&mut b);
    assert!(near(m, [n[0] + 30., n[1] + 30., n[2], n[3]]), "{m:?} {n:?}");
    // Straight again, in the file too.
    drag(&mut b, (m[0] + 70. + 35. + 22., m[1] + 35.), (m[0] + 71., m[1] - 90.));
    assert_eq!(seen(&mut b).1, 0.);
    let bytes = vw(&mut b).with_editor_mut(|e| e.bytes().unwrap()).unwrap();
    let x = String::from_utf8(ooxml::Package::from_bytes(bytes).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(x.contains("<a:xfrm>"), "{x}");
    for _ in 0..4 {
        b.app.make(Action::Undo);
    }
    b.paint();
    assert_eq!(seen(&mut b), (c, 0.));
}

/// Painting a chosen object does not look for it in the document again until this changes.
#[test]
fn a_chosen_object_is_looked_for_once() {
    let mut b = bench();
    typed(&mut b, "Texto");
    b.app.writer_layout_cmd(Am::Draw(1));
    let at = vw(&mut b).to_screen(0, [150., 200., 0., 0.]);
    b.app.press(at[0], at[1], Mods::default(), 1);
    b.app.move_to(at[0] + 90., at[1] + 60.);
    b.app.release(at[0] + 90., at[1] + 60.);
    b.paint();
    let (of, yes) = b.app.writer_layout.turns.unwrap();
    assert!(yes && of.2 == b.app.writer_layout.object.as_ref().unwrap().ov.id);
    // Another answer stays while nothing changes, so nobody asked again.
    b.app.writer_layout.turns = Some((of, false));
    b.paint();
    assert_eq!(b.app.writer_layout.turns, Some((of, false)));
    // Moved, the document is another one.
    b.app.press(at[0] + 45., at[1] + 30., Mods::default(), 1);
    b.app.move_to(at[0] + 65., at[1] + 50.);
    b.app.release(at[0] + 65., at[1] + 50.);
    b.paint();
    assert!(b.app.writer_layout.turns.is_some_and(|t| t.0 != of && t.1));
}

/// In columns that end at the same height, the text goes round what is dropped in one of them and
/// its paragraph may change column: it stays where it was left, in one step.
#[test]
fn a_shape_dropped_in_another_column_stays_there() {
    let body: String = (0..24).map(|k| format!("<w:p><w:r><w:t>{k} {}</w:t></w:r></w:p>", "palabras de un texto cualquiera ".repeat(3 + k % 4))).collect();
    let end = "<w:p><w:pPr><w:sectPr><w:type w:val=\"continuous\"/><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\"/><w:cols w:num=\"2\" w:space=\"400\"/></w:sectPr></w:pPr></w:p><w:p><w:r><w:t>fin</w:t></w:r></w:p>";
    let mut wrong = vec![];
    for (fx, fy) in [(0.62, 0.12), (0.62, 0.25), (0.62, 0.38), (0.12, 0.3), (0.62, 0.45)] {
        let mut q = ooxml::Package::from_bytes(document::edit::Editor::blank().bytes().unwrap()).unwrap();
        let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
        let i = x.find("<w:body>").unwrap() + 8;
        let j = x.rfind("<w:sectPr").unwrap();
        q.set("word/document.xml", format!("{}{body}{end}{}", &x[..i], x[j..].replacen("<w:sectPr>", "<w:sectPr><w:type w:val=\"continuous\"/>", 1)).into_bytes());
        let mut b = Bench::new();
        b.open("columns.docx", &q.write().unwrap());
        b.app.prepare_word().unwrap();
        b.app.edit_word(|e, _| Ok((e.start(), e.start())));
        b.paint();
        b.app.writer_layout_cmd(Am::Draw(1));
        key(&mut b, Key::Enter, Mods::default());
        let c = vw(&mut b).object_places()[0];
        b.click(c[0] + c[2] / 2., c[1] + c[3] / 2.);
        let o = b.app.refreshed_selection().expect("chosen");
        b.app.edit_word(|e, s| e.wrap(s, o.id, document::edit::Wrapper::Square));
        b.paint();
        let o = vw(&mut b).find_object(o.id, 0).unwrap();
        let v = vw(&mut b);
        let (pw, ph) = (v.pages[0].width, v.pages[0].height);
        let to = (pw * fx, ph * fy);
        let mouse = (to.0 + o.bbox[2] / 2., to.1 + o.bbox[3] / 2.);
        b.app.drop_object(o.id, false, (0, mouse.0, mouse.1), (0, to.0, to.1));
        let n = vw(&mut b).find_object(o.id, 0).unwrap();
        if n.page_idx != 0 || (n.bbox[0] - to.0).abs() > 2. || (n.bbox[1] - to.1).abs() > 2. {
            wrong.push(format!("to {to:?}: {:?}", n.bbox));
        }
        b.app.make(Action::Undo);
        assert_eq!(vw(&mut b).find_object(o.id, 0).map(|n| n.bbox), Some(o.bbox));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// A line has no height: it is taken from nearby, and does not get one when it is made longer.
#[test]
fn a_straight_line_is_taken_and_made_longer() {
    use document::edit::{NewShape, ShapeKind};
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    let f = NewShape { kind: ShapeKind::Line, fill: None, shape_outline: Some((1.5, 0xFF0000)), text: String::new(), width: 100., height: 0., x: Some(150.), y: 100. };
    b.app.edit_word(|e, s| e.insert_shape(s, &f));
    b.paint();
    let c = vw(&mut b).object_places()[0];
    let press = |b: &mut Bench, (x, y): (f32, f32), by: f32| {
        b.app.press(x, y, Mods::default(), 1);
        b.app.move_to(x + by, y);
        b.app.release(x + by, y);
        b.paint();
    };
    press(&mut b, (c[0] + 40., c[1] + 2.), 0.);
    assert!(b.app.object_selected());
    press(&mut b, (c[0] + c[2], c[1]), 30.);
    let n = vw(&mut b).object_places()[0];
    assert!((n[2] - c[2] - 30.).abs() < 1. && n[3] < 0.1, "{c:?} {n:?}");
    press(&mut b, (n[0], n[1]), -20.);
    let n = vw(&mut b).object_places()[0];
    assert!((n[0] - c[0] + 20.).abs() < 1. && (n[2] - c[2] - 50.).abs() < 1. && n[3] < 0.1, "{c:?} {n:?}");
}
