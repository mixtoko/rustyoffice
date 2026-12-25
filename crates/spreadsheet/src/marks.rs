//! What has changed in each cell of a sheet since its part was written. A command over a million rows
//! marks them all: rows that follow each other with the same marks are one, and the copies share them.
use crate::Range;
use std::collections::BTreeMap;
use std::sync::Arc;

type Place = (u32, u32);
/// The first column, the last one, and what has changed in them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Span {
    a: u16,
    b: u16,
    what: u8,
}
/// Those of a row, in order: hardly ever more than one.
#[derive(Clone, Debug)]
enum Spans {
    One(Span),
    #[allow(clippy::box_collection)]
    Several(Box<Vec<Span>>),
}
impl PartialEq for Spans {
    fn eq(&self, o: &Spans) -> bool {
        self.all() == o.all()
    }
}
impl Spans {
    fn has(&self, s: Span) -> bool {
        self.all().iter().any(|x| x.a <= s.a && s.b <= x.b && x.what | s.what == x.what)
    }
    fn all(&self) -> &[Span] {
        match self {
            Spans::One(s) => std::slice::from_ref(s),
            Spans::Several(v) => v,
        }
    }
    fn list(&mut self) -> &mut Vec<Span> {
        if let Spans::One(s) = self {
            *self = Spans::Several(Box::new(vec![*s]));
        }
        match self {
            Spans::Several(v) => v,
            Spans::One(_) => unreachable!(),
        }
    }
    /// The next ones, after all that there are.
    fn push(&mut self, s: Span) {
        let last = match self {
            Spans::One(x) => Some(x),
            Spans::Several(v) => v.last_mut(),
        };
        match last {
            Some(x) if x.what == s.what && x.b + 1 == s.a => x.b = s.b,
            _ => self.list().push(s),
        }
    }
    fn add(&mut self, n: Span) {
        let v = self.all();
        if v.last().is_some_and(|x| x.b < n.a) {
            return self.push(n);
        }
        if self.has(n) {
            return;
        }
        let old = std::mem::replace(self, Spans::Several(Box::default()));
        // Up to where it has been laid.
        let mut at = n.a as u32;
        let end = n.b as u32 + 1;
        let mut put = |a: u32, b: u32, what: u8| {
            if a < b {
                self.push(Span { a: a as u16, b: (b - 1) as u16, what });
            }
        };
        for x in old.all() {
            let (a, b) = (x.a as u32, x.b as u32 + 1);
            put(a, b.min(n.a as u32), x.what);
            if b > n.a as u32 {
                // What is new before this one, both together, and what is left of it.
                put(at, a.min(end), n.what);
                put(a.max(n.a as u32), b.min(end), x.what | n.what);
                at = at.max(b.min(end)).max(a.min(end));
                if a >= end || b > end {
                    put(at, end, n.what);
                    at = end;
                }
                put(a.max(end), b, x.what);
            }
        }
        put(at, end, n.what);
    }
}

/// Rows that follow each other, down to `last`, with the same marks.
#[derive(Clone, Debug)]
struct Rows {
    last: u32,
    spans: Spans,
}
/// By the first one.
type Runs = BTreeMap<u32, Rows>;
/// Makes one of the run that starts there and the one before it, if they say the same.
fn join(m: &mut Runs, f: u32) {
    let Some(x) = m.get(&f) else { return };
    let last = x.last;
    if let Some((a, _)) = m.range(..f).next_back().filter(|b| b.1.last + 1 == f && b.1.spans == x.spans) {
        let a = *a;
        m.remove(&f);
        if let Some(b) = m.get_mut(&a) {
            b.last = last;
        }
    }
}
/// Makes a run start there, if one goes through.
fn cut(m: &mut Runs, f: u32) {
    if let Some((_, x)) = m.range_mut(..f).next_back().filter(|x| x.1.last >= f) {
        let rest = x.clone();
        x.last = f - 1;
        m.insert(f, rest);
    }
}

#[derive(Clone, Debug, Default)]
pub struct Marks(Option<Arc<Runs>>);
impl Marks {
    #[cfg(test)]
    pub fn of(v: impl IntoIterator<Item = (Place, u8)>) -> Marks {
        let mut m = Marks::default();
        m.extend(v);
        m
    }
    fn run(&self, f: u32) -> Option<&Rows> {
        self.0.as_ref()?.range(..=f).next_back().map(|x| x.1).filter(|x| x.last >= f)
    }
    pub fn is_empty(&self) -> bool {
        self.0.as_ref().is_none_or(|m| m.is_empty())
    }
    pub fn clear(&mut self) {
        self.0 = None;
    }
    pub fn add(&mut self, (f, c): Place, what: u8) {
        self.add_rect(Range::single(f, c), what);
    }
    /// The same for all the cells of `r`.
    pub fn add_rect(&mut self, r: Range, what: u8) {
        let s = Span { a: r.c0 as u16, b: r.c1 as u16, what };
        // Nothing new: the copies go on sharing them.
        if self.run(r.f0).is_some_and(|x| x.last >= r.f1 && x.spans.has(s)) {
            return;
        }
        let m = Arc::make_mut(self.0.get_or_insert_default());
        cut(m, r.f0);
        cut(m, r.f1 + 1);
        let mut f = r.f0;
        while f <= r.f1 {
            let end = match m.range_mut(f..=r.f1).next() {
                Some((a, x)) if *a == f => {
                    x.spans.add(s);
                    x.last
                }
                next => {
                    let last = next.map_or(r.f1, |x| *x.0 - 1);
                    m.insert(f, Rows { last, spans: Spans::One(s) });
                    last
                }
            };
            join(m, f);
            f = end + 1;
        }
        join(m, r.f1 + 1);
    }
    /// Many of them, nearly always in order.
    pub fn extend(&mut self, v: impl IntoIterator<Item = (Place, u8)>) {
        let mut v = v.into_iter().peekable();
        // Those side by side go together.
        while let Some(((f, a), what)) = v.next() {
            let mut b = a;
            while v.next_if(|x| x.0 == (f, b + 1) && x.1 == what).is_some() {
                b += 1;
            }
            self.add_rect(Range { f0: f, f1: f, c0: a, c1: b }, what);
        }
    }
    pub fn get(&self, (f, c): Place) -> Option<u8> {
        self.run(f)?.spans.all().iter().find(|s| s.a as u32 <= c && c <= s.b as u32).map(|s| s.what)
    }
    /// The columns of a row, in order.
    pub fn row(&self, f: u32) -> impl Iterator<Item = (u32, u8)> + '_ {
        self.run(f).into_iter().flat_map(|x| x.spans.all()).flat_map(|s| (s.a as u32..=s.b as u32).map(|c| (c, s.what)))
    }
    /// The rows with any.
    pub fn rows(&self) -> impl Iterator<Item = u32> + '_ {
        self.0.iter().flat_map(|m| m.iter()).flat_map(|(a, x)| *a..=x.last)
    }
    pub fn iter(&self) -> impl Iterator<Item = (Place, u8)> + '_ {
        self.rows().flat_map(|f| self.row(f).map(move |(c, q)| ((f, c), q)))
    }
    /// The rows and columns they take.
    pub fn bounds(&self) -> Option<Range> {
        let m = self.0.as_ref()?;
        let cols = m.values().filter_map(|v| Some((v.spans.all().first()?.a, v.spans.all().last()?.b))).reduce(|x, y| (x.0.min(y.0), x.1.max(y.1)))?;
        Some(Range { f0: *m.keys().next()?, f1: m.values().next_back()?.last, c0: cols.0 as u32, c1: cols.1 as u32 })
    }
    /// The bytes they take. Those of a copy are the same ones.
    pub fn weight(&self) -> usize {
        self.0.as_ref().map_or(0, |m| m.len() * 32)
    }
    /// The list itself, to know which copies have the same one.
    pub fn same(&self, o: &Marks) -> bool {
        matches!((&self.0, &o.0), (Some(a), Some(b)) if Arc::ptr_eq(a, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The same as a list of cells.
    #[test]
    fn as_one_by_one() {
        let mut n = 9u64;
        let mut roll = move |k: u32| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (n >> 33) as u32 % k
        };
        for _ in 0..400 {
            let (mut m, mut all) = (Marks::default(), BTreeMap::<Place, u8>::new());
            for _ in 0..roll(12) {
                let copy = m.clone();
                let seen: Vec<_> = copy.iter().collect();
                if roll(3) == 0 {
                    let mut v: Vec<(Place, u8)> = (0..roll(30)).map(|_| ((roll(4), roll(12)), 1 << roll(3))).collect();
                    if roll(2) == 0 {
                        v.sort();
                    }
                    v.iter().for_each(|(p, q)| *all.entry(*p).or_default() |= q);
                    m.extend(v);
                } else {
                    let (f, a, q) = (roll(4), roll(12), 1 << roll(3));
                    let r = Range { f0: f, f1: f + roll(4), c0: a, c1: a + roll(6) };
                    (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).for_each(|p| *all.entry(p).or_default() |= q);
                    m.add_rect(r, q);
                }
                assert!(copy.iter().eq(seen));
                assert!(m.iter().eq(all.iter().map(|x| (*x.0, *x.1))), "{m:?} {all:?}");
                assert_eq!(m.is_empty(), all.is_empty());
                for p in (0..8).flat_map(|f| (0..18).map(move |c| (f, c))) {
                    assert_eq!(m.get(p), all.get(&p).copied());
                }
                // Those that say the same are together.
                let runs: Vec<_> = m.0.iter().flat_map(|m| m.iter()).collect();
                assert!(runs.windows(2).all(|w| w[0].1.last < *w[1].0 && (w[0].1.last + 1 < *w[1].0 || w[0].1.spans != w[1].1.spans)), "{m:?}");
                let r = all.keys().map(|p| Range::single(p.0, p.1)).reduce(|a, b| Range { f0: a.f0.min(b.f0), f1: a.f1.max(b.f1), c0: a.c0.min(b.c0), c1: a.c1.max(b.c1) });
                assert_eq!(m.bounds(), r);
            }
        }
    }
}
