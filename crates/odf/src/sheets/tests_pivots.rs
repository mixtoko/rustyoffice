//! Pivot tables between ODS and XLSX, both written by LibreOffice (`fixtures/pivots.py`) and by
//! RustyCalc.
use super::tests::workbook;
use super::{from_xlsx, to_xlsx};
use ooxml::Package;
use spreadsheet::edit::Editor;
use spreadsheet::pivot::{Definition, Function};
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
    assert_eq!(d.values, [(4, Function::Count), (5, Function::Sum)]);
    assert_eq!((d.hidden[&1].iter().next().unwrap().as_str(), d.hidden[&2].iter().next().unwrap().as_str()), ("figs", "2025"));
    // Percentages and groups are kept, but the engine does not compute them.
    assert!(e.read_pivot(&l, 1, shares).is_err() && e.read_pivot(&l, 1, months).is_err());
    let d = e.read_pivot(&l, 1, averages).unwrap();
    assert_eq!((d.total_rows, d.total_columns, d.subtotals), (false, true, false));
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
    d.values = vec![(2, Function::Sum), (2, Function::Max)];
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

/// Groups made by hand, over a field that is not in the table itself.
#[test]
fn groups_by_hand() {
    let fods = r#"<?xml version="1.0"?><office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:mimetype="application/vnd.oasis.opendocument.spreadsheet"><office:body><office:spreadsheet><table:table table:name="S"><table:table-row><table:table-cell office:value-type="string"><text:p>City</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p>N</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>Rome</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="1"/></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>Oslo</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="2"/></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>Turin</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="25"/></table:table-row></table:table><table:data-pilot-tables><table:data-pilot-table table:name="P" table:target-range-address="S.E1:S.F4" table:show-filter-button="false"><table:source-cell-range table:cell-range-address="S.A1:S.B4"/><table:data-pilot-field table:source-field-name="City2" table:orientation="row"><table:data-pilot-level/><table:data-pilot-groups table:source-field-name="City"><table:data-pilot-group table:name="Italy"><table:data-pilot-group-member table:name="Rome"/><table:data-pilot-group-member table:name="Turin"/></table:data-pilot-group></table:data-pilot-groups></table:data-pilot-field><table:data-pilot-field table:source-field-name="N" table:orientation="row"><table:data-pilot-level/><table:data-pilot-groups table:start="0" table:end="30" table:step="10"/></table:data-pilot-field><table:data-pilot-field table:source-field-name="N" table:orientation="data" table:function="median"/></table:data-pilot-table></table:data-pilot-tables></office:spreadsheet></office:body></office:document>"#;
    let x = to_xlsx(fods.as_bytes()).unwrap();
    assert_eq!(x.warnings.len(), 1, "{:?}", x.warnings);
    let c = part(&x.bytes, "xl/pivotCache/pivotCacheDefinition1.xml");
    assert!(c.contains("<fieldGroup par=\"2\"/>"), "{c}");
    assert!(c.contains("name=\"City2\" numFmtId=\"0\" databaseField=\"0\"><fieldGroup base=\"0\"><discretePr count=\"3\"><x v=\"1\"/><x v=\"0\"/><x v=\"0\"/></discretePr><groupItems count=\"2\"><s v=\"Italy\"/><s v=\"Oslo\"/>"), "{c}");
    assert!(c.contains("<s v=\"&lt;0\"/><s v=\"0-9\"/><s v=\"10-19\"/><s v=\"20-29\"/>"), "{c}");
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
