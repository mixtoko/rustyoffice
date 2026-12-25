use super::*;

fn boxes(e: &mut Editor, i: usize) -> Vec<[i32; 4]> {
    e.draw(i, &mut Fonts::default()).unwrap().1.iter().map(|s| s.bbox.map(|v| v.round() as i32)).collect()
}
fn letters(e: &mut Editor, i: usize) -> Vec<i32> {
    e.draw(i, &mut Fonts::default()).unwrap().0.commands.iter().filter_map(|c| match c {
        Command::Text { size, .. } => Some((size * 10.).round() as i32),
        _ => None,
    }).collect()
}

#[test]
fn to_four_thirds_and_back() {
    let mut e = Editor::blank();
    assert_eq!(e.sizes(), (960., 540.));
    let blank = e.layouts().iter().position(|n| n == "En blanco").unwrap();
    e.new_slide(Some(0), blank).unwrap();
    let circle = e.insert_shape(1, 2, [430., 220., 100., 100.]).unwrap();
    e.insert_shape(1, 0, [0., 500., 960., 40.]).unwrap();
    let t = e.insert_text_box(1, [100., 100., 300., 40.]).unwrap();
    let body = e.draw(1, &mut Fonts::default()).unwrap().1.iter().find(|s| s.id == t).unwrap().text.as_ref().unwrap().body;
    e.write(1, t, body, BodyPos::default(), BodyPos::default(), "Texto", &[]).unwrap();
    e.set_guides(vec![Guide { vertical: true, at: 480. }, Guide { vertical: false, at: 270. }]).unwrap();
    let (title, size) = (boxes(&mut e, 0)[0], letters(&mut e, 1));
    e.set_slide_size(720., 540., true).unwrap();
    assert_eq!(e.sizes(), (720., 540.));
    // The title stretches with its layout.
    let b = boxes(&mut e, 0)[0];
    assert!((b[0] - title[0] * 3 / 4).abs() <= 1 && b[1] == title[1] && (b[2] - title[2] * 3 / 4).abs() <= 1, "{b:?} {title:?}");
    // On the slide the circle stays round and in the middle, and the band goes from side to side.
    let v = boxes(&mut e, 1);
    assert_eq!(v[0], [323, 233, 75, 75]);
    assert_eq!((v[1][0], v[1][2], v[1][3]), (0, 720, 30));
    assert_eq!(letters(&mut e, 1), size.iter().map(|s| s * 3 / 4).collect::<Vec<_>>());
    assert_eq!(e.guides().iter().map(|g| g.at.round()).collect::<Vec<_>>(), [360., 270.]);
    let mut o = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!((o.sizes(), boxes(&mut o, 1)), ((720., 540.), v));
    // One step.
    e.undo(false);
    assert_eq!((e.sizes(), boxes(&mut e, 0)[0], letters(&mut e, 1)), ((960., 540.), title, size));
    assert!(e.shape_label(1, circle).is_some());
    // Without fitting nothing moves.
    let v = boxes(&mut e, 1);
    e.set_slide_size(720., 540., false).unwrap();
    assert_eq!(boxes(&mut e, 1), v);
    assert!(e.set_slide_size(10., 10., true).is_err() && e.sizes() == (720., 540.));
}

#[test]
fn number_of_the_first() {
    let mut e = Editor::blank();
    e.set_footer(&[0], &Footer { number: true, ..Default::default() }, false).unwrap();
    let text = |e: &mut Editor| e.draw(0, &mut Fonts::default()).unwrap().0.text();
    assert!(text(&mut e).contains('1'));
    e.set_first_number(7).unwrap();
    assert!(text(&mut e).contains('7'));
    assert!(e.set_first_number(-1).is_err());
    let mut o = Editor::new(e.bytes().unwrap()).unwrap();
    assert_eq!(o.first_number(), 7);
    assert!(text(&mut o).contains('7'));
    e.undo(false);
    assert_eq!(e.first_number(), 1);
}

#[test]
fn motion_paths_keep_their_length() {
    assert_eq!(scaled_path("M 0 0 L 0.5 0.5 E", 1., 0.75).as_deref(), Some("M 0.00000 0.00000 L 0.50000 0.37500 E"));
    assert_eq!(scaled_path("M 0 0 L x 0.5", 1., 1.), None);
}
