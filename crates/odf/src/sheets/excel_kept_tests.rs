//! What only Excel says goes to an ODS and comes back, and nothing that is not known goes with it.
use super::super::tests_roundtrip::{has, part, round, sheet, xlsx};
use super::super::to_xlsx;
use super::*;
use ooxml::Package;

const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// `b` with those parts changed.
fn with(b: &[u8], parts: &[(&str, &dyn Fn(String) -> String)]) -> Vec<u8> {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    for (n, f) in parts {
        let x = q.part(n).map(|b| String::from_utf8(b).unwrap()).unwrap_or_default();
        q.set(n, f(x).into_bytes());
    }
    q.write().unwrap()
}
fn related(id: &str, kind: &str, to: &str) -> String {
    format!("<Relationship Id=\"{id}\" Type=\"{REL}/{kind}\" Target=\"{to}\"/>")
}
fn rels(inside: &str) -> String {
    format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{inside}</Relationships>")
}
/// The ODS with something else in the place of what it says of Excel, as an XLSX.
fn saying(ods: &[u8], from: &str, to: &str) -> Vec<u8> {
    let b = with(ods, &[("content.xml", &|x: String| {
        assert!(x.contains(from), "without {from}: {x}");
        x.replace(from, to)
    })]);
    to_xlsx(&b).unwrap().bytes
}

#[test]
fn what_a_sheet_says_before_and_after_its_cells() {
    let (_, x, w) = sheet(
        "<sheetPr codeName=\"Hoja1\" transitionEvaluation=\"1\"><tabColor theme=\"4\" tint=\"0.4\"/><pageSetUpPr autoPageBreaks=\"0\"/></sheetPr>\
         <sheetViews><sheetView showRuler=\"0\" showOutlineSymbols=\"0\" workbookViewId=\"0\"><selection activeCell=\"B2\" sqref=\"B2:C4 E1\"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\" thickBottom=\"1\"/><sheetData/>\
         <sheetProtection sheet=\"1\"/><protectedRanges><protectedRange sqref=\"A1\" name=\"Mine\" xr:uid=\"{1}\" xmlns:xr=\"u\"/></protectedRanges>\
         <dataConsolidate function=\"max\"><dataRefs count=\"1\"><dataRef ref=\"A1:B2\" sheet=\"S\"/></dataRefs></dataConsolidate>\
         <mergeCells count=\"1\"><mergeCell ref=\"A5:B5\"/></mergeCells>\
         <dataValidations count=\"1\" disablePrompts=\"1\"><dataValidation type=\"whole\" imeMode=\"on\" sqref=\"A1\"><formula1>1</formula1><formula2>5</formula2></dataValidation></dataValidations>\
         <pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/><pageSetup copies=\"3\" orientation=\"portrait\"/><headerFooter scaleWithDoc=\"0\"><oddHeader>&amp;C&amp;O&amp;HBig&amp;H&amp;O&amp;K04+040light</oddHeader></headerFooter>\
         <cellWatches><cellWatch r=\"A1\"/></cellWatches><ignoredErrors><ignoredError sqref=\"A1:A9\" numberStoredAsText=\"1\"/></ignoredErrors>",
    );
    assert_eq!(w.len(), 1, "{w:?}");
    // In the order that Excel wants.
    let all = [
        "<sheetPr codeName=\"Hoja1\" transitionEvaluation=\"1\"><tabColor theme=\"4\" tint=\"0.4\"/><pageSetUpPr autoPageBreaks=\"0\"/></sheetPr>",
        "<dimension",
        " showRuler=\"0\" showOutlineSymbols=\"0\"><selection activeCell=\"B2\" sqref=\"B2:C4 E1\"/>",
        "thickBottom=\"1\"",
        "<sheetData",
        "<sheetProtection",
        "<protectedRanges><protectedRange sqref=\"A1\" name=\"Mine\"/></protectedRanges>",
        "<dataConsolidate function=\"max\">",
        "<mergeCells",
        "<dataValidations count=\"1\" disablePrompts=\"1\"><dataValidation type=\"whole\" operator=\"between\" imeMode=\"on\"",
        " copies=\"3\"",
        "<headerFooter scaleWithDoc=\"0\"><oddHeader>&amp;C&amp;O&amp;HBig&amp;O&amp;H&amp;K04+040light</oddHeader>",
        "<cellWatches><cellWatch r=\"A1\"/></cellWatches><ignoredErrors>",
    ];
    has(&x, &all);
    let places: Vec<usize> = all.iter().map(|a| x.find(a).unwrap()).collect();
    assert!(places.is_sorted(), "{places:?}: {x}");
    // The usual says nothing.
    let (o, _, _) = sheet("<sheetPr><pageSetUpPr autoPageBreaks=\"1\"/></sheetPr><sheetViews><sheetView showRuler=\"1\" workbookViewId=\"0\"><selection activeCell=\"B2\" sqref=\"B2\"/></sheetView></sheetViews><sheetData/>");
    assert!(!part(&o, "content.xml").contains("ro:excel"));
}

#[test]
fn what_a_workbook_and_its_names_say() {
    let b = with(&xlsx("", "<sheetData/>", ""), &[("xl/workbook.xml", &|x| {
        let x = x.replace("<sheets>", "<fileSharing readOnlyRecommended=\"1\" userName=\"Ana\"/><workbookPr codeName=\"Libro\" filterPrivacy=\"1\"/><workbookProtection lockWindows=\"1\"/><bookViews><workbookView showSheetTabs=\"0\" tabRatio=\"300\"/></bookViews><sheets>");
        x.replace("</workbook>", "<functionGroups><functionGroup name=\"Mine\"/></functionGroups><definedNames><definedName name=\"M\" function=\"1\" shortcutKey=\"k\" description=\"a &lt; b\">S!$A$1</definedName></definedNames><calcPr calcMode=\"autoNoTable\" fullPrecision=\"0\" refMode=\"R1C1\"/></workbook>")
    })]);
    let (o, x, w) = round(&b);
    assert_eq!(w, Vec::<String>::new());
    has(&part(&o, "content.xml"), &["table:precision-as-shown=\"true\""]);
    has(&part(&o, "settings.xml"), &["config:name=\"LoadReadonly\" config:type=\"boolean\">true<"]);
    assert!(!part(&o, "content.xml").contains("Ana"));
    let x = part(&x, "xl/workbook.xml");
    let all = [
        "<fileSharing readOnlyRecommended=\"1\"/><workbookPr filterPrivacy=\"1\" codeName=\"Libro\"/>",
        "<workbookProtection lockWindows=\"1\"/><bookViews><workbookView",
        " showSheetTabs=\"0\" tabRatio=\"300\"/>",
        "</sheets><functionGroups><functionGroup name=\"Mine\"/></functionGroups><definedNames>",
        "description=\"a &lt; b\" function=\"1\" shortcutKey=\"k\">S!$A$1<",
        "<calcPr calcId=\"191029\" fullPrecision=\"0\" calcMode=\"autoNoTable\" refMode=\"R1C1\"/>",
    ];
    has(&x, &all);
    // Without it, what another program says of the same.
    let plain = with(&o, &[("content.xml", &|x| x.split_once(" ro:excel=\"").map(|(a, b)| a.to_string() + b.split_once('"').unwrap().1).unwrap())]);
    has(&part(&to_xlsx(&plain).unwrap().bytes, "xl/workbook.xml"), &["<fileSharing readOnlyRecommended=\"1\"/><workbookPr"]);
}

#[test]
fn how_a_cell_looks() {
    let styles = "<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Aptos\"/><family val=\"2\"/><charset val=\"238\"/><scheme val=\"minor\"/></font><font><sz val=\"11\"/><name val=\"Arial\"/><scheme val=\"minor\"/></font></fonts>\
        <fills count=\"4\"><fill/><fill/><fill><patternFill patternType=\"darkUp\"><fgColor theme=\"4\" tint=\"-0.25\"/><bgColor indexed=\"13\"/></patternFill></fill><fill><gradientFill degree=\"90\"><stop position=\"0\"><color rgb=\"FF112233\"/></stop><stop position=\"1\"><color theme=\"0\"/></stop></gradientFill></fill></fills>\
        <borders count=\"1\"><border/></borders><cellXfs count=\"4\"><xf/><xf fillId=\"2\"/><xf fillId=\"3\" fontId=\"1\"/><xf quotePrefix=\"1\"/></cellXfs>\
        <dxfs count=\"1\"><dxf><fill><patternFill patternType=\"lightUp\"><fgColor rgb=\"FFFF0000\"/><bgColor rgb=\"FFFFFF00\"/></patternFill></fill></dxf></dxfs>";
    let data = "<sheetData><row r=\"1\"><c r=\"A1\" s=\"1\"><v>1</v></c><c r=\"B1\" s=\"2\"><v>1</v></c><c r=\"C1\" s=\"3\"><v>1</v></c></row></sheetData><conditionalFormatting sqref=\"A1\"><cfRule type=\"expression\" dxfId=\"0\" priority=\"1\"><formula>A1=1</formula></cfRule></conditionalFormatting>";
    let t = ooxml::theme::Theme::default();
    let theme = ooxml::theme::xml("Office", &t.colors, "Aptos Display", "Aptos");
    let b = with(&xlsx(styles, data, ""), &[("xl/theme/theme1.xml", &|_| theme.clone()), ("xl/_rels/workbook.xml.rels", &|x| x.replace("</Relationships>", &(related("rId3", "theme", "theme/theme1.xml") + "</Relationships>")))]);
    let (o, x, w) = round(&b);
    assert_eq!(w, ["Las tramas y los degradados de las celdas se guardan, pero otros programas los enseñan como un color liso."]);
    has(&part(&x, "xl/theme/theme1.xml"), &["\"Aptos Display\"", "\"Aptos\""]);
    let x = part(&x, "xl/styles.xml");
    has(
        &x,
        &[
            "<name val=\"Aptos\"/><family val=\"2\"/><charset val=\"238\"/><scheme val=\"minor\"/></font>",
            "<name val=\"Arial\"/></font>",
            "<patternFill patternType=\"darkUp\"><fgColor theme=\"4\" tint=\"-0.25\"/><bgColor rgb=\"FFFFFF00\"/></patternFill>",
            "<gradientFill degree=\"90\"><stop position=\"0\"><color rgb=\"FF112233\"/></stop><stop position=\"1\"><color theme=\"0\"/></stop></gradientFill>",
            " quotePrefix=\"1\"",
            "<dxf><fill><patternFill patternType=\"lightUp\"><fgColor rgb=\"FFFF0000\"/><bgColor rgb=\"FFFFFF00\"/></patternFill></fill></dxf>",
        ],
    );
    // Only one of the cells has it.
    assert_eq!(x.matches("quotePrefix").count(), 1);
    let odd = saying(&o, "&lt;gradientFill degree=&quot;90&quot;&gt;", "&lt;gradientFill odd:degree=&quot;90&quot;&gt;");
    assert!(!part(&odd, "xl/styles.xml").contains("gradientFill"));
}

#[test]
fn filters_that_are_only_of_excel() {
    let a = "<filterColumn colId=\"0\" hiddenButton=\"1\"><filters><dateGroupItem year=\"2024\" dateTimeGrouping=\"year\"/></filters></filterColumn><filterColumn colId=\"1\"><dynamicFilter type=\"thisMonth\" val=\"45292\" maxVal=\"45323\"/></filterColumn>";
    let sort = "<sortState ref=\"A2:B9\"><sortCondition descending=\"1\" ref=\"B2:B9\"/></sortState>";
    let (o, x, w) = sheet(&format!("<sheetData/><autoFilter ref=\"A1:B9\">{a}{sort}</autoFilter>"));
    assert_eq!(w, ["Los filtros como «este mes» o «por encima de la media» se guardan, pero otros programas los enseñan con las fechas o la media de ahora."]);
    has(&x, &[&format!("<autoFilter ref=\"A1:B9\">{a}{sort}</autoFilter>")]);
    // Over other cells it is that of the ODS.
    let x = part(&saying(&o, "autoFilter ref=&quot;A1:B9&quot;", "autoFilter ref=&quot;A1:B8&quot;"), "xl/worksheets/sheet1.xml");
    assert!(x.contains("<autoFilter ref=\"A1:B9\"><filterColumn") && !x.contains("dateGroupItem"), "{x}");
    let icons = "<sheetData/><autoFilter ref=\"A1:B9\"><filterColumn colId=\"1\"><iconFilter iconSet=\"3Arrows\" iconId=\"0\"/></filterColumn></autoFilter>";
    let (_, x, w) = sheet(icons);
    has(&x, &["<iconFilter iconSet=\"3Arrows\" iconId=\"0\"/>"]);
    assert_eq!(w, ["Los filtros por icono se guardan, pero otros programas no los enseñan: las filas siguen ocultas."]);
    // The number of a format is another one when it comes back.
    let (o, _, _) = sheet("<sheetData/><autoFilter ref=\"A1:B9\"><filterColumn colId=\"1\" hiddenButton=\"1\"><colorFilter dxfId=\"0\"/></filterColumn></autoFilter>");
    assert!(!part(&o, "content.xml").contains("ro:excel"));
}

#[test]
fn tables_with_a_style_of_the_workbook() {
    let styles = "<dxfs count=\"2\"><dxf/><dxf><font><b/><color theme=\"1\"/></font><fill><patternFill><bgColor rgb=\"FF00FF00\"/></patternFill></fill></dxf></dxfs>\
        <tableStyles count=\"1\" defaultTableStyle=\"My &quot;style&quot;\"><tableStyle name=\"My &quot;style&quot;\" pivot=\"0\" count=\"2\"><tableStyleElement type=\"headerRow\" dxfId=\"1\"/><tableStyleElement type=\"firstRowStripe\" size=\"2\"/></tableStyle></tableStyles>";
    let table = "<table xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" id=\"1\" name=\"T\" displayName=\"T\" ref=\"A1:B3\"><autoFilter ref=\"A1:B3\"/><sortState ref=\"A2:B3\"><sortCondition ref=\"A2:A3\"/></sortState><tableColumns count=\"2\"><tableColumn id=\"1\" name=\"a\"/><tableColumn id=\"2\" name=\"b\"/></tableColumns>\
        <tableStyleInfo name=\"My &quot;style&quot;\" showRowStripes=\"1\"/><extLst><ext uri=\"{504A1905-F514-4f6f-8877-14C23A59335A}\" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\"><x14:table altText=\"What it is\" altTextSummary=\"More\"/></ext></extLst></table>";
    let b = with(
        &xlsx(styles, "<sheetData/><tableParts count=\"1\"><tablePart r:id=\"rId1\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"/></tableParts>", ""),
        &[("xl/tables/table1.xml", &|_| table.into()), ("xl/worksheets/_rels/sheet1.xml.rels", &|_| rels(&related("rId1", "table", "../tables/table1.xml")))],
    );
    let (o, x, w) = round(&b);
    assert_eq!(w, ["Los estilos de tabla propios del libro se guardan, pero otros programas enseñan la tabla sin estilo."]);
    has(&part(&x, "xl/tables/table1.xml"), &["<autoFilter ref=\"A1:B3\"/><sortState ref=\"A2:B3\"><sortCondition ref=\"A2:A3\"/></sortState><tableColumns", "<tableStyleInfo name=\"My &quot;style&quot;\"", "altText=\"What it is\" altTextSummary=\"More\""]);
    has(
        &part(&x, "xl/styles.xml"),
        &[
            "<font><b/><color theme=\"1\"/></font><fill><patternFill><bgColor rgb=\"FF00FF00\"/></patternFill></fill></dxf>",
            " defaultTableStyle=\"My &quot;style&quot;\" defaultPivotStyle=\"PivotStyleLight16\"><tableStyle name=\"My &quot;style&quot;\" pivot=\"0\" count=\"2\"><tableStyleElement type=\"headerRow\" dxfId=\"0\"/><tableStyleElement type=\"firstRowStripe\" size=\"2\"/></tableStyle></tableStyles>",
        ],
    );
    // One that is not there is none.
    let odd = saying(&o, "&lt;style name=&quot;My", "&lt;style name=&quot;Your");
    assert!(!part(&odd, "xl/tables/table1.xml").contains("style&quot;"));
}

#[test]
fn rules_of_a_conditional_format() {
    let rule = |more: &str| format!("<cfRule type=\"expression\" {more}><formula>A1=1</formula></cfRule>");
    let formats = format!(
        "<sheetData/><conditionalFormatting sqref=\"A1:A9\">{}{}{}</conditionalFormatting><conditionalFormatting sqref=\"B1\">{}</conditionalFormatting>\
         <conditionalFormatting sqref=\"C1:C9\"><cfRule type=\"colorScale\" priority=\"5\"><colorScale><cfvo type=\"min\"/><cfvo type=\"max\"/><color theme=\"5\"/><color rgb=\"FF00FF00\"/></colorScale></cfRule></conditionalFormatting>\
         <conditionalFormatting sqref=\"D1:D9\"><cfRule type=\"dataBar\" priority=\"6\"><dataBar><cfvo type=\"min\"/><cfvo type=\"max\"/><color theme=\"4\" tint=\"0.4\"/></dataBar><extLst><ext uri=\"x\"><x14:id>{{1}}</x14:id></ext></extLst></cfRule></conditionalFormatting>\
         <extLst><ext uri=\"{{78C0D931-6437-407d-A8EE-F0AAD7539E65}}\"><x14:conditionalFormattings><x14:conditionalFormatting><x14:cfRule type=\"dataBar\" id=\"{{1}}\"><x14:dataBar border=\"1\" direction=\"rightToLeft\" negativeBarBorderColorSameAsPositive=\"0\"><x14:cfvo type=\"autoMin\"/><x14:cfvo type=\"autoMax\"/><x14:borderColor rgb=\"FF010203\"/><x14:negativeFillColor rgb=\"FFFF0000\"/><x14:negativeBorderColor rgb=\"FF040506\"/><x14:axisColor rgb=\"FF000000\"/></x14:dataBar></x14:cfRule><xm:sqref>D1:D9</xm:sqref></x14:conditionalFormatting>\
         <x14:conditionalFormatting><x14:cfRule type=\"iconSet\" priority=\"7\" id=\"{{2}}\"><x14:iconSet iconSet=\"3Arrows\" custom=\"1\"><x14:cfvo type=\"percent\"><xm:f>0</xm:f></x14:cfvo><x14:cfvo type=\"percent\"><xm:f>33</xm:f></x14:cfvo><x14:cfvo type=\"percent\"><xm:f>67</xm:f></x14:cfvo><x14:cfIcon iconSet=\"3Flags\" iconId=\"0\"/><x14:cfIcon iconSet=\"NoIcons\" iconId=\"0\"/><x14:cfIcon iconSet=\"3Stars\" iconId=\"2\"/></x14:iconSet></x14:cfRule><xm:sqref>E1:E9</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst>",
        rule("priority=\"2\""),
        rule("priority=\"3\" stopIfTrue=\"1\""),
        rule("priority=\"4\""),
        rule("priority=\"1\"")
    );
    let (_, x, w) = sheet(&formats);
    assert_eq!(w, ["Los iconos elegidos uno a uno en un formato condicional se guardan, pero otros programas enseñan los de su juego."]);
    // The one that goes first is that of B1; and only one stops.
    let at = |s: &str| x.find(s).unwrap_or_else(|| panic!("without {s}: {x}"));
    assert!(at("sqref=\"B1\"") < at("sqref=\"A1:A9\""));
    assert_eq!(x.matches("stopIfTrue").count(), 1);
    has(
        &x,
        &[
            "<color theme=\"5\"/><color rgb=\"FF00FF00\"/></colorScale>",
            "<color theme=\"4\" tint=\"0.4\"/></dataBar>",
            " direction=\"rightToLeft\" border=\"1\" negativeBarBorderColorSameAsPositive=\"0\">",
            "<x14:borderColor rgb=\"FF010203\"/><x14:negativeFillColor rgb=\"FFFF0000\"/><x14:negativeBorderColor rgb=\"FF040506\"/><x14:axisColor",
            "custom=\"1\"",
            "<x14:cfIcon iconSet=\"3Flags\" iconId=\"0\"/><x14:cfIcon iconSet=\"NoIcons\" iconId=\"0\"/><x14:cfIcon iconSet=\"3Stars\" iconId=\"2\"/></x14:iconSet>",
        ],
    );
}

#[test]
fn notes_with_letters_of_several_kinds() {
    let notes = "<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors><author>Ana</author></authors><commentList><comment ref=\"A1\" authorId=\"0\"><text><r><rPr><b/><sz val=\"9\"/><rFont val=\"Tahoma\"/></rPr><t>Ana:</t></r><r><rPr><sz val=\"9\"/><rFont val=\"Tahoma\"/></rPr><t xml:space=\"preserve\">\nsays  this</t></r></text></comment></commentList></comments>";
    let vml = "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><v:shape id=\"s1\" type=\"#_x0000_t202\" fillcolor=\"#ff0000 [10]\"><x:ClientData ObjectType=\"Note\"><x:Locked>False</x:Locked><x:TextHAlign>Center</x:TextHAlign><x:Row>0</x:Row><x:Column>0</x:Column></x:ClientData></v:shape></xml>";
    let b = with(
        &xlsx("", "<sheetData/><legacyDrawing r:id=\"rId2\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"/>", ""),
        &[("xl/comments1.xml", &|_| notes.into()), ("xl/v.vml", &|_| vml.into()), ("xl/worksheets/_rels/sheet1.xml.rels", &|_| rels(&(related("rId1", "comments", "../comments1.xml") + &related("rId2", "vmlDrawing", "../v.vml"))))],
    );
    let (o, x, w) = round(&b);
    assert_eq!(w, Vec::<String>::new());
    has(&part(&o, "content.xml"), &["draw:fill-color=\"#ff0000\"", ">Ana:</text:span></text:p><text:p><text:span"]);
    has(&part(&x, "xl/comments1.xml"), &["<r><rPr><b/><sz val=\"9\"/><rFont val=\"Tahoma\"/></rPr><t xml:space=\"preserve\">Ana:&#10;</t></r><r><rPr><sz val=\"9\"/><rFont val=\"Tahoma\"/></rPr><t xml:space=\"preserve\">says  this</t></r>"]);
    let v = Package::from_bytes(x.clone()).unwrap().names().find(|n| n.ends_with(".vml")).unwrap().to_string();
    has(&part(&x, &v), &["fillcolor=\"#ff0000\"", "<x:Locked>False</x:Locked><x:TextHAlign>Center</x:TextHAlign>"]);
}

#[test]
fn nothing_else_goes_with_them() {
    let (o, _, _) = sheet("<sheetPr codeName=\"Hoja1\"/><sheetData/><ignoredErrors><ignoredError sqref=\"A1\" evalError=\"1\"/></ignoredErrors>");
    let from = "&lt;ignoredErrors&gt;";
    for odd in ["&lt;legacyDrawing r:id=&quot;rId1&quot;/&gt;", "&lt;ignoredErrors r:id=&quot;rId9&quot;&gt;", "&lt;extLst&gt;&lt;/extLst&gt;&lt;ignoredErrors&gt;", "&lt;ignoredErrors&gt;&lt;a:b&gt;&lt;/a:b&gt;", "&lt;"] {
        let x = part(&saying(&o, from, odd), "xl/worksheets/sheet1.xml");
        assert!(!x.contains("rId") && !x.contains("extLst") && !x.contains("a:b"), "{odd}: {x}");
    }
    let deep = "&lt;ignoredErrors&gt;".repeat(3000);
    let _ = saying(&o, from, &deep);
    for s in ["", "4", "12", "4 9", "x 1", "4 nan"] {
        assert!(theme(Some(s)).is_none_or(|t| t == " theme=\"4\""), "{s}");
    }
    assert_eq!(font_xlsx("charset=300 family=99 scheme=minor", "A", &["B".into(), "C".into()]), "");
}

#[test]
fn who_made_the_document() {
    let app = "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Company>Ours &amp; co</Company><Manager>Eva</Manager><HyperlinkBase>http://x/</HyperlinkBase></Properties>";
    let core = "<cp:version>1.2</cp:version><cp:lastPrinted>2024-01-02T03:04:05Z</cp:lastPrinted>";
    let b = with(&xlsx("", "<sheetData/>", core), &[("docProps/app.xml", &|_| app.into())]);
    let (o, x, _) = round(&b);
    has(&part(&o, "meta.xml"), &["<meta:print-date>2024-01-02T03:04:05</meta:print-date>", "<meta:user-defined meta:name=\"Company\">Ours &amp; co<"]);
    has(&part(&x, "docProps/core.xml"), &["<cp:lastPrinted>2024-01-02T03:04:05Z</cp:lastPrinted>", "<cp:version>1.2<"]);
    has(&part(&x, "docProps/app.xml"), &["<Company>Ours &amp; co</Company><Manager>Eva</Manager><HyperlinkBase>http://x/</HyperlinkBase>"]);
}

#[test]
fn what_an_ods_says_of_whole_sheets() {
    let (o, _, _) = sheet("<sheetData/>");
    let to = |f: &dyn Fn(String) -> String| to_xlsx(&with(&o, &[("content.xml", f)])).unwrap();
    // A sheet that is not printed stays so, unless it has an area.
    let x = to(&|x| x.replacen("<table:table ", "<table:table table:print=\"false\" ", 1)).bytes;
    let (back, w) = crate::sheets::from_xlsx(&x).map(|c| (c.bytes, c.warnings)).unwrap();
    assert!(part(&back, "content.xml").contains(" table:print=\"false\"") && w.is_empty());
    // What is lost is said, once.
    let both = "<table:consolidation/><table:label-ranges/><table:dde-links/></office:spreadsheet>";
    let w = to(&|x| x.replace("</office:spreadsheet>", both)).warnings;
    assert!(w.len() == 2 && w[0].starts_with("La consolidación") && w[1].starts_with("Los enlaces de hojas"), "{w:?}");
}
