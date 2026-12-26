//! For the tests: a workbook with a picture inside a cell.
use ooxml::parts::add_part;
use ooxml::Package;

/// Puts a picture in B2 of a new workbook, as Excel writes it: `rich` is its rich value.
pub fn put(mut q: Package, png: &[u8], rich: &str) -> Vec<u8> {
    let w = q.primary().unwrap();
    let rd = "http://schemas.microsoft.com/office/spreadsheetml/2017/richdata";
    let parts: [(&str, String, &str, &str); 4] = [
        ("xl/metadata.xml", format!("<metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:xlrd=\"{rd}\"><metadataTypes count=\"2\"><metadataType name=\"XLDAPR\"/><metadataType name=\"XLRICHVALUE\"/></metadataTypes><futureMetadata name=\"XLRICHVALUE\" count=\"1\"><bk><extLst><ext uri=\"x\"><xlrd:rvb i=\"0\"/></ext></extLst></bk></futureMetadata><valueMetadata count=\"2\"><bk><rc t=\"1\" v=\"0\"/></bk><bk><rc t=\"2\" v=\"0\"/></bk></valueMetadata></metadata>"), "sheetMetadata", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml"),
        ("xl/richData/rdrichvalue.xml", format!("<rvData xmlns=\"{rd}\" count=\"1\">{rich}</rvData>"), "http://schemas.microsoft.com/office/2017/06/relationships/rdRichValue", "application/vnd.ms-excel.rdrichvalue+xml"),
        ("xl/richData/rdrichvaluestructure.xml", format!("<rvStructures xmlns=\"{rd}\" count=\"1\"><s t=\"_localImage\"><k n=\"_rvRel:LocalImageIdentifier\" t=\"i\"/><k n=\"CalcOrigin\" t=\"i\"/><k n=\"Text\" t=\"s\"/></s></rvStructures>"), "http://schemas.microsoft.com/office/2017/06/relationships/rdRichValueStructure", "application/vnd.ms-excel.rdrichvaluestructure+xml"),
        ("xl/richData/richValueRel.xml", "<richValueRels xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2022/richvaluerel\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><rel r:id=\"rId1\"/></richValueRels>".into(), "http://schemas.microsoft.com/office/2022/10/relationships/richValueRel", "application/vnd.ms-excel.richvaluerel+xml"),
    ];
    for (p, b, kind, content) in parts {
        add_part(&mut q, &w, p, b.into_bytes(), kind, content).unwrap();
    }
    add_part(&mut q, "xl/richData/richValueRel.xml", "xl/media/image1.png", png.to_vec(), "image", "image/png").unwrap();
    let s = "xl/worksheets/sheet1.xml";
    let x = String::from_utf8(q.part(s).unwrap()).unwrap();
    let rows = "<sheetData><row r=\"2\"><c r=\"A2\"><v>1</v></c><c r=\"B2\" t=\"e\" vm=\"2\"><v>#VALUE!</v></c></row><row r=\"3\"><c r=\"A3\"><v>0</v></c><c r=\"B3\" t=\"e\" vm=\"1\"><v>#VALUE!</v></c></row></sheetData>";
    let x = if x.contains("<sheetData/>") { x.replace("<sheetData/>", rows) } else { x.replace("<sheetData></sheetData>", rows) };
    assert!(x.contains("vm="), "{x}");
    q.set(s, x.into_bytes());
    q.write().unwrap()
}
