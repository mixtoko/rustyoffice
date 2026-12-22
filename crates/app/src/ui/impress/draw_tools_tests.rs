//! The drawing tools with modifiers, several shapes at once, adjust handles and the style dialogs.
use super::*;

#[test]
fn the_yellow_handles_change_a_preset_shape() {
    let mut b = drawing();
    // A plain rectangle has none; a rounded one, one on its top side.
    draw_stroke(&mut b, 5, (400., 300.), (500., 400.));
    assert!(vd(&mut b).shapes()[0].adjust.is_none());
    let r = vd(&mut b).editor.as_mut().unwrap().insert_geometry(0, "x", "roundRect", [100., 100., 200., 100.]).unwrap();
    vd(&mut b).sel = vec![r];
    assert!(shape(&mut b, r).adjust.is_some());
    let p = pant(&mut b, (116.7, 100.));
    let to = pant(&mut b, (140., 100.));
    drag(&mut b, p, to, 5);
    let adj = |b: &mut Bench| shape(b, r).adjust.unwrap().1;
    let v = adj(&mut b);
    assert!(v.len() == 1 && (v[0].1 - 40_000.).abs() < 800., "{v:?}");
    b.key(Key::Char('z'), true);
    assert!(adj(&mut b).is_empty());
    b.key(Key::Char('y'), true);
    assert_eq!(adj(&mut b), v);
    // Mirrored, the handle is on the other side.
    b.app.drawing_op(OpD::Flip(true));
    b.paint();
    let (p, to) = (pant(&mut b, (260., 100.)), pant(&mut b, (290., 100.)));
    drag(&mut b, p, to, 5);
    let v = adj(&mut b);
    assert!((v[0].1 - 10_000.).abs() < 800., "{v:?}");
    // A click without moving does nothing.
    let n = slide(&mut b);
    drag(&mut b, to, to, 1);
    assert_eq!(slide(&mut b), n);
}

fn drag_with(b: &mut Bench, a: (f32, f32), z: (f32, f32), m: Mods) {
    let (a, z) = (pant(b, a), pant(b, z));
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, m, 1);
    for k in 1..=5 {
        let t = k as f32 / 5.;
        b.app.move_to(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
        b.paint();
    }
    b.app.release(z.0, z.1);
    b.paint();
}
fn similar(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1.2)
}

#[test]
fn shift_alt_and_ctrl_while_dragging() {
    let mut b = drawing();
    let (shift, alt, ctrl) = (Mods { shift: true, ..Default::default() }, Mods { alt: true, ..Default::default() }, Mods { ctrl: true, ..Default::default() });
    // A square, a rectangle from its centre, and a level line.
    tool(&mut b, 5);
    drag_with(&mut b, (100., 100.), (200., 150.), shift);
    let r = vd(&mut b).sel[0];
    assert!(similar(shape(&mut b, r).bbox, [100., 100., 100., 100.]));
    tool(&mut b, 6);
    drag_with(&mut b, (400., 300.), (450., 320.), alt);
    let e = vd(&mut b).sel[0];
    assert!(similar(shape(&mut b, e).bbox, [350., 280., 100., 40.]));
    tool(&mut b, 1);
    drag_with(&mut b, (500., 100.), (700., 110.), shift);
    let l = vd(&mut b).sel[0];
    assert!(similar(shape(&mut b, l).bbox, [500., 100., 200., 0.]));
    // A handle with Alt grows it both ways, also when it is pressed half way.
    vd(&mut b).sel = vec![e];
    b.paint();
    let (a, z) = (pant(&mut b, (450., 320.)), pant(&mut b, (460., 330.)));
    b.app.press(a.0, a.1, Mods::default(), 1);
    b.app.move_to(z.0, z.1);
    b.app.modifiers(alt);
    b.app.release(z.0, z.1);
    assert!(similar(shape(&mut b, e).bbox, [340., 270., 120., 60.]), "{:?}", shape(&mut b, e).bbox);
    // Dragging with Ctrl leaves a copy.
    vd(&mut b).sel.clear();
    drag_with(&mut b, (150., 150.), (150., 350.), ctrl);
    let c = vd(&mut b).sel[0];
    assert!(c != r && how_many(&mut b) == 4);
    assert!(similar(shape(&mut b, c).bbox, [100., 300., 100., 100.]) && similar(shape(&mut b, r).bbox, [100., 100., 100., 100.]));
    b.key(Key::Char('z'), true);
    assert_eq!(how_many(&mut b), 3);
}

#[test]
fn a_double_click_keeps_the_tool() {
    let mut b = drawing();
    let a = Action::Impress(Op::Drawing(OpD::Herr(5)));
    let z = b.app.areas.iter().find(|z| z.1 == a).unwrap().0;
    for k in 1..=2 {
        b.app.press(z[0] + 5., z[1] + 5., Mods::default(), k);
        b.app.release(z[0] + 5., z[1] + 5.);
    }
    b.paint();
    drag_with(&mut b, (100., 100.), (200., 150.), Mods::default());
    drag_with(&mut b, (300., 100.), (400., 150.), Mods::default());
    assert_eq!((how_many(&mut b), vd(&mut b).tool()), (2, Some(crate::ui::impress::stroke::Herr::Rect)));
    b.key(Key::Esc, false);
    assert!(vd(&mut b).tool().is_none());
    draw_stroke(&mut b, 5, (100., 300.), (200., 400.));
    assert!(vd(&mut b).tool().is_none());
}

#[test]
fn several_shapes_are_sized_and_turned_together() {
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (200., 150.));
    let e = draw_stroke(&mut b, 6, (300., 200.), (400., 300.));
    let l = draw_stroke(&mut b, 1, (100., 300.), (200., 200.));
    vd(&mut b).sel = vec![r, e, l];
    b.paint();
    drag_with(&mut b, (400., 300.), (550., 400.), Mods::default());
    assert!(similar(shape(&mut b, r).bbox, [100., 100., 150., 75.]), "{:?}", shape(&mut b, r).bbox);
    assert!(similar(shape(&mut b, e).bbox, [400., 250., 150., 150.]));
    assert!(similar(shape(&mut b, l).bbox, [100., 250., 150., 150.]));
    // One step to undo.
    b.key(Key::Char('z'), true);
    assert!(similar(shape(&mut b, e).bbox, [300., 200., 100., 100.]));
    // The handle above turns them about the common centre: with Shift, a right angle.
    vd(&mut b).sel = vec![r, e, l];
    b.paint();
    let up = 22. / vd(&mut b).position.k;
    drag_with(&mut b, (250., 100. - up), (480., 201.), Mods { shift: true, ..Default::default() });
    let (fr, fe) = (shape(&mut b, r), shape(&mut b, e));
    assert!((fr.rotation - 90.).abs() < 0.1 && near(center(&fr), (325., 100.), 1.5), "{:?} {}", fr.bbox, fr.rotation);
    assert!(near(center(&fe), (200., 300.), 1.5));
    b.key(Key::Char('z'), true);
    assert_eq!(shape(&mut b, r).rotation, 0.);
    // Tables cannot turn, so there is no such handle; one shape keeps its own.
    vd(&mut b).sel = vec![r];
    b.paint();
    assert!(vd(&mut b).together_grip(0., 0.).is_none());
}

#[test]
fn line_and_area_dialogs() {
    use crate::ui::dialog::Act;
    use presentation::{FillLook, LineLook};
    use crate::ui::impress::stroke::DrawCmd as T;
    let mut b = drawing();
    let run = |b: &mut Bench, c: T| b.app.make(Action::Impress(Op::Drawing(OpD::Tool(c))));
    let r = draw_stroke(&mut b, 5, (100., 100.), (300., 200.));
    let l = draw_stroke(&mut b, 1, (100., 300.), (300., 300.));
    run(&mut b, T::LineDialog);
    b.paint();
    b.app.dialog.as_mut().unwrap().set(12, "3,25");
    b.app.dialog_action(Act::Color(11, Some(0xAA0000)));
    b.app.dialog_action(Act::Choose(16, 4));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(shape(&mut b, l).look.line, Some(LineLook { width: 3.25, color: 0xAA0000, transparency: 0. }));
    assert!(slide(&mut b).contains("<a:tailEnd type=\"oval\""));
    // Of a line and a rectangle, only the transparency: each keeps its colour.
    let before = shape(&mut b, r).look.line.unwrap();
    vd(&mut b).sel = vec![r, l];
    run(&mut b, T::LineDialog);
    b.app.dialog.as_mut().unwrap().set(13, "40");
    b.app.dialog_action(Act::Accept);
    let (lr, ll) = (shape(&mut b, r).look.line.unwrap(), shape(&mut b, l).look.line.unwrap());
    assert_eq!((lr.color, lr.width, ll.color, ll.width), (before.color, before.width, 0xAA0000, 3.25));
    assert!((lr.transparency - 0.4).abs() < 0.01 && (ll.transparency - 0.4).abs() < 0.01);
    b.key(Key::Char('z'), true);
    assert_eq!(shape(&mut b, r).look.line.unwrap().transparency, 0.);
    // The area: a gradient, and a number that cannot be.
    vd(&mut b).sel = vec![r];
    run(&mut b, T::AreaDialog);
    b.app.dialog_action(Act::Choose(20, 2));
    b.app.dialog_action(Act::Color(11, Some(0x112233)));
    b.app.dialog_action(Act::Color(21, Some(0x445566)));
    b.app.dialog.as_mut().unwrap().set(23, "mucho");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_some());
    b.app.dialog.as_mut().unwrap().set(23, "30");
    b.app.dialog_action(Act::Accept);
    assert_eq!(shape(&mut b, r).look.fill, FillLook::Gradient { from: 0x112233, to: 0x445566, angle: 30., radial: false });
    // Opened and accepted without touching anything: nothing to undo.
    let s = slide(&mut b);
    run(&mut b, T::AreaDialog);
    b.app.dialog_action(Act::Accept);
    run(&mut b, T::LineDialog);
    b.app.dialog_action(Act::Accept);
    assert_eq!(slide(&mut b), s);
    // A line has no area.
    vd(&mut b).sel = vec![l];
    run(&mut b, T::AreaDialog);
    assert!(b.app.dialog.is_none());
}
