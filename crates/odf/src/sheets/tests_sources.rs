//! What can be read again from a page or an XML, through ODS and back.
use super::tests::workbook;
use super::{from_xlsx, to_xlsx};
use spreadsheet::brought::{choices, extract, Which};
use spreadsheet::edit::Editor;

const PAGE: &[u8] = b"<table id=prices><tr><td>007</td><td>x</td></tr><tr><td></td><td>2</td></tr></table>";

fn sources(b: &[u8]) -> Vec<(usize, String, String, Which)> {
    let (l, mut e) = (workbook(b), Editor::new(b.to_vec(), false).unwrap());
    let (v, others) = e.brought(&l);
    assert_eq!(others, 0);
    v.into_iter().map(|k| (k.sheet, k.range.a1(), k.target, k.which)).collect()
}
fn content(b: &[u8]) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("content.xml").unwrap()).unwrap()
}

#[test]
fn there_and_back() {
    let b = spreadsheet::blank::template("One").write().unwrap();
    let (mut l, mut e) = (workbook(&b), Editor::new(b, false).unwrap());
    let c = choices(PAGE).unwrap();
    let t = extract(PAGE, &c.list[0].which).unwrap();
    let rows = Which::Rows("/a/b".into());
    e.put_brought(&mut l, 0, (0, 0), &t, Some(("file:///x/a%20%26%20b.html", &c.list[0].which))).unwrap();
    e.put_brought(&mut l, 0, (2, 0), &t, Some(("https://x.example/?a=1&b=\"2", &Which::Table(3)))).unwrap();
    e.put_brought_apart(&mut l, 0, "Two", &t, Some(("file:///x/c.xml", &rows))).unwrap();
    // With a note in one of them, and empty the first cell of another.
    e.write(&mut l, 0, vec![(2, 0, String::new())]).unwrap();
    e.set_comment(&mut l, 0, (0, 0), Some("a note".into())).unwrap();
    let first = e.bytes(&l).unwrap();
    let there = sources(&first);
    assert_eq!(there.len(), 3);
    let o = from_xlsx(&first).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let x = content(&o.bytes);
    assert!(x.contains("<table:cell-range-source table:name=\"HTML__prices\" table:filter-name=\"calc_HTML_WebQuery\" xlink:type=\"simple\" xlink:href=\"file:///x/a%20%26%20b.html\" table:last-column-spanned=\"2\" table:last-row-spanned=\"2\"/><office:annotation"), "{x}");
    let mut b = o.bytes;
    // Twice: the names of the cells do not pile up.
    for _ in 0..2 {
        let r = to_xlsx(&b).unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert_eq!(sources(&r.bytes), there);
        assert_eq!(workbook(&r.bytes).names.len(), l.names.len());
        b = from_xlsx(&r.bytes).unwrap().bytes;
    }
    // As LibreOffice leaves it, without the names.
    let bare = x.split("<table:named-expressions>").map(|p| p.split_once("</table:named-expressions>").map_or(p, |p| p.1)).collect::<String>();
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    q.set("content.xml", bare.into_bytes());
    let r = to_xlsx(&q.write().unwrap()).unwrap();
    assert_eq!(sources(&r.bytes), there);
}
#[test]
fn strange_ones() {
    let read = |x: &str| {
        let t = format!("<office:document xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:ro=\"urn:rustyoffice:odf\" office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:body><office:spreadsheet><table:table table:name=\"H\"><table:table-row><table:table-cell office:value-type=\"string\">{x}<text:p>v</text:p></table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document>");
        let r = to_xlsx(t.as_bytes()).unwrap();
        assert_eq!(workbook(&r.bytes).visible(&workbook(&r.bytes).sheets[0], 0, 0), "v");
        (sources(&r.bytes).len(), r.warnings.len())
    };
    let one = |more: &str| format!("<table:cell-range-source xlink:href=\"a.html\" table:filter-name=\"calc_HTML_WebQuery\" {more}/>");
    assert_eq!(read(&one("table:name=\"HTML_1\"")), (1, 0));
    for bad in ["", "table:name=\"HTML_all\"", "table:name=\"HTML_1;HTML_2\"", "table:name=\"HTML_0\"", "table:name=\"HTML__\"", "table:name=\"HTML_1\" table:last-row-spanned=\"4294967295\"", "ro:rows=\"x\""] {
        assert_eq!(read(&one(bad)), (0, 1), "{bad}");
    }
    // Many of them in the same cell: one.
    assert_eq!(read(&one("table:name=\"HTML_1\"").repeat(2000)), (1, 0));
}
