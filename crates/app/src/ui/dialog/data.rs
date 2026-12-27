//! Data and sheet tools: fill series, multi-column sort, remove duplicates, text to
//! columns, and the sheet tab menu (hide, move or copy, tab colour, protection).
use super::super::apart::size;
use super::*;
use ::spreadsheet::cells::Side;
use ::spreadsheet::fill::{self, Begun};
use ::spreadsheet::data::{ColumnKind, Columns, Split, Series, Start, Unit};
use ::spreadsheet::{letters, Sheet, Range, Workbook, Kind as CellKind, MAX_COLS, MAX_ROWS};

const KINDS: [&str; 4] = ["Lineal", "Geométrica", "Fecha", "Autorrelleno"];
const WAYS: [(&str, Side); 4] = [("Hacia abajo", Side::Down), ("Hacia la derecha", Side::Right), ("Hacia arriba", Side::Up), ("Hacia la izquierda", Side::Left)];
const UNITS: [(&str, Unit); 4] = [("Día", Unit::Day), ("Día laborable", Unit::Workday), ("Mes", Unit::Month), ("Año", Unit::Year)];
/// At most this many sort keys and duplicate columns in the dialogs.
pub(super) const KEYS: usize = 8;
const MAX_COLUMNS: usize = 16;

pub(super) mod sort_dialog;

/// The contiguous block of data around a cell, bounded by the used area.
pub(in super::super) fn region(h: &Sheet, f: u32, c: u32) -> Range {
    let filled = |f: u32, c: u32| h.cell(f, c).is_some_and(|x| x.kind != CellKind::Blank || x.formula);
    let (fm, cm) = (h.used.0.max(1) - 1, h.used.1.max(1) - 1);
    let mut r = Range::single(f.min(fm), c.min(cm));
    // Grows while the next row or column has something; capped to the used area.
    loop {
        let before = r;
        if r.f1 < fm && (r.c0..=r.c1).any(|c| filled(r.f1 + 1, c)) {
            r.f1 += 1;
        }
        if r.f0 > 0 && (r.c0..=r.c1).any(|c| filled(r.f0 - 1, c)) {
            r.f0 -= 1;
        }
        if r.c1 < cm && (r.f0..=r.f1.min(r.f0 + 2000)).any(|f| filled(f, r.c1 + 1)) {
            r.c1 += 1;
        }
        if r.c0 > 0 && (r.f0..=r.f1.min(r.f0 + 2000)).any(|f| filled(f, r.c0 - 1)) {
            r.c0 -= 1;
        }
        if r == before {
            return r;
        }
    }
}
/// The range a data tool works on: the selection, or the block around the cell.
pub(super) fn data_range(h: &Sheet, r: Range, a: (u32, u32)) -> Range {
    if r.f0 == r.f1 && r.c0 == r.c1 {
        return region(h, a.0, a.1);
    }
    let (fm, cm) = (h.used.0.max(1) - 1, h.used.1.max(1) - 1);
    Range { f1: r.f1.min(fm).max(r.f0), c1: r.c1.min(cm).max(r.c0), ..r }
}
/// A first row of texts over a row that is not all text looks like a header. A title may be
/// missing, but not over most of the columns: that is the title of the whole list.
fn has_header(h: &Sheet, r: Range) -> bool {
    let kind = |f: u32, c: u32| h.cell(f, c).map_or(CellKind::Blank, |x| x.kind);
    let text = |f: u32, c: u32| matches!(kind(f, c), CellKind::SharedStr | CellKind::Inline);
    let titles = (r.c0..=r.c1).filter(|c| text(r.f0, *c)).count() as u32;
    let only = (r.c0..=r.c1).all(|c| text(r.f0, c) || kind(r.f0, c) == CellKind::Blank);
    r.f1 > r.f0 && only && titles * 2 > r.c1 - r.c0 + 1 && (r.c0..=r.c1).any(|c| text(r.f0, c) && !text(r.f0 + 1, c))
}
/// The data a command works on, and whether its first row has titles.
pub(in super::super) fn block_of(h: &Sheet, r: Range, a: (u32, u32)) -> (Range, bool) {
    let r = data_range(h, r, a);
    (r, has_header(h, r))
}
fn column_names(l: &::spreadsheet::Workbook, h: &Sheet, r: Range, header: bool) -> Vec<String> {
    (r.c0..=r.c1)
        .take(MAX_COLUMNS)
        .map(|c| {
            let t = if header { l.visible(h, r.f0, c) } else { String::new() };
            if t.trim().is_empty() { trf!("Columna {}", letters(c)) } else { t.chars().take(30).collect() }
        })
        .collect()
}

/// Sheet tab and data menu commands with no dialog.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum SheetOp {
    Hide(u16),
    Area(bool),
    /// Row (or column) page break at the cursor: put or take away.
    Break(bool, bool),
}

impl App {
    /// Extra entries for the sheet tab menu.
    pub(in super::super) fn sheet_options(&mut self, i: usize, v: &mut Vec<bar::Choice>) {
        let Some(vh) = self.sheet_view() else { return };
        if vh.workbook.sheets.get(i).is_none() {
            return;
        }
        let hidden_items = vh.workbook.sheets.iter().any(|h| h.hidden);
        let i16 = i.min(u16::MAX as usize) as u16;
        let opener = |a: Open| Action::Dialog(Act::Open(a));
        let cmd = |a: SheetOp| Action::Dialog(Act::DoSheet(a));
        v.extend(super::super::sheet_group::options(vh.workbook.sheets.iter().filter(|h| !h.hidden).count(), vh.grouped()));
        v.push(op("Insertar hojas de un archivo…", "", super::super::calc_more::order(super::super::calc_more::More::FromFile)));
        v.extend([op("Mover o copiar…", "", opener(Open::MoveSheet(i16))), op("Color de pestaña…", "", opener(Open::SheetColor(i16))), op("Ocultar hoja", "", cmd(SheetOp::Hide(i16)))]);
        if hidden_items {
            v.push(op("Mostrar hojas ocultas…", "", opener(Open::ShowSheets)));
        }
        let rtl = self.sheet_view().is_some_and(|v| v.rtl());
        v.push(super::super::calc_cells::rtl_entry(rtl));
        v.extend(self.protect_option(Some(i)));
    }
    /// Entries of the «Datos» menu that belong to this module.
    pub(in super::super) fn data_options(&mut self, v: &mut Vec<bar::Choice>) {
        let opener = |a: Open| Action::Dialog(Act::Open(a));
        let cmd = |a: SheetOp| Action::Dialog(Act::DoSheet(a));
        let area = self.sheet_view().is_some_and(|v| !v.workbook.print_area(v.idx).0.is_empty());
        let filtered = self.filtered_here();
        v.extend([
            rule(),
            op("Ordenar…", "", opener(Open::Sort)),
            op("Rellenar serie…", "", opener(Open::Series)),
            op("Formulario…", "", opener(Open::DataForm)),
            op("Quitar duplicados…", "", opener(Open::Duplicates)),
            op("Texto en columnas…", "", opener(Open::Columns)),
            op(if filtered { "Quitar el filtro" } else { "Filtrar" }, "Ctrl+Mayús+L", Action::Filter),
            op("Filtro estándar…", "", opener(Open::Standard(u32::MAX))),
            op("Gestionar nombres…", "Ctrl+F3", opener(Open::Names)),
            op("Insertar imagen…", "", Action::Image),
            op("Insertar código QR…", "", Action::Shared(crate::ui::shared::Cmd::Qr)),
            rule(),
            op("Definir área de impresión", "", cmd(SheetOp::Area(true))),
        ]);
        if area {
            v.push(op("Quitar área de impresión", "", cmd(SheetOp::Area(false))));
        }
        v.push(op("Formato de página…", "", opener(Open::SheetPaper)));
        v.push(op("Imprimir títulos y cuadrícula…", "", opener(Open::SheetPrint)));
        let active = self.sheet_view().map(|v| v.idx);
        v.push(rule());
        v.extend(self.protect_option(active));
        v.extend(self.protect_option(None));
    }
    pub(in super::super) fn sheet_op(&mut self, a: SheetOp) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, r, _)) = self.active() else { return };
        match a {
            SheetOp::Hide(i) => {
                let i = i as usize;
                if self.edit(|e, v| e.hide_sheet(&mut v.workbook, i, true)).is_some() {
                    if let Some(v) = self.sheet_view().filter(|v| v.idx == i) {
                        let j = v.workbook.active;
                        v.go_to_sheet(j);
                    }
                }
            }
            SheetOp::Break(rows, set) => self.set_break(rows, set),
            SheetOp::Area(on) => {
                let r = on.then_some(r);
                if self.edit(|e, v| e.set_print_area(&mut v.workbook, sheet, r)).is_some() {
                    self.notify(if on { trf!("Área de impresión: {}", r.map(::spreadsheet::r1c1::cells).unwrap_or_default()) } else { "Sin área de impresión: se imprime toda la hoja".into() });
                }
            }
        }
    }
    /// Opens the dialogs of this module.
    pub(in super::super) fn open_data(&mut self, a: Open) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, r, cell)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let l = &v.workbook;
        let protected = if a == Open::Sort { h.forbids(::spreadsheet::protection::Permission::Sort) } else { h.protected && !matches!(a, Open::MoveSheet(_) | Open::ShowSheets) };
        if protected {
            return self.warn("La hoja está protegida");
        }
        let (what, fields, focus): (Box<dyn Content>, Vec<(u8, String)>, u8) = match a {
            Open::Series => {
                let in_rows = r.f0 == r.f1 && r.c1 > r.c0;
                let first = h.cell(r.f0, r.c0);
                let date = first.is_some_and(|x| x.kind == CellKind::Num && l.styles.format(x.style).is_date());
                // «ene-26» goes on with the next month, and a text with what the handle would put.
                let month = date && first.is_some_and(|x| l.styles.format(x.style).is_month());
                let text = first.is_some_and(|x| matches!(x.kind, CellKind::SharedStr | CellKind::Inline));
                let mut d = FillSeries { sheet, range: r, way: in_rows as usize, kind: if text { 3 } else if date { 2 } else { 0 }, unit: if month { 2 } else { 0 }, f1904: l.f1904, step: "1".into(), begun: None, chosen: false };
                if !text {
                    d.propose(l, &h, false);
                }
                let step = d.step.clone();
                let first = if d.kind == 3 { 11 } else { 1 };
                (Box::new(d), vec![(1, step), (2, String::new()), (3, String::new())], first)
            }
            Open::Sort => {
                let r = data_range(&h, r, cell);
                let header = has_header(&h, r);
                let col = (cell.1.clamp(r.c0, r.c1) - r.c0) as usize;
                let rows = [sort_dialog::row_names(l, &h, r, false), sort_dialog::row_names(l, &h, r, true)];
                let mut d = sort_dialog::Sort::new(sheet, r, header, [column_names(l, &h, r, false), column_names(l, &h, r, true)], rows, col);
                d.look(l);
                (Box::new(d), vec![(sort_dialog::TO, String::new())], sort_dialog::SORT_KEY)
            }
            Open::DataForm => {
                let r = data_range(&h, r, cell);
                if (r.c0..=r.c1).all(|c| h.cell(r.f0, c).is_none_or(|x| x.kind == CellKind::Blank)) {
                    return self.warn("Ponte en una lista con títulos en la primera fila");
                }
                let d = super::data_form::DataForm::new(l, &h, sheet, r, cell.0);
                let (fields, first) = (d.fields(), d.first());
                (Box::new(d), fields, first)
            }
            Open::Duplicates => {
                let r = data_range(&h, r, cell);
                let of = |r: Range, chosen: Range| {
                    let marked = (r.c0..=r.c1).take(MAX_COLUMNS).map(|c| (chosen.c0..=chosen.c1).contains(&c)).collect();
                    Extent { range: r, header: has_header(&h, r), names: [column_names(l, &h, r, false), column_names(l, &h, r, true)], marked }
                };
                // Only some columns of a list: taking cells away from them alone would break its rows apart.
                let t = region(&h, r.f0, r.c0);
                let more = (r.f0 <= t.f1 && r.f1 >= t.f0 && (r.c0 > t.c0 || r.c1 < t.c1) && t.c0 <= r.c0 && t.c1 >= r.c1).then(|| of(t, r)).filter(|x| x.marked.contains(&true));
                let d = Duplicates { sheet, wide: more.is_some(), extent: more, chosen: of(r, r) };
                (Box::new(d), vec![], 20)
            }
            Open::Columns => {
                if r.c0 != r.c1 {
                    return self.warn("Elige una sola columna para separar su texto");
                }
                let last = r.f1.min(h.used.0.max(1) - 1).min(r.f0.saturating_add(199));
                let first: Vec<String> = (r.f0..=last).map(|f| l.visible(&h, f, r.c0).to_string()).filter(|t| !t.trim().is_empty()).collect();
                let cuts = cuts::Cuts::new(CUTS, &first);
                let places = cuts.text();
                let seps = likely_separator(l, &h, r);
                // Texts lined up with spaces: several of them are one gap.
                let join = seps[3] && first.iter().any(|t| t.trim().contains("  "));
                let d = TextToColumns { sheet, range: r, fixed: false, cuts, seps, join, first, column: 0, kinds: vec![] };
                (Box::new(d), vec![(1, String::new()), (PLACES, places), (TO, ::spreadsheet::r1c1::cells(Range::single(r.f0, r.c0)))], 11)
            }
            Open::MoveSheet(i) => {
                let names = l.sheets.iter().map(|h| h.name.clone()).collect();
                (Box::new(MoveSheet { sheet: i as usize, names, target: (i as usize + 1).min(l.sheets.len()), copy: l.sheets.len() == 1 }), vec![], 10)
            }
            Open::SheetColor(i) => {
                let color = l.sheets.get(i as usize).and_then(|h| h.tab_color);
                (Box::new(SheetColor { sheet: i as usize, color, name: l.sheets.get(i as usize).map(|h| h.name.clone()).unwrap_or_default() }), vec![], 10)
            }
            Open::ShowSheets => {
                let hidden_items: Vec<(usize, String)> = l.sheets.iter().enumerate().filter(|x| x.1.hidden).map(|(i, h)| (i, h.name.clone())).collect();
                if hidden_items.is_empty() {
                    return self.warn("No hay hojas ocultas");
                }
                (Box::new(ShowSheets { hidden_items, selected: 0 }), vec![], 10)
            }
            _ => return,
        };
        self.open_dialog(what, fields, focus);
    }
}

// ---------- Fill series ----------

struct FillSeries {
    sheet: usize,
    range: Range,
    /// Down, right, up or left.
    way: usize,
    kind: usize,
    unit: usize,
    f1904: bool,
    /// The increment it proposes, as it is written.
    step: String,
    /// With all its digits, if the first cells begin it: they are not written again.
    begun: Option<f64>,
    /// Whether somebody chose the kind or the unit: then it may write over what there is, as in Excel.
    chosen: bool,
}
impl FillSeries {
    /// What the first cells begin: going on with it leaves them as they are. `kept`: the kind was chosen.
    fn propose(&mut self, l: &Workbook, h: &Sheet, kept: bool) {
        let begun = fill::begun(l, h, self.range, WAYS[self.way].1, kept && self.kind == 1);
        let (kind, unit, step) = match begun {
            Some(Begun::Step(d)) => (0, self.unit, d),
            Some(Begun::Times(q)) => (1, self.unit, q),
            Some(Begun::Days(d)) => (2, 0, d as f64),
            Some(Begun::Months(m)) if m % 12 == 0 => (2, 3, (m / 12) as f64),
            Some(Begun::Months(m)) => (2, 2, m as f64),
            Some(Begun::Other) => (3, self.unit, 1.),
            None => (self.kind, self.unit, 1.),
        };
        self.begun = None;
        if kept && kind != self.kind {
            self.step = "1".into();
            return;
        }
        self.begun = begun.filter(|x| *x != Begun::Other).map(|_| step);
        (self.kind, self.unit, self.step) = (kind, unit, ooxml::format::general(step, 12));
    }
}
impl Content for FillSeries {
    fn title(&self) -> String {
        "Rellenar serie".into()
    }
    fn width(&self) -> f32 {
        420.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let rot = |s: &str| Control::Column(130., vec![vec![Control::Label(s.into())]]);
        let dropdown = |id, v: Vec<String>, e| Control::Dropdown { id, width: 180., options: v, selected: e };
        let mut f = vec![
            vec![rot("Dirección    "), dropdown(10, WAYS.iter().map(|x| x.0.to_string()).collect(), self.way)],
            vec![rot("Tipo             "), dropdown(11, KINDS.iter().map(|s| s.to_string()).collect(), self.kind)],
        ];
        if self.kind == 2 {
            f.push(vec![rot("Unidad         "), dropdown(12, UNITS.iter().map(|x| x.0.to_string()).collect(), self.unit)]);
        }
        if self.kind == 3 {
            f.push(vec![Control::Muted("Sigue lo que empiezan las primeras celdas: números, fechas, días, meses…".into())]);
            return f;
        }
        f.push(vec![rot("Valor inicial "), Control::TextField { id: 3, width: 180. }]);
        f.push(vec![rot("Incremento  "), Control::TextField { id: 1, width: 180. }]);
        f.push(vec![rot("Límite          "), Control::TextField { id: 2, width: 180. }]);
        f.push(vec![Control::Muted("Sin valor inicial, empieza en la primera celda de lo elegido.".into())]);
        f.push(vec![Control::Muted("Sin límite, llena lo elegido.".into())]);
        f
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(10, i) => self.way = i as usize % WAYS.len(),
            Act::Choose(11, i) => (self.kind, self.chosen) = (i as usize % KINDS.len(), true),
            Act::Choose(12, i) => {
                self.unit = i as usize % UNITS.len();
                (self.begun, self.chosen) = (None, true);
                return;
            }
            _ => return,
        }
        // One that somebody wrote stays.
        if self.kind == 3 || d.text(1) != self.step {
            return;
        }
        if let Some((l, h)) = app.sheet_view().and_then(|v| Some((&v.workbook, v.workbook.sheets.get(self.sheet)?))) {
            self.propose(l, h, true);
            d.fields.insert(1, TextField::new(&self.step));
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let (sheet, side) = (self.sheet, WAYS[self.way].1);
        if self.kind == 3 {
            let (r, keep) = (self.range, !self.chosen);
            let vertical = matches!(side, Side::Down | Side::Up);
            if vertical && r.f0 == r.f1 || !vertical && r.c0 == r.c1 {
                return Err("Elige hasta dónde llenar o pon un límite".into());
            }
            return app.dialog_apart(size(&r), move |e, l| e.auto_fill(l, sheet, r, side, keep), |app, done| {
                if let Some(v) = app.sheet_view() {
                    v.choose(done);
                }
            }).map(drop);
        }
        let value = |t: &str| ::spreadsheet::input::number(t, ::spreadsheet::eval::today(self.f1904), self.f1904).map(|x| x.0);
        // The one proposed may have more digits than those that are seen.
        let begun = self.begun.filter(|_| d.text(1) == self.step);
        let start = match d.text(3).trim() {
            "" if begun.is_some() || !self.chosen && d.text(1) == self.step => Start::Begun,
            "" => Start::First,
            t => Start::Is(value(t).ok_or("El valor inicial tiene que ser un número o una fecha")?),
        };
        let step = begun.or_else(|| quantity(d.text(1), None)).ok_or("El incremento tiene que ser un número")?;
        let lim = d.text(2).trim();
        let limit = match lim {
            "" => None,
            t => Some(value(t).ok_or("El límite tiene que ser un número o una fecha")?),
        };
        let kind = match self.kind {
            0 => Series::Linear,
            1 => Series::Geometric,
            _ => Series::Date(UNITS[self.unit].1),
        };
        // Without a limit, a single cell fills nothing: take the rest of the column or row.
        let mut r = self.range;
        if r.f0 == r.f1 && r.c0 == r.c1 {
            if limit.is_none() {
                return Err("Elige hasta dónde llenar o pon un límite".into());
            }
            match side {
                Side::Down => r.f1 = MAX_ROWS - 1,
                Side::Right => r.c1 = MAX_COLS - 1,
                Side::Up => r.f0 = 0,
                Side::Left => r.c0 = 0,
            }
        }
        app.dialog_apart(size(&r), move |e, l| e.series(l, sheet, r, side, kind, step, limit, start), |app, done| {
            app.grow_columns(&[done]);
            if let Some(v) = app.sheet_view() {
                v.choose(done);
            }
        }).map(drop)
    }
}

// ---------- Remove duplicates ----------

struct Duplicates {
    sheet: usize,
    chosen: Extent,
    /// The whole list, if only some of its columns were chosen, and whether it is for it.
    extent: Option<Extent>,
    wide: bool,
}
struct Extent {
    range: Range,
    header: bool,
    names: [Vec<String>; 2],
    marked: Vec<bool>,
}
impl Duplicates {
    fn now(&self) -> &Extent {
        self.extent.as_ref().filter(|_| self.wide).unwrap_or(&self.chosen)
    }
    fn now_mut(&mut self) -> &mut Extent {
        self.extent.as_mut().filter(|_| self.wide).unwrap_or(&mut self.chosen)
    }
}
impl Content for Duplicates {
    fn title(&self) -> String {
        trf!("Quitar duplicados de {}", ::spreadsheet::r1c1::cells(self.now().range))
    }
    fn width(&self) -> f32 {
        520.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let x = self.now();
        let mut f = vec![];
        if self.extent.is_some() {
            f.push(vec![Control::Checkbox { id: 8, text: "Ampliar la selección a toda la lista".into(), on: self.wide }]);
        }
        f.extend([
            vec![Control::Checkbox { id: 9, text: "La primera fila es el encabezado".into(), on: x.header }],
            vec![Control::Muted("Una fila se repite si coincide en estas columnas:".into())],
        ]);
        let n = &x.names[x.header as usize];
        let mut boxes = x.marked.iter().enumerate().map(|(k, on)| vec![Control::Checkbox { id: 20 + k as u8, text: n.get(k).map(|s| crate::lang::own(s)).unwrap_or_default(), on: *on }]);
        // In two columns, down the first one and then the other.
        let left = boxes.by_ref().take(x.marked.len().div_ceil(2)).collect();
        f.push(vec![Control::Column(240., left), Control::Column(240., boxes.collect())]);
        f
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Toggle(8) => self.wide = !self.wide && self.extent.is_some(),
            Act::Toggle(9) => {
                let x = self.now_mut();
                x.header = !x.header;
            }
            Act::Toggle(k @ 20..=60) => {
                if let Some(x) = self.now_mut().marked.get_mut((k - 20) as usize) {
                    *x = !*x;
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let x = self.now();
        let r = x.range;
        let cols: Vec<u32> = x.marked.iter().enumerate().filter(|x| *x.1).map(|(k, _)| r.c0 + k as u32).collect();
        let (sheet, enc) = (self.sheet, x.header);
        let cells = app.cells_in(&[r]);
        app.dialog_apart(cells, move |e, l| e.remove_duplicates(l, sheet, r, &cols, enc), |app, n| {
            app.notify(match n {
                0 => "No había filas repetidas".to_string(),
                1 => "Quitada 1 fila repetida".to_string(),
                n => trf!("Quitadas {} filas repetidas", n),
            });
        }).map(drop)
    }
}

// ---------- Text to columns ----------

/// The first of tab, semicolon, comma and space that is in nearly all the texts of the column.
fn likely_separator(l: &Workbook, h: &Sheet, r: Range) -> [bool; 4] {
    let last = r.f1.min(h.used.0.max(1) - 1).min(r.f0.saturating_add(199));
    let (mut seen, mut has) = (0, [0; 4]);
    for t in (r.f0..=last).map(|f| l.visible(h, f, r.c0)).filter(|t| !t.trim().is_empty()) {
        seen += 1;
        for (n, c) in has.iter_mut().zip(['\t', ';', ',', ' ']) {
            *n += t.trim().contains(c) as usize;
        }
    }
    let best = has.iter().position(|n| seen > 0 && n * 5 >= seen * 4).unwrap_or(1);
    std::array::from_fn(|i| i == best)
}
struct TextToColumns {
    sheet: usize,
    range: Range,
    /// By their place, instead of by separators.
    fixed: bool,
    cuts: cuts::Cuts,
    /// Tab, semicolon, comma, space.
    seps: [bool; 4],
    join: bool,
    /// The first texts, to show how they will be and count their columns.
    first: Vec<String>,
    /// The column whose kind is seen, and the kinds that have been chosen, by their place in `COLUMN_KINDS`.
    column: usize,
    kinds: Vec<usize>,
}
/// What a column can be.
const COLUMN_KINDS: [(&str, ColumnKind); 6] = [
    ("General", ColumnKind::General), ("Texto", ColumnKind::Text), ("Fecha (día, mes, año)", ColumnKind::Date("DMY")), ("Fecha (mes, día, año)", ColumnKind::Date("MDY")), ("Fecha (año, mes, día)", ColumnKind::Date("YMD")), ("No importar", ColumnKind::Skip),
];
impl Content for TextToColumns {
    fn title(&self) -> String {
        "Texto en columnas".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let bbox = |id: u8, t: &str, on: bool| Control::Checkbox { id, text: t.into(), on };
        let tabs = vec![Control::Tabs { id: WAY, options: vec!["Con separadores", "De ancho fijo"], selected: self.fixed as usize }];
        let n = self.columns(d);
        let column = self.column.min(n - 1);
        let kinds = [
            vec![
                Control::Label("Columna".into()),
                Control::Dropdown { id: COLUMN, width: 70., options: (1..=n).map(|k| k.to_string()).collect(), selected: column },
                Control::Dropdown { id: KIND, width: 220., options: COLUMN_KINDS.iter().map(|k| k.0.to_string()).collect(), selected: self.kinds.get(column).copied().unwrap_or(0) },
            ],
            vec![Control::Label("Poner el resultado en".into()), Control::TextField { id: TO, width: 110. }],
        ];
        if self.fixed {
            let mut v = vec![
                tabs,
                vec![Control::Cuts(Box::new(self.cuts.clone()))],
                vec![Control::Muted("Pulsa entre dos letras para cortar, arrastra un corte para moverlo y haz doble clic en él para quitarlo.".into())],
                vec![Control::Muted("Con el teclado: flechas, espacio para poner o quitar y Mayús con las flechas para mover.".into())],
                vec![Control::Label("Cortar tras las letras:".into()), Control::TextField { id: PLACES, width: 320. }],
            ];
            v.extend(kinds);
            return v;
        }
        let [kind, to] = kinds;
        vec![
            tabs,
            vec![Control::Muted("Separar por:".into())],
            vec![bbox(10, "Tabulación", self.seps[0]), bbox(11, "Punto y coma", self.seps[1]), bbox(12, "Coma", self.seps[2]), bbox(13, "Espacio", self.seps[3])],
            vec![Control::Label("Otro ".into()), Control::TextField { id: 1, width: 60. }],
            vec![bbox(14, "Juntar los separadores seguidos", self.join)],
            kind,
            to,
            vec![Control::Muted("Vista previa".into())],
            vec![Control::Text(self.shown(&self.separators(d)))],
        ]
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            // The answer to what `accept` asks.
            Act::Button(OVERWRITE) => match self.split(app, d, true) {
                Ok(done) => d.close = done,
                Err(e) => d.note = Some(e),
            },
            Act::Choose(WAY, i) => self.fixed = i == 1,
            Act::Cuts(_, x) => {
                self.cuts.touch(x);
                d.set(PLACES, &self.cuts.text());
            }
            Act::Toggle(k @ 10..=13) => self.seps[(k - 10) as usize] = !self.seps[(k - 10) as usize],
            Act::Toggle(14) => self.join = !self.join,
            Act::Choose(COLUMN, k) => self.column = k as usize,
            Act::Choose(KIND, k) => {
                let column = self.column.min(self.columns(d) - 1);
                if self.kinds.len() <= column {
                    self.kinds.resize(column + 1, 0);
                }
                self.kinds[column] = k as usize % COLUMN_KINDS.len();
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        self.split(app, d, false).map(drop)
    }
    fn on_typed(&mut self, _: &mut App, d: &mut Dialog, id: u8) {
        if id == PLACES {
            self.cuts.read(d.text(PLACES));
        }
    }
}
const OVERWRITE: u8 = 20;
const WAY: u8 = 0;
const PLACES: u8 = 2;
const CUTS: u8 = 30;
const COLUMN: u8 = 40;
const KIND: u8 = 41;
const TO: u8 = 42;
impl TextToColumns {
    /// How many there are in the first texts, at least one.
    fn columns(&self, d: &Dialog) -> usize {
        const MOST: usize = 200;
        let by = self.way(d);
        self.first.iter().map(|t| by.pieces(t).len()).max().unwrap_or(1).clamp(1, MOST)
    }
    /// Without separators, or cuts, all of it is one column.
    fn way(&self, d: &Dialog) -> Split {
        let seps = self.separators(d);
        match self.fixed {
            true => Split::At(self.cuts.places()),
            false if seps.is_empty() => Split::At(vec![]),
            false => Split::By(seps, self.join),
        }
    }
    /// All that has been chosen.
    fn chosen(&self, d: &Dialog) -> Result<Columns, String> {
        let t = ::spreadsheet::r1c1::reference(d.text(TO), (self.range.f0, self.range.c0)).replace('$', "").trim().to_uppercase();
        let to = if t.is_empty() { None } else { Some(Range::read(&t).ok_or("Escribe la celda donde empieza el resultado, como C1")?) };
        let to = to.map(|r| (r.f0, r.c0)).filter(|p| *p != (self.range.f0, self.range.c0));
        let mut kinds: Vec<ColumnKind> = self.kinds.iter().map(|k| COLUMN_KINDS[*k].1).collect();
        kinds.truncate(self.columns(d));
        Ok(Columns { by: self.way(d), kinds, to })
    }
    fn separators(&self, d: &Dialog) -> Vec<char> {
        let mut v: Vec<char> = ['\t', ';', ',', ' '].iter().zip(self.seps).filter(|x| x.1).map(|x| *x.0).collect();
        v.extend(d.text(1).chars().filter(|c| !c.is_control()).take(4));
        v
    }
    /// The first texts with a bar between their columns, each in a line.
    fn shown(&self, seps: &[char]) -> String {
        let line = |t: &String| {
            let v = if seps.is_empty() { vec![t.trim().into()] } else { ::spreadsheet::data::in_fields(t, seps, self.join) };
            let left_out = |k: usize| self.kinds.get(k).is_some_and(|k| COLUMN_KINDS[*k].1 == ColumnKind::Skip);
            let s = v.iter().enumerate().filter(|x| !left_out(x.0)).map(|x| x.1.trim()).collect::<Vec<_>>().join("  |  ").replace(['\n', '\t'], " ");
            if s.chars().count() > 50 { s.chars().take(49).chain(['…']).collect() } else { s }
        };
        self.first.iter().take(3).map(line).collect::<Vec<_>>().join("\n")
    }
    /// Splits it; if something would be written over, it asks before (`sure`: it already did). `true` if it
    /// is done, and not being done.
    fn split(&mut self, app: &mut App, d: &mut Dialog, sure: bool) -> Result<bool, String> {
        let by = self.chosen(d)?;
        // A column that is not split can still be made dates, or taken somewhere else.
        if by.by == Split::At(vec![]) && by.to.is_none() && by.kinds.iter().all(|k| *k == ColumnKind::General) {
            return Err(if self.fixed { "Pon algún corte entre las letras" } else { "Elige un separador" }.into());
        }
        let (sheet, r) = (self.sheet, self.range);
        if !sure && app.sheet_view().is_some_and(|v| ::spreadsheet::edit::Editor::columns_taken(&v.workbook, sheet, r, &by)) {
            app.prompt = Some(super::super::file::Prompt {
                de: Some(d.tab),
                text: (if by.to.is_some() { "¿Sobrescribir lo que hay ahí?" } else { "¿Sobrescribir lo que hay a la derecha?" }).into(),
                detail: "Al separar el texto se pierde lo que ya está escrito en esas columnas.".into(),
                buttons: vec![("Sobrescribir", Action::Dialog(Act::Button(OVERWRITE))), ("Cancelar", Action::Cancelled)],
            });
            return Err(String::new());
        }
        // Each text is read as if it were typed: it takes as long as several cells.
        let cells = app.cells_in(&[r]).saturating_mul(10);
        app.dialog_apart(cells, move |e, l| e.text_to_columns(l, sheet, r, &by), |app, done| {
            if let Some(v) = app.sheet_view() {
                v.choose(done);
            }
        })
    }
}

// ---------- Sheets ----------

struct MoveSheet {
    sheet: usize,
    names: Vec<String>,
    /// Position before which it goes; the last one is «al final».
    target: usize,
    copy: bool,
}
impl Content for MoveSheet {
    fn title(&self) -> String {
        trf!("Mover o copiar «{}»", self.names.get(self.sheet).cloned().unwrap_or_default())
    }
    fn width(&self) -> f32 {
        380.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v: Vec<String> = self.names.iter().map(|n| crate::lang::own(n)).collect();
        v.push("(al final)".into());
        vec![
            vec![Control::Muted("Delante de:".into())],
            vec![Control::List { id: 10, width: 340., rows: 7, options: v, selected: self.target }],
            vec![Control::Checkbox { id: 11, text: "Hacer una copia".into(), on: self.copy }],
        ]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(10, i) => self.target = (i as usize).min(self.names.len()),
            Act::Toggle(11) => self.copy = !self.copy,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        place_sheet(app, self.sheet, self.target, self.copy)
    }
}
/// Takes a sheet, or a copy of it, before the one that is `target` now; at the end, their number.
pub(in super::super) fn place_sheet(app: &mut App, i: usize, target: usize, copy: bool) -> Result<(), String> {
    let n = app.sheet_view().map_or(0, |v| v.workbook.sheets.len());
    let go_to = if copy {
        // The copy is born right after the original; then it goes where asked, as one step.
        let done = app.edit(|e, v| {
            let before = e.version();
            let (k, lost) = e.copy_sheet(&mut v.workbook, i)?;
            let p = if target >= n { n + 1 } else if target <= i { target } else { target + 1 };
            let a = if p > k { p - 1 } else { p };
            if a != k {
                e.move_sheet(&mut v.workbook, k, a)?;
                e.join_since(before);
            }
            Ok((a, lost))
        });
        let (a, lost) = done.ok_or_else(|| conditional::note(app))?;
        if lost {
            app.notify("La copia no lleva las tablas, las segmentaciones ni los controles");
        }
        a
    } else {
        let a = if target > i { target - 1 } else { target }.min(n.saturating_sub(1));
        app.edit(|e, v| e.move_sheet(&mut v.workbook, i, a)).ok_or_else(|| conditional::note(app))?;
        a
    };
    if let Some(v) = app.sheet_view() {
        v.go_to_sheet(go_to);
    }
    Ok(())
}

struct SheetColor {
    sheet: usize,
    name: String,
    color: Option<u32>,
}
impl Content for SheetColor {
    fn title(&self) -> String {
        trf!("Color de la pestaña «{}»", self.name)
    }
    fn width(&self) -> f32 {
        340.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Label("Color ".into()), Control::Color { id: 10, color: self.color }]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Color(10, c) = a {
            self.color = c;
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let (i, c) = (self.sheet, self.color);
        app.edit(|e, v| e.tab_color(&mut v.workbook, i, c)).map(|_| ()).ok_or_else(|| conditional::note(app))
    }
}

struct ShowSheets {
    hidden_items: Vec<(usize, String)>,
    selected: usize,
}
impl Content for ShowSheets {
    fn title(&self) -> String {
        "Mostrar hoja oculta".into()
    }
    fn width(&self) -> f32 {
        340.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::List { id: 10, width: 300., rows: 6, options: self.hidden_items.iter().map(|x| crate::lang::own(&x.1)).collect(), selected: self.selected }]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(10, i) = a {
            self.selected = (i as usize).min(self.hidden_items.len() - 1);
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let i = self.hidden_items[self.selected].0;
        app.edit(|e, v| e.hide_sheet(&mut v.workbook, i, false)).ok_or_else(|| conditional::note(app))?;
        if let Some(v) = app.sheet_view() {
            v.go_to_sheet(i);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::sort_dialog::SORT_KEY;

    #[test]
    fn the_separator_that_the_texts_have() {
        let at = |v: &str| {
            let l = ::spreadsheet::csv::read(v.replace('|', "\n"), "x".into());
            // Read as one column, whatever is in it.
            let h = l.sheets[0].clone();
            let r = Range { f0: 0, c0: 0, f1: h.used.0 - 1, c1: 0 };
            likely_separator(&l, &h, r).iter().position(|x| *x)
        };
        assert_eq!(at("sep=#|Ruiz, Ana|Gil, Eva"), Some(2));
        assert_eq!(at("sep=#|1,5;a|2,5;b"), Some(1));
        assert_eq!(at("sep=#|Ana Ruiz|Eva Gil"), Some(3));
        assert_eq!(at("sep=#|Ana|Eva"), Some(1));
    }
    #[test]
    fn region_and_header() {
        let mut q = ::spreadsheet::blank::template("H");
        let mut l = ::spreadsheet::Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = ::spreadsheet::edit::Editor::from_package(q).unwrap();
        let v = [(1, 1, "Nombre"), (1, 2, "Edad"), (2, 1, "Ana"), (2, 2, "3"), (3, 1, "Eva"), (3, 2, "4"), (6, 6, "lejos")];
        e.write(&mut l, 0, v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect()).unwrap();
        let h = l.sheets[0].clone();
        let r = region(&h, 2, 2);
        assert_eq!(r, Range::read("B2:C4").unwrap());
        assert!(has_header(&h, r));
        assert_eq!(column_names(&l, &h, r, true), ["Nombre", "Edad"]);
        // A title that is missing, and one line over the whole list, which is not its header.
        e.write(&mut l, 0, [(10, 1, "Nombre"), (10, 3, "Edad"), (11, 1, "Ana"), (11, 2, "7"), (11, 3, "3"), (15, 1, "Socios"), (16, 1, "Ana"), (16, 2, "3")].iter().map(|x| (x.0, x.1, x.2.to_string())).collect()).unwrap();
        let g = l.sheets[0].clone();
        let r = Range::read("B11:D12").unwrap();
        assert!(has_header(&g, r));
        assert_eq!(column_names(&l, &g, r, true)[2], "Edad");
        assert!(!has_header(&g, Range::read("B16:C17").unwrap()));
        assert_eq!(data_range(&h, Range { f0: 0, c0: 1, f1: MAX_ROWS - 1, c1: 1 }, (0, 1)), Range::read("B1:B7").unwrap());
    }

    #[test]
    fn the_columns_of_the_duplicates_are_all_there() {
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(Action::New);
        b.app.paste("Nombre\tCiudad y provincia\t\tEdad\tNota\nAna\tLugo\tx\t3\t1\nAna\tLugo\tx\t3\t2\n");
        b.paint();
        b.app.dialog_action(Act::Open(Open::Duplicates));
        b.paint();
        // Each half begins at the same place.
        let at = |k: u8, b: &crate::ui::tests::Bench| b.app.areas.iter().find(|z| z.1 == Action::Dialog(Act::Toggle(20 + k))).map(|z| (z.0[0], z.0[1])).unwrap();
        let v: Vec<_> = (0..5).map(|k| at(k, &b)).collect();
        assert!(v[0].0 == v[1].0 && v[1].0 == v[2].0 && v[3].0 == v[4].0 && v[3].0 > v[0].0 && v[3].1 == v[0].1, "{v:?}");
        // Without the last one, the two rows are the same.
        b.app.dialog_action(Act::Toggle(24));
        b.app.dialog_action(Act::Accept);
        let v = b.app.sheet_view().unwrap();
        assert_eq!([1, 2].map(|f| v.workbook.visible(&v.workbook.sheets[0], f, 0)), ["Ana", ""]);
    }

    #[test]
    fn sorted_by_more_than_three_columns() {
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(Action::New);
        b.app.paste("a\tb\tc\td\te\n1\t1\t1\t2\t1\n1\t1\t1\t1\t1\n1\t1\t1\t1\t2\n0\t9\t9\t9\t9\n");
        b.paint();
        let act = |b: &mut crate::ui::tests::Bench, a: Act| {
            b.app.dialog_action(a);
            b.paint();
        };
        let all = |b: &mut crate::ui::tests::Bench| {
            let v = b.app.sheet_view().unwrap();
            (1..5).map(|f| (0..5).map(|c| v.workbook.visible(&v.workbook.sheets[0], f, c)).collect::<String>()).collect::<Vec<_>>()
        };
        let before = all(&mut b);
        act(&mut b, Act::Open(Open::Sort));
        for k in 0..5u8 {
            // The first list has no "none".
            act(&mut b, Act::Choose(SORT_KEY + 2 * k, k as u16 + (k > 0) as u16));
        }
        act(&mut b, Act::Choose(SORT_KEY + 1 + 2 * 4, 1));
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none());
        assert_eq!(all(&mut b), ["09999", "11112", "11111", "11121"]);
        b.app.make(Action::Undo);
        assert_eq!(all(&mut b), before);
    }

    #[test]
    fn sorted_by_a_colour_and_to_another_place() {
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(Action::New);
        b.app.paste("n\n4\n3\n2\n1\n");
        let paint = |b: &mut crate::ui::tests::Bench, f: u32| b.app.edit(|e, v| e.style(&mut v.workbook, 0, Range::single(f, 0), &|_, _| vec![::spreadsheet::Restyle::Fill(Some(0xFFFF00))])).unwrap();
        paint(&mut b, 1);
        paint(&mut b, 3);
        b.paint();
        let act = |b: &mut crate::ui::tests::Bench, a: Act| {
            b.app.dialog_action(a);
            b.paint();
        };
        let col = |b: &mut crate::ui::tests::Bench, c: u32| {
            let v = b.app.sheet_view().unwrap();
            (0..5).map(|f| v.workbook.visible(&v.workbook.sheets[0], f, c)).collect::<String>()
        };
        act(&mut b, Act::Open(Open::Sort));
        // Yellow first, and then by value.
        act(&mut b, Act::Choose(SORT_KEY + 1, 2));
        act(&mut b, Act::Choose(SORT_KEY + 2, 1));
        act(&mut b, Act::Toggle(24));
        b.app.dialog.as_mut().unwrap().set(sort_dialog::TO, "D1");
        act(&mut b, Act::Accept);
        assert!(b.app.dialog.is_none());
        assert_eq!((col(&mut b, 0), col(&mut b, 3)), ("n4321".into(), "n2413".into()));
        b.app.make(Action::Undo);
        assert_eq!(col(&mut b, 3), "");
        // The other colour, no background, chosen among the squares; here.
        b.app.sheet_view().unwrap().choose(Range::single(0, 0));
        act(&mut b, Act::Open(Open::Sort));
        act(&mut b, Act::Choose(SORT_KEY + 1, 2));
        act(&mut b, Act::Choose(120, 1));
        act(&mut b, Act::Accept);
        assert_eq!(col(&mut b, 0), "n3142");
    }

    /// A conditional format may give colours: they are looked for when they are asked for.
    #[test]
    fn colours_are_looked_for_when_asked() {
        let mut b = crate::ui::tests::Bench::new();
        b.app.make(Action::New);
        b.app.paste("1\n2\n3\n");
        use ::spreadsheet::rules::{Definition, NewRule, RuleSource};
        let more = Definition { kind: "cellIs".into(), operator: "greaterThan".into(), formulas: vec!["100".into()], ..Default::default() };
        let rule = NewRule { ranges: vec![Range::read("A1:A3").unwrap()], source: RuleSource::New(more, None) };
        b.app.edit(|e, v| e.conditional(&mut v.workbook, 0, vec![rule.clone()])).unwrap();
        b.paint();
        let act = |b: &mut crate::ui::tests::Bench, a: Act| {
            b.app.dialog_action(a);
            b.paint();
        };
        let ways = |b: &crate::ui::tests::Bench| b.app.dialog.as_ref().unwrap().access_controls().0.iter().find(|c| c.id == SORT_KEY + 1).map(|c| (c.value, c.options));
        act(&mut b, Act::Open(Open::Sort));
        assert_eq!(ways(&b), Some((0, 6)), "both kinds are offered");
        act(&mut b, Act::Choose(SORT_KEY + 1, 2));
        // There were none: it says so, and goes back to the values.
        assert_eq!(ways(&b), Some((0, 2)));
        assert!(b.app.dialog.as_ref().unwrap().note.is_some());
    }
    #[test]
    fn text_to_columns_shows_how_it_will_be() {
        let first = vec!["Ana;Ruiz,x".to_string(), "Eva;;Gil".into(), "word ".repeat(20)];
        let mut d = TextToColumns { sheet: 0, range: Range { f0: 0, c0: 0, f1: 2, c1: 0 }, fixed: false, cuts: Default::default(), seps: [false, true, false, false], join: false, first, column: 0, kinds: vec![] };
        let s = d.shown(&[';']);
        assert!(s.starts_with("Ana  |  Ruiz,x\nEva  |    |  Gil\nword") && s.ends_with('…'), "{s}");
        d.join = true;
        assert_eq!(d.shown(&[';', ',']).lines().take(2).collect::<Vec<_>>(), ["Ana  |  Ruiz  |  x", "Eva  |  Gil"]);
        assert!(d.shown(&[]).starts_with("Ana;Ruiz,x\n"));
        d.kinds = vec![0, 5];
        assert!(d.shown(&[';', ',']).starts_with("Ana  |  x\n"));
    }
}
