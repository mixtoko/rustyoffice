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

/// From outside, a group shows the text of its last shape: only its paragraphs, or typing after them
/// would be lost.
#[test]
fn a_group_does_not_add_up_the_paragraphs_of_its_shapes() {
    let (mut e, g, ids) = grouped();
    e.enter_group(0, g).unwrap();
    for (id, s) in ids.iter().zip(["one\ntwo\nthree", "four"]) {
        let body = e.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|f| f.id == *id).unwrap().text.as_ref().unwrap().body;
        e.write(0, *id, body, BodyPos::default(), BodyPos::default(), s, &[]).unwrap();
    }
    while e.leave_group().is_some() {}
    let v = e.draw(0, &mut Fonts::default()).unwrap().1;
    let t = v.iter().find(|f| f.id == g).unwrap().text.clone().unwrap();
    assert_eq!((t.paragraphs.len(), e.lines_of(0, t.body)), (1, Some(vec!["four".to_string()])));
    assert!(t.checkpoints.iter().all(|h| h.para == 0));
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

#[test]
fn every_shape_is_recorded_where_it_is_seen() {
    for (rot, fh, fv) in [(0., false, false), (30., false, false), (0., true, false), (0., false, true), (75., true, false), (200., true, true)] {
        let (mut e, g, ids) = grouped();
        e.set_boxes(0, &[(g, [90., 120., 440., 85.])]).unwrap();
        e.make(None, |e| {
            let x = e.touch(0)?;
            let mut f = Editor::shape_mut(&mut x.0, g)?.clone();
            let xf = Xf { rot, fh, fv, ..xf_of(&f).unwrap() };
            set_xf(&mut x.0, &mut f, xf, "a");
            *Editor::shape_mut(&mut x.0, g)? = f;
            Ok(())
        })
        .unwrap();
        let (page, v) = e.draw_every(0, &mut Fonts::default()).unwrap();
        assert_eq!(v.iter().map(|f| (f.id, f.within)).collect::<Vec<_>>(), [(ids[0], Some(g)), (ids[1], Some(g)), (g, None)]);
        assert!(v[2].commands.0 <= v[0].commands.0 && v[0].commands.1 <= v[1].commands.0 && v[1].commands.1 <= v[2].commands.1 && v[2].commands.1 <= page.commands.len());
        assert_eq!(shapes(&mut e).len(), 1, "only when asked");
        // As they are when the group is entered.
        e.enter_group(0, g).unwrap();
        for (a, b) in v.iter().zip(shapes(&mut e)) {
            assert!(close(a.bbox, b.bbox), "{rot} {fh} {fv}: {:?} {:?}", a.bbox, b.bbox);
            let d = (a.rotation - b.rotation).rem_euclid(180.);
            assert!(!(0.1..179.9).contains(&d), "{rot} {fh} {fv}: {} {}", a.rotation, b.rotation);
        }
    }
}

#[test]
fn a_cropped_picture_in_a_turned_group_keeps_its_orders() {
    let mut e = Editor::blank_drawing();
    let png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0, 1, 0, 0, 5, 0, 1, 0x0D, 0x0A, 0x2D, 0xB4, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82];
    let p = e.insert_image(0, png, "png", 40, 30).unwrap();
    let b = e.draw(0, &mut Fonts::default()).unwrap().1[0].bbox;
    e.set_crop(0, p, [0.2, 0.2, 0.2, 0.2], b).unwrap();
    let c = [260., 180., 60., 90.];
    let s = e.insert_shape(0, 0, c).unwrap();
    let g = e.group_shapes(0, &[(p, b), (s, c)]).unwrap();
    let whole = shapes(&mut e)[0].bbox;
    e.rotate_shapes(0, &[(g, whole, 40.)]).unwrap();
    let (page, v) = e.draw_every(0, &mut Fonts::default()).unwrap();
    let of = |id: u32| v.iter().find(|f| f.id == id).unwrap().commands;
    assert!(page.commands[of(s).0..of(s).1].iter().all(|c| !matches!(c, Command::Image { .. })) && of(s).1 == of(g).1 && of(p).1 == of(s).0, "{:?} {:?} {:?}", of(p), of(s), of(g));
}

#[test]
fn a_shape_of_a_group_is_animated_on_its_own() {
    use crate::animation::Effect;
    let (mut e, g, ids) = grouped();
    e.set_effect(0, &[g], Some((Effect::Fade, false))).unwrap();
    e.enter_group(0, g).unwrap();
    e.set_effect(0, &[ids[1]], Some((Effect::Pulse, false))).unwrap();
    e.set_effect(0, &[ids[0]], Some((Effect::Appear, true))).unwrap();
    let of = |e: &mut Editor| e.animation_list(0).iter().map(|x| x.shape.unwrap()).collect::<Vec<_>>();
    assert_eq!(of(&mut e), [g, ids[1], ids[0]]);
    e.set_animation_trigger(0, 2, Some(ids[1])).unwrap();
    assert_eq!(e.triggers(0)[0].0, ids[1]);
    e.leave_groups();
    let mut e = Editor::new(e.bytes().unwrap()).unwrap();
    let v = of(&mut e);
    assert!(v.len() == 3 && v[0] != v[1] && v[2] != v[1], "{v:?}");
    // The effects of the group are its own.
    e.set_effect(0, &[v[0]], None).unwrap();
    assert_eq!(of(&mut e), v[1..]);
    // And they all go with it.
    e.undo(false);
    e.delete_shapes(0, &[v[0]]).unwrap();
    assert!(of(&mut e).is_empty() && !xml(&mut e).contains("spTgt"));
}
