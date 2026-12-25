//! A SmartArt in each kind of document: it is seen, and it is kept as shapes in OpenDocument.
use ooxml::Package;
use render::Fonts;

const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:dgm=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\" xmlns:dsp=\"http://schemas.microsoft.com/office/drawing/2008/diagram\"";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn rels(v: &[(&str, &str, &str)]) -> String {
    v.iter().fold(String::from("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">"), |o, (i, k, t)| o + &format!("<Relationship Id=\"{i}\" Type=\"{R}/{k}\" Target=\"{t}\"/>")) + "</Relationships>"
}
/// Data of two steps and, if `drawn`, the drawing that Office leaves beside them.
fn parts(drawn: bool) -> (String, String) {
    let point = |i: u8, t: &str| format!("<dgm:pt modelId=\"{i}\"><dgm:t><a:p><a:r><a:t>{t}</a:t></a:r></a:p></dgm:t></dgm:pt>");
    let ext = if drawn { "<dgm:extLst><a:ext uri=\"x\"><dsp:dataModelExt relId=\"dw\"/></a:ext></dgm:extLst>" } else { "" };
    let data = format!("<dgm:dataModel {NS}><dgm:ptLst><dgm:pt modelId=\"0\" type=\"doc\"><dgm:prSet loCatId=\"process\"/></dgm:pt>{}{}</dgm:ptLst><dgm:cxnLst><dgm:cxn modelId=\"8\" srcId=\"0\" destId=\"1\" srcOrd=\"0\"/><dgm:cxn modelId=\"9\" srcId=\"0\" destId=\"2\" srcOrd=\"1\"/></dgm:cxnLst>{ext}</dgm:dataModel>", point(1, "Plan"), point(2, "Build"));
    let shape = |x: u32, t: &str| format!("<dsp:sp modelId=\"{x}\"><dsp:nvSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x=\"{x}\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"1270000\"/></a:xfrm><a:prstGeom prst=\"ellipse\"/><a:solidFill><a:srgbClr val=\"C00000\"/></a:solidFill></dsp:spPr><dsp:txBody><a:bodyPr anchor=\"ctr\"/><a:p><a:pPr algn=\"ctr\"/><a:r><a:rPr sz=\"1400\"/><a:t>{t}</a:t></a:r></a:p></dsp:txBody></dsp:sp>");
    (data, format!("<dsp:drawing {NS}><dsp:spTree><dsp:nvGrpSpPr/><dsp:grpSpPr/>{}{}</dsp:spTree></dsp:drawing>", shape(0, "Plan"), shape(1_270_000, "Build")))
}
const FRAME: &str = "<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/diagram\"><dgm:relIds r:dm=\"dm\" r:lo=\"lo\" r:qs=\"qs\" r:cs=\"cs\"/></a:graphicData></a:graphic>";
fn package(main: &str, list: &[(&str, String)], drawn: bool) -> Vec<u8> {
    let (data, drawing) = parts(drawn);
    let mut v = vec![("_rels/.rels", rels(&[("a", "officeDocument", main)])), ("d/data.xml", data)];
    if drawn {
        v.push(("d/drawing.xml", drawing));
    }
    v.extend(list.iter().cloned());
    let v: Vec<(&str, &str)> = v.iter().map(|(n, x)| (*n, x.as_str())).collect();
    Package::new(&v).write().unwrap()
}
const ART: [(&str, &str, &str); 2] = [("dm", "diagramData", "/d/data.xml"), ("dw", "diagramDrawing", "/d/drawing.xml")];
fn content(odf: Vec<u8>) -> String {
    String::from_utf8(Package::from_bytes(odf).unwrap().part("content.xml").unwrap()).unwrap()
}
fn check(x: &str, drawn: bool) {
    // LibreOffice does not open a file with the same attribute twice.
    for tag in x.split('<').map(|t| t.split('>').next().unwrap_or("")) {
        let mut names: Vec<&str> = tag.split("=\"").filter_map(|t| t.rsplit([' ', '"']).next()).filter(|n| n.contains(':')).collect();
        let all = names.len();
        names.sort();
        names.dedup();
        assert_eq!(all, names.len(), "{tag}");
    }
    assert!(x.contains("Plan") && x.contains("Build"), "{x}");
    assert_eq!(x.to_lowercase().contains("#c00000"), drawn, "{x}");
}

#[test]
fn in_a_presentation() {
    for drawn in [true, false] {
        let slide = format!("<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" {NS}><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/><p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"4\" name=\"Art\"/></p:nvGraphicFramePr><p:xfrm><a:off x=\"1270000\" y=\"1270000\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></p:xfrm>{FRAME}</p:graphicFrame></p:spTree></p:cSld></p:sld>");
        let b = package(
            "ppt/presentation.xml",
            &[
                ("ppt/presentation.xml", format!("<p:presentation xmlns:p=\"p\" xmlns:r=\"{R}\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"s\"/></p:sldIdLst><p:sldSz cx=\"6350000\" cy=\"3810000\"/></p:presentation>")),
                ("ppt/_rels/presentation.xml.rels", rels(&[("s", "slide", "slides/s1.xml")])),
                ("ppt/slides/s1.xml", slide),
                ("ppt/slides/_rels/s1.xml.rels", rels(&ART)),
            ],
            drawn,
        );
        let dir = testdir::TempDir::new("smartart");
        let file = dir.join("a.pptx");
        std::fs::write(&file, &b).unwrap();
        let p = presentation::open(&file, &mut Fonts::default(), &mut |_| {}).unwrap();
        let t = p.pages[0].text();
        assert!(t.contains("Plan") && t.contains("Build"), "{t}");
        assert!(p.warnings.is_empty(), "{:?}", p.warnings);
        check(&content(odf::slides::from_pptx(&b).unwrap().bytes), drawn);
    }
}

#[test]
fn in_a_text() {
    for drawn in [true, false] {
        let body = format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" {NS}><w:body><w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"2540000\" cy=\"1270000\"/><wp:docPr id=\"1\" name=\"Art\"/>{FRAME}</wp:inline></w:drawing></w:r></w:p></w:body></w:document>");
        let b = package("word/document.xml", &[("word/document.xml", body), ("word/_rels/document.xml.rels", rels(&ART))], drawn);
        let mut q = Package::from_bytes(b.clone()).unwrap();
        let n = q.xml("word/document.xml").unwrap();
        let d = document::Document::read(&mut q, "word/document.xml", &n, &mut Default::default()).unwrap();
        let x = format!("{:?}", d.sections[0].blocks);
        assert!(x.contains("Group(") && x.contains("Plan") && x.contains("Build") && !x.contains("Stub"), "{x}");
        check(&content(odf::text::from_docx(&b).unwrap().bytes), drawn);
    }
}

#[test]
fn in_a_sheet_and_so_a_group() {
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let shape = |x: u32, t: &str| format!("<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"3\" name=\"s\"/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x=\"{x}\" y=\"100\"/><a:ext cx=\"100\" cy=\"100\"/></a:xfrm><a:prstGeom prst=\"ellipse\"/><a:solidFill><a:srgbClr val=\"C00000\"/></a:solidFill></xdr:spPr><xdr:txBody><a:bodyPr/><a:p><a:r><a:t>{t}</a:t></a:r></a:p></xdr:txBody></xdr:sp>");
    let group = format!("<xdr:grpSp><xdr:nvGrpSpPr/><xdr:grpSpPr><a:xfrm><a:off x=\"5\" y=\"5\"/><a:ext cx=\"9\" cy=\"9\"/><a:chOff x=\"100\" y=\"100\"/><a:chExt cx=\"200\" cy=\"100\"/></a:xfrm></xdr:grpSpPr>{}{}</xdr:grpSp>", shape(100, "Plan"), shape(200, "Build"));
    let art = format!("<xdr:graphicFrame><xdr:nvGraphicFramePr/><xdr:xfrm/>{FRAME}</xdr:graphicFrame>");
    for (inside, drawn) in [(&group, true), (&art, true), (&art, false)] {
        let drawing = format!("<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" {NS}><xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"2540000\" cy=\"1270000\"/>{inside}<xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>");
        let b = package(
            "xl/workbook.xml",
            &[
                ("xl/workbook.xml", format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets><sheet name=\"H\" sheetId=\"1\" r:id=\"h\"/></sheets></workbook>")),
                ("xl/_rels/workbook.xml.rels", rels(&[("h", "worksheet", "worksheets/sheet1.xml")])),
                ("xl/worksheets/sheet1.xml", format!("<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\"><sheetData/><drawing r:id=\"d\"/></worksheet>")),
                ("xl/worksheets/_rels/sheet1.xml.rels", rels(&[("d", "drawing", "../drawings/drawing1.xml")])),
                ("xl/drawings/drawing1.xml", drawing),
                ("xl/drawings/_rels/drawing1.xml.rels", rels(&ART)),
            ],
            drawn,
        );
        let l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let spreadsheet::Content::Group(v) = &l.sheets[0].objects[0].content else { panic!("{:?}", l.sheets[0].objects) };
        if drawn {
            let near = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
            assert!(v.len() == 2 && near(v[0].0, [0., 0., 0.5, 1.]) && near(v[1].0, [0.5, 0., 0.5, 1.]), "{v:?}");
        }
        // Its words are found, although they are not changed.
        let p = search::Pattern::new("build", Default::default()).unwrap();
        assert_eq!(l.find_in_shapes(0, &p, None, 9).len(), 1);
        assert_eq!(spreadsheet::shape_words::with_words(&l.sheets[0], 0).count(), if std::ptr::eq(inside, &art) { 0 } else { 2 });
        check(&content(odf::sheets::from_xlsx(&b).unwrap().bytes), drawn);
    }
}

/// The text of a shape in a sheet goes to OpenDocument with all its look, and comes back the same.
#[test]
fn the_letters_of_a_shape_in_a_sheet() {
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let color = |c: &str| format!("<a:solidFill><a:srgbClr val=\"{c}\"/></a:solidFill>");
    let plain = format!("{}<a:latin typeface=\"Lato\"/>", color("000000"));
    let line = |props: &str, runs: &str| format!("<a:p><a:pPr{props}</a:pPr>{runs}</a:p>");
    let bullet = " marL=\"228600\" indent=\"-114300\" algn=\"l\"><a:lnSpc><a:spcPct val=\"150000\"/></a:lnSpc><a:buClr><a:srgbClr val=\"C00000\"/></a:buClr><a:buFont typeface=\"Arial\"/><a:buChar char=\"•\"/>";
    let texts = [
        line(" marL=\"127000\" marR=\"254000\" indent=\"63500\" algn=\"just\"><a:lnSpc><a:spcPts val=\"2000\"/></a:lnSpc><a:spcBef><a:spcPts val=\"600\"/></a:spcBef><a:spcAft><a:spcPts val=\"300\"/></a:spcAft>",
            &format!("<a:r><a:rPr sz=\"1800\" b=\"1\" u=\"wavy\" cap=\"small\">{}<a:highlight><a:srgbClr val=\"FFFF00\"/></a:highlight><a:uFill>{}</a:uFill><a:latin typeface=\"Lato\"/></a:rPr><a:t>One </a:t></a:r><a:r><a:rPr sz=\"900\" i=\"1\" strike=\"dblStrike\" spc=\"200\" baseline=\"30000\">{plain}</a:rPr><a:t>two</a:t></a:r><a:br><a:rPr sz=\"4000\">{plain}</a:rPr></a:br><a:r><a:rPr sz=\"900\" u=\"words\" strike=\"sngStrike\" cap=\"all\">{plain}</a:rPr><a:t>three</a:t></a:r>", color("00B050"), color("0070C0"))),
        format!("<a:p><a:pPr algn=\"r\"></a:pPr><a:endParaRPr sz=\"3000\">{plain}</a:endParaRPr></a:p>"),
        line(bullet, &format!("<a:r><a:rPr sz=\"1100\">{plain}</a:rPr><a:t>first</a:t></a:r><a:endParaRPr sz=\"2400\" b=\"1\">{plain}</a:endParaRPr>")),
        line(bullet, &format!("<a:r><a:rPr sz=\"1100\">{plain}</a:rPr><a:t>second</a:t></a:r>")),
        line(" marL=\"228600\" indent=\"-228600\" algn=\"ctr\"><a:buAutoNum type=\"alphaLcParenR\" startAt=\"3\"/>", &format!("<a:r><a:rPr sz=\"1100\">{plain}</a:rPr><a:t>third</a:t></a:r>")),
    ]
    .concat();
    let shape = |frame: &str, body: &str| format!("<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"2540000\" cy=\"1270000\"/><xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"3\" name=\"s\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm{frame}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></a:xfrm><a:prstGeom prst=\"rect\"/></xdr:spPr><xdr:txBody>{body}<a:lstStyle/>{texts}</xdr:txBody></xdr:sp><xdr:clientData/></xdr:oneCellAnchor>");
    let sides = "lIns=\"0\" tIns=\"127000\" rIns=\"254000\" bIns=\"12700\"";
    let bodies = [
        ("", format!("<a:bodyPr vertOverflow=\"clip\" horzOverflow=\"clip\" vert=\"vert270\" wrap=\"none\" {sides} anchor=\"b\"/>")),
        (" rot=\"1800000\"", format!("<a:bodyPr wrap=\"square\" {sides} anchor=\"ctr\" upright=\"1\"/>")),
        ("", format!("<a:bodyPr rot=\"2700000\" vert=\"vert\" wrap=\"square\" {sides} anchor=\"t\"><a:spAutoFit/></a:bodyPr>")),
    ];
    let drawing = format!("<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" {NS}>{}</xdr:wsDr>", bodies.iter().map(|(f, b)| shape(f, b)).collect::<String>());
    let b = package(
        "xl/workbook.xml",
        &[
            ("xl/workbook.xml", format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets><sheet name=\"H\" sheetId=\"1\" r:id=\"h\"/></sheets></workbook>")),
            ("xl/_rels/workbook.xml.rels", rels(&[("h", "worksheet", "worksheets/sheet1.xml")])),
            ("xl/worksheets/sheet1.xml", format!("<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\"><sheetData/><drawing r:id=\"d\"/></worksheet>")),
            ("xl/worksheets/_rels/sheet1.xml.rels", rels(&[("d", "drawing", "../drawings/drawing1.xml")])),
            ("xl/drawings/drawing1.xml", drawing),
        ],
        false,
    );
    let texts_of = |b: Vec<u8>| -> Vec<ooxml::xml::Node> {
        let l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        l.sheets[0].objects.iter().map(|o| if let spreadsheet::Content::Shape(s) = &o.content { s.written.as_ref().unwrap().body.clone() } else { panic!("{o:?}") }).collect()
    };
    fn same(a: &ooxml::xml::Node, b: &ooxml::xml::Node, at: &str) {
        let at = format!("{at}/{}", a.name);
        let attrs = |n: &ooxml::xml::Node| {
            // Lengths are written in centimetres, rounded.
            let near = |k: &str, v: &str| v.parse::<f64>().ok().filter(|_| k.ends_with("Ins") || k.starts_with("mar") || k == "indent").map_or(v.to_string(), |v| (v / 500.).round().to_string());
            let mut v: Vec<(String, String)> = n.attributes().into_iter().map(|x| (x.0.to_string(), near(x.0.as_ref(), x.1.as_ref()))).filter(|x| !x.0.contains("xmlns")).collect();
            v.sort();
            v
        };
        assert_eq!((attrs(a), &a.text), (attrs(b), &b.text), "{at}");
        assert_eq!(a.children.iter().map(|c| c.name.to_string()).collect::<Vec<_>>(), b.children.iter().map(|c| c.name.to_string()).collect::<Vec<_>>(), "{at}");
        a.children.iter().zip(&b.children).for_each(|(a, b)| same(a, b, &at));
    }
    let ods = odf::sheets::from_xlsx(&b).unwrap().bytes;
    let back = odf::sheets::to_xlsx(&ods).unwrap().bytes;
    let (was, is) = (texts_of(b), texts_of(back));
    assert_eq!((was.len(), is.len()), (3, 3));
    was.iter().zip(&is).for_each(|(a, b)| same(a, b, ""));
}

fn deck(frames: usize, more: &[(&str, String)], data: (String, String)) -> Vec<u8> {
    let frame = format!("<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id=\"4\" name=\"Art\"/></p:nvGraphicFramePr><p:xfrm><a:off x=\"1270000\" y=\"1270000\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></p:xfrm>{FRAME}</p:graphicFrame>");
    let slide = format!("<p:sld xmlns:p=\"p\" {NS}><p:cSld><p:spTree><p:nvGrpSpPr/><p:grpSpPr/>{}</p:spTree></p:cSld></p:sld>", frame.repeat(frames));
    let mut v = vec![
        ("_rels/.rels", rels(&[("a", "officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml", format!("<p:presentation xmlns:p=\"p\" xmlns:r=\"{R}\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"s\"/></p:sldIdLst><p:sldSz cx=\"6350000\" cy=\"3810000\"/></p:presentation>")),
        ("ppt/_rels/presentation.xml.rels", rels(&[("s", "slide", "slides/s1.xml")])),
        ("ppt/slides/s1.xml", slide),
        ("ppt/slides/_rels/s1.xml.rels", rels(&ART)),
        ("d/data.xml", data.0),
        ("d/drawing.xml", data.1),
    ];
    v.extend(more.iter().cloned());
    let v: Vec<(&str, &str)> = v.iter().map(|(n, x)| (*n, x.as_str())).collect();
    Package::new(&v).write().unwrap()
}
fn shown(b: &[u8]) -> usize {
    let dir = testdir::TempDir::new("smartart");
    let file = dir.join("a.pptx");
    std::fs::write(&file, b).unwrap();
    presentation::open(&file, &mut Fonts::default(), &mut |_| {}).unwrap().pages[0].text().matches("Plan").count()
}

/// The drawing of a diagram with two frames inside, both of that same diagram.
fn inside_itself() -> Vec<u8> {
    let (data, drawing) = parts(true);
    let frame = format!("<p:graphicFrame xmlns:p=\"p\"><p:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"2540000\" cy=\"1270000\"/></p:xfrm>{FRAME}</p:graphicFrame>");
    let drawing = drawing.replace("</dsp:spTree>", &format!("{frame}{frame}</dsp:spTree>"));
    deck(1, &[("d/_rels/drawing.xml.rels", rels(&ART))], (data, drawing))
}
#[test]
fn a_drawing_inside_itself_is_drawn_once() {
    assert_eq!(shown(&inside_itself()), 1);
}
#[test]
fn a_drawing_inside_itself_is_saved_once() {
    assert_eq!(content(odf::slides::from_pptx(&inside_itself()).unwrap().bytes).matches("Plan").count(), 1);
}

/// Many frames with the same diagram: each costs reading its parts again.
const MANY: usize = 1100;
fn limited(n: usize) {
    assert!((500..=1000).contains(&n), "{n}");
}
#[test]
fn a_presentation_reads_so_many_diagrams() {
    let b = deck(MANY, &[], parts(true));
    limited(shown(&b));
    limited(content(odf::slides::from_pptx(&b).unwrap().bytes).matches("Plan").count());
}
#[test]
fn a_text_reads_so_many_diagrams() {
    let one = format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"2540000\" cy=\"1270000\"/><wp:docPr id=\"1\" name=\"Art\"/>{FRAME}</wp:inline></w:drawing></w:r></w:p>");
    let body = format!("<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" {NS}><w:body>{}</w:body></w:document>", one.repeat(MANY));
    let b = package("word/document.xml", &[("word/document.xml", body), ("word/_rels/document.xml.rels", rels(&ART))], true);
    let mut q = Package::from_bytes(b.clone()).unwrap();
    let n = q.xml("word/document.xml").unwrap();
    let d = document::Document::read(&mut q, "word/document.xml", &n, &mut Default::default()).unwrap();
    limited(format!("{:?}", d.sections[0].blocks).matches("Group(").count());
    limited(content(odf::text::from_docx(&b).unwrap().bytes).matches("Plan").count());
}
#[test]
fn a_workbook_reads_so_many_diagrams() {
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let one = format!("<xdr:oneCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"2540000\" cy=\"1270000\"/><xdr:graphicFrame><xdr:nvGraphicFramePr/><xdr:xfrm/>{FRAME}</xdr:graphicFrame><xdr:clientData/></xdr:oneCellAnchor>");
    let drawing = format!("<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" {NS}>{}</xdr:wsDr>", one.repeat(MANY / 2));
    // Two sheets: what is left is that of the whole file.
    let sheet = format!("<worksheet xmlns=\"{M}\" xmlns:r=\"{R}\"><sheetData/><drawing r:id=\"d\"/></worksheet>");
    let b = package(
        "xl/workbook.xml",
        &[
            ("xl/workbook.xml", format!("<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets><sheet name=\"H\" sheetId=\"1\" r:id=\"h\"/><sheet name=\"I\" sheetId=\"2\" r:id=\"i\"/></sheets></workbook>")),
            ("xl/_rels/workbook.xml.rels", rels(&[("h", "worksheet", "worksheets/sheet1.xml"), ("i", "worksheet", "worksheets/sheet2.xml")])),
            ("xl/worksheets/sheet1.xml", sheet.clone()),
            ("xl/worksheets/sheet2.xml", sheet),
            ("xl/worksheets/_rels/sheet1.xml.rels", rels(&[("d", "drawing", "../drawings/drawing1.xml")])),
            ("xl/worksheets/_rels/sheet2.xml.rels", rels(&[("d", "drawing", "../drawings/drawing1.xml")])),
            ("xl/drawings/drawing1.xml", drawing),
            ("xl/drawings/_rels/drawing1.xml.rels", rels(&ART)),
        ],
        true,
    );
    let l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    limited(l.sheets.iter().flat_map(|h| &h.objects).filter(|o| matches!(o.content, spreadsheet::Content::Group(_))).count());
    limited(content(odf::sheets::from_xlsx(&b).unwrap().bytes).matches("Plan").count());
}
