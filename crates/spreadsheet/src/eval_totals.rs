//! Totals of ranges that grow from one row to the next (`SUM(A$2:A9)`, `COUNTIF(A$2:A9,A9)`) or that
//! thousands of formulas share (`RANK(A9,A$2:A$999)`), kept while a recalculation lasts. What they
//! give is, bit by bit, what adding all the cells in order would.
use super::cache::{key, num_key, Cache, Key, MOST, SHORT};
use super::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Most indexes of conditions: a summary has one for each column and total.
const MANY: usize = 1024;
/// Most numbers kept in lists.
const MAX_LISTED: usize = 4_000_000;
/// About how many bytes the indexes of conditions may take together. One alone may take more.
const MAX_BYTES: usize = if cfg!(test) { 1 << 20 } else { 96 << 20 };
/// Most marks of a total: with more, every other one goes.
const MAX_MARKS: usize = 4096;

/// What is known of some values, added one after another.
#[derive(Clone, Copy, Default)]
pub(super) struct Total {
    sum: f64,
    rest: f64,
    count: u64,
    /// Those that are not empty, whatever they hold.
    pub(super) filled: u64,
    max: Option<f64>,
    min: Option<f64>,
    /// The first error found.
    pub(super) error: Option<u8>,
}
impl Total {
    /// The same steps as `sum`.
    fn add(&mut self, y: f64) {
        let t = self.sum + y;
        self.rest += if self.sum.abs() >= y.abs() { (self.sum - t) + y } else { (y - t) + self.sum };
        (self.sum, self.count) = (t, self.count + 1);
        self.max = Some(self.max.map_or(y, |x| x.max(y)));
        self.min = Some(self.min.map_or(y, |x| x.min(y)));
    }
    /// SUM, AVERAGE, MAX, MIN or COUNT, as `aggregate` gives them, or COUNTA.
    pub(super) fn result(&self, n: &str) -> R {
        let sum = || if self.rest.is_finite() { self.sum + self.rest } else { self.sum };
        let r = match n {
            "COUNT" => self.count as f64,
            "COUNTA" => self.filled as f64,
            "MAX" => self.max.unwrap_or(0.),
            "MIN" => self.min.unwrap_or(0.),
            "AVERAGE" if self.count == 0 => return Err(DIV0),
            "AVERAGE" => sum() / self.count as f64,
            "SUM" => sum(),
            _ => {
                debug_assert!(false, "{n} is not a total");
                return Err(VALUE);
            }
        };
        if r.is_finite() { Ok(Num(r)) } else { Err(NUM) }
    }
}

/// Which cells of a range are added.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) enum Which {
    All,
    /// For SUBTOTAL: neither other subtotals nor the rows that a filter hides, or any hidden row.
    Subtotal { hidden: bool },
    /// For SUMIF: those that go with the ones that meet this criterion, from a cell of a sheet on.
    If(String, (usize, u32, u32)),
}
/// Sheet, first row and columns of a total that grows, and what it adds.
type RunningKey = (usize, u32, u32, u32, Which);
/// The total from the top of a range down to the row before the one it is with.
#[derive(Default)]
struct Running {
    tip: (u32, Total),
    /// The same every few rows, for those that end further up.
    marks: Vec<(u32, Total)>,
    step: u32,
}
impl Running {
    /// Keeps the total down to that row, if the last one kept is far enough.
    fn mark(&mut self, first: u32, y: u32, t: Total) {
        if y < self.marks.last().map_or(first, |m| m.0) + self.step {
            return;
        }
        self.marks.push((y, t));
        if self.marks.len() > MAX_MARKS {
            let mut odd = false;
            self.marks.retain(|_| {
                odd = !odd;
                odd
            });
            self.step *= 2;
        }
    }
    /// Forgets what is from that row on, and says whether something remains.
    fn cut(&mut self, f: u32) -> bool {
        if f >= self.tip.0 {
            return true;
        }
        self.marks.truncate(self.marks.partition_point(|m| m.0 <= f));
        self.marks.last().map(|m| self.tip = *m).is_some()
    }
}

/// The numbers that go with one value of the criterion.
#[derive(Default)]
struct Group {
    rows: Vec<u32>,
    values: Vec<f64>,
    error: Option<(u32, u8)>,
    /// The total of the first ones, every few of them.
    marks: Vec<Total>,
}
impl Group {
    /// The total down to a row.
    fn until(&mut self, row: u32) -> Total {
        const STEP: usize = 32;
        let add = |mut t: Total, v: &[f64]| {
            v.iter().for_each(|x| t.add(*x));
            t
        };
        let n = self.rows.partition_point(|r| *r <= row);
        while self.marks.len() <= n / STEP {
            let k = self.marks.len();
            self.marks.push(self.marks.last().map_or_else(Total::default, |t| add(*t, &self.values[(k - 1) * STEP..k * STEP])));
        }
        let mut t = add(self.marks[n / STEP], &self.values[n / STEP * STEP..n]);
        t.error = self.error.filter(|e| e.0 <= row).map(|e| e.1);
        t
    }
}
/// Something of each value in the rows of a range already looked at.
struct Grown<T> {
    next: u32,
    of: HashMap<Key, T>,
    bytes: usize,
}
impl<T: Default> Grown<T> {
    fn new(next: u32) -> Grown<T> {
        Grown { next, of: HashMap::new(), bytes: 0 }
    }
    /// What there is of a value, to put there something that takes `each` bytes.
    fn of(&mut self, k: Key, each: usize) -> &mut T {
        let text = if let Key::Txt(t) = &k { t.len() } else { 0 };
        self.bytes += each;
        let bytes = &mut self.bytes;
        self.of.entry(k).or_insert_with(|| {
            *bytes += 96 + std::mem::size_of::<T>() + text;
            T::default()
        })
    }
}
/// Sheet, first row and columns of a range.
type Start = (usize, u32, u32, u32);
/// The same, and the sheet and the first cell of what is added.
type GroupsStart = (Start, (usize, u32, u32));

/// The numbers of a range.
pub(super) struct Numbers {
    pub(super) list: Vec<f64>,
    sorted: OnceLock<Vec<f64>>,
    /// What each function gave of them.
    results: Mutex<Vec<(String, Result<f64, u8>)>>,
}
impl Numbers {
    fn new(list: Vec<f64>) -> Arc<Numbers> {
        Arc::new(Numbers { list, sorted: OnceLock::new(), results: Default::default() })
    }
    pub(super) fn sorted(&self) -> &[f64] {
        self.sorted.get_or_init(|| {
            let mut v = self.list.clone();
            v.sort_by(f64::total_cmp);
            v
        })
    }
    /// How many are below `x`, equal and above.
    pub(super) fn around(&self, x: f64) -> [usize; 3] {
        let v = self.sorted();
        if v.first().is_some_and(|x| x.is_nan()) || v.last().is_some_and(|x| x.is_nan()) {
            let n = |f: &dyn Fn(f64) -> bool| v.iter().filter(|y| f(**y)).count();
            return [n(&|y| y < x), n(&|y| y == x), n(&|y| y > x)];
        }
        let (a, b) = (v.partition_point(|y| *y < x), v.partition_point(|y| *y <= x));
        [a, b - a, v.len() - b]
    }
}

#[derive(Default)]
pub(super) struct Totals {
    running: RefCell<HashMap<RunningKey, Running>>,
    groups: RefCell<HashMap<GroupsStart, Grown<Group>>>,
    /// Where each value is: row, from the first one, and column.
    positions: RefCell<HashMap<Start, Grown<Vec<(u32, u32)>>>>,
    /// The bytes of both.
    bytes: Cell<usize>,
    /// The groups asked for once: the second time it pays to make them. A window that moves starts
    /// each time at another row, and none of its indexes would be used again.
    asked: RefCell<std::collections::HashSet<GroupsStart>>,
    numbers: RefCell<HashMap<(usize, (u32, u32, u32, u32)), Result<Arc<Numbers>, u8>>>,
}
impl Totals {
    /// An index has grown: if all together take too much, the others go.
    fn grown(&self, by: usize, keep: impl FnOnce()) {
        self.bytes.set(self.bytes.get() + by);
        if self.bytes.get() > MAX_BYTES {
            keep();
            self.weigh();
        }
    }
    fn weigh(&self) {
        let positions = self.positions.borrow().values().map(|x| x.bytes).sum::<usize>();
        self.bytes.set(positions + self.groups.borrow().values().map(|x| x.bytes).sum::<usize>());
    }
    /// Some cells have changed: what included them is no longer valid.
    pub(super) fn invalidate(&self, h: usize, r: Range) {
        let columns = |a: u32, b: u32| a <= r.c1 && b >= r.c0;
        let mut x = self.running.borrow_mut();
        if !x.is_empty() {
            x.retain(|k, x| {
                let looked = !(k.0 == h && columns(k.2, k.3) && k.1 <= r.f1) || x.cut(r.f0.max(k.1));
                let Which::If(_, s) = &k.4 else { return looked };
                let added = s.0 == h && columns(s.2, s.2.saturating_add(k.3 - k.2)) && s.1 <= r.f1;
                looked && (!added || x.cut(k.1.saturating_add(r.f0.saturating_sub(s.1))))
            });
        }
        let within = |k: &Start, next: u32| k.0 == h && columns(k.2, k.3) && k.1 <= r.f1 && r.f0 < next;
        let mut gone = false;
        let mut x = self.positions.borrow_mut();
        if !x.is_empty() {
            let n = x.len();
            x.retain(|k, x| !within(k, x.next));
            gone = x.len() < n;
        }
        drop(x);
        let mut x = self.groups.borrow_mut();
        let n = x.len();
        if !x.is_empty() {
            x.retain(|(k, s), x| {
                let added = (s.0, s.1, s.2, s.2.saturating_add(k.3 - k.2));
                !within(k, x.next) && !within(&added, s.1.saturating_add(x.next - k.1))
            });
        }
        gone |= x.len() < n;
        drop(x);
        if gone {
            self.weigh();
        }
        let mut x = self.numbers.borrow_mut();
        if !x.is_empty() {
            x.retain(|(s, k), _| !(*s == h && k.0 <= r.f1 && k.2 >= r.f0 && columns(k.1, k.3)));
        }
    }
}

/// The keys of a value: a text shaped like a number also counts as that number.
fn keys(v: &Value) -> impl Iterator<Item = Key> {
    let number = if let Txt(t) = v { input::number(t, 0., false).map(|x| num_key(x.0)) } else { None };
    number.into_iter().chain(key(v))
}

impl<'a> Ctx<'a> {
    /// The cells of a list of arguments that is just one range of one sheet, known at no cost.
    pub(super) fn one_range(&self, a: &[Expr]) -> Option<Result<(&'a Sheet, Range), u8>> {
        let plain = |e: &Expr| matches!(e, Expr::R(r) if r.sheets().is_none());
        match a {
            [e @ Expr::F(n, l)] if n == "OFFSET" && l.first().is_some_and(plain) => self.range(e),
            [e] if plain(e) => self.range(e),
            _ => None,
        }
    }
    /// The total of a range that may start where others did and end further down.
    pub(super) fn total(&self, c: &Cache, h: &Sheet, g: Range, which: Which) -> Result<Total, u8> {
        self.total_if(c, h, g, which, None)
    }
    /// The same of the cells that go with those that meet a criterion, which empty ones do not.
    pub(super) fn conditional_total(&self, c: &Cache, (h, g): (&Sheet, Range), criteria: &Criterion, (h2, s): (&Sheet, Range)) -> Result<Total, u8> {
        let which = Which::If(format!("{}{:?}", criteria.op, criteria.val), (self.index_of(h2), s.f0, s.c0));
        self.total_if(c, h, g, which, Some((criteria, h2, s)))
    }
    fn total_if(&self, c: &Cache, h: &Sheet, g: Range, which: Which, test: Option<(&Criterion, &Sheet, Range)>) -> Result<Total, u8> {
        let hidden = if let Which::Subtotal { hidden } = which { Some(hidden) } else { None };
        let k = (self.index_of(h), g.f0, g.c0, g.c1, which);
        let short = g.f1 - g.f0 < SHORT;
        let kept = if short { None } else { c.totals.running.borrow_mut().remove(&k) };
        let mut x = kept.unwrap_or(Running { tip: (g.f0, Total::default()), marks: vec![], step: SHORT });
        let end = g.f1 + 1;
        let (from, mut t) = if x.tip.0 <= end { x.tip } else { x.marks[..x.marks.partition_point(|m| m.0 <= end)].last().copied().unwrap_or((g.f0, Total::default())) };
        for (y, c) in h.in_range(Range { f0: from, ..g }) {
            if !self.spend(1) {
                return Err(VALUE);
            }
            if !short {
                x.mark(g.f0, y, t);
            }
            if let Some((criteria, h2, s)) = test {
                if criteria.matches(&value(self.workbook, h, c)) {
                    t.filled += 1;
                    match cell_value(self.workbook, h2, s.f0.saturating_add(y - g.f0), s.c0.saturating_add(c.col as u32 - g.c0)) {
                        Num(y) => t.add(y),
                        Error(e) if t.error.is_none() => t.error = Some(e),
                        _ => {}
                    }
                }
                continue;
            }
            if let Some(hidden) = hidden {
                if h.height.size(y) == 0. && (hidden || h.filtered(y)) || c.formula && h.formula(y, c.col as u32).is_some_and(|t| t.to_ascii_uppercase().contains("SUBTOTAL(")) {
                    continue;
                }
            }
            t.filled += (c.kind != Kind::Blank) as u64;
            match c.kind {
                Kind::Num => t.add(f64::from_bits(c.datum)),
                Kind::Error if t.error.is_none() => t.error = Some(c.datum.min(255) as u8),
                _ => {}
            }
        }
        self.spend(1);
        if !short {
            if end > x.tip.0 {
                x.tip = (end, t);
            }
            let mut all = c.totals.running.borrow_mut();
            if all.len() >= MOST {
                // Totals of a window that moves: each one starts at a different row.
                all.clear();
            }
            all.insert(k, x);
        }
        Ok(t)
    }
    /// The numbers of a list of arguments. Those of a range are kept when it is asked for again.
    pub(super) fn listed_numbers(&self, a: &[Expr]) -> Result<Arc<Numbers>, u8> {
        let place = match (self.cache, a) {
            (Some(c), [Expr::R(_)]) => self.one_range(a).and_then(Result::ok).map(|(h, g)| (c, (self.index_of(h), (g.f0, g.c0, g.f1, g.c1)))),
            _ => None,
        };
        let Some((c, k)) = place else { return self.nums(a).map(Numbers::new) };
        if let Some(x) = c.totals.numbers.borrow().get(&k) {
            self.spend(1);
            return x.clone();
        }
        let x = self.nums(a).map(Numbers::new);
        if !self.count.doubtful.get() && self.again(c, k) {
            let mut all = c.totals.numbers.borrow_mut();
            let size = |x: &Result<Arc<Numbers>, u8>| x.as_ref().map_or(0, |x| x.list.len());
            if all.is_empty() || all.len() < MOST && all.values().map(size).sum::<usize>() + size(&x) <= MAX_LISTED {
                all.insert(k, x.clone());
            }
        }
        x
    }
    /// `aggregate` of the numbers of a list of arguments.
    pub(super) fn of_numbers(&self, n: &str, a: &[Expr]) -> R {
        let x = self.listed_numbers(a)?;
        let done = x.results.lock().ok().and_then(|v| v.iter().find(|r| r.0 == n).map(|r| r.1));
        if let Some(r) = done {
            return r.map(Num);
        }
        let r = match n {
            "MEDIAN" if !x.list.is_empty() => {
                let m = percentile(x.sorted(), 0.5);
                if m.is_finite() { Ok(Num(m)) } else { Err(NUM) }
            }
            _ => self.aggregate(n, &x.list),
        };
        let kept = match &r {
            Ok(Num(y)) => Ok(*y),
            Ok(_) => return r,
            Err(e) => Err(*e),
        };
        if let Ok(mut v) = x.results.lock() {
            v.push((n.into(), kept));
        }
        r
    }
    /// Whether there is an index of where the values of a range are, or it is worth making it: another
    /// range that starts at the same place has been asked for.
    fn has_positions(&self, c: &Cache, h: &Sheet, g: Range) -> bool {
        let k = (self.index_of(h), g.f0, g.c0, g.c1);
        c.totals.positions.borrow().contains_key(&k) || self.again(c, (k.0, (g.f0, g.c0, u32::MAX, g.c1)))
    }
    /// Does something with where the values of a range are: also those of the rows below, if others
    /// have asked for them.
    fn with_positions<T>(&self, c: &Cache, h: &Sheet, g: Range, f: impl FnOnce(&HashMap<Key, Vec<(u32, u32)>>) -> T) -> Result<T, u8> {
        let k = (self.index_of(h), g.f0, g.c0, g.c1);
        let mut all = c.totals.positions.borrow_mut();
        let mut p = all.remove(&k).unwrap_or_else(|| Grown::new(g.f0));
        let before = p.bytes;
        if p.next <= g.f1 {
            for (y, x) in h.in_range(Range { f0: p.next, ..g }) {
                if !self.spend(1) {
                    drop(all);
                    c.totals.weigh();
                    return Err(VALUE);
                }
                for q in keys(&value(self.workbook, h, x)) {
                    p.of(q, 16).push((y - g.f0, x.col as u32 - g.c0));
                }
            }
            p.next = g.f1 + 1;
        }
        self.spend(1);
        let r = f(&p.of);
        if all.len() >= MANY {
            all.clear();
        }
        let by = p.bytes - before;
        all.insert(k, p);
        drop(all);
        c.totals.grown(by, || {
            c.totals.positions.borrow_mut().retain(|x, _| *x == k);
            c.totals.groups.borrow_mut().clear();
        });
        Ok(r)
    }
    /// CONTAR.SI, SUMAR.SI, PROMEDIO.SI, MAX.SI.CONJUNTO… with a single equality criterion.
    pub(super) fn fast_conditional(&self, n: &str, what: Option<&Expr>, range: &Expr, criteria: &Criterion) -> Option<R> {
        let c = self.cache?;
        if !criteria.is_plain() || criteria.val == Empty {
            return None;
        }
        let q = key(&criteria.val)?;
        let r = (|| {
            let (h, g) = self.range(range).ok_or(VALUE)??;
            // The cells one by one, and what they add up to.
            let walked = |sum: Option<(&Sheet, Range)>| {
                let mut t = Total::default();
                for (f, x) in h.in_range(g) {
                    if !self.spend(1) {
                        return Err(VALUE);
                    }
                    if keys(&value(self.workbook, h, x)).any(|k| k == q) {
                        t.filled += 1;
                        match sum.map(|(h2, s)| cell_value(self.workbook, h2, s.f0.saturating_add(f - g.f0), s.c0.saturating_add(x.col as u32 - g.c0))) {
                            Some(Num(y)) => t.add(y),
                            Some(Error(e)) if t.error.is_none() => t.error = Some(e),
                            _ => {}
                        }
                    }
                }
                Ok(t)
            };
            if n == "COUNT" {
                if !self.has_positions(c, h, g) {
                    return walked(None).map(|t| Num(t.filled as f64));
                }
                return self.with_positions(c, h, g, |p| Num(p.get(&q).map_or(0, |v| until(v, g).len()) as f64));
            }
            let (h2, s) = self.range(what.unwrap_or(range)).ok_or(VALUE)??;
            let k = ((self.index_of(h), g.f0, g.c0, g.c1), (self.index_of(h2), s.f0, s.c0));
            let mut all = c.totals.groups.borrow_mut();
            if !all.contains_key(&k) && c.totals.asked.borrow_mut().insert(k) {
                let t = walked(Some((h2, s)))?;
                return t.error.map_or_else(|| t.result(n), Err);
            }
            let mut p = all.remove(&k).unwrap_or_else(|| Grown::new(g.f0));
            let before = p.bytes;
            if p.next <= g.f1 {
                for (f, x) in h.in_range(Range { f0: p.next, ..g }) {
                    if !self.spend(1) {
                        drop(all);
                        c.totals.weigh();
                        return Err(VALUE);
                    }
                    let y = cell_value(self.workbook, h2, s.f0.saturating_add(f - g.f0), s.c0.saturating_add(x.col as u32 - g.c0));
                    for q in keys(&value(self.workbook, h, x)) {
                        let e: &mut Group = p.of(q, 28);
                        match y {
                            Num(y) if e.error.is_none() => {
                                e.rows.push(f);
                                e.values.push(y);
                            }
                            Error(z) if e.error.is_none() => e.error = Some((f, z)),
                            _ => {}
                        }
                    }
                }
                p.next = g.f1 + 1;
            }
            self.spend(1);
            let t = p.of.get_mut(&q).map_or_else(Total::default, |x| x.until(g.f1));
            if all.len() >= MANY {
                all.clear();
            }
            let by = p.bytes - before;
            all.insert(k, p);
            drop(all);
            c.totals.grown(by, || {
                c.totals.groups.borrow_mut().retain(|x, _| *x == k);
                c.totals.positions.borrow_mut().clear();
            });
            t.error.map_or_else(|| t.result(n), Err)
        })();
        Some(r)
    }
    /// Cells of the range that may meet the criterion, in order: a few more than those that do.
    /// `None` when they are not known without walking through the range.
    pub(super) fn candidates(&self, h: &Sheet, g: Range, criteria: &Criterion) -> Option<Vec<(u32, u32)>> {
        let c = self.cache?;
        if !criteria.is_plain() || matches!(criteria.val, Empty | Error(_)) {
            return None;
        }
        if !self.has_positions(c, h, g) {
            return None;
        }
        let mut wanted = vec![key(&criteria.val)?];
        if let Num(x) = criteria.val {
            // Numbers that differ in the last bits are equal, and may round to another key.
            for k in [-5., -2.5, 2.5, 5.].map(|k| num_key(x * (1. + k * f64::EPSILON))) {
                if !wanted.contains(&k) {
                    wanted.push(k);
                }
            }
        }
        let v = self.with_positions(c, h, g, |all| {
            let mut found = wanted.iter().filter_map(|k| all.get(k)).map(|v| until(v, g));
            let mut v = found.next().unwrap_or_default().to_vec();
            let one = v.len();
            found.for_each(|x| v.extend(x));
            if v.len() > one {
                v.sort_unstable();
                v.dedup();
            }
            v
        });
        let v = v.ok()?;
        self.spend(v.len() as u64 / 64);
        Some(v)
    }
}
/// The positions that are not below a range.
fn until(v: &[(u32, u32)], g: Range) -> &[(u32, u32)] {
    &v[..v.partition_point(|x| x.0 <= g.f1 - g.f0)]
}

#[cfg(test)]
#[path = "eval_totals_tests.rs"]
mod tests;
