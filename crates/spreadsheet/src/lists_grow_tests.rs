use super::*;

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
    let at = (r(a).f0, r(a).c0);
    e.write_in_list(l, 0, at, t, |e, l| e.write_typed(l, 0, at, t.into())).unwrap();
}
fn look(l: &mut Workbook, e: &mut Editor, a: &str, what: Restyle) {
    e.style(l, 0, r(a), &|_, _| vec![what.clone()]).unwrap();
}
fn formula(l: &Workbook, a: &str) -> String {
    l.sheets[0].formula(r(a).f0, r(a).c0).unwrap_or_default()
}
fn shown(l: &Workbook, a: &str) -> String {
    l.visible(&l.sheets[0], r(a).f0, r(a).c0)
}
fn style(l: &Workbook, a: &str) -> u16 {
    l.sheets[0].style(r(a).f0, r(a).c0)
}
/// Product, units, price, amount and amount with tax, in rows 2 to 4.
fn sales() -> (Workbook, Editor) {
    let (mut l, mut e) = book(&[&["Producto", "Uds", "Precio", "Importe", "Total"], &["a", "1", "10", "=B2*C2", "=D2*2"], &["b", "2", "10", "=B3*C3", "=D3*2"], &["c", "3", "10", "=B4*C4", "=D4*2"]]);
    look(&mut l, &mut e, "A2:A4", Restyle::Bold(true));
    look(&mut l, &mut e, "D2:D4", Restyle::Format("0.00".into()));
    (l, e)
}

/// The means of a class, under its marks, had a mark and a place that nobody asked for.
#[test]
fn what_sums_up_a_list_is_not_one_more_row() {
    let class = || book(&[&["Alumno", "Final", "Nota", "Puesto"], &["a", "9", "=IF(B2>=5,\"sí\",\"no\")", "=RANK(B2,B$2:B$5)"], &["b", "4", "=IF(B3>=5,\"sí\",\"no\")", "=RANK(B3,B$2:B$5)"], &["c", "7", "=IF(B4>=5,\"sí\",\"no\")", "=RANK(B4,B$2:B$5)"], &["d", "6", "=IF(B5>=5,\"sí\",\"no\")", "=RANK(B5,B$2:B$5)"]]);
    for (at, what) in [("B7", "=AVERAGE(B2:B5)"), ("B7", "6.5"), ("B6", "=SUM(B2:B5)")] {
        let (mut l, mut e) = class();
        put(&mut l, &mut e, at, what);
        let f = &at[1..];
        assert_eq!((shown(&l, &format!("C{f}")), shown(&l, &format!("D{f}"))), ("".into(), "".into()), "{at} {what}");
    }
    // A figure worked out where it is typed is still one of the list, and so is a balance.
    let (mut l, mut e) = class();
    put(&mut l, &mut e, "B6", "=3+5");
    assert_eq!(shown(&l, "C6"), "sí");
    let (mut l, mut e) = book(&[&["Mov", "Saldo", "Signo"], &["1", "1", "=B2>0"], &["2", "=B2+A3", "=B3>0"], &["3", "=B3+A4", "=B4>0"], &["4", "=B4+A5", "=B5>0"]]);
    put(&mut l, &mut e, "B6", "=B5+A6");
    assert_eq!(formula(&l, "C6"), "B6>0");
}

#[test]
fn a_new_row_goes_on_with_its_list_in_one_step() {
    let (mut l, mut e) = sales();
    put(&mut l, &mut e, "A5", "d");
    assert_eq!(style(&l, "A5"), style(&l, "A4"));
    put(&mut l, &mut e, "B5", "4");
    // It waits for the price.
    assert_eq!(formula(&l, "D5"), "");
    let before = e.version();
    put(&mut l, &mut e, "C5", "10");
    assert_eq!((formula(&l, "D5"), formula(&l, "E5")), ("B5*C5".into(), "D5*2".into()));
    assert_eq!((shown(&l, "D5"), shown(&l, "E5"), style(&l, "D5")), ("40,00".into(), "80".into(), style(&l, "D4")));
    e.undo(&mut l, false);
    assert_eq!((e.version(), shown(&l, "B5"), shown(&l, "C5"), shown(&l, "D5"), style(&l, "D5")), (before, "4".into(), "".into(), "".into(), 0));
    e.undo(&mut l, true);
    assert_eq!(shown(&l, "E5"), "80");
    // And what is saved is that.
    let b = e.bytes(&l).unwrap();
    let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!((formula(&l, "D5"), shown(&l, "D5")), ("B5*C5".into(), "40,00".into()));
}

#[test]
fn three_of_the_last_five_rows_have_to_agree() {
    // Two rows are not a list.
    let (mut l, mut e) = book(&[&["x"], &["1", "=A2*2"], &["2", "=A3*2"]]);
    put(&mut l, &mut e, "A4", "3");
    assert_eq!(formula(&l, "B4"), "");
    // Three in five are, though the last one has something else.
    let (mut l, mut e) = book(&[&["1", "=A1*2"], &["2", "=A2*2"], &["3", "7"], &["4", "=A4*2"], &["5", "8"]]);
    look(&mut l, &mut e, "A1:A3", Restyle::Italic(true));
    put(&mut l, &mut e, "A6", "6");
    assert_eq!((formula(&l, "B6"), style(&l, "A6")), ("A6*2".into(), style(&l, "A1")));
    // Not what was further up.
    let (mut l, mut e) = book(&[&["1", "=A1*2"], &["2", "=A2*2"], &["3", "=A3*2"], &["4"], &["5"], &["6"]]);
    put(&mut l, &mut e, "A7", "7");
    assert_eq!(formula(&l, "B7"), "");
}

/// A running balance, with money in or out in each row, and a sum that grows.
#[test]
fn what_the_rows_leave_empty_is_not_waited_for() {
    let (mut l, mut e) = book(&[&["", "", "100"], &["5", "", "=C1+A2-B2", "=SUM(A$2:A2)"], &["", "3", "=C2+A3-B3", "=SUM(A$2:A3)"], &["1", "", "=C3+A4-B4", "=SUM(A$2:A4)"]]);
    put(&mut l, &mut e, "B5", "4");
    assert_eq!((formula(&l, "C5"), shown(&l, "C5"), formula(&l, "D5")), ("C4+A5-B5".into(), "99".into(), "".into()));
    put(&mut l, &mut e, "A5", "10");
    assert_eq!((shown(&l, "C5"), formula(&l, "D5"), shown(&l, "D5")), ("109".into(), "SUM(A$2:A5)".into(), "16".into()));
}

#[test]
fn nothing_goes_over_what_there_is() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(4, 3, "mine".into())]).unwrap();
    look(&mut l, &mut e, "A5", Restyle::Italic(true));
    look(&mut l, &mut e, "E5", Restyle::Fill(Some(0xFF0000)));
    let was = style(&l, "A5");
    for (a, t) in [("A5", "d"), ("B5", "4"), ("C5", "10")] {
        put(&mut l, &mut e, a, t);
    }
    assert_eq!((style(&l, "A5"), shown(&l, "D5"), formula(&l, "E5")), (was, "mine".into(), "".into()));
    // Taken away on purpose, it does not come back when a value is corrected.
    let (mut l, mut e) = sales();
    e.delete(&mut l, 0, r("D4:E4")).unwrap();
    put(&mut l, &mut e, "B4", "9");
    assert_eq!(formula(&l, "D4"), "");
    // A column already formatted as the list is part of it.
    let (mut l, mut e) = sales();
    look(&mut l, &mut e, "D5:D9", Restyle::Format("0.00".into()));
    put(&mut l, &mut e, "B5", "4");
    put(&mut l, &mut e, "C5", "10");
    assert_eq!((shown(&l, "D5"), shown(&l, "E5")), ("40,00".into(), "80".into()));
}

#[test]
fn what_is_typed_is_read_with_the_format_of_the_list() {
    let (mut l, mut e) = book(&[&["'01", "5%", "10", "1/2/2024"], &["'02", "6%", "20", "2/2/2024"], &["'03", "7%", "30", "3/2/2024"]]);
    look(&mut l, &mut e, "A1:A3", Restyle::Format("@".into()));
    look(&mut l, &mut e, "C1:C3", Restyle::Format("0.00".into()));
    for (a, t, x) in [("A4", "04", "04"), ("B4", "8", "8%"), ("C4", "40", "40,00"), ("D4", "4/2/24", "04/02/2024")] {
        put(&mut l, &mut e, a, t);
        assert_eq!(shown(&l, a), x, "{a}");
    }
    // A percentage among plain numbers is still one.
    put(&mut l, &mut e, "C5", "50%");
    assert_eq!(shown(&l, "C5"), "50%");
}

#[test]
fn not_in_tables_nor_protected_sheets() {
    let (mut l, mut e) = sales();
    e.create_table(&mut l, 0, r("A1:E4"), true, None).unwrap();
    let mut other = sales();
    other.1.create_table(&mut other.0, 0, r("A1:E4"), true, None).unwrap();
    // As if this did not exist: the table grows by itself.
    put(&mut l, &mut e, "B5", "4");
    other.1.write(&mut other.0, 0, vec![(4, 1, "4".into())]).unwrap();
    assert_eq!((l.sheets[0].tables[0].range, formula(&l, "D5")), (other.0.sheets[0].tables[0].range, formula(&other.0, "D5")));
    let (mut l, mut e) = sales();
    look(&mut l, &mut e, "A5:C5", Restyle::Locked(false));
    e.delete(&mut l, 0, r("A5:C5")).unwrap();
    std::sync::Arc::make_mut(&mut l.sheets[0]).protected = true;
    put(&mut l, &mut e, "B5", "4");
    put(&mut l, &mut e, "C5", "4");
    assert_eq!((shown(&l, "C5"), formula(&l, "D5")), ("4".into(), "".into()));
}

#[test]
fn a_total_below_counts_the_new_number() {
    let rows: &[&[&str]] = &[&["1", "1"], &["2", "2"], &["3", "3"], &[], &["=SUM(A1:A3)", "=SUM(B1:B$3)"]];
    let (mut l, mut e) = book(rows);
    put(&mut l, &mut e, "A4", "4");
    put(&mut l, &mut e, "B4", "4");
    assert_eq!((formula(&l, "A5"), shown(&l, "A5"), formula(&l, "B5")), ("SUM(A1:A4)".into(), "10".into(), "SUM(B1:B$3)".into()));
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert_eq!((formula(&l, "A5"), shown(&l, "A4")), ("SUM(A1:A3)".into(), "".into()));
    // A text is not one of its numbers.
    put(&mut l, &mut e, "A4", "x");
    assert_eq!(formula(&l, "A5"), "SUM(A1:A3)");
}
/// The total of units and that of amounts are of the same rows.
#[test]
fn the_totals_side_by_side_count_the_same_rows() {
    let rows: &[&[&str]] = &[&["1", "2", "=A1*B1"], &["2", "2", "=A2*B2"], &["3", "2", "=A3*B3"], &[], &["=SUM(A1:A3)", "", "=SUM(C1:C3)"]];
    let (mut l, mut e) = book(rows);
    put(&mut l, &mut e, "A4", "4");
    // Its amount is not known yet.
    assert_eq!((shown(&l, "A5"), formula(&l, "C5")), ("10".into(), "SUM(C1:C3)".into()));
    put(&mut l, &mut e, "B4", "2");
    assert_eq!((shown(&l, "C4"), formula(&l, "C5"), shown(&l, "C5")), ("8".into(), "SUM(C1:C4)".into(), "20".into()));
    e.undo(&mut l, false).unwrap();
    assert_eq!((shown(&l, "C4"), formula(&l, "C5"), shown(&l, "C5")), ("".into(), "SUM(C1:C3)".into(), "12".into()));
}
/// The mean beside a sum stayed with the rows that there were.
#[test]
fn a_mean_counts_the_same_rows_as_the_sum() {
    let rows: &[&[&str]] = &[&["1", "1", "1", "1", "1", "1"], &["2", "2", "2", "2", "2", "2"], &["3", "3", "3", "3", "3", "3"], &["=SUM(A1:A3)", "=AVERAGE(B1:B3)", "=COUNT(C1:C3)", "=MAX(D1:D3)", "=MIN(E1:E3)", "=PRODUCT(F1:F3)"]];
    let mut rows = rows.to_vec();
    rows.insert(3, &[]);
    let (mut l, mut e) = book(&rows);
    for (c, t) in ["A4", "B4", "C4", "D4", "E4", "F4"].iter().zip(["6", "6", "6", "6", "0", "6"]) {
        put(&mut l, &mut e, c, t);
    }
    assert_eq!(["A5", "B5", "C5", "D5", "E5", "F5"].map(|a| shown(&l, a)), ["12", "3", "4", "6", "0", "6"]);
    assert_eq!((formula(&l, "B5"), formula(&l, "F5")), ("AVERAGE(B1:B4)".into(), "PRODUCT(F1:F3)".into()));
}
/// The subtotal of a chapter left out the line put at its end, that the grand total had.
#[test]
fn a_subtotal_counts_the_new_row_too() {
    let rows: &[&[&str]] = &[&["a", "1", "1"], &["b", "2", "2"], &["c", "3", "3"], &[], &["=SUBTOTAL(3,A1:A3)", "=SUBTOTAL(9,B1:B3)", "=SUBTOTAL(101,C1:C3)"]];
    let (mut l, mut e) = book(rows);
    for (a, t) in [("A4", "d"), ("B4", "4"), ("C4", "6")] {
        put(&mut l, &mut e, a, t);
    }
    assert_eq!(["A5", "B5", "C5"].map(|a| shown(&l, a)), ["4", "10", "3"]);
    assert_eq!(formula(&l, "C5"), "SUBTOTAL(101,C1:C4)");
}
