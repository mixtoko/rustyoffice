use super::*;
use render::{Command, Fonts};

fn xml(e: &mut Editor) -> String {
    String::from_utf8(e.xml(0).unwrap().0.write()).unwrap()
}
fn shapes(e: &mut Editor) -> Vec<ShapeView> {
    e.draw(0, &mut Fonts::default()).unwrap().1
}
fn close(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.1)
}
/// Two boxes and a group with them.
fn grouped() -> (Editor, u32, [u32; 2]) {
    let mut e = Editor::blank_drawing();
    let (a, b) = ([100., 100., 80., 40.], [260., 180., 60., 90.]);
    let (x, y) = (e.insert_shape(0, 0, a).unwrap(), e.insert_shape(0, 2, b).unwrap());
    let g = e.group_shapes(0, &[(x, a), (y, b)]).unwrap();
    (e, g, [x, y])
}
/// Corners of everything drawn, to compare two drawings of the same.
fn points(e: &mut Editor) -> Vec<(f32, f32)> {
    let p = e.page(0, &mut Fonts::default()).unwrap();
    let mut v = vec![];
    for c in &p.commands {
        if let Command::Figure(f) = c {
            let b = std::cell::RefCell::new(vec![]);
            f.clone().transform(&|p| {
                b.borrow_mut().push(p);
                p
            });
            v.extend(b.into_inner());
        }
    }
    v
}
fn same_look(a: &[(f32, f32)], b: &[(f32, f32)]) {
    assert!(!a.is_empty() && a.len() == b.len(), "{} {}", a.len(), b.len());
    let far = a.iter().zip(b).map(|(a, b)| (a.0 - b.0).abs().max((a.1 - b.1).abs())).fold(0., f32::max);
    assert!(far < 0.1, "{far}");
}

#[test]
fn entering_records_its_shapes_and_is_no_change() {
    let (mut e, g, ids) = grouped();
    e.mark_saved();
    let before = xml(&mut e);
    assert_eq!(shapes(&mut e).iter().map(|f| f.id).collect::<Vec<_>>(), [g]);
    assert!(shapes(&mut e)[0].group);
    e.enter_group(0, g).unwrap();
    assert_eq!(e.inside_of(), Some((0, &[g][..])));
    let v = shapes(&mut e);
    assert_eq!(v.iter().map(|f| f.id).collect::<Vec<_>>(), ids);
    assert!(close(v[1].bbox, [260., 180., 60., 90.]));
    assert!(v[0].commands.1 > v[0].commands.0 && v[1].commands.0 >= v[0].commands.1);
    let (o, one) = e.draw_shape(0, ids[1], &mut Fonts::default()).unwrap();
    assert!(!o.is_empty() && one.id == ids[1]);
    assert_eq!(e.leave_group(), Some(g));
    assert!(!e.is_modified() && e.inside_of().is_none());
    assert_eq!(xml(&mut e), before);
    assert!(e.enter_group(0, ids[0]).is_err(), "not a group of the slide");
}

#[test]
fn turned_flipped_and_scaled_groups_look_the_same_inside() {
    for (rot, fh, fv) in [(0., false, false), (30., false, false), (0., true, false), (0., false, true), (75., true, false), (200., true, true)] {
        let (mut e, g, _) = grouped();
        // Twice as wide and half as high, turned and flipped.
        e.set_boxes(0, &[(g, [90., 120., 440., 85.])]).unwrap();
        e.make(None, |e| {
            let x = e.touch(0)?;
            let mut f = Editor::shape_mut(&mut x.0, g)?.clone();
            let xf = Xf { rot, fh, fv, ..xf_of(&f).unwrap() };
            set_xf(&mut x.0, &mut f, xf, "a");
            *Editor::shape_mut(&mut x.0, g)? = f;
            Ok(())
        }).unwrap();
        let (look, before) = (points(&mut e), xml(&mut e));
        let steps = e.done.len();
        e.enter_group(0, g).unwrap();
        same_look(&look, &points(&mut e));
        assert_eq!(e.done.len(), steps);
        // Out again without changes: as it was, to the letter.
        e.leave_groups();
        assert_eq!(xml(&mut e), before);
        // Changed, saved and read again.
        e.enter_group(0, g).unwrap();
        let first = shapes(&mut e)[0].clone();
        let b = first.bbox;
        let to = [b[0] - 50., b[1] + 10., b[2], b[3]];
        e.set_boxes(0, &[(first.id, to)]).unwrap();
        assert_eq!(e.done.len(), steps + 1);
        let look = points(&mut e);
        e.leave_groups();
        same_look(&look, &points(&mut e));
        let mut other = Editor::new(e.bytes().unwrap()).unwrap();
        same_look(&look, &points(&mut other));
        let f = &shapes(&mut other)[0];
        assert!(f.group && f.rotation == 0.);
        // One undo is back to the group as the file had it, still inside if it was.
        e.enter_group(0, g).unwrap();
        assert!(e.undo(false));
        assert!(e.inside_of().is_some());
        assert!(close(shapes(&mut e)[0].bbox, b));
        e.leave_groups();
        assert_eq!(xml(&mut e), before);
        assert!(e.undo(true));
        same_look(&look, &points(&mut e));
        assert!(e.inside_of().is_none());
    }
}

#[test]
fn the_frame_follows_what_is_inside() {
    let (mut e, g, [x, y]) = grouped();
    e.enter_group(0, g).unwrap();
    e.set_boxes(0, &[(x, [20., 30., 80., 40.])]).unwrap();
    let new = e.insert_shape(0, 0, [400., 300., 50., 50.]).unwrap();
    assert_eq!(shapes(&mut e).iter().map(|f| f.id).collect::<Vec<_>>(), [x, y, new]);
    e.z_order(0, &[new], false).unwrap();
    assert_eq!(shapes(&mut e)[0].id, new);
    e.rotate_shapes(0, &[(y, [260., 180., 60., 90.], 90.)]).unwrap();
    assert_eq!(e.leave_group(), Some(g));
    let v = shapes(&mut e);
    assert_eq!(v.len(), 1);
    assert!(close(v[0].bbox, [20., 30., 430., 320.]), "{:?}", v[0].bbox);
    e.enter_group(0, g).unwrap();
    e.delete_shapes(0, &[new, x]).unwrap();
    e.leave_group();
    // Only the turned one is left.
    assert!(close(shapes(&mut e)[0].bbox, [245., 195., 90., 60.]));
    e.enter_group(0, g).unwrap();
    e.delete_shapes(0, &[y]).unwrap();
    assert!(e.inside_of().is_none(), "an empty group goes away");
    assert!(shapes(&mut e).is_empty());
    assert!(e.undo(false));
    assert_eq!(shapes(&mut e).len(), 1);
}

#[test]
fn nested_groups_and_connectors_out_of_them() {
    let (mut e, g, [x, y]) = grouped();
    let c = [500., 400., 60., 60.];
    let z = e.insert_shape(0, 0, c).unwrap();
    let outer = shapes(&mut e)[0].bbox;
    let big = e.group_shapes(0, &[(g, outer), (z, c)]).unwrap();
    e.set_boxes(0, &[(big, [100., 100., 230., 180.])]).unwrap();
    e.rotate_shapes(0, &[(big, [100., 100., 230., 180.], 40.)]).unwrap();
    let look = points(&mut e);
    e.enter_group(0, big).unwrap();
    assert_eq!(shapes(&mut e).iter().map(|f| f.id).collect::<Vec<_>>(), [g, z]);
    e.enter_group(0, g).unwrap();
    assert_eq!(shapes(&mut e).iter().map(|f| f.id).collect::<Vec<_>>(), [x, y]);
    same_look(&look, &points(&mut e));
    let b = shapes(&mut e)[0].bbox;
    e.set_boxes(0, &[(x, [5., 5., b[2], b[3]])]).unwrap();
    let look = points(&mut e);
    assert_eq!(e.leave_group(), Some(g));
    assert_eq!(e.inside_of(), Some((0, &[big][..])));
    let f = shapes(&mut e)[0].clone();
    assert!(f.id == g && f.bbox[0] < 5.1 && f.bbox[0] > -60.);
    assert_eq!(e.leave_group(), Some(big));
    same_look(&look, &points(&mut e));
    // Emptying the inner one leaves the outer one entered.
    e.enter_group(0, big).unwrap();
    e.enter_group(0, g).unwrap();
    e.delete_shapes(0, &[x, y]).unwrap();
    assert_eq!(e.inside_of(), Some((0, &[big][..])));
    assert_eq!(shapes(&mut e).len(), 1);
    e.undo(false);
    e.leave_groups();
    same_look(&look, &points(&mut e));
}

#[test]
fn text_format_and_slide_level_changes_inside() {
    let (mut e, g, [x, _]) = grouped();
    e.new_slide(Some(0), 0).unwrap();
    e.enter_group(0, g).unwrap();
    e.set_line(0, &[x], Some(3.), None).unwrap();
    assert!(xml(&mut e).contains("w=\"38100\""));
    // Cut and paste stays inside; grouping and ungrouping too.
    let v = shapes(&mut e);
    let boxes: Vec<_> = v.iter().map(|f| (f.id, f.bbox)).collect();
    let clip = e.copy(0, &boxes).unwrap();
    let pasted = e.paste(0, &clip).unwrap();
    assert_eq!(shapes(&mut e).len(), 4);
    let v: Vec<_> = shapes(&mut e).iter().filter(|f| pasted.contains(&f.id)).map(|f| (f.id, f.bbox)).collect();
    let n = e.group_shapes(0, &v).unwrap();
    assert_eq!(shapes(&mut e).len(), 3);
    e.ungroup(0, n).unwrap();
    assert_eq!(shapes(&mut e).len(), 4);
    // The slide moves with the group still entered, and may go away.
    e.move_slide(0, 2).unwrap();
    assert_eq!(e.inside_of().unwrap().0, 1);
    e.undo(false);
    assert_eq!(e.inside_of().unwrap().0, 0);
    e.delete_slide(0).unwrap();
    assert!(e.inside_of().is_none());
    e.undo(false);
    assert_eq!(shapes(&mut e).len(), 1, "seen from out again");
}
