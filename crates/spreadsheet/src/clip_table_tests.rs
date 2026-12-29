use super::*;
use crate::edit::Editor;
use crate::eval::cell_value;
use ooxml::Package;

fn empty() -> (Workbook, Editor) {
    let b = crate::blank::template("Hoja1").write().unwrap();
    let l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::new(b, false).unwrap())
}
fn put(e: &mut Editor, l: &mut Workbook, v: &[(&str, &str)]) {
    for (c, t) in v {
        let p = crate::cell_ref(c).unwrap();
        e.write(l, 0, vec![(p.0, p.1, t.to_string())]).unwrap();
    }
}
fn at(c: &str) -> (u32, u32) {
    crate::cell_ref(c).unwrap()
}
fn shown(l: &Workbook, c: &str) -> String {
    let p = at(c);
    l.visible(&l.sheets[0], p.0, p.1)
}
fn look(l: &Workbook, c: &str) -> (crate::styles::Font, Option<u32>, HAlign) {
    let p = at(c);
    let e = l.styles.style(l.sheets[0].style(p.0, p.1));
    (l.styles.font(e).clone(), e.fill, e.h)
}
fn sample() -> (Workbook, Editor) {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "nombre"), ("B1", "total"), ("A2", "uno"), ("B2", "1234,5"), ("A3", "con \"tab\"\tx"), ("B3", "12,50 €"), ("C4", "a<b>&c")]);
    let r = Range::read("A1:B1").unwrap();
    e.style(&mut l, 0, r, &|_, _| vec![Restyle::Bold(true), Restyle::Fill(Some(0xFFFF00))]).unwrap();
    e.style(&mut l, 0, Range::read("B2").unwrap(), &|_, _| vec![Restyle::Color(Some(0xC00000)), Restyle::Italic(true)]).unwrap();
    (l, e)
}

#[test]
fn copied_range_as_tab_separated_text() {
    let (l, _) = sample();
    let t = Table::copy(&l, &l.sheets[0], Range::read("A1:C4").unwrap());
    assert_eq!(t.tsv(), "nombre\ttotal\t\nuno\t1234,5\t\n\"con \"\"tab\"\"\tx\"\t12,50 €\t\n\t\ta<b>&c\n");
    let one = Table::copy(&l, &l.sheets[0], Range::read("A3").unwrap());
    assert_eq!(one.tsv(), "con \"tab\"\tx", "a single cell goes as it is");
    // A whole column stops at the last row used.
    let col = Table::copy(&l, &l.sheets[0], Range { f0: 0, c0: 1, f1: MAX_ROWS - 1, c1: 1 });
    assert_eq!(col.tsv(), "total\n1234,5\n12,50 €\n\n");
}

#[test]
fn copied_range_as_an_html_table() {
    let (l, _) = sample();
    let h = Table::copy(&l, &l.sheets[0], Range::read("A1:C4").unwrap()).html();
    assert!(h.contains("<!--StartFragment--><table"), "{h}");
    assert!(h.contains("<td style=\"font-weight:bold;background:#FFFF00;\">nombre</td>"), "{h}");
    assert!(h.contains("sdval=\"1234.5\" x:num=\"1234.5\" style=\"font-style:italic;color:#C00000;text-align:right;\">1234,5</td>"), "{h}");
    assert!(h.contains(">a&lt;b&gt;&amp;c</td>"), "escaped: {h}");
    assert_eq!(h.matches("<tr>").count(), 4);
    assert_eq!(h.matches("<col ").count(), 3);
    // What another spreadsheet reads back is the same.
    let p = read_html(&h).unwrap();
    assert_eq!(p.rows.len(), 4);
    let c = p.rows[1][1].as_ref().unwrap();
    assert_eq!((c.text.as_str(), c.number), ("1234,5", Some(1234.5)));
    assert!(c.look.italic && c.look.color == Some(0xC00000) && !c.look.bold);
    let n = p.rows[0][0].as_ref().unwrap();
    assert!(n.look.bold && n.look.fill == Some(0xFFFF00));
    assert_eq!(p.rows[2][0].as_ref().unwrap().text, "con \"tab\"\tx");
}

#[test]
fn merged_cells_become_spans_and_back() {
    let (mut l, mut e) = sample();
    e.merge(&mut l, 0, Range::read("A3:A4").unwrap()).unwrap();
    let t = Table::copy(&l, &l.sheets[0], Range::read("A1:B4").unwrap());
    let h = t.html();
    assert!(h.contains("<td rowspan=\"2\" style=\"text-align:center;\">con &quot;tab&quot;&#9;x</td>"), "{h}");
    let rows: Vec<&str> = h.split("<tr>").skip(1).collect();
    assert_eq!(rows[3].matches("<td").count(), 1, "the covered cell is left out: {}", rows[3]);
    let p = read_html(&h).unwrap();
    assert_eq!(p.rows[2][0].as_ref().unwrap().text, "con \"tab\"\tx");
    assert!(p.rows[3][0].is_none());
}

#[test]
fn tables_from_other_programs() {
    // LibreOffice: sdval, <font>, <b>, bgcolor.
    let lo = r##"<html><body><table cellspacing="0" border="0"><colgroup width="85"></colgroup>
        <tr><td height="17" align="left"><b>Mes</b></td><td align="right" sdval="0.25" sdnum="3082;0;0%">25%</td></tr>
        <tr><td bgcolor="#FFFF00"><font color="#FF0000">Rojo</font></td><td sdval="1234.5">1234,5</td></tr></table></body></html>"##;
    let p = read_html(lo).unwrap();
    let c = |f: usize, k: usize| p.rows[f][k].clone().unwrap();
    assert!(c(0, 0).look.bold && c(0, 0).look.align == Some(HAlign::Left));
    assert_eq!((c(0, 1).text.as_str(), c(0, 1).number), ("25%", Some(0.25)));
    assert_eq!((c(1, 0).look.fill, c(1, 0).look.color), (Some(0xFFFF00), Some(0xFF0000)));
    // Excel: classes in a style block, x:num, &nbsp;.
    let xl = r##"<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><style><!--
        .xl65 {font-weight:700; background:yellow; mso-pattern:black none;}
        td.xl66 {color:red; font-style:italic;}
        --></style></head><body><!--StartFragment--><table><tr><td class=xl65>Total&nbsp;neto</td><td class="xl66" x:num="0.5">50%</td></tr><!--EndFragment--></table></body></html>"##;
    let p = read_html(xl).unwrap();
    let a = p.rows[0][0].as_ref().unwrap();
    assert_eq!(a.text, "Total neto");
    assert!(a.look.bold && a.look.fill == Some(0xFFFF00));
    let b = p.rows[0][1].as_ref().unwrap();
    assert!(b.look.italic && b.look.color == Some(0xFF0000) && b.number == Some(0.5));
    // Google Sheets: data-sheets-value, styles inline, rgb().
    let gs = r##"<google-sheets-html-origin><table><tbody><tr><td style="font-weight:bold;color:rgb(0,0,255);" data-sheets-value="{&quot;1&quot;:3,&quot;3&quot;:3.14259}">3,14</td><th>Cab</th></tr></tbody></table>"##;
    let p = read_html(gs).unwrap();
    let a = p.rows[0][0].as_ref().unwrap();
    assert_eq!((a.number, a.look.color, a.look.bold), (Some(3.14259), Some(0x0000FF), true));
    assert!(p.rows[0][1].as_ref().unwrap().look.bold, "headers are bold");
    // A web page: nested tags, <br>, a table inside a cell, spans.
    let web = "<p>intro</p><table><thead><tr><th colspan=2>Dos</th><th rowspan=2>Alto</th></tr></thead><tr><td>x <i>y</i></td><td>l1<br>l2</td></tr>\
               <tr><td><table><tr><td>in</td><td>ner</td></tr></table></td><td><p>p1</p><p>p2</p></td><td>z</td></tr></table>";
    let p = read_html(web).unwrap();
    assert_eq!(p.rows.len(), 3);
    assert_eq!(p.rows[0].len(), 3);
    assert!(p.rows[0][1].is_none() && p.rows[1].get(2).is_none_or(Option::is_none), "covered by spans");
    let t = |f: usize, k: usize| p.rows[f][k].as_ref().map(|c| c.text.clone()).unwrap_or_default();
    assert_eq!((t(1, 0), t(1, 1)), ("x y".into(), "l1\nl2".into()));
    assert!(!p.rows[1][0].as_ref().unwrap().look.italic, "only part is italic");
    assert_eq!((t(2, 0), t(2, 1), t(2, 2)), ("in ner".into(), "p1\np2".into(), "z".into()));
    assert!(read_html("<p>no table</p>").is_none());
}

/// Only the first table was pasted: the rest of the report was lost without a word.
#[test]
fn a_page_with_two_tables_goes_whole() {
    let h = "<html><head><title>t</title><style>.r{color:#ff0000}</style><script>if (a<b) x('<table>')</script><body>\n<h1>Sales <b>2026</b></h1>\n<div><p>From January&nbsp;on<br>all shops</p></div>
        <table><caption>North</caption><tr><td rowspan=5>a</td><td>1</td></tr></table>\n &nbsp; <!-- no --><p></p>
        <table><thead><tr><th>b</th></tr></thead><tr><td class=r>2</td><td><table><tr><td>in</td></tr></table></td></tr></table><ul><li>end &lt;1&gt;</li><li>=1+1</li></ul></body></html>";
    let rows = |p: Pasted| p.rows.iter().map(|r| r.iter().map(|c| c.as_ref().map_or("", |c| c.text.as_str())).collect::<Vec<_>>().join("|")).collect::<Vec<_>>();
    let p = read_html_page(h).unwrap();
    assert!(!p.cut);
    assert_eq!(p.rows[6][0].as_ref().unwrap().look.color, Some(0xFF0000));
    assert_eq!(rows(p), ["Sales 2026", "From January on", "all shops", "North", "a|1", "b", "2|in", "end <1>", "=1+1"]);
    assert_eq!(rows(read_html(h).unwrap()), ["a|1"]);
    // Without a table it is text, and what a sheet copies has nothing else.
    assert!(read_html_page("<p>no table</p>").is_none());
    assert_eq!(rows(read_html_page("<html><head><meta charset=utf-8><!--[if gte mso 9]><xml>x</xml><![endif]--><table><tr><td>a</td></tr></table>").unwrap()), ["a"]);
    // A second table beyond the limits does not take the first one with it.
    let h = format!("<table><tr><td>a</td></tr></table><table>{}</table>", "<tr><td rowspan=1000 colspan=1000>x</td></tr>".repeat(100));
    let p = read_html_page(&h).unwrap();
    assert!(p.cut, "and it is said");
    assert_eq!(rows(p), ["a"]);
    // What is too much for a sheet, once its rows and its columns are multiplied, is not a reason to paste nothing.
    let h = format!("<table><tr><td>a</td></tr></table>{}<table><tr>{}</tr></table>", "<p>x</p>".repeat(1_000), "<td>y</td>".repeat(1_500));
    let p = read_html_page(&h).unwrap();
    assert!(!p.fits((0, 0)) && p.rows.len() > 1_000);
    let (mut l, mut e) = empty();
    assert!(e.paste_table(&mut l, 0, (0, 0), &p, true).is_err());
    assert!(read_html(&h).unwrap().fits((0, 0)));
    // Within the limits of the tables.
    let h = format!("<table></table>{}", "<p>x".repeat(3_000_000));
    let n = quick("loose lines", || read_html_page(&h)).map_or(0, |p| p.rows.len());
    assert!(n as u32 <= MAX_ROWS, "{n}");
}

#[test]
fn broken_html_does_not_panic() {
    for h in ["<table", "<table><tr><td", "<table><td colspan=99999999 rowspan=99999999>x", "<table><tr><td style='color:#'>a</td></tr></table>", "<table>&#xFFFFFFFF;<td>&#0;", &"<table>".repeat(100), "<table><tr><td>ñ</td><td>\u{a0}</td></table>", "<table><style>.a{</style><td class=a>x"] {
        let _ = read_html(h);
        let _ = read_html_page(h);
    }
    let p = read_html("<table><td colspan=99999999 rowspan=3>x</td><td>y</td></table>").unwrap();
    assert!(p.rows[0].len() as u32 <= MAX_COLS);
}

#[test]
fn pasting_a_table_writes_values_and_formats_in_one_step() {
    let (mut l, mut e) = empty();
    let before = look(&l, "C2").0.color;
    let html = r##"<table><tr><th>Fecha</th><td style="color:#00FF00;text-align:center">12,50 €</td><td sdval="1234.5678">1234,57</td></tr>
        <tr><td>17/12/2026</td><td><b>25 %</b></td><td x:num="7">siete</td></tr><tr><td>=1+1</td><td>texto</td></tr></table>"##;
    let p = read_html(html).unwrap();
    let r = e.paste_table(&mut l, 0, at("B2"), &p, true).unwrap();
    assert_eq!(r, Range::read("B2:D4").unwrap());
    assert_eq!(shown(&l, "B2"), "Fecha");
    assert!(look(&l, "B2").0.bold);
    assert_eq!(shown(&l, "C2"), "12,50 €", "currency read as typed");
    assert_eq!((look(&l, "C2").0.color, look(&l, "C2").2), (Some(0x00FF00), HAlign::Center));
    let v = |c: &str| {
        let p = at(c);
        cell_value(&l, &l.sheets[0], p.0, p.1)
    };
    assert_eq!(v("D2"), Value::Num(1234.5678), "the exact value beats the rounded text");
    assert_eq!(v("B3"), Value::Num(46373.), "a date in the language set");
    assert_eq!((v("C3"), look(&l, "C3").0.bold), (Value::Num(0.25), true));
    assert_eq!(v("D3"), Value::Num(7.));
    assert_eq!(shown(&l, "B4"), "=1+1", "another program's formulas stay text");
    assert!(e.undo(&mut l, false).is_some());
    assert_eq!(shown(&l, "B2"), "", "one step undoes it all");
    assert_eq!(look(&l, "C2").0.color, before);
    // Without formats only the values go in.
    e.paste_table(&mut l, 0, at("A1"), &p, false).unwrap();
    assert!(!look(&l, "A1").0.bold && shown(&l, "A1") == "Fecha");
}

#[test]
fn pasting_too_much_is_refused() {
    let (mut l, mut e) = empty();
    let p = Pasted { rows: vec![vec![Some(PastedCell { text: "x".into(), ..Default::default() })]], ..Default::default() };
    assert!(e.paste_table(&mut l, 0, (MAX_ROWS - 1, MAX_COLS - 1), &p, true).is_ok());
    let wide = Pasted { rows: vec![vec![None; 3]], ..Default::default() };
    assert!(e.paste_table(&mut l, 0, (0, MAX_COLS - 2), &wide, true).is_err());
}

// ---------- Hostile clipboard data (security review of wave 6) ----------

fn quick<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let t = testdir::CpuTimer::start();
    let r = f();
    assert!(t.elapsed() < std::time::Duration::from_secs(30), "{what} took {:?}", t.elapsed());
    r
}

#[test]
fn a_table_inside_a_style_block_does_not_panic() {
    // 79 bytes that used to slice backwards: the first `<table` is inside the style.
    let h = "<style>/* <table> */ .x{}</style><table><tr><td class=x>a</td></tr></table>";
    let p = read_html(h).expect("the real table is read");
    assert_eq!(p.rows[0][0].as_ref().unwrap().text, "a");
    for h in ["<style><table>", "<style>.a{}</style", "<!--<table>", "<script><table></script>", "<style>/* <table> */"] {
        assert!(read_html(h).is_none(), "{h}");
    }
}

#[test]
fn spans_cannot_blow_up_the_grid() {
    // 4.5 KB: each cell claims a million places.
    let h = format!("<table>{}</table>", "<tr><td rowspan=1000 colspan=1000>x</td></tr>".repeat(100));
    assert!(quick("rowspan bomb", || read_html(&h)).is_none());
    // 310 KB of wide cells: rows of 16 384 places each.
    let h = format!("<table><tr>{}</tr></table>", "<td colspan=1000>x</td>".repeat(17));
    let big = format!("<table>{}</table>", ("<tr>".to_string() + &"<td colspan=1000>x</td>".repeat(17) + "</tr>").repeat(500));
    assert!(read_html(&h).is_some());
    assert!(quick("colspan bomb", || read_html(&big)).is_none());
    // Spans that fit still place the cells around them.
    let p = read_html("<table><tr><td rowspan=2>a</td><td>b</td></tr><tr><td>c</td></tr></table>").unwrap();
    assert_eq!(p.rows[1][1].as_ref().unwrap().text, "c");
    assert!(p.rows[1][0].is_none());
}

#[test]
fn repeated_class_selectors_are_not_amplified() {
    // 160 KB of `.a,.a,…{…}` used to take seconds and gigabytes.
    let style = format!("<style>{}.a{{color:red;font-weight:bold}}</style>", ".a,".repeat(40_000));
    let classes = "a ".repeat(2_000);
    let cells = format!("<tr><td class=\"{classes}\"><span class=\"{classes}\">x</span></td></tr>").repeat(200);
    let h = format!("{style}<table>{cells}</table>");
    let p = quick("class amplification", || read_html(&h)).unwrap();
    let c = p.rows[0][0].as_ref().unwrap();
    assert!(c.look.bold && c.look.color == Some(0xFF0000));
}

#[test]
fn line_breaks_stay_within_a_cell() {
    let h = format!("<table><tr><td>a{}b</td></tr></table>", "<br>".repeat(200_000));
    let p = quick("line breaks", || read_html(&h)).unwrap();
    assert!(p.rows[0][0].as_ref().unwrap().text.len() <= MAX_CELL_TEXT);
    let h = format!("<table><tr><td>{}</td></tr></table>", "ñ".repeat(40_000));
    assert!(read_html(&h).unwrap().rows[0][0].as_ref().unwrap().text.len() <= MAX_CELL_TEXT);
}

#[test]
fn formulas_from_other_programs_are_text() {
    let (mut l, mut e) = empty();
    let p = read_html("<table><tr><td>=1+1</td><td>=HYPERLINK(\"http://x\")</td><td>3</td></tr></table>").unwrap();
    e.paste_table(&mut l, 0, at("A1"), &p, true).unwrap();
    assert_eq!(shown(&l, "A1"), "=1+1", "not worked out: it is not a formula");
    assert_eq!(shown(&l, "C1"), "3");
}

#[test]
fn many_distinct_formats_paste_quickly() {
    let (mut l, mut e) = empty();
    let rows: String = (0..500).map(|i| format!("<tr><td style=\"color:#{:06X}\">{i}</td></tr>", i * 7)).collect();
    let p = read_html(&format!("<table>{rows}</table>")).unwrap();
    quick("distinct formats", || e.paste_table(&mut l, 0, at("A1"), &p, true).unwrap());
}

/// A cell lost in the corner of a sheet does not make gigabytes of empty ones.
#[test]
fn a_lost_cell_far_away() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "a"), ("C1", "b"), ("BES3", "c"), ("XFD1048576", "z")]);
    let r = Range::read("A1:XFD1048576").unwrap();
    let s = Table::text_of(&l, &l.sheets[0], r);
    assert!(s.starts_with(&format!("a\t\tb\n\n{}c\n\n", "\t".repeat(at("BES3").1 as usize))) && s.ends_with("\tz\n") && s.len() < 2 << 20);
    let h = Table::copy(&l, &l.sheets[0], r).html();
    assert!(h.len() < 32 << 20, "{}", h.len());
    let t = read_html(&h[..h.find("</tr>\n<tr><td></td></tr>\n<tr><td></td></tr>").unwrap()]).unwrap();
    let found = |f: usize| t.rows[f].iter().enumerate().filter_map(|(c, x)| Some((c, x.as_ref()?.text.as_str())).filter(|x| !x.1.is_empty())).collect::<Vec<_>>();
    assert_eq!((found(0), found(1), found(2)), (vec![(0, "a"), (2, "b")], vec![], vec![(at("BES3").1 as usize, "c")]));
}

#[test]
fn the_rules_of_a_page_give_the_look_of_its_cells() {
    // As Excel copies them, but without saying its name; and as a web page has them.
    let xl = "<html xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><head><meta name=ProgId content=Excel.Sheet><style>\n<!--table\n{mso-displayed-decimal-separator:\"\\,\";}\ntd{font-size:11.0pt;font-family:Calibri;text-align:general}\n.xl65\n\t{font-weight:700;background:#FFFF00;border:.5pt solid windowtext;font-size:14.0pt}\n.xl66\n\t{border-top:none;border-left:1.0pt dashed red;text-align:right;font-family:Arial, sans-serif}\n-->\n</style></head><body><table width=240><col width=80 span=2><!--StartFragment--><tr height=20><td class=xl65>Mes</td><td class=xl66>x</td></tr><!--EndFragment--></table></body></html>";
    let p = read_html(xl).unwrap();
    let c = |k: usize| p.rows[0][k].as_ref().unwrap().look.clone();
    let line = Some(Edge { width: 0.5, color: 0, line: css::Line::Solid });
    assert_eq!((c(0).bold, c(0).fill, c(0).borders, c(0).size, c(0).font), (true, Some(0xFFFF00), [line; 4], Some(14.), None));
    assert_eq!((c(1).align, c(1).borders[0], c(1).borders[3].map(|e| e.color), c(1).size, c(1).font.as_deref()), (Some(HAlign::Right), None, Some(0xFF0000), None, Some("Arial")));
    assert_eq!(p.widths, [Some(60.); 2]);
    let web = "<style>th{background:#eee} tr.odd, tr.last {background-color:#ddd; font-weight:bold} td.n{text-align:right;color:#c00!important;font-family:Inter} .n{color:blue}</style><table><tr><th>a</th></tr><tr class=odd><td class='n x' style='color:lime'>1</td><td><span class=n>b</span></td></tr></table>";
    let p = read_html(web).unwrap();
    let c = |f: usize, k: usize| p.rows[f][k].as_ref().unwrap().look.clone();
    assert_eq!((c(0, 0).bold, c(0, 0).fill), (true, Some(0xEEEEEE)));
    assert_eq!((c(1, 0).bold, c(1, 0).fill, c(1, 0).align, c(1, 0).color, c(1, 0).font), (true, Some(0xDDDDDD), Some(HAlign::Right), Some(0xCC0000), None));
    assert_eq!(c(1, 1).color, Some(0xFF));
    // And so it is in the sheet.
    let mut l = crate::csv::read(String::new(), "t".into());
    let mut e = Editor::from_csv(vec![], false);
    e.to_excel(&mut l).unwrap();
    e.paste_table(&mut l, 0, (0, 0), &read_html(xl).unwrap(), true).unwrap();
    let s = l.styles.style(l.sheets[0].style(0, 0));
    let b = l.styles.borders.get(s.border as usize).unwrap();
    assert!(b.left.is_some() && b.up.is_some() && b.right.is_some() && b.bottom.is_some());
    assert_eq!((l.styles.font(s).size, l.styles.font(s).bold), (14., true));
}
#[test]
fn a_page_that_says_it_is_a_workbook() {
    use crate::brought::{is_page_inside, page_to_xlsx};
    let page = b"\xEF\xBB\xBF\n<html><head><style>.a{font-weight:bold}</style></head><body><h1>Ventas</h1><table><col width=200><tr><td class=a>Mes</td><td>12,5</td></tr></table></body></html>";
    assert!(is_page_inside(page) && !is_page_inside(b"PK\x03\x04") && !is_page_inside(b"<?xml version=\"1.0\"?><Workbook xmlns=\"urn:schemas-microsoft-com:office:spreadsheet\">") && !is_page_inside(b"a\tb"));
    let (b, w) = page_to_xlsx(page, "a/b").unwrap();
    let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    let h = &l.sheets[0];
    assert_eq!(l.text(h, h.cell(0, 0).unwrap()).formatted.text, "Ventas");
    assert!(w.is_empty() && l.styles.font(l.styles.style(h.style(1, 0))).bold);
    assert!((h.width.size(0) - 200.).abs() < 2., "{}", h.width.size(0));
    assert!(page_to_xlsx(b"<html><p>nothing</p></html>", "a").is_err());
}

/// A postcode and an account that are texts keep their zeros and all their figures.
#[test]
fn texts_that_look_like_numbers_stay_texts() {
    let excel = r#"<html xmlns:x="urn:schemas-microsoft-com:office:excel"><head><meta name=ProgId content=Excel.Sheet><style>
        <!--td {mso-number-format:General;} .xl65 {mso-number-format:"\@";} .xl66 {mso-number-format:"0\.00\@";}--></style></head><body><table>
        <tr><td class=xl65>08001</td><td class=xl65>00812345670123456789</td><td>08001</td><td class=xl66 align=right>12</td></tr>
        <tr><td style='mso-number-format:"\@"'>1/2</td><td x:str>007</td><td class=xl65 x:num="7">7</td><td>00812345670123456789</td></tr>
        <tr><td style="mso-number-format:\@">=A1</td><td sdnum="1033;0;@">0034</td><td data-sheets-value="{&quot;1&quot;:2,&quot;2&quot;:&quot;09&quot;}">09</td><td>1234567890123456</td></tr></table>"#;
    let p = read_html(excel).unwrap();
    for formats in [true, false] {
        let (mut l, mut e) = empty();
        e.paste_table(&mut l, 0, (0, 0), &p, formats).unwrap();
        let v = |l: &Workbook, c: &str| cell_value(l, &l.sheets[0], at(c).0, at(c).1);
        let check = |l: &Workbook| {
            for (c, t) in [("A1", "08001"), ("B1", "00812345670123456789"), ("A2", "1/2"), ("B2", "007"), ("D2", "00812345670123456789"), ("A3", "=A1"), ("B3", "0034"), ("C3", "09"), ("D3", "1234567890123456")] {
                assert_eq!(v(l, c), Value::Txt(t.into()), "{c}");
            }
            // Nothing says that these are texts.
            assert_eq!((v(l, "C1"), v(l, "D1"), v(l, "C2")), (Value::Num(8001.), Value::Num(12.), Value::Num(7.)));
        };
        check(&l);
        let is_text = |c: &str| l.styles.format(l.sheets[0].style(at(c).0, at(c).1)).is_text();
        assert_eq!((is_text("A1"), is_text("B2"), is_text("C1")), (formats, false, false));
        check(&Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap());
        // Copied in another window of ours they still are.
        let t = Table::copy(&l, &l.sheets[0], Range::read("A1:D3").unwrap());
        let (mut m, mut e) = empty();
        e.paste_table(&mut m, 0, (0, 0), &read_html(&t.html()).unwrap(), true).unwrap();
        check(&m);
    }
    // As plain text only the ones that do not fit in a number.
    let (mut l, mut e) = empty();
    e.paste_text(&mut l, 0, (0, 0), "08001\t00812345670123456789\t-1234567890123456\t123456789012345\t3,14159265358979323846\n").unwrap();
    let v = |c: &str| cell_value(&l, &l.sheets[0], at(c).0, at(c).1);
    assert_eq!((v("A1"), v("B1"), v("C1")), (Value::Num(8001.), Value::Txt("00812345670123456789".into()), Value::Txt("-1234567890123456".into())));
    assert_eq!((v("D1"), v("E1")), (Value::Num(123456789012345.), Value::Num(std::f64::consts::PI)));
    // Typed, as always.
    e.write(&mut l, 0, vec![(5, 0, "1234567890123456".into())]).unwrap();
    assert!(matches!(cell_value(&l, &l.sheets[0], 5, 0), Value::Num(_)));
}
#[test]
fn merged_cells_are_pasted_merged() {
    let html = r#"<table><tr><th colspan="3" style="background:#FFFF00;border:1px solid black">Trimestre</th><th rowspan="2">Total</th></tr>
        <tr><td>Ene</td><td>Feb</td><td>Mar</td></tr><tr><td>1</td><td>2</td><td>3</td><td rowspan=50>6</td></tr></table>"#;
    let p = read_html(html).unwrap();
    let r = |s: &str| Range::read(s).unwrap();
    assert_eq!(p.merged, [r("A1:C1"), r("D1:D2")]);
    let (mut l, mut e) = empty();
    e.write(&mut l, 0, vec![(1, 2, "under".into()), (9, 0, "x".into())]).unwrap();
    let was = shown(&l, "C2");
    e.paste_table(&mut l, 0, at("B2"), &p, true).unwrap();
    assert_eq!(l.sheets[0].merged, [r("B2:D2"), r("E2:E3")]);
    assert_eq!((shown(&l, "B2"), shown(&l, "C2"), shown(&l, "D3"), shown(&l, "E4")), ("Trimestre".into(), "".into(), "Mar".into(), "6".into()));
    assert_eq!(l.sheets[0].style(1, 1), l.sheets[0].style(1, 3), "the look is of all of it");
    let again = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(again.sheets[0].merged, l.sheets[0].merged);
    // Another over it, without them: nothing hides what arrives.
    let plain = read_html("<table><tr><td>a</td><td>b</td><td>c</td></tr></table>").unwrap();
    e.paste_table(&mut l, 0, at("B2"), &plain, true).unwrap();
    assert_eq!((l.sheets[0].merged.clone(), shown(&l, "C2")), (vec![r("E2:E3")], "b".into()));
    e.undo(&mut l, false);
    assert_eq!(l.sheets[0].merged.len(), 2);
    e.undo(&mut l, false);
    assert_eq!((l.sheets[0].merged.len(), shown(&l, "C2")), (0, was));
    e.undo(&mut l, true);
    assert_eq!(l.sheets[0].merged.len(), 2);
    // Only the values: no.
    let (mut l, mut e) = empty();
    e.paste_table(&mut l, 0, at("B2"), &p, false).unwrap();
    assert!(l.sheets[0].merged.is_empty());
    // One that is cut by what is pasted and would hide some of it comes apart; a table stays: the values go in all
    // the same.
    let (mut l, mut e) = empty();
    e.write(&mut l, 0, vec![(0, 0, "a".into()), (0, 4, "n".into()), (1, 4, "1".into())]).unwrap();
    e.merge(&mut l, 0, r("A1:A2")).unwrap();
    e.create_table(&mut l, 0, r("E1:E2"), true, None).unwrap();
    e.paste_table(&mut l, 0, at("A2"), &p, true).unwrap();
    assert_eq!((l.sheets[0].merged.clone(), shown(&l, "D2")), (vec![r("D2:D3")], "Total".into()));
    // Ours come and go whole.
    let (mut l, mut e) = empty();
    e.paste_table(&mut l, 0, (0, 0), &p, true).unwrap();
    let t = Table::copy(&l, &l.sheets[0], r("A1:D3"));
    assert_eq!(read_html(&t.html()).unwrap().merged, p.merged);
}
/// Nothing that is pasted stays hidden under a merged cell: it comes apart, and is back on undoing.
#[test]
fn what_is_pasted_is_not_hidden() {
    let r = |t: &str| Range::read(t).unwrap();
    let html = "<table><tr><td>1</td><td>2</td><td>3</td></tr><tr><td>4</td><td>5</td><td>6</td></tr><tr><td>7</td><td>8</td><td>9</td></tr></table>";
    let (p, tsv) = (read_html(html).unwrap(), "1\t2\t3\n4\t5\t6\n7\t8\t9");
    // Where it is merged, and what is left of it.
    for (there, left) in [("C1:E2", false), ("B2:E2", false), ("C3:F8", true), ("D1:E5", true), ("A3:A9", true), ("C2:C9", false), ("B2:C3", false)] {
        // With its look, only the values, as text, and copied from this workbook with formats and without.
        for way in 0..5 {
            let (mut l, mut e) = empty();
            let what = if way > 2 {
                e.paste_text(&mut l, 0, (20, 20), tsv).unwrap();
                Some(Editor::copy(&l, 0, Range { f0: 20, f1: 22, c0: 20, c1: 22 }, String::new(), false))
            } else {
                None
            };
            e.write(&mut l, 0, vec![(r(there).f0, r(there).c0, "Tit".into())]).unwrap();
            e.merge(&mut l, 0, r(there)).unwrap();
            let was = l.sheets[0].merged.clone();
            match (way, &what) {
                (0 | 1, _) => drop(e.paste_table(&mut l, 0, (0, 0), &p, way == 0).unwrap()),
                (_, Some(c)) => drop(e.paste(&mut l, 0, Range::single(0, 0), c, way == 4).unwrap()),
                _ => drop(e.paste_text(&mut l, 0, (0, 0), tsv).unwrap()),
            }
            let name = format!("{there} {way}");
            assert_eq!(l.sheets[0].merged == was, left, "{name}");
            for k in 0..9 {
                assert_eq!(shown(&l, &format!("{}{}", ["A", "B", "C"][k % 3], k / 3 + 1)), (k + 1).to_string(), "{name}");
            }
            e.undo(&mut l, false).unwrap();
            assert_eq!((l.sheets[0].merged.clone(), shown(&l, "A1")), (was, String::new()), "{name}: one step");
            e.undo(&mut l, true).unwrap();
            assert_eq!(shown(&l, "C2"), "6");
        }
    }
    // One cell in a merged one, alone or in all of it, leaves it; and so does what is empty.
    let (mut l, mut e) = empty();
    e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
    e.merge(&mut l, 0, r("B2:C3")).unwrap();
    let c = Editor::copy(&l, 0, r("A1"), String::new(), false);
    let there = |l: &Workbook| (l.sheets[0].merged.clone(), shown(l, "B2"));
    let whole = |t: &str| (vec![r("B2:C3")], t.to_string());
    e.paste(&mut l, 0, r("B2:C3"), &c, true).unwrap();
    assert_eq!(there(&l), whole("x"));
    e.paste(&mut l, 0, r("B2:C3"), &c, false).unwrap();
    assert_eq!(there(&l), whole("x"));
    e.paste_text(&mut l, 0, (1, 1), "solo").unwrap();
    assert_eq!(there(&l), whole("solo"));
    e.paste_text(&mut l, 0, (0, 1), "a\t\nb\t\t").unwrap();
    assert_eq!(there(&l), whole("b"));
}
/// Figures as pages write them are figures: with spaces between their thousands, the minus sign of printers and
/// dates with parts of a second.
#[test]
fn figures_of_a_page() {
    let page = "<table><tr><td>1&nbsp;234,50&nbsp;€</td><td>−12,5</td><td>&minus;3 %</td><td>2026-01-05 10:30:15.123</td><td>912&nbsp;345&nbsp;678</td><td>1&#8239;234,5</td></tr></table>";
    let text = "1\u{a0}234,50\u{a0}€\t−12,5\t−3 %\t2026-01-05 10:30:15.123\t912\u{a0}345\u{a0}678\t1\u{202f}234,5";
    for way in 0..2 {
        let (mut l, mut e) = empty();
        if way == 0 { e.paste_table(&mut l, 0, (0, 0), &read_html(page).unwrap(), true) } else { e.paste_text(&mut l, 0, (0, 0), text) }.unwrap();
        let seen: Vec<String> = ["A1", "B1", "C1", "D1", "F1"].iter().map(|c| shown(&l, c)).collect();
        assert_eq!(seen, ["1.234,50 €", "-12,5", "-3%", "05/01/2026 10:30:15,123", "1.234,50"], "{way}");
        let h = &l.sheets[0];
        let kinds: Vec<bool> = (0..6).map(|c| h.cell(0, c).unwrap().kind == crate::Kind::Num).collect();
        assert_eq!(kinds, [true, true, true, true, false, true], "{way}");
        // Written again as it is edited, it is the same.
        let (was, t) = (l.sheets[0].cell(0, 3).unwrap().datum, l.edit_text(&l.sheets[0], 0, 3));
        e.write(&mut l, 0, vec![(0, 3, t.clone())]).unwrap();
        assert!((f64::from_bits(was) - f64::from_bits(l.sheets[0].cell(0, 3).unwrap().datum)).abs() < 1e-9, "{t}");
        // Where texts go, as they came.
        e.style(&mut l, 0, Range::read("A3:F3").unwrap(), &|_, _| vec![crate::stylize::Restyle::Format("@".into())]).unwrap();
        if way == 0 { e.paste_table(&mut l, 0, (2, 0), &read_html(page).unwrap(), true) } else { e.paste_text(&mut l, 0, (2, 0), text) }.unwrap();
        assert_eq!(shown(&l, "B3"), "−12,5");
    }
}
#[test]
fn hostile_merged_cells() {
    // A title over a hundred columns is over those that there are.
    let p = read_html("<table><tr><td colspan=1000>t</td></tr><tr><td>a</td><td>b</td></tr></table>").unwrap();
    assert_eq!(p.merged, [Range::read("A1:B1").unwrap()]);
    // One that goes on from above is not covered.
    let p = read_html("<table><tr><td>a</td><td rowspan=2>b</td><td>c</td></tr><tr><td colspan=3>d</td></tr></table>").unwrap();
    assert_eq!(p.merged, [Range::read("B1:B2").unwrap()]);
    // The rows of a table do not reach the next one.
    let p = read_html_page("<table><tr><td rowspan=9>a</td><td>b</td></tr></table><p>x</p><table><tr><td colspan=2>c</td></tr><tr><td>d</td><td>e</td></tr></table>").unwrap();
    assert_eq!(p.merged, [Range::read("A3:B3").unwrap()]);
    let many = format!("<table>{}</table>", "<tr><td colspan=2>x</td><td>y</td></tr>".repeat(60_000));
    let p = quick("many merged cells", || read_html(&many)).unwrap();
    assert_eq!(p.merged.len(), MOST_MERGED);
    let (mut l, mut e) = empty();
    quick("pasting them", || e.paste_table(&mut l, 0, (0, 0), &p, true)).unwrap();
    let wide = format!("<table>{}</table>", "<tr><td colspan=1000 rowspan=1000>x</td></tr>");
    let p = read_html(&wide).unwrap();
    quick("a large one", || e.paste_table(&mut l, 0, (0, 0), &p, true)).unwrap();
    for h in ["<table><td colspan=0 rowspan=0>x", "<table><td colspan=-1 rowspan=x>x", "<table><tr><td rowspan=5><tr><tr>", "<table><td colspan=9>x</table><table><td rowspan=3>"] {
        let p = read_html_page(h).unwrap_or_default();
        let _ = e.paste_table(&mut l, 0, (0, 0), &p, true);
    }
}

/// Hundreds of thousands of rows copied in another workbook are more than 16 MB of page.
#[test]
fn a_long_table_arrives_whole() {
    let n = 230_000;
    let mut s = String::from("<table>");
    for k in 0..n {
        s += &format!("<tr><td sdval=\"{k}.25\" x:num=\"{k}.25\" style=\"text-align:right;\">{k},25</td></tr>");
    }
    assert!(s.len() > 17 << 20);
    let p = read_html_page(&s).unwrap();
    assert_eq!((p.rows.len(), p.cut), (n, false));
}

/// The colors that the style of a table gives go with what is copied of it, also in its empty cells.
#[test]
fn a_table_is_copied_with_its_style() {
    let (mut l, mut e) = empty();
    put(&mut e, &mut l, &[("A1", "Zona"), ("B1", "Real"), ("A2", "Norte"), ("A3", "Sur"), ("B3", "7")]);
    e.create_table(&mut l, 0, Range::read("A1:B3").unwrap(), true, Some("TableStyleMedium2")).unwrap();
    let t = Table::copy(&l, &l.sheets[0], Range::read("A1:B3").unwrap());
    let of = |f: usize, c: usize| &t.looks[t.rows[f][c].look as usize];
    assert_eq!((of(0, 0).fill, of(0, 0).color, of(0, 0).bold), (Some(0x4472C4), Some(0xFFFFFF), true));
    assert_eq!(of(1, 1).fill, of(1, 0).fill);
    assert!(of(1, 0).fill.is_some() && of(2, 0).fill.is_none());
    assert_eq!(Table::text_of(&l, &l.sheets[0], Range::read("A1:B3").unwrap()), t.tsv());
}

/// Between a workbook that counts its dates from 1900 and one from 1904 they came as bare numbers, four years away.
#[test]
fn dates_come_whole_from_a_workbook_that_counts_from_1904() {
    for (from, to) in [(false, false), (true, false), (false, true), (true, true)] {
        let ((mut l, mut e), (mut m, mut d)) = (empty(), empty());
        (l.f1904, m.f1904) = (from, to);
        put(&mut e, &mut l, &[("A1", "01/03/2026"), ("A2", "46082"), ("A3", "12:30"), ("A4", "0,5"), ("A5", "01/03/2026 12:00")]);
        // Its text says another day, or none.
        put(&mut e, &mut l, &[("B1", "16/03/2026")]);
        e.style(&mut l, 0, Range::read("B1").unwrap(), &|_, _| vec![Restyle::Format("mmmm yyyy".into())]).unwrap();
        let html = Table::copy(&l, &l.sheets[0], Range::read("A1:B5").unwrap()).html();
        assert!(html.contains("sdval=\"46082\""), "{html}");
        d.paste_table(&mut m, 0, (0, 0), &read_html(&html).unwrap(), true).unwrap();
        for c in ["A1", "A2", "A3", "A4", "A5"] {
            assert_eq!(shown(&m, c), shown(&l, c), "{c} {from} {to}");
        }
        for (c, day) in [(0, 46082.), (1, 46097.)] {
            assert_eq!(cell_value(&m, &m.sheets[0], 0, c), Value::Num(if to { day - 1462. } else { day }), "{c} {from} {to}");
        }
    }
}
