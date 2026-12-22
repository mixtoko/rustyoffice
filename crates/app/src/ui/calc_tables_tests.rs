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
fn act(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}

#[test]
fn made_with_ctrl_t_and_designed() {
    let mut b = Bench::table();
    b.key(Key::Char('t'), true);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(RANGE), "A1:B5");
    // Light 9.
    act(&mut b, Act::Choose(STYLE, 9));
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
    let t = sheet(&mut b).tables[0].clone();
    assert_eq!((t.name.as_str(), t.range, t.style.as_deref()), ("Tabla1", Range::read("A1:B5").unwrap(), Some("TableStyleLight9")));
    // Inside the table Ctrl+T opens its design.
    b.app.sheet_view().unwrap().choose(Range::read("B3").unwrap());
    b.key(Key::Char('t'), true);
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
    b.key(Key::Char('t'), true);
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
