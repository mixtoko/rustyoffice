use super::*;
use crate::ui::calc_more::{order, More};
use crate::ui::data::DataAction;
use crate::ui::tests::Bench;

#[test]
fn the_formula_bar_goes_and_comes_back_to_be_typed_in() {
    let mut b = Bench::table();
    b.paint();
    let top = b.app.content[1];
    b.app.make(order(More::FormulaBar));
    b.paint();
    assert_eq!(b.app.content[1], top - FORMULA_HEIGHT);
    assert!(!b.app.areas.iter().any(|z| z.1 == Action::TextField(FieldId::Formula)));
    // Typing in a cell does not need it; asking to type in it brings it.
    b.app.make(Action::Habit(crate::ui::habits::Habit::InputLine));
    b.paint();
    assert_eq!(b.app.content[1], top);
    assert!(b.app.areas.iter().any(|z| z.1 == Action::TextField(FieldId::Formula)));
    b.key(Key::Esc, false);
    b.paint();
    assert_eq!(b.app.content[1], top - FORMULA_HEIGHT);
    b.app.make(order(More::FormulaBar));
    b.paint();
    assert_eq!(b.app.content[1], top);
}

#[test]
fn the_usual_width_of_the_columns() {
    let mut b = Bench::table();
    let width = |b: &mut Bench, c: u32| b.app.sheet_view().unwrap().sheet().unwrap().width.size(c);
    let was = width(&mut b, 20);
    b.app.make(order(More::UsualWidth));
    b.paint();
    b.app.dialog.as_mut().unwrap().fields.insert(1, TextField::new("3"));
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    assert_eq!(width(&mut b, 20).round(), 113., "3 cm");
    b.app.make(Action::Undo);
    assert_eq!(width(&mut b, 20), was);
}

#[test]
fn what_the_workbook_has() {
    let mut b = Bench::table();
    b.app.make(order(More::Census));
    b.paint();
    assert!(b.app.dialog.is_some());
    b.key(Key::Esc, false);
    assert!(b.app.dialog.is_none());
}

#[test]
fn a_sheet_for_each_value_of_the_filter() {
    let mut b = Bench::table();
    b.a("A1");
    b.app.make(Action::Data(DataAction::FilterPages));
    assert!(b.app.dialog.is_none(), "there is no pivot table");
    let made = b.app.edit(|e, v| {
        let mut d = pivot::Definition::fresh(0, ::spreadsheet::Range::read("A1:B5").unwrap());
        d.filters = vec![0];
        d.values = vec![pivot::Data::new(1, pivot::Function::Sum)];
        e.create_pivot(&mut v.workbook, &d, ::spreadsheet::Target::NewSheet)
    });
    let (i, r) = made.unwrap();
    let v = b.app.sheet_view().unwrap();
    v.go_to_sheet(i);
    v.choose(::spreadsheet::Range { f1: r.f0, c1: r.c0, ..r });
    let sheets = b.app.sheet_view().unwrap().workbook.sheets.len();
    b.app.make(Action::Data(DataAction::FilterPages));
    b.paint();
    assert!(b.app.dialog.is_some());
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    let v = b.app.sheet_view().unwrap();
    assert!(v.workbook.sheets.len() > sheets && v.idx == i + 1);
    b.app.make(Action::Undo);
    assert_eq!(b.app.sheet_view().unwrap().workbook.sheets.len(), sheets);
}
