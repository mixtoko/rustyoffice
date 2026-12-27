//! What a PPTX loses on its way to ODP is told, and what only this program shows of it.
use super::from_pptx;
use presentation::edit::Editor;

const SLIDE: &str = "ppt/slides/slide1.xml";
fn told(shape: &str, text: &str) -> Vec<String> {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let s = String::from_utf8(q.part(SLIDE).unwrap()).unwrap();
    let sp = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"90\" name=\"F\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{shape}</p:spPr><p:txBody><a:bodyPr/>{text}</p:txBody></p:sp>");
    q.set(SLIDE, s.replacen("</p:spTree>", &format!("{sp}</p:spTree>"), 1).into_bytes());
    from_pptx(&q.write().unwrap()).unwrap().warnings
}

#[test]
fn what_an_odp_goes_without_is_told() {
    let text = |p: &str, r: &str| format!("<a:p><a:pPr {p}/><a:r><a:rPr lang=\"es-ES\"{r}</a:rPr><a:t>uno</a:t></a:r></a:p>");
    let plain = || text("", ">");
    let stops = "<a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst>";
    let red = "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>";
    for (shape, text, what) in [
        (format!("<a:ln w=\"50000\" cmpd=\"dbl\">{red}</a:ln>"), plain(), "dobles"),
        (format!("<a:ln w=\"50000\"><a:gradFill>{stops}</a:gradFill></a:ln>"), plain(), "degradado o con trama se guardan"),
        (String::new(), text("", &format!("><a:gradFill>{stops}</a:gradFill>")), "degradado o con trama se guardan"),
        (String::new(), text("", "><a:blipFill><a:tile/></a:blipFill>"), "con una imagen"),
        (String::new(), text("algn=\"dist\"", ">"), "distribuidos"),
        (format!("<a:gradFill>{stops}<a:path path=\"circle\"><a:fillToRect r=\"100000\" b=\"100000\"/></a:path></a:gradFill>"), plain(), "del centro"),
    ] {
        let w = told(&shape, &text);
        assert!(w.len() == 1 && w[0].contains(what), "{what}: {w:?}");
    }
    let centred = format!("<a:gradFill>{stops}<a:path path=\"circle\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path></a:gradFill><a:ln cmpd=\"sng\">{red}</a:ln>");
    let w = told(&centred, &text("algn=\"just\"", &format!(" u=\"sng\"><a:uFill>{red}</a:uFill>")));
    assert!(w.is_empty(), "{w:?}");
}
#[test]
fn a_zoom_is_told() {
    let mut e = Editor::new(Editor::blank().bytes().unwrap()).unwrap();
    e.new_slide(Some(0), 0).unwrap();
    assert!(from_pptx(&e.bytes().unwrap()).unwrap().warnings.is_empty());
    e.insert_zooms(0, &[(1, b"\x89PNG\r\n\x1a\n".to_vec())], true).unwrap();
    let w = from_pptx(&e.bytes().unwrap()).unwrap().warnings;
    assert!(w.len() == 1 && w[0].contains("zooms"), "{w:?}");
}
