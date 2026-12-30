use super::super::tests::Bench;
use super::*;

fn sheet(b: &mut Bench) -> std::sync::Arc<::spreadsheet::Sheet> {
    b.app.sheet_view().unwrap().sheet().unwrap()
}
fn seen(b: &mut Bench, a1: &str) -> String {
    let (f, c) = ::spreadsheet::cell_ref(a1).unwrap();
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.workbook.sheets[v.idx], f, c)
}
/// Ctrl+Alt+T: in Spanish Ctrl+T centres and Ctrl+L replaces.
fn table_key(b: &mut Bench) {
    b.app.key(Key::Char('t'), Mods { ctrl: true, alt: true, ..Mods::default() }, None);
    b.paint();
}
fn act(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}

#[test]
fn made_with_its_key_and_designed() {
    let mut b = Bench::table();
    table_key(&mut b);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(RANGE), "A1:B5");
    // Light 9.
    act(&mut b, Act::Choose(STYLE, 9));
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    let t = sheet(&mut b).tables[0].clone();
    assert_eq!((t.name.as_str(), t.range, t.style.as_deref()), ("Tabla1", Range::read("A1:B5").unwrap(), Some("TableStyleLight9")));
    // Inside the table the same key opens its design.
    b.app.sheet_view().unwrap().choose(Range::read("B3").unwrap());
    table_key(&mut b);
    let d = b.app.dialog.as_mut().unwrap();
    assert_eq!(d.text(NAME), "Tabla1");
    d.set(NAME, "Ventas2026");
    act(&mut b, Act::Toggle(TOTALS));
    act(&mut b, Act::Choose(TOTAL, 2));
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    let t = sheet(&mut b).tables[0].clone();
    assert_eq!((t.name.as_str(), t.totals, t.range), ("Ventas2026", true, Range::read("A1:B6").unwrap()));
    assert_eq!(seen(&mut b, "B6"), "10,5");
    // One step.
    b.key(Key::Char('z'), true);
    assert_eq!(sheet(&mut b).tables[0].name, "Tabla1");
    // The name box knows it.
    let v = b.app.sheet_view().unwrap();
    assert_eq!(::spreadsheet::names::range_of(&v.workbook, "tabla1", 0), Some((0, Range::read("A2:B5").unwrap())));
}

#[test]
fn filtered_from_the_header() {
    let mut b = Bench::table();
    table_key(&mut b);
    act(&mut b, Act::Accept);
    let tag = TABLE_BUTTON;
    b.action(Action::FilterMenu(tag));
    assert!(b.app.filter.is_some());
    // Only «Norte»: the values are Este, Norte, Sur.
    b.app.mark_filter(None);
    b.app.mark_filter(Some(1));
    b.app.accept_filter();
    b.paint();
    let h = sheet(&mut b);
    let shown: Vec<u32> = (0..5).filter(|f| h.height.size(*f) > 0.).collect();
    assert_eq!(shown, [0, 1, 3]);
    assert!(h.tables[0].filter.as_ref().is_some_and(|g| !g.criteria.is_empty()));
}

/// The filter key puts and takes away the buttons of the table where the cursor is, and what they hid.
#[test]
fn the_filter_key_works_in_a_table() {
    let mut b = Bench::table();
    table_key(&mut b);
    act(&mut b, Act::Accept);
    b.action(Action::FilterMenu(TABLE_BUTTON));
    b.app.mark_filter(None);
    b.app.mark_filter(Some(1));
    b.app.accept_filter();
    b.paint();
    let hidden = |b: &mut Bench| (0..5).filter(|f| sheet(b).height.size(*f) == 0.).count();
    assert_eq!(hidden(&mut b), 2);
    assert!(b.app.filtered_here());
    b.action(Action::Filter);
    assert!(!b.app.filtered_here());
    assert_eq!((hidden(&mut b), sheet(&mut b).tables[0].filter.is_none(), sheet(&mut b).filter.is_none()), (0, true, true));
    b.action(Action::Filter);
    assert_eq!(sheet(&mut b).tables[0].filter.as_ref().map(|g| (g.range, g.criteria.len())), Some((Range::read("A1:B5").unwrap(), 0)));
    // Each time is one step.
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    assert_eq!((hidden(&mut b), sheet(&mut b).tables[0].filter.is_some()), (2, true));
}

#[test]
fn header_row_and_colors() {
    let mut b = Bench::table();
    table_key(&mut b);
    act(&mut b, Act::Accept);
    b.app.edit(|e, v| e.style(&mut v.workbook, 0, Range::read("A3").unwrap(), &|_, _| vec![::spreadsheet::Restyle::Fill(Some(0xFFFF00))]));
    b.action(Action::FilterMenu(TABLE_BUTTON));
    let color = Action::Data(data::DataAction::Tool(data_tools::Tool::FilterColor(TABLE_BUTTON, true, Some(0xFFFF00))));
    assert!(b.app.areas.iter().any(|z| z.1 == color), "its colours are offered");
    b.action(color);
    let h = sheet(&mut b);
    assert_eq!((0..5).filter(|f| h.height.size(*f) > 0.).collect::<Vec<_>>(), [0, 2]);
    // Without the header the filter goes, and with it again its buttons are back.
    for on in [false, true] {
        b.app.sheet_view().unwrap().choose(Range::read("B3").unwrap());
        b.app.open_table_design();
        b.paint();
        act(&mut b, Act::Toggle(HEADER));
        let d = b.app.dialog.as_mut().unwrap();
        let r = sheet_range(d.text(RANGE));
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        let t = sheet(&mut b).tables[0].clone();
        assert_eq!((t.header, t.filter.is_some(), t.range.f0), (on, on, if on { r.f0 - 1 } else { r.f0 + 1 }));
    }
    assert_eq!(seen(&mut b, "A1"), "Region");
}
/// As it opens, Table design is nothing to undo; nor is taking away a validation that is not there.
#[test]
fn accepted_as_it_is() {
    let mut b = Bench::table();
    table_key(&mut b);
    act(&mut b, Act::Accept);
    let l = b.app.sheet_view().unwrap().workbook.clone();
    let file = b.app.tabs[0].editor.as_mut().unwrap().bytes(&l).unwrap();
    for design in [true, false] {
        let mut b = Bench::new();
        b.open("t.xlsx", &file);
        b.app.sheet_view().unwrap().choose(Range::read("B3").unwrap());
        b.paint();
        if design {
            b.app.open_table_design();
        } else {
            b.app.make(Action::Dialog(Act::Open(dialog::Open::Validation)));
        }
        b.paint();
        assert!(b.app.dialog.is_some());
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none() && b.app.appearance().is_some_and(|a| !a.can.0), "{design}");
    }
}
fn sheet_range(s: &str) -> Range {
    Range::read(s).unwrap()
}

#[test]
fn every_style_has_a_preview() {
    let mut b = Bench::table();
    let mut o = vec![];
    let t = crate::LIGHT;
    for k in 0..=table_styles::COUNT as u8 {
        b.app.paint_table_style(&mut o, k, 0b101, [0., 0., 200., 150.], &t);
    }
    assert!(o.len() > 61 * 35);
    assert_eq!(style_names().len(), table_styles::COUNT + 1);
}

/// A book with a table, a totals row and formulas that read it, saved as ODS and read again.
fn ods_round_trip() -> (Vec<u8>, ::spreadsheet::Workbook) {
    let mut b = Bench::table();
    b.app.edit(|e, v| e.create_table(&mut v.workbook, 0, Range::read("A1:B5").unwrap(), true, Some("TableStyleMedium9"))).unwrap();
    b.app.edit(|e, v| e.set_total(&mut v.workbook, 0, 0, 1, Total::Function(::spreadsheet::tables::Function::Sum))).unwrap();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(8, 0, "=SUMA(Tabla1[Ventas])".into()), (1, 4, "=Tabla1[@Ventas]*2".into())])).unwrap();
    let x = b.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
    let (ods, _) = crate::formats::for_saving(std::path::Path::new("a.ods"), std::path::Path::new("a.xlsx"), x).unwrap();
    let p = testdir::shared_file("calc-tables-round-trip.ods");
    std::fs::write(&p, &ods).unwrap();
    let (back, _) = crate::formats::read(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    let mut q = ooxml::Package::from_bytes(back).unwrap();
    (ods, ::spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap())
}

#[test]
fn saved_as_ods_and_read_again() {
    let (ods, l) = ods_round_trip();
    let content = {
        let mut q = ooxml::Package::from_bytes(ods).unwrap();
        String::from_utf8(q.part("content.xml").unwrap()).unwrap()
    };
    assert!(content.contains("table:database-range table:name=\"Tabla1\" table:target-range-address=\"Hoja1.A1:Hoja1.B6\" table:display-filter-buttons=\"true\" calcext:contains-footer=\"true\""), "{content}");
    // References to cells, as LibreOffice understands, and those to the table where only this program looks.
    assert!(!content.split(" table:formula=\"").skip(1).any(|f| f.split('"').next().unwrap().contains("Tabla1[")), "{content}");
    assert!(content.contains(" ro:structured=\"") && content.contains(" table:formula=\"of:=SUM([.$B$2:.$B$5])\""), "{content}");
    let h = &l.sheets[0];
    let t = &h.tables[0];
    assert_eq!((t.name.as_str(), t.range, t.totals, t.columns.clone()), ("Tabla1", Range::read("A1:B6").unwrap(), true, vec!["Region".to_string(), "Ventas".into()]));
    assert_eq!((l.visible(h, 8, 0), l.visible(h, 5, 1), l.visible(h, 1, 4)), ("42".into(), "42".into(), "20".into()));
    // The style is that of the table again, and the cells have only their own format.
    assert_eq!(t.style.as_deref(), Some("TableStyleMedium9"));
    assert!(l.styles.style(h.style(0, 0)).fill.is_none());
    assert_eq!(h.formula(8, 0).as_deref(), Some("SUM(Tabla1[Ventas])"));
}

#[test]
fn pivot_chart_with_its_buttons_and_in_ods() {
    let mut b = Bench::table();
    let mut d = ::spreadsheet::pivot::Definition::fresh(0, Range::read("A1:B5").unwrap());
    (d.rows, d.values) = (vec![0], vec![::spreadsheet::pivot::Data::new(1, ::spreadsheet::pivot::Function::Sum)]);
    b.app.edit(|e, v| e.create_pivot(&mut v.workbook, &d, ::spreadsheet::Target::Cell(0, 0, 4))).unwrap();
    b.app.sheet_view().unwrap().choose(Range::read("E2").unwrap());
    let tool = |t| Action::Data(data::DataAction::Tool(t));
    // Bars from its menu, and then lines.
    b.app.make(tool(data_tools::Tool::Table(3)));
    b.paint();
    assert!(b.app.areas.iter().any(|z| z.1 == tool(data_tools::Tool::PivotChart(1, false))));
    b.action(tool(data_tools::Tool::PivotChart(1, false)));
    let kind = |b: &mut Bench| match &sheet(b).objects[0].content {
        ::spreadsheet::Content::Chart(g) => ooxml::chart::preset::kind_of(g),
        _ => panic!(),
    };
    assert_eq!(kind(&mut b), 1);
    b.app.make(tool(data_tools::Tool::PivotChart(2, true)));
    b.paint();
    assert_eq!(kind(&mut b), 2);
    let buttons = b.app.areas.iter().filter(|z| matches!(z.1, Action::Data(data::DataAction::Tool(data_tools::Tool::PivotField(0, _))))).count();
    assert_eq!(buttons, 2, "value and axis fields");
    // Read on the white of the sheet, whatever the theme.
    b.app.dark = true;
    let mut o = vec![];
    b.app.paint_pivot_charts(&mut o);
    let letters: Vec<u32> = o.iter().filter_map(|c| if let render::Command::Text { color, .. } = c { Some(*color) } else { None }).collect();
    assert!(!letters.is_empty() && letters.iter().all(|c| c & 0xFF < 0x60), "{letters:x?}");
    b.app.dark = false;
    // The button of the axis filters it: without the first item, one row less.
    let rows = |b: &mut Bench| sheet(b).pivots()[0].f1;
    let before = rows(&mut b);
    b.action(tool(data_tools::Tool::PivotField(0, 1)));
    assert!(b.app.filter.is_some());
    b.app.mark_filter(Some(0));
    b.app.accept_filter();
    b.paint();
    assert_eq!((rows(&mut b), b.app.filter.is_none()), (before - 1, true));
    b.key(Key::Char('z'), true);
    assert_eq!(rows(&mut b), before);
    let x = b.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
    let (ods, _) = crate::formats::for_saving(std::path::Path::new("a.ods"), std::path::Path::new("a.xlsx"), x).unwrap();
    let mut q = ooxml::Package::from_bytes(ods.clone()).unwrap();
    let chart = q.names().find(|n| n.ends_with("/content.xml")).unwrap().to_string();
    let c = String::from_utf8(q.part(&chart).unwrap()).unwrap();
    assert!(c.contains("loext:data-pilot-source=\"TablaDinámica1\""), "{c}");
    let p = testdir::shared_file("calc-tables-pivot-chart.ods");
    std::fs::write(&p, &ods).unwrap();
    let (back, _) = crate::formats::read(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    let mut q = ooxml::Package::from_bytes(back).unwrap();
    let l = ::spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let pivot = l.sheets[0].objects.iter().find_map(|o| match &o.content {
        ::spreadsheet::Content::Chart(g) => g.pivot.clone(),
        _ => None,
    });
    assert_eq!(pivot.as_deref(), Some("TablaDinámica1"));
    let o = l.sheets[0].objects.iter().position(|o| matches!(&o.content, ::spreadsheet::Content::Chart(_))).unwrap();
    assert_eq!(l.pivot_chart_fields(0, o).map(|x| x.1.len()), Some(2), "its buttons, read again");
}

#[test]
fn ctrl_t_only_where_it_is_free() {
    let mut b = Bench::table();
    let ctrl = Mods { ctrl: true, ..Mods::default() };
    // Spanish: Ctrl+T still centres and Ctrl+L still replaces.
    b.app.key(Key::Char('t'), ctrl, None);
    b.paint();
    assert!(b.app.dialog.is_none() && sheet(&mut b).tables.is_empty());
    assert_eq!(b.app.appearance().unwrap().align, 1);
    b.app.key(Key::Char('l'), ctrl, None);
    b.paint();
    assert!(b.app.dialog.is_none() && b.app.replacement.is_some());
    assert_eq!(b.app.keys_of(super::super::keys::TABLE), "Ctrl+Alt+T");
    // English: Ctrl+T makes a table, Ctrl+L aligns to the left.
    crate::lang::set_global(crate::lang::Lang::En);
    let mut b = Bench::table();
    b.app.key(Key::Char('l'), ctrl, None);
    b.paint();
    assert!(b.app.dialog.is_none());
    b.app.key(Key::Char('t'), ctrl, None);
    b.paint();
    let made = b.app.dialog.as_ref().map(|d| d.text(RANGE));
    crate::lang::set_global(crate::lang::Lang::Es);
    assert_eq!(made.as_deref(), Some("A1:B5"));
}

/// A chart made from a cell of a table does not have its totals as one more column.
#[test]
fn a_chart_leaves_the_totals_out() {
    let mut b = Bench::table();
    table_key(&mut b);
    act(&mut b, Act::Accept);
    table_key(&mut b);
    act(&mut b, Act::Toggle(TOTALS));
    act(&mut b, Act::Accept);
    b.app.sheet_view().unwrap().choose(Range::read("A3").unwrap());
    b.app.sheet_cmd(Action::Chart(0));
    let h = sheet(&mut b);
    let points: Vec<usize> = h.charts().flat_map(|g| g.1.series().map(|s| s.values.len()).collect::<Vec<_>>()).collect();
    assert_eq!(points, [4]);
}

/// The cell of a total offers its functions, with its arrow and with Alt+Down.
#[test]
fn a_total_offers_its_functions() {
    let mut b = Bench::table();
    table_key(&mut b);
    act(&mut b, Act::Accept);
    table_key(&mut b);
    act(&mut b, Act::Toggle(TOTALS));
    act(&mut b, Act::Accept);
    b.app.sheet_view().unwrap().choose(Range::read("B6").unwrap());
    b.paint();
    assert!(b.app.areas.iter().any(|a| a.1 == Action::Dialog(Act::List)));
    b.app.key(Key::Down, Mods { alt: true, ..Mods::default() }, None);
    b.paint();
    assert!(b.app.menu.is_some());
    b.key(Key::Esc, false);
    b.action(Action::Dialog(Act::List));
    assert!(b.app.menu.is_some());
    b.action(Action::Dialog(Act::Value(2)));
    assert_eq!(seen(&mut b, "B6"), "10,5");
    b.action(Action::Dialog(Act::List));
    b.action(Action::Dialog(Act::Value(0)));
    assert_eq!(seen(&mut b, "B6"), "");
    b.key(Key::Char('z'), true);
    assert_eq!(seen(&mut b, "B6"), "10,5");
    // The one of a row of data is still that of what the column has.
    b.app.sheet_view().unwrap().choose(Range::read("B5").unwrap());
    b.paint();
    assert!(!b.app.areas.iter().any(|a| a.1 == Action::Dialog(Act::List)));
}
