//! Changes that move cells or rename what formulas read, made in the workbook itself.
//!
//! What is in the parts of the package besides the cells is always fixed (see `structure`) and read again.
//! The cells are not: reading them takes longer than all the rest together. What would be done to them in
//! their part is done here to the ones there are, and when in doubt they are read again. Their part is
//! written when it is needed (see `later`).
//!
//! A sheet that is not in its part yet, as one made from a CSV, has nothing else to fix nor to read.
use crate::edit::{Axis2, Editor, R};
use crate::functions::shift;
use crate::structure::{fix, move_range, names_none, place, stretches, Op};
use crate::{Axis, Cell, Formula, Kind, Range, Row, SharedStrings, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::Package;
use std::collections::HashMap;
use std::sync::Arc;

/// What does not need to be read again.
#[derive(Default)]
pub(crate) struct Kept<'a> {
    pub(crate) texts: Option<Arc<SharedStrings>>,
    /// Sheets with their cells as they are in the part, by its name.
    pub(crate) sheets: HashMap<String, Arc<Sheet>>,
    /// The charts of the last time, that give way to those of this one.
    pub(crate) charts: Option<&'a mut crate::reader::Charts>,
    /// What there was in the cells that get another result when it is read.
    pub(crate) computed: Option<&'a mut Vec<crate::recalc::Snapshot>>,
}

/// The XML of a sheet without its rows. `None`: better to read it whole.
pub(crate) fn without_cells(q: &mut Package, part: &str) -> Option<String> {
    let b = q.shared(part).ok()?;
    let s = std::str::from_utf8(&b).ok()?;
    let p = crate::chunks::split(s).ok()?;
    // A broken file may have two.
    let second = format!("<{}sheetData", p.pre);
    (!p.after.contains(&second) && !p.rows.contains(&second)).then(|| format!("{}<{}sheetData/>{}", p.before, p.pre, p.after))
}

impl Sheet {
    /// Takes the cells of another one, and what the file says in their rows.
    pub(crate) fn adopt(&mut self, old: Arc<Sheet>) {
        let mut old = Arc::unwrap_or_clone(old);
        old.previous_heights.retain(|f, _| old.height.own(*f) == Some(0.));
        self.height = Axis::new(self.height.default, old.height.list().collect());
        self.used = used(&old, old.used.1);
        (self.rows, self.cells, self.texts, self.shell) = (old.rows, old.cells, old.texts, old.shell);
        (self.formulas, self.bases, self.no_value) = (old.formulas, old.bases, old.no_value);
        (self.arrays, self.data_tables) = (old.arrays, old.data_tables);
        self.bare = old.bare;
        (self.fixed_heights, self.previous_heights) = (old.fixed_heights, old.previous_heights);
        (self.outline.rows, self.outline.collapsed_rows) = (old.outline.rows, old.outline.collapsed_rows);
    }
}

impl Editor {
    /// What can be kept to read the package again, now that everything is written in it.
    pub(crate) fn kept(&mut self, l: &Workbook) -> Kept<'static> {
        let (unknown, copied) = (std::mem::take(&mut self.unknown), self.copied.take());
        if l.sheets.len() != self.parts.len() {
            return Kept::default();
        }
        // Where only the rows of the file are seen, those that are new in it appear.
        let known = |x: &(&String, &Arc<Sheet>)| x.1.loaded && !x.1.truncated && x.1.listed_height.is_none() && !unknown.contains(x.0);
        // A part in two places of the list is only in a broken file.
        let mut sheets = HashMap::new();
        for (p, h) in self.parts.iter().zip(&l.sheets).filter(known) {
            sheets.insert(p.clone(), h.clone());
        }
        if let Some((h, new)) = copied.and_then(|(p, new)| Some((sheets.get(&p)?.clone(), new))) {
            sheets.insert(new, h);
        }
        Kept { texts: Some(l.texts.clone()), sheets, charts: None, computed: None }
    }
}

/// Whether `operate` leaves the cells of a sheet as reading its part would after the same operation.
/// `own`: it is the sheet whose rows or columns move. `says_height`: its part says how tall a row is.
pub(crate) fn can(l: &Workbook, i: usize, own: bool, op: &Op, says_height: &dyn Fn(u32) -> bool) -> bool {
    let h = &l.sheets[i];
    if h.truncated || own && op.moves() && !h.data_tables.is_empty() {
        return false;
    }
    // A cell twice, or out of its place, is only in a broken file.
    if !h.rows.is_sorted_by(|a, b| a.num < b.num) || (0..h.rows.len()).any(|r| !h.row_range(r).is_sorted_by(|a, b| a.col < b.col)) {
        return false;
    }
    let mut last = None;
    for (_, _, t) in &h.formulas {
        if let Formula::Shared(k) = t {
            if last != Some(*k) && !h.bases.get(k).is_some_and(|b| b.2.len() <= 4 * 8192) {
                return false;
            }
            last = Some(*k);
        }
    }
    if !own || !op.moves() {
        return true;
    }
    // Rows without a height of their own in the file are as tall as what is left in them.
    let mut rows: Vec<u32> = vec![];
    if let Op::Shift { axis: Axis2::Columns, en, n } = op {
        if *n < 0 {
            let gone = Range { f0: 0, c0: *en, f1: MAX_ROWS - 1, c1: (*en as i64 - n - 1).min(MAX_COLS as i64 - 1) as u32 };
            let tall = |c: &Cell| c.kind != Kind::Blank && crate::reader::auto_height(&l.styles, &l.texts, h, c, h.width.size(c.col as u32)) as f64 > h.height.default;
            rows.extend(h.in_range(gone).filter(|x| tall(x.1)).map(|x| x.0).take(MAX_DOUBTS + 1));
        }
        rows.extend(h.merged.iter().filter(|m| m.f0 == m.f1 && move_range(**m, op).is_some_and(|r| r.c1 - r.c0 != m.c1 - m.c0)).map(|m| m.f0).take(MAX_DOUBTS + 1));
    } else {
        rows.extend(h.merged.iter().filter(|m| m.f0 < m.f1 && move_range(**m, op).is_some_and(|r| r.f0 == r.f1)).flat_map(|m| [m.f0, m.f1]).take(MAX_DOUBTS + 1));
    }
    rows.dedup();
    rows.len() <= MAX_DOUBTS && rows.iter().all(|f| says_height(*f))
}
const MAX_DOUBTS: usize = 50;
/// The part says how tall that row is.
pub(crate) fn says_height(s: &str, f: u32) -> bool {
    let r = format!("row r=\"{}\"", f + 1);
    s.find(&r).and_then(|i| s[i..].split('>').next()).is_some_and(|t| crate::chunks::attributes(&t[3..]).any(|a| a.0 == "ht"))
}

/// Whether some formula of a sheet is written in another way after `op`.
pub(crate) fn any_changes(h: &Sheet, own: bool, name: &str, op: &Op) -> bool {
    h.truncated
        || !h.loaded
        || h.formulas.iter().any(|(f, c, t)| match t {
            Formula::Own(t) => fix(t, own, name, op).is_some(),
            // Each one may read other cells.
            Formula::Shared(k) => !h.bases.get(k).is_some_and(|b| !b.2.contains('!')) && h.formula(*f, *c as u32).is_none_or(|t| fix(&t, own, name, op).is_some()),
        })
}

/// Does to the cells of sheet `i` what `structure` does to its rows in its part.
pub(crate) fn operate(l: &mut Workbook, i: usize, own: bool, name: &str, op: &Op) {
    let books = l.books.clone();
    let h = Arc::make_mut(&mut l.sheets[i]);
    let moves = own && op.moves();
    // At the end of a long sheet there is often nothing to do to them.
    let above = |x: &(u32, u16, Formula)| matches!(&x.2, Formula::Own(t) if names_none(t, op)) && place(op, x.0, x.1 as u32) == Some((x.0, x.1 as u32));
    let same = h.bases.is_empty() && h.formulas.iter().rev().all(above);
    let old = if same { Default::default() } else { std::mem::take(&mut h.formulas) };
    let bases = std::mem::take(&mut h.bases);
    let new = |v: &[(u32, u16, Formula)]| -> Vec<(u32, u16, Formula)> {
        let mut o = Vec::with_capacity(v.len());
        for (f, c, t) in v {
            let Some((nf, nc)) = (if moves { place(op, *f, *c as u32) } else { Some((*f, *c as u32)) }) else { continue };
            // In the part, shared ones are written whole.
            let t = match t {
                Formula::Own(t) if names_none(t, op) => t.clone(),
                Formula::Own(t) => fix(t, own, name, op).map_or_else(|| t.clone(), |t| as_read(t).into()),
                Formula::Shared(k) => {
                    let (bf, bc, t) = &bases[k];
                    let t = shift(t, *f as i64 - *bf as i64, *c as i64 - *bc as i64);
                    as_read(fix(&t, own, name, op).unwrap_or(t)).into()
                }
            };
            o.push((nf, nc as u16, Formula::Own(t)));
        }
        o
    };
    if !same {
        h.formulas = in_threads(&old, &new).into();
    }
    if moves {
        match op {
            Op::Shift { axis: Axis2::Columns, .. } => move_columns(h, op),
            _ => move_rows(h, op),
        }
        if !h.arrays.is_empty() || !h.arrays.left.is_empty() {
            let old = std::mem::take(&mut h.arrays);
            h.arrays.left = old.left.iter().filter_map(|p| place(op, p.0, p.1)).collect();
            for a in old.iter() {
                if let Some(range) = move_range(a.range, op) {
                    h.arrays.set((range.f0, range.c0), Some(crate::arrays::Array { range, ..*a }));
                }
            }
        }
        h.no_value = std::mem::take(&mut h.no_value).into_iter().filter_map(|p| place(op, p.0, p.1)).collect();
        h.bare = moved_bare(&h.bare, op);
        let most = match op {
            Op::Shift { axis: Axis2::Columns, n, .. } => h.used.1.saturating_add((*n).max(0) as u32),
            _ => h.used.1,
        };
        h.used = used(h, most);
    }
    // Without a result, they show the formula.
    for (f, c) in h.no_value.clone() {
        let Some(t) = h.formula(f, c) else { continue };
        let datum = h.save_text(&format!("={}", books.local(&t)));
        if let Some(x) = h.cell_mut(f, c) {
            (x.kind, x.datum) = (Kind::Inline, datum);
        }
    }
}
/// A formula as the reader leaves it.
fn as_read(t: String) -> String {
    let t = crate::sheet_span::quoted(&t).unwrap_or(t);
    if t.contains('_') { crate::arrays::known_names(t) } else { t }
}
/// The same for many formulas, shared out among several threads.
pub(crate) fn in_threads<T: Sync, U: Send>(v: &[T], f: &(impl Fn(&[T]) -> Vec<U> + Sync)) -> Vec<U> {
    let threads = if v.len() < 10_000 { 1 } else { crate::dump::threads() };
    if threads < 2 {
        return f(v);
    }
    std::thread::scope(|s| {
        let hs: Vec<_> = v.chunks(v.len().div_ceil(threads)).map(|v| s.spawn(move || f(v))).collect();
        let mut o = Vec::with_capacity(v.len());
        hs.into_iter().for_each(|h| o.extend(h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))));
        o
    })
}
/// Where the empty cells of the file are after `op`.
fn moved_bare(v: &Arc<Vec<(u32, u16)>>, op: &Op) -> Arc<Vec<(u32, u16)>> {
    if v.is_empty() {
        return v.clone();
    }
    Arc::new(v.iter().filter_map(|x| place(op, x.0, x.1 as u32)).map(|(f, c)| (f, c as u16)).collect())
}
fn move_rows(h: &mut Sheet, op: &Op) {
    let to = |f: u32| place(op, f, 0).map(|p| p.0);
    // The cells of the ones that go stay where they are, of nobody.
    match op {
        Op::Shift { axis: Axis2::Rows, en, n } => {
            let from = h.rows.partition_point(|r| r.num < *en);
            if *n < 0 {
                let end = *en as u64 + n.unsigned_abs();
                let until = h.rows.partition_point(|r| (r.num as u64) < end);
                h.rows.drain(from..until);
            } else {
                let room = h.rows.partition_point(|r| r.num as i64 + n < MAX_ROWS as i64);
                h.rows.truncate(room.max(from));
            }
            h.rows[from..].iter_mut().for_each(|r| r.num = (r.num as i64 + n) as u32);
        }
        _ => h.rows.retain_mut(|r| to(r.num).map(|f| r.num = f).is_some()),
    }
    let moved = |a: u32, b: u32| stretches(op, a, b);
    let heights = h.height.list().flat_map(|(a, b, t)| moved(a, b).into_iter().map(move |(a, b)| (a, b, t))).collect();
    h.height = Axis::new(h.height.default, heights);
    h.fixed_heights = std::mem::take(&mut h.fixed_heights).into_iter().filter_map(to).collect();
    h.previous_heights = std::mem::take(&mut h.previous_heights).into_iter().filter_map(|(f, t)| Some((to(f)?, t))).collect();
    h.outline.rows = h.outline.rows.moved(moved);
    h.outline.collapsed_rows = std::mem::take(&mut h.outline.collapsed_rows).into_iter().filter_map(to).collect();
}
fn move_columns(h: &mut Sheet, op: &Op) {
    let (rows, cells) = (std::mem::take(&mut h.rows), std::mem::take(&mut h.cells));
    h.cells.reserve_exact(cells.len());
    h.rows.reserve_exact(rows.len());
    // The same for all the rows.
    let wide = cells.iter().map(|c| c.col as usize + 1).max().unwrap_or(0);
    let to: Vec<Option<u16>> = (0..wide as u32).map(|c| place(op, 0, c).map(|p| p.1 as u16)).collect();
    // The last shared cells: where they were and where they are.
    let mut shared: Option<(u32, Row)> = None;
    for r in rows.iter().copied() {
        if let Some((_, x)) = shared.filter(|x| r.is_shared() && x.0 == r.begin) {
            h.rows.push(x.like(&r));
            continue;
        }
        h.rows.push(r.alone(h.cells.len() as u32));
        h.cells.extend(cells[r.range()].iter().filter_map(|c| Some(Cell { col: to[c.col as usize]?, ..*c })));
        h.end_row();
        if r.is_shared() {
            shared = h.share_last().map(|x| (r.begin, x));
        }
    }
}

impl Editor {
    /// The sheet only has cells and widths, and none of it has been written yet.
    pub(crate) fn only_cells(&self, l: &Workbook, i: usize) -> bool {
        let [h] = &l.sheets[..] else { return false };
        let k = &self.k[0];
        i == 0
            && self.is_fresh()
            && l.names.is_empty()
            && k.rows.is_empty()
            && k.cols.iter().all(|x| x.2.is_some() && x.3.is_none())
            && !(k.merged || k.filter || k.print || k.outline)
            && k.drawing.is_none()
            && h.merged.is_empty()
            && h.conditional.is_empty()
            && h.validations.is_empty()
            && h.sparklines.is_empty()
            && h.links.is_empty()
            && h.comments.is_empty()
            && h.objects.is_empty()
            && h.controls.is_empty()
            && h.tables.is_empty()
            && h.pivots.is_empty()
            && h.data_tables.is_empty()
            && h.scenarios.is_empty()
            && h.arrays.is_empty()
            && h.no_value.is_empty()
            && h.bases.is_empty()
            && h.col_styles.is_empty()
            && h.filter.is_none()
            && h.advanced.is_none()
            && h.fixed_heights.is_empty()
            && h.previous_heights.is_empty()
            && h.previous_widths.is_empty()
            && h.height.list().next().is_none()
            && h.print.breaks.0.is_empty()
            && h.print.breaks.1.is_empty()
            && h.outline.rows.empty()
            && h.outline.columns.empty()
            && h.rows.iter().all(|r| !r.is_shared())
    }
    /// Does the operation on a sheet with `only_cells`. Leaves the formulas to be computed.
    pub(crate) fn move_cells(&mut self, l: &mut Workbook, op: &Op) {
        let h = Arc::make_mut(&mut l.sheets[0]);
        let (rows, cells) = (std::mem::take(&mut h.rows), std::mem::take(&mut h.cells));
        h.cells.reserve_exact(cells.len());
        h.rows.reserve_exact(rows.len());
        let columns = matches!(op, Op::Shift { axis: Axis2::Columns, .. });
        let col = |c: u16| move_range(Range::single(0, c as u32), op).map(|r| r.c0 as u16);
        for r in rows.iter().copied() {
            let Some(to) = move_range(Range { f0: r.num, c0: 0, f1: r.num, c1: MAX_COLS - 1 }, op) else { continue };
            let mut new = r.at(h.cells.len() as u32);
            new.num = to.f0;
            h.rows.push(new);
            let of = &cells[r.range()];
            if columns {
                h.cells.extend(of.iter().filter_map(|c| Some(Cell { col: col(c.col)?, ..*c })));
            } else {
                h.cells.extend_from_slice(of);
            }
            h.end_row();
        }
        h.bare = moved_bare(&h.bare, op);
        let name = h.name.clone();
        h.formulas = std::mem::take(&mut h.formulas)
            .into_inner()
            .into_iter()
            .filter_map(|(f, c, t)| {
                let to = move_range(Range::single(f, c as u32), op)?;
                let t = match t {
                    Formula::Own(t) => Formula::Own(fix(&t, true, &name, op).map_or(t, String::into)),
                    shared => shared,
                };
                Some((to.f0, to.c0 as u16, t))
            })
            .collect();
        if let Op::Shift { axis: Axis2::Columns, en, n } = op {
            // New ones take the width of the column on their left.
            let end = |b: u32| if *n > 0 && b == *en { b as i64 + n } else { 0 };
            let widths = h.width.list().filter_map(|(a, b, w)| {
                let r = move_range(Range { f0: 0, c0: a, f1: 0, c1: b - 1 }, op)?;
                Some((r.c0, (r.c1 + 1).max(end(b) as u32).min(MAX_COLS), w))
            });
            h.width = Axis::new(h.width.default, widths.collect());
            for (a, b) in std::mem::take(&mut h.held_widths) {
                if let Some(r) = move_range(Range { f0: 0, c0: a, f1: 0, c1: b }, op) {
                    h.hold_widths(r.c0, (r.c1 + 1).max(end(b + 1) as u32).min(MAX_COLS) - 1, true);
                }
            }
        }
        self.after_moving(l);
    }
    /// Puts in each row of `positions` the matching row of `from`, within the columns of `r`; what is left
    /// over at the end is emptied. Only without formulas. `false`: not done.
    pub(crate) fn order_cells(&mut self, l: &mut Workbook, i: usize, r: Range, positions: &[u32], from: &[u32]) -> R<bool> {
        if !self.only_cells(l, i) || !l.sheets[0].formulas.is_empty() || l.sheets[0].protected {
            return Ok(false);
        }
        self.whole(l, (i, r), |e, l| {
            let old = l.sheets[0].clone();
            let h = Arc::make_mut(&mut l.sheets[0]);
            h.rows.clear();
            h.cells.clear();
            let range = r.c0 as u16..=r.c1 as u16;
            let mut next = positions.iter().enumerate().peekable();
            let mut rows = old.rows.iter().peekable();
            while let Some(f) = [rows.peek().map(|x| x.num), next.peek().map(|x| *x.1)].into_iter().flatten().min() {
                let own = rows.next_if(|x| x.num == f);
                h.rows.push(own.copied().unwrap_or_else(|| Row::new(f, 0, None)).at(h.cells.len() as u32));
                let own = own.map_or(&[][..], |x| &old.cells[x.range()]);
                let Some((k, _)) = next.next_if(|x| *x.1 == f) else {
                    h.cells.extend_from_slice(own);
                    h.end_row();
                    continue;
                };
                h.cells.extend(own.iter().take_while(|c| c.col < *range.start()));
                match from.get(k) {
                    Some(from) => h.cells.extend(old.row(*from).iter().filter(|c| range.contains(&c.col))),
                    None => h.cells.extend(own.iter().filter(|c| c.style != 0 && range.contains(&c.col)).map(|c| Cell { kind: Kind::Blank, datum: 0, ..*c })),
                }
                h.cells.extend(own.iter().filter(|c| c.col > *range.end()));
                h.end_row();
            }
            e.after_moving(l);
            Ok(())
        })?;
        Ok(true)
    }
    fn after_moving(&mut self, l: &mut Workbook) {
        let h = Arc::make_mut(&mut l.sheets[0]);
        h.used = used(h, u32::MAX);
        self.k[0].cells.clear();
        self.k[0].cols = h.width.list().map(|(a, b, w)| (a, b - 1, Some(w), None)).collect();
        self.forget_graph();
        self.late.moved();
        self.compute = true;
    }
}
/// Rows and columns up to the last cell with something. No column from `most` on has any: the search
/// ends when it gets there, which in a big sheet is soon.
fn used(h: &Sheet, most: u32) -> (u32, u32) {
    let last = |r: &Row| h.cells[r.range()].iter().rfind(|c| c.kind != Kind::Blank).map_or(0, |c| c.col as u32 + 1);
    let Some(k) = h.rows.iter().rposition(|r| last(r) > 0) else { return (0, 0) };
    let mut wide = 0;
    for r in &h.rows[..=k] {
        wide = wide.max(last(r));
        if wide >= most {
            break;
        }
    }
    (h.rows[k].num + 1, wide)
}

// For broken data, where only not failing and being able to save are asked.
#[cfg(test)]
thread_local!(pub(crate) static UNCHECKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// `a`, with the cells there were, is the workbook that is read whole. The results may still be to
/// come: the ones that the file does not have are computed when it is read.
#[cfg(test)]
pub(crate) fn check(a: &Workbook, b: &Workbook, results: bool) {
    use std::collections::BTreeSet;
    let lines = |h: &Sheet, unknown: bool| {
        let mut h = h.clone();
        // The file does not say it of a hidden one.
        let height = h.height.clone();
        h.fixed_heights.retain(|f| height.size(*f) > 0.);
        (h.rows, h.cells, h.texts, h.formulas, h.bases) = Default::default();
        (h.arrays, h.height, h.no_value, h.previous_heights) = (Default::default(), Axis::new(h.height.default, vec![]), Default::default(), Default::default());
        h.warnings.clear();
        h.bare = Default::default();
        h.shell = None;
        // What an array without a result had is still in the file.
        if unknown {
            h.used = (0, 0);
        }
        format!("{h:#?}")
    };
    assert_eq!(a.sheets.len(), b.sheets.len());
    for (x, y) in a.sheets.iter().zip(&b.sheets) {
        let some = |h: &Sheet| h.arrays.iter().any(|a| h.no_value.contains(&a.anchor()));
        let unknown = some(x) || some(y);
        let (p, q) = (lines(x, unknown), lines(y, unknown));
        if let Some((n, (_, r))) = p.lines().zip(q.lines()).enumerate().find(|(_, (p, q))| !results && p != q) {
            panic!("«{}»: {} is not {r}", x.name, p.lines().skip(n.saturating_sub(4)).take(5).collect::<String>());
        }
        let unknown = |f: u32, c: &Cell| !c.formula && [x, y].iter().any(|h| h.arrays.covering(f, c.col as u32).is_some_and(|a| h.no_value.contains(&a.anchor())));
        let every = |h: &Sheet| -> BTreeSet<(u32, u32)> {
            (0..h.rows.len()).flat_map(|i| h.row_range(i).iter().filter(move |c| (c.kind != Kind::Blank || c.style != 0 || c.formula) && !unknown(h.rows[i].num, c)).map(move |c| (h.rows[i].num, c.col as u32))).collect()
        };
        if let Some((f, c)) = every(x).symmetric_difference(&every(y)).next() {
            let see = |h: &Sheet| format!("{:?} {:?} {:?} {}", h.cell(*f, *c), h.formula(*f, *c), h.arrays.at(*f, *c).map(|a| (a.range, h.no_value.contains(&a.anchor()))), h.style_without(*f, *c));
            panic!("«{}» {}: {} {}", x.name, Range::single(*f, *c).a1(), see(x), see(y));
        }
        for (f, c) in every(x) {
            // Those without a result are tried again when reading.
            let results = results && ![x, y].iter().any(|h| h.no_value.contains(&(f, c)));
            let see = |l: &Workbook, h: &Sheet| {
                let k = *h.cell(f, c).unwrap();
                let t = h.formula(f, c).map(crate::arrays::known_names);
                let value = if l.raw(h, &k).is_empty() && matches!(k.kind, Kind::Num | Kind::Bool | Kind::Error) { format!("{}", k.datum) } else { l.raw(h, &k).to_string() };
                let kind = if k.kind == Kind::SharedStr { Kind::Inline } else { k.kind };
                // What an array fills is a result too.
                let (kind, value) = if (k.formula || h.arrays.filling(f, c).is_some()) && !results { (Kind::Blank, String::new()) } else { (kind, value) };
                format!("{kind:?} {value} {} {t:?} {} {:?} {:?}", k.style, results && h.no_value.contains(&(f, c)), h.arrays.at(f, c).map(|a| (a.range, a.fill)), l.rich_runs(&k).map(<[_]>::len))
            };
            assert_eq!(see(a, x), see(b, y), "{} {}", x.name, Range::single(f, c).a1());
        }
        if results {
            continue;
        }
        let shape = |h: &Sheet| h.rows.iter().filter(|r| r.style().is_some()).map(|r| (r.num, r.style())).collect::<Vec<_>>();
        assert_eq!(shape(x), shape(y));
        for f in 0..x.used.0 + 40 {
            let (p, q) = (x.height.size(f), y.height.size(f));
            // Nor do they follow the lines of a result, or of what is sorted.
            if p > 0. && q > 0. && x.fixed_heights.binary_search(&f).is_err() && y.row(f).iter().any(|c| c.kind != Kind::Blank && (b.styles.style(c.style).wrap_text || b.styles.style(c.style).rotation != 0)) {
                continue;
            }
            // Nor the size of what an array has reached.
            if p > 0. && q > p && y.row(f).iter().any(|c| y.arrays.covering(f, c.col as u32).is_some_and(|a| a.is_dynamic())) {
                continue;
            }
            // Rows are never made shorter while the workbook is open.
            assert!((p - q).abs() < 0.1 || p > q && q > 0. && x.fixed_heights.binary_search(&f).is_err(), "{} row {}: {p} {q}", x.name, f + 1);
        }
        assert!(x.previous_heights.iter().map(|p| *p.0).eq(y.previous_heights.iter().map(|p| *p.0)), "{:?} {:?}", x.previous_heights, y.previous_heights);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The same as writing the sheet and reading it again.
    #[test]
    fn as_through_the_file() {
        let mut n = 5u64;
        let mut rnd = move |k: u64| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (n >> 33) % k
        };
        for round in 0..60 {
            let src: String = (0..12).map(|f| format!("{};{};x{f};{}\n", rnd(50), ["", "a", "05/01/2026"][rnd(3) as usize], rnd(9))).collect();
            let open = || {
                let mut l = crate::csv::read(src.clone(), "a".into());
                let mut e = Editor::new(src.clone().into_bytes(), true).unwrap();
                e.to_excel(&mut l).unwrap();
                e.write(&mut l, 0, vec![(12, 0, "=SUMA(A2:A9)+D3".into()), (3, 5, "=FILA(B7)*A4".into())]).unwrap();
                e.width(&mut l, 0, 1, 2, 90.).unwrap();
                (l, e)
            };
            let ((mut a, mut ea), (mut b, mut eb)) = (open(), open());
            for turn in 0..3 {
                // A formula that lost its cell has no value: the long way too.
                let short = ea.only_cells(&a, 0);
                assert!(short || turn > 0 && !a.sheets[0].no_value.is_empty(), "{turn}");
                if !short {
                    break;
                }
                // Once written, it goes the long way.
                eb.dump(&b).unwrap();
                assert!(!eb.only_cells(&b, 0));
                let (axis, at, k) = (if rnd(2) == 0 { Axis2::Rows } else { Axis2::Columns }, rnd(5) as u32, [1, 2, -1, -2][rnd(4) as usize]);
                for (l, e) in [(&mut a, &mut ea), (&mut b, &mut eb)] {
                    match round % 3 {
                        0 => e.insert(l, 0, axis, at, k).unwrap(),
                        1 => e.remove_rows_at(l, 0, vec![at, at + 2, at + 3]).unwrap(),
                        _ => e.insert_rows_at(l, 0, vec![at, at, at + 4]).unwrap(),
                    }
                }
                let show = |l: &Workbook| {
                    let h = &l.sheets[0];
                    let mut s = format!("{:?} {:?}\n", h.used, h.width.list().collect::<Vec<_>>());
                    for f in 0..h.used.0 {
                        for c in 0..h.used.1 {
                            s += &format!("{}|{:?}|{};", l.visible(h, f, c), h.formula(f, c), l.styles.format(h.style(f, c)).code());
                        }
                    }
                    s
                };
                assert_eq!(show(&a), show(&b), "{src}");
            }
            assert_eq!(ea.csv_bytes(&a), eb.csv_bytes(&b));
            // The file is checked against the workbook as it is written.
            ea.bytes(&a).unwrap();
        }
    }
    #[test]
    fn sorted_and_without_repeated_rows() {
        let src = "n;t\n3;c\n1;a\n3;c\n;x\n2;b\n";
        let mut l = crate::csv::read(src.into(), "a".into());
        let mut e = Editor::new(src.into(), true).unwrap();
        e.to_excel(&mut l).unwrap();
        let r = Range { f0: 0, c0: 0, f1: 5, c1: 1 };
        let show = |l: &Workbook| (1..6).map(|f| l.visible(&l.sheets[0], f, 0) + &l.visible(&l.sheets[0], f, 1)).collect::<Vec<_>>().join(" ");
        e.sort_by(&mut l, 0, r, &[(0, true)], true).unwrap();
        assert_eq!(show(&l), "3c 3c 2b 1a x");
        assert_eq!(e.remove_duplicates(&mut l, 0, r, &[0, 1], true), Ok(1));
        assert_eq!((show(&l), l.sheets[0].used), ("3c 2b 1a x ".into(), (5, 2)));
        // Only one column of it.
        e.sort(&mut l, 0, Range { f0: 1, c0: 1, f1: 4, c1: 1 }, 1, false).unwrap();
        assert_eq!(show(&l), "3a 2b 1c x ");
        while e.undo(&mut l, false).is_some() {}
        assert_eq!(e.csv_bytes(&l).unwrap(), src.as_bytes());
        // With formulas, the usual way.
        e.write(&mut l, 0, vec![(6, 0, "=SUMA(A2:A6)".into())]).unwrap();
        e.sort_by(&mut l, 0, r, &[(0, false)], true).unwrap();
        assert_eq!((show(&l), l.visible(&l.sheets[0], 6, 0)), ("1a 2b 3c 3c x".into(), "9".into()));
        e.bytes(&l).unwrap();
    }
}
