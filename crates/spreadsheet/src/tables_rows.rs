//! What the new rows of a table get from the ones there were: their formulas, formats and rules.
//! And a formula typed in an empty column of a table, which is for all its rows.
use crate::carried_rules::Spread;
use crate::edit::{Editor, R};
use crate::functions::shift;
use crate::tables_edit::free_for;
use crate::{Kind, Range, Sheet, Table, Workbook, MAX_ROWS};

/// Cells that get a format or a formula at once: with more, the rows are only taken in.
const MAX_GIVEN: u64 = 200_000;
/// Rows looked at to find the one that the formula of a column was written for.
const MAX_LOOKED: u32 = 200;

/// The rows of data of a table, the first and the last.
fn data(t: &Table) -> Option<(u32, u32)> {
    let (a, b) = (t.range.f0 + t.header as u32, t.range.f1.checked_sub(t.totals as u32)?);
    (a <= b).then_some((a, b))
}
/// The formula of a cell, if it is one that others can have as well.
fn own(h: &Sheet, f: u32, c: u32) -> Option<String> {
    h.formula(f, c).filter(|_| h.array(f, c).is_none())
}
/// The formula that the rows of a column share and the row it is written for, leaving out the
/// rows of `new`. Without two rows that agree nor a formula of the table there is none.
fn shared(h: &Sheet, t: &Table, j: u32, new: Option<(u32, u32)>) -> Option<(u32, String)> {
    let (first, last) = data(t)?;
    let c = t.range.c0 + j;
    let saved = t.calculated.get(j as usize).and_then(|x| x.as_ref());
    if let Some(x) = saved.filter(|x| shift(x, 1, 0) == **x) {
        return Some((first, x.clone()));
    }
    // The two rows before, and the two after.
    let (a, b) = new.unwrap_or((last + 1, last));
    let near: Vec<u32> = (a.saturating_sub(2).max(first)..a).chain(b + 1..=(b + 2).min(last)).collect();
    let v: Vec<(u32, Option<String>)> = near.iter().map(|f| (*f, own(h, *f, c))).collect();
    for w in v.windows(2).rev() {
        if let [(f, Some(x)), (g, Some(y))] = w {
            if shift(x, *g as i64 - *f as i64, 0) == *y {
                return Some((*g, y.clone()));
            }
        }
    }
    if let Some(x) = saved {
        let row = (first..=last.min(first + MAX_LOOKED)).find(|f| own(h, *f, c).as_ref() == Some(x));
        return Some((row.unwrap_or(first), x.clone()));
    }
    // A table with only one row until now.
    match &v[..] {
        [(f, Some(x))] => Some((*f, x.clone())),
        _ => None,
    }
}
/// The formulas for the rows `new` of a table, but in the cells that `taken` says.
pub(crate) fn formulas(h: &Sheet, t: &Table, new: (u32, u32), taken: &dyn Fn(u32, u32) -> bool) -> Vec<(u32, u32, String)> {
    let mut o = vec![];
    for j in 0..t.columns.len() as u32 {
        let Some((from, x)) = shared(h, t, j, Some(new).filter(|n| n.0 <= t.range.f1)) else { continue };
        let c = t.range.c0 + j;
        o.extend((new.0..=new.1).filter(|f| !taken(*f, c) && h.cell(*f, c).is_none_or(|y| y.kind == Kind::Blank && !y.formula)).map(|f| (f, c, shift(&x, f as i64 - from as i64, 0))));
    }
    o
}

impl Editor {
    /// The rows that some tables get below look like the last one there was, and are watched by
    /// the same rules.
    pub(crate) fn dress_new_rows(&mut self, l: &mut Workbook, i: usize, new: &[Table]) -> R<()> {
        let h = l.sheets[i].clone();
        if h.protected {
            return Ok(());
        }
        let mut all = vec![];
        for (a, b) in h.tables.iter().zip(new) {
            let Some((_, last)) = data(a).filter(|_| b.range.f1 > a.range.f1) else { continue };
            let (from, to) = (Range { f0: last, f1: last, ..a.range }, Range { f0: a.range.f1 + 1, f1: b.range.f1, ..a.range });
            if (to.f1 - to.f0 + 1) as u64 * (to.c1 - to.c0 + 1) as u64 > MAX_GIVEN {
                continue;
            }
            let looks: Vec<(u32, u16)> = (to.c0..=to.c1).map(|c| (c, h.style(last, c))).collect();
            let v: Vec<_> = (to.f0..=to.f1).flat_map(|f| looks.iter().map(move |x| (f, x.0, None, Some(x.1)))).filter(|x| h.cell(x.0, x.1).map_or(0, |y| y.style) == 0 && x.3 != Some(h.style(x.0, x.1))).collect();
            all.push((v, Spread { from, to, transpose: false }));
        }
        // Nobody else has the sheet now: it is changed without a copy.
        drop(h);
        for (v, x) in all {
            let rules = self.filled_rules(l, i, &[x]);
            if !v.is_empty() || !rules.is_empty() {
                self.change_with_rules(l, i, v, x.to, rules)?;
            }
        }
        Ok(())
    }
    /// Rows put inside a table have the formulas of its columns too. Goes in the step of the insertion.
    pub(crate) fn fill_inserted(&mut self, l: &mut Workbook, i: usize, (a, b): (u32, u32)) -> R<()> {
        let h = l.sheets[i].clone();
        let mut v = vec![];
        for t in &h.tables {
            if data(t).is_some_and(|(first, last)| first <= a && b <= last) && (b - a + 1) as u64 * t.columns.len() as u64 <= MAX_GIVEN {
                v.extend(formulas(&h, t, (a, b), &|_, _| false));
            }
        }
        if v.is_empty() {
            return Ok(());
        }
        let v = v.into_iter().map(|(f, c, x)| (f, c, Some(Self::formula_at(l, i, f, c, &x)), None)).collect();
        self.change_unrecorded(l, vec![(i, v)]).map(|_| ())
    }
    /// After typing one formula in a column of a table with nothing else in it, the other rows get
    /// it too, as a step of its own: undone, only what was typed is left.
    pub(crate) fn fill_column(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32)) -> R<()> {
        let h = l.sheets[i].clone();
        let Some((k, t)) = h.tables.iter().enumerate().find(|(_, t)| t.range.contains(f, c)) else { return Ok(()) };
        let Some((first, last)) = data(t).filter(|(a, b)| a < b && (*a..=*b).contains(&f) && (b - a) as u64 <= MAX_GIVEN) else { return Ok(()) };
        let column = Range { f0: first, f1: last, c0: c, c1: c };
        let others = h.in_range(column).any(|(g, x)| g != f && (x.kind != Kind::Blank || x.formula));
        let Some(x) = own(&h, f, c).filter(|_| !others && !h.protected && free_for(&h, column, Some(k))) else { return Ok(()) };
        let style = h.style(f, c);
        let rest = (first..=last).filter(|g| *g != f).map(|g| {
            let look = Some(style).filter(|_| h.cell(g, c).is_none_or(|y| y.style == 0));
            (g, c, Some(Self::formula_at(l, i, g, c, &shift(&x, g as i64 - f as i64, 0))), look)
        }).collect();
        let j = (c - t.range.c0) as usize;
        drop(h);
        let id = self.version();
        self.change(l, i, rest, column)?;
        let mut all = l.sheets[i].tables.clone();
        if let Some(y) = all.get_mut(k).and_then(|t| t.calculated.get_mut(j)) {
            *y = Some(shift(&x, first as i64 - f as i64, 0));
        }
        let old = self.swap_tables(l, i, all);
        self.attach_tables(id, i, old);
        Ok(())
    }
    /// The cells of these ranges get what this one has, with its references moved: Ctrl+Enter.
    /// Rows that a filter hides are left alone.
    pub fn repeat(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), ranges: &[Range]) -> R<()> {
        let ranges = crate::areas::disjoint(ranges);
        if ranges.iter().map(|r| (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64).sum::<u64>() > crate::edit::MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let h = l.sheets[i].clone();
        let (text, style, formula) = (l.editable(&h, at.0, at.1), h.style(at.0, at.1), own(&h, at.0, at.1));
        let covered = |f: u32, c: u32| h.merged_at(f, c).is_some_and(|m| (m.f0, m.c0) != (f, c));
        let cells = ranges.iter().flat_map(|r| (r.f0..=r.f1).flat_map(move |f| (r.c0..=r.c1).map(move |c| (f, c)))).filter(|p| *p != at && !h.filtered(p.0) && !covered(p.0, p.1));
        let Some(x) = formula else {
            let v = cells.map(|(f, c)| (f, c, text.clone())).collect();
            drop(h);
            return self.write(l, i, v);
        };
        let mut v = vec![];
        for (f, c) in cells {
            crate::apart::go_on_at(f)?;
            let look = Some(style).filter(|_| l.styles.format(h.style(f, c)).is_general() && h.cell(f, c).is_none_or(|y| y.style == 0));
            v.push((f, c, Some(Self::formula_at(l, i, f, c, &shift(&x, f as i64 - at.0 as i64, c as i64 - at.1 as i64))), look));
        }
        drop(h);
        let Some(focus) = crate::edit::bbox(v.iter().map(|x| (x.0, x.1))) else { return Ok(()) };
        self.change(l, i, v, focus)
    }
    /// One more row at the end of the table whose last cell is this one, as when Tab is pressed in
    /// it. Returns the first cell of the new row.
    pub fn next_table_row(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32)) -> R<Option<(u32, u32)>> {
        let h = l.sheets[i].clone();
        let Some(k) = h.tables.iter().position(|t| !t.totals && (t.range.f1, t.range.c1) == (f, c) && data(t).is_some()) else { return Ok(None) };
        let r = h.tables[k].range;
        let next = Range { f0: f + 1, f1: f + 1, ..r };
        // What is below stays where it is.
        if f + 1 >= MAX_ROWS || h.protected || self.is_csv() || !free_for(&h, next, Some(k)) || h.in_range(next).any(|x| x.1.kind != Kind::Blank || x.1.formula) {
            return Ok(None);
        }
        let mut new = h.tables.clone();
        new[k].range.f1 = f + 1;
        if let Some(g) = &mut new[k].filter {
            g.range.f1 = f + 1;
        }
        let extra = formulas(&h, &h.tables[k], (f + 1, f + 1), &|_, _| false);
        drop(h);
        self.with_table_charts(l, i, |s, l| s.joined(l, |s, l| {
            s.dress_new_rows(l, i, &new)?;
            let v = extra.into_iter().map(|(f, c, x)| (f, c, Some(Self::formula_at(l, i, f, c, &x)), None)).collect();
            let old = s.swap_tables(l, i, new);
            s.record_tables(i, old, next);
            s.change(l, i, v, next)
        }))?;
        Ok(Some((f + 1, r.c0)))
    }
}

#[cfg(test)]
#[path = "tables_rows_tests.rs"]
mod tests;
