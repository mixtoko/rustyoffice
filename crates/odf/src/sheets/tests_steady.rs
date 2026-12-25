//! An ODS that is opened and saved again and again without touching it stays as it was.
use super::tests::{ods, workbook};
use super::{from_xlsx, to_xlsx};
use ooxml::Package;
use spreadsheet::Workbook;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
/// The workbook as it is opened, and its ODS once it is saved.
fn again(b: &[u8]) -> (Workbook, Vec<u8>) {
    let x = to_xlsx(b).unwrap().bytes;
    testdir::package::check("the XLSX", &x);
    let o = from_xlsx(&x).unwrap().bytes;
    (workbook(&x), o)
}
/// The values of an attribute, in order.
fn values(b: &[u8], name: &str) -> Vec<String> {
    part(b, "content.xml").split(&format!(" {name}=\"")).skip(1).map(|t| t.split('"').next().unwrap().to_string()).collect()
}

#[test]
fn wide_columns_keep_their_width() {
    for cm in ["2.258cm", "12.3456cm", "46cm", "47.2281cm", "47.36cm"] {
        let auto = format!("<style:style style:name=\"co1\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{cm}\"/></style:style>");
        let mut b = ods(&auto, "<table:table table:name=\"S\"><table:table-column table:style-name=\"co1\"/><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table>", "", "");
        let mut seen = vec![];
        for _ in 0..5 {
            b = again(&b).1;
            seen.push(values(&b, "style:column-width")[0].clone());
        }
        assert!(seen.iter().all(|s| *s == cm), "{cm}: {seen:?}");
    }
}

#[test]
fn references_to_several_sheets_come_back_the_same() {
    let formulas = ["SUM(Hoja1:Hoja2!A1)", "SUM('Jan:Feb'!A1)", "SUM('Feb:Feb'!A1)", "SUM('Jan:Feb'!$A$1:B2)", "SUM(Feb!A1:A1)", "SUM('My x:My y'!A1)", "Feb!A1+SUM('Jan:Feb'!A:A)", "SUM('My x:My x'!$A1)", "SUM('Jan:My x'!A1)"];
    for f in formulas {
        let odf = super::formulas::to_odf(f, 0, 0).unwrap();
        assert_eq!(super::formulas::to_excel(&odf).unwrap(), f, "{odf}");
    }
}

#[test]
fn what_a_merged_range_covers_keeps_its_own_look() {
    let auto = "<style:style style:name=\"ce1\" style:family=\"table-cell\" style:parent-style-name=\"Default\"><style:table-cell-properties fo:border=\"0.74pt solid #112233\" style:text-align-source=\"fix\"/><style:paragraph-properties fo:text-align=\"center\"/></style:style>\
        <style:style style:name=\"ce2\" style:family=\"table-cell\" style:parent-style-name=\"Default\"><style:table-cell-properties fo:background-color=\"#ffff00\" style:text-align-source=\"fix\"/><style:paragraph-properties fo:text-align=\"end\"/></style:style>";
    let cell = |s: &str| format!("<table:covered-table-cell table:style-name=\"{s}\"/>");
    let body = format!("<table:table table:name=\"S\"><table:table-column table:number-columns-repeated=\"4\"/><table:table-row><table:table-cell table:style-name=\"ce1\" table:number-columns-spanned=\"3\" table:number-rows-spanned=\"2\" office:value-type=\"string\"><text:p>a</text:p></table:table-cell><table:covered-table-cell/>{}</table:table-row><table:table-row><table:covered-table-cell/>{}<table:covered-table-cell/></table:table-row></table:table>", cell("ce2"), cell("ce2"));
    let mut b = ods(auto, &body, "", "");
    for turn in 0..3 {
        let (l, o) = again(&b);
        b = o;
        let look = |f, c| {
            let s = l.styles.style(l.sheets[0].style(f, c));
            (format!("{:?}", s.h), s.fill.is_some(), s.border != 0)
        };
        assert_eq!(look(0, 0), ("Center".into(), false, true), "{turn}");
        // The line around is that of the first one, and nothing else of it.
        assert_eq!([look(0, 1), look(1, 0), look(1, 2)], [0; 3].map(|_| ("General".into(), false, true)), "{turn}");
        assert_eq!([look(0, 2), look(1, 1)], [0; 2].map(|_| ("Right".into(), true, true)), "{turn}");
    }
}

/// LibreOffice gives the most common format to the column, and then no cell says it.
#[test]
fn what_a_merged_range_covers_has_the_format_of_its_column() {
    let auto = "<style:style style:name=\"ce1\" style:family=\"table-cell\" style:parent-style-name=\"Default\"><style:table-cell-properties fo:background-color=\"#ffff00\"/></style:style>";
    let row = |cells: &str| format!("<table:table-row>{cells}<table:table-cell table:style-name=\"Default\" table:number-columns-repeated=\"16382\"/></table:table-row>");
    let first = "<table:table-cell table:number-columns-spanned=\"2\" table:number-rows-spanned=\"2\" office:value-type=\"string\"><text:p>a</text:p></table:table-cell><table:covered-table-cell/>";
    let body = format!("<table:table table:name=\"S\"><table:table-column table:number-columns-repeated=\"2\" table:default-cell-style-name=\"ce1\"/><table:table-column table:number-columns-repeated=\"16382\" table:default-cell-style-name=\"Default\"/>{}{}</table:table>", row(first), row("<table:covered-table-cell table:number-columns-repeated=\"2\"/>"));
    let mut b = ods(auto, &body, "", "");
    for turn in 0..3 {
        let (l, o) = again(&b);
        b = o;
        for (f, c) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            assert!(l.styles.style(l.sheets[0].style(f, c)).fill.is_some(), "{turn}: {f} {c}");
        }
    }
}

#[test]
fn a_table_called_as_a_cell_is_still_one() {
    let cell = |t: &str| format!("<table:table-cell office:value-type=\"string\"><text:p>{t}</text:p></table:table-cell>");
    // One of another program without anything of a table: with the name Excel gives it.
    for (name, seen) in [("Tab1", "_Tab1"), ("R1C1", "_R1C1"), ("C", "_C"), ("Ventas", "Ventas"), ("XYZ1", "XYZ1")] {
        let body = format!("<table:table table:name=\"S\"><table:table-row>{}{}</table:table-row><table:table-row>{}{}</table:table-row></table:table><table:database-ranges><table:database-range table:name=\"{name}\" table:target-range-address=\"S.A1:S.B2\" table:display-filter-buttons=\"true\"/></table:database-ranges>", cell("k"), cell("n"), cell("a"), cell("b"));
        let mut b = ods("", &body, "", "");
        for turn in 0..3 {
            let (l, o) = again(&b);
            b = o;
            assert_eq!(l.sheets[0].tables.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), [seen], "{turn}");
        }
        // One that was a table keeps its name and its style.
        let b = body.replace("table:display-filter", "ro:table=\"rows\" ro:style=\"TableStyleLight9\" xmlns:ro=\"urn:rustyoffice\" table:display-filter");
        let b = ods("", &b, "", "");
        let (l, _) = again(&again(&b).1);
        assert_eq!(l.sheets[0].tables.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), [name]);
    }
}

/// Covered cells that repeat to the end of the sheet, in a great many rows, cost what they take in the file.
#[test]
fn covered_cells_to_the_end_of_many_rows() {
    let auto = "<style:style style:name=\"ce1\" style:family=\"table-cell\" style:parent-style-name=\"Default\"><style:table-cell-properties fo:background-color=\"#ffff00\"/></style:style>";
    let row = "<table:table-row><table:covered-table-cell table:style-name=\"ce1\" table:number-columns-repeated=\"16384\"/></table:table-row>";
    let body = format!("<table:table table:name=\"S\"><table:table-column table:number-columns-repeated=\"16384\"/>{}</table:table>", row.repeat(20_000));
    let b = ods(auto, &body, "", "");
    let t = testdir::CpuTimer::start();
    let o = to_xlsx(&b).unwrap();
    let spent = t.elapsed();
    println!("{} bytes, {spent:?}", b.len());
    assert!(!o.bytes.is_empty());
    assert!(spent.as_millis() < 700, "{spent:?}");
}
