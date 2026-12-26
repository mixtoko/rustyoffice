use super::super::data::DataAction;
use super::super::tests::Bench;
use super::*;

fn names(b: &Bench) -> Vec<String> {
    let d = b.app.dialog.as_ref().expect("the dialog");
    let Some(Control::List { options, .. }) = d.content().rows(d).remove(0).into_iter().next() else { panic!("no list") };
    options
}
/// Seen, chosen, undone and saved; of a pivot table, it follows it.
#[test]
fn recommended_charts() {
    let mut b = Bench::table();
    b.a("C1");
    for s in ["Uds", "100", "210", "50", "77"] {
        b.type_chars(s);
    }
    b.a("B2");
    b.action(Action::Data(DataAction::Advised));
    b.paint();
    assert_eq!(names(&b), ["Columnas y líneas, con dos ejes", "Columnas", "Columnas apiladas", "Barras"]);
    b.app.dialog_action(Act::Choose(CHART, 2));
    b.paint();
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    let chart = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().chart(0).map(|g| (g.groups[0].grouping, g.series().count(), g.pivot.is_some()));
    assert_eq!(chart(&mut b), Some((ooxml::chart::Grouping::Yes, 2, false)));
    b.key(Key::Char('z'), true);
    assert_eq!(chart(&mut b), None);
    b.key(Key::Char('y'), true);
    assert!(chart(&mut b).is_some());
    // Of a pivot table.
    b.a("A1");
    b.app.open_pivot();
    b.paint();
    b.key(Key::Char('3'), false);
    b.key(Key::Down, false);
    b.key(Key::Char('4'), false);
    b.action(Action::Data(DataAction::Accept));
    b.a("A2");
    b.action(Action::Data(DataAction::Advised));
    b.paint();
    assert_eq!(names(&b), ["Columnas", "Circular", "Barras", "Líneas"]);
    b.app.dialog_action(Act::Choose(CHART, 1));
    b.key(Key::Enter, false);
    assert_eq!(chart(&mut b).map(|x| x.2), Some(true));
    b.key(Key::Char('z'), true);
    assert_eq!(chart(&mut b), None);
    // Where there is nothing to plot, it is said.
    b.go_to("D9");
    b.action(Action::Data(DataAction::Advised));
    assert_eq!(b.app.dialog.as_ref().map(|d| d.content().title()), None);
}
/// A list that repeats its names: its sums come first, with their pivot table in another sheet.
#[test]
fn sums_of_a_list() {
    let mut b = Bench::table();
    for (c, title, n) in [(0, "Zona", 3), (1, "Mes", 4), (2, "Ventas", 0)] {
        b.app.sheet_view().unwrap().go_to_cell(0, c);
        b.type_chars(title);
        for i in 0..24 {
            b.type_chars(&if n > 0 { format!("{title} {}", i % n) } else { (i + 1).to_string() });
        }
    }
    b.app.sheet_view().unwrap().go_to_cell(1, 1);
    b.action(Action::Data(DataAction::Advised));
    b.paint();
    assert_eq!(names(&b)[..2], ["Suma de Ventas por Zona", "Suma de Ventas por Mes y Zona"]);
    b.app.dialog_action(Act::Choose(CHART, 1));
    b.paint();
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    b.paint();
    let v = b.app.sheet_view().unwrap();
    assert_eq!((v.idx, v.workbook.sheets.len(), v.selected), (1, 2, Some(0)));
    assert!(v.sheet().unwrap().chart(0).is_some_and(|g| g.pivot.is_some() && g.series().count() == 3));
    b.key(Key::Char('z'), true);
    assert_eq!(b.app.sheet_view().unwrap().workbook.sheets.len(), 1);
}
