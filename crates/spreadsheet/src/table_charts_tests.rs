use super::*;
use crate::pivot::tests::workbook;
use crate::edit::Axis2;
use crate::sparklines::Group;
use crate::Workbook;

const ROWS: &[&str] = &["Zona;Importe;Peso", "Norte;10;1", "Sur;20;2", "Este;15;3"];

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
/// A table with a chart of all its rows in its sheet and in another one, and one of some of them.
fn book() -> (Workbook, Editor) {
    let (mut l, mut e) = workbook(ROWS);
    e.create_table(&mut l, 0, r("A1:C4"), true, None).unwrap();
    e.insert_chart(&mut l, 0, r("A1:B4"), 0).unwrap();
    e.insert_chart(&mut l, 0, r("A1:B3"), 0).unwrap();
    let j = e.add_sheet(&mut l, 0).unwrap();
    let g = l.sheets[0].charts().next().unwrap().1.clone();
    let k = e.insert_chart(&mut l, 0, r("A1:B4"), 1).unwrap();
    assert!(g.series().count() == 1 && k == 2);
    e.insert_sparklines(&mut l, j, r("A1:B1"), (0, r("B2:C4")), &Group::default()).unwrap();
    (l, e)
}
/// The cells of the categories and the values of each chart, and those of the sparklines.
fn seen(l: &Workbook) -> String {
    let mut o = vec![];
    for h in &l.sheets {
        o.extend(h.charts().flat_map(|(_, g)| g.series().map(|s| [1, 2].map(|k| Range::read(s.refs[k].as_deref().unwrap()).unwrap().a1()).join(" ")).collect::<Vec<_>>()));
        o.extend(h.sparklines.iter().map(|s| s.data.a1()));
    }
    o.join(", ")
}
fn all(first: u32, last: u32) -> String {
    let c = |c: &str| format!("{c}{first}:{c}{last}");
    format!("{} {}, A2:A3 B2:B3, {} {}, {}, {}", c("A"), c("B"), c("A"), c("B"), c("B"), c("C"))
}
fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
    Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
}

#[test]
fn a_chart_of_a_table_gets_its_new_rows() {
    let (mut l, mut e) = book();
    assert_eq!(seen(&l), all(2, 4));
    // Typed below, one step with the row.
    e.write(&mut l, 0, vec![(4, 0, "Oeste".into())]).unwrap();
    assert_eq!(seen(&l), all(2, 5));
    e.write(&mut l, 0, vec![(4, 1, "40".into())]).unwrap();
    let g = l.drawn_chart(l.sheets[0].charts().next().unwrap().1, 0);
    let s = g.series().next().unwrap();
    assert_eq!((s.categories.last().unwrap().as_str(), s.values.last()), ("Oeste", Some(&Some(40.))));
    let k = reread(&mut e, &l);
    assert_eq!(seen(&k), all(2, 5));
    // The copies that the file has of the values are the new ones too.
    let s = k.sheets[0].charts().next().unwrap().1.series().next().unwrap().clone();
    assert_eq!((s.categories.len(), s.values), (4, vec![Some(10.), Some(20.), Some(15.), Some(40.)]));
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert_eq!((seen(&l), l.sheets[0].tables[0].range), (all(2, 4), r("A1:C4")));
    assert!(l.sheets[0].cell(4, 0).is_none_or(|x| x.kind == Kind::Blank));
    e.undo(&mut l, true);
    assert_eq!((seen(&l), l.sheets[0].tables[0].range), (all(2, 5), r("A1:C5")));
    // Several at once, from another program.
    e.paste_text(&mut l, 0, (5, 0), "a\t1\nb\t2\nc\t3").unwrap();
    assert_eq!(seen(&l), all(2, 8));
    // Tab in the last cell.
    e.next_table_row(&mut l, 0, (7, 2)).unwrap().unwrap();
    assert_eq!(seen(&l), all(2, 9));
    assert_eq!(seen(&reread(&mut e, &l)), all(2, 9));
}

#[test]
fn cells_pasted_below_a_table_go_in_it() {
    for (special, at) in [(false, "A5"), (true, "A5"), (false, "A4")] {
        let (mut l, mut e) = book();
        let name = l.sheets[0].tables[0].name.clone();
        e.write(&mut l, 0, vec![(0, 9, format!("=FILAS({name})"))]).unwrap();
        let what = Editor::copy(&l, 0, r("A2:C3"), String::new(), false);
        if special {
            e.paste_special(&mut l, 0, r(at), &what, crate::paste::Special { what: crate::paste::Paste::Values, ..Default::default() }).unwrap();
        } else {
            e.paste(&mut l, 0, r(at), &what, false).unwrap();
        }
        let last = if at == "A5" { 6 } else { 5 };
        assert_eq!((seen(&l), l.sheets[0].tables[0].range.f1 + 1), (all(2, last), last));
        assert_eq!(seen(&reread(&mut e, &l)), all(2, last));
        // Whoever reads the table counts them.
        assert_eq!(l.visible(&l.sheets[0], 0, 9), (last - 1).to_string());
        e.undo(&mut l, false);
        assert_eq!((seen(&l), l.sheets[0].tables[0].range), (all(2, 4), r("A1:C4")));
        assert_eq!(l.visible(&l.sheets[0], 3, 0), "Este");
    }
    // Beside it, or with totals, it is not of the table.
    let (mut l, mut e) = book();
    let what = Editor::copy(&l, 0, r("A2:C3"), String::new(), false);
    e.paste(&mut l, 0, r("B5"), &what, false).unwrap();
    assert_eq!(l.sheets[0].tables[0].range, r("A1:C4"));
}

#[test]
fn rows_put_in_and_taken_out() {
    let (mut l, mut e) = book();
    let x = crate::tables_edit::Settings { totals: true, ..crate::tables_edit::Settings::of(&l.sheets[0].tables[0]) };
    e.set_table(&mut l, 0, 0, &x).unwrap();
    assert_eq!(seen(&l), all(2, 4));
    // Above the totals, and before the first one: the row is of the table.
    e.insert(&mut l, 0, Axis2::Rows, 4, 1).unwrap();
    assert_eq!((seen(&l), l.sheets[0].tables[0].range), (all(2, 5), r("A1:C6")));
    e.undo(&mut l, false);
    assert_eq!(seen(&l), all(2, 4));
    e.insert(&mut l, 0, Axis2::Rows, 4, 2).unwrap();
    assert_eq!((seen(&l), l.sheets[0].tables[0].range), (all(2, 6), r("A1:C7")));
    e.remove_rows(&mut l, 0, 4, 2).unwrap();
    assert_eq!(seen(&l), all(2, 4));
    // Its size changed by hand, and back.
    e.set_table(&mut l, 0, 0, &crate::tables_edit::Settings { totals: false, ..x }).unwrap();
    e.resize_table(&mut l, 0, 0, r("A1:C9")).unwrap();
    assert_eq!(seen(&l), all(2, 9));
    e.undo(&mut l, false);
    e.resize_table(&mut l, 0, 0, r("A1:C3")).unwrap();
    assert_eq!(seen(&l), "A2:A3 B2:B3, A2:A3 B2:B3, A2:A3 B2:B3, B2:B3, C2:C3");
    // More columns change nothing.
    let was = seen(&l);
    e.write(&mut l, 0, vec![(1, 3, "9".into())]).unwrap();
    assert_eq!((seen(&l), l.sheets[0].tables[0].range.c1), (was, 3));
}

#[test]
fn bubbles_and_error_bars_too() {
    let (mut l, mut e) = book();
    let part = e.chart_part(&l, 0, 0).unwrap();
    let x = String::from_utf8(e.package.part(&part).unwrap()).unwrap();
    let at = |c: &str| format!("<c:numRef><c:f>Datos!${c}$2:${c}$4</c:f><c:numCache><c:ptCount val=\"0\"/></c:numCache></c:numRef>");
    let sheet = crate::functions::quote_sheet(&l.sheets[0].name);
    let bars = format!("<c:errBars><c:errBarType val=\"both\"/><c:errValType val=\"cust\"/><c:noEndCap val=\"0\"/><c:plus>{}</c:plus><c:minus>{}</c:minus></c:errBars><c:cat>", at("C"), at("B")).replace("Datos", &sheet);
    assert!(x.contains("<c:cat>"));
    e.package.set(&part, x.replacen("<c:cat>", &bars, 1).into_bytes());
    e.write(&mut l, 0, vec![(4, 0, "Oeste".into()), (4, 1, "40".into()), (4, 2, "4".into())]).unwrap();
    let s = l.sheets[0].charts().next().unwrap().1.series().next().unwrap().clone();
    assert_eq!(s.errors[0].size, ooxml::chart::ErrorSize::Custom([1., 2., 3., 4.].map(Some).to_vec(), [10., 20., 15., 40.].map(Some).to_vec()));
    let k = e.insert_chart(&mut l, 0, r("A1:C5"), ooxml::chart::preset::BUBBLES).unwrap();
    let size = |l: &Workbook| l.sheets[0].chart(k).unwrap().series().next().unwrap().size_ref.clone().unwrap();
    assert!(size(&l).ends_with("$C$5"));
    e.write(&mut l, 0, vec![(5, 0, "Centro".into())]).unwrap();
    assert!(size(&l).ends_with("$2:$C$6"), "{}", size(&l));
}
