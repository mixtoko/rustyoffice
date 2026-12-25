use super::super::tests::Bench;
use super::dialog::Act;
use super::*;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn book(cells: &[(&str, &str)]) -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, cells);
    b
}
fn write(b: &mut Bench, cells: &[(&str, &str)]) {
    b.app.edit(|e, v| e.write(&mut v.workbook, v.idx, cells.iter().map(|(c, t)| (r(c).f0, r(c).c0, t.to_string())).collect()));
    b.paint();
}
fn go(b: &mut Bench, s: &str) {
    let v = b.app.sheet_view().unwrap();
    v.go_to_cell(r(s).f0, r(s).c0);
    v.choose(r(s));
}
fn run(b: &mut Bench, a: More) {
    b.app.make(order(a));
    b.paint();
}
fn shown(b: &mut Bench, a: &str) -> String {
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.workbook.sheets[v.idx], r(a).f0, r(a).c0)
}

#[test]
fn filled_by_example() {
    let mut b = book(&[("A1", "Juan García"), ("A2", "Ana María López"), ("A3", "Luis Gil"), ("B1", "García")]);
    go(&mut b, "B2");
    run(&mut b, More::FlashFill);
    // It does not guess: it goes to the one to type.
    assert_eq!(shown(&mut b, "B3"), "");
    assert_eq!(b.app.sheet_view().unwrap().selection().unwrap().1, (1, 1));
    write(&mut b, &[("B2", "López")]);
    go(&mut b, "B3");
    run(&mut b, More::FlashFill);
    assert_eq!(shown(&mut b, "B3"), "Gil");
    b.action(Action::Undo);
    assert_eq!((shown(&mut b, "B2"), shown(&mut b, "B3")), ("López".into(), "".into()));
}
#[test]
fn special_cells() {
    let mut b = book(&[("A1", "a"), ("B2", "=1+1"), ("C3", "5")]);
    go(&mut b, "A1");
    run(&mut b, More::Special);
    b.app.dialog_action(Act::Choose(1, 4));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(b.app.ranges(), [r("B2")]);
}
#[test]
fn steps_and_watch() {
    let mut b = book(&[("A1", "2"), ("B1", "=A1*3+1")]);
    go(&mut b, "A1");
    run(&mut b, More::Steps);
    assert!(b.app.dialog.is_none(), "it has no formula");
    go(&mut b, "B1");
    run(&mut b, More::Steps);
    assert!(b.app.dialog.is_some());
    b.app.dialog = None;
    let wide = b.app.content[2];
    run(&mut b, More::Watch(Look::Panel));
    assert!(b.app.content[2] < wide);
    run(&mut b, More::Watch(Look::Add));
    assert_eq!(b.app.watched(0), Some(((0, 0, 1), "7".into(), "=A1*3+1".into())));
    write(&mut b, &[("A1", "3")]);
    b.action(Action::Rows(1));
    b.paint();
    assert_eq!(b.app.watched(0).unwrap().0, (0, 1, 1));
    assert_eq!(b.app.watched(0).unwrap().1, "10");
    b.action(Action::Undo);
    b.paint();
    assert_eq!(b.app.watched(0).unwrap().0, (0, 0, 1));
    go(&mut b, "D9");
    run(&mut b, More::Watch(Look::GoTo(0)));
    assert_eq!(b.app.sheet_view().unwrap().selection().unwrap().1, (0, 1));
    run(&mut b, More::Watch(Look::Remove(0)));
    assert_eq!(b.app.watched(0), None);
    run(&mut b, More::Watch(Look::Panel));
    assert_eq!(b.app.content[2], wide);
}
