//! Array formulas. ODS has only the classic ones, over a fixed range: a dynamic one is written
//! as such, which is what LibreOffice understands, with a mark of this program.
use ooxml::xml::{Ev, Reader};
use std::collections::HashMap;

/// Cells of each array of a sheet of Excel, by its first cell.
pub(super) type Ranges = HashMap<String, String>;

/// The arrays of a sheet, without reading it whole.
pub(super) fn ranges(data: &mut dyn std::io::Read) -> Result<Ranges, ooxml::Error> {
    let mut l = Reader::new(data)?;
    let mut o = Ranges::new();
    // What is damaged is left for whoever reads the cells.
    while let Ok(ev) = l.next() {
        match ev {
            Ev::Open if l.name() == b"f" && l.attr_bool(b"t") == Some(b"array") => {
                let Some(x) = l.attr("ref") else { continue };
                if let Some((a, _)) = x.split_once(':') {
                    o.insert(a.into(), x.to_string());
                }
            }
            Ev::End => break,
            _ => {}
        }
    }
    Ok(o)
}
/// `A1#` has no equivalent: the cells it has now. Nothing if the formula does not use it.
pub(super) fn resolved(f: &str, here: &str, all: &HashMap<String, Ranges>) -> Option<String> {
    const NAME: &str = "_XLFN.ANCHORARRAY(";
    let u = f.to_ascii_uppercase();
    let mut o = String::new();
    let mut at = 0;
    while let Some(i) = u[at..].find(NAME).map(|i| i + at) {
        let begin = i + NAME.len();
        let end = begin + f[begin..].find(')')?;
        let whole = &f[begin..end];
        let (sheet, cell) = whole.rsplit_once('!').map_or((None, whole), |(h, c)| (Some(h), c));
        let name = sheet.map_or(here.to_string(), |h| h.trim_matches('\'').replace("''", "'"));
        let r = all.get(&name.to_lowercase())?.get(&cell.replace('$', "").to_ascii_uppercase());
        o.push_str(&f[at..i]);
        if let Some(h) = sheet {
            o.push_str(h);
            o.push('!');
        }
        o.push_str(r.map_or(cell, |r| r));
        at = end + 1;
    }
    (at > 0).then(|| o + &f[at..])
}

/// `xl/metadata.xml` with the mark of the dynamic arrays, `cm="1"`.
pub(super) const METADATA: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<metadata xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:xda=\"http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray\"><metadataTypes count=\"1\"><metadataType name=\"XLDAPR\" minSupportedVersion=\"120000\" copy=\"1\" pasteAll=\"1\" pasteValues=\"1\" merge=\"1\" splitFirst=\"1\" rowColShift=\"1\" clearFormats=\"1\" clearComments=\"1\" assign=\"1\" coerce=\"1\" cellMeta=\"1\"/></metadataTypes><futureMetadata name=\"XLDAPR\" count=\"1\"><bk><extLst><ext uri=\"{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}\"><xda:dynamicArrayProperties fDynamic=\"1\" fCollapsed=\"0\"/></ext></extLst></bk></futureMetadata><cellMetadata count=\"1\"><bk><rc t=\"1\" v=\"0\"/></bk></cellMetadata></metadata>";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_references_get_their_cells() {
        let r = ranges(&mut &b"<s><c r=\"C1\" cm=\"1\"><f t=\"array\" ref=\"C1:C3\">x</f></c><c><f ref=\"D1:E2\" t=\"array\">y</f></c><c><f t=\"array\" ref=\"F1\">z</f></c></s>"[..]).unwrap();
        assert_eq!((r.len(), r["C1"].as_str(), r["D1"].as_str()), (2, "C1:C3", "D1:E2"));
        let all = HashMap::from([("a b".to_string(), r)]);
        assert_eq!(resolved("SUM(_xlfn.ANCHORARRAY(C1))+1", "A b", &all).unwrap(), "SUM(C1:C3)+1");
        assert_eq!(resolved("_xlfn.ANCHORARRAY('A b'!$D$1)*_xlfn.ANCHORARRAY(F1)", "a b", &all).unwrap(), "'A b'!D1:E2*F1");
        assert_eq!(resolved("SUM(C1)", "a b", &all), None);
        // As LibreOffice writes it when it comes from Excel.
        assert_eq!(super::super::formulas::to_excel("of:=_xlfn.anchorarray([.C1])*10").unwrap(), "_xlfn.ANCHORARRAY(C1)*10");
    }
    #[test]
    fn arrays_of_impossible_size() {
        let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\"";
        let cell = "<table:table-row><table:table-cell table:formula=\"of:=1+1\" table:number-matrix-columns-spanned=\"4294967295\" table:number-matrix-rows-spanned=\"4294967295\" office:value-type=\"float\" office:value=\"2\"/></table:table-row>";
        let x = format!("<office:document {ns} office:mimetype=\"application/vnd.oasis.opendocument.spreadsheet\"><office:body><office:spreadsheet><table:table table:name=\"S\">{cell}{cell}</table:table></office:spreadsheet></office:body></office:document>");
        let b = crate::sheets::to_xlsx(x.as_bytes()).unwrap().bytes;
        let l = spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(l.visible(&l.sheets[0], 1, 0), "2");
    }
    #[test]
    fn dynamic_arrays_go_to_ods_and_back() {
        use spreadsheet::{edit::Editor, Workbook};
        let b = spreadsheet::blank::template("Uno").write().unwrap();
        let open = |b: &[u8]| Workbook::from_package(&mut ooxml::Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap();
        let mut l = open(&b);
        let mut e = Editor::new(b, false).unwrap();
        ooxml::regional::with_regional(ooxml::regional::Regional::EnUs, || {
            let v = [(0, 0, "3"), (1, 0, "1"), (0, 2, "=A1:A2*2"), (0, 3, "=C1#+1"), (0, 4, "=SUM(D1#)")];
            e.write(&mut l, 0, v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect()).unwrap();
            e.write_array(&mut l, 0, spreadsheet::Range::read("G1:G2").unwrap(), "=A1:A2*3").unwrap();
        });
        let x = e.bytes(&l).unwrap();
        let ods = crate::sheets::from_xlsx(&x).unwrap().bytes;
        let content = String::from_utf8(ooxml::Package::from_bytes(ods.clone()).unwrap().part("content.xml").unwrap().to_vec()).unwrap();
        assert!(content.contains("table:formula=\"of:=[.C1:.C2]+1\"") && !content.contains("table:formula=\"of:=COM.MICROSOFT.ANCHORARRAY"), "{content}");
        let r = open(&crate::sheets::to_xlsx(&ods).unwrap().bytes);
        for (f, c) in [(0, 2), (1, 2), (0, 3), (1, 3), (0, 4), (0, 6), (1, 6)] {
            let (a, b) = (&l.sheets[0], &r.sheets[0]);
            assert_eq!(l.visible(a, f, c), r.visible(b, f, c));
            assert_eq!(a.array(f, c).map(|a| (a.range, a.fill)), b.array(f, c).map(|a| (a.range, a.fill)));
            assert_eq!(l.editable(a, f, c), r.editable(b, f, c));
        }
    }
}
