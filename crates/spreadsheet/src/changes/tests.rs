use super::*;
use crate::edit::{Axis2, Editor};
use crate::moved_at_random_tests::{book, Dice};
use ooxml::Package;
use std::collections::HashSet;
use std::fmt::Write as _;

pub(super) fn open(b: &[u8]) -> (Workbook, Editor) {
    (Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
}
/// A formula with the name of its own sheet nowhere, as moving cells may leave it.
fn plain(t: &Track, home: usize, x: &str) -> String {
    let Some(mut v) = refs::parse(x, Some(home), &t.names) else { return x.into() };
    v.iter_mut().for_each(|p| if let refs::Piece::Ref(r) = p { r.named = None });
    t.written(&t.tops(), &v, Line::at(home as u32))
}
/// What a workbook with changes says of its cells, its lines and its names.
pub(super) fn seen(l: &Workbook) -> String {
    seen_with(l, true)
}
/// Formats that empty cells get when others are pasted or sorted are not recorded, nor are merged
/// cells that come with those pasted.
pub(super) fn seen_with(l: &Workbook, styles: bool) -> String {
    let mut s = String::new();
    // The filter of a sheet is not back with it.
    let mut defined: Vec<_> = l.names.iter().filter(|n| styles || !n.name.ends_with("_FilterDatabase")).map(|n| format!("{} {:?} {}", n.name, n.sheet, n.formula)).collect();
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
            let _ = write!(s, "{:.0} {:?} ", h.width.size(c), h.column_style(c).filter(|_| styles).unwrap_or(0));
        }
        for f in 0..40 {
            // One that fitted the text is one given to it in OpenDocument.
            let fixed = styles && h.fixed_heights.binary_search(&f).is_ok() || h.height.size(f) == 0.;
            let _ = write!(s, "\n{i}!{} {:?} {:?}:", f + 1, fixed.then(|| h.height.size(f).round()), h.row_style(f).filter(|_| styles));
            for c in 0..14 {
                // What an array without a result fills has the last one there was.
                if h.arrays.covering(f, c).is_some_and(|a| (!styles || h.no_value.contains(&a.anchor())) && a.anchor() != (f, c)) {
                    continue;
                }
                let t = if styles { l.visible(h, f, c) } else { format!("{:?}", crate::eval::cell_value(l, h, f, c)) };
                // Without a result, the formula itself.
                let t = if h.no_value.contains(&(f, c)) { String::from("?") } else { t };
                let (x, e) = (h.formula(f, c).map(|x| plain(&names, i, &x)), if styles { h.style(f, c) } else { 0 });
                // The letters of a text of several formats.
                let runs = h.cell(f, c).and_then(|x| l.rich_runs(x)).map(|v| v.iter().map(|r| (r.begin, r.font.bold)).collect::<Vec<_>>());
                // Nor are pieces with nothing in them; one alone with the letters of its cell is like a text without them.
                let runs = runs.map(|mut v| {
                    let len = h.cell(f, c).map_or(0, |x| l.raw(h, x).len());
                    v.retain(|r| r.0 < len);
                    v.reverse();
                    v.dedup_by_key(|r| r.0);
                    v.reverse();
                    v
                });
                if let Some(v) = runs.filter(|v| !matches!(v[..], [] | [(0, false)])) {
                    let _ = write!(s, " {v:?}");
                }
                if !t.is_empty() && t != "Empty" || x.is_some() || e != 0 {
                    let _ = write!(s, " {}={t:?} {x:?} {e} {:?}", crate::letters(c), h.arrays.at(f, c).map(|a| a.range.a1()));
                }
            }
        }
        s.push('\n');
    }
    s
}
pub(super) fn same(a: &str, b: &str, what: &str) {
    for (x, y) in a.lines().zip(b.lines()) {
        assert!(x == y, "{what}\nwas {x}\nis  {y}");
    }
    assert_eq!(a.lines().count(), b.lines().count(), "{what}");
}
pub(super) fn all(l: &Workbook) -> Vec<u32> {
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
    // What is recorded can always be read again.
    assert_eq!(l.changes.as_ref().and_then(|t| t.flaw(l)), None, "{k} in {i}: {f} {c} {n} {r:?} to {to} {tf} {tc}: {:?}", l.changes);
    format!("{k} in {i}: {f} {c} {n} {r:?} to {to} {tf} {tc} {text} {done:?}")
}
/// What few files have: any error, also those that nobody computes here, texts with pieces that say
/// nothing, dates, and names of sheets that need care.
pub(super) const ODD_ERRORS: [&str; 20] = ["#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#SPILL!", "#CALC!", "#GETTING_DATA", "#BUSY!", "#CONNECT!", "#BLOCKED!", "#UNKNOWN!", "#FIELD!", "#EXTERNAL!", "#PYTHON!", "#TIMEOUT!", "#NEW_ONE!", "not an error"];
pub(super) const ODD_TEXTS: [&str; 10] = [
    "<r><t></t></r><r><rPr><b/></rPr><t>x</t></r>",
    "<r><rPr><b/></rPr><t></t></r>",
    "<r><t/></r><r><rPr><i/></rPr><t/></r>",
    "<r><rPr><b/></rPr><t>_x000D_</t></r>",
    "<r><rPr><b/></rPr><t>_x000D_</t></r><r><t>a</t></r>",
    "<t>_x000D_</t>",
    "<t>_x005F_x000D_ a_x0001_b</t>",
    "<t xml:space=\"preserve\">  a &lt;b&gt; &amp;amp; ]]&gt;\n\tc  </t>",
    "<t></t>",
    "<t>&#x1F600; &#xE000;</t>",
];
fn odd(d: &mut Dice, b: Vec<u8>) -> Vec<u8> {
    let mut q = Package::from_bytes(b).unwrap();
    let texts = String::from_utf8(q.part("xl/sharedStrings.xml").unwrap()).unwrap();
    // The standard has no place for that character.
    let first = texts.matches("<si>").count();
    q.set("xl/sharedStrings.xml", texts.replace("</sst>", &(ODD_TEXTS.map(|t| format!("<si>{}</si>", t.replace("_x0001_", ""))).concat() + "</sst>")).into_bytes());
    for p in crate::reader::parts(&mut q, "xl/workbook.xml").unwrap() {
        let s = String::from_utf8(q.part(&p).unwrap()).unwrap();
        let mut o = String::new();
        for (k, x) in s.split("<c ").enumerate() {
            let whole = x.split_once("><v>").filter(|(a, _)| k > 0 && !a.contains(" t=") && !a.contains('<')).and_then(|(a, z)| Some((a, z.split_once("</v>")?.1)));
            let one = match d.roll(5) {
                // Those two are only results: without their formula, or in an array, they are another one once written.
                0 | 1 => format!(" t=\"e\"><v>{}", d.one(&ODD_ERRORS.map(|x| if matches!(x, "#SPILL!" | "#CALC!") { "#NUM!" } else { x }))),
                2 | 3 => format!(" t=\"s\"><v>{}", first + d.roll(ODD_TEXTS.len())),
                _ => format!(" t=\"b\"><v>{}", d.roll(2)),
            };
            o += if k > 0 { "<c " } else { "" };
            match whole {
                // What fills an array stays.
                Some((a, z)) if !z.starts_with("</c></row>") && d.roll(2) == 0 && !o.ends_with("</f><v>2</v></c><c ") => o += &format!("{a}{one}</v>{z}"),
                _ => o += x,
            }
        }
        q.set(&p, o.into_bytes());
    }
    let (mut l, mut e) = open(&q.write().unwrap());
    let name = d.one(&["Tres hojas", "O'Brien & Co", "R1C1", "  dos  ", "a\u{a0}b", "2026 «x» \"y\" <z>", "日本", "_x000D_"]);
    if name != "Tres hojas" {
        e.rename(&mut l, 2, name).unwrap();
    }
    e.bytes(&l).unwrap()
}
fn begin(seed: u64) -> (Dice, Vec<u8>) {
    let mut d = Dice(seed.wrapping_mul(6_151) + 5);
    let mut b = book(&mut d, 1);
    if seed % 2 == 1 {
        b = odd(&mut d, b);
    }
    let (mut l, mut e) = open(&b);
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
pub(super) fn of(n: &str, usual: u64) -> u64 {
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
            // What would cut an array, or could not come back, is only refused while recording.
            if !what.contains("matricial") && !what.contains(NOT_NOW) {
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
    assert_eq!(l.changes.as_ref().and_then(|t| t.flaw(l)), None, "{said}{:?}", l.changes);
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
pub(super) fn item(b: &[u8]) -> (Package, String) {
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
    // Also from a list of types that a damaged file has a thousand times inside of itself.
    let types = String::from_utf8(q.part("[Content_Types].xml").unwrap()).unwrap();
    let k = types.find("<Types").unwrap();
    let open_tag = &types[k..k + types[k..].find('>').unwrap() + 1];
    let nested = format!("{}{}{}{}", &types[..k], open_tag.repeat(1000), &types[k..], "</Types>".repeat(1000));
    for t in [types.clone(), nested] {
        q.set("[Content_Types].xml", t.into_bytes());
        let (mut l, mut e) = open(&q.write().unwrap());
        assert!(l.changes.is_none());
        assert!(l.warnings.iter().any(|a| a == part::FOREIGN), "{:?}", l.warnings);
        e.write(&mut l, 0, vec![(20, 1, "6".into())]).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        for n in q.names().map(String::from).collect::<Vec<_>>() {
            let said = String::from_utf8_lossy(&q.part(&n).unwrap()).into_owned();
            assert!(!n.to_lowercase().contains("customxml") && !said.contains("secreto") && !said.contains("customXml"), "{n}");
        }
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
            let Some(t) = Track::read(&x, &mut l) else { left += 1; continue };
            read += 1;
            println!("seed {seed}\n{}", String::from_utf8_lossy(&x));
            let mut w = l.clone();
            let mut e = Editor::new(b.clone(), false).unwrap();
            w.changes = Some(Arc::new(t));
            crate::in_place::UNCHECKED.set(true);
            for _ in 0..3 {
                change(&mut d, &mut w, &mut e, false);
                let ids: Vec<u32> = all(&w).into_iter().filter(|_| d.roll(2) == 0).collect();
                let _ = e.decide(&mut w, &ids, d.roll(3) == 0);
            }
            let ids = all(&w);
            let _ = e.decide(&mut w, &ids, false);
            let _ = e.bytes(&w).unwrap();
            while e.undo(&mut w, false).is_some() {}
            crate::in_place::UNCHECKED.set(false);
        }
    }
    println!("{read} read, {left} not");
    assert!(read > left / 10);
}
/// The workbook after going through an OpenDocument file; without `own`, as another program leaves it.
pub(super) fn through_ods(b: &[u8], own: bool) -> Vec<u8> {
    let b = crate::for_ods(b).unwrap().unwrap_or(b.to_vec());
    let mut b = odf::sheets::from_xlsx(&b).unwrap().bytes;
    if !own {
        let mut q = Package::from_bytes(b).unwrap();
        q.delete("RustyOffice/changes.xml");
        b = q.write().unwrap();
    }
    odf::sheets::to_xlsx(&b).unwrap().bytes
}
#[test]
fn saved_as_opendocument() {
    for seed in of("FROM", 0)..of("UNTIL", 120) {
        let (mut d, b) = begin(seed);
        // What that format changes is changed from the start.
        let (mut l, mut e) = open(&through_ods(&through_ods(&b, true), true));
        // An empty text is no cell there, and who reads it does not know yet.
        e.recalculate_all(&mut l).unwrap();
        let bare = seen_with(&l, false);
        e.sign_as("Ana & <Luis>");
        e.record_changes(&mut l, true).unwrap();
        let mut said = format!("seed {seed}:\n");
        for _ in 0..1 + d.roll(7) {
            let _ = writeln!(said, "{}", change(&mut d, &mut l, &mut e, false));
            if d.roll(3) == 0 {
                let b = e.bytes(&l).unwrap_or_else(|x| panic!("{said}{x}"));
                let (l2, e2) = open(&through_ods(&b, true));
                let (a, b) = (l.changes.as_ref().unwrap(), l2.changes.as_ref().unwrap_or_else(|| panic!("{said}{:?}", l2.warnings)));
                assert_eq!((a.recording, a.next, &a.authors, a.list.len(), a.ghosts.len()), (b.recording, b.next, &b.authors, b.list.len(), b.ghosts.len()));
                (l, e) = (l2, e2);
            }
        }
        let ids = all(&l);
        if !ids.is_empty() {
            let r = e.decide(&mut l, &ids, false).unwrap_or_else(|x| panic!("{said}\n{x}"));
            assert_eq!((r.done, r.left), (ids.len(), 0), "{said}\n{r:?}");
        }
        same(&bare, &seen_with(&l, false), &format!("{said}\nrejected"));
    }
}
/// Saved, opened and only then all rejected, in the two formats: what the file did not keep would show here.
#[test]
fn rejected_after_opening() {
    use crate::rich::{Rich, Typed};
    use crate::stylize::Restyle;
    for seed in of("FROM", 0)..of("UNTIL", 150) {
        let (mut d, b) = begin(seed);
        let (mut l, mut e) = open(&b);
        // Each with its own words: with the same ones and other letters, nothing is recorded.
        for k in 0..d.roll(6) {
            let (i, f, c) = (d.roll(l.sheets.len()), d.roll(12) as u32, d.roll(7) as u32);
            let Ok(base) = e.cell_letters(&l, i, f, c) else { continue };
            let mut text = Rich::new(&format!("{k} letras distintas"), base);
            text.format(1 + d.roll(4), 6 + d.roll(5), &[Restyle::Bold(true), Restyle::Color(Some(0x3355AA))]);
            let _ = e.write_rich(&mut l, i, vec![(f, c, Typed::Rich(text))]);
        }
        let b = e.bytes(&l).unwrap();
        let (mut l, mut e) = open(&through_ods(&through_ods(&b, true), true));
        // An empty text is no cell there, and who reads it does not know yet.
        e.recalculate_all(&mut l).unwrap();
        let bare = seen_with(&l, false);
        e.sign_as("Ana & <Luis>");
        e.record_changes(&mut l, true).unwrap();
        let mut said = format!("seed {seed}:\n");
        for _ in 0..1 + d.roll(10) {
            let _ = writeln!(said, "{}", change(&mut d, &mut l, &mut e, false));
        }
        let b = e.bytes(&l).unwrap_or_else(|x| panic!("{said}{x}"));
        for (name, b) in [("XLSX", b.clone()), ("ODS", through_ods(&b, true))] {
            let (mut l2, mut e2) = open(&b);
            assert_eq!(all(&l2), all(&l), "{name} {said}{:?}", l2.warnings);
            let r = e2.decide_all(&mut l2, false).unwrap_or_else(|x| panic!("{name} {said}\n{x}"));
            assert_eq!(r.left, 0, "{name} {said}\n{r:?}");
            same(&bare, &seen_with(&l2, false), &format!("{name} {said}\nrejected"));
        }
    }
}
/// Whether two cells at one place, one of a deleted row and one of a deleted column, say the same: in
/// the standard, they look like one that was in both.
fn ambiguous(t: &Track) -> bool {
    let now = |mut x: Line| {
        while x.gone != 0 {
            let What::Delete(d) = &t.get(x.gone).unwrap().what else { panic!() };
            x = d.at;
        }
        x.n
    };
    let own: HashSet<Spot> = t.list.iter().filter_map(|c| if let What::Cell { at, .. } = &c.what { Some(*at) } else { None }).collect();
    let mut places: HashMap<(Line, u32, u32), Vec<&Ghost>> = HashMap::new();
    for g in t.ghosts.iter().filter(|g| g.at.under == 0 && (g.at.row.gone != 0 || g.at.col.gone != 0) && !g.was.is_empty() && !own.contains(&g.at)) {
        places.entry((g.at.sheet, now(g.at.row), now(g.at.col))).or_default().push(g);
    }
    places.values().any(|v| {
        let mut said = HashSet::new();
        v.iter().any(|g| g.at.row.gone != 0) && v.iter().any(|g| g.at.col.gone != 0) && v.iter().any(|g| {
            // Any error is like another one, and TRUE like 1.
            let value = match &g.was.value {
                Value::Error(_) => "error".into(),
                Value::Log(b) => format!("{:?}", Value::Num(*b as u8 as f64)),
                x => format!("{x:?}"),
            };
            !said.insert((value, g.was.formula.clone()))
        })
    })
}
/// What LibreOffice writes of the lines deleted among those inserted: whether they were the first or the
/// last ones of those that were left.
#[test]
fn what_an_insertion_lost() {
    for (at, n, cuts) in [(4, 4, "3:1 4:1"), (8, 4, "2:-1"), (6, 2, "1:1 2:1"), (9, 1, "1:-1"), (7, 2, ""), (9, 2, "1:-1"), (6, 1, "1:1"), (5, 2, "2:1")] {
        let (_, b) = begin(1);
        let (mut l, mut e) = open(&b);
        e.record_changes(&mut l, true).unwrap();
        e.insert(&mut l, 0, Axis2::Rows, 6, 4).unwrap();
        e.insert(&mut l, 0, Axis2::Rows, at, -n).unwrap();
        let x = standard::write(l.changes.as_ref().unwrap(), &l).unwrap();
        let said: Vec<String> = x.split("<table:deletion ").skip(1).enumerate().filter_map(|(k, d)| {
            let c = d.split("<table:insertion-cut-off ").nth(1)?;
            Some(format!("{}:{}", k + 1, c.split("table:position=\"").nth(1)?.split('"').next()?))
        }).collect();
        assert_eq!(said.join(" "), cuts, "{at} {n}: {x}");
    }
}
/// The changes with their places, by their order and not by their numbers.
fn places(t: &Track) -> String {
    let order: HashMap<u32, usize> = t.list.iter().enumerate().map(|(k, c)| (c.id, k + 1)).collect();
    let line = |x: Line| if x.gone == 0 { format!("{}", x.n) } else { format!("{}@{}", x.n, order[&x.gone]) };
    let spans = |v: &[Span]| {
        let mut v = v.to_vec();
        v.sort_by_key(|s| s.line);
        v.dedup_by(|b, a| a.line.gone == b.line.gone && a.line.n + a.n == b.line.n && { a.n += b.n; true });
        let mut v: Vec<String> = v.iter().map(|s| format!("{}+{}", line(s.line), s.n)).collect();
        v.sort();
        v.join(" ")
    };
    let value = |w: &Was| match &w.value {
        Value::Log(b) => format!("{:?}", Value::Num(*b as u8 as f64)),
        // Nor does it say that it is an error.
        Value::Error(_) => "error".into(),
        Value::Txt(t) if t.starts_with('#') => "error".into(),
        // What a formula said goes there as words, and it is computed again when it comes back.
        Value::Txt(t) if w.formula.is_some() => format!("{:?}", t.split_whitespace().collect::<Vec<_>>()),
        x => format!("{x:?}"),
    };
    let spot = |s: &Spot| format!("{}.{}.{}^{}", if s.under == 0 { line(s.sheet) } else { String::new() }, line(s.row), line(s.col), order.get(&s.under).copied().unwrap_or(0));
    // From the first to the last cell, that is what the standard says.
    let rect = |r: &Rect| format!("{:?}", r.now());
    let mut o = String::new();
    for c in &t.list {
        let what = match &c.what {
            What::Cell { at, was, .. } => format!("cell {} {} {}", spot(at), value(was), was.formula.is_some()),
            What::Insert { axis, sheet, spans: v } => format!("insert {axis:?} {} {}", if *axis == Axis::Sheets { String::new() } else { line(*sheet) }, spans(v)),
            What::Delete(d) => format!("delete {:?} {} {} {} {}", d.axis, if d.axis == Axis::Sheets { String::new() } else { line(d.sheet) }, line(d.at), d.tie, d.n),
            What::Move(m) => format!("move {} {}", rect(&m.from), rect(&m.to)),
            What::Rejection => "rejection".into(),
        };
        let _ = writeln!(o, "{} {} {what}", t.author(c), c.date);
    }
    let mut v: Vec<String> = t.ghosts.iter().filter(|g| !g.was.is_empty() && [g.at.sheet, g.at.row, g.at.col].iter().filter(|x| x.gone != 0).count() < 2).map(|g| format!("ghost {} {} {}\n", spot(&g.at), value(&g.was), g.was.formula.is_some())).collect();
    v.sort();
    o + &v.concat()
}
/// What another program would keep of a file of this one.
#[test]
fn as_the_standard_says_them() {
    let mut equal = 0;
    for seed in of("FROM", 0)..of("UNTIL", 200) {
        let (mut d, b) = begin(seed);
        let (mut l, mut e) = open(&b);
        e.sign_as("Ana & <Luis>");
        e.record_changes(&mut l, true).unwrap();
        let mut said = format!("seed {seed}:\n");
        for _ in 0..1 + d.roll(7) {
            let _ = writeln!(said, "{}", change(&mut d, &mut l, &mut e, false));
        }
        if ambiguous(l.changes.as_ref().unwrap()) {
            continue;
        }
        let (l2, _) = open(&through_ods(&e.bytes(&l).unwrap(), false));
        let (a, b) = (l.changes.as_ref().unwrap(), l2.changes.as_ref().unwrap_or_else(|| panic!("{said}{:?}", l2.warnings)));
        assert_eq!((a.recording, a.list.len()), (b.recording, b.list.len()), "{said}\n{}\n{}", places(a), places(b));
        // Of a move that is no longer there, only where it was.
        let [x, y] = without_lost(&places(a), &places(b));
        equal += (x == y) as u32;
        same(&x, &y, &said);
    }
    println!("{equal} equal");
}
/// The spaces and the lines of what a formula said are not in that history: rejected, the formula is
/// back and says them again. What was typed keeps them there.
#[test]
fn what_a_formula_said_with_its_spaces() {
    let b = crate::blank::template("Uno").write().unwrap();
    let (mut l, mut e) = open(&b);
    let formula = "=\"  a  b\"&CARACTER(10)&CARACTER(9)&\"c \"";
    e.write(&mut l, 0, vec![(0, 0, formula.into()), (1, 0, "  a  b\n\tc ".into())]).unwrap();
    let said = "  a  b\n\tc ";
    let shown = |l: &Workbook| [0, 1].map(|f| l.visible(&l.sheets[0], f, 0));
    assert_eq!(shown(&l), [said; 2]);
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "1".into()), (1, 0, "2".into())]).unwrap();
    for own in [true, false] {
        let (mut l, mut e) = open(&through_ods(&e.bytes(&l).unwrap(), own));
        let was = |k: usize| match &l.changes.as_ref().unwrap().list[k].what {
            What::Cell { was, .. } => was.value.clone(),
            x => panic!("{x:?}"),
        };
        let words = if own { said } else { "a b c" };
        assert_eq!([was(0), was(1)], [words, said].map(|t| Value::Txt(t.into())), "{own}");
        e.decide_all(&mut l, false).unwrap();
        assert_eq!(shown(&l), [said; 2], "{own}");
        assert!(l.sheets[0].formula(0, 0).is_some());
    }
}
/// The values that nobody computes, which is what the history of another program brings back whole.
fn typed(l: &Workbook) -> String {
    let mut o = String::new();
    for (i, h) in l.sheets.iter().enumerate() {
        // The name of a deleted one is not said.
        let _ = writeln!(o, "[{i}]");
        for r in &h.rows {
            for (f, c) in h.in_range(Range { f0: r.num, f1: r.num, c0: 0, c1: crate::MAX_COLS - 1 }) {
                let Some(was) = Was::of(l, h, f, c.col as u32) else { continue };
                match (&was.value, h.formula(f, c.col as u32)) {
                    (Value::Empty, None) => {}
                    (Value::Log(b), None) => drop(writeln!(o, "{f} {} {:?}", c.col, Value::Num(*b as u8 as f64))),
                    (Value::Error(_), None) => drop(writeln!(o, "{f} {} error", c.col)),
                    (Value::Txt(t), None) if t.starts_with('#') => drop(writeln!(o, "{f} {} error", c.col)),
                    (v, None) => drop(writeln!(o, "{f} {} {v:?}", c.col)),
                    (_, Some(_)) => drop(writeln!(o, "{f} {} formula", c.col)),
                }
            }
        }
    }
    o
}
/// Rejecting everything a file of another program says leaves what there was before.
#[test]
fn those_of_others_rejected() {
    let (mut whole, mut left) = (0, 0);
    for seed in of("FROM", 0)..of("UNTIL", 200) {
        let (mut d, b) = begin(seed);
        let (mut l, mut e) = open(&through_ods(&b, true));
        let before = typed(&l);
        e.record_changes(&mut l, true).unwrap();
        let mut said = format!("seed {seed}:\n");
        for _ in 0..1 + d.roll(7) {
            let _ = writeln!(said, "{}", change(&mut d, &mut l, &mut e, false));
        }
        if ambiguous(l.changes.as_ref().unwrap()) {
            continue;
        }
        let (mut l, mut e) = open(&through_ods(&e.bytes(&l).unwrap_or_else(|x| panic!("{said}{x}")), false));
        let ids = all(&l);
        assert!(!l.warnings.iter().any(|w| w == "los cambios registrados no se han podido leer"), "{said}");
        if ids.is_empty() {
            continue;
        }
        let _ = writeln!(said, "{}", places(l.changes.as_ref().unwrap()));
        match e.decide(&mut l, &ids, false) {
            Ok(r) if r.left == 0 => {
                whole += 1;
                same(&before, &typed(&l), &said);
            }
            _ => left += 1,
        }
    }
    println!("{whole} whole, {left} with something left");
    assert!(whole > left);
}
/// Without the moves that are nowhere in one of them: of one that lost lines, what is left may look
/// like what was there.
fn without_lost(a: &str, b: &str) -> [String; 2] {
    let gone: Vec<usize> = a.lines().zip(b.lines()).enumerate().filter(|(_, (a, b))| [a, b].iter().any(|x| x.contains(" move ") && x.contains("None"))).map(|x| x.0).collect();
    [a, b].map(|t| t.lines().enumerate().filter(|x| !gone.contains(&x.0) && !gone.iter().any(|g| x.1.contains(&format!("^{} ", g + 1)))).map(|x| x.1.to_string() + "\n").collect::<String>())
}
/// Our files opened and saved by LibreOffice have the same changes. It has no name for the sheet a
/// deletion took, nor for what is not in the standard.
#[test]
#[ignore]
fn as_libreoffice_reads_them() {
    let dir = testdir::TempDir::new("changes-lo");
    let d = dir.path().to_path_buf();
    std::fs::create_dir_all(d.join("out")).unwrap();
    let (from, until) = (of("FROM", 0), of("UNTIL", 40));
    let (mut ours, mut skipped) = (vec![], HashSet::new());
    for seed in from..until {
        let (mut dice, b) = begin(seed);
        let (mut l, mut e) = open(&b);
        e.sign_as("Ana & <Luis>");
        e.record_changes(&mut l, true).unwrap();
        let mut said = format!("seed {seed}:\n");
        for _ in 0..1 + dice.roll(7) {
            let _ = writeln!(said, "{}", change(&mut dice, &mut l, &mut e, false));
        }
        // It computes the formulas of the history again, and two that were equal no longer are.
        if ambiguous(l.changes.as_ref().unwrap()) {
            skipped.insert(seed);
        }
        let b = crate::for_ods(&e.bytes(&l).unwrap()).unwrap().unwrap();
        std::fs::write(d.join(format!("x{seed}.ods")), odf::sheets::from_xlsx(&b).unwrap().bytes).unwrap();
        ours.push((seed, said, places(l.changes.as_ref().unwrap())));
    }
    let files = (from..until).map(|s| d.join(format!("x{s}.ods")));
    let st = std::process::Command::new("timeout").args(["-k", "5", "600", "soffice", &format!("-env:UserInstallation=file://{}", d.join("profile").display()), "--headless", "--norestore", "--convert-to", "ods", "--outdir"]).arg(d.join("out")).args(files).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().unwrap();
    assert!(st.success());
    for (seed, said, x) in ours {
        let b = std::fs::read(d.join("out").join(format!("x{seed}.ods"))).unwrap_or_else(|x| panic!("seed {seed}: {x}"));
        let (l, _) = open(&odf::sheets::to_xlsx(&b).unwrap().bytes);
        let y = l.changes.as_ref().map(|t| places(t)).unwrap_or_else(|| format!("{:?}", l.warnings));
        // It did not say which sheet they are of, and they are not left where they were.
        if l.warnings.iter().any(|w| w == part::UNSURE) || skipped.contains(&seed) {
            continue;
        }
        let [x, y] = without_lost(&x, &y);
        // It computes again the formulas of the history, and forgets what a deleted sheet had.
        let sheet = x.contains(" delete Sheets ");
        // Nor does it tell an empty text from a zero.
        let plain = |s: &str| s.replace("Txt(\"\")", "Num(0.0)").lines().filter(|r| !sheet || !r.starts_with("ghost ")).map(|r| r.strip_suffix(" true").and_then(|r| r.split_once('^')).map_or(r.to_string(), |(a, _)| format!("{a} formula"))).collect::<Vec<_>>();
        assert_eq!(plain(&x), plain(&y), "{said}--- ours\n{x}--- theirs\n{y}");
    }
}
/// A book of OpenDocument with these changes, opened. How many it has, or what is said of them.
pub(super) fn with_changes(x: &str) -> Result<(Workbook, Editor), String> {
    with_changes_after(x, |_, _| ())
}
/// The same in a workbook with something else done to it.
pub(super) fn with_changes_after(x: &str, f: impl FnOnce(&mut Editor, &mut Workbook)) -> Result<(Workbook, Editor), String> {
    let b = crate::blank::template("Uno").write().unwrap();
    let (mut l, mut e) = open(&b);
    e.write(&mut l, 0, (0..40).map(|f| (f, 0, format!("{f}"))).collect()).unwrap();
    f(&mut e, &mut l);
    let mut q = Package::from_bytes(odf::sheets::from_xlsx(&e.bytes(&l).unwrap()).unwrap().bytes).unwrap();
    let c = String::from_utf8(q.part("content.xml").unwrap()).unwrap();
    let i = c.find("<office:spreadsheet").unwrap();
    let i = i + c[i..].find('>').unwrap() + 1;
    q.set("content.xml", format!("{}<table:tracked-changes{x}</table:tracked-changes>{}", &c[..i], &c[i..]).into_bytes());
    let c = odf::sheets::to_xlsx(&q.write().unwrap()).unwrap();
    let (l, e) = open(&c.bytes);
    match l.changes {
        Some(_) => Ok((l, e)),
        None => Err(l.warnings.iter().chain(&c.warnings).cloned().collect::<Vec<_>>().join(" ")),
    }
}
pub(super) const INFO: &str = "<office:change-info><dc:creator>Eva</dc:creator><dc:date>2026-01-02T03:04:05.123456789</dc:date></office:change-info>";
fn deletion(id: usize, kind: &str, at: usize, inside: &str) -> String {
    format!("<table:deletion table:id=\"ct{id}\" table:type=\"{kind}\" table:position=\"{at}\" table:table=\"0\">{INFO}<table:deletions>{inside}</table:deletions></table:deletion>")
}
/// Everything rejected and undone, with no more asked than an end.
fn all_back(l: &mut Workbook, e: &mut Editor) {
    let ids = all(l);
    let _ = e.decide(l, &ids, false);
    e.bytes(l).unwrap();
    while e.undo(l, false).is_some() {}
    e.bytes(l).unwrap();
}
#[test]
fn hostile_opendocument() {
    // Alone, and with a state of its own.
    let (l, _) = with_changes(&format!(" table:track-changes=\"false\">{}", deletion(1, "row", 3, ""))).unwrap();
    assert!(!l.is_recording());
    assert_eq!(all(&l).len(), 1);
    // One inside another, and that one inside the first.
    let inside = |id: usize| format!("<table:change-deletion table:id=\"ct{id}\"/>");
    let x = format!(">{}{}", deletion(1, "row", 3, &inside(2)), deletion(2, "row", 3, &inside(1)));
    if let Ok((mut l, mut e)) = with_changes(&x) {
        all_back(&mut l, &mut e);
    }
    let x = format!(">{}", deletion(1, "row", 3, &inside(1)));
    if let Ok((mut l, mut e)) = with_changes(&x) {
        all_back(&mut l, &mut e);
    }
    // The same identifier twice, one that is not there, and one that is no number.
    for x in [format!(">{}{}", deletion(1, "row", 3, ""), deletion(1, "column", 0, "")), format!(">{}", deletion(1, "row", 3, &inside(77))), deletion(1, "row", 3, "").replace("ct1", "ctx").replacen('<', "><", 1)] {
        if let Ok((mut l, mut e)) = with_changes(&x) {
            all_back(&mut l, &mut e);
        }
    }
    // Out of the sheet.
    for (kind, at) in [("row", 4_000_000_000), ("row", 1_048_577), ("column", 20_000), ("table", 9), ("other", 1)] {
        if let Ok((mut l, mut e)) = with_changes(&format!(">{}", deletion(1, kind, at, ""))) {
            all_back(&mut l, &mut e);
        }
    }
    for (a, b) in [("0", "4294967295"), ("9", "2"), ("-3", "5"), ("0", "1048575")] {
        let r = |n: &str| format!("<table:{n}-range-address table:start-column=\"0\" table:start-row=\"{a}\" table:start-table=\"0\" table:end-column=\"0\" table:end-row=\"{b}\" table:end-table=\"0\"/>");
        let x = format!("><table:movement table:id=\"ct1\">{}{}{INFO}</table:movement><table:insertion table:id=\"ct2\" table:type=\"row\" table:position=\"{a}\" table:count=\"{b}\" table:table=\"0\">{INFO}</table:insertion>", r("source"), r("target"));
        if let Ok((mut l, mut e)) = with_changes(&x) {
            all_back(&mut l, &mut e);
        }
    }
    // A cell that was itself.
    let x = format!("><table:cell-content-change table:id=\"ct1\"><table:cell-address table:column=\"0\" table:row=\"0\" table:table=\"0\"/>{INFO}<table:previous table:id=\"ct1\"><table:change-track-table-cell/></table:previous></table:cell-content-change>");
    if let Ok((mut l, mut e)) = with_changes(&x) {
        all_back(&mut l, &mut e);
    }
}
/// Many in little space: it ends, soon, with them or saying so.
#[test]
fn many_in_opendocument() {
    // To compare all the sheets after each step is what takes long.
    crate::in_place::UNCHECKED.set(true);
    let t = testdir::CpuTimer::start();
    let inside = |id: usize| format!("<table:change-deletion table:id=\"ct{id}\"/>");
    // Each one inside the next one.
    let deep: String = (1..=5_000).map(|k| deletion(k, "row", 5_000 - k.min(4_999), &if k > 1 { inside(k - 1) } else { String::new() })).collect();
    if let Ok((mut l, mut e)) = with_changes(&format!(">{deep}")) {
        println!("{} deep {:?}", all(&l).len(), t.elapsed());
        all_back(&mut l, &mut e);
    }
    println!("deep {:?}", t.elapsed());
    // Each one in the middle of the next one.
    let levels = |n: usize| -> String {
        (0..n).map(|k| {
            let first = deletion(2 * k + 1, "row", 3, "").replacen("table:table", "table:multi-deletion-spanned=\"2\" table:table", 1);
            let within = if k > 0 { inside(2 * k) } else { String::new() };
            first + &deletion(2 * k + 2, "row", 3, &(inside(2 * k + 1) + &within))
        }).collect()
    };
    let (mut l, mut e) = with_changes(&format!(">{}", levels(400))).unwrap();
    assert_eq!(all(&l).len(), 400);
    all_back(&mut l, &mut e);
    println!("some levels {:?}", t.elapsed());
    // However many there are.
    assert_eq!(all(&with_changes(&format!(">{}", levels(20_000))).unwrap().0).len(), 20_000);
    println!("levels {:?}", t.elapsed());
    // The columns of a sheet, as LibreOffice deletes them.
    let sheet: String = (1..=16_384).map(|k| deletion(k, "column", 0, &if k > 1 { inside(k - 1) } else { String::new() })).collect();
    let (mut l, mut e) = with_changes(&format!(">{sheet}{}", deletion(16_385, "table", 0, &inside(16_384)))).unwrap();
    println!("{} of a sheet {:?}", all(&l).len(), t.elapsed());
    assert!(all(&l).len() <= 2);
    all_back(&mut l, &mut e);
    println!("sheet {:?}", t.elapsed());
    // All of the same cell.
    let same: String = (1..=100_000).map(|k| format!("<table:cell-content-change table:id=\"ct{k}\"><table:cell-address table:column=\"0\" table:row=\"0\" table:table=\"0\"/>{INFO}<table:previous{}><table:change-track-table-cell office:value-type=\"float\" office:value=\"{k}\"/></table:previous></table:cell-content-change>", if k > 1 { format!(" table:id=\"ct{}\"", k - 1) } else { String::new() })).collect();
    let (mut l, mut e) = with_changes(&format!(">{same}")).unwrap();
    assert_eq!(all(&l).len(), 100_000);
    all_back(&mut l, &mut e);
    println!("same {:?}", t.elapsed());
    // Each insertion before what there was, and the cells on them.
    let many: String = (1..=30_000).map(|k| format!("<table:insertion table:id=\"ct{k}\" table:type=\"row\" table:position=\"0\" table:table=\"0\">{INFO}</table:insertion>")).collect();
    if let Ok((mut l, mut e)) = with_changes(&format!(">{many}")) {
        println!("{} insertions {:?}", all(&l).len(), t.elapsed());
        all_back(&mut l, &mut e);
    }
    println!("inserted {:?}", t.elapsed());
    assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
}
/// Once accepted, and for as long as it goes on recording, the files say nothing of who did it nor
/// of what there was.
#[test]
fn nothing_left_after_accepting() {
    let b = crate::blank::template("Uno").write().unwrap();
    let (mut l, mut e) = open(&b);
    e.write(&mut l, 0, vec![(0, 0, "secreto".into()), (3, 1, "reservado".into())]).unwrap();
    e.sign_as("Eva Pérez");
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 3, -1).unwrap();
    let say = |l: &Workbook, e: &mut Editor| {
        let x = e.bytes(l).unwrap();
        let o = odf::sheets::from_xlsx(&crate::for_ods(&x).unwrap().unwrap()).unwrap().bytes;
        [x, o].map(|b| {
            let mut q = Package::from_bytes(b).unwrap();
            let names: Vec<String> = q.names().map(String::from).collect();
            let all: String = names.iter().map(|n| String::from_utf8_lossy(&q.part(n).unwrap()).into_owned()).collect();
            ["secreto", "reservado", "Eva Pérez"].map(|t| all.contains(t))
        })
    };
    assert_eq!(say(&l, &mut e), [[true; 3]; 2]);
    let ids = all(&l);
    e.decide(&mut l, &ids, true).unwrap();
    assert!(l.is_recording());
    assert_eq!(say(&l, &mut e), [[false; 3]; 2]);
}
/// What is said of a change is kept in both formats, undone, and gone with it.
#[test]
fn said_of_a_change() {
    let (_, b) = begin(1);
    let (mut l, mut e) = open(&b);
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(4, 0, "9".into())]).unwrap();
    let id = all(&l)[0];
    let said = |l: &Workbook| l.changes.as_ref().unwrap().list[0].note.as_deref().unwrap_or("").to_string();
    e.note_change(&mut l, id, "¿Seguro?\nMíralo <tú>\n").unwrap();
    assert_eq!(said(&l), "¿Seguro?\nMíralo <tú>");
    e.undo(&mut l, false).unwrap();
    assert_eq!(said(&l), "");
    e.undo(&mut l, true).unwrap();
    let b = e.bytes(&l).unwrap();
    for b in [b.clone(), through_ods(&b, true), through_ods(&b, false)] {
        assert_eq!(said(&open(&b).0), "¿Seguro?\nMíralo <tú>");
    }
    assert!(e.note_change(&mut l, id + 9, "x").is_err());
    e.note_change(&mut l, id, " ").unwrap();
    assert_eq!(said(&l), "");
}
/// A broken file that says twice who made a change.
#[test]
fn signed_twice() {
    let (_, b) = begin(1);
    let (mut l, mut e) = open(&b);
    e.sign_as("Eva");
    e.record_changes(&mut l, true).unwrap();
    e.write(&mut l, 0, vec![(4, 0, "9".into())]).unwrap();
    let mut q = Package::from_bytes(odf::sheets::from_xlsx(&crate::for_ods(&e.bytes(&l).unwrap()).unwrap().unwrap()).unwrap().bytes).unwrap();
    q.delete("RustyOffice/changes.xml");
    let c = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    let info = "<office:change-info><dc:creator>Ana</dc:creator><dc:date>2026-01-01T00:00:00</dc:date></office:change-info>";
    q.set("content.xml", c.replace("</office:change-info>", &format!("</office:change-info>{info}")).into_bytes());
    let (l, _) = open(&odf::sheets::to_xlsx(&q.write().unwrap()).unwrap().bytes);
    let t = l.changes.unwrap();
    assert_eq!(t.list().iter().map(|c| t.author(c).to_string()).collect::<Vec<_>>(), ["Eva"]);
}
/// Of a row deleted among those inserted, LibreOffice only says that it depends on them.
#[test]
fn deleted_among_the_inserted() {
    let b = crate::blank::template("Uno").write().unwrap();
    let (mut l, mut e) = open(&b);
    e.write(&mut l, 0, (0..6).map(|f| (f, 0, format!("{f}"))).collect()).unwrap();
    let before = seen_with(&l, false);
    e.record_changes(&mut l, true).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 3, 3).unwrap();
    e.write(&mut l, 0, vec![(4, 0, "9".into())]).unwrap();
    e.insert(&mut l, 0, Axis2::Rows, 4, -1).unwrap();
    let mut q = Package::from_bytes(odf::sheets::from_xlsx(&crate::for_ods(&e.bytes(&l).unwrap()).unwrap().unwrap()).unwrap().bytes).unwrap();
    q.delete("RustyOffice/changes.xml");
    let c = String::from_utf8(q.part("content.xml").unwrap().to_vec()).unwrap();
    assert!(!c.contains("<table:cut-offs>"), "{c}");
    let (mut l, mut e) = open(&odf::sheets::to_xlsx(&q.write().unwrap()).unwrap().bytes);
    let ids = all(&l);
    assert_eq!(ids.len(), 3);
    e.decide(&mut l, &ids, false).unwrap();
    same(&before, &seen_with(&l, false), "");
}
