use super::*;
use crate::ui::tests::Bench;

fn type_text(b: &mut Bench, s: &str) {
    for c in s.chars() {
        let t = c.to_string();
        let k = match c {
            '\n' => Key::Enter,
            c => Key::Char(c.to_lowercase().next().unwrap()),
        };
        b.app.key(k, Mods::default(), Some(&t));
    }
    b.paint();
}
fn key(b: &mut Bench, k: Key, shift: bool) {
    b.app.key(k, Mods { shift, ..Default::default() }, None);
    b.paint();
}
fn outlines(b: &mut Bench) -> Vec<OutlineSlide> {
    let v = b.app.slides().unwrap();
    let n = v.num();
    let e = v.editor.as_mut().unwrap();
    (0..n).map(|k| e.outline(k)).collect()
}
fn body(v: &[(u8, &str)]) -> Option<Vec<(u8, String)>> {
    Some(v.iter().map(|(l, s)| (*l, s.to_string())).collect())
}

#[test]
fn typing_an_outline_builds_slides() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(Action::Impress(Op::Mode(3)));
    b.paint();
    assert_eq!(b.app.slides().unwrap().extra.mode, Mode::Outline);
    // Title of the first slide, then a new slide whose title is demoted into... nothing (no
    // slide before): it stays a slide.
    type_text(&mut b, "Plan\nObjetivos");
    assert_eq!(b.app.slides().unwrap().num(), 2);
    // Enter, Tab: the new title becomes a line of "Objetivos".
    type_text(&mut b, "\n");
    key(&mut b, Key::Tab, false);
    type_text(&mut b, "Vender más\nGastar menos");
    key(&mut b, Key::Tab, false);
    let o = outlines(&mut b);
    assert_eq!(o.len(), 2);
    assert_eq!(o[1], OutlineSlide { title: Some("Objetivos".into()), body: body(&[(0, "Vender más"), (1, "Gastar menos")]) });
    // Shift+Tab twice: back to the first level, then a slide of its own.
    key(&mut b, Key::Tab, true);
    key(&mut b, Key::Tab, true);
    let o = outlines(&mut b);
    assert_eq!(o.len(), 3);
    assert_eq!(o[2].title.as_deref(), Some("Gastar menos"));
    assert_eq!(o[1].body, body(&[(0, "Vender más")]));
    // Backspace at the start of an empty line removes it; undo takes the slide back.
    key(&mut b, Key::Esc, false);
    assert_eq!(b.app.slides().unwrap().extra.mode, Mode::Normal);
    assert_eq!(b.app.slides().unwrap().current, 2, "the slide of the cursor");
    b.app.make(Action::Undo);
    assert_eq!(outlines(&mut b).len(), 2);
}

#[test]
fn editing_lines_and_clicks() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(Action::Impress(Op::Mode(3)));
    b.paint();
    type_text(&mut b, "Uno\nDos\n");
    key(&mut b, Key::Tab, false);
    type_text(&mut b, "ab");
    key(&mut b, Key::Left, false);
    type_text(&mut b, "\n");
    assert_eq!(outlines(&mut b)[1].body, body(&[(0, "a"), (0, "b")]));
    // Backspace at the start joins the lines again.
    key(&mut b, Key::Backspace, false);
    assert_eq!(outlines(&mut b)[1].body, body(&[(0, "ab")]));
    // A click on the first title puts the cursor there.
    let (_, y, h) = b.app.slides().unwrap().extra.outline.tops[0];
    let x = b.app.slides().unwrap().extra.outline.area[0] + 300.;
    b.app.press(x, y + h / 2., Mods::default(), 1);
    b.app.release(x, y + h / 2.);
    b.paint();
    assert_eq!(b.app.slides().unwrap().extra.outline.cur, (0, 3));
    type_text(&mut b, "!");
    assert_eq!(outlines(&mut b)[0].title.as_deref(), Some("Uno!"));
}

#[test]
fn notes_page_places_slide_and_notes_on_a_page() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(Action::Impress(Op::Mode(4)));
    b.paint();
    let s = b.app.slides().unwrap().position;
    let page = s.canvas;
    assert!(page[3] > page[2], "portrait page");
    assert!(s.notes[1] > s.oy && s.notes[1] + s.notes[3] <= page[1] + page[3]);
    // A click on the notes edits them, as in the normal view.
    let (x, y) = (s.notes[0] + 20., s.notes[1] + 20.);
    b.app.move_to(x, y);
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    b.paint();
    type_text(&mut b, "Hola");
    b.app.make(Action::Impress(Op::Mode(0)));
    assert_eq!(b.app.slides().unwrap().editor.as_mut().unwrap().notes(0), "Hola");
}

/// The notes page on the screen has the whole of a long header and footer, as it is printed.
#[test]
fn long_header_of_the_notes_page() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(Action::Impress(Op::Mode(4)));
    b.paint();
    let words: Vec<String> = (0..60).map(|i| format!("word{i}")).collect();
    let look = presentation::NotesPage { header: words.join(" "), footer: words.join(" "), number: true, ..b.app.slides().unwrap().notes_page() };
    b.app.slides().unwrap().editor.as_mut().unwrap().set_notes_page(&look).unwrap();
    b.paint();
    let theme = crate::LIGHT;
    let v = b.app.slides().unwrap();
    let (page, slide) = (v.position.canvas, v.position.oy);
    let o = v.notes_page_edges(&mut render::Fonts::default(), &theme);
    let t: Vec<(f32, f32, f32, String)> = o.iter().filter_map(|c| if let render::Command::Text { x, y, size, shape, .. } = c { Some((*x, *y, x + shape.width * size, shape.text.trim().to_string())) } else { None }).collect();
    assert!(t.iter().all(|t| t.0 > page[0] && t.2 < page[0] + page[2] && t.1 > page[1] && t.1 < page[1] + page[3]), "{page:?} {t:?}");
    let all = |up: bool| t.iter().filter(|t| (t.1 < slide) == up).flat_map(|t| t.3.split(' ')).filter(|s| s.starts_with("word")).map(String::from).collect::<Vec<_>>();
    assert_eq!((all(true), all(false)), (words.clone(), words));
}

#[test]
fn long_notes_and_outline_lines_wrap() {
    let long = "palabra ".repeat(60);
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    // Notes page: the notes wrap to the page, and a click on the second row lands there.
    b.app.make(Action::Impress(Op::Mode(4)));
    b.paint();
    let s = b.app.slides().unwrap().position;
    let (x, y) = (s.notes[0] + 20., s.notes[1] + 20.);
    b.app.move_to(x, y);
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    b.paint();
    type_text(&mut b, long.trim_end());
    let e = b.app.drawn_fields.iter().find(|f| f.0 == FieldId::Notes).map(|f| f.1.clone()).unwrap();
    assert!(e.wrap.len() > 3, "{:?}", e.wrap);
    let second = e.wrap[1];
    assert_eq!(&long[second - 8..second], "palabra ", "rows break after a space");
    let (x, y) = (e.bbox[0] + 1., e.y0 + e.step * 1.5);
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    b.paint();
    let notes = b.app.slides().unwrap().notes_field.clone().unwrap();
    assert_eq!(notes.cur, second);
    // Outline: the title wraps, its line grows, and a click on its second row lands there.
    b.app.make(Action::Impress(Op::Mode(3)));
    b.paint();
    type_text(&mut b, long.trim_end());
    let o = &b.app.slides().unwrap().extra.outline;
    let (_, top, h) = o.tops[0];
    assert!(h > TITLE_SIZE * 1.9 + row_step(TITLE_SIZE) * 2., "{h}");
    let starts = o.rows[0].1.clone();
    let x = o.area[0] + LEFT + 1.;
    b.app.press(x, top + TITLE_SIZE * 1.9 + 2., Mods::default(), 1);
    b.app.release(x, top + TITLE_SIZE * 1.9 + 2.);
    b.paint();
    assert_eq!(b.app.slides().unwrap().extra.outline.cur, (0, starts[1]));
}

/// What is written here fits in the slide, as what is written in it.
#[test]
fn long_text_gets_smaller() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    b.app.make(Action::Impress(Op::Mode(3)));
    b.paint();
    type_text(&mut b, "Plan\nObjetivos\n");
    key(&mut b, Key::Tab, false);
    for _ in 0..12 {
        type_text(&mut b, "Una frase larga de las que no caben en una sola línea de la diapositiva\n");
    }
    let mut f = Fonts::default();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    let id = e.outline_shapes(1).1.unwrap();
    let t = e.draw_shape(1, id, &mut f).unwrap().1.text.unwrap();
    assert!(t.scale < 1. && t.height <= t.bbox[3] + 0.5, "{} {} {}", t.scale, t.height, t.bbox[3]);
}
