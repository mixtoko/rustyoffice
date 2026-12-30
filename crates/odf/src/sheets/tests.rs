//! ODS ↔ XLSX round-trip tests, read back with the `spreadsheet` engine.
use super::{to_xlsx, from_xlsx};
use spreadsheet::{Workbook, Kind};
use ooxml::Package;

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" xmlns:calcext=\"urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0\" xmlns:tableooo=\"http://openoffice.org/2009/table\"";

/// ODS packaged with the given content, styles and settings.
pub(crate) fn ods(auto: &str, body: &str, styles: &str, settings: &str) -> Vec<u8> {
    let c = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content {NS} office:version=\"1.3\"><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:spreadsheet>{body}</office:spreadsheet></office:body></office:document-content>");
    let s = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-styles {NS} office:version=\"1.3\"><office:styles><style:default-style style:family=\"table-cell\"><style:text-properties style:font-name=\"Liberation Sans\" fo:font-size=\"10pt\"/></style:default-style><style:style style:name=\"Default\" style:family=\"table-cell\"/>{styles}</office:styles></office:document-styles>");
    let a = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-settings {NS}><office:settings>{settings}</office:settings></office:document-settings>");
    let mut q = Package::new(&[("mimetype", "application/vnd.oasis.opendocument.spreadsheet"), ("content.xml", &c), ("styles.xml", &s), ("settings.xml", &a)]);
    q.write().unwrap()
}

pub(crate) fn workbook(xlsx: &[u8]) -> Workbook {
    Workbook::from_package(&mut Package::from_bytes(xlsx.to_vec()).unwrap(), &mut |_| {}).unwrap()
}

fn show(l: &Workbook, h: usize, cell: &str) -> String {
    let (f, c) = spreadsheet::cell_ref(cell).unwrap();
    l.visible(&l.sheets[h], f, c)
}
fn formula(l: &Workbook, h: usize, cell: &str) -> Option<String> {
    let (f, c) = spreadsheet::cell_ref(cell).unwrap();
    l.sheets[h].formula(f, c)
}

const AUTO: &str = r##"
 <number:date-style style:name="N1"><number:day number:style="long"/><number:text>/</number:text><number:month number:style="long"/><number:text>/</number:text><number:year number:style="long"/></number:date-style>
 <number:percentage-style style:name="N2"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1"/><number:text>%</number:text></number:percentage-style>
 <number:currency-style style:name="N3P0"><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/><number:text> </number:text><number:currency-symbol number:language="es" number:country="ES">€</number:currency-symbol></number:currency-style>
 <number:currency-style style:name="N3"><style:text-properties fo:color="#ff0000"/><number:text>-</number:text><number:number number:decimal-places="2" number:min-decimal-places="2" number:min-integer-digits="1" number:grouping="true"/><number:text> </number:text><number:currency-symbol number:language="es" number:country="ES">€</number:currency-symbol><style:map style:condition="value()&gt;=0" style:apply-style-name="N3P0"/></number:currency-style>
 <number:time-style style:name="N4" number:truncate-on-overflow="false"><number:hours/><number:text>:</number:text><number:minutes number:style="long"/></number:time-style>
 <style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="4cm"/></style:style>
 <style:style style:name="co2" style:family="table-column"><style:table-column-properties style:column-width="2.258cm"/></style:style>
 <style:style style:name="ro1" style:family="table-row"><style:table-row-properties style:row-height="1cm" style:use-optimal-row-height="false"/></style:style>
 <style:style style:name="ta1" style:family="table" style:master-page-name="Default"><style:table-properties table:display="true" tableooo:tab-color="#00ff00"/></style:style>
 <style:style style:name="ta2" style:family="table"><style:table-properties table:display="false"/></style:style>
 <style:style style:name="ce1" style:family="table-cell" style:parent-style-name="Default"><style:table-cell-properties fo:background-color="#ffff00" fo:border="0.06pt solid #000000" fo:wrap-option="wrap" style:vertical-align="middle" style:rotation-angle="90"/><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:font-weight="bold" fo:color="#ff0000" style:text-underline-style="solid" fo:font-size="14pt"/></style:style>
 <style:style style:name="ce2" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N1"/>
 <style:style style:name="ce3" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N2"/>
 <style:style style:name="ce4" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N3"/>
 <style:style style:name="ce5" style:family="table-cell" style:parent-style-name="Default" style:data-style-name="N4"/>
 <style:style style:name="T1" style:family="text"><style:text-properties fo:font-style="italic"/></style:style>
"##;

const BODY: &str = r##"
<table:content-validations><table:content-validation table:name="val1" table:condition="of:cell-content-is-in-list(&quot;si&quot;;&quot;no&quot;)" table:allow-empty-cell="true" table:base-cell-address="Datos.D1"><table:error-message table:message-type="stop" table:title="Mal" table:display="true"><text:p>Elige si o no</text:p></table:error-message></table:content-validation></table:content-validations>
<table:table table:name="Datos" table:style-name="ta1" table:print-ranges="Datos.A1:Datos.D3">
 <table:table-column table:style-name="co1" table:default-cell-style-name="Default"/><table:table-column table:style-name="co2" table:number-columns-repeated="1023" table:default-cell-style-name="Default"/>
 <table:table-header-rows><table:table-row table:style-name="ro1"><table:table-cell table:style-name="ce1" office:value-type="string"><text:p>Hola <text:span text:style-name="T1">mundo</text:span></text:p></table:table-cell><table:table-cell office:value-type="float" office:value="3"/><table:table-cell table:formula="of:=SUM([.B1];[$Otra.A1])" office:value-type="float" office:value="5"/><table:table-cell table:content-validation-name="val1" office:value-type="string"><office:annotation><dc:creator>Ana</dc:creator><text:p>Nota</text:p></office:annotation><text:p>si</text:p></table:table-cell><table:table-cell table:number-columns-repeated="1020"/></table:table-row></table:table-header-rows>
 <table:table-row><table:table-cell table:style-name="ce2" office:value-type="date" office:date-value="2024-03-15"/><table:table-cell table:style-name="ce3" office:value-type="percentage" office:value="0.125"/><table:table-cell table:formula="of:=IF(ISERROR(1/0);TRUE();FALSE())" office:value-type="boolean" office:boolean-value="true"/><table:table-cell table:number-columns-spanned="2" table:number-rows-spanned="1" office:value-type="string"><text:p>comb</text:p></table:table-cell><table:covered-table-cell/><table:table-cell table:number-columns-repeated="1019"/></table:table-row>
 <table:table-row><table:table-cell table:style-name="ce4" office:value-type="currency" office:currency="EUR" office:value="-1234.5"/><table:table-cell table:style-name="ce5" office:value-type="time" office:time-value="PT36H30M00S"/><table:table-cell table:formula="of:=1/0" office:value-type="float" office:value="0" calcext:value-type="error"><text:p>#DIV/0!</text:p></table:table-cell><table:table-cell office:value-type="string"><text:p><text:a xlink:href="https://example.com/">enlace</text:a></text:p></table:table-cell><table:table-cell table:formula="of:=Rango*2" office:value-type="float" office:value="6"/></table:table-row>
 <table:table-row table:number-rows-repeated="2"><table:table-cell office:value-type="string"><text:p>repe</text:p></table:table-cell><table:table-cell table:content-validation-name="val1"/></table:table-row>
 <table:table-row table:number-rows-repeated="1048570"><table:table-cell table:number-columns-repeated="1024"/></table:table-row>
 <calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="Datos.B1:Datos.B10"><calcext:condition calcext:apply-style-name="Malo" calcext:value="&gt;2" calcext:base-cell-address="Datos.B1"/><calcext:condition calcext:apply-style-name="Malo" calcext:value="formula-is(MOD([.B1];2)=0)" calcext:base-cell-address="Datos.B1"/></calcext:conditional-format></calcext:conditional-formats>
</table:table>
<table:table table:name="Otra" table:style-name="ta1"><table:table-row><table:table-cell office:value-type="float" office:value="2"/><table:table-cell table:formula="of:=COM.MICROSOFT.IFS([.A1]&gt;1;&quot;a&quot;;TRUE();&quot;b&quot;)" office:value-type="string" office:string-value="a"><text:p>a</text:p></table:table-cell></table:table-row></table:table>
<table:table table:name="Oculta" table:style-name="ta2"><table:table-row><table:table-cell office:value-type="string"><text:p>x</text:p></table:table-cell></table:table-row></table:table>
<table:named-expressions><table:named-range table:name="Rango" table:base-cell-address="$Datos.$A$1" table:cell-range-address="$Datos.$B$1"/></table:named-expressions>
<table:database-ranges><table:database-range table:name="__Anonymous_Sheet_DB__0" table:target-range-address="Datos.A1:Datos.C3" table:display-filter-buttons="true"/></table:database-ranges>
"##;

const STYLES: &str = r##"<style:style style:name="Malo" style:family="table-cell" style:parent-style-name="Default"><style:table-cell-properties fo:background-color="#ffc7ce"/><style:text-properties fo:color="#9c0006"/></style:style>"##;

const SETTINGS: &str = r##"<config:config-item-set config:name="ooo:view-settings"><config:config-item-map-indexed config:name="Views"><config:config-item-map-entry><config:config-item-map-named config:name="Tables"><config:config-item-map-entry config:name="Datos"><config:config-item config:name="HorizontalSplitMode" config:type="short">2</config:config-item><config:config-item config:name="VerticalSplitMode" config:type="short">2</config:config-item><config:config-item config:name="HorizontalSplitPosition" config:type="int">1</config:config-item><config:config-item config:name="VerticalSplitPosition" config:type="int">1</config:config-item><config:config-item config:name="PositionRight" config:type="int">1</config:config-item><config:config-item config:name="PositionBottom" config:type="int">1</config:config-item></config:config-item-map-entry></config:config-item-map-named><config:config-item config:name="ActiveTable" config:type="string">Otra</config:config-item></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set>"##;

pub(super) fn sample() -> Vec<u8> {
    ods(AUTO, BODY, STYLES, SETTINGS)
}

#[test]
fn full_ods_to_xlsx() {
    let x = to_xlsx(&sample()).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    let l = workbook(&x.bytes);
    assert_eq!(l.sheets.len(), 3);
    assert_eq!(l.sheets[0].name, "Datos");
    assert!(l.sheets[2].hidden && !l.sheets[0].hidden);
    assert_eq!(l.active, 1);
    let h = &l.sheets[0];
    assert_eq!(show(&l, 0, "A1"), "Hola mundo");
    assert_eq!(show(&l, 0, "B1"), "3");
    assert_eq!(formula(&l, 0, "C1").as_deref(), Some("SUM(B1,Otra!A1)"));
    assert_eq!(show(&l, 0, "C1"), "5");
    assert_eq!(show(&l, 0, "A2"), "15/03/2024");
    assert_eq!(show(&l, 0, "B2"), "12,50%");
    assert_eq!(show(&l, 0, "C2"), "VERDADERO");
    assert_eq!(formula(&l, 0, "C2").as_deref(), Some("IF(ISERROR(1/0),TRUE(),FALSE())"));
    assert_eq!(show(&l, 0, "A3"), "-1.234,50 €");
    assert_eq!(show(&l, 0, "B3"), "36:30");
    assert_eq!(show(&l, 0, "C3"), "#¡DIV/0!");
    assert_eq!(show(&l, 0, "D3"), "enlace");
    assert_eq!(h.link(2, 3), Some("https://example.com/"));
    assert_eq!(formula(&l, 0, "E3").as_deref(), Some("Rango*2"));
    assert_eq!(show(&l, 0, "A5"), "repe");
    assert_eq!(h.merged_at(1, 3).map(|r| r.a1()), Some("D2:E2".into()));
    assert_eq!(h.comments.get(&(0, 3)).map(|s| s.contains("Nota")), Some(true));
    assert_eq!(h.frozen, (1, 1));
    assert!(h.filter.is_some());
    assert_eq!(h.conditional.len(), 2);
    assert!(h.tab_color.is_some());
    // 4 cm column and 1 cm row.
    assert!((h.width.size(0) - 151.).abs() < 2., "{}", h.width.size(0));
    assert!((h.height.size(0) - 37.8).abs() < 1., "{}", h.height.size(0));
    // Style of A1: bold, red, 14 pt, yellow background, centred.
    let e = l.styles.style(h.cell(0, 0).unwrap().style);
    let f = l.styles.font(e);
    assert!(f.bold && f.underline);
    assert_eq!(f.color, Some(0xFF0000));
    assert_eq!(f.size, 14.);
    assert_eq!(e.fill, Some(0xFFFF00));
    assert!(e.wrap_text);
    assert_eq!(e.rotation, 90);
    assert_eq!(l.rich_runs(h.cell(0, 0).unwrap()).map(|r| r.len()), Some(2));
    assert_eq!(show(&l, 1, "B1"), "a");
    assert_eq!(formula(&l, 1, "B1").as_deref(), Some("_xlfn.IFS(A1>1,\"a\",TRUE(),\"b\")"));
    assert!(l.names.iter().any(|n| n.name == "Rango"));
    let (areas, titles) = l.print_area(0);
    assert_eq!(areas.first().map(|r| r.a1()), Some("A1:D3".into()));
    assert_eq!(titles, Some((0, 0)));
    // The list validation reaches the XLSX.
    let mut q = Package::from_bytes(x.bytes.clone()).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(s.contains("<dataValidation type=\"list\" allowBlank=\"1\" showErrorMessage=\"1\" errorTitle=\"Mal\" error=\"Elige si o no\" sqref=\"D1 B4:B5\"><formula1>&quot;si,no&quot;</formula1>"), "{s}");
}

/// Found by the fuzzer: the name of each sheet was compared with all the others for every number
/// tried; 2 KB with 20,000 sheets of the same name never ended.
#[test]
fn many_sheets_with_the_same_name_are_cheap() {
    let t = testdir::CpuTimer::start();
    let x = to_xlsx(&ods("", &"<table:table table:name=\"Hoja\"/>".repeat(3000), "", "")).unwrap();
    assert!(t.elapsed().as_secs_f64() < 2., "{:?}", t.elapsed());
    let l = workbook(&x.bytes);
    assert_eq!([0, 1, 2999].map(|i| l.sheets[i].name.as_str()), ["Hoja", "Hoja_2", "Hoja_3000"]);
}

/// Found by the fuzzer: 700 bytes with a filled row repeated a million times took 2 GB, and then
/// the sheet was too large to be read.
#[test]
fn a_full_row_repeated_to_the_end() {
    let row = |n: u32| format!("<table:table-row table:number-rows-repeated=\"{n}\"><table:table-cell office:value-type=\"float\" office:value=\"7\" table:number-columns-repeated=\"16384\"/></table:table-row>");
    let x = to_xlsx(&ods("", &format!("<table:table table:name=\"H\">{}</table:table>", row(1_048_576)), "", "")).unwrap();
    assert!(x.warnings.iter().any(|w| w.contains("faltan filas")), "{:?}", x.warnings);
    let mut q = Package::from_bytes(x.bytes).unwrap();
    assert!(q.part("xl/worksheets/sheet1.xml").unwrap().len() < 100 << 20);
    // A whole column filled is not cut.
    let one = row(1_048_576).replace("16384", "1");
    let x = to_xlsx(&ods("", &format!("<table:table table:name=\"H\">{one}</table:table>"), "", "")).unwrap();
    assert!(!x.warnings.iter().any(|w| w.contains("faltan filas")), "{:?}", x.warnings);
}

/// Found by the fuzzer: 4 KB with a thousand rows of 16,384 equal cells took half a gigabyte, and
/// the sheet that came out was too large to be read.
#[test]
fn many_full_rows() {
    let row = |c: u32| format!("<table:table-row table:number-rows-repeated=\"3\"><table:table-cell office:value-type=\"float\" office:value=\"7\" table:number-columns-repeated=\"{c}\"/></table:table-row>");
    let read = |c: u32, n: usize| to_xlsx(&ods("", &format!("<table:table table:name=\"H\">{}</table:table>", row(c).repeat(n)), "", "")).unwrap();
    let x = read(404_040, 1000);
    assert!(x.warnings.iter().any(|w| w.contains("faltan celdas")), "{:?}", x.warnings);
    let mut q = Package::from_bytes(x.bytes).unwrap();
    assert!(q.part("xl/worksheets/sheet1.xml").unwrap().len() < 300 << 20);
    // A sheet of a thousand columns of zeros is whole, and so are some full rows.
    for (c, n) in [(1000, 400), (16_384, 20)] {
        let x = read(c, n);
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        assert_eq!(workbook(&x.bytes).sheets[0].used, (n as u32 * 3, c));
    }
}

/// The same sheet thousands of times in the list of an XLSX: 15 KB took more than 1 GB.
#[test]
fn a_sheet_listed_thousands_of_times() {
    let mut q = spreadsheet::blank::template("H");
    let x = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
    let list: String = (0..1000).map(|i| format!("<sheet name=\"H{i}\" sheetId=\"{}\" r:id=\"rId1\"/>", i + 1)).collect();
    let (a, b) = (x.find("<sheet ").unwrap(), x.find("</sheets>").unwrap());
    q.set("xl/workbook.xml", format!("{}{list}{}", &x[..a], &x[b..]).into_bytes());
    let b = q.write().unwrap();
    let l = workbook(&b);
    // They stay in the list, so that nothing changes its place, but only the first ones are read.
    assert_eq!((l.sheets.len(), l.sheets.iter().filter(|h| !h.truncated).count()), (1000, 1 + ooxml::Repeats::MAX));
    assert!(from_xlsx(&b).is_err());
}

/// Ranges with tables over whole rows with the same header, and one written backwards.
#[test]
fn wide_tables_are_cheap() {
    let row = r#"<table:table table:name="H"><table:table-row><table:table-cell office:value-type="string" table:number-columns-repeated="16384"><text:p>a</text:p></table:table-cell></table:table-row></table:table>"#;
    let range = |i: usize, a: &str| format!("<table:database-range table:name=\"Tabla_{i}\" table:target-range-address=\"{a}\" table:display-filter-buttons=\"true\"/>");
    let read = |r: String| to_xlsx(&ods("", &format!("{row}<table:database-ranges>{r}</table:database-ranges>"), "", "")).unwrap().bytes;
    let t = testdir::CpuTimer::start();
    let x = read((0..500).map(|i| range(i, "H.A1:H.XFD5")).collect());
    assert!(t.elapsed().as_secs_f64() < 5., "{:?}", t.elapsed());
    let mut q = Package::from_bytes(x).unwrap();
    // As many as fit in the columns that all the tables may have.
    let tables = q.names().filter(|n| n.starts_with("xl/tables/")).count();
    assert_eq!(tables, 8);
    let s = String::from_utf8(q.part("xl/tables/table1.xml").unwrap()).unwrap();
    assert!(s.contains("name=\"a\"/>") && s.contains("name=\"a16384\"/>"));
    let l = workbook(&read(range(1, "H.C5:H.A1")));
    assert_eq!(l.sheets[0].tables[0].range, spreadsheet::Range::read("A1:C5").unwrap());
}

#[test]
fn huge_repeats_are_cheap() {
    let auto = r##"<style:style style:name="co1" style:family="table-column"><style:table-column-properties style:column-width="2cm"/></style:style><style:style style:name="ce1" style:family="table-cell"><style:table-cell-properties fo:background-color="#ff0000"/></style:style><style:style style:name="ro1" style:family="table-row"><style:table-row-properties style:row-height="0.6cm" style:use-optimal-row-height="false"/></style:style>"##;
    let body = r#"<table:table table:name="H"><table:table-column table:style-name="co1" table:number-columns-repeated="16384" table:default-cell-style-name="ce1"/>
      <table:table-row><table:table-cell office:value-type="float" office:value="1"/><table:table-cell table:style-name="Default" table:number-columns-repeated="16383"/></table:table-row>
      <table:table-row table:style-name="ro1" table:number-rows-repeated="1048575"><table:table-cell table:number-columns-repeated="16384"/></table:table-row></table:table>
      <table:table table:name="G"><table:table-row table:number-rows-repeated="1000000"><table:table-cell table:style-name="ce1" table:number-columns-repeated="16384"/></table:table-row><table:table-row><table:table-cell office:value-type="string"><text:p>fin</text:p></table:table-cell></table:table-row></table:table>"#;
    let t = testdir::CpuTimer::start();
    let x = to_xlsx(&ods(auto, body, "", "")).unwrap();
    assert!(t.elapsed().as_secs_f64() < 2., "{:?}", t.elapsed());
    assert!(x.bytes.len() < 200_000, "{}", x.bytes.len());
    let l = workbook(&x.bytes);
    assert_eq!(show(&l, 0, "A1"), "1");
    // The empty 0.6 cm rows become the default height.
    assert!((l.sheets[0].height.size(5) - 22.7).abs() < 1., "{}", l.sheets[0].height.size(5));
    assert_eq!(show(&l, 1, "A1000001"), "fin");
}

/// A book of one sheet, `H`, with that inside and that more in the workbook.
pub(super) fn xlsx_with(inside: &str, more: &str) -> Vec<u8> {
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    Package::new(&[
        ("_rels/.rels", &format!("<Relationships><Relationship Id=\"a\" Type=\"{r}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", &format!("<workbook xmlns=\"{M}\" xmlns:r=\"{r}\"><sheets><sheet name=\"H\" sheetId=\"1\" r:id=\"h\"/></sheets>{more}</workbook>")),
        ("xl/_rels/workbook.xml.rels", &format!("<Relationships><Relationship Id=\"h\" Type=\"{r}/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>")),
        ("xl/worksheets/sheet1.xml", &format!("<worksheet xmlns=\"{M}\">{inside}</worksheet>")),
    ])
    .write()
    .unwrap()
}

/// Equal cells, one after another to the side or down, have each their link.
#[test]
fn equal_cells_keep_all_their_links() {
    let cell = "<table:table-cell table:number-columns-repeated=\"2\" office:value-type=\"string\"><text:p><text:a xlink:href=\"https://example.org/\">w</text:a></text:p></table:table-cell>";
    let body = format!("<table:table table:name=\"H\"><table:table-row table:number-rows-repeated=\"3\">{cell}</table:table-row></table:table>");
    let l = workbook(&to_xlsx(&ods("", &body, "", "")).unwrap().bytes);
    let mut v: Vec<_> = l.sheets[0].links.iter().map(|x| x.range.a1()).collect();
    v.sort();
    assert_eq!(v, ["A1", "A2", "A3", "B1", "B2", "B3"]);
    let again = to_xlsx(&from_xlsx(&to_xlsx(&ods("", &body, "", "")).unwrap().bytes).unwrap().bytes).unwrap();
    assert_eq!(workbook(&again.bytes).sheets[0].links.len(), 6);
}

/// Found by the fuzzer: a merged range down to the last row was written as a million single
/// rows of covered cells; a 5 KB XLSX took 450 MB to save as ODS.
#[test]
fn tall_merge_is_written_in_repeated_rows() {
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let sheet = format!(r#"<worksheet xmlns="{M}"><sheetData><row r="1"><c r="A1"><v>1</v></c></row><row r="2"><c r="C2"><v>2</v></c></row></sheetData><mergeCells><mergeCell ref="C2:D1048576"/><mergeCell ref="F5:F9"/><mergeCell ref="E7:E8"/></mergeCells></worksheet>"#);
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut q = Package::new(&[
        ("_rels/.rels", &format!("<Relationships><Relationship Id=\"a\" Type=\"{r}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", &format!("<workbook xmlns=\"{M}\" xmlns:r=\"{r}\"><sheets><sheet name=\"H\" sheetId=\"1\" r:id=\"h\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", &format!("<Relationships><Relationship Id=\"h\" Type=\"{r}/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>")),
        ("xl/worksheets/sheet1.xml", &sheet),
    ]);
    let o = from_xlsx(&q.write().unwrap()).unwrap();
    let content = Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap();
    assert!(content.len() < 20_000, "{} bytes", content.len());
    let l = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    let h = &l.sheets[0];
    assert_eq!(show(&l, 0, "C2"), "2");
    for (cell, range) in [("D1048576", "C2:D1048576"), ("F7", "F5:F9"), ("E8", "E7:E8")] {
        let (f, c) = spreadsheet::cell_ref(cell).unwrap();
        assert_eq!(h.merged_at(f, c).map(|r| r.a1()).as_deref(), Some(range), "{cell}");
    }
    assert_eq!(h.merged_at(9, 5), None);
}

/// Found by the fuzzer: a huge number in a cell with a date format overflowed while it was
/// written as an ODS date.
#[test]
fn huge_number_with_date_format() {
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let sheet = format!(r#"<worksheet xmlns="{M}"><sheetData><row r="1"><c r="A1" s="1"><v>1e308</v></c><c r="B1" s="1"><v>inf</v></c><c r="C1" s="1"><v>45366</v></c></row></sheetData></worksheet>"#);
    let mut q = Package::new(&[
        ("_rels/.rels", &format!("<Relationships><Relationship Id=\"a\" Type=\"{r}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", &format!("<workbook xmlns=\"{M}\" xmlns:r=\"{r}\"><sheets><sheet name=\"H\" sheetId=\"1\" r:id=\"h\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", &format!("<Relationships><Relationship Id=\"h\" Type=\"{r}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"s\" Type=\"{r}/styles\" Target=\"styles.xml\"/></Relationships>")),
        ("xl/worksheets/sheet1.xml", &sheet),
        ("xl/styles.xml", &format!("<styleSheet xmlns=\"{M}\"><cellXfs><xf/><xf numFmtId=\"14\"/></cellXfs></styleSheet>")),
    ]);
    let o = from_xlsx(&q.write().unwrap()).unwrap();
    let content = String::from_utf8(Package::from_bytes(o.bytes).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(content.contains("office:date-value=\"2024-03-15\""), "{content}");
    assert!(content.contains("office:value=\"1e308\"") || content.contains("office:value=\"1E308\""), "{content}");
}

/// Hand-made XLSX with the most common features.
pub(super) fn xlsx() -> Vec<u8> {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let sheet1 = format!(
        r#"<worksheet xmlns="{M}" xmlns:r="{R}"><sheetPr><tabColor rgb="FF0000FF"/></sheetPr><sheetViews><sheetView tabSelected="1" workbookViewId="0"><pane xSplit="1" ySplit="2" topLeftCell="B3" activePane="bottomRight" state="frozen"/><selection pane="bottomRight" activeCell="C4" sqref="C4"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="20" customWidth="1"/><col min="3" max="4" width="5" hidden="1" customWidth="1"/></cols><sheetData>
<row r="1" ht="30" customHeight="1"><c r="A1" s="1" t="s"><v>0</v></c><c r="B1"><v>1.5</v></c><c r="C1"><f>SUM(B1:B3)*2</f><v>5.5</v></c><c r="D1" t="s"><v>1</v></c></row>
<row r="2"><c r="A2" s="2"><v>45366</v></c><c r="B2" s="3"><v>0.25</v></c><c r="C2" t="b"><v>1</v></c><c r="E2" t="e"><v>#N/A</v></c></row>
<row r="3"><c r="A3" t="inlineStr"><is><t>  dos  espacios</t></is></c><c r="B3"><f t="shared" ref="B3:B5" si="0">F3+1</f><v>1</v></c></row>
<row r="4" hidden="1"><c r="B4"><f t="shared" si="0"/><v>-1233.5</v></c><c r="F4" s="4"><v>-1234.5</v></c></row>
<row r="5"><c r="B5"><f t="shared" si="0"/><v>1</v></c><c r="C5" t="str"><f>_xlfn.CONCAT("a","b")</f><v>ab</v></c><c r="D5"><f>'Hoja dos'!A1+Total</f><v>3.5</v></c></row>
<row r="8"><c r="A8" s="5"><v>0.5</v></c></row>
</sheetData><autoFilter ref="A1:C5"/><mergeCells count="1"><mergeCell ref="A6:B7"/></mergeCells><conditionalFormatting sqref="B1:B5"><cfRule type="cellIs" dxfId="0" priority="1" operator="greaterThan"><formula>1</formula></cfRule><cfRule type="colorScale" priority="2"><colorScale><cfvo type="min"/><cfvo type="max"/><color rgb="FFF8696B"/><color rgb="FF63BE7B"/></colorScale></cfRule></conditionalFormatting><dataValidations count="1"><dataValidation type="list" allowBlank="1" showErrorMessage="1" sqref="G1:G4"><formula1>"uno,dos"</formula1></dataValidation></dataValidations><hyperlinks><hyperlink ref="D1" r:id="rId1"/></hyperlinks><pageMargins left="0.5" right="0.5" top="1" bottom="1" header="0.4" footer="0.4"/><pageSetup paperSize="9" orientation="landscape" scale="80"/><headerFooter><oddHeader>&amp;CInforme &amp;A</oddHeader><oddFooter>&amp;RPágina &amp;P de &amp;N</oddFooter></headerFooter></worksheet>"#
    );
    let sheet2 = format!(r#"<worksheet xmlns="{M}"><sheetData><row r="1"><c r="A1"><v>2</v></c></row></sheetData></worksheet>"#);
    let styles = format!(
        r##"<styleSheet xmlns="{M}"><numFmts count="2"><numFmt numFmtId="164" formatCode="#,##0.00\ &quot;€&quot;;[Red]\-#,##0.00\ &quot;€&quot;"/><numFmt numFmtId="165" formatCode="[h]:mm"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><i/><sz val="14"/><color rgb="FFFF0000"/><name val="Arial"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor theme="4"/></patternFill></fill></fills><borders count="2"><border/><border><left style="thin"><color rgb="FF000000"/></left><right style="thin"><color rgb="FF000000"/></right><top style="thin"><color rgb="FF000000"/></top><bottom style="double"><color rgb="FF000000"/></bottom></border></borders><cellXfs count="6"><xf/><xf fontId="1" fillId="2" borderId="1" applyFont="1"><alignment horizontal="center" vertical="center" wrapText="1"/></xf><xf numFmtId="14"/><xf numFmtId="10"/><xf numFmtId="164"/><xf numFmtId="165"/></cellXfs><dxfs count="1"><dxf><font><b/><color rgb="FF9C0006"/></font><fill><patternFill><bgColor rgb="FFFFC7CE"/></patternFill></fill></dxf></dxfs></styleSheet>"##
    );
    let mut q = Package::new(&[
        ("[Content_Types].xml", "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/></Types>"),
        ("_rels/.rels", &format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", &format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><bookViews><workbookView activeTab=\"0\"/></bookViews><sheets><sheet name=\"Uno\" sheetId=\"1\" r:id=\"rId1\"/><sheet name=\"Hoja dos\" sheetId=\"2\" state=\"hidden\" r:id=\"rId2\"/></sheets><definedNames><definedName name=\"Total\">Uno!$B$1</definedName><definedName name=\"Tasa\" localSheetId=\"1\">'Hoja dos'!$A$1:$A$2</definedName><definedName name=\"_xlnm.Print_Area\" localSheetId=\"0\">Uno!$A$1:$D$5</definedName><definedName name=\"_xlnm.Print_Titles\" localSheetId=\"0\">Uno!$1:$1</definedName></definedNames></workbook>")),
        ("xl/_rels/workbook.xml.rels", &format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet2.xml\"/><Relationship Id=\"rId3\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId4\" Type=\"{R}/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>")),
        ("xl/worksheets/sheet1.xml", &sheet1),
        ("xl/worksheets/_rels/sheet1.xml.rels", &format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/hyperlink\" Target=\"https://example.com/\" TargetMode=\"External\"/><Relationship Id=\"rId2\" Type=\"{R}/comments\" Target=\"../comments1.xml\"/></Relationships>")),
        ("xl/comments1.xml", &format!("<comments xmlns=\"{M}\"><authors><author>Ana</author></authors><commentList><comment ref=\"B2\" authorId=\"0\"><text><t>Ojo aquí</t></text></comment></commentList></comments>")),
        ("xl/worksheets/sheet2.xml", &sheet2),
        ("xl/styles.xml", &styles),
        ("xl/sharedStrings.xml", &format!("<sst xmlns=\"{M}\"><si><r><rPr><b/></rPr><t>Título</t></r><r><t xml:space=\"preserve\"> normal</t></r></si><si><t>web</t></si></sst>")),
    ]);
    q.write().unwrap()
}

fn check_xlsx(l: &Workbook) {
    assert_eq!(l.sheets.len(), 2);
    assert_eq!(l.sheets[1].name, "Hoja dos");
    assert!(l.sheets[1].hidden);
    let h = &l.sheets[0];
    assert_eq!(show(l, 0, "A1"), "Título normal");
    assert_eq!(show(l, 0, "B1"), "1,5");
    assert_eq!(formula(l, 0, "C1").as_deref(), Some("SUM(B1:B3)*2"));
    assert_eq!(show(l, 0, "C1"), "5,5");
    assert_eq!(show(l, 0, "A2"), "15/03/2024");
    assert_eq!(show(l, 0, "B2"), "25,00%");
    assert_eq!(show(l, 0, "C2"), "VERDADERO");
    assert_eq!(show(l, 0, "E2"), "#N/D");
    assert_eq!(show(l, 0, "A3"), "  dos  espacios");
    assert_eq!(formula(l, 0, "B4").as_deref(), Some("F4+1"));
    assert_eq!(formula(l, 0, "B5").as_deref(), Some("F5+1"));
    assert_eq!(show(l, 0, "F4"), "-1.234,50 €");
    assert_eq!(formula(l, 0, "C5").as_deref(), Some("_xlfn.CONCAT(\"a\",\"b\")"));
    assert_eq!(show(l, 0, "C5"), "ab");
    assert_eq!(formula(l, 0, "D5").as_deref(), Some("'Hoja dos'!A1+Total"));
    assert_eq!(show(l, 0, "A8"), "12:00");
    assert_eq!(h.merged_at(5, 0).map(|r| r.a1()), Some("A6:B7".into()));
    assert_eq!(h.link(0, 3), Some("https://example.com/"));
    assert!(h.comments.get(&(1, 1)).is_some_and(|c| c.contains("Ojo aquí")));
    assert_eq!(h.frozen, (2, 1));
    assert!(h.filter.is_some());
    assert_eq!(h.conditional.len(), 2);
    assert_eq!(h.tab_color, Some(0x0000FF));
    assert!((h.width.size(0) - 140.).abs() < 2., "{}", h.width.size(0));
    assert_eq!(h.width.size(2), 0.);
    assert!((h.height.size(0) - 40.).abs() < 1., "{}", h.height.size(0));
    assert_eq!(h.height.size(3), 0.);
    let e = l.styles.style(h.cell(0, 0).unwrap().style);
    let f = l.styles.font(e);
    assert!(f.bold && f.italic);
    assert_eq!((f.name.as_str(), f.size, f.color), ("Arial", 14., Some(0xFF0000)));
    assert_eq!(e.fill, Some(0x4472C4));
    assert!(e.wrap_text);
    assert!(l.styles.border(e).bottom.is_some());
    assert_eq!(l.rich_runs(h.cell(0, 0).unwrap()).map(|r| r.len()), Some(2));
    assert!(l.names.iter().any(|n| n.name == "Total"));
    // A name of one sheet only keeps its scope.
    assert!(l.names.iter().any(|n| n.name == "Tasa" && n.sheet == Some(1) && n.formula == "'Hoja dos'!$A$1:$A$2"), "{:?}", l.names);
    let (areas, titles) = l.print_area(0);
    assert_eq!(areas.first().map(|r| r.a1()), Some("A1:D5".into()));
    assert_eq!(titles, Some((0, 0)));
    assert!(h.print.paper.0 > h.print.paper.1, "apaisado");
    assert!((h.print.scale - 0.8).abs() < 0.01);
    assert!(h.print.header.contains("Informe &A"), "{}", h.print.header);
    assert!(h.print.footer.contains("&P"), "{}", h.print.footer);
}

#[test]
fn xlsx_to_ods_and_back() {
    let original = workbook(&xlsx());
    check_xlsx(&original);
    let o = from_xlsx(&xlsx()).unwrap();
    assert!(super::super::kind(&o.bytes) == Some(crate::Kind::Sheet));
    let x = to_xlsx(&o.bytes).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    check_xlsx(&workbook(&x.bytes));
    // And a second round trip changes nothing.
    let o2 = from_xlsx(&x.bytes).unwrap();
    let x2 = to_xlsx(&o2.bytes).unwrap();
    check_xlsx(&workbook(&x2.bytes));
}

#[test]
fn ods_to_xlsx_and_back() {
    let x = to_xlsx(&sample()).unwrap();
    let o = from_xlsx(&x.bytes).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let x2 = to_xlsx(&o.bytes).unwrap();
    let (a, b) = (workbook(&x.bytes), workbook(&x2.bytes));
    assert_eq!(a.sheets.len(), b.sheets.len());
    for (i, (ha, hb)) in a.sheets.iter().zip(&b.sheets).enumerate() {
        assert_eq!(ha.name, hb.name);
        assert_eq!(ha.hidden, hb.hidden);
        assert_eq!(ha.frozen, hb.frozen);
        assert_eq!(ha.merged, hb.merged);
        assert_eq!(ha.comments.len(), hb.comments.len());
        assert_eq!(ha.conditional.len(), hb.conditional.len(), "hoja {i}");
        for f in 0..8 {
            for c in 0..6 {
                assert_eq!(a.visible(ha, f, c), b.visible(hb, f, c), "hoja {i} celda {f},{c}");
                assert_eq!(ha.formula(f, c), hb.formula(f, c), "hoja {i} celda {f},{c}");
                if let (Some(x), Some(y)) = (ha.cell(f, c), hb.cell(f, c)) {
                    let (ea, eb) = (a.styles.style(x.style), b.styles.style(y.style));
                    let (fa, fb) = (a.styles.font(ea), b.styles.font(eb));
                    assert_eq!((fa.bold, fa.color, fa.size), (fb.bold, fb.color, fb.size), "hoja {i} celda {f},{c}");
                    assert_eq!(ea.fill, eb.fill);
                }
            }
        }
        assert!((ha.width.size(0) - hb.width.size(0)).abs() < 1.);
        assert!((ha.height.size(0) - hb.height.size(0)).abs() < 1.);
    }
}

#[test]
fn edit_and_save() {
    let x = to_xlsx(&sample()).unwrap();
    let mut l = workbook(&x.bytes);
    let mut e = spreadsheet::edit::Editor::new(x.bytes.clone(), false).unwrap();
    e.write(&mut l, 0, vec![(9, 0, "nuevo".into()), (9, 1, "=B1*10".into())]).unwrap();
    let b = e.bytes(&l).unwrap();
    let o = from_xlsx(&b).unwrap();
    let l2 = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(show(&l2, 0, "A10"), "nuevo");
    assert_eq!(formula(&l2, 0, "B10").as_deref(), Some("B1*10"));
    assert_eq!(show(&l2, 0, "B10"), "30");
    assert_eq!(show(&l2, 0, "A1"), "Hola mundo");
}

#[test]
fn flat_fods() {
    let c = format!(
        "<?xml version=\"1.0\"?><office:document {NS} office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:styles><style:style style:name=\"Default\" style:family=\"table-cell\"/></office:styles><office:automatic-styles>{AUTO}</office:automatic-styles><office:body><office:spreadsheet>{BODY}</office:spreadsheet></office:body></office:document>"
    );
    let x = to_xlsx(c.as_bytes()).unwrap();
    let l = workbook(&x.bytes);
    assert_eq!(show(&l, 0, "A2"), "15/03/2024");
    assert_eq!(formula(&l, 0, "C1").as_deref(), Some("SUM(B1,Otra!A1)"));
}

#[test]
fn broken_inputs_do_not_crash() {
    assert!(to_xlsx(b"").is_err());
    assert!(to_xlsx(b"no es nada").is_err());
    assert!(from_xlsx(b"PK\x03\x04roto").is_err());
    assert!(to_xlsx(&ods("", "<table:table table:name=\"A\"><table:table-row>", "", "")).is_err());
    let text = ods("", "<text:p>hola</text:p>", "", "");
    let _ = to_xlsx(&text);
    // Random mutations of the sample: no panics or hangs.
    let base = sample();
    let xl = xlsx();
    let mut s = 0x2545_F491_4F6C_DD1Du64;
    let mut random = |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % n as u64) as usize
    };
    for _ in 0..150 {
        for b in [&base, &xl] {
            let mut v = b.clone();
            for _ in 0..1 + random(8) {
                let i = random(v.len());
                v[i] = random(256) as u8;
            }
            let _ = to_xlsx(&v);
            let _ = from_xlsx(&v);
        }
    }
    // A hand-uncompressed content.xml with broken XML in the middle of a cell.
    let broken = ods("", "<table:table table:name=\"A\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1e400\"/><table:table-cell table:number-columns-repeated=\"99999999999\"/><table:table-cell table:formula=\"of:=[.A1\"/></table:table-row></table:table>", "", "");
    let x = to_xlsx(&broken).unwrap();
    assert!(!x.warnings.is_empty());
    let _ = workbook(&x.bytes);
}

/// 100,000 rows by 10 columns: measured in `--release` with `cargo test -p odf --release -- --ignored performance --nocapture`.
#[test]
#[ignore]
fn performance() {
    let mut c = String::from("<table:table table:name=\"Datos\">");
    for f in 0..100_000 {
        c.push_str("<table:table-row>");
        for k in 0..10 {
            match k {
                0 => c.push_str(&format!("<table:table-cell office:value-type=\"string\"><text:p>fila {f}</text:p></table:table-cell>")),
                9 => c.push_str(&format!("<table:table-cell table:formula=\"of:=SUM([.B{0}:.I{0}])\" office:value-type=\"float\" office:value=\"{1}\"/>", f + 1, f * 8)),
                _ => c.push_str(&format!("<table:table-cell office:value-type=\"float\" office:value=\"{}\"/>", f + k)),
            }
        }
        c.push_str("</table:table-row>");
    }
    c.push_str("</table:table>");
    let o = ods("", &c, "", "");
    drop(c);
    println!("ODS: {} bytes", o.len());
    // Memory: peak of each step above what there was when it started (Linux).
    let mem = |k: &str| -> f64 {
        let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        s.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok()).unwrap_or(0.) / 1024.
    };
    let reset = || {
        let _ = std::fs::write("/proc/self/clear_refs", "5");
        mem("VmRSS:")
    };
    let base = reset();
    let t = std::time::Instant::now();
    let x = to_xlsx(&o).unwrap();
    let t1 = t.elapsed();
    println!("ODS→XLSX {t1:?} ({} bytes), pico +{:.0} MB", x.bytes.len(), mem("VmHWM:") - base);
    let base = reset();
    let t = std::time::Instant::now();
    let l = workbook(&x.bytes);
    let t2 = t.elapsed();
    println!("abrir con hoja {t2:?}, pico +{:.0} MB", mem("VmHWM:") - base);
    assert_eq!(l.sheets[0].num_cells(), 1_000_000);
    drop(l);
    let base = reset();
    let t = std::time::Instant::now();
    let o2 = from_xlsx(&x.bytes).unwrap();
    println!("XLSX→ODS {:?} ({} bytes), pico +{:.0} MB", t.elapsed(), o2.bytes.len(), mem("VmHWM:") - base);
    // Only meaningful in a release build run on its own; other tests running alongside skew it.
    if !cfg!(debug_assertions) {
        assert!(t1.as_secs_f64() + t2.as_secs_f64() < 1.5);
    }
    let _ = Kind::Num;
}

/// LibreOffice opens the ODS files written here and sees the same. Slow (starts soffice): run it with
/// `cargo test -p odf -- --ignored libreoffice`. Uses its own temporary profile and never opens windows.
#[test]
#[ignore]
fn libreoffice_opens_ods() {
    let dir = std::env::var("ODF_TMP").unwrap_or_else(|_| format!("{}/.cache/rustyoffice-tests/odf-lo-{}", std::env::var("HOME").unwrap_or_default(), std::process::id()));
    let dir = std::path::PathBuf::from(dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sal")).unwrap();
    let profile = format!("file://{}", dir.join("perfil").display());
    let soffice = |format: &str, entries: &[std::path::PathBuf]| {
        std::process::Command::new("timeout")
            .args(["120", "soffice", &format!("-env:UserInstallation={profile}"), "--headless", "--norestore", "--convert-to", format, "--outdir"])
            .arg(dir.join("sal"))
            .args(entries)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
    };
    // An ODS made by LibreOffice from an XLSX.
    std::fs::write(dir.join("hecho_por_lo.xlsx"), xlsx()).unwrap();
    let Ok(st) = soffice("ods", &[dir.join("hecho_por_lo.xlsx")]) else {
        eprintln!("sin soffice: se salta");
        return;
    };
    assert!(st.success(), "soffice falló");
    let ods_lo = std::fs::read(dir.join("sal/hecho_por_lo.ods")).unwrap();
    // The ODS files written here; LibreOffice converts them to XLSX and they are compared with what it was given.
    let cases = [("de_xlsx", xlsx()), ("de_ods", to_xlsx(&sample()).unwrap().bytes)];
    let mut entries = vec![dir.join("sal/hecho_por_lo.ods")];
    for (n, x) in &cases {
        std::fs::write(dir.join(format!("{n}.ods")), from_xlsx(x).unwrap().bytes).unwrap();
        entries.push(dir.join(format!("{n}.ods")));
    }
    assert!(soffice("xlsx", &entries).unwrap().success(), "soffice falló");
    let mut even_pages = vec![];
    for (n, x) in &cases {
        let b = std::fs::read(dir.join("sal").join(format!("{n}.xlsx"))).unwrap_or_else(|_| panic!("LibreOffice no convirtió {n}.ods"));
        even_pages.push((n.to_string(), workbook(x), workbook(&b)));
    }
    // LibreOffice's ODS translated here versus the XLSX it produces itself.
    let x = to_xlsx(&ods_lo).unwrap();
    even_pages.push(("ods_de_lo".into(), workbook(&x.bytes), workbook(&std::fs::read(dir.join("sal/hecho_por_lo.xlsx")).unwrap())));
    for (n, a, lo) in &even_pages {
        assert_eq!(a.sheets.len(), lo.sheets.len(), "{n}");
        for (i, (ha, hb)) in a.sheets.iter().zip(&lo.sheets).enumerate() {
            assert_eq!(ha.name, hb.name);
            assert_eq!(ha.hidden, hb.hidden, "{n} hoja {i}");
            assert_eq!(ha.merged, hb.merged, "{n} hoja {i}");
            assert_eq!(ha.comments.len(), hb.comments.len(), "{n} hoja {i}");
            for f in 0..8 {
                for c in 0..7 {
                    let (allowed, vb) = (a.visible(ha, f, c), lo.visible(hb, f, c));
                    assert_eq!(allowed, vb, "{n} hoja {i} celda {}", spreadsheet::Range::single(f, c).a1());
                    // LibreOffice writes TRUE() and drops prefixes; compared without spaces or `_xlfn.`.
                    let clean = |s: Option<String>| s.map(|s| s.replace("_xlfn.", "").replace(' ', ""));
                    // In rich texts LibreOffice moves the cell's font out of the runs; it colours links itself.
                    if let Some((x, y)) = ha.cell(f, c).zip(hb.cell(f, c)).filter(|(x, _)| a.rich_runs(x).is_none() && ha.link(f, c).is_none()) {
                        let (ea, eb) = (a.styles.style(x.style), lo.styles.style(y.style));
                        let (fa, fb) = (a.styles.font(ea), lo.styles.font(eb));
                        let cell = spreadsheet::Range::single(f, c).a1();
                        assert_eq!((fa.bold, fa.italic, fa.underline, fa.color.unwrap_or(0), fa.size), (fb.bold, fb.italic, fb.underline, fb.color.unwrap_or(0), fb.size), "{n} hoja {i} {cell}");
                        assert_eq!((ea.fill, ea.wrap_text, ea.rotation), (eb.fill, eb.wrap_text, eb.rotation), "{n} hoja {i} {cell}");
                        assert_eq!(a.styles.border(ea).bottom.is_some(), lo.styles.border(eb).bottom.is_some(), "{n} hoja {i} {cell}");
                    }
                    // An error typed without a formula can only be a formula in ODF (`NA()`).
                    let bare_error = ha.formula(f, c).is_none() && ha.cell(f, c).is_some_and(|x| x.kind == Kind::Error);
                    if !bare_error {
                        assert_eq!(clean(ha.formula(f, c)), clean(hb.formula(f, c)), "{n} hoja {i} celda {}", spreadsheet::Range::single(f, c).a1());
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Differences in visible values, formulas and fonts between two workbooks (the first `max` rows and columns).
fn differences(a: &Workbook, b: &Workbook, max: u32) -> Vec<String> {
    let mut v = vec![];
    if a.sheets.len() != b.sheets.len() {
        v.push(format!("hojas: {} frente a {}", a.sheets.len(), b.sheets.len()));
    }
    let clean = |s: Option<String>| s.map(|s| s.replace("_xlfn.", "").replace("_xlws.", "").replace(' ', "").to_uppercase());
    for (ha, hb) in a.sheets.iter().zip(&b.sheets) {
        for (k, x, y) in [("combinadas", ha.merged.len(), hb.merged.len()), ("comentarios", ha.comments.len(), hb.comments.len()), ("condicional", ha.conditional.len(), hb.conditional.len())] {
            if x != y {
                v.push(format!("{} {k}: {x} frente a {y}", ha.name));
            }
        }
        for f in 0..max.min(ha.used.0.max(hb.used.0) + 1) {
            for c in 0..max.min(ha.used.1.max(hb.used.1) + 1) {
                let cell = format!("{}!{}", ha.name, spreadsheet::Range::single(f, c).a1());
                let (allowed, vb) = (a.visible(ha, f, c), b.visible(hb, f, c));
                if allowed != vb {
                    v.push(format!("{cell}: «{allowed}» frente a «{vb}»"));
                }
                let (fa, fb) = (clean(ha.formula(f, c)), clean(hb.formula(f, c)));
                if fa != fb && !(fa.is_none() && ha.cell(f, c).is_some_and(|x| x.kind == Kind::Error)) {
                    v.push(format!("{cell}: ={} frente a ={}", fa.unwrap_or_default(), fb.unwrap_or_default()));
                }
                if let Some((x, y)) = ha.cell(f, c).zip(hb.cell(f, c)).filter(|(x, _)| a.rich_runs(x).is_none() && ha.link(f, c).is_none()) {
                    let (ea, eb) = (a.styles.style(x.style), b.styles.style(y.style));
                    let (fa, fb) = (a.styles.font(ea), b.styles.font(eb));
                    if (fa.bold, fa.italic, fa.color.unwrap_or(0), fa.size, ea.fill) != (fb.bold, fb.italic, fb.color.unwrap_or(0), fb.size, eb.fill) {
                        v.push(format!("{cell}: letra o relleno distintos"));
                    }
                }
            }
        }
    }
    v
}

/// Compares the translation of real ODS files with what LibreOffice produces: `ODF_COMPARAR=a.ods:b.ods cargo test -p odf
/// -- --ignored comparar_con_libreoffice --nocapture`. For each ODS: ODS→XLSX here versus LibreOffice, and
/// LibreOffice's XLSX→ODS here→LibreOffice's XLSX versus the original one.
#[test]
#[ignore]
fn compare_with_libreoffice() {
    let Ok(list) = std::env::var("ODF_COMPARAR") else { return };
    let dir = std::path::PathBuf::from(format!("{}/.cache/rustyoffice-tests/odf-cmp-{}", std::env::var("HOME").unwrap_or_default(), std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("vuelta")).unwrap();
    let profile = format!("file://{}", dir.join("perfil").display());
    let soffice = |format: &str, out: &std::path::Path, entries: &[std::path::PathBuf]| {
        let st = std::process::Command::new("timeout")
            .args(["120", "soffice", &format!("-env:UserInstallation={profile}"), "--headless", "--norestore", "--convert-to", format, "--outdir"])
            .arg(out)
            .args(entries)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        assert!(st.is_ok_and(|s| s.success()), "soffice falló");
    };
    let paths: Vec<std::path::PathBuf> = list.split(':').map(Into::into).collect();
    soffice("xlsx", &dir, &paths);
    let mut total = 0;
    let mut turns = vec![];
    for r in &paths {
        let n = r.file_stem().unwrap().to_string_lossy().to_string();
        let t = std::time::Instant::now();
        let x = to_xlsx(&std::fs::read(r).unwrap()).unwrap();
        let ms = t.elapsed().as_millis();
        let lo_xlsx = std::fs::read(dir.join(format!("{n}.xlsx"))).unwrap();
        let d = differences(&workbook(&lo_xlsx), &workbook(&x.bytes), 200);
        println!("{n}: ODS→XLSX {ms} ms, {} diferencias, avisos {:?}", d.len(), x.warnings);
        for l in d.iter().take(40) {
            println!("  {l}");
        }
        total += d.len();
        let o = from_xlsx(&lo_xlsx).unwrap();
        println!("{n}: XLSX→ODS avisos {:?}", o.warnings);
        std::fs::write(dir.join("vuelta").join(format!("{n}.ods")), o.bytes).unwrap();
        turns.push((n, lo_xlsx));
    }
    let entries: Vec<_> = turns.iter().map(|(n, _)| dir.join("vuelta").join(format!("{n}.ods"))).collect();
    std::fs::create_dir_all(dir.join("vuelta2")).unwrap();
    soffice("xlsx", &dir.join("vuelta2"), &entries);
    for (n, lo_xlsx) in &turns {
        let b = std::fs::read(dir.join("vuelta2").join(format!("{n}.xlsx"))).unwrap();
        let d = differences(&workbook(lo_xlsx), &workbook(&b), 200);
        println!("{n}: vuelta por ODS propio, {} diferencias", d.len());
        for l in d.iter().take(40) {
            println!("  {l}");
        }
        total += d.len();
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(total, 0);
}

/// 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8,
    0xCF, 0xC0, 0xF0, 0x1F, 0, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];
#[test]
fn images_round_trip() {
    let png = PNG;
    let body = r#"<table:table table:name="H"><table:shapes><draw:frame draw:name="Logo" svg:width="2cm" svg:height="1cm" svg:x="1cm" svg:y="0.5cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></table:shapes><table:table-row><table:table-cell office:value-type="float" office:value="1"/><table:table-cell><draw:frame table:end-cell-address="H.D6" table:end-x="0cm" table:end-y="0cm" svg:width="3cm" svg:height="2cm" svg:x="0cm" svg:y="0cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></table:table-cell></table:table-row></table:table>"#;
    let mut q = Package::from_bytes(ods("", body, "", "")).unwrap();
    q.set("Pictures/logo.png", png.to_vec());
    let o = q.write().unwrap();
    let x = to_xlsx(&o).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    let l = workbook(&x.bytes);
    let images = |l: &Workbook| l.sheets[0].objects.iter().filter(|o| matches!(&o.content, spreadsheet::Content::Image(b) if b.as_slice() == png)).count();
    assert_eq!(images(&l), 2);
    assert!(l.sheets[0].objects.iter().any(|o| matches!(o.anchor, spreadsheet::Anchor::TwoCell(a, b) if a.col == 1 && b.col == 3 && b.row == 5)));
    // And back in ODS they are still there.
    let o2 = from_xlsx(&x.bytes).unwrap();
    assert!(o2.warnings.is_empty(), "{:?}", o2.warnings);
    let l2 = workbook(&to_xlsx(&o2.bytes).unwrap().bytes);
    assert_eq!(images(&l2), 2);
}

/// A chart of LibreOffice in each kind of anchor: it is read, with its ranges, and saved again.
#[test]
fn charts_round_trip() {
    use spreadsheet::{Anchor, Content};
    let chart = |range: &str| {
        format!(
            r##"<?xml version="1.0" encoding="UTF-8"?><office:document-content {NS} xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0"><office:automatic-styles><style:style style:name="s" style:family="chart"><style:graphic-properties draw:fill-color="#123456"/></style:style></office:automatic-styles><office:body><office:chart><chart:chart xlink:href=".." chart:class="chart:bar"><chart:title><text:p>Ventas</text:p></chart:title><chart:plot-area><chart:axis chart:dimension="x" chart:name="primary-x"><chart:categories table:cell-range-address="H.A2:H.A4"/></chart:axis><chart:axis chart:dimension="y" chart:name="primary-y"/><chart:series chart:style-name="s" chart:values-cell-range-address="{range}" chart:label-cell-address="H.B1:H.B1" chart:class="chart:bar"/></chart:plot-area><table:table table:name="local-table"><table:table-header-rows><table:table-row><table:table-cell/><table:table-cell><text:p>Viejo</text:p><draw:g><svg:desc>H.B1:H.B1</svg:desc></draw:g></table:table-cell></table:table-row></table:table-header-rows><table:table-rows><table:table-row><table:table-cell><text:p>x</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="99"><text:p>99</text:p><draw:g><svg:desc>{range}</svg:desc></draw:g></table:table-cell></table:table-row></table:table-rows></table:table></chart:chart></office:chart></office:body></office:document-content>"##
        )
    };
    let frame = |n: &str, more: &str| format!(r#"<draw:frame draw:name="{n}" svg:width="6cm" svg:height="4cm" svg:x="1cm" svg:y="0.5cm"{more}><draw:object xlink:href="./{n}"/><draw:image xlink:href="./ObjectReplacements/{n}"/></draw:frame>"#);
    let row = |a: &str, b: &str, more: &str| format!(r#"<table:table-row table:style-name="r"><table:table-cell office:value-type="string"><text:p>{a}</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="{b}"/>{more}</table:table-row>"#);
    let body = format!(
        r#"<table:table table:name="H"><table:shapes>{}</table:shapes><table:table-row table:style-name="r"><table:table-cell/><table:table-cell office:value-type="string"><text:p>Total</text:p></table:table-cell><table:table-cell table:number-columns-spanned="2">{}</table:table-cell><table:covered-table-cell>{}</table:covered-table-cell></table:table-row>{}{}{}</table:table>"#,
        frame("Page chart", ""),
        frame("Object 1", r#" table:end-cell-address="H.F6" table:end-x="1cm" table:end-y="0cm""#),
        frame("Object 2", ""),
        row("Ene", "3", ""),
        row("Feb", "5", ""),
        row("Mar", "4", "")
    );
    let auto = r#"<style:style style:name="r" style:family="table-row"><style:table-row-properties style:row-height="2cm" style:use-optimal-row-height="false"/></style:style>"#;
    let mut q = Package::from_bytes(ods(auto, &body, "", "")).unwrap();
    for n in ["Page chart", "Object 1", "Object 2"] {
        q.set(&format!("{n}/content.xml"), chart("H.B2:H.B4").into_bytes());
    }
    let check = |x: &crate::Converted| {
        assert!(x.warnings.is_empty(), "{:?}", x.warnings);
        let l = workbook(&x.bytes);
        let v = &l.sheets[0].objects;
        assert_eq!(v.len(), 3);
        for o in v {
            let Content::Chart(g) = &o.content else { panic!("{o:?}") };
            assert_eq!(g.title.as_deref(), Some("Ventas"));
            // What the cells say, not the old copy.
            let g = l.refreshed_chart(g, 0);
            let s = &g.groups[0].series[0];
            assert_eq!((s.name.as_str(), s.color, &s.categories[..], &s.values[..]), ("Total", Some(0x123456), &["Ene".to_string(), "Feb".into(), "Mar".into()][..], &[Some(3.), Some(5.), Some(4.)][..]));
        }
        let near = |a: f64, b: f64| (a - b).abs() < 0.6;
        let px = 96. / 2.54;
        let find = |f: &dyn Fn(&Anchor) -> bool| v.iter().any(|o| f(&o.anchor));
        assert!(find(&|a| matches!(a, Anchor::TwoCell(a, b) if (a.row, a.col, b.row, b.col) == (0, 2, 5, 5) && near(a.dx, px) && near(a.dy, px / 2.) && near(b.dx, px) && near(b.dy, 0.))), "{v:?}");
        assert!(find(&|a| matches!(a, Anchor::OneCell(a, w, h) if (a.row, a.col) == (0, 3) && near(a.dx, px) && near(*w, 6. * px) && near(*h, 4. * px))), "{v:?}");
        // Fixed on the sheet, from its corner.
        assert!(v.iter().any(|o| { let b = spreadsheet::objects::bbox(&l.sheets[0], &o.anchor); near(b[0], px) && near(b[1], px / 2.) }), "{v:?}");
    };
    let x = to_xlsx(&q.write().unwrap()).unwrap();
    check(&x);
    let o = from_xlsx(&x.bytes).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    check(&to_xlsx(&o.bytes).unwrap());

    // They are changed like any other, and follow the cells.
    use spreadsheet::edit_chart::data_of;
    let mut q = Package::from_bytes(to_xlsx(&o.bytes).unwrap().bytes).unwrap();
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    let chart = |l: &Workbook, k: usize| match &l.sheets[0].objects[k].content {
        Content::Chart(g) => l.refreshed_chart(g, 0),
        x => panic!("{x:?}"),
    };
    assert_eq!(data_of(&chart(&l, 0)).map(|d| d.1), spreadsheet::Range::read("A1:B4"));
    for k in 0..3 {
        let mut g = chart(&l, k);
        g.title = Some(format!("Nuevo {k}"));
        g.groups[0].series[0].color = Some(0xABCDEF);
        e.set_chart(&mut l, 0, k, &g).unwrap();
        e.move_object(&mut l, 0, k, [400., 50. + 300. * k as f64, 320., 240.]).unwrap();
    }
    e.write(&mut l, 0, vec![(1, 1, "30".into())]).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    let l = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    let mut seen: Vec<_> = (0..3).map(|k| {
        let g = chart(&l, k);
        let s = &g.groups[0].series[0];
        assert_eq!((s.color, &s.values[..]), (Some(0xABCDEF), &[Some(30.), Some(5.), Some(4.)][..]));
        let b = spreadsheet::objects::bbox(&l.sheets[0], &l.sheets[0].objects[k].anchor);
        assert!((b[0] - 400.).abs() < 1.5 && (b[2] - 320.).abs() < 1.5 && (b[3] - 240.).abs() < 1.5, "{b:?}");
        g.title.unwrap()
    }).collect();
    seen.sort();
    assert_eq!(seen, ["Nuevo 0", "Nuevo 1", "Nuevo 2"]);
}

/// Sheet and workbook passwords: the ODS key comes back unchanged and the Excel one is recognised.
#[test]
fn password_protection() {
    use ooxml::key::{odf, ODF_LEGACY, ODF_SHA1, ODF_SHA256};
    let sha = odf("abc");
    // Sheet 1: what LibreOffice writes for a password typed in Calc; sheet 2: an Excel hash under SHA-1.
    let body = format!(
        "<table:table table:name=\"A\" table:protected=\"true\" table:protection-key=\"{sha}\" table:protection-key-digest-algorithm=\"{ODF_SHA256}\"><loext:table-protection loext:select-protected-cells=\"true\" loext:select-unprotected-cells=\"true\" loext:insert-rows=\"true\"/><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table>\
         <table:table table:name=\"B\" table:protected=\"true\" table:protection-key=\"4JNY3MAx69V+qfkjRipnoRWyILo=\" table:protection-key-digest-algorithm=\"{ODF_LEGACY}\" loext:protection-key-digest-algorithm-2=\"{ODF_SHA1}\"><table:table-row><table:table-cell/></table:table-row></table:table>"
    );
    let b = ods("", &body, "", "");
    // The ODS helper builds office:spreadsheet bare: lock the structure by hand.
    let mut q = Package::from_bytes(b).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    let c = c.replace("<office:spreadsheet>", &format!("<office:spreadsheet table:structure-protected=\"true\" table:protection-key=\"{sha}\" table:protection-key-digest-algorithm=\"{ODF_SHA256}\">"));
    let c = c.replace(" office:version=\"1.3\">", " xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\" office:version=\"1.3\">");
    q.set("content.xml", c.into_bytes());
    let x = to_xlsx(&q.write().unwrap()).unwrap();
    let l = workbook(&x.bytes);
    let (a, b) = (&l.sheets[0], &l.sheets[1]);
    assert!(a.protected && b.protected && l.structure);
    assert_eq!((a.keys.opener("abc"), a.keys.opener("abd")), (Some(true), Some(false)));
    // The Excel hash is recovered, so Excel can check it too.
    assert_eq!((b.keys.legacy, b.keys.opener("abc")), (Some(0xCC1A), Some(true)));
    assert_eq!(l.workbook_keys.opener("abc"), Some(true));
    use spreadsheet::protection::Permission;
    assert!(a.permissions.allows(Permission::InsertRows) && !a.permissions.allows(Permission::DeleteRows) && a.permissions.allows(Permission::SelectLocked));
    // And back: the same keys and permissions.
    let o = from_xlsx(&x.bytes).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let c = String::from_utf8(Package::from_bytes(o.bytes).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
    assert!(c.contains(&format!("table:protection-key=\"{sha}\" table:protection-key-digest-algorithm=\"{ODF_SHA256}\"")), "{c}");
    assert!(c.contains("table:protection-key=\"4JNY3MAx69V+qfkjRipnoRWyILo=\""));
    assert!(c.contains("<office:spreadsheet table:structure-protected=\"true\" table:protection-key="));
    assert!(c.contains("loext:insert-rows=\"true\"") && !c.contains("loext:delete-rows"));
    assert!(!c.contains("abc"));
}

/// The new password of Excel (SHA-512) has no place in ODF: it is kept for this program, and it is said.
#[test]
fn excel_protection_to_ods() {
    let mut q = spreadsheet::blank::template("H");
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
    q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", "<sheetData/><sheetProtection password=\"CC1A\" sheet=\"1\" formatCells=\"0\"/>").into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let c = String::from_utf8(Package::from_bytes(o.bytes).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
    assert!(c.contains("table:protection-key=\"4JNY3MAx69V+qfkjRipnoRWyILo=\""), "{c}");
    let s2 = s.replace("<sheetData/>", "<sheetData/><sheetProtection algorithmName=\"SHA-512\" hashValue=\"AA==\" saltValue=\"AA==\" spinCount=\"1\" sheet=\"1\"/>");
    q.set("xl/worksheets/sheet1.xml", s2.into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap();
    assert_eq!(o.warnings.len(), 1);
    // A real one, of the sheet and of the structure of the workbook.
    let key = |k: &str, workbook| ooxml::key::Keys::new_items(k, false).attributes(workbook).iter().map(|(n, v)| format!(" {n}=\"{v}\"")).collect::<String>();
    let s3 = s.replace("<sheetData/>", &format!("<sheetData/><sheetProtection{} sheet=\"1\" sort=\"0\"/>", key("de hoja", false)));
    q.set("xl/worksheets/sheet1.xml", s3.into_bytes());
    let w = String::from_utf8(q.part("xl/workbook.xml").unwrap().to_vec()).unwrap();
    q.set("xl/workbook.xml", w.replace("<sheets>", &format!("<workbookProtection{} lockStructure=\"1\"/><sheets>", key("de libro", true))).into_bytes());
    let mut b = q.write().unwrap();
    for _ in 0..2 {
        let o = from_xlsx(&b).unwrap();
        assert_eq!(o.warnings.len(), 2, "{:?}", o.warnings);
        let c = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
        // Protected for anybody, and nothing that would seem a password of theirs.
        assert!(c.contains(" table:protected=\"true\" ro:excel-key=\"SHA-512 100000 ") && c.contains(" table:structure-protected=\"true\" ro:excel-key=") && !c.contains("protection-key"), "{c}");
        b = to_xlsx(&o.bytes).unwrap().bytes;
        let l = workbook(&b);
        assert!(l.structure && l.sheets[0].protected);
        assert_eq!(["de hoja", "de libro", ""].map(|k| l.sheets[0].keys.opener(k)), [Some(true), Some(false), Some(false)]);
        assert_eq!(["de hoja", "de libro"].map(|k| l.workbook_keys.opener(k)), [Some(false), Some(true)]);
    }
    // What is not one is none, and the sheet stays protected.
    let o = from_xlsx(&b).unwrap();
    let mut q = Package::from_bytes(o.bytes).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    q.set("content.xml", c.replace("SHA-512 100000 ", "SHA-512 -1 ").into_bytes());
    let l = workbook(&to_xlsx(&q.write().unwrap()).unwrap().bytes);
    assert!(l.sheets[0].protected && !l.sheets[0].keys.any());
}

#[test]
fn filters_with_conditions() {
    use spreadsheet::filter::{Comparison, Condition, Criterion};
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    let data = [["Nombre", "Importe", "Otro", "Color"], ["Ana", "50", "1", "rojo"], ["Berta", "10", "2", ""], ["Carlos", "30", "3", "azul"], ["Andrés", "40", "4", "rojo"]];
    let v: Vec<(u32, u32, String)> = data.iter().enumerate().flat_map(|(f, x)| x.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, v).unwrap();
    let c = |op, v: &str| Condition { op, value: v.into() };
    let r = spreadsheet::Range { f0: 0, c0: 0, f1: 4, c1: 3 };
    e.filter_by(&mut l, 0, 0, Some(Criterion::Conditions { y: false, list: vec![c(Comparison::Equals, "a*"), c(Comparison::Equals, "*os")] }), Some(r)).unwrap();
    e.filter_by(&mut l, 0, 1, Some(Criterion::Conditions { y: true, list: vec![c(Comparison::GreaterOrEqual, "20"), c(Comparison::LessThan, "50")] }), None).unwrap();
    e.filter_by(&mut l, 0, 2, Some(Criterion::Top { top: false, percent: true, n: 75. }), None).unwrap();
    e.filter_column(&mut l, 0, 3, Some(vec!["rojo".into(), "azul".into(), "".into()])).unwrap();
    let before = l.sheets[0].filter.clone();
    let views = |l: &Workbook| (1..5).filter(|f| l.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>();
    assert_eq!(views(&l), [3]);
    let x = e.bytes(&l).unwrap();
    let o = from_xlsx(&x).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let content = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
    assert!(content.contains("<table:filter><table:filter-or><table:filter-and>"), "{content}");
    assert!(content.contains("table:operator=\"bottom percent\""), "{content}");
    // ODF's names for text conditions, the ones LibreOffice understands.
    assert!(content.contains("table:value=\"a\" table:operator=\"begins-with\"") && content.contains("table:operator=\"ends-with\""), "{content}");
    let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(m.sheets[0].filter, before);
    assert_eq!(views(&m), [3]);
}

/// Years, months and days that are shown go as from one day to another, and the same rows are seen.
#[test]
fn filters_by_date() {
    use spreadsheet::filter::Criterion;
    use spreadsheet::filter_dates::{DateGroup, Dynamic};
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    let data = ["Fecha", "2023-12-31", "2024-01-05", "2024-02-29", "2024-03-01", "2025-07-09", "nada", "=TODAY()"];
    e.write(&mut l, 0, data.iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).collect()).unwrap();
    e.filter_values(&mut l, 0, Some(spreadsheet::Range { f0: 0, c0: 0, f1: 7, c1: 0 })).unwrap();
    let mut trip = |k: Criterion| {
        e.filter_by(&mut l, 0, 0, Some(k), None).unwrap();
        let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
        let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
        let seen = |l: &Workbook| (1..8).filter(|f| l.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>();
        assert_eq!(seen(&m), seen(&l));
        let b = e.bytes(&l).unwrap();
        // The conditions say so themselves, applied again.
        let mut m = m;
        let mut d = spreadsheet::edit::Editor::new(to_xlsx(&o.bytes).unwrap().bytes, false).unwrap();
        let g = m.sheets[0].filter.clone().unwrap();
        assert!(g.active(), "{}", String::from_utf8_lossy(&b[..2]));
        d.reapply_filters(&mut m, 0).unwrap();
        assert_eq!(seen(&m), seen(&l));
        (seen(&l), o.warnings)
    };
    let g = |p, level| DateGroup::of(p, level);
    let dates = |v: &[DateGroup], t: &[&str]| Criterion::Dates { groups: v.iter().copied().collect(), texts: t.iter().map(|t| t.to_string()).collect() };
    assert_eq!(trip(dates(&[g([2024, 0, 0, 0, 0, 0], 1)], &[])), (vec![2, 3, 4], vec![]));
    assert_eq!(trip(dates(&[g([2024, 2, 0, 0, 0, 0], 2), g([2025, 7, 9, 0, 0, 0], 3)], &["nada"])).0, [3, 5, 6]);
    let (seen, w) = trip(Criterion::Dynamic { kind: Dynamic::Today, limits: (None, None) });
    assert!(seen == [7] && w.len() == 1 && w[0].contains("con las fechas"), "{w:?}");
}

/// The same picture in many cells is looked at once.
#[test]
fn a_picture_in_many_cells() {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.resize(4 << 20, 0);
    let b = cell_picture::put(spreadsheet::blank::template("H"), &png, "<rv s=\"0\"><v>0</v><v>5</v><v>x</v></rv>");
    let mut q = Package::from_bytes(b).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let rows: String = (10..4910).map(|f| format!("<row r=\"{f}\"><c r=\"B{f}\" t=\"e\" vm=\"2\"><v>#VALUE!</v></c></row>")).collect();
    q.set("xl/worksheets/sheet1.xml", s.replace("</sheetData>", &(rows + "</sheetData>")).into_bytes());
    let b = q.write().unwrap();
    let t = testdir::CpuTimer::start();
    let o = from_xlsx(&b).unwrap();
    assert!(t.elapsed().as_secs() < 3, "{:?}", t.elapsed());
    let q = Package::from_bytes(o.bytes).unwrap();
    assert_eq!(q.names().filter(|n| n.to_lowercase().starts_with("pictures/")).count(), 1);
}

/// ODS has one colour in a cell: the one halfway.
#[test]
fn gradients_are_one_colour() {
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    let f = spreadsheet::styles::Fancy::Gradient { degrees: 90., from: None, stops: vec![(0., 0xFFFFFF), (1., 0x204060)] };
    e.style(&mut l, 0, spreadsheet::Range::single(0, 0), &|_, _| vec![spreadsheet::Restyle::Fancy(f.clone())]).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.warnings.iter().any(|w| w.contains("degradados")));
    let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(m.styles.style(m.sheets[0].style(0, 0)).fill, Some(0x90A0B0));
}

/// In ODF the document counts as a folder: what is beside it is one step up.
#[test]
fn links_to_files() {
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    let links = ["a%20b/x.pdf", "../y.ods", "file:///casa/z.pdf", "https://example.org/a"];
    for (f, t) in links.iter().enumerate() {
        e.link(&mut l, 0, (f as u32, 0), Some(t.to_string()), Some("x".into())).unwrap();
    }
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    for t in ["../a%20b/x.pdf", "../../y.ods", "file:///casa/z.pdf", "https://example.org/a"] {
        assert!(x.contains(&format!("xlink:href=\"{t}\"")), "{t}: {x}");
    }
    let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!((0..4).map(|f| m.sheets[0].link_at(f, 0).unwrap().target.clone()).collect::<Vec<_>>(), links);
}

#[path = "../../../spreadsheet/src/cell_pictures_example.rs"]
mod cell_picture;

/// A checkbox is its value, and the picture of a cell goes over it.
#[test]
fn checkboxes_and_pictures_in_cells() {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([0, 0, 0, 200, 0, 0, 0, 100, 8, 2, 0, 0, 0]);
    let b = cell_picture::put(spreadsheet::blank::template("H"), &png, "<rv s=\"0\"><v>0</v><v>5</v><v>un gato</v></rv>");
    let mut l = workbook(&b);
    let mut e = spreadsheet::edit::Editor::new(b, false).unwrap();
    let r = spreadsheet::Range { f0: 5, c0: 0, f1: 5, c1: 0 };
    e.set_checkboxes(&mut l, 0, &[r], true).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert_eq!(o.warnings, ["Las imágenes que son el contenido de una celda se guardan en ODS encima de ella.", "Las casillas de las celdas se guardan en ODS como VERDADERO o FALSO."]);
    let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    let h = &m.sheets[0];
    assert_eq!([(1, 1), (2, 1), (5, 0)].map(|(f, c)| m.visible(h, f, c)), ["", "#¡VALOR!", "FALSO"]);
    let [x] = &h.objects[..] else { panic!("{:?}", h.objects.len()) };
    let spreadsheet::Anchor::TwoCell(a, z) = &x.anchor else { panic!("{:?}", x.anchor) };
    assert_eq!((a.row, a.col, z.row, z.col), (1, 1, 1, 1));
}

/// Conditions of several columns joined by OR, which a filter of Excel cannot say, in a sheet and in a table.
#[test]
fn filters_joined_by_or() {
    use spreadsheet::filter::{Comparison, Condition, Criterion};
    use spreadsheet::{filter_more::Destination, standard_filter::{Line, Whose}};
    let is = |or, col, op, v: &str| Line { or, col, what: Criterion::Conditions { y: false, list: vec![Condition { op, value: v.into() }] } };
    let lines = [is(false, 0, Comparison::Equals, "a*"), is(false, 1, Comparison::Greater, "45"), is(true, 2, Comparison::Equals, "3"), is(true, 0, Comparison::NotEquals, "*r*")];
    for table in [false, true] {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        let data = [["Nombre", "Importe", "Otro"], ["Ana", "50", "1"], ["Berta", "10", "2"], ["Carlos", "30", "3"], ["Andrés", "40", "4"]];
        e.write(&mut l, 0, data.iter().enumerate().flat_map(|(f, x)| x.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let r = spreadsheet::Range { f0: 0, c0: 0, f1: 4, c1: 2 };
        let whose = if table { e.create_table(&mut l, 0, r, true, None).unwrap(); Whose::Table(0) } else { Whose::New(r) };
        assert_eq!(e.standard_filter(&mut l, 0, whose, &lines, &[], Destination::InPlace, false), Ok(2));
        let of = |l: &Workbook| if table { l.sheets[0].tables[0].filter.clone() } else { l.sheets[0].filter.clone() }.unwrap();
        assert_eq!(of(&l).any.len(), 3);
        let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
        let content = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
        assert!(content.contains("<table:filter><table:filter-or><table:filter-and>") && content.matches("<table:filter-condition").count() == 4, "{content}");
        let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
        assert_eq!(of(&m), of(&l));
        assert_eq!((1..5).filter(|f| m.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>(), [1, 3]);
        // With what a button chooses besides.
        if !table {
            e.filter_column(&mut l, 0, 1, Some(vec!["30".into(), "40".into()])).unwrap();
            let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
            let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
            let shown = |l: &Workbook| l.filter_lines(&l.sheets[0], &of(l)).map(|x| x.0);
            assert!(shown(&m).is_some());
            assert_eq!((1..5).filter(|f| m.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>(), [3]);
        }
    }
    // Three conditions at once on a column.
    let c = |op: &str, v: u32| format!("<table:filter-condition table:field-number=\"0\" table:value=\"{v}\" table:operator=\"{op}\" table:data-type=\"number\"/>");
    let base = format!("<table:database-ranges><table:database-range table:name=\"__Anonymous_Sheet_DB__0\" table:target-range-address=\"H.A1:H.A5\" table:display-filter-buttons=\"true\"><table:filter><table:filter-and>{}{}{}</table:filter-and></table:filter></table:database-range></table:database-ranges>", c("&gt;", 1), c("&lt;", 9), c("!=", 5));
    let m = workbook(&to_xlsx(&ods("", &format!("<table:table table:name=\"H\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table>{base}"), "", "")).unwrap().bytes);
    let g = m.sheets[0].filter.clone().unwrap();
    assert_eq!((g.any.len(), g.any[0].len()), (1, 3));
}

#[test]
fn page_breaks() {
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    e.write(&mut l, 0, (0..30).map(|f| (f, 0, f.to_string())).collect()).unwrap();
    e.width(&mut l, 0, 2, 2, 120.).unwrap();
    // A row with data, an empty one past the data, and two columns.
    for (rows, n) in [(true, 10), (true, 40), (false, 2), (false, 5)] {
        e.page_break(&mut l, 0, rows, n, true).unwrap();
    }
    e.print_titles(&mut l, 0, Some((0, 0)), Some((0, 1))).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let c = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
    assert!(c.contains("fo:break-before=\"page\""), "{c}");
    let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(m.sheets[0].print.breaks, (vec![10, 40], vec![2, 5]));
    assert_eq!((m.print_area(0).1, m.repeated_columns(0)), (Some((0, 0)), Some((0, 1))));
    assert!((m.sheets[0].width.size(2) - 120.).abs() < 2.);
    assert_eq!(show(&m, 0, "A30"), "29");
}

#[test]
fn inserted_image_survives_ods() {
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    let png = b"\x89PNG\r\n\x1a\nfalso".to_vec();
    e.insert_image(&mut l, 0, (3, 2), png.clone(), "png", (100, 50)).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    let x = to_xlsx(&o.bytes).unwrap().bytes;
    let m = workbook(&x);
    let ob = &m.sheets[0].objects;
    assert_eq!(ob.len(), 1);
    assert!(matches!(&ob[0].content, spreadsheet::Content::Image(b) if **b == png));
    // ODS places pictures by position on the sheet: the same place, maybe said otherwise.
    let h = &m.sheets[0];
    let c = spreadsheet::objects::bbox(h, &ob[0].anchor);
    // Still on cell C4 (the default row height is not exactly the same in ODS).
    let inside = |x: f64, e: &spreadsheet::Axis, k: u32| x >= e.pos(k) - 1. && x < e.pos(k + 1);
    assert!(inside(c[0], &h.width, 2) && inside(c[1], &h.height, 3) && (c[2] - 100.).abs() < 2., "{c:?}");
}

/// Which widths are by hand is known after saving, and goes with the columns that move.
#[test]
fn widths_by_hand_round_trip() {
    use spreadsheet::edit::{Axis2, Editor};
    let x = to_xlsx(&ods(AUTO, BODY, "", "")).unwrap();
    let mut l = workbook(&x.bytes);
    let mut e = Editor::new(x.bytes, false).unwrap();
    e.widths_of(&mut l, 0, &[(5, 6, 90.)]).unwrap();
    e.fitted_widths(&mut l, 0, &[(8, 8, 120.)]).unwrap();
    let held = |l: &spreadsheet::Workbook| (4..11).filter(|c| l.sheets[0].holds_width(*c)).collect::<Vec<u32>>();
    assert_eq!(held(&l), [5, 6]);
    e.insert(&mut l, 0, Axis2::Columns, 5, 1).unwrap();
    assert_eq!(held(&l), [6, 7]);
    let saved = e.bytes(&l).unwrap();
    assert_eq!(held(&workbook(&saved)), [6, 7]);
    let b = to_xlsx(&from_xlsx(&saved).unwrap().bytes).unwrap();
    let back = workbook(&b.bytes);
    assert_eq!(held(&back), [6, 7]);
    assert!((back.sheets[0].width.size(9) - 120.).abs() < 1.5);
}

/// LibreOffice says the same of a width given by hand and of one that it fitted to the text: `customWidth`, and
/// nothing in ODS. Both stay, as in Excel, which only widens those with `bestFit`.
#[test]
fn widths_of_libreoffice_stay() {
    let col = |n: u32, custom: &str, more: &str| format!("<col collapsed=\"false\" customWidth=\"{custom}\" hidden=\"false\" outlineLevel=\"0\" max=\"{n}\" min=\"{n}\" style=\"0\" width=\"12.5\"{more}/>");
    let mut q = Package::from_bytes(xlsx()).unwrap();
    let sheet = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let (before, rest) = sheet.split_once("<cols>").unwrap();
    let after = rest.split_once("</cols>").unwrap().1;
    let cols = col(1, "true", "") + &col(2, "false", "") + &col(3, "true", " bestFit=\"true\"");
    q.set("xl/worksheets/sheet1.xml", format!("{before}<cols>{cols}</cols>{after}").into_bytes());
    let x = q.write().unwrap();
    let held = |b: &[u8]| (0..3).map(|c| workbook(b).sheets[0].holds_width(c)).collect::<Vec<_>>();
    assert_eq!(held(&x), [true, false, false]);
    let o = from_xlsx(&x).unwrap().bytes;
    assert_eq!(held(&to_xlsx(&o).unwrap().bytes), [true, false, false]);
}

/// The usual width of a sheet that was saved without saying that it is, as RustyCalc did, was not given by hand.
#[test]
fn the_usual_width_is_not_by_hand() {
    for (cm, by_hand) in [("1.6933cm", false), ("2.258cm", false), ("0.6665in", false), ("3cm", true), ("1.2cm", true)] {
        let auto = format!("<style:style style:name=\"co1\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{cm}\"/></style:style>");
        let body = "<table:table table:name=\"H\"><table:table-column table:style-name=\"co1\" table:number-columns-repeated=\"3\"/><table:table-row><table:table-cell office:value-type=\"string\"><text:p>a</text:p></table:table-cell></table:table-row></table:table>";
        let l = workbook(&to_xlsx(&ods(&auto, body, "", "")).unwrap().bytes);
        assert_eq!(l.sheets[0].holds_width(1), by_hand, "{cm}");
        // One that was fitted to its text when a CSV was opened, neither.
        let mut q = Package::from_bytes(ods(&auto, body, "", "")).unwrap();
        q.set("meta.xml", b"<office:document-meta><meta:generator>RustyOffice/0.11.0</meta:generator></office:document-meta>".to_vec());
        assert!(!workbook(&to_xlsx(&q.write().unwrap()).unwrap().bytes).sheets[0].holds_width(1), "{cm}");
    }
}

/// An inch is 96 pixels: 12 digits of the letter of the default style, if they take 8, or 13.7143 of 7.
#[test]
fn the_widths_go_by_the_letter_of_the_default_style() {
    let auto = "<style:style style:name=\"co1\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"1in\"/></style:style>";
    let body = "<table:table table:name=\"H\"><table:table-column table:style-name=\"co1\"/><table:table-row><table:table-cell office:value-type=\"string\"><text:p>a</text:p></table:table-cell></table:table-row></table:table>";
    for (font, size, digits) in [("Liberation Serif", 12, " width=\"12\""), ("Liberation Sans", 10, " width=\"13.7143\""), ("Verdana", 10, " width=\"12\"")] {
        let look = format!("<style:style style:name=\"Default\" style:family=\"table-cell\"><style:text-properties fo:font-family=\"{font}\" fo:font-size=\"{size}pt\"/></style:style>");
        let x = to_xlsx(&ods(auto, body, &look, "")).unwrap().bytes;
        let s = String::from_utf8(Package::from_bytes(x.clone()).unwrap().part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(s.contains(digits), "{font}: {s}");
        assert_eq!(workbook(&x).sheets[0].width.size(0), 96., "{font}");
        // As it is measured in the file, and not only here.
        let o = Package::from_bytes(from_xlsx(&x).unwrap().bytes).unwrap().part("content.xml").unwrap().to_vec();
        assert!(String::from_utf8(o).unwrap().contains("column-width=\"2.54cm\""), "{font}");
    }
}

/// What the usual style says of the letter, LibreOffice gives it to the cells with a conditional format in force.
#[test]
fn the_default_style_leaves_the_letter_to_the_usual_one() {
    let x = to_xlsx(&sample()).unwrap().bytes;
    let mut p = Package::from_bytes(from_xlsx(&x).unwrap().bytes).unwrap();
    let s = p.xml("styles.xml").unwrap();
    let styles = s.child("styles").unwrap();
    let own = styles.all_items("style").find(|n| n.attr("name") == Some("Default")).unwrap();
    assert!(own.child("text-properties").is_none());
    let usual = styles.all_items("default-style").find(|n| n.attr("family") == Some("table-cell")).unwrap();
    assert!(usual.child("text-properties").is_some_and(|t| t.attr("font-size").is_some()));
}
/// The one that is given to all the columns without one of their own.
#[test]
fn another_usual_width_round_trip() {
    let x = to_xlsx(&ods(AUTO, BODY, "", "")).unwrap();
    let mut l = workbook(&x.bytes);
    let mut e = spreadsheet::edit::Editor::new(x.bytes, false).unwrap();
    e.widths_of(&mut l, 0, &[(5, 6, 90.)]).unwrap();
    e.usual_width(&mut l, 0, 130.).unwrap();
    let saved = e.bytes(&l).unwrap();
    let back = workbook(&to_xlsx(&from_xlsx(&saved).unwrap().bytes).unwrap().bytes);
    for l in [&workbook(&saved), &back] {
        assert!([(5, 90.), (12, 130.), (400, 130.)].iter().all(|(c, w)| (l.sheets[0].width.size(*c) - w).abs() < 1.5), "{:?}", [5, 12, 400].map(|c| l.sheets[0].width.size(c)));
        assert!(!l.sheets[0].holds_width(12) && (l.sheets[0].width.default - 130.).abs() < 1.5);
    }
}

/// LibreOffice says the width of all the columns: that of the last ones is the usual one, whatever it is.
#[test]
fn the_width_of_the_last_columns_is_the_usual_one() {
    let auto = ["1.889cm", "4cm"].iter().enumerate().map(|(k, w)| format!("<style:style style:name=\"co{}\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{w}\"/></style:style>", k + 1)).collect::<String>();
    for (rest, usual) in [(16382, true), (1022, true), (5, false)] {
        let col = |k: u32, n: u32| format!("<table:table-column table:style-name=\"co{k}\" table:number-columns-repeated=\"{n}\"/>");
        let body = format!("<table:table table:name=\"H\">{}{}{}<table:table-row><table:table-cell office:value-type=\"string\"><text:p>a</text:p></table:table-cell></table:table-row></table:table>", col(1, 1), col(2, 1), col(1, rest));
        let h = workbook(&to_xlsx(&ods(&auto, &body, "", "")).unwrap().bytes);
        assert_eq!([0, 1, 2].map(|c| h.sheets[0].holds_width(c)), [!usual, true, !usual], "{rest}");
    }
}

/// Cells inserted, moved, resized, hidden and filled are the same after going through ODS.
#[test]
fn edited_cells_round_trip() {
    use spreadsheet::cells::{Side, Size};
    use spreadsheet::edit::{Axis2, Editor};
    use spreadsheet::Range;
    let r = |s: &str| Range::read(s).unwrap();
    let x = to_xlsx(&ods(AUTO, BODY, "<style:style style:name=\"Malo\" style:family=\"table-cell\"/>", "")).unwrap();
    let mut l = workbook(&x.bytes);
    let mut e = Editor::new(x.bytes, false).unwrap();
    e.insert_cells(&mut l, 0, r("D1:E1"), Axis2::Rows).unwrap();
    e.drag_cells(&mut l, 0, r("B1:B2"), r("H4:H5"), false).unwrap();
    e.heights_of(&mut l, 0, &[(6, 7)], Size::Pixels(60.)).unwrap();
    e.widths_of(&mut l, 0, &[(9, 9, 150.)]).unwrap();
    e.show_rows(&mut l, 0, true, &[(9, 10)], false).unwrap();
    e.show_rows(&mut l, 0, false, &[(11, 11)], false).unwrap();
    e.write(&mut l, 0, vec![(12, 0, "=B13+1".into())]).unwrap();
    e.fill_side(&mut l, 0, r("A13:A15"), Side::Down).unwrap();
    e.show_formulas(&mut l, 0, true).unwrap();
    let saved = e.bytes(&l).unwrap();
    let back = workbook(&to_xlsx(&from_xlsx(&saved).unwrap().bytes).unwrap().bytes);
    let (a, b) = (&l.sheets[0], &back.sheets[0]);
    assert_eq!((show(&back, 0, "D2"), show(&back, 0, "H4")), ("si".into(), "3".into()));
    for c in ["C1", "C2", "A15"] {
        assert!(formula(&l, 0, c).is_some() && formula(&l, 0, c) == formula(&back, 0, c), "{c}");
    }
    assert!(formula(&back, 0, "C1").unwrap().contains("H4"));
    assert_eq!((&a.merged, a.comments.len()), (&b.merged, b.comments.len()));
    assert_eq!(a.validations.iter().map(|v| v.ranges.clone()).collect::<Vec<_>>(), b.validations.iter().map(|v| v.ranges.clone()).collect::<Vec<_>>());
    for f in 0..16 {
        assert!((a.height.size(f) - b.height.size(f)).abs() < 1.5, "row {f}: {} {}", a.height.size(f), b.height.size(f));
    }
    for c in 0..14 {
        assert!((a.width.size(c) - b.width.size(c)).abs() < 1.5, "column {c}: {} {}", a.width.size(c), b.width.size(c));
    }
    assert!(b.show_formulas);
}

#[test]
fn headers_of_the_first_and_even_pages() {
    let mut q = Package::from_bytes(xlsx()).unwrap();
    let sheet = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let (a, b) = (sheet.find("<headerFooter").unwrap(), sheet.find("</headerFooter>").unwrap() + "</headerFooter>".len());
    let own = "<headerFooter differentOddEven=\"1\" differentFirst=\"1\"><oddHeader>&amp;Codd</oddHeader><evenFooter>&amp;C&amp;P</evenFooter><firstHeader>&amp;Cfirst</firstHeader></headerFooter>";
    q.set("xl/worksheets/sheet1.xml", format!("{}{own}{}", &sheet[..a], &sheet[b..]).into_bytes());
    let x = q.write().unwrap();
    let o = from_xlsx(&x).unwrap();
    let print = workbook(&to_xlsx(&o.bytes).unwrap().bytes).sheets[0].print.clone();
    assert!(print.header.contains("odd") && print.footer.is_empty(), "{print:?}");
    let (first, even) = (print.first.unwrap(), print.even.unwrap());
    assert!(first.0.contains("first") && first.1.is_empty());
    assert!(even.0.is_empty() && even.1.contains("&P"), "{even:?}");
}

/// Rows with an automatic height follow their text, here and when LibreOffice opens what was saved.
#[test]
fn automatic_row_heights() {
    let auto = r#"<style:style style:name="r" style:family="table-row"><style:table-row-properties style:row-height="0.45cm" style:use-optimal-row-height="true"/></style:style><style:style style:name="co" style:family="table-column"><style:table-column-properties style:column-width="4cm"/></style:style><style:style style:name="w" style:family="table-cell"><style:table-cell-properties fo:wrap-option="wrap"/></style:style><style:style style:name="t" style:family="table-cell"><style:table-cell-properties style:rotation-angle="90"/></style:style>"#;
    let row = |style: &str, s: &str| format!(r#"<table:table-row table:style-name="r"><table:table-cell table:style-name="{style}" office:value-type="string"><text:p>{s}</text:p></table:table-cell></table:table-row>"#);
    let long = "some words that need more than a line to be read";
    let body = format!(r#"<table:table table:name="H"><table:table-column table:style-name="co"/>{}{}{}{}</table:table>"#, row("w", "short"), row("w", long), row("t", long), row("", long));
    let x = to_xlsx(&ods(auto, &body, "", "")).unwrap();
    let h = |r: u32| workbook(&x.bytes).sheets[0].height.size(r);
    assert!(h(0) < 25. && h(3) < 25., "{} {}", h(0), h(3));
    assert!(h(1) > 1.8 * h(0) && h(1) < 5. * h(0), "{}", h(1));
    assert!(h(2) > 200., "{}", h(2));
    let saved = from_xlsx(&x.bytes).unwrap().bytes;
    let c = String::from_utf8(Package::from_bytes(saved).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(!c.contains("use-optimal-row-height=\"false\""), "{c}");
}

#[test]
fn what_the_view_shows() {
    use spreadsheet::sheet_extras::Shows;
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    let round = |e: &mut spreadsheet::edit::Editor, l: &Workbook| {
        let o = from_xlsx(&e.bytes(l).unwrap()).unwrap();
        let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
        let h = &m.sheets[0];
        (h.gridlines, h.headers, h.zeros)
    };
    assert_eq!(round(&mut e, &l), (true, true, true));
    e.show_in_view(&mut l, 0, Shows::Headers, false).unwrap();
    assert_eq!(round(&mut e, &l), (true, false, true));
    e.show_in_view(&mut l, 0, Shows::Zeros, false).unwrap();
    e.show_in_view(&mut l, 0, Shows::Gridlines, false).unwrap();
    assert_eq!(round(&mut e, &l), (false, false, false));
}
/// The border of a merged range goes all around it, although only its first cell has it.
#[test]
fn merged_ranges_keep_their_border() {
    use spreadsheet::{edit::Editor, BorderSide, Range, Restyle, styles::Stroke};
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let r = Range::read("B2:D3").unwrap();
    e.write(&mut l, 0, vec![(1, 1, "x".into())]).unwrap();
    e.merge(&mut l, 0, r).unwrap();
    e.style(&mut l, 0, r, &|_, _| [BorderSide::Left, BorderSide::Right, BorderSide::Up, BorderSide::Down].map(|s| Restyle::Border(s, Some((Stroke::Thin, 0)))).to_vec()).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    let h = &m.sheets[0];
    for (f, c) in (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))) {
        assert!(h.style(f, c) != 0 && m.styles.style(h.style(f, c)).border == m.styles.style(h.style(1, 1)).border, "{f} {c}");
    }
}
/// The line around a merged range said by the cells of its edges, as Excel does: an ODS only shows that of the first one.
#[test]
fn the_edges_of_what_a_merged_range_covers_go_around_it() {
    use spreadsheet::{edit::Editor, BorderSide, Range, Restyle, styles::Stroke};
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    // Of several rows and columns, of one row, of one column, and another one without any line.
    let ranges = ["B2:D4", "F2:G2", "F4:F9", "H2:I5"].map(|r| Range::read(r).unwrap());
    for r in ranges {
        e.write(&mut l, 0, vec![(r.f0, r.c0, "x".into())]).unwrap();
        e.merge(&mut l, 0, r).unwrap();
    }
    for r in &ranges[..3] {
        for (side, x) in [(BorderSide::Left, Range { c1: r.c0, ..*r }), (BorderSide::Up, Range { f1: r.f0, ..*r }), (BorderSide::Right, Range { c0: r.c1, ..*r }), (BorderSide::Down, Range { f0: r.f1, ..*r })] {
            e.style(&mut l, 0, x, &|_, _| vec![Restyle::Border(side, Some((Stroke::Medium, 0x112233)))]).unwrap();
        }
    }
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    let content = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    let mut firsts = vec![];
    for c in content.split("<table:table-cell ").filter(|c| c.contains("columns-spanned")) {
        let s = c.split("table:style-name=\"").nth(1).unwrap().split('"').next().unwrap();
        firsts.push(content.split(&format!("style:name=\"{s}\"")).nth(1).unwrap().split("</style:style>").next().unwrap().contains("fo:border=\"1.75pt solid #112233\""));
    }
    assert_eq!(firsts, [true, true, false, true], "{content}");
    // And it stays so.
    let back = to_xlsx(&o.bytes).unwrap().bytes;
    let m = workbook(&back);
    let around = |m: &Workbook, f, c| m.styles.borders[m.styles.style(m.sheets[0].style(f, c)).border as usize].clone();
    assert_eq!(format!("{:?}", around(&m, 1, 1)), format!("{:?}", around(&m, 3, 3)));
    let second = from_xlsx(&back).unwrap().bytes;
    let third = from_xlsx(&to_xlsx(&second).unwrap().bytes).unwrap().bytes;
    let styles = |b: Vec<u8>| String::from_utf8(Package::from_bytes(b).unwrap().part("content.xml").unwrap()).unwrap().matches("<style:style ").count();
    assert_eq!(styles(second), styles(third));
}
#[test]
fn right_to_left_sheet_survives_ods() {
    let mut q = Package::from_bytes(xlsx()).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap().replace("<sheetView tabSelected=\"1\"", "<sheetView rightToLeft=\"1\" tabSelected=\"1\"");
    q.set("xl/worksheets/sheet1.xml", s.into_bytes());
    let b = q.write().unwrap();
    assert!(workbook(&b).sheets[0].rtl);
    let o = from_xlsx(&b).unwrap();
    let content = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(content.contains("style:writing-mode=\"rl-tb\""));
    let back = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert!(back.sheets[0].rtl && !back.sheets[1].rtl);
}

#[test]
fn letters_of_a_part_survive_ods() {
    use spreadsheet::rich::{Rich, Typed};
    use spreadsheet::Restyle as Rs;
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::new(b, false).unwrap();
    e.style(&mut l, 0, spreadsheet::Range::single(0, 0), &|_, _| vec![Rs::Bold(true), Rs::Font("Arial".into()), Rs::Size(12.)]).unwrap();
    let base = e.cell_letters(&l, 0, 0, 0).unwrap();
    let mut r = Rich::new("H2O  <a> & ñ\nm2", base);
    r.format(1, 2, &[Rs::Position(-1)]);
    r.format(5, 8, &[Rs::Bold(false), Rs::Italic(true), Rs::Color(Some(0x00AA00)), Rs::Size(18.), Rs::Font("Times New Roman".into())]);
    r.format(11, 13, &[Rs::Underline(true), Rs::Strike(true)]);
    r.format(15, 16, &[Rs::Position(1)]);
    e.write_rich(&mut l, 0, vec![(0, 0, Typed::Rich(r))]).unwrap();
    let seen = |l: &Workbook| -> Vec<(String, String, f32, [bool; 4], Option<u32>, i8)> {
        let x = l.sheets[0].cell(0, 0).unwrap();
        let (t, r) = (l.raw(&l.sheets[0], x), l.rich_runs(x).unwrap());
        r.iter()
            .enumerate()
            .map(|(i, k)| {
                // Without its own letters, those of the cell.
                let f = if k.font.is_own() { l.styles.font(l.styles.style(x.style)) } else { &k.font };
                let s = &t[k.begin..r.get(i + 1).map_or(t.len(), |x| x.begin)];
                (s.to_string(), f.name.clone(), f.size, [f.bold, f.italic, f.underline, f.strike], f.color, f.position)
            })
            .collect()
    };
    let want = seen(&l);
    assert_eq!(want.len(), 8, "{want:?}");
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    let back = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(seen(&back), want);
}

#[test]
fn many_styles_of_cells_and_of_parts_are_cheap() {
    let n = 40_000u32;
    let color = |i: u32| format!("#{:06x}", i * 97 + 1);
    let (mut auto, mut rows) = (String::new(), String::new());
    for i in 0..n {
        auto.push_str(&format!("<style:style style:name=\"c{i}\" style:family=\"table-cell\"><style:table-cell-properties fo:background-color=\"{0}\"/></style:style><style:style style:name=\"t{i}\" style:family=\"text\"><style:text-properties fo:color=\"{0}\"/></style:style>", color(i)));
        rows.push_str(&format!("<table:table-row><table:table-cell table:style-name=\"c{i}\" office:value-type=\"string\"><text:p>a<text:span text:style-name=\"t{i}\">b</text:span></text:p></table:table-cell></table:table-row>"));
    }
    let b = ods(&auto, &format!("<table:table table:name=\"H\">{rows}</table:table>"), "", "");
    let t = testdir::CpuTimer::start();
    let l = workbook(&to_xlsx(&b).unwrap().bytes);
    assert!(t.elapsed().as_secs() < 40, "{:?}", t.elapsed());
    let x = l.sheets[0].cell(n - 1, 0).unwrap();
    assert_eq!(l.rich_runs(x).unwrap()[1].font.color, Some((n - 1) * 97 + 1));
}

#[test]
fn how_it_is_computed_survives_ods() {
    let c = spreadsheet::calculation::Calculation { manual: true, iterate: true, count: 40, delta: 0.01 };
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::new(b, false).unwrap();
    e.set_calculation(&mut l, c.clone()).unwrap();
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    let l = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    assert_eq!(l.calculation, c);
}

/// Of the conditions of one format LibreOffice applies the first that is met.
#[test]
fn the_first_condition_of_a_format_wins() {
    let two = |more: &str| format!(r#"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0" office:mimetype="application/vnd.oasis.opendocument.spreadsheet"><office:body><office:spreadsheet><table:table table:name="H"><table:table-row><table:table-cell office:value-type="float" office:value="5"/></table:table-row><calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="H.A1:H.A9"><calcext:condition calcext:apply-style-name="a" calcext:value="&gt;1" calcext:base-cell-address="H.A1"/><calcext:condition calcext:apply-style-name="b" calcext:value="&gt;2" calcext:base-cell-address="H.A1"/>{more}</calcext:conditional-format></calcext:conditional-formats></table:table></office:spreadsheet></office:body></office:document>"#);
    let stops = |x: String| String::from_utf8(Package::from_bytes(to_xlsx(x.as_bytes()).unwrap().bytes).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap().matches("stopIfTrue=\"1\"").count();
    assert_eq!(stops(two("")), 1);
    // A scale is painted besides.
    assert_eq!(stops(two(r##"<calcext:color-scale><calcext:color-scale-entry calcext:value="0" calcext:type="minimum" calcext:color="#ff0000"/><calcext:color-scale-entry calcext:value="0" calcext:type="maximum" calcext:color="#00ff00"/></calcext:color-scale>"##)), 0);
}

/// A format with very many conditions takes a time in proportion to them.
#[test]
fn a_format_with_very_many_conditions() {
    let n = 300_000;
    let one = r#"<calcext:condition calcext:value="&gt;1"/>"#;
    let x = format!(r#"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0" office:mimetype="application/vnd.oasis.opendocument.spreadsheet"><office:body><office:spreadsheet><table:table table:name="H"><table:table-row><table:table-cell/></table:table-row><calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="H.A1:H.A9">{}</calcext:conditional-format></calcext:conditional-formats></table:table></office:spreadsheet></office:body></office:document>"#, one.repeat(n));
    let t = std::time::Instant::now();
    let b = to_xlsx(x.as_bytes()).unwrap().bytes;
    assert!(t.elapsed().as_secs() < 40, "{:?}", t.elapsed());
    let h = String::from_utf8(Package::from_bytes(b).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert_eq!((h.matches("<cfRule").count(), h.matches("stopIfTrue=\"1\"").count()), (n, n - 1));
}

/// The crop, the brightness, the colours and the description of a picture go to ODS and back.
#[test]
fn picture_look_round_trip() {
    use ooxml::picture::{Look, Tone};
    use spreadsheet::edit::Editor;
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let png = crate::text::base64("iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAFElEQVR4nGP8z8Dwn4GBgYGJAQoAHgQCAbyTTGkAAAAASUVORK5CYII=").unwrap();
    let looks = [Look { bright: 0.2, contrast: 0.4, tone: Tone::Grey, alpha: 0.6, clear: None }, Look { tone: Tone::BlackWhite, ..Look::default() }, Look::default()];
    for (k, look) in looks.iter().enumerate() {
        e.insert_image(&mut l, 0, (k as u32 * 12, 0), png.clone(), "png", (200, 100)).unwrap();
        let p = spreadsheet::Picture { look: *look, crop: [[0.25, 0., 0.1, 0.5], [0.; 4], [0., 0.3, 0., 0.]][k], description: format!("Foto <{k}>"), ..Editor::picture(&l, 0, k).unwrap().clone() };
        e.set_picture(&mut l, 0, k, &p).unwrap();
    }
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    let m = workbook(&to_xlsx(&o.bytes).unwrap().bytes);
    for k in 0..3 {
        let (a, b) = (Editor::picture(&l, 0, k).unwrap(), Editor::picture(&m, 0, k).unwrap());
        assert!(a.crop.iter().zip(b.crop).all(|(x, y)| (x - y).abs() < 0.01), "{:?} {:?}", a.crop, b.crop);
        assert_eq!(&a.description, &b.description);
        assert!((a.look.bright - b.look.bright).abs() < 0.003);
        assert_eq!(Look { bright: 0., ..a.look }, Look { bright: 0., ..b.look });
    }
}
/// ODF has no transparent colour of a picture: it goes with it already gone.
#[test]
fn a_transparent_colour_goes_to_ods() {
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    for k in 0..3 {
        e.insert_image(&mut l, 0, (k * 12, 0), crate::two_pixels(), "png", (200, 100)).unwrap();
        let mut p = spreadsheet::edit::Editor::picture(&l, 0, k as usize).unwrap().clone();
        p.look.clear = Some([255; 3]).filter(|_| k > 0);
        e.set_picture(&mut l, 0, k as usize, &p).unwrap();
    }
    let o = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
    assert_eq!(crate::first_pixels(&o.bytes), [0, 255], "the first one has no such colour, and the others are the same picture");
}
#[test]
fn what_a_merged_range_covers_is_kept() {
    let t = r#"<table:table table:name="H"><table:table-row><table:table-cell office:value-type="string" table:number-columns-spanned="3" table:number-rows-spanned="1"><text:p>a</text:p></table:table-cell><table:covered-table-cell office:value-type="string"><text:p>b</text:p></table:covered-table-cell><table:covered-table-cell table:formula="of:=1+1" office:value-type="float" office:value="2"/><table:table-cell office:value-type="string"><text:p>c</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell table:number-columns-spanned="2" table:number-rows-spanned="1"/><table:covered-table-cell><office:annotation><text:p>note</text:p></office:annotation></table:covered-table-cell></table:table-row></table:table>"#;
    let check = |b: &[u8]| {
        let l = workbook(b);
        let h = &l.sheets[0];
        assert_eq!([0, 1, 2, 3].map(|c| l.visible(h, 0, c)), ["a", "b", "2", "c"]);
        assert_eq!((h.merged.len(), h.formula(0, 2).as_deref()), (2, Some("1+1")));
        assert_eq!(h.comments.iter().map(|x| (*x.0, x.1.as_str())).collect::<Vec<_>>(), [((1, 1), "note")]);
    };
    let x = to_xlsx(&ods("", t, "", "")).unwrap().bytes;
    check(&x);
    let o = from_xlsx(&x).unwrap().bytes;
    check(&to_xlsx(&o).unwrap().bytes);
}

/// Rows keep their height in ODS, said once and not row by row, and what floats its cells and size.
#[test]
fn row_heights_go_both_ways() {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
    let point = |tag: &str, col: u32, row: u32| format!("<xdr:{tag}><xdr:col>{col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:{tag}>");
    let shape = |id: u32| format!("<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"S\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"9\" cy=\"9\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData/>");
    let drawing = format!(
        "<xdr:wsDr xmlns:xdr=\"{D}/spreadsheetDrawing\" xmlns:a=\"{D}/main\"><xdr:twoCellAnchor>{}{}{}</xdr:twoCellAnchor><xdr:oneCellAnchor>{}<xdr:ext cx=\"1270000\" cy=\"2540000\"/>{}</xdr:oneCellAnchor></xdr:wsDr>",
        point("from", 1, 3), point("to", 3, 5000), shape(2), point("from", 5, 9000), shape(3)
    );
    let cell = |r: u32, more: &str| format!("<row r=\"{r}\"{more}><c r=\"A{r}\"><v>1</v></c></row>");
    let rows: String = [(1, ""), (2, " ht=\"30\" customHeight=\"1\""), (3, " hidden=\"1\""), (4, " ht=\"18.2\""), (6000, "")].iter().map(|r| cell(r.0, r.1)).collect();
    let book = |formats: &[&str]| {
        let mut q = Package::new(&[
            ("_rels/.rels", &format!("<Relationships><Relationship Id=\"r\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
            ("xl/workbook.xml", &format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets>{}</sheets></workbook>", (0..formats.len()).map(|i| format!("<sheet name=\"H{i}\" sheetId=\"{}\" r:id=\"r{i}\"/>", i + 1)).collect::<String>())),
            ("xl/_rels/workbook.xml.rels", &format!("<Relationships>{}<Relationship Id=\"s\" Type=\"{R}/styles\" Target=\"styles.xml\"/></Relationships>", (0..formats.len()).map(|i| format!("<Relationship Id=\"r{i}\" Type=\"{R}/worksheet\" Target=\"worksheets/s{i}.xml\"/>")).collect::<String>())),
            ("xl/styles.xml", &format!("<styleSheet xmlns=\"{M}\"><fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><cellXfs><xf/></cellXfs></styleSheet>")),
            ("xl/drawings/d.xml", &drawing),
        ]);
        for (i, f) in formats.iter().enumerate() {
            q.set(&format!("xl/worksheets/s{i}.xml"), format!("<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\"><sheetFormatPr {f}/><sheetData>{rows}</sheetData><drawing r:id=\"d\"/></worksheet>").into_bytes());
            q.set(&format!("xl/worksheets/_rels/s{i}.xml.rels"), format!("<Relationships><Relationship Id=\"d\" Type=\"{R}/drawing\" Target=\"../drawings/d.xml\"/></Relationships>").into_bytes());
        }
        q.write().unwrap()
    };
    // The first one gives the height of the rows that say nothing; the others tell theirs.
    let x = book(&["defaultRowHeight=\"15\"", "defaultRowHeight=\"14.4\"", "defaultRowHeight=\"20\" customHeight=\"1\"", "defaultRowHeight=\"15\" zeroHeight=\"1\"", "defaultRowHeight=\"15\""]);
    let o = from_xlsx(&x).unwrap();
    let content = String::from_utf8(Package::from_bytes(o.bytes.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(content.matches("<table:table-row").count() < 100);
    let back = to_xlsx(&o.bytes).unwrap();
    assert!(o.warnings.is_empty() && back.warnings.is_empty(), "{:?} {:?}", o.warnings, back.warnings);
    let (a, b) = (workbook(&x), workbook(&back.bytes));
    // Those that are not in the file are hidden, not those that only do not say their height.
    assert_eq!([0, 4, 5999, 6000].map(|r| a.sheets[3].height.size(r)), [20., 0., 20., 0.]);
    for (h, k) in a.sheets.iter().zip(&b.sheets) {
        for r in [0, 1, 2, 3, 4, 100, 4999, 5000, 5998, 5999, 6000, 900_000] {
            assert!((h.height.size(r) - k.height.size(r)).abs() < 0.01, "{} {r}: {} {}", h.name, h.height.size(r), k.height.size(r));
        }
        let places = |s: &spreadsheet::Sheet| {
            let mut v: Vec<_> = s.objects.iter().map(|o| match o.anchor {
                spreadsheet::Anchor::TwoCell(a, b) | spreadsheet::Anchor::OnSide(a, b) => (a.row, a.col, b.row, b.col, 0.),
                spreadsheet::Anchor::OneCell(a, w, h) | spreadsheet::Anchor::OneCellOnSide(a, w, h) => (a.row, a.col, 0, 0, (w + h).round()),
                spreadsheet::Anchor::Absolute(_, _, w, h) => (0, 0, 0, 0, (w + h).round()),
            }).collect();
            v.sort_by_key(|p| p.0);
            v
        };
        assert_eq!(places(h).len(), 2);
        assert_eq!(places(h), places(k), "{}", h.name);
    }
}

/// A shape that lies on its side, when the cells under it have been made wider or taller: the ODS has it where it
/// was seen, and so has the XLSX that comes out of it.
#[test]
fn what_lies_on_its_side_stays_when_its_cells_grow() {
    use spreadsheet::{edit::Editor, objects::bbox, shapes::Shape};
    let empty = to_xlsx(&ods(AUTO, r#"<table:table table:name="A"><table:table-row><table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell></table:table-row></table:table>"#, "", "")).unwrap().bytes;
    for turn in [0., 60., 90., 300.] {
        let (mut l, mut e) = (workbook(&empty), Editor::new(empty.clone(), false).unwrap());
        e.insert_shape(&mut l, 0, [200., 100., 160., 40.], &Shape { rotation: turn, ..Shape::new("rect") }).unwrap();
        e.width(&mut l, 0, 2, 3, 24.).unwrap();
        e.height(&mut l, 0, 5, 9, 45.).unwrap();
        let place = |l: &Workbook| bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor);
        let was = place(&l);
        assert!(was[2] > 170. || was[3] > 60., "{was:?}");
        let ods = from_xlsx(&e.bytes(&l).unwrap()).unwrap();
        assert!(ods.warnings.is_empty(), "{:?}", ods.warnings);
        let now = place(&workbook(&to_xlsx(&ods.bytes).unwrap().bytes));
        assert!(was.iter().zip(now).all(|(a, b)| (a - b).abs() < 2.), "{turn}: {was:?} {now:?}");
    }
}

/// A sheet that does not say its paper is on A4 here; for Office it has to be said.
#[test]
fn a_sheet_without_a_paper_size_is_on_a4() {
    let page = |size: &str| {
        let styles = format!(r#"</office:styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties {size} style:table-centering="horizontal"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Default" style:page-layout-name="pm1"/></office:master-styles><office:styles>"#);
        let b = to_xlsx(&ods(AUTO, r#"<table:table table:name="A"><table:table-row><table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell></table:table-row></table:table>"#, &styles, "")).unwrap();
        String::from_utf8(Package::from_bytes(b.bytes).unwrap().part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap()
    };
    assert!(page("").contains("<pageSetup paperSize=\"9\""), "{}", page(""));
    assert!(page("fo:page-width=\"8.5in\" fo:page-height=\"11in\"").contains("<pageSetup paperSize=\"1\""));
}

/// The borders of a cell with turned text do not lean with it if the file says so, also once saved.
#[test]
fn borders_of_turned_text_stay_upright() {
    let there_and_back = |align: &str| {
        let auto = format!(r##"<style:style style:name="t" style:family="table-cell" style:parent-style-name="Default"><style:table-cell-properties fo:border="1pt solid #000080" style:rotation-angle="5"{align}/></style:style>"##);
        let x = to_xlsx(&ods(&auto, r#"<table:table table:name="A"><table:table-row><table:table-cell table:style-name="t" office:value-type="string"><text:p>a</text:p></table:table-cell></table:table-row></table:table>"#, "", "")).unwrap().bytes;
        let l = workbook(&x);
        assert_eq!(l.styles.style(l.sheets[0].cell(0, 0).unwrap().style).rotation, 5);
        let part = |b: &[u8], n: &str| String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap();
        (part(&x, "xl/styles.xml"), part(&from_xlsx(&x).unwrap().bytes, "content.xml"))
    };
    let (x, o) = there_and_back(r#" style:rotation-align="none""#);
    assert!(x.contains("mc:Ignorable=\"ro\"") && o.contains(r#"style:rotation-align="none""#), "{x} {o}");
    let (x, o) = there_and_back("");
    assert!(!x.contains("rotation-align") && !o.contains("rotation-align"), "{x} {o}");
}

/// The paper of a sheet, whatever its size, in ODS and through XLSX.
#[test]
fn any_paper_of_a_sheet_is_kept() {
    let size = |ods: &[u8]| {
        let x = String::from_utf8(Package::from_bytes(ods.to_vec()).unwrap().part("styles.xml").unwrap().to_vec()).unwrap();
        let cm = |k: &str| x.split(k).nth(1).unwrap().split('"').nth(1).unwrap().trim_end_matches("cm").parse::<f64>().unwrap();
        (cm("fo:page-width="), cm("fo:page-height="), x.contains("style:print-orientation=\"landscape\""))
    };
    for (w, h, n) in [(10., 15., 9), (17.6, 25., 34), (18.2, 25.7, 13), (10.5, 14.8, 70), (11., 22., 27), (22., 11., 27), (29.7, 21., 9), (15., 10., 9), (21.59, 27.94, 1), (48.3, 32.9, 9)] {
        let styles = format!(r#"</office:styles><office:automatic-styles><style:page-layout style:name="pm1"><style:page-layout-properties fo:page-width="{w}cm" fo:page-height="{h}cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Default" style:page-layout-name="pm1"/></office:master-styles><office:styles>"#);
        let xlsx = to_xlsx(&ods(AUTO, r#"<table:table table:name="A"><table:table-row><table:table-cell office:value-type="string"><text:p>a</text:p></table:table-cell></table:table-row></table:table>"#, &styles, "")).unwrap().bytes;
        let sheet = String::from_utf8(Package::from_bytes(xlsx.clone()).unwrap().part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let paper = workbook(&xlsx).sheets[0].print.paper;
        assert!((paper.0 as f64 / 72. * 2.54 - w).abs() < 0.02 && (paper.1 as f64 / 72. * 2.54 - h).abs() < 0.02, "{w} x {h}: {paper:?}");
        assert!(sheet.contains(&format!("paperSize=\"{n}\"")), "{w} x {h}: {sheet}");
        let (a, b, landscape) = size(&from_xlsx(&xlsx).unwrap().bytes);
        assert!((a - w).abs() < 0.02 && (b - h).abs() < 0.02 && landscape == (w > h), "{w} x {h}: {a} x {b}");
    }
}

#[test]
fn a_wide_padding_is_an_indent() {
    let style = |n: &str, parent: &str, padding: &str, align: &str| format!(r#"<style:style style:name="{n}" style:family="table-cell"{parent}><style:table-cell-properties style:text-align-source="fix" {padding}/><style:paragraph-properties fo:text-align="{align}"/></style:style>"#);
    let wide = r#"fo:padding-left="0.035cm" fo:padding-right="0.335cm""#;
    let autos = style("a", "", wide, "end") + &style("b", "", wide, "start") + &style("c", "", r#"fo:padding="0.7cm""#, "start") + &style("d", "", r#"fo:padding="0.035cm""#, "end") + &style("e", "", r#"fo:padding="1e30cm""#, "end");
    let cells: String = ["a", "b", "c", "d", "e"].iter().map(|s| format!(r#"<table:table-cell table:style-name="{s}" office:value-type="string"><text:p>x</text:p></table:table-cell>"#)).collect();
    let b = ods(&autos, &format!(r#"<table:table table:name="h"><table:table-row>{cells}</table:table-row></table:table>"#), "", "");
    let indents = |b: &[u8]| {
        let l = workbook(b);
        (0..5).map(|c| l.styles.style(l.sheets[0].style(0, c)).indent).collect::<Vec<_>>()
    };
    let x = to_xlsx(&b).unwrap().bytes;
    assert_eq!(indents(&x)[..4], [1, 0, 2, 0]);
    assert!(indents(&x)[4] <= 15);
}

/// LibreOffice writes a format that its headers also have only in `styles.xml`.
#[test]
fn a_format_written_only_with_the_headers() {
    let two = |name: &str, n: u8| format!("<number:number-style style:name=\"{name}\"><number:number number:decimal-places=\"{n}\" number:min-decimal-places=\"{n}\" number:min-integer-digits=\"1\"/></number:number-style>");
    let cell = |s: &str| format!("<table:table-cell table:style-name=\"{s}\" office:value-type=\"float\" office:value=\"3\"/>");
    let style = |s: &str, d: &str| format!("<style:style style:name=\"{s}\" style:family=\"table-cell\" style:data-style-name=\"{d}\"/>");
    let body = format!("<table:table table:name=\"H\"><table:table-row>{}{}</table:table-row></table:table>", cell("ce1"), cell("ce2"));
    let b = ods(&(two("N3", 1) + &style("ce1", "N2") + &style("ce2", "N3")), &body, "", "");
    let mut q = Package::from_bytes(b).unwrap();
    let s = String::from_utf8(q.part("styles.xml").unwrap()).unwrap();
    // What the content says of a name is what counts there.
    let s = s.replacen("</office:styles>", &format!("</office:styles><office:automatic-styles>{}{}</office:automatic-styles>", two("N2", 2), two("N3", 3)), 1);
    q.set("styles.xml", s.into_bytes());
    let l = workbook(&to_xlsx(&q.write().unwrap()).unwrap().bytes);
    assert_eq!((show(&l, 0, "A1"), show(&l, 0, "B1")), ("3,00".into(), "3,0".into()));
}

/// A formula without a format of its own is seen in LibreOffice with that of what it reads: the
/// file only says so in its text.
#[test]
fn formulas_that_take_the_format_of_what_they_read() {
    let cell = |style: &str, f: &str, v: &str, t: &str| format!("<table:table-cell{style} table:formula=\"of:={f}\" office:value-type=\"float\" office:value=\"{v}\"><text:p>{t}</text:p></table:table-cell>");
    let own = " table:style-name=\"ce3\"";
    let row = [cell("", "[.B9]", "395.1", "395,10 €"), cell("", "[.B9]/2", "0.125", "12,50%"), cell("", "[.B9]", "46040", "18/01/26"), cell(own, "[.B9]", "0.5", "50,0 €")].concat();
    let number = "<table:table-cell office:value-type=\"float\" office:value=\"3\"><text:p>3 €</text:p></table:table-cell>";
    let l = workbook(&to_xlsx(&ods(AUTO, &format!("<table:table table:name=\"Uno\"><table:table-row>{row}{number}</table:table-row></table:table>"), STYLES, "")).unwrap().bytes);
    assert_eq!(["A1", "B1", "C1", "D1", "E1"].map(|c| show(&l, 0, c)), ["395,10 €", "12,50%", "18/01/26", "50,00%", "3"]);
}

/// The same picture in several sheets is one file, also when the XLSX has a copy for each.
#[test]
fn a_picture_of_several_sheets_is_one_file() {
    let count = |b: &[u8], dir: &str| Package::from_bytes(b.to_vec()).unwrap().names().filter(|n| n.starts_with(dir)).count();
    let sheet = |n: &str| format!(r#"<table:table table:name="{n}"><table:shapes><draw:frame svg:width="2cm" svg:height="1cm" svg:x="1cm" svg:y="0.5cm"><draw:image xlink:href="Pictures/logo.png"/></draw:frame></table:shapes><table:table-row><table:table-cell/></table:table-row></table:table>"#);
    let mut q = Package::from_bytes(ods("", &[sheet("A"), sheet("B"), sheet("C")].concat(), "", "")).unwrap();
    q.set("Pictures/logo.png", PNG.to_vec());
    let x = to_xlsx(&q.write().unwrap()).unwrap().bytes;
    assert_eq!(count(&x, "xl/media/"), 1);
    let mut q = Package::from_bytes(x).unwrap();
    let rels = "xl/drawings/_rels/drawing2.xml.rels";
    let r = String::from_utf8(q.part(rels).unwrap()).unwrap();
    assert!(r.contains("media/imagen1.png"));
    q.set(rels, r.replace("imagen1", "imagen9").into_bytes());
    q.set("xl/media/imagen9.png", PNG.to_vec());
    let o = from_xlsx(&q.write().unwrap()).unwrap().bytes;
    assert_eq!(count(&o, "pictures/") + count(&o, "Pictures/"), 1);
    let l = workbook(&to_xlsx(&o).unwrap().bytes);
    assert!(l.sheets.len() == 3 && l.sheets.iter().all(|h| matches!(&h.objects[0].content, spreadsheet::Content::Image(b) if b.as_slice() == PNG)));
}

/// A big sheet that is only going to be read comes without compressing, and compressed afterwards it has
/// the same parts; a small one, or one with rows that repeat, comes compressed.
#[test]
fn big_sheets_to_read_are_not_compressed() {
    let row = |i: u32| format!("<table:table-row><table:table-cell office:value-type=\"float\" office:value=\"{i}\"/><table:table-cell office:value-type=\"string\"><text:p>ñandú {}</text:p></table:table-cell></table:table-row>", i % 700);
    let sheet = |name: &str, n: u32, more: &str| format!("<table:table table:name=\"{name}\">{}{more}</table:table>", (0..n).map(row).collect::<String>());
    let many = "<table:table-row table:number-rows-repeated=\"5000\"><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row>";
    let b = ods("", &[sheet("A", 40_000, ""), sheet("B", 3, ""), sheet("C", 40_000, many)].concat(), "", "");
    let (usual, loose) = (to_xlsx(&b).unwrap().bytes, super::to_xlsx_to_read(&b).unwrap().bytes);
    let mut a = ooxml::archive(&loose).unwrap();
    let kinds: Vec<_> = (1..=3).map(|k| a.by_name(&format!("xl/worksheets/sheet{k}.xml")).unwrap().compression() == zip::CompressionMethod::Stored).collect();
    assert_eq!(kinds, [true, false, false]);
    // The same parts, in the same order and in as few bytes: how they were given to the compressor changes some.
    let packed = super::packed_sheets(&loose).unwrap();
    let parts = |b: &[u8]| {
        let mut a = ooxml::archive(b).unwrap();
        (0..a.len()).map(|i| {
            let mut e = a.by_index(i).unwrap();
            let mut v = vec![];
            std::io::Read::read_to_end(&mut e, &mut v).unwrap();
            (e.name().unwrap().to_string(), e.compression(), v)
        }).collect::<Vec<_>>()
    };
    assert!(parts(&packed) == parts(&usual));
    assert!(packed.len().abs_diff(usual.len()) < usual.len() / 50 && loose.len() > 2 * usual.len());
    assert!(super::packed_sheets(&usual).is_none());
}

/// Edited here and taken to ODS: a cell that says it has no format in a column that has one, a list that
/// goes on below merged cells, and an error among what a formula fills.
#[test]
fn what_is_said_of_cells_goes_to_ods() {
    use spreadsheet::{edit::Editor, validation::{Class, Validation}, Range, Restyle, Workbook};
    let r = |s: &str| Range::read(s).unwrap();
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let l = &mut l;
    e.write(l, 0, vec![(0, 0, "1".into()), (1, 0, "=1/0".into()), (2, 0, "3".into()), (0, 6, "x".into())]).unwrap();
    e.write_array(l, 0, r("C1:C3"), "=A1:A3").unwrap();
    e.style(l, 0, r("E1:E1048576"), &|_, _| vec![Restyle::Bold(true)]).unwrap();
    let plain = Editor::copy(l, 0, r("G5"), String::new(), false);
    e.paste(l, 0, r("E2"), &plain, false).unwrap();
    e.validate(l, 0, r("H1:H4"), Some(Validation { class: Class::Whole, operator: "between".into(), f1: "0".into(), f2: "9".into(), blank: true, ..Default::default() })).unwrap();
    e.merge(l, 0, r("G3:I3")).unwrap();
    let back = workbook(&to_xlsx(&from_xlsx(&e.bytes(l).unwrap()).unwrap().bytes).unwrap().bytes);
    let (h, was) = (&back.sheets[0], &l.sheets[0]);
    let bold = |l: &Workbook, h: &spreadsheet::Sheet| [0, 1, 2].map(|f| l.styles.font(l.styles.style(h.style(f, 4))).bold);
    assert_eq!((bold(l, was), bold(&back, h)), ([true, false, true], [true, false, true]));
    assert_eq!(h.validations.iter().flat_map(|v| v.ranges.clone()).collect::<Vec<_>>(), [r("H1:H4")]);
    assert_eq!([0, 1, 2].map(|f| (back.visible(h, f, 2), h.formula(f, 2).is_some())), [("1".to_string(), true), ("#¡DIV/0!".to_string(), false), ("3".to_string(), false)]);
}

/// What is seen through a shape, its dashes and its straight gradients go to ODS and come back.
#[test]
fn the_looks_of_shapes_go_to_ods() {
    use spreadsheet::{edit::Editor, shapes::Shape, Content};
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let made = Shape { fill: Some(0x0000FF), opacity: (0.4, 0.7035), dash: Some("lgDash"), ..Shape::new("rect") };
    e.insert_shape(&mut l, 0, [20., 20., 100., 60.], &made).unwrap();
    let gs = |v: &[(u32, &str, u32)]| v.iter().map(|(p, c, a)| format!("<a:gs pos=\"{p}\"><a:srgbClr val=\"{c}\">{}</a:srgbClr></a:gs>", if *a < 100_000 { format!("<a:alpha val=\"{a}\"/>") } else { String::new() })).collect::<String>();
    let (whole, half) = (100_000, 50_000);
    let looks = [
        format!("<a:gradFill><a:gsLst>{}</a:gsLst><a:lin ang=\"2700000\" scaled=\"0\"/></a:gradFill>", gs(&[(0, "FF0000", whole), (40_000, "00FF00", whole), (100_000, "0000FF", whole)])),
        format!("<a:gradFill><a:gsLst>{}</a:gsLst><a:lin ang=\"0\" scaled=\"0\"/></a:gradFill>", gs(&[(0, "FF0000", whole), (100_000, "FF0000", 10_000)])),
        format!("<a:gradFill><a:gsLst>{}</a:gsLst><a:path path=\"circle\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path></a:gradFill>", gs(&[(0, "FFFFFF", half), (100_000, "0000FF", half)])),
        "<a:pattFill prst=\"wdUpDiag\"><a:fgClr><a:srgbClr val=\"CC0000\"/></a:fgClr><a:bgClr><a:srgbClr val=\"FFFF00\"/></a:bgClr></a:pattFill>".into(),
        "<a:solidFill><a:srgbClr val=\"DDE8F7\"/></a:solidFill>".into(),
    ];
    for k in 0..looks.len() {
        e.insert_shape(&mut l, 0, [20. + 120. * k as f64, 120., 100., 60.], &Shape { fill: Some(0x123450 + k as u32), ..Shape::new("ellipse") }).unwrap();
    }
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let mut d = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    for (k, look) in looks.iter().enumerate() {
        let at = d.find(&format!("12345{k}")).unwrap();
        let (from, to) = (d[..at].rfind("<a:solidFill").unwrap(), at + d[at..].find("</a:solidFill>").unwrap() + 14);
        d.replace_range(from..to, look);
    }
    let end = d.rfind("</xdr:spPr>").unwrap();
    d.insert_str(end, "<a:effectLst><a:outerShdw blurRad=\"50800\" dist=\"63500\" dir=\"2700000\"><a:srgbClr val=\"102030\"><a:alpha val=\"40000\"/></a:srgbClr></a:outerShdw></a:effectLst>");
    q.set("xl/drawings/drawing1.xml", d.into_bytes());
    let ods = from_xlsx(&q.write().unwrap()).unwrap().bytes;
    let mut back = to_xlsx(&ods).unwrap().bytes;
    // And the same the second time.
    for _ in 0..2 {
        let w = workbook(&back);
        let s: Vec<&Shape> = w.sheets[0].objects.iter().filter_map(|o| if let Content::Shape(s) = &o.content { Some(&**s) } else { None }).collect();
        assert_eq!((s[0].fill, s[0].opacity, s[0].dash), (Some(0xFF), (0.4, 0.7035), Some("lgDash")));
        let g = |k: usize| s[k].look.as_ref().unwrap().child("gradFill").unwrap();
        let stops = |k: usize| g(k).child("gsLst").unwrap().children.iter().map(|s| {
            let c = &s.children[0];
            (s.num::<u32>("pos").unwrap(), c.attr("val").unwrap().to_string(), c.child("alpha").and_then(|a| a.num::<u32>("val")).unwrap_or(100_000))
        }).collect::<Vec<_>>();
        let of = |v: &[(u32, &str, u32)]| v.iter().map(|x| (x.0, x.1.to_string(), x.2)).collect::<Vec<_>>();
        assert_eq!(stops(1), of(&[(0, "FF0000", whole), (40_000, "00FF00", whole), (100_000, "0000FF", whole)]));
        assert_eq!(g(1).child("lin").unwrap().attr("ang"), Some("2700000"));
        assert_eq!(stops(2), of(&[(0, "FF0000", whole), (100_000, "FF0000", 10_000)]));
        assert_eq!(stops(3), of(&[(0, "FFFFFF", half), (100_000, "0000FF", half)]));
        assert_eq!(g(3).child("path").unwrap().attr("path"), Some("circle"));
        let p = s[4].look.as_ref().unwrap().child("pattFill").unwrap();
        assert_eq!((p.attr("prst"), p.child("fgClr").unwrap().children[0].attr("val"), p.child("bgClr").unwrap().children[0].attr("val")), (Some("wdUpDiag"), Some("CC0000"), Some("FFFF00")));
        let d = s[5].look.as_ref().unwrap().path(&["effectLst", "outerShdw"]).unwrap();
        assert!((d.num::<i64>("dist").unwrap() - 63_500).abs() < 100 && (d.num::<i64>("dir").unwrap() - 2_700_000).abs() < 9_000 && (d.num::<i64>("blurRad").unwrap() - 50_800).abs() < 400);
        assert_eq!((d.children[0].attr("val"), d.children[0].child("alpha").unwrap().attr("val")), (Some("102030"), Some("40000")));
        back = to_xlsx(&from_xlsx(&back).unwrap().bytes).unwrap().bytes;
    }
}

/// A function that nobody knows is as it was written, and the known ones are in upper case.
#[test]
fn an_unknown_function_keeps_its_letters() {
    use super::formulas::{to_excel, to_odf};
    for f in ["SUMteh(TEH10:C61)", "sumthe(1)+SUM(A1)", "Año.x(1)"] {
        assert_eq!(to_excel(&to_odf(f, 0, 0).unwrap()).unwrap(), f);
    }
    assert_eq!(to_excel("of:=sum([.A1];Bin2Dec(1))").unwrap(), "SUM(A1,BIN2DEC(1))");
    assert_eq!(to_excel("of:=com.microsoft.xlookup(1)+legacy.chidist(1;2)+unichar(1)").unwrap(), "_xlfn.XLOOKUP(1)+CHIDIST(1,2)+_xlfn.UNICHAR(1)");
    for x in spreadsheet::catalog::every() {
        assert_eq!(to_excel(&format!("of:={}(1)", x.english.to_lowercase())).unwrap(), to_excel(&format!("of:={}(1)", x.english)).unwrap());
    }
}

/// An array that calls a function that nobody knows, with room or without it.
#[test]
fn an_array_of_an_unknown_function_keeps_its_error() {
    use spreadsheet::{edit::Editor, Workbook};
    let b = spreadsheet::blank::template("Uno").write().unwrap();
    let open = |b: &[u8]| Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    let mut bad = vec![];
    for lang in [ooxml::regional::Regional::EnUs, ooxml::regional::Regional::EsEs] {
        ooxml::regional::with_regional(lang, || {
            for t in ["=xSUM(1)", "=SEQUENCE(3)", "=SEQUENCE(3)^xSUM(1)", "=xSUM(SEQUENCE(3))", "=SEQUENCE(3)^SUM(xSUM())", "=xSUM(1)^SEQUENCE(3)", "=SEQUENCE(3)&xSUM(1)"] {
                for taken in [None, Some(1), Some(2)] {
                    let mut l = open(&b);
                    let mut e = Editor::new(b.clone(), false).unwrap();
                    if let Some(r) = taken {
                        e.write(&mut l, 0, vec![(r, 0, "x".into())]).unwrap();
                    }
                    e.write(&mut l, 0, vec![(0, 0, t.into())]).unwrap();
                    let see = |l: &Workbook| (0..4).map(|f| format!("{} {:?}", l.visible(&l.sheets[0], f, 0), l.sheets[0].formula(f, 0).map(|x| x.to_string()))).collect::<Vec<_>>();
                    let was = see(&l);
                    let x = match e.bytes(&l) {
                        Ok(x) => x,
                        Err(x) => { bad.push(format!("{t} {taken:?}: {was:?} {x}")); continue }
                    };
                    let again = see(&open(&x));
                    if again != was { bad.push(format!("{t} {taken:?} xlsx: {was:?} {again:?}")); }
                    let ods = super::from_xlsx(&x).unwrap().bytes;
                    let again = see(&open(&super::to_xlsx(&ods).unwrap().bytes));
                    if again != was { bad.push(format!("{t} {taken:?} ods: {was:?} {again:?}")); }
                }
            }
        });
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// What only LibreOffice has in a sheet: it went with nothing said.
#[test]
fn what_only_a_sheet_of_libreoffice_has_is_said() {
    let said = |shapes: &str, base: &str| {
        let body = format!("<table:table table:name=\"H\"><table:shapes>{shapes}</table:shapes><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table><table:database-ranges><table:database-range table:name=\"d\" table:target-range-address=\"H.A1:H.B3\" table:display-filter-buttons=\"true\">{base}</table:database-range></table:database-ranges>");
        to_xlsx(&ods("", &body, "", "")).unwrap().warnings
    };
    let line = |n: &str| format!("<draw:{n} svg:x1=\"1cm\" svg:y1=\"1cm\" svg:x2=\"3cm\" svg:y2=\"1cm\"/>");
    assert!(said(&line("line"), "").is_empty());
    assert_eq!(said(&line("measure"), ""), ["Las líneas de cota de una hoja quedan como flechas sin su medida."]);
    for base in ["<table:database-source-sql table:database-name=\"b\" table:sql-statement=\"select 1\"/>", "<table:filter table:condition-source=\"cell-range\" table:condition-source-range-address=\"H.E1:H.F2\"/>"] {
        assert!(said("", base).iter().any(|w| w.starts_with("Un rango con botones de filtro que venía")), "{base}");
    }
}
