//! Spreadsheet editing: keyboard, mouse and commands.
use ooxml::light_sort::LightSort as _;
use super::*;
use super::calc_cells::CellsOp;
use ::spreadsheet::edit::{Editor, Axis2};
use ::spreadsheet::merging::{at_stake, Keep};
use ::spreadsheet::styles::{HAlign, VAlign};
use ::spreadsheet::{letters, r1c1, Restyle, Range, Kind, MAX_COLS, MAX_ROWS};

/// Cell being typed.
pub(super) struct CellEdit {
    pub field: TextField,
    pub sheet: usize,
    pub pos: (u32, u32),
    /// The cells selected when it started, for an array formula.
    pub over: Range,
    /// Editing started by typing: the arrows end the edit.
    direct: bool,
    /// Reference being pointed at: its place in the text, and the starting and current cells.
    pub arrowhead: Option<((usize, usize), (u32, u32), (u32, u32))>,
    /// List of functions and syntax while typing a formula.
    pub help: super::formulas::Help,
    /// Its letters, when they have several formats.
    pub rich: Option<Box<super::rich_text::Editing>>,
    /// Where it will be written.
    pub sheets: Vec<usize>,
    pub past: super::cell_undo::Past,
    /// Where the text of the formula names cells, each with the colour they have on the sheet.
    pub named: Vec<super::formula_refs::Tint>,
}
impl CellEdit {
    /// What is typed, with its references as everything but the screen has them.
    pub fn text(&self, l: &Workbook) -> String {
        if r1c1::on() && !text_format(l, self.sheet, self.pos) { r1c1::typed(&self.field.text, self.pos) } else { self.field.text.clone() }
    }
}
/// What is typed there is a text whatever it looks like.
fn text_format(l: &Workbook, i: usize, (f, c): (u32, u32)) -> bool {
    l.csv || l.sheets.get(i).is_some_and(|h| l.styles.format(h.style(f, c)).is_text())
}

/// The reference that is being pointed at.
pub(super) const POINTED: u32 = 0xE8710A;

pub(super) const FORMATS: [(&str, &str); 12] = [
    ("General", "General"),
    ("Número  1.234,50", "#,##0.00"),
    ("Entero  1.235", "#,##0"),
    ("Euros  1.234,50 €", "#,##0.00\\ \"€\""),
    ("Contabilidad  €", "_-* #,##0.00\\ \"€\"_-;\\-* #,##0.00\\ \"€\"_-;_-* \"-\"??\\ \"€\"_-;_-@_-"),
    ("Porcentaje  12,50 %", "0.00%"),
    ("Fecha  17/12/2026", "dd/mm/yyyy"),
    ("Fecha larga", "d\" de \"mmmm\" de \"yyyy"),
    ("Hora  14:30", "h:mm"),
    ("Texto", "@"),
    ("Científico  1,23E+03", "0.00E+00"),
    ("Fracción  1/2", "# ?/?"),
];
/// The percentage of the list, that says it has two decimals. The button puts those it needs.
pub(super) const TWO_DECIMALS: u8 = 5 + FORMATS.len() as u8;
/// Code of the quick format `i`: currency and dates as the locale writes them.
pub(super) fn quick_format(i: usize) -> &'static str {
    super::locale_ui::quick_format(i)
}
/// Its name in the menu, with a sample drawn in the locale (the Spanish one is the table's).
pub(super) fn format_label(i: usize) -> String {
    super::locale_ui::format_label(i)
}

impl App {
    /// The columns of the workbook are printed as wide as they are seen.
    pub fn measured_columns(&mut self) {
        if let Some(v) = self.sheet_view() {
            v.saved_as(true);
        }
    }
    /// A percentage with the decimals that the chosen numbers need, up to two: none is seen as
    /// another one. With no numbers, as when one is typed with its sign.
    fn percent_needed(&mut self) -> &'static str {
        const KINDS: [&str; 3] = ["0%", "0.0%", "0.00%"];
        let ranges = self.ranges();
        let Some(v) = self.sheet_view() else { return KINDS[0] };
        let Some(h) = v.sheet() else { return KINDS[0] };
        let mut most = None;
        for x in ranges.iter().flat_map(|r| h.in_range(*r)).filter_map(|(_, c)| v.workbook.number(c)) {
            let whole = |x: f64| (x - x.round()).abs() <= 1e-9 * x.abs().max(1.);
            let n = if whole(x * 100.) { 0 } else if whole(x * 1000.) { 1 } else { 2 };
            most = most.max(Some(n));
            if n == 2 {
                break;
            }
        }
        KINDS[most.unwrap_or(0)]
    }
    pub(super) fn sheet_view(&mut self) -> Option<&mut SheetView> {
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Sheet(v)) if !v.workbook.sheets.is_empty() => Some(v),
            _ => None,
        }
    }
    /// Runs a change on the workbook and refreshes what is shown.
    pub(super) fn edit<T>(&mut self, f: impl FnOnce(&mut Editor, &mut SheetView) -> Result<T, String>) -> Option<T> {
        let mut out = None;
        self.edit_boxed(Box::new(|e, v| {
            out = Some(f(e, v)?);
            Ok(())
        }));
        out
    }
    /// One copy of the code for the many changes there are.
    #[allow(clippy::type_complexity)]
    fn edit_boxed(&mut self, f: Box<dyn FnOnce(&mut Editor, &mut SheetView) -> Result<(), String> + '_>) -> Option<()> {
        if !self.can_edit() || !self.leave_shape_text() {
            return None;
        }
        let p = self.tabs.get_mut(self.current)?;
        let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return None };
        Self::sign_changes(e, v);
        let before = super::apart::Before::of(e, v);
        let version = before.version;
        let r = f(e, v);
        // Whatever it takes, it is undone at once.
        e.join_since(version);
        before.shown(e, v, r.is_ok());
        let r = self.changed(r);
        if r.is_some() {
            self.grow_written(version);
        }
        r
    }
    /// The changes that are recorded say whose they are.
    pub(super) fn sign_changes(e: &mut Editor, v: &SheetView) {
        if v.workbook.is_recording() && !e.is_signed() {
            e.sign_as(&crate::settings::user_name());
        }
    }
    /// After a change of the workbook in view: tells why not, if it was not made, and looks again at what
    /// depends on the cells.
    pub(super) fn changed<T>(&mut self, r: Result<T, String>) -> Option<T> {
        let p = self.tabs.get_mut(self.current)?;
        let left = p.editor.as_mut().is_some_and(|e| std::mem::take(&mut e.rules_left));
        let r = match r {
            Ok(r) => {
                p.note = left.then(|| "Hay formatos condicionales o validaciones en demasiados trozos: no han ido con las celdas.".into());
                Some(r)
            }
            Err(e) => {
                p.note = Some(e);
                None
            }
        };
        // The cut stops being valid if anything changes.
        if self.internal.as_ref().is_some_and(|c| c.1.cut) {
            self.internal = None;
        }
        self.mark();
        self.summary = None;
        if self.query.is_some() {
            self.find_again_here();
        }
        r
    }
    /// Lines around what was copied and around the reference being pointed at.
    pub(super) fn mark(&mut self) {
        let accent = self.theme().accent;
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let View::Sheet(v) = &mut p.view else { return };
        v.marks.clear();
        if let Some((id, c, sheet)) = self.internal.as_ref().map(|c| (c.0, &c.1, c.2)) {
            if id == p.id && sheet == v.idx {
                v.marks.push((c.mark, accent));
            }
        }
        if let Some(c) = p.cell.as_ref().filter(|c| c.sheet == v.idx && !c.over.is_single()) {
            v.marks.push((c.over, accent));
        }
        if let Some((_, a, b)) = p.cell.as_ref().and_then(|c| c.arrowhead) {
            v.marks.push((Range { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) }, POINTED));
        }
        v.named.clear();
        if let Some(c) = &mut p.cell {
            super::formula_refs::mark(c, v);
        }
    }
    pub(super) fn active(&mut self) -> Option<(usize, Range, (u32, u32))> {
        let v = self.sheet_view()?;
        let (r, a) = v.selection()?;
        // The cell of a merged one is its corner.
        let a = v.sheet()?.merged_at(a.0, a.1).map_or(a, |m| (m.f0, m.c0));
        Some((v.idx, r, a))
    }

    // ---------- Typing into a cell ----------

    /// Starts typing. With no text, what is there is edited.
    pub(super) fn start_cell(&mut self, text: Option<&str>) -> bool {
        let direct = text.is_some();
        if !self.can_edit() {
            return false;
        }
        let Some((sheet, _, pos)) = self.active() else { return false };
        let Some(v) = self.sheet_view() else { return false };
        let Some(h) = v.sheet() else { return false };
        if !v.workbook.is_open(&h, pos.0, pos.1) {
            if self.ask_range_key(sheet, pos) {
                return false;
            }
            self.notify("La hoja está protegida: esta celda no se puede cambiar");
            return false;
        }
        let previous = super::arrays::edited(&v.workbook, &h, pos.0, pos.1);
        if previous.len() > 32_767 * 4 {
            self.notify("El contenido de esta celda es demasiado largo para editarlo aquí");
            return false;
        }
        let mut text = text.map_or(previous, str::to_string);
        if direct && !text_format(&v.workbook, sheet, pos) || h.formula(pos.0, pos.1).is_some() && !direct {
            text = r1c1::shown(text, pos);
        }
        let over = self.typed_over(pos);
        let sheets = self.sheet_view().map(|v| v.chosen_sheets()).unwrap_or_default();
        if let Some(v) = self.sheet_view() {
            v.begin_entry(pos);
            v.go_to_cell(pos.0, pos.1);
        }
        let p = &mut self.tabs[self.current];
        p.note = None;
        p.cell = Some(CellEdit { field: TextField::new(&text), sheet, pos, over, direct, arrowhead: None, help: Default::default(), rich: None, sheets, past: Default::default(), named: vec![] });
        if !direct {
            self.start_letters();
        }
        self.start_past(direct);
        self.internal = None;
        self.mark();
        true
    }
    pub(super) fn is_editing(&self) -> bool {
        self.tabs.get(self.current).is_some_and(|p| p.cell.is_some())
    }
    pub(super) fn cancel_cell(&mut self) {
        if let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.take()) {
            if let Some(v) = self.sheet_view() {
                v.go_to_sheet(c.sheet);
                v.restore_group(&c.sheets);
                v.go_to_cell(c.pos.0, c.pos.1);
            }
        }
        self.mark();
    }
    /// Ends the edit and moves the cursor. Returns `false` if what was typed is not valid and must be fixed.
    pub(super) fn confirm_cell(&mut self, df: i64, dc: i64) -> bool {
        if !self.leave_shape_text() {
            return false;
        }
        self.accept_autoinput();
        if self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).is_some_and(|c| c.past.taken_back() && c.field.text.is_empty()) {
            self.cancel_cell();
            if let Some(v) = self.sheet_view().filter(|_| df != 0 || dc != 0) {
                v.move_to(df, dc, false, false);
            }
            return true;
        }
        let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.take()) else { return true };
        let (f, col) = c.pos;
        let letters = super::rich_text::typed(&c);
        if let Some(v) = self.sheet_view() {
            if v.idx != c.sheet {
                v.go_to_sheet(c.sheet);
            }
            v.restore_group(&c.sheets);
            v.go_to_cell(f, col);
            let mut text = c.text(&v.workbook);
            // As a formula would be read: it says below if it is one.
            let signed = if r1c1::on() && text.trim_start().starts_with(['+', '-']) { r1c1::to_a1(&text, c.pos) } else { text.clone() };
            // `+A1*2` is a formula too, as in the other programs.
            if letters.is_none() && Editor::is_signed_formula(&v.workbook, c.sheet, c.pos, &signed) {
                text = format!("={signed}");
            }
            let same = letters.is_none() && c.sheets.iter().all(|i| v.workbook.sheets.get(*i).is_some_and(|h| super::arrays::edited(&v.workbook, h, f, col) == text));
            self.note_cell(&text);
            let list = !same && self.extends_lists();
            let write = |e: &mut Editor, l: &mut ::spreadsheet::Workbook, i: usize| match &letters {
                Some(r) => e.write_rich(l, i, vec![(f, col, r.clone())]),
                None => e.write_typed(l, i, (f, col), text.clone()),
            };
            if !same && (self.edit_group(|e, l, i| if list { e.write_in_list(l, i, (f, col), &text, |e, l| write(e, l, i)) } else { write(e, l, i) }).is_none() || !self.validate_typed(c.sheet, f, col)) {
                // Stays open so it can be fixed.
                if let Some(p) = self.tabs.get_mut(self.current) {
                    p.cell = Some(CellEdit { arrowhead: None, direct: false, ..c });
                }
                self.mark();
                self.array_hint(c.sheet, f, col);
                return false;
            }
            // Also with nothing changed: the other workbook could not be read before, as when this
            // one had no folder yet.
            self.read_typed_books(&text);
            if !same {
                self.grow_columns(&[Range::single(f, col)]);
                if text.starts_with('=') && self.sheet_view().is_some_and(|v| v.workbook.is_circular(c.sheet, f, col)) {
                    self.tell_circular();
                }
                if text.starts_with('=') {
                    self.say_unknown_function(c.sheet, (f, col));
                }
                if letters.is_none() {
                    self.link_typed(c.sheet, (f, col), &text);
                }
            }
        }
        self.mark();
        if df != 0 || dc != 0 {
            if let Some(v) = self.sheet_view() {
                v.move_to(df, dc, false, false);
            }
        }
        true
    }
    /// Where Enter goes, if it moves at all.
    pub(super) fn enter_step(&self, shift: bool) -> Option<(bool, bool)> {
        let e = self.enter_goes.get().unwrap_or_else(|| {
            let e = crate::settings::EnterGoes::of(&crate::settings::current());
            self.enter_goes.set(Some(e));
            e
        });
        e.step(shift)
    }
    fn confirm_enter(&mut self, down: bool, back: bool) {
        if self.confirm_cell(0, 0) {
            if let Some(v) = self.sheet_view() {
                v.advance(down, back);
            }
        }
    }
    /// Enter or Tab in the cell being typed: keeps it and goes to the next one.
    fn confirm_entry(&mut self, down: bool, back: bool) {
        if self.confirm_cell(0, 0) && (down || back || !self.tab_in_cells()) {
            if let Some(v) = self.sheet_view() {
                v.advance(down, back);
            }
        }
    }
    /// In a formula, is a reference due where the cursor is?
    pub(super) fn señalando(&self) -> bool {
        let Some(c) = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()) else { return false };
        c.field.text.starts_with(['=', '+', '-'])
            && (c.arrowhead.is_some() || c.field.text[..c.field.range().0].trim_end().ends_with(['=', '+', '-', '*', '/', '^', '&', '(', ';', ':', '<', '>', ',']))
    }
    /// The same cells, now of other sheets.
    pub(super) fn point_again(&mut self) {
        if let Some((_, a, b)) = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).and_then(|c| c.arrowhead) {
            self.señalar(a, b);
        }
    }
    /// Writes the pointed-at cell or range into the formula.
    fn señalar(&mut self, a: (u32, u32), b: (u32, u32)) {
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let (View::Sheet(v), Some(c)) = (&mut p.view, &mut p.cell) else { return };
        let r = Range { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) };
        let mut t = if r.f0 == 0 && r.f1 == MAX_ROWS - 1 {
            format!("{}:{}", letters(r.c0), letters(r.c1))
        } else if r.c0 == 0 && r.c1 == MAX_COLS - 1 {
            format!("{}:{}", r.f0 + 1, r.f1 + 1)
        } else {
            v.sheet().and_then(|h| h.merged_at(r.f0, r.c0)).filter(|m| *m == r).map_or(r, |m| Range::single(m.f0, m.c0)).a1()
        };
        // Sheets that were not chosen when it started are those of a 3D reference.
        let there = v.chosen_sheets();
        let several = there.len() > 1 && (there.len() != c.sheets.len() || there.iter().any(|i| !c.sheets.contains(i)));
        let name = |i: Option<&usize>| i.and_then(|i| v.workbook.sheets.get(*i)).map_or("", |h| &h.name);
        if several {
            t = format!("{}!{t}", ::spreadsheet::functions::quote_sheets(name(there.iter().min()), name(there.iter().max())));
        } else if v.idx != c.sheet {
            t = format!("{}!{t}", ::spreadsheet::functions::quote_sheet(name(Some(&v.idx))));
        }
        if r1c1::on() {
            t = r1c1::from_a1(&t, c.pos);
        }
        let (x, y) = c.arrowhead.map_or(c.field.range(), |p| p.0);
        c.field.text.replace_range(x..y, &t);
        c.field.set(x + t.len(), false);
        c.arrowhead = Some(((x, x + t.len()), a, b));
        self.mark();
    }
    pub(super) fn cell_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        if self.help_key(k, m) {
            return None;
        }
        if self.letters_key(k, m) {
            return None;
        }
        if k == Key::Enter && m.ctrl && !m.alt && !m.shift && self.fill_typed() {
            return None;
        }
        let señala = self.señalando();
        let seen = self.sheet_arrow(k);
        let p = self.tabs.get_mut(self.current)?;
        let c = p.cell.as_mut()?;
        let arrow = match seen {
            Key::Left => Some((0, -1)),
            Key::Right => Some((0, 1)),
            Key::Up => Some((-1, 0)),
            Key::Down => Some((1, 0)),
            _ => None,
        };
        match k {
            Key::Esc => self.cancel_cell(),
            Key::Enter if m.ctrl && m.shift => self.confirm_array(),
            Key::Enter if m.alt || m.ctrl => c.field.insert("\n"),
            Key::Enter => {
                self.autocorrect_cell("\n");
                match self.enter_step(m.shift) {
                    Some((down, back)) => self.confirm_enter(down, back),
                    None => {
                        self.confirm_cell(0, 0);
                    }
                }
            }
            Key::Tab => {
                self.autocorrect_cell("\n");
                self.confirm_entry(false, m.shift);
            }
            Key::F2 => c.direct = !c.direct,
            // The formula goes on in the next sheet, as with a click on its tab.
            Key::PageUp | Key::PageDown if m.ctrl => {
                if señala {
                    if let View::Sheet(v) = &mut p.view {
                        v.adjacent_sheet(if k == Key::PageDown { 1 } else { -1 });
                    }
                    self.mark();
                }
            }
            Key::F4 => {
                if c.field.text.starts_with('=') {
                    // What has just been pointed at changes whole, and so does what is chosen, which stays so.
                    let chosen = c.field.cur != c.field.anchor;
                    let at = c.arrowhead.map_or(c.field.range(), |p| p.0);
                    if let Some((t, a, b)) = if r1c1::on() { r1c1::cycle(&c.field.text, at, c.pos) } else { set_global(&c.field.text, at) } {
                        c.field.text = t;
                        (c.field.anchor, c.field.cur) = (if chosen { a } else { b }, b);
                        c.arrowhead = c.arrowhead.map(|p| ((a, b), p.1, p.2));
                    }
                }
            }
            Key::Char('c' | 'x') if m.ctrl => {
                let s = c.field.selected().to_string();
                if k == Key::Char('x') {
                    c.field.insert("");
                    c.arrowhead = None;
                }
                return (!s.is_empty()).then_some(WindowCommand::Copy(s));
            }
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            Key::Char('z' | 'y') if m.ctrl && !m.alt => {
                self.undo_typed(k == Key::Char('y') || m.shift);
            }
            _ if arrow.is_some() && c.direct => {
                let (df, dc) = arrow.unwrap_or_default();
                if señala {
                    let (anchor, de) = c.arrowhead.map_or((c.pos, c.pos), |p| (p.1, p.2));
                    let n = ((de.0 as i64 + df).clamp(0, MAX_ROWS as i64 - 1) as u32, (de.1 as i64 + dc).clamp(0, MAX_COLS as i64 - 1) as u32);
                    self.señalar(if m.shift { anchor } else { n }, n);
                // A formula that is being gone over with the cursor stays.
                } else if !c.field.text.starts_with('=') || c.field.cur == c.field.text.len() {
                    self.confirm_cell(df, dc);
                } else {
                    c.field.plain_key(k, m, text);
                }
            }
            _ => {
                c.arrowhead = None;
                c.field.plain_key(k, m, text);
                if !m.ctrl && !m.alt {
                    self.autocorrect_cell(text.unwrap_or(""));
                    self.autoinput_after_key(k, text);
                }
            }
        }
        // The text changed, or what it names.
        self.mark();
        None
    }
    /// A click on the cells while typing. Returns whether it was for the formula.
    pub(super) fn click_while_editing(&mut self, x: f32, y: f32) -> bool {
        if !self.señalando() {
            return false;
        }
        let Some((a, b)) = self.sheet_view().and_then(|v| v.place(x, y)).and_then(|d| ends(d)) else { return false };
        self.señalar(a, b);
        true
    }
    pub(super) fn drag_endpoint(&mut self, x: f32, y: f32) {
        let Some(d) = self.sheet_view().and_then(|v| v.place(x, y)).and_then(|d| ends(d)) else { return };
        if let Some((_, a, _)) = self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).and_then(|c| c.arrowhead) {
            self.señalar(a, d.1);
        }
    }

    // ---------- Mouse ----------

    /// Header borders and fill handle. Returns the drag that starts.
    pub(super) fn grab(&mut self, x: f32, y: f32, times: u32) -> Option<Drag> {
        let v = self.sheet_view()?;
        if let Some(rows) = v.split_at(x, y) {
            return Some(Drag::Split { rows });
        }
        if let Some((rows, i)) = v.border_at(x, y) {
            if times == 2 {
                self.autofit(rows, i);
                return Some(Drag::No);
            }
            return Some(Drag::Border { rows, i });
        }
        if let Some((rows, i)) = v.break_at(x, y) {
            v.overlay.dragged = Some((rows, i, i));
            return Some(Drag::Break);
        }
        if v.on_handle(x, y) {
            let r = v.selection()?.0;
            if times == 2 {
                self.fill_down(r);
                return Some(Drag::No);
            }
            return Some(Drag::Fill(r));
        }
        None
    }
    /// Double click on a border: just the size the content needs.
    fn autofit(&mut self, rows: bool, i: u32) {
        let Some((_, r, _)) = self.active() else { return };
        if rows {
            // With several rows selected, all of them.
            let spans = ::spreadsheet::areas::spans(&self.ranges(), true);
            let v = if r.c1 - r.c0 == MAX_COLS - 1 && spans.iter().any(|x| (x.0..=x.1).contains(&i)) { spans } else { vec![(i, i)] };
            self.edit_group(|e, l, i| e.heights_of(l, i, &v, ::spreadsheet::cells::Size::Optimal));
            return;
        }
        // With several columns selected, all of them.
        let spans = ::spreadsheet::areas::spans(&self.ranges(), false);
        let v = if r.f1 - r.f0 == MAX_ROWS - 1 && spans.iter().any(|x| (x.0..=x.1).contains(&i)) { spans } else { vec![(i, i)] };
        self.optimal_widths(&v);
    }
    pub(super) fn fill_in(&mut self, de: Range, until: Range) {
        if de != until {
            let was = self.about_to_fill(de, until, false);
            self.edit_group_apart(super::apart::size(&until), move |e, l, i| e.fill_in(l, i, de, until), move |app, _| {
                app.grow_columns(&[until]);
                if let Some(v) = app.sheet_view() {
                    v.choose(until);
                }
                app.has_filled(was);
            });
        }
    }
    /// Range the fill reaches depending on where the mouse is.
    pub(super) fn fill_target(&mut self, de: Range, x: f32, y: f32) -> Option<Range> {
        let v = self.sheet_view()?;
        let c = v.cells_area();
        let (f, c) = match v.place(x.clamp(c[0], c[0] + (c[2] - 2.).max(0.)), y.clamp(c[1], c[1] + (c[3] - 2.).max(0.)))? {
            (Some(f), Some(c)) => (f, c),
            _ => return None,
        };
        let outside = |x: u32, a: u32, b: u32| if x < a { a - x } else { x.saturating_sub(b) };
        let (df, dc) = (outside(f, de.f0, de.f1), outside(c, de.c0, de.c1));
        Some(if df == 0 && dc == 0 {
            de
        } else if df >= dc {
            Range { f0: de.f0.min(f), f1: de.f1.max(f), ..de }
        } else {
            Range { c0: de.c0.min(c), c1: de.c1.max(c), ..de }
        })
    }
    /// Releases the border of a header: changes the width or the height.
    pub(super) fn release_border(&mut self, rows: bool, i: u32, x: f32, y: f32) {
        let Some((_, r, _)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let b = v.bbox(if rows { Range::single(i, 0) } else { Range::single(0, i) });
        let t = ((if rows { y - b[1] } else { x - b[0] }) / v.zoom()).max(0.).round();
        if (t - if rows { b[3] } else { b[2] } / v.zoom()).abs() < 1. {
            return;
        }
        let whole = if rows { r.c1 - r.c0 == MAX_COLS - 1 } else { r.f1 - r.f0 == MAX_ROWS - 1 };
        let spans = ::spreadsheet::areas::spans(&self.ranges(), rows);
        let spans = if whole && spans.iter().any(|x| (x.0..=x.1).contains(&i)) { spans } else { vec![(i, i)] };
        self.edit_group(|e, l, k| {
            if rows {
                return e.heights_of(l, k, &spans, ::spreadsheet::cells::Size::Pixels(t));
            }
            let w: Vec<(u32, u32, f32)> = spans.iter().map(|x| (x.0, x.1, t)).collect();
            e.widths_of(l, k, &w)
        });
    }

    // ---------- Commands ----------

    pub(super) fn copy_sheet(&mut self, cut: bool) -> Option<WindowCommand> {
        if let Some(r) = self.copy_sheet_object(cut) {
            return r;
        }
        let (sheet, r, _) = self.active()?;
        if self.sheet_view()?.multi() {
            let (c, t, s) = self.copy_ranges(cut)?;
            self.internal = Some((self.tabs[self.current].id, c, sheet));
            self.offer(super::clip_io::Cells(t));
            self.mark();
            return Some(WindowCommand::Copy(if s.is_empty() { " ".into() } else { s }));
        }
        let v = self.sheet_view()?;
        // Text now; the HTML table when another program asks for it.
        use ::spreadsheet::clip_table::Table;
        let (l, h) = (&v.workbook, v.sheet()?);
        // Of many rows only the text is made now: the cells of the clipboard and the table are taken from the
        // workbook as it is, which is kept.
        let many = r.f1.min(h.used.0).saturating_sub(r.f0) > 5_000;
        let s;
        let (c, t): (_, Arc<dyn crate::clip::Render>) = if many {
            let l = Arc::new(l.clone());
            s = Table::text_of(&l, &h, r);
            (Editor::copy_later(&l, sheet, r, s.clone(), cut), Arc::new(super::clip_io::CellsLater(l, sheet, r)))
        } else {
            let t = Table::copy(l, &h, r);
            s = t.tsv();
            (Editor::copy(l, sheet, r, s.clone(), cut), Arc::new(super::clip_io::Cells(t)))
        };
        self.internal = Some((self.tabs[self.current].id, c, sheet));
        self.outgoing = Some(t);
        self.mark();
        // An empty cell can be copied too, to paste its format.
        Some(WindowCommand::Copy(if s.is_empty() { " ".into() } else { s }))
    }
    pub(super) fn paste_sheet(&mut self, s: &str, values: bool) {
        let Some((sheet, r, a)) = self.active() else { return };
        let clean = |s: &str| s.replace("\r\n", "\n").trim_end().to_string();
        let id = self.tabs[self.current].id;
        let own = self.internal.take().filter(|c| c.0 == id && clean(&c.1.text) == clean(s));
        // Ctrl+Shift+V with something copied here: paste special.
        if let Some((c, sheet)) = own.as_ref().filter(|_| values).map(|c| (c.1.clone(), c.2)) {
            let now = std::mem::take(&mut self.habits.values_now) && !c.cut;
            self.internal = own;
            return if now { self.paste_only(0) } else { self.open_paste_special(c, sheet) };
        }
        // What was copied can be pasted again, once it is; not what was cut.
        let copied = own.map(|(id, c, sheet)| (id, Arc::new(c), sheet));
        let pasted = |app: &mut App, r: Range| {
            if let Some(v) = app.sheet_view() {
                v.choose_pasted(r);
            }
            app.grow_columns(&[r]);
        };
        match copied.as_ref().map(|c| c.1.clone()) {
            Some(c) => {
                // What moves takes with it all that reads it.
                let cells = c.num_cells().max(if r.f1 < MAX_ROWS - 1 && r.c1 < MAX_COLS - 1 { super::apart::size(&r) } else { 0 });
                if c.cut {
                    self.edit_apart(cells.saturating_mul(5), move |e, l| e.paste(l, sheet, r, &c, values), pasted);
                } else {
                    self.edit_group_apart(cells, move |e, l, i| e.paste(l, i, r, &c, values), pasted);
                }
            }
            None if s.is_empty() => {}
            None => {
                let (s, cells) = (s.to_string(), s.len() as u64 / 4);
                self.edit_group_apart(cells, move |e, l, i| e.paste_text(l, i, a, &s), pasted);
            }
        }
        self.internal = copied.filter(|c| !c.1.cut).map(|(id, c, sheet)| (id, Arc::unwrap_or_clone(c), sheet));
        self.mark();
    }
    pub(super) fn sheet_undo(&mut self, redo: bool) {
        let Some(p) = self.tabs.get_mut(self.current).filter(|p| !p.is_loading) else { return };
        let (View::Sheet(v), Some(e)) = (&mut p.view, &mut p.editor) else { return };
        let (before, splits, was) = (v.names(), v.splits(), e.version());
        let Some((sheet, r)) = e.undo(&mut v.workbook, redo) else { return };
        v.after_edit(&before);
        v.split_undone(sheet, &splits);
        // What is of the whole sheet says its first cell: also when done again, where the order was given.
        // And what is of several ranges, one of them or all that is between them.
        let place = if !redo { Some(e.version()) } else { Some(was).filter(|w| r == Range::single(0, 0) && v.sheet_of_place(*w) == Some(sheet) || v.one_of_several(*w, sheet, r)) };
        if !place.is_some_and(|k| v.go_back_to(k)) {
            if v.workbook.sheets.get(sheet).is_some_and(|h| !h.hidden) && v.idx != sheet {
                v.go_to_sheet(sheet);
            }
            v.choose(r);
            if r.f1 - r.f0 < 100 && r.c1 - r.c0 < 50 {
                v.focus();
            }
        }
        p.note = None;
        self.internal = None;
        self.summary = None;
        self.mark();
        if self.query.is_some() {
            self.find_again_here();
        }
    }
    /// Changes the format of all the ranges; `what` also gets which one it is.
    pub(super) fn stylize(&mut self, what: impl Fn(usize, u32, u32) -> Vec<Restyle> + Send + 'static) {
        if !self.picks().is_empty() {
            // It would go to a cell that nobody is looking at.
            return self.notify("Hay un objeto elegido: pulsa Esc para dar formato a las celdas");
        }
        let v = self.ranges();
        let (cells, all) = (self.cells_in(&v), v.clone());
        self.edit_group_apart(cells, move |e, l, i| e.style_many(l, i, &v, &what), move |app, ()| app.grow_columns(&all));
    }
    /// The same for what the changes since a version wrote, wherever it is.
    pub(super) fn grow_written(&mut self, version: u64) {
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        let (View::Sheet(w), Some(e)) = (&mut p.view, &p.editor) else { return };
        let written = e.written_since(version);
        let v = written.chunk_by(|a, b| a.0 == b.0).map(|x| (x[0].0, w.grow_columns(x[0].0, &x.iter().map(|r| r.1).collect::<Vec<_>>(), &mut self.fonts))).collect();
        self.widen(v);
    }
    /// Numbers that no longer fit widen their column, if nobody gave it a width, in the chosen sheets.
    pub(super) fn grow_columns(&mut self, r: &[Range]) {
        let mut f = std::mem::take(&mut self.fonts);
        let v: Vec<_> = self.sheet_view().map(|v| v.chosen_sheets().into_iter().map(|i| (i, v.grow_columns(i, r, &mut f))).collect()).unwrap_or_default();
        self.fonts = f;
        self.widen(v);
    }
    /// Gives those columns of those sheets their width, as part of the last change.
    pub(super) fn widen(&mut self, mut v: Vec<(usize, Vec<(u32, u32, f32)>)>) {
        v.retain(|x| !x.1.is_empty());
        if v.is_empty() {
            return;
        }
        let Some(p) = self.tabs.get_mut(self.current) else { return };
        if let (View::Sheet(w), Some(e)) = (&mut p.view, &mut p.editor) {
            let names = w.names();
            for (i, v) in &v {
                let _ = e.grow_widths(&mut w.workbook, *i, v);
            }
            w.after_edit(&names);
        }
    }
    /// Commands from the format bar and the context menu.
    pub(super) fn sheet_cmd(&mut self, a: Action) -> Option<WindowCommand> {
        if self.letters_cmd(a) || self.shape_letters_cmd(a) || !self.confirm_cell(0, 0) {
            return None;
        }
        if a == Action::Image {
            return self.request_sheet_image();
        }
        if matches!(a, Action::Merge | Action::MergeNow(_) | Action::Sort(_) | Action::SortNow(..)) && self.several() {
            return None;
        }
        let (sheet, r, (f, c)) = self.active()?;
        let v = self.sheet_view()?;
        let names = v.names();
        let h = v.sheet()?;
        let est = v.workbook.styles.style(h.style(f, c)).clone();
        let fu = v.workbook.styles.font(&est).clone();
        let what = match a {
            Action::Bold => Some(Restyle::Bold(!fu.bold)),
            Action::Italic => Some(Restyle::Italic(!fu.italic)),
            Action::Underline => Some(Restyle::Underline(!fu.underline)),
            Action::Strike => Some(Restyle::Strike(!fu.strike)),
            Action::Size(d) => Some(Restyle::Grow(d)),
            Action::SetSize(i) => Some(Restyle::Size(i as f32 / 10.)),
            Action::Font(f) => Some(Restyle::Font(f.into())),
            Action::Color(false, x) => Some(Restyle::Color(x)),
            Action::Color(true, x) => Some(Restyle::Fill(x)),
            Action::HAlign(x) => {
                let x = [HAlign::Left, HAlign::Center, HAlign::Right, HAlign::Justify][x as usize % 4];
                Some(Restyle::HAlign(if est.h == x { HAlign::General } else { x }))
            }
            Action::VAlign(x) => Some(Restyle::VAlign([VAlign::Top, VAlign::Center, VAlign::Bottom][x as usize % 3])),
            Action::WrapText => Some(Restyle::Fit(!est.wrap_text)),
            Action::Format(5) => Some(Restyle::Format(self.percent_needed().into())),
            Action::Format(i) => Some(Restyle::Format(quick_format(i as usize).into())),
            Action::Decimals(d) => Some(Restyle::Decimals(d)),
            Action::ClearFormat => Some(Restyle::Clear),
            _ => None,
        };
        if let Some(x) = what {
            self.stylize(move |_, _, _| vec![x.clone()]);
            return None;
        }
        match a {
            Action::Indent(d) => {
                let v = self.ranges();
                let cells = self.cells_in(&v);
                self.edit_group_apart(cells, move |e, l, i| e.indent_by(l, i, &v, d.signum() as i32), |_, _| ());
            }
            Action::Borders(k) if k >= calc_quick::FIRST_BORDER => self.more_borders(k),
            Action::Borders(k) => {
                let v = self.ranges();
                self.stylize(move |n, f, c| {
                let r = v[n];
                let (i, d, a, b) = (c == r.c0, c == r.c1, f == r.f0, f == r.f1);
                let on = |x: bool| x.then_some(true);
                vec![Restyle::Borders(match k {
                    0 => [Some(true); 4],
                    1 => [on(i), on(d), on(a), on(b)],
                    2 => [None, None, None, on(b)],
                    3 => [None, None, on(a), None],
                    _ => [Some(false); 4],
                })]
                });
            }
            Action::Merge => {
                let v = self.sheet_view()?;
                let several = v.chosen_sheets().iter().any(|i| v.workbook.sheets.get(*i).is_some_and(|h| at_stake(&v.workbook, h, r) > 0));
                if several && self.can_edit() {
                    self.prompt = Some(file::Prompt {
                        de: Some(self.tabs[self.current].id),
                        text: "Varias de esas celdas tienen datos".into(),
                        detail: "Al combinarlas queda una sola celda.".into(),
                        buttons: vec![("Dejar solo el primero", Action::MergeNow(false)), ("Juntar los textos", Action::MergeNow(true)), ("Cancelar", Action::Cancelled)],
                    });
                    return None;
                }
                let on = h.merged.iter().any(|m| ::spreadsheet::areas::inside(*m, r));
                let cells = self.cells_in(&[r]);
                self.edit_group_apart(cells, move |e, l, i| if on { e.merge(l, i, r) } else { e.merge_keeping(l, i, r, Keep::First) }, |_, _| ());
            }
            Action::MergeNow(all) => {
                let cells = self.cells_in(&[r]);
                self.edit_group_apart(cells, move |e, l, i| e.merge_keeping(l, i, r, if all { Keep::Joined } else { Keep::First }), |_, _| ());
            }
            Action::Backspace => {
                let ranges = self.ranges();
                let cells = self.cells_in(&ranges);
                self.edit_group_apart(cells, move |e, l, i| if e.delete_checkboxes(l, i, &ranges)? { Ok(()) } else if ranges.len() > 1 { e.delete_many(l, i, &ranges) } else { e.delete(l, i, r) }, |_, _| ());
            }
            Action::Rows(d) | Action::Columns(d) => {
                let rows = matches!(a, Action::Rows(_));
                let (en, n) = if rows { (r.f0, r.f1 - r.f0 + 1) } else { (r.c0, r.c1 - r.c0 + 1) };
                let max = if rows { MAX_ROWS } else { MAX_COLS };
                if n == max {
                    self.notify("Selecciona solo las filas o columnas que quieras cambiar");
                    return None;
                }
                if d < 0 {
                    self.remove_selected(rows);
                    return None;
                }
                if self.several() {
                    return None;
                }
                let (axis, en) = (if rows { Axis2::Rows } else { Axis2::Columns }, if d == 2 { en + n } else { en });
                self.internal = None;
                self.edit_group(|e, l, i| e.insert_formatted(l, i, axis, en, n));
            }
            Action::Hide(rows, hidden) => {
                self.hide_spans(rows, hidden);
            }
            Action::Sort(desc) => {
                // With a single cell, the block of data around it.
                let one = (r.f0, r.c0) == (r.f1, r.c1);
                let v = self.sheet_view()?;
                let t = block(&v.workbook, &h, f, c);
                let z = if one { t } else { under_titles(&v.workbook, &h, r) };
                // Sorting only some columns would break apart the rows of a table.
                let inside = r.f0 <= t.f1 && r.f1 >= t.f0;
                if !one && inside && (r.c0 > t.c0 || r.c1 < t.c1) {
                    self.prompt = Some(file::Prompt {
                        de: Some(self.tabs[self.current].id),
                        text: "Hay datos al lado de lo seleccionado".into(),
                        detail: "Si ordenas solo la selección, sus filas dejarán de casar con el resto.".into(),
                        buttons: vec![("Ordenar toda la tabla", Action::SortNow(desc, true)), ("Solo la selección", Action::SortNow(desc, false)), ("Cancelar", Action::Cancelled)],
                    });
                    return None;
                }
                let cells = self.cells_in(&[z]);
                self.edit_apart(cells, move |e, l| e.sort(l, sheet, z, c, desc), |_, _| ());
            }
            // One of a pivot table goes with it, and leaves its totals out.
            Action::Chart(kind) if ::spreadsheet::pivot_charts::suits(kind as usize) && self.on_pivot().is_some() => self.pivot_chart(kind, false),
            Action::Chart(kind) => {
                // With a single cell, all the data around it.
                let z = match self.ranges() {
                    v if v.len() > 1 => v,
                    _ if (r.f0, r.c0) == (r.f1, r.c1) => vec![drawn_block(&h, f, c)],
                    _ => vec![r],
                };
                let i = self.edit(|e, v| e.insert_chart_of(&mut v.workbook, sheet, &z, kind as usize))?;
                let v = self.sheet_view()?;
                v.reveal_object(i);
                v.selected = Some(i);
                self.tell_repeated_slices(i);
            }
            Action::RemoveObject => {
                self.remove_picks();
            }
            Action::SortNow(desc, table) => {
                let v = self.sheet_view()?;
                let z = if table { block(&v.workbook, &h, f, c) } else { under_titles(&v.workbook, &h, r) };
                let cells = self.cells_in(&[z]);
                self.edit_apart(cells, move |e, l| e.sort(l, sheet, z, c, desc), |_, _| ());
            }
            Action::Page(q) => {
                self.edit(|e, v| e.page(&mut v.workbook, sheet, q));
            }
            Action::Freeze => {
                let left = self.leave_pages();
                // What was frozen could not be seen: it is there again.
                if !left || h.frozen == (0, 0) {
                    let (f, c) = if h.frozen != (0, 0) { (0, 0) } else if (f, c) == (0, 0) { (1, 0) } else { (f, c) };
                    self.edit(|e, v| e.freeze(&mut v.workbook, sheet, f, c));
                }
                self.tell_pages_left(left);
            }
            Action::Sum => self.autosum(r, (f, c), "SUM"),
            Action::NewSheet => {
                if let Some(i) = self.edit(|e, v| e.add_sheet(&mut v.workbook, v.idx)) {
                    if let Some(v) = self.sheet_view() {
                        v.go_to_sheet(i);
                    }
                }
            }
            Action::RemoveSheet(i) => {
                let n = names.get(i)?.clone();
                if self.edit(|e, v| e.remove_sheet(&mut v.workbook, i)).is_some() {
                    self.notify(trf!("Hoja «{}» eliminada (Ctrl+Z la recupera)", n));
                }
            }
            Action::RenameSheet(i) => {
                let n = names.get(i)?.clone();
                if self.can_edit() {
                    let mut c = TextField::new(&n);
                    c.all();
                    self.sheet_name = Some((i, c));
                }
            }
            _ => {}
        }
        None
    }
    /// Keys specific to a sheet. Returns whether it was one of them.
    pub(super) fn sheet_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> bool {
        let Some((_, r, _)) = self.active() else { return false };
        if self.opens_shape_text(k, m, text) || self.objects_key(k, m) || self.control_key(k, m) {
            return true;
        }
        if !m.ctrl {
            if let Some(v) = self.sheet_view() {
                v.selected = None;
            }
        }
        match k {
            _ if self.sheet_shortcut(k, m) || self.cells_key(k, m) => {}
            // Enter puts what is marked as copied, and that is all of it.
            Key::Enter if !m.ctrl && !m.alt && !m.shift && self.internal.as_ref().is_some_and(|c| c.0 == self.tabs[self.current].id) => {
                let t = self.internal.as_ref().map(|c| c.1.text.clone()).unwrap_or_default();
                self.paste_sheet(&t, false);
                self.internal = None;
                self.mark();
            }
            Key::F2 => {
                self.start_cell(None);
            }
            Key::Delete => {
                self.sheet_cmd(Action::Backspace);
            }
            Key::Backspace => {
                self.start_cell(Some(""));
            }
            // Ctrl+Shift++ and Ctrl+- belong to zoom; Alt+= sums.
            Key::Char('=' | '0') if m.alt => {
                self.sheet_cmd(Action::Sum);
            }
            Key::Char(';' | ',') if m.ctrl => {
                self.write_today();
            }
            Key::Tab if !m.shift && !m.ctrl && !m.alt && self.tab_in_cells() => {}
            Key::Enter | Key::Tab if (r.f0, r.c0) != (r.f1, r.c1) => return false,
            Key::Char(x) if !m.ctrl && !m.alt => {
                if x == ' ' && !m.shift {
                    let v = self.ranges();
                    if self.tick(v) {
                        return true;
                    }
                }
                let t: String = text.unwrap_or("").chars().filter(|c| !c.is_control()).collect();
                let t = if t.is_empty() && x == ' ' { " ".into() } else { t };
                if t.is_empty() {
                    return false;
                }
                if self.start_cell(Some(&t)) {
                    self.autoinput_after_key(k, Some(&t));
                }
            }
            _ => return false,
        }
        true
    }
    /// The date of today in the cell.
    pub(super) fn write_today(&mut self) {
        let Some((sheet, r, (_, c))) = self.active() else { return };
        let d = ::spreadsheet::eval::today(false) as i64;
        let today = ooxml::format::format_value(d as f64, ooxml::regional::current().short_date, false).text;
        self.edit(|ed, v| ed.write(&mut v.workbook, sheet, vec![(r.f0, c, today)]));
    }
    pub(super) fn type_in_cell(&mut self, s: &str) {
        if let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) {
            c.field.insert(s);
            c.arrowhead = None;
        }
        self.follow_letters();
        self.mark();
    }
    /// The cell being typed, on top of the sheet, and the functions that could be completed.
    pub(super) fn paint_over_sheet(&mut self, o: &mut Vec<Command>, t: &Theme) {
        if let Some(View::Sheet(v)) = self.view() {
            self.compose.field = v.writing_caret().or(self.compose.field);
        }
        let Some(p) = self.tabs.get(self.current) else { return };
        let (View::Sheet(v), Some(c)) = (&p.view, &p.cell) else { return };
        // Pointing at another sheet, what the function takes is still seen, under the bar.
        let Some(h) = v.sheet().filter(|_| v.idx == c.sheet) else { return self.paint_formula_help(o, t, None) };
        let (f, col) = c.pos;
        let b = v.seen(v.bbox(h.merged_at(f, col).unwrap_or(Range::single(f, col))));
        let z = if v.is_split() { v.seen(v.cells_area()) } else { v.body() };
        if b[0] >= z[0] + z[2] || b[1] >= z[1] + z[3] || b[0] + b[2] <= z[0] || b[1] + b[3] <= z[1] {
            return self.paint_formula_help(o, t, None);
        }
        if c.rich.is_some() {
            let zoom = v.zoom();
            return self.paint_rich_cell(o, b, z, zoom, t);
        }
        let fu = v.workbook.styles.font(v.workbook.styles.style(h.style(f, col))).clone();
        let (size, field) = ((fu.size * 96. / 72. * v.zoom()).clamp(6., 200.), c.field.clone());
        let named = c.named.clone();
        let face = self.fonts.find(&fu.name, fu.bold, fu.italic);
        let width = field.text.split('\n').map(|l| self.fonts.width(&face, l) * size).fold(0f32, f32::max) + 12.;
        let n = field.text.matches('\n').count() + 1;
        let w = b[2].max(width).min(z[0] + z[2] - b[0]).max(30.);
        let h = b[3].max(n as f32 * face.height() * size + 4.).min((z[1] + z[3] - b[1]).max(16.));
        o.push(Command::Clip { x: z[0] - 2., y: z[1] - 2., w: z[2] + 2., h: z[3] + 2. });
        o.push(Command::Rect { x: b[0], y: b[1], w, h, color: t.field });
        let bbox = [b[0] + 4., b[1], w - 8., h];
        self.tints = named;
        let e = self.paint_field(o, &field, bbox, &face, size, t.text, t);
        self.tints.clear();
        self.underline_field(o, &field.text, &e, Some(field.cur), None);
        o.extend(render::frame(b[0] - 1., b[1] - 1., w + 1., h + 1., 2., t.accent));
        o.push(Command::EndClip);
        self.drawn_fields.push((FieldId::Cell, e));
        self.areas.push(([b[0], b[1], w, h], Action::TextField(FieldId::Cell)));
        self.paint_formula_help(o, t, Some([b[0], b[1], w, h]));
    }
    pub(super) fn appearance(&mut self) -> Option<bar::Appearance> {
        if let Some(View::Word(v)) = self.view() {
            return Some(v.appearance());
        }
        if let Some(View::Slides(v)) = self.view() {
            return Some(v.appearance());
        }
        let p = self.tabs.get(self.current)?;
        let can = p.editor.as_ref().map_or((false, false), |e| e.can());
        let (_, _, (f, c)) = self.active()?;
        let v = self.sheet_view()?;
        let h = v.sheet()?;
        let e = v.workbook.styles.style(h.style(f, c));
        let fu = v.workbook.styles.font(e);
        let k = v.workbook.styles.format(h.style(f, c));
        let format = if k.is_general() {
            "General"
        } else if k.is_text() {
            "Texto"
        } else if k.is_date() {
            if k.code().contains(['d', 'y']) { "Fecha" } else { "Hora" }
        } else if k.is_percent() {
            "Porcentaje"
        } else if k.code().contains("E+") {
            "Científico"
        } else if k.code().contains("?/") {
            "Fracción"
        } else if k.code().contains(['€', '$', '£']) {
            "Moneda"
        } else {
            "Número"
        };
        let mut a = bar::Appearance {
            font: fu.name.clone(),
            size: fu.size,
            bold: fu.bold,
            italic: fu.italic,
            strike: fu.strike,
            position: fu.position,
            underline: fu.underline,
            color: fu.color,
            fill: e.fill,
            align: match e.h {
                HAlign::Left => 0,
                HAlign::Center => 1,
                HAlign::Right => 2,
                _ => 9,
            },
            v_align: Some(match e.v {
                VAlign::Top => 0,
                VAlign::Center => 1,
                VAlign::Bottom => 2,
            }),
            wrap_text: e.wrap_text,
            merged_at: h.merged_at(f, c).is_some(),
            format: format.into(),
            paragraph: None,
            list: 0,
            can,
            rtl: None,
        };
        self.show_letters(&mut a);
        if self.is_editing() {
            a.can = self.typed_can();
        }
        self.show_shape_letters(&mut a);
        Some(a)
    }
    pub(super) fn content_menu(&mut self, x: f32, y: f32) {
        if self.is_presentation() {
            return self.slides_menu(x, y);
        }
        let mut v = vec![op("Cortar", "Ctrl+X", Action::Cut), op("Copiar", "Ctrl+C", Action::Copy), op("Pegar", "Ctrl+V", Action::Paste)];
        if let Some(View::Word(vw)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            if !vw.in_selection(x, y) {
                vw.press(x, y, false, 1);
            }
            let _ = self.prepare_word();
            v.extend([op("Pegar sin formato", "Ctrl+Mayús+V", Action::PasteValues), rule(), op("Seleccionar todo", "Ctrl+A", Action::All), op("Quitar formato", "", Action::ClearFormat), op("Tachado", "Ctrl+5", Action::Strike)]);
            if matches!(self.view(), Some(View::Word(v)) if v.in_table()) {
                v.extend(super::word::table_options());
            }
            v.extend(self.writer_context());
            v.extend(self.text_entries());
            v.extend(self.synonym_entries());
            return self.open_menu(x, y, v);
        }
        if self.control_menu(x, y) {
            return;
        }
        // The menu opens at the mouse; the sheet is asked where it has it.
        let (sx, rtl) = (self.sheet_x(x, y), self.sheet_rtl());
        let Some(vh) = self.sheet_view() else { return };
        if let Some(i) = vh.object_at(sx, y) {
            let mut picks = vh.picks();
            let item = ::spreadsheet::objects_many::Item::Object(i);
            // One of several stays with them.
            if !picks.contains(&item) {
                picks.clear();
            }
            picks.retain(|x| *x != item);
            picks.push(item);
            vh.pick(picks);
            v.push(rule());
            v.extend(self.object_options(i));
            if self.on_shape() {
                v.push(op("Editar la forma…", "", Action::Data(super::data::DataAction::Tool(super::data_tools::Tool::EditShape))));
                v.push(super::shared::usual::entry());
            }
            if self.chosen_slicer().is_some() {
                v.push(super::slicers::settings_entry());
            }
            v.extend(self.arrange_entries());
            v.push(op("Eliminar", "Supr", Action::RemoveObject));
            return self.open_menu(x, y, v);
        }
        let Some((f, c)) = vh.place(sx, y) else { return };
        let Some((r, _)) = vh.selection() else { return };
        // Outside the selection, what was clicked is selected.
        let r = vh.selections().into_iter().find(|r| r.contains(f.unwrap_or(r.f0), c.unwrap_or(r.c0))).unwrap_or(r);
        if !r.contains(f.unwrap_or(r.f0), c.unwrap_or(r.c0)) || f.is_none() && r.f1 - r.f0 < MAX_ROWS - 1 || c.is_none() && r.c1 - r.c0 < MAX_COLS - 1 {
            vh.press(sx, y, false);
        }
        let frozen = vh.sheet().is_some_and(|h| h.frozen != (0, 0));
        v.extend(self.paste_entries());
        v.extend([op("Borrar contenido", "Supr", Action::Backspace), op("Formato de celdas…", "Ctrl+1", Action::Dialog(super::dialog::Act::Open(super::dialog::Open::Format))), op("Quitar formato", "", Action::ClearFormat)]);
        self.cell_options(&mut v);
        v.extend(self.pivot_options());
        if c.is_some() || f.is_some() && c.is_none() {
            if f.is_some() {
                v.extend([op("Insertar filas encima", "", Action::Rows(1)), op("Insertar filas debajo", "", Action::Rows(2)), op("Eliminar filas", "", Action::Rows(-1))]);
            }
        }
        if c.is_some() {
            v.extend([op("Insertar columnas a la izquierda", "", Action::Columns(if rtl { 2 } else { 1 })), op("Insertar columnas a la derecha", "", Action::Columns(if rtl { 1 } else { 2 })), op("Eliminar columnas", "", Action::Columns(-1))]);
        }
        v.push(rule());
        if f.is_none() || c.is_none() {
            let rows = f.is_some();
            v.extend(Self::size_entries(rows));
        } else {
            v.extend([super::calc_cells::entry("Insertar celdas…", "Ctrl+Mayús++", CellsOp::Insert), super::calc_cells::entry("Eliminar celdas…", "Ctrl+Mayús+-", CellsOp::Delete), rule()]);
            v.extend(Self::cell_entries());
        }
        let filtered = self.filtered_here();
        v.extend([
            op(self.sort_name(false), "", Action::Sort(false)),
            op(self.sort_name(true), "", Action::Sort(true)),
            op(if filtered { "Quitar el filtro" } else { "Filtrar" }, "Ctrl+Mayús+L", Action::Filter),
            Self::filter_like_entry(),
            op("Insertar gráfico…", "", Action::ChartMenu),
            op("Combinar o separar celdas", "", Action::Merge),
            op("Alinear arriba", "", Action::VAlign(0)),
            op("Centrar en vertical", "", Action::VAlign(1)),
            op("Alinear abajo", "", Action::VAlign(2)),
            op(if frozen { "Movilizar filas y columnas" } else { "Inmovilizar hasta aquí" }, "", Action::Freeze),
            self.split_menu_entry(),
        ]);
        self.open_menu(x, y, v);
    }
    /// Replaces the found text with another.
    pub(super) fn replace(&mut self, all: bool) {
        let (Some(de), Some(a)) = (self.query.as_ref().map(|b| b.text.clone()), self.replacement.as_ref().map(|r| r.text.clone())) else { return };
        if self.searching.is_none() && matches!(self.view(), Some(View::Word(_))) {
            return self.word_replace(&a, all);
        }
        if self.selection_moved() {
            return;
        }
        let look = self.shared.new_format.clone();
        if self.searching.is_some() || de.is_empty() && (self.shared.format.empty() || a.is_empty() && look.empty()) {
            return;
        }
        if matches!(self.view(), Some(View::Slides(_))) {
            return self.slides_replace(&a, &look, all);
        }
        self.sheet_replace(&a, &look, all);
    }
    pub(super) fn confirm_name(&mut self) {
        let Some((i, c)) = self.sheet_name.take() else { return };
        self.edit(|e, v| e.rename(&mut v.workbook, i, c.text.trim()));
    }
    /// Under the numbers, or beside them, with a function: SUM, AVERAGE…
    pub(super) fn sheet_total(&mut self, name: &str) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        if let Some((_, r, at)) = self.active() {
            self.autosum(r, at, name);
        }
    }
    fn autosum(&mut self, r: Range, (f, c): (u32, u32), name: &str) {
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let single = (r.f0, r.c0) == (r.f1, r.c1) || h.merged_at(f, c) == Some(r);
        if !single && r.f1 < MAX_ROWS - 1 && r.c1 < MAX_COLS - 1 {
            let v: Vec<_> = totals(&h, r).into_iter().map(|(f, c, z)| (f, c, adding(name, &z))).collect();
            if v.is_empty() {
                return self.warn("No hay números que sumar en la selección ni junto a ella");
            }
            self.edit_group(|e, l, i| e.write(l, i, v.clone()));
            return;
        }
        let t = above(&h, f, c).or_else(|| beside(&h, f, c)).unwrap_or_default();
        if self.start_cell(Some(&adding(name, &t))) {
            if let Some(e) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) {
                let n = e.field.text.len() - 1;
                e.field.set(n, false);
            }
        }
    }
}

/// The numbers before a place of a column or of a row, up to it: the blank cells between them and the
/// place are skipped, at once those after `used`, where the sheet has no more. After a subtotal only what it does
/// not add yet, and right after one, the subtotals.
fn numbers_before<'a>(to: u32, used: u32, cell: impl Fn(u32) -> Option<&'a ::spreadsheet::Cell>, subtotal: impl Fn(u32) -> bool) -> Option<Vec<(u32, u32)>> {
    let kind = |k: u32| cell(k).map_or(Kind::Blank, |x| x.kind);
    let mut e = to.min(used);
    while e > 0 && kind(e - 1) == Kind::Blank {
        e -= 1;
    }
    let mut a = e;
    let adds = |k: u32| cell(k).is_some_and(|x| x.formula) && subtotal(k);
    let last = e > 0 && adds(e - 1);
    let mut found = vec![];
    while a > 0 && kind(a - 1) == Kind::Num && found.len() < 60 {
        if adds(a - 1) {
            if !last {
                break;
            }
            found.push((a - 1, a - 1));
        }
        a -= 1;
    }
    if last {
        found.reverse();
        return Some(found);
    }
    (a < e).then(|| vec![(a, to - 1)])
}
/// The numbers over a cell that its total takes.
fn above(h: &::spreadsheet::Sheet, f: u32, c: u32) -> Option<Vec<Range>> {
    above_from(h, f, c, h.used.0)
}
/// The same, knowing that there is nothing from the row `used` to it.
fn above_from(h: &::spreadsheet::Sheet, f: u32, c: u32, used: u32) -> Option<Vec<Range>> {
    let v = numbers_before(f, used, |k| h.cell(k, c), |k| subtotal(h, k, c, false))?;
    Some(v.into_iter().map(|(a, b)| Range { f0: a, c0: c, f1: b, c1: c }).collect())
}
/// The numbers on the left of a cell that its total takes.
fn beside(h: &::spreadsheet::Sheet, f: u32, c: u32) -> Option<Vec<Range>> {
    beside_from(h, f, c, h.used.1)
}
fn beside_from(h: &::spreadsheet::Sheet, f: u32, c: u32, used: u32) -> Option<Vec<Range>> {
    let v = numbers_before(c, used, |k| h.cell(f, k), |k| subtotal(h, f, k, true))?;
    Some(v.into_iter().map(|(a, b)| Range { f0: f, c0: a, f1: f, c1: b }).collect())
}
/// The totals of a selection that is all blank: each row adds what it has on its left, or each column
/// what it has over it, whichever goes along the selection; only the first of its columns or rows has them.
fn totals_in_blanks(h: &::spreadsheet::Sheet, r: Range) -> Vec<(u32, u32, Vec<Range>)> {
    // Only the columns, or the rows, that have something before, and where it ends: the selection may be a whole
    // row at the end of the sheet.
    let ends = |before: Option<Range>, down: bool| {
        let mut v = std::collections::BTreeMap::new();
        for (f, x) in before.into_iter().flat_map(|b| h.in_range(b)).filter(|x| x.1.kind != Kind::Blank) {
            let (k, at) = if down { (x.col as u32, f) } else { (f, x.col as u32) };
            let end: &mut u32 = v.entry(k).or_default();
            *end = (at + 1).max(*end);
        }
        v
    };
    let under = || ends(r.f0.checked_sub(1).map(|f1| Range { f0: 0, f1, ..r }), true).into_iter().filter_map(|(c, end)| Some((r.f0, c, above_from(h, r.f0, c, end)?))).collect::<Vec<_>>();
    let along = || {
        let mut v: Vec<_> = ends(r.c0.checked_sub(1).map(|c1| Range { c0: 0, c1, ..r }), false).into_iter().filter_map(|(f, end)| Some((f, r.c0, beside_from(h, f, r.c0, end)?))).collect();
        // One that begins with blanks adds from the same column as the others.
        let first = v.iter().filter(|x| x.2.len() == 1).map(|x| x.2[0].c0).min().unwrap_or(0);
        for (f, _, z) in v.iter_mut().filter(|x| x.2.len() == 1) {
            if (first..z[0].c0).all(|c| h.cell(*f, c).is_none_or(|x| x.kind == Kind::Blank)) {
                z[0].c0 = first;
            }
        }
        v
    };
    let (one, other): (&dyn Fn() -> Vec<_>, &dyn Fn() -> Vec<_>) = if r.c0 == r.c1 { (&along, &under) } else { (&under, &along) };
    Some(one()).filter(|v| !v.is_empty()).unwrap_or_else(other)
}
/// A formula with a function of those cells, as the locale writes it.
fn adding(name: &str, v: &[Range]) -> String {
    let v: Vec<String> = v.iter().map(|r| r.a1()).collect();
    format!("={}", ::spreadsheet::functions::to_local(&format!("{name}({})", v.join(","))))
}
/// Whether a cell adds others of its column over it, or of its row on its left.
fn subtotal(h: &::spreadsheet::Sheet, f: u32, c: u32, across: bool) -> bool {
    let Some(t) = h.formula(f, c) else { return false };
    let own = |r: Range| if across { r.f0 == f && r.f1 == f && r.c1 < c } else { r.c0 == c && r.c1 == c && r.f1 < f };
    t.strip_prefix("SUM(").and_then(|t| t.strip_suffix(')')).is_some_and(|t| t.split(',').all(|r| Range::read(r).is_some_and(own)))
}
/// Where the totals of a selection go and what each one adds: in the last row if it is blank,
/// and otherwise in the first blank one below. Columns without numbers have none. If the last
/// column is blank, the rows are added there, and with both blank, everything. If all is blank, what
/// is beside it.
fn totals(h: &::spreadsheet::Sheet, r: Range) -> Vec<(u32, u32, Vec<Range>)> {
    let blank = |f: u32| h.in_range(Range { f0: f, f1: f, ..r }).all(|x| x.1.kind == Kind::Blank);
    if r.c0 < r.c1 && h.in_range(Range { c0: r.c1, ..r }).all(|x| x.1.kind == Kind::Blank) {
        let data = Range { c1: r.c1 - 1, ..r };
        let mut rows: Vec<u32> = h.in_range(data).filter(|x| x.1.kind == Kind::Num).map(|x| x.0).collect();
        rows.dedup();
        if !rows.is_empty() {
            let across = |f: u32| (f, r.c1, vec![Range { f0: f, f1: f, ..data }]);
            let mut v: Vec<_> = rows.into_iter().map(across).collect();
            if r.f0 < r.f1 && blank(r.f1) {
                v.extend(totals(h, data));
                v.push(across(r.f1));
            }
            return v;
        }
    }
    if h.in_range(r).all(|x| x.1.kind == Kind::Blank) {
        return totals_in_blanks(h, r);
    }
    let (end, at) = if r.f0 < r.f1 && blank(r.f1) { (r.f1 - 1, Some(r.f1)) } else { (r.f1, (r.f1 + 1..MAX_ROWS).find(|f| blank(*f))) };
    let Some(at) = at else { return vec![] };
    let mut with: Vec<u32> = h.in_range(Range { f1: end, ..r }).filter(|x| x.1.kind == Kind::Num).map(|x| x.1.col as u32).collect();
    with.light_sort();
    with.dedup();
    with.into_iter().map(|c| (at, c, vec![Range { f0: r.f0, c0: c, f1: end, c1: c }])).collect()
}

pub(super) use ooxml::letter_sizes::{step as other_size, SIZES};
pub(super) const FONTS: [&str; 12] = ["Calibri", "Cambria", "Arial", "Times New Roman", "Courier New", "Georgia", "Verdana", "Tahoma", "Trebuchet MS", "Garamond", "Consolas", "Comic Sans MS"];
/// Name being typed right at the end of the text.
pub(super) fn word(t: &str) -> &str {
    let i = t.char_indices().rev().take_while(|(_, c)| c.is_alphabetic() || *c == '.').last().map_or(t.len(), |x| x.0);
    // After a digit or a `$` it is a reference.
    if t[..i].ends_with(|c: char| c.is_ascii_digit() || c == '$' || c == '!') { "" } else { &t[i..] }
}
pub(super) fn ends(d: (Option<u32>, Option<u32>)) -> Option<((u32, u32), (u32, u32))> {
    match d {
        (Some(f), Some(c)) => Some(((f, c), (f, c))),
        (None, Some(c)) => Some(((0, c), (MAX_ROWS - 1, c))),
        (Some(f), None) => Some(((f, 0), (f, MAX_COLS - 1))),
        _ => None,
    }
}
/// F4: the reference next to the cursor, or all of those between the two ends of `sel`, cycle through
/// `A1`, `$A$1`, `A$1` and `$A1`. One of whole columns or rows (`A:A`, `1:3`) has only two states.
/// Returns the text and where what changed is.
fn set_global(t: &str, sel: (usize, usize)) -> Option<(String, usize, usize)> {
    let one = |c: char| c.is_ascii_alphanumeric() || c == '$';
    let left = |i: usize, es: &dyn Fn(char) -> bool| t[..i].char_indices().rev().take_while(|x| es(x.1)).last().map_or(i, |x| x.0);
    let right = |i: usize, es: &dyn Fn(char) -> bool| t[i..].char_indices().find(|x| !es(x.1)).map_or(t.len(), |x| i + x.0);
    let lone = |r: &str| {
        let r = r.strip_prefix('$').unwrap_or(r);
        !r.is_empty() && r.len() < 8 && (r.bytes().all(|b| b.is_ascii_alphabetic()) || r.bytes().all(|b| b.is_ascii_digit()))
    };
    let (mut a, mut b) = (left(sel.0, &one), right(sel.1, &one));
    if sel.0 == sel.1 && lone(&t[a..b]) {
        // Half of `A:A`: the other half goes with it.
        let whole = |c: char| one(c) || c == ':';
        let (x, y) = (left(a, &whole), right(b, &whole));
        if t[y..].starts_with('!') || t[x..y].split_once(':').is_none_or(|(p, q)| !lone(p) || !lone(q)) {
            return None;
        }
        (a, b) = (x, y);
    }
    let (mut n, mut i, mut state, mut quote) = (String::new(), a, None, None);
    while let Some(c) = t[i..b].chars().next() {
        let end = if one(c) { right(i, &one).min(b) } else { i + c.len_utf8() };
        let r = &t[i..end];
        // Not in a text or the name of a sheet, nor the name of a function or a part of a longer one.
        let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '!' | '(' | '[');
        let apart = quote.is_none() && !t[end..].starts_with(part) && !t[..i].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '['));
        if matches!(c, '"' | '\'') && quote.is_none_or(|q| q == c) {
            quote = if quote.is_some() { None } else { Some(c) };
        }
        let bare = r.replace('$', "");
        let sheets = t[end..].strip_prefix(':').is_some_and(|x| x.trim_start_matches(one).starts_with('!'));
        let columns = lone(r) && !sheets && (t[..i].ends_with(':') || t[end..].starts_with(':'));
        if !one(c) || !apart || sheets || !columns && ::spreadsheet::cell_ref(r).is_none() {
            n += r;
        } else {
            let (x, y) = *state.get_or_insert_with(|| match (r.starts_with('$'), r[1..].contains('$')) {
                (true, _) if columns => ("", ""),
                (false, false) => ("$", "$"),
                (true, true) => ("", "$"),
                (false, true) => ("$", ""),
                (true, false) => ("", ""),
            });
            let row = bare.find(|c: char| c.is_ascii_digit()).unwrap_or(bare.len());
            let y = if columns { "" } else { y };
            n += &format!("{x}{}{y}{}", bare[..row].to_uppercase(), &bare[row..]);
        }
        i = end;
    }
    state?;
    let end = a + n.len();
    Some((format!("{}{n}{}", &t[..a], &t[b..]), a, end))
}
/// Block of cells with data around one.
pub(super) fn whole_block(h: &::spreadsheet::Sheet, f: u32, c: u32) -> Range {
    let mut r = Range::single(f, c);
    let any = |r: Range| h.in_range(r).any(|x| x.1.kind != Kind::Blank);
    // The rows in one go: looking at a column costs as much as there are rows.
    loop {
        let a = r;
        while r.f0 > 0 && any(Range { f0: r.f0 - 1, f1: r.f0 - 1, ..r }) {
            r.f0 -= 1;
        }
        while r.f1 + 1 < MAX_ROWS && any(Range { f0: r.f1 + 1, f1: r.f1 + 1, ..r }) {
            r.f1 += 1;
        }
        if r.c0 > 0 && any(Range { c0: r.c0 - 1, c1: r.c0 - 1, ..r }) {
            r.c0 -= 1;
        }
        if r.c1 + 1 < MAX_COLS && any(Range { c0: r.c1 + 1, c1: r.c1 + 1, ..r }) {
            r.c1 += 1;
        }
        if a == r {
            break;
        }
    }
    r
}
/// The same for a chart: the totals of a table are not one more point.
pub(super) fn drawn_block(h: &::spreadsheet::Sheet, f: u32, c: u32) -> Range {
    match h.tables.iter().find(|t| t.totals && t.range.f1 > t.range.f0 && t.range.contains(f, c)) {
        Some(t) => Range { f1: t.range.f1 - 1, ..t.range },
        None => whole_block(h, f, c),
    }
}
/// The same without the row of titles, and in a table, only its data.
fn block(l: &::spreadsheet::Workbook, h: &::spreadsheet::Sheet, f: u32, c: u32) -> Range {
    if let Some(t) = h.tables.iter().find(|t| t.range.contains(f, c)) {
        let r = Range { f0: t.range.f0 + t.header as u32, f1: t.range.f1 - (t.totals && t.range.f1 > t.range.f0) as u32, ..t.range };
        return Range { f1: r.f1.max(r.f0), ..r };
    }
    under_titles(l, h, whole_block(h, f, c))
}
/// A range without its row of titles, if it has one.
fn under_titles(l: &::spreadsheet::Workbook, h: &::spreadsheet::Sheet, r: Range) -> Range {
    Range { f0: r.f0 + l.has_titles(h, r) as u32, ..r }
}
/// Replaces case-insensitively, the way the box searches.
#[cfg(test)]
pub(super) fn change(t: &str, de: &str, a: &str) -> String {
    let needle: Vec<char> = de.chars().flat_map(char::to_lowercase).collect();
    // Each character in lower case with the piece it comes from.
    let v: Vec<(char, usize, usize)> = t.char_indices().flat_map(|(i, c)| c.to_lowercase().map(move |m| (m, i, i + c.len_utf8()))).collect();
    let (mut o, mut i, mut end) = (String::new(), 0, 0);
    while i < v.len() {
        if !needle.is_empty() && i + needle.len() <= v.len() && needle.iter().zip(&v[i..]).all(|(a, b)| *a == b.0) && v[i].1 >= end {
            o += &t[end..v[i].1];
            o += a;
            end = v[i + needle.len() - 1].2;
            i += needle.len();
        } else {
            i += 1;
        }
    }
    o + &t[end..]
}
#[cfg(test)]
mod text_tests {
    use super::*;
    #[test]
    fn absolute_refs_and_words() {
        let mut t = "=SUMA(B12;C3)".to_string();
        let mut v = vec![];
        for _ in 0..4 {
            let (n, _, _) = set_global(&t, (8, 8)).unwrap();
            v.push(n[6..n.find(';').unwrap()].to_string());
            t = n;
        }
        assert_eq!(v, ["$B$12", "B$12", "$B12", "B12"]);
        // A range just pointed at, or a piece of the formula, all at once.
        let f4 = |t: &str, a: usize, b: usize| set_global(t, (a, b)).map(|x| x.0);
        assert_eq!(f4("=SUMA(B4:AF4", 6, 12).as_deref(), Some("=SUMA($B$4:$AF$4"));
        assert_eq!(f4("=SUMA($B$4:$AF$4", 6, 16).as_deref(), Some("=SUMA(B$4:AF$4"));
        assert_eq!(f4("='ene 25'!A1:B2+ENE25!C3&\"D4\"", 0, 28).as_deref(), Some("='ene 25'!$A$1:$B$2+ENE25!$C$3&\"D4\""));
        // Typed, only the end the cursor is at.
        assert_eq!(f4("=SUMA(B4:AF4", 12, 12).as_deref(), Some("=SUMA(B4:$AF$4"));
        // Whole columns and rows.
        assert_eq!(f4("=SUMA(Hoja1!A:B)", 15, 15).as_deref(), Some("=SUMA(Hoja1!$A:$B)"));
        assert_eq!(f4("=SUMA(Hoja1!$A:$B)", 6, 17).as_deref(), Some("=SUMA(Hoja1!A:B)"));
        assert_eq!(f4("=SUMA(1:3)", 9, 9).as_deref(), Some("=SUMA($1:$3)"));
        // The sheets of a 3D reference are not columns.
        assert_eq!(f4("=SUMA(Ene:Dic!B4)", 0, 17).as_deref(), Some("=SUMA(Ene:Dic!$B$4)"));
        assert_eq!((f4("=SUMA(", 5, 5), f4("=12", 3, 3), f4("=LOG10(2)", 0, 9), f4("=Ene:Dic!", 6, 6)), (None, None, None, None));
        assert_eq!((word("=A1+PROM"), word("=B$SU"), word("=A1")), ("PROM", "", ""));
        assert_eq!(change("Año año AÑOS", "AÑO", "x"), "x x xS");
        assert_eq!((other_size(11., 1), other_size(11., -1), other_size(6., -1)), (12., 10., 6.));
    }
}
