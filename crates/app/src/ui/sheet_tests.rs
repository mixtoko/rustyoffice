use super::tests::Bench;
use super::*;

impl Bench {
    pub(super) fn write(&mut self, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            self.app.key(Key::Char(c.to_lowercase().next().unwrap()), Mods::default(), Some(&t));
        }
        self.paint();
    }
    fn enter(&mut self, s: &str) {
        self.write(s);
        self.key(Key::Enter, false);
    }
    fn sheet(&self) -> &SheetView {
        let Some(View::Sheet(v)) = self.app.view() else { panic!("no es una hoja") };
        v
    }
    fn value(&self, a1: &str) -> String {
        let (f, c) = ::spreadsheet::cell_ref(a1).unwrap();
        let v = self.sheet();
        v.workbook.visible(&v.sheet().unwrap(), f, c)
    }
    fn center(&self, a1: &str) -> (f32, f32) {
        let c = self.sheet().bbox(::spreadsheet::Range::read(a1).unwrap());
        (c[0] + c[2] / 2., c[1] + c[3] / 2.)
    }
    fn drag(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.paint();
        self.app.move_to(a.0, a.1);
        self.app.press(a.0, a.1, Mods::default(), 1);
        self.app.move_to(b.0, b.1);
        self.app.release(b.0, b.1);
        self.paint();
    }
    pub(super) fn go_to(&mut self, a1: &str) {
        let (x, y) = self.center(a1);
        self.click(x, y);
    }
    fn note(&self) -> String {
        self.app.tabs[self.app.current].note.clone().unwrap_or_default()
    }
    fn with_data() -> Bench {
        let mut b = Bench::new();
        b.action(Action::New);
        for s in ["10", "20", "30,5"] {
            b.enter(s);
        }
        b
    }
}

#[test]
fn types_calculates_and_undoes() {
    let mut b = Bench::with_data();
    assert!(b.app.title().starts_with('•'));
    // Pointing with the mouse and with the arrows.
    b.go_to("C1");
    b.write("=su");
    b.key(Key::Tab, false);
    let (p, q) = (b.center("A1"), b.center("A3"));
    b.drag(p, q);
    b.write(")+");
    b.key(Key::Left, false);
    b.key(Key::Left, false);
    assert_eq!(b.app.tabs[0].cell.as_ref().unwrap().field.text, "=SUMA(A1:A3)+A1");
    b.key(Key::F4, false);
    b.key(Key::Enter, false);
    assert_eq!(b.value("C1"), "70,5");
    b.go_to("A1");
    b.enter("1");
    assert_eq!(b.value("C1"), "52,5");
    b.key(Key::Char('z'), true);
    assert_eq!((b.value("A1"), b.value("C1")), ("10".into(), "70,5".into()));
    b.key(Key::Char('y'), true);
    assert_eq!(b.value("C1"), "52,5");
    // A bad formula stays open so it can be fixed.
    b.go_to("D1");
    b.enter("=SUMA(");
    b.go_to("E5");
    assert!(b.app.is_editing());
    assert!(!b.note().is_empty());
    b.key(Key::Esc, false);
    assert!(!b.app.is_editing() && b.value("D1").is_empty());
    // Esc changes nothing; F2 edits what is there.
    b.go_to("A3");
    b.key(Key::F2, false);
    b.key(Key::Backspace, false);
    b.key(Key::Backspace, false);
    b.key(Key::Enter, false);
    assert_eq!(b.value("A3"), "30");
    b.go_to("A3");
    b.key(Key::Delete, false);
    assert_eq!(b.value("A3"), "");
}
#[test]
fn copies_pastes_fills_and_fits() {
    let mut b = Bench::with_data();
    b.go_to("B1");
    b.enter("=A1*2");
    b.go_to("B1");
    let Some(WindowCommand::Copy(s)) = b.key(Key::Char('c'), true) else { panic!() };
    assert_eq!(b.sheet().marks.len(), 1);
    b.go_to("B2");
    assert_eq!(b.key(Key::Char('v'), true), Some(WindowCommand::Paste));
    b.app.paste(&s);
    assert_eq!(b.value("B2"), "40");
    // Double click on the handle: as far as the data next to it goes.
    b.go_to("B2");
    let c = b.sheet().bbox(::spreadsheet::Range::read("B2").unwrap());
    b.paint();
    b.app.press(c[0] + c[2], c[1] + c[3], Mods::default(), 2);
    b.app.release(c[0] + c[2], c[1] + c[3]);
    assert_eq!(b.value("B3"), "61");
    // Dragging a series.
    let (p, q) = (b.center("A1"), b.center("A2"));
    b.drag(p, q);
    let c = b.sheet().bbox(::spreadsheet::Range::read("A1:A2").unwrap());
    let q = b.center("A5");
    b.drag((c[0] + c[2], c[1] + c[3]), q);
    assert_eq!((b.value("A3"), b.value("A5")), ("30".into(), "50".into()));
    // Cut and paste from outside.
    b.go_to("A1");
    b.key(Key::Char('x'), true);
    b.go_to("D1");
    b.app.paste("10");
    assert_eq!((b.value("A1"), b.value("D1"), b.value("B1")), ("".into(), "10".into(), "20".into()));
    b.go_to("F1");
    b.app.paste("uno\t1,5\r\ndos\t2");
    assert_eq!((b.value("F2"), b.value("G1")), ("dos".into(), "1,5".into()));
    // Column width from the header.
    let c = b.sheet().bbox(::spreadsheet::Range::read("A1").unwrap());
    let y = c[1] - 5.;
    b.drag((c[0] + c[2], y), (c[0] + c[2] + 50., y));
    let d = b.sheet().bbox(::spreadsheet::Range::read("A1").unwrap());
    assert!((d[2] - c[2] - 50.).abs() < 2., "{c:?} {d:?}");
}
#[test]
fn format_menus_and_sheets() {
    let mut b = Bench::with_data();
    b.go_to("A1");
    b.action(Action::Bold);
    b.action(Action::Format(3));
    assert_eq!(b.value("A1"), "10,00 €");
    assert!(b.app.appearance().unwrap().bold);
    b.action(Action::MenuColor(true));
    b.action(Action::Color(true, Some(0xFFFF00)));
    assert!(b.app.menu.is_none());
    assert_eq!(b.app.appearance().unwrap().fill, Some(0xFFFF00));
    b.action(Action::FormatMenu);
    b.key(Key::Down, false);
    b.key(Key::Enter, false);
    assert_eq!(b.value("A1"), "10");
    b.action(Action::BordersMenu);
    b.action(Action::Borders(0));
    // Right-click menu: insert a row.
    let (x, y) = b.center("A2");
    b.paint();
    b.app.right_click(x, y);
    b.action(Action::Rows(1));
    assert_eq!((b.value("A2"), b.value("A3")), ("".into(), "20".into()));
    // AutoSum below the data.
    b.go_to("A5");
    b.action(Action::Sum);
    b.key(Key::Enter, false);
    assert_eq!(b.value("A5"), "50,5");
    // Sheets.
    b.action(Action::NewSheet);
    assert_eq!(b.sheet().idx, 1);
    b.app.make(Action::RenameSheet(1));
    b.enter("Otra hoja");
    assert_eq!(b.sheet().workbook.sheets[1].name, "Otra hoja");
    b.go_to("A1");
    b.write("=");
    b.action(Action::Sheet(0));
    b.go_to("A1");
    assert_eq!(b.app.tabs[0].cell.as_ref().unwrap().field.text, "=Hoja1!A1");
    b.key(Key::Enter, false);
    assert_eq!((b.sheet().idx, b.value("A1")), (1, "10".into()));
    b.app.make(Action::RemoveSheet(0));
    assert_eq!((b.sheet().idx, b.sheet().workbook.sheets.len()), (0, 1));
    b.key(Key::Char('z'), true);
    assert_eq!(b.sheet().workbook.sheets.len(), 2);
}
#[test]
fn finds_and_replaces() {
    let mut b = Bench::new();
    b.action(Action::New);
    for s in ["Gato negro", "perro", "el gato", "=\"gato\"&1"] {
        b.enter(s);
    }
    b.key(Key::Char('h'), true);
    b.write("gato");
    assert_eq!(b.sheet().matches.len(), 3);
    b.key(Key::Tab, false);
    b.write("pez");
    b.action(Action::Replace(false));
    b.action(Action::Replace(true));
    assert_eq!((b.value("A1"), b.value("A3"), b.value("A4")), ("pez negro".into(), "el pez".into(), "pez1".into()));
    b.key(Key::Esc, false);
    assert!(b.app.query.is_none());
    b.key(Key::Char('z'), true);
    assert_eq!(b.value("A3"), "el gato");
}
#[test]
fn saves_asks_and_loses_nothing() {
    let dir = testdir::TempDir::new("sheet-save");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("libro.xlsx");
    let mut b = Bench::with_data();
    let id = b.app.tabs[0].id;
    assert!(matches!(b.key(Key::Char('s'), true), Some(WindowCommand::SaveAs { .. })));
    // A name without an extension gets it added.
    b.app.handle_event(Event::Save(id, Some(dir.join("libro"))));
    assert!(path.exists() && !b.app.tabs[0].is_modified(), "{}", b.note());
    assert_eq!(b.app.title(), "libro.xlsx — RustyOffice");
    b.app.check();
    assert!(!b.app.is_loading(), "lo guardado por la propia aplicación no se relee");
    // Closing with changes asks first.
    b.go_to("A1");
    b.write("99");
    assert_eq!(b.key(Key::Char('w'), true), None);
    assert!(b.app.prompt.is_some());
    b.key(Key::Esc, false);
    assert_eq!((b.app.tabs.len(), b.value("A1")), (1, "99".into()));
    // If it changes outside, there is a warning before overwriting it.
    std::thread::sleep(std::time::Duration::from_millis(20));
    let other = std::fs::read(&path).unwrap();
    std::fs::write(&path, [&other[..], b" "].concat()).unwrap();
    b.app.check();
    assert!(!b.app.is_loading() && b.note().contains("cambiado"));
    b.key(Key::F5, false);
    assert!(!b.app.is_loading() && b.app.prompt.take().is_some(), "asks before losing the changes");
    b.key(Key::Char('s'), true);
    assert!(b.app.prompt.as_ref().unwrap().text.contains("Otro programa"));
    b.paint();
    b.action(Action::Overwrite);
    assert!(!b.app.tabs[0].is_modified());
    let l = Workbook::open(&path, &mut |_| {}).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 0, 0), "99");
    // Quit saving.
    b.go_to("B1");
    b.enter("fin");
    assert_eq!(b.app.quit(), None);
    b.paint();
    assert_eq!(b.action(Action::SaveThen(After::Quit)), Some(WindowCommand::Quit));
    let l = Workbook::open(&path, &mut |_| {}).unwrap();
    assert_eq!(l.visible(&l.sheets[0], 0, 1), "fin");
    // Quit without saving.
    b.app.new_workbook();
    b.enter("x");
    assert_eq!(b.app.quit(), None);
    b.paint();
    assert_eq!(b.action(Action::DontSave(After::Quit)), Some(WindowCommand::Quit));
    std::fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn csv_is_saved_and_converted() {
    let dir = testdir::TempDir::new("sheet-csv");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.csv");
    std::fs::write(&path, "nombre;n\nana;0012\n").unwrap();
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    b.go_to("A2");
    b.enter("eva");
    b.key(Key::Char('s'), true);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "nombre;n\neva;0012\n");
    let id = b.app.tabs[0].id;
    b.app.handle_event(Event::Save(id, Some(dir.join("a.xlsx"))));
    assert_eq!(b.app.tabs[0].title, "a.xlsx");
    assert_eq!(b.value("B2"), "0012");
    b.app.handle_event(Event::Save(id, Some(dir.join("b.csv"))));
    assert_eq!(std::fs::read_to_string(dir.join("b.csv")).unwrap(), "\u{feff}nombre;n\r\neva;0012\r\n");
    std::fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn single_column_filter() {
    let mut b = Bench::new();
    b.action(Action::New);
    for s in ["tipo", "rojo", "azul", "rojo", "verde"] {
        b.enter(s);
    }
    b.go_to("A3");
    let vis = |b: &Bench| { let v = b.sheet(); (0..5).filter(|f| v.workbook.sheets[0].height.size(*f) > 0.).collect::<Vec<u32>>() };
    b.app.key(Key::Char('l'), Mods { ctrl: true, shift: true, ..Default::default() }, None);
    b.action(Action::FilterMenu(0));
    b.action(Action::FilterMark(Some(1)));
    b.action(Action::FilterAccept);
    assert_eq!(vis(&b), [0, 2, 4]);
    // Typing in the search box and accepting keeps only what was found.
    b.action(Action::FilterMenu(0));
    b.action(Action::FilterMark(None));
    for c in "ver".chars() {
        b.key(Key::Char(c), false);
    }
    b.key(Key::Enter, false);
    assert_eq!(vis(&b), [0, 4]);
    b.app.key(Key::Char('l'), Mods { ctrl: true, shift: true, ..Default::default() }, None);
    assert_eq!(vis(&b).len(), 5);
}
#[test]
fn a_formula_goes_on_in_another_sheet_with_the_keyboard() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.enter("5");
    b.app.make(Action::NewSheet);
    b.go_to("C1");
    b.key(Key::Char('='), false);
    b.key(Key::PageUp, true);
    assert_eq!(b.sheet().idx, 0);
    b.key(Key::Down, false);
    b.key(Key::Up, false);
    b.key(Key::Enter, false);
    let v = b.sheet();
    assert_eq!((v.idx, v.sheet().unwrap().formula(0, 2).as_deref()), (1, Some("Hoja1!C1")));
}
#[test]
fn dates_have_an_average_and_no_sum() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.enter("1/3/2026");
    b.enter("3/3/2026");
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range { f0: 0, c0: 0, f1: 1, c1: 0 });
    let s = b.sheet().summary(crate::ui::habits::USUAL_SUMS).unwrap();
    assert!(s.contains("2026") && !s.contains("Suma") && !s.contains("461"), "{s}");
}
#[test]
fn sorting_one_column_asks() {
    let mut b = Bench::new();
    b.action(Action::New);
    for (c, v) in [("A1", ["nombre", "b", "a"]), ("B1", ["nota", "1", "2"])] {
        b.go_to(c);
        v.iter().for_each(|s| b.enter(s));
    }
    let ab = |b: &Bench| ["A1", "B1", "A2", "B2", "A3", "B3"].map(|c| b.value(c)).join(" ");
    let before = ab(&b);
    let choose = |b: &mut Bench| {
        b.go_to("A1");
        if let Some(v) = b.app.sheet_view() {
            v.choose(::spreadsheet::Range { f0: 0, c0: 0, f1: 2, c1: 0 });
        }
    };
    choose(&mut b);
    b.app.make(Action::Sort(false));
    assert!(b.app.prompt.is_some());
    b.key(Key::Esc, false);
    assert_eq!(ab(&b), before);
    b.app.make(Action::Sort(false));
    b.key(Key::Enter, false);
    assert_eq!(ab(&b), "nombre nota a 2 b 1");
    // The other buttons, with the keyboard alone. Escaping forgets where it was.
    b.key(Key::Char('z'), true);
    assert_eq!(ab(&b), before);
    choose(&mut b);
    b.app.make(Action::Sort(false));
    b.key(Key::Tab, false);
    b.key(Key::Esc, false);
    b.app.make(Action::Sort(false));
    assert_eq!(b.app.prompt_button(), None);
    b.key(Key::Right, false);
    assert_eq!(b.app.prompt_button(), Some(1));
    b.key(Key::Enter, false);
    assert_eq!(ab(&b), "a nota b 1 nombre 2");
}
#[test]
fn chart_is_created_moved_and_removed() {
    let mut b = Bench::new();
    b.action(Action::New);
    for (c, v) in [("A1", ["mes", "ene", "feb"]), ("B1", ["luz", "3", "5"])] {
        b.go_to(c);
        v.iter().for_each(|s| b.enter(s));
    }
    b.go_to("B2");
    b.app.make(Action::ChartMenu);
    b.paint();
    b.action(Action::Chart(0));
    let bbox = |b: &mut Bench| {
        let h = b.app.sheet_view().unwrap().sheet().unwrap();
        h.objects.first().map(|o| ::spreadsheet::objects::bbox(&h, &o.anchor).map(|x| x.round()))
    };
    let a = bbox(&mut b).unwrap();
    let v = b.app.sheet_view().unwrap();
    assert_eq!(v.selected, Some(0));
    let c = v.object_box(0).unwrap();
    let (x, y) = (c[0] + 60., c[1] + 60.);
    b.app.press(x, y, Mods::default(), 1);
    b.app.move_to(x + 40., y + 30.);
    b.app.release(x + 40., y + 30.);
    assert_eq!(bbox(&mut b).unwrap(), [a[0] + 40., a[1] + 30., a[2], a[3]]);
    b.paint();
    // Dragging the corner resizes it.
    let (x, y) = (c[0] + c[2] + 40., c[1] + c[3] + 30.);
    b.app.press(x, y, Mods::default(), 1);
    b.app.release(x - 100., y - 50.);
    assert_eq!(bbox(&mut b).unwrap(), [a[0] + 40., a[1] + 30., a[2] - 100., a[3] - 50.]);
    b.key(Key::Right, false);
    assert_eq!(bbox(&mut b).unwrap()[0], a[0] + 48.);
    b.key(Key::Delete, false);
    assert!(bbox(&mut b).is_none());
    assert_eq!(b.value("B2"), "3");
    b.app.make(Action::Undo);
    assert!(bbox(&mut b).is_some());
}
#[test]
fn help_while_typing_formulas() {
    let mut b = Bench::with_data();
    b.go_to("C1");
    let text = |b: &Bench| b.app.tabs[0].cell.as_ref().map(|c| c.field.text.clone()).unwrap_or_default();
    // The arrows choose in the list and Enter completes.
    b.write("=bus");
    assert_eq!(b.app.suggested()[..2], ["BUSCARV", "BUSCARX"]);
    b.key(Key::Down, false);
    b.key(Key::Enter, false);
    assert_eq!(text(&b), "=BUSCARX(");
    assert!(b.app.suggested().is_empty());
    // Esc closes the list without leaving the cell, and it comes back when typing continues.
    b.write("10;a1:a3;a1:a3;0)+su");
    b.key(Key::Esc, false);
    assert!(b.app.is_editing() && b.app.suggested().is_empty());
    b.write("m");
    assert_eq!(b.app.suggested()[0], "SUMA");
    b.key(Key::Tab, false);
    b.write("a1;");
    assert_eq!(text(&b), "=BUSCARX(10;a1:a3;a1:a3;0)+SUMA(a1;");
    b.paint();
    b.write("a2)");
    b.key(Key::Enter, false);
    assert_eq!(b.value("C1"), "40");
}

#[test]
fn right_to_left_sheet_puts_column_a_on_the_right() {
    let mut b = Bench::with_data();
    let body = b.sheet().body();
    let (x, y) = b.center("A1");
    assert!(x < body[0] + body[2] / 2.);
    b.app.make(super::calc_cells::order(super::calc_cells::CellsOp::RightToLeft));
    b.paint();
    assert!(b.sheet().rtl());
    // A1 is now seen on the right: a click there chooses it, and one on the left does not.
    let seen = b.sheet().seen(b.sheet().bbox(::spreadsheet::Range::read("A1").unwrap()));
    assert!(seen[0] > body[0] + body[2] / 2., "{seen:?} {body:?}");
    b.click(seen[0] + seen[2] / 2., y);
    assert_eq!(b.sheet().selection().unwrap().0, ::spreadsheet::Range::read("A1").unwrap());
    b.click(x, y);
    assert_ne!(b.sheet().selection().unwrap().0, ::spreadsheet::Range::read("A1").unwrap());
    // And back.
    b.app.make(super::calc_cells::order(super::calc_cells::CellsOp::RightToLeft));
    assert!(!b.sheet().rtl());
}

#[test]
fn right_to_left_sheet_arrows_menu_and_paper() {
    let mut b = Bench::with_data();
    b.app.make(super::calc_cells::order(super::calc_cells::CellsOp::RightToLeft));
    b.paint();
    let at = |b: &Bench, a1: &str| {
        let r = b.sheet().seen(b.sheet().bbox(::spreadsheet::Range::read(a1).unwrap()));
        (r[0] + r[2] / 2., r[1] + r[3] / 2.)
    };
    let cell = |b: &Bench| b.sheet().selection().unwrap().0;
    let (x, y) = at(&b, "B2");
    b.click(x, y);
    // The arrows go where they point: the next column is on the left.
    b.key(Key::Left, false);
    assert_eq!(cell(&b), ::spreadsheet::Range::read("C2").unwrap());
    b.key(Key::Right, false);
    b.key(Key::Right, false);
    assert_eq!(cell(&b), ::spreadsheet::Range::read("A2").unwrap());
    // The right button chooses the cell that is seen there.
    let (x, y) = at(&b, "C3");
    b.app.right_click(x, y);
    assert_eq!(cell(&b), ::spreadsheet::Range::read("C3").unwrap());
    b.app.menu = None;
    // On paper, column A is against the right margin.
    let book = b.sheet().workbook.clone();
    let m = book.sheets[0].print.margin;
    let (pages, ..) = SheetView::pages_with(book, false, &[0], "", &mut b.app.fonts, &Default::default(), None);
    let x = pages[0].commands.iter().find_map(|c| if let Command::Text { x, .. } = c { Some(*x) } else { None }).unwrap();
    let right = pages[0].width - m[1];
    assert!(x < right && x > right - 60., "{x} {right}");
}

/// A CSV with amounts and dates is a list like any other: totals, sorting with its titles, formulas and formats.
#[test]
fn csv_is_edited_as_a_workbook() {
    let dir = testdir::TempDir::new("sheet-csv-list");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("v.csv");
    let text = "fecha;unidades\n05/11/2026;10\n12/01/2026;9\n03/02/2026;1\n";
    std::fs::write(&path, text).unwrap();
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    b.go_to("C2");
    b.enter("=SUMA(B2:B4)");
    assert_eq!(b.value("C2"), "20");
    b.go_to("A3");
    b.action(Action::Bold);
    assert_eq!(b.note(), "");
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    assert!(!b.app.title().starts_with('\u{2022}'));
    b.go_to("B3");
    b.app.make(Action::Sort(false));
    let column = |b: &Bench, c: &str| (1..5).map(|f| b.value(&format!("{c}{f}"))).collect::<Vec<_>>().join(" ");
    assert_eq!(column(&b, "B"), "unidades 1 9 10");
    b.go_to("A3");
    b.app.make(Action::Sort(false));
    assert_eq!(column(&b, "A"), "fecha 12/01/2026 03/02/2026 05/11/2026");
    b.key(Key::Char('s'), true);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "fecha;unidades\n12/01/2026;9\n03/02/2026;1\n05/11/2026;10\n");
    assert_eq!(b.note(), "Guardado");
    // What a CSV does not keep is said when saving.
    b.go_to("C2");
    b.enter("=SUMA(B2:B4)");
    b.key(Key::Char('s'), true);
    assert!(b.app.prompt.as_ref().is_some_and(|p| p.detail.contains("valores") && p.buttons.len() == 4));
    assert!(!std::fs::read_to_string(&path).unwrap().contains("20\n"));
    b.key(Key::Esc, false);
    b.key(Key::Char('s'), true);
    let Some(WindowCommand::SaveAs { name, .. }) = b.app.reply(Action::SaveSheetAs("ods")) else { panic!("asks where") };
    assert_eq!(name, "v.ods");
    b.key(Key::Char('s'), true);
    b.app.reply(Action::KeepCsv);
    assert_eq!((b.note(), std::fs::read_to_string(&path).unwrap()), ("Guardado".into(), "fecha;unidades;\n12/01/2026;9;20\n03/02/2026;1;\n05/11/2026;10;\n".into()));
    // Only once, unless there is something else to lose.
    b.go_to("B2");
    b.enter("8");
    b.key(Key::Char('s'), true);
    assert!(b.app.prompt.is_none() && std::fs::read_to_string(&path).unwrap().contains("12/01/2026;8;19\n"));
    b.go_to("A1");
    b.action(Action::Bold);
    b.key(Key::Char('s'), true);
    assert!(b.app.prompt.is_some());
}
#[test]
fn enter_goes_back_to_where_the_row_began() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.go_to("B2");
    for s in ["Luz", "60"] {
        b.write(s);
        b.key(Key::Tab, false);
    }
    b.enter("x");
    b.write("Agua");
    b.key(Key::Enter, false);
    assert_eq!((b.value("D2"), b.value("B3")), ("x".into(), "Agua".into()));
    // Inside a chosen range, Enter goes round it.
    let (from, to) = (b.center("F1"), b.center("G2"));
    b.drag(from, to);
    for s in ["1", "2", "3", "4", "5"] {
        b.enter(s);
    }
    assert_eq!(["F1", "F2", "G1", "G2"].map(|a| b.value(a)), ["5", "2", "3", "4"]);
}
/// Going elsewhere ends it: coming back to the cell where it stopped begins another row.
#[test]
fn a_range_being_typed_is_over_when_another_cell_is_chosen() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.key(Key::Char('a'), true);
    b.enter("1");
    b.go_to("C7");
    b.go_to("A2");
    for s in ["2", "3"] {
        b.write(s);
        b.key(Key::Tab, false);
    }
    b.enter("4");
    assert_eq!(["A1", "A2", "B2", "C2"].map(|a| b.value(a)), ["1", "2", "3", "4"]);
    assert_eq!(b.sheet().selection().unwrap().1, (2, 0));
    // The same with the mouse.
    let (from, to) = (b.center("F1"), b.center("G2"));
    b.drag(from, to);
    b.enter("5");
    for a in ["C7", "F2"] {
        let at = b.center(a);
        b.click(at.0, at.1);
    }
    b.write("6");
    b.key(Key::Enter, false);
    assert_eq!(b.sheet().selection().unwrap().1, (2, 5));
}
#[test]
fn tab_and_enter_go_around_the_unlocked_cells() {
    let mut b = Bench::new();
    b.action(Action::New);
    for a in ["B2", "D2", "B5"] {
        b.go_to(a);
        b.app.stylize(&|_, _, _| vec![::spreadsheet::Restyle::Locked(false)]);
    }
    let v = b.app.sheet_view().unwrap();
    std::sync::Arc::make_mut(&mut v.workbook.sheets[0]).protected = true;
    b.go_to("B2");
    let keys = [(Key::Tab, false, (1, 3)), (Key::Tab, false, (4, 1)), (Key::Tab, false, (1, 1)), (Key::Tab, true, (4, 1)), (Key::Enter, false, (1, 3)), (Key::Enter, true, (4, 1))];
    for (i, (k, shift, to)) in keys.into_iter().enumerate() {
        b.write("7");
        b.app.key(k, Mods { shift, ..Default::default() }, None);
        assert_eq!(b.sheet().selection().unwrap().1, to, "{i}");
    }
}
#[test]
fn a_form_is_filled_in_row_by_row() {
    let mut b = Bench::new();
    b.action(Action::New);
    for a in ["B2", "C2", "E2", "B3", "C3", "E3", "A9"] {
        b.go_to(a);
        b.app.stylize(&|_, _, _| vec![::spreadsheet::Restyle::Locked(false)]);
    }
    std::sync::Arc::make_mut(&mut b.app.sheet_view().unwrap().workbook.sheets[0]).protected = true;
    b.go_to("B2");
    for (i, (k, to)) in [(Key::Tab, (1, 2)), (Key::Tab, (1, 4)), (Key::Enter, (2, 1)), (Key::Tab, (2, 2)), (Key::Tab, (2, 4)), (Key::Tab, (8, 0))].into_iter().enumerate() {
        b.write("7");
        b.app.key(k, Mods::default(), None);
        assert_eq!(b.sheet().selection().unwrap().1, to, "{i}");
    }
}
#[test]
fn a_format_that_does_not_fit_widens_its_column() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.enter("123456789");
    b.go_to("A1");
    b.action(Action::Format(3));
    let v = b.sheet();
    let h = v.sheet().unwrap();
    assert!(h.width.size(0) > h.width.size(1), "{}", b.value("A1"));
}
#[test]
fn filter_is_in_the_data_menu() {
    let mut b = Bench::with_data();
    let mut v = vec![];
    b.app.data_options(&mut v);
    assert!(v.iter().any(|c| c.order == Some(Action::Filter)));
}
/// Undoing goes where the order was given, not to the cells or the sheet that change.
#[test]
fn undoing_goes_back_to_the_cell_there_was() {
    let mut b = Bench::with_data();
    let now = |b: &Bench| (b.sheet().idx, b.sheet().selection().unwrap());
    b.go_to("B3");
    let was = now(&b);
    for a in [Action::Columns(1), Action::Rows(-1), Action::NewSheet, Action::Bold] {
        b.action(a);
        b.action(Action::Undo);
        assert_eq!(now(&b), was, "{a:?}");
    }
    b.enter("x");
    b.go_to("D9");
    b.action(Action::Undo);
    assert_eq!(now(&b), was);
}
/// Each workbook has its own places, and those of a sheet are found though others came and went.
#[test]
fn the_places_of_undo_are_of_their_workbook_and_sheet() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.go_to("B3");
    b.enter("one");
    b.action(Action::New);
    b.go_to("C5");
    b.enter("two");
    b.go_to("F9");
    let now = |b: &Bench| (b.sheet().workbook.sheets[b.sheet().idx].name.clone(), b.sheet().selection().unwrap().0);
    let cell = |f, c| ::spreadsheet::Range::single(f, c);
    b.app.choose(0);
    b.go_to("E7");
    b.app.choose(1);
    b.action(Action::Undo);
    assert_eq!(now(&b).1, cell(4, 2));
    b.app.choose(0);
    assert_eq!(now(&b).1, cell(6, 4), "the other workbook does not move");
    b.action(Action::Undo);
    assert_eq!((now(&b).1, b.value("B3").as_str()), (cell(2, 1), ""));
    // Of three sheets, something in the last one; then the first ones go or change places.
    b.action(Action::NewSheet);
    b.action(Action::NewSheet);
    b.go_to("D4");
    b.enter("x");
    let was = (now(&b).0, cell(3, 3));
    b.action(Action::Sheet(0));
    let first = now(&b).0;
    b.go_to("B2");
    b.app.make(Action::RemoveSheet(0));
    b.app.edit(|e, v| e.move_sheet(&mut v.workbook, 1, 0)).unwrap();
    b.action(Action::Undo);
    b.action(Action::Undo);
    assert_eq!(now(&b), (first, cell(1, 1)));
    b.action(Action::Undo);
    assert_eq!(now(&b), was);
}
#[test]
fn undoing_gives_a_widened_column_its_width_back() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.enter("123456789");
    b.go_to("A1");
    let width = |b: &Bench| b.sheet().sheet().unwrap().width.size(0);
    let before = width(&b);
    b.action(Action::Format(3));
    let wide = width(&b);
    assert!(wide > before);
    b.app.sheet_undo(false);
    assert_eq!((width(&b), b.value("A1").as_str()), (before, "123456789"));
    b.app.sheet_undo(true);
    assert_eq!(width(&b), wide);
    b.app.sheet_undo(false);
    b.app.sheet_undo(false);
    assert_eq!(b.value("A1"), "");
}
#[test]
fn filter_buttons_leave_titles_readable() {
    let mut b = Bench::new();
    b.action(Action::New);
    for t in ["Importe total facturado", "10", "20"] {
        b.enter(t);
    }
    b.go_to("A1");
    let width = |b: &Bench| b.sheet().sheet().unwrap().width.size(0);
    let before = width(&b);
    b.app.toggle_filter();
    b.paint();
    assert!(b.sheet().sheet().unwrap().filter.is_some() && width(&b) > before + 18.);
    b.app.sheet_undo(false);
    assert!(b.sheet().sheet().unwrap().filter.is_none() && width(&b) == before);
}

#[test]
fn sum_finds_what_to_add() {
    let mut b = Bench::new();
    b.action(Action::New);
    for t in ["Concepto\tBase\tTotal", "Silla\t10\t12", "Mesa\t20\t24"] {
        for x in t.split('\t') {
            b.write(x);
            b.key(Key::Tab, false);
        }
        b.key(Key::Enter, false);
    }
    // Over a blank row.
    b.go_to("B5");
    b.action(Action::Sum);
    b.key(Key::Enter, false);
    assert_eq!((b.value("B5"), b.app.tabs[0].cell.is_none()), ("30".into(), true));
    b.key(Key::Char('z'), true);
    let choose = |b: &mut Bench, r: &str| b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read(r).unwrap());
    // Several blank cells: each its own, and none where there is only text.
    choose(&mut b, "A4:C4");
    b.action(Action::Sum);
    assert_eq!((b.value("A4"), b.value("B4"), b.value("C4")), ("".into(), "30".into(), "36".into()));
    // The totals never go over something: here, under those there are.
    choose(&mut b, "A1:C3");
    b.action(Action::Sum);
    assert_eq!((b.value("B4"), b.value("B5"), b.value("C5")), ("30".into(), "30".into(), "36".into()));
    // With the last column blank the rows are added too, and the corner.
    b.key(Key::Char('z'), true);
    b.key(Key::Char('z'), true);
    choose(&mut b, "B2:D4");
    b.action(Action::Sum);
    assert_eq!(["B4", "C4", "D2", "D3", "D4"].map(|c| b.value(c)), ["30", "36", "22", "44", "66"]);
    b.key(Key::Char('z'), true);
    choose(&mut b, "B2:D2");
    b.action(Action::Sum);
    assert_eq!(["B4", "D2", "D3"].map(|c| b.value(c)), ["", "22", ""]);
}

/// Blank cells beside the numbers: each row adds its own, as each column does under them.
#[test]
fn sum_fills_a_blank_column() {
    let mut b = Bench::new();
    b.action(Action::New);
    for t in ["Item\tJan\tFeb\tMar", "Rent\t1\t2\t3", "Food\t\t5\t6", "\t\t\t", "Fuel\t7\t8\t9"] {
        for x in t.split('\t') {
            b.write(x);
            b.key(Key::Tab, false);
        }
        b.key(Key::Enter, false);
    }
    let sum = |b: &mut Bench, r: &str| {
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read(r).unwrap());
        b.action(Action::Sum);
        assert!(b.app.tabs[0].cell.is_none());
        let h = b.sheet().sheet().unwrap();
        let v: Vec<_> = h.in_range(::spreadsheet::Range::read("A1:I30").unwrap()).filter_map(|(f, x)| Some((format!("{}{}", ::spreadsheet::letters(x.col as u32), f + 1), h.formula(f, x.col as u32)?.to_string()))).collect();
        let v = v.iter().map(|x| format!("{}={}", x.0, x.1)).collect::<Vec<_>>().join(" ");
        if !v.is_empty() {
            b.key(Key::Char('z'), true);
        }
        v
    };
    // The one that begins with a blank adds the same columns.
    let rows = "E2=SUM(B2:D2) E3=SUM(B3:D3)";
    assert_eq!(sum(&mut b, "E2:E3"), rows);
    assert_eq!(sum(&mut b, "E1:E5"), format!("{rows} E5=SUM(B5:D5)"));
    // Several blank columns: only the first one. Under the numbers, the first row.
    assert_eq!(sum(&mut b, "E2:F3"), rows);
    assert_eq!(sum(&mut b, "B7:D8"), "B7=SUM(B5:B6) C7=SUM(C5:C6) D7=SUM(D5:D6)");
    assert_eq!(sum(&mut b, "E2:F2"), "E2=SUM(B2:D2)");
    // A blank column with nothing beside it adds what is over it.
    b.go_to("H10");
    b.enter("4");
    assert_eq!(sum(&mut b, "H11:H12"), "H11=SUM(H10)");
    // With nothing to add, it says so.
    b.app.tabs[0].note = None;
    assert_eq!(sum(&mut b, "J20:K22"), "");
    assert!(b.app.tabs[0].note.is_some());
}

/// A second block adds only what is its own, and what goes right under a subtotal adds the subtotals.
#[test]
fn sum_does_not_add_twice_what_a_subtotal_has() {
    let mut b = Bench::new();
    b.action(Action::New);
    for t in ["Ventas", "10", "20", "=SUM(A2:A3)", "1", "2"] {
        b.enter(t);
    }
    let sum = |b: &mut Bench, c: &str| {
        b.go_to(c);
        b.action(Action::Sum);
        b.key(Key::Enter, false);
        b.value(c)
    };
    assert_eq!(sum(&mut b, "A7"), "3");
    assert_eq!(sum(&mut b, "A8"), "33");
    // A total of its row is one more number of its column.
    b.go_to("C1");
    for t in ["1", "2", "=SUM(C1:D1)"] {
        b.write(t);
        b.key(Key::Tab, false);
    }
    b.go_to("C2");
    for t in ["4", "5", "=SUM(C2:D2)"] {
        b.write(t);
        b.key(Key::Tab, false);
    }
    assert_eq!((sum(&mut b, "E3"), sum(&mut b, "F1")), ("12".into(), "3".into()));
}

#[test]
fn merging_asks_what_stays() {
    let mut b = Bench::new();
    b.action(Action::New);
    for t in ["Recreo", "largo"] {
        b.enter(t);
    }
    let choose = |b: &mut Bench, r: &str| b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read(r).unwrap());
    choose(&mut b, "A1:B2");
    b.action(Action::Merge);
    assert!(b.app.prompt.is_some() && b.sheet().sheet().unwrap().merged.is_empty());
    b.app.make(Action::MergeNow(true));
    assert_eq!((b.value("A1"), b.sheet().sheet().unwrap().merged.len()), ("Recreo largo".into(), 1));
    // It is a single step to undo.
    b.app.prompt = None;
    b.key(Key::Char('z'), true);
    assert_eq!((b.value("A1"), b.value("A2"), b.sheet().sheet().unwrap().merged.len()), ("Recreo".into(), "largo".into(), 0));
    b.key(Key::Char('y'), true);
    assert_eq!((b.value("A1"), b.sheet().sheet().unwrap().merged.len()), ("Recreo largo".into(), 1));
    // Pressed again, it unmerges without asking.
    b.action(Action::Merge);
    assert!(b.app.prompt.is_none() && b.sheet().sheet().unwrap().merged.is_empty());
}

/// Rows, subtotals and merged cells in a CSV, from its first change on.
#[test]
fn a_csv_takes_rows_subtotals_and_merged_cells() {
    let dir = testdir::TempDir::new("sheet-csv-rows");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("v.csv");
    std::fs::write(&path, "zona;n\n\"Sur\";2\nEste; 7\n\"Sur\";+5,5\n").unwrap();
    let mut b = Bench::new();
    let open = |b: &mut Bench| {
        b.app.open(path.clone());
        b.wait();
    };
    open(&mut b);
    b.go_to("A3");
    b.app.make(Action::Rows(1));
    b.enter("Norte");
    b.key(Key::Char('s'), true);
    assert_eq!((b.note(), std::fs::read_to_string(&path).unwrap()), ("Guardado".into(), "zona;n\n\"Sur\";2\nNorte;\nEste; 7\n\"Sur\";+5,5\n".into()));
    b.go_to("A1");
    b.app.make(Action::Data(super::data::DataAction::Subtotals));
    b.key(Key::Enter, false);
    assert_eq!((b.value("A3"), b.value("B3"), b.value("B8")), ("Total Este".into(), "7".into(), "7,5".into()));
    b.key(Key::Char('z'), true);
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A1:B1").unwrap());
    b.app.make(Action::Merge);
    b.app.reply(Action::MergeNow(false));
    b.key(Key::Char('s'), true);
    assert!(b.app.prompt.as_ref().is_some_and(|p| p.detail.contains("combinadas")));
    b.app.reply(Action::KeepCsv);
    assert!(std::fs::read_to_string(&path).unwrap().starts_with("zona;\n\"Sur\";2\n"));
}
/// The file opens in the active cell, and not in the other end of what was selected: that of a whole
/// column is the last row of the sheet.
#[test]
fn a_book_saved_with_a_column_selected_opens_at_its_top() {
    for (of, at) in [("B1:B1048576", (0, 1)), ("A4:XFD4", (3, 0)), ("B2:C9", (1, 1))] {
        let mut b = Bench::new();
        b.app.new_workbook();
        b.paint();
        // The place is saved with something else.
        b.go_to("A9");
        b.enter("2");
        b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read(of).unwrap());
        let bytes = b.app.edit(|e, v| e.bytes(&v.workbook)).unwrap();
        let mut q = ooxml::Package::from_bytes(bytes).unwrap();
        let l = ::spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        assert_eq!(l.sheets[0].cursor, Some(at), "{of}");
    }
}

/// With a formula half written, a click on the tab of a sheet and Shift on that of another take the
/// reference from one to the other.
#[test]
fn pointing_at_several_sheets() {
    let tab = |b: &mut Bench, i: usize, shift: bool| {
        b.paint();
        let r = b.app.areas.iter().find(|z| z.1 == Action::Sheet(i)).unwrap().0;
        let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
        b.app.press(x, y, Mods { shift, ..Mods::default() }, 1);
        b.app.release(x, y);
        b.paint();
    };
    let mut b = Bench::with_data();
    b.action(Action::NewSheet);
    b.enter("5");
    b.action(Action::NewSheet);
    b.enter("7");
    b.action(Action::NewSheet);
    // The cell first and the sheets after, and the other way round.
    b.write("=SUMA(");
    tab(&mut b, 0, false);
    b.go_to("A1");
    tab(&mut b, 2, true);
    assert_eq!(b.app.tabs[0].cell.as_ref().unwrap().field.text, "=SUMA(Hoja1:Hoja3!A1");
    b.write("+");
    tab(&mut b, 1, false);
    b.go_to("A1");
    assert_eq!(b.app.tabs[0].cell.as_ref().unwrap().field.text, "=SUMA(Hoja1:Hoja3!A1+Hoja2!A1");
    b.key(Key::Esc, false);
    b.write("=SUMA(");
    tab(&mut b, 0, false);
    tab(&mut b, 2, true);
    b.go_to("A1");
    b.enter(")");
    assert_eq!((b.sheet().idx, b.sheet().grouped(), b.value("A1").as_str()), (3, 0, "22"));
    // What is typed after goes to one sheet only.
    b.enter("x");
    assert_eq!(b.value("A2"), "x");
    tab(&mut b, 0, false);
    assert_eq!(b.value("A2"), "20");
}

/// The titles went among the data when one of them was missing, or when they were chosen with the rest.
#[test]
fn sorting_leaves_the_titles_where_they_are() {
    let range = |a: &str| ::spreadsheet::Range::read(a).unwrap();
    let sheet = |t: &str| {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.paste(t);
        b.paint();
        b
    };
    let column = |b: &Bench, n: u32| (1..=n).map(|f| b.value(&format!("A{f}"))).collect::<Vec<_>>().join(" ");
    let mut b = sheet("Name\tUnits\t\nTea\t3\tnew\nCoffee\t5\t\nMilk\t4\t\n");
    b.go_to("A3");
    b.app.make(Action::Sort(false));
    assert_eq!(column(&b, 4), "Name Coffee Milk Tea");
    b.app.make(Action::Undo);
    assert_eq!(column(&b, 4), "Name Tea Coffee Milk");
    b.app.sheet_view().unwrap().choose(range("A1:C4"));
    b.app.make(Action::Sort(true));
    assert_eq!(column(&b, 4), "Name Tea Milk Coffee");
    b.app.sheet_view().unwrap().choose(range("A2:C4"));
    b.app.make(Action::Sort(false));
    assert_eq!(column(&b, 4), "Name Coffee Milk Tea");
    let q = b.app.tabs[0].bytes().unwrap();
    let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(q).unwrap(), &mut |_| {}).unwrap();
    assert_eq!((l.visible(&l.sheets[0], 0, 0), l.visible(&l.sheets[0], 1, 0)), ("Name".into(), "Coffee".into()));
    // Without titles, the first row goes to its place.
    let mut b = sheet("Tea\t3\t\nCoffee\t5\tnew\nMilk\t4\t\n");
    b.go_to("A2");
    b.app.make(Action::Sort(false));
    assert_eq!(column(&b, 3), "Coffee Milk Tea");
    // In a table, neither its titles nor its totals move, whatever is beside it.
    let mut b = sheet("Name\tKind\nTea\tb\nCoffee\ta\nMilk\tc\n");
    b.app.edit(|e, v| {
        e.create_table(&mut v.workbook, 0, range("A1:B4"), true, None)?;
        let x = ::spreadsheet::TableSettings { totals: true, ..::spreadsheet::TableSettings::of(&v.workbook.sheets[0].tables[0]) };
        e.set_table(&mut v.workbook, 0, 0, &x)
    });
    let last = b.value("A5");
    b.go_to("A3");
    b.app.make(Action::Sort(true));
    assert_eq!(column(&b, 5), format!("Name Tea Milk Coffee {last}"));
}

/// Of a CSV with more sheets now, it is said which one is saved, and that is the one, wherever it is.
#[test]
fn a_csv_with_more_sheets_says_which_one_is_saved() {
    let dir = testdir::TempDir::new("csv-which-sheet");
    let path = dir.join("v.csv");
    std::fs::write(&path, "a;b\n1;2\n").unwrap();
    let mut b = Bench::new();
    b.app.open(path.clone());
    b.wait();
    let detail = |b: &mut Bench| {
        b.key(Key::Char('s'), true);
        b.app.prompt.as_ref().map(|p| p.detail.clone()).unwrap_or_default()
    };
    b.enter("x");
    b.app.make(Action::Bold);
    assert!(!detail(&mut b).contains('\u{ab}'));
    b.key(Key::Esc, false);
    b.app.make(Action::RenameSheet(0));
    b.enter("Datos");
    b.action(Action::NewSheet);
    b.enter("other");
    assert_eq!(b.sheet().idx, 1);
    let said = "La hoja que se guarda es \u{ab}Datos\u{bb}.";
    let d = detail(&mut b);
    assert!(d.starts_with(said) && d.contains("solo guarda una hoja"), "{d}");
    b.key(Key::Esc, false);
    b.app.edit(|e, v| e.move_sheet(&mut v.workbook, 0, 1)).unwrap();
    let d = detail(&mut b);
    assert!(d.starts_with(said), "{d}");
    b.app.reply(Action::KeepCsv);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "x;b\n1;2\n");
}

/// A whole row selected at the end of the sheet: the million blank rows over it are not looked at for each column.
#[test]
fn a_sum_at_the_end_of_the_sheet_does_not_take_long() {
    let mut b = Bench::new();
    b.action(Action::New);
    b.enter("3");
    b.enter("4");
    let t = testdir::CpuTimer::start();
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("A1048575:XFC1048575").unwrap());
    b.app.make(Action::Sum);
    assert_eq!(b.value("A1048575"), "7");
    // Nor when there is something near it, or in the last column.
    b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(1_048_569, 2, "8".into())])).unwrap();
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("B1048573:XFC1048573").unwrap());
    b.app.make(Action::Sum);
    assert_eq!((b.value("C1048573"), b.value("D1048573")), ("8".into(), "".into()));
    b.app.sheet_view().unwrap().choose(::spreadsheet::Range::read("XFC2:XFC1048574").unwrap());
    b.app.make(Action::Sum);
    assert_eq!((b.value("XFC2"), b.value("XFC1048570"), b.value("XFC3")), ("4".into(), "8".into(), "".into()));
    assert!(t.elapsed().as_secs() < 5);
}

/// A sheet that changes places took the cursor, the scroll and the zoom of the one that was there.
#[test]
fn a_moved_sheet_keeps_its_cursor() {
    let mut b = Bench::with_data();
    b.app.edit(|e, v| e.add_sheet(&mut v.workbook, 0)).unwrap();
    let names = b.sheet().names();
    b.go_to("B3");
    b.app.sheet_view().unwrap().go_to_sheet(1);
    b.go_to("D7");
    dialog::data::place_sheet(&mut b.app, 1, 0, false).unwrap();
    let at = |b: &mut Bench| (b.sheet().names()[b.sheet().idx].clone(), b.app.active().unwrap().2);
    assert_eq!(at(&mut b), (names[1].clone(), (6, 3)));
    b.app.sheet_view().unwrap().go_to_sheet(1);
    assert_eq!(at(&mut b), (names[0].clone(), (2, 1)));
    // Undoing goes to the sheet that is moved back.
    b.action(Action::Undo);
    assert_eq!(at(&mut b), (names[1].clone(), (6, 3)));
    b.app.sheet_view().unwrap().go_to_sheet(0);
    assert_eq!(at(&mut b), (names[0].clone(), (2, 1)));
    // A new name changes nothing.
    b.app.edit(|e, v| e.rename(&mut v.workbook, 0, "Otro")).unwrap();
    assert_eq!(at(&mut b), ("Otro".into(), (2, 1)));
}
