use super::super::tests::Bench;
use super::*;
use ::spreadsheet::Range;

fn tool(t: Tool) -> Action {
    Action::Data(data::DataAction::Tool(t))
}
fn act(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}
/// A table of two columns with a slicer of the first one.
fn sliced() -> Bench {
    let mut b = Bench::table();
    b.app.edit(|e, v| e.create_table(&mut v.workbook, 0, Range::read("A1:B5").unwrap(), true, None)).unwrap();
    b.paint();
    b.app.make(tool(Tool::Slicers));
    b.paint();
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "one column at least");
    act(&mut b, Act::Choose(FIELDS, 0));
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    b
}
fn hidden(b: &mut Bench) -> Vec<u32> {
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    (1..5).filter(|f| h.filtered(*f)).collect()
}
fn buttons(b: &Bench) -> usize {
    b.app.areas.iter().filter(|z| matches!(z.1, Action::Data(data::DataAction::Tool(Tool::Slicer(0, _))))).count()
}

#[test]
fn made_from_the_menu_and_clicked() {
    let mut b = sliced();
    let n = buttons(&b);
    assert!(n > 1);
    let clear = tool(Tool::ClearSlicer(0));
    assert!(!b.app.areas.iter().any(|z| z.1 == clear), "nothing to clear yet");
    b.action(tool(Tool::Slicer(0, 0)));
    let one = hidden(&mut b);
    assert!(!one.is_empty() && buttons(&b) == n);
    // With Ctrl, another one.
    let c = b.app.areas.iter().find(|z| z.1 == tool(Tool::Slicer(0, 1))).unwrap().0;
    b.app.move_to(c[0] + 5., c[1] + 5.);
    b.app.press(c[0] + 5., c[1] + 5., Mods { ctrl: true, ..Mods::default() }, 1);
    b.app.release(c[0] + 5., c[1] + 5.);
    b.paint();
    assert!(hidden(&mut b).len() < one.len());
    b.action(clear);
    assert!(hidden(&mut b).is_empty());
    b.key(Key::Char('z'), true);
    assert!(!hidden(&mut b).is_empty());
    // By its title it is chosen, and removed with its key.
    let c = b.app.sheet_view().unwrap().object_box(0).unwrap();
    b.click(c[0] + 20., c[1] + 8.);
    assert_eq!(b.app.sheet_view().unwrap().selected, Some(0));
    b.key(Key::Delete, false);
    assert!(b.app.sheet_view().unwrap().sheet().unwrap().objects.is_empty());
    assert_eq!(buttons(&b), 0);
}

#[test]
fn long_ones_scroll_and_odf_says_what_it_loses() {
    let mut b = sliced();
    b.app.edit(|e, v| {
        e.write(&mut v.workbook, 0, (4..60).map(|f| (f, 0, format!("Valor {f}"))).collect())?;
        e.move_object(&mut v.workbook, 0, 0, [300., 10., 180., 160.])
    });
    b.paint();
    let c = b.app.sheet_view().unwrap().object_box(0).unwrap();
    let first = |b: &Bench| b.app.areas.iter().find_map(|z| if let Action::Data(data::DataAction::Tool(Tool::Slicer(0, n))) = z.1 { Some(n) } else { None }).unwrap();
    assert_eq!(first(&b), 0);
    b.app.move_to(c[0] + 30., c[1] + 60.);
    b.app.wheel(0., 60., Mods::default());
    b.paint();
    assert_eq!(first(&b), 2);
    b.action(tool(Tool::ScrollSlicer(0, true)));
    let there = first(&b);
    assert!(there > 2);
    b.action(tool(Tool::ScrollSlicer(0, false)));
    assert!(first(&b) < there);
    b.action(tool(Tool::Slicer(0, first(&b))));
    let rows = hidden(&mut b);
    let x = b.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
    let (ods, warnings) = crate::formats::for_saving(std::path::Path::new("a.ods"), std::path::Path::new("a.xlsx"), x).unwrap();
    assert!(warnings.iter().any(|w| w.contains("segmentaciones")), "{warnings:?}");
    let p = testdir::shared_file("calc-slicers.ods");
    std::fs::write(&p, &ods).unwrap();
    let (back, _) = crate::formats::read(&p).unwrap();
    std::fs::remove_file(p).unwrap();
    let mut q = ooxml::Package::from_bytes(back).unwrap();
    let l = ::spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    assert!(l.sheets[0].objects.is_empty() && l.names.is_empty());
    assert_eq!((1..5).filter(|f| l.sheets[0].filtered(*f)).collect::<Vec<_>>(), rows);
}

#[test]
fn clicked_where_they_are_seen_in_a_right_to_left_sheet() {
    let mut b = sliced();
    b.app.edit(|e, v| e.move_object(&mut v.workbook, 0, 0, [10., 10., 180., 160.])).unwrap();
    b.paint();
    let place = |b: &Bench| b.app.areas.iter().find(|z| z.1 == tool(Tool::Slicer(0, 0))).unwrap().0;
    let before = place(&b);
    b.app.make(super::super::calc_cells::order(super::super::calc_cells::CellsOp::RightToLeft));
    b.paint();
    let v = b.app.sheet_view().unwrap();
    let (c, seen) = (v.object_box(0).unwrap(), v.seen(v.object_box(0).unwrap()));
    let after = place(&b);
    assert!(after[0] > before[0] + 50. && c != seen, "{before:?} {after:?} {c:?} {seen:?}");
    assert!(after[0] >= seen[0] && after[0] + after[2] <= seen[0] + seen[2], "{after:?} {seen:?}");
    b.click(after[0] + after[2] / 2., after[1] + after[3] / 2.);
    assert!(!hidden(&mut b).is_empty());
}

#[test]
fn settings_from_its_menu() {
    let mut b = sliced();
    let c = b.app.sheet_view().unwrap().object_box(0).unwrap();
    b.click(c[0] + 20., c[1] + 8.);
    let v = b.app.tool_entries();
    assert!(v.iter().any(|x| x.order == Some(tool(Tool::SlicerSettings))));
    b.app.make(tool(Tool::SlicerSettings));
    b.paint();
    act(&mut b, Act::Choose(STYLE, 8));
    act(&mut b, Act::Choose(ORDER, 1));
    act(&mut b, Act::Toggle(SHOW));
    let set = |b: &mut Bench, id: u8, t: &str| drop(b.app.dialog.as_mut().unwrap().fields.insert(id, TextField::new(t)));
    set(&mut b, COLUMNS, "0");
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    set(&mut b, COLUMNS, "2");
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let v = b.app.sheet_view().unwrap();
    let s = Settings::of(v.workbook.slicer(0, 0).unwrap());
    assert_eq!((s.columns, s.style.as_deref(), s.descending, s.show_caption), (2, Some("SlicerStyleDark3"), true, false));
    assert!((s.row - 241_300. / 9525.).abs() < 1e-9, "not touched");
}

/// A pivot table of sums by zone with the timeline of its dates.
fn timed() -> Bench {
    let mut b = Bench::table();
    let rows = ["Fecha;Zona;Importe", "05/11/2025;Norte;10", "20/12/2025;Sur;20", "03/01/2026;Norte;30", "31/03/2026;Sur;40", "01/04/2026;Norte;50"];
    b.app.edit(|e, v| {
        let l = &mut v.workbook;
        e.write(l, 0, rows.iter().enumerate().flat_map(|(f, t)| t.split(';').enumerate().map(move |(c, x)| (f as u32, 10 + c as u32, x.to_string()))).collect())?;
        let mut d = ::spreadsheet::pivot::Definition::fresh(0, Range::read("K1:M6").unwrap());
        d.rows = vec![1];
        d.values = vec![::spreadsheet::pivot::Data::new(2, ::spreadsheet::pivot::Function::Sum)];
        e.create_pivot(l, &d, ::spreadsheet::Target::Cell(0, 8, 0))?;
        v.go_to_cell(9, 0);
        Ok(())
    })
    .unwrap();
    b.paint();
    b.app.make(tool(Tool::Timelines));
    b.paint();
    // The only field of dates is already ticked.
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    b
}
fn total(b: &mut Bench) -> String {
    let v = b.app.sheet_view().unwrap();
    let h = v.sheet().unwrap();
    (9..14).map(|f| v.workbook.visible(&h, f, 1)).take_while(|t| !t.is_empty()).last().unwrap_or_default()
}

#[test]
fn a_timeline_swept_with_the_mouse() {
    let mut b = timed();
    assert_eq!(total(&mut b), "150");
    let place = |b: &Bench, n: u16| b.app.areas.iter().find(|z| z.1 == tool(Tool::Period(0, n))).map(|z| z.0);
    // It opens where the dates begin: November 2025 is the eleventh month.
    let (a, z) = (place(&b, 11).unwrap(), place(&b, 12).unwrap());
    b.app.press(a[0] + 5., a[1] + 25., Mods::default(), 1);
    b.app.move_to(z[0] + 5., z[1] + 25.);
    b.app.release(z[0] + 5., z[1] + 25.);
    b.paint();
    assert_eq!(total(&mut b), "50");
    // One more with Shift, and all of them again.
    let c = place(&b, 15).unwrap();
    b.app.press(c[0] + 5., c[1] + 25., Mods { shift: true, ..Mods::default() }, 1);
    b.app.release(c[0] + 5., c[1] + 25.);
    b.paint();
    assert_eq!(total(&mut b), "140");
    b.action(tool(Tool::ClearSlicer(0)));
    assert_eq!(total(&mut b), "150");
    // By years, from its list.
    b.action(tool(Tool::TimeLevels(0)));
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    b.app.make(tool(Tool::TimeLevel(0, 0)));
    b.paint();
    b.action(tool(Tool::Period(0, 1)));
    assert_eq!(total(&mut b), "120");
    // A style of its own is for slicers; a timeline has the built-in ones.
    b.app.sheet_view().unwrap().selected = Some(0);
    b.app.make(tool(Tool::SlicerSettings));
    b.paint();
    act(&mut b, Act::Choose(STYLE, 7));
    act(&mut b, Act::Accept);
    let v = b.app.sheet_view().unwrap();
    assert_eq!(v.workbook.slicer(0, 0).unwrap().style.as_deref(), Some("TimeSlicerStyleDark2"));
    // What OpenDocument loses is its buttons, not a chart: there is none.
    let x = b.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
    let (_, warnings) = crate::formats::for_saving(std::path::Path::new("a.ods"), std::path::Path::new("a.xlsx"), x).unwrap();
    assert_eq!(warnings.iter().filter(|w| w.contains("tiempo")).count(), 1);
    assert!(!warnings.iter().any(|w| w.contains("gráfico")), "{warnings:?}");
}

/// Its settings: accepted as they are or cancelled, nothing changes; and what is set is there in the file.
#[test]
fn settings_of_a_timeline() {
    let mut b = timed();
    let open = |b: &mut Bench| {
        b.app.sheet_view().unwrap().selected = Some(0);
        b.app.make(tool(Tool::SlicerSettings));
        b.paint();
        assert_eq!(b.app.dialog.as_ref().unwrap().title_text(), "Ajustes de la escala de tiempo");
    };
    let bytes = |b: &mut Bench| b.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
    let was = bytes(&mut b);
    open(&mut b);
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none() && bytes(&mut b) == was);
    let title = "Año «1» & <b>";
    for accept in [false, true] {
        open(&mut b);
        act(&mut b, Act::Toggle(SHOW));
        act(&mut b, Act::Choose(STYLE, 7));
        b.app.dialog.as_mut().unwrap().set(CAPTION, title);
        act(&mut b, if accept { Act::Accept } else { Act::Cancel });
        assert!(b.app.dialog.is_none());
        assert_eq!(bytes(&mut b) == was, !accept);
    }
    let now = bytes(&mut b);
    let mut c = Bench::new();
    c.open("timeline.xlsx", &now);
    let s = Settings::of(c.app.sheet_view().unwrap().workbook.slicer(0, 0).unwrap());
    assert_eq!((s.caption.as_str(), s.show_caption, s.style.as_deref()), (title, false, Some("TimeSlicerStyleDark2")));
    let same = |a: &[u8], b: &[u8]| {
        let (a, b) = (testdir::package::parts(a).unwrap(), testdir::package::parts(b).unwrap());
        // The workbook also says whether to work everything out again on opening.
        let other: Vec<_> = a.iter().filter(|x| !b.contains(x)).chain(b.iter().filter(|x| !a.contains(x))).filter(|x| x.0 != "xl/workbook.xml").map(|x| (&x.0, String::from_utf8_lossy(&x.1))).collect();
        assert!(other.is_empty(), "{other:?}");
    };
    b.app.make(Action::Undo);
    same(&bytes(&mut b), &was);
    b.app.make(Action::Redo);
    same(&bytes(&mut b), &now);
}

#[test]
fn a_new_style_from_a_colour() {
    let mut b = sliced();
    b.app.sheet_view().unwrap().selected = Some(0);
    b.app.make(tool(Tool::SlicerSettings));
    b.paint();
    act(&mut b, Act::Color(COLOR, Some(0x7030A0)));
    act(&mut b, Act::Accept);
    let own = b.app.sheet_view().unwrap().workbook.slicer(0, 0).unwrap().style.clone().unwrap();
    assert!(own.ends_with(" 1"), "{own}");
    // It is the first of the list from then on.
    b.app.make(tool(Tool::SlicerSettings));
    b.paint();
    act(&mut b, Act::Choose(STYLE, 1));
    act(&mut b, Act::Choose(STYLE, 0));
    act(&mut b, Act::Accept);
    assert_eq!(b.app.sheet_view().unwrap().workbook.slicer(0, 0).unwrap().style, Some(own));
}

/// Why nothing was done can be read whole, also where the bar has no room for it.
#[test]
fn a_circular_formula_says_so() {
    let mut b = Bench::table();
    // The first one is explained in a dialog.
    b.app.calc.circular = Some(b.app.tabs[0].id);
    b.app.sheet_view().unwrap().go_to_cell(20, 4);
    for c in "=E21+1".chars() {
        b.key(Key::Char(c), false);
    }
    b.key(Key::Enter, false);
    let said = b.app.tabs[0].note.clone().unwrap();
    assert!(said.contains("circular"), "{said}");
    let (mut o, t) = (vec![], b.app.theme());
    b.app.paint_note(&mut o, &said, [0., 0., 40., 30.], t);
    assert!(o.is_empty());
    b.app.paint_note_over(&mut o, t);
    assert!(o.iter().filter(|c| matches!(c, Command::Text { .. })).count() > 0);
}
