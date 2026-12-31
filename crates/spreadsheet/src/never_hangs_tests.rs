//! Formulas with numbers that nobody means, or with whole columns: none takes long.
use crate::edit::Editor;
use crate::eval::Value;
use crate::{Range, Workbook};
use std::time::Duration;

/// Much more than any needs, also in a slow machine: without their limits, most would take minutes.
const MOST: Duration = Duration::from_secs(6);

fn start() -> (Workbook, Editor) {
    let b = crate::blank::template("Hoja1").write().unwrap();
    (Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b, false).unwrap())
}
/// What the formula gives, in D1.
fn given(l: &mut Workbook, e: &mut Editor, f: &str) -> (Option<Value>, Duration) {
    let t = testdir::CpuTimer::start();
    let r = e.write(l, 0, vec![(0, 3, format!("={}", crate::functions::to_local(&f[1..])))]);
    let time = t.elapsed();
    let v = r.is_ok().then(|| crate::eval::cell_value(l, &l.sheets[0], 0, 3));
    let _ = e.delete(l, 0, Range::single(0, 3));
    (v, time)
}
fn numbers(l: &mut Workbook, e: &mut Editor, n: u32) {
    e.write(l, 0, (0..n).map(|i| (i, 0, (i as u64 * 7919 % 10007).to_string())).collect()).unwrap();
}

#[test]
fn those_that_did_not_end() {
    let (mut l, mut e) = start();
    numbers(&mut l, &mut e, 100_000);
    let error = |v: &Option<Value>| matches!(v, Some(Value::Error(_)));
    // What it is, or that it cannot be.
    for (f, x) in [
        ("=BETA.INV(0.5,1E308,1000)", None),
        ("=BETA.INV(0.5,1E10,1000)", Some(1.)),
        ("=BETA.INV(0.5,1E10,1E10)", Some(0.5)),
        ("=BETA.INV(0.5,1,1E300)", None),
        ("=1E10*BETA.INV(0.5,1,1E10)", Some(0.693147)),
        ("=GAMMA.INV(0.5,1E10,1)", Some(1e10)),
        ("=GAMMA.INV(0.05,1E308,46000)", None),
        ("=CHISQ.INV(0.5,1E10)", Some(1e10)),
        ("=CHISQ.INV.RT(0.025,1E8)", Some(100_027_720.71)),
        ("=F.INV(0.5,1E9,1E9)", Some(1.)),
        ("=T.INV.2T(0.05,1E300)", Some(1.959963984540054)),
        ("=GAMMA.DIST(1E10,1E10,1,TRUE)", Some(0.5)),
        ("=POISSON.DIST(9999999,1E7,TRUE)", Some(0.5)),
        ("=POISSON.DIST(1E9,1E9,TRUE)", Some(0.5)),
        ("=BINOM.DIST(4999999,9999999,0.5,TRUE)", Some(0.5)),
        ("=BINOM.DIST(5E8,1E9,0.5,TRUE)", Some(0.5)),
        ("=HYPGEOM.DIST(4999999,9999999,1E8,2E8,TRUE)", Some(0.5)),
        ("=COMBIN(1000000,500000)", None),
        ("=COMBIN(1E9,2)", Some(499_999_999_500_000_000.)),
        ("=WORKDAY(1,1E308)", None),
        ("=WORKDAY(1,1E9)", None),
        ("=NETWORKDAYS(1,2958465)", Some(2_113_190.)),
        ("=NETWORKDAYS.INTL(1,2958465,\"1111110\")", Some(422_638.)),
    ] {
        let (v, t) = given(&mut l, &mut e, f);
        assert!(t < MOST, "{f}: {t:?}");
        match x {
            Some(x) => assert!(matches!(v, Some(Value::Num(y)) if (y - x).abs() <= 1e-3 * x.abs().max(1e-9)), "{f}: {v:?}"),
            None => assert!(error(&v), "{f}: {v:?}"),
        }
    }
    // The same many times, as a column of them is.
    for f in ["=SUM(XMATCH(A1:A100000,A1:A100000,1))", "=SUM(XMATCH(A1:A100000,A1:A100000,-1,-1))", "=SUM(COMBIN(SEQUENCE(200000),100000))", "=SUM(COUPNUM(2,SEQUENCE(1000000,1,10),2))", "=SUM(DURATION(2,SEQUENCE(20000,1,900000),0.1,0.1,4))", "=SUM(LEN(ASC(SEQUENCE(1000000))))", "=SUM(WORKDAY(SEQUENCE(20000),1000000))", "=SUM(NETWORKDAYS(SEQUENCE(20000),2000000))"] {
        let (_, t) = given(&mut l, &mut e, f);
        assert!(t < 2 * MOST, "{f}: {t:?}");
    }
}

/// Working days counted by weeks are those that counting them one by one gives.
#[test]
fn working_days_by_weeks() {
    let (mut l, mut e) = start();
    let holidays = [45_000, 45_001, 45_004, 45_005, 45_050, 45_051, 45_052, 45_100, 44_990];
    e.write(&mut l, 0, holidays.iter().enumerate().map(|(i, d)| (i as u32, 0, d.to_string())).collect()).unwrap();
    for rest in ["0000011", "1010101", "0111111"] {
        let off = |d: i64| {
            let w = (ooxml::format::date(d, false).3 + 6) % 7;
            rest.as_bytes()[w] == b'1' || holidays.contains(&d)
        };
        for (a, b) in [(44_980, 45_120), (45_120, 44_980), (45_000, 45_000), (45_003, 45_009), (45_049, 45_053)] {
            let n = (a.min(b)..=a.max(b)).filter(|d| !off(*d)).count() as f64 * if a > b { -1. } else { 1. };
            assert_eq!(given(&mut l, &mut e, &format!("=NETWORKDAYS.INTL({a},{b},\"{rest}\",A1:A9)")).0, Some(Value::Num(n)), "{a} {b} {rest}");
        }
        for n in [1i64, 2, 5, 6, 7, 8, 20, 61, -1, -3, -5, -10, -33, 0] {
            let (mut d, mut left) = (45_049, n.abs());
            while left > 0 {
                d += n.signum();
                left -= !off(d) as i64;
            }
            assert_eq!(given(&mut l, &mut e, &format!("=WORKDAY.INTL(45049,{n},\"{rest}\",A1:A9)")).0, Some(Value::Num(d as f64)), "{n} {rest}");
        }
    }
}

/// The week of each day of some years, as counting the days from the first of January tells it.
#[test]
fn weeks_of_the_year() {
    let (mut l, mut e) = start();
    for from in [1, 60, 366, 45_290, 2_958_400] {
        let f = format!("=WEEKNUM(SEQUENCE(60,1,{from}),21)&\" \"&WEEKNUM(SEQUENCE(60,1,{from}),2)");
        e.write(&mut l, 0, vec![(0, 5, format!("={}", crate::functions::to_local(&f[1..])))]).unwrap();
        for i in 0..60 {
            let d = from + i as i64;
            let elapsed = |d: i64| (1..=366).find(|k| ooxml::format::date(d - k, false).0 != ooxml::format::date(d, false).0).unwrap() - 1;
            let date = |d| ooxml::format::date(d, false);
            let thursday = d - (date(d).3 as i64 + 6) % 7 + 3;
            let (k, first) = (elapsed(d), date(d - elapsed(d)).3 as i64);
            let is = format!("{} {}", elapsed(thursday) / 7 + 1, (k + (first - 1).rem_euclid(7)) / 7 + 1);
            assert_eq!(crate::eval::cell_value(&l, &l.sheets[0], i, 5), Value::Txt(is.as_str().into()), "{d}");
        }
        e.undo(&mut l, false).unwrap();
    }
}

/// The last coupon not after settlement, looked for from maturity back.
#[test]
fn coupons_one_by_one() {
    let (mut l, mut e) = start();
    // From the ends of the months, too.
    for maturity in [45_351, 45_322, 45_412, 45_366, 46_446] {
        for settle in (44_000..45_300).step_by(37).chain([45_291, 45_322, 45_337, 45_260]).filter(|d| *d < maturity) {
            for step in [3, 6, 12] {
                let (y, m, d, _) = ooxml::format::date(maturity, false);
                let last = ooxml::format::date(maturity + 1, false).1 != m;
                let back = |k: i64| {
                    let n = y * 12 + m as i64 - 1 - k * step;
                    let day = if last { 31 } else { d };
                    (0..4).find_map(|r| ooxml::format::series(n.div_euclid(12), n.rem_euclid(12) as u32 + 1, day - r, false)).unwrap() as i64
                };
                let k = (1..).find(|k| back(*k) <= settle).unwrap();
                for (f, x) in [("COUPNUM", k), ("COUPPCD", back(k)), ("COUPNCD", back(k - 1))] {
                    assert_eq!(given(&mut l, &mut e, &format!("={f}({settle},{maturity},{})", 12 / step)).0, Some(Value::Num(x as f64)), "{f} {settle} {maturity} {step}");
                }
            }
        }
    }
}

/// Every function with some of the numbers that are typed by mistake.
#[test]
fn every_function_ends() {
    const ODD: &[&str] = &["0", "1", "-1", "0.5", "2", "1000", "1E6", "1E9", "1E15", "1E308", "-1E308", "1E-300", "0.999999", "46000", "1048576", "A1:A20"];
    let (mut l, mut e) = start();
    numbers(&mut l, &mut e, 20);
    let mut seed = 9u64;
    let mut slow = vec![];
    for (k, f) in crate::catalog::every().iter().enumerate() {
        for i in 0..9 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let n = (f.min + (seed >> 20) as usize % 3).min(f.max).min(8);
            // All alike, and mixed.
            let a: Vec<&str> = (0..n).map(|j| if i < 3 { ["1E9", "1E308", "1E-300"][i] } else { ODD[(seed >> (24 + 4 * j)) as usize % ODD.len()] }).collect();
            let t = format!("={}({})", f.english, a.join(","));
            let (_, time) = given(&mut l, &mut e, &t);
            if time > MOST {
                slow.push(format!("{t} {time:?}"));
            }
        }
        if k % 50 == 49 {
            (l, e) = start();
            numbers(&mut l, &mut e, 20);
        }
    }
    assert!(slow.is_empty(), "{slow:#?}");
}

/// What the menus and the dialogs do, with everything chosen and the numbers that are typed by mistake.
fn orders(rows: u32, most: Duration) {
    use crate::analysis::{Analysis, Tails};
    use crate::calculation::Calculation;
    use crate::cells::Side;
    use crate::consolidate::Consolidation;
    use crate::data::{Series, Split, Start, Unit};
    use crate::edit::{Axis2, R};
    use crate::forecast_sheet::Forecast;
    use crate::pivot::{By, Data, Definition, Function};
    use crate::Target;
    use crate::sheet_extras::Spread;
    use crate::subtotals::Subtotals;
    type Order = Box<dyn Fn(&mut Editor, &mut Workbook) -> R<()>>;

    let (mut l, mut e) = start();
    // Numbers that hardly repeat, some that do, texts and a formula of each row.
    for from in (0..rows).step_by(200_000) {
        let v = (from..rows.min(from + 200_000)).flat_map(|f| [(f, 0, (f as u64 * 7919 % 1_000_003 + 1).to_string()), (f, 1, (f % 97 + 1).to_string()), (f, 2, format!("a;b{f};;c")), (f, 3, format!("=A{}+B{}", f + 1, f + 1))]);
        e.write(&mut l, 0, v.collect()).unwrap();
    }
    e.write(&mut l, 0, vec![(0, 5, "=SUM(D:D)+J1".into()), (0, 9, "1".into())]).unwrap();
    let all = Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: crate::MAX_COLS - 1 };
    let column = |c: u32| Range { f0: 0, c0: c, f1: crate::MAX_ROWS - 1, c1: c };
    let data = Range { f0: 0, c0: 0, f1: rows - 1, c1: 3 };
    let mut v: Vec<(String, Order)> = vec![];
    for r in [all, column(0), Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: 1 }] {
        let name = r.a1();
        for what in [
            Analysis::Correlation,
            Analysis::Covariance,
            Analysis::Regression { y_first: true, intercept: true },
            Analysis::Anova,
            Analysis::AnovaTwo,
            Analysis::TTest { kind: Tails::OtherVariance, difference: 1e308 },
            Analysis::TTest { kind: Tails::Paired, difference: 0. },
            Analysis::FTest,
            Analysis::MovingAverage(rows as usize / 2),
            Analysis::MovingAverage(usize::MAX),
            Analysis::Histogram(None),
            Analysis::Histogram(Some(1000)),
            Analysis::Histogram(Some(usize::MAX)),
            Analysis::Sample { every: Some(1), count: 0, seed: 1 },
            Analysis::Sample { every: None, count: usize::MAX, seed: 1 },
            Analysis::Smoothing(1e-300),
            Analysis::ZTest { difference: 0., variances: [Some(1e308), Some(1e-300)] },
            Analysis::Independence,
            Analysis::Fourier(false),
        ] {
            v.push((format!("{what:?} {name}"), Box::new(move |e, l| e.analyze(l, 0, r, false, &what).map(drop))));
        }
        v.push((format!("statistics {name}"), Box::new(move |e, l| e.statistics(l, 0, r, false).map(drop))));
        for ahead in [1, 500, usize::MAX] {
            v.push((format!("forecast {ahead} {name}"), Box::new(move |e, l| e.forecast_sheet(l, 0, r, &Forecast { titles: false, ahead, confidence: 0.95, season: Some(ahead) }).map(drop))));
        }
        for links in [false, true] {
            v.push((format!("consolidate {links} {name}"), Box::new(move |e, l| e.consolidate(l, &Consolidation { sources: vec![(0, r); 3], function: 0, top: false, left: true, links }, (0, 0, 20)).map(drop))));
        }
        v.push((format!("series {name}"), Box::new(move |e, l| e.fill_side(l, 0, r, Side::Down))));
        v.push((format!("chart {name}"), Box::new(move |e, l| e.insert_chart(l, 0, r, 0).map(drop))));
        v.push((format!("table {name}"), Box::new(move |e, l| e.create_table(l, 0, r, false, None).map(drop))));
        v.push((format!("data table {name}"), Box::new(move |e, l| e.insert_data_table(l, 0, r, None, Some((0, 9))))));
        v.push((format!("random {name}"), Box::new(move |e, l| e.fill_random(l, 0, &[r], Spread::Uniform(-1e308, 1e308), Some(255), 1))));
        v.push((format!("random whole {name}"), Box::new(move |e, l| e.fill_random(l, 0, &[r], Spread::Whole(-1e308, 1e308), None, 1))));
        v.push((format!("shuffle {name}"), Box::new(move |e, l| e.shuffle_rows(l, 0, r, false, 1))));
        v.push((format!("group {name}"), Box::new(move |e, l| e.group(l, 0, true, r.f0, r.f1, true))));
        v.push((format!("group columns {name}"), Box::new(move |e, l| e.group(l, 0, false, r.c0, r.c1, true))));
        v.push((format!("pages {name}"), Box::new(move |e, l| e.fit_to_pages(l, 0, Some((u32::MAX, u32::MAX)), 1e-30))));
        v.push((format!("duplicates {name}"), Box::new(move |e, l| e.remove_duplicates(l, 0, r, &[0], false).map(drop))));
        v.push((format!("insert {name}"), Box::new(move |e, l| e.insert_cells(l, 0, r, Axis2::Rows))));
        v.push((format!("insert to the right {name}"), Box::new(move |e, l| e.insert_cells(l, 0, r, Axis2::Columns))));
        v.push((format!("remove {name}"), Box::new(move |e, l| e.remove_cells(l, 0, r, Axis2::Rows))));
        if rows < 100_000 && r != column(0) {
            continue;
        }
        for (kind, k) in [(Series::Linear, "linear"), (Series::Geometric, "geometric"), (Series::Date(Unit::Day), "day"), (Series::Date(Unit::Workday), "workday"), (Series::Date(Unit::Month), "month"), (Series::Date(Unit::Year), "year")] {
            for step in [0., 1e-300, 1., -1., 1e9, 1e308, f64::NAN] {
                for limit in [None, Some(1e308), Some(-1e308), Some(1e-300)] {
                    v.push((format!("series {k} {step:?} {limit:?} {name}"), Box::new(move |e, l| e.series(l, 0, r, Side::Down, kind, step, limit, Start::First).map(drop))));
                }
            }
        }
    }
    for by in 0..3 {
        for sort in [false, true] {
            v.push((format!("subtotals {by} {sort}"), Box::new(move |e, l| e.subtotals(l, 0, &Subtotals { range: data, by, function: 9, columns: vec![0, 1], sort, breaks: true, more: vec![] }).map(drop))));
        }
    }
    v.push(("split".into(), Box::new(move |e, l| e.text_to_columns(l, 0, column(2), &Split::By(vec![';'], false).into()).map(drop))));
    v.push(("outline".into(), Box::new(|e, l| e.auto_outline(l, 0))));
    for goal in [0., 1e308, -1e308, 1e-300] {
        v.push((format!("goal {goal:?}"), Box::new(move |e, l| e.goal_seek(l, (0, 0, 5), goal, (0, 0, 9)).map(drop))));
    }
    // Two thousand times the sum of a column, and the same in two directions.
    for (r, wide) in [(Range { f0: 0, c0: 14, f1: 2000, c1: 15 }, false), (Range { f0: 0, c0: 14, f1: 100, c1: 114 }, true)] {
        v.push((format!("data table {}", r.a1()), Box::new(move |e, l| {
            let v = (1..=r.f1).map(|f| (f, 14, f.to_string())).chain((1..=r.c1 - 14).filter(|_| wide).map(|c| (0, 14 + c, c.to_string())));
            e.write(l, 0, v.chain([(0, if wide { 14 } else { 15 }, "=F1".to_string()), (0, 10, "1".into())]).collect())?;
            e.insert_data_table(l, 0, r, wide.then_some((0, 10)), Some((0, 9)))
        })));
    }
    v.push(("circular".into(), Box::new(move |e, l| {
        e.set_calculation(l, Calculation { iterate: true, count: 32_767, delta: 0., ..Default::default() })?;
        e.write(l, 0, vec![(0, 9, "=F1+1".into())])
    })));
    for (r, c) in [(0, 1), (0, 2), (1, 0)] {
        for step in [1e-300, 1e-6, 1., 1e308] {
            v.push((format!("pivot {r} {c} {step:?}"), Box::new(move |e, l| {
                let mut d = Definition { rows: vec![r], columns: vec![c], values: vec![Data::new(1, Function::Sum)], ..Definition::fresh(0, data) };
                if step != 1. {
                    d.grouped.insert(r, By::Steps { unit: None, start: None, end: None, step });
                }
                e.create_pivot(l, &d, Target::NewSheet).map(drop)
            })));
        }
    }
    let mut slow = vec![];
    let version = e.version();
    for (name, order) in &v {
        // The last one said is the one that does not end.
        println!("{name}");
        let t = testdir::CpuTimer::start();
        let r = order(&mut e, &mut l);
        let time = t.elapsed();
        if rows > 100_000 && time.as_millis() > 300 {
            println!("{:>6} ms {name} {:?}", time.as_millis(), r.err());
        }
        if time > most {
            slow.push(format!("{name}: {time:?}"));
        }
        while e.version() != version && e.undo(&mut l, false).is_some() {}
        assert_eq!(e.version(), version, "{name}");
    }
    assert!(slow.is_empty(), "{slow:#?}");
}
#[test]
fn every_order_ends() {
    orders(3_000, MOST);
}
#[test]
#[ignore = "a million rows"]
fn every_order_ends_with_a_whole_sheet() {
    orders(std::env::var("ROWS").ok().and_then(|x| x.parse().ok()).unwrap_or(1_000_000), Duration::from_secs(20));
}
