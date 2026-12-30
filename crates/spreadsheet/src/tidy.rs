//! A list that came from another program, made ready to work with it: the rows with nothing in them go,
//! and so do the spaces that are too many in the texts.
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::rich::Run;
use crate::{Anchor, Kind, Range, Sheet, Workbook};
use std::cell::Cell as Count;

/// Every space that is not needed goes: at both ends of each line, and all but one between words. Those that
/// do not break the line and those with no width count too.
fn without_spaces(t: &str) -> Option<String> {
    let space = |c: char| matches!(c, ' ' | '\t' | '\u{a0}' | '\u{202f}' | '\u{2007}' | '\u{3000}');
    let nothing = |c: char| matches!(c, '\u{200b}' | '\u{feff}' | '\r');
    let mut o = String::with_capacity(t.len());
    let mut owed = false;
    for c in t.chars() {
        if space(c) {
            owed = !o.is_empty() && !o.ends_with('\n');
        } else if c == '\n' {
            owed = false;
            o.push(c);
        } else if !nothing(c) {
            if std::mem::take(&mut owed) {
                o.push(' ');
            }
            o.push(c);
        }
    }
    (o != t).then_some(o)
}
/// Where each run begins once the text is without those spaces.
fn runs_after(runs: &[Run], old: &str, new: &str) -> Vec<Run> {
    // What is left is in the same order: a letter is the next one that is the same.
    let mut left = new.char_indices().peekable();
    let mut places = vec![];
    for (i, c) in old.char_indices() {
        let Some(&(at, n)) = left.peek() else { break };
        if c == n || n == ' ' && c != ' ' && c.is_whitespace() && c != '\n' {
            places.push((i, at));
            left.next();
        }
    }
    let mut v: Vec<Run> = vec![];
    for r in runs {
        let at = places.get(places.partition_point(|p| p.0 < r.begin)).map_or(new.len(), |p| p.1);
        // One that had only spaces has nothing left.
        if v.last().is_some_and(|u| u.begin == at) {
            v.pop();
        }
        if at < new.len() {
            v.push(Run { begin: at, font: r.font.clone() });
        }
    }
    v
}

/// What came of taking away the empty rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EmptyRows {
    pub gone: usize,
    /// Those that stay because a picture, a chart, a note or a merged cell is on them.
    pub kept: usize,
}

/// The rows of a span with nothing in any of their columns, and how many more have only something over them.
fn empty_rows(h: &Sheet, a: u32, b: u32) -> (Vec<u32>, usize) {
    let n = (b - a + 1) as usize;
    let mut full = vec![false; n];
    let fill = |v: &mut Vec<bool>, f0: u32, f1: u32| {
        if f0 <= b && f1 >= a {
            v[(f0.max(a) - a) as usize..=(f1.min(b) - a) as usize].fill(true);
        }
    };
    for (f, k) in h.in_range(Range { f0: a, c0: 0, f1: b, c1: crate::MAX_COLS - 1 }) {
        if k.kind != Kind::Blank || k.formula {
            full[(f - a) as usize] = true;
        }
    }
    for x in h.arrays.wide() {
        fill(&mut full, x.range.f0, x.range.f1);
    }
    for t in &h.tables {
        // A table has at least one row.
        let (f0, f1) = (t.range.f0 + t.header as u32, t.range.f1.saturating_sub(t.totals as u32));
        if (f0..=f1).all(|f| (a..=b).contains(&f) && !full[(f - a) as usize]) {
            fill(&mut full, f0, f0);
        }
    }
    let mut over = vec![false; n];
    h.merged.iter().filter(|r| r.f0 < r.f1).for_each(|r| fill(&mut over, r.f0, r.f1));
    h.comments.keys().chain(h.threads.keys()).for_each(|p| fill(&mut over, p.0, p.0));
    h.sparklines.iter().for_each(|s| fill(&mut over, s.cell.0, s.cell.0));
    for o in &h.objects {
        if let Anchor::TwoCell(p, _) | Anchor::OneCell(p, ..) | Anchor::OnSide(p, _) | Anchor::OneCellOnSide(p, ..) = &o.anchor {
            fill(&mut over, p.row, crate::objects::end(h, &o.anchor).0 - 1);
        }
    }
    let mut kept = 0;
    let gone = (a..=b).filter(|f| {
        let k = (f - a) as usize;
        let empty = !full[k] && !h.filtered(*f);
        kept += (empty && over[k]) as usize;
        empty && !over[k]
    });
    (gone.collect(), kept)
}

impl Editor {
    /// Takes away the rows of some ranges that have nothing in the whole sheet, not only in the ranges. One
    /// step.
    pub fn remove_empty_rows(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<EmptyRows> {
        let h = l.sheets.get(i).ok_or("Esa hoja ya no existe")?;
        let last = h.tables.iter().map(|t| t.range.f1).fold(h.used.0.max(1) - 1, u32::max);
        let mut spans: Vec<(u32, u32)> = v.iter().filter(|r| r.f0 <= last).map(|r| (r.f0, r.f1.min(last))).collect();
        spans.sort_unstable();
        let mut gone = vec![];
        let mut kept = 0;
        let mut seen = 0;
        for (a, b) in spans {
            let a = a.max(seen);
            if a <= b {
                let (g, k) = empty_rows(h, a, b);
                gone.extend(g);
                kept += k;
                seen = b + 1;
            }
        }
        let n = EmptyRows { gone: gone.len(), kept };
        if gone.is_empty() {
            return Ok(n);
        }
        if self.is_csv() {
            // Its rows are not taken away: the ones below go up.
            let all = Range { f0: gone[0], c0: 0, f1: last, c1: h.used.1.max(1) - 1 };
            let positions: Vec<u32> = (all.f0..=last).collect();
            let stay: Vec<u32> = positions.iter().copied().filter(|f| gone.binary_search(f).is_err()).collect();
            self.put_back(l, i, all, &positions, &stay)?;
        } else {
            self.remove_rows_at(l, i, gone)?;
        }
        Ok(n)
    }
    /// Takes away the spaces that are too many in the texts typed in some ranges; formulas stay. Returns in
    /// how many cells.
    pub fn trim_texts(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<usize> {
        let v = crate::areas::disjoint(v);
        let Some(first) = v.first().copied() else { return Ok(0) };
        let focus = v.iter().fold(first, |a, b| Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) });
        let h = l.sheets.get(i).ok_or("Esa hoja ya no existe")?;
        let mut x = vec![];
        let mut rich = vec![];
        let row = Count::new(u32::MAX);
        for (f, k) in v.iter().flat_map(|r| h.in_range(*r)) {
            if row.replace(f) != f {
                crate::apart::go_on_at(f)?;
            }
            if k.formula || !matches!(k.kind, Kind::SharedStr | Kind::Inline) || h.array(f, k.col as u32).is_some() {
                continue;
            }
            let t = l.raw(h, k);
            let Some(new) = without_spaces(t) else { continue };
            if let Some(runs) = l.rich_runs(k).filter(|_| !new.is_empty()) {
                rich.push((x.len(), runs_after(runs, t, &new), new.clone()));
            }
            let content = if new.is_empty() { Content::empty() } else { Content::from_value(Value::Txt(new)) };
            x.push((f, k.col as u32, Some(content), None));
        }
        let n = x.len();
        for (k, runs, new) in rich {
            let d = std::sync::Arc::make_mut(&mut l.texts).add(&new, runs).ok_or("Son demasiadas celdas de una vez")?;
            if let Some(c) = x[k].2.as_mut() {
                c.shared = Some(d);
            }
        }
        if n > 0 {
            self.change(l, i, x, focus)?;
        }
        Ok(n)
    }
}

#[cfg(test)]
#[path = "tidy_tests.rs"]
mod tests;
