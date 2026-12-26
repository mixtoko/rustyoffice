use super::*;
use crate::cell_ref;
use crate::pivot::tests::workbook;

fn column(l: &Workbook, c: u32) -> Vec<String> {
    (0..l.sheets[0].used.0).map(|f| l.visible(&l.sheets[0], f, c)).collect()
}
fn sums(range: &str, by: u32) -> Subtotals {
    Subtotals { range: Range::read(range).unwrap(), by, function: 9, columns: vec![2], sort: true, breaks: false, more: vec![] }
}

#[test]
fn sorted_first_only_when_needed() {
    let (mut l, mut e) = workbook(&["Zona;Tipo;Ventas", "Sur;a;1", "Norte;b;2", "sur;b;4"]);
    let r = e.subtotals(&mut l, 0, &sums("A1:C4", 0)).unwrap();
    assert_eq!(r.a1(), "A1:C7");
    assert_eq!(column(&l, 0), ["Zona", "Norte", "Total Norte", "Sur", "sur", "Total Sur", "Total general"]);
    e.undo(&mut l, false).unwrap();
    assert_eq!(column(&l, 0), ["Zona", "Sur", "Norte", "sur"], "one step");
    // Each value already together: the order stays.
    let (mut l, mut e) = workbook(&["Mes;Tipo;Ventas", "marzo;a;1", "abril;b;2", "abril;b;4"]);
    e.subtotals(&mut l, 0, &sums("A1:C4", 0)).unwrap();
    assert_eq!(column(&l, 0), ["Mes", "marzo", "Total marzo", "abril", "abril", "Total abril", "Total general"]);
}

#[test]
fn replaced_and_taken_out() {
    let (mut l, mut e) = workbook(&["Zona;Tipo;Ventas", "Norte;a;1", "Norte;b;2", "Sur;a;4", "Sur;b;8"]);
    let r = e.subtotals(&mut l, 0, &sums("A1:C5", 0)).unwrap();
    e.outline_level(&mut l, 0, true, 2).unwrap();
    // Grouped by another column: the ones there were go away, and what was folded is seen.
    let r = e.subtotals(&mut l, 0, &Subtotals { range: r, function: 1, ..sums("A1:A1", 1) }).unwrap();
    assert_eq!(column(&l, 1), ["Tipo", "a", "a", "Promedio a", "b", "b", "Promedio b", "Total general (Promedio)"]);
    assert_eq!(column(&l, 2), ["Ventas", "1", "4", "2,5", "2", "8", "5", "3,75"]);
    assert!((0..8).all(|f| l.sheets[0].height.size(f) > 0.));
    assert_eq!(l.sheets[0].outline.rows.maximum(), 2);
    let left = e.remove_subtotals(&mut l, 0, r).unwrap();
    assert_eq!((left.a1().as_str(), column(&l, 2).len()), ("A1:C5", 5));
    assert!(l.sheets[0].outline.rows.empty());
    assert!(e.remove_subtotals(&mut l, 0, left).is_err());
    e.undo(&mut l, false).unwrap();
    assert_eq!(column(&l, 2).len(), 8);
    let b = e.bytes(&l).unwrap();
    let l2 = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!((column(&l2, 1), &l2.sheets[0].outline.rows), (column(&l, 1), &l.sheets[0].outline.rows));
}

#[test]
fn totals_look_like_their_data() {
    let (mut l, mut e) = workbook(&["Zona;Tipo;Ventas", "Norte;a;1000", "Norte;b;2", "Sur;a;4"]);
    e.style(&mut l, 0, Range::read("C2:C4").unwrap(), &|_, _| vec![Restyle::Format("#,##0.00".into())]).unwrap();
    e.subtotals(&mut l, 0, &sums("A1:C4", 0)).unwrap();
    let at = |l: &Workbook, a: &str| cell_ref(a).map(|p| l.visible(&l.sheets[0], p.0, p.1)).unwrap();
    assert_eq!((at(&l, "C4"), at(&l, "C7")), ("1.002,00".into(), "1.006,00".into()));
    assert!(l.styles.font(l.styles.style(l.sheets[0].style(3, 2))).bold);
    e.subtotals(&mut l, 0, &Subtotals { function: 3, ..sums("A1:C7", 0) }).unwrap();
    assert_eq!((at(&l, "A4"), at(&l, "C4")), ("Cuenta Norte".into(), "2".into()));
}

#[test]
fn each_group_on_its_page() {
    let (mut l, mut e) = workbook(&["Zona;Tipo;Ventas", "Norte;a;1", "Norte;b;2", "Sur;a;4", "Este;b;8", ";;", "x;;"]);
    e.page_break(&mut l, 0, true, 6, true).unwrap();
    let r = e.subtotals(&mut l, 0, &Subtotals { sort: false, breaks: true, ..sums("A1:C5", 0) }).unwrap();
    let breaks = |l: &Workbook| l.sheets[0].print.breaks.0.clone();
    // After the totals of Norte and Sur; not after the last one. The one below goes on with its row.
    assert_eq!((column(&l, 0)[3].as_str(), column(&l, 0)[5].as_str(), breaks(&l)), ("Total Norte", "Total Sur", vec![4, 6, 10]));
    assert!(paged(&l.sheets[0], r));
    let b = e.bytes(&l).unwrap();
    let l2 = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert!(breaks(&l2) == breaks(&l) && paged(&l2.sheets[0], r));
    // Without them, only the other one is left; and in one step.
    let r = e.subtotals(&mut l, 0, &Subtotals { range: r, sort: false, ..sums("A1:A1", 0) }).unwrap();
    assert_eq!((breaks(&l), paged(&l.sheets[0], r)), (vec![10], false));
    e.undo(&mut l, false).unwrap();
    assert_eq!(breaks(&l), [4, 6, 10]);
    // A file may say one before the first row, which breaks nothing.
    std::sync::Arc::make_mut(&mut l.sheets[0]).print.breaks.0.insert(0, 0);
    e.remove_subtotals(&mut l, 0, r).unwrap();
    assert_eq!(breaks(&l).last(), Some(&6));
}

/// cargo test --release -p spreadsheet time_replacing -- --ignored --nocapture
#[test]
#[ignore]
fn time_replacing() {
    let rows: Vec<String> = std::iter::once("Grupo;x;Valor".to_string()).chain((0..20_000).map(|i| format!("g{:04};{};{i}", i / 20, i % 7))).collect();
    let (mut l, mut e) = workbook(&rows.iter().map(String::as_str).collect::<Vec<_>>());
    let r = e.subtotals(&mut l, 0, &sums("A1:C20001", 0)).unwrap();
    let t = std::time::Instant::now();
    e.remove_subtotals(&mut l, 0, r).unwrap();
    eprintln!("1000 groups out of 20,000 rows: {:?}", t.elapsed());
}

#[test]
fn scattered_rows_go_in_one_step() {
    let rows: Vec<String> = std::iter::once("n;f".to_string()).chain((1..=200).map(|i| format!("{i};=A{}*2", i + 1))).collect();
    let make = || {
        let (mut l, mut e) = workbook(&rows.iter().map(String::as_str).collect::<Vec<_>>());
        e.change(&mut l, 0, vec![(0, 3, Some(crate::edit::Content { formula: Some("SUM(A2:A201)".into()), ..crate::edit::Content::empty() }), None)], Range::single(0, 3)).unwrap();
        e.merge(&mut l, 0, Range::read("F3:F8").unwrap()).unwrap();
        (l, e)
    };
    let gone: Vec<u32> = (1..=200).filter(|f| f % 3 != 0).collect();
    let (mut l, mut e) = make();
    e.remove_rows_at(&mut l, 0, gone.clone()).unwrap();
    let (mut l2, mut e2) = make();
    for f in gone.iter().rev() {
        e2.remove_rows(&mut l2, 0, *f, 1).unwrap();
    }
    for c in [0, 1, 3] {
        assert_eq!(column(&l, c), column(&l2, c));
    }
    assert_eq!((column(&l, 3)[0].as_str(), column(&l, 0).len(), &l.sheets[0].merged), ("6633", 67, &l2.sheets[0].merged));
    e.undo(&mut l, false).unwrap();
    assert_eq!((column(&l, 0).len(), column(&l, 3)[0].as_str()), (201, "20100"));
}

/// A formula that spilled and has no longer room gave cells to others, and they are computed again.
#[test]
fn a_spill_that_the_totals_block() {
    let (mut l, mut e) = workbook(&["Zona;Tipo;Ventas", "Norte;a;1", "Norte;b;2", "Sur;a;4", "Sur;b;8"]);
    e.write(&mut l, 0, (1..5).map(|f| (f, 2, String::new())).collect()).unwrap();
    e.write(&mut l, 0, vec![(1, 2, "=ORDENAR(B2:B5)".into())]).unwrap();
    e.write(&mut l, 0, (1..5).map(|f| (f, 3, format!("=LARGO(C{})", f + 1))).collect()).unwrap();
    assert_eq!(column(&l, 3)[1..], ["1", "1", "1", "1"]);
    e.subtotals(&mut l, 0, &sums("A1:C5", 0)).unwrap();
    assert_eq!(column(&l, 2)[1], "#¡DESBORDAMIENTO!");
    assert_eq!(column(&l, 3), ["", "#¡DESBORDAMIENTO!", "0", "", "0", "0", "", ""]);
    e.undo(&mut l, false).unwrap();
    assert_eq!(column(&l, 3)[1..], ["1", "1", "1", "1"]);
}

/// Groups inside of groups: three columns, each with its own totals.
#[test]
fn groups_inside_of_groups() {
    let (mut l, mut e) = workbook(&["Zona;Tipo;Ventas;Mes", "Sur;a;1;m", "Norte;b;2;n", "Norte;a;4;n", "Norte;a;8;m", "Sur;a;16;n", "Este;c;32;m"]);
    let inner = |by, function| Inner { by, function, columns: vec![2] };
    let s = Subtotals { breaks: true, more: vec![inner(1, 9), inner(3, 3)], ..sums("A1:D7", 0) };
    let r = e.subtotals(&mut l, 0, &s).unwrap();
    let rows: Vec<String> = (0..l.sheets[0].used.0).map(|f| (0..4).map(|c| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>().join("|")).collect();
    assert_eq!(rows, [
        "Zona|Tipo|Ventas|Mes",
        "Este|c|32|m", "||1|Cuenta m", "|Total c|32|", "Total Este||32|",
        "Norte|a|8|m", "||1|Cuenta m", "Norte|a|4|n", "||1|Cuenta n", "|Total a|12|", "Norte|b|2|n", "||1|Cuenta n", "|Total b|2|", "Total Norte||14|",
        "Sur|a|1|m", "||1|Cuenta m", "Sur|a|16|n", "||1|Cuenta n", "|Total a|17|", "Total Sur||17|",
        "Total general||63|",
    ]);
    let h = &l.sheets[0];
    let levels: Vec<u8> = (0..rows.len() as u32).map(|f| h.outline.rows.level(f)).collect();
    assert_eq!(levels, [0, 4, 3, 2, 1, 4, 3, 4, 3, 2, 4, 3, 2, 1, 4, 3, 4, 3, 2, 1, 0]);
    // Only the first level breaks the pages.
    assert_eq!((h.print.breaks.0.clone(), paged(h, r)), (vec![5, 14], true));
    // Others in their place, and out: nothing is left of the ones there were.
    let r = e.subtotals(&mut l, 0, &Subtotals { range: r, more: vec![inner(3, 9)], ..sums("A1:A1", 1) }).unwrap();
    assert_eq!((l.sheets[0].outline.rows.maximum(), l.sheets[0].print.breaks.0.len()), (3, 0));
    let left = e.remove_subtotals(&mut l, 0, r).unwrap();
    assert_eq!(left.a1(), "A1:D7");
    assert!(l.sheets[0].outline.rows.empty() && column(&l, 2).len() == 7);
    // What cannot be: the same column twice, or counting the titles of the totals inside.
    let mut bad = |s: Subtotals| e.subtotals(&mut l, 0, &s).is_err();
    assert!(bad(Subtotals { more: vec![inner(0, 9)], ..sums("A1:D7", 0) }));
    assert!(bad(Subtotals { function: 3, columns: vec![1], more: vec![inner(1, 9)], ..sums("A1:D7", 0) }));
    assert!(bad(Subtotals { more: vec![inner(1, 9), inner(3, 9), inner(2, 9)], ..sums("A1:D7", 0) }));
}
