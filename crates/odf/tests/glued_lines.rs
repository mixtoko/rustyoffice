//! The lines of a sheet that are glued to its shapes, saved in ODS and read again.
use spreadsheet::edit::Editor;
use spreadsheet::objects_many::Item;
use spreadsheet::shapes::{Outline, Shape};
use spreadsheet::{Content, Sheet, Workbook};

fn book(b: &[u8]) -> Workbook {
    Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
}
fn shape(h: &Sheet, k: usize) -> &Shape {
    if let Content::Shape(s) = &h.objects[k].content { s } else { panic!("{k} is not a shape") }
}

#[test]
fn they_come_back_as_they_were() {
    for rtl in [false, true] {
        let b = spreadsheet::blank::template("Hoja1").write().unwrap();
        let mut l = book(&b);
        let mut e = Editor::new(b, false).unwrap();
        if rtl {
            e.right_to_left(&mut l, 0, true).unwrap();
        }
        for (at, preset) in [([100., 100., 100., 60.], "rect"), ([400., 300., 120., 60.], "ellipse"), ([700., 100., 80., 80.], "triangle"), ([700., 400., 80., 80.], "rect"), ([800., 500., 80., 80.], "star5")] {
            e.insert_shape(&mut l, 0, at, &Shape::new(preset)).unwrap();
        }
        e.turn_shape(&mut l, 0, 1, 30.).unwrap();
        e.group_items(&mut l, 0, &[3, 4]).unwrap();
        // From each site of each one to those of the next.
        let of = |h: &Sheet, p: (f64, f64)| {
            let n = h.join_near(p, 1., None).unwrap();
            (0..n.sites.len()).map(|site| spreadsheet::joints::Join { site, ..n.join }).zip(n.sites.clone()).collect::<Vec<_>>()
        };
        let sites: Vec<_> = [(150., 130.), (460., 330.), (740., 160.), (740., 440.)].iter().flat_map(|p| of(&l.sheets[0], *p)).collect();
        let first = l.sheets[0].objects.len();
        for (k, a) in sites.iter().enumerate() {
            for (n, preset) in [(3, "line"), (4, "bentConnector3"), (6, "curvedConnector3")] {
                let b = &sites[(k + n) % sites.len()];
                e.insert_line(&mut l, 0, [a.1, b.1], [Some(a.0), Some(b.0)], &Shape::new(preset)).unwrap();
            }
        }
        // Then they go a longer way.
        e.place_items(&mut l, 0, &[(Item::Object(0), [300., 600., 100., 60.])]).unwrap();
        let ods = odf::sheets::from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes;
        testdir::package::check("glued lines", &ods);
        let x = odf::sheets::to_xlsx(&ods).unwrap().bytes;
        testdir::package::check("glued lines, read", &x);
        let r = book(&x);
        let (was, now) = (&l.sheets[0], &r.sheets[0]);
        assert_eq!(was.objects.len(), now.objects.len());
        let mut e2 = Editor::new(x, false).unwrap();
        for k in first..was.objects.len() {
            let (a, b) = (shape(was, k), shape(now, k));
            assert_eq!(e.line_joins(&l, 0, k), e2.line_joins(&r, 0, k), "{rtl} {k}");
            let (p, q) = (was.line_ends(k).unwrap(), now.line_ends(k).unwrap());
            for n in 0..2 {
                assert!((p[n].0 - q[n].0).abs() < 1.5 && (p[n].1 - q[n].1).abs() < 1.5, "{rtl} {k}: {p:?} {q:?}");
            }
            let way = |s: &Shape| if let Outline::Preset(p, v) = &s.outline { (p.replace("straightConnector1", "line"), v.first().map_or(50_000., |v| v.1)) } else { panic!() };
            let (x, y) = (way(a), way(b));
            assert!(x.0 == y.0 && (x.1 - y.1).abs() < 1500. || x.0 == "line", "{rtl} {k}: {x:?} {y:?}");
            assert!((a.rotation - b.rotation).abs() < 0.1 && a.flip == b.flip, "{rtl} {k}: {} {:?} {} {:?}", a.rotation, a.flip, b.rotation, b.flip);
        }
    }
}
