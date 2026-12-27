//! Tests of the commands that change many cells, of what the view shows and of the sheets
//! that come from a file.
use super::calc_more::{order, More};
use super::dialog::{Act, Open};
use super::tests::Bench;
use super::*;
use ::spreadsheet::sheet_extras::Shows;
use ::spreadsheet::Range;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn book(cells: &[(&str, &str)]) -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, cells);
    b
}
fn write(b: &mut Bench, cells: &[(&str, &str)]) {
    b.app.edit(|e, v| e.write(&mut v.workbook, v.idx, cells.iter().map(|(c, t)| (r(c).f0, r(c).c0, t.to_string())).collect()));
    b.paint();
}
fn sheet(b: &mut Bench) -> std::sync::Arc<::spreadsheet::Sheet> {
    b.app.sheet_view().unwrap().sheet().unwrap()
}
fn shown(b: &mut Bench, a: &str) -> String {
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.workbook.sheets[v.idx], r(a).f0, r(a).c0)
}
fn run(b: &mut Bench, a: More) {
    b.app.make(order(a));
    b.paint();
}
fn dialog(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}

#[test]
fn what_the_view_shows() {
    let mut b = book(&[("A1", "0"), ("A2", "5")]);
    for w in [Shows::Gridlines, Shows::Headers, Shows::Zeros] {
        run(&mut b, More::Show(w));
        b.paint();
    }
    let h = sheet(&mut b);
    assert_eq!((h.gridlines, h.headers, h.zeros), (false, false, false));
    let ticks = b.app.sheet_view_options().iter().filter(|c| c.text.starts_with('✓')).count();
    b.key(Key::Char('z'), true);
    assert_eq!((ticks, sheet(&mut b).zeros), (0, true));
    b.key(Key::F8, true);
    assert!(b.app.sheet_view().unwrap().colors);
    b.paint();
}
#[test]
fn many_cells_at_once() {
    let mut b = book(&[("A1", "Mes"), ("B1", "Ventas"), ("A2", "enero"), ("B2", "10"), ("A3", "febrero"), ("B3", "=B2*2")]);
    b.app.sheet_view().unwrap().choose(r("A1:B3"));
    run(&mut b, More::CellsMenu);
    assert!(b.app.menu.is_some());
    b.app.menu = None;
    run(&mut b, More::ToValues);
    assert_eq!((sheet(&mut b).formula(2, 1), shown(&mut b, "B3")), (None, "20".into()));
    run(&mut b, More::Titles);
    dialog(&mut b, Act::Accept);
    assert!(b.app.sheet_view().unwrap().workbook.names.iter().any(|n| n.name == "Ventas"));
    b.app.sheet_view().unwrap().choose(r("A1:B3"));
    run(&mut b, More::Clear);
    // Only the numbers.
    dialog(&mut b, Act::Toggle(1));
    dialog(&mut b, Act::Accept);
    assert_eq!((shown(&mut b, "A2"), shown(&mut b, "B2")), ("enero".into(), String::new()));
    b.app.sheet_view().unwrap().choose(r("D1:D9"));
    run(&mut b, More::Random);
    dialog(&mut b, Act::Accept);
    assert!((1..10).all(|f| shown(&mut b, &format!("D{f}")).parse::<u32>().is_ok_and(|x| x <= 100)));
}
#[test]
fn invalid_data_is_selected() {
    let mut b = book(&[("A1", "5"), ("A2", "50"), ("A3", "7"), ("A4", "x")]);
    run(&mut b, More::Invalid);
    let rule = ::spreadsheet::validation::Validation { class: ::spreadsheet::validation::Class::Whole, operator: "between".into(), f1: "1".into(), f2: "10".into(), ranges: vec![r("A1:A9")], ..Default::default() };
    b.app.edit(|e, v| e.validate(&mut v.workbook, 0, r("A1:A9"), Some(rule))).unwrap();
    run(&mut b, More::Invalid);
    let v: Vec<String> = b.app.sheet_view().unwrap().selections().iter().map(|r| r.a1()).collect();
    // The cursor goes to the first one, which is said the last.
    assert_eq!(v, ["A4", "A2"]);
}
/// A message typed for a cell is shown, without looking for a box to tick; without a text there is none.
#[test]
fn a_typed_input_message_is_shown() {
    let mut b = book(&[("A1", "5")]);
    dialog(&mut b, Act::Open(Open::Validation));
    dialog(&mut b, Act::Choose(0, 1));
    b.app.dialog.as_mut().unwrap().set(5, "Con IVA");
    dialog(&mut b, Act::Accept);
    let input = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().validation(0, 0).map(|x| x.input.clone());
    assert_eq!(input(&mut b), Some(Some((String::new(), "Con IVA".into()))));
    dialog(&mut b, Act::Open(Open::Validation));
    b.app.dialog.as_mut().unwrap().set(5, "");
    dialog(&mut b, Act::Choose(10, 4));
    b.app.dialog.as_mut().unwrap().set(1, "1/1/2026");
    b.app.dialog.as_mut().unwrap().set(2, "2/1/2026");
    dialog(&mut b, Act::Toggle(14));
    dialog(&mut b, Act::Accept);
    assert_eq!(input(&mut b), Some(None));
}
#[test]
fn a_name_in_the_formula() {
    let mut b = book(&[("A1", "Ventas"), ("A2", "10"), ("A3", "20")]);
    b.key(Key::F3, false);
    assert!(b.app.menu.is_none());
    b.app.edit(|e, v| e.names_from_titles(&mut v.workbook, 0, r("A1:A3"), [true, false, false, false])).unwrap();
    b.app.sheet_view().unwrap().choose(r("C1"));
    b.app.start_cell(Some("="));
    for (k, t) in [('2', "2"), ('*', "*")] {
        b.app.key(Key::Char(k), Mods::default(), Some(t));
    }
    b.key(Key::F3, false);
    assert!(b.app.menu.is_some());
    run(&mut b, More::Name(0));
    assert_eq!(b.app.tabs[b.app.current].cell.as_ref().unwrap().field.text, "=2*Ventas");
}
#[test]
fn page_look_and_order() {
    let mut b = book(&[("A1", "1")]);
    dialog(&mut b, Act::Open(Open::SheetPrint));
    for a in [Act::Toggle(7), Act::Toggle(8), Act::Toggle(9), Act::Toggle(13), Act::Choose(11, 1)] {
        dialog(&mut b, a);
    }
    b.app.dialog.as_mut().unwrap().set(12, "3");
    dialog(&mut b, Act::Accept);
    let p = sheet(&mut b).print.clone();
    assert_eq!((p.gridlines, p.headings, p.centered, p.across, p.first_page, p.comments), (true, true, (true, false), true, Some(3), true));
    b.key(Key::Char('z'), true);
    assert!(!sheet(&mut b).print.headings && !sheet(&mut b).print.comments);
}
#[test]
fn sheets_from_a_file() {
    let mut o = book(&[("A1", "7"), ("A2", "=A1*3")]);
    let bytes = o.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
    let folder = testdir::shared_file("sheets-from-a-file");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("other.xlsx");
    std::fs::write(&path, bytes).unwrap();
    let mut b = book(&[("A1", "1")]);
    let Some(WindowCommand::Files(id, FilesFor::Sheets)) = b.app.make(order(More::FromFile)) else { panic!("asks for a file") };
    b.app.handle_event(Event::Files(id, FilesFor::Sheets, vec![path]));
    dialog(&mut b, Act::Accept);
    let v = b.app.sheet_view().unwrap();
    assert_eq!((v.idx, v.workbook.sheets.len()), (1, 2));
    assert_eq!(shown(&mut b, "A2"), "21");
    // A file that is not a workbook only gives a warning.
    let bad = folder.join("bad.xlsx");
    std::fs::write(&bad, b"nothing").unwrap();
    b.app.handle_event(Event::Files(id, FilesFor::Sheets, vec![bad]));
    assert!(b.app.dialog.is_none());
    std::fs::remove_dir_all(&folder).unwrap();
}
