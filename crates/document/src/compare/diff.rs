//! Sequence alignment with a bounded cost: patience on what is unique, LCS in what is small.
use ooxml::light_sort::LightSort as _;
use std::collections::HashMap;

/// Largest LCS table, in cells.
const TABLE: usize = 1 << 20;
/// Cells a whole comparison may fill: about a tenth of a second.
pub const BUDGET: usize = 80 << 20;

/// Matching positions of `a` and `b`, increasing in both.
/// When `budget` runs out the result is coarser, but always valid.
pub fn align(a: &[u64], b: &[u64], budget: &mut usize) -> Vec<(usize, usize)> {
    let mut out = vec![];
    go(a, b, 0, 0, 0, budget, &mut out);
    out
}

fn go(mut a: &[u64], mut b: &[u64], mut da: usize, mut db: usize, depth: usize, budget: &mut usize, out: &mut Vec<(usize, usize)>) {
    let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    out.extend((0..n).map(|k| (da + k, db + k)));
    (a, b, da, db) = (&a[n..], &b[n..], da + n, db + n);
    let tail = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    let (ea, eb) = (da + a.len() - tail, db + b.len() - tail);
    (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);
    if !a.is_empty() && !b.is_empty() {
        let cells = a.len().saturating_mul(b.len());
        if cells <= TABLE && cells <= *budget {
            *budget -= cells;
            table(a, b, da, db, out);
        } else if depth < 64 {
            let mut from = (0, 0);
            for (i, j) in anchors(a, b) {
                go(&a[from.0..i], &b[from.1..j], da + from.0, db + from.1, depth + 1, budget, out);
                out.push((da + i, db + j));
                from = (i + 1, j + 1);
            }
            if from != (0, 0) {
                go(&a[from.0..], &b[from.1..], da + from.0, db + from.1, depth + 1, budget, out);
            }
        }
    }
    out.extend((0..tail).map(|k| (ea + k, eb + k)));
}

/// Longest common subsequence with the whole table.
fn table(a: &[u64], b: &[u64], da: usize, db: usize, out: &mut Vec<(usize, usize)>) {
    let w = b.len() + 1;
    // `t[i][j]`: the longest one from `a[i..]` and `b[j..]`. Sides are under 2^20, so u32 is plenty.
    let mut t = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        let (row, below) = t[i * w..].split_at_mut(w);
        for j in (0..b.len()).rev() {
            row[j] = if a[i] == b[j] { below[j + 1] + 1 } else { below[j].max(row[j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push((da + i, db + j));
            (i, j) = (i + 1, j + 1);
        } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// What appears the same number of times on both sides, paired in order: the longest increasing run.
/// Values that appear once are preferred; the rest only count when there are none.
fn anchors(a: &[u64], b: &[u64]) -> Vec<(usize, usize)> {
    let mut m: HashMap<u64, (Vec<u32>, Vec<u32>)> = HashMap::new();
    for (i, x) in a.iter().enumerate() {
        m.entry(*x).or_default().0.push(i as u32);
    }
    for (j, x) in b.iter().enumerate() {
        if let Some(e) = m.get_mut(x) {
            e.1.push(j as u32);
        }
    }
    let of = |unique: bool| {
        let mut v: Vec<(usize, usize)> = m
            .values()
            .filter(|(x, y)| x.len() == y.len() && (x.len() == 1 || !unique))
            .flat_map(|(x, y)| x.iter().zip(y).map(|(i, j)| (*i as usize, *j as usize)))
            .collect();
        v.light_sort();
        increasing(&v)
    };
    let v = of(true);
    if v.is_empty() { of(false) } else { v }
}

/// Longest subsequence that also increases in the second component.
fn increasing(v: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ends: Vec<usize> = vec![];
    let mut before = vec![usize::MAX; v.len()];
    for (k, x) in v.iter().enumerate() {
        let p = ends.partition_point(|e| v[*e].1 < x.1);
        if p > 0 {
            before[k] = ends[p - 1];
        }
        if p == ends.len() {
            ends.push(k);
        } else {
            ends[p] = k;
        }
    }
    let mut r = vec![];
    let mut k = ends.last().copied().unwrap_or(usize::MAX);
    while let Some(x) = v.get(k) {
        r.push(*x);
        k = before[k];
    }
    r.reverse();
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    fn check(a: &[u64], b: &[u64], budget: usize) -> usize {
        let v = align(a, b, &mut { budget });
        assert!(v.iter().all(|(i, j)| a[*i] == b[*j]));
        assert!(v.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1), "{v:?}");
        v.len()
    }
    #[test]
    fn small_ones_are_optimal() {
        assert_eq!(check(&[1, 2, 3, 4, 5], &[1, 3, 9, 5], BUDGET), 3);
        assert_eq!(check(&[], &[1], BUDGET), 0);
        assert_eq!(check(&[1, 1, 1], &[1, 1], BUDGET), 2);
        assert_eq!(check(&[7, 1, 2, 7], &[7, 2, 1, 7], BUDGET), 3);
    }
    #[test]
    fn large_ones_are_bounded_and_valid() {
        let a: Vec<u64> = (0..300_000).collect();
        let mut b = a.clone();
        b.remove(1000);
        b.insert(200_000, 5);
        b[150_000] = u64::MAX;
        assert!(check(&a, &b, BUDGET) >= 299_997);
        // No budget: still valid.
        assert!(check(&a, &b, 0) >= 299_000);
        // Nothing unique, nothing in common, all the same.
        let r: Vec<u64> = (0..100_000).map(|i: u64| i * i % 97).collect();
        let s: Vec<u64> = (0..90_000).map(|i: u64| i * 31 % 89).collect();
        check(&r, &s, BUDGET);
        let other: Vec<u64> = (0..100_000).map(|i| i + 1_000_000).collect();
        assert_eq!(check(&a[..100_000], &other, BUDGET), 0);
        assert_eq!(check(&[3; 50_000], &[3; 40_000], BUDGET), 40_000);
    }
}
