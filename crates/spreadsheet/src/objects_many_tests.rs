use super::*;
use crate::objects_copy::Copied;
use crate::pivot::tests::workbook;
use crate::shapes::Shape;
use crate::edit::Axis2;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

fn named(t: &str) -> Shape {
    Shape { text: t.into(), ..Shape::new("rect") }
}
fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
    let b = e.bytes(l).unwrap();
    testdir::package::check("several objects", &b);
    Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()
}
/// What each object is, from the back to the front.
fn names(l: &Workbook) -> String {
    l.sheets[0]
        .objects
        .iter()
        .map(|o| match &o.content {
            Content::Shape(s) => s.text.clone(),
            Content::Group(v) => format!("G{}", v.len()),
            Content::Image(_) => "img".into(),
            Content::Chart(_) => "chart".into(),
            _ => "?".into(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}
fn boxes(l: &Workbook) -> Vec<[i64; 4]> {
    l.sheets[0].objects.iter().map(|o| bbox(&l.sheets[0], &o.anchor).map(|v| v.round() as i64)).collect()
}
/// A, B and C, each lower and more to the right.
fn three() -> (Workbook, Editor) {
    let (mut l, mut e) = workbook(&["1;2", "3;4"]);
    for (k, t) in ["A", "B", "C"].iter().enumerate() {
        let k = k as f64;
        e.insert_shape(&mut l, 0, [10. + 100. * k, 20. + 50. * k, 80., 40.], &named(t)).unwrap();
    }
    (l, e)
}
/// What the file says is what the sheet has, also after undoing and doing it again.
fn steady(l: &mut Workbook, e: &mut Editor, before: (String, Vec<[i64; 4]>)) {
    let now = (names(l), boxes(l));
    let r = reread(e, l);
    assert_eq!((names(&r), boxes(&r)), now);
    e.undo(l, false);
    assert_eq!((names(l), boxes(l)), before, "undone at once");
    let r = reread(e, l);
    assert_eq!((names(&r), boxes(&r)), before);
    e.undo(l, true);
    assert_eq!((names(l), boxes(l)), now);
    let r = reread(e, l);
    assert_eq!((names(&r), boxes(&r)), now);
}

#[test]
fn several_are_placed_and_removed_in_one_step() {
    let (mut l, mut e) = three();
    let was = (names(&l), boxes(&l));
    e.place_items(&mut l, 0, &[(Item::Object(0), [300., 300., 50., 60.]), (Item::Object(2), [5., 6., 80., 40.])]).unwrap();
    assert_eq!(boxes(&l), [[300, 300, 50, 60], [110, 70, 80, 40], [5, 6, 80, 40]]);
    steady(&mut l, &mut e, was);
    let was = (names(&l), boxes(&l));
    e.remove_items(&mut l, 0, &[Item::Object(2), Item::Object(0), Item::Object(2)]).unwrap();
    assert_eq!(names(&l), "B");
    steady(&mut l, &mut e, was);
    // What is left can still be changed.
    e.move_object(&mut l, 0, 0, [1., 2., 30., 40.]).unwrap();
    assert_eq!(boxes(&reread(&mut e, &l)), [[1, 2, 30, 40]]);
    assert!(e.place_items(&mut l, 0, &[(Item::Object(9), [0.; 4])]).is_err());
    assert!(e.place_items(&mut l, 0, &[(Item::Object(0), [f64::NAN, 0., 1., 1.])]).is_err());
    assert!(e.remove_items(&mut l, 0, &[Item::Object(4)]).is_err() && e.remove_items(&mut l, 0, &[Item::Control(0)]).is_err());
    assert_eq!(names(&l), "B");
}
#[test]
fn the_order_of_what_is_over_what() {
    let (mut l, mut e) = three();
    e.insert_shape(&mut l, 0, [0., 0., 20., 20.], &named("D")).unwrap();
    let was = (names(&l), boxes(&l));
    assert_eq!(e.order_items(&mut l, 0, &[0, 1], Order::Front).unwrap(), [2, 3]);
    assert_eq!(names(&l), "C D A B");
    steady(&mut l, &mut e, was);
    assert_eq!(e.order_items(&mut l, 0, &[3], Order::Back).unwrap(), [0]);
    assert_eq!(names(&l), "B C D A");
    assert_eq!(e.order_items(&mut l, 0, &[0, 1], Order::Forward).unwrap(), [1, 2]);
    assert_eq!(names(&l), "D B C A");
    assert_eq!(e.order_items(&mut l, 0, &[1, 2], Order::Backward).unwrap(), [0, 1]);
    assert_eq!(names(&l), "B C D A");
    let steps = e.done.len();
    // There already: nothing to undo.
    assert_eq!(e.order_items(&mut l, 0, &[0, 1], Order::Backward).unwrap(), [0, 1]);
    assert_eq!(e.done.len(), steps);
    assert_eq!(names(&reread(&mut e, &l)), "B C D A");
    // Each one is still itself.
    e.remove_items(&mut l, 0, &[Item::Object(1)]).unwrap();
    assert_eq!(names(&reread(&mut e, &l)), "B D A");
    assert!(e.order_items(&mut l, 0, &[7], Order::Front).is_err());
}
#[test]
fn how_they_follow_the_cells() {
    let (mut l, mut e) = three();
    let was = (names(&l), boxes(&l));
    e.hold_items(&mut l, 0, &[1], Hold::Moves).unwrap();
    e.hold_items(&mut l, 0, &[2], Hold::Nothing).unwrap();
    let holds = |l: &Workbook| l.sheets[0].objects.iter().map(|o| o.anchor.hold()).collect::<Vec<_>>();
    let all = [Hold::Cells, Hold::Moves, Hold::Nothing];
    assert_eq!((holds(&l), holds(&reread(&mut e, &l)), boxes(&l)), (all.to_vec(), all.to_vec(), was.1.clone()));
    // Wider columns: the first one grows, and the others keep their size; the last one, its place.
    e.width(&mut l, 0, 0, 3, 200.).unwrap();
    let now = boxes(&l);
    assert!(now[0][2] > 100, "{now:?}");
    assert_eq!((now[1][2], now[2]), (80, was.1[2]));
    let r = reread(&mut e, &l);
    assert_eq!((holds(&r), boxes(&r)), (all.to_vec(), now.clone()));
    // Rows above.
    e.insert(&mut l, 0, Axis2::Rows, 0, 3).unwrap();
    let then = boxes(&l);
    assert!(then[0][1] > now[0][1] && then[1][1] > now[1][1], "{then:?}");
    assert_eq!((then[1][2], then[1][3], then[2]), (80, 40, now[2]));
    let r = reread(&mut e, &l);
    assert_eq!((holds(&r), boxes(&r)), (all.to_vec(), then));
    e.undo(&mut l, false);
    assert_eq!(boxes(&l), now);
    // And back to following them.
    e.hold_items(&mut l, 0, &[1, 2], Hold::Cells).unwrap();
    assert_eq!(boxes(&l), now);
    assert_eq!(holds(&reread(&mut e, &l)), [Hold::Cells; 3]);
}
#[test]
fn a_group_and_apart_again() {
    let (mut l, mut e) = three();
    e.insert_picture(&mut l, 0, (0, 0), PNG.to_vec(), None, "png", (30, 30)).unwrap();
    let was = (names(&l), boxes(&l));
    assert!(e.group_items(&mut l, 0, &[1, 1]).is_err());
    let k = e.group_items(&mut l, 0, &[3, 0, 1]).unwrap();
    assert_eq!((k, names(&l)), (1, "C G3".into()));
    assert_eq!(boxes(&l)[1], [0, 0, 190, 110]);
    steady(&mut l, &mut e, was.clone());
    // One inside of another.
    let k = e.group_items(&mut l, 0, &[0, 1]).unwrap();
    assert_eq!(names(&l), "G4");
    // As one thing for other programs, with its picture.
    let x = e.loose_group(&l, 0, &[Item::Object(0)]).unwrap();
    assert_eq!((x.references.len(), x.size), (1, (290., 160.)));
    let (mut m, mut f) = workbook(&[""]);
    f.paste_shape(&mut m, 0, (1, 1), &x).unwrap();
    assert_eq!(names(&reread(&mut f, &m)), "G4");
    // Twice as big, and what it has with it.
    let [x, y, w, h] = boxes(&l)[0].map(|v| v as f64);
    e.move_object(&mut l, 0, k, [x, y, w * 2., h * 2.]).unwrap();
    assert_eq!(e.ungroup_item(&mut l, 0, k).unwrap(), [0, 1]);
    assert_eq!(names(&l), "C G3");
    assert_eq!(e.ungroup_item(&mut l, 0, 1).unwrap(), [1, 2, 3]);
    assert_eq!(names(&l), "C A B img");
    let now = boxes(&l);
    assert_eq!((now[0], now[1], now[2], now[3]), ([420, 240, 160, 80], [20, 40, 160, 80], [220, 140, 160, 80], [0, 0, 60, 60]));
    let r = reread(&mut e, &l);
    assert_eq!((names(&r), boxes(&r)), (names(&l), now));
    assert!(e.ungroup_item(&mut l, 0, 0).is_err() && !l.is_group(0, 9));
    for _ in 0..5 {
        e.undo(&mut l, false);
    }
    assert_eq!((names(&l), boxes(&l)), was);
}
/// What is in a group turned and flipped is seen in the same place out of it.
#[test]
fn a_turned_group_apart() {
    let (mut l, mut e) = three();
    let k = e.group_items(&mut l, 0, &[0, 1]).unwrap();
    e.touch_object(&mut l, 0, k, |t, n, _| {
        let f = anchor(t, n)?.child_mut("grpSp")?.child_mut("grpSpPr")?.child_mut("xfrm")?;
        f.set_attr("rot", "10800000");
        f.set_attr("flipH", "1");
        Some(())
    })
    .unwrap();
    // The box was 10,20 to 190,110. Flipped and upside down, it is only as in a mirror below.
    e.ungroup_item(&mut l, 0, k).unwrap();
    let v: Vec<_> = l.sheets[0].objects.iter().zip(boxes(&l)).filter_map(|(o, b)| if let Content::Shape(s) = &o.content { Some((s.text.clone(), b, s.rotation, s.flip)) } else { None }).collect();
    assert_eq!(v[0], ("A".into(), [10, 70, 80, 40], 180., (true, false)));
    assert_eq!(v[1], ("B".into(), [110, 20, 80, 40], 180., (true, false)));
}
#[test]
fn a_chart_does_not_go_in_a_group() {
    let (mut l, mut e) = three();
    let c = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 1 }, 0).unwrap();
    assert!(!l.can_join(0, c) && l.can_join(0, 0));
    assert!(e.group_items(&mut l, 0, &[0, c]).is_err());
    assert_eq!(l.sheets[0].objects.len(), 4);
}
#[test]
fn copies_of_several() {
    let (mut l, mut e) = three();
    let c = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 1 }, 0).unwrap();
    e.hold_items(&mut l, 0, &[0], Hold::Nothing).unwrap();
    let was = (names(&l), boxes(&l));
    let (new, out) = e.duplicate_items(&mut l, 0, &[Item::Object(0), Item::Object(2), Item::Object(c)], (15., 25.)).unwrap();
    assert_eq!((new.len(), out, names(&l)), (3, 0, "A B C chart A C chart".into()));
    assert_eq!(l.sheets[0].objects[4].anchor.hold(), Hold::Nothing);
    let now = boxes(&l);
    for (a, b) in [(0, 4), (2, 5), (3, 6)] {
        assert_eq!(now[b], [now[a][0] + 15, now[a][1] + 25, now[a][2], now[a][3]]);
    }
    steady(&mut l, &mut e, was);
    // The copy of a chart has a part of its own, and reads the same cells.
    let v = e.copy_items(&l, 0, &[Item::Object(1), Item::Object(c), Item::Control(3)]);
    let (mut m, mut f) = workbook(&[""]);
    let there = f.paste_items(&mut m, 0, (50., 60.), &v, false, "Datos").unwrap();
    assert_eq!((there.len(), names(&m), m.sheets.len()), (2, "B chart".into(), 2));
    let r = reread(&mut f, &m);
    assert_eq!(names(&r), "B chart");
    f.undo(&mut m, false);
    assert_eq!((names(&m), m.sheets.len()), ("".into(), 1));
    assert!(f.paste_items(&mut m, 0, (0., 0.), &Copied::default(), false, "Datos").is_err());
}
#[test]
fn an_only_moved_line_keeps_its_height() {
    let (mut l, mut e) = workbook(&["1"]);
    e.insert_shape(&mut l, 0, [10., 10., 100., 50.], &Shape::new("straightConnector1")).unwrap();
    e.touch_drawing(&mut l, 0, |t, h| {
        let new = Anchor::OneCell(point(h, 10., 10.), 100., 0.);
        let mut e = anchor(t, 0).unwrap().clone();
        put_anchor(t, &mut e, &new, h);
        *anchor(t, 0).unwrap() = e;
        h.objects[0].anchor = new;
        Ok(())
    })
    .unwrap();
    e.place_items(&mut l, 0, &[(Item::Object(0), [30., 40., 100., 0.])]).unwrap();
    assert_eq!(boxes(&l), [[30, 40, 100, 0]]);
    assert_eq!(boxes(&reread(&mut e, &l)), [[30, 40, 100, 0]]);
}
#[test]
fn a_protected_sheet_is_left_as_it_is() {
    let (mut l, mut e) = three();
    Arc::make_mut(&mut l.sheets[0]).protected = true;
    let all = [Item::Object(0), Item::Object(1)];
    assert!(e.remove_items(&mut l, 0, &all).is_err());
    assert!(e.place_items(&mut l, 0, &[(all[0], [1.; 4])]).is_err());
    assert!(e.order_items(&mut l, 0, &[0], Order::Front).is_err());
    assert!(e.group_items(&mut l, 0, &[0, 1]).is_err());
    assert!(e.hold_items(&mut l, 0, &[0], Hold::Moves).is_err());
    assert!(e.duplicate_items(&mut l, 0, &all, (5., 5.)).is_err());
    assert_eq!(names(&l), "A B C");
}
