//! From XLSX to ODS and back: what each format says in its own way has to be the same at the end.
use super::{from_xlsx, to_xlsx};
use ooxml::Package;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// An XLSX of one sheet: the inside of `styleSheet`, of `worksheet` and of `cp:coreProperties`.
pub(super) fn xlsx(styles: &str, sheet: &str, core: &str) -> Vec<u8> {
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
pub(super) fn part(b: &[u8], n: &str) -> String {
    String::from_utf8(Package::from_bytes(b.to_vec()).unwrap().part(n).unwrap().to_vec()).unwrap()
}
/// The ODS, the XLSX that comes back and what was said.
pub(super) fn round(b: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<String>) {
    let ods = from_xlsx(b).unwrap();
    testdir::package::check("the ODS", &ods.bytes);
    let back = to_xlsx(&ods.bytes).unwrap();
    testdir::package::check("the XLSX", &back.bytes);
    (ods.bytes, back.bytes, ods.warnings)
}
pub(super) fn sheet(x: &str) -> (Vec<u8>, String, Vec<String>) {
    let (o, b, w) = round(&xlsx("", x, ""));
    (o, part(&b, "xl/worksheets/sheet1.xml"), w)
}
#[track_caller]
pub(super) fn has(s: &str, all: &[&str]) {
    for x in all {
        assert!(s.contains(x), "without {x}:\n{s}");
    }
}

#[test]
fn margins_without_a_header_are_those_of_the_sheet() {
    let m = |more: &str| sheet(&format!("<sheetData/><pageMargins left=\"0.5\" right=\"0.5\" top=\"1\" bottom=\"1.5\" header=\"0.25\" footer=\"0.5\"/>{more}")).1;
    has(&m(""), &["top=\"1\" bottom=\"1.5\" header=\"0.25\" footer=\"0.5\""]);
    has(&m("<headerFooter><oddHeader>&amp;CH</oddHeader></headerFooter>"), &["top=\"1\" bottom=\"1.5\" header=\"0.25\" footer=\"0.5\""]);
}

/// That some pages have others is asked for before writing anything in them.
#[test]
fn a_header_with_nothing_in_it_keeps_its_boxes() {
    let of = |a: &str| sheet(&format!("<sheetData/><headerFooter{a}/>")).1;
    for a in [" differentOddEven=\"1\"", " differentFirst=\"1\"", " differentOddEven=\"1\" differentFirst=\"1\""] {
        has(&of(a), &[&format!("<headerFooter{a}/>")]);
    }
    assert!(!of("").contains("headerFooter"));
}

#[test]
fn icons_from_the_least_of_all() {
    let old = "<iconSet iconSet=\"3Flags\"><cfvo type=\"min\"/><cfvo type=\"num\" val=\"3\"/><cfvo type=\"max\"/></iconSet>";
    let x14 = "<x14:cfvo type=\"min\"/><x14:cfvo type=\"num\"><xm:f>4</xm:f></x14:cfvo><x14:cfvo type=\"max\"/>";
    let (_, x, _) = sheet(&format!(
        "<sheetData/><conditionalFormatting sqref=\"A1:A9\"><cfRule type=\"iconSet\" priority=\"1\">{old}</cfRule></conditionalFormatting>\
         <extLst><ext uri=\"{{78C0D931-6437-407d-A8EE-F0AAD7539E65}}\"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type=\"iconSet\" priority=\"3\" id=\"{{1}}\"><x14:iconSet iconSet=\"3Stars\">{x14}</x14:iconSet></x14:cfRule><xm:sqref>C1:C9</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>"
    ));
    has(&x, &["<cfvo type=\"min\"", "<cfvo type=\"max\"", x14]);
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
    has(&part(&b, "xl/styles.xml"), &["<left style=\"hair\"><color rgb=\"FF112233\"/>", "horizontal=\"fill\"", "<patternFill patternType=\"mediumGray\"><fgColor rgb=\"FF000000\"/>"]);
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
    let own = ["[Red]", "[$-es-ES]mmmm", "[$-F800]dddd, mmmm dd, yyyy", "[$-F400]h:mm:ss AM/PM", "_(* \"-\"??_);_(@_)", "??0.0?", "[Color12]0_x"];
    assert_eq!(codes(&own), own);
}

#[test]
fn what_only_excel_says_of_a_cell() {
    let align = [
        "horizontal=\"distributed\"", "horizontal=\"centerContinuous\"", "readingOrder=\"1\"", "horizontal=\"center\" readingOrder=\"2\"", "vertical=\"distributed\"", "vertical=\"justify\"",
        "horizontal=\"distributed\" justifyLastLine=\"1\"",
    ];
    let kinds = ["<u/>", "<u val=\"double\"/>", "<u val=\"singleAccounting\"/>", "<u val=\"doubleAccounting\"/>"];
    let fonts: String = kinds.iter().map(|u| format!("<font>{u}<sz val=\"11\"/><name val=\"Calibri\"/></font>")).collect();
    let xfs: String = align.iter().map(|a| format!("<xf><alignment {a}/></xf>")).chain((1..=4).map(|i| format!("<xf fontId=\"{i}\"/>"))).collect();
    let styles = format!("<fonts><font><sz val=\"11\"/><name val=\"Calibri\"/></font>{fonts}</fonts><borders><border/><border><top style=\"slantDashDot\"/><bottom style=\"mediumDashDot\"/></border></borders><cellXfs><xf/>{xfs}<xf borderId=\"1\"/></cellXfs>\
        <dxfs><dxf><font><u val=\"doubleAccounting\"/></font></dxf></dxfs>");
    let cells: String = (1..=12).map(|i| format!("<row r=\"{i}\"><c r=\"A{i}\" s=\"{i}\"><v>1</v></c></row>")).collect();
    let rich = "<row r=\"13\"><c r=\"A13\" t=\"inlineStr\"><is><r><rPr><u val=\"singleAccounting\"/><sz val=\"11\"/><rFont val=\"Calibri\"/></rPr><t>a</t></r><r><t>b</t></r></is></c></row>";
    let (o, b, w) = round(&xlsx(&styles, &format!("<sheetData>{cells}{rich}</sheetData><conditionalFormatting sqref=\"A1\"><cfRule type=\"cellIs\" dxfId=\"0\" operator=\"equal\" priority=\"1\"><formula>1</formula></cfRule></conditionalFormatting>"), ""));
    let mut q = Package::from_bytes(b).unwrap();
    let st = q.xml("xl/styles.xml").unwrap();
    let sh = q.xml("xl/worksheets/sheet1.xml").unwrap();
    let xfs: Vec<_> = st.child("cellXfs").unwrap().all_items("xf").collect();
    let own: Vec<_> = sh.child("sheetData").unwrap().all_items("row").map(|r| xfs[r.child("c").unwrap().num::<usize>("s").unwrap_or(0)]).collect();
    for (i, a) in align.iter().enumerate() {
        let n = own[i].child("alignment").unwrap();
        for x in a.split(' ') {
            let (k, v) = x.split_once('=').unwrap();
            assert_eq!(n.attr(k), Some(v.trim_matches('"')), "{a}");
        }
    }
    for (i, u) in [None, Some("double"), Some("singleAccounting"), Some("doubleAccounting")].into_iter().enumerate() {
        let f = st.child("fonts").unwrap().children[own[7 + i].num::<usize>("fontId").unwrap()].child("u").unwrap();
        assert_eq!(f.attr("val"), u);
    }
    let x = part(&q.write().unwrap(), "xl/styles.xml");
    has(&x, &["<top style=\"slantDashDot\">", "<bottom style=\"mediumDashDot\">", "<dxf><font><u val=\"doubleAccounting\"/>"]);
    has(&part(&q.write().unwrap(), "xl/sharedStrings.xml"), &["<u val=\"singleAccounting\"/>"]);
    has(&part(&o, "content.xml"), &["fo:text-align=\"justify\" css3t:text-justify=\"distribute\"", "style:vertical-align=\"justify\" loext:vertical-justify=\"distribute\"", "style:writing-mode=\"rl-tb\""]);
    assert!(w.is_empty(), "{w:?}");
}

#[test]
fn how_a_sheet_is_printed_and_seen() {
    let all = ["blackAndWhite=\"1\"", "draft=\"1\"", "cellComments=\"asDisplayed\"", "errors=\"dash\""];
    let (o, x, _) = sheet(&format!("<sheetViews><sheetView view=\"pageBreakPreview\" zoomScale=\"70\" zoomScaleNormal=\"120\" workbookViewId=\"0\"/></sheetViews><sheetData/><pageSetup {}/>", all.join(" ")));
    has(&x, &all);
    has(&x, &[" view=\"pageBreakPreview\" zoomScale=\"70\" zoomScaleNormal=\"120\""]);
    has(&part(&o, "styles.xml"), &["ro:comments=\"as-displayed\"", "style:print=\"charts"]);
    // Without zeros nor charts on paper: OpenDocument has it, and it comes back.
    let (o, x, _) = sheet("<sheetData/><pageSetup xmlns:ro=\"urn:rustyoffice\" ro:without=\"zeros charts\"/>");
    has(&part(&o, "styles.xml"), &["style:print=\"drawings objects\""]);
    has(&x, &["ro:without=\"charts zeros\""]);
    let (o, _, _) = sheet(&format!("<sheetViews><sheetView view=\"pageBreakPreview\" zoomScale=\"70\" zoomScaleNormal=\"120\" workbookViewId=\"0\"/></sheetViews><sheetData/><pageSetup {}/>", all.join(" ")));
    has(&part(&o, "settings.xml"), &["</config:config-item-map-named><config:config-item config:name=\"ActiveTable\"", "true</config:config-item><config:config-item config:name=\"ShowPageBreakPreview\""]);
    let x = sheet("<sheetViews><sheetView view=\"pageLayout\" zoomScale=\"90\" workbookViewId=\"0\"/></sheetViews><sheetData/><pageSetup cellComments=\"atEnd\"/>").1;
    has(&x, &[" view=\"pageLayout\" zoomScale=\"90\" zoomScaleNormal=\"100\"", "cellComments=\"atEnd\""]);
    let x = sheet("<sheetViews><sheetView zoomScale=\"90\" workbookViewId=\"0\"><pane xSplit=\"3000\" ySplit=\"1500\" topLeftCell=\"D20\" activePane=\"bottomRight\"/></sheetView></sheetViews><sheetData/>").1;
    has(&x, &["<sheetView tabSelected=\"1\" zoomScale=\"90\" zoomScaleNormal=\"90\" workbookViewId", "xSplit=\"3000\" ySplit=\"1500\" topLeftCell=\"D20\""]);
    assert!(!x.contains("draft") && !x.contains("cellComments") && !x.contains(" view="), "{x}");
}

/// Each pane where it was, and the one in use with its own cell.
#[test]
fn the_panes_of_a_split_window() {
    let cases = [
        ("<pane xSplit=\"3000\" ySplit=\"1500\" topLeftCell=\"F40\"", "topLeft", 0, (4, 1, 39, 5)),
        ("<pane xSplit=\"3000\" ySplit=\"1500\" topLeftCell=\"F40\"", "topRight", 1, (4, 1, 39, 5)),
        ("<pane xSplit=\"3000\" ySplit=\"1500\" topLeftCell=\"F40\"", "bottomLeft", 2, (4, 1, 39, 5)),
        ("<pane xSplit=\"3000\" ySplit=\"1500\" topLeftCell=\"F40\"", "bottomRight", 3, (4, 1, 39, 5)),
        ("<pane ySplit=\"1500\" topLeftCell=\"B40\"", "topLeft", 0, (4, 1, 39, 1)),
        ("<pane ySplit=\"1500\" topLeftCell=\"B40\"", "bottomLeft", 2, (4, 1, 39, 1)),
        ("<pane xSplit=\"3000\" topLeftCell=\"F5\"", "topLeft", 2, (4, 1, 4, 5)),
        ("<pane xSplit=\"3000\" topLeftCell=\"F5\"", "topRight", 3, (4, 1, 4, 5)),
        // Not split: the bottom is the only one there is.
        ("", "", 2, (4, 1, 4, 1)),
    ];
    for (pane, active, range, (top, left, bottom, right)) in cases {
        let (pane, own) = if pane.is_empty() { (String::new(), String::new()) } else { (format!("{pane} activePane=\"{active}\" state=\"split\"/>"), format!("<selection pane=\"{active}\" activeCell=\"G7\" sqref=\"G7\"/>")) };
        let other = if active == "topLeft" { "" } else { "<selection activeCell=\"B6\" sqref=\"B6\"/>" };
        let (o, x, _) = sheet(&format!("<sheetViews><sheetView topLeftCell=\"B5\" workbookViewId=\"0\">{pane}{other}{own}</sheetView></sheetViews><sheetData/>"));
        let s = part(&o, "settings.xml");
        for (k, v) in [("ActiveSplitRange", range), ("PositionTop", top), ("PositionLeft", left), ("PositionBottom", bottom), ("PositionRight", right), ("CursorPositionY", if pane.is_empty() { 5 } else { 6 })] {
            let i = s.find(&format!("config:name=\"{k}\"")).unwrap();
            assert!(s[i..].split_once('>').unwrap().1.starts_with(&format!("{v}<")), "{active} {k}: {}", &s[i..i + 90]);
        }
        has(&x, &[" topLeftCell=\"B5\""]);
        if !pane.is_empty() {
            has(&x, &[&pane, &own]);
        }
    }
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

/// A validation of empty cells is a range, not cells: it may be of all of them.
#[test]
fn a_validation_of_a_whole_sheet() {
    let rule = |r: &str| format!("<dataValidation type=\"list\" allowBlank=\"1\" sqref=\"{r}\"><formula1>\"a,b\"</formula1></dataValidation>");
    let data = "<sheetData><row r=\"2\"><c r=\"B2\"><v>7</v></c></row></sheetData><dataValidations count=\"1\">";
    let (_, x, w) = sheet(&format!("{data}{}</dataValidations>", rule("A1:XFD1048576")));
    assert!(w.iter().all(|w| !w.contains("faltan")), "{w:?}");
    assert_eq!((x.matches("<c ").count(), x.matches("<dataValidation ").count()), (1, 1), "{x}");
    // With what is not a rectangle whole columns are still a few ranges.
    let (_, x, w) = sheet(&format!("{data}{}</dataValidations>", rule("A1:A1048576 C5:D1048576")));
    assert!(w.iter().all(|w| !w.contains("faltan")), "{w:?}");
    has(&x, &["sqref=\"A1:A1048576 C5:D1048576\""]);
    // And with many ranges none is lost.
    let many: Vec<String> = (0..6_000).map(|k| format!("A{0}", 2 * k + 1)).collect();
    let (_, x, w) = sheet(&format!("{data}{}</dataValidations>", rule(&many.join(" "))));
    assert!(w.is_empty(), "{w:?}");
    has(&x, &["A9999\"", "A11999\""]);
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
    assert_eq!(w, ["Los rangos con permiso de una hoja protegida se guardan, pero otros programas no los enseñan."]);
}

/// What Excel writes as `_x000a_` in a message is a line break, there and back.
#[test]
fn messages_of_several_lines_and_a_link_with_its_place() {
    let (o, x, _) = sheet(
        "<sheetData/><dataValidations count=\"1\"><dataValidation type=\"whole\" showInputMessage=\"1\" showErrorMessage=\"1\" promptTitle=\"One\" prompt=\"first_x000a_second\" error=\"a_x000a_b\" sqref=\"A1\"><formula1>1</formula1><formula2>5</formula2></dataValidation></dataValidations>\
         <hyperlinks><hyperlink ref=\"A1\" location=\"S!B2\" tooltip=\"up_x000a_down\"/></hyperlinks>",
    );
    has(&part(&o, "content.xml"), &["<text:p>first</text:p><text:p>second</text:p>", "<text:p>a</text:p><text:p>b</text:p>"]);
    has(&x, &["prompt=\"first_x000a_second\"", "error=\"a_x000a_b\""]);
}

#[test]
fn an_average_with_deviations_is_a_formula_only_in_odf() {
    let rule = |r: &str| sheet(&format!("<sheetData/><conditionalFormatting sqref=\"{r}\"><cfRule type=\"aboveAverage\" priority=\"1\" aboveAverage=\"0\" stdDev=\"2\"/></conditionalFormatting>"));
    let (o, x, _) = rule("B2:B9");
    has(&part(&o, "content.xml"), &["formula-is(AND(ISNUMBER([.B2]);[.B2]&lt;AVERAGE([.$B$2:.$B$9])-2*STDEVP([.$B$2:.$B$9])))"]);
    has(&x, &["type=\"aboveAverage\" aboveAverage=\"0\" stdDev=\"2\""]);
    has(&rule("C3 E5:F6").1, &["sqref=\"C3 E5:F6\"", "stdDev=\"2\""]);
}

/// Excel counts the widths in digits and OpenDocument in centimetres: they are the same ones after
/// any number of trips, whoever wrote the first file.
#[test]
fn columns_do_not_grow_with_each_trip() {
    let widths = |x: &[u8]| {
        let mut q = Package::from_bytes(x.to_vec()).unwrap();
        let l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (0..8).map(|c| (l.sheets[0].width.size(c) * 100.).round() / 100.).collect::<Vec<_>>()
    };
    let cols: String = ["0.85546875", "8.43", "10.7109375", "13", "33.3333", "100.28515625"].iter().enumerate().map(|(i, w)| format!("<col min=\"{0}\" max=\"{0}\" width=\"{w}\" customWidth=\"1\"/>", i + 1)).collect();
    let mut x = xlsx("", &format!("<sheetFormatPr defaultRowHeight=\"15\" defaultColWidth=\"9.140625\"/><cols>{cols}</cols><sheetData><row r=\"1\"><c r=\"H1\"><v>1</v></c></row></sheetData>"), "");
    let before = widths(&x);
    for _ in 0..12 {
        x = to_xlsx(&from_xlsx(&x).unwrap().bytes).unwrap().bytes;
        let now = widths(&x);
        assert!(now.iter().zip(&before).all(|(a, b)| (a - b).abs() < 0.05), "{now:?} {before:?}");
    }
}

/// A sheet that says something of its pages and not the paper is on Letter; one that says nothing is
/// on the paper of the country. Also in OpenDocument, and after coming back.
#[test]
fn the_paper_that_is_not_said() {
    let paper = |x: &[u8]| {
        let mut q = Package::from_bytes(x.to_vec()).unwrap();
        spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap().sheets[0].print.paper
    };
    let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.2 && (a.1 - b.1).abs() < 0.2;
    for (setup, size) in [("", ooxml::paper::usual_size()), ("<pageSetup orientation=\"portrait\"/>", (612., 792.)), ("<pageSetup orientation=\"landscape\"/>", (792., 612.)), ("<pageSetup paperSize=\"9\"/>", (595.3, 841.9))] {
        let x = xlsx("", &format!("<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData>{setup}"), "");
        assert!(near(paper(&x), size), "{setup}: {:?}", paper(&x));
        let back = to_xlsx(&from_xlsx(&x).unwrap().bytes).unwrap().bytes;
        assert!(near(paper(&back), size), "{setup}: {:?}", paper(&back));
    }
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

/// The XLSX of `xlsx` with more parts.
fn with_parts(b: &[u8], parts: &[(&str, String)]) -> Vec<u8> {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    for (n, x) in parts {
        q.set(n, x.clone().into_bytes());
    }
    q.write().unwrap()
}
fn text_cell(a: &str, t: &str) -> String {
    format!("<c r=\"{a}\" t=\"inlineStr\"><is><t>{t}</t></is></c>")
}
/// A protected sheet with the table `Sales` in `A1:C4` and formulas that name it.
fn sales(style: &str) -> Vec<u8> {
    let half = "<c r=\"C{}\"><f>Sales[[#This Row],[Unit&#10;price]]/2</f><v>1</v></c>";
    let sheet = format!(
        "<sheetData><row r=\"1\">{}{}{}<c r=\"E1\"><f>SUM(Sales[[#Headers],[#Data],[Unit&#10;price]:[Half]])&amp;\"[\"</f><v>9</v></c></row><row r=\"2\">{}<c r=\"B2\" s=\"1\"><v>1</v></c>{}</row>\
         <row r=\"3\">{}<c r=\"B3\" s=\"1\"><v>2</v></c>{}<c r=\"E3\"><f>ROWS(Sales)</f><v>2</v></c></row><row r=\"4\">{}<c r=\"B4\"><f>SUBTOTAL(109,Sales[Unit&#10;price])</f><v>3</v></c></row></sheetData><sheetProtection sheet=\"1\"/><tableParts count=\"1\"><tablePart xmlns:r=\"{REL}\" r:id=\"rId1\"/></tableParts>",
        text_cell("A1", "Month"), text_cell("B1", "Unit&#10;price"), text_cell("C1", "Half"), text_cell("A2", "jan"), half.replace("{}", "2"), text_cell("A3", "feb"), half.replace("{}", "3"), text_cell("A4", "All")
    );
    let styles = "<fonts><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders><border/></borders><cellXfs><xf/><xf numFmtId=\"2\" applyNumberFormat=\"1\"/></cellXfs>";
    let table = format!(
        "<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"1\" name=\"Sales\" displayName=\"Sales\" ref=\"A1:C4\" totalsRowCount=\"1\" comment=\"Hi\"><autoFilter ref=\"A1:C3\"/><tableColumns count=\"3\"><tableColumn id=\"1\" name=\"Month\" totalsRowLabel=\"All\"/>\
         <tableColumn id=\"2\" name=\"Unit_x000a_price\" totalsRowFunction=\"sum\"/><tableColumn id=\"3\" name=\"Half\"><calculatedColumnFormula>Sales[[#This Row],[Unit&#10;price]]/2</calculatedColumnFormula></tableColumn></tableColumns>\
         <tableStyleInfo name=\"{style}\" showFirstColumn=\"1\" showLastColumn=\"0\" showRowStripes=\"1\" showColumnStripes=\"0\"/></table>"
    );
    let rels = format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{REL}/table\" Target=\"../tables/table1.xml\"/></Relationships>");
    let b = xlsx(styles, &sheet, "");
    let book = part(&b, "xl/workbook.xml").replace("</workbook>", "<definedNames><definedName name=\"Prices\">Sales[Half]</definedName></definedNames></workbook>");
    with_parts(&b, &[("xl/workbook.xml", book), ("xl/tables/table1.xml", table), ("xl/worksheets/_rels/sheet1.xml.rels", rels)])
}

#[test]
fn tables_come_back_as_tables() {
    let ready = spreadsheet::for_ods(&sales("TableStyleMedium2")).unwrap().unwrap();
    let (o, b, w) = round(&ready);
    assert!(w.is_empty(), "{w:?}");
    let c = part(&o, "content.xml");
    // What others read has cells and formats.
    has(&c, &["table:formula=\"of:=SUM([.$B$1:.$C$3])&amp;&quot;[&quot;\"", "ro:structured=\"Sales[Half]\"", "ro:structured=\"ROWS(Sales)\" table:formula=\"of:=ROWS([.$A$2:.$C$3])\"", "ro:style=\"TableStyleMedium2\"", "ro:plain=\"Default\"", "fo:background-color="]);
    let t = part(&b, "xl/tables/table1.xml");
    has(&t, &[
        " name=\"Sales\" displayName=\"Sales\" ref=\"A1:C4\" comment=\"Hi\" totalsRowCount=\"1\"><autoFilter ref=\"A1:C3\"/>", "name=\"Month\" totalsRowLabel=\"All\"/>", "name=\"Unit_x000a_price\" totalsRowFunction=\"sum\"/>",
        "<calculatedColumnFormula>Sales[[#This Row],[Unit&#10;price]]/2</calculatedColumnFormula>", "<tableStyleInfo name=\"TableStyleMedium2\" showFirstColumn=\"1\" showLastColumn=\"0\" showRowStripes=\"1\" showColumnStripes=\"0\"/>",
    ]);
    let s = part(&b, "xl/worksheets/sheet1.xml");
    has(&s, &["<f>SUM(Sales[[#Headers],[#Data],[Unit&#10;price]:[Half]])&amp;&quot;[&quot;</f>", "Sales[[#This Row],[Unit&#10;price]]/2", "ROWS(Sales)", "SUBTOTAL(109,Sales[Unit&#10;price])", "<sheetProtection"]);
    has(&part(&b, "xl/workbook.xml"), &[">Sales[Half]</definedName>"]);
    // The look of the table is not in the cells any more, and their own format is.
    let x = part(&b, "xl/styles.xml");
    assert!(!x.contains("patternType=\"solid\"") && !x.contains("<b/>"), "{x}");
    has(&x, &["formatCode=\"0.00\""]);
    // And again it gives the same.
    let again = spreadsheet::for_ods(&b).unwrap().unwrap();
    assert_eq!(part(&round(&again).1, "xl/tables/table1.xml"), t);
}

#[test]
fn tables_that_are_not_there() {
    let ready = spreadsheet::for_ods(&sales("Mine")).unwrap().unwrap();
    let (o, b, w) = round(&ready);
    assert_eq!(w.len(), 1, "{w:?}");
    has(&part(&b, "xl/tables/table1.xml"), &["<tableStyleInfo showFirstColumn=\"1\""]);
    // Without the table its formulas are those of the cells.
    let c = part(&o, "content.xml").replace("ro:table=", "ro:old=").replace("table:name=\"Sales\"", "table:name=\"Other\"");
    let b = to_xlsx(&with_parts(&o, &[("content.xml", c)])).unwrap().bytes;
    has(&part(&b, "xl/worksheets/sheet1.xml"), &["<f>SUM($B$1:$C$3)&amp;"]);
    assert!(!part(&b, "xl/tables/table1.xml").contains("calculated"));
}

#[test]
fn a_very_hidden_sheet() {
    let b = xlsx("", "<sheetData/>", "");
    let book = part(&b, "xl/workbook.xml").replace("</sheets>", "<sheet name=\"H\" sheetId=\"2\" state=\"hidden\" r:id=\"rId3\"/><sheet name=\"V\" sheetId=\"3\" state=\"veryHidden\" r:id=\"rId4\"/></sheets>");
    let rels = part(&b, "xl/_rels/workbook.xml.rels").replace("</Relationships>", &[3, 4].map(|i| format!("<Relationship Id=\"rId{i}\" Type=\"{REL}/worksheet\" Target=\"worksheets/sheet{i}.xml\"/>")).concat()).to_string() + "</Relationships>";
    let s = || part(&b, "xl/worksheets/sheet1.xml");
    let (_, b, _) = round(&with_parts(&b, &[("xl/workbook.xml", book), ("xl/_rels/workbook.xml.rels", rels), ("xl/worksheets/sheet3.xml", s()), ("xl/worksheets/sheet4.xml", s())]));
    has(&part(&b, "xl/workbook.xml"), &["name=\"H\" sheetId=\"2\" state=\"hidden\"", "name=\"V\" sheetId=\"3\" state=\"veryHidden\""]);
}

#[test]
fn a_table_that_says_it_is_almost_the_whole_sheet() {
    let b = sales("TableStyleMedium2");
    let t = part(&b, "xl/tables/table1.xml").replace("A1:C4", "A1:XFC1048575").replace("A1:C3", "A1:XFC1048574");
    let ready = spreadsheet::for_ods(&with_parts(&b, &[("xl/tables/table1.xml", t)])).unwrap().unwrap();
    // Its first rows have the look of the table; the file does not grow with all the others.
    has(&part(&ready, "xl/styles.xml"), &["roBase"]);
    let n = part(&ready, "xl/worksheets/sheet1.xml").len();
    assert!((1 << 20..64 << 20).contains(&n), "{n}");
}

#[test]
fn styles_that_name_themselves() {
    let ready = spreadsheet::for_ods(&sales("TableStyleMedium2")).unwrap().unwrap();
    let (o, _, _) = round(&ready);
    let c = part(&o, "content.xml");
    for to in ["Default", "ce1", "ce2", "nobody"] {
        let mut x = c.clone();
        for k in 0..12 {
            x = x.replace(&format!("ro:plain=\"ce{k}\""), &format!("ro:plain=\"{to}\""));
        }
        let s = part(&o, "styles.xml").replace("style:name=\"Default\"", &format!("style:name=\"Default\" ro:plain=\"{to}\""));
        assert!(to_xlsx(&with_parts(&o, &[("content.xml", x), ("styles.xml", s)])).is_ok(), "{to}");
    }
}

/// Excel writes some characters as `_x000D_`: they are not letters of the text.
#[test]
fn escaped_characters() {
    let (o, x, _) = sheet("<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>one_x000D_\ntwo_x005F_x</t></is></c><c r=\"B1\" t=\"str\"><f>\"a\"</f><v>a_x000D_b</v></c></row></sheetData>");
    let c = part(&o, "content.xml");
    assert!(!c.contains("_x0") && c.contains("two_x<"), "{c}");
    assert!(!x.contains("_x000D_"), "{x}");
}

/// What only looks like one of those is text, and comes back as it was: alone, in runs, in a formula and in a note.
#[test]
fn what_looks_escaped_is_kept() {
    let b = xlsx("", "<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>d_x005F_x000D_</t></is></c><c r=\"B1\" t=\"str\"><f>\"a\"</f><v>f_x005F_x000D_</v></c><c r=\"C1\" t=\"inlineStr\"><is><r><rPr><b/></rPr><t>r_x005F_x000D_</t></r><r><t> end</t></r></is></c></row></sheetData>", "");
    let mut l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::new(b, false).unwrap();
    // One more, typed.
    e.write(&mut l, 0, vec![(0, 3, "_x0041_".into())]).unwrap();
    e.set_comment(&mut l, 0, (0, 0), Some("n_x000D_".into())).unwrap();
    let ods = from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes;
    let c = part(&ods, "content.xml");
    has(&c, &["d_x000D_", "f_x000D_", "r_x000D_", "n_x000D_"]);
    let back = to_xlsx(&ods).unwrap().bytes;
    let l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(back).unwrap(), &mut |_| {}).unwrap();
    let h = &l.sheets[0];
    let texts = [0, 1, 2, 3].map(|k| l.raw(h, h.cell(0, k).unwrap()).to_string());
    assert_eq!(texts, ["d_x000D_", "f_x000D_", "r_x000D_ end", "_x0041_"]);
    assert!(h.comments[&(0, 0)].contains("n_x000D_"), "{:?}", h.comments);
    // Ours, with its version or as up to 0.5.0, and of others.
    use super::read_ods::is_own;
    assert_eq!(is_own(part(&ods, "meta.xml").as_bytes()), (true, false));
    assert_eq!(["RustyOffice<", "RustyOffice", "RustyOfficer<", "LibreOffice/26.8<"].map(|t| is_own(format!("<meta:generator>{t}").as_bytes())), [(true, true), (false, false), (false, false), (false, false)]);
    // A file up to 0.5.0, which had them as Excel does and did not say the version, is read as it was.
    let older = with_parts(&ods, &[("meta.xml", part(&ods, "meta.xml").replace(&format!("RustyOffice/{}<", env!("CARGO_PKG_VERSION")), "RustyOffice<"))]);
    let l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(to_xlsx(&older).unwrap().bytes).unwrap(), &mut |_| {}).unwrap();
    let h = &l.sheets[0];
    assert_eq!([0, 1, 2].map(|k| l.raw(h, h.cell(0, k).unwrap()).to_string()), ["d_", "f_", "r_ end"].map(|t| t.replace('_', "")));
}

/// The scenarios are not sheets to print.
#[test]
fn scenarios_are_hidden_tables() {
    let (o, x, _) = sheet("<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData><scenarios current=\"0\"><scenario name=\"Best\" count=\"1\"><inputCells r=\"A1\" val=\"9\"/></scenario></scenarios>");
    let c = part(&o, "content.xml");
    let table = &c[c.find("table:name=\"Best\"").expect("the scenario")..];
    has(&table[..table.find('>').unwrap()], &["table:style-name=\"ta_scenario\""]);
    has(&c, &["style:name=\"ta_scenario\" style:family=\"table\"><style:table-properties table:display=\"false\"/>"]);
    has(&x, &["<scenario name=\"Best\"", "val=\"9\""]);
}

/// A turned shape stays where it is, and keeps the size it has.
#[test]
fn turned_shapes() {
    use spreadsheet::shapes::Shape;
    for turn in [0f32, 30., 45., 90., 200., 315.] {
        let mut e = spreadsheet::edit::Editor::new(xlsx("", "<sheetData/>", ""), false).unwrap();
        let mut l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(xlsx("", "<sheetData/>", "")).unwrap(), &mut |_| {}).unwrap();
        e.insert_shape(&mut l, 0, [200., 300., 160., 40.], &Shape { rotation: turn, ..Shape::new("rect") }).unwrap();
        let (_, b, _) = round(&e.bytes(&l).unwrap());
        let r = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        let o = &r.sheets[0].objects[0];
        let v = spreadsheet::objects::bbox(&r.sheets[0], &o.anchor);
        assert!(v.iter().zip([200., 300., 160., 40.]).all(|(a, b)| (a - b).abs() < 2.), "{turn}: {v:?}");
        let spreadsheet::Content::Shape(s) = &o.content else { panic!("not a shape") };
        assert!((s.rotation.rem_euclid(360.) - turn).abs() < 0.1, "{turn}: {}", s.rotation);
    }
}

/// Bent text goes to ODS as fontwork, with its paint, and comes back.
#[test]
fn fontwork_of_a_sheet() {
    use spreadsheet::shapes::{Shadow, Shape, Warp};
    let mut e = spreadsheet::edit::Editor::new(xlsx("", "<sheetData/>", ""), false).unwrap();
    let mut l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(xlsx("", "<sheetData/>", "")).unwrap(), &mut |_| {}).unwrap();
    let shadow = Some(Shadow { color: 0x112233, alpha: 0.4, offset: (4., 4.) });
    let all = [
        Warp { fill: Some((0xFFD320, 0xFF8000)), outline: Some((0x7F4000, 1.)), font: Some("Liberation Sans".into()), ..Warp::new("textArchUp") },
        Warp { fill: Some((0x3465A4, 0x3465A4)), shadow, ..Warp::new("textWave1") },
        Warp { fill: None, outline: Some((0xFF, 2.)), ..Warp::new("textCircle") },
    ];
    for (k, w) in all.iter().enumerate() {
        let s = Shape { text: format!("Arco {k}"), fill: None, border: None, bold: true, size: 36., warp: Some(w.clone()), ..Shape::new("rect") };
        e.insert_shape(&mut l, 0, [20., 20. + 200. * k as f64, 160., 160.], &s).unwrap();
    }
    let (ods, b, _) = round(&e.bytes(&l).unwrap());
    has(&part(&ods, "content.xml"), &["draw:type=\"fontwork-arch-up-curve\"", "draw:type=\"fontwork-wave\"", "draw:text-path=\"true\"", "draw:shadow=\"visible\"", "<style:paragraph-properties fo:text-align=\"center\"/><style:text-properties fo:font-size=\"36pt\""]);
    assert_eq!(part(&ods, "styles.xml").matches("<draw:gradient ").count(), 1);
    let r = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    for (w, o) in all.iter().zip(&r.sheets[0].objects) {
        let spreadsheet::Content::Shape(s) = &o.content else { panic!("not a shape") };
        let v = s.warp.as_ref().unwrap();
        assert_eq!((&v.preset, v.fill, v.outline.map(|o| (o.0, o.1.round())), s.fill, s.border), (&w.preset, w.fill, w.outline, None, None));
        assert_eq!(v.shadow.map(|s| (s.color, (s.alpha * 100.).round(), s.offset.0.round())), w.shadow.map(|s| (s.color, 40., 4.)));
        assert!(s.text.starts_with("Arco") && s.size == 36.);
    }
}

/// A line that goes straight across or down is as straight after going from one format to the other
/// many times, with its place, its length, its sense and its arrows.
#[test]
fn straight_lines_stay_straight() {
    use super::tests::workbook;
    use spreadsheet::Workbook;
    use spreadsheet::shapes::Shape;
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "x".to_string())]).unwrap();
    let mut k = 0.;
    for preset in ["line", "straightConnector1", "bentConnector3"] {
        for (w, h) in [(210., 0.), (0., 130.)] {
            for flip in [(false, false), (w > 0., h > 0.)] {
                let mut s = Shape { flip, ..Shape::new(preset) };
                s.heads = (false, preset != "line");
                e.insert_shape(&mut l, 0, [33. + 20. * k, 47. + 11. * k, w, h], &s).unwrap();
                k += 1.;
            }
        }
    }
    let told = |l: &Workbook| {
        let h = &l.sheets[0];
        h.objects.iter().map(|o| match &o.content {
            spreadsheet::Content::Shape(s) => (spreadsheet::objects::bbox(h, &o.anchor), s.line, s.flip, s.heads),
            x => panic!("{x:?}"),
        }).collect::<Vec<_>>()
    };
    let was = told(&l);
    assert_eq!(was.len(), 12);
    let mut b = e.bytes(&l).unwrap();
    for n in 0..5 {
        b = to_xlsx(&from_xlsx(&b).unwrap().bytes).unwrap().bytes;
        let now = told(&workbook(&b));
        assert_eq!(now.len(), 12);
        for (a, z) in was.iter().zip(&now) {
            assert_eq!((a.1, a.2, a.3), (z.1, z.2, z.3), "{n}");
            assert_eq!((a.0[2] == 0., a.0[3] == 0.), (z.0[2] == 0., z.0[3] == 0.), "{n} {a:?} {z:?}");
            assert!(a.0.iter().zip(&z.0).all(|(a, z)| (a - z).abs() < 0.6), "{n} {a:?} {z:?}");
        }
    }
}
/// A shape turned here is as turned, and in the same place, in both formats.
#[test]
fn a_shape_turned_here() {
    use super::tests::workbook;
    use spreadsheet::{shapes::Shape, Workbook};
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    for turn in [30., 90., 200., 310.] {
        let k = e.insert_shape(&mut l, 0, [200., 100., 160., 40.], &Shape::new("rect")).unwrap();
        e.turn_shape(&mut l, 0, k, turn).unwrap();
    }
    let mut b = e.bytes(&l).unwrap();
    for _ in 0..3 {
        b = to_xlsx(&from_xlsx(&b).unwrap().bytes).unwrap().bytes;
        let now = workbook(&b);
        for (o, turn) in now.sheets[0].objects.iter().zip([30f32, 90., 200., 310.]) {
            let at = spreadsheet::objects::bbox(&now.sheets[0], &o.anchor);
            let spreadsheet::Content::Shape(s) = &o.content else { panic!("{:?}", o.content) };
            assert!((s.rotation - turn).abs() < 0.1 && at.iter().zip([200., 100., 160., 40.]).all(|(a, b)| (a - b).abs() < 1.), "{turn}: {} {at:?}", s.rotation);
        }
    }
}
/// A picture that is turned, or turned over, went back to standing level in an ODS, and somewhere else.
#[test]
fn turned_over_the_edge_of_the_sheet() {
    use super::tests::workbook;
    use spreadsheet::Workbook;
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    e.insert_image(&mut l, 0, (0, 0), b"\x89PNG\r\n\x1a\nfalso".to_vec(), "png", (160, 80)).unwrap();
    e.insert_shape(&mut l, 0, [100., 0., 40., 120.], &spreadsheet::shapes::Shape::new("rightArrow")).unwrap();
    // A line follows the cells, and goes on doing it.
    e.insert_shape(&mut l, 0, [20., 200., 90., 40.], &spreadsheet::shapes::Shape::new("line")).unwrap();
    let at = |l: &Workbook| l.sheets[0].objects.iter().map(|o| (spreadsheet::objects::bbox(&l.sheets[0], &o.anchor), o.anchor.hold())).collect::<Vec<_>>();
    let was = at(&l);
    for turn in [90f32, 60., 270., 30.] {
        (0..2).for_each(|k| e.turn_shape(&mut l, 0, k, turn).unwrap());
        let mut b = e.bytes(&l).unwrap();
        for _ in 0..3 {
            b = to_xlsx(&from_xlsx(&b).unwrap().bytes).unwrap().bytes;
            let now = at(&workbook(&b));
            assert_eq!((now.len(), now[2].1), (3, was[2].1));
            for (a, b) in now.iter().zip(&was) {
                assert!(a.0.iter().zip(b.0).all(|(a, b)| (a - b).abs() < 1.), "{turn}: {now:?} {was:?}");
            }
        }
    }
}
/// With all the rows hidden it stays in its own, and they go on being hidden.
#[test]
fn over_all_the_rows_hidden() {
    use super::tests::workbook;
    use spreadsheet::{edit::Editor, objects::bbox, shapes::Shape};
    let mut q = spreadsheet::blank::template("H");
    let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.insert_shape(&mut l, 0, [6., 66., 150., 80.], &Shape::new("rect")).unwrap();
    e.show_rows(&mut l, 0, true, &[(0, spreadsheet::MAX_ROWS - 1)], false).unwrap();
    let back = workbook(&to_xlsx(&from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes).unwrap().bytes);
    let h = &back.sheets[0];
    assert_eq!([0, 3, 100, spreadsheet::MAX_ROWS - 1].map(|r| h.height.size(r)), [0.; 4]);
    assert_eq!(bbox(h, &h.objects[0].anchor)[1], 0.);
}
/// What is turned over hidden rows is not seen under them, and is what it was when they are shown again.
#[test]
fn turned_over_hidden_rows() {
    use super::tests::workbook;
    use spreadsheet::{edit::Editor, objects::bbox, shapes::Shape};
    for turn in [30., 60., 90.] {
        let mut q = spreadsheet::blank::template("H");
        let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.insert_shape(&mut l, 0, [200., 200., 120., 70.], &Shape { rotation: turn, ..Shape::new("rect") }).unwrap();
        let place = |l: &spreadsheet::Workbook| bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor);
        let near = |a: [f64; 4], b: [f64; 4]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2.), "{turn}: {a:?} {b:?}");
        let was = place(&l);
        e.show_rows(&mut l, 0, true, &[(4, 40)], false).unwrap();
        let hidden = place(&l);
        assert!(hidden[2].min(hidden[3]) < 1.);
        let b = to_xlsx(&from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes).unwrap().bytes;
        let mut l = workbook(&b);
        near(place(&l), hidden);
        Editor::from_package(ooxml::Package::from_bytes(b).unwrap()).unwrap().show_rows(&mut l, 0, true, &[(4, 40)], true).unwrap();
        near(place(&l), was);
    }
}
/// Over hidden columns there is nothing of it to see, and all of it when they are shown again.
#[test]
fn over_hidden_columns() {
    use super::tests::workbook;
    use spreadsheet::{edit::Editor, objects::bbox, shapes::Shape};
    let mut q = spreadsheet::blank::template("H");
    let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.insert_shape(&mut l, 0, [6., 6., 150., 80.], &Shape::new("rightArrow")).unwrap();
    let was = bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor);
    e.show_rows(&mut l, 0, false, &[(0, 3)], false).unwrap();
    let mut b = e.bytes(&l).unwrap();
    for _ in 0..3 {
        b = to_xlsx(&from_xlsx(&b).unwrap().bytes).unwrap().bytes;
        let mut l = workbook(&b);
        let mut e = Editor::from_package(ooxml::Package::from_bytes(b.clone()).unwrap()).unwrap();
        e.show_rows(&mut l, 0, false, &[(0, 3)], true).unwrap();
        let now = bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor);
        assert!(now.iter().zip(was).all(|(a, b)| (a - b).abs() < 8.), "{now:?} {was:?}");
    }
}
/// More columns under a wide shape that stands up make it wide there, and it goes on being what it was.
#[test]
fn turned_and_stretched_by_its_cells() {
    use super::tests::workbook;
    let mut q = spreadsheet::blank::template("H");
    let mut l = spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    for (y, turn) in [(6., 45.), (200., 90.)] {
        e.insert_shape(&mut l, 0, [6., y, 150., 80.], &spreadsheet::shapes::Shape { rotation: turn, ..spreadsheet::shapes::Shape::new("rightArrow") }).unwrap();
    }
    e.insert(&mut l, 0, spreadsheet::edit::Axis2::Columns, 1, 3).unwrap();
    let mut b = e.bytes(&l).unwrap();
    let at = |b: &[u8]| {
        let l = workbook(b);
        l.sheets[0].objects.iter().map(|o| spreadsheet::objects::bbox(&l.sheets[0], &o.anchor)).collect::<Vec<_>>()
    };
    let was = at(&b);
    assert!(was.iter().all(|b| b[3] > b[2] + 40.), "{was:?}");
    // With more rows, one that was at the left edge is partly out by its own box.
    e.insert_shape(&mut l, 0, [6., 400., 150., 80.], &spreadsheet::shapes::Shape { rotation: 45., ..spreadsheet::shapes::Shape::new("rightArrow") }).unwrap();
    e.insert(&mut l, 0, spreadsheet::edit::Axis2::Rows, 24, 7).unwrap();
    b = e.bytes(&l).unwrap();
    let was = at(&b);
    assert!(was[2][0] < -5. && was[0][1] < -5., "{was:?}");
    for _ in 0..3 {
        b = to_xlsx(&from_xlsx(&b).unwrap().bytes).unwrap().bytes;
        let now = at(&b);
        assert!(now.iter().flatten().zip(was.iter().flatten()).all(|(a, b)| (a - b).abs() < 1.5), "{now:?} {was:?}");
    }
}
#[test]
fn a_picture_turned_here() {
    use super::tests::workbook;
    use spreadsheet::{Content, Workbook};
    let mut q = spreadsheet::blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
    let turns = [30f32, 90., 200., 310., 0.];
    for turn in turns {
        let k = e.insert_image(&mut l, 0, (10, 3), b"\x89PNG\r\n\x1a\nfalso".to_vec(), "png", (160, 40)).unwrap();
        e.turn_shape(&mut l, 0, k, turn).unwrap();
    }
    let was = spreadsheet::objects::bbox(&l.sheets[0], &l.sheets[0].objects[0].anchor);
    let plain = e.bytes(&l).unwrap();
    for over in ["", " flipH=\"1\"", " flipV=\"1\"", " flipH=\"1\" flipV=\"1\""] {
        let mut q = ooxml::Package::from_bytes(plain.clone()).unwrap();
        let part = "xl/drawings/drawing1.xml";
        let x = String::from_utf8(q.part(part).unwrap().to_vec()).unwrap().replace("<a:xfrm", &format!("<a:xfrm{over}"));
        q.set(part, x.into_bytes());
        let mut b = q.write().unwrap();
        for _ in 0..3 {
            b = to_xlsx(&from_xlsx(&b).unwrap().bytes).unwrap().bytes;
            let now = workbook(&b);
            assert_eq!(now.sheets[0].objects.len(), turns.len());
            for (o, turn) in now.sheets[0].objects.iter().zip(turns) {
                let at = spreadsheet::objects::bbox(&now.sheets[0], &o.anchor);
                let Content::Image(p) = &o.content else { panic!("{:?}", o.content) };
                // Turned over both ways is half a turn, and upside down is one with the other side.
                let (h, v) = (over.contains("flipH"), over.contains("flipV"));
                let turn = if v { (turn + 180.) % 360. } else { turn };
                assert_eq!(p.flip, (h != v, false), "{over}");
                assert!((p.turn - turn).abs() < 0.1 && at.iter().zip(was).all(|(a, b)| (a - b).abs() < 1.), "{over} {turn}: {} {at:?} {was:?}", p.turn);
            }
        }
    }
}

/// What ODF has goes as ODF says it, for LibreOffice; the rest goes along, and all of it comes back.
#[test]
fn effects_both_ways() {
    let book = |effects: &str, picture: bool| {
        let pr = format!("<xdr:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"1270000\" cy=\"635000\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{effects}</xdr:spPr>");
        let one = if picture { format!("<xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"2\" name=\"s\"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip r:embed=\"i\"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill>{pr}</xdr:pic>") } else { format!("<xdr:sp><xdr:nvSpPr><xdr:cNvPr id=\"2\" name=\"s\"/><xdr:cNvSpPr/></xdr:nvSpPr>{pr}</xdr:sp>") };
        let sp = format!("<xdr:wsDr xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"{REL}\" xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\"><xdr:oneCellAnchor><xdr:from><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>5</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx=\"1270000\" cy=\"635000\"/>{one}<xdr:clientData/></xdr:oneCellAnchor></xdr:wsDr>");
        let rels = |k: &str, to: &str, id: &str| format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"{id}\" Type=\"{REL}/{k}\" Target=\"{to}\"/></Relationships>").into_bytes();
        let mut q = Package::from_bytes(xlsx("", &format!("<sheetData/><drawing xmlns:r=\"{REL}\" r:id=\"rId1\"/>"), "")).unwrap();
        q.set("xl/worksheets/_rels/sheet1.xml.rels", rels("drawing", "../drawings/drawing1.xml", "rId1"));
        q.set("xl/drawings/drawing1.xml", sp.into_bytes());
        q.set("xl/drawings/_rels/drawing1.xml.rels", rels("image", "../media/image1.png", "i"));
        q.set("xl/media/image1.png", render::image_write::png(&[90; 4 * 2 * 3], 4, 2, image::ExtendedColorType::Rgb8).unwrap());
        q.write().unwrap()
    };
    let all = "<a:effectLst><a:glow rad=\"63500\"><a:srgbClr val=\"00FF00\"><a:alpha val=\"40000\"/></a:srgbClr></a:glow><a:innerShdw blurRad=\"63500\" dist=\"50800\" dir=\"2700000\"><a:prstClr val=\"black\"><a:alpha val=\"50000\"/></a:prstClr></a:innerShdw><a:outerShdw blurRad=\"50800\" dist=\"38100\" dir=\"2700000\" algn=\"ctr\" rotWithShape=\"0\"><a:srgbClr val=\"FF0000\"><a:alpha val=\"40000\"/></a:srgbClr></a:outerShdw><a:reflection blurRad=\"6350\" stA=\"52000\" endA=\"300\" endPos=\"35000\" dir=\"5400000\" sy=\"-100000\" algn=\"bl\" rotWithShape=\"0\"/><a:softEdge rad=\"12700\"/></a:effectLst><a:sp3d><a:bevelT w=\"114300\" prst=\"artDeco\"/></a:sp3d>";
    let mirror = "<a:effectLst><a:reflection stA=\"52000\" endPos=\"35000\" dir=\"5400000\" sy=\"-100000\"/></a:effectLst>";
    let shadow = "<a:effectLst><a:outerShdw blurRad=\"50800\" dist=\"38100\" dir=\"2700000\" algn=\"ctr\" rotWithShape=\"0\"><a:srgbClr val=\"FF0000\"><a:alpha val=\"40000\"/></a:srgbClr></a:outerShdw></a:effectLst>";
    for (effects, there, said) in [(all, &["draw:shadow=\"visible\"", "loext:shadow-blur=", "loext:glow-radius=", "loext:softedge-radius=", "ro:excel=\"&lt;a:spPr"][..], true), (mirror, &["ro:reflection="], true), (shadow, &["draw:shadow=\"visible\"", "draw:shadow-color=\"#ff0000\""], false), ("", &[], false)] {
        for picture in [false, true] {
            let made = from_xlsx(&book(effects, picture)).unwrap();
            let (ods, warnings) = (made.bytes, made.warnings);
            let c = part(&ods, "content.xml");
            assert!(there.iter().all(|t| c.contains(t)), "{}", &c[c.find("draw:z-index").unwrap_or(0).saturating_sub(1500)..]);
            assert_eq!(c.contains("draw:shadow=") || c.contains("ro:reflection"), !effects.is_empty());
            assert_eq!(warnings.iter().any(|w| w == super::effects::SAID), said, "{warnings:?}");
            let back = to_xlsx(&ods).unwrap();
            let d = part(&back.bytes, "xl/drawings/drawing1.xml");
            let has: Vec<&str> = ["<a:glow ", "<a:innerShdw ", "<a:outerShdw ", "<a:reflection ", "<a:softEdge ", "<a:bevelT "].into_iter().filter(|t| effects.contains(t)).collect();
            assert!(has.iter().all(|t| d.matches(t).count() == 1), "{d}");
            assert_eq!(d.matches("<a:effectLst>").count(), !effects.is_empty() as usize, "{d}");
            if effects == all {
                assert!(d.contains(all), "{d}");
            }
            // And again the same.
            assert_eq!(part(&from_xlsx(&back.bytes).unwrap().bytes, "content.xml").matches("ro:reflection").count(), c.matches("ro:reflection").count());
        }
    }
}
/// The usual cells are read whole, and tag by tag if something in them is not as usual: what is written is the same.
#[test]
fn plain_cells_are_written_the_same_both_ways() {
    let row = |n: usize| {
        format!(
            "<row r=\"{n}\"><c r=\"A{n}\" s=\"1\"><v>{n}.25</v></c><c r=\"B{n}\" t=\"str\"><f>A{n}&amp;\"x &lt;\"</f><v>{n}_x0041_</v></c><c r=\"C{n}\" s=\"1\"/><c r=\"D{n}\"/>\
             <c r=\"E{n}\"><f>A{n}*2</f><v>1e3</v></c><c r=\"F{n}\" t=\"b\"><v>1</v></c><c r=\"G{n}\" t=\"e\"><v>#DIV/0!</v></c><c r=\"H{n}\"><f></f><v></v></c><c r=\"I{n}\"><f>A1/0</f></c>\
             <c r=\"J{n}\" t=\"str\"><v>\u{f1} </v></c><c r=\"L{n}\" s=\"\" t=\"\"><v>nada</v></c><c r=\"$m{n}\"><v>5</v></c><c r=\"\"><v>6</v></c><c r=\"P{n}\" t=\"d\"><v>2024-02-03</v></c></row>"
        )
    };
    let x = format!("<sheetData>{}</sheetData>", (1..300).map(row).collect::<String>());
    let of = |x: &str| part(&crate::sheets::from_xlsx(&xlsx("", x, "")).unwrap().bytes, "content.xml");
    let o = of(&x);
    assert!(o.matches("<table:table-cell").count() > 299 * 10);
    assert_eq!(o, of(&x.replace("<c r=", "<c  r=")));
}
