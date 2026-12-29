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

/// Every way of sorting, one after another, on what `f` prepares: the ways that change something
/// are undone at once, and the ones refused leave all as it was.
fn each_way(rows: &[&[&str]], range: &str, f: impl Fn(&mut Workbook, &mut Editor), check: impl Fn(&str, &Workbook, Result<(), String>)) {
    let full = |l: &Workbook| {
        let h = &l.sheets[0];
        let cells: Vec<_> = h
            .in_range(r("A1:Z40")).map(|(f, c)| (f, c.col, c.style, l.visible(h, f, c.col as u32), h.formula(f, c.col as u32))).filter(|x| x.2 != 0 || !x.3.is_empty()).collect();
        (cells, h.comments.clone(), h.visible_notes.clone(), links(l), h.merged.clone(), (0..40).map(|f| h.filtered(f)).collect::<Vec<_>>())
    };
    for way in ["values", "colour", "elsewhere", "columns"] {
        let (mut l, mut e) = new(rows);
        f(&mut l, &mut e);
        let (before, steps) = (full(&l), e.done.len());
        let key = [by(0, if way == "colour" { By::Fill(Some(0xFFFF00)) } else { By::Value }, way == "columns")];
        let o = SortOptions { columns: way == "columns", ..Default::default() };
        let done = if way == "elsewhere" { e.sort_to(&mut l, 0, r(range), &key, true, o, (0, 20, 5)).map(|_| ()) } else { e.sort_keys(&mut l, 0, r(range), &key, way != "columns", o) };
        let good = done.is_ok();
        check(way, &l, done);
        let after = full(&l);
        assert_eq!(e.done.len(), steps + (after != before) as usize, "{way}: one step");
        if !good {
            assert_eq!(after, before, "{way}: refused, nothing changes");
        } else if after != before {
            e.undo(&mut l, false).unwrap();
            assert_eq!(full(&l), before, "{way}: undone at once");
            e.undo(&mut l, true).unwrap();
            assert_eq!(full(&l), after, "{way}: and done again");
        }
    }
}
const LIST: [&[&str]; 6] = [&["k", "v"], &["d", "1"], &["x", "0"], &["b", "2"], &["a", "3"], &["c", "4"]];
fn dressed(l: &mut Workbook, e: &mut Editor) {
    for (f, t) in [(1, "of d"), (2, "of x"), (4, "of a")] {
        e.set_comment(l, 0, (f, 0), Some(t.into())).unwrap();
    }
    e.link(l, 0, (3, 1), Some("https://example.org/b".into()), None).unwrap();
    e.style(l, 0, r("A6"), &|_, _| vec![Restyle::Fill(Some(0xFFFF00))]).unwrap();
}

#[test]
fn what_a_filter_hides_stays_in_its_place() {
    let prepare = |l: &mut Workbook, e: &mut Editor| {
        dressed(l, e);
        let k = crate::filter::Condition { op: crate::filter::Comparison::NotEquals, value: "x".into() };
        e.filter_by(l, 0, 0, Some(crate::filter::Criterion::Conditions { list: vec![k], y: false }), Some(r("A1:B6"))).unwrap();
        assert!(l.sheets[0].filtered(2));
    };
    each_way(&LIST, "A1:B6", prepare, |way, l, done| {
        done.unwrap();
        let (list, wanted): (_, &[(u32, u32, &str)]) = match way {
            "values" => (["a", "x", "b", "c", "d"], &[(1, 0, "of a"), (2, 0, "of x"), (5, 0, "of d")]),
            "colour" => (["c", "x", "d", "b", "a"], &[(2, 0, "of x"), (3, 0, "of d"), (5, 0, "of a")]),
            "columns" => (["1", "0", "2", "3", "4"], &[(1, 1, "of d"), (2, 1, "of x"), (4, 1, "of a")]),
            _ => (["d", "x", "b", "a", "c"], &[(1, 0, "of d"), (2, 0, "of x"), (4, 0, "of a")]),
        };
        assert_eq!(col(l, "A2:A6"), list, "{way}");
        if way == "elsewhere" {
            // Only what is seen, together.
            assert_eq!(col(l, "F21:G26"), ["k", "v", "a", "3", "b", "2", "c", "4", "d", "1", "", ""]);
            assert_eq!(notes(l), [(1, 0, "of d"), (2, 0, "of x"), (4, 0, "of a"), (21, 5, "of a"), (24, 5, "of d")]);
        } else {
            assert_eq!(notes(l), wanted, "{way}");
        }
        assert!(l.sheets[0].filtered(2), "{way}");
    });
}

#[test]
fn merged_cells_are_not_sorted() {
    let prepare = |l: &mut Workbook, e: &mut Editor| {
        dressed(l, e);
        e.write(l, 0, vec![(2, 1, String::new())]).unwrap();
        e.merge(l, 0, r("A3:B3")).unwrap();
    };
    each_way(&LIST, "A1:B6", prepare, |way, _, done| assert!(done.unwrap_err().contains("combinadas"), "{way}"));
    // Nor is a copy left over some of them, sorted or filtered.
    let (mut l, mut e) = new(&LIST);
    e.merge(&mut l, 0, r("F22:G23")).unwrap();
    let steps = e.done.len();
    let to = (0, 20, 5);
    assert!(e.sort_to(&mut l, 0, r("A1:B6"), &[by(0, By::Value, false)], true, Default::default(), to).unwrap_err().contains("combinadas"));
    assert!(e.copy_rows(&mut l, 0, r("A1:B6"), &[1, 2], to).unwrap_err().contains("combinadas"));
    assert_eq!((l.sheets[0].merged.clone(), col(&l, "F21:F26"), e.done.len()), (vec![r("F22:G23")], vec![String::new(); 6], steps));
}

#[test]
fn a_protected_sheet_is_not_sorted() {
    let prepare = |l: &mut Workbook, e: &mut Editor| {
        dressed(l, e);
        e.protect(l, 0, true).unwrap();
    };
    each_way(&LIST, "A1:B6", prepare, |way, _, done| assert!(done.unwrap_err().contains("protegida"), "{way}"));
    // What is not locked is, if the sheet lets sort.
    let open = |l: &mut Workbook, e: &mut Editor| {
        dressed(l, e);
        e.style(l, 0, r("A1:G30"), &|_, _| vec![Restyle::Locked(false)]).unwrap();
        let mut p = crate::protection::Permissions::default();
        p.set(crate::protection::Permission::Sort, true);
        e.protect_sheet(l, 0, "", p).unwrap();
    };
    each_way(&LIST, "A1:B6", open, |way, l, done| {
        // Notes are not pasted in a protected sheet.
        assert_eq!(done.err().as_deref(), (way == "elsewhere").then_some("La hoja está protegida"), "{way}");
        if way == "values" {
            assert_eq!((col(l, "A2:A6"), notes(l)), (["a", "b", "c", "d", "x"].map(String::from).to_vec(), vec![(1, 0, "of a"), (4, 0, "of d"), (5, 0, "of x")]));
        }
    });
}

/// Enough rows for the way of the big sheets.
#[test]
fn a_big_list_takes_its_notes_along() {
    const N: u32 = 6_000;
    let (mut l, mut e) = new(&[&["n", "f"]]);
    e.write(&mut l, 0, (1..=N).flat_map(|f| [(f, 0, (N - f).to_string()), (f, 1, format!("=A{}*2", f + 1))]).collect()).unwrap();
    e.set_comment(&mut l, 0, (1, 0), Some("first".into())).unwrap();
    e.link(&mut l, 0, (N, 1), Some("https://example.org/last".into()), None).unwrap();
    let steps = e.done.len();
    e.sort_by(&mut l, 0, Range { f0: 0, c0: 0, f1: N, c1: 1 }, &[(0, false)], true).unwrap();
    let there = |l: &Workbook| (notes(l).into_iter().map(|x| (x.0, x.1, x.2.to_string())).collect::<Vec<_>>(), links(l)[0].0.clone(), l.visible(&l.sheets[0], 1, 0), l.visible(&l.sheets[0], N, 1));
    assert_eq!(there(&l), (vec![(N, 0, "first".to_string())], "B2".into(), "0".into(), (2 * (N - 1)).to_string()));
    assert_eq!(there(&again(&l, &mut e).0), there(&l));
    assert_eq!(e.done.len(), steps + 1);
    e.undo(&mut l, false).unwrap();
    assert_eq!(there(&l).0, [(1, 0, "first".to_string())]);
}

/// `n` rows with those links, as a file has them.
fn linked(n: u32, refs: impl Iterator<Item = String>) -> (Workbook, Editor) {
    let mut q = crate::blank::template("H");
    let part = "xl/worksheets/sheet1.xml";
    let x = String::from_utf8(q.part(part).unwrap().to_vec()).unwrap();
    let rows: String = (1..=n).map(|f| format!("<row r=\"{f}\"><c r=\"A{f}\"><v>{}</v></c><c r=\"B{f}\"><v>{f}</v></c></row>", n - f)).collect();
    let links: String = refs.map(|r| format!("<hyperlink ref=\"{r}\" location=\"H!A1\"/>")).collect();
    let (a, b) = (x.find("<sheetData").unwrap(), x.find("<pageMargins").unwrap_or_else(|| x.find("</worksheet>").unwrap()));
    q.set(part, format!("{}<sheetData>{rows}</sheetData><hyperlinks>{links}</hyperlinks>{}", &x[..a], &x[b..]).into_bytes());
    let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    (l, Editor::from_package(q).unwrap())
}

#[test]
fn a_link_of_many_cells_is_not_left_in_pieces() {
    let refs = |l: &Workbook| links(l).into_iter().map(|x| x.0).collect::<Vec<_>>();
    // Of the whole list: the same cells in another order.
    let (mut l, mut e) = linked(499, ["B1:B499".to_string(), "A1:B499".into()].into_iter());
    e.sort_by(&mut l, 0, r("A1:B499"), &[(0, false)], false).unwrap();
    assert_eq!((refs(&l), refs(&again(&l, &mut e).0)), (vec!["A1:B499".to_string(), "B1:B499".into()], vec!["A1:B499".to_string(), "B1:B499".into()]));
    // Of a part, that goes to the other end together, and one that is half out of what is sorted.
    let (mut l, mut e) = linked(100, ["A1:B10".to_string(), "B20:C29".into()].into_iter());
    e.sort_by(&mut l, 0, r("A1:B100"), &[(0, false)], false).unwrap();
    assert_eq!((refs(&l), refs(&again(&l, &mut e).0)), (vec!["A91:B100".to_string(), "B72:B81".into(), "C20:C29".into()], vec!["A91:B100".to_string(), "B72:B81".into(), "C20:C29".into()]));
}

/// A file with thousands of links over the same cells does not fill the memory.
#[test]
fn links_over_the_same_cells_do_not_multiply() {
    // Every other row, so that each cell would be a link of its own.
    let (mut l, mut e) = linked(1000, (0..3000).map(|k| format!("A{}:J{}", 1 + k % 7, 990 + k % 11)));
    let values = (0..1000u32).map(|f| (f, 0, ((f * 501) % 1000).to_string())).collect();
    e.write(&mut l, 0, values).unwrap();
    let t = testdir::CpuTimer::start();
    e.sort_by(&mut l, 0, r("A1:B1000"), &[(0, false)], false).unwrap();
    assert!(t.elapsed().as_secs_f32() < 10., "{:?}", t.elapsed());
    assert!((3000..=65_530).contains(&l.sheets[0].links.len()), "{}", l.sheets[0].links.len());
    assert_eq!(links(&again(&l, &mut e).0), links(&l));
}
/// Sorting leaves it where it is, but a total that goes up with the rows it adds has no rows left, and says so to those that use it.
#[test]
fn a_total_sorted_with_its_rows() {
    let (mut l, mut e) = crate::pivot::tests::workbook(&["a;1", "b;2", "t;=SUM(B1:B2)", "", ";=MAX(B1:B3)"]);
    let see = |l: &Workbook, a: &str| crate::cell_ref(a).map(|p| l.visible(&l.sheets[0], p.0, p.1)).unwrap();
    e.put_back(&mut l, 0, Range::read("A1:B3").unwrap(), &[0, 1, 2], &[2, 1, 0]).unwrap();
    assert_eq!(l.sheets[0].formula(0, 1).as_deref(), Some("SUM(#REF!)"));
    assert_eq!((see(&l, "A1"), see(&l, "B1"), see(&l, "B5")), ("t".into(), "#¡REF!".into(), "#¡REF!".into()));
    e.undo(&mut l, false).unwrap();
    assert_eq!((see(&l, "B3"), see(&l, "B5")), ("3".into(), "3".into()));
    // As older versions wrote it.
    for f in ["SUM(#REF!:B1)", "SUM(B1:#REF!)", "SUM(Hoja1!#REF!:B1)", "SUM(Hoja1!A1:#REF!)", "SUM(#REF!:#REF!)", "SUM(#ref!:$B$1)+1"] {
        e.write(&mut l, 0, vec![(6, 0, format!("={f}"))]).unwrap();
        assert_eq!(see(&l, "A7"), "#¡REF!", "{f}");
    }
}
/// What a row reads in another sheet has not moved: it still reads the same, and gives what it gave.
#[test]
fn what_is_read_in_another_sheet_stays_when_sorting() {
    for n in [4u32, 2000] {
        let (mut l, mut e) = new(&[&["n", "other", "both"]]);
        e.add_sheet(&mut l, 0).unwrap();
        let name = l.sheets[1].name.clone();
        e.write(&mut l, 1, (1..=n + 3).map(|f| (f, 0, (f * 10).to_string())).collect()).unwrap();
        let row = |f: u32| [(f, 0, f.to_string()), (f, 1, format!("=SUM({name}!A{}:A{})", f + 1, f + 2)), (f, 2, format!("=A{0}+Hoja1!A{0}+{name}!A{0}+{name}!$A$2", f + 1))];
        e.write(&mut l, 0, (1..=n).flat_map(row).collect()).unwrap();
        let see = |l: &Workbook| (1..=n).map(|f| [0, 1, 2].map(|c| l.visible(&l.sheets[0], f, c))).collect::<Vec<_>>();
        let mut was = see(&l);
        assert_eq!(was[0], ["1", "30", "22"]);
        let all = Range { f0: 0, c0: 0, f1: n, c1: 2 };
        e.sort_by(&mut l, 0, all, &[(0, true)], true).unwrap();
        was.reverse();
        assert_eq!(see(&l), was);
        assert_eq!(l.sheets[0].formula(n, 2).unwrap(), format!("A{0}+Hoja1!A{0}+{name}!A2+{name}!$A$2", n + 1));
        assert_eq!(see(&again(&l, &mut e).0), was);
        e.undo(&mut l, false).unwrap();
        was.reverse();
        assert_eq!(see(&l), was);
        // The rows that go up when some are taken away, too.
        e.write(&mut l, 0, vec![(2, 0, "1".into())]).unwrap();
        assert_eq!(e.remove_duplicates(&mut l, 0, all, &[0], true), Ok(1));
        assert_eq!(see(&l)[1..n as usize - 1], was[2..]);
    }
    // Columns, and names with quotes.
    let (mut l, mut e) = new(&[&["2", "1"]]);
    e.add_sheet(&mut l, 0).unwrap();
    e.rename(&mut l, 1, "The other, one").unwrap();
    e.write(&mut l, 1, vec![(0, 0, "a".into()), (0, 1, "b".into())]).unwrap();
    e.write(&mut l, 0, vec![(1, 0, "='The other, one'!A1&A1".into()), (1, 1, "='The other, one'!B1&B1".into())]).unwrap();
    let o = SortOptions { columns: true, ..Default::default() };
    e.sort_keys(&mut l, 0, r("A1:B2"), &[by(0, By::Value, false)], false, o).unwrap();
    assert_eq!(col(&l, "A1:B2"), ["1", "2", "b1", "a2"]);
}
