//! A split window: one writes, moves, drags and fills in the pane that was clicked last.
use super::calc_tools::CalcAct;
use super::tests::Bench;
use super::*;
use crate::sheet_view::SheetView;
use ::spreadsheet::Range;

/// Numbers in 200 rows and 40 columns, split under row 6 and after column C; the second panes far away.
fn split(rtl: bool) -> Bench {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.edit(|e, v| {
        e.write(&mut v.workbook, 0, (0..200).flat_map(|f| (0..40).map(move |c| (f, c, format!("{}", f * 100 + c)))).collect())
    }).unwrap();
    std::sync::Arc::make_mut(&mut view(&mut b).workbook.sheets[0]).rtl = rtl;
    b.paint();
    view(&mut b).go_to_cell(6, 3);
    b.app.calc_act(CalcAct::Split);
    b.paint();
    assert_eq!(view(&mut b).active_pane(), (false, false));
    view(&mut b).go_to_cell(100, 20);
    b.paint();
    b
}
fn view(b: &mut Bench) -> &mut SheetView {
    b.app.sheet_view().unwrap()
}
/// The first cell of the first pane and of the second one.
fn firsts(b: &mut Bench) -> ((u32, u32), (u32, u32)) {
    let l = view(b).looks()[0];
    (l.origin, l.panes.second.unwrap())
}
/// A point `(x, y)` away from where the cells begin.
fn point(b: &mut Bench, x: f32, y: f32) -> (f32, f32) {
    let c = view(b).body();
    let r = view(b).seen([c[0] + x, c[1] + y, 0., 0.]);
    (r[0], r[1])
}
fn click(b: &mut Bench, (x, y): (f32, f32), times: u32) {
    b.app.move_to(x, y);
    for n in 1..=times {
        b.app.press(x, y, Mods::default(), n);
        b.app.release(x, y);
    }
    b.paint();
}
fn cursor(b: &mut Bench) -> (u32, u32) {
    view(b).selection().unwrap().1
}
fn text(b: &mut Bench, f: u32, c: u32) -> String {
    let v = view(b);
    v.workbook.visible(&v.workbook.sheets[0], f, c)
}
fn type_text(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}

#[test]
fn what_is_typed_goes_in_the_pane_that_was_clicked() {
    for rtl in [false, true] {
        let mut b = split(rtl);
        let was = firsts(&mut b);
        assert_eq!(was.0, (0, 0));
        assert!(was.1 .0 > 50 && was.1 .1 > 5, "{was:?}");
        // The cell of the top left pane is edited where it is seen, and the others stay.
        let p = point(&mut b, 80., 30.);
        click(&mut b, p, 2);
        assert_eq!((view(&mut b).active_pane(), cursor(&mut b), firsts(&mut b)), ((true, true), (1, 1), was));
        let field = b.app.areas.iter().rev().find(|z| z.1 == Action::TextField(FieldId::Cell)).expect("the cell is being typed").0;
        assert!(inside(field, p.0, p.1), "{field:?} {p:?}");
        b.key(Key::Esc, false);
        type_text(&mut b, "7");
        b.key(Key::Enter, false);
        assert_eq!((text(&mut b, 1, 1), firsts(&mut b)), ("7".into(), was));
        // Going down with the arrows scrolls that pane, and the one beside it.
        for _ in 0..10 {
            b.key(Key::Down, false);
        }
        b.paint();
        let now = firsts(&mut b);
        assert!(now.0 .0 > 0 && now.0 .1 == 0 && now.1 == was.1, "{now:?}");
        let (pane, cell) = (view(&mut b).pane_body(), cursor(&mut b));
        let c = view(&mut b).bbox(Range::single(cell.0, cell.1));
        assert!(c[1] >= pane[1] - 1. && c[1] + c[3] <= pane[1] + pane[3] + 1., "{c:?} {pane:?}");
        // The top right one shares its rows and has its own columns.
        let p = point(&mut b, 400., 30.);
        click(&mut b, p, 1);
        assert_eq!((view(&mut b).active_pane(), firsts(&mut b)), ((true, false), now));
        assert!(cursor(&mut b).0 < 20 && cursor(&mut b).1 >= was.1 .1, "{:?}", cursor(&mut b));
    }
}

#[test]
fn the_bars_are_of_the_pane_in_use_and_the_wheel_of_the_one_under_it() {
    let mut b = split(false);
    let was = firsts(&mut b);
    let p = point(&mut b, 80., 30.);
    click(&mut b, p, 1);
    b.app.wheel(0., 200., Mods::default());
    b.paint();
    let now = firsts(&mut b);
    assert!(now.0 .0 > 0 && now.1 == was.1, "{now:?}");
    assert_eq!(b.app.bar(true).unwrap().0, view(&mut b).sheet().unwrap().height.pos(now.0 .0));
    // Over another one the wheel moves that one, and one goes on writing in the same.
    let q = point(&mut b, 400., 300.);
    b.app.move_to(q.0, q.1);
    b.app.wheel(0., 200., Mods::default());
    b.paint();
    let then = firsts(&mut b);
    assert!(then.0 == now.0 && then.1 .0 > now.1 .0, "{then:?}");
    assert_eq!(view(&mut b).active_pane(), (true, true));
    // The zoom keeps the cell under the pointer, in whichever pane it is.
    for q in [p, point(&mut b, 400., 300.)] {
        let cell = view(&mut b).place(q.0, q.1);
        view(&mut b).set_zoom_at(1.3, q);
        b.paint();
        assert_eq!(view(&mut b).place(q.0, q.1), cell);
        assert_eq!(view(&mut b).active_pane(), (true, true));
        view(&mut b).set_zoom_at(1., q);
        b.paint();
    }
}

#[test]
fn a_selection_and_a_fill_stay_in_their_pane() {
    let mut b = split(false);
    let was = firsts(&mut b);
    let from = point(&mut b, 80., 30.);
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, Mods::default(), 1);
    // Over the pane below, the top one scrolls instead of jumping to its rows.
    let to = point(&mut b, 80., 200.);
    b.app.move_to(to.0, to.1);
    b.paint();
    b.app.release(to.0, to.1);
    b.paint();
    let (r, now) = (view(&mut b).selection().unwrap().0, firsts(&mut b));
    assert!(r.f0 == 1 && r.f1 > 5 && r.f1 < 20, "{r:?}");
    assert!(now.0 .0 > 0 && now.1 == was.1, "{now:?}");
    // The handle is taken where it is seen, in that pane.
    view(&mut b).go_to_cell(2, 1);
    b.paint();
    let c = view(&mut b).bbox(Range::single(2, 1));
    let h = (c[0] + c[2] - 1., c[1] + c[3] - 1.);
    assert!(view(&mut b).on_handle(h.0, h.1));
    b.app.move_to(h.0, h.1);
    b.app.press(h.0, h.1, Mods::default(), 1);
    b.app.move_to(h.0, h.1 + 45.);
    b.app.release(h.0, h.1 + 45.);
    b.wait();
    b.paint();
    assert_eq!((text(&mut b, 3, 1), text(&mut b, 4, 1)), ("201".into(), "201".into()));
    assert_eq!(firsts(&mut b).1, was.1);
}

/// The border of a column is found in the headers of each pane, and is of that column.
#[test]
fn borders_of_columns_in_every_pane() {
    let mut b = split(false);
    let body = view(&mut b).body();
    for pane in [(false, true), (false, false)] {
        let x0 = point(&mut b, if pane.1 { 5. } else { 400. }, 0.).0;
        let x = (0..100).map(|k| x0 + k as f32).find(|x| view(&mut b).border_at(*x, body[1] - 5.).is_some()).expect("a border");
        let (_, c) = view(&mut b).border_at(x, body[1] - 5.).unwrap();
        let before = view(&mut b).sheet().unwrap().width.size(c);
        let was = firsts(&mut b);
        b.app.move_to(x, body[1] - 5.);
        b.app.press(x, body[1] - 5., Mods::default(), 1);
        b.app.move_to(x + 30., body[1] - 5.);
        b.app.release(x + 30., body[1] - 5.);
        b.paint();
        let now = view(&mut b).sheet().unwrap().width.size(c);
        assert!((now - before - 30.).abs() <= 5., "{c}: {before} {now}");
        assert_eq!((view(&mut b).active_pane(), firsts(&mut b)), (pane, was));
    }
}

#[test]
fn f6_goes_through_the_panes_and_then_the_bars() {
    let mut b = split(false);
    view(&mut b).end_pane(false);
    let mut seen = vec![view(&mut b).active_pane()];
    for _ in 0..3 {
        b.key(Key::F6, false);
        assert!(b.app.access.pane.is_none());
        seen.push(view(&mut b).active_pane());
    }
    assert_eq!(seen, [(true, true), (true, false), (false, true), (false, false)]);
    b.key(Key::F6, false);
    assert!(b.app.access.pane.is_some());
    for _ in 0..20 {
        if b.app.access.pane.is_none() {
            break;
        }
        b.key(Key::F6, false);
    }
    assert_eq!((b.app.access.pane.is_none(), view(&mut b).active_pane()), (true, (true, true)));
    // Backwards from the first one there are the bars too.
    b.app.key(Key::F6, Mods { shift: true, ..Default::default() }, None);
    assert!(b.app.access.pane.is_some());
}

#[test]
fn the_panes_come_back_from_the_file_and_from_the_pages() {
    let mut b = split(false);
    let p = point(&mut b, 400., 30.);
    click(&mut b, p, 1);
    let now = |b: &mut Bench| (firsts(b), view(b).active_pane(), cursor(b));
    let was = now(&mut b);
    assert_eq!(was.1, (true, false));
    view(&mut b).tell_place();
    let bytes = b.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
    let l = ::spreadsheet::Workbook::from_package(&mut ::ooxml::Package::from_bytes(bytes).unwrap(), &mut |_| {}).unwrap();
    let n = SheetView::fresh(l);
    let k = n.looks()[0];
    assert_eq!(((k.origin, k.panes.second.unwrap()), n.active_pane(), n.selection().unwrap().1), was);
    // By pages there is only one, and then they are as they were.
    b.app.toggle_pages();
    b.paint();
    assert_eq!(view(&mut b).active_pane(), (false, false));
    b.app.toggle_pages();
    b.paint();
    assert_eq!(now(&mut b), was);
}
