use super::*;
use crate::ui::tests::Bench;

const NO: Mods = Mods { ctrl: false, shift: false, alt: false };

fn v(b: &mut Bench) -> &mut SlidesView {
    b.app.slides().unwrap()
}
fn at(b: &mut Bench, p: (f32, f32)) -> (f32, f32) {
    let s = v(b).position;
    (s.ox + p.0 * s.k, s.oy + p.1 * s.k)
}
fn click(b: &mut Bench, p: (f32, f32), times: u32) {
    let p = at(b, p);
    b.app.move_to(p.0, p.1);
    for k in 1..=times {
        b.app.press(p.0, p.1, NO, k);
        b.app.release(p.0, p.1);
    }
    b.paint();
}
fn drag(b: &mut Bench, a: (f32, f32), z: (f32, f32)) {
    let (a, z) = (at(b, a), at(b, z));
    b.app.move_to(a.0, a.1);
    b.app.press(a.0, a.1, NO, 1);
    for k in 1..=4 {
        let t = k as f32 / 4.;
        b.app.move_to(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
        b.paint();
    }
    b.app.release(z.0, z.1);
    b.paint();
}
fn key(b: &mut Bench, k: Key, m: Mods) {
    b.app.key(k, m, None);
    b.paint();
}
/// Two boxes in a group turned upside down, and one out of it, in a drawing or a presentation.
fn bench(drawing: bool) -> (Bench, u32, [u32; 3]) {
    let mut b = Bench::new();
    if drawing {
        b.app.new_drawing();
    } else {
        b.app.new_presentation();
    }
    b.app.prepare_slides().unwrap();
    let mut out = (0, [0; 3]);
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        let old: Vec<u32> = e.draw(0, &mut Fonts::default())?.1.iter().map(|f| f.id).collect();
        e.delete_shapes(0, &old)?;
        let boxes = [[100., 100., 80., 60.], [240., 200., 80., 60.], [500., 300., 80., 60.]];
        let mut ids = [0; 3];
        for (k, c) in boxes.iter().enumerate() {
            ids[k] = e.insert_shape(0, 0, *c)?;
        }
        let g = e.group_shapes(0, &[(ids[0], boxes[0]), (ids[1], boxes[1])])?;
        e.rotate_shapes(0, &[(g, [100., 100., 220., 160.], 180.)])?;
        out = (g, ids);
        Ok(())
    });
    b.paint();
    (b, out.0, out.1)
}
fn bbox(b: &mut Bench, id: u32) -> [f32; 4] {
    v(b).shape(id).unwrap().bbox
}

#[test]
fn in_and_out_with_mouse_and_keys() {
    for drawing in [true, false] {
        let (mut b, g, ids) = bench(drawing);
        // Turned half way round, the first one is where the second was.
        click(&mut b, (280., 230.), 2);
        assert!(v(&mut b).in_group());
        assert_eq!(v(&mut b).sel, [ids[0]]);
        assert_eq!(v(&mut b).shapes().len(), 2);
        drag(&mut b, (280., 230.), (380., 330.));
        let to = bbox(&mut b, ids[0]);
        assert!((to[0] - 340.).abs() < 1.5 && (to[1] - 300.).abs() < 1.5, "{to:?}");
        // What is out of it cannot be taken.
        click(&mut b, (540., 330.), 1);
        assert!(v(&mut b).sel.is_empty() && v(&mut b).in_group());
        key(&mut b, Key::Esc, NO);
        assert!(!v(&mut b).in_group());
        assert_eq!(v(&mut b).sel, [g]);
        let f = bbox(&mut b, g);
        assert!((f[0] - 100.).abs() < 1.5 && (f[2] - 320.).abs() < 1.5, "{f:?}");
        key(&mut b, Key::F3, NO);
        assert!(v(&mut b).in_group() && v(&mut b).sel.is_empty());
        key(&mut b, Key::Char('z'), Mods { ctrl: true, ..NO });
        assert!((bbox(&mut b, ids[0])[0] - 240.).abs() < 1.5);
        key(&mut b, Key::F3, Mods { ctrl: true, ..NO });
        assert!(!v(&mut b).in_group());
        assert_eq!(v(&mut b).sel, [g]);
        key(&mut b, Key::F3, NO);
        click(&mut b, (540., 330.), 2);
        assert!(!v(&mut b).in_group());
    }
}

#[test]
fn new_text_and_deleting_inside() {
    let (mut b, g, ids) = bench(false);
    v(&mut b).sel = vec![g];
    key(&mut b, Key::F3, NO);
    b.app.make(Action::Impress(Op::Shape(2)));
    b.paint();
    assert_eq!(v(&mut b).shapes().len(), 3);
    v(&mut b).sel = vec![ids[1]];
    key(&mut b, Key::Enter, NO);
    b.app.key(Key::Char('h'), NO, Some("h"));
    b.app.key(Key::Char('i'), NO, Some("i"));
    b.paint();
    // The first Esc is for the text, the second one for the group.
    key(&mut b, Key::Esc, NO);
    assert!(v(&mut b).in_group());
    assert_eq!(v(&mut b).editor.as_mut().unwrap().shape_label(0, ids[1]).unwrap().1, "hi");
    key(&mut b, Key::Esc, NO);
    assert!(!v(&mut b).in_group());
    // Another slide leaves it.
    key(&mut b, Key::F3, NO);
    b.app.impress_op(Op::New(1));
    b.paint();
    assert!(!v(&mut b).in_group());
    v(&mut b).go_to(0).unwrap();
    b.paint();
    v(&mut b).sel = vec![g];
    key(&mut b, Key::F3, NO);
    key(&mut b, Key::Char('a'), Mods { ctrl: true, ..NO });
    assert_eq!(v(&mut b).sel.len(), 3);
    key(&mut b, Key::Delete, NO);
    assert!(!v(&mut b).in_group());
    assert_eq!(v(&mut b).shapes().iter().map(|f| f.id).collect::<Vec<_>>(), [ids[2]]);
}

#[test]
fn what_is_around_is_dimmed_also_in_a_drag() {
    let (mut b, g, ids) = bench(true);
    let (w, h) = (1180usize, 800usize);
    let look = |b: &mut Bench| {
        let mut px = vec![0u32; w * h];
        b.app.paint(&mut px, w, h, 1.);
        [(540., 330.), (140., 130.)].map(|p| at(b, p)).map(|p| px[p.1 as usize * w + p.0 as usize] & 0xFFFFFF)
    };
    let before = look(&mut b);
    v(&mut b).sel = vec![g];
    b.app.group_order(true);
    let inside = look(&mut b);
    assert!(before[0] == before[1] && before[0] != 0xFFFFFF && inside[0] != before[0] && inside[1] == before[1], "{before:x?} {inside:x?}");
    // With enough of them, a drag is made of images: the same colours.
    b.app.with_slides(|v, _| {
        let e = v.editor.as_mut().unwrap();
        for i in 0..80 {
            e.insert_shape(0, 0, [10. + 8. * i as f32, 400., 6., 6.])?;
        }
        Ok(())
    });
    b.paint();
    v(&mut b).sel = vec![ids[0]];
    v(&mut b).gesture = Gesture::Move { from: (0., 0.), d: (30., 30.), shift: false, write: None };
    let dragging = look(&mut b);
    assert!(v(&mut b).extra.drag.is_some());
    assert_eq!(dragging, inside);
}

/// Every corner drawn on the first page of a presentation.
fn corners(pptx: Vec<u8>) -> Vec<(f32, f32)> {
    let mut e = presentation::edit::Editor::new(pptx).unwrap();
    let p = e.page(0, &mut Fonts::default()).unwrap();
    let mut o = vec![];
    for c in &p.commands {
        if let Command::Figure(f) = c {
            f.contours.iter().for_each(|c| o.extend(c.0.iter().copied()));
        }
    }
    o
}

#[test]
fn turned_and_flipped_groups_go_to_opendocument_and_back() {
    for drawing in [true, false] {
        for (turn, flip) in [(180., false), (30., false), (-90., true), (0., true)] {
            let (mut b, g, ids) = bench(drawing);
            b.app.with_slides(|v, _| {
                let e = v.editor.as_mut().unwrap();
                e.set_boxes(0, &[(g, [150., 80., 330., 100.])])?;
                e.rotate_shapes(0, &[(g, [150., 80., 330., 100.], turn)])
            });
            b.paint();
            if flip {
                v(&mut b).sel = vec![g];
                b.app.impress_op(Op::Drawing(OpD::Flip(true)));
            }
            for edited in [false, true] {
                if edited {
                    b.app.with_slides(|v, _| {
                        let e = v.editor.as_mut().unwrap();
                        e.enter_group(0, g)?;
                        e.set_boxes(0, &[(ids[0], [20., 20., 100., 50.])])
                    });
                }
                let x = v(&mut b).editor.as_mut().unwrap().bytes().unwrap();
                let odf = if drawing { odf::slides::from_pptx_drawing(&x) } else { odf::slides::from_pptx(&x) }.unwrap();
                let (was, is) = (corners(x), corners(odf::slides::to_pptx(&odf.bytes).unwrap().bytes));
                assert!(was.len() == 12 && is.len() == 12, "{} {}", was.len(), is.len());
                for (a, b) in was.iter().zip(&is) {
                    assert!((a.0 - b.0).abs() < 0.2 && (a.1 - b.1).abs() < 0.2, "{drawing} {turn} {flip} {edited}: {was:?} {is:?}");
                }
            }
        }
    }
}
