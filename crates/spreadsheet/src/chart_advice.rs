//! The charts that suit some data best, to choose one by how it looks.
use crate::edit::{Editor, R};
use crate::edit_chart::{chart_from, chart_of_many, dressed};
use crate::pivot::{Data, Definition, Function};
use crate::objects::CHARTS;
use crate::{Kind as Cell, Range, Sheet, Workbook};
use ooxml::chart::preset::{AREAS, BARS, COLUMNS, COMBINED, LINES, PIE, SCATTER};
use ooxml::chart::{preset, Chart, Grouping, Series};
use ooxml::light_sort::LightSort as _;
use std::collections::{HashMap, HashSet};

/// Width of a new chart, to draw a sample of it.
pub const WIDTH: f32 = crate::objects::SIZE.0 as f32;
/// At most, and at least if so many suit.
const MANY: usize = 4;
/// From so many points on, bars are too thin.
const CROWDED: usize = 12;
/// More slices than these are not told apart.
const SLICES: usize = 7;
/// A name longer than this does not fit under its column.
const LONG: usize = 14;
/// A series so many times bigger than another one leaves it flat.
const APART: f64 = 8.;

/// The chart to choose from is made with these points at most: it is seen small.
const SAMPLE: usize = 400;
/// The items that a field can have to add up by it, and those of the one with a series for each.
const ITEMS: std::ops::RangeInclusive<usize> = 2..=40;
const SERIES: usize = 6;

/// A chart to choose: how it is called, its kind in `objects::CHARTS`, and a sample of it.
#[derive(Clone, Debug)]
pub struct Advice {
    pub name: &'static str,
    pub kind: usize,
    pub chart: Chart,
    /// Of a list that repeats its names: the pivot table that adds it up, what its value is called
    /// and by which fields.
    pub adds: Option<(Box<Definition>, String, Vec<String>)>,
    look: What,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    Kind(usize),
    Stacked,
    /// Columns, and a line measured on an axis of its own.
    TwoAxes,
}
impl What {
    /// What its kind does not say.
    fn put(self, g: &mut Chart) {
        match self {
            What::Kind(_) => {}
            What::Stacked => g.groups.iter_mut().for_each(|q| {
                q.grouping = Grouping::Yes;
                q.overlap = 100;
            }),
            What::TwoAxes => {
                let last = g.series().count().saturating_sub(1);
                preset::set_secondary(g, last, true);
            }
        }
    }
}
/// What has to be known of all the points, and not only of a sample.
struct Facts {
    points: usize,
    /// None of them is below zero.
    positive: bool,
    /// The biggest one of each series, without its sign.
    tops: Vec<f64>,
}
impl Facts {
    fn of(g: &Chart) -> Facts {
        let tops = g.series().map(|s| s.values.iter().flatten().fold(0f64, |a, v| a.max(v.abs()))).collect();
        Facts { points: g.series().map(|s| s.values.len()).max().unwrap_or(0), positive: g.series().flat_map(|s| s.values.iter().flatten()).all(|v| *v >= 0.), tops }
    }
    /// Of the cells its series are of.
    fn of_cells(l: &Workbook, h: &Sheet, g: &Chart) -> Facts {
        let mut o = Facts { points: 0, positive: true, tops: vec![] };
        for r in g.series().map(|s| s.refs[2].as_deref().and_then(Range::read)) {
            let mut top = 0f64;
            if let Some(r) = r {
                o.points = o.points.max(((r.f1 - r.f0 + 1) as usize).max((r.c1 - r.c0 + 1) as usize));
                for v in h.in_range(r).filter_map(|x| l.number(x.1)).filter(|v| v.is_finite()) {
                    top = top.max(v.abs());
                    o.positive &= v >= 0.;
                }
            }
            o.tops.push(top);
        }
        o
    }
}
/// Whether some names follow one another, so that a line between them says something: the months, some
/// numbers up, or no names at all.
fn follows(names: &[String]) -> bool {
    let texts: Vec<Option<&str>> = names.iter().map(|t| Some(t.as_str())).collect();
    if let Some(Some(p)) = crate::fill::places(&texts).map(|v| v.into_iter().collect::<Option<Vec<u32>>>()) {
        // From the last one to the first.
        return p.windows(2).all(|w| w[0] < w[1] || w[1] == 0 && w[0] > 0);
    }
    let numbers: Option<Vec<f64>> = names.iter().map(|t| t.trim().replace(',', ".").parse().ok()).collect();
    names.iter().all(|t| t.trim().is_empty()) || numbers.is_some_and(|v| v.windows(2).all(|w| w[0] < w[1]))
}
/// What suits a chart of columns with that data. `free` is that it can be of any kind, and not only
/// of those that a pivot table has.
fn choose(g: &Chart, facts: &Facts, free: bool) -> Vec<What> {
    use What::*;
    let series: Vec<_> = g.series().collect();
    let Some(first) = series.first() else { return vec![] };
    let Facts { points, positive, .. } = *facts;
    let mut v = vec![];
    if free && first.categories.is_empty() && series.len() > 1 && points > 2 {
        v.extend([Kind(SCATTER), Kind(LINES), Kind(COLUMNS)]);
        return v;
    }
    if let [a, b] = facts.tops[..] {
        if a.min(b) > 0. && a.max(b) / a.min(b) >= APART {
            v.push(TwoAxes);
        }
    }
    if !first.dates.is_empty() || points > CROWDED && follows(&first.categories) {
        v.push(Kind(LINES));
        v.push(if series.len() > 1 { Kind(COLUMNS) } else { Kind(AREAS) });
        // Below zero they cannot be one over another.
        if series.len() == 1 || positive {
            v.push(if series.len() > 1 { Stacked } else { Kind(COLUMNS) });
        }
        v.push(Kind(BARS));
        return v;
    }
    let long = first.categories.iter().any(|c| c.chars().count() > LONG);
    v.extend(if long || points > CROWDED { [Kind(BARS), Kind(COLUMNS)] } else { [Kind(COLUMNS), Kind(BARS)] });
    if series.len() > 1 {
        if positive {
            v.insert(v.len() - 1, Stacked);
        }
    } else {
        let mut names: Vec<_> = first.categories.iter().map(|c| c.trim().to_lowercase()).collect();
        names.sort_unstable();
        names.dedup();
        if positive && (2..=SLICES).contains(&points) && names.len() == points && first.values.iter().flatten().any(|v| *v > 0.) {
            v.insert(v.len() - 1, Kind(PIE));
        }
    }
    v.push(Kind(LINES));
    v
}
/// Those of them that can be made, with `make` for each kind and what all its points say.
fn advise(free: bool, facts: &dyn Fn(&Chart) -> Facts, make: &dyn Fn(usize) -> R<Chart>) -> R<Vec<Advice>> {
    let of = |look: What| -> R<Advice> {
        let (name, kind) = match look {
            What::Kind(k) => (CHARTS[k], k),
            What::Stacked => ("Columnas apiladas", COLUMNS),
            What::TwoAxes => ("Columnas y líneas, con dos ejes", COMBINED),
        };
        let mut chart = make(kind)?;
        look.put(&mut chart);
        Ok(Advice { name, kind, chart, look, adds: None })
    };
    let g = make(COLUMNS)?;
    Ok(choose(&g, &facts(&g), free).into_iter().filter_map(|w| of(w).ok()).take(MANY).collect())
}
/// How many items a column of texts has, or nothing if it has too many or something else.
fn different(l: &Workbook, h: &Sheet, r: Range) -> Option<usize> {
    let (mut shared, mut others) = (HashSet::new(), HashSet::new());
    for (_, x) in h.in_range(r) {
        match x.kind {
            Cell::Blank => {}
            Cell::SharedStr if !x.formula => drop(shared.insert(x.datum)),
            Cell::SharedStr | Cell::Inline => drop(others.insert(l.raw(h, x).to_lowercase())),
            _ => return None,
        }
        if shared.len() + others.len() > *ITEMS.end() {
            return None;
        }
    }
    Some(shared.len() + others.len())
}

impl Workbook {
    /// The charts that suit those cells best, the first one most of all.
    pub fn advised_charts(&self, i: usize, v: &[Range]) -> R<Vec<Advice>> {
        let h = self.sheets.get(i).ok_or("No existe esa hoja")?;
        let v = crate::objects::within(h, v);
        let plain = advise(true, &|g| Facts::of_cells(self, h, g), &|k| chart_from(self, h, &v, k, SAMPLE as u32));
        let mut out = if let [r] = v[..] { self.advised_sums(i, h, r) } else { vec![] };
        match plain {
            Ok(x) => out.extend(x),
            Err(e) if out.is_empty() => return Err(e),
            Err(_) => {}
        }
        Ok(out)
    }
    /// A list with the same names again and again is not to be drawn row by row: what suits it is to
    /// add it up by the fields with the fewest items.
    fn advised_sums(&self, sheet: usize, h: &Sheet, r: Range) -> Vec<Advice> {
        let rows = (r.f1 - r.f0) as usize;
        if rows < 2 * ITEMS.start() || (r.c1 - r.c0) as usize >= crate::pivot::MAX_FIELDS as usize {
            return vec![];
        }
        let text = |f: u32, c: u32| h.cell(f, c).is_some_and(|x| matches!(x.kind, Cell::SharedStr | Cell::Inline));
        let column = |c: u32| Range { f0: r.f0 + 1, f1: r.f1, c0: c, c1: c };
        let date = |x: &crate::Cell| self.styles.format(x.style).is_date();
        if !(r.c0..=r.c1).all(|c| text(r.f0, c)) {
            return vec![];
        }
        // With each row told apart by its name, it is already added up.
        if text(r.f0 + 1, r.c0) {
            let mut names = HashSet::new();
            if h.in_range(column(r.c0)).filter(|x| x.1.kind != Cell::Blank).all(|(_, x)| names.insert(self.raw(h, x).to_lowercase())) {
                return vec![];
            }
        }
        // The last column of numbers, that is where the results are; years and dates are not.
        let numbers = |c: u32| {
            let mut v = h.in_range(Range { f1: r.f1.min(r.f0 + 200), ..column(c) }).filter(|x| x.1.kind != Cell::Blank).peekable();
            let mut years = true;
            v.peek().is_some() && v.all(|(_, x)| {
                let n = self.number(x);
                years &= n.is_some_and(|n| n.fract() == 0. && (1900. ..=2100.).contains(&n));
                x.kind == Cell::Num && !date(x) && n.is_some()
            }) && !years
        };
        let Some(value) = (r.c0..=r.c1).rev().find(|c| numbers(*c)) else { return vec![] };
        let mut by: Vec<(usize, usize)> = (r.c0..=r.c1).filter(|c| *c != value).filter_map(|c| Some((different(self, h, column(c))?, (c - r.c0) as usize))).filter(|x| ITEMS.contains(&x.0) && x.0 * 2 <= rows).collect();
        by.light_sort();
        let mut out = vec![];
        let mut add = |rows: usize, columns: Option<usize>| {
            let mut d = Definition::fresh(sheet, r);
            (d.rows, d.columns, d.values) = (vec![rows], columns.into_iter().collect(), vec![Data::new((value - r.c0) as usize, Function::Sum)]);
            out.extend(self.sum_of(d));
        };
        if let Some(a) = by.first() {
            add(a.1, None);
            if let Some(b) = by.get(1).filter(|_| a.0 <= SERIES) {
                add(b.1, Some(a.1));
            }
        }
        out
    }
    /// The chart of columns of a new pivot table with a field in the rows, and maybe another one in
    /// the columns.
    fn sum_of(&self, d: Definition) -> Option<Advice> {
        let calc = crate::pivot::compute(self, &d).ok()?;
        let title = crate::pivot::titles(self, &d).swap_remove(0);
        let items = |f: usize| calc.items.get(&f).map(|v| v.iter().map(|i| i.text()).collect::<Vec<_>>());
        let (points, series) = (items(d.rows[0])?, d.columns.first().map_or_else(|| Some(vec![title.clone()]), |f| items(*f))?);
        // Where each one is: the labels say it.
        let place: HashMap<(usize, &str), (u32, u32)> = calc.labels.iter().map(|(at, (f, k))| ((*f, k.as_str()), *at)).collect();
        let at = |f: usize| -> Option<Vec<(u32, u32)>> { calc.items.get(&f)?.iter().map(|i| place.get(&(f, i.key().as_str())).copied()).collect() };
        let rows = at(d.rows[0])?;
        let cols: Vec<u32> = match d.columns.first() {
            Some(f) => at(*f)?.iter().map(|x| x.1).collect(),
            None => vec![1],
        };
        let numbers: HashMap<(u32, u32), f64> = calc.cells.iter().filter_map(|x| if let crate::eval::Value::Num(n) = x.2 { Some(((x.0, x.1), n)) } else { None }).collect();
        let made = |name: &String, c: &u32| Series { name: name.clone(), categories: points.clone(), values: rows.iter().map(|p| numbers.get(&(p.0, *c)).copied()).collect(), ..Default::default() };
        let kind = if points.iter().any(|c| c.chars().count() > LONG) || points.len() > CROWDED && !follows(&points) { BARS } else { COLUMNS };
        let chart = dressed(self, kind, None, series.iter().zip(&cols).map(|(n, c)| made(n, c)).collect(), Some((title.clone(), String::new())));
        let names = crate::pivot::fields(self, &d);
        let by = d.rows.iter().chain(&d.columns).filter_map(|f| names.get(*f).cloned()).collect();
        Some(Advice { name: CHARTS[kind], kind, chart, look: What::Kind(kind), adds: Some((Box::new(d), title, by)) })
    }
}
/// Leaves only some of the points of a chart with many.
fn thin(g: &mut Chart) {
    let every = g.series().map(|s| s.values.len()).max().unwrap_or(0).div_ceil(SAMPLE);
    if every > 1 {
        let gone = g.series().map(|s| Some((0..s.values.len()).map(|i| i % every > 0).collect())).collect();
        crate::chart_visible::without(g, &gone);
    }
}
impl Editor {
    /// Puts one of them beside its data, or beside a new pivot table that adds it up. Returns its
    /// sheet and its number there.
    pub fn insert_advised(&mut self, l: &mut Workbook, i: usize, v: &[Range], a: &Advice) -> R<(usize, usize)> {
        let r = self.chart_data(l, i, v)?;
        if let Some((d, ..)) = &a.adds {
            return self.whole(l, (d.sheet + 1, Range::single(0, 0)), |e, l| {
                let (i, _) = e.unrecorded(|e| e.create_pivot(l, d, crate::Target::NewSheet))?;
                let k = l.sheets[i].pivots.len().saturating_sub(1);
                Ok((i, e.unrecorded(|e| e.insert_pivot_chart(l, i, k, a.kind))?))
            });
        }
        // What was seen had only some of the points.
        let mut g = chart_of_many(l, &l.sheets[i], &crate::objects::within(&l.sheets[i], v), a.kind)?;
        a.look.put(&mut g);
        Ok((i, self.add_chart(l, i, r, &g)?))
    }
    /// The same for a pivot table, whose charts follow it.
    pub fn advised_pivot_charts(&mut self, l: &Workbook, i: usize, k: usize) -> R<Vec<Advice>> {
        let (r, columns) = self.pivot_plotted(l, i, k)?;
        advise(false, &Facts::of, &|kind| {
            let mut g = crate::pivot_charts::named_chart(l, i, r, &columns, kind)?;
            g.pivot = Some(String::new());
            // To be seen here as the sheet draws it.
            let gone = l.hidden_points(&g, i);
            crate::chart_visible::without(&mut g, &gone);
            Ok(g)
        }).map(|mut v| {
            v.iter_mut().for_each(|a| thin(&mut a.chart));
            v
        })
    }
    pub fn insert_advised_pivot(&mut self, l: &mut Workbook, i: usize, k: usize, a: &Advice) -> R<usize> {
        let at = l.sheets.get(i).and_then(|h| h.pivots.get(k)).copied().ok_or("No se encuentra la tabla dinámica")?;
        self.whole(l, (i, at), |e, l| {
            let o = e.unrecorded(|e| e.insert_pivot_chart(l, i, k, a.kind))?;
            if let Some(mut g) = l.sheets[i].chart(o).map(|g| (**g).clone()) {
                a.look.put(&mut g);
                e.unrecorded(|e| e.set_chart(l, i, o, &g))?;
            }
            Ok(o)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn advised(rows: &[&str], r: &str) -> Vec<&'static str> {
        let b = crate::blank::template("Data").write().unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        e.write(&mut l, 0, rows.iter().enumerate().flat_map(|(f, r)| r.split(';').enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        let r = [Range::read(r).unwrap()];
        let v = l.advised_charts(0, &r).unwrap();
        // Each is seen as it will be.
        for a in &v {
            let (i, k) = e.insert_advised(&mut l, 0, &r, a).unwrap();
            let g = l.sheets[i].chart(k).unwrap();
            let shape = |g: &Chart| g.groups.iter().map(|q| (q.kind, q.grouping, q.overlap, q.secondary, q.series.len())).collect::<Vec<_>>();
            assert_eq!(shape(g), shape(&a.chart), "{}", a.name);
        }
        let l2 = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(l2.sheets.iter().map(|h| h.charts().count()).sum::<usize>(), v.len());
        v.iter().map(|a| a.name).collect()
    }
    #[test]
    fn by_what_the_data_is() {
        assert_eq!(advised(&["Zone;Sales", "North;3", "South;5", "East;1"], "A1:B4"), ["Columnas", "Circular", "Barras", "Líneas"]);
        // A loss or a name twice is no slice.
        assert_eq!(advised(&["Zone;Sales", "North;3", "South;-5", "East;1"], "A1:B4"), ["Columnas", "Barras", "Líneas"]);
        assert_eq!(advised(&["Zone;Sales", "North;3", "North;5", "East;1"], "A1:B4"), ["Columnas", "Barras", "Líneas"]);
        assert_eq!(advised(&["Zone;Sales", "The whole of the north;3", "South;5", "East;1"], "A1:B4")[0], "Barras");
        assert_eq!(advised(&["Zone;Sales;Costs", "North;3;2", "South;5;4", "East;1;1"], "A1:C4"), ["Columnas", "Columnas apiladas", "Barras", "Líneas"]);
        assert_eq!(advised(&["Zone;Sales;Costs", "North;3;200", "South;5;400", "East;1;100"], "A1:C4")[0], "Columnas y líneas, con dos ejes");
        assert_eq!(advised(&["Height;Weight", "150;50", "170;70", "180;80"], "A1:B4"), ["Dispersión", "Líneas", "Columnas"]);
        assert_eq!(advised(&["Day;Sales", "2026-01-01;3", "2026-01-02;5", "2026-01-03;1"], "A1:B4"), ["Líneas", "Áreas", "Columnas", "Barras"]);
        let l = Workbook::from_package(&mut crate::blank::template("Data"), &mut |_| {}).unwrap();
        assert!(l.advised_charts(0, &[Range::read("A1:B4").unwrap()]).is_err());
    }
    /// A list that repeats its names is added up first, in a table of its own and in one step.
    #[test]
    fn lists_are_added_up() {
        let mut rows = vec!["Zone;Month;Fruit;Year;Sales".to_string()];
        rows.extend((0..60).map(|i| format!("{};M{:02};F{};{};{}", ["North", "South", "East"][i % 3], i % 12 + 1, i % 25, 2020 + i % 2, i + 1)));
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        assert_eq!(advised(&rows, "A1:E61").len(), 5 + 1);
        let (mut l, mut e) = crate::pivot::tests::workbook(&rows);
        let r = [Range::read("A1:E61").unwrap()];
        let v = l.advised_charts(0, &r).unwrap();
        let by: Vec<_> = v.iter().filter_map(|a| a.adds.as_ref().map(|x| (x.1.as_str(), x.2.join("+")))).collect();
        assert_eq!(by, [("Suma de Sales", "Zone".to_string()), ("Suma de Sales", "Month+Zone".to_string())]);
        assert!(v[2..].iter().all(|a| a.adds.is_none()));
        for a in &v[..2] {
            let (i, k) = e.insert_advised(&mut l, 0, &r, a).unwrap();
            assert_eq!((i, l.sheets.len(), l.sheets[1].pivots().len()), (1, 2, 1));
            // What was seen is what there is.
            let g = l.refreshed_chart(l.sheets[1].chart(k).unwrap(), 1);
            let look = |g: &Chart| g.series().map(|s| (s.name.clone(), s.categories.clone(), s.values.clone())).collect::<Vec<_>>();
            assert_eq!(look(&g), look(&a.chart));
            e.undo(&mut l, false).unwrap();
            assert_eq!((l.sheets.len(), l.sheets[0].objects.len(), l.sheets[0].cell(1, 4).is_some()), (1, 0, true));
        }
        // A name for each row is not a list to add up.
        assert!(!advised(&["Zone;Kind;Sales", "a;x;1", "b;y;2", "c;x;3", "d;y;4", "e;x;5"], "A1:C6").is_empty());
        let (l, _) = crate::pivot::tests::workbook(&["Zone;Kind;Sales", "a;x;1", "b;y;2", "c;x;3", "d;y;4", "e;x;5"]);
        assert!(l.advised_charts(0, &[Range::read("A1:C6").unwrap()]).unwrap().iter().all(|a| a.adds.is_none()));
    }
    /// With many points only some are seen, but what is chosen is by all of them, and all are put.
    /// A line only joins what goes one after another; a list of sales is added up by its names.
    #[test]
    fn many_names_are_not_a_line() {
        let with = |f: &dyn Fn(usize) -> String| {
            let rows: Vec<String> = std::iter::once("Name;Sales".to_string()).chain((0..16).map(|i| format!("{};{}", f(i), i * 7 % 11 + 1))).collect();
            advised(&rows.iter().map(String::as_str).collect::<Vec<_>>(), "A1:B17")
        };
        let names = ["Oak", "Ash", "Elm", "Fir", "Yew", "Bay", "Box", "Fig", "Gum", "Ivy", "Nut", "Tea", "Asp", "Sal", "Koa", "Ume"];
        assert_eq!(with(&|i| names[i].into()), ["Barras", "Columnas", "Líneas"]);
        let months = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
        assert_eq!(with(&|i| months[i % 12].into())[0], "Líneas");
        let mut rows = vec!["Date;Seller;Zone;Sales".to_string()];
        rows.extend((0..140).map(|i| { let (y, m, d, _) = ooxml::format::date(46_000 + 2 * i as i64, false); format!("{y}-{m:02}-{d:02};S{};{};{}", i % 5, ["North", "South"][i % 2], i + 1) }));
        let (l, _) = crate::pivot::tests::workbook(&rows.iter().map(String::as_str).collect::<Vec<_>>());
        let v = l.advised_charts(0, &[Range::read("A1:D141").unwrap()]).unwrap();
        assert_eq!(v[0].adds.as_ref().map(|x| x.2.clone()), Some(vec!["Zone".to_string()]));
    }
    #[test]
    fn months_go_in_their_order() {
        let rows = ["Mes;Uds", "abr;4", "feb;2", "mar;3", "ene;1", "feb;2", "abr;1", "mar;5", "ene;9"];
        let (l, _) = crate::pivot::tests::workbook(&rows);
        let v = l.advised_charts(0, &[Range::read("A1:B9").unwrap()]).unwrap();
        assert!(v.iter().any(|a| a.chart.series().any(|s| s.categories == ["ene", "feb", "mar", "abr"])), "{:?}", v.iter().map(|a| a.chart.series().map(|s| s.categories.clone()).collect::<Vec<_>>()).collect::<Vec<_>>());
    }
    #[test]
    fn many_points() {
        let mut rows = vec!["Day;One;Two".to_string()];
        rows.extend((0..3000).map(|i| format!("{};{};{}", { let (y, m, d, _) = ooxml::format::date(40000 + i, false); format!("{y}-{m:02}-{d:02}") }, i % 7, if i == 1501 { -900 } else { i % 5 })));
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        let (mut l, mut e) = crate::pivot::tests::workbook(&rows);
        let r = [Range::read("A1:C3001").unwrap()];
        let v = l.advised_charts(0, &r).unwrap();
        assert_eq!(v.iter().map(|a| a.name).collect::<Vec<_>>(), ["Columnas y líneas, con dos ejes", "Líneas", "Columnas", "Barras"]);
        assert!(v.iter().all(|a| a.chart.series().all(|s| (300..=SAMPLE).contains(&s.values.len()) && s.dates.len() == s.values.len())));
        let (_, k) = e.insert_advised(&mut l, 0, &r, &v[1]).unwrap();
        assert!(l.sheets[0].chart(k).unwrap().series().all(|s| s.values.len() == 3000));
    }
    /// `cargo test --release -p spreadsheet time_advised -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn time_advised() {
        // As many as a chart takes, and a long list that is added up.
        for (kind, rows) in [("points", 19_999), ("list", 600_000)] {
            let (mut l, mut e) = crate::pivot::tests::workbook(&["Zone;One;Two"]);
            for k in 0..rows / 100_000 + 1 {
                let v = (0..(rows - k * 100_000).min(100_000)).flat_map(|i| {
                    let f = k * 100_000 + i;
                    let first = if kind == "list" { ["North", "South", "East", "West"][f * 7 / 3 % 4].to_string() } else { format!("Point {f}") };
                    [first, if kind == "list" { ["Pears", "Kiwis", "Plums"][f / 5 % 3].to_string() } else { (f % 977).to_string() }, (f % 1013).to_string()].into_iter().enumerate().map(move |(c, t)| (f as u32 + 1, c as u32, t))
                });
                e.write(&mut l, 0, v.collect()).unwrap();
            }
            let b = e.bytes(&l).unwrap();
            let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
            let mut e = Editor::new(b, false).unwrap();
            let r = [Range { f0: 0, c0: 0, f1: rows as u32, c1: 2 }];
            let t = std::time::Instant::now();
            let v = l.advised_charts(0, &r).unwrap();
            println!("{kind}: {:?} {:?}", t.elapsed(), v.iter().map(|a| a.name).collect::<Vec<_>>());
            let t = std::time::Instant::now();
            for _ in 0..100 {
                std::hint::black_box(v[0].chart.clone());
            }
            println!("  a copy: {:?}", t.elapsed() / 100);
            let t = std::time::Instant::now();
            e.insert_advised(&mut l, 0, &r, &v[0]).unwrap();
            println!("  put: {:?}", t.elapsed());
        }
    }
}
