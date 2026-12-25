//! What the ribbon does to the chosen chart without showing its dialog: it is done in it, and
//! accepted.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum OfChart {
    /// The dialog at a page, by its place in [`TABS`].
    Page(u8),
    /// The list of kinds, and one of them.
    Kinds,
    Kind(u8),
    /// Rows for columns.
    Swap,
    /// The list of what a chart may have, and each one of them.
    Elements,
    Legend(u8),
    Labels,
    Gridlines,
}
const fn of(o: OfChart) -> Action {
    Action::Ribbon(crate::ui::ribbon::Op::Chart(o))
}

impl App {
    fn chosen_chart_now(&mut self) -> Option<Chart> {
        if let Some(v) = self.sheet_view() {
            let h = v.sheet()?;
            let g = h.chart(h.only_chart(v.selected?)?)?.as_ref().clone();
            return Some(g);
        }
        let place = self.chart_place()?;
        self.chart_of(place)
    }
    pub(in crate::ui) fn of_chart(&mut self, o: OfChart) {
        let entry = |on: bool, s: &str, o: OfChart| op(format!("{}{}", if on { "✓ " } else { bar::NO_MARK }, crate::lang::tr(s)), "", of(o));
        let (x, y) = self.menu_pos;
        match o {
            OfChart::Page(i) => {
                self.open_chart();
                if self.dialog.is_some() {
                    self.dialog_action(Act::Choose(TAB, i as u16));
                }
            }
            OfChart::Kinds => {
                let Some(g) = self.chosen_chart_now() else { return };
                let now = preset::kind_of(&g);
                let fits = |i: usize| g.pivot.is_none() || ::spreadsheet::pivot_charts::suits(i);
                let v = CHARTS.iter().chain(&MODERN).enumerate().filter(|(i, _)| fits(*i)).map(|(i, s)| entry(i == now, s, OfChart::Kind(i as u8))).collect();
                self.open_menu(x, y, v);
            }
            OfChart::Elements => {
                let Some(g) = self.chosen_chart_now() else { return };
                let mut v = vec![entry(false, "Título del gráfico…", OfChart::Page(2)), entry(false, "Títulos de los ejes…", OfChart::Page(3)), bar::rule()];
                v.extend(LEGENDS.iter().enumerate().map(|(i, l)| {
                    let s = if l.1.is_none() { crate::lang::tr(l.0).to_string() } else { format!("{}: {}", crate::lang::tr("Leyenda"), crate::lang::tr(l.0).to_lowercase()) };
                    entry(g.legend == l.1, &s, OfChart::Legend(i as u8))
                }));
                v.push(bar::rule());
                if !matches!(g.groups.first().map(|q| q.kind), Some(ChartKind::Surface { .. })) {
                    v.push(entry(g.series().any(|s| s.labels.value), "Valores en los puntos", OfChart::Labels));
                }
                if !g.groups.first().is_some_and(|q| q.kind.is_round()) {
                    v.push(entry(g.y.grid, "Líneas de la cuadrícula", OfChart::Gridlines));
                }
                self.open_menu(x, y, v);
            }
            OfChart::Kind(i) => self.do_in_chart(&[Act::Choose(KIND, i as u16)]),
            OfChart::Swap if self.sheet_view().is_some() => self.do_in_chart(&[Act::Toggle(BY_ROWS)]),
            OfChart::Swap => self.do_in_chart(&[Act::Button(SWAP)]),
            OfChart::Legend(i) => self.do_in_chart(&[Act::Choose(LEGEND, i as u16)]),
            OfChart::Labels => self.do_in_chart(&[Act::Toggle(L_VALUE)]),
            OfChart::Gridlines => self.do_in_chart(&[Act::Choose(AXIS, 1), Act::Toggle(A_GRID)]),
        }
    }
    fn do_in_chart(&mut self, acts: &[Act]) {
        self.open_chart();
        for a in acts.iter().chain(&[Act::Accept]) {
            if self.dialog.is_none() {
                return;
            }
            self.dialog_action(*a);
            if let Some(e) = self.dialog.as_mut().and_then(|d| d.note.take()) {
                self.dialog_action(Act::Cancel);
                return self.notify(e);
            }
        }
    }
}
