//! Tests of what `calc_cells` does, through the mouse, the keys and the dialogs.
use super::calc_cells::{order, CellsOp};
use super::dialog::{Act, Open};
use super::tests::Bench;
use super::*;
use ::spreadsheet::cells::Side;
use ::spreadsheet::Range;

const CTRL: Mods = Mods { ctrl: true, shift: false, alt: false };
const BOTH: Mods = Mods { ctrl: true, shift: true, alt: false };

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn view(b: &mut Bench) -> &mut SheetView {
    b.app.sheet_view().unwrap()
}
fn book(cells: &[(&str, &str)]) -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells.iter().map(|(c, t)| (r(c).f0, r(c).c0, t.to_string())).collect()));
    b.paint();
    b
}
fn shown(b: &mut Bench, a: &str) -> String {
    let v = view(b);
    v.workbook.visible(&v.workbook.sheets[v.idx], r(a).f0, r(a).c0)
}
fn formula(b: &mut Bench, a: &str) -> String {
    view(b).sheet().unwrap().formula(r(a).f0, r(a).c0).unwrap_or_default()
}
/// Middle of a cell on the screen.
fn at(b: &mut Bench, a: &str) -> (f32, f32) {
    let c = view(b).bbox(r(a));
    (c[0] + c[2] / 2., c[1] + c[3] / 2.)
}
fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32), m: Mods) {
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, m, 1);
    b.app.move_to((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
    b.app.move_to(to.0, to.1);
    b.app.release(to.0, to.1);
    b.paint();
}
fn click(b: &mut Bench, a: &str, m: Mods) {
    let p = at(b, a);
    drag(b, p, p, m);
}
fn select(b: &mut Bench, a: &str) {
    view(b).choose(r(a));
}
fn selected(b: &mut Bench) -> Vec<String> {
    view(b).selections().iter().map(|r| r.a1()).collect()
}
fn undo(b: &mut Bench) {
    b.key(Key::Char('z'), true);
}

#[test]
fn ctrl_selects_several_ranges() {
    let mut b = book(&[("A1", "1"), ("A2", "2"), ("B4", "4"), ("C1", "10"), ("C2", "20")]);
    click(&mut b, "A1", Mods::default());
    let (from, to) = (at(&mut b, "C1"), at(&mut b, "C2"));
    drag(&mut b, from, to, CTRL);
    click(&mut b, "B4", CTRL);
    assert_eq!(selected(&mut b), ["A1", "C1:C2", "B4"]);
    // The status bar adds all of them up.
    let s = b.app.summary.as_ref().and_then(|s| s.1.clone()).unwrap();
    assert!(s.contains("35") && s.contains('4'), "{s}");
    // Format and deleting work on all, in one step.
    b.action(Action::Bold);
    let bold = |b: &mut Bench, a: &str| {
        let v = view(b);
        let h = v.sheet().unwrap();
        v.workbook.styles.font(v.workbook.styles.style(h.style(r(a).f0, r(a).c0))).bold
    };
    assert_eq!(["A1", "A2", "C1", "C2", "B4", "B1"].map(|a| bold(&mut b, a)), [true, false, true, true, true, false]);
    b.key(Key::Delete, false);
    assert_eq!((shown(&mut b, "A1"), shown(&mut b, "A2"), shown(&mut b, "C2")), (String::new(), "2".into(), String::new()));
    undo(&mut b);
    undo(&mut b);
    assert!(!bold(&mut b, "C1") && shown(&mut b, "C1") == "10");
    // Ctrl on something selected takes it away; a plain click leaves only that.
    select(&mut b, "A1:A3");
    click(&mut b, "A2", CTRL);
    assert_eq!(selected(&mut b), ["A1", "A3"]);
    click(&mut b, "C4", Mods::default());
    assert_eq!(selected(&mut b), ["C4"]);
    // Whole columns from their headers.
    let head = |b: &mut Bench, a: &str| {
        let (x, _) = at(b, a);
        (x, view(b).body()[1] - 6.)
    };
    let (p, q) = (head(&mut b, "A1"), head(&mut b, "C1"));
    drag(&mut b, p, p, Mods::default());
    drag(&mut b, q, q, CTRL);
    assert_eq!(selected(&mut b), ["A1:A1048576", "C1:C1048576"]);
    b.app.make(Action::Columns(-1));
    b.paint();
    assert_eq!((shown(&mut b, "A4"), shown(&mut b, "A1"), shown(&mut b, "B1")), ("4".into(), String::new(), String::new()));
    undo(&mut b);
    assert_eq!(shown(&mut b, "C2"), "20");
}

#[test]
fn copies_ranges_that_go_together() {
    let mut b = book(&[("A1", "1"), ("B1", "2"), ("A3", "3"), ("B3", "4"), ("C5", "9")]);
    view(&mut b).choose_many(&[r("A1:B1"), r("A3:B3")]);
    let Some(WindowCommand::Copy(s)) = b.key(Key::Char('c'), true) else { panic!() };
    assert_eq!(s, "1\t2\n3\t4\n");
    select(&mut b, "D1");
    b.app.paste(&s);
    assert_eq!((shown(&mut b, "D2"), shown(&mut b, "E2"), shown(&mut b, "D3")), ("3".into(), "4".into(), String::new()));
    view(&mut b).choose_many(&[r("A1:B1"), r("C5")]);
    assert!(b.key(Key::Char('c'), true).is_none());
}

#[test]
fn drags_a_range_to_move_or_copy_it() {
    let mut b = book(&[("A1", "1"), ("A2", "=A1+1"), ("C1", "=A2")]);
    select(&mut b, "A1:A2");
    let (from, to) = (at(&mut b, "A2"), at(&mut b, "B5"));
    drag(&mut b, from, to, Mods::default());
    assert_eq!((shown(&mut b, "B4"), formula(&mut b, "B5"), formula(&mut b, "C1"), shown(&mut b, "A1")), ("1".into(), "B4+1".into(), "B5".into(), String::new()));
    assert_eq!(selected(&mut b), ["B4:B5"]);
    undo(&mut b);
    assert_eq!((shown(&mut b, "A1"), formula(&mut b, "C1")), ("1".into(), "A2".into()));
    // With Ctrl it is copied. What counts is Ctrl when it is dropped.
    select(&mut b, "A1:A2");
    b.paint();
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, Mods::default(), 1);
    b.app.move_to(to.0, to.1);
    b.app.modifiers(CTRL);
    b.app.release(to.0, to.1);
    assert_eq!((shown(&mut b, "A1"), formula(&mut b, "B5"), formula(&mut b, "C1")), ("1".into(), "B4+1".into(), "A2".into()));
    // A single cell, from its edge; from inside, dragging selects.
    let c = view(&mut b).bbox(r("A1"));
    click(&mut b, "A1", Mods::default());
    let to = at(&mut b, "D8");
    drag(&mut b, (c[0] + c[2] / 3., c[1] + c[3]), to, Mods::default());
    assert_eq!((shown(&mut b, "D8"), shown(&mut b, "A1")), ("1".into(), String::new()));
    // Just a click inside a selection picks that cell.
    select(&mut b, "A1:C4");
    b.paint();
    click(&mut b, "B2", Mods::default());
    assert_eq!(selected(&mut b), ["B2"]);
}

#[test]
fn insert_and_delete_cells_from_their_dialog() {
    let mut b = book(&[("A1", "1"), ("A2", "2"), ("B2", "x"), ("C1", "=A2")]);
    select(&mut b, "A2");
    b.app.key(Key::Char('+'), BOTH, None);
    b.paint();
    assert!(b.app.dialog.is_some());
    b.key(Key::Enter, false);
    assert_eq!((shown(&mut b, "A3"), shown(&mut b, "B2"), formula(&mut b, "C1")), ("2".into(), "x".into(), "A3".into()));
    b.app.key(Key::Char('-'), BOTH, None);
    b.paint();
    b.app.dialog_action(Act::Choose(10, 0));
    b.key(Key::Enter, false);
    assert_eq!((shown(&mut b, "A2"), formula(&mut b, "C1")), ("2".into(), "A2".into()));
    b.action(order(CellsOp::Menu));
    b.action(order(CellsOp::Insert));
    b.app.dialog_action(Act::Choose(10, 1));
    b.key(Key::Enter, false);
    assert_eq!((shown(&mut b, "B2"), shown(&mut b, "C2")), ("2".into(), "x".into()));
}

#[test]
fn sizes_and_hidden_rows() {
    let mut b = book(&[("A1", "a"), ("A5", "un texto bastante largo")]);
    let height = |b: &mut Bench, f| view(b).sheet().unwrap().height.size(f).round();
    let usual = height(&mut b, 0);
    view(&mut b).choose_many(&[r("A1:A2"), r("A4")]);
    b.app.cells_op(CellsOp::Size(true));
    b.paint();
    for c in "2".chars() {
        b.app.key(Key::Char(c), Mods::default(), Some("2"));
    }
    b.key(Key::Enter, false);
    let px = (2. * measures::unit().points() * 96. / 72.).round() as f64;
    assert_eq!([0, 1, 2, 3].map(|f| height(&mut b, f)), [px, px, usual, px]);
    // As they are, they stay as they are: also if they are not all the same.
    for rows in ["A1:A3", "A3", "A1:A10", "A1:A2"] {
        select(&mut b, rows);
        let steps = b.app.tabs[0].editor.as_ref().unwrap().version();
        b.app.cells_op(CellsOp::Size(true));
        assert_eq!(b.app.dialog.as_ref().unwrap().text(1).is_empty(), rows.starts_with("A1:A") && rows != "A1:A2", "{rows}");
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none() && b.app.tabs[0].editor.as_ref().unwrap().version() == steps, "{rows}");
    }
    view(&mut b).choose_many(&[r("A1:A2"), r("A4")]);
    b.app.make(Action::Hide(true, true));
    assert_eq!([0, 2, 3].map(|f| height(&mut b, f)), [0., usual, 0.]);
    // Showing them does not touch the ones in view.
    select(&mut b, "A1:A10");
    b.app.make(Action::Hide(true, false));
    assert_eq!([0, 2, 3].map(|f| height(&mut b, f)), [px, usual, px]);
    b.app.cells_op(CellsOp::Optimal(true));
    assert_eq!([0, 3].map(|f| height(&mut b, f)), [usual, usual]);
    let width = view(&mut b).sheet().unwrap().width.size(0);
    b.app.cells_op(CellsOp::Optimal(false));
    assert!(view(&mut b).sheet().unwrap().width.size(0) > width);
}

#[test]
fn fills_with_keys_and_with_the_series_dialog() {
    let mut b = book(&[("A1", "5"), ("B1", "=A1*2"), ("D1", "enero"), ("E9", "1")]);
    select(&mut b, "A1:B3");
    b.key(Key::Char('d'), true);
    assert_eq!((shown(&mut b, "A3"), formula(&mut b, "B3")), ("5".into(), "A3*2".into()));
    // A single cell takes the one to its left.
    select(&mut b, "C1");
    b.key(Key::Char('j'), true);
    assert_eq!(formula(&mut b, "C1"), "B1*2");
    select(&mut b, "E7:E9");
    b.app.cells_op(CellsOp::Fill(Side::Up));
    assert_eq!(shown(&mut b, "E7"), "1");
    select(&mut b, "D1:D4");
    b.app.dialog_action(Act::Open(Open::Series));
    b.app.dialog_action(Act::Choose(11, 3));
    b.key(Key::Enter, false);
    assert_eq!(shown(&mut b, "D4"), "abril");
    select(&mut b, "F1:F4");
    b.app.dialog_action(Act::Open(Open::Series));
    b.app.dialog_action(Act::Choose(10, 2));
    b.paint();
    b.app.dialog.as_mut().unwrap().fields.insert(3, TextField::new("10"));
    b.key(Key::Enter, false);
    assert_eq!((shown(&mut b, "F4"), shown(&mut b, "F1")), ("10".into(), "13".into()));
}

#[test]
fn formulas_brush_and_shortcuts() {
    let mut b = book(&[("A1", "1234,5"), ("A2", "=A1*2"), ("C5", "x")]);
    b.app.key(Key::Char('`'), CTRL, None);
    b.paint();
    assert!(view(&mut b).sheet().unwrap().show_formulas);
    b.app.key(Key::Char('`'), CTRL, None);
    // Number formats.
    select(&mut b, "A1");
    b.app.key(Key::Char('%'), BOTH, None);
    assert!(shown(&mut b, "A1").contains('%'));
    b.action(Action::Bold);
    // The brush paints one place and is put away.
    b.action(Action::Letters(letters::Op::Brush));
    click(&mut b, "C5", Mods::default());
    let v = view(&mut b);
    let h = v.sheet().unwrap();
    assert_eq!(h.style(4, 2), h.style(0, 0));
    assert!(b.app.brush.is_none());
    // Column, row and data around.
    select(&mut b, "A2");
    b.app.key(Key::Char(' '), CTRL, None);
    assert_eq!(selected(&mut b), ["A1:A1048576"]);
    select(&mut b, "A2");
    b.app.key(Key::Char(' '), Mods { shift: true, ..Default::default() }, Some(" "));
    assert_eq!(selected(&mut b), ["A2:XFD2"]);
    select(&mut b, "A2");
    b.app.key(Key::Char('*'), CTRL, None);
    assert_eq!(selected(&mut b), ["A1:A2"]);
    b.app.cells_op(CellsOp::FreezeFirst(true));
    assert_eq!(view(&mut b).sheet().unwrap().frozen, (1, 0));
    // With something else frozen it changes to that, and again it is taken away.
    for place in [(0, 1), (0, 0)] {
        b.app.cells_op(CellsOp::FreezeFirst(false));
        assert_eq!(view(&mut b).sheet().unwrap().frozen, place);
    }
}

#[test]
fn paste_special_links_and_makes_room() {
    let mut b = book(&[("A1", "7"), ("C1", "x")]);
    select(&mut b, "A1");
    let Some(WindowCommand::Copy(s)) = b.key(Key::Char('c'), true) else { panic!() };
    select(&mut b, "C1");
    b.app.make(Action::PasteValues);
    b.app.paste(&s);
    b.paint();
    assert!(b.app.dialog.is_some());
    b.app.dialog_action(Act::Choose(10, 0));
    b.app.dialog_action(Act::Toggle(14));
    b.app.dialog_action(Act::Choose(15, 1));
    b.key(Key::Enter, false);
    assert!(formula(&mut b, "C1").ends_with("!$A$1"));
    assert_eq!((shown(&mut b, "C1"), shown(&mut b, "C2")), ("7".into(), "x".into()));
}

/// Out of the menu of a cell, a link goes with how it looks, in all that is chosen.
#[test]
fn a_link_is_removed_with_its_look() {
    let mut b = book(&[("A1", "web"), ("A2", "otra"), ("A3", "x")]);
    for f in 0..2 {
        b.app.edit(|e, v| e.link(&mut v.workbook, 0, (f, 0), Some("https://example.org/".into()), None));
    }
    let look = |b: &mut Bench, f: u32| {
        let v = b.app.sheet_view().unwrap();
        let (h, e) = (v.sheet().unwrap(), &v.workbook.styles);
        let l = e.font(e.style(h.style(f, 0)));
        (h.link(f, 0).is_some(), l.underline, l.color.is_some_and(|c| c & 0xFFFFFF != 0))
    };
    assert_eq!((look(&mut b, 0), look(&mut b, 1)), ((true, true, true), (true, true, true)));
    let remove = |b: &mut Bench| {
        let mut v = vec![];
        b.app.note_options(&mut v);
        let a = v.into_iter().find(|o| o.text.ends_with("Quitar hipervínculo")).and_then(|o| o.order).unwrap();
        b.app.make(a);
    };
    select(&mut b, "A1");
    remove(&mut b);
    assert_eq!((look(&mut b, 0), look(&mut b, 1)), ((false, false, false), (true, true, true)));
    b.key(Key::Char('z'), true);
    assert_eq!(look(&mut b, 0), (true, true, true));
    select(&mut b, "A1:A3");
    remove(&mut b);
    assert_eq!((look(&mut b, 0), look(&mut b, 1)), ((false, false, false), (false, false, false)));
}


/// With the shortcuts of Office, the signs that are other formats there, and the one that takes
/// cells away here.
#[test]
fn signs_of_office() {
    let mut b = book(&[("A1", "0,5"), ("A2", "7")]);
    b.app.key_set.set(Some(keys::Set::Microsoft));
    select(&mut b, "A1");
    let mut press = |c: char| {
        b.app.key(Key::Char(c), BOTH, None);
        shown(&mut b, "A1")
    };
    assert_eq!(press('"'), "12:00");
    assert_eq!(press('^'), "5,00E-01");
    assert_eq!(press('-'), "5,00E-01", "the cells stay where they were");
    assert!(b.app.dialog.is_none());
}

#[test]
fn the_address_of_a_link_is_copied() {
    let mut b = book(&[("A1", "web"), ("A2", "x")]);
    let copy = Action::Herr(super::tools::Hr::CopyLink);
    b.app.edit(|e, v| e.link(&mut v.workbook, 0, (0, 0), Some("mailto:ana@example.org".into()), None));
    let offered = |b: &mut Bench, a: &str| {
        select(b, a);
        let mut v = vec![];
        b.app.note_options(&mut v);
        v.iter().any(|o| o.order == Some(copy.clone()))
    };
    assert!(!offered(&mut b, "A2") && offered(&mut b, "A1"));
    assert_eq!(b.app.make(copy.clone()), Some(WindowCommand::Copy("ana@example.org".into())));
}

fn width(b: &mut Bench, c: u32) -> f64 {
    view(b).sheet().unwrap().width.size(c)
}
/// An account that is kept as a text is not cut by what the next column has; other texts are, as always.
#[test]
fn an_account_grows_its_column() {
    let mut b = book(&[("B1", "x"), ("B2", "x"), ("D1", "x")]);
    let usual = width(&mut b, 0);
    let write = |b: &mut Bench, a: &str, t: &str| {
        select(b, a);
        t.chars().for_each(|c| _ = b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string())));
        b.key(Key::Enter, false);
    };
    write(&mut b, "A2", "'Un texto largo de verdad 123456");
    assert_eq!(width(&mut b, 0), usual);
    write(&mut b, "A1", "'21000418401234567891");
    assert!(width(&mut b, 0) > usual * 1.5, "{}", width(&mut b, 0));
    write(&mut b, "C1", "'ES91 2100 0418 4502 0005 1332");
    assert!(width(&mut b, 2) > usual * 1.5);
    undo(&mut b);
    assert_eq!(width(&mut b, 2), usual);
    // With nothing next to it, it is seen whole over the next cells.
    write(&mut b, "E1", "'21000418401234567891");
    assert_eq!(width(&mut b, 4), usual);
    write(&mut b, "F1", "x");
    assert!(width(&mut b, 4) > usual * 1.5);
}
/// Whoever fills in a protected template sees the date that they write.
#[test]
fn a_date_is_seen_in_a_protected_sheet() {
    let mut b = book(&[("A1", "Fecha")]);
    let usual = width(&mut b, 1);
    select(&mut b, "B1");
    b.app.stylize(&|_, _, _| vec![::spreadsheet::Restyle::Locked(false)]);
    b.app.edit(|e, v| e.protect(&mut v.workbook, 0, true)).unwrap();
    "20/12/2026".chars().for_each(|c| _ = b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string())));
    b.key(Key::Enter, false);
    assert_eq!(shown(&mut b, "B1"), "20/12/2026");
    assert!(width(&mut b, 1) > usual);
}
/// A total with decimals was seen as 5,87E+09; its decimals may go, but no column grows only for them.
#[test]
fn a_total_with_decimals_is_not_a_power_of_ten() {
    let mut b = book(&[("A1", "5866374773,5"), ("B1", "33,3333333333333"), ("C1", "1553867,96")]);
    let usual = width(&mut b, 3);
    let edit = |b: &mut Bench, a: &str, t: &str| {
        select(b, a);
        t.chars().for_each(|c| _ = b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string())));
        b.key(Key::Enter, false);
    };
    edit(&mut b, "A2", "=A1*1");
    edit(&mut b, "B2", "=B1*1");
    edit(&mut b, "C2", "=C1*1");
    assert!(width(&mut b, 0) > usual, "{}", width(&mut b, 0));
    assert_eq!((width(&mut b, 1), width(&mut b, 2)), (usual, usual));
}
/// What the program writes is seen: the column grows, unless somebody chose its width.
#[test]
fn a_column_grows_for_what_is_written() {
    let mut b = book(&[("A1", "Fecha")]);
    let usual = width(&mut b, 1);
    let today = |b: &mut Bench, a: &str| {
        select(b, a);
        b.key(Key::Char(','), true);
        b.key(Key::Enter, false);
    };
    let fits = |b: &mut Bench| {
        let mut f = std::mem::take(&mut b.app.fonts);
        let done = view(b).grow_columns(0, &[r("A1:Z60")], &mut f).is_empty();
        b.app.fonts = f;
        done
    };
    today(&mut b, "B2");
    assert!(width(&mut b, 1) > usual && fits(&mut b));
    undo(&mut b);
    assert_eq!((width(&mut b, 1), shown(&mut b, "B2").as_str()), (usual, ""));
    // By hand it stays; hidden, it is not brought back.
    b.app.edit(|e, v| e.widths_of(&mut v.workbook, 0, &[(2, 2, 40.)]));
    today(&mut b, "C2");
    b.app.edit(|e, v| e.show_rows(&mut v.workbook, 0, false, &[(3, 3)], false));
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(1, 3, "24/12/2026".into())]));
    assert_eq!((width(&mut b, 2), width(&mut b, 3)), (40., 0.));
    // Fitted to what it has, it goes on growing.
    b.app.edit(|e, v| e.fitted_widths(&mut v.workbook, 0, &[(2, 2, 40.)]));
    today(&mut b, "C2");
    assert!(width(&mut b, 2) > 40.);
}
/// The totals of a long list, and the column that a table computes.
#[test]
fn a_column_grows_for_totals_and_computed_ones() {
    let mut b = book(&[("A1", "Zona"), ("B1", "Importe")]);
    let rows = 400;
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, (1..=rows).flat_map(|f| [(f, 0, format!("z{}", f / 200)), (f, 1, "999,25".into())]).collect()));
    b.app.edit(|e, v| e.style(&mut v.workbook, 0, r("B2:B401"), &|_, _| vec![::spreadsheet::Restyle::Format("#,##0.00 \"€\"".into())]));
    let before = width(&mut b, 1);
    select(&mut b, "A1:B401");
    b.app.make(Action::Data(data::DataAction::Subtotals));
    b.key(Key::Enter, false);
    b.wait();
    assert!(b.app.data.panel.is_none() && width(&mut b, 1) > before, "{before} {}", width(&mut b, 1));

    let mut b = book(&[("A1", "Uds"), ("B1", "Total"), ("A2", "3"), ("A3", "4"), ("A4", "5000000")]);
    b.app.edit(|e, v| e.style(&mut v.workbook, 0, r("B2:B4"), &|_, _| vec![::spreadsheet::Restyle::Format("#,##0.00 \"€\"".into())]));
    b.app.edit(|e, v| e.create_table(&mut v.workbook, 0, r("A1:B4"), true, Some("TableStyleMedium2")));
    assert!(!view(&mut b).sheet().unwrap().tables.is_empty());
    let before = width(&mut b, 1);
    // Only the last one is long: not the one that is typed.
    select(&mut b, "B2");
    for c in "=A2*2".chars() {
        b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
    }
    b.key(Key::Enter, false);
    assert_eq!(shown(&mut b, "B4"), "10.000.000,00 €");
    assert!(width(&mut b, 1) > before);
}
/// The total of a table does not fit where its amounts do, nor in the column that is by hand.
#[test]
fn a_column_grows_for_the_total_of_its_table() {
    for held in [false, true] {
        let mut b = book(&[("A1", "Mes"), ("B1", "Imp"), ("A2", "Ene"), ("A3", "Feb"), ("A4", "Mar"), ("B2", "950,50 €"), ("B3", "980,25 €"), ("B4", "970,15 €")]);
        b.app.edit(|e, v| e.create_table(&mut v.workbook, 0, r("A1:B4"), true, None));
        if held {
            b.app.edit(|e, v| e.widths_of(&mut v.workbook, 0, &[(1, 1, 60.)]));
        } else {
            b.app.edit(|e, v| e.fitted_widths(&mut v.workbook, 0, &[(1, 1, 60.)]));
        }
        select(&mut b, "A2");
        b.app.open_table_design();
        b.paint();
        // The box of the totals row.
        b.action(Action::Dialog(Act::Toggle(5)));
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        assert_eq!(shown(&mut b, "B5"), "2.900,90 €");
        assert_eq!(width(&mut b, 1) > 60., !held);
        undo(&mut b);
        assert_eq!((width(&mut b, 1), shown(&mut b, "B5").as_str()), (60., ""));
    }
    // Every other change that is undone as a whole: here, the rows that a filter copies.
    let mut b = book(&[("A1", "N"), ("A2", "4000000,5 €")]);
    let before = width(&mut b, 3);
    b.app.edit(|e, v| e.advanced_filter(&mut v.workbook, 0, r("A1:A2"), None, ::spreadsheet::filter_more::Destination::Copy(0, 0, 3), false));
    assert_eq!(shown(&mut b, "D2"), shown(&mut b, "A2"));
    assert!(width(&mut b, 3) > before);
}
/// The title of the total of all, beside its amount, is read whole.
#[test]
fn the_titles_of_the_subtotals_are_read() {
    let mut b = book(&[("A1", "Zona"), ("B1", "N"), ("A2", "Este"), ("A3", "Oeste"), ("B2", "1"), ("B3", "2")]);
    let before = width(&mut b, 0);
    let ask = |b: &mut Bench| {
        select(b, "A1:B3");
        b.app.make(Action::Data(data::DataAction::Subtotals));
        b.key(Key::Enter, false);
        assert_eq!(shown(b, "A6"), "Total general");
    };
    ask(&mut b);
    assert!(width(&mut b, 0) > before);
    undo(&mut b);
    assert_eq!(width(&mut b, 0), before);
    b.app.edit(|e, v| e.widths_of(&mut v.workbook, 0, &[(0, 0, 50.)]));
    ask(&mut b);
    assert_eq!(width(&mut b, 0), 50.);
}
/// A series goes on with what the first cells begin, and does not change them.
#[test]
fn a_series_goes_on_with_its_first_cells() {
    let cells = [
        ("A1", "3"), ("A2", "5"), ("B1", "0,5"), ("B2", "0,75"), ("B3", "1"), ("C1", "2"), ("C2", "6"), ("C3", "18"), ("D1", "3"), ("D2", "4"), ("D3", "9"),
        ("E1", "01/03/2026"), ("E2", "08/03/2026"), ("F1", "31/01/2026"), ("F2", "28/02/2026"), ("G1", "01/03/2024"), ("G2", "01/03/2026"),
        ("A9", "4"), ("B9", "1"), ("H1", "9"), ("H2", "7"), ("H3", "2"),
    ];
    let mut b = book(&cells);
    let ask = |b: &mut Bench, what: &str| {
        select(b, what);
        b.app.dialog_action(Act::Open(Open::Series));
        b.paint();
        let step = b.app.dialog.as_ref().unwrap().text(1).to_string();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none(), "{what}");
        step
    };
    for (what, step, last) in [("A1:A6", "2", "13"), ("B1:B5", "0,25", "1,5"), ("C1:C4", "3", "54"), ("D1:D5", "1", "4"), ("E1:E4", "7", "22/03/2026"), ("F1:F3", "1", "31/03/2026"), ("G1:G3", "2", "01/03/2028"), ("A9:D9", "-3", "-5")] {
        assert_eq!(ask(&mut b, what), step, "{what}");
        assert_eq!(shown(&mut b, &what[3..]), last, "{what}");
    }
    // What was written stays.
    for (a, t) in cells {
        assert_eq!(shown(&mut b, a), t, "{a}");
    }
    // With all of them written there is nothing to go on with: only another increment, or choosing the kind, numbers them.
    assert_eq!(ask(&mut b, "H1:H3"), "1");
    assert_eq!(shown(&mut b, "H3"), "2");
    // The other way it begins at the other end, unless the increment is already written.
    let mut b = book(&[("A5", "3"), ("A4", "5")]);
    for (typed, last) in [(None, "11"), (Some("1"), "7")] {
        select(&mut b, "A1:A5");
        b.app.dialog_action(Act::Open(Open::Series));
        if let Some(t) = typed {
            b.app.dialog.as_mut().unwrap().fields.insert(1, crate::text_field::TextField::new("10"));
            b.app.dialog_action(Act::Choose(10, 2));
            assert_eq!(b.app.dialog.as_ref().unwrap().text(1), "10");
            b.app.dialog.as_mut().unwrap().fields.insert(1, crate::text_field::TextField::new(t));
        } else {
            b.app.dialog_action(Act::Choose(10, 2));
            assert_eq!(b.app.dialog.as_ref().unwrap().text(1), "2");
        }
        b.key(Key::Enter, false);
        assert_eq!(shown(&mut b, "A1"), last);
    }
}
/// A text goes on as with the handle, and a month with the next one.
#[test]
fn a_series_begins_as_its_first_cell() {
    let mut b = book(&[("A1", "enero"), ("B1", "ene-26"), ("C1", "2")]);
    b.app.edit(|e, v| e.style(&mut v.workbook, 0, r("B1"), &|_, _| vec![::spreadsheet::Restyle::Format("mmm-yy".into())]));
    for (what, last) in [("A1:A4", "abril"), ("B1:B4", "abr-26"), ("C1:C4", "5")] {
        select(&mut b, what);
        b.app.dialog_action(Act::Open(Open::Series));
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        assert_eq!(shown(&mut b, &what[3..]), last);
    }
}
/// Each button of the ribbon has what it says: what is left of a menu is not of cells nor of objects.
#[test]
fn nothing_out_of_place_in_the_ribbon() {
    let mut b = book(&[("A1", "1")]);
    for menu in ["Insertar", "Datos", "Hoja"] {
        let v = b.app.rest_of(menu);
        assert!(!v.iter().any(|t| t.contains("serie") || t.contains("Organizar")), "{menu}: {v:?}");
    }
}

/// A telephone number is read whole in a column that nobody has touched, as in Excel.
#[test]
fn a_column_grows_for_a_whole_number() {
    let mut b = book(&[]);
    let usual = width(&mut b, 0);
    let write = |b: &mut Bench, a: &str, t: &str| {
        select(b, a);
        for c in t.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.key(Key::Enter, false);
    };
    write(&mut b, "A1", "612345678");
    let nine = width(&mut b, 0);
    assert!(nine > usual);
    write(&mut b, "A2", "34612345678");
    assert!(width(&mut b, 0) > nine);
    undo(&mut b);
    assert_eq!((width(&mut b, 0), shown(&mut b, "A2").as_str()), (nine, ""));
    undo(&mut b);
    assert_eq!(width(&mut b, 0), usual);
    // Decimals are rounded to what fits, and longer ones are not read whole however wide it is.
    for t in ["1234,56789012", "123456789012", "12345"] {
        write(&mut b, "B1", t);
        assert_eq!(width(&mut b, 1), usual, "{t}");
    }
    // Pasted too, also far down; not where somebody chose the width.
    b.app.edit(|e, v| e.widths_of(&mut v.workbook, 0, &[(4, 4, 50.)]));
    let text: String = (0..9000).map(|k| format!("{}\t{}\n", if k == 8000 { -612345678i64 } else { k }, 612345678)).collect();
    select(&mut b, "D1");
    b.app.paste(&text);
    b.wait();
    assert!(width(&mut b, 3) > nine, "with its sign");
    assert_eq!(width(&mut b, 4), 50.);
}
/// Hours and decimals go on from the dialog as with the handle.
#[test]
fn a_series_of_hours_is_exact() {
    let mut b = book(&[("A1", "8:00"), ("A2", "8:10"), ("B1", "=A2=NSHORA(8;10;0)"), ("B2", "=A30=NSHORA(12;50;0)"), ("D1", "0,1"), ("D2", "0,2"), ("E1", "7"), ("E2", "9"), ("E3", "11")]);
    let ask = |b: &mut Bench, what: &str| {
        select(b, what);
        b.app.dialog_action(Act::Open(Open::Series));
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
    };
    ask(&mut b, "A1:A30");
    assert_eq!((shown(&mut b, "B1"), shown(&mut b, "B2"), shown(&mut b, "A30")), ("VERDADERO".into(), "VERDADERO".into(), "12:50".into()));
    undo(&mut b);
    assert_eq!((shown(&mut b, "A2"), shown(&mut b, "A3")), ("8:10".into(), "".into()));
    // Each column with its own.
    ask(&mut b, "D1:E6");
    assert_eq!((shown(&mut b, "D3"), shown(&mut b, "D6"), shown(&mut b, "E3"), shown(&mut b, "E6")), ("0,3".into(), "0,6".into(), "11".into(), "17".into()));
    undo(&mut b);
    assert_eq!((shown(&mut b, "D3"), shown(&mut b, "E3"), shown(&mut b, "E4")), ("".into(), "11".into(), "".into()));
}
/// What the dialog proposes changes nothing that is written; what somebody chooses does.
#[test]
fn an_accepted_series_keeps_what_is_written() {
    let cells = [("A1", "Name"), ("A2", "n0"), ("B1", "q"), ("C1", "8:00"), ("C2", "nota"), ("D1", "3"), ("D2", "5"), ("D3", "9"), ("E1", "1"), ("E3", "7")];
    let mut b = book(&cells);
    let was = |b: &mut Bench| cells.map(|x| shown(b, x.0));
    let before = was(&mut b);
    for what in ["A1:A2", "A1:B1", "C1:C2", "D1:D3", "E1:E4", "C1:E1", "A1:E4"] {
        select(&mut b, what);
        b.app.dialog_action(Act::Open(Open::Series));
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none(), "{what}");
        assert_eq!(was(&mut b), before, "{what}");
    }
    select(&mut b, "D1:D3");
    b.app.dialog_action(Act::Open(Open::Series));
    b.app.dialog_action(Act::Choose(11, 0));
    b.key(Key::Enter, false);
    assert_eq!((shown(&mut b, "D2"), shown(&mut b, "D3")), ("4".into(), "5".into()));
}
/// Table Design proposes the total of the last column, as the ribbon gives it.
#[test]
fn a_totals_row_from_table_design_adds_up() {
    for at in ["B2", "A2"] {
        let mut b = book(&[("A1", "Mes"), ("B1", "Imp"), ("A2", "Ene"), ("A3", "Feb"), ("B2", "10"), ("B3", "20")]);
        b.app.edit(|e, v| e.create_table(&mut v.workbook, 0, r("A1:B3"), true, None));
        let row = |b: &mut Bench| (shown(b, "A4"), shown(b, "B4"));
        select(&mut b, at);
        b.app.open_table_design();
        b.paint();
        b.action(Action::Dialog(Act::Toggle(5)));
        b.key(Key::Enter, false);
        assert_eq!(row(&mut b), ("Total".into(), "30".into()), "{at}");
        // Opened and accepted again, nothing goes.
        b.app.open_table_design();
        b.key(Key::Enter, false);
        assert_eq!(row(&mut b), ("Total".into(), "30".into()), "{at}");
        // Another one, and none.
        select(&mut b, "B2");
        for (k, t) in [(2, "15"), (0, "")] {
            b.app.open_table_design();
            b.app.dialog_action(Act::Choose(11, k));
            b.key(Key::Enter, false);
            assert_eq!(shown(&mut b, "B4"), t);
        }
        for _ in 0..4 {
            undo(&mut b);
        }
        assert_eq!(row(&mut b), ("".into(), "".into()));
    }
}
/// Dragged beyond the edge the sheet scrolls under the range, which is left where it was being shown.
#[test]
fn dragged_beyond_the_edge() {
    for m in [Mods::default(), CTRL] {
        let mut b = book(&[("A1", "uno"), ("B2", "dos")]);
        select(&mut b, "A1:B2");
        b.paint();
        let c = view(&mut b).bbox(r("A1:B2"));
        let (body, from) = (view(&mut b).body(), (c[0] + 20., c[1] + c[3] - 1.));
        for to in [(from.0 + 60., body[1] + body[3] + 40.), (body[0] + body[2] + 30., from.1 + 60.), (body[0] + body[2] + 30., body[1] + body[3] + 30.)] {
            b.app.move_to(from.0, from.1);
            b.app.press(from.0, from.1, m, 1);
            assert!(matches!(b.app.dnd, Drag::Cells { .. }));
            for k in 1..=6 {
                b.app.move_to(to.0, to.1 + (k % 2) as f32);
                b.paint();
            }
            let shown = view(&mut b).fill.unwrap();
            b.app.release(to.0, to.1);
            assert_eq!(view(&mut b).selection().unwrap().0, shown, "{to:?}");
            b.app.make(Action::Undo);
            select(&mut b, "A1:B2");
            view(&mut b).shift(-1e6, -1e6);
            b.paint();
        }
    }
}
