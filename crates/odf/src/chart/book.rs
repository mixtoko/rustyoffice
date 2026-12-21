//! The workbook that carries the data of a chart outside a spreadsheet, so that Office can edit it.
use crate::sheets::{cell, escaped};
use std::io::{Cursor, Write};

/// Name of its only sheet.
pub(super) const SHEET: &str = "Sheet1";

pub(super) enum Value<'a> {
    Blank,
    Number(f64),
    Text(&'a str),
}

/// A workbook with those rows, from A1.
pub(super) fn write<'a>(rows: impl Iterator<Item = Vec<Value<'a>>>) -> Option<Vec<u8>> {
    const X: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    const T: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    const M: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const P: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    let mut sheet = format!("{X}<worksheet xmlns=\"{M}\"><sheetData>");
    for (f, r) in rows.enumerate() {
        sheet.push_str(&format!("<row r=\"{}\">", f + 1));
        for (c, v) in r.iter().enumerate() {
            let mut at = String::new();
            cell(&mut at, f as u32, c as u32);
            match v {
                Value::Blank => {}
                Value::Number(v) => sheet.push_str(&format!("<c r=\"{at}\"><v>{v}</v></c>")),
                Value::Text(t) => sheet.push_str(&format!("<c r=\"{at}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", escaped(t))),
            }
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    let parts = [
        ("[Content_Types].xml", format!("{X}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{T}.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{T}.worksheet+xml\"/></Types>")),
        ("_rels/.rels", format!("{X}<Relationships xmlns=\"{P}\"><Relationship Id=\"rId1\" Type=\"{R}/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>")),
        ("xl/workbook.xml", format!("{X}<workbook xmlns=\"{M}\" xmlns:r=\"{R}\"><sheets><sheet name=\"{SHEET}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", format!("{X}<Relationships xmlns=\"{P}\"><Relationship Id=\"rId1\" Type=\"{R}/worksheet\" Target=\"worksheets/sheet1.xml\"/></Relationships>")),
        ("xl/worksheets/sheet1.xml", sheet),
    ];
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let op = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (n, b) in parts {
        z.start_file(n, op).ok()?;
        z.write_all(b.as_bytes()).ok()?;
    }
    Some(z.finish().ok()?.into_inner())
}
