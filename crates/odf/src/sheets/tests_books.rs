//! Formulas that read other workbooks, through ODS and back.
use super::tests::workbook;
use super::{from_xlsx, to_xlsx};
use spreadsheet::edit::Editor;
use spreadsheet::Workbook;

fn typed(v: &[(&str, &str)]) -> (Workbook, Editor) {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let (mut l, mut e) = (workbook(&b), Editor::new(b, false).unwrap());
    let v = v.iter().map(|(c, t)| (spreadsheet::Range::read(c).unwrap(), t.to_string())).map(|(r, t)| (r.f0, r.c0, t)).collect();
    e.write(&mut l, 0, v).unwrap();
    (l, e)
}
fn see(l: &Workbook) -> Vec<String> {
    (0..5).map(|f| l.visible(&l.sheets[0], f, 0)).collect()
}
fn content(b: &[u8]) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part("content.xml").unwrap()).unwrap()
}
/// A flat ODS with those cells and what follows them.
fn flat(cells: &str, more: &str) -> Vec<u8> {
    format!("<office:document xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:calcext=\"urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0\" office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:body><office:spreadsheet><table:table table:name=\"Hoja1\"><table:table-row>{cells}</table:table-row></table:table>{more}</office:spreadsheet></office:body></office:document>").into_bytes()
}

#[test]
fn there_and_back() {
    let (other, _) = typed(&[("A1", "10"), ("A3", " dos  líneas "), ("C3", "2,5"), ("B9", "=1/0")]);
    let (mut l, mut e) = typed(&[("A1", "='/otra/[it''s & ñ.xlsx]Hoja1'!A1*2"), ("A2", "=SUMA('/otra/[it''s & ñ.xlsx]Hoja1'!$A$1:C9;1)"), ("A3", "='/otra/[it''s & ñ.xlsx]Hoja1'!A3&\".\""), ("A4", "=[sin leer.ods]H!A1"), ("A5", "='/otra/[it''s & ñ.xlsx]Hoja1'!A2")]);
    let t = l.asked_of(0).take(&other).unwrap();
    e.update_books(&mut l, vec![(0, None, t)]).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let c = content(&o.bytes);
    assert!(c.contains("of:=[&apos;file:///otra/it&apos;&apos;s%20%26%20") || c.contains("of:=['file:///otra/it%27s%20%26%20"), "{c}");
    let x = to_xlsx(&o.bytes).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    let back = workbook(&x.bytes);
    assert_eq!((back.sheets.len(), see(&back)), (1, see(&l)));
    assert_eq!(see(&back)[0], "20");
    assert_eq!((0..5).map(|f| back.editable(&back.sheets[0], f, 0)).collect::<Vec<_>>(), (0..5).map(|f| l.editable(&l.sheets[0], f, 0)).collect::<Vec<_>>());
    // The error in B9 is kept as such.
    assert_eq!(see(&back)[1], "#¡DIV/0!");
}
#[test]
fn as_libreoffice_writes_it() {
    let cells = "<table:table-cell table:formula=\"of:=['file:///x/o.ods'#$'Dos hojas'.B2]\" office:value-type=\"float\" office:value=\"7\"/><table:table-cell table:formula=\"of:=SUM(['file:///x/o.ods'#$'Dos hojas'.A1:.C3])\"/><table:table-cell table:formula=\"of:=['http://x.com/o.ods'#$H.A1]\" office:value-type=\"float\" office:value=\"8\"/>";
    let kept = "<table:table table:name=\"'file:///x/o.ods'#$Dos hojas\"><table:table-source xlink:href=\"o.ods\" table:table-name=\"Dos hojas\"/><table:table-column/><table:table-row table:number-rows-repeated=\"2\"><table:table-cell table:number-columns-repeated=\"3\" office:value-type=\"float\" office:value=\"2\"/></table:table-row><table:table-row><table:table-cell/><table:table-cell office:value-type=\"string\"><text:p>a<text:s text:c=\"2\"/>b</text:p></table:table-cell></table:table-row></table:table>";
    let l = workbook(&to_xlsx(&flat(cells, kept)).unwrap().bytes);
    assert_eq!((l.sheets.len(), l.books.list.len()), (1, 2));
    assert_eq!((0..3).map(|c| l.visible(&l.sheets[0], 0, c)).collect::<Vec<_>>(), ["7", "12", "8"]);
    assert_eq!(l.editable(&l.sheets[0], 0, 0), "='/x/[o.ods]Dos hojas'!B2");
}
#[test]
fn hostile() {
    let cell = "<table:table-cell table:formula=\"of:=['file:///o.ods'#$H.A1]\"/>";
    let table = |rows: &str| format!("<table:table table:name=\"'file:///o.ods'#$H\">{rows}</table:table>");
    // Rows and columns repeated as far as they go: it is not taken as if it were empty.
    let l = workbook(&to_xlsx(&flat(cell, &table("<table:table-row table:number-rows-repeated=\"4294967295\"><table:table-cell table:number-columns-repeated=\"4294967295\" office:value-type=\"float\" office:value=\"1\"/></table:table-row>"))).unwrap().bytes);
    assert!(l.visible(&l.sheets[0], 0, 0).starts_with('='));
    // The same one many times, names without end, references cut short.
    let many: String = (0..3000).map(|i| format!("<table:table table:name=\"'file:///{i}.ods'#$H\"/>")).collect();
    assert!(workbook(&to_xlsx(&flat(cell, &(table("") + &table("") + &many))).unwrap().bytes).books.list.len() <= 1000);
    for f in ["['file:///o.ods'#]", "['file:///o.ods'#$H]", "['file:///o.ods'#$H.A1:$J.B2]", "[''#$H.A1]", "['file:///o.ods'#$'[1]H'.A1]", "['file:///o.ods'#$H.#REF!]", "['a'''#$H.A1"] {
        let _ = to_xlsx(&flat(&format!("<table:table-cell table:formula=\"of:={f}\" office:value-type=\"float\" office:value=\"1\"/>"), "")).map(|x| workbook(&x.bytes));
    }
    for n in ["'x'#", "'x", "'#H", "''#$H", "'x'#$''"] {
        let _ = to_xlsx(&flat(cell, &format!("<table:table table:name=\"{n}\"><table:table-row><table:table-cell/></table:table-row></table:table>"))).map(|x| workbook(&x.bytes));
    }
    // Cells without order, twice or out of the sheet in an XLSX.
    let (mut l, mut e) = typed(&[("A1", "=[o.xlsx]H!B2")]);
    let (mut other, _) = typed(&[("B2", "1"), ("C3", "2")]);
    std::sync::Arc::make_mut(&mut other.sheets[0]).name = "H".into();
    let t = l.asked_of(0).take(&other).unwrap();
    e.update_books(&mut l, vec![(0, None, t)]).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let p = "xl/externalLinks/externalLink1.xml";
    let s = String::from_utf8(q.part(p).unwrap()).unwrap();
    for bad in ["<cell r=\"A1\"><v>5</v></cell>", "<cell r=\"B2\"><v>5</v></cell>", "<cell r=\"XFE9\"><v>5</v></cell>", "<cell r=\"A9999999\"><v>5</v></cell>", "<cell><v>5</v></cell>"] {
        q.set(p, s.replace("</row>", &format!("{bad}</row>")).into_bytes());
        let o = from_xlsx(&q.write().unwrap()).unwrap();
        assert_eq!(see(&workbook(&to_xlsx(&o.bytes).unwrap().bytes))[0], "1", "{bad}");
    }
    // A sheet that does not end, or with another one inside.
    let inside = "</row><sheetData sheetId=\"0\"><row r=\"9\"><cell r=\"A9\"><v>5</v></cell></row></sheetData>";
    for x in [s.replace("</sheetData>", ""), s.replace("</sheetData>", "</sheetDat>"), s.replacen("</row>", inside, 1), s.replacen("</row>", &inside.replace("</sheetData>", ""), 1)] {
        q.set(p, x.into_bytes());
        let o = from_xlsx(&q.write().unwrap()).unwrap();
        assert_eq!(see(&workbook(&to_xlsx(&o.bytes).unwrap().bytes))[0], "1");
    }
}
/// Many references to many sheets of the same one.
#[test]
fn many_sheets() {
    let cells: String = (0..40_000).map(|i| format!("<table:table-cell table:formula=\"of:=['file:///o.ods'#$H{}.A1]\" office:value-type=\"float\" office:value=\"1\"/>", 9_999 - i % 10_000)).collect();
    let rows = cells.replace("$H0.A1]\" office:value-type=\"float\" office:value=\"1\"/>", "$H0.A1]\" office:value-type=\"float\" office:value=\"1\"/></table:table-row><table:table-row>");
    let t = testdir::CpuTimer::start();
    let x = to_xlsx(&flat(&rows, "")).unwrap();
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    let l = workbook(&x.bytes);
    assert_eq!(l.books.list.len(), 1);
    assert_eq!((l.editable(&l.sheets[0], 3, 9_999), l.editable(&l.sheets[0], 0, 0)), ("='/[o.ods]H0'!A1".into(), "='/[o.ods]H9999'!A1".into()));
}
