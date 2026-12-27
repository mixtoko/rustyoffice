//! Writing in the shapes of a sheet, in their place.
use super::tests::Bench;
use super::*;
use ::spreadsheet::objects_many::Item;
use ::spreadsheet::shapes::Shape;

pub(super) fn sheet(texts: &[&str]) -> Bench {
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
pub(super) fn view(b: &mut Bench) -> &mut crate::sheet_view::SheetView {
    b.app.sheet_view().unwrap()
}
pub(super) fn middle(b: &mut Bench, k: usize) -> (f32, f32) {
    let c = view(b).object_box(k).unwrap();
    (c[0] + c[2] / 2., c[1] + c[3] / 2.)
}
pub(super) fn click(b: &mut Bench, at: (f32, f32), times: u32) {
    for n in 1..=times {
        b.app.move_to(at.0, at.1);
        b.app.press(at.0, at.1, Mods::default(), n);
        b.app.release(at.0, at.1);
        b.paint();
    }
}
pub(super) fn types(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
pub(super) fn key(b: &mut Bench, k: Key, ctrl: bool, shift: bool) {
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
pub(super) fn drawing(b: &mut Bench) -> String {
    String::from_utf8(ooxml::Package::from_bytes(bytes(b)).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap()
}
pub(super) fn writes(b: &Bench) -> bool {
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
    let copy = b.app.tabs[0].later(None).unwrap()().unwrap().0;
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

// ---------- Finding ----------

fn looks_for(b: &mut Bench, s: &str) {
    b.key(Key::Char('f'), true);
    types(b, s);
    b.paint();
}
#[test]
fn finds_in_the_shapes_and_in_the_cells() {
    let mut b = sheet(&["a cat, a Cat", "cat"]);
    b.app.start_cell(Some("cat"));
    b.key(Key::Enter, false);
    b.app.make(Action::NewSheet);
    b.app.edit(|e, v| e.insert_shape(&mut v.workbook, 1, [10., 60., 150., 80.], &Shape { text: "far cat".into(), ..Shape::new("rect") }));
    view(&mut b).go_to_sheet(0);
    b.paint();
    let version = b.app.tabs[0].editor.as_ref().unwrap().version();
    looks_for(&mut b, "cat");
    assert_eq!(b.app.match_count().0, 4);
    // It is already at the first one.
    b.key(Key::Enter, false);
    b.paint();
    // Round all of them, and what is written goes on being looked for.
    let mut seen = vec![];
    for _ in 0..4 {
        let v = view(&mut b);
        seen.push(v.writing.as_ref().map(|w| (w.object, w.cur.i, w.chosen_text())));
        b.key(Key::Enter, false);
        b.paint();
    }
    seen.sort();
    assert_eq!(seen, [None, Some((0, 5, "cat".into())), Some((0, 12, "Cat".into())), Some((1, 3, "cat".into()))]);
    types(&mut b, "s");
    assert_eq!((b.app.query.as_ref().unwrap().text.as_str(), b.app.match_count().0), ("cats", 0));
    b.key(Key::Backspace, false);
    // In all of the sheets.
    b.app.make(Action::Herr(tools::Hr::Choice(3)));
    assert_eq!(b.app.match_count().0, 5);
    b.app.make(Action::Next(-1));
    b.app.make(Action::Herr(tools::Hr::FindAll));
    b.paint();
    assert_eq!(b.app.tabs[0].editor.as_ref().unwrap().version(), version);
}
#[test]
fn replaces_in_the_shapes_and_in_the_cells() {
    let mut b = sheet(&["a cat, a cat", "one", "cat"]);
    b.app.edit(|e, v| e.group_items(&mut v.workbook, 0, &[1, 2]));
    b.app.start_cell(Some("cat"));
    b.key(Key::Enter, false);
    let saved = drawing(&mut b);
    looks_for(&mut b, "cat");
    b.app.make(Action::ReplaceField);
    types(&mut b, "dog");
    // One by one: the cell and what is in the shapes.
    for left in [3, 2, 1, 0] {
        b.app.make(Action::Replace(false));
        b.paint();
        assert_eq!(b.app.match_count().0, left);
    }
    b.app.make(Action::CloseSearch);
    assert!(b.app.leave_shape_text());
    let x = drawing(&mut b);
    assert!(!x.contains("cat") && x.contains("a dog, a dog"), "{x}");
    for _ in 0..4 {
        b.app.make(Action::Undo);
    }
    assert!(drawing(&mut b) == saved);
    // All at once, that is one step.
    looks_for(&mut b, "cat");
    b.app.make(Action::ReplaceField);
    types(&mut b, "dog");
    b.app.make(Action::Replace(true));
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("4 cambios"));
    b.app.make(Action::CloseSearch);
    assert_eq!(drawing(&mut b).matches("dog").count(), 3);
    let h = view(&mut b).sheet().unwrap();
    assert_eq!(view(&mut b).workbook.edit_text(&h, 0, 0), "dog");
    b.app.make(Action::Undo);
    assert!(drawing(&mut b) == saved);
}
#[test]
fn finds_by_the_look_of_the_letters() {
    let mut b = sheet(&["a cat, a cat"]);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    key(&mut b, Key::End, true, false);
    key(&mut b, Key::Left, true, true);
    b.app.make(Action::Bold);
    key(&mut b, Key::Esc, false, false);
    b.app.shared.format = search::Format { bold: Some(true), ..Default::default() };
    looks_for(&mut b, "cat");
    assert_eq!(b.app.match_count().0, 1);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().cur.i, 12);
    // Without text, all that is like that.
    for _ in 0..3 {
        b.key(Key::Backspace, false);
    }
    assert_eq!(b.app.match_count().0, 1);
}

// ---------- Paragraphs ----------

use super::impress::{objects::obj, OpO};
use ooxml::text_edit::BodyPos;

#[test]
fn lists_levels_and_lines_of_the_paragraphs() {
    let mut b = sheet(&["one\ntwo\nthree", "plain"]);
    let saved = drawing(&mut b);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    let lists = |b: &mut Bench| {
        view(b).writing.as_mut().unwrap().all();
        view(b).writing.as_ref().unwrap().lists()
    };
    assert_eq!(b.app.appearance().unwrap().list, 0);
    view(&mut b).writing.as_mut().unwrap().all();
    b.paint();
    b.action(Action::ListText(false));
    assert_eq!((lists(&mut b), b.app.appearance().unwrap().list), (vec![(0, 1); 3], 1));
    assert_eq!(b.app.appearance().unwrap().can, (true, false));
    // Tab and Shift+Tab are its levels.
    key(&mut b, Key::End, true, false);
    key(&mut b, Key::Tab, false, false);
    assert_eq!(lists(&mut b), [(0, 1), (0, 1), (1, 1)]);
    key(&mut b, Key::Tab, false, true);
    assert_eq!(lists(&mut b), [(0, 1), (0, 1), (0, 1)]);
    b.paint();
    b.action(Action::ListText(true));
    b.action(Action::HAlign(3));
    b.app.make(Action::LineRule(2));
    let p = view(&mut b).writing.as_ref().unwrap().paragraph().cloned().unwrap();
    assert_eq!((p.bullet, p.align, p.line), (2, 3, presentation::Spacing::Lines(1.5)));
    // The same again takes the list away.
    b.app.make(Action::ListText(true));
    assert_eq!(lists(&mut b), [(0, 0); 3]);
    // Where a paragraph starts, Tab is a level that is seen; further on, a tab.
    key(&mut b, Key::Home, true, false);
    let left = |b: &mut Bench| view(b).writing.as_ref().unwrap().paragraph().unwrap().left;
    let was = left(&mut b);
    key(&mut b, Key::Tab, false, false);
    assert!(left(&mut b) > was + 30.);
    key(&mut b, Key::Tab, false, true);
    assert_eq!(left(&mut b), was);
    key(&mut b, Key::End, false, false);
    key(&mut b, Key::Tab, false, false);
    assert_eq!(view(&mut b).writing.as_ref().unwrap().says(0), "one\t");
    // All of it is a step, and nothing is left behind.
    assert!(b.app.leave_shape_text());
    testdir::package::check("lists in a shape", &b.app.tabs[0].bytes().unwrap());
    b.app.make(Action::Undo);
    assert!(drawing(&mut b) == saved);
}
#[test]
fn the_dialog_and_the_menu_of_lists() {
    let mut b = sheet(&["one\ntwo", "three", ""]);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    view(&mut b).writing.as_mut().unwrap().all();
    b.app.make(obj(OpO::Sign(1)));
    let sign = |b: &mut Bench| view(b).writing.as_ref().unwrap().paragraph().unwrap().sign.clone();
    assert_eq!(sign(&mut b), presentation::edit::SIGNS[1].to_string());
    // The menu marks the one it has.
    b.paint();
    b.action(obj(OpO::ListMenu));
    let Some(bar::Menu { what: bar::List::Options(v), .. }) = &b.app.menu else { panic!("no menu") };
    assert!(v.iter().any(|c| c.text == format!("✓ {}", presentation::edit::SIGNS[1])));
    b.app.menu = None;
    // Accepting the dialog as it was changes nothing.
    let was = view(&mut b).writing.as_ref().unwrap().said();
    b.app.make(obj(OpO::Paragraph));
    b.paint();
    b.app.dialog_action(dialog::Act::Accept);
    assert!(b.app.dialog.is_none() && view(&mut b).writing.as_ref().unwrap().said() == was);
    b.app.make(obj(OpO::Paragraph));
    b.app.dialog_action(dialog::Act::Choose(19, 2));
    b.app.dialog_action(dialog::Act::Choose(10, 3));
    b.app.dialog_action(dialog::Act::Accept);
    let p = view(&mut b).writing.as_ref().unwrap().paragraph().cloned().unwrap();
    assert_eq!((p.align, p.line), (2, presentation::Spacing::Lines(2.)));
    // It is one step of what is being written.
    key(&mut b, Key::Char('z'), true, false);
    assert!(view(&mut b).writing.as_ref().unwrap().said() == was);
    assert!(b.app.leave_shape_text());
    // With whole shapes chosen, all of their text; the bar says how it is.
    view(&mut b).pick(vec![Item::Object(0), Item::Object(1), Item::Object(2)]);
    b.paint();
    let before = drawing(&mut b);
    b.app.make(Action::ListText(true));
    assert_eq!((drawing(&mut b).matches("buAutoNum").count(), b.app.appearance().unwrap().list), (4, 2));
    b.app.make(obj(OpO::Paragraph));
    b.app.dialog_action(dialog::Act::Choose(10, 3));
    b.app.dialog_action(dialog::Act::Accept);
    let x = drawing(&mut b);
    assert_eq!((x.matches("spcPct val=\"200000\"").count(), x.matches("buAutoNum").count()), (4, 4));
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert!(drawing(&mut b) == before);
    // A cell has none of this.
    view(&mut b).pick(vec![]);
    b.app.make(obj(OpO::Paragraph));
    assert!(b.app.dialog.is_none());
}

// ---------- From the keyboard of another language and from other programs ----------

#[test]
fn composed_letters_and_dead_keys() {
    let mut b = sheet(&["a", ""]);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    key(&mut b, Key::End, true, false);
    b.paint();
    // The candidates go by the cursor of the text, and nothing goes in until it is accepted.
    let (c, k) = (b.app.caret_area(), view(&mut b).writing_caret().unwrap());
    assert!((c[0] - k[0]).abs() < 1. && (c[1] - k[1]).abs() < 1.);
    b.app.compose("\u{65e5}".into(), Some((0, 3)));
    b.paint();
    assert!(!view(&mut b).writing.as_ref().unwrap().changed());
    b.app.compose(String::new(), None);
    let send = |b: &mut Bench, c: char, t: Option<&str>| b.app.key(Key::Char(c), Mods::default(), t);
    send(&mut b, '\u{65e5}', Some("\u{65e5}"));
    // The accent alone says nothing; the letter comes with it.
    send(&mut b, '\u{b4}', None);
    send(&mut b, 'e', Some("é"));
    send(&mut b, 'n', Some("n\u{303}"));
    assert_eq!(view(&mut b).writing.as_ref().unwrap().says(0), "a\u{65e5}én\u{303}");
    key(&mut b, Key::Backspace, false, false);
    // Back takes the last mark, as in a slide.
    assert_eq!(view(&mut b).writing.as_ref().unwrap().says(0), "a\u{65e5}én");
    // With the shape only chosen, what is accepted opens it.
    assert!(b.app.leave_shape_text());
    view(&mut b).pick(vec![Item::Object(1)]);
    send(&mut b, '\u{672c}', Some("\u{672c}"));
    assert_eq!(view(&mut b).writing.as_ref().unwrap().says(0), "\u{672c}");
}
#[test]
fn pasted_from_another_program() {
    use crate::clip::{Memory, Offer, Ready, HTML};
    let mut b = sheet(&["ab"]);
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    key(&mut b, Key::Home, true, false);
    key(&mut b, Key::Right, false, false);
    let was = view(&mut b).writing.as_ref().unwrap().said();
    let page = |text: &str, html: &str| Memory(Some(Offer::new(text.into(), Some(Arc::new(Ready(HTML, Arc::new(html.as_bytes().to_vec())))))));
    let html = "<p>one <b>two</b></p><p><i>th</i>ree</p>";
    b.app.paste_from(&mut page("one two\r\nthree", html));
    let x = view(&mut b).writing.as_ref().unwrap().said();
    assert_eq!([0, 1].map(|p| view(&mut b).writing.as_ref().unwrap().says(p)), ["aone two", "threeb"]);
    assert_eq!((x.matches("<a:rPr sz=\"1100\" b=\"1\"").count(), x.matches("<a:rPr sz=\"1100\" i=\"1\"").count()), (1, 1), "{x}");
    // One step, and the cursor behind.
    assert_eq!(view(&mut b).writing.as_ref().unwrap().cur, BodyPos { p: 1, i: 5 });
    key(&mut b, Key::Char('z'), true, false);
    assert!(view(&mut b).writing.as_ref().unwrap().said() == was);
    // Without format, or if the page says another thing, only the text.
    b.app.values_only = true;
    b.app.paste_from(&mut page("two", "<b>two</b>"));
    b.app.paste_from(&mut page("two", "<b>something else</b>"));
    b.app.paste_from(&mut page("1\t2", "<table><tr><td><b>1</b></td><td>2</td></tr></table>"));
    let w = view(&mut b).writing.as_ref().unwrap();
    assert!(w.says(0) == "atwotwo1\t2b" && !w.said().contains("b=\"1\""), "{}", w.said());
    // The same in a slide.
    b.app.new_presentation();
    b.app.prepare_slides().unwrap();
    b.app.make(Action::Impress(impress::Op::TextBox));
    b.app.paste_from(&mut page("one two\nthree", html));
    b.paint();
    let v = b.app.slides().unwrap();
    v.text.as_mut().unwrap().cur = BodyPos { p: 0, i: 7 };
    v.text.as_mut().unwrap().anchor = BodyPos { p: 0, i: 5 };
    assert!(b.app.appearance().unwrap().bold);
}
/// An equation in a text is a letter for the cursor, and what it says for who reads it.
#[test]
fn an_equation_says_what_it_is() {
    let mut b = sheet(&["Area QQ end"]);
    let mut q = ooxml::Package::from_bytes(bytes(&mut b)).unwrap();
    let part = "xl/drawings/drawing1.xml";
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    let m = "</a:t></a:r><a14:m xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\"><m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:oMath></a14:m><a:r><a:t>";
    q.set(part, x.replacen("QQ", m, 1).into_bytes());
    let mut b = Bench::new();
    let p = testdir::shared_file("sheet-with-an-equation.xlsx");
    std::fs::write(&p, q.write().unwrap()).unwrap();
    b.app.open(p);
    b.wait();
    b.paint();
    let at = middle(&mut b, 0);
    click(&mut b, at, 2);
    b.app.make(Action::All);
    let Some(WindowCommand::Copy(s)) = b.app.make(Action::Copy) else { panic!("nothing copied") };
    assert_eq!(s, "Area x^2 end");
    let html = crate::clip::Source::html(&mut crate::clip::Memory(Some(crate::clip::Offer::new(s, b.app.take_extra())))).unwrap();
    assert!(html.contains("<m:sSup>") && html.contains("]>x^2<!") && !html.contains('\u{1}'), "{html}");
    let x = ::spreadsheet::shape_words::InShape { a: ooxml::text_edit::BodyPos { p: 0, i: 7 }, b: ooxml::text_edit::BodyPos { p: 0, i: 10 }, ..Default::default() };
    assert_eq!(view(&mut b).told_around(&x), Some(("Area x^2 end".into(), [9, 12])));
    let before = view(&mut b).writing.as_ref().unwrap().plain();
    assert_eq!(before, "Area x^2 end");
}
#[test]
fn replaces_in_a_smartart() {
    let t = testdir::TempDir::new("smartart-replace");
    let p = t.join("art.xlsx");
    std::fs::write(&p, include_bytes!("../../tests/fixtures/smartart.xlsx")).unwrap();
    let mut b = Bench::new();
    b.app.open(p);
    b.wait();
    b.paint();
    // How many times the data of the SmartArt and its drawing say something.
    let said = |b: &mut Bench, t: &str| {
        let mut q = ooxml::Package::from_bytes(bytes(b)).unwrap();
        ["data1", "drawing1"].map(|n| String::from_utf8(q.part(&format!("xl/diagrams/{n}.xml")).unwrap()).unwrap().to_lowercase().matches(t).count())
    };
    looks_for(&mut b, "plan");
    assert_eq!(b.app.match_count().0, 4);
    b.app.make(Action::ReplaceField);
    types(&mut b, "idea");
    // The one of the shape, and then one of the SmartArt.
    b.app.make(Action::Replace(false));
    b.paint();
    b.app.make(Action::Replace(false));
    b.paint();
    assert_eq!((b.app.match_count().0, said(&mut b, "idea<")), (2, [1, 1]));
    b.app.make(Action::Replace(true));
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("2 cambios"));
    assert_eq!((said(&mut b, "idea<"), said(&mut b, "plan<")), ([3, 3], [0, 0]));
    b.app.make(Action::CloseSearch);
    for _ in 0..2 {
        b.app.make(Action::Undo);
    }
    assert_eq!((said(&mut b, "idea<"), said(&mut b, "plan<")), ([0, 0], [3, 3]));
    b.app.make(Action::Redo);
    assert_eq!(said(&mut b, "idea<"), [1, 1]);
}
