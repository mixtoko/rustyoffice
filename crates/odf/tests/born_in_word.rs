//! What Word writes and RustyWriter does not, on its way to an ODT and back: it gets there, or it is said
//! that it does not.
use odf::text::{from_docx, to_docx};

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup" xmlns:wpc="http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml" xmlns:wp15="http://schemas.microsoft.com/office/word/2012/wordprocessingDrawing" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PIXEL: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\rIDATx\x9cc\xf8\xcf\xc0\xf0\x1f\0\x05\0\x01\xff\x89\x99=\x1d\0\0\0\0IEND\xaeB`\x82";

/// An A4 with margins of 85 points: its text is 425.2 wide.
fn docx(body: &str) -> Vec<u8> {
    let rels = |v: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{v}</Relationships>");
    let page = r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1701" w:bottom="1417" w:left="1701" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr>"#;
    let mut q = ooxml::Package::new(&[
        ("_rels/.rels", &rels(&format!("<Relationship Id=\"a\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/>"))),
        ("word/_rels/document.xml.rels", &rels(&format!("<Relationship Id=\"im\" Type=\"{REL}/image\" Target=\"media/i.png\"/><Relationship Id=\"ax\" Type=\"{REL}/control\" Target=\"activeX/a.xml\"/>"))),
        ("word/document.xml", &format!("<w:document {NS}><w:body>{body}{page}</w:body></w:document>")),
    ]);
    q.set("word/media/i.png", PIXEL.to_vec());
    q.write().unwrap()
}
fn p(t: &str) -> String {
    format!("<w:p><w:r><w:t>antes</w:t></w:r>{t}</w:p>")
}
fn part(file: &[u8], name: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(file.to_vec()).unwrap().part(name).unwrap()).unwrap()
}
fn all_in(x: &str, wanted: &[&str]) {
    for w in wanted {
        assert!(x.contains(w), "{w} in {x}");
    }
}
/// The value of an attribute of ODF, in centimetres.
fn length(x: &str, k: &str) -> f64 {
    let v = x.split(&format!(" {k}=\"")).nth(1).unwrap_or_else(|| panic!("{k} in {x}")).split('"').next().unwrap();
    let (n, unit) = v.split_at(v.len() - 2);
    n.parse::<f64>().unwrap() * match unit { "cm" => 1., "in" => 2.54, "mm" => 0.1, "pt" => 2.54 / 72., _ => panic!("{v}") }
}

fn canvas(whole: &str, more: &str) -> String {
    let shape = |x: u32, t: &str| format!(r#"<wps:wsp><wps:cNvPr id="{x}" name="S{x}"/><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="{x}00000" y="100000"/><a:ext cx="900000" cy="500000"/></a:xfrm><a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="11AA33"/></a:solidFill></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>{t}</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp>"#);
    let group = format!(r#"<wpg:wgp><wpg:cNvPr id="9" name="G"/><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="1500000" y="0"/><a:ext cx="900000" cy="500000"/><a:chOff x="300000" y="100000"/><a:chExt cx="900000" cy="500000"/></a:xfrm></wpg:grpSpPr>{}</wpg:wgp>"#, shape(3, "agrupada"));
    let picture = r#"<pic:pic><pic:nvPicPr><pic:cNvPr id="7" name="P"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="im"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="300000" cy="300000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>"#;
    format!(
        r##"<w:r><mc:AlternateContent><mc:Choice Requires="wpc"><w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="3000000" cy="1200000"/><wp:docPr id="1" name="Canvas"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas"><wpc:wpc>{whole}{}{picture}{group}{more}</wpc:wpc></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice><mc:Fallback><w:pict><v:group style="width:236pt;height:94pt" coordsize="30000,12000"><v:rect style="position:absolute;width:30000;height:12000" filled="f" stroked="f"/></v:group></w:pict></mc:Fallback></mc:AlternateContent></w:r>"##,
        shape(2, "suelta")
    )
}

#[test]
fn a_drawing_canvas_has_all_that_was_in_it() {
    let c = from_docx(&docx(&p(&canvas("<wpc:bg/><wpc:whole/>", "")))).unwrap();
    assert!(c.warnings.is_empty(), "{:?}", c.warnings);
    let x = part(&c.bytes, "content.xml");
    all_in(&x, &["suelta", "agrupada", "<draw:g", "draw:image"]);
    assert_eq!((x.matches("<draw:custom-shape").count(), x.matches("<draw:g").count()), (2, 2), "{x}");
    let back = part(&to_docx(&c.bytes).unwrap().bytes, "word/document.xml");
    all_in(&back, &["suelta", "agrupada", "<pic:pic", "ellipse"]);
    // One that is painted is a rectangle more.
    let seen = "<wpc:bg><a:solidFill><a:srgbClr val=\"FFEECC\"/></a:solidFill></wpc:bg><wpc:whole><a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"0000FF\"/></a:solidFill></a:ln></wpc:whole>";
    let x = part(&from_docx(&docx(&p(&canvas(seen, "")))).unwrap().bytes, "content.xml");
    assert_eq!(x.matches("<draw:custom-shape").count(), 3, "{x}");
    all_in(&x.to_lowercase(), &["#ffeecc", "#0000ff"]);
    // Ink has no place in a group, and it is said.
    let ink = "<w14:contentPart r:id=\"none\"/>";
    assert!(!from_docx(&docx(&p(&canvas("<wpc:bg/><wpc:whole/>", ink)))).unwrap().warnings.is_empty());
}

#[test]
fn a_horizontal_line_is_as_long_as_it_was() {
    let line = |a: &str| docx(&format!("<w:p><w:r><w:pict><v:rect id=\"l\" {a} o:hr=\"t\"/></w:pict></w:r></w:p>"));
    let whole = 425.2 * 2.54 / 72.;
    for (a, width) in [
        ("style=\"width:0;height:1.5pt\" o:hralign=\"center\" o:hrstd=\"t\" fillcolor=\"#a0a0a0\" stroked=\"f\"", whole),
        ("style=\"width:0;height:1.5pt\" o:hrstd=\"t\"", whole),
        ("style=\"width:212.6pt;height:1.5pt\" o:hrpct=\"500\" fillcolor=\"#a0a0a0\" stroked=\"f\"", whole / 2.),
        ("style=\"width:100pt;height:1.5pt\" o:hrpct=\"0\" fillcolor=\"#a0a0a0\" stroked=\"f\"", 100. * 2.54 / 72.),
        // Nothing that can be believed.
        ("style=\"width:-5pt;height:1.5pt\" o:hrpct=\"NaN\" fillcolor=\"#a0a0a0\" stroked=\"f\"", whole),
    ] {
        let x = part(&from_docx(&line(a)).unwrap().bytes, "content.xml");
        assert!((length(&x, "svg:width") - width).abs() < 0.05, "{a}: {width} in {x}");
        assert!(x.to_lowercase().contains("#a0a0a0"), "{x}");
    }
}

/// The ones that say something of `k` in the warnings.
fn said(body: &str, k: &str) -> usize {
    from_docx(&docx(body)).unwrap().warnings.iter().filter(|w| w.contains(k)).count()
}
#[test]
fn what_an_odt_has_not_is_said() {
    let held = |pr: &str, inside: &str| format!("<w:sdt><w:sdtPr>{pr}</w:sdtPr><w:sdtContent>{inside}</w:sdtContent></w:sdt>");
    let cell = "<w:tc><w:tcPr><w:tcW w:w=\"4000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc>";
    let table = |inside: &str| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"4000\"/></w:tblGrid>{inside}</w:tbl>{}", p(""));
    let run = "<w:r><w:t>foto</w:t></w:r>";
    let picture = |more: &str| format!("<w:r><w:drawing><wp:inline><wp:extent cx=\"900000\" cy=\"900000\"/><wp:docPr id=\"3\" name=\"I\">{more}</wp:docPr><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"i\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"im\"/></pic:blipFill><pic:spPr/></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>");
    // Of a picture, of a row and of a cell.
    assert_eq!(said(&p(&held("<w:picture/>", run)), "imagen"), 1);
    assert_eq!(said(&table(&held("", &format!("<w:tr>{cell}</w:tr>"))), "filas"), 1);
    assert_eq!(said(&table(&format!("<w:tr>{}</w:tr>", held("<w:text/>", cell))), "celdas"), 1);
    // One of text gets there, and a table in one too.
    assert_eq!(said(&p(&held("<w:text/>", run)), "controles"), 0);
    assert_eq!(said(&table(&format!("<w:tr>{cell}</w:tr>")), "controles"), 0);
    let active = "<w:r><w:object><v:shape style=\"width:80pt;height:20pt\"><v:imagedata r:id=\"im\"/></v:shape><w:control r:id=\"ax\" w:name=\"Boton\" w:shapeid=\"s\"/></w:object></w:r>";
    assert_eq!(said(&p(active), "ActiveX"), 1);
    let video = "<a:extLst><a:ext uri=\"{C809E66F-F1BF-436E-b5F7-EEA9579F0CBA}\"><wp15:webVideoPr embeddedHtml=\"x\" h=\"100\" w=\"100\"/></a:ext></a:extLst>";
    assert_eq!((said(&p(&picture(video)), "vídeo"), said(&p(&picture("")), "vídeo")), (1, 0));
    assert_eq!(said("<w:p><w:subDoc r:id=\"none\"/></w:p>", "maestro"), 1);
}

#[test]
fn a_check_box_keeps_its_own_signs() {
    let b = |on: u8, signs: &str, t: &str| docx(&p(&format!("<w:sdt><w:sdtPr><w:alias w:val=\"C\"/><w14:checkbox><w14:checked w14:val=\"{on}\"/>{signs}</w14:checkbox></w:sdtPr><w:sdtContent><w:r><w:t>{t}</w:t></w:r></w:sdtContent></w:sdt>")));
    let own = "<w14:checkedState w14:val=\"00FE\" w14:font=\"Wingdings\"/><w14:uncheckedState w14:val=\"00A8\" w14:font=\"Wingdings\"/>";
    for on in [0, 1] {
        let odt = from_docx(&b(on, own, "x")).unwrap().bytes;
        let back = part(&to_docx(&odt).unwrap().bytes, "word/document.xml").replace(" xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"", "");
        assert!(back.contains(&format!("<w14:checkbox><w14:checked w14:val=\"{on}\"/>{own}</w14:checkbox>")), "{back}");
        assert_eq!(back.matches("<w14:checkbox").count(), 1);
        // What it was when it was kept is not what it is now.
        let mut q = ooxml::Package::from_bytes(odt.clone()).unwrap();
        let (was, is) = if on == 1 { ("true", "false") } else { ("false", "true") };
        q.set("content.xml", part(&odt, "content.xml").replace(&format!("loext:checked=\"{was}\""), &format!("loext:checked=\"{is}\"")).into_bytes());
        let back = part(&to_docx(&q.write().unwrap()).unwrap().bytes, "word/document.xml");
        assert!(back.contains(&format!("<w14:checked w14:val=\"{}\"/>{own}", 1 - on)), "{back}");
    }
    let usual = "<w14:checkedState w14:val=\"2612\" w14:font=\"MS Gothic\"/><w14:uncheckedState w14:val=\"2610\" w14:font=\"MS Gothic\"/>";
    assert!(!part(&from_docx(&b(1, usual, "x")).unwrap().bytes, "content.xml").contains("ro:word"));
}

const THEME: &str = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:themeElements><a:clrScheme name="C"><a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:accent1><a:srgbClr val="4472C4"/></a:accent1></a:clrScheme></a:themeElements></a:theme>"#;
/// A shape of Word, with its style and the letters `t`.
fn shape(kind: &str, letters: &str, body: &str, t: &str) -> String {
    format!(r#"<w:r><w:drawing><wp:inline><wp:extent cx="1800000" cy="900000"/><wp:docPr id="1" name="S"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr{kind}/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1800000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="1F3864"/></a:solidFill></wps:spPr>{letters}<wps:txbx><w:txbxContent>{t}</w:txbxContent></wps:txbx><wps:bodyPr>{body}</wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#)
}
fn with_theme(b: Vec<u8>) -> Vec<u8> {
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let r = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap()).unwrap();
    q.set("word/_rels/document.xml.rels", r.replace("</Relationships>", &format!("<Relationship Id=\"th\" Type=\"{REL}/theme\" Target=\"theme/theme1.xml\"/></Relationships>")).into_bytes());
    q.set("word/theme/theme1.xml", THEME.as_bytes().to_vec());
    q.write().unwrap()
}
/// The shapes that Word draws have white letters because their style says so, and nothing else.
#[test]
fn the_letters_of_a_shape_have_the_colour_of_its_style() {
    let style = |c: &str| format!("<wps:style><a:lnRef idx=\"0\"/><a:fillRef idx=\"0\"/><a:effectRef idx=\"0\"/><a:fontRef idx=\"minor\">{c}</a:fontRef></wps:style>");
    let white = style("<a:schemeClr val=\"lt1\"/>");
    let t = "<w:p><w:r><w:t>blanca</w:t></w:r><w:r><w:rPr><w:color w:val=\"C00000\"/></w:rPr><w:t>roja</w:t></w:r></w:p>";
    let table = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"900\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    for text in [t.to_string(), format!("{table}{t}")] {
        let odt = from_docx(&with_theme(docx(&p(&shape("", &white, "", &text))))).unwrap().bytes;
        let back = part(&to_docx(&odt).unwrap().bytes, "word/document.xml");
        let before = |x: &str| back.split(x).next().unwrap().rsplit("<w:r>").next().unwrap().to_string();
        assert!(before("blanca").contains("w:val=\"FFFFFF\""), "{back}");
        assert!(before("roja").contains("w:val=\"C00000\"") && !before("roja").contains("FFFFFF"), "{back}");
        assert!(!before("antes").contains("w:color"), "{back}");
    }
    // Black is what they are, and it is not said.
    for c in ["<a:schemeClr val=\"dk1\"/>", ""] {
        let x = part(&from_docx(&with_theme(docx(&p(&shape("", &style(c), "", "<w:p><w:r><w:t>negra</w:t></w:r></w:p>"))))).unwrap().bytes, "content.xml");
        assert!(x.contains("negra") && !x.contains("fo:color=\"#000000\"") && !x.contains("fo:color=\"#ffffff\""), "{x}");
    }
}
/// Letters bent by Word that say no colour have the one of the style of the shape, or are black.
#[test]
fn a_word_art_without_a_colour_has_the_one_of_its_style() {
    let bent = "<a:prstTxWarp prst=\"textWave1\"><a:avLst/></a:prstTxWarp>";
    let of = |style: &str, rpr: &str| part(&from_docx(&with_theme(docx(&p(&shape("", style, bent, &format!("<w:p><w:r>{rpr}<w:t>onda</w:t></w:r></w:p>")))))).unwrap().bytes, "content.xml").to_lowercase();
    let style = |c: &str| format!("<wps:style><a:lnRef idx=\"0\"/><a:fillRef idx=\"1\"><a:schemeClr val=\"accent1\"/></a:fillRef><a:effectRef idx=\"0\"/><a:fontRef idx=\"minor\">{c}</a:fontRef></wps:style>");
    for rpr in ["", "<w:rPr><w:color w:val=\"auto\"/></w:rPr>", "<w:rPr><w:sz w:val=\"40\"/></w:rPr>"] {
        all_in(&of("", rpr), &["onda", "draw:fill=\"solid\"", "draw:fill-color=\"#000000\""]);
        all_in(&of(&style("<a:schemeClr val=\"lt1\"/>"), rpr), &["draw:fill=\"solid\"", "draw:fill-color=\"#ffffff\""]);
    }
    all_in(&of(&style("<a:schemeClr val=\"lt1\"/>"), "<w:rPr><w:color w:val=\"C00000\"/></w:rPr>"), &["draw:fill-color=\"#c00000\""]);
}
/// Lines aligned at a sign, and what goes between the parts of a parenthesis.
#[test]
fn an_equation_says_the_same_in_an_odt() {
    let r = |t: &str| format!("<m:r><m:t>{t}</m:t></m:r>");
    let line = |x: &str| format!("<m:e>{}</m:e>", r(x));
    let m = format!("<m:oMath xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\"><m:eqArr>{}{}</m:eqArr><m:d><m:dPr><m:sepChr m:val=\";\"/></m:dPr>{}{}</m:d></m:oMath>", line("x&amp;=1"), line("y&amp;=2"), line("a"), line("b"));
    let odt = from_docx(&docx(&p(&m))).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(odt.clone()).unwrap();
    let x = String::from_utf8(q.part("Object 1/content.xml").unwrap()).unwrap();
    assert!(!x.contains("&amp;") && !x.contains("mline") && x.contains("a ; b"), "{x}");
    let back = part(&to_docx(&odt).unwrap().bytes, "word/document.xml");
    all_in(&back, &["x&amp;=1", "y&amp;=2", ";"]);
}
/// A control that begins its paragraph and has nothing before a space: the ODT was not saved.
#[test]
fn a_space_after_the_first_control_is_not_lost() {
    for inside in ["", "<w:r><w:t xml:space=\"preserve\"> con</w:t></w:r>", "<w:r><w:rPr/></w:r>"] {
        for pr in ["", "<w:text/>", "<w:alias w:val=\"N\"/>"] {
            let b = docx(&format!("<w:p><w:sdt><w:sdtPr>{pr}</w:sdtPr><w:sdtContent>{inside}</w:sdtContent></w:sdt><w:r><w:t xml:space=\"preserve\"> tras</w:t></w:r></w:p>"));
            let odt = from_docx(&b).unwrap_or_else(|e| panic!("{e}: {pr} {inside}")).bytes;
            assert!(odf::text::same_text(&b, &to_docx(&odt).unwrap().bytes));
        }
    }
}
/// The signs of Word are of fonts that others have to know that are of signs, whatever the file says.
#[test]
fn the_fonts_of_signs_are_said_to_be_so() {
    let x = part(&from_docx(&docx(&p("<w:r><w:sym w:font=\"Wingdings\" w:char=\"F04A\"/></w:r><w:r><w:sym w:font=\"Symbol\" w:char=\"F06D\"/></w:r>"))).unwrap().bytes, "content.xml");
    for f in ["Wingdings", "Symbol"] {
        let face = x.split("<style:font-face ").find(|t| t.contains(&format!("style:name=\"{f}\""))).unwrap().split('>').next().unwrap();
        assert!(face.contains("style:font-charset=\"x-symbol\""), "{face}");
    }
}
