//! Sorting for the many short lists that are put in order once in a while: names, parts of a
//! file, what is selected. The sorts of the standard library are made to measure for each type and
//! each comparison, some 6 KB of code every time; these only have one of them, which orders
//! positions, and are a little slower. Where there may be a great many things, or it is done for
//! each frame, the ones of the library stay.
use std::cmp::Ordering;

pub trait LightSort<T> {
    /// All of them keep the order of what compares as equal.
    fn light_sort_by(&mut self, compare: impl FnMut(&T, &T) -> Ordering);
    fn light_sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&T) -> K) {
        self.light_sort_by(|a, b| key(a).cmp(&key(b)));
    }
    fn light_sort(&mut self)
    where
        T: Ord,
    {
        self.light_sort_by(T::cmp);
    }
}

impl<T> LightSort<T> for [T] {
    fn light_sort_by(&mut self, mut compare: impl FnMut(&T, &T) -> Ordering) {
        let mut from = order(self.len(), &mut |a, b| compare(&self[a], &self[b]));
        // Each place gets what goes there, and what was in it goes on to the place left empty.
        for first in 0..from.len() {
            let mut i = first;
            while from[i] != first {
                let next = from[i];
                self.swap(i, next);
                from[i] = i;
                i = next;
            }
            from[i] = i;
        }
    }
}

/// The positions of `n` things, in order.
#[inline(never)]
fn order(n: usize, compare: &mut dyn FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    if n < 2 {
        return vec![];
    }
    let mut v: Vec<usize> = (0..n).collect();
    v.sort_by(|a, b| compare(*a, *b));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_order_as_the_library() {
        let mut n = 1u64;
        for len in (0..70).chain([500, 3000]) {
            let v: Vec<(u64, usize)> = (0..len).map(|i| {
                n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                ((n >> 40) % 50, i)
            }).collect();
            let (mut a, mut b) = (v.clone(), v.clone());
            a.sort_by_key(|x| x.0);
            b.light_sort_by_key(|x| x.0);
            assert_eq!(a, b);
            let (mut a, mut b) = (v.clone(), v);
            a.sort_by(|x, y| y.cmp(x));
            b.light_sort_by(|x, y| y.cmp(x));
            assert_eq!(a, b);
            b.light_sort();
            assert!(b.is_sorted());
        }
    }
}
