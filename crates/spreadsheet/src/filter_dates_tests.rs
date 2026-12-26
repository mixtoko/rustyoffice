use super::*;
use crate::edit::Editor;
use crate::{blank, Range};

fn book(v: &[&str]) -> (Workbook, Editor) {
    let mut q = blank::template("H");
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
    let mut e = Editor::from_package(q).unwrap();
    e.write(&mut l, 0, v.iter().enumerate().map(|(f, x)| (f as u32, 0, x.to_string())).collect()).unwrap();
    e.filter_values(&mut l, 0, Some(Range { f0: 0, c0: 0, f1: v.len() as u32 - 1, c1: 0 })).unwrap();
    (l, e)
}
fn seen(l: &Workbook, n: u32) -> String {
    (1..n).filter(|f| l.sheets[0].height.size(*f) > 0.).map(|f| f.to_string()).collect::<Vec<_>>().join(" ")
}
fn part(e: &mut Editor, l: &Workbook) -> String {
    let b = e.bytes(l).unwrap();
    String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("xl/worksheets/sheet1.xml").unwrap()).unwrap()
}
fn again(e: &mut Editor, l: &Workbook) -> Workbook {
    Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
}

#[test]
fn years_months_and_days() {
    let (mut l, mut e) = book(&["Fecha", "2024-01-05", "2024-01-20", "2024-03-01", "2025-07-09", "2025-07-10", "nada", "", "2025-07-09 10:30"]);
    let list = l.filter_options(&l.sheets[0], 0).0;
    let dates: Vec<_> = list.iter().filter_map(|x| x.date).collect();
    assert_eq!(dates, [[2024, 1, 5, 0, 0, 0], [2024, 1, 20, 0, 0, 0], [2024, 3, 1, 0, 0, 0], [2025, 7, 9, 0, 0, 0], [2025, 7, 9, 10, 30, 0], [2025, 7, 10, 0, 0, 0]]);
    assert_eq!(list[6..].iter().map(|x| x.text.as_str()).collect::<Vec<_>>(), ["nada", ""]);
    // All of January, one of the times of a day, and a text.
    let on = [true, true, false, false, true, false, true, false];
    let k = chosen(list.iter().zip(on));
    let of = |p: Parts, level| DateGroup::of(p, level);
    let groups = [of([2024, 1, 0, 0, 0, 0], 2), of([2025, 7, 9, 10, 30, 0], 6)].into();
    assert_eq!(k, Criterion::Dates { groups, texts: ["nada".to_string()].into() });
    e.filter_by(&mut l, 0, 0, Some(k.clone()), None).unwrap();
    assert_eq!(seen(&l, 9), "1 2 6 8");
    let x = part(&mut e, &l);
    let want = "<filters><filter val=\"nada\"/><dateGroupItem year=\"2024\" month=\"1\" dateTimeGrouping=\"month\"/><dateGroupItem year=\"2025\" month=\"7\" day=\"9\" hour=\"10\" minute=\"30\" second=\"0\" dateTimeGrouping=\"second\"/></filters>";
    assert!(x.contains(want), "{x}");
    let m = again(&mut e, &l);
    assert_eq!((m.sheets[0].filter.as_ref().unwrap().criteria[&0].clone(), seen(&m, 9)), (k, "1 2 6 8".into()));
    // The list says what is shown.
    assert_eq!(m.filter_options(&m.sheets[0], 0).0.iter().map(|x| x.visible).collect::<Vec<_>>(), on);
    // A whole year is only the year.
    let on = [true, true, true, false, false, false, false, false];
    assert_eq!(chosen(list.iter().zip(on)), Criterion::Dates { groups: [of([2024, 0, 0, 0, 0, 0], 1)].into(), texts: BTreeSet::new() });
    e.undo(&mut l, false).unwrap();
    assert_eq!(seen(&l, 9), "1 2 3 4 5 6 7 8");
}

#[test]
fn today_and_the_like() {
    // Wednesday, 14 February 2024.
    let now = 45336.;
    let days = |k: Dynamic| {
        let (a, b) = k.days(now, false).unwrap();
        // The same day has another number in the workbooks that count from 1904.
        let other = k.days(now - 1462., true).unwrap();
        assert_eq!((other.0 + 1462., other.1 + 1462.), (a, b), "{k:?}");
        [a, b - 1.].map(|v| parts(v, false).map(|p| format!("{}-{}-{}", p[0], p[1], p[2])).unwrap()).join(" ")
    };
    for (k, want) in [
        (Dynamic::Today, "2024-2-14 2024-2-14"),
        (Dynamic::Yesterday, "2024-2-13 2024-2-13"),
        (Dynamic::ThisWeek, "2024-2-12 2024-2-18"),
        (Dynamic::NextWeek, "2024-2-19 2024-2-25"),
        (Dynamic::ThisMonth, "2024-2-1 2024-2-29"),
        (Dynamic::LastMonth, "2024-1-1 2024-1-31"),
        (Dynamic::LastQuarter, "2023-10-1 2023-12-31"),
        (Dynamic::NextQuarter, "2024-4-1 2024-6-30"),
        (Dynamic::LastYear, "2023-1-1 2023-12-31"),
        (Dynamic::NextYear, "2025-1-1 2025-12-31"),
        (Dynamic::YearToDate, "2024-1-1 2024-2-14"),
    ] {
        assert_eq!(days(k), want, "{k:?}");
    }
    for (k, n) in NAMES.iter().copied().chain([(Dynamic::Quarter(4), "Q4"), (Dynamic::Month(12), "M12")]) {
        assert_eq!((k.name(), Dynamic::read(n)), (n.to_string(), Some(k)));
    }
    for n in ["Q0", "Q5", "M13", "M", "null", "", "ñ"] {
        assert_eq!(Dynamic::read(n), None, "{n}");
    }
}

#[test]
fn quick_filters_are_saved_and_applied() {
    let (mut l, mut e) = book(&["Fecha", "=TODAY()", "=TODAY()-400", "=TODAY()+1", "x", "1900-05-05"]);
    let put = |l: &mut Workbook, e: &mut Editor, kind| e.filter_by(l, 0, 0, Some(Criterion::Dynamic { kind, limits: (None, None) }), None).unwrap();
    put(&mut l, &mut e, Dynamic::Today);
    assert_eq!(seen(&l, 6), "1");
    let now = crate::eval::today(false);
    let x = part(&mut e, &l);
    assert!(x.contains(&format!("<dynamicFilter type=\"today\" val=\"{now}\" maxVal=\"{}\"/>", now + 1.)), "{x}");
    let m = again(&mut e, &l);
    assert_eq!(m.sheets[0].filter, l.sheets[0].filter);
    put(&mut l, &mut e, Dynamic::Month(5));
    assert!(seen(&l, 6).ends_with('5'));
    let (mut l, mut e) = book(&["N", "1", "2", "9", "x"]);
    put(&mut l, &mut e, Dynamic::AboveAverage);
    assert_eq!(seen(&l, 5), "3");
    assert!(part(&mut e, &l).contains("<dynamicFilter type=\"aboveAverage\" val=\"4\"/>"));
    put(&mut l, &mut e, Dynamic::BelowAverage);
    assert_eq!(seen(&l, 5), "1 2");
}

/// What is not understood is kept as it is, and nothing breaks with absurd figures.
#[test]
fn odd_files() {
    let (mut l, mut e) = book(&["Fecha", "2024-01-05", "2024-02-05"]);
    let k = Criterion::Dynamic { kind: Dynamic::Today, limits: (None, None) };
    e.filter_by(&mut l, 0, 0, Some(k), None).unwrap();
    let b = e.bytes(&l).unwrap();
    let read = |filter: &str| {
        let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
        let x = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap()).unwrap();
        let (a, z) = (x.find("<filterColumn").unwrap(), x.find("</filterColumn>").unwrap());
        q.set("xl/worksheets/sheet1.xml", format!("{}<filterColumn colId=\"0\">{filter}{}", &x[..a], &x[z..]).into_bytes());
        Workbook::from_package(&mut q, &mut |_| {}).unwrap().sheets[0].filter.clone().unwrap().criteria.remove(&0).unwrap()
    };
    for x in [
        "<filters><dateGroupItem year=\"2024\" month=\"13\" dateTimeGrouping=\"month\"/></filters>",
        "<filters><dateGroupItem year=\"99999\" dateTimeGrouping=\"year\"/></filters>",
        "<filters><dateGroupItem year=\"-1\" dateTimeGrouping=\"year\"/></filters>",
        "<filters><dateGroupItem year=\"2024\" dateTimeGrouping=\"day\"/></filters>",
        "<filters><dateGroupItem year=\"2024\"/></filters>",
        "<filters calendarType=\"hijri\"><dateGroupItem year=\"1445\" dateTimeGrouping=\"year\"/></filters>",
        "<dynamicFilter type=\"null\"/>",
        "<dynamicFilter type=\"Q9\"/>",
        "<dynamicFilter/>",
    ] {
        assert_eq!(read(x), Criterion::Other, "{x}");
    }
    let y = DateGroup::of([2024, 0, 0, 0, 0, 0], 1);
    assert_eq!(read("<filters calendarType=\"gregorian\"><dateGroupItem year=\"2024\" dateTimeGrouping=\"year\"/></filters>"), Criterion::Dates { groups: [y].into(), texts: BTreeSet::new() });
    for v in [f64::NAN, f64::INFINITY, -1., 1e300, END] {
        assert_eq!(parts(v, false), None);
    }
    assert_eq!(parts(END - 1e-9, true).map(|p| p[1]), Some(1));
}
