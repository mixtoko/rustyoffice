//! The line above the letters: Word has none, and its files have to stay valid.
use crate::edit::*;
use crate::{index_tests::part, Document, RunContent, Underline};

fn letters(d: &Document) -> Vec<(String, Option<(Underline, Option<u32>)>)> {
    let mut v = vec![];
    crate::all_paragraphs(d, &mut |p| v.extend(p.chunks.iter().filter_map(|c| if let RunContent::Text(t) = &c.content { Some((t.to_string(), c.prop.overline)) } else { None })));
    v
}
fn open(b: Vec<u8>) -> Document {
    Document::from_package(&mut ooxml::Package::from_bytes(b).unwrap()).unwrap()
}
fn over(e: &mut Editor, a: u32, b: u32, l: Option<(Underline, Option<u32>)>) {
    let p = e.start().p;
    e.format_value((TextPos { p, i: a }, TextPos { p, i: b }), &[CharFormat::Overline(l)]).unwrap();
}

#[test]
fn it_is_kept_and_others_may_ignore_it() {
    let mut e = Editor::blank();
    e.write((e.start(), e.start()), "one two", &[]).unwrap();
    assert!(!part(&mut e, "word/document.xml").contains("urn:rustyoffice"));
    let red = Some((Underline::Double, Some(0xFF0000)));
    over(&mut e, 0, 3, red);
    let want = vec![("one".to_string(), red), (" two".to_string(), None)];
    assert_eq!(letters(&e.doc), want);
    let x = part(&mut e, "word/document.xml");
    let root = &x[x.find("<w:document").unwrap()..];
    let root = &root[..root.find('>').unwrap()];
    assert!(root.contains("xmlns:ro=") && root.split("Ignorable=\"").nth(1).unwrap().split('"').next().unwrap().split(' ').any(|p| p == "ro"), "{root}");
    assert_eq!(letters(&open(e.bytes().unwrap())), want);
    // Saving again declares nothing twice.
    assert_eq!(part(&mut e, "word/document.xml").matches("xmlns:mc=").count(), 1);
    e.undo(false);
    assert!(letters(&e.doc).iter().all(|x| x.1.is_none()));
    e.undo(true);
    assert_eq!(letters(&e.doc), want);
    // Off, with the rest of the format and with the brush.
    over(&mut e, 0, 3, None);
    assert!(letters(&e.doc).iter().all(|x| x.1.is_none()));
}
#[test]
fn in_a_header_and_with_the_brush() {
    let mut e = Editor::blank();
    let at = (e.start(), e.start());
    e.write(at, "one two", &[]).unwrap();
    let line = Some((Underline::Wave, None));
    over(&mut e, 0, 3, line);
    let p = e.start().p;
    let brush = e.pick_format((TextPos { p, i: 0 }, TextPos { p, i: 3 })).unwrap();
    e.set_header_text(at, false, &HeaderText { zones: ["head".into(), String::new(), String::new()], more: false }).unwrap();
    let mut h = 0;
    crate::paragraphs(e.doc.sections[0].headers[0].as_ref().unwrap(), &mut |q| h = q.id);
    e.brush((TextPos { p: h, i: 0 }, TextPos { p: h, i: 4 }), &brush).unwrap();
    let d = open(e.bytes().unwrap());
    let mut v = vec![];
    crate::paragraphs(d.sections[0].headers[0].as_ref().unwrap(), &mut |q| v.extend(q.chunks.iter().map(|c| c.prop.overline)));
    assert_eq!(v, [line]);
    let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
    let x = {
        let names: Vec<String> = q.names().filter(|n| n.starts_with("word/") && n.ends_with(".xml")).map(String::from).collect();
        names.iter().map(|n| String::from_utf8(q.part(n).unwrap().to_vec()).unwrap()).find(|x| x.contains("<w:hdr")).unwrap()
    };
    assert!(x.split("Ignorable=\"").nth(1).unwrap().split('"').next().unwrap().contains("ro"), "{x}");
}
#[test]
fn it_goes_through_the_clipboard_and_to_an_epub() {
    let mut e = Editor::blank();
    e.write((e.start(), e.start()), "one two", &[]).unwrap();
    over(&mut e, 0, 3, Some((Underline::Double, Some(0xFF0000))));
    let html = crate::export::html(&e.doc, "t");
    assert!(html.contains("<span style=\"text-decoration:overline\">one</span> two"), "{html}");
    let simple = vec![("one".to_string(), Some((Underline::Simple, None))), (" two".to_string(), None)];
    for h in [html.as_str(), "<p><span style='text-decoration: Overline'>one</span> two</p>", "<p><u style='text-decoration-line: underline overline'>one</u> two</p>"] {
        let mut o = Editor::blank();
        o.paste_html((o.start(), o.start()), h).unwrap();
        assert_eq!(letters(&o.doc).into_iter().filter(|x| !x.0.trim().is_empty()).collect::<Vec<_>>(), simple, "{h}");
    }
    let book = crate::epub::write(&e.doc, &crate::epub::EpubOptions { title: "t".into(), author: String::new(), nobody: false, lang: "en".into(), cover: false, modified: 0 }).unwrap();
    let mut q = ooxml::Package::from_bytes(book).unwrap();
    let x = String::from_utf8(q.part("EPUB/chapter0001.xhtml").unwrap().to_vec()).unwrap();
    assert!(x.contains("text-decoration: overline;text-decoration-style: double;text-decoration-color: #ff0000;\">one</span>"), "{x}");
}
