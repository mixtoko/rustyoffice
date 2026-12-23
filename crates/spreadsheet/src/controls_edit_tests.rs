use super::*;
use crate::edit::Axis2;

use ooxml::Package;

fn new() -> (Workbook, Editor) {
    let mut q = crate::blank::template("Uno");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.write(&mut l, 0, ["uno", "dos", "tres"].iter().zip(0..).map(|(t, f)| (f, 5, t.to_string())).collect()).unwrap();
    (l, e)
}
fn open(b: Vec<u8>) -> (Workbook, Editor) {
    let mut q = Package::from_bytes(b).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
fn make(kind: Kind, row: u32, link: &str) -> Control {
    let value = match kind {
        Kind::Scroll => [5, 0, 100],
        Kind::Spin => [0, 0, 10],
        _ => [0; 3],
    };
    let source = if matches!(kind, Kind::List | Kind::Drop) { "$F$1:$F$3" } else { "" };
    Control { kind, anchor: [1, 2, row, 3, 3, 4, row + 1, 5], text: format!("a <{kind:?}>\nb"), link: link.into(), source: source.into(), value, ..Default::default() }
}
/// What is read again of the saved file is what there is.
fn same(l: &Workbook, e: &mut Editor) -> Package {
    let b = e.bytes(l).unwrap();
    assert!(testdir::package::problems(&b).is_empty(), "{:?}", testdir::package::problems(&b));
    let (m, _) = open(b.clone());
    assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    let now = |l: &Workbook| {
        let v = l.sheets[0].controls.iter().enumerate();
        v.map(|(k, c)| (c.kind, c.anchor, c.text.clone(), l.control_state(0, k), c.link.clone(), c.source.clone(), l.control_choice(0, c), l.control_number(0, c).unwrap_or(c.value[0] as f64), c.value[1..].to_vec(), c.step, (c.group, c.order, c.id.clone(), c.part.clone()))).collect::<Vec<_>>()
    };
    assert_eq!(now(&m), now(l));
    Package::from_bytes(b).unwrap()
}

#[test]
fn one_of_each() {
    let (mut l, mut e) = new();
    for (k, kind) in KINDS.into_iter().enumerate() {
        let link = if kind == Kind::Group { String::new() } else { format!("$H${}", k + 1) };
        assert_eq!(e.insert_control(&mut l, 0, make(kind, 3 * k as u32, &link)).unwrap(), k);
        same(&l, &mut e);
    }
    // Each one changes its cell.
    let cell = |l: &Workbook, f| l.visible(&l.sheets[0], f, 7);
    assert!(e.press_control(&mut l, 0, 0).unwrap() && e.press_control(&mut l, 0, 1).unwrap());
    for (k, n, now) in [(3, 2, "2"), (4, 9, "3"), (5, 4, "4"), (6, 101, "100")] {
        assert!(e.set_control(&mut l, 0, k, n).unwrap());
        assert_eq!(cell(&l, k as u32), now);
        assert!(!e.set_control(&mut l, 0, k, n).unwrap(), "nothing changes: no step");
    }
    same(&l, &mut e);
    e.undo(&mut l, false).unwrap();
    assert_eq!((cell(&l, 6).as_str(), cell(&l, 5).as_str()), ("", "4"));
    // And all of it goes back.
    while e.undo(&mut l, false).is_some() {}
    assert!(l.sheets[0].controls.is_empty());
    while e.undo(&mut l, true).is_some() {}
    assert_eq!((l.sheets[0].controls.len(), cell(&l, 6).as_str()), (7, "100"));
    same(&l, &mut e);
}
#[test]
fn without_a_cell_they_keep_it() {
    let (mut l, mut e) = new();
    e.insert_control(&mut l, 0, make(Kind::Drop, 0, "")).unwrap();
    e.insert_control(&mut l, 0, make(Kind::Spin, 3, "")).unwrap();
    assert!(e.set_control(&mut l, 0, 0, 2).unwrap() && e.set_control(&mut l, 0, 1, -7).is_ok_and(|x| !x) && e.set_control(&mut l, 0, 1, 7).unwrap());
    let v = same(&l, &mut e);
    drop(v);
    let c = &l.sheets[0].controls;
    assert_eq!((c[0].chosen, c[1].value), (2, [7, 0, 10]));
    // A row above: everything goes on with them.
    e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
    assert_eq!((l.sheets[0].controls[0].source.as_str(), l.sheets[0].controls[0].anchor[2], l.sheets[0].controls[0].chosen), ("$F$2:$F$4", 1, 2));
    same(&l, &mut e);
}
#[test]
fn options_go_together() {
    let (mut l, mut e) = new();
    e.insert_control(&mut l, 0, make(Kind::Radio, 0, "$H$1")).unwrap();
    // The next one takes the cell of its group.
    e.insert_control(&mut l, 0, make(Kind::Radio, 2, "")).unwrap();
    e.insert_control(&mut l, 0, make(Kind::Radio, 4, "")).unwrap();
    assert!(l.sheets[0].controls.iter().all(|c| c.link == "$H$1"));
    e.press_control(&mut l, 0, 2).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 0, 7), "3");
    let mut q = same(&l, &mut e);
    let vml = q.names().find(|n| n.ends_with(".vml")).unwrap().to_string();
    let s = String::from_utf8(q.part(&vml).unwrap()).unwrap();
    // As Excel writes them: only the first has the cell.
    assert_eq!((s.matches("FmlaLink>").count(), s.matches("FirstButton").count()), (2, 1));
    // A box around the last two: they are a group of their own.
    let c = Control { anchor: [0, 0, 2, 0, 5, 0, 7, 0], ..make(Kind::Group, 0, "") };
    e.insert_control(&mut l, 0, c).unwrap();
    assert_eq!(l.sheets[0].controls.iter().map(|c| (c.group, c.order)).collect::<Vec<_>>(), [(0, 1), (4, 1), (4, 2), (0, 0)]);
    same(&l, &mut e);
    // The new cell of one is that of the two.
    let c = Control { link: "$H$9".into(), ..l.sheets[0].controls[2].clone() };
    e.change_control(&mut l, 0, 2, &c).unwrap();
    assert_eq!(l.sheets[0].controls.iter().map(|c| c.link.as_str()).collect::<Vec<_>>(), ["$H$1", "$H$9", "$H$9", ""]);
    same(&l, &mut e);
    // The first goes: the next one has the cell.
    e.remove_control(&mut l, 0, 1).unwrap();
    assert_eq!(l.sheets[0].controls[1].link, "$H$9");
    same(&l, &mut e);
}
#[test]
fn changing_and_removing() {
    let (mut l, mut e) = new();
    // Next to a note, that goes on being there.
    e.set_comment(&mut l, 0, (0, 0), Some("nota".into())).unwrap();
    e.insert_control(&mut l, 0, make(Kind::Scroll, 0, "$H$1")).unwrap();
    let c = Control { value: [3, 1, 20], step: [2, 5], anchor: [2, 0, 4, 0, 2, 20, 9, 0], link: "Uno!$H$2".into(), ..l.sheets[0].controls[0].clone() };
    e.change_control(&mut l, 0, 0, &c).unwrap();
    assert!(!l.sheets[0].controls[0].horizontal());
    same(&l, &mut e);
    // What cannot be.
    for bad in [Control { link: "nada".into(), ..c.clone() }, Control { value: [0, 9, 1], ..c.clone() }] {
        assert!(e.change_control(&mut l, 0, 0, &bad).is_err() && e.insert_control(&mut l, 0, bad).is_err());
    }
    assert!(e.insert_control(&mut l, 0, make(Kind::Button, 0, "")).is_err());
    e.remove_control(&mut l, 0, 0).unwrap();
    same(&l, &mut e);
    assert_eq!((l.sheets[0].controls.len(), l.sheets[0].comments.len()), (0, 1));
    e.set_comment(&mut l, 0, (4, 0), Some("otra".into())).unwrap();
    e.undo(&mut l, false).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(l.sheets[0].controls[0], c);
    same(&l, &mut e);
}
/// In a workbook of Excel each control is in four places: a new one too, and it leaves none.
#[test]
fn in_a_workbook_with_parts() {
    let (mut l, mut e) = crate::controls_move::tests::book("<x:SizeWithCells/>");
    let k = e.insert_control(&mut l, 0, Control { source: "Dos!$A$1:$A$4".into(), ..make(Kind::List, 1, "$D$9") }).unwrap();
    assert_eq!(k, 2);
    assert!(l.sheets[0].controls[2].part.is_some());
    e.set_control(&mut l, 0, 2, 3).unwrap();
    assert_eq!(crate::controls_move::tests::said(&l, &mut e).len(), 3);
    let c = Control { anchor: [4, 1, 9, 1, 6, 1, 12, 1], text: "Nuevo".into(), ..l.sheets[0].controls[0].clone() };
    e.change_control(&mut l, 0, 0, &c).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 0, 2).unwrap();
    assert_eq!(crate::controls_move::tests::said(&l, &mut e)[0], (11, 14, "$D$6".to_string(), String::new()));
    for left in [2, 1, 0] {
        e.remove_control(&mut l, 0, 0).unwrap();
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        assert_eq!(l.sheets[0].controls.len(), left);
        assert_eq!(q.names().filter(|n| n.contains("ctrlprop")).count(), left);
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        assert_eq!((s.matches("<control ").count(), s.contains("<controls")), (left, left > 0), "{s}");
        assert_eq!(String::from_utf8(q.part("xl/drawings/drawing1.xml").unwrap()).unwrap().matches("compatExt").count(), left);
    }

}
