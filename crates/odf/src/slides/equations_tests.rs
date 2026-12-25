use super::super::{from_pptx, from_pptx_drawing, to_pptx};
use presentation::edit::{BodyPos, Editor, TextFormat};
use presentation::equation::{read_syntax, write_syntax};
use std::io::{Read, Write};

const TYPED: &str = "{a + b} over c = sqrt {x}";
const AT: BodyPos = BodyPos { p: 0, i: 0 };

fn entry(b: &[u8], n: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut s = String::new();
    let r = z.by_name(n).map(|mut e| e.read_to_string(&mut s).unwrap());
    if r.is_ok() { s } else { String::new() }
}
/// A slide with an equation in a box of its own, and another one, red and big, among words.
fn deck() -> Editor {
    let mut e = Editor::blank();
    let f = read_syntax(TYPED);
    let i = e.new_slide(Some(0), 1).unwrap();
    let (id, body, end) = e.insert_equation_box(i, &f, &mut render::Fonts::default()).unwrap();
    let begin = BodyPos { p: 0, i: 0 };
    e.format_values(i, id, body, begin, end, &[TextFormat::Size(32.), TextFormat::Color(Some(0xC00000))]).unwrap();
    let id = e.insert_text_box(i, [10., 10., 400., 50.]).unwrap();
    let (body, at) = e.write(i, id, 0, AT, AT, "Area ", &[]).unwrap();
    let (body, at) = e.insert_equation(i, id, body, at, at, &f, &[]).unwrap();
    e.write(i, id, body, at, at, " end", &[]).unwrap();
    e
}
/// What the equations of a slide are, with their size and where their middle is.
fn seen(b: &[u8]) -> Vec<(String, String, [i32; 2])> {
    let mut e = Editor::new(b.to_vec()).unwrap();
    let i = e.num() - 1;
    let (_, v) = e.draw(i, &mut render::Fonts::default()).unwrap();
    let mut o = vec![];
    for f in &v {
        if let Some(t) = &f.text {
            for k in t.checkpoints.iter().filter(|k| k.is_equation()) {
                let q = e.equation_at(i, t.body, BodyPos { p: k.para, i: k.begin }).unwrap();
                o.push((write_syntax(&q), format!("{}", k.size), [f.bbox[0] + f.bbox[2] / 2., t.bbox[1] + t.height / 2.].map(|v| v.round() as i32)));
            }
        }
    }
    o
}

#[test]
fn they_are_still_equations_in_both_ways() {
    let pptx = deck().bytes().unwrap();
    let first = seen(&pptx);
    assert_eq!(first.len(), 2);
    for to in [from_pptx, from_pptx_drawing] {
        let odp = to(&pptx).unwrap();
        assert!(odp.warnings.is_empty(), "{:?}", odp.warnings);
        let c = entry(&odp.bytes, "content.xml");
        assert_eq!((c.matches("./Formula 1").count(), c.matches("ro:math=").count()), (1, 1), "{c}");
        let formula = entry(&odp.bytes, "Formula 1/content.xml");
        assert!(formula.contains("color rgb 192 0 0 {") && formula.contains("mathcolor=\"#c00000\""), "{formula}");
        assert!(entry(&odp.bytes, "Formula 1/settings.xml").contains("\"short\">32<"));
        let back = to_pptx(&odp.bytes).unwrap();
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(seen(&back.bytes), first);
        // One is seen as a picture where equations are not known, and the other as what it says.
        let x = (1..9).map(|n| entry(&back.bytes, &format!("ppt/slides/slide{n}.xml"))).find(|x| x.contains("a14:m")).unwrap();
        let instead: String = x.split("<mc:Fallback>").skip(1).map(|p| p.split("</mc:Fallback>").next().unwrap()).collect();
        assert_eq!((instead.matches("<p:pic>").count(), instead.contains("(a+b)/(c)"), instead.contains("oMath")), (1, true, false), "{instead}");
        // Again and again it is the same.
        let again = to(&back.bytes).unwrap().bytes;
        for n in ["content.xml", "Formula 1/content.xml", "Formula 1/settings.xml"] {
            assert_eq!(entry(&again, n), entry(&to(&to_pptx(&again).unwrap().bytes).unwrap().bytes, n));
        }
    }
}

/// An ODP with a formula as LibreOffice writes it.
fn odp(object: &str, frame: &str, formula: &str, settings: &str) -> Vec<u8> {
    let ns = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3""#;
    let content = format!("<office:document-content {ns}><office:body><office:presentation><draw:page draw:name=\"p\"><draw:frame svg:x=\"2cm\" svg:y=\"3cm\"{frame}>{object}<draw:image xlink:href=\"./ObjectReplacements/Object 1\"/></draw:frame></draw:page></office:presentation></office:body></office:document-content>");
    let manifest = "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.presentation\"/><manifest:file-entry manifest:full-path=\"Object 1/\" manifest:media-type=\"application/vnd.oasis.opendocument.formula\"/></manifest:manifest>";
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (n, b) in [("mimetype", "application/vnd.oasis.opendocument.presentation"), ("content.xml", &content), ("styles.xml", &format!("<office:document-styles {ns}/>")), ("Object 1/content.xml", formula), ("Object 1/settings.xml", settings), ("META-INF/manifest.xml", manifest)] {
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}
fn formula(typed: &str) -> String {
    format!("<math xmlns=\"http://www.w3.org/1998/Math/MathML\" display=\"block\"><semantics><mi>x</mi><annotation encoding=\"StarMath 5.0\">{typed}</annotation></semantics></math>")
}
const OBJECT: &str = "<draw:object xlink:href=\"./Object 1\" xlink:type=\"simple\"/>";
const SETTINGS: &str = r#"<office:document-settings xmlns:office="o" xmlns:config="c"><config:config-item config:name="BaseFontHeight" config:type="short">24</config:config-item><config:config-item config:name="FontNameVariables" config:type="string">Liberation Serif</config:config-item><config:config-item config:name="PrinterName" config:type="string">Mine</config:config-item><config:config-item config:name="ViewAreaWidth" config:type="long">5</config:config-item></office:document-settings>"#;

#[test]
fn those_of_libreoffice_go_back_as_they_were() {
    let typed = "color blue {{a+b}   over c}";
    let first = odp(OBJECT, " svg:width=\"1.5cm\" svg:height=\"1.7cm\"", &formula(typed), SETTINGS);
    let p = to_pptx(&first).unwrap();
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let v = seen(&p.bytes);
    assert_eq!((v.len(), v[0].1.as_str()), (1, "24"), "{v:?}");
    let back = from_pptx(&p.bytes).unwrap().bytes;
    let c = entry(&back, "content.xml");
    assert!(entry(&back, "Formula 1/content.xml").contains(typed));
    assert!(c.contains("svg:width=\"1.5cm\" svg:height=\"1.7cm\" svg:x=\"2cm\" svg:y=\"3cm\""), "{c}");
    let s = entry(&back, "Formula 1/settings.xml");
    assert!(s.contains("Liberation Serif") && s.contains(">24<") && !s.contains("Mine") && !s.contains("ViewArea"), "{s}");
}

#[test]
fn one_that_was_stretched_has_the_size_it_is_seen_with() {
    let size = |frame: &str| seen(&to_pptx(&odp(OBJECT, frame, &formula("{a+b} over c"), SETTINGS)).unwrap().bytes)[0].1.parse::<f32>().unwrap();
    assert_eq!(size(""), 24.);
    assert_eq!(size(" svg:width=\"0.001cm\" svg:height=\"0.001cm\""), 24.);
    let twice = size(" svg:width=\"30cm\" svg:height=\"3.4cm\"");
    assert!((40. ..56.).contains(&twice), "{twice}");
}

#[test]
fn one_written_inside_the_document_is_read_too() {
    let inline = format!("<draw:object>{}</draw:object>", formula("x^2"));
    let v = seen(&to_pptx(&odp(&inline, "", "", "")).unwrap().bytes);
    assert_eq!(v.len(), 1);
    assert!(v[0].0.contains('^'), "{v:?}");
}

#[test]
fn a_broken_or_endless_one_does_not_stop_the_document() {
    let deep = format!("{}x{}", "{".repeat(100_000), "}".repeat(100_000));
    for f in ["", "<math", "<other/>", &formula(""), &formula(&deep), &formula(&"x+".repeat(400_000)), &formula("color rgb 1 2"), &formula("color hex é {x}"), &formula("color red {x} + {y}")] {
        for s in ["", "<a", SETTINGS] {
            let _ = to_pptx(&odp(OBJECT, "", f, s)).map(|p| from_pptx(&p.bytes));
        }
    }
}

#[test]
fn one_that_closes_what_it_did_not_open_does_not_spoil_the_other_file() {
    let bad = formula("a over b").replace("<mi>x</mi>", "<munder><mrow><mi>x</mi></munder>");
    let b = odp(&format!("{OBJECT}<draw:image xlink:href=\"./Object 1/settings.xml\"/>"), " svg:width=\"3cm\" svg:height=\"2cm\"", &bad, SETTINGS);
    for to in [from_pptx, from_pptx_drawing] {
        let c = to(&to_pptx(&b).unwrap().bytes).unwrap();
        testdir::package::check("a formula that is not whole", &c.bytes);
        assert!(entry(&c.bytes, "content.xml").contains("draw:object-ole"), "{:?}", c.warnings);
    }
}

#[test]
fn one_that_was_written_over_is_what_it_says_now() {
    let e = equations::Equation::fresh(read_syntax(TYPED), false);
    let span = |said: &str| super::super::dom::read(format!("<text:span xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:ro=\"{}\"{}>{said}</text:span>", super::super::extras::URI, super::behind(&e)).as_bytes()).unwrap();
    assert_eq!(super::of_span(&span(&super::said(&e))).map(|e| e.text()), Some(e.text()));
    assert!(super::of_span(&span("(a+d)/(c)")).is_none());
}

#[test]
fn the_colour_of_all_of_it_is_told_apart() {
    for (t, was) in [("color red {x}", ("x", Some(0xFF0000))), ("color rgb 1 2 3 {a {b}}", ("a {b}", Some(0x010203))), ("color hex 00ff10 {x}", ("x", Some(0x00FF10))), ("color red {x} + {y}", ("color red {x} + {y}", None)), ("color red x", ("color red x", None)), ("x", ("x", None)), ("color rgb 300 0 0 {x}", ("color rgb 300 0 0 {x}", None)), ("color red {x \"}\" y}", ("x \"}\" y", Some(0xFF0000)))] {
        assert_eq!(super::uncoloured(t), was);
    }
}

#[test]
fn a_file_with_many_is_not_slow() {
    let clock = |n: usize| {
        let mut e = Editor::blank();
        let i = e.new_slide(Some(0), 1).unwrap();
        for k in 0..n {
            e.insert_equation_box(i, &read_syntax(&format!("x_{k} + {TYPED}")), &mut render::Fonts::default()).unwrap();
        }
        let b = e.bytes().unwrap();
        let t = testdir::CpuTimer::start();
        let o = from_pptx(&b).unwrap().bytes;
        to_pptx(&o).unwrap();
        t.elapsed()
    };
    let (few, many) = (clock(10), clock(100));
    assert!(many < few * 25 + std::time::Duration::from_millis(200), "{few:?} {many:?}");
}
/// Huge ones have no picture for the other programs when there are many: they are what they say.
#[test]
fn the_pictures_of_many_huge_ones_have_a_limit() {
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"";
    let one = |k: usize| format!("<draw:frame svg:width=\"60cm\" svg:height=\"40cm\"><draw:object>{}</draw:object></draw:frame>", formula(&format!("{{a_{k} + b}} over c")));
    let content = format!("<office:document-content {ns}><office:body><office:presentation><draw:page>{}</draw:page></office:presentation></office:body></office:document-content>", (0..300).map(one).collect::<String>());
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (n, b) in [("mimetype", "application/vnd.oasis.opendocument.presentation"), ("content.xml", content.as_str())] {
        w.start_file(n, zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(b.as_bytes()).unwrap();
    }
    let p = to_pptx(&w.finish().unwrap().into_inner()).unwrap().bytes;
    let x = (1..9).map(|n| entry(&p, &format!("ppt/slides/slide{n}.xml"))).find(|x| x.contains("a14:m")).unwrap();
    let pictures = x.matches("<p:pic>").count();
    assert!(x.matches("<a14:m").count() == 300 && (5..100).contains(&pictures), "{pictures}");
}
/// To a sheet as what it says, and to a text as an equation: never as PowerPoint has it in its shape,
/// which is not of their files. The same in a group.
#[test]
fn copied_to_the_other_programs() {
    let mut e = deck();
    let i = e.num() - 1;
    let ids: Vec<u32> = e.draw(i, &mut render::Fonts::default()).unwrap().1.iter().filter(|v| v.text.as_ref().is_some_and(|t| t.checkpoints.iter().any(|k| k.is_equation()))).map(|v| v.id).collect();
    assert_eq!(ids.len(), 2);
    let boxes = |e: &mut Editor| -> Vec<(u32, [f32; 4])> { e.draw(i, &mut render::Fonts::default()).unwrap().1.iter().filter(|v| ids.contains(&v.id)).map(|v| (v.id, v.bbox)).collect() };
    let two = boxes(&mut e);
    let one = e.copy(i, &two[..1]).unwrap();
    let both = e.copy(i, &two).unwrap();
    let g = e.group_shapes(i, &two).unwrap();
    let c = e.draw(i, &mut render::Fonts::default()).unwrap().1.iter().find(|v| v.id == g).unwrap().bbox;
    let group = e.copy(i, &[(g, c)]).unwrap();
    for (n, clip) in [(1, one), (2, both), (2, group)] {
        let q = Editor::clip_as_drawing(&e.clip_bytes(i, &clip).unwrap()).unwrap();
        let s = super::super::to_sheet::for_sheet(&q).unwrap();
        assert!(!s.xml.contains("a14:") && !s.xml.contains("oMath") && !s.xml.contains("AlternateContent"), "{}", s.xml);
        assert_eq!(s.xml.matches("(a+b)/(c)").count(), n, "{}", s.xml);
        let w = super::super::to_writer::for_writer(&q, 6_000_000, 8_000_000).unwrap();
        assert!(!w.graphic.contains("a14:m"), "{}", w.graphic);
        assert_eq!(w.graphic.matches("</m:oMath>").count(), n, "{}", w.graphic);
        assert!(w.graphic.contains("xmlns:m="), "{}", w.graphic);
    }
}
