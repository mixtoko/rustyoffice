//! What LibreOffice Calc makes from its menus and has no equal in Excel: after going through here
//! it is still in the ODS, and it is seen as there.
use odf::sheets::{from_xlsx, to_xlsx};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:chart="urn:oasis:names:tc:opendocument:xmlns:chart:1.0" xmlns:form="urn:oasis:names:tc:opendocument:xmlns:form:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:calcext="urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0""#;

/// One sheet with four rows of three numbers. `inside`: at the start of the sheet; `cell`: in its
/// first cell; `after`: once the sheet has ended; `more`: other files.
fn ods(autos: &str, inside: &str, cell: &str, after: &str, end: &str, more: &[(&str, String)]) -> Vec<u8> {
    let rows: String = (1..5).map(|i| format!(r#"<table:table-row><table:table-cell table:style-name="c" office:value-type="float" office:value="{i}"><text:p>{i}</text:p>{}</table:table-cell><table:table-cell office:value-type="float" office:value="2{i}"/><table:table-cell office:value-type="float" office:value="1{i}"/></table:table-row>"#, if i == 1 { cell } else { "" })).collect();
    let content = format!(r#"<office:document-content {NS} office:version="1.3"><office:automatic-styles>{autos}</office:automatic-styles><office:body><office:spreadsheet><table:table table:name="S">{inside}<table:table-column table:number-columns-repeated="3"/>{rows}{end}</table:table>{after}</office:spreadsheet></office:body></office:document-content>"#);
    let mut q = ooxml::Package::new(&[]);
    q.set("mimetype", b"application/vnd.oasis.opendocument.spreadsheet".to_vec());
    q.set("content.xml", content.into_bytes());
    for (name, x) in more {
        q.set(name, x.clone().into_bytes());
    }
    q.write().unwrap()
}
fn part(file: &[u8], name: &str) -> String {
    let b = ooxml::Package::from_bytes(file.to_vec()).unwrap().part(name).unwrap_or_else(|_| panic!("{name}"));
    String::from_utf8(b).unwrap()
}
fn back(xlsx: &[u8]) -> String {
    part(&from_xlsx(xlsx).unwrap().bytes, "content.xml")
}
fn all_in(x: &str, wanted: &[&str]) {
    for w in wanted {
        assert!(x.contains(w), "{w} in {x}");
    }
}

/// Those of Data > Define Range, and those that a standard or an advanced filter leaves.
#[test]
fn a_database_range_keeps_its_filter_its_order_and_its_subtotals() {
    let ranges = r#"<table:database-ranges><table:database-range table:name="Sales" table:target-range-address="S.A1:S.C4" table:contains-header="false"><table:sort><table:sort-by table:field-number="1" table:order="descending"/></table:sort><table:filter table:target-range-address="S.G1"><table:filter-or><table:filter-condition table:value="Z" table:operator="begins-with" table:field-number="0"/></table:filter-or></table:filter><table:subtotal-rules><table:subtotal-rule table:group-by-field-number="0"><table:subtotal-field table:field-number="2" table:function="sum"/></table:subtotal-rule></table:subtotal-rules></table:database-range></table:database-ranges>"#;
    let xlsx = to_xlsx(&ods("", "", "", ranges, "", &[])).unwrap().bytes;
    // A formula may use it.
    all_in(&part(&xlsx, "xl/workbook.xml"), &[r#"name="Sales""#, "$A$1:$C$4"]);
    let x = back(&xlsx);
    all_in(&x, &[r#"table:name="Sales""#, r#"table:order="descending""#, r#"table:operator="begins-with""#, r#"table:target-range-address="S.G1""#, r#"table:function="sum""#]);
    assert!(!x.contains("table:named-range "), "{x}");
}

/// A date that only shows its quarter was an empty cell, and it came back as a number.
#[test]
fn a_date_that_only_says_its_quarter_is_seen() {
    let autos = r#"<number:date-style style:name="N1"><number:quarter number:style="long"/></number:date-style><style:style style:name="c" style:family="table-cell" style:data-style-name="N1"/>"#;
    let xlsx = to_xlsx(&ods(autos, "", "", "", "", &[])).unwrap().bytes;
    all_in(&part(&xlsx, "xl/styles.xml"), &["yyyy\\-mm\\-dd"]);
    all_in(&back(&xlsx), &["<number:quarter"]);
}

/// LibreOffice only says the colour of the negative ones if it is another, and may put an `=` before a formula.
#[test]
fn a_data_bar_has_the_colour_and_the_ends_that_it_says() {
    let bar = r##"<calcext:conditional-formats><calcext:conditional-format calcext:target-range-address="S.A1:S.A4"><calcext:data-bar calcext:max-length="100" calcext:positive-color="#123456" calcext:axis-color="#000000"><calcext:formatting-entry calcext:value="=[.B1]" calcext:type="formula"/><calcext:formatting-entry calcext:value="0" calcext:type="auto-maximum"/></calcext:data-bar></calcext:conditional-format></calcext:conditional-formats>"##;
    let x = part(&to_xlsx(&ods("", "", "", "", bar, &[])).unwrap().bytes, "xl/worksheets/sheet1.xml");
    assert!(!x.contains("FFFF0000"), "{x}");
    all_in(&x, &["negativeBarColorSameAsPositive=\"1\"", "<xm:f>B1</xm:f>"]);
}

fn form(inside: &str, n: usize) -> Vec<u8> {
    let forms = format!(r#"<office:forms><form:form form:name="F">{inside}</form:form></office:forms>"#);
    let seen: String = (0..n).map(|i| format!(r#"<draw:control draw:control="k{i}" svg:x="1cm" svg:y="{}cm" svg:width="4cm" svg:height="0.6cm"/>"#, i + 1)).collect();
    ods("", &format!("{forms}<table:shapes>{seen}</table:shapes>"), "", "", "", &[])
}

/// What Excel does not say of a control: its name, its lines, its kind, its hint.
#[test]
fn the_controls_of_a_form_are_as_they_were() {
    let xlsx = to_xlsx(&form(r#"<form:text form:name="who" form:id="k0" form:current-value="Ann" form:max-length="9"><form:properties><form:property form:property-name="HelpText" office:value-type="string" office:string-value="Hint"/></form:properties></form:text><form:listbox form:name="which" form:id="k1" form:dropdown="true"><form:option form:label="red"/><form:option form:label="blue"/></form:listbox><form:number form:name="many" form:id="k2" form:current-value="7" form:max-value="50"/><form:file form:name="where" form:id="k3"/>"#, 4)).unwrap().bytes;
    all_in(&back(&xlsx), &[r#"form:name="who""#, r#"form:current-value="Ann""#, r#"form:max-length="9""#, r#"office:string-value="Hint""#, r#"form:label="red""#, r#"form:label="blue""#, "<form:number ", r#"form:max-value="50""#, "<form:file "]);
}

/// What LibreOffice shows as asterisks is not text of the sheet, and it goes on in its file.
#[test]
fn a_password_field_does_not_show_what_it_has() {
    let xlsx = to_xlsx(&form(r#"<form:password form:name="key" form:id="k0" form:echo-char="*" form:current-value="hush"/>"#, 1)).unwrap().bytes;
    let vml = part(&xlsx, "xl/drawings/vmlDrawing1.vml");
    let shown = &vml[vml.find("<v:textbox").unwrap()..vml.find("</v:textbox>").unwrap()];
    assert!(!shown.contains("hush"), "{shown}");
    all_in(&back(&xlsx), &["<form:password ", r#"form:echo-char="*""#, r#"form:current-value="hush""#]);
}

/// What is done here is said over what it was.
#[test]
fn a_control_that_changes_says_so_and_keeps_the_rest() {
    let xlsx = to_xlsx(&form(r#"<form:checkbox form:name="ok" form:id="k0" form:label="Agree" form:title="Tip"/>"#, 1)).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(xlsx).unwrap();
    let vml = String::from_utf8(q.part("xl/drawings/vmlDrawing1.vml").unwrap()).unwrap();
    assert!(!vml.contains("<x:Checked>"), "{vml}");
    let ticked = vml.replace("</x:ClientData>", "<x:Checked>1</x:Checked></x:ClientData>");
    q.set("xl/drawings/vmlDrawing1.vml", ticked.into_bytes());
    let x = back(&q.write().unwrap());
    all_in(&x, &[r#"form:name="ok""#, r#"form:title="Tip""#, r#"form:current-state="checked""#, r#"form:label="Agree""#]);
    assert_eq!(x.matches("<form:checkbox").count(), 1);
}

/// Curves, dimension lines, callouts and parts of an ellipse were not seen, and were wiped on saving.
#[test]
fn every_shape_drawn_in_calc_is_seen_and_stays() {
    let autos = r##"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:stroke="solid" svg:stroke-color="#3465a4" draw:fill="solid" draw:fill-color="#729fcf"/></style:style>"##;
    let at = r#"draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm""#;
    let shapes = [
        ("curve", format!(r#"<draw:path draw:name="curve" {at} svg:viewBox="0 0 2400 1200" svg:d="M0 0c800 2000 1500-500 2400 1200"><text:p/></draw:path>"#), "<a:cubicBezTo>"),
        ("size", r#"<draw:measure draw:name="size" draw:style-name="g" svg:x1="1cm" svg:y1="1cm" svg:x2="4cm" svg:y2="1cm"><text:p><text:measure text:kind="value">30</text:measure><text:s/><text:measure text:kind="unit">mm</text:measure></text:p></draw:measure>"#.into(), ">mm<"),
        ("note", format!(r#"<draw:caption draw:name="note" {at} draw:caption-point-x="-1cm" draw:caption-point-y="1cm"><text:p>look</text:p></draw:caption>"#), "borderCallout1"),
        ("slice", format!(r#"<draw:ellipse draw:name="slice" {at} draw:kind="section" draw:start-angle="30" draw:end-angle="200"><text:p/></draw:ellipse>"#), "prst=\"pie\""),
        ("line", r#"<draw:line draw:name="line" draw:style-name="g" svg:x1="1cm" svg:y1="1cm" svg:x2="4cm" svg:y2="1cm"><text:p>on it</text:p></draw:line>"#.into(), ">on it<"),
    ];
    for (name, shape, seen) in shapes {
        // Fixed to the page, and in a cell.
        for file in [ods(autos, &format!("<table:shapes>{shape}</table:shapes>"), "", "", "", &[]), ods(autos, "", &shape, "", "", &[])] {
            let xlsx = to_xlsx(&file).unwrap().bytes;
            all_in(&part(&xlsx, "xl/drawings/drawing1.xml"), &[&format!("name=\"{name}\""), seen]);
            let x = back(&xlsx);
            all_in(&x, &[&format!("draw:name=\"{name}\"")]);
            assert!(!["size", "line"].contains(&name) || x.contains(seen), "{name} in {x}");
        }
    }
}

/// LibreOffice leaves series without values behind those of a stock chart, and none was seen.
#[test]
fn a_stock_chart_with_empty_series_is_one() {
    let series: String = ["A", "B", "C"].map(|c| format!(r#"<chart:series chart:values-cell-range-address="S.{c}1:S.{c}4" chart:attached-axis="primary-y"/>"#)).concat();
    let chart = format!(r#"<office:document-content {NS} office:version="1.3"><office:body><office:chart><chart:chart svg:width="8cm" svg:height="5cm" chart:class="chart:stock"><chart:plot-area><chart:axis chart:dimension="x" chart:name="primary-x"/><chart:axis chart:dimension="y" chart:name="primary-y"/>{series}<chart:series chart:attached-axis="primary-y"/><chart:series chart:attached-axis="primary-y"/></chart:plot-area></chart:chart></office:chart></office:body></office:document-content>"#);
    let frame = r#"<draw:frame svg:width="8cm" svg:height="5cm" svg:x="5cm" svg:y="1cm"><draw:object xlink:href="./Object 1" xlink:type="simple"/></draw:frame>"#;
    let manifest = r#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.spreadsheet"/><manifest:file-entry manifest:full-path="Object 1/" manifest:media-type="application/vnd.oasis.opendocument.chart"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="Object 1/content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#;
    let xlsx = to_xlsx(&ods("", "", frame, "", "", &[("Object 1/content.xml", chart), ("META-INF/manifest.xml", manifest.into())])).unwrap().bytes;
    let x = part(&xlsx, "xl/charts/chart1.xml");
    all_in(&x, &["<c:stockChart>"]);
    assert_eq!(x.matches("<c:ser>").count(), 3);
}

/// The picture that fills a shape, as it covers it, there and back, once in the file however many have it.
#[test]
fn a_shape_filled_with_a_picture_keeps_it() {
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x40\0\0\0\x20\x08\x06\0\0\0\x1f\x15\xc4\x89".to_vec();
    let ways = ["style:repeat=\"stretch\"", "style:repeat=\"repeat\" draw:fill-image-width=\"1cm\" draw:fill-image-height=\"0.5cm\" draw:fill-image-ref-point=\"top-left\"", "style:repeat=\"no-repeat\" draw:fill-image-width=\"1cm\" draw:fill-image-height=\"1cm\" draw:fill-image-ref-point=\"center\" draw:opacity=\"40%\"", "style:repeat=\"stretch\" draw:fill-color=\"#123456\""];
    let autos: String = ways.iter().enumerate().map(|(i, w)| format!(r#"<style:style style:name="g{i}" style:family="graphic"><style:graphic-properties draw:fill="bitmap" draw:fill-image-name="{}" {w}/></style:style>"#, if i == 3 { "gone" } else { "Bitmap_20_1" })).collect();
    let rect = |i: usize| format!(r#"<draw:rect draw:style-name="g{i}" svg:x="{}cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/>"#, 1 + 3 * i);
    let shapes = format!("<table:shapes>{}<draw:g>{}{}</draw:g></table:shapes>", (0..4).map(rect).collect::<String>(), rect(5).replace("g5", "g0"), rect(6).replace("g6", "g1"));
    let styles = format!(r#"<office:document-styles {NS} office:version="1.3"><office:styles><draw:fill-image draw:name="Bitmap_20_1" xlink:href="Pictures/a.png" xlink:type="simple"/><draw:fill-image draw:name="gone" xlink:href="Pictures/none.png" xlink:type="simple"/></office:styles></office:document-styles>"#);
    let mut q = ooxml::Package::from_bytes(ods(&autos, &shapes, "", "", "", &[("styles.xml", styles)])).unwrap();
    q.set("Pictures/a.png", png.clone());
    let xlsx = to_xlsx(&q.write().unwrap()).unwrap();
    assert!(!xlsx.warnings.iter().any(|w| w.contains("imagen")), "{:?}", xlsx.warnings);
    let x = part(&xlsx.bytes, "xl/drawings/drawing1.xml");
    // The one that is out of the file is linked.
    assert_eq!((x.matches("<a:blipFill").count(), x.matches("r:link=").count()), (6, 1), "{x}");
    all_in(&x, &["<a:tile ", "amt=\"40000\""]);
    assert_eq!(part(&xlsx.bytes, "xl/drawings/_rels/drawing1.xml.rels").matches("/image\"").count(), 2);
    let again = from_xlsx(&xlsx.bytes).unwrap();
    assert!(!again.warnings.iter().any(|w| w.contains("imagen")), "{:?}", again.warnings);
    let c = part(&again.bytes, "content.xml");
    assert_eq!(c.matches("draw:fill=\"bitmap\"").count(), 6, "{c}");
    all_in(&c, &["style:repeat=\"stretch\"", "style:repeat=\"repeat\"", "style:repeat=\"no-repeat\"", "draw:opacity=\"40%\"", "draw:fill-image-width=\"1.000cm\" draw:fill-image-height=\"0.500cm\""]);
    let styles = part(&again.bytes, "styles.xml");
    assert_eq!(styles.matches("<draw:fill-image ").count(), 2, "{styles}");
    let mut q = ooxml::Package::from_bytes(again.bytes).unwrap();
    assert_eq!(q.names().filter(|n| n.to_ascii_lowercase().starts_with("pictures/")).count(), 1);
    let at = styles.split("xlink:href=\"").map(|h| h.split('"').next().unwrap()).find(|h| h.starts_with("Pictures/imagen")).unwrap();
    assert!(q.part(at).unwrap() == png);
}

/// Which scenario is active, the colour of its border and what is copied with it. What is no colour is not kept.
#[test]
fn a_scenario_is_as_it_was() {
    let table = |name: &str, more: &str| format!(r#"<table:table table:name="{name}"><table:scenario table:scenario-ranges="S.A1:S.A1" table:protected="true" {more}/><table:table-column/><table:table-row><table:table-cell office:value-type="float" office:value="9"/></table:table-row></table:table>"#);
    let after = table("Low", r##"table:is-active="true" table:border-color="#ff0000" table:copy-back="false" table:copy-styles="false""##) + &table("High", r#"table:is-active="false" table:border-color="red;is-active=true""#);
    let content = part(&ods("", "", "", "", "", &[]), "content.xml").replacen("</office:spreadsheet>", &(after + "</office:spreadsheet>"), 1);
    let mut q = ooxml::Package::from_bytes(ods("", "", "", "", "", &[])).unwrap();
    q.set("content.xml", content.into_bytes());
    let x = back(&to_xlsx(&q.write().unwrap()).unwrap().bytes);
    let said: Vec<&str> = x.split("<table:scenario ").skip(1).map(|s| s.split("/>").next().unwrap()).collect();
    all_in(said[0], &[r#"table:is-active="true""#, r##"table:border-color="#ff0000""##, r#"table:copy-back="false""#, r#"table:copy-styles="false""#]);
    assert!(said[1].contains(r#"table:is-active="false""#) && !said[1].contains("border-color"), "{}", said[1]);
}

/// What has no place here is said.
#[test]
fn what_is_lost_is_said() {
    let autos = r#"<style:style style:name="g" style:family="graphic"><style:graphic-properties draw:fill="bitmap" draw:fill-image-name="x"/></style:style>"#;
    let shape = r#"<table:shapes><draw:rect draw:style-name="g" svg:x="1cm" svg:y="1cm" svg:width="2cm" svg:height="2cm"/></table:shapes>"#;
    let range = r#"<table:database-ranges><table:database-range table:name="Sales" table:target-range-address="S.A1:S.C4" table:display-filter-buttons="true"><table:subtotal-rules><table:subtotal-rule table:group-by-field-number="0"/></table:subtotal-rules></table:database-range></table:database-ranges>"#;
    let said = to_xlsx(&ods(autos, shape, "", range, "", &[])).unwrap().warnings;
    assert!(said.iter().any(|w| w.contains("imagen que rellena")), "{said:?}");
    assert!(said.iter().any(|w| w.contains("subtotales")), "{said:?}");
}
