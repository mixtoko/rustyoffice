//! Conditional formats and validations go with the cells that are copied, filled or put in, as
//! their other formats do. In the same sheet the rule takes in the new cells; in another one it
//! gets a copy.
use ooxml::light_sort::LightSort as _;
use crate::areas::{bounds, intersect, subtract};
use crate::conditional::CfRule;
use crate::edit::{Clipboard, Editor, R};
use crate::functions::shift;
use crate::rules::{NewRule, RuleSource};
use crate::validation::Validation;
use crate::{Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

/// Pieces that one rule can get at once: with more it is left as it is, and so it is said.
const MAX_PIECES: usize = 300;
/// The same before those that touch are joined.
const MAX_LOOSE: usize = 5_000;
/// Rules of a sheet that can be changed at all.
const MAX_RULES: usize = 10_000;
/// Pairs of ranges that one change can look at, whatever the rules of the sheet are.
const MAX_WORK: usize = 500_000;

// What has been done, counted by the tests.
#[cfg(test)]
thread_local!(static DONE: Cell<usize> = const { Cell::new(0) });
fn did(_n: usize) {
    #[cfg(test)]
    DONE.set(DONE.get() + _n);
}

/// Pairs of ranges that can still be looked at.
struct Work(usize);
impl Work {
    fn new() -> Work {
        Work(MAX_WORK)
    }
    fn take(&mut self, n: usize) -> bool {
        let fits = n <= self.0;
        did(if fits { n } else { 0 });
        self.0 -= if fits { n } else { 0 };
        fits
    }
}

/// Cells that get what others have: `from` is repeated all over `to`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spread {
    pub from: Range,
    pub to: Range,
    pub transpose: bool,
}
/// The first cell of a rule, where its formulas are seen from.
pub(crate) fn corner(v: &[Range]) -> (u32, u32) {
    (v.iter().map(|r| r.f0).min().unwrap_or(0), v.iter().map(|r| r.c0).min().unwrap_or(0))
}
/// The same cells in fewer ranges, where those one after another make one.
fn joined(v: Vec<Range>) -> Vec<Range> {
    let mut v: Vec<(usize, Range)> = v.into_iter().enumerate().collect();
    // Down and across in turns, while there is something to join. Each turn that goes on has fewer.
    let (mut down, mut idle) = (true, 0);
    while idle < 2 && v.len() > 1 {
        let side = |r: &Range| if down { ((r.c0, r.c1), (r.f0, r.f1)) } else { ((r.f0, r.f1), (r.c0, r.c1)) };
        v.light_sort_by_key(|x| (side(&x.1), x.0));
        let before = v.len();
        did(before);
        v.dedup_by(|b, a| {
            let ((k, x), (j, y)) = (side(&a.1), side(&b.1));
            let one = k == j && y.0 <= x.1.saturating_add(1);
            if one {
                a.0 = a.0.min(b.0);
                if down { a.1.f1 = x.1.max(y.1) } else { a.1.c1 = x.1.max(y.1) }
            }
            one
        });
        idle = if v.len() == before { idle + 1 } else { 0 };
        down = !down;
    }
    v.light_sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}
impl Spread {
    /// Where the cells of `r` get to. `None` if they are too many pieces.
    fn land(&self, r: Range) -> Option<Vec<Range>> {
        let Some(x) = intersect(r, self.from) else { return Some(vec![]) };
        let (o, t) = (self.from, self.to);
        let mut x = Range { f0: x.f0 - o.f0, f1: x.f1 - o.f0, c0: x.c0 - o.c0, c1: x.c1 - o.c0 };
        let (mut rows, mut cols) = (o.f1 - o.f0 + 1, o.c1 - o.c0 + 1);
        if self.transpose {
            x = Range { f0: x.c0, f1: x.c1, c0: x.f0, c1: x.f1 };
            (rows, cols) = (cols, rows);
        }
        // Along each side: all of it, or a piece of each repetition.
        let side = |a: u32, b: u32, n: u32, t0: u32, t1: u32| -> Option<Vec<(u32, u32)>> {
            if a == 0 && b + 1 == n {
                return Some(vec![(t0, t1)]);
            }
            let v: Vec<_> = (t0..=t1).step_by(n as usize).take(MAX_PIECES + 1).map(|k| (k + a, k.saturating_add(b).min(t1))).filter(|x| x.0 <= t1).collect();
            (v.len() <= MAX_PIECES).then_some(v)
        };
        let (rows, cols) = (side(x.f0, x.f1, rows, t.f0, t.f1)?, side(x.c0, x.c1, cols, t.c0, t.c1)?);
        (rows.len() * cols.len() <= MAX_PIECES).then(|| rows.iter().flat_map(|f| cols.iter().map(move |c| Range { f0: f.0, f1: f.1, c0: c.0, c1: c.1 })).collect())
    }
}
/// What becomes of the cells of a rule.
enum Cover {
    Same,
    Now(Vec<Range>),
    /// Too much work, or too many pieces: it is left as it is.
    TooMany,
}
/// What a rule covers when it leaves the cells of `cleared` and takes those of `gets`.
fn covers(old: &[Range], cleared: &[Range], gets: &[Range], w: &mut Work) -> Cover {
    did(old.len());
    // Its ranges are cut only where they have to: most of them are far from the change.
    let Some(place) = bounds(cleared).into_iter().chain(bounds(gets)).reduce(|a, b| Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) }) else { return Cover::Same };
    let near: Vec<Range> = old.iter().filter(|r| intersect(**r, place).is_some()).copied().collect();
    if near.is_empty() && gets.is_empty() {
        return Cover::Same;
    }
    if !w.take((near.len() + gets.len()) * (cleared.len() + gets.len())) {
        return Cover::TooMany;
    }
    let rest = |v: &[Range], w: &[Range]| w.iter().fold(v.to_vec(), |v, x| v.into_iter().flat_map(|r| subtract(r, *x)).collect::<Vec<_>>());
    let new = rest(gets, &near);
    let lost = cleared.iter().flat_map(|t| near.iter().filter_map(|r| intersect(*r, *t))).collect::<Vec<_>>();
    if new.is_empty() && rest(&lost, gets).is_empty() {
        return Cover::Same;
    }
    let out = rest(cleared, gets);
    let mut v = Vec::with_capacity(old.len() + new.len());
    for r in old {
        if intersect(*r, place).is_some() { v.extend(rest(&[*r], &out)) } else { v.push(*r) }
    }
    v.extend(new);
    let v = joined(v);
    if v.len() > old.len() + MAX_PIECES { Cover::TooMany } else { Cover::Now(v) }
}

/// The new list of rules of a sheet, or nothing if it stays the same; and whether some rule could
/// not go where its cells went.
struct New<T> {
    list: Option<Vec<T>>,
    left: bool,
}
impl<T> Default for New<T> {
    fn default() -> New<T> {
        New { list: None, left: false }
    }
}

/// How far the first cell of a range is from that of another.
fn apart(from: &[Range], to: &[Range]) -> (i64, i64) {
    let (a, z) = (corner(from), corner(to));
    (z.0 as i64 - a.0 as i64, z.1 as i64 - a.1 as i64)
}
/// What a rule says when its cells are others.
fn seen(v: &Validation, to: Vec<Range>) -> Validation {
    let (df, dc) = apart(&v.ranges, &to);
    Validation { f1: shift(&v.f1, df, dc), f2: shift(&v.f2, df, dc), order: v.order.filter(|_| (df, dc) == (0, 0)), ranges: to, ..v.clone() }
}
fn same_rule(a: &CfRule, b: &CfRule) -> bool {
    did(a.ranges.len() + b.ranges.len());
    let (df, dc) = apart(&a.ranges, &b.ranges);
    a.dxf == b.dxf && a.def.kind == b.def.kind && a.def.seen_from(df, dc) == b.def
}
fn same_validation(a: &Validation, b: &Validation) -> bool {
    did(a.ranges.len() + b.ranges.len());
    a.class == b.class && Validation { order: b.order, ..seen(a, b.ranges.clone()) } == *b
}

/// What a list of rules is made of, for conditional formats and for what cells accept.
trait Ruled {
    fn ranges(&self) -> &[Range];
    fn order(&self) -> Option<u32>;
    /// Cheap to compare: two rules that say the same have it equal.
    fn look(&self) -> u64;
    /// Its formulas as from the middle of a sheet, which two rules that say the same have equal.
    fn key(&self) -> u64;
    fn same(&self, other: &Self) -> bool;
    /// What it says of a cell depends on that cell only, not on the rest of its cells.
    fn by_cell(&self) -> bool;
}
fn hashed(x: impl Hash) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}
fn from_middle<'a>(ranges: &[Range], f: impl Iterator<Item = &'a String>) -> u64 {
    did(ranges.len());
    let a = corner(ranges);
    let (df, dc) = (MAX_ROWS as i64 / 2 - a.0 as i64, MAX_COLS as i64 / 2 - a.1 as i64);
    hashed(f.map(|f| shift(f, df, dc)).collect::<Vec<_>>())
}
impl Ruled for CfRule {
    fn ranges(&self) -> &[Range] {
        &self.ranges
    }
    fn order(&self) -> Option<u32> {
        Some(self.order)
    }
    fn look(&self) -> u64 {
        let d = &self.def;
        // The colours and the ends of a scale tell apart those without formulas.
        let more = (!self.by_cell()).then(|| format!("{:?}{:?}{:?}{}{:?}{}", d.colors, d.limits, d.bar, d.icons, d.own_icons, d.range));
        hashed((self.dxf, &d.kind, &d.operator, &d.text, d.formulas.len(), more))
    }
    fn key(&self) -> u64 {
        from_middle(&self.ranges, self.def.formulas.iter())
    }
    fn same(&self, other: &CfRule) -> bool {
        same_rule(self, other)
    }
    fn by_cell(&self) -> bool {
        !matches!(self.def.kind.as_str(), "colorScale" | "dataBar" | "iconSet" | "top10" | "aboveAverage" | "duplicateValues" | "uniqueValues")
    }
}
impl Ruled for Validation {
    fn ranges(&self) -> &[Range] {
        &self.ranges
    }
    fn order(&self) -> Option<u32> {
        self.order
    }
    fn look(&self) -> u64 {
        hashed((&self.operator, self.f1.is_empty(), self.f2.is_empty(), self.blank, self.dropdown, &self.input, &self.error))
    }
    fn key(&self) -> u64 {
        from_middle(&self.ranges, [&self.f1, &self.f2].into_iter())
    }
    fn same(&self, other: &Validation) -> bool {
        same_validation(self, other)
    }
    fn by_cell(&self) -> bool {
        true
    }
}

/// A rule that cells bring, and where it gets to: `None` if that is in too many pieces.
type Bring<T> = (T, Option<Vec<Range>>);

/// The rules of a sheet when some of its cells take others: which cells each one has now, and the
/// ones that are new to the sheet. A rule that the sheet already has takes in more cells.
struct Settled<T> {
    covers: Vec<Cover>,
    new: Vec<(T, Vec<Range>)>,
    left: bool,
}
fn settled<T: Ruled + Clone>(own: &[T], cleared: &[Range], brings: &[Bring<T>]) -> Settled<T> {
    // Two rules are compared for real only if their keys are the same, and those are worked out
    // only for the ones that look alike: a sheet can have thousands.
    const TRIES: usize = 8;
    let looks: HashSet<u64> = brings.iter().map(|b| b.0.look()).collect();
    let mut same: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    let mut by_order: HashMap<(u64, u64, u32), usize> = HashMap::new();
    if !brings.is_empty() {
        for (i, r) in own.iter().enumerate() {
            let look = r.look();
            if looks.contains(&look) {
                let key = r.key();
                same.entry((look, key)).or_default().push(i);
                r.order().map(|o| by_order.insert((look, key, o), i));
            }
        }
    }
    let mut gets: Vec<Vec<Range>> = vec![vec![]; own.len()];
    let mut stays = vec![false; own.len()];
    let mut taken = vec![false; own.len()];
    let mut new: Vec<(T, Vec<Range>)> = vec![];
    let mut fresh: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    let mut left = false;
    for (b, to) in brings {
        let k = (b.look(), b.key());
        // The very rule it came from, if it is still there; if not, any that says the same.
        let itself = b.order().and_then(|o| by_order.get(&(k.0, k.1, o))).copied().filter(|i| b.same(&own[*i]));
        let found = itself.or_else(|| same.get(&k)?.iter().copied().filter(|i| b.by_cell() || !taken[*i]).take(TRIES).find(|i| b.same(&own[*i])));
        found.inspect(|i| taken[*i] = true);
        match (found, to) {
            (Some(i), None) => (stays[i], left) = (true, true),
            (None, None) => left = true,
            (_, Some(to)) if to.is_empty() => {}
            (Some(i), Some(to)) => gets[i].extend(to),
            (None, Some(to)) => {
                let twins = fresh.entry(k).or_default();
                match twins.iter().copied().take(TRIES).find(|i| b.by_cell() && b.same(&new[*i].0)) {
                    Some(i) => new[i].1.extend(to),
                    None => {
                        twins.push(new.len());
                        new.push((b.clone(), to.clone()));
                    }
                }
            }
        }
    }
    let mut w = Work::new();
    let covers = own.iter().zip(gets).zip(stays).map(|((r, gets), stays)| {
        let c = if stays { Cover::Same } else { covers(r.ranges(), cleared, &joined(gets), &mut w) };
        left |= matches!(c, Cover::TooMany);
        c
    }).collect();
    new.retain_mut(|(_, to)| {
        *to = joined(std::mem::take(to));
        left |= to.len() > MAX_PIECES;
        to.len() <= MAX_PIECES
    });
    Settled { covers, new, left }
}

fn formats(l: &Workbook, i: usize, cleared: &[Range], brings: &[Bring<CfRule>]) -> New<NewRule> {
    let own = &l.sheets[i].conditional;
    if own.len() + brings.len() > MAX_RULES {
        return New { list: None, left: true };
    }
    let s = settled(own, cleared, brings);
    let mut list: Vec<NewRule> = vec![];
    let mut changed = false;
    for (r, c) in own.iter().zip(s.covers) {
        match c {
            Cover::Now(v) => {
                changed = true;
                if !v.is_empty() {
                    list.push(NewRule { ranges: v, source: RuleSource::Moved(r.order) });
                }
            }
            _ => list.push(NewRule { ranges: r.ranges.clone(), source: RuleSource::Equals(r.order) }),
        }
    }
    for (r, to) in s.new.into_iter().filter(|b| b.0.is_known()) {
        let (df, dc) = apart(&r.ranges, &to);
        changed = true;
        let mut def = r.def.seen_from(df, dc);
        // One about texts that only has its formula.
        if def.text.is_empty() && !def.formulas.is_empty() && matches!(def.kind.as_str(), "containsText" | "notContainsText" | "beginsWith" | "endsWith") {
            def.kind = "expression".into();
        }
        list.push(NewRule { ranges: to, source: RuleSource::Like(Box::new(def), r.dxf) });
    }
    New { list: changed.then_some(list), left: s.left }
}
fn accepts(l: &Workbook, i: usize, cleared: &[Range], brings: &[Bring<Validation>]) -> New<Validation> {
    let own = &l.sheets[i].validations;
    if own.len() + brings.len() > MAX_RULES {
        return New { list: None, left: true };
    }
    let s = settled(own, cleared, brings);
    let mut list = vec![];
    let mut changed = false;
    for (v, c) in own.iter().zip(s.covers) {
        match c {
            Cover::Now(to) => {
                changed = true;
                if !to.is_empty() {
                    list.push(seen(v, to));
                }
            }
            _ => list.push(v.clone()),
        }
    }
    for (v, to) in s.new {
        changed = true;
        list.push(Validation { order: None, ..seen(&v, to) });
    }
    New { list: changed.then_some(list), left: s.left }
}

/// The rules that some cells have, as their formats and what they accept.
#[derive(Clone, Default, Debug)]
pub struct CellRules {
    formats: Vec<CfRule>,
    accepts: Vec<Validation>,
    /// Some are in too many pieces to go.
    left: bool,
}
impl CellRules {
    pub(crate) fn of(h: &Sheet, r: Range) -> CellRules {
        let near = |v: &[Range]| v.iter().any(|x| intersect(*x, r).is_some());
        CellRules { formats: h.conditional.iter().filter(|c| near(&c.ranges)).cloned().collect(), accepts: h.validations.iter().filter(|v| near(&v.ranges)).cloned().collect(), left: false }
    }
    /// The same as if each piece of the sheet was in the place where it was copied to.
    pub(crate) fn gathered(h: &Sheet, v: &[Spread]) -> CellRules {
        let (left, w) = (Cell::new(false), RefCell::new(Work::new()));
        let land = |r: &[Range]| {
            let to = land_all(v, r, &mut w.borrow_mut());
            left.set(left.get() || to.is_none());
            to.filter(|v| !v.is_empty())
        };
        let formats = h.conditional.iter().filter_map(|c| {
            let to = land(&c.ranges)?;
            let (df, dc) = apart(&c.ranges, &to);
            let mut c = c.clone();
            (c.def, c.ranges) = (c.def.seen_from(df, dc), to);
            Some(c)
        }).collect();
        let accepts = h.validations.iter().filter_map(|x| Some(seen(x, land(&x.ranges)?))).collect();
        CellRules { formats, accepts, left: left.get() }
    }
    /// What they say in another sheet, once the cells of `from` are cut and taken there: `fix` says each formula as
    /// those cells would.
    fn sent(&self, from: Range, (df, dc): (i64, i64), fix: &dyn Fn(&str) -> Option<String>) -> CellRules {
        let part = |v: &[Range]| v.iter().filter_map(|r| intersect(*r, from)).collect::<Vec<_>>();
        let there = |v: &mut Vec<Range>| v.iter_mut().for_each(|r| {
            let m = |x: u32, d: i64| (x as i64 + d) as u32;
            *r = Range { f0: m(r.f0, df), f1: m(r.f1, df), c0: m(r.c0, dc), c1: m(r.c1, dc) };
        });
        let say = |t: &mut String| *t = fix(t).unwrap_or(std::mem::take(t));
        let formats = self.formats.iter().map(|c| (c, part(&c.ranges))).filter(|x| !x.1.is_empty()).map(|(c, to)| {
            let (a, b) = apart(&c.ranges, &to);
            let mut c = c.clone();
            (c.def, c.ranges) = (c.def.seen_from(a, b), to);
            c.def.formulas.iter_mut().for_each(say);
            c.def.limits.iter_mut().for_each(|l| say(&mut l.value));
            there(&mut c.ranges);
            c
        });
        let accepts = self.accepts.iter().map(|v| (v, part(&v.ranges))).filter(|x| !x.1.is_empty()).map(|(v, to)| {
            let mut v = seen(v, to);
            [&mut v.f1, &mut v.f2].into_iter().for_each(say);
            there(&mut v.ranges);
            v
        });
        CellRules { formats: formats.collect(), accepts: accepts.collect(), left: self.left }
    }
    pub(crate) fn only_formats(self) -> CellRules {
        CellRules { accepts: vec![], ..self }
    }
}
/// Where the cells of `r` get to, in as few pieces as they can be.
fn land_all(v: &[Spread], r: &[Range], w: &mut Work) -> Option<Vec<Range>> {
    if !w.take(v.len() * r.len()) {
        return None;
    }
    let mut o = vec![];
    for (s, r) in v.iter().flat_map(|s| r.iter().map(move |r| (s, r))) {
        o.extend(s.land(*r)?);
        if o.len() > MAX_LOOSE {
            return None;
        }
    }
    Some(joined(o)).filter(|o| o.len() <= MAX_PIECES)
}
/// What changes of the rules of a sheet when some cells get what others have.
#[derive(Default)]
pub(crate) struct Carried {
    formats: New<NewRule>,
    accepts: New<Validation>,
}
impl Carried {
    /// Nothing to do, nor to say.
    pub(crate) fn is_empty(&self) -> bool {
        self.formats.list.is_none() && self.accepts.list.is_none() && !self.formats.left && !self.accepts.left
    }
    pub(crate) fn only_formats(self) -> Carried {
        Carried { accepts: Default::default(), ..self }
    }
    /// The rules are in too many pieces, and none is looked at.
    fn too_many() -> Carried {
        Carried { formats: New { list: None, left: true }, ..Default::default() }
    }
}

impl Editor {
    /// Pasting: the cells take the rules of what was copied, and leave the ones they had.
    pub(crate) fn pasted_rules(&self, l: &Workbook, i: usize, what: &Clipboard, dest: Range, transpose: bool) -> Carried {
        self.landed_rules(l, i, what, &what.carries, what.range, dest, transpose)
    }
    /// The same when the cells were cut from another sheet, called `name`: what they look at in it goes on being there.
    pub(crate) fn sent_rules(&self, l: &Workbook, i: usize, what: &Clipboard, dest: Range, name: &str, op: &crate::structure::Op) -> Carried {
        let by = (dest.f0 as i64 - what.range.f0 as i64, dest.c0 as i64 - what.range.c0 as i64);
        let c = what.carries.sent(what.range, by, &|t| crate::structure::fix(t, true, name, op));
        self.landed_rules(l, i, what, &c, dest, dest, false)
    }
    fn landed_rules(&self, l: &Workbook, i: usize, what: &Clipboard, carries: &CellRules, o: Range, dest: Range, transpose: bool) -> Carried {
        // Whole columns and rows are pasted as far as they are used.
        // As when filling, a list with a filter keeps its own.
        if !Self::unseen(&l.sheets[i], dest, what, Self::one_target(dest, what, transpose).0).is_empty() {
            return Carried::default();
        }
        let (rows, cols) = if transpose { (dest.c1 - dest.c0, dest.f1 - dest.f0) } else { (dest.f1 - dest.f0, dest.c1 - dest.c0) };
        let from = Range { f1: if o.f1 - o.f0 == MAX_ROWS - 1 { o.f0 + rows } else { o.f1 }, c1: if o.c1 - o.c0 == MAX_COLS - 1 { o.c0 + cols } else { o.c1 }, ..o };
        self.spread(l, i, &[Spread { from, to: dest, transpose }], carries)
    }
    /// Filling: the same, with the rules that the sheet has now.
    pub(crate) fn filled_rules(&self, l: &Workbook, i: usize, v: &[Spread]) -> Carried {
        let Some(from) = bounds(&v.iter().map(|s| s.from).collect::<Vec<_>>()) else { return Carried::default() };
        self.spread(l, i, v, &CellRules::of(&l.sheets[i], from))
    }
    pub(crate) fn spread(&self, l: &Workbook, i: usize, v: &[Spread], c: &CellRules) -> Carried {
        let h = &l.sheets[i];
        // Nothing to look at in most sheets.
        if self.is_csv() || h.protected || c.formats.is_empty() && c.accepts.is_empty() && h.conditional.is_empty() && h.validations.is_empty() {
            return Carried::default();
        }
        if v.len() > MAX_PIECES {
            return Carried::too_many();
        }
        let cleared: Vec<Range> = v.iter().map(|s| s.to).collect();
        let mut w = Work::new();
        let f: Vec<_> = c.formats.iter().map(|r| (r.clone(), land_all(v, &r.ranges, &mut w))).collect();
        let a: Vec<_> = c.accepts.iter().map(|r| (r.clone(), land_all(v, &r.ranges, &mut w))).collect();
        let mut o = Carried { formats: formats(l, i, &cleared, &f), accepts: accepts(l, i, &cleared, &a) };
        o.formats.left |= c.left;
        o
    }
    /// The cells of `r` were taken somewhere else.
    pub(crate) fn emptied_rules(&self, l: &Workbook, i: usize, r: Range) -> Carried {
        Carried { formats: formats(l, i, &[r], &[]), accepts: accepts(l, i, &[r], &[]) }
    }
    /// Puts them, without a step of their own.
    pub(crate) fn put_rules(&mut self, l: &mut Workbook, i: usize, c: Carried) -> R<()> {
        self.rules_left |= c.formats.left || c.accepts.left;
        if c.formats.list.is_none() && c.accepts.list.is_none() {
            return Ok(());
        }
        self.unrecorded(|s| {
            if let Some(v) = c.formats.list {
                s.conditional(l, i, v)?;
            }
            c.accepts.list.map_or(Ok(()), |v| s.set_validations(l, i, v))
        })
    }
    /// [`Editor::change`] of cells of one sheet, with the rules they take, as one step.
    pub(crate) fn change_with_rules(&mut self, l: &mut Workbook, i: usize, v: Vec<crate::cells::Change>, focus: Range, c: Carried) -> R<()> {
        // Taller letters may have come to them.
        let mut rows: Vec<u32> = v.iter().map(|x| x.0).filter(|f| *f - focus.f0.min(*f) <= 5000).collect();
        rows.dedup();
        if c.is_empty() {
            self.change(l, i, v, focus)?;
        } else {
            self.whole(l, (i, focus), |s, l| {
                s.change_unrecorded(l, vec![(i, v)])?;
                s.put_rules(l, i, c)
            })?;
        }
        if !rows.is_empty() {
            self.heights(l, i, rows);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Axis2;
    use crate::rules::{Definition, Format};
    use crate::validation::Class;
    fn r(s: &str) -> Range {
        Range::read(s).unwrap()
    }
    fn list(v: &[Range]) -> String {
        v.iter().map(|r| r.a1()).collect::<Vec<_>>().join(" ")
    }
    /// Two sheets, and in the first a rule in A2:A5, `B2>1`, and a list in C2:C5.
    fn workbook() -> (Workbook, Editor) {
        let mut q = crate::blank::template("Uno");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        e.write(&mut l, 0, (0..6).flat_map(|f| (0..3).map(move |c| (f, c, (f + c).to_string()))).collect()).unwrap();
        let def = Definition { kind: "expression".into(), formulas: vec!["B2>1".into()], ..Default::default() };
        let source = RuleSource::New(def, Some(Format { bold: true, ..Default::default() }));
        e.conditional(&mut l, 0, vec![NewRule { ranges: vec![r("A2:A5")], source }]).unwrap();
        e.validate(&mut l, 0, r("C2:C5"), Some(Validation { class: Class::Own, f1: "D2>0".into(), ..Default::default() })).unwrap();
        (l, e)
    }
    fn has(l: &Workbook, i: usize) -> Vec<String> {
        let h = &l.sheets[i];
        let f = h.conditional.iter().map(|c| format!("{} {}", list(&c.ranges), c.def.formulas[0]));
        f.chain(h.validations.iter().map(|v| format!("{} {}", list(&v.ranges), v.f1))).collect()
    }
    fn paste(l: &mut Workbook, e: &mut Editor, from: &str, i: usize, to: &str, cut: bool) {
        let c = Editor::copy(l, 0, r(from), String::new(), cut);
        e.paste(l, i, r(to), &c, false).unwrap();
    }

    #[test]
    fn rules_go_with_what_is_copied() {
        let (mut l, mut e) = workbook();
        let before = has(&l, 0);
        let steps = e.done.len();
        // Below, on the same rule, and in cells that are before it.
        paste(&mut l, &mut e, "A4:C5", 0, "A8", false);
        assert_eq!(has(&l, 0), ["A2:A5 A8:A9 B2>1", "C2:C5 C8:C9 D2>0"]);
        assert_eq!(e.done.len(), steps + 1);
        e.undo(&mut l, false).unwrap();
        assert_eq!(has(&l, 0), before);
        paste(&mut l, &mut e, "A4:C4", 0, "A3", false);
        assert_eq!(has(&l, 0), before);
        paste(&mut l, &mut e, "A3:C3", 0, "A1", false);
        assert_eq!(has(&l, 0), ["A1:A5 B1>1", "C1:C5 D1>0"]);
        let g = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(has(&g, 0), has(&l, 0));
        e.undo(&mut l, false).unwrap();
        // Repeated, with cells between that have nothing.
        paste(&mut l, &mut e, "A5:A6", 0, "E1:E4", false);
        assert_eq!(has(&l, 0)[0], "A2:A5 E1 E3 B1>1");
        e.undo(&mut l, false).unwrap();
        // What has no rules takes them away.
        paste(&mut l, &mut e, "B2:B3", 0, "A2", false);
        assert_eq!(has(&l, 0), ["A4:A5 B4>1", "C2:C5 D2>0"]);
        e.undo(&mut l, false).unwrap();
        // Pasted twice, still one rule.
        let c = Editor::copy(&l, 0, r("A3"), String::new(), false);
        e.paste(&mut l, 0, r("A10"), &c, false).unwrap();
        e.paste(&mut l, 0, r("A1"), &c, false).unwrap();
        assert_eq!(has(&l, 0)[0], "A1:A5 A10 B1>1");
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        // Another sheet, copied and cut: the column that was not cut stays where it was.
        paste(&mut l, &mut e, "A2:C3", 1, "B4", false);
        assert_eq!((has(&l, 0), has(&l, 1)), (before.clone(), vec!["B4:B5 C4>1".into(), "D4:D5 E4>0".into()]));
        assert_eq!(l.sheets[1].conditional[0].dxf, l.sheets[0].conditional[0].dxf);
        e.undo(&mut l, false).unwrap();
        paste(&mut l, &mut e, "A2:C3", 1, "B4", true);
        assert_eq!((has(&l, 0), has(&l, 1)), (vec!["A4:A5 B4>1".to_string(), "C4:C5 D4>0".into()], vec!["B4:B5 C4>1".to_string(), "D4:D5 'Uno'!D2>0".into()]));
        e.undo(&mut l, false).unwrap();
        assert_eq!((has(&l, 0), has(&l, 1).len()), (before, 0));
    }
    #[test]
    fn rules_go_with_the_brush_and_loose_ranges() {
        let (mut l, mut e) = workbook();
        let before = has(&l, 0);
        let steps = e.done.len();
        // The brush carries how it looks, not what it accepts.
        let look = crate::cells::Look::of(&l.sheets[0], r("A3:C3"));
        e.paint_format(&mut l, 0, r("A8:C9"), &look).unwrap();
        assert_eq!((has(&l, 0), e.done.len()), (vec!["A2:A5 A8:A9 B2>1".to_string(), "C2:C5 D2>0".into()], steps + 1));
        e.undo(&mut l, false).unwrap();
        assert_eq!(has(&l, 0), before);
        // Rows 1, 3 and 5, together.
        let c = Editor::copy_many(&l, 0, &[r("A1:C1"), r("A3:C3"), r("A5:C5")], String::new()).unwrap();
        e.paste(&mut l, 1, r("A1"), &c, false).unwrap();
        assert_eq!(has(&l, 1), ["A2:A3 B2>1", "C2:C3 D2>0"]);
        e.undo(&mut l, false).unwrap();
        e.paste_special(&mut l, 1, r("A1"), &c, crate::paste::Special { what: crate::paste::Paste::Formats, transpose: true, ..Default::default() }).unwrap();
        assert_eq!(has(&l, 1), ["B1:C1 C1>1"]);
        e.undo(&mut l, false).unwrap();
        // And those that a filter lets see: 1, 2, 4 and 6.
        e.filter_values(&mut l, 0, Some(r("A1:C6"))).unwrap();
        e.filter_column(&mut l, 0, 0, Some(vec!["1".into(), "3".into(), "5".into()])).unwrap();
        let c = Editor::copy(&l, 0, r("A1:C6"), String::new(), false);
        e.paste(&mut l, 1, r("A1"), &c, false).unwrap();
        assert_eq!(has(&l, 1), ["A2:A3 B2>1", "C2:C3 D2>0"]);
    }
    #[test]
    fn rules_go_with_what_is_filled_and_put_in() {
        let (mut l, mut e) = workbook();
        let steps = e.done.len();
        e.fill_in(&mut l, 0, r("A5:C5"), r("A5:C9")).unwrap();
        assert_eq!((has(&l, 0), e.done.len()), (vec!["A2:A9 B2>1".to_string(), "C2:C9 D2>0".into()], steps + 1));
        e.undo(&mut l, false).unwrap();
        e.fill_sides(&mut l, 0, &[r("C5:D5")], crate::cells::Side::Right).unwrap();
        assert_eq!(has(&l, 0)[1], "C2:C5 D5 D2>0");
        e.undo(&mut l, false).unwrap();
        // After the last one, but not just under the titles.
        e.insert_formatted(&mut l, 0, Axis2::Rows, 5, 2).unwrap();
        assert_eq!((has(&l, 0), e.done.len()), (vec!["A2:A7 B2>1".to_string(), "C2:C7 D2>0".into()], steps + 1));
        e.undo(&mut l, false).unwrap();
        e.insert_formatted(&mut l, 0, Axis2::Rows, 1, 1).unwrap();
        assert_eq!(has(&l, 0), ["A3:A6 B3>1", "C3:C6 D3>0"]);
    }

    /// Row by row in A, one yes and one no.
    fn loose(from: u32, n: u32) -> Vec<Range> {
        (0..n).map(|k| Range::single(from + 2 * k, 0)).collect()
    }
    /// A sheet that has been copied and pasted for years: a rule of many ranges, and many equal rules.
    fn old_sheet(ranges: u32, rules: u32) -> (Workbook, Editor) {
        let (mut l, mut e) = workbook();
        let def = |f: String| Definition { kind: "expression".into(), formulas: vec![f], ..Default::default() };
        let mut v: Vec<NewRule> = (0..rules).map(|k| NewRule { ranges: vec![Range::single(20 + k, 4)], source: RuleSource::New(def(format!("F{}>1", 21 + k)), None) }).collect();
        // In parts, as nobody gives so many ranges at once.
        v.extend(loose(20, ranges).chunks(1000).map(|c| NewRule { ranges: c.to_vec(), source: RuleSource::New(def(format!("B{}>1", c[0].f0 + 1)), None) }));
        e.conditional(&mut l, 0, v).unwrap();
        if ranges > 0 {
            let list = (0..rules).map(|k| NewRule { ranges: vec![Range::single(20 + k, 4)], source: RuleSource::Equals(k) });
            let one = NewRule { ranges: loose(20, ranges), source: RuleSource::Moved(rules) };
            e.conditional(&mut l, 0, list.chain([one]).collect()).unwrap();
        }
        let v = (0..rules).map(|k| Validation { class: Class::Own, f1: format!("H{}>0", 21 + k), ranges: vec![Range::single(20 + k, 6)], ..Default::default() });
        e.set_validations(&mut l, 0, v.collect()).unwrap();
        (l, e)
    }
    fn work(f: impl FnOnce()) -> usize {
        DONE.set(0);
        f();
        DONE.get()
    }
    #[test]
    fn sheets_with_rules_in_thousands_of_pieces() {
        for (ranges, rules) in [(5000, 0), (0, 2000), (5000, 2000)] {
            let (mut l, mut e) = old_sheet(ranges, rules);
            let before = has(&l, 0);
            let most = 40 * (ranges + rules) as usize;
            // One cell, a block, and all of it.
            for (from, to) in [("A21:G21", "A12001"), ("A21:G220", "A12001"), ("A1:G12000", "K1")] {
                let steps = e.done.len();
                let n = work(|| paste(&mut l, &mut e, from, 0, to, false));
                assert!(n > 0 && n < most, "{ranges} {rules} {from}: {n} of {most}");
                assert_eq!(e.done.len(), steps + 1);
                e.undo(&mut l, false).unwrap();
                assert_eq!(has(&l, 0), before);
            }
            let look = crate::cells::Look::of(&l.sheets[0], r("A21:G220"));
            let n = work(|| assert!(e.paint_format(&mut l, 0, r("A12001:G12200"), &look).is_ok()));
            assert!(n < most, "brush {n}");
            e.undo(&mut l, false).unwrap();
            let n = work(|| e.fill_in(&mut l, 0, r("A21:G21"), r("A21:G200")).unwrap());
            assert!(n < most, "fill {n}");
            e.undo(&mut l, false).unwrap();
            assert_eq!(has(&l, 0), before);
        }
    }
    #[test]
    fn a_rule_in_many_pieces_does_not_keep_the_others_from_going() {
        let (mut l, mut e) = old_sheet(5000, 3);
        // A cell of the large one, and one of the three that say the same.
        paste(&mut l, &mut e, "A21:E21", 0, "A12001", false);
        let c = &l.sheets[0].conditional;
        assert_eq!((list(&c[0].ranges), c[3].ranges.len(), e.rules_left), ("E21 E12001".into(), 5001, false));
        e.undo(&mut l, false).unwrap();
        // Too many of its pieces at once: it stays, the other goes, and it is known.
        paste(&mut l, &mut e, "A21:E2020", 0, "A12001", false);
        let c = &l.sheets[0].conditional;
        assert_eq!((list(&c[0].ranges), c[3].ranges.len()), ("E21 E12001".into(), 5000));
        assert!(std::mem::take(&mut e.rules_left));
        let g = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(has(&g, 0), has(&l, 0));
    }
    #[test]
    fn scales_of_each_place_are_not_mixed() {
        let (mut l, mut e) = workbook();
        let scale = |at: &str| NewRule { ranges: vec![r(at)], source: RuleSource::New(Definition { kind: "top10".into(), range: 1., ..Default::default() }, Some(Format { bold: true, ..Default::default() })) };
        e.conditional(&mut l, 0, vec![scale("A1:A5"), scale("C1:C5")]).unwrap();
        let has = |l: &Workbook, i: usize| l.sheets[i].conditional.iter().map(|c| list(&c.ranges)).collect::<Vec<_>>();
        paste(&mut l, &mut e, "C2", 0, "C6", false);
        assert_eq!(has(&l, 0), ["A1:A5", "C1:C6"]);
        e.undo(&mut l, false).unwrap();
        paste(&mut l, &mut e, "A1:C2", 1, "A1", false);
        assert_eq!(has(&l, 1), ["A1:A2", "C1:C2"]);
    }
    #[test]
    fn ranges_that_touch_are_joined() {
        let v = |s: &str| list(&joined(Range::list(s)));
        assert_eq!(v("A1 B1 A2 B2 D4"), "A1:B2 D4");
        assert_eq!(v("C3 A1:A3 A3:A6 C5"), "C3 A1:A6 C5");
        assert_eq!(v("A1:B1 A2 B2 C1:C2 E1:E9 E3"), "A1:C2 E1:E9");
    }
}
