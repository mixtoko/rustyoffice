//! Tables on slides: choosing several cells by dragging over them, merging and splitting, and the
//! dialog of style, borders, fill and margins.
use super::super::dialog::docked::{named, narrow_rows};
use super::super::dialog::{number, whole, Act, Content, Control, Dialog};
use super::super::measures;
use super::objects::{cm, obj, trim, OpO};
use super::*;
use ooxml::table_styles::{self, ACCENTS, FAMILIES};
use presentation::edit::{Border, CellChange, CellRange, TableLook, DASHES};

const TABS: u8 = 1;
const FAMILY: u8 = 10;
const ACCENT: u8 = 11;
const FLAGS: u8 = 12;
const CLEAN: u8 = 18;
const FILL_ON: u8 = 20;
const FILL: u8 = 21;
const LINES: u8 = 22;
const WIDTH: u8 = 23;
const INK: u8 = 24;
const ANCHOR: u8 = 25;
const MARGIN: u8 = 26;
const ROWS: u8 = 30;
const COLS: u8 = 31;
/// One check box for each side: left, right, top, bottom, between rows and between columns.
const SIDES: u8 = 32;
const KIND: u8 = 38;
/// The entry of `LINES` with a check box for each side.
const LOOSE: usize = 5;
const WIDTHS: [f32; 8] = [0.25, 0.5, 0.75, 1., 1.5, 2.25, 3., 4.5];

/// Cells chosen by dragging, while writing in a table: from one to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) struct ChosenCells {
    pub shape: u32,
    pub from: (usize, usize),
    pub to: (usize, usize),
}

impl SlidesView {
    /// Cells chosen in the table being written in, grown to hold the merged ones whole.
    pub(in crate::ui) fn chosen_cells(&self) -> Option<(u32, CellRange)> {
        let t = self.text.as_ref()?;
        let c = self.extra.cells.filter(|c| c.shape == t.shape)?;
        let mut g = CellRange::new(c.from, c.to);
        let cells = &self.shape(t.shape)?.cells;
        loop {
            let was = g;
            for x in cells {
                let (r1, c1) = (x.row + x.rows.max(1) - 1, x.col + x.cols.max(1) - 1);
                if x.row <= g.last_row && r1 >= g.row && x.col <= g.last_col && c1 >= g.col {
                    g = CellRange { row: g.row.min(x.row), col: g.col.min(x.col), last_row: g.last_row.max(r1), last_col: g.last_col.max(c1) };
                }
            }
            if g == was {
                return Some((t.shape, g));
            }
        }
    }
    /// The menu was asked for over a cell of a table: its orders are for that one, and not for the
    /// one that was being written in, unless it is among several chosen. Whether there is a cell.
    pub(super) fn menu_on_cell(&mut self, id: u32, sx: f32, sy: f32) -> bool {
        let cell = self.cell_at(id, sx, sy).map(|c| (c.row, c.col, c.text.body));
        self.extra.menu_cell = cell.map(|c| (c.0, c.1));
        let Some((row, col, body)) = cell else { return false };
        let chosen = self.chosen_cells().is_some_and(|(t, g)| t == id && g.holds(row, col));
        if !chosen && self.text.as_ref().is_some_and(|t| t.shape == id && t.body != body) {
            let end = self.editor.as_mut().map(|e| e.text_end(self.current, body)).unwrap_or_default();
            self.extra.cells = None;
            self.write_cell(id, body, end);
        }
        true
    }
    /// The table and cells an order applies to: those chosen, or the one written in or clicked.
    pub(super) fn table_target(&self) -> Option<(u32, CellRange)> {
        if let Some(c) = self.chosen_cells() {
            return Some(c);
        }
        let id = self.text.as_ref().map(|t| t.shape).or(self.sel.first().copied())?;
        let at = self.current_cell().or(self.extra.menu_cell)?;
        let c = self.shape(id)?.cells.iter().find(|c| (c.row, c.col) == at)?;
        Some((id, CellRange { row: c.row, col: c.col, last_row: c.row + c.rows.max(1) - 1, last_col: c.col + c.cols.max(1) - 1 }))
    }
    /// The table that is chosen or written in.
    pub(super) fn a_table(&self) -> Option<u32> {
        self.text.as_ref().map(|t| t.shape).or(self.sel.first().copied()).filter(|id| self.shape(*id).is_some_and(|f| !f.cells.is_empty()))
    }
    /// Texts a format order changes in a table: the chosen cells, or all if it is chosen whole.
    pub(super) fn table_bodies(&self, id: u32) -> Option<Vec<u32>> {
        let cells = &self.shape(id)?.cells;
        if cells.is_empty() {
            return None;
        }
        match (self.chosen_cells().filter(|c| c.0 == id), &self.text) {
            (Some((_, g)), _) => Some(cells.iter().filter(|c| g.holds(c.row, c.col)).map(|c| c.text.body).collect()),
            (None, Some(t)) if t.shape == id => None,
            _ => Some(cells.iter().map(|c| c.text.body).collect()),
        }
    }
    /// While dragging in a table: over another cell, cells are chosen instead of text.
    pub(super) fn drag_cells(&mut self, sx: f32, sy: f32) -> bool {
        let Some(t) = self.text.clone() else { return false };
        let Some(from) = self.current_cell() else { return false };
        let Some(to) = self.cell_at(t.shape, sx, sy).map(|c| (c.row, c.col)) else { return false };
        if from == to && self.extra.cells.is_none() {
            return false;
        }
        self.extra.cells = Some(ChosenCells { shape: t.shape, from, to });
        if let Some(t) = &mut self.text {
            t.cur = t.anchor;
        }
        true
    }
    pub(super) fn cells_layer(&self, o: &mut Vec<Command>, t: &Theme) {
        let Some((id, g)) = self.chosen_cells() else { return };
        let Some(f) = self.shape(id) else { return };
        for c in f.cells.iter().filter(|c| g.holds(c.row, c.col)) {
            let [x, y, w, h] = c.bbox;
            let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|p| self.to_screen(Some(f), p));
            o.push(if f.rotation == 0. {
                let ((x, y), (to, below)) = (corners[0], corners[2]);
                Command::Overlay { x, y, w: to - x, h: below - y, color: t.accent, alpha: 0.3 }
            } else {
                Command::Figure(Box::new(render::Figure { contours: vec![(corners.to_vec(), true)], fill: Some(render::Paint::Solid(t.accent, 0.3)), stroke: None }))
            });
        }
    }
}

struct TableFormat {
    page: usize,
    id: u32,
    range: CellRange,
    /// The columns and rows its measures are for, and those they have.
    sizes: (CellRange, [Option<f32>; 2]),
    /// How many cells it applies to, if it is not the whole table.
    some: Option<usize>,
    /// The style is one of those offered.
    known: bool,
    /// Those that the presentation brings: identifier and name.
    others: Vec<(String, String)>,
    /// `FAMILIES` and then `others`.
    family: usize,
    accent: usize,
    flags: [bool; 6],
    before: TableLook,
    clean: bool,
    fill_on: bool,
    fill: Option<u32>,
    /// That of the cells, if they have the same.
    filled: Option<u32>,
    lines: usize,
    /// Those that change, with `LOOSE`.
    sides: [bool; 6],
    width: usize,
    /// Of `DASHES`, and after them, no line.
    kind: usize,
    ink: u32,
    /// Where the text goes, and where it went if it is the same in all of them; 0 says nothing.
    anchor: usize,
    anchor0: usize,
}
struct Split {
    id: u32,
    cell: (usize, usize),
}

impl App {
    /// Runs an order on the table and leaves the cells chosen as they were.
    fn on_table<T>(&mut self, f: impl FnOnce(&mut Editor, usize, u32, CellRange) -> Result<T, String>) -> Option<T> {
        let fonts = &mut self.fonts;
        let target = match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Slides(v)) => {
                v.ensure(fonts);
                v.table_target()
            }
            _ => None,
        };
        let Some((id, g)) = target else {
            self.notify("Pulsa antes en una celda de la tabla");
            return None;
        };
        self.with_slides(|v, _| {
            let r = f(v.editor.as_mut().ok_or("no se puede editar")?, v.current, id, g)?;
            if v.text.is_none() {
                v.extra.menu_cell = Some((g.row, g.col));
            }
            Ok(r)
        })
    }
    pub(super) fn merge_cells(&mut self) {
        if self.on_table(|e, i, id, g| e.merge_cells(i, id, g)).is_some() {
            if let Some(v) = self.slides() {
                v.extra.cells = None;
            }
        }
    }
    /// Takes away the text of the cells chosen.
    pub(super) fn empty_cells(&mut self) {
        self.with_slides(|v, f| {
            let Some((id, _)) = v.chosen_cells() else { return Ok(()) };
            let (i, bodies) = (v.current, v.table_bodies(id).unwrap_or_default());
            v.editor.as_mut().ok_or("no se puede editar")?.write_cells(i, id, &bodies.into_iter().map(|b| (b, "")).collect())?;
            if let Some(t) = &mut v.text {
                (t.cur, t.anchor) = Default::default();
            }
            v.relayout(id, f);
            Ok(())
        });
    }
    pub(super) fn split_cell(&mut self, rows: usize, cols: usize) {
        self.on_table(|e, i, id, g| e.split_cell(i, id, (g.row, g.col), rows, cols));
    }
    pub(super) fn even_lines(&mut self, rows: bool) {
        self.on_table(|e, i, id, g| {
            // With one row (or column), all of them.
            let (a, b) = if rows { (g.row, g.last_row) } else { (g.col, g.last_col) };
            e.even_lines(i, id, rows, if a == b { (0, usize::MAX) } else { (a, b) })
        });
    }
    pub(super) fn open_split(&mut self) {
        let Some((id, g)) = self.slides().and_then(|v| v.table_target()) else { return self.notify("Pulsa antes en una celda de la tabla") };
        let (r, c) = (g.last_row - g.row + 1, g.last_col - g.col + 1);
        let c = if (r, c) == (1, 1) { 2 } else { c };
        self.open_dialog(Box::new(Split { id, cell: (g.row, g.col) }), vec![(ROWS, r.to_string()), (COLS, c.to_string())], ROWS);
    }
    /// Fill colour of the table or of its chosen cells. False if no table is chosen.
    pub(super) fn fill_cells(&mut self, c: Option<u32>) -> bool {
        let Some(v) = self.slides() else { return false };
        let Some(id) = v.text.as_ref().map(|t| t.shape).or(v.sel.first().copied()).filter(|id| v.shape(*id).is_some_and(|f| !f.cells.is_empty())) else { return false };
        let g = match (v.text.is_some(), v.table_target()) {
            (true, Some((_, g))) => g,
            _ => CellRange { last_row: usize::MAX, last_col: usize::MAX, ..Default::default() },
        };
        self.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.set_cells(v.current, id, g, CellChange { fill: Some(c), ..Default::default() }));
        true
    }
    /// The style of the chosen table and the colours a style can be in.
    pub(in crate::ui) fn slide_table_look(&mut self) -> Option<(TableLook, [u32; 7])> {
        let v = self.slides()?;
        let id = v.a_table()?;
        let i = v.current;
        let e = v.editor.as_mut()?;
        let look = e.table_look(i, id)?;
        let c = e.colors_and_fonts(i)?.0;
        Some((look, [c[4], c[5], c[6], c[7], c[8], c[9], c[0]]))
    }
    pub(in crate::ui) fn set_slide_table_look(&mut self, style: Option<String>, flags: [bool; 6]) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let Some(id) = self.slides().and_then(|v| v.a_table()) else { return };
        self.with_slides(|v, _| {
            let i = v.current;
            let e = v.editor.as_mut().ok_or("no se puede editar")?;
            let before = e.table_look(i, id).unwrap_or_default();
            let clean = style.is_some();
            e.set_table_look(i, id, &TableLook { style: style.unwrap_or(before.style), flags }, clean)
        });
    }
    pub(super) fn open_table_format(&mut self, page: u8) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let fonts = &mut self.fonts;
        let Some(View::Slides(v)) = self.tabs.get_mut(self.current).map(|p| &mut p.view) else { return };
        v.ensure(fonts);
        let Some(id) = v.a_table() else { return self.notify("Elige antes una tabla") };
        let target = v.text.as_ref().and_then(|_| v.table_target());
        let cells = v.shape(id).map(|f| f.cells.clone()).unwrap_or_default();
        let whole = CellRange { last_row: usize::MAX, last_col: usize::MAX, ..Default::default() };
        let range = target.map_or(whole, |t| t.1);
        let some = target.map(|t| cells.iter().filter(|c| t.1.holds(c.row, c.col)).count());
        let mut chosen = cells.iter().filter(|c| range.holds(c.row, c.col));
        let first = chosen.next();
        // Where that of turned letters goes is another thing.
        let place = |c: &presentation::CellView| if c.text.frame.way == presentation::Way::Level { c.text.frame.anchor as usize + 1 } else { 0 };
        let anchor = first.map(place).filter(|a| chosen.clone().all(|c| place(c) == *a)).unwrap_or(0);
        let fill = first.and_then(|f| f.fill).filter(|f| chosen.all(|c| c.fill == Some(*f)));
        let i = v.current;
        let Some(look) = v.editor.as_mut().and_then(|e| e.table_look(i, id)) else { return };
        let style = table_styles::of(&look.style);
        let others = v.editor.as_ref().map(|e| e.own_table_styles()).unwrap_or_default();
        let other = others.iter().position(|o| o.0.eq_ignore_ascii_case(&look.style)).map(|k| FAMILIES.len() + k);
        let (family, accent) = style.map_or((other.unwrap_or(0), 0), |s| (FAMILIES.iter().position(|f| f.1 == s.0).unwrap_or(0), s.1));
        let margins = first.map_or([7.2, 3.6, 7.2, 3.6], |c| c.text.frame.insets);
        let sizes = v.line_sizes().map(|s| (s.1, s.2)).unwrap_or_default();
        let mut fields: Vec<(u8, String)> = (0..4).map(|k| (MARGIN + k as u8, cm(margins[k]))).collect();
        fields.extend(table_lines::shown(sizes.1));
        let what = TableFormat { sizes, page: page as usize % 2, id, range, some, known: style.is_some() || other.is_some(), others, family, accent, flags: look.flags, before: look, clean: true, fill_on: false, fill: fill.or(Some(0xDDEBF7)), filled: fill, lines: 0, width: 3, ink: 0, anchor, anchor0: anchor, sides: [false; 6], kind: 0 };
        self.open_dialog(Box::new(what), fields, if page % 2 == 0 { FAMILY } else { FILL_ON });
    }
    /// Entries of a table in the right-click menu, after rows and columns.
    pub(super) fn cell_menu(&self) -> Vec<bar::Choice> {
        let Some(View::Slides(v)) = self.tabs.get(self.current).map(|p| &p.view) else { return vec![] };
        let Some((id, g)) = v.table_target() else { return vec![] };
        let count = v.shape(id).map_or(0, |f| f.cells.iter().filter(|c| g.holds(c.row, c.col)).count());
        let mut o = vec![rule()];
        if count > 1 {
            o.push(op("Combinar celdas", "", obj(OpO::Merge)));
        } else if g.row != g.last_row || g.col != g.last_col {
            o.push(op("Separar las celdas combinadas", "", obj(OpO::Split)));
        }
        o.extend([op("Dividir celda…", "", obj(OpO::SplitDialog)), op("Ancho de columna y alto de fila…", "", obj(OpO::LineSize(false))), op("Ajustar las columnas al texto", "", obj(OpO::FitColumns)), op("Igualar el alto de las filas", "", obj(OpO::Even(true))), op("Igualar el ancho de las columnas", "", obj(OpO::Even(false))), op("Estilo de tabla…", "", obj(OpO::TableDialog(0))), op("Formato de celdas…", "", obj(OpO::TableDialog(1)))]);
        o
    }
}

fn tag(s: &str) -> Control {
    Control::Column(150., vec![vec![Control::Label(units::label(s))]])
}
impl TableFormat {
    fn rows_of(&self, page: usize, _: &Dialog) -> Vec<Vec<Control>> {
        let list = |s: &[&str]| s.iter().map(|s| crate::lang::tr(s).to_string()).collect::<Vec<_>>();
        let mut v = vec![vec![Control::Tabs { id: TABS, options: vec!["Estilo", "Celdas"], selected: page }]];
        if page == 0 {
            v.push(vec![tag("Estilo"), Control::Dropdown { id: FAMILY, width: 200., options: list(&FAMILIES.map(|f| f.0)).into_iter().chain(self.others.iter().map(|o| o.1.clone())).collect(), selected: self.family }]);
            if self.family < 4 {
                let names = (1..ACCENTS.len()).map(|k| trf!("Énfasis {}", k)).chain([crate::lang::tr("Texto").to_string()]).collect();
                v.push(vec![tag("Color del tema"), Control::Dropdown { id: ACCENT, width: 200., options: names, selected: self.accent }]);
            }
            let flag = |k: usize, s: &str| Control::Column(230., vec![vec![Control::Checkbox { id: FLAGS + k as u8, text: s.into(), on: self.flags[k] }]]);
            v.push(vec![flag(0, "Fila de encabezado"), flag(3, "Primera columna")]);
            v.push(vec![flag(1, "Fila de totales"), flag(4, "Última columna")]);
            v.push(vec![flag(2, "Filas con bandas"), flag(5, "Columnas con bandas")]);
            v.push(vec![Control::Checkbox { id: CLEAN, text: "Quitar los colores y bordes propios de las celdas".into(), on: self.clean }]);
            if !self.known {
                v.push(vec![Control::Muted("El estilo que tiene es de otro programa: se conserva si no eliges uno".into())]);
            }
            return v;
        }
        v.push(vec![Control::Muted(match self.some {
            Some(1) => crate::lang::tr("Se aplica a la celda en la que escribes").to_string(),
            Some(n) => trf!("Se aplica a {} celdas", n),
            None => crate::lang::tr("Se aplica a toda la tabla").to_string(),
        })]);
        let mut fill = vec![Control::Column(230., vec![vec![Control::Checkbox { id: FILL_ON, text: "Cambiar el relleno".into(), on: self.fill_on }]])];
        if self.fill_on {
            fill.push(Control::Color { id: FILL, color: self.fill });
        }
        v.push(fill);
        v.push(vec![tag("Bordes"), Control::Dropdown { id: LINES, width: 200., options: list(&["Sin cambios", "Todos", "Exterior", "Interior", "Ninguno", "Lados sueltos"]), selected: self.lines }]);
        if self.lines == LOOSE {
            let side = |k: usize, s: &str| Control::Column(150., vec![vec![Control::Checkbox { id: SIDES + k as u8, text: s.into(), on: self.sides[k] }]]);
            v.push(vec![side(0, "Izquierda"), side(1, "Derecha"), side(4, "Entre filas")]);
            v.push(vec![side(2, "Arriba"), side(3, "Abajo"), side(5, "Entre columnas")]);
            v.push(vec![Control::Muted("Los lados sin marcar se quedan como están".into())]);
        }
        if matches!(self.lines, 1..=3 | LOOSE) {
            let mut kinds = list(&DASHES.map(|d| d.0));
            if self.lines == LOOSE {
                kinds.push(crate::lang::tr("Ninguna").to_string());
            }
            v.push(vec![tag("Tipo de línea"), Control::Dropdown { id: KIND, width: 200., selected: self.kind.min(kinds.len() - 1), options: kinds }]);
        }
        if matches!(self.lines, 1..=3) || self.lines == LOOSE && self.kind < DASHES.len() {
            v.push(vec![tag("Grosor"), Control::Dropdown { id: WIDTH, width: 100., options: WIDTHS.iter().map(|w| format!("{} pt", trim(*w))).collect(), selected: self.width }, Control::Color { id: INK, color: Some(self.ink) }]);
        }
        v.push(vec![tag("Texto en vertical"), Control::Dropdown { id: ANCHOR, width: 200., options: list(&["Sin cambios", "Arriba", "En el centro", "Abajo"]), selected: self.anchor }]);
        let pair = |a: &str, x: u8, b: &str, y: u8| vec![tag(a), Control::TextField { id: x, width: 70. }, tag(b), Control::TextField { id: y, width: 70. }];
        v.push(pair("Ancho de columna (cm)", table_lines::WIDTH, "Alto de fila (cm)", table_lines::HEIGHT));
        v.push(pair("Margen izquierdo (cm)", MARGIN, "Margen derecho (cm)", MARGIN + 2));
        v.push(pair("Margen superior (cm)", MARGIN + 1, "Margen inferior (cm)", MARGIN + 3));
        v
    }
}
impl Content for TableFormat {
    fn title(&self) -> String {
        "Formato de tabla".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    /// The style, and of the cells what goes without its own dialog. Another style is seen whole, as from the gallery
    /// of the ribbon.
    fn brief(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let size = |s: &str, id: u8| named(&units::label(s), Control::TextField { id, width: 70. });
        let mut v = narrow_rows(self.rows_of(0, d));
        v.splice(0..0, [size("Ancho de columna (cm)", table_lines::WIDTH), size("Alto de fila (cm)", table_lines::HEIGHT)]);
        v.retain(|r| !r.iter().any(|c| matches!(c, Control::Checkbox { id: CLEAN, .. })));
        v.push(named("Relleno", Control::Color { id: FILL, color: if self.fill_on { self.fill } else { self.filled } }));
        v.extend(narrow_rows(self.rows_of(1, d)).into_iter().filter(|r| r.iter().any(|c| matches!(c, Control::Dropdown { id: ANCHOR, .. }))));
        v
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        self.rows_of(self.page, d)
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        match a {
            Act::Choose(TABS, k) => self.page = k as usize % 2,
            Act::Choose(FAMILY, k) => (self.family, self.known) = ((k as usize).min(FAMILIES.len() + self.others.len() - 1), true),
            Act::Choose(ACCENT, k) => (self.accent, self.known) = (k as usize % ACCENTS.len(), true),
            Act::Toggle(CLEAN) => self.clean = !self.clean,
            Act::Toggle(FILL_ON) => self.fill_on = !self.fill_on,
            Act::Toggle(k) if (FLAGS..FLAGS + 6).contains(&k) => self.flags[(k - FLAGS) as usize] ^= true,
            Act::Color(FILL, c) => (self.fill, self.fill_on) = (c, true),
            Act::Color(INK, c) => self.ink = c.unwrap_or(0),
            Act::Choose(LINES, k) => {
                self.lines = k as usize;
                if self.lines != LOOSE {
                    self.kind = self.kind.min(DASHES.len() - 1);
                }
            }
            Act::Choose(KIND, k) => self.kind = k as usize,
            Act::Toggle(k) if (SIDES..SIDES + 6).contains(&k) => self.sides[(k - SIDES) as usize] ^= true,
            Act::Choose(WIDTH, k) => self.width = k as usize % WIDTHS.len(),
            Act::Choose(ANCHOR, k) => self.anchor = k as usize,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let style = match FAMILIES.get(self.family) {
            _ if !self.known => self.before.style.clone(),
            Some(f) => table_styles::id(f.1, self.accent),
            None => self.others.get(self.family - FAMILIES.len()).map(|o| o.0.clone()).unwrap_or_default(),
        };
        // The same style written in another way (small letters) is not a change.
        let style = if style.eq_ignore_ascii_case(&self.before.style) { self.before.style.clone() } else { style };
        let look = TableLook { style, flags: self.flags };
        let mut c = CellChange { fill: self.fill_on.then_some(self.fill), ..Default::default() };
        let line: Border = (self.lines != 4 && self.kind < DASHES.len()).then_some((WIDTHS[self.width], self.ink, self.kind as u8));
        if matches!(self.lines, 1 | 2 | 4) {
            c.outside = [Some(line); 4];
        }
        if matches!(self.lines, 1 | 3 | 4) {
            c.inside = [Some(line); 2];
        }
        if self.lines == LOOSE {
            let side = |k: usize| self.sides[k].then_some(line);
            (c.outside, c.inside) = ([0, 1, 2, 3].map(side), [4, 5].map(side));
        }
        c.anchor = self.anchor.checked_sub(1).filter(|_| self.anchor != self.anchor0).map(|k| k as u8);
        let first = app.slides().and_then(|v| v.shape(self.id)?.cells.iter().find(|c| self.range.holds(c.row, c.col)).map(|c| c.text.frame.insets)).unwrap_or_default();
        for k in 0..4 {
            let s = d.text(MARGIN + k as u8).trim();
            if s != cm(first[k]) {
                c.margins[k] = Some(measures::between(s, 0. ..=100. * measures::CM)?);
            }
        }
        let (lines, sizes) = (self.sizes.0, table_lines::asked(d, self.sizes.1)?);
        let (id, range, clean, changed) = (self.id, self.range, self.clean, look != self.before);
        app.with_slides(|v, _| {
            let i = v.current;
            v.editor.as_mut().ok_or("no se puede editar")?.group(|e| {
                if changed {
                    let other = !look.style.eq_ignore_ascii_case(&e.table_look(i, id).unwrap_or_default().style);
                    e.set_table_look(i, id, &look, clean && other)?;
                }
                if c != CellChange::default() {
                    e.set_cells(i, id, range, c)?;
                }
                table_lines::put(e, i, id, lines, sizes)
            })
        });
        Ok(())
    }
}
impl Content for Split {
    fn limits(&self, _: u8) -> Option<(f64, f64)> {
        Some((1., 50.))
    }
    fn title(&self) -> String {
        "Dividir celda".into()
    }
    fn width(&self) -> f32 {
        320.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![tag("Filas"), Control::TextField { id: ROWS, width: 70. }], vec![tag(crate::lang::trc("menú", "Columnas")), Control::TextField { id: COLS, width: 70. }]]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let n = |id: u8| number(d.text(id)).filter(|v| (1.0..=50.).contains(v)).ok_or_else(|| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), 1, 50)).and_then(whole).map(|v| v as usize);
        let (r, c, id, cell) = (n(ROWS)?, n(COLS)?, self.id, self.cell);
        app.with_slides(|v, _| v.editor.as_mut().ok_or("no se puede editar")?.split_cell(v.current, id, cell, r, c));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Bench;

    fn bench() -> (Bench, u32) {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let id = v.editor.as_mut().unwrap().insert_table(0, 3, 3).unwrap();
        v.sel = vec![id];
        b.paint();
        (b, id)
    }
    fn center(b: &mut Bench, id: u32, r: usize, c: usize) -> (f32, f32) {
        let v = b.app.slides().unwrap();
        let x = v.shape(id).unwrap().cells.iter().find(|x| (x.row, x.col) == (r, c)).unwrap().bbox;
        v.to_screen(None, (x[0] + x[2] / 2., x[1] + x[3] / 2.))
    }
    fn choose(b: &mut Bench, id: u32, from: (usize, usize), to: (usize, usize)) {
        let (p, q) = (center(b, id, from.0, from.1), center(b, id, to.0, to.1));
        b.app.move_to(p.0, p.1);
        b.app.press(p.0, p.1, Mods::default(), 1);
        b.app.move_to(q.0, q.1);
        b.paint();
        b.app.release(q.0, q.1);
        b.paint();
    }
    fn count(b: &mut Bench, id: u32) -> usize {
        b.paint();
        b.app.slides().unwrap().shape(id).unwrap().cells.len()
    }

    #[test]
    fn drag_merge_and_split() {
        let (mut b, id) = bench();
        choose(&mut b, id, (0, 0), (1, 1));
        assert_eq!(b.app.slides().unwrap().chosen_cells(), Some((id, CellRange::new((0, 0), (1, 1)))));
        assert_eq!(b.app.cell_menu()[1].order, Some(obj(OpO::Merge)));
        b.app.make(obj(OpO::Merge));
        assert_eq!(count(&mut b, id), 6);
        // Below the merged cell, as many rows as it takes and with its columns; then separate cells.
        b.app.make(Action::Impress(Op::Table(1)));
        assert_eq!(count(&mut b, id), 10);
        b.app.slides().unwrap().extra.menu_cell = Some((0, 0));
        assert_eq!(b.app.cell_menu()[1].order, Some(obj(OpO::Split)));
        b.app.make(obj(OpO::Split));
        assert_eq!(count(&mut b, id), 13);
        b.app.make(obj(OpO::SplitDialog));
        b.app.dialog_action(Act::Accept);
        assert_eq!(count(&mut b, id), 14);
    }
    /// A table on a page that was turned: its cells, its letters and its lines are where they are seen.
    #[test]
    fn a_turned_table_is_worked_in_as_any() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.app.prepare_slides().unwrap();
        let v = b.app.slides().unwrap();
        let id = v.editor.as_mut().unwrap().insert_table(0, 3, 3).unwrap();
        b.paint();
        b.app.make(super::super::deck::deck(super::super::deck::DeckCmd::TurnPage(true)));
        b.paint();
        let at = |b: &mut Bench, r: usize, c: usize, (kx, ky): (f32, f32)| {
            let v = b.app.slides().unwrap();
            let f = v.shape(id).unwrap();
            let x = f.cells.iter().find(|x| (x.row, x.col) == (r, c)).unwrap().bbox;
            assert_eq!(f.rotation, 90.);
            v.to_screen(Some(f), (x[0] + x[2] * kx, x[1] + x[3] * ky))
        };
        // The first row is at the right, from top to bottom.
        let (p, q, r) = (at(&mut b, 0, 0, (0.5, 0.5)), at(&mut b, 0, 2, (0.5, 0.5)), at(&mut b, 2, 0, (0.5, 0.5)));
        assert!((p.0 - q.0).abs() < 0.1 && q.1 > p.1 + 20. && r.0 < p.0 - 10.);
        for _ in 0..2 {
            b.click(q.0, q.1);
            b.paint();
        }
        assert_eq!(b.app.slides().unwrap().current_cell(), Some((0, 2)));
        "Hi".chars().for_each(|c| drop(b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()))));
        b.paint();
        let first = at(&mut b, 0, 0, (0.5, 0.5));
        b.app.move_to(first.0, first.1);
        b.app.press(first.0, first.1, Mods::default(), 1);
        let to = at(&mut b, 1, 1, (0.5, 0.5));
        b.app.move_to(to.0, to.1);
        b.paint();
        b.app.release(to.0, to.1);
        assert_eq!(b.app.slides().unwrap().chosen_cells(), Some((id, CellRange::new((0, 0), (1, 1)))));
        b.paint();
        // The line after a column goes up and down.
        let line = at(&mut b, 1, 0, (1., 0.5));
        let v = b.app.slides().unwrap();
        assert_eq!(v.table_line_cursor(line.0, line.1), Some(Cursor::RowResize));
        let (k, wide) = (v.position.k, v.shape(id).unwrap().cells[0].bbox[2]);
        b.app.press(line.0, line.1, Mods::default(), 1);
        b.app.move_to(line.0, line.1 + 30.);
        b.paint();
        b.app.release(line.0, line.1 + 30.);
        b.paint();
        let v = b.app.slides().unwrap();
        assert!((v.shape(id).unwrap().cells[0].bbox[2] - wide - 30. / k).abs() < 0.5);
        assert!(v.shape(id).unwrap().cells[2].text.checkpoints.iter().any(|h| h.log.contains("Hi")));
    }
    /// The menu asked for over a cell is about that one, not about the one being written in.
    #[test]
    fn the_menu_is_for_the_cell_under_it() {
        for drawing in [false, true] {
            let (mut b, id) = if drawing {
                let mut b = Bench::new();
                b.app.new_drawing();
                b.app.prepare_slides().unwrap();
                let v = b.app.slides().unwrap();
                let id = v.editor.as_mut().unwrap().insert_table(0, 3, 3).unwrap();
                v.sel = vec![id];
                b.paint();
                (b, id)
            } else {
                bench()
            };
            let first = center(&mut b, id, 0, 0);
            for _ in 0..2 {
                b.click(first.0, first.1);
                b.paint();
            }
            assert_eq!(b.app.slides().unwrap().current_cell(), Some((0, 0)));
            let c = center(&mut b, id, 2, 1);
            b.app.right_click(c.0, c.1);
            assert_eq!(b.app.slides().unwrap().current_cell(), Some((2, 1)));
            let order = Action::Impress(Op::Table(0));
            let Some(bar::Menu { what: bar::List::Options(o), .. }) = b.app.menu.take() else { panic!("no menu") };
            assert!(o.iter().any(|o| o.order == Some(order.clone())), "{drawing}");
            b.app.make(order);
            assert_eq!(count(&mut b, id), 12);
            // And what is typed next goes on there, one row below now.
            assert_eq!(b.app.slides().unwrap().current_cell(), Some((3, 1)));
            b.app.make(Action::Impress(Op::Table(2)));
            b.paint();
            assert_eq!(b.app.slides().unwrap().current_cell(), Some((2, 1)));
            // Over one of several chosen, it is for them all.
            choose(&mut b, id, (0, 0), (1, 1));
            let c = center(&mut b, id, 1, 0);
            b.app.right_click(c.0, c.1);
            assert_eq!(b.app.slides().unwrap().chosen_cells(), Some((id, CellRange::new((0, 0), (1, 1)))));
        }
    }
    #[test]
    fn format_of_several_cells_at_once() {
        let (mut b, id) = bench();
        choose(&mut b, id, (1, 0), (2, 1));
        b.app.make(Action::Color(true, Some(0x112233)));
        b.app.make(Action::HAlign(2));
        b.paint();
        let v = b.app.slides().unwrap();
        let right = v.shape(id).unwrap().cells.iter().filter(|c| c.text.paragraphs[0].align == 2).count();
        assert_eq!(right, 4);
        let e = v.editor.as_mut().unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
        let s = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
        assert_eq!(s.matches("112233").count(), 4);
        // Supr empties them.
        b.app.key(Key::Delete, Mods::default(), None);
        assert_eq!(count(&mut b, id), 9);
        assert!(b.app.slides().unwrap().chosen_cells().is_some());
    }
    /// One side of the table and the lines between its rows, each of its own kind, and one taken away.
    #[test]
    fn loose_sides() {
        let (mut b, _) = bench();
        let change = |b: &mut Bench, sides: &[u8], kind: u16| {
            b.app.make(obj(OpO::TableDialog(1)));
            b.app.dialog_action(Act::Choose(LINES, LOOSE as u16));
            for s in sides {
                b.app.dialog_action(Act::Toggle(SIDES + s));
            }
            b.app.dialog_action(Act::Choose(KIND, kind));
            b.paint();
            b.app.dialog_action(Act::Accept);
            assert!(b.app.dialog.is_none());
            let mut q = ooxml::Package::from_bytes(b.app.tabs[0].bytes().unwrap()).unwrap();
            let s = String::from_utf8(q.part("ppt/slides/slide1.xml").unwrap()).unwrap();
            ["lnL", "lnR", "lnT", "lnB"].map(|k| {
                let of = |v: &str| s.split(&format!("<a:{k} ")).skip(1).filter(|x| x.split("</a:ln").next().unwrap().contains(v)).count();
                [of("dash\""), of("sysDot"), of("noFill")]
            })
        };
        assert_eq!(change(&mut b, &[3], 2), [[0; 3], [0; 3], [0; 3], [3, 0, 0]]);
        // Between rows: below the first two and above the last two.
        assert_eq!(change(&mut b, &[4], 1), [[0; 3], [0; 3], [0, 6, 0], [3, 6, 0]]);
        assert_eq!(change(&mut b, &[3, 0], DASHES.len() as u16), [[0, 0, 3], [0; 3], [0, 6, 0], [0, 6, 3]]);
    }
    #[test]
    fn dialog() {
        let (mut b, id) = bench();
        b.app.make(obj(OpO::TableDialog(0)));
        b.paint();
        b.app.dialog_action(Act::Choose(FAMILY, 1));
        b.app.dialog_action(Act::Choose(ACCENT, 2));
        b.app.dialog_action(Act::Toggle(FLAGS + 3));
        b.app.dialog_action(Act::Choose(TABS, 1));
        b.paint();
        b.app.dialog_action(Act::Choose(LINES, 2));
        b.app.dialog.as_mut().unwrap().set(MARGIN, "1");
        b.app.dialog_action(Act::Accept);
        b.paint();
        let v = b.app.slides().unwrap();
        assert!((v.shape(id).unwrap().cells[0].text.frame.insets[0] - 28.35).abs() < 0.1);
        let l = v.editor.as_mut().unwrap().table_look(0, id).unwrap();
        assert_eq!(table_styles::of(&l.style), Some((table_styles::Family::Light, 2)));
        assert_eq!(l.flags, [true, false, true, true, false, false]);
        b.app.make(Action::Undo);
        let l = b.app.slides().unwrap().editor.as_mut().unwrap().table_look(0, id).unwrap();
        assert_eq!(table_styles::of(&l.style), Some((table_styles::Family::Medium, 0)));
    }
}
