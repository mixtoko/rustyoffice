//! What the charts of a pivot table draw of it: which of its rows are data, and what each one and
//! each column are of, from its outermost field, as levels of the categories and names of series.
use crate::{Range, Sheet, Workbook};
use ooxml::chart::Chart;
use ooxml::xml::Node;

/// Levels over the first one that a chart takes.
const MAX_LEVELS: usize = 6;
/// What the names of one chart may cost: cells looked at, and bytes of the texts of the levels, that
/// each series has a copy of. A table and a chart of any use are far from it.
const MAX_LOOKED: usize = 4_000_000;
const MAX_TEXTS: usize = 16_000_000;
/// Longest name of a series.
const MAX_NAME: usize = 1000;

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

/// What each row is in a table that comes from an ODS, whose cells say it: its levels, those of the row
/// before, and `t` if it is a subtotal, `b` if it is empty or `g` if it is the total.
pub(crate) fn told_lines(t: &Node) -> Vec<(u8, u8, Option<char>)> {
    let own = t.child("extLst").into_iter().flat_map(|e| e.all_items("ext")).find_map(|e| e.child("odf")?.attr("lines"));
    let mut v = vec![];
    for run in own.unwrap_or("").split_whitespace() {
        let (line, times) = run.split_once('*').unwrap_or((run, "1"));
        let kind = line.chars().last().filter(|c| matches!(c, 't' | 'b' | 'g'));
        let line = line.trim_end_matches(|c: char| c.is_ascii_alphabetic()).split_once('.').and_then(|(a, b)| Some((a.parse::<u8>().ok()?.min(64), b.parse::<u8>().ok()?)));
        let (Some((levels, same)), Ok(times)) = (line, times.parse::<usize>()) else { return vec![] };
        if times > crate::pivot::MAX_LINES - v.len() {
            return vec![];
        }
        v.resize(v.len() + times, (levels, same.min(levels), kind));
    }
    v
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
        if rows.is_empty() {
            rows = told_lines(t).into_iter().map(|(levels, same, kind)| Row { levels, same, data: kind.is_none() }).collect();
        }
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
    /// The columns with a label of each row of the headers, looked at once for all the series.
    fn heads(&self, h: &Sheet, left: &mut usize) -> Vec<(u32, Vec<u32>)> {
        let rows = self.data.0.saturating_sub(self.heads).max(self.range.f0)..self.data.0;
        rows.map(|f| {
            let row = h.row(f);
            let row = row.get(..*left).unwrap_or(row);
            *left -= row.len();
            (f, row.iter().filter(|x| x.kind != crate::Kind::Blank && (self.data.1..=self.range.c1).contains(&(x.col as u32))).map(|x| x.col as u32).collect())
        })
        .collect()
    }
}

/// What a column is of, from its outermost field.
fn name(l: &Workbook, h: &Sheet, heads: &[(u32, Vec<u32>)], c: u32) -> String {
    let mut name = String::new();
    for (f, columns) in heads {
        // The label of several columns is only in the first one.
        let Some(at) = columns.partition_point(|x| *x <= c).checked_sub(1) else { continue };
        let t = l.visible(h, *f, columns[at]);
        if name.len() + t.len() > MAX_NAME {
            break;
        }
        if !t.is_empty() {
            name += if name.is_empty() { "" } else { " - " };
            name += &t;
        }
    }
    name
}

impl Workbook {
    /// The names of what a pivot chart draws, as its table says them. With `point_at`, its references
    /// are those of all the labels.
    ///
    /// Returns what it took, as `chart_link::Room` counts it.
    pub(crate) fn name_pivot_points(&self, g: &mut Chart, sheet: usize, point_at: bool) -> u64 {
        // All the series have the same rows, and most charts are of a single table.
        let mut last: Option<(usize, u32, u32, usize, Vec<Vec<String>>)> = None;
        let mut heads: Vec<(*const Points, Vec<(u32, Vec<u32>)>)> = vec![];
        let (mut left, mut texts) = (MAX_LOOKED, MAX_TEXTS);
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
                    // It goes over the rows from the first one of the table.
                    let cost = (r.f1 - p.data.0 + 1) as usize * p.places.len();
                    let v = if cost <= left { p.labels(self, h, r) } else { vec![] };
                    left = left.saturating_sub(cost);
                    let size = v.iter().flatten().map(|t| t.len() + std::mem::size_of::<String>()).sum();
                    last = Some((i, r.f0, r.f1, size, v));
                }
                if let Some((.., size, v)) = last.as_ref().filter(|x| !x.4.is_empty() && x.3 <= texts) {
                    texts -= size;
                    let mut v = v.iter().cloned();
                    s.dates.clear();
                    s.categories = v.next().unwrap_or_default();
                    s.levels = v.collect();
                }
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
                let k = heads.iter().position(|x| std::ptr::eq(x.0, &**p)).unwrap_or_else(|| {
                    heads.push((&**p, p.heads(h, &mut left)));
                    heads.len() - 1
                });
                s.name = name(self, h, &heads[k].1, r.c0);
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
        (MAX_LOOKED - left) as u64 / 8 + (MAX_TEXTS - texts) as u64 / crate::chart_link::LETTERS
    }
}
