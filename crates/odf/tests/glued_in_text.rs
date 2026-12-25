//! What the lines of a text document are glued to, between DOCX and ODT.
use odf::text;
use std::io::{Read, Write};

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;

fn part(b: &[u8], n: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
    let mut s = String::new();
    z.by_name(n).unwrap().read_to_string(&mut s).unwrap();
    s
}
fn docx(body: &str) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default();
    for (n, s) in [
        ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_string()),
        ("_rels/.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#.to_string()),
        ("word/document.xml", format!("<w:document {W}><w:body>{body}<w:sectPr/></w:body></w:document>")),
    ] {
        z.start_file(n, o).unwrap();
        z.write_all(s.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
/// One at the front of the text, in points.
fn drawing(id: u32, [x, y, w, h]: [i32; 4], uri: &str, inside: &str) -> String {
    let e = |v: i32| v * 12_700;
    format!("<w:p><w:r><mc:AlternateContent><mc:Choice Requires=\"wps\"><w:drawing><wp:anchor behindDoc=\"0\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\" relativeHeight=\"{id}\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"page\"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"page\"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx=\"{}\" cy=\"{}\"/><wp:wrapNone/><wp:docPr id=\"{id}\" name=\"D{id}\"/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/{uri}\">{inside}</a:graphicData></a:graphic></wp:anchor></w:drawing></mc:Choice></mc:AlternateContent></w:r></w:p>", e(x), e(y), e(w), e(h))
}
fn shape(id: Option<u32>, preset: &str, [x, y, w, h]: [i32; 4], glued: Option<[(u32, u32); 2]>, text: &str) -> String {
    let e = |v: i32| v * 12_700;
    let own = id.map_or(String::new(), |id| format!("<wps:cNvPr id=\"{id}\" name=\"S{id}\"/>"));
    let kind = match glued {
        Some([a, b]) => format!("<wps:cNvCnPr><a:stCxn id=\"{}\" idx=\"{}\"/><a:endCxn id=\"{}\" idx=\"{}\"/></wps:cNvCnPr>", a.0, a.1, b.0, b.1),
        None => "<wps:cNvSpPr/>".into(),
    };
    let text = if text.is_empty() { String::new() } else { format!("<wps:txbx><w:txbxContent><w:p><w:r><w:t>{text}</w:t></w:r></w:p></w:txbxContent></wps:txbx>") };
    format!("<wps:wsp>{own}{kind}<wps:spPr><a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"{preset}\"><a:avLst/></a:prstGeom><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln></wps:spPr>{text}<wps:bodyPr/></wps:wsp>", e(x), e(y), e(w), e(h))
}
/// What the lines say: the text or the preset of the shape at each end, and its point.
fn joints(docx: &str) -> Vec<[(String, u32); 2]> {
    let value = |x: &str, k: &str| x.split_once(&format!("{k}=\"")).map(|v| v.1.split('"').next().unwrap().to_string());
    let names: std::collections::HashMap<String, String> = docx
        .split("<wps:wsp>")
        .skip(1)
        .zip(docx.split("<wps:wsp>"))
        .filter(|(x, _)| !x.contains("Cxn id"))
        .map(|(x, before)| {
            let own = x.starts_with("<wps:cNvPr").then(|| value(x, "id")).flatten();
            (own.unwrap_or_else(|| value(before.rsplit("<wp:docPr").next().unwrap(), "id").unwrap()), value(x, "prst").unwrap())
        })
        .collect();
    let end = |x: &str, k: &str| {
        let x = x.split_once(k).unwrap().1;
        (names[&value(x, "id").unwrap()].clone(), value(x, "idx").unwrap().parse().unwrap())
    };
    docx.split("<wps:cNvCnPr>").skip(1).map(|x| [end(x, "<a:stCxn"), end(x, "<a:endCxn")]).collect()
}
fn whole(b: &[u8]) -> (String, String, String) {
    let odt = text::from_docx(b).unwrap().bytes;
    testdir::package::check("glued lines in ODT", &odt);
    let back = text::to_docx(&odt).unwrap().bytes;
    testdir::package::check("glued lines, back", &back);
    let again = text::from_docx(&back).unwrap().bytes;
    let ends = |x: &str| x.matches("draw:start-shape=").count() + x.matches("draw:end-shape=").count();
    let x = part(&odt, "content.xml");
    assert_eq!(ends(&x), ends(&part(&again, "content.xml")));
    (x, part(&back, "word/document.xml"), part(b, "word/document.xml"))
}

#[test]
fn the_ones_of_a_group_and_those_of_the_text() {
    let group = format!(
        "<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"3810000\" cy=\"2540000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"3810000\" cy=\"2540000\"/></a:xfrm></wpg:grpSpPr>{}{}{}{}</wpg:wgp>",
        shape(Some(31), "ellipse", [0, 0, 100, 50], None, "one"),
        shape(Some(33), "bentConnector3", [100, 25, 100, 150], Some([(31, 6), (32, 1)]), ""),
        shape(Some(32), "rect", [200, 150, 100, 50], None, ""),
        // To one that is outside, later.
        shape(Some(34), "straightConnector1", [50, 50, 10, 100], Some([(31, 4), (41, 0)]), ""),
    );
    let body = [
        drawing(30, [50, 50, 300, 200], "wordprocessingGroup", &group),
        drawing(43, [150, 325, 150, 75], "wordprocessingShape", &shape(None, "curvedConnector3", [0, 0, 150, 75], Some([(41, 5), (42, 1)]), "")),
        drawing(41, [50, 300, 100, 50], "wordprocessingShape", &shape(None, "hexagon", [0, 0, 100, 50], None, "two")),
        drawing(42, [300, 375, 100, 50], "wordprocessingShape", &shape(None, "roundRect", [0, 0, 100, 50], None, "")),
    ]
    .concat();
    let (odt, back, was) = whole(&docx(&body));
    assert_eq!(odt.matches("<draw:connector").count(), 3, "{odt}");
    for kind in ["standard", "line", "curve"] {
        assert!(odt.contains(&format!("draw:type=\"{kind}\"")), "{kind}: {odt}");
    }
    let sorted = |x: &str| {
        let mut v = joints(x);
        v.sort();
        v
    };
    assert_eq!(sorted(&was), sorted(&back), "{odt}\n{back}");
}
#[test]
fn what_is_not_there_is_not_said() {
    let one = |id: u32| drawing(9, [50, 50, 100, 50], "wordprocessingShape", &shape(None, "line", [0, 0, 100, 50], Some([(id, 0), (id, 77)]), ""));
    for id in [9, 12, u32::MAX, 1 << 31] {
        let (odt, back, _) = whole(&docx(&one(id)));
        assert!(!odt.contains("draw:start-shape") && !back.contains("Cxn id") && back.contains("<wps:wsp>"), "{id}: {odt}");
    }
}
#[test]
fn many_are_not_slow() {
    let time = |n: u32| {
        let body: String = (0..n).map(|k| drawing(2 * k + 1, [50, 50, 9, 9], "wordprocessingShape", &shape(None, "rect", [0, 0, 9, 9], None, "")) + &drawing(2 * k + 2, [50, 50, 9, 9], "wordprocessingShape", &shape(None, "line", [0, 0, 9, 9], Some([(2 * k + 1, 0), (2 * (n - k) - 1, 2)]), ""))).collect();
        let b = docx(&body);
        let t = testdir::CpuTimer::start();
        let odt = text::from_docx(&b).unwrap().bytes;
        let back = text::to_docx(&odt).unwrap().bytes;
        assert_eq!(part(&back, "word/document.xml").matches("<a:stCxn").count(), n as usize);
        t.elapsed().as_secs_f64()
    };
    let (a, b) = (time(300), time(3000));
    assert!(b < a * 40. + 0.5, "{a} {b}");
}
/// An elbow is bent where the file says, glued or not, coming from either side.
#[test]
fn elbows_keep_where_they_bend() {
    for glued in [None, Some([(41, 3), (42, 1)])] {
        let line = shape(None, "bentConnector3", [0, 0, 100, 100], glued, "").replacen("<a:avLst/>", "<a:avLst><a:gd name=\"adj1\" fmla=\"val 25000\"/></a:avLst>", 1);
        let line = if glued.is_none() { line.replace("<wps:cNvSpPr/>", "<wps:cNvCnPr/>") } else { line };
        let body = [
            drawing(41, [50, 50, 100, 50], "wordprocessingShape", &shape(None, "rect", [0, 0, 100, 50], None, "")),
            drawing(43, [150, 75, 100, 100], "wordprocessingShape", &line),
            drawing(42, [250, 150, 100, 50], "wordprocessingShape", &shape(None, "rect", [0, 0, 100, 50], None, "")),
        ]
        .concat();
        let (odt, back, _) = whole(&docx(&body));
        let bend: f64 = back.split_once("prst=\"bentConnector3\"").unwrap().1.split_once("fmla=\"val ").unwrap_or_else(|| panic!("{odt}\n{back}")).1.split('"').next().unwrap().parse().unwrap();
        assert!((bend - 25_000.).abs() < 30., "{glued:?} {bend}\n{odt}");
    }
    // As LibreOffice says it: down, across and down.
    let odt = r#"<office:document xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:mimetype="application/vnd.oasis.opendocument.text"><office:body><office:text><text:p><draw:connector text:anchor-type="paragraph" svg:x1="2cm" svg:y1="2cm" svg:x2="6cm" svg:y2="6cm" svg:d="M2000 2000v1000h4000v3000" svg:viewBox="0 0 4001 4001"><text:p/></draw:connector></text:p></office:text></office:body></office:document>"#;
    let back = part(&text::to_docx(odt.as_bytes()).unwrap().bytes, "word/document.xml");
    assert!(back.contains("rot=\"") && back.contains("fmla=\"val 25000\""), "{back}");
}
