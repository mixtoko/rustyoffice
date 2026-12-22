//! Commands of a sheet that change many cells at once, and what its view shows: the menus and
//! dialogs over `spreadsheet::sheet_extras`.
use super::calc_tools::CalcAct;
use super::dialog::form::{Form, Item, Values};
use super::dialog::Act;
use super::*;
use ::spreadsheet::sheet_extras::{Clear, Shows, Spread};
use ::spreadsheet::Range;
use document::edit::LetterCase;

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
}
pub(super) const fn order(a: More) -> Action {
    Action::Dialog(Act::Calc(CalcAct::More(a)))
}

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
            More::CellsMenu | More::Colors => {}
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
                match self.edit(|e, w| e.formulas_to_values(&mut w.workbook, i, &v)) {
                    Some(0) => self.notify("No hay fórmulas en la selección"),
                    Some(1) => self.notify("1 fórmula convertida en valor"),
                    Some(n) => self.notify(trf!("{} fórmulas convertidas en valores", n)),
                    None => {}
                }
            }
            More::Case(c) => {
                let v = self.ranges();
                self.edit(|e, w| e.change_texts(&mut w.workbook, i, &v, &|t| c.apply(t, 0, t.len())));
            }
            More::Shuffle => {
                let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
                let (r, header) = dialog::block_of(&h, r, (r.f0, r.c0));
                if r.f1 <= r.f0 + header as u32 {
                    return self.notify("Selecciona varias filas con datos");
                }
                self.edit(|e, w| e.shuffle_rows(&mut w.workbook, i, r, header, seed()));
            }
            More::Notes(show) => {
                self.edit(|e, w| e.all_notes(&mut w.workbook, i, show));
            }
            More::Clear => self.open_clear(i),
            More::Random => self.open_random(i),
            More::Titles => self.open_titles(i, r),
        }
    }
    fn more_cells_menu(&self) -> Vec<bar::Choice> {
        let o = |s: &'static str, a: More| op(s, "", order(a));
        let mut v = vec![o("Borrar parte del contenido…", More::Clear), o("Convertir fórmulas en valores", More::ToValues), rule()];
        v.extend(letters::CASES.iter().map(|c| o(c.0, More::Case(c.1))));
        v.extend([rule(), o("Números al azar…", More::Random), o("Desordenar las filas", More::Shuffle), o("Crear nombres con los títulos…", More::Titles)]);
        if matches!(self.view(), Some(View::Sheet(v)) if v.sheet().is_some_and(|h| !h.comments.is_empty())) {
            v.extend([rule(), o("Mostrar todos los comentarios", More::Notes(Some(true))), o("Ocultar todos los comentarios", More::Notes(Some(false))), o("Eliminar todos los comentarios", More::Notes(None))]);
        }
        v
    }

    fn open_clear(&mut self, i: usize) {
        let ranges = self.ranges();
        let items = vec![
            Item::Check(1, "Textos", true),
            Item::Check(2, "Números", true),
            Item::Check(3, "Fechas y horas", true),
            Item::Check(4, "Fórmulas", false),
            Item::Check(5, "Comentarios", false),
            Item::Check(6, "Formatos", false),
        ];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let what = Clear { texts: v.on(1), numbers: v.on(2), dates: v.on(3), formulas: v.on(4), notes: v.on(5), formats: v.on(6) };
            app.dialog_edit(|e, w| e.clear(&mut w.workbook, i, &ranges, what))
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
            let decimals = if v.choice(1) == 0 || v.text(6).is_empty() { None } else { Some(v.number(6)?.clamp(0., 15.) as u8) };
            app.dialog_edit(|e, w| e.fill_random(&mut w.workbook, i, &ranges, spread, decimals, seed()))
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
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let (r, _) = dialog::block_of(&h, r, (r.f0, r.c0));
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
