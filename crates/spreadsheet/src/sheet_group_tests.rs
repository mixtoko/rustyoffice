//! The same change on several sheets at once.
use crate::edit::{Axis2, Editor};
use crate::{Range, Workbook};
use ooxml::Package;

#[test]
fn the_same_on_several_sheets() {
    let b = crate::blank::template("Hoja1").write().unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    for _ in 0..2 {
        e.add_sheet(&mut l, 0).unwrap();
    }
    let shown = |l: &Workbook, a: &str| -> Vec<String> { l.sheets.iter().map(|h| { let p = Range::read(a).unwrap(); l.visible(h, p.f0, p.c0) }).collect() };
    e.write(&mut l, 1, vec![(2, 0, "propio".into())]).unwrap();
    let n = e.done.len();
    e.on_sheets(&mut l, &[2, 0], &|e, l, i| e.write(l, i, vec![(0, 0, "3".into()), (0, 1, "=A1*2".into())])).unwrap();
    assert_eq!((shown(&l, "A1"), shown(&l, "B1")), (vec!["3".to_string(), "".into(), "3".into()], vec!["6".to_string(), "".into(), "6".into()]));
    // Rows, which keep the whole workbook, and cells, in the same step.
    e.on_sheets(&mut l, &[0, 1, 2], &|e, l, i| { e.insert(l, i, Axis2::Rows, 0, 2)?; e.write(l, i, vec![(0, 0, "título".into())]) }).unwrap();
    assert_eq!((shown(&l, "A5"), shown(&l, "B3"), e.done.len()), (vec!["".to_string(), "propio".into(), "".into()], vec!["6".to_string(), "".into(), "6".into()], n + 2));
    let b = e.bytes(&l).unwrap();
    let l2 = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(shown(&l2, "A1"), vec!["título"; 3]);
    e.undo(&mut l, false).unwrap();
    assert_eq!((shown(&l, "A1"), shown(&l, "A3")), (vec!["3".to_string(), "".into(), "3".into()], vec!["".to_string(), "propio".into(), "".into()]));
    e.undo(&mut l, false).unwrap();
    assert_eq!(shown(&l, "A1"), vec![""; 3]);
    e.undo(&mut l, true).unwrap();
    e.undo(&mut l, true).unwrap();
    assert_eq!((shown(&l, "A1"), shown(&l, "B3")), (vec!["título".to_string(); 3], vec!["6".to_string(), "".into(), "6".into()]));
    // If a sheet does not take it, none does, and what could be redone still can.
    e.undo(&mut l, false).unwrap();
    let v = e.version();
    assert!(e.on_sheets(&mut l, &[0, 1], &|e, l, i| if i == 1 { Err("no".into()) } else { e.write(l, i, vec![(0, 0, "mal".into())]) }).is_err());
    assert_eq!((shown(&l, "A1")[0].as_str(), e.version()), ("3", v));
    assert!(e.undo(&mut l, true).is_some());
}
