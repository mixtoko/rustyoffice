//! Sorting by colour, sorting to another place, and what goes with a row: its notes and links.
use crate::edit::Editor;
use crate::sort_options::{By, SortKey, SortOptions};
use crate::{Range, Restyle, Workbook};
use ooxml::Package;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn new(rows: &[&[&str]]) -> (Workbook, Editor) {
    let b = crate::blank::template("Hoja1").write().unwrap();
    let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
    let mut e = Editor::new(b, false).unwrap();
    let v = rows.iter().enumerate().flat_map(|(f, x)| x.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
    e.write(&mut l, 0, v).unwrap();
    (l, e)
}
fn again(l: &Workbook, e: &mut Editor) -> (Workbook, Package) {
    let mut q = Package::from_bytes(e.bytes(l).unwrap()).unwrap();
    (Workbook::from_package(&mut q, &mut |_| {}).unwrap(), q)
}
fn col(l: &Workbook, a1: &str) -> Vec<String> {
    let r = r(a1);
    (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[0], f, c)).collect()
}
fn by(at: u32, by: By, descending: bool) -> SortKey {
    SortKey { at, by, descending }
}
fn notes(l: &Workbook) -> Vec<(u32, u32, &str)> {
    l.sheets[0].comments.iter().map(|(p, t)| (p.0, p.1, t.lines().last().unwrap_or(""))).collect()
}
fn links(l: &Workbook) -> Vec<(String, String)> {
    let mut v: Vec<_> = l.sheets[0].links.iter().map(|x| (x.range.a1(), x.target.clone())).collect();
    v.sort();
    v
}

#[test]
fn a_colour_goes_first_or_last() {
    let (mut l, mut e) = new(&[&["n"], &["4"], &["3"], &["2"], &["1"]]);
    let paint = |l: &mut Workbook, e: &mut Editor, a: &str, x: Restyle| e.style(l, 0, r(a), &|_, _| vec![x.clone()]).unwrap();
    paint(&mut l, &mut e, "A2", Restyle::Fill(Some(0xFFFF00)));
    paint(&mut l, &mut e, "A4", Restyle::Fill(Some(0xFFFF00)));
    paint(&mut l, &mut e, "A3", Restyle::Color(Some(0xFF0000)));
    let o = SortOptions::default();
    let keys = [by(0, By::Fill(Some(0xFFFF00)), false), by(0, By::Value, false)];
    e.sort_keys(&mut l, 0, r("A1:A5"), &keys, true, o).unwrap();
    assert_eq!(col(&l, "A2:A5"), ["2", "4", "1", "3"]);
    // The colour goes with its cell, in the file too.
    let (m, _) = again(&l, &mut e);
    let yellow = |l: &Workbook| (1..5).map(|f| l.shown_color(&l.sheets[0], f, 0, true) == Some(0xFFFF00)).collect::<Vec<_>>();
    assert_eq!((yellow(&l), yellow(&m)), (vec![true, true, false, false], vec![true, true, false, false]));
    e.sort_keys(&mut l, 0, r("A1:A5"), &[by(0, By::Letters(Some(0xFF0000)), true), by(0, By::Value, true)], true, o).unwrap();
    assert_eq!(col(&l, "A2:A5"), ["4", "2", "1", "3"]);
    // Those without a background.
    e.sort_keys(&mut l, 0, r("A1:A5"), &[by(0, By::Fill(None), false)], true, o).unwrap();
    assert_eq!(col(&l, "A2:A5"), ["1", "3", "4", "2"]);
}

#[test]
fn a_sorted_copy_elsewhere() {
    let (mut l, mut e) = new(&[&["n", "twice"], &["3", "=A2*2"], &["1", "=A3*2"], &["2", "=A4*2"]]);
    let before = col(&l, "A1:B4");
    let (o, keys) = (SortOptions::default(), [by(0, By::Value, false)]);
    assert_eq!(e.sort_to(&mut l, 0, r("A1:B4"), &keys, true, o, (0, 5, 3)).unwrap(), r("D6:E9"));
    assert_eq!(col(&l, "A1:B4"), before, "the data stay");
    assert_eq!(col(&l, "D6:E9"), ["n", "twice", "1", "2", "2", "4", "3", "6"]);
    assert_eq!(l.sheets[0].formula(6, 4).as_deref(), Some("D7*2"));
    let (m, _) = again(&l, &mut e);
    assert_eq!(col(&m, "D6:E9"), col(&l, "D6:E9"));
    // One step, and never over the data nor out of the sheet.
    e.undo(&mut l, false).unwrap();
    assert_eq!(col(&l, "D6:E9"), vec![""; 8]);
    assert_eq!(col(&l, "A1:B4"), before);
    assert!(e.sort_to(&mut l, 0, r("A1:B4"), &keys, true, o, (0, 3, 1)).is_err());
    assert!(e.sort_to(&mut l, 0, r("A1:B4"), &keys, true, o, (0, crate::MAX_ROWS - 3, 0)).is_err());
    assert!(e.sort_to(&mut l, 0, r("A1:B4"), &keys, true, o, (0, 0, crate::MAX_COLS - 1)).is_err());
    // Columns by a row.
    let (mut l, mut e) = new(&[&["a", "b", "c"], &["2", "3", "1"]]);
    let columns = SortOptions { columns: true, ..o };
    e.sort_to(&mut l, 0, r("A1:C2"), &[by(1, By::Value, true)], false, columns, (0, 5, 3)).unwrap();
    assert_eq!(col(&l, "D6:F7"), ["b", "a", "c", "3", "2", "1"]);
}

#[test]
fn notes_and_links_go_with_their_row() {
    let (mut l, mut e) = new(&[&["k", "v"], &["c", "3"], &["a", "1"], &["b", "2"]]);
    e.set_comment(&mut l, 0, (1, 0), Some("of c".into())).unwrap();
    e.set_comment(&mut l, 0, (3, 1), Some("of b".into())).unwrap();
    e.show_comment(&mut l, 0, (1, 0), true).unwrap();
    e.link(&mut l, 0, (1, 1), Some("https://example.org/c".into()), None).unwrap();
    e.link(&mut l, 0, (2, 0), Some("https://example.org/a".into()), None).unwrap();
    let before = (notes(&l).into_iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), links(&l));
    e.sort_by(&mut l, 0, r("A1:B4"), &[(0, false)], true).unwrap();
    assert_eq!(col(&l, "A2:A4"), ["a", "b", "c"]);
    let check = |l: &Workbook| {
        assert_eq!(notes(l), [(2, 1, "of b"), (3, 0, "of c")]);
        assert_eq!(links(l), [("A2".to_string(), "https://example.org/a".to_string()), ("B4".into(), "https://example.org/c".into())]);
        assert_eq!(l.sheets[0].visible_notes.iter().copied().collect::<Vec<_>>(), [(3, 0)]);
    };
    check(&l);
    let (m, mut q) = again(&l, &mut e);
    check(&m);
    // The box of each note says the same cell.
    let vml = q.names().find(|n| n.to_lowercase().contains("vml") && !n.contains("_rels")).unwrap().to_string();
    let t = String::from_utf8(q.part(&vml).unwrap().to_vec()).unwrap();
    let said: Vec<(String, String)> = t.split("<x:Row>").skip(1).map(|x| (x.split('<').next().unwrap().into(), x.split("<x:Column>").nth(1).unwrap().split('<').next().unwrap().into())).collect();
    assert_eq!((said.len(), said.contains(&("3".into(), "0".into())), said.contains(&("2".into(), "1".into()))), (2, true, true), "{said:?}");
    // At once back and forth.
    e.undo(&mut l, false).unwrap();
    assert_eq!((notes(&l).into_iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(), links(&l)), before);
    assert_eq!(col(&l, "A2:A4"), ["c", "a", "b"]);
    e.undo(&mut l, true).unwrap();
    check(&l);
}

#[test]
fn what_hangs_from_a_repeated_row_goes_with_it() {
    let (mut l, mut e) = new(&[&["a"], &["b"], &["a"], &["c"]]);
    for (f, t) in [(0, "first"), (2, "again"), (3, "of c")] {
        e.set_comment(&mut l, 0, (f, 0), Some(t.into())).unwrap();
    }
    e.link(&mut l, 0, (2, 0), Some("https://example.org/x".into()), None).unwrap();
    assert_eq!(e.remove_duplicates(&mut l, 0, r("A1:A4"), &[0], false).unwrap(), 1);
    let (m, _) = again(&l, &mut e);
    for l in [&l, &m] {
        assert_eq!(col(l, "A1:A4"), ["a", "b", "c", ""]);
        assert_eq!(notes(l), [(0, 0, "first"), (2, 0, "of c")]);
        assert!(links(l).is_empty());
    }
}

#[test]
fn notes_go_with_their_column() {
    let (mut l, mut e) = new(&[&["b", "a"], &["2", "1"]]);
    e.set_comment(&mut l, 0, (1, 0), Some("of b".into())).unwrap();
    e.sort_with(&mut l, 0, r("A1:B2"), &[(0, false)], false, SortOptions { columns: true, ..Default::default() }).unwrap();
    assert_eq!((col(&l, "A1:B2"), notes(&l)), (["a", "b", "1", "2"].map(String::from).to_vec(), vec![(1, 1, "of b")]));
}
