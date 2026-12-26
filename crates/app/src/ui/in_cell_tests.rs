//! Checkboxes in the cells, and backgrounds of more than one colour, through the keys, the mouse and the dialog.
use super::calc_more::{order, More};
use super::dialog::{Act, Open};
use super::tests::Bench;
use super::*;
use ::spreadsheet::styles::Fancy;
use ::spreadsheet::Range;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn view(b: &mut Bench) -> &mut SheetView {
    b.app.sheet_view().unwrap()
}
fn book(cells: &[(&str, &str)]) -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells.iter().map(|(c, t)| (r(c).f0, r(c).c0, t.to_string())).collect()));
    b.paint();
    b
}
fn boxes(b: &mut Bench, a: &str) -> String {
    let (v, r) = (view(b), r(a));
    (r.f0..=r.f1).map(|f| v.workbook.checkbox(0, f, r.c0).map_or('.', |on| if on { 'x' } else { 'o' })).collect()
}
fn key(b: &mut Bench, k: Key, text: Option<&str>) {
    b.app.key(k, Mods::default(), text);
    b.wait();
    b.paint();
}
fn put(b: &mut Bench, a: &str, m: More) {
    view(b).choose(r(a));
    b.action(order(m));
    b.wait();
    b.paint();
}

#[test]
fn space_a_click_and_delete() {
    let mut b = book(&[("B1", "tarea"), ("A4", "nota")]);
    put(&mut b, "A1:A3", More::Checkboxes(true));
    assert_eq!(boxes(&mut b, "A1:A4"), "ooo.");
    key(&mut b, Key::Char(' '), Some(" "));
    assert_eq!(boxes(&mut b, "A1:A4"), "xxx.");
    // The box itself, not the rest of the cell.
    let c = view(&mut b).bbox(r("A2"));
    let middle = c[0] + c[2] / 2.;
    let hit = (0..c[3] as u32).map(|y| c[1] + y as f32).find(|y| view(&mut b).checkbox_at(middle, *y).is_some()).unwrap() + 4.;
    assert!(view(&mut b).checkbox_at(c[0] + 2., hit).is_none());
    b.app.move_to(middle, hit);
    b.app.press(middle, hit, Mods::default(), 1);
    b.app.release(middle, hit);
    b.wait();
    assert_eq!((boxes(&mut b, "A1:A4"), view(&mut b).selections()), ("xox.".into(), vec![r("A2")]));
    // Delete: the ticks, and then the boxes.
    view(&mut b).choose(r("A1:A3"));
    key(&mut b, Key::Delete, None);
    assert_eq!(boxes(&mut b, "A1:A4"), "ooo.");
    key(&mut b, Key::Delete, None);
    assert_eq!(boxes(&mut b, "A1:A4"), "....");
    b.key(Key::Char('z'), true);
    assert_eq!(boxes(&mut b, "A1:A4"), "ooo.");
    put(&mut b, "A1:A3", More::Checkboxes(false));
    assert_eq!(boxes(&mut b, "A1:A4"), "....");
    // Where there is none, a space is written.
    view(&mut b).choose(r("B1"));
    key(&mut b, Key::Char(' '), Some(" "));
    key(&mut b, Key::Enter, None);
    let v = view(&mut b);
    assert_eq!(v.workbook.visible(&v.workbook.sheets[0], 0, 1), " ");
}

#[test]
fn a_locked_box_stays() {
    let mut b = book(&[]);
    put(&mut b, "A1", More::Checkboxes(true));
    b.app.edit(|e, v| e.protect_sheet(&mut v.workbook, 0, "", Default::default()));
    key(&mut b, Key::Char(' '), Some(" "));
    assert_eq!(boxes(&mut b, "A1"), "o");
}

#[test]
fn a_pattern_and_a_gradient() {
    let mut b = book(&[("A1", "1"), ("A2", "2")]);
    let fancy = |b: &mut Bench| {
        let v = view(b);
        let h = v.sheet().unwrap();
        v.workbook.styles.style(h.style(0, 0)).fancy.as_deref().cloned()
    };
    let choose = |b: &mut Bench, a: Vec<Act>| {
        view(b).choose(r("A1:A2"));
        b.action(Action::Dialog(Act::Open(Open::Format)));
        for x in std::iter::once(Act::Choose(0, 4)).chain(a) {
            b.app.dialog_action(x);
            b.paint();
        }
        b.app.dialog_action(Act::Accept);
        b.wait();
        b.paint();
    };
    choose(&mut b, vec![Act::Choose(61, 1), Act::Choose(62, 14), Act::Color(63, Some(0xFF0000)), Act::Color(64, Some(0xFFFF00))]);
    assert_eq!(fancy(&mut b), Some(Fancy::Pattern { kind: "lightUp", front: 0xFF0000, back: 0xFFFF00 }));
    // The other kind begins with its colours.
    choose(&mut b, vec![Act::Choose(61, 2), Act::Choose(65, 6)]);
    assert_eq!(fancy(&mut b), Some(Fancy::Gradient { degrees: 0., from: Some([0.5; 4]), stops: vec![(0., 0xFFFF00), (1., 0xFF0000)] }));
    choose(&mut b, vec![Act::Choose(65, 0), Act::Color(63, Some(0xFFFFFF))]);
    assert_eq!(fancy(&mut b), Some(Fancy::Gradient { degrees: 90., from: None, stops: vec![(0., 0xFFFFFF), (1., 0xFF0000)] }));
    choose(&mut b, vec![Act::Choose(61, 0), Act::Color(60, None)]);
    let v = view(&mut b);
    let s = v.workbook.styles.style(v.sheet().unwrap().style(1, 0));
    assert!(s.fancy.is_none() && s.fill.is_none());
}
