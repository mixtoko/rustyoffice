//! What only LibreOffice says of a cell is there again in the ODS, unless it was changed (`cell_kept`).
use super::tests::ods;
use super::{from_xlsx, to_xlsx};
use ooxml::Package;
use spreadsheet::{edit::Editor, BorderSide, Range, Restyle, Workbook};

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
/// One cell with a style that has those properties.
fn one(cell: &str, letters: &str, styles: &str, parent: &str) -> Vec<u8> {
    let auto = format!("<style:style style:name=\"t\" style:family=\"table-cell\" style:parent-style-name=\"{parent}\"><style:table-cell-properties {cell}/><style:text-properties {letters}/></style:style>");
    ods(&auto, "<table:table table:name=\"A\"><table:table-row><table:table-cell table:style-name=\"t\" office:value-type=\"string\"><text:p>a</text:p></table:table-cell></table:table-row></table:table>", styles, "")
}
/// The element of the style of the first cell of an ODS.
fn style(ods: &[u8]) -> String {
    let x = part(ods, "content.xml");
    let Some(n) = x.split("<table:table-cell").nth(1).and_then(|c| c.split('>').next()?.split("table:style-name=\"").nth(1)?.split('"').next()) else { return String::new() };
    let i = x.find(&format!("<style:style style:name=\"{n}\"")).unwrap();
    x[i..].split("</style:style>").next().unwrap().to_string()
}
fn round(b: &[u8]) -> String {
    let x = to_xlsx(b).unwrap().bytes;
    testdir::package::check("the XLSX", &x);
    let o = from_xlsx(&x).unwrap().bytes;
    testdir::package::check("the ODS", &o);
    style(&o)
}
/// The XLSX of `b` once a cell has been changed.
fn changed(b: &[u8], r: Restyle) -> String {
    let mut q = Package::from_bytes(to_xlsx(b).unwrap().bytes).unwrap();
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.style(&mut l, 0, Range { f0: 0, c0: 0, f1: 0, c1: 0 }, &|_, _| vec![r.clone()]).unwrap();
    style(&from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes)
}

const CELL: [&str; 9] = [
    "fo:border-top=\"1.25pt double #800000\" style:border-line-width-top=\"0.009cm 0.026cm 0.009cm\"",
    "fo:border-left=\"3.7pt solid #000080\"",
    "style:diagonal-tl-br=\"0.4pt solid #008000\"",
    "style:shadow=\"#808080 0.18cm 0.18cm\"",
    "style:rotation-angle=\"200\"",
    "style:cell-protect=\"formula-hidden\"",
    "style:print-content=\"false\"",
    "fo:padding-top=\"0.3cm\"",
    "style:direction=\"ttb\" style:glyph-orientation-vertical=\"0\"",
];
const LETTERS: [&str; 6] = [
    "style:text-outline=\"true\"",
    "style:font-relief=\"embossed\"",
    "fo:text-shadow=\"1pt 1pt\"",
    "style:text-overline-style=\"wave\"",
    "fo:letter-spacing=\"0.1cm\"",
    "style:text-emphasize=\"dot above\"",
];

#[test]
fn cells_keep_what_excel_does_not_have() {
    for a in CELL {
        let o = round(&one(a, "", "", "Default"));
        assert!(a.split_inclusive("\" ").all(|a| o.contains(a.trim())), "{a}: {o}");
    }
    for a in LETTERS {
        let o = round(&one("", a, "", "Default"));
        assert!(o.contains(a), "{a}: {o}");
    }
}

/// What is changed is as it was changed, and the rest is as it was.
#[test]
fn a_change_of_the_cell_is_not_undone() {
    let b = one("fo:border-top=\"3.7pt solid #000080\" style:shadow=\"#808080 0.18cm 0.18cm\"", LETTERS[0], "", "Default");
    let o = changed(&b, Restyle::Border(BorderSide::Up, None));
    assert!(!o.contains("3.7pt") && o.contains("style:shadow=\"#808080 0.18cm 0.18cm\"") && o.contains(LETTERS[0]), "{o}");
    let o = changed(&b, Restyle::Bold(true));
    assert!(o.contains("3.7pt solid") && o.contains(LETTERS[0]) && o.contains("fo:font-weight=\"bold\""), "{o}");
    let b = one("style:rotation-angle=\"200\"", "", "", "Default");
    let o = changed(&b, Restyle::Rotation(45));
    assert!(o.contains("style:rotation-angle=\"45\""), "{o}");
}

/// A piece of the text with letters that only LibreOffice has.
#[test]
fn a_piece_of_text_keeps_its_letters() {
    for a in LETTERS {
        let auto = format!("<style:style style:name=\"T1\" style:family=\"text\"><style:text-properties {a}/></style:style>");
        let b = ods(&auto, "<table:table table:name=\"A\"><table:table-row><table:table-cell office:value-type=\"string\"><text:p>uno <text:span text:style-name=\"T1\">dos</text:span> tres</text:p></table:table-cell></table:table-row></table:table>", "", "");
        let x = to_xlsx(&b).unwrap().bytes;
        testdir::package::check("the XLSX", &x);
        let o = part(&from_xlsx(&x).unwrap().bytes, "content.xml");
        assert!(o.contains(a) && o.contains(">dos</text:span>"), "{a}: {o}");
    }
}

const NAMED: &str = "<style:style style:name=\"Base\" style:family=\"table-cell\" style:parent-style-name=\"Default\"><style:table-cell-properties fo:background-color=\"#ffff00\"/></style:style>\
    <style:style style:name=\"Titulo\" style:display-name=\"Título\" style:family=\"table-cell\" style:parent-style-name=\"Base\"><style:table-cell-properties style:shadow=\"#808080 0.18cm 0.18cm\"/><style:text-properties fo:font-weight=\"bold\"/></style:style>";

/// A cell says what it does not have of its named style, and nothing of what it has from it.
#[test]
fn a_cell_undoes_what_its_style_has() {
    let o = round(&one("fo:background-color=\"transparent\" style:shadow=\"none\"", "fo:font-weight=\"normal\" fo:font-style=\"italic\"", NAMED, "Titulo"));
    for a in ["fo:background-color=\"transparent\"", "style:shadow=\"none\"", "fo:font-weight=\"normal\"", "fo:font-style=\"italic\""] {
        assert!(o.contains(a), "{a}: {o}");
    }
    let o = round(&one("", "fo:font-style=\"italic\"", NAMED, "Titulo"));
    assert!(o.contains("fo:font-style=\"italic\"") && ["background", "shadow", "font-weight"].iter().all(|a| !o.contains(a)), "{o}");
}

/// The named styles are based on the ones they were.
#[test]
fn a_named_style_is_based_on_another() {
    let b = one("", "", NAMED, "Titulo");
    let s = part(&from_xlsx(&to_xlsx(&b).unwrap().bytes).unwrap().bytes, "styles.xml");
    let name = |d: &str| s.split("<style:style ").find(|x| x.contains(&format!("style:display-name=\"{d}\""))).unwrap_or_else(|| panic!("{d}: {s}")).to_string();
    let base = name("Base");
    let own = base.split("style:name=\"").nth(1).unwrap().split('"').next().unwrap();
    assert!(name("Título").contains(&format!("style:parent-style-name=\"{own}\"")), "{s}");
    assert!(base.contains("style:parent-style-name=\"Default\""), "{s}");
}

/// A rule goes on with the style it had, unless its format is another now.
#[test]
fn a_rule_keeps_its_named_style() {
    let body = "<table:table table:name=\"A\"><table:table-row><table:table-cell office:value-type=\"float\" office:value=\"1\"/></table:table-row>\
        <calcext:conditional-formats><calcext:conditional-format calcext:target-range-address=\"A.A1:A.A3\"><calcext:condition calcext:apply-style-name=\"Titulo\" calcext:value=\"=1\" calcext:base-cell-address=\"A.A1\"/></calcext:conditional-format></calcext:conditional-formats></table:table>";
    let x = to_xlsx(&ods("", body, NAMED, "")).unwrap().bytes;
    testdir::package::check("the XLSX", &x);
    let rule = |b: &[u8]| part(b, "content.xml").split("calcext:apply-style-name=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
    let o = from_xlsx(&x).unwrap().bytes;
    assert!(part(&o, "styles.xml").contains(&format!("style:name=\"{}\" style:display-name=\"Título\"", rule(&o))), "{}", rule(&o));
    let mut q = Package::from_bytes(x).unwrap();
    let s = String::from_utf8(q.part("xl/styles.xml").unwrap().to_vec()).unwrap();
    let i = s.find("<dxf ").unwrap();
    q.set("xl/styles.xml", format!("{}{}", &s[..i], s[i..].replacen("<b/>", "<i/>", 1).replacen("<b val=\"1\"/>", "<i/>", 1)).into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap().bytes;
    assert!(rule(&o).starts_with(super::cell_kept::OF_RULES), "{} {s}", rule(&o));
}

/// Two styles that say each other is the one they are based on.
#[test]
fn styles_that_go_round_have_an_end() {
    let mut q = Package::from_bytes(to_xlsx(&one("", "", NAMED, "Titulo")).unwrap().bytes).unwrap();
    let s = String::from_utf8(q.part("xl/styles.xml").unwrap().to_vec()).unwrap();
    q.set("xl/styles.xml", s.replace("<cellStyle name=\"Base\"", "<cellStyle ro:parent=\"Título\" name=\"Base\"").into_bytes());
    let s = part(&from_xlsx(&q.write().unwrap()).unwrap().bytes, "styles.xml");
    let named: Vec<&str> = s.split("<style:style ").filter(|x| x.contains("style:display-name=\"Base\"") || x.contains("style:display-name=\"Título\"")).collect();
    assert!(named.len() == 2 && named.iter().all(|x| x.contains("style:parent-style-name=\"Default\"")), "{s}");
}

/// A cell without a format of numbers in a style that has one.
#[test]
fn a_cell_undoes_the_numbers_of_its_style() {
    let styles = "<number:percentage-style style:name=\"N2\"><number:number number:decimal-places=\"2\" number:min-decimal-places=\"2\" number:min-integer-digits=\"1\"/><number:text>%</number:text></number:percentage-style>\
        <style:style style:name=\"Tanto\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"N2\"/>";
    let mut q = Package::from_bytes(to_xlsx(&one("", "fo:font-style=\"italic\"", styles, "Tanto")).unwrap().bytes).unwrap();
    let s = String::from_utf8(q.part("xl/styles.xml").unwrap().to_vec()).unwrap();
    let (a, b) = s.split_at(s.find("<cellXfs").unwrap());
    let i = b.rfind("numFmtId=\"").unwrap() + 10;
    let end = i + b[i..].find('"').unwrap();
    assert_ne!(&b[i..end], "0", "{s}");
    q.set("xl/styles.xml", format!("{a}{}0{}", &b[..i], &b[end..]).into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap().bytes;
    let own = style(&o);
    let n = own.split("style:data-style-name=\"").nth(1).unwrap_or_else(|| panic!("{own}")).split('"').next().unwrap();
    let x = part(&o, "content.xml");
    assert!(x.contains(&format!("<number:number-style style:name=\"{n}\"")), "{own} {x}");
}

/// The numbers of a cell go on in their language, and what is changed is as it was changed.
#[test]
fn numbers_keep_their_language() {
    let auto = |own: &str| format!("<number:date-style style:name=\"N1\" number:language=\"pl\" number:country=\"PL\"><number:quarter/><number:text> </number:text><number:year number:style=\"long\"/></number:date-style><number:number-style style:name=\"N2\" number:language=\"en\" number:country=\"US\"><number:number number:decimal-places=\"3\" number:min-decimal-places=\"3\" number:min-integer-digits=\"1\"/></number:number-style><style:style style:name=\"t\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"{own}\"/>");
    let body = "<table:table table:name=\"A\"><table:table-row><table:table-cell table:style-name=\"t\" office:value-type=\"float\" office:value=\"45000.5\"/></table:table-row></table:table>";
    let data = |o: &[u8]| {
        let own = style(o);
        let n = own.split("style:data-style-name=\"").nth(1).unwrap_or_else(|| panic!("{own}")).split('"').next().unwrap().to_string();
        let x = part(o, "content.xml");
        x[x.find(&format!("-style style:name=\"{n}\"")).unwrap()..].split("-style>").next().unwrap().to_string()
    };
    for (n, all) in [("N1", ["number:language=\"pl\"", "<number:quarter"]), ("N2", ["number:language=\"en\"", "number:country=\"US\""])] {
        let b = ods(&auto(n), body, "", "");
        let x = to_xlsx(&b).unwrap().bytes;
        testdir::package::check("the XLSX", &x);
        let o = data(&from_xlsx(&x).unwrap().bytes);
        assert!(all.iter().all(|a| o.contains(a)), "{o}");
        // One with the same code asked for here is that of here.
        let mut q = Package::from_bytes(x).unwrap();
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let r = Range { f0: 0, c0: 0, f1: 0, c1: 0 };
        e.style(&mut l, 0, r, &|_, _| vec![Restyle::Format("0.0".into())]).unwrap();
        e.style(&mut l, 0, r, &|_, _| vec![Restyle::Format("0.000".into())]).unwrap();
        let o = data(&from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes);
        assert!(!o.contains("number:language"), "{o}");
    }
}

/// LibreOffice writes any number in a cell of true or false as one of them.
#[test]
fn a_number_seen_as_true_is_still_that_number() {
    let auto = "<number:boolean-style style:name=\"N9\"><number:boolean/></number:boolean-style><style:style style:name=\"t\" style:family=\"table-cell\" style:parent-style-name=\"Default\" style:data-style-name=\"N9\"/>";
    let cell = |v: &str| format!("<table:table-cell table:style-name=\"t\" office:value-type=\"boolean\" office:boolean-value=\"{v}\"/>");
    let x = to_xlsx(&ods(auto, &format!("<table:table table:name=\"A\"><table:table-row>{}{}</table:table-row></table:table>", cell("45.5"), cell("true")), "", "")).unwrap().bytes;
    let s = part(&x, "xl/worksheets/sheet1.xml");
    assert!(s.contains("<v>45.5</v>") && s.contains("t=\"b\"><v>1</v>"), "{s}");
    let c = part(&from_xlsx(&x).unwrap().bytes, "content.xml");
    assert!(c.contains("office:value=\"45.5\"") && c.contains("<number:boolean-style") && c.contains("office:boolean-value=\"true\""), "{c}");
}

/// The letters may be a part of the size of those of the parent.
#[test]
fn a_size_in_hundredths_of_the_parent() {
    let styles = "<style:style style:name=\"Tanto\" style:family=\"table-cell\" style:parent-style-name=\"Default\"><style:text-properties fo:font-size=\"12pt\"/></style:style>";
    let x = part(&to_xlsx(&one("", "fo:font-size=\"150%\"", styles, "Tanto")).unwrap().bytes, "xl/styles.xml");
    assert!(x.contains("<sz val=\"18\"/>"), "{x}");
}

/// A rule that takes the looks of a cell away, and the days of a rule, whose formula LibreOffice reads.
#[test]
fn rules_that_take_away() {
    let mut q = spreadsheet::blank::template("S");
    let t = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap();
    let off = "<font><b val=\"0\"/><i val=\"0\"/><strike val=\"0\"/><u val=\"none\"/></font>";
    let s = t(&mut q, "xl/styles.xml");
    let (a, b) = (s.find("<dxfs").unwrap_or(s.find("</cellStyles>").unwrap() + 13), s.find("</styleSheet>").unwrap());
    let b = s[a..b].find("<tableStyles").map_or(b, |i| a + i);
    q.set("xl/styles.xml", format!("{}<dxfs count=\"1\"><dxf>{off}</dxf></dxfs>{}", &s[..a], &s[b..]).into_bytes());
    let h = t(&mut q, "xl/worksheets/sheet1.xml");
    let i = h.find("<pageMargins").unwrap_or(h.find("</worksheet>").unwrap());
    let rules = "<conditionalFormatting sqref=\"B2:B9\"><cfRule type=\"timePeriod\" dxfId=\"0\" priority=\"1\" timePeriod=\"today\"><formula>FLOOR(B2,1)=TODAY()</formula></cfRule></conditionalFormatting>";
    q.set("xl/worksheets/sheet1.xml", format!("{}{rules}{}", &h[..i], &h[i..]).into_bytes());
    let o = from_xlsx(&q.write().unwrap()).unwrap().bytes;
    let mut q = Package::from_bytes(to_xlsx(&o).unwrap().bytes).unwrap();
    let (s, h) = (t(&mut q, "xl/styles.xml"), t(&mut q, "xl/worksheets/sheet1.xml"));
    let dxf = s.split("<dxf>").nth(1).unwrap_or_else(|| panic!("{s}")).split("</dxf>").next().unwrap();
    for x in ["<b val=\"0\"/>", "<i val=\"0\"/>", "<strike val=\"0\"/>", "<u val=\"none\"/>"] {
        assert!(dxf.contains(x), "{x}: {dxf}");
    }
    assert!(h.contains("timePeriod=\"today\"") && h.contains("<formula>FLOOR(B2,1)=TODAY()</formula>"), "{h}");
    let l = Workbook::from_package(&mut Package::from_bytes(q.write().unwrap()).unwrap(), &mut |_| {}).unwrap();
    let d = &l.styles.dxf[0];
    assert_eq!((d.bold, d.italic, d.underline, d.strike), (Some(false), Some(false), Some(false), Some(false)));
}
