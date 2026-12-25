//! Finding and replacing in the SmartArts of a presentation and of a text document.
use super::tests::Bench;
use super::*;

const D: &str = "http://schemas.openxmlformats.org/drawingml/2006";

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

const PICTURE: &str = "<a:blipFill><a:blip r:embed=\"rId1\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>";
/// Gives a part of a SmartArt a picture and a link, with their relationships: `from` says `to` instead, with the picture.
fn with_rels(q: &mut ooxml::Package, dir: &str, part: &str, (from, to): (&str, &str)) {
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    let k = x.find(':').unwrap() + x[x.find(':').unwrap()..].find([' ', '>']).unwrap();
    let x = format!("{} xmlns:r=\"{R}\"{}", &x[..k], &x[k..]);
    let x = x.replacen("<a:rPr lang=\"en-US\"/>", "<a:rPr lang=\"en-US\"><a:hlinkClick r:id=\"rId2\"/></a:rPr>", 1).replacen(from, to, 1);
    assert_eq!((x.matches("r:id=").count(), x.matches("r:embed=").count()), (1, 1), "{x}");
    q.set(part, x.into_bytes());
    q.set(&format!("{dir}/media/art.png"), include_bytes!("../../tests/fixtures/thumbnail.png").to_vec());
    let rels = format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/image\" Target=\"../media/art.png\"/><Relationship Id=\"rId2\" Type=\"{R}/hyperlink\" Target=\"https://example.com/plan\" TargetMode=\"External\"/></Relationships>");
    q.set(&ooxml::parts::rels_path(part), rels.into_bytes());
}
/// Both parts of the SmartArt with a picture and a link, as Office writes them.
fn dressed(q: &mut ooxml::Package, dir: &str) {
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    if !types.contains("Extension=\"png\"") {
        q.set("[Content_Types].xml", types.replacen("<Default ", "<Default Extension=\"png\" ContentType=\"image/png\"/><Default ", 1).into_bytes());
    }
    with_rels(q, dir, &format!("{dir}/diagrams/data1.xml"), ("<dgm:spPr/>", &format!("<dgm:spPr>{PICTURE}</dgm:spPr>")));
    with_rels(q, dir, &format!("{dir}/diagrams/drawing1.xml"), ("</dsp:spPr>", &format!("{PICTURE}</dsp:spPr>")));
}
/// Adds to `part` the SmartArt of the sheet of the tests, and returns what names its data.
fn with_parts(q: &mut ooxml::Package, dir: &str, part: &str) -> String {
    let mut from = ooxml::Package::from_bytes(include_bytes!("../../tests/fixtures/smartart.xlsx").to_vec()).unwrap();
    let drawing = from.part("xl/diagrams/drawing1.xml").unwrap();
    let id = ooxml::parts::add_part(q, part, &format!("{dir}/diagrams/drawing1.xml"), drawing, "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing", "application/vnd.ms-office.drawingml.diagramDrawing+xml").unwrap();
    let data = String::from_utf8(from.part("xl/diagrams/data1.xml").unwrap()).unwrap().replace("relId=\"rId1\"", &format!("relId=\"{id}\""));
    let id = ooxml::parts::add_part(q, part, &format!("{dir}/diagrams/data1.xml"), data.into_bytes(), "diagramData", "application/vnd.openxmlformats-officedocument.drawingml.diagramData+xml").unwrap();
    dressed(q, dir);
    format!("<a:graphic xmlns:a=\"{D}/main\"><a:graphicData uri=\"{D}/diagram\"><dgm:relIds xmlns:dgm=\"{D}/diagram\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:dm=\"{id}\"/></a:graphicData></a:graphic>")
}
fn put(q: &mut ooxml::Package, part: &str, before: &str, new: &str) {
    let x = String::from_utf8(q.part(part).unwrap()).unwrap();
    let k = x.rfind(before).unwrap();
    q.set(part, format!("{}{new}{}", &x[..k], &x[k..]).into_bytes());
}
fn opened(q: &mut ooxml::Package, name: &str) -> Bench {
    let t = testdir::TempDir::new("arts");
    let p = t.join(name);
    std::fs::write(&p, q.write().unwrap()).unwrap();
    let mut b = Bench::new();
    b.app.open(p);
    b.wait();
    b.paint();
    b
}
fn slides() -> Bench {
    let mut q = ooxml::Package::from_bytes(::presentation::edit::Editor::blank().bytes().unwrap()).unwrap();
    let g = with_parts(&mut q, "ppt", "ppt/slides/slide1.xml");
    let frame = format!("<p:graphicFrame xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"><p:nvGraphicFramePr><p:cNvPr id=\"90\" name=\"D\"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off xmlns:a=\"{D}/main\" x=\"900000\" y=\"900000\"/><a:ext xmlns:a=\"{D}/main\" cx=\"3000000\" cy=\"2000000\"/></p:xfrm>{g}</p:graphicFrame>");
    put(&mut q, "ppt/slides/slide1.xml", "</p:spTree>", &frame);
    opened(&mut q, "a.pptx")
}
fn text() -> Bench {
    let mut q = document::blank::template();
    let g = with_parts(&mut q, "word", "word/document.xml");
    let p = |s: &str| format!("<w:p><w:r>{s}</w:r></w:p>");
    let drawing = p(&format!("<w:drawing><wp:inline xmlns:wp=\"{D}/wordprocessingDrawing\"><wp:extent cx=\"3000000\" cy=\"2000000\"/><wp:docPr id=\"90\" name=\"D\"/>{g}</wp:inline></w:drawing>"));
    put(&mut q, "word/document.xml", "<w:sectPr", &(p("<w:t>first plan</w:t>") + &drawing + &p("<w:t>last plan</w:t>")));
    opened(&mut q, "a.docx")
}
fn types(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
    b.paint();
}
/// How many times each part of a SmartArt says something. There is one of each, whatever its name is.
fn said(b: &mut Bench, t: &str) -> [usize; 2] {
    let v = b.app.tabs[0].bytes().unwrap();
    testdir::package::check("a SmartArt", &v);
    let mut q = ooxml::Package::from_bytes(v).unwrap();
    let dir = q.names().find_map(|n| n.split_once("/diagrams/").map(|x| x.0.to_string())).unwrap();
    ["diagrams/data", "diagrams/drawing"].map(|n| {
        let names: Vec<String> = q.names().filter(|x| x.contains(n) && x.ends_with(".xml")).map(String::from).collect();
        assert_eq!(names.len(), 1, "{names:?}");
        // Its picture and its link are still its own.
        let rels = q.relationships(&names[0]);
        assert_eq!(rels.values().filter(|r| !r.external).map(|r| r.target.to_lowercase()).collect::<Vec<_>>(), [format!("{dir}/media/art.png")], "{}", names[0]);
        assert!(q.exists(&format!("{dir}/media/art.png")));
        assert_eq!(rels.values().filter(|r| r.external && r.target.contains("example.com")).count(), 1);
        String::from_utf8(q.part(&names[0]).unwrap()).unwrap().to_lowercase().matches(t).count()
    })
}
/// What was saved, open again.
fn again(b: &mut Bench, name: &str) -> Bench {
    let mut q = ooxml::Package::from_bytes(b.app.tabs[0].bytes().unwrap()).unwrap();
    opened(&mut q, name)
}
fn looks_for(b: &mut Bench, s: &str, by: &str) {
    b.key(Key::Char('f'), true);
    types(b, s);
    b.app.make(Action::ReplaceField);
    types(b, by);
}

#[test]
fn replaces_in_those_of_a_slide() {
    let mut b = slides();
    looks_for(&mut b, "plan", "idea");
    assert_eq!(b.app.match_count().0, 3);
    b.app.make(Action::Replace(false));
    b.paint();
    assert_eq!((b.app.match_count().0, said(&mut b, "idea<")), (2, [1, 1]));
    b.app.make(Action::Replace(true));
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("2 cambios"));
    assert_eq!((said(&mut b, "idea<"), said(&mut b, "plan<")), ([3, 3], [0, 0]));
    b.app.make(Action::CloseSearch);
    b.app.make(Action::Undo);
    assert_eq!(said(&mut b, "idea<"), [1, 1]);
    b.app.make(Action::Undo);
    assert_eq!((said(&mut b, "idea<"), said(&mut b, "plan<")), ([0, 0], [3, 3]));
    b.app.make(Action::Redo);
    b.app.make(Action::Redo);
    assert_eq!(said(&mut b, "idea<"), [3, 3]);
    // And after saving there are others to look for.
    looks_for(&mut b, "idea", "plan");
    assert_eq!(b.app.match_count().0, 3);
    let mut b = again(&mut b, "again.pptx");
    looks_for(&mut b, "idea", "plan");
    b.app.make(Action::Replace(true));
    assert_eq!((said(&mut b, "idea<"), said(&mut b, "plan<")), ([0, 0], [3, 3]));
}

#[test]
fn replaces_in_those_of_a_text() {
    let mut b = text();
    let words = |b: &mut Bench| {
        let mut q = ooxml::Package::from_bytes(b.app.tabs[0].bytes().unwrap()).unwrap();
        String::from_utf8(q.part("word/document.xml").unwrap()).unwrap().matches("idea<").count()
    };
    looks_for(&mut b, "plan", "idea");
    assert_eq!(b.app.match_count().0, 5);
    // The first of the text, and the first of the SmartArt.
    b.app.make(Action::Replace(false));
    b.paint();
    assert_eq!((b.app.match_count().0, words(&mut b), said(&mut b, "idea<")), (4, 1, [0, 0]));
    b.app.make(Action::Replace(false));
    b.paint();
    assert_eq!((b.app.match_count().0, words(&mut b), said(&mut b, "idea<")), (3, 1, [1, 1]), "{:?}", b.app.tabs[0].note);
    b.app.make(Action::Replace(true));
    assert_eq!(b.app.tabs[0].note.as_deref(), Some("3 cambios"));
    assert_eq!((words(&mut b), said(&mut b, "idea<"), said(&mut b, "plan<")), (2, [3, 3], [0, 0]));
    b.app.make(Action::CloseSearch);
    b.app.make(Action::Undo);
    assert_eq!((words(&mut b), said(&mut b, "idea<")), (1, [1, 1]));
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!((words(&mut b), said(&mut b, "idea<"), said(&mut b, "plan<")), (0, [0, 0], [3, 3]));
    b.app.make(Action::Redo);
    b.app.make(Action::Redo);
    assert_eq!((words(&mut b), said(&mut b, "idea<")), (1, [1, 1]));
    let mut b = again(&mut b, "again.docx");
    looks_for(&mut b, "idea", "plan");
    b.app.make(Action::Replace(true));
    assert_eq!((said(&mut b, "idea<"), said(&mut b, "plan<")), ([0, 0], [3, 3]));
}

/// Here it is changed in its place.
#[test]
fn replaces_in_those_of_a_sheet() {
    let mut q = ooxml::Package::from_bytes(include_bytes!("../../tests/fixtures/smartart.xlsx").to_vec()).unwrap();
    dressed(&mut q, "xl");
    let mut b = opened(&mut q, "a.xlsx");
    looks_for(&mut b, "plan", "idea");
    b.app.make(Action::Replace(true));
    assert_eq!((said(&mut b, "idea<"), said(&mut b, "plan<")), ([3, 3], [0, 0]));
    b.app.make(Action::CloseSearch);
    b.app.make(Action::Undo);
    assert_eq!((said(&mut b, "idea<"), said(&mut b, "plan<")), ([0, 0], [3, 3]));
    b.app.make(Action::Redo);
    assert_eq!(said(&mut b, "idea<"), [3, 3]);
}
