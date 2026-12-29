//! What is written in RTF comes back when it is read.
use std::fmt::Write;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn png() -> Vec<u8> {
    let mut b = std::io::Cursor::new(vec![]);
    image::RgbImage::from_pixel(8, 4, image::Rgb([200, 40, 40])).write_to(&mut b, image::ImageFormat::Png).unwrap();
    b.into_inner()
}

/// A document with these parts: name, what goes inside its root element.
fn docx(body: &str, parts: &[(&str, &str)]) -> Vec<u8> {
    let mut rels = String::new();
    let mut kinds = String::new();
    let mut q = ooxml::Package::new(&[]);
    for (name, x) in parts {
        let kind = name.trim_end_matches(char::is_numeric);
        let root = match kind {
            "header" => "hdr",
            "footer" => "ftr",
            k => k,
        };
        let _ = write!(rels, "<Relationship Id=\"{name}\" Type=\"{REL}/{kind}\" Target=\"{name}.xml\"/>");
        let _ = write!(kinds, "<Override PartName=\"/word/{name}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.{kind}+xml\"/>");
        q.set(&format!("word/{name}.xml"), format!("<w:{root} {NS}>{x}</w:{root}>").into_bytes());
    }
    let _ = write!(rels, "<Relationship Id=\"pic\" Type=\"{REL}/image\" Target=\"media/a.png\"/>");
    let head = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">";
    for (name, _) in parts {
        q.set(&format!("word/_rels/{name}.xml.rels"), format!("{head}<Relationship Id=\"pic\" Type=\"{REL}/image\" Target=\"media/a.png\"/></Relationships>").into_bytes());
    }
    q.set("word/media/a.png", png());
    q.set("word/document.xml", format!("<w:document {NS}><w:body>{body}</w:body></w:document>").into_bytes());
    q.set("word/_rels/document.xml.rels", format!("{head}{rels}</Relationships>").into_bytes());
    q.set("_rels/.rels", format!("{head}<Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"word/document.xml\"/></Relationships>").into_bytes());
    q.set("[Content_Types].xml", format!("<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>{kinds}</Types>").into_bytes());
    q.write().unwrap()
}
struct Back {
    rtf: String,
    said: Vec<String>,
    q: ooxml::Package,
}
impl Back {
    fn part(&mut self, n: &str) -> String {
        String::from_utf8(self.q.part(&format!("word/{n}.xml")).unwrap_or_default()).unwrap()
    }
    #[track_caller]
    fn has(&mut self, part: &str, all: &[&str]) {
        let x = self.part(part);
        for t in all {
            assert!(x.contains(t), "{t}\nin {part}: {x}\n{}", self.rtf);
        }
    }
}
fn back(b: &[u8]) -> Back {
    let c = odf::text::to_rtf(b, &mut |_, _| None).unwrap();
    let rtf = String::from_utf8(c.bytes).unwrap();
    assert_eq!(rtf.matches('{').count() - rtf.matches("\\{").count(), rtf.matches('}').count() - rtf.matches("\\}").count());
    let r = binary::rtf::to_docx(rtf.as_bytes()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert!(odf::text::same_text(b, &r.bytes), "{rtf}");
    document::edit::Editor::new(r.bytes.clone()).unwrap();
    Back { rtf, said: c.warnings, q: ooxml::Package::from_bytes(r.bytes).unwrap() }
}
fn p(t: &str) -> String {
    format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>")
}
fn picture(place: &str, end: &str, cut: &str) -> String {
    format!("<w:r><w:drawing>{place}<wp:extent cx=\"1270000\" cy=\"635000\"/>{end}<wp:docPr id=\"1\" name=\"A\" descr=\"A field\"/><a:graphic><a:graphicData uri=\"x\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"\"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed=\"pic\"/>{cut}<a:stretch/></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rect\"/></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:{}></w:drawing></w:r>", if place.starts_with("<wp:inline") { "inline" } else { "anchor" })
}
const INLINE: &str = "<wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">";
const ANCHOR: &str = "<wp:anchor distT=\"0\" distB=\"0\" distL=\"63500\" distR=\"63500\" behindDoc=\"0\" relativeHeight=\"5\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"margin\"><wp:align>right</wp:align></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>254000</wp:posOffset></wp:positionV>";

#[test]
fn headers_footers_and_their_variants() {
    let body = format!(
        "{}<w:p><w:pPr><w:sectPr><w:headerReference w:type=\"default\" r:id=\"header1\"/><w:headerReference w:type=\"first\" r:id=\"header2\"/><w:headerReference w:type=\"even\" r:id=\"header3\"/><w:footerReference w:type=\"default\" r:id=\"footer1\"/><w:pgNumType w:fmt=\"lowerRoman\" w:start=\"3\"/><w:titlePg/></w:sectPr></w:pPr><w:r><w:t>end of one</w:t></w:r></w:p>{}<w:sectPr><w:headerReference w:type=\"default\" r:id=\"header4\"/><w:type w:val=\"continuous\"/><w:cols w:num=\"2\" w:equalWidth=\"0\" w:sep=\"1\"><w:col w:w=\"3000\" w:space=\"500\"/><w:col w:w=\"5500\"/></w:cols></w:sectPr>",
        p("one"), p("two")
    );
    let picture = format!("<w:p>{}</w:p>", picture(INLINE, "", ""));
    let page = "<w:p><w:r><w:t xml:space=\"preserve\">Page </w:t></w:r><w:fldSimple w:instr=\" PAGE \"><w:r><w:t>1</w:t></w:r></w:fldSimple></w:p>";
    let mut b = back(&docx(&body, &[("header1", &p("Usual")), ("header2", &picture), ("header3", &p("Even")), ("header4", &p("Second")), ("footer1", page), ("settings", "<w:evenAndOddHeaders/>")]));
    assert!(["\\headerr", "\\headerf", "\\headerl", "\\footerr", "\\facingp", "\\titlepg"].iter().all(|w| b.rtf.contains(w)), "{}", b.rtf);
    b.has("document", &["w:type=\"default\"", "w:type=\"first\"", "w:type=\"even\"", "w:fmt=\"lowerRoman\" w:start=\"3\"", "<w:titlePg/>", "w:val=\"continuous\"", "w:equalWidth=\"0\" w:sep=\"1\"><w:col w:w=\"3000\" w:space=\"500\"/><w:col w:w=\"5500\""]);
    b.has("settings", &["<w:evenAndOddHeaders/>"]);
    let all: String = (1..9).map(|n| b.part(&format!("header{n}")) + &b.part(&format!("footer{n}"))).collect();
    assert!(["Usual", "Even", "Second", "<pic:pic>", " PAGE "].iter().all(|t| all.contains(t)), "{all}");
}

#[test]
fn pictures_in_the_text_and_floating() {
    let cut = "<a:srcRect l=\"25000\" t=\"0\" r=\"0\" b=\"50000\"/>";
    let floating = picture(ANCHOR, "<wp:wrapSquare wrapText=\"left\"/>", "");
    let mut b = back(&docx(&format!("<w:p>{}{floating}{}<w:r><w:t>text</w:t></w:r></w:p>", picture(INLINE, "", ""), picture(INLINE, "", cut)), &[]));
    b.has(
        "document",
        &["<wp:extent cx=\"1270000\" cy=\"635000\"/>", "descr=\"A field\"", "<wp:positionH relativeFrom=\"margin\"><wp:align>right</wp:align>", "<wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>254000</wp:posOffset>", "<wp:wrapSquare wrapText=\"left\"/>", "distL=\"63500\"", "<a:srcRect l=\"250", "t=\"0\" r=\"0\" b=\"50000\"/>"],
    );
    assert_eq!(b.part("document").matches("<pic:pic>").count(), 3);
}

#[test]
fn notes_comments_and_changes() {
    let body = "<w:p><w:commentRangeStart w:id=\"0\"/><w:r><w:t>said</w:t></w:r><w:commentRangeEnd w:id=\"0\"/><w:r><w:commentReference w:id=\"0\"/></w:r><w:r><w:footnoteReference w:id=\"1\"/></w:r><w:ins w:id=\"1\" w:author=\"Ana;R\" w:date=\"2026-03-04T05:06:00Z\"><w:r><w:t>new</w:t></w:r></w:ins><w:del w:id=\"2\" w:author=\"Luis\" w:date=\"2026-03-04T05:07:00Z\"><w:r><w:delText>old</w:delText></w:r></w:del><w:r><w:endnoteReference w:id=\"1\"/></w:r></w:p>";
    let note = |k: &str, t: &str| format!("<w:{k} w:id=\"1\"><w:p><w:r><w:{k}Ref/></w:r><w:r><w:t xml:space=\"preserve\"> {t}</w:t></w:r></w:p></w:{k}>");
    let comment = format!("<w:comment w:id=\"0\" w:author=\"Eva\" w:initials=\"E\" w:date=\"2026-01-02T03:04:00Z\">{}{}</w:comment>", p("First"), p("second"));
    let mut b = back(&docx(body, &[("footnotes", &note("footnote", "below")), ("endnotes", &note("endnote", "at the end")), ("comments", &comment), ("settings", "<w:footnotePr><w:numFmt w:val=\"upperRoman\"/><w:numStart w:val=\"4\"/></w:footnotePr>")]));
    b.has("document", &["w:author=\"Ana R\" w:date=\"2026-03-04T05:06:00Z\"", "<w:delText xml:space=\"preserve\">old</w:delText>", "<w:commentRangeStart w:id=\"0\"/>", "<w:commentRangeEnd w:id=\"0\"/>", "<w:commentReference w:id=\"0\"/>", "<w:footnoteReference w:id=\"1\"/>", "<w:endnoteReference w:id=\"1\"/>"]);
    b.has("comments", &["w:author=\"Eva\" w:initials=\"E\" w:date=\"2026-01-02T03:04:00Z\"", "First", "second"]);
    b.has("footnotes", &["below", "<w:footnoteRef/>"]);
    b.has("endnotes", &["at the end"]);
    b.has("settings", &["<w:numFmt w:val=\"upperRoman\"/><w:numStart w:val=\"4\"/>"]);
}

#[test]
fn styles_lists_fields_and_tables() {
    let styles = "<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Carlito\" w:hAnsi=\"Carlito\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style><w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:numPr><w:numId w:val=\"1\"/></w:numPr><w:outlineLvl w:val=\"0\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"32\"/></w:rPr></w:style><w:style w:type=\"character\" w:styleId=\"Loud\"><w:name w:val=\"Loud\"/><w:rPr><w:i/><w:color w:val=\"FF0000\"/></w:rPr></w:style><w:style w:type=\"table\" w:styleId=\"T\"><w:name w:val=\"T\"/><w:tblStylePr w:type=\"firstRow\"><w:rPr><w:b/></w:rPr><w:tcPr><w:shd w:val=\"clear\" w:fill=\"4472C4\"/></w:tcPr></w:tblStylePr></w:style>";
    let level = |k: usize, f: &str, t: &str| format!("<w:lvl w:ilvl=\"{k}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{f}\"/><w:lvlText w:val=\"{t}\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", 720 * (k + 1));
    let numbering = format!("<w:abstractNum w:abstractNumId=\"0\">{}{}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"1\"><w:startOverride w:val=\"5\"/></w:lvlOverride></w:num>", level(0, "decimal", "%1)"), level(1, "lowerLetter", "%1.%2;"));
    let item = |n: usize, l: usize, t: &str| format!("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"{n}\"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>");
    let cell = |w: usize, x: &str| format!("<w:tc><w:tcPr><w:tcW w:w=\"{w}\" w:type=\"dxa\"/></w:tcPr>{x}</w:tc>");
    let grid = |v: &[usize]| v.iter().map(|w| format!("<w:gridCol w:w=\"{w}\"/>")).collect::<String>();
    let inner = format!("<w:tbl><w:tblPr/><w:tblGrid>{}</w:tblGrid><w:tr>{}{}</w:tr></w:tbl>", grid(&[900, 900]), cell(900, &p("in")), cell(900, &p("side")));
    let table = format!("<w:tbl><w:tblPr><w:tblStyle w:val=\"T\"/><w:tblLook w:val=\"0020\"/></w:tblPr><w:tblGrid>{}</w:tblGrid><w:tr><w:trPr><w:tblHeader/></w:trPr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>", grid(&[4000, 4000]), cell(4000, &p("Head")), cell(4000, &p("b")), cell(4000, &format!("{}{inner}{}", p("before"), p("after"))), cell(4000, &p("d")));
    let body = format!(
        "<w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:bookmarkStart w:id=\"1\" w:name=\"here\"/><w:r><w:t>Title</w:t></w:r><w:bookmarkEnd w:id=\"1\"/></w:p>{}{}{}<w:p><w:r><w:rPr><w:rStyle w:val=\"Loud\"/></w:rPr><w:t>loud</w:t></w:r><w:hyperlink w:anchor=\"here\"><w:r><w:t>jump</w:t></w:r></w:hyperlink><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText> PAGEREF here \\h </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>{table}{}<w:p><w:r><w:fldChar w:fldCharType=\"begin\"><w:ffData><w:name w:val=\"Pick\"/><w:ddList><w:result w:val=\"1\"/><w:listEntry w:val=\"x\"/><w:listEntry w:val=\"y\"/></w:ddList></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMDROPDOWN </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
        item(1, 0, "one"), item(1, 1, "deep"), item(2, 1, "again"), p("after the table")
    );
    let mut b = back(&docx(&body, &[("styles", styles), ("numbering", &numbering)]));
    b.has("styles", &["<w:name w:val=\"heading 1\"/>", "<w:name w:val=\"Loud\"/>", "<w:numPr>"]);
    b.has("numbering", &["w:val=\"%1)\"", "w:val=\"%1.%2;\"", "w:val=\"lowerLetter\"", "<w:start w:val=\"5\"/>"]);
    b.has("document", &["<w:bookmarkStart w:id=\"1\" w:name=\"here\"/>", "<w:bookmarkEnd w:id=\"1\"/>", "HYPERLINK \\l &quot;here&quot;", "PAGEREF here", "<w:rStyle w:val=\"C", "<w:tblHeader/>", "w:fill=\"4472C4\"", "<w:listEntry w:val=\"y\"/>", "<w:result w:val=\"1\"/>"]);
    let x = b.part("document");
    assert_eq!(x.matches("<w:tbl>").count(), 2);
    let (head, d) = (&x[x.find("w:fill=\"4472C4\"").unwrap()..], &x[x.find(">before<").unwrap()..]);
    assert!(head[..head.find("Head").unwrap()].contains("<w:b/>") && d.find("<w:tbl>") < d.find(">after<"));
}

#[test]
fn equations_labels_and_what_cannot_go() {
    let body = format!(
        "<w:p><m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e><m:r><m:t>b</m:t></m:r></m:e></m:rad></m:den></m:f></m:oMath></w:p>{}<w:p><w:r><w:t>end</w:t></w:r></w:p>",
        "<w:p><w:r><w:pict><v:shape id=\"PowerPlusWaterMarkObject1\" type=\"#_x0000_t136\" style=\"position:absolute;width:400pt;height:100pt;rotation:315;mso-position-horizontal:center;mso-position-horizontal-relative:margin;mso-position-vertical:center;mso-position-vertical-relative:margin;z-index:-251657216\" fillcolor=\"silver\" stroked=\"f\"><v:fill opacity=\".5\"/><v:textpath style=\"font-family:&quot;Calibri&quot;\" string=\"DRAFT ñ\"/></v:shape></w:pict></w:r></w:p>"
    );
    let mut b = back(&docx(&body, &[]));
    b.has("document", &["<m:f>", "<m:den><m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr>", ">b</m:t>", "string=\"DRAFT ñ\"", "rotation:315", "mso-position-horizontal:center", "opacity=\"0.50\"", "PowerPlusWaterMarkObject"]);
    assert!(b.said.is_empty(), "{:?}", b.said);
    let chart = "<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"1270000\" cy=\"635000\"/><a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"><c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" r:id=\"none\"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>";
    assert_eq!(back(&docx(&(p("x") + chart), &[])).said.len(), 1);
}

#[test]
fn shapes_and_text_boxes() {
    let shape = |geometry: &str| format!("<w:p><w:r><w:drawing>{ANCHOR}<wp:extent cx=\"1270000\" cy=\"635000\"/><wp:wrapNone/><wp:docPr id=\"1\" name=\"S\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm>{geometry}<a:solidFill><a:srgbClr val=\"336699\"/></a:solidFill><a:ln w=\"25400\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></a:ln></wps:spPr><wps:txbx><w:txbxContent>{}</w:txbxContent></wps:txbx><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>", p("inside"));
    let known = shape("<a:prstGeom prst=\"hexagon\"><a:avLst/></a:prstGeom>");
    let mut b = back(&docx(&(known + &p("x")), &[]));
    b.has("document", &["prst=\"hexagon\"", "336699", "FF0000", "w=\"25400\"", ">inside<"]);
    // One without a number of its own goes with its outline.
    let other = shape("<a:prstGeom prst=\"cloud\"><a:avLst/></a:prstGeom>");
    let mut b = back(&docx(&(other + &p("x")), &[]));
    b.has("document", &["<a:custGeom>", "<a:cubicBezTo>", "336699", ">inside<"]);
}

/// Word has no line above the letters; LibreOffice has words for it.
#[test]
fn the_line_above_the_letters() {
    let over = |v: &str| format!("<w:r><w:rPr><ro:overline xmlns:ro=\"urn:rustyoffice:odf\" {v}/></w:rPr><w:t>x</w:t></w:r><w:r><w:t>-</w:t></w:r>");
    let mut b = back(&docx(&format!("<w:p>{}{}</w:p>", over("w:val=\"double\" w:color=\"FF0000\""), over("w:val=\"wavyDouble\"")), &[]));
    assert!(b.rtf.contains("\\oldb\\olc") && b.rtf.contains("\\ololdbwave"), "{}", b.rtf);
    b.has("document", &["<ro:overline w:val=\"double\" w:color=\"FF0000\"/>", "<ro:overline w:val=\"wavyDouble\"/>", "mc:Ignorable=\"ro w14\""]);
    assert_eq!(b.part("document").matches("<ro:overline").count(), 2);
    // What is copied, which is written in another place.
    let mut e = document::edit::Editor::new(b.q.write().unwrap()).unwrap();
    let rtf = document::rtf::rtf(&e.doc);
    assert!(rtf.contains("\\oldb\\olc"), "{rtf}");
    let mut q = ooxml::Package::from_bytes(binary::rtf::to_docx(rtf.as_bytes()).unwrap().bytes).unwrap();
    assert!(String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap().contains("<ro:overline w:val=\"double\" w:color=\"FF0000\"/>"));
    e.bytes().unwrap();
}

#[test]
fn letters_with_features_transparent_and_turned() {
    let new = "xmlns:w14=\"http://schemas.microsoft.com/office/word/2010/wordml\"";
    let r = |x: &str, t: &str| format!("<w:r><w:rPr>{x}</w:rPr><w:t>{t}</w:t></w:r>");
    let body = format!(
        "<w:p><w:pPr><w:jc w:val=\"distribute\"/></w:pPr>{}{}{}</w:p>",
        r(&format!("<w:rFonts w:ascii=\"Carlito\" w:hAnsi=\"Carlito\"/><w14:numForm {new} w14:val=\"oldStyle\"/>"), "12"),
        r(&format!("<w:color w:val=\"FF0000\"/><w14:textFill {new}><w14:solidFill><w14:srgbClr w14:val=\"FF0000\"><w14:alpha w14:val=\"60000\"/></w14:srgbClr></w14:solidFill></w14:textFill>"), "clara"),
        r("<w:eastAsianLayout w:vert=\"1\" w:vertCompress=\"1\"/>", "girada"),
    );
    let mut b = back(&docx(&body, &[]));
    b.has("document", &["w:val=\"distribute\"", "w:ascii=\"Carlito\"", "w14:val=\"oldStyle\"", "<w14:srgbClr w14:val=\"FF0000\"><w14:alpha w14:val=\"60000\"/>", "<w:eastAsianLayout w:vert=\"1\" w:vertCompress=\"1\"/>"]);
}

#[test]
fn the_grid_of_the_page() {
    let body = "<w:p><w:pPr><w:snapToGrid w:val=\"0\"/><w:spacing w:after=\"100\"/></w:pPr><w:r><w:t>uno</w:t></w:r></w:p><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:docGrid w:type=\"lines\" w:linePitch=\"360\"/></w:sectPr>";
    back(&docx(body, &[])).has("document", &["<w:snapToGrid w:val=\"0\"/><w:spacing ", "<w:docGrid w:type=\"lines\" w:linePitch=\"360\"/>"]);
    // RTF says it when its tables do not follow it.
    let on = "<w:adjustLineHeightInTable/>";
    assert!(!back(&docx(body, &[])).part("settings").contains(on));
    back(&docx(body, &[("settings", &format!("<w:compat>{on}</w:compat>"))])).has("settings", &[on]);
    back(&docx("<w:p><w:pPr><w:jc w:val=\"thaiDistribute\"/></w:pPr><w:r><w:t>x</w:t></w:r></w:p>", &[])).has("document", &["<w:jc w:val=\"thaiDistribute\"/>"]);
}

#[test]
fn faded_letters_without_a_colour_say_which_one_it_is() {
    let b = binary::rtf::to_docx(br"{\rtf1\ansi{\colortbl;\red255\green0\blue0;}{\rofaint60 one}{\rofaint60\cf1 two}\par}").unwrap().bytes;
    let x = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("word/document.xml").unwrap()).unwrap();
    assert!(x.matches("<w:color w:val=\"000000\" w:themeColor=\"text1\"/>").count() == 1 && x.contains("<w:color w:val=\"FF0000\"/>"), "{x}");
}

/// The endnotes go right after the text when it is so: only in an RTF of another program is it not known.
#[test]
fn endnotes_stay_after_the_text() {
    let note = r#"<w:p><w:r><w:t>one</w:t></w:r><w:r><w:endnoteReference w:id="2"/></w:r></w:p>"#;
    let end = r#"<w:endnote w:id="2"><w:p><w:r><w:endnoteRef/></w:r><w:r><w:t>said</w:t></w:r></w:p></w:endnote>"#;
    let apart = r#"<w:compat><w:compatSetting w:name="endnotesApart" w:uri="urn:rustyoffice" w:val="1"/></w:compat>"#;
    for (settings, page) in [("", false), (apart, true)] {
        let mut b = back(&docx(note, &[("endnotes", end), ("settings", settings)]));
        assert_eq!(b.part("settings").contains("endnotesApart"), page, "{}", b.rtf);
        assert!(b.part("endnotes").contains("said"));
    }
}

/// An A1 is larger than the largest page of Word.
#[test]
fn a_poster_keeps_its_size() {
    let r = binary::rtf::to_docx(br"{\rtf1\ansi\paperw33680\paperh47690 a\par}").unwrap();
    let mut q = ooxml::Package::from_bytes(r.bytes).unwrap();
    let x = String::from_utf8(q.part("word/document.xml").unwrap().to_vec()).unwrap();
    assert!(x.contains("<w:pgSz w:w=\"33680\" w:h=\"47690\""), "{x}");
}

/// Values that are not usual, one by one.
#[test]
fn odd_values_come_back_as_they_were() {
    let par = |pr: &str, r: &str| format!("<w:p><w:pPr>{pr}</w:pPr><w:r><w:rPr>{r}</w:rPr><w:t>x</w:t></w:r></w:p>");
    let edge = |t: &str, more: &str| format!("<w:{t} w:val=\"double\" w:sz=\"6\" w:space=\"1\" w:color=\"FF0000\"{more}/>");
    let shadow = " w:shadow=\"1\"";
    let body = [
        // The number that means "as high as it is" in RTF is not a length.
        par("<w:spacing w:line=\"1000\" w:lineRule=\"exact\"/>", ""),
        par(&format!("<w:pBdr>{}{}{}</w:pBdr>", edge("top", shadow), edge("bottom", shadow), edge("between", "")), ""),
        par("<w:textAlignment w:val=\"center\"/>", ""),
        par("<w:textAlignment w:val=\"top\"/>", "<w:lang w:val=\"sr-Latn-RS\"/>"),
        par("", "<w:lang w:val=\"ca-ES-valencia\"/>"),
        par("", "<w:rStyle w:val=\"Boxed\"/><w:bdr w:val=\"nil\"/>"),
    ]
    .concat();
    let styles = "<w:style w:type=\"character\" w:styleId=\"Boxed\"><w:name w:val=\"Boxed\"/><w:rPr><w:bdr w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"00FF00\"/></w:rPr></w:style>";
    let mut b = back(&docx(&body, &[("styles", styles)]));
    b.has("document", &["w:line=\"1001\" w:lineRule=\"exact\"", &edge("top", shadow), &edge("bottom", shadow), &edge("between", ""), "<w:textAlignment w:val=\"center\"/>", "<w:textAlignment w:val=\"top\"/>", "\"sr-Latn-RS\"", "\"ca-ES-valencia\""]);
    assert!(b.rtf.contains("\\chbrdr\\brdrnone"), "{}", b.rtf);
    // And there it is none.
    let d = document::Document::from_package(&mut b.q).unwrap();
    let mut last = None;
    document::all_paragraphs(&d, &mut |p| last = Some(p.clone()));
    assert!(last.unwrap().chunks[0].prop.fx.border.is_none());
}

/// Borders of the page that are measured from the paper, each at its own distance.
#[test]
fn borders_measured_from_the_edge_of_the_paper() {
    let all = [("top", 24), ("left", 1), ("bottom", 31), ("right", 7)].map(|(t, n)| format!("<w:{t} w:val=\"single\" w:sz=\"8\" w:space=\"{n}\" w:color=\"FF0000\"/>"));
    let mut b = back(&docx(&format!("{}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1701\" w:bottom=\"1417\" w:left=\"1701\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/><w:pgBorders w:offsetFrom=\"page\">{}</w:pgBorders></w:sectPr>", p("x"), all.concat()), &[]));
    b.has("document", &["<w:pgBorders w:offsetFrom=\"page\">", &all[0], &all[1], &all[2], &all[3]]);
}

/// A level of a list that does not start again and whose numbers are all in figures; and its own look.
#[test]
fn the_look_and_the_rules_of_a_level() {
    let numbering = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"upperRoman\"/><w:lvlText w:val=\"%1\"/></w:lvl><w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlRestart w:val=\"0\"/><w:isLgl/><w:lvlText w:val=\"%1.%2\"/><w:rPr><w:i/><w:u w:val=\"double\"/><w:color w:val=\"00AA00\"/><w:spacing w:val=\"40\"/><w:sz w:val=\"30\"/></w:rPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let mut b = back(&docx("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"1\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:t>x</w:t></w:r></w:p>", &[("numbering", numbering)]));
    assert!(b.said.is_empty(), "{:?}", b.said);
    b.has("numbering", &["<w:lvlRestart w:val=\"0\"/>", "<w:isLgl/>", "<w:i/>", "<w:u w:val=\"double\"", "w:val=\"00AA00\"", "<w:spacing w:val=\"40\"/>", "<w:sz w:val=\"30\"/>"]);
}
