//! Less used tools of the sheets: the formula bar on or off, the usual width of the columns, what the workbook
//! has, and a sheet for each value of the filter of a pivot table.
use super::dialog::form::{Form, Item, Values};
use super::dialog::{Content, Control, Dialog};
use super::*;
use ::spreadsheet::census::Census;
use ::spreadsheet::pivot;

const KEY: &str = "barra_de_formulas";

impl App {
    pub(super) fn has_formula_bar(&self) -> bool {
        self.calc.formula_bar.get().unwrap_or_else(|| {
            let on = crate::settings::current().value(KEY) != Some("no");
            self.calc.formula_bar.set(Some(on));
            on
        })
    }
    /// What it takes. Without it, it comes back while something is typed in it.
    pub(super) fn formula_height(&self) -> f32 {
        if !matches!(self.view(), Some(View::Sheet(_))) {
            return 0.;
        }
        let typing = || self.data.bbox.is_some() || self.tabs.get(self.current).and_then(|p| p.cell.as_ref()).is_some_and(|c| c.help.bar);
        if self.has_formula_bar() || typing() { FORMULA_HEIGHT } else { 0. }
    }
    pub(super) fn toggle_formula_bar(&mut self) {
        let on = !self.has_formula_bar();
        self.calc.formula_bar.set(Some(on));
        // The settings are of the whole process: a test would change them for the others.
        if !cfg!(test) {
            let _ = crate::settings::change(|a| a.set(KEY, if on { "si" } else { "no" }));
        }
    }
    pub(super) fn open_census(&mut self) {
        let Some(View::Sheet(v)) = self.view() else { return };
        let Some(h) = v.sheet() else { return };
        let c = Counts { sheets: v.workbook.sheets.len(), here: Census::of(&h), all: Census::whole(&v.workbook) };
        self.open_dialog(Box::new(c), vec![], 1);
    }
    pub(super) fn open_filter_pages(&mut self) {
        let Some((h, k)) = self.pivot_here() else { return self.notify("Pon el cursor en una tabla dinámica") };
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((d, names)) = self.edit(|e, v| {
            let d = e.read_pivot(&v.workbook, h, k)?;
            let all = pivot::shown_fields(&v.workbook, &d);
            let names = d.filters.iter().filter_map(|f| all.get(*f).cloned()).collect::<Vec<_>>();
            Ok((d, names))
        }) else {
            return;
        };
        if d.filters.is_empty() {
            return self.notify("La tabla dinámica no tiene ningún campo en Filtros");
        }
        let form = Form::new(
            "Páginas de filtro de informe",
            vec![Item::Note("Se hace una hoja con la tabla para cada valor de este filtro."), Item::List(1, names.len().clamp(3, 8), names, 0)],
            Box::new(move |app: &mut App, v: &Values| {
                let Some(field) = d.filters.get(v.choice(1)).copied() else { return Ok(()) };
                let pages = app.sheet_view().map_or(0, |v| pivot::items(&v.workbook, &d, field).len().min(pivot::MOST_PAGES));
                let cells = d.origin.cells().saturating_mul(pages as u64);
                app.dialog_apart(cells, move |e, l| e.filter_pages(l, h, k, field), |app, (first, made, left)| {
                    if let Some(v) = app.sheet_view() {
                        v.go_to_sheet(first);
                    }
                    app.notify(if left > 0 { trf!("Se han hecho {} hojas: faltan {} valores, que ya no caben", made, left) } else { trf!("Se han hecho {} hojas", made) });
                })
                .map(|_| ())
            }),
        );
        self.open_dialog(Box::new(form), vec![], 1);
    }
}

struct Counts {
    sheets: usize,
    here: Census,
    all: Census,
}
impl Content for Counts {
    fn title(&self) -> String {
        "Estadísticas del libro".into()
    }
    fn width(&self) -> f32 {
        440.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        use crate::lang::tr;
        let number = |n: usize| crate::word_view::more::thousands(n.min(u32::MAX as usize) as u32);
        let line = |name: &str, here: String, all: String| {
            let cell = |w: f32, s: String| Control::Column(w, vec![vec![Control::Label(s)]]);
            vec![cell(200., tr(name).to_string()), cell(100., here), cell(100., all)]
        };
        let (h, a) = (&self.here, &self.all);
        let mut v = vec![line("", tr("Esta hoja").to_string(), tr("Todo el libro").to_string()), line("Hojas", String::new(), number(self.sheets))];
        for (name, here, all) in [
            ("Celdas con datos", h.cells, a.cells),
            ("Fórmulas", h.formulas, a.formulas),
            ("Tablas", h.tables, a.tables),
            ("Tablas dinámicas", h.pivots, a.pivots),
            ("Gráficos", h.charts, a.charts),
            ("Imágenes", h.pictures, a.pictures),
            ("Otros objetos", h.others, a.others),
            ("Comentarios", h.comments, a.comments),
            ("Enlaces", h.links, a.links),
        ] {
            v.push(line(name, number(here), number(all)));
        }
        v
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
#[path = "calc_view_tests.rs"]
mod tests;
