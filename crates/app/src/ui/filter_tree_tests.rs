use super::super::tests::*;
use super::*;

fn sheet(b: &Bench) -> &SheetView {
    let Some(View::Sheet(v)) = b.app.view() else { panic!("not a sheet") };
    v
}
fn seen(b: &Bench) -> Vec<u32> {
    let v = sheet(b);
    (0..8).filter(|f| v.workbook.sheets[0].height.size(*f) > 0.).collect()
}
fn dated() -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    for s in ["fecha", "2024-01-05", "2024-01-20", "2024-03-01", "2025-07-09", "nada"] {
        b.write(s);
        b.key(Key::Enter, false);
    }
    b.go_to("A3");
    b.app.key(Key::Char('l'), Mods { ctrl: true, shift: true, ..Default::default() }, None);
    b
}
fn lines(b: &Bench) -> Vec<String> {
    let mark = |x| match x {
        Some(true) => "+",
        Some(false) => "-",
        None => "~",
    };
    b.app.filter.as_ref().unwrap().lines().iter().map(|l| format!("{}{}{}", " ".repeat(l.depth as usize), mark(l.on), l.text)).collect()
}

#[test]
fn a_tree_of_dates() {
    let mut b = dated();
    b.action(Action::FilterMenu(0));
    assert_eq!(lines(&b)[1..], ["+2025", "+2024", "+nada"]);
    let year = DateGroup::of([2024, 0, 0, 0, 0, 0], 1);
    let january = DateGroup::of([2024, 1, 0, 0, 0, 0], 2);
    b.action(Action::FilterDates(DateOp::Fold(year)));
    b.action(Action::FilterDates(DateOp::Mark(january)));
    let v = lines(&b);
    assert_eq!((v.len(), &v[1][..], &v[2][..]), (6, "+2025", "~2024"));
    assert!(v[3].starts_with(" -") && v[4].starts_with(" +"), "{v:?}");
    b.action(Action::FilterDates(DateOp::Fold(january)));
    assert_eq!(lines(&b)[4..6], ["  -5", "  -20"]);
    b.action(Action::FilterAccept);
    assert_eq!(seen(&b), [0, 3, 4, 5, 6, 7]);
    assert_eq!(sheet(&b).rows_shown().unwrap(), "3 de 5 filas");
    // It opens as it was left, and a search opens what it finds.
    b.action(Action::FilterMenu(0));
    assert_eq!(lines(&b)[..4], ["-(Todos)", "+2025", "~2024", "+nada"]);
    for c in "20 ene".chars() {
        b.key(Key::Char(c), false);
    }
    assert_eq!(lines(&b).len(), 4);
    b.action(Action::FilterMark(None));
    b.key(Key::Enter, false);
    assert_eq!(seen(&b), [0, 2, 6, 7]);
}

#[test]
fn quick_filters() {
    let mut b = dated();
    b.action(Action::FilterMenu(0));
    b.action(Action::FilterDates(DateOp::Quick(true)));
    let v = b.app.filter.as_ref().unwrap().lines();
    assert_eq!((v.len(), v[0].text.as_str()), (32, "Hoy"));
    b.app.filter.as_mut().unwrap().from = 18;
    b.action(Action::FilterDates(DateOp::Pick(Dynamic::Month(1))));
    assert_eq!(seen(&b), [0, 1, 2, 6, 7]);
    // Choosing it again takes it away.
    b.action(Action::FilterMenu(0));
    assert_eq!(b.app.filter.as_ref().unwrap().now, Some(Dynamic::Month(1)));
    b.action(Action::FilterDates(DateOp::Quick(true)));
    b.app.filter.as_mut().unwrap().from = 18;
    b.action(Action::FilterDates(DateOp::Pick(Dynamic::Month(1))));
    assert_eq!(seen(&b).len(), 8);
    assert_eq!(sheet(&b).rows_shown(), None);
}
