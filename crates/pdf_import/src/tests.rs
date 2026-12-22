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
fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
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
    assert!(x.contains("svg:x=\"72pt\" svg:y=\"69.48pt\""), "{x}");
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
    let o = Options { installed: Some(&installed) };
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
    assert!(x.contains("Negrita aquí."));
    assert!(x.contains("párrafo se unen en un solo cuadro"), "{x}");
}

#[test]
fn password_from_libreoffice() {
    // RC4 of 128 bits, revision 3.
    assert_eq!(to_odg(fixture("libreoffice-password.pdf"), None, &Options::default()).err(), Some(Error::Password { wrong: false }));
    let c = to_odg(fixture("libreoffice-password.pdf"), Some("clave"), &Options::default()).unwrap();
    assert!(content_of(&c.odg).contains("Título de la carta"));
}
#[test]
#[ignore]
fn debug_dump() {
    let d = Document::open(fixture("libreoffice-draw.pdf"), None).unwrap();
    let (items, _) = d.items(0);
    for i in items {
        match i {
            Item::Text(r) => eprintln!("T {:.2} {:.2} w{:.2} s{:.2} fw{:.2} {:?}", r.x, r.y, r.width, r.size, r.first_word, r.text),
            Item::Path(p) => eprintln!("P {:?}", p.segs.len()),
            Item::Image(_) => eprintln!("I"),
        }
    }
}
