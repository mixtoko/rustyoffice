//! The charts of Office 2016 in a workbook: made, changed, to the usual ones and back, and saved.
use crate::edit::{Axis2, Editor};
use crate::objects::{CHARTS, MODERN};
use crate::{Content, Range, Workbook};
use ooxml::chart::{modern, Chart, Group, Kind, Modern, Series};

fn book() -> (Workbook, Editor) {
    let mut q = crate::blank::template("Datos");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let t = [["Mes", "Ventas", "Gastos"], ["M1", "20", "6"], ["M2", "-30", "9"], ["M3", "40", "12"], ["M4", "50", "15"]];
    e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    (l, e)
}
fn of(l: &Workbook, k: usize) -> Chart {
    match &l.sheets[0].objects[k].content {
        Content::Chart(g) => (**g).clone(),
        _ => panic!(),
    }
}
fn saved(l: &Workbook, e: &mut Editor) -> Workbook {
    let b = e.bytes(l).unwrap();
    testdir::package::check("modern charts", &b);
    Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()
}
fn parts(l: &Workbook, e: &mut Editor) -> Vec<String> {
    let q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
    let mut v: Vec<String> = q.names().filter(|n| n.starts_with("xl/charts/")).map(String::from).collect();
    v.sort();
    v
}
fn range(s: &str) -> Range {
    Range::read(s).unwrap()
}

#[test]
fn each_kind_is_made_saved_and_undone() {
    for k in 0..MODERN.len() {
        let (mut l, mut e) = book();
        let n = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len() + k).unwrap();
        let g = of(&l, n);
        assert_eq!(g.modern.as_ref().map(modern::index_of), Some(k));
        let m = saved(&l, &mut e);
        assert_eq!(of(&m, n), g, "{}", MODERN[k]);
        let s = g.series().next().unwrap();
        assert_eq!((s.name.as_str(), s.refs[2].as_deref()), ("Ventas", Some("'Datos'!$B$2:$B$5")));
        assert_eq!(parts(&l, &mut e), ["xl/charts/chartex1.xml"]);
        e.undo(&mut l, false).unwrap();
        assert!(l.sheets[0].objects.is_empty() && parts(&l, &mut e).is_empty());
        e.undo(&mut l, true).unwrap();
        assert_eq!(of(&saved(&l, &mut e), n), g);
    }
}
#[test]
fn the_file_follows_its_cells() {
    let (mut l, mut e) = book();
    // The last month is one more step, until it is what the others add up to.
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len()).unwrap();
    assert_eq!(of(&l, k).modern, Some(Modern::Waterfall { totals: vec![], links: true }));
    e.undo(&mut l, false).unwrap();
    e.write(&mut l, 0, vec![(4, 1, "30".into())]).unwrap();
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len()).unwrap();
    assert_eq!(of(&l, k).modern, Some(Modern::Waterfall { totals: vec![3], links: true }));
    e.write(&mut l, 0, vec![(4, 1, "50".into())]).unwrap();
    e.write(&mut l, 0, vec![(0, 1, "Compras".into()), (1, 1, "77".into()), (2, 1, "".into()), (3, 0, "marzo".into())]).unwrap();
    let g = of(&saved(&l, &mut e), k);
    let s = g.series().next().unwrap();
    assert_eq!((s.name.as_str(), &s.values[..], s.categories[2].as_str()), ("Compras", &[Some(77.), None, Some(40.), Some(50.)][..], "marzo"));
    assert_eq!(l.drawn_chart(&of(&l, k), 0).series().next().unwrap().values, s.values);
    // Rows, sheets with another name and rows out of sight.
    e.insert(&mut l, 0, Axis2::Rows, 0, 2).unwrap();
    e.rename(&mut l, 0, "Otra & más").unwrap();
    let m = saved(&l, &mut e);
    let g = of(&m, k);
    let r = &g.series().next().unwrap().refs;
    assert_eq!((r[0].as_deref(), r[1].as_deref(), r[2].as_deref()), (Some("'Otra & más'!$B$3"), Some("'Otra & más'!$A$4:$A$7"), Some("'Otra & más'!$B$4:$B$7")));
    e.show_rows(&mut l, 0, true, &[(3, 3)], false).unwrap();
    let g = l.drawn_chart(&of(&l, k), 0);
    assert_eq!((g.series().next().unwrap().values.len(), &g.modern), (3, &Some(Modern::Waterfall { totals: vec![2], links: true })));
}
#[test]
fn to_the_usual_kinds_and_back() {
    let (mut l, mut e) = book();
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), 0).unwrap();
    let other = e.insert_chart(&mut l, 0, range("A1:C5"), 2).unwrap();
    let before = of(&l, k);
    let place = format!("{:?}", l.sheets[0].objects[k].anchor);
    let mut g = before.clone();
    g.title = Some("Caja <1>".into());
    ooxml::chart::preset::set_kind(&mut g, CHARTS.len());
    e.set_chart(&mut l, 0, k, &g).unwrap();
    assert_eq!(parts(&l, &mut e), ["xl/charts/chart2.xml", "xl/charts/chartex1.xml"]);
    let m = saved(&l, &mut e);
    assert!(of(&m, k).modern.is_some() && of(&m, other).modern.is_none());
    assert_eq!((of(&m, k).title.as_deref(), format!("{:?}", m.sheets[0].objects[k].anchor)), (Some("Caja <1>"), place));
    // One change in the same kind, that is not written from scratch.
    let mut g = of(&l, k);
    g.modern = Some(Modern::Waterfall { totals: vec![], links: false });
    e.set_chart(&mut l, 0, k, &g).unwrap();
    assert_eq!(of(&saved(&l, &mut e), k).modern, g.modern);
    // Back to columns.
    ooxml::chart::preset::set_kind(&mut g, 0);
    e.set_chart(&mut l, 0, k, &g).unwrap();
    let m = saved(&l, &mut e);
    let (a, b) = (of(&m, k), before.series().next().unwrap().clone());
    let s = a.series().next().unwrap();
    assert!(a.modern.is_none() && parts(&l, &mut e).iter().all(|p| !p.contains("chartex")), "{:?}", parts(&l, &mut e));
    assert_eq!((&s.values, &s.refs, &s.categories), (&b.values, &b.refs, &b.categories));
    for _ in 0..3 {
        e.undo(&mut l, false).unwrap();
    }
    assert_eq!(of(&l, k), before);
    assert_eq!(of(&saved(&l, &mut e), k), of(&l, k));
    e.undo(&mut l, true).unwrap();
    assert!(of(&saved(&l, &mut e), k).modern.is_some());
}
#[test]
fn copies() {
    let (mut l, mut e) = book();
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len() + 1).unwrap();
    let (_, part) = e.chart_source(&l, 0, k).unwrap();
    let n = e.copy_of_chart(&mut l, 0, (20, 1), (300., 200.), &part, Some("copia")).unwrap().unwrap();
    assert_eq!(of(&l, n).modern, Some(Modern::Funnel));
    let m = saved(&l, &mut e);
    assert_eq!(m.sheets[0].objects.len(), 2);
    assert_eq!(of(&m, n).series().next().unwrap().values, of(&l, k).series().next().unwrap().values);
    // The whole sheet, whose charts read its own cells.
    e.copy_sheet(&mut l, 0).unwrap();
    let m = saved(&l, &mut e);
    let g = m.sheets.iter().filter(|h| h.name != "Datos").flat_map(|h| &h.objects).find_map(|o| if let Content::Chart(g) = &o.content { Some(g.clone()) } else { None }).unwrap();
    assert!(g.modern.is_some() && !g.series().next().unwrap().refs[2].as_deref().unwrap().contains("'Datos'"), "{:?}", g.series().next().unwrap().refs);
    // With its data, in another workbook: as it looks, with the usual kinds.
    let (mut l2, mut e2) = book();
    let (n, name) = e2.paste_chart(&mut l2, 0, (8, 0), (300., 200.), &part, "Datos del gráfico", None).unwrap();
    let g = of(&saved(&l2, &mut e2), n);
    let s = g.series().nth(1).unwrap();
    assert!(g.modern.is_none() && s.refs[2].as_deref().unwrap().contains(&name), "{:?}", s.refs);
    assert_eq!(s.values, [20., 30., 40., 50.].map(Some));
}

/// Each pasted chart brings a sheet with its data: naming it does not read all the others again.
#[test]
fn many_big_charts_are_pasted_at_once() {
    let mut q = crate::blank::template("Hoja1");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let one = |k: usize| Series { name: format!("s{k}"), values: (0..3_000).map(|i| Some((i * k) as f64)).collect(), ..Default::default() };
    let g = Chart { groups: vec![Group { kind: Kind::Lines, series: (1..5).map(one).collect(), ..Default::default() }], ..Default::default() };
    let part = ooxml::chart::write::write(&g, None);
    let t = testdir::CpuTimer::start();
    for k in 0..12 {
        let (_, name) = e.paste_chart(&mut l, 0, (k, 0), (300., 200.), part.as_bytes(), "Datos", None).unwrap();
        assert_eq!(name, if k == 0 { "Datos".into() } else { format!("Datos {}", k + 1) });
    }
    assert!(t.elapsed().as_millis() < 2_500, "{:?}", t.elapsed());
}
fn opened(b: Vec<u8>) -> (Workbook, Editor) {
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}
/// As Excel writes it: hidden names say where the data is, and the charts keep none of it.
fn like_excel(b: Vec<u8>) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let names: Vec<String> = q.names().map(String::from).collect();
    let mut v: Vec<(String, Vec<u8>)> = names.into_iter().map(|n| { let b = q.part(&n).unwrap(); (n, b) }).collect();
    assert!(testdir::charts::like_excel(&mut v) > 0);
    v.into_iter().filter(|p| p.0.starts_with("xl/")).for_each(|(n, b)| q.set(&n, b));
    q.write().unwrap()
}
fn text(e: &mut Editor, l: &Workbook, part: &str) -> String {
    let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
    String::from_utf8(q.part(part).unwrap()).unwrap()
}
fn refs(g: &Chart) -> Vec<String> {
    g.series().flat_map(|s| s.refs.iter().flatten().cloned()).collect()
}
const WORKBOOK: &str = "xl/workbook.xml";
const PART: &str = "xl/charts/chartex1.xml";

#[test]
fn the_names_of_excel_are_followed() {
    let (mut l, mut e) = book();
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len()).unwrap();
    let was = of(&l, k);
    let (mut l, mut e) = opened(like_excel(e.bytes(&l).unwrap()));
    assert!(text(&mut e, &l, PART).contains("_xlchart.v1.") && l.names.len() == 3);
    let g = of(&l, k);
    assert_eq!(refs(&g), refs(&was));
    assert_eq!(l.drawn_chart(&g, 0).series().next().unwrap().values, was.series().next().unwrap().values);
    assert!(crate::names::visible(&l).is_empty());
    // As it came if nothing of it is touched, and with its names if something is.
    let mut new = g.clone();
    new.title = Some("Título".into());
    e.set_chart(&mut l, 0, k, &new).unwrap();
    assert_eq!(refs(&of(&l, k)), refs(&was));
    let p = text(&mut e, &l, PART);
    assert!(p.contains("Título") && !p.contains("Datos'!") && p.matches("_xlchart.v1.").count() == 3, "{p}");
    // The names go where the rows go, and so does the chart, open or closed.
    e.insert(&mut l, 0, Axis2::Rows, 0, 2).unwrap();
    e.rename(&mut l, 0, "Otra & más").unwrap();
    let now = ["'Otra & más'!$B$3", "'Otra & más'!$A$4:$A$7", "'Otra & más'!$B$4:$B$7"];
    for g in [of(&l, k), of(&saved(&l, &mut e), k)] {
        let mut r = refs(&g);
        r.sort();
        let mut now = now.to_vec();
        now.sort();
        assert_eq!(r, now);
        assert_eq!(l.drawn_chart(&g, 0).series().next().unwrap().values[1], Some(-30.));
    }
    // Another range is written as it is, and nobody needs the old name.
    let mut g = of(&l, k);
    g.groups[0].series[0].refs[2] = Some("'Otra & más'!$C$4:$C$7".into());
    e.set_chart(&mut l, 0, k, &g).unwrap();
    assert_eq!(l.drawn_chart(&of(&l, k), 0).series().next().unwrap().values[0], Some(6.));
    let w = text(&mut e, &l, WORKBOOK);
    assert_eq!(w.matches("<definedName ").count(), 2, "{w}");
    e.undo(&mut l, false).unwrap();
    assert_eq!(text(&mut e, &l, WORKBOOK).matches("<definedName ").count(), 3);
    // As a usual one, no name is left; undoing it, they are all there.
    let mut usual = of(&l, k);
    ooxml::chart::preset::set_kind(&mut usual, 0);
    e.set_chart(&mut l, 0, k, &usual).unwrap();
    let w = text(&mut e, &l, WORKBOOK);
    assert!(!w.contains("_xlchart") && !w.contains("definedNames"), "{w}");
    assert!(of(&saved(&l, &mut e), k).modern.is_none());
    e.undo(&mut l, false).unwrap();
    assert_eq!(text(&mut e, &l, WORKBOOK).matches("<definedName ").count(), 3);
    assert_eq!(l.drawn_chart(&of(&saved(&l, &mut e), k), 0).series().next().unwrap().values[1], Some(-30.));
}
#[test]
fn a_copy_of_the_sheet_reads_its_own_cells() {
    let (mut l, mut e) = book();
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len() + 1).unwrap();
    let (mut l, mut e) = opened(like_excel(e.bytes(&l).unwrap()));
    e.copy_sheet(&mut l, 0).unwrap();
    let copy = l.sheets.iter().position(|h| h.name != "Datos").unwrap();
    let name = l.sheets[copy].name.clone();
    let m = saved(&l, &mut e);
    for l in [&l, &m] {
        for (i, h) in l.sheets.iter().enumerate() {
            let Content::Chart(g) = &h.objects[k].content else { panic!() };
            let n = if i == copy { &name } else { "Datos" };
            assert!(refs(g).len() == 3 && refs(g).iter().all(|r| r.contains(&format!("{n}'!"))), "{n}: {:?}", refs(g));
        }
    }
    // Without its cells it is still there, with what is left to see.
    let gone = if copy == 0 { 1 } else { 0 };
    e.remove_sheet(&mut l, gone).unwrap();
    assert_eq!(saved(&l, &mut e).sheets[0].objects.len(), 1);
}
/// The frame of the first sheet once more, in it or in the drawing of the other one, that had nothing.
fn twice(b: Vec<u8>, other: bool) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let read = |q: &mut ooxml::Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let d = "xl/drawings/drawing1.xml";
    let s = read(&mut q, d);
    let (i, j) = (s.find("<xdr:oneCellAnchor").unwrap(), s.rfind("</xdr:wsDr>").unwrap());
    if !other {
        q.set(d, format!("{}{}{}", &s[..j], &s[i..j], &s[j..]).into_bytes());
        return q.write().unwrap();
    }
    assert!(q.exists("xl/drawings/drawing2.xml"));
    q.set("xl/drawings/drawing2.xml", s.clone().into_bytes());
    let r = read(&mut q, "xl/drawings/_rels/drawing1.xml.rels");
    q.set("xl/drawings/_rels/drawing2.xml.rels", r.into_bytes());
    q.write().unwrap()
}
#[test]
fn two_frames_with_the_same_part() {
    for (kind, to) in [(CHARTS.len(), CHARTS.len() + 1), (CHARTS.len(), 0), (0, CHARTS.len()), (0, 2)] {
        for other in [false, true] {
            let (mut l, mut e) = book();
            e.insert_chart(&mut l, 0, range("A1:B5"), kind).unwrap();
            if other {
                e.add_sheet(&mut l, 0).unwrap();
                e.write(&mut l, 1, vec![(0, 0, "a".into()), (0, 1, "3".into())]).unwrap();
                let x = e.insert_chart(&mut l, 1, range("A1:B1"), 0).unwrap();
                e.remove_object(&mut l, 1, x).unwrap();
            }
            let (mut l, mut e) = opened(twice(e.bytes(&l).unwrap(), other));
            let all = |l: &Workbook| -> Vec<Chart> { l.sheets.iter().flat_map(|h| &h.objects).filter_map(|o| if let Content::Chart(g) = &o.content { Some((**g).clone()) } else { None }).collect() };
            let was = all(&l);
            assert_eq!((was.len(), was[0] == was[1]), (2, true), "{kind} {other}");
            let mut g = was[1].clone();
            ooxml::chart::preset::set_kind(&mut g, to);
            (g.title, g.title_ref) = (Some("Otro".into()), None);
            let (i, k) = if other { (1, 0) } else { (0, 1) };
            e.set_chart(&mut l, i, k, &g).unwrap();
            for v in [all(&l), all(&saved(&l, &mut e))] {
                assert_eq!(v.len(), 2, "{kind} {to} {other}");
                assert_eq!(v[0], was[0], "{kind} {to} {other}");
                assert_eq!((v[1].title.as_deref(), ooxml::chart::preset::kind_of(&v[1])), (Some("Otro"), to), "{kind} {to} {other}");
            }
            assert_eq!(parts(&l, &mut e).iter().filter(|p| !p.contains("rels")).count(), 2);
            // The other one too: the old part is of nobody, or it is the one that changes.
            let mut g = was[0].clone();
            ooxml::chart::preset::set_kind(&mut g, to);
            e.set_chart(&mut l, 0, 0, &g).unwrap();
            assert_eq!(all(&saved(&l, &mut e)).iter().map(ooxml::chart::preset::kind_of).collect::<Vec<_>>(), [to, to]);
            assert_eq!(parts(&l, &mut e).iter().filter(|p| !p.contains("rels")).count(), 2);
            e.undo(&mut l, false).unwrap();
            e.undo(&mut l, false).unwrap();
            assert_eq!(all(&l), was);
            assert_eq!(all(&saved(&l, &mut e)), was);
            assert_eq!(parts(&l, &mut e).iter().filter(|p| !p.contains("rels")).count(), 1);
        }
    }
}
/// The copy of a sheet has one chart where there was one, however many frames show it.
#[test]
fn the_copy_of_a_sheet_shares_what_was_shared() {
    for kind in [0, CHARTS.len()] {
        let (mut l, mut e) = book();
        e.insert_chart(&mut l, 0, range("A1:B5"), kind).unwrap();
        let (mut l, mut e) = opened(twice(e.bytes(&l).unwrap(), false));
        let all = |l: &Workbook, i: usize| -> Vec<Chart> { l.sheets[i].objects.iter().filter_map(|o| if let Content::Chart(g) = &o.content { Some((**g).clone()) } else { None }).collect() };
        let was = all(&l, 0);
        let k = e.copy_sheet(&mut l, 0).unwrap().0;
        let count = |l: &Workbook, e: &mut Editor| parts(l, e).iter().filter(|p| !p.contains("rels")).count();
        assert_eq!((all(&l, k).len(), count(&l, &mut e)), (2, 2), "{kind}");
        // One of the copy changes, and one goes: the rest stay.
        let copied = all(&l, k);
        let mut g = copied[1].clone();
        (g.title, g.title_ref) = (Some("Otro".into()), None);
        e.set_chart(&mut l, k, 1, &g).unwrap();
        let n = saved(&l, &mut e);
        assert_eq!((all(&n, 0), all(&n, k)[0].clone()), (was.clone(), copied[0].clone()), "{kind}");
        assert_eq!((all(&n, k)[1].title.as_deref(), count(&l, &mut e)), (Some("Otro"), 3), "{kind}");
        e.undo(&mut l, false).unwrap();
        e.remove_object(&mut l, k, 1).unwrap();
        let n = saved(&l, &mut e);
        assert_eq!((all(&n, 0), all(&n, k)), (was, vec![copied[0].clone()]), "{kind}");
    }
}
#[test]
fn a_description_for_who_does_not_see_it() {
    let (mut l, mut e) = book();
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len()).unwrap();
    assert!(e.check_accessibility(&l, "x").iter().any(|i| i.problem == accessibility::Problem::NoAltText));
    e.set_description(&mut l, 0, k, "Lo que \"queda\"").unwrap();
    assert_eq!(e.description(&l, 0, k).as_deref(), Some("Lo que \"queda\""));
    assert!(!e.check_accessibility(&l, "x").iter().any(|i| i.problem == accessibility::Problem::NoAltText));
    let (m, mut f) = opened(e.bytes(&l).unwrap());
    assert_eq!(f.description(&m, 0, k).as_deref(), Some("Lo que \"queda\""));
}
#[test]
fn rows_that_say_it_are_followed_too() {
    let (mut l, mut e) = book();
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len()).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let s = String::from_utf8(q.part(PART).unwrap()).unwrap();
    q.set(PART, s.replace("<cx:f>", "<cx:f dir=\"row\">").into_bytes());
    let (mut l, mut e) = opened(q.write().unwrap());
    e.write(&mut l, 0, vec![(1, 1, "77".into())]).unwrap();
    assert!(text(&mut e, &l, PART).contains(">77<"));
    assert_eq!(of(&saved(&l, &mut e), k).series().next().unwrap().values[0], Some(77.));
}

/// `n` sheets with a chart of 2016 each, with the names of Excel.
fn many_sheets(n: usize) -> Vec<u8> {
    let (mut l, mut e) = book();
    e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len()).unwrap();
    let mut q = ooxml::Package::from_bytes(like_excel(e.bytes(&l).unwrap())).unwrap();
    let text = |q: &mut ooxml::Package, p: &str| String::from_utf8(q.part(p).unwrap()).unwrap();
    let own = ["xl/worksheets/sheet1.xml", "xl/worksheets/_rels/sheet1.xml.rels", "xl/drawings/drawing1.xml", "xl/drawings/_rels/drawing1.xml.rels", "xl/charts/chartEx1.xml"].map(|p| (p, text(&mut q, p)));
    let [mut book, mut rels, mut types] = ["xl/workbook.xml", "xl/_rels/workbook.xml.rels", "[Content_Types].xml"].map(|p| text(&mut q, p));
    let names = book[book.find("<definedName ").unwrap()..book.find("</definedNames>").unwrap()].to_string();
    let count = names.matches("<definedName ").count();
    let types_of = |p: &str| {
        let i = types.find(&format!("<Override PartName=\"/{p}\"")).unwrap();
        types[i..i + types[i..].find("/>").unwrap() + 2].to_string()
    };
    let each = [types_of(own[0].0), types_of(own[2].0), types_of(own[4].0)].concat();
    let (mut sheets, mut more, mut links, mut said) = (String::new(), String::new(), String::new(), String::new());
    for k in 2..=n {
        let numbered = |s: &str| s.replace("sheet1.xml", &format!("sheet{k}.xml")).replace("drawing1.xml", &format!("drawing{k}.xml")).replace("chartEx1.xml", &format!("chartEx{k}.xml"));
        // From the last one, as the new numbers have old ones in them.
        let renamed = |s: &str| (0..count).rev().fold(s.to_string(), |s, i| s.replace(&format!("_xlchart.v1.{i}<"), &format!("_xlchart.v1.{}<", k * count + i)).replace(&format!("_xlchart.v1.{i}\""), &format!("_xlchart.v1.{}\"", k * count + i)));
        for (p, s) in &own {
            q.set(&numbered(p), renamed(&numbered(s)).into_bytes());
        }
        sheets += &format!("<sheet name=\"H{k}\" sheetId=\"{}\" r:id=\"rIdH{k}\"/>", k + 100);
        links += &format!("<Relationship Id=\"rIdH{k}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{k}.xml\"/>");
        more += &renamed(&names).replace("Datos", &format!("H{k}"));
        said += &numbered(&each);
    }
    book = book.replace("</sheets>", &(sheets + "</sheets>")).replace("</definedNames>", &(more + "</definedNames>"));
    rels = rels.replace("</Relationships>", &(links + "</Relationships>"));
    types = types.replace("</Types>", &(said + "</Types>"));
    for (p, s) in [("xl/workbook.xml", book), ("xl/_rels/workbook.xml.rels", rels), ("[Content_Types].xml", types)] {
        q.set(p, s.into_bytes());
    }
    q.write().unwrap()
}
/// Each chart looked for its names in the drawings of all the sheets.
#[test]
fn a_chart_in_each_of_many_sheets() {
    let (mut l, mut e) = opened(many_sheets(400));
    let reference = |h: &crate::Sheet| match &h.objects[0].content {
        Content::Chart(g) => g.series().next().unwrap().refs[2].clone().unwrap(),
        _ => panic!(),
    };
    assert_eq!((l.sheets.len(), reference(&l.sheets[399])), (400, "'H400'!$B$2:$B$5".to_string()));
    let mut g = of(&l, 0);
    g.title = Some("Otro".into());
    e.set_chart(&mut l, 0, 0, &g).unwrap();
    // The names of one that goes, and only those, are not in the file.
    let names = l.names.iter().count();
    e.remove_object(&mut l, 7, 0).unwrap();
    let t = testdir::CpuTimer::start();
    let b = e.file(&l).unwrap();
    let time = t.elapsed();
    testdir::package::check("many charts", &b);
    let n = Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(n.names.iter().count(), names - names / 400);
    assert!(n.sheets.iter().enumerate().all(|(i, h)| if i == 7 { h.objects.is_empty() } else { reference(h) == reference(&l.sheets[i]) }));
    assert_eq!(of(&n, 0).title.as_deref(), Some("Otro"));
    // It took more than 900 here, and the machines that test it are slower.
    assert!(time.as_millis() < 800, "{time:?}");
}
/// Moving the rows of a sheet does not read again the charts that do not see them.
#[test]
fn charts_that_stay_are_not_read_again() {
    let (mut l, mut e) = book();
    e.insert_chart(&mut l, 0, range("A1:B5"), 0).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.write(&mut l, 1, vec![(0, 0, "a".into()), (0, 1, "3".into()), (1, 0, "b".into()), (1, 1, "4".into())]).unwrap();
    e.insert_chart(&mut l, 1, range("A1:B2"), 0).unwrap();
    let (mut l, mut e) = opened(e.bytes(&l).unwrap());
    let shown = |l: &Workbook, i: usize| match &l.sheets[i].objects[0].content {
        Content::Chart(g) => g.clone(),
        _ => panic!(),
    };
    let rows = crate::edit::Axis2::Rows;
    e.insert(&mut l, 0, rows, 0, 1).unwrap();
    let (first, second) = (shown(&l, 0), shown(&l, 1));
    e.insert(&mut l, 0, rows, 0, 1).unwrap();
    assert!(std::sync::Arc::ptr_eq(&second, &shown(&l, 1)) && !std::sync::Arc::ptr_eq(&first, &shown(&l, 0)));
    assert_eq!(shown(&l, 0).series().next().unwrap().refs[2].as_deref(), Some("'Datos'!$B$4:$B$7"));
    // One that is changed, and then not, is what it is each time.
    let mut g = (*second).clone();
    g.title = Some("Otro".into());
    e.set_chart(&mut l, 1, 0, &g).unwrap();
    e.insert(&mut l, 0, rows, 0, 1).unwrap();
    assert_eq!(shown(&l, 1).title.as_deref(), Some("Otro"));
    e.undo(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    e.insert(&mut l, 0, rows, 0, 1).unwrap();
    assert_eq!(shown(&l, 1).title, second.title);
}

/// Cells with dates put the points on their day, also when some are hidden or change.
#[test]
fn categories_that_are_dates() {
    let (mut l, mut e) = book();
    e.write(&mut l, 0, vec![(1, 0, "01/02/2025".into()), (2, 0, "03/02/2025".into()), (3, 0, "10/02/2025".into()), (4, 0, "11/02/2025".into())]).unwrap();
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), 0).unwrap();
    let days = |g: &Chart| g.dates().map(|s| s.dates.iter().flatten().map(|d| *d as i64).collect::<Vec<_>>());
    let first = days(&of(&l, k)).unwrap();
    assert_eq!(first.iter().map(|d| d - first[0]).collect::<Vec<_>>(), [0, 2, 9, 10]);
    let m = saved(&l, &mut e);
    assert_eq!(days(&of(&m, k)), Some(first.clone()));
    // A cell that changes.
    e.write(&mut l, 0, vec![(4, 0, "13/02/2025".into())]).unwrap();
    assert_eq!(days(&l.drawn_chart(&of(&l, k), 0)).unwrap()[3], first[0] + 12);
    // A hidden one is not drawn, and the rest stay on their day.
    e.show_rows(&mut l, 0, true, &[(2, 2)], false).unwrap();
    assert_eq!(days(&l.drawn_chart(&of(&l, k), 0)).unwrap(), [first[0], first[2], first[0] + 12]);
    e.show_rows(&mut l, 0, false, &[(2, 2)], false).unwrap();
    // As texts, and back.
    let mut g = of(&l, k);
    g.x.time.how = ooxml::chart::How::Texts;
    e.set_chart(&mut l, 0, k, &g).unwrap();
    assert_eq!(days(&of(&saved(&l, &mut e), k)), None);
    e.undo(&mut l, false).unwrap();
    assert!(days(&of(&l, k)).is_some());
    // What is not a date in any of them makes them names.
    e.write(&mut l, 0, vec![(2, 0, "Total".into())]).unwrap();
    assert_eq!(days(&l.drawn_chart(&of(&l, k), 0)), None);
}
