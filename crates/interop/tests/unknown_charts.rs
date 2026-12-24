//! A chart of a kind that nobody here draws, as a map: what the file has for the programs that do not
//! know it is seen, and is what goes to another format.
use ooxml::chart::{modern, preset, write};
use ooxml::Package;
use render::Command;

const MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// The first `frame` of the part, a picture, as what goes in place of a chart with that layout.
fn with_chart(b: Vec<u8>, part: &str, frame: &str, layout: &str) -> Vec<u8> {
    let mut g = preset::sample(0, &["A", "B", "C"], &["a", "b", "c", "d"], &Default::default());
    preset::set_kind(&mut g, preset::COUNT);
    let x = modern::write(&g).replacen("waterfall", layout, 1);
    let mut q = Package::from_bytes(b).unwrap();
    let chart = format!("{}/charts/chartEx1.xml", part.split('/').next().unwrap());
    let id = ooxml::parts::add_part(&mut q, part, &chart, x.into_bytes(), modern::RELATIONSHIP, modern::CONTENT_TYPE).unwrap();
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    let i = s.find(&format!("<{frame}>")).unwrap();
    let j = i + s[i..].find(&format!("</{frame}>")).unwrap() + frame.len() + 3;
    let data = format!("<a:graphic xmlns:a=\"{}\"><a:graphicData uri=\"{ns}\"><cx:chart xmlns:cx=\"{ns}\" xmlns:r=\"{REL}\" r:id=\"{id}\"/></a:graphicData></a:graphic>", write::NAMESPACE.replace("/chart", "/main"), ns = modern::NAMESPACE);
    let own = if frame == "w:drawing" {
        format!("<w:drawing><wp:inline xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\"><wp:extent cx=\"1270000\" cy=\"635000\"/><wp:docPr id=\"77\" name=\"Mapa\"/>{data}</wp:inline></w:drawing>")
    } else {
        format!("<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"77\" name=\"Mapa\"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off xmlns:a=\"{0}\" x=\"0\" y=\"0\"/><a:ext xmlns:a=\"{0}\" cx=\"1270000\" cy=\"635000\"/></p:xfrm>{data}</p:graphicFrame>", write::NAMESPACE.replace("/chart", "/main"))
    };
    let new = format!("<mc:AlternateContent xmlns:mc=\"{MC}\"><mc:Choice xmlns:cx4=\"http://schemas.microsoft.com/office/drawing/2016/5/10/chartex\" Requires=\"cx4\">{own}</mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent>", &s[i..j]);
    q.set(part, format!("{}{new}{}", &s[..i], &s[j..]).into_bytes());
    q.write().unwrap()
}
/// Whether an ODF has a picture, and an object with a chart.
fn has(b: &[u8]) -> (bool, bool) {
    let v = testdir::package::parts(b).unwrap();
    (v.iter().any(|p| p.0.starts_with("Pictures/")), v.iter().any(|p| p.0.ends_with("/content.xml")))
}

#[test]
fn in_a_text() {
    let mut e = document::edit::Editor::blank();
    let at = e.start();
    e.insert_image((at, at), interop::PNG.to_vec(), "png", 100, 60).unwrap();
    let b = e.bytes().unwrap();
    for (layout, known) in [("regionMap", false), ("waterfall", true)] {
        let b = with_chart(b.clone(), "word/document.xml", "w:drawing", layout);
        let d = format!("{:?}", document::Document::from_package(&mut Package::from_bytes(b.clone()).unwrap()).unwrap().sections);
        assert_eq!((d.contains("Image"), d.contains("Chart(")), (!known, known), "{layout}");
        assert_eq!(has(&odf::text::from_docx(&b).unwrap().bytes), (!known, known), "{layout}");
        // And it is still in the file when the rest changes.
        let mut e = document::edit::Editor::from_package(Package::from_bytes(b).unwrap()).unwrap();
        let at = e.start();
        e.insert_image((at, at), interop::PNG.to_vec(), "png", 10, 6).unwrap();
        let q = Package::from_bytes(e.bytes().unwrap()).unwrap();
        assert!(q.exists("word/charts/chartEx1.xml") && q.names().any(|n| n.starts_with("word/media/")));
    }
}
#[test]
fn in_a_slide() {
    let mut e = presentation::edit::Editor::blank();
    e.insert_image(0, interop::PNG.to_vec(), "png", 100, 60).unwrap();
    let b = e.bytes().unwrap();
    for (layout, known) in [("regionMap", false), ("waterfall", true)] {
        let b = with_chart(b.clone(), "ppt/slides/slide1.xml", "p:pic", layout);
        let mut e = presentation::edit::Editor::from_package(Package::from_bytes(b.clone()).unwrap()).unwrap();
        let page = e.draw(0, &mut Default::default()).unwrap().0;
        assert_eq!(page.commands.iter().any(|c| matches!(c, Command::Image { .. })), !known, "{layout}");
        assert_eq!(has(&odf::slides::from_pptx(&b).unwrap().bytes), (!known, known), "{layout}");
    }
}
