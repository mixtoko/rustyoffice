use super::*;
use crate::objects_many::{Item, Order};
use crate::pivot::tests::workbook;
use crate::shapes::Shape;

fn three() -> (Workbook, Editor) {
    let (mut l, mut e) = workbook(&["1;2", "3;4"]);
    for (k, t) in ["A", "B", "C"].iter().enumerate() {
        e.insert_shape(&mut l, 0, [40. * k as f64, 30., 100., 40.], &Shape { text: t.to_string(), ..Shape::new("rect") }).unwrap();
    }
    (l, e)
}
fn texts(e: &mut Editor, l: &Workbook) -> String {
    e.listed(l, 0).iter().map(|o| format!("{}{}", o.text, if o.hidden { "-" } else { "" })).collect::<Vec<_>>().join(" ")
}
fn reread(e: &mut Editor, l: &Workbook) -> (Workbook, Editor) {
    let b = e.bytes(l).unwrap();
    testdir::package::check("hidden objects", &b);
    let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    (l, Editor::new(b, false).unwrap())
}

#[test]
fn hidden_in_one_step_and_in_the_file() {
    let (mut l, mut e) = three();
    assert_eq!(texts(&mut e, &l), "C B A");
    e.hide_items(&mut l, 0, &[0, 2], true).unwrap();
    assert_eq!(texts(&mut e, &l), "C- B A-");
    // Nothing to do is not a step.
    let was = e.version();
    e.hide_items(&mut l, 0, &[0, 2], true).unwrap();
    assert_eq!(e.version(), was);
    assert!(l.sheets[0].leaves_out());
    let mut paper = l.clone();
    paper.on_paper();
    assert_eq!((paper.sheets[0].objects.len(), l.sheets[0].objects.len()), (1, 3));
    let (mut m, mut f) = reread(&mut e, &l);
    assert_eq!(texts(&mut f, &m), "C- B A-");
    f.hide_items(&mut m, 0, &[0, 1, 2], false).unwrap();
    let (n, mut g) = reread(&mut f, &m);
    assert_eq!(texts(&mut g, &n), "C B A");
    e.undo(&mut l, false).unwrap();
    assert_eq!(texts(&mut e, &l), "C B A");
    assert!(!l.sheets[0].leaves_out());
}
#[test]
fn a_hidden_one_keeps_its_place_and_its_name() {
    let (mut l, mut e) = three();
    e.hide_items(&mut l, 0, &[1], true).unwrap();
    e.rename_item(&mut l, 0, 1, " La <de> en\nmedio ").unwrap();
    e.order_items(&mut l, 0, &[1], Order::Front).unwrap();
    assert_eq!(texts(&mut e, &l), "B- C A");
    let (m, mut f) = reread(&mut e, &l);
    let v = f.listed(&m, 0);
    assert_eq!((v[0].name.as_str(), v[0].hidden, v[0].kind), ("La <de> enmedio", true, ObjectKind::Shape));
    // Copied, it is still hidden; in a group with another one, the group is what is seen.
    let (new, _) = e.duplicate_items(&mut l, 0, &[Item::Object(2)], (5., 5.)).unwrap();
    assert_eq!((new, texts(&mut e, &l)), (vec![Item::Object(3)], "B- B- C A".into()));
}
#[test]
fn nothing_to_glue_a_line_to() {
    let (mut l, mut e) = three();
    assert!(l.sheets[0].join_near((90., 30.), 3., None).is_some());
    e.hide_items(&mut l, 0, &[0, 1, 2], true).unwrap();
    assert!(l.sheets[0].join_near((90., 30.), 3., None).is_none());
    assert!(e.hide_items(&mut l, 0, &[9], true).is_ok() && e.rename_item(&mut l, 0, 9, "x").is_err() && e.listed(&l, 7).is_empty());
}
