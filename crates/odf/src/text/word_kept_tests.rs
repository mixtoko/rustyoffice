//! What only a DOCX says has to be there after going through an ODT.
use super::tests_roundtrip::{body, docx};
use super::*;

fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
#[track_caller]
fn has(s: &str, all: &[&str]) {
    for x in all {
        assert!(s.contains(x), "without {x}:\n{s}");
    }
}
/// The content of the ODT and the body that comes back.
#[track_caller]
fn quiet(b: &str) -> (String, String) {
    let (odt, back, said) = body(b);
    assert!(said.is_empty(), "{said:?}");
    (odt, back)
}
fn field(instr: &str, shown: &str) -> String {
    format!("<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {instr} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{shown}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>")
}

#[test]
fn what_a_run_a_paragraph_and_a_table_say() {
    let all = ["<w:snapToGrid w:val=\"0\"/>", "<w:specVanish/>", "<w:mirrorIndents/>", "<w:suppressOverlap/>", "<w:textboxTightWrap w:val=\"allLines\"/>", "<w:divId w:val=\"77\"/>"];
    let x = format!(
        "<w:p><w:pPr>{3}{2}{4}{5}</w:pPr><w:r><w:rPr>{0}{1}</w:rPr><w:t>a</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblCaption w:val=\"T\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:trPr><w:jc w:val=\"right\"/></w:trPr><w:tc><w:tcPr><w:tcW w:w=\"3000\" w:type=\"dxa\"/><w:noWrap/></w:tcPr><w:p/></w:tc></w:tr></w:tbl><w:p/>",
        all[0], all[1], all[2], all[3], all[4], all[5]
    );
    let (_, back, said) = body(&x);
    assert!(said.len() == 1 && said[0].contains("páginas pares"), "{said:?}");
    has(&back, &all);
    has(&back, &["<w:jc w:val=\"right\"/>", "<w:noWrap/>", "<w:tblCaption w:val=\"T\"/>"]);
}

/// Only known elements come back, and never as anything else than what they are.
#[test]
fn what_an_odt_brings_is_not_trusted() {
    for w in ["&lt;w:p/&gt;", "&lt;w:specVanish&gt;&lt;w:t&gt;x&lt;/w:t&gt;&lt;/w:specVanish&gt;", "&lt;", "&lt;w:specVanish", "&lt;w:specVanish w:x='&amp;quot; y'/&gt;", "&lt;!DOCTYPE a&gt;&lt;w:instrText/&gt;"] {
        let autos = format!("<style:style style:name=\"T1\" style:family=\"text\"><style:text-properties xmlns:ro=\"urn:rustyoffice:odf\" ro:word=\"{w}\" fo:font-weight=\"bold\"/></style:style>");
        let odt = super::tests::odt("", &autos, "<text:p><text:span text:style-name=\"T1\">a</text:span></text:p>", "<style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\"/>");
        let c = to_docx(&odt).unwrap();
        super::tests::well_formed(&c.bytes);
        let x = part(&c.bytes, "word/document.xml");
        assert!(!x.contains("instrText") && !x.contains(">x<") && x.contains("<w:b/>"), "{w}: {x}");
    }
}

#[test]
fn a_field_that_odf_does_not_have() {
    for i in ["ADVANCE \\u 6", "INCLUDETEXT &quot;x.docx&quot;", "FILESIZE", "DISPLAYBARCODE &quot;123&quot; QR", "SECTIONPAGES"] {
        let (odt, back) = quiet(&field(i, "shown"));
        has(&odt, &["field:fieldmark-start", "vnd.oasis.opendocument.field.UNHANDLED", "shown", "field:fieldmark-end"]);
        let code = back.replace("&quot;", "\"");
        assert!(code.contains(&i.replace("&quot;", "\"")), "{i}: {back}");
        assert_eq!((back.matches("\"begin\"").count(), back.matches("\"end\"").count(), back.matches("shown").count()), (1, 1, 1), "{back}");
    }
}

/// A field cut by the end of a paragraph is its text, and says so.
#[test]
fn a_field_over_several_paragraphs() {
    let x = "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText>INCLUDETEXT \"x.docx\"</w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>";
    let (odt, back, said) = body(x);
    has(&back, &["one", "two"]);
    assert_eq!(odt.matches("fieldmark-start").count(), odt.matches("fieldmark-end").count());
    assert!(!said.is_empty());
}

#[test]
fn what_a_frame_says_of_its_place() {
    let anchor = |more: &str, h: &str, end: &str, pr: &str| {
        format!("<w:p><w:r><w:drawing><wp:anchor xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:wp14=\"http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing\" distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\" simplePos=\"0\" relativeHeight=\"2\" behindDoc=\"0\" {more}><wp:simplePos x=\"0\" y=\"0\"/>{h}<wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx=\"1270000\" cy=\"635000\"/><wp:wrapSquare wrapText=\"bothSides\"/><wp:docPr id=\"1\" name=\"S\" {pr}/><wp:cNvGraphicFramePr/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic>{end}</wp:anchor></w:drawing></w:r></w:p>")
    };
    let at = "<wp:positionH relativeFrom=\"column\"><wp:posOffset>127000</wp:posOffset></wp:positionH>";
    let x = anchor("locked=\"1\" layoutInCell=\"0\" allowOverlap=\"0\"", at, "<wp14:sizeRelH relativeFrom=\"margin\"><wp14:pctWidth>50000</wp14:pctWidth></wp14:sizeRelH>", "title=\"A &amp; B\" hidden=\"1\"");
    let (odt, back) = quiet(&x);
    has(&odt, &["loext:allow-overlap=\"false\"", "style:flow-with-text=\"false\""]);
    has(&back, &["locked=\"1\" layoutInCell=\"0\" allowOverlap=\"0\"", "title=\"A &amp; B\" hidden=\"1\"", "<wp14:sizeRelH relativeFrom=\"margin\"><wp14:pctWidth>50000</wp14:pctWidth></wp14:sizeRelH>"]);
    // A place in parts of the page: the one in points is in the other choice.
    let parts = "<mc:AlternateContent><mc:Choice Requires=\"wp14\"><wp:positionH relativeFrom=\"page\"><wp14:pctPosHOffset>20000</wp14:pctPosHOffset></wp:positionH></mc:Choice><mc:Fallback><wp:positionH relativeFrom=\"page\"><wp:posOffset>1524000</wp:posOffset></wp:positionH></mc:Fallback></mc:AlternateContent>";
    let (odt, back) = quiet(&anchor("locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"", parts, "", ""));
    has(&odt, &["svg:x=\"4.2333cm\""]);
    has(&back, &["<wp14:pctPosHOffset>20000</wp14:pctPosHOffset>", "<wp:posOffset>1523988</wp:posOffset>"]);
}

#[test]
fn what_a_box_says_of_its_text_and_its_line() {
    let of = |ln: &str| format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"1270000\" cy=\"635000\"/><wp:docPr id=\"1\" name=\"C\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:wsp xmlns:wps=\"http://schemas.microsoft.com/office/word/2010/wordprocessingShape\"><wps:cNvSpPr txBox=\"1\"/><wps:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{ln}</wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:t>uno</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr wrap=\"none\" numCol=\"2\" spcCol=\"127000\" vertOverflow=\"clip\"/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>");
    let (_, back) = quiet(&of("<a:ln w=\"38100\" cmpd=\"dbl\"><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></a:ln>"));
    let at = |k: &str| &back[back.find(k).unwrap()..][..back[back.find(k).unwrap()..].find('>').unwrap()];
    has(at("<a:ln "), &["cmpd=\"dbl\""]);
    has(at("<wps:bodyPr"), &["wrap=\"none\"", "numCol=\"2\"", "spcCol=\"127000\"", "vertOverflow=\"clip\""]);
    // Without a line there is none to double, nor one in the way of a drawing.
    let line = word_kept::framed_for_test("cmpd=\"dbl\" wrap=\"none&quot;\"");
    let drawn = "<wps:wsp><wps:spPr><a:custGeom><a:lnTo/></a:custGeom></wps:spPr><wps:bodyPr/></wps:wsp>".to_string();
    assert_eq!(word_kept::box_to_word(&line, drawn.clone()), drawn);
}

#[test]
fn signs_tabs_breaks_and_directions() {
    let (odt, back) = quiet("<w:p><w:r><w:sym w:font=\"Wingdings\" w:char=\"F04A\"/></w:r><w:r><w:ptab w:relativeTo=\"margin\" w:alignment=\"right\" w:leader=\"dot\"/><w:t>9</w:t><w:br w:type=\"textWrapping\" w:clear=\"all\"/></w:r><w:bdo w:val=\"rtl\"><w:r><w:t>abc</w:t></w:r></w:bdo></w:p>");
    has(&odt, &["\u{F04A}", "Wingdings", "style:type=\"right\"", "loext:clear=\"all\"", "\u{202E}"]);
    has(&back, &["\u{F04A}", "w:ascii=\"Wingdings\"", "<w:ptab w:relativeTo=\"margin\" w:alignment=\"right\" w:leader=\"dot\"/>", "<w:br w:type=\"textWrapping\" w:clear=\"all\"/>", "\u{202E}", "\u{202C}"]);
}

#[test]
fn a_mark_between_paragraphs_goes_in_the_next_one() {
    let (odt, back) = quiet("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:bookmarkStart w:id=\"1\" w:name=\"m\"/><w:p><w:r><w:t>b</w:t></w:r></w:p><w:bookmarkEnd w:id=\"1\"/><w:p><w:r><w:t>c</w:t></w:r></w:p>");
    has(&odt, &["text:name=\"m\""]);
    has(&back, &["w:name=\"m\"", "<w:bookmarkEnd"]);
    let (a, b) = (back.find(">a<").unwrap(), back.find("w:name=\"m\"").unwrap());
    assert!(a < b && b < back.find(">b<").unwrap(), "{back}");
    // At the end of the text there is no next one.
    let (_, back) = quiet("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:bookmarkStart w:id=\"1\" w:name=\"last\"/><w:bookmarkEnd w:id=\"1\"/><w:sectPr/>");
    has(&back, &["w:name=\"last\""]);
}

#[test]
fn a_control_around_a_paragraph() {
    let sdt = |pr: &str, inside: &str| format!("<w:sdt xmlns:w15=\"http://schemas.microsoft.com/office/word/2012/wordml\"><w:sdtPr><w:alias w:val=\"Name\"/>{pr}</w:sdtPr><w:sdtContent>{inside}</w:sdtContent></w:sdt>");
    let p = |t: &str| format!("<w:p><w:r><w:t>{t}</w:t></w:r></w:p>");
    let (odt, back) = quiet(&sdt("<w:temporary/><w:dataBinding w:xpath=\"/a[1]\" w:storeItemID=\"{1}\"/><w15:color w:val=\"FF0000\"/><w:text w:multiLine=\"1\"/>", &p("one")));
    has(&odt, &["<loext:content-control", "loext:color=\"FF0000\"", "loext:data-binding-xpath=\"/a[1]\""]);
    has(&back, &["w:val=\"Name\"", "<w:temporary/>", "w:xpath=\"/a[1]\"", "<w15:color w:val=\"FF0000\"", "w:multiLine=\"1\"", ">one<"]);
    // One around several is not in ODF.
    let (odt, _, said) = body(&sdt("<w:richText/>", &(p("one") + &p("two"))));
    has(&odt, &["one", "two"]);
    assert_eq!(said.len(), 1, "{said:?}");
}

#[test]
fn the_picture_of_a_bullet() {
    let numbering = "<w:numPicBullet w:numPicBulletId=\"3\"><w:pict><v:shape id=\"b\" style=\"width:12pt;height:11pt\" o:bullet=\"t\" xmlns:o=\"urn:schemas-microsoft-com:office:office\"><v:imagedata r:id=\"p\"/></v:shape></w:pict></w:numPicBullet><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"x\"/><w:lvlPicBulletId w:val=\"3\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
    let b = docx("<w:p><w:pPr><w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"1\"/></w:numPr></w:pPr><w:r><w:t>a</w:t></w:r></w:p>", "", "", numbering, "");
    let mut q = ooxml::Package::from_bytes(b).unwrap();
    let picture = ooxml::Package::from_bytes(super::tests::odt("", "", "", "")).unwrap().part("Pictures/a.png").unwrap().to_vec();
    q.set("word/media/b.png", picture);
    q.set("word/_rels/numbering.xml.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="p" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/b.png"/></Relationships>"#.to_vec());
    let odt = from_docx(&q.write().unwrap()).unwrap();
    super::tests::well_formed(&odt.bytes);
    has(&(part(&odt.bytes, "content.xml") + &part(&odt.bytes, "styles.xml")), &["<text:list-level-style-image text:level=\"1\"", "fo:width=\"12pt\"", "Pictures/"]);
    let back = to_docx(&odt.bytes).unwrap();
    super::tests::well_formed(&back.bytes);
    has(&part(&back.bytes, "word/numbering.xml"), &["<w:numPicBullet w:numPicBulletId=\"0\">", "width:12.0pt;height:11.0pt", "<w:lvlPicBulletId w:val=\"0\"/>"]);
    has(&part(&back.bytes, "word/_rels/numbering.xml.rels"), &["media/"]);
}

/// The boxes of the style of a table, which ODF does not have, and the usual ones not said.
#[test]
fn a_table_says_which_parts_of_its_style_it_wears() {
    let table = |look: &str| format!("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/>{look}</w:tblPr><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:p/>");
    let own = "<w:tblLook w:val=\"0660\" w:firstRow=\"1\" w:lastRow=\"1\" w:firstColumn=\"0\" w:lastColumn=\"0\" w:noHBand=\"1\" w:noVBand=\"1\"/>";
    has(&quiet(&table(own)).1, &[own]);
    has(&quiet(&table("<w:tblLook w:val=\"0660\"/>")).1, &["w:tblLook w:val=\"0660\""]);
    for usual in ["<w:tblLook w:val=\"04A0\"/>", "<w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/>"] {
        assert!(!quiet(&table(usual)).0.contains("tblLook"));
    }
}

/// The distance that Word works out is not the one LibreOffice begins with.
#[test]
fn the_numbers_of_the_lines_keep_a_distance_of_nothing() {
    let of = |d: &str| {
        let s = format!("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:lnNumType w:countBy=\"5\"{d} w:restart=\"continuous\"/></w:sectPr>");
        body(&s).1
    };
    let number = |x: &str| x[x.find("<w:lnNumType").unwrap_or_else(|| panic!("{x}"))..].split('>').next().unwrap().to_string();
    let (none, some) = (number(&of("")), number(&of(" w:distance=\"400\"")));
    assert!(!none.contains("w:distance=") || none.contains("w:distance=\"0\""), "{none}");
    assert!(some.contains("w:distance=\"400\"") || some.contains("w:distance=\"401\"") || some.contains("w:distance=\"399\""), "{some}");
}
/// Where a header or a footer will be is said before there is any.
#[test]
fn the_place_of_a_header_that_is_not_there() {
    for (header, footer) in [(1276, 400), (708, 708), (0, 1000)] {
        let s = format!("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1134\" w:bottom=\"1417\" w:left=\"1134\" w:header=\"{header}\" w:footer=\"{footer}\" w:gutter=\"0\"/></w:sectPr>");
        let x = body(&s).1;
        let of = |k: &str| x.split(k).nth(1).and_then(|r| r.split('"').next()).and_then(|v| v.parse::<i32>().ok()).unwrap_or_else(|| panic!("{x}"));
        assert!((of("w:header=\"") - header).abs() < 2 && (of("w:footer=\"") - footer).abs() < 2 && (of("w:top=\"") - 1417).abs() < 2, "{x}");
    }
}
/// How far apart the columns will be is said before there are any, if all the pages say the same.
#[test]
fn the_gap_of_the_columns_that_are_not_there() {
    let page = |gap: u32| format!("<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1134\" w:bottom=\"1417\" w:left=\"1134\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/><w:cols w:space=\"{gap}\"/></w:sectPr>");
    let words = "<w:p><w:r><w:t>a</w:t></w:r></w:p>";
    for gap in [1300, 0] {
        let (odt, x, _) = body(&format!("{words}{}", page(gap)));
        assert!(x.contains(&format!("<w:cols w:space=\"{gap}\"/>")), "{x}");
        assert!(!odt.contains("style:columns"), "{odt}");
    }
    assert!(!body(&format!("{words}{}", page(720))).1.contains("w:cols"));
    let x = body(&format!("<w:p><w:pPr>{}</w:pPr></w:p>{words}{}", page(1300), page(400))).1;
    let all: Vec<&str> = x.split("<w:cols w:space=\"").skip(1).map(|x| x.split('"').next().unwrap()).collect();
    assert_eq!(all, ["1300", "400"], "{x}");
    // One that goes on in the same page, or begins with a table or a list, says it too; and one with the usual one.
    let next = page(1300);
    let on = page(400).replace("<w:pgSz", "<w:type w:val=\"continuous\"/><w:pgSz");
    let table = "<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"3000\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>c</w:t></w:r></w:p></w:tc></w:tr></w:tbl>";
    let (odt, x, _) = body(&format!("<w:p><w:pPr>{next}</w:pPr><w:r><w:t>a</w:t></w:r></w:p>{table}<w:p><w:pPr>{on}</w:pPr><w:r><w:t>b</w:t></w:r></w:p>{table}<w:p><w:pPr>{}</w:pPr></w:p>{words}{}", page(720), page(200)));
    let all: Vec<&str> = x.split("<w:sectPr").skip(1).map(|x| x.split("<w:cols w:space=\"").nth(1).map_or("", |x| x.split('"').next().unwrap())).collect();
    assert_eq!(all, ["1300", "400", "", "200"], "{x} {odt}");
}

/// It was said that an ODT loses them, and they come back.
#[test]
fn where_the_text_of_a_page_goes_and_borders_of_some_pages_come_back() {
    let section = "<w:pgBorders w:display=\"firstPage\"><w:top w:val=\"single\" w:sz=\"8\" w:space=\"4\" w:color=\"FF0000\"/></w:pgBorders>";
    let body = format!("<w:p><w:r><w:t>a</w:t></w:r></w:p><w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>{section}<w:vAlign w:val=\"center\"/></w:sectPr>");
    let docx = docx(&body, "", "", "", "");
    let odt = from_docx(&docx).unwrap();
    assert_eq!(odt.warnings.iter().filter(|w| [unsaid::UPRIGHT, unsaid::SOME_PAGES].contains(&w.as_str())).count(), 2, "{:?}", odt.warnings);
    let back = to_docx(&odt.bytes).unwrap().bytes;
    let x = String::from_utf8(ooxml::Package::from_bytes(back).unwrap().part("word/document.xml").unwrap().to_vec()).unwrap();
    assert!(x.contains("<w:vAlign w:val=\"center\"/>") && x.contains("w:display=\"firstPage\""), "{x}");
    // An RTF has neither.
    let rtf = to_rtf(&docx, &mut |_, _| None).unwrap().warnings;
    assert!(rtf.iter().any(|w| w == "La alineación vertical de la página no se guarda en RTF.") && rtf.iter().any(|w| w == "Los bordes que solo están en la primera página de una sección, o en todas menos ella, se guardan en RTF en todas."), "{rtf:?}");
}
