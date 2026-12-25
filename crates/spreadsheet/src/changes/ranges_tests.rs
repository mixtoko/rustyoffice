use super::tests::{of, open, seen_with, through_ods};
use super::*;
use crate::edit::{Axis2, Editor};
use crate::filter::Criterion;

/// A table in A1:C4 of the first sheet, and a filtered list in F1:G5, with formulas that say them.
fn book(header: bool) -> (Workbook, Editor) {
    let (mut l, mut e) = open(&crate::blank::template("Uno").write().unwrap());
    e.add_sheet(&mut l, 0).unwrap();
    let v = [["Name", "Qty", "Day", "", "", "Who", "Much"], ["a", "1", "4", "", "", "x", "10"], ["b", "2", "5", "", "", "y", "20"], ["c", "3", "6", "", "", "x", "30"], ["", "", "", "", "", "y", "40"]];
    e.write(&mut l, 0, v.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
    let t = e.create_table(&mut l, 0, Range { f0: 0, f1: 3, c0: 0, c1: 2 }, true, None).unwrap();
    if !header {
        let x = crate::tables_edit::Settings { header, ..crate::tables_edit::Settings::of(&l.sheets[0].tables[0]) };
        e.set_table(&mut l, 0, 0, &x).unwrap();
    }
    e.filter_values(&mut l, 0, Some(Range { f0: 0, f1: 4, c0: 5, c1: 6 })).unwrap();
    e.write(&mut l, 1, vec![(0, 0, format!("=ROWS({t})")), (1, 0, format!("=COLUMNS({t})")), (2, 0, format!("=SUM({t}[Qty])")), (3, 0, "=SUBTOTAL(9,Uno!G2:G5)".into())]).unwrap();
    (l, e)
}
type Seen = (Vec<(Range, Vec<String>, Option<Range>)>, Option<Range>, Vec<bool>, Vec<String>);
fn all(l: &Workbook) -> Seen {
    let h = &l.sheets[0];
    let tables = h.tables.iter().map(|t| (t.range, t.columns.clone(), t.filter.as_ref().map(|g| g.range))).collect();
    (tables, h.filter.as_ref().map(|g| g.range), (0..12).map(|f| h.height.size(f) == 0.).collect(), seen_with(l, true).lines().filter(|x| !x.ends_with(": ") && !x.ends_with(":")).map(String::from).collect())
}
/// Only what is different.
fn same(now: Seen, was: &Seen, what: &str) {
    assert_eq!((&now.0, &now.1, &now.2), (&was.0, &was.1, &was.2), "{what}");
    let left = |a: &Seen, b: &Seen| a.3.iter().filter(|x| !b.3.contains(x)).cloned().collect::<Vec<_>>();
    assert_eq!(left(&now, was), left(was, &now), "{what}");
}
fn write(e: &mut Editor, l: &mut Workbook, f: u32, c: u32, t: &str) {
    e.write(l, 0, vec![(f, c, t.into())]).unwrap();
}
fn delete(e: &mut Editor, l: &mut Workbook, axis: Axis2, at: u32, n: i64) {
    e.insert(l, 0, axis, at, -n).unwrap();
}
/// Whatever was done, rejecting it all leaves the ranges as they were: here, in the file once it is
/// saved, and after undoing and doing it again.
#[test]
fn ranges_come_back() {
    use Axis2::{Columns, Rows};
    type Do = fn(&mut Editor, &mut Workbook);
    let some: Vec<(&str, bool, Do)> = vec![
        ("a row more", true, |e, l| write(e, l, 4, 0, "d")),
        ("several, one by one", true, |e, l| (4..8).for_each(|f| write(e, l, f, 1, "9"))),
        ("a column more", true, |e, l| write(e, l, 2, 3, "z")),
        ("a column more, by its title", true, |e, l| write(e, l, 0, 3, "Of")),
        ("a column more, that a formula says", true, |e, l| {
            write(e, l, 0, 3, "Of");
            let t = l.sheets[0].tables[0].name.clone();
            write(e, l, 9, 0, &format!("=COUNTA({t}[Of])"));
        }),
        ("both", true, |e, l| {
            write(e, l, 4, 0, "d");
            write(e, l, 4, 3, "z");
        }),
        ("typed and emptied", true, |e, l| {
            write(e, l, 4, 0, "d");
            write(e, l, 4, 0, "");
        }),
        ("more, and the column deleted", true, |e, l| {
            write(e, l, 1, 3, "z");
            delete(e, l, Columns, 3, 1);
        }),
        ("more, and the last two rows deleted", true, |e, l| {
            write(e, l, 4, 0, "d");
            delete(e, l, Rows, 3, 2);
            write(e, l, 3, 0, "n");
        }),
        ("the last row", true, |e, l| delete(e, l, Rows, 3, 1)),
        ("the last ones, one by one", true, |e, l| (2..4).rev().for_each(|f| delete(e, l, Rows, f, 1))),
        ("one in the middle, and the last one", true, |e, l| {
            delete(e, l, Rows, 2, 1);
            delete(e, l, Rows, 2, 1);
        }),
        ("the last column", true, |e, l| delete(e, l, Columns, 2, 1)),
        ("the first column, and the last one", true, |e, l| {
            delete(e, l, Columns, 0, 1);
            delete(e, l, Columns, 1, 1);
        }),
        ("the last row, and rows above", true, |e, l| {
            delete(e, l, Rows, 3, 1);
            e.insert(l, 0, Rows, 1, 2).unwrap();
        }),
        ("the first row, with no titles", false, |e, l| delete(e, l, Rows, 1, 1)),
        ("a column more, with no titles", false, |e, l| write(e, l, 1, 3, "z")),
        ("titles of the filter", false, |e, l| delete(e, l, Rows, 0, 1)),
        ("columns of the filter", true, |e, l| {
            delete(e, l, Columns, 6, 1);
            write(e, l, 1, 6, "7");
        }),
        ("rows of the filter", true, |e, l| delete(e, l, Rows, 4, 1)),
        ("a title, and something over what says it", true, |e, l| {
            write(e, l, 0, 1, "=1+1");
            e.write(l, 1, vec![(2, 0, "x".into())]).unwrap();
        }),
        ("what says a title deleted, and then the title", true, |e, l| {
            e.insert(l, 1, Rows, 2, -1).unwrap();
            write(e, l, 0, 1, "Much");
        }),
        ("a title, what says it deleted, and the title again", true, |e, l| {
            write(e, l, 0, 1, "Much");
            e.insert(l, 1, Rows, 1, -2).unwrap();
            write(e, l, 0, 1, "Many");
        }),
        ("two titles that change places", true, |e, l| {
            e.write(l, 0, vec![(0, 0, "Qty".into()), (0, 1, "Name".into())]).unwrap();
            e.write(l, 1, vec![(2, 0, "".into())]).unwrap();
        }),
        ("the filter goes on", true, |e, l| {
            write(e, l, 5, 5, "x");
            write(e, l, 6, 5, "z");
            e.filter_column(l, 0, 5, Some(vec!["x".into(), "y".into(), "z".into()])).unwrap();
            e.filter_column(l, 0, 5, None).unwrap();
        }),
    ];
    for (what, header, f) in some {
        let (mut l, mut e) = book(header);
        let before = all(&l);
        e.record_changes(&mut l, true).unwrap();
        let from = e.version();
        f(&mut e, &mut l);
        let after = all(&l);
        while e.version() != from {
            e.undo(&mut l, false).unwrap();
        }
        same(all(&l), &before, what);
        assert!(l.changes.as_ref().unwrap().areas.is_empty(), "{what}");
        while e.undo(&mut l, true).is_some() {}
        same(all(&l), &after, what);
        let (mut m, mut d) = open(&e.bytes(&l).unwrap());
        assert_eq!(m.changes.as_ref().unwrap().areas.len(), l.changes.as_ref().unwrap().areas.len(), "{what}");
        // In OpenDocument, with what only this program reads.
        let (mut o, mut c) = open(&through_ods(&e.bytes(&l).unwrap(), true));
        let done = c.decide_all(&mut o, false).unwrap();
        assert_eq!((done.left, done.why), (0, None), "{what}");
        let ranges = |l: &Workbook| (l.sheets[0].tables.iter().map(|t| (t.range, t.columns.clone())).collect::<Vec<_>>(), l.sheets[0].filter.as_ref().map(|g| g.range));
        for (l, e) in [(&mut m, &mut d), (&mut l, &mut e)] {
            let done = e.decide_all(l, false).unwrap();
            assert_eq!(ranges(l), ranges(&o), "{what}");
            assert_eq!((done.left, done.why), (0, None), "{what}");
            same(all(l), &before, what);
        }
        e.undo(&mut l, false).unwrap();
        same(all(&l), &after, what);
        e.decide_all(&mut l, true).unwrap();
        same(all(&l), &after, what);
        assert!(l.changes.as_ref().unwrap().areas.is_empty(), "{what}");
    }
}
/// With a filter on, the row that took the place of the titles is hidden again.
#[test]
fn hidden_again() {
    let (mut l, mut e) = book(false);
    e.filter_by(&mut l, 0, 5, Some(Criterion::Values(["y".to_string()].into())), None).unwrap();
    let before = all(&l);
    assert!(before.2[1]);
    e.record_changes(&mut l, true).unwrap();
    delete(&mut e, &mut l, Axis2::Rows, 0, 1);
    assert!(!all(&l).2[0]);
    e.decide_all(&mut l, false).unwrap();
    same(all(&l), &before, "");
    // Its cell has what it had only later, and there are other rows above.
    write(&mut e, &mut l, 1, 5, "y");
    e.insert(&mut l, 0, Axis2::Rows, 0, 2).unwrap();
    delete(&mut e, &mut l, Axis2::Rows, 2, 1);
    assert!(!all(&l).2[2]);
    e.decide_all(&mut l, false).unwrap();
    same(all(&l), &before, "");
}
/// What is accepted stays in the table, and rejecting the rest gives back only the rest.
#[test]
fn a_part_of_them() {
    let (mut l, mut e) = book(true);
    e.record_changes(&mut l, true).unwrap();
    let range = |l: &Workbook| l.sheets[0].tables[0].range;
    (4..8).for_each(|f| write(&mut e, &mut l, f, 0, "d"));
    let ids: Vec<u32> = l.changes.as_ref().unwrap().list.iter().map(|c| c.id).collect();
    // The one in between stays until those after it go.
    e.decide(&mut l, &ids[2..3], false).unwrap();
    assert_eq!(range(&l).f1, 7);
    e.decide(&mut l, &ids[3..], false).unwrap();
    assert_eq!(range(&l).f1, 5);
    e.decide(&mut l, &ids[1..2], true).unwrap();
    // Emptied with nothing recorded, but nobody has rejected that it is there.
    e.record_changes(&mut l, false).unwrap();
    write(&mut e, &mut l, 5, 0, "");
    e.decide(&mut l, &ids[..1], false).unwrap();
    assert_eq!(range(&l).f1, 5);

    // Two deletions, in any order.
    for first in 0..2 {
        let (mut l, mut e) = book(true);
        let before = all(&l);
        e.record_changes(&mut l, true).unwrap();
        delete(&mut e, &mut l, Axis2::Rows, 2, 1);
        delete(&mut e, &mut l, Axis2::Rows, 2, 1);
        let ids: Vec<u32> = l.changes.as_ref().unwrap().list.iter().map(|c| c.id).collect();
        e.decide(&mut l, &[ids[first]], false).unwrap();
        assert_eq!(range(&l).f1, 2);
        e.decide(&mut l, &[ids[1 - first]], false).unwrap();
        same(all(&l), &before, "");
    }
}
/// A row deleted between two that had been inserted, and were deleted together, comes back also when
/// those are rejected before.
#[test]
fn between_inserted_ones() {
    let (mut l, mut e) = book(true);
    let before = all(&l);
    e.record_changes(&mut l, true).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 2, 1).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 4, 1).unwrap();
    delete(&mut e, &mut l, Axis2::Rows, 3, 1);
    delete(&mut e, &mut l, Axis2::Rows, 2, 2);
    e.decide(&mut l, &[1], false).unwrap();
    e.decide(&mut l, &[2], false).unwrap();
    assert_eq!(l.changes.as_ref().unwrap().list.iter().map(|c| c.id).collect::<Vec<_>>(), [3]);
    e.decide_all(&mut l, false).unwrap();
    same(all(&l), &before, "");
}
/// A filter that would go whole says so.
#[test]
fn the_whole_filter() {
    let (mut l, mut e) = book(true);
    e.record_changes(&mut l, true).unwrap();
    let before = all(&l);
    assert_eq!(e.insert(&mut l, 0, Axis2::Columns, 5, -2).unwrap_err(), NOT_NOW);
    same(all(&l), &before, "");
    // So does what it asks of a column, but not the columns it does not ask about.
    e.filter_by(&mut l, 0, 5, Some(Criterion::Values(["x".to_string()].into())), None).unwrap();
    let before = all(&l);
    assert_eq!(e.insert(&mut l, 0, Axis2::Columns, 5, -1).unwrap_err(), NOT_NOW);
    same(all(&l), &before, "");
    e.insert(&mut l, 0, Axis2::Columns, 6, -1).unwrap();
}
/// Another file may say anything.
#[test]
fn what_a_file_says() {
    let (l, _) = book(true);
    let name = l.sheets[0].tables[0].name.clone();
    let read = |s: &str| Track::read_areas(s, &l, &mut 100);
    let good = format!("0|{name}|3+1||||/0||||5+2||");
    assert_eq!(read(&good).map(|v| v.len()), Some(2));
    assert_eq!(read(&format!("0|other|3+1||||/0|{name}|1+1||||/0|{name}|2+1||||")).map(|v| v.len()), Some(1));
    for bad in ["0", "0|||||", "9||||||", "0@3||||||", "0||x|||||", "0||1+|||||", "0||||||||"] {
        assert!(read(bad).is_none(), "{bad}");
    }
    let with = |s: &str| {
        let mut t = Track::new(&l);
        t.areas = Arc::new(read(s).unwrap());
        t.flaw(&l)
    };
    assert_eq!(with(&format!("0|{name}|||7+2||")), None);
    // Of a deletion that is not there, more than there can be, none and twice.
    for bad in ["0@7", "1048576", "5"] {
        let n = if bad == "5" { 0 } else { 1 };
        assert_eq!(with(&format!("0|{name}|||{bad}+{n}||")), Some("areas"), "{bad}");
    }
    assert_eq!(with(&format!("0|{name}|||5+2 6+1||")), Some("areas"));
}
/// Any of them, in any order.
#[test]
fn whatever_is_done() {
    let mut x = 0x9E37_79B9_7F4A_7C15u64 ^ of("SEED", 0);
    let mut dice = move |n: u32| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        ((x >> 20) % n as u64) as u32
    };
    let (mut told, mut waited) = (0, 0);
    for turn in 0..of("N", 300) {
        let (mut l, mut e) = book(turn % 3 != 0);
        let before = all(&l);
        e.record_changes(&mut l, true).unwrap();
        let mut log = vec![];
        for _ in 0..1 + dice(8) {
            let (k, a, b, n) = (dice(6), dice(8), dice(9), 1 + dice(2));
            let r = match k {
                0 | 1 => e.write(&mut l, 0, vec![(a, b, if dice(5) == 0 { String::new() } else { format!("v{a}{b}") })]),
                2 => e.insert(&mut l, 0, Axis2::Rows, a, -(n as i64)),
                3 => e.insert(&mut l, 0, Axis2::Columns, b, -(n as i64)),
                4 => e.insert(&mut l, 0, if dice(2) == 0 { Axis2::Rows } else { Axis2::Columns }, a, n as i64),
                _ => e.remove_rows_at(&mut l, 0, vec![a, a + 2]),
            };
            log.push((k, a, b, n, r.is_ok()));
            told += r.is_ok() as u32;
        }
        let (mut m, mut d) = open(&e.bytes(&l).unwrap());
        for (l, e) in [(&mut l, &mut e), (&mut m, &mut d)] {
            if l.changes.as_ref().unwrap().list.is_empty() {
                continue;
            }
            // One by one in any order, or all at once.
            while turn % 2 == 0 {
                let list = &l.changes.as_ref().unwrap().list;
                let Some(c) = list.get(dice(list.len().max(1) as u32) as usize) else { break };
                let id = c.id;
                // One may have to wait: rows that are the only ones that a table has.
                if e.decide(l, &[id], false).is_err() {
                    waited += 1;
                    break;
                }
            }
            if !l.changes.as_ref().unwrap().list.is_empty() {
                let done = e.decide_all(l, false).unwrap();
                // Only after some of them have been rejected in another order, and it says so.
                if done.left > 0 && turn % 2 == 0 {
                    waited += 1;
                    continue;
                }
                assert_eq!((done.left, done.why), (0, None), "{turn} {log:?}");
            }
            same(all(l), &before, &format!("{turn} {log:?}"));
        }
    }
    assert!(told > 600 && waited < told / 20, "{told} {waited}");
}

/// The last row of data of a table with totals, and what a file may say of its titles.
#[test]
fn a_table_with_totals_and_titles_that_stay() {
    let totals = |l: &mut Workbook, e: &mut Editor| {
        let x = crate::tables_edit::Settings { totals: true, ..crate::tables_edit::Settings::of(&l.sheets[0].tables[0]) };
        e.set_table(l, 0, 0, &x).unwrap();
    };
    for rows in [(4, 1), (3, 1), (3, 2), (2, 2), (0, 1)] {
        let (mut l, mut e) = book(true);
        totals(&mut l, &mut e);
        let before = all(&l);
        e.record_changes(&mut l, true).unwrap();
        let r = e.insert(&mut l, 0, Axis2::Rows, rows.0, -rows.1);
        if r.is_err() {
            continue;
        }
        let (mut m, mut d) = open(&e.bytes(&l).unwrap());
        for (l, e) in [(&mut m, &mut d), (&mut l, &mut e)] {
            let done = e.decide_all(l, false).unwrap();
            assert_eq!((done.left, done.why), (0, None), "{rows:?}");
            same(all(l), &before, &format!("{rows:?}"));
            assert!(l.sheets[0].tables[0].totals);
            e.bytes(l).unwrap();
        }
    }
    // Rows above its titles that a file says are its own.
    let (mut l, mut e) = book(true);
    e.insert(&mut l, 0, Axis2::Rows, 0, 3).unwrap();
    e.record_changes(&mut l, true).unwrap();
    write(&mut e, &mut l, 12, 0, "x");
    let was = l.sheets[0].tables[0].range;
    let name = l.sheets[0].tables[0].name.clone();
    let areas = Track::read_areas(&format!("0|{name}|0+3||||"), &l, &mut 100).unwrap();
    let t = Arc::make_mut(l.changes.as_mut().unwrap());
    t.areas = Arc::new(areas);
    assert_eq!(l.changes.as_ref().unwrap().flaw(&l), None);
    e.decide_all(&mut l, false).unwrap();
    assert_eq!(l.sheets[0].tables[0].range, was);
}
/// A row that comes just before the totals is of the table and of its filter: also in the file, where it was left out.
#[test]
fn a_row_before_the_totals_is_filtered() {
    let (mut l, mut e) = book(true);
    let x = crate::tables_edit::Settings { totals: true, ..crate::tables_edit::Settings::of(&l.sheets[0].tables[0]) };
    e.set_table(&mut l, 0, 0, &x).unwrap();
    let refs = |e: &mut Editor, l: &Workbook| {
        let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
        let n = q.names().find(|n| n.starts_with("xl/tables/")).unwrap().to_string();
        let s = String::from_utf8(q.part(&n).unwrap()).unwrap();
        s.split(" ref=\"").skip(1).map(|x| x.split('"').next().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(refs(&mut e, &l), ["A1:C5", "A1:C4"]);
    e.insert(&mut l, 0, Axis2::Rows, 4, 2).unwrap();
    assert_eq!(l.sheets[0].tables[0].filter.as_ref().unwrap().range.f1, 5);
    assert_eq!(refs(&mut e, &l), ["A1:C7", "A1:C6"]);
    e.insert(&mut l, 0, Axis2::Rows, 3, -3).unwrap();
    assert_eq!(refs(&mut e, &l), ["A1:C4", "A1:C3"]);
    // One that was saved so is read right.
    let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
    let n = q.names().find(|n| n.starts_with("xl/tables/")).unwrap().to_string();
    let s = String::from_utf8(q.part(&n).unwrap()).unwrap().replace("A1:C3", "A1:C2");
    q.set(&n, s.into_bytes());
    assert_eq!(open(&q.write().unwrap()).0.sheets[0].tables[0].filter.as_ref().unwrap().range.f1, 2);
}
/// How cells look is not a change, but what is filled or pasted takes a format with it: a value that comes back has its own.
#[test]
fn formats_of_what_was_emptied() {
    let format = |l: &Workbook, f: u32, c: u32| l.visible(&l.sheets[0], f, c);
    let (mut l, mut e) = book(true);
    e.write(&mut l, 0, vec![(8, 0, "x".into()), (8, 1, "9/12/2025".into()), (9, 1, "10/12/2025".into())]).unwrap();
    let r = Range { f0: 0, f1: 9, c0: 0, c1: 6 };
    let was = [format(&l, 8, 1), format(&l, 9, 1)];
    let before = seen_with(&l, true);
    assert!(was[0].contains('/'), "{was:?}");
    e.record_changes(&mut l, true).unwrap();
    e.delete(&mut l, 0, Range { f0: 8, ..r }).unwrap();
    let from = e.version();
    e.fill_side(&mut l, 0, Range { f0: 8, ..r }, crate::cells::Side::Right).unwrap();
    e.undo(&mut l, false).unwrap();
    assert_eq!(e.version(), from);
    e.undo(&mut l, true).unwrap();
    for saved in [true, false] {
        let (mut m, mut d) = if saved { open(&e.bytes(&l).unwrap()) } else { (l.clone(), Editor::new(e.bytes(&l).unwrap(), false).unwrap()) };
        assert_eq!(d.decide_all(&mut m, false).unwrap().left, 0);
        assert_eq!([format(&m, 8, 1), format(&m, 9, 1)], was, "{saved}");
        assert_eq!(seen_with(&m, true), before);
    }
    // A format that somebody gives afterwards stays.
    e.style(&mut l, 0, Range::single(8, 1), &|_, _| vec![crate::stylize::Restyle::Format("0".into())]).unwrap();
    e.decide_all(&mut l, false).unwrap();
    assert_eq!([format(&l, 8, 1), format(&l, 9, 1)], ["46000", &was[1]]);
}
/// A whole column copied over others, after deleting one.
#[test]
fn whole_columns_pasted() {
    let (mut l, mut e) = open(&crate::blank::template("Uno").write().unwrap());
    e.write(&mut l, 0, (0..40).map(|k| (k / 5, k % 5, format!("{k}"))).collect()).unwrap();
    let before = seen_with(&l, true);
    let column = |c: u32| Range { f0: 0, f1: crate::MAX_ROWS - 1, c0: c, c1: c };
    for (gone, to) in [(0, 1), (4, 0), (2, 6)] {
        e.record_changes(&mut l, true).unwrap();
        delete(&mut e, &mut l, Axis2::Columns, gone, 1);
        let clip = Editor::copy(&l, 0, column(0), String::new(), false);
        e.paste(&mut l, 0, column(to), &clip, false).unwrap();
        let done = e.decide_all(&mut l, false).unwrap();
        assert_eq!((done.left, done.why), (0, None), "{gone} {to}");
        assert_eq!(seen_with(&l, true), before, "{gone} {to}");
        e.record_changes(&mut l, false).unwrap();
    }
}
/// All the sheet pasted a bit further on, over a table with a row of totals.
#[test]
fn a_book_pasted_over_a_table() {
    let mut pasted = 0;
    for (f, c) in [(0, 0), (0, 2), (0, 3), (3, 1), (3, 2)] {
        for own in ["=SUBTOTAL(9,B1:B9)", "=$B$2+C3"] {
            for to in [(1, 2), (1, 0), (2, 1)] {
                let (mut l, mut e) = open(&crate::blank::template("Uno").write().unwrap());
                let v = ["Name", "Qty", "a", "1", "b", "2", "c", "3"];
                e.write(&mut l, 0, v.iter().enumerate().map(|(k, t)| (f + k as u32 / 2, c + k as u32 % 2, t.to_string())).collect()).unwrap();
                e.create_table(&mut l, 0, Range { f0: f, f1: f + 3, c0: c, c1: c + 1 }, true, None).unwrap();
                let x = crate::tables_edit::Settings { totals: true, ..crate::tables_edit::Settings::of(&l.sheets[0].tables[0]) };
                e.set_table(&mut l, 0, 0, &x).unwrap();
                let before = all(&l);
                e.record_changes(&mut l, true).unwrap();
                let clip = Editor::copy(&l, 0, Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: 7 }, String::new(), false);
                let what = format!("{f} {c} {own} {to:?}");
                // Not over the titles of the table.
                if e.write(&mut l, 0, vec![(0, 2, own.into())]).is_err() || e.paste(&mut l, 0, Range::single(to.0, to.1), &clip, false).is_err() {
                    continue;
                }
                pasted += 1;
                let done = e.decide_all(&mut l, false).unwrap();
                assert_eq!((done.left, done.why), (0, None), "{what}");
                same(all(&l), &before, &what);
            }
        }
    }
    assert!(pasted > 8, "{pasted}");
}
