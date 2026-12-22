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
    b.app.wheel(0., 40., Mods::default());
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
