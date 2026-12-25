use super::*;
use crate::objects_many::{Hold, Item};
use crate::pivot::tests::workbook;

fn near(a: P, b: P) -> bool {
    far(a, b) < 0.6
}
fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
    let b = e.bytes(l).unwrap();
    testdir::package::check("glued lines", &b);
    Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()
}
fn drawing(e: &mut Editor, l: &Workbook) -> String {
    String::from_utf8(ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap()
}
fn ends(l: &Workbook, k: usize) -> [P; 2] {
    l.sheets[0].line_ends(k).unwrap()
}
fn join(object: usize, site: usize) -> Option<Join> {
    Some(Join { object, member: 0, site })
}
/// Two boxes, one to the right of the other and lower, with 100 by 60 pixels.
fn boxes(rtl: bool) -> (Workbook, Editor) {
    let (mut l, mut e) = workbook(&["1;2"]);
    if rtl {
        e.right_to_left(&mut l, 0, true).unwrap();
    }
    e.insert_shape(&mut l, 0, [100., 100., 100., 60.], &Shape::new("rect")).unwrap();
    e.insert_shape(&mut l, 0, [400., 300., 100., 60.], &Shape::new("rect")).unwrap();
    (l, e)
}

#[test]
fn a_line_follows_what_it_is_glued_to() {
    for rtl in [false, true] {
        for preset in ["line", "straightConnector1", "bentConnector3", "curvedConnector3"] {
            let (mut l, mut e) = boxes(rtl);
            // The one that begins at the side that looks to the other: seen from right to left, it is number 1.
            let (a, b) = if rtl { (1, 3) } else { (3, 1) };
            let (at, joins) = l.sheets[0].drop_ends([(198., 131.), (402., 329.)], 10., false);
            assert_eq!((joins, at), ([join(0, a), join(1, b)], [(200., 130.), (400., 330.)]));
            let k = e.insert_line(&mut l, 0, at, joins, &Shape::new(preset)).unwrap();
            let is = |l: &Workbook, a: P, b: P, why: &str| assert!(near(ends(l, k)[0], a) && near(ends(l, k)[1], b), "{preset} {rtl} {why}: {:?}", ends(l, k));
            is(&l, (200., 130.), (400., 330.), "new");
            e.place_items(&mut l, 0, &[(Item::Object(1), [600., 200., 100., 60.])]).unwrap();
            is(&l, (200., 130.), (600., 230.), "moved");
            let r = reread(&mut e, &l);
            is(&r, (200., 130.), (600., 230.), "read");
            assert_eq!(e.line_joins(&r, 0, k), joins);
            // To the other side of it.
            e.place_items(&mut l, 0, &[(Item::Object(1), [10., 400., 60., 60.])]).unwrap();
            is(&l, (200., 130.), (10., 430.), "beside");
            is(&reread(&mut e, &l), (200., 130.), (10., 430.), "beside, read");
            e.undo(&mut l, false);
            is(&l, (200., 130.), (600., 230.), "undone");
            // Turned a quarter, its side is another one.
            e.turn_shape(&mut l, 0, 1, 90.).unwrap();
            is(&l, (200., 130.), if rtl { (650., 280.) } else { (650., 180.) }, "turned");
            is(&reread(&mut e, &l), (200., 130.), if rtl { (650., 280.) } else { (650., 180.) }, "turned, read");
            // Wider columns below.
            e.width(&mut l, 0, 0, 0, 164.).unwrap();
            let [x, y, w, t] = bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor);
            is(&l, (x + w, y + t / 2.), ends(&l, k)[1], "wider");
            assert!(x + w > 250.);
        }
    }
}
#[test]
fn it_lets_go() {
    let (mut l, mut e) = boxes(false);
    let k = e.insert_line(&mut l, 0, [(200., 130.), (400., 330.)], [join(0, 3), join(1, 1)], &Shape::new("line")).unwrap();
    // Without its shape it stays, and what is made later does not take its number.
    e.remove_items(&mut l, 0, &[Item::Object(1)]).unwrap();
    assert_eq!(e.line_joins(&l, 0, k - 1), [join(0, 3), None]);
    assert!(!drawing(&mut e, &l).contains("endCxn"));
    assert!(near(ends(&l, k - 1)[1], (400., 330.)));
    // Moved on its own; with its shape, it is still glued.
    e.place_items(&mut l, 0, &[(Item::Object(0), [150., 150., 100., 60.]), (Item::Object(1), [250., 180., 200., 200.])]).unwrap();
    assert_eq!(e.line_joins(&l, 0, 1), [join(0, 3), None]);
    e.place_items(&mut l, 0, &[(Item::Object(1), [300., 180., 200., 200.])]).unwrap();
    assert_eq!(e.line_joins(&l, 0, 1), [None; 2]);
    assert!(!drawing(&mut e, &l).contains("Cxn "));
    e.undo(&mut l, false);
    assert_eq!(e.line_joins(&l, 0, 1), [join(0, 3), None]);
}
#[test]
fn an_end_moved_by_hand() {
    let (mut l, mut e) = boxes(false);
    e.insert_shape(&mut l, 0, [100., 400., 80., 80.], &Shape::new("ellipse")).unwrap();
    let k = e.insert_line(&mut l, 0, [(200., 130.), (400., 330.)], [join(0, 3), join(1, 1)], &Shape::new("bentConnector3")).unwrap();
    // The ellipse has eight; the one at the top is the first.
    let was = e.line_joins(&l, 0, k);
    let (at, to) = l.sheets[0].drop_end(k, 1, (138., 404.), was, 10.).unwrap();
    assert_eq!((at[1], to), ((140., 400.), [join(0, 3), join(2, 0)]));
    e.set_line_ends(&mut l, 0, k, at, to).unwrap();
    assert!(near(ends(&l, k)[0], (200., 130.)) && near(ends(&l, k)[1], (140., 400.)));
    let of = |l: &Workbook| way_of(line_of(&l.sheets[0].objects[k]).unwrap()).0.unwrap();
    assert_eq!(of(&l), "bentConnector2");
    // In the middle of a shape, to the site that looks to the other end.
    let was = e.line_joins(&l, 0, k);
    let (_, to) = l.sheets[0].drop_end(k, 1, (440., 335.), was, 10.).unwrap();
    assert_eq!(to[1], join(1, 1));
    // Out of everything it is free.
    let (at, to) = l.sheets[0].drop_end(k, 1, (700., 700.), was, 10.).unwrap();
    assert_eq!((at[1], to), ((700., 700.), [join(0, 3), None]));
    e.set_line_ends(&mut l, 0, k, at, to).unwrap();
    assert!(near(ends(&reread(&mut e, &l), k)[1], (700., 700.)));
    assert!(e.set_line_ends(&mut l, 0, 0, at, to).is_err() && e.set_line_ends(&mut l, 0, k, [(f64::NAN, 0.); 2], to).is_err());
}
#[test]
fn what_a_line_is_glued_to() {
    let (l, _) = boxes(false);
    let h = &l.sheets[0];
    // An arrow that points to what is inside of something is left there.
    assert_eq!(h.drop_ends([(300., 40.), (150., 130.)], 8., false), ([(300., 40.), (150., 130.)], [None; 2]));
    assert_eq!(h.drop_ends([(300., 40.), (150., 130.)], 8., true).1, [None, join(0, 3)]);
    // From one to another, both.
    assert_eq!(h.drop_ends([(150., 130.), (450., 330.)], 8., false).1.map(|j| j.map(|j| j.object)), [Some(0), Some(1)]);
    // All inside of one, none.
    assert_eq!(h.drop_ends([(130., 120.), (170., 140.)], 8., true).1, [None; 2]);
}
#[test]
fn copied_together_they_go_on_glued() {
    let (mut l, mut e) = boxes(false);
    e.insert_line(&mut l, 0, [(200., 130.), (400., 330.)], [join(0, 3), join(1, 1)], &Shape::new("line")).unwrap();
    let all = [Item::Object(0), Item::Object(1), Item::Object(2)];
    e.duplicate_items(&mut l, 0, &all, (0., 400.)).unwrap();
    assert_eq!(e.line_joins(&l, 0, 5), [join(3, 3), join(4, 1)]);
    e.move_object(&mut l, 0, 3, [100., 700., 100., 60.]).unwrap();
    assert!(near(ends(&l, 5)[0], (200., 730.)) && near(ends(&l, 2)[0], (200., 130.)));
    // On its own, not.
    e.duplicate_items(&mut l, 0, &all[1..], (0., 800.)).unwrap();
    assert_eq!(e.line_joins(&l, 0, 7), [None, join(6, 1)]);
    // As one group for the other programs, with other numbers.
    let g = e.loose_group(&l, 0, &all).unwrap();
    assert!(g.xml.contains("stCxn id=\"2\" ") || g.xml.contains("id=\"2\" idx=\"3\""), "{}", g.xml);
    // In a group they move with it, and a line from outside follows a member.
    let k = e.group_items(&mut l, 0, &[0, 1, 2]).unwrap();
    let to = l.sheets[0].join_near((400., 330.), 8., None).unwrap().join;
    assert_eq!((to.object, to.site), (k, 1));
    let n = e.insert_line(&mut l, 0, [(50., 600.), (400., 330.)], [None, Some(to)], &Shape::new("line")).unwrap();
    let [x, y, w, t] = bbox(&l.sheets[0], &l.sheets[0].objects[k].anchor);
    e.move_object(&mut l, 0, k, [x + 100., y + 40., w, t]).unwrap();
    assert!(near(ends(&l, n)[1], (500., 370.)), "{:?}", ends(&l, n));
    assert!(near(ends(&reread(&mut e, &l), n)[1], (500., 370.)));
}
/// A file where nothing is where the lines say: only what is touched moves.
#[test]
fn others_are_left_as_they_are() {
    let (mut l, mut e) = boxes(false);
    e.insert_shape(&mut l, 0, [600., 20., 50., 50.], &Shape::new("rect")).unwrap();
    let k = e.insert_line(&mut l, 0, [(180., 170.), (410., 290.)], [None; 2], &Shape::new("bentConnector3")).unwrap();
    e.touch_drawing(&mut l, 0, |t, h| {
        let all = name(t, h, [join(0, 3), join(1, 1)]);
        glue(t, h, k, all);
        Ok(())
    })
    .unwrap();
    let was = drawing(&mut e, &l);
    e.move_object(&mut l, 0, 2, [600., 60., 50., 50.]).unwrap();
    assert!(near(ends(&l, k)[0], (180., 170.)));
    let line = |s: &str| s[s.find("<xdr:cxnSp").unwrap()..s.find("</xdr:cxnSp>").unwrap()].to_string();
    assert_eq!(line(&was), line(&drawing(&mut e, &l)));
    // How it holds to the cells is kept.
    e.hold_items(&mut l, 0, &[k], Hold::Moves).unwrap();
    e.move_object(&mut l, 0, 0, [100., 200., 100., 60.]).unwrap();
    assert!(near(ends(&l, k)[0], (200., 230.)) && l.sheets[0].objects[k].anchor.hold() == Hold::Moves);
}
#[test]
fn rows_put_among_them() {
    let (mut l, mut e) = boxes(false);
    let k = e.insert_line(&mut l, 0, [(200., 130.), (400., 330.)], [join(0, 3), join(1, 1)], &Shape::new("bentConnector3")).unwrap();
    e.insert(&mut l, 0, crate::edit::Axis2::Rows, 6, 3).unwrap();
    let side = |l: &Workbook, n: usize, x: f64| {
        let b = bbox(&l.sheets[0], &l.sheets[0].objects[n].anchor);
        (b[0] + b[2] * x, b[1] + b[3] / 2.)
    };
    let l = reread(&mut e, &l);
    assert!(near(ends(&l, k)[0], side(&l, 0, 1.)) && near(ends(&l, k)[1], side(&l, 1, 0.)), "{:?}", ends(&l, k));
}
#[test]
fn many_lines_in_a_row() {
    let time = |n: usize| {
        let (mut l, mut e) = workbook(&["1"]);
        let one = |x: String| crate::shape_copy::LooseShape { xml: x, references: vec![], size: (50., 20.) };
        let v: Vec<_> = (0..n).map(|k| {
            let x = if k % 2 == 0 { format!("<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"{}\" name=\"a\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp>", k + 2) } else { format!("<xdr:cxnSp><xdr:nvCxnSpPr><xdr:cNvPr id=\"{}\" name=\"a\"/><xdr:cNvCxnSpPr><a:stCxn id=\"{}\" idx=\"3\"/></xdr:cNvCxnSpPr></xdr:nvCxnSpPr><xdr:spPr><a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:cxnSp>", k + 2, k + 1) };
            (one(x), [k as f64, 10. * k as f64, 50., 20.], Hold::Cells)
        }).collect();
        e.paste_shapes(&mut l, 0, &v.iter().map(|x| (&x.0, x.1, x.2)).collect::<Vec<_>>()).unwrap();
        let to: Vec<_> = (0..n).step_by(2).map(|k| (Item::Object(k), [k as f64 + 300., 10. * k as f64, 50., 20.])).collect();
        let t = testdir::CpuTimer::start();
        e.place_items(&mut l, 0, &to).unwrap();
        let t = t.elapsed();
        assert!(near(ends(&l, 1)[0], (350., 10.)), "{:?}", ends(&l, 1));
        t
    };
    let (few, many) = (time(400), time(4000));
    assert!(many < few * 40 + std::time::Duration::from_millis(400), "{few:?} {many:?}");
}
/// Some programs write the lines as any other shape.
#[test]
fn a_line_that_is_not_a_connector() {
    let (mut l, mut e) = boxes(false);
    e.insert_shape(&mut l, 0, [20., 20., 90., 40.], &Shape::new("line")).unwrap();
    let x = drawing(&mut e, &l).replace("cxnSp", "sp").replace("nvCxnSpPr", "nvSpPr").replace("cNvCxnSpPr", "cNvSpPr");
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    q.set("xl/drawings/drawing1.xml", x.into_bytes());
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.set_line_ends(&mut l, 0, 2, [(30., 30.), (300., 200.)], [None; 2]).unwrap();
    assert!(near(ends(&reread(&mut e, &l), 2)[1], (300., 200.)) && !drawing(&mut e, &l).contains("cxnSp"));
    e.set_line_ends(&mut l, 0, 2, [(200., 130.), (400., 330.)], [join(0, 3), join(1, 1)]).unwrap();
    e.move_object(&mut l, 0, 0, [100., 200., 100., 60.]).unwrap();
    let r = reread(&mut e, &l);
    assert!(near(ends(&r, 2)[0], (200., 230.)) && e.line_joins(&r, 0, 2) == [join(0, 3), join(1, 1)]);
}
