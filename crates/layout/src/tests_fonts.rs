//! The fonts a document carries, and what it says of those that are not installed.
use super::*;
use document::Document;
use fontfile::{NewFont, Outline, Point};
use ooxml::Package;

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A font with only the `A`, a square, `width` ems wide.
fn font(width: f32) -> Vec<u8> {
    let square = Outline { contours: vec![[(0., 0.), (500., 0.), (500., 500.), (0., 500.)].map(|(x, y)| Point { x, y, on: true }).to_vec()] };
    NewFont { family: "x".into(), bold: false, italic: false, units: 1000, ascent: 0.8, descent: 0.2, gap: 0., glyphs: vec![(Default::default(), 0.5), (square, width)], chars: [(0x41, 1)].into(), ligatures: vec![] }.build().unwrap()
}
/// A document with a line for each of `text`: font, properties and letters.
fn open(table: &str, fonts: &[Vec<u8>], text: &[(&str, &str, &str)]) -> Document {
    let rels = |v: &[(&str, String)]| {
        let v: String = v.iter().enumerate().map(|(i, (k, t))| format!("<Relationship Id=\"r{i}\" Type=\"{R}/{k}\" Target=\"{t}\"/>")).collect();
        format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{v}</Relationships>")
    };
    let p: String = text.iter().map(|(f, p, t)| format!("<w:p><w:r><w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\"/>{p}<w:sz w:val=\"20\"/></w:rPr><w:t>{t}</w:t></w:r></w:p>")).collect();
    let parts: Vec<_> = (0..fonts.len()).map(|i| ("font", format!("fonts/font{i}.odttf"))).collect();
    let mut q = Package::new(&[
        ("_rels/.rels", &rels(&[("officeDocument", "word/document.xml".into())])),
        ("word/document.xml", &format!("<w:document {W}><w:body>{p}</w:body></w:document>")),
        ("word/_rels/document.xml.rels", &rels(&[("fontTable", "fontTable.xml".into())])),
        ("word/fontTable.xml", &format!("<w:fonts {W}>{table}</w:fonts>")),
        ("word/_rels/fontTable.xml.rels", &rels(&parts)),
    ]);
    fonts.iter().enumerate().for_each(|(i, b)| q.set(&format!("word/fonts/font{i}.odttf"), b.clone()));
    Document::from_package(&mut q).unwrap()
}
/// The font and the width of the first piece of each line.
fn lines(p: &[Page]) -> Vec<(String, f32)> {
    p[0].texts.iter().map(|r| (r.shape.faces[0].family.clone(), r.shape.width)).collect()
}

#[test]
fn a_carried_font_is_used() {
    let table = "<w:font w:name=\"Invented Letters\"><w:embedRegular r:id=\"r0\"/><w:embedBold r:id=\"r1\"/></w:font><w:font w:name=\"Broken Letters\"><w:embedRegular r:id=\"r2\"/></w:font>";
    let d = open(table, &[font(0.9), font(1.3), b"no font at all".to_vec()], &[("Invented Letters", "", "AA"), ("invented letters", "<w:b/>", "A"), ("Invented Letters", "<w:i/>", "A"), ("Broken Letters", "", "A")]);
    let mut f = Fonts::default();
    let p = layout(&d, &mut f);
    let v = lines(&p);
    assert_eq!(v[..3].iter().map(|x| (x.0.to_lowercase(), (x.1 * 100.).round())).collect::<Vec<_>>(), [("invented letters".into(), 180.), ("invented letters".into(), 130.), ("invented letters".into(), 90.)]);
    let face = |i: usize| &p[0].texts[i].shape.faces[0];
    assert_eq!([0, 1, 2].map(|i| (face(i).fake_bold, face(i).fake_italic)), [(false, false), (false, false), (false, true)]);
    // One that cannot be opened is as if it was not there, and only that one is missing.
    assert!(!v[3].0.contains("Letters"));
    assert_eq!(f.substituted.iter().map(|x| &*x.0).collect::<Vec<_>>(), ["Broken Letters"]);
    // It is opened once, also for other threads.
    assert!(std::sync::Arc::ptr_eq(face(0), &layout(&d, &mut Fonts::default())[0].texts[0].shape.faces[0]));
    // And it is only for that document.
    assert_ne!(f.find("Invented Letters", false, false).family, "Invented Letters");
    let other = open("", &[], &[("Invented Letters", "", "AA")]);
    assert_ne!(lines(&layout(&other, &mut f))[0].0, "Invented Letters");
    assert_eq!(lines(&layout(&d, &mut f)), v);
}

#[test]
fn a_letter_the_carried_font_lacks_is_seen() {
    let d = open("<w:font w:name=\"Invented Letters\"><w:embedRegular r:id=\"r0\"/></w:font>", &[font(0.9)], &[("Invented Letters", "", "AéA")]);
    let p = layout(&d, &mut Fonts::default());
    let s = &p[0].texts[0].shape;
    assert!(s.faces.len() > 1 && s.glyphs.iter().all(|g| g.id != 0), "{s:?}");
}

#[test]
fn a_missing_font_is_drawn_with_what_the_document_says() {
    let of = |x: &str| format!("<w:font w:name=\"No Such Letters\">{x}</w:font>");
    let mut f = Fonts::default();
    let mut used = |table: &str| {
        let d = open(table, &[], &[("No Such Letters", "", "Text")]);
        let mut alone = Fonts::default();
        let v = lines(&layout(&d, &mut alone)).remove(0).0;
        assert_eq!(alone.substituted.iter().map(|x| (&*x.0, &*x.1)).collect::<Vec<_>>(), [("No Such Letters", &*v)], "{table}");
        // The same after other documents.
        assert_eq!(lines(&layout(&d, &mut f))[0].0, v, "{table}");
        v
    };
    let usual = used("");
    assert_eq!(used(&of("<w:altName w:val=\"Cambria\"/><w:family w:val=\"swiss\"/>")), "Caladea");
    // The first of its names that there is.
    assert_eq!(used(&of("<w:altName w:val=\"None Either, Calibri\"/>")), "Carlito");
    let [serif, sans, fixed] = ["Times New Roman", "Arial", "Courier New"].map(|n| Fonts::default().find(n, false, false).family.clone());
    assert_eq!(used(&of("<w:altName w:val=\"None Either\"/><w:family w:val=\"roman\"/>")), serif);
    assert_eq!(used(&of("<w:family w:val=\"swiss\"/>")), sans);
    assert_eq!(used(&of("<w:family w:val=\"modern\"/><w:pitch w:val=\"fixed\"/>")), fixed);
    // Of what says nothing, and of symbols, nothing is known.
    assert_eq!(used(&of("<w:family w:val=\"auto\"/>")), usual);
    assert_eq!(used(&of("<w:charset w:val=\"02\"/><w:family w:val=\"roman\"/>")), usual);
    // One that there is does not change.
    let d = open("<w:font w:name=\"Calibri\"><w:altName w:val=\"Cambria\"/></w:font>", &[], &[("Calibri", "", "Text")]);
    assert_eq!(lines(&layout(&d, &mut Fonts::default()))[0].0, "Carlito");
}
