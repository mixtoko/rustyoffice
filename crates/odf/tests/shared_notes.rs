//! A presentation whose slides all point to the same notes, that are long: read only a few times.
use ooxml::Package;

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const P: &str = "xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

fn rels(v: impl Iterator<Item = (String, &'static str, String)>) -> Vec<u8> {
    let v: String = v.map(|(id, kind, to)| format!("<Relationship Id=\"{id}\" Type=\"{R}/{kind}\" Target=\"{to}\"/>")).collect();
    format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{v}</Relationships>").into_bytes()
}

#[test]
fn long_notes_that_all_the_slides_share() {
    const N: usize = 800;
    let mut q = Package::from_bytes(presentation::edit::Editor::blank().bytes().unwrap()).unwrap();
    let ids: String = (0..N).map(|i| format!("<p:sldId id=\"{}\" r:id=\"s{i}\"/>", 256 + i)).collect();
    q.set("ppt/presentation.xml", format!("<p:presentation {P}><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"9144000\" cy=\"6858000\"/></p:presentation>").into_bytes());
    q.set("ppt/_rels/presentation.xml.rels", rels((0..N).map(|i| (format!("s{i}"), "slide", format!("slides/n{i}.xml")))));
    for i in 0..N {
        q.set(&format!("ppt/slides/n{i}.xml"), format!("<p:sld {P}><p:cSld><p:spTree/></p:cSld></p:sld>").into_bytes());
        q.set(&format!("ppt/slides/_rels/n{i}.xml.rels"), rels([("n".to_string(), "notesSlide", "../notes.xml".to_string())].into_iter()));
    }
    let text = "<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"N\"/><p:cNvSpPr/><p:nvPr><p:ph type=\"body\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>Shared words</a:t></a:r></a:p></p:txBody></p:sp>";
    q.set("ppt/notes.xml", format!("<p:notes {P}><p:cSld><p:spTree>{text}</p:spTree></p:cSld><p:extLst>{}</p:extLst></p:notes>", "<p:x/>".repeat(200_000)).into_bytes());
    let b = q.write().unwrap();
    let t = testdir::CpuTimer::start();
    let odp = odf::slides::from_pptx(&b).unwrap().bytes;
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
    let x = String::from_utf8(Package::from_bytes(odp).unwrap().part("content.xml").unwrap()).unwrap();
    assert_eq!((x.matches("<draw:page ").count(), x.matches("Shared words").count()), (N, N));
}
