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

/// Whether each group of a table with subtotals starts a page: a manual break after each total but
/// the last ones, that of the last group and the grand total.
pub fn paged(h: &Sheet, r: Range) -> bool {
    paged_after(h, &subtotal_rows(h, r))
}
fn paged_after(h: &Sheet, rows: &[u32]) -> bool {
    rows.len() > 2 && rows[..rows.len() - 2].iter().all(|f| h.print.breaks.0.contains(&(f + 1)))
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
}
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
            let mut seen = HashSet::new();
            let mut last = None;
            let apart = (range.f0 + 1..=range.f1).any(|f| {
                let k = l.visible(h, f, s.by).to_lowercase();
                let new = last.as_ref() != Some(&k);
                last = Some(k.clone());
                new && !seen.insert(k)
            });
            if s.sort && apart {
                e.sort_by(l, i, range, &[(s.by, false)], true)?;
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
            h.outline.rows.change(r.f0 + 1, r.f1, -2);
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
        if s.columns.is_empty() {
            return Err("Elige al menos una columna que totalizar".into());
        }
        if !(r.c0..=r.c1).contains(&s.by) || s.columns.iter().any(|c| !(r.c0..=r.c1).contains(c)) {
            return Err("Las columnas tienen que ser de la tabla".into());
        }
        // Groups of data rows with the same value in `by`, compared without case.
        let h = l.sheets[i].clone();
        let key = |f: u32| l.visible(&h, f, s.by).to_lowercase();
        let mut groups: Vec<(u32, u32, String)> = vec![];
        for f in r.f0 + 1..=r.f1 {
            let k = key(f);
            match groups.last_mut() {
                Some(g) if g.2.to_lowercase() == k => g.1 = f,
                _ => groups.push((f, f, l.visible(&h, f, s.by))),
            }
            if groups.len() > MAX_GROUPS {
                return Err(format!("Salen más de {MAX_GROUPS} grupos: ordena antes la tabla por esa columna"));
            }
        }
        let n = groups.len() as u32;
        let focus = Range { f1: r.f1 + n + 1, ..r };
        self.whole(l, (i, focus), |e, l| {
            // One row after each group and one for the grand total, in a single pass.
            let pos: Vec<u32> = groups.iter().map(|g| g.1 + 1).chain([r.f1 + 1]).collect();
            e.insert_rows_at(l, i, pos)?;
            let mut v = vec![];
            // Each total row looks like the last one of its data, in bold.
            let total = |e: &mut Editor, l: &mut Workbook, v: &mut Vec<_>, f: u32, text: String, (a, b): (u32, u32), like: u32| -> R<()> {
                for c in r.c0..=r.c1 {
                    let below = l.sheets[i].style(like, c);
                    let what = if c == s.by {
                        Some(crate::edit::Content::from_value(crate::eval::Value::Txt(text.clone())))
                    } else if s.columns.contains(&c) {
                        let col = crate::letters(c);
                        Some(crate::edit::Content { formula: Some(format!("SUBTOTAL({},{col}{}:{col}{})", s.function, a + 1, b + 1)), ..crate::edit::Content::empty() })
                    } else if below != 0 {
                        None
                    } else {
                        continue;
                    };
                    let mut st = e.derive(l, below, &Restyle::Bold(true))?;
                    if s.function == 3 && what.is_some() && c != s.by {
                        // How many there are is not an amount nor a date.
                        st = e.derive(l, st, &Restyle::Format("General".into()))?;
                    }
                    v.push((f, c, what, Some(st)));
                }
                Ok(())
            };
            let mut level = Levels::default();
            for (j, g) in groups.iter().enumerate() {
                let (a, b) = (g.0 + j as u32, g.1 + j as u32);
                let title = crate::labels::subtotal(s.function, if g.2.is_empty() { crate::labels::label("(vacío)") } else { &g.2 });
                total(e, l, &mut v, b + 1, title, (a, b), b)?;
                level.change(a, b, 1);
            }
            let end = r.f1 + n;
            total(e, l, &mut v, end + 1, crate::labels::grand_total(s.function), (r.f0 + 1, end), end - 1)?;
            e.change_unrecorded(l, vec![(i, v)])?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.outline.rows.change(r.f0 + 1, end, 1);
            for t in level.runs() {
                h.outline.rows.change(t.0, t.1 - 1, 1);
            }
            if s.breaks {
                if h.print.breaks.0.len() + groups.len() > crate::pages::MAX_BREAKS {
                    return Err("Son demasiados saltos de página".into());
                }
                let ends = groups.iter().enumerate().map(|(j, g)| g.1 + j as u32 + 2);
                let b = &mut h.print.breaks.0;
                b.extend(ends.take(groups.len() - 1));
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
