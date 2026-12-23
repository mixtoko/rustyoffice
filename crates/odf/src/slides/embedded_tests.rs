//! Fonts carried by a drawing: to PowerPoint, drawn with, and back.
use super::*;
use fontfile::{NewFont, Outline, Point};
use std::io::{Read, Write};

const NS: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" office:version="1.3""#;

/// A font with only `A`, 2.5 ems wide.
fn font() -> Vec<u8> {
    let p = |x, y| Point { x, y, on: true };
    let o = Outline { contours: vec![vec![p(0., 0.), p(0., 500.), p(500., 500.), p(500., 0.)]] };
    let mut f = NewFont { family: "Own (PDF)".into(), units: 1000, ascent: 0.9, descent: 0.2, ..Default::default() };
    f.glyphs = vec![(o.clone(), 0.5), (o, 2.5)];
    f.chars.insert('A' as u32, 1);
    f.build().unwrap()
}
fn package(font: &[u8], href: &str) -> Vec<u8> {
    let content = format!(
        r##"<office:document-content {NS}><office:font-face-decls><style:font-face style:name="F1" svg:font-family="'Own (PDF)'" style:font-family-generic="roman"><svg:font-face-src><svg:font-face-uri xlink:href="{href}" xlink:type="simple" loext:font-weight="normal" loext:font-style="normal"><svg:font-face-format svg:string="truetype"/></svg:font-face-uri></svg:font-face-src></style:font-face></office:font-face-decls><office:automatic-styles><style:style style:name="T1" style:family="text"><style:text-properties style:font-name="F1" fo:font-size="20pt"/></style:style></office:automatic-styles><office:body><office:drawing><draw:page draw:name="p"><draw:frame svg:x="1cm" svg:y="1cm" svg:width="10cm" svg:height="2cm"><draw:text-box><text:p><text:span text:style-name="T1">AñA</text:span></text:p></draw:text-box></draw:frame></draw:page></office:drawing></office:body></office:document-content>"##
    );
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in [("content.xml", content.as_bytes()), ("Fonts/a.ttf", font)] {
        w.start_file(n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap().into_inner()
}
/// The font, saying how it may be used (`fsType`).
fn licensed(kind: u8) -> Vec<u8> {
    let mut b = font();
    let e = (0..).map(|i| 12 + 16 * i).find(|i| b[*i..].starts_with(b"OS/2")).unwrap();
    let at = u32::from_be_bytes(b[e + 8..e + 12].try_into().unwrap()) as usize;
    b[at + 9] = kind;
    b
}
/// How many fonts a file has inside.
fn fonts_in(b: &[u8]) -> usize {
    ooxml::Package::from_bytes(b.to_vec()).unwrap().names().map(str::to_lowercase).filter(|n| n.ends_with(".ttf") || n.ends_with(".fntdata")).count()
}
/// Families the text of the first page is drawn with, by letter, and its width in ems.
fn drawn(pptx: &[u8]) -> (Vec<String>, f32) {
    let mut q = ooxml::Package::from_bytes(pptx.to_vec()).unwrap();
    let p = presentation::read(&mut q, &mut render::fonts::Fonts::default(), &mut |_| {}).unwrap();
    let mut v = (vec![], 0.);
    for c in &p.pages[0].commands {
        if let render::Command::Text { shape, .. } = c {
            v.0.extend(shape.glyphs.iter().map(|g| shape.faces[g.face as usize].family.clone()));
            v.1 += shape.width;
        }
    }
    v
}

#[test]
fn drawn_and_kept() {
    let odg = package(&font(), "Fonts/a.ttf");
    let pptx = to_pptx(&odg).unwrap().bytes;
    let (families, width) = drawn(&pptx);
    assert_eq!((families.len(), &*families[0], &*families[2]), (3, "Own (PDF)", "Own (PDF)"));
    assert_ne!(families[1], "Own (PDF)", "a letter it lacks comes from an installed font");
    assert!(width > 5.);
    // Back to a drawing, and again: the same font.
    let again = from_pptx_drawing(&pptx).unwrap().bytes;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(&again)).unwrap();
    let mut b = vec![];
    z.by_name("Fonts/Font_1.ttf").unwrap().read_to_end(&mut b).unwrap();
    assert_eq!(b, font());
    let mut m = String::new();
    z.by_name("META-INF/manifest.xml").unwrap().read_to_string(&mut m).unwrap();
    assert!(m.contains("Fonts/Font_1.ttf"));
    let mut c = String::new();
    z.by_name("content.xml").unwrap().read_to_string(&mut c).unwrap();
    assert!(c.contains("style:font-family-generic=\"roman\"") && c.contains("xlink:href=\"Fonts/Font_1.ttf\""));
    assert_eq!(drawn(&to_pptx(&again).unwrap().bytes), (families, width));
}

#[test]
fn only_those_that_may_go() {
    use super::embedded::{BROKEN, RESTRICTED};
    // One that says nothing, to look at and print, to edit, and restricted.
    for (kind, goes) in [(0, true), (4, true), (8, true), (2, false)] {
        let told = |v: &[String]| v.iter().any(|w| w == RESTRICTED);
        let c = to_pptx(&package(&licensed(kind), "Fonts/a.ttf")).unwrap();
        assert_eq!((fonts_in(&c.bytes), told(&c.warnings)), (goes as usize, !goes), "{kind}");
        // From a PPTX that has it inside, to a presentation and to a drawing.
        let mut q = ooxml::Package::from_bytes(to_pptx(&package(&font(), "Fonts/a.ttf")).unwrap().bytes).unwrap();
        let part = q.names().find(|n| n.contains("fntdata")).unwrap().to_string();
        q.set(&part, fontfile::to_eot(&licensed(kind), "Own (PDF)", false, false));
        for back in [from_pptx, from_pptx_drawing] {
            let c = back(&q.write().unwrap()).unwrap();
            assert_eq!((fonts_in(&c.bytes), told(&c.warnings)), (goes as usize, !goes), "{kind}");
        }
        // Damaged, and compressed as PowerPoint does: each is told by its name.
        let mut packed = fontfile::to_eot(&font(), "Own (PDF)", false, false);
        packed[12] |= 4;
        for (b, compressed) in [(packed, true), (vec![7; 300], false)] {
            q.set(&part, b);
            let c = from_pptx(&q.write().unwrap()).unwrap();
            assert!(fonts_in(&c.bytes) == 0);
            assert_eq!((c.warnings.iter().any(|w| w == BROKEN), c.warnings.iter().any(|w| w.contains("comprimida"))), (!compressed, compressed));
        }
    }
}

#[test]
fn what_is_not_a_font() {
    // Garbage with the start of a font travels, and is not drawn with.
    let mut bad = font();
    bad.truncate(60);
    let pptx = to_pptx(&package(&bad, "Fonts/a.ttf")).unwrap().bytes;
    assert!(drawn(&pptx).0.iter().all(|f| f != "Own (PDF)"));
    for (b, href) in [(&b"wOFFxxxx"[..], "Fonts/a.ttf"), (&font(), "../../etc/passwd"), (&font(), "")] {
        let pptx = to_pptx(&package(b, href)).unwrap().bytes;
        assert!(!String::from_utf8_lossy(&pptx).contains("fntdata"));
    }
}

#[test]
fn a_file_said_many_times_is_read_once() {
    // One family declared again and again, and one with a file that is not a font.
    let one = |family: &str| format!("<style:font-face svg:font-family=\"{family}\"><svg:font-face-src>{}</svg:font-face-src></style:font-face>", "<svg:font-face-uri xlink:href=\"Fonts/a.ttf\"/>".repeat(3000));
    let read = |xml: String, file: &[u8]| {
        let root = super::dom::read(format!("<office:document-content {NS}><office:font-face-decls>{xml}</office:font-face-decls></office:document-content>").as_bytes()).unwrap();
        let odg = package(file, "Fonts/a.ttf");
        let mut z = Zip::from_bytes(&odg).unwrap();
        let before = z.remaining;
        let mut v = super::embedded::Fonts::default();
        super::embedded::from_odf(&root, &mut z, &mut v);
        (v.list.len(), (before - z.remaining) as usize / file.len())
    };
    assert_eq!(read(one("A") + &one("A") + &one("B"), &font()), (2, 1));
    assert_eq!(read(one("A"), &vec![7; 100_000]), (0, 1));
}
