use super::*;
use crate::filter::Criterion;
use ooxml::Package;

const LOOK: Look = Look { zoom: 1.25, paged: true, origin: (4, 1), panes: crate::split::Panes { second: None, top: false, left: false }, selected: Range { f0: 5, c0: 1, f1: 7, c1: 2 } };

fn book() -> (Workbook, Editor) {
    let mut q = crate::blank::template("Datos, y más");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let v = (0..20).flat_map(|f| [(f, 0, if f == 0 { "Zona".into() } else { ["Norte", "Sur"][f as usize % 2].into() }), (f, 1, if f == 0 { "Ventas".into() } else { f.to_string() })]).collect();
    e.write(&mut l, 0, v).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    (l, e)
}
fn reopen(e: &mut Editor, l: &Workbook) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(e.bytes(l).unwrap()).unwrap();
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}
fn rows(l: &Workbook, i: usize) -> Vec<u32> {
    (0..30).filter(|f| l.sheets[i].height.size(*f) == 0.).collect()
}
fn cols(l: &Workbook, i: usize) -> Vec<u32> {
    (0..10).filter(|c| l.sheets[i].width.size(*c) == 0.).collect()
}
fn filter(e: &mut Editor, l: &mut Workbook, only: &str) {
    e.filter_by(l, 0, 0, Some(Criterion::Values([only.to_lowercase()].into())), Some(Range { f0: 0, c0: 0, f1: 19, c1: 1 })).unwrap();
}

#[test]
fn two_views_and_back_to_each() {
    let (mut l, mut e) = book();
    e.save_view(&mut l, "Todo", true, 0, &[LOOK; 2]).unwrap();
    filter(&mut e, &mut l, "Sur");
    e.show_rows(&mut l, 0, true, &[(21, 22), (25, 25)], false).unwrap();
    e.show_rows(&mut l, 0, false, &[(3, 4)], false).unwrap();
    e.freeze(&mut l, 0, 1, 0).unwrap();
    e.show_in_view(&mut l, 1, crate::sheet_extras::Shows::Gridlines, false).unwrap();
    let other = Look { zoom: 0.8, paged: false, origin: (0, 0), panes: Default::default(), selected: Range::single(3, 1) };
    e.save_view(&mut l, "Solo Sur", true, 1, &[other; 2]).unwrap();
    let seen = (rows(&l, 0), cols(&l, 0));
    assert!(seen.0.contains(&2) && seen.0.contains(&22) && seen.1 == [3, 4]);
    // Also after saving the file, and none of their names is shown among those of the workbook.
    let (mut l, mut e) = reopen(&mut e, &l);
    assert!(names::visible(&l).is_empty() && !l.names.is_empty());
    assert_eq!(e.custom_views().iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["Todo", "Solo Sur"]);
    let s = e.show_view(&mut l, 0).unwrap();
    assert_eq!((s.active, s.looks), (Some(0), vec![Some(LOOK); 2]));
    assert_eq!((rows(&l, 0), cols(&l, 0), l.sheets[0].frozen), (vec![], vec![], (0, 0)));
    assert!(l.sheets[0].filter.is_none() && l.sheets[1].gridlines);
    let s = e.show_view(&mut l, 1).unwrap();
    assert_eq!((s.active, s.looks[1].unwrap()), (Some(1), other));
    assert_eq!((rows(&l, 0), cols(&l, 0), l.sheets[0].frozen), (seen.0.clone(), seen.1.clone(), (1, 0)));
    assert!(l.sheets[0].filter.as_ref().is_some_and(|g| g.active()) && !l.sheets[1].gridlines);
    // One step each, and what is seen is what is saved.
    e.undo(&mut l, false).unwrap();
    assert_eq!(rows(&l, 0), []);
    e.undo(&mut l, true).unwrap();
    let (l, _) = reopen(&mut e, &l);
    assert_eq!((rows(&l, 0), cols(&l, 0)), seen);
}
#[test]
fn they_follow_the_cells_and_the_sheets() {
    let (mut l, mut e) = book();
    filter(&mut e, &mut l, "Norte");
    e.show_rows(&mut l, 0, true, &[(21, 22)], false).unwrap();
    e.save_view(&mut l, "Norte", true, 0, &[LOOK; 2]).unwrap();
    let before = rows(&l, 0);
    e.filter_values(&mut l, 0, None).unwrap();
    e.show_rows(&mut l, 0, true, &[(0, 40)], true).unwrap();
    e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 3).unwrap();
    e.rename(&mut l, 0, "Otra, 'a' b").unwrap();
    e.move_sheet(&mut l, 0, 1).unwrap();
    let s = e.show_view(&mut l, 0).unwrap();
    assert_eq!(rows(&l, 1), before.iter().map(|f| f + 3).collect::<Vec<_>>());
    assert_eq!(s.active, Some(1));
    // A copy of the sheet is of no view.
    let n = e.copy_sheet(&mut l, 1).unwrap().0;
    assert_eq!(e.show_view(&mut l, 0).unwrap().looks.iter().filter(|x| x.is_some()).count(), 2);
    assert!(l.sheets.len() == 3 && n == 2);
}
/// Its conditions go with their column, as those of the filter of the sheet.
#[test]
fn a_filter_follows_the_columns_put_and_deleted() {
    use crate::edit::Axis2::Columns;
    let (mut l, mut e) = book();
    e.write(&mut l, 0, (0..20).map(|f| (f, 2, if f == 0 { "Sello".into() } else { ["a", "b"][f as usize % 2].into() })).collect()).unwrap();
    let all = Range { f0: 0, c0: 0, f1: 19, c1: 2 };
    e.filter_by(&mut l, 0, 2, Some(Criterion::Values(["a".to_string()].into())), Some(all)).unwrap();
    e.save_view(&mut l, "A", true, 0, &[LOOK; 2]).unwrap();
    let seen = rows(&l, 0);
    e.filter_values(&mut l, 0, None).unwrap();
    e.save_view(&mut l, "Todo", true, 0, &[LOOK; 2]).unwrap();
    let check = |e: &mut Editor, l: &mut Workbook, c: Option<u32>| {
        e.show_view(l, 0).unwrap();
        let g = l.sheets[0].filter.as_ref();
        assert_eq!(g.map(|g| g.criteria.keys().copied().collect::<Vec<_>>()), Some(c.into_iter().collect()));
        assert_eq!(rows(l, 0), if c.is_some() { seen.clone() } else { vec![] });
        e.show_view(l, 1).unwrap();
        assert_eq!(rows(l, 0), []);
    };
    e.insert(&mut l, 0, Columns, 1, -1).unwrap();
    check(&mut e, &mut l, Some(1));
    e.insert(&mut l, 0, Columns, 1, 2).unwrap();
    check(&mut e, &mut l, Some(3));
    e.insert(&mut l, 0, Columns, 0, 1).unwrap();
    check(&mut e, &mut l, Some(4));
    let (mut l, mut e) = reopen(&mut e, &l);
    check(&mut e, &mut l, Some(4));
    // Without its column there is nothing left to ask for.
    e.insert(&mut l, 0, Columns, 4, -1).unwrap();
    check(&mut e, &mut l, None);
}
#[test]
fn same_name_goes_in_its_place_and_all_goes() {
    let (mut l, mut e) = book();
    e.show_rows(&mut l, 0, true, &[(3, 3)], false).unwrap();
    e.save_view(&mut l, "A", true, 0, &[LOOK]).unwrap();
    e.save_view(&mut l, "B", true, 0, &[LOOK]).unwrap();
    e.save_view(&mut l, " a ", false, 0, &[LOOK]).unwrap();
    let v = e.custom_views();
    assert_eq!(v.iter().map(|v| (v.name.as_str(), v.hidden)).collect::<Vec<_>>(), [("a", false), ("B", true)]);
    e.show_rows(&mut l, 0, true, &[(0, 9)], true).unwrap();
    e.show_view(&mut l, 0).unwrap();
    assert_eq!(rows(&l, 0), [], "it says nothing of the rows");
    for t in ["", "  ", "a\u{1}"] {
        assert!(e.save_view(&mut l, t, true, 0, &[]).is_err());
    }
    e.remove_view(&mut l, 0).unwrap();
    e.remove_view(&mut l, 0).unwrap();
    assert!(e.custom_views().is_empty() && e.remove_view(&mut l, 0).is_err() && e.show_view(&mut l, 0).is_err());
    let part = e.workbook_part.clone();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    for p in [part, e.parts[0].clone()] {
        let t = String::from_utf8(q.part(&p).unwrap()).unwrap();
        assert!(!t.contains("custom") && !t.contains("wvu"), "{t}");
    }
}
#[test]
fn those_of_excel_are_read() {
    let (mut l, mut e) = book();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let guid = "{8B4F7A10-2C3D-4E5F-8A9B-0C1D2E3F4A5B}";
    let book = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
    let names = "<definedNames><definedName name=\"Z_8B4F7A10_2C3D_4E5F_8A9B_0C1D2E3F4A5B_.wvu.Rows\" localSheetId=\"0\" hidden=\"1\">'Datos, y más'!$9:$1048576,'Datos, y más'!$3:$4,'Datos, y más'!$4:$4</definedName><definedName name=\"Z_8B4F7A10_2C3D_4E5F_8A9B_0C1D2E3F4A5B_.wvu.Cols\" localSheetId=\"0\" hidden=\"1\">'Datos, y más'!$C:$XFD</definedName></definedNames>";
    let views = format!("<customWorkbookViews><customWorkbookView name=\"Breve\" guid=\"{guid}\" maximized=\"1\" windowWidth=\"1916\" windowHeight=\"855\" activeSheetId=\"1\"/><customWorkbookView name=\"Mala\" guid=\"nada\"/></customWorkbookViews>");
    let at = book.find("</sheets>").unwrap() + 9;
    q.set("xl/workbook.xml", format!("{}{names}{views}{}", &book[..at], &book[at..]).into_bytes());
    let p = e.parts[0].clone();
    let sheet = String::from_utf8(q.part(&p).unwrap()).unwrap();
    q.set(&p, sheet.replace("</sheetData>", &format!("</sheetData><customSheetViews><customSheetView guid=\"{guid}\" scale=\"70\" hiddenRows=\"1\" hiddenColumns=\"1\" topLeftCell=\"A2\"><selection activeCell=\"B7\" sqref=\"B7:B8 A1\"/><pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/></customSheetView></customSheetViews>")).into_bytes());
    l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    e = Editor::from_package(q).unwrap();
    assert_eq!(e.custom_views().len(), 1);
    let s = e.show_view(&mut l, 0).unwrap();
    assert_eq!(s.looks[0], Some(Look { zoom: 0.7, paged: false, origin: (1, 0), panes: Default::default(), selected: Range { f0: 6, c0: 1, f1: 7, c1: 1 } }));
    assert_eq!(&rows(&l, 0)[..5], [2, 3, 8, 9, 10]);
    assert_eq!(cols(&l, 0), (2..10).collect::<Vec<_>>());
    // What is not used here stays in the file.
    let b = e.bytes(&l).unwrap();
    assert!(String::from_utf8(Package::from_bytes(b).unwrap().part(&p).unwrap()).unwrap().contains("<pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\""));
}
#[test]
fn a_table_keeps_its_own_filter() {
    let (mut l, mut e) = book();
    e.save_view(&mut l, "Todo", true, 0, &[LOOK]).unwrap();
    e.create_table(&mut l, 0, Range { f0: 0, c0: 0, f1: 19, c1: 1 }, true, None).unwrap();
    e.filter_table(&mut l, 0, 0, 0, Some(Criterion::Values(["sur".to_string()].into()))).unwrap();
    let before = rows(&l, 0);
    assert!(!before.is_empty());
    e.show_view(&mut l, 0).unwrap();
    assert_eq!(rows(&l, 0), before);
}
/// «Only the table is seen»: all the rows below it are hidden, and all the columns after it.
#[test]
fn hidden_down_to_the_end_and_back() {
    let (mut l, mut e) = book();
    let end = MAX_ROWS - 1;
    let hidden = |l: &Workbook| (l.sheets[0].hidden_rows(), super::hidden(&l.sheets[0], false));
    let all = (vec![(20, end)], vec![(2, MAX_COLS - 1)]);
    e.save_view(&mut l, "B", true, 0, &[LOOK]).unwrap();
    e.show_rows(&mut l, 0, true, &[(20, end)], false).unwrap();
    e.show_rows(&mut l, 0, false, &[(2, MAX_COLS - 1)], false).unwrap();
    e.save_view(&mut l, "A", true, 0, &[LOOK]).unwrap();
    e.show_rows(&mut l, 0, true, &[(0, end)], true).unwrap();
    e.show_rows(&mut l, 0, true, &[(10, end)], false).unwrap();
    e.save_view(&mut l, "C", true, 0, &[LOOK]).unwrap();
    for (k, v) in [(0, (vec![], vec![])), (1, all.clone()), (2, (vec![(10, end)], all.1.clone())), (1, all.clone()), (0, (vec![], vec![])), (2, (vec![(10, end)], all.1.clone()))] {
        e.show_view(&mut l, k).unwrap();
        assert_eq!(hidden(&l), v, "{k}");
        let b = e.bytes(&l).unwrap();
        assert!(b.len() < 60_000);
        (l, e) = reopen(&mut e, &l);
        assert_eq!(hidden(&l), v, "{k}, opened again");
        assert_eq!(l.sheets[0].height.size(3), 20.);
    }
    // With a filter too, of which the view that shows all knows nothing.
    e.show_view(&mut l, 1).unwrap();
    filter(&mut e, &mut l, "Sur");
    e.save_view(&mut l, "D", true, 0, &[LOOK]).unwrap();
    let seen = hidden(&l);
    for k in [0, 3, 1, 3] {
        e.show_view(&mut l, k).unwrap();
    }
    assert!(hidden(&l) == seen && seen.0.len() > 5 && l.sheets[0].filtered(2));
    (l, _) = reopen(&mut e, &l);
    assert_eq!(hidden(&l), seen);
}
