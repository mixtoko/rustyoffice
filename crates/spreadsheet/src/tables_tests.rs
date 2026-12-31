use super::*;
use crate::blank;
use crate::edit::Editor;
use crate::tables::Function;

fn book(rows: &[&[&str]]) -> (Workbook, Editor) {
    let mut q = blank::template("Hoja1");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let v = rows.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().filter(|x| !x.1.is_empty()).map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, v).unwrap();
    (l, e)
}
fn shown(l: &Workbook, a: &str) -> String {
    let (f, c) = crate::cell_ref(a).unwrap();
    l.visible(&l.sheets[0], f, c)
}
fn reread(l: &Workbook, e: &mut Editor) -> (Workbook, Editor, ooxml::Package) {
    let b = e.bytes(l).unwrap();
    let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
    let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let q2 = ooxml::Package::from_bytes(b).unwrap();
    (m, Editor::from_package(q2).unwrap(), q)
}
fn sales() -> (Workbook, Editor) {
    let (mut l, mut e) = book(&[&["Producto", "Uds", "Precio"], &["Pan", "2", "1,5"], &["Leche", "3", "1"], &["Huevos", "1", "2,5"]]);
    let n = e.create_table(&mut l, 0, Range::read("A1:C4").unwrap(), true, Some("TableStyleMedium2")).unwrap();
    assert_eq!(n, "Tabla1");
    (l, e)
}

#[test]
fn made_saved_and_read_again() {
    let (mut l, mut e) = sales();
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.columns.clone(), t.range, t.style.as_deref()), (vec!["Producto".to_string(), "Uds".into(), "Precio".into()], Range::read("A1:C4").unwrap(), Some("TableStyleMedium2")));
    e.write(&mut l, 0, vec![(6, 0, "=SUMA(Tabla1[Uds])".into()), (6, 1, "=Tabla1[[#Encabezados];[Precio]]".into())]).unwrap();
    assert_eq!((shown(&l, "A7"), shown(&l, "B7")), ("6".into(), "Precio".into()));
    let (m, _, mut q) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].tables, l.sheets[0].tables);
    assert_eq!(m.sheets[0].formula(6, 1).as_deref(), Some("Tabla1[[#Headers],[Precio]]"));
    let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(x.contains("<tableParts count=\"1\"><tablePart xmlns:r=") && x.contains("r:id=\"rId"), "{x}");
    let t = String::from_utf8(q.part("xl/tables/table1.xml").unwrap()).unwrap();
    assert!(t.contains("ref=\"A1:C4\"") && t.contains("<autoFilter ref=\"A1:C4\"/>") && t.contains("TableStyleMedium2"), "{t}");
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    assert!(types.contains("/xl/tables/table1.xml") && types.contains("table+xml"));
    // The colours of its style: other programs have others when the workbook has no theme.
    let theme = q.part("xl/theme/theme1.xml").unwrap();
    assert!(String::from_utf8(theme).unwrap().contains("<a:accent1><a:srgbClr val=\"4472C4\"/>") && types.contains("theme+xml"));
    assert_eq!(q.names().filter(|n| n.contains("theme")).count(), 1);
    // Undone, nothing is left.
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert!(l.sheets[0].tables.is_empty());
    let (m, ..) = reread(&l, &mut e);
    assert!(m.sheets[0].tables.is_empty());
}

/// Another program would say that the file is broken.
#[test]
fn a_table_that_is_not_there_is_not_read() {
    let (mut l, mut e) = sales();
    for f in ["=[@Uds]", "=[@]", "=Otra[Uds]", "=SUMA(Tabla1[Uds];Otra[#Todo])"] {
        assert!(e.write(&mut l, 0, vec![(6, 0, f.into())]).is_err(), "{f}");
    }
    e.write(&mut l, 0, vec![(1, 3, "=[@Uds]*2".into()), (6, 0, "=SUMA(tabla1[Uds])".into())]).unwrap();
    assert_eq!((shown(&l, "D2"), shown(&l, "A7")), ("4".into(), "6".into()));
    // Pasted with others, it stays as text.
    e.paste_text(&mut l, 0, (9, 0), "=Otra[Uds]\t=1+1").unwrap();
    assert_eq!((shown(&l, "A10"), shown(&l, "B10")), ("=Otra[Uds]".into(), "2".into()));
}

#[test]
fn without_header_a_row_of_names_goes_on_top() {
    let (mut l, mut e) = book(&[&["1", "2"], &["3", "4"]]);
    e.create_table(&mut l, 0, Range::read("A1:B2").unwrap(), false, None).unwrap();
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, t.columns.clone()), (Range::read("A1:B3").unwrap(), vec!["Columna1".to_string(), "Columna2".into()]));
    assert_eq!((shown(&l, "A1"), shown(&l, "A2"), shown(&l, "B3")), ("Columna1".into(), "1".into(), "4".into()));
    // Not on top of another one.
    assert!(e.create_table(&mut l, 0, Range::read("B2:C4").unwrap(), true, None).is_err());
}

#[test]
fn grows_when_typing_below_and_right() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(0, 4, "=SUMA(Tabla1[Uds])".into())]).unwrap();
    assert_eq!(shown(&l, "E1"), "6");
    e.write(&mut l, 0, vec![(4, 0, "Sal".into())]).unwrap();
    assert_eq!(l.sheets[0].tables[0].range, Range::read("A1:C5").unwrap());
    e.write(&mut l, 0, vec![(4, 1, "4".into())]).unwrap();
    assert_eq!(shown(&l, "E1"), "10");
    // Undone, the table is smaller again and the sum too.
    e.undo(&mut l, false);
    assert_eq!(shown(&l, "E1"), "6");
    e.undo(&mut l, false);
    assert_eq!(l.sheets[0].tables[0].range, Range::read("A1:C4").unwrap());
    e.undo(&mut l, true);
    assert_eq!(l.sheets[0].tables[0].range, Range::read("A1:C5").unwrap());
    // A new column to the right takes its name from the header.
    e.write(&mut l, 0, vec![(0, 3, "Total".into())]).unwrap();
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, t.columns[3].as_str()), (Range::read("A1:D5").unwrap(), "Total"));
    // A formula with [@…] gets the table's name in the file.
    e.write(&mut l, 0, vec![(1, 3, "=[@Uds]*[@Precio]".into())]).unwrap();
    assert_eq!(l.sheets[0].formula(1, 3).as_deref(), Some("Tabla1[[#This Row],[Uds]]*Tabla1[[#This Row],[Precio]]"));
    assert_eq!(shown(&l, "D2"), "3");
    assert_eq!(l.editable(&l.sheets[0], 1, 3), "=Tabla1[@Uds]*Tabla1[@Precio]");
    // Typing far from it does nothing to it.
    e.write(&mut l, 0, vec![(9, 0, "x".into())]).unwrap();
    assert_eq!(l.sheets[0].tables[0].range, Range::read("A1:D5").unwrap());
}

/// Next to a table, up to the last column of the sheet: it took minutes.
#[test]
fn grows_with_a_whole_row() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, (3..crate::MAX_COLS).map(|c| (2, c, "9".to_string())).chain([(0, 4, "uds".into()), (0, 6, "Columna4".into())]).collect()).unwrap();
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, t.columns.len()), (Range { f0: 0, c0: 0, f1: 3, c1: crate::MAX_COLS - 1 }, crate::MAX_COLS as usize));
    // Those that nobody typed do not take the name of one that was.
    assert_eq!(t.columns[1..8].join(" "), "Uds Precio Columna42 uds2 Columna6 Columna4 Columna8");
    for v in [&t.columns.iter().map(|x| x.to_lowercase()).collect::<Vec<_>>(), &t.column_ids.iter().map(|x| x.to_string()).collect()] {
        assert_eq!(v.iter().collect::<BTreeSet<_>>().len(), v.len());
    }
    for (c, x) in [(3, "Columna42"), (4, "uds2"), (6, "Columna4"), (crate::MAX_COLS - 1, "Columna16384")] {
        assert_eq!((l.visible(&l.sheets[0], 0, c).as_str(), t.columns[c as usize].as_str()), (x, x));
    }
    e.undo(&mut l, false);
    assert_eq!(l.sheets[0].tables[0].range, Range::read("A1:C4").unwrap());
}

#[test]
fn calculated_columns_fill_new_rows() {
    let (mut l, mut e) = sales();
    let mut v = l.sheets[0].tables.clone();
    v[0].calculated[2] = Some("Tabla1[[#This Row],[Uds]]*10".into());
    e.unrecorded(|e| e.swap_tables(&mut l, 0, v));
    e.write(&mut l, 0, vec![(4, 1, "7".into())]).unwrap();
    assert_eq!(l.sheets[0].formula(4, 2).as_deref(), Some("Tabla1[[#This Row],[Uds]]*10"));
    assert_eq!(shown(&l, "C5"), "70");
}

#[test]
fn renaming_columns_and_tables_follows_the_formulas() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(6, 0, "=SUMA(Tabla1[Uds])".into())]).unwrap();
    // Typing in the header renames the column.
    e.write(&mut l, 0, vec![(0, 1, "Cantidad".into())]).unwrap();
    assert_eq!(l.sheets[0].tables[0].columns[1], "Cantidad");
    assert_eq!(l.sheets[0].formula(6, 0).as_deref(), Some("SUM(Tabla1[Cantidad])"));
    assert_eq!(shown(&l, "A7"), "6");
    // A repeated name gets a number.
    e.write(&mut l, 0, vec![(0, 2, "producto".into())]).unwrap();
    assert_eq!((l.sheets[0].tables[0].columns[2].as_str(), shown(&l, "C1")), ("producto2", "producto2".to_string()));
    let mut s = Settings::of(&l.sheets[0].tables[0]);
    s.name = "Compras".into();
    e.set_table(&mut l, 0, 0, &s).unwrap();
    assert_eq!(l.sheets[0].formula(6, 0).as_deref(), Some("SUM(Compras[Cantidad])"));
    for bad in ["A1", "dos palabras", "1x"] {
        s.name = bad.into();
        assert!(e.set_table(&mut l, 0, 0, &s).is_err(), "{bad}");
    }
    e.undo(&mut l, false);
    assert_eq!(l.sheets[0].formula(6, 0).as_deref(), Some("SUM(Tabla1[Cantidad])"));
}

#[test]
fn totals_row() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(4, 2, "nota".into())]).unwrap();
    // The table had grown with the note: give it back its size.
    e.undo(&mut l, false);
    e.write(&mut l, 0, vec![(5, 2, "nota".into())]).unwrap();
    let mut s = Settings::of(&l.sheets[0].tables[0]);
    s.totals = true;
    e.set_table(&mut l, 0, 0, &s).unwrap();
    let t = l.sheets[0].tables[0].clone();
    assert!(t.totals && t.range == Range::read("A1:C5").unwrap());
    assert_eq!((shown(&l, "A5"), shown(&l, "C5"), shown(&l, "C6")), ("Total".into(), "5".into(), "nota".into()));
    assert_eq!(l.sheets[0].formula(4, 2).as_deref(), Some("SUBTOTAL(109,Tabla1[Precio])"));
    e.set_total(&mut l, 0, 0, 1, Total::Function(Function::Average)).unwrap();
    assert_eq!(shown(&l, "B5"), "2");
    e.write(&mut l, 0, vec![(7, 0, "=Tabla1[[#Totales];[Uds]]".into())]).unwrap();
    assert_eq!(shown(&l, "A8"), "2");
    // Typing below the totals row does not make it grow.
    e.write(&mut l, 0, vec![(5, 0, "x".into())]).unwrap();
    assert_eq!(l.sheets[0].tables[0].range, Range::read("A1:C5").unwrap());
    let (m, ..) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].tables[0].totals_row, l.sheets[0].tables[0].totals_row);
    // Off: the row goes.
    let mut s = Settings::of(&l.sheets[0].tables[0]);
    s.totals = false;
    e.set_table(&mut l, 0, 0, &s).unwrap();
    assert_eq!((l.sheets[0].tables[0].range, shown(&l, "A5")), (Range::read("A1:C4").unwrap(), String::new()));
}

/// The total of a column of euros is in euros; how many there are, not.
#[test]
fn a_total_has_the_format_of_its_column() {
    let (mut l, mut e) = sales();
    e.style(&mut l, 0, Range::read("C2:C4").unwrap(), &|_, _| vec![crate::stylize::Restyle::Format("0.00\\ \"€\"".into())]).unwrap();
    let mut s = Settings::of(&l.sheets[0].tables[0]);
    s.totals = true;
    e.set_table(&mut l, 0, 0, &s).unwrap();
    assert_eq!(shown(&l, "C5"), "5,00 €");
    e.set_total(&mut l, 0, 0, 2, Total::Function(Function::Count)).unwrap();
    assert_eq!(shown(&l, "C5"), "3");
    e.set_total(&mut l, 0, 0, 2, Total::Function(Function::Max)).unwrap();
    assert!(shown(&l, "C5").ends_with(" €"));
    let (m, ..) = reread(&l, &mut e);
    assert!(shown(&m, "C5").ends_with(" €"));
    for _ in 0..3 {
        e.undo(&mut l, false);
    }
    assert_eq!((shown(&l, "C5"), l.sheets[0].tables[0].totals), (String::new(), false));
}

/// Hours that add up to more than a day are not started again; those of a date, and the largest one, are as they were.
#[test]
fn a_total_of_hours_goes_beyond_a_day() {
    let (mut l, mut e) = sales();
    let put = |l: &mut Workbook, e: &mut Editor| e.write(l, 0, ["8:30", "9:15", "10:45"].iter().enumerate().map(|(k, t)| (k as u32 + 1, 2, t.to_string())).collect()).unwrap();
    put(&mut l, &mut e);
    e.style(&mut l, 0, Range::read("C2:C4").unwrap(), &|_, _| vec![crate::stylize::Restyle::Format("h:mm".into())]).unwrap();
    let mut s = Settings::of(&l.sheets[0].tables[0]);
    s.totals = true;
    e.set_table(&mut l, 0, 0, &s).unwrap();
    let code = |l: &Workbook| l.styles.format(l.sheets[0].style(4, 2)).code().to_string();
    assert_eq!((shown(&l, "C5"), code(&l)), ("28:30".into(), "[h]:mm".into()));
    assert_eq!(shown(&reread(&l, &mut e).0, "C5"), "28:30");
    let total = |l: &mut Workbook, e: &mut Editor, x| {
        e.set_total(l, 0, 0, 2, Total::Function(x)).unwrap();
        shown(l, "C5")
    };
    assert_eq!(total(&mut l, &mut e, Function::Max), "10:45");
    assert_eq!(total(&mut l, &mut e, Function::Count), "3");
    assert_eq!((total(&mut l, &mut e, Function::Average), code(&l)), ("9:30".into(), "h:mm".into()));
    assert_eq!(total(&mut l, &mut e, Function::Sum), "28:30");
    // The format that somebody gave it stays.
    e.style(&mut l, 0, Range::read("C5").unwrap(), &|_, _| vec![crate::stylize::Restyle::Format("h:mm:ss".into())]).unwrap();
    assert_eq!(total(&mut l, &mut e, Function::Sum), "4:30:00");
}

/// An amount typed without cents, the last one, does not take them from the total; nor a cell without a format, the currency.
#[test]
fn a_total_has_the_decimals_of_its_column() {
    let euros = |cents: bool| if cents { "#,##0.00\\ \"€\"" } else { "#,##0\\ \"€\"" };
    for (codes, total) in [
        ([euros(true), euros(true), euros(false)], "5,00 €"),
        ([euros(true), euros(false), "General"], "5,00 €"),
        ([euros(false); 3], "5 €"),
        // Of another kind, the last one says it.
        (["0.000", "0.00%", euros(false)], "5 €"),
    ] {
        let (mut l, mut e) = sales();
        for (f, c) in codes.iter().enumerate() {
            e.style(&mut l, 0, Range::single(f as u32 + 1, 2), &|_, _| vec![crate::stylize::Restyle::Format(c.to_string())]).unwrap();
        }
        let mut s = Settings::of(&l.sheets[0].tables[0]);
        s.totals = true;
        e.set_table(&mut l, 0, 0, &s).unwrap();
        assert_eq!(shown(&l, "C5"), total, "{codes:?}");
        e.set_total(&mut l, 0, 0, 2, Total::Function(Function::Count)).unwrap();
        assert_eq!(shown(&l, "C5"), "3", "{codes:?}");
    }
}
#[test]
fn back_to_a_range() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(6, 0, "=SUMA(Tabla1[Uds])".into()), (1, 4, "=Tabla1[[#This Row],[Uds]]*2".into()), (7, 0, "=FILAS(Tabla1)".into())]).unwrap();
    e.table_to_range(&mut l, 0, 0).unwrap();
    assert!(l.sheets[0].tables.is_empty());
    assert_eq!((l.sheets[0].formula(7, 0).as_deref(), shown(&l, "A8")), (Some("ROWS($A$2:$C$4)"), "3".into()));
    assert_eq!(l.sheets[0].formula(6, 0).as_deref(), Some("SUM($B$2:$B$4)"));
    assert_eq!(shown(&l, "A7"), "6");
    // The look stays as formats.
    let st = l.styles.style(l.sheets[0].style(0, 0));
    assert_eq!(st.fill, Some(0x4472C4));
    let (m, _, mut q) = reread(&l, &mut e);
    assert!(m.sheets[0].tables.is_empty() && !q.exists("xl/tables/table1.xml"));
    let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(!x.contains("tablePart"), "{x}");
}

#[test]
fn resized() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(0, 4, "Nota".into())]).unwrap();
    e.resize_table(&mut l, 0, 0, Range::read("A1:E3").unwrap()).unwrap();
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, t.columns.len(), t.columns[3].as_str(), t.columns[4].as_str()), (Range::read("A1:E3").unwrap(), 5, "Columna4", "Nota"));
    assert_eq!(shown(&l, "D1"), "Columna4");
    assert!(e.resize_table(&mut l, 0, 0, Range::read("A2:E3").unwrap()).is_err());
}

#[test]
fn inserted_rows_keep_the_table_whole() {
    let (mut l, mut e) = sales();
    e.insert(&mut l, 0, crate::edit::Axis2::Rows, 2, 2).unwrap();
    assert_eq!(l.sheets[0].tables[0].range, Range::read("A1:C6").unwrap());
    e.write(&mut l, 0, vec![(8, 0, "=FILAS(Tabla1[Uds])".into())]).unwrap();
    assert_eq!(shown(&l, "A9"), "5");
}

fn columns(e: &mut Editor, l: &mut Workbook, en: u32, n: i64) {
    e.insert(l, 0, crate::edit::Axis2::Columns, en, n).unwrap();
}

#[test]
fn inserted_columns_go_into_the_table() {
    let (mut l, mut e) = sales();
    e.set_total(&mut l, 0, 0, 2, Total::Function(Function::Sum)).unwrap();
    let mut v = l.sheets[0].tables.clone();
    v[0].calculated[2] = Some("Tabla1[[#This Row],[Uds]]*B2".into());
    e.unrecorded(|e| e.swap_tables(&mut l, 0, v));
    e.write(&mut l, 0, vec![(7, 0, "=SUMA(Tabla1[[Producto]:[Precio]])".into()), (8, 0, "=SUMA(Tabla1[Precio])".into())]).unwrap();
    e.filter_table_values(&mut l, 0, 0, 2, Some(vec!["1".into(), "1,5".into()])).unwrap();
    let before = l.sheets[0].tables.clone();
    columns(&mut e, &mut l, 1, 2);
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, t.columns.join("|")), (Range::read("A1:E5").unwrap(), "Producto|Columna2|Columna3|Uds|Precio".to_string()));
    assert_eq!((shown(&l, "B1"), shown(&l, "E5"), shown(&l, "A9")), ("Columna2".into(), "2,5".into(), "5".into()));
    assert_eq!(t.totals_row[4], Total::Function(Function::Sum));
    assert_eq!(t.calculated[4].as_deref(), Some("Tabla1[[#This Row],[Uds]]*D2"));
    let g = t.filter.as_ref().unwrap();
    assert_eq!((g.range, g.criteria.keys().copied().collect::<Vec<_>>()), (Range::read("A1:E4").unwrap(), vec![4]));
    assert!(l.sheets[0].filtered(3));
    // Read again it is the same, and the columns keep their ids.
    let (m, _, mut q) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].tables, l.sheets[0].tables);
    let x = String::from_utf8(q.part("xl/tables/table1.xml").unwrap()).unwrap();
    assert!(x.contains("<tableColumn id=\"4\" name=\"Columna2\"/><tableColumn id=\"5\" name=\"Columna3\"/><tableColumn id=\"2\" name=\"Uds\"") && x.contains("colId=\"4\""), "{x}");
    e.undo(&mut l, false);
    assert_eq!((l.sheets[0].tables == before, shown(&l, "B1")), (true, "Uds".to_string()));
    e.undo(&mut l, true);
    assert_eq!(l.sheets[0].tables[0].columns.len(), 5);
    // At its left edge it moves whole, and right after it nothing changes.
    columns(&mut e, &mut l, 0, 1);
    assert_eq!((l.sheets[0].tables[0].range, l.sheets[0].tables[0].columns.len()), (Range::read("B1:F5").unwrap(), 5));
    columns(&mut e, &mut l, 6, 1);
    assert_eq!(l.sheets[0].tables[0].range, Range::read("B1:F5").unwrap());
}

#[test]
fn deleted_columns_leave_the_table() {
    let (mut l, mut e) = sales();
    e.set_total(&mut l, 0, 0, 2, Total::Function(Function::Sum)).unwrap();
    e.write(&mut l, 0, vec![(7, 0, "=SUMA(Tabla1[[Producto]:[Uds]])".into()), (8, 0, "=SUMA(Tabla1[Uds])".into()), (9, 0, "=SUMA(Tabla1[Precio])".into())]).unwrap();
    e.filter_table_values(&mut l, 0, 0, 1, Some(vec!["2".into()])).unwrap();
    assert!(l.sheets[0].filtered(2));
    let before = l.sheets[0].tables.clone();
    columns(&mut e, &mut l, 1, -1);
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, t.columns.join("|"), t.column_ids.clone()), (Range::read("A1:B5").unwrap(), "Producto|Precio".to_string(), vec![1, 3]));
    // Its filter goes with it.
    assert!(!l.sheets[0].filtered(2) && l.sheets[0].height.size(2) > 0. && t.filter.as_ref().unwrap().criteria.is_empty());
    assert_eq!(l.sheets[0].formula(7, 0).as_deref(), Some("SUM(Tabla1[Producto])"));
    assert_eq!(l.sheets[0].formula(8, 0).as_deref(), Some("SUM(#REF!)"));
    assert_eq!((shown(&l, "A9"), shown(&l, "A10"), shown(&l, "B5")), ("#¡REF!".into(), "5".into(), "5".into()));
    let (m, ..) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].tables, l.sheets[0].tables);
    e.undo(&mut l, false);
    assert!(l.sheets[0].tables == before && l.sheets[0].filtered(2));
    assert_eq!(l.sheets[0].formula(8, 0).as_deref(), Some("SUM(Tabla1[Uds])"));
    // Deleting from before the table to its middle, and then all that is left.
    columns(&mut e, &mut l, 0, 1);
    columns(&mut e, &mut l, 0, -2);
    assert_eq!((l.sheets[0].tables[0].range, l.sheets[0].tables[0].columns.join("|")), (Range::read("A1:B5").unwrap(), "Uds|Precio".to_string()));
    e.write(&mut l, 0, vec![(8, 4, "=SUMA(Tabla1[Precio])".into())]).unwrap();
    columns(&mut e, &mut l, 0, -2);
    assert!(l.sheets[0].tables.is_empty());
    assert_eq!(l.sheets[0].formula(8, 2).as_deref(), Some("SUM(#REF!)"));
    let (m, _, q) = reread(&l, &mut e);
    assert!(m.sheets[0].tables.is_empty() && !q.exists("xl/tables/table1.xml") && m.sheets[0].height.size(2) > 0.);
    e.undo(&mut l, false);
    assert_eq!(l.sheets[0].tables.len(), 1);
}

#[test]
fn header_row_off_and_on() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(6, 0, "=SUMA(Tabla1[Uds])".into()), (6, 1, "=Tabla1[[#Encabezados];[Uds]]".into()), (6, 2, "=FILAS(Tabla1[#Todo])".into())]).unwrap();
    e.filter_table_values(&mut l, 0, 0, 1, Some(vec!["2".into()])).unwrap();
    let set = |e: &mut Editor, l: &mut Workbook, on: bool| {
        let mut s = Settings::of(&l.sheets[0].tables[0]);
        (s.header, s.filter_buttons) = (on, on);
        e.set_table(l, 0, 0, &s).unwrap();
    };
    set(&mut e, &mut l, false);
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, t.header, t.filter.is_none(), t.columns[1].as_str()), (Range::read("A2:C4").unwrap(), false, true, "Uds"));
    assert_eq!((shown(&l, "B1"), shown(&l, "A7"), shown(&l, "B7"), shown(&l, "C7")), ("".into(), "6".into(), "#¡REF!".into(), "3".into()));
    assert!(l.sheets[0].height.size(2) > 0.);
    let (m, _, mut q) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].tables, l.sheets[0].tables);
    let x = String::from_utf8(q.part("xl/tables/table1.xml").unwrap()).unwrap();
    assert!(x.contains("headerRowCount=\"0\"") && !x.contains("autoFilter"), "{x}");
    // Its first row is one of data, and it still grows without inventing names in the cells.
    e.write(&mut l, 0, vec![(4, 1, "4".into()), (1, 3, "x".into())]).unwrap();
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, t.columns[3].as_str(), shown(&l, "A7"), shown(&l, "D2")), (Range::read("A2:D5").unwrap(), "Columna4", "10".to_string(), "x".to_string()));
    // Back in the row that was left empty.
    set(&mut e, &mut l, true);
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, shown(&l, "B1"), shown(&l, "D1"), shown(&l, "B7"), shown(&l, "C7")), (Range::read("A1:D5").unwrap(), "Uds".to_string(), "Columna4".to_string(), "Uds".to_string(), "5".to_string()));
    assert_eq!(t.filter.as_ref().map(|g| g.range), Some(t.range));
    // With something above, the table moves down.
    set(&mut e, &mut l, false);
    e.write(&mut l, 0, vec![(0, 2, "nota".into())]).unwrap();
    // Typing right above does not make it grow.
    set(&mut e, &mut l, true);
    let t = &l.sheets[0].tables[0];
    assert_eq!((t.range, shown(&l, "C1"), shown(&l, "B2"), shown(&l, "B3")), (Range::read("A2:D6").unwrap(), "nota".to_string(), "Uds".to_string(), "2".to_string()));
    let (m, ..) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].tables, l.sheets[0].tables);
    e.undo(&mut l, false);
    assert_eq!((l.sheets[0].tables[0].range, l.sheets[0].tables[0].header), (Range::read("A2:D5").unwrap(), false));
}

#[test]
fn filtered_by_color() {
    let (mut l, mut e) = sales();
    e.style(&mut l, 0, Range::read("A3").unwrap(), &|_, _| vec![crate::Restyle::Fill(Some(0xFF0000))]).unwrap();
    let c = l.table_filter_colors(&l.sheets[0], 0, 0);
    assert_eq!(c, [vec![None, Some(0xFF0000)], vec![]]);
    e.filter_table_color(&mut l, 0, 0, 0, true, Some(0xFF0000)).unwrap();
    assert!(l.sheets[0].filtered(1) && !l.sheets[0].filtered(2) && l.sheets[0].filtered(3));
    // Together with another column.
    e.filter_table_values(&mut l, 0, 0, 1, Some(vec!["2".into()])).unwrap();
    assert!((1..4).all(|f| l.sheets[0].filtered(f)));
    let (m, _, mut q) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].tables, l.sheets[0].tables);
    let x = String::from_utf8(q.part("xl/tables/table1.xml").unwrap()).unwrap();
    assert!(x.contains("<filterColumn colId=\"0\"><colorFilter dxfId=\"0\"/></filterColumn><filterColumn colId=\"1\">"), "{x}");
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert!((1..4).all(|f| !l.sheets[0].filtered(f)));
}

#[test]
fn filtered_by_its_buttons() {
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(6, 0, "=SUBTOTAL(109;Tabla1[Uds])".into())]).unwrap();
    let (v, _) = l.table_filter_options(&l.sheets[0], 0, 0);
    assert_eq!(v.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Huevos", "Leche", "Pan"]);
    e.filter_table(&mut l, 0, 0, 0, Some(crate::filter::Criterion::Values(["pan".to_string(), "leche".to_string()].into()))).unwrap();
    assert!(l.sheets[0].filtered(3) && !l.sheets[0].filtered(1) && !l.sheets[0].filtered(2));
    assert_eq!(shown(&l, "A7"), "5");
    let (m, ..) = reread(&l, &mut e);
    assert_eq!(m.sheets[0].tables[0].filter, l.sheets[0].tables[0].filter);
    assert!(m.sheets[0].height.size(3) == 0.);
    // Without buttons all the rows come back.
    let mut s = Settings::of(&l.sheets[0].tables[0]);
    s.filter_buttons = false;
    e.set_table(&mut l, 0, 0, &s).unwrap();
    assert!(l.sheets[0].tables[0].filter.is_none() && l.sheets[0].height.size(3) > 0.);
    e.undo(&mut l, false);
    assert!(l.sheets[0].height.size(3) == 0.);
    e.undo(&mut l, false);
    assert!(l.sheets[0].height.size(3) > 0. && l.sheets[0].tables[0].filter.as_ref().unwrap().criteria.is_empty());
}

/// Typing right below a table of 100.000 rows does not go through the whole table.
#[test]
#[ignore]
fn typing_below_a_big_table() {
    let n = 100_000u32;
    let (mut l, mut e) = book(&[&["Id", "Uds", "Precio", "Importe"]]);
    let mut v = vec![];
    for f in 1..=n {
        v.extend([(f, 0, f.to_string()), (f, 1, (f % 13).to_string()), (f, 2, (f % 7).to_string())]);
    }
    e.write(&mut l, 0, v).unwrap();
    e.create_table(&mut l, 0, Range { f0: 0, c0: 0, f1: n, c1: 3 }, true, None).unwrap();
    e.write(&mut l, 0, (1..=n).map(|f| (f, 3, "=[@Uds]*[@Precio]".to_string())).collect()).unwrap();
    let mut t = l.sheets[0].tables.clone();
    t[0].calculated[3] = Some("Tabla1[[#This Row],[Uds]]*Tabla1[[#This Row],[Precio]]".into());
    e.unrecorded(|e| e.swap_tables(&mut l, 0, t));
    e.write(&mut l, 0, vec![(n + 3, 5, "=SUMA(Tabla1[Uds])".into())]).unwrap();
    let mut worst = std::time::Duration::ZERO;
    for k in 0..20 {
        let s = std::time::Instant::now();
        e.write(&mut l, 0, vec![(n + 1 + k, 1, "3".into())]).unwrap();
        worst = worst.max(s.elapsed());
    }
    eprintln!("worst keystroke below the table: {worst:?}");
    assert_eq!(l.sheets[0].tables[0].range.f1, n + 20);
    assert_eq!(l.sheets[0].formula(n + 5, 3).as_deref(), Some("Tabla1[[#This Row],[Uds]]*Tabla1[[#This Row],[Precio]]"));
}

/// The styles are in the file, and in its list of kinds, but the workbook does not point to them:
/// the new ones take their place, and are not said twice.
#[test]
fn styles_that_the_workbook_does_not_name() {
    let (l, mut e) = sales();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let rels = "xl/_rels/workbook.xml.rels";
    let x = String::from_utf8(q.part(rels).unwrap()).unwrap();
    let i = x[..x.find("styles.xml").unwrap()].rfind("<Relationship ").unwrap();
    let end = i + x[i..].find("/>").unwrap() + 2;
    q.set(rels, format!("{}{}", &x[..i], &x[end..]).into_bytes());
    let mut q = ooxml::Package::from_bytes(q.write().unwrap()).unwrap();
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.table_to_range(&mut l, 0, 0).unwrap();
    testdir::package::check("without its table", &e.bytes(&l).unwrap());
}
/// A relationship with a kind that is not known, but that points to the table.
#[test]
fn a_table_with_a_strange_relationship() {
    let (l, mut e) = sales();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let rels = "xl/worksheets/_rels/sheet1.xml.rels";
    let x = String::from_utf8(q.part(rels).unwrap()).unwrap();
    assert!(x.contains("relationships/table\""));
    q.set(rels, x.replace("http://schemas.openxmlformats.org/officeDocument/2006/relationships/table\"", "strange\"").into_bytes());
    let mut q = ooxml::Package::from_bytes(q.write().unwrap()).unwrap();
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    assert_eq!(l.sheets[0].tables.len(), 1);
    let mut e = Editor::from_package(q).unwrap();
    e.table_to_range(&mut l, 0, 0).unwrap();
    testdir::package::check("without its table", &e.bytes(&l).unwrap());
}

#[test]
fn the_name_on_its_own_follows_the_table() {
    use crate::validation::{Class, Validation};
    let (mut l, mut e) = sales();
    e.write(&mut l, 0, vec![(6, 0, "=FILAS(tabla1)".into())]).unwrap();
    e.define_name(&mut l, None, "Todo", None, "Tabla1").unwrap();
    let v = Validation { class: Class::Own, f1: "ROWS(Tabla1)>E1".into(), ..Default::default() };
    e.validate(&mut l, 0, Range::read("E1:E3").unwrap(), Some(v)).unwrap();
    e.tail(&mut l, 0, |a, pre| {
        for x in Tree::read(b"<r><conditionalFormatting sqref=\"F1:F2\"><cfRule type=\"expression\" priority=\"1\"><formula>F1&gt;ROWS(Tabla1)</formula></cfRule></conditionalFormatting></r>").unwrap().root.elems() {
            assert!(pre.is_empty());
            let at = a.root.children.iter().position(|c| matches!(c, ooxml::tree::Child::E(e) if e.is("dataValidations"))).unwrap();
            a.root.children.insert(at, ooxml::tree::Child::E(x.clone()));
        }
        Ok(())
    })
    .unwrap();
    // A pivot table that takes its data from the table.
    let mut d = crate::pivot::Definition::fresh(0, Range::read("A1:C4").unwrap());
    d.rows = vec![0];
    d.values = vec![crate::pivot::Data::new(1, crate::pivot::Function::Sum)];
    e.create_pivot(&mut l, &d, crate::pivot_edit::Target::NewSheet).unwrap();
    e.dump(&l).unwrap();
    let cache: String = e.package.names().find(|n| n.starts_with("xl/pivotcache/pivotcachedefinition") && n.ends_with(".xml")).unwrap().into();
    let mut a = Tree::read(&e.package.part(&cache).unwrap()).unwrap();
    a.root.walk_mut(&mut |x| {
        if x.is("worksheetSource") {
            x.remove_attr("ref");
            x.remove_attr("sheet");
            x.set_attr("name", "Tabla1");
        }
    });
    e.package.set(&cache, a.write());

    let mut s = Settings::of(&l.sheets[0].tables[0]);
    s.name = "Compras".into();
    e.set_table(&mut l, 0, 0, &s).unwrap();
    let check = |l: &Workbook, e: &mut Editor, n: &str| {
        assert_eq!(l.sheets[0].formula(6, 0), Some(format!("ROWS({n})").into()));
        assert_eq!(shown(l, "A7"), "3");
        assert_eq!(l.names.iter().find(|x| x.name == "Todo").unwrap().formula, n);
        assert_eq!(l.sheets[0].validations[0].f1, format!("ROWS({n})>E1"));
        let x = String::from_utf8(e.package.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(x.contains(&format!("F1&gt;ROWS({n})")), "{x}");
        assert_eq!(e.read_pivot(l, 1, 0).unwrap().origin, Range::read("A1:C4").unwrap());
    };
    check(&l, &mut e, "Compras");
    let (l2, mut e2, _) = reread(&l, &mut e);
    check(&l2, &mut e2, "Compras");
    e.undo(&mut l, false);
    assert_eq!(l.sheets[0].validations[0].f1, "ROWS(Tabla1)>E1");
    // As normal cells, what named it names its cells.
    e.table_to_range(&mut l, 0, 0).unwrap();
    assert_eq!(l.sheets[0].validations[0].f1, "ROWS(Hoja1!$A$2:$C$4)>E1");
    assert_eq!(e.read_pivot(&l, 1, 0).unwrap().origin, Range::read("A1:C4").unwrap());
}

/// Moving cells over a header would leave the column with a name that its cell does not say.
#[test]
fn cells_are_not_moved_over_the_header_of_a_table() {
    let b = crate::blank::template("Hoja1").write().unwrap();
    let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let r = |s: &str| Range::read(s).unwrap();
    e.write(&mut l, 0, [(0, 0, "Uno"), (0, 1, "Dos"), (1, 0, "1"), (1, 1, "2"), (4, 0, "7")].map(|x| (x.0, x.1, x.2.to_string())).to_vec()).unwrap();
    e.create_table(&mut l, 0, r("A1:B3"), true, None).unwrap();
    assert!(e.drag_cells(&mut l, 0, r("A5"), r("A1"), false).is_err());
    assert!(e.drag_cells(&mut l, 0, r("A5"), r("A1"), true).is_err());
    // Nor when it only covers a piece of it, blank or not, nor from another sheet.
    assert!(e.drag_cells(&mut l, 0, r("A5:A6"), r("B1"), false).is_err());
    assert!(e.drag_cells(&mut l, 0, r("E1:F2"), r("B1"), false).is_err());
    assert!(e.drag_cells(&mut l, 0, r("A1"), r("D8"), false).is_err());
    assert!(e.drag_cells(&mut l, 0, r("A1:A3"), r("D8"), false).is_err());
    e.add_sheet(&mut l, 0).unwrap();
    e.write(&mut l, 1, vec![(0, 0, "9".into()), (1, 0, "8".into())]).unwrap();
    for (from, to) in [("A1", "A1"), ("A1:A2", "B1"), ("A2:C3", "B1"), ("D1:D2", "A1")] {
        let what = Editor::copy(&l, 1, r(from), String::new(), true);
        assert!(e.paste(&mut l, 0, r(to), &what, false).is_err(), "{from} {to}");
    }
    assert_eq!((l.visible(&l.sheets[0], 0, 0), l.visible(&l.sheets[0], 0, 1)), ("Uno".into(), "Dos".into()));
    // Over its data, and the whole of it, yes.
    e.drag_cells(&mut l, 0, r("A5"), r("A2"), false).unwrap();
    e.drag_cells(&mut l, 0, r("A1:B3"), r("B2:C4"), false).unwrap();
    assert_eq!((l.sheets[0].tables[0].range, l.visible(&l.sheets[0], 2, 1)), (r("B2:C4"), "7".into()));
}

/// A column that is put in, or typed beside, has a name of its own, and it is a text.
#[test]
fn new_columns_do_not_share_a_name() {
    let (mut l, mut e) = book(&[&["Uno", "Dos"], &["1", "2"]]);
    let r = |s: &str| Range::read(s).unwrap();
    e.create_table(&mut l, 0, r("A1:B2"), true, None).unwrap();
    e.write(&mut l, 0, vec![(1, 2, "3".into())]).unwrap();
    assert_eq!(l.sheets[0].tables[0].columns, ["Uno", "Dos", "Columna3"]);
    e.insert(&mut l, 0, Axis2::Columns, 2, 1).unwrap();
    assert_eq!(l.sheets[0].tables[0].columns, ["Uno", "Dos", "Columna32", "Columna3"]);
    e.write(&mut l, 0, vec![(0, 4, "12,40 €".into())]).unwrap();
    assert_eq!(l.sheets[0].tables[0].columns[4], "12,40 €");
    assert!(matches!(crate::eval::cell_value(&l, &l.sheets[0], 0, 4), Value::Txt(t) if t == "12,40 €"));
}

/// Days added up, or how far apart they are, are not a day of 1900; the last of them is a day.
#[test]
fn the_totals_of_some_days() {
    use crate::tables::Function::*;
    let mut q = crate::blank::template("Uno");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.write(&mut l, 0, ["Alta", "01/01/2026", "03/01/2026"].iter().enumerate().map(|(f, t)| (f as u32, 0, t.to_string())).collect()).unwrap();
    e.create_table(&mut l, 0, Range::read("A1:A3").unwrap(), true, None).unwrap();
    for (x, t) in [(StdDev, "1,414213562"), (Max, "03/01/2026"), (StdDev, "1,414213562"), (Average, "02/01/2026"), (Sum, "92048")] {
        e.set_total(&mut l, 0, 0, 0, Total::Function(x)).unwrap();
        assert_eq!(l.visible(&l.sheets[0], 3, 0), t, "{x:?}");
    }
}

/// The names that a table puts in empty cells with large letters make their row grow, and it is undone.
#[test]
fn a_table_with_large_letters_in_its_names() {
    let (mut l, mut e) = book(&[&["", ""], &["1", "2"]]);
    e.style(&mut l, 0, Range::read("A1").unwrap(), &|_, _| vec![crate::stylize::Restyle::Size(40.)]).unwrap();
    let was = l.sheets[0].height.size(0);
    e.create_table(&mut l, 0, Range::read("A1:B2").unwrap(), true, None).unwrap();
    let grown = l.sheets[0].height.size(0);
    assert!(grown > was + 10., "{was} {grown}");
    let again = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
    assert!((again.sheets[0].height.size(0) - grown).abs() < 1.);
    e.undo(&mut l, false).unwrap();
    assert!((l.sheets[0].height.size(0) - was).abs() < 0.01 && l.sheets[0].tables.is_empty());
}

/// What named a table is `#REF!` once its sheet is deleted, and comes back with it.
#[test]
fn the_table_of_a_deleted_sheet_is_a_broken_reference() {
    let b = crate::blank::template("Hoja1").write().unwrap();
    let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    e.write(&mut l, 0, [(0, 0, "Uno"), (0, 1, "Dos"), (1, 0, "1"), (1, 1, "2"), (2, 0, "7")].map(|x| (x.0, x.1, x.2.to_string())).to_vec()).unwrap();
    let t = e.create_table(&mut l, 0, Range::read("A1:B3").unwrap(), true, None).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.write(&mut l, 1, vec![(0, 0, format!("=SUMA({t}[Uno])")), (1, 0, format!("=FILAS({t})")), (2, 0, format!("=\"{t}\"")), (3, 0, "=A1+1".into())]).unwrap();
    let said = |l: &Workbook| {
        let h = l.sheets.last().unwrap();
        (0..4).map(|f| (h.formula(f, 0).unwrap(), l.visible(h, f, 0))).collect::<Vec<_>>()
    };
    let was = said(&l);
    assert_eq!(was.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["8", "2", &t, "9"]);
    let one = |f: &str, v: &str| (f.to_string(), v.to_string());
    let lost = [one("SUM(#REF!)", "#¡REF!"), one("ROWS(#REF!)", "#¡REF!"), was[2].clone(), one("A1+1", "#¡REF!")];
    for _ in 0..2 {
        e.remove_sheet(&mut l, 0).unwrap();
        assert_eq!(said(&l), lost);
        let b = e.bytes(&l).unwrap();
        assert_eq!(said(&Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()), lost);
        e.undo(&mut l, false).unwrap();
        assert_eq!((said(&l), l.sheets[0].tables.len()), (was.clone(), 1));
    }
    e.undo(&mut l, true).unwrap();
    assert_eq!(said(&l), lost);
}
/// The brackets of the name of a column are not those of the reference: its formula was left as it was typed, with
/// the function in another language, and gave a wrong name.
#[test]
fn columns_with_brackets_in_their_name() {
    for t in ["a]b", "[a", "]]>", "a'#b", "a[1]"] {
        let (mut l, mut e) = sales();
        e.write(&mut l, 0, vec![(0, 1, t.into())]).unwrap();
        let name = crate::tables::escape_item(t);
        e.write(&mut l, 0, vec![(6, 0, format!("=SUMA(Tabla1[{name}];1)"))]).unwrap();
        let (m, ..) = reread(&l, &mut e);
        for l in [&l, &m] {
            assert_eq!((l.sheets[0].formula(6, 0), shown(l, "A7")), (Some(format!("SUM(Tabla1[{name}],1)")), "7".into()), "{t}");
            assert_eq!(l.editable(&l.sheets[0], 6, 0), format!("=SUMA(Tabla1[{name}];1)"));
        }
    }
}
