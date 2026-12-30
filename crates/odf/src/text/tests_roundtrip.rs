//! From DOCX to ODT and back: what each format says in its own way has to be the same at the end.
use super::*;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:v="urn:schemas-microsoft-com:vml""#;

/// A DOCX with these parts: the contents of `w:body`, `w:styles`, `w:settings`, `w:numbering` and
/// `cp:coreProperties`.
pub fn docx(body: &str, styles: &str, settings: &str, numbering: &str, core: &str) -> Vec<u8> {
    let mut q = ooxml::Package::new(&[]);
    let part = |n: &str, x: &str| format!("<w:{n} {NS}>{x}</w:{n}>").into_bytes();
    q.set("[Content_Types].xml", br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>"#.to_vec());
    q.set("_rels/.rels", br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="r2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#.to_vec());
    let base = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    q.set("word/_rels/document.xml.rels", format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="s" Type="{base}/styles" Target="styles.xml"/><Relationship Id="t" Type="{base}/settings" Target="settings.xml"/><Relationship Id="n" Type="{base}/numbering" Target="numbering.xml"/><Relationship Id="l" Type="{base}/hyperlink" Target="https://a.org/" TargetMode="External"/></Relationships>"#).into_bytes());
    q.set("word/document.xml", format!("<w:document {NS}><w:body>{body}</w:body></w:document>").into_bytes());
    q.set("word/styles.xml", part("styles", styles));
    q.set("word/settings.xml", part("settings", settings));
    q.set("word/numbering.xml", part("numbering", numbering));
    q.set("docProps/core.xml", format!(r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/">{core}</cp:coreProperties>"#).into_bytes());
    q.write().unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(ooxml::Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
/// The ODT's content and the DOCX that comes back, with what was said on the way.
fn round(b: &[u8]) -> (String, Vec<u8>, Vec<String>) {
    let odt = from_docx(b).unwrap();
    super::tests::well_formed(&odt.bytes);
    let back = to_docx(&odt.bytes).unwrap();
    super::tests::well_formed(&back.bytes);
    (part(&odt.bytes, "content.xml"), back.bytes, odt.warnings)
}
pub(super) fn body(b: &str) -> (String, String, Vec<String>) {
    let (c, d, w) = round(&docx(b, "", "", "", ""));
    (c, part(&d, "word/document.xml"), w)
}
#[track_caller]
fn has(s: &str, all: &[&str]) {
    for x in all {
        assert!(s.contains(x), "without {x}:\n{s}");
    }
}
const LIST: &str = r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/><w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#;

#[test]
fn letters_with_uncommon_looks() {
    let r = |p: &str| format!("<w:r><w:rPr>{p}</w:rPr><w:t>x</w:t></w:r>");
    let looks = [r#"<w:em w:val="dot"/>"#, r#"<w:u w:val="dashLongHeavy"/>"#, r#"<w:u w:val="wavyDouble"/>"#, r#"<w:u w:val="dotDotDash"/>"#, "<w:emboss/>", "<w:imprint/>", r#"<w:bdr w:val="single" w:sz="8" w:space="1" w:color="FF0000"/>"#];
    let b: String = looks.iter().map(|l| format!("<w:p>{}</w:p>", r(l))).collect();
    let (_, d, w) = body(&b);
    has(&d, &["<w:em w:val=\"dot\"/>", "<w:u w:val=\"dashLongHeavy\"", "<w:u w:val=\"wavyDouble\"", "<w:u w:val=\"dotDotDash\"", "<w:emboss/>", "<w:imprint/>", "<w:bdr w:val=\"single\" w:sz=\"8\""]);
    assert!(w.is_empty(), "{w:?}");
}

#[test]
fn a_number_looks_as_the_mark_of_its_paragraph() {
    let item = |mark: &str, text: &str| format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:rPr>{mark}</w:rPr></w:pPr><w:r><w:rPr>{text}</w:rPr><w:t>x</w:t></w:r></w:p>"#);
    let b = item("<w:b/>", "<w:b/>") + &item("", "<w:b/>") + &item(r#"<w:i/><w:color w:val="FF0000"/>"#, "") + &item("", "");
    let odt = from_docx(&docx(&b, "", "", LIST, "")).unwrap().bytes;
    let marks = |b: &[u8]| -> Vec<(bool, bool, Option<String>)> {
        let d = odt_read::read(b).unwrap();
        d.sections.iter().flat_map(|s| &s.blocks).filter_map(|b| if let model::Block::P(p) = b { Some((p.pc.bold == Some(true), p.pc.italic == Some(true), p.pc.color.clone().filter(|c| c != "auto"))) } else { None }).collect()
    };
    let wanted = vec![(true, false, None), (false, false, None), (false, true, Some("FF0000".to_string())), (false, false, None)];
    assert_eq!(marks(&odt), wanted);
    // Also its capitals: in a list of letters, `a)` is seen as `A)`.
    let capitals = from_docx(&docx(&(item("<w:caps/>", "<w:caps/>") + &item("", "<w:smallCaps/>") + &item("<w:smallCaps/>", "")), "", "", LIST, "")).unwrap().bytes;
    let seen: Vec<_> = odt_read::read(&capitals).unwrap().sections[0].blocks.iter().filter_map(|b| if let model::Block::P(p) = b { Some((p.pc.caps == Some(true), p.pc.small_caps == Some(true))) } else { None }).collect();
    assert_eq!(seen, [(true, false), (false, false), (false, true)]);
    // LibreOffice only looks at the mark with a rule of the document.
    has(&part(&odt, "settings.xml"), &["ApplyParagraphMarkFormatToNumbering\" config:type=\"boolean\">true"]);
    // A single span over the whole text gives its look to the number, as there.
    let autos = r#"<style:style style:name="B" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style><text:list-style style:name="L"><text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."/></text:list-style>"#;
    let list = |i: &str| format!(r#"<text:list text:style-name="L"><text:list-item><text:p>{i}</text:p></text:list-item></text:list>"#);
    let b = list(r#"<text:span text:style-name="B">all</text:span>"#) + &list(r#"<text:span text:style-name="B">not</text:span> all"#);
    assert_eq!(marks(&super::tests::odt("", autos, &b, "")).iter().map(|m| m.0).collect::<Vec<_>>(), [true, false]);
}

#[test]
fn a_citation_reads_the_same_in_libreoffice() {
    let source = r#"<b:Sources xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography" SelectedStyle="\APA.XSL"><b:Source><b:Tag>Nun19</b:Tag><b:SourceType>Book</b:SourceType><b:Author><b:Author><b:NameList><b:Person><b:Last>Núñez</b:Last></b:Person></b:NameList></b:Author></b:Author><b:Title>T</b:Title><b:Year>2019</b:Year></b:Source></b:Sources>"#;
    let cite = r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> CITATION Nun19 </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>(Núñez, 2019)</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    let mut q = ooxml::Package::from_bytes(docx(cite, "", "", "", "")).unwrap();
    q.set("customXml/item1.xml", source.into());
    let rels = String::from_utf8(q.part("word/_rels/document.xml.rels").unwrap().to_vec()).unwrap();
    q.set("word/_rels/document.xml.rels", rels.replace("</Relationships>", r#"<Relationship Id="b" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml" Target="../customXml/item1.xml"/></Relationships>"#).into_bytes());
    let odt = from_docx(&q.write().unwrap()).unwrap().bytes;
    // It does not show the text but the short name, between what the document says.
    has(&part(&odt, "content.xml"), &["text:identifier=\"Núñez, 2019\"", ">(Núñez, 2019)</text:bibliography-mark>"]);
    has(&part(&odt, "styles.xml"), &["<text:bibliography-configuration text:prefix=\"(\" text:suffix=\")\"/>"]);
    has(&part(&to_docx(&odt).unwrap().bytes, "word/document.xml"), &["CITATION Nun19", "(Núñez, 2019)"]);
}

#[test]
fn rows_of_different_lengths_and_formulas_with_text() {
    let cell = |s: u32, x: &str| format!(r#"<w:tc><w:tcPr><w:gridSpan w:val="{s}"/></w:tcPr><w:p>{x}</w:p></w:tc>"#);
    let t = |x: &str| format!("<w:r><w:t>{x}</w:t></w:r>");
    let sum = r#"<w:fldSimple w:instr=" =2+3 "><w:r><w:t>5</w:t></w:r></w:fldSimple>"#;
    let b = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="2500" w:type="pct"/><w:tblCaption w:val="Name"/><w:tblDescription w:val="What it says"/></w:tblPr><w:tblGrid><w:gridCol w:w="1500"/><w:gridCol w:w="1500"/><w:gridCol w:w="1500"/></w:tblGrid><w:tr>{}{}</w:tr><w:tr>{}</w:tr><w:tr>{}{}</w:tr></w:tbl><w:p>{sum}</w:p>"#,
        cell(1, &t("a")),
        cell(2, &t("b")),
        cell(1, &t("short")),
        cell(2, sum),
        cell(1, &(t("Total ") + sum))
    );
    let (c, d, w) = body(&b);
    has(&d, &["w:w=\"2500\" w:type=\"pct\"", "<w:tblCaption w:val=\"Name\"/><w:tblDescription w:val=\"What it says\"/>", "short"]);
    has(&c, &["style:rel-width=\"50%\"", "<table:title>Name</table:title>"]);
    // Those that are not alone in a cell are fields that ODF does not have.
    assert_eq!((c.matches("table:formula").count(), c.matches("vnd.oasis.opendocument.field.UNHANDLED").count(), d.matches("=2+3").count()), (1, 2, 3));
    assert!(w.is_empty(), "{w:?}");
}

#[test]
fn tab_stops_add_up_and_are_taken_away() {
    let styles = r#"<w:style w:type="paragraph" w:styleId="A"><w:name w:val="A"/><w:pPr><w:tabs><w:tab w:val="right" w:pos="2000"/><w:tab w:val="left" w:pos="4000"/></w:tabs></w:pPr></w:style><w:style w:type="paragraph" w:styleId="B"><w:name w:val="B"/><w:basedOn w:val="A"/><w:pPr><w:tabs><w:tab w:val="center" w:pos="5000"/></w:tabs></w:pPr></w:style>"#;
    let b = r#"<w:p><w:pPr><w:pStyle w:val="B"/><w:tabs><w:tab w:val="clear" w:pos="4000"/><w:tab w:val="left" w:pos="6000"/></w:tabs></w:pPr><w:r><w:t>x</w:t></w:r></w:p>"#;
    let (c, d, _) = round(&docx(b, styles, "", "", ""));
    assert_eq!(c.matches("<style:tab-stop ").count(), 3, "{c}");
    has(&part(&d, "word/document.xml"), &["<w:tab w:val=\"clear\" w:pos=\"4000\"/>", "w:pos=\"6000\""]);
}

#[test]
fn sections_that_start_on_one_side() {
    let end = |k: &str, g: u32| format!(r#"<w:sectPr><w:type w:val="{k}"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1400" w:right="1400" w:bottom="1400" w:left="1400" w:header="700" w:footer="700" w:gutter="{g}"/></w:sectPr>"#);
    let b = format!("<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:pPr>{}</w:pPr></w:p><w:p><w:pPr>{}</w:pPr><w:r><w:t>two</w:t></w:r></w:p><w:p><w:r><w:t>three</w:t></w:r></w:p>{}", end("nextPage", 0), end("oddPage", 400), end("evenPage", 0));
    let (_, d, _) = round(&docx(&b, "", "<w:mirrorMargins/><w:trackRevisions/>", "", ""));
    has(&part(&d, "word/document.xml"), &["<w:type w:val=\"oddPage\"/>", "<w:type w:val=\"evenPage\"/>", "w:left=\"1400\" w:header=\"700\" w:footer=\"700\" w:gutter=\"400\""]);
    has(&part(&d, "word/settings.xml"), &["<w:mirrorMargins/>", "<w:trackRevisions/>"]);
}

#[test]
fn properties_and_the_fields_that_show_them() {
    let core = r#"<dc:title>T</dc:title><dc:subject>S &amp; s</dc:subject><cp:keywords>one, two</cp:keywords><dc:description>D</dc:description><cp:lastModifiedBy>Eva</cp:lastModifiedBy><cp:revision>7</cp:revision><dcterms:created>2024-01-02T03:04:05Z</dcterms:created><dcterms:modified>2025-01-02T03:04:05Z</dcterms:modified><cp:category>C</cp:category>"#;
    let f = |i: &str| format!(r#"<w:p><w:fldSimple w:instr=" {i} "><w:r><w:t>x</w:t></w:r></w:fldSimple></w:p>"#);
    let all = ["KEYWORDS", "COMMENTS", "LASTSAVEDBY", "REVNUM", "NUMCHARS", "PRINTDATE", "EDITTIME", r"PAGE \* ROMAN"];
    let b: String = all.iter().map(|i| f(i)).collect::<String>() + &f("CREATEDATE \\@ &quot;d MMMM yyyy&quot;") + &f("SAVEDATE");
    let (c, d, w) = round(&docx(&b, "", "", "", core));
    let x = part(&d, "word/document.xml");
    has(&x, &all);
    has(&x, &["CREATEDATE \\@ ", "d MMMM yyyy", "SAVEDATE"]);
    has(&c, &["<text:creation-date ", "<text:keywords>", "style:num-format=\"I\""]);
    has(&part(&d, "docProps/core.xml"), &["<dc:subject>S &amp; s</dc:subject>", "<cp:keywords>one, two</cp:keywords>", "<dc:description>D</dc:description>", ">Eva<", ">7<", "2024-01-02T03:04:05Z", "2025-01-02T03:04:05Z", "<cp:category>C</cp:category>"]);
    assert!(w.is_empty(), "{w:?}");
    // One that has no equal goes with its instruction.
    let (_, d, w) = body(&(f("ADVANCE \\u 6") + &f("LISTNUM")));
    assert!(w.is_empty(), "{w:?}");
    has(&d, &["ADVANCE \\u 6", "LISTNUM"]);
    // A chain of names of the same field is not followed.
    body(&f(&"INFO ".repeat(20_000)));
}

/// In an ODF the document counts as a folder: a file beside it is one step up.
#[test]
fn links_to_files() {
    for (to, href) in [("sub/mis%20cuentas.ods", "../sub/mis%20cuentas.ods"), ("../up.odt#here", "../../up.odt#here"), ("file:///a/b.ods", "file:///a/b.ods"), ("https://a.org/x", "https://a.org/x")] {
        let b = format!(r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> HYPERLINK "{to}" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>b</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#);
        let (odt, back, _) = round(&docx(&b, "", "", "", ""));
        assert!(odt.contains(&format!("xlink:href=\"{href}\"")), "{to}: {odt}");
        let d = super::tests::open_docx(&back);
        let mut links = vec![];
        document::paragraphs(&d.sections[0].blocks, &mut |p| links.extend(p.chunks.iter().filter_map(|c| c.prop.link.as_deref().map(String::from))));
        assert_eq!(links, [to]);
    }
}

#[test]
fn links_with_a_place_inside() {
    let b = r#"<w:p><w:hyperlink r:id="l" w:anchor="here"><w:r><w:t>a</w:t></w:r></w:hyperlink><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> HYPERLINK "https://b.org/x" \l "there" \o "The tip" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>b</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    has(&body(b).0, &["https://a.org/#here", "https://b.org/x#there"]);
}

#[test]
fn a_flipped_and_turned_shape_with_its_shadow() {
    let b = r#"<w:p><w:r><w:drawing><wp:inline><wp:extent cx="1800000" cy="720000"/><wp:docPr id="1" name="S" title="Only a title"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm rot="1800000" flipH="1"><a:off x="0" y="0"/><a:ext cx="1800000" cy="720000"/></a:xfrm><a:prstGeom prst="rtTriangle"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="00B050"/></a:solidFill><a:effectLst><a:outerShdw blurRad="50800" dist="38100" dir="2700000"><a:srgbClr val="000000"><a:alpha val="40000"/></a:srgbClr></a:outerShdw></a:effectLst></wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#;
    let (c, d, _) = body(b);
    // LibreOffice mirrors the shape already turned: the turn goes the other way.
    has(&c, &["rotate (-5.7", "draw:mirror-horizontal=\"true\"", "draw:shadow=\"visible\""]);
    has(&d, &["rot=\"1800000\" flipH=\"1\"", "<a:outerShdw ", "Only a title"]);
}

/// The box of a group reaches the corners of what is turned in it: in the line, it takes their place.
#[test]
fn the_box_of_a_group_has_its_turned_shapes() {
    let sp = |x: u32, turn: u32| format!("<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm rot=\"{turn}\"><a:off x=\"{x}\" y=\"400000\"/><a:ext cx=\"1000000\" cy=\"400000\"/></a:xfrm><a:prstGeom prst=\"rect\"/><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>");
    let read = |turn: u32| {
        let b = format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"4000000\" cy=\"1200000\"/><wp:docPr id=\"1\" name=\"G\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\"><wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"4000000\" cy=\"1200000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"4000000\" cy=\"1200000\"/></a:xfrm></wpg:grpSpPr>{}{}</wpg:wgp></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>", sp(0, 0), sp(2_000_000, turn));
        let d = body(&b).1;
        // In hundredths of a million, from its first shape.
        let number = |t: &str, k: &str| t.split(&format!(" {k}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap() / 10_000.;
        let size = d.split("<wp:extent").nth(1).unwrap();
        let group = d.split("<a:chOff").nth(1).unwrap();
        let first = group.split("<a:off").nth(1).unwrap();
        [number(size, "cx"), number(size, "cy"), number(first, "y") - number(group, "y")].map(f64::round)
    };
    assert_eq!(read(0), [300., 40., 0.]);
    // Standing, it is as high as it was wide, and the other is halfway.
    assert_eq!(read(5_400_000), [270., 100., 30.]);
}

/// What a shape asks for around it (its shadow) and the empty part of a group are kept in the line:
/// in ODT, as margins.
#[test]
fn the_room_around_what_goes_in_the_line() {
    let shape = |x: u32, y: u32, w: u32, h: u32| format!("<wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"/><a:solidFill><a:srgbClr val=\"FF0000\"/></a:solidFill></wps:spPr><wps:bodyPr/></wps:wsp>");
    let line = |kind: &str, x: &str| format!("<w:p><w:r><w:drawing><wp:inline><wp:extent cx=\"1270000\" cy=\"635000\"/><wp:effectExtent l=\"127000\" t=\"254000\" r=\"381000\" b=\"508000\"/><wp:docPr id=\"1\" name=\"G\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessing{kind}\">{x}</a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>");
    let group = format!("<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"1270000\" cy=\"635000\"/></a:xfrm></wpg:grpSpPr>{}</wpg:wgp>", shape(254_000, 381_000, 1_016_000, 254_000));
    for (x, size, extra) in [(line("Shape", &shape(0, 0, 1_270_000, 635_000)), (100., 50.), [20., 30., 40., 10.]), (line("Group", &group), (80., 20.), [50., 30., 40., 30.])] {
        let (odt, back, _) = body(&x);
        for (k, v) in ["top", "right", "bottom", "left"].iter().zip(extra) {
            let m = odt.split("<style:graphic-properties").find_map(|s| s.split('>').next()?.split(&format!("fo:margin-{k}=\"")).nth(1)).unwrap_or_else(|| panic!("{k}: {odt}"));
            assert!((m.split("pt\"").next().unwrap().parse::<f32>().unwrap() - v).abs() < 0.1, "{k} {odt}");
        }
        // The line is as wide and as high as it was.
        let n = |t: &str, k: &str| t.split(&format!(" {k}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<f32>().unwrap() / 12_700.;
        let (e, r) = (back.split("<wp:extent").nth(1).unwrap(), back.split("<wp:effectExtent").nth(1).unwrap());
        let near = |a: f32, b: f32| assert!((a - b).abs() < 0.2, "{a} {b}: {back}");
        near(n(e, "cx"), size.0);
        near(n(e, "cy"), size.1);
        ["t", "r", "b", "l"].iter().zip(extra).for_each(|(k, v)| near(n(r, k), v));
    }
}

/// LibreOffice puts what a group has inside from the place that the RTF says of it in the text: without one, that of
/// the group outside.
#[test]
fn a_group_inside_another_says_its_place_in_rtf() {
    let at = |x: u32, y: u32, w: u32, h: u32, own: &str| format!("<a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/>{own}</a:xfrm>");
    let shape = |x: u32| format!("<wps:wsp><wps:cNvSpPr/><wps:spPr>{}<a:prstGeom prst=\"rect\"/></wps:spPr><wps:bodyPr/></wps:wsp>", at(x, 0, 635_000, 635_000, ""));
    // The one inside is half as large as its units, and only goes round what it has.
    let inner = format!("<wpg:grpSp><wpg:cNvGrpSpPr/><wpg:grpSpPr>{}</wpg:grpSpPr>{}</wpg:grpSp>", at(1_270_000, 635_000, 635_000, 317_500, "<a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"1270000\" cy=\"635000\"/>"), shape(635_000));
    let all = format!("<wpg:wgp><wpg:cNvGrpSpPr/><wpg:grpSpPr>{}</wpg:grpSpPr>{}{inner}</wpg:wgp>", at(0, 0, 1_905_000, 952_500, "<a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"1905000\" cy=\"952500\"/>"), shape(0));
    let x = format!("<w:p><w:r><w:drawing><wp:anchor simplePos=\"0\" relativeHeight=\"1\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"column\"><wp:posOffset>63500</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>127000</wp:posOffset></wp:positionV><wp:extent cx=\"1905000\" cy=\"952500\"/><wp:wrapNone/><wp:docPr id=\"1\" name=\"G\"/><a:graphic><a:graphicData uri=\"http://schemas.microsoft.com/office/word/2010/wordprocessingGroup\">{all}</a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>");
    let rtf = String::from_utf8(to_rtf(&docx(&x, "", "", "", ""), &mut |_, _| None).unwrap().bytes).unwrap();
    let groups: Vec<&str> = rtf.split("{\\shpgrp{\\*\\shpinst").skip(1).map(|g| g.split('{').next().unwrap().split("\\shpfhdr").next().unwrap()).collect();
    assert_eq!(groups, ["\\shpleft100\\shptop200\\shpright3100\\shpbottom1700", "\\shpleft2600\\shptop1200\\shpright3100\\shpbottom1700"], "{rtf}");
}

#[test]
fn a_turned_picture_with_its_line_and_an_old_box() {
    let autos = r##"<style:style style:name="f" style:family="graphic"><style:graphic-properties fo:border="2pt solid #c00000" style:mirror="horizontal"/></style:style>"##;
    let b = r#"<text:p><draw:frame text:anchor-type="paragraph" draw:style-name="f" svg:width="4cm" svg:height="2cm" draw:transform="rotate (-0.5235987755982988) translate (3cm 1cm)"><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>"#;
    let d = to_docx(&super::tests::odt("", autos, b, "")).unwrap().bytes;
    has(&part(&d, "word/document.xml"), &["rot=\"1800000\" flipH=\"1\"", "<a:ln w=\"25400\"", "C00000"]);
    let old = r##"<w:p><w:r><w:pict><v:rect style="width:120pt;height:40pt" fillcolor="#fc0" strokecolor="#003366 [1]"><v:textbox><w:txbxContent><w:p><w:r><w:t>Old</w:t></w:r></w:p></w:txbxContent></v:textbox></v:rect></w:pict></w:r></w:p>"##;
    has(&body(old).0, &["#FFCC00", "#003366", "Old"]);
}

/// As a picture of the text LibreOffice cuts it by the box it had before turning.
#[test]
fn a_picture_turned_in_a_line_goes_as_a_drawing() {
    let saved = |anchor: &str, look: &str, turn: &str| {
        let auto = format!(r##"<style:style style:name="f" style:family="graphic" style:parent-style-name="Graphics"><style:graphic-properties {look}/></style:style>"##);
        let b = format!(r#"<text:p>a<draw:frame text:anchor-type="{anchor}" draw:style-name="f" svg:width="4cm" svg:height="2cm" draw:transform="{turn}"><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>"#);
        let d = to_docx(&super::tests::odt("", &auto, &b, "")).unwrap().bytes;
        let o = from_docx(&d).unwrap().bytes;
        // And read again it is as it was.
        let xfrm = |d: &[u8]| {
            let x = part(d, "word/document.xml").split("<a:xfrm").nth(1).unwrap().split("</a:xfrm>").next().unwrap().to_string();
            let size = ["cx", "cy"].map(|k| (x.split(&format!("{k}=\"")).nth(1).unwrap().split('"').next().unwrap().parse::<f64>().unwrap() / 1270.).round());
            (x.split('>').next().unwrap().replace("1800001", "1800000"), size)
        };
        (part(&o, "content.xml"), xfrm(&d), xfrm(&to_docx(&o).unwrap().bytes))
    };
    let (look, turn) = (r##"fo:border="2pt solid #c00000""##, "rotate (-0.5235987755982988) translate (1cm -3.7320508cm)");
    let (c, before, after) = saved("as-char", look, turn);
    assert_eq!(before, after);
    // 2 cm of height by the sine of 30 degrees, and the turned box on the line: 4 x sin 30 + 2 x cos 30.
    has(&c, &["draw:transform=\"rotate (-0.52359", ") translate (28.35pt -105.79pt)\"", "draw:stroke=\"solid\" svg:stroke-width=\"2pt\" svg:stroke-color=\"#c00000\""]);
    assert!(!c.contains("Graphics") && !c.contains("fo:border=\"2pt"), "{c}");
    // A drawing is not flipped upside down: flipped to the side and turned by half more it is the same.
    let (c, before, after) = saved("as-char", r#"style:mirror="vertical""#, turn);
    has(&c, &["style:mirror=\"horizontal\"", "rotate (-3.66519"]);
    assert!(before.0.contains("rot=\"1800000\" flipV=\"1\"") && after.0.contains("rot=\"12600000\" flipH=\"1\"") && before.1 == after.1, "{before:?} {after:?}");
    // Turned upside down and flipped so it is not turned: it can be a picture.
    let (c, ..) = saved("as-char", r#"style:mirror="vertical""#, "rotate (3.14159265358979) translate (4cm 0cm)");
    assert!(c.contains("Graphics") && !c.contains("draw:transform"), "{c}");
    // One with its place is not cut, and as a drawing LibreOffice would move it.
    let (c, before, after) = saved("paragraph", look, turn);
    assert!(c.contains("Graphics") && c.contains("fo:border=\"2pt solid #c00000\"") && before == after, "{c}");
}

/// With a style that hangs from nothing LibreOffice reads it as a drawing.
#[test]
fn a_picture_is_a_picture_for_libreoffice() {
    let b = r#"<text:p><draw:frame text:anchor-type="as-char" svg:width="4cm" svg:height="2cm"><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>"#;
    let d = to_docx(&super::tests::odt("", "", b, "")).unwrap().bytes;
    let o = from_docx(&d).unwrap().bytes;
    has(&part(&o, "content.xml"), &["style:parent-style-name=\"Graphics\"", "<draw:image"]);
    has(&part(&o, "styles.xml"), &["style:name=\"Graphics\""]);
}

#[test]
fn old_form_fields_keep_what_they_ask() {
    let b = r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="F"/><w:helpText w:type="text" w:val="Your &quot;name&quot;"/><w:textInput><w:type w:val="number"/><w:default w:val="Ana"/><w:maxLength w:val="10"/><w:format w:val="0.00"/></w:textInput></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMTEXT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>Eva</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    let (c, d, _) = body(b);
    has(&c, &["field:name=\"Content\" field:value=\"Ana\"", "field:name=\"MaxLength\" field:value=\"10\"", "field:name=\"Type\" field:value=\"number\"", "field:name=\"Format\" field:value=\"0.00\""]);
    has(&d, &["<w:type w:val=\"number\"/><w:default w:val=\"Ana\"/><w:maxLength w:val=\"10\"/><w:format w:val=\"0.00\"/>", "Your &quot;name&quot;", "Eva"]);
}

#[test]
fn a_numbered_heading_starts_a_section() {
    let page = |w: u32| format!(r#"<w:sectPr><w:pgSz w:w="{w}" w:h="16000"/></w:sectPr>"#);
    let item = |t: &str, more: &str| format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>{more}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#);
    let numbers = r#"<w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>"#;
    // The second section starts in the middle of the list.
    let b = docx(&(item("one", "") + &item("two", &page(9000)) + &item("three", "") + &page(12000)), "", "", numbers, "");
    let d = part(&round(&b).1, "word/document.xml");
    let at = |t: &str| d.find(t).unwrap_or_else(|| panic!("{t}: {d}"));
    assert!(at("one") < at("w:w=\"9000\"") && at("w:w=\"9000\"") < at("two") && at("two") < at("three") && at("three") < at("w:w=\"12000\""), "{d}");
}

/// What a file of a few KB can ask for grows with it, not with its square.
#[test]
fn many_styles_fields_and_short_rows() {
    let styles: String = (0..20_000).map(|i| format!(r#"<w:style w:type="paragraph" w:styleId="s{i}"><w:name w:val="s{i}"/><w:basedOn w:val="s{}"/></w:style>"#, i + 1)).collect();
    let fields: String = (0..20_000).map(|i| format!(r#"<w:p><w:pPr><w:pStyle w:val="s{i}"/></w:pPr><w:fldSimple w:instr=" STYLEREF n{i} "><w:r><w:t>x</w:t></w:r></w:fldSimple></w:p>"#)).collect();
    let t = testdir::CpuTimer::start();
    let odt = from_docx(&docx(&fields, &styles, "", "", "")).unwrap();
    to_docx(&odt.bytes).unwrap();
    assert!(t.elapsed().as_secs() < 20, "styles: {:?}", t.elapsed());
    // A row of many columns and many rows with one: the cells that are missing go together.
    let cell = |s: u32| format!(r#"<w:tc><w:tcPr><w:gridSpan w:val="{s}"/></w:tcPr><w:p/></w:tc>"#);
    let table = |wide: usize, rows: usize| docx(&format!("<w:tbl><w:tr>{}</w:tr>{}</w:tbl>", cell(63).repeat(wide), format!("<w:tr>{}</w:tr>", cell(1)).repeat(rows)), "", "", "", "");
    let odt = from_docx(&table(16, 300)).unwrap().bytes;
    assert!(part(&odt, "content.xml").len() < 500_000);
    // Millions of cells are said to be too much, and soon.
    assert!(from_docx(&table(500, 5_000)).is_err());
    assert!(t.elapsed().as_secs() < 30, "rows: {:?}", t.elapsed());
}

/// A field of a database registered in LibreOffice stays in it, with the value it shows.
#[test]
fn a_field_of_a_database_keeps_its_source() {
    let field = |column: &str, shown: &str| format!("<text:database-display text:database-name=\"b &amp; c\" text:table-name=\"t\" text:table-type=\"query\" text:column-name=\"{column}\">{shown}</text:database-display>");
    let body = format!("<text:p>{} {}</text:p>", field("Name", "Ana &amp; Eva"), field("City", "&lt;City&gt;"));
    let odt = super::tests::odt("", "", &body, "");
    let docx = super::to_docx(&odt).unwrap().bytes;
    let c = String::from_utf8(ooxml::Package::from_bytes(super::from_docx(&docx).unwrap().bytes).unwrap().part("content.xml").unwrap()).unwrap();
    for x in [field("Name", "Ana &amp; Eva"), field("City", "«City»")] {
        assert!(c.contains(&x), "{x}: {c}");
    }
}

const ANA: &str = r#"w:author="Ana" w:date="2026-01-02T03:04:05Z""#;
#[test]
fn tracked_changes_of_format() {
    let r = |now: &str, was: &str, t: &str| format!(r#"<w:r><w:rPr>{now}<w:rPrChange w:id="1" {ANA}><w:rPr>{was}</w:rPr></w:rPrChange></w:rPr><w:t xml:space="preserve">{t}</w:t></w:r>"#);
    let b = format!(r#"<w:p><w:r><w:t xml:space="preserve">Before </w:t></w:r>{}{}{}</w:p><w:p><w:pPr><w:jc w:val="center"/><w:pPrChange w:id="2" {ANA}><w:pPr><w:pStyle w:val="Q"/><w:jc w:val="right"/></w:pPr></w:pPrChange></w:pPr><w:r><w:t>Moved</w:t></w:r></w:p>"#, r("<w:b/>", "", "one "), r("<w:b/>", "", "two"), r("<w:b/>", "<w:i/>", "three"));
    let b = docx(&b, r#"<w:style w:type="paragraph" w:styleId="Q"><w:name w:val="Quote"/></w:style>"#, "", "", "");
    let (c, d, w) = round(&b);
    assert!(w.is_empty(), "{w:?}");
    // One region for the pieces that Word cuts, another for the next and that of the paragraph.
    assert_eq!((c.matches("<text:format-change").count(), c.matches("<text:change-start").count(), c.matches("<text:change-end").count()), (3, 3, 3), "{c}");
    has(&c, &["<text:format-change loext:style-name=\"T", "<text:format-change ro:paragraph-style=\"P", "<dc:creator>Ana</dc:creator><dc:date>2026-01-02T03:04:05</dc:date>"]);
    let d = part(&d, "word/document.xml");
    has(&d, &[ANA, "<w:rPr></w:rPr></w:rPrChange></w:rPr><w:t xml:space=\"preserve\">one two</w:t>", "<w:i/><w:iCs/></w:rPr></w:rPrChange></w:rPr><w:t xml:space=\"preserve\">three</w:t>"]);
    has(&d, &["<w:jc w:val=\"center\"/>", "<w:pPr><w:pStyle w:val=\"Q", "<w:jc w:val=\"right\"/></w:pPr></w:pPrChange></w:pPr>"]);
    // In a deletion there is no place for it, and a field is not cut in the middle.
    let (_, d, w) = body(&format!(r#"<w:p><w:del w:id="3" {ANA}><w:r><w:rPr><w:b/><w:rPrChange w:id="1" {ANA}><w:rPr/></w:rPrChange></w:rPr><w:delText>gone</w:delText></w:r></w:del></w:p>"#));
    assert!(d.contains("<w:delText") && !d.contains("rPrChange") && w.len() == 1, "{w:?}");
    // Those of a mark, a table or a section are told.
    for x in [format!("<w:p><w:pPr><w:rPr><w:b/><w:rPrChange {ANA}/></w:rPr></w:pPr></w:p>"), format!("<w:tbl><w:tblPr><w:tblPrChange {ANA}/></w:tblPr>{CELLS}</w:tbl><w:p/>"), format!("<w:p/><w:sectPr><w:sectPrChange {ANA}/></w:sectPr>")] {
        assert_eq!(body(&x).2, [super::docx_read::FORMAT_CHANGES], "{x}");
    }
    let (_, _, w) = body(&format!(r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText> PAGE </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{}<w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#, r("<w:b/>", "", "1")));
    assert_eq!(w, [super::docx_read::FORMAT_CHANGES]);
}
/// LibreOffice loses the changes inside another one: what is deleted would be there again.
#[test]
fn a_change_of_format_of_a_paragraph_with_other_changes() {
    let r = |t: &str| format!(r#"<w:r><w:t xml:space="preserve">{t}</w:t></w:r>"#);
    let gone = format!(r#"<w:del w:id="3" {ANA}><w:r><w:delText>gone</w:delText></w:r></w:del>"#);
    let changed = format!(r#"<w:pPr><w:jc w:val="center"/><w:pPrChange w:id="2" {ANA}><w:pPr/></w:pPrChange></w:pPr>"#);
    for (b, start) in [(format!("<w:p>{changed}{}{gone}{}</w:p>", r("one "), r(" two")), "one <text:change-end"), (format!("<w:p>{changed}{gone}{}</w:p>", r("two")), "<text:change-end")] {
        let (c, d, w) = body(&b);
        assert!(w.is_empty(), "{w:?}");
        let (end, other) = (c.find("<text:change-end").unwrap(), c.find("<text:change text:").unwrap());
        assert!(end < other && c.contains(start), "{c}");
        has(&d, &["<w:jc w:val=\"center\"/>", "<w:pPrChange", "<w:delText"]);
    }
}
/// LibreOffice does not say what the format was if there was none, and a change may go over several
/// paragraphs.
#[test]
fn changes_of_format_of_other_programs() {
    let odt = from_docx(&docx("<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>one</w:t></w:r></w:p><w:p><w:r><w:t>two</w:t></w:r></w:p>", "", "", "", "")).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(odt).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    let info = "<office:change-info><dc:creator>Eva</dc:creator><dc:date>2026-01-02T03:04:05</dc:date></office:change-info>";
    let i = c.find("<office:text>").unwrap() + 13;
    let (k, e) = (c.find("one").unwrap(), c.rfind("two").unwrap());
    let c = format!("{}<text:tracked-changes><text:changed-region text:id=\"a\"><text:format-change>{info}</text:format-change></text:changed-region></text:tracked-changes>{}<text:change-start text:change-id=\"a\"/>{}two<text:change-end text:change-id=\"a\"/>{}", &c[..i], &c[i..k], &c[k..e], &c[e + 3..]);
    q.set("content.xml", c.into_bytes());
    let d = part(&to_docx(&q.write().unwrap()).unwrap().bytes, "word/document.xml");
    assert_eq!(d.matches("<w:rPrChange").count(), 2, "{d}");
    has(&d, &["w:author=\"Eva\"", "<w:b/>", "<w:rPr></w:rPr></w:rPrChange></w:rPr><w:t xml:space=\"preserve\">one</w:t>"]);
    assert_eq!(d.matches("<w:rPr></w:rPr></w:rPrChange>").count(), 2, "{d}");
}
const CELLS: &str = "<w:tblGrid><w:gridCol w:w=\"1500\"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>cell</w:t></w:r></w:p></w:tc></w:tr>";
#[test]
fn tables_with_text_around_and_spaced_cells() {
    let place = r#"<w:tblpPr w:leftFromText="141" w:rightFromText="141" w:vertAnchor="text" w:horzAnchor="margin" w:tblpX="4000" w:tblpY="200"/>"#;
    // As much to the left as the margin of a cell: what is written is not from before Word 2013.
    let now = &place.replace("4000", "3892")[..];
    let t = |p: &str| format!("<w:tbl><w:tblPr>{p}</w:tblPr>{CELLS}</w:tbl>");
    let p = "<w:p><w:r><w:t>around</w:t></w:r></w:p>";
    let (c, d, w) = body(&format!("<w:p/>{}{p}{}{p}", t(&format!(r#"{place}<w:tblW w:w="2500" w:type="pct"/>"#)), t(r#"<w:tblW w:w="1500" w:type="dxa"/><w:jc w:val="left"/><w:tblCellSpacing w:w="60" w:type="dxa"/>"#)));
    assert!(w.is_empty(), "{w:?}");
    has(&c, &["loext:may-break-between-pages=\"true\"><draw:text-box fo:min-height=\"0pt\"><table:table", "</draw:frame>around</text:p>", "ro:cell-spacing=\"3pt\""]);
    has(&d, &[now, "w:w=\"2500\" w:type=\"pct\"", "<w:jc w:val=\"left\"/><w:tblCellSpacing w:w=\"60\" w:type=\"dxa\"/>"]);
    assert!(d.find("cell").unwrap() < d.find("around").unwrap() && d.matches("<w:p>").count() == 5, "{d}");
    // With nothing to hang from it stays where it was, and it is said.
    let (c, d, w) = body(&(t(place) + &t("") + "<w:p/>"));
    assert!(!c.contains("draw:frame") && d.contains(now));
    assert_eq!(w, [super::floating_tables::IN_PLACE]);
    // The frame that LibreOffice makes for one, which only says where it is.
    let mut q = ooxml::Package::from_bytes(from_docx(&docx(&format!("{}{p}", t(place)), "", "", "", "")).unwrap().bytes).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    let (a, z) = c.split_once(" ro:float=\"").unwrap();
    let c = format!("{a}{}", z.split_once('"').unwrap().1);
    let again = |c: String, q: &mut ooxml::Package| {
        q.set("content.xml", c.into_bytes());
        part(&to_docx(&q.write().unwrap()).unwrap().bytes, "word/document.xml")
    };
    let d = again(c.clone(), &mut q);
    has(&d, &[now, "around"]);
    assert!(!d.contains("wps:txbx"));
    // With a border it is a box that holds a table.
    let d = again(c.replacen("fo:border=\"none\"", "fo:border=\"1pt solid #000000\"", 1), &mut q);
    assert!(d.contains("wps:txbx") && !d.contains("tblpPr"), "{d}");
    // What Word takes when it is not said.
    let c = body(&format!("{}{p}", t("<w:tblpPr w:tblpX=\"400\"/>"))).0;
    has(&c, &["style:horizontal-rel=\"paragraph\"", "style:vertical-rel=\"page-content\""]);
    // Whether it may be over others.
    let c = body(&format!("{}{p}", t(&format!("{place}<w:tblOverlap w:val=\"never\"/>"))));
    has(&c.0, &["loext:allow-overlap=\"false\""]);
    has(&c.1, &["<w:tblOverlap w:val=\"never\"/>"]);
    assert!(!d.contains("tblOverlap"));
    // An RTF says it in each row, with the place of the letters.
    let r = to_rtf(&docx(&format!("{}{p}", t(&format!("{}<w:tblOverlap w:val=\"never\"/>", place.replace("4000", "-400")))), "", "", "", ""), &mut |_, _| None).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    has(&String::from_utf8_lossy(&r.bytes), &["\\trowd\\tdfrmtxtLeft141\\tdfrmtxtRight141\\tpvpara\\tphmrg\\tposx-400\\tposnegx-400\\tposy200\\tabsnoovrlp1"]);
    // As far as there is, though the margin of its cells is still to be added.
    let far = floating_tables::Float::from_odf("tblpX:2147483647").unwrap().0;
    has(&far.rtf(5.4), &["\\tposx2147483647"]);
    // In a list and in a cell.
    let item = |t: &str| format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#);
    let b = item("a") + &t(place) + &item("b") + &format!("<w:tbl><w:tblGrid><w:gridCol w:w=\"5000\"/></w:tblGrid><w:tr><w:tc>{}<w:p/></w:tc></w:tr></w:tbl><w:p/>", t(place));
    let (c, d, w) = round(&docx(&b, "", "", LIST, ""));
    assert!(w.is_empty() && c.matches("ro:float").count() == 2);
    assert_eq!(part(&d, "word/document.xml").matches(now).count(), 2);
    assert!(floating_tables::Float::from_odf("tblpX:2147483647").unwrap().0.rtf(72.).contains("2147483647"));
    assert!(floating_tables::Float::from_odf("tblpX:1\"/><x> tblpY:9 percent:NaN").is_some_and(|f| f.0.word() == "<w:tblpPr w:tblpY=\"9\"/>" && f.1.is_none()));
}
/// Word makes the columns even only when something goes on after them on the same page.
#[test]
fn columns_of_the_last_section() {
    let one = r#"<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:pPr><w:sectPr><w:cols w:num="1"/></w:sectPr></w:pPr></w:p>"#;
    let two = |n: u8| format!(r#"<w:sectPr><w:type w:val="continuous"/><w:cols w:num="{n}" w:space="700"/></w:sectPr>"#);
    let p = "<w:p><w:r><w:t>two</w:t></w:r></w:p>";
    let (c, d, _) = body(&format!("{one}{p}{}", two(2)));
    has(&c, &["text:dont-balance-text-columns=\"true\""]);
    assert_eq!(d.matches("<w:sectPr").count(), 2, "{d}");
    let (c, d, _) = body(&format!("{one}{p}<w:p><w:pPr>{}</w:pPr></w:p>{p}{}", two(2), two(1)));
    has(&c, &["text:dont-balance-text-columns=\"false\""]);
    assert_eq!(d.matches("<w:sectPr").count(), 3, "{d}");
}

/// A table kept on one page and with the next paragraph: in Word, in the paragraphs of each row.
#[test]
fn tables_that_stay_together() {
    let row = |keep: bool| format!("<w:tr><w:tc><w:p>{}<w:r><w:t>x</w:t></w:r></w:p></w:tc></w:tr>", if keep { "<w:pPr><w:keepNext/></w:pPr>" } else { "" });
    let t = |v: [bool; 3]| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"1500\"/></w:tblGrid>{}</w:tbl><w:p/>", v.map(row).concat());
    for (v, whole, next) in [([true, true, false], true, false), ([true, true, true], true, true), ([false, false, true], false, true), ([true, false, false], false, false)] {
        let (c, d, _) = body(&t(v));
        assert_eq!((c.contains("style:may-break-between-rows=\"false\""), c.contains("<style:table-properties") && c.split("<style:table-properties").nth(1).unwrap().split('>').next().unwrap().contains("fo:keep-with-next=\"always\"")), (whole, next), "{c}");
        assert_eq!(d.matches("<w:keepNext/>").count(), v.iter().filter(|k| **k).count(), "{d}");
    }
}

/// The last paragraph with the section in it, and nothing after it: there is no other paragraph.
#[test]
fn a_section_that_ends_the_document() {
    let last = |after: &str| body(&format!("<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:pPr><w:sectPr><w:pgSz w:w=\"8000\" w:h=\"9000\"/></w:sectPr></w:pPr><w:r><w:t>two</w:t></w:r></w:p>{after}"));
    for after in ["", "<w:sectPr/>"] {
        let (_, d, _) = last(after);
        assert!(d.contains("w:w=\"8000\""), "{d}");
        // With the settings of one more section, that one has its paragraph.
        assert!(d.contains("two") && d.matches("<w:p>").count() + d.matches("<w:p ").count() == if after.is_empty() { 2 } else { 3 }, "{d}");
    }
}

/// What was changed of the format of deleted text has no place in ODF: it is said, and only then.
#[test]
fn a_change_of_format_in_deleted_text_is_said() {
    let who = "w:id=\"1\" w:author=\"Ana\" w:date=\"2026-01-02T03:04:05Z\"";
    let format = format!("<w:rPr><w:b/><w:rPrChange {who}><w:rPr/></w:rPrChange></w:rPr>");
    let said = |b: &str| {
        let (c, _, w) = body(b);
        (c.matches("<text:format-change").count(), w.iter().any(|w| w.contains("cambios de formato")))
    };
    let del = |pr: &str| format!("<w:del {who}><w:r>{pr}<w:delText>gone</w:delText></w:r></w:del>");
    assert_eq!(said(&format!("<w:p><w:r>{format}<w:t>one</w:t></w:r>{}</w:p>", del(""))), (1, false));
    assert_eq!(said(&format!("<w:p><w:r><w:t>one</w:t></w:r>{}</w:p>", del(&format))), (0, true));
    let before = format!("<w:pPrChange {who}><w:pPr/></w:pPrChange>");
    let deleted = format!("<w:rPr><w:del {who}/></w:rPr>");
    let two = |a: &str, b: &str| format!("<w:p><w:pPr><w:jc w:val=\"center\"/>{a}</w:pPr><w:r><w:t>one</w:t></w:r></w:p><w:p><w:pPr><w:jc w:val=\"center\"/>{b}</w:pPr><w:r><w:t>two</w:t></w:r></w:p>");
    assert_eq!(said(&two(&before, &before)), (2, false));
    assert_eq!(said(&two(&(deleted.clone() + &before), "")), (1, false));
    // It is one paragraph there: the change of the first one is the one that is told.
    assert_eq!(said(&two(&deleted, &before)), (0, true));
    assert_eq!(said(&two(&(deleted.clone() + &before), &before)), (1, false));
    let table = |row: &str| format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"900\"/></w:tblGrid><w:tr>{row}<w:tc>{}</w:tc></w:tr></w:tbl><w:p/>", format_args!("<w:p><w:r>{format}<w:t>one</w:t></w:r></w:p>"));
    assert_eq!(said(&table("")), (1, false));
    assert!(said(&table(&format!("<w:trPr><w:del {who}/></w:trPr>"))).1);
}

/// The list a paragraph had before a tracked change, also when the rest of it comes later.
#[test]
fn a_tracked_change_of_list() {
    let num = |n: u32, l: u32| format!("<w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"{n}\"/></w:numPr>");
    let was = |p: &str| format!("<w:pPrChange w:id=\"2\" {ANA}><w:pPr>{p}</w:pPr></w:pPrChange>");
    let p = |pr: &str| format!("<w:p><w:pPr>{pr}</w:pPr><w:r><w:t>a</w:t></w:r></w:p>");
    for (now, before) in [(num(1, 0), String::new()), (String::new(), num(1, 0)), (num(1, 0), num(2, 0)), (num(1, 1), num(1, 0)), (num(1, 0), num(1, 0))] {
        for around in [(String::new(), num(1, 0)), (num(1, 0), String::new()), (num(1, 0), num(1, 0)), (String::new(), String::new())] {
            let b = p(&around.0) + &p(&(now.clone() + &was(&before))) + &p(&around.1);
            let two = LIST.replace("<w:num ", &(LIST[..LIST.find("<w:num ").unwrap()].replace("Id=\"0\"", "Id=\"5\"") + "<w:num w:numId=\"2\"><w:abstractNumId w:val=\"5\"/></w:num><w:num "));
            let (_, d, w) = round(&docx(&b, "", "", &two, ""));
            let d = part(&d, "word/document.xml");
            assert!(w.is_empty(), "{w:?}");
            // What the list of each one is, by order.
            let ids = |d: &str| {
                let mut seen = vec![];
                let end = d.find("<w:sectPr").unwrap_or(d.len());
                let of = |x: &str, seen: &mut Vec<String>| match x.split_once("<w:ilvl w:val=\"") {
                    Some((_, l)) => {
                        let n = l.split("w:numId w:val=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
                        let k = seen.iter().position(|s| *s == n).unwrap_or_else(|| {
                            seen.push(n);
                            seen.len() - 1
                        });
                        format!("{}/{k}", &l[..1])
                    }
                    None => "-".into(),
                };
                d[..end].split("<w:p>").skip(1).map(|x| { let (a, b) = x.split_once("<w:pPrChange").unwrap_or((x, "")); (of(a, &mut seen), of(b, &mut seen)) }).collect::<Vec<_>>()
            };
            assert_eq!(ids(&d), ids(&b), "{now} {before} {around:?}\n{d}");
        }
    }
}

/// Without margins Word leaves an inch: the text starts in the same place in the ODT.
#[test]
fn a_page_that_does_not_say_its_margins() {
    for sect in ["", "<w:sectPr/>", r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr>"#] {
        let b = docx(&format!("<w:p><w:r><w:t>x</w:t></w:r></w:p>{sect}"), "", "", "", "");
        let o = from_docx(&b).unwrap();
        has(&part(&o.bytes, "styles.xml"), &[r#"fo:page-width="595.3pt""#, r#"fo:margin-top="72pt" fo:margin-bottom="72pt" fo:margin-left="72pt" fo:margin-right="72pt""#]);
        let x = part(&to_docx(&o.bytes).unwrap().bytes, "word/document.xml");
        has(&x, &[r#"w:top="1440" w:right="1440" w:bottom="1440" w:left="1440""#]);
    }
}

/// The line to fill in of a form: it came back without its underline.
#[test]
fn an_underlined_tab_stays_underlined() {
    let x = docx("<w:p><w:r><w:t>Name</w:t></w:r><w:r><w:rPr><w:u w:val=\"single\"/></w:rPr><w:tab/><w:tab/></w:r><w:r><w:tab/><w:t>End</w:t></w:r></w:p>", "", "", "", "");
    let odt = super::from_docx(&x).unwrap().bytes;
    let back = super::to_docx(&odt).unwrap().bytes;
    let mut q = ooxml::Package::from_bytes(back).unwrap();
    let doc = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
    let lined: usize = doc.split("<w:r>").filter(|r| r.contains("<w:u ")).map(|r| r.matches("<w:tab/>").count()).sum();
    assert_eq!((lined, doc.matches("<w:tab/>").count()), (2, 3), "{doc}");
}

/// LibreOffice leaves a heading without its number if its format does not say the list it is in.
#[test]
fn a_heading_in_a_list_says_which_one() {
    let item = |t: &str, more: &str| format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr>{more}</w:pPr><w:r><w:t>{t}</w:t></w:r></w:p>"#);
    let body = [item("a", ""), item("b", "<w:outlineLvl w:val=\"1\"/>"), item("c", "")].concat();
    let b = docx(&body, "", "", LIST, "");
    let (content, back, _) = round(&b);
    let name = content.split("<text:h text:style-name=\"").nth(1).unwrap().split('"').next().unwrap();
    let list = content.split("<text:list ").nth(1).unwrap().split("text:style-name=\"").nth(1).unwrap().split('"').next().unwrap();
    let style = content.split(&format!("style:name=\"{name}\"")).nth(1).unwrap().split('>').next().unwrap();
    assert!(style.contains(&format!("style:list-style-name=\"{list}\"")), "{content}");
    // It is still the same list.
    assert_eq!(content.matches("<text:list ").count(), 1);
    let marks = |b: Vec<u8>| {
        let e = document::edit::Editor::new(b).unwrap();
        let mut v = vec![];
        document::paragraphs(&e.doc.sections[0].blocks, &mut |p| v.push(p.mark.as_ref().map(|m| m.text.to_string())));
        v
    };
    assert_eq!(marks(back), marks(b));
}

/// A field that is locked says what it said, also where ODF has one like it, which would be counted again.
#[test]
fn fields_that_are_locked_stay_locked() {
    for i in ["DATE \\@ &quot;d/M/yyyy&quot;", "TIME", "PAGE", "SEQ Figure \\* ARABIC", "AUTHOR", "REF m \\h", "PAGEREF m \\h", "FILENAME", "MERGEFIELD a", "SECTIONPAGES", "=1+1"] {
        let old = format!("<w:p><w:r><w:fldChar w:fldCharType=\"begin\" w:fldLock=\"1\"/></w:r><w:r><w:instrText> {i} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>7</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>");
        let new = format!("<w:p><w:fldSimple w:instr=\" {i} \" w:fldLock=\"1\"><w:r><w:t>7</w:t></w:r></w:fldSimple></w:p>");
        for (body, locked) in [(old.clone(), 1), (new, 1), (old.replace(" w:fldLock=\"1\"", ""), 0)] {
            let x = docx(&body, "", "", "", "");
            let (content, back, _) = round(&x);
            let doc = String::from_utf8(ooxml::Package::from_bytes(back).unwrap().part("word/document.xml").unwrap()).unwrap();
            assert_eq!(doc.matches("w:fldLock=\"1\"").count(), locked, "{doc}");
            assert!(doc.contains(i) && doc.matches(">7<").count() == 1 && doc.matches("\"begin\"").count() + doc.matches("<w:fldSimple").count() == 1, "{doc}");
            assert_eq!(content.matches("ro:locked").count(), locked, "{content}");
            assert!(locked == 0 || i.starts_with("SEQ") || content.contains("<field:fieldmark-separator/>7<field:fieldmark-end/>"), "{content}");
        }
    }
}

/// And so is an index, that has its own place in an ODT.
#[test]
fn an_index_that_is_locked_stays_locked() {
    for (i, lock) in [("TOC \\o &quot;1-3&quot; \\h", true), ("TOC \\o &quot;1-3&quot; \\h", false), ("INDEX \\c &quot;1&quot;", true), ("BIBLIOGRAPHY", true)] {
        let said = if lock { " w:fldLock=\"1\"" } else { "" };
        for body in [
            format!("<w:p><w:r><w:fldChar w:fldCharType=\"begin\"{said}/></w:r><w:r><w:instrText> {i} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>One</w:t></w:r></w:p><w:p><w:r><w:t>Two</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p><w:p/>"),
            format!("<w:p><w:r><w:fldChar w:fldCharType=\"begin\"{said}/></w:r><w:r><w:instrText> {i} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>One</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p><w:p/>"),
        ] {
            let x = docx(&body, "", "", "", "");
            let (content, back, _) = round(&x);
            let doc = String::from_utf8(ooxml::Package::from_bytes(back).unwrap().part("word/document.xml").unwrap()).unwrap();
            assert_eq!((doc.matches("w:fldLock=\"1\"").count(), content.matches(" ro:locked=\"true\"").count()), (lock as usize, lock as usize), "{i} {doc} {content}");
            let rtf = String::from_utf8(super::to_rtf(&x, &mut |_, _| None).unwrap().bytes).unwrap();
            assert_eq!(rtf.matches("\\field\\fldlock").count(), lock as usize, "{rtf}");
        }
    }
}
