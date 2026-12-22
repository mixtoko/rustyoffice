//! The controls over the cells: a click on them, and how they look.
use super::data::DataAction;
use super::data_tools::Tool;
use super::tests::Bench;
use super::*;

fn book() -> Vec<u8> {
    let mut q = ::spreadsheet::blank::template("Hoja1");
    let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    q.set("xl/worksheets/sheet1.xml", s.replace("</worksheet>", &format!("<legacyDrawing xmlns:r=\"{r}\" r:id=\"v\"/></worksheet>")).into_bytes());
    q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"v\" Type=\"{r}/vmlDrawing\" Target=\"../drawings/v.vml\"/></Relationships>").into_bytes());
    let kinds = [("Checkbox", "<x:FmlaLink>$F$1</x:FmlaLink>"), ("Radio", ""), ("Button", ""), ("Label", ""), ("GBox", ""), ("Drop", "<x:FmlaRange>$F$1:$F$3</x:FmlaRange><x:Sel>1</x:Sel>"), ("List", "<x:FmlaRange>$F$1:$F$3</x:FmlaRange><x:Sel>2</x:Sel>"), ("Spin", ""), ("Scroll", ""), ("Edit", "")];
    let shapes: String = kinds.iter().enumerate().map(|(i, (k, more))| format!("<v:shape id=\"_x0000_s{i}\"><v:textbox><div>{k}</div></v:textbox><x:ClientData ObjectType=\"{k}\"><x:Anchor>1, 0, {0}, 0, 3, 0, {1}, 0</x:Anchor>{more}</x:ClientData></v:shape>", i * 2 + 1, i * 2 + 2)).collect();
    q.set("xl/drawings/v.vml", format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{shapes}</xml>").into_bytes());
    q.write().unwrap()
}

#[test]
fn a_click_on_each_one() {
    let dir = testdir::TempDir::new("controls-ui");
    std::fs::write(dir.join("a.xlsx"), book()).unwrap();
    let mut b = Bench::new();
    b.app.open(dir.join("a.xlsx"));
    b.wait();
    b.paint();
    let area = |b: &Bench, k: u16| b.app.areas.iter().find(|a| a.1 == Action::Data(DataAction::Tool(Tool::Control(k)))).map(|a| a.0);
    // The ones that are only drawn take no click.
    assert_eq!([0, 1, 2, 3, 5, 6].map(|k| area(&b, k).is_some()), [true, true, true, false, false, false]);
    let cell = |b: &mut Bench| {
        let v = b.app.sheet_view().unwrap();
        v.workbook.visible(&v.workbook.sheets[0], 0, 5)
    };
    for t in ["VERDADERO", "FALSO"] {
        let c = area(&b, 0).unwrap();
        b.click(c[0] + 5., c[1] + 5.);
        b.paint();
        assert_eq!(cell(&mut b), t);
    }
    let c = area(&b, 2).unwrap();
    b.click(c[0] + 5., c[1] + 5.);
    assert!(b.app.tabs[0].note.as_deref().unwrap_or_default().contains("macros"));
    // Undoing takes the cell back.
    b.key(Key::Char('z'), true);
    assert_eq!(cell(&mut b), "VERDADERO");
}
