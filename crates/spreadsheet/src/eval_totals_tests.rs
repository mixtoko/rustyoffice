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
            t.weigh();
            assert_eq!(t.bytes.get(), kept);
            assert!(kept <= MAX_BYTES, "{kept}");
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
    assert!(cache.totals.bytes.get() > MAX_BYTES && cache.totals.groups.borrow().len() + cache.totals.positions.borrow().len() == 1);
    // The marks of a long total are further apart, and give the same.
    let long = sheet(300_000, &[]);
    for to in [300_000, 299_999, 150_001, 131_072, 77, 260_000] {
        let f = format!("SUM(B1:B{to})");
        assert!(same(&compute(&l, &long, Some(&cache), &f), &compute(&l, &long, None, &f)), "{to}");
    }
    assert!(cache.totals.running.borrow().values().all(|x| x.marks.len() <= MAX_MARKS && x.step >= SHORT));
    assert!(cache.totals.running.borrow().values().any(|x| x.step > SHORT));
}
