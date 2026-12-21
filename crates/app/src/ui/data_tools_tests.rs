//! UI tests of page headers, page breaks and the other data tools.
use super::data::DataAction;
use super::data_tools::Tool;
use super::dialog::Act;
use super::tests::Bench;
use super::*;

fn tool(b: &mut Bench, t: Tool) {
    b.action(Action::Data(DataAction::Tool(t)));
    b.paint();
}
fn sheet(b: &mut Bench) -> std::sync::Arc<::spreadsheet::Sheet> {
    b.app.sheet_view().unwrap().sheet().unwrap()
}
fn dialog(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}
fn set(b: &mut Bench, id: u8, s: &str) {
    b.app.dialog.as_mut().unwrap().set(id, s);
}

#[test]
fn three_zone_header_dialog() {
    let mut b = Bench::table();
    b.action(Action::OpenHeaderFooter(true));
    // The cursor is in the middle of the footer: a field goes there.
    set(&mut b, 5, "Pág. ");
    b.app.dialog.as_mut().unwrap().fields.get_mut(&5).unwrap().set(6, false);
    b.paint();
    dialog(&mut b, Act::Button(10));
    set(&mut b, 1, "I&D");
    // Its own first page.
    dialog(&mut b, Act::Toggle(7));
    set(&mut b, 2, "Portada");
    dialog(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let p = sheet(&mut b).print.clone();
    assert_eq!((p.header.as_str(), p.footer.as_str()), ("&LI&&D", "&CPág. &P"));
    assert_eq!(p.first, Some(("&CPortada".into(), String::new())));
    assert_eq!(p.even, None);
    b.key(Key::Char('z'), true);
    assert_eq!(sheet(&mut b).print, Default::default());
}

#[test]
fn page_breaks_are_dragged() {
    let mut b = Bench::table();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(20, 1, "x".into())])).unwrap();
    b.app.edit(|e, v| e.page_break(&mut v.workbook, 0, true, 10, true)).unwrap();
    tool(&mut b, Tool::BreakView);
    let at = |b: &mut Bench, f: u32| {
        let c = b.app.sheet_view().unwrap().bbox(::spreadsheet::Range::single(f, 0));
        (c[0] + 20., c[1] + 0.5)
    };
    let drag = |b: &mut Bench, from: (f32, f32), to: (f32, f32)| {
        b.app.move_to(from.0, from.1);
        b.app.press(from.0, from.1, Mods::default(), 1);
        b.app.move_to(to.0, to.1);
        b.paint();
        b.app.release(to.0, to.1);
        b.paint();
    };
    let (p, q) = (at(&mut b, 10), at(&mut b, 14));
    assert_eq!(b.app.sheet_view().unwrap().break_at(p.0, p.1), Some((true, 10)));
    drag(&mut b, p, q);
    assert_eq!(sheet(&mut b).print.breaks.0, [14]);
    // Over the header it goes away, and one step brings it back.
    let q = at(&mut b, 14);
    let top = at(&mut b, 0).1 - 10.;
    drag(&mut b, q, (q.0, top));
    assert!(sheet(&mut b).print.breaks.0.is_empty());
    b.key(Key::Char('z'), true);
    assert_eq!(sheet(&mut b).print.breaks.0, [14]);
    // Without the view there is nothing to grab.
    tool(&mut b, Tool::BreakView);
    assert_eq!(b.app.sheet_view().unwrap().break_at(q.0, q.1), None);
}
