//! What the charts of a pivot table draw of it: which of its rows are data, and what each one and
//! each column are of, from its outermost field, as levels of the categories and names of series.
use crate::{Range, Sheet, Workbook};
use ooxml::chart::Chart;
use ooxml::xml::Node;

/// Levels over the first one that a chart takes.
const MAX_LEVELS: usize = 6;

/// A row of the data.
#[derive(Clone, Copy, Debug)]
struct Row {
    /// Its levels, and those that are of the row before.
    levels: u8,
    same: u8,
    /// Neither a subtotal, nor empty, nor over the rows of its detail.
    data: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct Points {
    range: Range,
    /// First row and column of the data.
    data: (u32, u32),
    rows: Vec<Row>,
    /// Column of the label of each level of the rows.
    places: Vec<u32>,
    /// Levels of the headers of the columns.
    heads: u32,
}

impl Points {
    /// Nothing if the table does not say of each row what it is.
    pub(crate) fn read(t: &Node, range: Range) -> Option<Points> {
        let place = t.child("location")?;
        let first = |a: &str| place.num::<u32>(a).unwrap_or(1);
        let data = (range.f0.checked_add(first("firstDataRow"))?, range.c0.checked_add(first("firstDataCol"))?);
        let fields = |a: &str| t.child(a).into_iter().flat_map(|x| x.all_items("field")).filter_map(|f| f.num::<i64>("x")).take(64).collect::<Vec<_>>();
        let all: Vec<&Node> = t.child("pivotFields").map(|x| x.all_items("pivotField").collect()).unwrap_or_default();
        let no = |n: &Node, a: &str| matches!(n.attr(a), Some("0" | "false"));
        let mut at = range.c0;
        let mut places = vec![];
        for f in fields("rowFields") {
            places.push(at);
            // In compact form the next field goes in the same column.
            let together = match usize::try_from(f) {
                Ok(f) => all.get(f).is_some_and(|f| !no(f, "compact") && !no(f, "outline")),
                Err(_) => !no(t, "compactData"),
            };
            at += !together as u32;
        }
        let lines = || t.child("rowItems").into_iter().flat_map(|x| x.all_items("i"));
        let count = |l: &Node| l.num::<usize>("r").unwrap_or(0).saturating_add(l.all_items("x").count()).min(64) as u8;
        let mut rows: Vec<Row> = lines()
            .take(crate::pivot::MAX_LINES)
            .map(|l| Row { levels: count(l), same: l.num::<u8>("r").unwrap_or(0), data: l.attr("t").is_none_or(|t| t == "data") })
            .collect();
        if rows.len() as u64 + data.0 as u64 != range.f1 as u64 + 1 || places.iter().any(|c| *c >= data.1) {
            return None;
        }
        for i in 1..rows.len() {
            // One that is folded has no detail under it.
            let (a, b) = (rows[i - 1], rows[i]);
            rows[i - 1].data &= !(b.data && b.levels > a.levels && b.same >= a.levels);
        }
        Some(Points { range, data, rows, places, heads: fields("colFields").len() as u32 })
    }
    pub(crate) fn has(&self, r: Range) -> bool {
        r.c0 == r.c1 && r.f0 >= self.data.0 && self.range.contains(r.f1, r.c1)
    }
    /// Which rows of a column are not data, if any is not and any is.
    pub(crate) fn others(&self, r: Range) -> Option<Vec<bool>> {
        let v: Vec<bool> = self.rows[(r.f0 - self.data.0) as usize..=(r.f1 - self.data.0) as usize].iter().map(|x| !x.data).collect();
        (v.contains(&true) && v.contains(&false)).then_some(v)
    }
    /// The labels of some rows, from the innermost level: each one in the first row it is of.
    fn labels(&self, l: &Workbook, h: &Sheet, r: Range) -> Vec<Vec<String>> {
        let from = (r.f0 - self.data.0) as usize;
        let n = (r.f1 - r.f0 + 1) as usize;
        let mut v = vec![vec![String::new(); n]; self.places.len()];
        // What the first row does not say is said before.
        let mut before = vec![None; self.places.len()];
        for (i, row) in self.rows.iter().enumerate().take(from + n) {
            for (k, c) in self.places.iter().enumerate().take(row.levels as usize).skip(row.same as usize) {
                if i < from {
                    before[k] = Some(i);
                    before[k + 1..].fill(None);
                } else if self.rows[i].data || self.heading(i) {
                    v[k][i - from] = l.visible(h, self.data.0 + i as u32, *c);
                }
            }
            if i == from {
                for (k, w) in before.iter().enumerate().take(row.same as usize) {
                    if let Some(w) = w {
                        v[k][0] = l.visible(h, self.data.0 + *w as u32, self.places[k]);
                    }
                }
            }
        }
        v.reverse();
        v.truncate(MAX_LEVELS);
        v
    }
    /// Whether a row that is not data is over that of its detail.
    fn heading(&self, i: usize) -> bool {
        self.rows.get(i + 1).is_some_and(|b| b.levels > self.rows[i].levels && b.same >= self.rows[i].levels)
    }
    /// What a column is of, from its outermost field.
    fn name(&self, l: &Workbook, h: &Sheet, c: u32) -> String {
        let mut v: Vec<String> = vec![];
        for f in self.data.0.saturating_sub(self.heads).max(self.range.f0)..self.data.0 {
            // The label of several columns is only in the first one.
            let at = (self.data.1..=c).rev().take(20_000).find(|c| h.cell(f, *c).is_some_and(|x| x.kind != crate::Kind::Blank));
            v.extend(at.map(|c| l.visible(h, f, c)).filter(|t| !t.is_empty()));
        }
        v.join(" - ")
    }
}

impl Workbook {
    /// The names of what a pivot chart draws, as its table says them. With `point_at`, its references
    /// are those of all the labels.
    pub(crate) fn name_pivot_points(&self, g: &mut Chart, sheet: usize, point_at: bool) {
        // All the series have the same rows.
        let mut last: Option<(usize, u32, u32, Vec<Vec<String>>)> = None;
        for s in g.groups.iter_mut().filter(|q| !q.kind.is_xy()).flat_map(|q| &mut q.series) {
            let Some(f) = s.refs[2].as_deref() else { continue };
            let i = match f.rsplit_once('!') {
                Some((n, _)) => self.sheet_index(&crate::parse::sheet_name(&format!("{n}!"))),
                None => Some(sheet),
            };
            let (Some(i), Some(r)) = (i, Range::read(f)) else { continue };
            let h = &self.sheets[i];
            let Some(p) = h.pivot_points.iter().flatten().find(|p| p.has(r)) else { continue };
            if (r.f1 - r.f0) as usize >= 20_000 {
                continue;
            }
            let to = |r: Range| crate::names::absolute_ref(self, i, r);
            let whole = s.values.len() == (r.f1 - r.f0 + 1) as usize;
            if p.places.len() > 1 && whole {
                if last.as_ref().is_none_or(|x| (x.0, x.1, x.2) != (i, r.f0, r.f1)) {
                    last = Some((i, r.f0, r.f1, p.labels(self, h, r)));
                }
                let mut v = last.as_ref().map(|x| x.3.clone()).unwrap_or_default().into_iter();
                s.dates.clear();
                s.categories = v.next().unwrap_or_default();
                s.levels = v.collect();
                if point_at {
                    s.refs[1] = Some(to(Range { c0: p.places[0], c1: *p.places.last().unwrap_or(&0), ..r }));
                }
            }
            // Its subtotals and headings are not points: what is said of a point is by its number among the data.
            if let Some(gone) = p.others(r).filter(|_| whole) {
                crate::chart_visible::leave_cells_out(s, &gone);
            }
            // Excel also points at the row over the headers.
            let over = || s.refs[0].as_deref().and_then(Range::read).is_some_and(|r| r.f1 > r.f0);
            if p.heads == 0 {
                // With the values in the rows nothing heads the only column.
                if s.name.is_empty() {
                    s.name = crate::labels::total().into();
                }
            } else if p.heads > 1 || over() {
                s.name = p.name(self, h, r.c0);
                if point_at && p.heads > 1 {
                    s.refs[0] = Some(to(Range { f0: p.data.0.saturating_sub(p.heads).max(p.range.f0), f1: p.data.0 - 1, ..r }));
                }
            }
        }
        // A single one gives its name to the chart.
        let mut all = g.groups.iter().flat_map(|q| &q.series);
        if let (Some(t), Some(s), None) = (&g.title_ref, all.next(), all.next()) {
            if point_at || s.refs[0].as_ref() == Some(t) {
                (g.title, g.title_ref) = (Some(s.name.clone()), s.refs[0].clone());
            }
        }
    }
}
