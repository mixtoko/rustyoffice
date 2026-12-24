use crate::controls::{Control, State};
use crate::edit::{Axis2, Editor};
use crate::{Range, Workbook};
use ooxml::xml::Node;
use ooxml::Package;

const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Two sheets as Excel writes them: the first has a check box that changes `D4` of its own and
/// a list of the other one; what each says is in the drawing, in its part, in the sheet and in
/// the copy of the DrawingML.
pub(crate) fn book(marks: &str) -> (Workbook, Editor) {
    let mut q = crate::blank::template("Uno");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.rename(&mut l, 1, "Dos").unwrap();
    e.write(&mut l, 1, (0..4).map(|f| (f, 0, format!("n{f}"))).collect()).unwrap();
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let part = "xl/worksheets/sheet1.xml";
    let s = String::from_utf8(q.part(part).unwrap()).unwrap();
    let point = |t: &str, c: u32, f: u32| format!("<{t}><xdr:col>{c}</xdr:col><xdr:colOff>9525</xdr:colOff><xdr:row>{f}</xdr:row><xdr:rowOff>19050</xdr:rowOff></{t}>");
    let ones = [(1025, "CheckBox", "Checkbox", "$D$4", "", 5), (1026, "Drop", "Drop", "Dos!$B$2", "Dos!$A$1:$A$4", 8)];
    let (mut list, mut shapes, mut drawing, mut own) = (String::new(), String::new(), String::new(), String::new());
    for (id, object, kind, link, source, f) in ones {
        list += &format!("<mc:AlternateContent><mc:Choice Requires=\"x14\"><control shapeId=\"{id}\" r:id=\"c{id}\" name=\"C {id}\"><controlPr defaultSize=\"0\" autoFill=\"0\"><anchor moveWithCells=\"1\">{}{}</anchor></controlPr></control></mc:Choice></mc:AlternateContent>", point("from", 1, f), point("to", 3, f + 2));
        let more = if source.is_empty() { String::new() } else { format!("<x:FmlaRange>{source}</x:FmlaRange>") };
        shapes += &format!("<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t201\"><v:textbox><div>Uno<br>más</div></v:textbox><x:ClientData ObjectType=\"{kind}\">{marks}<x:Anchor>\n    1, 1, {f}, 2, 3, 1, {}, 2</x:Anchor><x:FmlaMacro>[0]!A1</x:FmlaMacro>{more}<x:FmlaLink>{link}</x:FmlaLink></x:ClientData></v:shape>", f + 2);
        drawing += &format!("<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\"><xdr:twoCellAnchor editAs=\"oneCell\">{}{}<xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"{id}\" name=\"C\" hidden=\"1\"><a:extLst><a:ext uri=\"{{63B3BB69-23CF-44E3-9099-C40C66FF867C}}\"><a14:compatExt spid=\"_x0000_s{id}\"/></a:ext></a:extLst></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr/></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></mc:Choice><mc:Fallback/></mc:AlternateContent>", point("xdr:from", 1, f), point("xdr:to", 3, f + 2));
        own += &format!("<Relationship Id=\"c{id}\" Type=\"{R}/ctrlProp\" Target=\"../ctrlProps/ctrlProp{id}.xml\"/>");
        let more = if source.is_empty() { String::new() } else { format!(" fmlaRange=\"{source}\"") };
        q.set(&format!("xl/ctrlProps/ctrlProp{id}.xml"), format!("<formControlPr xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" objectType=\"{object}\" fmlaLink=\"{link}\"{more}/>").into_bytes());
    }
    let mc = "xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"";
    q.set(part, s.replace("</worksheet>", &format!("<drawing xmlns:r=\"{R}\" r:id=\"d\"/><legacyDrawing xmlns:r=\"{R}\" r:id=\"v\"/><mc:AlternateContent {mc} xmlns:r=\"{R}\" xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\"><mc:Choice Requires=\"x14\"><controls>{list}</controls></mc:Choice></mc:AlternateContent></worksheet>")).into_bytes());
    q.set("xl/worksheets/_rels/sheet1.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"v\" Type=\"{R}/vmlDrawing\" Target=\"../drawings/v.vml\"/><Relationship Id=\"d\" Type=\"{R}/drawing\" Target=\"../drawings/drawing1.xml\"/>{own}</Relationships>").into_bytes());
    q.set("xl/drawings/v.vml", format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{shapes}</xml>").into_bytes());
    q.set("xl/drawings/drawing1.xml", format!("<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{drawing}</xdr:wsDr>").into_bytes());
    open(q.write().unwrap())
}
fn open(b: Vec<u8>) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
/// Rows of each control (from and to), its link and its source. All the places where the file
/// says it must agree.
pub(crate) fn said(l: &Workbook, e: &mut Editor) -> Vec<(u32, u32, String, String)> {
    let mut q = Package::from_bytes(e.bytes(l).unwrap()).unwrap();
    let m = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let h = l.sheets.iter().position(|h| !h.controls.is_empty()).unwrap();
    // How each one is comes from its cell.
    let plain = |v: &[Control]| v.iter().map(|c| Control { state: State::Off, chosen: 0, ..c.clone() }).collect::<Vec<_>>();
    assert_eq!(plain(&m.sheets[h].controls), plain(&l.sheets[h].controls));
    assert!(m.sheets[h].controls.iter().all(|c| c.part.is_some()));
    let ends = |n: &Node| ["from", "to"].map(|k| ["col", "row"].map(|x| n.find(k).unwrap().find(x).unwrap().text.trim().parse::<u32>().unwrap()));
    let part = q.names().find(|n| n.contains("worksheets/sheet1.xml")).unwrap().to_string();
    let (sheet, drawing, vml) = (q.xml(&part).unwrap(), q.xml("xl/drawings/drawing1.xml").unwrap(), String::from_utf8(q.part("xl/drawings/v.vml").unwrap()).unwrap());
    let one = |c: &Control| {
        let id = c.id.trim_start_matches("_x0000_s").to_string();
        let want = [[c.anchor[0], c.anchor[2]], [c.anchor[4], c.anchor[6]]];
        let (mut seen, mut plain) = (vec![], vec![]);
        sheet.walk(&mut |n| if n.is("control") && n.attr("shapeId") == Some(&*id) { seen.push(ends(n)) });
        drawing.walk(&mut |n| if n.is("twoCellAnchor") && n.find("compatExt").unwrap().attr("spid") == Some(&*c.id) { seen.push(ends(n)) });
        assert_eq!(seen, [want, want], "{id}");
        // What the drawing says is what the part does.
        let shape = &vml[vml.find(&format!("id=\"{}\"", c.id)).unwrap()..];
        for (k, t) in [("FmlaLink", &c.link), ("FmlaRange", &c.source)] {
            if !t.is_empty() {
                plain.push(shape[shape.find(&format!("<x:{k}>")).unwrap()..].split(['>', '<']).nth(2).unwrap().to_string() == *t);
            }
        }
        assert!(!plain.contains(&false), "{shape}");
        assert!(!shape.contains("FmlaMacro") || shape.contains("[0]!A1"));
        (c.anchor[2], c.anchor[6], c.link.clone(), c.source.clone())
    };
    l.sheets[h].controls.iter().map(one).collect()
}
fn row(a: u32, b: u32, link: &str, source: &str) -> (u32, u32, String, String) {
    (a, b, link.into(), source.into())
}
const LIST: &str = "Dos!$A$1:$A$4";

#[test]
fn they_move_with_the_cells() {
    let (mut l, mut e) = book("<x:SizeWithCells/>");
    let start = [row(5, 7, "$D$4", ""), row(8, 10, "Dos!$B$2", LIST)];
    assert_eq!(said(&l, &mut e), start);
    // Above all of it.
    e.insert(&mut l, 0, Axis2::Rows, 1, 2).unwrap();
    assert_eq!(said(&l, &mut e), [row(7, 9, "$D$6", ""), row(10, 12, "Dos!$B$2", LIST)]);
    assert!(e.press_control(&mut l, 0, 0).unwrap());
    assert_eq!((l.visible(&l.sheets[0], 5, 3).as_str(), l.control_state(0, 0)), ("VERDADERO", State::On));
    e.undo(&mut l, false).unwrap();
    // Inside of one: it keeps its size.
    e.insert(&mut l, 0, Axis2::Rows, 8, 1).unwrap();
    assert_eq!(said(&l, &mut e)[..], [row(7, 9, "$D$6", ""), row(11, 13, "Dos!$B$2", LIST)]);
    e.undo(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(said(&l, &mut e), start);
    // In the other sheet: only what they name.
    e.insert(&mut l, 1, Axis2::Rows, 1, 1).unwrap();
    e.insert(&mut l, 1, Axis2::Columns, 0, 1).unwrap();
    let c = l.sheets[0].controls[1].clone();
    assert_eq!(said(&l, &mut e)[1], row(8, 10, "Dos!$C$3", "Dos!$B$1:$B$5"));
    assert_eq!(l.control_items(0, &c, 0, 9), ["n0", "", "n1", "n2", "n3"]);
    // Its cell goes away: it no longer has one, and it still opens.
    e.insert(&mut l, 0, Axis2::Rows, 2, -4).unwrap();
    assert_eq!(said(&l, &mut e)[0], row(2, 4, "#REF!", ""));
    assert!(e.press_control(&mut l, 0, 0).unwrap());
    assert_eq!(l.control_state(0, 0), State::On);
}
#[test]
fn rows_here_and_there_and_columns() {
    let (mut l, mut e) = book("");
    // Without marks it also changes its size.
    e.remove_rows_at(&mut l, 0, vec![0, 6, 9]).unwrap();
    assert_eq!(said(&l, &mut e), [row(4, 5, "$D$3", ""), row(6, 7, "Dos!$B$2", LIST)]);
    e.insert(&mut l, 0, Axis2::Columns, 2, 1).unwrap();
    assert_eq!((l.sheets[0].controls[0].anchor, l.sheets[0].controls[0].link.as_str()), ([1, 1, 4, 2, 4, 1, 5, 2], "$E$3"));
    said(&l, &mut e);
    // The first row of one goes: it starts where what follows is.
    e.insert(&mut l, 0, Axis2::Rows, 4, -1).unwrap();
    assert_eq!(l.sheets[0].controls[0].anchor[2..4], [4, 0]);
    said(&l, &mut e);
    // One that does not move with the cells stays, but its cell is the same one.
    let (mut l, mut e) = book("<x:MoveWithCells/><x:SizeWithCells/>");
    e.insert(&mut l, 0, Axis2::Rows, 0, 3).unwrap();
    assert_eq!(said(&l, &mut e)[0], row(5, 7, "$D$7", ""));
}
#[test]
fn a_new_name_and_a_sheet_that_goes() {
    let (mut l, mut e) = book("<x:SizeWithCells/>");
    e.rename(&mut l, 1, "Los días").unwrap();
    assert_eq!(said(&l, &mut e)[1], row(8, 10, "'Los días'!$B$2", "'Los días'!$A$1:$A$4"));
    let c = l.sheets[0].controls[1].clone();
    assert_eq!(l.control_items(0, &c, 0, 1), ["n0"]);
    e.remove_sheet(&mut l, 1).unwrap();
    assert_eq!(said(&l, &mut e)[1], row(8, 10, "#REF!", "#REF!"));
    e.undo(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(said(&l, &mut e)[1], row(8, 10, "Dos!$B$2", LIST));
}
#[test]
fn cells_that_move() {
    let (mut l, mut e) = book("<x:SizeWithCells/>");
    // The cell of the check box, alone, is cut and pasted somewhere else.
    e.write(&mut l, 0, vec![(3, 3, "=1=1".into())]).unwrap();
    let what = Editor::copy(&l, 0, Range::single(3, 3), String::new(), true);
    e.paste(&mut l, 0, Range::single(0, 6), &what, false).unwrap();
    assert_eq!(said(&l, &mut e)[0], row(5, 7, "$G$1", ""));
    assert_eq!(l.control_state(0, 0), State::On);
    e.undo(&mut l, false).unwrap();
    assert_eq!(said(&l, &mut e)[0], row(5, 7, "$D$4", ""));
    // To another sheet too.
    e.paste(&mut l, 1, Range::single(0, 6), &what, false).unwrap();
    assert_eq!(said(&l, &mut e)[0], row(5, 7, "'Dos'!$G$1", ""));
    assert_eq!(l.control_state(0, 0), State::On);
    e.undo(&mut l, false).unwrap();
    assert_eq!(said(&l, &mut e)[0], row(5, 7, "$D$4", ""));
    // The cells of its columns go down, and it with them.
    e.insert_cells(&mut l, 0, Range { f0: 4, c0: 1, f1: 5, c1: 3 }, Axis2::Rows).unwrap();
    assert_eq!(said(&l, &mut e), [row(7, 9, "$D$4", ""), row(10, 12, "Dos!$B$2", LIST)]);
}
#[test]
fn a_copy_changes_its_own_cells() {
    let (mut l, mut e) = book("");
    e.insert(&mut l, 1, Axis2::Rows, 0, 1).unwrap();
    // One that says its own sheet.
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    for p in ["xl/drawings/v.vml", "xl/ctrlProps/ctrlProp1025.xml"] {
        let s = String::from_utf8(q.part(p).unwrap()).unwrap();
        q.set(p, s.replace("$D$4", "Uno!$D$4").into_bytes());
    }
    let (mut l, mut e) = open(q.write().unwrap());
    e.copy_sheet(&mut l, 0).unwrap();
    assert_eq!(l.sheets[1].controls.iter().map(|c| c.link.as_str()).collect::<Vec<_>>(), ["'Uno (2)'!$D$4", "Dos!$B$3"]);
}
/// What cannot be read is not moved: it would be left saying something else.
#[test]
fn a_drawing_that_cannot_be_read() {
    let (l, mut e) = book("");
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    q.set("xl/drawings/v.vml", b"<xml><v:shape><x:ClientData ObjectType=\"Drop\">".to_vec());
    let (mut l, mut e) = open(q.write().unwrap());
    assert!(e.insert(&mut l, 0, Axis2::Rows, 0, 1).is_err() && e.rename(&mut l, 1, "Otra").is_err());
    assert_eq!(l.sheets[1].name, "Dos");
}
/// A broken file, that calls a thousand sheets to the same part.
#[test]
fn many_sheets_that_are_the_same_part() {
    let (l, mut e) = book("");
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let s = String::from_utf8(q.part("xl/workbook.xml").unwrap()).unwrap();
    let first = &s[s.find("<sheet ").unwrap()..];
    let first = &first[..first.find("/>").unwrap() + 2];
    let id = &first[first.find("r:id=").unwrap()..];
    let more: String = (0..1000).map(|k| format!("<sheet name=\"S{k}\" sheetId=\"{}\" {id}", k + 50)).collect();
    q.set("xl/workbook.xml", s.replace("</sheets>", &(more + "</sheets>")).into_bytes());
    let (mut l, mut e) = open(q.write().unwrap());
    assert_eq!(l.sheets.len(), 1002);
    for _ in 0..3 {
        e.insert(&mut l, 0, Axis2::Rows, 1, 1).unwrap();
    }
    // Each control moves once each time.
    assert_eq!(l.sheets[0].controls[0].anchor[2], 8);
}

/// The controls are in an alternative, and what goes after them in a sheet has to be written after it.
#[test]
fn a_table_goes_after_the_controls() {
    let (mut l, mut e) = book("");
    e.write(&mut l, 0, vec![(20, 5, "a".into()), (21, 5, "1".into())]).unwrap();
    e.create_table(&mut l, 0, Range { f0: 20, c0: 5, f1: 21, c1: 5 }, true, None).unwrap();
    let x = Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part("xl/worksheets/sheet1.xml").unwrap();
    let x = ooxml::tree::Tree::read(&x).unwrap();
    let names: Vec<&str> = x.root.elems().map(|n| n.local()).collect();
    assert_eq!(names[names.len() - 3..], ["legacyDrawing", "AlternateContent", "tableParts"]);
}
