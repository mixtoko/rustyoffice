//! Commands of a sheet that change many cells at once, and what its view shows: the menus and
//! dialogs over `spreadsheet::sheet_extras`.
use ooxml::light_sort::LightSort as _;
use super::calc_tools::CalcAct;
use super::dialog::form::{Form, Item, Values};
use super::dialog::Act;
use super::*;
use ::spreadsheet::sheet_extras::{Clear, Shows, Spread};
use ::spreadsheet::Range;
use document::edit::LetterCase;

pub(super) const NO_PICTURES: &str = "Algunas imágenes de las celdas no han venido: ocupan demasiado o son de un formato que no se copia";

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in super::super) enum More {
    /// The menu with all of these.
    CellsMenu,
    Show(Shows),
    /// Colours the texts, the numbers and the formulas.
    Colors,
    ToValues,
    Clear,
    Case(LetterCase),
    Random,
    Shuffle,
    Titles,
    /// Every note of the sheet: shown, hidden or deleted.
    Notes(Option<bool>),
    /// Selects what its validation would not let in.
    Invalid,
    /// Checkboxes in the cells: put, or taken away.
    Checkboxes(bool),
    /// Asks for a workbook to insert its sheets.
    FromFile,
    /// The list of names to insert, and the one with that position.
    Names,
    Name(u16),
    // See `calc_audit`.
    FlashFill,
    Special,
    Steps,
    Watch(super::calc_audit::Look),
    /// The colours and the letters of the workbook.
    Theme,
    Quick(super::calc_quick::Quick),
    Handy(super::calc_handy::Handy),
    // See `calc_view`.
    FormulaBar,
    UsualWidth,
    Census,
}
pub(super) const fn order(a: More) -> Action {
    Action::Dialog(Act::Calc(CalcAct::More(a)))
}

/// Names in the menu, and invalid cells selected, at most.
const MAX_NAMES: usize = 200;
const MAX_INVALID: usize = 500;

/// Different each time: only for the numbers a person asks for at random.
pub(super) fn seed() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

impl App {
    /// What a sheet can show or not, for the View menu.
    pub(super) fn sheet_view_options(&self) -> Vec<bar::Choice> {
        let Some(View::Sheet(v)) = self.view() else { return vec![] };
        let Some(h) = v.sheet() else { return vec![] };
        let o = |on: bool, s: &str, keys: &'static str, a: More| op(format!("{}{}", if on { "✓ " } else { "     " }, crate::lang::tr(s)), keys, order(a));
        vec![
            o(h.gridlines, "Líneas de la cuadrícula", "", More::Show(Shows::Gridlines)),
            o(h.headers, "Encabezados de filas y columnas", "", More::Show(Shows::Headers)),
            o(h.zeros, "Valores cero", "", More::Show(Shows::Zeros)),
            o(v.colors, "Destacar valores", "Ctrl+F8", More::Colors),
            o(v.cross, "Resaltar la fila y la columna", "", More::Handy(super::calc_handy::Handy::Cross)),
            rule(),
        ]
    }
    pub(super) fn more_cells(&mut self, a: More) {
        if a == More::Colors {
            if let Some(v) = self.sheet_view() {
                v.colors = !v.colors;
            }
            return;
        }
        if let More::Name(k) = a {
            return self.insert_name(k as usize);
        }
        if a == More::Names {
            let v = self.names_menu();
            if v.is_empty() {
                return self.notify("El libro no tiene nombres");
            }
            let (x, y) = self.name_place();
            return self.open_menu(x, y, v);
        }
        match a {
            More::FlashFill => return self.flash_fill(),
            More::Special => return self.open_special(),
            More::Steps => return self.open_steps(),
            More::Watch(l) => return self.watch_op(l),
            More::Quick(q) => return self.quick(q),
            More::Handy(h) => return self.handy(h),
            More::FormulaBar => return self.toggle_formula_bar(),
            More::Census => return self.open_census(),
            _ => {}
        }
        if a == More::CellsMenu {
            let (x, y) = self.menu_pos;
            let v = self.more_cells_menu();
            return self.open_menu(x, y, v);
        }
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((i, r, _)) = self.active() else { return };
        match a {
            More::CellsMenu | More::Colors | More::FromFile | More::Names | More::Name(_) | More::FlashFill | More::Special | More::Steps | More::Watch(_) | More::Quick(_) | More::Handy(_) | More::FormulaBar | More::Census => {}
            More::UsualWidth => self.open_usual_width(i),
            More::Invalid => self.select_invalid(),
            More::Show(w) => {
                let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
                let on = match w {
                    Shows::Gridlines => h.gridlines,
                    Shows::Headers => h.headers,
                    Shows::Zeros => h.zeros,
                };
                self.edit(|e, v| e.show_in_view(&mut v.workbook, i, w, !on));
            }
            More::ToValues => {
                let v = self.ranges();
                let cells = self.cells_in(&v);
                self.edit_apart(cells, move |e, l| e.formulas_to_values(l, i, &v), |app, n| match n {
                    0 => app.notify("No hay fórmulas en la selección"),
                    1 => app.notify("1 fórmula convertida en valor"),
                    n => app.notify(trf!("{} fórmulas convertidas en valores", n)),
                });
            }
            More::Case(c) => {
                let v = self.ranges();
                let cells = self.cells_in(&v);
                self.edit_apart(cells, move |e, l| e.change_texts(l, i, &v, &|t| c.apply(t, 0, t.len())), |_, _| ());
            }
            More::Shuffle => {
                let Some(v) = self.sheet_view() else { return };
                let Some(h) = v.sheet() else { return };
                let (r, header) = dialog::block_of(&v.workbook, &h, r, (r.f0, r.c0));
                if r.f1 <= r.f0 + header as u32 {
                    return self.notify("Selecciona varias filas con datos");
                }
                self.edit(|e, w| e.shuffle_rows(&mut w.workbook, i, r, header, seed()));
            }
            More::Notes(show) => {
                self.edit(|e, w| e.all_notes(&mut w.workbook, i, show));
            }
            More::Checkboxes(on) => {
                let v = self.ranges();
                let cells = self.cells_in(&v).saturating_mul(3);
                self.edit_apart(cells, move |e, l| e.set_checkboxes(l, i, &v, on), |_, _| ());
            }
            More::Clear => self.open_clear(i),
            More::Random => self.open_random(i),
            More::Titles => self.open_titles(i, r),
            More::Theme => self.open_sheet_colors(),
        }
    }
    /// The names that this sheet can use.
    fn names_menu(&self) -> Vec<bar::Choice> {
        let Some(View::Sheet(v)) = self.view() else { return vec![] };
        let mut names: Vec<(usize, &::spreadsheet::Name)> = v.workbook.names.iter().enumerate().filter(|(k, n)| *k <= u16::MAX as usize && !n.name.starts_with('_') && n.sheet.is_none_or(|s| s == v.idx)).collect();
        names.light_sort_by_key(|n| n.1.name.to_lowercase());
        names.truncate(MAX_NAMES);
        names.into_iter().map(|(k, n)| op(crate::lang::own(&n.name), "", order(More::Name(k as u16)))).collect()
    }
    /// Under the cell.
    fn name_place(&mut self) -> (f32, f32) {
        let Some((_, _, (f, c))) = self.active() else { return self.menu_pos };
        self.sheet_view().map_or((0., 0.), |v| {
            let b = v.bbox(Range::single(f, c));
            (b[0], b[1] + b[3])
        })
    }
    /// A name in the formula being typed, or in a new one.
    fn insert_name(&mut self, k: usize) {
        let Some(n) = self.sheet_view().and_then(|v| v.workbook.names.get(k).map(|n| n.name.clone())) else { return };
        if !self.is_editing() && !self.start_cell(Some("=")) {
            return;
        }
        let Some(c) = self.tabs.get_mut(self.current).and_then(|p| p.cell.as_mut()) else { return };
        if c.field.text.is_empty() {
            c.field.insert("=");
        }
        c.field.insert(&n);
        self.mark();
    }
    /// Space or a click: ticks the boxes of those ranges, or takes away their ticks. `false`: there are none.
    pub(super) fn tick(&mut self, v: Vec<Range>) -> bool {
        let any = matches!(self.view(), Some(View::Sheet(w)) if w.workbook.has_checkboxes(w.idx, &v));
        if any && self.can_edit() {
            let Some(i) = self.sheet_view().map(|w| w.idx) else { return true };
            let cells = self.cells_in(&v);
            self.edit_apart(cells, move |e, l| e.tick(l, i, &v), |_, _| ());
        }
        any
    }
    /// The checkbox under the pointer.
    pub(super) fn press_checkbox(&mut self, x: f32, y: f32) -> bool {
        let Some(v) = self.sheet_view() else { return false };
        let Some((f, c)) = v.checkbox_at(x, y) else { return false };
        v.press(x, y, false);
        self.tick(vec![Range::single(f, c)])
    }
    fn select_invalid(&mut self) {
        let Some(v) = self.sheet_view() else { return };
        if v.sheet().is_none_or(|h| h.validations.is_empty()) {
            return self.notify("La hoja no tiene validación de datos");
        }
        let (found, all) = v.workbook.invalid_cells(v.idx, MAX_INVALID);
        if found.is_empty() {
            return self.notify(if all { "Todos los datos cumplen su validación" } else { "Son demasiadas celdas: no se han podido mirar todas" });
        }
        let n = found.len();
        v.choose_all(found.into_iter().map(|(f, c)| Range::single(f, c)).collect());
        self.notify(match (n, all) {
            (1, true) => "1 celda no cumple su validación: está seleccionada".to_string(),
            (n, true) => trf!("{} celdas no cumplen su validación: están seleccionadas", n),
            (n, false) => trf!("Las primeras {} celdas que no cumplen su validación están seleccionadas", n),
        });
    }
    /// The order that needs a file, which is not for the dialogs.
    pub(super) fn sheets_file(&mut self, a: Act) -> Option<WindowCommand> {
        if a != Act::Calc(CalcAct::More(More::FromFile)) || !self.can_edit() || !self.confirm_cell(0, 0) {
            return None;
        }
        self.sheet_view()?;
        Some(WindowCommand::Files(self.tabs.get(self.current)?.id, FilesFor::Sheets))
    }
    /// Which sheets of that workbook to insert.
    pub(super) fn open_sheets_of(&mut self, path: &std::path::Path) {
        if self.sheet_view().is_none() {
            return;
        }
        let read = || {
            let b = crate::formats::read(path)?.0;
            let text = |e: ooxml::Error| e.to_string();
            let l = ::spreadsheet::Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).map_err(text)?, &mut |_| {}).map_err(text)?;
            Ok((l, ::spreadsheet::edit::Editor::new(b, false).map_err(text)?))
        };
        let read: Result<_, String> = catch_unwind(AssertUnwindSafe(read)).unwrap_or_else(|_| Err("no se ha podido leer".into()));
        let (from, mut other) = match read {
            Ok(x) => x,
            Err(e) => {
                let e = e.strip_prefix(crate::formats::FOREIGN).unwrap_or(&e).to_string();
                return self.notify(trf!("No se puede importar: {}", e));
            }
        };
        let mut names = vec![crate::lang::tr("Todas las hojas").to_string()];
        names.extend(from.sheets.iter().map(|h| h.name.clone()));
        let one = from.sheets.len() == 1;
        let items = vec![Item::Choice(1, crate::lang::trc("menú", "Hoja"), names, one as usize), Item::Note("Con todo lo que tienen, detrás de la hoja actual.")];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let which: Vec<usize> = match v.choice(1) {
                0 => (0..from.sheets.len()).collect(),
                k => vec![k - 1],
            };
            let (i, lost) = app.dialog_edit(|e, w| e.import_sheets(&mut w.workbook, w.idx, &from, &mut other, &which))?;
            app.go_to_new_sheet(i);
            let others = lost.then(|| crate::lang::tr("Las tablas y lo que usa otras hojas de ese libro no han venido (de las fórmulas, su resultado)"));
            if let Some(t) = others {
                app.notify(t);
            }
            Ok(())
        };
        let mut f = Form::new("Insertar hojas de un archivo", items, Box::new(apply));
        f.width = 420.;
        self.open_form(f, vec![]);
    }
    fn more_cells_menu(&self) -> Vec<bar::Choice> {
        let o = |s: &'static str, a: More| op(s, "", order(a));
        let mut v = vec![o("Borrar parte del contenido…", More::Clear), o("Convertir fórmulas en valores", More::ToValues), rule()];
        v.extend(letters::CASES.iter().map(|c| o(c.0, More::Case(c.1))));
        v.extend([rule(), o("Números al azar…", More::Random), o("Relleno rápido", More::FlashFill), o("Desordenar las filas", More::Shuffle), o("Crear nombres con los títulos…", More::Titles), o("Insertar un nombre…", More::Names), o("Ir a celdas especiales…", More::Special), o("Seleccionar los datos no válidos", More::Invalid)]);
        if matches!(self.view(), Some(View::Sheet(v)) if v.sheet().is_some_and(|h| !h.comments.is_empty())) {
            v.extend([rule(), o("Mostrar todos los comentarios", More::Notes(Some(true))), o("Ocultar todos los comentarios", More::Notes(Some(false))), o("Eliminar todos los comentarios", More::Notes(None))]);
        }
        v
    }

    fn open_clear(&mut self, i: usize) {
        let ranges = self.ranges();
        let items = vec![
            Item::Check(1, super::menus::named("contenido::Textos"), true),
            Item::Check(2, "Números", true),
            Item::Check(3, "Fechas y horas", true),
            Item::Check(4, "Fórmulas", false),
            Item::Check(5, "Comentarios", false),
            Item::Check(6, "Formatos", false),
        ];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let what = Clear { texts: v.on(1), numbers: v.on(2), dates: v.on(3), formulas: v.on(4), notes: v.on(5), formats: v.on(6) };
            let (cells, ranges) = (app.cells_in(&ranges), ranges.clone());
            app.dialog_apart(cells, move |e, l| e.clear(l, i, &ranges, what), |_, _| ()).map(drop)
        };
        let mut f = Form::new("Borrar contenido", items, Box::new(apply));
        f.width = 360.;
        self.open_form(f, vec![]);
    }
    fn open_random(&mut self, i: usize) {
        let ranges = self.ranges();
        let kinds = ["Enteros", "Con decimales", "Distribución normal"].iter().map(|s| crate::lang::tr(s).to_string()).collect();
        let items = vec![
            Item::Choice(1, "Tipo", kinds, 0),
            Item::Text(2, "Mínimo", 100., ""),
            Item::Text(3, "Máximo", 100., ""),
            Item::Text(4, "Media", 100., ""),
            Item::Text(5, "Desviación típica", 100., ""),
            Item::Text(6, "Decimales", 60., "Vacío: todos"),
            Item::Note("Se escriben como valores: no cambian al recalcular."),
        ];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let spread = match v.choice(1) {
                0 => Spread::Whole(v.number(2)?, v.number(3)?),
                1 => Spread::Uniform(v.number(2)?, v.number(3)?),
                _ => Spread::Normal(v.number(4)?, v.number(5)?),
            };
            let decimals = if v.choice(1) == 0 || v.text(6).is_empty() { None } else { Some(v.number(6).and_then(super::dialog::whole)?) };
            if decimals.is_some_and(|n| !(0. ..=15.).contains(&n)) {
                return Err("Los decimales van de 0 a 15".into());
            }
            let decimals = decimals.map(|n| n as u8);
            // Empty ones are written too.
            let (cells, ranges) = (ranges.iter().map(super::apart::size).sum(), ranges.clone());
            app.dialog_apart(cells, move |e, l| e.fill_random(l, i, &ranges, spread, decimals, seed()), |_, _| ()).map(drop)
        };
        let mut f = Form::new("Números al azar", items, Box::new(apply));
        f.width = 420.;
        f.visible = |v, id| match id {
            2 | 3 => v.choice(1) < 2,
            4 | 5 => v.choice(1) == 2,
            6 => v.choice(1) > 0,
            _ => true,
        };
        self.open_form(f, vec![(2, "0".into()), (3, "100".into()), (4, "0".into()), (5, "1".into()), (6, "2".into())]);
    }
    fn open_titles(&mut self, i: usize, r: Range) {
        let Some(v) = self.sheet_view() else { return };
        let Some(h) = v.sheet() else { return };
        let (r, _) = dialog::block_of(&v.workbook, &h, r, (r.f0, r.c0));
        let text = |f: u32, c: u32| h.cell(f, c).is_some_and(|x| matches!(x.kind, ::spreadsheet::Kind::SharedStr | ::spreadsheet::Kind::Inline));
        // Where the texts are says which titles there are.
        let top = r.f1 > r.f0 && text(r.f0, r.c1);
        let left = r.c1 > r.c0 && text(r.f1, r.c0) && !text(r.f1, r.c1);
        let items = vec![
            Item::Check(1, "Con la fila de arriba", top || !left),
            Item::Check(2, "Con la columna de la izquierda", left),
            Item::Check(3, "Con la fila de abajo", false),
            Item::Check(4, "Con la columna de la derecha", false),
        ];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let from = [v.on(1), v.on(2), v.on(3), v.on(4)];
            let made = app.dialog_edit(|e, w| e.names_from_titles(&mut w.workbook, i, r, from))?;
            app.notify(trf!("Nombres creados: {}", made.iter().take(8).cloned().collect::<Vec<_>>().join(", ")));
            Ok(())
        };
        let mut f = Form::new("Crear nombres con los títulos", items, Box::new(apply));
        f.width = 380.;
        self.open_form(f, vec![]);
    }
}
