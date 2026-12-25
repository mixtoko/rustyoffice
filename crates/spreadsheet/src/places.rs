//! Ranges kept so that the ones that touch another are found without looking at all of them.
//!
//! Each range goes to the class of its size (a power of four of rows and of columns), and in it
//! to the tile its corner is on. What touches a cell is then in four tiles of each class, and
//! there are few classes. Ranges that do not overlap leave few in each tile.
use crate::areas::intersect;
use crate::Range;
use std::collections::BTreeSet;

/// Class, tile and range (row, column, last row, last column).
type Entry = (u16, u32, u32, [u32; 4]);

#[derive(Clone, Debug, Default)]
pub(crate) struct Places {
    set: BTreeSet<Entry>,
    /// Classes in use, with how many ranges each one has.
    classes: Vec<(u16, u32)>,
}
/// Bits of the smallest power of four that is not below `n`.
fn bits(n: u32) -> u32 {
    (n.max(1).next_power_of_two().trailing_zeros()).next_multiple_of(2)
}
fn shifts(class: u16) -> (u32, u32) {
    ((class >> 8) as u32, (class & 0xFF) as u32)
}
fn entry(r: &Range) -> Entry {
    // Nothing is larger than a sheet.
    let (h, w) = (bits((r.f1 - r.f0 + 1).min(crate::MAX_ROWS)), bits((r.c1 - r.c0 + 1).min(crate::MAX_COLS)));
    ((h << 8 | w) as u16, r.f0 >> h, r.c0 >> w, [r.f0, r.c0, r.f1, r.c1])
}
impl Places {
    pub fn insert(&mut self, r: Range) {
        let e = entry(&r);
        if self.set.insert(e) {
            match self.classes.iter_mut().find(|c| c.0 == e.0) {
                Some(c) => c.1 += 1,
                None => self.classes.push((e.0, 1)),
            }
        }
    }
    pub fn remove(&mut self, r: Range) {
        let e = entry(&r);
        if self.set.remove(&e) {
            if let Some(i) = self.classes.iter().position(|c| c.0 == e.0) {
                self.classes[i].1 -= 1;
                if self.classes[i].1 == 0 {
                    self.classes.swap_remove(i);
                }
            }
        }
    }
    /// The first range touching `r` that `ok` accepts, in no particular order.
    pub fn find(&self, r: Range, mut ok: impl FnMut(Range) -> bool) -> Option<Range> {
        const END: [u32; 4] = [u32::MAX; 4];
        let mut good = |e: &Entry| Some(Range { f0: e.3[0], c0: e.3[1], f1: e.3[2], c1: e.3[3] }).filter(|x| intersect(*x, r).is_some() && ok(*x));
        for &(k, count) in &self.classes {
            let (h, w) = shifts(k);
            // One that starts in the tile before may reach here, unless it is of one line.
            let (f0, f1) = ((r.f0 >> h).saturating_sub((h > 0) as u32), r.f1 >> h);
            let (c0, c1) = ((r.c0 >> w).saturating_sub((w > 0) as u32), r.c1 >> w);
            let found = if f1 - f0 >= count {
                self.set.range((k, f0, 0, [0; 4])..=(k, f1, u32::MAX, END)).find_map(&mut good)
            } else {
                (f0..=f1).find_map(|f| self.set.range((k, f, c0, [0; 4])..=(k, f, c1, END)).find_map(&mut good))
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    pub fn touch(&self, r: Range) -> bool {
        self.find(r, |_| true).is_some()
    }
}
impl FromIterator<Range> for Places {
    fn from_iter<T: IntoIterator<Item = Range>>(v: T) -> Places {
        let mut p = Places::default();
        v.into_iter().for_each(|r| p.insert(r));
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_same_as_looking_at_all() {
        // A small generator: sizes from one cell to whole columns and rows, overlapping too.
        let mut s = 7u64;
        let mut next = |n: u32| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (s >> 33) as u32 % n
        };
        let mut make = || {
            let (f0, c0) = (next(3_000), next(200));
            let (h, w) = ([1, 3, 40, 2_500, crate::MAX_ROWS][next(5) as usize], [1, 2, 17, crate::MAX_COLS][next(4) as usize]);
            Range { f0, c0, f1: (f0 + next(h)).min(crate::MAX_ROWS - 1), c1: (c0 + next(w)).min(crate::MAX_COLS - 1) }
        };
        let mut all: Vec<Range> = (0..400).map(|_| make()).collect();
        let mut p: Places = all.iter().copied().collect();
        for i in 0..300 {
            let r = make();
            let mut found = vec![];
            p.find(r, |x| {
                found.push(x);
                false
            });
            let mut plain: Vec<Range> = all.iter().filter(|x| intersect(**x, r).is_some()).copied().collect();
            let order = |x: &Range| (x.f0, x.c0, x.f1, x.c1);
            found.sort_by_key(order);
            plain.sort_by_key(order);
            plain.dedup();
            assert_eq!(found, plain);
            assert_eq!(p.touch(r), !plain.is_empty());
            if i % 2 == 0 {
                let gone = all.swap_remove(i / 2);
                if !all.contains(&gone) {
                    p.remove(gone);
                }
            }
        }
        all.iter().for_each(|r| p.remove(*r));
        assert!(p.set.is_empty() && p.classes.is_empty());
    }
    /// The sums of a column up to each row are not looked at for the cells of the column beside it.
    #[test]
    fn the_column_beside_costs_nothing() {
        let p: Places = (0..20_000).map(|f| Range { f0: 0, c0: 0, f1: f, c1: 0 }).collect();
        let t = testdir::CpuTimer::start();
        assert!((0..20_000).all(|f| !p.touch(Range::single(f, 1))));
        assert!(t.elapsed().as_secs_f64() < 1., "{:?}", t.elapsed());
    }
}
