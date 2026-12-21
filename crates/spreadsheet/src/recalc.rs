//! Which formulas have to be computed again after a change, and in what order.
use crate::parse::{bbox, compile, compile_array, deps, Deps, Corner, Expr};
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
pub struct Maps(Vec<Map>);
impl Maps {
    fn put(&mut self, (h, f, c): Pos) {
        if self.0.len() <= h {
            self.0.resize_with(h + 1, Default::default);
        }
        self.0[h].0.entry(c).or_default().insert(f);
    }
    fn remove(&mut self, (h, f, c): Pos) {
        let Some(m) = self.0.get_mut(h) else { return };
        if let Some(s) = m.0.get_mut(&c) {
            s.remove(&f);
            if s.is_empty() {
                m.0.remove(&c);
            }
        }
    }
    pub(crate) fn any_found(&self, h: usize, g: &Range) -> Option<(u32, u32)> {
        self.0.get(h)?.0.range(g.c0..=g.c1).find_map(|(c, s)| s.range(g.f0..=g.f1).next().map(|f| (*f, *c)))
    }
}

fn move_to(e: &Corner, df: i64, dc: i64) -> Corner {
    let m = |x: u32, d: i64, fixed: bool, max: u32| if fixed { x } else { (x as i64 + d).clamp(0, max as i64 - 1) as u32 };
    (m(e.0, dc, e.1, crate::MAX_COLS), e.1, m(e.2, df, e.3, crate::MAX_ROWS), e.3)
}

/// Computes dependencies without repeating the analysis of shared formulas.
#[derive(Default)]
struct Reader {
    templates: HashMap<(usize, u32), Option<Deps>>,
}
impl Reader {
    fn read(&mut self, l: &Workbook, (h, f, c): Pos) -> (Vec<(usize, Range)>, bool) {
        let sheet = &l.sheets[h];
        let k = sheet.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1));
        let de = |d: &Deps, df: i64, dc: i64| (d.ranges.iter().map(|(h, a, b)| (*h, bbox(&move_to(a, df, dc), &move_to(b, df, dc)))).collect(), d.always);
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
}

impl Sheet {
    pub(crate) fn snapshot(&self, pos: Pos) -> Snapshot {
        let (_, f, c) = pos;
        let k = self.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1));
        Snapshot { pos, cell: self.cell(f, c).copied(), formula: k.ok().map(|k| self.formulas[k].2.clone()), no_value: self.no_value.contains(&(f, c)) }
    }
    pub(crate) fn cell_mut(&mut self, f: u32, c: u32) -> Option<&mut Cell> {
        let i = self.rows.binary_search_by_key(&f, |x| x.num).ok()?;
        let end = self.rows.get(i + 1).map_or(self.cells.len(), |x| x.begin as usize);
        let begin = self.rows[i].begin as usize;
        let k = self.cells[begin..end].binary_search_by_key(&c, |x| x.col as u32).ok()?;
        Some(&mut self.cells[begin + k])
    }
    pub(crate) fn save_text(&mut self, t: &str) -> u64 {
        let a = self.texts.len();
        self.texts.push_str(t);
        (a as u64) << 24 | (t.len() as u64).min(0xFF_FFFF)
    }
    pub(crate) fn set_value(&mut self, f: u32, c: u32, v: Value) {
        let (kind, datum) = match v {
            Value::Num(n) => (Kind::Num, n.to_bits()),
            Value::Empty => (Kind::Num, 0f64.to_bits()),
            Value::Log(b) => (Kind::Bool, b as u64),
            Value::Error(e) => (Kind::Error, e as u64),
            Value::Txt(t) => (Kind::Inline, self.save_text(&t)),
        };
        if let Some(x) = self.cell_mut(f, c) {
            (x.kind, x.datum) = (kind, datum);
        }
        self.no_value.remove(&(f, c));
    }
}

/// A formula waiting to be computed.
struct Node {
    e: Option<Expr>,
    refs: Vec<(usize, Range)>,
    /// Array formula: the cells it fills.
    matrix: Option<Range>,
}
fn large(g: &Range) -> bool {
    (g.f1 - g.f0 + 1) as u64 * (g.c1 - g.c0 + 1) as u64 > MAX_ARRAY
}
/// Reads the given formulas, in the same order. After `max` bytes of text the rest are left
/// without expression: a small file can ask for enormous shared formulas.
fn read_formulas(l: &Workbook, what: &[Pos], max: usize) -> Vec<Option<Node>> {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    let written = AtomicUsize::new(0);
    let read = |v: &[Pos]| -> Vec<Option<Node>> {
        let mut reader = Reader::default();
        v.iter()
            .map(|p| {
                let h = &l.sheets[p.0];
                let t = if written.load(Relaxed) > max { None } else { h.formula(p.1, p.2) };
                written.fetch_add(t.as_ref().map_or(0, |t| t.len()), Relaxed);
                let matrix = h.matrices.iter().find(|g| (g.f0, g.c0) == (p.1, p.2)).copied();
                let refs = reader.read(l, *p).0;
                let e = t.filter(|_| !matrix.as_ref().is_some_and(large)).and_then(|t| if matrix.is_some() { compile_array(&t) } else { compile(&t) });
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

/// Computes the given formulas, each one after those it needs. Those that cannot be
/// computed are left showing the formula. Returns how the ones that change were before.
pub fn complete(l: &mut Workbook, what: &[Pos]) -> Vec<Snapshot> {
    /// Cells read and new text, for the whole calculation.
    const MAX_WORK: u64 = 200_000_000;
    const MAX_NEW: usize = 64 << 20;
    // `bad` are the ones that cannot be computed; whatever depends on them cannot either.
    let (mut pending, mut bad) = (Maps::default(), Maps::default());
    let mut photos = vec![];
    let mut order = what.to_vec();
    order.sort_unstable();
    order.dedup();
    let mut nodes = read_formulas(l, &order, MAX_NEW);
    let find = |p: &Pos| order.binary_search(p).ok();
    // Cells of an array formula that are not the first one: they wait for that one.
    let mut anchors: HashMap<Pos, Pos> = HashMap::new();
    for (p, n) in order.iter().zip(&nodes) {
        let matrix = n.as_ref().and_then(|n| n.matrix).filter(|g| !large(g));
        for (f, c) in matrix.iter().flat_map(|g| cells(*g)).skip(1) {
            anchors.insert((p.0, f, c), *p);
            pending.put((p.0, f, c));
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
    let mut work = 0;
    let mut new = 0;
    let cache = crate::eval::Cache::default();
    let mut on_stack: HashSet<Pos> = HashSet::new();
    for start in &order {
        let mut stack = vec![*start];
        while let Some(&p) = stack.last() {
            let Some(n) = find(&p).and_then(|i| nodes[i].as_ref()) else {
                stack.pop();
                continue;
            };
            on_stack.insert(p);
            work += n.refs.len() as u64;
            let mut bad_one = n.e.is_none() || work > MAX_WORK || new > MAX_NEW || n.refs.iter().any(|(h, g)| bad.any_found(*h, g).is_some());
            if !bad_one {
                if let Some(k) = n.refs.iter().find_map(|(h, g)| pending.any_found(*h, g).map(|x| (*h, x.0, x.1))) {
                    let k = anchors.get(&k).copied().unwrap_or(k);
                    if !on_stack.contains(&k) {
                        stack.push(k);
                        continue;
                    }
                    // Circular reference.
                    bad_one = true;
                }
            }
            let mut res = None;
            let g = n.matrix.unwrap_or(Range::single(p.1, p.2));
            if let Some(e) = n.e.as_ref().filter(|_| !bad_one) {
                let mut x = Ctx::new(l, &l.sheets[p.0], (p.1, p.2), (p.1, p.2));
                x.pending_items = Some(&pending);
                x.cache = Some(&cache);
                x.is_array.set(n.matrix.is_some());
                res = if n.matrix.is_some() { x.compute_array(e, (g.f1 - g.f0 + 1) as usize, (g.c1 - g.c0 + 1) as usize) } else { x.compute(e).map(|v| vec![v]) };
                work += x.count.cells.get();
                if let Some(k) = x.count.is_missing.get().map(|k| anchors.get(&k).copied().unwrap_or(k)).filter(|k| !on_stack.contains(k)) {
                    stack.push(k);
                    continue;
                }
            }
            stack.pop();
            on_stack.remove(&p);
            find(&p).into_iter().for_each(|i| nodes[i] = None);
            for (f, c) in cells(g) {
                pending.remove((p.0, f, c));
                cache.invalidate((p.0, f, c));
            }
            match res {
                Some(v) => {
                    for ((f, c), v) in cells(g).zip(v) {
                        let h = &l.sheets[p.0];
                        let same = !h.no_value.contains(&(f, c)) && crate::eval::cell_value(l, h, f, c) == if v == Value::Empty { Value::Num(0.) } else { v.clone() };
                        if !same {
                            if let Value::Txt(t) = &v {
                                new += t.len();
                            }
                            photos.push(h.snapshot((p.0, f, c)));
                            Arc::make_mut(&mut l.sheets[p.0]).set_value(f, c, v);
                        }
                    }
                }
                None => {
                    for (f, c) in cells(g) {
                        bad.put((p.0, f, c));
                    }
                    photos.extend(no_result(l, p));
                }
            }
        }
    }
    photos
}

/// Cells of an array formula that are computed; bigger ones keep what was stored.
const MAX_ARRAY: u64 = 100_000;
fn cells(g: Range) -> impl Iterator<Item = (u32, u32)> {
    (g.f0..=g.f1).flat_map(move |f| (g.c0..=g.c1).map(move |c| (f, c)))
}

/// Leaves the cell showing its formula.
fn no_result(l: &mut Workbook, p: Pos) -> Vec<Snapshot> {
    let h = &l.sheets[p.0];
    if h.no_value.contains(&(p.1, p.2)) {
        return vec![];
    }
    let mut v = vec![h.snapshot(p)];
    let t = format!("={}", h.formula(p.1, p.2).map(|t| crate::functions::to_spanish(&t)).unwrap_or_default());
    let g = h.matrices.iter().find(|g| (g.f0, g.c0) == (p.1, p.2)).copied();
    let others: Vec<(u32, u32)> = g.map(|g| h.in_range(g).map(|(f, c)| (f, c.col as u32)).filter(|q| *q != (p.1, p.2)).collect()).unwrap_or_default();
    v.extend(others.iter().map(|q| h.snapshot((p.0, q.0, q.1))));
    let h = Arc::make_mut(&mut l.sheets[p.0]);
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
    large: Vec<HashMap<(u32, u32, u32, u32), Vec<u32>>>,
    always: Vec<u32>,
}
const LOOSE: u64 = 12;

/// What one thread finds while building a graph.
#[derive(Default)]
struct Part {
    loose: Vec<(u64, u32)>,
    large: Vec<(usize, (u32, u32, u32, u32), u32)>,
    always: Vec<u32>,
}
impl Part {
    fn read(&mut self, l: &Workbook, p: Pos, n: u32, reader: &mut Reader) {
        let (v, always) = reader.read(l, p);
        if always {
            self.always.push(n);
        }
        for (h, r) in v {
            if (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 <= LOOSE {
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
            g.always.extend(p.always);
        }
        // Sorted runs, one per thread: a stable sort merges them quickly.
        loose.sort();
        (g.read_cells, g.readers) = loose.into_iter().unzip();
        g
    }
    fn put(&mut self, l: &Workbook, p: Pos, reader: &mut Reader) {
        let n = self.nodes.len() as u32;
        let mut part = Part::default();
        part.read(l, p, n, reader);
        self.nodes.push(key(p));
        self.alive.push(true);
        self.de.insert(p, n);
        self.always.extend(part.always);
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
        v.extend(self.large.get(p.0).into_iter().flatten().filter(|(r, _)| p.1 >= r.0 && p.1 <= r.2 && p.2 >= r.1 && p.2 <= r.3).flat_map(|x| x.1));
        v.into_iter().filter(|n| self.alive[*n as usize]).map(|n| from_key(self.nodes[n as usize])).collect()
    }
    /// Formulas that depend, directly or not, on those cells.
    pub fn affected(&self, l: &Workbook, changes: &[Pos]) -> Vec<Pos> {
        let mut seen = vec![false; self.nodes.len()];
        let mut r = vec![];
        let mut stack: Vec<Pos> = changes.to_vec();
        let mut large: Vec<Vec<(Range, &Vec<u32>)>> =
            self.large.iter().map(|m| m.iter().map(|(k, v)| (Range { f0: k.0, c0: k.1, f1: k.2, c1: k.3 }, v)).collect()).collect();
        let mut mark = |n: u32, stack: &mut Vec<Pos>| {
            if !std::mem::replace(&mut seen[n as usize], true) && self.alive[n as usize] {
                let p = from_key(self.nodes[n as usize]);
                r.push(p);
                stack.push(p);
                // What changes in an array formula is all of its cells.
                for g in l.sheets[p.0].matrices.iter().filter(|g| (g.f0, g.c0) == (p.1, p.2)) {
                    for (f, c) in (g.f0..=g.f1).flat_map(|f| (g.c0..=g.c1).map(move |c| (f, c))).take(100_000).skip(1) {
                        stack.push((p.0, f, c));
                    }
                }
            }
        };
        if !changes.is_empty() {
            self.always.iter().for_each(|n| mark(*n, &mut stack));
        }
        while let Some(p) = stack.pop() {
            let k = key(p);
            let i = self.read_cells.partition_point(|x| *x < k);
            for j in (i..self.read_cells.len()).take_while(|j| self.read_cells[*j] == k) {
                mark(self.readers[j], &mut stack);
            }
            if let Some(v) = self.loose.get(&p) {
                v.iter().for_each(|n| mark(*n, &mut stack));
            }
            if let Some(g) = large.get_mut(p.0) {
                let mut i = 0;
                while i < g.len() {
                    if g[i].0.contains(p.1, p.2) {
                        // Once flagged, it does not need to be looked at again.
                        let (_, v) = g.swap_remove(i);
                        v.iter().for_each(|n| mark(*n, &mut stack));
                    } else {
                        i += 1;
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
