//! See `calc_quick` and `formula_refs`.
use super::calc_quick::Quick;
use super::calc_more::{order, More};
use super::tests::Bench;
use super::*;
use super::filter_tree::DateOp;
use ::spreadsheet::Range;

fn r(s: &str) -> Range {
    Range::read(s).unwrap()
}
fn book(cells: &[(&str, &str)]) -> Bench {
    let mut b = Bench::new();
    b.action(Action::New);
    write(&mut b, cells);
    b
}
fn write(b: &mut Bench, cells: &[(&str, &str)]) {
    b.app.edit(|e, v| e.write(&mut v.workbook, v.idx, cells.iter().map(|(c, t)| (r(c).f0, r(c).c0, t.to_string())).collect()));
    b.paint();
}
fn run(b: &mut Bench, q: Quick) {
    b.app.make(order(More::Quick(q)));
    b.paint();
}
fn value(b: &mut Bench, at: &str) -> String {
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.sheet().unwrap(), r(at).f0, r(at).c0)
}
fn choose(b: &mut Bench, r: &str) {
    b.app.sheet_view().unwrap().choose(Range::read(r).unwrap());
}
fn put(b: &mut Bench, at: &str, t: &str) {
    choose(b, at);
    assert!(b.app.start_cell(Some("")));
    b.app.type_in_cell(t);
    assert!(b.app.confirm_cell(0, 0));
}

#[test]
fn merging_by_rows_asks_first() {
    let mut b = book(&[("A1", "a"), ("B1", "b"), ("A2", "c")]);
    choose(&mut b, "A1:B2");
    run(&mut b, Quick::Merge { rows: true });
    assert!(b.app.prompt.is_some());
    b.app.reply(order(More::Quick(Quick::MergeNow { rows: true, joined: true })));
    b.paint();
    let h = b.app.sheet_view().unwrap().sheet().unwrap();
    assert_eq!(h.merged.len(), 2);
    assert_eq!(b.app.sheet_view().unwrap().workbook.visible(&h, 0, 0), "a b");
    choose(&mut b, "A1:B2");
    run(&mut b, Quick::Unmerge);
    assert!(b.app.sheet_view().unwrap().sheet().unwrap().merged.is_empty());
}

#[test]
fn turning_twice_leaves_it_straight() {
    let mut b = book(&[("A1", "a")]);
    choose(&mut b, "A1");
    let now = |b: &mut Bench| {
        let v = b.app.sheet_view().unwrap();
        let s = v.workbook.styles.style(v.sheet().unwrap().style(0, 0));
        (s.rotation, s.indent)
    };
    run(&mut b, Quick::Turn(45));
    assert_eq!(now(&mut b).0, 45);
    run(&mut b, Quick::Turn(45));
    assert_eq!(now(&mut b).0, 0);
    b.app.make(Action::Indent(1));
    b.app.make(Action::Indent(1));
    b.app.make(Action::Indent(-1));
    assert_eq!(now(&mut b).1, 1);
}

#[test]
fn the_borders_of_the_list() {
    for (_, k) in super::calc_quick::BORDERS {
        let mut b = book(&[("B2", "a")]);
        choose(&mut b, "B2:C3");
        b.app.make(Action::Borders(k));
        let v = b.app.sheet_view().unwrap();
        let h = v.sheet().unwrap();
        let of = |f, c| {
            let x = v.workbook.styles.border(v.workbook.styles.style(h.style(f, c)));
            [x.left, x.right, x.up, x.bottom].map(|s| s.is_some())
        };
        let (first, last) = (of(1, 1), of(2, 2));
        let want = match k {
            0 => ([true; 4], [true; 4]),
            1 | 7 => ([true, false, true, false], [false, true, false, true]),
            2 | 8 => ([false; 4], [false, false, false, true]),
            3 => ([false, false, true, false], [false; 4]),
            5 => ([true, false, false, false], [false; 4]),
            6 => ([false; 4], [false, true, false, false]),
            9 => ([false, false, true, false], [false, false, false, true]),
            _ => ([false; 4], [false; 4]),
        };
        assert_eq!((first, last), want, "{k}");
    }
}

#[test]
fn an_address_typed_is_a_link() {
    let mut b = book(&[("A1", "a")]);
    put(&mut b, "B1", "www.example.com");
    put(&mut b, "B2", "see www.example.com");
    let link = |b: &mut Bench, f| b.app.sheet_view().unwrap().sheet().unwrap().link(f, 1).is_some();
    assert_eq!((link(&mut b, 0), link(&mut b, 1)), (true, false));
    put(&mut b, "B3", "ana@example.com");
    assert!(link(&mut b, 2));
    // Undone once, the text is still there.
    b.key(Key::Char('z'), true);
    let v = b.app.sheet_view().unwrap();
    let h = v.sheet().unwrap();
    assert_eq!((h.link(2, 1).is_some(), v.workbook.visible(&h, 2, 1)), (false, "ana@example.com".into()));
}

#[test]
fn what_a_formula_names_has_colours() {
    let mut b = book(&[("A1", "1"), ("B1", "2")]);
    choose(&mut b, "C1");
    assert!(b.app.start_cell(Some("")));
    b.app.type_in_cell("=A1+B1*A1");
    b.paint();
    let v = b.app.sheet_view().unwrap().named.clone();
    assert_eq!(v.iter().map(|x| x.0.a1()).collect::<Vec<_>>(), ["A1", "B1"]);
    let named = b.app.tabs[b.app.current].cell.as_ref().unwrap().named.clone();
    assert_eq!(named.len(), 3);
    assert_eq!((named[0].color, named[1].color, named[2].color), (v[0].1, v[1].1, v[0].1));
    b.app.confirm_cell(0, 0);
    assert!(b.app.sheet_view().unwrap().named.is_empty());
}

#[test]
fn filters_of_texts_and_back() {
    let mut b = book(&[("A1", "Name"), ("A2", "pear"), ("A3", "plum"), ("A4", "fig")]);
    choose(&mut b, "A1");
    b.app.make(Action::Filter);
    b.app.open_filter(0);
    b.app.filter_date_op(DateOp::Quick(true));
    b.paint();
    assert!(b.app.filter.as_ref().unwrap().lines().iter().any(|l| l.action == Action::FilterDates(DateOp::Ask(10))));
    b.app.filter_date_op(DateOp::Ask(10));
    assert!(b.app.filter.is_none() && b.app.dialog.is_some());
    b.app.dialog = None;
    b.app.edit(|e, v| e.filter_column(&mut v.workbook, 0, 0, Some(vec!["fig".into()])));
    assert!(b.app.sheet_view().unwrap().sheet().unwrap().filtered(1));
    b.app.open_filter(0);
    b.paint();
    b.app.filter_date_op(DateOp::Clear);
    assert!(!b.app.sheet_view().unwrap().sheet().unwrap().filtered(1));
}

#[test]
fn what_a_chart_may_have_from_the_list() {
    use super::dialog::{Extra, OfChart};
    let mut b = book(&[("A1", "m"), ("B1", "x"), ("C1", "y"), ("A2", "a"), ("B2", "1"), ("C2", "30"), ("A3", "b"), ("B3", "2"), ("C3", "50"), ("A4", "c"), ("B4", "4"), ("C4", "20")]);
    choose(&mut b, "A1:C4");
    b.app.make(Action::Chart(0));
    b.paint();
    let of = |o| Action::Ribbon(ribbon::Op::Chart(o));
    let now = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().charts().next().unwrap().1.clone();
    b.app.make(of(OfChart::Elements));
    b.paint();
    assert!(b.app.menu.is_some());
    b.app.make(of(OfChart::Add(Extra::Trend)));
    assert!(b.app.menu.is_some() && now(&mut b).series().all(|s| s.trends.is_empty()));
    b.app.make(of(OfChart::AddTo(Extra::Trend, 1)));
    b.app.make(of(OfChart::AddTo(Extra::Errors, 0)));
    b.app.make(of(OfChart::Table));
    let g = now(&mut b);
    let have: Vec<_> = g.series().map(|s| (s.trends.len(), s.errors.len())).collect();
    assert_eq!((have, g.table.is_some()), (vec![(0, 1), (1, 0)], true));
    b.app.make(of(OfChart::AddTo(Extra::Trend, 1)));
    b.app.make(of(OfChart::AddTo(Extra::Second, 1)));
    let g = now(&mut b);
    assert!(g.series().all(|s| s.trends.is_empty()) && g.groups.iter().any(|q| q.secondary));
}

#[test]
fn a_formula_with_hundreds_of_sheets_is_typed_quickly() {
    let mut b = book(&[("A1", "1")]);
    b.app.edit(|e, v| {
        for k in 0..999 {
            let n = v.workbook.sheets.len();
            e.add_sheet(&mut v.workbook, n - 1).and_then(|i| e.rename(&mut v.workbook, i, &format!("Año {k}")))?;
        }
        Ok(())
    });
    choose(&mut b, "C1");
    let f = format!("={}", (0..200).map(|k| format!("'año {}'!A{}", 998 - k, k + 1)).collect::<Vec<_>>().join("+"));
    assert!(b.app.start_cell(Some("")));
    b.app.type_in_cell(&f);
    assert_eq!(b.app.tabs[b.app.current].cell.as_ref().unwrap().named.len(), 200);
    let t = testdir::CpuTimer::start();
    for _ in 0..20 {
        let c = b.app.tabs[b.app.current].cell.as_mut().unwrap();
        c.named.clear();
        b.app.mark();
    }
    let t = t.elapsed().as_secs_f64() / 20.;
    eprintln!("per key: {:.2} ms", t * 1e3);
    assert!(t < 0.05, "{t}");
}

#[test]
fn from_comment_to_comment() {
    let mut b = book(&[("A1", "1")]);
    run(&mut b, Quick::Comment(true));
    assert_eq!(b.app.sheet_view().unwrap().idx, 0);
    b.app.edit(|e, v| {
        e.add_sheet(&mut v.workbook, 0)?;
        for (i, at) in [(0, (4, 1)), (0, (60, 2)), (1, (2, 0))] {
            e.set_comment(&mut v.workbook, i, at, Some("x".into()))?;
        }
        Ok(())
    });
    choose(&mut b, "A1");
    let mut seen = vec![];
    for next in [true, true, true, true, false, false] {
        run(&mut b, Quick::Comment(next));
        let v = b.app.sheet_view().unwrap();
        seen.push((v.idx, v.selection().unwrap().1));
    }
    let want = [(0, (4, 1)), (0, (60, 2)), (1, (2, 0)), (0, (4, 1)), (1, (2, 0)), (0, (60, 2))];
    assert_eq!(seen, want);
}

/// The sign beside a number kept as a text, and what its menu does.
#[test]
fn a_number_kept_as_a_text_says_so() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(1, 1, "'12,5".into()), (2, 1, "'7".into()), (3, 1, "'0012".into())]));
    let sign = order(More::Quick(Quick::AsText));
    let has = |b: &mut Bench| {
        b.paint();
        b.app.areas.iter().any(|z| z.1 == sign)
    };
    b.go_to("B4");
    assert!(!has(&mut b));
    b.go_to("B3");
    assert!(has(&mut b));
    b.action(sign);
    let said = |b: &Bench| b.app.menu.as_ref().is_some_and(|m| matches!(&m.what, bar::List::Options(v) if v.iter().any(|c| c.order == Some(order(More::Quick(Quick::ToNumbers))))));
    assert!(said(&b));
    b.app.menu = None;
    run(&mut b, Quick::KeepTexts);
    assert!(!has(&mut b));
    b.go_to("B2");
    assert!(has(&mut b));
    run(&mut b, Quick::ToNumbers);
    put(&mut b, "C2", "=B2*2");
    assert_eq!((value(&mut b, "C2"), has(&mut b)), ("25".into(), false));
}
/// Sorting says what it does with what there is in the column.
#[test]
fn sorting_is_said_as_the_column_is() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, ["Nombre\tImporte\tFecha", "Ana\t3 EUR\t5/3/2026", "Luis\t4\t6/3/2026"].iter().enumerate().flat_map(|(f, t)| t.split('\t').enumerate().map(move |(c, x)| (f as u32, c as u32, x.to_string()))).collect()));
    let mut said = |c: &str| {
        b.go_to(c);
        b.app.sort_name(false)
    };
    assert_eq!([said("A1"), said("A2"), said("B1"), said("B3"), said("C1"), said("D9")], ["Ordenar de A a Z", "Ordenar de A a Z", "Ordenar de menor a mayor", "Ordenar de menor a mayor", "Ordenar de más antiguo a más reciente", "Ordenar de menor a mayor"]);
    assert_eq!(value(&mut b, "B2"), "3 EUR");
}
/// Lock Cell leaves the cells to be written in a protected sheet, and says how they are.
#[test]
fn the_cells_to_write_are_unlocked_from_the_menu() {
    let mut b = book(&[("A1", "Nota"), ("B1", "5")]);
    choose(&mut b, "B1:B3");
    assert!(b.app.locked_here());
    run(&mut b, Quick::Lock);
    assert!(!b.app.locked_here());
    assert_eq!(b.app.menus_state(order(More::Quick(Quick::Lock)), &mut None), (Some(false), true));
    choose(&mut b, "A1");
    assert!(b.app.locked_here());
    choose(&mut b, "B2");
    run(&mut b, Quick::Lock);
    assert!(b.app.locked_here());
    b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
    assert!(!b.app.locked_here());
}
