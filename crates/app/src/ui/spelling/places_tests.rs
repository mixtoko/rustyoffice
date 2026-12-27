//! A word that is changed is the one that was seen, wherever it is: in its cell and in its group.
use super::*;
use crate::ui::tests::Bench;

fn bench() -> Bench {
    let mut b = Bench::new();
    b.app.spell.rev.lock().unwrap().with_dictionary("es-ES", crate::word_view::spelling::tests::dictionary());
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.paint();
    b
}
fn wait_sugg(b: &mut Bench) {
    while b.app.spell.word.as_ref().is_some_and(|p| p.sugg.is_none()) {
        b.wait_event();
    }
}
fn change(b: &mut Bench, was: &str, fresh: &str) {
    wait_sugg(b);
    let p = b.app.spell.word.as_ref().unwrap();
    assert_eq!(p.word, was);
    let i = p.sugg.as_ref().unwrap().iter().position(|x| x == fresh).expect("suggestion");
    b.paint();
    b.app.make(Action::Spell(Oo::Change(i as u8)));
    b.app.menu = None;
    b.paint();
}
/// The middle of a wrong word on the screen.
fn seen_at(b: &mut Bench, word: &str) -> (f32, f32) {
    let (v, fonts) = b.app.slides_and_fonts().unwrap();
    let page = v.edited_page(fonts).unwrap();
    let e = v.misspellings.from_page(v.current, &page).unwrap().iter().find(|e| e.word == word).cloned().unwrap();
    let (q, x0, x1) = misspelling_spans(&page, &e)[0];
    v.to_screen(None, ((x0 + x1) / 2., page.texts[q].y + page.texts[q].h / 2.))
}
fn put(b: &mut Bench, id: u32, body: u32, s: &str) {
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    e.write(0, id, body, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
}
/// What the slide says, whatever holds it.
fn said(b: &mut Bench) -> String {
    let (v, fonts) = b.app.slides_and_fonts().unwrap();
    v.page(0, fonts).unwrap().text().split_whitespace().collect::<Vec<_>>().join(" ")
}
fn undone(b: &mut Bench) {
    b.app.make(Action::Undo);
    b.paint();
}

#[test]
fn a_word_of_a_table_is_changed_in_its_cell() {
    let mut b = bench();
    let id = b.app.slides().unwrap().editor.as_mut().unwrap().insert_table(0, 2, 2).unwrap();
    b.paint();
    let bodies: Vec<u32> = b.app.slides().unwrap().shape(id).unwrap().cells.iter().map(|c| c.text.body).collect();
    for (body, s) in bodies.iter().zip(["uno", "dos", "hola casaa", "camion"]) {
        put(&mut b, id, *body, s);
    }
    b.paint();
    let cells = |b: &mut Bench| -> Vec<String> {
        let e = b.app.slides().unwrap().editor.as_mut().unwrap();
        bodies.iter().map(|c| e.logical(0, *c, 0)).collect()
    };
    b.key(Key::F7, false);
    change(&mut b, "casaa", "casa");
    assert_eq!(cells(&mut b), ["uno", "dos", "hola casa", "camion"]);
    let t = b.app.slides().unwrap().text.clone().unwrap();
    assert_eq!(t.body, bodies[3], "the next one is chosen in its cell");
    change(&mut b, "camion", "camión");
    assert_eq!(cells(&mut b), ["uno", "dos", "hola casa", "camión"]);
    b.app.spell.panel = None;
    undone(&mut b);
    undone(&mut b);
    assert_eq!(cells(&mut b), ["uno", "dos", "hola casaa", "camion"]);
    // With the right button.
    let p = seen_at(&mut b, "camion");
    b.app.right_click(p.0, p.1);
    change(&mut b, "camion", "camión");
    assert_eq!(cells(&mut b), ["uno", "dos", "hola casaa", "camión"]);
    // A synonym goes by the same way.
    let v = b.app.slides().unwrap();
    v.write_cell(id, bodies[2], BodyPos { p: 0, i: 2 });
    let word = Misspelling { a: (0, 0), b: (0, 0), word: "hola".into(), lang: String::new(), repeated: false };
    let place = Place::Slide { i: 0, misspelling: word, pos: Some((id, bodies[2], BodyPos::default(), BodyPos { p: 0, i: 4 })) };
    b.app.change_slide_word(&place, "hola", "buenas").unwrap();
    assert_eq!(cells(&mut b), ["uno", "dos", "buenas casaa", "camión"]);
    // And what is corrected while it is typed.
    b.app.slides().unwrap().write_cell(id, bodies[1], BodyPos { p: 0, i: 3 });
    b.app.spell.autocorrect = true;
    b.type_text(" ... ");
    assert_eq!(cells(&mut b)[1], "Dos … ");
}

#[test]
fn a_word_in_a_group_is_changed_there() {
    let mut b = bench();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    let ids: Vec<u32> = (0..4).map(|k| e.insert_shape(0, 0, [60. + 170. * k as f32, 330., 150., 60.]).unwrap()).collect();
    for (id, s) in ids.iter().zip(["uno casaa", "dos camion", "mundo casaa", "hola"]) {
        e.write(0, *id, 0, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
    }
    // The second and the third in a group, and that one with the first in another.
    let at = |x: f32, w: f32| [x, 330., w, 60.];
    let inner = e.group_shapes(0, &[(ids[1], at(230., 150.)), (ids[2], at(400., 150.))]).unwrap();
    e.group_shapes(0, &[(ids[0], at(60., 150.)), (inner, at(230., 320.))]).unwrap();
    b.paint();
    b.key(Key::F7, false);
    change(&mut b, "casaa", "casa");
    assert_eq!(said(&mut b), "uno casa dos camion mundo casaa hola");
    assert_eq!(b.app.slides().unwrap().text.as_ref().unwrap().shape, ids[1]);
    change(&mut b, "camion", "camión");
    change(&mut b, "casaa", "casa");
    assert_eq!(said(&mut b), "uno casa dos camión mundo casa hola");
    b.app.spell.panel = None;
    for _ in 0..2 {
        undone(&mut b);
    }
    assert_eq!(said(&mut b), "uno casa dos camion mundo casaa hola");
    // Out of the groups, and with the right button.
    let v = b.app.slides().unwrap();
    v.leave_text();
    v.sel.clear();
    v.editor.as_mut().unwrap().leave_groups();
    b.paint();
    let p = seen_at(&mut b, "camion");
    b.app.right_click(p.0, p.1);
    change(&mut b, "camion", "camión");
    assert_eq!(said(&mut b), "uno casa dos camión mundo casaa hola");
}
/// In a turned shape the red line goes along the word, and the word is found where it is seen.
#[test]
fn a_word_of_a_turned_shape_is_where_it_is_seen() {
    let mut b = bench();
    let e = b.app.slides().unwrap().editor.as_mut().unwrap();
    let id = e.insert_shape(0, 0, [100., 200., 400., 100.]).unwrap();
    e.rotate_shapes(0, &[(id, [100., 200., 400., 100.], 90.)]).unwrap();
    b.paint();
    let body = b.app.slides().unwrap().shape(id).unwrap().text.as_ref().unwrap().body;
    put(&mut b, id, body, "hola casaa");
    b.paint();
    let (v, fonts) = b.app.slides_and_fonts().unwrap();
    let page = v.edited_page(fonts).unwrap();
    let v = b.app.slides().unwrap();
    let e = v.misspellings.from_page(0, &page).unwrap()[0].clone();
    let (q, x0, x1) = misspelling_spans(&page, &e)[0];
    let t = &page.texts[q];
    // The middle of the box of the shape is at 300, 250, and the word goes down from it.
    let [x, y, w, h] = t.part(x0 - t.x, x1 - t.x);
    let (cx, cy) = (x + w / 2., y + h / 2.);
    assert!((cx - 300.).abs() < 40. && cy > 250., "{cx} {cy}");
    let (sx, sy) = v.to_screen(None, (cx, cy));
    let (v, fonts) = b.app.slides_and_fonts().unwrap();
    assert_eq!(v.misspelling_at(sx, sy, fonts).map(|e| e.word), Some("casaa".to_string()));
    let lines = v.underline(&page, 1.);
    for c in lines.iter().flat_map(|l| &l.1) {
        if let Command::Polygon { points: p, .. } = c {
            let of = |f: fn(&(f32, f32)) -> f32| p.iter().map(|p| f(p)).fold((f32::MAX, f32::MIN), |r, v| (r.0.min(v), r.1.max(v)));
            let (x, y) = (of(|p| p.0), of(|p| p.1));
            assert!(y.1 - y.0 > (x.1 - x.0) * 3., "it goes across: {x:?} {y:?}");
        }
    }
    assert!(!lines.is_empty());
}
