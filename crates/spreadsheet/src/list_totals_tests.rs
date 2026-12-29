use crate::edit::{Axis2, Editor};
use crate::sort_options::SortOptions;
use crate::subtotals::Subtotals;
use crate::{Range, Workbook};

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
fn seen(l: &Workbook, a: &str) -> Vec<String> {
    let r = r(a);
    (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[0], f, c)).collect()
}
fn formula(l: &Workbook, a: &str) -> String {
    l.sheets[0].formula(r(a).f0, r(a).c0).unwrap_or_default()
}
const LIST: &[&[&str]] = &[&["K", "V"], &["a", "1"], &["b", "2"], &["b", "2"], &["c", "3"], &["Total", "=SUM(B2:B5)"], &["Tax", "=B6*0.5"], &["All", "=B6+B7"]];

/// From largest to smallest, the total went first and summed what is not there.
#[test]
fn a_total_below_is_not_sorted_with_its_rows() {
    let (mut l, mut e) = book(LIST);
    e.sort(&mut l, 0, r("A2:B8"), 1, true).unwrap();
    assert_eq!(seen(&l, "A2:B8"), ["c", "3", "b", "2", "b", "2", "a", "1", "Total", "8", "Tax", "4", "All", "12"]);
    // The last one sums the total and the tax; and the total of a second list is not of the first one.
    let (mut l, mut e) = book(&[&["a", "1"], &["b", "2"], &["Total", "=SUM(B1:B2)"], &["Tax", "=B3*0.5"], &["All", "=SUM(B3:B4)"]]);
    e.sort(&mut l, 0, r("A1:B5"), 1, true).unwrap();
    assert_eq!(seen(&l, "A1:B5"), ["b", "2", "a", "1", "Total", "3", "Tax", "1.5", "All", "4.5"].map(|s| s.replace('.', if seen(&l, "B5")[0].contains(',') { "," } else { "." })));
    let (mut l, mut e) = book(&[&["a", "1"], &["b", "2"], &["Total", "=SUM(B1:B2)"], &["c", "5"], &["d", "6"], &["Total", "=SUM(B4:B5)"]]);
    assert!(e.sort(&mut l, 0, r("A1:B6"), 1, true).is_err());
    // By name it stays too, with the sum and the mean one below the other, after an empty row.
    let (mut l, mut e) = book(&[&["Zoe", "1"], &["Vic", "2"], &["Ann", "3"], &[], &["Total", "=SUM(B1:B3)"], &["Mean", "=AVERAGE(B1:B3)"]]);
    e.sort(&mut l, 0, r("A1:B6"), 0, false).unwrap();
    assert_eq!(seen(&l, "A1:B6"), ["Ann", "3", "Vic", "2", "Zoe", "1", "", "", "Total", "6", "Mean", "2"]);
    e.shuffle_rows(&mut l, 0, r("A1:B6"), false, 7).unwrap();
    assert_eq!(seen(&l, "A4:B6"), ["", "", "Total", "6", "Mean", "2"]);
    // What each row works out with those above is not a total.
    let (mut l, mut e) = book(&[&["1", "=SUM(A$1:A1)"], &["3", "=SUM(A$1:A2)"], &["2", "=SUM(A$1:A3)"], &["4", "=SUM(A$1:A4)"]]);
    e.sort(&mut l, 0, r("A1:B4"), 0, true).unwrap();
    assert_eq!(seen(&l, "A1:A4"), ["4", "3", "2", "1"]);
}

/// The totals of each group summed rows of others.
#[test]
fn a_list_with_totals_among_its_rows_is_not_sorted() {
    let (mut l, mut e) = book(&[&["K", "V"], &["a", "1"], &["a", "2"], &["b", "5"], &["b", "4"], &["c", "7"]]);
    let s = Subtotals { range: r("A1:B6"), by: 0, function: 9, columns: vec![1], sort: false, breaks: false, more: vec![] };
    let all = e.subtotals(&mut l, 0, &s).unwrap();
    let was = seen(&l, "A1:B11");
    let rows = Range { f0: 1, ..all };
    assert!(e.sort(&mut l, 0, rows, 1, true).is_err());
    assert!(e.shuffle_rows(&mut l, 0, rows, false, 1).is_err());
    assert!(e.remove_duplicates(&mut l, 0, all, &[1], true).is_err());
    assert_eq!(seen(&l, "A1:B11"), was);
    // Those of a group can be.
    e.sort(&mut l, 0, r("A2:B3"), 1, true).unwrap();
    assert_eq!(seen(&l, "B2:B4"), ["2", "1", "3"]);
}

#[test]
fn a_total_sums_what_is_left_without_duplicates() {
    let mut rows = LIST.to_vec();
    // The year above would be one more of the rows.
    rows[0] = &["K", "2026"];
    let (mut l, mut e) = book(&rows);
    assert_eq!(e.remove_duplicates(&mut l, 0, r("A1:B8"), &[0, 1], true).unwrap(), 1);
    assert_eq!(seen(&l, "A2:B8"), ["a", "1", "b", "2", "c", "3", "Total", "6", "Tax", "3", "All", "9", "", ""]);
    assert_eq!((formula(&l, "B5"), formula(&l, "B7")), ("SUM(B2:B4)".into(), "B5+B6".into()));
    e.undo(&mut l, false).unwrap();
    assert_eq!((seen(&l, "A6:B6"), formula(&l, "B6")), (vec!["Total".to_string(), "8".into()], "SUM(B2:B5)".into()));
}

/// Folded, the group left out the row put in it, that was of none.
#[test]
fn a_row_put_in_a_group_is_of_it() {
    let (mut l, mut e) = book(LIST);
    e.group(&mut l, 0, true, 1, 4, true).unwrap();
    e.insert_formatted(&mut l, 0, Axis2::Rows, 2, 2).unwrap();
    let levels = |l: &Workbook| (0..8).map(|f| l.sheets[0].outline.rows.level(f)).collect::<Vec<_>>();
    assert_eq!(levels(&l), [0, 1, 1, 1, 1, 1, 1, 0]);
    let b = e.bytes(&l).unwrap();
    assert_eq!(levels(&Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()), levels(&l));
    e.undo(&mut l, false).unwrap();
    assert_eq!(levels(&l), [0, 1, 1, 1, 1, 0, 0, 0]);
    // Below the last one it is outside.
    e.insert_formatted(&mut l, 0, Axis2::Rows, 5, 1).unwrap();
    assert_eq!(levels(&l), [0, 1, 1, 1, 1, 0, 0, 0]);
}

/// From left to right, the column with the totals of each row stays at the end.
#[test]
fn a_total_after_the_columns_is_not_sorted_with_them() {
    let columns = || SortOptions { columns: true, ..Default::default() };
    let rows: &[&[&str]] = &[&["K", "a", "b", "c", "Total", "Tax"], &["x", "1", "3", "2", "=SUM(B2:D2)", "=E2*0.5"], &["y", "4", "5", "6", "=SUM(B3:D3)", "=E3*2"]];
    let (mut l, mut e) = book(rows);
    e.sort_with(&mut l, 0, r("A1:F3"), &[(1, true)], true, columns()).unwrap();
    assert_eq!(seen(&l, "A1:F3"), ["K", "b", "c", "a", "Total", "Tax", "x", "3", "2", "1", "6", "3", "y", "5", "6", "4", "15", "30"]);
    assert_eq!(formula(&l, "E2"), "SUM(B2:D2)");
    // With totals of each half, not.
    let (mut l, mut e) = book(&[&["1", "3", "=SUM(A1:B1)", "2", "9", "=SUM(D1:E1)"]]);
    assert!(e.sort_with(&mut l, 0, r("A1:F1"), &[(0, true)], false, columns()).is_err());
    assert_eq!(seen(&l, "A1:F1"), ["1", "3", "4", "2", "9", "11"]);
    // What sums the rows above goes with its column.
    let (mut l, mut e) = book(&[&["1", "3", "2"], &["4", "5", "6"], &["=SUM(A1:A2)", "=SUM(B1:B2)", "=SUM(C1:C2)"]]);
    e.sort_with(&mut l, 0, r("A1:C3"), &[(0, true)], false, columns()).unwrap();
    assert_eq!(seen(&l, "A1:C3"), ["3", "2", "1", "5", "6", "4", "8", "8", "5"]);
}
