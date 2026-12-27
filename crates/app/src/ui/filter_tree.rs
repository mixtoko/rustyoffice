//! What the list of a filter panel shows: the values, the dates by years, months and days, and the
//! quick filters.
use super::filter::Panel;
use super::*;
use ::spreadsheet::filter::Criterion;
use ::spreadsheet::filter_dates::{chosen, DateGroup, Dynamic, Parts};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DateOp {
    /// Shows or hides all the dates of a year, a month or a day.
    Mark(DateGroup),
    /// Opens or closes it.
    Fold(DateGroup),
    /// The quick filters instead of the values, or back.
    Quick(bool),
    Pick(Dynamic),
    /// Opens the standard filter with that condition of its list, ready to type the value.
    Ask(u8),
    /// All of the column is shown again.
    Clear,
}

/// The quick filters for the columns with dates, in order. The first months and quarters of any year
/// go behind.
const OF_DATES: [(&str, Dynamic); 16] = [
    ("Hoy", Dynamic::Today),
    ("Ayer", Dynamic::Yesterday),
    ("Mañana", Dynamic::Tomorrow),
    ("Esta semana", Dynamic::ThisWeek),
    ("La semana pasada", Dynamic::LastWeek),
    ("La semana que viene", Dynamic::NextWeek),
    ("Este mes", Dynamic::ThisMonth),
    ("El mes pasado", Dynamic::LastMonth),
    ("El mes que viene", Dynamic::NextMonth),
    ("Este trimestre", Dynamic::ThisQuarter),
    ("El trimestre pasado", Dynamic::LastQuarter),
    ("El trimestre que viene", Dynamic::NextQuarter),
    ("Este año", Dynamic::ThisYear),
    ("El año pasado", Dynamic::LastYear),
    ("El año que viene", Dynamic::NextYear),
    ("Desde principio de año", Dynamic::YearToDate),
];
const OF_NUMBERS: [(&str, Dynamic); 2] = [("Por encima de la media", Dynamic::AboveAverage), ("Por debajo de la media", Dynamic::BelowAverage)];

/// What asks for a value: its name, and its place in the conditions of the standard filter.
const ASK_TEXTS: [(&str, u8); 6] = [("Es igual a…", 0), ("No es igual a…", 1), ("Empieza por…", 6), ("Termina en…", 8), ("Contiene…", 10), ("No contiene…", 11)];
const ASK_NUMBERS: [(&str, u8); 7] = [("Es igual a…", 0), ("No es igual a…", 1), ("Mayor que…", 2), ("Mayor o igual que…", 3), ("Menor que…", 4), ("Menor o igual que…", 5), ("Los mayores…", 14)];
const ASK_DATES: [(&str, u8); 3] = [("Es igual a…", 0), ("Antes de…", 4), ("Después de…", 2)];

/// What is in the column, which decides the quick filters offered.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Of {
    Texts,
    Numbers,
    Dates,
}
/// One line of the list.
pub(super) struct Line {
    pub text: String,
    /// How far in it is.
    pub depth: u8,
    /// The box: `None` if only some of what is in it is shown.
    pub on: Option<bool>,
    pub action: Action,
    /// What opens and closes it, and whether it is open.
    pub fold: Option<(Action, bool)>,
}

pub(super) fn month(m: u16) -> String {
    ooxml::regional::current().month_name((m as usize).max(1) - 1, false).to_string()
}
fn time(p: &Parts) -> String {
    if p[5] == 0 { format!("{}:{:02}", p[3], p[4]) } else { format!("{}:{:02}:{:02}", p[3], p[4], p[5]) }
}
/// Whether a date is what is searched: as it is written in figures, or with the name of its month.
fn found(p: &Parts, q: &str) -> bool {
    let name = month(p[1]).to_lowercase();
    let [y, m, d, ..] = p;
    let forms = [format!("{d} {name} {y}"), format!("{d}/{m}/{y}"), format!("{y}-{m:02}-{d:02}"), format!("{d:02}/{m:02}/{y}"), time(p)];
    forms.iter().any(|s| s.contains(q))
}

impl Panel {
    /// The options that match the search.
    pub(super) fn list(&self) -> Vec<usize> {
        let q = self.field.text.trim().to_lowercase();
        let on = |o: &::spreadsheet::filter::Choice| q.is_empty() || o.date.as_ref().map_or_else(|| o.text.to_lowercase().contains(&q), |p| found(p, &q));
        self.options.iter().enumerate().filter(|(_, o)| on(o)).map(|(i, _)| i).collect()
    }
    /// The quick filters, in place of the values.
    fn quick_lines(&self) -> Vec<Line> {
        let line = |text: String, k: Dynamic| Line { text, depth: 0, on: Some(self.now == Some(k)), action: Action::FilterDates(DateOp::Pick(k)), fold: None };
        let own = |v: &[(&str, Dynamic)]| v.iter().map(|(s, k)| line(crate::lang::tr(s).to_string(), *k)).collect::<Vec<_>>();
        let ask: &[(&str, u8)] = match self.of {
            Of::Texts => &ASK_TEXTS,
            Of::Numbers => &ASK_NUMBERS,
            Of::Dates => &ASK_DATES,
        };
        let mut v: Vec<Line> = ask.iter().map(|(s, k)| Line { text: crate::lang::tr(s).to_string(), depth: 0, on: Some(false), action: Action::FilterDates(DateOp::Ask(*k)), fold: None }).collect();
        v.extend(match self.of {
            Of::Texts => vec![],
            Of::Numbers => own(&OF_NUMBERS),
            Of::Dates => own(&OF_DATES),
        });
        if self.of == Of::Dates {
            v.extend((1..=4).map(|n| line(trf!("Trimestre {} de cualquier año", n), Dynamic::Quarter(n))));
            v.extend((1..=12).map(|n| line(trf!("{} de cualquier año", month(n)), Dynamic::Month(n as u8))));
        }
        let q = self.field.text.trim().to_lowercase();
        v.retain(|x| x.text.to_lowercase().contains(&q));
        v
    }
    /// The lines there are now.
    pub(super) fn lines(&self) -> Vec<Line> {
        if self.quick {
            return self.quick_lines();
        }
        let list = self.list();
        let searching = !self.field.text.trim().is_empty();
        let mut v = vec![Line {
            text: crate::lang::tr(if searching { "(Todo lo encontrado)" } else { "(Todos)" }).to_string(),
            depth: 0,
            on: Some(!list.is_empty() && list.iter().all(|i| self.options[*i].visible)),
            action: Action::FilterMark(None),
            fold: None,
        }];
        let n = list.iter().take_while(|i| self.options[**i].date.is_some()).count();
        let dates: Vec<(Parts, usize)> = list[..n].iter().filter_map(|i| Some((self.options[*i].date?, *i))).collect();
        // The last year first, and inside it from January on.
        for year in dates.chunk_by(|a, b| a.0[0] == b.0[0]).rev() {
            self.branch(&mut v, year, 1, searching);
        }
        v.extend(list[n..].iter().map(|i| {
            let x = &self.options[*i];
            let text = if x.text.is_empty() { crate::lang::tr("(Vacías)").into() } else { x.text.replace('\n', " ") };
            Line { text, depth: 0, on: Some(x.visible), action: Action::FilterMark(Some(*i)), fold: None }
        }));
        v
    }
    /// The dates of a year (`level` 1), of a month or of a day.
    fn branch(&self, v: &mut Vec<Line>, dates: &[(Parts, usize)], level: usize, searching: bool) {
        let Some((p, _)) = dates.first() else { return };
        let g = DateGroup::of(*p, level);
        let shown = dates.iter().filter(|x| self.options[x.1].visible).count();
        let has_inside = level < 3 || dates.iter().any(|x| x.0[3..] != [0, 0, 0]);
        // While searching, all that is found is seen, but for the hours.
        let open = has_inside && (searching && level < 3) != self.folded.contains(&g);
        let text = match level {
            1 => p[0].to_string(),
            2 => month(p[1]),
            _ => p[2].to_string(),
        };
        v.push(Line {
            text,
            depth: level as u8 - 1,
            on: if shown == 0 { Some(false) } else if shown == dates.len() { Some(true) } else { None },
            action: Action::FilterDates(DateOp::Mark(g)),
            fold: has_inside.then_some((Action::FilterDates(DateOp::Fold(g)), open)),
        });
        if !open {
            return;
        }
        if level == 3 {
            v.extend(dates.iter().map(|(p, i)| Line { text: time(p), depth: 3, on: Some(self.options[*i].visible), action: Action::FilterMark(Some(*i)), fold: None }));
            return;
        }
        for part in dates.chunk_by(|a, b| a.0[level] == b.0[level]) {
            self.branch(v, part, level + 1, searching);
        }
    }
    /// Where a list opens: with a single year, with its months seen.
    pub(super) fn first_folds(&self) -> HashSet<DateGroup> {
        let mut years = self.options.iter().filter_map(|o| o.date).map(|p| DateGroup::of(p, 1)).collect::<Vec<_>>();
        years.dedup();
        if years.len() == 1 { years.into_iter().collect() } else { HashSet::new() }
    }
    fn mark_group(&mut self, g: DateGroup) {
        let v: Vec<usize> = self.list().into_iter().filter(|i| self.options[*i].date.is_some_and(|p| g.has(p))).collect();
        let on = !v.iter().all(|i| self.options[*i].visible);
        v.iter().for_each(|i| self.options[*i].visible = on);
    }
    /// The criterion for the values chosen, if there are dates among them.
    pub(super) fn dates_criterion(&self, show: &[bool]) -> Option<Criterion> {
        (self.of == Of::Dates).then(|| chosen(self.options.iter().zip(show.iter().copied())))
    }
}

impl App {
    pub(super) fn filter_date_op(&mut self, o: DateOp) {
        let Some(p) = &mut self.filter else { return };
        match o {
            DateOp::Mark(g) => p.mark_group(g),
            DateOp::Fold(g) => {
                if !p.folded.remove(&g) {
                    p.folded.insert(g);
                }
            }
            DateOp::Quick(on) => {
                p.quick = on;
                p.from = 0;
                p.field = TextField::new("");
            }
            DateOp::Clear => self.filter_with(None),
            DateOp::Ask(k) => {
                let col = p.table.map_or(p.col, |t| calc_tables::tag(t, p.col));
                self.filter = None;
                self.open_standard_filter_with(col, Some(k as usize));
            }
            DateOp::Pick(k) => {
                // The one there was goes away.
                let k = (p.now != Some(k)).then_some(Criterion::Dynamic { kind: k, limits: (None, None) });
                self.filter_with(k);
            }
        }
    }
    /// Closes the panel and filters its column by `k`, or shows all of it.
    pub(super) fn filter_with(&mut self, k: Option<Criterion>) {
        let here = self.tabs.get(self.current).map(|p| p.id);
        let Some(p) = self.filter.take().filter(|p| Some(p.tab) == here) else { return };
        self.edit(|e, w| match p.table {
            Some(t) => e.filter_table(&mut w.workbook, p.sheet, t, p.col, k),
            None => e.filter_by(&mut w.workbook, p.sheet, p.col, k, None),
        });
    }
}

#[cfg(test)]
#[path = "filter_tree_tests.rs"]
mod tests;
