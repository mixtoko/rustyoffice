//! Totals of ranges that grow from one row to the next (`SUM(A$2:A9)`, `COUNTIF(A$2:A9,A9)`) or that
//! thousands of formulas share (`RANK(A9,A$2:A$999)`), kept while a recalculation lasts. What they
//! give is, bit by bit, what adding all the cells in order would.
use super::cache::{key, num_key, Cache, Key, MOST, SHORT};
use super::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

/// Most numbers kept in lists.
const MAX_LISTED: usize = 4_000_000;
/// About how many bytes the indexes of conditions may take together, while those that make room are
/// not asked for again. One alone may take more.
const USUAL_BYTES: usize = if cfg!(test) { 1 << 20 } else { 96 << 20 };
/// The same for those that are used by turns: past this, the rest go without an index.
const MAX_BYTES: usize = if cfg!(test) { 8 << 20 } else { 1 << 30 };
/// What each index counts for, besides what it has: every cell written looks at all of them.
const EACH: usize = if cfg!(test) { 1 << 10 } else { 32 << 10 };
/// An index is made when its range is asked for again before so many others. The columns of a table are;
/// a window that moves, only when another column goes over the same ones.
const SOON: u64 = 1024;
/// Most ranges whose last time is known. More than the indexes that there may be.
const MANY_ASKED: usize = if cfg!(test) { 1 << 13 } else { 1 << 16 };
/// Most totals kept when they are used by turns.
const MAX_RUNNING: usize = 1024;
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
    /// When it was asked for.
    used: u64,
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

/// The numbers that go with one value of the criterion: nearly always, one at most.
#[derive(Default)]
enum Group {
    #[default]
    Nothing,
    One(u32, f64),
    Many(Box<Long>),
}
impl Group {
    fn long(&mut self) -> &mut Long {
        if !matches!(self, Group::Many(_)) {
            let mut l = Box::<Long>::default();
            if let Group::One(f, y) = *self {
                l.rows.push(f);
                l.values.push(y);
            }
            *self = Group::Many(l);
        }
        match self {
            Group::Many(l) => l,
            _ => unreachable!(),
        }
    }
    fn push(&mut self, f: u32, y: f64) {
        if let Group::Nothing = self {
            *self = Group::One(f, y);
            return;
        }
        let l = self.long();
        // After an error nothing else counts.
        if l.error.is_none() {
            l.rows.push(f);
            l.values.push(y);
        }
    }
    fn fail(&mut self, f: u32, e: u8) {
        self.long().error.get_or_insert((f, e));
    }
    /// The total down to a row.
    fn until(&mut self, row: u32) -> Total {
        let mut t = Total::default();
        match self {
            Group::Many(l) => return l.until(row),
            Group::One(f, y) if *f <= row => t.add(*y),
            _ => {}
        }
        t
    }
}
#[derive(Default)]
struct Long {
    rows: Vec<u32>,
    values: Vec<f64>,
    error: Option<(u32, u8)>,
    /// The total of the first ones, every few of them.
    marks: Vec<Total>,
}
impl Long {
    /// The total down to a row.
    fn until(&mut self, row: u32) -> Total {
        const STEP: usize = 32;
        let add = |mut t: Total, v: &[f64]| {
            v.iter().for_each(|x| t.add(*x));
            t
        };
        let n = self.rows.partition_point(|r| *r <= row);
        while self.marks.len() < n / STEP {
            let k = self.marks.len();
            self.marks.push(add(self.marks.last().copied().unwrap_or_default(), &self.values[k * STEP..(k + 1) * STEP]));
        }
        let whole = (n / STEP).checked_sub(1).map_or_else(Total::default, |k| self.marks[k]);
        let mut t = add(whole, &self.values[n / STEP * STEP..n]);
        t.error = self.error.filter(|e| e.0 <= row).map(|e| e.1);
        t
    }
}
impl Slot for Group {
    const HEAP: usize = 0;
}
/// Row, from the first one of the range, and column.
type Spot = (u32, u32);
/// Where a value is: nearly always, in one place.
enum Spots {
    One([Spot; 1]),
    Many(Vec<Spot>),
}
impl Default for Spots {
    fn default() -> Spots {
        Spots::Many(vec![])
    }
}
impl Slot for Spots {
    const HEAP: usize = 0;
}
impl Spots {
    fn push(&mut self, x: Spot) {
        match self {
            Spots::Many(v) if v.is_empty() => *self = Spots::One([x]),
            Spots::Many(v) => v.push(x),
            Spots::One([first]) => *self = Spots::Many(vec![*first, x]),
        }
    }
    /// Those that are not below a range.
    fn until(&self, g: Range) -> &[Spot] {
        let v = match self {
            Spots::One(v) => &v[..],
            Spots::Many(v) => v,
        };
        &v[..v.partition_point(|x| x.0 <= g.f1 - g.f0)]
    }
}
trait Slot: Default {
    /// The bytes that it takes elsewhere with one thing in it.
    const HEAP: usize;
}
/// Something of each value in the rows of a range already looked at.
struct Grown<T> {
    next: u32,
    of: HashMap<Key, T>,
    bytes: usize,
    /// When it was asked for.
    used: u64,
}
impl<T: Slot> Grown<T> {
    fn new(next: u32) -> Grown<T> {
        Grown { next, of: HashMap::new(), bytes: EACH, used: 0 }
    }
    /// What there is of a value, to put there something that takes `each` bytes.
    fn of(&mut self, k: Key, each: usize) -> &mut T {
        let text = if let Key::Txt(t) = &k { t.len() } else { 0 };
        self.bytes += each;
        let bytes = &mut self.bytes;
        self.of.entry(k).or_insert_with(|| {
            // A table has room to spare.
            *bytes += std::mem::size_of::<(Key, T)>() * 3 / 2 + T::HEAP + text;
            T::default()
        })
    }
}
/// Sheet, first row and columns of a range.
type Start = (usize, u32, u32, u32);
/// The same, and the sheet and the first cell of what is added.
type GroupsStart = (Start, (usize, u32, u32));
/// In place of what is added, for the index of where the values are.
const PLACES: (usize, u32, u32) = (usize::MAX, 0, 0);
/// The same whatever the row where it starts.
fn columns(k: &GroupsStart) -> GroupsStart {
    (((k.0).0, 0, (k.0).2, (k.0).3), ((k.1).0, 0, (k.1).2))
}
/// When an index was asked for the time before, and whether that was not the first one.
#[derive(Clone, Copy)]
struct Before {
    at: u64,
    often: bool,
}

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

/// The numbers of a range that grows, in order: in blocks, so that one more moves only a few.
#[derive(Default)]
struct Rising {
    /// The first row that is not in it yet.
    next: u32,
    blocks: Vec<Vec<f64>>,
    len: usize,
    /// The first error found.
    error: Option<u8>,
    /// Something that does not compare with others: it has no place among them.
    odd: bool,
    used: u64,
}
impl Rising {
    const BLOCK: usize = 512;
    fn add(&mut self, new: Vec<f64>) {
        self.odd |= new.iter().any(|x| x.is_nan());
        self.len += new.len();
        if new.len() > 64 + self.len / 16 {
            let mut all: Vec<f64> = self.blocks.drain(..).flatten().chain(new).collect();
            all.sort_by(f64::total_cmp);
            self.blocks = all.chunks(Self::BLOCK).map(<[f64]>::to_vec).collect();
            return;
        }
        for x in new {
            // The first block that ends at it or after it, or the last one.
            let i = self.blocks.partition_point(|b| b.last().is_some_and(|y| y.total_cmp(&x).is_lt())).min(self.blocks.len().saturating_sub(1));
            let Some(b) = self.blocks.get_mut(i) else {
                self.blocks.push(vec![x]);
                continue;
            };
            b.insert(b.partition_point(|y| y.total_cmp(&x).is_lt()), x);
            if b.len() > 2 * Self::BLOCK {
                let rest = b.split_off(Self::BLOCK);
                self.blocks.insert(i + 1, rest);
            }
        }
    }
    /// How many go before the first one that is not `below`.
    fn count(&self, below: impl Fn(f64) -> bool) -> usize {
        let i = self.blocks.partition_point(|b| b.last().is_some_and(|x| below(*x)));
        self.blocks[..i].iter().map(Vec::len).sum::<usize>() + self.blocks.get(i).map_or(0, |b| b.partition_point(|x| below(*x)))
    }
    /// The one in that place, from the smallest one.
    fn nth(&self, mut k: usize) -> Option<f64> {
        for b in &self.blocks {
            if k < b.len() {
                return Some(b[k]);
            }
            k -= b.len();
        }
        None
    }
}
/// Most ranges that grow whose numbers are kept in order.
const MAX_RISING: usize = 64;

pub(super) struct Totals {
    /// The numbers in order of the ranges that grow, and how far down each range went the time before.
    rising: RefCell<HashMap<Start, Rising>>,
    went: RefCell<HashMap<Start, u32>>,
    running: RefCell<HashMap<RunningKey, Running>>,
    /// How many of them are kept, and those that were not.
    most: Cell<usize>,
    lost: RefCell<HashSet<RunningKey>>,
    groups: RefCell<HashMap<GroupsStart, Grown<Group>>>,
    /// Where each value is.
    positions: RefCell<HashMap<Start, Grown<Spots>>>,
    /// The bytes of both, and how many they may be.
    bytes: Cell<usize>,
    limit: Cell<usize>,
    /// When each index was asked for: the second time it pays to make it. A window that moves starts
    /// each time at another row, and none of its indexes would be used again.
    asked: RefCell<HashMap<GroupsStart, Before>>,
    /// The first rows of what is asked for in the same columns: only one, or those of a window that moves.
    starts: RefCell<HashMap<GroupsStart, (u32, bool)>>,
    /// Those that do not fit with the others.
    left_out: RefCell<HashSet<GroupsStart>>,
    clock: Cell<u64>,
    numbers: RefCell<HashMap<(usize, (u32, u32, u32, u32)), Result<Arc<Numbers>, u8>>>,
    #[cfg(test)]
    made: Cell<usize>,
}
impl Default for Totals {
    fn default() -> Totals {
        Totals {
            rising: Default::default(),
            went: Default::default(),
            running: Default::default(),
            most: Cell::new(MOST),
            lost: Default::default(),
            groups: Default::default(),
            positions: Default::default(),
            bytes: Default::default(),
            limit: Cell::new(USUAL_BYTES),
            asked: Default::default(),
            starts: Default::default(),
            left_out: Default::default(),
            clock: Default::default(),
            numbers: Default::default(),
            #[cfg(test)]
            made: Default::default(),
        }
    }
}
impl Totals {
    fn tick(&self) -> u64 {
        self.clock.set(self.clock.get() + 1);
        self.clock.get()
    }
    /// An index is asked for. When it was the time before, if it is there or it is worth making it.
    fn ask(&self, k: GroupsStart) -> Option<Before> {
        let at = self.tick();
        let there = if k.1 == PLACES { self.positions.borrow().contains_key(&k.0) } else { self.groups.borrow().contains_key(&k) };
        let mut starts = self.starts.borrow_mut();
        let first = starts.entry(columns(&k)).or_insert((k.0.1, false));
        first.1 |= first.0 != k.0.1;
        let mut asked = self.asked.borrow_mut();
        let before = asked.get(&k).copied().filter(|x| there || at - x.at <= SOON);
        asked.insert(k, Before { at, often: before.is_some() });
        if asked.len() > MANY_ASKED {
            // Those that were asked for long ago say nothing, but for the indexes that there are.
            let (groups, positions) = (self.groups.borrow(), self.positions.borrow());
            asked.retain(|k, x| at - x.at <= SOON || if k.1 == PLACES { positions.contains_key(&k.0) } else { groups.contains_key(k) });
        }
        before.filter(|_| there || !self.left_out.borrow().contains(&k))
    }
    /// The one used the longest ago, but for that one: of all, or of the windows that move.
    fn oldest(&self, but: &GroupsStart, windows: bool) -> Option<(u64, GroupsStart)> {
        let (groups, positions, starts) = (self.groups.borrow(), self.positions.borrow(), self.starts.borrow());
        let all = groups.iter().map(|(k, x)| (x.used, *k)).chain(positions.iter().map(|(k, x)| (x.used, (*k, PLACES))));
        all.filter(|x| x.1 != *but && (!windows || starts.get(&columns(&x.1)).is_some_and(|x| x.1))).min()
    }
    fn forget(&self, k: &GroupsStart) {
        let bytes = if k.1 == PLACES { self.positions.borrow_mut().remove(&k.0).map(|x| x.bytes) } else { self.groups.borrow_mut().remove(k).map(|x| x.bytes) };
        self.bytes.set(self.bytes.get() - bytes.unwrap_or(0));
    }
    /// An index has grown. If all together take too much, those that nobody asks for any more go. One
    /// that has been asked for since this one was is used by turns with it: taking it out would be
    /// making it again for each formula, so both stay, and when that is too much, this one does not.
    /// With a window that moves it takes three times to tell: twice may be two formulas over it.
    fn grown(&self, k: &GroupsStart, by: usize, before: Before) {
        self.bytes.set(self.bytes.get() + by);
        while by > 0 && self.bytes.get() > self.limit.get() {
            let Some((used, old)) = self.oldest(k, false) else { return };
            if used < before.at {
                self.forget(&old);
            } else if let Some((_, old)) = self.oldest(k, true).filter(|_| !before.often) {
                self.forget(&old);
            } else if self.limit.get() < MAX_BYTES {
                self.limit.set((self.limit.get() * 2).min(MAX_BYTES));
            } else {
                self.forget(k);
                self.left_out.borrow_mut().insert(*k);
                return;
            }
        }
    }
    /// The index of a range, out of those that are kept while it grows, or a new one.
    fn take<K: Eq + std::hash::Hash, T: Slot>(&self, all: &RefCell<HashMap<K, Grown<T>>>, k: &K, first: u32) -> Grown<T> {
        let x = all.borrow_mut().remove(k);
        #[cfg(test)]
        self.made.set(self.made.get() + x.is_none() as usize);
        self.bytes.set(self.bytes.get() - x.as_ref().map_or(0, |x| x.bytes));
        x.unwrap_or_else(|| Grown::new(first))
    }
    /// Puts it back, `had` bytes having been its size.
    fn put<K: Eq + std::hash::Hash, T: Slot>(&self, all: &RefCell<HashMap<K, Grown<T>>>, k: K, mut x: Grown<T>, had: usize, name: GroupsStart, before: Before) {
        x.used = self.clock.get();
        let (all_of_it, by) = (x.bytes, x.bytes - had);
        let is_new = all.borrow_mut().insert(k, x).is_none();
        debug_assert!(is_new);
        self.bytes.set(self.bytes.get() + all_of_it - by);
        self.grown(&name, by, before);
    }
    /// Keeps a total. Those of a window that moves start each time at another row and are not asked for
    /// again: when there are many, the one used the longest ago goes. If they are, there is room for more.
    fn keep_running(&self, k: RunningKey, mut x: Running) {
        x.used = self.tick();
        let mut all = self.running.borrow_mut();
        if all.len() >= self.most.get() {
            let mut lost = self.lost.borrow_mut();
            if lost.remove(&k) && self.most.get() < MAX_RUNNING {
                self.most.set(self.most.get() * 2);
            } else if let Some(old) = all.iter().min_by_key(|x| x.1.used).map(|x| x.0.clone()) {
                all.remove(&old);
                if lost.len() >= 4 * MAX_RUNNING {
                    lost.clear();
                }
                lost.insert(old);
            }
        }
        all.insert(k, x);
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
        let mut x = self.rising.borrow_mut();
        if !x.is_empty() {
            x.retain(|k, x| !within(k, x.next));
        }
        let mut gone = 0;
        let mut x = self.positions.borrow_mut();
        if !x.is_empty() {
            x.retain(|k, x| {
                let stays = !within(k, x.next);
                gone += if stays { 0 } else { x.bytes };
                stays
            });
        }
        let mut x = self.groups.borrow_mut();
        if !x.is_empty() {
            x.retain(|(k, s), x| {
                let added = (s.0, s.1, s.2, s.2.saturating_add(k.3 - k.2));
                let stays = !within(k, x.next) && !within(&added, s.1.saturating_add(x.next - k.1));
                gone += if stays { 0 } else { x.bytes };
                stays
            });
        }
        self.bytes.set(self.bytes.get() - gone);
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
        let mut x = kept.unwrap_or(Running { tip: (g.f0, Total::default()), marks: vec![], step: SHORT, used: 0 });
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
            c.totals.keep_running(k, x);
        }
        Ok(t)
    }
    /// Does something with the numbers, in order, of a range that others like it but shorter have asked
    /// for: `A$1:A9` after `A$1:A8`. `None` if it is not one of those, or if they cannot be used.
    fn with_rising<T>(&self, c: &Cache, h: &Sheet, g: Range, f: impl FnOnce(&Rising) -> T) -> Option<T> {
        if g.f1 - g.f0 < SHORT {
            return None;
        }
        let k = (self.index_of(h), g.f0, g.c0, g.c1);
        let mut went = c.totals.went.borrow_mut();
        if went.len() >= MANY_ASKED {
            went.clear();
        }
        let before = went.insert(k, g.f1);
        drop(went);
        let mut all = c.totals.rising.borrow_mut();
        let mut x = match all.remove(&k) {
            Some(x) => x,
            None if before.is_some_and(|b| b < g.f1) => Rising { next: g.f0, ..Default::default() },
            None => return None,
        };
        if x.next > g.f1 + 1 {
            all.insert(k, x);
            return None;
        }
        if x.next <= g.f1 && x.error.is_none() && !x.odd {
            let mut new = vec![];
            for (_, y) in h.in_range(Range { f0: x.next, ..g }) {
                if !self.spend(1) {
                    return None;
                }
                match y.kind {
                    Kind::Num => new.push(f64::from_bits(y.datum)),
                    Kind::Error if x.error.is_none() => x.error = Some(y.datum.min(255) as u8),
                    _ => {}
                }
            }
            // What comes after an error is not kept: nobody asks for it.
            x.add(new);
            x.next = g.f1 + 1;
        }
        self.spend(1);
        x.used = c.totals.tick();
        let r = (!x.odd).then(|| f(&x));
        let kept: usize = all.values().map(|x| x.len).sum();
        if all.len() >= MAX_RISING || kept + x.len > MAX_LISTED {
            if let Some(old) = all.iter().min_by_key(|x| x.1.used).map(|x| *x.0) {
                all.remove(&old);
            }
        }
        if x.len <= MAX_LISTED {
            all.insert(k, x);
        }
        r
    }
    /// How many numbers of a range that grows compare as less than another, and as no more than it, and all of them.
    pub(super) fn rising_around(&self, c: &Cache, h: &Sheet, g: Range, y: f64) -> Option<[u64; 3]> {
        let up_to = |x: &Rising, last: std::cmp::Ordering| x.count(|v| compare_numbers(v, y).is_some_and(|o| o <= last)) as u64;
        self.with_rising(c, h, g, |x| x.error.is_none().then(|| [up_to(x, std::cmp::Ordering::Less), up_to(x, std::cmp::Ordering::Equal), x.len as u64]))?
    }
    /// The median of a range that grows.
    fn rising_median(&self, a: &[Expr]) -> Option<R> {
        let (c, [Expr::R(_)]) = (self.cache?, a) else { return None };
        let (h, g) = self.one_range(a)?.ok()?;
        self.with_rising(c, h, g, |x| {
            if let Some(e) = x.error {
                return Some(Err(e));
            }
            // As in `percentile`.
            let k = 0.5 * x.len.checked_sub(1)? as f64;
            let i = k.floor() as usize;
            let v = x.nth(i)?;
            let m = v + (x.nth((i + 1).min(x.len - 1))? - v) * k.fract();
            Some(if m.is_finite() { Ok(Num(m)) } else { Err(NUM) })
        })?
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
        if n == "MEDIAN" {
            if let Some(r) = self.rising_median(a) {
                return r;
            }
        }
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
    /// Asks for the index of where the values of a range are: when it was the time before, if it can be used.
    fn ask_positions(&self, c: &Cache, h: &Sheet, g: Range) -> Option<Before> {
        c.totals.ask(((self.index_of(h), g.f0, g.c0, g.c1), PLACES))
    }
    /// Does something with where the values of a range are: also those of the rows below, if others
    /// have asked for them. `before` is what `ask_positions` said.
    fn with_positions<T>(&self, c: &Cache, h: &Sheet, g: Range, before: Before, f: impl FnOnce(&HashMap<Key, Spots>) -> T) -> Result<T, u8> {
        let k = (self.index_of(h), g.f0, g.c0, g.c1);
        let mut p = c.totals.take(&c.totals.positions, &k, g.f0);
        let had = p.bytes;
        if p.next <= g.f1 {
            for (y, x) in h.in_range(Range { f0: p.next, ..g }) {
                if !self.spend(1) {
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
        c.totals.put(&c.totals.positions, k, p, had, (k, PLACES), before);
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
                return match self.ask_positions(c, h, g) {
                    Some(before) => self.with_positions(c, h, g, before, |p| Num(p.get(&q).map_or(0, |v| v.until(g).len()) as f64)),
                    None => walked(None).map(|t| Num(t.filled as f64)),
                };
            }
            let (h2, s) = self.range(what.unwrap_or(range)).ok_or(VALUE)??;
            let k = ((self.index_of(h), g.f0, g.c0, g.c1), (self.index_of(h2), s.f0, s.c0));
            let Some(before) = c.totals.ask(k) else {
                let t = walked(Some((h2, s)))?;
                return t.error.map_or_else(|| t.result(n), Err);
            };
            let mut p = c.totals.take(&c.totals.groups, &k, g.f0);
            let had = p.bytes;
            if p.next <= g.f1 {
                for (f, x) in h.in_range(Range { f0: p.next, ..g }) {
                    if !self.spend(1) {
                        return Err(VALUE);
                    }
                    let y = cell_value(self.workbook, h2, s.f0.saturating_add(f - g.f0), s.c0.saturating_add(x.col as u32 - g.c0));
                    for q in keys(&value(self.workbook, h, x)) {
                        let e: &mut Group = p.of(q, 28);
                        match y {
                            Num(y) => e.push(f, y),
                            Error(z) => e.fail(f, z),
                            _ => {}
                        }
                    }
                }
                p.next = g.f1 + 1;
            }
            self.spend(1);
            let t = p.of.get_mut(&q).map_or_else(Total::default, |x| x.until(g.f1));
            c.totals.put(&c.totals.groups, k, p, had, k, before);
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
        let before = self.ask_positions(c, h, g)?;
        let mut wanted = vec![key(&criteria.val)?];
        if let Num(x) = criteria.val {
            // Numbers that differ in the last bits are equal, and may round to another key.
            for k in [-5., -2.5, 2.5, 5.].map(|k| num_key(x * (1. + k * f64::EPSILON))) {
                if !wanted.contains(&k) {
                    wanted.push(k);
                }
            }
        }
        let v = self.with_positions(c, h, g, before, |all| {
            let mut found = wanted.iter().filter_map(|k| all.get(k)).map(|v| v.until(g));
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
#[cfg(test)]
#[path = "eval_totals_tests.rs"]
mod tests;
