use super::*;
use crate::{Cell, Row};
use testdir::CpuTimer;

/// Column A with a bit of everything, B with numbers, and C with subtotals among them.
fn sheet(rows: usize, errors: &[usize]) -> Sheet {
    let mut h = Sheet::default();
    for i in 0..rows {
        h.rows.push(Row::new(i as u32, h.cells.len() as u32, None));
        for col in 0..3 {
            h.cells.push(Cell { col, style: 0, kind: Kind::Blank, datum: 0, formula: false });
        }
        h.end_row();
        let k = i * 7919 % 101;
        h.set_value(i as u32, 0, match i % 9 {
            0 => Empty,
            1 => Txt(format!("{}", k % 10)),
            2 => Txt(["uno", "Dos", "TRES"][k % 3].into()),
            3 => Log(k % 2 == 0),
            _ if errors.contains(&i) => Error(DIV0),
            _ => Num((k % 10) as f64 / 10.),
        });
        h.set_value(i as u32, 1, if errors.contains(&(i + 1)) { Error(ND) } else { Num(k as f64 / 7. - 5.) });
        h.set_value(i as u32, 2, Num(1e15 / (k + 1) as f64));
    }
    h
}
fn compute(l: &Workbook, h: &Sheet, cache: Option<&Cache>, f: &str) -> Option<Value> {
    let e = compile(f).unwrap_or_else(|| panic!("{f}"));
    let mut x = Ctx::new(l, h, (5, 9), (5, 9));
    x.cache = cache;
    x.compute(&e)
}
/// Bit by bit: `==` would take -0 for 0.
fn same(a: &Option<Value>, b: &Option<Value>) -> bool {
    match (a, b) {
        (Some(Num(x)), Some(Num(y))) => x.to_bits() == y.to_bits(),
        _ => a == b,
    }
}

/// Every total is what adding the cells one by one gives, in whatever order they are asked for and
/// after changing cells.
#[test]
fn totals_are_those_of_all_the_cells() {
    let l = Workbook::default();
    for errors in [&[][..], &[250, 251]] {
        let mut h = sheet(400, errors);
        let cache = Cache::default();
        let round = |h: &Sheet| {
            for to in [3, 40, 41, 77, 399, 400, 120, 33, 253, 252, 251, 250, 400, 900] {
                let whole = ["SUM", "AVERAGE", "MAX", "MIN", "COUNT", "COUNTA", "PRODUCT", "MEDIAN", "STDEV", "VARP", "MODE"].map(|n| format!("{n}(B$1:C{to})"));
                let odd = ["SUM", "COUNT", "COUNTA", "MAX"].map(|n| format!("{n}(A$1:A{to})"));
                let sub = [1, 2, 3, 4, 5, 9, 109, 103, 7].map(|n| format!("SUBTOTAL({n},B$1:B{to})"));
                let more = [
                    format!("SUM(OFFSET(B$1,0,0,{to},1))"),
                    "COUNTA(OFFSET(B$1,-1,0))".into(),
                    "COUNT(OFFSET(B$1,-1,0))".into(),
                    "SUM(OFFSET(B$1,-1,0))".into(),
                    format!("LARGE(B$1:B{to},3)"),
                    format!("SMALL(B$1:B{to},2)"),
                    format!("PERCENTILE(B$1:B{to},0.3)"),
                    format!("RANK(B7,B$1:B{to})"),
                    format!("RANK(B7,B$1:B{to},1)"),
                    format!("RANK.AVG(B7,B$1:B{to})"),
                    format!("RANK(1234,B$1:B{to})"),
                    format!("PERCENTRANK(B$1:B{to},B7)"),
                    format!("PERCENTRANK.EXC(B$1:B{to},0.123)"),
                ];
                let mut conditions = vec![];
                for c in ["0.3", "\"4\"", "\"dos\"", "TRUE", "\"nada\"", "\"=0.7\"", "\">0.4\"", "\"<=0.4\"", "\"<>0.3\"", "\"<>\"", "\"d*\"", "\"??o\"", "\">b\""] {
                    conditions.push(format!("COUNTIF(A$1:A{to},{c})"));
                    conditions.extend(["SUMIF", "AVERAGEIF"].map(|n| format!("{n}(A$1:A{to},{c},B$1:B{to})")));
                    conditions.push(format!("MAXIFS(B$1:B{to},A$1:A{to},{c})"));
                    conditions.push(format!("COUNTIFS(A$1:A{to},{c},B$1:B{to},\">0\")"));
                    conditions.push(format!("SUMIFS(B$1:B{to},A$1:A{to},{c},B$1:B{to},\">0\")"));
                }
                for f in whole.into_iter().chain(odd).chain(sub).chain(more).chain(conditions) {
                    let (a, b) = (compute(&l, h, Some(&cache), &f), compute(&l, h, None, &f));
                    assert!(same(&a, &b), "{f}: {a:?} {b:?}");
                    assert!(same(&compute(&l, h, Some(&cache), &f), &b), "{f} again");
                }
            }
        };
        round(&h);
        for (f, c, v) in [(39, 1, Num(1e9)), (300, 0, Txt("Dos".into())), (0, 1, Num(-3.)), (390, 1, Error(REF)), (390, 1, Num(0.5)), (60, 0, Num(0.3))] {
            h.set_value(f, c, v);
            let i = Ctx::new(&l, &h, (9, 9), (9, 9)).index_of(&h);
            if f == 300 { cache.invalidate_range(i, Range { f0: 299, c0: 0, f1: 305, c1: 0 }) } else { cache.invalidate((i, f, c)) }
            round(&h);
        }
    }
}

/// Each formula reads the whole column, or all of it above its row, and still all of them take about
/// what reading it once does.
#[test]
fn thousands_of_totals_of_a_column() {
    const N: usize = 30_000;
    let (l, h) = (Workbook::default(), sheet(N, &[]));
    for f in ["COUNTIF(A$1:A#,A@)", "SUMIF(A$1:A#,A@,B$1:B#)", "SUMIF(A$1:A#,\">0.5\",B$1:B#)", "COUNTIF(A$1:A#,\"d*\")", "MAX(B$1:B#)", "COUNTA(A$1:A#)", "SUBTOTAL(9,B$1:B#)", "SUM(OFFSET(B$1,0,0,#,1))", "RANK(B@,B$1:B$30000)", "LARGE(B$1:B$30000,@)", "PERCENTRANK(B$1:B$30000,B@)", "MEDIAN(B$1:B$30000)-B@", "B@/STDEV(B$1:B$30000)"] {
        for upwards in [false, true] {
            let (cache, t) = (Cache::default(), CpuTimer::start());
            // One of every four is enough to tell.
            for i in (1..=N).step_by(4) {
                let i = if upwards { N + 1 - i } else { i };
                compute(&l, &h, Some(&cache), &f.replace('#', &i.max(2).to_string()).replace('@', &i.to_string()));
            }
            assert!(t.elapsed().as_secs_f64() < 3., "{f}: {:?}", t.elapsed());
        }
    }
}

/// A window that moves starts each time at another row: its indexes would only take memory.
#[test]
fn what_is_kept_has_a_limit() {
    let (l, h) = (Workbook::default(), sheet(3000, &[]));
    let cache = Cache::default();
    let windows = |times: usize| {
        for i in 1..=1000 {
            for f in ["COUNTIF(A{a}:A{b},A{a})", "SUMIF(A{a}:A{b},A{a},B{a}:B{b})", "COUNTIFS(A{a}:A{b},A{a},B{a}:B{b},\">0\")", "AVERAGEIF(A{a}:A{b},A{a})"] {
                let f = f.replace("{a}", &i.to_string()).replace("{b}", &(i + 1500).to_string());
                let wanted = if i % 100 == 0 { Some(compute(&l, &h, None, &f)) } else { None };
                for _ in 0..times {
                    let r = compute(&l, &h, Some(&cache), &f);
                    assert!(wanted.as_ref().is_none_or(|w| same(w, &r)), "{f}");
                }
            }
            let t = &cache.totals;
            let kept = t.bytes.get();
            assert_eq!(kept, weight(t));
            assert!(kept <= USUAL_BYTES && t.limit.get() == USUAL_BYTES, "{kept}");
        }
    };
    // Nothing asks for the same one twice, but the count with two criteria for that of the other.
    windows(1);
    assert!(cache.totals.groups.borrow().is_empty());
    // And when it does, those of before make room.
    windows(3);
    assert!(cache.totals.bytes.get() > 0);
    // One alone may be as big as it has to.
    let big = sheet(60_000, &[]);
    for _ in 0..3 {
        assert_eq!(compute(&l, &big, Some(&cache), "COUNTIF(A1:A60000,0.3)"), compute(&l, &big, None, "COUNTIF(A1:A60000,0.3)"));
        assert_eq!(compute(&l, &big, Some(&cache), "SUMIF(A1:C60000,0.3)"), compute(&l, &big, None, "SUMIF(A1:C60000,0.3)"));
    }
    assert!(cache.totals.bytes.get() > USUAL_BYTES && cache.totals.bytes.get() == weight(&cache.totals));
    assert_eq!(cache.totals.groups.borrow().len() + cache.totals.positions.borrow().len(), 2);
    // The marks of a long total are further apart, and give the same.
    let long = sheet(300_000, &[]);
    for to in [300_000, 299_999, 150_001, 131_072, 77, 260_000] {
        let f = format!("SUM(B1:B{to})");
        assert!(same(&compute(&l, &long, Some(&cache), &f), &compute(&l, &long, None, &f)), "{to}");
    }
    assert!(cache.totals.running.borrow().values().all(|x| x.marks.len() <= MAX_MARKS && x.step >= SHORT));
    assert!(cache.totals.running.borrow().values().any(|x| x.step > SHORT));
}
/// Each window is only known for a while.
#[test]
fn what_was_asked_long_ago_is_forgotten() {
    let (l, h) = (Workbook::default(), sheet(12_000, &[]));
    let cache = Cache::default();
    for i in 1..=10_000 {
        compute(&l, &h, Some(&cache), &format!("COUNTIF(A{i}:A{},1)", i + 2));
        assert_eq!(compute(&l, &h, Some(&cache), "COUNTIF(A1:A9000,0.3)"), compute(&l, &h, Some(&cache), "COUNTIF(A$1:A$9000,0.3)"));
    }
    let t = &cache.totals;
    assert!(t.asked.borrow().len() <= MANY_ASKED && t.starts.borrow().len() == 1);
    // The one that is always used is made once.
    assert_eq!(t.made.get(), 1);
}
fn weight(t: &Totals) -> usize {
    t.groups.borrow().values().map(|x| x.bytes).sum::<usize>() + t.positions.borrow().values().map(|x| x.bytes).sum::<usize>()
}

/// Columns asked by turns, as when looking for repeated values in all of them: together they take more
/// than is usual, and each index is still made only once. When they do not fit in any way, those that
/// are there stay, and the rest go without one.
#[test]
fn columns_by_turns() {
    const ROWS: usize = 8000;
    let mut h = Sheet::default();
    for i in 0..ROWS {
        h.rows.push(Row::new(i as u32, h.cells.len() as u32, None));
        // The last column is short of different values.
        h.cells.extend((0..24).map(|c| Cell { col: c, style: 0, kind: Kind::Num, datum: (if c == 23 { i % 5 } else { i * 24 + c as usize } as f64).to_bits(), formula: false }));
        h.end_row();
    }
    let l = Workbook::default();
    let name = |c: usize| (b'A' + c as u8) as char;
    for (columns, kinds) in [(2, 1), (4, 1), (10, 1), (2, 2), (23, 1), (23, 2)] {
        let cache = Cache::default();
        for i in 1..=12 {
            for c in (0..columns).chain([23]) {
                let (x, y) = (name(c), name((c + 1) % 23));
                for f in &[format!("COUNTIF({x}$1:{x}${ROWS},{x}{i})"), format!("SUMIF({x}$1:{x}${ROWS},{x}{i},{y}$1:{y}${ROWS})")][..kinds] {
                    assert!(same(&compute(&l, &h, Some(&cache), f), &compute(&l, &h, None, f)), "{f}");
                }
            }
        }
        let t = &cache.totals;
        let indexes = if columns == 23 { 24 } else { columns + 1 } * kinds;
        assert_eq!(t.made.get(), indexes, "{columns} {kinds}");
        assert_eq!(t.bytes.get(), weight(t));
        assert!(t.bytes.get() > USUAL_BYTES && t.bytes.get() <= MAX_BYTES, "{columns} {kinds}: {}", t.bytes.get());
        assert_eq!(t.left_out.borrow().is_empty(), columns < 23, "{columns} {kinds}");
    }
    // The same with more totals than are usually kept.
    let cache = Cache::default();
    for to in [ROWS, ROWS - 1, ROWS - 2, ROWS] {
        for c in 0..23 {
            for from in [1, 2, 3, 4] {
                let f = format!("SUM({x}{from}:{x}{to})", x = name(c));
                assert!(same(&compute(&l, &h, Some(&cache), &f), &compute(&l, &h, None, &f)), "{f}");
            }
        }
    }
    let t = &cache.totals;
    assert_eq!((t.running.borrow().len(), t.most.get()), (92, 128));
}

/// Counts and medians of a range that grows are those of all its cells, also after changing some, and a column of
/// them does not walk through it again for each one.
#[test]
fn what_grows_is_kept_in_order() {
    let l = Workbook::default();
    for errors in [&[][..], &[250]] {
        let mut h = sheet(3000, errors);
        let cache = Cache::default();
        let round = |h: &Sheet, step: usize| {
            for to in (1..3000).step_by(step).chain([2990, 40, 1500, 3000]) {
                for f in [">", "<", ">=", "<="].iter().flat_map(|o| ["A", "B", "C"].map(|c| format!("COUNTIF({c}$1:{c}{to},\"{o}\"&{c}{to})"))).chain(["A", "B", "C"].map(|c| format!("MEDIAN({c}$1:{c}{to})"))) {
                    let (with, without) = (compute(&l, h, Some(&cache), &f), compute(&l, h, None, &f));
                    assert!(same(&with, &without), "{f} {with:?} {without:?}");
                }
            }
        };
        round(&h, 37);
        for (row, v) in [(700, Num(-3.)), (5, Num(1e300)), (2900, Num(-0.))] {
            h.set_value(row, 1, v);
            cache.invalidate((Ctx::new(&l, &h, (0, 0), (0, 0)).index_of(&h), row, 1));
            round(&h, 211);
        }
    }
    let h = sheet(20_000, &[]);
    let work = |n: usize| {
        let cache = Cache::default();
        let t = CpuTimer::start();
        (100..n).for_each(|to| drop((compute(&l, &h, Some(&cache), &format!("COUNTIF(C$1:C{to},\">\"&C{to})")), compute(&l, &h, Some(&cache), &format!("MEDIAN(C$1:C{to})")))));
        t.elapsed().as_secs_f64()
    };
    let (small, large) = (work(2_000), work(20_000));
    assert!(large < 30. * small + 0.05, "{small} {large}");
}
