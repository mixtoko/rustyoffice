use super::*;
use crate::pivot::tests::workbook;
use crate::pivot::{Data, Function};
use crate::{Range, Target};
use ooxml::Package;

const BANK: &[&str] = &["Fecha;Zona;Importe", "05/11/2025;Norte;10", "20/12/2025;Sur;20", "03/01/2026;Norte;30", "31/03/2026;Sur;40", "01/04/2026;Norte;50"];

/// A pivot table by zone at F1 with a timeline of the dates.
fn bank() -> (Workbook, Editor) {
    let (mut l, mut e) = workbook(BANK);
    let mut d = Definition::fresh(0, Range::read("A1:C6").unwrap());
    d.rows = vec![1];
    d.values = vec![Data::new(2, Function::Sum)];
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    assert_eq!(l.date_fields(&d), [0]);
    assert!(e.insert_timelines(&mut l, 0, 0, &[1]).is_err());
    assert_eq!(e.insert_timelines(&mut l, 0, 0, &[0]).unwrap(), (0, vec![0]));
    (l, e)
}
fn reread(l: &Workbook, e: &mut Editor) -> (Workbook, Editor, Package) {
    let b = e.bytes(l).unwrap();
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (m, Editor::from_package(Package::from_bytes(b).unwrap()).unwrap(), q)
}
/// The steps: chosen in capitals, without data in brackets.
fn line(l: &Workbook) -> String {
    let (v, missing) = l.slicer(0, 0).unwrap().periods();
    assert!(!missing);
    let one = |p: &Period| {
        let t = if p.selected { p.label.to_uppercase() } else { p.label.to_lowercase() };
        let t = if p.data { t } else { format!("({t})") };
        p.above.as_ref().map_or(t.clone(), |a| format!("{a}:{t}"))
    };
    v.iter().map(one).collect::<Vec<_>>().join(" ")
}
fn totals(l: &Workbook) -> Vec<String> {
    (1..8).map(|f| (l.visible(&l.sheets[0], f, 5), l.visible(&l.sheets[0], f, 6))).take_while(|x| !x.0.is_empty()).map(|x| format!("{} {}", x.0, x.1)).collect()
}

#[test]
fn days_and_steps() {
    for (n, y, m, d) in [(1, 1900, 1, 1), (60 + 1, 1900, 3, 1), (45_658, 2025, 1, 1), (LAST, 9999, 12, 31)] {
        assert_eq!(day(y, m, d), n);
    }
    assert_eq!((step(Level::Quarters, day(2025, 12, 20)), step(Level::Months, day(2024, 2, 29))), ((day(2025, 10, 1), day(2026, 1, 1)), (day(2024, 2, 1), day(2024, 3, 1))));
    assert_eq!((iso_time(45_658.5), from_iso("2025-01-01T12:00:00")), ("2025-01-01T12:00:00".into(), Some(45_658)));
}

#[test]
fn a_pivot_table_filtered_by_dates() {
    let (mut l, mut e) = bank();
    assert_eq!(l.slicer(0, 0).unwrap().span_text(), "Todos los periodos");
    e.time_level(&mut l, 0, 0, Level::Quarters).unwrap();
    assert_eq!(line(&l), "2025:(T1) (T2) (T3) T4 2026:T1 T2 (T3) (T4)");
    let quarter = |l: &Workbook, k: usize| l.slicer(0, 0).unwrap().periods().0[k].span;
    let s = quarter(&l, 4);
    e.choose_span(&mut l, 0, 0, Some(s), false).unwrap();
    assert_eq!((line(&l).as_str(), totals(&l)), ("2025:(t1) (t2) (t3) t4 2026:T1 t2 (t3) (t4)", vec!["Norte 30".to_string(), "Sur 40".into(), "Total general 70".into()]));
    // Up to another one, and back.
    let s = quarter(&l, 5);
    e.choose_span(&mut l, 0, 0, Some(s), true).unwrap();
    assert_eq!((l.slicer(0, 0).unwrap().span_text().as_str(), totals(&l)[0].as_str()), ("T1 2026 – T2 2026", "Norte 80"));
    e.undo(&mut l, false).unwrap();
    assert_eq!((l.slicer(0, 0).unwrap().span_text().as_str(), totals(&l)[0].as_str()), ("T1 2026", "Norte 30"));
    // The file has it all, and opened again it goes on.
    let (mut m, mut f, mut q) = reread(&l, &mut e);
    assert_eq!((line(&m), totals(&m), m.slicer(0, 0)), (line(&l), totals(&l), l.slicer(0, 0)));
    let part = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
    let cache = part(&mut q, "xl/timelineCaches/timelineCache1.xml");
    assert!(cache.contains("<selection startDate=\"2026-01-01T00:00:00\" endDate=\"2026-03-31T00:00:00\"/><bounds startDate=\"2025-01-01T00:00:00\" endDate=\"2027-01-01T00:00:00\"/>"), "{cache}");
    let pivot = part(&mut q, "xl/pivotTables/pivotTable1.xml");
    assert!(pivot.contains("type=\"dateBetween\"") && pivot.contains("val=\"46112\""), "{pivot}");
    let shared = part(&mut q, "xl/pivotCache/pivotCacheDefinition1.xml");
    assert!(shared.contains("containsDate=\"1\"") && shared.contains("<d v=\"2026-01-03T00:00:00\"/>"), "{shared}");
    // A date that arrives inside of the span is counted, and one outside of it is not.
    f.write(&mut m, 0, vec![(1, 0, "02/02/2026".into()), (4, 0, "09/09/2026".into())]).unwrap();
    f.refresh_pivot(&mut m, 0, 0).unwrap();
    assert_eq!(totals(&m), ["Norte 40", "Total general 40"]);
    // Everything again, and nothing of the filter is left.
    f.choose_span(&mut m, 0, 0, None, false).unwrap();
    assert_eq!(totals(&m), ["Norte 90", "Sur 60", "Total general 150"]);
    let (_, _, mut q) = reread(&m, &mut f);
    assert!(!part(&mut q, "xl/pivotTables/pivotTable1.xml").contains("<filter"));
}

/// What another program left filtered, or the pivot table itself, is said as it is.
#[test]
fn a_period_that_the_timeline_did_not_choose() {
    let (mut l, mut e) = bank();
    let mut d = e.read_pivot(&l, 0, 0).unwrap();
    let days: Vec<(String, i64)> = d.days(&l, 0).0.iter().filter_map(|x| Some((x.0.key(), day_of(&x.0.key())?))).collect();
    let mut only = |l: &mut Workbook, e: &mut Editor, keep: &dyn Fn(i64) -> bool| {
        d.hidden.insert(0, days.iter().filter(|x| !keep(x.1)).map(|x| x.0.clone()).collect());
        e.change_pivot(l, 0, 0, &d).unwrap();
        e.time_level(l, 0, 0, Level::Quarters).unwrap();
        l.slicer(0, 0).unwrap().span_text()
    };
    assert_eq!(only(&mut l, &mut e, &|x| (day(2026, 1, 1)..day(2026, 4, 1)).contains(&x)), "T1 2026");
    let first = days.iter().map(|x| x.1).filter(|x| *x >= day(2026, 1, 1)).min().unwrap();
    assert_eq!(only(&mut l, &mut e, &|x| x == first), "(Varios elementos)");
}

/// Its field filtered from the pivot table itself is no longer a span; without the pivot table, or
/// taken away, nothing of the timeline is left in the file.
#[test]
fn a_timeline_and_its_pivot_table() {
    let (mut l, mut e) = bank();
    let s = l.slicer(0, 0).unwrap().periods().0[12].span;
    e.choose_span(&mut l, 0, 0, Some(s), false).unwrap();
    let mut d = e.read_pivot(&l, 0, 0).unwrap();
    assert_eq!(d.hidden[&0].len(), 4);
    let first = d.hidden[&0].first().unwrap().clone();
    d.hidden.get_mut(&0).unwrap().remove(&first);
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert_eq!(l.slicer(0, 0).unwrap().time.as_ref().unwrap().span, None);
    let (m, ..) = reread(&l, &mut e);
    assert_eq!((totals(&m), line(&m)), (totals(&l), line(&l)));
    // A title and a style of its own.
    let new = Settings { caption: "Cuándo".into(), style: Some("TimeSlicerStyleDark3".into()), ..Settings::of(l.slicer(0, 0).unwrap()) };
    e.change_slicer(&mut l, 0, 0, &new).unwrap();
    let (m, _, _) = reread(&l, &mut e);
    assert_eq!(Settings::of(m.slicer(0, 0).unwrap()), new);
    for whole in [false, true] {
        let (mut l, mut e) = (l.clone(), Editor::new(e.bytes(&l).unwrap(), false).unwrap());
        if whole { e.remove_pivot(&mut l, 0, 0).unwrap() } else { e.remove_object(&mut l, 0, 0).unwrap() };
        let (m, _, q) = reread(&l, &mut e);
        assert!(m.sheets[0].objects.is_empty() && m.names.is_empty());
        assert!(!q.names().any(|n| n.contains("timeline")), "{:?}", q.names().collect::<Vec<_>>());
    }
}

/// A style made from a colour, on a slicer of a table: read again as it was written.
#[test]
fn a_slicer_style_of_its_own() {
    let (mut l, mut e) = workbook(&["Zona;Importe", "Norte;1", "Sur;2"]);
    e.create_table(&mut l, 0, Range::read("A1:B3").unwrap(), true, None).unwrap();
    e.insert_slicers(&mut l, &crate::Of::Table { sheet: 0, table: 0, columns: vec![0, 1] }).unwrap();
    for (o, color) in [(0, 0x7030A0), (1, 0xFFE699)] {
        let s = Settings { columns: 2, ..Settings::of(l.slicer(0, o).unwrap()) };
        e.paint_slicer(&mut l, 0, o, &s, "Mi estilo", color).unwrap();
    }
    testdir::package::check("slicer styles", &e.bytes(&l).unwrap());
    let (mut m, mut f, _) = reread(&l, &mut e);
    for l in [&l, &m] {
        assert_eq!((l.slicer(0, 0).unwrap().style.as_deref(), l.slicer(0, 1).unwrap().style.as_deref(), l.slicer(0, 0).unwrap().columns), (Some("Mi estilo 1"), Some("Mi estilo 2"), 2));
        let v = &l.styles.slicer_styles;
        assert_eq!(v.len(), 2);
        let on = |k: usize| v[k].on.as_ref().map(|d| (d.fill, d.color)).unwrap();
        assert_eq!((on(0), on(1)), ((Some(0x7030A0), Some(0xFFFFFF)), (Some(0xFFE699), Some(0x202020))));
        assert!(v[1].header.as_ref().unwrap().bold == Some(true) && v[1].off.as_ref().unwrap().fill == Some(0xFFFFFF) && v[1].whole.as_ref().unwrap().border.is_some());
    }
    e.undo(&mut l, false).unwrap();
    assert_eq!((l.styles.slicer_styles.len(), l.slicer(0, 1).unwrap().style.clone()), (1, None));
    // Other changes of format leave them alone.
    f.filter_table_color(&mut m, 0, 0, 0, true, Some(0xFF0000)).unwrap();
    assert_eq!(reread(&m, &mut f).0.styles.slicer_styles.len(), 2);
}

/// Subtotals, merged cells, an axis with everything, slicers and a timeline, to open in other programs:
/// `SAMPLE=file.xlsx cargo test -p spreadsheet sample_for_other_apps -- --ignored`.
#[test]
#[ignore = "it writes a file to look at"]
fn sample_for_other_apps() {
    let (mut l, mut e) = bank();
    let s = l.slicer(0, 0).unwrap().periods().0[12].span;
    e.choose_span(&mut l, 0, 0, Some((s.0, s.1 + 60)), false).unwrap();
    e.write(&mut l, 0, ["Zona;Importe", "Norte;1", "Sur;2", "Este;3", "Sur;4"].iter().enumerate().flat_map(|(f, t)| t.split(';').enumerate().map(move |(c, x)| (20 + f as u32, c as u32, x.to_string()))).collect()).unwrap();
    e.create_table(&mut l, 0, Range::read("A21:B25").unwrap(), true, None).unwrap();
    let (_, v) = e.insert_slicers(&mut l, &crate::Of::Table { sheet: 0, table: 0, columns: vec![0, 1] }).unwrap();
    let now = Settings::of(l.slicer(0, v[0]).unwrap());
    e.paint_slicer(&mut l, 0, v[0], &now, "Mi estilo", 0x7030A0).unwrap();
    e.choose_slicer(&mut l, 0, v[0], 2, false).unwrap();
    // The list with subtotals, on a sheet of its own.
    let i = e.add_sheet(&mut l, 0).unwrap();
    e.write(&mut l, i, ["Zona;Mes;Ventas", "Sur;1;100", "Norte;1;20", "Sur;2;3000", "Norte;2;45"].iter().enumerate().flat_map(|(f, t)| t.split(';').enumerate().map(move |(c, x)| (f as u32, c as u32, x.to_string()))).collect()).unwrap();
    e.subtotals(&mut l, i, &crate::subtotals::Subtotals { range: Range::read("A1:C5").unwrap(), by: 0, function: 9, columns: vec![2], sort: true, breaks: false, more: vec![] }).unwrap();
    e.write(&mut l, i, vec![(0, 5, "Junto".into()), (0, 6, "separado".into()), (1, 5, "abajo".into())]).unwrap();
    e.merge_keeping(&mut l, i, Range::read("F1:G2").unwrap(), crate::merging::Keep::Joined).unwrap();
    let k = e.insert_chart(&mut l, i, Range::read("B1:C3").unwrap(), 0).unwrap();
    let Content::Chart(g) = l.sheets[i].objects[k].content.clone() else { panic!() };
    let mut g = (*g).clone();
    g.y = ooxml::chart::Axis { title: Some("Euros".into()), min: Some(1.), max: Some(10_000.), log: Some(10.), reversed: true, minor_grid: true, grid: true, ..g.y };
    g.x = ooxml::chart::Axis { title: Some("Meses".into()), at_end: true, ..g.x };
    e.set_chart(&mut l, i, k, &g).unwrap();
    std::fs::write(std::env::var("SAMPLE").unwrap(), e.bytes(&l).unwrap()).unwrap();
}

/// The state of the timeline, the filter of the pivot table and its hidden items say the same.
#[test]
fn the_three_parts_of_a_filter_agree() {
    let (mut l, mut e) = bank();
    // Another filter was there first.
    edit(&mut e.package, "xl/pivotTables/pivotTable1.xml", |a| {
        write_filters(a, &[(2, Some((1, 9)))]);
        Ok(())
    })
    .unwrap();
    let s = l.slicer(0, 0).unwrap().periods().0[12].span;
    e.choose_span(&mut l, 0, 0, Some(s), false).unwrap();
    let parts = |l: &Workbook, e: &mut Editor| {
        let b = e.bytes(l).unwrap();
        testdir::package::check("a timeline", &b);
        let mut q = Package::from_bytes(b).unwrap();
        (q.xml("xl/timelineCaches/timelineCache1.xml").unwrap(), q.xml("xl/pivotTables/pivotTable1.xml").unwrap(), q.xml("xl/workbook.xml").unwrap(), q.xml("xl/pivotCache/pivotCacheDefinition1.xml").unwrap())
    };
    let (cache, pivot, book, shared) = parts(&l, &mut e);
    let state = cache.child("state").unwrap();
    let filter = pivot.child("filters").unwrap().all_items("filter").find(|f| f.attr("fld") == Some("0")).unwrap();
    assert_ne!(filter.attr("id"), Some("1"), "the other one has it");
    assert_eq!(state.attr("filterId"), filter.attr("id"));
    assert_eq!(state.attr("filterPivotName"), pivot.attr("name"));
    assert_eq!(state.attr("filterTabId"), book.find("sheet").unwrap().attr("sheetId"));
    assert_eq!((state.attr("filterType"), state.attr("singleRangeFilterState")), (Some("dateBetween"), Some("1")));
    assert_eq!(filters(&pivot).into_iter().find(|f| f.0 == 0).unwrap().1, s);
    let selection = state.child("selection").unwrap();
    assert_eq!((from_iso(selection.attr("startDate").unwrap()), from_iso(selection.attr("endDate").unwrap())), (Some(s.0), Some(s.1)));
    // Hidden is just what is not in the span.
    let dates: Vec<i64> = shared.child("cacheFields").unwrap().children[0].child("sharedItems").unwrap().children.iter().map(|d| from_iso(d.attr("v").unwrap()).unwrap()).collect();
    let items = pivot.child("pivotFields").unwrap().children[0].child("items").unwrap();
    let mut seen = 0;
    for x in items.children.iter().filter(|x| x.attr("x").is_some()) {
        let d = dates[x.num::<usize>("x").unwrap()];
        assert_eq!(x.attr("h") == Some("1"), d < s.0 || d > s.1, "{d}");
        seen += 1;
    }
    assert_eq!(seen, 5);
    // Without a span nothing is tied.
    e.choose_span(&mut l, 0, 0, None, false).unwrap();
    let (cache, ..) = parts(&l, &mut e);
    let state = cache.child("state").unwrap();
    assert!(["filterId", "filterTabId", "filterPivotName", "singleRangeFilterState"].iter().all(|k| state.attr(k).is_none()) && state.child("selection").is_none() && state.child("bounds").is_some());
}

/// The dates of the source are erased, or turn into text: the timeline goes on having bounds.
#[test]
fn a_timeline_without_dates_left() {
    for t in ["", "nada"] {
        for chosen in [false, true] {
            let (mut l, mut e) = bank();
            if chosen {
                let s = l.slicer(0, 0).unwrap().periods().0[12].span;
                e.choose_span(&mut l, 0, 0, Some(s), false).unwrap();
            }
            e.write(&mut l, 0, (1..6).map(|f| (f, 0, t.to_string())).collect()).unwrap();
            e.refresh_pivot(&mut l, 0, 0).unwrap();
            let b = e.bytes(&l).unwrap();
            testdir::package::check("no dates", &b);
            let mut q = Package::from_bytes(b.clone()).unwrap();
            let state = q.xml("xl/timelineCaches/timelineCache1.xml").unwrap();
            let bounds = state.child("state").unwrap().child("bounds").unwrap();
            assert_eq!(bounds.attr("startDate"), Some("2025-01-01T00:00:00"));
            assert!(Workbook::from_package(&mut q, &mut |_| {}).unwrap().slicer(0, 0).unwrap().periods().0.is_empty());
        }
    }
}

/// Styles of timelines made in Excel: they are not painted, but they stay in the file.
#[test]
fn styles_of_timelines_stay() {
    const OWN: &str = r#"<x15:timelineStyles defaultTimelineStyle="Mine"><x15:timelineStyle name="Mine"><x15:timelineStyleElements><x15:timelineStyleElement type="selectionLabel" dxfId="0"/></x15:timelineStyleElements></x15:timelineStyle></x15:timelineStyles>"#;
    let (l, mut e) = bank();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let name = q.names().find(|n| n.ends_with("styles.xml")).unwrap().to_string();
    let x = String::from_utf8(q.part(&name).unwrap().to_vec()).unwrap();
    let own = format!(r#"<ext uri="{{A0A4C193-F2C1-4fcb-8827-314CF55A85BB}}" xmlns:x15="http://schemas.microsoft.com/office/spreadsheetml/2010/11/main"><x15:dxfs count="1"><dxf><font><b/></font></dxf></x15:dxfs></ext><ext uri="{{9260A510-F301-46a8-8635-F512D64BE5F5}}" xmlns:x15="http://schemas.microsoft.com/office/spreadsheetml/2010/11/main">{OWN}</ext>"#);
    let x = if x.contains("</extLst>") { x.replace("</extLst>", &format!("{own}</extLst>")) } else { x.replace("</styleSheet>", &format!("<extLst>{own}</extLst></styleSheet>")) };
    assert!(x.contains(OWN));
    q.set(&name, x.into_bytes());
    let b = q.write().unwrap();
    let mut e = Editor::new(b.clone(), false).unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    let stays = |l: &Workbook, e: &mut Editor, what: &str| {
        let b = e.bytes(l).unwrap();
        testdir::package::check(what, &b);
        let mut q = Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part(&name).unwrap().to_vec()).unwrap();
        assert!(x.contains(OWN) && x.contains("<x15:dxfs count=\"1\"><dxf><font><b/></font></dxf></x15:dxfs>"), "{what}: {x}");
    };
    stays(&l, &mut e, "as it came");
    e.write(&mut l, 0, vec![(30, 0, "1/2/2024".into())]).unwrap();
    stays(&l, &mut e, "a cell");
    e.create_table(&mut l, 0, Range::read("A1:C6").unwrap(), true, None).unwrap();
    let (_, v) = e.insert_slicers(&mut l, &crate::Of::Table { sheet: 0, table: 0, columns: vec![1] }).unwrap();
    let s = Settings::of(l.slicer(0, v[0]).unwrap());
    e.paint_slicer(&mut l, 0, v[0], &s, "Own", 0x7030A0).unwrap();
    stays(&l, &mut e, "a style of a slicer");
}
#[test]
fn a_number_of_no_day() {
    assert_eq!([1e300, f64::MAX, 45_000.5].map(iso_time), ["9999-12-31T23:59:59", "9999-12-31T23:59:59", "2023-03-15T12:00:00"]);
    // Before the first one there is none.
    assert_eq!(iso_time(-1e300), iso_time(0.));
}
