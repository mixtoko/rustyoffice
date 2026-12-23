//! Accepting changes, which only forgets them, and rejecting them, which puts back what there was.
use super::record::MOST_WORK;
use super::follow::{Act, Cut, Space};
use super::*;
use crate::areas::intersect;
use crate::edit::{Axis2, Editor, R};
use crate::structure::Op;
use crate::{Row, MAX_ROWS};
use std::collections::{BTreeSet, HashSet};

/// What could be done of what was asked for.
#[derive(Debug, Default, PartialEq)]
pub struct Decided {
    pub done: usize,
    /// Changes that stay, and why the first one does.
    pub left: usize,
    pub why: Option<String>,
}
type Item = (u32, u32, Option<Content>, Option<u16>);
/// With more, whatever other changes may need stays.
const MANY_STUCK: usize = 1_000;
const TOO_MANY: &str = "Son demasiados cambios de una vez: acéptalos o recházalos por partes";
const TOUCHED: &str = "Las celdas movidas o las de su origen han cambiado después: deshaz antes esos cambios";

fn cells_of(sheet: Line, rows: &[Span], cols: &[Span], s: &Spot) -> bool {
    let has = |v: &[Span], x: Line| v.iter().any(|s| s.line.gone == x.gone && x.n >= s.line.n && x.n - s.line.n < s.n);
    s.under == 0 && s.sheet == sheet && has(rows, s.row) && has(cols, s.col)
}
fn overlap(a: &[Span], b: &[Span]) -> bool {
    a.iter().any(|x| b.iter().any(|y| x.line.gone == y.line.gone && x.line.n < y.line.n + y.n && y.line.n < x.line.n + x.n))
}

/// The other cells of the array that a change found, while there is room.
fn filled(at: &Spot, was: &Was, room: &mut u32) -> impl Iterator<Item = Spot> {
    let (rows, cols) = if let Fills::Fixed(rows, cols) = was.array { (rows, cols) } else { (1, 1) };
    cells_from(*at, rows, cols, room)
}
/// All but the first.
fn cells_from(at: Spot, rows: u32, cols: u32, room: &mut u32) -> impl Iterator<Item = Spot> {
    let n = rows.saturating_mul(cols).min(*room + 1).max(1) - 1;
    *room -= n;
    let on = |x: Line, k: u32| Line { n: x.n.saturating_add(k), ..x };
    (1..=n).map(move |k| Spot { row: on(at.row, k / cols), col: on(at.col, k % cols), ..at })
}
/// Without `c`, `x` cannot be, unless it is accepted.
fn leans(c: &Change, x: &Change) -> bool {
    if x.id <= c.id || x.state != State::Pending {
        return false;
    }
    match (&c.what, &x.what) {
        (What::Insert { axis, sheet, spans }, What::Move(m)) => [&m.from, &m.to].iter().any(|r| match axis {
            Axis::Rows => r.sheet == *sheet && overlap(&r.rows, spans),
            Axis::Columns => r.sheet == *sheet && overlap(&r.cols, spans),
            Axis::Sheets => spans.iter().any(|s| s.line == r.sheet),
        }),
        (What::Move(m), What::Cell { at, .. }) => cells_of(m.from.sheet, &m.from.rows, &m.from.cols, at) && !cells_of(m.to.sheet, &m.to.rows, &m.to.cols, at),
        (What::Move(m), _) => m.from.blocked.contains(&x.id) || m.to.blocked.contains(&x.id),
        _ => false,
    }
}

/// Arrays are changed with all their cells or not at all.
fn whole_arrays(h: &Sheet, v: &mut Vec<Item>) {
    let place: HashMap<(u32, u32), usize> = v.iter().enumerate().map(|(k, x)| ((x.0, x.1), k)).collect();
    let mut covered = vec![];
    for x in v.iter() {
        if let Some(Fills::Fixed(rows, cols)) = x.2.as_ref().map(|x| x.array) {
            covered.extend((x.0..x.0 + rows).flat_map(|f| (x.1..x.1 + cols).map(move |c| (f, c))).filter(|p| *p != (x.0, x.1)));
        }
    }
    let covered: HashSet<(u32, u32)> = covered.into_iter().collect();
    let empty = |p: &(u32, u32)| Some(Content { covered: covered.contains(p), ..Content::empty() });
    let mut more: HashMap<(u32, u32), Item> = HashMap::new();
    if !h.arrays.is_empty() {
        let touched: HashSet<(u32, u32)> = v.iter().filter_map(|x| h.arrays.at(x.0, x.1)).filter(|a| !a.is_dynamic()).map(|a| a.anchor()).collect();
        for r in touched.iter().filter_map(|p| h.arrays.at(p.0, p.1)).map(|a| a.range) {
            more.extend((r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).filter(|p| !place.contains_key(p)).map(|p| (p, (p.0, p.1, empty(&p), None))));
        }
    }
    for p in &covered {
        match place.get(p) {
            Some(k) => v[*k].2 = empty(p),
            None => drop(more.insert(*p, (p.0, p.1, empty(p), None))),
        }
    }
    v.extend(more.into_values());
    v.sort_unstable_by_key(|x| (x.0, x.1));
}

impl Track {
    /// The changes of each cell, and those that found it in an array.
    fn chains(&self) -> HashMap<Spot, Vec<u32>> {
        let mut m: HashMap<Spot, Vec<u32>> = HashMap::new();
        let mut room = MAX_CHANGES as u32;
        for c in self.list.iter().filter(|c| c.state == State::Pending) {
            if let What::Cell { at, was, .. } = &c.what {
                m.entry(*at).or_default().push(c.id);
                for s in filled(at, was, &mut room) {
                    m.entry(s).or_default().push(c.id);
                }
            }
        }
        m
    }
    /// The changes that go with others: those that make no sense without them.
    fn with_them(&self, l: &Workbook, ids: &[u32], accept: bool) -> R<BTreeSet<u32>> {
        let pending = |id: &u32| self.get(*id).is_some_and(|c| c.state == State::Pending);
        let mut all: BTreeSet<u32> = ids.iter().copied().filter(|id| pending(id)).collect();
        if all.len() == self.list.len() {
            return Ok(all);
        }
        let chains = self.chains();
        let mut work = 0;
        let mut next: Vec<u32> = all.iter().copied().collect();
        let mut arrays: HashSet<Spot> = HashSet::new();
        let mut seen: HashMap<Spot, usize> = HashMap::new();
        let mut room = MAX_CHANGES as u32;
        // The arrays that a deletion or a move took.
        let mut taken: HashMap<Spot, (Spot, u32, u32)> = HashMap::new();
        for g in self.ghosts.iter() {
            if let Fills::Fixed(rows, cols) = g.was.array {
                taken.extend(std::iter::once(g.at).chain(cells_from(g.at, rows, cols, &mut room)).map(|s| (s, (g.at, rows, cols))));
            }
        }
        let mut add = |id: u32, next: &mut Vec<u32>| if pending(&id) && all.insert(id) { next.push(id) };
        while let Some(id) = next.pop() {
            let Some(c) = self.get(id) else { continue };
            match &c.what {
                What::Cell { at, was, .. } => {
                    // The cells of an array change together.
                    let live = at.now().and_then(|(i, f, c)| l.sheets.get(i)?.arrays.covering(f, c).filter(|a| !a.is_dynamic()).map(|a| (Spot::new(i, a.range.f0, a.range.c0), a.range.f1 - a.range.f0 + 1, a.range.c1 - a.range.c0 + 1)));
                    if let Some((anchor, rows, cols)) = live.or_else(|| taken.get(at).copied()) {
                        if arrays.insert(anchor) {
                            let made = chains.get(&anchor).and_then(|v| v.last()).copied();
                            let cells = std::iter::once(anchor).chain(cells_from(anchor, rows, cols, &mut room));
                            for x in cells.filter_map(|s| chains.get(&s)).flatten().filter(|x| accept || made.is_some_and(|m| **x >= m)) {
                                add(*x, &mut next);
                            }
                        }
                    }
                    for x in filled(at, was, &mut room).filter_map(|s| chains.get(&s)).flatten().filter(|x| if accept { **x < id } else { **x > id }) {
                        add(*x, &mut next);
                    }
                    // The value that is there is the last one: with it, all of them; without it, the later ones neither.
                    let chain = chains.get(at).map_or(&[][..], |v| v);
                    let k = chain.partition_point(|x| *x < id);
                    // Up to where it was already looked at, or a cell with many would be gone over once for each.
                    let done = seen.entry(*at).or_insert(if accept { 0 } else { chain.len() });
                    let some = if accept { chain.get(*done..k) } else { chain.get(k + 1..*done) };
                    *done = if accept { k.max(*done) } else { k.min(*done) };
                    for x in some.into_iter().flatten() {
                        add(*x, &mut next);
                        // It found the cell in an array that came after this change: the one that put it there.
                        if let Some(What::Cell { at: anchor, .. }) = self.get(*x).map(|c| &c.what).filter(|_| !accept) {
                            if anchor != at {
                                let made = chains.get(anchor).and_then(|v| v[..v.partition_point(|y| y < x)].last());
                                made.into_iter().for_each(|y| add(*y, &mut next));
                            }
                        }
                    }
                }
                // What they took is forgotten with them: `forget` does it.
                _ if accept => {}
                What::Insert { .. } | What::Move(_) => {
                    work += self.list.len();
                    if work > MOST_WORK {
                        return Err(TOO_MANY.into());
                    }
                    self.list.iter().filter(|x| leans(c, x)).for_each(|x| add(x.id, &mut next));
                }
                _ => {}
            }
        }
        Ok(all)
    }
}

impl Editor {
    /// Accepts or rejects changes, and those that cannot be without them, as one step.
    pub fn decide(&mut self, l: &mut Workbook, ids: &[u32], accept: bool) -> R<Decided> {
        let Some(t) = l.changes.clone() else { return Ok(Decided::default()) };
        if t.key.is_some() {
            return Err("El registro de cambios está protegido con una contraseña en el archivo".into());
        }
        let all = t.with_them(l, ids, accept)?;
        if all.is_empty() {
            return Ok(Decided::default());
        }
        let focus = all.iter().find_map(|id| t.get(*id)?.what.shown()).unwrap_or((l.active, Range::single(0, 0)));
        drop(t);
        self.whole(l, focus, |s, l| {
            if accept {
                let done = all.len();
                if let Some(t) = &mut l.changes {
                    Arc::make_mut(t).forget(all.into_iter().collect());
                }
                s.left_idle(l);
                return Ok(Decided { done, ..Default::default() });
            }
            s.untracked(|s| s.reject(l, all))
        })
    }
    /// What somebody says of a change, or nothing.
    pub fn note_change(&mut self, l: &mut Workbook, id: u32, note: &str) -> R<()> {
        let note: Option<Arc<str>> = Some(note.trim_end()).filter(|n| !n.is_empty()).map(|n| n.chars().take(MAX_NOTE).collect::<String>().into());
        let Some(c) = l.changes.as_ref().and_then(|t| t.get(id)) else { return Err("Ese cambio ya no está".into()) };
        if c.note == note {
            return Ok(());
        }
        let focus = c.what.shown().unwrap_or((l.active, Range::single(0, 0)));
        self.whole(l, focus, |_, l| {
            let Some(t) = l.changes.as_mut().map(Arc::make_mut) else { return Ok(()) };
            t.room(0)?;
            t.texts += note.as_ref().map_or(0, |n| n.len());
            if let Some(c) = t.list.iter_mut().find(|c| c.id == id) {
                Arc::make_mut(c).note = note;
            }
            t.touched();
            Ok(())
        })
    }
    /// Forgets the changes that were already decided when the file was opened.
    pub fn forget_decided(&mut self, l: &mut Workbook) -> R<()> {
        let ids: HashSet<u32> = l.changes.iter().flat_map(|t| t.list.iter()).filter(|c| c.state != State::Pending).map(|c| c.id).collect();
        if ids.is_empty() {
            return Ok(());
        }
        self.whole(l, (l.active, Range::single(0, 0)), |s, l| {
            if let Some(t) = &mut l.changes {
                Arc::make_mut(t).forget(ids);
            }
            s.left_idle(l);
            Ok(())
        })
    }
    /// Without any trace of who changed what: everything stays as it is now.
    pub fn forget_changes(&mut self, l: &mut Workbook) -> R<()> {
        if l.changes.is_none() {
            return Ok(());
        }
        self.whole(l, (l.active, Range::single(0, 0)), |_, l| {
            l.changes = None;
            Ok(())
        })
    }
    fn left_idle(&self, l: &mut Workbook) {
        if l.changes.as_ref().is_some_and(|t| t.is_idle()) {
            l.changes = None;
        }
    }
    fn reject(&mut self, l: &mut Workbook, ids: BTreeSet<u32>) -> R<Decided> {
        let mut o = Decided::default();
        let mut ids: Vec<u32> = ids.into_iter().collect();
        // Those that could not be rejected keep what they need.
        let mut stuck: Vec<Arc<Change>> = vec![];
        let mut work = 0;
        while let Some(id) = ids.pop() {
            // It may have gone with another one.
            let Some(c) = l.changes.as_ref().and_then(|t| t.get(id)).cloned() else {
                o.done += 1;
                continue;
            };
            if matches!(c.what, What::Cell { .. }) {
                let mut some = vec![id];
                while let Some(x) = ids.last().copied().filter(|x| l.changes.as_ref().and_then(|t| t.get(*x)).is_some_and(|c| matches!(c.what, What::Cell { .. }))) {
                    some.push(x);
                    ids.pop();
                }
                let n = some.len();
                match self.unrecorded(|s| s.whole(l, (l.active, Range::single(0, 0)), |s, l| s.reject_cells(l, &some))) {
                    Ok(()) => o.done += n,
                    Err(e) => {
                        stuck.extend(some.iter().filter_map(|x| l.changes.as_ref()?.get(*x)).cloned());
                        o.left += n;
                        o.why.get_or_insert(e);
                    }
                }
                continue;
            }
            let held = !stuck.is_empty() && matches!(c.what, What::Insert { .. } | What::Move(_)) && (stuck.len() > MANY_STUCK || stuck.iter().any(|x| leans(&c, x)));
            // Each one goes over all of them.
            work += l.changes.as_ref().map_or(0, |t| t.items());
            let r = if held {
                Err(TOUCHED.into())
            } else if work > 20 * MOST_WORK {
                Err(TOO_MANY.into())
            } else { self.unrecorded(|s| {
                s.whole(l, (l.active, Range::single(0, 0)), |s, l| {
                    match &c.what {
                        What::Insert { axis, sheet, spans } => s.reject_insertion(l, *axis, *sheet, spans)?,
                        What::Delete(d) => s.reject_deletion(l, id, d)?,
                        What::Move(m) => s.reject_move(l, id, m)?,
                        _ => {}
                    }
                    s.pour(l)?;
                    s.give_back_formulas(l)
                })
            }) };
            match r {
                Ok(()) => o.done += 1,
                Err(e) => {
                    stuck.extend(l.changes.as_ref().and_then(|t| t.get(id)).cloned());
                    o.left += 1;
                    o.why.get_or_insert(e);
                }
            }
        }
        if o.done == 0 {
            return Err(o.why.unwrap_or_default());
        }
        self.left_idle(l);
        Ok(o)
    }
    fn with_track<T>(&mut self, l: &mut Workbook, f: impl FnOnce(&mut Track, &Workbook) -> T) -> R<T> {
        let mut t = l.changes.take().ok_or("Ya no hay cambios registrados")?;
        let r = f(Arc::make_mut(&mut t), l);
        l.changes = Some(t);
        Ok(r)
    }
    /// Changes of contents, from the last one.
    fn reject_cells(&mut self, l: &mut Workbook, ids: &[u32]) -> R<()> {
        type Now = (Was, bool, Option<u32>);
        let (live, kept) = self.with_track(l, |t, l| {
            let ghosts: HashMap<Spot, usize> = t.ghosts.iter().enumerate().map(|(k, g)| (g.at, k)).collect();
            let mut now: HashMap<Spot, Now> = HashMap::new();
            let mut order = vec![];
            let mut room = MAX_CHANGES as u32;
            for id in ids {
                let Some(What::Cell { at, was, dress }) = t.get(*id).map(|c| &c.what) else { continue };
                let x = now.entry(*at).or_insert_with(|| {
                    order.push(*at);
                    let has = match at.now() {
                        Some((i, f, c)) => l.sheets.get(i).and_then(|h| Was::of(l, h, f, c)),
                        None => ghosts.get(at).map(|k| t.ghosts[*k].was.clone()),
                    };
                    (has.unwrap_or_else(Was::empty), false, None)
                });
                let style = if *dress == Some(x.0.style) { was.style } else { x.0.style };
                let dressed = x.1 || style != x.0.style;
                *x = (Was { style, ..was.clone() }, dressed, Some(*id));
            }
            let mut homes: HashMap<u32, Spot> = HashMap::new();
            let mut live: std::collections::BTreeMap<usize, Vec<Item>> = Default::default();
            for at in order {
                let Some((was, dressed, id)) = now.remove(&at) else { continue };
                homes.extend(id.map(|id| (id, at)));
                match at.now() {
                    Some((i, f, c)) => live.entry(i).or_default().push((f, c, Some(was.content()), dressed.then_some(was.style))),
                    None => {
                        let g = Arc::make_mut(&mut t.ghosts);
                        let (old, new) = (ghosts.get(&at).map(|k| std::mem::replace(&mut g[*k].was, was.clone())), was);
                        // Arrays come and go with all their cells.
                        for (x, comes) in [(old.as_ref(), false), (Some(&new), true)] {
                            for k in x.into_iter().flat_map(|x| filled(&at, x, &mut room)).filter_map(|s| ghosts.get(&s)).collect::<Vec<_>>() {
                                let x = &mut g[*k].was;
                                if comes || x.is_covered() {
                                    *x = Was { style: x.style, array: if comes { Fills::Same } else { Fills::One }, ..Was::empty() };
                                }
                            }
                        }
                        if old.is_none() {
                            g.push(Ghost { at, was: new });
                        }
                    }
                }
            }
            // What the formula that comes back lost comes with it.
            if !t.kept.is_empty() {
                let back: HashSet<Spot> = t.kept.iter().filter_map(|k| if let Home::Was(id) = k.home { homes.get(&id).copied() } else { None }).collect();
                let v = Arc::make_mut(&mut t.kept);
                v.retain(|k| !matches!(k.home, Home::Cell(s) if back.contains(&s)));
                for k in v {
                    if let Home::Was(id) = k.home {
                        if let Some(s) = homes.get(&id) {
                            k.home = Home::Cell(*s);
                        }
                    }
                }
            }
            let gone: HashSet<u32> = ids.iter().copied().collect();
            t.list.retain(|c| !gone.contains(&c.id));
            t.tidy();
            t.touched();
            let live: Vec<_> = live.into_iter().map(|(i, mut v)| {
                whole_arrays(&l.sheets[i], &mut v);
                (i, v)
            }).collect();
            (live, !t.kept.is_empty())
        })?;
        if !live.is_empty() {
            self.change_unrecorded(l, live)?;
        }
        if kept { self.give_back_formulas(l) } else { Ok(()) }
    }
    fn cut_and_rewrite(&mut self, l: &mut Workbook, cut: Cut, op: Option<&Op>) -> R<()> {
        self.with_track(l, |t, l| {
            if let (Some(op), Some(h)) = (op, l.sheets.get(cut.at.sheet.n as usize)) {
                t.rewrite(cut.at.sheet.n as usize, &h.name, op);
            }
            t.cut(cut);
        })
    }
    fn reject_insertion(&mut self, l: &mut Workbook, axis: Axis, sheet: Line, spans: &[Span]) -> R<()> {
        // From the last one, so that the others stay where they are; those that a deletion took, on their own.
        let mut spans = spans.to_vec();
        spans.sort_unstable_by_key(|s| s.line);
        for s in spans.iter().rev() {
            let cut = Cut { at: Space { axis, sheet, gone: s.line.gone }, p: s.line.n, n: s.n, act: Act::Drop };
            if s.line.gone != 0 || axis != Axis::Sheets && sheet.gone != 0 {
                self.cut_and_rewrite(l, cut, None)?;
                continue;
            }
            if axis == Axis::Sheets {
                let k = s.line.n as usize;
                let op = Op::Remove { before: l.sheets.iter().take(k).map(|h| h.name.clone()).collect(), next: l.sheets.get(k + 1).map(|h| h.name.clone()).unwrap_or_default() };
                self.remove_sheet(l, k)?;
                self.with_track(l, |t, _| {
                    t.cut(cut);
                    if k < t.names.len() {
                        let name = Arc::make_mut(&mut t.names).remove(k);
                        // The sheets there are now do not matter: nobody reads it any more.
                        t.rewrite(usize::MAX, &name, &op);
                    }
                })?;
                continue;
            }
            let en = if axis == Axis::Rows { Axis2::Rows } else { Axis2::Columns };
            let i = sheet.n as usize;
            let mut left = s.n;
            while left > 0 {
                let n = left.min(100_000);
                self.insert(l, i, en, s.line.n, -(n as i64))?;
                left -= n;
            }
            self.cut_and_rewrite(l, cut, Some(&Op::Shift { axis: en, en: s.line.n, n: -(s.n as i64) }))?;
        }
        Ok(())
    }
    fn reject_deletion(&mut self, l: &mut Workbook, id: u32, d: &Deletion) -> R<()> {
        let cut = Cut { at: Space { axis: d.axis, sheet: d.sheet, gone: d.at.gone }, p: d.at.n, n: d.n, act: Act::Back(id) };
        if d.at.gone != 0 || d.axis != Axis::Sheets && d.sheet.gone != 0 {
            return self.cut_and_rewrite(l, cut, None);
        }
        if d.axis == Axis::Sheets {
            let p = (d.at.n as usize).min(l.sheets.len());
            let made = self.add_sheet(l, p.saturating_sub(1))?;
            if p == 0 {
                self.move_sheet(l, made, 0)?;
            }
            if let Some(n) = d.name.as_deref().filter(|n| *n != l.sheets[p].name && self.is_valid_name(l, Some(p), n).is_ok()) {
                self.rename(l, p, n)?;
            }
            return self.with_track(l, |t, l| {
                t.cut(Cut { p: p as u32, ..cut });
                let n = t.names.len();
                Arc::make_mut(&mut t.names).insert(p.min(n), l.sheets[p].name.clone());
            });
        }
        let en = if d.axis == Axis::Rows { Axis2::Rows } else { Axis2::Columns };
        let i = d.sheet.n as usize;
        let mut left = d.n;
        while left > 0 {
            let n = left.min(100_000);
            self.insert(l, i, en, d.at.n, n as i64)?;
            left -= n;
        }
        self.cut_and_rewrite(l, cut, Some(&Op::Shift { axis: en, en: d.at.n, n: d.n as i64 }))
    }
    fn reject_move(&mut self, l: &mut Workbook, id: u32, m: &Moved) -> R<()> {
        let (Some((i, from)), Some((j, to))) = (m.from.whole(), m.to.whole()) else { return Err(TOUCHED.into()) };
        let same = |a: Range, b: Range| (a.f1 - a.f0, a.c1 - a.c0) == (b.f1 - b.f0, b.c1 - b.c0);
        if !m.from.blocked.is_empty() || !m.to.blocked.is_empty() || !same(from, to) {
            return Err(TOUCHED.into());
        }
        // What there is where they were would be lost.
        let h = &l.sheets[i];
        if h.in_range(from).any(|(f, c)| (c.kind != crate::Kind::Blank || c.formula) && !(i == j && to.contains(f, c.col as u32))) {
            return Err(TOUCHED.into());
        }
        let clip = Editor::copy(l, j, to, String::new(), true);
        // A cell that was not there had the format of its row or its column, and still has it.
        let h = &l.sheets[i];
        let (df, dc) = (to.f0 as i64 - from.f0 as i64, to.c0 as i64 - from.c0 as i64);
        let bare = (from.f0..=from.f1).take(if super::record::few(from) { usize::MAX } else { 0 }).flat_map(|f| (from.c0..=from.c1).map(move |c| (f, c))).filter(|(f, c)| {
            let x = l.sheets[j].cell((*f as i64 + df) as u32, (*c as i64 + dc) as u32);
            x.is_none_or(|x| x.style == 0 && x.kind == crate::Kind::Blank && !x.formula) && !(i == j && to.contains(*f, *c)) && h.style(*f, *c) != 0
        });
        let bare: Vec<_> = bare.map(|(f, c)| (f, c, None, Some(h.style(f, c)))).collect();
        // Pasting refuses to cut merged cells, but they were taken from them.
        let cut = |m: &Range| intersect(*m, from).is_some() && !crate::areas::inside(*m, from) && !(i == j && crate::areas::inside(*m, to));
        let around: Vec<Range> = h.merged.iter().filter(|m| cut(m)).copied().collect();
        if !around.is_empty() {
            Arc::make_mut(&mut l.sheets[i]).merged.retain(|m| !cut(m));
            self.k[i].merged = true;
        }
        self.paste(l, i, from, &clip, false)?;
        if !around.is_empty() {
            Arc::make_mut(&mut l.sheets[i]).merged.extend(around);
            self.k[i].merged = true;
        }
        if !bare.is_empty() {
            self.change_unrecorded(l, vec![(i, bare)])?;
        }
        self.with_track(l, |t, l| {
            let (df, dc) = (from.f0 as i64 - to.f0 as i64, from.c0 as i64 - to.c0 as i64);
            let op = if i == j { Op::Move { de: to, df, dc, areas: false } } else { Op::Send { de: to, df, dc, to: l.sheets[i].name.clone(), own: false } };
            t.carry_back(id, (i, from), (j, to));
            t.rewrite(j, &l.sheets[j].name, &op);
        })
    }
    /// The cells, the sizes and the merged cells that are there again.
    fn pour(&mut self, l: &mut Workbook) -> R<()> {
        type Items = std::collections::BTreeMap<usize, Vec<Item>>;
        let (cells, looks, merged) = self.with_track(l, |t, _| {
            let mut cells: Items = Default::default();
            Arc::make_mut(&mut t.ghosts).retain(|g| match g.at.now() {
                Some((i, f, c)) => {
                    cells.entry(i).or_default().push((f, c, (!g.was.is_covered()).then(|| g.was.content()), Some(g.was.style)));
                    false
                }
                None => true,
            });
            let mut looks = vec![];
            Arc::make_mut(&mut t.looks).retain(|x| {
                let now = x.sheet.gone == 0 && x.line.gone == 0;
                if now {
                    looks.push(*x);
                }
                !now
            });
            let mut merged = vec![];
            Arc::make_mut(&mut t.merged).retain(|x| match x.rect.now().filter(|_| x.under == 0 && !x.rect.rows.iter().chain(&x.rect.cols).any(|s| s.line.gone != 0)) {
                Some(r) => {
                    merged.push((r, x.alone));
                    false
                }
                None => true,
            });
            t.weigh();
            (cells, looks, merged)
        })?;
        for x in looks {
            self.give_look(l, x);
        }
        let cells: Vec<_> = cells.into_iter().map(|(i, mut v)| {
            v.sort_unstable_by_key(|x| (x.0, x.1));
            (i, v)
        }).collect();
        if !cells.is_empty() {
            self.change_unrecorded(l, cells)?;
        }
        // The last ones may be what was left of others.
        for ((i, r), alone) in merged.into_iter().rev() {
            let h = Arc::make_mut(&mut l.sheets[i]);
            let n = h.merged.len();
            h.merged.retain(|m| intersect(*m, r).is_none());
            // One that was left smaller and has been separated since then is no longer wanted.
            if alone || h.merged.len() < n {
                h.merged.push(r);
                self.k[i].merged = true;
            }
        }
        Ok(())
    }
    fn give_look(&mut self, l: &mut Workbook, x: Look) {
        let (i, n) = (x.sheet.n as usize, x.line.n);
        let h = Arc::make_mut(&mut l.sheets[i]);
        let usual = crate::edit::USUAL;
        if x.axis == Axis::Columns {
            match x.size {
                Some(w) => h.width.set(n, n, w),
                None => h.width.clear(n, n),
            }
            self.k[i].cols.push((n, n, Some(x.size.unwrap_or(usual)), None));
            if h.column_style(n) != x.style {
                let mut v: Vec<(u32, u32, u16)> = h.col_styles.iter().flat_map(|e| [(e.0, e.1.min(n.wrapping_sub(1)), e.2), (e.0.max(n + 1), e.1, e.2)]).filter(|e| e.0 <= e.1 && !(n == 0 && e.0 == 0)).collect();
                v.extend(x.style.map(|s| (n, n, s)));
                v.sort_unstable();
                h.col_styles = v;
                self.k[i].cols.push((n, n, None, Some(x.style.unwrap_or(0))));
            }
            return;
        }
        if n >= MAX_ROWS {
            return;
        }
        if let Some(t) = x.size {
            let shown = x.shown.or_else(|| h.height.own(n).filter(|t| *t > 0.)).filter(|_| t == 0.);
            match shown {
                Some(t) => drop(h.previous_heights.insert(n, t)),
                None if t != 0. => drop(h.previous_heights.remove(&n)),
                None => {}
            }
            h.height.set(n, n, t);
            self.k[i].rows.entry(n).or_default().0 = Some((t, x.fixed));
            if let (true, Err(k)) = (x.fixed, h.fixed_heights.binary_search(&n)) {
                h.fixed_heights.insert(k, n);
            }
        }
        if x.style.is_some() {
            match h.rows.binary_search_by_key(&n, |r| r.num) {
                Ok(k) => h.rows[k].set_style(x.style),
                Err(k) => h.rows.insert(k, Row::new(n, 0, x.style)),
            }
            self.k[i].rows.entry(n).or_default().1 = true;
        }
    }
    /// The formulas whose cells are there again say what they said, unless somebody has changed them.
    fn give_back_formulas(&mut self, l: &mut Workbook) -> R<()> {
        let (live, names) = self.with_track(l, |t, l| {
            let mut names = vec![];
            if t.kept.is_empty() {
                return (vec![], names);
            }
            let mut kept = std::mem::take(&mut t.kept);
            let ghosts: HashMap<Spot, usize> = t.ghosts.iter().enumerate().map(|(k, g)| (g.at, k)).collect();
            let mut live: std::collections::BTreeMap<usize, Vec<Item>> = Default::default();
            Arc::make_mut(&mut kept).retain_mut(|x| {
                let (home, has, place) = match &x.home {
                    Home::Was(id) => {
                        let Some(k) = t.place(*id) else { return false };
                        let What::Cell { at, was, .. } = &t.list[k].what else { return false };
                        (at.sheet, was.formula.as_deref().map(String::from), k)
                    }
                    Home::Cell(s) => match s.now() {
                        Some((i, f, c)) => (s.sheet, l.sheets.get(i).and_then(|h| h.formula(f, c)), 0),
                        None => {
                            let Some(k) = ghosts.get(s) else { return false };
                            (s.sheet, t.ghosts[*k].was.formula.as_deref().map(String::from), *k)
                        }
                    },
                    Home::Name(_, Some(h)) if h.gone != 0 => return true,
                    Home::Name(n, h) => {
                        let Some(k) = l.names.iter().position(|x| x.name == **n && x.sheet == h.map(|h| h.n as usize)) else { return false };
                        (refs::DEAD, Some(l.names[k].formula.clone()), k)
                    }
                };
                if has.as_deref() != Some(&*x.now) {
                    return false;
                }
                // Without one of its ends, it goes on from the sheet next to it.
                if x.pieces.iter().any(|p| matches!(p, refs::Piece::Span(a, b, _) if a.gone != 0 || b.gone != 0)) {
                    return true;
                }
                let new = t.written(&x.pieces, home);
                if *new == *x.now {
                    return true;
                }
                x.now = new.as_str().into();
                match &x.home {
                    Home::Name(..) => names.push(crate::Name { formula: new, ..l.names[place].clone() }),
                    Home::Was(_) => {
                        if let What::Cell { was, .. } = &mut Arc::make_mut(&mut t.list[place]).what {
                            was.formula = Some(new.into());
                        }
                    }
                    Home::Cell(s) => match s.now() {
                        Some((i, f, c)) => {
                            live.entry(i).or_default().push((f, c, Some(Content::rewritten(new)), None));
                        }
                        None => Arc::make_mut(&mut t.ghosts)[place].was.formula = Some(new.into()),
                    },
                }
                true
            });
            t.kept = kept;
            t.tidy();
            t.touched();
            (live.into_iter().map(|(i, mut v)| {
                v.sort_unstable_by_key(|x| (x.0, x.1));
                (i, v)
            }).collect::<Vec<_>>(), names)
        })?;
        for n in names {
            self.write_names(l, Some(&(n.name.clone(), n.sheet)), Some(&n))?;
            self.recompute_names(l, &[Some(&n.name)]);
        }
        if !live.is_empty() {
            self.change_unrecorded(l, live)?;
        }
        Ok(())
    }
}
impl What {
    /// Where to look to see it: of what was deleted, where it was.
    pub fn shown(&self) -> Option<(usize, Range)> {
        let all = whole_lines;
        match self {
            What::Cell { at, .. } => at.now().map(|(i, f, c)| (i, Range::single(f, c))),
            What::Insert { axis: Axis::Sheets, spans, .. } => ends(spans).map(|(a, _)| (a as usize, Range::single(0, 0))),
            What::Insert { axis, sheet, spans } => ends(spans).filter(|_| sheet.gone == 0).map(|(a, b)| (sheet.n as usize, all(*axis, a, b))),
            What::Delete(d) if d.at.gone != 0 || d.axis != Axis::Sheets && d.sheet.gone != 0 => None,
            What::Delete(d) if d.axis == Axis::Sheets => Some((d.at.n.saturating_sub(1) as usize, Range::single(0, 0))),
            What::Delete(d) => Some((d.sheet.n as usize, all(d.axis, d.at.n, d.at.n))),
            // Of one that can no longer be undone, the place may be of other cells now.
            What::Move(m) if m.to.blocked.contains(&NEVER) => None,
            What::Move(m) => m.to.now(),
            What::Rejection => None,
        }
    }
}
