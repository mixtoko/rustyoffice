//! Dialogs of the data tools: advanced filter, errors, and the ones that compute something.
use super::form::{Form, Item, Values};
use super::data::data_range;
use super::*;
use ::spreadsheet::filter_more::Destination;
use ::spreadsheet::Range;

/// What each error means, by its name in English.
fn meaning(error: u8) -> &'static str {
    match error {
        0 => "Dos rangos no tienen ninguna celda en común.",
        1 => "Se divide entre cero o entre una celda vacía.",
        2 => "Un dato no es del tipo que espera la fórmula, como un texto donde va un número.",
        3 => "La fórmula lee una celda que se eliminó.",
        4 => "Hay un nombre o una función que no existe.",
        5 => "Un número no vale para esa función, o el resultado es demasiado grande.",
        6 => "No se ha encontrado el valor buscado.",
        7 => "El resultado no cabe: hay algo escrito en las celdas que necesita.",
        _ => "La fórmula no se puede calcular.",
    }
}

impl App {
    pub(in super::super) fn open_advanced_filter(&mut self) {
        let Some((_, r, cell)) = self.active() else { return };
        let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
        let r = match &h.filter {
            // A selected title row is not the data.
            Some(g) if r.f0 == r.f1 => g.range,
            _ if r.f0 == r.f1 => data_range(&h, Range::single(cell.0, cell.1), cell),
            _ => data_range(&h, r, cell),
        };
        let items = vec![
            Item::Text(1, "Datos, con sus títulos", 200., ""),
            Item::Text(2, "Celdas con los criterios", 200., ""),
            Item::Note("Los criterios llevan los mismos títulos encima. Los de una fila se cumplen a la vez; los de filas distintas, unos u otros."),
            Item::Check(3, "Copiar el resultado a otro sitio", false),
            Item::Text(4, "Primera celda de la copia", 200., ""),
            Item::Check(5, "Quitar las filas repetidas", false),
        ];
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let data = v.range(app, 1)?;
            let criteria = v.maybe_range(app, 2)?;
            let to = if v.on(3) {
                let c = v.range(app, 4)?;
                Destination::Copy(c.0, c.1.f0, c.1.c0)
            } else {
                Destination::InPlace
            };
            let unique = v.on(5);
            if criteria.is_none() && !unique {
                return Err("Indica las celdas con los criterios".into());
            }
            let cells = app.cells_in(&[data.1]);
            app.dialog_apart(cells, move |e, l| e.advanced_filter(l, data.0, data.1, criteria, to, unique), |app, n| app.notify(if n == 1 { "1 fila cumple los criterios".into() } else { trf!("{} filas cumplen los criterios", n) })).map(drop)
        };
        let mut f = Form::new("Filtro avanzado", items, Box::new(apply));
        f.labels = 190.;
        f.cells = &[(1, Points::Range), (2, Points::Range), (4, Points::Cell)];
        f.width = 500.;
        f.visible = |v, id| id != 4 || v.on(3);
        self.open_form(f, vec![(2, String::new()), (1, ::spreadsheet::r1c1::cells(r)), (4, String::new())]);
    }
    /// The errors of the sheet, to visit them.
    pub(in super::super) fn open_errors(&mut self) {
        let Some((i, ..)) = self.active() else { return };
        let Some(v) = self.sheet_view() else { return };
        let faults = v.workbook.faults(i, 500);
        if faults.is_empty() {
            return self.notify("No hay errores en esta hoja");
        }
        let h = v.workbook.sheets[i].clone();
        let rows: Vec<String> = faults
            .iter()
            .map(|x| {
                let (f, c) = x.cell;
                let formula = h.formula(f, c).map(|t| ::spreadsheet::r1c1::shown(format!("={}", v.workbook.books.local(&t)), (f, c))).unwrap_or_default();
                let sign = if x.origin { "● " } else { "" };
                format!("{sign}{}   {}   {}", ::spreadsheet::r1c1::name(Range::single(f, c)), v.workbook.visible(&h, f, c), formula.chars().take(70).collect::<String>())
            })
            .collect();
        let first = faults[0].clone();
        let items = vec![
            Item::Note("Los que llevan ● empiezan en su propia celda; los demás los heredan de otra."),
            Item::List(1, 9, rows, 0),
            Item::Note(meaning(first.error)),
            Item::Buttons(vec![(2, "Rastrear el error"), (3, "Quitar las flechas")]),
        ];
        let go = |app: &mut App, p: (u32, u32)| {
            if let Some(v) = app.sheet_view() {
                v.go_to_cell(p.0, p.1);
            }
        };
        let mut f = Form::new("Errores de la hoja", items, Box::new(|_, _| Ok(())));
        f.button = None;
        f.width = 560.;
        f.press = Box::new(move |app, _, items, id| {
            let k = items.iter().find_map(|x| if let Item::List(1, _, _, k) = x { Some(*k) } else { None }).unwrap_or(0);
            let x = &faults[k.min(faults.len() - 1)];
            match id {
                1 => {
                    items[2] = Item::Note(meaning(x.error));
                    go(app, x.cell);
                }
                2 => {
                    go(app, x.cell);
                    app.trace_error();
                }
                _ => app.clear_traces(),
            }
            Ok(())
        });
        self.open_form(f, vec![]);
        go(self, first.cell);
    }
}
