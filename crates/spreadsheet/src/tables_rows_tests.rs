use super::*;
use crate::edit::Axis2;
use crate::rules::{Definition, Format, NewRule, RuleSource};
use crate::validation::{Class, Validation};
use crate::Restyle;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn book(rows: &[&[&str]]) -> (Workbook, Editor) {
    let mut q = crate::blank::template("Hoja1");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let v = rows.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().filter(|x| !x.1.is_empty()).map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, v).unwrap();
    (l, e)
}
fn put(l: &mut Workbook, e: &mut Editor, a: &str, t: &str) {
    e.write(l, 0, vec![(r(a).f0, r(a).c0, t.into())]).unwrap();
}
fn shown(l: &Workbook, a: &str) -> String {
    let r = r(a);
    (r.f0..=r.f1).map(|f| (r.c0..=r.c1).map(|c| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("/")
}
fn formula(l: &Workbook, a: &str) -> String {
    l.sheets[0].formula(r(a).f0, r(a).c0).unwrap_or_default()
}
fn table(l: &mut Workbook, e: &mut Editor, a: &str) {
    e.create_table(l, 0, r(a), true, None).unwrap();
}
fn range(l: &Workbook) -> String {
    l.sheets[0].tables[0].range.a1()
}
/// `Uds`, and the double of it with a reference to the cell beside.
fn doubles() -> (Workbook, Editor) {
    let (mut l, mut e) = book(&[&["Uds", "Doble"], &["1", "=A2*2"], &["4", "=A3*2"]]);
    table(&mut l, &mut e, "A1:B3");
    (l, e)
}

/// The formula of the file went as it was to every new row: all of them read the first one.
#[test]
fn a_formula_with_references_to_cells_is_moved_to_each_new_row() {
    let (mut l, mut e) = doubles();
    let mut v = l.sheets[0].tables.clone();
    v[0].calculated[1] = Some("A2*2".into());
    e.unrecorded(|e| e.swap_tables(&mut l, 0, v));
    put(&mut l, &mut e, "A4", "10");
    assert_eq!((formula(&l, "B4"), shown(&l, "B4")), ("A4*2".into(), "20".into()));
    // Also when the last row has something else.
    put(&mut l, &mut e, "B4", "99");
    put(&mut l, &mut e, "A5", "7");
    assert_eq!(shown(&l, "A5:B5"), "7,14");
}

#[test]
fn a_new_row_goes_on_with_the_formulas_that_the_rows_share() {
    let (mut l, mut e) = doubles();
    put(&mut l, &mut e, "A4", "10");
    assert_eq!((range(&l).as_str(), shown(&l, "B4")), ("A1:B4", "20".into()));
    e.undo(&mut l, false);
    assert_eq!((range(&l).as_str(), shown(&l, "A4:B4")), ("A1:B3", ",".into()));
    e.undo(&mut l, true);
    assert_eq!((range(&l).as_str(), shown(&l, "B4")), ("A1:B4", "20".into()));
    // One that is only in the last row is of nobody else.
    let (mut l, mut e) = book(&[&["Uds", "Nota"], &["1", "5"], &["4", "=SUM(A2:A3)"]]);
    table(&mut l, &mut e, "A1:B3");
    put(&mut l, &mut e, "A4", "10");
    assert_eq!(formula(&l, "B4"), "");
}

#[test]
fn a_new_row_looks_like_the_last_one() {
    let (mut l, mut e) = doubles();
    e.style(&mut l, 0, r("B2:B3"), &|_, _| vec![Restyle::Format("0.00".into())]).unwrap();
    e.validate(&mut l, 0, r("A2:A3"), Some(Validation { class: Class::Own, f1: "A2>0".into(), ..Default::default() })).unwrap();
    let def = Definition { kind: "expression".into(), formulas: vec!["$A2>3".into()], ..Default::default() };
    e.conditional(&mut l, 0, vec![NewRule { ranges: vec![r("A2:B3")], source: RuleSource::New(def, Some(Format { bold: true, ..Default::default() })) }]).unwrap();
    let steps = e.done.len();
    put(&mut l, &mut e, "A4", "10");
    let h = &l.sheets[0];
    assert_eq!(shown(&l, "B4").len(), 5);
    assert_eq!((h.conditional[0].ranges.clone(), h.validations[0].ranges.clone()), (vec![r("A2:B4")], vec![r("A2:A4")]));
    assert_eq!(e.done.len(), steps + 1);
    e.undo(&mut l, false);
    assert_eq!((range(&l).as_str(), l.sheets[0].validations[0].ranges.clone(), shown(&l, "A4:B4")), ("A1:B3", vec![r("A2:A3")], ",".into()));
    e.undo(&mut l, true);
    assert_eq!((range(&l).as_str(), l.sheets[0].validations[0].ranges.clone(), shown(&l, "A4")), ("A1:B4", vec![r("A2:A4")], "10".into()));
}

#[test]
fn a_row_put_inside_a_table_has_its_formulas() {
    for (at, n, new) in [(2, 1, "3"), (1, 1, "2"), (2, 2, "4")] {
        let (mut l, mut e) = doubles();
        e.insert_formatted(&mut l, 0, Axis2::Rows, at, n).unwrap();
        assert_eq!(formula(&l, &format!("B{new}")), format!("A{new}*2"));
        put(&mut l, &mut e, &format!("A{new}"), "6");
        assert_eq!(shown(&l, &format!("B{new}")), "12");
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!(shown(&l, "A1:B4"), "Uds,Doble/1,2/4,8/,");
    }
    // Over the table or after it, nothing.
    let (mut l, mut e) = doubles();
    e.insert_formatted(&mut l, 0, Axis2::Rows, 3, 1).unwrap();
    assert_eq!(formula(&l, "B4"), "");
}

#[test]
fn a_formula_typed_in_an_empty_column_is_for_all_its_rows() {
    let (mut l, mut e) = book(&[&["Uds", "Doble"], &["1", ""], &["4", ""], &["5", ""]]);
    table(&mut l, &mut e, "A1:B4");
    put(&mut l, &mut e, "B3", "=A3*2");
    assert_eq!(shown(&l, "B2:B4"), "2/8/10");
    assert_eq!(l.sheets[0].tables[0].calculated[1].as_deref(), Some("A2*2"));
    // The first undo leaves what was typed.
    e.undo(&mut l, false);
    assert_eq!(shown(&l, "B2:B4"), "/8/");
    assert_eq!(l.sheets[0].tables[0].calculated[1], None);
    // With something else in the column, only that cell.
    put(&mut l, &mut e, "B2", "=A2*3");
    assert_eq!(shown(&l, "B2:B4"), "3/8/");
    // In a new column beside, too, and it is still so in the file.
    put(&mut l, &mut e, "C2", "=[@Uds]+1");
    assert_eq!((range(&l).as_str(), shown(&l, "C2:C4")), ("A1:C4", "2/5/6".into()));
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    assert_eq!((m.sheets[0].tables[0].calculated[2].as_deref(), shown(&m, "C2:C4")), (Some("Tabla1[[#This Row],[Uds]]+1"), "2/5/6".into()));
}

#[test]
fn one_more_row_from_the_last_cell() {
    let (mut l, mut e) = doubles();
    assert_eq!(e.next_table_row(&mut l, 0, (1, 1)), Ok(None));
    assert_eq!(e.next_table_row(&mut l, 0, (2, 1)), Ok(Some((3, 0))));
    assert_eq!((range(&l).as_str(), formula(&l, "B4")), ("A1:B4", "A4*2".into()));
    e.undo(&mut l, false);
    assert_eq!((range(&l).as_str(), formula(&l, "B4")), ("A1:B3", String::new()));
    e.undo(&mut l, true);
    assert_eq!((range(&l).as_str(), formula(&l, "B4")), ("A1:B4", "A4*2".into()));
    e.undo(&mut l, false);
    // Not over what is below.
    put(&mut l, &mut e, "A5", "nota");
    assert_eq!(e.next_table_row(&mut l, 0, (2, 1)), Ok(Some((3, 0))));
    assert_eq!(e.next_table_row(&mut l, 0, (3, 1)), Ok(None));
    assert_eq!(shown(&l, "A5"), "nota");
}
