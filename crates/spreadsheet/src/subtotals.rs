//! Data > Subtotals: total rows after each group of a table, and taking them out.
use crate::edit::{Editor, R};
use crate::outline::Levels;
use crate::stylize::Restyle;
use crate::{Kind, Range, Sheet, Workbook};
use ooxml::light_sort::LightSort as _;
use std::collections::HashSet;
use std::sync::Arc;

/// Rows of the range that only have a title and SUBTOTAL formulas.
pub fn subtotal_rows(h: &Sheet, r: Range) -> Vec<u32> {
    // Row, formulas of ours, titles, and whether there is anything else.
    let mut v: Vec<(u32, u32, u32, bool)> = vec![];
    for (f, x) in h.in_range(Range { f0: r.f0 + 1, ..r }).filter(|x| x.1.kind != Kind::Blank || x.1.formula) {
        if v.last().is_none_or(|t| t.0 != f) {
            v.push((f, 0, 0, false));
        }
        let Some(t) = v.last_mut() else { continue };
        let formula = x.formula.then(|| h.formula(f, x.col as u32)).flatten();
        match formula {
            Some(q) if q.trim_start_matches('=').to_uppercase().starts_with("SUBTOTAL(") => t.1 += 1,
            None if !x.formula && matches!(x.kind, Kind::SharedStr | Kind::Inline) => t.2 += 1,
            _ => t.3 = true,
        }
    }
    v.into_iter().filter(|t| t.1 > 0 && t.2 < 2 && !t.3).map(|t| t.0).collect()
}

/// Whether each group of a table with subtotals starts a page: a manual break after the total of
/// each group but the last one. With groups inside of others, only those of the first level.
pub fn paged(h: &Sheet, r: Range) -> bool {
    paged_after(h, &subtotal_rows(h, r))
}
pub fn paged(h: &Sheet, r: Range) -> bool {
    paged_after(h, &subtotal_rows(h, r))
}
/// How many levels of groups those rows of totals are of. The last ones are the totals of the last
/// group of each level, one below the other, and the grand total.
fn depth(rows: &[u32]) -> usize {
    (rows.windows(2).rev().take_while(|w| w[0] + 1 == w[1]).count()).clamp(1, MOST_LEVELS)
}
fn paged_after(h: &Sheet, rows: &[u32]) -> bool {
    let n = depth(rows);
    // The first level is totalled where as many totals as levels are together.
    let first: Vec<u32> = rows.iter().enumerate().take(rows.len().saturating_sub(n + 1)).filter(|(k, f)| k + 1 >= n && rows[k + 1 - n] + n as u32 == **f + 1).map(|x| *x.1).collect();
    !first.is_empty() && first.iter().all(|f| h.print.breaks.0.contains(&(f + 1)))
}

/// Data > Subtotals: a total row after each change in one column, and an outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtotals {
    /// The table, with its header row.
    pub range: Range,
    /// Column whose changes start a new group.
    pub by: u32,
    /// Code of SUBTOTAL: 9 sum, 3 count, 1 average, 4 max, 5 min, 6 product.
    pub function: u8,
    pub columns: Vec<u32>,
    /// Sorts the table by `by` first when a value would come out in several groups.
    pub sort: bool,
    /// Each group starts a page.
    pub breaks: bool,
    /// Groups inside of those, from the outside in: `MOST_LEVELS` with the first.
    pub more: Vec<Inner>,
}
/// A column that groups again the rows of each group.
#[derive(Clone, Debug, PartialEq)]
pub struct Inner {
    pub by: u32,
    pub function: u8,
    pub columns: Vec<u32>,
}
/// Most groups one inside of another.
pub const MOST_LEVELS: usize = 3;
/// Functions offered, by SUBTOTAL code.
pub const FUNCTIONS: [(u8, &str); 6] = [(9, "Suma"), (3, "Cuenta"), (1, "Promedio"), (4, "Máx."), (5, "Mín."), (6, "Producto")];
const MAX_GROUPS: usize = 2000;

impl Editor {
    /// Adds the totals and the outline, in place of those there are. Returns where the table ends up.
    pub fn subtotals(&mut self, l: &mut Workbook, i: usize, s: &Subtotals) -> R<Range> {
        self.outline_unlocked(l, i)?;
        let r = s.range;
        if l.sheets[i].tables.iter().any(|t| t.range.f0 <= r.f1 && t.range.f1 >= r.f0 && t.range.c0 <= r.c1 && t.range.c1 >= r.c0) {
            return Err("Una tabla no lleva subtotales: ponle una fila de totales o conviértela antes en rango".into());
        }
        self.joined(l, |e, l| {
            let range = e.drop_subtotals(l, i, s.range)?;
            let h = &l.sheets[i];
            let by: Vec<u32> = std::iter::once(s.by).chain(s.more.iter().map(|m| m.by)).collect();
            // Of each level: the values of the groups already closed, and the last ones. Nothing to
            // sort if they all come together.
            let mut seen = HashSet::new();
            let mut last: Vec<String> = vec![];
            let apart = (range.f0 + 1..=range.f1).any(|f| {
                let k: Vec<String> = by.iter().map(|c| l.visible(h, f, *c).to_lowercase()).collect();
                let same = k.iter().zip(&last).take_while(|x| x.0 == x.1).count();
                let again = (same..k.len()).any(|n| !seen.insert(k[..=n].to_vec()));
                last = k;
                again
            });
            if s.sort && apart {
                e.sort_by(l, i, range, &by.iter().map(|c| (*c, false)).collect::<Vec<_>>(), true)?;
            }
            let r = e.add_subtotals(l, i, &Subtotals { range, ..s.clone() })?;
            e.heights(l, i, (r.f0..=r.f1.min(r.f0 + 5000)).collect());
            Ok(r)
        })
    }
    /// Takes the total rows of Subtotals out of the range, and their outline. Returns what is left.
    pub fn remove_subtotals(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<Range> {
        self.outline_unlocked(l, i)?;
        if subtotal_rows(&l.sheets[i], r).is_empty() {
            return Err("La tabla no tiene subtotales".into());
        }
        self.drop_subtotals(l, i, r)
    }
    fn drop_subtotals(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<Range> {
        let rows = subtotal_rows(&l.sheets[i], r);
        if rows.is_empty() {
            return Ok(r);
        }
        self.whole(l, (i, r), |e, l| {
            // What was folded is seen again.
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.outline.rows.change(r.f0 + 1, r.f1, -(depth(&rows) as i8 + 1));
            if paged_after(h, &rows) {
                h.print.breaks.0.retain(|b| b.checked_sub(1).is_none_or(|b| !rows.contains(&b)));
                e.k[i].print = true;
            }
            e.show(l, i, true, r.f0 + 1, r.f1, true);
            e.mark(i, true, r.f0, r.f1);
            let n = rows.len() as u32;
            e.unrecorded(|e| e.remove_rows_at(l, i, rows))?;
            e.count_shown(l);
            Ok(Range { f1: r.f1 - n, ..r })
        })
    }
    fn add_subtotals(&mut self, l: &mut Workbook, i: usize, s: &Subtotals) -> R<Range> {
        let r = s.range;
        if r.f1 <= r.f0 {
            return Err("Elige una tabla con títulos y al menos una fila de datos".into());
        }
        let levels: Vec<Inner> = std::iter::once(Inner { by: s.by, function: s.function, columns: s.columns.clone() }).chain(s.more.iter().cloned()).collect();
        if levels.len() > MOST_LEVELS {
            return Err("Son demasiados grupos, unos dentro de otros".into());
        }
        for (n, g) in levels.iter().enumerate() {
            if g.columns.is_empty() {
                return Err("Elige al menos una columna que totalizar".into());
            }
            if !(r.c0..=r.c1).contains(&g.by) || g.columns.iter().any(|c| !(r.c0..=r.c1).contains(c)) {
                return Err("Las columnas tienen que ser de la tabla".into());
            }
            if levels[..n].iter().any(|o| o.by == g.by) {
                return Err("Cada grupo tiene que ser de una columna distinta".into());
            }
            // The titles of the totals inside would be counted as if they were data.
            if g.function == 3 && levels[n + 1..].iter().any(|o| g.columns.contains(&o.by)) {
                return Err("Para contar, elige una columna que no agrupe a otro nivel".into());
            }
        }
        // Rows of data with the same value in the column of each level, compared without case. A
        // group ends where its level changes or one outside of it does.
        let h = l.sheets[i].clone();
        /// Where a total goes, in the rows there will be: its level, first row and title.
        struct Total {
            level: usize,
            from: u32,
            at: u32,
            title: String,
        }
        let mut totals: Vec<Total> = vec![];
        let mut pos: Vec<u32> = vec![];
        let mut open: Vec<(u32, String)> = vec![];
        for f in r.f0 + 1..=r.f1 + 1 {
            let now: Vec<String> = if f > r.f1 { vec![] } else { levels.iter().map(|g| l.visible(&h, f, g.by)).collect() };
            let same = open.iter().zip(&now).take_while(|(a, b)| a.1.to_lowercase() == b.to_lowercase()).count();
            while open.len() > same {
                let Some((from, title)) = open.pop() else { break };
                totals.push(Total { level: open.len(), from, at: f + pos.len() as u32, title });
                pos.push(f);
            }
            if pos.len() > MAX_GROUPS {
                return Err(format!("Salen más de {MAX_GROUPS} grupos: ordena antes la tabla por esa columna"));
            }
            open.extend(now.into_iter().skip(same).map(|t| (f + pos.len() as u32, t)));
        }
        let n = pos.len() as u32;
        let focus = Range { f1: r.f1 + n + 1, ..r };
        self.whole(l, (i, focus), |e, l| {
            // One row after each group and one for the grand total, in a single pass.
            pos.push(r.f1 + 1);
            e.insert_rows_at(l, i, pos)?;
            let mut v = vec![];
            // Each total row looks like the last one of its data, in bold.
            let total = |e: &mut Editor, l: &mut Workbook, v: &mut Vec<_>, g: &Inner, f: u32, text: String, (a, b): (u32, u32), like: u32| -> R<()> {
                for c in r.c0..=r.c1 {
                    let below = l.sheets[i].style(like, c);
                    let what = if c == g.by {
                        Some(crate::edit::Content::from_value(crate::eval::Value::Txt(text.clone())))
                    } else if g.columns.contains(&c) {
                        let col = crate::letters(c);
                        Some(crate::edit::Content { formula: Some(format!("SUBTOTAL({},{col}{}:{col}{})", g.function, a + 1, b + 1)), ..crate::edit::Content::empty() })
                    } else if below != 0 {
                        None
                    } else {
                        continue;
                    };
                    let mut st = e.derive(l, below, &Restyle::Bold(true))?;
                    if g.function == 3 && what.is_some() && c != g.by {
                        // How many there are is not an amount nor a date.
                        st = e.derive(l, st, &Restyle::Format("General".into()))?;
                    }
                    v.push((f, c, what, Some(st)));
                }
                Ok(())
            };
            // Of the rows of each level, those of its groups; and the last row of data so far.
            let mut inside = vec![Levels::default(); levels.len()];
            let mut like = r.f0;
            for (j, t) in totals.iter().enumerate() {
                if j == 0 || totals[j - 1].at + 1 != t.at {
                    like = t.at - 1;
                }
                let g = &levels[t.level];
                let title = crate::labels::subtotal(g.function, if t.title.is_empty() { crate::labels::label("(vacío)") } else { &t.title });
                total(e, l, &mut v, g, t.at, title, (t.from, t.at - 1), like)?;
                inside[t.level].add(t.from, t.at, 1);
            }
            let end = r.f1 + n;
            total(e, l, &mut v, &levels[0], end + 1, crate::labels::grand_total(s.function), (r.f0 + 1, end), like)?;
            e.change_unrecorded(l, vec![(i, v)])?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.outline.rows.change(r.f0 + 1, end, 1);
            for t in inside.iter().flat_map(Levels::runs) {
                h.outline.rows.change(t.0, t.1 - 1, 1);
            }
            if s.breaks {
                let mut ends: Vec<u32> = totals.iter().filter(|t| t.level == 0).map(|t| t.at + 1).collect();
                ends.pop();
                if h.print.breaks.0.len() + ends.len() > crate::pages::MAX_BREAKS {
                    return Err("Son demasiados saltos de página".into());
                }
                let b = &mut h.print.breaks.0;
                b.extend(ends);
                b.light_sort();
                b.dedup();
                e.k[i].print = true;
            }
            e.mark(i, true, r.f0, end + 1);
            Ok(focus)
        })
    }
}

#[cfg(test)]
#[path = "subtotals_tests.rs"]
mod tests;
