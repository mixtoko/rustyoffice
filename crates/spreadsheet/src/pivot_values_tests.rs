use super::*;
use crate::pivot::{compute, tests::workbook};
use crate::{edit::Editor, Range, Target};
use ooxml::Package;

const SOLD: &[&str] = &["Zona;Fruta;Uds", "Norte;Pera;10", "Norte;Uva;30", "Sur;Pera;40", "Sur;Kiwi;20", "Este;Uva;60", "Oeste;Kiwi;40"];
const TABLE: &str = "xl/pivotTables/pivotTable1.xml";

fn def() -> Definition {
    let mut d = Definition::fresh(0, Range::read("A1:C7").unwrap());
    d.rows = vec![0];
    d.values = vec![Data::new(2, Function::Sum)];
    d
}
fn shown(l: &Workbook) -> Vec<String> {
    let h = &l.sheets[0];
    let r = h.pivots()[0];
    (r.f0..=r.f1).map(|f| (r.c0..=r.c1).map(|c| l.visible(h, f, c).to_string()).collect::<Vec<_>>().join("|")).collect()
}
/// Creates it, saves it and opens it again: the same table and the same definition.
fn round(d: &Definition) -> (Workbook, Editor, String) {
    let (mut l, mut e) = workbook(SOLD);
    e.create_pivot(&mut l, d, Target::Cell(0, 0, 5)).unwrap();
    let b = e.bytes(&l).unwrap();
    testdir::package::check("pivot values", &b);
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut f = Editor::from_package(Package::from_bytes(b).unwrap()).unwrap();
    assert_eq!(&f.read_pivot(&m, 0, 0).unwrap(), d);
    let was = shown(&m);
    let mut m = m;
    f.refresh_pivot(&mut m, 0, 0).unwrap();
    assert_eq!(shown(&m), was);
    (m, f, String::from_utf8(q.part(TABLE).unwrap()).unwrap())
}

#[test]
fn parts_of_the_whole() {
    let mut d = def();
    d.columns = vec![1];
    let show = |s: Show| {
        let mut d = d.clone();
        d.values[0].show = s;
        round(&d)
    };
    let (l, _, x) = show(Show::OfTotal);
    assert_eq!(shown(&l)[2..], ["Este|||30,00%|30,00%", "Norte||5,00%|15,00%|20,00%", "Oeste|20,00%|||20,00%", "Sur|10,00%|20,00%||30,00%", "Total general|30,00%|25,00%|45,00%|100,00%"]);
    assert!(x.contains("<dataField name=\"Suma de Uds\" fld=\"2\" showDataAs=\"percentOfTotal\" baseField=\"0\" baseItem=\"0\" numFmtId=\"10\"/>"), "{x}");
    assert_eq!(shown(&show(Show::OfRow).0)[2..], ["Este|||100,00%|100,00%", "Norte||25,00%|75,00%|100,00%", "Oeste|100,00%|||100,00%", "Sur|33,33%|66,67%||100,00%", "Total general|30,00%|25,00%|45,00%|100,00%"]);
    assert_eq!(shown(&show(Show::OfColumn).0)[2..], ["Este|||66,67%|30,00%", "Norte||20,00%|33,33%|20,00%", "Oeste|66,67%|||20,00%", "Sur|33,33%|80,00%||30,00%", "Total general|100,00%|100,00%|100,00%|100,00%"]);
}

#[test]
fn the_same_value_twice_and_its_own_title() {
    let mut d = def();
    d.values = vec![Data::new(2, Function::Sum), Data { show: Show::OfTotal, ..Data::new(2, Function::Sum) }, Data { name: Some("Parte".into()), format: Some(9), show: Show::OfColumn, ..Data::new(2, Function::Sum) }];
    let (l, mut e, x) = round(&d);
    assert_eq!(shown(&l)[1..4], ["Zona|Suma de Uds|Suma de Uds2|Parte", "Este|60|30,00%|30%", "Norte|40|20,00%|20%"]);
    assert!(x.contains("name=\"Suma de Uds2\"") && x.contains("name=\"Parte\"") && x.contains("numFmtId=\"9\""));
    // Taken away from the middle.
    let mut l = l;
    d.order.insert(0, Order { descending: true, by: Some(2) });
    d.top.insert(0, Top { count: 3, smallest: false, by: 1 });
    d.remove_value(1);
    assert_eq!((d.order[&0].by, d.top.len(), d.values.len()), (Some(1), 0, 2));
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert_eq!(shown(&l)[2], "Este|60|30%");
    e.undo(&mut l, false).unwrap();
    assert_eq!(shown(&l)[2], "Este|60|30,00%|30%");
}

/// The columns that only the rows taken away had go with them, in whatever order they come.
#[test]
fn the_largest_row_leaves_only_its_columns() {
    let mut d = def();
    d.columns = vec![1];
    d.top.insert(0, Top { count: 1, smallest: false, by: 0 });
    for by in [None, Some(0)] {
        d.order.insert(1, Order { descending: true, by });
        let (mut l, mut e) = workbook(&["Zona;Fruta;Uds", "Norte;Pera;10", "Norte;Uva;30", "Sur;Pera;40", "Sur;Kiwi;20", "Sur;Pera;5", "Este;Mora;90"]);
        e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
        assert_eq!(shown(&l)[2..], ["Este|90|90", "Total general|90|90"]);
    }
}

/// A file with the same value thousands of times is refused at once, and the most there may be is quick.
#[test]
fn thousands_of_values() {
    let mut d = def();
    d.values = vec![Data::new(2, Function::Sum); 256];
    let (l, mut e) = workbook(SOLD);
    let t = titles(&l, &d);
    assert_eq!((t[0].as_str(), t[1].as_str(), t[255].as_str()), ("Suma de Uds", "Suma de Uds2", "Suma de Uds256"));
    assert!(compute(&l, &d).is_ok());
    d.values.push(Data::new(2, Function::Sum));
    assert!(compute(&l, &d).unwrap_err().contains("256"));
    assert_eq!(titles(&l, &Definition { values: vec![Data::new(2, Function::Sum); 200_000], ..def() }).len(), 200_000);
    // As a file brings them.
    let mut l = l;
    e.create_pivot(&mut l, &def(), Target::Cell(0, 0, 5)).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(q.part(TABLE).unwrap()).unwrap();
    let one = "<dataField name=\"Suma de Uds\" fld=\"2\" baseField=\"0\" baseItem=\"0\"/>";
    assert!(x.contains(one), "{x}");
    q.set(TABLE, x.replace(one, &one.repeat(50_000)).into_bytes());
    let mut m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut f = Editor::from_package(q).unwrap();
    assert!(f.read_pivot(&m, 0, 0).unwrap_err().contains("más de 256 valores"));
    assert!(f.refresh_pivot(&mut m, 0, 0).is_err());
    // It is seen, and saving keeps it.
    assert_eq!(shown(&m), shown(&l));
    let mut q = Package::from_bytes(f.bytes(&m).unwrap()).unwrap();
    assert!(String::from_utf8(q.part(TABLE).unwrap()).unwrap().matches("<dataField ").count() == 50_000);
}

/// A broken file with many sheets that are the same part: its pivot table, that may be large, is
/// read once for all of them, and not once for each (and again each time it is saved).
#[test]
fn a_large_table_in_many_sheets() {
    let (mut l, mut e) = workbook(SOLD);
    e.create_pivot(&mut l, &def(), Target::Cell(0, 0, 5)).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let x = text(&mut q, TABLE);
    let one = "<dataField name=\"Suma de Uds\" fld=\"2\" baseField=\"0\" baseItem=\"0\"/>";
    q.set(TABLE, x.replace(one, &one.repeat(50_000)).into_bytes());
    let mut open = |book: &str| {
        q.set("xl/workbook.xml", book.as_bytes().to_vec());
        let t = testdir::CpuTimer::start();
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (t.elapsed(), l)
    };
    let book = String::from_utf8(e.package.part("xl/workbook.xml").unwrap()).unwrap();
    let at = book.find("<sheet ").unwrap();
    let sheet = &book[at..at + book[at..].find("/>").unwrap() + 2];
    let (alone, _) = open(&book);
    let (many, l) = open(&book.replace(sheet, &sheet.repeat(200)));
    let whole: Vec<_> = l.sheets.iter().filter(|h| !h.truncated).collect();
    assert_eq!((l.sheets.len(), whole.len()), (200, 1 + ooxml::Repeats::MAX));
    assert!(whole.iter().all(|h| h.pivots() == whole[0].pivots() && h.pivots().len() == 1 && h.pivot_parts == whole[0].pivot_parts));
    assert!(many < alone * 5, "{many:?}, and {alone:?} with one sheet");
}

#[test]
fn sorted_by_value_and_backwards() {
    let mut d = def();
    d.order.insert(0, Order { descending: true, by: Some(0) });
    let (l, _, x) = round(&d);
    // Norte and Oeste tie: by their names.
    assert_eq!(shown(&l)[1..], ["Este|60", "Sur|60", "Norte|40", "Oeste|40", "Total general|200"]);
    assert!(x.contains("sortType=\"descending\"") && x.contains("</items><autoSortScope><pivotArea dataOnly=\"0\" outline=\"0\" fieldPosition=\"0\"><references count=\"1\"><reference field=\"4294967294\" count=\"1\" selected=\"0\"><x v=\"0\"/>"), "{x}");
    d.order.insert(0, Order { descending: true, by: None });
    let (l, _, x) = round(&d);
    assert_eq!(shown(&l)[1..5], ["Sur|60", "Oeste|40", "Norte|40", "Este|60"]);
    assert!(x.contains("<item x=\"3\"/><item x=\"2\"/><item x=\"1\"/><item x=\"0\"/>") && !x.contains("autoSortScope"));
    // Inside another field, and the columns.
    d.order.clear();
    d.rows = vec![0, 1];
    d.form.subtotal = false;
    d.order.insert(1, Order { descending: true, by: Some(0) });
    assert_eq!(shown(&round(&d).0)[1..], ["Este|Uva|60", "Norte|Uva|30", "|Pera|10", "Oeste|Kiwi|40", "Sur|Pera|40", "|Kiwi|20", "Total general||200"]);
    (d.rows, d.columns) = (vec![0], vec![1]);
    assert_eq!(shown(&round(&d).0)[1], "Zona|Uva|Kiwi|Pera|Total general");
}

#[test]
fn only_the_biggest() {
    let mut d = def();
    d.top.insert(0, Top { count: 1, smallest: false, by: 0 });
    let (l, _, x) = round(&d);
    // Those that tie go in.
    assert_eq!(shown(&l)[1..], ["Este|60", "Sur|60", "Total general|120"]);
    assert!(x.contains("<filters count=\"1\"><filter fld=\"0\" type=\"count\" evalOrder=\"-1\" id=\"1\" iMeasureFld=\"0\"><autoFilter ref=\"A1\"><filterColumn colId=\"0\"><top10 val=\"1\" filterVal=\"1\"/></filterColumn></autoFilter></filter></filters></pivotTableDefinition>"), "{x}");
    // With columns that are left without data, and what the parts are of.
    d.columns = vec![1];
    d.top.insert(0, Top { count: 2, smallest: true, by: 0 });
    d.values[0].show = Show::OfTotal;
    assert_eq!(shown(&round(&d).0)[1..], ["Zona|Kiwi|Pera|Uva|Total general", "Norte||12,50%|37,50%|50,00%", "Oeste|50,00%|||50,00%", "Total general|50,00%|12,50%|37,50%|100,00%"]);
    // More than there are.
    d.top.insert(0, Top { count: 4_000_000_000, smallest: false, by: 0 });
    assert_eq!(shown(&round(&d).0).len(), 7);
}

/// `VALORES=dir cargo test -p spreadsheet values_for_other_apps -- --ignored`: a table of each kind
/// in a file, to open them with other programs.
#[test]
#[ignore]
fn values_for_other_apps() {
    let mut rows = vec!["Zona;Fruta;Uds".to_string()];
    for i in 0..60u32 {
        let x = i.wrapping_mul(2_654_435_761) % 1009;
        rows.push(format!("{};{};{}", ["Norte", "Sur", "Este", "Oeste", "Centro"][(x % 5) as usize], ["Pera", "Uva", "Kiwi", "Mora"][(x % 4) as usize], x % 97 + 1));
    }
    let make = |name: &str, change: &dyn Fn(&mut Definition)| {
        let (mut l, mut e) = workbook(&rows.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        let mut d = Definition::fresh(0, Range::read("A1:C61").unwrap());
        (d.rows, d.columns, d.values) = (vec![0], vec![1], vec![Data::new(2, Function::Sum)]);
        change(&mut d);
        e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
        std::fs::write(std::path::Path::new(&std::env::var("VALORES").unwrap()).join(format!("{name}.xlsx")), e.bytes(&l).unwrap()).unwrap();
    };
    make("total", &|d| d.values[0].show = Show::OfTotal);
    make("row", &|d| d.values[0].show = Show::OfRow);
    make("column", &|d| d.values[0].show = Show::OfColumn);
    make("nested", &|d| {
        (d.rows, d.columns) = (vec![0, 1], vec![]);
        d.values.push(Data { show: Show::OfColumn, ..Data::new(2, Function::Sum) });
    });
    make("average", &|d| d.values[0] = Data { show: Show::OfTotal, ..Data::new(2, Function::Average) });
    make("sorted", &|d| {
        d.order.insert(0, Order { descending: true, by: Some(0) });
        d.order.insert(1, Order { descending: true, by: None });
    });
    make("top", &|d| {
        d.top.insert(0, Top { count: 2, smallest: false, by: 0 });
        d.order.insert(0, Order { descending: true, by: Some(0) });
    });
    make("top_nested", &|d| {
        (d.rows, d.columns) = (vec![0, 1], vec![]);
        d.top.insert(1, Top { count: 2, smallest: true, by: 0 });
    });
    make("top_part", &|d| {
        d.values[0].show = Show::OfTotal;
        d.top.insert(0, Top { count: 2, smallest: false, by: 0 });
    });
    make("no_rows", &|d| d.total_rows = false);
    make("no_columns", &|d| d.total_columns = false);
}

#[test]
fn what_a_file_brings() {
    let (mut l, mut e) = workbook(SOLD);
    let mut d = def();
    d.top.insert(0, Top { count: 2, smallest: false, by: 0 });
    d.order.insert(0, Order { descending: true, by: Some(0) });
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    let b = e.bytes(&l).unwrap();
    let with = |a: &str, z: &str| {
        let mut q = Package::from_bytes(b.clone()).unwrap();
        let t = String::from_utf8(q.part(TABLE).unwrap()).unwrap();
        assert!(t.contains(a), "{a}");
        q.set(TABLE, t.replace(a, z).into_bytes());
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        Editor::from_package(q).unwrap().read_pivot(&l, 0, 0)
    };
    // As Excel 2003 said it.
    let mut old = d.clone();
    old.top.insert(0, Top { count: 5, smallest: true, by: 0 });
    let own = "<filters count=\"1\">";
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let t = String::from_utf8(q.part(TABLE).unwrap()).unwrap();
    let (a, z) = (t.find(own).unwrap(), t.find("</filters>").unwrap() + 10);
    let t = format!("{}{}", &t[..a], &t[z..]).replace(" sortType=", " autoShow=\"1\" topAutoShow=\"0\" itemPageCount=\"5\" rankBy=\"0\" sortType=");
    q.set(TABLE, t.into_bytes());
    assert_eq!(Editor::from_package(q).unwrap().read_pivot(&l, 0, 0).unwrap(), old);
    // What is not computed here is told, instead of being lost.
    for (a, z) in [
        ("type=\"count\"", "type=\"percent\""),
        ("type=\"count\"", "type=\"valueGreaterThan\""),
        ("val=\"2\"", "val=\"NaN\""),
        ("iMeasureFld=\"0\"", "iMeasureFld=\"7\""),
        ("filter fld=\"0\"", "filter fld=\"9\""),
        ("<x v=\"0\"/>", "<x v=\"3\"/>"),
        ("<x v=\"0\"/></reference>", "<x v=\"0\"/></reference><reference field=\"1\" count=\"1\"><x v=\"0\"/></reference>"),
        (" fld=\"2\"", " fld=\"2\" showDataAs=\"runTotal\""),
        (" fld=\"2\"", " fld=\"99\""),
    ] {
        let r = with(a, z);
        assert!(r.as_ref().is_err_and(|m| m.contains("no se puede rehacer")), "{a} {z}: {r:?}");
    }
}
