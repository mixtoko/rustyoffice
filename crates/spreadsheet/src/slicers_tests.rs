use super::*;
use crate::edit::Editor;
use crate::pivot::tests::{workbook, SALES};
use crate::pivot::{Data, Function};
use crate::{Range, Target};

/// `SALES` as a table, with slicers of its region and its product.
fn sales() -> (Workbook, Editor) {
    let (mut l, mut e) = workbook(SALES);
    e.create_table(&mut l, 0, Range::read("A1:D7").unwrap(), true, None).unwrap();
    let r = e.insert_slicers(&mut l, &Of::Table { sheet: 0, table: 0, columns: vec![0, 1] }).unwrap();
    assert_eq!(r, (0, vec![0, 1]));
    (l, e)
}
/// `SALES` in a pivot table by region at F1 that adds up the sales, with slicers of the region and
/// of the product, which is on no axis.
fn summary() -> (Workbook, Editor) {
    let (mut l, mut e) = workbook(SALES);
    let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
    d.rows = vec![0];
    d.values = vec![Data::new(2, Function::Sum)];
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![0, 1] }).unwrap();
    (l, e)
}
fn reread(l: &Workbook, e: &mut Editor) -> (Workbook, Editor, Package) {
    let b = e.bytes(l).unwrap();
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (m, Editor::from_package(Package::from_bytes(b).unwrap()).unwrap(), q)
}
/// The buttons: chosen in capitals, without data in brackets.
fn buttons(l: &Workbook, o: usize) -> Vec<String> {
    let (v, missing) = l.slicer_entries(l.slicer(0, o).unwrap());
    assert!(!missing);
    v.iter()
        .map(|x| {
            let t = if x.selected { x.text.to_uppercase() } else { x.text.to_lowercase() };
            if x.data { t } else { format!("({t})") }
        })
        .collect()
}
fn rows(l: &Workbook) -> Vec<u32> {
    (1..7).filter(|f| l.sheets[0].height.size(*f) > 0.).collect()
}
fn column(l: &Workbook, c: u32) -> Vec<String> {
    (0..8).map(|f| l.visible(&l.sheets[0], f, c)).take_while(|t| !t.is_empty()).collect()
}
fn part(q: &mut Package, n: &str) -> String {
    String::from_utf8(q.part(n).unwrap()).unwrap()
}

#[test]
fn a_table_filtered_by_its_slicers() {
    let (mut l, mut e) = sales();
    assert_eq!(buttons(&l, 0), ["ESTE", "NORTE", "SUR"]);
    assert_eq!(buttons(&l, 1), ["KIWIS", "PERAS", "UVAS"]);
    // One, and with it another.
    e.choose_slicer(&mut l, 0, 0, 2, false).unwrap();
    assert_eq!((rows(&l), buttons(&l, 0)), (vec![2, 5], vec!["este".to_string(), "norte".into(), "SUR".into()]));
    // The other slicer says what is left, first.
    assert_eq!(buttons(&l, 1), ["KIWIS", "PERAS", "(UVAS)"]);
    e.choose_slicer(&mut l, 0, 0, 0, true).unwrap();
    assert_eq!(rows(&l), [2, 4, 5]);
    e.choose_slicer(&mut l, 0, 0, 0, true).unwrap();
    e.choose_slicer(&mut l, 0, 1, 0, false).unwrap();
    assert_eq!(rows(&l), [5]);
    assert_eq!(buttons(&l, 0), ["SUR", "(este)", "(norte)"]);
    // Without the last one chosen, all of them are again.
    e.choose_slicer(&mut l, 0, 0, 0, true).unwrap();
    assert_eq!(rows(&l), [5]);
    assert_eq!(buttons(&l, 0), ["SUR", "(ESTE)", "(NORTE)"]);
    e.undo(&mut l, false).unwrap();
    assert_eq!(buttons(&l, 0), ["SUR", "(este)", "(norte)"]);
    e.clear_slicer(&mut l, 0, 0).unwrap();
    e.clear_slicer(&mut l, 0, 1).unwrap();
    assert_eq!((rows(&l).len(), buttons(&l, 0)), (6, vec!["ESTE".to_string(), "NORTE".into(), "SUR".into()]));
    // The filter button of the table is the same filter.
    e.filter_table_values(&mut l, 0, 0, 0, Some(vec!["Este".into()])).unwrap();
    assert_eq!(buttons(&l, 0), ["ESTE", "norte", "sur"]);
}

#[test]
fn saved_as_excel_does_and_read_again() {
    let (mut l, mut e) = sales();
    e.choose_slicer(&mut l, 0, 0, 2, false).unwrap();
    let (m, _, mut q) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].objects.len(), 2);
    for o in 0..2 {
        assert_eq!(m.slicer(0, o), l.slicer(0, o));
        assert_eq!(buttons(&m, o), buttons(&l, o));
        assert_eq!(bbox(&m.sheets[0], &m.sheets[0].objects[o].anchor), bbox(&l.sheets[0], &l.sheets[0].objects[o].anchor));
    }
    assert!(m.warnings.is_empty() && m.sheets[0].warnings.is_empty());
    assert!(crate::names::visible(&m).is_empty(), "the names of the slicers are not the user's");
    let slicers = part(&mut q, "xl/slicers/slicer1.xml");
    assert!(slicers.contains("<slicer name=\"Región\" cache=\"Slicer_Región\" caption=\"Región\" rowHeight=\"241300\"/><slicer name=\"Producto\""), "{slicers}");
    let cache = part(&mut q, "xl/slicerCaches/slicerCache1.xml");
    assert!(cache.contains("<x:ext uri=\"{2F2917AC-EB37-4324-AD4E-5DD8C200BD13}\"") && cache.contains("<x15:tableSlicerCache tableId=\"1\" column=\"1\"/>"), "{cache}");
    let book = part(&mut q, "xl/workbook.xml");
    assert!(book.contains("<definedName name=\"Slicer_Región\">#N/A</definedName>"), "{book}");
    assert_eq!(book.matches("<x14:slicerCache ").count(), 2);
    assert!(book.contains("{46BE6895-7355-4a93-B00E-2C351335B9C9}") && book.trim_end().ends_with("</extLst></workbook>"), "{book}");
    let sheet = part(&mut q, "xl/worksheets/sheet1.xml");
    assert_eq!(sheet.matches("<x14:slicer ").count(), 1, "one part for all of the sheet");
    assert!(sheet.trim_end().ends_with("</extLst></worksheet>"), "{sheet}");
    let types = part(&mut q, "[Content_Types].xml");
    assert!(types.contains("application/vnd.ms-excel.slicer+xml") && types.contains("application/vnd.ms-excel.slicerCache+xml"));
    assert!(part(&mut q, "xl/worksheets/_rels/sheet1.xml.rels").contains("Type=\"http://schemas.microsoft.com/office/2007/relationships/slicer\""));
}

#[test]
fn a_pivot_table_filtered_by_its_slicers() {
    let (mut l, mut e) = summary();
    assert_eq!((buttons(&l, 0), buttons(&l, 1)), (vec!["ESTE".to_string(), "NORTE".into(), "SUR".into()], vec!["KIWIS".to_string(), "PERAS".into(), "UVAS".into()]));
    assert_eq!(column(&l, 6), ["Suma de Ventas", "7", "16", "23", "46"]);
    // By a field that is on no axis.
    e.choose_slicer(&mut l, 0, 1, 2, false).unwrap();
    assert_eq!(column(&l, 5), ["Región", "Este", "Norte", "Total general"]);
    assert_eq!(column(&l, 6), ["Suma de Ventas", "7", "5", "12"]);
    assert_eq!((buttons(&l, 0), buttons(&l, 1)), (vec!["ESTE".to_string(), "NORTE".into(), "(SUR)".into()], vec!["kiwis".to_string(), "peras".into(), "UVAS".into()]));
    // Read again, it goes on where it was.
    let (mut l, mut e, mut q) = reread(&l, &mut e);
    assert_eq!((buttons(&l, 0), buttons(&l, 1)), (vec!["ESTE".to_string(), "NORTE".into(), "(SUR)".into()], vec!["kiwis".to_string(), "peras".into(), "UVAS".into()]));
    let cache = part(&mut q, "xl/slicerCaches/slicerCache2.xml");
    assert!(cache.contains("<pivotTables><pivotTable tabId=\"1\" name=\"TablaDinámica1\"/></pivotTables><data><tabular pivotCacheId=\"1\"><items count=\"3\"><i x=\"0\"/><i x=\"1\"/><i x=\"2\" s=\"1\"/></items></tabular></data>"), "{cache}");
    let pivot = part(&mut q, "xl/pivotCache/pivotCacheDefinition1.xml");
    assert!(pivot.contains("<ext uri=\"{725AE2AE-9491-48be-B2B4-4EB974FC3084}\"") && pivot.contains("<x14:pivotCacheDefinition pivotCacheId=\"1\"/>"), "{pivot}");
    e.choose_slicer(&mut l, 0, 1, 1, true).unwrap();
    assert_eq!(column(&l, 6), ["Suma de Ventas", "7", "16", "20", "43"]);
    e.choose_slicer(&mut l, 0, 0, 1, false).unwrap();
    assert_eq!(column(&l, 6), ["Suma de Ventas", "16", "16"]);
    e.undo(&mut l, false).unwrap();
    assert_eq!(column(&l, 6), ["Suma de Ventas", "7", "16", "20", "43"]);
    e.clear_slicer(&mut l, 0, 1).unwrap();
    assert_eq!(column(&l, 6), ["Suma de Ventas", "7", "16", "23", "46"]);
    // Moving a field to another axis keeps them.
    let mut d = e.read_pivot(&l, 0, 0).unwrap();
    d.hidden.insert(1, ["uvas".to_string()].into());
    d.columns = vec![1];
    e.change_pivot(&mut l, 0, 0, &d).unwrap();
    assert_eq!(buttons(&l, 1), ["KIWIS", "PERAS", "uvas"]);
    // New data arrives with a refresh, without moving the items there were.
    e.write(&mut l, 0, vec![(1, 1, "Limas".into())]).unwrap();
    e.refresh_pivot(&mut l, 0, 0).unwrap();
    assert_eq!(buttons(&l, 1), ["KIWIS", "LIMAS", "PERAS", "uvas"]);
    let (m, _, mut q) = reread(&l, &mut e);
    assert_eq!(buttons(&m, 1), ["KIWIS", "LIMAS", "PERAS", "uvas"]);
    assert!(part(&mut q, "xl/pivotCache/pivotCacheDefinition1.xml").contains("<s v=\"Kiwis\"/><s v=\"Peras\"/><s v=\"Uvas\"/><s v=\"Limas\"/>"));
}

#[test]
fn removed_with_everything_of_theirs() {
    let clean = |l: &Workbook, e: &mut Editor| {
        let (m, _, mut q) = reread(l, e);
        assert!(m.sheets.iter().all(|h| h.objects.is_empty()) && m.names.is_empty());
        let left: Vec<String> = q.names().filter(|n| n.contains("slicer")).map(String::from).collect();
        assert!(left.is_empty(), "{left:?}");
        for n in ["xl/workbook.xml", "[Content_Types].xml", "xl/_rels/workbook.xml.rels", "xl/worksheets/sheet1.xml"] {
            assert!(!part(&mut q, n).to_lowercase().contains("slicer"), "{n}");
        }
    };
    let (mut l, mut e) = sales();
    e.remove_object(&mut l, 0, 0).unwrap();
    let (m, _, _) = reread(&l, &mut e);
    assert_eq!((m.sheets[0].objects.len(), m.slicer(0, 0).unwrap().name.as_str(), m.names.len()), (1, "Producto", 1));
    e.remove_object(&mut l, 0, 0).unwrap();
    clean(&l, &mut e);
    e.undo(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(l.sheets[0].objects.len(), 2);
    // With their column, and with their table.
    e.insert(&mut l, 0, crate::edit::Axis2::Columns, 0, -1).unwrap();
    assert_eq!((l.sheets[0].objects.len(), l.slicer(0, 0).unwrap().name.as_str(), buttons(&l, 0)), (1, "Producto", vec!["KIWIS".to_string(), "PERAS".into(), "UVAS".into()]));
    e.table_to_range(&mut l, 0, 0).unwrap();
    clean(&l, &mut e);
    // With their pivot table.
    let (mut l, mut e) = summary();
    e.remove_pivot(&mut l, 0, 0).unwrap();
    clean(&l, &mut e);
}

/// A broken file, with the list of the workbook also where it should not be.
#[test]
fn removed_from_every_list() {
    let (l, mut e) = summary();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let s = part(&mut q, "xl/workbook.xml");
    let list = &s[s.find("<ext ").unwrap()..s.find("</extLst>").unwrap()];
    assert_eq!(list.matches("r:id=").count(), 2);
    let twice = s.replacen("<sheets>", &format!("<bookViews>{list}<workbookView/></bookViews><sheets>"), 1);
    q.set("xl/workbook.xml", twice.into_bytes());
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.remove_object(&mut l, 0, 1).unwrap();
    e.remove_object(&mut l, 0, 0).unwrap();
    let b = e.bytes(&l).unwrap();
    assert_eq!(testdir::package::problems(&b), Vec::<String>::new());
}

#[test]
fn they_keep_their_size_and_their_names_are_their_own() {
    let (mut l, mut e) = sales();
    let r = e.insert_slicers(&mut l, &Of::Table { sheet: 0, table: 0, columns: vec![0] }).unwrap();
    let s = l.slicer(0, r.1[0]).unwrap();
    assert_eq!((s.name.as_str(), s.caption.as_str(), s.cache.as_str()), ("Región 1", "Región", "Slicer_Región1"));
    // One like those of Excel, tied to two cells, does not shrink with the rows that are hidden.
    let d = e.drawing(0).unwrap();
    e.bytes(&l).unwrap();
    edit(&mut e.package, &d, |a| {
        let x = a.from_text("<xdr:to xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\"><xdr:col>9</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>6</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>");
        let e = a.root.elems_mut().next().unwrap();
        e.name = "xdr:twoCellAnchor".into();
        e.children[1] = Child::E(x);
        Ok(())
    })
    .unwrap();
    let (mut l, mut e, _) = reread(&l, &mut e);
    let size = |l: &Workbook| bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor)[3];
    let before = size(&l);
    e.choose_slicer(&mut l, 0, 0, 1, false).unwrap();
    assert_eq!(size(&l), before);
    let (m, _, _) = reread(&l, &mut e);
    assert_eq!(size(&m), before);
}

#[test]
fn beside_others_written_with_prefixes_and_identifiers() {
    let (l, mut e) = sales();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = format!("<x14:slicers xmlns:x14=\"{X14}\" xmlns:xr10=\"http://schemas.microsoft.com/office/spreadsheetml/2016/revision10\"><x14:slicer name=\"Región\" xr10:uid=\"{{00000000-0014-0000-FFFF-FFFF01000000}}\" cache=\"Slicer_Región\" columnCount=\"2\" style=\"SlicerStyleDark3\" rowHeight=\"190500\"/><x14:slicer name=\"Producto\" xr10:uid=\"{{00000000-0014-0000-FFFF-FFFF02000000}}\" cache=\"Slicer_Producto\" showCaption=\"0\" startItem=\"1\" rowHeight=\"190500\"/></x14:slicers>");
    q.set("xl/slicers/slicer1.xml", x.into_bytes());
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let (a, b) = (l.slicer(0, 0).unwrap(), l.slicer(0, 1).unwrap());
    assert_eq!((a.columns, a.row, a.style.as_deref(), a.caption.as_str()), (2, 20., Some("SlicerStyleDark3"), "Región"));
    assert_eq!((b.show_caption, b.first), (false, 1));
    e.insert_slicers(&mut l, &Of::Table { sheet: 0, table: 0, columns: vec![3] }).unwrap();
    let (m, _, mut q) = reread(&l, &mut e);
    assert_eq!(buttons(&m, 2), buttons(&l, 2));
    let x = part(&mut q, "xl/slicers/slicer1.xml");
    assert_eq!((x.matches("<x14:slicer ").count(), x.matches("xr10:uid=").count()), (3, 3), "{x}");
}

#[test]
fn nothing_breaks_with_damaged_parts() {
    for (l, mut e) in [sales(), summary()] {
        let b = e.bytes(&l).unwrap();
        for (n, from, to) in [
            ("xl/slicers/slicer1.xml", "rowHeight=\"241300\"", "rowHeight=\"-1\" columnCount=\"99999999\" startItem=\"4000000000\""),
            ("xl/slicers/slicer1.xml", "name=\"Región\"", "name=\"Otro\""),
            ("xl/slicers/slicer1.xml", "<slicers", "<sli"),
            ("xl/slicerCaches/slicerCache1.xml", "tableId=\"1\" column=\"1\"", "tableId=\"7\" column=\"99\""),
            ("xl/slicerCaches/slicerCache1.xml", "x=\"0\"", "x=\"77777777\""),
            ("xl/slicerCaches/slicerCache1.xml", "tabId=\"1\"", "tabId=\"9\""),
            ("xl/slicerCaches/slicerCache1.xml", "</slicerCacheDefinition>", ""),
        ] {
            let mut q = Package::from_bytes(b.clone()).unwrap();
            let x = part(&mut q, n).replace(from, to);
            q.set(n, x.into_bytes());
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            assert_eq!(l.sheets[0].objects.len(), 2);
            let mut e = Editor::from_package(q).unwrap();
            for o in 0..2 {
                if let Some(s) = l.slicer(0, o) {
                    s.layout(150., 200., 3).at(20., 60., s.first, 3);
                    l.slicer_entries(s);
                }
                let _ = e.choose_slicer(&mut l, 0, o, 0, false);
                let _ = e.clear_slicer(&mut l, 0, o);
            }
            let _ = e.remove_object(&mut l, 0, 0);
            e.bytes(&l).unwrap();
        }
    }
}

#[test]
fn dates_of_the_cache_are_the_numbers_of_the_sheet() {
    for (t, n) in [("2024-03-01T00:00:00", 45352.), ("1900-03-01T00:00:00", 61.), ("2024-02-29T12:00:00", 45351.5), ("1999-12-31", 36525.)] {
        assert_eq!(crate::pivot_edit::item_of("d", Some(t)), Item::Num(n), "{t}");
    }
    assert_eq!(crate::pivot_edit::item_of("d", Some("ayer")), Item::Txt("ayer".into()));
}

/// `cargo test --release -p spreadsheet -- --ignored --nocapture a_slicer_over`
#[test]
#[ignore]
fn a_slicer_over_a_big_table() {
    let n = 100_000u32;
    let (mut l, mut e) = workbook(&["Zona;Mes;Uds"]);
    let v = (1..=n).flat_map(|f| [(f, 0, format!("Zona {}", f % 23)), (f, 1, format!("Mes {}", f % 12)), (f, 2, (f % 77).to_string())]).collect();
    e.write(&mut l, 0, v).unwrap();
    let r = Range { f0: 0, c0: 0, f1: n, c1: 2 };
    let mut d = Definition::fresh(0, r);
    (d.rows, d.values) = (vec![0], vec![Data::new(2, Function::Sum)]);
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    e.create_table(&mut l, 0, r, true, None).unwrap();
    e.insert_slicers(&mut l, &Of::Table { sheet: 0, table: 0, columns: vec![0, 1] }).unwrap();
    e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![0, 1] }).unwrap();
    let (mut l, mut e, _) = reread(&l, &mut e);
    for o in [0, 1, 2, 3] {
        let (mut click, mut look) = (vec![], vec![]);
        for k in 0..8 {
            let s = std::time::Instant::now();
            e.choose_slicer(&mut l, 0, o, k, k % 2 == 1).unwrap();
            click.push(s.elapsed());
            let s = std::time::Instant::now();
            (0..4).for_each(|o| drop(l.slicer_entries(l.slicer(0, o).unwrap())));
            look.push(s.elapsed());
        }
        e.clear_slicer(&mut l, 0, o).unwrap();
        click.sort();
        look.sort();
        eprintln!("slicer {o}: click {:?}, worst {:?}; buttons again {:?}", click[4], click[7], look[4]);
    }
}

#[test]
fn settings_are_kept_and_undone() {
    for (mut l, mut e) in [sales(), summary()] {
        let before = Settings::of(l.slicer(0, 1).unwrap());
        let new = Settings { caption: "Elige <uno>".into(), show_caption: false, columns: 3, row: 30., style: Some("SlicerStyleDark4".into()), descending: true, cross: Cross::InPlace };
        for wrong in [Settings { columns: 0, ..new.clone() }, Settings { columns: 101, ..new.clone() }, Settings { row: f64::NAN, ..new.clone() }, Settings { row: 1000., ..new.clone() }] {
            assert!(e.change_slicer(&mut l, 0, 1, &wrong).is_err());
        }
        e.change_slicer(&mut l, 0, 1, &new).unwrap();
        // In its place, though another slicer leaves it without data.
        e.choose_slicer(&mut l, 0, 0, 0, false).unwrap();
        assert_eq!(buttons(&l, 1)[0].to_lowercase().trim_matches(['(', ')']), "uvas");
        let (m, _, mut q) = reread(&l, &mut e);
        assert_eq!(Settings::of(m.slicer(0, 1).unwrap()), new);
        assert_eq!((m.slicer(0, 1), buttons(&m, 1)), (l.slicer(0, 1), buttons(&l, 1)));
        assert_eq!(Settings::of(m.slicer(0, 0).unwrap()), Settings::of(l.slicer(0, 0).unwrap()));
        let look = part(&mut q, "xl/slicers/slicer1.xml");
        assert!(look.contains("caption=\"Elige &lt;uno&gt;\"") && look.contains("rowHeight=\"285750\""), "{look}");
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(Settings::of(l.slicer(0, 1).unwrap()), before);
        // What is as usual is not written.
        e.change_slicer(&mut l, 0, 1, &new).unwrap();
        e.change_slicer(&mut l, 0, 1, &before).unwrap();
        let (_, _, mut q) = reread(&l, &mut e);
        let look = part(&mut q, "xl/slicers/slicer1.xml");
        assert!(["columnCount", "showCaption", "style="].iter().all(|x| !look.contains(x)), "{look}");
    }
}

/// Those of a list go as in it, in the slicers of tables and of pivot tables, unless the file says
/// otherwise, and the chart of a pivot table has what is chosen with all its names.
#[test]
fn buttons_in_the_order_of_a_list() {
    let (mut l, mut e) = workbook(&["Mes;Zona;Uds", "abr;S;4", "feb;N;2", "mar;S;3", "ene;N;1", "feb;S;5"]);
    let r = Range::read("A1:C6").unwrap();
    let mut d = Definition::fresh(0, r);
    (d.rows, d.columns, d.values) = (vec![1, 0], vec![], vec![Data::new(2, Function::Sum)]);
    e.create_pivot(&mut l, &d, Target::Cell(0, 0, 5)).unwrap();
    let g = l.sheets[0].objects.len();
    e.insert_pivot_chart(&mut l, 0, 0, 0).unwrap();
    e.insert_slicers(&mut l, &Of::Pivot { sheet: 0, pivot: 0, fields: vec![0] }).unwrap();
    e.create_table(&mut l, 0, r, true, None).unwrap();
    e.insert_slicers(&mut l, &Of::Table { sheet: 0, table: 0, columns: vec![0] }).unwrap();
    assert_eq!((buttons(&l, g + 1), buttons(&l, g + 2)), (vec!["ENE".to_string(), "FEB".into(), "MAR".into(), "ABR".into()], vec!["ENE".to_string(), "FEB".into(), "MAR".into(), "ABR".into()]));
    let points = |l: &Workbook| {
        let c = l.drawn_chart(l.sheets[0].chart(g).unwrap(), 0);
        let s = c.series().next().unwrap();
        (s.levels.clone(), s.categories.clone())
    };
    assert_eq!(points(&l), (vec![["N", "", "S", "", ""].map(String::from).to_vec()], ["ene", "feb", "feb", "mar", "abr"].map(String::from).to_vec()));
    e.choose_slicer(&mut l, 0, g + 1, 1, false).unwrap();
    let chosen = (vec![["N", "S"].map(String::from).to_vec()], ["feb", "feb"].map(String::from).to_vec());
    assert_eq!((points(&l), buttons(&l, g + 1)), (chosen.clone(), vec!["ene".to_string(), "FEB".into(), "mar".into(), "abr".into()]));
    let (l2, _, mut q) = reread(&l, &mut e);
    assert_eq!((points(&l2), buttons(&l2, g + 1), buttons(&l2, g + 2)), (chosen, buttons(&l, g + 1), buttons(&l, g + 2)));
    // Without the lists, as the file asks.
    let caches: Vec<String> = q.names().filter(|n| n.starts_with("xl/slicercaches/slicercache")).map(String::from).collect();
    assert_eq!(caches.len(), 2);
    for n in &caches {
        let x = part(&mut q, n).replacen("<tabular ", "<tabular customListSort=\"0\" ", 1).replacen("<x15:tableSlicerCache ", "<x15:tableSlicerCache customListSort=\"0\" ", 1);
        assert!(x.contains("customListSort"), "{x}");
        q.set(n, x.into_bytes());
    }
    let b = q.write().unwrap();
    let mut l3 = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e3 = Editor::new(b, false).unwrap();
    for _ in 0..2 {
        assert_eq!((buttons(&l3, g + 1), buttons(&l3, g + 2)), (vec!["abr".to_string(), "ene".into(), "FEB".into(), "mar".into()], vec!["ABR".to_string(), "ENE".into(), "FEB".into(), "MAR".into()]));
        e3.refresh_pivot(&mut l3, 0, 0).unwrap();
    }
    let (_, _, mut q) = reread(&l3, &mut e3);
    assert!(caches.iter().all(|n| part(&mut q, n).contains("customListSort=\"0\"")));
}
