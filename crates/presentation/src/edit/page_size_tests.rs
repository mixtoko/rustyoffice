use super::*;

const A3: (f32, f32) = (1190.5, 841.9);

fn sizes(e: &Editor) -> Vec<(f32, f32)> {
    (0..e.num()).map(|i| e.size_of(i)).collect()
}
fn near(a: &[(f32, f32)], b: &[(f32, f32)]) {
    assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01), "{a:?} {b:?}");
}
fn pres(b: &[u8]) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part("ppt/presentation.xml").unwrap().to_vec()).unwrap()
}

#[test]
fn one_page_changes_and_is_drawn_saved_and_undone() {
    let mut f = Fonts::default();
    let mut e = Editor::blank_drawing();
    let a4 = e.sizes();
    e.new_slide(Some(0), 0).unwrap();
    let versions = (e.version(0), e.version(1));
    e.set_page_size(&[1], A3.0, A3.1).unwrap();
    // Only that one looks different.
    assert!(e.version(0) == versions.0 && e.version(1) != versions.1 && e.mixed_sizes());
    assert_eq!((sizes(&e), e.sizes()), (vec![a4, A3], a4));
    let p = e.draw(1, &mut f).unwrap().0;
    assert_eq!((p.width, p.height), A3);
    assert_eq!(e.page(0, &mut f).unwrap().width, a4.0);
    // New pages and copies are like the one before them.
    assert_eq!(e.new_slide(Some(1), 0).unwrap(), 2);
    e.duplicate(1).unwrap();
    e.new_slide(Some(0), 0).unwrap();
    assert_eq!(sizes(&e), [a4, a4, A3, A3, A3]);
    let b = e.bytes().unwrap();
    assert_eq!(pres(&b).matches("ro:page ").count(), 3);
    near(&sizes(&Editor::new(b.clone()).unwrap()), &[a4, a4, A3, A3, A3]);
    // Also when it is only seen.
    let seen = crate::read(&mut Package::from_bytes(b).unwrap(), &mut f, &mut |_| {}).unwrap();
    near(&seen.pages.iter().map(|p| (p.width, p.height)).collect::<Vec<_>>(), &[a4, a4, A3, A3, A3]);
    for _ in 0..4 {
        assert!(e.undo(false));
    }
    assert_eq!(sizes(&e), [a4, a4]);
    assert!(e.undo(true));
    assert_eq!(sizes(&e), [a4, A3]);
    assert!(e.set_page_size(&[0], 10., 10.).is_err() && e.set_page_size(&[0], f32::NAN, 100.).is_err());
}

#[test]
fn all_the_pages_at_once_leave_none_with_its_own() {
    let mut e = Editor::blank_drawing();
    let a4 = e.sizes();
    e.new_slide(Some(0), 0).unwrap();
    e.set_page_size(&[1], A3.0, A3.1).unwrap();
    // The size of the document does not change, but that of one page does.
    e.set_slide_size(a4.0, a4.1, false).unwrap();
    assert_eq!(sizes(&e), [a4, a4]);
    assert!(!pres(&e.bytes().unwrap()).contains("ro:page"));
    assert!(e.undo(false));
    assert_eq!(sizes(&e), [a4, A3]);
    // The same size in every page is that of the document, and other programs see it.
    e.set_page_size(&[0, 1], A3.0, A3.1).unwrap();
    assert!(e.sizes() == A3 && !e.mixed_sizes());
    let b = e.bytes().unwrap();
    assert!(!pres(&b).contains("ro:page"));
    near(&[Editor::new(b).unwrap().sizes()], &[A3]);
}

#[test]
fn with_fit_each_page_is_scaled_from_its_size() {
    let mut f = Fonts::default();
    let mut e = Editor::blank_drawing();
    let (w, h) = e.sizes();
    e.new_slide(Some(0), 0).unwrap();
    e.set_page_size(&[1], w * 2., h * 2.).unwrap();
    for (i, k) in [(0, 1.), (1, 2.)] {
        e.insert_shape(i, 0, [100. * k, 100. * k, 200. * k, 50. * k]).unwrap();
    }
    e.set_slide_size(w, h, true).unwrap();
    for i in 0..2 {
        let b = e.draw(i, &mut f).unwrap().1[0].bbox;
        assert!(b.iter().zip([100., 100., 200., 50.]).all(|(a, b)| (a - b).abs() < 0.1), "{b:?}");
    }
}

#[test]
fn pages_brought_keep_their_size_only_in_a_drawing() {
    let mut from = Editor::blank_drawing();
    let a4 = from.sizes();
    from.new_slide(Some(0), 0).unwrap();
    from.set_page_size(&[1], A3.0, A3.1).unwrap();
    let mut copied = Editor::new(from.slides_bytes(&[0, 1]).unwrap()).unwrap();
    near(&sizes(&copied), &[a4, A3]);
    let mut e = Editor::blank_drawing();
    e.own_sizes = true;
    e.import_slides(&mut copied, &[0, 1], 1, true).unwrap();
    near(&sizes(&e), &[a4, a4, A3]);
    let mut e = Editor::blank();
    let slide = e.sizes();
    e.import_slides(&mut copied, &[0, 1], 1, true).unwrap();
    assert_eq!(sizes(&e), [slide; 3]);
}

#[test]
fn a_damaged_size_is_ignored() {
    let read = |a: &str| of_sld_id(&Tree::read(format!("<p:sldId xmlns:p='p'><p:extLst><p:ext uri='urn:rustyoffice:odf'><ro:page xmlns:ro='r' {a}/></p:ext></p:extLst></p:sldId>").as_bytes()).unwrap().root.to_node());
    assert_eq!(read("cx='1270000' cy='2540000'"), Some((100., 200.)));
    assert_eq!(read("cx='1270000' cy='99999999999999'"), Some((100., 5000.)));
    for bad in ["cx='1270000'", "cx='-5' cy='1270000'", "cx='NaN' cy='1270000'", "cx='x' cy='y'"] {
        assert_eq!(read(bad), None, "{bad}");
    }
}

/// Every pixel of a page.
fn seen(e: &mut Editor, i: usize, f: &mut Fonts) -> (usize, usize, Vec<u32>) {
    let p = e.draw(i, f).unwrap().0;
    let (w, h) = (p.width.round() as usize, p.height.round() as usize);
    let mut px = vec![0xFFFFFF; w * h];
    render::canvas::Painter::default().paint(&mut render::canvas::Canvas::new(&mut px, w, h), &p.commands, 1., 0., 0.);
    (w, h, px)
}
#[test]
fn a_page_turns_with_all_that_is_in_it() {
    let mut f = Fonts::default();
    let mut e = Editor::blank_drawing();
    e.set_page_size(&[0], 400., 200.).unwrap();
    let a = e.insert_shape(0, 0, [20., 20., 100., 40.]).unwrap();
    let b = e.insert_shape(0, 1, [200., 100., 60., 80.]).unwrap();
    let c = e.insert_shape(0, 2, [300., 30., 50., 50.]).unwrap();
    e.set_color(0, &[a], false, Some(0xFF0000)).unwrap();
    e.rotate_shapes(0, &[(b, [200., 100., 60., 80.], 30.)]).unwrap();
    e.group_shapes(0, &[(b, [200., 100., 60., 80.]), (c, [300., 30., 50., 50.])]).unwrap();
    e.add_comment(0, "A", "x", (10., 50.)).unwrap();
    let before = seen(&mut e, 0, &mut f);
    let steps = e.current_version();
    assert!(!e.turn_pages(&[0], true, &mut f).unwrap());
    assert_eq!(e.size_of(0), (200., 400.));
    let at = e.comments(0)[0].at;
    assert!((at.0 - 150.).abs() < 0.1 && (at.1 - 10.).abs() < 0.1, "{at:?}");
    let after = seen(&mut e, 0, &mut f);
    // The same picture, turned: the edges may be smoothed another way.
    let same = |after: &(usize, usize, Vec<u32>)| {
        let (w, h, _) = before;
        let far = |a: u32, b: u32| (0..3).any(|k| ((a >> (8 * k)) & 255).abs_diff((b >> (8 * k)) & 255) > 90);
        (0..w * h).filter(|p| far(before.2[*p], after.2[(p % w) * h + (h - 1 - p / w)])).count()
    };
    assert_eq!((after.0, after.1), (200, 400));
    assert!(same(&after) < 40, "{}", same(&after));
    // One step to undo; and three more turns leave it as it was.
    e.undo(false);
    assert!(e.current_version() == steps && e.size_of(0) == (400., 200.));
    for _ in 0..4 {
        e.turn_pages(&[0], true, &mut f).unwrap();
    }
    e.turn_pages(&[0], false, &mut f).unwrap();
    e.turn_pages(&[0], true, &mut f).unwrap();
    let last = seen(&mut e, 0, &mut f);
    assert_eq!((last.0, last.1), (400, 200));
    let changed = before.2.iter().zip(&last.2).filter(|(a, b)| (0..3).any(|k| ((*a >> (8 * k)) & 255).abs_diff((*b >> (8 * k)) & 255) > 8)).count();
    assert!(changed < 4, "{changed}");
}
#[test]
fn what_cannot_be_turned_goes_upright_to_its_place() {
    let mut f = Fonts::default();
    let mut e = Editor::blank_drawing();
    e.set_page_size(&[0], 400., 200.).unwrap();
    let t = e.insert_table(0, 2, 2).unwrap();
    e.set_boxes(0, &[(t, [40., 20., 100., 40.])]).unwrap();
    assert!(e.turn_pages(&[0, 7], true, &mut f).unwrap());
    let s = e.draw(0, &mut f).unwrap().1;
    let b = s.iter().find(|s| s.id == t).unwrap().bbox;
    // Its centre was at 90, 40.
    assert!((b[0] + b[2] / 2. - 160.).abs() < 6. && (b[1] + b[3] / 2. - 90.).abs() < 20., "{b:?}");
}
