//! What only an XLSX has: saving it as ODS says that it does not go.
use ooxml::chart::preset;
use ooxml::Package;
use spreadsheet::{edit::Editor, Range};

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NOT_HERE: &str = "Los datos traídos de otros archivos se guardan en ODS sin decir de dónde vienen: no se podrán actualizar.";
const DRAWN: &str = "Lo que hay dibujado encima de un gráfico no se guarda en ODS.";
const VIEWS: &str = "Las vistas de hoja de cada persona y los mapas XML de Excel no se guardan en ODS.";

/// A workbook with a chart. `parts`: whose they are, their kind, their path and what they say.
fn said(parts: &[(&str, &str, &str, &str)]) -> Vec<String> {
    said_with(parts, "")
}
/// And `after`, the last thing in its sheet.
fn said_with(parts: &[(&str, &str, &str, &str)], after: &str) -> Vec<String> {
    let b = spreadsheet::blank::template("H").write().unwrap();
    let mut l = spreadsheet::Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "x".into()), (0, 1, "y".into()), (1, 0, "a".into()), (1, 1, "3".into())]).unwrap();
    e.insert_chart(&mut l, 0, Range::read("A1:B2").unwrap(), preset::COLUMNS).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    for (n, (of, kind, path, x)) in parts.iter().enumerate() {
        q.set(path, x.as_bytes().to_vec());
        let (dir, name) = of.rsplit_once('/').unwrap();
        let rels = format!("{dir}/_rels/{name}.rels");
        let was = q.part(&rels).map_or("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"></Relationships>".into(), |b| String::from_utf8(b).unwrap());
        let kind = if kind.contains(':') { kind.to_string() } else { format!("{R}/{kind}") };
        q.set(&rels, was.replace("</Relationships>", &format!("<Relationship Id=\"new{n}\" Type=\"{kind}\" Target=\"/{path}\"/></Relationships>")).into_bytes());
    }
    let sheet = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    q.set("xl/worksheets/sheet1.xml", sheet.replace("</worksheet>", &format!("{after}</worksheet>")).into_bytes());
    odf::sheets::from_xlsx(&q.write().unwrap()).unwrap().warnings
}

#[test]
fn what_does_not_go_is_said() {
    assert_eq!(said(&[]), [""; 0]);
    let main = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";
    // A query of Power Query, whose data are nowhere or are a table.
    let connections = format!("<connections {main}><connection id=\"1\" name=\"Query - Q\" type=\"5\"><dbPr connection=\"Provider=Microsoft.Mashup.OleDb.1;Location=Q\" command=\"SELECT * FROM [Q]\"/></connection></connections>");
    assert_eq!(said(&[("xl/workbook.xml", "connections", "xl/connections.xml", &connections)]), [NOT_HERE]);
    let shapes = "<c:userShapes xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/>";
    assert_eq!(said(&[("xl/charts/chart1.xml", "chartUserShapes", "xl/drawings/drawing9.xml", shapes)]), [DRAWN]);
    let views = "<namedSheetViews xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2019/namedsheetviews\"/>";
    assert_eq!(said(&[("xl/worksheets/sheet1.xml", "http://schemas.microsoft.com/office/2019/04/relationships/namedSheetView", "xl/namedSheetViews/namedSheetView1.xml", views)]), [VIEWS]);
    assert_eq!(said(&[("xl/workbook.xml", "xmlMaps", "xl/xmlMaps.xml", &format!("<MapInfo {main} SelectionNamespaces=\"\"/>"))]), [VIEWS]);
    for (x, n) in [("<a xmlns=\"urn:x\"><b>1</b></a>", 1), ("<a xmlns=\"urn:x\"><b/></a>", 0), ("<DataMashup xmlns=\"http://schemas.microsoft.com/DataMashup\">AAAA</DataMashup>", 0)] {
        let w = said(&[("xl/workbook.xml", "customXml", "customXml/item1.xml", x)]);
        assert!(w.len() == n && w.iter().all(|w| w.starts_with("Los datos XML propios del libro (customXml)")), "{w:?}");
    }
    assert_eq!(said_with(&[], &format!("<picture r:id=\"p\" xmlns:r=\"{R}\"/>")), ["La imagen de fondo de una hoja no se guarda en ODS."]);
}
