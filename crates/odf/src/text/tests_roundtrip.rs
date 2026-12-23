//! From DOCX to ODT and back: what each format says in its own way has to be the same at the end.
use super::*;

const NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:v="urn:schemas-microsoft-com:vml""#;

/// A DOCX with these parts: the contents of `w:body`, `w:styles`, `w:settings`, `w:numbering` and
/// `cp:coreProperties`.
fn docx(body: &str, styles: &str, settings: &str, numbering: &str, core: &str) -> Vec<u8> {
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
fn body(b: &str) -> (String, String, Vec<String>) {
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
    assert_eq!(c.matches("table:formula").count(), 1);
    assert_eq!(w.len(), 1, "{w:?}");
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
    // One that has no equal is said, once.
    let (_, _, w) = body(&(f("ADVANCE \\u 6") + &f("LISTNUM")));
    assert_eq!(w.len(), 1, "{w:?}");
    // A chain of names of the same field is not followed.
    body(&f(&"INFO ".repeat(20_000)));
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

#[test]
fn a_turned_picture_with_its_line_and_an_old_box() {
    let autos = r##"<style:style style:name="f" style:family="graphic"><style:graphic-properties fo:border="2pt solid #c00000" style:mirror="horizontal"/></style:style>"##;
    let b = r#"<text:p><draw:frame text:anchor-type="paragraph" draw:style-name="f" svg:width="4cm" svg:height="2cm" draw:transform="rotate (-0.5235987755982988) translate (3cm 1cm)"><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>"#;
    let d = to_docx(&super::tests::odt("", autos, b, "")).unwrap().bytes;
    has(&part(&d, "word/document.xml"), &["rot=\"1800000\" flipH=\"1\"", "<a:ln w=\"25400\"", "C00000"]);
    let old = r##"<w:p><w:r><w:pict><v:rect style="width:120pt;height:40pt" fillcolor="#fc0" strokecolor="#003366 [1]"><v:textbox><w:txbxContent><w:p><w:r><w:t>Old</w:t></w:r></w:p></w:txbxContent></v:textbox></v:rect></w:pict></w:r></w:p>"##;
    has(&body(old).0, &["#FFCC00", "#003366", "Old"]);
}

#[test]
fn old_form_fields_keep_what_they_ask() {
    let b = r#"<w:p><w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="F"/><w:helpText w:type="text" w:val="Your &quot;name&quot;"/><w:textInput><w:default w:val="Ana"/><w:maxLength w:val="10"/></w:textInput></w:ffData></w:fldChar></w:r><w:r><w:instrText> FORMTEXT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>Eva</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#;
    let (c, d, _) = body(b);
    has(&c, &["field:name=\"Content\" field:value=\"Ana\"", "field:name=\"MaxLength\" field:value=\"10\""]);
    has(&d, &["<w:default w:val=\"Ana\"/><w:maxLength w:val=\"10\"/>", "Your &quot;name&quot;", "Eva"]);
}

#[test]
fn what_is_left_out_is_said() {
    let b = r#"<w:p><w:r><w:rPr><w:b/><w:rPrChange w:id="1" w:author="A"><w:rPr/></w:rPrChange></w:rPr><w:t>x</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblpPr w:vertAnchor="text"/></w:tblPr><w:tblGrid><w:gridCol w:w="900"/></w:tblGrid><w:tr><w:tc><w:p/></w:tc></w:tr></w:tbl><w:p/>"#;
    assert_eq!(body(b).2.len(), 2);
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
