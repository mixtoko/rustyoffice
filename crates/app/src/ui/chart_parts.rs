//! A part of the chosen chart, in the four programs: a click chooses the chart and another one its
//! series, its axis, its legend… What each thing is comes from `render::charts::pick`, that is only
//! asked when there is a part to look for.
use super::dialog::{ChartPlace, OfChart};
use super::*;
use ooxml::chart::{Chart, Labels, Trend, TrendKind};
use render::charts::pick::{self, Marked, Part, Parts};
use render::charts::Which;

/// How far from a line the mouse still is on it.
const SLACK: f32 = 4.;
/// Parts that are listed in a menu.
const MOST_LISTED: usize = 200;

/// What a chart was drawn for: the tab, the state of its document and its size.
type Key = (u64, ChartPlace, u64, [f32; 3]);

pub(super) struct Picked {
    tab: u64,
    place: ChartPlace,
    /// As it is drawn, without what is hidden in the sheet.
    part: Part,
    seen: Option<(Key, Parts, Option<(Part, Marked)>)>,
}

impl Picked {
    fn parts(&self) -> Option<&Parts> {
        self.seen.as_ref().map(|s| &s.1)
    }
}

const fn order(o: OfChart) -> Action {
    Action::Ribbon(ribbon::Op::Chart(o))
}

impl App {
    /// The chart that is chosen, alone.
    pub(super) fn picked_chart(&mut self) -> Option<ChartPlace> {
        match self.view()? {
            View::Sheet(v) => {
                let at = v.sheet()?.only_chart(v.selected?)?;
                Some(ChartPlace::Sheet { sheet: v.idx, object: at.object, member: at.member })
            }
            _ => self.chart_place(),
        }
    }
    /// The chosen chart that is there, or that of a chosen group.
    fn chosen_chart_at(&mut self, x: f32, y: f32) -> Option<ChartPlace> {
        let sx = self.sheet_x(x, y);
        if !self.is_chosen_at(sx, y) {
            return None;
        }
        if let Some(View::Sheet(v)) = self.view() {
            let at = v.chart_at(sx, y).filter(|_| v.picks().len() == 1)?;
            return Some(ChartPlace::Sheet { sheet: v.idx, object: at.object, member: at.member });
        }
        self.chart_place()
    }
    /// The series that is chosen inside the chart, or that of what is chosen.
    pub(super) fn chosen_series(&mut self) -> Option<usize> {
        match self.part_now()?.1 {
            Part::Series(s) | Part::Point(s, _) | Part::Labels(s) | Part::Label(s, _) | Part::Trend(s) | Part::Errors(s) => Some(s),
            _ => None,
        }
    }
    /// The part that is chosen, if its chart still is.
    fn part_now(&mut self) -> Option<(ChartPlace, Part)> {
        let (tab, place, part) = self.chart_part.as_ref().map(|p| (p.tab, p.place, p.part))?;
        let same = self.tabs.get(self.current).is_some_and(|t| t.id == tab) && match (place, self.view()) {
            (ChartPlace::Sheet { sheet, object, .. }, Some(View::Sheet(v))) => v.idx == sheet && v.selected == Some(object) && v.picks().len() == 1 && !v.is_paged(),
            (_, Some(View::Sheet(_)) | None) => false,
            _ => self.chart_place() == Some(place),
        };
        if !same {
            self.chart_part = None;
        }
        same.then_some((place, part))
    }
    fn state_of_document(&self) -> u64 {
        let p = self.tabs.get(self.current);
        match p.map(|p| &p.view) {
            Some(View::Sheet(_)) => p.and_then(|p| p.editor.as_ref()).map_or(0, |e| e.version()),
            Some(View::Word(v)) => v.with_editor(|e| e.version()).unwrap_or(0),
            Some(View::Slides(v)) => v.editor.as_ref().map_or(0, |e| e.current_version()),
            _ => 0,
        }
    }
    /// The parts of that chart where it is now, with the corner of the chart in the window. Those of the last one are kept.
    fn parts_seen(&mut self, place: ChartPlace) -> Option<Rect> {
        let (b, unit) = self.chart_on_screen(place)?;
        let tab = self.tabs.get(self.current)?.id;
        let key = (tab, place, self.state_of_document(), [b[2], b[3], unit]);
        if self.chart_part.as_ref().and_then(|p| p.seen.as_ref()).is_some_and(|s| s.0 == key) {
            return Some(b);
        }
        let g = self.chart_of(place)?;
        let drawn = self.sheet_view().map(|v| v.workbook.drawn_chart(&g, v.idx));
        let room = self.title_room(place, &g);
        let parts = pick::parts(drawn.as_ref().unwrap_or(&g), (b[2], b[3]), unit, room, &mut self.fonts);
        match &mut self.chart_part {
            Some(p) if (p.tab, p.place) == (tab, place) => p.seen = Some((key, parts, None)),
            p => *p = Some(Picked { tab, place, part: Part::Area, seen: Some((key, parts, None)) }),
        }
        Some(b)
    }
    /// What is there, and what was chosen in that chart before looking.
    fn part_at(&mut self, place: ChartPlace, x: f32, y: f32) -> Option<(Part, Option<Part>)> {
        let before = self.part_now().filter(|p| p.0 == place).map(|p| p.1);
        let b = self.parts_seen(place);
        let found = b.and_then(|b| self.chart_part.as_ref()?.parts()?.at(x - b[0], y - b[1], SLACK));
        if before.is_none() {
            // Looking does not choose.
            self.chart_part = None;
        }
        Some((found?, before))
    }
    fn choose_part(&mut self, place: ChartPlace, part: Part) {
        let Some(tab) = self.tabs.get(self.current).map(|t| t.id) else { return };
        match &mut self.chart_part {
            Some(p) if (p.tab, p.place) == (tab, place) => p.part = part,
            p => *p = Some(Picked { tab, place, part, seen: None }),
        }
    }
    /// The first click on a series, or on its labels, is for all of them; another one, for that one alone.
    fn pick_there(&mut self, place: ChartPlace, x: f32, y: f32) {
        let Some((part, before)) = self.part_at(place, x, y) else { return self.chart_part = None };
        let alone = before.is_some_and(|b| b.whole() == part.whole());
        self.choose_part(place, if alone { part } else { part.whole() });
    }

    // ---------- Mouse ----------

    /// A press on a chart that was already chosen may choose a part of it, if nothing is dragged.
    pub(super) fn chart_part_press(&mut self, a: Option<Action>, x: f32, y: f32, m: Mods, times: u32) {
        self.chart_pressed = None;
        if a.is_some() || times != 1 || m.ctrl || m.shift || m.alt || self.covered() || !inside(self.content, x, y) {
            return;
        }
        self.chart_pressed = self.chosen_chart_at(x, y).map(|p| (p, x, y));
    }
    pub(super) fn chart_part_release(&mut self, x: f32, y: f32) {
        let Some((place, px, py)) = self.chart_pressed.take() else { return };
        if (x - px).abs().max((y - py).abs()) < SLACK {
            self.pick_there(place, px, py);
        }
    }
    /// After the menu of a chart has been opened there: first of all, what can be done with the part under the mouse.
    pub(super) fn chart_part_menu(&mut self, x: f32, y: f32) {
        let Some(place) = self.menu.is_some().then(|| self.chosen_chart_at(x, y)).flatten() else { return };
        if !self.can_edit() {
            return;
        }
        self.pick_there(place, x, y);
        let mut v = self.part_entries();
        if v.is_empty() {
            return;
        }
        let removes = v.iter().any(|c| c.order == Some(order(OfChart::RemovePart)));
        if let Some(bar::List::Options(o)) = self.menu.as_mut().map(|m| &mut m.what) {
            // The key is for the part now.
            o.iter_mut().filter(|c| removes && c.shortcut == "Supr").for_each(|c| c.shortcut = "");
            v.push(rule());
            o.splice(0..0, v);
        }
    }
    /// Opens the dialog of a chart on what is there.
    pub(super) fn format_there(&mut self, place: ChartPlace, x: f32, y: f32) -> bool {
        let Some((part, before)) = self.part_at(place, x, y) else { return false };
        let part = if before.is_some_and(|b| b == part) { part } else { part.whole() };
        self.choose_part(place, part);
        self.format_chart_part();
        true
    }

    // ---------- What is done with it ----------

    /// The chart that is chosen or has something chosen in it, as it is, and its part by its place in it.
    fn part_and_chart(&mut self) -> Option<(ChartPlace, Part, Chart)> {
        let (place, part) = match self.part_now() {
            Some(p) => p,
            None => (self.picked_chart()?, Part::Area),
        };
        let g = self.chart_of(place)?;
        let gone = self.sheet_view().map(|v| v.workbook.hidden_points(&g, v.idx)).unwrap_or_default();
        let at = |s: usize, i: usize| ::spreadsheet::chart_visible::before(&gone, (s, i));
        let part = match part {
            Part::Series(s) => Part::Series(at(s, 0).0),
            Part::Point(s, i) => { let (s, i) = at(s, i); Part::Point(s, i) }
            Part::Labels(s) => Part::Labels(at(s, 0).0),
            Part::Label(s, i) => { let (s, i) = at(s, i); Part::Label(s, i) }
            Part::Trend(s) => Part::Trend(at(s, 0).0),
            Part::Errors(s) => Part::Errors(at(s, 0).0),
            p => p,
        };
        Some((place, part, g))
    }
    pub(super) fn format_chart_part(&mut self) {
        if let Some((place, part, _)) = self.part_and_chart() {
            self.open_chart_part(place, part);
        }
    }
    /// Takes away the part that is chosen: `false` if it is the whole chart, that goes as any other object.
    pub(super) fn remove_part(&mut self) -> bool {
        let Some((place, part, g)) = self.part_and_chart() else { return false };
        if part == Part::Area {
            return false;
        }
        // A point goes with its series, as in Excel.
        if let Part::Series(s) | Part::Point(s, _) = part {
            // Those in hidden rows or columns are not seen.
            let seen = self.sheet_view().map_or(g.series().count(), |v| v.workbook.drawn_chart(&g, v.idx).series().count());
            match without_series(&g, s, seen) {
                Ok(new) => self.change_chart(Some(place), |g| *g = new),
                Err(e) => {
                    self.warn(e);
                    return true;
                }
            }
            self.chart_part = None;
            return true;
        }
        if !removable(&g, part) {
            self.warn("Esa parte del gráfico no se puede quitar");
            return true;
        }
        self.change_chart(Some(place), |g| take_away(g, part));
        self.chart_part = None;
        true
    }
    pub(super) fn add_to_part(&mut self, what: OfChart) {
        let Some((place, part, _)) = self.part_and_chart() else { return };
        self.change_chart(Some(place), |g| {
            let of = if let Part::Series(s) | Part::Point(s, _) | Part::Labels(s) | Part::Trend(s) = part { g.series_mut().nth(s) } else { None };
            match (what, of) {
                (OfChart::LabelsOfPart, Some(s)) => {
                    if s.labels.any() {
                        (s.labels, s.point_labels) = (Labels { font: s.labels.font.clone(), ..Default::default() }, vec![]);
                    } else {
                        s.labels.value = true;
                    }
                }
                (OfChart::TrendOfPart, Some(s)) => {
                    if s.trends.is_empty() { s.trends.push(Trend::new(TrendKind::Linear)) } else { s.trends.clear() }
                }
                (OfChart::GridOfPart, _) => {
                    if let Part::Axis(k) | Part::Grid(k) = part {
                        let a = axis(g, k);
                        a.grid = !a.grid;
                    }
                }
                _ => {}
            }
        });
    }
    /// The menu of the parts there are, with the one that is chosen.
    pub(super) fn parts_menu(&mut self) {
        let Some(place) = self.part_now().map(|p| p.0).or_else(|| self.picked_chart()) else { return self.warn("Elige antes un gráfico pulsando en él") };
        let now = self.part_now().map(|p| p.1.whole());
        let Some(list) = self.parts_of_chart(place) else { return };
        let Some((_, _, g)) = self.part_and_chart() else { return };
        let g = self.sheet_view().map(|v| v.workbook.drawn_chart(&g, v.idx)).unwrap_or(g);
        let v = list.iter().enumerate().take(MOST_LISTED).map(|(i, p)| op(format!("{}{}", if now == Some(*p) { "✓ " } else { bar::NO_MARK }, part_name(&g, *p)), "", order(OfChart::Part(i as u16)))).collect();
        let (x, y) = self.menu_pos;
        self.open_menu(x, y, v);
    }
    /// The parts of a chart, that is left with the one it had, or with its background.
    fn parts_of_chart(&mut self, place: ChartPlace) -> Option<Vec<Part>> {
        self.parts_seen(place)?;
        Some(self.chart_part.as_ref()?.parts()?.list())
    }
    pub(super) fn choose_listed(&mut self, i: usize) {
        let Some(place) = self.part_now().map(|p| p.0).or_else(|| self.picked_chart()) else { return };
        if let Some(p) = self.parts_of_chart(place).and_then(|v| v.get(i).copied()) {
            self.choose_part(place, p);
        }
    }
    fn part_entries(&mut self) -> Vec<bar::Choice> {
        let Some((_, part, g)) = self.part_and_chart() else { return vec![] };
        let name = part_name(&g, part);
        let mut v = vec![op(trf!("Formato de «{}»…", name), "", order(OfChart::FormatPart))];
        let toggle = |on: bool, s: &str, o| op(format!("{}{}", if on { "✓ " } else { bar::NO_MARK }, crate::lang::tr(s)), "", order(o));
        match part {
            Part::Series(s) | Part::Point(s, _) => {
                let q = g.groups.iter().find_map({
                    let mut left = s;
                    move |q| if left < q.series.len() { Some((q, left)) } else { left -= q.series.len(); None }
                });
                if let Some((q, k)) = q.filter(|x| !matches!(x.0.kind, ooxml::chart::Kind::Surface { .. })) {
                    v.push(toggle(q.series[k].labels.any(), "Etiquetas de datos", OfChart::LabelsOfPart));
                    if g.modern.is_none() && super::dialog::has_trends(q) {
                        v.push(toggle(!q.series[k].trends.is_empty(), "Línea de tendencia", OfChart::TrendOfPart));
                    }
                }
            }
            Part::Axis(k) if g.modern.is_none() || k > 0 => v.push(toggle([&g.x, &g.y, &g.y2][k.min(2)].grid, "Líneas de la cuadrícula", OfChart::GridOfPart)),
            _ => {}
        }
        // A point goes with its series.
        let whole = if let Part::Point(s, _) = part { Part::Series(s) } else { part };
        if removable(&g, part) || matches!(whole, Part::Series(s) if without_series(&g, s, g.series().count()).is_ok()) {
            v.push(op(trf!("Quitar «{}»", part_name(&g, whole)), "Supr", order(OfChart::RemovePart)));
        }
        v
    }

    // ---------- Keyboard ----------

    /// The keys of the part that is chosen; the others are for its chart.
    pub(super) fn chart_part_key(&mut self, k: super::Key, m: Mods) -> bool {
        use super::Key;
        if self.chart_part.is_none() || self.covered() || self.focus.is_some() || self.is_editing() {
            return false;
        }
        let Some((place, part)) = self.part_now() else { return false };
        if m.ctrl || m.alt {
            return false;
        }
        match k {
            Key::Esc => self.chart_part = None,
            Key::Delete | Key::Backspace => return self.can_edit() && self.remove_part(),
            Key::Enter => self.format_chart_part(),
            // Moving the chart itself, or making it larger, is for the whole of it.
            Key::Left | Key::Right | Key::Up | Key::Down if !m.shift => self.next_part(place, part, matches!(k, Key::Right | Key::Down), matches!(k, Key::Left | Key::Right)),
            _ => return false,
        }
        true
    }
    /// Up and down go from part to part, and left and right from point to point of a series or of its labels.
    fn next_part(&mut self, place: ChartPlace, part: Part, on: bool, along: bool) {
        let Some(list) = self.parts_of_chart(place).filter(|l| !l.is_empty()) else { return };
        let points = if along { self.chart_part.as_ref().and_then(|p| p.parts()).map(|p| p.points(part)).unwrap_or_default() } else { vec![] };
        let one = |i: usize| match part.whole() {
            Part::Labels(s) => Part::Label(s, i),
            Part::Series(s) => Part::Point(s, i),
            p => p,
        };
        let step = |n: usize, at: Option<usize>| match (at, on) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
        };
        let to = if points.is_empty() {
            list[step(list.len(), list.iter().position(|p| *p == part.whole()))]
        } else {
            let at = if let Part::Point(_, i) | Part::Label(_, i) = part { points.iter().position(|p| *p == i) } else { None };
            one(points[step(points.len(), at)])
        };
        self.choose_part(place, to);
    }

    // ---------- Drawing ----------

    pub(super) fn paint_chart_part(&mut self, o: &mut Vec<Command>, t: &Theme) {
        if self.chart_part.is_none() {
            return;
        }
        let Some((place, part)) = self.part_now() else { return };
        // It is being written there.
        if self.in_place.is_some() {
            return;
        }
        let Some(b) = self.parts_seen(place) else { return };
        let area = match self.view() {
            Some(View::Sheet(v)) => v.body(),
            Some(View::Slides(v)) => v.position.canvas,
            _ => self.content,
        };
        let Some((_, parts, marked)) = self.chart_part.as_mut().and_then(|p| p.seen.as_mut()) else { return };
        if marked.as_ref().is_none_or(|m| m.0 != part) {
            *marked = Some((part, parts.marked(part)));
        }
        let Some((_, m)) = marked else { return };
        o.push(Command::Clip { x: area[0], y: area[1], w: area[2], h: area[3] });
        o.push(Command::Clip { x: b[0] - 5., y: b[1] - 5., w: b[2] + 10., h: b[3] + 10. });
        // With a light edge, to be seen over any colour.
        for (thickness, color) in [(3.5, 0xFFFFFF), (1.5, t.accent)] {
            if !m.lines.is_empty() {
                let contours = m.lines.iter().map(|(v, closed)| (v.iter().map(|p| (p.0 + b[0], p.1 + b[1])).collect(), *closed)).collect();
                let stroke = Some(render::Stroke { thickness, color, alpha: 1., dash: render::Dash::Solid, cap: Default::default(), join: Default::default() });
                o.push(Command::Figure(Box::new(render::Figure { contours, fill: None, stroke })));
            }
        }
        for (x, y) in m.grips.iter().map(|p| (p.0 + b[0], p.1 + b[1])) {
            o.push(Command::Rect { x: x - 3.5, y: y - 3.5, w: 7., h: 7., color: t.accent });
            o.push(Command::Rect { x: x - 2., y: y - 2., w: 4., h: 4., color: 0xFFFFFF });
        }
        o.extend([Command::EndClip, Command::EndClip]);
    }
}

fn axis(g: &mut Chart, k: usize) -> &mut ooxml::chart::Axis {
    match k {
        0 => &mut g.x,
        1 => &mut g.y,
        _ => &mut g.y2,
    }
}
fn removable(g: &Chart, part: Part) -> bool {
    match part {
        Part::Title(_) | Part::Legend | Part::Table | Part::Axis(_) | Part::Trend(_) | Part::Errors(_) | Part::Labels(_) | Part::Label(..) => true,
        Part::Grid(k) => { let a = [&g.x, &g.y, &g.y2][k.min(2)]; a.grid || a.minor_grid }
        Part::Area | Part::Wall | Part::Series(_) | Part::Point(..) => false,
    }
}
/// The chart without one of its series, whose data stay where they are; or why not. `seen`: how many are drawn.
fn without_series(g: &Chart, s: usize, seen: usize) -> Result<Chart, &'static str> {
    use ooxml::chart::{Kind, Modern};
    if g.pivot.is_some() {
        return Err("Las series de un gráfico dinámico se quitan en su tabla");
    }
    if seen < 2 || g.series().count() < 2 {
        return Err("El gráfico necesita al menos una serie");
    }
    let (i, k) = ooxml::chart::preset::place(g, s).ok_or("Esa parte del gráfico no se puede quitar")?;
    // The prices of a stock chart go together, and a sheet is held by two series.
    let q = &g.groups[i];
    if q.kind == Kind::Stock || matches!(q.kind, Kind::Surface { .. }) && q.series.len() < 3 || g.modern.as_ref().is_some_and(|m| !matches!(m, Modern::Boxes { .. })) {
        return Err("Este tipo de gráfico necesita todas sus series");
    }
    let mut new = g.clone();
    // The others look as they did: their colours do not go one place up.
    for (n, s) in new.groups.iter_mut().flat_map(|q| { let round = q.kind.is_round(); q.series.iter_mut().map(move |s| (round, s)) }).enumerate() {
        if !s.0 && s.1.color.is_none() {
            s.1.color = Some(g.palette(n));
        }
    }
    new.groups[i].series.remove(k);
    new.groups.retain(|q| !q.series.is_empty());
    if new.series().count() == 1 {
        // Nor does the last one take a colour for each point, or give the chart its name.
        new.groups.iter_mut().filter(|q| !q.kind.is_round()).for_each(|q| q.vary = false);
        new.no_title |= g.shown_title().is_none();
    }
    Ok(new)
}
fn take_away(g: &mut Chart, part: Part) {
    match part {
        Part::Title(w) => w.set(g, ""),
        Part::Legend => g.legend = None,
        Part::Table => g.table = None,
        Part::Axis(k) => axis(g, k).hidden = true,
        Part::Grid(k) => {
            let a = axis(g, k);
            (a.grid, a.minor_grid) = (false, false);
        }
        Part::Labels(s) | Part::Label(s, _) | Part::Trend(s) | Part::Errors(s) => {
            let Some(s) = g.series_mut().nth(s) else { return };
            match part {
                Part::Labels(_) => (s.labels, s.point_labels) = (Labels { font: s.labels.font.clone(), ..Default::default() }, vec![]),
                Part::Label(_, i) => {
                    s.point_labels.retain(|p| p.0 != i);
                    let at = s.point_labels.partition_point(|p| p.0 < i);
                    s.point_labels.insert(at, (i, None));
                }
                Part::Trend(_) => s.trends.clear(),
                _ => s.errors.clear(),
            }
        }
        Part::Area | Part::Wall | Part::Series(_) | Part::Point(..) => {}
    }
}

/// What a part is called, in the language of the program.
fn part_name(g: &Chart, part: Part) -> String {
    let tr = |s: &str| crate::lang::tr(s).to_string();
    let sideways = g.groups.iter().any(|q| q.kind == ooxml::chart::Kind::Bars { horizontal: true }) || g.modern == Some(ooxml::chart::Modern::Funnel);
    let side = |k: usize| if sideways && k < 2 { 1 - k } else { k };
    let short = |s: &str| s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(40).collect::<String>();
    let series = |s: usize| g.series().nth(s).map(|s| s.name.trim()).filter(|n| !n.is_empty()).map_or_else(|| trf!("Serie {}", s + 1), short);
    let point = |s: usize, i: usize| g.series().nth(s).and_then(|s| s.categories.get(i)).map(|c| c.trim()).filter(|c| !c.is_empty()).map_or_else(|| trf!("Punto {}", i + 1), short);
    match part {
        Part::Area => tr("Fondo del gráfico"),
        Part::Wall => tr("Fondo de los datos"),
        Part::Title(Which::Chart) => tr("Título del gráfico"),
        Part::Title(w) => tr(["Título del eje horizontal", "Título del eje vertical", "Título del eje secundario"][side(match w { Which::X => 0, Which::Y => 1, _ => 2 })]),
        Part::Legend => tr("Leyenda"),
        Part::Table => tr("Tabla de datos"),
        Part::Axis(k) => tr(["Eje horizontal", "Eje vertical", "Eje secundario"][side(k.min(2))]),
        Part::Grid(k) => format!("{} ({})", tr("Líneas de la cuadrícula"), tr(["Eje horizontal", "Eje vertical", "Eje secundario"][side(k.min(2))]).to_lowercase()),
        Part::Series(s) => series(s),
        Part::Point(s, i) => format!("{}: {}", series(s), point(s, i)),
        Part::Labels(s) => format!("{}: {}", series(s), tr("Etiquetas de datos").to_lowercase()),
        Part::Label(s, i) => format!("{}: {} ({})", series(s), tr("Etiquetas de datos").to_lowercase(), point(s, i)),
        Part::Trend(s) => format!("{}: {}", series(s), tr("Línea de tendencia").to_lowercase()),
        Part::Errors(s) => format!("{}: {}", series(s), tr("Barras de error").to_lowercase()),
    }
}

#[cfg(test)]
#[path = "chart_parts_tests.rs"]
mod tests;
