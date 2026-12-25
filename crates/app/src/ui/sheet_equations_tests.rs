use super::super::sheet_text_tests::{click, drawing, key, middle, sheet, types, writes};
use super::super::tests::Bench;
use super::*;
use ::spreadsheet::Content;

fn accept(b: &mut Bench, s: &str) {
    assert!(b.app.equation.is_some(), "no panel");
    b.app.equation.as_mut().unwrap().field.all();
    types(b, s);
    b.app.key(Key::Enter, Mods::default(), None);
    b.paint();
}
fn boxes(b: &mut Bench) -> usize {
    view(b).sheet().unwrap().objects.len()
}
fn view(b: &mut Bench) -> &mut SheetView {
    b.app.sheet_view().unwrap()
}
fn asked(b: &mut Bench) -> String {
    let p = b.app.equation.as_ref().map(|p| p.field.text.clone()).unwrap_or_default();
    b.app.key(Key::Esc, Mods::default(), None);
    p
}

#[test]
fn a_new_one_in_a_box_of_its_own_and_changed() {
    crate::sheet_view::equations::paint_for_others();
    let mut b = sheet(&["Text"]);
    b.app.sheet_view().unwrap().selected = None;
    b.app.make(Action::Equation);
    accept(&mut b, "{a+b} over c");
    assert_eq!(boxes(&mut b), 2);
    let x = drawing(&mut b);
    // Itself, and its picture for who does not know it.
    let (own, other) = x.split_once("Fallback").unwrap();
    assert!(own.contains("Requires=\"a14\"") && own.contains("oMath") && own.contains("<m:f>"), "{x}");
    assert!(other.contains("blipFill") && !other.contains("oMath"), "{x}");
    // All of it is inside of its box.
    let [.., w, h] = view(&mut b).sheet().unwrap().item_box(Item::Object(1)).unwrap();
    assert!(w > 45. && h > 32., "{w} {h}");
    // It is chosen: the same button asks for it, and it is changed.
    b.app.make(Action::Equation);
    assert!(b.app.equation.as_ref().unwrap().field.text.contains("over"));
    accept(&mut b, "sqrt{x}");
    assert!(b.app.leave_shape_text());
    let x = drawing(&mut b);
    assert!(x.contains("<m:rad>") && !x.contains("<m:f>"), "{x}");
    // As many steps as things were done.
    b.app.make(Action::Undo);
    assert!(drawing(&mut b).contains("<m:f>"));
    b.app.make(Action::Undo);
    assert_eq!(boxes(&mut b), 1);
}
#[test]
fn among_words_and_with_a_double_click() {
    crate::sheet_view::equations::paint_for_others();
    let mut b = sheet(&["Area "]);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    assert!(writes(&b));
    key(&mut b, Key::End, false, false);
    b.app.make(Action::Equation);
    accept(&mut b, "x^2");
    types(&mut b, " end");
    b.paint();
    let v = view(&mut b);
    let all = &v.writing.as_ref().unwrap().plain();
    assert!(all.starts_with("Area x") && all.ends_with(" end"), "{all}");
    let place = (0..400).flat_map(|x| (0..200).map(move |y| (x as f32 * 3., y as f32 * 3.))).find(|p| v.equation_under(p.0, p.1).is_some()).expect("it is somewhere");
    click(&mut b, (place.0 + 1., place.1 + 1.), 2);
    assert_eq!(asked(&mut b).replace(['{', '}', ' '], ""), "x^2");
    assert!(b.app.leave_shape_text());
    let was = drawing(&mut b);
    assert!(was.contains("Area ") && was.contains("<m:sSup>") && was.contains(" end"), "{was}");
    // Its shape is outside the text too: the double click opens the panel at once.
    click(&mut b, (place.0 + 1., place.1 + 1.), 2);
    assert_eq!(asked(&mut b).replace(['{', '}', ' '], ""), "x^2");
    let _ = b.app.leave_shape_text();
    assert_eq!(drawing(&mut b), was);
}
#[test]
fn copied_to_another_sheet() {
    crate::sheet_view::equations::paint_for_others();
    let mut b = sheet(&["Text"]);
    b.app.sheet_view().unwrap().selected = None;
    b.app.make(Action::Equation);
    accept(&mut b, "{a} over {b}");
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    let mut memory = crate::clip::Memory(Some(crate::clip::Offer::new(s, b.app.take_extra())));
    let n = boxes(&mut b);
    b.app.paste_from(&mut memory);
    assert_eq!(boxes(&mut b), n + 1);
    assert_eq!(drawing(&mut b).matches("<m:f>").count(), 2);
    let v = view(&mut b);
    assert!(v.sheet().unwrap().objects.iter().skip(1).all(|o| matches!(&o.content, Content::Shape(s) if s.written.as_ref().is_some_and(|w| ooxml::math_run::inside_node(&w.body)))));
}
