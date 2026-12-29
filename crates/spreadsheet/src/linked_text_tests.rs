use crate::edit::Editor;
use crate::shapes::Shape;
use crate::{Content, Workbook};
use ooxml::Package;

const FIELD: &str = "<a:p><a:pPr algn=\"ctr\"/><a:fld id=\"{D0000000-0000-0000-0000-000000000001}\" type=\"TxLink\"><a:rPr lang=\"en-US\" b=\"1\"/><a:pPr algn=\"ctr\"/><a:t>7</a:t></a:fld><a:endParaRPr lang=\"en-US\"/></a:p>";

fn open(b: Vec<u8>) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
/// `A1` is 7, `B1` is `=A1*2`, and there are two shapes: the first shows `B1` though it says 7, the other is alone.
fn book() -> (Workbook, Editor) {
    let (mut l, mut e) = crate::pivot::tests::workbook(&["7"]);
    e.write(&mut l, 0, vec![(0, 0, "7".into()), (0, 1, "=A1*2".into())]).unwrap();
    for y in [50., 150.] {
        e.insert_shape(&mut l, 0, [10., y, 150., 60.], &Shape { text: "7".into(), ..Shape::new("rect") }).unwrap();
    }
    let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let s = String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap()).unwrap();
    let (a, b) = (s.find("<a:p>").unwrap(), s.find("</a:p>").unwrap() + "</a:p>".len());
    let s = format!("{}{FIELD}{}", &s[..a], &s[b..]).replacen("textlink=\"\"", "textlink=\"$B$1\"", 1);
    q.set("xl/drawings/drawing1.xml", s.into_bytes());
    open(q.write().unwrap())
}
fn drawing(l: &Workbook, e: &mut Editor) -> String {
    String::from_utf8(Package::from_bytes(e.bytes(l).unwrap()).unwrap().part("xl/drawings/drawing1.xml").unwrap()).unwrap()
}
fn shape(l: &Workbook, k: usize) -> Shape {
    let Content::Shape(s) = &l.sheets[0].objects[k].content else { panic!() };
    l.with_its_cell(0, s).unwrap_or(Shape::clone(s))
}
/// It went on showing, and saving, what the cell said the last time that Excel had the file.
#[test]
fn a_shape_says_what_its_cell_says_now() {
    let (mut l, mut e) = book();
    // The file is not touched because of what it remembers.
    e.write(&mut l, 0, vec![(9, 9, "1".into())]).unwrap();
    assert!(drawing(&l, &mut e).contains(FIELD));
    e.write(&mut l, 0, vec![(0, 0, "21".into())]).unwrap();
    let s = shape(&l, 0);
    assert_eq!((s.text.as_str(), shape(&l, 1).text.as_str()), ("42", "7"));
    assert_eq!(ooxml::chart::dml_text(&s.written.unwrap().body), "42");
    assert!(drawing(&l, &mut e).contains(&FIELD.replace(">7<", ">42<")));
    e.undo(&mut l, false).unwrap();
    assert_eq!(shape(&l, 0).text, "14");
    assert!(drawing(&l, &mut e).contains(&FIELD.replace(">7<", ">14<")));
}
/// What somebody writes in it is its own: Excel would have put that of the cell back.
#[test]
fn what_is_written_in_it_stays() {
    for dialog in [false, true] {
        let (mut l, mut e) = book();
        if dialog {
            let new = Shape { text: "Mine".into(), ..shape(&l, 0) };
            e.change_shape(&mut l, 0, 0, &new).unwrap();
        } else {
            let t = e.take_text(&l, 0, 0, 0).unwrap();
            assert_eq!(super::text(&t.root), "14");
            // Leaving it as it is changes nothing.
            e.put_text(&mut l, 0, 0, 0, &t.root, &[]).unwrap();
            assert!(drawing(&l, &mut e).contains("textlink=\"$B$1\""));
            let mut body = t.root.clone();
            let p = body.child_mut("p").unwrap();
            p.child_mut("fld").unwrap().child_mut("t").unwrap().set_text("Mine");
            e.put_text(&mut l, 0, 0, 0, &body, &[]).unwrap();
        }
        assert_eq!(shape(&l, 0).text, "Mine", "dialog: {dialog}");
        let s = drawing(&l, &mut e);
        assert!(!s.contains("$B$1") && !s.contains("TxLink") && s.contains(">Mine</a:t>"), "{s}");
        let (l, _) = open(e.bytes(&l).unwrap());
        assert_eq!(shape(&l, 0).text, "Mine");
    }
}
