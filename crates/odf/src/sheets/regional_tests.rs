//! The locale changes what is typed and shown, never the formulas written to ODS or XLSX.
use super::{to_xlsx, from_xlsx};
use spreadsheet::edit::Editor;
use spreadsheet::Workbook;
use ooxml::regional::{with_regional, Regional::EnUs};
use ooxml::Package;

fn workbook(xlsx: &[u8]) -> Workbook {
    Workbook::from_package(&mut Package::from_bytes(xlsx.to_vec()).unwrap(), &mut |_| {}).unwrap()
}
/// Types the cells of A1, A2, A3 in a new book and saves it as ODS.
fn ods(cells: [&str; 3]) -> Vec<u8> {
    let b = spreadsheet::blank::template("Datos").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    e.write(&mut l, 0, cells.iter().enumerate().map(|(i, t)| (i as u32, 0, t.to_string())).collect()).unwrap();
    from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes
}
/// The `table:formula` attributes of content.xml, in order.
fn formulas(ods: &[u8]) -> Vec<String> {
    let c = String::from_utf8(Package::from_bytes(ods.to_vec()).unwrap().part("content.xml").unwrap()).unwrap();
    c.split("table:formula=\"").skip(1).filter_map(|x| x.split('"').next()).map(str::to_string).collect()
}

#[test]
fn ods_same_in_english_and_spanish() {
    let en = with_regional(EnUs, || ods(["1,234.5", "2.5", "=SUM(A1,A2)*1.5+IF(A1>1000,1,0)"]));
    let es = ods(["1234,5", "2,5", "=SUMA(A1;A2)*1,5+SI(A1>1000;1;0)"]);
    assert_eq!(formulas(&en), formulas(&es));
    assert_eq!(formulas(&en), ["of:=SUM([.A1];[.A2])*1.5+IF([.A1]&gt;1000;1;0)"]);
    // Opened in the other locale, each sees it its own way.
    let l = workbook(&to_xlsx(&en).unwrap().bytes);
    let h = &l.sheets[0];
    assert_eq!((l.editable(h, 2, 0), l.visible(h, 2, 0)), ("=SUMA(A1;A2)*1,5+SI(A1>1000;1;0)".into(), "1856,5".into()));
    with_regional(EnUs, || {
        let l = workbook(&to_xlsx(&es).unwrap().bytes);
        let h = &l.sheets[0];
        assert_eq!((l.editable(h, 2, 0), l.visible(h, 2, 0)), ("=SUM(A1,A2)*1.5+IF(A1>1000,1,0)".into(), "1856.5".into()));
    });
}
