//! Writing in the shapes of a sheet, in their place.
use super::tests::Bench;
use super::*;
use ::spreadsheet::objects_many::Item;
use ::spreadsheet::shapes::Shape;

fn sheet(texts: &[&str]) -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    b.paint();
    b.app.edit(|e, v| {
        for (k, t) in texts.iter().enumerate() {
            e.insert_shape(&mut v.workbook, 0, [80. + 170. * k as f64, 60., 150., 80.], &Shape { text: t.to_string(), ..Shape::new("rect") })?;
        }
        Ok(())
    });
    b.paint();
    b
}
fn view(b: &mut Bench) -> &mut crate::sheet_view::SheetView {
    b.app.sheet_view().unwrap()
}
fn middle(b: &mut Bench, k: usize) -> (f32, f32) {
    let c = view(b).object_box(k).unwrap();
    (c[0] + c[2] / 2., c[1] + c[3] / 2.)
}
fn click(b: &mut Bench, at: (f32, f32), times: u32) {
    for n in 1..=times {
        b.app.move_to(at.0, at.1);
        b.app.press(at.0, at.1, Mods::default(), n);
        b.app.release(at.0, at.1);
        b.paint();
    }
}
fn types(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
fn key(b: &mut Bench, k: Key, ctrl: bool, shift: bool) {
    b.app.key(k, Mods { ctrl, shift, ..Default::default() }, None);
}
fn text(b: &mut Bench, k: usize) -> String {
    view(b).sheet().unwrap().objects[k].content.with_text().unwrap().text.clone()
}
fn bytes(b: &mut Bench) -> Vec<u8> {
    let v = b.app.tabs[0].bytes().unwrap();
    testdir::package::check("writing in shapes", &v);
    v
}
fn drawing(b: &mut Bench) -> String {
    String::from_utf8(ooxml::Package::from_bytes(bytes(b)).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap()
}
fn writes(b: &Bench) -> bool {
    b.app.writes_in_shape()
}

#[test]
fn a_double_click_puts_the_cursor_and_esc_goes_back() {
    let mut b = sheet(&["hipopotamo", "Two"]);
    let (saved, at) = (drawing(&mut b), middle(&mut b, 0));
    let version = b.app.tabs[0].editor.as_ref().unwrap().version();
    click(&mut b, at, 2);
    assert!(writes(&b) && b.app.dialog.is_none());
    assert_eq!(b.app.move_to(at.0, at.1).1, Cursor::Text);
    let w = view(&mut b).writing.as_ref().unwrap();
    assert!(w.cur == w.anchor && w.cur.i > 2 && w.cur.i < 8, "{:?}", w.cur);
    // Leaving it as it was is not a change.
    key(&mut b, Key::Esc, false, false);
    assert!(!writes(&b));
    assert_eq!((b.app.tabs[0].editor.as_ref().unwrap().version(), b.app.picks()), (version, vec![Item::Object(0)]));
    assert!(drawing(&mut b) == saved);
    key(&mut b, Key::Esc, false, false);
    assert!(b.app.picks().is_empty());
    // Written, and out with a click in the cells: one step for all of it.
    click(&mut b, at, 2);
    types(&mut b, "XñY");
    key(&mut b, Key::Enter, false, false);
    types(&mut b, "z");
    b.paint();
    assert_eq!(text(&mut b, 0), "hipopotamo");
    click(&mut b, (at.0, at.1 + 150.), 1);
    assert!(!writes(&b) && b.app.picks().is_empty());
    let t = text(&mut b, 0);
    assert!(t.contains("XñY\nz") && t.replace("XñY\nz", "") == "hipopotamo", "{t}");
    assert_eq!(text(&mut b, 1), "Two");
    b.app.make(Action::Undo);
    assert_eq!(text(&mut b, 0), "hipopotamo");
    assert!(drawing(&mut b) == saved);
}
#[test]
fn the_keys_open_it_and_go_around() {
    let mut b = sheet(&["One two", ""]);
    let pick = |b: &mut Bench, k| {
        view(b).pick(vec![Item::Object(k)]);
        b.paint();
    };
    for k in [Key::Enter, Key::F2] {
        pick(&mut b, 0);
        key(&mut b, k, false, false);
        assert!(writes(&b), "{k:?}");
        key(&mut b, Key::Esc, false, false);
    }
    // Typing goes to its end, and to one without text too; the cell behind is as it was.
    pick(&mut b, 0);
    types(&mut b, "s three");
    // With no picture painted between the keys.
    key(&mut b, Key::Left, true, true);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().chosen_text(), "three");
    types(&mut b, "4");
    key(&mut b, Key::Home, false, false);
    key(&mut b, Key::Right, true, false);
    key(&mut b, Key::Backspace, false, false);
    types(&mut b, "-");
    key(&mut b, Key::End, true, false);
    types(&mut b, "!");
    key(&mut b, Key::Home, true, true);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().chosen_text(), "One-twos 4!");
    key(&mut b, Key::Esc, false, false);
    assert_eq!(text(&mut b, 0), "One-twos 4!");
    pick(&mut b, 1);
    types(&mut b, "new");
    assert!(b.app.confirm_cell(0, 0));
    assert_eq!(text(&mut b, 1), "new");
    assert_eq!(view(&mut b).sheet().unwrap().used, (0, 0));
    bytes(&mut b);
}
#[test]
fn undoing_copying_and_formats_are_of_the_text() {
    let mut b = sheet(&["One two"]);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    key(&mut b, Key::End, true, false);
    types(&mut b, " x");
    key(&mut b, Key::Enter, false, false);
    let now = |b: &mut Bench| {
        let w = view(b).writing.as_ref().unwrap();
        (0..2).map(|p| w.says(p)).collect::<Vec<_>>().join("|")
    };
    assert_eq!(now(&mut b), "One two x|");
    key(&mut b, Key::Char('z'), true, false);
    assert_eq!(now(&mut b), "One two x|");
    key(&mut b, Key::Char('z'), true, false);
    assert_eq!(now(&mut b), "One two|");
    key(&mut b, Key::Char('y'), true, false);
    assert_eq!(now(&mut b), "One two x|");
    key(&mut b, Key::Char('z'), true, false);
    // Only the word that is chosen is bold.
    key(&mut b, Key::Home, true, false);
    key(&mut b, Key::Right, true, true);
    key(&mut b, Key::Left, false, true);
    b.app.make(Action::Bold);
    assert!(b.app.appearance().unwrap().bold);
    assert_eq!(b.app.make(Action::Copy), Some(WindowCommand::Copy("One".into())));
    key(&mut b, Key::End, true, false);
    assert!(!b.app.appearance().unwrap().bold);
    // Pasted with its look; and what waits for the next letter.
    b.app.paste("One");
    b.app.make(Action::Italic);
    types(&mut b, "i");
    b.app.make(Action::HAlign(2));
    b.paint();
    assert_eq!(b.app.appearance().unwrap().align, 2);
    key(&mut b, Key::Char('a'), true, false);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().chosen_text(), "One twoOnei");
    assert_eq!(b.app.make(Action::Cut), Some(WindowCommand::Copy("One twoOnei".into())));
    b.app.make(Action::Undo);
    key(&mut b, Key::Esc, false, false);
    let x = drawing(&mut b);
    assert_eq!(text(&mut b, 0), "One twoOnei");
    assert!(x.matches(" b=\"1\"").count() >= 2 && x.matches(" i=\"1\"").count() == 1 && x.contains("algn=\"r\""), "{x}");
    // From other programs, in lines.
    click(&mut b, at, 2);
    key(&mut b, Key::Char('a'), true, false);
    b.app.paste("a\r\nb");
    key(&mut b, Key::Esc, false, false);
    assert_eq!(text(&mut b, 0), "a\nb");
}
#[test]
fn the_mouse_chooses_and_the_edge_is_for_the_shape() {
    let mut b = sheet(&["wide words here"]);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    click(&mut b, at, 1);
    assert!(writes(&b));
    click(&mut b, at, 2);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().chosen_text(), "words");
    click(&mut b, at, 3);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().chosen_text(), "wide words here");
    let c = view(&mut b).object_box(0).unwrap();
    b.app.press(c[0] + 8., at.1, Mods::default(), 1);
    b.app.move_to(c[0] + c[2] - 8., at.1);
    b.paint();
    b.app.release(c[0] + c[2] - 8., at.1);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().chosen_text(), "wide words here");
    assert!(b.app.has_text_selection() && b.app.primary_text().as_deref() == Some("wide words here"));
    b.app.right_click(at.0, at.1);
    assert!(b.app.menu.is_some() && writes(&b));
    b.app.menu = None;
    b.paint();
    types(&mut b, "n");
    // From its edge the shape is dragged, with what was written.
    b.app.press(c[0] + c[2] / 3., c[1] + 1., Mods::default(), 1);
    assert!(!writes(&b));
    b.app.move_to(c[0] + c[2] / 3. + 40., c[1] + 1.);
    b.app.release(c[0] + c[2] / 3. + 40., c[1] + 1.);
    b.paint();
    assert_eq!(text(&mut b, 0), "n");
    assert!(view(&mut b).object_box(0).unwrap()[0] > c[0] + 30.);
}
#[test]
fn in_a_group_turned_and_from_right_to_left() {
    let mut b = sheet(&["left", "right"]);
    b.app.edit(|e, v| {
        e.turn_shape(&mut v.workbook, 0, 1, 90.)?;
        e.group_items(&mut v.workbook, 0, &[0, 1])
    });
    b.paint();
    let c = view(&mut b).object_box(0).unwrap();
    for rtl in [false, true] {
        if rtl {
            std::sync::Arc::make_mut(&mut view(&mut b).workbook.sheets[0]).rtl = true;
            b.paint();
        }
        for (part, name) in [(0.234, "left"), (0.766, "right")] {
            let c = view(&mut b).object_box(0).unwrap();
            let x = c[0] + c[2] * part;
            // The group is seen as it is, on the other side.
            let x = if rtl { let v = view(&mut b); v.mirror_x(c[0] + c[2]) + c[2] * part } else { x };
            click(&mut b, (x, c[1] + c[3] / 2.), 2);
            assert!(writes(&b), "{rtl} {name}");
            let w = view(&mut b).writing.as_ref().unwrap();
            let s = w.says(0);
            assert!(s.starts_with(name), "{rtl} {name} {s}");
            assert!(w.cur.i > 0 && w.cur.i < s.len(), "{rtl} {name} {:?}", w.cur);
            let k = view(&mut b).writing_caret().unwrap();
            assert!((k[0] - x).abs() < 40. && (k[1] + k[3] / 2. - c[1] - c[3] / 2.).abs() < 40., "{rtl} {name} {k:?} {x}");
            key(&mut b, Key::End, true, false);
            types(&mut b, "+");
            key(&mut b, Key::Esc, false, false);
        }
    }
    assert_eq!(c[1], view(&mut b).object_box(0).unwrap()[1]);
    let x = drawing(&mut b);
    assert!(x.contains(">left++<") && x.contains(">right++<"), "{x}");
}
/// In a group that is turned, each shape is written in where it is seen.
#[test]
fn in_a_turned_group() {
    for (turn, rtl) in [(90., false), (30., false), (30., true)] {
        let mut b = sheet(&["left", "right"]);
        b.app.edit(|e, v| {
            let k = e.group_items(&mut v.workbook, 0, &[0, 1])?;
            e.turn_shape(&mut v.workbook, 0, k, turn)?;
            e.place_items(&mut v.workbook, 0, &[(Item::Object(k), [120., 200., 320., 80.])])
        });
        std::sync::Arc::make_mut(&mut view(&mut b).workbook.sheets[0]).rtl = rtl;
        b.paint();
        for (k, name) in ["left", "right"].into_iter().enumerate() {
            let v = view(&mut b);
            let c = v.object_box(0).unwrap();
            let spreadsheet::Content::Group(g) = &v.sheet().unwrap().objects[0].content else { panic!() };
            let m = g.placed(c).nth(k).unwrap().0;
            let (x, y) = (m[0] + m[2] / 2., m[1] + m[3] / 2.);
            // The group is seen as it is, on the other side.
            let x = if rtl { v.mirror_x(c[0] + c[2]) + x - c[0] } else { x };
            click(&mut b, (x, y), 2);
            assert!(writes(&b), "{turn} {rtl} {name}");
            let w = view(&mut b).writing.as_ref().unwrap();
            let s = w.says(0);
            assert!(s.starts_with(name) && w.cur.i > 0 && w.cur.i < s.len(), "{turn} {rtl} {name} {s} {:?}", w.cur);
            let k = view(&mut b).writing_caret().unwrap();
            assert!((k[0] - x).abs() < 40. && (k[1] + k[3] / 2. - y).abs() < 40., "{turn} {rtl} {name} {k:?} {x},{y}");
            key(&mut b, Key::End, true, false);
            types(&mut b, "+");
            key(&mut b, Key::Esc, false, false);
        }
        let x = drawing(&mut b);
        assert!(x.contains(">left+<") && x.contains(">right+<"), "{x}");
    }
}
#[test]
fn what_cannot_be_written_in() {
    let mut b = sheet(&["a"]);
    b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [10., 200., 90., 0.], &Shape::new("line")));
    b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 0, [200., 200., 90., 50.], &Shape { text: "bent".into(), warp: Some(::spreadsheet::shapes::Warp::new("textWave1")), ..Shape::new("rect") }));
    b.paint();
    for k in [1, 2] {
        let at = middle(&mut b, k);
        click(&mut b, at, 2);
        assert!(!writes(&b) && b.app.dialog.is_some(), "{k}");
        key(&mut b, Key::Esc, false, false);
    }
    // One step behind another, that changes the sheet: what is written goes before.
    view(&mut b).pick(vec![Item::Object(0)]);
    types(&mut b, "b");
    b.app.make(Action::NewSheet);
    assert!(!writes(&b));
    view(&mut b).go_to_sheet(0);
    assert_eq!(text(&mut b, 0), "ab");
}
#[test]
fn it_is_not_lost() {
    let mut b = sheet(&["a"]);
    view(&mut b).pick(vec![Item::Object(0)]);
    types(&mut b, "b");
    assert!(b.app.unsaved());
    // The copy that is made meanwhile has it, and the workbook does not yet.
    let copy = b.app.tabs[0].later(later::For::Copy).unwrap()().unwrap().0;
    let x = String::from_utf8(ooxml::Package::from_bytes(copy).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    assert!(x.contains(">ab<"), "{x}");
    assert!(writes(&b) && text(&mut b, 0) == "a");
    // Both formats take it.
    assert!(b.app.confirm_cell(0, 0));
    let ods = odf::sheets::from_xlsx(&bytes(&mut b)).unwrap().bytes;
    let back = odf::sheets::to_xlsx(&ods).unwrap().bytes;
    let mut p = ooxml::Package::from_bytes(back).unwrap();
    let l = ::spreadsheet::Workbook::from_package(&mut p, &mut |_| {}).unwrap();
    assert_eq!(l.sheets[0].objects[0].content.with_text().unwrap().text, "ab");
}
/// What F8 and the shortcuts of the cells do is not for the text of a shape.
#[test]
fn the_orders_of_the_cells_leave_it() {
    let mut b = sheet(&["One two"]);
    let at = middle(&mut b, 0);
    key(&mut b, Key::F8, false, false);
    click(&mut b, at, 2);
    click(&mut b, at, 1);
    key(&mut b, Key::End, false, false);
    key(&mut b, Key::Left, false, false);
    let w = view(&mut b).writing.as_ref().unwrap();
    assert!(w.cur == w.anchor && w.cur.i == 6, "{:?}", w.cur);
    types(&mut b, "X");
    key(&mut b, Key::Char('/'), true, false);
    assert!(!writes(&b));
    assert_eq!(text(&mut b, 0), "One twXo");
}
/// A key lays out one text, not a thousand.
#[test]
fn as_fast_with_a_thousand_shapes() {
    let time = |n: usize| {
        let mut b = sheet(&[]);
        b.app.edit(|e, v| {
            for k in 0..n {
                e.insert_shape(&mut v.workbook, 0, [80. + 7. * (k % 40) as f64, 60. + 3000. * (k / 40) as f64, 150., 80.], &Shape { text: "Text".into(), ..Shape::new("rect") })?;
            }
            Ok(())
        });
        b.paint();
        view(&mut b).pick(vec![Item::Object(0)]);
        types(&mut b, "a");
        let t = testdir::CpuTimer::start();
        types(&mut b, &"word ".repeat(40));
        t.elapsed().as_secs_f64()
    };
    let (one, many) = (time(1), time(1000));
    assert!(many < one * 3. + 0.02, "{one} {many}");
}
