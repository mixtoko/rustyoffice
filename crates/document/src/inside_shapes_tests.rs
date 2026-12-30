//! Writing inside shapes, with and without a text of their own.
use crate::edit::*;
use crate::index_tests::{editor_with, part};

fn wsp(x: u32, y: u32, turn: u32, more: &str) -> String {
    format!("<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm rot=\"{}\"><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></wps:spPr>{more}<wps:bodyPr anchor=\"ctr\"/></wps:wsp>", turn * 60_000, x * 12_700, y * 12_700)
}
fn drawing(inside: &str) -> String {
    let ns = "xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\" xmlns:wpg=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\"";
    format!("<w:p><w:r><w:t>Body</w:t></w:r><w:r><w:drawing {ns}><wp:inline><wp:extent cx=\"2540000\" cy=\"1270000\"/><wp:docPr id=\"1\" name=\"S\"/><a:graphic><a:graphicData uri=\"x\">{inside}</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>")
}
fn group(shapes: &str) -> String {
    drawing(&format!("<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"2540000\" cy=\"1270000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"2540000\" cy=\"1270000\"/></a:xfrm></wpg:grpSpPr>{shapes}</wpg:wgp>"))
}
const TEXT: &str = "<wps:txbx><w:txbxContent><w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two!</w:t></w:r></w:p></w:txbxContent></wps:txbx>";

fn open(body: &str) -> (Editor, Selection, u32, Vec<Writable>) {
    let e = editor_with(body);
    let s = TextPos { p: e.start().p, i: 0 };
    let id = e.object_at(TextPos { i: 4, ..s }).unwrap();
    let v = e.writable_shapes(id, (200., 100.));
    (e, (s, s), id, v)
}

#[test]
fn the_first_letters_make_the_text_and_are_undone_at_once() {
    let (mut e, s, id, v) = open(&drawing(&wsp(0, 0, 0, "")));
    assert_eq!((v.len(), v[0].text, v[0].anchor), (1, None, 0.5));
    let (version, saved) = (e.version(), e.bytes().unwrap());
    // Nothing done, or something that fails: as if nobody had been there.
    assert_eq!(e.write_first(s, id, v[0].shape, |_, s| Ok(s)).unwrap(), s);
    assert!(e.write_first(s, id, v[0].shape, |_, _| Err("no".into())).is_err());
    assert!(e.version() == version && !e.is_modified() && e.bytes().unwrap() == saved);
    let mut at = e.write_first(s, id, v[0].shape, |e, s| e.write(s, "h", &[])).unwrap();
    for c in ["o", "l", "a"] {
        at = e.write(at, c, &[]).unwrap();
    }
    assert_eq!(e.shape_text(id).as_deref(), Some("hola"));
    let t = e.writable_shapes(id, (200., 100.))[0].text.unwrap();
    assert_eq!((t.0.p, t.1), (at.0.p, at.1));
    assert_eq!(e.drawing_around(at.0.p), Some(id));
    assert_eq!(e.paragraph(at.0.p).unwrap().prop.align, crate::Align::Center);
    assert_eq!(e.undo(false), Some(s));
    assert!(e.version() == version && e.bytes().unwrap() == saved);
    e.undo(true);
    assert_eq!(e.shape_text(id).as_deref(), Some("hola"));
}
/// A change of something else, with the cursor there, does not leave a text without letters.
#[test]
fn what_is_done_elsewhere_makes_no_text() {
    let (mut e, s, id, v) = open(&drawing(&wsp(0, 0, 0, "")));
    let r = e.write_first(s, id, v[0].shape, |e, at| e.object_size(at, id, 90., 40.)).unwrap();
    assert_eq!(r, s);
    assert_eq!((e.shape_text(id), e.object_info(id).unwrap().width), (None, 90.));
    e.undo(false);
    assert_eq!(e.object_info(id).unwrap().width, 200.);
    assert!(!e.is_modified());
}
#[test]
fn letters_are_recorded_and_the_room_is_not_told() {
    let (mut e, s, id, v) = open(&drawing(&wsp(0, 0, 0, "")));
    e.doc.track_changes = true;
    e.write_first(s, id, v[0].shape, |e, s| e.write(s, "new", &[])).unwrap();
    assert!(!e.unrecorded);
    assert!(part(&mut e, "word/document.xml").contains("<w:ins "));
}
#[test]
fn each_shape_of_a_group_is_told_apart() {
    let shapes = wsp(0, 0, 0, TEXT) + &wsp(100, 50, 90, "") + &wsp(0, 50, 0, "").replace("cNvSpPr", "cNvCnPr");
    let (mut e, s, id, v) = open(&group(&shapes));
    assert_eq!(v.len(), 2);
    let t = v[0].text.unwrap();
    assert_eq!((v[0].bbox, e.len(t.0.p), t.1.i), ([0., 0., 100., 50.], 3, 4));
    assert_eq!((v[1].bbox, v[1].turn, v[1].text), ([100., 50., 100., 50.], 90., None));
    let r = e.write_first(s, id, v[1].shape, |e, s| e.write(s, "x", &[])).unwrap();
    let v = e.writable_shapes(id, (200., 100.));
    assert_eq!(v[1].text.unwrap().1, r.1);
    assert_eq!(v[0].text, Some(t));
}
#[test]
fn lines_and_bent_letters_are_not_written_in() {
    let bent = wsp(0, 0, 0, TEXT).replace("<wps:bodyPr anchor=\"ctr\"/>", "<wps:bodyPr><a:prstTxWarp prst=\"textWave1\"/></wps:bodyPr>");
    for x in [wsp(0, 0, 0, "").replace("prst=\"rect\"", "prst=\"line\""), bent] {
        assert!(open(&drawing(&x)).3.is_empty());
    }
}
/// Numbers that say nothing, and groups with no end.
#[test]
fn odd_groups() {
    let odd = wsp(0, 0, 0, "").replace("1270000", "1e99").replace("rot=\"0\"", "rot=\"nan\"");
    let mut deep = odd;
    for _ in 0..60 {
        deep = format!("<wpg:grpSp><wpg:grpSpPr><a:xfrm flipH=\"1\" rot=\"9e30\"><a:ext cx=\"0\" cy=\"-4\"/></a:xfrm></wpg:grpSpPr>{deep}</wpg:grpSp>");
    }
    open(&group(&deep));
}
/// The copy of a shape for old programs, in its place.
fn with_copy(shape: &str, old: &str) -> String {
    let mc = "http://schemas.openxmlformats.org/markup-compatibility/2006";
    shape
        .replace("<w:drawing ", &format!("<mc:AlternateContent xmlns:mc=\"{mc}\"><mc:Choice Requires=\"wpg\"><w:drawing "))
        .replace("</w:drawing>", &format!("</w:drawing></mc:Choice><mc:Fallback>{old}</mc:Fallback></mc:AlternateContent>"))
}
/// It goes when the text changes, and comes back when that is undone, also if it was saved in between.
#[test]
fn the_copy_for_old_programs_comes_back_when_undone() {
    let shapes = wsp(0, 0, 0, TEXT) + &wsp(100, 50, 0, TEXT);
    let (mut e, _, _, v) = open(&with_copy(&group(&shapes), "<w:pict><v:oval xmlns:v=\"urn:schemas-microsoft-com:vml\"/></w:pict>"));
    let saved = e.bytes().unwrap();
    let copy = |e: &mut Editor| part(e, "word/document.xml").contains("<v:oval");
    let t = v[0].text.unwrap().1;
    for between in [false, true] {
        let mut at = (t, t);
        for c in ["a", "b"] {
            at = e.write(at, c, &[]).unwrap();
        }
        let q = v[1].text.unwrap().0;
        e.as_one(|e| e.write((q, q), "c", &[]).and_then(|s| e.write(s, "d", &[]))).unwrap();
        if between {
            assert!(!copy(&mut e));
        }
        e.undo(false);
        assert!(!copy(&mut e), "the other shape is still changed");
        e.undo(false);
        assert!(e.bytes().unwrap() == saved, "{between}");
        e.undo(true);
        assert!(!copy(&mut e), "done again");
        e.undo(false);
        assert!(copy(&mut e));
    }
    // What fails touches nothing.
    assert!(e.as_one(|e| e.write((t, t), "z", &[]).and_then(|_| Err::<Selection, _>("no".into()))).is_err());
    assert!(e.bytes().unwrap() == saved);
}
#[test]
fn also_in_a_header() {
    let mut q = editor_with("<w:p/>").q;
    let shape = with_copy(&drawing(&wsp(0, 0, 0, TEXT)), "<w:t>old</w:t>");
    let header = format!("<w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">{shape}</w:hdr>");
    let kind = "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml";
    let id = ooxml::parts::add_part(&mut q, "word/document.xml", "word/header1.xml", header.into_bytes(), "header", kind).unwrap();
    let r = format!("<w:sectPr><w:headerReference xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" w:type=\"default\" r:id=\"{id}\"/></w:sectPr>");
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap().replace("<w:sectPr/>", &r);
    q.set("word/document.xml", x.into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let mut p = None;
    e.others.iter().for_each(|o| {
        o.tree.root.walk(&mut |x| {
            if x.is("txbxContent") {
                p = x.child("p").map(|x| x.id)
            }
        })
    });
    let at = TextPos { p: p.unwrap(), i: 0 };
    let has = |e: &mut Editor| part(e, "word/header1.xml").contains("<w:t>old</w:t>");
    e.write((at, at), "x", &[]).unwrap();
    assert!(!has(&mut e));
    e.undo(false);
    assert!(has(&mut e));
}

/// What is typed is read alone, next to what there was: the numbers in its shapes went on from there.
#[test]
fn a_list_in_a_shape_counts_the_same_after_typing() {
    let (mut e, s, ..) = open(&drawing(&wsp(0, 0, 0, TEXT)));
    let numbers = |e: &Editor| {
        let mut v = vec![];
        crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| if let Some(m) = &p.mark { v.push((p.id, m.text.clone())) });
        v
    };
    let mut ids = vec![];
    crate::paragraphs(&e.doc.sections[0].blocks, &mut |p| ids.push(p.id));
    let all = (s.0, TextPos { p: ids[2], i: 4 });
    for from in [1, 0] {
        e.paragraphs_with((TextPos { p: ids[from], i: 0 }, all.1), &ParaFormat::List(Some(true))).unwrap();
        let had = numbers(&e);
        assert_eq!(had.len(), 3 - from);
        for p in ids[from..].iter().copied().chain([ids[0]]) {
            let at = TextPos { p, i: 0 };
            e.write((at, at), "x", &[]).unwrap();
            assert_eq!(numbers(&e), had, "{from}");
        }
    }
}

/// The letters of WordArt show no number: in a list over all the text, the next one was missing.
#[test]
fn a_list_does_not_count_wordart() {
    for (warp, numbers) in [("textNoShape", 5), ("textPlain", 3)] {
        let art = wsp(0, 0, 0, TEXT).replace("<wps:bodyPr anchor=\"ctr\"/>", &format!("<wps:bodyPr><a:prstTxWarp prst=\"{warp}\"/></wps:bodyPr>"));
        let p = "<w:p><w:r><w:t>x</w:t></w:r></w:p>";
        let mut e = editor_with(&format!("{p}{}{p}", drawing(&art)));
        let mut last = e.start().p;
        while let Some(p) = e.neighbor(last, 1) {
            last = p;
        }
        let s = (e.start(), TextPos { p: last, i: 1 });
        e.paragraphs_with(s, &ParaFormat::List(Some(true))).unwrap();
        assert_eq!(part(&mut e, "word/document.xml").matches("<w:numPr>").count(), numbers, "{warp}");
    }
}
