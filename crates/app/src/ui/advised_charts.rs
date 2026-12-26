//! Insert > Recommended charts: a few that suit the data, to choose by how they look.
use super::*;
use crate::ui::dialog::{Act, Content, Control, Dialog};
use ::spreadsheet::chart_advice::{Advice, WIDTH};
use ::spreadsheet::Range;

const CHART: u8 = 1;

struct Advised {
    /// The data in the sheet, or the pivot table in its place.
    of: Result<Vec<Range>, usize>,
    sheet: usize,
    charts: Vec<Advice>,
    at: usize,
}
fn name(a: &Advice) -> String {
    match a.adds.as_ref().map(|x| (&x.1, &x.2[..])) {
        Some((v, [f])) => crate::lang::own(&trf!("{} por {}", v, f)),
        Some((v, [f, g, ..])) => crate::lang::own(&trf!("{} por {} y {}", v, f, g)),
        _ => crate::lang::tr(a.name).to_string(),
    }
}
impl Content for Advised {
    fn title(&self) -> String {
        "Gráficos recomendados".into()
    }
    fn width(&self) -> f32 {
        660.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Insertar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let options = self.charts.iter().map(name).collect();
        vec![vec![Control::List { id: CHART, width: 220., rows: 11, options, selected: self.at }, Control::Chart(Box::new(self.charts[self.at].chart.clone()), 400., 246., WIDTH)]]
    }
    fn touch(&mut self, _: &mut App, _: &mut Dialog, a: Act) {
        if let Act::Choose(CHART, i) = a {
            self.at = (i as usize).min(self.charts.len() - 1);
        }
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        let (i, a) = (self.sheet, &self.charts[self.at]);
        let (i, k) = app.dialog_edit(|e, v| match &self.of {
            Ok(r) => e.insert_advised(&mut v.workbook, i, r, a),
            Err(k) => e.insert_advised_pivot(&mut v.workbook, i, *k, a).map(|k| (i, k)),
        })?;
        if let Some(v) = app.sheet_view() {
            if v.idx != i {
                v.go_to_sheet(i);
            }
            v.reveal_object(k);
            v.selected = Some(k);
        }
        Ok(())
    }
}

impl App {
    pub(super) fn open_advised_charts(&mut self) {
        if !self.can_edit() || !self.confirm_cell(0, 0) {
            return;
        }
        let Some((sheet, r, (f, c))) = self.active() else { return };
        let pivot = self.on_pivot();
        let of = match pivot {
            Some(k) => Err(k),
            None => {
                let Some(h) = self.sheet_view().and_then(|v| v.sheet()) else { return };
                // With a single cell, all the data around it.
                Ok(match self.ranges() {
                    v if v.len() > 1 => v,
                    _ if (r.f0, r.c0) == (r.f1, r.c1) => vec![super::sheet::whole_block(&h, f, c)],
                    _ => vec![r],
                })
            }
        };
        let charts = self.edit(|e, v| match &of {
            Ok(r) => v.workbook.advised_charts(sheet, r),
            Err(k) => e.advised_pivot_charts(&v.workbook, sheet, *k),
        });
        let Some(charts) = charts.filter(|v| !v.is_empty()) else { return };
        self.open_dialog(Box::new(Advised { of, sheet, charts, at: 0 }), vec![], CHART);
    }
}

#[cfg(test)]
#[path = "advised_charts_tests.rs"]
mod tests;
