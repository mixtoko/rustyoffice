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

fn changed(b: &[u8], part: &str, f: impl Fn(String) -> String) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
    let x = f(String::from_utf8(q.part(part).unwrap()).unwrap());
    q.set(part, x.into_bytes());
    q.write().unwrap()
}
/// A shape at (100, 100) with a line glued to it at (x, y), in XLSX.
fn one(preset: &str, (x, y): (f64, f64)) -> (Vec<u8>, usize) {
    let b = spreadsheet::blank::template("Hoja1").write().unwrap();
    let mut l = book(&b);
    let mut e = Editor::new(b, false).unwrap();
    e.insert_shape(&mut l, 0, [100., 100., 200., 100.], &Shape::new(preset)).unwrap();
    let near = l.sheets[0].join_near((x, y), 1., None).unwrap();
    e.insert_line(&mut l, 0, [near.at, (500., 400.)], [Some(near.join), None], &Shape::new("line")).unwrap();
    (e.bytes(&l).unwrap(), near.join.site)
}
/// `tag`: up to where it ends.
fn cut(x: &str, tag: &str) -> String {
    let a = x.find(tag).unwrap();
    let b = a + x[a..].find('>').unwrap() + 1;
    format!("{}{}", &x[..a], &x[b..])
}

/// LibreOffice numbers the points of a shape of its own, without writing them, and lets people put others.
#[test]
fn a_point_that_is_not_a_side_stays_in_its_place() {
    let r = std::f64::consts::FRAC_1_SQRT_2 / 2.;
    let slant = (100. + 200. * (0.5 - r), 100. + 100. * (0.5 - r));
    let (b, site) = one("ellipse", slant);
    let ods = odf::sheets::from_xlsx(&b).unwrap().bytes;
    let point = |to: &str| changed(&ods, "content.xml", |x| cut(&x, "<draw:glue-point ").replace("draw:start-glue-point=\"4\"", to));
    let start = |b: &[u8]| {
        let l = book(&odf::sheets::to_xlsx(b).unwrap().bytes);
        (l.sheets[0].line_ends(1).unwrap()[0], shape(&l.sheets[0], 1).joins[0])
    };
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1.5 && (a.1 - b.1).abs() < 1.5;
    // One of an ellipse that has no name here: the site that there is where the line begins.
    let odd = point("draw:start-glue-point=\"5\"");
    let (at, join) = start(&odd);
    assert!(near(at, slant) && join.map(|j| j.1) == Some(site as u32), "{at:?} {join:?} {site}");
    let again = odf::sheets::from_xlsx(&odf::sheets::to_xlsx(&odd).unwrap().bytes).unwrap().bytes;
    let c = String::from_utf8(ooxml::Package::from_bytes(again.clone()).unwrap().part("content.xml").unwrap()).unwrap();
    assert!(c.contains("<draw:glue-point ") && c.contains("draw:start-glue-point=\"4\""), "{c}");
    assert!(near(start(&again).0, slant));
    // A quarter of a side of a box is no site: it begins there, by itself.
    let (b, _) = one("rect", (100., 150.));
    let ods = odf::sheets::from_xlsx(&b).unwrap().bytes;
    for named in [true, false] {
        let quarter = changed(&ods, "content.xml", |x| {
            let i = x.find("<draw:connector").unwrap();
            let (shape, line) = x.split_at(i);
            let end = shape.rfind("</draw:custom-shape>").unwrap();
            let point = if named { "<draw:glue-point draw:id=\"7\" svg:x=\"-5cm\" svg:y=\"2.5cm\"/>" } else { "" };
            let y = line.split_once("svg:y1=\"").unwrap().1.split('"').next().unwrap().to_string();
            // A quarter of the height of the box further down, in centimetres.
            let down = format!("{:.4}cm", y.strip_suffix("cm").unwrap().parse::<f64>().unwrap() + 25. * 2.54 / 96.);
            format!("{}{point}{}{}", &shape[..end], &shape[end..], line.replacen(&format!("svg:y1=\"{y}\""), &format!("svg:y1=\"{down}\""), 1).replacen("draw:start-glue-point=\"3\"", "draw:start-glue-point=\"7\"", 1))
        });
        let (at, join) = start(&quarter);
        assert!(near(at, (100., 175.)) && join.is_none(), "{named}: {at:?} {join:?}");
    }
}
/// In a damaged file two lines can have the same number: each one says its own.
#[test]
fn two_lines_with_the_same_number() {
    let (b, site) = one("rect", (100., 150.));
    let part = "xl/drawings/drawing1.xml";
    let twice = changed(&b, part, |x| {
        let a = x.rfind("<xdr:twoCellAnchor").unwrap();
        let line = &x[a..x.rfind("</xdr:wsDr>").unwrap()];
        let loose = { let i = line.find("<a:stCxn").unwrap(); format!("{}{}", &line[..i], &line[i + line[i..].find("/>").unwrap() + 2..]) };
        format!("{}{line}{loose}{}", &x[..a], &x[a + line.len()..])
    });
    let ods = odf::sheets::from_xlsx(&twice).unwrap().bytes;
    let l = book(&odf::sheets::to_xlsx(&ods).unwrap().bytes);
    let joins = |k: usize| shape(&l.sheets[0], k).joins.map(|j| j.map(|j| j.1));
    assert_eq!((joins(1), joins(2)), ([Some(site as u32), None], [None; 2]));
}
