//! Commands over many cells at once: a column of a million rows, or a million rows with ten columns. The
//! rows are written again one after the other, instead of keeping each cell before and after, and to undo
//! them the sheet there was is kept.
use crate::dump::{CONTENT, STYLE};
use crate::edit::{Clipboard, Editor, R};
use crate::eval::Value;
use crate::fill::Line;
use crate::functions::shift;
use crate::plain::Original;
use crate::recalc::{Graph, Pos};
use crate::row::Row;
use crate::{Cell, Formula, Kind, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use std::sync::Arc;

/// Fewer cells than these are changed one by one.
pub(crate) const MANY: u64 = if cfg!(test) { 40 } else { 50_000 };
/// The sheet is copied: it is only worth it if a good part of it changes.
const PART: u64 = 64;
/// Longer ones may be too long only in some of their copies.
const MAX_COPIED: usize = 8_000;

pub(crate) fn area(r: &Range) -> u64 {
    (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64
}

/// What a cell gets.
pub(crate) enum Gets {
    /// What there is in that one of the source; `None`, its look stays.
    Copy(u32, u32, Option<u16>),
    /// This number or this text, and this look.
    Is(Value, u16),
    /// Nothing, and this look.
    Empty(Option<u16>),
    /// It stays as it is.
    Stays,
}

/// The cells of a row as they are put.
pub(crate) struct Laying<'a> {
    pub out: &'a mut Vec<Cell>,
    /// The texts that are new, and those the sheet had.
    new: &'a mut String,
    had: usize,
}
impl Laying<'_> {
    /// What a cell has now that its letters changed with its look.
    fn restyled(&mut self, t: &crate::rich::After) -> (Kind, u64) {
        match t {
            crate::rich::After::Shared(d) => (Kind::SharedStr, *d),
            crate::rich::After::Plain(t) => (Kind::Inline, self.text(t)),
        }
    }
    pub fn text(&mut self, t: &str) -> u64 {
        let a = self.had + self.new.len();
        self.new.push_str(t);
        (a as u64) << 24 | (t.len() as u64).min(0xFF_FFFF)
    }
}

/// Formulas of a column that are being copied: the first one of those that say the same.
struct Copied {
    original: Original,
    shared: u32,
}

impl Editor {
    /// Whether those cells are changed that way: they are many, and nothing in the workbook needs to look
    /// at each one of them.
    pub(crate) fn in_bulk(&self, l: &Workbook, i: usize, r: Range, content: bool) -> bool {
        let Some(h) = l.sheets.get(i) else { return false };
        let n = area(&r);
        let touches = |x: &Range| crate::areas::intersect(*x, r).is_some();
        #[cfg(test)]
        if self.one_by_one {
            return false;
        }
        n >= MANY
            && n >= h.cells.len() as u64 / PART
            && r.f1 < MAX_ROWS
            && r.c1 < MAX_COLS
            && !self.is_csv()
            && l.changes.is_none()
            && !h.protected
            && !h.truncated
            && !(content
                && (l.calculation.manual
                    || l.calculation.iterate
                    || !l.books.is_empty()
                    || h.has_filtered(r.f0, r.f1)
                    || l.sheets.iter().any(|h| !h.loaded || !h.arrays.is_empty() || !h.data_tables.is_empty())
                    || h.pivots.iter().any(touches)
                    || h.tables.iter().any(|t| t.header && touches(&Range { f1: t.range.f0, ..t.range }))))
            && h.rows.is_sorted_by(|a, b| a.num < b.num)
            // A cell twice is only in a broken file.
            && (0..h.rows.len()).all(|k| h.row_range(k).is_sorted_by(|a, b| a.col < b.col))
    }

    /// Writes the rows of `r` again: `put` gets the number of each one, what it has inside `r` and where to
    /// leave what it will have, in order. Inside `whole`.
    pub(crate) fn lay_rect(&mut self, l: &mut Workbook, i: usize, r: Range, marks: u8, put: &mut dyn FnMut(&mut Editor, &mut Workbook, u32, &[Cell], &mut Laying) -> R<()>) -> R<()> {
        let old = l.sheets[i].clone();
        let (from, to) = (old.rows.partition_point(|x| x.num < r.f0), old.rows.partition_point(|x| x.num <= r.f1));
        let last = |v: &[Row]| v.iter().map(|x| x.range().end).max().unwrap_or(0);
        let mut rows: Vec<Row> = Vec::with_capacity(old.rows.len().max(from + (r.f1 - r.f0 + 1) as usize + old.rows.len() - to));
        let mut cells: Vec<Cell> = Vec::with_capacity(old.cells.len() + 16);
        let (mut new, had) = (String::new(), old.texts.len());
        // Those before stay where they are.
        rows.extend_from_slice(&old.rows[..from]);
        cells.extend_from_slice(&old.cells[..last(&old.rows[..from])]);
        let mut used = (0, 0);
        // The rows whose changes are still to be noted: they are nearly always the same ones.
        let mut touched: Option<Range> = None;
        let mut k = from;
        for f in r.f0..=r.f1 {
            crate::apart::go_on_at(f)?;
            let row = old.rows[k..to].first().filter(|x| x.num == f);
            k += row.is_some() as usize;
            let own = row.map_or(&[][..], |x| &old.cells[x.range()]);
            let (a, b) = (own.partition_point(|c| (c.col as u32) < r.c0), own.partition_point(|c| c.col as u32 <= r.c1));
            let begin = cells.len();
            cells.extend_from_slice(&own[..a]);
            let first = cells.len();
            put(self, l, f, &own[a..b], &mut Laying { out: &mut cells, new: &mut new, had })?;
            if let Some(c) = cells[first..].iter().rfind(|c| c.kind != Kind::Blank || c.formula) {
                used = (f + 1, used.1.max(c.col as u32 + 1));
            }
            if b > a || cells.len() > first {
                let ends = (cells.get(first..).and_then(|v| v.first()), own[a..b].first(), cells[first..].last(), own[a..b].last());
                let c0 = [ends.0, ends.1].into_iter().flatten().map(|c| c.col).min().unwrap_or(0);
                let c1 = [ends.2, ends.3].into_iter().flatten().map(|c| c.col).max().unwrap_or(0);
                let here = (c0 as u32, c1 as u32);
                match &mut touched {
                    Some(t) if (t.c0, t.c1, t.f1 + 1) == (here.0, here.1, f) => t.f1 = f,
                    t => {
                        let new = Range { f0: f, f1: f, c0: here.0, c1: here.1 };
                        if let Some(t) = t.replace(new) {
                            self.k[i].cells.add_rect(t, marks);
                        }
                    }
                }
            }
            cells.extend_from_slice(&own[b..]);
            let style = row.and_then(Row::style);
            if cells.len() > begin || style.is_some() {
                rows.push(Row::new(f, begin as u32, style).sized(cells.len() - begin));
            }
        }
        if let Some(t) = touched {
            self.k[i].cells.add_rect(t, marks);
        }
        // Those after go on sharing what they share.
        let after = &old.rows[to..];
        if let Some(low) = after.iter().map(|x| x.begin).min() {
            let at = cells.len() as u32;
            cells.extend_from_slice(&old.cells[low as usize..last(after).max(low as usize)]);
            rows.extend(after.iter().map(|x| x.at(x.begin - low + at)));
        }
        drop(old);
        let h = Arc::make_mut(&mut l.sheets[i]);
        (h.rows, h.cells) = (rows.into(), cells.into());
        if !new.is_empty() {
            h.texts.push_str(&new);
        }
        let was = h.used;
        h.used = (was.0.max(used.0), was.1.max(used.1));
        if marks & CONTENT != 0 {
            h.tighten(r.f1 + 1 >= was.0, r.c1 + 1 >= was.1);
        }
        for x in &mut h.conditional {
            if x.ranges.iter().any(|g| crate::areas::intersect(*g, r).is_some()) {
                x.forget();
            }
        }
        Ok(())
    }

    /// The formulas inside `r` are now those, in order, and all that depends on what changed is computed.
    pub(crate) fn settle_rect(&mut self, l: &mut Workbook, i: usize, r: Range, new: Vec<(u32, u16, Formula)>) {
        let h = Arc::make_mut(&mut l.sheets[i]);
        let inside = |x: &(u32, u16, Formula)| r.contains(x.0, x.1 as u32);
        let had = h.formulas.iter().any(inside);
        let what: Vec<Pos> = new.iter().map(|x| (i, x.0, x.1 as u32)).collect();
        if had || !new.is_empty() {
            let old = std::mem::take(&mut h.formulas);
            let mut v = Vec::with_capacity(old.len() + new.len());
            let mut new = new.into_iter().peekable();
            for x in old.iter().filter(|x| !inside(x)) {
                while let Some(n) = new.next_if(|n| (n.0, n.1) < (x.0, x.1)) {
                    v.push(n);
                }
                v.push(x.clone());
            }
            v.extend(new);
            h.formulas = v.into();
        }
        if !h.no_value.is_empty() {
            h.no_value.retain(|p| !r.contains(p.0, p.1));
        }
        self.graph = None;
        let mut start = what.len();
        let mut what = what;
        if had || start > 0 {
            self.compute = true;
        }
        // The others are read to see if any of them needs this. If they are few, they alone.
        let others = || l.sheets.iter().enumerate().flat_map(|(j, h)| h.formulas.iter().map(move |x| (j, x.0, x.1 as u32))).filter(|p| p.0 != i || !r.contains(p.1, p.2));
        let n = l.sheets.iter().map(|h| h.formulas.len()).sum::<usize>() - start;
        if n > 0 && (n > 1000 || crate::recalc::any_reads(l, others(), i, r)) {
            let g = Graph::new(l);
            what.extend(g.reach(l, &[(i, r)], true));
            self.graph = Some(g);
            what.sort_unstable();
            what.dedup();
            start = what.len();
        }
        if start > 0 {
            self.recompute_all(l, &what);
        }
    }

    /// Gives each cell of `r` what `gets` says, taken from `from`: a sheet as it was, of this workbook.
    /// `values`: only what formulas give.
    pub(crate) fn lay_copies(&mut self, l: &mut Workbook, i: usize, r: Range, from: &Arc<Sheet>, values: bool, gets: &mut dyn FnMut(u32, u32) -> Gets) -> R<()> {
        l.room_for_rect(i, r)?;
        let old = l.sheets[i].clone();
        // The texts of the same sheet are already there.
        let same = Arc::ptr_eq(&old, from);
        let mut formulas: Vec<(u32, u16, Formula)> = vec![];
        let mut bases: std::collections::HashMap<u32, (u32, u16, Box<str>)> = Default::default();
        let mut next = old.bases.keys().max().map_or(0, |k| k.saturating_add(1));
        let mut columns: Vec<Option<Copied>> = (r.c0..=r.c1).map(|_| None).collect();
        // The row of the source that was the last one looked for, and where its formulas are.
        let mut source: (u32, &[Cell], usize) = (u32::MAX, &[], 0);
        let mut text = (u64::MAX, 0);
        let mut row = 0;
        let mut kept = 0;
        self.lay_rect(l, i, r, CONTENT | STYLE, &mut |_, _, f, own, o| {
            let mut own = own.iter().peekable();
            while old.rows.get(row).is_some_and(|x| x.num < f) {
                row += 1;
            }
            let base = old.rows.get(row).filter(|x| x.num == f);
            for c in r.c0..=r.c1 {
                let mine = own.next_if(|x| x.col as u32 == c).copied();
                let look = |s: Option<u16>| s.or(mine.map(|x| x.style)).unwrap_or_else(|| old.style_in(base, c));
                let (cell, style) = match gets(f, c) {
                    Gets::Stays => {
                        o.out.extend(mine);
                        if mine.is_some_and(|x| x.formula) {
                            // Both are in order.
                            kept += old.formulas[kept..].partition_point(|x| (x.0, x.1 as u32) < (f, c));
                            formulas.extend(old.formulas.get(kept).filter(|x| (x.0, x.1 as u32) == (f, c)).cloned());
                        }
                        continue;
                    }
                    Gets::Is(Value::Num(x), s) if !x.is_finite() => (Some((Kind::Error, crate::eval::NUM as u64, false)), s),
                    Gets::Is(Value::Num(x), s) => (Some((Kind::Num, x.to_bits(), false)), s),
                    Gets::Is(Value::Txt(t), s) => (Some((Kind::Inline, o.text(&t), false)), s),
                    Gets::Is(_, s) => (None, s),
                    Gets::Empty(s) => (None, look(s)),
                    Gets::Copy(sf, sc, s) => {
                        if source.0 != sf {
                            source = (sf, from.row(sf), from.formulas.partition_point(|x| x.0 < sf));
                        }
                        let x = source.1.binary_search_by_key(&sc, |x| x.col as u32).ok().map(|k| source.1[k]);
                        let formula = x.filter(|x| x.formula && !values).and_then(|_| {
                            let v = &from.formulas[source.2..];
                            v.iter().take_while(|x| x.0 == sf).find(|x| x.1 as u32 == sc).map(|x| &x.2)
                        });
                        if let Some(t) = formula {
                            let new = copy(from, t, (sf, sc), (f, c), &mut columns[(c - r.c0) as usize], &mut bases, &mut next);
                            formulas.push((f, c as u16, new));
                            (Some((Kind::Num, 0f64.to_bits(), true)), look(s))
                        } else {
                            let x = x.filter(|x| x.kind != Kind::Blank).map(|x| {
                                let datum = if same || x.kind != Kind::Inline {
                                    x.datum
                                } else {
                                    // The same one again and again is written once.
                                    if text.0 != x.datum {
                                        let (a, n) = ((x.datum >> 24) as usize, (x.datum & 0xFF_FFFF) as usize);
                                        text = (x.datum, o.text(from.texts.get(a..a + n).unwrap_or_default()));
                                    }
                                    text.1
                                };
                                (x.kind, datum, false)
                            });
                            (x, look(s))
                        }
                    }
                };
                match cell {
                    Some((kind, datum, formula)) => o.out.push(Cell { datum, col: c as u16, style, kind, formula }),
                    // One without a style where its row or its column has one is not like one that is not there.
                    None if style != 0 || old.style_in(base, c) != 0 => o.out.push(Cell { datum: 0, col: c as u16, style, kind: Kind::Blank, formula: false }),
                    None => {}
                }
            }
            Ok(())
        })?;
        Arc::make_mut(&mut l.sheets[i]).bases.extend(bases);
        self.settle_rect(l, i, r, formulas);
        Ok(())
    }

    /// Leaves those cells without anything but their look.
    pub(crate) fn lay_nothing(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<()> {
        let old = l.sheets[i].clone();
        self.lay_rect(l, i, r, CONTENT, &mut |_, _, f, own, o| {
            let mut base = None;
            for x in own {
                if x.style != 0 || old.style_in(*base.get_or_insert_with(|| old.row_index(f).map(|k| &old.rows[k])), x.col as u32) != 0 {
                    o.out.push(Cell { datum: 0, kind: Kind::Blank, formula: false, ..*x });
                }
            }
            Ok(())
        })?;
        drop(old);
        self.settle_rect(l, i, r, vec![]);
        Ok(())
    }

    /// Gives those cells the style that `new` makes of the one they have.
    pub(crate) fn lay_styles(&mut self, l: &mut Workbook, i: usize, r: Range, new: &mut dyn FnMut(&mut Editor, &mut Workbook, u16, u32, u32) -> R<u16>) -> R<()> {
        l.room_for_rect(i, r)?;
        let old = l.sheets[i].clone();
        let filtered = old.has_filtered(r.f0, r.f1);
        let restyled = std::mem::take(&mut self.restyled);
        let done = self.lay_rect(l, i, r, STYLE | if restyled.is_empty() { 0 } else { CONTENT }, &mut |s, l, f, own, o| {
            if filtered && old.filtered(f) {
                o.out.extend_from_slice(own);
                return Ok(());
            }
            let row = old.row_index(f).map(|k| &old.rows[k]);
            let mut own = own.iter().peekable();
            for c in r.c0..=r.c1 {
                let mine = own.next_if(|x| x.col as u32 == c);
                let under = if mine.is_none_or(|x| x.kind == Kind::Blank && !x.formula) { old.style_in(row, c) } else { 1 };
                let style = new(s, l, mine.map_or(under, |x| x.style), f, c)?;
                let mut x = Cell { style, ..mine.copied().unwrap_or(Cell { datum: 0, col: c as u16, style, kind: Kind::Blank, formula: false }) };
                if let Some(t) = restyled.get(&(i, f, c)) {
                    (x.kind, x.datum) = o.restyled(t);
                }
                if x.kind != Kind::Blank || x.formula || style != 0 || under != 0 {
                    o.out.push(x);
                }
            }
            Ok(())
        });
        self.restyled = restyled;
        self.styles_written(l);
        done
    }

    /// The same for the cells that there are in whole columns: the others take the style of their column.
    pub(crate) fn lay_styles_in_columns(&mut self, l: &mut Workbook, i: usize, r: Range, new: &mut dyn FnMut(&mut Editor, &mut Workbook, u16, u32, u32) -> R<u16>) -> R<()> {
        let restyled = std::mem::take(&mut self.restyled);
        let done = self.lay_rect(l, i, r, STYLE | if restyled.is_empty() { 0 } else { CONTENT }, &mut |s, l, f, own, o| {
            for x in own {
                let c = x.col as u32;
                let mut x = Cell { style: new(s, l, x.style, f, c)?, ..*x };
                if let Some(t) = restyled.get(&(i, f, c)) {
                    (x.kind, x.datum) = o.restyled(t);
                }
                o.out.push(x);
            }
            Ok(())
        });
        self.restyled = restyled;
        done
    }

    /// The texts that `cut` makes of each cell of a column go in the ones on its right, `r` with them, as if
    /// they were typed. `false`, with nothing changed: some of them is a formula.
    pub(crate) fn lay_typed(&mut self, l: &mut Workbook, i: usize, r: Range, cut: &dyn Fn(&Workbook, &Sheet, u32) -> Vec<String>) -> R<bool> {
        l.room_for_rect(i, r)?;
        let old = l.sheets[i].clone();
        let mut looks: Vec<(u16, String, u16)> = vec![];
        let mut formula = false;
        let done = self.whole(l, (i, r), |s, l| {
            s.lay_rect(l, i, r, CONTENT | STYLE, &mut |s, l, f, own, o| {
                let v = cut(l, &old, f);
                let mut own = own.iter().peekable();
                for (c, t) in (r.c0..).zip(&v) {
                    let mine = own.next_if(|x| x.col as u32 == c);
                    let (x, format) = s.read(l, i, f, c, t)?;
                    if x.formula.is_some() {
                        formula = true;
                        return Err(String::new());
                    }
                    let base = mine.map_or_else(|| old.style_without(f, c), |x| x.style);
                    let style = match format {
                        None => base,
                        Some(k) => match looks.iter().find(|x| x.0 == base && x.1 == k) {
                            Some(x) => x.2,
                            None => {
                                let e = s.derive(l, base, &crate::stylize::Restyle::Format(k.to_string()))?;
                                if looks.len() < 32 {
                                    looks.push((base, k.into(), e));
                                }
                                e
                            }
                        },
                    };
                    let (kind, datum) = match x.value.finite() {
                        Value::Num(n) => (Kind::Num, n.to_bits()),
                        Value::Log(b) => (Kind::Bool, b as u64),
                        Value::Error(e) => (Kind::Error, e as u64),
                        Value::Empty => (Kind::Blank, 0),
                        Value::Txt(t) => (Kind::Inline, o.text(&t)),
                    };
                    if kind != Kind::Blank || style != 0 || old.style_without(f, c) != 0 {
                        o.out.push(Cell { datum, col: c as u16, style, kind, formula: false });
                    }
                }
                o.out.extend(own);
                Ok(())
            })?;
            // Formulas past the pieces of a short row stay.
            let kept = |x: &&(u32, u16, Formula)| r.contains(x.0, x.1 as u32) && l.sheets[i].cell(x.0, x.1 as u32).is_some_and(|c| c.formula);
            let kept = old.formulas.iter().filter(kept).cloned().collect();
            s.settle_rect(l, i, r, kept);
            Ok(())
        });
        if formula {
            return Ok(false);
        }
        done?;
        self.heights(l, i, (r.f0..=r.f1).collect());
        Ok(true)
    }

    /// What was copied, `size` rows and columns of it at a time. From the row `near` of it on, only the cells it has.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn lay_pasted(&mut self, l: &mut Workbook, i: usize, dest: Range, from: &Arc<Sheet>, what: &Clipboard, size: (u32, u32), near: u32, values: bool) -> R<()> {
        let h = l.sheets[i].clone();
        let o = what.range;
        // The row that was looked for the last.
        let mut source: (u32, &[Cell]) = (u32::MAX, &[]);
        self.lay_copies(l, i, dest, from, values, &mut |f, c| {
            let k = ((f - dest.f0) % size.0, (c - dest.c0) % size.1);
            let (sf, sc) = (o.f0 + k.0, o.c0 + k.1);
            if source.0 != sf {
                source = (sf, from.row(sf));
            }
            match source.1.binary_search_by_key(&sc, |x| x.col as u32) {
                Ok(n) => Gets::Copy(sf, sc, (!values).then_some(source.1[n].style)),
                Err(_) if k.0 >= near && h.cell(f, c).is_none() => Gets::Stays,
                Err(_) => what.blank(k, &h, f, c, !values).map_or(Gets::Stays, |s| Gets::Empty((!values).then_some(s))),
            }
        })
    }

    /// Repeats the rows of `from` along the rest of `to`, which has them, with their rules.
    pub(crate) fn fill_repeating(&mut self, l: &mut Workbook, i: usize, from: Range, to: Range) -> R<()> {
        self.fill_lines(l, i, from, to, &[])
    }
    /// The same with those columns that go on in another way.
    fn fill_lines(&mut self, l: &mut Workbook, i: usize, from: Range, to: Range, lines: &[Line]) -> R<()> {
        let h = l.sheets[i].clone();
        let n = from.f1 - from.f0 + 1;
        let rules = self.filled_rules(l, i, &[crate::carried_rules::Spread { from, to, transpose: false }]);
        self.whole(l, (i, to), |s, l| {
            // Those of the first ones stay.
            let mut gets = |f: u32, c: u32| {
                let d = f as i64 - from.f0 as i64;
                let s = from.f0 + d.rem_euclid(n as i64) as u32;
                match lines.get((c - from.c0) as usize).and_then(|x| x.at(d)) {
                    Some(x) => Gets::Is(x, h.style(s, c)),
                    None => Gets::Copy(s, c, Some(h.style(s, c))),
                }
            };
            for r in [Range { f1: from.f0.wrapping_sub(1), ..to }, Range { f0: from.f1 + 1, ..to }] {
                if r.f0 <= r.f1 && r.f1 <= to.f1 {
                    s.lay_copies(l, i, r, &h, false, &mut gets)?;
                }
            }
            s.put_rules(l, i, rules)
        })?;
        self.heights(l, i, (to.f0..=to.f1.min(to.f0 + 5000)).collect());
        Ok(())
    }

    /// The same as `fill_in`, down or up.
    pub(crate) fn fill_down(&mut self, l: &mut Workbook, i: usize, from: Range, to: Range) -> R<()> {
        let cell = |f, c| (Self::copied(l, i, Range::single(f, c), f, c), l.sheets[i].style(f, c));
        let lines: Vec<Line> = (from.c0..=from.c1).map(|c| Line::of(l, &(from.f0..=from.f1).map(|f| cell(f, c)).collect::<Vec<_>>())).collect();
        self.fill_lines(l, i, from, to, &lines)
    }

    /// Those numbers, in order, go in their cells of `r` with their looks. The others stay.
    pub(crate) fn lay_numbers(&mut self, l: &mut Workbook, i: usize, r: Range, v: &[crate::cells::Change]) -> R<()> {
        let h = l.sheets[i].clone();
        let mut v = v.iter().peekable();
        self.whole(l, (i, r), |s, l| {
            s.lay_copies(l, i, r, &h, false, &mut |f, c| match v.next_if(|x| (x.0, x.1) == (f, c)) {
                Some((_, _, Some(x), Some(style))) => Gets::Is(x.value.clone(), *style),
                _ => Gets::Stays,
            })
        })?;
        self.heights(l, i, (r.f0..=r.f1.min(r.f0 + 5000)).collect());
        Ok(())
    }

    /// The sheet and the cells that a copy takes, if they can be laid without looking at each one.
    pub(crate) fn plain_source<'a>(&self, what: &'a Clipboard) -> Option<&'a Arc<Sheet>> {
        let (from, i, r) = what.later.as_ref()?;
        let h = from.sheets.get(*i)?;
        let ok = !what.cut && what.apart.is_none() && h.loaded && h.arrays.is_empty() && !h.has_filtered(r.f0, r.f1);
        ok.then_some(h)
    }
}

/// The formula of `from` at `s` copied to `p`: those of a column that say the same are kept once.
fn copy(from: &Sheet, t: &Formula, s: (u32, u32), p: (u32, u32), last: &mut Option<Copied>, bases: &mut std::collections::HashMap<u32, (u32, u16, Box<str>)>, next: &mut u32) -> Formula {
    let whole;
    let t = match t {
        Formula::Own(t) => &**t,
        Formula::Shared(_) => {
            whole = from.formula(s.0, s.1).unwrap_or_default();
            &whole
        }
    };
    if let Some(x) = last.as_ref().filter(|x| x.original.is_copy(s, t)) {
        return Formula::Shared(x.shared);
    }
    *last = None;
    let new = shift(t, p.0 as i64 - s.0 as i64, p.1 as i64 - s.1 as i64);
    // One that reads out of the sheet from here may not from the next one.
    if new.len() <= MAX_COPIED && *next < u32::MAX && !new.contains("#REF!") {
        if let Some(original) = Original::new(s, t) {
            bases.insert(*next, (p.0, p.1 as u16, new.into()));
            *last = Some(Copied { original, shared: *next });
            *next += 1;
            return Formula::Shared(*next - 1);
        }
    }
    Formula::Own(new.into())
}
impl Workbook {
    /// Whether the cells of `r` that are not there yet fit.
    fn room_for_rect(&self, i: usize, r: Range) -> R<()> {
        let n = area(&r) as usize;
        self.room(n).or_else(|_| self.room(n - self.sheets[i].in_range(r).count().min(n)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cells::Side;
    use crate::stylize::Restyle;
    use crate::eval::cell_value;

    fn roll(n: &mut u64, k: u32) -> u32 {
        *n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*n >> 33) as u32 % k
    }
    /// What there is in a sheet, without where it is kept.
    fn seen(l: &Workbook) -> Vec<String> {
        let one = |h: &Sheet| {
            // Those together with the same look are one in the file.
            let mut looks: Vec<(u32, u32, u16)> = vec![];
            for x in &h.col_styles {
                match looks.last_mut() {
                    Some(y) if (y.1 + 1, y.2) == (x.0, x.2) => y.1 = x.1,
                    _ => looks.push(*x),
                }
            }
            let mut v = vec![format!("{:?} {looks:?}", h.used)];
            for r in h.rows.iter() {
                for c in h.row(r.num) {
                    let c1 = c.col as u32;
                    let value = if h.no_value.contains(&(r.num, c1)) { "none".to_string() } else { format!("{:?}", cell_value(l, h, r.num, c1)) };
                    v.push(format!("{} {} {:?} {:?} {:?} {value}", r.num, c1, l.styles.style(c.style), h.formula(r.num, c1), c.formula));
                }
            }
            assert!(h.formulas.is_sorted_by(|a, b| (a.0, a.1) < (b.0, b.1)));
            assert!(h.formulas.iter().all(|x| h.cell(x.0, x.1 as u32).is_some_and(|c| c.formula)));
            v
        };
        l.sheets.iter().flat_map(|h| one(h)).collect()
    }
    fn open(b: &[u8]) -> (Workbook, Editor) {
        let mut q = ooxml::Package::from_bytes(b.to_vec()).unwrap();
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (l, Editor::from_package(q).unwrap())
    }
    /// Many cells at once give the same as one by one, also when it is undone, done again and saved.
    #[test]
    fn as_one_by_one() {
        let from: u64 = std::env::var("SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(1);
        let to = from + std::env::var("SEEDS").ok().and_then(|x| x.parse().ok()).unwrap_or(120);
        let mut laid = [0; 11];
        for seed in from..to {
            let mut n = seed * 7919;
            let (mut l, mut e) = open(&crate::blank::template("Uno").write().unwrap());
            e.add_sheet(&mut l, 1).unwrap();
            e.write(&mut l, 1, (0..20).map(|f| (f, 0, format!("K{f}"))).chain((0..20).map(|f| (f, 1, (f * 3).to_string()))).collect()).unwrap();
            let rows = 30 + roll(&mut n, 40);
            let mut v = vec![];
            for f in 0..rows {
                for c in 0..8 {
                    let t = match roll(&mut n, 12) {
                        0..=3 => roll(&mut n, 90).to_string(),
                        4 => format!("K{}", roll(&mut n, 25)),
                        5 => ["uno dos 3", "uno dos 5", "Lunes", "01/02/2024", "31/01/2024", "11:00"][roll(&mut n, 6) as usize].into(),
                        6 => format!("=B{}+1", f + 2),
                        7 => format!("=SUMA($A$1:A{})", f + 1),
                        8 => format!("=BUSCARV(\"K3\";{}!$A$1:$B$20;2;FALSO)", l.sheets[1].name),
                        _ => continue,
                    };
                    // One that reads itself says nothing.
                    v.push((f, c, t));
                }
            }
            e.write(&mut l, 0, v).unwrap();
            if roll(&mut n, 3) == 0 {
                e.style(&mut l, 0, Range { f0: 0, f1: MAX_ROWS - 1, c0: 2, c1: 3 }, &|_, _| vec![Restyle::Italic(true)]).unwrap();
            }
            let b = e.bytes(&l).unwrap();
            let (mut l, mut e) = open(&b);
            let (mut l2, mut e2) = open(&b);
            e2.one_by_one = true;
            for _ in 0..1 + roll(&mut n, 5) {
                let (f0, c0) = (roll(&mut n, rows), roll(&mut n, 8));
                let r = Range { f0, c0, f1: f0 + 12 + roll(&mut n, 40), c1: c0 + roll(&mut n, 5) };
                let (kind, to) = (roll(&mut n, 11), Range::single(roll(&mut n, 40), roll(&mut n, 12)));
                let text = roll(&mut n, 90).to_string();
                let mut act = |l: &mut Workbook, e: &mut Editor| -> String {
                    let before = e.moves();
                    let done = match kind {
                        0 => e.style(l, 0, r, &|f, _| vec![if f % 3 == 0 { Restyle::Bold(true) } else { Restyle::Format("0.00".into()) }]),
                        1 => e.delete(l, 0, r),
                        2 | 3 => {
                            let sheet = (text.len() % 2) as usize;
                            let c = Editor::copy_later(&Arc::new(l.clone()), sheet, r, String::new(), false);
                            e.paste(l, 0, to, &c, text.ends_with('3')).map(drop)
                        }
                        4 => e.fill_side(l, 0, r, Side::Down),
                        5 => e.fill_side(l, 0, r, Side::Up),
                        6 => e.fill_in(l, 0, Range { f1: r.f0 + (text.len() as u32 - 1), ..r }, r),
                        7 => e.text_to_columns(l, 0, Range { f1: r.f0 + 60, c1: r.c0, ..r }, &crate::data::Split::By(vec![' '], false).into()).map(drop),
                        // Whole columns, and the sheet.
                        8 if text.len() == 1 || text.ends_with(['4', '5', '6']) => {
                            let r = Range { f0: 0, c0: if text.len() == 1 { 0 } else { r.c0 }, f1: MAX_ROWS - 1, c1: if text.len() == 1 { MAX_COLS - 1 } else { r.c1 } };
                            e.style(l, 0, r, &|_, _| vec![Restyle::Bold(true)])
                        }
                        8 => e.style_many(l, 0, &[r, Range { f0: r.f0 + 5, c0: r.c0 + 1, f1: r.f1 + 9, c1: r.c1 + 1 }], &|k, _, _| vec![if k == 0 { Restyle::Bold(true) } else { Restyle::Italic(true) }]),
                        9 => {
                            let (side, limit) = (if text.len() == 1 { Side::Up } else { Side::Down }, text.ends_with('7').then_some(45.));
                            e.series(l, 0, r, side, crate::data::Series::Linear, 1.5, limit, if text.ends_with('2') { crate::data::Start::Is(4.) } else { crate::data::Start::First }).map(drop)
                        }
                        _ => e.write(l, 0, vec![(r.f0, r.c0, text.clone())]),
                    };
                    laid[kind as usize] += (e.moves() > before) as u32;
                    format!("{done:?}")
                };
                let at = format!("seed {seed}: {kind} {r:?} {to:?}");
                let was = seen(&l);
                let a = act(&mut l, &mut e);
                crate::recalc::runs::OFF.set(true);
                let b = act(&mut l2, &mut e2);
                crate::recalc::runs::OFF.set(false);
                assert_eq!(a, b, "{at}");
                let now = seen(&l);
                for (a, b) in now.iter().zip(&seen(&l2)) {
                    assert_eq!(a, b, "{at}");
                }
                assert_eq!(now.len(), seen(&l2).len(), "{at}");
                if a.starts_with("Ok") && now != was {
                    e.undo(&mut l, false);
                    assert_eq!(seen(&l), was, "undone, {at}");
                    e.undo(&mut l, true);
                    assert_eq!(seen(&l), now, "done again, {at}");
                }
                let (saved, _) = open(&e.bytes(&l).unwrap());
                for (a, b) in seen(&saved).iter().zip(&now) {
                    assert_eq!(a, b, "saved, {at}");
                }
            }
        }
        // Writing one is never at once.
        eprintln!("{laid:?} {}", crate::recalc::runs::DONE.get());
        assert!(laid[..10].iter().all(|n| *n > 3) && laid[10] == 0 || to - from != 120, "{laid:?}");
    }
}
