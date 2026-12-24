//! What recording costs, in processor time of the thread that does it.
use super::*;
use crate::edit::{Axis2, Editor};
use ooxml::Package;

const ROWS: u32 = 10_000;
/// A sheet of 100,000 cells, one of each ten with a formula, and another one to paste on.
fn big() -> (Workbook, Editor) {
    let mut q = crate::blank::template("Uno");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.add_sheet(&mut l, 0).unwrap();
    e.write(&mut l, 0, (0..ROWS).flat_map(|f| (0..10).map(move |c| (f, c, if c == 9 { format!("=A{0}+B{0}", f + 1) } else { format!("{}", f * 10 + c) }))).collect()).unwrap();
    let b = e.bytes(&l).unwrap();
    let q = Package::from_bytes(b.clone()).unwrap();
    (Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap(), Editor::from_package(q).unwrap())
}
fn timed<T>(f: impl FnOnce() -> T) -> (f64, T) {
    let t = testdir::CpuTimer::start();
    let r = f();
    (t.elapsed().as_secs_f64() * 1000., r)
}
/// Prints what each thing takes, off and on.
#[test]
#[ignore]
fn what_it_costs() {
    for on in [false, true] {
        let (mut l, mut e) = big();
        e.sign_as("Eva");
        e.record_changes(&mut l, on).unwrap();
        println!("== recording: {on}");
        let (t, _) = timed(|| (0..2000).for_each(|k| { e.write(&mut l, 0, vec![(k * 3, k % 9, "7.5".into())]).unwrap(); }));
        println!("typing      {:9.4} ms each", t / 2000.);
        let clip = Editor::copy(&l, 0, Range { f0: 0, c0: 0, f1: ROWS - 1, c1: 9 }, String::new(), false);
        println!("paste, new  {:9.1} ms", timed(|| e.paste(&mut l, 1, Range::single(0, 0), &clip, false).unwrap()).0);
        println!("paste, over {:9.1} ms", timed(|| e.paste(&mut l, 1, Range::single(0, 0), &clip, false).unwrap()).0);
        println!("undo        {:9.1} ms", timed(|| e.undo(&mut l, false).unwrap()).0);
        println!("redo        {:9.1} ms", timed(|| e.undo(&mut l, true).unwrap()).0);
        println!("clear       {:9.1} ms", timed(|| e.delete(&mut l, 1, Range { f0: 0, c0: 0, f1: ROWS - 1, c1: 9 }).unwrap()).0);
        println!("insert row  {:9.2} ms", timed(|| e.insert(&mut l, 0, Axis2::Rows, 5, 1).unwrap()).0);
        println!("delete 1000 {:9.1} ms", timed(|| e.insert(&mut l, 0, Axis2::Rows, 100, -1000).unwrap()).0);
        println!("typing, then{:9.4} ms each", timed(|| (0..200).for_each(|k| { e.write(&mut l, 0, vec![(k * 3, k % 9, "8".into())]).unwrap(); })).0 / 200.);
        let (t, b) = timed(|| e.bytes(&l).unwrap());
        println!("save        {t:9.1} ms, {} KB", b.len() / 1024);
        println!("open        {:9.1} ms", timed(|| Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap()).0);
        if let Some(ids) = l.changes.as_ref().map(|t| t.list.iter().map(|c| c.id).collect::<Vec<_>>()) {
            println!("{} changes", ids.len());
            println!("accept all  {:9.1} ms", timed(|| e.decide(&mut l, &ids, true).unwrap()).0);
            println!("undo that   {:9.1} ms", timed(|| e.undo(&mut l, false).unwrap()).0);
            println!("accept one  {:9.2} ms", timed(|| e.decide(&mut l, &ids[..1], true).unwrap()).0);
            println!("reject one  {:9.2} ms", timed(|| e.decide(&mut l, &ids[1..2], false).unwrap()).0);
            println!("reject all  {:9.1} ms", timed(|| e.decide(&mut l, &ids[2..], false).unwrap()).0);
        }
    }
}
/// Typing does not cost more than double while it is recorded, nor more with each change there is.
#[test]
fn typing_while_recording() {
    let (mut l, mut e) = big();
    e.sign_as("Eva");
    let mut said = 100_000;
    let mut each = |l: &mut Workbook| {
        let mut round = || timed(|| (0..300u32).for_each(|k| { said += 1; e.write(l, 0, vec![(k * 7, k % 9, said.to_string())]).unwrap(); })).0;
        (0..5).map(|_| round()).fold(f64::MAX, f64::min)
    };
    let off = each(&mut l);
    l.changes = Some(Arc::new(Track { recording: true, ..Track::new(&l) }));
    each(&mut l);
    let on = each(&mut l);
    assert!(l.changes.as_ref().unwrap().list.len() > 1500);
    println!("{off:.2} ms, {on:.2} ms");
    // Double, and something more for a machine with other things to do.
    assert!(on < off * 2. + 5., "{off:.2} ms, {on:.2} ms");
}
/// Thousands of rows that a filter showed, and hundreds of sheets.
#[test]
#[ignore]
fn many_deletions() {
    for (n, cols) in [(5_000u32, 1u32), (20_000, 1), (20_000, 10)] {
        let mut q = crate::blank::template("Uno");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.sign_as("Eva");
        e.write(&mut l, 0, (0..2 * n).flat_map(|f| (0..cols).map(move |c| (f, c, format!("{f}")))).collect()).unwrap();
        e.record_changes(&mut l, true).unwrap();
        let (t, r) = timed(|| e.remove_rows_at(&mut l, 0, (0..n).map(|f| 2 * f).collect()));
        println!("{n} x {cols}: delete {t:.0} ms {r:?}");
        if r.is_ok() {
            println!("   reject {:.0} ms, {:?}", { let (t, r) = timed(|| e.decide_all(&mut l, false)); println!("   {r:?}"); t }, l.changes.as_ref().map(|t| t.list.len()));
        }
        let (t, r) = timed(|| e.insert_rows_at(&mut l, 0, (0..n).map(|f| 2 * f).collect()));
        println!("{n}: insert {t:.0} ms {r:?}");
        println!("   reject {:.0} ms", timed(|| println!("   {:?}", e.decide_all(&mut l, false))).0);
    }
    for n in [50, 200, 400] {
        let mut q = crate::blank::template("Uno");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        for k in 0..n {
            e.add_sheet(&mut l, k).unwrap();
        }
        e.sign_as("Eva");
        e.record_changes(&mut l, true).unwrap();
        println!("{n} sheets: delete {:.0} ms", timed(|| (0..n).for_each(|_| e.remove_sheet(&mut l, 0).unwrap())).0);
        println!("   reject {:.0} ms", timed(|| println!("   {:?}", e.decide_all(&mut l, false))).0);
    }
}
/// Moves to be rejected: some rows of a sheet of 100,000 cells, and thousands of separate columns.
#[test]
#[ignore]
fn many_moves() {
    crate::in_place::UNCHECKED.set(true);
    for used in [false, true] {
        for n in std::env::var("MOVES").map_or(vec![100u32, 300, 1000], |n| vec![n.parse().unwrap()]) {
            let (mut l, mut e) = big();
            // A name that reads one cell of each.
            if used {
                let all: Vec<String> = (0..n).map(|k| format!("Uno!$A${}", k * 9 + 1)).collect();
                for (k, v) in all.chunks(100).enumerate() {
                    e.define_name(&mut l, None, &format!("Todo{k}_"), None, &format!("={}", v.join("+"))).unwrap();
                }
            }
            e.sign_as("Eva");
            e.record_changes(&mut l, true).unwrap();
            let (t, ()) = timed(|| (0..n).for_each(|k| {
                let (from, to) = (Range { f0: k * 9, c0: 0, f1: k * 9 + 1, c1: 2 }, Range::single(k * 9, 12));
                let clip = Editor::copy(&l, 0, from, String::new(), true);
                e.paste(&mut l, 0, to, &clip, false).unwrap();
            }));
            println!("rejecting");
            let (r, d) = timed(|| e.decide_all(&mut l, false));
            println!("{n} moves (used: {used}): {t:.0} ms; reject {r:.0} ms, {d:?}");
        }
    }
    for n in [2_000u32, 8_000] {
        let mut q = crate::blank::template("Uno");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.sign_as("Eva");
        e.write(&mut l, 0, (0..25_000u32).map(|k| (k / 100, k % 100, k.to_string())).collect()).unwrap();
        let mut t = Track { recording: true, ..Track::new(&l) };
        let spans = (0..n).map(|k| Span { line: Line::at(2 * k + 1), n: 1 }).collect();
        t.author_id("Eva").unwrap();
        t.list.push(Arc::new(Change { id: 1, author: 0, date: "2026-12-01T10:00:00".into(), note: None, state: State::Pending, rejects: 0, what: What::Insert { axis: Axis::Columns, sheet: Line::at(0), spans } }));
        t.next = 2;
        l.changes = Some(Arc::new(t));
        println!("{n} columns: reject {:.0} ms, {:?}", { let (t, r) = timed(|| e.decide_all(&mut l, false)); println!("{r:?}"); t }, l.changes.as_ref().map(|t| t.list.len()));
    }
}
