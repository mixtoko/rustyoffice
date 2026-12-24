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
    let k = e.insert_chart(&mut l, 0, range("A1:B5"), CHARTS.len()).unwrap();
    assert_eq!(of(&l, k).modern, Some(Modern::Waterfall { totals: vec![3], links: true }));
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
