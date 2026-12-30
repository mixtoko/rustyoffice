//! UI tests of the Data menu: pivot tables, outline, CSV import and goal seek.
use super::data::{DataAction, Panel};
use super::tests::Bench;
use super::*;

impl Bench {
    pub(super) fn type_chars(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            self.app.key(Key::Char(c.to_lowercase().next().unwrap()), Mods::default(), Some(&t));
        }
        self.key(Key::Enter, false);
    }
    fn data_workbook(&self) -> &SheetView {
        let Some(View::Sheet(v)) = self.app.view() else { panic!("not a sheet") };
        v
    }
    pub(super) fn cell(&self, a1: &str) -> String {
        let (f, c) = ::spreadsheet::cell_ref(a1).unwrap();
        let v = self.data_workbook();
        v.workbook.visible(&v.sheet().unwrap(), f, c)
    }
    pub(super) fn a(&mut self, a1: &str) {
        let c = self.data_workbook().bbox(::spreadsheet::Range::read(a1).unwrap());
        self.click(c[0] + c[2] / 2., c[1] + c[3] / 2.);
    }
    /// New book with a small table in A1:B5.
    pub(super) fn table() -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        for s in ["Region", "Norte", "Sur", "Norte", "Este"] {
            b.type_chars(s);
        }
        b.a("B1");
        for s in ["Ventas", "10", "20", "5", "7"] {
            b.type_chars(s);
        }
        b.a("A1");
        b
    }
}

#[test]
fn pivot_table_from_menu() {
    let mut b = Bench::table();
    b.action(Action::Dialog(super::dialog::Act::DataMenu));
    b.action(Action::Data(DataAction::Pivot));
    let Some(Panel::Pivot(p)) = &b.app.data.panel else { panic!("no panel") };
    assert_eq!(p.def.origin, ::spreadsheet::Range::read("A1:B5").unwrap());
    // Region to rows with the keyboard, Ventas to values by dragging it.
    b.key(Key::Char('3'), false);
    b.paint();
    let field = b.app.areas.iter().find(|z| z.1 == Action::Data(DataAction::DField(1))).unwrap().0;
    let bbox = b.app.areas.iter().find(|z| z.1 == Action::Data(DataAction::DBox(3))).unwrap().0;
    b.app.move_to(field[0] + 5., field[1] + 5.);
    b.app.press(field[0] + 5., field[1] + 5., Mods::default(), 1);
    b.app.move_to(bbox[0] + 20., bbox[1] + 20.);
    b.paint();
    b.app.release(bbox[0] + 20., bbox[1] + 20.);
    let Some(Panel::Pivot(p)) = &b.app.data.panel else { panic!("no panel") };
    assert_eq!((p.def.rows.clone(), p.def.values.len()), (vec![0], 1));
    b.key(Key::Enter, false);
    assert!(b.app.data.panel.is_none());
    assert_eq!(b.data_workbook().workbook.sheets.len(), 2);
    assert_eq!((b.cell("A1"), b.cell("B1")), ("Region".into(), "Suma de Ventas".into()));
    assert_eq!((b.cell("A2"), b.cell("B2"), b.cell("B3"), b.cell("B5")), ("Este".into(), "7".into(), "15".into(), "42".into()));
    // Change the source, refresh from the right-click menu.
    b.app.sheet_view().unwrap().go_to_sheet(0);
    b.paint();
    b.a("B2");
    b.type_chars("100");
    b.app.sheet_view().unwrap().go_to_sheet(1);
    b.paint();
    b.a("B3");
    let (x, y) = (b.app.mouse.0, b.app.mouse.1);
    b.app.right_click(x, y);
    b.action(Action::Data(DataAction::Refresh));
    assert_eq!(b.cell("B5"), "132");
    // Undo goes back to the old values.
    b.key(Key::Char('z'), true);
    assert_eq!(b.cell("B5"), "42");
    // A row added under the source is asked about.
    let on = |b: &mut Bench, i: usize| {
        b.app.sheet_view().unwrap().go_to_sheet(i);
        b.paint();
    };
    let write = |b: &mut Bench, v: [&str; 2]| {
        on(b, 0);
        for (a, s) in ["A6", "B6"].iter().zip(v) {
            b.a(a);
            b.type_chars(s);
        }
        on(b, 1);
        b.a("B3");
        b.action(Action::Data(DataAction::Refresh));
    };
    write(&mut b, ["Oeste", "1000"]);
    assert!(b.app.prompt.is_some());
    b.app.reply(Action::Data(DataAction::RefreshWith(true)));
    assert_eq!((b.cell("A4"), b.cell("B4"), b.cell("B6")), ("Oeste".into(), "1000".into(), "1132".into()));
    b.key(Key::Char('z'), true);
    b.app.prompt = None;
    b.action(Action::Data(DataAction::Refresh));
    b.app.reply(Action::Data(DataAction::RefreshWith(false)));
    assert_eq!(b.cell("B5"), "132");
    for _ in 0..3 {
        b.key(Key::Char('z'), true);
    }
    on(&mut b, 1);
    assert_eq!(b.cell("B5"), "42");
    // A double click on a value shows its rows in a new sheet; on a label there is none.
    b.a("B3");
    b.app.press(b.app.mouse.0, b.app.mouse.1, Mods::default(), 2);
    b.paint();
    assert_eq!((b.data_workbook().workbook.sheets.len(), b.cell("A1"), b.cell("A2"), b.cell("A4")), (3, "Region".into(), "Norte".into(), "".into()));
    let p = b.app.tabs.last_mut().unwrap();
    let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { panic!("not a sheet") };
    let n = v.idx;
    let see = |l: &::spreadsheet::Workbook| (0..5).flat_map(|f| (0..5).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[n], f, c)).collect::<Vec<_>>();
    let ods = odf::sheets::from_xlsx(&e.bytes(&v.workbook).unwrap()).unwrap().bytes;
    let back = odf::sheets::to_xlsx(&ods).unwrap().bytes;
    assert_eq!(see(&::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(back).unwrap(), &mut |_| {}).unwrap()), see(&v.workbook));
    b.key(Key::Char('z'), true);
    assert_eq!(b.data_workbook().workbook.sheets.len(), 2);
    b.a("A3");
    b.action(Action::Data(DataAction::Behind));
    assert_eq!(b.data_workbook().workbook.sheets.len(), 2);
    // Changing it: Ventas becomes a count.
    b.action(Action::Dialog(super::dialog::Act::DataMenu));
    b.action(Action::Data(DataAction::Pivot));
    b.action(Action::Data(DataAction::DFunction(0)));
    b.paint();
    b.app.dialog_action(super::dialog::Act::Choose(1, 1));
    b.key(Key::Enter, false);
    b.paint();
    b.action(Action::Data(DataAction::Accept));
    assert_eq!((b.cell("B1"), b.cell("B5")), ("Cuenta de Ventas".into(), "4".into()));
}

/// Refresh All computes every pivot table, as in Excel, wherever the cursor is, and it is one step.
#[test]
fn refresh_all_counts_the_pivot_tables() {
    let mut b = Bench::table();
    let on = |b: &mut Bench, i: usize| {
        b.app.sheet_view().unwrap().go_to_sheet(i);
        b.paint();
    };
    for n in 0..2 {
        on(&mut b, n);
        if n == 1 {
            on(&mut b, 1);
            let first = b.data_workbook().workbook.sheets.iter().position(|h| h.name != "Hoja2").unwrap();
            on(&mut b, first);
        }
        b.a("A1");
        b.action(Action::Data(DataAction::Pivot));
        b.key(Key::Char('3'), false);
        b.action(Action::Data(DataAction::DField(1)));
        b.key(Key::Char('4'), false);
        b.action(Action::Data(DataAction::Accept));
    }
    let pivots: Vec<usize> = b.data_workbook().workbook.sheets.iter().enumerate().filter(|(_, h)| ::spreadsheet::census::Census::of(h).pivots > 0).map(|x| x.0).collect();
    assert_eq!(pivots.len(), 2);
    let data = (0..3).find(|i| !pivots.contains(i)).unwrap();
    let totals = |b: &mut Bench| pivots.iter().map(|i| { on(b, *i); b.cell("B5") }).collect::<Vec<_>>();
    assert_eq!(totals(&mut b), ["42", "42"]);
    on(&mut b, data);
    b.a("B2");
    b.type_chars("100");
    b.action(Action::Data(DataAction::RefreshAll(false)));
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("2 tablas dinámicas actualizadas"));
    assert_eq!(totals(&mut b), ["132", "132"]);
    b.key(Key::Char('z'), true);
    assert_eq!(totals(&mut b), ["42", "42"]);
    // Rows written under the data are not counted, and it is said.
    on(&mut b, data);
    b.a("A6");
    b.type_chars("Oeste");
    b.a("B6");
    b.type_chars("1");
    b.action(Action::Data(DataAction::RefreshAll(false)));
    assert!(b.app.tabs[0].note.as_deref().is_some_and(|n| n.contains("no se cuentan")), "{:?}", b.app.tabs[0].note);
}

/// Refreshing is the first thing done with a file: the rows written below its source are asked for too.
#[test]
fn rows_below_as_soon_as_it_is_opened() {
    let t = testdir::TempDir::new("pivot-below");
    let mut b = Bench::table();
    b.action(Action::Data(DataAction::Pivot));
    b.key(Key::Char('3'), false);
    b.action(Action::Data(DataAction::DField(1)));
    b.key(Key::Char('4'), false);
    b.action(Action::Data(DataAction::Accept));
    b.app.sheet_view().unwrap().go_to_sheet(0);
    b.paint();
    for (a, s) in [("A6", "Oeste"), ("B6", "1000")] {
        b.a(a);
        b.type_chars(s);
    }
    b.app.sheet_view().unwrap().go_to_sheet(1);
    b.paint();
    b.a("B3");
    let file = t.join("a.xlsx");
    let p = b.app.tabs.last_mut().unwrap();
    let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { panic!("not a sheet") };
    std::fs::write(&file, e.bytes(&v.workbook).unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(file);
    b.wait();
    b.app.sheet_view().unwrap().go_to_sheet(1);
    b.paint();
    b.a("B3");
    b.action(Action::Data(DataAction::Refresh));
    assert!(b.app.prompt.is_some());
}

/// Parts of the total, sorted by value and only the biggest ones.
#[test]
fn no_pivot_table_of_cells_beyond_the_data() {
    let mut b = Bench::table();
    let more = |b: &mut Bench, k| b.app.key(k, Mods { shift: true, ..Default::default() }, None);
    b.a("D1");
    more(&mut b, Key::Down);
    b.app.open_pivot();
    assert!(b.app.data.panel.is_none());
    // Down to the end of the sheet, only what has data.
    b.a("A1");
    for _ in 0..8 {
        more(&mut b, Key::Down);
    }
    more(&mut b, Key::Right);
    b.app.open_pivot();
    let Some(Panel::Pivot(p)) = &b.app.data.panel else { panic!("no panel") };
    assert_eq!(p.def.origin, ::spreadsheet::Range::read("A1:B5").unwrap());
}

#[test]
fn pivot_values_from_the_panel_and_the_menu() {
    use super::dialog::Act;
    let mut b = Bench::table();
    b.a("A1");
    b.app.open_pivot();
    b.paint();
    b.key(Key::Char('3'), false);
    b.key(Key::Down, false);
    b.key(Key::Char('4'), false);
    // It is not on an axis.
    b.key(Key::Char('o'), false);
    assert!(b.app.dialog.is_none());
    b.action(Action::Data(DataAction::DFunction(0)));
    b.paint();
    b.app.dialog_action(Act::Choose(2, 1));
    b.key(Key::Enter, false);
    b.key(Key::Up, false);
    b.paint();
    b.action(Action::Data(DataAction::DOrder));
    b.paint();
    for a in [Act::Choose(1, 1), Act::Toggle(2), Act::Choose(3, 1)] {
        b.app.dialog_action(a);
    }
    b.paint();
    b.app.dialog.as_mut().unwrap().set(4, "2");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().map(|d| d.note.clone()));
    b.paint();
    b.key(Key::Enter, false);
    let column = |b: &Bench, c: &str| (1..6).map(|f| b.cell(&format!("{c}{f}"))).collect::<Vec<_>>().join("|");
    let two = (column(&b, "A"), column(&b, "B"));
    assert_eq!(two, ("Region|Sur|Norte|Total general|".to_string(), "Suma de Ventas|57,14%|42,86%|100,00%|".into()));
    // All of them again, from the table.
    b.a("A2");
    b.app.pivot_order();
    b.paint();
    b.app.dialog_action(Act::Choose(3, 0));
    b.key(Key::Enter, false);
    assert_eq!(column(&b, "A").split('|').count(), 5);
    assert_ne!(column(&b, "A"), two.0);
    b.key(Key::Char('z'), true);
    assert_eq!((column(&b, "A"), column(&b, "B")), two);
}

/// A calculated field: made in the panel, changed there, and made from the table itself.
#[test]
fn calculated_field_from_the_panel_and_the_menu() {
    let mut b = Bench::table();
    b.a("A1");
    b.app.open_pivot();
    b.paint();
    b.key(Key::Char('3'), false);
    let fill = |b: &mut Bench, name: &str, formula: &str| {
        let d = b.app.dialog.as_mut().expect("the dialog");
        d.set(1, name);
        d.set(2, formula);
        b.key(Key::Enter, false);
        b.paint();
    };
    b.action(Action::Data(DataAction::DFormula(true)));
    fill(&mut b, "Doble", "=Nada*2");
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
    fill(&mut b, "Doble", "=Ventas*2");
    assert!(b.app.dialog.is_none());
    // It is chosen: the same button changes it.
    b.action(Action::Data(DataAction::DFormula(true)));
    fill(&mut b, "Triple", "=Ventas*3");
    b.action(Action::Data(DataAction::Accept));
    let total = |b: &Bench, c: &str| (1..9).map(|f| b.cell(&format!("{c}{f}"))).filter(|t| !t.is_empty()).last().unwrap();
    let three = total(&b, "B").replace(',', ".").parse::<f64>().unwrap();
    assert!(b.cell("B1").contains("Triple") && three > 0., "{}", b.cell("B1"));
    b.a("A2");
    b.action(Action::Data(DataAction::DFormula(true)));
    fill(&mut b, "Nueve", "=Triple*3");
    let nine = total(&b, "C").replace(',', ".").parse::<f64>().unwrap();
    assert_eq!(nine, three * 3.);
    b.key(Key::Char('z'), true);
    assert_eq!(b.cell("C2"), "");
}

/// Dates in groups from the panel, and changed later from the table itself.
#[test]
fn pivot_groups_from_the_panel_and_the_menu() {
    let mut b = Bench::table();
    b.a("A2");
    for s in ["05/11/2024", "20/12/2024", "03/01/2025", "07/01/2025"] {
        b.type_chars(s);
    }
    b.a("A1");
    b.app.open_pivot();
    b.paint();
    b.key(Key::Char('3'), false);
    b.key(Key::Down, false);
    b.key(Key::Char('4'), false);
    // The second one is of numbers: tens.
    b.key(Key::Char('g'), false);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(3), "10");
    b.key(Key::Esc, false);
    assert!(b.app.dialog.is_none() && matches!(b.app.data.panel, Some(Panel::Pivot(_))));
    b.key(Key::Up, false);
    // Months and years are proposed for dates.
    b.action(Action::Data(DataAction::DGroups(true)));
    b.paint();
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    let Some(Panel::Pivot(p)) = &b.app.data.panel else { panic!("no panel") };
    assert_eq!((p.def.rows.clone(), p.def.extra.len()), (vec![2, 0], 1));
    b.paint();
    b.key(Key::Enter, false);
    let column = |b: &Bench, c: &str| (1..9).map(|f| b.cell(&format!("{c}{f}"))).collect::<Vec<_>>().join("|");
    assert_eq!(column(&b, "A"), "Años|2024||2024 Total|2025|2025 Total|Total general|");
    assert_eq!(column(&b, "B"), "Region|nov|dic||ene||||".trim_end_matches('|').to_string() + "|||");
    // From a month of the table: only by quarters.
    b.a("B2");
    b.app.pivot_groups(true);
    b.paint();
    for id in [10, 11, 12] {
        b.action(Action::Dialog(super::dialog::Act::Toggle(id)));
    }
    b.key(Key::Enter, false);
    assert_eq!((b.app.dialog.is_none(), column(&b, "A")), (true, "Region|T1|T4|Total general||||".to_string()));
    b.a("A2");
    b.app.pivot_groups(false);
    b.paint();
    assert_eq!(b.cell("A2"), "05/11/2024");
    b.key(Key::Char('z'), true);
    assert_eq!(b.cell("A2"), "T1");
    // Texts do not go in groups.
    b.app.sheet_view().unwrap().go_to_sheet(0);
    b.paint();
    b.a("A3");
    b.type_chars("mañana");
    b.app.sheet_view().unwrap().go_to_sheet(1);
    b.paint();
    b.a("A2");
    b.app.pivot_groups(true);
    b.paint();
    assert!(b.app.dialog.is_none() && b.cell("A2") == "T1");
}

/// Grouped before they are in the table: the years go with the months, or those of all of them
/// would be together.
#[test]
fn dates_grouped_before_they_are_placed() {
    let mut b = Bench::table();
    b.a("A2");
    for s in ["05/01/2024", "20/12/2024", "03/01/2025", "07/01/2025"] {
        b.type_chars(s);
    }
    b.a("A1");
    b.app.open_pivot();
    b.paint();
    b.action(Action::Data(DataAction::DGroups(true)));
    b.paint();
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    let rows = |b: &Bench| {
        let Some(Panel::Pivot(p)) = &b.app.data.panel else { panic!("no panel") };
        (p.def.rows.clone(), p.def.columns.clone())
    };
    assert_eq!(rows(&b), (vec![], vec![]));
    b.key(Key::Char('3'), false);
    assert_eq!(rows(&b), (vec![2, 0], vec![]));
    // Moved, only that one: the years may stay where they are.
    b.key(Key::Char('2'), false);
    assert_eq!(rows(&b), (vec![2], vec![0]));
}

/// A comment is one field: its lines, and the long ones in several rows.
#[test]
fn a_comment_of_several_lines() {
    let mut b = Bench::table();
    b.action(Action::Dialog(super::dialog::Act::Open(super::dialog::Open::Note)));
    b.paint();
    let write = |b: &mut Bench, s: &str| s.chars().for_each(|c| {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    });
    let long = "palabras ".repeat(30);
    write(&mut b, "uno");
    b.key(Key::Enter, false);
    write(&mut b, &long);
    b.paint();
    let drawn = |b: &Bench| b.app.drawn_fields.iter().find(|e| e.0 == FieldId::Dialog(1)).unwrap().1.clone();
    let rows = drawn(&b).wrap;
    assert!(rows.len() > 3 && rows[1] == 4, "{rows:?}");
    // Up goes to the row above, not to the line above.
    b.key(Key::Up, false);
    let cur = |b: &Bench| b.app.dialog.as_ref().unwrap().fields[&1].cur;
    assert_eq!(super::impress::wrap::row_of(&rows, cur(&b)), rows.len() - 2);
    b.key(Key::Home, false);
    assert_eq!(cur(&b), rows[rows.len() - 2]);
    // The mouse finds the same rows.
    let e = drawn(&b);
    b.click(e.bbox[0] + 1., e.y0 + e.step * 2.5);
    assert_eq!(cur(&b), rows[2]);
    // More rows than are seen: the cursor stays in sight.
    b.app.key(Key::End, Mods { ctrl: true, ..Default::default() }, None);
    for _ in 0..12 {
        b.key(Key::Enter, false);
    }
    write(&mut b, "fin");
    b.paint();
    let e = drawn(&b);
    let y = e.y0 + (e.wrap.len() as f32 - 0.5) * e.step;
    assert!(y > e.bbox[1] && y < e.bbox[1] + e.bbox[3]);
    b.key(Key::Enter, true);
    assert!(b.app.dialog.is_none());
    let text = format!("uno\n{long}{}fin", "\n".repeat(12));
    let v = b.data_workbook();
    assert_eq!(v.sheet().unwrap().comments.values().next().cloned(), Some(text.clone()));
    // Opened again, nothing is chosen, and accepting changes nothing.
    b.action(Action::Dialog(super::dialog::Act::Open(super::dialog::Open::Note)));
    b.paint();
    assert_eq!((b.app.dialog.as_ref().unwrap().text(1).to_string(), cur(&b)), (text.clone(), text.len()));
}

#[test]
fn group_collapse_and_subtotals() {
    let mut b = Bench::table();
    b.a("A2");
    b.app.key(Key::Down, Mods { shift: true, ..Default::default() }, None);
    b.app.key(Key::Right, Mods { alt: true, shift: true, ..Default::default() }, None);
    b.paint();
    let level = |b: &Bench, f: u32| b.data_workbook().sheet().unwrap().outline.rows.level(f);
    assert_eq!((level(&b, 0), level(&b, 1), level(&b, 2), level(&b, 3)), (0, 1, 1, 0));
    // The minus button sits on the summary row, below the group.
    b.action(Action::Data(DataAction::GroupButton(true, 3)));
    let height = |b: &Bench, f: u32| b.data_workbook().sheet().unwrap().height.size(f);
    assert_eq!((height(&b, 1), height(&b, 2)), (0., 0.));
    b.action(Action::Data(DataAction::Level(true, 2)));
    assert!(height(&b, 1) > 0. && height(&b, 2) > 0.);
    // Ungrouping with the keyboard leaves no outline.
    b.a("A2");
    b.app.key(Key::Down, Mods { shift: true, ..Default::default() }, None);
    b.app.key(Key::Left, Mods { alt: true, shift: true, ..Default::default() }, None);
    assert!(b.data_workbook().sheet().unwrap().outline.rows.empty());
    // Subtotals by region on Ventas, with the panel.
    b.a("A1");
    b.action(Action::Dialog(super::dialog::Act::DataMenu));
    b.action(Action::Data(DataAction::Subtotals));
    assert!(matches!(b.app.data.panel, Some(Panel::Subtotals(_))));
    b.key(Key::Enter, false);
    assert!(b.app.data.panel.is_none());
    assert_eq!((b.cell("A3"), b.cell("B3")), ("Total Este".into(), "7".into()));
    let last = (4..12).find(|f| b.cell(&format!("A{f}")) == "Total general").unwrap();
    assert_eq!(b.cell(&format!("B{last}")), "42");
    b.key(Key::Char('z'), true);
    assert_eq!(b.cell("A3"), "Sur");
}

/// A second group inside of the first, chosen in the panel.
#[test]
fn subtotals_of_two_groups() {
    let mut b = Bench::new();
    b.open("two.csv", b"Zona;Tipo;Ventas\nSur;a;1\nNorte;b;2\nNorte;a;4\n");
    b.a("A1");
    b.action(Action::Data(DataAction::Subtotals));
    b.paint();
    b.action(Action::Data(DataAction::SLevel(1)));
    b.action(Action::Data(DataAction::SBy));
    let Some(super::bar::List::Options(v)) = b.app.menu.take().map(|m| m.what) else { panic!("a menu") };
    assert_eq!(v.len(), 4, "none, and the three columns");
    // Again what the first one is of: it is said, and nothing changes.
    b.app.make(Action::Data(DataAction::SByIs(0)));
    b.key(Key::Enter, false);
    assert!(b.app.data.panel.is_some() && b.cell("A5").is_empty());
    b.app.make(Action::Data(DataAction::SByIs(1)));
    b.paint();
    b.key(Key::Enter, false);
    assert!(b.app.data.panel.is_none(), "{:?}", b.app.tabs[0].note);
    // They already come together, so the order stays: Sur, and Norte with its two.
    assert_eq!(["B3", "A4", "B6", "B8", "A9", "C9", "A10", "C10"].map(|c| b.cell(c)), ["Total a", "Total Sur", "Total b", "Total a", "Total Norte", "6", "Total general", "7"]);
}

#[test]
fn import_ambiguous_csv() {
    let mut b = Bench::new();
    // Some lines have the separator and others do not: the dialog comes up.
    b.app.open_csv(Path::new("/nonexistent/x.csv"));
    assert!(b.app.data.panel.is_none());
    b.open("dudoso.csv", b"Informe\nfecha|importe\n03/04/2024|1.5\n");
    let Some(Panel::Csv(_)) = &b.app.data.panel else { panic!("no dialog") };
    // Clicking outside does not throw away what was being opened.
    b.click(5., 595.);
    assert!(b.app.data.panel.is_some());
    // Start at line 2, first column as month-day-year. The decimal point is seen in the file.
    b.action(Action::Data(DataAction::Focus(1)));
    b.app.key(Key::Char('2'), Mods::default(), Some("2"));
    // Its title opens the list of types.
    b.paint();
    b.action(Action::Data(DataAction::CsvKind(0)));
    assert!(b.app.menu.is_some());
    b.action(Action::Data(DataAction::CsvKindIs(0, 4)));
    b.action(Action::Data(DataAction::Accept));
    assert!(b.app.data.panel.is_none());
    assert_eq!((b.cell("A1"), b.cell("A2"), b.cell("B2")), ("fecha".into(), "04/03/2024".into(), "1,5".into()));
    // An ordinary CSV opens as always.
    b.open("bien.csv", b"a;b\n1;2\n");
    assert!(b.app.data.panel.is_none());
}

#[test]
fn import_with_fixed_width() {
    let mut b = Bench::new();
    b.app.data.import = true;
    b.open("ancho.csv", b"0001 ana 20261231 5-\n0002 eva 20260105 7\n");
    b.action(Action::Data(DataAction::CsvSep(8)));
    b.paint();
    let cuts = |b: &Bench| match &b.app.data.panel {
        Some(Panel::Csv(p)) => p.cuts_now(),
        _ => panic!("no dialog"),
    };
    assert_eq!(cuts(&b), [5, 9, 18]);
    let kind = |b: &mut Bench, c: u16, k: u8| {
        b.action(Action::Data(DataAction::CsvKind(c)));
        b.action(Action::Data(DataAction::CsvKindIs(c, k)));
        assert!(b.app.menu.is_none());
    };
    kind(&mut b, 1, 1);
    // A column less and back: its type goes on with it, and those behind keep theirs.
    kind(&mut b, 2, 5);
    kind(&mut b, 3, 2);
    b.action(Action::Data(DataAction::CsvCut(5)));
    b.action(Action::Data(DataAction::CsvCut(5)));
    b.paint();
    // Typed in the field.
    b.action(Action::Data(DataAction::Focus(2)));
    for c in "18 9, 5 0".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    assert_eq!(cuts(&b), [5, 9, 18]);
    b.action(Action::Data(DataAction::Accept));
    assert!(b.app.data.panel.is_none());
    assert_eq!([b.cell("A1"), b.cell("B1"), b.cell("C1"), b.cell("D1"), b.cell("D2")], ["0001", "ana", "31/12/2026", "-5", "7"]);
}

#[test]
fn goal_seek_and_statistics() {
    let mut b = Bench::table();
    b.a("C1");
    b.type_chars("=B2*2");
    b.a("C1");
    b.action(Action::Dialog(super::dialog::Act::DataMenu));
    b.action(Action::Data(DataAction::GoalSeek));
    // The cursor was on the formula: the target value has the focus.
    for c in "50".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.app.key(Key::Tab, Mods::default(), None);
    for c in "b2".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.key(Key::Enter, false);
    // Found but not applied yet.
    assert_eq!(b.cell("B2"), "10");
    let Some(Panel::GoalSeek(_)) = &b.app.data.panel else { panic!("no panel: {}", b.app.tabs[b.app.current].note.clone().unwrap_or_default()) };
    b.action(Action::Data(DataAction::Accept));
    assert!(b.app.data.panel.is_none());
    assert_eq!((b.cell("B2"), b.cell("C1")), ("25".into(), "50".into()));
    b.key(Key::Char('z'), true);
    assert_eq!(b.cell("B2"), "10");
    // Statistics of the table around the cursor, on a new sheet.
    b.a("B2");
    b.action(Action::Dialog(super::dialog::Act::DataMenu));
    b.action(Action::Data(DataAction::Statistics));
    let v = b.data_workbook();
    assert_eq!((v.idx, v.workbook.sheets[v.idx].name.as_str()), (1, "Estadísticas"));
    assert_eq!((b.cell("C1"), b.cell("A2"), b.cell("C2")), ("Ventas".into(), "Media".into(), "10,5".into()));
}

/// The layout and the style of a pivot table, from its panel and from the menu.
#[test]
fn design_of_a_pivot_table() {
    use super::dialog::Act;
    use ::spreadsheet::pivot::Shape;
    let mut b = Bench::table();
    b.a("C1");
    for s in ["Mes", "Ene", "Feb", "Feb", "Ene"] {
        b.type_chars(s);
    }
    b.a("A1");
    b.app.open_pivot();
    b.paint();
    // Region and Mes to the rows, Ventas to the values.
    b.key(Key::Char('3'), false);
    b.key(Key::Down, false);
    b.key(Key::Char('4'), false);
    b.key(Key::Down, false);
    b.key(Key::Char('3'), false);
    b.key(Key::Char('d'), false);
    b.paint();
    b.app.dialog_action(Act::Choose(2, 0));
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    let Some(Panel::Pivot(p)) = &b.app.data.panel else { panic!("no panel") };
    assert_eq!(p.def.form.shape, Shape::Compact);
    b.paint();
    b.action(Action::Data(DataAction::Accept));
    let column = |b: &Bench, c: &str| (1..14).map(|f| b.cell(&format!("{c}{f}"))).collect::<Vec<_>>().join("|");
    assert_eq!(column(&b, "A"), "Etiquetas de fila|Este|Ene|Norte|Ene|Feb|Sur|Feb|Total general||||");
    // From the menu: in outline, with an empty row after each region, and its subtotal under it.
    let was = (column(&b, "A"), column(&b, "B"));
    b.a("A3");
    b.action(Action::Data(DataAction::DDesign));
    b.paint();
    for a in [Act::Choose(1, 1), Act::Choose(2, 1), Act::Choose(3, 1), Act::Toggle(5), Act::Toggle(8), Act::Color(11, Some(0x336699))] {
        b.app.dialog_action(a);
        b.paint();
    }
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().map(|d| d.note.clone()));
    assert_eq!((column(&b, "A"), column(&b, "B")), ("Region|Este||Este Total||Norte|||Norte Total||Sur||Sur Total".into(), "Mes||Ene||||Ene|Feb||||Feb|".into()));
    let fill = |b: &Bench| b.data_workbook().sheet().unwrap().styled(&b.data_workbook().workbook.styles, 0, 0).and_then(|x| x.fill);
    assert_eq!(fill(&b), Some(0x336699));
    // Undone at once, with its style.
    b.key(Key::Char('z'), true);
    assert_eq!((column(&b, "A"), column(&b, "B")), was);
    assert_ne!(fill(&b), Some(0x336699));
    // Only the style: the data is not computed again.
    b.app.sheet_view().unwrap().go_to_sheet(0);
    b.paint();
    b.a("B2");
    b.type_chars("1000");
    b.app.sheet_view().unwrap().go_to_sheet(1);
    b.paint();
    b.a("A3");
    b.action(Action::Data(DataAction::DDesign));
    b.paint();
    b.app.dialog_action(Act::Choose(10, 0));
    b.paint();
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    assert_eq!((fill(&b), column(&b, "B")), (None, was.1));
}

/// The names of the values go to the rows, by dragging them, with their button and with a key; and what
/// is written over the names of a table is its name.
#[test]
fn values_in_the_rows_and_names() {
    let mut b = Bench::table();
    b.a("C1");
    for s in ["Uds", "1", "2", "3", "4"] {
        b.type_chars(s);
    }
    b.a("A1");
    b.app.open_pivot();
    b.paint();
    for k in [Key::Char('3'), Key::Down, Key::Char('4'), Key::Down, Key::Char('4')] {
        b.key(k, false);
    }
    b.paint();
    let place = |b: &Bench| if let Some(Panel::Pivot(p)) = &b.app.data.panel { (p.def.axis(false), p.def.axis(true)) } else { panic!("no panel") };
    assert_eq!(place(&b), (vec![None], vec![Some(0)]));
    let area = |b: &Bench, a: DataAction, last: bool| { let mut v = b.app.areas.iter().filter(|x| matches!(&x.1, Action::Data(y) if *y == a)); (if last { v.next_back() } else { v.next() }).unwrap().0 };
    // Over the region, before it.
    let from = area(&b, DataAction::DValues, false);
    let to = area(&b, DataAction::DItem(Some(0)), false);
    let drag = |b: &mut Bench, from: [f32; 4], to: [f32; 4]| {
        b.app.move_to(from[0] + 5., from[1] + 5.);
        b.app.press(from[0] + 5., from[1] + 5., Mods::default(), 1);
        b.app.move_to(to[0] + 9., to[1] + 9.);
        b.paint();
        b.app.release(to[0] + 9., to[1] + 9.);
        b.paint();
    };
    drag(&mut b, from, to);
    assert_eq!(place(&b), (vec![], vec![None, Some(0)]));
    // The region over them goes before.
    let (from, to) = (area(&b, DataAction::DField(0), false), area(&b, DataAction::DValues, false));
    drag(&mut b, from, to);
    assert_eq!(place(&b), (vec![], vec![Some(0), None]));
    // Its button takes them to the other box, and the key back.
    b.action(Action::Data(DataAction::DRemove(2, 1)));
    assert_eq!(place(&b), (vec![None], vec![Some(0)]));
    b.key(Key::Char('v'), false);
    b.paint();
    b.action(Action::Data(DataAction::Accept));
    let column = |b: &Bench, c: &str| (1..5).map(|f| b.cell(&format!("{c}{f}"))).collect::<Vec<_>>().join("|");
    let first = b.cell("A2");
    assert_eq!(column(&b, "B"), "Valores|Suma de Ventas|Suma de Uds|Suma de Ventas");
    // Typed over the item and over the value; the total of a row is not a name.
    b.a("A2");
    b.type_chars("Mi zona");
    b.a("B2");
    b.type_chars("Importe");
    b.paint();
    assert_eq!((b.cell("A2"), column(&b, "B")), ("Mi zona".into(), "Valores|Importe|Suma de Uds|Importe".into()));
    // Seen in the panel too.
    b.a("A2");
    b.app.open_pivot();
    let Some(Panel::Pivot(p)) = &b.app.data.panel else { panic!("no panel") };
    assert_eq!(p.def.item_names.get(&0).map(|x| x.len()), Some(1));
    b.action(Action::Data(DataAction::Cancel));
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    assert_eq!(b.cell("A2"), first);
}

/// Two clicks put a field where one of its kind goes and take it away, the right button says where
/// to, and there is nothing to accept until there is something.
#[test]
fn fields_put_with_two_clicks() {
    let mut b = Bench::table();
    b.action(Action::Data(DataAction::Pivot));
    let at = |b: &mut Bench, a: DataAction| {
        b.paint();
        b.app.areas.iter().rev().find(|z| z.1 == Action::Data(a)).map(|z| (z.0[0] + 5., z.0[1] + 5.))
    };
    let two = |b: &mut Bench, i: u16| {
        let (x, y) = at(b, DataAction::DField(i)).unwrap();
        for n in 1..=2 {
            b.app.press(x, y, Mods::default(), n);
            b.app.release(x, y);
        }
    };
    let of = |b: &Bench| if let Some(Panel::Pivot(p)) = &b.app.data.panel { (p.def.rows.clone(), p.def.columns.clone(), p.def.values.iter().map(|v| v.field).collect::<Vec<_>>()) } else { panic!("no panel") };
    assert!(at(&mut b, DataAction::Accept).is_none());
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(b.app.tabs[0].note.as_ref().unwrap().contains("Pon al menos un campo") && b.app.data.panel.is_some());
    two(&mut b, 0);
    assert!(at(&mut b, DataAction::Accept).is_some());
    two(&mut b, 1);
    assert_eq!(of(&b), (vec![0], vec![], vec![1]));
    two(&mut b, 0);
    assert_eq!(of(&b), (vec![], vec![], vec![1]));
    let (x, y) = at(&mut b, DataAction::DField(0)).unwrap();
    b.app.right_click(x, y);
    let Some(bar::Menu { what: bar::List::Options(v), .. }) = &b.app.menu else { panic!("no menu") };
    assert_eq!((v[1].text.as_str(), v[5].off), ("Añadir a Columnas", true));
    b.paint();
    let (x, y) = b.app.areas.iter().rev().find(|z| z.1 == Action::Data(DataAction::DBox(1))).map(|z| (z.0[0] + 5., z.0[1] + 5.)).unwrap();
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    assert_eq!(of(&b), (vec![], vec![0], vec![1]));
}

/// A column of dates goes to the rows by months and years, and the panel can leave its days; one of a
/// single month stays as it is.
#[test]
fn dates_go_to_a_pivot_table_by_months() {
    let mut b = Bench::table();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, [(0, 3, "Fecha"), (0, 4, "Zona"), (0, 5, "Pago"), (1, 3, "5/11/2024"), (1, 4, "3/2/2025"), (1, 5, "7"), (2, 3, "3/1/2025"), (2, 4, "9/2/2025"), (2, 5, "8")].map(|(f, c, t)| (f, c, t.to_string())).into()));
    b.a("E2");
    b.action(Action::Data(DataAction::Pivot));
    let rows = |b: &Bench| match &b.app.data.panel {
        Some(Panel::Pivot(p)) => p.def.rows.iter().map(|c| p.name(*c).to_string()).collect::<Vec<_>>(),
        _ => panic!("no panel"),
    };
    b.app.make(Action::Data(DataAction::DToggle(1)));
    b.paint();
    assert_eq!(rows(&b), ["Zona"]);
    b.app.make(Action::Data(DataAction::DToggle(1)));
    b.paint();
    b.app.make(Action::Data(DataAction::DToggle(2)));
    b.paint();
    b.app.make(Action::Data(DataAction::DToggle(0)));
    b.paint();
    assert_eq!(rows(&b), ["Años", "Fecha"]);
    b.action(Action::Data(DataAction::DGroups(false)));
    assert_eq!(rows(&b), ["Fecha"]);
    b.action(Action::Data(DataAction::DGroups(true)));
    b.key(Key::Enter, false);
    b.action(Action::Data(DataAction::Accept));
    assert_eq!((b.cell("A2"), b.cell("B2"), b.cell("C2")), ("2024".into(), "nov".into(), "7".into()));
}

/// What the panels are given is what they do, or they say why not; left, they change nothing.
#[test]
fn separators_and_rows_that_cannot_be() {
    let mut b = Bench::new();
    let of = |b: &Bench| match &b.app.data.panel {
        Some(Panel::Csv(p)) => (p.other.text.clone(), p.o.sep),
        _ => panic!("no dialog"),
    };
    let write = |b: &mut Bench, i: u8, s: &str| {
        if !matches!(&b.app.data.panel, Some(Panel::Csv(p)) if p.focus == Some(i)) {
            b.action(Action::Data(DataAction::Focus(i)));
        }
        b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, None);
        b.app.key(Key::Delete, Mods::default(), None);
        for c in s.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
    };
    b.app.data.import = true;
    b.open("raro.csv", "a#b\n1#2\n".as_bytes());
    b.action(Action::Data(DataAction::CsvSep(9)));
    for s in ["#\u{20ac}", "\u{20ac}", "", "##", "\""] {
        write(&mut b, 0, "#");
        write(&mut b, 0, s);
        b.action(Action::Data(DataAction::Accept));
        assert_eq!(of(&b).0, s);
    }
    write(&mut b, 0, "#");
    for s in ["", "0", "-3", "abc", "99999999999"] {
        write(&mut b, 1, s);
        b.action(Action::Data(DataAction::Accept));
        assert_eq!(of(&b).1, b'#', "{s}");
    }
    write(&mut b, 1, "2");
    b.action(Action::Data(DataAction::Accept));
    assert!(b.app.data.panel.is_none());
    assert_eq!((b.cell("A1"), b.cell("B1")), ("1".into(), "2".into()));
    // How they are written: one changed for another.
    b.app.data.output.sep = b'#';
    b.app.output_options();
    write(&mut b, 0, "@");
    b.action(Action::Data(DataAction::Accept));
    assert!(b.app.data.panel.is_none());
    assert_eq!(b.app.data.output.sep, b'@');
}

/// Looked for and thrown away, there is nothing to undo; and numbers that cannot be are not looked for.
#[test]
fn panels_left_as_they_were() {
    let mut b = Bench::table();
    b.a("C1");
    b.type_chars("=B2*2");
    b.a("C1");
    let steps = |b: &mut Bench| (b.app.tabs[b.app.current].bytes().unwrap(), b.app.appearance().map(|a| a.can.0));
    let was = steps(&mut b);
    let write = |b: &mut Bench, v: [&str; 3]| {
        for (i, s) in v.iter().enumerate() {
            let Some(Panel::GoalSeek(p)) = &mut b.app.data.panel else { panic!("no panel") };
            p.fields[i] = TextField::new(s);
        }
        b.action(Action::Data(DataAction::Accept));
        let Some(Panel::GoalSeek(p)) = &b.app.data.panel else { panic!("no panel") };
        p.points()
    };
    b.app.open_goal_seek();
    for v in [["", "50", "B2"], ["C1", "", "B2"], ["C1", "abc", "B2"], ["C1", "nan", "B2"], ["C1", "1e999", "B2"], ["C1", "50", "ZZZZ9"], ["B2", "50", "B2"], ["C1", "50", "C1"], ["C1", "50", "A2"], ["None!C1", "50", "B2"]] {
        write(&mut b, v);
        let found = matches!(&b.app.data.panel, Some(Panel::GoalSeek(p)) if p.shows_one());
        assert!(!found, "{v:?}");
    }
    write(&mut b, ["C1", "50", "B2"]);
    assert!(matches!(&b.app.data.panel, Some(Panel::GoalSeek(p)) if p.shows_one()));
    b.action(Action::Data(DataAction::Cancel));
    assert!(steps(&mut b) == was);
    // The subtotals and a new pivot table, left.
    b.a("A1");
    b.action(Action::Data(DataAction::Subtotals));
    b.action(Action::Data(DataAction::Cancel));
    b.action(Action::Data(DataAction::Pivot));
    b.action(Action::Data(DataAction::Cancel));
    assert!(b.app.data.panel.is_none() && steps(&mut b) == was);
}
