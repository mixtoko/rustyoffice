//! The pages of a sheet, its rules, its lists and its settings are in the ODS as LibreOffice had them.
use super::tests::ods;
use super::{from_xlsx, to_xlsx};
use ooxml::Package;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
fn round(b: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let x = to_xlsx(b).unwrap().bytes;
    testdir::package::check("the XLSX", &x);
    let o = from_xlsx(&x).unwrap().bytes;
    testdir::package::check("the ODS", &o);
    (x, o)
}
#[track_caller]
fn has(s: &str, all: &[&str]) {
    all.iter().for_each(|a| assert!(s.contains(a), "{a}: {s}"));
}
/// Two sheets, each with its page style: the layout, what goes in its header and in the master page.
fn pages(usage: &str, page: &str, header: &str) -> Vec<u8> {
    let zone = |k: &str, side: &str, p: &str| format!("<style:{k}-style><style:header-footer-properties fo:min-height=\"0.75cm\" fo:margin-{side}=\"0.25cm\" {p}/></style:{k}-style>");
    let styles = format!(
        "</office:styles><office:automatic-styles><style:page-layout style:name=\"pm1\"{usage}><style:page-layout-properties fo:margin-top=\"2cm\" {page}/>{}{}</style:page-layout></office:automatic-styles><office:master-styles>{}</office:master-styles><office:styles>",
        zone("header", "bottom", header),
        zone("footer", "top", ""),
        ["A", "B"].map(|n| format!("<style:master-page style:name=\"P_20_{n}\" style:display-name=\"P {n}\" style:page-layout-name=\"pm1\"><style:header><text:p>uno</text:p></style:header><style:footer><text:p>dos</text:p></style:footer></style:master-page>")).concat()
    );
    let auto = ["A", "B"].map(|n| format!("<style:style style:name=\"t{n}\" style:family=\"table\" style:master-page-name=\"P_20_{n}\"/>")).concat();
    let body = ["A", "B"].map(|n| format!("<table:table table:name=\"{n}\" table:style-name=\"t{n}\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>a</text:p></table:table-cell></table:table-row></table:table>")).concat();
    ods(&auto, &body, &styles, "")
}

#[test]
fn pages_keep_what_excel_does_not_have() {
    let page = "style:scale-to-pages=\"1\" style:num-format=\"i\" fo:background-color=\"#ffffcc\" fo:border=\"1.5pt solid #335566\" fo:padding=\"0.3cm\" style:shadow=\"#808080 0.1cm 0.1cm\" style:print=\"charts drawings formulas objects zero-values\"";
    let header = "fo:margin-left=\"1cm\" fo:border-bottom=\"0.75pt solid #000000\" fo:background-color=\"#c0c0c0\"";
    let (_, o) = round(&pages(" style:page-usage=\"mirrored\"", page, header));
    let s = part(&o, "styles.xml");
    has(&s, &["style:page-usage=\"mirrored\"", "style:scale-to-pages=\"1\"", "style:num-format=\"i\"", "fo:background-color=\"#ffffcc\"", "1.5pt solid #335566", "0.3cm", "style:shadow=\"#808080 0.1cm 0.1cm\"", "formulas"]);
    has(&s, &["fo:min-height=\"0.75cm\"", "fo:margin-bottom=\"0.25cm\"", "fo:margin-top=\"0.25cm\"", "fo:margin-left=\"1cm\"", "fo:border-bottom=\"0.75pt solid #000000\"", "fo:background-color=\"#c0c0c0\""]);
    assert!(!s.contains("scale-to-X"), "{s}");
    // Each sheet with its own, that have their names.
    has(&s, &["style:name=\"P_20_A\" style:display-name=\"P A\"", "style:name=\"P_20_B\" style:display-name=\"P B\""]);
    has(&part(&o, "content.xml"), &["style:master-page-name=\"P_20_A\"", "style:master-page-name=\"P_20_B\""]);
}

/// LibreOffice prints the comments that are always shown. A sheet that has them goes on sharing its page
/// with the others, and only one that is printed without them says so.
#[test]
fn comments_in_sight_are_printed() {
    let auto = ["A", "B"].map(|n| format!("<style:style style:name=\"t{n}\" style:family=\"table\" style:master-page-name=\"P\"/>")).concat();
    let styles = "</office:styles><office:automatic-styles><style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:margin-top=\"2cm\" style:print=\"charts drawings objects zero-values\"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"P\" style:page-layout-name=\"pm1\"/></office:master-styles><office:styles>";
    let body = [("A", "<office:annotation office:display=\"true\"><text:p>note</text:p></office:annotation>"), ("B", "")].map(|(n, c)| format!("<table:table table:name=\"{n}\" table:style-name=\"t{n}\"><table:table-row><table:table-cell office:value-type=\"string\">{c}<text:p>a</text:p></table:table-cell></table:table-row></table:table>")).concat();
    let (x, o) = round(&ods(&auto, &body, styles, ""));
    let (a, b) = (part(&x, "xl/worksheets/sheet1.xml"), part(&x, "xl/worksheets/sheet2.xml"));
    assert!(a.contains("cellComments=\"asDisplayed\"") && !b.contains("cellComments"), "{a} {b}");
    let s = part(&o, "styles.xml");
    assert!(s.matches("<style:master-page ").count() == 1 && !s.contains("ro:comments") && !s.contains("annotations"), "{s}");
    // Without them.
    let mut q = Package::from_bytes(x).unwrap();
    q.set("xl/worksheets/sheet1.xml", a.replace(" cellComments=\"asDisplayed\"", "").into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap().bytes;
    has(&part(&o, "styles.xml"), &["ro:comments=\"none\""]);
    assert!(!part(&to_xlsx(&o).unwrap().bytes, "xl/worksheets/sheet1.xml").contains("cellComments"));
}

/// A margin changed in one of the sheets is not undone, and two different pages do not share a name.
#[test]
fn a_change_of_the_page_is_not_undone() {
    let b = pages("", "fo:background-color=\"#ffffcc\"", "");
    let mut q = Package::from_bytes(to_xlsx(&b).unwrap().bytes).unwrap();
    let sheet = |q: &mut Package, n: u8| String::from_utf8(q.part(&format!("xl/worksheets/sheet{n}.xml")).unwrap().to_vec()).unwrap();
    let x = sheet(&mut q, 2).replace("ro:style=\"P B\"", "ro:style=\"P A\"");
    let i = x.find(" top=\"").unwrap() + 6;
    let x = format!("{}2{}", &x[..i], &x[i + x[i..].find('"').unwrap()..]);
    q.set("xl/worksheets/sheet2.xml", x.into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap().bytes;
    testdir::package::check("the ODS", &o);
    let s = part(&o, "styles.xml");
    let layouts: Vec<&str> = s.split("<style:page-layout ").skip(1).collect();
    assert_eq!(layouts.len(), 2);
    has(layouts[0], &["fo:min-height=\"0.75cm\"", "#ffffcc"]);
    assert!(!layouts[1].split("<style:footer-style>").next().unwrap().contains("fo:min-height=\"0.75cm\"") && layouts[1].contains("#ffffcc"), "{s}");
    assert_eq!(s.matches("style:display-name=\"P A\"").count(), 1);
}

#[test]
fn a_list_that_is_not_shown_and_rules_of_errors_and_years() {
    let list = |how: &str| format!("<table:content-validation table:name=\"v{how}\" table:condition=\"of:cell-content-is-in-list(&quot;a&quot;;&quot;b&quot;)\" table:allow-empty-cell=\"true\" table:display-list=\"{how}\" table:base-cell-address=\"A.A1\"/>");
    let rules = ["last-year", "this-year", "next-year"].map(|y| format!("<calcext:date-is calcext:style=\"Default\" calcext:date=\"{y}\"/>")).concat() + &["is-error", "is-no-error"].map(|v| format!("<calcext:condition calcext:apply-style-name=\"Default\" calcext:value=\"{v}\" calcext:base-cell-address=\"A.B2\"/>")).concat();
    let body = format!(
        "<table:content-validations>{}{}{}</table:content-validations><table:table table:name=\"A\"><table:table-row>{}</table:table-row><calcext:conditional-formats><calcext:conditional-format calcext:target-range-address=\"A.B2:A.B9\">{rules}</calcext:conditional-format></calcext:conditional-formats></table:table>",
        list("no"),
        list("none"),
        list("unsorted"),
        ["no", "none", "unsorted"].map(|n| format!("<table:table-cell table:content-validation-name=\"v{n}\"/>")).concat()
    );
    let b = ods("", &body, "", "");
    assert!(to_xlsx(&b).unwrap().warnings.is_empty());
    let (x, o) = round(&b);
    let x = part(&x, "xl/worksheets/sheet1.xml");
    assert_eq!(x.matches("showDropDown=\"1\"").count(), 2, "{x}");
    has(&x, &["type=\"containsErrors\"", "type=\"notContainsErrors\"", "YEAR(B2)=YEAR(TODAY())-1", "YEAR(B2)=YEAR(TODAY())+1"]);
    let c = part(&o, "content.xml");
    assert_eq!((c.matches("table:display-list=\"no\"").count(), c.matches("table:display-list=\"unsorted\"").count()), (2, 1), "{c}");
    has(&c, &["calcext:value=\"is-error\"", "calcext:value=\"is-no-error\"", "calcext:date=\"last-year\"", "calcext:date=\"this-year\"", "calcext:date=\"next-year\""]);
}

#[test]
fn faces_are_still_faces() {
    let body = "<table:table table:name=\"A\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row><calcext:conditional-formats><calcext:conditional-format calcext:target-range-address=\"A.A1:A.A9\"><calcext:icon-set calcext:icon-set-type=\"3ColorSmilies\"><calcext:formatting-entry calcext:value=\"0\" calcext:type=\"percent\"/><calcext:formatting-entry calcext:value=\"33\" calcext:type=\"percent\"/><calcext:formatting-entry calcext:value=\"66\" calcext:type=\"percent\"/></calcext:icon-set></calcext:conditional-format></calcext:conditional-formats></table:table>";
    let (x, o) = round(&ods("", body, "", ""));
    has(&part(&x, "xl/worksheets/sheet1.xml"), &["iconSet=\"3Symbols\"", "mc:Ignorable"]);
    has(&part(&o, "content.xml"), &["calcext:icon-set-type=\"3ColorSmilies\""]);
}

#[test]
fn settings_and_names_as_they_were() {
    let set = |a: &str| format!("<table:calculation-settings {a}/><table:table table:name=\"A\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table><table:named-expressions><table:named-range table:name=\"n\" table:base-cell-address=\"$A.$A$1\" table:cell-range-address=\"$A.$A$1:.$B$2\" table:range-usable-as=\"print-range filter\"/></table:named-expressions>");
    let own = "table:precision-as-shown=\"true\" table:search-criteria-must-apply-to-whole-cell=\"false\" table:use-regular-expressions=\"false\" table:use-wildcards=\"true\" table:null-year=\"1950\"";
    let c = part(&round(&ods("", &set(own), "", "")).1, "content.xml");
    let settings = c.split("<table:calculation-settings").nth(1).unwrap().split('>').next().unwrap();
    own.split(' ').for_each(|a| assert!(settings.contains(a), "{a}: {settings}"));
    // The case counts if nothing is said.
    assert!(!settings.contains("case-sensitive"), "{settings}");
    assert!(c.contains("table:range-usable-as=\"print-range filter\""), "{c}");
    // What is not one of them does not go through.
    let c = part(&round(&ods("", &set("table:null-year=\"19;x=1\" table:use-wildcards=\"quizá\""), "", "")).1, "content.xml");
    assert!(!c.contains("null-year") && !c.contains("quizá"), "{c}");
}

/// The rows that the filter of a table hides are shown when it is taken away, and a comment that is always seen goes on so.
#[test]
fn filtered_rows_of_a_table_and_comments_in_sight() {
    let row = |v: &str, how: &str, note: &str| format!("<table:table-row{how}><table:table-cell office:value-type=\"string\">{note}<text:p>{v}</text:p></table:table-cell></table:table-row>");
    let note = |seen: &str| format!("<office:annotation{seen}><dc:creator>Ana</dc:creator><text:p>nota</text:p></office:annotation>");
    let body = format!(
        "<table:table table:name=\"A\">{}{}{}{}{}</table:table><table:database-ranges><table:database-range table:name=\"datos\" table:target-range-address=\"A.A1:A.A3\" table:display-filter-buttons=\"true\"><table:filter><table:filter-condition table:field-number=\"0\" table:value=\"a\" table:operator=\"=\"/></table:filter></table:database-range></table:database-ranges>",
        row("t", "", &note(" office:display=\"true\"")),
        row("a", "", &note("")),
        row("b", " table:visibility=\"filter\"", ""),
        row("c", "", ""),
        row("d", " table:visibility=\"collapse\"", "")
    );
    let c = part(&round(&ods("", &body, "", "")).1, "content.xml");
    assert_eq!((c.matches("table:visibility=\"filter\"").count(), c.matches("table:visibility=\"collapse\"").count()), (1, 1), "{c}");
    assert_eq!((c.matches("<office:annotation office:display=\"true\">").count(), c.matches("<office:annotation>").count()), (1, 1), "{c}");
}

/// LibreOffice says for the whole workbook that zeros and grid lines are not seen.
#[test]
fn zeros_and_grid_lines_that_are_not_seen() {
    let item = |n: &str, v: bool| format!("<config:config-item config:name=\"{n}\" config:type=\"boolean\">{v}</config:config-item>");
    let settings = format!(
        "<config:config-item-set config:name=\"ooo:view-settings\"><config:config-item-map-indexed config:name=\"Views\"><config:config-item-map-entry><config:config-item-map-named config:name=\"Tables\"><config:config-item-map-entry config:name=\"A\">{}</config:config-item-map-entry></config:config-item-map-named><config:config-item config:name=\"ActiveTable\" config:type=\"string\">A</config:config-item>{}{}</config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set>",
        item("ShowGrid", true),
        item("ShowGrid", false),
        item("ShowZeroValues", false)
    );
    let body = "<table:table table:name=\"A\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"0\"/></table:table-row></table:table>";
    let (x, o) = round(&ods("", body, "", &settings));
    has(&part(&x, "xl/worksheets/sheet1.xml"), &["showGridLines=\"0\"", "showZeros=\"0\""]);
    let s = part(&o, "settings.xml");
    let book = s.split("</config:config-item-map-named>").nth(1).unwrap();
    assert!(book.contains(&item("ShowZeroValues", false)) && !book.contains("HasColumnRowHeaders"), "{s}");
    assert!(s.split("</config:config-item-map-named>").next().unwrap().contains(&(item("ShowGrid", false) + &item("ShowZeroValues", false))), "{s}");
}

#[test]
fn a_chart_keeps_what_only_libreoffice_has() {
    let object = crate::chart::sample_object().replacen("<chart:plot-area ", "<chart:plot-area chart:distance=\"4.2cm\" ", 1);
    let body = "<table:table table:name=\"A\"><table:shapes><draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"6cm\"><draw:object xlink:href=\"./Object 1\"/></draw:frame></table:shapes><table:table-row><table:table-cell/></table:table-row></table:table>";
    let mut q = Package::from_bytes(ods("", body, "", "")).unwrap();
    q.set("Object 1/content.xml", object.clone().into_bytes());
    q.set("Object 1/styles.xml", crate::chart::SAMPLE_STYLES.into());
    let (_, o) = round(&q.write().unwrap());
    assert_eq!((part(&o, "Chart 1/content.xml"), part(&o, "Chart 1/styles.xml")), (object, crate::chart::SAMPLE_STYLES.to_string()));
    has(&part(&o, "META-INF/manifest.xml"), &["Chart 1/styles.xml"]);
}

/// A chart that is not read, for what it is or for what it takes, is in the file when it is saved.
#[test]
fn a_chart_that_is_not_read_is_saved_as_it_was() {
    let good = crate::chart::sample_object();
    let frame = |n: usize| format!("<draw:frame svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"6cm\"><draw:object xlink:href=\"./Object {n}\"/></draw:frame>");
    let body = format!("<table:table table:name=\"A\"><table:shapes>{}{}{}</table:shapes><table:table-row><table:table-cell/></table:table-row></table:table>", frame(1), frame(2), frame(3));
    let mut q = Package::from_bytes(ods("", &body, "", "")).unwrap();
    let class = &good[good.find(" chart:class=\"").unwrap()..];
    let class = &class[..class[14..].find('"').unwrap() + 15];
    let odd = good.replacen(class, " chart:class=\"chart:other\"", 1);
    // Longer than what is read of one.
    let long = good.replacen("<chart:plot-area ", &format!("<!--{}--><chart:plot-area ", " ".repeat(17 << 20)), 1);
    for (n, x) in [(1, &odd), (2, &good), (3, &long)] {
        q.set(&format!("Object {n}/content.xml"), x.clone().into_bytes());
    }
    let x = to_xlsx(&q.write().unwrap()).unwrap();
    assert!(["Hay demasiados gráficos: faltan algunos.", "Algún gráfico es de un tipo que no se puede mostrar."].iter().all(|w| x.warnings.iter().any(|v| v == w)), "{:?}", x.warnings);
    let mut o = x.bytes;
    // Not only the first time.
    for _ in 0..2 {
        let b = from_xlsx(&o).unwrap().bytes;
        assert!(part(&b, "Embedded 1/content.xml") == odd && part(&b, "Embedded 2/content.xml") == long);
        has(&part(&b, "META-INF/manifest.xml"), &["\"Embedded 1/\"", "application/vnd.oasis.opendocument.chart"]);
        has(&part(&b, "Chart 1/content.xml"), &["chart:series"]);
        o = to_xlsx(&b).unwrap().bytes;
    }
}
/// A thousand small charts are not many.
#[test]
fn all_the_charts_of_a_book_are_there() {
    const N: usize = 1_200;
    let frames: String = (0..N).map(|n| format!("<draw:frame svg:x=\"{n}cm\" svg:y=\"1cm\" svg:width=\"8cm\" svg:height=\"6cm\"><draw:object xlink:href=\"./Object {n}\"/></draw:frame>")).collect();
    let mut q = Package::from_bytes(ods("", &format!("<table:table table:name=\"A\"><table:shapes>{frames}</table:shapes><table:table-row><table:table-cell/></table:table-row></table:table>"), "", "")).unwrap();
    let object = crate::chart::sample_object();
    (0..N).for_each(|n| q.set(&format!("Object {n}/content.xml"), object.clone().into_bytes()));
    let (b, t) = (q.write().unwrap(), testdir::CpuTimer::start());
    let x = to_xlsx(&b).unwrap();
    assert!(x.warnings.is_empty(), "{:?}", x.warnings);
    let o = from_xlsx(&x.bytes).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
    let count = |b: &[u8], of: fn(&str) -> bool| Package::from_bytes(b.to_vec()).unwrap().names().filter(|n| of(n)).count();
    assert_eq!(count(&x.bytes, |n| n.starts_with("xl/charts/chart")), N);
    assert_eq!(count(&o.bytes, |n| n.starts_with("chart ") && n.ends_with("/content.xml")), N);
}

/// LibreOffice goes on counting pages while the page style is the same, and begins again with another one.
#[test]
fn pages_are_numbered_as_there() {
    let first = |x: &[u8], n: usize| {
        let s = part(x, &format!("xl/worksheets/sheet{n}.xml"));
        s.split_once(" firstPageNumber=\"").map(|(_, r)| r.split('"').next().unwrap().to_string())
    };
    // From an ODS: with another style it begins at one, at the number that is said or not at all.
    for (said, one, two) in [("", None, Some("1")), ("style:first-page-number=\"5\"", Some("5"), Some("5")), ("style:first-page-number=\"continue\"", None, None)] {
        let (x, o) = round(&pages("", said, ""));
        assert_eq!((first(&x, 1).as_deref(), first(&x, 2).as_deref()), (one, two), "{said}");
        let again = to_xlsx(&o).unwrap().bytes;
        assert_eq!((first(&again, 1).as_deref(), first(&again, 2).as_deref()), (one, two), "{said}");
    }
    // With the same style it goes on, whatever it says, and it is still a single style.
    let mut q = Package::from_bytes(pages("", "style:first-page-number=\"5\"", "")).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    q.set("content.xml", c.replace("P_20_B", "P_20_A").into_bytes());
    let (x, o) = round(&q.write().unwrap());
    assert_eq!((first(&x, 1).as_deref(), first(&x, 2)), (Some("5"), None));
    assert_eq!(part(&o, "styles.xml").matches("<style:master-page ").count(), 1);
    // From Excel, whose sheets go on by themselves: with other margins, with the same ones and beginning again.
    let mut q = Package::from_bytes(x).unwrap();
    let s = String::from_utf8(q.part("xl/worksheets/sheet2.xml").unwrap()).unwrap();
    let mut with = |s: String| {
        q.set("xl/worksheets/sheet2.xml", s.into_bytes());
        from_xlsx(&q.write().unwrap()).unwrap().bytes
    };
    let o = with(s.replace("<pageMargins left=\"", "<pageMargins left=\"1"));
    has(&part(&o, "styles.xml"), &["style:first-page-number=\"5\"", "style:first-page-number=\"continue\""]);
    assert_eq!(first(&to_xlsx(&o).unwrap().bytes, 2), None);
    let o = with(s.replace("<pageSetup", "<pageSetup firstPageNumber=\"5\" useFirstPageNumber=\"1\""));
    assert_eq!(part(&o, "styles.xml").matches("<style:master-page ").count(), 2);
    assert_eq!(first(&to_xlsx(&o).unwrap().bytes, 2).as_deref(), Some("5"));
}

/// A note keeps the place and the size that somebody gave it, and goes with its cell when rows are inserted.
#[test]
fn notes_are_where_they_were_left() {
    let rows = |note: &str| format!("<table:table table:name=\"A\"><table:table-column table:number-columns-repeated=\"9\"/><table:table-row><table:table-cell office:value-type=\"string\"><text:p>t</text:p></table:table-cell></table:table-row><table:table-row table:number-rows-repeated=\"4\"><table:table-cell office:value-type=\"string\"><text:p>a</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell office:value-type=\"string\">{note}<text:p>v</text:p></table:table-cell></table:table-row></table:table>");
    let note = |at: &str| rows(&format!("<office:annotation{at}><text:p>nota</text:p></office:annotation>"));
    let at = " svg:width=\"6.313cm\" svg:height=\"3.127cm\" svg:x=\"9.871cm\" svg:y=\"1.239cm\"";
    let (x, o) = round(&ods("", &note(at), "", ""));
    let vml = part(&x, "xl/drawings/vmlDrawing1.vml");
    has(&vml, &["<x:Anchor>4, ", "<x:Row>5</x:Row>", "margin-top:35.1"]);
    has(&part(&o, "content.xml"), &[&format!("<office:annotation draw:style-name=\"note1\"{at}>"), "fo:min-height=\"2.927cm\""]);
    // And again, without moving a hair.
    has(&part(&round(&o).1, "content.xml"), &[&format!("<office:annotation draw:style-name=\"note1\"{at}>")]);
    // The place of always, and measures that are not of a note.
    for none in ["", " svg:width=\"6cm\" svg:height=\"3cm\"", " svg:width=\"6cm\" svg:height=\"-3cm\" svg:x=\"1cm\" svg:y=\"1cm\"", " svg:width=\"nancm\" svg:height=\"3cm\" svg:x=\"1e300cm\" svg:y=\"1cm\""] {
        let (x, o) = round(&ods("", &note(none), "", ""));
        assert!(!part(&x, "xl/drawings/vmlDrawing1.vml").contains("Anchor"));
        has(&part(&o, "content.xml"), &["<office:annotation>"]);
    }
    // Ten rows more above it: its anchor goes down with the cell, what the style says does not.
    let mut e = spreadsheet::edit::Editor::new(x.clone(), false).unwrap();
    let mut l = super::tests::workbook(&x);
    e.insert_formatted(&mut l, 0, spreadsheet::edit::Axis2::Rows, 1, 10).unwrap();
    let c = part(&crate::sheets::from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes, "content.xml");
    let a = c.split("<office:annotation ").nth(1).unwrap().split('>').next().unwrap();
    let y: f64 = a.split("svg:y=\"").nth(1).unwrap().split("cm").next().unwrap().parse().unwrap();
    assert!((5.5..6.6).contains(&y), "{a}");
}

/// LibreOffice says the letters of a whole note in the style of its paragraphs; and when it was written has no
/// place in an XLSX.
#[test]
fn notes_keep_their_letters_and_their_date() {
    let auto = "<style:style style:name=\"P1\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"start\"/><style:text-properties fo:font-family=\"Cambria\" fo:font-size=\"9pt\" fo:font-weight=\"bold\"/></style:style><style:style style:name=\"P2\" style:family=\"paragraph\"><style:text-properties fo:font-family=\"&apos;Liberation Sans&apos;\" fo:font-size=\"10pt\" fo:font-weight=\"normal\"/></style:style><style:style style:name=\"T1\" style:family=\"text\"><style:text-properties fo:font-weight=\"normal\"/></style:style>";
    let note = |k: usize, inside: &str| format!("<table:table-row><table:table-cell><office:annotation draw:text-style-name=\"P{k}\"><dc:creator>Ana</dc:creator>{inside}</office:annotation></table:table-cell></table:table-row>");
    let rows = note(1, "<dc:date>2025-03-04T00:00:00</dc:date><text:p>all bold</text:p><text:p>two</text:p>") + &note(1, "<meta:date-string>4 de marzo &amp;c</meta:date-string><text:p>half <text:span text:style-name=\"T1\">not</text:span></text:p>") + &note(2, "<text:p>usual</text:p>");
    let (x, o) = round(&ods(auto, &format!("<table:table table:name=\"A\">{rows}</table:table>"), "", ""));
    let c = part(&x, "xl/comments1.xml");
    has(&c, &[" ro:date=\"2025-03-04T00:00:00\"", "mc:Ignorable=\"ro\"", "<b/>", "<rFont val=\"Cambria\"/>", "<sz val=\"9\"/>", "<comment ref=\"A3\" authorId=\"0\"><text><t xml:space=\"preserve\">usual</t></text></comment>"]);
    assert_eq!(c.matches("<b/>").count(), 2, "{c}");
    for o in [o.clone(), round(&o).1] {
        let c = part(&o, "content.xml");
        has(&c, &["<dc:date>2025-03-04T00:00:00</dc:date>", "<meta:date-string>4 de marzo &amp;c</meta:date-string>", "<office:annotation><dc:creator>Ana</dc:creator><text:p>usual</text:p>", "fo:font-weight=\"bold\"", "fo:font-size=\"9pt\""]);
        let first = &c[c.find("<text:p>").unwrap()..c.find("</office:annotation>").unwrap()];
        assert_eq!((first.matches("<text:p>").count(), first.matches("<text:span").count()), (2, 2), "{first}");
    }
    // What is written now was not then.
    let mut e = spreadsheet::edit::Editor::new(x.clone(), false).unwrap();
    let mut l = super::tests::workbook(&x);
    e.set_comment(&mut l, 0, (0, 0), Some("Ana:\nall bold\ntwo more".into())).unwrap();
    let c = part(&e.bytes(&l).unwrap(), "xl/comments1.xml");
    assert_eq!((c.matches("ro:date").count(), c.matches("<b/>").count()), (1, 2), "{c}");
}

/// A turned picture over hidden columns, or rows, is as large as it was: in ODS its end is not in a cell.
#[test]
fn a_turned_picture_over_hidden_columns() {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
    let point = |tag: &str, col: u32, row: u32| format!("<xdr:{tag}><xdr:col>{col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:{tag}>");
    let png = render::image_write::fast_png(&[200; 6 * 4 * 4], 6, 4).unwrap();
    let sized = |turn: i32, what: &str, columns: bool, rows: bool| {
        let shape = if what == "pic" {
            "<xdr:nvPicPr><xdr:cNvPr id=\"2\" name=\"P\"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"i\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>"
        } else {
            "<xdr:nvSpPr><xdr:cNvPr id=\"2\" name=\"P\"/><xdr:cNvSpPr/></xdr:nvSpPr>"
        };
        let drawing = format!(
            "<xdr:wsDr xmlns:xdr=\"{D}/spreadsheetDrawing\" xmlns:a=\"{D}/main\" xmlns:r=\"{R}\"><xdr:twoCellAnchor>{}{}<xdr:{what}>{shape}<xdr:spPr><a:xfrm rot=\"{}\"><a:off x=\"609600\" y=\"381000\"/><a:ext cx=\"914400\" cy=\"609600\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:{what}><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>",
            point("from", 1, 2), point("to", 3, 6), turn * 60_000
        );
        let hidden = |on: bool| if on { " hidden=\"1\"" } else { "" };
        let data: String = (1..12).map(|r| format!("<row r=\"{r}\"{}><c r=\"A{r}\"><v>1</v></c></row>", hidden(rows && (2..9).contains(&r)))).collect();
        let mut q = Package::new(&[
            ("_rels/.rels", &format!("<Relationships><Relationship Id=\"r\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
            ("xl/workbook.xml", &format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets><sheet name=\"H\" sheetId=\"1\" r:id=\"r\"/></sheets></workbook>")),
            ("xl/_rels/workbook.xml.rels", &format!("<Relationships><Relationship Id=\"r\" Type=\"{R}/worksheet\" Target=\"worksheets/s.xml\"/></Relationships>")),
            ("xl/worksheets/s.xml", &format!("<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\"><sheetFormatPr defaultRowHeight=\"15\"/><cols><col min=\"2\" max=\"4\" width=\"10\"{} customWidth=\"1\"/></cols><sheetData>{data}</sheetData><drawing r:id=\"d\"/></worksheet>", hidden(columns))),
            ("xl/worksheets/_rels/s.xml.rels", &format!("<Relationships><Relationship Id=\"d\" Type=\"{R}/drawing\" Target=\"../drawings/d.xml\"/></Relationships>")),
            ("xl/drawings/d.xml", &drawing),
            ("xl/drawings/_rels/d.xml.rels", &format!("<Relationships><Relationship Id=\"i\" Type=\"{R}/image\" Target=\"../media/i.png\"/></Relationships>")),
        ]);
        q.set("xl/media/i.png", png.clone());
        let c = part(&from_xlsx(&q.write().unwrap()).unwrap().bytes, "content.xml");
        let tag = c.split(if what == "pic" { "<draw:frame " } else { "<draw:custom-shape " }).nth(1).unwrap().split('>').next().unwrap().to_string();
        let of = |k: &str| tag.split(&format!("svg:{k}=\"")).nth(1).unwrap().split("cm").next().unwrap().parse::<f64>().unwrap();
        (of("width"), of("height"))
    };
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
    // 2.54 x 1.69 cm of its own; what is seen is what its cells say.
    let tall = 15. * 4. * 2.54 / 72.;
    for what in ["pic", "sp"] {
        for turn in [30, -45] {
            let s = sized(turn, what, true, false);
            assert!(near(s, (2.54, tall)), "{what} {turn}: {s:?}");
        }
        // On its side, its cells are those of a quarter of a turn: the columns are its height.
        let s = sized(90, what, true, false);
        assert!(near(s, (tall, 609_600. / 360_000.)), "{what}: {s:?}");
        let s = sized(30, what, true, true);
        assert!(near(s, (2.54, 609_600. / 360_000.)), "{what}: {s:?}");
        // With its cells seen, and without turning it, as always.
        let s = sized(30, what, false, false);
        assert!(s.0 > 2.6 && (s.1 - tall).abs() < 0.01, "{what}: {s:?}");
        let s = sized(0, what, true, false);
        assert!(s.0 < 0.05 && (s.1 - tall).abs() < 0.01, "{what}: {s:?}");
    }
}

/// Something that begins inside a hidden row or column has nothing to go down there: in ODS it was that
/// much lower, and on coming back it began in another row.
#[test]
fn what_begins_in_a_hidden_row_stays() {
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";
    let point = |tag: &str, col: u32, row: u32| format!("<xdr:{tag}><xdr:col>{col}</xdr:col><xdr:colOff>90000</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>72000</xdr:rowOff></xdr:{tag}>");
    let shape = |id: u32| format!("<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"S\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"9\" cy=\"9\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData/>");
    // Rows 3 and 4 and column C are hidden.
    let one = |p: String, id: u32| format!("<xdr:oneCellAnchor>{p}<xdr:ext cx=\"1270000\" cy=\"635000\"/>{}</xdr:oneCellAnchor>", shape(id));
    let drawing = format!(
        "<xdr:wsDr xmlns:xdr=\"{D}/spreadsheetDrawing\" xmlns:a=\"{D}/main\">{}{}{}<xdr:twoCellAnchor>{}{}{}</xdr:twoCellAnchor></xdr:wsDr>",
        one(point("from", 1, 2), 2), one(point("from", 1, 3), 3), one(point("from", 2, 5), 4), point("from", 1, 2), point("to", 4, 9), shape(5)
    );
    let rows: String = (1..12).map(|r| format!("<row r=\"{r}\"{}><c r=\"A{r}\"><v>1</v></c></row>", if r == 3 || r == 4 { " hidden=\"1\"" } else { "" })).collect();
    let mut q = Package::new(&[
        ("_rels/.rels", &format!("<Relationships><Relationship Id=\"r\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", &format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets><sheet name=\"H\" sheetId=\"1\" r:id=\"r\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", &format!("<Relationships><Relationship Id=\"r\" Type=\"{R}/worksheet\" Target=\"worksheets/s.xml\"/></Relationships>")),
        ("xl/worksheets/s.xml", &format!("<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\"><sheetFormatPr defaultRowHeight=\"15\"/><cols><col min=\"3\" max=\"3\" width=\"10\" hidden=\"1\" customWidth=\"1\"/></cols><sheetData>{rows}</sheetData><drawing r:id=\"d\"/></worksheet>")),
        ("xl/worksheets/_rels/s.xml.rels", &format!("<Relationships><Relationship Id=\"d\" Type=\"{R}/drawing\" Target=\"../drawings/d.xml\"/></Relationships>")),
        ("xl/drawings/d.xml", &drawing),
    ]);
    let x = q.write().unwrap();
    let places = |b: &[u8]| {
        let w = super::tests::workbook(b);
        let h = &w.sheets[0];
        h.objects.iter().map(|o| spreadsheet::objects::bbox(h, &o.anchor).map(|v| (v * 10.).round() / 10.)).collect::<Vec<_>>()
    };
    let back = to_xlsx(&from_xlsx(&x).unwrap().bytes).unwrap().bytes;
    assert_eq!(places(&x), places(&back));
    // When they are shown again, each one is where it was.
    let inside = |b: &[u8]| super::tests::workbook(b).sheets[0].objects.iter().map(|o| match o.anchor {
        spreadsheet::Anchor::OneCell(p, ..) | spreadsheet::Anchor::TwoCell(p, _) => (p.row, p.col, p.dx.round(), p.dy.round()),
        _ => (0, 0, 0., 0.),
    }).collect::<Vec<_>>();
    assert_eq!(inside(&x), inside(&back));
    assert_eq!(inside(&x)[1], (3, 1, 9., 8.));
}

/// One margin for the four sides, but for the one that has its own.
#[test]
fn a_margin_for_all_the_sides() {
    let x = to_xlsx(&pages("", "fo:margin=\"1in\" fo:margin-right=\"0.5in\"", "")).unwrap().bytes;
    has(&part(&x, "xl/worksheets/sheet1.xml"), &["left=\"1\"", "right=\"0.5\""]);
}
