//! Sets of rectangles: what is left of a selection made of several ranges.
use ooxml::light_sort::LightSort as _;
use crate::Range;
pub use crate::validation::subtract;

/// The part two ranges share.
pub fn intersect(a: Range, b: Range) -> Option<Range> {
    let r = Range { f0: a.f0.max(b.f0), c0: a.c0.max(b.c0), f1: a.f1.min(b.f1), c1: a.c1.min(b.c1) };
    (r.f0 <= r.f1 && r.c0 <= r.c1).then_some(r)
}
pub fn inside(a: Range, b: Range) -> bool {
    a.f0 >= b.f0 && a.f1 <= b.f1 && a.c0 >= b.c0 && a.c1 <= b.c1
}
/// The same cells without repeating any: what an earlier range has is taken from the later ones.
pub fn disjoint(v: &[Range]) -> Vec<Range> {
    let mut o: Vec<Range> = vec![];
    for r in v {
        let mut rest = vec![*r];
        for k in 0..o.len() {
            if rest.is_empty() {
                break;
            }
            let k = o[k];
            rest = rest.into_iter().flat_map(|x| subtract(x, k)).collect();
        }
        o.extend(rest);
    }
    o
}
/// Smallest range with all of them.
pub fn bounds(v: &[Range]) -> Option<Range> {
    v.iter().copied().reduce(|a, b| Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) })
}
/// Rows (or columns) of the ranges as sorted spans that do not touch.
pub fn spans(v: &[Range], rows: bool) -> Vec<(u32, u32)> {
    let mut s: Vec<(u32, u32)> = v.iter().map(|r| if rows { (r.f0, r.f1) } else { (r.c0, r.c1) }).collect();
    s.light_sort();
    let mut o: Vec<(u32, u32)> = vec![];
    for (a, b) in s {
        match o.last_mut() {
            Some(x) if a <= x.1.saturating_add(1) => x.1 = x.1.max(b),
            _ => o.push((a, b)),
        }
    }
    o
}
/// How several ranges are put together when copied: with the same columns one below the
/// other, with the same rows side by side. `None` if they share neither.
pub fn stacking(v: &[Range]) -> Option<(bool, Vec<Range>)> {
    let first = v.first()?;
    let down = v.iter().all(|r| (r.c0, r.c1) == (first.c0, first.c1));
    let across = v.iter().all(|r| (r.f0, r.f1) == (first.f0, first.f1));
    if !down && !across {
        return None;
    }
    let mut v = disjoint(v);
    v.light_sort_by_key(|r| if down { r.f0 } else { r.c0 });
    Some((down, v))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(s: &str) -> Range {
        Range::read(s).unwrap()
    }
    #[test]
    fn sets_of_ranges() {
        assert_eq!(intersect(r("A1:C3"), r("B2:D9")), Some(r("B2:C3")));
        assert_eq!(intersect(r("A1:A3"), r("B1")), None);
        let v = disjoint(&[r("A1:B2"), r("B2:C3"), r("A1")]);
        let n: u32 = v.iter().map(|r| (r.f1 - r.f0 + 1) * (r.c1 - r.c0 + 1)).sum();
        assert_eq!(n, 7);
        assert_eq!(spans(&[r("A5:B6"), r("A1:A2"), r("C3"), r("A9")], true), [(0, 2), (4, 5), (8, 8)]);
        assert_eq!(stacking(&[r("A5:B6"), r("A1:B2")]), Some((true, vec![r("A1:B2"), r("A5:B6")])));
        assert_eq!(stacking(&[r("A1:A3"), r("C1:C3")]).map(|x| x.0), Some(false));
        assert_eq!(stacking(&[r("A1:A3"), r("C2:C3")]), None);
    }
}
