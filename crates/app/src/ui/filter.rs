//! Filter panel of a column: list of values with check boxes and a search box.
use super::*;
use ::spreadsheet::{filter::Choice, Range};

pub(super) struct Panel {
    tab: u64,
    pub sheet: usize,
    pub col: u32,
    pub field: TextField,
    position: (f32, f32),
    options: Vec<Choice>,
    missing: bool,
    /// Backgrounds and letter colours of the column, if there is something to choose from.
    colors: [Vec<Option<u32>>; 2],
    /// First visible line.
    pub from: usize,
    /// The filter of that table of the sheet, not the sheet's.
    table: Option<usize>,
    /// The items of a field of a pivot table: its sheet, its place and the keys of the items.
    pivot: Option<(usize, usize, Vec<String>)>,
}
const WIDTH: f32 = 270.;
const ROWS: usize = 10;

impl Panel {
    /// The ones that match the search.
    fn list(&self) -> Vec<usize> {
        let q = self.field.text.trim().to_lowercase();
        self.options.iter().enumerate().filter(|(_, o)| q.is_empty() || o.text.to_lowercase().contains(&q)).map(|(i, _)| i).collect()
    }
    pub fn scroll(&mut self, d: f64) {
        let max = self.list().len().saturating_sub(ROWS) as i64;
        self.from = (self.from as i64 + d.signum() as i64 * 3).clamp(0, max) as usize;
    }
}

impl App {
    /// Whether the filter key takes one away: that of the table where the cursor is, or that of the sheet.
    pub(super) fn filtered_here(&mut self) -> bool {
        let Some((_, _, (f, c))) = self.active() else { return false };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return false };
        h.tables.iter().find(|t| t.range.contains(f, c)).map_or(h.filter.is_some(), |t| t.filter.is_some())
    }
    /// Sets or removes the filter on the data around the cursor.
    pub(super) fn toggle_filter(&mut self) {
        let Some((sheet, r, (f, c))) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        // In a table, its own buttons.
        if let Some((k, t)) = h.tables.iter().enumerate().find(|(_, t)| t.range.contains(f, c)) {
            if !t.header {
                return self.notify("El filtro necesita una fila de títulos y datos debajo");
            }
            let mut x = ::spreadsheet::TableSettings::of(t);
            x.filter_buttons = !x.filter_buttons;
            let r = Range { f1: t.range.f0, ..t.range };
            if self.edit(|e, v| e.set_table(&mut v.workbook, sheet, k, &x)).is_some() && x.filter_buttons {
                self.grow_titles(sheet, r);
            }
            return;
        }
        let z = match (&h.filter, (r.f0, r.c0) == (r.f1, r.c1)) {
            (Some(_), _) => None,
            (None, true) => Some(sheet::whole_block(&h, f, c)),
            // Beyond the data there is nothing to filter.
            (None, false) if r.f0 >= h.used.0 || r.c0 >= h.used.1 => Some(sheet::whole_block(&h, f, c)),
            (None, false) => Some(Range { f1: r.f1.min(h.used.0.max(1) - 1), c1: r.c1.min(h.used.1.max(1) - 1), ..r }),
        };
        self.edit(|e, v| e.filter_values(&mut v.workbook, sheet, z));
        if let Some(r) = self.sheet_view().and_then(|v| v.sheet()?.filter.as_ref().map(|g| g.range)) {
            self.grow_titles(sheet, r);
        }
    }
    /// The titles of columns that have just got a filter button stay readable.
    pub(super) fn grow_titles(&mut self, sheet: usize, r: Range) {
        let mut f = std::mem::take(&mut self.fonts);
        let v = self.sheet_view().map(|v| v.grow_titles(sheet, r, &mut f)).unwrap_or_default();
        self.fonts = f;
        self.widen(vec![(sheet, v)]);
    }
    pub(super) fn open_filter(&mut self, col: u32) {
        if !self.can_edit() {
            return;
        }
        let position = self.areas.iter().find(|z| z.1 == Action::FilterMenu(col)).map_or(self.mouse, |z| (z.0[0], z.0[1] + z.0[3] + 2.));
        let tab = self.tabs[self.current].id;
        if let Some((k, options, missing, colors)) = self.table_filter_panel(col) {
            let Some(sheet) = self.sheet_view().map(|v| v.idx) else { return };
            let col = col % calc_tables::TABLE_BUTTON;
            self.filter = Some(Panel { tab, sheet, col, field: TextField::new(""), position, options, missing, colors, from: 0, table: Some(k), pivot: None });
            return;
        }
        let Some(v) = self.sheet_view() else { return };
        let (sheet, Some(h)) = (v.idx, v.sheet()) else { return };
        let ((options, missing), colors) = (v.workbook.filter_options(&h, col), v.workbook.filter_colors(&h, col));
        self.filter = Some(Panel { tab, sheet, col, field: TextField::new(""), position, options, missing, colors, from: 0, table: None, pivot: None });
    }
    /// The items of field `c` of pivot table `k` of sheet `i`, under the mouse.
    pub(super) fn open_pivot_filter(&mut self, i: usize, k: usize, c: usize, d: &::spreadsheet::pivot::Definition) {
        let tab = self.tabs[self.current].id;
        let position = self.areas.iter().rev().find(|z| inside(z.0, self.mouse.0, self.mouse.1)).map_or(self.mouse, |z| (z.0[0], z.0[1] + z.0[3] + 2.));
        let Some(v) = self.sheet_view() else { return };
        let items = ::spreadsheet::pivot::items(&v.workbook, d, c);
        let hidden = d.hidden.get(&c);
        let keys: Vec<String> = items.iter().map(|x| x.key()).collect();
        let options = items.iter().zip(&keys).map(|(x, k)| Choice { text: x.text(), visible: !hidden.is_some_and(|h| h.contains(k)) }).collect();
        self.filter = Some(Panel { tab, sheet: v.idx, col: c as u32, field: TextField::new(""), position, options, missing: false, colors: [vec![], vec![]], from: 0, table: None, pivot: Some((i, k, keys)) });
    }
    pub(super) fn mark_filter(&mut self, which: Option<usize>) {
        let Some(p) = &mut self.filter else { return };
        match which {
            Some(i) => {
                if let Some(o) = p.options.get_mut(i) {
                    o.visible = !o.visible;
                }
            }
            None => {
                // All the ones in the list, or none if they all already were.
                let v = p.list();
                let on = !v.iter().all(|i| p.options[*i].visible);
                v.iter().for_each(|i| p.options[*i].visible = on);
            }
        }
    }
    pub(super) fn accept_filter(&mut self) {
        let here = self.tabs.get(self.current).map(|p| p.id);
        let Some(p) = self.filter.take().filter(|p| Some(p.tab) == here) else { return };
        let mut show: Vec<bool> = p.options.iter().map(|o| o.visible).collect();
        if !p.field.text.trim().is_empty() {
            // With a search typed, what was found is kept.
            let v: std::collections::HashSet<usize> = p.list().into_iter().collect();
            show.iter_mut().enumerate().for_each(|(i, x)| *x &= v.contains(&i));
        }
        if !show.contains(&true) {
            self.notify("No queda ningún valor elegido");
            self.filter = Some(p);
            return;
        }
        if p.missing && show.contains(&false) && p.field.text.trim().is_empty() {
            self.notify("Hay más de 10.000 valores distintos: busca los que quieras dejar");
            self.filter = Some(p);
            return;
        }
        if let Some((i, k, keys)) = p.pivot {
            let hidden = keys.into_iter().zip(&show).filter(|x| !x.1).map(|x| x.0).collect();
            self.edit(|e, w| e.filter_pivot(&mut w.workbook, i, k, p.col as usize, hidden));
            return;
        }
        let v: Option<Vec<String>> = show.contains(&false).then(|| p.options.iter().zip(&show).filter(|x| *x.1).map(|x| x.0.text.clone()).collect());
        if let Some(k) = p.table {
            self.edit(|e, w| e.filter_table_values(&mut w.workbook, p.sheet, k, p.col, v));
            return;
        }
        self.edit(|e, w| e.filter_column(&mut w.workbook, p.sheet, p.col, v));
    }
    /// Only the rows with that background, or with letters of that colour.
    pub(super) fn filter_color(&mut self, col: u32, background: bool, color: Option<u32>) {
        self.edit(|e, v| match calc_tables::tagged(col) {
            Some((k, col)) => e.filter_table_color(&mut v.workbook, v.idx, k, col, background, color),
            None => e.filter_by_color(&mut v.workbook, v.idx, col, background, color),
        });
    }
    pub(super) fn sort_filter(&mut self, desc: bool) {
        let here = self.tabs.get(self.current).map(|p| p.id);
        let Some(p) = self.filter.take().filter(|p| Some(p.tab) == here) else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let range = match p.table {
            Some(k) => h.tables.get(k).and_then(|t| t.filter.as_ref()).map(|g| g.range),
            None => h.filter.as_ref().map(|g| g.range),
        };
        let Some(r) = range else { return };
        let z = Range { f0: r.f0 + 1, ..r };
        let cells = self.cells_in(&[z]);
        self.edit_apart(cells, move |e, l| e.sort(l, p.sheet, z, p.col, desc), |_, _| ());
    }
    pub(super) fn filter_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        let p = self.filter.as_mut()?;
        match k {
            Key::Esc => self.filter = None,
            Key::Enter => self.accept_filter(),
            Key::Down => p.scroll(1.),
            Key::Up => p.scroll(-1.),
            Key::Char('v') if m.ctrl => return Some(WindowCommand::Paste),
            _ => {
                p.field.key(k, m, text);
                p.from = 0;
            }
        }
        None
    }
    /// Buttons of the filtered headers.
    pub(super) fn filter_buttons(&mut self) {
        let Some(View::Sheet(v)) = self.view() else { return };
        let b = v.buttons.clone();
        self.areas.extend(b.into_iter().map(|(c, col)| (c, Action::FilterMenu(col))));
    }
    pub(super) fn paint_filter(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(p) = &self.filter else { return };
        let v = p.list();
        let (field, from, missing) = (p.field.clone(), p.from.min(v.len().saturating_sub(ROWS)), p.missing);
        let standard = Action::Dialog(dialog::Act::Open(dialog::Open::Standard(p.table.map_or(p.col, |k| calc_tables::tag(k, p.col)))));
        let (table, pivot) = (p.table.is_some(), p.pivot.is_some());
        let all_items = !v.is_empty() && v.iter().all(|i| p.options[*i].visible);
        let show: Vec<(Option<usize>, String, bool)> = std::iter::once((None, crate::lang::tr(if field.text.is_empty() { "(Todos)" } else { "(Todo lo encontrado)" }).to_string(), all_items))
            .chain(v.iter().skip(from).take(ROWS).map(|i| {
                let x = &p.options[*i];
                (Some(*i), if x.text.is_empty() { crate::lang::tr("(Vacías)").into() } else { x.text.replace('\n', " ") }, x.visible)
            }))
            .collect();
        let (colors, col) = (p.colors.clone(), p.table.map_or(p.col, |k| calc_tables::tag(k, p.col)));
        let height = colors.iter().filter(|c| !c.is_empty()).count() as f32 * 28. + 8. + if pivot { 0. } else if table { 2. } else { 3. } * 26. + 8. + 34. + (ROWS + 1) as f32 * 22. + if missing { 22. } else { 0. } + 40.;
        let (x, mut y) = (p.position.0.min(aw - WIDTH - 4.).max(2.), p.position.1.min(ah - height - 4.).max(2.));
        self.areas.push(([0., 0., aw, ah], Action::FilterClose));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: WIDTH, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: WIDTH, h: height, color: t.bar });
        o.extend(render::frame(x, y, WIDTH, height, 1., t.line));
        self.areas.push(([x, y, WIDTH, height], Action::TextField(FieldId::Filter)));
        y += 4.;
        for (s, d) in [("Ordenar de menor a mayor", false), ("Ordenar de mayor a menor", true)].into_iter().filter(|_| !pivot) {
            self.button(o, s, x + 4., y, 26., Action::FilterSort(d), t);
            y += 26.;
        }
        if !table && !pivot {
            self.button(o, "Filtro estándar…", x + 4., y, 26., standard, t);
            y += 26.;
        }
        for (list, (text, background)) in colors.iter().zip([("Por fondo", true), ("Por letra", false)]).filter(|c| !c.0.is_empty()) {
            self.label(o, text, x + 14., y + 14., SIZE, t.text, false);
            for (i, k) in list.iter().take(8).enumerate() {
                let c = [x + 90. + i as f32 * 21., y + 5., 18., 18.];
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: k.unwrap_or(if background { 0xFFFFFF } else { 0 }) });
                if background && k.is_none() {
                    // No background.
                    o.push(Command::Line { x0: c[0] + 2., y0: c[1] + 16., x1: c[0] + 16., y1: c[1] + 2., thickness: 1.5, color: 0xD03020, dash: render::Dash::Solid });
                }
                let over = inside(c, self.mouse.0, self.mouse.1);
                o.extend(render::frame(c[0], c[1], c[2], c[3], if over { 2. } else { 1. }, if over { t.accent } else { t.muted }));
                self.areas.push((c, Action::Data(data::DataAction::Tool(data_tools::Tool::FilterColor(col, background, *k)))));
            }
            y += 28.;
        }
        o.push(Command::Rect { x: x + 8., y: y + 3., w: WIDTH - 16., h: 1. / self.e, color: t.line });
        y += 8.;
        let c = [x + 8., y, WIDTH - 16., 26.];
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.field });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., self.field_edge(t)));
        if field.text.is_empty() {
            self.label(o, "Buscar", c[0] + 8., c[1] + 13., SIZE, t.muted, false);
        }
        let face = self.fonts.find("Carlito", false, false);
        let e = self.paint_field(o, &field, [c[0] + 6., c[1] + 1., c[2] - 12., c[3] - 2.], &face, SIZE, t.text, t);
        self.drawn_fields.push((FieldId::Filter, e));
        self.areas.push((c, Action::TextField(FieldId::Filter)));
        y += 32.;
        for (i, s, on) in show {
            let c = [x + 4., y, WIDTH - 16., 22.];
            if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            let q = [x + 10., y + 4., 14., 14.];
            self.paint_check(o, q, on, t);
            self.raw_clipped(o, &s, x + 32., y + 11., WIDTH - 48., SIZE, t.text);
            self.areas.push((c, Action::FilterMark(i)));
            y += 22.;
        }
        if v.len() > ROWS {
            let (y0, h) = (y - ROWS as f32 * 22., ROWS as f32 * 22.);
            let g = (h * ROWS as f32 / v.len() as f32).max(14.);
            let k = from as f32 / (v.len() - ROWS) as f32;
            o.push(Command::Rect { x: x + WIDTH - 8., y: y0 + (h - g) * k, w: 4., h: g, color: t.muted });
        }
        y = p_end(y, ROWS + 1, v.len() + 1);
        if missing {
            self.label(o, "Solo se enseñan los 10.000 primeros", x + 10., y + 11., 13., t.muted, false);
            y += 22.;
        }
        self.foot_buttons(o, x + WIDTH - 10., y + 4., &[("Aceptar", Action::FilterAccept), ("Cancelar", Action::FilterClose)], t);
    }
}
/// The panel keeps the same size even if the list is short.
fn p_end(y: f32, rows: usize, any: usize) -> f32 {
    y + rows.saturating_sub(any) as f32 * 22.
}
