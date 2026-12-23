//! From XLSX to ODS and back: what each format says in its own way has to be the same at the end.
use super::{from_xlsx, to_xlsx};
use ooxml::Package;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// An XLSX of one sheet: the inside of `styleSheet`, of `worksheet` and of `cp:coreProperties`.
fn xlsx(styles: &str, sheet: &str, core: &str) -> Vec<u8> {
    let x = |s: String| format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>{s}");
    let main = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";
    let rels = |r: String| x(format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{r}</Relationships>"));
    let parts = [
        ("[Content_Types].xml", x("<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/></Types>".into())),
        ("_rels/.rels", rels(format!("<Relationship Id=\"rId1\" Type=\"{REL}/officeDocument\" Target=\"xl/workbook.xml\"/>"))),
        ("xl/workbook.xml", x(format!("<workbook {main} xmlns:r=\"{REL}\"><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"))),
        ("xl/_rels/workbook.xml.rels", rels(format!("<Relationship Id=\"rId1\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{REL}/styles\" Target=\"styles.xml\"/>"))),
        ("xl/styles.xml", x(format!("<styleSheet {main}>{styles}</styleSheet>"))),
        ("xl/worksheets/sheet1.xml", x(format!("<worksheet {main} xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" xmlns:xm=\"http://schemas.microsoft.com/office/excel/2006/main\">{sheet}</worksheet>"))),
        ("docProps/core.xml", x(format!("<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\">{core}</cp:coreProperties>"))),
    ];
    Package::new(&parts.each_ref().map(|(n, x)| (*n, x.as_str()))).write().unwrap()
}
fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
/// The ODS, the XLSX that comes back and what was said.
fn round(b: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<String>) {
    let ods = from_xlsx(b).unwrap();
    testdir::package::check("the ODS", &ods.bytes);
    let back = to_xlsx(&ods.bytes).unwrap();
    testdir::package::check("the XLSX", &back.bytes);
    (ods.bytes, back.bytes, ods.warnings)
}
fn sheet(x: &str) -> (Vec<u8>, String, Vec<String>) {
    let (o, b, w) = round(&xlsx("", x, ""));
    (o, part(&b, "xl/worksheets/sheet1.xml"), w)
}
#[track_caller]
fn has(s: &str, all: &[&str]) {
    for x in all {
        assert!(s.contains(x), "without {x}:\n{s}");
    }
}

#[test]
fn margins_without_a_header_are_those_of_the_sheet() {
    let m = |more: &str| sheet(&format!("<sheetData/><pageMargins left=\"0.5\" right=\"0.5\" top=\"1\" bottom=\"1.5\" header=\"0.25\" footer=\"0.5\"/>{more}")).1;
    has(&m(""), &["top=\"1\" bottom=\"1.5\" header=\"0.3\" footer=\"0.3\""]);
    has(&m("<headerFooter><oddHeader>&amp;CH</oddHeader></headerFooter>"), &["top=\"1\" bottom=\"1.5\" header=\"0.25\" footer=\"0.3\""]);
}

#[test]
fn headers_keep_their_letters() {
    let t = "&amp;L&amp;\"Arial,Bold\"&amp;12&amp;K000000Stock &amp;P&amp;C&amp;U7 &amp;UDraft &amp;&amp; co&amp;R&amp;8&amp;KFF0000&amp;F\nback&amp;Z&amp;F";
    let (o, x, _) = sheet(&format!("<sheetData/><headerFooter><oddHeader>{t}</oddHeader><oddFooter>&amp;Cplain</oddFooter></headerFooter>"));
    has(&x, &["<oddHeader>&amp;L&amp;&quot;Arial,Bold&quot;&amp;12&amp;K000000Stock &amp;P&amp;C&amp;U7 &amp;UDraft &amp;&amp; co&amp;R&amp;8&amp;KFF0000&amp;F&#10;back&amp;Z&amp;F</oddHeader>", "<oddFooter>&amp;Cplain<"]);
    has(&part(&o, "styles.xml"), &["fo:font-family=\"'Arial'\" fo:font-size=\"12pt\" fo:font-weight=\"bold\"", "text:display=\"full\""]);
}

#[test]
fn the_data_of_the_document() {
    let core = "<dc:title>Accounts &amp; more</dc:title><dc:creator>Ana</dc:creator><dc:subject>Money</dc:subject><cp:keywords>a, b</cp:keywords><cp:category>C</cp:category><dcterms:created>2024-01-02T03:04:05Z</dcterms:created>";
    let (o, b, _) = round(&xlsx("", "<sheetData/>", core));
    has(&part(&o, "meta.xml"), &["<dc:title>Accounts &amp; more<", "<meta:initial-creator>Ana<", "<meta:keyword>b<"]);
    let all = ["<dc:title>Accounts &amp; more<", "<dc:creator>Ana<", "<dc:subject>Money<", "<cp:keywords>a, b<", "<cp:category>C<", ">2024-01-02T03:04:05Z<"];
    has(&part(&b, "docProps/core.xml"), &all);
    let flat = "<?xml version=\"1.0\"?><office:document xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:meta><dc:title>Flat</dc:title></office:meta><office:body><office:spreadsheet><table:table table:name=\"S\"/></office:spreadsheet></office:body></office:document>";
    has(&part(&to_xlsx(flat.as_bytes()).unwrap().bytes, "docProps/core.xml"), &["<dc:title>Flat<"]);
}

#[test]
fn hairlines_repeated_text_and_patterns() {
    let styles = "<fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"mediumGray\"><fgColor rgb=\"FF000000\"/><bgColor rgb=\"FFFFFFFF\"/></patternFill></fill></fills>\
        <borders count=\"2\"><border/><border><left style=\"hair\"><color rgb=\"FF112233\"/></left></border></borders><cellXfs count=\"2\"><xf/><xf fillId=\"2\" borderId=\"1\"><alignment horizontal=\"fill\"/></xf></cellXfs>";
    let (_, b, w) = round(&xlsx(styles, "<sheetData><row r=\"1\"><c r=\"A1\" s=\"1\"><v>1</v></c></row></sheetData>", ""));
    has(&part(&b, "xl/styles.xml"), &["<left style=\"hair\"><color rgb=\"FF112233\"/>", "horizontal=\"fill\"", "FF808080"]);
    assert_eq!(w.len(), 1, "{w:?}");
}

#[test]
fn conditional_formats_of_newer_excels() {
    let icons = |set: &str, more: &str| format!("<cfRule type=\"iconSet\" priority=\"1\"><iconSet iconSet=\"{set}\"{more}><cfvo type=\"percent\" val=\"0\"/><cfvo type=\"num\" val=\"3\" gte=\"0\"/><cfvo type=\"num\" val=\"7\"/></iconSet></cfRule>");
    let old = format!("<conditionalFormatting sqref=\"A1:A9\">{}</conditionalFormatting><conditionalFormatting sqref=\"B1:B9\"><cfRule type=\"dataBar\" priority=\"2\"><dataBar showValue=\"0\"><cfvo type=\"min\"/><cfvo type=\"max\"/><color rgb=\"FF00FF00\"/></dataBar></cfRule></conditionalFormatting>", icons("3Flags", " showValue=\"0\" reverse=\"1\""));
    let new = "<extLst><ext uri=\"{78C0D931-6437-407d-A8EE-F0AAD7539E65}\"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type=\"iconSet\" priority=\"3\" id=\"{1}\"><x14:iconSet iconSet=\"3Stars\"><x14:cfvo type=\"percent\"><xm:f>0</xm:f></x14:cfvo><x14:cfvo type=\"num\"><xm:f>4</xm:f></x14:cfvo><x14:cfvo type=\"num\"><xm:f>8</xm:f></x14:cfvo></x14:iconSet></x14:cfRule><xm:sqref>C1:C9</xm:sqref></x14:conditionalFormatting>\
        <x14:conditionalFormatting><x14:cfRule type=\"expression\" priority=\"4\" id=\"{2}\"><xm:f>S!$A$1&gt;2</xm:f><x14:dxf><font><b/><color rgb=\"FFFF0000\"/></font></x14:dxf></x14:cfRule><xm:sqref>D1:D9</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>";
    let (o, x, w) = sheet(&format!("<sheetData/>{old}{new}"));
    has(&x, &["<iconSet iconSet=\"3Flags\" showValue=\"0\" reverse=\"1\">", "<cfvo type=\"num\" val=\"3\" gte=\"0\"/>", "<dataBar showValue=\"0\">", "<x14:iconSet iconSet=\"3Stars\"><x14:cfvo type=\"percent\"><xm:f>0</xm:f>", "<xm:sqref>C1:C9</xm:sqref>", "sqref=\"D1:D9\"", "A$1&gt;2</formula>"]);
    has(&part(&o, "styles.xml"), &["fo:font-weight=\"bold\" fo:color=\"#ff0000\""]);
    assert!(w.is_empty(), "{w:?}");
}

/// The codes of `styles.xml` after going to ODS and back.
fn codes(all: &[&str]) -> Vec<String> {
    use ooxml::tree::escape;
    let f: String = all.iter().enumerate().map(|(i, c)| format!("<numFmt numFmtId=\"{}\" formatCode=\"{}\"/>", 200 + i, escape(c))).collect();
    let xf: String = (0..all.len()).map(|i| format!("<xf numFmtId=\"{}\" applyNumberFormat=\"1\"/>", 200 + i)).collect();
    let cells: String = (0..all.len()).map(|i| format!("<row r=\"{0}\"><c r=\"A{0}\" s=\"{1}\"><v>1</v></c></row>", i + 1, i + 1)).collect();
    let (_, b, _) = round(&xlsx(&format!("<numFmts>{f}</numFmts><cellXfs><xf numFmtId=\"0\"/>{xf}</cellXfs>"), &format!("<sheetData>{cells}</sheetData>"), ""));
    let mut q = Package::from_bytes(b).unwrap();
    let st = q.xml("xl/styles.xml").unwrap();
    let sh = q.xml("xl/worksheets/sheet1.xml").unwrap();
    let xfs: Vec<_> = st.child("cellXfs").unwrap().all_items("xf").collect();
    let formats = st.child("numFmts").unwrap();
    let rows: Vec<_> = sh.child("sheetData").unwrap().all_items("row").collect();
    rows.iter()
        .map(|r| {
            let id = xfs[r.child("c").unwrap().num::<usize>("s").unwrap_or(0)].attr("numFmtId").unwrap();
            formats.all_items("numFmt").find(|f| f.attr("numFmtId") == Some(id)).map_or("General", |f| f.attr("formatCode").unwrap()).to_string()
        })
        .collect()
}

#[test]
fn sections_with_nothing_stay_so() {
    // A hidden value must not come out.
    let all = [";;;", "0;-0;;@", "0;;", "[Blue]0;[Red]-0;;", "[Red]General;General", "[mm]:ss", "[ss]", "##0.0E+0", "0.00E-00", "[$-C0A]d mmmm yyyy"];
    assert_eq!(codes(&all), all);
    assert_eq!(codes(&["[Red]", "[$-es-ES]mmmm"]), ["[Red]General", "[$-C0A]mmmm"]);
}

#[test]
fn a_validation_with_only_a_message_and_lists_with_any_text() {
    let (_, x, w) = sheet(
        "<sheetData/><dataValidations count=\"2\"><dataValidation allowBlank=\"1\" showInputMessage=\"1\" prompt=\"Note\" sqref=\"A1\"/>\
         <dataValidation type=\"list\" allowBlank=\"1\" sqref=\"A2\"><formula1>\"salt and pepper,one;two\"</formula1></dataValidation></dataValidations>",
    );
    assert!(w.is_empty(), "{w:?}");
    has(&x, &["type=\"none\"", "prompt=\"Note\"", "<formula1>&quot;salt and pepper,one;two&quot;</formula1>"]);
}

#[test]
fn links_protection_and_totals() {
    let (o, x, w) = sheet(
        "<sheetPr><outlinePr summaryBelow=\"0\" summaryRight=\"0\"/></sheetPr><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><r><rPr><b/></rPr><t>a</t></r><r><t>b</t></r></is></c></row></sheetData>\
         <sheetProtection sheet=\"1\" objects=\"1\" scenarios=\"1\" sort=\"0\" autoFilter=\"0\" pivotTables=\"0\" formatCells=\"0\"/>\
         <protectedRanges><protectedRange sqref=\"A1\" name=\"Mine\"/></protectedRanges>\
         <hyperlinks><hyperlink ref=\"A1\" location=\"S!B2\" tooltip=\"Go &amp; see\"/></hyperlinks>",
    );
    has(&x, &["<outlinePr summaryBelow=\"0\" summaryRight=\"0\"/>", "tooltip=\"Go &amp; see\"", " sort=\"0\"", "autoFilter=\"0\"", "pivotTables=\"0\"", "formatCells=\"0\""]);
    has(&part(&o, "content.xml"), &["office:title=\"Go &amp; see\"", "loext:use-autofilter=\"true\""]);
    assert_eq!(w, ["Los rangos con permiso de una hoja protegida no se guardan en ODS."]);
}

#[test]
fn an_average_with_deviations_is_a_formula_only_in_odf() {
    let rule = |r: &str| sheet(&format!("<sheetData/><conditionalFormatting sqref=\"{r}\"><cfRule type=\"aboveAverage\" priority=\"1\" aboveAverage=\"0\" stdDev=\"2\"/></conditionalFormatting>"));
    let (o, x, _) = rule("B2:B9");
    has(&part(&o, "content.xml"), &["formula-is(AND(ISNUMBER([.B2]);[.B2]&lt;AVERAGE([.$B$2:.$B$9])-2*STDEVP([.$B$2:.$B$9])))"]);
    has(&x, &["type=\"aboveAverage\" aboveAverage=\"0\" stdDev=\"2\""]);
    has(&rule("C3 E5:F6").1, &["sqref=\"C3 E5:F6\"", "stdDev=\"2\""]);
}

#[test]
fn printed_titles_among_groups_and_names() {
    let b = xlsx("", "<cols><col min=\"2\" max=\"3\" width=\"9\" outlineLevel=\"1\"/></cols><sheetData/>", "");
    let mut q = Package::from_bytes(b).unwrap();
    let w = String::from_utf8(q.part("xl/workbook.xml").unwrap().to_vec()).unwrap().replace(
        "</sheets>",
        "</sheets><definedNames><definedName name=\"_xlnm.Print_Titles\" localSheetId=\"0\">(S!$1:$2,S!$A:$C)</definedName><definedName name=\"Hers\" comment=\"Not for all\" hidden=\"1\">S!$B$2</definedName><definedName name=\"Tax\" hidden=\"1\">0.21</definedName></definedNames>",
    );
    q.set("xl/workbook.xml", w.into_bytes());
    let (_, x, _) = round(&q.write().unwrap());
    has(&part(&x, "xl/workbook.xml"), &["localSheetId=\"0\">S!$1:$2,S!$A:$C<", "name=\"Hers\" comment=\"Not for all\" hidden=\"1\">", "name=\"Tax\" hidden=\"1\">"]);
}

/// What a file of a few KB can ask for grows with it, not with its square.
#[test]
fn many_looks_patterns_and_rules() {
    let t = testdir::CpuTimer::start();
    let header: String = (0..100_000).map(|i| format!("&amp;{}&amp;K{:06X}a", 1 + i % 400, i)).collect();
    let rules: String = (0..30_000).map(|i| format!("<x14:cfRule type=\"expression\" priority=\"{i}\"><xm:f>A1</xm:f><x14:dxf><font><b/></font></x14:dxf></x14:cfRule>")).collect();
    let rules = format!("<extLst><ext><x14:conditionalFormattings><x14:conditionalFormatting>{rules}<xm:sqref>A1</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>");
    let styles = format!("<fills>{}</fills><cellXfs>{}</cellXfs>", "<fill><patternFill patternType=\"darkGrid\"/></fill>".repeat(50_000), "<xf fillId=\"99999\"/>".repeat(50_000));
    from_xlsx(&xlsx(&styles, &format!("<sheetData/><headerFooter><oddHeader>{header}</oddHeader></headerFooter>{rules}"), "")).unwrap();
    assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
}

#[test]
fn shapes_mirrored_and_turned() {
    let shape = |f: &str| {
        let sp = format!(
            "<xdr:wsDr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\"><xdr:oneCellAnchor><xdr:from><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>5</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"1270000\" cy=\"635000\"/><xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"2\" name=\"s\"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm{f}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rightArrow\"><a:avLst/></a:prstGeom></xdr:spPr></xdr:sp><xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>"
        );
        let mut q = Package::from_bytes(xlsx("", "<sheetData/><drawing xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"rId1\"/>", "")).unwrap();
        q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/drawing\" Target=\"../drawings/drawing1.xml\"/></Relationships>").into_bytes());
        q.set("xl/drawings/drawing1.xml", sp.into_bytes());
        let (o, x, _) = round(&q.write().unwrap());
        (part(&o, "content.xml"), part(&x, "xl/drawings/drawing1.xml"))
    };
    // LibreOffice mirrors what is already turned: with one flip the turn goes the other way.
    for (f, sign) in [(" rot=\"1800000\"", "rotate (-0.52"), (" rot=\"1800000\" flipH=\"1\"", "rotate (-5.75"), (" rot=\"1800000\" flipV=\"1\"", "rotate (-5.75"), (" rot=\"1800000\" flipH=\"1\" flipV=\"1\"", "rotate (-0.52")] {
        let (o, x) = shape(f);
        has(&o, &[sign]);
        has(&x, &[&format!("<a:xfrm{f}>")]);
    }
}

/// Each line of a cell has its link, unless they are long ones and thousands of lines.
#[test]
fn links_of_many_lines() {
    let make = |long: usize, lines: usize| {
        let link = format!("S!B2{}", "x".repeat(long));
        let cell = |r: u32, t: &str| format!("<row r=\"{r}\"><c r=\"A{r}\" t=\"inlineStr\"><is>{t}</is></c></row>");
        let text = "a\n".repeat(lines);
        let (o, _, _) = sheet(&format!(
            "<sheetData>{}{}</sheetData><hyperlinks><hyperlink ref=\"A1\" location=\"S!B2\" tooltip=\"{link}\"/><hyperlink ref=\"A2\" location=\"S!B2\" tooltip=\"{link}\"/></hyperlinks>",
            cell(1, &format!("<t>{text}b</t>")),
            cell(2, &format!("<r><rPr><b/></rPr><t>{text}</t></r><r><t>b</t></r>"))
        ));
        let x = part(&o, "content.xml");
        (x.len(), x.matches("<text:a ").count())
    };
    assert_eq!(make(0, 2).1, 6);
    let (size, n) = make(100_000, 5000);
    assert!(size < 3_000_000 && n == 2, "{size} {n}");
}
