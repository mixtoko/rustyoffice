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
