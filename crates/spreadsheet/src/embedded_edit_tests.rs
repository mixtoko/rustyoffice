use super::*;
use crate::edit::Axis2;
use crate::objects_many::Item;
use crate::Range;
use ooxml::xml::Node;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n uno";
const OTHER: &[u8] = b"\x89PNG\r\n\x1a\n dos";
const PROG: &str = "Excel.Sheet.12";

fn new() -> (Workbook, Editor) {
    let mut q = crate::blank::template("Uno");
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
fn inside(text: &str) -> Vec<u8> {
    let (mut l, mut e) = new();
    e.write(&mut l, 0, vec![(0, 0, text.into())]).unwrap();
    e.bytes(&l).unwrap()
}
fn open(b: &[u8]) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
/// What is read again of the saved file is what there is. Returns its parts.
fn same(l: &Workbook, e: &mut Editor) -> Vec<String> {
    let b = e.bytes(l).unwrap();
    assert!(testdir::package::problems(&b).is_empty(), "{:?}", testdir::package::problems(&b));
    let (m, mut f) = open(&b);
    assert_eq!(m.sheets.len(), l.sheets.len());
    for (i, (a, b)) in m.sheets.iter().zip(&l.sheets).enumerate() {
        assert!(a.warnings.is_empty(), "{:?}", a.warnings);
        assert_eq!(a.controls, b.controls);
        for k in 0..a.controls.len() {
            assert_eq!(f.embedded_data(&m, i, k), e.embedded_data(l, i, k));
        }
    }
    let mut v: Vec<String> = f.package.names().filter(|n| n.contains("/embeddings/") || n.contains("/media/")).map(String::from).collect();
    v.sort();
    v
}

#[test]
fn put_change_and_take_away() {
    let (mut l, mut e) = new();
    let (one, two) = (inside("uno"), inside("dos"));
    e.set_comment(&mut l, 0, (1, 1), Some("nota".into())).unwrap();
    assert_eq!(e.insert_embedded(&mut l, 0, [100., 40., 200., 90.], one.clone(), PROG, PNG.to_vec()).unwrap(), 0);
    let c = Control { kind: Kind::Check, anchor: [6, 0, 1, 0, 8, 0, 2, 0], ..Default::default() };
    assert_eq!(e.insert_control(&mut l, 0, c).unwrap(), 1);
    assert_eq!(e.insert_embedded(&mut l, 0, [100., 240., 50., 50.], b"\xd0\xcf\x11\xe0 algo".to_vec(), "Otro.1", OTHER.to_vec()).unwrap(), 2);
    assert_eq!(same(&l, &mut e), ["xl/embeddings/oleobject1.bin", "xl/embeddings/oleobject1.xlsx", "xl/media/object1.png", "xl/media/object2.png"]);
    assert_eq!(e.embedded_data(&l, 0, 0).unwrap(), one);
    assert_eq!(e.embedded_data(&l, 0, 1), None);
    // Another content: nothing of the old one stays.
    let was = l.sheets[0].controls[0].anchor;
    e.set_embedded(&mut l, 0, 0, two.clone(), PROG, OTHER.to_vec(), None).unwrap();
    assert_eq!((e.embedded_data(&l, 0, 0).unwrap(), l.sheets[0].controls[0].anchor), (two, was));
    assert_eq!(same(&l, &mut e).len(), 4);
    e.set_embedded(&mut l, 0, 0, one.clone(), PROG, PNG.to_vec(), Some([100., 40., 300., 90.])).unwrap();
    assert_ne!(l.sheets[0].controls[0].anchor, was);
    same(&l, &mut e);
    // The check box moves, and the objects stay where they are.
    e.move_controls(&mut l, 0, &[(1, [7, 0, 3, 0, 9, 0, 4, 0]), (2, [1, 2, 3, 4, 5, 6, 7, 8])]).unwrap();
    assert_eq!(l.sheets[0].controls[2].anchor, [1, 2, 3, 4, 5, 6, 7, 8]);
    same(&l, &mut e);
    e.remove_control(&mut l, 0, 0).unwrap();
    assert_eq!(same(&l, &mut e), ["xl/embeddings/oleobject1.bin", "xl/media/object2.png"]);
    e.remove_control(&mut l, 0, 1).unwrap();
    assert!(same(&l, &mut e).is_empty());
    let sheet = String::from_utf8(Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
    assert!(!sheet.contains("oleObject"), "{sheet}");
    while e.undo(&mut l, false).is_some() {}
    assert!(l.sheets[0].controls.is_empty());
    // The comment, the three things over the cells, and then the other content.
    for _ in 0..4 {
        e.undo(&mut l, true).unwrap();
    }
    assert_eq!(e.embedded_data(&l, 0, 0).unwrap(), one);
    same(&l, &mut e);
    e.undo(&mut l, true).unwrap();
    assert_eq!(e.embedded_data(&l, 0, 0).unwrap(), inside("dos"));
    same(&l, &mut e);
}
#[test]
fn they_go_with_the_cells_and_with_the_sheet() {
    let (mut l, mut e) = new();
    let one = inside("uno");
    e.insert_embedded(&mut l, 0, [100., 40., 200., 90.], one.clone(), PROG, PNG.to_vec()).unwrap();
    let was = l.sheets[0].controls[0].anchor;
    e.insert(&mut l, 0, Axis2::Rows, 0, 2).unwrap();
    e.insert(&mut l, 0, Axis2::Columns, 0, 1).unwrap();
    let now = l.sheets[0].controls[0].anchor;
    assert_eq!((now[0], now[2], now[4], now[6]), (was[0] + 1, was[2] + 2, was[4] + 1, was[6] + 2));
    same(&l, &mut e);
    let (k, lost) = e.copy_sheet(&mut l, 0).unwrap();
    assert_eq!((k, lost), (1, false));
    assert_eq!(same(&l, &mut e).iter().filter(|n| n.contains("embeddings")).count(), 2);
    // What changes in the copy does not in the other.
    e.set_embedded(&mut l, 1, 0, inside("otro"), PROG, OTHER.to_vec(), None).unwrap();
    assert_eq!(e.embedded_data(&l, 0, 0).unwrap(), one);
    same(&l, &mut e);
    e.remove_control(&mut l, 0, 0).unwrap();
    same(&l, &mut e);
}
#[test]
fn copied_to_another_workbook() {
    let (mut l, mut e) = new();
    let one = inside("uno");
    e.insert_embedded(&mut l, 0, [100., 40., 200., 90.], one.clone(), PROG, PNG.to_vec()).unwrap();
    let v = e.copy_items(&l, 0, &[Item::Control(0)]);
    assert_eq!((v.is_empty(), v.left_out), (false, 0));
    assert_eq!(e.paste_items(&mut l, 0, (400., 40.), &v, true, "x").unwrap(), [Item::Control(1)]);
    same(&l, &mut e);
    let (mut m, mut f) = new();
    assert_eq!(f.paste_items(&mut m, 0, (10., 10.), &v, false, "x").unwrap(), [Item::Control(0)]);
    assert_eq!((f.embedded_data(&m, 0, 0).unwrap(), m.sheets[0].controls[0].picture.as_ref().unwrap().as_slice()), (one, PNG));
    same(&m, &mut f);
}

/// A workbook with those `oleObjects`, a drawing with those shapes, and their parts.
fn written(list: &str, shapes: &str) -> (Workbook, Editor) {
    let mut q = crate::blank::template("Uno");
    let sheet = "xl/worksheets/sheet1.xml";
    let mut rel = |from: &str, part: &str, b: &[u8], kind: &str| add_part(&mut q, from, part, b.to_vec(), kind, if part.ends_with("vml") { "application/vnd.openxmlformats-officedocument.vmlDrawing" } else { "image/x-emf" }).unwrap();
    let vml = "xl/drawings/vmlDrawing1.vml";
    let own = [
        rel(sheet, vml, format!("<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">{shapes}</xml>").as_bytes(), "vmlDrawing"),
        rel(sheet, "xl/embeddings/Hoja.xlsx", &inside("uno"), "package"),
        rel(sheet, "xl/embeddings/oleObject1.bin", b"nada", "oleObject"),
        rel(sheet, "xl/media/image1.emf", b"emf", "image"),
        rel(vml, "xl/media/image2.emf", b"otro", "image"),
    ];
    let list = own.iter().enumerate().fold(list.to_string(), |t, (k, id)| t.replace(&format!("@{k}"), id));
    edit(&mut q, sheet, |a| {
        let v = a.from_text(&format!("<x xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" xmlns:xdr=\"d\"><legacyDrawing r:id=\"{}\"/>{list}</x>", own[0]));
        for mut e in v.elems().cloned().collect::<Vec<_>>() {
            e.declare_from(&v, &[]);
            a.root.children.push(Child::E(e));
        }
        Ok(())
    })
    .unwrap();
    q.refresh();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
fn vml(id: u32, anchor: &str) -> String {
    format!("<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t75\"><v:imagedata o:relid=\"rId1\" o:title=\"\"/><x:ClientData ObjectType=\"Pict\"><x:SizeWithCells/><x:Anchor>{anchor}</x:Anchor><x:CF>Pict</x:CF></x:ClientData></v:shape>")
}
#[test]
fn as_other_programs_write_them() {
    let place = |t: &str, c: u32, r: u32| format!("<{t}><xdr:col>{c}</xdr:col><xdr:colOff>9525</xdr:colOff><xdr:row>{r}</xdr:row><xdr:rowOff>19050</xdr:rowOff></{t}>");
    let line = "<oleObject progId=\"Excel.Sheet.12\" shapeId=\"1025\" r:id=\"@1\"";
    let list = format!(
        "<oleObjects><mc:AlternateContent><mc:Choice xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" Requires=\"x14\">{line}><objectPr defaultSize=\"0\" r:id=\"@3\"><anchor moveWithCells=\"1\">{}{}</anchor></objectPr></oleObject></mc:Choice><mc:Fallback>{line}/></mc:Fallback></mc:AlternateContent><oleObject progId=\"Equation.3\" shapeId=\"1026\" r:id=\"@2\"/></oleObjects>",
        place("from", 1, 2),
        place("to", 4, 9)
    );
    let shapes = vml(1025, "1, 1, 2, 2, 4, 1, 9, 2") + &vml(1026, "5, 0, 2, 0, 7, 0, 5, 0");
    let (mut l, mut e) = written(&list, &shapes);
    assert!(l.sheets[0].warnings.is_empty(), "{:?}", l.sheets[0].warnings);
    let c = &l.sheets[0].controls;
    let seen = |c: &Control| (c.anchor, c.text.clone(), c.picture.as_ref().map(|p| p.to_vec()), c.part.clone().unwrap());
    assert_eq!(c.iter().map(seen).collect::<Vec<_>>(), [
        ([1, 1, 2, 2, 4, 1, 9, 2], "Excel.Sheet.12".into(), Some(b"emf".to_vec()), "xl/embeddings/Hoja.xlsx".into()),
        ([5, 0, 2, 0, 7, 0, 5, 0], "Equation.3".into(), Some(b"otro".to_vec()), "xl/embeddings/oleObject1.bin".into()),
    ]);
    e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
    assert_eq!(l.sheets[0].controls.iter().map(|c| c.anchor[2]).collect::<Vec<_>>(), [3, 3]);
    e.set_embedded(&mut l, 0, 0, inside("dos"), PROG, PNG.to_vec(), None).unwrap();
    same(&l, &mut e);
    e.set_embedded(&mut l, 0, 1, inside("tres"), PROG, PNG.to_vec(), None).unwrap();
    // Both ways of saying it say the same.
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let n: Node = q.xml("xl/worksheets/sheet1.xml").unwrap();
    let mut ids = vec![];
    n.walk(&mut |x| if x.is("oleObject") { ids.push(x.rel("id").unwrap().to_string()) });
    assert!(ids.len() == 3 && ids[0] == ids[1], "{ids:?}");
    assert!(!q.exists("xl/embeddings/Hoja.xlsx") && !q.exists("xl/media/image2.emf"));
    e.remove_control(&mut l, 0, 0).unwrap();
    e.remove_control(&mut l, 0, 0).unwrap();
    assert!(same(&l, &mut e).is_empty());
}
#[test]
fn damaged_lists() {
    let shapes = vml(1, "1, 1, 2") + &vml(2, "9999999999, -5, 99999999, 2, 4, 1, 9, 2") + &vml(3, "0,0,0,0,1,0,1,0") + &vml(3, "0,0,0,0,1,0,1,0");
    let list = "<oleObjects><oleObject/><oleObject shapeId=\"1\" r:id=\"@1\"/><oleObject shapeId=\"2\" r:id=\"@1\"/><oleObject shapeId=\"3\" r:id=\"@0\"/><oleObject shapeId=\"3\" r:id=\"@1\"/><oleObject shapeId=\"4\" r:id=\"no\"/></oleObjects>";
    let (mut l, mut e) = written(list, &shapes);
    assert_eq!(l.sheets[0].controls.len(), 2);
    assert!(!l.sheets[0].warnings.is_empty());
    // Whatever is done, it does not fall and what is left can be opened.
    for k in [1, 0] {
        let _ = e.set_embedded(&mut l, 0, k, inside("x"), PROG, PNG.to_vec(), None);
        let _ = e.insert(&mut l, 0, Axis2::Rows, 0, 1);
        let _ = e.move_controls(&mut l, 0, &[(k, [0, 0, 0, 0, 2, 0, 2, 0])]);
        let _ = e.remove_control(&mut l, 0, k);
        open(&e.bytes(&l).unwrap());
    }
    assert!(e.insert_embedded(&mut l, 0, [0., 0., 10., 10.], vec![], "x", vec![]).is_ok());
    e.delete(&mut l, 0, Range::single(0, 0)).unwrap();
}

/// Every part, by its name in lowercase.
fn all_parts(b: &[u8]) -> std::collections::BTreeSet<String> {
    Package::from_bytes(b.to_vec()).unwrap().names().map(|n| n.to_lowercase()).collect()
}
#[test]
fn a_sheet_goes_with_all_it_had() {
    let (mut l, mut e) = new();
    e.insert_embedded(&mut l, 0, [10., 40., 200., 90.], inside("una"), PROG, PNG.to_vec()).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    let before = all_parts(&e.bytes(&l).unwrap());
    e.set_comment(&mut l, 1, (1, 1), Some("secreto".into())).unwrap();
    e.insert_embedded(&mut l, 1, [100., 40., 200., 90.], inside("secreto"), PROG, OTHER.to_vec()).unwrap();
    // A picture that the other sheet has too, and that stays: with a relationship nobody knows, that
    // the sheet does not have to name.
    let (one, two) = (e.parts[0].clone(), e.parts[1].clone());
    let kept = "xl/media/de las dos.png";
    add_part(&mut e.package, &one, kept, PNG.to_vec(), "other", "image/png").unwrap();
    add_relationship(&mut e.package, &two, kept, "other").unwrap();
    let full = e.bytes(&l).unwrap();
    assert!(all_parts(&full).len() > before.len() + 5);
    e.remove_sheet(&mut l, 1).unwrap();
    let b = e.bytes(&l).unwrap();
    testdir::package::check("without a sheet", &b);
    let mut left = before.clone();
    left.remove(&two.to_lowercase());
    left.insert(kept.into());
    let now = all_parts(&b);
    assert_eq!(now.iter().filter(|n| !left.contains(*n)).collect::<Vec<_>>(), Vec::<&String>::new());
    assert!(now.contains(kept) && !String::from_utf8_lossy(&Package::from_bytes(b).unwrap().part("[Content_Types].xml").unwrap()).contains("comments"));
    // The new one, with the same name of part, begins with nothing.
    e.add_sheet(&mut l, 0).unwrap();
    assert_eq!(e.parts[1], two);
    e.insert_embedded(&mut l, 1, [100., 40., 200., 90.], inside("otra"), PROG, PNG.to_vec()).unwrap();
    same(&l, &mut e);
    for _ in 0..3 {
        e.undo(&mut l, false).unwrap();
    }
    assert_eq!(e.embedded_data(&l, 1, 0).unwrap(), inside("secreto"));
    assert_eq!(all_parts(&e.bytes(&l).unwrap()), all_parts(&full));
    // What a file of before left behind is not taken by a new sheet.
    e.undo(&mut l, true).unwrap();
    e.package.set("xl/worksheets/_rels/sheet2.xml.rels", b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
    e.add_sheet(&mut l, 0).unwrap();
    assert_eq!(e.parts[1], "xl/worksheets/sheet3.xml");
}
/// The same picture in the objects of many sheets.
#[test]
fn a_picture_of_many_sheets_is_read_once() {
    let (mut l, mut e) = new();
    e.insert_embedded(&mut l, 0, [10., 40., 200., 90.], inside("una"), PROG, vec![7; 1 << 20]).unwrap();
    for _ in 0..12 {
        e.copy_sheet(&mut l, 0).unwrap();
    }
    let (l, _) = open(&e.bytes(&l).unwrap());
    let all: std::collections::HashMap<usize, usize> = l.sheets.iter().map(|h| h.controls[0].picture.as_ref().unwrap()).map(|p| (Arc::as_ptr(p) as usize, p.len())).collect();
    assert_eq!((l.sheets.len(), all.values().sum::<usize>()), (13, 1 << 20));
}
#[test]
fn too_many_are_said() {
    let line = |k: usize| format!("<oleObject progId=\"a\" shapeId=\"{k}\" r:id=\"@2\"/>");
    let shapes: String = (0..MAX_OBJECTS + 1).map(|k| vml(k as u32 + 1, "1, 1, 2, 2, 4, 1, 9, 2")).collect();
    for (n, said) in [(MAX_OBJECTS, false), (MAX_OBJECTS + 1, true)] {
        // Each one twice, as they come with something for the older programs.
        let list: String = (0..n).map(|k| line(k + 1).repeat(2)).collect();
        let (l, _) = written(&format!("<oleObjects>{list}</oleObjects>"), &shapes);
        assert_eq!((l.sheets[0].controls.len(), !l.sheets[0].warnings.is_empty()), (MAX_OBJECTS, said));
    }
}
const COPY: &str = "<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>9</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr><xdr:cNvPr id=\"2\" name=\"Object 1\" hidden=\"1\"><a:extLst><a:ext uri=\"{63B3BB69-23CF-44E3-9099-C40C66FF867C}\"><a14:compatExt xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" spid=\"_x0000_s1025\"/></a:ext></a:extLst></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr/></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>";
#[test]
fn its_copy_in_the_drawing_goes_too() {
    let (mut l, mut e) = written("<oleObjects><oleObject progId=\"a\" shapeId=\"1025\" r:id=\"@2\"/></oleObjects>", &vml(1025, "1, 0, 2, 0, 4, 0, 9, 0"));
    let d = "xl/drawings/drawing1.xml";
    let id = add_part(&mut e.package, "xl/worksheets/sheet1.xml", d, COPY.into(), "drawing", "application/vnd.openxmlformats-officedocument.drawing+xml").unwrap();
    e.with_listed(0, |a| {
        let x = a.from_text(&format!("<drawing xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" r:id=\"{id}\"/>"));
        insert(&mut a.root, x, ORDER);
        Ok(())
    })
    .unwrap();
    e.remove_control(&mut l, 0, 0).unwrap();
    let t = String::from_utf8(e.package.part(d).unwrap()).unwrap();
    assert!(!t.contains("compatExt") && !t.contains("twoCellAnchor"), "{t}");
}
/// Only links to other files: they move with the cells too.
#[test]
fn links_go_with_the_cells() {
    let place = |t: &str, c: u32, r: u32| format!("<{t}><xdr:col>{c}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{r}</xdr:row><xdr:rowOff>0</xdr:rowOff></{t}>");
    let list = format!("<oleObjects><oleObject progId=\"a\" link=\"b\" shapeId=\"1025\" r:id=\"@2\"><objectPr r:id=\"@3\"><anchor moveWithCells=\"1\">{}{}</anchor></objectPr></oleObject></oleObjects>", place("from", 1, 2), place("to", 4, 9));
    let (_, mut e) = written(&list, &vml(1025, "1, 0, 2, 0, 4, 0, 9, 0"));
    edit(&mut e.package, "xl/worksheets/_rels/sheet1.xml.rels", |a| {
        a.root.children.retain(|h| !matches!(h, Child::E(e) if e.attr("Target").is_some_and(|t| t.contains("Hoja.xlsx"))));
        for x in a.root.elems_mut().filter(|e| e.attr("Target").is_some_and(|t| t.contains("oleObject1"))) {
            x.set_attr("Target", "file:///otro.xlsx");
            x.set_attr("TargetMode", "External");
        }
        Ok(())
    })
    .unwrap();
    let (mut l, mut e) = open(&e.package.write().unwrap());
    assert_eq!(l.sheets[0].controls[0].link, "file:///otro.xlsx");
    e.insert(&mut l, 0, Axis2::Rows, 0, 3).unwrap();
    assert_eq!(l.sheets[0].controls[0].anchor[2], 5);
    let (m, _) = open(&e.bytes(&l).unwrap());
    assert_eq!(m.sheets[0].controls[0].anchor, l.sheets[0].controls[0].anchor);
}
/// A name that is written in another way in the relationships.
#[test]
fn a_picture_of_another_sheet_stays() {
    let (mut l, mut e) = new();
    e.add_sheet(&mut l, 0).unwrap();
    e.insert_embedded(&mut l, 0, [100., 40., 200., 90.], inside("uno"), PROG, PNG.to_vec()).unwrap();
    let shared = "xl/media/uno & dos.png";
    e.package.set(shared, PNG.to_vec());
    let lists: Vec<String> = e.package.names().filter(|n| n.ends_with(".rels")).map(String::from).collect();
    for n in lists {
        let t = String::from_utf8(e.package.part(&n).unwrap()).unwrap();
        e.package.set(&n, t.replace("object1.png", "uno &amp; dos.png").into_bytes());
    }
    let other = e.parts[1].clone();
    add_relationship(&mut e.package, &other, shared, "other").unwrap();
    let (mut l, mut e) = open(&e.bytes(&l).unwrap());
    e.remove_control(&mut l, 0, 0).unwrap();
    assert!(e.package.exists(shared));
    // And with nobody else, it goes.
    e.undo(&mut l, false).unwrap();
    e.package.delete(&rels_path(&other));
    e.remove_control(&mut l, 0, 0).unwrap();
    assert!(!e.package.exists(shared));
}
