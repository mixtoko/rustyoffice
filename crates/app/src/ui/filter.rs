//! Filter panel of a column: list of values with check boxes and a search box.
use super::*;
use super::filter_tree::Of;
use ::spreadsheet::{filter::{Choice, Criterion, Filter}, Range};

pub(super) struct Panel {
    pub(super) tab: u64,
    pub sheet: usize,
    pub col: u32,
    pub field: TextField,
    position: (f32, f32),
    pub(super) options: Vec<Choice>,
    missing: bool,
    pub(super) of: Of,
    /// The dates that are not as they start: open, or closed while searching.
    pub(super) folded: std::collections::HashSet<::spreadsheet::filter_dates::DateGroup>,
    /// The quick filters are seen instead of the values, and the one there is now.
    pub(super) quick: bool,
    pub(super) now: Option<::spreadsheet::filter_dates::Dynamic>,
    /// The title of the column, if it is filtered: what there is can be taken away.
    filtered: Option<String>,
    /// Backgrounds and letter colours of the column, if there is something to choose from.
    colors: [Vec<Option<u32>>; 2],
    /// First visible line.
    pub from: usize,
    /// The filter of that table of the sheet, not the sheet's.
    pub(super) table: Option<usize>,
    /// The items of a field of a pivot table: its sheet, its place and the keys of the items.
    pivot: Option<(usize, usize, Vec<String>)>,
}
const WIDTH: f32 = 270.;
const ROWS: usize = 10;

impl Panel {
    fn new(tab: u64, sheet: usize, col: u32, position: (f32, f32), options: Vec<Choice>) -> Panel {
        let mut p = Panel {
            tab, sheet, col, position, options,
            field: TextField::new(""),
            missing: false,
            of: Of::Texts,
            folded: Default::default(),
            quick: false,
            now: None,
            filtered: None,
            colors: [vec![], vec![]],
            from: 0,
            table: None,
            pivot: None,
        };
        p.folded = p.first_folds();
        p
    }
    /// What the column has, and the quick filter it may have now.
    fn look_at(&mut self, l: &::spreadsheet::Workbook, h: &::spreadsheet::Sheet, g: Option<&Filter>) {
        let Some(g) = g else { return };
        self.of = match (self.options.iter().any(|o| o.date.is_some()), l.column_has(h, g, self.col)) {
            (true, _) | (_, (true, _)) => Of::Dates,
            (_, (_, true)) => Of::Numbers,
            _ => Of::Texts,
        };
        if g.criteria.contains_key(&self.col) {
            self.filtered = Some(l.visible(h, g.range.f0, self.col).replace('\n', " "));
        }
        if let Some(Criterion::Dynamic { kind, .. }) = g.criteria.get(&self.col) {
            self.now = Some(*kind);
        }
    }
    pub fn scroll(&mut self, rows: i64) {
        // The line that stays, or the one more that the quick filters have.
        let max = self.lines().len().saturating_sub(ROWS + 1);
        // Closing a year can leave fewer lines than those already passed.
        self.from = (self.from.min(max) as i64 + rows).clamp(0, max as i64) as usize;
    }
}

/// What sorting says of a column with that in it.
fn sort_words(of: Of, descending: bool) -> &'static str {
    match (of, descending) {
        (Of::Texts, false) => "Ordenar de A a Z",
        (Of::Texts, true) => "Ordenar de Z a A",
        (Of::Dates, false) => "Ordenar de más antiguo a más reciente",
        (Of::Dates, true) => "Ordenar de más reciente a más antiguo",
        (Of::Numbers, false) => "Ordenar de menor a mayor",
        (Of::Numbers, true) => "Ordenar de mayor a menor",
    }
}

impl App {
    /// What there is where the cursor is, or under it if that is a title: what sorting goes by.
    fn sorted_here(&self) -> Of {
        let Some(View::Sheet(v)) = self.view() else { return Of::Numbers };
        let Some(h) = v.sheet() else { return Of::Numbers };
        let Some((_, (f, c))) = v.selection() else { return Of::Numbers };
        let mut texts = false;
        for x in (f..f.saturating_add(50)).map_while(|f| h.cell(f, c).filter(|x| x.kind != ::spreadsheet::Kind::Blank)) {
            if x.kind == ::spreadsheet::Kind::Num {
                return if v.workbook.styles.format(x.style).is_date() { Of::Dates } else { Of::Numbers };
            }
            texts = true;
        }
        if texts { Of::Texts } else { Of::Numbers }
    }
    pub(super) fn sort_name(&self, descending: bool) -> &'static str {
        sort_words(self.sorted_here(), descending)
    }
    /// The same where there is little room; nothing if it is as always.
    pub(super) fn sort_name_short(&self, descending: bool) -> Option<&'static str> {
        (self.sorted_here() == Of::Texts).then_some(if descending { "De Z a A" } else { "De A a Z" })
    }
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
            let mut p = Panel { missing, colors, table: Some(k), ..Panel::new(tab, sheet, col, position, options) };
            if let Some((v, h)) = self.sheet_view().and_then(|v| Some((v.sheet()?, v))).map(|(h, v)| (v, h)) {
                p.look_at(&v.workbook, &h, h.tables.get(k).and_then(|t| t.filter.as_ref()));
            }
            self.filter = Some(p);
            return;
        }
        let Some(v) = self.sheet_view() else { return };
        let (sheet, Some(h)) = (v.idx, v.sheet()) else { return };
        let ((options, missing), colors) = (v.workbook.filter_options(&h, col), v.workbook.filter_colors(&h, col));
        let mut p = Panel { missing, colors, ..Panel::new(tab, sheet, col, position, options) };
        p.look_at(&v.workbook, &h, h.filter.as_ref());
        self.filter = Some(p);
    }
    /// The items of field `c` of pivot table `k` of sheet `i`, under the mouse.
    pub(super) fn open_pivot_filter(&mut self, i: usize, k: usize, c: usize, d: &::spreadsheet::pivot::Definition) {
        let tab = self.tabs[self.current].id;
        let position = self.areas.iter().rev().find(|z| inside(z.0, self.mouse.0, self.mouse.1)).map_or(self.mouse, |z| (z.0[0], z.0[1] + z.0[3] + 2.));
        let Some(v) = self.sheet_view() else { return };
        let items = ::spreadsheet::pivot::items(&v.workbook, d, c);
        let hidden = d.hidden.get(&c);
        let keys: Vec<String> = items.iter().map(|x| x.key()).collect();
        let options = items.iter().zip(&keys).map(|(x, k)| Choice { text: x.text(), visible: !hidden.is_some_and(|h| h.contains(k)), date: None }).collect();
        self.filter = Some(Panel { pivot: Some((i, k, keys)), ..Panel::new(tab, v.idx, c as u32, position, options) });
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
        // With the quick filters in front, Enter takes the only one found.
        if self.filter.as_ref().is_some_and(|p| p.quick) {
            let v = self.filter.as_ref().map(|p| p.lines()).unwrap_or_default();
            match v.as_slice() {
                [one] => drop(self.make(one.action)),
                _ => self.filter_date_op(super::filter_tree::DateOp::Quick(false)),
            }
            return;
        }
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
        if let Some(k) = p.dates_criterion(&show) {
            let k = show.contains(&false).then_some(k);
            self.filter = Some(p);
            return self.filter_with(k);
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
            Key::Down => p.scroll(3),
            Key::Up => p.scroll(-3),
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
        b.iter().for_each(|(c, col)| access::named(*c, &format!("{}: {}", crate::lang::tr("Filtro"), ::spreadsheet::r1c1::column(*col))));
        self.areas.extend(b.into_iter().map(|(c, col)| (c, Action::FilterMenu(col))));
    }
    pub(super) fn paint_filter(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let Some(p) = &self.filter else { return };
        // The first line stays; the quick filters have none like it.
        let mut v = p.lines();
        let fixed = if p.quick { 0 } else { 1 };
        let rows = ROWS + 1 - fixed;
        let len = v.len() - fixed;
        let (field, from, missing) = (p.field.clone(), p.from.min(len.saturating_sub(rows)), p.missing);
        let standard = Action::Dialog(dialog::Act::Open(dialog::Open::Standard(p.table.map_or(p.col, |k| calc_tables::tag(k, p.col)))));
        let (table, pivot) = (p.table.is_some(), p.pivot.is_some());
        let lines: Vec<_> = v.drain(..fixed).collect::<Vec<_>>().into_iter().chain(v.into_iter().skip(from).take(rows)).collect();
        let clears = p.filtered.clone();
        let quick = (!pivot).then_some((p.quick, p.of, p.now.is_some()));
        let (colors, col) = (p.colors.clone(), p.table.map_or(p.col, |k| calc_tables::tag(k, p.col)));
        let height = colors.iter().filter(|c| !c.is_empty()).count() as f32 * 28. + 8. + if pivot { 0. } else if table { 2. } else { 3. } * 26. + if quick.is_some() { 26. } else { 0. } + if clears.is_some() { 26. } else { 0. } + 8. + 34. + (ROWS + 1) as f32 * 22. + if missing { 22. } else { 0. } + 40.;
        let (x, mut y) = (p.position.0.min(aw - WIDTH - 4.).max(2.), p.position.1.min(ah - height - 4.).max(2.));
        self.areas.push(([0., 0., aw, ah], Action::FilterClose));
        o.push(Command::Overlay { x: x + 2., y: y + 3., w: WIDTH, h: height, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x, y, w: WIDTH, h: height, color: t.bar });
        o.extend(render::frame(x, y, WIDTH, height, 1., t.line));
        self.areas.push(([x, y, WIDTH, height], Action::TextField(FieldId::Filter)));
        y += 4.;
        for d in [false, true].into_iter().filter(|_| !pivot) {
            self.button(o, sort_words(quick.map_or(Of::Numbers, |q| q.1), d), x + 4., y, 26., Action::FilterSort(d), t);
            y += 26.;
        }
        if !table && !pivot {
            self.button(o, "Filtro estándar…", x + 4., y, 26., standard, t);
            y += 26.;
        }
        if let Some(title) = clears {
            let s = if title.trim().is_empty() { crate::lang::tr("Borrar el filtro de esta columna").to_string() } else { trf!("Borrar el filtro de «{}»", title) };
            let c = [x + 4., y, WIDTH - 8., 26.];
            if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            self.raw_clipped(o, &s, x + 14., y + 13., WIDTH - 28., SIZE, t.text);
            self.areas.push((c, Action::FilterDates(super::filter_tree::DateOp::Clear)));
            y += 26.;
        }
        if let Some((open, of, on)) = quick {
            let s = match (open, of) {
                (true, _) => "Volver a los valores",
                (_, Of::Dates) => "Filtros de fecha",
                (_, Of::Texts) => "Filtros de texto",
                _ => "Filtros de número",
            };
            let s = format!("{}{}{}", if on && !open { "✓ " } else { "" }, crate::lang::tr(s), if open { "" } else { " ▸" });
            self.button(o, &s, x + 4., y, 26., Action::FilterDates(super::filter_tree::DateOp::Quick(!open)), t);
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
        for l in lines {
            let c = [x + 4., y, WIDTH - 16., 22.];
            if inside(c, self.mouse.0, self.mouse.1) {
                o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: t.over });
            }
            // With dates all the lines leave room for the arrow.
            let mut left = x + 10. + l.depth as f32 * 16.;
            self.areas.push((c, l.action));
            if quick.is_some_and(|q| q.1 == Of::Dates && !q.0) {
                if let Some((a, open)) = l.fold {
                    let f = [left - 4., y, 16., 22.];
                    self.label(o, if open { "▾" } else { "▸" }, f[0] + 3., y + 11., 11., t.text, false);
                    self.areas.push((f, a));
                }
                left += 14.;
            }
            let q = [left, y + 4., 14., 14.];
            self.paint_check(o, q, l.on == Some(true), t);
            if l.on.is_none() {
                // Only some.
                o.push(Command::Rect { x: q[0] + 3., y: q[1] + 6., w: 8., h: 2., color: t.accent });
            }
            self.raw_clipped(o, &l.text, left + 22., y + 11., x + WIDTH - 16. - left - 22., SIZE, t.text);
            y += 22.;
        }
        if len > rows {
            let (y0, h) = (y - rows as f32 * 22., rows as f32 * 22.);
            let g = (h * rows as f32 / len as f32).max(14.);
            let k = from as f32 / (len - rows) as f32;
            o.push(Command::Rect { x: x + WIDTH - 8., y: y0 + (h - g) * k, w: 4., h: g, color: t.muted });
        }
        y = p_end(y, rows, len);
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
