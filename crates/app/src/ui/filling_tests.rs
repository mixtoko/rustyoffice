use super::*;
use crate::ui::tests::Bench;

fn sheet(t: &str) -> Bench {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.app.paste(t);
    b.paint();
    b
}
fn shown(b: &mut Bench, r: &str) -> String {
    let (r, v) = (Range::read(r).unwrap(), b.app.sheet_view().unwrap());
    let h = v.sheet().unwrap();
    (r.f0..=r.f1).map(|f| (r.c0..=r.c1).map(|c| v.workbook.visible(&h, f, c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("/")
}
fn choose(b: &mut Bench, r: &str) {
    b.app.sheet_view().unwrap().choose(Range::read(r).unwrap());
}
fn typed(b: &mut Bench, t: &str) {
    for c in t.chars() {
        b.app.key(Key::Char(c.to_ascii_lowercase()), Mods::default(), Some(&c.to_string()));
    }
}
fn key(b: &mut Bench, k: Key, ctrl: bool) {
    b.app.key(k, Mods { ctrl, ..Default::default() }, None);
}

/// A match not played yet leaves a gap beside, and the rows after it were left without formula.
#[test]
fn filling_down_goes_past_a_gap() {
    let mut b = sheet("Ana\t3\t=B1*2\nEva\t\t\nLuz\t5\t\nPau\t1\t\n\t\t\nfin\t9\t");
    choose(&mut b, "C1");
    b.app.fill_down(Range::read("C1").unwrap());
    assert_eq!(shown(&mut b, "C1:C6"), "6/0/10/2//");
    // What follows a gap and is already written stays.
    let mut b = sheet("Ana\t3\t=B1*2\nEva\t4\t\nTotal\t\t99");
    b.app.fill_down(Range::read("C1").unwrap());
    assert_eq!(shown(&mut b, "C1:C3"), "6/8/99");
    // Also when the row of the totals has its own beside: the column was empty up to there.
    let mut b = sheet("Ana\t3\t=B1*2\nEva\t4\t\nTotal\t7\t=SUM(C1:C2)");
    b.app.fill_down(Range::read("C1").unwrap());
    assert_eq!(shown(&mut b, "C1:C3"), "6/8/14");
    // What goes on right below is written again.
    let mut b = sheet("Ana\t3\t=B1*2\nEva\t4\t1\nLuz\t5\t1");
    b.app.fill_down(Range::read("C1").unwrap());
    assert_eq!(shown(&mut b, "C1:C3"), "6/8/10");
    // With nothing beside, nothing.
    let mut b = sheet("Ana\t\t7\nEva\t\t");
    b.app.fill_down(Range::read("C1").unwrap());
    assert_eq!(shown(&mut b, "C1:C2"), "7/");
}

#[test]
fn ctrl_enter_fills_what_is_selected() {
    let mut b = sheet("1\t\t\n2\t\t\n3\t\t");
    choose(&mut b, "B1:B3");
    typed(&mut b, "=A1*10");
    key(&mut b, Key::Enter, true);
    assert_eq!(shown(&mut b, "A1:B3"), "1,10/2,20/3,30");
    assert_eq!(b.app.active().unwrap().1, Range::read("B1:B3").unwrap());
    // One step.
    b.app.make(Action::Undo);
    assert_eq!(shown(&mut b, "B1:B3"), "//");
    choose(&mut b, "B1:B3");
    typed(&mut b, "no");
    key(&mut b, Key::Enter, true);
    assert_eq!(shown(&mut b, "B1:B3"), "no/no/no");
    // In one cell it is still a line more.
    choose(&mut b, "D1");
    typed(&mut b, "a");
    key(&mut b, Key::Enter, true);
    typed(&mut b, "b");
    key(&mut b, Key::Enter, false);
    let v = b.app.sheet_view().unwrap();
    assert_eq!(v.workbook.editable(&v.sheet().unwrap(), 0, 3), "a\nb");
}

#[test]
fn tab_at_the_end_of_a_table_makes_a_row() {
    let mut b = sheet("Uds\tDoble\n1\t=A2*2\n4\t=A3*2");
    b.app.edit(|e, v| e.create_table(&mut v.workbook, 0, Range::read("A1:B3").unwrap(), true, None)).unwrap();
    choose(&mut b, "B3");
    key(&mut b, Key::Tab, false);
    assert_eq!(b.app.active().unwrap().2, (3, 0));
    typed(&mut b, "5");
    key(&mut b, Key::Tab, false);
    assert_eq!(shown(&mut b, "A4:B4"), "5,10");
    // Also when it ends what is being typed.
    typed(&mut b, "7");
    key(&mut b, Key::Tab, false);
    assert_eq!(b.app.active().unwrap().2, (4, 0));
    let v = b.app.sheet_view().unwrap();
    assert_eq!(v.workbook.sheets[0].tables[0].range, Range::read("A1:B5").unwrap());
    for _ in 0..4 {
        b.app.make(Action::Undo);
    }
    assert_eq!(b.app.sheet_view().unwrap().workbook.sheets[0].tables[0].range, Range::read("A1:B3").unwrap());
}

/// The day of the last expense used to say how the average of the amounts was written.
#[test]
fn the_summary_leaves_dates_out_of_the_amounts() {
    let mut b = sheet("17/07/2026\t10,00 €\n18/07/2026\t30,00 €\n19/07/2026\t");
    let mut of = |r: &str| {
        choose(&mut b, r);
        b.app.sheet_view().unwrap().summary(crate::ui::habits::USUAL_SUMS).unwrap().replace('\u{a0}', " ")
    };
    assert_eq!(of("A1:B3"), "Promedio: 20,00 €    Recuento: 5    Suma: 40,00 €");
    assert_eq!(of("A1:A3"), "Promedio: 18/07/2026    Recuento: 3");
}

/// `O’Neill` is not found among names that came as `O'Neill`.
#[test]
fn an_apostrophe_in_a_cell_stays_as_typed() {
    let mut b = sheet("x");
    choose(&mut b, "B1");
    typed(&mut b, "O'Neill");
    key(&mut b, Key::Enter, false);
    assert_eq!(shown(&mut b, "B1"), "O'Neill");
}

/// A list with a formula goes on in the row typed below it, unless the options say not to.
#[test]
fn a_row_typed_below_a_list_goes_on_with_its_formulas() {
    let typed = |extends: bool, many: bool| {
        let mut b = Bench::new();
        b.app.calc.extends = Some(extends);
        b.action(Action::New);
        let v = (0..3u32).flat_map(|f| [(f, 0, "2".to_string()), (f, 1, format!("=A{}*3", f + 1))]).collect();
        b.app.edit(|e, v2| e.write(&mut v2.workbook, 0, v));
        b.paint();
        let v = b.app.sheet_view().unwrap();
        v.choose(if many { Range::read("A4:A5").unwrap() } else { Range::single(3, 0) });
        b.app.key(Key::Char('5'), Mods::default(), Some("5"));
        b.app.key(Key::Enter, Mods { ctrl: many, ..Default::default() }, None);
        b.paint();
        let shown = |b: &mut Bench| {
            let v = b.app.sheet_view().unwrap();
            let h = v.sheet().unwrap();
            (v.workbook.visible(&h, 3, 0), v.workbook.visible(&h, 3, 1))
        };
        let was = shown(&mut b);
        b.app.make(Action::Undo);
        assert_eq!(shown(&mut b), (String::new(), String::new()), "one step");
        was
    };
    assert_eq!(typed(true, false), ("5".into(), "15".into()));
    assert_eq!(typed(false, false), ("5".into(), "".into()));
    // Filling is not typing.
    assert_eq!(typed(true, true), ("5".into(), "".into()));
}
