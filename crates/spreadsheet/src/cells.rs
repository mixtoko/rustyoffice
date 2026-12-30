//! Operations on pieces of a sheet: insert and remove cells moving the rest, several ranges at
//! once, sizes of rows and columns, and filling by copying.
use ooxml::light_sort::LightSort as _;
use crate::areas::{bounds, inside, intersect};
use crate::carried_rules::{CellRules, Spread};
use crate::edit::{err, Axis2, Clipboard, Content, Editor, MAX_CELLS, R};
use crate::functions;
use crate::outline::{runs_of, Run};
use crate::structure::{dangling, fix, fix_tree, move_range, place, whole_after, Op};
use crate::stylize::Restyle;
use crate::{Formula, Kind, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::tree::Tree;
use std::sync::Arc;

/// Most ranges a selection can have for these operations.
pub const MAX_RANGES: usize = 2_000;
/// Rows that can be given a height one by one.
const MAX_SIZED: u32 = 300_000;

/// Functions whose result depends on where cells are, not only on what they have.
const BY_POSITION: [&str; 8] = ["ROW", "COLUMN", "OFFSET", "INDIRECT", "COUNTBLANK", "CELL(", "ADDRESS", "COUNTIF"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Down,
    Right,
    Up,
    Left,
}
/// Height or width asked for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Size {
    /// In pixels at 96 dpi.
    Pixels(f32),
    /// What the content needs, and it goes on growing with it. Only for rows.
    Optimal,
}

/// Styles of a block of cells, to give them to others.
pub struct Look {
    size: (u32, u32),
    styles: Vec<u16>,
    from: Range,
    rules: CellRules,
}
impl Look {
    /// Of a range or, if it is very large, of its first cell.
    pub fn of(h: &Sheet, r: Range) -> Look {
        let size = ((r.f1 - r.f0 + 1), (r.c1 - r.c0 + 1));
        let r = if size.0 as u64 * size.1 as u64 > 10_000 { Range::single(r.f0, r.c0) } else { r };
        Look { size: (r.f1 - r.f0 + 1, r.c1 - r.c0 + 1), styles: (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| h.style(f, c))).collect(), from: r, rules: CellRules::of(h, r).only_formats() }
    }
}

fn is_row(r: Range) -> bool {
    r.c0 == 0 && r.c1 == MAX_COLS - 1
}
fn is_column(r: Range) -> bool {
    r.f0 == 0 && r.f1 == MAX_ROWS - 1
}
impl Sheet {
    /// Style of a cell that does not exist: that of its row or its column.
    fn base_style(&self, f: u32, c: u32) -> u16 {
        let row = self.rows.binary_search_by_key(&f, |x| x.num).ok().and_then(|k| self.rows[k].style());
        row.or_else(|| self.col_style(c).map(|e| e.2)).unwrap_or(0)
    }
    /// The range without the rows and columns after the last one in use.
    pub fn in_use(&self, r: Range) -> Range {
        Range { f1: r.f1.min(self.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(self.used.1.max(1) - 1).max(r.c0), ..r }
    }
}

/// The formula names a function whose result changes on its own.
fn alive(t: &str) -> bool {
    const ALIVE: [&str; 8] = ["NOW", "TODAY", "RAND", "OFFSET", "INDIRECT", "INFO", "CELL", "SUBTOTAL"];
    if !t.is_ascii() {
        let t = t.to_uppercase();
        return ALIVE.iter().any(|x| t.contains(x));
    }
    let b = t.as_bytes();
    let first = |x: u8| matches!(x.to_ascii_uppercase(), b'N' | b'T' | b'R' | b'O' | b'I' | b'C' | b'S');
    (0..b.len()).any(|i| first(b[i]) && ALIVE.iter().any(|x| b[i..].get(..x.len()).is_some_and(|p| p.eq_ignore_ascii_case(x.as_bytes()))))
}

impl Editor {
    /// Makes room at `r`: its cells and the ones after them go down (`Rows`) or right (`Columns`).
    pub fn insert_cells(&mut self, l: &mut Workbook, i: usize, r: Range, axis: Axis2) -> R<()> {
        self.shift_cells(l, i, r, axis, true)
    }
    /// Removes the cells of `r`: the ones after them come up (`Rows`) or left (`Columns`).
    pub fn remove_cells(&mut self, l: &mut Workbook, i: usize, r: Range, axis: Axis2) -> R<()> {
        self.shift_cells(l, i, r, axis, false)
    }
    fn shift_cells(&mut self, l: &mut Workbook, i: usize, r: Range, axis: Axis2, insert: bool) -> R<()> {
        if !insert || axis != Axis2::Rows {
            return self.shift_only_cells(l, i, r, axis, insert);
        }
        self.with_table_charts(l, i, |s, l| s.shift_only_cells(l, i, r, axis, insert))
    }
    fn shift_only_cells(&mut self, l: &mut Workbook, i: usize, r: Range, axis: Axis2, insert: bool) -> R<()> {
        let rows = axis == Axis2::Rows;
        let (en, end, band, max) = if rows { (r.f0, r.f1, (r.c0, r.c1), MAX_ROWS) } else { (r.c0, r.c1, (r.f0, r.f1), MAX_COLS) };
        let k = end - en + 1;
        if k == max {
            return Err("No cabe en la hoja".into());
        }
        if if rows { is_row(r) } else { is_column(r) } {
            return if rows && !insert { self.remove_rows(l, i, en, k) } else { self.insert(l, i, axis, en, if insert { k as i64 } else { -(k as i64) }) };
        }
        let h = l.sheets[i].clone();
        if h.protected {
            return Err("La hoja está protegida".into());
        }
        let n = if insert { k as i64 } else { -(k as i64) };
        let op = Op::Cells { axis, band, en, n };
        // Everything from there on.
        let zone = if rows { Range { f1: MAX_ROWS - 1, ..r } } else { Range { c1: MAX_COLS - 1, ..r } };
        self.can_shift(&h, zone, r, &op, rows)?;
        let last = h.in_range(zone).filter(|x| x.1.kind != Kind::Blank || x.1.formula).map(|(f, c)| if rows { f } else { c.col as u32 }).max();
        if insert && last.is_some_and(|x| x as u64 + k as u64 >= max as u64) {
            return Err("No cabe en la hoja".into());
        }
        let name = h.name.clone();
        let mut all: Vec<(usize, Vec<Change>)> = vec![];
        let mut here = 0;
        for (j, s) in l.sheets.iter().enumerate() {
            let mut v = vec![];
            for (f, c, _) in &s.formulas {
                let (f, c) = (*f, *c as u32);
                if j == i && zone.contains(f, c) {
                    continue;
                }
                let Some(t) = s.formula(f, c) else { continue };
                let new = fix(&t, j == i, &name, &op);
                let look = new.is_none() && {
                    let u = t.to_uppercase();
                    BY_POSITION.iter().any(|x| u.contains(x))
                };
                if new.is_some() || look {
                    v.push((f, c, Some(Content::rewritten(new.unwrap_or(t))), None));
                }
            }
            if j == i {
                here = all.len();
                all.push((j, v));
            } else if !v.is_empty() {
                all.push((j, v));
            }
        }
        let mut moved: Vec<Change> = vec![];
        // The new cells look like the ones before them.
        if insert && en > 0 {
            for (f, c) in (r.f0..=if rows { r.f1 } else { r.f1.min(h.used.0) }).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).take(MAX_CELLS as usize) {
                let e = if rows { h.style(en - 1, c) } else { h.style(f, en - 1) };
                if e != 0 && !self.is_csv() {
                    moved.push((f, c, Some(Content::empty()), Some(e)));
                }
            }
        }
        for (f, c) in h.in_range(zone) {
            let c = c.col as u32;
            let Some((nf, nc)) = place(&op, f, c) else { continue };
            let mut x = Self::content(l, i, f, c);
            x.formula = x.formula.map(|t| fix(&t, true, &name, &op).unwrap_or(t));
            moved.push((nf, nc, Some(x), Some(h.style(f, c))));
        }
        crate::apart::go_on()?;
        moved.light_sort_by_key(|x| (x.0, x.1));
        let gone: Vec<Change> = h
            .in_range(zone)
            .map(|(f, c)| (f, c.col as u32))
            .filter(|p| moved.binary_search_by_key(p, |x| (x.0, x.1)).is_err())
            .map(|(f, c)| (f, c, Some(Content::empty()), Some(h.base_style(f, c))))
            .collect();
        all[here].1.extend(moved);
        all[here].1.extend(gone);
        drop(h);
        self.moved_cells(l, i, &op, all, r, zone)
    }
    /// Cells that are written because they, or what they name, moved; and what hangs from them.
    pub(crate) fn moved_cells(&mut self, l: &mut Workbook, i: usize, op: &Op, all: Vec<(usize, Vec<Change>)>, focus: Range, touched: Range) -> R<()> {
        let (used, id) = (self.is_used(l, i, op)?, self.version());
        if matches!(op, Op::Cells { .. }) {
            self.not_recording(l)?;
            self.note_moved(i, op);
        }
        self.moving = true;
        // Rejecting changes has its own state to go back to, and says to them what moves.
        let r = if used || l.changes.is_some() && !self.untracked {
            self.whole(l, (i, focus), |s, l| {
                s.track_op(l, i, op)?;
                s.note_move(l, i, op);
                s.change_unrecorded(l, all)?;
                s.carry(l, i, op, touched)
            })
        } else {
            self.change_unrecorded(l, all).map(|photos| {
                self.note_move(l, i, op);
                // A cell can come up twice: its first snapshot wins.
                let mut seen = std::collections::HashSet::with_capacity(photos.len());
                self.record_cells(photos.into_iter().filter(|f| seen.insert(f.pos)).collect(), (i, focus));
            })
        };
        self.moving = false;
        r?;
        // Taller letters may have come to them.
        let rows = touched.f0..touched.f1.saturating_add(1).min(l.sheets[i].used.0).min(touched.f0.saturating_add(5000));
        self.heights_since(l, i, rows, id);
        Ok(())
    }
    /// Whatever would be cut in two is refused with its reason.
    fn can_shift(&mut self, h: &Sheet, zone: Range, r: Range, op: &Op, rows: bool) -> R<()> {
        let another = |what: &str| Err(format!("{what}: esta operación no se puede hacer aquí"));
        // Across the band, all of it moves or none.
        let cut = |x: Range| {
            let across = if rows { x.c0 >= zone.c0 && x.c1 <= zone.c1 } else { x.f0 >= zone.f0 && x.f1 <= zone.f1 };
            intersect(x, zone).is_some() && !across
        };
        if h.merged.iter().any(|m| cut(*m)) {
            return Err("Cortaría celdas combinadas: sepáralas antes o elige todo su ancho".into());
        }
        if h.pivots.iter().any(|x| intersect(*x, zone).is_some()) {
            return another("Movería una tabla dinámica");
        }
        // The dynamic ones take their cells again afterwards.
        if h.arrays.iter().any(|a| !a.is_dynamic() && intersect(a.range, zone).is_some_and(|x| x != a.range || intersect(x, r).is_some_and(|y| matches!(op, Op::Cells { n, .. } if *n < 0) && y != x))) {
            return another("Movería una fórmula matricial");
        }
        for t in &h.tables {
            let x = t.range;
            if intersect(x, zone).is_none() {
                continue;
            }
            // Whole, or by its rows of data.
            let data = Range { f0: x.f0 + t.header as u32, f1: x.f1.saturating_sub(t.totals as u32), ..x };
            let by_data = rows && zone.f0 >= data.f0 && move_range(data, op).is_some() && r.f1 <= data.f1;
            if cut(x) || !(inside(x, zone) && intersect(x, r).is_none_or(|_| matches!(op, Op::Cells { n, .. } if *n > 0)) || by_data) {
                return another("Rompería una tabla");
            }
        }
        if h.filter.as_ref().is_some_and(|g| g.active() && intersect(g.range, zone).is_some()) {
            return Err("Quita antes el filtro: con filas filtradas no se pueden mover celdas".into());
        }
        Ok(())
    }
    /// Notes and objects of the cells that moved.
    pub(crate) fn carry_dangling(&mut self, i: usize, name: &str, op: &Op) -> R<()> {
        let part = self.parts[i].clone();
        let q = &mut self.package;
        for p in dangling(q, &part, "comments").into_iter().chain(dangling(q, &part, "threadedComment")) {
            let mut a = Tree::read(&q.part(&p).map_err(err)?).map_err(err)?;
            fix_tree(&mut a.root, true, name, op)?;
            crate::threads::put(q, &part, &p, &a)?;
        }
        for p in dangling(q, &part, "drawing") {
            let mut a = Tree::read(&q.part(&p).map_err(err)?).map_err(err)?;
            for e in a.root.elems_mut().filter(|e| matches!(e.local(), "twoCellAnchor" | "oneCellAnchor")) {
                let read = |e: &ooxml::tree::Elem, k: &str| {
                    let p = e.child(k)?;
                    let n = |k: &str| p.child(k)?.text().trim().parse::<u32>().ok();
                    Some((n("row")?, n("col")?))
                };
                let Some(a) = read(e, "from") else { continue };
                let b = read(e, "to").unwrap_or(a);
                let a = (a.0.min(MAX_ROWS - 1), a.1.min(MAX_COLS - 1));
                let r = Range { f0: a.0, c0: a.1, f1: b.0.clamp(a.0, MAX_ROWS - 1), c1: b.1.clamp(a.1, MAX_COLS - 1) };
                // One whose cells go away stays where they were.
                let to = match op {
                    Op::Move { de, .. } if !inside(r, *de) => continue,
                    _ => match whole_after(r, op) {
                        Some(x) => x,
                        None => match op {
                            Op::Cells { axis: Axis2::Rows, en, .. } => Range { f0: *en, f1: en + r.f1 - r.f0, ..r },
                            Op::Cells { en, .. } => Range { c0: *en, c1: en + r.c1 - r.c0, ..r },
                            _ => continue,
                        },
                    },
                };
                for (k, f, c) in [("from", to.f0, to.c0), ("to", to.f1, to.c1)] {
                    let Some(p) = e.child_mut(k) else { continue };
                    for (k, v) in [("row", f), ("col", c)] {
                        if let Some(x) = p.child_mut(k) {
                            x.set_text(&v.to_string());
                        }
                    }
                }
            }
            q.set(&p, a.write());
        }
        // Old-style notes repeat their cell in a separate drawing.
        for p in dangling(q, &part, "vmlDrawing") {
            let Ok(mut a) = Tree::read(&ooxml::form_controls::well_formed(q.part(&p).map_err(err)?)) else { return Err("Esta hoja tiene notas que RustyOffice no sabe mover".into()) };
            crate::along::move_boxes(&mut a, &|f, c| place(op, f, c));
            q.set(&p, a.write());
        }
        Ok(())
    }

    /// A range dragged to another place of its sheet, or copied there.
    pub fn drag_cells(&mut self, l: &mut Workbook, i: usize, from: Range, to: Range, copy: bool) -> R<Range> {
        let what = Self::copy(l, i, from, String::new(), !copy);
        self.paste(l, i, to, &what, false)?;
        Ok(to)
    }
    /// Computes again what changes by itself (the time, random numbers), what has no result yet,
    /// and whatever uses it. It is not an edit: there is nothing to undo. But if what was waiting, or
    /// everything, has another result now, the workbook can be saved with it.
    pub fn recalculate(&mut self, l: &mut Workbook) -> R<()> {
        self.wait_graph(l);
        if l.calculation.manual && !std::mem::replace(&mut self.computed, true) {
            self.late.everything();
        }
        let (mut start, all) = self.take_late();
        start.retain(|p| l.sheets.get(p.0).is_some_and(|h| h.formula_at(p.1, p.2).is_some()));
        let owed = all || !start.is_empty();
        for (i, h) in l.sheets.iter().enumerate() {
            // Those that share one have the same functions.
            let mut shared = std::collections::HashMap::new();
            for (f, c, x) in &h.formulas {
                let (f, c) = (*f, *c as u32);
                let mut moves = || match x {
                    Formula::Own(t) => alive(t),
                    Formula::Shared(on) => *shared.entry(on).or_insert_with(|| h.bases.get(on).is_some_and(|b| b.2.len() <= 4 * 8192 && alive(&b.2))),
                };
                if all || h.no_value.contains(&(f, c)) || moves() {
                    start.push((i, f, c));
                }
            }
        }
        if start.is_empty() {
            return Ok(());
        }
        let mut what = start;
        // With all of them there is nobody else to look for.
        if !all {
            let g = self.graph.take().unwrap_or_else(|| crate::recalc::Graph::new(l));
            what.extend(g.affected(l, &what));
            self.graph = Some(g);
            what.light_sort();
            what.dedup();
        }
        let asked = std::mem::replace(&mut self.computing, true);
        let changed = self.recompute_all(l, &what);
        self.computing = asked;
        if owed && changed {
            self.unsaved();
        }
        Ok(())
    }

    // ---------- Several ranges ----------

    /// Changes the format of several ranges in one step. `what` also gets the number of the range.
    pub fn style_many(&mut self, l: &mut Workbook, i: usize, v: &[Range], what: &dyn Fn(usize, u32, u32) -> Vec<Restyle>) -> R<()> {
        match v {
            [] => Ok(()),
            [r] => self.style(l, i, *r, &|f, c| what(0, f, c)),
            _ if v.iter().any(|r| is_row(*r) || is_column(*r) || self.in_bulk(l, i, *r, false)) => self.many(l, i, v, |s, l, k| s.style(l, i, v[k], &|f, c| what(k, f, c))),
            _ => {
                self.table_styles()?;
                let h = l.sheets[i].clone();
                crate::protection::allowed(&h, crate::protection::Permission::FormatCells)?;
                let cells = |r: &Range| (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64;
                if v.iter().map(cells).sum::<u64>() > MAX_CELLS {
                    return Err("Son demasiadas celdas de una vez".into());
                }
                let mut memo = Default::default();
                // A cell in two ranges gets both changes, one after the other.
                let mut o: std::collections::BTreeMap<(u32, u32), u16> = Default::default();
                for (k, r) in v.iter().enumerate() {
                    for f in (r.f0..=r.f1).filter(|f| !h.filtered(*f)) {
                        for c in r.c0..=r.c1 {
                            let base = o.get(&(f, c)).copied().unwrap_or_else(|| h.style(f, c));
                            o.insert((f, c), self.restyled(l, &mut memo, base, what(k, f, c))?);
                        }
                    }
                }
                drop(h);
                let Some(focus) = bounds(v) else { return Ok(()) };
                let rows = o.keys().map(|p| p.0).collect::<std::collections::BTreeSet<u32>>().into_iter().take(5000).collect::<Vec<_>>();
                self.restyle_runs(l, i, v, what);
                let id = self.version();
                let done = self.change(l, i, o.into_iter().map(|(p, e)| (p.0, p.1, None, Some(e))).collect(), focus);
                self.restyled.clear();
                done?;
                self.heights_since(l, i, rows.into_iter(), id);
                Ok(())
            }
        }
    }
    /// Gives the cells of `r` the styles of a block, repeated if it is larger. With a single
    /// cell, the whole block goes from there. Returns the cells changed.
    pub fn paint_format(&mut self, l: &mut Workbook, i: usize, r: Range, block: &Look) -> R<Range> {
        if self.is_csv() {
            return Err("Un CSV no guarda formatos: guárdalo como Excel".into());
        }
        let (al, an) = block.size;
        let r = if (r.f0, r.c0) == (r.f1, r.c1) { Range { f1: (r.f0 + al - 1).min(MAX_ROWS - 1), c1: (r.c0 + an - 1).min(MAX_COLS - 1), ..r } } else { r };
        self.restyle_runs(l, i, &[r], &|_, _, _| vec![Restyle::Clear]);
        let rules = self.spread(l, i, &[Spread { from: block.from, to: r, transpose: false }], &block.rules).only_formats();
        let paint = |s: &mut Editor, l: &mut Workbook| s.style_with(l, i, r, &mut |_, _, _, f, c| Ok(block.styles[(((f - r.f0) % al) * an + (c - r.c0) % an) as usize]));
        let done = if rules.is_empty() {
            paint(self, l)
        } else {
            self.whole(l, (i, r), |s, l| {
                s.unrecorded(|s| paint(s, l))?;
                s.put_rules(l, i, rules)
            })
        };
        self.restyled.clear();
        done.map(|_| r)
    }
    pub fn paint_formats(&mut self, l: &mut Workbook, i: usize, v: &[Range], block: &Look) -> R<()> {
        self.many(l, i, v, |s, l, k| s.paint_format(l, i, v[k], block).map(drop))
    }
    /// One operation per range, all undone together.
    fn many(&mut self, l: &mut Workbook, i: usize, v: &[Range], mut f: impl FnMut(&mut Editor, &mut Workbook, usize) -> R<()>) -> R<()> {
        if v.len() > MAX_RANGES {
            return Err("Son demasiados rangos sueltos de una vez".into());
        }
        let Some(focus) = bounds(v) else { return Ok(()) };
        self.whole(l, (i, focus), |s, l| s.unrecorded(|s| (0..v.len()).try_for_each(|k| f(s, l, k))))
    }
    /// Empties several ranges in one step.
    pub fn delete_many(&mut self, l: &mut Workbook, i: usize, v: &[Range]) -> R<()> {
        let v = crate::areas::disjoint(v);
        let Some(focus) = bounds(&v) else { return Ok(()) };
        if let [r] = v[..] {
            return self.delete(l, i, r);
        }
        let h = &l.sheets[i];
        let x = v.iter().flat_map(|r| h.in_range(*r)).filter(|(f, c)| (c.kind != Kind::Blank || c.formula) && !h.filtered(*f)).map(|(f, c)| (f, c.col as u32, Some(Content::empty()), None)).collect();
        self.empty(l, i, x, focus, &v)
    }
    /// Copies several ranges that share their columns, or their rows, as a single block.
    pub fn copy_many(l: &Workbook, i: usize, v: &[Range], text: String) -> R<Clipboard> {
        let Some((down, v)) = crate::areas::stacking(v) else { return Err("No se pueden copiar a la vez rangos que no comparten filas ni columnas".into()) };
        let h = &l.sheets[i];
        let (Some(first), Some(mark)) = (v.first().copied(), bounds(&v)) else { return Err("No hay nada que copiar".into()) };
        let mut cells = vec![];
        let mut merged = vec![];
        let mut links = vec![];
        let mut pieces = vec![];
        let mut apart: Option<(Vec<u32>, Vec<u32>)> = None;
        // Rows or columns already put.
        let mut at = 0;
        let last = v.len() - 1;
        for (k, r) in v.iter().enumerate() {
            // Only the last one may go to the end of the sheet.
            let r = if k < last || v.len() > 1 { h.in_use(*r) } else { *r };
            let c = Self::copy(l, i, r, String::new(), false);
            let (df, dc) = if down { (at, 0) } else { (0, at) };
            let (rows, cols) = (c.range.f1 - c.range.f0 + 1, c.range.c1 - c.range.c0 + 1);
            // A single one may be of whole columns or rows.
            if v.len() == 1 {
                apart = c.apart.clone();
            } else {
                let (from_rows, from_cols) = apart.get_or_insert_default();
                if down || k == 0 {
                    from_rows.extend((0..rows).map(|f| c.source((f, 0)).0));
                }
                if !down || k == 0 {
                    from_cols.extend((0..cols).map(|q| c.source((0, q)).1));
                }
            }
            pieces.push(Spread { from: c.range, to: Range { f0: first.f0 + df, c0: first.c0 + dc, f1: first.f0 + df + c.range.f1 - c.range.f0, c1: first.c0 + dc + c.range.c1 - c.range.c0 }, transpose: false });
            cells.extend(c.cells.into_iter().map(|(f, q, e, x, value)| (f + df, q + dc, e, x, value)));
            links.extend(c.links.into_iter().map(|x| crate::Link { range: Range { f0: x.range.f0 + df, f1: x.range.f1 + df, c0: x.range.c0 + dc, c1: x.range.c1 + dc }, ..x }));
            merged.extend(c.merged.into_iter().map(|m| Range { f0: m.f0 + df, f1: m.f1 + df, c0: m.c0 + dc, c1: m.c1 + dc }));
            at += if down { rows } else { cols };
        }
        if cells.len() as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let carries = if h.has_filtered(mark.f0, mark.f1) { Default::default() } else { CellRules::gathered(h, &pieces) };
        let one = h.in_use(first);
        let range = if down { Range { f0: first.f0, f1: first.f0 + at - 1, ..one } } else { Range { c0: first.c0, c1: first.c0 + at - 1, ..one } };
        Ok(Clipboard { text, cut: false, sheet: i, range, mark, cells, later: None, merged, links, notes: vec![], rules: vec![], carries, apart, under: crate::edit::Under::of(h, mark.f0, mark.f1) })
    }
    /// Removes several spans of rows or columns in one step.
    pub fn remove_spans(&mut self, l: &mut Workbook, i: usize, axis: Axis2, v: &[(u32, u32)]) -> R<()> {
        if let [(a, b)] = v {
            return if axis == Axis2::Rows { self.remove_rows(l, i, *a, b - a + 1) } else { self.insert(l, i, axis, *a, -((b - a + 1) as i64)) };
        }
        if v.len() > 50 {
            return Err("Son demasiados grupos de filas o columnas sueltas de una vez".into());
        }
        let Some((a, b)) = v.first().zip(v.last()).map(|(a, b)| (a.0, b.1)) else { return Ok(()) };
        let focus = if axis == Axis2::Rows { Range { f0: a, f1: b, c0: 0, c1: MAX_COLS - 1 } } else { Range { f0: 0, f1: MAX_ROWS - 1, c0: a, c1: b } };
        self.whole(l, (i, focus), |s, l| s.unrecorded(|s| v.iter().rev().try_for_each(|x| s.remove_spans(l, i, axis, &[*x]))))
    }

    // ---------- Sizes ----------

    /// Height of the rows of several spans.
    pub fn heights_of(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32)], size: Size) -> R<()> {
        let (Some(first), Some(end)) = (v.first(), v.last()) else { return Ok(()) };
        let h = l.sheets[i].clone();
        crate::protection::allowed(&h, crate::protection::Permission::FormatRows)?;
        let whole = v.iter().any(|x| *x == (0, MAX_ROWS - 1));
        // Rows with something of their own: the rest look like the default. One of them may be the last
        // of the sheet, with a million before that have nothing.
        let known = || {
            let mut v: Vec<u32> = h.rows.iter().map(|r| r.num).chain(h.height.list().flat_map(|x| x.0..x.1.min(MAX_ROWS))).chain(h.fixed_heights.iter().copied()).chain(self.k.get(i).into_iter().flat_map(|k| k.rows.keys().copied())).collect();
            v.light_sort();
            v.dedup();
            v
        };
        let focus = Range { f0: first.0, c0: 0, f1: end.1, c1: MAX_COLS - 1 };
        let csv = self.is_csv();
        let (heights, default): (Vec<(u32, f32)>, Option<f32>) = match size {
            Size::Pixels(t) => {
                let t = t.clamp(0., 546.);
                if t == 0. {
                    return self.show_rows(l, i, true, v, false);
                }
                if !whole && v.iter().map(|x| x.1 - x.0 + 1).sum::<u32>() > MAX_SIZED {
                    return Err("Son demasiadas filas de una vez".into());
                }
                let all = if whole { known() } else { v.iter().flat_map(|x| x.0..=x.1.min(MAX_ROWS - 1)).collect() };
                (all.into_iter().filter(|f| !h.filtered(*f)).map(|f| (f, t)).collect(), whole.then_some(t))
            }
            Size::Optimal => {
                let default = h.usual_height();
                let all = known().into_iter().filter(|f| v.iter().any(|x| (x.0..=x.1).contains(f)));
                (all.filter(|f| h.height.size(*f) > 0.).map(|f| (f, Self::needed_height(l, &h, f).max(default))).filter(|(f, t)| h.height.size(*f) as f32 != *t || h.fixed_heights.binary_search(f).is_ok()).collect(), None)
            }
        };
        let own = matches!(size, Size::Pixels(_));
        let apply = |s: &mut Editor, l: &mut Workbook| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            if let Some(t) = default {
                h.height = crate::Axis::new(t as f64, h.height.list().filter(|x| x.2 == 0.).collect());
                // Also those that were hidden all at once.
                h.listed_height = None;
                (s.k[i].default_height, s.k[i].rest) = (true, true);
            }
            for x in runs_of(heights.iter().copied()) {
                h.height.set(x.0, x.1, x.2);
            }
            let touched: std::collections::BTreeSet<u32> = heights.iter().map(|x| x.0).collect();
            h.fixed_heights.retain(|f| !touched.contains(f));
            if own {
                h.fixed_heights.extend(&touched);
                h.fixed_heights.light_sort();
            }
            for (f, t) in &heights {
                h.previous_heights.remove(f);
                if !csv {
                    s.k[i].rows.entry(*f).or_default().0 = Some((*t, own));
                }
            }
        };
        let shown = heights.iter().any(|x| h.height.size(x.0) == 0.);
        drop(h);
        if csv {
            apply(self, l);
            return Ok(());
        }
        self.whole(l, (i, focus), |s, l| {
            apply(s, l);
            if shown {
                s.count_shown(l);
            }
            Ok(())
        })
    }
    /// Height the content of a row needs, without the merged cells of several rows.
    fn needed_height(l: &Workbook, h: &Sheet, f: u32) -> f32 {
        let mut t = 0f32;
        for c in h.row(f).iter().filter(|c| c.kind != Kind::Blank) {
            let col = c.col as u32;
            let width = match h.merged_at(f, col) {
                Some(r) if r.f1 > r.f0 => continue,
                Some(r) => h.width.pos(r.c1 + 1) - h.width.pos(r.c0),
                None => h.width.size(col),
            };
            t = t.max(crate::reader::auto_height(&l.styles, &l.texts, h, c, width));
        }
        t
    }
    /// Width by hand, in pixels, of several columns: first, last and width of each span.
    pub fn widths_of(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, f32)]) -> R<()> {
        self.widths_held(l, i, v, true)
    }
    /// The width that what is in the columns needs: they go on growing with it.
    pub fn fitted_widths(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, f32)]) -> R<()> {
        self.widths_held(l, i, v, false)
    }
    fn widths_held(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, f32)], held: bool) -> R<()> {
        let (Some(first), Some(end)) = (v.first(), v.last()) else { return Ok(()) };
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::FormatColumns)?;
        let widest = l.styles.widest();
        if self.is_csv() {
            let h = Arc::make_mut(&mut l.sheets[i]);
            for x in v {
                h.width.set(x.0, x.1, x.2.clamp(0., widest));
                h.hold_widths(x.0, x.1, held);
            }
            return Ok(());
        }
        self.whole(l, (i, Range { f0: 0, c0: first.0, f1: MAX_ROWS - 1, c1: end.1 }), |s, l| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            for (a, b, w) in v {
                let w = w.clamp(0., widest);
                h.width.set(*a, *b, w);
                h.hold_widths(*a, *b, held);
                s.k[i].column((*a, *b, Some(w), None));
            }
            Ok(())
        })
    }
    /// The width, in pixels, of the columns of a sheet that have none of their own.
    pub fn usual_width(&mut self, l: &mut Workbook, i: usize, px: f32) -> R<()> {
        let h = l.sheets.get(i).ok_or("No existe esa hoja")?;
        crate::protection::allowed(h, crate::protection::Permission::FormatColumns)?;
        if !(1. ..=1790.).contains(&px) {
            return Err("El ancho tiene que estar entre 1 y 1790 píxeles".into());
        }
        let px = px.min(l.styles.widest());
        let csv = self.is_csv();
        let apply = |s: &mut Editor, l: &mut Workbook| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            let was = h.width.default as f32;
            // Those that say the usual one, as LibreOffice does in all of them, or only have a style, change too.
            let own = h.width.list().filter(|x| (x.2 - was).abs() >= 1. || h.holds_width(x.0)).collect();
            h.width = crate::Axis::new(px as f64, own);
            if !csv {
                s.k[i].default_width = true;
            }
        };
        if csv {
            apply(self, l);
            return Ok(());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            apply(s, l);
            Ok(())
        })
    }
    /// Widths that follow from the last change: undone with it, without a step of their own.
    pub fn grow_widths(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, f32)]) -> R<()> {
        let widest = l.styles.widest();
        let v: Vec<(u32, u32, f32)> = v.iter().map(|(a, b, w)| (*a, *b, w.clamp(0., widest))).collect();
        self.widths_after(l, i, &v);
        Ok(())
    }
    /// Hides several spans of rows or columns, or brings back the hidden ones with their size.
    pub fn show_rows(&mut self, l: &mut Workbook, i: usize, rows: bool, v: &[(u32, u32)], show: bool) -> R<()> {
        let (Some(first), Some(end)) = (v.first(), v.last()) else { return Ok(()) };
        use crate::protection::Permission::*;
        let h = l.sheets[i].clone();
        crate::protection::allowed(&h, if rows { FormatRows } else { FormatColumns })?;
        let max = if rows { MAX_ROWS } else { MAX_COLS };
        let axis = if rows { &h.height } else { &h.width };
        // To the end of the sheet, the rows go all at once; not from so far that those before would be too many to say.
        let near = |a: u32| rows && !self.is_csv() && a <= h.used.0.saturating_add(100_000);
        let rest = v.iter().find(|(a, b)| *b == MAX_ROWS - 1 && near(*a) && (!show || h.rest_is_hidden())).map(|x| x.0);
        let zeros: Vec<(u32, u32)> = if rows { h.hidden_rows() } else { axis.list().filter(|t| t.2 == 0.).map(|t| (t.0, t.1 - 1)).collect() };
        let mut spans: Vec<Run> = vec![];
        for (a, b) in v {
            if rest == Some(*a) && *b == MAX_ROWS - 1 {
                continue;
            }
            if show {
                for (x, y) in &zeros {
                    let (x, y) = ((*x).max(*a), (y + 1).min(b.saturating_add(1)));
                    if x < y {
                        // What a filter hides is not brought back here.
                        if rows && h.filter.is_some() {
                            spans.extend(runs_of((x..y).filter(|f| !h.filtered(*f)).map(|f| (f, 0.))));
                        } else {
                            spans.push((x, y - 1, 0.));
                        }
                    }
                }
            } else {
                // To the end of the sheet, only what is in use and some more.
                let b = if rows && *b == MAX_ROWS - 1 { h.used.0.max(a + 1000).min(max - 1) } else { *b };
                spans.push((*a, b, 0.));
            }
        }
        if spans.iter().map(|x| (x.1 - x.0 + 1) as u64).sum::<u64>() > MAX_CELLS {
            return Err("Son demasiadas filas de una vez".into());
        }
        if spans.is_empty() && rest.is_none() {
            return Ok(());
        }
        let focus = if rows { Range { f0: first.0, c0: 0, f1: end.1, c1: MAX_COLS - 1 } } else { Range { f0: 0, c0: first.0, f1: MAX_ROWS - 1, c1: end.1 } };
        drop(h);
        self.whole(l, (i, focus), |s, l| {
            spans.iter().for_each(|x| s.show(l, i, rows, x.0, x.1, show));
            if let Some(from) = rest {
                s.rest(l, i, from, show);
            }
            if rows {
                s.count_shown(l);
            }
            Ok(())
        })
    }
    /// Shows the formulas of a sheet instead of their results.
    pub fn show_formulas(&mut self, l: &mut Workbook, i: usize, on: bool) -> R<()> {
        if self.is_csv() {
            Arc::make_mut(&mut l.sheets[i]).show_formulas = on;
            return Ok(());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            Arc::make_mut(&mut l.sheets[i]).show_formulas = on;
            s.k[i].show_formulas = true;
            Ok(())
        })
    }

    /// Column A on the right, and the sheet read from right to left.
    pub fn right_to_left(&mut self, l: &mut Workbook, i: usize, on: bool) -> R<()> {
        if self.is_csv() {
            Arc::make_mut(&mut l.sheets[i]).rtl = on;
            return Ok(());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            Arc::make_mut(&mut l.sheets[i]).rtl = on;
            s.k[i].rtl = true;
            Ok(())
        })
    }

    // ---------- Fill ----------

    /// Copies the first row (or the last, or the first or last column) over the rest of the range.
    pub fn fill_side(&mut self, l: &mut Workbook, i: usize, r: Range, side: Side) -> R<()> {
        self.fill_sides(l, i, &[r], side)
    }
    pub fn fill_sides(&mut self, l: &mut Workbook, i: usize, v: &[Range], side: Side) -> R<()> {
        let h = l.sheets[i].clone();
        let vertical = matches!(side, Side::Down | Side::Up);
        let mut o = vec![];
        let mut spread = vec![];
        if let ([r], true) = (v, vertical) {
            let r = Range { f1: if is_column(*r) { h.in_use(*r).f1 } else { r.f1 }, ..*r };
            if self.in_bulk(l, i, r, true) {
                let from = if side == Side::Down { r.f0 } else { r.f1 };
                return self.fill_repeating(l, i, Range { f0: from, f1: from, ..r }, r);
            }
        }
        for r in v {
            // A whole column (or row) is filled as far as the data goes.
            let r = Range { f1: if is_column(*r) { h.in_use(*r).f1 } else { r.f1 }, c1: if is_row(*r) { h.in_use(*r).c1 } else { r.c1 }, ..*r };
            if o.len() as u64 + (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 > MAX_CELLS {
                return Err("Son demasiadas celdas de una vez".into());
            }
            let from = match side {
                Side::Down => Range { f1: r.f0, ..r },
                Side::Up => Range { f0: r.f1, ..r },
                Side::Right => Range { c1: r.c0, ..r },
                Side::Left => Range { c0: r.c1, ..r },
            };
            spread.push(Spread { from, to: r, transpose: false });
            for x in if vertical { r.c0..=r.c1 } else { r.f0..=r.f1 } {
                let from = match side {
                    Side::Down => (r.f0, x),
                    Side::Up => (r.f1, x),
                    Side::Right => (x, r.c0),
                    Side::Left => (x, r.c1),
                };
                let c = Self::content(l, i, from.0, from.1);
                let e = h.style(from.0, from.1);
                for k in if vertical { r.f0..=r.f1 } else { r.c0..=r.c1 } {
                    let p = if vertical { (k, x) } else { (x, k) };
                    if p == from || h.filtered(p.0) {
                        continue;
                    }
                    let mut c = c.clone();
                    c.formula = c.formula.map(|t| functions::shift(&t, p.0 as i64 - from.0 as i64, p.1 as i64 - from.1 as i64));
                    o.push((p.0, p.1, Some(c), Some(e)));
                }
            }
        }
        let Some(focus) = bounds(v) else { return Ok(()) };
        // What the filter hides is not touched.
        let rules = if v.iter().any(|r| h.has_filtered(r.f0, r.f1)) { Default::default() } else { self.filled_rules(l, i, &spread) };
        self.change_with_rules(l, i, o, focus, rules)
    }
    /// Continues what the first cells of the range start, as the fill handle does, towards that side.
    /// `keep`: only up to the next cell with something; else, it is written over.
    pub fn auto_fill(&mut self, l: &mut Workbook, i: usize, r: Range, side: Side, keep: bool) -> R<Range> {
        let r = if is_column(r) || is_row(r) { l.sheets[i].in_use(r) } else { r };
        let h = &l.sheets[i];
        let vertical = matches!(side, Side::Down | Side::Up);
        let len = if vertical { r.f1 - r.f0 + 1 } else { r.c1 - r.c0 + 1 };
        let full = |(f, c): (u32, u32)| h.cell(f, c).is_some_and(crate::Cell::is_written);
        // The first cells of each column, or row, with something in all of them: each goes on with its own.
        let begun = |x: u32| {
            let written = |k: &u32| match side {
                Side::Down => full((r.f0 + k, x)),
                Side::Up => full((r.f1 - k, x)),
                Side::Right => full((x, r.c0 + k)),
                Side::Left => full((x, r.c1 - k)),
            };
            (0..len.min(1000)).take_while(written).count() as u32
        };
        let lines = if vertical { (r.c0, r.c1) } else { (r.f0, r.f1) };
        let mut v: Vec<(u32, u32, u32)> = vec![];
        for x in lines.0..=lines.1 {
            match (begun(x), v.last_mut()) {
                (n, Some(u)) if u.2 == n => u.1 = x,
                (n, _) => v.push((x, x, n)),
            }
        }
        if v.iter().all(|x| x.2 == 0) {
            return Err("La primera celda está vacía: no hay nada que continuar".into());
        }
        if !keep && v.iter().all(|x| x.2 == 0 || x.2 == len) {
            // All full: only the first line starts it.
            v.iter_mut().for_each(|x| x.2 = x.2.min(1));
        }
        // Those with nothing go with the ones before, for their looks; one that begins with a gap stays as it is.
        let most = v.iter().map(|x| x.2).filter(|n| (1..len).contains(n)).max().unwrap_or(1);
        let mut used: Vec<u32> = vec![];
        if v.iter().any(|x| x.2 == 0) {
            used = h.in_range(r).filter(|x| x.1.is_written()).map(|(f, x)| if vertical { x.col as u32 } else { f }).collect::<std::collections::HashSet<_>>().into_iter().collect();
            used.light_sort();
        }
        // How far each gets: to the next cell with something, if it is to stay.
        let mut ends: std::collections::HashMap<u32, u32> = Default::default();
        if keep {
            for (f, x) in h.in_range(r).filter(|x| x.1.is_written()) {
                let c = x.col as u32;
                let (k, n) = match side {
                    Side::Down => (c, f - r.f0),
                    Side::Up => (c, r.f1 - f),
                    Side::Right => (f, c - r.c0),
                    Side::Left => (f, r.c1 - c),
                };
                if v.get(v.partition_point(|x| x.1 < k)).is_some_and(|x| n >= x.2) {
                    ends.entry(k).and_modify(|e| *e = n.min(*e)).or_insert(n);
                }
            }
        }
        let mut parts: Vec<(u32, u32, u32, u32)> = vec![];
        for x in v.into_iter().flat_map(|x| if x.2 == 0 { (x.0..=x.1).filter(|k| used.binary_search(k).is_err()).map(|k| (k, k, most)).collect() } else { vec![x] }).filter(|x| x.2 < len) {
            for k in x.0..=x.1 {
                let end = ends.get(&k).copied().unwrap_or(len);
                if end <= x.2 {
                    continue;
                }
                match parts.last_mut() {
                    Some(u) if (u.2, u.3) == (x.2, end) && u.1 + 1 == k => u.1 = k,
                    _ => parts.push((k, k, x.2, end)),
                }
            }
        }
        let before = self.version();
        self.joined(l, |s, l| {
            for (a, b, n, end) in parts {
                let to = match side {
                    Side::Down => Range { c0: a, c1: b, f1: r.f0 + end - 1, ..r },
                    Side::Up => Range { c0: a, c1: b, f0: r.f1 + 1 - end, ..r },
                    Side::Right => Range { f0: a, f1: b, c1: r.c0 + end - 1, ..r },
                    Side::Left => Range { f0: a, f1: b, c0: r.c1 + 1 - end, ..r },
                };
                let from = match side {
                    Side::Down => Range { f1: r.f0 + n - 1, ..to },
                    Side::Up => Range { f0: r.f1 - (n - 1), ..to },
                    Side::Right => Range { c1: r.c0 + n - 1, ..to },
                    Side::Left => Range { c0: r.c1 - (n - 1), ..to },
                };
                s.fill_in(l, i, from, to)?;
            }
            Ok(())
        })?;
        // Undone, all of it is chosen.
        let changed = before != self.version();
        if let Some(p) = self.done.last_mut().filter(|_| changed) {
            p.focus = (i, r);
        }
        Ok(r)
    }
}
pub(crate) type Change = (u32, u32, Option<Content>, Option<u16>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Series, Start};
    use crate::eval::{cell_value, Value};
    use crate::fill::{begun, Begun};
    use crate::validation::{Class, Validation};
    use ooxml::Package;

    fn r(s: &str) -> Range {
        Range::read(s).unwrap()
    }
    fn workbook(cells: &[(&str, &str)], extra: &str) -> (Workbook, Editor) {
        let mut q = crate::blank::template("Hoja1");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData/>{extra}")).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, cells.iter().map(|(c, t)| (r(c).f0, r(c).c0, t.to_string())).collect()).unwrap();
        (l, e)
    }
    fn show(l: &Workbook, a: &str) -> String {
        l.visible(&l.sheets[0], r(a).f0, r(a).c0)
    }
    /// Several ranges filled at once, with cells in common, out of order or the same one twice.
    #[test]
    fn filled_ranges_that_share_cells() {
        for v in [&["B1:B4", "A5:A6"][..], &["A5:A6", "A5:A6"], &["A5:A6", "A6:A8"], &["A6:A8", "A5:A6", "B1:B6"], &["A2:B3", "A1:B4"]] {
            for side in [Side::Down, Side::Up, Side::Left, Side::Right] {
                let cells = [("A1", "Zona"), ("B1", "Fruta"), ("A2", "Norte"), ("B2", "Uva"), ("A3", "Sur"), ("B3", "=1+1"), ("A4", "4"), ("B4", "Pera"), ("A5", "Este"), ("B5", "Uva")];
                let (mut l, mut e) = workbook(&cells, "");
                let all = |l: &Workbook| (0..9).flat_map(|f| (0..3).map(move |c| (f, c))).map(|(f, c)| l.visible(&l.sheets[0], f, c)).collect::<Vec<_>>();
                let was = all(&l);
                e.fill_sides(&mut l, 0, &v.iter().map(|x| r(x)).collect::<Vec<_>>(), side).unwrap();
                let now = all(&l);
                let b = e.bytes(&l).unwrap_or_else(|x| panic!("{v:?} {side:?}: {x}"));
                assert_eq!(all(&Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()), now);
                if now == was {
                    continue;
                }
                e.undo(&mut l, false);
                assert_eq!(all(&l), was, "{v:?} {side:?}");
                e.undo(&mut l, true);
                assert_eq!(all(&l), now, "{v:?} {side:?}");
            }
        }
    }
    /// Also in a sheet that has columns with a style and no width of their own.
    #[test]
    fn the_width_of_the_columns_that_say_nothing() {
        let cols = "<cols><col min=\"2\" max=\"3\" width=\"20\" customWidth=\"1\"/><col min=\"5\" max=\"5\" width=\"9.140625\" style=\"0\"/></cols>";
        for before in ["", cols] {
            let (mut l, mut e) = workbook(&[("A1", "x")], "");
            if !before.is_empty() {
                let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
                let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
                q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData>", &format!("{before}<sheetData>")).into_bytes());
                l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
                e = Editor::from_package(q).unwrap();
            }
            let widths = |l: &Workbook| [0, 1, 4, 9].map(|c| l.sheets[0].width.size(c).round());
            let was = widths(&l);
            assert!(e.usual_width(&mut l, 0, 0.).is_err());
            e.usual_width(&mut l, 0, 100.).unwrap();
            let own = if before.is_empty() { 100. } else { was[1] };
            assert_eq!(widths(&l), [100., own, 100., 100.]);
            let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            assert_eq!(widths(&Workbook::from_package(&mut q, &mut |_| {}).unwrap()), [100., own, 100., 100.], "{before}");
            e.undo(&mut l, false).unwrap();
            assert_eq!(widths(&l), was);
            let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            assert_eq!(widths(&Workbook::from_package(&mut q, &mut |_| {}).unwrap()), was);
        }
    }
    /// The widths are said in digits of the letter of Normal, which in Times New Roman 12 take 8 pixels.
    #[test]
    fn the_widths_go_by_the_letter_of_normal() {
        let (l, mut e) = workbook(&[("A1", "x")], "");
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let cols = "<cols><col min=\"2\" max=\"2\" width=\"20\" customWidth=\"1\"/><col min=\"3\" max=\"3\" width=\"255\" customWidth=\"1\"/></cols>";
        let bare = &s[s.find("<sheetFormatPr").unwrap()..s.find("<sheetData").unwrap()];
        q.set("xl/worksheets/sheet1.xml", s.replace(bare, &format!("<sheetFormatPr defaultRowHeight=\"15\"/>{cols}")).into_bytes());
        let s = String::from_utf8(q.part("xl/styles.xml").unwrap().to_vec()).unwrap();
        let (i, j) = (s.find("<fonts").unwrap(), s.find("</fonts>").unwrap());
        q.set("xl/styles.xml", format!("{}<fonts count=\"1\"><font><sz val=\"12\"/><name val=\"Times New Roman\"/></font>{}", &s[..i], &s[j..]).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let widths = |l: &Workbook| [0, 1, 2, 3].map(|c| l.sheets[0].width.size(c));
        assert_eq!(widths(&l), [72., 160., 2040., 72.]);
        e.widths_of(&mut l, 0, &[(3, 3, 100.), (4, 4, 9999.)]).unwrap();
        assert_eq!((l.sheets[0].width.size(3), l.sheets[0].width.size(4)), (100., 2045.));
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(s.contains(" width=\"12.5\"") && s.contains(" width=\"20\""), "{s}");
        assert_eq!(widths(&Workbook::from_package(&mut q, &mut |_| {}).unwrap()), [72., 160., 2040., 100.]);
        // Another letter in Normal: as many digits as there were.
        e.style(&mut l, 0, r("A1"), &|_, _| vec![crate::stylize::Restyle::Font("Verdana".into())]).unwrap();
        e.update_cell_style(&mut l, 0, r("A1")).unwrap();
        e.widths_of(&mut l, 0, &[(5, 5, 80.)]).unwrap();
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        assert!(s.contains(" width=\"12.5\"") && s.contains(" width=\"10\""), "{s}");
        assert_eq!(widths(&Workbook::from_package(&mut q, &mut |_| {}).unwrap()), [88., 200., 2550., 125.]);
    }
    fn formula(l: &Workbook, a: &str) -> String {
        l.sheets[0].formula(r(a).f0, r(a).c0).unwrap_or_default()
    }
    fn reread(e: &mut Editor, l: &Workbook) -> Workbook {
        let b = e.bytes(l).unwrap();
        Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap()
    }
    fn num(l: &Workbook, a: &str) -> f64 {
        match cell_value(l, &l.sheets[0], r(a).f0, r(a).c0) {
            Value::Num(x) => x,
            x => panic!("{a}: {x:?}"),
        }
    }
    /// Going on with some hours or decimals gives those that would be typed, as the handle does.
    #[test]
    fn what_begins_a_series_stays_and_goes_on_exact() {
        for (a, b, format, typed) in [
            ("8:00", "8:10", true, vec![(2, "8:20"), (12, "10:00"), (90, "23:00")]),
            ("0:20", "0:40", true, vec![(2, "1:00"), (50, "17:00")]),
            ("8:00:01", "8:00:02", true, vec![(59, "8:01:00")]),
            ("8,1", "8,4", false, vec![(4, "9,3"), (40, "20,1")]),
            ("9,1", "9,2", false, vec![(2, "9,3"), (59, "15"), (90, "18,1")]),
            ("0,1", "0,2", false, vec![(2, "0,3"), (69, "7")]),
            ("1000000,01", "1000000,02", false, vec![(50, "1000000,51")]),
        ] {
            let (mut l, mut e) = workbook(&[("A1", a), ("A2", b), ("C1", a), ("C2", b)], "");
            let was = (num(&l, "A1"), num(&l, "A2"));
            let h = l.sheets[0].clone();
            let Some(Begun::Step(d)) = begun(&l, &h, r("A1:A100"), Side::Down, false) else { panic!("{a}") };
            e.series(&mut l, 0, r("A1:A100"), Side::Down, Series::Linear, d, None, Start::Begun).unwrap();
            e.fill_in(&mut l, 0, r("C1:C2"), r("C1:C100")).unwrap();
            assert_eq!((num(&l, "A1"), num(&l, "A2")), was, "{a}");
            for (n, t) in typed {
                e.write(&mut l, 0, vec![(0, 4, t.into())]).unwrap();
                let far = |c: &str| num(&l, &format!("{c}{}", n + 1));
                assert_eq!((far("A"), far("C")), (num(&l, "E1"), num(&l, "E1")), "{a} {t}");
            }
            if format {
                e.write(&mut l, 0, vec![(0, 5, "=A2=NSHORA(HORA(A2);MINUTO(A2);SEGUNDO(A2))".into())]).unwrap();
                assert_eq!(show(&l, "F1"), "VERDADERO");
            }
        }
        // A third is not written with twelve digits.
        assert_eq!(crate::fill::along(0., 1. / 3., 3., false), 1.);
        // What was a formula still is, and undoing takes only the new ones.
        let (mut l, mut e) = workbook(&[("A1", "1"), ("A2", "=A1+2")], "");
        e.series(&mut l, 0, r("A1:A4"), Side::Down, Series::Linear, 2., None, Start::Begun).unwrap();
        assert_eq!((formula(&l, "A2"), show(&l, "A4")), ("A1+2".into(), "7".into()));
        e.undo(&mut l, false);
        assert_eq!((show(&l, "A2"), show(&l, "A3")), ("3".into(), "".into()));
        // All of it was already there up to the limit.
        assert_eq!(e.series(&mut l, 0, r("A1:A9"), Side::Down, Series::Linear, 2., Some(3.), Start::Begun).unwrap(), r("A1:A2"));
    }
    /// Neither does a text, nor what comes after a gap.
    #[test]
    fn a_series_stops_at_what_is_written() {
        let cells = [("A1", "Name"), ("A2", "n0"), ("B1", "q"), ("B2", "v"), ("D1", "lunes"), ("D4", "fin"), ("E1", "x1"), ("E2", "x2"), ("F1", "1"), ("F4", "=2+2"), ("G1", "3"), ("G2", "dos")];
        let (mut l, mut e) = workbook(&cells, "");
        let was = |l: &Workbook| cells.iter().map(|x| show(l, x.0)).collect::<Vec<_>>();
        let before = was(&l);
        for (range, side) in [("A1:A2", Side::Down), ("A1:B1", Side::Right), ("A1:B2", Side::Up), ("D1:E6", Side::Down)] {
            e.auto_fill(&mut l, 0, r(range), side, true).unwrap();
            assert_eq!(was(&l), before, "{range}");
        }
        assert_eq!((show(&l, "D3"), show(&l, "D5"), show(&l, "E6")), ("miércoles".into(), "".into(), "x6".into()));
        e.series(&mut l, 0, r("F1:G6"), Side::Down, Series::Linear, 1., None, Start::Begun).unwrap();
        assert_eq!(was(&l), before);
        assert_eq!((show(&l, "F3"), show(&l, "F5"), show(&l, "G3")), ("3".into(), "".into(), "".into()));
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!((show(&l, "F3"), show(&l, "D3"), was(&l)), ("".into(), "".into(), before));
        // Backwards too.
        e.write(&mut l, 0, vec![(9, 7, "a".into()), (9, 10, "k9".into())]).unwrap();
        e.auto_fill(&mut l, 0, r("G10:K10"), Side::Left, true).unwrap();
        assert_eq!((show(&l, "H10"), show(&l, "I10"), show(&l, "G10")), ("a".into(), "k7".into(), "".into()));
    }
    /// Some columns are full and another one is empty: there is nothing to go on with, nor to change.
    #[test]
    fn an_empty_column_next_to_full_ones() {
        for (first, range, side) in [(1, "A1:C3", Side::Down), (5, "A5:C7", Side::Down), (5, "A5:C7", Side::Up)] {
            let v: Vec<(String, String)> = (0..3).flat_map(|k| [(format!("A{}", first + k), format!("n{}", k * k)), (format!("B{}", first + k), format!("{}", 7 - k * k))]).collect();
            let cells: Vec<(&str, &str)> = v.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect();
            for keep in [true, false] {
                let (mut l, mut e) = workbook(&cells, "");
                e.auto_fill(&mut l, 0, r(range), side, keep).unwrap();
                assert!(!keep || cells.iter().all(|x| show(&l, x.0) == x.1), "{range}");
                assert!((first..first + 3).all(|k| show(&l, &format!("C{k}")).is_empty()), "{range}");
            }
        }
        // And a row.
        let (mut l, mut e) = workbook(&[("A1", "1"), ("B1", "7"), ("A3", "2"), ("B3", "9")], "");
        e.auto_fill(&mut l, 0, r("A1:B3"), Side::Right, true).unwrap();
        assert_eq!((show(&l, "B3"), show(&l, "A2")), ("9".into(), "".into()));
    }
    /// Columns with more cells written than others: each one goes on with its own.
    #[test]
    fn each_column_goes_on_with_what_it_has() {
        let cells = [("A1", "0,1"), ("A2", "0,2"), ("B1", "10"), ("B2", "8"), ("C1", "2"), ("C2", "4"), ("C3", "6"), ("D1", "lunes"), ("F3", "x")];
        let (mut l, mut e) = workbook(&cells, "");
        let before = all(&l);
        e.auto_fill(&mut l, 0, r("A1:F6"), Side::Down, false).unwrap();
        for (a, t) in cells.into_iter().chain([("A3", "0,3"), ("A6", "0,6"), ("B6", "0"), ("C6", "12"), ("D3", "miércoles"), ("E6", ""), ("F1", ""), ("F4", "")]) {
            assert_eq!(show(&l, a), t, "{a}");
        }
        assert_eq!(e.undo(&mut l, false), Some((0, r("A1:F6"))));
        assert_eq!(all(&l), before);
        assert_eq!(e.undo(&mut l, true), Some((0, r("A1:F6"))));
        assert_eq!(show(&l, "C6"), "12");
        // To a side, and backwards.
        let (mut l, mut e) = workbook(&[("F1", "1"), ("E1", "2"), ("F2", "5"), ("E2", "10"), ("D2", "15")], "");
        e.auto_fill(&mut l, 0, r("A1:F2"), Side::Left, false).unwrap();
        assert_eq!((show(&l, "A1"), show(&l, "D2"), show(&l, "A2")), ("6".into(), "15".into(), "30".into()));
    }
    /// What a sheet has, to compare before and after.
    fn all(l: &Workbook) -> String {
        let h = &l.sheets[0];
        let mut o: Vec<String> = h.in_range(Range { f0: 0, c0: 0, f1: 300, c1: 50 }).filter(|x| x.1.kind != Kind::Blank).map(|(f, c)| format!("{f},{}={}|{:?}|{}", c.col, l.visible(h, f, c.col as u32), h.formula(f, c.col as u32), c.style)).collect();
        o.push(format!("{:?} {:?} {:?} {:?}", h.merged, h.comments, h.validations, h.conditional.iter().map(|c| c.ranges.clone()).collect::<Vec<_>>()));
        o.push(format!("{:?}", l.names.iter().map(|n| n.formula.clone()).collect::<Vec<_>>()));
        o.join("\n")
    }

    /// A name, or one that says it, that loses its last cell gives its new result to who uses it.
    #[test]
    fn names_that_lose_cells_are_computed_again() {
        let v = [("A1", "1"), ("A2", "2"), ("A3", "9"), ("A4", "4")];
        let (mut l, mut e) = workbook(&v, "");
        e.define_name(&mut l, None, "Todo", None, "Hoja1!$A$1:$A$3").unwrap();
        e.define_name(&mut l, None, "Doble", None, "SUMA(Todo)*2").unwrap();
        e.write(&mut l, 0, vec![(0, 3, "=MAX(Todo)".into()), (1, 3, "=Doble+0".into()), (2, 3, "=D1+1".into())]).unwrap();
        assert_eq!(["D1", "D2", "D3"].map(|a| show(&l, a)), ["9", "24", "10"]);
        e.remove_cells(&mut l, 0, r("A3"), Axis2::Rows).unwrap();
        assert_eq!(["D1", "D2", "D3"].map(|a| show(&l, a)), ["2", "6", "3"]);
        e.undo(&mut l, false).unwrap();
        assert_eq!(["D1", "D2", "D3"].map(|a| show(&l, a)), ["9", "24", "10"]);
    }
    #[test]
    fn cells_make_room_and_come_back() {
        let v = [("A1", "1"), ("A2", "2"), ("A3", "3"), ("B1", "10"), ("B2", "20"), ("B3", "30"), ("D1", "=SUMA(A1:A3)"), ("D2", "=A3+B3"), ("D3", "=SUMA(A1:B3)"), ("A5", "=A2*2")];
        let (mut l, mut e) = workbook(&v, "");
        let before = all(&l);
        // Down: column A moves, B does not.
        e.insert_cells(&mut l, 0, r("A2:A3"), Axis2::Rows).unwrap();
        assert_eq!(["A1", "A2", "A4", "A5", "B2"].map(|a| show(&l, a)), ["1", "", "2", "3", "20"]);
        assert_eq!(["D1", "D2", "D3", "A7"].map(|a| formula(&l, a)), ["SUM(A1:A5)", "A5+B3", "SUM(A1:B3)", "A4*2"]);
        // The rectangle that only partly moves keeps its place, and is computed again.
        assert_eq!((show(&l, "D1"), show(&l, "D3")), ("6".into(), "61".into()));
        assert_eq!(all(&reread(&mut e, &l)), all(&l));
        e.undo(&mut l, false).unwrap();
        assert_eq!(all(&l), before);
        e.undo(&mut l, true).unwrap();
        // Taking them out leaves it as it was.
        e.remove_cells(&mut l, 0, r("A2:A3"), Axis2::Rows).unwrap();
        assert_eq!(all(&l), before);
        // Up over cells with something: what named them says so.
        e.remove_cells(&mut l, 0, r("A3"), Axis2::Rows).unwrap();
        assert_eq!((formula(&l, "D1"), formula(&l, "D2"), show(&l, "D1")), ("SUM(A1:A2)".into(), "#REF!+B3".into(), "3".into()));
        e.undo(&mut l, false).unwrap();
        assert_eq!(all(&l), before);
        // Right and left.
        e.insert_cells(&mut l, 0, r("A1:A2"), Axis2::Columns).unwrap();
        assert_eq!((show(&l, "B1"), show(&l, "C2"), show(&l, "B3"), formula(&l, "E1")), ("1".into(), "20".into(), "30".into(), "SUM(A1:A3)".into()));
        e.remove_cells(&mut l, 0, r("A1:A2"), Axis2::Columns).unwrap();
        assert_eq!(all(&l), before);
        assert!(e.insert_cells(&mut l, 0, r("A1:A1048576"), Axis2::Rows).is_err());
    }

    #[test]
    fn what_hangs_from_the_cells_moves_too() {
        let cf = "<mergeCells count=\"1\"><mergeCell ref=\"A5:B5\"/></mergeCells><conditionalFormatting sqref=\"A1:C10\"><cfRule type=\"expression\" priority=\"1\"><formula>$A1&gt;5</formula></cfRule></conditionalFormatting>";
        let (mut l, mut e) = workbook(&[("A5", "7"), ("A6", "8"), ("C6", "c"), ("E1", "=A6")], cf);
        e.validate(&mut l, 0, r("A6:B7"), Some(Validation { class: Class::Own, f1: "A6>0".into(), ..Default::default() })).unwrap();
        e.set_comment(&mut l, 0, (5, 0), Some("nota".into())).unwrap();
        e.define_name(&mut l, None, "dato", None, "Hoja1!$A$6").unwrap();
        let before = all(&l);
        let n = e.done.len();
        e.insert_cells(&mut l, 0, r("A3:B4"), Axis2::Rows).unwrap();
        let h = &l.sheets[0];
        assert_eq!(h.merged, [r("A7:B7")]);
        assert_eq!(h.comments.keys().copied().collect::<Vec<_>>(), [(7, 0)]);
        assert_eq!((h.validations[0].ranges.clone(), h.validations[0].f1.as_str()), (vec![r("A8:B9")], "A8>0"));
        assert_eq!(l.names[0].formula, "Hoja1!$A$8");
        assert_eq!((formula(&l, "E1"), show(&l, "E1"), show(&l, "C6")), ("A8".into(), "8".into(), "c".into()));
        // The rule covers the cells it covered, and those that came in between.
        let has = |l: &Workbook, a: &str| l.sheets[0].conditional.iter().any(|x| x.ranges.iter().any(|g| g.contains(r(a).f0, r(a).c0)));
        assert!(has(&l, "A12") && has(&l, "B3") && has(&l, "C10") && !has(&l, "C11"));
        assert_eq!(all(&reread(&mut e, &l)), all(&l));
        assert_eq!(e.done.len(), n + 1);
        e.undo(&mut l, false).unwrap();
        assert_eq!(all(&l), before);
        // Half of a merged cell is not moved.
        assert!(e.insert_cells(&mut l, 0, r("A3"), Axis2::Rows).unwrap_err().contains("combinadas"));
        assert_eq!(all(&l), before);
    }

    #[test]
    fn a_moved_range_takes_everything_with_it() {
        let cf = "<mergeCells count=\"1\"><mergeCell ref=\"A1:B1\"/></mergeCells><conditionalFormatting sqref=\"A1:A4\"><cfRule type=\"expression\" priority=\"1\"><formula>A1&gt;5</formula></cfRule></conditionalFormatting>";
        let (mut l, mut e) = workbook(&[("A1", "1"), ("A2", "=A1+1"), ("A3", "3"), ("D1", "=SUMA(A1:B2)")], cf);
        e.validate(&mut l, 0, r("A2"), Some(Validation { class: Class::Own, f1: "A2>0".into(), ..Default::default() })).unwrap();
        e.set_comment(&mut l, 0, (1, 0), Some("nota".into())).unwrap();
        let before = all(&l);
        let c = Editor::copy(&l, 0, r("A1:B2"), String::new(), true);
        let n = e.done.len();
        e.paste(&mut l, 0, r("F10"), &c, false).unwrap();
        let h = &l.sheets[0];
        assert_eq!(h.merged, [r("F10:G10")]);
        assert_eq!(h.comments.keys().copied().collect::<Vec<_>>(), [(10, 5)]);
        assert_eq!((h.validations[0].ranges.clone(), h.validations[0].f1.as_str()), (vec![r("F11")], "F11>0"));
        assert_eq!((formula(&l, "F11"), formula(&l, "D1"), show(&l, "D1"), show(&l, "A1")), ("F10+1".into(), "SUM(F10:G11)".into(), "3".into(), String::new()));
        let g: Vec<Range> = h.conditional.iter().flat_map(|c| c.ranges.clone()).collect();
        assert!(g.iter().any(|x| x.contains(9, 5)) && g.iter().any(|x| x.contains(2, 0)) && !g.iter().any(|x| x.contains(0, 0)));
        assert_eq!(all(&reread(&mut e, &l)), all(&l));
        assert_eq!(e.done.len(), n + 1);
        e.undo(&mut l, false).unwrap();
        assert_eq!(all(&l), before);
        // Over itself, one row down.
        let c = Editor::copy(&l, 0, r("A1:B3"), String::new(), true);
        e.paste(&mut l, 0, r("A2"), &c, false).unwrap();
        assert_eq!((show(&l, "A1"), show(&l, "A2"), formula(&l, "A3"), show(&l, "A4")), (String::new(), "1".into(), "A2+1".into(), "3".into()));
        assert_eq!(l.sheets[0].merged, [r("A2:B2")]);
    }

    #[test]
    fn those_merged_there_do_not_hide_what_is_moved_to_another_sheet() {
        let (mut l, mut e) = workbook(&[("A1", "1"), ("B1", "2")], "");
        e.add_sheet(&mut l, 0).unwrap();
        e.whole(&mut l, (1, r("C3:D3")), |e, l| e.unrecorded(|e| e.merge(l, 1, r("C3:D3")))).unwrap();
        let c = Editor::copy(&l, 0, r("A1:B1"), String::new(), true);
        e.paste(&mut l, 1, r("C3"), &c, false).unwrap();
        assert_eq!(l.sheets[1].merged, []);
        e.undo(&mut l, false).unwrap();
        assert_eq!(l.sheets[1].merged, [r("C3:D3")]);
    }

    #[test]
    fn several_ranges() {
        let (mut l, mut e) = workbook(&[("A1", "1"), ("A2", "2"), ("A5", "=A1"), ("C1", "3"), ("C5", "x")], "");
        let v = [r("A1:A2"), r("C1"), r("A2:A3")];
        let n = e.done.len();
        e.style_many(&mut l, 0, &v, &|_, _, _| vec![Restyle::Bold(true)]).unwrap();
        let bold = |l: &Workbook, a: &str| l.styles.font(l.styles.style(l.sheets[0].style(r(a).f0, r(a).c0))).bold;
        assert!(bold(&l, "A3") && bold(&l, "C1") && !bold(&l, "A5") && e.done.len() == n + 1);
        // The format brush: a block tiles over a larger range.
        let look = Look::of(&l.sheets[0], r("A3:B3"));
        assert_eq!(e.paint_format(&mut l, 0, r("F1:I2"), &look).unwrap(), r("F1:I2"));
        assert!(bold(&l, "F2") && !bold(&l, "G2") && bold(&l, "H1"));
        assert_eq!(e.paint_format(&mut l, 0, r("F9"), &look).unwrap(), r("F9:G9"));
        let look = Look::of(&l.sheets[0], r("A3"));
        e.paint_format(&mut l, 0, Range { f0: 0, c0: 20, f1: MAX_ROWS - 1, c1: 20 }, &look).unwrap();
        assert!(bold(&l, "U90000"));
        for _ in 0..3 {
            e.undo(&mut l, false);
        }
        e.delete_many(&mut l, 0, &v).unwrap();
        assert_eq!((show(&l, "A2"), show(&l, "C1"), show(&l, "C5"), show(&l, "A5")), (String::new(), String::new(), "x".into(), "0".into()));
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        assert!(!bold(&l, "C1") && show(&l, "C1") == "3");
        // One below the other, without the rows in between.
        let c = Editor::copy_many(&l, 0, &[r("A5:C5"), r("A1:C1")], String::new()).unwrap();
        e.paste(&mut l, 0, r("E1"), &c, false).unwrap();
        assert_eq!((show(&l, "E1"), show(&l, "G1"), formula(&l, "E2"), show(&l, "G2")), ("1".into(), "3".into(), "#REF!".into(), "x".into()));
        assert!(Editor::copy_many(&l, 0, &[r("A5:C5"), r("A1")], String::new()).is_err());
        e.undo(&mut l, false).unwrap();
        e.remove_spans(&mut l, 0, Axis2::Rows, &[(1, 1), (3, 3)]).unwrap();
        assert_eq!((show(&l, "C3"), formula(&l, "A3")), ("x".into(), "A1".into()));
        e.undo(&mut l, false).unwrap();
        assert_eq!(show(&l, "C5"), "x");
    }

    /// Letters taller than the tallest row, turned, stopped the program; and an object anchored
    /// below the last row, when cells were inserted.
    #[test]
    fn beyond_the_tallest_row_and_the_last_one() {
        let b = crate::blank::template("H").write().unwrap();
        let mut q = Package::from_bytes(b).unwrap();
        let text = |q: &mut Package, n: &str| String::from_utf8(q.part(n).unwrap()).unwrap();
        let s = text(&mut q, "xl/styles.xml").replace("<sz val=\"11\"/>", "<sz val=\"409\"/>");
        let xf = "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>";
        q.set("xl/styles.xml", s.replace(xf, &xf.replace("/>", "><alignment textRotation=\"90\"/></xf>")).into_bytes());
        let h = text(&mut q, "xl/worksheets/sheet1.xml").replace("<sheetData/>", "<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>alto</t></is></c><c r=\"B1\"><v>1</v></c></row></sheetData>");
        q.set("xl/worksheets/sheet1.xml", h.into_bytes());
        let b = q.write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        assert!(l.sheets[0].height.size(0) >= 546.);
        let mut e = Editor::new(b, false).unwrap();
        e.insert_chart(&mut l, 0, r("A1:B1"), 0).unwrap();
        let mut q = Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let d = q.names().find(|n| n.contains("drawings/drawing") && !n.contains("_rels")).unwrap().to_string();
        let x = text(&mut q, &d);
        let (i, j) = (x.find("<xdr:row>").unwrap() + 9, x.find("</xdr:row>").unwrap());
        q.set(&d, format!("{}4000000{}", &x[..i], &x[j..]).into_bytes());
        let b = q.write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        e.insert_cells(&mut l, 0, r("A1"), Axis2::Rows).unwrap();
        assert_eq!(show(&l, "A2"), "alto");
    }

    #[test]
    fn sizes_hide_and_show() {
        let (mut l, mut e) = workbook(&[("A1", "a"), ("A2", "b"), ("A3", "c")], "");
        let size = |l: &Workbook, f| l.sheets[0].height.size(f).round();
        let usual = size(&l, 0);
        e.heights_of(&mut l, 0, &[(0, 0), (2, 2)], Size::Pixels(40.)).unwrap();
        assert_eq!((size(&l, 0), size(&l, 1), size(&l, 2)), (40., usual, 40.));
        e.show_rows(&mut l, 0, true, &[(0, 1)], false).unwrap();
        assert_eq!((size(&l, 0), size(&l, 1)), (0., 0.));
        let mut again = reread(&mut e, &l);
        assert_eq!((size(&again, 0), size(&again, 2)), (0., 40.));
        // Each one comes back with its own height, also after saving; the visible ones stay.
        e.show_rows(&mut l, 0, true, &[(0, 5)], true).unwrap();
        assert_eq!((size(&l, 0), size(&l, 1), size(&l, 2)), (40., usual, 40.));
        let b = e.bytes(&again).unwrap();
        Editor::new(b, false).unwrap().show_rows(&mut again, 0, true, &[(0, MAX_ROWS - 1)], true).unwrap();
        assert_eq!(size(&again, 0), 40.);
        e.heights_of(&mut l, 0, &[(0, 2)], Size::Optimal).unwrap();
        assert_eq!((size(&l, 0), size(&l, 2)), (usual, usual));
        // The whole sheet at once.
        e.heights_of(&mut l, 0, &[(0, MAX_ROWS - 1)], Size::Pixels(32.)).unwrap();
        let again = reread(&mut e, &l);
        assert_eq!([1, 50_000].map(|f| (size(&l, f), size(&again, f))), [(32., 32.); 2]);
        e.undo(&mut l, false).unwrap();
        assert_eq!(size(&l, 50_000), usual);
        e.widths_of(&mut l, 0, &[(0, 0, 100.), (2, 3, 50.)]).unwrap();
        e.show_rows(&mut l, 0, false, &[(0, 2)], false).unwrap();
        let mut again = reread(&mut e, &l);
        let b = e.bytes(&again).unwrap();
        Editor::new(b, false).unwrap().show_rows(&mut again, 0, false, &[(0, 2)], true).unwrap();
        e.show_rows(&mut l, 0, false, &[(0, 2)], true).unwrap();
        let w = |l: &Workbook| [0, 1, 2, 3].map(|c| l.sheets[0].width.size(c).round());
        assert_eq!((w(&l)[0], w(&l)[2], w(&l)[3]), (100., 50., 50.));
        assert_eq!((w(&again)[0], w(&again)[2]), (100., 50.));
        e.show_formulas(&mut l, 0, true).unwrap();
        assert!(reread(&mut e, &l).sheets[0].show_formulas);
        e.undo(&mut l, false).unwrap();
        assert!(!l.sheets[0].show_formulas && !reread(&mut e, &l).sheets[0].show_formulas);
        e.right_to_left(&mut l, 0, true).unwrap();
        assert!(reread(&mut e, &l).sheets[0].rtl);
        e.right_to_left(&mut l, 0, false).unwrap();
        assert!(!reread(&mut e, &l).sheets[0].rtl);
        e.undo(&mut l, false).unwrap();
        assert!(l.sheets[0].rtl && reread(&mut e, &l).sheets[0].rtl);
    }

    #[test]
    fn fills_to_the_four_sides() {
        let (mut l, mut e) = workbook(&[("B2", "5"), ("C2", "=B2*2"), ("B5", "lunes"), ("E2", "1"), ("E3", "3")], "");
        e.fill_side(&mut l, 0, r("B2:C4"), Side::Down).unwrap();
        assert_eq!((show(&l, "B4"), formula(&l, "C4")), ("5".into(), "B4*2".into()));
        e.fill_side(&mut l, 0, r("B1:B4"), Side::Up).unwrap();
        e.fill_side(&mut l, 0, r("B5:D5"), Side::Right).unwrap();
        e.fill_side(&mut l, 0, r("A5:B5"), Side::Left).unwrap();
        assert_eq!(["B1", "D5", "A5"].map(|a| show(&l, a)), ["5", "lunes", "lunes"]);
        // AutoFill goes on with what there is.
        e.auto_fill(&mut l, 0, r("E2:E6"), Side::Down, false).unwrap();
        assert_eq!((show(&l, "E4"), show(&l, "E6")), ("5".into(), "9".into()));
        e.auto_fill(&mut l, 0, r("F5:H5"), Side::Right, false).unwrap_err();
        e.series(&mut l, 0, r("G1:G4"), Side::Up, crate::data::Series::Linear, 2., None, crate::data::Start::Is(1.)).unwrap();
        assert_eq!(["G4", "G3", "G1"].map(|a| show(&l, a)), ["1", "3", "7"]);
        e.series(&mut l, 0, r("G8:J8"), Side::Left, crate::data::Series::Geometric, 0.5, Some(2.), crate::data::Start::Is(8.)).unwrap();
        assert_eq!(["J8", "H8", "G8"].map(|a| show(&l, a)), ["8", "2", ""]);
    }

    /// Times with 100,000 rows: `cargo test --release -p spreadsheet timings -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn timings() {
        const N: u32 = 100_000;
        let mut q = crate::blank::template("Hoja1");
        let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
        let mut rows = String::new();
        for f in 1..=N {
            rows += &format!("<row r=\"{f}\"><c r=\"A{f}\"><v>{f}</v></c><c r=\"B{f}\"><v>2</v></c><c r=\"C{f}\"><f>A{f}*B{f}</f><v>{}</v></c><c r=\"D{f}\" t=\"inlineStr\"><is><t>texto {f}</t></is></c></row>", f * 2);
        }
        q.set("xl/worksheets/sheet1.xml", s.replace("<sheetData/>", &format!("<sheetData>{rows}</sheetData>")).into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        fn time<T>(n: &str, f: impl FnOnce() -> T) -> T {
            let t = std::time::Instant::now();
            let x = f();
            println!("{n}: {:.0} ms", t.elapsed().as_secs_f64() * 1000.);
            x
        }
        let far = Range { f0: 0, c0: 1, f1: N - 1, c1: 1 };
        time("insert a cell, down", || e.insert_cells(&mut l, 0, r("B2"), Axis2::Rows)).unwrap();
        time("undo", || e.undo(&mut l, false));
        time("remove a cell, up", || e.remove_cells(&mut l, 0, r("B2"), Axis2::Rows)).unwrap();
        e.undo(&mut l, false);
        time("insert cells, right", || e.insert_cells(&mut l, 0, far, Axis2::Columns)).unwrap();
        e.undo(&mut l, false);
        let c = time("cut", || Editor::copy(&l, 0, far, String::new(), true));
        time("move a column", || e.paste(&mut l, 0, r("F1"), &c, false)).unwrap();
        time("undo", || e.undo(&mut l, false));
        let every: Vec<Range> = (0..500).map(|k| Range { f0: k * 200, f1: k * 200 + 99, c0: 0, c1: 1 }).collect();
        time("bold in 500 ranges", || e.style_many(&mut l, 0, &every, &|_, _, _| vec![Restyle::Bold(true)])).unwrap();
        time("undo", || e.undo(&mut l, false));
        time("clear 500 ranges", || e.delete_many(&mut l, 0, &every)).unwrap();
        e.undo(&mut l, false);
        time("fill down", || e.fill_side(&mut l, 0, Range { c0: 2, c1: 2, ..far }, Side::Down)).unwrap();
        e.undo(&mut l, false);
        time("series", || e.series(&mut l, 0, Range { c0: 5, c1: 5, ..far }, Side::Down, crate::data::Series::Linear, 1., None, crate::data::Start::Is(1.))).unwrap();
        e.undo(&mut l, false);
        time("height of all", || e.heights_of(&mut l, 0, &[(0, MAX_ROWS - 1)], Size::Pixels(30.))).unwrap();
        time("optimal height of all", || e.heights_of(&mut l, 0, &[(0, MAX_ROWS - 1)], Size::Optimal)).unwrap();
        time("hide", || e.show_rows(&mut l, 0, true, &[(10, N - 10)], false)).unwrap();
        time("show", || e.show_rows(&mut l, 0, true, &[(0, MAX_ROWS - 1)], true)).unwrap();
        time("show formulas", || e.show_formulas(&mut l, 0, true)).unwrap();
    }
    /// Dragged by its border, a hidden row is seen again, and the subtotals that leave out the hidden ones count it.
    #[test]
    fn a_hidden_row_that_gets_a_height_is_counted() {
        let (mut l, mut e) = workbook(&[("A1", "1"), ("A2", "2"), ("A3", "=SUBTOTAL(109,A1:A2)")], "");
        let sum = |l: &Workbook| show(l, "A3");
        e.show_rows(&mut l, 0, true, &[(1, 1)], false).unwrap();
        assert_eq!(sum(&l), "1");
        e.heights_of(&mut l, 0, &[(1, 1)], Size::Pixels(30.)).unwrap();
        assert_eq!(sum(&l), "3");
        e.undo(&mut l, false).unwrap();
        assert_eq!(sum(&l), "1");
    }
}
