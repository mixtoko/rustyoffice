use super::*;
use crate::ui::tests::Bench;

fn bench(drawing: bool) -> Bench {
    let mut b = Bench::new();
    if drawing {
        b.app.new_drawing();
    } else {
        b.app.new_presentation();
        b.paint();
        b.app.impress_op(Op::New(5));
    }
    b.app.prepare_slides().unwrap();
    b.paint();
    b
}
fn v(b: &mut Bench) -> &mut SlidesView {
    b.app.slides().expect("slides")
}
fn at(b: &mut Bench, p: (f32, f32)) -> (f32, f32) {
    let s = v(b).position;
    (s.ox + p.0 * s.k, s.oy + p.1 * s.k)
}
fn drag(b: &mut Bench, a: (f32, f32), z: (f32, f32), m: Mods) {
    let (a, z) = (at(b, a), at(b, z));
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, m, 1);
    for k in 1..=4 {
        let t = k as f32 / 4.;
        b.app.move_to(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
        b.paint();
    }
    b.app.release(z.0, z.1);
    b.paint();
}
fn click(b: &mut Bench, p: (f32, f32), times: u32) {
    let p = at(b, p);
    b.app.move_to(p.0, p.1);
    b.app.press(p.0, p.1, Mods::default(), times);
    b.app.release(p.0, p.1);
    b.paint();
}
fn order(b: &mut Bench, c: CurveCmd) {
    b.app.make(curve(c));
    b.paint();
}
fn shape(b: &mut Bench) -> Curve {
    let (i, id) = (v(b).current, v(b).sel[0]);
    v(b).editor.as_mut().unwrap().curve(i, id).unwrap()
}
fn insert(b: &mut Bench, prst: &str, c: [f32; 4]) -> u32 {
    let id = b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insert_geometry(v.current, "x", prst, c)).unwrap();
    b.paint();
    id
}
fn near(a: Pt, b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1. && (a.1 - b.1).abs() < 1.
}

#[test]
fn drawing_curves_polygons_and_polylines() {
    for drawing in [true, false] {
        let mut b = bench(drawing);
        // A curve: a click, a drag that pulls the handles, and a double click to end.
        order(&mut b, CurveCmd::Pen(0));
        click(&mut b, (100., 300.), 1);
        drag(&mut b, (200., 200.), (240., 200.), Mods::default());
        click(&mut b, (300., 300.), 1);
        click(&mut b, (300., 300.), 2);
        assert!(v(&mut b).extra.curves.pen.is_none());
        let c = shape(&mut b);
        assert_eq!((c.contours.len(), c.len(), c.contours[0].closed), (1, 3, false));
        let n = c.contours[0].nodes[1];
        assert!(n.kind() == NodeKind::Symmetric && near(n.after, (240., 200.)) && near(n.before, (160., 200.)), "{n:?}");
        // One step to undo.
        b.app.make(Action::Undo);
        assert!(v(&mut b).sel.is_empty() || b.app.slides().unwrap().editor.as_mut().unwrap().curve(0, 9999).is_none());
        // A polygon closes by itself; a polyline, on its first point.
        order(&mut b, CurveCmd::Pen(1));
        for p in [(100., 100.), (200., 100.), (200., 200.)] {
            click(&mut b, p, 1);
        }
        b.app.key(Key::Enter, Mods::default(), None);
        assert!(shape(&mut b).contours[0].closed && shape(&mut b).len() == 3);
        order(&mut b, CurveCmd::Pen(2));
        for p in [(300., 100.), (400., 100.), (400., 200.), (300., 200.)] {
            click(&mut b, p, 1);
        }
        b.app.key(Key::Backspace, Mods::default(), None);
        click(&mut b, (300., 100.), 1);
        assert!(shape(&mut b).contours[0].closed && shape(&mut b).len() == 3);
        // Esc drops what was being drawn.
        order(&mut b, CurveCmd::Pen(0));
        click(&mut b, (100., 300.), 1);
        b.app.key(Key::Esc, Mods::default(), None);
        assert!(v(&mut b).extra.curves.pen.is_none());
    }
}

#[test]
fn a_curve_goes_smoothly_through_the_points_clicked() {
    let points = [(100., 300.), (200., 200.), (300., 250.), (400., 100.)];
    let mut b = bench(true);
    order(&mut b, CurveCmd::Pen(0));
    for p in points {
        click(&mut b, p, 1);
    }
    b.app.key(Key::Enter, Mods::default(), None);
    let c = shape(&mut b);
    let n = &c.contours[0].nodes;
    assert!(n.len() == 4 && points.iter().zip(n).all(|(p, n)| near(n.p, (p.0 as f64, p.1 as f64))), "{n:?}");
    assert!(n[1..3].iter().all(|n| n.kind() == NodeKind::Smooth && n.before != n.p && n.after != n.p), "{n:?}");
    // The lines of a polyline are straight.
    order(&mut b, CurveCmd::Pen(2));
    for p in points {
        click(&mut b, p, 1);
    }
    b.app.key(Key::Enter, Mods::default(), None);
    assert!(shape(&mut b).contours[0].nodes.iter().all(|n| n.kind() == NodeKind::Corner));
}

#[test]
fn dragging_draws_the_first_side_of_straight_lines() {
    let mut b = bench(true);
    order(&mut b, CurveCmd::Pen(2));
    drag(&mut b, (100., 100.), (200., 100.), Mods::default());
    click(&mut b, (200., 200.), 1);
    b.app.key(Key::Enter, Mods::default(), None);
    b.paint();
    let c = shape(&mut b);
    assert_eq!(c.contours[0].nodes.len(), 3, "{c:?}");
    assert!(!c.contours[0].closed && near(c.contours[0].nodes[1].p, (200., 100.)));
}

#[test]
fn a_curve_is_not_taken_to_another_slide() {
    let mut b = bench(false);
    order(&mut b, CurveCmd::Pen(0));
    b.app.make(Action::Impress(super::Op::Duplicate));
    assert_eq!((v(&mut b).extra.curves.pen.is_none(), v(&mut b).current, b.app.tabs[0].note.clone()), (true, 2, None));
    // Going to another slide keeps the tool, without the points.
    order(&mut b, CurveCmd::Pen(2));
    click(&mut b, (100., 100.), 1);
    v(&mut b).go_to(0).unwrap();
    b.paint();
    for p in [(300., 100.), (400., 100.)] {
        click(&mut b, p, 1);
    }
    b.app.key(Key::Enter, Mods::default(), None);
    assert_eq!(shape(&mut b).len(), 2);
}

#[test]
fn points_of_a_shape() {
    let mut b = bench(true);
    insert(&mut b, "rect", [100., 100., 200., 100.]);
    click(&mut b, (200., 150.), 1);
    b.app.key(Key::F8, Mods::default(), None);
    b.paint();
    assert!(v(&mut b).editing_points());
    // Moving a corner turns the rectangle into a curve, in one step.
    drag(&mut b, (300., 200.), (350., 260.), Mods::default());
    let c = shape(&mut b);
    assert!(near(c.contours[0].nodes[2].p, (350., 260.)) && near(c.contours[0].nodes[0].p, (100., 100.)), "{c:?}");
    b.app.make(Action::Undo);
    b.paint();
    assert!(v(&mut b).editing_points() && near(shape(&mut b).contours[0].nodes[2].p, (300., 200.)));
    // Double click on a side adds a point there; it can be made smooth and its handle moved.
    click(&mut b, (200., 100.), 2);
    assert_eq!(shape(&mut b).len(), 5);
    order(&mut b, CurveCmd::Kind(1));
    let n = shape(&mut b).contours[0].nodes[1];
    assert_eq!(n.kind(), NodeKind::Smooth);
    drag(&mut b, (n.after.0 as f32, n.after.1 as f32), (230., 60.), Mods::default());
    let n = shape(&mut b).contours[0].nodes[1];
    assert!(near(n.after, (230., 60.)) && n.kind() != NodeKind::Corner && n.before.1 > 100., "{n:?}");
    // The right-click menu, and deleting.
    let p = at(&mut b, (n.p.0 as f32, n.p.1 as f32));
    b.app.right_click(p.0, p.1);
    let Some(bar::Menu { what: bar::List::Options(o), .. }) = &b.app.menu else { panic!("no menu") };
    assert!(o.iter().any(|o| o.text == "✓ Punto suave") && o.iter().any(|o| o.text == "Abrir la curva aquí"), "{:?}", o.iter().map(|o| &o.text).collect::<Vec<_>>());
    b.app.menu = None;
    order(&mut b, CurveCmd::Open);
    assert!(!shape(&mut b).contours[0].closed);
    order(&mut b, CurveCmd::Close);
    assert!(shape(&mut b).contours[0].closed && shape(&mut b).len() == 5);
    b.app.key(Key::Tab, Mods::default(), None);
    b.app.key(Key::Delete, Mods::default(), None);
    b.paint();
    assert_eq!(shape(&mut b).len(), 4);
    // Letters do not write in the shape; Esc leaves.
    b.app.key(Key::Char('x'), Mods::default(), Some("x"));
    assert!(v(&mut b).text.is_none());
    b.app.key(Key::Esc, Mods::default(), None);
    assert!(!v(&mut b).editing_points() && v(&mut b).sel.len() == 1);
    // All the points gone, the shape too.
    order(&mut b, CurveCmd::Points);
    b.app.key(Key::Char('a'), Mods { ctrl: true, ..Mods::default() }, None);
    b.app.key(Key::Delete, Mods::default(), None);
    b.paint();
    assert!(v(&mut b).shapes().is_empty() && !v(&mut b).editing_points());
}

/// Also in a shape that is turned, or in a group that is: the point goes to the mouse, the others stay where they are
/// seen, and undoing it leaves the shape as it was.
#[test]
fn points_of_what_is_turned() {
    for (prst, turn, grouped) in [("star5", 0., false), ("star5", 40., false), ("wave", 130., false), ("rect", 250., true), ("wave", 0., true), ("rightArrow", 90., true)] {
        let mut b = bench(true);
        let id = insert(&mut b, prst, [200., 150., 200., 120.]);
        b.app.with_slides(|v, _| {
            let e = v.editor.as_mut().unwrap();
            e.rotate_shapes(0, &[(id, [200., 150., 200., 120.], turn)])?;
            if grouped {
                let other = e.insert_shape(0, 0, [450., 300., 60., 60.])?;
                let g = e.group_shapes(0, &[(id, [200., 150., 200., 120.]), (other, [450., 300., 60., 60.])])?;
                e.rotate_shapes(0, &[(g, [200., 150., 310., 210.], 30.)])?;
                v.sel = vec![g];
            }
            Ok(())
        });
        b.paint();
        if grouped {
            b.app.make(Action::Impress(Op::Extra(OpX::Obj(OpO::EnterGroup))));
            b.paint();
        }
        v(&mut b).sel = vec![id];
        order(&mut b, CurveCmd::Points);
        assert!(v(&mut b).editing_points(), "{prst}");
        let nodes = |b: &mut Bench| -> Vec<(f32, f32)> { shape(b).contours.iter().flat_map(|c| &c.nodes).map(|n| (n.p.0 as f32, n.p.1 as f32)).collect() };
        for k in 0..nodes(&mut b).len().min(6) {
            let was = nodes(&mut b);
            let box0 = v(&mut b).shape(id).unwrap().bbox;
            let to = (was[k].0 + 25., was[k].1 - 35.);
            drag(&mut b, was[k], to, Mods::default());
            let now = nodes(&mut b);
            let say = format!("{prst} {turn} {grouped}, point {k}");
            assert_eq!(now.len(), was.len(), "{say}");
            for (i, (a, z)) in was.iter().zip(&now).enumerate() {
                let should = if i == k { to } else { *a };
                // Two may be in the same place, the first and the last.
                let same = (a.0 - was[k].0).hypot(a.1 - was[k].1) < 1.;
                assert!((should.0 - z.0).hypot(should.1 - z.1) < 1. || same, "{say}: {i} was {a:?}, is {z:?}, should be {should:?}");
            }
            b.app.make(Action::Undo);
            b.paint();
            let back = v(&mut b).shape(id).unwrap().bbox;
            assert!(back.iter().zip(box0).all(|(a, z)| (a - z).abs() < 0.1), "{say} undone: {box0:?} {back:?}");
            assert!(nodes(&mut b).iter().zip(&was).all(|(a, z)| (a.0 - z.0).hypot(a.1 - z.1) < 0.2), "{say} undone");
        }
    }
}
#[test]
fn a_frame_takes_points_and_a_click_outside_leaves() {
    let mut b = bench(true);
    let id = insert(&mut b, "rect", [100., 100., 200., 100.]);
    v(&mut b).sel = vec![id];
    order(&mut b, CurveCmd::Points);
    drag(&mut b, (80., 80.), (320., 120.), Mods::default());
    assert_eq!(v(&mut b).extra.curves.points.as_ref().unwrap().sel, [(0, 0), (0, 1)]);
    b.app.key(Key::Down, Mods::default(), None);
    assert!(near(shape(&mut b).contours[0].nodes[1].p, (300., 100. + 72. / 25.4)));
    click(&mut b, (500., 400.), 1);
    assert!(v(&mut b).editing_points());
    click(&mut b, (500., 400.), 1);
    assert!(!v(&mut b).editing_points() && v(&mut b).sel.is_empty());
}

#[test]
fn combining_and_same_size_from_the_menus() {
    for drawing in [true, false] {
        let mut b = bench(drawing);
        let x = insert(&mut b, "rect", [100., 100., 200., 100.]);
        let y = insert(&mut b, "ellipse", [250., 120., 100., 60.]);
        let z = v(&mut b).shapes().len();
        v(&mut b).sel = vec![x, y];
        order(&mut b, CurveCmd::SameSize(false, true));
        assert_eq!(v(&mut b).shape(y).unwrap().bbox, [250., 100., 100., 100.]);
        order(&mut b, CurveCmd::Combine(1));
        assert_eq!((v(&mut b).shapes().len(), v(&mut b).sel.clone()), (z - 1, vec![x]));
        assert!(shape(&mut b).contours[0].nodes.iter().any(|n| n.kind() == NodeKind::Symmetric || n.after != n.p));
        order(&mut b, CurveCmd::Combine(0));
        assert!(b.app.tabs[b.app.current].note.is_some());
    }
}

#[test]
fn shapes_in_pieces() {
    for drawing in [true, false] {
        let mut b = bench(drawing);
        let i = v(&mut b).current;
        let ids: Vec<u32> = [("rect", 100.), ("ellipse", 150.)].map(|(p, x)| b.app.with_slides(|v, _| v.editor.as_mut().unwrap().insert_geometry(i, "x", p, [x, 100., 100., 100.])).unwrap()).to_vec();
        b.paint();
        let n = v(&mut b).shapes().len();
        v(&mut b).sel = vec![];
        assert_eq!(b.app.menu_with(curve(CurveCmd::Fragment)), None, "nothing chosen");
        v(&mut b).sel = ids.clone();
        assert!(b.app.menu_with(curve(CurveCmd::Fragment)).is_some());
        order(&mut b, CurveCmd::Fragment);
        assert_eq!((v(&mut b).shapes().len(), v(&mut b).sel.len()), (n + 1, 3), "{drawing}");
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(v(&mut b).shapes().len(), n);
        v(&mut b).sel = ids[..1].to_vec();
        order(&mut b, CurveCmd::Fragment);
        assert!(b.app.tabs[b.app.current].note.is_some());
    }
}

/// A page with an open curve, a turned heart as a curve, and a shape with a hole.
fn sample(b: &mut Bench) -> Vec<u8> {
    b.app
        .with_slides(|v, _| {
            let i = v.current;
            let e = v.editor.as_mut().unwrap();
            let n = |p: Pt, h: Pt| Node { p, before: (p.0 - h.0, p.1 - h.1), after: (p.0 + h.0, p.1 + h.1) };
            e.insert_curve(i, &Curve { contours: vec![Contour { nodes: vec![Node::corner((60., 200.)), n((160., 80.), (50., 0.)), n((260., 200.), (20., 60.)), Node::corner((330., 90.))], closed: false, part: 0 }], parts: vec![(false, true)] })?;
            let h = e.insert_geometry(i, "Corazon", "heart", [380., 60., 150., 140.])?;
            e.rotate_shapes(i, &[(h, [380., 60., 150., 140.], 30.)])?;
            e.to_curves(i, &[h])?;
            let r = e.insert_geometry(i, "Placa", "roundRect", [80., 260., 260., 180.])?;
            let c = e.insert_geometry(i, "Hueco", "ellipse", [140., 290., 100., 100.])?;
            let d = e.insert_geometry(i, "Saliente", "ellipse", [290., 300., 120., 90.])?;
            let r = e.combine_shapes(i, &[r, c], BoolOp::Subtract)?;
            e.combine_shapes(i, &[r, d], BoolOp::Merge)?;
            Ok(())
        })
        .unwrap();
    v(b).editor.as_mut().unwrap().bytes().unwrap()
}
fn curves(b: Vec<u8>, i: usize) -> Vec<Curve> {
    let mut e = Editor::new(b).unwrap();
    let ids: Vec<u32> = e.draw(i, &mut Fonts::default()).unwrap().1.iter().map(|f| f.id).collect();
    ids.iter().filter_map(|id| e.curve(i, *id)).filter(|c| c.contours.iter().any(|k| (0..k.segments()).any(|i| !k.segment(i).1))).collect()
}

#[test]
fn curves_go_to_odf_and_back() {
    for drawing in [true, false] {
        let mut b = bench(drawing);
        let i = v(&mut b).current;
        let x = sample(&mut b);
        let before: Vec<Curve> = curves(x.clone(), i);
        let odf = if drawing { odf::slides::from_pptx_drawing(&x) } else { odf::slides::from_pptx(&x) }.unwrap().bytes;
        let after = curves(odf::slides::to_pptx(&odf).unwrap().bytes, i);
        assert_eq!((before.len(), after.len()), (3, 3), "{drawing} {before:?}\n{after:?}");
        for (a, b) in before.iter().zip(&after) {
            assert_eq!((a.contours.len(), a.len()), (b.contours.len(), b.len()));
            for (p, q) in a.contours.iter().flat_map(|c| &c.nodes).zip(b.contours.iter().flat_map(|c| &c.nodes)) {
                assert!(near(p.p, q.p) && near(p.after, q.after) && near(p.before, q.before) && p.kind() == q.kind(), "{p:?} {q:?}");
            }
        }
    }
}
/// Writes the sample in the three formats to `CURVE_SAMPLES`, to open it with other programs.
#[test]
#[ignore = "it writes files to look at"]
fn write_samples() {
    let Some(d) = std::env::var_os("CURVE_SAMPLES").map(PathBuf::from) else { return };
    for drawing in [true, false] {
        let mut b = bench(drawing);
        let x = sample(&mut b);
        if drawing {
            std::fs::write(d.join("curves.odg"), odf::slides::from_pptx_drawing(&x).unwrap().bytes).unwrap();
        } else {
            std::fs::write(d.join("curves.odp"), odf::slides::from_pptx(&x).unwrap().bytes).unwrap();
            std::fs::write(d.join("curves.pptx"), x).unwrap();
        }
    }
}
