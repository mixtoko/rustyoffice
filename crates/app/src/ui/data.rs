//! Calc's Data menu: pivot tables, outline, subtotals, CSV import and goal seek.
//! Each panel lives in its own module; this one routes what comes from the window.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum DataAction {
    // Pivot tables.
    Pivot,
    Refresh,
    /// With the rows added under its source, or without them.
    RefreshWith(bool),
    RemovePivot,
    Collapse,
    /// The rows a value of a pivot table comes from, in a new sheet.
    Behind,
    /// Field of the list: select it or grab it.
    DField(u16),
    /// Puts a field where one of its kind goes, or takes it away.
    DToggle(u16),
    /// Filters, columns, rows or values box.
    DBox(u8),
    DRemove(u8, u16),
    DFunction(u16),
    /// The names of the values, among the rows or the columns: they are grabbed.
    DValues,
    /// Item of a field: shown or not. Without a number, all of them.
    DItem(Option<u16>),
    DBack,
    DOption(u8),
    /// Puts a field in groups, or takes them away.
    DGroups(bool),
    /// Sorting the items of a field, and leaving only the biggest ones.
    DOrder,
    /// Makes a calculated field or changes its formula, or takes it away.
    DFormula(bool),
    /// The layout and the style of a pivot table.
    DDesign,
    /// A sheet with the table for each value of one of its filters.
    FilterPages,
    // Outline.
    Group(bool),
    Ungroup(bool),
    Detail(bool),
    RemoveOutline,
    /// Groups what the formulas sum up.
    AutoOutline,
    /// Margin buttons: level, and plus or minus of a group.
    Level(bool, u8),
    GroupButton(bool, u32),
    Subtotals,
    SFunction,
    SFunctionIs(u8),
    SColumn(u16),
    SBy,
    SByIs(u16),
    SOption(u8),
    /// Which of the groups, one inside of another, is being chosen.
    SLevel(u8),
    // Tables of pages and XML files.
    FromFile,
    /// The same, from an address.
    FromWeb,
    /// Reads them again; with `true`, over what is next to them.
    RefreshAll(bool),
    // CSV.
    ImportCsv,
    CsvSep(u8),
    CsvOption(u8),
    CsvEncoding,
    CsvEncodingIs(u8),
    /// The types a column may have, and the one chosen (its place in `ColumnKind::ALL`).
    CsvKind(u16),
    CsvKindIs(u16, u8),
    /// Fixed width: a column starts, or no longer does, at that letter of the line.
    CsvCut(u16),
    CsvOutput,
    /// Reading it in another way, from the band over the sheet; the second one, knowing what is lost.
    CsvChange,
    CsvReread,
    /// As it seems that it should have been read.
    CsvAsSuggested,
    /// The rows that do not fit in a sheet: in others, or left out.
    CsvFit(bool),
    CsvBandClosed,
    // Tools.
    /// The charts that suit what is selected.
    Advised,
    GoalSeek,
    Statistics,
    Tool(super::data_tools::Tool),
    /// Text field of a panel.
    Focus(u8),
    Accept,
    Cancel,
}

pub(super) enum Panel {
    Pivot(super::pivot::PivotPanel),
    Subtotals(super::group::SubtotalsPanel),
    Csv(Box<super::import::PanelCsv>),
    GoalSeek(super::goal::GoalSeekPanel),
}
#[derive(Default)]
pub(super) struct Data {
    pub panel: Option<Panel>,
    /// The next CSV opened goes through the import dialog.
    pub import: bool,
    /// How sheets are written as CSV.
    pub output: ::spreadsheet::csv::Output,
    /// The Name Box while it is being typed in.
    pub bbox: Option<crate::text_field::TextField>,
}
impl Data {
    pub fn opened(&self) -> bool {
        self.panel.is_some()
    }
}

/// Shared panel sizes.
pub(super) const ROW_H: f32 = 22.;

impl App {
    pub(super) fn data_op(&mut self, a: DataAction) -> Option<WindowCommand> {
        if self.data.panel.is_some() && !self.belongs_to_panel(a) {
            return None;
        }
        match a {
            DataAction::Pivot => self.open_pivot(),
            DataAction::Refresh => self.refresh_pivot(),
            DataAction::RefreshWith(more) => self.refresh_pivot_with(more),
            DataAction::RemovePivot => self.remove_pivot(),
            DataAction::Collapse => self.toggle_pivot_item(),
            DataAction::Behind => {
                self.pivot_details(true);
            }
            DataAction::DField(_) | DataAction::DToggle(_) | DataAction::DBox(_) | DataAction::DRemove(..) | DataAction::DFunction(_) | DataAction::DValues | DataAction::DItem(_) | DataAction::DBack | DataAction::DOption(_) => self.placing(|s| s.pivot_action(a)),
            DataAction::DGroups(on) => self.pivot_groups(on),
            DataAction::DOrder => self.pivot_order(),
            DataAction::DFormula(true) => self.pivot_formula(),
            DataAction::DFormula(false) => self.drop_formula(),
            DataAction::DDesign => self.open_pivot_design(),
            DataAction::FilterPages => self.open_filter_pages(),
            DataAction::Group(f) => self.group(f, true),
            DataAction::Ungroup(f) => self.group(f, false),
            DataAction::Detail(show) => self.detail(show),
            DataAction::RemoveOutline => self.remove_outline(),
            DataAction::AutoOutline => self.auto_outline(),
            DataAction::Level(f, n) => self.outline_level(f, n),
            DataAction::GroupButton(f, i) => self.group_button(f, i),
            DataAction::Subtotals => self.open_subtotals(),
            DataAction::SFunction | DataAction::SFunctionIs(_) | DataAction::SColumn(_) | DataAction::SBy | DataAction::SByIs(_) | DataAction::SOption(_) | DataAction::SLevel(_) => self.subtotals_action(a),
            DataAction::FromFile => return self.request_data(),
            DataAction::FromWeb => self.request_address(),
            DataAction::RefreshAll(over) => self.refresh_data(over),
            DataAction::ImportCsv => return self.request_csv(),
            DataAction::CsvSep(_) | DataAction::CsvOption(_) | DataAction::CsvEncoding | DataAction::CsvEncodingIs(_) | DataAction::CsvKind(_) | DataAction::CsvKindIs(..) | DataAction::CsvCut(_) => self.csv_action(a),
            DataAction::CsvOutput => self.output_options(),
            DataAction::CsvChange => self.change_csv(),
            DataAction::CsvReread => self.reread_csv(),
            DataAction::CsvAsSuggested => self.csv_as_suggested(),
            DataAction::CsvFit(sheets) => self.fit_csv(sheets),
            DataAction::CsvBandClosed => self.close_csv_band(),
            DataAction::Advised => self.open_advised_charts(),
            DataAction::GoalSeek => self.open_goal_seek(),
            DataAction::Statistics => self.statistics(),
            DataAction::Tool(t) => self.data_tool(t),
            DataAction::Focus(i) => self.data_focus(i),
            DataAction::Accept => self.accept_data(),
            DataAction::Cancel => self.close_data(),
        }
        None
    }
    fn belongs_to_panel(&self, a: DataAction) -> bool {
        !matches!(a, DataAction::Pivot | DataAction::FilterPages | DataAction::Refresh | DataAction::RefreshWith(_) | DataAction::RemovePivot | DataAction::Collapse | DataAction::Behind | DataAction::Group(_) | DataAction::Ungroup(_) | DataAction::Detail(_) | DataAction::RemoveOutline | DataAction::AutoOutline | DataAction::Level(..) | DataAction::GroupButton(..) | DataAction::Subtotals | DataAction::FromFile | DataAction::FromWeb | DataAction::RefreshAll(_) | DataAction::ImportCsv | DataAction::CsvOutput | DataAction::CsvChange | DataAction::CsvReread | DataAction::CsvFit(_) | DataAction::CsvBandClosed | DataAction::Advised | DataAction::GoalSeek | DataAction::Statistics | DataAction::Tool(_))
    }
    /// Id of the visible tab: a panel belongs to one tab.
    pub(super) fn current_tab(&self) -> u64 {
        self.tabs.get(self.current).map_or(0, |p| p.id)
    }
    /// Entries of the «Datos» menu that belong to this module.
    pub(super) fn data_entries(&mut self) -> Vec<bar::Choice> {
        let mut v = vec![rule()];
        let in_pivot = self.pivot_here().is_some();
        v.push(op(if in_pivot { "Cambiar la tabla dinámica…" } else { "Tabla dinámica…" }, "", Action::Data(DataAction::Pivot)));
        if in_pivot {
            v.extend([op("Actualizar la tabla dinámica", "", Action::Data(DataAction::Refresh)), op("Diseño de la tabla dinámica…", "", Action::Data(DataAction::DDesign)), op("Mostrar u ocultar el detalle", "", Action::Data(DataAction::Collapse)), op("Ver las filas de este valor", "", Action::Data(DataAction::Behind)), op("Ordenar el campo…", "", Action::Data(DataAction::DOrder)), op("Agrupar el campo…", "", Action::Data(DataAction::DGroups(true))), op("Desagrupar el campo", "", Action::Data(DataAction::DGroups(false))), op("Campo calculado…", "", Action::Data(DataAction::DFormula(true))), op("Quitar la tabla dinámica", "", Action::Data(DataAction::RemovePivot))]);
        }
        v.extend([
            rule(),
            op("Agrupar filas", "Alt+Mayús+→", Action::Data(DataAction::Group(true))),
            op("Agrupar columnas", "", Action::Data(DataAction::Group(false))),
            op("Desagrupar filas", "Alt+Mayús+←", Action::Data(DataAction::Ungroup(true))),
            op("Desagrupar columnas", "", Action::Data(DataAction::Ungroup(false))),
            op("Ocultar detalle", "", Action::Data(DataAction::Detail(false))),
            op("Mostrar detalle", "", Action::Data(DataAction::Detail(true))),
            op("Esquema automático", "", Action::Data(DataAction::AutoOutline)),
            op("Quitar el esquema", "", Action::Data(DataAction::RemoveOutline)),
            op("Subtotales…", "", Action::Data(DataAction::Subtotals)),
            rule(),
            op("Importar CSV…", "", Action::Data(DataAction::ImportCsv)),
            op("Opciones al guardar como CSV…", "", Action::Data(DataAction::CsvOutput)),
            op("Estadísticas descriptivas", "", Action::Data(DataAction::Statistics)),
            op("Buscar objetivo…", "", Action::Data(DataAction::GoalSeek)),
        ]);
        v.extend(self.tool_entries());
        v
    }
    /// Data entries for the right-click menu.
    pub(super) fn pivot_options(&mut self) -> Vec<bar::Choice> {
        if self.pivot_here().is_none() {
            return vec![];
        }
        vec![op("Actualizar la tabla dinámica", "", Action::Data(DataAction::Refresh)), op("Cambiar la tabla dinámica…", "", Action::Data(DataAction::Pivot)), op("Diseño de la tabla dinámica…", "", Action::Data(DataAction::DDesign)), op("Mostrar u ocultar el detalle", "", Action::Data(DataAction::Collapse)), op("Ver las filas de este valor", "", Action::Data(DataAction::Behind)), op("Ordenar el campo…", "", Action::Data(DataAction::DOrder)), op("Agrupar el campo…", "", Action::Data(DataAction::DGroups(true))), op("Desagrupar el campo", "", Action::Data(DataAction::DGroups(false))), op("Campo calculado…", "", Action::Data(DataAction::DFormula(true))), rule()]
    }
    pub(super) fn close_data(&mut self) {
        self.stop_pointing();
        self.data.panel = None;
    }
    fn accept_data(&mut self) {
        self.stop_pointing();
        match &self.data.panel {
            Some(Panel::Pivot(_)) => self.accept_pivot(),
            Some(Panel::Subtotals(_)) => self.accept_subtotals(),
            Some(Panel::Csv(_)) => self.accept_csv(),
            Some(Panel::GoalSeek(_)) => self.accept_goal_seek(),
            None => {}
        }
    }
    fn data_focus(&mut self, i: u8) {
        // Clicking the panel background takes the focus away from the field.
        let on = i != u8::MAX;
        match &mut self.data.panel {
            Some(Panel::Pivot(p)) => p.focus = on,
            Some(Panel::Csv(p)) => p.focus = on.then_some(i),
            Some(Panel::GoalSeek(p)) if on => p.focus = i,
            _ => {}
        }
        if let Some(c) = on.then(|| self.data_field(i)).flatten() {
            c.all();
        }
    }
    /// The field that has the keyboard, if any.
    pub(super) fn data_focused(&self) -> Option<u8> {
        match self.data.panel.as_ref()? {
            Panel::Pivot(p) => p.focus.then_some(0),
            Panel::Csv(p) => p.focus,
            Panel::GoalSeek(p) => Some(p.focus).filter(|i| (*i as usize) < p.fields.len()),
            Panel::Subtotals(_) => None,
        }
    }
    /// Text field being typed in a panel.
    pub(super) fn data_field(&mut self, i: u8) -> Option<&mut TextField> {
        match self.data.panel.as_mut()? {
            Panel::Pivot(p) => {
                p.focus = true;
                Some(&mut p.cell)
            }
            Panel::Csv(p) => {
                p.focus = Some(i);
                Some(p.field(i))
            }
            Panel::GoalSeek(p) => {
                p.focus = i;
                p.fields.get_mut(i as usize)
            }
            Panel::Subtotals(_) => None,
        }
    }
    pub(super) fn data_key(&mut self, k: Key, m: Mods, text: Option<&str>) -> Option<WindowCommand> {
        if m.ctrl && k == Key::Char('v') {
            return Some(WindowCommand::Paste);
        }
        match &self.data.panel {
            Some(Panel::Pivot(_)) => self.placing(|s| s.pivot_key(k, m, text)),
            Some(Panel::Subtotals(_)) => self.subtotals_key(k),
            Some(Panel::Csv(_)) => self.csv_key(k, m, text),
            Some(Panel::GoalSeek(_)) => self.goal_seek_key(k, m, text),
            None => {}
        }
        None
    }
    pub(super) fn paste_data(&mut self, s: &str) {
        let i = match &self.data.panel {
            Some(Panel::Pivot(p)) if p.focus => 0,
            Some(Panel::Csv(p)) => match p.focus {
                Some(i) => i,
                None => return,
            },
            Some(Panel::GoalSeek(p)) => p.focus,
            _ => return,
        };
        if let Some(c) = self.data_field(i) {
            c.put(s);
        }
    }
    pub(super) fn data_wheel(&mut self, dy: f64) {
        match &mut self.data.panel {
            Some(Panel::Pivot(p)) => p.scroll(&mut self.wheel, dy),
            Some(Panel::Csv(p)) => p.scroll(&mut self.wheel, dy),
            Some(Panel::Subtotals(p)) => p.scroll(&mut self.wheel, dy),
            _ => {}
        }
    }
    /// Mouse released after grabbing something in a panel. Tells whether it was handled.
    pub(super) fn data_release(&mut self, x: f32, y: f32) -> bool {
        self.placing(|s| s.drop_field(x, y))
    }
    fn drop_field(&mut self, x: f32, y: f32) -> bool {
        let target = self.area(x, y);
        let Some(Panel::Pivot(p)) = &mut self.data.panel else { return false };
        let Some(c) = p.grabbed.take() else { return false };
        let far = (x - self.pressed.0).abs() >= 4. || (y - self.pressed.1).abs() >= 4.;
        if !far {
            return false;
        }
        match target {
            Some(Action::Data(DataAction::DBox(k) | DataAction::DRemove(k, _))) => p.drop_at(c, k, None),
            Some(Action::Data(DataAction::DFunction(_))) => p.drop_at(c, 3, None),
            // Over another one, it goes before it.
            Some(Action::Data(DataAction::DValues)) => p.drop_at(c, 1 + p.def.on_rows as u8, Some(super::pivot::VALUES)),
            Some(Action::Data(DataAction::DItem(Some(x)))) => {
                let x = x as usize;
                let k = if p.def.rows.contains(&x) { 2 } else { p.def.columns.contains(&x) as u8 };
                p.drop_at(c, k, Some(x));
            }
            Some(Action::Data(DataAction::DField(_))) if c != super::pivot::VALUES => p.def.remove(c),
            _ => {}
        }
        true
    }
    /// Keyboard shortcuts of the Data menu, with a sheet in view.
    pub(super) fn data_shortcut(&mut self, k: Key, m: Mods) -> bool {
        if !(m.alt && m.shift) || !matches!(self.view(), Some(View::Sheet(_))) || self.is_editing() {
            return false;
        }
        match k {
            Key::Right => self.group(true, true),
            Key::Left => self.group(true, false),
            _ => return false,
        }
        true
    }
    pub(super) fn paint_data(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, t: &Theme) {
        let here = self.current_tab();
        let own = match &self.data.panel {
            Some(Panel::Pivot(p)) => p.tab,
            Some(Panel::Subtotals(p)) => p.tab,
            Some(Panel::Csv(p)) => p.tab,
            Some(Panel::GoalSeek(p)) => p.tab,
            None => return,
        };
        if own != here {
            self.data.panel = None;
            return;
        }
        // A dialog opened from a panel is over it.
        if self.dialog.is_some() {
            return;
        }
        match &self.data.panel {
            Some(Panel::Pivot(_)) => self.paint_pivot(o, aw, ah, t),
            Some(Panel::Subtotals(_)) => self.paint_subtotals(o, aw, ah, t),
            Some(Panel::Csv(_)) => self.paint_csv(o, aw, ah, t),
            Some(Panel::GoalSeek(_)) => self.paint_goal_seek(o, aw, ah, t),
            None => {}
        }
    }
    /// Frame of a centered panel. Returns its corner.
    pub(super) fn panel_frame(&mut self, o: &mut Vec<Command>, aw: f32, ah: f32, w: f32, h: f32, title: &str, t: &Theme) -> (f32, f32) {
        let (x, y) = self.placed(title, [((aw - w) / 2.).max(2.), ((ah - h) / 3.).max(2.), w, h], [aw, ah]);
        // Only a button or Esc leaves it: a click outside would lose what was chosen.
        self.areas.push(([0., 0., aw, ah], Action::Data(DataAction::Focus(u8::MAX))));
        self.dialog_panel(o, [x, y, w, h], [aw, ah], 12., title, t);
        // Clicking inside, outside the controls, does nothing.
        self.areas.push(([x, y, w, h], Action::Data(DataAction::Focus(u8::MAX))));
        (x, y)
    }
    /// Text field of a panel, with its click zone.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn panel_field(&mut self, o: &mut Vec<Command>, c: &TextField, bbox: Rect, i: u8, focus: bool, t: &Theme) {
        o.push(Command::Rect { x: bbox[0], y: bbox[1], w: bbox[2], h: bbox[3], color: t.field });
        o.extend(render::frame(bbox[0], bbox[1], bbox[2], bbox[3], 1., if focus && !self.ring_shown { t.accent } else { t.handle }));
        let face = self.fonts.find("Carlito", false, false);
        if focus {
            let e = self.paint_field(o, c, [bbox[0] + 5., bbox[1] + 1., bbox[2] - 10., bbox[3] - 2.], &face, SIZE, t.text, t);
            self.drawn_fields.push((FieldId::Data(i), e));
            self.areas.push((bbox, Action::TextField(FieldId::Data(i))));
        } else {
            self.clipped(o, &c.text, bbox[0] + 5., bbox[1] + bbox[3] / 2., bbox[2] - 10., SIZE, t.text);
            self.areas.push((bbox, Action::Data(DataAction::Focus(i))));
        }
    }
    /// Checkbox with its label. Returns the width.
    pub(super) fn panel_checkbox(&mut self, o: &mut Vec<Command>, x: f32, y: f32, s: &str, on: bool, a: Action, t: &Theme) -> f32 {
        self.paint_check(o, [x, y + 4., 14., 14.], on, t);
        let w = self.label(o, s, x + 20., y + 11., SIZE, t.text, false);
        self.areas.push(([x - 2., y, w + 26., ROW_H], a));
        w + 34.
    }
    /// Radio button. Returns the width.
    pub(super) fn panel_option(&mut self, o: &mut Vec<Command>, x: f32, y: f32, s: &str, on: bool, a: Action, t: &Theme) -> f32 {
        self.radio(o, s, x - 2., y - 2., on, a, t)
    }
    /// Selection in the sheet, after closing any cell edit.
    pub(super) fn sheet_and_selection(&mut self) -> Option<(usize, ::spreadsheet::Range, (u32, u32))> {
        if !self.confirm_cell(0, 0) {
            return None;
        }
        self.active()
    }
}
