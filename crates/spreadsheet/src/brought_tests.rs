//! Tables of pages and XML files: what is found, what is written, and files made to do harm.
use crate::brought::{choices, extract, Brought, Which};
use crate::edit::Editor;
use crate::{Range, Workbook};

const PAGE: &str = r#"<!DOCTYPE html><html><head><meta charset="utf-8"><style>td{color:red}</style><script>var a = "<table><tr><td>no</td></tr></table>";</script></head><body>
<table><tr><td>Menu</td></tr></table><!-- <table><tr><td>no</td></tr></table> -->
<table id="prices"><caption>Precios <b>de hoy</b></caption>
<tr><th>Código</th><th>Fecha</th><th>Precio</th><th>Nota</th></tr>
<tr><td>00123</td><td>05/03/2026</td><td>1.234,50</td><td>=1+1</td></tr>
<tr><td>00124</td><td>06/03/2026</td><td>7,25</td><td>a<br>b</td></tr></table>
<table><tr><td><table><tr><td>dentro</td><td>2</td></tr></table></td></tr></table></body></html>"#;
const XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!-- sales --><shop xmlns:x="urn:x" x:made="2026">
 <name>Tienda</name>
 <day date="2026-03-05"><sale id="007"><item>Té &amp; café</item><price cur="EUR">1.5</price><paid>true</paid></sale>
  <sale id="008"><item>Pan</item><price cur="EUR">12.25</price><paid>false</paid><tag>a</tag><tag>b</tag></sale></day>
 <day date="2026-03-06"><sale id="009"><item><![CDATA[<b>]]></item><at>2026-03-06T10:30:00</at></sale></day>
</shop>"#;

fn new() -> (Workbook, Editor) {
    let mut q = crate::blank::template("Hoja1");
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}
fn see(l: &Workbook, i: usize, r: &str) -> Vec<Vec<String>> {
    let r = Range::read(r).unwrap();
    (r.f0..=r.f1).map(|f| (r.c0..=r.c1).map(|c| l.visible(&l.sheets[i], f, c)).collect()).collect()
}
fn is_number(l: &Workbook, f: u32, c: u32) -> bool {
    l.sheets[0].cell(f, c).is_some_and(|x| x.kind == crate::Kind::Num)
}
fn again(l: &Workbook, e: &mut Editor) -> (Workbook, Editor, Vec<u8>) {
    let b = e.bytes(l).unwrap();
    let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap(), b)
}
fn text(b: &Brought) -> Vec<Vec<&str>> {
    b.rows.iter().map(|r| r.iter().map(|x| x.as_ref().map_or("", |x| x.text.as_str())).collect()).collect()
}

#[test]
fn the_tables_of_a_page() {
    let c = choices(PAGE.as_bytes()).unwrap();
    let said: Vec<_> = c.list.iter().map(|c| (c.which.clone(), c.name.as_str(), c.rows, c.columns)).collect();
    assert_eq!(said, [(Which::Table(1), "", 1, 1), (Which::Id("prices".into()), "Precios de hoy", 3, 4), (Which::Table(3), "", 1, 1), (Which::Table(4), "", 1, 2)]);
    assert_eq!((c.best, c.cut), (1, false));
    assert_eq!(c.list[1].sample[2], ["00124", "06/03/2026", "7,25", "a b"]);
    assert_eq!(text(&extract(PAGE.as_bytes(), &Which::Table(4)).unwrap()), [["dentro", "2"]]);
    assert!(extract(PAGE.as_bytes(), &Which::Table(9)).is_err() && extract(PAGE.as_bytes(), &Which::Id("x".into())).is_err());
    // The same `id` twice says nothing.
    let two = "<table id=a><tr><td>1</td></tr></table><table id=a></table><table id=a><tr><td>2</td></tr></table>";
    let c = choices(two.as_bytes()).unwrap();
    assert_eq!(c.list.iter().map(|c| c.which.clone()).collect::<Vec<_>>(), [Which::Table(1), Which::Table(3)]);
    assert!(choices(b"<html><body><p>nada</p></body></html>").is_err() && choices(b"").is_err());
    // Another encoding, as the page says it.
    let old = b"<html><head><meta charset=iso-8859-1></head><table><tr><td>a\xF1o</td></tr></table></html>";
    assert_eq!(choices(old).unwrap().list[0].sample[0][0], "año");
    assert!(choices(b"<html><head><meta charset=shift_jis></head><table><tr><td>a\xF1o</td></tr></table></html>").is_err());
}
#[test]
fn written_as_in_a_csv() {
    let (mut l, mut e) = new();
    let which = Which::Id("prices".into());
    let b = extract(PAGE.as_bytes(), &which).unwrap();
    let r = e.put_brought(&mut l, 0, (1, 1), &b, Some(("file:///d/p.html", &which))).unwrap();
    assert_eq!(r.a1(), "B2:E4");
    assert_eq!(see(&l, 0, "B3:E4"), [["00123", "05/03/2026", "1.234,50", "=1+1"], ["00124", "06/03/2026", "7,25", "a\nb"]]);
    assert!(is_number(&l, 2, 2) && is_number(&l, 2, 3) && !is_number(&l, 2, 1));
    assert!(l.sheets[0].formula(2, 4).is_none());
    e.undo(&mut l, false);
    assert!(l.sheets[0].cell(2, 1).is_none() && e.brought(&l).0.is_empty() && !e.can().0);
}
#[test]
fn the_rows_of_an_xml() {
    let c = choices(XML.as_bytes()).unwrap();
    assert_eq!(c.list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["/shop/day", "/shop/day/sale", "/shop/day/sale/tag"]);
    let sale = Which::Rows("/shop/day/sale".into());
    let b = extract(XML.as_bytes(), &sale).unwrap();
    assert_eq!(
        text(&b),
        [
            ["day/date", "id", "item", "price/cur", "price", "paid", "tag", "at"],
            ["2026-03-05", "007", "Té & café", "EUR", "1.5", "true", "", ""],
            ["2026-03-05", "008", "Pan", "EUR", "12.25", "false", "a; b", ""],
            ["2026-03-06", "009", "<b>", "", "", "", "", "2026-03-06T10:30:00"]
        ]
    );
    assert_eq!((c.list[1].rows, c.list[1].columns, c.list[1].sample.len()), (4, 8, 4));
    let (mut l, mut e) = new();
    e.put_brought(&mut l, 0, (0, 0), &b, None).unwrap();
    assert_eq!(see(&l, 0, "A2:F3"), [["05/03/2026", "007", "Té & café", "EUR", "1,5", "VERDADERO"], ["05/03/2026", "008", "Pan", "EUR", "12,25", "FALSO"]]);
    assert!(is_number(&l, 1, 4) && is_number(&l, 1, 0) && is_number(&l, 3, 7));
    // One record, and names that only an attribute tells apart.
    let one = choices(b"<a><b id='1'><id>2</id></b></a>").unwrap();
    assert_eq!(one.list[one.best].sample, [["@id", "id"], ["1", "2"]]);
    // The sales, and not the days with several of them in each cell.
    let c = choices(b"<s><d at='1'><v n='1'><p>1</p></v><v n='2'><p>2</p></v></d><d at='2'><v n='3'><p>3</p></v></d></s>").unwrap();
    assert_eq!(c.list[c.best].name, "/s/d/v");
    let feed = b"<rss><channel><title>x</title><item><title>a</title><link>l</link></item><item><title>b</title><link>m</link></item></channel></rss>";
    let c = choices(feed).unwrap();
    assert_eq!(c.list[c.best].name, "/rss/channel/item");
}
/// Nothing of a DTD is read, and what grows by itself or goes too deep is cut or refused.
#[test]
fn made_to_do_harm() {
    let laughs = r#"<?xml version="1.0"?><!DOCTYPE a [<!ENTITY x "ja"><!ENTITY y "&x;&x;&x;">]><a><b>&y;</b><b>&y;</b></a>"#;
    assert!(choices(laughs.as_bytes()).unwrap_err().contains("DOCTYPE"));
    let outside = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "file:///etc/passwd">]><a><b>&x;</b><b>&x;</b></a>"#;
    assert!(choices(outside.as_bytes()).is_err());
    // One that only names a DTD is read without it, and its entities are not known.
    let named = r#"<?xml version="1.0"?><!DOCTYPE a SYSTEM "file:///etc/passwd"><a><b>&x;</b><b>2</b></a>"#;
    assert_eq!(choices(named.as_bytes()).unwrap().list[0].sample[1], ["&x;"]);
    for bad in ["<a><b>1</b>", "<a><b>1</a></b></c>", "<a", "<!DOCTYPE", "<?xml", "<!--", "<a b=\"", "<>", "< >", "</a>", "<a/><b/>", "<//><//>"] {
        let _ = choices(bad.as_bytes());
    }
    let deep = "<a>".repeat(100_000);
    assert!(choices(deep.as_bytes()).is_err());
    let tables = "<table><tr><td>".repeat(50_000);
    let _ = choices(tables.as_bytes());
    // Merged cells that would be a million by themselves, many times.
    let wide = "<table><tr><td rowspan=1000 colspan=1000>a</td></tr></table>".repeat(500);
    assert!(choices(wide.as_bytes()).unwrap().cut);
    // More paths, columns and choices than are read.
    let many: String = (0..20_000).map(|i| format!("<c{i} a='1'>x</c{i}>")).collect();
    let c = choices(format!("<r><s>{many}</s><s>{many}</s></r>").as_bytes()).unwrap();
    assert!(c.cut && c.list.len() <= 200);
    let b = extract(format!("<r><s>{many}</s><s>{many}</s></r>").as_bytes(), &Which::Rows("/r/s".into())).unwrap();
    assert!(b.cut && b.size() == (3, 1000));
    // What an XML cannot say is not kept in one.
    let odd = "<table id='a\u{1}\u{ffff}'><tr><td>1</td></tr></table>";
    let x = choices(odd.as_bytes()).unwrap().list.remove(0).which;
    assert_eq!(x, Which::Table(1));
    let (mut l, mut e) = new();
    for (n, w) in [Which::Id("a\u{ffff}".into()), Which::Id("\"<&>".into())].into_iter().enumerate() {
        e.put_brought(&mut l, 0, (n as u32 * 3, 0), &extract(odd.as_bytes(), &x).unwrap(), Some(("file:///a.html", &w))).unwrap();
        assert_eq!(e.brought(&l).0.len(), n);
    }
    // A cell holds what it holds.
    let long = format!("<r><s>{}</s><s>1</s></r>", "<t>ñandú</t>".repeat(50_000));
    let b = extract(long.as_bytes(), &Which::Rows("/r/s".into())).unwrap();
    assert!((32_000..=32_767).contains(&b.rows[1][1].as_ref().unwrap().text.len()));
    let (mut l, mut e) = new();
    e.put_brought(&mut l, 0, (0, 0), &b, None).unwrap();
}
/// It takes time in proportion to what is read.
#[test]
fn nothing_grows_with_the_square() {
    let t = testdir::CpuTimer::start();
    let nested = format!("{}{}", "<table><tr><td>".repeat(60), "x ".repeat(2_000_000));
    let _ = choices(nested.as_bytes());
    let empty = "<table></table>".repeat(200_000);
    let _ = choices(empty.as_bytes());
    let rows: String = "<s a='1' b='2'><c>3</c></s>".repeat(200_000);
    assert_eq!(choices(format!("<r>{rows}</r>").as_bytes()).unwrap().list[0].rows, 200_001);
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
}
#[test]
fn read_again_after_saving() {
    let (mut l, mut e) = new();
    let which = Which::Rows("/shop/day/sale".into());
    let b = extract(XML.as_bytes(), &which).unwrap();
    let (n, r) = e.put_brought_apart(&mut l, 0, "Ventas: [2026]", &b, Some(("file:///d/a%20b&c.xml", &which))).unwrap();
    assert_eq!((n, r.a1(), l.sheets[1].name.as_str()), (1, "A1:H4".to_string(), "Ventas 2026"));
    let p = Which::Id("prices".into());
    let page = extract(PAGE.as_bytes(), &p).unwrap();
    e.put_brought(&mut l, 0, (4, 0), &page, Some(("file:///d/p.html", &p))).unwrap();
    // The place follows the rows that are inserted.
    e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 2).unwrap();
    let (mut l, mut e, file) = again(&l, &mut e);
    let (v, others) = e.brought(&l);
    assert_eq!(others, 0);
    assert_eq!(v.iter().map(|k| (k.sheet, k.range.a1(), k.target.as_str(), k.which.clone())).collect::<Vec<_>>(), [(0, "A7:D9".to_string(), "file:///d/p.html", p), (1, "A1:H4".to_string(), "file:///d/a%20b&c.xml", which)]);
    let mut q = ooxml::Package::from_bytes(file).unwrap();
    let x = String::from_utf8(q.part("xl/connections.xml").unwrap()).unwrap();
    assert!(x.contains("url=\"file:///d/a%20b&amp;c.xml\"") && x.contains("<s v=\"prices\"/>"), "{x}");
    // Shorter and wider; a cell under it is only written over when that is what is wanted.
    let longer = extract(b"<table id=prices><tr><td>1</td><td>2</td><td>3</td><td>4</td><td>5</td></tr></table>", &v[0].which).unwrap();
    assert!(!Editor::brought_over(&l, 0, (6, 0), &longer, Some(v[0].range)));
    e.write(&mut l, 0, vec![(6, 4, "mine".into())]).unwrap();
    assert!(Editor::brought_over(&l, 0, (6, 0), &longer, Some(v[0].range)));
    let less = extract(b"<shop><day><sale><item>z</item></sale></day></shop>", &v[1].which).unwrap();
    e.refresh_brought(&mut l, &[(v[0].clone(), longer), (v[1].clone(), less)]).unwrap();
    assert_eq!(see(&l, 0, "A7:E8"), [["1", "2", "3", "4", "5"], ["", "", "", "", ""]]);
    assert_eq!(see(&l, 1, "A1:B3"), [["item", ""], ["z", ""], ["", ""]]);
    assert_eq!(e.brought(&l).0.iter().map(|k| k.range.a1()).collect::<Vec<_>>(), ["A7:E7", "A1:A2"]);
    // One step for all of it.
    e.undo(&mut l, false);
    assert_eq!((see(&l, 0, "E7:E7"), see(&l, 1, "C2:C2")), (vec![vec!["mine".to_string()]], vec![vec!["Té & café".to_string()]]));
    assert_eq!(e.brought(&l).0[0].range, v[0].range);
    e.undo(&mut l, true);
    let (l, mut e, _) = again(&l, &mut e);
    assert_eq!(e.brought(&l).0.len(), 2);
    // What was read for a workbook that is no longer that one is not written.
    let (mut l2, mut e2) = new();
    assert!(e2.refresh_brought(&mut l2, &[(v[0].clone(), page)]).is_err());
}
/// Queries of other programs: the ones that are not read here stay as they are.
#[test]
fn of_other_programs() {
    let (mut l, mut e) = new();
    let p = Which::Table(2);
    let b = extract(PAGE.as_bytes(), &p).unwrap();
    e.put_brought(&mut l, 0, (0, 0), &b, Some(("file:///d/p.html", &p))).unwrap();
    let (_, _, file) = again(&l, &mut e);
    let mut q = ooxml::Package::from_bytes(file).unwrap();
    let x = String::from_utf8(q.part("xl/connections.xml").unwrap()).unwrap();
    let x = x.replace("</connections>", "<connection id=\"7\" name=\"db\" type=\"5\" refreshedVersion=\"6\"><dbPr connection=\"DSN=x\" command=\"select 1\"/></connection></connections>");
    q.set("xl/connections.xml", x.into_bytes());
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let (v, others) = e.brought(&l);
    assert_eq!((v.len(), others), (1, 1));
    // Brought again to the same cells, there is one and not two.
    e.put_brought(&mut l, 0, (0, 0), &b, Some(("file:///d/q.html", &p))).unwrap();
    let (l, mut e, file) = again(&l, &mut e);
    let (v, others) = e.brought(&l);
    assert_eq!((v.len(), v[0].target.as_str(), others), (1, "file:///d/q.html", 1));
    let mut q = ooxml::Package::from_bytes(file).unwrap();
    assert!(String::from_utf8(q.part("xl/connections.xml").unwrap()).unwrap().contains("DSN=x"));
}
/// Titles that never end, with tables that end at once: what is looked at grows with the file, and no more.
#[test]
fn titles_without_end() {
    let page = |n: usize| format!("<html>{}", "<table><caption></table>".repeat(n));
    for which in [None, Some(Which::Id("x".into())), Some(Which::Table(u32::MAX))] {
        let t = testdir::CpuTimer::start();
        let p = page(80_000);
        match &which {
            None => assert!(choices(p.as_bytes()).is_err()),
            Some(w) => assert!(extract(p.as_bytes(), w).is_err()),
        }
        println!("{which:?}: {:?}", t.elapsed());
        assert!(t.elapsed().as_secs_f32() < 2., "{which:?}: {:?}", t.elapsed());
    }
    // The empty ones do not leave without the good one that comes after them.
    let c = choices(format!("{}<table><caption>Good</caption><tr><td>1</td></tr></table>", "<table></table><table><caption></table>".repeat(500)).as_bytes()).unwrap();
    assert_eq!((c.list.len(), c.list[0].name.as_str(), &c.list[0].which, c.cut), (1, "Good", &Which::Table(1001), false));
    let b = extract("<table><caption>a</table><table id=g><tr><td>1</td></tr></table>".as_bytes(), &Which::Id("g".into())).unwrap();
    assert_eq!(b.size(), (1, 1));
    // A title without its end is none.
    assert_eq!(choices(b"<table><caption>a<tr><td>1</td></tr></table>").unwrap().list[0].name, "");
    // The titles of all of them, long, that are only looked at in part.
    let long = format!("<table><caption>{}</table>", "a ".repeat(3000)).repeat(8000);
    let t = testdir::CpuTimer::start();
    let _ = choices(long.as_bytes());
    println!("long: {:?}", t.elapsed());
    assert!(t.elapsed().as_secs_f32() < 5., "{:?}", t.elapsed());
}
/// The attribute of what the rows are in goes in every row: a small file that would be gigabytes.
#[test]
fn text_that_multiplies() {
    let file = format!("<r><d a=\"{}\"><b/>{}</d><d/></r>", "x".repeat(32_000), "<i/>".repeat(20_000));
    let b = extract(file.as_bytes(), &Which::Rows("/r/d/i".into())).unwrap();
    println!("{} rows, {} bytes", b.size().0, b.bytes());
    assert!(b.cut && b.bytes() <= crate::brought::MAX_TOTAL + 100_000, "{}", b.bytes());
    assert!(b.size().0 > 1000);
    let t = testdir::CpuTimer::start();
    assert!(choices(file.as_bytes()).is_ok());
    assert!(t.elapsed().as_secs_f32() < 5., "{:?}", t.elapsed());
}
/// The files of whoever reviewed this, from `BROUGHT_FILES`: what they take whole.
#[test]
#[ignore]
fn files_by_hand() {
    for f in std::env::var("BROUGHT_FILES").unwrap_or_default().split(':').filter(|f| !f.is_empty()) {
        let b = std::fs::read(f).unwrap();
        let t = testdir::CpuTimer::start();
        let c = choices(&b);
        println!("{f}: {:?} to look, {:?}", t.elapsed(), c.as_ref().map(|c| (c.list.len(), c.cut)));
        let which = c.map_or(Which::Id("x".into()), |c| c.list[c.best].which.clone());
        let t = testdir::CpuTimer::start();
        let r = extract(&b, &which);
        println!("{which:?}: {:?}, {:?}", t.elapsed(), r.map(|r| (r.size(), r.bytes(), r.cut)));
    }
}
#[test]
fn another_place_and_none() {
    let (mut l, mut e) = new();
    let which = Which::Id("prices".into());
    let b = extract(PAGE.as_bytes(), &which).unwrap();
    e.put_brought(&mut l, 0, (0, 0), &b, Some(("file:///a/x.html", &which))).unwrap();
    e.put_brought(&mut l, 0, (9, 0), &b, Some(("https://a.example/y", &which))).unwrap();
    let v = e.brought(&l).0;
    e.change_brought(&mut l, &v[0], "file:///b/%26%20z.html").unwrap();
    let targets = |e: &mut Editor, l: &Workbook| e.brought(l).0.into_iter().map(|k| k.target).collect::<Vec<_>>();
    assert_eq!(targets(&mut e, &l), ["file:///b/%26%20z.html", "https://a.example/y"]);
    // The one of before is not there any more, and nonsense is not taken.
    assert!(e.change_brought(&mut l, &v[0], "file:///c").is_err());
    for bad in ["", "a\u{1}b", &"x".repeat(5000)] {
        assert!(e.change_brought(&mut l, &v[1], bad).is_err());
    }
    let (l2, mut e2, _) = again(&l, &mut e);
    assert_eq!(targets(&mut e2, &l2), ["file:///b/%26%20z.html", "https://a.example/y"]);
    e.undo(&mut l, false);
    assert_eq!(targets(&mut e, &l), ["file:///a/x.html", "https://a.example/y"]);
    // Forgotten: the cells stay, and nothing of the path.
    let cells = see(&l, 0, "A1:D12");
    let v = e.brought(&l).0;
    e.forget_brought(&mut l, &v[..1]).unwrap();
    assert_eq!((targets(&mut e, &l).len(), see(&l, 0, "A1:D12")), (1, cells.clone()));
    let v = e.brought(&l).0;
    e.forget_brought(&mut l, &v).unwrap();
    let (l2, mut e2, saved) = again(&l, &mut e);
    assert_eq!((e2.brought(&l2), see(&l2, 0, "A1:D12")), ((vec![], 0), cells));
    let q = ooxml::Package::from_bytes(saved).unwrap();
    assert!(!q.names().any(|n| n.contains("connections") || n.contains("querytable")) && l2.names.is_empty());
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert_eq!(targets(&mut e, &l).len(), 2);
}
/// As many as are looked at: all of them are there, one more says so, and none of it takes long.
#[test]
fn a_thousand_places() {
    let (mut l, mut e) = new();
    let one = "<table><tr><td>1</td></tr></table>";
    let b = extract(one.as_bytes(), &Which::Table(1)).unwrap();
    e.put_brought(&mut l, 0, (0, 0), &b, Some(("file:///a/1.html", &Which::Table(1)))).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    // The first of each thing, a thousand times.
    let mut many = |part: &str, begin: &str, end: &str, change: &dyn Fn(&str, usize) -> String| {
        let t = String::from_utf8(q.part(part).unwrap()).unwrap();
        let end_of = |a: usize| a + t[a..].find(end).unwrap() + end.len();
        let k = t.match_indices(begin).map(|x| x.0).find(|a| part.contains("connections") || t[*a..end_of(*a)].contains("ueryTable") || t[*a..end_of(*a)].contains("ExternalData")).unwrap();
        let x: String = (1..=1000).map(|n| change(&t[k..end_of(k)], n)).collect();
        q.set(part, format!("{}{x}{}", &t[..k], &t[end_of(k)..]).into_bytes());
    };
    many("xl/connections.xml", "<connection ", "</connection>", &|t, n| t.replace("id=\"1\"", &format!("id=\"{n}\"")).replace("/1.html", &format!("/{n}.html")));
    many("xl/worksheets/_rels/sheet1.xml.rels", "<Relationship ", "/>", &|t, n| t.replace("queryTable1.xml", &format!("queryTable{n}.xml")).replace("Id=\"", &format!("Id=\"q{n}")));
    many("[Content_Types].xml", "<Override ", "/>", &|t, n| t.replace("queryTable1.xml", &format!("queryTable{n}.xml")));
    many("xl/workbook.xml", "<definedName ", "</definedName>", &|t, n| t.replace("ExternalData_1", &format!("ExternalData_{n}")).replace("$1", &format!("${n}")));
    let t = String::from_utf8(q.part("xl/queryTables/queryTable1.xml").unwrap()).unwrap();
    for n in 1..=1000 {
        q.set(&format!("xl/queryTables/queryTable{n}.xml"), t.replace("ExternalData_1", &format!("ExternalData_{n}")).replace("connectionId=\"1\"", &format!("connectionId=\"{n}\"")).into_bytes());
    }
    let q = q.write().unwrap();
    let mut q = ooxml::Package::from_bytes(q).unwrap();
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let time = testdir::CpuTimer::start();
    let v = e.brought(&l).0;
    assert_eq!((v.len(), v[999].target.as_str(), v[999].range.a1()), (1000, "file:///a/1000.html", "A1000".into()));
    // One more: neither its place nor its cells.
    let more = e.put_brought(&mut l, 0, (2000, 0), &b, Some(("file:///a/1.html", &Which::Table(1))));
    assert!(more.unwrap_err().contains("mil") && l.visible(&l.sheets[0], 2000, 0).is_empty());
    e.put_brought(&mut l, 0, (2000, 0), &b, None).unwrap();
    e.change_brought(&mut l, &v[999], "file:///b.html").unwrap();
    let v = e.brought(&l).0;
    let two = extract("<table><tr><td>2</td></tr></table>".as_bytes(), &Which::Table(1)).unwrap();
    e.refresh_brought(&mut l, &v.iter().map(|k| (k.clone(), two.clone())).collect::<Vec<_>>()).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 999, 0), "2");
    e.forget_brought(&mut l, &v[1..]).unwrap();
    assert_eq!(e.brought(&l).0.len(), 1);
    e.undo(&mut l, false);
    assert_eq!(e.brought(&l).0.len(), 1000);
    let took = time.elapsed();
    eprintln!("a thousand: {took:?}");
    assert!(took.as_secs() < 30, "{took:?}");
}
