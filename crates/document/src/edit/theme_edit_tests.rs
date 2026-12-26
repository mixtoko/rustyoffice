use super::*;
use crate::edit_tests::editor_with;
use crate::layout_tests::{p, reread};

const RED: [u32; 12] = [0, 0xFFFFFF, 0x330000, 0xFFEEEE, 0xCC0000, 0xDD5500, 0xAA7700, 0x990033, 0x552200, 0x776600, 0x0000AA, 0x550055];

fn seen(e: &mut Editor, id: &str) -> (String, Option<u32>) {
    let v = e.list_styles();
    let s = v.iter().find(|s| s.id == id).unwrap();
    (s.letters.font.to_string(), s.letters.color)
}

#[test]
fn the_headings_and_the_text_follow_the_theme() {
    let mut e = editor_with(&(p("Uno") + &p("Dos")));
    let sel = (e.start(), e.start());
    e.paragraphs_with(sel, &ParaFormat::Style("+heading 1".into())).unwrap();
    let id = e.list_styles().into_iter().find(|s| s.para.outline == Some(0) && s.uses == 1).unwrap().id;
    let (was, look) = (e.colors_and_fonts(), seen(&mut e, &id));
    // The same that there is changes nothing.
    let b = e.bytes().unwrap();
    e.set_colors_and_fonts(sel, "x", was.0, &was.1, &was.2).unwrap();
    assert_eq!(e.bytes().unwrap(), b);
    e.set_colors_and_fonts(sel, "Rojo", RED, "Georgia", "Arial").unwrap();
    let dark = Some(crate::styles::vary(0xCC0000, None, Some("80")));
    assert_eq!(seen(&mut e, &id), ("Georgia".to_string(), dark));
    assert_eq!(&*e.doc.sections[0].blocks.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).unwrap().chunks[0].prop.font, "Georgia");
    assert_eq!(e.colors_and_fonts(), (RED, "Georgia".to_string(), "Arial".to_string()));
    // Also those that are made later.
    assert_eq!(seen(&mut e, "+heading 2"), ("Georgia".to_string(), dark));
    testdir::package::check("theme", &e.bytes().unwrap());
    let (mut f, x) = reread(&mut e, "word/styles.xml");
    assert_eq!(f.colors_and_fonts(), (RED, "Georgia".to_string(), "Arial".to_string()));
    assert!(x.contains("majorHAnsi") && x.contains("minorHAnsi") && !x.contains("Calibri\" w:hAnsi"));
    // Once in the theme, the next change goes on from there.
    e.set_colors_and_fonts(sel, "y", was.0, "Cambria", "Cambria").unwrap();
    assert_eq!(seen(&mut e, &id).0, "Cambria");
    e.undo(false);
    assert_eq!(e.colors_and_fonts().1, "Georgia");
    e.undo(false);
    assert_eq!((e.colors_and_fonts(), seen(&mut e, &id)), (was, look));
}
#[test]
fn a_document_without_a_theme_gets_one() {
    let mut q = crate::blank::template();
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap().to_vec()).unwrap();
    q.set("word/_rels/document.xml.rels", rels.replace("/theme\"", "/other\"").into_bytes());
    q.set("word/styles.xml", format!("<w:styles xmlns:w=\"{W}\"><w:docDefaults><w:rPrDefault/></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"N\"><w:name w:val=\"Normal\"/></w:style></w:styles>").into_bytes());
    let mut e = Editor::from_package(q).unwrap();
    let sel = (e.start(), e.start());
    e.set_colors_and_fonts(sel, "Rojo", RED, "Georgia", "Arial").unwrap();
    let (mut f, _) = reread(&mut e, "word/document.xml");
    assert_eq!(f.colors_and_fonts(), (RED, "Georgia".to_string(), "Arial".to_string()));
    // A letter given by hand stays.
    let mut e = editor_with("<w:p><w:r><w:rPr><w:rFonts w:ascii=\"Verdana\" w:hAnsi=\"Verdana\"/></w:rPr><w:t>a</w:t></w:r></w:p>");
    let sel = (e.start(), e.start());
    e.set_colors_and_fonts(sel, "Rojo", RED, "Georgia", "Arial").unwrap();
    let Block::Paragraph(p) = &e.doc.sections[0].blocks[0] else { panic!() };
    assert_eq!(&*p.chunks[0].prop.font, "Verdana");
}
/// What the text takes from the theme is also written for the programs that do not look at it.
#[test]
fn the_colours_written_in_the_text_follow_too() {
    let mut e = editor_with(&(p("Uno") + &p("Dos").replace("<w:r>", "<w:r><w:rPr><w:rFonts w:ascii=\"Old\" w:asciiTheme=\"majorHAnsi\"/><w:color w:val=\"111111\" w:themeColor=\"accent1\"/></w:rPr>") + &p("Tres")));
    let sel = (e.start(), e.start());
    let (before, texts) = (reread(&mut e, "word/document.xml").1, crate::edit_tests::texts(&e));
    e.put_cover(sel, 1, &["A", "", "", ""].map(String::from)).unwrap();
    e.set_colors_and_fonts(sel, "Rojo", RED, "Georgia", "Arial").unwrap();
    let x = reread(&mut e, "word/document.xml").1;
    assert!(!x.contains("111111") && !x.contains("Old") && x.contains("w:fill=\"CC0000\"") && x.contains("w:ascii=\"Georgia\""), "{x}");
    e.undo(false);
    e.undo(false);
    assert_eq!((reread(&mut e, "word/document.xml").1, crate::edit_tests::texts(&e)), (before, texts));
}
#[test]
fn a_shape_can_be_the_usual_one() {
    use super::super::objects::{NewShape, ShapeKind};
    let mut e = editor_with(&(p("Uno") + &p("Dos")));
    let sel = (e.start(), e.start());
    let new = |kind, fill, text: &str| NewShape { kind, fill, shape_outline: Some((1., 0)), text: text.into(), width: 80., height: 40., x: None, y: 0. };
    let put = |e: &mut Editor, f: &NewShape| {
        let s = e.insert_shape(sel, f).unwrap();
        e.object_at(TextPos { p: s.1.p, i: s.1.i.saturating_sub(1) }).unwrap()
    };
    let text = |e: &Editor, id: u32| {
        let mut o = String::new();
        e.drawing(id).unwrap().write(&mut o);
        o
    };
    let green = 101 << 24 | 0xED7D31;
    let one = put(&mut e, &new(ShapeKind::Ellipse, Some(green), "one"));
    assert_eq!(e.make_usual(sel, one).unwrap().1, ooxml::theme::next::Kind::Shape);
    let two = put(&mut e, &new(ShapeKind::Rectangle, Some(0xFFFFFF), "two"));
    let x = text(&e, two);
    assert!(x.contains("schemeClr val=\"accent2\"") && !x.contains("FFFFFF") && x.contains("prst=\"rect\""), "{x}");
    // A text box has its own.
    let frame = put(&mut e, &new(ShapeKind::TextBox, Some(0xFFFFFF), "box"));
    assert!(text(&e, frame).contains("FFFFFF"));
    let (mut f, x) = reread(&mut e, "word/theme/theme1.xml");
    assert_eq!(x.matches("<a:spDef>").count(), 1, "{x}");
    testdir::package::check("usual shape", &e.bytes().unwrap());
    let again = put(&mut f, &new(ShapeKind::Rectangle, None, ""));
    assert!(text(&f, again).contains("accent2"));
    // And it is undone.
    for _ in 0..3 {
        e.undo(false);
    }
    let last = put(&mut e, &new(ShapeKind::Rectangle, Some(0xFFFFFF), "two"));
    assert!(text(&e, last).contains("FFFFFF"));
}
