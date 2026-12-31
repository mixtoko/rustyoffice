//! What makes a page look like the original: its fonts, clipping paths, gradients, patterns and
//! pictures of every kind.
use crate::hostile::{self, embedded_font, squares, EMBEDDED};
use crate::tests::{assemble, part, sample_objects, simple_pdf, stream};
use crate::{to_odg, Converted, Options};
use std::io::Read;

fn read(pdf: Vec<u8>) -> (Converted, String, String) {
    let c = to_odg(pdf, None, &Options::default()).unwrap();
    let (x, s) = (part(&c.odg, "content.xml"), part(&c.odg, "styles.xml"));
    let p = odf::slides::to_pptx(&c.odg).unwrap();
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    (c, x, s)
}
fn bytes(odg: &[u8], name: &str) -> Vec<u8> {
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(odg)).unwrap();
    let mut v = vec![];
    a.by_name(name).unwrap().read_to_end(&mut v).unwrap();
    v
}

#[test]
fn text_with_the_fonts_of_the_file() {
    let (c, x, _) = read(embedded_font(&squares(30), "FontFile2", "", EMBEDDED));
    // One letter in a few is not known, and that is told.
    assert!(matches!(&c.warnings[..], [w] if w.contains("no dice cuáles son")), "{:?}", c.warnings);
    assert!(x.contains("Squares (PDF)") && x.contains(">abc abc<"), "{x}");
    // The two subsets are one font, with the letters of both.
    let f = bytes(&c.odg, "Fonts/1.ttf");
    let f = swash::FontRef::from_index(&f, 0).unwrap();
    let side = |ch: char| {
        let mut cx = swash::scale::ScaleContext::new();
        let mut s = cx.builder(f).size(1000.).build();
        s.scale_outline(f.charmap().map(ch)).unwrap().bounds().max.x
    };
    assert_eq!((side('a'), side('c'), side('A')), (201., 203., 201.));
    // The third letter means nothing: it is still drawn, with a character of its own.
    let own = x.chars().find(|c| ('\u{E000}'..'\u{F8FF}').contains(c)).unwrap();
    assert_eq!(side(own), 229.);
}

#[test]
fn postscript_fonts_in_a_pdf() {
    let two = b"BT /F 20 Tf 72 700 Td (A) Tj ET";
    for (font, key, kind) in [(fontfile::samples::cff(), "FontFile3", "/Subtype/Type1C"), (fontfile::samples::type1(true), "FontFile", "")] {
        let (c, x, _) = read(embedded_font(&font, key, kind, two));
        assert!(x.contains("Squares (PDF)") && x.contains(">A<"), "{key}: {x}");
        let f = bytes(&c.odg, "Fonts/1.ttf");
        assert_ne!(swash::FontRef::from_index(&f, 0).unwrap().charmap().map('A'), 0, "{key}");
    }
}

#[test]
fn a_damaged_font_leaves_the_installed_one() {
    let mut f = squares(30);
    f.truncate(200);
    for f in [f, vec![0; 50], b"%!PS-AdobeFont-1.0: X\neexec".to_vec()] {
        let (_, x, _) = read(embedded_font(&f, "FontFile2", "", EMBEDDED));
        assert!(!x.contains("(PDF)") && x.contains(">abc abc<"), "{x}");
    }
}

#[test]
fn clipping_paths_cut() {
    // A triangle through which a square shows, a line across it, and what is all outside.
    let (_, x, _) = read(simple_pdf("q 100 100 m 300 100 l 200 300 l h W n 1 0 0 rg 0 0 400 200 re f 0 150 m 400 150 l S 500 500 50 50 re f Q 0 0 1 rg 10 10 20 20 re f"));
    assert_eq!(x.matches("draw:fill-color=\"#ff0000\"").count(), 1, "{x}");
    assert_eq!(x.matches("<draw:path ").count() + x.matches("<draw:polygon ").count(), 1, "{x}");
    assert!(x.contains("svg:x=\"100pt\" svg:y=\"592pt\" svg:width=\"200pt\" svg:height=\"100pt\""), "{x}");
    // The line from side to side of the triangle at that height.
    assert!(x.contains("svg:x1=\"125pt\"") && x.contains("svg:x2=\"275pt\""), "{x}");
    // A clip of its own path: painted whole, then cut.
    let (_, x, _) = read(simple_pdf("100 100 m 300 100 l 200 300 l h W f 0 0 400 200 re f"));
    assert!(x.contains("svg:height=\"200pt\"") && x.contains("svg:height=\"100pt\""), "{x}");
}

#[test]
fn gradients_stay_gradients() {
    let f = "/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>";
    let mut o = sample_objects();
    o[2] = format!("<</Type/Page/Parent 2 0 R/Resources<</Shading<</S<</ShadingType 2/ColorSpace/DeviceRGB/Coords[100 0 300 0]/Extend[true true]{f}>>/T<</ShadingType 1/ColorSpace/DeviceRGB/Function<</FunctionType 4>>>>>>/Pattern<</P<</PatternType 2/Shading<</ShadingType 3/ColorSpace/DeviceRGB/Coords[200 500 0 200 500 50]/Extend[true true]{f}>>>>>>>>/Contents 4 0 R>>").into_bytes();
    o[3] = stream("", b"q 100 100 200 50 re W n /S sh Q /Pattern cs /P scn 150 450 100 100 re f 0 g 5 5 5 5 re f");
    let (c, x, s) = read(assemble(&o, "/Root 1 0 R"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    assert_eq!(x.matches("draw:fill=\"gradient\"").count(), 2, "{x}");
    assert!(s.contains("draw:style=\"linear\"") && s.contains("draw:cx=\"50.0%\" draw:cy=\"50.0%\""), "{s}");
    // What cannot be one is a plain colour, and it is said.
    o[3] = stream("", b"q 100 100 200 50 re W n /T sh Q");
    let (c, _, _) = read(assemble(&o, "/Root 1 0 R"));
    assert_eq!(c.warnings.len(), 1);
}

#[test]
fn patterns_are_repeated() {
    let mut o = sample_objects();
    o[2] = b"<</Type/Page/Parent 2 0 R/Resources<</Pattern<</P 5 0 R/Q 6 0 R>>>>/Contents 4 0 R>>".to_vec();
    o[3] = stream("", b"/Pattern cs /P scn 100 100 60 40 re f 0 g 300 300 20 20 re f");
    o[4] = stream("/PatternType 1/PaintType 1/BBox[0 0 20 20]/XStep 20/YStep 20/Resources<<>>", b"1 0 0 rg 5 5 10 10 re f");
    o[5] = stream("/PatternType 1/PaintType 1/BBox[0 0 1 1]/XStep 1/YStep 1/Resources<<>>", b"1 0 0 rg 0 0 .5 .5 re f");
    let (c, x, _) = read(assemble(&o, "/Root 1 0 R"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    assert_eq!(x.matches("svg:width=\"10pt\" svg:height=\"10pt\"").count(), 6, "{x}");
    // Too many of them: a colour.
    o[3] = stream("", b"/Pattern cs /Q scn 100 100 60 40 re f");
    let (c, x, _) = read(assemble(&o, "/Root 1 0 R"));
    assert_eq!((c.warnings.len(), x.matches("<draw:rect ").count()), (1, 1));
}

#[test]
fn pictures_are_cut() {
    // The JPEG (Im2) through a rectangle, kept as it is, and through a circle; the other one
    // through a triangle.
    let (c, x, s) = read(simple_pdf("q 100 100 50 100 re W n 100 0 0 100 100 100 cm /Im2 Do Q q 300 100 m 400 100 l 350 200 l h W n 100 0 0 100 300 100 cm /Im2 Do /Im1 Do Q"));
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    assert!(x.contains("fo:clip=\"rect(0pt, "), "{x}");
    assert!(x.contains("svg:width=\"50pt\" svg:height=\"100pt\""), "{x}");
    assert_eq!(x.matches("draw:fill=\"bitmap\"").count(), 2, "{x}");
    assert_eq!(s.matches("<draw:fill-image ").count(), 2, "{s}");
    // One with a soft mask is written with it.
    let mut o = sample_objects();
    o[8] = stream("/Type/XObject/Subtype/Image/Width 8/Height 8/BitsPerComponent 8/ColorSpace/DeviceRGB/SMask 8 0 R/Filter/DCTDecode", include_bytes!("../tests/fixtures/tiny.jpg"));
    o[3] = stream("", b"q 100 0 0 100 300 100 cm /Im2 Do Q");
    let (c, x, _) = read(assemble(&o, "/Root 1 0 R"));
    assert!(x.contains(".png\"") && !x.contains(".jpg\""), "{x}");
    // Colour type 6: with alpha.
    assert_eq!(bytes(&c.odg, "Pictures/1.png")[25], 6);
}

#[test]
fn jpeg_2000() {
    let (color, grey) = (include_bytes!("../tests/fixtures/color.jp2"), include_bytes!("../tests/fixtures/grey.j2k"));
    // Without a colour space, and with a size and bits that are not those of its data.
    let mut o = sample_objects();
    o[3] = stream("", b"q 100 0 0 100 300 100 cm /Im2 Do Q");
    let head = "/Type/XObject/Subtype/Image/Width 8/Height 8/BitsPerComponent 1/Filter/JPXDecode";
    let of = |o: &[Vec<u8>]| {
        let (c, x, _) = read(assemble(o, "/Root 1 0 R"));
        assert!(c.warnings.is_empty() && x.contains(".png\""), "{:?} {x}", c.warnings);
        let b = bytes(&c.odg, "Pictures/1.png");
        // Width, height and colour type.
        (b[19], b[23], b[25])
    };
    o[8] = stream(head, color);
    assert_eq!(of(&o), (60, 44, 2));
    // With another one as its mask.
    o[7] = stream("/Type/XObject/Subtype/Image/Width 60/Height 44/ColorSpace/DeviceGray/Filter/JPXDecode", grey);
    o[8] = stream(&format!("{head}/ColorSpace/DeviceRGB/SMask 8 0 R"), color);
    assert_eq!(of(&o), (60, 44, 6));
    // The numbers of a palette.
    o[8] = stream(&format!("{head}/ColorSpace[/Indexed/DeviceRGB 1<FF00000000FF>]"), grey);
    assert_eq!(of(&o), (60, 44, 2));
    // Without its second half: it is seen, and told.
    o[8] = stream(&format!("{head}/ColorSpace/DeviceRGB"), &color[..color.len() / 2]);
    let (c, x, _) = read(assemble(&o, "/Root 1 0 R"));
    assert!(c.warnings.len() == 1 && c.warnings[0].contains("le falta el final") && c.incomplete && x.contains(".png\""), "{:?}", c.warnings);
    // More colours than it has.
    o[8] = stream(&format!("{head}/ColorSpace/DeviceRGB"), grey);
    assert_eq!(read(assemble(&o, "/Root 1 0 R")).0.warnings.len(), 1);
}

/// The colour that is not painted, in samples of 16 bits: nothing was left out.
#[test]
fn a_colour_that_is_not_painted() {
    for (bits, white, data) in [(16, 65535, &[0xFFu8, 0xFF, 0x40, 0, 0xFF, 0xFF, 0x40, 0][..]), (8, 255, &[0xFF, 0x40, 0xFF, 0x40]), (4, 15, &[0xF4, 0xF4])] {
        let mut o = sample_objects();
        o[3] = stream("", b"q 100 0 0 100 300 100 cm /Im2 Do Q");
        o[8] = stream(&format!("/Type/XObject/Subtype/Image/Width 2/Height 2/BitsPerComponent {bits}/ColorSpace/DeviceGray/Mask[{white} {white}]"), data);
        let (c, ..) = read(assemble(&o, "/Root 1 0 R"));
        let i = render::image_read::decode(&bytes(&c.odg, "Pictures/1.png")).unwrap().to_rgba8();
        assert_eq!(i.pixels().map(|p| p.0[3]).collect::<Vec<_>>(), [0, 255, 0, 255], "{bits} bits");
    }
}

#[test]
fn hostile_looks_are_bounded() {
    for (name, b, seconds) in [
        ("fonts", hostile::many_fonts(400), 5.),
        ("clips", hostile::clips(400, 401), 8.),
        ("patterns", hostile::patterns(), 8.),
        ("a pattern in itself", hostile::pattern_in_itself(), 2.),
        ("scans", hostile::scans(8, 3000), 5.),
    ] {
        let t = testdir::CpuTimer::start();
        let c = to_odg(b, None, &Options::default()).unwrap();
        let t = t.elapsed().as_secs_f64();
        println!("{name}: {t:.2} s, {} bytes, {:?}", c.odg.len(), c.warnings);
        assert!(t < seconds * 3., "{name}: {t:.2} s");
    }
}

#[test]
fn large_clips_do_not_show_more() {
    // A comb of 3000 teeth: nothing may be seen above them but for the size of a box.
    let mut c = String::from("q 0 0 m ");
    for i in 0..=6000 {
        c.push_str(&format!("{:.3} {} l ", 100. + i as f64 * 0.05, if i % 2 == 0 { 300 } else { 290 }));
    }
    // By a box, it is cut as it is: the other half does not show, and nothing is lost.
    let (o, x, _) = read(simple_pdf(&format!("q 0 0 250 792 re W n {} 400 0 l h f Q", &c[2..])));
    assert!(o.warnings.is_empty() && x.contains("svg:width=\"250pt\""), "{:?}", o.warnings);
    c.push_str("400 0 l h W n 1 0 0 rg 150 -50 100 600 re f 0 1 0 rg 0 0 612 792 re f 0 0 1 RG 120 -10 m 120 700 l S Q");
    let (o, x, _) = read(simple_pdf(&c));
    assert_eq!(o.warnings, ["algunos recortes del PDF son aproximados"]);
    // The part is cut on its four sides (the page is 792 high), and the whole is all of it.
    let red = x.split("<draw:path ").nth(1).unwrap();
    let at = |k: &str| red.split(&format!("svg:{k}=\"")).nth(1).unwrap().split("pt").next().unwrap().parse::<f64>().unwrap();
    assert!((at("x") - 150.).abs() < 0.5 && (at("width") - 100.).abs() < 1., "{} {}", at("x"), at("width"));
    assert!(at("y") > 491. && at("y") < 503. && (at("y") + at("height") - 792.).abs() < 0.5, "{} {}", at("y"), at("height"));
    assert!(x.contains("svg:x1=\"120pt\"") || x.contains("svg:x=\"120pt\""), "the line is there");
}

#[test]
fn letters_without_room_use_an_installed_font() {
    let mut e = crate::embed::Embed::default();
    e.points = crate::embed::MAX_POINTS;
    assert!(!e.full);
    let f = crate::file::File::open(embedded_font(&squares(30), "FontFile2", "", EMBEDDED), None).unwrap();
    let font = std::rc::Rc::new(crate::font::Font::load(&f, f.resolve(&crate::object::Obj::Ref(8, 0)).as_dict().unwrap()));
    let own = e.own(&f, &font).unwrap();
    let e = std::cell::RefCell::new(e);
    let mut g = vec![];
    font.glyphs(&[0, 1, 0, 2], Some((&own, &f, &e)), &mut g);
    // The characters the PDF says, not private ones.
    assert_eq!(g.iter().map(|g| (&*g.text, g.variant)).collect::<Vec<_>>(), [("A", crate::embed::NONE), ("fi", crate::embed::NONE)]);
    assert!(e.borrow().full);
}

#[test]
fn the_styles_of_a_family_with_one_name_are_apart() {
    // Bold in the font itself, and the same name.
    let mut bold = squares(12);
    let tables = u16::from_be_bytes([bold[4], bold[5]]) as usize;
    let head = (0..tables).map(|k| 12 + 16 * k).find(|r| &bold[*r..r + 4] == b"head").unwrap();
    let head = u32::from_be_bytes(bold[head + 8..head + 12].try_into().unwrap()) as usize;
    bold[head + 45] |= 1;
    let (_, x, _) = read(embedded_font(&bold, "FontFile2", "", b"BT /F 20 Tf 50 700 Td (abc) Tj ET"));
    assert!(x.contains("fo:font-weight=\"bold\"") && x.contains("Squares (PDF)"), "{x}");
}

/// Two letters drawn as one, when the file has not the drawing of each: they are read all the same.
#[test]
fn joined_letters_the_font_lacks_apart_are_still_letters() {
    let mut p = embedded_font(&squares(30), "FontFile2", "", b"BT /G 20 Tf 72 700 Td <000100020001> Tj ET");
    let at = p.windows(8).position(|w| w == b"00660069").unwrap();
    // `ti`, which has no character of its own as `fi` has.
    p[at..at + 8].copy_from_slice(b"00740069");
    let (_, x, _) = read(p);
    let text: String = x.split("<text:span").skip(1).filter_map(|s| Some(s.split_once('>')?.1.split_once('<')?.0)).collect();
    assert_eq!(text, "AtiA", "{x}");
}
