//! Filters by the colour of the cells or of their letters, and the advanced filter, whose
//! criteria are written in cells.
use crate::Arc;
use crate::edit::{Content, Editor, MAX_CELLS, R};
use crate::eval::{cell_value, Ctx, Value};
use crate::filter::{Comparison, Condition, Criterion, Filter};
use ooxml::theme::Color;
use crate::edit::Clipboard;
use crate::{Kind, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use std::collections::HashSet;

/// Most colours offered for a column.
pub const MAX_COLORS: usize = 24;

impl Workbook {
    /// The colour a cell shows, its own or the one of a conditional format: background or
    /// letters. `None` is no background, or the automatic colour.
    pub fn shown_color(&self, h: &Sheet, f: u32, c: u32, background: bool) -> Option<Color> {
        let own = || self.own_color(h, f, c, background);
        if h.conditional.is_empty() {
            return own();
        }
        let effect = crate::conditional::effect(self, h, f, c);
        effect.and_then(|e| if background { e.dxf.fill } else { e.dxf.color }).or_else(own)
    }
    /// Colours of a filter column, in order of appearance: backgrounds and letters. A list is
    /// empty when there is nothing to choose from.
    pub fn filter_colors(&self, h: &Sheet, col: u32) -> [Vec<Option<Color>>; 2] {
        match &h.filter {
            Some(g) => self.colors_of(h, g, col),
            None => [vec![], vec![]],
        }
    }
    /// The same for any filter of the sheet.
    pub(crate) fn colors_of(&self, h: &Sheet, g: &Filter, col: u32) -> [Vec<Option<Color>>; 2] {
        self.colors_in(h, Range { f0: g.range.f0 + 1, c0: col, f1: g.range.f1, c1: col })
    }
    /// The same for the cells of a range.
    pub fn colors_in(&self, h: &Sheet, r: Range) -> [Vec<Option<Color>>; 2] {
        self.colors_with(h, r, &|f, c, background| self.shown_color(h, f, c, background))
    }
    /// Whether there may be colours to choose from, without working out the conditional formats:
    /// if some reaches there, they may give them.
    pub fn may_have_colors(&self, h: &Sheet, r: Range) -> [bool; 2] {
        if h.conditional.iter().any(|c| c.ranges.iter().any(|x| crate::areas::intersect(*x, r).is_some())) {
            return [true; 2];
        }
        self.colors_with(h, r, &|f, c, background| self.own_color(h, f, c, background)).map(|v| !v.is_empty())
    }
    fn own_color(&self, h: &Sheet, f: u32, c: u32, background: bool) -> Option<Color> {
        let e = self.styles.style(h.style(f, c));
        if background { e.fill } else { self.styles.font(e).color }
    }
    fn colors_with(&self, h: &Sheet, r: Range, color: &dyn Fn(u32, u32, bool) -> Option<Color>) -> [Vec<Option<Color>>; 2] {
        let last = r.f1.min(h.used.0.saturating_sub(1));
        [true, false].map(|background| {
            let mut v: Vec<Option<Color>> = vec![];
            for (f, c) in (r.f0..=last).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))) {
                let k = color(f, c, background);
                if v.last() != Some(&k) && !v.contains(&k) {
                    v.push(k);
                    if v.len() >= MAX_COLORS {
                        break;
                    }
                }
            }
            if v.len() < 2 { vec![] } else { v }
        })
    }
}

impl Editor {
    /// Shows only the rows whose cell in that column has that background or letter colour.
    pub fn filter_by_color(&mut self, l: &mut Workbook, i: usize, col: u32, background: bool, color: Option<Color>) -> R<()> {
        if self.is_csv() || l.sheets[i].filter.is_none() {
            return self.filter_by(l, i, col, Some(Criterion::Color { background, color, dxf: 0 }), None);
        }
        let r = l.sheets[i].filter.as_ref().map_or(Range::single(0, 0), |g| g.range);
        self.whole(l, (i, Range { f1: r.f0, ..r }), |s, l| {
            let dxf = s.with_dxfs(l, |t| t.filter_dxf(color))?;
            s.unrecorded(|s| s.filter_by(l, i, col, Some(Criterion::Color { background, color, dxf }), None))
        })
    }
}

/// The name that a filter gives to its list.
pub(crate) const LIST: &str = "_xlnm._FilterDatabase";

/// Where the rows that pass an advanced filter go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Destination {
    /// The other rows are hidden.
    InPlace,
    /// A copy that starts at that cell of that sheet. If there are titles of the data there, only
    /// those columns are copied.
    Copy(usize, u32, u32),
}

/// A cell of criteria, ready to test rows.
enum Test {
    Column(u32, Condition),
    /// A formula: true or false for the first row of data, and shifted for the others.
    Formula(Box<crate::parse::Expr>),
}

/// What a criteria cell says: `>5`, `<>x`, `=abc`, or `abc`, which is «begins with abc».
fn condition(l: &Workbook, v: &Value) -> Condition {
    let Value::Txt(t) = v else {
        return Condition { op: Comparison::Equals, value: v.txt() };
    };
    let ops = [("<=", Comparison::LessOrEqual), (">=", Comparison::GreaterOrEqual), ("<>", Comparison::NotEquals), ("<", Comparison::LessThan), (">", Comparison::Greater), ("=", Comparison::Equals)];
    let (op, rest, typed) = ops.iter().find_map(|o| t.strip_prefix(o.0).map(|r| (o.1, r, true))).unwrap_or((Comparison::Equals, t, false));
    let value = match crate::input::number(rest.trim(), crate::eval::today(l.f1904), l.f1904) {
        Some((n, _)) => n.to_string(),
        None if !typed && !rest.is_empty() => format!("{rest}*"),
        None => rest.to_string(),
    };
    Condition { op, value }
}

impl Workbook {
    /// The rows of `data` (its first row are the titles) that pass the criteria: titles in the
    /// first row, and below, rows of conditions; a row passes if it meets all those of any of them.
    fn advanced_rows(&self, i: usize, data: Range, (ci, crit): (usize, Range)) -> R<Vec<u32>> {
        let (h, k) = (&self.sheets[i], &self.sheets[ci]);
        let title = |h: &Sheet, f: u32, c: u32| cell_value(self, h, f, c).txt().trim().to_lowercase();
        let titles: Vec<String> = (data.c0..=data.c1).map(|c| title(h, data.f0, c)).collect();
        let mut rows: Vec<Vec<Test>> = vec![];
        for f in crit.f0 + 1..=crit.f1.min(k.used.0.max(crit.f0 + 1)) {
            let mut v = vec![];
            for c in crit.c0..=crit.c1 {
                let x = cell_value(self, k, f, c);
                if x == Value::Empty {
                    continue;
                }
                let t = title(k, crit.f0, c);
                match titles.iter().position(|x| *x == t).filter(|_| !t.is_empty()) {
                    Some(n) => v.push(Test::Column(data.c0 + n as u32, condition(self, &x))),
                    None => {
                        let e = k.formula(f, c).and_then(|t| crate::parse::parse(&t)).ok_or_else(|| "Los títulos de los criterios tienen que ser los de los datos".to_string())?;
                        v.push(Test::Formula(Box::new(e)));
                    }
                }
            }
            rows.push(v);
        }
        if rows.is_empty() {
            return Err("Debajo de los títulos de los criterios tiene que haber condiciones".into());
        }
        let passes = |f: u32| {
            rows.iter().any(|r| {
                r.iter().all(|t| match t {
                    Test::Column(c, k) => {
                        let cell = h.cell(f, *c);
                        k.matches(&self.visible(h, f, *c), cell.and_then(|x| self.number(x)))
                    }
                    Test::Formula(e) => {
                        let lacking = std::cell::Cell::new(false);
                        let mut x = Ctx::new(self, k, (f, 0), (data.f0 + 1, 0));
                        x.lacking = Some(&lacking);
                        x.known(e).as_bool()
                    }
                })
            })
        };
        Ok((data.f0 + 1..=data.f1.min(h.used.0.saturating_sub(1))).filter(|f| passes(*f)).collect())
    }
}

/// Whether a copy of `data` can be left in `dest`: not over the data, nor in merged cells, that
/// would hide a part of it.
pub(crate) fn landing(l: &Workbook, (i, data): (usize, Range), (j, dest): (usize, Range)) -> R<()> {
    let over = |r: Range| crate::areas::intersect(r, dest).is_some();
    if i == j && over(data) {
        return Err("La copia no puede caer encima de los datos".into());
    }
    if l.sheets[j].merged.iter().any(|m| over(*m)) {
        return Err("Ahí hay una tabla o celdas combinadas: elige otro sitio".into());
    }
    Ok(())
}

impl Editor {
    /// Advanced filter: only the rows of `data` that pass the criteria, hiding the others or
    /// copying them elsewhere. With `unique`, equal rows come out once. Returns how many.
    pub fn advanced_filter(&mut self, l: &mut Workbook, i: usize, data: Range, criteria: Option<(usize, Range)>, to: Destination, unique: bool) -> R<usize> {
        if data.f1 <= data.f0 {
            return Err("El filtro necesita una fila de títulos y datos debajo".into());
        }
        if l.sheets.get(i).is_none() || criteria.is_some_and(|c| c.0 >= l.sheets.len()) {
            return Err("No existe esa hoja".into());
        }
        let last = data.f1.min(l.sheets[i].used.0.saturating_sub(1));
        let mut rows: Vec<u32> = match criteria {
            Some(c) => l.advanced_rows(i, data, c)?,
            None => (data.f0 + 1..=last).collect(),
        };
        if unique {
            let mut seen = HashSet::new();
            let h = &l.sheets[i];
            rows.retain(|f| seen.insert((data.c0..=data.c1).map(|c| l.visible(h, *f, c).trim().to_lowercase()).collect::<Vec<_>>()));
        }
        let n = rows.len();
        match to {
            Destination::InPlace => {
                crate::protection::allowed(&l.sheets[i], crate::protection::Permission::Filter)?;
                let done = |s: &mut Self, l: &mut Workbook| {
                    // One list is filtered at a time: what the one before hid is seen again.
                    let old = l.sheets[i].clone();
                    let used = old.used.0.saturating_sub(1);
                    let (a, b) = old.filter.iter().map(|g| g.range).chain(old.advanced).fold((data.f0 + 1, last), |x, r| (x.0.min(r.f0 + 1), x.1.max(r.f1.min(used))));
                    let show = |f: u32| if f > data.f0 && f <= last { rows.binary_search(&f).is_ok() } else { old.height.size(f) > 0. || old.filtered(f) };
                    Arc::make_mut(&mut l.sheets[i]).advanced = Some(Range { f1: last, ..data });
                    s.name_advanced(l, i)?;
                    s.set_shown(l, i, None, (a, b), &show);
                    Ok(())
                };
                if self.is_csv() { done(self, l)? } else { self.whole(l, (i, Range { f1: data.f0, ..data }), done)? }
            }
            Destination::Copy(j, f0, c0) => self.copy_rows(l, i, data, &rows, (j, f0, c0))?,
        }
        Ok(n)
    }
    /// Copies the values of the titles of `data` and of those rows to a cell of sheet `j`. If there are
    /// titles there, only those columns.
    pub(crate) fn copy_rows(&mut self, l: &mut Workbook, i: usize, data: Range, rows: &[u32], (j, f0, c0): (usize, u32, u32)) -> R<()> {
        let n = rows.len();
        let h = &l.sheets[i];
        let title = |i: usize, f: u32, c: u32| cell_value(l, &l.sheets[i], f, c).txt().trim().to_lowercase();
        // Titles already there say which columns, and in what order.
        let there: Vec<u32> = (c0..MAX_COLS).map(|c| title(j, f0, c)).take_while(|t| !t.is_empty()).map_while(|t| (data.c0..=data.c1).find(|c| title(i, data.f0, *c) == t)).collect();
        let again = !there.is_empty();
        let cols: Vec<u32> = if there.is_empty() { (data.c0..=data.c1).collect() } else { there };
        if f0 as usize + n >= MAX_ROWS as usize || c0 as usize + cols.len() > MAX_COLS as usize {
            return Err("No cabe en la hoja a partir de esa celda".into());
        }
        if (n as u64 + 1) * cols.len() as u64 > MAX_CELLS as u64 {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let dest = Range { f0, c0, f1: f0 + n as u32, c1: c0 + cols.len() as u32 - 1 };
        landing(l, (i, data), (j, dest))?;
        let mut v = vec![];
        for (k, f) in std::iter::once(&data.f0).chain(rows).enumerate() {
            for (m, c) in cols.iter().enumerate() {
                // Values, as Excel does: a formula would point somewhere else.
                let x = Content::from_value(cell_value(l, h, *f, *c));
                v.push((f0 + k as u32, c0 + m as u32, Some(x), Some(h.style(*f, *c))));
            }
        }
        // With its titles there, what follows is what was left the last time: more rows than now would be
        // taken for results.
        if again {
            let to = &l.sheets[j];
            // Whatever starts under them is something else.
            let others = to.merged.iter().chain(&to.pivots).chain(to.tables.iter().map(|t| &t.range)).chain(to.data_tables.iter().map(|t| &t.range)).chain(to.arrays.iter().map(|a| &a.range));
            let other = others.filter(|r| r.f0 > f0 && r.c0 <= dest.c1 && dest.c0 <= r.c1).map(|r| r.f0).min().unwrap_or(MAX_ROWS);
            let last = to.used.0.min(other).min(if i == j && data.c0 <= dest.c1 && dest.c0 <= data.c1 && data.f0 > f0 { data.f0 } else { MAX_ROWS });
            for f in dest.f1 + 1..last {
                let row = Range { f0: f, f1: f, ..dest };
                let old: Vec<u32> = to.in_range(row).filter(|x| x.1.kind != Kind::Blank || x.1.formula).map(|x| x.1.col as u32).collect();
                if old.is_empty() || (v.len() + old.len()) as u64 > MAX_CELLS as u64 {
                    break;
                }
                v.extend(old.into_iter().map(|c| (f, c, Some(Content::empty()), None)));
            }
        }
        // The links of what is copied. The rows are in order, and arrive one after another.
        let kept: Vec<u32> = std::iter::once(&data.f0).chain(rows).copied().collect();
        let arrive = |a: u32, b: u32| {
            let (a, end) = (kept.partition_point(|f| *f < a) as u32, kept.partition_point(|f| *f <= b) as u32);
            (a < end).then(|| (a, end - 1))
        };
        let own: Vec<u32> = cols.iter().map(|c| c - data.c0).collect();
        let links = crate::links::of_columns(crate::links::copied_rows(h, data, &arrive), &own)?;
        if !self.links_change(l, j, dest, !links.is_empty()) {
            return self.change(l, j, v, dest);
        }
        let what = Clipboard { links, ..Self::copy(l, i, Range { f1: data.f0, ..data }, String::new(), false) };
        let what = Clipboard { range: Range { f0: 0, c0: 0, f1: dest.f1 - dest.f0, c1: dest.c1 - dest.c0 }, ..what };
        self.whole(l, (j, dest), |s, l| {
            s.unrecorded(|s| s.change(l, j, v, dest))?;
            s.bring_links(l, j, dest, &what, false, false)
        })
    }
    /// Shows every row of the used part of a sheet again: what a filter hid, and by hand.
    pub fn show_all_rows(&mut self, l: &mut Workbook, i: usize) -> R<()> {
        if l.sheets[i].advanced.is_some() {
            crate::protection::allowed(&l.sheets[i], crate::protection::Permission::Filter)?;
            return self.joined(l, |s, l| {
                if s.is_csv() { s.forget_advanced(l, i)? } else { s.whole(l, (i, Range::single(0, 0)), |s, l| s.forget_advanced(l, i))? }
                s.show_all_rows(l, i)
            });
        }
        if l.sheets[i].filter.as_ref().is_some_and(|g| g.active()) {
            let r = l.sheets[i].filter.as_ref().map(|g| g.range);
            return self.with_filter(l, i, |_| Ok(r.map(|range| Filter::new(range))));
        }
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::Filter)?;
        let last = l.sheets[i].used.0.saturating_sub(1);
        self.show_only(l, i, (0, last), &|_| true)
    }
    /// Shows the rows that an advanced filter hid.
    pub(crate) fn forget_advanced(&mut self, l: &mut Workbook, i: usize) -> R<()> {
        let Some(r) = Arc::make_mut(&mut l.sheets[i]).advanced.take() else { return Ok(()) };
        self.name_advanced(l, i)?;
        let g = l.sheets[i].filter.clone();
        self.set_shown(l, i, g, (r.f0 + 1, r.f1), &|_| true);
        Ok(())
    }
    /// Says in the workbook which list the advanced filter of a sheet is on, where Excel looks for it.
    pub(crate) fn name_advanced(&mut self, l: &mut Workbook, i: usize) -> R<()> {
        if self.is_csv() {
            return Ok(());
        }
        let h = &l.sheets[i];
        let formula = h.advanced.map(|r| {
            let a = |f: u32, c: u32| format!("${}${}", crate::letters(c), f + 1);
            format!("{}!{}:{}", crate::functions::quote_sheet(&h.name), a(r.f0, r.c0), a(r.f1, r.c1))
        });
        self.own_name(l, i, LIST, formula, true)
    }
    fn show_only(&mut self, l: &mut Workbook, i: usize, (a, b): (u32, u32), show: &dyn Fn(u32) -> bool) -> R<()> {
        if a > b || (a..=b).all(|f| show(f) == (l.sheets[i].height.size(f) > 0.)) {
            return Ok(());
        }
        let r = Range { f0: a, c0: 0, f1: a, c1: 0 };
        if self.is_csv() {
            self.set_shown(l, i, None, (a, b), show);
            return Ok(());
        }
        let g = l.sheets[i].filter.clone();
        self.whole(l, (i, r), |s, l| {
            s.set_shown(l, i, g, (a, b), show);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Restyle;

    fn book() -> (Workbook, Editor) {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let rows = [["Zona", "Ventas"], ["Norte", "10"], ["Sur", "20"], ["Norte", "30"], ["Este", "5"], ["norte", "10"]];
        let v = rows.iter().enumerate().flat_map(|(f, r)| r.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect();
        e.write(&mut l, 0, v).unwrap();
        (l, e)
    }
    fn shown(l: &Workbook) -> Vec<u32> {
        (1..6).filter(|f| l.sheets[0].height.size(*f) > 0.).collect()
    }
    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(l).unwrap()).unwrap(), &mut |_| {}).unwrap()
    }
    fn write(e: &mut Editor, l: &mut Workbook, v: &[(&str, &str)]) {
        e.write(l, 0, v.iter().map(|(a, t)| crate::cell_ref(a).map(|p| (p.0, p.1, t.to_string())).unwrap()).collect()).unwrap();
    }
    const DATA: Range = Range { f0: 0, c0: 0, f1: 5, c1: 1 };

    #[test]
    fn by_color() {
        let (mut l, mut e) = book();
        e.style(&mut l, 0, Range::read("A2:A3").unwrap(), &|_, _| vec![Restyle::Fill(Some(0xFFFF00))]).unwrap();
        e.style(&mut l, 0, Range::read("B4").unwrap(), &|_, _| vec![Restyle::Color(Some(0xFF0000))]).unwrap();
        e.filter_values(&mut l, 0, Some(DATA)).unwrap();
        assert_eq!(l.filter_colors(&l.sheets[0], 0), [vec![Some(0xFFFF00), None], vec![]]);
        e.filter_by_color(&mut l, 0, 0, true, Some(0xFFFF00)).unwrap();
        assert_eq!(shown(&l), [1, 2]);
        let m = reread(&mut e, &l);
        assert_eq!(m.sheets[0].filter.as_ref().unwrap().criteria, l.sheets[0].filter.as_ref().unwrap().criteria);
        assert_eq!(shown(&m), [1, 2]);
        e.filter_by_color(&mut l, 0, 0, true, None).unwrap();
        assert_eq!(shown(&l), [3, 4, 5]);
        assert_eq!(reread(&mut e, &l).sheets[0].filter, l.sheets[0].filter);
        e.filter_by_color(&mut l, 0, 1, false, Some(0xFF0000)).unwrap();
        assert_eq!(shown(&l), [3]);
        assert_eq!(reread(&mut e, &l).sheets[0].filter, l.sheets[0].filter);
        e.undo(&mut l, false).unwrap();
        assert_eq!(shown(&l), [3, 4, 5]);
    }

    #[test]
    fn criteria_in_cells() {
        let (mut l, mut e) = book();
        // Norte with at least 20, or Este.
        write(&mut e, &mut l, &[("D1", "ventas"), ("E1", "Zona"), ("D2", ">=20"), ("E2", "nor"), ("E3", "Este")]);
        let c = Some((0, Range::read("D1:E3").unwrap()));
        assert_eq!(e.advanced_filter(&mut l, 0, DATA, c, Destination::InPlace, false), Ok(2));
        assert_eq!(shown(&l), [3, 4]);
        assert_eq!(shown(&reread(&mut e, &l)), [3, 4]);
        e.show_all_rows(&mut l, 0).unwrap();
        assert_eq!(shown(&l).len(), 5);
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert_eq!(shown(&l).len(), 5);
        // Copied, with the titles it finds there.
        write(&mut e, &mut l, &[("H1", "Ventas")]);
        assert_eq!(e.advanced_filter(&mut l, 0, DATA, c, Destination::Copy(0, 0, 7), false), Ok(2));
        assert_eq!([1, 2, 3].map(|f| l.visible(&l.sheets[0], f, 7)), ["30", "5", ""]);
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.visible(&l.sheets[0], 1, 7), "");
        // Without repeated ones.
        assert_eq!(e.advanced_filter(&mut l, 0, DATA, None, Destination::Copy(0, 10, 0), true), Ok(4));
        assert!(e.advanced_filter(&mut l, 0, DATA, None, Destination::Copy(0, 3, 0), true).is_err());
        // A formula, written for the first row.
        write(&mut e, &mut l, &[("F1", "calc"), ("F2", "=B2>PROMEDIO($B$2:$B$6)")]);
        assert_eq!(e.advanced_filter(&mut l, 0, DATA, Some((0, Range::read("F1:F2").unwrap())), Destination::InPlace, false), Ok(2));
        assert_eq!(shown(&l), [2, 3]);
        write(&mut e, &mut l, &[("G1", "nada"), ("G2", "3")]);
        assert!(e.advanced_filter(&mut l, 0, DATA, Some((0, Range::read("G1:G2").unwrap())), Destination::InPlace, false).is_err());
    }

    /// With stricter criteria, the last rows of the copy before stayed under the new ones, as if they passed.
    #[test]
    fn a_copy_that_is_made_again_has_only_what_passes() {
        let (mut l, mut e) = book();
        write(&mut e, &mut l, &[("D1", "Ventas"), ("D2", ">=5"), ("I9", "apart"), ("J4", "beside")]);
        let c = Some((0, Range::read("D1:D2").unwrap()));
        let to = Destination::Copy(0, 0, 7);
        let see = |l: &Workbook| (0..9).map(|f| l.visible(&l.sheets[0], f, 8)).collect::<Vec<_>>();
        let n = e.advanced_filter(&mut l, 0, DATA, c, to, false).unwrap();
        let first = see(&l);
        write(&mut e, &mut l, &[("D2", ">=30")]);
        let m = e.advanced_filter(&mut l, 0, DATA, c, to, false).unwrap();
        assert!(m > 0 && m < n, "{m} {n}");
        let v = see(&l);
        assert_eq!(v[..=m], first[..=0].iter().cloned().chain(first[1..=n].iter().filter(|x| x.parse::<f64>().unwrap() >= 30.).cloned()).collect::<Vec<_>>());
        assert_eq!(v[m + 1..], [vec![String::new(); 7 - m], vec!["apart".into()]].concat());
        assert_eq!(l.visible(&l.sheets[0], 3, 9), "beside");
        e.undo(&mut l, false).unwrap();
        assert_eq!(see(&l), first);
        // What starts under them is not theirs, although nothing separates it.
        let under = n as u32 + 1;
        for kind in 0..3 {
            let (mut l, mut e) = book();
            write(&mut e, &mut l, &[("D1", "Ventas"), ("D2", ">=5")]);
            e.advanced_filter(&mut l, 0, DATA, c, to, false).unwrap();
            let r = Range { f0: under, c0: 7, f1: under + 1, c1: 8 };
            write(&mut e, &mut l, &[(&format!("H{}", under + 1), "Team"), (&format!("I{}", under + 1), "Sum"), (&format!("H{}", under + 2), "a"), (&format!("I{}", under + 2), "7")]);
            match kind {
                0 => e.create_table(&mut l, 0, r, true, None).map(|_| ()).unwrap(),
                1 => e.write_array(&mut l, 0, Range { c0: 8, ..r }, "=B2:B3").map(|_| ()).unwrap(),
                _ => {}
            }
            let before: Vec<_> = (under..under + 2).map(|f| l.visible(&l.sheets[0], f, 8)).collect();
            write(&mut e, &mut l, &[("D2", ">=30")]);
            e.advanced_filter(&mut l, 0, DATA, c, to, false).unwrap();
            let after: Vec<_> = (under..under + 2).map(|f| l.visible(&l.sheets[0], f, 8)).collect();
            assert_eq!(l.visible(&l.sheets[0], under - 1, 8), "", "{kind}");
            assert_eq!(after, if kind < 2 { before } else { vec![String::new(); 2] }, "{kind}");
        }
    }

    /// A condition that reads a circular formula, which shows itself, lets nothing through.
    #[test]
    fn a_condition_without_a_result() {
        let (mut l, mut e) = crate::pivot::tests::workbook(&["Zona;Ventas;;", "Sur;1;;", "Norte;2;;"]);
        e.write(&mut l, 0, vec![(0, 5, "=F1+1".into()), (1, 5, "0".into()), (4, 3, "otra".into())]).unwrap();
        assert!(l.sheets[0].no_value.contains(&(0, 5)));
        let data = Range::read("A1:B3").unwrap();
        for (t, n) in [("=B2>$F$2", 2), ("=$F$1<>B2", 0)] {
            e.write(&mut l, 0, vec![(5, 3, t.into())]).unwrap();
            let v = l.advanced_rows(0, data, (0, Range::read("D5:D6").unwrap())).unwrap();
            assert_eq!(v.len(), n, "{t}");
        }
    }
}
