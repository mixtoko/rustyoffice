//! Round trips through ODS of the page headers and of the data tools.
use super::tests::workbook;
use super::{from_xlsx, to_xlsx};
use spreadsheet::edit::Editor;

fn edited(f: impl FnOnce(&mut Editor, &mut spreadsheet::Workbook)) -> Vec<u8> {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = workbook(&b);
    let mut e = Editor::new(b, false).unwrap();
    f(&mut e, &mut l);
    e.bytes(&l).unwrap()
}

#[test]
fn headers_of_first_and_even_pages() {
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    let x = edited(|e, l| e.headers_and_footers(l, 0, pair("&LUno&R&D", "&CPágina &P de &N"), Some(pair("&C&A", "")), Some(pair("", "&C&F &T"))).unwrap());
    let o = from_xlsx(&x).unwrap().bytes;
    let s = String::from_utf8(ooxml::Package::from_bytes(o.clone()).unwrap().part("styles.xml").unwrap()).unwrap();
    assert!(s.contains("<style:header-left><style:region-center>") && s.contains("<style:header-first>"), "{s}");
    let back = workbook(&to_xlsx(&o).unwrap().bytes);
    let (p, q) = (&back.sheets[0].print, &workbook(&x).sheets[0].print);
    assert_eq!((&p.header, &p.footer, &p.even, &p.first), (&q.header, &q.footer, &q.even, &q.first));
}
