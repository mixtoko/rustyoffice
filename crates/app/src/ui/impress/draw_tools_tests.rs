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
fn a_dimension_line_goes_beside_the_shape_it_touches() {
    use crate::ui::impress::stroke::DrawCmd as T;
    let mut b = drawing();
    let r = vd(&mut b).editor.as_mut().unwrap().insert_shape(0, 0, [100., 200., 200., 120.]).unwrap();
    b.paint();
    let away = |b: &mut Bench, from, until| {
        b.app.make(Action::Impress(Op::Drawing(OpD::Tool(T::MeasureTool))));
        drag_with(b, from, until, Mods::default());
        let id = vd(b).sel[0];
        assert_ne!(id, r);
        shape(b, id).measure.unwrap().distance.round()
    };
    // Whichever way each side is gone along, outside; with nothing there, above.
    for (from, until, d) in [((100., 200.), (300., 200.), 23.), ((300., 200.), (100., 200.), -23.), ((100., 320.), (300., 320.), -23.), ((300., 320.), (100., 320.), 23.), ((100., 200.), (100., 320.), -23.), ((300., 200.), (300., 320.), 23.), ((100., 500.), (300., 500.), 23.)] {
        assert_eq!(away(&mut b, from, until), d, "{from:?} {until:?}");
    }
}

#[test]
fn a_dimension_line_and_the_finish_of_a_line() {
    use crate::ui::dialog::Act;
    use crate::ui::impress::stroke::DrawCmd as T;
    use ooxml::drawing_scale::{MeasurePlace, Unit};
    let mut b = drawing();
    let run = |b: &mut Bench, c: T| b.app.make(Action::Impress(Op::Drawing(OpD::Tool(c))));
    run(&mut b, T::MeasureTool);
    drag_with(&mut b, (100., 300.), (300., 300.), Mods::default());
    let id = vd(&mut b).sel[0];
    run(&mut b, T::MeasureDialog);
    b.paint();
    b.app.dialog.as_mut().unwrap().set(14, "1");
    b.app.dialog_action(Act::Choose(10, 0));
    b.app.dialog_action(Act::Choose(12, 1));
    b.app.dialog_action(Act::Choose(13, 2));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    let m = shape(&mut b, id).measure.unwrap();
    assert_eq!((m.decimals, m.unit, m.place, m.show_unit), (0, Some(Unit::Mm), MeasurePlace::Below, true));
    // It is taken where it is seen, not over what it measures.
    let f = shape(&mut b, id);
    assert!(crate::ui::impress::mouse::over(&f, 200., 300. - 28.3, 3.) && !crate::ui::impress::mouse::over(&f, 200., 300., 3.));
    b.key(Key::Char('z'), true);
    assert_eq!(shape(&mut b, id).measure.map(|m| (m.decimals, m.unit, m.distance.round())), Some((2, None, 23.)), "8 mm away, as in LibreOffice");
    // Of the line itself: its ends, its corners and a smaller head.
    vd(&mut b).sel = vec![id];
    run(&mut b, T::LineDialog);
    b.paint();
    b.app.dialog_action(Act::Choose(18, 0));
    b.app.dialog_action(Act::Choose(19, 1));
    b.app.dialog_action(Act::Choose(20, 1));
    b.app.dialog_action(Act::Accept);
    let x = slide(&mut b);
    assert!(x.contains(" cap=\"rnd\"") && x.contains("<a:round/>") && x.contains("<a:tailEnd type=\"triangle\" w=\"sm\" len=\"sm\"/>") && x.contains("<a:headEnd type=\"triangle\" w=\"lg\" len=\"lg\"/>"), "{x}");
}

#[test]
fn line_and_area_dialogs() {
    use crate::ui::dialog::Act;
    use presentation::{FillLook, Gradient, LineLook, Spread};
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
    b.app.dialog_action(Act::Color(40, Some(0x112233)));
    b.app.dialog_action(Act::Color(41, Some(0x445566)));
    b.paint();
    b.app.dialog.as_mut().unwrap().set(23, "mucho");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_some());
    b.app.dialog.as_mut().unwrap().set(23, "30");
    b.app.dialog_action(Act::Accept);
    assert_eq!(shape(&mut b, r).look.fill, FillLook::Gradient(Gradient { angle: 30., ..Gradient::two(0x112233, 0x445566) }));
    // A third colour in the middle, seen through, moved; and from a corner.
    run(&mut b, T::AreaDialog);
    b.app.dialog_action(Act::Button(29));
    b.app.dialog_action(Act::Color(41, Some(0xFFFFFF)));
    b.app.dialog_action(Act::Choose(22, 3));
    b.paint();
    for (id, s) in [(51, "25"), (61, "50"), (27, "0"), (28, "100")] {
        b.app.dialog.as_mut().unwrap().set(id, s);
    }
    b.app.dialog_action(Act::Accept);
    let FillLook::Gradient(g) = shape(&mut b, r).look.fill else { panic!() };
    assert_eq!((g.spread, g.focus, &g.stops[..]), (Spread::Rectangular, [0., 1., 0., 1.], &[(0., 0x112233, 1.), (0.25, 0xFFFFFF, 0.5), (1., 0x445566, 1.)][..]));
    // Points of two colours, and back to the gradient, which is still there to be edited.
    run(&mut b, T::AreaDialog);
    b.app.dialog_action(Act::Button(71));
    assert!(b.app.dialog.as_ref().unwrap().text(51) == "100");
    b.app.dialog_action(Act::Choose(20, 4));
    b.app.dialog_action(Act::Choose(30, 13));
    b.app.dialog_action(Act::Color(26, Some(0x00FF00)));
    b.paint();
    b.app.dialog_action(Act::Accept);
    assert_eq!(shape(&mut b, r).look.fill, FillLook::Pattern { prst: "lgCheck", front: 0x4472C4, back: 0x00FF00 });
    // A picture, chosen from the dialog, in tiles.
    let d = testdir::TempDir::new("area-picture");
    std::fs::create_dir_all(&d).unwrap();
    let file = d.join("dots.png");
    std::fs::write(&file, render::image_write::png_with(&[200; 48], 4, 4, image::ExtendedColorType::Rgb8, image::codecs::png::CompressionType::Fast, image::codecs::png::FilterType::NoFilter).unwrap()).unwrap();
    run(&mut b, T::AreaDialog);
    b.app.dialog_action(Act::Choose(20, 5));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.dialog_action(Act::Button(34));
    let Some(WindowCommand::Image(tab)) = b.app.ask_sound() else { panic!("asks for a picture") };
    assert!(b.app.ask_sound().is_none());
    b.app.slides_image(tab, file.clone());
    b.app.dialog_action(Act::Choose(31, 2));
    b.app.dialog.as_mut().unwrap().set(32, "150");
    b.app.dialog.as_mut().unwrap().set(90, "80");
    b.app.dialog.as_mut().unwrap().set(91, "1");
    b.paint();
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    let place = |b: &mut Bench| vd(b).editor.as_mut().unwrap().picture_place(0, r);
    assert_eq!(place(&mut b), Some(presentation::edit::PicturePlace::Tiled { size: [150., 80.], corner: 0, moved: [360_000. / 12_700., 0.] }));
    run(&mut b, T::AreaDialog);
    b.app.dialog_action(Act::Choose(31, 1));
    b.app.dialog_action(Act::Accept);
    assert_eq!(place(&mut b), Some(presentation::edit::PicturePlace::Covering));
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    assert!(place(&mut b).is_none());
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

#[test]
fn export_as_a_picture() {
    use crate::ui::dialog::Act;
    use crate::ui::impress::stroke::DrawCmd as T;
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (200., 200.));
    let id = b.app.tabs[0].id;
    let d = testdir::TempDir::new("drawing-picture");
    std::fs::create_dir_all(&d).unwrap();
    let open = |b: &mut Bench| b.app.make(Action::Impress(Op::Drawing(OpD::Tool(T::ImageDialog))));
    let ask = |b: &mut Bench| {
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let Some(WindowCommand::SaveAs { name, .. }) = b.app.show_command() else { panic!("asks where") };
        assert!(b.app.show_command().is_none());
        name
    };
    // The page as JPG, 400 pixels wide.
    vd(&mut b).sel.clear();
    open(&mut b);
    b.paint();
    b.app.dialog_action(Act::Choose(11, 1));
    b.app.dialog_action(Act::Choose(12, 1));
    b.app.dialog.as_mut().unwrap().set(13, "0");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_some());
    b.app.dialog.as_mut().unwrap().set(13, "400");
    b.paint();
    assert_eq!(ask(&mut b), "Dibujo 1-1.jpg");
    b.app.save_to(id, d.join("a.jpg"));
    let jpg = std::fs::read(d.join("a.jpg")).unwrap();
    assert!(jpg.starts_with(&[0xFF, 0xD8, 0xFF]));
    assert!(image::load_from_memory(&jpg).unwrap().width() == 400);
    // What is chosen, without the paper.
    vd(&mut b).sel = vec![r];
    open(&mut b);
    b.app.dialog_action(Act::Choose(10, 1));
    assert_eq!(ask(&mut b), "Dibujo 1-seleccion.png");
    b.app.save_to(id, d.join("b.png"));
    let im = image::open(d.join("b.png")).unwrap();
    assert!(im.color().has_alpha());
    let im = im.to_rgba8();
    assert_eq!(im.get_pixel(0, 0).0[3], 0);
    assert_eq!(im.get_pixel(im.width() / 2, im.height() / 2).0[3], 255);
    // An export given up is not used by the next save.
    open(&mut b);
    ask(&mut b);
    b.app.export_image(d.join("c.png"));
    assert!(vd(&mut b).extra.export.is_none());
    // All the pages.
    b.app.with_slides(|v, _| v.editor.as_mut().unwrap().duplicate_slides(&[0]).map(|_| ())).unwrap();
    open(&mut b);
    b.app.dialog_action(Act::Choose(10, 1));
    assert_eq!(ask(&mut b), "Dibujo 1-1.png");
    b.app.save_to(id, d.join("d.png"));
    assert!(d.join("d-1.png").exists() && d.join("d-2.png").exists() && !d.join("d.png").exists());
}

#[test]
fn layers_are_renamed_removed_and_drawn_on() {
    use crate::ui::dialog::Act;
    use crate::ui::impress::stroke::DrawCmd as T;
    let mut b = drawing();
    let open = |b: &mut Bench| b.app.make(Action::Impress(Op::Drawing(OpD::Tool(T::LayersDialog))));
    open(&mut b);
    b.paint();
    for n in ["Uno", "Dos"] {
        // One after another, without the mouse.
        b.app.dialog.as_mut().unwrap().set(10, n);
        b.app.key(crate::ui::Key::Enter, crate::ui::Mods::default(), None);
        assert_eq!(b.app.dialog.as_ref().unwrap().text(10), "");
    }
    b.app.dialog_action(Act::Choose(13, 2));
    b.paint();
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none(), "{:?}", b.app.dialog.as_ref().unwrap().note);
    b.paint();
    let r = draw_stroke(&mut b, 5, (100., 100.), (200., 200.));
    let of = |b: &mut Bench| vd(b).editor.as_mut().unwrap().capa_de(0, r);
    assert_eq!(of(&mut b).as_deref(), Some("Dos"));
    assert_eq!(vd(&mut b).layer_status(), "     Capa: Dos");
    // A name that was written and not added goes in all the same.
    open(&mut b);
    b.app.dialog.as_mut().unwrap().set(10, "Cuatro");
    b.app.dialog_action(Act::Accept);
    assert_eq!(vd(&mut b).editor.as_mut().unwrap().layers().len(), 3);
    b.app.make(Action::Undo);
    // Renamed: its shapes and the layer being drawn on go with it. A repeated name does not go in.
    open(&mut b);
    b.app.dialog_action(Act::Choose(14, 1));
    b.app.dialog.as_mut().unwrap().set(15, "Uno");
    b.app.dialog_action(Act::Button(16));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    b.app.dialog.as_mut().unwrap().set(15, "Tres");
    b.app.dialog_action(Act::Button(16));
    b.app.dialog_action(Act::Accept);
    assert_eq!(of(&mut b).as_deref(), Some("Tres"));
    assert_eq!(vd(&mut b).editor.as_ref().unwrap().active_layer.as_deref(), Some("Tres"));
    // Not printed: not in what goes to the PDF.
    open(&mut b);
    b.app.dialog_action(Act::Toggle(20 + 4 + 1));
    b.app.dialog_action(Act::Accept);
    let app = &mut b.app;
    let View::Slides(v) = &mut app.tabs[0].view else { panic!() };
    let (seen, printed) = (v.page(0, &mut app.fonts).unwrap().commands.len(), v.every(false, &mut app.fonts)[0].commands.len());
    assert!(printed < seen, "{printed} {seen}");
    // Moved to another: the dialog stays, says so, and it is done when accepted. The shape is still chosen.
    b.key(Key::Esc, false);
    vd(&mut b).sel = vec![r];
    for (accept, now) in [(false, "Tres"), (true, "Uno")] {
        open(&mut b);
        b.app.dialog_action(Act::Button(20 + 3));
        assert!(b.app.dialog.is_some());
        b.paint();
        b.app.dialog_action(if accept { Act::Accept } else { Act::Cancel });
        assert!(b.app.dialog.is_none());
        assert_eq!((of(&mut b).as_deref(), vd(&mut b).sel.clone()), (Some(now), vec![r]));
    }
    b.key(Key::Char('z'), true);
    assert_eq!(of(&mut b).as_deref(), Some("Tres"));
    // To a locked one it can no longer be chosen; both things are one step.
    vd(&mut b).sel = vec![r];
    open(&mut b);
    b.app.dialog_action(Act::Toggle(20 + 2));
    b.app.dialog_action(Act::Button(20 + 3));
    b.app.dialog_action(Act::Accept);
    assert!(vd(&mut b).sel.is_empty() && of(&mut b).as_deref() == Some("Uno"));
    b.key(Key::Char('z'), true);
    assert!(of(&mut b).as_deref() == Some("Tres") && !vd(&mut b).editor.as_mut().unwrap().layers()[0].locked);
    // Taken away: the shape stays, on the default one. One step.
    open(&mut b);
    b.app.dialog_action(Act::Choose(14, 1));
    b.app.dialog_action(Act::Button(17));
    b.app.dialog_action(Act::Accept);
    assert_eq!(of(&mut b), None);
    b.key(Key::Char('z'), true);
    assert_eq!(of(&mut b).as_deref(), Some("Tres"));
}

#[test]
fn names_order_and_zoom() {
    use crate::ui::dialog::Act;
    use crate::ui::impress::stroke::DrawCmd as T;
    let mut b = drawing();
    let run = |b: &mut Bench, c: T| b.app.make(Action::Impress(Op::Drawing(OpD::Tool(c))));
    let r = draw_stroke(&mut b, 5, (100., 100.), (200., 200.));
    let s = draw_stroke(&mut b, 6, (150., 100.), (250., 200.));
    vd(&mut b).sel = vec![r];
    run(&mut b, T::NamesDialog);
    b.paint();
    b.app.dialog.as_mut().unwrap().set(12, "Una caja");
    b.app.dialog_action(Act::Accept);
    assert!(slide(&mut b).contains("descr=\"Una caja\""));
    vd(&mut b).sel = vec![r, s];
    run(&mut b, T::Reverse);
    b.paint();
    let ids: Vec<u32> = vd(&mut b).sheet.as_ref().unwrap().shapes.iter().map(|f| f.id).collect();
    assert_eq!(ids, [s, r]);
    vd(&mut b).sel = vec![r];
    run(&mut b, T::ZoomSelection);
    b.paint();
    let v = vd(&mut b);
    assert!(v.zoom() > 2.);
    let (p, c) = (v.position, v.shape(r).unwrap().bbox);
    let (x, y) = (p.ox + (c[0] + c[2] / 2.) * p.k, p.oy + (c[1] + c[3] / 2.) * p.k);
    assert!((x - p.canvas[0] - p.canvas[2] / 2.).abs() < 3. && (y - p.canvas[1] - p.canvas[3] / 2.).abs() < 3., "{x} {y} {:?}", p.canvas);
}

#[test]
fn in_front_of_the_one_clicked() {
    let mut b = drawing();
    let v: Vec<u32> = (0..3).map(|k| draw_stroke(&mut b, 5, (100. + 150. * k as f32, 100.), (200. + 150. * k as f32, 200.))).collect();
    let order = |b: &mut Bench| {
        b.paint();
        vd(b).shapes().iter().map(|f| f.id).collect::<Vec<_>>()
    };
    let point = |b: &mut Bench| {
        let p = pant(b, (300., 150.));
        b.app.move_to(p.0, p.1);
        b.app.press(p.0, p.1, Mods::default(), 1);
        b.app.release(p.0, p.1);
    };
    vd(&mut b).sel = vec![v[0]];
    b.app.pick_beside(true);
    point(&mut b);
    assert_eq!(order(&mut b), [v[1], v[0], v[2]]);
    assert_eq!(vd(&mut b).sel, [v[0]]);
    vd(&mut b).sel = vec![v[2]];
    b.app.pick_beside(false);
    b.key(Key::Esc, false);
    assert!(vd(&mut b).extra.beside.is_none() && !vd(&mut b).sel.is_empty());
    b.app.pick_beside(false);
    point(&mut b);
    assert_eq!(order(&mut b), [v[2], v[1], v[0]]);
}

#[test]
fn lines_apart_and_joined_from_the_menu() {
    use crate::ui::impress::curve_edit::CurveCmd;
    let mut b = drawing();
    draw_stroke(&mut b, 5, (100., 100.), (300., 200.));
    b.app.curve_cmd(CurveCmd::Apart);
    assert_eq!((how_many(&mut b), vd(&mut b).sel.len()), (4, 4));
    b.app.curve_cmd(CurveCmd::Together);
    assert_eq!((how_many(&mut b), vd(&mut b).sel.len()), (1, 1));
}

#[test]
fn place_and_size_in_the_status_bar_and_the_step_of_the_grid() {
    use crate::settings::Units;
    let mut b = drawing();
    assert_eq!(vd(&mut b).place_status(), "");
    let r = vd(&mut b).editor.as_mut().unwrap().insert_geometry(0, "x", "rect", [72., 144., 36., 72.]).unwrap();
    vd(&mut b).sel = vec![r];
    b.paint();
    assert_eq!(vd(&mut b).place_status(), "     X 2,54  Y 5,08 cm     1,27 × 2,54 cm");
    vd(&mut b).gesture = Gesture::Move { from: (0., 0.), d: (72., 0.), shift: false, write: None };
    assert!(vd(&mut b).place_status().starts_with("     X 5,08"));
    vd(&mut b).gesture = Gesture::Nothing;
    {
        let _inches = units::pretend(Units::Inches);
        assert_eq!(vd(&mut b).place_status(), "     X 1  Y 2 in     0,5 × 1 in");
        assert_eq!(objects::cm(36.), "0,5");
        assert!(units::label("Ancho (cm)").ends_with("(in)"));
    }
    // A turned line measures what is seen of it, and says no turn.
    let l = vd(&mut b).editor.as_mut().unwrap().insert_geometry(0, "x", "line", [72., 144., 36., 72.]).unwrap();
    vd(&mut b).editor.as_mut().unwrap().rotate_shapes(0, &[(l, [72., 144., 36., 72.], 90.)]).unwrap();
    vd(&mut b).sel = vec![l];
    b.paint();
    assert!(vd(&mut b).shape(l).unwrap().line);
    assert_eq!(vd(&mut b).place_status(), "     X 1,9  Y 5,72 cm     2,54 × 1,27 cm");
    // A grid of a centimetre: what is drawn falls on it.
    b.app.open_grid_step();
    b.app.dialog.as_mut().unwrap().set(10, "1");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none() && vd(&mut b).grid());
    let cm = 72. / 2.54;
    assert!((units::grid_step() - cm).abs() < 0.01);
    let r = draw_stroke(&mut b, 5, (100., 100.), (300., 200.));
    let c = shape(&mut b, r).bbox;
    assert!(c.iter().all(|v| (v / cm - (v / cm).round()).abs() < 0.01), "{c:?}");
    units::forget();
}

#[test]
fn dashes_are_drawn_as_they_are() {
    use render::Dash;
    let mut b = drawing();
    let r = vd(&mut b).editor.as_mut().unwrap().insert_line(0, (50., 50.), (400., 60.), ["none"; 2], [None, None]).unwrap();
    for (name, dash) in [("dashDot", Dash::Pattern(&[4, 3, 1, 3])), ("lgDash", Dash::Pattern(&[8, 3])), ("dash", Dash::Dashed), ("sysDot", Dash::Points)] {
        vd(&mut b).editor.as_mut().unwrap().set_line(0, &[r], Some(2.), Some(name)).unwrap();
        b.paint();
        let page = vd(&mut b).editor.as_mut().unwrap().page(0, &mut Fonts::default()).unwrap();
        assert!(page.commands.iter().any(|c| matches!(c, Command::Figure(f) if f.stroke.as_ref().is_some_and(|s| s.dash == dash))), "{name}");
    }
}

#[test]
fn a_dash_of_its_own() {
    use crate::ui::dialog::Act;
    use crate::ui::impress::stroke::DrawCmd as T;
    use render::Dash;
    let mut b = drawing();
    let l = draw_stroke(&mut b, 1, (100., 300.), (300., 300.));
    let open = |b: &mut Bench| {
        b.app.make(Action::Impress(Op::Drawing(OpD::Tool(T::LineDialog))));
        b.paint();
    };
    let dashes = |b: &mut Bench| {
        let page = vd(b).editor.as_mut().unwrap().page(0, &mut Fonts::default()).unwrap();
        page.commands.iter().find_map(|c| if let Command::Figure(f) = c { f.stroke.map(|s| s.dash) } else { None })
    };
    open(&mut b);
    b.app.dialog_action(Act::Choose(14, 5));
    b.paint();
    b.app.dialog.as_mut().unwrap().set(21, "6");
    b.app.dialog.as_mut().unwrap().set(22, "0");
    b.app.dialog_action(Act::Accept);
    // Without a gap there would be no dashes.
    assert!(b.app.dialog.is_some());
    b.app.dialog.as_mut().unwrap().set(22, "2,5");
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    assert!(slide(&mut b).contains("<a:custDash><a:ds d=\"600000\" sp=\"250000\"/></a:custDash>"));
    assert_eq!(dashes(&mut b), Some(Dash::Own(600, 250)));
    // It is still there when only something else changes, and one with a name takes its place.
    let id = vd(&mut b).editor.as_mut().unwrap().line_own_dash(0, l);
    assert_eq!(id, Some((600, 250)));
    open(&mut b);
    assert_eq!(b.app.dialog.as_ref().unwrap().text(21), "6");
    b.app.dialog.as_mut().unwrap().set(12, "3");
    b.app.dialog_action(Act::Accept);
    assert_eq!(dashes(&mut b), Some(Dash::Own(600, 250)));
    open(&mut b);
    b.app.dialog_action(Act::Choose(14, 2));
    b.app.dialog_action(Act::Accept);
    assert!(!slide(&mut b).contains("custDash"));
    b.key(Key::Char('z'), true);
    assert_eq!(dashes(&mut b), Some(Dash::Own(600, 250)));
}

#[test]
fn the_area_dialog_leaves_a_picture_as_it_is() {
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (300., 200.));
    let png = crate::clip::encode_png(&image::RgbaImage::new(2, 2)).unwrap();
    vd(&mut b).editor.as_mut().unwrap().set_picture_fill(0, &[r], png, "png".into()).unwrap();
    b.paint();
    vd(&mut b).sel = vec![r];
    b.app.drawing_op(OpD::Tool(DrawCmd::AreaDialog));
    b.paint();
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    assert!(slide(&mut b).contains("blipFill"));
}

#[test]
fn arrange_offers_only_what_can_be_done() {
    let mut b = drawing();
    let mut off = |sel: Vec<u32>| {
        vd(&mut b).sel = sel;
        b.app.make(Action::Impress(super::Op::ArrangeMenu));
        b.paint();
        let Some(bar::Menu { what: bar::List::Options(v), .. }) = b.app.menu.take() else { panic!() };
        v.into_iter().filter(|c| c.order.is_some() && !c.off).map(|c| c.text).collect::<Vec<_>>()
    };
    assert_eq!(off(vec![]), ["Curvas y puntos…"]);
    b.paint();
    let r = draw_stroke(&mut b, 5, (100., 100.), (300., 200.));
    let mut off = |sel: Vec<u32>| {
        vd(&mut b).sel = sel;
        b.app.make(Action::Impress(super::Op::ArrangeMenu));
        b.key(Key::Down, false);
        let Some(bar::Menu { what: bar::List::Options(v), which, .. }) = b.app.menu.take() else { panic!() };
        assert_eq!(which, Some(0));
        v.into_iter().filter(|c| c.off).map(|c| c.text).collect::<Vec<_>>()
    };
    assert_eq!(off(vec![r]), ["Agrupar", "Desagrupar", "Entrar en el grupo", "Salir del grupo"]);
}

#[test]
fn a_connector_is_written_on_and_the_drawing_has_a_scale() {
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (200., 150.));
    let s = draw_stroke(&mut b, 5, (100., 300.), (200., 350.));
    let u = |shape, position| Some(presentation::edit::Union { shape, position });
    let c = vd(&mut b).editor.as_mut().unwrap().insertar_conector(0, (150., 150.), (150., 300.), ["none", "triangle"], [u(r, 2), u(s, 0)], Default::default()).unwrap();
    vd(&mut b).touched();
    b.paint();
    vd(&mut b).sel = vec![c];
    b.type_text("Sí");
    b.key(Key::Esc, false);
    b.paint();
    let f = shape(&mut b, c);
    assert!(f.line && f.text.is_some() && slide(&mut b).contains(">Sí<"), "written on it");
    assert_eq!(vd(&mut b).editor.as_mut().unwrap().joins(0, c), [u(r, 2), u(s, 0)]);
    // One click on the line only chooses it.
    let p = pant(&mut b, (150., 200.));
    for _ in 0..2 {
        b.app.press(p.0, p.1, Mods::default(), 1);
        b.app.release(p.0, p.1);
        b.paint();
        assert!(vd(&mut b).text.is_none() && vd(&mut b).sel == [c]);
    }
    // The scale is in the page dialog, and undone with it.
    b.app.make(Action::Impress(Op::Drawing(OpD::Tool(super::super::stroke::DrawCmd::PageDialog))));
    b.app.dialog.as_mut().unwrap().set(17, "x");
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_some());
    b.app.dialog.as_mut().unwrap().set(17, "100");
    b.app.dialog_action(super::super::dialog::Act::Choose(18, 2));
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    b.paint();
    vd(&mut b).sel = vec![r];
    assert_eq!(vd(&mut b).place_status(), "     X 3,53  Y 3,53 m     3,53 × 1,76 m     1:100");
    b.key(Key::Char('z'), true);
    assert!(vd(&mut b).place_status().ends_with("cm"));
}

#[test]
fn margins_are_seen_and_kept() {
    let mut b = drawing();
    let open = |b: &mut Bench| b.app.make(Action::Impress(Op::Drawing(OpD::Tool(super::super::stroke::DrawCmd::PageDialog))));
    open(&mut b);
    // Without room for anything, or not a number: it stays open.
    for (id, t) in [(19, "90"), (19, "x")] {
        b.app.dialog.as_mut().unwrap().set(id, t);
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_some(), "{t}");
    }
    for (id, t) in [(19, "2"), (20, "1,5"), (21, "1"), (22, "0")] {
        b.app.dialog.as_mut().unwrap().set(id, t);
    }
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_none());
    b.paint();
    let of = |b: &mut Bench| vd(b).editor.as_mut().unwrap().margins().map(|m| (m / 72. * 254.).round() as i32);
    assert_eq!(of(&mut b), [200, 150, 100, 0]);
    let bytes = b.app.tabs[b.app.current].bytes().unwrap();
    let odg = odf::slides::from_pptx_drawing(&bytes).unwrap().bytes;
    let e = presentation::edit::Editor::new(odf::slides::to_pptx(&odg).unwrap().bytes).unwrap();
    assert_eq!(e.margins().map(|m| (m / 72. * 254.).round() as i32), [200, 150, 100, 0]);
    b.key(Key::Char('z'), true);
    assert_eq!(of(&mut b), [0; 4]);
}

#[test]
fn the_right_button_ungroups_only_a_group() {
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (300., 200.));
    let q = draw_stroke(&mut b, 5, (320., 100.), (400., 200.));
    let groups = |b: &mut Bench, sel: Vec<u32>| {
        vd(b).sel = sel;
        b.paint();
        let v = vd(b);
        let s = v.shape(v.sel[0]).unwrap().bbox;
        let (x, y) = v.to_screen(None, (s[0] + 20., s[1] + 20.));
        b.app.right_click(x, y);
        let Some(bar::Menu { what: bar::List::Options(v), .. }) = b.app.menu.take() else { panic!() };
        v.into_iter().map(|c| c.text).filter(|t| t.contains("grupar")).collect::<Vec<_>>()
    };
    assert!(groups(&mut b, vec![r]).is_empty(), "a shape on its own");
    assert_eq!(groups(&mut b, vec![r, q]), ["Agrupar"]);
    b.app.make(Action::Impress(super::Op::Group));
    let g = vd(&mut b).sel.clone();
    assert_eq!(groups(&mut b, g), ["Desagrupar"]);
}

#[test]
fn shapes_are_grouped_with_the_keyboard() {
    let mut b = drawing();
    draw_stroke(&mut b, 5, (100., 100.), (300., 200.));
    draw_stroke(&mut b, 5, (320., 100.), (400., 200.));
    let mut press = |alt, n| {
        b.key(Key::Char('a'), true);
        b.app.key(Key::Char('G'), Mods { ctrl: true, shift: true, alt }, None);
        assert_eq!(vd(&mut b).sel.len(), n);
    };
    press(false, 1);
    press(true, 2);
}
#[test]
fn a_tooltip_says_its_shortcut_once() {
    let mut b = drawing();
    for kind in [crate::ui::menus::Kind::Impress, crate::ui::menus::Kind::Draw] {
        for (name, _, a) in crate::ui::menus::named_orders(kind) {
            let (tip, keys) = (crate::ui::access::tooltip(a), b.app.keys_of(a));
            assert!(keys.is_empty() || !tip.contains(&format!("({keys})")), "{name}: {tip} ({keys})");
        }
    }
    b.app.new_presentation();
    b.paint();
    assert_eq!((crate::ui::access::tooltip(Action::Impress(super::Op::NewSlideMenu)), b.app.keys_of(Action::Impress(super::Op::NewSlideMenu))), ("Diapositiva nueva", "Ctrl+M"));
}

/// The panel offers the sizes of the Page dialog, for the page in view and leaving its shapes as they are.
#[test]
fn the_panel_knows_the_paper() {
    use crate::ui::dialog::Act;
    let mut b = drawing();
    let r = draw_stroke(&mut b, 5, (100., 100.), (200., 200.));
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        e.duplicate_slides(&[0])?;
        e.set_page_size(&[0], 594. * 72. / 25.4, 841. * 72. / 25.4)
    }).unwrap();
    vd(&mut b).go_to(0).unwrap();
    let was = vd(&mut b).editor.as_mut().unwrap().size_of(1);
    let boxed = |b: &mut Bench| { b.paint(); vd(b).shape(r).unwrap().bbox };
    let place = boxed(&mut b);
    let (at, names) = b.app.slide_sizes();
    assert_eq!(names.get(at), Some(&"A1"));
    b.app.open_slide_properties();
    let a3 = names.iter().position(|n| *n == "A3").unwrap() as u16;
    b.app.dialog_action(Act::Choose(11, a3));
    b.app.dialog_action(Act::Accept);
    assert!(b.app.dialog.is_none());
    let e = vd(&mut b).editor.as_mut().unwrap();
    let (w, h) = e.size_of(0);
    assert!((w - 841.9).abs() < 1. && (h - 1190.6).abs() < 1., "{w} {h}");
    assert_eq!(e.size_of(1), was, "the other page keeps its own");
    assert_eq!(boxed(&mut b), place);
}
