//! Commands on the cells of a sheet: several ranges at once, making room and closing it,
//! dragging a range to another place, sizes, filling, and Calc's own shortcuts.
use super::calc_tools::CalcAct;
use super::dialog::Act;
use super::*;
use ::spreadsheet::areas;
use ::spreadsheet::cells::{Look, Side, Size};
use ::spreadsheet::edit::{Axis2, Editor};
use ::spreadsheet::{Range, Restyle, MAX_COLS, MAX_ROWS};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum CellsOp {
    Menu,
    /// Dialogs: which way the cells go, and a size (`true` for rows).
    Insert,
    Delete,
    Size(bool),
    Optimal(bool),
    Shift { insert: bool, axis: Axis2 },
    Fill(Side),
    Series,
    Formulas,
    /// Column A on the right, or back on the left.
    RightToLeft,
    /// Freezes the first row (`true`) or the first column.
    FreezeFirst(bool),
    Recalculate,
    /// How the workbook is computed: the dialog, or by hand and by itself.
    Calculation,
    /// All the sheets are chosen at once, or only the one in view.
    Group(bool),
}
/// The entry of a menu that runs one of these.
pub(super) fn entry(text: &'static str, keys: &'static str, a: CellsOp) -> bar::Choice {
    op(text, keys, order(a))
}
pub(super) const fn order(a: CellsOp) -> Action {
    Action::Dialog(Act::Calc(CalcAct::Cells(a)))
}

struct CellBrush(Arc<Look>);
impl brush::Paint for CellBrush {
    fn paint(&self, app: &mut App) {
        let Some(sheet) = app.active().map(|a| a.0) else { return };
        let v = app.ranges();
        let (cells, look) = (app.cells_in(&v), self.0.clone());
        app.edit_apart(cells, move |e, l| {
            // A single place: what was painted is left selected.
            if let [r] = v[..] {
                return e.paint_format(l, sheet, r, &look).map(Some);
            }
            e.paint_formats(l, sheet, &v, &look).map(|_| None)
        }, |app, done| {
            if let (Some(r), Some(v)) = (done, app.sheet_view()) {
                v.choose(r);
            }
        });
    }
}

impl App {
    /// The format of what is selected, for the brush.
    pub(super) fn pick_cells(&self) -> Option<std::rc::Rc<dyn brush::Paint>> {
        let Some(View::Sheet(v)) = self.view() else { return None };
        let h = v.sheet()?;
        Some(std::rc::Rc::new(CellBrush(Arc::new(Look::of(&h, v.selection()?.0)))))
    }
    /// Selected ranges, the active one last.
    pub(super) fn ranges(&mut self) -> Vec<Range> {
        self.sheet_view().map(|v| v.selections()).unwrap_or_default()
    }
    /// The selected range, for what only works on one. With several, says so.
    fn only_range(&mut self) -> Option<(usize, Range, (u32, u32))> {
        if self.several() {
            return None;
        }
        self.active()
    }
    /// Several ranges are selected: warns that this does not work on them.
    pub(super) fn several(&mut self) -> bool {
        let several = self.sheet_view().is_some_and(|v| v.multi());
        if several {
            self.notify("Esto no se puede hacer con varios rangos a la vez");
        }
        several
    }
    /// Rows or columns of all the ranges.
    fn spans(&mut self, rows: bool) -> Vec<(u32, u32)> {
        areas::spans(&self.ranges(), rows)
    }
    pub(super) fn cells_op(&mut self, a: CellsOp) {
        if a == CellsOp::Menu {
            return self.cells_menu();
        }
        if a == CellsOp::Fill(Side::Down) && self.duplicate_picks() {
            return;
        }
        if let CellsOp::Group(all) = a {
            return self.group_sheets(all);
        }
        if a == CellsOp::Calculation {
            return self.open_calculation();
        }
        if a == CellsOp::Recalculate {
            self.confirm_cell(0, 0);
            self.edit(|e, v| e.recalculate(&mut v.workbook));
            return;
        }
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, r, _)) = self.active() else { return };
        match a {
            CellsOp::Menu | CellsOp::Recalculate | CellsOp::Calculation | CellsOp::Group(_) => {}
            CellsOp::Insert | CellsOp::Delete => {
                let insert = a == CellsOp::Insert;
                let Some((_, r, _)) = self.only_range() else { return };
                // Whole rows or columns leave nothing to ask.
                if r.c1 - r.c0 == MAX_COLS - 1 {
                    self.sheet_cmd(Action::Rows(if insert { 1 } else { -1 }));
                } else if r.f1 - r.f0 == MAX_ROWS - 1 {
                    self.sheet_cmd(Action::Columns(if insert { 1 } else { -1 }));
                } else {
                    self.open_move_cells(insert, r);
                }
            }
            CellsOp::Size(rows) => {
                let spans = self.spans(rows);
                self.open_size(rows, sheet, spans);
            }
            CellsOp::Optimal(true) => {
                let v = self.spans(true);
                self.edit_group(|e, l, i| e.heights_of(l, i, &v, Size::Optimal));
            }
            CellsOp::Optimal(false) => {
                let v = self.spans(false);
                self.optimal_widths(&v);
            }
            CellsOp::Shift { insert, axis } => {
                let Some((_, r, _)) = self.only_range() else { return };
                self.internal = None;
                // All those after them move.
                let cells = self.cells_in(&[if axis == Axis2::Rows { Range { f1: MAX_ROWS - 1, ..r } } else { Range { c1: MAX_COLS - 1, ..r } }]);
                self.edit_group_apart(cells.saturating_mul(5), move |e, l, i| if insert { e.insert_cells(l, i, r, axis) } else { e.remove_cells(l, i, r, axis) }, |_, _| ());
            }
            CellsOp::Fill(side) => self.fill_side(side),
            CellsOp::Series => self.dialog_action(Act::Open(dialog::Open::Series)),
            CellsOp::Formulas => {
                let on = self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| !h.show_formulas);
                self.edit(|e, v| e.show_formulas(&mut v.workbook, sheet, on));
            }
            CellsOp::RightToLeft => {
                let on = self.sheet_view().is_some_and(|v| !v.rtl());
                self.edit(|e, v| e.right_to_left(&mut v.workbook, sheet, on));
            }
            CellsOp::FreezeFirst(row) => {
                let left = self.leave_pages();
                let place = if row { (1, 0) } else { (0, 1) };
                let there = self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| h.frozen == place);
                // Again, it is taken away; but by pages it could not be seen.
                if !left || !there {
                    let place = if there { (0, 0) } else { place };
                    self.edit(|e, v| e.freeze(&mut v.workbook, sheet, place.0, place.1));
                }
                self.tell_pages_left(left);
            }
        }
        let _ = r;
    }
    fn fill_side(&mut self, side: Side) {
        let mut v = self.ranges();
        // A single row (or column) takes what is before it.
        for r in &mut v {
            match side {
                Side::Down if r.f0 == r.f1 && r.f0 > 0 => r.f0 -= 1,
                Side::Right if r.c0 == r.c1 && r.c0 > 0 => r.c0 -= 1,
                Side::Up if r.f0 == r.f1 && r.f1 + 1 < MAX_ROWS => r.f1 += 1,
                Side::Left if r.c0 == r.c1 && r.c1 + 1 < MAX_COLS => r.c1 += 1,
                _ => {}
            }
        }
        let (cells, filled) = (self.cells_in(&v), v.clone());
        self.edit_group_apart(cells, move |e, l, i| e.fill_sides(l, i, &v, side), move |app, _| app.grow_columns(&filled));
    }
    pub(super) fn optimal_widths(&mut self, v: &[(u32, u32)]) {
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let mut f = std::mem::take(&mut self.fonts);
        // Those after the last one in use have nothing to measure.
        let last = h.used.1.max(1) - 1;
        let w: Vec<(u32, u32, f32)> = self
            .sheet_view()
            .map(|s| v.iter().flat_map(|x| if x.0 == x.1 { x.0..=x.1 } else { x.0..=x.1.min(last) }).take(1000).filter(|c| h.width.size(*c) > 0.).map(|c| (c, c, s.autofit_width(c, &mut f))).collect())
            .unwrap_or_default();
        self.fonts = f;
        if !w.is_empty() {
            self.edit_group(|e, l, i| e.fitted_widths(l, i, &w));
        }
    }
    /// Hides rows or columns, or shows the hidden ones in the selection.
    pub(super) fn hide_spans(&mut self, rows: bool, hidden: bool) {
        let mut v = self.spans(rows);
        if !hidden {
            // With a single one, the hidden ones next to it.
            let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
            let axis = if rows { &h.height } else { &h.width };
            let max = if rows { MAX_ROWS } else { MAX_COLS };
            if let [(a, b)] = &mut v[..] {
                if a == b {
                    while *a > 0 && axis.size(*a - 1) == 0. {
                        *a -= 1;
                    }
                    while *b + 1 < max && axis.size(*b + 1) == 0. {
                        *b += 1;
                    }
                }
            }
        }
        self.edit_group(|e, l, i| e.show_rows(l, i, rows, &v, !hidden));
    }
    /// Deletes the selected rows or columns, together or not.
    pub(super) fn remove_selected(&mut self, rows: bool) {
        let v = self.spans(rows);
        self.internal = None;
        let whole = |a, b| if rows { Range { f0: a, f1: b, c0: 0, c1: MAX_COLS - 1 } } else { Range { f0: 0, f1: MAX_ROWS - 1, c0: a, c1: b } };
        let gone: Vec<Range> = v.iter().map(|x| whole(x.0, x.1)).collect();
        let (cells, first) = (self.cells_in(&gone), v.first().filter(|_| v.len() > 1).map(|x| whole(x.0, x.0)));
        self.edit_group_apart(cells, move |e, l, i| e.remove_spans(l, i, if rows { Axis2::Rows } else { Axis2::Columns }, &v), move |app, _| {
            if let Some((r, w)) = first.zip(app.sheet_view()) {
                w.choose(r);
            }
        });
    }

    // ---------- Mouse ----------

    /// A press on the selection: from its edge or its inside it is dragged somewhere else.
    /// With Ctrl, on other cells, it adds to the selection.
    pub(super) fn grab_cells(&mut self, x: f32, y: f32, m: Mods, times: u32) -> Option<Drag> {
        self.calc.drop_place = false;
        if m.shift || self.brush.is_some() {
            return None;
        }
        let v = self.sheet_view()?;
        if let Some(cell) = v.grab_cell(x, y).filter(|_| times == 1) {
            return Some(Drag::Cells { from: v.selection()?.0, cell });
        }
        if m.ctrl {
            let drop = v.is_chosen(x, y);
            v.press_more(x, y);
            self.calc.drop_place = drop;
            return Some(Drag::Selection);
        }
        None
    }
    /// Where a dragged range would land.
    pub(super) fn cells_target(&mut self, from: Range, cell: (u32, u32), x: f32, y: f32) -> Option<Range> {
        let v = self.sheet_view()?;
        let b = v.body();
        let (Some(f), Some(c)) = v.place(x.clamp(b[0], b[0] + (b[2] - 2.).max(0.)), y.clamp(b[1], b[1] + (b[3] - 2.).max(0.)))? else { return None };
        let to = |a: u32, b: u32, d: i64, max: u32| {
            let d = d.clamp(-(a as i64), (max - 1 - b) as i64);
            ((a as i64 + d) as u32, (b as i64 + d) as u32)
        };
        let (f0, f1) = to(from.f0, from.f1, f as i64 - cell.0 as i64, MAX_ROWS);
        let (c0, c1) = to(from.c0, from.c1, c as i64 - cell.1 as i64, MAX_COLS);
        Some(Range { f0, c0, f1, c1 })
    }
    pub(super) fn drag_cells(&mut self, from: Range, cell: (u32, u32), x: f32, y: f32) {
        // Beyond the edge the sheet scrolls under it, and that is where it would be left.
        if let Some(v) = self.sheet_view() {
            let b = v.body();
            let beyond = |p: f32, a: f32, len: f32| if p < a { p - a } else if p > a + len { p - a - len } else { 0. };
            let d = (beyond(x, b[0], b[2]), beyond(y, b[1], b[3]));
            if d != (0., 0.) {
                v.shift(d.0 as f64 * 0.6, d.1 as f64 * 0.6);
            }
        }
        let r = self.cells_target(from, cell, x, y);
        if let Some(v) = self.sheet_view() {
            v.fill = r;
        }
    }
    /// Drops the range: moves it, or copies it with Ctrl. Returns `false` if it was just a click.
    pub(super) fn drop_cells(&mut self, from: Range, cell: (u32, u32), x: f32, y: f32) -> bool {
        let to = self.cells_target(from, cell, x, y);
        if let Some(v) = self.sheet_view() {
            v.fill = None;
        }
        let still = (x - self.pressed.0).abs() < 4. && (y - self.pressed.1).abs() < 4.;
        let Some(to) = to.filter(|t| *t != from && !still) else {
            // Just a click: the cell itself, or what Ctrl does.
            if still && self.ctrl_pressed {
                self.calc.drop_place = true;
            } else if let Some(v) = self.sheet_view().filter(|_| still) {
                v.press(x, y, false);
            }
            return !still;
        };
        let copy = self.calc.press_ctrl;
        let Some(sheet) = self.sheet_view().map(|v| v.idx) else { return true };
        let cells = self.cells_in(&[from]).saturating_mul(5);
        self.edit_apart(cells, move |e, l| e.drag_cells(l, sheet, from, to, copy), |app, r| {
            if let Some(v) = app.sheet_view() {
                v.choose(r);
            }
        });
        true
    }
    /// A click that did not drag anything: with Ctrl, what was already selected no longer is.
    pub(super) fn click_cells(&mut self, x: f32, y: f32) {
        let drop = std::mem::take(&mut self.calc.drop_place);
        let Some(v) = self.sheet_view() else { return };
        if drop && v.link_pressed_at(x, y).is_none() {
            v.drop_place(x, y);
        }
    }
    /// The modifiers changed: what is being dragged is copied or moved according to the last ones.
    /// Whether something is being dragged that may look different.
    pub fn modifiers(&mut self, m: Mods) -> bool {
        let letters = self.ribbon_alt(m);
        if matches!(self.dnd, Drag::Fill(_) | Drag::Cells { .. }) {
            self.calc.press_ctrl = m.ctrl;
        }
        if self.dnd == Drag::Impress {
            self.slides_modifiers(m);
        }
        self.mods = m;
        if let Drag::Object { grip, .. } = self.dnd {
            let (x, y) = self.mouse;
            self.objects_drag(grip, self.sheet_x(x, y), y);
        }
        if self.dnd == Drag::Draw {
            let (x, y) = self.mouse;
            self.draw_over_drag(self.sheet_x(x, y), y);
        }
        letters || matches!(self.dnd, Drag::Impress | Drag::Object { .. } | Drag::WriterLayout | Drag::Draw)
    }

    // ---------- Menu and keys ----------

    fn cells_menu(&mut self) {
        let Some(c) = self.areas.iter().find(|z| z.1 == order(CellsOp::Menu)).map(|z| z.0) else { return };
        let (formulas, frozen) = self.sheet_view().and_then(|v| v.sheet()).map_or((false, (0, 0)), |h| (h.show_formulas, h.frozen));
        let v = vec![
            entry("Insertar celdas…", "Ctrl+Mayús++", CellsOp::Insert),
            entry("Eliminar celdas…", "Ctrl+Mayús+-", CellsOp::Delete),
            rule(),
            entry("Rellenar hacia abajo", "Ctrl+D", CellsOp::Fill(Side::Down)),
            entry("Rellenar hacia la derecha", "Ctrl+J", CellsOp::Fill(Side::Right)),
            entry("Rellenar hacia arriba", "", CellsOp::Fill(Side::Up)),
            entry("Rellenar hacia la izquierda", "", CellsOp::Fill(Side::Left)),
            entry("Rellenar serie…", "", CellsOp::Series),
            rule(),
            entry("Alto de fila…", "", CellsOp::Size(true)),
            entry("Alto óptimo", "", CellsOp::Optimal(true)),
            op("Ocultar filas", "", Action::Hide(true, true)),
            op("Mostrar filas", "", Action::Hide(true, false)),
            entry("Ancho de columna…", "", CellsOp::Size(false)),
            entry("Ancho óptimo", "", CellsOp::Optimal(false)),
            op("Ocultar columnas", "", Action::Hide(false, true)),
            op("Mostrar columnas", "", Action::Hide(false, false)),
            rule(),
            entry(if frozen == (1, 0) { "Movilizar la primera fila" } else { "Inmovilizar la primera fila" }, "", CellsOp::FreezeFirst(true)),
            entry(if frozen == (0, 1) { "Movilizar la primera columna" } else { "Inmovilizar la primera columna" }, "", CellsOp::FreezeFirst(false)),
            entry(if formulas { "Mostrar los resultados" } else { "Mostrar las fórmulas" }, "Ctrl+`", CellsOp::Formulas),
            rtl_entry(self.sheet_view().is_some_and(|v| v.rtl())),
            entry("Volver a calcular", "F9", CellsOp::Recalculate),
            entry("Opciones de cálculo…", "", CellsOp::Calculation),
            op(format!("{} ▸", crate::lang::tr("Más órdenes de celdas")), "", calc_more::order(calc_more::More::CellsMenu)),
        ];
        self.open_menu(c[0], c[1] + c[3] + 1., v);
    }
    /// The sheet in view runs from right to left.
    pub(super) fn sheet_rtl(&self) -> bool {
        matches!(self.view(), Some(View::Sheet(v)) if v.rtl())
    }
    /// The arrows go where they point: on a right-to-left sheet the next column is on the left.
    pub(super) fn sheet_arrow(&self, k: Key) -> Key {
        match k {
            Key::Left if self.sheet_rtl() => Key::Right,
            Key::Right if self.sheet_rtl() => Key::Left,
            k => k,
        }
    }
    /// Where the mouse is on the sheet as it is laid out: mirrored on a right-to-left sheet,
    /// inside its view or while something of the sheet is being dragged.
    pub(super) fn sheet_x(&self, x: f32, y: f32) -> f32 {
        let Some(View::Sheet(v)) = self.view() else { return x };
        if matches!(self.dnd, Drag::Bar { .. } | Drag::TextField(_) | Drag::WriterLayout | Drag::InPlace | Drag::Text | Drag::Impress) {
            return x;
        }
        let dragging = matches!(self.dnd, Drag::Selection | Drag::Border { .. } | Drag::Fill(_) | Drag::Cells { .. } | Drag::Object { .. } | Drag::Marquee { .. } | Drag::Draw | Drag::Pencil | Drag::ShapeText | Drag::ArrowHead | Drag::Split { .. } | Drag::Break | Drag::Control { .. });
        if v.rtl() && (dragging || inside(v.body(), x, y) || inside(v.view_area(), x, y)) { v.mirror_x(x) } else { x }
    }
    /// Sizes and hiding, for the right button on the headers.
    pub(super) fn size_entries(rows: bool) -> Vec<bar::Choice> {
        let (size, best) = if rows { ("Alto de fila…", "Alto óptimo") } else { ("Ancho de columna…", "Ancho óptimo") };
        vec![entry(size, "", CellsOp::Size(rows)), entry(best, "", CellsOp::Optimal(rows)), op("Ocultar", "", Action::Hide(rows, true)), op("Mostrar", "", Action::Hide(rows, false)), rule()]
    }
    /// Shortcuts of sheets that the table of the program does not have. Returns whether it was one.
    pub(super) fn cells_key(&mut self, k: Key, m: Mods) -> bool {
        let Some((_, r, (f, c))) = self.active() else { return false };
        match k {
            Key::Char('d') if m.ctrl && !m.alt => self.cells_op(CellsOp::Fill(Side::Down)),
            Key::Char('j') if m.ctrl && !m.alt => self.cells_op(CellsOp::Fill(Side::Right)),
            Key::Char('`' | 'º') if m.ctrl => self.cells_op(CellsOp::Formulas),
            Key::F8 if m.ctrl => self.more_cells(calc_more::More::Colors),
            Key::Char(' ') if m.ctrl || m.shift => {
                // Ctrl: the columns of the selection; Shift: its rows; both: everything.
                let Some(v) = self.sheet_view() else { return true };
                let mut n = r;
                if m.ctrl {
                    (n.f0, n.f1) = (0, MAX_ROWS - 1);
                }
                if m.shift {
                    (n.c0, n.c1) = (0, MAX_COLS - 1);
                }
                v.choose(n);
            }
            // The data around the cell, with the key of the number pad.
            Key::Char('*') if m.ctrl => {
                if let Some(v) = self.sheet_view() {
                    if let Some(h) = v.sheet() {
                        v.choose(sheet::whole_block(&h, f, c));
                    }
                }
            }
            Key::Char(';' | ',' | ':' | '.') if m.ctrl && m.shift => {
                // The time now, as a value that does not change.
                let now = ::spreadsheet::eval::now(false).fract();
                let t = ooxml::format::format_value(now, "h:mm:ss", false).text;
                self.edit_group(|e, l, i| e.write(l, i, vec![(f, c, t.clone())]));
            }
            _ => return false,
        }
        true
    }
    /// Ctrl+Shift with a digit: the usual number formats. The keyboard sends the digit or the
    /// sign above it.
    pub(super) fn format_key(&mut self, k: Key, m: Mods) -> bool {
        if !m.ctrl || !m.shift || m.alt || !matches!(self.view(), Some(View::Sheet(_))) || self.is_editing() {
            return false;
        }
        let office = self.key_set() == keys::Set::Microsoft;
        let code = match k {
            Key::Char('1' | '!') => sheet::quick_format(1),
            // Where Excel does something else. The sign over the 6 is `&` in some keyboards.
            Key::Char('2' | '"' | '@') if office => "h:mm",
            Key::Char('6' | '^') if office => "0.00E+00",
            Key::Char('~' | '`') if office => "General",
            Key::Char(c @ ('&' | '7' | '-' | '_')) if office => {
                self.make(Action::Borders(if matches!(c, '&' | '7') { 1 } else { 4 }));
                return true;
            }
            Key::Char('2' | '"' | '@') => "0.00E+00",
            Key::Char('3' | '·' | '#' | '§' | '£') => sheet::quick_format(6),
            Key::Char('4' | '$') => sheet::quick_format(3),
            Key::Char('5' | '%') => sheet::quick_format(5),
            Key::Char('6' | '&' | '^') => "General",
            Key::Char('+' | '*') => {
                self.cells_op(CellsOp::Insert);
                return true;
            }
            Key::Char('-' | '_') => {
                self.cells_op(CellsOp::Delete);
                return true;
            }
            _ => return false,
        };
        self.stylize(move |_, _, _| vec![Restyle::Format(code.into())]);
        true
    }
    /// Copy of several ranges, if they can go together.
    pub(super) fn copy_ranges(&mut self, cut: bool) -> Option<(::spreadsheet::edit::Clipboard, ::spreadsheet::clip_table::Table, String)> {
        if cut {
            self.notify("Con varios rangos solo se puede copiar, no cortar");
            return None;
        }
        let v = self.ranges();
        let w = self.sheet_view()?;
        let made = Editor::copy_many(&w.workbook, w.idx, &v, String::new()).and_then(|mut c| {
            let (_, v) = areas::stacking(&v).ok_or("No hay nada que copiar")?;
            let h = w.sheet().ok_or("No hay hojas")?;
            let t = ::spreadsheet::clip_table::Table::join(&w.workbook, &h, &v);
            c.text = t.tsv();
            let s = c.text.clone();
            Ok((c, t, s))
        });
        match made {
            Ok(x) => Some(x),
            Err(e) => {
                self.notify(e);
                None
            }
        }
    }
}

/// The entry that turns the sheet round.
pub(super) fn rtl_entry(rtl: bool) -> bar::Choice {
    entry(if rtl { "Hoja de izquierda a derecha" } else { "Hoja de derecha a izquierda" }, "", CellsOp::RightToLeft)
}
