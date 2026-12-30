use super::*;
use crate::objects_copy::Copied;
use crate::pivot::tests::workbook;
use crate::controls::Control;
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
    // Two in one anchor, as in a damaged file: it is said, and nothing changes.
    let (mut l2, before) = (l.clone(), l.sheets[0].objects.len());
    let n = l2.sheets[0].objects[0].n;
    std::sync::Arc::make_mut(&mut l2.sheets[0]).objects[1].n = n;
    assert!(e.group_items(&mut l2, 0, &[0, 1]).is_err());
    assert_eq!(l2.sheets[0].objects.len(), before);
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
    f.paste_shape(&mut m, 0, (1, 1), &x, "D").unwrap();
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
fn a_chart_goes_in_a_group() {
    let (mut l, mut e) = three();
    let c = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 1 }, 0).unwrap();
    let was = (names(&l), boxes(&l));
    let g = e.group_items(&mut l, 0, &[0, c]).unwrap();
    assert_eq!((l.sheets[0].objects.len(), l.sheets[0].charts().count()), (3, 1));
    assert!(!l.can_join(0, 9) && l.is_group(0, g));
    steady(&mut l, &mut e, was);
}
/// Its copy has another part, that reads the same cells in the same workbook and its own data in others.
#[test]
fn a_group_is_copied_with_its_charts() {
    let refs = |l: &Workbook| l.sheets[0].charts().map(|(_, g)| g.series().next().and_then(|s| s.refs[2].clone()).unwrap_or_default()).collect::<Vec<_>>();
    let kinds = |l: &Workbook| l.sheets[0].charts().map(|(_, g)| g.modern.is_some()).collect::<Vec<_>>();
    for modern in [false, true] {
        let (mut l, mut e) = workbook(&["1;2", "3;4"]);
        e.insert_shape(&mut l, 0, [10., 20., 80., 40.], &Shape::new("rect")).unwrap();
        let all = Range { f0: 0, c0: 0, f1: 1, c1: 0 };
        let c = e.insert_chart(&mut l, 0, all, 0).unwrap();
        let c2 = e.insert_chart(&mut l, 0, all, if modern { ooxml::chart::preset::COUNT } else { 2 }).unwrap();
        e.place_items(&mut l, 0, &[(Item::Object(c), [100., 20., 200., 120.]), (Item::Object(c2), [320., 20., 200., 120.])]).unwrap();
        let g = e.group_items(&mut l, 0, &[0, c, c2]).unwrap();
        let was = (names(&l), boxes(&l));
        assert_eq!(kinds(&l), [false, modern]);
        let copied = e.copy_items(&l, 0, &[Item::Object(g)]);
        let alone = e.loose_shape(&l, 0, g).unwrap();
        let (new, out) = e.duplicate_items(&mut l, 0, &[Item::Object(g)], (15., 25.)).unwrap();
        assert_eq!((new.len(), out, l.sheets.len()), (1, 0, 1));
        assert_eq!((kinds(&l), boxes(&l)[1]), (vec![false, modern, false, modern], [25, 45, 510, 120]));
        let r = refs(&l);
        assert!(r[0] == r[2] && r[1] == r[3] && r[0].ends_with("$A$1:$A$2"), "{r:?}");
        // Each has a part of its own.
        let m = reread(&mut e, &l);
        assert_eq!((kinds(&m), refs(&m)), (kinds(&l), r));
        steady(&mut l, &mut e, was);
        // Rows go in above, it is taken away and there is another chart: it is still that one.
        e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
        e.paste_items(&mut l, 0, (0., 0.), &copied, true, "Datos").unwrap();
        assert!(refs(&l).iter().all(|r| r.ends_with("$A$2:$A$3")), "{:?}", refs(&l));
        let all: Vec<_> = (0..l.sheets[0].objects.len()).map(Item::Object).collect();
        e.remove_items(&mut l, 0, &all).unwrap();
        e.insert_chart(&mut l, 0, Range { f0: 1, c0: 1, f1: 2, c1: 1 }, 4).unwrap();
        e.paste_items(&mut l, 0, (0., 0.), &copied, true, "Datos").unwrap();
        let v: Vec<_> = l.sheets[0].charts().map(|(_, g)| g.groups.first().map(|q| q.kind)).collect();
        assert!(v.len() == 3 && v[1] != v[0], "{v:?}");
        // In another workbook, by itself or from another program.
        let mut from = alone.clone();
        for r in &mut from.references {
            if let crate::shape_copy::Reference::Chart(g) = &mut r.1 {
                *g = crate::shape_copy::ChartCopy::new(g.xml.clone(), g.book.clone());
            }
        }
        for way in 0..3 {
            let (mut m, mut f) = workbook(&[""]);
            match way {
                0 => drop(f.paste_items(&mut m, 0, (50., 60.), &copied, false, "Otros").unwrap()),
                1 => drop(f.paste_shape(&mut m, 0, (1, 1), &alone, "Otros").unwrap()),
                _ => drop(f.paste_shape(&mut m, 0, (1, 1), &from, "Otros").unwrap()),
            }
            let r = reread(&mut f, &m);
            for m in [&m, &r] {
                assert_eq!((m.sheets.len(), kinds(m)), (3, vec![false, modern]));
                assert!(refs(m)[0].starts_with("'Otros'!"), "{:?}", refs(m));
                assert!(m.sheets[0].charts().all(|(_, g)| m.drawn_chart(g, 0).series().next().unwrap().values == [Some(1.), Some(3.)]));
            }
            f.undo(&mut m, false);
            assert_eq!((names(&m), m.sheets.len()), ("".into(), 1));
        }
    }
}
/// Several charts copied at once are each its own, also in the file.
#[test]
fn each_chart_copied_is_its_own() {
    let (mut l, mut e) = workbook(&["1;2;3", "4;5;6"]);
    for c in 0..3 {
        e.insert_chart(&mut l, 0, Range { f0: 0, c0: c, f1: 1, c1: c }, 0).unwrap();
    }
    let read = |l: &Workbook| -> Vec<Vec<Option<f64>>> { l.sheets[0].charts().map(|g| g.1.series().flat_map(|s| s.values.clone()).collect()).collect() };
    let items: Vec<Item> = (0..3).map(Item::Object).collect();
    let (new, out) = e.duplicate_items(&mut l, 0, &items, (9., 9.)).unwrap();
    assert_eq!((new.len(), out), (3, 0));
    let shown = read(&l);
    assert!(shown[..3] == shown[3..] && shown[0] != shown[1] && shown[1] != shown[2], "{shown:?}");
    let b = e.bytes(&l).unwrap();
    assert_eq!(ooxml::Package::from_bytes(b).unwrap().names().filter(|n| n.starts_with("xl/charts/chart")).count(), 6);
    assert_eq!(read(&reread(&mut e, &l)), shown);
}
/// With hundreds of them it does not take hundreds of times as long.
#[test]
fn many_charts_of_a_group() {
    let (mut l, mut e) = workbook(&["1;2", "3;4"]);
    e.insert_shape(&mut l, 0, [10., 20., 80., 40.], &Shape::new("rect")).unwrap();
    e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 0 }, 0).unwrap();
    let mut items: Vec<Item> = vec![Item::Object(1)];
    while items.len() < 256 {
        items.extend(e.duplicate_items(&mut l, 0, &items, (9., 9.)).unwrap().0);
    }
    let all: Vec<usize> = (0..l.sheets[0].objects.len()).collect();
    let g = e.group_items(&mut l, 0, &all).unwrap();
    let t = testdir::CpuTimer::start();
    let v = e.copy_items(&l, 0, &[Item::Object(g)]);
    let copied = t.elapsed();
    e.paste_items(&mut l, 0, (0., 0.), &v, true, "Datos").unwrap();
    let here = t.elapsed();
    let (mut m, mut f) = workbook(&[""]);
    f.paste_items(&mut m, 0, (0., 0.), &v, false, "Datos").unwrap();
    let there = t.elapsed();
    assert_eq!((l.sheets[0].charts().count(), m.sheets[0].charts().count(), m.sheets.len()), (512, 256, 257));
    println!("{copied:?} {here:?} {there:?}");
    assert!(there.as_secs() < 12, "{copied:?} {here:?} {there:?}");
}
/// Frames that show the same chart are copied as one: its data goes once to where they go.
#[test]
fn many_frames_of_one_chart() {
    let (mut l, mut e) = workbook(&["1;2", "3;4"]);
    e.insert_shape(&mut l, 0, [10., 20., 80., 40.], &Shape::new("rect")).unwrap();
    e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 0 }, 0).unwrap();
    e.insert_chart(&mut l, 0, Range { f0: 0, c0: 1, f1: 1, c1: 1 }, 0).unwrap();
    let mut items: Vec<Item> = vec![Item::Object(1)];
    while items.len() < 256 {
        items.extend(e.duplicate_items(&mut l, 0, &items, (9., 9.)).unwrap().0);
    }
    let all: Vec<usize> = (0..l.sheets[0].objects.len()).collect();
    let g = e.group_items(&mut l, 0, &all).unwrap();
    let rels = ooxml::parts::rels_path(&e.drawing(0).unwrap());
    ooxml::parts::edit(&mut e.package, &rels, |a| {
        for x in a.root.elems_mut().filter(|x| x.attr("Target").is_some_and(|t| t.contains("charts/chart") && !t.ends_with("/chart2.xml"))) {
            x.set_attr("Target", "../charts/chart1.xml");
        }
        Ok(())
    }).unwrap();
    let t = testdir::CpuTimer::start();
    let v = e.copy_items(&l, 0, &[Item::Object(g)]);
    let (mut m, mut f) = workbook(&[""]);
    f.paste_items(&mut m, 0, (0., 0.), &v, false, "Datos").unwrap();
    let took = t.elapsed();
    let shown = |m: &Workbook| -> Vec<Vec<Option<f64>>> { m.sheets[0].charts().map(|(_, g)| g.series().flat_map(|s| s.values.clone()).collect()).collect() };
    let now = shown(&m);
    assert_eq!((now.len(), m.sheets.len()), (257, 3));
    assert_eq!(now.iter().filter(|v| **v == [Some(1.), Some(3.)]).count(), 256);
    // Each frame has a part of its own, to be changed without the others.
    let b = f.bytes(&m).unwrap();
    assert_eq!(ooxml::Package::from_bytes(b).unwrap().names().filter(|n| n.starts_with("xl/charts/chart")).count(), 257);
    assert_eq!(shown(&reread(&mut f, &m)), now);
    assert!(took.as_secs_f32() < 4., "{took:?}");
}
/// What arrives may say anything of its charts.
#[test]
fn a_group_with_charts_that_are_not() {
    use crate::shape_copy::{ChartCopy, LooseShape, Reference};
    let (mut l, mut e) = workbook(&["1;2", "3;4"]);
    e.insert_shape(&mut l, 0, [10., 20., 80., 40.], &Shape::new("rect")).unwrap();
    e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 0 }, 0).unwrap();
    let g = e.group_items(&mut l, 0, &[0, 1]).unwrap();
    let good = e.loose_shape(&l, 0, g).unwrap();
    let (id, Reference::Chart(chart)) = good.references[0].clone() else { panic!() };
    let with = |r: Vec<(String, Reference)>, xml: String| LooseShape { xml, references: r, ..good.clone() };
    let png = Reference::Picture("png".into(), vec![1, 2]);
    let of = |xml: &[u8]| Reference::Chart(ChartCopy::new(xml.to_vec(), vec![]));
    let blip = good.xml.replacen("<a:prstGeom", &format!("<a:blipFill><a:blip r:embed=\"{id}\"/></a:blipFill><a:prstGeom"), 1);
    let bad = [
        with(vec![], good.xml.clone()),
        with(vec![(id.clone(), png)], good.xml.clone()),
        with(vec![(id.clone(), of(b""))], good.xml.clone()),
        with(vec![(id.clone(), of(b"<a/>"))], good.xml.clone()),
        with(vec![(id.clone(), of(&chart.xml[..chart.xml.len() / 2]))], good.xml.clone()),
        with(good.references.clone(), blip),
    ];
    let was = (names(&l), boxes(&l));
    for (k, x) in bad.iter().enumerate() {
        assert!(e.paste_shape(&mut l, 0, (0, 0), x, "Datos").is_err(), "{k}");
        assert_eq!(((names(&l), boxes(&l)), l.sheets.len()), (was.clone(), 1));
    }
    e.paste_shape(&mut l, 0, (0, 0), &good, "Datos").unwrap();
    reread(&mut e, &l);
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
        put_anchor(t, &mut e, &new, h, None);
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

/// Many big pictures copied at once: each one is looked for among those there are without
/// reading them all, and it is kept once.
#[test]
fn many_pictures_are_copied_quickly() {
    let (mut l, mut e) = workbook(&["1;2"]);
    let big = |k: u32| {
        let mut v = PNG.to_vec();
        let mut x = k + 1;
        v.extend((0..400_000).flat_map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            x.to_le_bytes()
        }));
        v
    };
    for k in 0..40 {
        e.insert_image(&mut l, 0, (k, 0), big(k), "png", (20, 20)).unwrap();
    }
    let items: Vec<Item> = (0..40).map(Item::Object).collect();
    // As when the file has been opened: the parts are compressed.
    let b = e.bytes(&l).unwrap();
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let t = testdir::CpuTimer::start();
    let (new, out) = e.duplicate_items(&mut l, 0, &items, (16., 16.)).unwrap();
    println!("40 pictures: {:?}", t.elapsed());
    assert_eq!((new.len(), out, l.sheets[0].objects.len()), (40, 0, 80));
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    assert_eq!(q.names().filter(|n| n.starts_with("xl/media/")).count(), 40);
    let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    for k in 0..40 {
        let of = |n: usize| if let Content::Image(p) = &m.sheets[0].objects[n].content { p.data.clone() } else { panic!() };
        assert_eq!(of(k), of(k + 40));
    }
}
/// Many objects and many controls moved with one key.
#[test]
fn many_things_move_at_once() {
    let (mut l, mut e) = workbook(&["1;2"]);
    let shapes: Vec<_> = (0..2000).map(|k| named(&k.to_string())).collect();
    e.insert_shape(&mut l, 0, [0., 0., 40., 20.], &shapes[0]).unwrap();
    while l.sheets[0].objects.len() < 2000 {
        let items: Vec<Item> = (0..l.sheets[0].objects.len().min(2000 - l.sheets[0].objects.len())).map(Item::Object).collect();
        e.duplicate_items(&mut l, 0, &items, (30., 20.)).unwrap();
    }
    let items: Vec<(Item, [f64; 4])> = (0..2000).map(|k| (Item::Object(k), l.sheets[0].item_box(Item::Object(k)).map(|b| [b[0] + 8., b[1], b[2], b[3]]).unwrap())).collect();
    let t = testdir::CpuTimer::start();
    e.place_items(&mut l, 0, &items).unwrap();
    println!("2000 shapes move: {:?}", t.elapsed());
    let all: Vec<usize> = (0..2000).collect();
    e.order_items(&mut l, 0, &all[..1000], Order::Front).unwrap();
    println!("and go to the front: {:?}", t.elapsed());
    let g = e.group_items(&mut l, 0, &all).unwrap();
    println!("and are a group: {:?}", t.elapsed());
    e.ungroup_items(&mut l, 0, &[g]).unwrap();
    println!("and are apart: {:?}", t.elapsed());
    e.remove_items(&mut l, 0, &all.iter().map(|k| Item::Object(*k)).collect::<Vec<_>>()).unwrap();
    println!("and go away: {:?}", t.elapsed());
    for k in 0..300 {
        let c = Control { anchor: [0, 0, k, 0, 1, 0, k + 1, 0], kind: crate::controls::Kind::Check, ..Control::default() };
        e.insert_control(&mut l, 0, c).unwrap();
    }
    println!("300 controls: {:?}", t.elapsed());
    let items: Vec<(Item, [f64; 4])> = (0..300).map(|k| (Item::Control(k), l.sheets[0].item_box(Item::Control(k)).map(|b| [b[0] + 64., b[1], b[2], b[3]]).unwrap())).collect();
    let t = testdir::CpuTimer::start();
    e.place_items(&mut l, 0, &items).unwrap();
    println!("300 controls move: {:?}", t.elapsed());
    assert!(t.elapsed().as_millis() < 700, "{:?}", t.elapsed());
    let m = reread(&mut e, &l);
    assert!(m.sheets[0].controls.iter().zip(l.sheets[0].controls.iter()).all(|(a, b)| a.anchor == b.anchor && a.anchor[0] == 1));
}

/// Excel says the cells of a shape that lies on its side as if it had been turned a quarter: with
/// its own, other programs draw it deformed.
#[test]
fn what_lies_on_its_side() {
    for (turn, side) in [(0., false), (30., false), (90., true), (300., true), (45., true), (315., false), (180., false)] {
        let (mut l, mut e) = workbook(&["1"]);
        e.insert_shape(&mut l, 0, [200., 100., 160., 40.], &Shape { rotation: turn, ..named("A") }).unwrap();
        let plain = [[200, 100, 160, 40]];
        assert_eq!((boxes(&l), boxes(&reread(&mut e, &l))), (plain.to_vec(), plain.to_vec()), "{turn}");
        // Its place in the file, that is, reading it as if it was not turned.
        let said = |e: &mut Editor, l: &Workbook| {
            let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
            let x = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap();
            let i = x.find(" rot=\"").map_or((0, 0), |i| (i, i + 6 + x[i + 6..].find('"').unwrap() + 1));
            q.set("xl/drawings/drawing1.xml", format!("{}{}", &x[..i.0], &x[i.1..]).into_bytes());
            boxes(&Workbook::from_package(&mut q, &mut |_| {}).unwrap())
        };
        assert_eq!(said(&mut e, &l), if side { [[260, 40, 40, 160]] } else { plain }, "{turn}");
        // Moving it says it in the same way.
        e.place_items(&mut l, 0, &[(Item::Object(0), [210., 120., 160., 40.])]).unwrap();
        assert_eq!(said(&mut e, &l), if side { [[270, 60, 40, 160]] } else { [[210, 120, 160, 40]] }, "{turn}");
        assert_eq!(boxes(&reread(&mut e, &l)), [[210, 120, 160, 40]]);
        e.hold_items(&mut l, 0, &[0], Hold::Moves).unwrap();
        assert_eq!(boxes(&reread(&mut e, &l)), [[210, 120, 160, 40]], "{turn}");
        // From wide to tall.
        e.place_items(&mut l, 0, &[(Item::Object(0), [210., 220., 40., 160.])]).unwrap();
        assert_eq!(boxes(&reread(&mut e, &l)), [[210, 220, 40, 160]], "{turn}");
    }
}
/// When the cells change their size, what lies on its side over them is, read again, what was on screen: it is the
/// box that it seems to have that grows with them. One partly over the edge of the sheet, too.
#[test]
fn what_lies_on_its_side_grows_as_its_cells() {
    for turn in [30., 60., 90., 300.] {
        for hold in [Hold::Cells, Hold::Moves, Hold::Nothing] {
            for at in [[200., 100., 160., 40.], [200., 100., 40., 160.], [10., 200., 40., 160.], [200., 5., 160., 40.], [200., 100., 90., 90.]] {
                let (mut l, mut e) = workbook(&["1"]);
                e.insert_shape(&mut l, 0, at, &Shape { rotation: turn, ..named("A") }).unwrap();
                e.hold_items(&mut l, 0, &[0], hold).unwrap();
                let about = |l: &Workbook| bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor);
                let near = |a: [f64; 4], b: [f64; 4], what: &str| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1.5), "{turn} {hold:?} {at:?} {what}: {a:?} / {b:?}");
                near(about(&l), at, "put");
                near(about(&reread(&mut e, &l)), at, "put, read");
                let was = about(&l);
                e.width(&mut l, 0, 3, 3, 24.).unwrap();
                near(about(&reread(&mut e, &l)), about(&l), "wider");
                e.height(&mut l, 0, 5, 9, 45.).unwrap();
                near(about(&reread(&mut e, &l)), about(&l), "taller");
                if hold != Hold::Cells {
                    near([about(&l)[2], about(&l)[3], 0., 0.], [was[2], was[3], 0., 0.], "its size");
                }
                if hold == Hold::Nothing {
                    near(about(&l), was, "its place");
                }
                // The rows that come before it take it down, as it is.
                let [x, y, w, t] = about(&l);
                e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
                let down = if hold == Hold::Nothing { 0. } else { 20. };
                if at[0] > 100. && at[1] > 50. {
                    near(about(&l), [x, y + down, w, t], "a row more");
                }
                near(about(&reread(&mut e, &l)), about(&l), "a row more, read");
                e.height(&mut l, 0, 5, 9, 12.).unwrap();
                near(about(&reread(&mut e, &l)), about(&l), "lower");
                e.place_items(&mut l, 0, &[(Item::Object(0), at)]).unwrap();
                near(about(&reread(&mut e, &l)), at, "put again");
                assert_eq!(l.sheets[0].objects[0].anchor.hold(), hold);
            }
        }
    }
}
/// As LibreOffice reads them, one cell or a place say where the box that it seems to have begins, and how big that
/// one is.
#[test]
fn what_lies_on_its_side_with_one_cell() {
    let (mut l, mut e) = workbook(&["1"]);
    e.insert_shape(&mut l, 0, [200., 100., 160., 40.], &Shape { rotation: 90., ..named("A") }).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap();
    let (i, j) = (x.find("<xdr:from>").unwrap(), x.find("</xdr:to>").unwrap() + 9);
    let k = x.find("<xdr:to>").unwrap();
    let ext = |w: u32, t: u32| format!("<xdr:ext cx=\"{}\" cy=\"{}\"/>", w * 9525, t * 9525);
    let pos = format!("<xdr:pos x=\"{}\" y=\"{}\"/>", 260 * 9525, 40 * 9525);
    for (kind, start) in [("oneCell", &x[i..k]), ("absolute", &pos)] {
        let of = |x: &str| x.replace("twoCellAnchor", &format!("{kind}Anchor")).into_bytes();
        for (size, is) in [(ext(40, 160), [200, 100, 160, 40]), (ext(160, 40), [260, 40, 160, 40])] {
            q.set("xl/drawings/drawing1.xml", of(&format!("{}{start}{size}{}", &x[..i], &x[j..])));
            assert_eq!(boxes(&Workbook::from_package(&mut q, &mut |_| {}).unwrap()), [is], "{kind}");
        }
    }
}
/// The files of before said the cells as if nothing was turned, and they are read as they were.
#[test]
fn what_lies_on_its_side_in_an_older_file() {
    let (mut l, mut e) = workbook(&["1"]);
    e.insert_shape(&mut l, 0, [200., 100., 160., 40.], &named("A")).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap();
    q.set("xl/drawings/drawing1.xml", x.replace("<a:xfrm>", "<a:xfrm rot=\"5400000\">").into_bytes());
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    assert_eq!(boxes(&l), [[200, 100, 160, 40]]);
}
/// A chart that many frames show is read once.
#[test]
fn frames_of_the_same_chart_share_it() {
    let (mut l, mut e) = workbook(&["1;2", "3;4"]);
    e.insert_chart(&mut l, 0, crate::Range { f0: 0, c0: 0, f1: 1, c1: 1 }, 0).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let part = "xl/drawings/drawing1.xml";
    let x = String::from_utf8(q.part(part).unwrap().to_vec()).unwrap();
    let (i, j) = (x[..x.find("Anchor").unwrap()].rfind('<').unwrap(), x.rfind("</").unwrap());
    q.set(part, format!("{}{}", &x[..i], x[i..j].repeat(300) + &x[j..]).into_bytes());
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let charts: Vec<_> = l.sheets[0].objects.iter().filter_map(|o| if let Content::Chart(g) = &o.content { Some(g) } else { None }).collect();
    assert!(charts.len() == 300 && charts.iter().all(|g| std::sync::Arc::ptr_eq(g, charts[0])));
}
/// Turning one leaves it where it was, and says its cells as when it is born turned.
#[test]
fn turned_afterwards() {
    let drawing = |e: &mut Editor, l: &Workbook| {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap()
    };
    let cells = |x: &str| x[x.find("<xdr:from>").unwrap()..x.find("</xdr:to>").unwrap()].to_string();
    for turn in [30., 90., 200., 300., 0.] {
        let (mut l, mut e) = workbook(&["1"]);
        e.insert_shape(&mut l, 0, [200., 100., 160., 40.], &named("A")).unwrap();
        e.turn_shape(&mut l, 0, 0, 45.).unwrap();
        e.turn_shape(&mut l, 0, 0, turn - 360.).unwrap();
        let (mut m, mut d) = workbook(&["1"]);
        d.insert_shape(&mut m, 0, [200., 100., 160., 40.], &Shape { rotation: turn, ..named("A") }).unwrap();
        assert_eq!(cells(&drawing(&mut e, &l)), cells(&drawing(&mut d, &m)), "{turn}");
        for l in [reread(&mut e, &l), l] {
            assert_eq!(boxes(&l), [[200, 100, 160, 40]]);
            assert!(matches!(&l.sheets[0].objects[0].content, Content::Shape(s) if (s.rotation - turn).abs() < 0.001), "{turn}");
        }
    }
    let (mut l, mut e) = workbook(&["1"]);
    e.insert_shape(&mut l, 0, [200., 100., 160., 0.], &Shape::new("line")).unwrap();
    assert!(e.turn_shape(&mut l, 0, 0, 30.).is_err());
}
/// What is seen of each shape: its text, the centre of its box, its size, its turn and its sides.
fn seen(l: &Workbook) -> Vec<(String, [i64; 4], i64, (bool, bool))> {
    let h = &l.sheets[0];
    let one = |c: &Content, b: [f32; 4]| if let Content::Shape(s) = c { Some((s.text.clone(), b.map(|v| v.round() as i64), s.rotation.round() as i64, s.flip)) } else { None };
    let mut v = vec![];
    for o in &h.objects {
        let b = bbox(h, &o.anchor).map(|v| v as f32);
        match &o.content {
            Content::Group(g) => v.extend(g.placed(b).filter_map(|(b, c)| one(&c, b))),
            c => v.extend(one(c, b)),
        }
    }
    v
}
/// A group is turned as one, and what it has goes with it, also when it is made bigger, saved and taken apart.
#[test]
fn a_group_is_turned() {
    let (mut l, mut e) = three();
    let k = e.group_items(&mut l, 0, &[0, 1]).unwrap();
    // The box is 10,20 to 190,110: its centre is 100,65.
    e.turn_shape(&mut l, 0, k, 90.).unwrap();
    let now = seen(&l);
    let of = |t: &str| now.iter().find(|x| x.0 == t).unwrap().clone();
    assert_eq!((of("A").1, of("A").2), ([85, -5, 80, 40], 90));
    assert_eq!((of("B").1, of("B").2), ([35, 95, 80, 40], 90));
    assert_eq!(l.sheets[0].objects[k].content.turn(), Some(90.));
    assert_eq!(seen(&reread(&mut e, &l)), now);
    e.undo(&mut l, false).unwrap();
    assert_eq!(l.sheets[0].objects[k].content.turn(), Some(0.));
    e.undo(&mut l, true).unwrap();
    // Made bigger, they go on being where they were in it.
    e.place_items(&mut l, 0, &[(Item::Object(k), [200., 200., 360., 90.])]).unwrap();
    let big = seen(&l);
    assert_eq!(seen(&reread(&mut e, &l)), big);
    e.ungroup_item(&mut l, 0, k).unwrap();
    let mut apart = seen(&l);
    let mut big = big;
    apart.sort();
    big.sort();
    assert_eq!(apart, big);
}
/// Several are turned around the centre of all of them in one step; a straight line by its ends.
#[test]
fn several_are_turned_together() {
    let (mut l, mut e) = workbook(&["1;2"]);
    e.insert_shape(&mut l, 0, [100., 100., 80., 40.], &named("A")).unwrap();
    e.insert_shape(&mut l, 0, [220., 100., 80., 40.], &named("B")).unwrap();
    let line = e.insert_shape(&mut l, 0, [180., 100., 40., 40.], &Shape::new("line")).unwrap();
    let g = e.insert_picture(&mut l, 0, (0, 0), PNG.to_vec(), None, "png", (20, 20)).unwrap();
    e.place_items(&mut l, 0, &[(Item::Object(g), [190., 110., 20., 20.])]).unwrap();
    let was = (boxes(&l), seen(&l));
    e.turn_together(&mut l, 0, &[0, 1, line, g], 90.).unwrap();
    // The centre is 200,120.
    assert_eq!(boxes(&l), [[160, 40, 80, 40], [160, 160, 80, 40], [180, 100, 40, 40], [190, 110, 20, 20]]);
    let v = seen(&l);
    assert_eq!([(v[0].2, v[0].3), (v[2].2, v[2].3)], [(90, (false, false)), (0, (true, false))]);
    assert_eq!(l.sheets[0].objects[g].content.turn(), Some(90.));
    let r = reread(&mut e, &l);
    assert_eq!((boxes(&r), seen(&r)), (boxes(&l), v));
    e.undo(&mut l, false).unwrap();
    assert_eq!((boxes(&l), seen(&l)), was);
    // At the edge, all of them move so that none goes out.
    e.place_items(&mut l, 0, &[(Item::Object(0), [0., 0., 80., 40.]), (Item::Object(1), [120., 0., 80., 40.])]).unwrap();
    e.turn_together(&mut l, 0, &[0, 1], 90.).unwrap();
    assert_eq!(boxes(&l)[..2], [[60, 0, 80, 40], [60, 120, 80, 40]]);
    // A chart does not turn, nor what is not there.
    let c = e.insert_chart(&mut l, 0, Range { f0: 0, c0: 0, f1: 0, c1: 1 }, 0).unwrap();
    assert!(e.turn_together(&mut l, 0, &[0, c], 10.).is_err() && e.turn_together(&mut l, 0, &[0, 99], 10.).is_err());
    assert!(e.turn_together(&mut l, 0, &[0, 1], f32::NAN).is_err());
}
/// Many at once, and groups inside of groups, do not take long.
#[test]
fn turning_many_is_quick() {
    let (mut l, mut e) = workbook(&["1"]);
    let one = |k: usize| format!("<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"{}\" name=\"s\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"190500\" cy=\"95250\"/></a:xfrm><a:prstGeom prst=\"rect\"/></xdr:spPr></xdr:sp>", k + 2, k % 60 * 200_000, k / 60 * 100_000);
    let anchor = |x: String| format!("<xdr:absoluteAnchor><xdr:pos x=\"9525000\" y=\"9525000\"/><xdr:ext cx=\"190500\" cy=\"95250\"/>{x}<xdr:clientData/></xdr:absoluteAnchor>");
    let deep = (0..18).fold((0..1900).map(one).collect::<String>(), |x, _| format!("<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id=\"9\" name=\"g\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm rot=\"600000\" flipH=\"1\"><a:off x=\"0\" y=\"0\"/><a:ext cx=\"190500\" cy=\"95250\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"190500\" cy=\"95250\"/></a:xfrm></xdr:grpSpPr>{x}</xdr:grpSp>"));
    let all: String = (0..4000).map(|k| anchor(one(k))).chain([anchor(deep)]).collect();
    e.insert_shape(&mut l, 0, [10., 10., 20., 20.], &named("x")).unwrap();
    let mut p = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let d = String::from_utf8(p.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap();
    p.set("xl/drawings/drawing1.xml", d.replace("</xdr:wsDr>", &(all + "</xdr:wsDr>")).into_bytes());
    let mut l = Workbook::from_package(&mut p, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(p).unwrap();
    let n = l.sheets[0].objects.len();
    assert_eq!(n, 4002);
    let items: Vec<usize> = (0..n).collect();
    let t = testdir::CpuTimer::start();
    e.turn_together(&mut l, 0, &items, 33.).unwrap();
    e.settle_items(&mut l, 0, &[], &[], None, Some((&items[1..], 50.))).unwrap();
    println!("turned {:?}", t.elapsed());
    let Content::Group(g) = &l.sheets[0].objects[n - 1].content else { panic!() };
    for _ in 0..20 {
        assert!(g.placed([0., 0., 20., 10.]).all(|m| m.0.iter().all(|v| v.is_finite())));
    }
    println!("all {:?}", t.elapsed());
    assert!(t.elapsed().as_millis() < 6_000, "{:?}", t.elapsed());
}
/// LibreOffice has the columns a little wider than here: what does not follow the cells was smaller and more to
/// the left with each row put here.
#[test]
fn what_does_not_follow_the_cells_keeps_its_box_when_rows_come() {
    let (mut l, mut e) = workbook(&["1"]);
    e.insert_shape(&mut l, 0, [500., 40., 110., 50.], &named("x")).unwrap();
    for (says, name) in [("absolute", "absoluteAnchor"), ("oneCell", "oneCellAnchor")] {
        let mut p = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let d = String::from_utf8(p.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap();
        let head = d.split("<xdr:twoCellAnchor").nth(1).unwrap().split('>').next().unwrap();
        let wider = |k: &str, v: f64, x: String| x.replace(&format!("{k}=\"{}\"", v * 9525.), &format!("{k}=\"{}\"", v * 10_000.));
        let d = wider("cx", 110., d.replace(&format!("<xdr:twoCellAnchor{head}>"), &format!("<xdr:twoCellAnchor editAs=\"{says}\">"))).replace("<a:off x=\"0\" y=\"0\"/>", "<a:off x=\"5000000\" y=\"381000\"/>");
        assert!(d.contains("x=\"5000000\"") && d.contains("cx=\"1100000\""), "{d}");
        p.set("xl/drawings/drawing1.xml", d.clone().into_bytes());
        // What is not a measure is not taken for one.
        let mut odd = ooxml::Package::from_bytes(p.write().unwrap()).unwrap();
        odd.set("xl/drawings/drawing1.xml", ["cx=\"1100000\"", "x=\"5000000\""].iter().fold(d, |d, k| d.replace(k, &format!("{}=\"inf\"", k.split('=').next().unwrap()))).into_bytes());
        let after = |mut p: ooxml::Package| {
            let mut l = Workbook::from_package(&mut p, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(p).unwrap();
            for _ in 0..3 {
                e.insert(&mut l, 0, Axis2::Rows, 3, 1).unwrap();
            }
            let mut p = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            String::from_utf8(p.part("xl/drawings/drawing1.xml").unwrap().to_vec()).unwrap()
        };
        let x = after(odd);
        let own = x.split("<xdr:sp ").next().unwrap();
        assert!(own.contains(name) && own.contains(&format!("<xdr:ext cx=\"{}\"", 110 * 9525)) && !own.contains("inf"), "{x}");
        let d = after(p);
        assert!(d.contains(name) && d.contains("<xdr:ext cx=\"1100000\""), "{d}");
        assert!(says != "absolute" || d.contains("<xdr:pos x=\"5000000\""), "{d}");
    }
}

/// In a damaged file two objects may be of the same anchor.
#[test]
fn two_that_share_an_anchor_go_once() {
    let (mut l, mut e) = three();
    Arc::make_mut(&mut l.sheets[0]).objects[1].n = 0;
    e.remove_items(&mut l, 0, &[Item::Object(0), Item::Object(1)]).unwrap();
    assert_eq!(names(&l), "C");
    // The anchor of the second one is still there, before that of the third.
    assert_eq!(l.sheets[0].objects[0].n, 1);
}
