use super::*;

const SP: &str = "<xdr:sp xmlns:xdr=\"x\" xmlns:a=\"a\"><xdr:spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>FILL<a:ln w=\"12700\" cap=\"rnd\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>LINE</a:ln></xdr:spPr></xdr:sp>";

fn read(fill: &str, line: &str) -> Shape {
    Shape::read(&Node::read(SP.replace("FILL", fill).replace("LINE", line).as_bytes()).unwrap(), &Theme::default())
}
/// What is seen through a shape is not mixed with white, and a plain one is drawn as always.
#[test]
fn the_look_of_a_shape_is_read() {
    let s = read("<a:solidFill><a:srgbClr val=\"0000FF\"><a:alpha val=\"40000\"/></a:srgbClr></a:solidFill>", "");
    assert_eq!((s.fill, s.opacity, s.background()), (Some(0xFF), (0.4, 1.), Some(0x9999FF)));
    assert!(s.look.is_some());
    let s = read("<a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill>", "<a:prstDash val=\"solid\"/>");
    assert!(s.look.is_none() && s.dash.is_none() && s.opacity == (1., 1.));
    let s = read("<a:noFill/>", "<a:prstDash val=\"sysDash\"/>");
    assert!(s.look.is_some() && s.dash == Some("sysDash"));
    assert!(read("<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst></a:gradFill>", "").look.is_some());
}
/// The transparency of a gradient is told, and another one leaves its colours and its direction.
#[test]
fn a_gradient_keeps_its_colours_with_another_transparency() {
    const GRADIENT: &str = "<a:gradFill><a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"0000FF\"><a:alpha val=\"70000\"/></a:srgbClr></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"00FF00\"><a:alpha val=\"70000\"/></a:srgbClr></a:gs></a:gsLst><a:lin ang=\"5400000\" scaled=\"0\"/></a:gradFill>";
    assert_eq!(read(GRADIENT, "").opacity.0, 0.7);
    let mut q = crate::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.insert_shape(&mut l, 0, [10., 10., 100., 50.], &Shape { fill: Some(0x123456), ..Shape::new("rect") }).unwrap();
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let x = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    let (i, end) = (x.find("<a:solidFill").unwrap(), "</a:solidFill>");
    let j = i + x[i..].find(end).unwrap() + end.len();
    q.set("xl/drawings/drawing1.xml", (x[..i].to_string() + &GRADIENT.replace("<a:gradFill", &format!("<a:gradFill xmlns:a=\"{DML}/main\"")) + &x[j..]).into_bytes());
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let of = |l: &Workbook| match &l.sheets[0].objects[0].content {
        Content::Shape(s) => Shape::clone(s),
        _ => panic!(),
    };
    let xml = |e: &mut Editor, l: &Workbook| String::from_utf8(ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    assert_eq!(of(&l).opacity.0, 0.7);
    let first = xml(&mut e, &l);
    let s = Shape { opacity: (0.2, 1.), ..of(&l) };
    e.change_shape(&mut l, 0, 0, &s).unwrap();
    let x = xml(&mut e, &l);
    assert!(x.matches("val=\"20000\"/>").count() == 2 && x.contains("0000FF") && x.contains("00FF00") && x.contains("ang=\"5400000\"") && !x.contains("70000"), "{x}");
    assert_eq!(of(&l).opacity.0, 0.2);
    e.undo(&mut l, false).unwrap();
    assert_eq!((xml(&mut e, &l), of(&l).opacity.0), (first, 0.7));
}
/// Changing one thing of the line or of the fill leaves the rest as the file says it.
#[test]
fn what_is_not_changed_stays() {
    let mut q = crate::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    let made = Shape { opacity: (0.5, 1.), dash: Some("dash"), ..Shape::new("rect") };
    let k = e.insert_shape(&mut l, 0, [10., 10., 100., 50.], &made).unwrap();
    let of = |l: &Workbook| match &l.sheets[0].objects[k].content {
        Content::Shape(s) => Shape::clone(s),
        _ => panic!(),
    };
    let xml = |e: &mut Editor, l: &Workbook| String::from_utf8(ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap().replace(&format!(" xmlns:a=\"{DML}/main\""), "");
    // As soon as it is put, it is seen so.
    assert!(of(&l).look.is_some() && of(&l).opacity == (0.5, 1.));
    let s = Shape { width: 4., ..of(&l) };
    e.change_shape(&mut l, 0, k, &s).unwrap();
    let x = xml(&mut e, &l);
    assert!(x.contains("w=\"38100\"") && x.contains("prstDash val=\"dash\"") && x.contains("alpha val=\"50000\""), "{x}");
    let s = Shape { opacity: (0.25, 0.75), ..of(&l) };
    e.change_shape(&mut l, 0, k, &s).unwrap();
    let x = xml(&mut e, &l);
    assert!(x.contains("alpha val=\"25000\"") && x.contains("alpha val=\"75000\"") && !x.contains("alpha val=\"50000\"") && x.contains("prstDash val=\"dash\""), "{x}");
    let s = Shape { dash: None, border: Some(0x00FF00), opacity: (1., 1.), ..of(&l) };
    e.change_shape(&mut l, 0, k, &s).unwrap();
    let x = xml(&mut e, &l);
    assert!(!x.contains("alpha") && !x.contains("prstDash") && x.contains("00FF00") && x.contains("w=\"38100\""), "{x}");
    assert!(of(&l).look.is_none());
    (0..3).for_each(|_| assert!(e.undo(&mut l, false).is_some()));
    assert_eq!((of(&l).dash, of(&l).opacity, of(&l).width.round()), (Some("dash"), (0.5, 1.), 1.));
}
