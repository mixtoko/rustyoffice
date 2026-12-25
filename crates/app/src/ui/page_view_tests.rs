//! A sheet seen by pages and edited there, with the mouse and the keyboard.
use super::data::DataAction;
use super::data_tools::Tool;
use super::tests::Bench;
use super::*;
use crate::sheet_view::{Margin, SheetView};
use ::spreadsheet::shapes::Shape;
use ::spreadsheet::Range;

/// Numbers down to `rows`, in four columns, on A4.
fn pages(rows: u32) -> Bench {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.edit(|e, v| {
        e.write(&mut v.workbook, 0, (0..rows).flat_map(|f| (0..4).map(move |c| (f, c, format!("{}", f * 10 + c)))).collect())
    }).unwrap();
    b.paint();
    toggle(&mut b);
    b
}
fn toggle(b: &mut Bench) {
    b.app.make(Action::Data(DataAction::Tool(Tool::PageView)));
    b.paint();
}
fn view(b: &mut Bench) -> &mut SheetView {
    b.app.sheet_view().unwrap()
}
fn at(b: &mut Bench, f: u32, c: u32) -> [f32; 4] {
    view(b).bbox(Range::single(f, c))
}
/// The first row that starts a page after the first one.
fn cut(b: &mut Bench) -> u32 {
    (1..200).find(|f| at(b, *f, 0)[1] > at(b, *f - 1, 0)[1] + at(b, *f - 1, 0)[3] + 5.).expect("a second page")
}
fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32)) {
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, Mods::default(), 1);
    b.app.move_to((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
    b.paint();
    b.app.move_to(to.0, to.1);
    b.paint();
    b.app.release(to.0, to.1);
    b.paint();
}

#[test]
fn cells_are_where_they_are_seen() {
    let mut b = pages(120);
    let first = cut(&mut b);
    // As many as in the paper: 297 mm without 1.9 cm above and below, in rows of 20 pixels.
    assert!((40..60).contains(&first), "{first}");
    for (f, c) in [(0, 0), (5, 3), (first - 1, 1), (first, 1), (first + 3, 2)] {
        view(&mut b).go_to_cell(f, c);
        b.paint();
        let [x, y, w, h] = at(&mut b, f, c);
        let v = view(&mut b);
        assert!(crate::inside(v.body(), x + 1., y + 1.), "{f} {c}");
        for p in [(x + 1., y + 1.), (x + w - 1., y + h - 1.)] {
            assert_eq!((v.place(p.0, p.1), v.margin_at(p.0, p.1)), (Some((Some(f), Some(c))), None));
        }
    }
    // Between the two pages there are no cells, and what is typed goes where the cursor is.
    let [x, y, _, h] = at(&mut b, first - 1, 0);
    let next = at(&mut b, first, 0)[1];
    let v = view(&mut b);
    assert_eq!(v.margin_at(x + 5., y + h + 20.), Some(Margin::Footer));
    assert_eq!(v.margin_at(x + 5., next - 20.), Some(Margin::Header));
    assert!(!v.over_cells(x + 5., next - 20.));
    let before = v.selection();
    b.app.press(x + 5., next - 20., Mods::default(), 1);
    assert_eq!(view(&mut b).selection(), before);
    b.app.press(x + 5., next - 20., Mods::default(), 2);
    assert!(b.app.dialog.is_some(), "the header");
    b.app.dialog = None;
    let p = at(&mut b, first, 0);
    b.app.press(p[0] + 5., p[1] + 5., Mods::default(), 1);
    b.app.release(p[0] + 5., p[1] + 5.);
    b.app.key(Key::Char('7'), Mods::default(), Some("7"));
    b.key(Key::Enter, false);
    b.paint();
    let v = view(&mut b);
    assert_eq!(v.workbook.visible(&v.workbook.sheets[0], first, 0), "7");
    // Back, with the same cells in front.
    let origin = v.looks()[0].origin;
    toggle(&mut b);
    assert!(!view(&mut b).is_paged());
    assert_eq!(view(&mut b).looks()[0].origin.0, origin.0);
}

#[test]
fn objects_go_where_they_are_dropped() {
    let mut b = pages(120);
    let first = cut(&mut b);
    let top = (first - 6) as f64 * 20.;
    b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [40., top, 80., 40.], &Shape::new("rect"))).unwrap();
    view(&mut b).go_to_cell(first + 4, 0);
    b.paint();
    let place = |b: &mut Bench| {
        let h = view(b).sheet().unwrap();
        h.item_box(view(b).all_items()[0]).unwrap()
    };
    let from = view(&mut b).object_box(0).unwrap();
    let from = (from[0] + 40., from[1] + 20.);
    assert!(crate::inside(view(&mut b).body(), from.0, from.1));
    let to = at(&mut b, first + 4, 1);
    let to = (to[0] + 10., to[1] + 10.);
    let there = view(&mut b).sheet_point(to.0, to.1).unwrap();
    drag(&mut b, from, to);
    let p = place(&mut b);
    assert!((p[0] + 40. - there.0).abs() < 2. && (p[1] + 20. - there.1).abs() < 2., "{p:?} {there:?}");
    // Over the cut, it is on both pages, each one with its part.
    b.app.edit(|e, v| {
        let i = v.all_items()[0].object().unwrap();
        e.remove_object(&mut v.workbook, 0, i)
    });
    b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [40., first as f64 * 20. - 30., 80., 60.], &Shape::new("rect"))).unwrap();
    b.paint();
    let v: Vec<_> = view(&mut b).object_boxes(0).collect();
    assert_eq!(v.len(), 2, "{v:?}");
    assert!(v[0].1[1] + v[0].1[3] < v[1].1[1], "{v:?}");
}

#[test]
fn the_print_settings_change_the_paper() {
    let mut b = pages(120);
    let (first, cell) = (cut(&mut b), at(&mut b, 0, 0));
    let print = |b: &mut Bench, change: &dyn Fn(&mut ::spreadsheet::Print)| {
        let v = view(b);
        change(&mut std::sync::Arc::make_mut(&mut v.workbook.sheets[0]).print);
        let names = v.names();
        v.after_edit(&names);
        b.paint();
    };
    // At half the size there are twice the rows on a page, and the cells are as large as before.
    print(&mut b, &|p| p.scale = 0.5);
    let half = cut(&mut b);
    assert!((half as i32 - 2 * first as i32).abs() <= 1, "{first} {half}");
    assert_eq!(at(&mut b, 0, 0)[2..], cell[2..]);
    print(&mut b, &|p| p.fit = Some((1, 1)));
    assert!(cut(&mut b) >= 119);
    print(&mut b, &|p| (p.fit, p.scale, p.breaks) = (None, 1., (vec![7], vec![2])));
    assert_eq!(cut(&mut b), 7);
    let (a, z) = (at(&mut b, 0, 1), at(&mut b, 0, 2));
    assert!(z[0] > a[0] + a[2] + 20.);
    // Hidden rows take no place, and what is around the area to print is there too.
    print(&mut b, &|p| p.breaks = (vec![], vec![]));
    b.app.edit(|e, v| e.show_rows(&mut v.workbook, 0, true, &[(3, 12)], false)).unwrap();
    b.paint();
    assert_eq!(cut(&mut b), first + 10);
    assert!((at(&mut b, 13, 0)[1] - at(&mut b, 2, 0)[1] - at(&mut b, 2, 0)[3]).abs() < 0.1);
}

/// Each page has what the printed one has; the last ones, also the empty cells that fit after that.
#[test]
fn the_pages_are_those_of_the_paper() {
    use ::spreadsheet::pages::{PageLook, PageSize};
    let usual = PageSize { fit: None, scale: 1., rows: None, cols: None };
    let look = PageLook::default();
    let across = PageLook { across: true, ..Default::default() };
    let sizes = [
        ("usual", usual, look.clone()),
        ("half", PageSize { scale: 0.5, ..usual }, look.clone()),
        ("large", PageSize { scale: 1.7, ..usual }, look.clone()),
        ("one wide", PageSize { fit: Some((1, 0)), ..usual }, look.clone()),
        ("two by three", PageSize { fit: Some((2, 3)), ..usual }, across.clone()),
        ("one", PageSize { fit: Some((1, 1)), ..usual }, look.clone()),
        ("titles", PageSize { rows: Some((0, 2)), cols: Some((0, 1)), ..usual }, across),
        ("titles in one wide", PageSize { fit: Some((1, 0)), rows: Some((0, 2)), ..usual }, look),
    ];
    let (rows, cols) = (141, 14);
    for more in ["", "breaks", "object"] {
        let mut b = pages(0);
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, (0..rows).flat_map(|f| (0..cols).map(move |c| (f, c, format!("{}", f + c)))).collect())).unwrap();
        for (name, size, look) in &sizes {
            b.app.edit(|e, v| e.set_pages(&mut v.workbook, 0, *size, look.clone())).unwrap();
            if more == "object" && *name == "usual" {
                b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [1100., 3300., 80., 60.], &Shape::new("rect"))).unwrap();
            }
            let v = view(&mut b);
            if more == "breaks" {
                std::sync::Arc::make_mut(&mut v.workbook.sheets[0]).print.breaks = (vec![7, 60], vec![3]);
                let names = v.names();
                v.after_edit(&names);
            }
            b.paint();
            let v = view(&mut b);
            let seen = v.page_ranges();
            let paper = crate::sheet_view::pages::SheetPages::new(v.workbook.clone(), true, &[0], "x", &Default::default(), None).ranges();
            assert_eq!(seen.len(), paper.len(), "{more} {name}");
            let end = paper.iter().fold((0, 0), |k, r| (r.f1.max(k.0), r.c1.max(k.1)));
            for (s, p) in seen.iter().zip(&paper) {
                assert_eq!((s.f0, s.c0), (p.f0, p.c0), "{more} {name}");
                assert!(if p.f1 == end.0 { s.f1 >= p.f1 } else { s.f1 == p.f1 }, "{more} {name}: {s:?} {p:?}");
                assert!(if p.c1 == end.1 { s.c1 >= p.c1 } else { s.c1 == p.c1 }, "{more} {name}: {s:?} {p:?}");
            }
            // Something is left over at least one way, but for a break right there.
            let last = seen.last().unwrap();
            assert!((last.f1, last.c1) != end, "{more} {name}");
        }
    }
}

#[test]
fn writing_after_the_end_moves_nothing() {
    let mut b = pages(0);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, (0..141).flat_map(|f| (0..6).map(move |c| (f, c, format!("{}", f + c)))).collect())).unwrap();
    b.paint();
    let total = view(&mut b).page_numbers()[1];
    let (last, wide) = { let r = *view(&mut b).page_ranges().last().unwrap(); (r.f1, r.c1) };
    assert!(last > 141 && wide > 6, "{last} {wide}");
    let write = |b: &mut Bench, f: u32, c: u32| {
        view(b).go_to_cell(f + 6, c);
        b.paint();
        view(b).go_to_cell(f, c);
        b.paint();
        let before = (at(b, f, c), at(b, f - 1, 0), view(b).looks()[0].origin);
        b.app.key(Key::Char('5'), Mods::default(), Some("5"));
        b.key(Key::Enter, false);
        b.paint();
        assert_eq!(before, (at(b, f, c), at(b, f - 1, 0), view(b).looks()[0].origin), "{f} {c}");
    };
    // The rest of the page, down and across: there it stays.
    for f in 141..=last {
        write(&mut b, f, 0);
    }
    write(&mut b, 100, 6);
    write(&mut b, 100, wide);
    assert_eq!(view(&mut b).page_numbers(), [1, total]);
    // One more is a page more, and where it was.
    write(&mut b, last + 1, 0);
    assert_eq!(view(&mut b).page_numbers()[1], total + 1);
    write(&mut b, 100, wide + 1);
    assert!(view(&mut b).page_numbers()[1] > total + 1);
}

#[test]
fn from_right_to_left_and_other_sheets() {
    let mut b = pages(120);
    let first = cut(&mut b);
    b.app.edit(|e, v| e.right_to_left(&mut v.workbook, 0, true)).unwrap();
    view(&mut b).go_to_cell(first, 1);
    b.paint();
    let [x, y, w, h] = at(&mut b, first, 1);
    let x = view(&mut b).mirror_x(x + w / 2.);
    b.app.press(x, y + h / 2., Mods::default(), 1);
    b.app.release(x, y + h / 2.);
    assert_eq!(view(&mut b).moving_cell(), (first, 1));
    // Another sheet is seen as always, and this one is as it was left.
    let origin = view(&mut b).looks()[0].origin;
    b.app.make(Action::NewSheet);
    b.paint();
    assert!(!view(&mut b).is_paged());
    assert_eq!(view(&mut b).looks()[0].origin, origin);
    view(&mut b).go_to_sheet(0);
    b.paint();
    assert!(view(&mut b).is_paged());
    assert_eq!(view(&mut b).looks()[0].origin, origin);
    // What is frozen is not for pages, and it is said.
    let told = |b: &mut Bench| b.app.tabs[0].note.take().is_some();
    let frozen = |b: &mut Bench| view(b).sheet().unwrap().frozen;
    told(&mut b);
    b.app.make(Action::Freeze);
    b.paint();
    assert!(!view(&mut b).is_paged() && told(&mut b));
    let was = frozen(&mut b);
    assert_ne!(was, (0, 0));
    // By pages it is kept, and asking for it again goes back to it.
    toggle(&mut b);
    assert!(view(&mut b).is_paged() && told(&mut b));
    b.app.make(Action::Freeze);
    b.paint();
    assert!(!view(&mut b).is_paged() && told(&mut b));
    assert_eq!(frozen(&mut b), was);
    for _ in 0..2 {
        toggle(&mut b);
        told(&mut b);
        b.app.cells_op(super::calc_cells::CellsOp::FreezeFirst(true));
        b.paint();
        assert!(!view(&mut b).is_paged() && told(&mut b));
        assert_eq!(frozen(&mut b), (1, 0));
    }
    // Out of the pages it is taken away as always, and nothing is said when there is nothing to say.
    b.app.make(Action::Freeze);
    assert_eq!(frozen(&mut b), (0, 0));
    told(&mut b);
    toggle(&mut b);
    assert!(view(&mut b).is_paged() && !told(&mut b));
}

#[test]
fn the_pages_say_the_number_they_have_on_paper() {
    let mut b = pages(0);
    let footer = |b: &mut Bench, n: &str| {
        let v = view(b);
        std::sync::Arc::make_mut(&mut v.workbook.sheets[0]).print.footer = "&CPage &P of &N.".into();
        let names = v.names();
        v.after_edit(&names);
        b.paint();
        let [first, total] = view(b).page_numbers();
        let l = view(b).workbook.clone();
        let p = crate::sheet_view::pages::SheetPages::new(l, true, &[0], "x", &Default::default(), None);
        let paper = layout::PageList::len(&p);
        assert_eq!((format!("{first}/{total}").as_str(), paper), (n, total.max(1)), "{n}");
    };
    // An empty sheet begins on its first page.
    footer(&mut b, "1/1");
    // Pages with nothing between two that have something are not printed, nor counted.
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "1".into()), (300, 0, "2".into())])).unwrap();
    footer(&mut b, "1/2");
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(300, 25, "3".into())])).unwrap();
    footer(&mut b, "1/3");
    // In one with more cells, what goes on after the end is counted too.
    let mut b = pages(600);
    let count = |b: &mut Bench| {
        let l = view(b).workbook.clone();
        layout::PageList::len(&crate::sheet_view::pages::SheetPages::new(l, true, &[0], "x", &Default::default(), None))
    };
    let before = count(&mut b);
    assert_eq!(view(&mut b).page_numbers(), [1, before]);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(700, 0, "1".into())])).unwrap();
    b.paint();
    let after = count(&mut b);
    assert!(after > before);
    assert_eq!(view(&mut b).page_numbers(), [1, after]);
    // Rows put in and taken out, and undone.
    let mut seen = vec![after];
    for n in [150, -300] {
        b.app.edit(|e, v| e.insert(&mut v.workbook, 0, ::spreadsheet::edit::Axis2::Rows, 20, n)).unwrap();
        b.paint();
        seen.push(count(&mut b));
        assert_eq!(view(&mut b).page_numbers(), [1, *seen.last().unwrap()], "{n}");
    }
    assert!(seen[1] > seen[0] && seen[2] < seen[0], "{seen:?}");
    for n in [seen[1], seen[0]] {
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(view(&mut b).page_numbers(), [1, n]);
    }
}

#[test]
fn it_is_kept_in_the_file_and_in_the_views() {
    let mut b = pages(120);
    let look = view(&mut b).looks()[0];
    assert!(look.paged);
    view(&mut b).tell_place();
    let bytes = b.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
    let mut q = ooxml::Package::from_bytes(bytes).unwrap();
    let l = ::spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    assert!(l.sheets[0].page_layout && SheetView::fresh(l).is_paged());
    toggle(&mut b);
    assert!(!view(&mut b).looks()[0].paged);
    view(&mut b).put_look(0, &look);
    b.paint();
    assert!(view(&mut b).is_paged() && view(&mut b).looks()[0].origin == look.origin);
}

#[test]
fn borders_between_pages_are_dragged() {
    let mut b = pages(120);
    let first = cut(&mut b);
    view(&mut b).go_to_cell(first + 3, 0);
    b.paint();
    // The first row of the second page, by its lower edge: the pages are made again when it is let go.
    let row = at(&mut b, first, 0);
    let x = view(&mut b).body()[0] - 10.;
    let (from, to) = ((x, row[1] + row[3]), (x, row[1] + row[3] + 40.));
    assert_eq!(view(&mut b).border_at(from.0, from.1), Some((true, first)));
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, Mods::default(), 1);
    b.app.move_to(to.0, to.1);
    b.paint();
    assert_eq!(at(&mut b, first, 0), row);
    b.app.release(to.0, to.1);
    b.paint();
    assert!((at(&mut b, first, 0)[3] - row[3] - 40.).abs() <= 1.);
    assert_eq!(cut(&mut b), first);
    // One of the first page, and what no longer fits goes on to the second; undone and done again too.
    b.app.edit(|e, v| e.heights_of(&mut v.workbook, 0, &[(2, 2)], ::spreadsheet::cells::Size::Pixels(120.))).unwrap();
    b.paint();
    assert_eq!(cut(&mut b), first - 5);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(cut(&mut b), first);
    b.app.make(Action::Redo);
    b.paint();
    assert_eq!(cut(&mut b), first - 5);
    // A column.
    view(&mut b).go_to_cell(0, 0);
    b.paint();
    let col = at(&mut b, 0, 1);
    let y = view(&mut b).body()[1] - 5.;
    drag(&mut b, (col[0] + col[2], y), (col[0] + col[2] + 30., y));
    assert!((at(&mut b, 0, 1)[2] - col[2] - 30.).abs() <= 1.);
}

#[test]
fn what_crosses_a_cut_is_on_both_pages() {
    let mut b = pages(120);
    let first = cut(&mut b);
    let merged = Range { f0: first - 2, c0: 0, f1: first + 1, c1: 1 };
    b.app.edit(|e, v| e.merge_keeping(&mut v.workbook, 0, merged, ::spreadsheet::merging::Keep::First)).unwrap();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(first - 2, 0, "Junta".into())])).unwrap();
    view(&mut b).go_to_cell(first + 6, 0);
    b.paint();
    assert_eq!(cut(&mut b), first);
    // Pressed on either page, it is the same cell.
    for f in [first - 1, first + 1] {
        let p = view(&mut b).bbox(Range::single(f, 2));
        let a = view(&mut b).bbox(Range::single(f, 0));
        b.app.press(a[0] + 5., p[1] + 5., Mods::default(), 1);
        b.app.release(a[0] + 5., p[1] + 5.);
        assert_eq!(view(&mut b).selection().map(|s| s.0), Some(merged), "{f}");
    }
    // Nothing of it is over the margins: they are as white as the ones of the other column.
    b.paint();
    let up = at(&mut b, first - 1, 2);
    let y = up[1] + up[3];
    let next = at(&mut b, first, 2)[1];
    let x = at(&mut b, first, 0)[0];
    for y in [y + 4., y + 30., next - 30., next - 4.] {
        let seen: Vec<u32> = (0..100).map(|i| b.pixel((x + i as f32) as usize, y as usize) & 0xFFFFFF).collect();
        assert!(seen.iter().all(|p| *p == 0xFFFFFF), "{y}: {seen:x?}");
    }
}

#[test]
fn several_areas_and_a_filter() {
    let mut b = pages(120);
    let whole = cut(&mut b);
    b.app.edit(|e, v| e.set_print_area(&mut v.workbook, 0, Some(Range { f0: 10, c0: 0, f1: 19, c1: 1 }))).unwrap();
    b.paint();
    assert_eq!(cut(&mut b), 10);
    // Two of them.
    let v = view(&mut b);
    let names = std::sync::Arc::make_mut(&mut v.workbook.names);
    let n = names.iter_mut().find(|n| n.name.contains("Print_Area")).unwrap();
    n.formula = format!("{},{}", n.formula, n.formula.replace("$10", "$x").replace("$11", "$31").replace("$20", "$40"));
    assert_eq!(v.workbook.print_area(0).0.len(), 2);
    let names = v.names();
    v.after_edit(&names);
    b.paint();
    let starts: Vec<u32> = (1..60).filter(|f| at(&mut b, *f, 0)[1] > at(&mut b, *f - 1, 0)[1] + at(&mut b, *f - 1, 0)[3] + 5.).collect();
    assert_eq!(starts, [10, 20, 30, 40]);
    // Every cell can still be reached and written in.
    for f in [0, 15, 25, 35, 100] {
        view(&mut b).go_to_cell(f, 0);
        b.paint();
        let p = at(&mut b, f, 0);
        assert_eq!(view(&mut b).place(p[0] + 2., p[1] + 2.), Some((Some(f), Some(0))));
    }
    // Rows that a filter hides take no room.
    let mut b = pages(120);
    b.app.edit(|e, v| {
        e.filter_values(&mut v.workbook, 0, Some(Range { f0: 0, c0: 0, f1: 119, c1: 3 }))?;
        e.filter_column(&mut v.workbook, 0, 0, Some((0..120).step_by(2).map(|f| format!("{}", f * 10)).collect()))
    }).unwrap();
    b.paint();
    let first = (3..120).step_by(2).find(|f| at(&mut b, *f + 1, 0)[1] > at(&mut b, *f - 1, 0)[1] + at(&mut b, *f - 1, 0)[3] + 5.).unwrap() + 1;
    assert!(first >= 2 * whole - 4, "{first} {whole}");
}

/// `cargo test --release -p app many_rows_by_pages -- --ignored --nocapture`
#[test]
#[ignore]
fn many_rows_by_pages() {
    use std::time::Instant;
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    for from in (0..1_000_000u32).step_by(10_000) {
        let row = |i: u32| [i.to_string(), (i % 97).to_string(), format!("palabra {i}"), (i % 13).to_string()];
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, (from..from + 10_000).flat_map(|f| row(f).into_iter().enumerate().map(move |(c, t)| (f, c as u32, t))).collect())).unwrap();
    }
    b.paint();
    let timed = |b: &mut Bench, what: &str, f: &mut dyn FnMut(&mut Bench)| {
        let t = Instant::now();
        f(b);
        eprintln!("{what}: {:.2?}", t.elapsed());
    };
    for by in ["cells", "pages"] {
        for row in [10, 500_000, 999_990] {
            view(&mut b).go_to_cell(row, 1);
            b.paint();
            for _ in 0..3 {
                timed(&mut b, &format!("{by}, typing in row {row}"), &mut |b| {
                    b.app.key(Key::Char('5'), Mods::default(), Some("5"));
                    b.key(Key::Enter, false);
                    b.paint();
                });
            }
        }
        timed(&mut b, &format!("{by}, a frame"), &mut |b| b.paint());
        if by == "cells" {
            timed(&mut b, "entering", &mut toggle);
        }
    }
    // What is most done: one more at the end.
    view(&mut b).go_to_cell(1_000_000, 1);
    b.paint();
    for _ in 0..4 {
        timed(&mut b, "pages, a row more", &mut |b| {
            b.app.key(Key::Char('5'), Mods::default(), Some("5"));
            b.key(Key::Enter, false);
            b.paint();
        });
    }
    timed(&mut b, "another height", &mut |b| {
        b.app.edit(|e, v| e.heights_of(&mut v.workbook, 0, &[(5, 5)], ::spreadsheet::cells::Size::Pixels(50.)));
        b.paint();
    });
}

/// Below the size from which the pages are not looked at again after each change.
/// `cargo test --release -p app typing_in_a_smaller_one -- --ignored --nocapture`
#[test]
#[ignore]
fn typing_in_a_smaller_one() {
    // The second one has blank pages between the ones with something.
    for (step, wide) in [(1, 4), (40, 4)] {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, (0..4_900).step_by(step).flat_map(|f| (0..wide).map(move |c| (f as u32, c, format!("palabra {f} {c}")))).collect())).unwrap();
        b.paint();
        for by in ["cells", "pages"] {
            for _ in 0..4 {
                let t = std::time::Instant::now();
                b.app.key(Key::Char('5'), Mods::default(), Some("5"));
                b.key(Key::Enter, false);
                b.paint();
                eprintln!("one row in {step}, {by}: {:.2?}", t.elapsed());
            }
            if by == "cells" {
                toggle(&mut b);
            }
        }
    }
}
