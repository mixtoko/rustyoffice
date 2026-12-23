use super::*;
use crate::edit::{Axis2, Editor};
use crate::moved_at_random_tests::{book, Dice};
use ooxml::Package;
use std::fmt::Write as _;

fn open(b: &[u8]) -> (Workbook, Editor) {
    (Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
}
/// A formula with the name of its own sheet nowhere, as moving cells may leave it.
fn plain(t: &Track, home: usize, x: &str) -> String {
    let Some(mut v) = refs::parse(x, Some(home), &t.names) else { return x.into() };
    v.iter_mut().for_each(|p| if let refs::Piece::Ref(r) = p { r.named = None });
    t.written(&v, Line::at(home as u32))
}
/// What a workbook with changes says of its cells, its lines and its names.
fn seen(l: &Workbook) -> String {
    seen_with(l, true)
}
/// Formats that empty cells get when others are pasted or sorted are not recorded, nor are merged
/// cells that come with those pasted.
fn seen_with(l: &Workbook, styles: bool) -> String {
    let mut s = String::new();
    let mut defined: Vec<_> = l.names.iter().map(|n| format!("{} {:?} {}", n.name, n.sheet, n.formula)).collect();
    defined.sort();
    let _ = writeln!(s, "{defined:?}");
    let names = Track::new(l);
    for (i, h) in l.sheets.iter().enumerate() {
        let mut merged: Vec<String> = h.merged.iter().map(|m| m.a1()).collect();
        merged.sort();
        if !styles {
            merged.clear();
        }
        let _ = writeln!(s, "sheet {i} {} {merged:?}", h.name);
        for c in 0..14 {
            let _ = write!(s, "{:.0} {:?} ", h.width.size(c), h.column_style(c).unwrap_or(0));
        }
        for f in 0..40 {
            let fixed = h.fixed_heights.binary_search(&f).is_ok() || h.height.size(f) == 0.;
            let _ = write!(s, "\n{i}!{} {:?} {:?}:", f + 1, fixed.then(|| h.height.size(f)), h.row_style(f));
            for c in 0..14 {
                // What an array without a result fills has the last one there was.
                if h.arrays.covering(f, c).is_some_and(|a| h.no_value.contains(&a.anchor()) && a.anchor() != (f, c)) {
                    continue;
                }
                let t = if styles { l.visible(h, f, c) } else { format!("{:?}", crate::eval::cell_value(l, h, f, c)) };
                // Without a result, the formula itself.
                let t = if h.no_value.contains(&(f, c)) { String::from("?") } else { t };
                let (x, e) = (h.formula(f, c).map(|x| plain(&names, i, &x)), if styles { h.style(f, c) } else { 0 });
                if !t.is_empty() && t != "Empty" || x.is_some() || e != 0 {
                    let _ = write!(s, " {}={t:?} {x:?} {e} {:?}", crate::letters(c), h.arrays.at(f, c).map(|a| a.range.a1()));
                }
            }
        }
        s.push('\n');
    }
    s
}
fn same(a: &str, b: &str, what: &str) {
    for (x, y) in a.lines().zip(b.lines()) {
        assert!(x == y, "{what}\nwas {x}\nis  {y}");
    }
    assert_eq!(a.lines().count(), b.lines().count(), "{what}");
}
fn all(l: &Workbook) -> Vec<u32> {
    l.changes.iter().flat_map(|t| t.list()).map(|c| c.id).collect()
}
/// One of the things that are recorded.
fn change(d: &mut Dice, l: &mut Workbook, e: &mut Editor, order: bool) -> String {
    let i = d.roll(l.sheets.len());
    let (f, c) = (d.roll(12) as u32, d.roll(7) as u32);
    let n = [1, 1, 2, 5, -1, -1, -2, -4][d.roll(8)];
    let r = Range { f0: f, c0: c, f1: f + d.roll(3) as u32, c1: c + d.roll(2) as u32 };
    let (to, tf, tc) = (d.roll(l.sheets.len()), d.roll(14) as u32, d.roll(8) as u32);
    let k = d.roll(17);
    let mut v: Vec<u32> = (0..1 + d.roll(4)).map(|_| d.roll(12) as u32).collect();
    v.sort_unstable();
    let text = d.one(&["5", "", "hola", "=A1*2", "=SUMA(Uno!A1:B4)", "=B3+Dos!C2", "3,50 €"]).to_string();
    let done = match k {
        0..=2 => e.insert(l, i, Axis2::Rows, f, n),
        3 | 4 => e.insert(l, i, Axis2::Columns, c, n.clamp(-2, 2)),
        5 => {
            v.dedup();
            e.remove_rows_at(l, i, v)
        }
        6 => e.whole(l, (i, r), |e, l| e.insert_rows_at(l, i, v)),
        7 if l.sheets.len() < 5 => e.add_sheet(l, i).map(|_| ()),
        8 if l.sheets.len() > 2 && d.roll(2) == 0 => e.remove_sheet(l, i),
        // This is not.
        9 if order => e.move_sheet(l, i, to),
        10 | 11 => {
            let clip = Editor::copy(l, i, r, String::new(), true);
            e.paste(l, if d.roll(3) == 0 { to } else { i }, Range::single(tf, tc), &clip, false).map(|_| ())
        }
        12 => {
            let clip = Editor::copy(l, i, r, String::new(), false);
            e.paste(l, to, Range::single(tf, tc), &clip, false).map(|_| ())
        }
        13 => e.delete(l, i, r),
        14 => e.sort(l, i, Range { f0: 1, c0: 0, f1: 8, c1: 6 }, c, n > 0),
        _ => e.write(l, i, vec![(f, c, text.clone())]),
    };
    format!("{k} in {i}: {f} {c} {n} {r:?} to {to} {tf} {tc} {text} {done:?}")
}
fn begin(seed: u64) -> (Dice, Vec<u8>) {
    let mut d = Dice(seed.wrapping_mul(6_151) + 5);
    let (mut l, mut e) = open(&book(&mut d, 1));
    // What an intersection gives depends on the row of its formula, and it is not computed again when
    // the rows of another sheet move.
    for i in 0..l.sheets.len() {
        let h = l.sheets[i].clone();
        let v: Vec<_> = h.formulas.iter().filter(|x| h.formula(x.0, x.1 as u32).is_some_and(|t| t.contains("B5 ") || t.starts_with("Total"))).map(|x| (x.0, x.1 as u32, "=SUMA(Total)".to_string())).collect();
        if !v.is_empty() {
            e.write(&mut l, i, v).unwrap();
        }
    }
    // What depends on those without a result has one or not as they are computed.
    loop {
        e.recalculate_all(&mut l).unwrap();
        let Some((i, v)) = l.sheets.iter().enumerate().find(|x| !x.1.no_value.is_empty()).map(|(i, h)| (i, h.no_value.iter().map(|p| (p.0, p.1, "=1+1".to_string())).collect::<Vec<_>>())) else { break };
        if e.write(&mut l, i, v.clone()).is_err() {
            for (f, c, _) in v {
                if let Some(r) = Editor::fixed_array(&l, i, f, c) {
                    e.delete(&mut l, i, r).unwrap();
                }
            }
        }
    }
    let b = e.bytes(&l).unwrap();
    (d, b)
}
fn of(n: &str, usual: u64) -> u64 {
    std::env::var(n).map_or(usual, |n| n.parse().unwrap())
}
/// Rejecting everything leaves the workbook as it was, and accepting everything, as it would be
/// without recording. `FROM` and `UNTIL` give other workbooks.
#[test]
fn all_rejected_or_all_accepted() {
    for seed in of("FROM", 0)..of("UNTIL", 200) {
        let (mut d, b) = begin(seed);
        let (mut l, mut e) = open(&b);
        let (mut plain, mut pe) = open(&b);
        let first = seen(&l);
        let bare = seen_with(&l, false);
        let mut styles = true;
        e.sign_as("Ana");
        e.record_changes(&mut l, true).unwrap();
        let mut said = format!("seed {seed}:\n");
        for _ in 0..1 + d.roll(7) {
            let state = d.0;
            let was = l.changes.as_ref().map_or(0, |t| t.next);
            let what = change(&mut d, &mut l, &mut e, false);
            let _ = writeln!(said, "{what} -> {:?}", l.changes.as_ref().unwrap().list.iter().filter(|c| c.id >= was).map(|c| &c.what).collect::<Vec<_>>());
            styles &= !what.starts_with("12") && !what.starts_with("14");
            let mut again = Dice(state);
            // What would cut an array is only refused while recording.
            if !what.contains("matricial") {
                change(&mut again, &mut plain, &mut pe, false);
            }
            same(&seen(&plain), &seen(&l), &format!("{said}\nrecorded"));
        }
        let last = seen(&l);
        let ids = all(&l);
        if ids.is_empty() {
            same(&bare, &seen_with(&l, false), &said);
            continue;
        }
        let r = e.decide(&mut l, &ids, false).unwrap_or_else(|x| panic!("{said}\n{x}"));
        assert_eq!((r.done, r.left), (ids.len(), 0), "{said}\n{r:?}");
        if styles {
            same(&first, &seen(&l), &format!("{said}\nrejected"));
        }
        same(&bare, &seen_with(&l, false), &format!("{said}\nrejected"));
        let t = l.changes.clone().unwrap();
        assert_eq!((t.items(), t.texts), (0, 0), "{said}{t:?}");
        e.undo(&mut l, false);
        same(&last, &seen(&l), &format!("{said}\nundone"));
        assert_eq!(all(&l), ids);
        assert_eq!(e.decide(&mut l, &ids, true).unwrap().done, ids.len());
        same(&last, &seen(&l), &format!("{said}\naccepted"));
        assert_eq!(l.changes.as_ref().unwrap().items(), 0, "{said}{:?}", l.changes);
        while e.undo(&mut l, false).is_some() {}
        same(&first, &seen(&l), &format!("{said}\nall undone"));
        assert!(all(&l).is_empty());
        while e.undo(&mut l, true).is_some() {}
        same(&last, &seen(&l), &format!("{said}\nall redone"));
        e.bytes(&l).unwrap();
    }
}
/// One by one, in any order, some rejected and some accepted, with others made in between with and
/// without recording. Those rejected with nothing else leave the workbook as it was.
#[test]
fn decided_in_any_order() {
    let (mut whole, mut refused) = (0, 0);
    for seed in of("FROM", 0)..of("UNTIL", 200) {
        let (mut d, b) = begin(seed);
        let (mut l, mut e) = open(&b);
        let bare = seen_with(&l, false);
        // Only rejecting, nothing is changed without recording.
        let only = seed % 2 == 0;
        e.record_changes(&mut l, true).unwrap();
        let mut said = format!("seed {seed}:\n");
        for _ in 0..1 + d.roll(7) {
            if !only && d.roll(4) == 0 {
                let on = !l.is_recording();
                e.record_changes(&mut l, on).unwrap();
                let _ = writeln!(said, "recording: {on}");
            }
            let what = change(&mut d, &mut l, &mut e, !only);
            let _ = writeln!(said, "{what}");
            if !only && d.roll(3) == 0 && !all(&l).is_empty() {
                decide_one(&mut d, &mut l, &mut e, 2, &mut said);
            }
        }
        for _ in 0..30 {
            if all(&l).is_empty() {
                break;
            }
            decide_one(&mut d, &mut l, &mut e, if only { 1 } else { 2 }, &mut said);
        }
        // Some are refused one by one, like those of a part of an array.
        let ids = all(&l);
        let r = if ids.is_empty() { Ok(Decided::default()) } else { e.decide(&mut l, &ids, false) };
        let _ = writeln!(said, "the {} left: {r:?}", ids.len());
        let left = r.map_or(1, |r| r.left);
        refused += (left > 0) as usize;
        if only && left == 0 {
            whole += 1;
            same(&bare, &seen_with(&l, false), &said);
            assert_eq!(l.changes.as_ref().unwrap().items(), 0, "{said}{:?}", l.changes);
        }
        let last = seen(&l);
        while e.undo(&mut l, false).is_some() {}
        same(&bare, &seen_with(&l, false), &format!("{said}\nall undone"));
        while e.undo(&mut l, true).is_some() {}
        same(&last, &seen(&l), &format!("{said}\nall redone"));
        let b = e.bytes(&l).unwrap();
        // What depends on those without a result has one or not as they are computed.
        let read = open(&b).0;
        if [&read, &l].iter().all(|l| l.sheets.iter().all(|h| h.no_value.is_empty())) {
            same(&seen_with(&read, false), &seen_with(&l, false), &format!("{said}\nopened"));
        }
    }
    println!("{whole} rejected whole, {refused} with something refused");
}
fn decide_one(d: &mut Dice, l: &mut Workbook, e: &mut Editor, ways: usize, said: &mut String) {
    let ids = all(l);
    let id = ids[d.roll(ids.len())];
    let accept = d.roll(ways) == 1;
    let before = seen(l);
    let what = l.changes.as_ref().unwrap().get(id).unwrap().what.clone();
    let r = e.decide(l, &[id], accept);
    let _ = writeln!(said, "accept {accept} {id} {what:?}: {r:?}");
    if accept || r.is_err() {
        same(&before, &seen(l), &format!("{said}\nnothing changes"));
    }
}
/// A cell changed many times is decided at once, from any of its changes.
#[test]
fn a_cell_with_many_changes() {
    let (_, b) = begin(1);
    let (mut l, mut e) = open(&b);
    let first = seen_with(&l, false);
    e.record_changes(&mut l, true).unwrap();
    let time = testdir::CpuTimer::start();
    let t = Arc::make_mut(l.changes.as_mut().unwrap());
    let was = Was::of(&Workbook::default(), &Sheet::default(), 0, 0).unwrap();
    let was = Was { value: Value::Num(3.), ..was };
    t.author_id("Ana").unwrap();
    for id in 1..=200_000u32 {
        let was = if id == 1 { Was::empty() } else { was.clone() };
        t.list.push(Arc::new(Change { id, author: 0, date: "2026-12-23T10:00:00".into(), note: None, state: State::Pending, rejects: 0, what: What::Cell { at: Spot::new(0, 30, 9), was, dress: None } }));
    }
    t.next = 200_001;
    assert_eq!(e.decide(&mut l, &[100_000], true).unwrap().done, 100_000);
    let some: Vec<u32> = (100_001..200_000).collect();
    assert_eq!(e.decide(&mut l, &some, false).unwrap().done, 100_000);
    e.undo(&mut l, false);
    e.undo(&mut l, false);
    assert_eq!(e.decide(&mut l, &[2, 1], false).unwrap().done, 200_000);
    assert_eq!(seen_with(&l, false), first);
    assert!(time.elapsed().as_secs() < 5, "{:?}", time.elapsed());
}
/// What is saved is read as it was: the same changes, and rejected they leave the same.
#[test]
fn saved_and_opened() {
    for seed in of("FROM", 0)..of("UNTIL", 200) {
        let (mut d, b) = begin(seed);
        let (mut l, mut e) = open(&b);
        let first = seen(&l);
        let bare = seen_with(&l, false);
        let mut styles = true;
        e.sign_as("Ana & <Luis>\u{1}");
        e.record_changes(&mut l, true).unwrap();
        let mut said = format!("seed {seed}:\n");
        for _ in 0..1 + d.roll(7) {
            let what = change(&mut d, &mut l, &mut e, false);
            let _ = writeln!(said, "{what}");
            styles &= !what.starts_with("12") && !what.starts_with("14");
            if d.roll(3) == 0 {
                let b = e.bytes(&l).unwrap();
                let (l2, e2) = open(&b);
                alike(l.changes.as_ref().unwrap(), l2.changes.as_ref().unwrap_or_else(|| panic!("{said}{:?}", l2.warnings)), &said);
                (l, e) = (l2, e2);
            }
        }
        let ids = all(&l);
        if !ids.is_empty() {
            let r = e.decide(&mut l, &ids, false).unwrap_or_else(|x| panic!("{said}\n{x}"));
            assert_eq!((r.done, r.left), (ids.len(), 0), "{said}\n{r:?}");
        }
        if styles {
            same(&first, &seen(&l), &format!("{said}\nrejected"));
        }
        same(&bare, &seen_with(&l, false), &format!("{said}\nrejected"));
        // Without changes, the file has nothing of them.
        e.record_changes(&mut l, false).unwrap();
        let b = e.bytes(&l).unwrap();
        assert!(Package::from_bytes(b).unwrap().names().all(|n| !n.to_lowercase().contains("custom")));
    }
}
fn alike(a: &Track, b: &Track, said: &str) {
    let of = |t: &Track| {
        let mut t = t.clone();
        t.list.iter_mut().for_each(|c| if let What::Cell { was, .. } = &mut Arc::make_mut(c).what { was.shared = None });
        Arc::make_mut(&mut t.ghosts).iter_mut().for_each(|g| g.was.shared = None);
        format!("{:?}", (t.recording, t.next, t.names, t.authors, t.key, t.list, t.ghosts, t.looks, t.merged, t.kept)).replace("Change {", "\nChange {").replace("Ghost {", "\nGhost {").replace("Kept {", "\nKept {").replace("Look {", "\nLook {")
    };
    same(&of(a), &of(b), said);
}
fn item(b: &[u8]) -> (Package, String) {
    let mut q = Package::from_bytes(b.to_vec()).unwrap();
    let n = q.names().find(|n| n.to_lowercase().starts_with("customxml/item") && !n.to_lowercase().contains("props")).unwrap().to_string();
    let s = String::from_utf8(q.part(&n).unwrap()).unwrap();
    (q, s)
}
/// If another program has changed the workbook, the places are of something else: they are not used,
/// it is said, and the next time it is saved they are not there.
#[test]
fn those_of_another_workbook_are_left_out() {
    let (_, b) = begin(3);
    let (mut l, mut e) = open(&b);
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(20, 1, "secreto".into())]).unwrap();
    e.write(&mut l, 0, vec![(20, 1, "5".into())]).unwrap();
    let b = e.bytes(&l).unwrap();
    assert_eq!(open(&b).0.changes.unwrap().list.len(), 2);
    let mut q = Package::from_bytes(b).unwrap();
    let part = crate::reader::parts(&mut q, "xl/workbook.xml").unwrap()[1].clone();
    let s = String::from_utf8(q.part(&part).unwrap()).unwrap();
    q.set(&part, s.replacen("</worksheet>", " </worksheet>", 1).into_bytes());
    let (mut l, mut e) = open(&q.write().unwrap());
    assert!(l.changes.is_none());
    assert!(l.warnings.iter().any(|a| a == part::FOREIGN), "{:?}", l.warnings);
    e.write(&mut l, 0, vec![(20, 1, "6".into())]).unwrap();
    let b = e.bytes(&l).unwrap();
    let mut q = Package::from_bytes(b).unwrap();
    for n in q.names().map(String::from).collect::<Vec<_>>() {
        assert!(!n.to_lowercase().contains("customxml") && !String::from_utf8_lossy(&q.part(&n).unwrap()).contains("secreto"), "{n}");
    }
}
/// With anything changed in the part, either it is not read or whatever is decided does not break anything.
#[test]
fn broken_parts() {
    let (mut read, mut left) = (0, 0);
    for seed in of("FROM", 0)..of("UNTIL", 150) {
        let (mut d, b) = begin(seed);
        let (mut l, mut e) = open(&b);
        e.record_changes(&mut l, true).unwrap();
        for _ in 0..1 + d.roll(7) {
            change(&mut d, &mut l, &mut e, false);
        }
        let b = e.bytes(&l).unwrap();
        let s = item(&b).1;
        for _ in 0..12 {
            // A number for another one, or a piece that is not there.
            let mut x = s.clone().into_bytes();
            for _ in 0..1 + d.roll(3) {
                let digits: Vec<usize> = (200..x.len()).filter(|k| x[*k].is_ascii_digit() || matches!(x[*k], b'@' | b'.' | b'^' | b'+')).collect();
                if digits.is_empty() {
                    break;
                }
                let k = digits[d.roll(digits.len())];
                match d.roll(4) {
                    0 => x[k] = b"0123456789@.^+"[d.roll(14)],
                    1 => x.insert(k, b"0123456789@.^+"[d.roll(14)]),
                    2 => drop(x.splice(k..k, format!("@{}", 1 + d.roll(40)).bytes())),
                    _ => drop(x.remove(k)),
                }
            }
            let Some(t) = Track::read(&x, &l) else { left += 1; continue };
            read += 1;
            println!("seed {seed}\n{}", String::from_utf8_lossy(&x));
            let mut w = l.clone();
            let mut e = Editor::new(b.clone(), false).unwrap();
            w.changes = Some(Arc::new(t));
            for _ in 0..3 {
                change(&mut d, &mut w, &mut e, false);
                let ids: Vec<u32> = all(&w).into_iter().filter(|_| d.roll(2) == 0).collect();
                let _ = e.decide(&mut w, &ids, d.roll(3) == 0);
            }
            let ids = all(&w);
            let _ = e.decide(&mut w, &ids, false);
            let _ = e.bytes(&w).unwrap();
            while e.undo(&mut w, false).is_some() {}
        }
    }
    println!("{read} read, {left} not");
    assert!(read > left / 10);
}
