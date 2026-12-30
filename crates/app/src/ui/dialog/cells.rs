//! Insert and delete cells, and the height of rows or the width of columns.
use super::super::calc_cells::CellsOp;
use super::super::calc_tools::CalcAct;
use super::*;
use ::spreadsheet::cells::Size;
use ::spreadsheet::edit::Axis2;
use ::spreadsheet::Range;

struct MoveCells {
    insert: bool,
    way: usize,
}
struct SizeOf {
    rows: bool,
    sheet: usize,
    spans: Vec<(u32, u32)>,
    /// In pixels.
    was: f64,
    /// It is that of the columns that have none of their own.
    usual: bool,
    /// What the field had on opening: with it, nothing is changed.
    first: String,
}

/// Whether all those that are seen in some spans have that size.
fn all_alike(axis: &::spreadsheet::Axis, spans: &[(u32, u32)], size: f64) -> bool {
    let same = |s: f64| (s - size).abs() < 0.01;
    spans.iter().all(|&(a, b)| {
        let mut own = 0u64;
        for (x, y, s) in axis.list() {
            // Its end is not one of them.
            let n = (y.min(b.saturating_add(1)) as u64).saturating_sub(x.max(a) as u64);
            if n > 0 && s > 0. && !same(s as f64) {
                return false;
            }
            own += n;
        }
        own > (b.max(a) - a) as u64 || same(axis.default)
    })
}

/// In the units of the user, with no more decimals than needed.
fn shown(px: f64) -> String {
    measures::show((px * 72. / 96.) as f32)
}

impl App {
    pub(in super::super) fn open_move_cells(&mut self, insert: bool, r: Range) {
        // What is taller than wide goes to the side, as in LibreOffice and Excel.
        let way = (r.f1 - r.f0 > r.c1 - r.c0) as usize;
        self.open_dialog(Box::new(MoveCells { insert, way }), vec![], 10);
    }
    pub(in super::super) fn open_size(&mut self, rows: bool, sheet: usize, spans: Vec<(u32, u32)>) {
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let Some(first) = spans.first() else { return };
        let axis = if rows { &h.height } else { &h.width };
        let size = Some(axis.size(first.0)).filter(|t| *t > 0.).unwrap_or(axis.default);
        // With several sizes there is not one to show.
        let first = if all_alike(axis, &spans, size) { shown(size) } else { String::new() };
        self.open_dialog(Box::new(SizeOf { rows, sheet, spans, was: size, usual: false, first: first.clone() }), vec![(1, first)], 1);
        if let Some(c) = self.dialog.as_mut().and_then(|d| d.fields.get_mut(&1)) {
            c.all();
        }
    }
}

impl App {
    pub(in super::super) fn open_usual_width(&mut self, sheet: usize) {
        let Some(size) = self.sheet_view().and_then(|v| v.sheet()).map(|h| h.width.default) else { return };
        self.open_dialog(Box::new(SizeOf { rows: false, sheet, spans: vec![], was: size, usual: true, first: shown(size) }), vec![(1, shown(size))], 1);
        if let Some(c) = self.dialog.as_mut().and_then(|d| d.fields.get_mut(&1)) {
            c.all();
        }
    }
}

impl Content for MoveCells {
    fn title(&self) -> String {
        if self.insert { "Insertar celdas" } else { "Eliminar celdas" }.into()
    }
    fn width(&self) -> f32 {
        360.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let v = if self.insert { ["Desplazar celdas hacia abajo", "Desplazar celdas a la derecha", "Insertar filas enteras", "Insertar columnas enteras"] } else { ["Desplazar celdas hacia arriba", "Desplazar celdas a la izquierda", "Eliminar filas enteras", "Eliminar columnas enteras"] };
        vec![vec![Control::List { id: 10, width: 300., rows: 4, options: v.iter().map(|s| s.to_string()).collect(), selected: self.way }]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(10, i) = a {
            self.way = i as usize % 4;
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let n = if self.insert { 1 } else { -1 };
        let version = |app: &App| app.tabs.get(app.current).and_then(|p| p.editor.as_ref()).map(|e| e.version());
        let before = version(app);
        match self.way {
            0 => app.calc_act(CalcAct::Cells(CellsOp::Shift { insert: self.insert, axis: Axis2::Rows })),
            1 => app.calc_act(CalcAct::Cells(CellsOp::Shift { insert: self.insert, axis: Axis2::Columns })),
            2 => drop(app.sheet_cmd(Action::Rows(n))),
            _ => drop(app.sheet_cmd(Action::Columns(n))),
        }
        match app.tabs.get(app.current).and_then(|p| p.note.clone()) {
            Some(e) if version(app) == before => Err(e),
            _ => Ok(()),
        }
    }
}

impl Content for SizeOf {
    fn title(&self) -> String {
        if self.usual { "Ancho predeterminado" } else if self.rows { "Alto de fila" } else { "Ancho de columna" }.into()
    }
    fn width(&self) -> f32 {
        360.
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![
            vec![Control::Label(if self.rows { "Alto" } else { "Ancho" }.into()), Control::TextField { id: 1, width: 90. }, Control::Label(measures::unit().symbol().into())],
            vec![Control::Button { id: 2, text: "Predeterminado".into() }, Control::Button { id: 3, text: "Óptimo".into() }],
        ];
        if self.usual {
            v[1] = vec![Control::Muted("El de las columnas que no tienen uno propio.".into())];
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        if a == Act::Button(2) {
            let t = app.sheet_view().and_then(|v| v.sheet()).map_or(20., |h| if self.rows { h.usual_height() as f64 } else { h.width.default });
            if let Some(c) = d.fields.get_mut(&1) {
                *c = TextField::new(&shown(t));
                self.was = t;
                self.first = "-".into();
            }
        }
        if a == Act::Button(3) {
            app.calc_act(CalcAct::Cells(CellsOp::Optimal(self.rows)));
            d.close = true;
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if d.text(1) == self.first {
            return Ok(());
        }
        // What is not touched is the exact size, not the one shown.
        let px = if d.text(1) == shown(self.was) { self.was as f32 } else { measures::read(d.text(1)).filter(|x| *x >= 0.).ok_or("El tamaño tiene que ser un número")? * 96. / 72. };
        if self.usual {
            return app.edit_group(|e, l, i| e.usual_width(l, i, px)).ok_or_else(|| conditional::note(app));
        }
        let (rows, sheet, spans) = (self.rows, self.sheet, &self.spans);
        app.edit(|e, w| {
            if rows {
                return e.heights_of(&mut w.workbook, sheet, spans, Size::Pixels(px));
            }
            let v: Vec<(u32, u32, f32)> = spans.iter().map(|x| (x.0, x.1, px)).collect();
            e.widths_of(&mut w.workbook, sheet, &v)
        })
        .ok_or_else(|| conditional::note(app))
    }
}
