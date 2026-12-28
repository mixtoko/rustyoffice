use super::super::tests::{grid, workbook, SALES};
use super::super::{compute, Data, Form, Function, Shape, Show};
use super::*;
use crate::edit::Editor;
use crate::pivot_edit::Target;
use crate::{Range, Workbook};

const TABLE: &str = "xl/pivotTables/pivotTable1.xml";

fn def(rows: &[usize], columns: &[usize]) -> Definition {
    let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
    (d.rows, d.columns) = (rows.to_vec(), columns.to_vec());
    d.values = vec![Data::new(2, Function::Sum), Data::new(3, Function::Count)];
    d
}
fn rows(l: &Workbook, d: &Definition) -> Vec<String> {
    grid(&compute(l, d).unwrap()).iter().map(|r| r.join("|")).collect()
}
fn reread(e: &mut Editor, l: &Workbook) -> (Workbook, Editor) {
    let b = e.bytes(l).unwrap();
    let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::new(b, false).unwrap())
}
fn part(e: &mut Editor) -> String {
    String::from_utf8(e.package.part(TABLE).unwrap()).unwrap()
}
/// Changes the text of the file of a table.
fn altered(e: &mut Editor, l: &Workbook, f: impl Fn(String) -> String) -> (Workbook, Editor) {
    let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
    let x = f(String::from_utf8(q.part(TABLE).unwrap()).unwrap());
    q.set(TABLE, x.into_bytes());
    let b = q.write().unwrap();
    (Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b, false).unwrap())
}

#[test]
fn values_in_the_rows() {
    let (l, _) = workbook(SALES);
    let mut d = def(&[0], &[]);
    d.on_rows = true;
    assert_eq!(rows(&l, &d)[..5], ["Región|Valores|", "Este|Suma de Ventas|7", "|Cuenta de Unidades|", "Norte|Suma de Ventas|16", "|Cuenta de Unidades|3"]);
    assert_eq!(rows(&l, &d)[7..], ["Total Suma de Ventas||46", "Total Cuenta de Unidades||5"]);
    // Before the field, each value has its items.
    d.position = Some(0);
    assert_eq!(rows(&l, &d), ["Valores|Región|", "Suma de Ventas|Este|7", "|Norte|16", "|Sur|23", "Cuenta de Unidades|Este|", "|Norte|3", "|Sur|2", "Total Suma de Ventas||46", "Total Cuenta de Unidades||5"]);
    // In one column, each value under its item.
    (d.form.shape, d.position) = (Shape::Compact, None);
    assert_eq!(rows(&l, &d)[..4], ["Etiquetas de fila|", "Este|", "Suma de Ventas|7", "Cuenta de Unidades|"]);
    // The subtotals have one row for each value, below.
    d.rows = vec![0, 1];
    assert_eq!(rows(&l, &d)[5..15], ["Este Suma de Ventas|7", "Este Cuenta de Unidades|", "Norte|", "Peras|", "Suma de Ventas|11", "Cuenta de Unidades|2", "Uvas|", "Suma de Ventas|5", "Cuenta de Unidades|1", "Norte Suma de Ventas|16"]);
    // Between both fields, and folded.
    (d.form.shape, d.position) = (Shape::Tabular, Some(1));
    d.collapsed.insert(0, ["norte".to_string()].into());
    assert_eq!(rows(&l, &d)[..7], ["Región|Valores|Producto|", "Este|Suma de Ventas|Uvas|7", "|Cuenta de Unidades|Uvas|", "Este Suma de Ventas|||7", "Este Cuenta de Unidades|||", "Norte|Suma de Ventas||16", "|Cuenta de Unidades||3"]);
    // Without any field, and with some in the columns.
    d.collapsed.clear();
    (d.rows, d.position) = (vec![], None);
    assert_eq!(rows(&l, &d), ["Valores|", "Suma de Ventas|46", "Cuenta de Unidades|5"]);
    d.columns = vec![0];
    assert_eq!(rows(&l, &d), ["|Región|||", "Valores|Este|Norte|Sur|Total general", "Suma de Ventas|7|16|23|46", "Cuenta de Unidades||3|2|5"]);
    // In the columns, before its field.
    (d.on_rows, d.position) = (false, Some(0));
    d.rows = vec![1];
    assert_eq!(rows(&l, &d)[..4], ["|Valores|Región||||||", "|Suma de Ventas|||Cuenta de Unidades|||Total Suma de Ventas|Total Cuenta de Unidades", "Producto|Este|Norte|Sur|Este|Norte|Sur||", "Kiwis|||3|||1|3|1"]);
}

/// Each value is a part of its own total, wherever it is.
#[test]
fn parts_of_values_in_the_rows() {
    let (l, _) = workbook(SALES);
    let mut d = def(&[0], &[]);
    for (v, show) in d.values.iter_mut().zip([Show::OfTotal, Show::OfColumn]) {
        v.show = show;
    }
    let far = |d: &Definition| {
        let c = compute(&l, d).unwrap();
        let mut v: Vec<i64> = c.cells.iter().filter_map(|x| if let crate::eval::Value::Num(n) = x.2 { Some((n * 1000.).round() as i64) } else { None }).collect();
        v.sort_unstable();
        v
    };
    let was = far(&d);
    d.on_rows = true;
    assert_eq!(far(&d), was);
    d.position = Some(0);
    assert_eq!(far(&d), was);
}

#[test]
fn values_in_the_rows_are_saved() {
    let (mut l, mut e) = workbook(SALES);
    e.create_pivot(&mut l, &def(&[0, 1], &[]), Target::Cell(0, 0, 6)).unwrap();
    let seen = |l: &Workbook| (0..40).map(|f| (6..16).map(|c| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>()).collect::<Vec<_>>();
    let mut undo = vec![];
    for shape in Shape::ALL {
        for (r, c) in [(&[0, 1][..], &[][..]), (&[0], &[1]), (&[][..], &[0, 1])] {
            for (on_rows, position) in [(true, None), (true, Some(0)), (true, Some(1)), (false, Some(0)), (false, Some(1))] {
                let mut d = def(r, c);
                d.form = Form { shape, blank: true, ..Form::default() };
                d.collapsed.insert(0, ["sur".to_string()].into());
                d.collapsed.retain(|_, _| r.len() + c.len() > 1 && (r.len() > 1 || c.len() > 1));
                d.place_values(on_rows, position.unwrap_or(9));
                e.change_pivot(&mut l, 0, 0, &d).unwrap();
                undo.push(d.clone());
                let was = seen(&l);
                let (mut l2, mut e2) = reread(&mut e, &l);
                assert_eq!(e2.read_pivot(&l2, 0, 0).unwrap(), d);
                e2.refresh_pivot(&mut l2, 0, 0).unwrap();
                assert_eq!(seen(&l2), was);
                assert!(part(&mut e) == part(&mut e2) && part(&mut e).contains("<rowItems "), "{d:?}");
                for l in [&l, &l2] {
                    let ask = |f: &str| crate::eval::Ctx::new(l, &l.sheets[0], (0, 20), (0, 20)).compute(&crate::parse::compile(&format!("GETPIVOTDATA({f})")).unwrap()).unwrap();
                    let n = crate::eval::Value::Num;
                    if on_rows {
                        assert_eq!((ask("\"Ventas\",G2,\"Región\",\"Norte\""), ask("\"Unidades\",G2,\"Región\",\"Norte\",\"Producto\",\"Uvas\"")), (n(16.), n(1.)), "{d:?} {was:?}");
                    }
                }
                // Behind each number are the rows it comes from.
                let p = l.sheets[0].pivots[0];
                let total = l.visible(&l.sheets[0], p.f1, p.c1);
                if total == "5" {
                    let (i, _) = e.pivot_details(&mut l, 0, p.f1, p.c1).unwrap();
                    assert_eq!(l.sheets[i].used.0, 7);
                    e.undo(&mut l, false).unwrap();
                }
            }
        }
    }
    for d in undo.iter().rev().skip(1) {
        e.undo(&mut l, false).unwrap();
        assert_eq!(&e.read_pivot(&l, 0, 0).unwrap(), d);
    }
}

#[test]
fn names_written_over_the_cells() {
    let (mut l, mut e) = workbook(SALES);
    let mut d = def(&[0, 1], &[]);
    d.filters = vec![3];
    d.values.truncate(1);
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
    let see = |l: &Workbook, a: &str| crate::cell_ref(a).map(|p| l.visible(&l.sheets[0], p.0, p.1)).unwrap();
    let put = |e: &mut Editor, l: &mut Workbook, a: &str, t: &str| crate::cell_ref(a).map(|p| e.write(l, 0, vec![(p.0, p.1, t.into())])).unwrap();
    assert_eq!(["G1", "G3", "H3", "I3", "G4", "H4", "G5"].map(|a| see(&l, a)), ["Unidades", "Región", "Producto", "Suma de Ventas", "Este", "Uvas", "Este Total"]);
    for (a, t) in [("G1", "Uds"), ("G3", "Zona"), ("I3", "Importe"), ("G4", "Levante"), ("H4", "Uva blanca")] {
        put(&mut e, &mut l, a, t).unwrap();
    }
    let was = ["Uds", "Zona", "Producto", "Importe", "Levante", "Uva blanca", "Levante Total"];
    let named = |l: &Workbook| ["G1", "G3", "H3", "I3", "G4", "H4", "G5"].map(|a| see(l, a));
    assert_eq!(named(&l), was);
    // The numbers, the subtotals and two with the same name cannot be.
    for (a, t) in [("I4", "3"), ("G5", "Algo"), ("H3", "zona"), ("H3", "importe"), ("G6", "levante"), ("G4", "=1")] {
        assert!(put(&mut e, &mut l, a, t).is_err(), "{a} {t}");
    }
    let x = part(&mut e);
    assert!(x.contains(" name=\"Zona\"") && x.contains("n=\"Levante\""), "{x}");
    // They stay when it is saved, refreshed, asked and changed.
    let (mut l2, mut e2) = reread(&mut e, &l);
    let d2 = e2.read_pivot(&l2, 0, 0).unwrap();
    assert_eq!((d2.names.len(), d2.item_names.len(), d2.clone()), (2, 2, e.read_pivot(&l, 0, 0).unwrap()));
    e2.refresh_pivot(&mut l2, 0, 0).unwrap();
    assert_eq!(named(&l2), was);
    let ask = |l: &Workbook, f: &str| crate::eval::Ctx::new(l, &l.sheets[0], (0, 20), (0, 20)).compute(&crate::parse::compile(f).unwrap()).unwrap();
    let mut n = d2.clone();
    (n.rows, n.columns, n.form.shape) = (vec![1], vec![0], Shape::Compact);
    e2.change_pivot(&mut l2, 0, 0, &n).unwrap();
    assert_eq!(e2.read_pivot(&l2, 0, 0).unwrap(), n);
    assert_eq!((see(&l2, "H4"), see(&l2, "G7")), ("Levante".into(), "Uva blanca".into()));
    for q in ["GETPIVOTDATA(\"Importe\",G3,\"Zona\",\"Levante\")", "GETPIVOTDATA(\"Ventas\",G3,\"Región\",\"Levante\")"] {
        assert_eq!(ask(&l2, q), crate::eval::Value::Num(7.), "{q}");
    }
    // The titles of the compact form too.
    put(&mut e2, &mut l2, "G4", "Fruta").unwrap();
    put(&mut e2, &mut l2, "H3", "Sitio").unwrap();
    put(&mut e2, &mut l2, "G8", "Todo").unwrap();
    assert_eq!(e2.read_pivot(&l2, 0, 0).unwrap().captions, crate::pivot::Captions { rows: Some("Fruta".into()), columns: Some("Sitio".into()), total: Some("Todo".into()) });
    // Without a name it has its own again, and undoing goes back.
    put(&mut e, &mut l, "G4", "").unwrap();
    put(&mut e, &mut l, "G3", "Región").unwrap();
    assert_eq!((see(&l, "G3"), see(&l, "G4"), e.read_pivot(&l, 0, 0).unwrap().names.len()), ("Región".into(), "Este".into(), 1));
    for _ in 0..7 {
        e.undo(&mut l, false).unwrap();
    }
    assert_eq!(e.read_pivot(&l, 0, 0).unwrap(), d);
    assert_eq!(see(&l, "G1"), "Unidades");
}

/// The items of a list go as in it, unless the file has them by their letters, says that they do not,
/// or somebody gave them another order.
#[test]
fn items_in_the_order_of_a_list() {
    let (mut l, mut e) = workbook(&["Mes;Uds", "abr;4", "feb;2", "mar;3", "ene;1"]);
    let mut d = Definition::fresh(0, Range::read("A1:B5").unwrap());
    (d.rows, d.values) = (vec![0], vec![Data::new(1, Function::Sum)]);
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 4)).unwrap();
    let months = |l: &Workbook| (1..6).map(|f| l.visible(&l.sheets[0], f, 4)).collect::<Vec<_>>().join(" ");
    assert_eq!(months(&l), "ene feb mar abr Total general");
    let listed = |x: &str| x.split("<item x=\"").skip(1).filter_map(|x| x.chars().next()).collect::<String>();
    let by_list = listed(&part(&mut e));
    let put = |x: String, to: &str, more: &str| to.chars().zip(by_list.chars()).fold(x, |x, (new, was)| x.replacen(&format!("<item x=\"{was}\"/>"), &format!("<item  x=\"{new}\"/>"), 1)).replacen(" axis=\"axisRow\"", &format!(" axis=\"axisRow\"{more}"), 1);
    // The same ones, by their letters and as somebody could put them.
    let c: Vec<char> = by_list.chars().collect();
    let (letters, odd) = ([c[3], c[0], c[1], c[2]].iter().collect::<String>(), [c[2], c[0], c[3], c[1]].iter().collect::<String>());
    let up = " sortType=\"ascending\"";
    for (order, kind, seen, with_new, down) in [
        (&by_list, "", "ene feb mar abr", "feb mar abr dic", "dic abr mar feb"),
        (&by_list, up, "ene feb mar abr", "feb mar abr dic", "dic abr mar feb"),
        (&letters, "", "abr ene feb mar", "abr dic feb mar", "mar feb dic abr"),
        (&letters, up, "abr ene feb mar", "abr dic feb mar", "mar feb dic abr"),
        (&odd, "", "mar ene abr feb", "mar abr feb dic", "dic feb abr mar"),
    ] {
        let (mut l, mut e) = altered(&mut e, &l, |x| put(x, order, kind));
        e.refresh_pivot(&mut l, 0, 0).unwrap();
        assert_eq!(months(&l), format!("{seen} Total general"));
        let mut d = e.read_pivot(&l, 0, 0).unwrap();
        d.form.shape = Shape::Compact;
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        assert_eq!(months(&l), format!("{seen} Total general"));
        assert_eq!(part(&mut e).contains("sortType=\"ascending\""), !kind.is_empty());
        // A new one goes in its place, or last if there is none.
        e.write(&mut l, 0, vec![(4, 0, "dic".into())]).unwrap();
        e.refresh_pivot(&mut l, 0, 0).unwrap();
        assert_eq!(months(&l), format!("{with_new} Total general"));
        d.order.insert(0, crate::pivot::Order { descending: true, by: None });
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        assert_eq!(months(&l), format!("{down} Total general"));
        let (l2, mut e2) = reread(&mut e, &l);
        let again = e2.read_pivot(&l2, 0, 0).unwrap();
        assert_eq!((&again.order, &again.by_letters, again.by_hand.is_empty()), (&d.order, &d.by_letters, d.by_hand.is_empty()));
        d.by_hand.clear();
        d.by_letters.clear();
        d.order.clear();
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        assert_eq!(months(&l), "feb mar abr dic Total general");
    }
    // The table says that lists do not count, and goes on saying it.
    let (mut l2, mut e2) = altered(&mut e, &l, |x| put(x, &letters, "").replacen(" indent=", " customListSort=\"0\" indent=", 1));
    e2.write(&mut l2, 0, vec![(4, 0, "dic".into())]).unwrap();
    e2.refresh_pivot(&mut l2, 0, 0).unwrap();
    assert_eq!(months(&l2), "abr dic feb mar Total general");
    let mut d = e2.read_pivot(&l2, 0, 0).unwrap();
    assert!(!d.lists);
    d.form.shape = Shape::Tabular;
    e2.change_pivot(&mut l2, 0, 0, &d).unwrap();
    assert!(part(&mut e2).contains("customListSort=\"0\""));
    // Those of the list first, and the others by their letters; blanks and numbers where they were.
    let t = |v: &[&str]| v.iter().map(|x| Item::Txt(x.to_string())).collect::<Vec<_>>();
    let mixed = [t(&["Total", "Marzo", "Enero ", "anual"]), vec![Item::Empty, Item::Num(3.)]].concat();
    let texts: Vec<String> = crate::pivot::pivot_names::sorted(mixed, true).iter().map(Item::key).collect();
    assert_eq!(texts, ["3", "enero ", "marzo", "anual", "total", ""]);
    // A word of another language is not of a list, all of them are.
    let keys = |v: &[&str]| crate::pivot::pivot_names::sorted(t(v), true).iter().map(Item::text).collect::<Vec<_>>();
    assert_eq!(keys(&["Carl", "Fr", "Ana"]), ["Ana", "Carl", "Fr"]);
    assert_eq!(keys(&["April", "January", "March"]), ["January", "March", "April"]);
}

#[test]
fn subtotals_of_their_own() {
    let (mut l, mut e) = workbook(SALES);
    let mut d = def(&[0, 1], &[]);
    d.values.truncate(1);
    d.form.shape = Shape::Outline;
    d.subtotals.insert(0, vec![Function::Average, Function::Max]);
    assert_eq!(rows(&l, &d)[5..10], ["Norte||", "|Peras|11", "|Uvas|5", "Norte Promedio||5,333333333", "Norte Máx.||10"]);
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
    let x = part(&mut e);
    assert!(x.contains(" defaultSubtotal=\"0\" avgSubtotal=\"1\" maxSubtotal=\"1\"") && x.contains("<item t=\"avg\"/><item t=\"max\"/>") && x.contains("<i t=\"avg\">"), "{x}");
    let (mut l2, mut e2) = reread(&mut e, &l);
    assert_eq!(e2.read_pivot(&l2, 0, 0).unwrap(), d);
    d.form.shape = Shape::Compact;
    e2.change_pivot(&mut l2, 0, 0, &d).unwrap();
    assert_eq!(e2.read_pivot(&l2, 0, 0).unwrap(), d);
}

/// What the file says of a part of the table goes with it, if that part is still in its place.
#[test]
fn formats_of_the_parts() {
    let (mut l, mut e) = workbook(SALES);
    e.create_pivot(&mut l, &def(&[0, 1], &[]), Target::Cell(0, 0, 6)).unwrap();
    // Of the item «Norte» (1), of the second value, of the whole table, and of the product «Uvas» (2).
    let area = |f: u32, x: u32| format!("<pivotArea dataOnly=\"0\" fieldPosition=\"0\"><references count=\"1\"><reference field=\"{f}\" count=\"1\"><x v=\"{x}\"/></reference></references></pivotArea>");
    let formats = format!("<formats count=\"4\"><format dxfId=\"0\">{}</format><format dxfId=\"1\">{}</format><format dxfId=\"2\"><pivotArea type=\"all\"/></format><format dxfId=\"3\">{}</format></formats><conditionalFormats count=\"1\"><conditionalFormat priority=\"1\"><pivotAreas count=\"2\">{0}{2}</pivotAreas></conditionalFormat></conditionalFormats>", area(0, 1), area(4_294_967_294, 1), area(1, 2));
    let (mut l, mut e) = altered(&mut e, &l, |x| x.replacen("<pivotTableStyleInfo", &format!("{formats}<pivotTableStyleInfo"), 1).replacen("<pivotField axis", "<pivotField includeNewItemsInFilter=\"1\" axis", 1));
    let mut d = e.read_pivot(&l, 0, 0).unwrap();
    // Another form: all of them stay as they were.
    d.form.shape = Shape::Compact;
    assert!(e.change_pivot(&mut l, 0, 0, &d).unwrap().is_empty());
    assert!(part(&mut e).contains(&formats), "{}", part(&mut e));
    // «Este» goes away, the values change places and the product goes to the columns.
    e.write(&mut l, 0, vec![(4, 0, "Sur".into())]).unwrap();
    d.values.swap(0, 1);
    (d.rows, d.columns) = (vec![0], vec![1]);
    assert_eq!(e.change_pivot(&mut l, 0, 0, &d).unwrap().len(), 1);
    let x = part(&mut e);
    let left = |f: u32, v: &str| area(f, 0).replace("<x v=\"0\"/>", &format!("<x v=\"{v}\"/>"));
    assert!(x.contains(&format!("<formats count=\"3\"><format dxfId=\"0\">{}</format><format dxfId=\"1\">{}</format><format dxfId=\"2\"><pivotArea type=\"all\"/></format></formats>", left(0, "0"), left(4_294_967_294, "0"))), "{x}");
    assert!(x.contains(&format!("<pivotAreas count=\"1\">{}</pivotAreas>", left(0, "0"))) && x.contains("includeNewItemsInFilter=\"1\""), "{x}");
    e.undo(&mut l, false).unwrap();
    assert!(part(&mut e).contains(&formats));
}

/// A table whose source is called by its name goes on calling it so, and grows with it.
#[test]
fn source_by_its_name() {
    let (mut l, mut e) = workbook(SALES);
    e.create_pivot(&mut l, &def(&[0], &[]), Target::Cell(0, 0, 6)).unwrap();
    const CACHE: &str = "xl/pivotCache/pivotCacheDefinition1.xml";
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(q.part(CACHE).unwrap()).unwrap().replacen("ref=\"A1:D7\" sheet=\"Datos\"", "name=\"Ventas\"", 1);
    q.set(CACHE, x.into_bytes());
    let w = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap().replacen("<pivotCaches>", "<definedNames><definedName name=\"Ventas\">Datos!$A$1:$D$7</definedName></definedNames><pivotCaches>", 1);
    q.set("xl/workbook.xml", w.into_bytes());
    let b = q.write().unwrap();
    let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let cache = |e: &mut Editor| String::from_utf8(e.package.part(CACHE).unwrap()).unwrap();
    let mut d = e.read_pivot(&l, 0, 0).unwrap();
    d.form.shape = Shape::Compact;
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert!(cache(&mut e).contains("<worksheetSource name=\"Ventas\"/>"), "{}", cache(&mut e));
    d.origin.f1 -= 1;
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert!(cache(&mut e).contains("ref=\"A1:D6\""));
}

/// A chart of a table has neither the totals of its values nor their subtotals, wherever they are.
#[test]
fn charts_with_the_values_in_the_rows() {
    let (mut l, mut e) = workbook(SALES);
    e.create_pivot(&mut l, &def(&[0], &[]), Target::Cell(0, 0, 6)).unwrap();
    let k = e.insert_pivot_chart(&mut l, 0, 0, 0).unwrap();
    let mut plotted = |rows: &[usize], columns: &[usize], on_rows: bool, position: usize| {
        let mut d = def(rows, columns);
        d.place_values(on_rows, position);
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        let g = l.drawn_chart(l.sheets[0].chart(k).unwrap(), 0);
        g.series().map(|s| s.values.iter().flatten().sum::<f64>()).collect::<Vec<_>>()
    };
    assert_eq!(plotted(&[0], &[], false, 9), [46., 5.]);
    assert_eq!(plotted(&[0], &[], true, 9), [51.]);
    assert_eq!(plotted(&[0, 1], &[], true, 0), [51.]);
    assert_eq!(plotted(&[1], &[0], true, 9).iter().sum::<f64>(), 51.);
    assert_eq!(plotted(&[1], &[0], false, 0).iter().sum::<f64>(), 51.);
    assert_eq!(plotted(&[], &[1, 0], false, 1).iter().sum::<f64>(), 51.);
}

/// Each point says all it is of, and each series, in every form of the table.
#[test]
fn levels_of_the_points_of_a_chart() {
    use crate::pivot::Shape;
    let (mut l, mut e) = workbook(&["Zone;Month;Fruit;Sales", "North;Jan;Pears;1", "North;Feb;Kiwis;2", "South;Jan;Pears;4", "South;Feb;Kiwis;8", "South;Feb;Pears;16"]);
    let mut d = crate::pivot::Definition::fresh(0, Range::read("A1:D6").unwrap());
    let (sum, count) = (Data::new(3, Function::Sum), Data::new(3, Function::Count));
    (d.rows, d.columns, d.values) = (vec![0, 1], vec![], vec![sum.clone(), count.clone()]);
    d.place_values(true, 9);
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
    let o = e.insert_pivot_chart(&mut l, 0, 0, 0).unwrap();
    // Each series: its name, and its points with all their labels and their value.
    let said = |g: &ooxml::chart::Chart| -> Vec<(String, Vec<String>)> {
        let of = |s: &ooxml::chart::Series| {
            let mut last = vec![String::new(); s.levels.len()];
            (0..s.values.len())
                .map(|i| {
                    let mut t = vec![];
                    for (k, v) in s.levels.iter().enumerate().rev() {
                        if !v[i].is_empty() {
                            last[k] = v[i].clone();
                        }
                        t.push(last[k].clone());
                    }
                    format!("{}/{}={}", t.join("/"), s.categories[i], s.values[i].unwrap_or(-1.))
                })
                .collect()
        };
        g.series().map(|s| (s.name.clone(), of(s))).collect()
    };
    let read = |e: &mut Editor, l: &Workbook| {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        let part = q.names().find(|n| n.starts_with("xl/charts/chart")).unwrap().to_string();
        // What other programs see without looking at the table.
        let kept = ooxml::chart::read(&ooxml::xml::Node::read_chart(&q.part(&part).unwrap()).unwrap(), &l.styles.theme);
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (said(&kept), said(&l.drawn_chart(l.sheets[0].chart(o).unwrap(), 0)))
    };
    for shape in Shape::ALL {
        for k in 0..8 {
            d.each_form(|f| (f.shape, f.subtotal, f.top, f.repeat, f.blank) = (shape, k & 1 > 0, k & 2 > 0, k & 2 > 0, k & 4 > 0));
            // Both values in the rows, inside and outside.
            (d.rows, d.columns, d.values) = (vec![0, 1], vec![], vec![sum.clone(), count.clone()]);
            for (at, first) in [(9, "North/Jan/Suma de Sales=1"), (0, "Suma de Sales/North/Jan=1"), (1, "North/Suma de Sales/Jan=1")] {
                d.place_values(true, at);
                e.change_pivot(&mut l, 0, 0, &d).unwrap();
                let v = said(&l.drawn_chart(l.sheets[0].chart(o).unwrap(), 0));
                assert_eq!((v.len(), v[0].0.as_str(), v[0].1.len(), v[0].1.contains(&first.to_string())), (1, "Total", 8, true), "{shape:?} {k} {v:?}");
                assert_eq!(v[0].1.iter().filter(|t| t.contains("South") && t.contains("Feb")).count(), 2, "{shape:?} {k} {v:?}");
                assert_eq!(read(&mut e, &l), (v.clone(), v), "{shape:?} {k}");
            }
            // Fields and values in the columns.
            (d.rows, d.columns) = (vec![1], vec![0, 2]);
            d.place_values(false, 9);
            e.change_pivot(&mut l, 0, 0, &d).unwrap();
            let v = said(&l.drawn_chart(l.sheets[0].chart(o).unwrap(), 0));
            let names: Vec<&str> = v.iter().map(|x| x.0.as_str()).collect();
            assert_eq!((names.len(), names[0], names[7]), (8, "North - Kiwis - Suma de Sales", "South - Pears - Cuenta de Sales"), "{shape:?} {k} {names:?}");
            assert_eq!(v[6].1, ["/Jan=4", "/Feb=16"]);
            assert_eq!(read(&mut e, &l), (v.clone(), v), "{shape:?} {k}");
        }
    }
    // Folded, it is one point with only its own name.
    d.each_form(|f| (f.shape, f.subtotal, f.top, f.repeat, f.blank) = (Shape::Compact, true, true, false, false));
    (d.rows, d.columns, d.values) = (vec![0, 1], vec![], vec![sum]);
    d.collapsed.insert(0, ["north".to_string()].into());
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    let v = said(&l.drawn_chart(l.sheets[0].chart(o).unwrap(), 0));
    assert_eq!(v, [("Suma de Sales".to_string(), vec!["North/=3".to_string(), "South/Jan=4".into(), "South/Feb=24".into()])]);
    e.undo(&mut l, false);
    assert_eq!(l.drawn_chart(l.sheets[0].chart(o).unwrap(), 0).series().count(), 8);
}

/// In an ODS nothing says which rows are subtotals: a chart does not draw them either once it is read.
#[test]
fn a_chart_in_an_ods_draws_only_the_data() {
    let points = |l: &Workbook| {
        let g = l.drawn_chart(l.sheets[0].charts().next().unwrap().1, 0);
        g.series().map(|s| (s.name.clone(), s.categories.clone(), s.levels.clone(), s.values.clone())).collect::<Vec<_>>()
    };
    for shape in Shape::ALL {
        for k in 0..32 {
            let (mut l, mut e) = workbook(SALES);
            let mut d = def(&[0, 1], &[]);
            d.values.truncate(1);
            d.form = Form { shape, subtotal: k & 1 > 0, top: k & 2 > 0, repeat: k & 4 > 0, blank: k & 8 > 0 };
            if k & 16 > 0 {
                d.collapsed.insert(0, ["norte".to_string()].into());
            }
            let (j, _) = e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
            e.insert_pivot_chart(&mut l, 0, j, 0).unwrap();
            let was = points(&l);
            assert!(was[0].3.iter().all(Option::is_some));
            let ods = odf::sheets::from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes;
            let xlsx = odf::sheets::to_xlsx(&ods).unwrap().bytes;
            let mut m = Workbook::from_package(&mut ooxml::Package::from_bytes(xlsx.clone()).unwrap(), &mut |_| {}).unwrap();
            assert_eq!(points(&m), was, "{:?} {k}", d.form);
            // It is still of its table, and follows it.
            let mut e = Editor::new(xlsx, false).unwrap();
            e.refresh_pivot(&mut m, 0, 0).unwrap();
            assert_eq!(points(&m), was, "{:?} {k}", d.form);
            assert!(!part(&mut e).contains(" lines=\""));
        }
    }
}

/// A pivot table made of a whole table is of it by its name, so the rows that it gets count, and its line of totals does
/// not. One that a file has by its cells says that there are rows left out.
#[test]
fn of_a_table_that_grows() {
    let (mut l, mut e) = workbook(SALES);
    e.create_table(&mut l, 0, Range::read("A1:D7").unwrap(), true, None).unwrap();
    let name = l.sheets[0].tables[0].name.clone();
    assert_eq!(crate::pivot::source_at(&l.sheets[0], Range::single(2, 1)), Range::read("A1:D7"));
    assert_eq!(crate::pivot::source_at(&l.sheets[0], Range::single(9, 1)), None);
    e.create_pivot(&mut l, &def(&[0], &[]), Target::Cell(0, 0, 6)).unwrap();
    const CACHE: &str = "xl/pivotCache/pivotCacheDefinition1.xml";
    let cache = |e: &mut Editor| String::from_utf8(e.package.part(CACHE).unwrap()).unwrap();
    assert!(cache(&mut e).contains(&format!("<worksheetSource name=\"{name}\"/>")), "{}", cache(&mut e));
    let total = |l: &Workbook| {
        let r = l.sheets[0].pivots[0];
        l.visible(&l.sheets[0], r.f1, r.c1 - 1).parse::<f64>().unwrap()
    };
    let was = total(&l);
    let row = |f: u32| ["Oeste", "Kiwis", "1000", "1"].iter().enumerate().map(|(c, t)| (f, c as u32, t.to_string())).collect::<Vec<_>>();
    e.write(&mut l, 0, row(7)).unwrap();
    assert_eq!(l.sheets[0].tables[0].range, Range::read("A1:D8").unwrap());
    e.refresh_pivot(&mut l, 0, 0).unwrap();
    assert_eq!(total(&l), was + 1000.);
    let x = crate::TableSettings { totals: true, ..crate::TableSettings::of(&l.sheets[0].tables[0]) };
    e.set_table(&mut l, 0, 0, &x).unwrap();
    e.refresh_pivot(&mut l, 0, 0).unwrap();
    assert_eq!(total(&l), was + 1000.);
    assert_eq!(e.read_pivot(&l, 0, 0).unwrap().origin, Range::read("A1:D8").unwrap());
    assert_eq!(crate::pivot::source_at(&l.sheets[0], Range::single(8, 1)), Range::read("A1:D8"));
    // By its cells, as those saved before.
    let b = {
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let x = String::from_utf8(q.part(CACHE).unwrap()).unwrap().replacen(&format!("name=\"{name}\"/>"), "ref=\"A1:D7\" sheet=\"Datos\"/>", 1);
        q.set(CACHE, x.into_bytes());
        q.write().unwrap()
    };
    let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let mut d = e.read_pivot(&l, 0, 0).unwrap();
    assert_eq!((d.origin, d.rows_below(&l)), (Range::read("A1:D7").unwrap(), 1));
    d.origin.f1 += 1;
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert_eq!(total(&l), was + 1000.);
    assert!(cache(&mut e).contains(&format!("name=\"{name}\"")));
}

/// One that fails when its cells and its part are already written stays as it was, and the others are refreshed.
#[test]
fn one_that_fails_half_way_stays_as_it_was() {
    let (mut l, mut e) = workbook(SALES);
    e.create_pivot(&mut l, &def(&[0], &[]), Target::Cell(0, 0, 6)).unwrap();
    e.create_pivot(&mut l, &def(&[0], &[]), Target::Cell(0, 0, 14)).unwrap();
    e.insert_pivot_chart(&mut l, 0, 0, 0).unwrap();
    // Its chart can no longer be read: it is the last thing that is done.
    let chart = e.package.names().find(|n| n.starts_with("xl/charts/chart")).unwrap().to_string();
    e.package.set(&chart, b"<c:chartSpace".to_vec());
    e.write(&mut l, 0, vec![(1, 0, "Nueva".into()), (1, 2, "1000".into())]).unwrap();
    let cells = |l: &Workbook, c: u32| (0..12).map(|f| (c..c + 4).map(|c| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>()).collect::<Vec<_>>();
    let parts = |e: &mut Editor| {
        let mut v: Vec<String> = e.package.names().map(String::from).collect();
        v.sort();
        // Those of the other table do change.
        v.into_iter().filter(|n| !n.contains("/pivotTable2") && !n.contains("/pivottable2") && !n.contains("efinition2") && !n.contains("ecords2")).map(|n| (e.package.part(&n).unwrap(), n)).filter(|x| x.1.contains("pivot") || x.1.contains("chart")).collect::<Vec<_>>()
    };
    let (was, other, files, at) = (cells(&l, 6), cells(&l, 14), parts(&mut e), l.sheets[0].pivots[0]);
    assert!(files.len() >= 3, "{}", files.len());
    let r = e.refresh_pivots(&mut l);
    assert_eq!((r.done, r.failed.is_some()), (1, true));
    assert_eq!((cells(&l, 6), l.sheets[0].pivots[0]), (was, at));
    assert!(parts(&mut e) == files);
    assert_ne!(cells(&l, 14), other);
    // It is one step to undo.
    e.undo(&mut l, false);
    assert_eq!(cells(&l, 14), other);
}
