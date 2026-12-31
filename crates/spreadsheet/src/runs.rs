//! Columns of copied formulas, which are nearly all those of a big sheet, computed a stretch at a time: what
//! they read is known from the first one and the last one, so none of them has to look for what it needs.
//! What is not like that is left for `pass`, which goes one by one.
use super::*;

const MANY: usize = if cfg!(test) { 6 } else { 4_000 };
const LONG: u32 = if cfg!(test) { 2 } else { 64 };
/// With more than these there is more to look at among them than inside them.
const MAX_STRETCHES: usize = 400;
/// With more formulas out of the stretches it takes longer to tell which go first.
const MAX_APART: usize = 2_000;
/// From so many rows on it is done in parts at once. They are always as many: each one counts its work.
const WIDE: u32 = if cfg!(test) { 8 } else { 8_192 };
const PARTS: u32 = 4;

/// Formulas that are copies of the same one, in rows that follow each other.
struct Stretch {
    h: usize,
    c: u32,
    f0: u32,
    f1: u32,
    /// The cell where the expression is written.
    base: (u32, u32),
    e: Arc<Expr>,
    refs: Vec<(usize, Corner, Corner)>,
    state: State,
}
#[derive(Clone, Copy, PartialEq)]
enum State {
    Waits,
    Done,
    Left,
}
impl Stretch {
    /// What the one in row `f` reads with a reference.
    fn reads(&self, x: &(usize, Corner, Corner), f: u32) -> Range {
        let (df, dc) = (f as i64 - self.base.0 as i64, self.c as i64 - self.base.1 as i64);
        bbox(&move_to(&x.1, df, dc), &move_to(&x.2, df, dc))
    }
    fn takes(&self, h: usize, g: &Range) -> bool {
        self.h == h && (g.c0..=g.c1).contains(&self.c) && g.f0 <= self.f1 && self.f0 <= g.f1
    }
}

/// The one of a column that may go on in the next row.
enum Same<'a> {
    Copy(Box<Original>, &'a str),
    Shared(u32),
}
struct Open<'a> {
    f0: u32,
    f1: u32,
    same: Same<'a>,
}
/// The stretch, if it is long and nothing in it needs a closer look.
fn close(l: &Workbook, h: usize, c: u32, o: Open) -> Option<Stretch> {
    if o.f1 - o.f0 + 1 < LONG {
        return None;
    }
    let sheet = &l.sheets[h];
    let (base, t) = match &o.same {
        Same::Copy(x, t) => (x.at, *t),
        Same::Shared(k) => sheet.bases.get(k).map(|b| ((b.0, b.1 as u32), &*b.2))?,
    };
    if t.len() > MAX_COPIED || t.contains('[') {
        return None;
    }
    let mut d = Deps::default();
    deps(l, h, base, t, 0, &mut d);
    if d.row || d.named || d.always || !d.spans.is_empty() {
        return None;
    }
    let e = compile_cell(t)?;
    Some(Stretch { h, c, f0: o.f0, f1: o.f1, base, e: Arc::new(e), refs: d.ranges, state: State::Waits })
}

impl Open<'_> {
    /// Whether the formula `x`, at `p`, is a copy of these.
    fn has(&self, p: (u32, u32), x: &Formula) -> bool {
        match (&self.same, x) {
            (Same::Copy(a, _), Formula::Own(t)) => a.is_copy(p, t),
            (Same::Shared(a), Formula::Shared(b)) => a == b,
            _ => false,
        }
    }
    /// The same for those that come just after.
    fn goes_on(&self, c: u32, o: &Open) -> bool {
        self.f1 + 1 == o.f0
            && match (&self.same, &o.same) {
                (Same::Copy(a, _), Same::Copy(b, t)) => b.at == (o.f0, c) && a.is_copy(b.at, t),
                (Same::Shared(a), Same::Shared(b)) => a == b,
                _ => false,
            }
    }
}
/// The copies that there are in `v`, all of the same sheet, by column.
fn scan<'a>(l: &'a Workbook, v: &[Pos]) -> Vec<(u32, Open<'a>)> {
    #[derive(Default)]
    struct Column<'a> {
        open: Option<Open<'a>>,
        /// Those that were short, less those that were not.
        odd: u32,
    }
    let Some(first) = v.first() else { return vec![] };
    let formulas = &l.sheets[first.0].formulas;
    let (mut all, mut columns): (Vec<(u32, Open)>, Vec<Column>) = (vec![], vec![]);
    let mut k = 0;
    for &(_, f, c) in v {
        let at = |x: &(u32, u16, Formula)| (x.0, x.1 as u32);
        if formulas.get(k).is_none_or(|x| at(x) != (f, c)) {
            k += formulas[k..].partition_point(|x| at(x) < (f, c));
        }
        let Some(x) = formulas.get(k).filter(|x| at(x) == (f, c)) else { continue };
        k += 1;
        if columns.len() <= c as usize {
            columns.resize_with(c as usize + 1, Default::default);
        }
        let column = &mut columns[c as usize];
        if column.odd > MAX_ODD {
            continue;
        }
        if let Some(o) = column.open.as_mut().filter(|o| o.f1 + 1 == f && o.has((f, c), &x.2)) {
            o.f1 = f;
            continue;
        }
        // The first one, as it was typed, and those that were filled from it.
        if let (Some(o), Formula::Shared(b)) = (column.open.as_mut().filter(|o| o.f1 + 1 == f), &x.2) {
            let base = l.sheets[first.0].bases.get(b);
            if base.is_some_and(|b| matches!(&o.same, Same::Copy(a, _) if a.is_copy((b.0, b.1 as u32), &b.2))) {
                (o.f1, o.same) = (f, Same::Shared(*b));
                continue;
            }
        }
        if let Some(o) = column.open.take() {
            column.odd = if o.f1 - o.f0 < LONG { column.odd + 1 } else { 0 };
            all.push((c, o));
        }
        let same = match &x.2 {
            Formula::Shared(b) => Some(Same::Shared(*b)),
            Formula::Own(t) if t.len() <= MAX_COPIED => Original::new((f, c), t).map(|x| Same::Copy(Box::new(x), t)),
            Formula::Own(_) => None,
        };
        match same {
            Some(same) => column.open = Some(Open { f0: f, f1: f, same }),
            None => column.odd += 1,
        }
    }
    all.extend(columns.into_iter().enumerate().filter_map(|(c, x)| Some((c as u32, x.open?))));
    all
}
fn stretches(l: &Workbook, order: &[Pos]) -> Option<Vec<Stretch>> {
    let mut all = vec![];
    for v in order.chunk_by(|a, b| a.0 == b.0) {
        let mut open: Vec<(u32, Open)> = if v.len() < WIDE as usize {
            scan(l, v)
        } else {
            std::thread::scope(|t| {
                let v: Vec<_> = v.chunks(v.len().div_ceil(PARTS as usize)).map(|v| t.spawn(move || scan(l, v))).collect();
                v.into_iter().flat_map(|x| x.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
            })
        };
        open.sort_by_key(|x| (x.0, x.1.f0));
        let mut last: Option<(u32, Open)> = None;
        for (c, o) in open {
            match &mut last {
                Some((b, x)) if *b == c && x.goes_on(c, &o) => x.f1 = o.f1,
                x => all.extend(x.replace((c, o)).and_then(|(c, o)| close(l, v[0].0, c, o))),
            }
            if all.len() > MAX_STRETCHES {
                return None;
            }
        }
        all.extend(last.and_then(|(c, o)| close(l, v[0].0, c, o)));
    }
    (all.len() <= MAX_STRETCHES).then_some(all)
}

/// What may still be spent: cells read and bytes of new text.
#[derive(Clone, Copy)]
struct Left {
    work: u64,
    text: usize,
}
fn most_new() -> usize {
    #[cfg(test)]
    if LITTLE.get() {
        return 100_000;
    }
    MAX_NEW
}
impl Run {
    /// What fails is computed again by `pass`: all that is lost that way counts too, apart.
    fn left(&self) -> Left {
        Left { work: MAX_WORK.saturating_sub(self.work.max(self.lost)), text: most_new().saturating_sub(self.new) }
    }
}
/// The values of some of its rows, and what they cost. `None`: they have to be looked at one by one.
fn values(l: &Workbook, s: &Stretch, bad: &Maps, rows: std::ops::RangeInclusive<u32>, left: Left) -> (Option<Vec<Value>>, u64) {
    let (cache, none) = (crate::eval::Cache::default(), Maps::default());
    let (mut work, mut text) = (0, 0);
    let mut one = |f: u32| {
        let v = value(l, s, f, bad, &none, &cache, &mut work)?;
        text += if let Value::Txt(t) = &v { t.len() } else { 0 };
        (work <= left.work && text <= left.text).then_some(v)
    };
    let v = rows.map(&mut one).collect::<Option<Vec<_>>>();
    (v, work)
}
fn value(l: &Workbook, s: &Stretch, f: u32, bad: &Maps, none: &Maps, cache: &crate::eval::Cache, work: &mut u64) -> Option<Value> {
    let mut x = Ctx::new(l, &l.sheets[s.h], (f, s.c), s.base);
    (x.pending_items, x.without_result) = (Some(none), Some(bad));
    x.cache = Some(cache);
    x.count.here.set(true);
    let v = x.compute(&s.e);
    *work += x.count.cells.get() + s.refs.len() as u64;
    v.filter(|_| x.count.is_missing.get().is_none())
}

/// What cells of a column that follow each other had, for undo: only their results changed.
pub(crate) struct Were {
    h: usize,
    c: u32,
    f0: u32,
    old: Vec<(Kind, u64)>,
}
impl Were {
    pub(crate) fn range(&self) -> (usize, Range) {
        (self.h, Range { f0: self.f0, c0: self.c, f1: self.f0 + self.old.len().max(1) as u32 - 1, c1: self.c })
    }
    pub(crate) fn weight(&self) -> usize {
        self.old.len() * std::mem::size_of::<(Kind, u64)>() + 100
    }
    /// Puts back what they had, and keeps what they have.
    pub(crate) fn swap(&mut self, l: &mut Workbook) {
        let h = Arc::make_mut(&mut l.sheets[self.h]);
        let (mut k, mut at) = (h.rows.partition_point(|r| r.num < self.f0), 0);
        for (f, x) in (self.f0..).zip(&mut self.old) {
            while h.rows.get(k).is_some_and(|r| r.num < f) {
                k += 1;
            }
            let Some(n) = place(h, k, f, self.c, at) else { continue };
            at = n;
            h.own_row(k);
            let begin = h.rows[k].begin as usize;
            let q = &mut h.cells[begin + at];
            (*x, (q.kind, q.datum)) = ((q.kind, q.datum), *x);
        }
    }
}
/// Where the cell of column `c` is in row `f`, if it is the one at `k`. It is usually `at`, as in the one before.
fn place(h: &Sheet, k: usize, f: u32, c: u32, at: usize) -> Option<usize> {
    let r = h.rows.get(k).filter(|r| r.num == f)?;
    let cells = &h.cells[r.range()];
    if cells.get(at).is_some_and(|x| x.col as u32 == c) {
        return Some(at);
    }
    cells.binary_search_by_key(&c, |x| x.col as u32).ok()
}

/// Leaves the values in the cells, from row `f` down.
fn write(l: &mut Workbook, s: &Stretch, f: u32, v: impl IntoIterator<Item = Value>, run: &mut Run) {
    let h = Arc::make_mut(&mut l.sheets[s.h]);
    let waited = !h.no_value.is_empty();
    let mut k = h.row_index(f).unwrap_or(0);
    let mut at = 0;
    for (f, v) in (f..).zip(v) {
        // The rows with these formulas follow each other.
        while h.rows.get(k).is_some_and(|r| r.num < f) {
            k += 1;
        }
        let Some(n) = place(h, k, f, s.c, at) else { continue };
        at = n;
        let x = h.cells[h.rows[k].begin as usize + at];
        let same = match (&v, x.kind) {
            (Value::Num(n), Kind::Num) => f64::from_bits(x.datum) == *n,
            (Value::Empty, Kind::Num) => f64::from_bits(x.datum) == 0.,
            (Value::Txt(t), Kind::Inline) => h.texts.get((x.datum >> 24) as usize..(x.datum >> 24) as usize + (x.datum & 0xFF_FFFF) as usize) == Some(&**t),
            (Value::Log(b), Kind::Bool) => x.datum == *b as u64,
            (Value::Error(e), Kind::Error) => x.fault() == *e as usize,
            _ => false,
        };
        let p = (s.h, f, s.c);
        // Those that stay the same between others are kept too: they are all together.
        let apart = run.were.is_some() && !waited;
        if let Some(w) = run.were.as_mut().filter(|_| apart) {
            match w.last_mut() {
                Some(w) if (w.h, w.c, w.f0 + w.old.len() as u32) == (s.h, s.c, f) => w.old.push((x.kind, x.datum)),
                _ if same => {}
                _ => w.push(Were { h: s.h, c: s.c, f0: f, old: vec![(x.kind, x.datum)] }),
            }
        }
        if same && !(waited && h.no_value.contains(&(f, s.c))) {
            continue;
        }
        if run.quiet || apart {
            match run.changed.last_mut() {
                Some((h, r)) if (*h, r.c0, r.c1, r.f1 + 1) == (s.h, s.c, s.c, f) => r.f1 = f,
                _ => run.changed.push((s.h, Range::single(f, s.c))),
            }
        } else {
            run.photos.push(h.snapshot(p));
        }
        if let Value::Txt(t) = &v {
            run.new += t.len();
        }
        let (kind, datum) = h.stored(v);
        h.own_row(k);
        let begin = h.rows[k].begin as usize;
        let x = &mut h.cells[begin + at];
        (x.kind, x.datum) = (kind, datum);
    }
}

// So that they fail half way.
#[cfg(test)]
thread_local!(pub(crate) static LITTLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
#[cfg(test)]
thread_local!(pub(crate) static BACK: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
#[cfg(test)]
thread_local!(pub(crate) static DONE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });
#[cfg(test)]
thread_local!(pub(crate) static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
/// Computes the stretches of `order`, which is sorted, and returns the formulas that are left.
pub(super) fn stretch(l: &mut Workbook, order: Vec<Pos>, run: &mut Run) -> Vec<Pos> {
    #[cfg(test)]
    if OFF.get() {
        return order;
    }
    if order.len() < MANY || l.calculation.iterate || !run.circular.is_empty() || l.sheets.iter().any(|h| !h.arrays.is_empty() || !h.loaded) {
        return order;
    }
    let Some(mut all) = stretches(l, &order).filter(|v| !v.is_empty()) else { return order };
    let order = heads(l, order, &all, run);
    // Those that are not in any of them, and the ones without a result that nobody is going to compute.
    let mut apart = Maps::default();
    let mut bad = Maps::default();
    let inside = left(&order, &all, |_| true);
    inside.iter().for_each(|p| apart.put(*p));
    for (i, h) in l.sheets.iter().enumerate() {
        for (f, c) in &h.no_value {
            if order.binary_search(&(i, *f, *c)).is_err() && !h.is_in_circle(*f, *c) {
                bad.put((i, *f, *c));
            }
        }
    }
    loop {
        let mut moved = false;
        for k in 0..all.len() {
            let s = &all[k];
            if s.state != State::Waits {
                continue;
            }
            let (mut leave, mut wait, mut own) = (false, false, false);
            for x in &s.refs {
                let (a, b) = (s.reads(x, s.f0), s.reads(x, s.f1));
                let g = Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) };
                leave |= apart.any_found(x.0, &g).is_some() || bad.any_found(x.0, &g).is_some();
                wait |= all.iter().enumerate().any(|(j, o)| j != k && o.state == State::Waits && o.takes(x.0, &g));
                if s.takes(x.0, &g) {
                    // Reading only the rows above, they go from the first one down.
                    own = true;
                    leave |= a.f1 >= s.f0 || b.f1 >= s.f1;
                }
            }
            if wait && !leave {
                continue;
            }
            moved = true;
            let done = !leave && if own { downwards(l, s, &bad, run) } else { at_once(l, s, &bad, run) };
            if !done {
                (s.f0..=s.f1).for_each(|f| apart.put((s.h, f, s.c)));
            }
            #[cfg(test)]
            DONE.set(DONE.get() + done as u32);
            all[k].state = if done { State::Done } else { State::Left };
        }
        if !moved {
            break;
        }
    }
    let rest = if all.iter().all(|s| s.state == State::Done) { inside } else { left(&order, &all, |s| s.state == State::Done) };
    for i in 0..l.sheets.len() {
        if !l.sheets[i].no_value.is_empty() && all.iter().any(|s| s.h == i && s.state == State::Done) {
            let done = |f: u32, c: u32| all.iter().any(|s| s.state == State::Done && s.h == i && s.c == c && s.f0 <= f && f <= s.f1);
            Arc::make_mut(&mut l.sheets[i]).no_value.retain(|p| !done(p.0, p.1));
        }
    }
    rest
}
/// A running sum starts with a formula unlike the others, and one like that would leave its whole column to be
/// computed one by one. Those that need nothing of the stretches go first; the rest of `order` is returned.
fn heads(l: &mut Workbook, order: Vec<Pos>, all: &[Stretch], run: &mut Run) -> Vec<Pos> {
    let alone = left(&order, all, |_| true);
    if alone.is_empty() || alone.len() > MAX_APART {
        return order;
    }
    let mut waiting = Maps::default();
    alone.iter().for_each(|p| waiting.put(*p));
    let whole = |s: &Stretch, x: &(usize, Corner, Corner)| {
        let (a, b) = (s.reads(x, s.f0), s.reads(x, s.f1));
        Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) }
    };
    if !all.iter().any(|s| s.refs.iter().any(|x| waiting.any_found(x.0, &whole(s, x)).is_some())) {
        return order;
    }
    let mut reader = Reader::default();
    let mut rest: Vec<(Pos, Vec<Read>)> = alone.iter().map(|p| (*p, reader.read(l, *p))).filter(|x| !x.1 .1).map(|(p, x)| (p, x.0)).collect();
    rest.retain(|(_, v)| !v.iter().any(|r| all.iter().any(|s| r.reads(s.h) && s.takes(s.h, &r.range))));
    let mut first = vec![];
    // Those that need another one of these come after it nearly always.
    for _ in 0..8 {
        let before = first.len();
        rest.retain(|(p, v)| {
            let waits = v.iter().any(|r| r.any_found(&waiting).is_some());
            if !waits {
                waiting.remove(*p);
                first.push(*p);
            }
            waits
        });
        if first.len() == before {
            break;
        }
    }
    if first.is_empty() {
        return order;
    }
    // They are few, and there are no arrays: neither stretches nor cells taken or left.
    pass(l, &first, run);
    first.sort_unstable();
    order.into_iter().filter(|p| first.binary_search(p).is_err()).collect()
}
/// How those of `s` were goes with the rest, as they will be computed again.
fn one_by_one(l: &Workbook, s: &Stretch, run: &mut Run) {
    let Some(were) = &mut run.were else { return };
    let (own, rest) = std::mem::take(were).into_iter().partition(|w| s.takes(w.h, &w.range().1));
    *were = rest;
    #[cfg(test)]
    BACK.set(BACK.get() + own.len() as u32);
    for w in own {
        run.photos.extend((w.f0..).zip(w.old).map(|(f, old)| {
            let mut x = l.sheets[w.h].snapshot((w.h, f, w.c));
            x.cell.iter_mut().for_each(|x| (x.kind, x.datum) = old);
            x
        }));
    }
}
/// Those of `order` out of the stretches that count.
fn left(order: &[Pos], all: &[Stretch], counts: impl Fn(&Stretch) -> bool) -> Vec<Pos> {
    // By sheet and column: this is asked of each cell.
    let mut by: Vec<Vec<Vec<(u32, u32)>>> = vec![];
    let mut n = 0;
    for s in all.iter().filter(|s| counts(s)) {
        by.resize_with(by.len().max(s.h + 1), Vec::new);
        let sheet = &mut by[s.h];
        sheet.resize_with(sheet.len().max(s.c as usize + 1), Vec::new);
        sheet[s.c as usize].push((s.f0, s.f1));
        n += (s.f1 - s.f0 + 1) as usize;
    }
    if n == order.len() {
        return vec![];
    }
    let within = |p: &Pos| by.get(p.0).and_then(|v| v.get(p.2 as usize)).is_some_and(|v| v.iter().any(|x| x.0 <= p.1 && p.1 <= x.1));
    order.iter().filter(|p| !within(p)).copied().collect()
}
/// None of them reads another one.
fn at_once(l: &mut Workbook, s: &Stretch, bad: &Maps, run: &mut Run) -> bool {
    let (n, left) = (s.f1 - s.f0 + 1, run.left());
    let parts: Vec<(Option<Vec<Value>>, u64)> = if n < WIDE {
        vec![values(l, s, bad, s.f0..=s.f1, left)]
    } else {
        let l = &*l;
        let part = |k: u32| s.f0 + (n as u64 * k as u64 / PARTS as u64) as u32;
        // Each one its share: how much is computed does not depend on which goes first.
        let left = Left { work: left.work / PARTS as u64, text: left.text / PARTS as usize };
        std::thread::scope(|t| {
            let v: Vec<_> = (0..PARTS).map(|k| t.spawn(move || values(l, s, bad, part(k)..=part(k + 1) - 1, left))).collect();
            v.into_iter().map(|x| x.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        })
    };
    let work = parts.iter().map(|x| x.1).sum::<u64>();
    let Some(v) = parts.into_iter().map(|x| x.0).collect::<Option<Vec<_>>>() else {
        run.lost = run.lost.saturating_add(work);
        return false;
    };
    run.work += work;
    write(l, s, s.f0, v.into_iter().flatten(), run);
    true
}
/// Each one may read those above.
fn downwards(l: &mut Workbook, s: &Stretch, bad: &Maps, run: &mut Run) -> bool {
    let (cache, none) = (crate::eval::Cache::default(), Maps::default());
    let (mut work, left) = (0, run.left());
    for f in s.f0..=s.f1 {
        let v = value(l, s, f, bad, &none, &cache, &mut work).filter(|_| work <= left.work && run.new <= most_new());
        // What has been written is right: it is computed again with the rest.
        let Some(v) = v else {
            run.laid = true;
            run.lost = run.lost.saturating_add(work);
            one_by_one(l, s, run);
            return false;
        };
        write(l, s, f, [v], run);
        cache.invalidate((s.h, f, s.c));
    }
    run.work += work;
    true
}

#[cfg(test)]
#[path = "runs_tests.rs"]
mod tests;
