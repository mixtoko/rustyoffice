//! What a PPTX loses on its way to ODP is told.
use super::from_pptx;
use presentation::edit::Editor;

const SLIDE: &str = "ppt/slides/slide1.xml";
fn told(shape: &str, text: &str, about: impl Fn(&str, String) -> String) -> Vec<String> {
    let mut q = ooxml::Package::from_bytes(Editor::blank().bytes().unwrap()).unwrap();
    let s = String::from_utf8(q.part(SLIDE).unwrap()).unwrap();
    let sp = format!("<p:sp><p:nvSpPr><p:cNvPr id=\"90\" name=\"F\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"900000\" cy=\"900000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{shape}</p:spPr><p:txBody><a:bodyPr/>{text}</p:txBody></p:sp>");
    q.set(SLIDE, s.replacen("</p:spTree>", &format!("{sp}</p:spTree>"), 1).into_bytes());
    for n in ["ppt/presentation.xml", "ppt/presProps.xml"] {
        let x = String::from_utf8(q.part(n).unwrap()).unwrap();
        let y = about(n, x);
        q.set(n, y.into_bytes());
    }
    from_pptx(&q.write().unwrap()).unwrap().warnings
}

#[test]
fn what_an_odp_goes_without_is_told() {
    let same = |_: &str, x: String| x;
    let text = |p: &str, r: &str| format!("<a:p><a:pPr {p}/><a:r><a:rPr lang=\"es-ES\"{r}</a:rPr><a:t>uno</a:t></a:r></a:p>");
    let plain = || text("", ">");
    let stops = "<a:gsLst><a:gs pos=\"0\"><a:srgbClr val=\"FF0000\"/></a:gs><a:gs pos=\"100000\"><a:srgbClr val=\"0000FF\"/></a:gs></a:gsLst>";
    let red = "<a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill>";
    for (shape, text, what) in [
        (format!("<a:ln w=\"50000\" cmpd=\"dbl\">{red}</a:ln>"), plain(), "dobles"),
        (format!("<a:ln w=\"50000\"><a:gradFill>{stops}</a:gradFill></a:ln>"), plain(), "degradado quedan"),
        (String::new(), text("", &format!("><a:gradFill>{stops}</a:gradFill>")), "degradado quedan"),
        (String::new(), text("", &format!(" u=\"sng\"><a:uLn w=\"9525\">{red}</a:uLn>")), "subrayado"),
        (String::new(), text("algn=\"dist\"", ">"), "distribuidos"),
        (format!("<a:gradFill>{stops}<a:path path=\"circle\"><a:fillToRect r=\"100000\" b=\"100000\"/></a:path></a:gradFill>"), plain(), "del centro"),
    ] {
        let w = told(&shape, &text, same);
        assert!(w.len() == 1 && w[0].contains(what), "{what}: {w:?}");
    }
    let centred = format!("<a:gradFill>{stops}<a:path path=\"circle\"><a:fillToRect l=\"50000\" t=\"50000\" r=\"50000\" b=\"50000\"/></a:path></a:gradFill><a:ln cmpd=\"sng\">{red}</a:ln>");
    let w = told(&centred, &text("algn=\"just\"", &format!(" u=\"sng\"><a:uFill>{red}</a:uFill>")), same);
    assert!(w.is_empty(), "{w:?}");
}

#[test]
fn what_the_show_goes_without_is_told() {
    let pen = |c: &'static str| {
        move |n: &str, x: String| {
            if n != "ppt/presProps.xml" {
                return x;
            }
            let at = x.find("<p:presentationPr").unwrap();
            let end = at + x[at..].find('>').unwrap();
            let open = x[at..end].trim_end_matches('/');
            format!("{}{open}><p:showPr><p:present/><p:penClr>{c}</p:penClr></p:showPr></p:presentationPr>", &x[..at])
        }
    };
    let text = "<a:p/>";
    assert!(told("", text, pen("<a:srgbClr val=\"00FF00\"/>"))[0].contains("lápiz"));
    assert!(told("", text, pen("<a:prstClr val=\"red\"/>")).is_empty());
    let w = told("", text, |n, x| if n == "ppt/presentation.xml" { x.replacen("<p:presentation ", "<p:presentation showSpecialPlsOnTitleSld=\"0\" ", 1) } else { x });
    assert!(w.len() == 1 && w[0].contains("título"), "{w:?}");
}
