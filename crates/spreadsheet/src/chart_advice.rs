//! The charts that suit some data best, to choose one by how it looks.
use crate::edit::{Editor, R};
use crate::edit_chart::{chart, chart_of_many};
use crate::objects::CHARTS;
use crate::{Range, Workbook};
use ooxml::chart::preset::{AREAS, BARS, COLUMNS, COMBINED, LINES, PIE, SCATTER};
use ooxml::chart::{preset, Chart, Grouping};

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

/// A chart to choose: how it is called, its kind in `objects::CHARTS`, and the chart itself.
#[derive(Clone, Debug)]
pub struct Advice {
    pub name: &'static str,
    pub kind: usize,
    pub chart: Chart,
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
/// What suits a chart of columns with that data. `free` is that it can be of any kind, and not only
/// of those that a pivot table has.
fn choose(g: &Chart, free: bool) -> Vec<What> {
    use What::*;
    let series: Vec<_> = g.series().collect();
    let Some(first) = series.first() else { return vec![] };
    let points = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let positive = series.iter().flat_map(|s| s.values.iter().flatten()).all(|v| *v >= 0.);
    let mut v = vec![];
    if free && first.categories.is_empty() && series.len() > 1 && points > 2 {
        v.extend([Kind(SCATTER), Kind(LINES), Kind(COLUMNS)]);
        return v;
    }
    let top = |s: &ooxml::chart::Series| s.values.iter().flatten().fold(0f64, |a, v| a.max(v.abs()));
    if let [a, b] = series[..] {
        let (a, b) = (top(a), top(b));
        if a.min(b) > 0. && a.max(b) / a.min(b) >= APART {
            v.push(TwoAxes);
        }
    }
    if !first.dates.is_empty() || points > CROWDED {
        v.push(Kind(LINES));
        v.push(if series.len() > 1 { Kind(COLUMNS) } else { Kind(AREAS) });
        v.push(if series.len() > 1 && positive { Stacked } else { Kind(COLUMNS) });
        v.push(Kind(BARS));
        return v;
    }
    let long = first.categories.iter().any(|c| c.chars().count() > LONG);
    v.extend(if long { [Kind(BARS), Kind(COLUMNS)] } else { [Kind(COLUMNS), Kind(BARS)] });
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
/// Those of them that can be made, with `make` for each kind.
pub(crate) fn advise(free: bool, make: &dyn Fn(usize) -> R<Chart>) -> R<Vec<Advice>> {
    let of = |look: What| -> R<Advice> {
        let (name, kind) = match look {
            What::Kind(k) => (CHARTS[k], k),
            What::Stacked => ("Columnas apiladas", COLUMNS),
            What::TwoAxes => ("Columnas y líneas, con dos ejes", COMBINED),
        };
        let mut chart = make(kind)?;
        look.put(&mut chart);
        Ok(Advice { name, kind, chart, look })
    };
    let g = make(COLUMNS)?;
    Ok(choose(&g, free).into_iter().filter_map(|w| of(w).ok()).take(MANY).collect())
}

impl Workbook {
    /// The charts that suit those cells best, the first one most of all.
    pub fn advised_charts(&self, i: usize, v: &[Range]) -> R<Vec<Advice>> {
        let h = self.sheets.get(i).ok_or("No existe esa hoja")?;
        let v = crate::objects::within(h, v);
        advise(true, &|k| if let [r] = v[..] { chart(self, h, r, k, None) } else { chart_of_many(self, h, &v, k) })
    }
}
impl Editor {
    /// Puts one of them beside its data.
    pub fn insert_advised(&mut self, l: &mut Workbook, i: usize, v: &[Range], a: &Advice) -> R<usize> {
        let r = self.chart_data(l, i, v)?;
        self.add_chart(l, i, r, &a.chart)
    }
    /// The same for a pivot table, whose charts follow it.
    pub fn advised_pivot_charts(&mut self, l: &Workbook, i: usize, k: usize) -> R<Vec<Advice>> {
        let (r, columns) = self.pivot_plotted(l, i, k)?;
        advise(false, &|kind| {
            let mut g = crate::edit_chart::chart_of_pivot(l, &l.sheets[i], r, &columns, kind)?;
            g.pivot = Some(String::new());
            // To be seen here as the sheet draws it.
            let gone = l.hidden_points(&g, i);
            crate::chart_visible::without(&mut g, &gone);
            Ok(g)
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
            let k = e.insert_advised(&mut l, 0, &r, a).unwrap();
            let g = l.sheets[0].chart(k).unwrap();
            let shape = |g: &Chart| g.groups.iter().map(|q| (q.kind, q.grouping, q.overlap, q.secondary, q.series.len())).collect::<Vec<_>>();
            assert_eq!(shape(g), shape(&a.chart), "{}", a.name);
        }
        let l2 = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(l2.sheets[0].charts().count(), v.len());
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
}
