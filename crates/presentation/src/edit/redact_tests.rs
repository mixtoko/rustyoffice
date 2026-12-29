use super::*;

const A4: Area = [100., 100., 200., 130.];

fn near(a: &[Area], b: &[Area]) {
    assert!(a.len() == b.len() && a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.6), "{a:?} {b:?}");
}

#[test]
fn marks_are_found_wherever_they_are() {
    let mut f = Fonts::default();
    let mut e = Editor::blank_drawing();
    let rect = e.insert_geometry(0, "Rectángulo", "rect", [300., 300., 50., 50.]).unwrap();
    let n = e.unmarked(0, &mut f).unwrap().commands.len();
    assert!(e.marked_pages().unwrap().is_empty() && e.marks(0, &mut f).unwrap().is_empty());
    let ids = e.insert_marks(&[(0, vec![A4, [10., 10., 40., 90.]])], "No tapa \"nada\"").unwrap();
    assert_eq!((ids.len(), e.marked_pages().unwrap()), (2, vec![0]));
    near(&e.marks(0, &mut f).unwrap(), &[A4, [10., 10., 40., 90.]]);
    assert!(e.are_marks(0, &ids) && !e.are_marks(0, &[rect]));
    // They are drawn, but not on the page that is redacted.
    assert!(e.page(0, &mut f).unwrap().commands.len() > n);
    assert_eq!(e.unmarked(0, &mut f).unwrap().commands.len(), n);
    assert!(e.page(0, &mut f).unwrap().commands.len() > n, "only that once");
    // Turned: all the box it takes.
    e.rotate_shapes(0, &[(ids[1], [10., 10., 30., 80.], 90.)]).unwrap();
    near(&e.marks(0, &mut f).unwrap(), &[A4, [-15., 35., 65., 65.]]);
    // In a group, with that group open or not.
    let g = e.group_shapes(0, &[(rect, [300., 300., 50., 50.]), (ids[0], [100., 100., 100., 30.])]).unwrap();
    assert!(e.are_marks(0, &[g]));
    near(&e.marks(0, &mut f).unwrap()[1..], &[[-15., 35., 65., 65.]]);
    assert_eq!(e.marks(0, &mut f).unwrap().len(), 2);
    e.enter_group(0, g).unwrap();
    assert_eq!(e.marks(0, &mut f).unwrap().len(), 2);
    e.leave_groups();
    // After saving, too.
    let mut r = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(r.marks(0, &mut f).unwrap().len(), 2);
    assert_eq!(r.unmarked(0, &mut f).unwrap().commands.len(), n);
    assert_eq!((r.clear_marks().unwrap(), r.clear_marks().unwrap()), (2, 0));
    assert!(r.marked_pages().unwrap().is_empty());
    assert!(r.undo(false));
    assert_eq!(r.marks(0, &mut f).unwrap().len(), 2, "one step");
}
#[test]
fn a_hidden_layer_does_not_hide_them() {
    let mut f = Fonts::default();
    let mut e = Editor::blank_drawing();
    let ids = e.insert_marks(&[(0, vec![A4])], "").unwrap();
    let mut l = e.layers();
    l.push(Layer { name: "Notas".into(), visible: false, printable: false, locked: true, says: Default::default() });
    e.change_layers(l, &[]).unwrap();
    e.poner_capa(0, &ids, Some("Notas")).unwrap();
    assert!(e.page(0, &mut f).unwrap().commands.iter().all(|c| !matches!(c, render::Command::Figure(_))));
    near(&e.marks(0, &mut f).unwrap(), &[A4]);
    assert!(e.insert_marks(&[(MASTER, vec![A4])], "").is_err() && e.insert_marks(&[(0, vec![[f32::NAN; 4]])], "").is_err());
}
