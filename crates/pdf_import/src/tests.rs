use super::*;
use std::io::Write;

/// A PDF put together from its objects, with a classic cross-reference table.
pub(crate) fn assemble(objects: &[Vec<u8>], trailer: &str) -> Vec<u8> {
    let mut b = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offs = vec![];
    for (i, o) in objects.iter().enumerate() {
        offs.push(b.len());
        b.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        b.extend_from_slice(o);
        b.extend_from_slice(b"\nendobj\n");
    }
    let x = b.len();
    b.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offs {
        b.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    b.extend_from_slice(format!("trailer\n<</Size {}{trailer}>>\nstartxref\n{x}\n%%EOF\n", objects.len() + 1).as_bytes());
    b
}
pub(crate) fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
    let mut v = format!("<<{dict}/Length {}>>\nstream\n", data.len()).into_bytes();
    v.extend_from_slice(data);
    v.extend_from_slice(b"\nendstream");
    v
}
fn zlib(b: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::default());
    e.write_all(b).unwrap();
    e.finish().unwrap()
}
pub(crate) fn part(z: &[u8], name: &str) -> String {
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
    let mut s = String::new();
    std::io::Read::read_to_string(&mut a.by_name(name).unwrap(), &mut s).unwrap();
    s
}

const CONTENT: &[u8] = b"q 1 0 0 1 0 0 cm
BT /F1 24 Tf 72 700 Td (Hola ) Tj /F2 24 Tf [(mun) 20 (do)] TJ ET
1 0 0 rg 72 600 100 50 re f
0 0 1 RG 2 w [6 3] 0 d 72 550 m 300 550 l S
0.5 g 72 400 m 100 450 150 450 200 400 c h f
q 50 0 0 50 300 600 cm /Im1 Do Q
q 30 0 0 30 450 600 cm /Im2 Do Q
q 20 0 0 20 400 600 cm BI /W 2 /H 2 /BPC 8 /CS /G ID \x00\xff\xff\x00 EI Q
Q";

/// One page with text in two fonts, a rectangle, a dashed line, a curve and two pictures.
pub(crate) fn sample_objects() -> Vec<Vec<u8>> {
    let rgb: Vec<u8> = (0..4 * 4).flat_map(|i| [i as u8 * 16, 0, 255 - i as u8 * 16]).collect();
    let alpha = vec![255u8; 16];
    vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Resources<</Font<</F1 5 0 R/F2 6 0 R>>/XObject<</Im1 7 0 R/Im2 9 0 R>>>>/Contents 4 0 R>>".to_vec(),
        stream("/Filter/FlateDecode", &zlib(CONTENT)),
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_vec(),
        b"<</Type/Font/Subtype/Type1/BaseFont/Times-BoldItalic>>".to_vec(),
        stream("/Type/XObject/Subtype/Image/Width 4/Height 4/BitsPerComponent 8/ColorSpace/DeviceRGB/SMask 8 0 R/Filter/FlateDecode", &zlib(&rgb)),
        stream("/Type/XObject/Subtype/Image/Width 4/Height 4/BitsPerComponent 8/ColorSpace/DeviceGray", &alpha),
        stream("/Type/XObject/Subtype/Image/Width 8/Height 8/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/DCTDecode", include_bytes!("../tests/fixtures/tiny.jpg")),
    ]
}

/// One page of 612 by 792 with this content.
pub(crate) fn simple_pdf(content: &str) -> Vec<u8> {
    let mut o = sample_objects();
    o[3] = stream("", content.as_bytes());
    assemble(&o, "/Root 1 0 R")
}
fn content_of(odg: &[u8]) -> String {
    part(odg, "content.xml")
}

#[test]
fn a_page_with_everything() {
    let pdf = assemble(&sample_objects(), "/Root 1 0 R");
    let c = to_odg(pdf, None, &Options::default()).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let x = content_of(&c.odg);
    // One box for the line, in two styles, with the kerning gap not taken as a space.
    assert_eq!(x.matches("<draw:text-box>").count(), 1, "{x}");
    assert!(x.contains(">Hola </text:span><text:span text:style-name=\"T4\">mundo</text:span>"), "{x}");
    assert!(x.contains("fo:font-family=\"Liberation Serif\"") && x.contains("fo:font-weight=\"bold\" fo:font-style=\"italic\""), "{x}");
    assert!(x.contains("<draw:rect ") && x.contains("draw:fill-color=\"#ff0000\""));
    assert!(x.contains("<draw:line ") && x.contains("draw:stroke=\"dash\""));
    assert!(x.contains("<draw:path ") && x.contains("C"));
    assert_eq!(x.matches("<draw:image ").count(), 3);
    // The JPEG goes in as it is.
    assert!(x.contains(".jpg\""), "{x}");
    let s = part(&c.odg, "styles.xml");
    assert!(s.contains("fo:page-width=\"612pt\"") && s.contains("<draw:stroke-dash "), "{s}");
    // The first box sits where the text was: 72 pt from the left, its baseline 92 pt down.
    assert!(x.contains("svg:x=\"72pt\" svg:y=\"69.49pt\""), "{x}");
    // And it reads as a drawing without warnings.
    let p = odf::slides::to_pptx(&c.odg).unwrap();
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
}

/// The same objects with a cross-reference stream and the page objects in an object stream.
fn compressed(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut b = b"%PDF-1.7\n".to_vec();
    // Objects 1 to 3 (no streams) go in object stream 9; the others stay outside.
    let inside = [0usize, 1, 2, 4, 5];
    let objects = &objects[..];
    let mut head = String::new();
    let mut body = vec![];
    for &i in &inside {
        head += &format!("{} {} ", i + 1, body.len());
        body.extend_from_slice(&objects[i]);
        body.push(b'\n');
    }
    let mut data = head.clone().into_bytes();
    data.extend_from_slice(&body);
    let objstm = stream(&format!("/Type/ObjStm/N {}/First {}/Filter/FlateDecode", inside.len(), head.len()), &zlib(&data));
    let mut offs = vec![(0u8, 0usize, 0usize); objects.len() + 2];
    for (i, o) in objects.iter().enumerate() {
        if let Some(k) = inside.iter().position(|x| *x == i) {
            offs[i + 1] = (2, objects.len() + 1, k);
            continue;
        }
        offs[i + 1] = (1, b.len(), 0);
        b.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        b.extend_from_slice(o);
        b.extend_from_slice(b"\nendobj\n");
    }
    let n = objects.len() + 1;
    offs[n] = (1, b.len(), 0);
    b.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
    b.extend_from_slice(&objstm);
    b.extend_from_slice(b"\nendobj\n");
    let x = b.len();
    let mut rows = vec![];
    for (t, a, c) in &offs {
        rows.push(*t);
        rows.extend_from_slice(&(*a as u32).to_be_bytes());
        rows.extend_from_slice(&(*c as u16).to_be_bytes());
    }
    b.extend_from_slice(format!("{} 0 obj\n", n + 1).as_bytes());
    b.extend_from_slice(&stream(&format!("/Type/XRef/Size {}/W[1 4 2]/Root 1 0 R/Filter/FlateDecode/DecodeParms<</Predictor 12/Columns 7>>", n + 2), &zlib(&png_up(&rows, 7))));
    b.extend_from_slice(format!("\nendobj\nstartxref\n{x}\n%%EOF\n").as_bytes());
    b
}
fn png_up(rows: &[u8], w: usize) -> Vec<u8> {
    let mut o = vec![];
    let mut prev = vec![0u8; w];
    for r in rows.chunks(w) {
        o.push(2);
        o.extend(r.iter().zip(&prev).map(|(a, b)| a.wrapping_sub(*b)));
        prev = r.to_vec();
    }
    o
}

#[test]
fn structures_of_the_file() {
    let objects = sample_objects();
    let text = |pdf: Vec<u8>| content_of(&to_odg(pdf, None, &Options::default()).unwrap().odg);
    let plain = text(assemble(&objects, "/Root 1 0 R"));
    // Cross-reference stream with predictor, and an object stream.
    assert_eq!(text(compressed(&objects)), plain);
    // An incremental update that changes the content.
    let mut b = assemble(&objects, "/Root 1 0 R");
    let i = b.windows(9).rposition(|w| w == b"startxref").unwrap();
    let prev = String::from_utf8_lossy(&b[i + 10..]).trim().trim_end_matches("%%EOF").trim().to_string();
    let at = b.len();
    b.extend_from_slice(b"4 0 obj\n");
    b.extend_from_slice(&stream("", b"BT /F1 12 Tf 10 10 Td (Cambiado) Tj ET"));
    b.extend_from_slice(b"\nendobj\n");
    let x = b.len();
    b.extend_from_slice(format!("xref\n4 1\n{at:010} 00000 n \ntrailer\n<</Size 9/Root 1 0 R/Prev {prev}>>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    let u = text(b.clone());
    assert!(u.contains("Cambiado") && !u.contains("Hola"), "{u}");
    // Broken offsets: the file is scanned.
    let s = String::from_utf8_lossy(&b).replace("0000000", "0000001");
    let r = to_odg(s.into_bytes(), None, &Options::default()).unwrap();
    assert!(content_of(&r.odg).contains("Cambiado"));
    assert!(r.warnings.iter().any(|w| w.contains("dañado")), "{:?}", r.warnings);
    // No cross-reference at all, and junk before the header.
    let mut j = b"junk\n".to_vec();
    let a = assemble(&objects, "/Root 1 0 R");
    j.extend_from_slice(&a[..a.windows(4).position(|w| w == b"xref").unwrap()]);
    assert!(text(j).contains("mundo"));
}

#[test]
fn hostile_files() {
    assert_eq!(to_odg(b"hello".to_vec(), None, &Options::default()).err(), Some(Error::NotPdf));
    assert!(to_odg(b"%PDF-1.4\n".to_vec(), None, &Options::default()).is_err());
    // A page tree that loops, contents that refer to themselves, a deep form.
    let objs = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[2 0 R 3 0 R 3 0 R]/Count 3>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Resources<</XObject<</X 5 0 R>>>>/Contents 4 0 R>>".to_vec(),
        stream("/Length 4 0 R", b"/X Do 1 2 3 4 5 6 7 cm q q q Q Q Q Q Q Q BT ET ET BT (x) Tj"),
        stream("/Subtype/Form/Resources<</XObject<</X 5 0 R>>>>/Matrix[1 0 0 1 0 0]", b"/X Do 0 0 10 10 re f"),
    ];
    let r = to_odg(assemble(&objs, "/Root 1 0 R"), None, &Options::default()).unwrap();
    assert!(r.warnings.iter().any(|w| w.contains("no se ha podido leer")), "{:?}", r.warnings);
    // A tiny file that inflates to a lot.
    let bomb = zlib(&vec![b' '; 300 << 20]);
    let objs = vec![b"<</Type/Catalog/Pages 2 0 R>>".to_vec(), b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec(), b"<</Type/Page/Contents 4 0 R>>".to_vec(), stream("/Filter/FlateDecode", &bomb)];
    assert!(to_odg(assemble(&objs, "/Root 1 0 R"), None, &Options::default()).is_ok());
}

/// A document of the suite, through the PDF exporter of the suite.
fn suite_pdf(text: &str, lock: Option<&str>) -> Vec<u8> {
    let (docx, _) = document::plain::to_docx(text.as_bytes(), document::plain::Format::from_extension("txt").unwrap()).unwrap();
    let mut q = ooxml::Package::from_bytes(docx).unwrap();
    let d = document::Document::from_package(&mut q).unwrap();
    let mut f = render::Fonts::default();
    let pages = layout::layout(&d, &mut f);
    let mut op = pdf::Options::with_title("t");
    if let Some(p) = lock {
        let p = encryption::Password::take(&mut p.to_string());
        op.lock = Some(std::sync::Arc::new(pdf::lock::Keys::new(Some(&p), None, pdf::lock::Permissions::ALL).unwrap()));
    }
    pdf::create_with(&pages, &op, &std::sync::atomic::AtomicBool::new(false)).unwrap()
}

#[test]
fn paragraphs_from_the_suite() {
    let para = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat.";
    let pdf = suite_pdf(&format!("Título del documento\n\n{para}\n\n{para}\n"), None);
    let c = to_odg(pdf, None, &Options::default()).unwrap();
    let x = content_of(&c.odg);
    // The title, then each paragraph in one box of its own.
    assert_eq!(x.matches("<draw:text-box>").count(), 3, "{x}");
    assert_eq!(x.matches("ullamco").count(), 2);
    assert!(x.contains("Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod"), "{x}");
    assert!(x.contains("fo:line-height="), "{x}");
}

#[test]
fn passwords() {
    let pdf = suite_pdf("Secreto", Some("clave ñ"));
    assert_eq!(to_odg(pdf.clone(), None, &Options::default()).err(), Some(Error::Password { wrong: false }));
    assert_eq!(to_odg(pdf.clone(), Some("otra"), &Options::default()).err(), Some(Error::Password { wrong: true }));
    let d = Document::open(pdf, Some("clave ñ")).unwrap();
    assert!(d.encrypted());
    let c = convert(&d, 0..1, &Options::default());
    assert!(content_of(&c.odg).contains("Secreto"));
}

#[test]
fn fonts_are_chosen_from_the_installed_ones() {
    let installed = |n: &str| n == "DejaVu Serif" || n == "Liberation Sans";
    let o = Options { installed: Some(&installed), ..Default::default() };
    let c = to_odg(assemble(&sample_objects(), "/Root 1 0 R"), None, &o).unwrap();
    let x = content_of(&c.odg);
    assert!(x.contains("\"Liberation Sans\"") && x.contains("\"DejaVu Serif\""), "{x}");
}

/// PDFs that LibreOffice exported from `tests/fixtures/*.fod?`, written by hand.
fn fixture(n: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

#[test]
fn drawing_from_libreoffice() {
    let c = to_odg(fixture("libreoffice-draw.pdf"), None, &Options::default()).unwrap();
    let x = content_of(&c.odg);
    assert!(x.contains(">Informe trimestral<"), "{x}");
    // The paragraph is one box, with its italic words in their own span.
    assert_eq!(x.matches("<draw:text-box>").count(), 2, "{x}");
    assert!(x.contains("especialmente notable") && x.contains("fo:font-style=\"italic\""), "{x}");
    // The rectangle is one, with its fill and its outline; the white page is not a shape.
    assert_eq!(x.matches("<draw:rect ").count(), 1, "{x}");
    assert!(!x.contains("#ffffff"));
    assert!(x.contains("fo:color=\"#1f3864\"") && x.contains("draw:fill-color=\"#ff6600\"") && x.contains("draw:fill-color=\"#33aa33\""), "{x}");
    assert!(x.contains("draw:stroke=\"dash\""));
    assert_eq!(x.matches("<draw:image ").count(), 2, "{x}");
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    // A4 landscape-ish page of 21 x 14.8 cm.
    let s = part(&c.odg, "styles.xml");
    assert!(s.contains("fo:page-width=\"595.28pt\"") && s.contains("fo:page-height=\"419.53pt\""), "{s}");
    assert!(odf::slides::to_pptx(&c.odg).unwrap().warnings.is_empty());
}

#[test]
fn letter_from_libreoffice() {
    let c = to_odg(fixture("libreoffice-writer.pdf"), None, &Options::default()).unwrap();
    let x = content_of(&c.odg);
    // The title, two paragraphs of several lines and a short one.
    assert_eq!(x.matches("<draw:text-box>").count(), 4, "{x}");
    assert!(x.contains("fo:text-align=\"justify\""), "{x}");
    // The justified one with the fonts of the file is as wide as in it: 17 cm, and a hair to spare.
    let widths: Vec<f64> = x.split("svg:width=\"").skip(1).filter_map(|w| w.split("pt").next()?.parse().ok()).collect();
    assert!(widths.iter().any(|w| (481.8..482.2).contains(w)), "{widths:?}");
    assert!(x.contains("Negrita aquí."));
    assert!(x.contains("párrafo se unen en un solo cuadro"), "{x}");
}

/// The mark of a note and what is at the side of a title, as a program writes them: each on its own.
#[test]
fn small_letters_beside_others() {
    let at = |size: u32, x: f64, y: u32, t: &str| format!("BT /F1 {size} Tf {x} {y} Td ({t}) Tj ET\n");
    let page = at(10, 50., 700, "Value") + &at(6, 75.8, 704, "2") + &at(20, 50., 600, "TITLE") + &at(8, 122., 600, "Second");
    let c = to_odg(simple_pdf(&page), None, &Options::default()).unwrap();
    let x = content_of(&c.odg);
    let boxes: Vec<&str> = x.split("<draw:text-box>").skip(1).map(|b| b.split("</draw:text-box>").next().unwrap()).collect();
    assert_eq!(boxes.len(), 3, "{x}");
    assert!(boxes[0].contains("Value") && boxes[0].contains(">2<"), "{}", boxes[0]);
    // At its height, and so that it is still of 6 points: LibreOffice and this suite draw it at 66 %.
    assert!(x.contains("fo:font-size=\"9.1pt\"") && x.matches("style:text-position=\"44% 66%\"").count() == 1, "{x}");
}

#[test]
fn password_from_libreoffice() {
    // RC4 of 128 bits, revision 3.
    assert_eq!(to_odg(fixture("libreoffice-password.pdf"), None, &Options::default()).err(), Some(Error::Password { wrong: false }));
    let c = to_odg(fixture("libreoffice-password.pdf"), Some("clave"), &Options::default()).unwrap();
    assert!(content_of(&c.odg).contains("Título de la carta"));
}

/// Converts a hostile file, which has to end quickly and without panicking.
fn hostile(name: &str, b: Vec<u8>, seconds: f64) -> (Document, Converted) {
    // Of the processor: other programs and tests also take from the machine.
    let t = testdir::CpuTimer::start();
    let d = Document::open(b, None).unwrap_or_else(|e| panic!("{name}: {e}"));
    let c = convert(&d, 0..d.page_count(), &Options::default());
    let s = t.elapsed().as_secs_f64();
    assert!(s < seconds, "{name}: {s:.1} s");
    (d, c)
}

#[test]
fn widths_of_a_cid_font_to_the_largest_integer() {
    let (d, _) = hostile("cid", crate::hostile::cid_widths(), 2.);
    let fonts = d.file.fonts.borrow();
    let mut g = vec![];
    fonts.values().next().unwrap().1.glyphs(&[0, 1, 0, 2], None, &mut g);
    let w: Vec<f64> = g.iter().map(|g| (g.width * 1000.).round()).collect();
    assert_eq!(w, [2., 3.]);
}

#[test]
fn a_long_to_unicode_is_cut() {
    let (d, c) = hostile("tounicode", crate::hostile::long_to_unicode(), 5.);
    let x = content_of(&c.odg);
    // Each code stands for at most 32 characters.
    // (The range counts up its last character: 31 «A» and a «B».)
    assert!(x.contains(&format!("{}B", "A".repeat(31))) && !x.contains(&"A".repeat(32)), "{x}");
    let fonts = d.file.fonts.borrow();
    let f = fonts.values().next().unwrap();
    let mut g = vec![];
    f.1.glyphs(&[0, 1, 0, 2], None, &mut g);
    assert!(g.iter().all(|g| g.text.chars().count() <= 32));
}

#[test]
fn streams_without_endstream_are_copied_once() {
    let b = crate::hostile::streams_without_end(3000);
    let n = b.len();
    let (d, _) = hostile("endstream", b, 5.);
    assert!(d.file.rebuilt);
    // Each stream ends where the next object begins.
    for k in [4u32, 500, 3003] {
        let o = d.file.get(k).unwrap();
        assert_eq!(o.as_stream().unwrap().raw, b"0 0 1 1 re f", "{k}");
    }
    assert!(d.file.copied_bytes() < 2 * n);
}

#[test]
fn object_streams_are_not_all_kept() {
    let (d, _) = hostile("objstm", crate::hostile::object_streams(12), 20.);
    assert!(d.file.kept_bytes() <= 96 << 20);
    // A wrong number of them still finds its object.
    assert!(d.file.get(1005).is_some());
    assert!(d.file.kept_bytes() <= 96 << 20);
}

#[test]
fn the_whole_document_has_a_ceiling() {
    let (_, c) = hostile("pages", crate::hostile::many_pages(2000, 300_000), 30.);
    assert!(c.odg.len() < 200 << 20, "{}", c.odg.len());
    assert!(c.warnings.iter().any(|w| w.contains("demasiado grande o complejo")), "{:?}", c.warnings);
    // What is left still opens.
    odf::slides::to_pptx(&c.odg).unwrap();
}

#[test]
fn forms_drawn_again_and_again_stop() {
    let (d, c) = hostile("forms", crate::hostile::nested_forms(1 << 20), 30.);
    // The form was decompressed once.
    assert!(d.file.inflated_bytes() < 4 << 20, "{}", d.file.inflated_bytes());
    assert!(c.warnings.iter().any(|w| w.contains("demasiado grande o complejo")), "{:?}", c.warnings);
}

#[test]
fn a_dictionary_of_many_keys() {
    let (d, c) = hostile("keys", crate::hostile::many_keys(300_000), 5.);
    assert_eq!(d.page_count(), 1);
    // What was cut is said.
    assert!(c.warnings.iter().any(|w| w.contains("demasiado grande")), "{:?}", c.warnings);
}

#[test]
fn a_large_dictionary_keeps_the_last_of_a_key() {
    let mut x = String::from("<<");
    for k in 0..100 {
        x.push_str(&format!("/K{} {k}", k % 60));
    }
    x.push_str(">>");
    let Some(Obj::Dict(mut d)) = crate::object::Lexer::new(x.as_bytes(), 0).object(0) else { panic!() };
    assert_eq!(d.0.len(), 60);
    assert_eq!(d.get(b"K5").and_then(|o| o.as_i64()), Some(65));
    assert_eq!(d.get(b"K59").and_then(|o| o.as_i64()), Some(59));
    d.insert(b"K5", Obj::Int(1));
    d.insert(b"Z", Obj::Int(2));
    assert_eq!((d.get(b"K5").and_then(|o| o.as_i64()), d.get(b"Z").and_then(|o| o.as_i64()), d.0.len()), (Some(1), Some(2), 61));
}

#[test]
fn a_huge_image_with_little_data() {
    let (_, c) = hostile("image", crate::hostile::huge_image(), 3.);
    assert!(!content_of(&c.odg).contains("<draw:image "));
}

#[test]
fn numbers_at_the_end_of_the_integers() {
    hostile("numbers", crate::hostile::huge_numbers(), 2.);
}

#[test]
fn infinite_matrices_write_nothing_odd() {
    let (_, c) = hostile("matrices", crate::hostile::infinite_matrices(), 2.);
    let x = content_of(&c.odg);
    assert!(!x.contains("NaN") && !x.contains("inf"), "{x}");
}

#[test]
fn a_paragraph_of_many_lines_is_linear() {
    let (_, c) = hostile("lines", crate::hostile::many_lines(190_000), 20.);
    assert!(content_of(&c.odg).contains("<draw:text-box>"));
}

#[test]
fn inline_images_of_different_pages_stay_apart() {
    let (_, c) = hostile("inline", crate::hostile::two_inline_images(), 2.);
    assert_eq!(content_of(&c.odg).matches("Pictures/").count(), 2);
    assert!(part_bytes(&c.odg, "Pictures/1.png") != part_bytes(&c.odg, "Pictures/2.png"));
}

fn part_bytes(z: &[u8], name: &str) -> Vec<u8> {
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
    let mut v = vec![];
    std::io::Read::read_to_end(&mut a.by_name(name).unwrap(), &mut v).unwrap();
    v
}

/// Writes the hostile files at full size to `$PDF_HOSTILE_DIR`, to try them with the program.
#[test]
#[ignore]
fn write_hostile_files() {
    let Some(dir) = std::env::var_os("PDF_HOSTILE_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    use crate::hostile::*;
    for (n, b) in [
        ("cid-widths", cid_widths()),
        ("to-unicode", long_to_unicode()),
        ("no-endstream", streams_without_end(20_000)),
        ("object-streams", object_streams(36)),
        ("pages", many_pages(2000, 300_000)),
        ("forms", nested_forms(200 << 20)),
        ("keys", many_keys(300_000)),
        ("image", huge_image()),
        ("numbers", huge_numbers()),
        ("matrices", infinite_matrices()),
        ("lines", many_lines(200_000)),
        ("inline", two_inline_images()),
        ("failing-form", failing_form(300, 1_000_000)),
        ("failing-palette", failing_palette(300, 1_000_000)),
        ("direct-font", direct_font(262_144, 1_000_000)),
        ("forms-in-turn", many_forms(4000, 1_000_000)),
        ("trailers", many_trailers(8, 131_000)),
        ("tint-images", tint_images(64, 5700)),
        ("fonts", many_fonts(400)),
        ("clips", clips(400, 401)),
        ("patterns", patterns()),
        ("scans", scans(40, 4000)),
    ] {
        std::fs::write(dir.join(format!("{n}.pdf")), b).unwrap();
    }
}

#[test]
fn a_form_too_large_is_tried_once() {
    let (d, c) = hostile("failing form", crate::hostile::failing_form(300, 1_000_000), 20.);
    assert!(d.file.inflated_bytes() <= 300 << 20, "{}", d.file.inflated_bytes());
    assert!(!content_of(&c.odg).contains("<draw:frame"));
}

#[test]
fn a_palette_too_large_is_tried_once() {
    let (d, _) = hostile("failing palette", crate::hostile::failing_palette(300, 1_000_000), 20.);
    assert!(d.file.inflated_bytes() <= 300 << 20, "{}", d.file.inflated_bytes());
}

#[test]
fn a_font_written_in_the_resources_is_read_once() {
    hostile("direct font", crate::hostile::direct_font(262_144, 1_000_000), 20.);
}

#[test]
fn thousands_of_forms_drawn_in_turn() {
    hostile("forms in turn", crate::hostile::many_forms(4000, 1_000_000), 20.);
}

#[test]
fn a_long_text_comes_in_whole() {
    // Some 450 pages of text from the suite's exporter, every page kept.
    let para = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. ";
    let text: String = (0..3600).map(|k| format!("{k} {}\n\n", para.repeat(1 + k % 3))).collect();
    let d = Document::open(suite_pdf(&text, None), None).unwrap();
    assert!(d.page_count() >= 400, "{}", d.page_count());
    let c = convert(&d, 0..d.page_count(), &Options::default());
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let x = content_of(&c.odg);
    assert_eq!(x.matches("<draw:page ").count(), d.page_count());
    assert!(x.contains("3599 Lorem"));
}

#[test]
fn pictures_that_do_not_fit_get_fewer_pixels() {
    // 300 pages with a noisy picture each, with a soft mask, in a drawing that holds 8 MB.
    let (w, h) = (200, 125);
    let mut seed = 1u32;
    let mut noise = |n: usize| -> Vec<u8> {
        (0..n).map(|_| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as u8
        }).collect()
    };
    let pages = 300;
    let mut o = vec![b"<</Type/Catalog/Pages 2 0 R>>".to_vec(), format!("<</Type/Pages/Kids[{}]/Count {pages}/MediaBox[0 0 612 792]>>", (0..pages).map(|k| format!("{} 0 R ", 3 + 4 * k)).collect::<String>()).into_bytes()];
    for k in 0..pages {
        let n = 3 + 4 * k;
        o.push(format!("<</Type/Page/Parent 2 0 R/Resources<</XObject<</I {} 0 R>>>>/Contents {} 0 R>>", n + 2, n + 1).into_bytes());
        o.push(stream("", b"q 400 0 0 250 100 400 cm /I Do Q"));
        o.push(stream(&format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8/ColorSpace/DeviceRGB/SMask {} 0 R/Filter/FlateDecode", n + 3), &zlib(&noise(w * h * 3))));
        o.push(stream(&format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8/ColorSpace/DeviceGray"), &vec![200; w * h]));
    }
    let d = Document::open(assemble(&o, "/Root 1 0 R"), None).unwrap();
    let c = convert(&d, 0..pages, &Options { picture_budget: 8 << 20, ..Default::default() });
    let x = content_of(&c.odg);
    assert_eq!(x.matches("<draw:image ").count(), pages);
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(&c.odg)).unwrap();
    let mut total = 0;
    for i in 0..a.len() {
        let f = a.by_index(i).unwrap();
        if f.name().is_ok_and(|n| n.starts_with("Pictures/")) {
            total += f.size();
        }
    }
    assert!(total <= 8 << 20, "{total}");
    assert!(c.warnings.iter().any(|w| w.contains("menos resolución")), "{:?}", c.warnings);
}

#[test]
fn a_shared_dictionary_of_many_images() {
    // One /XObject for all the pages, with an image for each (as some scanners write).
    let pages = 6000;
    let names: String = (0..pages).map(|k| format!("/I{k} 4 0 R")).collect();
    let mut o = vec![b"<</Type/Catalog/Pages 2 0 R>>".to_vec(), format!("<</Type/Pages/Kids[{}]/Count {pages}/MediaBox[0 0 612 792]/Resources<</XObject<<{names}>>>>>>", (0..pages).map(|k| format!("{} 0 R ", 5 + k)).collect::<String>()).into_bytes()];
    o.push(b"<<>>".to_vec());
    o.push(stream("/Type/XObject/Subtype/Image/Width 1/Height 1/BitsPerComponent 8/ColorSpace/DeviceGray", b"\x80"));
    for k in 0..pages {
        o.push(stream("", format!("q 10 0 0 10 0 0 cm /I{k} Do Q").as_bytes()));
    }
    // (Pages and their contents: objects 5.. are the contents; the pages follow.)
    let first_page = o.len() + 1;
    for k in 0..pages {
        o.push(format!("<</Type/Page/Parent 2 0 R/Contents {} 0 R>>", 5 + k).into_bytes());
    }
    let kids: String = (0..pages).map(|k| format!("{} 0 R ", first_page + k)).collect();
    o[1] = format!("<</Type/Pages/Kids[{kids}]/Count {pages}/MediaBox[0 0 612 792]/Resources<</XObject<<{names}>>>>>>").into_bytes();
    let d = Document::open(assemble(&o, "/Root 1 0 R"), None).unwrap();
    let c = convert(&d, pages - 2..pages, &Options::default());
    assert_eq!(content_of(&c.odg).matches("<draw:image ").count(), 2);
}

#[test]
fn trailers_of_many_keys_are_not_joined() {
    let (d, _) = hostile("trailers", crate::hostile::many_trailers(8, 131_000), 10.);
    assert_eq!(d.page_count(), 1);
    assert!(d.file.trailer.0.len() <= 7, "{}", d.file.trailer.0.len());
}

#[test]
fn tint_images_go_through_a_table() {
    // 64 images of 5700×5700 at one bit through a sampled function, in some 85 KB.
    let b = crate::hostile::tint_images(64, 5700);
    assert!(b.len() < 200 << 10, "{}", b.len());
    // What is let through takes 6 to 11 s without optimizing; one pixel at a time, over 35.
    hostile("tint images", b, 25.);
}

#[test]
fn image_data_counts_with_the_samples() {
    // Pictures do not use up what is left to inflate for the rest.
    let (w, h) = (400, 300);
    let o = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Kids[3 0 R]/Count 1/MediaBox[0 0 612 792]>>".to_vec(),
        b"<</Type/Page/Parent 2 0 R/Resources<</XObject<</I 5 0 R>>>>/Contents 4 0 R>>".to_vec(),
        stream("", b"q 400 0 0 300 0 0 cm /I Do Q"),
        stream(&format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/FlateDecode"), &zlib(&vec![90; w * h * 3])),
    ];
    let d = Document::open(assemble(&o, "/Root 1 0 R"), None).unwrap();
    let c = convert(&d, 0..1, &Options::default());
    assert_eq!(content_of(&c.odg).matches("<draw:image ").count(), 1);
    assert!(d.file.inflated_bytes() < 1000, "{}", d.file.inflated_bytes());
}

#[test]
fn a_cancelled_conversion_stops() {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::Arc;
    let d = Document::open(crate::hostile::many_pages(2000, 300_000), None).unwrap();
    // Already set: nothing is read.
    let stop = Arc::new(AtomicBool::new(true));
    let t = testdir::CpuTimer::start();
    let c = convert(&d, 0..d.page_count(), &Options { cancel: Some(stop), ..Default::default() });
    assert!(c.odg.is_empty() && t.elapsed().as_secs_f64() < 0.5);
    // Set while it runs: it stops soon after.
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    let setter = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(100));
        s.store(true, Relaxed);
    });
    let t = testdir::CpuTimer::start();
    let c = convert(&d, 0..d.page_count(), &Options { cancel: Some(stop), ..Default::default() });
    let s = t.elapsed().as_secs_f64();
    setter.join().unwrap();
    assert!(c.odg.is_empty());
    // The whole conversion takes far longer.
    assert!(s < 1.5, "{s:.2} s, cancelled at 0.1");
}

/// A PDF of pages with these attributes, each with a red square of 10 points whose lower right
/// corner is at the point given, before turning the page.
fn sized_pdf(pages: &[(&str, f64, f64)]) -> Vec<u8> {
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", 3 + 2 * i)).collect();
    let mut o = vec![b"<</Type/Catalog/Pages 2 0 R>>".to_vec(), format!("<</Type/Pages/Kids[{kids}]/Count {}>>", pages.len()).into_bytes()];
    for (i, (more, x, y)) in pages.iter().enumerate() {
        o.push(format!("<</Type/Page/Parent 2 0 R{more}/Contents {} 0 R>>", 4 + 2 * i).into_bytes());
        o.push(stream("", format!("1 0 0 rg {} {y} 10 10 re f", x - 10.).as_bytes()));
    }
    assemble(&o, "/Root 1 0 R")
}
fn pages_of(pages: &[(&str, f64, f64)]) -> Converted {
    to_odg(sized_pdf(pages), None, &Options::default()).unwrap()
}
/// Size of each page and place of its square.
fn placed(c: &Converted) -> Vec<(String, String)> {
    let (s, x) = (part(&c.odg, "styles.xml"), content_of(&c.odg));
    let at = |s: &str, k: &str| s.split(&format!("{k}=\"")).nth(1).unwrap().split('"').next().unwrap().to_string();
    let page = |p: &str| {
        let m = at(p, "draw:master-page-name");
        let l = at(s.split(&format!("<style:master-page style:name=\"{m}\"")).nth(1).unwrap(), "style:page-layout-name");
        let l = s.split(&format!("<style:page-layout style:name=\"{l}\"")).nth(1).unwrap();
        (format!("{} {}", at(l, "fo:page-width"), at(l, "fo:page-height")), ["svg:x", "svg:y", "svg:width", "svg:height"].map(|k| at(p, k)).join(" "))
    };
    x.split("<draw:page ").skip(1).map(page).collect()
}
fn is(size: &str, square: &str) -> (String, String) {
    (size.into(), square.into())
}
const OVERSIZE: &str = "alguna página del PDF es más grande de lo que admite un dibujo y no cabe entera";

#[test]
fn each_page_keeps_its_size() {
    let v = [("/MediaBox[0 0 595 842]", 595., 0.), ("/MediaBox[0 0 842 595]", 842., 0.), ("/MediaBox[0 0 595 842]", 595., 0.)];
    let c = pages_of(&v);
    let (tall, wide) = (is("595pt 842pt", "585pt 832pt 10pt 10pt"), is("842pt 595pt", "832pt 585pt 10pt 10pt"));
    assert_eq!(placed(&c), [tall.clone(), wide, tall.clone()]);
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    // One master, repeated for the other size, and the pages come out of the editor's PPTX as they were.
    assert_eq!(part(&c.odg, "styles.xml").matches("<style:master-page ").count(), 2);
    let p = odf::slides::to_pptx(&c.odg).unwrap();
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    let pres = part(&p.bytes, "ppt/presentation.xml");
    assert_eq!((pres.matches("<ro:page ").count(), pres.matches("<p:sldMasterId ").count()), (3, 1));
    // The first page alone, shown before the rest, is of the same size.
    let doc = Document::open(sized_pdf(&v), None).unwrap();
    assert_eq!(placed(&convert(&doc, 0..1, &Options::default())), [tall]);
}

#[test]
fn a_rotated_page_counts_as_it_is_shown() {
    // A quarter turn clockwise: the lower right corner goes to the lower left.
    let c = pages_of(&[("/MediaBox[0 0 595 842]", 595., 0.), ("/MediaBox[0 0 595 842]/Rotate 90", 595., 0.)]);
    assert_eq!(placed(&c), [is("595pt 842pt", "585pt 832pt 10pt 10pt"), is("842pt 595pt", "0pt 585pt 10pt 10pt")]);
}

#[test]
fn an_absurd_page_does_not_enlarge_the_others() {
    let a4 = ("/MediaBox[0 0 595 842]", 595., 0.);
    for absurd in ["/MediaBox[0 0 900000 900000]", "/MediaBox[0 0 4033 10]", "/MediaBox[0 0 10 500000]/Rotate 270"] {
        let c = pages_of(&[a4, (absurd, 10., 0.), a4]);
        let v = placed(&c);
        assert_eq!((&v[0], &v[2]), (&is("595pt 842pt", "585pt 832pt 10pt 10pt"), &v[0]), "{absurd}");
        assert!(v[1].0.starts_with("4032pt "), "{absurd}");
        assert_eq!(c.warnings, [OVERSIZE], "{absurd}");
    }
    assert_eq!(placed(&pages_of(&[("/MediaBox[0 0 900000 800]", 10., 790.)]))[0].0, "4032pt 800pt");
}

#[test]
fn letters_of_type_3_fonts_are_drawn() {
    let open = |letter: &[u8], content: &[u8]| {
        let d = Document::open(crate::hostile::drawn_font(letter, content), None).unwrap();
        let items = d.items(0, &Default::default()).0;
        (items, convert(&d, 0..1, &Default::default()).warnings)
    };
    let of = |v: &[Item]| {
        let paths: Vec<_> = v.iter().filter_map(|i| if let Item::Path(p) = i { Some((p.fill.unwrap().rgb, crate::content::bbox_of(&p.segs).unwrap().map(|x| x.round()))) } else { None }).collect();
        let texts: String = v.iter().filter_map(|i| if let Item::Text(r) = i { Some(r.text.as_str()) } else { None }).collect();
        (texts, paths)
    };
    // The colour of the text, not its own; the one with a known name is still text.
    let (v, w) = open(b"10 0 0 0 10 10 d1 1 0 0 rg 0 0 9 9 re f", b"0 1 0 rg 3 3 5 5 re BT 0 0 1 rg /F 20 Tf 50 700 Td (abc) Tj ET f");
    let (texts, paths) = of(&v);
    assert_eq!(texts, "a");
    // And the path that was being made goes on.
    assert_eq!(paths, [(0xFF, [70., 74., 88., 92.]), (0xFF, [3., 784., 8., 789.])]);
    assert!(w.iter().any(|x| x.contains("no dice cuáles son")) && w.iter().any(|x| x.contains("fuente instalada")) && !w.iter().any(|x| x.contains("faltan letras")), "{w:?}");
    // The size of the text, whatever the units of the font; what has no width takes no room.
    let size = v.iter().find_map(|i| if let Item::Text(r) = i { Some(r.size) } else { None });
    assert_eq!(size, Some(20.));
    assert_eq!(of(&open(b"10 0 d0 0 0 9 9 re f", b"BT /F 20 Tf 50 700 Td (b b) Tj ET").0).1[1].1[0], 70.);
    let (v, _) = open(b"10 0 d0 0 0 9 9 re f", b"BT /F 20 Tf 50 700 Td (ba) Tj ET");
    assert_eq!(v.iter().find_map(|i| if let Item::Text(r) = i { Some(r.x) } else { None }), Some(70.));
    // With its own colours.
    let (v, _) = open(b"10 0 d0 1 0 0 rg 0 0 9 9 re f", b"BT 0 0 1 rg /F 20 Tf 50 700 Td (b) Tj ET 0 0 1 1 re f");
    assert_eq!(of(&v).1.iter().map(|p| p.0).collect::<Vec<_>>(), [0xFF0000, 0xFF]);
    // One written with itself ends.
    let (v, w) = open(b"10 0 d0 BT /F 5 Tf (bbbb) Tj ET", b"BT /F 20 Tf 50 700 Td (bb) Tj ET");
    assert!(v.is_empty() && w.iter().any(|x| x.contains("faltan letras")), "{w:?}");
}

/// Whether something of the content is missing is told, and not what is only drawn in a simpler way.
#[test]
fn what_is_not_drawn_is_marked() {
    let of = |o: &[Vec<u8>]| to_odg(assemble(o, "/Root 1 0 R"), None, &Options { installed: Some(&|_| false), ..Default::default() }).unwrap();
    let whole = |c: Converted, what: &str| assert!(!c.incomplete, "{what}: {:?}", c.warnings);
    let cut = |c: Converted, what: &str| assert!(c.incomplete && !c.warnings.is_empty(), "{what}: {:?}", c.warnings);
    let page = |content: &str| {
        let mut o = sample_objects();
        o[3] = stream("", content.as_bytes());
        o
    };
    whole(of(&sample_objects()), "the usual");
    whole(of(&page("")), "blank");
    for f in ["libreoffice-draw.pdf", "libreoffice-writer.pdf", "libreoffice-form.pdf"] {
        whole(to_odg(fixture(f), None, &Options::default()).unwrap(), f);
    }
    whole(to_odg(suite_pdf("Uno dos", None), None, &Options::default()).unwrap(), "the suite");
    cut(of(&page(&"1 1 m 9 9 l S 5 5 2 2 re f\n".repeat(content::MAX_ITEMS / 2 + 1))), "too many objects");
    cut(of(&page(&format!("{} 72 700 100 50 re f", "0 ".repeat(100)))), "too many operands");
    cut(of(&page(&"q ".repeat(300))), "too many states");
    // The content, a form or a picture that cannot be read.
    let mut o = sample_objects();
    o[3] = stream("/Filter/NoSuch", b"x");
    cut(of(&o), "content");
    o[2] = String::from_utf8(o[2].clone()).unwrap().replace("/Contents 4 0 R", "/Contents[4 0 R 4 0 R]").into_bytes();
    cut(of(&o), "one of the contents");
    let mut o = page("/Im1 Do");
    o[6] = stream("/Type/XObject/Subtype/Form/BBox[0 0 9 9]/Filter/NoSuch", b"x");
    cut(of(&o), "form");
    let mut o = page("q 50 0 0 50 300 600 cm /Im1 Do Q");
    o[6] = stream("/Type/XObject/Subtype/Image/Width 4/Height 4/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/NoSuch", b"x");
    cut(of(&o), "picture");
    // A form inside itself too many times.
    let mut o = page("/Im1 Do");
    o[6] = stream("/Type/XObject/Subtype/Form/BBox[0 0 900 900]/Resources<</XObject<</Im1 7 0 R>>>>", b"/Im1 Do");
    cut(of(&o), "nested");
    // A cell that would be drawn too many times: there may be text in it.
    let mut o = page("/Pattern cs /P1 scn 0 0 600 700 re f");
    o[2] = String::from_utf8(o[2].clone()).unwrap().replace("/XObject", "/Pattern<</P1 10 0 R>>/XObject").into_bytes();
    o.push(stream("/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 5 5]/XStep 5/YStep 5/Resources<<>>", b"0 0 2 2 re f"));
    cut(of(&o), "pattern");
    // Annotations.
    let with = |a: &str| {
        let mut o = page("");
        o[2] = String::from_utf8(o[2].clone()).unwrap().replace("/Contents", &format!("/Annots[{a}]/Contents")).into_bytes();
        of(&o)
    };
    whole(with("<</Type/Annot/Subtype/Link/Rect[9 9 99 99]/Dest[3 0 R/Fit]>>"), "link");
    whole(with("<</Type/Annot/Subtype/Square/Rect[9 9 99 99]>>"), "square");
    cut(with("<</Type/Annot/Subtype/Stamp/Rect[9 9 99 99]>>"), "stamp");
    cut(with(&"<</Type/Annot/Subtype/Link/Rect[9 9 99 99]>>".repeat(annots::MAX_ANNOTS + 1)), "too many annotations");
    // Only some of the pages.
    let two = sized_pdf(&[("", 100., 100.), ("", 100., 100.)]);
    let d = Document::open(two, None).unwrap();
    assert!(convert(&d, 0..1, &Options::default()).incomplete && convert(&d, 1..2, &Options::default()).incomplete);
    assert!(!convert(&d, 0..2, &Options::default()).incomplete);
}
