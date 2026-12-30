//! What is saved is valid, also when what was read was not.
use super::objects::{NewShape, ShapeKind, Wrapper};
use super::*;
use ooxml::chart::{data, preset};

const ALL: [Wrapper; 6] = [Wrapper::Square, Wrapper::Narrow, Wrapper::TopAndBottom, Wrapper::Behind, Wrapper::InFront, Wrapper::Inline];
const TEXTS: [&str; 4] = ["R&D", "a < b", "R&D <x>", "&amp; <b/> ]]> \"q\" 'r'"];
/// A pixel.
pub(crate) const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";

fn start() -> (Editor, Selection) {
    let mut e = Editor::blank();
    let s = e.start();
    let s = e.write((s, s), "Antes ", &[]).unwrap();
    (e, s)
}
fn with_picture() -> (Editor, Selection) {
    let (mut e, s) = start();
    let s = e.insert_picture(s, PNG.to_vec(), None, "png", 200, 100).unwrap();
    (e, s)
}
fn with_chart() -> (Editor, Selection) {
    let (mut e, s) = start();
    let g = preset::sample(preset::COLUMNS, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    let book = data::book(&data::table(&g).rows).unwrap();
    let s = e.insert_chart(s, &g, book).unwrap();
    (e, s)
}
fn with_shape(text: &str) -> (Editor, Selection) {
    let (mut e, s) = start();
    let f = NewShape { kind: ShapeKind::Rectangle, fill: Some(0x4472C4), shape_outline: None, text: text.into(), width: 200., height: 80., x: None, y: 0. };
    let s = e.insert_shape(s, &f).unwrap();
    (e, s)
}
fn drawing(e: &Editor) -> u32 {
    let mut v = vec![];
    e.tree.root.walk(&mut |x| if x.is("drawing") { v.push(x.id) });
    assert_eq!(v.len(), 1);
    v[0]
}
fn part(b: &[u8], name: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(name).unwrap().to_vec()).unwrap()
}
fn set(b: &[u8], name: &str, x: &str) -> Vec<u8> {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    q.set(name, x.as_bytes().to_vec());
    q.write().unwrap()
}
const MAIN: &str = "word/document.xml";

/// As 0.4.3 left it: the anchor without its prefix, and the text as typed.
fn as_before(b: &[u8]) -> Vec<u8> {
    let mut x = part(b, MAIN);
    let i = x.find("<wp:anchor").unwrap();
    let wp = format!(" xmlns:wp=\"{}\"", objects::WP);
    x = x[..i].to_string() + &x[i..].replacen(&wp, "", 1).replace("R&amp;D", "R&D");
    set(b, MAIN, &x)
}
/// Every document of these tests, with some text it has to have.
fn saved() -> Vec<(String, Vec<u8>, &'static str)> {
    let mut v = vec![];
    for (what, made) in [("picture", with_picture as fn() -> _), ("chart", with_chart)] {
        for how in ALL {
            let (mut e, s): (Editor, Selection) = made();
            let d = drawing(&e);
            let s = e.wrap(s, d, Wrapper::Square).unwrap();
            let d = drawing(&e);
            e.wrap(s, d, how).unwrap();
            v.push((format!("{what} {how:?}"), e.bytes().unwrap(), "Antes"));
        }
    }
    for t in TEXTS {
        let (mut e, s) = with_shape("x");
        let d = drawing(&e);
        e.set_shape_text(s, d, t).unwrap();
        v.push((format!("shape {t}"), e.bytes().unwrap(), t));
        v.push((format!("new shape {t}"), with_shape(t).0.bytes().unwrap(), t));
    }
    for (note, name) in OTHERS {
        let (mut e, s) = elsewhere(note);
        e.insert_picture(s, PNG.to_vec(), None, "png", 200, 100).unwrap();
        v.push((format!("picture in {name}"), e.bytes().unwrap(), "Antes"));
    }
    for (what, b) in damaged() {
        let mut e = Editor::new(b).unwrap();
        assert!(e.mend(), "{what}");
        v.push((what, e.bytes().unwrap(), "Antes"));
    }
    v
}
fn damaged() -> Vec<(String, Vec<u8>)> {
    let (mut e, s) = with_picture();
    let d = drawing(&e);
    e.wrap(s, d, Wrapper::Square).unwrap();
    let picture = as_before(&e.bytes().unwrap());
    let shape = {
        let b = with_shape("R&D").0.bytes().unwrap();
        let x = part(&b, MAIN).replace("R&amp;D", "R&D");
        set(&b, MAIN, &x)
    };
    vec![("damaged picture".into(), picture), ("damaged shape".into(), shape)]
}

/// Whether it is said on opening it, as the program does.
fn seen(b: &[u8]) -> bool {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    Document::from_package(&mut q).unwrap();
    super::mend::damaged(&mut q)
}

#[test]
fn saved_documents_are_valid() {
    for (what, b, _) in saved() {
        assert!(!seen(&b), "{what}");
        testdir::package::check(&what, &b);
    }
}

#[test]
fn what_is_mended_loses_nothing() {
    for (what, b) in damaged() {
        assert!(seen(&b), "{what}: not said on opening");
        assert!(!testdir::package::problems(&b).is_empty(), "{what}: it is not damaged");
        let mut e = Editor::new(b.clone()).unwrap();
        let before = format!("{:?}", e.doc.sections);
        let r = e.bytes().unwrap();
        testdir::package::check(&what, &r);
        // Only the declaration and the `&` are new.
        let wp = format!(" xmlns:wp=\"{}\"", objects::WP);
        let plain = |b: &[u8]| part(b, MAIN).replace(&wp, "").replace("R&amp;D", "R&D");
        assert_eq!(plain(&b), plain(&r), "{what}");
        let mut again = Editor::new(r.clone()).unwrap();
        assert!(!again.mend() && !seen(&r), "{what}");
        assert_eq!(format!("{:?}", again.doc.sections), before, "{what}");
        assert_eq!(part(&again.bytes().unwrap(), MAIN), part(&r, MAIN), "{what}");
    }
}

fn header() -> HeaderText {
    HeaderText { zones: ["Cabecera".into(), String::new(), String::new()], ..Default::default() }
}

#[test]
fn headers_and_notes_too() {
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let (mut e, s) = start();
    e.set_header_text(s, false, &header()).unwrap();
    let b = e.bytes().unwrap();
    let mut q = Package::from_bytes(b).unwrap();
    let rels = "word/_rels/document.xml.rels";
    let mut x = String::from_utf8(q.part(rels).unwrap().to_vec()).unwrap();
    let i = x.find("</Relationships>").unwrap();
    x.insert_str(i, &format!("<Relationship Id=\"nota\" Type=\"{r}/footnotes\" Target=\"footnotes.xml\"/>"));
    let header = "word/encabezado1.xml";
    assert!(q.exists(header));
    q.set(rels, x.into_bytes());
    // A note that nothing marks would not be in the document.
    let text = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    q.set("word/document.xml", text.replacen("</w:p>", "<w:r><w:footnoteReference w:id=\"1\"/></w:r></w:p>", 1).into_bytes());
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap().to_vec()).unwrap();
    q.set("[Content_Types].xml", types.replace("</Types>", "<Override PartName=\"/word/footnotes.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml\"/></Types>").into_bytes());
    let bad = "<w:p><w:r><w:t>I&D</w:t></w:r><w:r><w:drawing><wp:anchor behindDoc=\"0\"><wp:extent cx=\"9\" cy=\"9\"/><wp:docPr id=\"7\" name=\"&\"/><a:graphic><a:graphicData uri=\"u\"/></a:graphic></wp:anchor></w:drawing></w:r></w:p>";
    q.set(header, format!("<w:hdr xmlns:w=\"{W}\">{bad}</w:hdr>").into_bytes());
    q.set("word/footnotes.xml", format!("<w:footnotes xmlns:w=\"{W}\"><w:footnote w:id=\"1\">{bad}</w:footnote></w:footnotes>").into_bytes());
    let mut e = Editor::new(q.write().unwrap()).unwrap();
    let b = e.bytes().unwrap();
    testdir::package::check("header and notes", &b);
    for p in [header, "word/footnotes.xml"] {
        assert!(part(&b, p).contains("I&amp;D") && part(&b, p).contains("name=\"&amp;\""), "{p}");
    }
}

/// The cursor in the header of a new document, or in a note.
fn elsewhere(note: bool) -> (Editor, Selection) {
    let (mut e, s) = start();
    if note {
        let s = e.insert_note(s, false).unwrap();
        return (e, s);
    }
    e.set_header_text(s, false, &header()).unwrap();
    let mut p = 0;
    for z in e.doc.sections[0].headers.iter().flatten() {
        paragraphs(z, &mut |q| p = q.id);
    }
    let t = TextPos { p, i: 0 };
    (e, (t, t))
}
const OTHERS: [(bool, &str); 2] = [(false, "word/encabezado1.xml"), (true, "word/footnotes.xml")];

#[test]
fn pictures_and_links_of_headers_and_notes_are_theirs() {
    for (note, name) in OTHERS {
        let has = |e: &mut Editor, what: &str, n: usize| {
            let b = e.bytes().unwrap();
            testdir::package::check(what, &b);
            let r = Package::from_bytes(b).unwrap().relationships(name);
            assert_eq!(r.len(), n, "{what} {name}: {:?}", r.keys());
        };
        let (mut e, s) = elsewhere(note);
        let s = e.insert_picture(s, PNG.to_vec(), Some(b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec()), "png", 20, 10).unwrap();
        has(&mut e, "picture", 2);
        e.set_link(s, "https://example.org/?a&b", "R&D").unwrap();
        has(&mut e, "link", 3);

        // From the text, with its picture and its link.
        let (mut e, s) = elsewhere(note);
        let from = e.start();
        let t = e.insert_picture((from, from), PNG.to_vec(), None, "png", 20, 10).unwrap();
        let t = e.set_link(t, "https://example.org/", "sitio").unwrap();
        let c = e.copy((from, t.1)).unwrap();
        e.paste(s, &c).unwrap();
        has(&mut e, "pasted", 2);
        // And back.
        let c = e.copy((TextPos { i: 0, ..s.0 }, TextPos { i: e.len(s.0.p), ..s.0 })).unwrap();
        let end = e.start();
        e.paste((end, end), &c).unwrap();
        has(&mut e, "pasted back", 2);
    }
}

/// Taken from a header or a note to the text, or the other way, a picture is still that one: in the part where it goes,
/// its name may be that of something else.
#[test]
fn a_picture_taken_to_another_part() {
    for (note, name) in OTHERS {
        for out in [true, false] {
            for (inline, tracked) in [(true, false), (true, true), (false, false), (false, true)] {
                let what = format!("{name} {out} {inline} {tracked}");
                let (mut e, s) = elsewhere(note);
                let text = (e.start(), e.start());
                e.insert_picture(if out { s } else { text }, PNG.to_vec(), None, "png", 20, 10).unwrap();
                let mut e = Editor::new(e.bytes().unwrap()).unwrap();
                let (at, id) = e.ids.clone().into_iter().find_map(|p| Some((p, runs(&e.fonts(p)).find(|r| e.object_info(r.1.id).is_some())?.1.id))).unwrap();
                assert_eq!(e.part_of_id(at).is_some(), out, "{what}");
                let from = TextPos { p: at, i: 0 };
                let to = if out { e.start() } else { let p = *e.ids.iter().find(|p| e.part_of_id(**p).is_some()).unwrap(); TextPos { p, i: 0 } };
                let mut s = (from, from);
                if !inline {
                    s = e.wrap(s, id, Wrapper::Square).unwrap();
                }
                e.doc.track_changes = tracked;
                if inline { e.move_inline(s, id, to) } else { e.move_object_to(s, id, 30., to, 20.) }.unwrap();
                assert_eq!(e.part_of_id(id).is_some(), !out, "{what}");
                assert!(e.image_data(id).is_some_and(|d| d.0 == PNG), "{what}");
                let b = e.bytes().unwrap();
                testdir::package::check(&what, &b);
                e.undo(false);
                assert_eq!(e.part_of_id(id).is_some(), out, "{what}");
                assert!(e.image_data(id).is_some_and(|d| d.0 == PNG), "{what}, undone");
            }
        }
    }
}

#[test]
fn a_picture_left_without_its_file_gets_it_back() {
    for (note, name) in OTHERS {
        let (mut e, s) = elsewhere(note);
        e.insert_picture(s, PNG.to_vec(), None, "png", 20, 10).unwrap();
        // As 0.4.3 wrote it: with a name that only the document had.
        let b = e.bytes().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        let x = String::from_utf8(q.part(name).unwrap()).unwrap();
        q.set(name, x.replace("r:embed=\"rId1\"", "r:embed=\"rId77\"").into_bytes());
        let own = ooxml::parts::rels_path(name);
        let rels = String::from_utf8(q.part(&own).unwrap()).unwrap();
        let main = "word/_rels/document.xml.rels";
        let all = String::from_utf8(q.part(main).unwrap()).unwrap();
        let picture = &rels[rels.find("<Relationship ").unwrap()..rels.find("</Relationships>").unwrap()];
        q.set(main, all.replace("</Relationships>", &(picture.replace("rId1", "rId77") + "</Relationships>")).into_bytes());
        q.delete(&own);
        let b = q.write().unwrap();
        assert!(!testdir::package::problems(&b).is_empty() && seen(&b));
        let mut e = Editor::new(b).unwrap();
        assert!(e.mend());
        let b = e.bytes().unwrap();
        testdir::package::check(name, &b);
        assert_eq!(Package::from_bytes(b).unwrap().relationships(name)["rId77"].target, "word/media/imagen1.png");
    }
}

/// `cargo test -p document -- --ignored libreoffice`
#[test]
#[ignore = "needs LibreOffice"]
fn libreoffice_opens_them() {
    let dir = testdir::TempDir::new("mend-lo");
    let mut files = vec![];
    let v = saved();
    for (i, x) in v.iter().enumerate() {
        let f = dir.join(format!("{i}.docx"));
        std::fs::write(&f, &x.1).unwrap();
        files.push(f);
    }
    let st = std::process::Command::new("timeout")
        .args(["240", "soffice"])
        .arg(format!("-env:UserInstallation=file://{}", dir.join("profile").display()))
        .args(["--headless", "--norestore", "--convert-to", "fodt", "--outdir"])
        .arg(dir.join("out"))
        .args(&files)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(st.success());
    for (i, (what, _, text)) in v.iter().enumerate() {
        let x = std::fs::read_to_string(dir.join(format!("out/{i}.fodt"))).unwrap_or_else(|e| panic!("{what}: not opened ({e})"));
        let quotes = |s: &str| s.replace("&quot;", "\"").replace("&apos;", "'");
        assert!(quotes(&x).contains(&quotes(&ooxml::tree::escape(text))), "{what}");
        assert!(x.contains(if what.contains("chart") { "<draw:object" } else if what.contains("shape") { "<draw:custom-shape" } else { "<draw:image" }), "{what}");
    }
}

/// A picture hangs below its line, as those of LibreOffice do: that is where it is, and not how the letters
/// written after it, or in its place, are.
#[test]
fn letters_are_not_as_low_as_the_picture_beside_them() {
    for field in [false, true] {
        for place in ["after", "instead", "next paragraph"] {
            let (mut e, s) = with_picture();
            let before = TextPos { i: "Antes ".len() as u32, ..s.1 };
            assert!(before.i < s.1.i);
            e.format_value((before, s.1), &[CharFormat::Raise(-30.), CharFormat::Bold(true)]).unwrap();
            let s = match place {
                "after" => (s.1, s.1),
                "instead" => (before, s.1),
                _ => e.split((s.1, s.1)).unwrap(),
            };
            if field { e.insert_field(s, links::NewField::Page, 1, 1) } else { e.write(s, "x", &[]) }.unwrap();
            let b = e.bytes().unwrap();
            let x = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
            let pictures = (place != "instead") as usize;
            assert_eq!(x.matches("<w:position").count(), pictures, "{field} {place} {x}");
            assert!(x.matches("<w:b ").count() > pictures, "{x}");
        }
    }
}
