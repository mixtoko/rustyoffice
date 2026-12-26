//! What the ribbon does to the chosen chart without showing its dialog: it is done in it, and
//! accepted.
use super::*;
use crate::ui::ribbon::Dress;
use ooxml::chart::looks;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum OfChart {
    /// The dialog at a page, by its place in [`TABS`].
    Page(u8),
    /// The same, with the title of the axis ready to be written.
    AxisTitles,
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
    /// The list of ready-made looks, and one of them.
    Styles,
    Style(u8),
    /// The same for the colours of the data.
    Palettes,
    Palette(u8),
    /// The list of the parts there are, one of them, and what is done with the one that is chosen.
    Parts,
    Part(u16),
    FormatPart,
    RemovePart,
    LabelsOfPart,
    TrendOfPart,
    GridOfPart,
    /// The values in a table under the chart.
    Table,
    /// Asks which series it is for, if there are several and none is chosen; and that of one.
    Add(Extra),
    AddTo(Extra, u16),
}
/// What each series may have of its own, put on it or taken away.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui) enum Extra {
    Trend,
    Errors,
    Second,
}
impl Extra {
    const ALL: [(Extra, &'static str); 3] = [(Extra::Trend, "Línea de tendencia"), (Extra::Errors, "Barras de error"), (Extra::Second, "Eje secundario")];
    /// Whether each series of the chart has it, in order; nothing for those that cannot.
    fn on(self, g: &Chart) -> Vec<Option<bool>> {
        let one = g.series().count() < 2;
        let of = |q: &Group, s: &Series| match self {
            Extra::Trend => has_trends(q).then_some(!s.trends.is_empty()),
            Extra::Errors => has_trends(q).then_some(!s.errors.is_empty()),
            Extra::Second => (!one && q.solid.is_none() && !q.kind.is_round() && !matches!(q.kind, ChartKind::Radar { .. } | ChartKind::Stock | ChartKind::Surface { .. })).then_some(q.secondary),
        };
        if g.modern.is_some() {
            return vec![];
        }
        g.groups.iter().flat_map(|q| q.series.iter().map(move |s| of(q, s))).collect()
    }
}
/// If its values can go in a table under it.
fn has_table(g: &Chart) -> bool {
    g.modern.is_none() && g.groups.first().is_some_and(|q| !q.kind.is_round() && !q.kind.is_xy() && !matches!(q.kind, ChartKind::Radar { .. } | ChartKind::Surface { .. } | ChartKind::Bars { horizontal: true }))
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
        let (left, y) = self.menu_pos;
        match o {
            OfChart::Page(_) | OfChart::AxisTitles => {
                let (page, on): (u16, &[u8]) = match o {
                    OfChart::Page(1) => (1, &[RANGE, CELLS]),
                    OfChart::Page(2) => (2, &[TITLE]),
                    OfChart::Page(i) => (i as u16, &[]),
                    _ => (3, &[A_TITLE]),
                };
                self.open_chart();
                if self.dialog.is_some() {
                    self.dialog_action(Act::Choose(TAB, page));
                }
                // What it was opened for is what the keyboard writes.
                if let Some(d) = &mut self.dialog {
                    if let Some(id) = on.iter().find(|i| d.fields.contains_key(i)) {
                        d.focus_on(*id);
                    }
                }
            }
            OfChart::Kinds => {
                let Some(g) = self.chosen_chart_now() else { return };
                let now = preset::kind_of(&g);
                let fits = |i: usize| g.pivot.is_none() || ::spreadsheet::pivot_charts::suits(i);
                let v = CHARTS.iter().chain(&MODERN).enumerate().filter(|(i, _)| fits(*i)).map(|(i, s)| entry(i == now, s, OfChart::Kind(i as u8))).collect();
                self.open_menu(left, y, v);
            }
            OfChart::Elements => {
                let Some(g) = self.chosen_chart_now() else { return };
                let mut v = vec![entry(false, "Título del gráfico…", OfChart::Page(2)), entry(false, "Títulos de los ejes…", OfChart::AxisTitles), bar::rule()];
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
                if has_table(&g) {
                    v.push(entry(g.table.is_some(), "Tabla de datos", OfChart::Table));
                }
                let more: Vec<_> = Extra::ALL.into_iter().map(|(x, s)| (x, s, x.on(&g))).filter(|x| x.2.iter().any(|on| on.is_some())).collect();
                if !more.is_empty() {
                    v.push(bar::rule());
                }
                v.extend(more.into_iter().map(|(x, s, on)| entry(on.contains(&Some(true)), &format!("{}…", crate::lang::tr(s)), OfChart::Add(x))));
                self.open_menu(left, y, v);
            }
            OfChart::Table => self.do_in_chart(&[Act::Toggle(TABLE)]),
            OfChart::Add(x) => {
                let Some(g) = self.chosen_chart_now() else { return };
                let on = x.on(&g);
                let can: Vec<usize> = (0..on.len()).filter(|i| on[*i].is_some()).collect();
                let chosen = self.chosen_series().filter(|k| can.contains(k));
                if let Some(k) = chosen.or(can.first().copied().filter(|_| can.len() == 1)) {
                    return self.of_chart(OfChart::AddTo(x, k as u16));
                }
                let name = |(i, s): (usize, &Series)| if s.name.is_empty() { trf!("Serie {}", i + 1) } else { s.name.clone() };
                let names: Vec<String> = g.series().enumerate().map(name).collect();
                // The names are of the document: they are not translated.
                let v = can.into_iter().take(200).map(|i| op(format!("{}{}", if on[i] == Some(true) { "✓ " } else { bar::NO_MARK }, names[i]), "", of(OfChart::AddTo(x, i as u16)))).collect();
                self.open_menu(left, y, v);
            }
            OfChart::AddTo(x, k) => {
                let Some(had) = self.chosen_chart_now().and_then(|g| x.on(&g).get(k as usize).copied().flatten()) else { return };
                self.do_in_chart(&[
                    Act::Choose(SERIES, k),
                    match x {
                        Extra::Trend => Act::Choose(TREND, !had as u16),
                        // The standard error, which is what others put.
                        Extra::Errors => Act::Choose(ERROR, if had { 0 } else { 4 }),
                        Extra::Second => Act::Toggle(SECOND),
                    },
                ]);
            }
            OfChart::Parts => self.parts_menu(),
            OfChart::Part(i) => self.choose_listed(i as usize),
            OfChart::FormatPart => self.format_chart_part(),
            OfChart::RemovePart => _ = self.can_edit() && self.remove_part(),
            OfChart::LabelsOfPart | OfChart::TrendOfPart | OfChart::GridOfPart => self.add_to_part(o),
            OfChart::Styles | OfChart::Palettes => {
                let Some(d) = self.chart_dress() else { return };
                let styles = o == OfChart::Styles;
                let (names, on) = if styles { (&looks::STYLES[..], d.style) } else { (&looks::PALETTES[..], d.palette) };
                let v = names.iter().enumerate().map(|(i, s)| entry(on == Some(i), s, if styles { OfChart::Style(i as u8) } else { OfChart::Palette(i as u8) })).collect();
                self.open_menu(left, y, v);
            }
            OfChart::Style(i) => self.dress_chart(|g| looks::style(i as usize, &g.colors).put(g)),
            OfChart::Palette(i) => self.dress_chart(|g| looks::paint(g, &looks::palette(i as usize, &g.colors))),
            OfChart::Kind(i) => self.do_in_chart(&[Act::Choose(KIND, i as u16)]),
            OfChart::Swap if self.sheet_view().is_some() => self.do_in_chart(&[Act::Toggle(BY_ROWS)]),
            OfChart::Swap => self.do_in_chart(&[Act::Button(SWAP)]),
            OfChart::Legend(i) => self.do_in_chart(&[Act::Choose(LEGEND, i as u16)]),
            OfChart::Labels => self.do_in_chart(&[Act::Toggle(L_VALUE)]),
            OfChart::Gridlines => self.do_in_chart(&[Act::Choose(AXIS, 1), Act::Toggle(A_GRID)]),
        }
    }
    /// What the chosen chart wears.
    pub(in crate::ui) fn chart_dress(&mut self) -> Option<Dress> {
        let of = |g: &Chart| Dress { accents: g.colors.clone(), style: (0..looks::STYLES.len()).find(|i| looks::style(*i, &g.colors).is_on(g)), palette: looks::palette_of(g) };
        if let Some(v) = self.sheet_view() {
            let h = v.sheet()?;
            return Some(of(h.chart(h.only_chart(v.selected?)?)?));
        }
        let place = self.chart_place()?;
        self.chart_of(place).as_ref().map(of)
    }
    /// Changes how the chosen chart looks, in one step.
    fn dress_chart(&mut self, f: impl FnOnce(&mut Chart)) {
        let place = self.picked_chart();
        self.change_chart(place, f);
    }
    /// The same with a chart that is there.
    pub(in crate::ui) fn change_chart(&mut self, place: Option<Place>, f: impl FnOnce(&mut Chart)) {
        if !self.can_edit() {
            return;
        }
        if self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| h.forbids(::spreadsheet::protection::Permission::Objects)) {
            return self.warn("La hoja está protegida");
        }
        let Some((place, was)) = place.and_then(|p| Some((p, self.chart_of(p)?))) else { return self.warn("Elige antes un gráfico pulsando en él") };
        let mut g = was.clone();
        f(&mut g);
        if g != was {
            self.put_chart(place, &g, None);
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
