//! The standard filter: up to eight conditions on any of the columns, joined by AND and OR, hiding the
//! other rows or copying those that meet them elsewhere.
//!
//! AND goes before OR, as in LibreOffice. What a column filter of Excel can say is kept as one; the
//! rest goes to [`Filter::any`].
use crate::edit::{Editor, R};
use crate::filter::{Branch, Comparison, Condition, Criterion, Filter};
use crate::filter_more::Destination;
use crate::{Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use std::collections::{BTreeSet, HashSet};

/// Conditions of a standard filter.
pub const MAX_LINES: usize = 8;

/// A condition of the standard filter.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Joined by OR to the one before.
    pub or: bool,
    pub col: u32,
    /// One [`Condition`], or the largest or smallest ones.
    pub what: Criterion,
}

/// The filter that is changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Whose {
    Sheet,
    /// The one of that table of the sheet.
    Table(usize),
    /// None yet: the sheet gets one there.
    New(Range),
}

/// A text as it is in a condition: `*`, `?` and `~` are themselves, not wildcards.
pub fn escape(s: &str) -> String {
    s.chars().fold(String::new(), |mut o, c| {
        if matches!(c, '*' | '?' | '~') {
            o.push('~');
        }
        o.push(c);
        o
    })
}

fn branches(lines: &[Line]) -> Vec<Branch> {
    let mut v: Vec<Branch> = vec![];
    for x in lines {
        match v.last_mut().filter(|_| !x.or) {
            Some(b) => b.push((x.col, x.what.clone())),
            None => v.push(vec![(x.col, x.what.clone())]),
        }
    }
    v
}

/// What each column asks, if everything is joined by AND and Excel can say it.
fn by_columns(b: &Branch) -> Option<Vec<(u32, Criterion)>> {
    let mut o: Vec<(u32, Criterion)> = vec![];
    for (c, x) in b {
        match (o.iter_mut().find(|y| y.0 == *c).map(|y| &mut y.1), x) {
            (None, x) => o.push((*c, x.clone())),
            (Some(Criterion::Conditions { y, list }), Criterion::Conditions { list: more, .. }) if list.len() + more.len() <= 2 => {
                *y = true;
                list.extend(more.iter().cloned());
            }
            _ => return None,
        }
    }
    Some(o)
}

impl Workbook {
    /// Several values of one column joined by OR, as the list of them that Excel has.
    fn as_values(&self, h: &Sheet, r: Range, v: &[Branch]) -> Option<(u32, Criterion)> {
        let col = v.first()?.first()?.0;
        let mut wanted: Vec<&Condition> = vec![];
        for b in v {
            let [(c, Criterion::Conditions { list, .. })] = &b[..] else { return None };
            let [k] = &list[..] else { return None };
            if *c != col || k.op != Comparison::Equals || k.value.contains(['*', '?', '~']) {
                return None;
            }
            wanted.push(k);
        }
        // As they are seen, which is what a list says.
        let mut found = vec![false; wanted.len()];
        let mut texts = BTreeSet::new();
        for f in r.f0 + 1..=r.f1.min(h.used.0.saturating_sub(1)) {
            let (t, n) = (self.visible(h, f, col), h.cell(f, col).and_then(|x| self.number(x)));
            for (k, found) in wanted.iter().zip(&mut found) {
                if k.matches(&t, n) {
                    *found = true;
                    texts.insert(t.trim().to_lowercase());
                }
            }
        }
        // One that is not there is not known how it would be seen, if it is a number.
        if wanted.iter().zip(found).any(|(k, found)| !found && k.value.trim().parse::<f64>().is_ok()) {
            return None;
        }
        texts.extend(wanted.iter().map(|k| k.value.trim().to_lowercase()).filter(|t| t.parse::<f64>().is_err()));
        Some((col, Criterion::Values(texts)))
    }
    /// The filter that these lines say, with what `kept` columns of `old` already asked.
    fn filter_of(&self, h: &Sheet, r: Range, lines: &[Line], old: Option<&Filter>, kept: &[u32]) -> Filter {
        let mut g = Filter::new(r);
        if let Some(old) = old {
            g.criteria.extend(old.criteria.iter().filter(|x| kept.contains(x.0)).map(|(c, x)| (*c, x.clone())));
        }
        let v = branches(lines);
        let simple = match &v[..] {
            [] => return g,
            [b] => by_columns(b),
            [a, b] if a.len() == 1 && b.len() == 1 && a[0].0 == b[0].0 => match (&a[0].1, &b[0].1) {
                (Criterion::Conditions { list: p, .. }, Criterion::Conditions { list: q, .. }) if p.len() + q.len() == 2 => {
                    Some(vec![(a[0].0, Criterion::Conditions { y: false, list: [&p[..], &q[..]].concat() })])
                }
                _ => None,
            },
            v => self.as_values(h, r, v).map(|x| vec![x]),
        };
        match simple.filter(|v| !v.iter().any(|x| g.criteria.contains_key(&x.0))) {
            Some(v) => g.criteria.extend(v),
            None => g.any = v,
        }
        g
    }
    /// The filter as lines, and the columns whose criterion does not fit in them: a colour, a long
    /// list of values… `None`: not even the conditions joined by OR fit.
    pub fn filter_lines(&self, h: &Sheet, g: &Filter) -> Option<(Vec<Line>, Vec<u32>)> {
        let mut all: Vec<Branch> = if g.any.is_empty() { vec![vec![]] } else { g.any.clone() };
        let fits = |v: &[Branch]| v.iter().map(Vec::len).sum::<usize>() <= MAX_LINES;
        if !fits(&all) || g.any.iter().flatten().any(|x| !matches!(x.1, Criterion::Conditions { .. } | Criterion::Top { .. } | Criterion::Values(_))) {
            return None;
        }
        // One condition in each.
        let one = |k: &Condition| Criterion::Conditions { y: false, list: vec![k.clone()] };
        let options = |c: u32, x: &Criterion| -> Option<Vec<Branch>> {
            match x {
                Criterion::Conditions { y: true, list } => Some(vec![list.iter().map(|k| (c, one(k))).collect()]),
                Criterion::Conditions { list, .. } => Some(list.iter().map(|k| vec![(c, one(k))]).collect()),
                Criterion::Top { .. } => Some(vec![vec![(c, x.clone())]]),
                Criterion::Values(v) if (1..=MAX_LINES).contains(&v.len()) => {
                    // As they are written in the cells.
                    let mut texts: Vec<(&String, String)> = v.iter().map(|t| (t, t.clone())).collect();
                    for f in g.range.f0 + 1..=g.range.f1.min(h.used.0.saturating_sub(1)) {
                        let t = self.visible(h, f, c).trim().to_string();
                        let low = t.to_lowercase();
                        if let Some(x) = texts.iter_mut().find(|x| *x.0 == low && x.1 == *x.0) {
                            x.1 = t;
                        }
                    }
                    Some(texts.into_iter().map(|(_, t)| vec![(c, one(&Condition { op: Comparison::Equals, value: escape(&t) }))]).collect())
                }
                _ => None,
            }
        };
        let times = |all: &[Branch], v: &[Branch]| -> Vec<Branch> { all.iter().flat_map(|a| v.iter().map(move |b| a.iter().chain(b).cloned().collect())).collect() };
        // Lists of values inside of the ones joined by OR, one by one.
        if g.any.iter().flatten().any(|x| matches!(x.1, Criterion::Values(_))) {
            let mut v = vec![];
            for b in &g.any {
                let mut these: Vec<Branch> = vec![vec![]];
                for (c, x) in b {
                    these = times(&these, &options(*c, x)?);
                    if !fits(&these) {
                        return None;
                    }
                }
                v.extend(these);
            }
            all = v;
        }
        let mut kept = vec![];
        for (c, x) in &g.criteria {
            match options(*c, x).map(|v| times(&all, &v)).filter(|v| fits(v)) {
                Some(v) => all = v,
                None => kept.push(*c),
            }
        }
        if !fits(&all) {
            return None;
        }
        let lines = all.into_iter().enumerate().flat_map(|(n, b)| b.into_iter().enumerate().map(move |(k, (col, what))| Line { or: n > 0 && k == 0, col, what }));
        Some((lines.collect(), kept))
    }
}

impl Editor {
    /// Sets the conditions of a filter, or none, besides those of the `kept` columns. Returns how many
    /// rows meet them. With `Destination::Copy` the filter there is does not change; `unique` leaves
    /// out of the copy the rows that are like another.
    #[allow(clippy::too_many_arguments)]
    pub fn standard_filter(&mut self, l: &mut Workbook, i: usize, whose: Whose, lines: &[Line], kept: &[u32], to: Destination, unique: bool) -> R<usize> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        let old = match whose {
            Whose::Sheet => Some(h.filter.as_ref().ok_or("No hay ningún filtro")?),
            Whose::Table(k) => Some(h.tables.get(k).and_then(|t| t.filter.as_ref()).ok_or("La tabla no tiene botones de filtro")?),
            Whose::New(_) => None,
        };
        let r = match (old, whose) {
            (Some(g), _) => g.range,
            (_, Whose::New(r)) => r,
            _ => return Err("No hay ningún filtro".into()),
        };
        if r.f1 <= r.f0 || r.f1 >= MAX_ROWS || r.c1 >= MAX_COLS {
            return Err("El filtro necesita una fila de títulos y datos debajo".into());
        }
        if lines.len() > MAX_LINES {
            return Err("Son demasiadas condiciones".into());
        }
        for x in lines {
            if x.col < r.c0 || x.col > r.c1 {
                return Err("Esa columna está fuera del filtro".into());
            }
            match &x.what {
                Criterion::Conditions { list, .. } if list.len() == 1 => {}
                Criterion::Top { percent, n, .. } => crate::filter::top_allowed(*percent, *n)?,
                _ => return Err("Ese filtro no se sabe aplicar".into()),
            }
        }
        if old.is_some_and(|g| g.criteria.iter().any(|(c, x)| kept.contains(c) && *x == Criterion::Other)) {
            return Err("Hay otra columna con un filtro especial (por fecha, por encima de la media…) que aquí no se sabe aplicar".into());
        }
        let g = l.filter_of(h, r, lines, old, kept);
        if let Destination::Copy(j, f, c) = to {
            if l.sheets.get(j).is_none() {
                return Err("No existe esa hoja".into());
            }
            let (a, _, shown) = l.shown_rows(i, Some(&g), r);
            let mut rows: Vec<u32> = (a..).zip(&shown).filter(|x| *x.1).map(|x| x.0).collect();
            if unique {
                let mut seen = HashSet::new();
                rows.retain(|f| seen.insert((r.c0..=r.c1).map(|c| l.visible(h, *f, c).trim().to_lowercase()).collect::<Vec<_>>()));
            }
            self.copy_rows(l, i, r, &rows, (j, f, c))?;
            return Ok(rows.len());
        }
        match whose {
            Whose::Table(k) => self.set_table_filter(l, i, k, g)?,
            // A table there would have two filters.
            Whose::New(r) => self.joined(l, |e, l| {
                e.filter_values(l, i, Some(r))?;
                e.with_filter(l, i, |_| Ok(Some(g)))
            })?,
            Whose::Sheet => self.with_filter(l, i, |_| Ok(Some(g)))?,
        }
        let h = &l.sheets[i];
        let g = match whose {
            Whose::Table(k) => h.tables[k].filter.as_ref(),
            _ => h.filter.as_ref(),
        };
        let r = g.map_or(r, |g| g.range);
        Ok((r.f0 + 1..=r.f1.min(h.used.0.saturating_sub(1))).filter(|f| h.height.size(*f) > 0.).count())
    }
}

#[cfg(test)]
#[path = "standard_filter_tests.rs"]
mod tests;
