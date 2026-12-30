//! Charts whose data is in the sheets: making them from a range, and changing them.
use crate::dump::STYLE;
use crate::edit::{err, Editor, R};
use crate::objects::anchor;
use crate::chart_place::{chart_elems, ChartAt};
use crate::{areas, letters, Kind as Cell, Range, Sheet, Workbook};
use ooxml::chart::{edit::update, preset, Chart, Group, Pos, Series};
use ooxml::tree::Tree;
use ooxml::xml::Node;
use std::sync::Arc;

/// Series and points of a chart made from a range.
const MAX_SERIES: u32 = 100;
const MAX_POINTS: u32 = 20_000;

/// Sheet and range that cover the data of all the series.
pub fn data_of(g: &Chart) -> Option<(Option<String>, Range)> {
    let mut sheet: Option<Option<String>> = None;
    let mut r: Option<Range> = None;
    for s in g.series() {
        for f in s.refs.iter().chain([&s.size_ref]).flatten() {
            let f = f.trim().trim_start_matches('=').trim_matches(['(', ')']);
            for part in f.split(',') {
                let (h, x) = match part.rsplit_once('!') {
                    Some((h, x)) => (Some(h.trim_matches('\'').replace("''", "'")), x),
                    None => (None, part),
                };
                let g = Range::read(&x.replace('$', ""))?;
                match &sheet {
                    Some(a) if !a.as_deref().map(str::to_lowercase).eq(&h.as_deref().map(str::to_lowercase)) => return None,
                    _ => sheet = Some(h),
                }
                r = Some(match r {
                    Some(a) => Range { f0: a.f0.min(g.f0), c0: a.c0.min(g.c0), f1: a.f1.max(g.f1), c1: a.c1.max(g.c1) },
                    None => g,
                });
            }
        }
    }
    Some((sheet?, r?))
}

/// The cells of a range, as series by points.
struct Cells<'a> {
    l: &'a Workbook,
    h: &'a Sheet,
    r: Range,
    /// Each row is a series.
    sideways: bool,
    /// Rows or columns of the series, if not all of the range.
    only: &'a [u32],
}
impl Cells<'_> {
    fn at(&self, s: u32, p: u32) -> (u32, u32) {
        if let Some(&n) = self.only.get(s as usize) {
            return if self.sideways { (n, self.r.c0 + p) } else { (self.r.f0 + p, n) };
        }
        if self.sideways { (self.r.f0 + s, self.r.c0 + p) } else { (self.r.f0 + p, self.r.c0 + s) }
    }
    fn is_text(&self, s: u32, p: u32) -> bool {
        let (f, c) = self.at(s, p);
        self.h.cell(f, c).is_some_and(|x| matches!(x.kind, Cell::SharedStr | Cell::Inline))
    }
    fn is_date(&self, s: u32, p: u32) -> bool {
        let (f, c) = self.at(s, p);
        self.h.cell(f, c).is_some_and(|x| x.kind == Cell::Num && self.l.styles.format(x.style).is_date())
    }
    fn number(&self, s: u32, p: u32) -> Option<f64> {
        let (f, c) = self.at(s, p);
        self.l.number(self.h.cell(f, c)?).filter(|v| v.is_finite())
    }
    /// Those of the first series.
    fn dates(&self, points: impl Iterator<Item = u32>) -> (Vec<Option<f64>>, String) {
        let Some(i) = self.l.sheets.iter().position(|h| std::ptr::eq(&**h, self.h)) else { return Default::default() };
        let v: Vec<_> = points.map(|p| self.at(0, p)).map(|(f, c)| (i, f, c)).collect();
        self.l.dates(&v, Default::default(), &[])
    }
    fn text(&self, s: u32, p: u32) -> String {
        let (f, c) = self.at(s, p);
        self.l.visible(self.h, f, c).chars().filter(|c| !c.is_control()).collect()
    }
    /// Nothing but texts and dates in what is looked at of it.
    fn only_names(&self, s: u32, points: std::ops::Range<u32>) -> bool {
        let mut some = false;
        points.take(200).all(|p| {
            let name = self.is_text(s, p) || self.is_date(s, p);
            some |= name;
            name || self.number(s, p).is_none()
        }) && some
    }
    fn reference(&self, s: u32, a: u32, b: u32) -> String {
        self.block(s, s, a, b)
    }
    fn block(&self, s: u32, last: u32, a: u32, b: u32) -> String {
        let ((f0, c0), (f1, c1)) = (self.at(s, a), self.at(last, b));
        let sheet = self.h.name.replace('\'', "''");
        let single = format!("'{sheet}'!${}${}", letters(c0), f0 + 1);
        if (f0, c0) == (f1, c1) { single } else { format!("{single}:${}${}", letters(c1), f1 + 1) }
    }
}

/// Whether each row is taken as a series, if nobody says otherwise: when there are more columns than rows.
pub fn by_rows(r: Range, kind: usize) -> bool {
    r.c1 - r.c0 > r.f1 - r.f0 && !matches!(kind, preset::SCATTER | preset::BUBBLES | preset::STOCK)
}

/// The chart of a range. `kind` is one of `objects::CHARTS`.
pub fn chart(l: &Workbook, h: &Sheet, r: Range, kind: usize, rows: Option<bool>) -> R<Chart> {
    chart_of(l, h, r, &[], kind, rows, false, u32::MAX)
}
/// That of a pivot table: these columns of the range, the first one with the names of the points
/// and the first row with those of the series, though they may be numbers.
pub(crate) fn chart_of_pivot(l: &Workbook, h: &Sheet, r: Range, columns: &[u32], kind: usize) -> R<Chart> {
    chart_of(l, h, r, columns, kind, Some(false), true, u32::MAX)
}
/// The chart of columns that are not together, but have the same rows, or the other way round.
pub(crate) fn chart_of_many(l: &Workbook, h: &Sheet, v: &[Range], kind: usize) -> R<Chart> {
    chart_from(l, h, v, kind, u32::MAX)
}
/// The same with no more points than those, taken here and there: to see how it looks.
pub(crate) fn chart_from(l: &Workbook, h: &Sheet, v: &[Range], kind: usize, most: u32) -> R<Chart> {
    if let [r] = v {
        return chart_of(l, h, *r, &[], kind, None, false, most);
    }
    let (rows, columns) = (areas::spans(v, true), areas::spans(v, false));
    let count = |s: &[(u32, u32)]| s.iter().map(|x| (x.1 - x.0 + 1) as u64).sum::<u64>();
    let cells: u64 = areas::disjoint(v).iter().map(|r| (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64).sum();
    let r = Range { f0: rows[0].0, f1: rows[rows.len() - 1].1, c0: columns[0].0, c1: columns[columns.len() - 1].1 };
    if cells != count(&rows) * count(&columns) || rows.len() > 1 && columns.len() > 1 {
        return Err("Para un gráfico, elige columnas con las mismas filas, o filas con las mismas columnas".into());
    }
    let sideways = rows.len() > 1;
    let apart = if sideways { &rows } else { &columns };
    if apart.len() == 1 {
        return chart_of(l, h, r, &[], kind, None, false, most);
    }
    let only: Vec<u32> = apart.iter().flat_map(|x| x.0..=x.1).take(MAX_SERIES as usize + 2).collect();
    chart_of(l, h, r, &only, kind, Some(sideways), false, most)
}
#[allow(clippy::too_many_arguments)]
fn chart_of(l: &Workbook, h: &Sheet, r: Range, only: &[u32], kind: usize, rows: Option<bool>, named: bool, most: u32) -> R<Chart> {
    let sideways = rows.unwrap_or_else(|| by_rows(r, kind));
    // Those of Office 2016 start as columns; only the one with boxes has several series.
    let modern = kind.checked_sub(preset::COUNT);
    let kind = if modern.is_some() { preset::COLUMNS } else { kind };
    let v = Cells { l, h, r, sideways, only };
    let xy = matches!(kind, preset::SCATTER | preset::BUBBLES);
    // Everything in terms of series (s) and points (p).
    let (ns, np) = if sideways { (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1) } else { (r.c1 - r.c0 + 1, r.f1 - r.f0 + 1) };
    let ns = if only.is_empty() { ns } else { only.len() as u32 };
    if xy && ns < 2 {
        return Err("Para un gráfico de dispersión hacen falta dos columnas: X e Y".into());
    }
    if ns > MAX_SERIES + 1 || np > MAX_POINTS {
        return Err("Son demasiados datos para un gráfico".into());
    }
    // The first series is the categories if it holds texts, dates or an empty corner.
    let corner = h.cell(r.f0, r.c0).is_none_or(|x| x.kind == Cell::Blank);
    let header = named || np > 1 && (0..ns).any(|s| v.is_text(s, 0)) && (0..ns).all(|s| v.is_text(s, 0) || s == 0);
    let p0 = header as u32;
    let first = |s: u32| (p0..np).take(200).any(|p| v.is_text(s, p) || v.is_date(s, p));
    // Names before X and Y, as a table of places would have.
    let skip = (kind == preset::BUBBLES && ns > 3 && first(0)) as u32;
    let cat = ns > 1 && (named || xy || header && corner || first(0));
    // More names after the first ones (a year and its months) are levels of the same categories.
    let deep = if cat && !xy && !named && only.is_empty() { (1..(ns - 1).min(6)).take_while(|s| v.only_names(*s, p0..np)).count() as u32 } else { 0 };
    let s0 = skip + cat as u32 + deep;
    let numbers = (s0..ns).any(|s| (p0..np).any(|p| v.number(s, p).is_some()));
    if !numbers {
        return Err("No hay números que dibujar en lo seleccionado".into());
    }
    let until = match kind {
        _ if modern.is_some_and(|k| k != ooxml::chart::modern::BOXES) => (s0 + 1).min(ns),
        preset::PIE => (s0 + 1).min(ns),
        preset::STOCK if ns - s0 < 3 => return Err("Para un gráfico de cotización hacen falta tres columnas (máximo, mínimo y cierre) o cuatro (apertura, máximo, mínimo y cierre)".into()),
        preset::STOCK => (s0 + 4).min(ns),
        _ => ns,
    };
    let every = (np - p0).div_ceil(most).max(1);
    let shown = || (p0..np).step_by(every as usize);
    let points = |s: u32| v.reference(s, p0, np - 1);
    // With an odd number of columns after X, there is no size for the last one.
    let step = if kind == preset::BUBBLES { 2 } else { 1 };
    let series: Vec<Series> = (s0..until)
        .step_by(step)
        .map(|s| {
            let size = Some(s + 1).filter(|s| step == 2 && *s < until);
            let (dates, date_format) = if cat && !xy && deep == 0 && modern.is_none() && kind != preset::RADAR && !shape_is_round(kind) { v.dates(shown()) } else { Default::default() };
            Series {
                dates,
                date_format,
                name: if header { v.text(s, 0) } else { String::new() },
                categories: if cat && !xy { shown().map(|p| v.text(deep, p)).collect() } else { vec![] },
                levels: (0..deep).rev().map(|s| shown().map(|p| v.text(s, p)).collect()).collect(),
                xs: if xy { shown().map(|p| v.number(skip, p).unwrap_or((p - p0 + 1) as f64)).collect() } else { vec![] },
                values: shown().map(|p| v.number(s, p)).collect(),
                sizes: size.map(|s| shown().map(|p| v.number(s, p).unwrap_or(0.)).collect()).unwrap_or_default(),
                size_ref: size.map(points),
                line: kind != preset::SCATTER && kind != preset::STOCK,
                refs: [header.then(|| v.reference(s, 0, 0)), cat.then(|| if deep > 0 { v.block(0, deep, p0, np - 1) } else { points(skip) }), Some(points(s))],
                ..Default::default()
            }
        })
        .collect();
    let title = header.then(|| (v.text(s0, 0), v.reference(s0, 0, 0)));
    Ok(dressed(l, kind, modern, series, title))
}
/// A new chart of that kind with its series. A single one with a name gives the title.
pub(crate) fn dressed(l: &Workbook, kind: usize, modern: Option<usize>, series: Vec<Series>, title: Option<(String, String)>) -> Chart {
    let mut g = Chart { colors: l.styles.theme.colors[4..10].to_vec(), y: preset::grid(&l.styles.theme), no_title: true, font: preset::letters(&l.styles.theme), ..Default::default() };
    // Series that already are of that kind only get what a new one has.
    let mut base = Chart { groups: vec![Group::default()], ..Default::default() };
    base.groups[0].series.push(Series::default());
    preset::set_kind(&mut base, kind);
    let shape = Group { series: vec![], ..base.groups.swap_remove(0) };
    if kind == preset::COMBINED && series.len() > 1 {
        g.groups = vec![Group { series, ..Default::default() }];
        preset::set_kind(&mut g, kind);
    } else {
        let bare = ooxml::chart::Marker { symbol: ooxml::chart::Symbol::None, ..Default::default() };
        let series = series.into_iter().map(|s| Series { marker: (kind == preset::STOCK).then_some(bare), ..s }).collect();
        g.groups = vec![Group { series, ..shape }];
        g.groups[0].candles = kind == preset::STOCK && g.groups[0].series.len() == 4;
    }
    if let Some(k) = modern {
        let total = g.series().next().and_then(|s| ooxml::chart::modern::closing(&s.values));
        ooxml::chart::modern::set(&mut g, ooxml::chart::modern::nth(k, total));
    }
    let count = g.series().count();
    if g.modern.is_none() {
        g.legend = (shape_is_round(kind) || count > 1).then_some(Pos::Bottom);
    }
    // With a single named series, the name is the title.
    if let Some((title, at)) = title.filter(|_| count == 1) {
        (g.title, g.title_ref, g.no_title) = (Some(title), Some(at), false);
    }
    g
}
fn shape_is_round(kind: usize) -> bool {
    matches!(kind, preset::PIE | preset::RING)
}

/// The chart with other data: a range of a sheet, by columns or by rows. Each series keeps the
/// looks of the one that was in its place.
pub fn with_data(l: &Workbook, g: &Chart, sheet: usize, r: Range, rows: Option<bool>) -> R<Chart> {
    let h = l.sheets.get(sheet).ok_or("No hay esa hoja")?;
    let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..r };
    Ok(with_series(g, chart(l, h, r, preset::kind_of(g), rows)?))
}
/// The chart with the data of another one.
pub(crate) fn with_series(g: &Chart, new: Chart) -> Chart {
    let mut o = g.clone();
    let mut fresh: Vec<Series> = new.groups.into_iter().flat_map(|q| q.series).collect();
    let total = fresh.len();
    let old: Vec<usize> = o.groups.iter().map(|q| q.series.len()).collect();
    let n = o.groups.len();
    for (i, q) in o.groups.iter_mut().enumerate() {
        // The last group keeps how many it had and the first one takes the rest.
        let after: usize = old[i + 1..].iter().sum();
        let take = if i == n - 1 { fresh.len() } else if i == 0 { total.saturating_sub(after).max(1) } else { old[i] }.min(fresh.len());
        let model = q.series.last().cloned();
        let mut had = std::mem::take(&mut q.series).into_iter();
        q.series = fresh
            .drain(..take)
            .map(|s| {
                let looks = had.next().or_else(|| model.as_ref().map(|m| Series { origin: None, color: None, point_colors: vec![], point_labels: vec![], point_explosion: vec![], marker: m.marker.map(|k| ooxml::chart::Marker { color: None, ..k }), trends: vec![], errors: vec![], ..m.clone() }));
                match looks {
                    Some(k) => Series { name: s.name, categories: s.categories, dates: s.dates, date_format: s.date_format, levels: s.levels, xs: s.xs, values: s.values, sizes: s.sizes, refs: s.refs, size_ref: s.size_ref, ..k },
                    None => s,
                }
            })
            .collect();
    }
    o.groups.retain(|q| !q.series.is_empty());
    if o.title_ref.is_some() {
        (o.title, o.title_ref) = (new.title, new.title_ref);
        o.no_title = o.title.is_none();
    }
    o
}

impl Editor {
    /// Part of the chart that is there in the sheet.
    pub(crate) fn chart_part(&mut self, l: &Workbook, i: usize, k: impl Into<ChartAt>) -> R<String> {
        self.chart_parts(l, i, &[k.into()])?.pop().flatten().ok_or_else(|| "este gráfico no se puede cambiar".into())
    }
    /// The parts of several, reading the drawing once; `None` for the ones that cannot be changed.
    pub(crate) fn chart_parts(&mut self, l: &Workbook, i: usize, all: &[ChartAt]) -> R<Vec<Option<String>>> {
        let h = &l.sheets[i];
        if all.iter().any(|k| h.chart(*k).is_none()) {
            return Err("Eso no es un gráfico".into());
        }
        let d = self.drawing(i).ok_or("no se encuentra el dibujo")?;
        let mut a = Tree::read(&self.package.part(&d).map_err(err)?).map_err(err)?;
        let r = self.package.relationships(&d);
        let mut parts = vec![];
        for v in all.chunk_by(|a, b| a.object == b.object) {
            let o = &h.objects[v[0].object];
            let Some(e) = anchor(&mut a, o.n) else {
                parts.extend(v.iter().map(|_| None));
                continue;
            };
            let members: Vec<_> = v.iter().map(|k| k.member).collect();
            let mut ids: std::collections::HashMap<u32, String> = Default::default();
            e.walk(&mut |x| {
                if x.is("chart") {
                    ids.extend(x.attr("r:id").or_else(|| x.attr("id")).map(|r| (x.id, r)));
                }
            });
            parts.extend(chart_elems(e, h, o, &members).into_iter().map(|x| r.get(ids.get(&x?)?).filter(|r| !r.external).map(|r| r.target.clone())));
        }
        Ok(parts)
    }
    /// Writes in the axes that take their format from their cells the one these have: LibreOffice
    /// shows what the file says. What another program wrote stays, unless its cell has changed.
    pub(crate) fn sync_axes(&mut self, l: &Workbook) {
        let mut seen = crate::SheetsSeen::new();
        let restyled = |h: usize, f: u32, c: u32| self.k.get(h).is_some_and(|k| k.all || k.cells.get((f, c)).is_some_and(|b| b & STYLE != 0));
        let mut all_changes = vec![];
        for (i, h) in l.sheets.iter().enumerate() {
            let mut changes = vec![];
            for (k, g) in h.charts() {
                let old = [&g.x, &g.y, &g.y2];
                let mut new = l.axis_formats_seen(g, i, &mut seen, &restyled);
                for (x, old) in new.iter_mut().zip(old) {
                    // Without code in the file, or with one that is no longer that of the cell.
                    *x = x.take().filter(|x| restyled(x.0 .0, x.0 .1, x.0 .2) || !old.linked && x.1 != "General");
                }
                if new.iter().any(Option::is_some) {
                    changes.push((k, new));
                }
            }
            if !changes.is_empty() {
                all_changes.push((i, changes));
            }
        }
        for (i, changes) in all_changes {
            // A chart that cannot be written keeps what it had.
            let all: Vec<ChartAt> = changes.iter().map(|c| c.0).collect();
            let Ok(parts) = self.chart_parts(l, i, &all) else { continue };
            for ((_, new), part) in changes.into_iter().zip(parts) {
                let Some(part) = part else { continue };
                let theme = &l.styles.theme;
                let Ok(b) = self.package.part(&part) else { continue };
                let Ok(mut m) = Node::read_chart(&b).map(|n| ooxml::chart::read(&n, theme)) else { continue };
                for (axis, x) in [&mut m.x, &mut m.y, &mut m.y2].into_iter().zip(new) {
                    // One that says nothing says General: it was written, and undone.
                    if let Some((_, code)) = x.filter(|x| axis.format.is_some() || x.1 != "General") {
                        axis.linked = code != "General";
                        axis.format = Some(code);
                    }
                }
                // As it was if nothing changes.
                if let Ok(b) = update(&b, &m, theme) {
                    self.package.set(&part, b);
                }
            }
        }
    }
    /// Leaves the chart as `g` says, in one step.
    pub fn set_chart(&mut self, l: &mut Workbook, i: usize, k: impl Into<ChartAt>, g: &Chart) -> R<()> {
        self.change_chart(l, i, k.into(), g)
    }
    fn change_chart(&mut self, l: &mut Workbook, i: usize, k: ChartAt, g: &Chart) -> R<()> {
        if l.sheets[i].forbids(crate::protection::Permission::Objects) {
            return Err("La hoja está protegida".into());
        }
        let part = self.chart_part(l, i, k)?;
        if l.sheets[i].chart(k).is_some_and(|o| o.modern.is_some() != g.modern.is_some()) {
            return self.swap_chart(l, i, k, &part, g);
        }
        // Its categories are other ones if they are taken for dates, or no longer are.
        let again = l.sheets[i].chart(k).is_some_and(|o| o.x.time.how != g.x.time.how).then(|| l.refreshed_chart(g, i));
        let g = again.as_ref().unwrap_or(g);
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            s.package.refresh();
            // Other frames may show the same part: they stay as they are.
            let part = s.own_chart(l, i, k)?;
            let was = s.package.part(&part).map_err(err)?;
            let (b, new) = l.update_chart(&was, g)?;
            if !ooxml::chart::names_theme(&was) && ooxml::chart::names_theme(&b) {
                s.with_theme()?;
            }
            s.package.set(&part, b);
            Arc::make_mut(&mut l.sheets[i]).put_chart(k, new.into());
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Content;

    fn book() -> (Workbook, Editor) {
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let t = [["Mes", "Ventas", "Gastos", "Otros", "Más"], ["M1", "20", "6", "3", "4"], ["M2", "30", "9", "5", "4"], ["M3", "40", "12", "1", "4"], ["M4", "50", "15", "2", "4"]];
        e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        (l, e)
    }
    fn of(l: &Workbook, k: usize) -> Chart {
        match &l.sheets[0].objects[k].content {
            Content::Chart(g) => (**g).clone(),
            _ => panic!(),
        }
    }
    fn saved(l: &Workbook, e: &mut Editor) -> Workbook {
        Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
    }
    #[test]
    fn a_new_chart_has_the_colours_of_the_theme_by_their_name() {
        let (mut l, mut e) = book();
        // A workbook that has none says them one by one.
        e.package.set("xl/theme/theme1.xml", b"<a/>".to_vec());
        let k = e.insert_chart(&mut l, 0, Range::read("A1:C5").unwrap(), 0).unwrap();
        let g = of(&l, k);
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let part = q.names().find(|n| n.contains("charts/chart")).unwrap().to_string();
        let xml = String::from_utf8(q.part(&part).unwrap()).unwrap();
        for c in ["accent1", "accent2", "tx1", "bg1"] {
            assert!(xml.contains(&format!("schemeClr val=\"{c}\"")), "{c}");
        }
        assert!(!xml.contains("595959") && !xml.contains("4472C4"));
        // It looks the same here, and pasted over something dark it is read on it.
        assert_eq!(g.font.color, Some(0x595959));
        assert!(g.y.grid_color.is_none_or(|c| c == 0xD9D9D9));
        let mut dark = l.styles.theme.clone();
        (dark.colors[0], dark.colors[1], dark.colors[4]) = (0xFFFFFF, 0x1E2430, 0x4FA3E0);
        let g = ooxml::chart::parts::chart_of(&mut q, &part, &dark).unwrap();
        assert_eq!((g.font.color, g.colors.first()), (Some(0xFFFFFF), Some(&0x4FA3E0)));
        let grid = g.y.grid_color.unwrap();
        assert!((0x30..0x80).contains(&(grid & 255)), "{grid:06X}");
    }
    #[test]
    fn change_everything_in_one_step() {
        let (mut l, mut e) = book();
        let k = e.insert_chart(&mut l, 0, Range::read("A1:C5").unwrap(), 0).unwrap();
        assert_eq!(data_of(&of(&l, k)).map(|x| x.1), Range::read("A1:C5"));
        let before = of(&l, k);
        let mut g = before.clone();
        g.title = Some("Resumen".into());
        (g.x.title, g.y.title, g.legend) = (Some("Mes".into()), Some("Euros".into()), Some(Pos::Right));
        (g.y.min, g.y.max, g.y.step) = (Some(-10.), Some(60.), Some(10.));
        g.groups[0].series[1].color = Some(0xFF0000);
        g.groups[0].series[1].labels.value = true;
        preset::set_secondary(&mut g, 1, true);
        e.set_chart(&mut l, 0, k, &g).unwrap();
        for l in [&l, &saved(&l, &mut e)] {
            let x = of(l, k);
            assert_eq!((x.title.as_deref(), x.x.title.as_deref(), x.y.title.as_deref(), x.legend, x.y.step), (Some("Resumen"), Some("Mes"), Some("Euros"), Some(Pos::Right), Some(10.)));
            assert!(x.groups[1].secondary && x.groups[1].series[0].labels.value && x.groups[1].series[0].color == Some(0xFF0000));
        }
        e.undo(&mut l, false).unwrap();
        assert_eq!(of(&l, k), before);
        e.undo(&mut l, true).unwrap();
        assert_eq!(of(&l, k).title.as_deref(), Some("Resumen"));
    }
    /// Two columns of names are two levels, and labels take the text of cells.
    #[test]
    fn categories_with_levels_and_labels_from_cells() {
        let (mut l, mut e) = book();
        let rows = [["Trimestre", "Mes", "Ventas", "Nota"], ["T1", "ene", "20", "bien"], ["", "feb", "30", ""], ["T2", "mar", "40", "récord"]];
        e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32 + 10, c as u32, t.to_string()))).collect()).unwrap();
        let k = e.insert_chart(&mut l, 0, Range::read("A11:C14").unwrap(), preset::COLUMNS).unwrap();
        let mut g = of(&l, k);
        assert_eq!(g.series().count(), 1);
        {
            let s = g.series().next().unwrap();
            assert_eq!((&s.categories[..], &s.levels[..]), (&["ene", "feb", "mar"].map(String::from)[..], &[vec!["T1".to_string(), String::new(), "T2".into()]][..]));
            assert_eq!(s.refs[1].as_deref(), Some("'Datos'!$A$12:$B$14"));
        }
        let s = g.series_mut().next().unwrap();
        (s.labels.cells, s.label_ref) = (true, Some("'Datos'!$D$12:$D$14".into()));
        let g = l.refreshed_chart(&g, 0);
        e.set_chart(&mut l, 0, k, &g).unwrap();
        // The cells change: so does what is drawn, and what the file remembers.
        e.write(&mut l, 0, vec![(12, 3, "regular".into()), (12, 1, "febrero".into()), (13, 0, "T3".into())]).unwrap();
        let now = |g: &Chart| {
            let s = g.series().next().unwrap();
            (s.categories.clone(), s.levels[0].clone(), s.label_cells.clone())
        };
        let v = |x: [&str; 3]| x.map(String::from).to_vec();
        let right = (v(["ene", "febrero", "mar"]), v(["T1", "", "T3"]), v(["bien", "regular", "récord"]));
        assert_eq!(now(&l.refreshed_chart(&of(&l, k), 0)), right);
        let m = saved(&l, &mut e);
        assert_eq!(now(&of(&m, k)), right);
        assert_eq!((of(&m, k).series().next().unwrap().labels.cells, of(&m, k).series().next().unwrap().point_labels.len()), (true, 0));
        // A row before them moves both references.
        e.insert(&mut l, 0, crate::edit::Axis2::Rows, 0, 1).unwrap();
        let g = of(&saved(&l, &mut e), k);
        let s = g.series().next().unwrap();
        assert_eq!((s.refs[1].as_deref(), s.label_ref.as_deref()), (Some("'Datos'!$A$13:$B$15"), Some("'Datos'!$D$13:$D$15")));
        // Without the row that names its group, the next one does it.
        let mut g = l.refreshed_chart(&g, 0);
        let gone = l.hidden_points(&g, 0);
        crate::chart_visible::without(&mut g, &gone);
        assert_eq!(now(&g), right);
    }
    #[test]
    fn columns_that_are_not_together() {
        let (mut l, mut e) = book();
        let r = |s: &str| Range::read(s).unwrap();
        let k = e.insert_chart_of(&mut l, 0, &[r("D1:D5"), r("A1:A1"), r("A2:A5")], preset::PIE).unwrap();
        let g = of(&l, k);
        let s = g.series().next().unwrap();
        assert_eq!((s.name.as_str(), &s.categories[..2], &s.values[..2]), ("Otros", &["M1".to_string(), "M2".into()][..], &[Some(3.), Some(5.)][..]));
        assert_eq!(s.refs[2].as_deref(), Some("'Datos'!$D$2:$D$5"));
        // Rows, and in ranges that do not match.
        let k = e.insert_chart_of(&mut l, 0, &[r("A1:C1"), r("A3:C3")], preset::COLUMNS).unwrap();
        assert_eq!(of(&l, k).series().map(|s| s.name.clone()).collect::<Vec<_>>(), ["M2"]);
        assert!(e.insert_chart_of(&mut l, 0, &[r("A1:A5"), r("C2:C5")], preset::PIE).is_err());
        assert!(e.insert_chart_of(&mut l, 0, &[], preset::PIE).is_err());
        let m = saved(&l, &mut e);
        assert_eq!(of(&m, 0).series().next().unwrap().values, of(&l, 0).series().next().unwrap().values);
    }
    #[test]
    fn other_data_and_other_way_round() {
        let (mut l, mut e) = book();
        let k = e.insert_chart(&mut l, 0, Range::read("A1:C5").unwrap(), 2).unwrap();
        let mut g = of(&l, k);
        g.groups[0].series[0].color = Some(0x123456);
        // More series: the first keeps its looks.
        let m = with_data(&l, &g, 0, Range::read("A1:D5").unwrap(), None).unwrap();
        assert_eq!((m.series().count(), m.groups[0].series[0].color, m.groups[0].series[2].name.as_str()), (3, Some(0x123456), "Otros"));
        // By rows: four series of two points.
        let r = with_data(&l, &g, 0, Range::read("A1:C5").unwrap(), Some(true)).unwrap();
        assert_eq!((r.series().count(), r.groups[0].series[1].name.as_str(), &r.groups[0].series[1].categories[..]), (4, "M2", &["Ventas".to_string(), "Gastos".into()][..]));
        e.set_chart(&mut l, 0, k, &r).unwrap();
        assert_eq!(of(&saved(&l, &mut e), 0).groups[0].series[3].values, [Some(50.), Some(15.)]);
        assert!(with_data(&l, &g, 0, Range::read("H1:I5").unwrap(), None).is_err());
        assert!(with_data(&l, &g, 7, Range::read("A1:B5").unwrap(), None).is_err());
    }
    #[test]
    fn what_is_undone_in_the_cells_leaves_the_axis_as_it_was() {
        let (mut l, mut e) = book();
        let k = e.insert_chart(&mut l, 0, Range::read("A1:C5").unwrap(), 2).unwrap();
        // Of a file that does not say the format of its axes.
        let part = e.chart_part(&l, 0, k).unwrap();
        let b = String::from_utf8(e.package.part(&part).unwrap().to_vec()).unwrap();
        let b = b.split("<c:numFmt ").enumerate().map(|(i, x)| if i == 0 { x } else { x.split_once("/>").unwrap().1 }).collect::<String>();
        e.package.set(&part, b.clone().into_bytes());
        let mut l = saved(&l, &mut e);
        let mut e = Editor::new(e.bytes(&l).unwrap(), false).unwrap();
        let now = |e: &mut Editor, l: &Workbook| of(&saved(l, e), 0).y.format.clone();
        let cells = Range::read("B2:B5").unwrap();
        e.style(&mut l, 0, cells, &|_, _| vec![crate::Restyle::Format("0.00".into())]).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(now(&mut e, &l), None);
        // Saved in between with the other format, it does have to say it.
        e.undo(&mut l, true).unwrap();
        assert_eq!(now(&mut e, &l).as_deref(), Some("0.00"));
        e.undo(&mut l, false).unwrap();
        assert_eq!(now(&mut e, &l).as_deref(), Some("General"));
        // Also when it is given to a cell that is not there, and there is none again.
        let (mut l, mut e) = book();
        for r in ["A1:B5", "A1:C5"] {
            e.insert_chart(&mut l, 0, Range::read(r).unwrap(), 2).unwrap();
        }
        e.write(&mut l, 0, (1..5).map(|f| (f, 1, String::new())).collect()).unwrap();
        let now = |e: &mut Editor, l: &Workbook| [0, 1].map(|k| of(&saved(l, e), k).y.format.clone().unwrap_or_default());
        assert_eq!(now(&mut e, &l), ["General"; 2]);
        e.style(&mut l, 0, cells, &|_, _| vec![crate::Restyle::Format("0.00".into())]).unwrap();
        assert_eq!(now(&mut e, &l), ["0.00"; 2]);
        e.undo(&mut l, false).unwrap();
        assert_eq!(now(&mut e, &l), ["General"; 2]);
    }
    #[test]
    fn an_axis_writes_its_numbers_as_the_cells_do() {
        let (mut l, mut e) = book();
        e.style(&mut l, 0, Range::read("B2:B5").unwrap(), &|_, _| vec![crate::Restyle::Format("#,##0.0".into())]).unwrap();
        let k = e.insert_chart(&mut l, 0, Range::read("A1:C5").unwrap(), 2).unwrap();
        let mut g = of(&l, k);
        assert_eq!(l.drawn_chart(&g, 0).y.format.as_deref(), Some("#,##0.0"));
        // The file says it, for LibreOffice, and the axis goes on following its cells.
        let mut m = saved(&l, &mut e);
        assert_eq!((of(&m, 0).y.format.as_deref(), of(&m, 0).y.linked, of(&m, 0).x.format.as_deref()), (Some("#,##0.0"), true, Some("General")));
        let mut e2 = Editor::new(e.bytes(&l).unwrap(), false).unwrap();
        for f in ["0.00", "General"] {
            e2.style(&mut m, 0, Range::read("B2:B5").unwrap(), &|_, _| vec![crate::Restyle::Format(f.into())]).unwrap();
            assert_eq!(m.drawn_chart(&of(&m, 0), 0).y.format.as_deref(), Some(f));
            assert_eq!(of(&saved(&m, &mut e2), 0).y.format.as_deref(), Some(f));
        }
        // The one of the axis itself goes first, and what is edited does not change.
        g.y.format = Some("0%".into());
        assert_eq!(l.drawn_chart(&g, 0).y.format.as_deref(), Some("0%"));
        g.y.format = Some("General".into());
        assert_eq!(l.refreshed_chart(&g, 0).y.format.as_deref(), Some("General"));
    }
    /// Also what is kept of the cells says how they are written, after changing which ones they are.
    #[test]
    fn the_numbers_kept_are_written_as_the_cells_are() {
        let (mut l, mut e) = book();
        e.style(&mut l, 0, Range::read("B2:C5").unwrap(), &|_, _| vec![crate::Restyle::Format("#,##0.0".into())]).unwrap();
        let k = e.insert_chart(&mut l, 0, Range::read("A1:B5").unwrap(), 2).unwrap();
        let codes = |e: &mut Editor, l: &Workbook| {
            let b = e.bytes(l).unwrap();
            let x = String::from_utf8(ooxml::Package::from_bytes(b).unwrap().part("xl/charts/chart1.xml").unwrap()).unwrap();
            x.split("<c:formatCode>").skip(1).map(|t| t.split('<').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(codes(&mut e, &l), ["#,##0.0"]);
        for (r, by, n) in [("A1:C5", None, 2), ("A1:C4", Some(true), 3)] {
            let g = with_data(&l, &of(&l, k), 0, Range::read(r).unwrap(), by).unwrap();
            e.set_chart(&mut l, 0, k, &g).unwrap();
            assert_eq!(codes(&mut e, &l), vec!["#,##0.0"; n], "{r}");
        }
        e.style(&mut l, 0, Range::read("B2:C5").unwrap(), &|_, _| vec![crate::Restyle::Format("0%".into())]).unwrap();
        assert_eq!(codes(&mut e, &l), ["0%"; 3]);
        // Also with nothing in the first cell, and once undone.
        let (mut l, mut e) = book();
        e.write(&mut l, 0, vec![(1, 1, String::new())]).unwrap();
        e.insert_chart(&mut l, 0, Range::read("A1:B5").unwrap(), 2).unwrap();
        assert_eq!(codes(&mut e, &l), ["General"]);
        e.style(&mut l, 0, Range::read("B2:B2").unwrap(), &|_, _| vec![crate::Restyle::Format("0%".into())]).unwrap();
        assert_eq!(codes(&mut e, &l), ["0%"]);
        e.undo(&mut l, false).unwrap();
        assert_eq!(codes(&mut e, &l), ["General"]);
    }
    /// Words where a chart has its numbers across are counted, also once numbers written over them are undone.
    #[test]
    fn words_across_are_counted_again() {
        let (mut l, mut e) = book();
        e.write(&mut l, 0, (1..5).map(|f| (f, 0, (f * 10).to_string())).collect()).unwrap();
        e.insert_chart(&mut l, 0, Range::read("A1:B5").unwrap(), preset::SCATTER).unwrap();
        let across = |e: &mut Editor, l: &Workbook| {
            let x = String::from_utf8(ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap().part("xl/charts/chart1.xml").unwrap()).unwrap();
            let x = x.split("<c:xVal>").nth(1).unwrap().split("</c:xVal>").next().unwrap().to_string();
            x.split("<c:v>").skip(1).map(|t| t.split('<').next().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(across(&mut e, &l), ["10", "20", "30", "40"]);
        e.write(&mut l, 0, (1..5).map(|f| (f, 0, format!("w{f}"))).collect()).unwrap();
        assert_eq!(across(&mut e, &l), ["1", "2", "3", "4"]);
        e.undo(&mut l, false).unwrap();
        assert_eq!(across(&mut e, &l), ["10", "20", "30", "40"]);
        e.undo(&mut l, true).unwrap();
        assert_eq!(across(&mut e, &l), ["1", "2", "3", "4"]);
        e.undo(&mut l, false).unwrap();
        e.write(&mut l, 0, vec![(2, 0, String::new())]).unwrap();
        assert_eq!(across(&mut e, &l), ["10", "30", "40"]);
    }
    /// The cells of the chart have formulas, and what changes is what they ask for: opened again, so
    /// that nothing is known to be of this session.
    #[test]
    fn what_is_saved_follows_the_formulas() {
        let (mut l, mut e) = book();
        e.write(&mut l, 0, vec![(0, 5, "Doble".into()), (1, 5, "=H2*2".into()), (2, 5, "=F2+1".into()), (1, 7, "5".into())]).unwrap();
        let k = e.insert_chart(&mut l, 0, Range::read("F1:F3").unwrap(), preset::COLUMNS).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        assert_eq!(of(&l, k).groups[0].series[0].values, [Some(10.), Some(11.)]);
        e.write(&mut l, 0, vec![(1, 7, "50".into())]).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let n = q.names().find(|n| n.starts_with("xl/charts/chart")).unwrap().to_string();
        let x = String::from_utf8(q.part(&n).unwrap()).unwrap();
        assert!(x.contains(">100<") && x.contains(">101<") && !x.contains(">11<"), "{x}");
    }
    /// The file says what the chart shows, and not what its cells had when it was made.
    #[test]
    fn what_is_saved_follows_the_cells() {
        let (mut l, mut e) = book();
        let k = e.insert_chart(&mut l, 0, Range::read("A1:B5").unwrap(), preset::COLUMNS).unwrap();
        let x = |e: &mut Editor, l: &Workbook| {
            let mut q = ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap();
            let n = q.names().find(|n| n.starts_with("xl/charts/chart")).unwrap().to_string();
            String::from_utf8(q.part(&n).unwrap()).unwrap()
        };
        let first = x(&mut e, &l);
        assert_eq!(x(&mut e, &l), first);
        e.write(&mut l, 0, vec![(0, 1, "Compras".into()), (1, 1, "77".into()), (2, 1, "".into())]).unwrap();
        let now = of(&saved(&l, &mut e), k);
        let s = &now.groups[0].series[0];
        assert_eq!((s.name.as_str(), s.values[0], s.values[1]), ("Compras", Some(77.), None));
        assert!(x(&mut e, &l).contains(">Compras<") && !x(&mut e, &l).contains(">Ventas<"));
        // With rows out of sight it is left as it was.
        e.show_rows(&mut l, 0, true, &[(2, 2)], false).unwrap();
        e.write(&mut l, 0, vec![(1, 1, "88".into())]).unwrap();
        assert!(x(&mut e, &l).contains(">77<"));
    }
    /// A small file whose chart asks thousands of times for thousands of cells.
    #[test]
    fn a_chart_that_asks_for_too_many_cells_does_not_hang_the_saving() {
        for long in [1, 30_000] {
            let (mut l, mut e) = book();
            e.insert_chart(&mut l, 0, Range::read("A1:B5").unwrap(), preset::COLUMNS).unwrap();
            e.write(&mut l, 0, (0..100).map(|f| (f, 5, "x".repeat(long))).collect()).unwrap();
            let part = e.package.names().find(|n| n.starts_with("xl/charts/chart")).unwrap().to_string();
            let x = String::from_utf8(e.package.part(&part).unwrap()).unwrap();
            let sheet = l.sheets[0].name.clone();
            let one = format!("<c:tx><c:strRef><c:f>'{sheet}'!$F$1:$F$20000</c:f><c:strCache><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>was</c:v></c:pt></c:strCache></c:strRef></c:tx>");
            let at = x.find("<c:ser>").unwrap();
            let ser = format!("<c:ser><c:idx val=\"9\"/><c:order val=\"9\"/>{one}</c:ser>");
            e.package.set(&part, [&x[..at], &ser.repeat(4000), &x[at..]].concat().into_bytes());
            let t = testdir::CpuTimer::start();
            e.refresh_charts(&l).unwrap();
            assert!(t.elapsed().as_secs_f64() < 20., "{:?}", t.elapsed());
            let y = e.package.part(&part).unwrap();
            assert!(y.len() < 100 << 20, "{}", y.len());
            // The first ones follow their cells and the last ones are as they were.
            let y = String::from_utf8(y).unwrap();
            assert!(y.contains("<c:ptCount val=\"20000\"/>") && y.matches("<c:v>was</c:v>").count() > 3000);
        }
    }
    /// The labels that are in cells: what is inside of their extension is not of it, and Excel does not read a
    /// file that says so.
    #[test]
    fn the_labels_that_are_in_cells_follow_them() {
        let (mut l, mut e) = book();
        e.insert_chart(&mut l, 0, Range::read("A1:B5").unwrap(), preset::COLUMNS).unwrap();
        let part = e.package.names().find(|n| n.starts_with("xl/charts/chart")).unwrap().to_string();
        let x = String::from_utf8(e.package.part(&part).unwrap()).unwrap();
        let sheet = l.sheets[0].name.clone();
        let labels = format!("<c:extLst><c:ext uri=\"{{02D57815-91ED-43cb-92C2-25804820EDAC}}\" xmlns:c15=\"http://schemas.microsoft.com/office/drawing/2012/chart\"><c15:datalabelsRange><c15:f>'{sheet}'!$F$1:$F$2</c15:f><c15:dlblRangeCache><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>a</c:v></c:pt></c15:dlblRangeCache></c15:datalabelsRange></c:ext></c:extLst>");
        let at = x.find("</c:ser>").unwrap();
        e.package.set(&part, [&x[..at], &labels, &x[at..]].concat().into_bytes());
        e.write(&mut l, 0, vec![(0, 5, "one".into()), (1, 5, "two".into())]).unwrap();
        e.refresh_charts(&l).unwrap();
        let y = String::from_utf8(e.package.part(&part).unwrap()).unwrap();
        let want = "<c15:dlblRangeCache><c:ptCount val=\"2\"/><c:pt idx=\"0\"><c:v>one</c:v></c:pt><c:pt idx=\"1\"><c:v>two</c:v></c:pt></c15:dlblRangeCache>";
        assert!(y.contains(want), "{y}");
    }
    /// How long the charts take of a saving.
    #[test]
    #[ignore = "it measures"]
    fn the_cost_of_the_charts() {
        let (mut l, mut e) = book();
        e.write(&mut l, 0, (0..2000).flat_map(|f| (0..6).map(move |c| (f, c, if f == 0 { format!("C{c}") } else { (f * 7 + c).to_string() }))).collect()).unwrap();
        for k in 0..30 {
            e.insert_chart(&mut l, 0, Range::read(["A1:F13", "A1:F100"][k % 2]).unwrap(), preset::COLUMNS).unwrap();
        }
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        e = Editor::from_package(q).unwrap();
        for k in 0..6 {
            // First outside the charts and then in all of them.
            e.write(&mut l, 0, vec![(1, if k < 3 { 9 } else { 1 }, k.to_string())]).unwrap();
            e.dump(&l).unwrap();
            let t = testdir::CpuTimer::start();
            e.refresh_charts(&l).unwrap();
            let charts = t.elapsed();
            let t = testdir::CpuTimer::start();
            e.bytes(&l).unwrap();
            eprintln!("30 charts: {charts:?} of a saving of {:?}", t.elapsed() + charts);
        }
    }
    /// Opened from a file: the charts whose cells change follow them, wherever these are, and so
    /// do all of them when rows move.
    #[test]
    fn an_opened_workbook_follows_its_cells_too() {
        let (mut l, mut e) = book();
        e.insert_chart(&mut l, 0, Range::read("A1:B5").unwrap(), preset::COLUMNS).unwrap();
        let b = e.bytes(&l).unwrap();
        let after = |f: &dyn Fn(&mut Editor, &mut Workbook)| {
            let mut q = ooxml::Package::from_bytes(b.clone()).unwrap();
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let mut e = Editor::from_package(q).unwrap();
            f(&mut e, &mut l);
            let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            let n = q.names().find(|n| n.starts_with("xl/charts/chart")).unwrap().to_string();
            (String::from_utf8(q.part(&n).unwrap()).unwrap(), e.package.changes.values().any(|c| c.0 == n))
        };
        let (was, changed) = after(&|e, l| e.write(l, 0, vec![(20, 9, "1".into())]).map(|_| ()).unwrap());
        assert!(!changed);
        assert!(after(&|e, l| e.write(l, 0, vec![(1, 1, "777".into())]).map(|_| ()).unwrap()).0.contains(">777<"));
        // Through a formula, and with rows that go.
        let formula = after(&|e, l| {
            e.write(l, 0, vec![(1, 1, "=J30*2".into())]).unwrap();
            e.write(l, 0, vec![(29, 9, "333".into())]).unwrap();
        });
        assert!(formula.0.contains(">666<"));
        let gone = after(&|e, l| e.remove_rows(l, 0, 1, 1).unwrap());
        assert!(gone.1 && gone.0 != was);
    }
    #[test]
    fn every_kind_from_its_cells() {
        let (mut l, mut e) = book();
        for kind in 0..preset::COUNT {
            let k = e.insert_chart(&mut l, 0, Range::read("A1:E5").unwrap(), kind).unwrap();
            let g = of(&l, k);
            assert_eq!((preset::kind_of(&g), g.series().next().unwrap().values.len()), (kind, 4));
            // What the cells say now is what it had.
            let n = l.refreshed_chart(&g, 0);
            assert!(n.series().zip(g.series()).all(|(a, b)| a.values == b.values && a.xs == b.xs && a.sizes == b.sizes && a.name == b.name), "{kind}");
        }
        let m = saved(&l, &mut e);
        assert_eq!(m.sheets[0].objects.len(), preset::COUNT);
        let b = of(&m, preset::BUBBLES);
        // The names, then X, Y and size.
        assert_eq!((b.groups[0].series.len(), &b.groups[0].series[0].xs[..], &b.groups[0].series[0].sizes[..]), (2, &[20., 30., 40., 50.][..], &[3., 5., 1., 2.][..]));
        assert!(e.insert_chart(&mut l, 0, Range::read("A1:C5").unwrap(), preset::STOCK).is_err());
    }
}
