//! Many ranges of a sheet as few: a column filled with a formula reads as many cells as rows it
//! has, and all of them are one range. Looking for something in them does not go one by one.
use ooxml::light_sort::LightSort as _;
use crate::{areas, Range};
use std::collections::HashMap;

/// Ranges that are still too many after putting them together.
const MAX: usize = 200_000;
/// Different groups of columns that are looked at one by one.
const GROUPS: usize = 64;

/// Ranges being gathered.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ranges {
    v: Vec<Range>,
    /// How many there were the last time that they were put together.
    tidy: usize,
    /// They are too many: `v` does not have them all.
    pub full: bool,
}
impl Ranges {
    pub fn add(&mut self, r: Range) {
        if let Some(x) = self.v.last_mut() {
            if (x.c0, x.c1) == (r.c0, r.c1) && r.f0 >= x.f0 && r.f0 <= x.f1.saturating_add(1) {
                x.f1 = x.f1.max(r.f1);
                return;
            }
        }
        if self.full {
            return;
        }
        self.v.push(r);
        if self.v.len() > self.tidy * 2 + 1024 {
            self.join();
            self.full = self.v.len() > MAX;
        }
    }
    /// One below the other with the same columns, side by side with the same rows, and what comes
    /// of that one below the other again.
    fn join(&mut self) {
        self.stack();
        self.v.light_sort_by_key(|r| (r.f0, r.f1, r.c0));
        self.v.dedup_by(|b, a| {
            let same = (a.f0, a.f1) == (b.f0, b.f1) && b.c0 <= a.c1.saturating_add(1);
            if same {
                a.c1 = a.c1.max(b.c1);
            }
            same
        });
        self.stack();
        self.tidy = self.v.len();
    }
    fn stack(&mut self) {
        self.v.light_sort_by_key(|r| (r.c0, r.c1, r.f0));
        self.v.dedup_by(|b, a| {
            let same = (a.c0, a.c1) == (b.c0, b.c1) && b.f0 <= a.f1.saturating_add(1);
            if same {
                a.f1 = a.f1.max(b.f1);
            }
            same
        });
    }
    pub fn index(mut self) -> Index {
        self.join();
        let mut o = Index { full: self.full, ..Default::default() };
        let mut at: HashMap<(u32, u32), usize> = HashMap::new();
        let mut groups: Vec<((u32, u32), Vec<Range>)> = vec![];
        for r in &self.v {
            let i = *at.entry((r.c0, r.c1)).or_insert_with(|| {
                groups.push(((r.c0, r.c1), vec![]));
                groups.len() - 1
            });
            groups[i].1.push(*r);
        }
        let rest: Vec<Range> = groups.iter().skip(GROUPS).flat_map(|g| g.1.iter().copied()).collect();
        if let Some(b) = areas::bounds(&rest) {
            o.rest = Some(((b.c0, b.c1), areas::spans(&rest, true)));
        }
        groups.truncate(GROUPS);
        o.groups = groups.into_iter().map(|(c, v)| (c, areas::spans(&v, true))).collect();
        o.list = self.v;
        o
    }
}

/// Some columns, and the rows of them, in order and without touching.
type Group = ((u32, u32), Vec<(u32, u32)>);
/// Ranges already gathered, to look in them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Index {
    /// By columns and then by rows.
    pub list: Vec<Range>,
    /// `list` does not have them all.
    pub full: bool,
    groups: Vec<Group>,
    /// Those that do not fit in the groups: at least their cells.
    rest: Option<Group>,
}
impl Index {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && !self.full
    }
    /// Whether some cell may be in them. It never says no when there is one.
    pub fn touches(&self, r: Range) -> bool {
        self.full
            || self.groups.iter().chain(&self.rest).any(|((c0, c1), rows)| {
                *c0 <= r.c1 && r.c0 <= *c1 && rows.get(rows.partition_point(|x| x.1 < r.f0)).is_some_and(|x| x.0 <= r.f1)
            })
    }
    /// Whether all its cells are in them. It never says yes when one is not.
    pub fn covers(&self, r: Range) -> bool {
        // Those of its columns are in order in the list, also when they have no group.
        let i = self.list.partition_point(|x| (x.c0, x.c1, x.f0) <= (r.c0, r.c1, r.f0));
        i > 0 && areas::inside(r, self.list[i - 1]) || self.groups.iter().any(|((c0, c1), rows)| *c0 <= r.c0 && r.c1 <= *c1 && rows.get(rows.partition_point(|x| x.1 < r.f1)).is_some_and(|x| x.0 <= r.f0))
    }
    /// Adds more.
    pub fn more(&mut self, v: impl IntoIterator<Item = Range>) {
        let mut r = Ranges { tidy: self.list.len(), v: std::mem::take(&mut self.list), full: self.full };
        v.into_iter().for_each(|x| r.add(x));
        *self = r.index();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn made(v: impl IntoIterator<Item = Range>) -> Index {
        let mut i = Index::default();
        i.more(v);
        i
    }
    fn r(s: &str) -> Range {
        Range::read(s).unwrap()
    }
    #[test]
    fn put_together() {
        let i = made((0..5_000).flat_map(|f| [Range::single(f, 0), Range::single(f, 1), Range::single(4_999 - f, 3)]));
        assert_eq!(i.list, [r("A1:B5000"), r("D1:D5000")]);
        assert!(i.covers(r("A7:B9")) && !i.covers(r("B1:D1")) && !i.covers(r("A4999:A5001")));
        assert!(i.touches(r("C1:E1")) && !i.touches(r("C1:C9")) && i.touches(r("A5000:A6000")) && !i.touches(r("A5001")));
        assert!(!made([]).touches(r("A1")) && made([]).is_empty());
    }
    /// The same as looking one by one; with too many groups, never the wrong way.
    #[test]
    fn as_one_by_one() {
        let mut n = 7u32;
        let mut next = |m: u32| {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (n >> 16) % m
        };
        for many in [3, 40, 400] {
            let mut one = || {
                let (f, c) = (next(60), next(30));
                Range { f0: f, c0: c, f1: f + next(4), c1: c + next(4) }
            };
            let v: Vec<Range> = (0..many).map(|_| one()).collect();
            let i = made(v.iter().copied());
            for _ in 0..500 {
                let q = one();
                let cell = |f, c| v.iter().any(|x| x.contains(f, c));
                let mut all = (q.f0..=q.f1).flat_map(|f| (q.c0..=q.c1).map(move |c| (f, c)));
                let (any, whole) = (all.clone().any(|p| cell(p.0, p.1)), all.all(|p| cell(p.0, p.1)));
                assert!(!i.covers(q) || whole, "{q:?}");
                assert!(i.touches(q) || !any, "{q:?}");
                assert!(i.rest.is_some() || i.touches(q) == any, "{q:?}");
            }
            assert!(i.list.iter().all(|r| i.covers(*r)));
        }
    }
    #[test]
    fn too_many() {
        // On a diagonal none goes with another.
        let i = made((0..300_000).map(|k| Range::single(k * 2, k * 2 % 16_000)));
        assert!(i.full && i.touches(r("XFD1")) && i.list.len() <= 2 * MAX + 1025);
        let i = made((0..100_000).map(|k| Range::single(k * 2, k * 2 % 16_000)));
        assert!(!i.full && i.list.len() == 100_000);
        let t = testdir::CpuTimer::start();
        assert!((0..100_000).all(|k| i.touches(Range::single(k * 2, k * 2 % 16_000)) && !i.covers(r("A2"))));
        assert!(t.elapsed().as_secs() < 5);
    }
}
