//! What the objects carry, in the formats without a place for them.
use crate::edit::mend_tests::PNG;
use crate::edit::*;
use crate::export;
use crate::index_tests::{editor_with, p};
use crate::plain::{from_document, to_docx, Format};
use crate::Document;
use ooxml::Package;

fn start(e: &Editor) -> TextPos {
    let crate::Block::Paragraph(p) = &e.doc.sections[0].blocks[0] else { panic!() };
    TextPos { p: p.id, i: 0 }
}
/// A text with a shape, a picture and an equation in its first line.
fn sample() -> Editor {
    let mut e = editor_with(&[p("first"), p("last")].concat());
    let s = start(&e);
    let f = NewShape { kind: ShapeKind::Ellipse, fill: Some(0xFF0000), shape_outline: None, text: "in <the> shape".into(), width: 50., height: 30., x: Some(9.), y: 0. };
    e.insert_shape((s, s), &f).unwrap();
    let s = start(&e);
    e.insert_equation((s, s), &vec![crate::equations::Elem::Text("a+b".into(), Default::default())]).unwrap();
    let s = start(&e);
    e.insert_image((s, s), PNG.to_vec(), "png", 40, 20).unwrap();
    let o = e.object_at(start(&e)).unwrap();
    let s = start(&e);
    e.set_alt_text((s, s), o, "a \"red\" dot").unwrap();
    e
}

#[test]
fn text_has_that_of_the_objects() {
    let e = sample();
    let (t, w) = export::text(&e.doc);
    assert_eq!(t, "[a \"red\" dot]a+bfirst\nin <the> shape\nlast\n");
    assert_eq!(w.len(), 3, "{w:?}");
    // The same in a file that was of text.
    let (t, _) = from_document(&e.doc, Format::Text, None, "t");
    assert_eq!(String::from_utf8(t).unwrap(), "[a \"red\" dot]a+bfirst\nin <the> shape\nlast\n");
}
#[test]
fn a_page_has_its_pictures_and_gives_them_back() {
    let e = sample();
    let tag = format!("<img src=\"data:image/png;base64,{}\" alt=\"a &quot;red&quot; dot\" width=\"40\" height=\"20\">", ooxml::key::base64(PNG));
    let body = format!("<p>{tag}a+bfirst</p>\n<p style=\"text-align:center\">in &lt;the&gt; shape</p>\n<p>last</p>");
    let (o, w) = export::page(&e.doc, "t");
    assert!(o.contains(&body), "{o}");
    assert_eq!(w.len(), 2, "{w:?}");
    // Messages and the clipboard only say what they are.
    assert!(export::html(&e.doc, "t").contains("<p>[a &quot;red&quot; dot]a+bfirst</p>"));
    let (o, w) = from_document(&e.doc, Format::Html, None, "t");
    assert!(String::from_utf8_lossy(&o).contains(&body), "{}", String::from_utf8_lossy(&o));
    // The letters of the shape are white.
    assert_eq!(w.len(), 3, "{w:?}");
    let (docx, w) = to_docx(&o, Format::Html).unwrap();
    assert!(w.is_empty(), "{w:?}");
    let d = Document::from_package(&mut Package::from_bytes(docx.clone()).unwrap()).unwrap();
    Editor::from_package(Package::from_bytes(docx).unwrap()).unwrap();
    let (again, w) = from_document(&d, Format::Html, Some(&o), "t");
    assert_eq!((String::from_utf8(again).unwrap(), w), (String::from_utf8(o).unwrap(), vec![]));
}
#[test]
fn pictures_of_other_pages() {
    let b = ooxml::key::base64(PNG);
    let read = |s: &str| {
        let (docx, w) = to_docx(s.as_bytes(), Format::Html).unwrap();
        let d = Document::from_package(&mut Package::from_bytes(docx).unwrap()).unwrap();
        (String::from_utf8(from_document(&d, Format::Html, Some(s.as_bytes()), "").0).unwrap(), w.len())
    };
    // Without a size it has its own; its class is lost and it is said.
    let (o, w) = read(&format!("<p>x <IMG class=\"k\" src='data:image/png;base64,{b}'> y</p>"));
    assert_eq!((o, w), (format!("<p>x <img src=\"data:image/png;base64,{b}\" alt=\"\" width=\"1\" height=\"1\"> y</p>"), 1));
    // What is no picture stays as it was, and so does one from outside.
    for s in ["<p><img src=\"data:image/png;base64,AAAA\" width=\"5\" height=\"5\"></p>", "<p><img src=\"data:image/png;base64,%%\"></p>", "<p><img src=\"https://x.es/a.png\" alt=\"data:image/\"></p>"] {
        assert_eq!(read(s), (s.to_string(), 0));
    }
    // One of millions of letters does not break the page.
    let long = format!("<p>a <img src=\"data:image/x;base64,{}\"> <b>b</b></p>", "A".repeat(2 << 20));
    assert!(read(&long).0 == long);
}
/// Boxes inside of one another, and the most that is written of the pictures.
#[test]
fn no_more_than_there_is_room_for() {
    let mut e = editor_with(&p("x"));
    let mut b = PNG.to_vec();
    b.resize(9 << 20, 7);
    for _ in 0..5 {
        let s = start(&e);
        e.insert_image((s, s), b.clone(), "png", 40, 20).unwrap();
    }
    let (o, w) = export::page(&e.doc, "t");
    assert_eq!((o.matches("<img ").count(), w.len()), (3, 1), "{w:?}");
    assert!(to_docx(o.as_bytes(), Format::Html).is_ok());
}
