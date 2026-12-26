//! Blank workbook.
use ooxml::tree::escape;
use ooxml::Package;

pub fn template(sheet: &str) -> Package {
    let mut n: String = sheet.chars().filter(|c| !"[]:*?/\\".contains(*c)).take(31).collect();
    n = n.trim_matches('\'').to_string();
    if n.trim().is_empty() {
        n = crate::labels::label("Hoja1").into();
    }
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const P: &str = "http://schemas.openxmlformats.org/package/2006";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    const T: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    Package::new(&[
        ("[Content_Types].xml", &format!("{X}<Types xmlns=\"{P}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{T}.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{T}.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{T}.styles+xml\"/><Override PartName=\"/xl/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/></Types>")),
        ("_rels/.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", &format!("{X}<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><bookViews><workbookView xWindow=\"0\" yWindow=\"0\" windowWidth=\"24000\" windowHeight=\"12000\"/></bookViews><sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>", escape(&n))),
        ("xl/_rels/workbook.xml.rels", &format!("{X}<Relationships xmlns=\"{P}/relationships\"><Relationship Id=\"rId1\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"{R}/styles\" Target=\"styles.xml\"/><Relationship Id=\"rIdTheme\" Type=\"{R}/theme\" Target=\"theme/theme1.xml\"/></Relationships>")),
        ("xl/worksheets/sheet1.xml", &blank_sheet()),
        ("xl/theme/theme1.xml", &crate::theme_edit::new_theme("Calibri")),
        ("xl/styles.xml", &format!("{X}<styleSheet xmlns=\"{M}\"><fonts count=\"1\"><font><sz val=\"11\"/><color theme=\"1\"/><name val=\"Calibri\"/><family val=\"2\"/><scheme val=\"minor\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>")),
    ])
}
/// The same with this many sheets, called as the first one and with the number that follows.
pub fn with_sheets(sheet: &str, n: u32) -> Package {
    let mut q = template(sheet);
    let text = |q: &mut Package, p: &str| q.part(p).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let base = sheet.trim_end_matches(|c: char| c.is_ascii_digit());
    let parts = ["[Content_Types].xml", "xl/workbook.xml", "xl/_rels/workbook.xml.rels"];
    let [mut types, mut book, mut rels] = parts.map(|p| text(&mut q, p));
    let before = |s: &mut String, end: &str, x: String| {
        if let Some(i) = s.find(end) {
            s.insert_str(i, &x);
        }
    };
    for k in 2..=n.min(255) {
        // rId2 is that of the styles.
        let id = k + 1;
        before(&mut types, "<Override PartName=\"/xl/styles.xml\"", format!("<Override PartName=\"/xl/worksheets/sheet{k}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"));
        before(&mut book, "</sheets>", format!("<sheet name=\"{}\" sheetId=\"{k}\" r:id=\"rId{id}\"/>", escape(&format!("{base}{k}"))));
        before(&mut rels, "</Relationships>", format!("<Relationship Id=\"rId{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{k}.xml\"/>"));
        q.set(&format!("xl/worksheets/sheet{k}.xml"), blank_sheet().into_bytes());
    }
    for (p, s) in parts.into_iter().zip([types, book, rels]) {
        q.set(p, s.into_bytes());
    }
    q
}
pub fn blank_sheet() -> String {
    let paper = ooxml::paper::PAPERS[ooxml::paper::usual() as usize].3;
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><dimension ref=\"A1\"/><sheetViews><sheetView workbookViewId=\"0\"/></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/><sheetData/><pageMargins left=\"0.7\" right=\"0.7\" top=\"0.75\" bottom=\"0.75\" header=\"0.3\" footer=\"0.3\"/><pageSetup paperSize=\"{paper}\" orientation=\"portrait\"/></worksheet>")
}
