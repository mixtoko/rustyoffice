use super::*;
use ooxml::chart::Look;
use crate::ui::tests::Bench;
#[test]
fn written_data() {
    assert_eq!(read_data("a1:c5").unwrap(), (None, Range::read("A1:C5").unwrap()));
    assert_eq!(read_data("'Mis datos'!$A$1:$B$9").unwrap(), (Some("Mis datos".into()), Range::read("A1:B9").unwrap()));
    assert!(read_data("hola").is_err());
    assert_eq!(data_text(&Some((Some("Mis datos".into()), Range::read("A1:B9").unwrap()))), "'Mis datos'!A1:B9");
}

#[track_caller]
fn dialog(b: &Bench) -> &Dialog {
    b.app.dialog.as_ref().expect("the dialog is open")
}
fn act(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}
fn write(b: &mut Bench, id: u8, s: &str) {
    let d = b.app.dialog.as_mut().unwrap();
    d.focus = id;
    d.set(id, s);
    b.paint();
}
fn types(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
/// The context of a word is for its translation, not to be read.
fn no_context(b: &mut Bench) {
    let t = b.app.access_tree();
    let v: Vec<&str> = t.nodes.iter().filter_map(|n| n.1.label().or(n.1.value())).filter(|s| s.contains("::")).collect();
    assert!(v.is_empty(), "{v:?}");
}
#[track_caller]
fn no_note(b: &Bench) {
    assert_eq!(dialog(b).note, None);
}
/// The chart that a dialog opened again shows.
fn drawings(b: &mut Bench) -> Vec<Chart> {
    match b.app.view() {
        Some(View::Sheet(v)) => v.sheet().unwrap().objects.iter().filter_map(|o| if let Object::Chart(g) = &o.content { Some(v.workbook.refreshed_chart(g, v.idx)) } else { None }).collect(),
        _ => vec![],
    }
}
fn doc_chart(b: &mut Bench) -> Option<(Chart, Option<Vec<u8>>)> {
    let f = &mut b.app.fonts;
    match b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) {
        Some(View::Word(v)) => {
            let e = v.editor_mut()?;
            let id = (1..5000).find(|i| e.is_chart(*i))?;
            e.chart(id)
        }
        Some(View::Slides(v)) => {
            let i = v.current;
            let e = v.editor.as_mut()?;
            let id = (1..5000).find(|s| e.is_chart(i, *s))?;
            e.chart(i, id, f)
        }
        _ => None,
    }
}

/// Done again, both ranges are still chosen.
#[test]
fn a_chart_of_two_ranges_done_again() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\tb\nene\t1\t5\nfeb\t2\t6\n");
    let r = [Range::read("A1:A3").unwrap(), Range::read("C1:C3").unwrap()];
    let v = b.app.sheet_view().unwrap();
    v.choose_many(&r);
    let before = v.place_now();
    b.app.make(Action::Chart(0));
    b.paint();
    b.app.make(Action::Undo);
    assert_eq!(b.app.sheet_view().unwrap().place_now(), before);
    b.app.make(Action::Redo);
    assert_eq!(drawings(&mut b).len(), 1);
    assert_eq!(b.app.sheet_view().unwrap().selections(), r);
}

/// What is typed goes to what the dialog was opened for.
#[test]
fn a_title_is_written_at_once() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\tb\nene\t1\t5\nfeb\t2\t6\n");
    b.paint();
    b.app.make(Action::Chart(0));
    b.paint();
    for (order, text) in [(OfChart::Page(2), "Ventas"), (OfChart::Page(2), "Otra"), (OfChart::AxisTitles, "Meses")] {
        b.app.of_chart(order);
        b.paint();
        types(&mut b, text);
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        let g = drawings(&mut b).pop().unwrap();
        assert_eq!(if order == OfChart::AxisTitles { g.x.title } else { g.title }.as_deref(), Some(text));
    }
    b.app.of_chart(OfChart::Page(1));
    b.paint();
    types(&mut b, "A1:B3");
    b.key(Key::Enter, false);
    assert_eq!(drawings(&mut b)[0].series().count(), 1);
}

#[test]
fn every_page_of_every_kind() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    every_page(&mut b, 0..preset::COUNT + MODERN.len());
    assert!(b.app.dialog.is_none() && doc_chart(&mut b).is_none());
}
/// Those of Office 2016 are made and changed in documents and slides with the same dialog.
#[test]
fn modern_ones_out_of_the_sheets() {
    for slides in [false, true] {
        let mut b = Bench::new();
        b.app.make(if slides { Action::Impress(crate::ui::impress::Op::NewPresentation) } else { Action::NewDocument });
        b.paint();
        for k in 0..MODERN.len() {
            act(&mut b, Act::Open(Open::NewChart));
            act(&mut b, Act::Choose(KIND, (preset::COUNT + k) as u16));
            act(&mut b, Act::Choose(TAB, 2));
            write(&mut b, TITLE, "Uno");
            act(&mut b, Act::Accept);
            b.paint();
            let (g, book) = doc_chart(&mut b).unwrap();
            assert_eq!((g.modern.is_some(), preset::kind_of(&g), book.is_some(), g.title.as_deref()), (true, preset::COUNT + k, true, Some("Uno")));
            if !b.app.chosen_chart() {
                // Chosen as anybody would.
                let Some(View::Word(v)) = b.app.view() else { panic!("{k}") };
                let c = v.to_screen(0, v.pages[0].objects[0].bbox);
                b.click(c[0] + c[2] / 2., c[1] + 40.);
            }
            act(&mut b, Act::Open(Open::Chart));
            no_note(&b);
            act(&mut b, Act::Choose(TAB, 1));
            let at = g.series().next().unwrap().levels.len() + 1;
            act(&mut b, Act::Grid(CELLS, GridOp::At(1, at as u16)));
            types(&mut b, "88");
            act(&mut b, Act::Accept);
            let (n, book) = doc_chart(&mut b).unwrap();
            assert_eq!((preset::kind_of(&n), n.series().next().unwrap().values[0]), (preset::COUNT + k, Some(88.)), "{k}");
            assert_eq!(n.series().next().unwrap().levels, g.series().next().unwrap().levels);
            let w = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(book.unwrap()).unwrap(), &mut |_| {}).unwrap();
            assert_eq!(w.refreshed_chart(&n, 0).series().next().unwrap().values, n.series().next().unwrap().values);
            // Accepted as it was, nothing is changed.
            act(&mut b, Act::Open(Open::Chart));
            act(&mut b, Act::Accept);
            b.key(Key::Char('z'), true);
            assert_eq!(doc_chart(&mut b).unwrap().0, g);
            b.key(Key::Char('z'), true);
            assert!(doc_chart(&mut b).is_none(), "{k}");
        }
    }
}
#[test]
fn every_page_of_the_modern_ones() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\tb\nene\t1\t5\nfeb\t-2\t6\nmar\t-1\t3\n");
    b.paint();
    b.app.make(Action::Chart(0));
    b.paint();
    every_page(&mut b, preset::COUNT..preset::COUNT + MODERN.len());
    assert!(b.app.dialog.is_none() && drawings(&mut b)[0].modern.is_none());
    // One in the menu, that ends in a total, changed to another one and back.
    b.app.make(Action::Chart(preset::COUNT as u8));
    b.paint();
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Toggle(LINKS));
    act(&mut b, Act::Toggle(LAST_TOTAL));
    act(&mut b, Act::Choose(TAB, 2));
    write(&mut b, TITLE, "Caja");
    act(&mut b, Act::Accept);
    let last = |b: &mut Bench| drawings(b).pop().unwrap();
    let g = last(&mut b);
    assert_eq!((g.modern.clone(), g.title.as_deref()), (Some(Modern::Waterfall { totals: vec![], links: false }), Some("Caja")));
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(KIND, (preset::COUNT + 2) as u16));
    act(&mut b, Act::Choose(BINS, 1));
    write(&mut b, BIN_SIZE, "-1");
    act(&mut b, Act::Accept);
    assert!(dialog(&b).note.is_some());
    write(&mut b, BIN_SIZE, "2,5");
    write(&mut b, OVER, "4");
    act(&mut b, Act::Accept);
    let Some(Modern::Histogram(n)) = last(&mut b).modern else { panic!() };
    assert_eq!((n.width, n.count, n.under, n.over), (Some(2.5), None, None, Some(4.)));
    b.key(Key::Char('z'), true);
    assert_eq!(last(&mut b), g);
    // Undoing leaves nothing chosen.
    let Some(View::Sheet(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
    v.selected = Some(v.sheet().unwrap().objects.len() - 1);
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(KIND, preset::LINES as u16));
    act(&mut b, Act::Accept);
    let n = last(&mut b);
    assert_eq!((n.modern.clone(), preset::kind_of(&n), &n.title), (None, preset::LINES, &g.title));
    assert_eq!(n.series().next().unwrap().values, g.series().next().unwrap().values);
}
/// With the mouse and with the arrows, past the one that these data cannot have.
#[test]
fn all_the_kinds_are_within_reach() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\nene\t1\nfeb\t-2\nmar\t4\n");
    b.paint();
    b.app.make(Action::Chart(0));
    b.paint();
    act(&mut b, Act::Open(Open::Chart));
    b.paint();
    b.app.dialog.as_mut().unwrap().focus = KIND;
    b.paint();
    let seen = |b: &Bench, k: usize| b.app.areas.iter().any(|a| a.1 == Action::Dialog(Act::Choose(KIND, k as u16)));
    assert!(seen(&b, 0));
    let c = dialog(&b).place_of(KIND).unwrap();
    b.app.mouse = (c[0] + 9., c[1] + 9.);
    for _ in 0..2 {
        b.app.dialog_wheel(60.);
        b.paint();
    }
    assert!(seen(&b, CHARTS.len() + MODERN.len() - 1) && !seen(&b, 0));
    let mut way = vec![];
    for _ in 0..CHARTS.len() + MODERN.len() {
        b.key(Key::Down, false);
        b.paint();
        way.push(dialog(&b).choice(KIND));
    }
    let end = CHARTS.len() + MODERN.len() - 1;
    assert!(way.windows(2).all(|w| w[1] > w[0] || w[0] == end) && way.ends_with(&[end]), "{way:?}");
    assert!(!way.contains(&preset::STOCK) && !way.contains(&preset::COMBINED));
    for _ in 0..end {
        b.key(Key::Up, false);
        b.paint();
    }
    assert_eq!(dialog(&b).choice(KIND), 0);
}
fn every_page(b: &mut Bench, kinds: std::ops::Range<usize>) {
    for k in kinds {
        b.app.dialog = None;
        let sheet = matches!(b.app.view(), Some(View::Sheet(_)));
        act(b, Act::Open(if sheet { Open::Chart } else { Open::NewChart }));
        act(b, Act::Choose(KIND, k as u16));
        no_note(b);
        for t in 0..TABS.len() as u16 {
            act(b, Act::Choose(TAB, t));
            // Everything that can be touched, twice: as it was.
            for more in [G_MORE, A_MORE] {
                if dialog(b).order.iter().any(|x| x.0 == more) {
                    act(b, Act::Button(more));
                    no_context(b);
                    act(b, Act::Button(more));
                }
            }
            no_context(b);
            let v: Vec<(u8, Kind, usize, usize)> = dialog(b).order.iter().filter(|x| ![TAB, KIND, SWAP, DELETE_COLUMN, DELETE_ROW].contains(&x.0)).copied().collect();
            for (id, kind, now, n) in v {
                match kind {
                    Kind::Checkbox => (0..2).for_each(|_| act(b, Act::Toggle(id))),
                    Kind::Options => (0..n).chain([now]).for_each(|i| act(b, Act::Choose(id, i as u16))),
                    _ => {}
                }
                // Asked to leave the main axis without series, it says so.
                b.app.dialog.as_mut().unwrap().note = None;
            }
            assert!(dialog(b).bboxes.values().all(|c| c[0] + c[2] < 875. && c[1] + c[3] < 560.), "kind {k} page {t}: {:?}", dialog(b).bboxes);
        }
    }
    act(b, Act::Cancel);
}

#[test]
fn a_document_gets_a_chart_and_changes_it() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    act(&mut b, Act::Open(Open::NewChart));
    act(&mut b, Act::Choose(KIND, preset::LINES as u16));
    act(&mut b, Act::Choose(TAB, 1));
    // The names and values are typed, moving with the usual keys.
    act(&mut b, Act::Grid(CELLS, GridOp::At(0, 1)));
    types(&mut b, "Ventas");
    b.key(Key::Enter, false);
    types(&mut b, "12,5");
    b.key(Key::Tab, false);
    types(&mut b, "7");
    // One more row and one more series.
    act(&mut b, Act::Grid(CELLS, GridOp::At(5, 0)));
    types(&mut b, "Otoño");
    act(&mut b, Act::Grid(CELLS, GridOp::At(0, 4)));
    types(&mut b, "Nueva");
    b.key(Key::Down, false);
    types(&mut b, "3");
    act(&mut b, Act::Choose(TAB, 2));
    write(&mut b, TITLE, "Año");
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let (g, book) = doc_chart(&mut b).unwrap();
    let s: Vec<&Series> = g.series().collect();
    assert_eq!((g.title.as_deref(), preset::kind_of(&g), s.len()), (Some("Año"), preset::LINES, 4));
    assert_eq!((s[0].name.as_str(), s[0].values[0], s[1].values[0], s[3].name.as_str(), s[3].values[0]), ("Ventas", Some(12.5), Some(7.), "Nueva", Some(3.)));
    assert_eq!((s[0].categories.len(), s[0].categories[4].as_str(), s[0].refs[2].as_deref()), (5, "Otoño", Some("Sheet1!$B$2:$B$6")));
    // The workbook says the same.
    let w = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(book.unwrap()).unwrap(), &mut |_| {}).unwrap();
    assert_eq!(w.refreshed_chart(&g, 0).series().nth(3).unwrap().values, s[3].values);

    // Chosen with a click and opened with a double click.
    b.paint();
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let o = v.pages[0].objects[0].bbox;
    let c = v.to_screen(0, o);
    let (x, y) = (c[0] + c[2] / 2., c[1] + 40.);
    b.click(x, y);
    assert!(b.app.chosen_chart());
    b.app.press(x, y, Mods::default(), 2);
    b.app.release(x, y);
    b.paint();
    act(&mut b, Act::Choose(TAB, 1));
    // A table from a sheet, with its names.
    b.app.dialog_action(Act::Grid(CELLS, GridOp::At(0, 0)));
    b.app.paste_dialog("\tX\tY\nene\t1\t2\nfeb\t3\t4\n");
    b.paint();
    act(&mut b, Act::Accept);
    let g = doc_chart(&mut b).unwrap().0;
    assert_eq!((g.series().next().unwrap().name.as_str(), g.series().nth(1).unwrap().values[1]), ("X", Some(4.)));
    // One step back.
    b.key(Key::Char('z'), true);
    assert_eq!(doc_chart(&mut b).unwrap().0.series().next().unwrap().name, "Ventas");
    b.key(Key::Char('z'), true);
    assert!(doc_chart(&mut b).is_none());
}

#[test]
fn a_slide_gets_a_chart_and_changes_it() {
    let mut b = Bench::new();
    b.app.suite.component = crate::component::Component::Impress;
    b.app.open(crate::dispatch::NEW_DOC.into());
    b.paint();
    act(&mut b, Act::Open(Open::NewChart));
    act(&mut b, Act::Choose(KIND, preset::PIE as u16));
    act(&mut b, Act::Choose(TAB, 2));
    act(&mut b, Act::Toggle(L_PERCENT));
    act(&mut b, Act::Choose(TAB, 4));
    act(&mut b, Act::Choose(POINT, 2));
    act(&mut b, Act::Color(COLOR, Some(0x112233)));
    write(&mut b, APART, "20");
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let (g, book) = doc_chart(&mut b).unwrap();
    let s = g.series().next().unwrap();
    assert_eq!((s.labels.percent, s.point_colors.contains(&(1, 0x112233)), s.point_explosion.as_slice(), book.is_some()), (true, true, &[(1, 20)][..], true));
    // It is left chosen, so it can be changed at once; nothing changed is no step.
    assert!(b.app.chosen_chart());
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Accept);
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 1));
    act(&mut b, Act::Grid(CELLS, GridOp::At(2, 0)));
    act(&mut b, Act::Button(DELETE_ROW));
    act(&mut b, Act::Accept);
    assert_eq!(doc_chart(&mut b).unwrap().0.series().next().unwrap().values.len(), 3);
    b.key(Key::Char('z'), true);
    assert_eq!(doc_chart(&mut b).unwrap().0.series().next().unwrap().values.len(), 4);
    b.key(Key::Char('z'), true);
    assert!(doc_chart(&mut b).is_none());
}

#[test]
fn enter_opens_the_chart_of_a_slide() {
    let mut b = Bench::new();
    b.app.new_presentation();
    b.paint();
    act(&mut b, Act::Open(Open::NewChart));
    act(&mut b, Act::Accept);
    b.paint();
    assert!(b.app.dialog.is_none() && b.app.chosen_chart());
    b.key(Key::Enter, false);
    assert!(b.app.dialog.is_some());
}

#[test]
fn the_chart_of_a_sheet() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\tb\nene\t1\t5\nfeb\t2\t6\nmar\t4\t3\n");
    b.paint();
    b.app.make(Action::Chart(0));
    b.paint();
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 1));
    assert_eq!(dialog(&b).text(RANGE), "A1:C4");
    // Each row a series, and back.
    act(&mut b, Act::Toggle(BY_ROWS));
    no_note(&b);
    assert_eq!(drawings(&mut b)[0].series().count(), 2, "nothing until it is accepted");
    act(&mut b, Act::Choose(TAB, 3));
    write(&mut b, A_TURN, "91");
    act(&mut b, Act::Choose(AXIS, 1));
    assert!(dialog(&b).note.is_some());
    write(&mut b, A_TURN, "-45");
    act(&mut b, Act::Choose(AXIS, 1));
    write(&mut b, A_MAX, "10");
    write(&mut b, A_MIN, "20");
    act(&mut b, Act::Accept);
    assert!(dialog(&b).note.is_some());
    write(&mut b, A_MIN, "-1,5");
    act(&mut b, Act::Choose(TAB, 4));
    act(&mut b, Act::Choose(TREND, 1));
    act(&mut b, Act::Toggle(EQUATION));
    act(&mut b, Act::Choose(ERROR, 2));
    write(&mut b, E_SIZE, "10");
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let g = drawings(&mut b).remove(0);
    let s: Vec<&Series> = g.series().collect();
    assert_eq!((s.len(), s[0].name.as_str(), g.y.max, g.y.min), (3, "ene", Some(10.), Some(-1.5)));
    assert_eq!((g.x.turn, g.y.turn), (Some(-45.), None));
    assert!(s[0].trends[0].equation && s[0].errors[0].size == ErrorSize::Percent(10.));
    // Its cells still move it, and one step undoes everything.
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 1));
    act(&mut b, Act::Choose(SERIES, 2));
    write(&mut b, REFS[0], "Marzo");
    act(&mut b, Act::Button(ADD));
    write(&mut b, REFS[1], "B2:C2");
    act(&mut b, Act::Accept);
    let g = drawings(&mut b).remove(0);
    let s: Vec<&Series> = g.series().collect();
    assert_eq!((s.len(), s[2].name.as_str(), s[3].values.as_slice()), (4, "Marzo", &[Some(1.), Some(5.)][..]));
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    let g = drawings(&mut b).remove(0);
    assert!(g.series().count() == 2 && g.y.max.is_none() && g.series().all(|s| s.trends.is_empty()));
}

#[test]
fn letters_are_chosen_in_every_app() {
    for app in 0..3 {
        let mut b = Bench::new();
        if app == 0 {
            b.app.make(Action::New);
            b.paint();
            b.app.paste("mes\ta\tb\nene\t1\t5\nfeb\t2\t6\n");
            b.app.make(Action::Chart(0));
            b.paint();
            act(&mut b, Act::Open(Open::Chart));
        } else {
            if app == 2 {
                b.app.suite.component = crate::component::Component::Impress;
                b.app.open(crate::dispatch::NEW_DOC.into());
            } else {
                b.app.make(Action::NewDocument);
            }
            b.paint();
            act(&mut b, Act::Open(Open::NewChart));
        }
        act(&mut b, Act::Choose(TAB, 2));
        write(&mut b, TITLE, "Año");
        act(&mut b, Act::Toggle(L_VALUE));
        act(&mut b, Act::Choose(TAB, 5));
        // Everything first, and then the title and the categories.
        act(&mut b, Act::Toggle(ITALIC));
        write(&mut b, FONT, "Liberation Serif");
        write(&mut b, SIZE, "9");
        act(&mut b, Act::Choose(TEXT, 1));
        assert_eq!((dialog(&b).text(FONT), dialog(&b).text(SIZE)), ("Liberation Serif", "10,8"));
        write(&mut b, SIZE, "5000");
        act(&mut b, Act::Accept);
        assert!(dialog(&b).note.is_some());
        write(&mut b, SIZE, "22,5");
        act(&mut b, Act::Toggle(BOLD));
        act(&mut b, Act::Color(INK, Some(0x123456)));
        act(&mut b, Act::Choose(TEXT, 4));
        write(&mut b, FONT, "Liberation Mono");
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none(), "{app}");
        let g = if app == 0 { drawings(&mut b).remove(0) } else { doc_chart(&mut b).unwrap().0 };
        // The colour is that of every new chart, which says it.
        assert_eq!(g.font, Font { name: Some("Liberation Serif".into()), size: Some(9.), italic: Some(true), color: Some(0x595959), ..Default::default() }, "{app}");
        assert_eq!(g.title_font, Font { size: Some(22.5), bold: Some(false), color: Some(0x123456), ..Default::default() });
        assert_eq!(g.x.font, Font { name: Some("Liberation Mono".into()), ..Default::default() });
        // For all of it, nobody keeps theirs.
        if app == 0 {
            act(&mut b, Act::Open(Open::Chart));
        } else {
            assert!(app != 2 || b.app.chosen_chart());
            if app == 1 {
                continue;
            }
            act(&mut b, Act::Open(Open::Chart));
        }
        act(&mut b, Act::Choose(TAB, 5));
        write(&mut b, FONT, "");
        act(&mut b, Act::Color(INK, Some(0xFF)));
        act(&mut b, Act::Accept);
        let g = if app == 0 { drawings(&mut b).remove(0) } else { doc_chart(&mut b).unwrap().0 };
        assert_eq!((g.font.name.clone(), g.x.font.name.clone(), g.title_font.color, g.font.color), (None, None, None, Some(0xFF)));
    }
}

#[test]
fn the_rarer_options_and_the_hidden_rows() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\tb\nene\t1\t5\nfeb\t2\t6\nmar\t4\t3\n");
    b.paint();
    b.app.edit(|e, w| e.show_rows(&mut w.workbook, 0, true, &[(2, 2)], false)).unwrap();
    b.app.make(Action::Chart(0));
    b.paint();
    act(&mut b, Act::Open(Open::Chart));
    let shown = |b: &Bench| -> usize {
        let d = dialog(b);
        let Some(Control::Chart(g, ..)) = d.content().rows(d).into_iter().flatten().find(|c| matches!(c, Control::Chart(..))) else { panic!("no preview") };
        let n = g.series().next().unwrap().values.len();
        n
    };
    write(&mut b, OVERLAP, "10,5");
    act(&mut b, Act::Choose(TAB, 2));
    assert_eq!(dialog(&b).note.as_deref(), Some("Escribe un número entero"));
    write(&mut b, OVERLAP, "101");
    act(&mut b, Act::Choose(TAB, 2));
    assert!(dialog(&b).note.is_some());
    write(&mut b, OVERLAP, "-20");
    act(&mut b, Act::Choose(TAB, 2));
    no_note(&b);
    assert_eq!(shown(&b), 2, "without the hidden row");
    act(&mut b, Act::Toggle(HIDDEN));
    assert_eq!(shown(&b), 3);
    act(&mut b, Act::Toggle(L_VALUE));
    act(&mut b, Act::Toggle(L_CATEGORY));
    act(&mut b, Act::Choose(L_SEPARATOR, 1));
    act(&mut b, Act::Button(G_MORE));
    act(&mut b, Act::Color(AREA_FILL, Some(0xEEEEFF)));
    act(&mut b, Act::Color(AREA_LINE, None));
    act(&mut b, Act::Color(WALL_FILL, Some(0xFFFFEE)));
    act(&mut b, Act::Color(WALL_LINE, Some(0xAA)));
    act(&mut b, Act::Choose(TAB, 3));
    act(&mut b, Act::Choose(AXIS, 1));
    write(&mut b, A_STEP, "2");
    act(&mut b, Act::Button(A_MORE));
    act(&mut b, Act::Choose(A_TEXTS, 2));
    act(&mut b, Act::Choose(A_MARKS, 2));
    act(&mut b, Act::Choose(A_MINOR_MARKS, 1));
    write(&mut b, A_MINOR_STEP, "3");
    act(&mut b, Act::Choose(AXIS, 0));
    assert!(dialog(&b).note.is_some(), "coarser than the main one");
    write(&mut b, A_MINOR_STEP, "0,5");
    act(&mut b, Act::Color(A_LINE, Some(0x123456)));
    act(&mut b, Act::Choose(AXIS, 0));
    no_note(&b);
    act(&mut b, Act::Choose(A_CROSS, 2));
    write(&mut b, A_AT, "2");
    act(&mut b, Act::Choose(TAB, 4));
    act(&mut b, Act::Toggle(LISTED));
    act(&mut b, Act::Choose(TREND, 1));
    act(&mut b, Act::Choose(ERROR, 1));
    act(&mut b, Act::Button(S_MORE));
    write(&mut b, T_NAME, "Mía");
    write(&mut b, BACKWARD, "0,5");
    write(&mut b, INTERCEPT, "1");
    act(&mut b, Act::Color(T_COLOR, Some(0xFF)));
    act(&mut b, Act::Choose(E_SIDES, 1));
    act(&mut b, Act::Toggle(E_CAP));
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let check = |g: &Chart| {
        assert!(g.hidden_cells && g.groups[0].overlap == -20);
        assert_eq!(g.area, Look { fill: AxisLine::Color(0xEEEEFF), line: AxisLine::None });
        assert_eq!(g.wall, Look { fill: AxisLine::Color(0xFFFFEE), line: AxisLine::Color(0xAA) });
        assert_eq!(g.series().map(|s| s.unlisted).collect::<Vec<_>>(), [true, false]);
        let s = g.series().next().unwrap();
        assert_eq!((s.values.len(), s.labels.separator.as_deref()), (3, Some(", ")));
        assert_eq!((g.y.ticks, g.y.marks, g.y.minor_marks, g.y.minor_step, g.y.line), (Ticks::High, Marks::Out, Marks::In, Some(0.5), AxisLine::Color(0x123456)));
        assert_eq!((g.x.cross, g.x.marks), (Some(2.), Marks::None));
        let t = &s.trends[0];
        assert_eq!((t.name.as_deref(), t.backward, t.intercept, t.color), (Some("Mía"), 0.5, Some(1.), Some(0xFF)));
        assert_eq!((s.errors[0].plus, s.errors[0].minus, s.errors[0].cap), (true, false, false));
    };
    check(&drawings(&mut b)[0]);
    b.app.make(Action::Undo);
    let g = drawings(&mut b).remove(0);
    assert!(!g.hidden_cells && g.x.cross.is_none() && g.series().all(|s| s.trends.is_empty()));
    b.app.make(Action::Redo);
    check(&drawings(&mut b)[0]);
    // Saved in both formats.
    let p = b.app.tabs.last_mut().unwrap();
    let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { panic!("not a sheet") };
    let x = e.bytes(&v.workbook).unwrap();
    let ods = odf::sheets::to_xlsx(&odf::sheets::from_xlsx(&x).unwrap().bytes).unwrap().bytes;
    for (name, x) in [("xlsx", x), ("ods", ods)] {
        let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(x).unwrap(), &mut |_| {}).unwrap();
        let Object::Chart(g) = &l.sheets[0].objects[0].content else { panic!("no chart") };
        assert_eq!((g.area, g.wall), (Look { fill: AxisLine::Color(0xEEEEFF), line: AxisLine::None }, Look { fill: AxisLine::Color(0xFFFFEE), line: AxisLine::Color(0xAA) }), "{name}");
        assert_eq!(g.series().map(|s| s.unlisted).collect::<Vec<_>>(), [true, false], "{name}");
    }
}

#[test]
fn a_minor_step_that_was_not_touched_does_not_stop_anybody() {
    use std::sync::Arc;
    let open = |x: (f64, f64), y: (f64, f64)| {
        let mut b = Bench::new();
        b.app.make(Action::New);
        b.app.paste("mes\ta\nene\t1\nfeb\t2\n");
        b.app.make(Action::Chart(0));
        b.paint();
        let v = b.app.sheet_view().unwrap();
        for o in &mut Arc::make_mut(&mut v.workbook.sheets[0]).objects {
            if let Object::Chart(g) = &mut o.content {
                let g = Arc::make_mut(g);
                (g.x.step, g.x.minor_step) = (Some(x.0), Some(x.1));
                (g.y.step, g.y.minor_step) = (Some(y.0), Some(y.1));
            }
        }
        act(&mut b, Act::Open(Open::Chart));
        act(&mut b, Act::Choose(TAB, 3));
        b
    };
    // An axis of dates, by months with marks by weeks, and one with both the same.
    let mut b = open((1., 7.), (2., 2.));
    write(&mut b, A_TITLE, "Meses");
    act(&mut b, Act::Choose(AXIS, 1));
    no_note(&b);
    write(&mut b, A_TITLE, "Euros");
    act(&mut b, Act::Choose(TAB, 2));
    no_note(&b);
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    assert_eq!(drawings(&mut b)[0].y.title.as_deref(), Some("Euros"));
    // Only the main one changes: the other one, which no longer suits, goes back to automatic.
    let mut b = open((1., 7.), (5., 1.));
    act(&mut b, Act::Choose(AXIS, 1));
    write(&mut b, A_STEP, "0,5");
    act(&mut b, Act::Button(A_MORE));
    no_note(&b);
    assert_eq!(dialog(&b).text(A_MINOR_STEP), "");
    // Typed too big, it is said.
    write(&mut b, A_MINOR_STEP, "3");
    act(&mut b, Act::Accept);
    assert!(dialog(&b).note.is_some());
}

#[test]
fn a_label_as_it_is_typed() {
    let v = vec![Bit::Text("Pico\n".into()), Bit::Value, Bit::Text(" y ".into()), Bit::Cell];
    assert_eq!(typed_label(&v), "Pico¶[valor] y [celda]");
    assert_eq!(read_label(&typed_label(&v)), v);
    assert_eq!(read_label(" [nada] ["), [Bit::Text("[nada] [".into())]);
    assert!(read_label("  ").is_empty());
}
/// The table, the units, labels from cells and by hand, what joins the points and the mean.
#[test]
fn the_less_common_options() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\tb\tnota\nene\t1\t5\tuno\nfeb\t2\t6\tdos\nmar\t4\t3\ttres\n");
    b.paint();
    b.app.make(Action::Chart(0));
    b.paint();
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 1));
    write(&mut b, RANGE, "A1:C4");
    act(&mut b, Act::Choose(TAB, 0));
    act(&mut b, Act::Choose(KIND, preset::LINES as u16));
    for id in [DROPS, SPANS, BODIES, STEPPED] {
        act(&mut b, Act::Toggle(id));
    }
    act(&mut b, Act::Choose(TAB, 2));
    act(&mut b, Act::Button(G_MORE));
    act(&mut b, Act::Toggle(TABLE));
    act(&mut b, Act::Toggle(TABLE_KEYS));
    act(&mut b, Act::Choose(OF_LABELS, 1));
    write(&mut b, L_CELLS, "D2:D4");
    act(&mut b, Act::Choose(TAB, 3));
    act(&mut b, Act::Choose(AXIS, 1));
    act(&mut b, Act::Button(A_MORE));
    act(&mut b, Act::Choose(A_UNITS, 2));
    act(&mut b, Act::Toggle(A_UNITS_SHOWN));
    act(&mut b, Act::Choose(TAB, 4));
    act(&mut b, Act::Choose(SERIES, 1));
    act(&mut b, Act::Choose(TREND, 7));
    act(&mut b, Act::Choose(POINT, 2));
    write(&mut b, P_LABEL, "Máximo: [valor]");
    no_note(&b);
    act(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let g = drawings(&mut b).remove(0);
    let q = &g.groups[0];
    assert_eq!((q.drops, q.spans, q.candles, q.step), (true, true, true, Step::Start));
    assert_eq!(g.table.as_ref().map(|t| (t.outline, t.keys)), Some((true, false)));
    assert_eq!(g.y.units, Some(Units { by: 1000., shown: false, text: None }));
    assert!(q.series[0].labels.cells && q.series[0].label_cells == ["uno", "dos", "tres"] && !q.series[1].labels.any());
    assert_eq!(q.series[1].trends.iter().map(|t| t.kind).collect::<Vec<_>>(), [TrendKind::Mean]);
    assert_eq!(q.series[1].point_labels.iter().map(|p| (p.0, p.1.as_ref().map(|l| typed_label(&l.text)))).collect::<Vec<_>>(), [(1, Some("Máximo: [valor]".to_string()))]);
    // Opened again it says the same, and all of it can be taken away.
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 2));
    act(&mut b, Act::Button(G_MORE));
    act(&mut b, Act::Choose(OF_LABELS, 1));
    assert_eq!(dialog(&b).text(L_CELLS), "D2:D4");
    write(&mut b, L_CELLS, "");
    act(&mut b, Act::Toggle(TABLE));
    act(&mut b, Act::Choose(TAB, 4));
    act(&mut b, Act::Choose(SERIES, 1));
    act(&mut b, Act::Choose(POINT, 2));
    assert_eq!(dialog(&b).text(P_LABEL), "Máximo: [valor]");
    write(&mut b, P_LABEL, "");
    act(&mut b, Act::Accept);
    let g = drawings(&mut b).remove(0);
    assert!(g.table.is_none() && g.series().all(|s| !s.labels.any() && s.point_labels.is_empty()));
}
/// The limits of an axis and the data of a chart are typed as in a cell.
#[test]
fn numbers_with_thousands() {
    assert_eq!(["10.000", "1.200,5", "2,5", "1.5", "25%", ""].map(|t| field_number(t).unwrap()), [Some(10000.), Some(1200.5), Some(2.5), Some(1.5), Some(0.25), None]);
    assert!(field_number("mil").is_err());
}
/// Dates go on an axis of dates, which can be told how to count them or that they are texts.
#[test]
fn an_axis_of_dates() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("día\tventas\n2025-01-01\t1\n2025-01-03\t5\n2025-02-10\t4\n");
    b.paint();
    b.app.make(Action::Chart(0));
    b.paint();
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 1));
    write(&mut b, RANGE, "A1:B4");
    act(&mut b, Act::Choose(TAB, 3));
    act(&mut b, Act::Choose(AXIS, 0));
    no_note(&b);
    act(&mut b, Act::Choose(A_BASE, 2));
    act(&mut b, Act::Choose(A_STEP_UNIT, 1));
    write(&mut b, A_MIN, "mañana");
    act(&mut b, Act::Choose(TAB, 2));
    assert!(dialog(&b).note.is_some());
    write(&mut b, A_MIN, "2024-12-01");
    act(&mut b, Act::Choose(TAB, 3));
    no_note(&b);
    assert_eq!(dialog(&b).text(A_MIN), forms::date_text(20_058));
    act(&mut b, Act::Accept);
    let g = drawings(&mut b).remove(0);
    let s = g.series().next().unwrap();
    assert_eq!(s.dates, [Some(45_658.), Some(45_660.), Some(45_698.)]);
    assert_eq!((g.x.time.how, g.x.time.base, g.x.time.step, g.x.step, g.x.min), (How::Automatic, Some(Span::Months), Some(Span::Months), Some(1.), Some(45_627.)));
    // Texts, and dates once more.
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 3));
    act(&mut b, Act::Choose(AXIS, 0));
    act(&mut b, Act::Choose(A_KIND, 1));
    act(&mut b, Act::Accept);
    assert!(drawings(&mut b)[0].dates().is_none());
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 3));
    act(&mut b, Act::Choose(AXIS, 0));
    act(&mut b, Act::Choose(A_KIND, 2));
    act(&mut b, Act::Accept);
    assert!(drawings(&mut b)[0].dates().is_some());
}
/// A pie in 3D, and one with its last slices in a bar.
#[test]
fn the_other_pies() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\nene\t10\nfeb\t20\nmar\t4\nabr\t2\nmay\t1\n");
    b.paint();
    b.app.make(Action::Chart(0));
    b.paint();
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 1));
    write(&mut b, RANGE, "A1:B6");
    act(&mut b, Act::Choose(TAB, 0));
    act(&mut b, Act::Choose(KIND, preset::PIE as u16));
    fn offers(v: &[Vec<Control>]) -> bool {
        v.iter().flatten().any(|c| match c {
            Control::Checkbox { id, .. } => *id == SOLID,
            Control::Column(_, v) => offers(v),
            _ => false,
        })
    }
    let offered = |b: &Bench| offers(&dialog(b).what.rows(dialog(b)));
    assert!(offered(&b));
    act(&mut b, Act::Toggle(SOLID));
    assert!(offered(&b));
    act(&mut b, Act::Accept);
    assert!(drawings(&mut b)[0].groups[0].is_cake());
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Toggle(SOLID));
    act(&mut b, Act::Accept);
    assert!(!drawings(&mut b)[0].groups[0].is_cake());
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Toggle(SOLID));
    act(&mut b, Act::Choose(PIE_AS, 2));
    assert!(!offered(&b));
    assert_eq!(dialog(&b).text(SPLIT_N), "2");
    write(&mut b, SPLIT_N, "3");
    write(&mut b, SPLIT_SIZE, "60");
    no_note(&b);
    act(&mut b, Act::Accept);
    let g = drawings(&mut b).remove(0);
    assert_eq!((g.groups[0].split.clone(), g.groups[0].is_cake()), (Some(Split { bar: true, apart: Apart::Last(3), size: 60, lines: true }), false));
}

/// A double click on a chart of a group that is chosen opens it, and only it is changed.
#[test]
fn inside_a_group() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.app.paste("mes\ta\nene\t1\nfeb\t2\n");
    b.app.make(Action::Chart(0));
    b.app.make(Action::Chart(1));
    b.paint();
    b.app.edit(|e, w| {
        let l = &mut w.workbook;
        e.place_items(l, 0, &[(::spreadsheet::objects_many::Item::Object(0), [100., 60., 220., 160.]), (::spreadsheet::objects_many::Item::Object(1), [340., 60., 220., 160.])]).unwrap();
        e.group_items(l, 0, &[0, 1])
    });
    b.app.sheet_view().unwrap().reveal_object(0);
    b.paint();
    let titles = |b: &mut Bench| b.app.sheet_view().unwrap().sheet().unwrap().charts().map(|(_, g)| g.title.clone().unwrap_or_default()).collect::<Vec<_>>();
    let before = titles(&mut b);
    assert_eq!(before.len(), 2);
    let c = b.app.sheet_view().unwrap().object_box(0).unwrap();
    // With several charts, the group does not say which one.
    act(&mut b, Act::Open(Open::Chart));
    assert!(b.app.dialog.is_none());
    for (k, x) in [0.2, 0.8].into_iter().enumerate() {
        let (x, y) = (c[0] + c[2] * x, c[1] + c[3] / 2.);
        b.click(x, y);
        b.app.press(x, y, Mods::default(), 2);
        b.app.release(x, y);
        b.paint();
        act(&mut b, Act::Choose(TAB, 2));
        write(&mut b, TITLE, &format!("T{k}"));
        act(&mut b, Act::Accept);
    }
    assert_eq!(titles(&mut b), ["T0", "T1"]);
    b.app.make(Action::Undo);
    b.app.make(Action::Undo);
    assert_eq!(titles(&mut b), before);
}

/// With volume, from where it is seen and with other bodies; and undone in one step.
#[test]
fn with_volume() {
    let mut b = Bench::new();
    b.app.make(Action::New);
    b.paint();
    b.app.paste("mes\ta\tb\nene\t10\t3\nfeb\t20\t5\n");
    b.paint();
    b.app.make(Action::Chart(0));
    b.paint();
    let flat = drawings(&mut b).remove(0);
    act(&mut b, Act::Open(Open::Chart));
    act(&mut b, Act::Choose(TAB, 1));
    write(&mut b, RANGE, "A1:C3");
    act(&mut b, Act::Choose(TAB, 0));
    act(&mut b, Act::Toggle(SOLID));
    b.paint();
    act(&mut b, Act::Choose(BODY, 1));
    act(&mut b, Act::Toggle(DEEP));
    act(&mut b, Act::Toggle(SQUARE));
    write(&mut b, TILT, "35");
    write(&mut b, ANGLE, "40");
    write(&mut b, PERSPECTIVE, "20");
    no_note(&b);
    // Another kind keeps it all.
    act(&mut b, Act::Choose(KIND, preset::BARS as u16));
    for tab in 0..6 {
        act(&mut b, Act::Choose(TAB, tab));
        b.paint();
    }
    act(&mut b, Act::Accept);
    let g = drawings(&mut b).remove(0);
    let q = &g.groups[0];
    let s = q.solid.clone().unwrap();
    assert_eq!((q.kind, q.tilt, q.angle), (ChartKind::Bars { horizontal: true }, Some(35.), 40.));
    assert_eq!((s.body, s.deep, s.square, s.perspective), (Body::Cylinder, true, false, 40));
    b.app.make(Action::Undo);
    assert_eq!(drawings(&mut b).remove(0).groups[0].solid, flat.groups[0].solid);
    b.app.make(Action::Redo);
    // Flat again.
    b.app.sheet_view().unwrap().reveal_object(0);
    b.paint();
    let c = b.app.sheet_view().unwrap().object_box(0).unwrap();
    b.click(c[0] + c[2] / 2., c[1] + c[3] / 2.);
    act(&mut b, Act::Open(Open::Chart));
    assert_eq!((dialog(&b).text(TILT).to_string(), dialog(&b).text(PERSPECTIVE).to_string()), ("35".into(), "20".into()));
    act(&mut b, Act::Toggle(SOLID));
    act(&mut b, Act::Accept);
    assert!(!drawings(&mut b)[0].is_solid());
}
/// What the ribbon does to the chosen chart is done at once, in one step and without the dialog.
#[test]
fn changed_from_the_ribbon() {
    use super::quick::OfChart;
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.paint();
    act(&mut b, Act::Open(Open::NewChart));
    act(&mut b, Act::Accept);
    b.paint();
    let Some(View::Word(v)) = b.app.view() else { panic!() };
    let c = v.to_screen(0, v.pages[0].objects[0].bbox);
    b.click(c[0] + c[2] / 2., c[1] + 40.);
    let first = doc_chart(&mut b).unwrap().0;
    let now = |b: &mut Bench, o: OfChart| {
        b.app.of_chart(o);
        assert!(b.app.dialog.is_none(), "{o:?}: {:?}", b.app.dialog.as_ref().and_then(|d| d.note.clone()));
        b.paint();
        doc_chart(b).unwrap().0
    };
    assert_eq!(preset::kind_of(&now(&mut b, OfChart::Kind(preset::BARS as u8))), preset::BARS);
    assert_eq!(now(&mut b, OfChart::Legend(0)).legend, None);
    let grid = first.y.grid;
    assert_eq!(now(&mut b, OfChart::Gridlines).y.grid, !grid);
    assert!(now(&mut b, OfChart::Labels).series().all(|s| s.labels.value));
    let turned = now(&mut b, OfChart::Swap);
    assert_ne!(turned.series().count(), first.series().count());
    // A style and a palette, each one step; choosing again what it has is none.
    use ooxml::chart::looks;
    let dark = now(&mut b, OfChart::Style(7));
    assert!(looks::style(7, &dark.colors).is_on(&dark));
    let grey = now(&mut b, OfChart::Palette(10));
    assert_eq!((looks::palette_of(&grey), grey.area), (Some(10), dark.area));
    let d = b.app.chart_dress().unwrap();
    assert_eq!((d.style, d.palette), (Some(7), Some(10)));
    assert_eq!(now(&mut b, OfChart::Palette(10)), grey);
    b.app.make(Action::Undo);
    b.paint();
    assert_eq!(doc_chart(&mut b).unwrap().0, dark);
    b.app.make(Action::Redo);
    b.paint();
    // Its lists, with what it has marked.
    for o in [OfChart::Kinds, OfChart::Elements, OfChart::Styles, OfChart::Palettes] {
        b.app.of_chart(o);
        let Some(bar::List::Options(v)) = b.app.menu.take().map(|m| m.what) else { panic!("{o:?}") };
        assert!(v.iter().any(|c| c.text.starts_with("✓ ")), "{o:?}");
    }
}

/// The cell that is chosen when the data are shown is clicked, and a number typed: it is that number, not
/// it after the one there was. A double click is for writing in the middle.
#[test]
fn a_click_on_the_chosen_cell_does_not_open_it() {
    let mut b = Bench::new();
    b.app.make(Action::NewDocument);
    b.app.dialog_action(Act::Open(Open::NewChart));
    act(&mut b, Act::Choose(TAB, 1));
    b.app.dialog_action(Act::Grid(CELLS, GridOp::At(1, 1)));
    b.paint();
    let f = Action::TextField(FieldId::Dialog(CELLS));
    let q = b.app.areas.iter().find(|a| a.1 == f).unwrap().0;
    let (x, y) = (q[0] + q[2] - 4., q[1] + q[3] / 2.);
    let typed = |b: &mut Bench, t: &str| {
        for c in t.chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
        b.app.dialog.as_ref().unwrap().text(CELLS).to_string()
    };
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x, y);
    assert_eq!(typed(&mut b, "33"), "33");
    // Now it is being written in, and the cursor goes where it is clicked.
    b.app.press(q[0] + 1., y, Mods::default(), 1);
    b.app.release(q[0] + 1., y);
    assert_eq!(typed(&mut b, "1"), "133");
    b.app.dialog_action(Act::Grid(CELLS, GridOp::At(1, 1)));
    b.paint();
    for n in 1..=2 {
        b.app.press(x, y, Mods::default(), n);
        b.app.release(x, y);
    }
    assert_eq!(typed(&mut b, "7"), "1337");
}

/// A table copied from a sheet, pasted where the cursor is on opening, is the data of a new chart: nothing
/// of the sample stays, neither rows nor series. Numbers alone go where they are pasted.
#[test]
fn a_pasted_table_is_the_data_of_a_new_chart() {
    for (t, want) in [
        ("Mes\tVentas\tGasto\nEne\t1200,5\t300\nFeb\t10\t20\n", vec![("Ventas", 2, Some(1200.5)), ("Gasto", 2, Some(300.))]),
        ("7\t8\n9\t10\n", vec![("Serie 1", 4, Some(7.)), ("Serie 2", 4, Some(8.)), ("Serie 3", 4, Some(2.))]),
    ] {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.dialog_action(Act::Open(Open::NewChart));
        act(&mut b, Act::Choose(TAB, 1));
        b.app.dialog_action(Act::Grid(CELLS, GridOp::At(1, 1)));
        b.app.paste_dialog(t);
        b.paint();
        act(&mut b, Act::Accept);
        let g = doc_chart(&mut b).unwrap().0;
        let got: Vec<_> = g.series().map(|s| (s.name.as_str(), s.values.len(), s.values[0])).collect();
        assert_eq!(got, want);
    }
}
