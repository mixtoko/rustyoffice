//! UI tests of page headers, page breaks and the other data tools.
use super::data::DataAction;
use super::data_tools::Tool;
use super::dialog::Act;
use super::tests::Bench;
use super::*;

fn tool(b: &mut Bench, t: Tool) {
    b.app.make(Action::Data(DataAction::Tool(t)));
    b.paint();
}
fn sheet(b: &mut Bench) -> std::sync::Arc<::spreadsheet::Sheet> {
    b.app.sheet_view().unwrap().sheet().unwrap()
}
fn dialog(b: &mut Bench, a: Act) {
    b.app.dialog_action(a);
    b.paint();
}
fn set(b: &mut Bench, id: u8, s: &str) {
    b.app.dialog.as_mut().unwrap().set(id, s);
}

#[test]
fn three_zone_header_dialog() {
    let mut b = Bench::table();
    let before = sheet(&mut b).print.clone();
    b.app.open_header_footer(true);
    b.paint();
    // The cursor is in the middle of the footer: a field goes there.
    set(&mut b, 5, "Pág. ");
    b.app.dialog.as_mut().unwrap().fields.get_mut(&5).unwrap().set(6, false);
    b.paint();
    dialog(&mut b, Act::Button(10));
    set(&mut b, 1, "I&D");
    // Its own first page.
    dialog(&mut b, Act::Toggle(7));
    set(&mut b, 2, "Portada");
    dialog(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let p = sheet(&mut b).print.clone();
    assert_eq!((p.header.as_str(), p.footer.as_str()), ("&LI&&D", "&CPág. &P"));
    assert_eq!(p.first, Some(("&CPortada".into(), String::new())));
    assert_eq!(p.even, None);
    b.key(Key::Char('z'), true);
    assert_eq!(sheet(&mut b).print, before);
}

#[test]
fn page_breaks_are_dragged() {
    let mut b = Bench::table();
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(20, 1, "x".into())])).unwrap();
    b.app.edit(|e, v| e.page_break(&mut v.workbook, 0, true, 10, true)).unwrap();
    tool(&mut b, Tool::BreakView);
    let at = |b: &mut Bench, f: u32| {
        let c = b.app.sheet_view().unwrap().bbox(::spreadsheet::Range::single(f, 0));
        (c[0] + 20., c[1] + 0.5)
    };
    let drag = |b: &mut Bench, from: (f32, f32), to: (f32, f32)| {
        b.app.move_to(from.0, from.1);
        b.app.press(from.0, from.1, Mods::default(), 1);
        b.app.move_to(to.0, to.1);
        b.paint();
        b.app.release(to.0, to.1);
        b.paint();
    };
    let (p, q) = (at(&mut b, 10), at(&mut b, 14));
    assert_eq!(b.app.sheet_view().unwrap().break_at(p.0, p.1), Some((true, 10)));
    drag(&mut b, p, q);
    assert_eq!(sheet(&mut b).print.breaks.0, [14]);
    // Over the header it goes away, and one step brings it back.
    let q = at(&mut b, 14);
    let top = at(&mut b, 0).1 - 10.;
    drag(&mut b, q, (q.0, top));
    assert!(sheet(&mut b).print.breaks.0.is_empty());
    b.key(Key::Char('z'), true);
    assert_eq!(sheet(&mut b).print.breaks.0, [14]);
    // Without the view there is nothing to grab.
    tool(&mut b, Tool::BreakView);
    assert_eq!(b.app.sheet_view().unwrap().break_at(q.0, q.1), None);
}

fn write(b: &mut Bench, v: &[(u32, u32, &str)]) {
    b.app.edit(|e, w| e.write(&mut w.workbook, 0, v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect())).unwrap();
}
fn seen(b: &mut Bench, f: u32, c: u32) -> String {
    let v = b.app.sheet_view().unwrap();
    v.workbook.visible(&v.workbook.sheets[v.idx], f, c)
}
fn choose(b: &mut Bench, r: &str) {
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read(r).unwrap());
    b.paint();
}

#[test]
fn arrows_of_formulas() {
    let mut b = Bench::table();
    write(&mut b, &[(10, 0, "2"), (10, 1, "=A11*2"), (10, 2, "=B11+A11"), (11, 0, "=1/0"), (11, 1, "=A12+1")]);
    choose(&mut b, "C11");
    let n = |b: &mut Bench| b.app.sheet_view().unwrap().overlay.arrows.len();
    tool(&mut b, Tool::Trace(true));
    assert_eq!(n(&mut b), 2);
    tool(&mut b, Tool::Trace(true));
    assert_eq!(n(&mut b), 3);
    tool(&mut b, Tool::Trace(true));
    assert_eq!(n(&mut b), 3);
    tool(&mut b, Tool::ClearTraces);
    choose(&mut b, "A11");
    tool(&mut b, Tool::Trace(false));
    assert_eq!(n(&mut b), 2);
    tool(&mut b, Tool::ClearTraces);
    // The error of B12 starts in A12.
    choose(&mut b, "B12");
    tool(&mut b, Tool::TraceError);
    let a = b.app.sheet_view().unwrap().overlay.arrows.clone();
    assert_eq!(a.len(), 1);
    assert!(a[0].1.error && a[0].1.from.a1() == "A12");
    tool(&mut b, Tool::Errors);
    dialog(&mut b, Act::Choose(1, 1));
    assert_eq!(b.app.sheet_view().unwrap().selection().unwrap().1, (11, 1));
}

#[test]
fn shapes_and_sparklines() {
    let mut b = Bench::table();
    choose(&mut b, "D6");
    tool(&mut b, Tool::Shape(3));
    b.key(Key::Enter, false);
    tool(&mut b, Tool::EditShape);
    set(&mut b, 1, "Hola");
    dialog(&mut b, Act::Color(3, Some(0x00AA00)));
    dialog(&mut b, Act::Accept);
    let shape = |b: &mut Bench| match &sheet(b).objects[0].content {
        ::spreadsheet::Content::Shape(s) => (**s).clone(),
        x => panic!("{x:?}"),
    };
    let s = shape(&mut b);
    assert_eq!((s.text.as_str(), s.fill), ("Hola", Some(0x00AA00)));
    // One step for each thing.
    b.key(Key::Char('z'), true);
    assert_eq!(shape(&mut b).text, "");
    b.key(Key::Char('z'), true);
    assert!(sheet(&mut b).objects.is_empty());

    write(&mut b, &[(0, 0, "1"), (0, 1, "3"), (0, 2, "2")]);
    choose(&mut b, "A1:C1");
    tool(&mut b, Tool::Sparklines(false));
    dialog(&mut b, Act::Choose(3, 1));
    dialog(&mut b, Act::Color(6, Some(0xFF0000)));
    dialog(&mut b, Act::Accept);
    assert!(b.app.dialog.is_none());
    let h = sheet(&mut b);
    let m = h.sparkline(0, 3).expect("the sparkline");
    assert_eq!((m.data.a1(), m.group.class, m.group.height), ("A1:C1".into(), ::spreadsheet::sparklines::Class::Column, Some(0xFF0000)));
    choose(&mut b, "D1");
    tool(&mut b, Tool::RemoveSparklines);
    assert!(sheet(&mut b).sparklines.is_empty());
}

#[test]
fn color_and_advanced_filters() {
    let mut b = Bench::table();
    b.app.edit(|e, w| e.style(&mut w.workbook, 0, ::spreadsheet::Range::read("A3").unwrap(), &|_, _| vec![::spreadsheet::Restyle::Fill(Some(0xFFFF00))])).unwrap();
    choose(&mut b, "A1");
    b.app.make(Action::Filter);
    b.app.make(Action::FilterMenu(0));
    b.paint();
    b.action(Action::Data(DataAction::Tool(Tool::FilterColor(0, true, Some(0xFFFF00)))));
    let shown = |b: &mut Bench| {
        let h = sheet(b);
        (0..h.used.0).filter(|f| h.height.size(*f) > 0.).collect::<Vec<u32>>()
    };
    assert_eq!(shown(&mut b), [0, 2]);
    b.key(Key::Char('z'), true);
    let all = shown(&mut b);
    assert!(all.len() > 3);
    let title = seen(&mut b, 0, 0);
    let value = seen(&mut b, 2, 0);
    write(&mut b, &[(0, 6, &title), (1, 6, &value)]);
    tool(&mut b, Tool::AdvancedFilter);
    set(&mut b, 2, "G1:G2");
    dialog(&mut b, Act::Accept);
    let note = b.app.dialog.as_ref().map(|d| (d.note.clone(), d.fields[&1].text.clone()));
    assert_eq!(note, None);
    assert!(shown(&mut b).contains(&2) && shown(&mut b).len() < all.len());
    tool(&mut b, Tool::AllRows);
    assert_eq!(shown(&mut b).len(), all.len());
}

/// Accepts the dialog and checks that it had nothing to complain about.
fn accept(b: &mut Bench) {
    dialog(b, Act::Accept);
    let note = b.app.dialog.as_ref().map(|d| d.note.clone());
    assert_eq!(note, None);
}
fn number(b: &mut Bench, f: u32, c: u32) -> f64 {
    seen(b, f, c).replace(',', ".").parse().unwrap()
}

#[test]
fn solver_dialog() {
    let mut b = Bench::table();
    write(&mut b, &[(20, 0, "0"), (20, 1, "0"), (20, 2, "=3*A21+5*B21"), (21, 0, "=A21"), (22, 0, "=2*B21"), (23, 0, "=3*A21+2*B21")]);
    choose(&mut b, "C21");
    tool(&mut b, Tool::Solver);
    set(&mut b, 4, "A21:B21");
    set(&mut b, 5, "A22 <= 4\nA23 <= 12\nA24 ? 18");
    dialog(&mut b, Act::Accept);
    assert!(b.app.dialog.as_ref().unwrap().note.as_ref().unwrap().contains("A24 ? 18"));
    set(&mut b, 5, "A22 <= 4\nA23 <= 12\nA24 <= 18");
    dialog(&mut b, Act::Accept);
    // It works on its own; the dialog on top says so.
    assert!(b.app.dialog.as_ref().unwrap().fields.is_empty() && b.app.is_loading());
    b.wait();
    assert!(b.app.dialog.is_none());
    assert_eq!((number(&mut b, 20, 0), number(&mut b, 20, 2)), (2., 36.));
    b.key(Key::Char('z'), true);
    assert_eq!(number(&mut b, 20, 2), 0.);
}

#[test]
fn solver_cancelled_or_late() {
    let mut b = Bench::table();
    write(&mut b, &[(20, 0, "0"), (20, 1, "0"), (20, 2, "=3*A21+5*B21")]);
    choose(&mut b, "C21");
    let open = |b: &mut Bench| {
        tool(b, Tool::Solver);
        set(b, 4, "A21:B21");
        set(b, 5, "A21:B21 <= 4");
        dialog(b, Act::Accept);
    };
    open(&mut b);
    dialog(&mut b, Act::Cancel);
    // Back to the model as it was; the result, when it comes, is ignored.
    assert!(!b.app.is_loading());
    assert_eq!(b.app.dialog.as_ref().unwrap().fields[&5].text, "A21:B21 <= 4");
    b.wait_for(|e| matches!(e, Event::Solver(_, dialog::solving::Message::Done(..))));
    assert_eq!(number(&mut b, 20, 2), 0.);
    b.app.dialog = None;
    // The sheet changes meanwhile.
    open(&mut b);
    write(&mut b, &[(25, 0, "1")]);
    b.wait();
    let note = b.app.dialog.as_ref().unwrap().note.clone().unwrap();
    assert!(note.starts_with("La hoja ha cambiado"), "{note}");
    assert_eq!(number(&mut b, 20, 2), 0.);
    // Without a solution, the reason goes to the model.
    set(&mut b, 5, "A21 <= 4\nA21 >= 5");
    dialog(&mut b, Act::Accept);
    b.wait();
    assert!(b.app.dialog.as_ref().unwrap().note.as_ref().unwrap().contains("condiciones"));
}

#[test]
fn scenarios_and_data_table_dialogs() {
    let mut b = Bench::table();
    write(&mut b, &[(20, 0, "2"), (20, 1, "=A21*10"), (20, 5, "=A21*10"), (21, 4, "5"), (22, 4, "6")]);
    choose(&mut b, "A21");
    tool(&mut b, Tool::Scenarios);
    set(&mut b, 5, "Bajo");
    dialog(&mut b, Act::Button(9));
    write(&mut b, &[(20, 0, "7")]);
    set(&mut b, 5, "Alto");
    dialog(&mut b, Act::Button(9));
    assert_eq!(sheet(&mut b).scenarios.len(), 2);
    // The first one, back in its cell.
    dialog(&mut b, Act::Choose(1, 0));
    assert_eq!(b.app.dialog.as_ref().unwrap().fields[&5].text, "Bajo");
    dialog(&mut b, Act::Button(2));
    assert_eq!(number(&mut b, 20, 1), 20.);
    set(&mut b, 8, "B21");
    let home = b.app.sheet_view().unwrap().idx;
    dialog(&mut b, Act::Button(4));
    assert_eq!(seen(&mut b, 1, 3), "Alto");
    assert_eq!(number(&mut b, 5, 3), 70.);
    b.app.dialog = None;
    b.app.sheet_view().unwrap().go_to_sheet(home);
    choose(&mut b, "E21:F23");
    tool(&mut b, Tool::DataTable);
    set(&mut b, 3, "A21");
    accept(&mut b);
    assert_eq!((number(&mut b, 21, 5), number(&mut b, 22, 5)), (50., 60.));
    choose(&mut b, "F22");
    tool(&mut b, Tool::DataTable);
    dialog(&mut b, Act::Button(4));
    assert!(sheet(&mut b).data_tables.is_empty());
}

#[test]
fn custom_views_from_their_dialog() {
    let mut b = Bench::table();
    write(&mut b, &[(0, 0, "Mes"), (1, 0, "ene"), (2, 0, "feb"), (30, 3, "9")]);
    let hidden = |b: &mut Bench| (0..6).filter(|f| sheet(b).height.size(*f) == 0.).collect::<Vec<_>>();
    tool(&mut b, Tool::CustomViews);
    set(&mut b, 4, "Todo");
    dialog(&mut b, Act::Button(6));
    b.app.dialog = None;
    b.app.edit(|e, v| e.show_rows(&mut v.workbook, 0, true, &[(2, 3)], false)).unwrap();
    choose(&mut b, "B2:C5");
    b.app.sheet_view().unwrap().set_zoom(1.5);
    tool(&mut b, Tool::CustomViews);
    set(&mut b, 4, "Breve");
    dialog(&mut b, Act::Button(6));
    // The first one, and what it did not say stays.
    dialog(&mut b, Act::Choose(1, 0));
    assert_eq!(b.app.dialog.as_ref().unwrap().fields[&4].text, "Todo");
    dialog(&mut b, Act::Button(2));
    // What it shows is under the dialog, which goes away.
    assert!(b.app.dialog.is_none());
    assert_eq!(hidden(&mut b), []);
    assert_ne!(b.app.sheet_view().unwrap().zoom(), 1.5);
    choose(&mut b, "A1");
    tool(&mut b, Tool::CustomViews);
    dialog(&mut b, Act::Choose(1, 1));
    dialog(&mut b, Act::Button(2));
    assert_eq!(hidden(&mut b), [2, 3]);
    let v = b.app.sheet_view().unwrap();
    assert_eq!((v.zoom(), v.looks()[0].selected), (1.5, ::spreadsheet::Range { f0: 1, c0: 1, f1: 4, c1: 2 }));
    tool(&mut b, Tool::CustomViews);
    dialog(&mut b, Act::Button(3));
    dialog(&mut b, Act::Button(3));
    dialog(&mut b, Act::Button(3));
    assert!(b.app.dialog.as_ref().unwrap().note.is_some(), "there are no more");
}

fn typed(b: &mut Bench, s: &str) {
    for c in s.chars() {
        b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
    }
}
fn enter(b: &mut Bench) {
    b.key(Key::Enter, false);
    b.paint();
}

/// Enter keeps the view whose name is written, shows the one of the list and, with neither, closes.
#[test]
fn enter_and_double_click_in_the_custom_views() {
    let mut b = Bench::table();
    write(&mut b, &[(0, 0, "Mes"), (1, 0, "ene"), (2, 0, "feb"), (30, 3, "9")]);
    let views = |b: &mut Bench| b.app.tabs[b.app.current].editor.as_mut().unwrap().custom_views().into_iter().map(|v| v.name).collect::<Vec<_>>();
    let hidden = |b: &mut Bench| sheet(b).height.size(2) == 0.;
    let button = |b: &Bench, id: u8| b.app.areas.iter().any(|z| z.1 == Action::Dialog(Act::Button(id)));
    tool(&mut b, Tool::CustomViews);
    // Nothing to show or to remove yet.
    assert!(!button(&b, 2) && !button(&b, 3) && button(&b, 6));
    typed(&mut b, "Todo");
    enter(&mut b);
    assert_eq!(views(&mut b), ["Todo"]);
    assert!(b.app.dialog.as_ref().is_some_and(|d| d.focus == 4 && d.text(4).is_empty()));
    assert!(button(&b, 2) && button(&b, 3));
    // Without a name there is nothing to keep.
    enter(&mut b);
    assert!(b.app.dialog.is_none());
    b.app.edit(|e, v| e.show_rows(&mut v.workbook, 0, true, &[(2, 3)], false)).unwrap();
    tool(&mut b, Tool::CustomViews);
    typed(&mut b, "Breve");
    enter(&mut b);
    // On the list, Enter shows it and the dialog closes: the sheet is under it.
    dialog(&mut b, Act::Choose(1, 0));
    enter(&mut b);
    assert!(!hidden(&mut b) && b.app.dialog.is_none());
    tool(&mut b, Tool::CustomViews);
    // A double click, too.
    let at = b.app.areas.iter().find(|z| z.1 == Action::Dialog(Act::Choose(1, 1))).unwrap().0;
    for times in [1, 2] {
        assert!(!hidden(&mut b));
        b.app.press(at[0] + 9., at[1] + 9., Mods::default(), times);
        b.app.release(at[0] + 9., at[1] + 9.);
        b.paint();
    }
    assert!(hidden(&mut b));
    // The arrows from the name bring the one of the list: Enter shows it, and does not save over it.
    b.app.dialog = None;
    tool(&mut b, Tool::CustomViews);
    typed(&mut b, "x");
    b.key(Key::Down, false);
    b.key(Key::Up, false);
    b.paint();
    assert_eq!(b.app.dialog.as_ref().unwrap().text(4), "Todo");
    enter(&mut b);
    assert!(!hidden(&mut b));
    assert_eq!(views(&mut b), ["Todo", "Breve"]);
}

#[test]
fn enter_keeps_the_scenario_that_is_written() {
    let mut b = Bench::table();
    write(&mut b, &[(20, 0, "2")]);
    choose(&mut b, "A21");
    tool(&mut b, Tool::Scenarios);
    typed(&mut b, "Bajo");
    enter(&mut b);
    assert_eq!(sheet(&mut b).scenarios.len(), 1);
    write(&mut b, &[(20, 0, "7")]);
    dialog(&mut b, Act::Choose(1, 0));
    enter(&mut b);
    assert_eq!(number(&mut b, 20, 0), 2.);
    // As it was chosen, there is nothing to keep.
    b.app.dialog.as_mut().unwrap().focus = 5;
    enter(&mut b);
    assert!(b.app.dialog.is_none());
}

#[test]
fn consolidate_analysis_and_look() {
    let mut b = Bench::table();
    write(&mut b, &[(20, 0, "x"), (20, 1, "y"), (21, 0, "1"), (21, 1, "2"), (22, 0, "2"), (22, 1, "4"), (23, 0, "3"), (23, 1, "7")]);
    choose(&mut b, "A21:B24");
    tool(&mut b, Tool::Consolidate);
    let text = b.app.dialog.as_ref().unwrap().fields[&1].text.clone();
    set(&mut b, 1, &format!("{text}{text}"));
    dialog(&mut b, Act::Toggle(4));
    set(&mut b, 6, "F21");
    accept(&mut b);
    assert_eq!((seen(&mut b, 20, 5), number(&mut b, 23, 6)), ("x".to_string(), 14.));
    choose(&mut b, "A21:B24");
    tool(&mut b, Tool::Autoformat);
    accept(&mut b);
    let v = b.app.sheet_view().unwrap();
    assert_eq!(v.workbook.styles.style(v.workbook.sheets[v.idx].style(20, 0)).fill, Some(0x3A6EA5));
    tool(&mut b, Tool::Analysis);
    dialog(&mut b, Act::Choose(1, 2));
    accept(&mut b);
    assert_eq!(seen(&mut b, 0, 1), "y");
    b.key(Key::Char('z'), true);
    // The keyboard: what a formula reads.
    write(&mut b, &[(30, 0, "=A22")]);
    choose(&mut b, "A31");
    b.app.key(Key::F9, Mods { shift: true, ..Default::default() }, None);
    assert_eq!(b.app.sheet_view().unwrap().overlay.arrows.len(), 1);
}

/// A forecast from its dialog, and the groups that its formulas ask for.
#[test]
fn forecast_and_automatic_outline() {
    let mut b = Bench::table();
    let v: Vec<(u32, u32, String)> = (0..8).flat_map(|f| [(f, 5, format!("{}", 2001 + f)), (f, 6, format!("{}", 10 + f * 3))]).collect();
    write(&mut b, &v.iter().map(|x| (x.0, x.1, x.2.as_str())).collect::<Vec<_>>());
    write(&mut b, &[(8, 6, "=G1+G2+G3+G4+G5+G6+G7+G8")]);
    b.app.make(Action::Data(DataAction::AutoOutline));
    b.paint();
    assert_eq!(sheet(&mut b).outline.rows.level(3), 1);
    choose(&mut b, "F1:G8");
    tool(&mut b, Tool::Forecast);
    b.paint();
    set(&mut b, 3, "0");
    dialog(&mut b, Act::Accept);
    assert!(b.app.dialog.is_some());
    set(&mut b, 3, "2");
    accept(&mut b);
    assert!(b.app.dialog.is_none());
    b.paint();
    assert_eq!((number(&mut b, 9, 0), sheet(&mut b).objects.len()), (2009., 1));
    assert!((number(&mut b, 10, 2) - 37.).abs() < 1.);
    b.key(Key::Char('z'), true);
    assert_eq!(number(&mut b, 0, 5), 2001.);
}

/// The picture of a header: put, sized, seen on the page and taken out.
#[test]
fn header_picture() {
    let dir = testdir::TempDir::new("header-picture");
    let png = render::image_write::png(&[90; 40 * 20 * 3], 40, 20, image::ExtendedColorType::Rgb8).unwrap();
    std::fs::write(dir.join("logo.png"), &png).unwrap();
    let mut b = Bench::table();
    b.app.open_sheet_header(false);
    b.paint();
    let Some(WindowCommand::Image(id)) = b.app.make(Action::Dialog(Act::Button(16))) else { panic!("asks for a picture") };
    b.app.handle_event(Event::Image(id, dir.join("logo.png")));
    b.paint();
    assert!(sheet(&mut b).objects.is_empty());
    assert_eq!(b.app.dialog.as_ref().unwrap().text(2), "&[Imagen]");
    // Width of the centre of the header; the height goes with it.
    set(&mut b, 32, "2");
    dialog(&mut b, Act::Accept);
    let h = sheet(&mut b);
    let x = h.print.logos.get(1).unwrap().clone();
    assert!((x.size.0 - 56.7).abs() < 0.1 && (x.size.1 - 28.35).abs() < 0.1, "{:?}", x.size);
    assert_eq!(h.print.header, "&C&G");
    let l = b.app.sheet_view().unwrap().workbook.clone();
    let pages = crate::sheet_view::pages::SheetPages::new(l, true, &[0], "x", &std::sync::atomic::AtomicBool::new(false), None);
    let page = layout::PageList::page(&pages, 0).unwrap().into_owned();
    let at = page.commands.iter().find_map(|c| if let render::Command::Image { x, y, w, .. } = c { Some((*x, *y, *w)) } else { None }).unwrap();
    assert!((at.0 + at.2 / 2. - page.width / 2.).abs() < 0.1 && (at.1 - h.print.margin[4]).abs() < 0.1, "{at:?}");
    // Without its mark there is no picture.
    b.app.open_sheet_header(false);
    b.paint();
    set(&mut b, 2, "");
    dialog(&mut b, Act::Accept);
    assert!(sheet(&mut b).print.logos.list.is_empty());
    b.key(Key::Char('z'), true);
    assert_eq!(sheet(&mut b).print.logos.list.len(), 1);
}
/// It asks before it writes over something, and only then.
#[test]
fn text_to_columns_asks_only_if_something_is_lost() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    for (a, t) in [("A1", "Ana;Ruiz"), ("A2", "Eva;Gil"), ("C1", "far")] {
        b.a(a);
        b.type_chars(t);
        b.key(Key::Enter, false);
    }
    let split = |b: &mut Bench| {
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A1:A2").unwrap());
        b.action(Action::Dialog(dialog::Act::Open(dialog::Open::Columns)));
        b.key(Key::Enter, false);
    };
    let shown = |b: &Bench, f, c| {
        let Some(View::Sheet(v)) = b.app.view() else { panic!("no sheet") };
        v.workbook.visible(&v.workbook.sheets[0], f, c)
    };
    split(&mut b);
    assert!(b.app.prompt.is_none() && b.app.dialog.is_none());
    assert_eq!((shown(&b, 0, 0), shown(&b, 1, 1), shown(&b, 0, 2)), ("Ana".into(), "Gil".into(), "far".into()));
    b.app.key(Key::Char('z'), Mods { ctrl: true, ..Default::default() }, None);
    b.a("B2");
    b.type_chars("kept");
    b.key(Key::Enter, false);
    split(&mut b);
    assert!(b.app.prompt.is_some() && b.app.dialog.is_some());
    b.key(Key::Esc, false);
    // The dialog is still there, to choose something else.
    assert!(b.app.prompt.is_none() && b.app.dialog.is_some());
    assert_eq!((shown(&b, 0, 0), shown(&b, 1, 1)), ("Ana;Ruiz".into(), "kept".into()));
    b.key(Key::Enter, false);
    b.key(Key::Enter, false);
    assert!(b.app.prompt.is_none() && b.app.dialog.is_none());
    assert_eq!((shown(&b, 0, 0), shown(&b, 1, 1)), ("Ana".into(), "Gil".into()));
}
/// What separates the texts is proposed, with a title or without it.
#[test]
fn text_to_columns_proposes_the_separator() {
    let cases: [(&[&str], &[bool; 4], &str); 8] = [
        (&["Ana Ruiz", "Luis Gil"], &[false, false, false, true], ""),
        (&["Name", "Ana Ruiz", "Luis Gil"], &[false, false, false, true], ""),
        (&["Full name", "Ruiz, Ana", "Gil, Luis"], &[false, false, true, false], ""),
        (&["a, b;c", "d;e"], &[false, true, false, false], ""),
        (&["a b|c", "d, e|f"], &[false; 4], "|"),
        (&["a b\tc", "d;e\tf"], &[true, false, false, false], ""),
        // Decimals.
        (&["10,5 €", "7,25 €"], &[false, false, false, true], ""),
        (&["alone"], &[false, true, false, false], ""),
    ];
    for (texts, boxes, other) in cases {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.wait();
        // As texts: an amount typed in would be a number.
        let cells = texts.iter().enumerate().map(|(k, t)| (k as u32, 0, format!("'{t}"))).collect();
        b.app.edit(|e, v| e.write(&mut v.workbook, 0, cells));
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range { f0: 0, f1: texts.len() as u32 - 1, c0: 0, c1: 0 });
        b.action(Action::Dialog(dialog::Act::Open(dialog::Open::Columns)));
        let d = b.app.dialog.as_ref().unwrap();
        let on: Vec<bool> = d.content().rows(d).iter().flatten().filter_map(|c| match c { dialog::Control::Checkbox { id: 10..=13, on, .. } => Some(*on), _ => None }).collect();
        assert_eq!((on.as_slice(), d.text(1)), (boxes.as_slice(), other), "{texts:?}");
    }
}
/// Cut by their place, with the mouse and with the keyboard.
#[test]
fn text_of_a_fixed_width() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.paste("Ana  0012 3\nEva  7    4\n");
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A1:A2").unwrap());
    b.action(Action::Dialog(dialog::Act::Open(dialog::Open::Columns)));
    b.action(Action::Dialog(dialog::Act::Choose(0, 1)));
    b.paint();
    let places = |b: &Bench| b.app.dialog.as_ref().unwrap().text(2).to_string();
    assert_eq!(places(&b), "5; 10");
    let c = b.app.dialog.as_ref().unwrap().place_of(30).unwrap();
    let at = |k: f32| (c[0] + 4. + k * 8., c[1] + 40.);
    let click = |b: &mut Bench, from: f32, to: f32, times: u32| {
        b.app.press(at(from).0, at(from).1, Mods::default(), times);
        b.app.move_to(at(to).0, at(to).1);
        b.app.release(at(to).0, at(to).1);
        b.paint();
    };
    click(&mut b, 2., 3., 1);
    assert_eq!(places(&b), "3; 5; 10");
    click(&mut b, 10., 9., 1);
    assert_eq!(places(&b), "3; 5; 9");
    click(&mut b, 3., 3., 1);
    click(&mut b, 3., 3., 2);
    assert_eq!(places(&b), "5; 9");
    // The caret is where the last one was.
    b.key(Key::Right, false);
    b.key(Key::Char(' '), false);
    // There is another one there: it does not go over it.
    b.app.key(Key::Right, Mods { shift: true, ..Default::default() }, None);
    b.key(Key::Right, true);
    b.key(Key::Delete, false);
    assert_eq!(places(&b), "4; 9");
    if let Some(d) = &mut b.app.dialog {
        d.focus = 2;
        d.set(2, "");
    }
    b.type_chars("5 10");
    b.paint();
    b.key(Key::Enter, false);
    let Some(View::Sheet(v)) = b.app.view() else { panic!("no sheet") };
    let shown = |f, c| v.workbook.visible(&v.workbook.sheets[0], f, c);
    assert!(b.app.dialog.is_none());
    assert_eq!([shown(0, 0), shown(0, 1), shown(0, 2), shown(1, 1), shown(1, 2)], ["Ana", "0012", "3", "7", "4"]);
}
/// What is not seen does not count, rows or columns.
#[test]
fn the_summary_leaves_hidden_columns_out() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.paste("1\t10\t100\n2\t20\t200\n");
    let r = ::spreadsheet::Range::read("A1:C2").unwrap();
    let sum = |b: &mut Bench| {
        let v = b.app.sheet_view().unwrap();
        v.choose(r);
        v.summary(1 << 5 | 1 << 1).unwrap()
    };
    assert_eq!(sum(&mut b), "Recuento: 6    Suma: 333");
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("B1").unwrap());
    b.app.make(Action::Hide(false, true));
    assert_eq!(sum(&mut b), "Recuento: 4    Suma: 303");
}
/// Its arguments are still seen while the cells of another sheet are pointed at.
#[test]
fn help_of_a_function_from_another_sheet() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    b.app.make(Action::NewSheet);
    b.app.sheet_view().unwrap().go_to_sheet(0);
    b.type_chars("=SUMA(");
    let help = |b: &mut Bench| {
        let (mut o, t) = (vec![], b.app.theme());
        b.app.paint_over_sheet(&mut o, t);
        o.iter().filter(|c| matches!(c, render::Command::Text { color, .. } if *color == t.accent)).count()
    };
    let here = help(&mut b);
    b.app.make(Action::Sheet(1));
    assert!(b.app.tabs[0].cell.is_some() && b.app.sheet_view().unwrap().idx == 1);
    assert!(here > 0 && help(&mut b) >= here);
}
/// As in Excel, and of the whole table around the cursor.
#[test]
fn alt_f1_makes_a_chart() {
    let mut b = Bench::new();
    b.app.new_workbook();
    b.wait();
    for (a, t) in [("A1", "Mes"), ("B1", "Ventas"), ("A2", "Enero"), ("B2", "10"), ("A3", "Marzo"), ("B3", "25")] {
        b.a(a);
        b.type_chars(t);
        b.key(Key::Enter, false);
    }
    b.a("A2");
    b.app.key(Key::F1, Mods { alt: true, ..Default::default() }, None);
    let v = b.app.sheet_view().unwrap();
    assert_eq!(v.workbook.sheets[0].objects.len(), 1);
}
