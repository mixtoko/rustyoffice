use super::*;
use crate::edit::Editor;
use crate::pivot::tests::{workbook, SALES};
use crate::pivot::{Data, Function, Order, Show, Top};
use ooxml::groups::Unit;
use crate::{Range, Target};
use ooxml::regional::{current, Regional};
use ooxml::Package;

fn def() -> Definition {
    let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
    d.rows = vec![0];
    d.values = vec![Data::new(2, Function::Sum)];
    d
}
fn seen(l: &Workbook, sheet: usize, cells: &str) -> Vec<String> {
    let r = Range::read(cells).unwrap();
    (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[sheet], f, c)).collect()
}
fn reread(e: &mut Editor, l: &Workbook) -> (Workbook, Editor) {
    let b = e.bytes(l).unwrap();
    (Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b, false).unwrap())
}
/// A formula is computed over what is added up in each cell, the totals too.
#[test]
fn computed_saved_and_changed() {
    let (mut l, mut e) = workbook(SALES);
    let mut d = def();
    let cv = current();
    let price = d.set_calculated(&l, None, "Precio medio", "=Ventas/unidades", cv).unwrap();
    // Another one that uses it, with quotes or without them.
    let double = d.set_calculated(&l, None, "Doble", "= precio medio * 2 + SI('Precio medio'>100;1;0)", cv).unwrap();
    assert_eq!((d.calculated(price), d.calculated(double)), (Some("Ventas/Unidades"), Some("'Precio medio' * 2 + IF('Precio medio'>100,1,0)")));
    assert_eq!(d.calculated_text(&l, double, cv).unwrap(), "='Precio medio' * 2 + SI('Precio medio'>100;1;0)");
    d.values.extend([Data::new(price, Function::Sum), Data::new(double, Function::Sum)]);
    let (i, _) = e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    // East has no units: it cannot be divided. The total is the ratio of the sums (46/15).
    assert_eq!(seen(&l, i, "A3:D3"), ["Este", "7", "#¡DIV/0!", "#¡DIV/0!"]);
    assert_eq!(seen(&l, i, "A4:B4"), ["Norte", "16"]);
    let n = |c: &str| seen(&l, i, c)[0].replace(',', ".").parse::<f64>().unwrap();
    assert!((n("C4") - 16. / 9.).abs() < 1e-4 && (n("C6") - 46. / 15.).abs() < 1e-4 && (n("D6") - 92. / 15.).abs() < 1e-4);
    let (mut l, mut e) = reread(&mut e, &l);
    assert_eq!(e.read_pivot(&l, i, 0).unwrap(), d);
    // The source changes, and it is computed again.
    e.write(&mut l, 0, vec![(4, 3, "2".into())]).unwrap();
    e.refresh_pivot(&mut l, i, 0).unwrap();
    assert_eq!(seen(&l, i, "A3:C3"), ["Este", "7", "3,5"]);
    // With another name, the one that uses it follows.
    d.set_calculated(&l, Some(price), "P.V.P.", "=Ventas/Unidades*2", cv).unwrap();
    assert_eq!(d.calculated(double), Some("'P.V.P.' * 2 + IF('P.V.P.'>100,1,0)"));
    e.change_pivot(&mut l, i, 0, &d).unwrap();
    assert_eq!(seen(&l, i, "C3:D3"), ["7", "14"]);
    assert!(d.remove_calculated(&l, price).is_err());
    d.remove_calculated(&l, double).unwrap();
    assert_eq!((d.values.len(), d.extra.len()), (2, 1));
    e.undo(&mut l, false).unwrap();
    assert_eq!(seen(&l, i, "C3:C3"), ["3,5"]);
}
/// The parts of a total, the order and the biggest ones go by the formula.
#[test]
fn shown_and_sorted_by_it() {
    let (mut l, mut e) = workbook(SALES);
    let mut d = def();
    let k = d.set_calculated(&l, None, "Neto", "=Ventas-Unidades", current()).unwrap();
    d.values = vec![Data::new(k, Function::Sum), Data { show: Show::OfTotal, ..Data::new(k, Function::Sum) }];
    d.order.insert(0, Order { descending: true, by: Some(0) });
    d.top.insert(0, Top { count: 2, smallest: false, by: 0 });
    let (i, _) = e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    // Este 7, Norte 7, Sur 17: the ties go in.
    assert_eq!(seen(&l, i, "A3:B6"), ["Sur", "17", "Este", "7", "Norte", "7", "Total general", "31"]);
    assert_eq!(seen(&l, i, "C3:C3"), ["54,84%"]);
    let (l, mut e) = reread(&mut e, &l);
    assert_eq!(e.read_pivot(&l, i, 0).unwrap(), d);
}
/// They live with the groups, before or after them.
#[test]
fn beside_groups_and_slicers() {
    let (mut l, mut e) = workbook(&["Fecha;Ventas", "01/02/2024;10", "05/03/2024;20", "07/03/2025;40"]);
    let mut d = Definition::fresh(0, Range::read("A1:B4").unwrap());
    d.rows = vec![0];
    let k = d.set_calculated(&l, None, "Doble", "=Ventas*2", current()).unwrap();
    d.values = vec![Data::new(k, Function::Sum)];
    d.group_dates(&l, 0, &[Unit::Months, Unit::Years].into(), None, None, 1.).unwrap();
    assert_eq!((d.extra.len(), d.values[0].field), (2, 2));
    let (i, _) = e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let (mut l, mut e) = reread(&mut e, &l);
    assert_eq!(e.read_pivot(&l, i, 0).unwrap(), d);
    let of = crate::slicers_edit::Of::Pivot { sheet: i, pivot: 0, fields: vec![0] };
    e.insert_slicers(&mut l, &of).unwrap();
    let (mut l, mut e) = reread(&mut e, &l);
    assert_eq!(e.read_pivot(&l, i, 0).unwrap(), d);
    // Without the years, the calculated one keeps its place.
    d.ungroup(&l, 0);
    assert_eq!((d.extra.len(), d.values[0].field, d.calculated(2)), (1, 2, Some("Ventas*2")));
    e.change_pivot(&mut l, i, 0, &d).unwrap();
    let (l, mut e) = reread(&mut e, &l);
    assert_eq!(e.read_pivot(&l, i, 0).unwrap().calculated(2), Some("Ventas*2"));
    assert!(!d.in_groups(2) && d.groupable(&l, 2).is_none());
}
#[test]
fn what_is_not_a_field() {
    let (l, _) = workbook(SALES);
    let mut d = def();
    let cv = current();
    for f in ["", "=", "=A1*2", "=Ventas+", "=Ventas*Otra", "=Hoja1!A1", "='Ventas", "=\"a", "=INDIRECTO(\"A1\")", "=SUMA(A1:A3)", "=Ventas#", "=Ventas[Norte]"] {
        assert!(d.set_calculated(&l, None, "X", f, cv).is_err(), "{f}");
    }
    assert!(d.set_calculated(&l, None, " ventas ", "=1", cv).is_err());
    assert_eq!(d, def());
    // One that uses itself, straight or through another.
    let a = d.set_calculated(&l, None, "A", "=Ventas", cv).unwrap();
    let b = d.set_calculated(&l, None, "B", "=A+1", cv).unwrap();
    for f in ["=A", "=B*2"] {
        assert!(d.set_calculated(&l, Some(a), "A", f, cv).unwrap_err().contains("sí misma"));
    }
    // Only among the values.
    d.columns = vec![b];
    assert!(crate::pivot::compute(&l, &d).is_err());
    // As typed elsewhere, and names that a formula has to quote.
    let en = Regional::from_code("en-US").unwrap().conventions();
    let mut d = def();
    let k = d.set_calculated(&l, None, "It's 1", "=IF(Ventas>1.5,Ventas*1.21,0)", en).unwrap();
    let n = d.set_calculated(&l, None, "Más", "='It''s 1'-1", cv).unwrap();
    assert_eq!((d.calculated_text(&l, k, cv).unwrap().as_str(), d.calculated_text(&l, n, en).unwrap().as_str()), ("=SI(Ventas>1,5;Ventas*1,21;0)", "='It''s 1'-1"));
}
/// Formulas that use each other many times are computed once each.
#[test]
fn many_that_use_the_one_before() {
    let (l, _) = workbook(SALES);
    let mut d = def();
    d.extra.push(Extra { name: "f0".into(), base: usize::MAX, by: By::Formula("Ventas".into()) });
    for k in 1..900 {
        let f = vec![format!("'f{}'", k - 1); 40].join("+");
        d.extra.push(Extra { name: format!("f{k}"), base: usize::MAX, by: By::Formula(format!("({f})/40")) });
    }
    d.values = vec![Data::new(d.len() - 1, Function::Sum)];
    let t = testdir::CpuTimer::start();
    let c = crate::pivot::compute(&l, &d).unwrap();
    assert!(t.elapsed().as_secs_f64() < 5., "{:?}", t.elapsed());
    assert!(c.cells.iter().any(|x| x.2 == Value::Num(46.)));
    let deep = format!("{}Ventas{}", "(".repeat(5_000), ")".repeat(5_000));
    d.extra[0].by = By::Formula(deep);
    let _ = crate::pivot::compute(&l, &d);
}
/// Choosing the biggest ones computes the formula for all of them, few as those left may be.
#[test]
fn too_much_to_put_in_order() {
    let rows: Vec<String> = std::iter::once("Cliente;Producto;Ventas;Unidades".to_string()).chain((0..2_000).map(|i| format!("c{i};x;{i};1"))).collect();
    let (l, _) = workbook(&rows.iter().map(|r| r.as_str()).collect::<Vec<_>>());
    let mut d = Definition { origin: Range::read("A1:D2001").unwrap(), ..def() };
    d.extra.push(Extra { name: "x".into(), base: usize::MAX, by: By::Formula("Ventas".into()) });
    d.values = vec![Data::new(4, Function::Sum)];
    d.top.insert(0, Top { count: 2, smallest: false, by: 0 });
    let c = crate::pivot::compute(&l, &d).unwrap();
    assert!(c.cells.iter().any(|x| x.2 == Value::Num(1_999.)));
    d.extra[0].by = By::Formula(format!("Ventas{}+1", " ".repeat(300_000)));
    assert!(crate::pivot::compute(&l, &d).is_err());
}
