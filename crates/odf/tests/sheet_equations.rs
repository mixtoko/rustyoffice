//! The equations over the cells between XLSX and ODS: one on its own is a formula of LibreOffice, and among words it
//! goes as the letters it says, with itself behind.
use ooxml::text_edit::{self, BodyPos};
use ooxml::Package;
use presentation::equation::{read_syntax, write_syntax};
use spreadsheet::edit::Editor;
use spreadsheet::shapes::Shape;
use spreadsheet::{Content, Workbook};

const DRAWING: &str = "xl/drawings/drawing1.xml";

fn open(b: &[u8]) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
fn new() -> (Workbook, Editor) {
    open(&spreadsheet::blank::template("Hoja1").write().unwrap())
}
/// A shape with that equation after those words.
fn put(l: &mut Workbook, e: &mut Editor, at: [f64; 4], words: &str, f: &str, plain: bool) -> usize {
    let s = Shape { text: words.into(), ..Shape::new("rect") };
    let s = if plain { Shape { fill: None, border: None, ..s } } else { s };
    let mut t = spreadsheet::equations::body_of(&s);
    let mut x = t.root.clone();
    let (pre, end) = (text_edit::pre(&x), BodyPos { p: 0, i: words.len() });
    presentation::edit::insert_in(&mut t, &mut x, end, end, &read_syntax(f), &[text_edit::TextFormat::Size(16.)], &pre);
    e.insert_written(l, 0, at, &s, &x).unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap()).unwrap()
}
fn ods(x: &[u8]) -> Vec<u8> {
    let b = odf::sheets::from_xlsx(x).unwrap().bytes;
    testdir::package::check("equations in ODS", &b);
    b
}
fn xlsx(b: &[u8]) -> Vec<u8> {
    let b = odf::sheets::to_xlsx(b).unwrap().bytes;
    testdir::package::check("equations in XLSX", &b);
    b
}
fn shapes(b: &[u8]) -> Vec<Shape> {
    fn of(c: &Content, v: &mut Vec<Shape>) {
        match c {
            Content::Shape(s) => v.push((**s).clone()),
            Content::Group(g) => g.members.iter().for_each(|m| of(&m.1, v)),
            _ => {}
        }
    }
    let mut v = vec![];
    open(b).0.sheets[0].objects.iter().for_each(|o| of(&o.content, &mut v));
    v
}
/// What each equation of a sheet says, as it is typed.
fn typed(b: &[u8]) -> Vec<String> {
    let mut v = vec![];
    for w in shapes(b).iter().filter_map(|s| s.written.as_ref()) {
        w.body.walk(&mut |n| if n.is("m") { v.push(write_syntax(&presentation::equation::read(n))) });
    }
    v
}

#[test]
fn alone_among_words_turned_and_in_a_group() {
    let (mut l, mut e) = new();
    put(&mut l, &mut e, [100., 100., 200., 100.], "", "{a + b} over 2", true);
    let turned = put(&mut l, &mut e, [500., 100., 200., 100.], "", "sqrt x", true);
    e.turn_shape(&mut l, 0, turned, 30.).unwrap();
    put(&mut l, &mut e, [100., 300., 200., 100.], "Mean ", "x^2", false);
    let a = put(&mut l, &mut e, [100., 500., 100., 50.], "", "%alpha + 1", true);
    let b = put(&mut l, &mut e, [250., 500., 100., 50.], "See ", "y_1", false);
    e.group_items(&mut l, 0, &[a, b]).unwrap();
    let x = e.bytes(&l).unwrap();
    let all = typed(&x);
    assert_eq!(all.len(), 5);
    let o = ods(&x);
    let c = part(&o, "content.xml");
    assert_eq!((c.matches("<draw:object ").count(), c.matches(" ro:math=").count()), (3, 2), "{c}");
    assert!(c.contains(">x^2</text:span>") && part(&o, "Formula 1/content.xml").contains("{a + b} over 2"), "{c}");
    // Without a style of its own LibreOffice paints its frame.
    assert!(c.matches("draw:style-name=\"grFrame\"").count() == 3 && c.contains("style:name=\"grFrame\""), "{c}");
    let back = xlsx(&o);
    let d = part(&back, DRAWING);
    assert_eq!(typed(&back), all);
    // In pairs: those on their own with a picture, and the others with their letters.
    assert_eq!((d.matches("Requires=\"a14\"").count(), d.matches("<a:blip ").count(), d.matches("</m:oMathPara>").count()), (5, 3, 3), "{d}");
    // LibreOffice turns pictures, and not what fills a box.
    assert_eq!(d.matches("<xdr:pic>").count(), 1, "{d}");
    assert!(!d.contains("{who}") && !d.contains("{seen}") && d.contains("rot=\"1800000\""), "{d}");
    assert!(d.split("Fallback>").any(|x| x.contains("Mean ") && x.contains(">x^2<") && !x.contains("oMath")), "{d}");
    // From there on nothing moves.
    let again = ods(&back);
    let places = |b: &[u8]| -> Vec<[f64; 4]> {
        let h = open(b).0.sheets.remove(0);
        h.objects.iter().map(|o| spreadsheet::objects::bbox(&h, &o.anchor)).collect()
    };
    let last = xlsx(&again);
    for (p, q) in places(&back).iter().zip(&places(&last)) {
        assert!(p.iter().zip(q).all(|(p, q)| (p - q).abs() < 1.), "{p:?} {q:?}");
    }
    assert_eq!(typed(&last), all);
}
/// In the middle of its shape, where it was seen.
#[test]
fn its_place_is_where_it_was_seen() {
    let (mut l, mut e) = new();
    put(&mut l, &mut e, [96., 96., 384., 192.], "", "x", true);
    let c = part(&ods(&e.bytes(&l).unwrap()), "content.xml");
    let f = c.split("<draw:frame ").nth(1).unwrap().split('>').next().unwrap();
    let n = |k: &str| f.split(&format!("{k}=\"")).nth(1).unwrap().split("cm").next().unwrap().parse::<f64>().unwrap();
    // 384 pixels are 10,16 cm.
    assert!(n("svg:width") < 2. && n("svg:height") < 2., "{f}");
    let (x, y) = (n("svg:x") + n("svg:width") / 2., n("svg:y") + n("svg:height") / 2.);
    assert!((x - 5.08).abs() < 1.8 && (y - 2.54).abs() < 0.6, "{x} {y} {f}");
}

const SPACES: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"";
fn math(typed: &str, inside: &str) -> String {
    format!("<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><semantics>{inside}<annotation encoding=\"StarMath 5.0\">{typed}</annotation></semantics></math>")
}
/// An ODS with that in its first cell, and those formulas.
fn file(cell: &str, formulas: &[&str]) -> Vec<u8> {
    let mut q = Package::from_bytes(ods(&spreadsheet::blank::template("H").write().unwrap())).unwrap();
    q.set("content.xml", format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content {SPACES} office:version=\"1.3\"><office:body><office:spreadsheet><table:table table:name=\"H\"><table:table-row><table:table-cell>{cell}</table:table-cell></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>").into_bytes());
    for (k, m) in formulas.iter().enumerate() {
        q.set(&format!("Object {}/content.xml", k + 1), m.as_bytes().to_vec());
        q.set(&format!("Object {}/settings.xml", k + 1), b"<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\"><office:settings><config:config-item-set config:name=\"ooo:configuration-settings\"><config:config-item config:name=\"BaseFontHeight\" config:type=\"short\">14</config:config-item><config:config-item config:name=\"RelativeIndexes\" config:type=\"short\">70</config:config-item></config:config-item-set></office:settings></office:document-settings>".to_vec());
    }
    q.write().unwrap()
}
fn frame(k: usize) -> String {
    format!("<draw:frame draw:name=\"F{k}\" svg:x=\"2cm\" svg:y=\"1cm\" svg:width=\"1.5cm\" svg:height=\"1.1cm\"><draw:object xlink:href=\"./Object {k}\"/></draw:frame>")
}

#[test]
fn one_of_libreoffice_is_an_equation_and_goes_back_as_it_was() {
    let b = file(&frame(1), &[&math("{a}  over {b} ~", "<mfrac><mi>a</mi><mi>b</mi></mfrac>")]);
    let x = xlsx(&b);
    assert_eq!(typed(&x), ["a over b ~"]);
    let (mut l, mut e) = open(&x);
    assert!(part(&x, DRAWING).contains("name=\"F1\""));
    // What was typed for it, its settings and its place, also when something else is changed.
    e.write(&mut l, 0, vec![(3, 3, "1".into())]).unwrap();
    let o = ods(&e.bytes(&l).unwrap());
    assert!(part(&o, "Formula 1/content.xml").contains("{a}  over {b} ~"));
    let s = part(&o, "Formula 1/settings.xml");
    assert!(s.contains("RelativeIndexes") && s.contains(">14<"), "{s}");
    let c = part(&o, "content.xml");
    let f = c.split("<draw:frame ").nth(1).unwrap();
    assert!(f.contains("svg:width=\"1.5") && f.contains("svg:height=\"1.1"), "{f}");
}
/// In a file of a single part, where the formula is inside of its frame.
#[test]
fn in_a_flat_file() {
    let m = math("a over b", "<mfrac><mi>a</mi><mi>b</mi></mfrac>");
    let f = format!("<draw:frame draw:name=\"F\" draw:transform=\"rotate (0.5) translate (3cm 2cm)\" svg:width=\"1.5cm\" svg:height=\"1.1cm\"><draw:object>{m}</draw:object></draw:frame>");
    let b = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document {SPACES} office:version=\"1.3\" office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:body><office:spreadsheet><table:table table:name=\"H\"><table:shapes>{f}</table:shapes><table:table-row><table:table-cell/></table:table-row></table:table></office:spreadsheet></office:body></office:document>");
    let x = xlsx(b.as_bytes());
    assert_eq!(typed(&x), ["a over b"]);
    let turn = shapes(&x)[0].rotation;
    assert!((turn - (360. - 0.5f32.to_degrees())).abs() < 0.1, "{turn}");
    // And it is turned as much when it goes back.
    let again = shapes(&xlsx(&ods(&x)))[0].rotation;
    assert!((turn - again).abs() < 0.1, "{turn} {again}");
}
#[test]
fn letters_that_changed_are_not_the_equation_any_more() {
    let (mut l, mut e) = new();
    put(&mut l, &mut e, [100., 100., 200., 100.], "Mean ", "x^2", false);
    let mut q = Package::from_bytes(ods(&e.bytes(&l).unwrap())).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap().replace(">x^2<", ">x^3<");
    q.set("content.xml", c.into_bytes());
    let x = xlsx(&q.write().unwrap());
    assert!(typed(&x).is_empty() && shapes(&x)[0].text == "Mean x^3");
}
#[test]
fn many_huge_and_broken_do_not_take_long() {
    let clock = testdir::CpuTimer::start();
    let huge = math("x", &format!("<mrow>{}</mrow>", "<mi>x</mi>".repeat(60_000)));
    let deep = math("x", &format!("{}<mi>x</mi>{}", "<msqrt>".repeat(500), "</msqrt>".repeat(500)));
    let tall: Vec<String> = (0..400).map(|k| math("x", &format!("<mrow><mi>x</mi><mn>{k}</mn></mrow>"))).collect();
    let big = |k: usize| frame(k).replace("1.5cm", "150cm").replace("1.1cm", "90cm");
    let each: String = (1..=400).map(big).collect();
    // One in the letters of another, and so on: each is read once.
    let (open, close) = ("<text:span><text:span ro:math=\"&lt;m:oMath/&gt;\">x", "</text:span></text:span>");
    let nested = format!("<draw:custom-shape svg:x=\"1cm\" svg:y=\"1cm\" svg:width=\"5cm\" svg:height=\"5cm\"><text:p>{}{}</text:p><draw:enhanced-geometry draw:type=\"rectangle\"/></draw:custom-shape>", open.repeat(25), close.repeat(25));
    assert_eq!(shapes(&xlsx(&file(&nested, &[])))[0].text, "x".repeat(25));
    // As many as fit, and as big as one is read.
    let wide: Vec<String> = (0..600).map(|k| math("x", &format!("<mrow><mn>{k}</mn>{}</mrow>", "<mi>x</mi>".repeat(80_000)))).collect();
    let small: String = (1..=600).map(frame).collect();
    for (cell, v) in [(small, wide.iter().map(|s| s.as_str()).collect()), (frame(1).repeat(3000), vec![huge.as_str()]), (each, tall.iter().map(|s| s.as_str()).collect()), (frame(1), vec![&deep]), (frame(1) + &frame(2) + &frame(3), vec!["<math/>", "<math", ""])] {
        // It may be refused, and not hang.
        if let Ok(x) = odf::sheets::to_xlsx(&file(&cell, &v)) {
            let _ = odf::sheets::from_xlsx(&x.bytes);
        }
    }
    assert!(clock.elapsed().as_secs() < 30, "{:?}", clock.elapsed());
}
