//! The links of the text of the shapes of a sheet, saved in ODS and read again.
use ooxml::text_edit::{self as text, BodyPos, TextFormat};
use spreadsheet::edit::Editor;
use spreadsheet::shapes::Shape;
use spreadsheet::{Content, Workbook};
use std::sync::Arc;

fn book(b: &[u8]) -> Workbook {
    Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap()
}
/// What each link of the text of a shape says, where it leads and what is read over it.
fn links(l: &Workbook, k: usize) -> Vec<(String, String, String)> {
    let Content::Shape(s) = &l.sheets[0].objects[k].content else { panic!("{k} is not a shape") };
    let w = s.written.as_ref().unwrap();
    let runs = w.body.all_items("p").flat_map(|p| p.children.iter().filter(|r| r.is("r")));
    runs.filter_map(|r| {
        let h = r.path(&["rPr", "hlinkClick"])?;
        let to = &w.links.iter().find(|x| Some(x.0.as_str()) == h.rel("id"))?.1;
        Some((r.child("t")?.text.to_string(), to.to_string(), h.attr("tooltip").unwrap_or("").to_string()))
    })
    .collect()
}
/// A book with links to a page, a mail, a file, and a cell, the last one twice.
fn with_links() -> (Workbook, Editor) {
    let b = spreadsheet::blank::template("Hoja 1").write().unwrap();
    let mut l = book(&b);
    let mut e = Editor::new(b, false).unwrap();
    for k in 0..2 {
        e.insert_shape(&mut l, 0, [20. + 300. * k as f64, 20., 250., 90.], &Shape { text: "one two three four".into(), ..Shape::new("rect") }).unwrap();
        let mut t = e.take_text(&l, 0, k, 0).unwrap();
        let mut x = t.root.clone();
        let pre = text::pre(&x);
        let to: Vec<(String, Arc<str>)> = ["https://example.org/?a=1&b=\"2\"", "mailto:ana@example.org", "report.pdf", "#'Hoja 1'!B3"].iter().enumerate().map(|(k, s)| (format!("new{k}"), (*s).into())).collect();
        for (n, (a, b)) in [(0, 3), (4, 7), (8, 13), (14, 18)].into_iter().enumerate() {
            let f = TextFormat::Link(Some(("r:id".into(), format!("new{n}"), String::new(), Some(if n == 0 { "Say \"it\" & go".into() } else { String::new() }))));
            text::format_value(&mut t, &mut x, BodyPos { p: 0, i: a }, BodyPos { p: 0, i: b }, &f, &pre);
        }
        e.put_text(&mut l, 0, k, 0, &x, &to).unwrap();
    }
    (l, e)
}

#[test]
fn they_come_back_as_they_were() {
    let (mut l, mut e) = with_links();
    let said = links(&l, 0);
    assert_eq!(said.len(), 4, "{said:?}");
    assert_eq!((said[0].1.as_str(), said[0].2.as_str(), said[3].1.as_str()), ("https://example.org/?a=1&b=\"2\"", "Say \"it\" & go", "#'Hoja 1'!B3"));
    let x = e.bytes(&l).unwrap();
    testdir::package::check("links in shapes", &x);
    assert_eq!(links(&book(&x), 1), said);
    let rels = String::from_utf8(ooxml::Package::from_bytes(x.clone()).unwrap().part("xl/drawings/_rels/drawing1.xml.rels").unwrap()).unwrap();
    assert_eq!(rels.matches("/hyperlink\"").count(), 4, "each address once: {rels}");
    let ods = odf::sheets::from_xlsx(&x).unwrap().bytes;
    let back = odf::sheets::to_xlsx(&ods).unwrap().bytes;
    testdir::package::check("links in shapes, back", &back);
    let r = book(&back);
    assert_eq!((links(&r, 0), links(&r, 1)), (said.clone(), said.clone()));
    // Copied to another place, they go with it; the text without them comes back undoing.
    let copy = e.loose_shape(&l, 0, 0).expect("with its links");
    let k = e.paste_shape(&mut l, 0, (20, 1), &copy, "D").unwrap();
    assert_eq!(links(&l, k), said);
    let mut t = e.take_text(&l, 0, 0, 0).unwrap();
    let mut b = t.root.clone();
    text::format_value(&mut t, &mut b, BodyPos::default(), BodyPos { p: 0, i: 18 }, &TextFormat::Link(None), "a");
    e.put_text(&mut l, 0, 0, 0, &b, &[]).unwrap();
    assert!(links(&l, 0).is_empty());
    e.undo(&mut l, false);
    assert_eq!(links(&l, 0), said);
}
/// A program or a script is not kept as a link.
#[test]
fn not_everything_is_a_link() {
    let (mut l, mut e) = with_links();
    for to in ["javascript:alert(1)", "#", "", "cmd:x"] {
        let mut t = e.take_text(&l, 0, 0, 0).unwrap();
        let mut b = t.root.clone();
        let f = TextFormat::Link(Some(("r:id".into(), "bad".into(), String::new(), None)));
        text::format_value(&mut t, &mut b, BodyPos::default(), BodyPos { p: 0, i: 3 }, &f, "a");
        assert!(e.put_text(&mut l, 0, 0, 0, &b, &[("bad".into(), to.into())]).is_err(), "{to}");
    }
    let x = e.bytes(&l).unwrap();
    let ods = odf::sheets::from_xlsx(&x).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(ods).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    assert!(c.contains("mailto:ana@example.org") && c.contains("xlink:href=\"#'Hoja 1'.B3\"") || c.contains("Hoja 1"), "{c}");
    q.set("content.xml", c.replace("mailto:ana@example.org", "javascript:alert(1)").into_bytes());
    let back = odf::sheets::to_xlsx(&q.write().unwrap()).unwrap().bytes;
    testdir::package::check("bad links", &back);
    assert_eq!(links(&book(&back), 0).len(), 3);
}
