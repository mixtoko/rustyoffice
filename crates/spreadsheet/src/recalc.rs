//! Which formulas have to be computed again after a change, and in what order.
use crate::areas::intersect;
use crate::arrays::{Array, Fill};
use crate::places::Places;
use crate::parse::{bbox, compile_cell, deps, Deps, Corner, Expr};
use crate::eval::{Ctx, Value};
use crate::{Cell, Formula, Sheet, Workbook, Range, Kind};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Sheet, row and column.
pub type Pos = (usize, u32, u32);

/// Cells per column, to know quickly whether there is any inside a range.
#[derive(Default, Debug)]
struct Map(BTreeMap<u32, BTreeSet<u32>>);
#[derive(Default, Debug)]
pub struct Maps {
    sheets: Vec<Map>,
    /// Arrays of many cells, whole.
    wide: Vec<Places>,
}
/// From this number of cells an array is not written down cell by cell.
const MANY: u64 = 1_000;
impl Maps {
    pub(crate) fn put(&mut self, (h, f, c): Pos) {
        if self.sheets.len() <= h {
            self.sheets.resize_with(h + 1, Default::default);
        }
        self.sheets[h].0.entry(c).or_default().insert(f);
    }
    fn remove(&mut self, (h, f, c): Pos) {
        let Some(m) = self.sheets.get_mut(h) else { return };
        if let Some(s) = m.0.get_mut(&c) {
            s.remove(&f);
            if s.is_empty() {
                m.0.remove(&c);
            }
        }
    }
    fn put_wide(&mut self, h: usize, r: Range) {
        if self.wide.len() <= h {
            self.wide.resize_with(h + 1, Default::default);
        }
        self.wide[h].insert(r);
    }
    fn remove_wide(&mut self, h: usize, r: Range) {
        if let Some(w) = self.wide.get_mut(h) {
            w.remove(r);
        }
    }
    pub(crate) fn any_found(&self, h: usize, g: &Range) -> Option<(u32, u32)> {
        // The corner of an array stands for all of it.
        if let Some(x) = self.wide.get(h).and_then(|w| w.find(*g, |_| true)) {
            return Some((x.f0, x.c0));
        }
        self.sheets.get(h)?.0.range(g.c0..=g.c1).find_map(|(c, s)| s.range(g.f0..=g.f1).next().map(|f| (*f, *c)))
    }
}

fn move_to(e: &Corner, df: i64, dc: i64) -> Corner {
    let m = |x: u32, d: i64, fixed: bool, max: u32| if fixed { x } else { (x as i64 + d).clamp(0, max as i64 - 1) as u32 };
    (m(e.0, dc, e.1, crate::MAX_COLS), e.1, m(e.2, df, e.3, crate::MAX_ROWS), e.3)
}

/// The cells that a formula reads with one reference: in one sheet, or in all from one to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Read {
    pub(crate) sheets: (usize, usize),
    pub(crate) range: Range,
}
impl Read {
    /// One of those cells that is in `m`.
    pub(crate) fn any_found(&self, m: &Maps) -> Option<Pos> {
        (self.sheets.0..=self.sheets.1).find_map(|h| m.any_found(h, &self.range).map(|x| (h, x.0, x.1)))
    }
    pub(crate) fn reads(&self, h: usize) -> bool {
        (self.sheets.0..=self.sheets.1).contains(&h)
    }
    fn count(&self) -> u64 {
        (self.sheets.1 - self.sheets.0 + 1) as u64
    }
}

/// Computes dependencies without repeating the analysis of shared formulas.
#[derive(Default)]
pub(crate) struct Reader {
    templates: HashMap<(usize, u32), Option<Deps>>,
}
impl Reader {
    /// What a formula reads of one sheet.
    pub(crate) fn ranges(&mut self, l: &Workbook, p: Pos, sheet: usize) -> Vec<Range> {
        self.read(l, p).0.into_iter().filter(|r| (r.sheets.0..=r.sheets.1).contains(&sheet)).map(|r| r.range).collect()
    }
    fn read(&mut self, l: &Workbook, (h, f, c): Pos) -> (Vec<Read>, bool) {
        let sheet = &l.sheets[h];
        let k = sheet.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1));
        let de = |d: &Deps, df: i64, dc: i64| {
            let at = |a: &Corner, b: &Corner| bbox(&move_to(a, df, dc), &move_to(b, df, dc));
            let one = d.ranges.iter().map(|(h, a, b)| Read { sheets: (*h, *h), range: at(a, b) });
            (one.chain(d.spans.iter().map(|(x, y, a, b)| Read { sheets: (*x, *y), range: at(a, b) })).collect(), d.always)
        };
        if let Ok(Formula::Shared(on)) = k.map(|k| &sheet.formulas[k].2) {
            if let Some((bf, bc, t)) = sheet.bases.get(on) {
                let p = self.templates.entry((h, *on)).or_insert_with(|| {
                    let mut d = Deps::default();
                    deps(l, h, (*bf, *bc as u32), t, 0, &mut d);
                    (!d.row).then_some(d)
                });
                if let Some(d) = p {
                    return de(d, f as i64 - *bf as i64, c as i64 - *bc as i64);
                }
            }
        }
        let mut d = Deps::default();
        // Own formulas are read in place: copying each one was a good part of the time.
        if let Ok(Formula::Own(t)) = k.map(|k| &sheet.formulas[k].2) {
            deps(l, h, (f, c), t, 0, &mut d);
        } else if let Some(t) = sheet.formula(f, c) {
            deps(l, h, (f, c), &t, 0, &mut d);
        }
        de(&d, 0, 0)
    }
}

/// Cell before a change, for undo.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub pos: Pos,
    pub(crate) cell: Option<Cell>,
    pub(crate) formula: Option<Formula>,
    pub(crate) no_value: bool,
    /// The array that starts there.
    pub(crate) array: Option<Box<Array>>,
}

impl Sheet {
    pub(crate) fn snapshot(&self, pos: Pos) -> Snapshot {
        let (_, f, c) = pos;
        let k = self.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1));
        Snapshot { pos, cell: self.cell(f, c).copied(), formula: k.ok().map(|k| self.formulas[k].2.clone()), no_value: self.no_value.contains(&(f, c)), array: self.arrays.at(f, c).map(|a| Box::new(*a)) }
    }
    /// The formula of a cell as it is kept.
    pub(crate) fn formula_at(&self, f: u32, c: u32) -> Option<&Formula> {
        let k = self.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1)).ok()?;
        Some(&self.formulas[k].2)
    }
    pub(crate) fn cell_mut(&mut self, f: u32, c: u32) -> Option<&mut Cell> {
        let i = self.row_index(f)?;
        let k = self.row_range(i).binary_search_by_key(&c, |x| x.col as u32).ok()?;
        self.own_row(i);
        let begin = self.rows[i].begin as usize;
        Some(&mut self.cells[begin + k])
    }
    pub(crate) fn save_text(&mut self, t: &str) -> u64 {
        let a = self.texts.len();
        self.texts.push_str(t);
        (a as u64) << 24 | (t.len() as u64).min(0xFF_FFFF)
    }
    /// A result as a cell keeps it.
    fn stored(&mut self, v: Value) -> (Kind, u64) {
        match v {
            Value::Num(n) => (Kind::Num, n.to_bits()),
            Value::Empty => (Kind::Num, 0f64.to_bits()),
            Value::Log(b) => (Kind::Bool, b as u64),
            Value::Error(e) => (Kind::Error, e as u64),
            Value::Txt(t) => (Kind::Inline, self.save_text(&t)),
        }
    }
    /// Whether a cell has that already.
    fn same_value(&self, x: Cell, kind: Kind, datum: u64) -> bool {
        let text = |d: u64| self.texts.get((d >> 24) as usize..(d >> 24) as usize + (d & 0xFF_FFFF) as usize);
        x.kind == kind && (x.datum == datum || kind == Kind::Inline && text(x.datum) == text(datum))
    }
    pub(crate) fn set_value(&mut self, f: u32, c: u32, v: Value) {
        let (kind, datum) = self.stored(v);
        if let Some(x) = self.cell_mut(f, c) {
            (x.kind, x.datum) = (kind, datum);
        }
        self.no_value.remove(&(f, c));
    }
}

/// A formula waiting to be computed.
pub(crate) struct Node {
    pub(crate) e: Option<Expr>,
    pub(crate) refs: Vec<Read>,
    /// Array formula: the cells it fills.
    pub(crate) matrix: Option<Array>,
}
fn large(g: &Range) -> bool {
    area(g) > MAX_ARRAY
}
/// Reads the given formulas, in the same order. After `max` bytes of text the rest are left
/// without expression: a small file can ask for enormous shared formulas.
pub(crate) fn read_formulas(l: &Workbook, what: &[Pos], max: usize) -> Vec<Option<Node>> {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let written = AtomicUsize::new(0);
    let read = |v: &[Pos]| -> Vec<Option<Node>> {
        let mut reader = Reader::default();
        v.iter()
            .map(|p| {
                let h = &l.sheets[p.0];
                let t = if written.load(Relaxed) > max { None } else { h.formula(p.1, p.2) };
                written.fetch_add(t.as_ref().map_or(0, |t| t.len()), Relaxed);
                let matrix = h.arrays.at(p.1, p.2).copied();
                let refs = reader.read(l, *p).0;
                let e = t.filter(|_| !matrix.is_some_and(|a| a.fill == Fill::Table || !a.is_dynamic() && large(&a.range))).and_then(|t| compile_cell(&t));
                Some(Node { e, refs, matrix })
            })
            .collect()
    };
    // Two threads and no more: expressions are many small allocations, and the app keeps malloc
    // at two arenas to use less memory. Below this, starting one costs as much as it saves.
    if what.len() >= 4_000 {
        let (a, b) = what.split_at(what.len() / 2);
        let parts = std::thread::scope(|s| {
            let b = s.spawn(|| read(b));
            let mut a = read(a);
            a.extend(b.join().ok()?);
            Some(a)
        });
        // Over the limit, which ones are left out must not depend on the threads.
        if let Some(v) = parts.filter(|_| written.load(Relaxed) <= max) {
            return v;
        }
        written.store(0, Relaxed);
    }
    read(what)
}

/// Cells of an array formula that are computed; bigger ones keep what was stored.
const MAX_ARRAY: u64 = 100_000;
/// Cells of a dynamic array: a whole column.
const MAX_SPILL: u64 = 1 << 20;
/// Cells read and new text, for the whole calculation.
pub(crate) const MAX_WORK: u64 = 200_000_000;
const MAX_NEW: usize = 64 << 20;
/// Times an array can change size, and rounds of arrays that change others.
const MAX_TIMES: u32 = 20;
const MAX_ROUNDS: u32 = 100;
/// Formulas computed again in those rounds, besides some times the ones there were.
const MAX_AGAIN: usize = 200_000;
/// Cells moved to make room for the arrays before doing it for many at once.
const MAX_MOVED: usize = 4_000_000;

fn cells(g: Range) -> impl Iterator<Item = (u32, u32)> {
    (g.f0..=g.f1).flat_map(move |f| (g.c0..=g.c1).map(move |c| (f, c)))
}

/// What a calculation keeps from one round to the next.
#[derive(Default)]
struct Run {
    work: u64,
    new: usize,
    moved: usize,
    /// Some array has been put again, and its cells may be twice in `photos`.
    laid: bool,
    photos: Vec<Snapshot>,
    /// Times each array has changed size.
    times: HashMap<Pos, u32>,
    /// Arrays that read what they fill or do not settle: they are circular.
    circular: HashSet<Pos>,
}
/// The result of an array on its way to its cells. No values: it cannot be computed.
struct Laid {
    p: Pos,
    size: (u32, u32),
    values: Option<Vec<Value>>,
}

/// Computes the given formulas, each one after those it needs. Those that cannot be
/// computed are left showing the formula. Returns how the ones that change were before.
pub fn complete(l: &mut Workbook, what: &[Pos]) -> Vec<Snapshot> {
    complete_with(l, what, None).0
}
/// The same with the graph of the workbook, if there is one. Also returns the ranges that
/// arrays have taken or left.
pub(crate) fn complete_with(l: &mut Workbook, what: &[Pos], graph: Option<&Graph>) -> (Vec<Snapshot>, Vec<Pos>) {
    if l.calculation.iterate {
        if let Some(r) = crate::calculation::repeated(l, what, graph, &settle) {
            return r;
        }
    }
    settle(l, what, graph)
}
fn settle(l: &mut Workbook, what: &[Pos], graph: Option<&Graph>) -> (Vec<Snapshot>, Vec<Pos>) {
    let mut run = Run::default();
    let mut deltas = pass(l, what, &mut run);
    let mut more: Vec<Pos> = vec![];
    if !deltas.is_empty() {
        // Whoever reads the cells that an array takes or leaves, and the arrays waiting for them.
        let own = if graph.is_none() { Some(Graph::new(l)) } else { None };
        let graph = graph.or(own.as_ref());
        // A long chain settles in a few rounds; those of many are only in a file made for it.
        let again = MAX_AGAIN + 4 * what.len();
        let mut last = false;
        for k in 0.. {
            let free = waiting(l, &deltas);
            deltas.extend(free.iter().map(|p| (p.0, Range::single(p.1, p.2))));
            let mut next = graph.map(|g| g.reach(l, &deltas, false)).unwrap_or_default();
            next.extend(free);
            next.sort_unstable();
            next.dedup();
            if next.is_empty() {
                break;
            }
            if k == MAX_ROUNDS || more.len() > again {
                last = true;
                run.circular.extend(next.iter().copied());
            }
            deltas = pass(l, &next, &mut run);
            more.extend(next);
            if deltas.is_empty() || last {
                break;
            }
        }
    }
    if run.laid || !more.is_empty() {
        // The first photo of each cell is the one that counts.
        let mut seen = HashSet::new();
        run.photos.retain(|f| seen.insert(f.pos));
    }
    (run.photos, more)
}
/// Blocked arrays that wanted some of those cells.
pub(crate) fn waiting(l: &Workbook, what: &[(usize, Range)]) -> Vec<Pos> {
    let mut r = vec![];
    for (i, h) in l.sheets.iter().enumerate().filter(|x| x.1.arrays.blocked().next().is_some()) {
        let what: Places = what.iter().filter(|x| x.0 == i).map(|x| x.1).collect();
        for a in h.arrays.blocked() {
            if a.wants().is_some_and(|w| what.touch(w)) {
                r.push((i, a.range.f0, a.range.c0));
            }
        }
    }
    r
}
/// The cells that only one of two ranges with the same corner has.
fn difference(a: Range, b: Range) -> Vec<Range> {
    let mut r = vec![];
    for (a, b) in [(a, b), (b, a)] {
        if a.f1 > b.f1 {
            r.push(Range { f0: b.f1 + 1, ..a });
        }
        if a.c1 > b.c1 {
            r.push(Range { c0: b.c1 + 1, f1: a.f1.min(b.f1), ..a });
        }
    }
    r
}

/// One round: the given formulas in the order they need each other. Returns the cells that
/// arrays have taken or left meanwhile.
fn pass(l: &mut Workbook, what: &[Pos], run: &mut Run) -> Vec<(usize, Range)> {
    // `bad` are the ones that cannot be computed; whatever depends on them cannot either.
    let (mut pending, mut bad) = (Maps::default(), Maps::default());
    let mut order = what.to_vec();
    order.sort_unstable();
    order.dedup();
    let mut nodes = read_formulas(l, &order, MAX_NEW);
    let find = |p: &Pos| order.binary_search(p).ok();
    // Cells of an array formula that are not the first one: they wait for that one.
    let mut anchors: HashMap<Pos, Pos> = HashMap::new();
    for (p, n) in order.iter().zip(&nodes) {
        let matrix = n.as_ref().and_then(|n| n.matrix).filter(|a| a.is_dynamic() || !large(&a.range)).map(|a| a.range);
        if let Some(g) = matrix.filter(|g| area(g) > MANY) {
            pending.put_wide(p.0, g);
        } else {
            for (f, c) in matrix.iter().flat_map(|g| cells(*g)).skip(1) {
                anchors.insert((p.0, f, c), *p);
                pending.put((p.0, f, c));
            }
        }
        pending.put(*p);
    }
    for (i, h) in l.sheets.iter().enumerate() {
        for (f, c) in &h.no_value {
            if find(&(i, *f, *c)).is_none() {
                bad.put((i, *f, *c));
            }
        }
    }
    let cache = crate::eval::Cache::default();
    let mut on_stack: HashSet<Pos> = HashSet::new();
    let (mut deltas, mut later): (Vec<(usize, Range)>, Vec<Laid>) = (vec![], vec![]);
    for start in &order {
        let mut stack = vec![*start];
        while let Some(&p) = stack.last() {
            let Some(n) = find(&p).and_then(|i| nodes[i].as_ref()) else {
                stack.pop();
                continue;
            };
            on_stack.insert(p);
            run.work += n.refs.iter().map(Read::count).sum::<u64>();
            let mut bad_one = n.e.is_none() || run.work > MAX_WORK || run.new > MAX_NEW || run.circular.contains(&p) || n.refs.iter().any(|r| r.any_found(&bad).is_some());
            if !bad_one {
                if let Some(k) = n.refs.iter().find_map(|r| r.any_found(&pending)) {
                    let k = anchors.get(&k).copied().unwrap_or(k);
                    if !on_stack.contains(&k) {
                        stack.push(k);
                        continue;
                    }
                    // Circular reference.
                    bad_one = true;
                }
            }
            // Nearly all the formulas have one value: it does not need a list.
            let (mut res, mut alone) = (None, None);
            let (array, dynamic) = (n.matrix.is_some(), n.matrix.is_some_and(|a| a.is_dynamic()));
            let wants = n.matrix.and_then(|a| a.wants());
            let g = n.matrix.map(|a| a.range).filter(|g| dynamic || !large(g)).unwrap_or(Range::single(p.1, p.2));
            let mut size = (g.f1 - g.f0 + 1, g.c1 - g.c0 + 1);
            if let Some(e) = n.e.as_ref().filter(|_| !bad_one) {
                let mut x = Ctx::new(l, &l.sheets[p.0], (p.1, p.2), (p.1, p.2));
                x.pending_items = Some(&pending);
                x.cache = Some(&cache);
                x.is_array.set(n.matrix.is_some());
                res = if dynamic {
                    x.own = Some(g);
                    x.compute_spill(e).map(|(f, c, v)| {
                        size = (f as u32, c as u32);
                        v
                    })
                } else if n.matrix.is_some() {
                    x.compute_array(e, size.0 as usize, size.1 as usize)
                } else {
                    x.compute(e).map(|v| {
                        alone = Some(v);
                        vec![]
                    })
                };
                run.work += x.count.cells.get();
                if n.matrix.is_some() {
                    // Writing them down costs more than reading them.
                    run.work += size.0 as u64 * size.1 as u64 * 8;
                }
                if let Some(k) = x.count.is_missing.get().map(|k| anchors.get(&k).copied().unwrap_or(k)).filter(|k| !on_stack.contains(k)) {
                    stack.push(k);
                    continue;
                }
            }
            // It would read the cells it fills.
            let to = Range { f1: p.1.saturating_add(size.0 - 1), c1: p.2.saturating_add(size.1 - 1), f0: p.1, c0: p.2 };
            if dynamic && res.is_some() && !to.is_single() && n.refs.iter().any(|r| r.reads(p.0) && intersect(r.range, to).is_some()) {
                res = None;
            }
            stack.pop();
            on_stack.remove(&p);
            find(&p).into_iter().for_each(|i| nodes[i] = None);
            if area(&g) > MANY {
                pending.remove_wide(p.0, g);
                pending.remove(p);
                cache.invalidate_range(p.0, g);
            } else {
                for (f, c) in cells(g) {
                    pending.remove((p.0, f, c));
                    cache.invalidate((p.0, f, c));
                }
            }
            if res.is_none() {
                if area(&g) > MANY {
                    bad.put_wide(p.0, g);
                } else {
                    cells(g).for_each(|(f, c)| bad.put((p.0, f, c)));
                }
            }
            // An array that changes size, or one from a file with cells missing.
            let settled = if res.is_none() { g.is_single() && wants.is_none() } else { to == g };
            if dynamic && (!settled || missing(&l.sheets[p.0], g)) || array && !dynamic && res.is_some() && missing(&l.sheets[p.0], g) {
                let x = Laid { p, size, values: res };
                run.moved += l.sheets[p.0].cells.len();
                if run.moved < MAX_MOVED {
                    let from = deltas.len();
                    lay(l, vec![x], run, &mut deltas);
                    for (h, r) in &deltas[from..] {
                        cache.invalidate_range(*h, *r);
                    }
                } else {
                    later.push(x);
                }
                continue;
            }
            match res {
                Some(v) => {
                    for ((f, c), v) in cells(g).zip(alone.into_iter().chain(v)) {
                        let h = &l.sheets[p.0];
                        let same = !h.no_value.contains(&(f, c)) && crate::eval::cell_value(l, h, f, c) == if v == Value::Empty { Value::Num(0.) } else { v.clone() };
                        if !same {
                            if let Value::Txt(t) = &v {
                                run.new += t.len();
                            }
                            run.photos.push(h.snapshot((p.0, f, c)));
                            Arc::make_mut(&mut l.sheets[p.0]).set_value(f, c, v);
                        }
                    }
                }
                None => run.photos.extend(no_result(l, p)),
            }
        }
    }
    if !later.is_empty() {
        lay(l, later, run, &mut deltas);
    }
    deltas
}
fn area(g: &Range) -> u64 {
    (g.f1 - g.f0 + 1) as u64 * (g.c1 - g.c0 + 1) as u64
}
fn missing(h: &Sheet, g: Range) -> bool {
    !g.is_single() && (h.in_range(g).count() as u64) < area(&g)
}

/// Puts the results of arrays in their cells, taking and leaving the ones it takes.
fn lay(l: &mut Workbook, batch: Vec<Laid>, run: &mut Run, deltas: &mut Vec<(usize, Range)>) {
    run.laid = true;
    let mut by: BTreeMap<usize, Vec<Laid>> = BTreeMap::new();
    batch.into_iter().for_each(|x| by.entry(x.p.0).or_default().push(x));
    for (i, batch) in by {
        let several = batch.len() > 1;
        let books = &l.books;
        let h = Arc::make_mut(&mut l.sheets[i]);
        let mut items: Vec<(u32, u32, Option<Cell>, Option<Formula>)> = vec![];
        for Laid { p, size, values } in batch {
            let Some(mut a) = h.arrays.at(p.1, p.2).copied() else { continue };
            let (old, was) = (a.range, a.wanted);
            let computed = values.is_some();
            let mut values = values.unwrap_or_default();
            a.wanted = None;
            if !a.is_dynamic() {
            } else if !computed {
                a.range = Range::single(p.1, p.2);
            } else {
                let to = Range { f0: p.1, c0: p.2, f1: p.1.saturating_add(size.0 - 1), c1: p.2.saturating_add(size.1 - 1) };
                let fits = to.f1 < crate::MAX_ROWS && to.c1 < crate::MAX_COLS && area(&to) <= MAX_SPILL;
                run.work += (h.merged.len() + h.tables.len() + h.pivots.len()) as u64;
                if to.is_single() || fits && !h.obstacle(old, to) {
                    a.range = to;
                } else {
                    a.range = Range::single(p.1, p.2);
                    a.wanted = Some(size);
                    values = vec![Value::Error(crate::eval::SPILL)];
                }
            }
            if a.range != old {
                let n = run.times.entry(p).or_default();
                *n += 1;
                if *n > MAX_TIMES {
                    run.circular.insert(p);
                }
                if several {
                    deltas.extend([(i, old), (i, a.range)]);
                } else {
                    deltas.extend(difference(old, a.range).into_iter().map(|r| (i, r)));
                }
            }
            let moved = a.range != old;
            let before = h.snapshot(p);
            if a.range != old || a.wanted != was {
                run.photos.push(before.clone());
                h.arrays.set((p.1, p.2), Some(a));
            }
            for (f, c) in cells(old).filter(|q| !a.range.contains(q.0, q.1)) {
                let Some(x) = h.cell(f, c).copied() else { continue };
                run.photos.push(h.snapshot((i, f, c)));
                h.no_value.remove(&(f, c));
                items.push((f, c, (x.style != 0).then_some(Cell { kind: Kind::Blank, datum: 0, formula: false, ..x }), None));
            }
            if !computed {
                run.photos.extend(no_result_in(h, books, p, a.range));
                continue;
            }
            let mut changed = false;
            for ((f, c), v) in cells(a.range).zip(values) {
                let photo = h.snapshot((i, f, c));
                h.no_value.remove(&(f, c));
                let own = (f, c) == (p.1, p.2);
                let style = photo.cell.map_or_else(|| h.style(f, c), |x| x.style);
                if let Value::Txt(t) = &v {
                    run.new += t.len();
                }
                let (kind, datum) = h.stored(v);
                changed |= photo.no_value || !photo.cell.is_some_and(|x| h.same_value(x, kind, datum));
                let cell = Cell { datum, col: c as u16, style, kind, formula: own && photo.formula.is_some() };
                let formula = photo.formula.clone().filter(|_| own);
                run.photos.push(photo);
                items.push((f, c, Some(cell), formula));
            }
            // Those that read it have been computed before.
            if several && changed && !moved {
                deltas.push((i, a.range));
            }
        }
        h.set_many(items);
    }
}

/// Leaves the cell showing its formula.
pub(crate) fn no_result(l: &mut Workbook, p: Pos) -> Vec<Snapshot> {
    let h = &l.sheets[p.0];
    if h.no_value.contains(&(p.1, p.2)) || h.cell(p.1, p.2).is_none_or(|x| !x.formula) {
        return vec![];
    }
    let g = h.arrays.at(p.1, p.2).map_or(Range::single(p.1, p.2), |a| a.range);
    no_result_in(Arc::make_mut(&mut l.sheets[p.0]), &l.books, p, g)
}
fn no_result_in(h: &mut Sheet, books: &crate::books::Books, p: Pos, g: Range) -> Vec<Snapshot> {
    if h.no_value.contains(&(p.1, p.2)) {
        return vec![];
    }
    let mut v = vec![h.snapshot(p)];
    let t = format!("={}", h.formula(p.1, p.2).map(|t| books.local(&t)).unwrap_or_default());
    let others: Vec<(u32, u32)> = if g.is_single() { vec![] } else { h.in_range(g).map(|(f, c)| (f, c.col as u32)).filter(|q| *q != (p.1, p.2)).collect() };
    v.extend(others.iter().map(|q| h.snapshot((p.0, q.0, q.1))));
    let d = h.save_text(&t);
    if let Some(x) = h.cell_mut(p.1, p.2) {
        (x.kind, x.datum) = (Kind::Inline, d);
    }
    h.no_value.insert((p.1, p.2));
    // The rest of an array formula no longer has a trustworthy value either.
    for q in others {
        if let Some(x) = h.cell_mut(q.0, q.1) {
            (x.kind, x.datum) = (Kind::Blank, 0);
        }
    }
    v
}

/// A cell in 64 bits: sheet, row (20 bits) and column (14 bits). Sorts like `Pos`.
fn key((h, f, c): Pos) -> u64 {
    (h as u64) << 34 | (f.min(crate::MAX_ROWS - 1) as u64) << 14 | c.min(crate::MAX_COLS - 1) as u64
}
fn from_key(k: u64) -> Pos {
    ((k >> 34) as usize, (k >> 14 & 0xF_FFFF) as u32, (k & 0x3FFF) as u32)
}

/// Who depends on whom. Compact: sorted arrays for what was built at once, hash maps only
/// for the formulas changed afterwards. A sheet with 200,000 formulas takes a few MB.
#[derive(Default)]
pub struct Graph {
    /// Formula cells; the first `base` are sorted, the rest were added by `change`.
    nodes: Vec<u64>,
    alive: Vec<bool>,
    base: usize,
    /// Where the formulas added later are.
    de: HashMap<Pos, u32>,
    /// Single cells read by the first `base` formulas, sorted, with who reads them.
    read_cells: Vec<u64>,
    readers: Vec<u32>,
    /// The same for formulas added later.
    loose: HashMap<Pos, Vec<u32>>,
    large: Vec<Areas>,
    /// What is read in all the sheets from one to another.
    spans: Vec<((usize, usize), Areas)>,
    always: Vec<u32>,
}
type Areas = HashMap<(u32, u32, u32, u32), Vec<u32>>;
/// Different groups of sheets read at once; formulas with more are computed on any change.
const MAX_SPANS: usize = 64;
const LOOSE: u64 = 12;
/// Changes followed before it is worth to sort the large ranges out.
const TURNS: usize = 200;

/// What one thread finds while building a graph.
#[derive(Default)]
struct Part {
    loose: Vec<(u64, u32)>,
    large: Vec<(usize, (u32, u32, u32, u32), u32)>,
    spans: Vec<((usize, usize), (u32, u32, u32, u32), u32)>,
    always: Vec<u32>,
}
impl Part {
    fn read(&mut self, l: &Workbook, p: Pos, n: u32, reader: &mut Reader) {
        let (v, always) = reader.read(l, p);
        if always {
            self.always.push(n);
        }
        for Read { sheets: (h, last), range: r } in v {
            if last != h {
                self.spans.push(((h, last), (r.f0, r.c0, r.f1, r.c1), n));
            } else if (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 <= LOOSE {
                for f in r.f0..=r.f1 {
                    for c in r.c0..=r.c1 {
                        self.loose.push((key((h, f, c)), n));
                    }
                }
            } else {
                self.large.push((h, (r.f0, r.c0, r.f1, r.c1), n));
            }
        }
    }
}

impl Graph {
    #[cfg(test)]
    pub(crate) fn weight(&self) -> usize {
        self.read_cells.len() + self.large.iter().chain(self.spans.iter().map(|x| &x.1)).map(|m| m.values().map(Vec::len).sum::<usize>()).sum::<usize>()
    }
    pub fn new(l: &Workbook) -> Graph {
        let nodes: Vec<u64> = l.sheets.iter().enumerate().flat_map(|(i, h)| h.formulas.iter().map(move |(f, c, _)| key((i, *f, *c as u32)))).collect();
        // Reading formulas is most of the work and each one is independent: big books use
        // several threads, so even the first edit of a huge sheet answers at once.
        let threads = if nodes.len() < 20_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8) };
        let chunk = nodes.len().div_ceil(threads).max(1);
        let read = |begin: usize, v: &[u64]| {
            let (mut p, mut reader) = (Part::default(), Reader::default());
            for (j, k) in v.iter().enumerate() {
                p.read(l, from_key(*k), (begin + j) as u32, &mut reader);
            }
            p.loose.sort_unstable();
            p
        };
        let parts: Vec<Part> = if threads == 1 {
            vec![read(0, &nodes)]
        } else {
            let read = &read;
            std::thread::scope(|s| {
                let hs: Vec<_> = nodes.chunks(chunk).enumerate().map(|(k, v)| s.spawn(move || read(k * chunk, v))).collect();
                hs.into_iter().map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
            })
        };
        let mut g = Graph { alive: vec![true; nodes.len()], base: nodes.len(), nodes, ..Default::default() };
        let mut loose = Vec::with_capacity(parts.iter().map(|p| p.loose.len()).sum());
        for p in parts {
            loose.extend(p.loose);
            for (h, r, n) in p.large {
                if g.large.len() <= h {
                    g.large.resize_with(h + 1, Default::default);
                }
                g.large[h].entry(r).or_default().push(n);
            }
            g.put_spans(p.spans);
            g.always.extend(p.always);
        }
        // Sorted runs, one per thread: a stable sort merges them quickly.
        loose.sort_unstable();
        (g.read_cells, g.readers) = loose.into_iter().unzip();
        g
    }
    fn put_spans(&mut self, v: Vec<((usize, usize), (u32, u32, u32, u32), u32)>) {
        for (sheets, r, n) in v {
            let k = self.spans.iter().position(|x| x.0 == sheets).or_else(|| {
                (self.spans.len() < MAX_SPANS).then(|| {
                    self.spans.push((sheets, Areas::default()));
                    self.spans.len() - 1
                })
            });
            match k {
                Some(k) => self.spans[k].1.entry(r).or_default().push(n),
                None if self.always.last() != Some(&n) => self.always.push(n),
                None => {}
            }
        }
    }
    fn put(&mut self, l: &Workbook, p: Pos, reader: &mut Reader) {
        let n = self.nodes.len() as u32;
        let mut part = Part::default();
        part.read(l, p, n, reader);
        self.nodes.push(key(p));
        self.alive.push(true);
        self.de.insert(p, n);
        self.always.extend(part.always);
        self.put_spans(part.spans);
        for (k, n) in part.loose {
            self.loose.entry(from_key(k)).or_default().push(n);
        }
        for (h, r, n) in part.large {
            if self.large.len() <= h {
                self.large.resize_with(h + 1, Default::default);
            }
            self.large[h].entry(r).or_default().push(n);
        }
    }
    /// The formula of that cell has changed, or is no longer there.
    pub fn change(&mut self, l: &Workbook, p: Pos) {
        let n = self.de.remove(&p).map(|n| n as usize).or_else(|| self.nodes[..self.base].binary_search(&key(p)).ok());
        if let Some(n) = n {
            self.alive[n] = false;
        }
        if l.sheets[p.0].cell(p.1, p.2).is_some_and(|c| c.formula) {
            self.put(l, p, &mut Reader::default());
        }
    }
    /// Formulas that read a cell themselves.
    pub(crate) fn readers(&self, p: &Pos) -> Vec<Pos> {
        let k = key(*p);
        let i = self.read_cells.partition_point(|x| *x < k);
        let mut v: Vec<u32> = (i..self.read_cells.len()).take_while(|j| self.read_cells[*j] == k).map(|j| self.readers[j]).collect();
        v.extend(self.loose.get(p).into_iter().flatten());
        let spans = self.spans.iter().filter(|x| x.0 .0 <= p.0 && p.0 <= x.0 .1).map(|x| &x.1);
        v.extend(self.large.get(p.0).into_iter().chain(spans).flatten().filter(|(r, _)| p.1 >= r.0 && p.1 <= r.2 && p.2 >= r.1 && p.2 <= r.3).flat_map(|x| x.1));
        v.into_iter().filter(|n| self.alive[*n as usize]).map(|n| from_key(self.nodes[n as usize])).collect()
    }
    /// Formulas that depend, directly or not, on those cells.
    pub fn affected(&self, l: &Workbook, changes: &[Pos]) -> Vec<Pos> {
        self.reach(l, &changes.iter().map(|p| (p.0, Range::single(p.1, p.2))).collect::<Vec<_>>(), true)
    }
    /// The same with ranges. `volatile`: also the formulas that change on their own.
    pub(crate) fn reach(&self, l: &Workbook, changes: &[(usize, Range)], volatile: bool) -> Vec<Pos> {
        let mut seen = vec![false; self.nodes.len()];
        let mut r = vec![];
        let mut stack: Vec<(usize, Range)> = changes.to_vec();
        // First those of each sheet, then those of several.
        let areas: Vec<&Areas> = self.large.iter().chain(self.spans.iter().map(|x| &x.1)).collect();
        let mut large: Vec<Vec<(Range, &Vec<u32>)>> =
            areas.iter().map(|m| m.iter().map(|(k, v)| (Range { f0: k.0, c0: k.1, f1: k.2, c1: k.3 }, v)).collect()).collect();
        let mut mark = |n: u32, stack: &mut Vec<(usize, Range)>| {
            if !std::mem::replace(&mut seen[n as usize], true) && self.alive[n as usize] {
                let p = from_key(self.nodes[n as usize]);
                r.push(p);
                // What changes in an array formula is all of its cells.
                stack.push((p.0, l.sheets[p.0].arrays.at(p.1, p.2).map_or(Range::single(p.1, p.2), |a| a.range)));
            }
        };
        if !changes.is_empty() && volatile {
            self.always.iter().for_each(|n| mark(*n, &mut stack));
        }
        // With many changes, the large ranges are looked up instead of going through them all.
        let mut places: Vec<Places> = vec![];
        let mut turns = 0;
        while let Some((h, g)) = stack.pop() {
            if g.is_single() {
                let p = (h, g.f0, g.c0);
                let k = key(p);
                let i = self.read_cells.partition_point(|x| *x < k);
                for j in (i..self.read_cells.len()).take_while(|j| self.read_cells[*j] == k) {
                    mark(self.readers[j], &mut stack);
                }
                if let Some(v) = self.loose.get(&p) {
                    v.iter().for_each(|n| mark(*n, &mut stack));
                }
            } else {
                let (a, b) = (key((h, g.f0, g.c0)), key((h, g.f1, g.c1)));
                let mut i = self.read_cells.partition_point(|x| *x < a);
                while let Some(k) = self.read_cells.get(i).filter(|k| **k <= b) {
                    let (_, f, c) = from_key(*k);
                    if g.contains(f, c) {
                        mark(self.readers[i], &mut stack);
                        i += 1;
                    } else {
                        // To where the range has cells again.
                        let next = key(if c < g.c0 { (h, f, g.c0) } else { (h, f + 1, g.c0) });
                        i += self.read_cells[i..].partition_point(|x| *x < next).max(1);
                    }
                }
                if area(&g) < self.loose.len() as u64 {
                    for v in cells(g).filter_map(|(f, c)| self.loose.get(&(h, f, c))) {
                        v.iter().for_each(|n| mark(*n, &mut stack));
                    }
                } else {
                    for (_, v) in self.loose.iter().filter(|(p, _)| p.0 == h && g.contains(p.1, p.2)) {
                        v.iter().for_each(|n| mark(*n, &mut stack));
                    }
                }
            }
            turns += 1;
            if turns == TURNS {
                places = std::mem::take(&mut large).into_iter().map(|v| v.into_iter().map(|x| x.0).collect()).collect();
            }
            let several = self.spans.iter().enumerate().filter(|(_, x)| x.0 .0 <= h && h <= x.0 .1).map(|(k, _)| self.large.len() + k);
            for h in Some(h).filter(|h| *h < self.large.len()).into_iter().chain(several) {
                if let Some(w) = places.get_mut(h) {
                    let mut hits = vec![];
                    w.find(g, |r| {
                        hits.push(r);
                        false
                    });
                    for r in hits {
                        w.remove(r);
                        if let Some(v) = areas[h].get(&(r.f0, r.c0, r.f1, r.c1)) {
                            v.iter().for_each(|n| mark(*n, &mut stack));
                        }
                    }
                }
                if let Some(v) = large.get_mut(h) {
                    let mut i = 0;
                    while i < v.len() {
                        if intersect(v[i].0, g).is_some() {
                            // Once flagged, it does not need to be looked at again.
                            let (_, v) = v.swap_remove(i);
                            v.iter().for_each(|n| mark(*n, &mut stack));
                        } else {
                            i += 1;
                        }
                    }
                }
            }
        }
        r
    }
}

/// A graph being built in another thread as soon as a workbook is read, so that its first
/// edit does not wait for it. It keeps its own copy of the workbook until it is collected:
/// any change made meanwhile has to copy the sheet it touches, so the copy tells whether
/// the graph still describes the workbook.
pub struct PendingGraph {
    thread: std::thread::JoinHandle<(Graph, Workbook)>,
}
/// Fewer formulas than this are read at the first edit, which takes a few milliseconds.
const PREPARE_FROM: usize = 5_000;

/// Starts building the graph of `l` in another thread, if it is worth it.
pub fn prepare(l: &Workbook) -> Option<PendingGraph> {
    if l.sheets.iter().map(|h| h.formulas.len()).sum::<usize>() < PREPARE_FROM {
        return None;
    }
    let copy = l.clone();
    let thread = std::thread::Builder::new().name("grafo".into()).spawn(move || (Graph::new(&copy), copy)).ok()?;
    Some(PendingGraph { thread })
}
impl PendingGraph {
    /// Waits for the graph; `None` if the workbook is no longer the one it was made from.
    pub(crate) fn collect(self, l: &Workbook) -> Option<Graph> {
        let (g, copy) = self.thread.join().ok()?;
        let same = copy.sheets.len() == l.sheets.len()
            && copy.sheets.iter().zip(&l.sheets).all(|(a, b)| Arc::ptr_eq(a, b))
            && Arc::ptr_eq(&copy.names, &l.names);
        same.then_some(g)
    }
    /// Waits for the thread and throws its work away, so no copy of the sheets is left behind.
    pub(crate) fn discard(self) {
        let _ = self.thread.join();
    }
}
