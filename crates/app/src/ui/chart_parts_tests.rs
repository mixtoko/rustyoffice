use super::super::dialog::{Act, Open};
use super::super::tests::Bench;
use super::*;
use ooxml::chart::{preset, Pos};

/// A sheet with a chart of two series, chosen.
fn sheet(rtl: bool) -> (Bench, ChartPlace) {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.app.paste("City\tNorth\tSouth\na\t5\t2\nb\t3\t4\nc\t4\t6\n");
    b.app.edit(|e, v| {
        let k = e.insert_chart(&mut v.workbook, 0, ::spreadsheet::Range::read("A1:C4").unwrap(), preset::COLUMNS)?;
        dress(&mut v.workbook, e, k)?;
        if rtl { e.right_to_left(&mut v.workbook, 0, true) } else { Ok(()) }
    })
    .unwrap();
    b.app.sheet_view().unwrap().selected = Some(0);
    b.paint();
    (b, ChartPlace::Sheet { sheet: 0, object: 0, member: None })
}
fn dress(l: &mut Workbook, e: &mut ::spreadsheet::edit::Editor, k: usize) -> Result<(), String> {
    let at = ::spreadsheet::ChartAt { object: k, member: None };
    let mut g = l.refreshed_chart(l.sheets[0].chart(at).unwrap(), 0);
    looks(&mut g);
    e.set_chart(l, 0, at, &g)
}
fn looks(g: &mut Chart) {
    (g.title, g.legend, g.y.grid) = (Some("Head".into()), Some(Pos::Right), true);
}
fn word() -> (Bench, ChartPlace) {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    b.app.make(Action::Dialog(Act::Open(Open::NewChart)));
    b.app.dialog_action(Act::Accept);
    b.paint();
    ready(b)
}
fn slides(drawing: bool) -> (Bench, ChartPlace) {
    let mut b = Bench::new();
    if drawing { b.app.new_drawing() } else { b.app.new_presentation() }
    b.paint();
    b.app.make(Action::Dialog(Act::Open(Open::NewChart)));
    b.app.dialog_action(Act::Accept);
    b.paint();
    ready(b)
}
fn ready(mut b: Bench) -> (Bench, ChartPlace) {
    let place = b.app.picked_chart().expect("a chosen chart");
    let mut g = b.app.chart_of(place).unwrap();
    looks(&mut g);
    assert!(b.app.put_chart(place, &g, None));
    b.paint();
    assert!(b.app.picked_chart() == Some(place));
    (b, place)
}
/// A place in the window where that part is what is seen.
fn there(b: &mut Bench, place: ChartPlace, part: Part) -> (f32, f32) {
    let (c, unit) = b.app.chart_on_screen(place).unwrap();
    let g = b.app.chart_of(place).unwrap();
    let g = b.app.sheet_view().map(|v| v.workbook.drawn_chart(&g, 0)).unwrap_or(g);
    let p = pick::parts(&g, (c[2], c[3]), unit, 0., &mut b.app.fonts);
    let r = p.bounds(part).unwrap_or_else(|| panic!("{part:?}"));
    // Not on the handles of the chart itself.
    let far = |q: &(f32, f32)| q.0 > 9. && q.1 > 9. && q.0 < c[2] - 9. && q.1 < c[3] - 9.;
    let v: Vec<(f32, f32)> = (0..400).map(|i| (r[0] + (r[2] - r[0]) * (i % 20) as f32 / 19., r[1] + (r[3] - r[1]) * (i / 20) as f32 / 19.)).filter(far).filter(|q| p.at(q.0, q.1, SLACK) == Some(part)).collect();
    let q = v.get(v.len() / 2).unwrap_or_else(|| panic!("{part:?} is not seen"));
    (c[0] + q.0, c[1] + q.1)
}
fn now(b: &mut Bench) -> Option<Part> {
    b.app.part_now().map(|p| p.1)
}
fn click(b: &mut Bench, place: ChartPlace, part: Part) -> Option<Part> {
    let (x, y) = there(b, place, part);
    b.click(x, y);
    now(b)
}
fn key(b: &mut Bench, k: super::super::Key) {
    b.key(k, false);
    b.paint();
}
fn of(b: &mut Bench, place: ChartPlace) -> Chart {
    b.app.chart_of(place).unwrap()
}
fn undo(b: &mut Bench, place: ChartPlace) {
    b.app.make(Action::Undo);
    if let (ChartPlace::Sheet { .. }, Some(v)) = (place, b.app.sheet_view()) {
        v.selected = Some(0);
    }
    b.paint();
}

#[test]
fn chosen_with_the_mouse_in_every_program() {
    use super::super::Key;
    for (mut b, place) in [sheet(false), sheet(true), word(), slides(false), slides(true)] {
        assert_eq!(now(&mut b), None);
        // The series, and then the point that is pressed.
        assert_eq!(click(&mut b, place, Part::Point(1, 2)), Some(Part::Series(1)));
        assert!(b.app.picked_chart() == Some(place));
        assert_eq!(click(&mut b, place, Part::Point(1, 2)), Some(Part::Point(1, 2)));
        assert_eq!(click(&mut b, place, Part::Point(1, 0)), Some(Part::Point(1, 0)));
        assert_eq!(click(&mut b, place, Part::Point(0, 0)), Some(Part::Series(0)));
        for part in [Part::Axis(0), Part::Axis(1), Part::Legend, Part::Title(Which::Chart), Part::Wall, Part::Area] {
            let at = there(&mut b, place, part);
            assert_eq!(click(&mut b, place, part), Some(part), "{at:?} {:?}", b.app.chart_on_screen(place));
        }
        // The legend and the title go with the key, each in one step, and the chart stays.
        for (part, there) in [(Part::Legend, (|g: &Chart| g.legend.is_some()) as fn(&Chart) -> bool), (Part::Title(Which::Chart), |g| g.shown_title().is_some()), (Part::Axis(1), |g| !g.y.hidden)] {
            assert!(there(&of(&mut b, place)));
            click(&mut b, place, part);
            key(&mut b, Key::Delete);
            assert!(!there(&of(&mut b, place)), "{part:?}");
            assert_eq!(now(&mut b), None);
            undo(&mut b, place);
            assert!(there(&of(&mut b, place)) && b.app.picked_chart() == Some(place), "{part:?}");
        }
        // Nothing happens to a series, and Esc goes back to the chart, that goes with the next one.
        click(&mut b, place, Part::Point(0, 0));
        let before = of(&mut b, place);
        key(&mut b, Key::Delete);
        assert_eq!((of(&mut b, place), now(&mut b)), (before, Some(Part::Series(0))));
        key(&mut b, Key::Esc);
        assert!(now(&mut b).is_none() && b.app.picked_chart() == Some(place));
        key(&mut b, Key::Delete);
        assert!(b.app.picked_chart().is_none());
    }
}

#[test]
fn with_the_arrows() {
    use super::super::Key;
    for (mut b, place) in [sheet(false), word(), slides(false)] {
        let boxed = b.app.chart_on_screen(place).unwrap().0;
        click(&mut b, place, Part::Point(0, 1));
        for (k, to) in [
            (Key::Right, Part::Point(0, 0)), (Key::Right, Part::Point(0, 1)), (Key::Left, Part::Point(0, 0)),
            (Key::Down, Part::Series(1)), (Key::Up, Part::Series(0)), (Key::Up, Part::Grid(1)), (Key::Up, Part::Axis(1)),
            (Key::Left, Part::Axis(0)), (Key::Up, Part::Wall), (Key::Up, Part::Legend), (Key::Up, Part::Title(Which::Chart)), (Key::Up, Part::Area),
        ] {
            key(&mut b, k);
            assert_eq!(now(&mut b), Some(to), "{k:?}");
        }
        // Around, and the chart has not moved.
        key(&mut b, Key::Up);
        assert!(matches!(now(&mut b), Some(Part::Series(_))));
        assert_eq!(b.app.chart_on_screen(place).unwrap().0, boxed);
        // Without a part they move it, as always.
        key(&mut b, Key::Esc);
        key(&mut b, Key::Right);
        assert!(b.app.chart_on_screen(place).is_none_or(|c| c.0 != boxed) || matches!(place, ChartPlace::Word(_)));
    }
}

#[test]
fn its_page_and_its_menu() {
    let (mut b, place) = sheet(false);
    for (part, page, text) in [(Part::Legend, 2, None), (Part::Axis(1), 3, None), (Part::Point(1, 1), 4, None), (Part::Title(Which::Chart), 2, Some("Head"))] {
        let (x, y) = there(&mut b, place, part);
        b.app.right_click(x, y);
        b.paint();
        let Some(bar::List::Options(v)) = b.app.menu.as_ref().map(|m| &m.what) else { panic!("{part:?}") };
        assert_eq!(v[0].order, Some(order(OfChart::FormatPart)), "{part:?}");
        assert!(v.iter().any(|c| c.order == Some(Action::Dialog(Act::Open(Open::Chart)))));
        assert_eq!(v.iter().any(|c| c.order == Some(order(OfChart::RemovePart))), !matches!(part, Part::Point(..)));
        b.app.menu = None;
        assert_eq!(now(&mut b), Some(part.whole()));
        b.app.of_chart(OfChart::FormatPart);
        b.paint();
        let d = b.app.dialog.as_ref().unwrap();
        assert_eq!(d.page(), Some(page), "{part:?}");
        if let Some(t) = text {
            assert_eq!(d.text(d.focus), t);
        }
        b.app.dialog_action(Act::Cancel);
        b.paint();
    }
    // Two clicks in a row, on a chart that was not chosen.
    for (part, page) in [(Part::Axis(0), 3), (Part::Point(0, 0), 4), (Part::Wall, 2)] {
        b.app.sheet_view().unwrap().selected = None;
        b.app.chart_part = None;
        let (x, y) = there(&mut b, place, part);
        b.click(x, y);
        assert_eq!(now(&mut b), None);
        b.app.press(x, y, Mods::default(), 2);
        b.app.release(x, y);
        b.paint();
        assert_eq!(b.app.dialog.as_ref().and_then(|d| d.page()), Some(page), "{part:?}");
        b.app.dialog_action(Act::Cancel);
        b.paint();
    }
    // What is added to a series, and what is taken away.
    click(&mut b, place, Part::Point(1, 1));
    b.app.of_chart(OfChart::LabelsOfPart);
    b.app.of_chart(OfChart::TrendOfPart);
    let g = of(&mut b, place);
    assert_eq!(g.series().map(|s| (s.labels.value, s.trends.len())).collect::<Vec<_>>(), [(false, 0), (true, 1)]);
    b.paint();
    click(&mut b, place, Part::Label(1, 2));
    assert_eq!(click(&mut b, place, Part::Label(1, 2)), Some(Part::Label(1, 2)));
    key(&mut b, super::super::Key::Delete);
    assert_eq!(of(&mut b, place).series().nth(1).unwrap().point_labels, [(2, None)]);
    // From the list.
    b.app.of_chart(OfChart::Parts);
    let Some(bar::List::Options(v)) = b.app.menu.take().map(|m| m.what) else { panic!() };
    let i = v.iter().position(|c| c.text.contains("South") && !c.text.contains(':')).unwrap();
    b.app.make(v[i].order.unwrap());
    assert_eq!(now(&mut b), Some(Part::Series(1)));
}

/// With hidden rows, what is changed is the point that is seen.
#[test]
fn points_after_hidden_rows() {
    let (mut b, place) = sheet(false);
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::single(1, 0));
    b.app.make(Action::Hide(true, true));
    b.app.sheet_view().unwrap().selected = Some(0);
    b.paint();
    click(&mut b, place, Part::Point(1, 0));
    assert_eq!(click(&mut b, place, Part::Point(1, 0)), Some(Part::Point(1, 0)));
    assert!(b.app.part_and_chart().unwrap().1 == Part::Point(1, 1));
}

/// Dragged from one of its parts the chart moves, and nothing is asked when there is nothing chosen.
#[test]
fn dragged_from_a_part() {
    let (mut b, place) = sheet(false);
    let was = b.app.chart_on_screen(place).unwrap().0;
    let (x, y) = there(&mut b, place, Part::Point(0, 0));
    b.app.press(x, y, Mods::default(), 1);
    b.app.move_to(x + 60., y + 30.);
    b.app.release(x + 60., y + 30.);
    b.paint();
    assert_eq!(now(&mut b), None);
    assert!(b.app.chart_on_screen(place).unwrap().0[0] > was[0] + 30.);
    let mut o = vec![];
    let t = b.app.theme();
    b.app.paint_chart_part(&mut o, t);
    assert!(o.is_empty() && b.app.chart_part.is_none());
    // Another cell is chosen: the part goes with its chart.
    click(&mut b, place, Part::Point(0, 0));
    b.app.sheet_view().unwrap().selected = None;
    b.app.paint_chart_part(&mut o, t);
    assert!(o.is_empty() && b.app.chart_part.is_none());
}
