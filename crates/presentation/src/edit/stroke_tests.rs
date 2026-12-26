use super::*;
use render::Fonts;

fn xml(e: &mut Editor, i: usize) -> String {
    String::from_utf8(e.xml(i).unwrap().0.write()).unwrap()
}
fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() < 0.05 && (a.1 - b.1).abs() < 0.05
}
fn ends(e: &mut Editor, i: usize, id: u32) -> [(f32, f32); 2] {
    let (c, rot, fh, fv) = e.site_of(i, id).unwrap();
    Xf { x: c[0], y: c[1], w: c[2], h: c[3], rot, fh, fv }.ends()
}

#[test]
fn new_drawing_is_blank_a4_landscape() {
    let mut e = Editor::blank_drawing();
    let (w, h) = e.sizes();
    assert!((w - 841.9).abs() < 0.2 && (h - 595.3).abs() < 0.2, "{w}x{h}");
    assert_eq!(e.num(), 1);
    assert_eq!(e.layouts().len(), 1);
    let mut f = Fonts::default();
    assert!(e.draw(0, &mut f).unwrap().1.is_empty(), "sin marcadores");
    let i = e.new_slide(Some(0), 0).unwrap();
    assert!(e.draw(i, &mut f).unwrap().1.is_empty());
    let another = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(another.num(), 2);
    assert_eq!(another.sizes(), (w, h));
}

#[test]
fn lines_and_arrows_any_direction() {
    let mut e = Editor::blank_drawing();
    let mut f = Fonts::default();
    let id = e.insert_line(0, (300., 200.), (100., 50.), ["none", "triangle"], [None, None]).unwrap();
    let [a, b] = ends(&mut e, 0, id);
    assert!(near(a, (300., 200.)) && near(b, (100., 50.)), "{a:?} {b:?}");
    let (_, v) = e.draw(0, &mut f).unwrap();
    let fv = v.iter().find(|x| x.id == id).unwrap();
    assert!(fv.line);
    assert_eq!(fv.flip, (true, true));
    assert!(xml(&mut e, 0).contains("tailEnd type=\"triangle\""));
    e.set_arrowheads(0, &[id], Some("oval"), Some("none")).unwrap();
    let s = xml(&mut e, 0);
    assert!(s.contains("headEnd type=\"oval\"") && !s.contains("tailEnd"));
    e.set_line(0, &[id], Some(3.), Some("dash")).unwrap();
    let s = xml(&mut e, 0);
    assert!(s.contains("w=\"38100\"") && s.contains("prstDash val=\"dash\""), "{s}");
    // Moving one end.
    e.set_ends(0, id, (10., 10.), (20., 100.), [None, None]).unwrap();
    let [a, b] = ends(&mut e, 0, id);
    assert!(near(a, (10., 10.)) && near(b, (20., 100.)));
    // Everything undoes, one step each.
    for _ in 0..4 {
        assert!(e.undo(false));
    }
    assert!(!xml(&mut e, 0).contains("cxnSp"));
    assert!(e.insert_line(0, (f32::NAN, 0.), (1., 1.), ["none", "none"], [None, None]).is_err());
}

#[test]
fn connectors_follow_their_shapes() {
    let mut e = Editor::blank_drawing();
    let a = e.insert_geometry(0, "Rectángulo", "rect", [100., 100., 100., 50.]).unwrap();
    let b = e.insert_geometry(0, "Elipse", "ellipse", [400., 100., 100., 50.]).unwrap();
    let c = e.insert_line(0, (0., 0.), (1., 1.), ["none", "triangle"], [Some(Union { shape: a, position: 3 }), Some(Union { shape: b, position: 1 })]).unwrap();
    // From the right side of A to the left side of B.
    let [p, q] = ends(&mut e, 0, c);
    assert!(near(p, (200., 125.)) && near(q, (400., 125.)), "{p:?} {q:?}");
    assert_eq!(e.joins(0, c), [Some(Union { shape: a, position: 3 }), Some(Union { shape: b, position: 1 })]);
    assert!(xml(&mut e, 0).contains("straightConnector1"));
    // B goes below A: the connector now leaves A from the bottom and reaches B's top.
    e.set_boxes(0, &[(b, [100., 400., 100., 50.])]).unwrap();
    let [p, q] = ends(&mut e, 0, c);
    assert!(near(p, (150., 150.)) && near(q, (150., 400.)), "{p:?} {q:?}");
    // Rotating a shape moves its sites too.
    e.rotate_shapes(0, &[(a, [0.; 4], 90.)]).unwrap();
    let [p, _] = ends(&mut e, 0, c);
    assert!(near(p, (150., 175.)), "{p:?}");
    // Without B, that end stays where it was and is free.
    e.delete_shapes(0, &[b]).unwrap();
    assert_eq!(e.joins(0, c)[1], None);
    assert!(e.joins(0, c)[0].is_some());
    let mut another = Editor::new(e.bytes().unwrap()).unwrap();
    assert!(xml(&mut another, 0).contains("stCxn"));
}

/// A connector out of a group stays glued to a shape in it, whatever is done to the group.
#[test]
fn a_connector_follows_a_group_that_turns() {
    let mut e = Editor::blank_drawing();
    let boxes = [[100., 100., 100., 50.], [230., 260., 80., 40.], [330., 100., 60., 60.], [600., 400., 90., 50.]];
    let [a, b, c, out] = boxes.map(|b| e.insert_geometry(0, "Rectángulo", "rect", b).unwrap());
    let inner = e.group_shapes(0, &[(a, boxes[0]), (b, boxes[1])]).unwrap();
    let group = e.group_shapes(0, &[(inner, [100., 100., 210., 200.]), (c, boxes[2])]).unwrap();
    // The number of a shape in a group is looked for as the slide's: it is glued before going in.
    let line = e.insert_line(0, (100., 125.), (600., 425.), ["none", "none"], [None, Some(Union { shape: out, position: 1 })]).unwrap();
    let n = cnv(tree_of(&e.xml(0).unwrap().0.root).unwrap().elems().find(|x| x.id == group).unwrap().elems().find(|x| x.id == inner).unwrap().elems().find(|x| x.id == a).unwrap()).unwrap();
    e.make(None, |e| {
        let x = e.touch(0)?;
        let mut l = Editor::shape_mut(&mut x.0, line)?.clone();
        let end = x.0.from_text(&format!("<a:stCxn id=\"{n}\" idx=\"1\"/>"));
        l.child_mut("nvCxnSpPr").unwrap().child_mut("cNvCxnSpPr").unwrap().children.insert(0, Child::E(end));
        *Editor::shape_mut(&mut x.0, line)? = l;
        Ok(())
    })
    .unwrap();
    let on_it = |e: &mut Editor, what: &str| {
        let [p, q] = ends(e, 0, line);
        // Entering the groups says where the shape is on the slide.
        e.reach(0, a).unwrap();
        let (b, rot, fh, fv) = e.site_of(0, a).unwrap();
        e.leave_groups();
        let g = Xf { x: b[0], y: b[1], w: b[2], h: b[3], rot, fh, fv };
        let sides = [(0.5, 0.), (0., 0.5), (0.5, 1.), (1., 0.5)].map(|(x, y)| g.rotated((g.x + x * g.w, g.y + y * g.h)));
        assert!(sides.iter().any(|s| (s.0 - p.0).abs() + (s.1 - p.1).abs() < 0.2), "{what}: {p:?} {sides:?}");
        assert!((q.0 - 600.).abs() < 60. && (q.1 - 425.).abs() < 30., "{what}: {q:?}");
    };
    let whole = [100., 100., 290., 200.];
    e.rotate_shapes(0, &[(group, whole, 90.)]).unwrap();
    on_it(&mut e, "turned");
    e.flip_shapes(0, &[group], true).unwrap();
    on_it(&mut e, "flipped");
    e.rotate_shapes(0, &[(group, whole, 35.)]).unwrap();
    on_it(&mut e, "turned and flipped");
    e.set_boxes(0, &[(group, [80., 60., 400., 120.])]).unwrap();
    on_it(&mut e, "sized");
    e.flip_shapes(0, &[group], false).unwrap();
    on_it(&mut e, "flipped both ways");
    e.reach(0, inner).unwrap();
    let (b, ..) = e.site_of(0, inner).unwrap();
    e.rotate_shapes(0, &[(inner, b, 60.)]).unwrap();
    e.leave_groups();
    on_it(&mut e, "the inner one turned");
}
#[test]
fn a_side_chosen_by_hand_is_kept() {
    let mut e = Editor::blank_drawing();
    let a = e.insert_geometry(0, "Rectángulo", "rect", [400., 50., 100., 50.]).unwrap();
    let b = e.insert_geometry(0, "Rectángulo", "rect", [50., 200., 100., 50.]).unwrap();
    let u = |shape, position| Some(Union { shape, position });
    // A branch of an organization chart: from the bottom to the top, though the sides are nearer.
    let v = [u(a, 2 + glue::FIXED), u(b, glue::FIXED)];
    let c = e.insertar_conector(0, (0., 0.), (1., 1.), ["none", "none"], v, Default::default()).unwrap();
    assert_eq!(e.joins(0, c), v);
    e.set_boxes(0, &[(b, [700., 220., 100., 50.])]).unwrap();
    let [p, q] = ends(&mut e, 0, c);
    assert!(near(p, (450., 100.)) && near(q, (750., 220.)), "{p:?} {q:?}");
    // Written on, and in the file.
    e.write(0, c, 0, BodyPos::default(), BodyPos::default(), "x", &[]).unwrap();
    assert_eq!(e.joins(0, c), v);
    let s = xml(&mut e, 0);
    assert!(!s.contains("sides=") && !s.contains("joins="), "{s}");
    // One end is let choose again.
    e.set_ends(0, c, (450., 100.), (750., 220.), [v[0], u(b, 0)]).unwrap();
    e.set_boxes(0, &[(b, [700., 40., 100., 50.])]).unwrap();
    assert_eq!(e.joins(0, c), [v[0], u(b, 1)]);
}

#[test]
fn connectors_of_another_program_keep_their_sides() {
    let mut e = Editor::blank_drawing();
    let top = e.insert_geometry(0, "Rectángulo", "rect", [400., 50., 100., 50.]).unwrap();
    let boxes: Vec<u32> = [50., 400., 700.].iter().map(|x| e.insert_geometry(0, "Rectángulo", "rect", [*x, 200., 100., 50.]).unwrap()).collect();
    let u = |shape, position| Some(Union { shape, position });
    let v: Vec<u32> = boxes.iter().map(|b| e.insertar_conector(0, (0., 0.), (1., 1.), ["none"; 2], [u(top, 2 + glue::FIXED), u(*b, glue::FIXED)], Default::default()).unwrap()).collect();
    let was: Vec<_> = v.iter().map(|c| ends(&mut e, 0, *c)).collect();
    // As that file says it, with a leg that somebody moved.
    let s = xml(&mut e, 0);
    assert!(s.contains("stCxn") && !s.contains("sides="), "{s}");
    e.make(None, |e| {
        let x = e.touch(0)?;
        let pa = prefix(&mut x.0.root, A, "a");
        let mut f = Editor::shape_mut(&mut x.0, v[0])?.clone();
        connector::set_bend(&mut x.0, &mut f, 20_000, &pa);
        *Editor::shape_mut(&mut x.0, v[0])? = f;
        Ok(())
    })
    .unwrap();
    let bent = xml(&mut e, 0);
    // Something else on the page changes: they do not.
    let other = e.insert_geometry(0, "Rectángulo", "rect", [10., 500., 20., 20.]).unwrap();
    assert!(xml(&mut e, 0).contains("20000"));
    e.delete_shapes(0, &[other]).unwrap();
    assert_eq!(xml(&mut e, 0), bent);
    // One box moves: its connector follows from the same sides, and the others stay.
    e.set_boxes(0, &[(boxes[2], [700., 90., 100., 50.])]).unwrap();
    assert_eq!([ends(&mut e, 0, v[0]), ends(&mut e, 0, v[1])], [was[0], was[1]]);
    let [p, q] = ends(&mut e, 0, v[2]);
    assert!(near(p, (450., 100.)) && near(q, (750., 90.)), "{p:?} {q:?}");
    // All of them together: the same drawing somewhere else.
    e.set_boxes(0, &[(top, [410., 60., 100., 50.]), (boxes[0], [60., 210., 100., 50.])]).unwrap();
    let [p, q] = ends(&mut e, 0, v[0]);
    assert!(near(p, (460., 110.)) && near(q, (110., 210.)), "{p:?} {q:?}");
    assert!(xml(&mut e, 0).contains("20000"));
}

#[test]
fn open_and_closed_freeforms() {
    let mut e = Editor::blank_drawing();
    let mut f = Fonts::default();
    let p = [(10., 10.), (60., 30.), (20., 80.)];
    let opened = e.insert_freeform(0, &p, false).unwrap();
    let closed = e.insert_freeform(0, &p, true).unwrap();
    let (_, v) = e.draw(0, &mut f).unwrap();
    for id in [opened, closed] {
        let fv = v.iter().find(|x| x.id == id).unwrap();
        assert_eq!(fv.bbox, [10., 10., 50., 70.]);
        assert!(fv.commands.1 > fv.commands.0, "se dibuja");
    }
    let s = xml(&mut e, 0);
    assert!(s.contains("fill=\"none\"") && s.contains("<a:close/>"));
    assert!(e.insert_freeform(0, &[(1., 1.)], false).is_err());
}

#[test]
fn rotate_and_flip() {
    let mut e = Editor::blank_drawing();
    let mut f = Fonts::default();
    let a = e.insert_geometry(0, "Estrella", "star5", [100., 100., 80., 80.]).unwrap();
    e.rotate_shapes(0, &[(a, [0.; 4], 75.)]).unwrap();
    let (_, v) = e.draw(0, &mut f).unwrap();
    assert_eq!(v[0].rotation, 75.);
    e.rotate_shapes(0, &[(a, [0.; 4], 360.)]).unwrap();
    assert!(e.rotate_shapes(0, &[(a, [0.; 4], f32::NAN)]).is_err());
    assert!(!xml(&mut e, 0).contains("rot="));
    e.flip_shapes(0, &[a], true).unwrap();
    assert!(xml(&mut e, 0).contains("flipH=\"1\""));
    e.flip_shapes(0, &[a], true).unwrap();
    assert!(!xml(&mut e, 0).contains("flipH"));
    assert!(e.insert_geometry(0, "x", "a\"b", [0., 0., 1., 1.]).is_err());
}

#[test]
fn group_move_and_ungroup() {
    let mut e = Editor::blank_drawing();
    let mut f = Fonts::default();
    let a = e.insert_geometry(0, "Rectángulo", "rect", [100., 100., 50., 50.]).unwrap();
    let b = e.insert_geometry(0, "Elipse", "ellipse", [200., 150., 60., 40.]).unwrap();
    let c = e.insert_geometry(0, "Triángulo", "triangle", [10., 10., 20., 20.]).unwrap();
    let g = e.group_shapes(0, &[(a, [0.; 4]), (b, [0.; 4])]).unwrap();
    let (_, v) = e.draw(0, &mut f).unwrap();
    assert_eq!(v.len(), 2, "el grupo es una forma");
    let fg = v.iter().find(|x| x.id == g).unwrap();
    assert_eq!(fg.bbox, [100., 100., 160., 90.]);
    // The group keeps the stacking place of its top shape: under the triangle.
    assert_eq!(v.last().unwrap().id, c);
    // Moved and stretched to double width, then ungrouped: the shapes go with it.
    e.set_boxes(0, &[(g, [110., 100., 320., 90.])]).unwrap();
    let loose = e.ungroup(0, g).unwrap();
    assert_eq!(loose, vec![a, b]);
    let (_, v) = e.draw(0, &mut f).unwrap();
    let bbox = |id: u32| v.iter().find(|x| x.id == id).unwrap().bbox;
    assert_eq!(bbox(a), [110., 100., 100., 50.]);
    assert_eq!(bbox(b), [310., 150., 120., 40.]);
    assert!(e.ungroup(0, a).is_err());
    assert!(e.group_shapes(0, &[(a, [0.; 4])]).is_err());
    // A rotated group gives its turn to its shapes.
    let g = e.group_shapes(0, &[(a, [0.; 4]), (b, [0.; 4])]).unwrap();
    e.rotate_shapes(0, &[(g, [0.; 4], 180.)]).unwrap();
    e.ungroup(0, g).unwrap();
    let (_, v) = e.draw(0, &mut f).unwrap();
    let fa = v.iter().find(|x| x.id == a).unwrap();
    assert_eq!(fa.rotation, 180.);
    assert!((fa.bbox[0] - 330.).abs() < 0.05 && (fa.bbox[1] - 140.).abs() < 0.05, "{:?}", fa.bbox);
    // Undo goes back through all of it.
    while e.undo(false) {}
    assert!(e.draw(0, &mut f).unwrap().1.is_empty());
}

/// How long it takes to move one box of a chart of 60 (`--ignored --nocapture`).
#[test]
#[ignore = "it measures"]
fn time_of_a_box_of_a_chart() {
    let mut e = Editor::blank_drawing();
    let u = |shape, position| Some(Union { shape, position });
    let v: Vec<u32> = (0..60).map(|k| e.insert_geometry(0, "Rectángulo", "rect", [(k % 10) as f32 * 70. + 5., (k / 10) as f32 * 80. + 5., 60., 30.]).unwrap()).collect();
    let c: Vec<u32> = (10..60).map(|k| e.insertar_conector(0, (0., 0.), (1., 1.), ["none"; 2], [u(v[k - 10], 2 + glue::FIXED), u(v[k], glue::FIXED)], Default::default()).unwrap()).collect();
    let mut least = [f64::MAX; 3];
    for i in 0..200 {
        let t = std::time::Instant::now();
        e.set_boxes(0, &[(v[25], [355. + (i % 7) as f32, 165., 60., 30.])]).unwrap();
        least[0] = least[0].min(t.elapsed().as_secs_f64());
        for (k, fresh) in [(1, &[][..]), (2, &c[..])] {
            e.make(None, |e| {
                let x = e.touch(0)?;
                let t = std::time::Instant::now();
                reconnect_all_of(&mut x.0, fresh);
                least[k] = least[k].min(t.elapsed().as_secs_f64());
                Ok(())
            })
            .unwrap();
        }
    }
    println!("move {:.0} us; connectors: none moved {:.0} us, all of them {:.0} us", least[0] * 1e6, least[1] * 1e6, least[2] * 1e6);
}
