//! Tables of RustyCalc: Insert > Table (Ctrl+T, or Ctrl+Alt+T where the language uses it), Table Design, the gallery of table styles and
//! the filter buttons of tables.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use crate::ui::pointing::Points;
use ::spreadsheet::table_styles::{self, Options};
use ::spreadsheet::tables::{Total, FUNCTIONS};
use ::spreadsheet::{first_totals, Range, TableSettings};

const RANGE: u8 = 1;
const HEADER: u8 = 2;
const STYLE: u8 = 3;
const NAME: u8 = 4;
const TOTALS: u8 = 5;
const BANDED_ROWS: u8 = 6;
const BANDED_COLUMNS: u8 = 7;
const FIRST: u8 = 8;
const LAST: u8 = 9;
const BUTTONS: u8 = 10;
const TOTAL: u8 = 11;
const TO_RANGE: u8 = 12;

/// Filter buttons of tables carry the place of the table above the column.
pub(super) const TABLE_BUTTON: u32 = 1 << 16;
pub(super) fn tag(table: usize, col: u32) -> u32 {
    (table as u32 + 1) * TABLE_BUTTON + col
}
/// Table and column of a button; `None` for those of the sheet's filter.
pub(super) fn tagged(tag: u32) -> Option<(usize, u32)> {
    Some(((tag / TABLE_BUTTON).checked_sub(1)? as usize, tag % TABLE_BUTTON))
}
/// Kinds of chart that suit a pivot table, by their place in the list of charts: all but
/// scatter, bubbles and stock.
const PIVOT_KINDS: [u8; 8] = [0, 1, 2, 3, 4, 6, 7, 10];

/// Names of the families of styles, as shown.
const FAMILY_NAMES: [&str; 3] = ["Claro", "Medio", "Oscuro"];
/// What the totals row can show, in the order of the list.
const TOTAL_NAMES: [&str; 9] = ["Ninguno", "Suma", "Promedio", "Cuenta", "Contar números", "Máximo", "Mínimo", "Desviación estándar", "Varianza"];

/// «Ninguno» and then the 60 styles.
fn style_names() -> Vec<String> {
    let mut v = vec![crate::lang::tr("Ninguno").to_string()];
    for (k, (_, n)) in table_styles::FAMILIES.iter().enumerate() {
        v.extend((1..=*n).map(|i| format!("{} {i}", crate::lang::tr(FAMILY_NAMES[k]))));
    }
    v
}
/// The name of one, as the list says it; the file's own if it is not one of them.
pub(super) fn shown_style(s: &str) -> String {
    let Some(mut i) = style_place(Some(s)).checked_sub(1) else { return s.into() };
    for (k, (_, n)) in table_styles::FAMILIES.iter().enumerate() {
        if i < *n as usize {
            return format!("{} {}", crate::lang::tr(FAMILY_NAMES[k]), i + 1);
        }
        i -= *n as usize;
    }
    s.into()
}
fn style_place(s: Option<&str>) -> usize {
    s.and_then(table_styles::index).map_or(0, |i| i + 1)
}
fn style_at(i: usize) -> Option<String> {
    (i > 0).then(|| table_styles::name(i - 1))
}
fn total_place(x: &Total) -> usize {
    match x {
        Total::Function(f) => FUNCTIONS.iter().position(|y| y.0 == *f).map_or(0, |i| i + 1),
        _ => 0,
    }
}
fn bits(o: Options) -> u8 {
    [o.header, o.totals, o.banded_rows, o.banded_columns, o.first_column, o.last_column].iter().enumerate().map(|(k, x)| (*x as u8) << k).sum()
}
fn options(b: u8) -> Options {
    let on = |k: u8| b & (1 << k) != 0;
    Options { header: on(0), totals: on(1), banded_rows: on(2), banded_columns: on(3), first_column: on(4), last_column: on(5) }
}

/// Insert > Table.
struct NewTable {
    header: bool,
    style: usize,
}
impl Content for NewTable {
    fn title(&self) -> String {
        "Crear tabla".into()
    }
    fn width(&self) -> f32 {
        520.
    }
    fn points(&self, id: u8) -> Points {
        match id {
            RANGE => Points::Range,
            _ => Points::No,
        }
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let o = Options { header: true, totals: false, banded_rows: true, banded_columns: false, first_column: false, last_column: false };
        vec![
            vec![Control::Label("Datos de la tabla".into()), Control::TextField { id: RANGE, width: 200. }],
            vec![Control::Checkbox { id: HEADER, text: "La tabla tiene encabezados".into(), on: self.header }],
            vec![Control::Label("Estilo".into())],
            vec![Control::List { id: STYLE, width: 200., rows: 9, options: style_names(), selected: self.style }, Control::TableStyle(self.style as u8, bits(o))],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(HEADER) => self.header = !self.header,
            Act::Choose(STYLE, i) => self.style = (i as usize).min(table_styles::COUNT),
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (i, r) = dialog::form::range(app, d.text(RANGE))?;
        let (header, style) = (self.header, style_at(self.style));
        app.dialog_edit(|e, v| e.create_table(&mut v.workbook, i, r, header, style.as_deref()))?;
        app.grow_titles(i, r);
        Ok(())
    }
}

impl Design {
    /// The totals row just ticked shows what it is going to have, unless another total was chosen.
    fn propose(&mut self, app: &mut App) {
        let Some(c) = self.column.as_mut().filter(|c| self.settings.totals && c.2 == self.total) else { return };
        let Some(h) = app.sheet_view().and_then(|v| v.workbook.sheets.get(self.sheet)) else { return };
        let Some(t) = h.tables.get(self.table).filter(|t| t.totals_row.iter().all(|x| *x == Total::None)) else { return };
        if let Some(x) = first_totals(h, t).get(c.0) {
            self.total = total_place(x);
            c.2 = self.total;
        }
    }
}
/// Table Design: the name, style and options of the table under the cursor.
struct Design {
    sheet: usize,
    table: usize,
    settings: TableSettings,
    style: usize,
    /// Column of the cursor, and the total chosen for it.
    column: Option<(usize, String, usize)>,
    /// The one it has, or that a new totals row would give it.
    total: usize,
    range: Range,
}
impl Content for Design {
    fn title(&self) -> String {
        "Diseño de tabla".into()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn points(&self, id: u8) -> Points {
        match id {
            RANGE => Points::Range,
            _ => Points::No,
        }
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let s = &self.settings;
        let check = |id, text: &str, on| Control::Checkbox { id, text: text.into(), on };
        let o = Options { header: s.header, totals: s.totals, banded_rows: s.banded_rows, banded_columns: s.banded_columns, first_column: s.first_column, last_column: s.last_column };
        let mut v = vec![
            vec![Control::Label("Nombre".into()), Control::TextField { id: NAME, width: 200. }, Control::Label("Rango".into()), Control::TextField { id: RANGE, width: 120. }],
            vec![
                Control::Column(
                    250.,
                    vec![
                        vec![check(HEADER, "Fila de encabezado", s.header)],
                        vec![check(TOTALS, "Fila de totales", s.totals)],
                        vec![check(BANDED_ROWS, "Filas con bandas", s.banded_rows)],
                        vec![check(BANDED_COLUMNS, "Columnas con bandas", s.banded_columns)],
                        vec![check(FIRST, "Primera columna", s.first_column)],
                        vec![check(LAST, "Última columna", s.last_column)],
                        vec![check(BUTTONS, "Botón de filtro", s.filter_buttons)],
                    ],
                ),
                Control::TableStyle(self.style as u8, bits(o)),
            ],
            vec![Control::Label("Estilo".into()), Control::Dropdown { id: STYLE, width: 200., options: style_names(), selected: self.style }],
        ];
        if let Some((_, name, k)) = &self.column {
            let names = TOTAL_NAMES.iter().map(|n| crate::lang::tr(n).to_string()).collect();
            v.push(vec![Control::Label(trf!("Total de «{}»", name)), Control::Dropdown { id: TOTAL, width: 200., options: names, selected: *k }]);
        }
        v.push(vec![Control::Button { id: TO_RANGE, text: "Convertir en rango".into() }]);
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        let s = &mut self.settings;
        match a {
            Act::Toggle(HEADER) => {
                s.header = !s.header;
                // The buttons are in the header: they go and come back with it.
                s.filter_buttons = s.header;
            }
            Act::Toggle(TOTALS) => {
                s.totals = !s.totals;
                self.propose(app);
            }
            Act::Toggle(BANDED_ROWS) => s.banded_rows = !s.banded_rows,
            Act::Toggle(BANDED_COLUMNS) => s.banded_columns = !s.banded_columns,
            Act::Toggle(FIRST) => s.first_column = !s.first_column,
            Act::Toggle(LAST) => s.last_column = !s.last_column,
            Act::Toggle(BUTTONS) => s.filter_buttons = !s.filter_buttons && s.header,
            Act::Choose(STYLE, i) => self.style = (i as usize).min(table_styles::COUNT),
            Act::Choose(TOTAL, i) => {
                if let Some(c) = &mut self.column {
                    c.2 = (i as usize).min(TOTAL_NAMES.len() - 1);
                    // To be seen it needs its row.
                    s.totals |= c.2 > 0;
                }
            }
            Act::Button(TO_RANGE) => {
                let (i, k) = (self.sheet, self.table);
                match app.dialog_edit(|e, v| e.table_to_range(&mut v.workbook, i, k)) {
                    Ok(()) => d.close = true,
                    Err(e) => d.note = Some(e),
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let mut s = self.settings.clone();
        (s.name, s.style) = (d.text(NAME).trim().to_string(), style_at(self.style));
        let (j, r) = dialog::form::range(app, d.text(RANGE))?;
        if j != self.sheet {
            return Err("La tabla no puede pasar a otra hoja".into());
        }
        let total = self.column.as_ref().filter(|c| c.2 != self.total).map(|(c, _, k)| (*c, total_at(*k)));
        let range = (r != self.range).then_some(r);
        let (i, k) = (self.sheet, self.table);
        let same = |t: &::spreadsheet::Table| TableSettings::of(t) == s;
        if total.is_none() && range.is_none() && app.sheet_view().and_then(|v| v.workbook.sheets.get(i)?.tables.get(k)).is_some_and(same) {
            return Ok(());
        }
        app.dialog_edit(|e, v| e.change_table(&mut v.workbook, i, k, &s, total, range))
    }
}

/// The table whose totals row has that cell, and its column in it.
pub(super) fn total_in(h: &::spreadsheet::Sheet, f: u32, c: u32) -> Option<(usize, usize)> {
    let k = h.tables.iter().position(|t| t.totals && t.range.f1 == f && (t.range.c0..=t.range.c1).contains(&c))?;
    Some((k, (c - h.tables[k].range.c0) as usize))
}
fn total_at(k: usize) -> Total {
    k.checked_sub(1).and_then(|k| FUNCTIONS.get(k)).map_or(Total::None, |x| Total::Function(x.0))
}

impl App {
    /// The functions that a total of a table may have, under its cell.
    pub(super) fn open_total_list(&mut self) {
        let Some(v) = self.sheet_view() else { return };
        let (Some(h), Some((_, (f, c)))) = (v.sheet(), v.selection()) else { return };
        let Some((k, j)) = total_in(&h, f, c) else { return };
        let now = match &h.tables[k].totals_row[j] {
            Total::Label(_) | Total::Custom(_) => usize::MAX,
            x => total_place(x),
        };
        let b = v.bbox(h.merged_at(f, c).unwrap_or(Range::single(f, c)));
        let mark = |on: bool, s: &str| format!("{}{}", if on { "✓ " } else { bar::NO_MARK }, crate::lang::tr(s));
        let mut o: Vec<bar::Choice> = TOTAL_NAMES.iter().enumerate().map(|(k, n)| op(mark(k == now, n), "", Action::Dialog(Act::Value(k as u16)))).collect();
        o.push(op(mark(false, "Más funciones") + "…", "", Action::Dialog(Act::Open(dialog::Open::FunctionWizard))));
        self.open_menu(b[0], b[1] + b[3] + 1., o);
    }
    /// Gives the total of the active cell the function `k` of that list.
    pub(super) fn choose_total(&mut self, k: usize) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, _, (f, c))) = self.active() else { return };
        let Some((t, j)) = self.sheet_view().and_then(|v| total_in(&*v.sheet()?, f, c)) else { return };
        if self.edit(|e, v| e.set_total(&mut v.workbook, i, t, j, total_at(k))).is_some() {
            self.grow_columns(&[Range::single(f, c)]);
        }
    }
    /// Insert > Table, on the selection or the data around the cursor.
    pub(super) fn open_new_table(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, r, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        if v.workbook.table_at(i, f, c).is_some() {
            return self.open_table_design();
        }
        let Some(h) = v.sheet() else { return };
        let r = if (r.f0, r.c0) == (r.f1, r.c1) { sheet::whole_block(&h, f, c) } else { r };
        // Of a whole sheet, or of whole columns, what has something.
        let r = if r.f1 + 1 == ::spreadsheet::MAX_ROWS || r.c1 + 1 == ::spreadsheet::MAX_COLS { h.in_use(r) } else { r };
        let header = v.workbook.has_titles(&h, r);
        let style = style_place(Some(table_styles::DEFAULT));
        self.open_dialog(Box::new(NewTable { header, style }), vec![(RANGE, ::spreadsheet::r1c1::cells(r))], RANGE);
    }
    /// Table Design of the table under the cursor.
    pub(super) fn open_table_design(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, _, (f, c))) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some((k, t)) = v.workbook.table_at(i, f, c) else {
            return self.notify("Pon el cursor dentro de una tabla");
        };
        let j = (c - t.range.c0) as usize;
        let total = total_place(&t.totals_row[j]);
        let column = Some((j, t.columns[j].clone(), total));
        let d = Design { sheet: i, table: k, settings: TableSettings::of(t), style: style_place(t.style.as_deref()), column, total, range: t.range };
        let fields = vec![(NAME, t.name.clone()), (RANGE, ::spreadsheet::r1c1::cells(t.range))];
        self.open_dialog(Box::new(d), fields, NAME);
    }
    /// The style of the table under the cursor and its parts, in the order of the ribbon.
    pub(super) fn sheet_table_look(&mut self) -> Option<(String, [bool; 6])> {
        let (i, _, (f, c)) = self.active()?;
        let t = self.sheet_view()?.workbook.table_at(i, f, c)?.1;
        Some((t.style.clone().unwrap_or_default(), [t.header, t.totals, t.first_column, t.last_column, t.banded_rows, t.banded_columns]))
    }
    /// Another style for it, or the same with other parts.
    pub(super) fn set_sheet_table_look(&mut self, style: Option<String>, [header, totals, first, last, rows, cols]: [bool; 6]) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, _, (f, c))) = self.active() else { return };
        let Some((k, mut s)) = self.sheet_view().and_then(|v| v.workbook.table_at(i, f, c).map(|(k, t)| (k, TableSettings::of(t)))) else { return };
        // The buttons are in the header: they go and come back with it.
        if header != s.header {
            s.filter_buttons = header;
        }
        (s.header, s.totals, s.first_column, s.last_column, s.banded_rows, s.banded_columns) = (header, totals, first, last, rows, cols);
        if style.is_some() {
            s.style = style;
        }
        self.edit(|e, v| e.change_table(&mut v.workbook, i, k, &s, None, None));
    }
    /// Entries of the «Datos» menu for tables.
    pub(super) fn table_entries(&mut self) -> Vec<bar::Choice> {
        let cmd = |k| Action::Data(data::DataAction::Tool(data_tools::Tool::Table(k)));
        let inside = self.active().zip(self.sheet_view()).is_some_and(|((i, _, (f, c)), v)| v.workbook.table_at(i, f, c).is_some());
        let k = self.keys_of(super::keys::TABLE);
        let mut v = if inside {
            vec![op("Diseño de tabla…", k, cmd(1)), op("Convertir en rango", "", cmd(2))]
        } else {
            vec![op("Tabla…", k, cmd(0))]
        };
        v.push(op("Segmentación de datos…", "", Action::Data(data::DataAction::Tool(data_tools::Tool::Slicers))));
        if self.pivot_here().is_some() {
            v.push(op("Escala de tiempo…", "", Action::Data(data::DataAction::Tool(data_tools::Tool::Timelines))));
        }
        if self.chosen_slicer().is_some() {
            v.push(slicers::settings_entry());
        }
        if self.pivot_here().is_some() {
            v.push(op(format!("{} ▸", crate::lang::tr("Gráfico dinámico")), "", cmd(3)));
        }
        if self.chosen_pivot_chart().is_some() {
            v.push(op(format!("{} ▸", crate::lang::tr("Tipo de gráfico dinámico")), "", cmd(4)));
        }
        v
    }
    pub(super) fn table_tool(&mut self, k: u8) {
        match k {
            0 => self.open_new_table(),
            1 => self.open_table_design(),
            3 | 4 => self.pivot_chart_menu(k == 4),
            _ => {
                let Some((i, _, (f, c))) = self.active() else { return };
                let Some(k) = self.sheet_view().and_then(|v| v.workbook.table_at(i, f, c).map(|x| x.0)) else { return };
                self.edit(|e, v| e.table_to_range(&mut v.workbook, i, k));
            }
        }
    }
    /// The chosen object, if it is a pivot chart.
    pub(super) fn chosen_pivot_chart(&mut self) -> Option<usize> {
        let v = self.sheet_view()?;
        let n = v.selected?;
        matches!(&v.sheet()?.objects.get(n)?.content, ::spreadsheet::Content::Chart(g) if g.pivot.is_some()).then_some(n)
    }
    /// The kinds of pivot chart, for a new one or to change the chosen one.
    fn pivot_chart_menu(&mut self, change: bool) {
        let current = if change { self.chosen_pivot_chart() } else { None }.and_then(|n| match &self.sheet_view()?.sheet()?.objects.get(n)?.content {
            ::spreadsheet::Content::Chart(g) => Some(ooxml::chart::preset::kind_of(g)),
            _ => None,
        });
        let cmd = |k| Action::Data(data::DataAction::Tool(data_tools::Tool::PivotChart(k, change)));
        let v = PIVOT_KINDS.iter().map(|k| {
            let name = ::spreadsheet::objects::CHARTS[*k as usize];
            if current == Some(*k as usize) { op(format!("{} ✓", crate::lang::tr(name)), "", cmd(*k)) } else { op(name, "", cmd(*k)) }
        });
        let v = v.collect();
        let (x, y) = self.menu_pos;
        self.open_menu(x, y, v);
    }
    /// A chart of the pivot table under the cursor, or another kind for the chosen one.
    pub(super) fn pivot_chart(&mut self, kind: u8, change: bool) {
        let kind = kind as usize;
        if change {
            let Some(n) = self.chosen_pivot_chart() else { return };
            self.edit(|e, v| e.set_pivot_chart_kind(&mut v.workbook, v.idx, n, kind));
            if let Some(v) = self.sheet_view() {
                v.selected = Some(n);
            }
            return;
        }
        let Some((i, k)) = self.pivot_here() else { return self.notify("Pon el cursor en una tabla dinámica") };
        if let Some(o) = self.edit(|e, v| e.insert_pivot_chart(&mut v.workbook, i, k, kind)) {
            if let Some(v) = self.sheet_view() {
                v.selected = Some(o);
            }
        }
    }
    /// Field buttons over the pivot charts in view: the fields of values, of the axis and of
    /// the legend of its table. The sheet is white with the dark theme too, and so are they.
    pub(super) fn paint_pivot_charts(&mut self, o: &mut Vec<Command>) {
        let Some(View::Sheet(v)) = self.view() else { return };
        let Some(h) = v.sheet() else { return };
        if !h.objects.iter().any(|x| matches!(&x.content, ::spreadsheet::Content::Chart(g) if g.pivot.is_some())) {
            return;
        }
        let mut boxes: Vec<(usize, Rect, Rect, Vec<String>)> = vec![];
        for n in 0..h.objects.len() {
            for (b, pane) in v.object_boxes(n) {
                if let Some((_, names)) = v.workbook.pivot_chart_fields(v.idx, n) {
                    boxes.push((n, v.seen(b), v.seen(pane), names));
                }
            }
        }
        for (n, c, pane, names) in boxes {
            o.push(Command::Clip { x: pane[0], y: pane[1], w: pane[2], h: pane[3] });
            let (mut x, y) = (c[0] + 6., c[1] + 6.);
            for (b, s) in names.into_iter().enumerate() {
                let w = (self.raw_width(&s, 12., false) + 22.).min(c[0] + c[2] - x - 6.);
                if w < 30. {
                    break;
                }
                let q = [x, y, w, 20.];
                o.push(Command::Rect { x, y, w, h: 20., color: 0xF3F4F6 });
                o.extend(render::frame(x, y, w, 20., 1., 0x9AA0A6));
                self.raw_clipped(o, &s, x + 5., y + 10., w - 20., 12., 0x1F2328);
                o.push(Command::Polygon { points: vec![(x + w - 12., y + 8.), (x + w - 5., y + 8.), (x + w - 8.5, y + 13.)], color: 0x4B5058 });
                if let Some(q) = crate::sheet_view::slicers::cut(q, pane) {
                    self.areas.push((q, Action::Data(data::DataAction::Tool(data_tools::Tool::PivotField(n as u16, b as u8)))));
                }
                x += w + 4.;
            }
            o.push(Command::EndClip);
        }
    }
    /// A field button of a pivot chart: the items of that field, to choose which are shown. That
    /// of a value has none: it leads to its table, ready to change.
    pub(super) fn pivot_field(&mut self, n: usize, b: usize) {
        let Some((i, k, d, field)) = self.edit(|e, v| e.pivot_button(&v.workbook, v.idx, n, b)) else { return };
        if let Some(c) = field {
            return self.open_pivot_filter(i, k, c, &d);
        }
        let Some(v) = self.sheet_view() else { return };
        let Some(((j, r), _)) = v.workbook.pivot_chart_fields(v.idx, n) else { return };
        if j != v.idx {
            v.go_to_sheet(j);
        }
        v.selected = None;
        v.go_to_cell(r.f0, r.c0);
        v.choose(Range::single(r.f0, r.c0));
        self.make(Action::Data(data::DataAction::Pivot));
    }
    /// The look of a table style in a dialog.
    pub(in crate::ui) fn paint_table_style(&mut self, o: &mut Vec<Command>, k: u8, b: u8, c: Rect, t: &Theme) {
        self.table_style_in(o, style_at(k as usize), options(b), (5, 7, 14.), c, t);
    }
    /// The same in the ribbon, smaller.
    pub(in crate::ui) fn paint_sheet_style(&mut self, o: &mut Vec<Command>, style: &str, p: [bool; 6], c: Rect, t: &Theme) {
        let opts = Options { header: p[0], totals: p[1], first_column: p[2], last_column: p[3], banded_rows: p[4], banded_columns: p[5] };
        self.table_style_in(o, Some(style.to_string()), opts, (5, 5 + (!p[1]) as u32, 4.), c, t);
    }
    fn table_style_in(&mut self, o: &mut Vec<Command>, name: Option<String>, opts: Options, (cols, rows, pad): (u32, u32, f32), c: Rect, t: &Theme) {
        o.push(Command::Rect { x: c[0], y: c[1], w: c[2], h: c[3], color: 0xFFFFFF });
        o.extend(render::frame(c[0], c[1], c[2], c[3], 1., t.line));
        let Some(theme) = self.sheet_view().map(|v| v.workbook.styles.theme.clone()) else { return };
        let r = Range { f0: 0, c0: 0, f1: rows - 1 - (!opts.totals) as u32, c1: cols - 1 };
        let (x0, y0) = (c[0] + pad, c[1] + pad);
        let (w, h) = ((c[2] - 2. * pad) / cols as f32, (c[3] - 2. * pad) / (rows - (pad < 10. && !opts.totals) as u32) as f32);
        for f in r.f0..=r.f1 {
            for col in r.c0..=r.c1 {
                let (x, y) = (x0 + col as f32 * w, y0 + f as f32 * h);
                let look = name.as_deref().and_then(|n| table_styles::look_in(n, &theme, opts, r, f, col)).unwrap_or_default();
                if let Some(fill) = look.fill {
                    o.push(Command::Rect { x, y, w, h, color: fill });
                }
                let [left, right, up, down] = look.borders;
                for (s, a, z) in [(left, (x, y), (x, y + h)), (right, (x + w, y), (x + w, y + h)), (up, (x, y), (x + w, y)), (down, (x, y + h), (x + w, y + h))] {
                    if let Some((_, color)) = s {
                        o.push(Command::Line { x0: a.0, y0: a.1, x1: z.0, y1: z.1, thickness: 1., color, dash: render::Dash::Solid });
                    }
                }
                // The text, as a short bar.
                let thick = if pad < 10. { 1.2 } else if look.bold { 3. } else { 2. };
                o.push(Command::Rect { x: x + w * 0.2, y: y + h / 2. - thick / 2., w: w * 0.6, h: thick, color: look.color.unwrap_or(0x404040) });
            }
        }
    }
    /// Filter buttons over the header of a table: the panel of the column, with its values.
    #[allow(clippy::type_complexity)]
    pub(super) fn table_filter_panel(&mut self, tag: u32) -> Option<(usize, Vec<::spreadsheet::filter::Choice>, bool, [Vec<Option<u32>>; 2])> {
        let (k, col) = tagged(tag)?;
        let v = self.sheet_view()?;
        let h = v.sheet()?;
        let (options, missing) = v.workbook.table_filter_options(&h, k, col);
        let colors = v.workbook.table_filter_colors(&h, k, col);
        Some((k, options, missing, colors))
    }
}

#[cfg(test)]
#[path = "calc_tables_tests.rs"]
mod tests;
