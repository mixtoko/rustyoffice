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
/// Formats that empty cells get when others are pasted or sorted are not recorded.
fn seen_with(l: &Workbook, styles: bool) -> String {
    let mut s = String::new();
    let mut defined: Vec<_> = l.names.iter().map(|n| format!("{} {:?} {}", n.name, n.sheet, n.formula)).collect();
    defined.sort();
    let _ = writeln!(s, "{defined:?}");
    let names = Track::new(l);
    for (i, h) in l.sheets.iter().enumerate() {
        let mut merged: Vec<String> = h.merged.iter().map(|m| m.a1()).collect();
        merged.sort();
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
        let mut said = format!("seed {seed}\n");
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
        let mut said = format!("seed {seed}\n");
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
        same(&seen_with(&open(&b).0, false), &seen_with(&l, false), &format!("{said}\nopened"));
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
