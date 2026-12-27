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
    assert_eq!(w.len(), 2, "{w:?}");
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
    // Without a size it has its own.
    let (o, w) = read(&format!("<p>x <IMG src='data:image/png;base64,{b}' alt = \"width=3 &amp; class='k'\"/> y</p>"));
    assert_eq!((o, w), (format!("<p>x <img src=\"data:image/png;base64,{b}\" alt=\"width=3 &amp; class=&#39;k&#39;\" width=\"1\" height=\"1\"> y</p>"), 0));
    // With what a picture of a document does not have, before or after its data, it stays as it was.
    for more in ["class=\"k\"", "style='float:left'", "id=z", "width=\"50%\"", "hidden", "alt=\"a"] {
        for s in [format!("<p>x <img src=\"data:image/png;base64,{b}\" height=\"9\" {more}> y</p>"), format!("<p>x <img {more} src=\"data:image/png;base64,{b}\"> y</p>")] {
            assert_eq!(read(&s), (s.clone(), 0));
        }
    }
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
/// A page gives back all the pictures it had, whatever they take; the limits are for what is new.
#[test]
fn a_page_does_not_lose_its_own_pictures() {
    let picture = |n: usize, k: u8| {
        let mut b = PNG.to_vec();
        b.resize(n, k);
        b
    };
    let tag = |b: &[u8]| format!("<img src=\"data:image/png;base64,{}\" alt=\"\" width=\"10\" height=\"10\">", ooxml::key::base64(b));
    let page = |v: &[Vec<u8>]| format!("<html><body>\n{}\n</body></html>", v.iter().map(|b| format!("<p>{}</p>", tag(b))).collect::<Vec<_>>().join("\n"));
    let again = |s: &str, new: Option<Vec<u8>>| {
        let (docx, _) = to_docx(s.as_bytes(), Format::Html).unwrap();
        let mut e = Editor::from_package(Package::from_bytes(docx).unwrap()).unwrap();
        if let Some(b) = new {
            let at = start(&e);
            e.insert_image((at, at), b, "png", 10, 10).unwrap();
        }
        let (o, w) = from_document(&e.doc, Format::Html, Some(s.as_bytes()), "");
        (String::from_utf8(o).unwrap(), w.len())
    };
    // One of more than 10 MB, and more than 32 MB in all.
    for v in [vec![picture(11 << 20, 1)], (0..45).map(|k| picture(900_000, k)).collect()] {
        let s = page(&v);
        let (o, w) = again(&s, None);
        assert!(o.trim_end() == s && w == 0, "{} {} {w}", s.len(), o.len());
        // A new one, first of all, does not take the place of any of them.
        let (o, w) = again(&s, Some(picture(10 << 20, 99)));
        assert!(v.iter().all(|b| o.contains(&tag(b))) && o.len() <= crate::plain::MAX, "{}", o.len());
        assert_eq!((o.matches("<img ").count(), w), if v.len() == 1 { (2, 0) } else { (45, 1) });
    }
}
/// What is hidden is not written, and it is said.
#[test]
fn hidden_sections_are_said() {
    let mut e = editor_with(&[p("a"), p("b")].concat());
    let s = start(&e);
    assert!(export::page(&e.doc, "t").1.is_empty() && export::text(&e.doc).1.is_empty());
    e.insert_named_section((s, s), &crate::NamedSection { name: "s".into(), hidden: true, protected: false, ..Default::default() }).unwrap();
    assert_eq!((export::page(&e.doc, "t").1.len(), export::text(&e.doc).1.len()), (1, 1));
}
#[test]
fn a_page_has_the_map_of_a_picture() {
    use ooxml::image_map::{Area, ImageMap, Zone};
    let mut e = sample();
    let s = start(&e);
    let id = e.object_at(s).unwrap();
    let area = |h: &str| Area::new(Zone::Rect([0.25, 0.5, 0.5, 0.25]), h);
    e.set_image_map((s, s), id, &ImageMap(vec![area("https://example.org/?a&b"), area("javascript:x()")])).unwrap();
    let map = "usemap=\"#map1\"><map name=\"map1\"><area shape=\"rect\" coords=\"10,10,30,15\" href=\"https://example.org/?a&amp;b\" alt=\"https://example.org/?a&amp;b\"><area shape=\"rect\" coords=\"10,10,30,15\" alt=\"javascript:x()\"></map>";
    let (page, plain) = (export::page(&e.doc, "t").0, String::from_utf8(from_document(&e.doc, Format::Html, None, "t").0).unwrap());
    assert!(page.contains(map) && plain.contains(map), "{page}");
}
/// The first time that a document is saved as a page it says the same as the next ones: what is left on the way does not
/// come up later.
#[test]
fn a_page_says_the_first_time_all_that_it_loses() {
    let r = |x: &str| format!("<w:p><w:r><w:t>a</w:t></w:r><w:r>{x}</w:r></w:p>");
    let cell = |x: &str| format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"900\"/></w:tblGrid><w:tr><w:tc>{}</w:tc></w:tr></w:tbl>{}", r(x), p("end"));
    let page = r#"<w:br w:type="page"/>"#;
    for (x, n) in [(p("a"), 0), (r(page), 1), (r(r#"<w:br w:type="column"/>"#), 1), (cell(page), 1), (r("<w:br/>"), 0)] {
        let mut e = editor_with(&x);
        let (html, first) = export::page(&e.doc, "t");
        let said = |w: &[String]| w.iter().filter(|w| w.contains("salto")).count();
        assert_eq!(said(&first), n, "{x}: {first:?}");
        let _ = e.bytes().unwrap();
        let (_, next) = crate::plain::from_document(&e.doc, crate::plain::Format::Html, Some(html.as_bytes()), "t");
        assert!(next.iter().all(|w| first.contains(w)), "{x}: {next:?} {first:?}");
    }
    // The notes stay as numbers.
    let mut e = editor_with(&p("a"));
    let s = start(&e);
    e.insert_note((s, s), false).unwrap();
    assert_eq!(export::page(&e.doc, "t").1.len(), 1);
}
