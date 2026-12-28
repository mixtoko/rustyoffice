//! RustyCalc everyday tools that hook into the shared interface: the fx button of the
//! formula bar, the Function Wizard shortcut (Ctrl+F2) and AutoInput.
use super::dialog::{Open, Act};
use super::*;
use crate::sheet_view::Margin;
use ::spreadsheet::autoinput::{self, ColumnIndex};
use ::spreadsheet::Range;

/// Preference key of AutoInput ("0" turns it off).
const AUTOINPUT_KEY: &str = "entrada_automatica";

fn autoinput_preference() -> bool {
    crate::settings::current().value(AUTOINPUT_KEY) != Some("0")
}

/// Menu commands of these tools.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum CalcAct {
    ToggleAutoInput,
    /// Window > Split, or remove the split.
    Split,
    /// Cell styles: apply the one at that position of the style list, update the active
    /// cell's style from its format, delete it.
    ApplyStyle(u16),
    UpdateStyle,
    DeleteStyle,
    /// Ranges, sizes and filling: see `calc_cells`.
    Cells(super::calc_cells::CellsOp),
    /// Many cells at once, and what the view shows: see `calc_more`.
    More(super::calc_more::More),
    /// The button beside what was filled, and what it offers: see `fill_options`.
    Filled(Option<::spreadsheet::fill::Filled>),
    /// Tracked changes: see `calc_changes`.
    Changes(super::calc_changes::Op),
}

/// State of these tools that lives with the window.
#[derive(Default)]
pub(super) struct CalcState {
    /// AutoInput on; read from the preferences the first time.
    autoinput: Option<bool>,
    /// A row typed below a list goes on with its formats and formulas; read the first time too.
    pub extends: Option<bool>,
    /// The formula bar is on; read from the preferences the first time.
    pub formula_bar: std::cell::Cell<Option<bool>>,
    /// What is being typed is for many cells at once.
    pub filling: bool,
    /// Index of the column being typed: tab, sheet, column, row and editor version it is for.
    index: Option<((u64, usize, u32, u32, u64), ColumnIndex)>,
    /// Ctrl was held when the mouse was pressed: the fill handle copies instead of a series.
    pub press_ctrl: bool,
    /// What the fill handle has just filled.
    pub filled: Option<super::fill_options::Last>,
    /// The document that a circular formula was explained in: the next ones only say so.
    pub circular: Option<u64>,
    /// The press was with Ctrl on something already selected: if it is just a click, it no longer is.
    pub drop_place: bool,
    /// The mouse chooses objects, not cells.
    pub arrow: bool,
    /// The shape or the control that the next drag draws.
    pub drawing: Option<super::draw_over::Drawing>,
    /// Several objects copied, and how many times that was done.
    pub several: Option<super::objects::Several>,
    /// What was copied from the text of a shape.
    pub text_copy: Option<super::sheet_text::TextCopy>,
    pub copies: u32,
    /// The list of tracked changes, and the last one gone to.
    pub changes: Option<super::calc_changes::Panel>,
    pub change_here: Option<u32>,
    /// The cells watched from any sheet.
    pub watching: super::calc_audit::Watching,
}

impl CalcState {
    pub(super) fn forget_settings(&mut self) {
        self.autoinput = None;
        self.extends = None;
    }
}

/// Where the text of the formula bar starts: after the Name Box and the fx button.
pub(super) const FORMULA_X: f32 = 160.;

impl App {
    /// The fx button left of the formula bar. Returns where the text field starts.
    pub(super) fn paint_fx_button(&mut self, o: &mut Vec<Command>, y: f32, t: &Theme) -> f32 {
        let c = [130., y + 2., 26., FORMULA_HEIGHT - 4.];
        let over = inside(c, self.mouse.0, self.mouse.1);
        if over {
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            self.help = Some(("Asistente de funciones (Ctrl+F2)", c[0], c[1] + c[3]));
        }
        let face = self.fonts.find("Carlito", false, false);
        let shape = self.fonts.shape_text(&face, "fx");
        let w = shape.width * SIZE;
        o.push(Command::Text { x: c[0] + (c[2] - w) / 2., y: y + FORMULA_HEIGHT / 2. + face.x_height * SIZE * 0.55, size: SIZE, color: t.text, shape, rotation: 0. });
        self.areas.push((c, Action::Dialog(Act::Open(Open::FunctionWizard))));
        FORMULA_X
    }
    pub(super) fn calc_act(&mut self, a: CalcAct) {
        match a {
            CalcAct::ToggleAutoInput => self.toggle_autoinput(),
            CalcAct::Split => self.split_window(),
            CalcAct::Cells(a) => self.cells_op(a),
            CalcAct::More(a) => self.more_cells(a),
            CalcAct::Changes(o) => self.changes_op(o),
            CalcAct::Filled(None) => self.filled_menu(),
            CalcAct::Filled(Some(a)) => self.fill_again(a),
            CalcAct::ApplyStyle(_) | CalcAct::UpdateStyle | CalcAct::DeleteStyle => self.cell_style_act(a),
        }
    }
    /// «Split window» or «Remove split», for the menus.
    pub(super) fn split_menu_entry(&self) -> bar::Choice {
        let split = matches!(self.view(), Some(View::Sheet(v)) if v.is_split());
        bar::op(if split { "Quitar la división" } else { "Dividir ventana" }, "", Action::Dialog(Act::Calc(CalcAct::Split)))
    }
    /// What is frozen or split is not seen by pages. Whether they were in view.
    pub(super) fn leave_pages(&mut self) -> bool {
        let paged = self.sheet_view().is_some_and(|v| v.is_paged());
        if let Some(v) = self.sheet_view().filter(|_| paged) {
            v.set_paged(false);
        }
        paged
    }
    /// After what made them go.
    pub(super) fn tell_pages_left(&mut self, left: bool) {
        if left && self.sheet_view().is_some_and(|v| !v.is_paged()) {
            self.notify("El diseño de página no admite paneles inmovilizados ni la ventana dividida: se ha vuelto a la vista normal");
        }
    }
    pub(super) fn toggle_pages(&mut self) {
        let Some(v) = self.sheet_view() else { return };
        v.set_paged(!v.is_paged());
        if v.is_paged() && v.sheet().is_some_and(|h| h.frozen != (0, 0) || h.division != (0., 0.)) {
            self.notify("El diseño de página no admite paneles inmovilizados ni la ventana dividida: se verán al volver a la vista normal");
        }
    }
    /// The margins of the pages have no cells: with a double click, their header or their footer.
    pub(super) fn press_margin(&mut self, x: f32, y: f32, times: u32) -> bool {
        let Some(m) = self.sheet_view().and_then(|v| v.margin_at(x, y)) else { return false };
        if times == 2 && m != Margin::Side {
            self.open_header_footer(m == Margin::Footer);
        }
        true
    }
    /// Splits the window at the cell cursor, or removes the split.
    fn split_window(&mut self) {
        let left = self.leave_pages();
        let Some((sheet, ..)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        // One that there was could not be seen: it is there again.
        if !left || !v.is_split() {
            let d = if v.is_split() { (0., 0.) } else { v.split_here() };
            v.prepare_split(d);
            self.edit(|e, v| e.split(&mut v.workbook, sheet, d));
        }
        self.tell_pages_left(left);
    }
    /// The fill handle dropped with Ctrl.
    pub(super) fn fill_copy(&mut self, from: Range, to: Range) {
        let Some((sheet, ..)) = self.active() else { return };
        if from != to {
            let was = self.about_to_fill(from, to, true);
            self.edit_apart(super::apart::size(&to), move |e, l| e.fill_copy(l, sheet, from, to), move |app, _| {
                app.grow_columns(&[to]);
                if let Some(v) = app.sheet_view() {
                    v.choose(to);
                }
                app.has_filled(was);
            });
        }
    }
    /// A click on the sheet or on something over it: its pane is the one in use. What is being typed stays in its own.
    pub(super) fn press_sheet_pane(&mut self, a: Option<Action>, x: f32, y: f32) {
        let over = a.is_none() || super::objects::of_an_object(a);
        if !over || self.menu.is_some() || self.prompt.is_some() || self.dialog.is_some() || self.is_editing() || !inside(self.content, x, y) {
            return;
        }
        let x = self.sheet_x(x, y);
        if let Some(v) = self.sheet_view() {
            v.press_pane(x, y);
        }
    }
    /// A split bar dropped at (x, y).
    pub(super) fn release_split(&mut self, rows: bool, x: f32, y: f32) {
        let Some((sheet, ..)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let d = v.split_drag(rows, x, y);
        v.prepare_split(d);
        self.edit(|e, v| e.split(&mut v.workbook, sheet, d));
    }
    /// Entries of the Tools menu for sheets.
    pub(super) fn calc_tools_entries(&self, mark: &dyn Fn(bool, &str) -> String) -> Vec<bar::Choice> {
        if !matches!(self.view(), Some(View::Sheet(_))) {
            return vec![];
        }
        let on = self.calc.autoinput.unwrap_or_else(autoinput_preference);
        let split = matches!(self.view(), Some(View::Sheet(v)) if v.is_split());
        vec![
            rule(),
            bar::op(mark(on, "Entrada automática"), "", Action::Dialog(Act::Calc(CalcAct::ToggleAutoInput))),
            bar::op(mark(split, "Dividir ventana"), "", Action::Dialog(Act::Calc(CalcAct::Split))),
        ]
    }
    /// Whether what is typed now goes on with the list above it.
    pub(super) fn extends_lists(&mut self) -> bool {
        !self.calc.filling && *self.calc.extends.get_or_insert_with(|| crate::settings::extends_lists(&crate::settings::current()))
    }
    pub(super) fn autoinput_on(&mut self) -> bool {
        *self.calc.autoinput.get_or_insert_with(autoinput_preference)
    }
    /// Tools > AutoInput: switches it and keeps the choice in the preferences.
    pub(super) fn toggle_autoinput(&mut self) {
        let on = !self.autoinput_on();
        self.calc.autoinput = Some(on);
        self.calc.index = None;
        if let Err(e) = crate::settings::change(|a| a.set(AUTOINPUT_KEY, if on { "1" } else { "0" })) {
            self.notify(e);
        }
    }
    /// After a character typed in a cell: proposes the rest of a text of the same column,
    /// selected, so that typing on replaces it and Enter accepts it.
    pub(super) fn autoinput_after_key(&mut self, k: Key, text: Option<&str>) {
        if !matches!(k, Key::Char(_)) || text.is_none_or(|t| t.is_empty() || t.chars().any(char::is_control)) || !self.autoinput_on() {
            return;
        }
        let Some(p) = self.tabs.get(self.current) else { return };
        let (View::Sheet(v), Some(c), Some(e)) = (&p.view, &p.cell, &p.editor) else { return };
        let t = &c.field.text;
        let at_end = c.field.cur == t.len() && c.field.anchor == t.len();
        // Numbers, dates and amounts are never completed: no index is built while typing them.
        if !at_end || !t.chars().any(char::is_alphabetic) || t.starts_with(['=', '+', '-', '\'']) || t.contains('\n') {
            return;
        }
        let key = (p.id, c.sheet, c.pos.1, c.pos.0, e.version());
        if self.calc.index.as_ref().is_none_or(|x| x.0 != key) {
            let x = ColumnIndex::beside(&v.workbook, c.sheet, c.pos.1, c.pos.0);
            self.calc.index = Some((key, x));
        }
        let Some(full) = self.calc.index.as_ref().and_then(|x| x.1.complete(t)).and_then(|m| autoinput::extend(t, m)) else { return };
        self.follow_letters();
        let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) else { return };
        let typed = c.field.text.len();
        c.field.text = full;
        c.field.anchor = typed;
        c.field.cur = c.field.text.len();
        self.offered_in_cell();
    }
    /// An accepted proposal is the text of the column, with its capitals.
    pub(super) fn accept_autoinput(&mut self) {
        let (Some(x), Some(c)) = (&self.calc.index, self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut())) else { return };
        let t = &c.field;
        if t.anchor == 0 || t.anchor >= t.cur || t.cur != t.text.len() {
            return;
        }
        let typed = &t.text[..t.anchor];
        if let Some(m) = x.1.complete(typed).filter(|m| autoinput::extend(typed, m).as_ref() == Some(&t.text)).map(str::to_string) {
            c.field.text = m;
            (c.field.anchor, c.field.cur) = (c.field.text.len(), c.field.text.len());
        }
    }
    /// Named orders of these tools for `--guion` (`o:split`, `o:function-wizard`, `o:sort`).
    pub(super) fn calc_order(&mut self, s: &str) -> Option<WindowCommand> {
        match s.trim() {
            "split" => self.calc_act(CalcAct::Split),
            "function-wizard" => self.open_function_wizard(),
            "sort" => self.dialog_action(Act::Open(Open::Sort)),
            "more-cells" => self.more_cells(super::calc_more::More::CellsMenu),
            "cells" => self.cells_op(super::calc_cells::CellsOp::Menu),
            "insert-cells" => self.cells_op(super::calc_cells::CellsOp::Insert),
            "row-height" => self.cells_op(super::calc_cells::CellsOp::Size(true)),
            "form" => self.dialog_action(Act::Open(Open::DataForm)),
            "series" => self.dialog_action(Act::Open(Open::Series)),
            "calculation" => self.cells_op(super::calc_cells::CellsOp::Calculation),
            "formulas" => self.cells_op(super::calc_cells::CellsOp::Formulas),
            s => self.data_order(s),
        }
        None
    }
    /// Spreadsheet shortcuts that also work while a cell is being typed. Returns whether
    /// the key was one of them.
    pub(super) fn calc_keys(&mut self, k: Key, m: Mods) -> bool {
        if self.dialog.is_some() || !matches!(self.view(), Some(View::Sheet(_))) {
            return false;
        }
        match k {
            Key::F2 if m.ctrl && !m.alt => self.open_function_wizard(),
            Key::F3 if self.is_editing() && !m.shift && !m.ctrl && !m.alt => self.more_cells(super::calc_more::More::Names),
            Key::F9 if m.shift && !m.ctrl && !m.alt => self.trace(true),
            Key::F5 if m.shift && !m.ctrl && !m.alt => self.trace(false),
            Key::F9 if m.ctrl && m.shift => self.compute_all(),
            Key::F9 if !m.shift && !m.ctrl && !m.alt && self.value_of_part() => {}
            Key::F9 => self.cells_op(super::calc_cells::CellsOp::Recalculate),
            _ if self.cell_list_key(k, m) || self.format_key(k, m) => {}
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn type_text(b: &mut Bench, s: &str) {
        for c in s.chars() {
            let t = c.to_string();
            b.app.key(Key::Char(c.to_lowercase().next().unwrap_or(c)), Mods::default(), Some(&t));
        }
        b.paint();
    }
    fn ctrl_f2(b: &mut Bench) {
        b.app.key(Key::F2, Mods { ctrl: true, ..Default::default() }, None);
        b.paint();
    }
    fn book(b: &Bench) -> (&::spreadsheet::Workbook, usize) {
        let Some(View::Sheet(v)) = b.app.view() else { panic!("not a sheet") };
        (&v.workbook, v.idx)
    }
    fn shown(b: &Bench, f: u32, c: u32) -> String {
        let (l, i) = book(b);
        l.visible(&l.sheets[i], f, c)
    }
    fn go(b: &mut Bench, f: u32, c: u32) {
        let Some(View::Sheet(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
        v.go_to_cell(f, c);
        v.choose(::spreadsheet::Range::single(f, c));
    }

    #[test]
    fn function_wizard_inserts_and_reopens() {
        ::ooxml::regional::with_regional(::ooxml::regional::Regional::EsEs, || {
            let mut b = Bench::new();
            b.action(Action::New);
            for (i, x) in ["1", "2", "3"].iter().enumerate() {
                go(&mut b, i as u32, 0);
                type_text(&mut b, x);
                b.key(Key::Enter, false);
            }
            go(&mut b, 4, 0);
            ctrl_f2(&mut b);
            assert!(b.app.dialog.is_some());
            type_text(&mut b, "suma");
            // Enter first goes to the arguments.
            b.key(Key::Enter, false);
            assert!(b.app.dialog.is_some());
            type_text(&mut b, "a1:a3");
            b.paint();
            b.key(Key::Enter, false);
            assert!(b.app.dialog.is_none());
            let (l, i) = book(&b);
            assert_eq!(l.sheets[i].formula(4, 0).as_deref(), Some("SUM(A1:A3)"));
            assert_eq!(shown(&b, 4, 0), "6");
            // Opening it again on that cell shows its function and arguments.
            ctrl_f2(&mut b);
            assert_eq!(b.app.dialog.as_ref().map(|d| d.text(10).to_string()).as_deref(), Some("A1:A3"));
            b.key(Key::Esc, false);
            // While typing a formula it inserts at the cursor; the last function used comes first.
            go(&mut b, 5, 0);
            type_text(&mut b, "=1+");
            ctrl_f2(&mut b);
            b.key(Key::Enter, false);
            type_text(&mut b, "a2");
            b.key(Key::Enter, false);
            assert!(b.app.dialog.is_none() && b.app.is_editing());
            b.key(Key::Enter, false);
            assert_eq!(shown(&b, 5, 0), "3");
        });
    }

    #[test]
    fn fx_button_opens_the_wizard() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.action(Action::Dialog(Act::Open(Open::FunctionWizard)));
        assert!(b.app.dialog.is_some());
    }

    #[test]
    fn autoinput_completes_from_the_column() {
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.calc.autoinput = Some(true);
        for (i, x) in ["Manzana", "Pera", "Mango"].iter().enumerate() {
            go(&mut b, i as u32, 0);
            type_text(&mut b, x);
            b.key(Key::Enter, false);
        }
        go(&mut b, 3, 0);
        type_text(&mut b, "p");
        let edit = |b: &Bench| b.app.tabs[b.app.current].cell.as_ref().map(|c| (c.field.text.clone(), c.field.selected().to_string()));
        assert_eq!(edit(&b), Some(("pera".into(), "era".into())));
        // Typing on replaces the proposal; a letter that does not match takes it away.
        type_text(&mut b, "x");
        assert_eq!(edit(&b), Some(("px".into(), String::new())));
        b.key(Key::Backspace, false);
        b.key(Key::Backspace, false);
        type_text(&mut b, "man");
        assert_eq!(edit(&b), Some(("mango".into(), "go".into())));
        // Backspace removes the proposal and does not bring it back.
        b.key(Key::Backspace, false);
        assert_eq!(edit(&b), Some(("man".into(), String::new())));
        type_text(&mut b, "z");
        assert_eq!(edit(&b), Some(("manzana".into(), "ana".into())));
        b.key(Key::Enter, false);
        assert_eq!(shown(&b, 3, 0), "Manzana");
        // Formulas and numbers are never completed; switched off, nothing is proposed.
        go(&mut b, 4, 0);
        type_text(&mut b, "=p");
        assert_eq!(edit(&b), Some(("=p".into(), String::new())));
        b.key(Key::Esc, false);
        b.app.calc_act(CalcAct::ToggleAutoInput);
        type_text(&mut b, "p");
        assert_eq!(edit(&b), Some(("p".into(), String::new())));
    }

    fn view(b: &mut Bench) -> &mut crate::sheet_view::SheetView {
        let Some(View::Sheet(v)) = b.app.tabs.get_mut(b.app.current).map(|p| &mut p.view) else { panic!() };
        v
    }

    /// What was above and to the left came into view again only by scrolling.
    #[test]
    fn undoing_a_split_shows_the_same_as_before() {
        let mut b = Bench::new();
        b.action(Action::New);
        go(&mut b, 6, 2);
        b.paint();
        let at = |b: &mut Bench| (b.app.bar(true).unwrap().0, b.app.bar(false).unwrap().0);
        let was = at(&mut b);
        b.app.calc_act(CalcAct::Split);
        b.paint();
        let split = at(&mut b);
        assert_ne!(split, was);
        for (redo, there) in [(false, was), (true, split), (false, was)] {
            b.action(if redo { Action::Redo } else { Action::Undo });
            b.paint();
            assert_eq!(at(&mut b), there, "{redo}");
        }
    }
    #[test]
    fn split_window_drag_and_remove() {
        let mut b = Bench::new();
        b.action(Action::New);
        go(&mut b, 6, 2);
        b.app.calc_act(CalcAct::Split);
        b.paint();
        let (l, i) = book(&b);
        let d = l.sheets[i].division;
        assert!(d.0 > 0. && d.1 > 0., "{d:?}");
        assert!(view(&mut b).is_split());
        // The bar between top and bottom is found on screen and dragged lower.
        let area = b.app.content;
        let x = area[0] + area[2] / 2.;
        // The first row that grabs it is 4 px above its middle.
        let y = (area[1] as i32..(area[1] + area[3]) as i32).map(|y| y as f32).find(|y| view(&mut b).split_at(x, *y) == Some(true)).expect("bar on screen") + 4.;
        b.app.move_to(x, y);
        b.app.press(x, y, Mods::default(), 1);
        b.app.move_to(x, y + 40.);
        b.app.release(x, y + 40.);
        b.paint();
        let (l, i) = book(&b);
        assert!((l.sheets[i].division.0 - (d.0 + 40.)).abs() <= 1., "{:?}", l.sheets[i].division);
        // The wheel over the top pane scrolls only that pane.
        let before = view(&mut b).selection();
        b.app.move_to(x, area[1] + 30.);
        b.app.wheel(0., 60., Mods::default());
        assert_eq!(view(&mut b).selection(), before);
        // Dropped at the top edge, that bar goes away; the command removes the rest.
        let y = (area[1] as i32..(area[1] + area[3]) as i32).map(|y| y as f32).find(|y| view(&mut b).split_at(x, *y) == Some(true)).unwrap();
        b.app.move_to(x, y);
        b.app.press(x, y, Mods::default(), 1);
        b.app.move_to(x, area[1] + 2.);
        b.app.release(x, area[1] + 2.);
        let (l, i) = book(&b);
        assert_eq!(l.sheets[i].division.0, 0.);
        b.app.calc_act(CalcAct::Split);
        let (l, i) = book(&b);
        assert_eq!(l.sheets[i].division, (0., 0.));
        assert!(!view(&mut b).is_split());
    }

    #[test]
    fn cell_styles_from_the_toolbar_box() {
        let mut b = Bench::new();
        b.action(Action::New);
        go(&mut b, 1, 1);
        b.paint();
        assert_eq!(b.app.cell_style_label().as_deref(), Some("Predeterminado"));
        let menu = b.app.cell_style_menu();
        let good = menu.iter().position(|o| o.text.ends_with("Bueno")).expect("Good is offered");
        b.app.calc_act(CalcAct::ApplyStyle(good as u16));
        let named = |b: &mut Bench| {
            let (_, _, (f, c)) = b.app.active().unwrap();
            let (l, i) = book(b);
            l.styles.named_style(l.sheets[i].style(f, c)).map(|s| s.name.clone())
        };
        assert_eq!(named(&mut b).as_deref(), Some("Good"));
        assert_eq!(b.app.cell_style_label().as_deref(), Some("Bueno"));
        // A new style from the cell, named in the dialog.
        b.action(Action::Bold);
        b.app.open_new_cell_style();
        b.paint();
        type_text(&mut b, "Mine");
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        assert_eq!(named(&mut b).as_deref(), Some("Mine"));
        assert!(b.app.cell_style_menu().iter().any(|o| o.text.contains("Borrar el estilo «Mine»")));
        b.app.calc_act(CalcAct::DeleteStyle);
        assert_eq!(named(&mut b).as_deref(), Some("Normal"));
    }

    #[test]
    fn fill_handle_with_ctrl_counts_a_single_number() {
        let mut b = Bench::new();
        b.action(Action::New);
        go(&mut b, 0, 0);
        type_text(&mut b, "7");
        b.key(Key::Enter, false);
        go(&mut b, 0, 0);
        b.paint();
        let area = b.app.content;
        let handle = (area[1] as i32..(area[1] + 80.) as i32)
            .flat_map(|y| (0..300).map(move |x| (x as f32, y as f32)))
            .find(|(x, y)| view(&mut b).on_handle(*x, *y))
            .expect("fill handle on screen");
        let drag = |b: &mut Bench, ctrl: bool, rows: f32| {
            b.app.move_to(handle.0, handle.1);
            b.app.press(handle.0, handle.1, Mods { ctrl, ..Default::default() }, 1);
            b.app.move_to(handle.0, handle.1 + rows * 20.);
            b.app.release(handle.0, handle.1 + rows * 20.);
            b.paint();
        };
        drag(&mut b, true, 2.);
        assert_eq!((shown(&b, 1, 0), shown(&b, 2, 0)), ("8".into(), "9".into()));
        go(&mut b, 0, 0);
        b.paint();
        drag(&mut b, false, 2.);
        assert_eq!((shown(&b, 1, 0), shown(&b, 2, 0)), ("7".into(), "7".into()));
    }

    #[test]
    fn sort_dialog_sorts_columns_in_month_order() {
        let mut b = Bench::new();
        b.action(Action::New);
        for (c, t) in ["marzo", "enero", "febrero"].iter().enumerate() {
            go(&mut b, 0, c as u32);
            type_text(&mut b, t);
            b.key(Key::Enter, false);
        }
        go(&mut b, 0, 0);
        b.app.calc_order("sort");
        assert!(b.app.dialog.is_some());
        b.app.dialog_action(Act::Choose(23, 1));
        b.app.dialog_action(Act::Choose(22, 3));
        b.paint();
        b.key(Key::Enter, false);
        assert!(b.app.dialog.is_none());
        assert_eq!((0..3).map(|c| shown(&b, 0, c)).collect::<Vec<_>>(), ["enero", "febrero", "marzo"]);
    }
}
