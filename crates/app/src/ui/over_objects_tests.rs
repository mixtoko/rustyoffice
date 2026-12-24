//! The mouse over what is not text nor cells: moving over it, the right button and a double click.
use super::tests::Bench;
use super::*;
use ::document::edit::{NewShape, ShapeKind, Wrapper};
use ::spreadsheet::controls::{corners, Control, Kind};
use ::spreadsheet::shapes::Shape;
use ooxml::chart::{data, preset};

/// A line of text with a shape and a chart in it, like two more letters.
fn text() -> Vec<u8> {
    let mut e = ::document::edit::Editor::blank();
    let s = e.write((e.start(), e.start()), "Before ", &[]).unwrap();
    let p = s.0.p;
    let shape = NewShape { kind: ShapeKind::Rectangle, fill: Some(0x4472C4), shape_outline: None, text: "In".into(), width: 90., height: 60., x: None, y: 0. };
    let s = e.insert_shape(s, &shape).unwrap();
    let id = (0..20).find_map(|i| e.object_at(::document::edit::TextPos { p, i })).unwrap();
    let s = e.wrap(s, id, Wrapper::Inline).unwrap();
    let g = preset::sample(preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = data::book(&data::table(&g).rows).unwrap();
    let s = e.split(s).unwrap();
    let s = e.insert_chart(s, &g, book).unwrap();
    e.write(s, " after", &[]).unwrap();
    e.bytes().unwrap()
}
fn middles(b: &mut Bench) -> Vec<(f32, f32)> {
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    v.object_places().into_iter().map(|c| (c[0] + c[2] / 2., c[1] + c[3] / 2.)).collect()
}
fn entries(b: &Bench) -> Vec<Action> {
    match b.app.menu.as_ref().map(|m| &m.what) {
        Some(bar::List::Options(v)) => v.iter().filter_map(|c| c.order).collect(),
        _ => vec![],
    }
}
fn twice(b: &mut Bench, (x, y): (f32, f32)) {
    b.app.move_to(x, y);
    for n in 1..=2 {
        b.app.press(x, y, Mods::default(), n);
        b.app.release(x, y);
        b.paint();
    }
}

#[test]
fn in_the_line_of_a_text() {
    let file = text();
    for changed in [false, true] {
        let mut b = Bench::new();
        b.open("line.docx", &file);
        if changed {
            b.app.edit_word(|e, s| e.write(s, "x", &[]));
            b.paint();
        }
        let at = middles(&mut b);
        assert_eq!(at.len(), 2);
        for (k, p) in at.iter().enumerate() {
            assert_eq!(b.app.move_to(p.0, p.1).1, Cursor::Arrow, "{changed} {k}");
            b.app.right_click(p.0, p.1);
            let v = entries(&b);
            assert!(v.contains(&Action::WriterLayout(writer_layout::Am::Size)), "{changed} {k} {v:?}");
            assert_eq!(b.app.chosen_chart(), k == 1);
            b.app.menu = None;
            b.paint();
            // Its handles say what they do.
            let c = b.app.chosen_box().unwrap();
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            let c = v.to_screen(0, c);
            for ((x, y), is) in [((c[0] + c[2], c[1] + c[3] / 2.), Cursor::ColResize), ((c[0] + c[2] / 2., c[1]), Cursor::RowResize), ((c[0], c[1]), Cursor::Crosshair)] {
                assert_eq!(b.app.move_to(x, y).1, is, "{changed} {k}");
            }
        }
        for (k, p) in at.iter().enumerate() {
            let mut b = Bench::new();
            b.open("line.docx", &file);
            twice(&mut b, *p);
            // The data of the chart are asked for; the cursor goes to the text of the shape.
            let Some(View::Word(v)) = b.app.view() else { panic!() };
            let written = v.shape_written_in().is_some();
            assert_eq!((written, b.app.dialog.is_some()), (k == 0, k == 1), "{changed} {k}");
        }
    }
}

/// A sheet with two frozen rows and columns, scrolled, with a chart, a shape and a check box in
/// each of the four parts, and another chart that the scroll has left under the frozen part.
#[test]
fn over_the_four_parts_of_a_frozen_sheet() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    // Columns of 64 and rows of 20: what is frozen takes 320 by 200, and the scroll another 640 by 400.
    let places = [(20., 20.), (1000., 20.), (20., 640.), (1000., 640.)];
    b.app.edit(|e, v| {
        let l = &mut v.workbook;
        e.write(l, 0, vec![(0, 0, "1".into()), (1, 0, "2".into()), (300, 60, "3".into())])?;
        for (x, y) in places {
            let k = e.insert_chart(l, 0, ::spreadsheet::Range { f0: 0, c0: 0, f1: 1, c1: 0 }, 0)?;
            e.place_items(l, 0, &[(::spreadsheet::objects_many::Item::Object(k), [x, y, 80., 60.])])?;
            e.insert_shape(l, 0, [x + 90., y, 80., 60.], &Shape { text: "S".into(), ..Shape::new("rect") })?;
            let at = corners(&l.sheets[0], [x + 180., y, 60., 22.]);
            e.insert_control(l, 0, Control { kind: Kind::Check, text: "C".into(), anchor: at, ..Default::default() })?;
        }
        // Under the first ones when the sheet has moved.
        e.insert_shape(l, 0, [860., 540., 120., 90.], &Shape::new("ellipse"))?;
        e.freeze(l, 0, 10, 5)
    });
    b.paint();
    b.app.scroll_to(false, 640.);
    b.app.scroll_to(true, 400.);
    b.paint();
    let boxed = |b: &mut Bench, k: usize| b.app.sheet_view().unwrap().object_box(k).unwrap_or_else(|| panic!("{k} is not seen"));
    for zone in 0..4 {
        for shape in [false, true] {
            let k = 2 * zone + shape as usize;
            let c = boxed(&mut b, k);
            let p = (c[0] + c[2] / 2., c[1] + c[3] / 2.);
            assert_eq!(b.app.move_to(p.0, p.1).1, Cursor::Arrow, "{zone} {shape}");
            assert_eq!(b.app.sheet_view().unwrap().object_at(p.0, p.1), Some(k), "{zone} {shape}");
            b.app.right_click(p.0, p.1);
            assert!(b.app.menu.is_some() && b.app.picks() == [::spreadsheet::objects_many::Item::Object(k)], "{zone} {shape} {:?}", b.app.picks());
            b.app.menu = None;
            b.paint();
            assert_eq!(b.app.move_to(c[0] + c[2], c[1] + c[3] / 2.).1, Cursor::ColResize, "{zone} {shape}");
            twice(&mut b, p);
            // A chart opens its dialog; a shape, its text.
            assert_eq!((b.app.dialog.is_some(), b.app.writes_in_shape()), (!shape, shape), "{zone} {shape}");
            b.app.dialog = None;
            if shape {
                b.app.key(Key::Esc, Mods::default(), None);
            }
            b.paint();
            // And it goes where it is taken.
            let was = b.app.sheet_view().unwrap().sheet().unwrap().item_box(::spreadsheet::objects_many::Item::Object(k)).unwrap();
            b.app.move_to(p.0, p.1);
            b.app.press(p.0, p.1, Mods::default(), 1);
            b.app.move_to(p.0 + 10., p.1 + 10.);
            b.app.release(p.0 + 10., p.1 + 10.);
            b.paint();
            let now = b.app.sheet_view().unwrap().sheet().unwrap().item_box(::spreadsheet::objects_many::Item::Object(k)).unwrap();
            assert!((now[0] - was[0] - 10.).abs() < 1. && (now[1] - was[1] - 10.).abs() < 1., "{zone} {shape} {was:?} {now:?}");
            b.app.make(Action::Undo);
            b.paint();
        }
        // The check box is used where it is seen.
        let v = b.app.sheet_view().unwrap();
        let c = v.control_spots().into_iter().find(|s| s.1 == zone).unwrap().0;
        assert_eq!(v.control_at(c[0] + 5., c[1] + 5.), Some(zone));
    }
    // What is hidden under the frozen part does not answer there.
    let c = boxed(&mut b, 8);
    let v = b.app.sheet_view().unwrap();
    let body = v.body();
    let frozen = (body[0] + 320., body[1] + 200.);
    assert!(c[0] < frozen.0 && c[1] < frozen.1 && c[0] + c[2] > frozen.0 && c[1] + c[3] > frozen.1, "{c:?} {frozen:?}");
    let (hidden, seen) = ((frozen.0 - 20., frozen.1 - 10.), (frozen.0 + 10., frozen.1 + 10.));
    assert_eq!((v.object_at(hidden.0, hidden.1), v.object_at(seen.0, seen.1)), (None, Some(8)));
    assert_eq!(b.app.move_to(hidden.0, hidden.1).1, Cursor::Cell);
    b.click(hidden.0, hidden.1);
    assert!(b.app.picks().is_empty());
    let cell = b.app.active().unwrap().2;
    assert!(cell.0 < 10 && cell.1 < 5, "{cell:?}");
}
