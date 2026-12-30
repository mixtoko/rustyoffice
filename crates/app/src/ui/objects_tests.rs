//! Several objects over the cells, with the mouse, the keys and the menus.
use super::super::tests::Bench;
use super::*;
use crate::clip::{Memory, Offer};
use ::spreadsheet::controls::{corners, Control, Kind};
use ::spreadsheet::shapes::Shape;
use ::spreadsheet::Content;

/// Three shapes, from the corner down, and a check box beside them.
fn sheet() -> Bench {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.paint();
    b.app.edit(|e, v| {
        for (k, t) in ["A", "B", "C"].iter().enumerate() {
            let k = k as f64;
            e.insert_shape(&mut v.workbook, 0, [100. + 90. * k, 40. + 60. * k, 80., 40.], &Shape { text: t.to_string(), ..Shape::new("rect") })?;
        }
        let at = corners(&v.workbook.sheets[0], [450., 60., 100., 22.]);
        e.insert_control(&mut v.workbook, 0, Control { kind: Kind::Check, text: "Casilla".into(), anchor: at, ..Default::default() })
    });
    b.paint();
    b
}
fn view(b: &mut Bench) -> &mut crate::sheet_view::SheetView {
    b.app.sheet_view().unwrap()
}
fn boxes(b: &mut Bench) -> Vec<[i32; 4]> {
    let v = view(b);
    v.all_items().into_iter().map(|i| v.sheet().unwrap().item_box(i).unwrap().map(|x| x.round() as i32)).collect()
}
fn names(b: &mut Bench) -> String {
    let h = view(b).sheet().unwrap();
    h.objects.iter().map(|o| match &o.content {
        Content::Shape(s) => s.text.clone(),
        Content::Group(v) => format!("G{}", v.len()),
        Content::Chart(_) => "chart".into(),
        _ => "?".into(),
    }).collect::<Vec<_>>().join(" ")
}
/// The middle of a box of the sheet on the screen.
fn at(b: &mut Bench, x: f64, y: f64) -> (f32, f32) {
    let v = view(b);
    let (c, s) = (v.bbox(::spreadsheet::Range::single(0, 0)), v.zoom());
    (c[0] + x as f32 * s, c[1] + y as f32 * s)
}
fn middle(b: &mut Bench, i: Item) -> (f32, f32) {
    let [x, y, w, h] = view(b).sheet().unwrap().item_box(i).unwrap();
    at(b, x + w / 2., y + h / 2.)
}
fn drag(b: &mut Bench, from: (f32, f32), to: (f32, f32), m: Mods) {
    b.paint();
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, m, 1);
    for k in 1..=3 {
        let at = |a: f32, z: f32| a + (z - a) * k as f32 / 3.;
        b.app.move_to(at(from.0, to.0), at(from.1, to.1));
        b.paint();
    }
    b.app.release(to.0, to.1);
    b.paint();
}
fn click(b: &mut Bench, i: Item, m: Mods) {
    let p = middle(b, i);
    drag(b, p, p, m);
}
fn key(b: &mut Bench, k: Key, m: Mods) {
    b.app.key(k, m, None);
    b.paint();
}
const NO: Mods = Mods { ctrl: false, shift: false, alt: false };
const SHIFT: Mods = Mods { shift: true, ..NO };
const CTRL: Mods = Mods { ctrl: true, ..NO };
const O: fn(usize) -> Item = Item::Object;

/// They are chosen again, and what is pressed next goes to them and not to the cells.
#[test]
fn those_deleted_come_back_chosen() {
    let mut b = sheet();
    click(&mut b, O(0), NO);
    click(&mut b, O(2), SHIFT);
    for _ in 0..2 {
        key(&mut b, Key::Delete, NO);
        assert!(b.app.picks().is_empty());
        b.action(Action::Undo);
        assert_eq!(b.app.picks(), [O(0), O(2)]);
    }
}
#[test]
fn chosen_with_shift_and_moved_together() {
    let mut b = sheet();
    let was = boxes(&mut b);
    click(&mut b, O(0), NO);
    click(&mut b, O(2), SHIFT);
    click(&mut b, Item::Control(0), CTRL);
    assert_eq!(b.app.picks(), [O(0), O(2), Item::Control(0)]);
    // One of them drags the rest.
    let p = middle(&mut b, O(0));
    drag(&mut b, p, (p.0 + 30., p.1 + 20.), NO);
    let now = boxes(&mut b);
    for k in [0, 2, 3] {
        assert_eq!(now[k], [was[k][0] + 30, was[k][1] + 20, was[k][2], was[k][3]], "{k}");
    }
    assert_eq!((now[1], b.app.picks().len()), (was[1], 3));
    b.app.make(Action::Undo);
    assert_eq!(boxes(&mut b), was);
    b.app.make(Action::Redo);
    assert_eq!(boxes(&mut b), now);
    // Shift again and it is not chosen; a click alone on one leaves only that one, and out of
    // them, none.
    b.app.make(Action::Undo);
    click(&mut b, O(0), NO);
    click(&mut b, O(1), SHIFT);
    click(&mut b, O(2), SHIFT);
    click(&mut b, O(1), SHIFT);
    assert_eq!(b.app.picks(), [O(0), O(2)]);
    click(&mut b, O(0), NO);
    assert_eq!(b.app.picks(), [O(0)]);
    let p = at(&mut b, 20., 300.);
    b.click(p.0, p.1);
    assert!(b.app.picks().is_empty());
    // And a click on the control uses it.
    let p = middle(&mut b, Item::Control(0));
    b.click(p.0, p.1);
    assert!(b.app.picks().is_empty());
}
#[test]
fn sized_by_the_handles() {
    let mut b = sheet();
    click(&mut b, O(0), NO);
    click(&mut b, O(1), SHIFT);
    b.paint();
    // The box around them goes from 100,40 to 270,140.
    let (from, to) = (at(&mut b, 270., 140.), at(&mut b, 440., 240.));
    drag(&mut b, from, to, NO);
    assert_eq!(boxes(&mut b)[..2], [[100, 40, 160, 80], [280, 160, 160, 80]]);
    // The first corner, and a side.
    let (from, to) = (at(&mut b, 100., 40.), at(&mut b, 270., 140.));
    drag(&mut b, from, to, NO);
    assert_eq!(boxes(&mut b)[..2], [[270, 140, 80, 40], [360, 200, 80, 40]]);
    let (from, to) = (at(&mut b, 355., 140.), at(&mut b, 355., 90.));
    drag(&mut b, from, to, NO);
    assert_eq!(boxes(&mut b)[..2], [[270, 90, 80, 60], [360, 180, 80, 60]]);
    // With Shift it keeps the proportion.
    click(&mut b, O(2), NO);
    let (from, to) = (at(&mut b, 360., 200.), at(&mut b, 400., 201.));
    drag(&mut b, from, to, SHIFT);
    assert_eq!(boxes(&mut b)[2], [280, 160, 120, 60]);
}
#[test]
fn with_the_keys() {
    let mut b = sheet();
    let was = boxes(&mut b);
    click(&mut b, O(0), NO);
    key(&mut b, Key::Tab, NO);
    assert_eq!(b.app.picks(), [O(1)]);
    key(&mut b, Key::Tab, SHIFT);
    key(&mut b, Key::Tab, SHIFT);
    assert_eq!(b.app.picks(), [Item::Control(0)]);
    key(&mut b, Key::Char('a'), CTRL);
    assert_eq!(b.app.picks().len(), 4);
    key(&mut b, Key::Right, NO);
    key(&mut b, Key::Down, Mods { alt: true, ..NO });
    let now = boxes(&mut b);
    assert!(now.iter().zip(&was).all(|(a, b)| (a[0] - b[0] - 8).abs() <= 1 && (a[1] - b[1] - 1).abs() <= 1), "{now:?} {was:?}");
    key(&mut b, Key::Esc, NO);
    assert!(b.app.picks().is_empty());
    click(&mut b, O(1), NO);
    key(&mut b, Key::Right, SHIFT);
    assert_eq!(boxes(&mut b)[1][2], 88);
    key(&mut b, Key::Char('d'), CTRL);
    assert_eq!((names(&mut b), b.app.picks()), ("A B C B".into(), vec![O(3)]));
    key(&mut b, Key::Char('a'), CTRL);
    key(&mut b, Key::Delete, NO);
    assert!(boxes(&mut b).is_empty());
    b.app.make(Action::Undo);
    assert_eq!(boxes(&mut b).len(), 5);
    // Without any, they are the keys of the cells.
    key(&mut b, Key::Esc, NO);
    key(&mut b, Key::Char('a'), CTRL);
    assert!(b.app.picks().is_empty());
}
#[test]
fn a_box_around_them() {
    let mut b = sheet();
    b.app.make(ask(Ask::Arrow));
    let (from, to) = (at(&mut b, 80., 20.), at(&mut b, 290., 160.));
    drag(&mut b, from, to, NO);
    assert_eq!(b.app.picks(), [O(0), O(1)]);
    // The control is chosen with a click, not used; and only it.
    click(&mut b, Item::Control(0), NO);
    assert_eq!(b.app.picks(), [Item::Control(0)]);
    assert_eq!(view(&mut b).workbook.control_state(0, 0), ::spreadsheet::controls::State::Off);
    key(&mut b, Key::Esc, NO);
    assert!(b.app.picks().is_empty() && !b.app.calc.arrow);
    // Now the mouse is for cells again.
    drag(&mut b, from, to, NO);
    assert!(b.app.picks().is_empty() && view(&mut b).selection().is_some_and(|s| s.0.f1 > s.0.f0));
}
#[test]
fn copied_cut_and_pasted() {
    let mut b = sheet();
    b.app.edit(|e, v| {
        e.write(&mut v.workbook, 0, vec![(20, 0, "1".into()), (21, 0, "2".into())])?;
        e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range { f0: 20, c0: 0, f1: 21, c1: 0 }, 0)
    });
    b.paint();
    let copy = |b: &mut Bench, a: Action| {
        let Some(WindowCommand::Copy(s)) = b.app.make(a) else { panic!("nothing copied") };
        Memory(Some(Offer::new(s, b.app.take_extra())))
    };
    view(&mut b).pick(vec![O(0), O(1)]);
    let mut shapes = copy(&mut b, Action::Copy);
    view(&mut b).pick(vec![O(0), Item::Control(0), O(3)]);
    let mut all = copy(&mut b, Action::Cut);
    assert_eq!((names(&mut b), boxes(&mut b).len()), ("B C".into(), 2));
    view(&mut b).choose(::spreadsheet::Range::single(10, 1));
    b.app.paste_from(&mut all);
    b.paint();
    assert_eq!((names(&mut b), b.app.picks().len()), ("B C A chart".into(), 3));
    let h = view(&mut b).sheet().unwrap();
    let picks = b.app.picks();
    let to = view(&mut b).box_of(&picks).unwrap();
    assert!((to[0] - h.width.pos(1)).abs() < 1.1 && (to[1] - h.height.pos(10)).abs() < 1.1);
    // One step.
    b.app.make(Action::Undo);
    assert_eq!(boxes(&mut b).len(), 2);
    // What was copied before is a group for whoever asks, also for this sheet.
    b.app.paste_from(&mut shapes);
    assert_eq!(names(&mut b), "B C G2");
    // And there is a picture for the rest.
    assert!(all.0.as_ref().unwrap().get(clip::PNG).is_some_and(|p| p.starts_with(b"\x89PNG")));
}
#[test]
fn ordered_aligned_and_grouped() {
    let mut b = sheet();
    view(&mut b).pick(vec![O(0)]);
    b.app.make(ask(Ask::Order(Order::Front)));
    assert_eq!((names(&mut b), b.app.picks()), ("B C A".into(), vec![O(2)]));
    b.app.make(ask(Ask::Order(Order::Backward)));
    assert_eq!((names(&mut b), b.app.picks()), ("B A C".into(), vec![O(1)]));
    b.app.make(ask(Ask::Align(0)));
    assert!(b.app.tabs[b.app.current].note.take().is_some());
    view(&mut b).pick(vec![O(0), O(1), O(2)]);
    b.app.make(ask(Ask::Align(3)));
    assert!(boxes(&mut b)[..3].iter().all(|c| c[1] == 40));
    b.app.edit(|e, v| e.move_object(&mut v.workbook, 0, 0, [105., 40., 60., 40.]));
    view(&mut b).pick(vec![O(0), O(1), O(2)]);
    b.app.make(ask(Ask::Spread(true)));
    let mut x: Vec<[i32; 4]> = boxes(&mut b)[..3].to_vec();
    x.sort();
    assert!((x[1][0] - x[0][0] - x[0][2] - (x[2][0] - x[1][0] - x[1][2])).abs() <= 1, "{x:?}");
    b.app.make(ask(Ask::Group));
    assert_eq!((names(&mut b), b.app.picks()), ("G3".into(), vec![O(0)]));
    b.app.make(ask(Ask::Hold(Hold::Nothing)));
    assert_eq!(view(&mut b).sheet().unwrap().objects[0].anchor.hold(), Hold::Nothing);
    b.app.make(ask(Ask::Ungroup));
    assert_eq!((names(&mut b), b.app.picks().len()), ("B A C".into(), 3));
    // Each in its cell.
    view(&mut b).pick(vec![O(0)]);
    b.app.make(ask(Ask::FitCell));
    let h = view(&mut b).sheet().unwrap();
    let c = boxes(&mut b)[0];
    assert_eq!((c[2], c[3]), (h.width.size(1) as i32, h.height.size(1) as i32));
}
#[test]
fn an_exact_place() {
    let mut b = sheet();
    view(&mut b).pick(vec![O(0), O(1)]);
    key(&mut b, Key::F4, NO);
    let d = b.app.dialog.as_mut().expect("the dialog");
    // 170 pixels are 4,5 cm: twice, and twice as high, as they go together.
    d.set(1, "0");
    d.set(3, "9");
    let was = b.app.sheet_view().unwrap().box_of(&[O(0), O(1)]).unwrap();
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    let now = view(&mut b).box_of(&[O(0), O(1)]).unwrap();
    assert!(now[0].abs() < 0.1 && (now[2] - 9. / 2.54 * 96.).abs() < 0.1 && (now[3] - was[3]).abs() < 0.1, "{now:?}");
    key(&mut b, Key::F4, NO);
    let d = b.app.dialog.as_mut().unwrap();
    d.set(4, "nada");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()));
}
/// In a sheet from right to left the arrows move them where they point.
#[test]
fn arrows_from_right_to_left() {
    let mut b = sheet();
    let v = view(&mut b);
    std::sync::Arc::make_mut(&mut v.workbook.sheets[0]).rtl = true;
    v.pick(vec![O(1)]);
    let was = v.box_of(&[O(1)]).unwrap();
    b.app.key(Key::Left, NO, None);
    let now = view(&mut b).box_of(&[O(1)]).unwrap();
    assert!(now[0] > was[0] + 7. && now[1] == was[1], "{was:?} {now:?}");
}
/// What was being typed in a cell is kept when an object is chosen.
#[test]
fn chosen_while_typing() {
    let mut b = sheet();
    view(&mut b).choose(::spreadsheet::Range::single(19, 0));
    b.write("hola");
    assert!(b.app.is_editing());
    click(&mut b, O(1), NO);
    assert_eq!(b.app.picks(), [O(1)]);
    let v = view(&mut b);
    assert_eq!(v.workbook.visible(&v.workbook.sheets[0], 19, 0), "hola");
}
/// What the menus offer is what can be done.
#[test]
fn the_menu_says_what_can_be_done() {
    let mut b = sheet();
    let off = |b: &mut Bench, a: Ask| b.app.objects_menu(Group::Arrange).iter().find(|o| o.order == Some(ask(a))).unwrap().off;
    assert!(off(&mut b, Ask::Group) && off(&mut b, Ask::Place) && !off(&mut b, Ask::Arrow));
    view(&mut b).pick(vec![O(0), O(1)]);
    assert!(!off(&mut b, Ask::Group) && off(&mut b, Ask::Ungroup) && !off(&mut b, Ask::Place));
    view(&mut b).pick(vec![O(0), Item::Control(0)]);
    assert!(off(&mut b, Ask::Group) && !off(&mut b, Ask::Order(Order::Front)));
    // The right button on one of them keeps both; on another, only it.
    let p = middle(&mut b, O(0));
    b.app.right_click(p.0, p.1);
    assert_eq!(b.app.picks().len(), 2);
    b.app.menu = None;
    let p = middle(&mut b, O(2));
    b.app.right_click(p.0, p.1);
    assert_eq!(b.app.picks(), [O(2)]);
}
/// Lines that go straight across or down, in both senses and as arrows: they are seen on the screen and
/// on paper, taken with the mouse from nearby, and are still straight when they are moved or made longer.
#[test]
fn straight_lines() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.paint();
    let mut want = vec![];
    b.app.edit(|e, v| {
        let mut k = 0.;
        for preset in ["line", "straightConnector1"] {
            for (w, h) in [(120., 0.), (0., 70.)] {
                for flip in [(false, false), (w > 0., h > 0.)] {
                    let color = 0xC00000 + want.len() as u32;
                    let s = Shape { flip, border: Some(color), heads: (false, preset != "line"), ..Shape::new(preset) };
                    want.push((color, w, h));
                    e.insert_shape(&mut v.workbook, 0, [30. + 55. * k, 30. + 30. * k, w, h], &s)?;
                    k += 1.;
                }
            }
        }
        Ok(())
    });
    b.paint();
    let drawn = |c: &[Command]| -> Vec<u32> {
        let mut v: Vec<u32> = c.iter().filter_map(|c| if let Command::Figure(f) = c { f.stroke.as_ref().map(|s| s.color) } else { None }).filter(|c| c >> 16 == 0xC0).collect();
        v.sort();
        v.dedup();
        v
    };
    let all: Vec<u32> = want.iter().map(|w| w.0).collect();
    // In the PDF and in what is printed.
    let l = view(&mut b).workbook.clone();
    let (pages, ..) = crate::sheet_view::SheetView::pages_with(l, true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
    assert_eq!(drawn(&pages.iter().flat_map(|p| p.commands.clone()).collect::<Vec<_>>()), all);
    for (k, (_, w, h)) in want.iter().enumerate() {
        let i = O(k);
        let p = middle(&mut b, i);
        assert!(b.pixel(p.0 as usize, p.1 as usize) != 0xFFFFFF, "{k} is not seen");
        // Two pixels away from it.
        let aside = if *h == 0. { (p.0, p.1 + 2.) } else { (p.0 + 2., p.1) };
        drag(&mut b, aside, aside, NO);
        assert_eq!(b.app.picks(), [i], "{k}");
        let was = boxes(&mut b)[k];
        drag(&mut b, aside, (aside.0 + 14., aside.1 + 9.), NO);
        assert_eq!(boxes(&mut b)[k], [was[0] + 14, was[1] + 9, *w as i32, *h as i32], "{k}");
        // Longer, by the handle at its end.
        let end = at(&mut b, f64::from(was[0] + 14) + w, f64::from(was[1] + 9) + h);
        let by = if *h == 0. { (25., 0.) } else { (0., 25.) };
        drag(&mut b, end, (end.0 + by.0, end.1 + by.1), NO);
        assert_eq!(boxes(&mut b)[k], [was[0] + 14, was[1] + 9, *w as i32 + by.0 as i32, *h as i32 + by.1 as i32], "{k}");
    }
    // One whose row is hidden is not seen.
    key(&mut b, Key::Esc, NO);
    b.cell_at("A2");
    assert!(view(&mut b).object_box(0).is_some());
    b.app.make(Action::Hide(true, true));
    b.paint();
    assert!(view(&mut b).object_box(0).is_none());
}
const ALT: Mods = Mods { alt: true, ..NO };

/// Drags, and presses the keys once it is held.
fn late(b: &mut Bench, from: (f32, f32), to: (f32, f32), m: Mods) {
    b.paint();
    b.app.move_to(from.0, from.1);
    b.app.press(from.0, from.1, NO, 1);
    b.app.move_to(to.0, to.1);
    b.app.modifiers(m);
    b.paint();
    b.app.release(to.0, to.1);
    b.app.modifiers(NO);
    b.paint();
}
#[test]
fn the_keys_count_while_it_is_dragged() {
    let mut b = sheet();
    click(&mut b, O(0), NO);
    let p = middle(&mut b, O(0));
    // Straight, with Shift.
    late(&mut b, p, (p.0 + 40., p.1 + 12.), SHIFT);
    assert_eq!(boxes(&mut b)[0], [140, 40, 80, 40]);
    // A corner keeps the proportion; Alt, the centre.
    let (from, to) = (at(&mut b, 220., 80.), at(&mut b, 260., 85.));
    late(&mut b, from, to, SHIFT);
    assert_eq!(boxes(&mut b)[0], [140, 40, 120, 60]);
    let (from, to) = (at(&mut b, 260., 100.), at(&mut b, 270., 105.));
    late(&mut b, from, to, ALT);
    assert_eq!(boxes(&mut b)[0], [130, 35, 140, 70]);
    // From a side, Shift takes the others along.
    let (from, to) = (at(&mut b, 270., 70.), at(&mut b, 340., 70.));
    late(&mut b, from, to, SHIFT);
    assert_eq!(boxes(&mut b)[0], [130, 18, 210, 105]);
    // And Ctrl leaves a copy.
    let p = middle(&mut b, O(1));
    key(&mut b, Key::Esc, NO);
    late(&mut b, p, (p.0, p.1 + 150.), CTRL);
    assert_eq!((names(&mut b).as_str(), b.app.picks()), ("A B C B", vec![O(3)]));
}
#[test]
fn the_one_behind() {
    let mut b = sheet();
    b.app.edit(|e, v| e.place_items(&mut v.workbook, 0, &[(O(1), [110., 50., 80., 40.]), (O(2), [120., 60., 80., 40.])]));
    b.paint();
    let p = at(&mut b, 150., 70.);
    drag(&mut b, p, p, NO);
    for k in [2, 1, 0, 2] {
        assert_eq!(b.app.picks(), [O(k)]);
        drag(&mut b, p, p, ALT);
    }
}
#[test]
fn let_go_with_esc() {
    let mut b = sheet();
    let was = boxes(&mut b);
    click(&mut b, O(0), NO);
    let p = middle(&mut b, O(0));
    b.app.press(p.0, p.1, NO, 1);
    b.app.move_to(p.0 + 60., p.1 + 60.);
    key(&mut b, Key::Esc, NO);
    b.app.move_to(p.0 + 80., p.1 + 60.);
    b.app.release(p.0 + 80., p.1 + 60.);
    b.paint();
    assert_eq!((boxes(&mut b), b.app.picks()), (was, vec![O(0)]));
    assert!(view(&mut b).picked.ghosts.is_empty());
    key(&mut b, Key::Esc, NO);
    assert!(b.app.picks().is_empty());
}
/// A shape is turned by the handle over it or with a number, and stays so in both formats.
#[test]
fn turned() {
    let mut b = sheet();
    let turn = |b: &mut Bench, k: usize| match &view(b).sheet().unwrap().objects[k].content {
        Content::Shape(s) => s.rotation,
        _ => panic!(),
    };
    let was = boxes(&mut b);
    click(&mut b, O(1), NO);
    let c = middle(&mut b, O(1));
    // 40 high, and the handle 20 above.
    let from = (c.0, c.1 - 40.);
    let towards = |a: f32| (c.0 + 90. * a.to_radians().sin(), c.1 - 90. * a.to_radians().cos());
    drag(&mut b, from, towards(50.), NO);
    assert_eq!(turn(&mut b, 1), 50.);
    assert_eq!((boxes(&mut b), b.app.picks()), (was.clone(), vec![O(1)]));
    // The handle has gone with it.
    let from = (c.0 + 40. * 50f32.to_radians().sin(), c.1 - 40. * 50f32.to_radians().cos());
    late(&mut b, from, towards(97.), SHIFT);
    assert_eq!(turn(&mut b, 1), 90.);
    // It is taken where it is seen.
    b.app.make(Action::Undo);
    assert_eq!(turn(&mut b, 1), 50.);
    b.app.make(Action::Redo);
    view(&mut b).pick(vec![]);
    b.paint();
    drag(&mut b, (c.0, c.1 + 35.), (c.0, c.1 + 35.), NO);
    assert_eq!(b.app.picks(), [O(1)]);
    view(&mut b).pick(vec![]);
    b.paint();
    assert_eq!(view(&mut b).object_at(c.0 + 35., c.1), None);
    // With a number, and its place at once.
    view(&mut b).pick(vec![O(1)]);
    key(&mut b, Key::F4, NO);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(7), "90");
    b.app.dialog.as_mut().unwrap().set(7, "-30");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    assert_eq!((turn(&mut b, 1), boxes(&mut b)), (330., was));
    // With a control, nothing.
    view(&mut b).pick(vec![O(0), Item::Control(0)]);
    assert!(view(&mut b).turnable().is_none() && view(&mut b).turnable_together().is_none());
}
/// Several are turned together with one handle, and a group with its own; with a number, each one.
#[test]
fn turned_together() {
    let mut b = sheet();
    let turns = |b: &mut Bench| view(b).sheet().unwrap().objects.iter().map(|o| o.content.turn().unwrap().round()).collect::<Vec<_>>();
    let was = boxes(&mut b);
    // The box around both goes from 100,40 to 270,140.
    view(&mut b).pick(vec![O(0), O(1)]);
    b.paint();
    let (from, to) = (at(&mut b, 185., 20.), at(&mut b, 295., 90.));
    let up = (from.0, at(&mut b, 0., 40.).1 - 20.);
    assert_eq!(view(&mut b).grip_at(up.0, up.1), Some(TURNS));
    late(&mut b, up, to, NO);
    assert_eq!(turns(&mut b), [90., 90., 0.]);
    assert_eq!(boxes(&mut b)[..2], [[175, 25, 80, 40], [115, 115, 80, 40]]);
    assert_eq!(b.app.picks(), [O(0), O(1)]);
    b.app.make(Action::Undo);
    assert_eq!((boxes(&mut b), turns(&mut b)), (was.clone(), vec![0.; 3]));
    // Each one, with a number.
    view(&mut b).pick(vec![O(0), O(1)]);
    key(&mut b, Key::F4, NO);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(7), "0");
    b.app.dialog.as_mut().unwrap().set(7, "45");
    b.key(Key::Enter, false);
    assert_eq!((turns(&mut b), boxes(&mut b)), (vec![45., 45., 0.], was.clone()));
    view(&mut b).pick(vec![O(0), O(2)]);
    key(&mut b, Key::F4, NO);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(7), "");
    b.key(Key::Enter, false);
    assert_eq!((turns(&mut b), boxes(&mut b)), (vec![45., 45., 0.], was));
    b.app.make(Action::Undo);
    // A group.
    view(&mut b).pick(vec![O(0), O(1)]);
    b.app.objects_ask(Ask::Group);
    b.paint();
    assert_eq!((names(&mut b), view(&mut b).turnable()), ("G2 C".into(), Some((0, 0.))));
    late(&mut b, up, to, NO);
    assert_eq!(view(&mut b).turnable(), Some((0, 90.)));
    // What it has is painted turned: in a box of 100 by 80, the first one is on the right, standing up.
    let v = view(&mut b).commands_of_object(0);
    let side = |k: usize| if let Some(Command::Figure(f)) = v.iter().filter(|c| matches!(c, Command::Figure(_))).nth(k) {
        let p: Vec<(f32, f32)> = f.contours[0].0.clone();
        let range = |g: &dyn Fn(&(f32, f32)) -> f32| p.iter().map(g).fold((f32::MAX, f32::MIN), |r, v| (r.0.min(v), r.1.max(v)));
        (range(&|p| p.0), range(&|p| p.1))
    } else {
        panic!("{v:?}")
    };
    let (x, y) = side(0);
    assert!(x.0 > 50. && y.1 - y.0 > x.1 - x.0, "{x:?} {y:?}");
}
/// The frame and the handles of what is turned are turned with it: held by one, it grows along its
/// own side, and what is in front stays. The same for a shape and for a picture.
#[test]
fn sized_when_turned() {
    let png = crate::clip::encode_png(&image::RgbaImage::from_pixel(40, 20, image::Rgba([1, 2, 3, 255]))).unwrap();
    let mut b = sheet();
    b.app.edit(|e, v| {
        let k = e.insert_image(&mut v.workbook, 0, (12, 2), png, "png", (120, 60))?;
        e.place_items(&mut v.workbook, 0, &[(O(0), [100., 60., 120., 60.])])?;
        e.turn_shape(&mut v.workbook, 0, k, 90.)?;
        e.turn_shape(&mut v.workbook, 0, 0, 90.)
    });
    b.paint();
    for k in [0, 3] {
        let i = O(k);
        click(&mut b, i, NO);
        let was = view(&mut b).sheet().unwrap().item_box(i).unwrap();
        let (cx, cy) = (was[0] + 60., was[1] + 30.);
        // Its right side is below, and its lower one on the left.
        let from = at(&mut b, cx, cy + 60.);
        assert_eq!(view(&mut b).grip_at(from.0, from.1), Some((1, 0)));
        let gone = at(&mut b, cx + 60., cy);
        assert_eq!(view(&mut b).grip_at(gone.0, gone.1), None);
        drag(&mut b, from, (from.0 + 5., from.1 + 30.), NO);
        let now = view(&mut b).sheet().unwrap().item_box(i).unwrap().map(|x| x.round());
        // Its top, which is its left side, stays.
        assert_eq!(now, [cx - 75., cy + 15. - 30., 150., 60.].map(|x: f64| x.round()), "{k}");
        // From the corner, and with the keys.
        b.app.make(Action::Undo);
        view(&mut b).pick(vec![i]);
        b.paint();
        let from = at(&mut b, cx - 30., cy + 60.);
        assert_eq!(view(&mut b).grip_at(from.0, from.1), Some((1, 1)));
        drag(&mut b, from, (from.0 - 10., from.1 + 20.), if k == 0 { NO } else { SHIFT });
        let now = view(&mut b).sheet().unwrap().item_box(i).unwrap().map(|x| x.round());
        assert_eq!(now, [cx - 5. - 70., cy + 10. - 35., 140., 70.].map(|x: f64| x.round()), "{k}");
        b.app.make(Action::Undo);
        view(&mut b).pick(vec![i]);
        key(&mut b, Key::Right, SHIFT);
        let now = view(&mut b).sheet().unwrap().item_box(i).unwrap().map(|x| x.round());
        assert_eq!(now, [cx - 64., cy + 4. - 30., 128., 60.].map(|x: f64| x.round()), "{k}");
        b.app.make(Action::Undo);
    }
    // A picture is turned with the same handle and the same box.
    view(&mut b).pick(vec![O(3)]);
    b.paint();
    let c = middle(&mut b, O(3));
    drag(&mut b, (c.0 + 50., c.1), (c.0, c.1 + 90.), NO);
    assert_eq!(view(&mut b).turnable(), Some((3, 180.)));
    key(&mut b, Key::F4, NO);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(7), "180");
    b.app.dialog.as_mut().unwrap().set(7, "45");
    b.key(Key::Enter, false);
    assert_eq!(view(&mut b).turnable(), Some((3, 45.)));
    // It is painted turned.
    let v = view(&mut b).commands_of_object(3);
    let Command::Figure(f) = &v[0] else { panic!("{v:?}") };
    let Some(render::figure::Paint::Image { m, .. }) = &f.fill else { panic!() };
    assert!((m[0] - m[1]).abs() < 0.01 && m[0] > 0., "{m:?}");
}
/// From right to left what is turned is seen as it is, with its handle over it.
#[test]
fn turned_from_right_to_left() {
    let mut b = sheet();
    b.app.edit(|e, v| e.turn_shape(&mut v.workbook, 0, 0, 30.));
    std::sync::Arc::make_mut(&mut view(&mut b).workbook.sheets[0]).rtl = true;
    view(&mut b).pick(vec![O(0)]);
    b.paint();
    let c = middle(&mut b, O(0));
    let v = view(&mut b);
    let mid = v.mirror_x(c.0);
    let far = |a: f32| (mid + 40. * a.to_radians().sin(), c.1 - 40. * a.to_radians().cos());
    let p = far(30.);
    assert_eq!(v.grip_at(v.mirror_x(p.0), p.1), Some(TURNS));
    let to = far(60.);
    drag(&mut b, p, to, NO);
    assert_eq!(view(&mut b).turnable(), Some((0, 60.)));
}
/// A format is not for a cell that nobody is looking at.
#[test]
fn cells_are_not_formatted_with_an_object_chosen() {
    let mut b = sheet();
    let bold = |b: &mut Bench| {
        let (_, _, (f, c)) = b.app.active().unwrap();
        let v = view(b);
        let h = v.sheet().unwrap();
        v.workbook.styles.font(v.workbook.styles.style(h.style(f, c))).bold
    };
    let first = Item::Object(0);
    click(&mut b, first, Mods::default());
    assert_eq!(b.app.picks(), [first]);
    b.app.make(Action::Bold);
    b.app.make(Action::Borders(0));
    assert!(!bold(&mut b) && b.app.tabs[0].note.is_some());
    assert_eq!(b.app.picks(), [first]);
    key(&mut b, Key::Esc, Mods::default());
    b.app.make(Action::Bold);
    assert!(bold(&mut b));
}
/// What was held goes away, or another sheet comes, and the one that takes its place is not moved.
#[test]
fn a_drag_does_not_go_on_with_another() {
    let mut b = sheet();
    let was = boxes(&mut b);
    for (k, left) in [(Key::Delete, &was[1..]), (Key::Char('z'), &[])] {
        let p = middle(&mut b, O(0));
        b.app.move_to(p.0, p.1);
        b.app.press(p.0, p.1, NO, 1);
        b.app.move_to(p.0 + 40., p.1 + 30.);
        b.paint();
        key(&mut b, k, if k == Key::Delete { NO } else { CTRL });
        b.app.move_to(p.0 + 80., p.1 + 60.);
        b.app.release(p.0 + 80., p.1 + 60.);
        b.paint();
        assert_eq!(boxes(&mut b), left, "{k:?}");
        key(&mut b, Key::Char(if k == Key::Delete { 'z' } else { 'y' }), CTRL);
        assert_eq!(boxes(&mut b), was, "{k:?}");
    }
}
/// A chart and shapes over hidden rows and columns, near and far, with a zoom and with frozen rows: each one is left where
/// the drag shows it, also once saved and read, and undoing it leaves all as it was.
#[test]
fn left_where_the_drag_shows_among_hidden_rows() {
    let mut seed = 11u64;
    let mut dice = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let mut moved = 0;
    for zoom in [1., 0.7, 1.3] {
        let mut b = sheet();
        b.app.edit(|e, v| {
            let l = &mut v.workbook;
            e.write(l, 0, (0..5).flat_map(|f| [(f, 0, format!("k{f}")), (f, 1, format!("{f}"))]).collect())?;
            e.insert_chart(l, 0, ::spreadsheet::Range::read("A1:B5").unwrap(), ooxml::chart::preset::COLUMNS)?;
            e.show_rows(l, 0, true, &[(6, 9), (14, 14)], false)?;
            e.show_rows(l, 0, false, &[(2, 3)], false)
        }).unwrap();
        view(&mut b).set_zoom(zoom);
        b.paint();
        for round in 0..60 {
            let all = view(&mut b).all_items();
            let i = all[dice(all.len().min(8))];
            click(&mut b, i, NO);
            if dice(3) == 0 {
                click(&mut b, all[dice(all.len().min(8))], SHIFT);
            }
            let picks = view(&mut b).picks();
            let Some(&i) = picks.first() else { continue };
            let from = if dice(2) == 0 { middle(&mut b, i) } else {
                let [x, y, w, h] = view(&mut b).box_of(&picks).unwrap();
                let g = [(0., 0.), (0.5, 0.), (1., 0.), (1., 0.5), (1., 1.), (0.5, 1.), (0., 1.), (0., 0.5)][dice(8)];
                at(&mut b, x + w * g.0, y + h * g.1)
            };
            let to = (from.0 + dice(300) as f32 - 140., from.1 + dice(300) as f32 - 140.);
            let m = [NO, NO, NO, SHIFT, CTRL, ALT][dice(6)];
            let was = boxes(&mut b);
            b.app.move_to(from.0, from.1);
            b.app.press(from.0, from.1, m, 1);
            b.app.modifiers(m);
            b.app.move_to((from.0 + to.0) / 2., (from.1 + to.1) / 2.);
            b.app.move_to(to.0, to.1);
            b.paint();
            let shown: Vec<_> = view(&mut b).picked.ghosts.iter().map(|g| g.0).collect();
            let held = matches!(b.app.dnd, Drag::Object { .. });
            b.app.release(to.0, to.1);
            b.app.modifiers(NO);
            b.paint();
            if !held || shown.is_empty() {
                continue;
            }
            let say = format!("zoom {zoom} round {round}, {picks:?} from {from:?} to {to:?}, {m:?}");
            let now = boxes(&mut b);
            for g in &shown {
                assert!(now.iter().any(|b| b.iter().zip(g).all(|(a, z)| (f64::from(*a) - z).abs() < 1.6)), "{say}: {g:?} is not in {now:?}");
            }
            let bytes = b.app.tabs[0].bytes().unwrap();
            let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(bytes).unwrap(), &mut |_| {}).unwrap();
            let h = &l.sheets[0];
            let read: Vec<[i32; 4]> = view(&mut b).all_items().into_iter().filter_map(|k| h.item_box(k)).map(|b| b.map(|x| x.round() as i32)).collect();
            for (a, z) in now.iter().zip(&read) {
                assert!(a.iter().zip(z).all(|(a, z)| (a - z).abs() <= 1), "{say}: {now:?}, and read {read:?}");
            }
            moved += 1;
            if now != was {
                b.app.make(Action::Undo);
                assert_eq!(boxes(&mut b), was, "{say} undone");
                b.app.make(Action::Redo);
                assert_eq!(boxes(&mut b), now, "{say} done again");
            }
        }
    }
    assert!(moved > 60, "{moved}");
}
