//! Pivot tables between ODS and XLSX, both written by LibreOffice (`fixtures/pivots.py`) and by
//! RustyCalc.
use super::tests::workbook;
use super::{from_xlsx, to_xlsx};
use ooxml::Package;
use spreadsheet::edit::Editor;
use spreadsheet::pivot::{Data, Definition, Function};
use spreadsheet::{Range, Target};

const ODS: &[u8] = include_bytes!("../../tests/fixtures/pivots.ods");
const XLSX: &[u8] = include_bytes!("../../tests/fixtures/pivots.xlsx");

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
fn tables(ods: &[u8]) -> String {
    let c = part(ods, "content.xml");
    let i = c.find("<table:data-pilot-tables>").expect("pivot tables");
    c[i..].split("</table:data-pilot-tables>").next().unwrap().to_string()
}

#[test]
fn from_libreoffice_to_the_engine() {
    let x = to_xlsx(ODS).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    let mut l = workbook(&x.bytes);
    let mut e = Editor::new(x.bytes, false).unwrap();
    let mut at: Vec<(String, usize)> = l.sheets[1].pivots().iter().enumerate().map(|(i, r)| (r.a1(), i)).collect();
    at.sort();
    assert_eq!(at.iter().map(|a| a.0.as_str()).collect::<Vec<_>>(), ["A41:F54", "A4:D18", "G3:J9", "G43:H56"]);
    let (averages, regions, shares, months) = (at[0].1, at[1].1, at[2].1, at[3].1);
    let d = e.read_pivot(&l, 1, regions).unwrap();
    assert_eq!((d.rows, d.columns, d.filters), (vec![0, 1], vec![], vec![2]));
    // With the titles it had.
    let named = |f, k, n: &str| Data { name: Some(n.into()), ..Data::new(f, k) };
    assert_eq!(d.values, [named(4, Function::Count, "Recuento - Units"), named(5, Function::Sum, "Suma - Sales")]);
    assert_eq!((d.hidden[&1].iter().next().unwrap().as_str(), d.hidden[&2].iter().next().unwrap().as_str()), ("figs", "2025"));
    // The parts of each column are the ones LibreOffice computed.
    assert_eq!(e.read_pivot(&l, 1, shares).unwrap().values[0].show, spreadsheet::pivot::Show::OfColumn);
    let numbers = |l: &spreadsheet::Workbook| (4..9).flat_map(|f| (7..10).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[1], f, c).replace('\u{a0}', "")).collect::<Vec<_>>();
    let before = numbers(&l);
    assert!(before.iter().filter(|t| t.contains('%')).count() > 8, "{before:?}");
    e.refresh_pivot(&mut l, 1, shares).unwrap();
    assert_eq!(numbers(&l), before);
    // The months come out as LibreOffice computed them.
    let seen = |l: &spreadsheet::Workbook| (43..56).map(|f| (6..8).map(|c| l.visible(&l.sheets[1], f, c).to_string()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
    let before = seen(&l);
    e.refresh_pivot(&mut l, 1, months).unwrap();
    assert_eq!(seen(&l)[1..12], before[1..12]);
    let d = e.read_pivot(&l, 1, averages).unwrap();
    assert_eq!((d.total_rows, d.total_columns, d.form.subtotal), (false, true, false));
    e.refresh_pivot(&mut l, 1, averages).unwrap();
    // Figs and North in 2024, as LibreOffice computed it.
    let h = &l.sheets[1];
    let shown: Vec<String> = (0..6).map(|c| l.visible(h, 43, c).to_string()).collect();
    assert_eq!(shown[1..3], ["North", "28.5"].map(|s| s.replace('.', if shown[2].contains(',') { "," } else { "." })), "{shown:?}");
}

#[test]
fn round_trip_of_an_ods() {
    let x = to_xlsx(ODS).unwrap().bytes;
    let cache = part(&x, "xl/pivotCache/pivotCacheDefinition3.xml");
    assert!(cache.contains("<fieldGroup base=\"3\"><rangePr groupBy=\"months\""), "{cache}");
    let o = from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let t = tables(&o.bytes);
    for s in [
        "table:name=\"By region\" table:target-range-address=\"Pivots.A1:Pivots.D18\" table:buttons=\"Pivots.A1 Pivots.A2 Pivots.A4 Pivots.B4 Pivots.C4\">",
        "<table:source-cell-range table:cell-range-address=\"Data.A1:Data.F25\"/>",
        "table:name=\"Figs\" table:display=\"false\"",
        "table:name=\"2025\" table:display=\"false\"",
        "table:target-range-address=\"Pivots.G1:Pivots.J9\" table:buttons=\"Pivots.G1 Pivots.G4 Pivots.H3\" table:grand-total=\"row\"",
        "<table:data-pilot-field-reference table:type=\"column-percentage\"/>",
        "table:grand-total=\"column\" table:show-filter-button=\"false\"",
        "table:orientation=\"data\" table:used-hierarchy=\"-1\" table:function=\"average\"",
        "<table:data-pilot-groups table:grouped-by=\"months\" table:start=\"auto\" table:end=\"auto\" table:step=\"0\"/>",
    ] {
        assert!(t.contains(s), "{s}\n{t}");
    }
    // The second time nothing changes.
    assert_eq!(t, tables(&from_xlsx(&to_xlsx(&o.bytes).unwrap().bytes).unwrap().bytes));
}

#[test]
fn from_an_xlsx_of_libreoffice() {
    let o = from_xlsx(XLSX).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let t = tables(&o.bytes);
    assert_eq!(t.matches("<table:data-pilot-table ").count(), 4);
    assert!(t.contains("table:target-range-address=\"Pivots.A2:Pivots.D18\""), "{t}");
    assert!(t.contains("table:grouped-by=\"months\""), "{t}");
}

#[test]
fn ours_through_ods() {
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Region;Fruit;Sales", "North;Pears;10", "South;Pears;20", "North;Kiwis;5", ";Kiwis;1"];
    let cells = rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, cells).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:C5").unwrap());
    d.rows = vec![0, 1];
    d.values = vec![Data::new(2, Function::Sum), Data::new(2, Function::Max)];
    d.collapsed.insert(0, ["north".to_string()].into());
    d.hidden.insert(1, ["pears".to_string()].into());
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let x = e.bytes(&l).unwrap();
    let o = from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let back = to_xlsx(&o.bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    let l2 = workbook(&back.bytes);
    assert_eq!(l2.sheets[1].pivots(), l.sheets[1].pivots());
    let mut e2 = Editor::new(back.bytes, false).unwrap();
    assert_eq!(e2.read_pivot(&l2, 1, 0).unwrap(), d);
}

/// Dates and numbers in groups go to ODF and come back, with what is hidden in them.
#[test]
fn groups_through_ods() {
    use ooxml::groups::Unit::*;
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Fecha;Edad;Uds", "05/11/2024;18;1", "20/12/2024;25;2", "03/01/2025;30;4", "31/03/2025;61;8", ";70;16"];
    let cells = rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, cells).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:C6").unwrap());
    d.rows = vec![0];
    d.columns = vec![1];
    d.values = vec![Data::new(2, Function::Sum)];
    d.group_dates(&l, 0, &[Months, Quarters, Years].into(), None, None, 1.).unwrap();
    d.group_numbers(&l, 1, Some(20.), Some(60.), 20.).unwrap();
    d.hidden.insert(0, ["ene".to_string()].into());
    d.hidden.insert(3, ["".to_string()].into());
    d.hidden.insert(4, ["2024".to_string()].into());
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let shown = |l: &spreadsheet::Workbook| (0..8).map(|f| (0..8).map(|c| l.visible(&l.sheets[1], f, c).to_string()).collect::<Vec<_>>().join("|")).collect::<Vec<_>>();
    let x = e.bytes(&l).unwrap();
    let o = from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let back = to_xlsx(&o.bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    testdir::package::check("groups through ods", &back.bytes);
    let mut l2 = workbook(&back.bytes);
    let mut e2 = Editor::new(back.bytes, false).unwrap();
    // The fields that are only groups come in the order of the rows.
    let same = |r: &Definition| {
        assert_eq!((&r.rows, r.extra[0].name.as_str(), &r.extra[0].by, &r.extra[1].by, &r.grouped), (&vec![3, 4, 0], "Años", &d.extra[1].by, &d.extra[0].by, &d.grouped));
        assert_eq!((&r.hidden[&0], &r.hidden[&3], &r.hidden[&4]), (&d.hidden[&0], &d.hidden[&4], &d.hidden[&3]));
    };
    same(&e2.read_pivot(&l2, 1, 0).unwrap());
    e2.refresh_pivot(&mut l2, 1, 0).unwrap();
    assert_eq!(shown(&l2), shown(&l));
    // Hidden by whom has its months in another language.
    let mut q = Package::from_bytes(o.bytes).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(c.contains("table:name=\"ene\" table:display=\"false\""), "{c}");
    q.set("content.xml", c.replace("table:name=\"ene\"", "table:name=\"Jan\"").into_bytes());
    let b = to_xlsx(&q.write().unwrap()).unwrap().bytes;
    same(&Editor::new(b, false).unwrap().read_pivot(&l2, 1, 0).unwrap());
}

/// Parts of the total, the order and the biggest ones go to ODS and come back.
#[test]
fn values_through_ods() {
    use spreadsheet::pivot::{Order, Show, Top};
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Zona;Fruta;Uds", "Norte;Pera;10", "Norte;Uva;30", "Sur;Pera;40", "Sur;Kiwi;20", "Este;Uva;60", "Oeste;Kiwi;5"];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:C7").unwrap());
    (d.rows, d.columns) = (vec![0], vec![1]);
    d.values = vec![Data::new(2, Function::Sum), Data { show: Show::OfColumn, name: Some("Parte".into()), ..Data::new(2, Function::Sum) }];
    d.order.insert(0, Order { descending: true, by: Some(1) });
    d.order.insert(1, Order { descending: true, by: None });
    d.top.insert(0, Top { count: 2, smallest: true, by: 0 });
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let shown = |l: &spreadsheet::Workbook| (0..8).map(|f| (0..9).map(|c| l.visible(&l.sheets[1], f, c).to_string()).collect::<Vec<_>>().join("|")).collect::<Vec<_>>();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let t = tables(&o.bytes);
    assert!(t.contains("<table:data-pilot-display-info table:enabled=\"true\" table:member-count=\"2\" table:display-member-mode=\"from-bottom\" table:data-field=\"Uds\"/><table:data-pilot-sort-info table:order=\"descending\" table:sort-mode=\"data\" table:data-field=\"Parte\"/>"), "{t}");
    let back = to_xlsx(&o.bytes).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    testdir::package::check("values through ods", &back.bytes);
    let mut l2 = workbook(&back.bytes);
    let mut e2 = Editor::new(back.bytes, false).unwrap();
    assert_eq!(e2.read_pivot(&l2, 1, 0).unwrap(), d);
    e2.refresh_pivot(&mut l2, 1, 0).unwrap();
    assert_eq!(shown(&l2), shown(&l));
}

/// A thousand fields in a hundred thousand groups each, many tables of them, and names that no
/// month has.
#[test]
fn too_many_groups_in_an_ods() {
    let groups = "<table:data-pilot-groups table:start=\"1\" table:end=\"99999\" table:step=\"1\"/>";
    let field = |c: usize, inside: &str| format!("<table:data-pilot-field table:source-field-name=\"c{c}\" table:orientation=\"{}\" table:function=\"auto\"><table:data-pilot-level>{inside}</table:data-pilot-level>{groups}</table:data-pilot-field>", if c == 0 { "row" } else { "hidden" });
    let table = |fields: &str| format!("<table:data-pilot-table table:name=\"p\" table:target-range-address=\"H.A9:H.B12\"><table:source-cell-range table:cell-range-address=\"H.A1:H.ALL3\"/>{fields}</table:data-pilot-table>");
    let row = |f: usize| format!("<table:table-row>{}</table:table-row>", (0..1000).map(|c| if f == 0 { format!("<table:table-cell office:value-type=\"string\"><text:p>c{c}</text:p></table:table-cell>") } else { format!("<table:table-cell office:value-type=\"float\" office:value=\"{}\"/>", f * 40_000) }).collect::<String>());
    let ods = |tables: &str| {
        let b = from_xlsx(&spreadsheet::blank::template("H").write().unwrap()).unwrap().bytes;
        let mut q = Package::from_bytes(b).unwrap();
        let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
        let (a, z) = (c.find("<table:table ").unwrap(), c.rfind("</office:spreadsheet>").unwrap());
        let c = format!("{}<table:table table:name=\"H\">{}{}{}</table:table><table:data-pilot-tables>{tables}</table:data-pilot-tables>{}", &c[..a], row(0), row(1), row(2), &c[z..]);
        q.set("content.xml", c.into_bytes());
        q.write().unwrap()
    };
    let wide: String = (0..1000).map(|c| field(c, "")).collect();
    let t = testdir::CpuTimer::start();
    let x = to_xlsx(&ods(&table(&wide))).unwrap();
    assert!(x.warnings.iter().any(|w| w.contains("grupos")), "{:?}", x.warnings);
    // Each table is not much, but all of them are.
    let x = to_xlsx(&ods(&table(&(0..5).map(|c| field(c, "")).collect::<String>()).repeat(300))).unwrap();
    assert!(x.bytes.len() < 60_000_000 && x.warnings.iter().any(|w| w.contains("grupos")), "{} {:?}", x.bytes.len(), x.warnings);
    let took = t.elapsed();
    // Names to look for.
    let names: String = (0..100_000).map(|k| format!("<table:data-pilot-member table:name=\"nadie {k}\" table:display=\"false\"/>")).collect();
    let months = field(0, &format!("<table:data-pilot-members>{names}</table:data-pilot-members>")).replace(groups, "<table:data-pilot-groups table:grouped-by=\"months\" table:start=\"auto\" table:end=\"auto\" table:step=\"0\"/>");
    let t = testdir::CpuTimer::start();
    let x = to_xlsx(&ods(&table(&months))).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    println!("groups {took:?}, names {:?}", t.elapsed());
    assert!(took.as_secs() < 20 && t.elapsed().as_secs() < 10);
}

/// Dates and numbers are called as their cells show them, which is what LibreOffice looks for.
#[test]
fn hidden_dates_and_numbers_through_ods() {
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Fecha;Precio;Uds", "05/11/2024;1,5;1", "20/12/2024;2,25;2", "03/01/2025;2,254;4", "31/03/2025;3;8"];
    let cells = rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, cells).unwrap();
    e.style(&mut l, 0, Range::read("A2:A5").unwrap(), &|_, _| vec![spreadsheet::Restyle::Format("dd/mm/yy".into())]).unwrap();
    e.style(&mut l, 0, Range::read("B2:B5").unwrap(), &|_, _| vec![spreadsheet::Restyle::Format("0.00".into())]).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:C5").unwrap());
    d.rows = vec![0];
    d.columns = vec![1];
    d.values = vec![Data::new(2, Function::Sum)];
    let day = |y, m, d| format!("{}", ooxml::format::series(y, m, d, false).unwrap());
    d.hidden.insert(0, [day(2024, 11, 5)].into());
    d.hidden.insert(1, ["3".to_string(), "2,25".into()].into());
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    assert_eq!(e.read_pivot(&l, 1, 0).unwrap(), d);
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    let mut q = Package::from_bytes(o.bytes.clone()).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(c.contains("table:name=\"05/11/24\" table:display=\"false\"") && c.contains("table:name=\"3,00\" table:display=\"false\""), "{c}");
    // Two that are shown as 2,25 keep all their figures.
    assert!(c.contains("table:name=\"2.25\" table:display=\"false\""), "{c}");
    let back = to_xlsx(&o.bytes).unwrap().bytes;
    let l = workbook(&back);
    assert_eq!(Editor::new(back, false).unwrap().read_pivot(&l, 1, 0).unwrap().hidden, d.hidden);
}

/// `GRUPOS=dir`: the workbooks of `groups_for_other_apps`, as ODS.
#[test]
#[ignore]
fn groups_for_other_apps() {
    let Ok(folder) = std::env::var("GRUPOS") else {
        return eprintln!("nothing written: GRUPOS has to be a folder with workbooks in XLSX");
    };
    for f in std::fs::read_dir(folder).unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|x| x == "xlsx")) {
        std::fs::write(f.with_extension("ods"), from_xlsx(&std::fs::read(&f).unwrap()).unwrap().bytes).unwrap();
    }
}

/// Groups made by hand, over a field that is not in the table itself.
#[test]
fn groups_by_hand() {
    let fods = r#"<?xml version="1.0"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:mimetype="application/vnd.oasis.opendocument.spreadsheet"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row><table:table-cell office:value-type="string"><text:p>City</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>N</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>Rome</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="1"/></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>Oslo</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="2"/></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>Turin</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="25"/></table:table-row></table:table><table:data-pilot-tables><table:data-pilot-table table:name="P" table:target-range-address="S.E1:S.F4" table:show-filter-button="false"><table:source-cell-range table:cell-range-address="S.A1:S.B4"/><table:data-pilot-field table:source-field-name="City2" table:orientation="row"><table:data-pilot-level/><table:data-pilot-groups table:source-field-name="City"><table:data-pilot-group table:name="Italy"><table:data-pilot-group-member table:name="Rome"/><table:data-pilot-group-member table:name="Turin"/></table:data-pilot-group></table:data-pilot-groups></table:data-pilot-field><table:data-pilot-field table:source-field-name="N" table:orientation="row"><table:data-pilot-level/><table:data-pilot-groups table:start="0" table:end="30" table:step="10"/></table:data-pilot-field><table:data-pilot-field table:source-field-name="N" table:orientation="data" table:function="median"/></table:data-pilot-table></table:data-pilot-tables></office:spreadsheet></office:body></office:document>"#;
    let x = to_xlsx(fods.as_bytes()).unwrap();
    assert_eq!(x.warnings.len(), 1, "{:?}", x.warnings);
    let c = part(&x.bytes, "xl/pivotCache/pivotCacheDefinition1.xml");
    assert!(c.contains("<fieldGroup par=\"2\"/>"), "{c}");
    assert!(c.contains("name=\"City2\" numFmtId=\"0\" databaseField=\"0\"><fieldGroup base=\"0\"><discretePr count=\"3\"><x v=\"1\"/><x v=\"0\"/><x v=\"0\"/></discretePr><groupItems count=\"2\"><s v=\"Italy\"/><s v=\"Oslo\"/>"), "{c}");
    assert!(c.contains("<s v=\"&lt;0\"/><s v=\"0-9\"/><s v=\"10-19\"/><s v=\"20-30\"/>"), "{c}");
    let t = tables(&from_xlsx(&x.bytes).unwrap().bytes);
    assert!(t.contains("<table:data-pilot-groups table:source-field-name=\"City\"><table:data-pilot-group table:name=\"Italy\"><table:data-pilot-group-member table:name=\"Rome\"/><table:data-pilot-group-member table:name=\"Turin\"/></table:data-pilot-group></table:data-pilot-groups>"), "{t}");
    assert!(t.contains("<table:data-pilot-groups table:start=\"0\" table:end=\"30\" table:step=\"10\"/>"), "{t}");
}

#[test]
fn damaged_ones_only_warn() {
    let z = |s: &str, o: &str| {
        let mut p = Package::from_bytes(ODS.to_vec()).unwrap();
        let c = String::from_utf8(p.part("content.xml").unwrap()).unwrap().replace(s, o);
        p.set("content.xml", c.into_bytes());
        to_xlsx(&p.write().unwrap()).unwrap()
    };
    for (a, b) in [("Data.A1:Data.F25", "Gone.A1:Gone.F25"), ("Data.A1:Data.F25", "Data.A1:Data.A1"), ("source-field-name=\"Sales\"", "source-field-name=\"Nope\""), ("source-cell-range", "database-source-table")] {
        let x = z(a, b);
        assert!(!x.warnings.is_empty(), "{b}");
        assert!(workbook(&x.bytes).sheets[1].pivots().is_empty(), "{b}");
    }
}

/// ODS has no calculated fields: it is said, and the rest of the table stays.
#[test]
fn calculated_fields_are_not_lost_in_silence() {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = [["Zona", "Ventas"], ["Norte", "10"], ["Sur", "20"]];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:B3").unwrap());
    d.rows = vec![0];
    let k = d.set_calculated(&l, None, "Doble", "=Ventas*2", ooxml::regional::current()).unwrap();
    d.values = vec![Data::new(1, Function::Sum), Data::new(k, Function::Sum)];
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 4)).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.warnings.iter().any(|w| w.contains("campos calculados")), "{:?}", o.warnings);
    let back = to_xlsx(&o.bytes).unwrap();
    let l = workbook(&back.bytes);
    let mut e = Editor::new(back.bytes, false).unwrap();
    let r = e.read_pivot(&l, 0, 0).unwrap();
    assert_eq!(r.values.iter().map(|v| v.field).collect::<Vec<_>>(), [1]);
    // The cells keep what they said.
    assert_eq!(l.visible(&l.sheets[0], 4, 6), "60");
}

/// OpenDocument finds the fields by the titles of the source: one that has been written again since the
/// table was made does not leave the file without it.
#[test]
fn renamed_titles_through_ods() {
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Region;Sales;Year", "North;10;1", "South;20;2"];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:C3").unwrap());
    d.rows = vec![0];
    d.values = vec![Data::new(1, Function::Sum)];
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let mut through = |v: &[(u32, u32, &str)]| {
        e.write(&mut l, 0, v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect()).unwrap();
        let ready = spreadsheet::for_ods(&e.bytes(&l).unwrap()).unwrap().unwrap();
        let o = from_xlsx(&ready).unwrap();
        let back = to_xlsx(&o.bytes).unwrap();
        (o.warnings, back.warnings, back.bytes)
    };
    let (said, then, b) = through(&[(0, 0, "Zone"), (0, 2, "2026")]);
    assert!(said.is_empty() && then.is_empty(), "{said:?} {then:?}");
    let l2 = workbook(&b);
    assert_eq!(Editor::new(b, false).unwrap().read_pivot(&l2, 1, 0).unwrap(), d);
    // Cells of the table have no look of their own.
    assert!(l2.styles.style(l2.sheets[1].style(0, 0)).fill.is_none());
    // Two that change places are not known: it is said.
    let (said, then, _) = through(&[(0, 0, "Sales"), (0, 1, "Other")]);
    assert!(said.iter().any(|x| x.contains("ya no son las que eran")) && then.is_empty(), "{said:?} {then:?}");
}

/// The style of a pivot table is seen by others as the format of its cells, and comes back here as
/// what it is.
#[test]
fn styles_through_ods() {
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Region;Sales", "North;10", "South;20"];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:B3").unwrap());
    d.rows = vec![0];
    d.values = vec![Data::new(1, Function::Sum)];
    e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
    let look = |l: &spreadsheet::Workbook| (0..6).flat_map(|f| (0..3).map(move |c| (f, c))).map(|(f, c)| (l.sheets[1].styled(&l.styles, f, c), l.styles.style(l.sheets[1].style(f, c)).fill)).collect::<Vec<_>>();
    let before = look(&l);
    assert!(before.iter().any(|x| x.0.is_some_and(|x| x.fill.is_some())) && before.iter().all(|x| x.1.is_none()));
    let ready = spreadsheet::for_ods(&e.bytes(&l).unwrap()).unwrap().unwrap();
    assert!(look(&workbook(&ready)).iter().any(|x| x.1.is_some()));
    let o = from_xlsx(&ready).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    assert!(tables(&o.bytes).contains(" ro:style=\"PivotStyleLight16\" ro:show=\"row-headers column-headers\""), "{}", tables(&o.bytes));
    let back = to_xlsx(&o.bytes).unwrap().bytes;
    testdir::package::check("styles through ods", &back);
    assert_eq!(look(&workbook(&back)), before);
    // How far in its labels go is said once, its own or that of all.
    for (own, said) in [("0", "0"), ("3", "3"), ("many", "0")] {
        let mut q = Package::from_bytes(o.bytes.clone()).unwrap();
        let x = part(&o.bytes, "content.xml").replace(" ro:show=\"row-headers", &format!(" ro:indent=\"{own}\" ro:show=\"row-headers"));
        q.set("content.xml", x.into_bytes());
        let back = to_xlsx(&q.write().unwrap()).unwrap().bytes;
        testdir::package::check("indent through ods", &back);
        assert!(part(&back, "xl/pivotTables/pivotTable1.xml").contains(&format!(" indent=\"{said}\"")), "{own}");
    }
    // The cells of a file of another program already have the look it gives them.
    let other = to_xlsx(ODS).unwrap().bytes;
    assert!(part(&other, "xl/pivotTables/pivotTable1.xml").contains("<pivotTableStyleInfo showRowHeaders=\"1\""));
}

/// The forms of a table, each with what goes with it, come back from an ODS; and what LibreOffice
/// says of its compact form is understood.
#[test]
fn forms_through_ods() {
    use spreadsheet::pivot::{Captions, Form, Shape};
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Region;Fruit;Month;Sales", "North;Pears;Jan;10", "South;Pears;Feb;20", "North;Kiwis;Jan;5"];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:D4").unwrap());
    (d.rows, d.values) = (vec![0, 1, 2], vec![Data::new(3, Function::Sum)]);
    d.values_row = false;
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
    let seen = |l: &spreadsheet::Workbook| (0..20).flat_map(|f| (6..12).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>();
    for shape in Shape::ALL {
        for k in 0..16 {
            d.form = Form { shape, subtotal: k & 1 > 0, top: k & 2 > 0 || shape == Shape::Tabular, repeat: k & 4 > 0, blank: k & 8 > 0 };
            d.captions = Captions { rows: Some("The \"rows\"".into()), columns: Some("Months".into()), total: Some("All".into()) };
            // Only the last one is by itself in its column.
            d.forms = if k % 5 == 0 { [(1, Form { shape: Shape::Outline, top: true, ..d.form })].into() } else { Default::default() };
            d.forms.retain(|_, f| *f != d.form);
            d.values.truncate(1);
            if k % 3 == 0 {
                d.values.push(Data::new(3, Function::Count));
            }
            d.columns = if k % 7 == 0 { vec![2] } else { vec![] };
            d.rows = if k % 7 == 0 { vec![0, 1] } else { vec![0, 1, 2] };
            // Only said where it is seen.
            d.values_row = d.values.len() < 2 || !d.columns.is_empty();
            e.change_pivot(&mut l, 0, 0, &Definition { values_row: false, ..d.clone() }).unwrap();
            let ready = spreadsheet::for_ods(&e.bytes(&l).unwrap()).unwrap().unwrap();
            let o = from_xlsx(&ready).unwrap();
            assert_eq!(tables(&o.bytes).contains("loext:layout-mode=\"compact-layout\""), shape == Shape::Compact);
            let back = to_xlsx(&o.bytes).unwrap().bytes;
            let mut l2 = workbook(&back);
            let mut e2 = Editor::new(back, false).unwrap();
            assert_eq!(e2.read_pivot(&l2, 0, 0).unwrap(), d);
            let was = seen(&l);
            assert_eq!(seen(&l2), was);
            e2.refresh_pivot(&mut l2, 0, 0).unwrap();
            assert_eq!(seen(&l2), was, "{:?}", d.form);
        }
    }
}

/// The names of the values in the rows or in the columns, at any place, and what somebody called the
/// fields and the items, their order and their subtotals.
#[test]
fn values_and_names_through_ods() {
    use spreadsheet::pivot::{Form, Shape};
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Region;Fruit;Sales;Units", "North;Pears;10;1", "South;Pears;20;2", "North;Kiwis;5;3"];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:D4").unwrap());
    (d.rows, d.values) = (vec![0, 1], vec![Data::new(2, Function::Sum), Data::new(3, Function::Max)]);
    d.names.insert(0, "Zone <1>".into());
    d.item_names.insert(1, [("pears".to_string(), "Green \"pears\"".to_string())].into());
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 6)).unwrap();
    let seen = |l: &spreadsheet::Workbook| (0..30).map(|f| (6..16).map(|c| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>()).collect::<Vec<_>>();
    for shape in Shape::ALL {
        for (rows, columns) in [(vec![0, 1], vec![]), (vec![0], vec![1]), (vec![], vec![0])] {
            for (on_rows, at) in [(true, 0), (true, 1), (true, 2), (false, 0), (false, 1), (false, 2)] {
                (d.rows, d.columns) = (rows.clone(), columns.clone());
                d.form = Form { shape, ..Form::default() };
                d.place_values(on_rows, at);
                d.by_hand = if at == 0 && columns != [1] && rows != [0, 1] { [(0, vec!["south".to_string(), "north".to_string()])].into() } else { Default::default() };
                d.subtotals = if at == 1 && rows.len() == 2 { [(0, vec![Function::Average, Function::Max])].into() } else { Default::default() };
                e.change_pivot(&mut l, 0, 0, &d).unwrap();
                let ready = spreadsheet::for_ods(&e.bytes(&l).unwrap()).unwrap().unwrap();
                let o = from_xlsx(&ready).unwrap();
                assert!(o.warnings.is_empty(), "{:?}", o.warnings);
                let back = to_xlsx(&o.bytes).unwrap().bytes;
                testdir::package::check("values through ods", &back);
                let mut l2 = workbook(&back);
                let mut e2 = Editor::new(back, false).unwrap();
                let mut d2 = e2.read_pivot(&l2, 0, 0).unwrap();
                // Said by the fields: without any in the rows there is no form.
                if rows.is_empty() {
                    d2.form = d.form;
                }
                assert_eq!(d2, d);
                let was = seen(&l);
                assert_eq!(seen(&l2), was);
                if !rows.is_empty() {
                    e2.refresh_pivot(&mut l2, 0, 0).unwrap();
                    assert_eq!(seen(&l2), was, "{d:?}");
                }
            }
        }
    }
}

/// The items of a list go as in it, up and down, and by their letters if the file has them so.
#[test]
fn order_of_a_list_through_ods() {
    use spreadsheet::pivot::Order;
    let b = spreadsheet::blank::template("Data").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    let rows = ["Mes;Uds", "abr;4", "feb;2", "mar;3", "ene;1"];
    e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    let mut d = Definition::fresh(0, Range::read("A1:B5").unwrap());
    (d.rows, d.values) = (vec![0], vec![Data::new(1, Function::Sum)]);
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 4)).unwrap();
    let months = |l: &spreadsheet::Workbook| (1..5).map(|f| l.visible(&l.sheets[0], f, 4)).collect::<Vec<_>>().join(" ");
    for (letters, down, seen, new) in [(false, false, "ene feb mar abr", "feb mar abr dic"), (false, true, "abr mar feb ene", "dic abr mar feb"), (true, false, "abr ene feb mar", "abr dic feb mar"), (true, true, "mar feb ene abr", "mar feb dic abr")] {
        d.by_letters = if letters { [0].into() } else { Default::default() };
        d.order = if down { [(0, Order { descending: true, by: None })].into() } else { Default::default() };
        e.change_pivot(&mut l, 0, 0, &d).unwrap();
        assert_eq!(months(&l), seen);
        let ods = from_xlsx(&spreadsheet::for_ods(&e.bytes(&l).unwrap()).unwrap().unwrap()).unwrap();
        let back = to_xlsx(&ods.bytes).unwrap().bytes;
        let mut l2 = workbook(&back);
        let mut e2 = Editor::new(back, false).unwrap();
        assert_eq!(e2.read_pivot(&l2, 0, 0).unwrap(), d);
        e2.refresh_pivot(&mut l2, 0, 0).unwrap();
        assert_eq!(months(&l2), seen);
        e2.write(&mut l2, 0, vec![(4, 0, "dic".into())]).unwrap();
        e2.refresh_pivot(&mut l2, 0, 0).unwrap();
        assert_eq!(months(&l2), new);
    }
}
