//! Grouping rows and columns, their margin buttons, and Data > Subtotals.
use super::data::{DataAction, Panel, ROW_H};
use super::*;
use crate::sheet_view::OutlineButton;
use ::spreadsheet::subtotals::{subtotal_rows, Subtotals, FUNCTIONS};
use ::spreadsheet::Range;

pub(super) struct SubtotalsPanel {
    pub tab: u64,
    sheet: usize,
    range: Range,
    names: Vec<String>,
    /// Column that starts a new group, counted inside the table.
    by: usize,
    function: usize,
    columns: Vec<bool>,
    selected: usize,
    from: usize,
    sort: bool,
    /// The table already has subtotals: they can be taken out.
    done: bool,
}
const LIST: usize = 8;
const WIDTH: f32 = 380.;
/// Options of the panel besides the previous column.
const SORT: u8 = 1;
const REMOVE: u8 = 2;

impl SubtotalsPanel {
    pub fn scroll(&mut self, d: f64) {
        let max = self.names.len().saturating_sub(LIST) as i64;
        self.from = (self.from as i64 + d.signum() as i64).clamp(0, max) as usize;
    }
    fn show(&mut self) {
        self.selected = self.selected.min(self.names.len().saturating_sub(1));
        if self.selected < self.from {
            self.from = self.selected;
        } else if self.selected >= self.from + LIST {
            self.from = self.selected + 1 - LIST;
        }
    }
}

impl App {
    /// Rows or columns under the cursor that belong to an outline: rows first.
    fn outline_axis(&mut self) -> Option<(bool, u32)> {
        let (_, _, (f, c)) = self.active()?;
        let h = self.sheet_view()?.sheet()?;
        let e = &h.outline;
        if e.rows.level(f) > 0 || e.from_summary(true, f).is_some() {
            return Some((true, f));
        }
        if e.columns.level(c) > 0 || e.from_summary(false, c).is_some() {
            return Some((false, c));
        }
        None
    }
    pub(super) fn group(&mut self, rows: bool, on: bool) {
        let Some((sheet, r, _)) = self.sheet_and_selection() else { return };
        let (a, b) = if rows { (r.f0, r.f1) } else { (r.c0, r.c1) };
        self.edit(|e, v| e.group(&mut v.workbook, sheet, rows, a, b, on));
    }
    pub(super) fn detail(&mut self, show: bool) {
        let Some((sheet, _, _)) = self.active() else { return };
        let Some((rows, i)) = self.outline_axis() else { return self.notify("Pon el cursor en un grupo o en su fila de total") };
        self.edit(|e, v| e.detail(&mut v.workbook, sheet, rows, i, show));
    }
    pub(super) fn remove_outline(&mut self) {
        let Some((sheet, _, _)) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let (f, c) = (!h.outline.rows.empty(), !h.outline.columns.empty());
        if !f && !c {
            return self.notify("La hoja no tiene grupos");
        }
        // The axis under the cursor; otherwise rows before columns.
        let rows = match self.outline_axis() {
            Some((rows, _)) => rows,
            None => f,
        };
        self.edit(|e, v| e.remove_outline(&mut v.workbook, sheet, rows));
    }
    pub(super) fn outline_level(&mut self, rows: bool, n: u8) {
        let Some((sheet, _, _)) = self.active() else { return };
        self.edit(|e, v| e.outline_level(&mut v.workbook, sheet, rows, n));
    }
    pub(super) fn group_button(&mut self, rows: bool, i: u32) {
        let Some((sheet, _, _)) = self.active() else { return };
        self.edit(|e, v| e.group_button(&mut v.workbook, sheet, rows, i));
    }
    /// Margin buttons of the sheet in view, as click zones.
    pub(super) fn outline_buttons(&mut self) {
        let Some(View::Sheet(v)) = self.view() else { return };
        let b: Vec<(Rect, Action)> = v
            .outline_buttons
            .iter()
            .map(|(c, q)| {
                let a = match *q {
                    OutlineButton::Level(f, n) => DataAction::Level(f, n),
                    OutlineButton::Group(f, i) => DataAction::GroupButton(f, i),
                };
                (*c, Action::Data(a))
            })
            .collect();
        self.areas.extend(b);
    }
    pub(super) fn open_subtotals(&mut self) {
        let Some((sheet, r, (f, c))) = self.sheet_and_selection() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let range = if (r.f0, r.c0) == (r.f1, r.c1) { super::sheet::whole_block(&h, f, c) } else { r };
        if range.f1 <= range.f0 || range.c1 - range.c0 > 1000 {
            return self.notify("Pon el cursor en una tabla con títulos y datos, o elígela entera");
        }
        let names: Vec<String> = (range.c0..=range.c1).map(|x| v.workbook.visible(&h, range.f0, x)).map(|s| if s.is_empty() { "(sin título)".into() } else { s }).collect();
        let number = |x: u32| h.cell(range.f0 + 1, x).is_some_and(|c| c.kind == ::spreadsheet::Kind::Num);
        let by = (c.clamp(range.c0, range.c1) - range.c0) as usize;
        let columns = (range.c0..=range.c1).map(|x| x - range.c0 != by as u32 && number(x)).collect();
        let done = !subtotal_rows(&h, range).is_empty();
        self.data.panel = Some(Panel::Subtotals(SubtotalsPanel { tab: self.current_tab(), sheet, range, names, by, function: 0, columns, selected: 0, from: 0, sort: true, done }));
    }
    pub(super) fn subtotals_action(&mut self, a: DataAction) {
        let Some(Panel::Subtotals(p)) = &mut self.data.panel else { return };
        match a {
            DataAction::SBy => p.by = (p.by + 1) % p.names.len(),
            DataAction::SFunction => p.function = (p.function + 1) % FUNCTIONS.len(),
            DataAction::SColumn(i) => {
                let i = i as usize;
                if let Some(x) = p.columns.get_mut(i) {
                    *x = !*x;
                }
                p.selected = i;
            }
            DataAction::SOption(SORT) => p.sort = !p.sort,
            DataAction::SOption(REMOVE) => {
                let (sheet, range) = (p.sheet, p.range);
                if self.edit(|e, v| e.remove_subtotals(&mut v.workbook, sheet, range)).is_some() {
                    self.data.panel = None;
                }
            }
            DataAction::SOption(_) => p.by = (p.by + p.names.len() - 1) % p.names.len(),
            _ => {}
        }
    }
    pub(super) fn accept_subtotals(&mut self) {
        let Some(Panel::Subtotals(p)) = &self.data.panel else { return };
        let s = Subtotals {
            range: p.range,
            by: p.range.c0 + p.by as u32,
            function: FUNCTIONS[p.function].0,
            columns: p.columns.iter().enumerate().filter(|x| *x.1).map(|x| p.range.c0 + x.0 as u32).collect(),
            sort: p.sort,
        };
        let sheet = p.sheet;
        if let Some(r) = self.edit(|e, v| e.subtotals(&mut v.workbook, sheet, &s)) {
            self.data.panel = None;
            if let Some(v) = self.sheet_view() {
                v.go_to_cell(r.f0, r.c0);
            }
        }
    }
    pub(super) fn subtotals_key(&mut self, k: Key) {
        let Some(Panel::Subtotals(p)) = &mut self.data.panel else { return };
        match k {
            Key::Esc => self.data.panel = None,
            Key::Enter => self.accept_subtotals(),
            Key::Up => {
                p.selected = p.selected.saturating_sub(1);
                p.show();
            }
            Key::Down => {
                p.selected += 1;
                p.show();
            }
            Key::Char(' ') => {
                if let Some(x) = p.columns.get_mut(p.selected) {
                    *x = !*x;
                }
            }
            Key::Left => p.by = (p.by + p.names.len() - 1) % p.names.len(),
            Key::Right => p.by = (p.by + 1) % p.names.len(),
            Key::Tab => p.function = (p.function + 1) % FUNCTIONS.len(),
            _ => {}
        }
    }
    pub(super) fn paint_subtotals(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(Panel::Subtotals(p)) = &self.data.panel else { return };
        let (names, by, function, columns, selected, from, range) = (p.names.clone(), p.by, p.function, p.columns.clone(), p.selected, p.from, p.range);
        let (sort, done) = (p.sort, p.done);
        let height = 40. + 2. * 30. + 24. + LIST as f32 * ROW_H + 8. + 78.;
        let (x, y) = self.panel_frame(o, aw, ah, WIDTH, height, "Subtotales", t);
        let r = trf!("Datos: {}", range.a1());
        let w = self.width(&r, 13., false);
        self.label(o, &r, x + WIDTH - 12. - w, y + 18., 13., t.muted, false);
        let mut yy = y + 38.;
        let lw = ["Agrupar por", "Función"].iter().map(|s| self.width(s, SIZE, false)).fold(74., f32::max) + 36.;
        // Two choosers: the column that groups and the function.
        for (k, (rot, value, a)) in [("Agrupar por", names[by].clone(), DataAction::SBy), ("Función", FUNCTIONS[function].1.trim_end_matches('.').to_string(), DataAction::SFunction)].into_iter().enumerate() {
            self.label(o, rot, x + 12., yy + 12., SIZE, t.muted, false);
            let c = [x + lw, yy, WIDTH - 12. - lw, 24.];
            let over = inside(c, self.mouse.0, self.mouse.1);
            o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: if over { t.over } else { t.field } });
            o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
            self.clipped(o, &value, c[0] + 6., c[1] + 12., c[2] - 26., SIZE, t.text);
            self.label(o, "▸", c[0] + c[2] - 14., c[1] + 12., SIZE, t.muted, false);
            self.areas.push((c, Action::Data(a)));
            if k == 0 {
                let q = [c[0] - 22., c[1] + 2., 20., 20.];
                self.label(o, "◂", q[0] + 6., q[1] + 10., SIZE, t.muted, false);
                self.areas.push((q, Action::Data(DataAction::SOption(0))));
            }
            yy += 30.;
        }
        self.label(o, "Sumar en:", x + 12., yy + 12., SIZE, t.muted, false);
        yy += 24.;
        let lw = WIDTH - 24.;
        o.push(Command::Rect { x: x + 10., y: yy - 2., w: lw + 4., h: LIST as f32 * ROW_H + 4., color: t.field });
        o.extend(render::frame(x + 10., yy - 2., lw + 4., LIST as f32 * ROW_H + 4., 1., t.line));
        for i in from..(from + LIST).min(names.len()) {
            let fy = yy + (i - from) as f32 * ROW_H;
            let c = [x + 12., fy, lw, ROW_H];
            if i == selected {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.active_header });
            }
            self.paint_check(o, [c[0] + 4., fy + 4., 14., 14.], columns[i], t);
            self.clipped(o, &names[i], c[0] + 24., fy + 11., lw - 30., SIZE, t.text);
            self.areas.push((c, Action::Data(DataAction::SColumn(i as u16))));
        }
        yy += LIST as f32 * ROW_H + 10.;
        self.paint_check(o, [x + 16., yy + 4., 14., 14.], sort, t);
        self.label(o, "Ordenar antes por esa columna", x + 36., yy + 11., SIZE, t.text, false);
        self.areas.push(([x + 12., yy, lw, ROW_H], Action::Data(DataAction::SOption(SORT))));
        let w = self.button(o, "Aceptar", x + 8., y + height - 38., 30., Action::Data(DataAction::Accept), t);
        let w = w + 6. + self.button(o, "Cancelar", x + 14. + w, y + height - 38., 30., Action::Data(DataAction::Cancel), t);
        if done {
            self.button(o, "Quitar los subtotales", x + 14. + w, y + height - 38., 30., Action::Data(DataAction::SOption(REMOVE)), t);
        }
    }
}
