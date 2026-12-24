//! Who a formula reads and who reads it, and the errors of a sheet with where they come from.
use ooxml::light_sort::LightSort as _;
use crate::edit::Editor;
use crate::parse::{bbox, deps, Deps};
use crate::recalc::{Pos, Read};
use crate::{Kind, Range, Workbook};
use std::collections::HashSet;

/// A cell with an error.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub cell: (u32, u32),
    /// Which one: an index in `ERRORS`.
    pub error: u8,
    /// None of the cells it reads has an error: it starts here.
    pub origin: bool,
}

/// Cells of a range that are looked at when following formulas.
const MAX_CELLS: usize = 10_000;
/// Ranges told of a formula: enough to draw them. Whoever has to be sure goes through all of them.
const MAX_RANGES: usize = 4_000;
/// Places looked at in one search.
const MAX_STEPS: usize = 2_000_000;
/// Sheets and cells looked at to tell where the errors come from.
const MAX_LOOKED: usize = 20_000_000;

impl Workbook {
    /// The ranges read by the formula of a cell, without repeating them; some thousands at most.
    pub fn precedents(&self, i: usize, f: u32, c: u32) -> Vec<(usize, Range)> {
        let key = |(j, r): &(usize, Range)| (*j, r.f0, r.c0, r.f1, r.c1);
        let mut seen = HashSet::new();
        let all = self.reads(i, f, c).into_iter().flat_map(|r| (r.sheets.0..=r.sheets.1).map(move |j| (j, r.range)));
        all.filter(|x| x.0 < self.sheets.len() && seen.insert(key(x))).take(MAX_RANGES).collect()
    }
    /// The same with those of several sheets together, and all of them.
    fn reads(&self, i: usize, f: u32, c: u32) -> Vec<Read> {
        let Some(h) = self.sheets.get(i) else { return vec![] };
        // The cells of an array have the formula in the first one.
        let (f, c) = h.arrays.covering(f, c).map_or((f, c), |a| a.anchor());
        let Some(t) = h.formula(f, c) else { return vec![] };
        let mut d = Deps::default();
        deps(self, i, (f, c), &t, 0, &mut d);
        let mut seen = HashSet::new();
        let one = d.ranges.iter().map(|(h, a, b)| Read { sheets: (*h, *h), range: bbox(a, b) });
        one.chain(d.spans.iter().map(|(x, y, a, b)| Read { sheets: (*x, *y), range: bbox(a, b) }))
            .filter(|r| r.sheets.1 < self.sheets.len() && seen.insert((r.sheets, r.range.f0, r.range.c0, r.range.f1, r.range.c1)))
            .collect()
    }
    /// Whether a formula has no value because it reads its own cell, straight or through others.
    pub fn is_circular(&self, i: usize, f: u32, c: u32) -> bool {
        // Those of a circle have no value: only they are followed.
        if self.sheets.get(i).is_none_or(|h| !h.no_value.contains(&(f, c))) {
            return false;
        }
        // The sheets where there is one, which are few.
        let some: Vec<usize> = (0..self.sheets.len()).filter(|k| !self.sheets[*k].no_value.is_empty()).collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut stack = vec![(i, f, c)];
        let mut steps = 0;
        while let Some((j, y, x)) = stack.pop() {
            let reads = self.reads(j, y, x);
            for (k, r) in reads.iter().flat_map(|r| some[some.partition_point(|k| *k < r.sheets.0)..].iter().take_while(|k| **k <= r.sheets.1).map(|k| (*k, r.range))) {
                steps += 1;
                if steps > MAX_STEPS {
                    return false;
                }
                for (y, x) in self.sheets[k].no_value.range((r.f0, 0)..=(r.f1, u32::MAX)).filter(|p| p.1 >= r.c0 && p.1 <= r.c1) {
                    if (k, *y, *x) == (i, f, c) {
                        return true;
                    }
                    if seen.len() < MAX_CELLS && seen.insert((k, *y, *x)) {
                        stack.push((k, *y, *x));
                    }
                }
            }
        }
        false
    }
    /// The error of a cell.
    pub fn fault(&self, i: usize, f: u32, c: u32) -> Option<u8> {
        self.sheets.get(i)?.cell(f, c).filter(|x| x.kind == Kind::Error).map(|x| x.datum.min(255) as u8)
    }
    /// First cell with an error among those that a formula reads.
    pub fn faulty_precedent(&self, i: usize, f: u32, c: u32) -> Option<Pos> {
        self.faulty(i, f, c, &mut 0).flatten()
    }
    /// The same, counting the sheets and cells looked at. `None`: they are too many to know.
    fn faulty(&self, i: usize, f: u32, c: u32, steps: &mut usize) -> Option<Option<Pos>> {
        for r in self.reads(i, f, c) {
            for j in r.sheets.0..=r.sheets.1 {
                *steps += 1;
                if *steps > MAX_LOOKED {
                    return None;
                }
                let h = &self.sheets[j];
                if let Some((g, x)) = h.in_range(r.range).take(MAX_CELLS).inspect(|_| *steps += 1).find(|(g, x)| x.kind == Kind::Error && (j, *g, x.col as u32) != (i, f, c)) {
                    return Some(Some((j, g, x.col as u32)));
                }
            }
        }
        Some(None)
    }
    /// The errors of a sheet, by rows; at most `max`.
    pub fn faults(&self, i: usize, max: usize) -> Vec<Fault> {
        let Some(h) = self.sheets.get(i) else { return vec![] };
        let mut steps = 0;
        let all = Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: crate::MAX_COLS - 1 };
        h.in_range(all)
            .filter(|(_, x)| x.kind == Kind::Error)
            .take(max)
            .map(|(f, x)| {
                let cell = (f, x.col as u32);
                Fault { cell, error: x.datum.min(255) as u8, origin: self.faulty(i, cell.0, cell.1, &mut steps) == Some(None) }
            })
            .collect()
    }
}
impl Editor {
    /// Formulas that read a cell themselves, in order.
    pub fn dependents(&mut self, l: &Workbook, i: usize, f: u32, c: u32) -> Vec<Pos> {
        let g = self.take_graph(l);
        let mut v = g.readers(&(i, f, c));
        self.leave_graph(g);
        v.light_sort();
        v.dedup();
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    #[test]
    fn formulas_that_read_themselves() {
        // C1 only reads one of them.
        let (mut l, mut e) = workbook(&["=B1+1;=SUM(A1:A3);=A1;=D1;=1/0"]);
        assert_eq!([0, 1, 2, 3, 4].map(|c| l.is_circular(0, 0, c)), [true, true, false, true, false]);
        e.write(&mut l, 0, vec![(0, 1, "3".into())]).unwrap();
        assert!(!l.is_circular(0, 0, 0));
    }

    /// 8 KB of formula can read 200,000 ranges.
    #[test]
    fn formulas_over_many_sheets() {
        let sheets = 200;
        let (mut l, mut e) = workbook(&["1"]);
        for i in 1..sheets {
            let h = crate::Sheet { name: format!("S{i}"), loaded: true, ..Default::default() };
            l.sheets.push(std::sync::Arc::new(h));
        }
        let own = l.sheets[0].name.clone();
        let sums = |from: u32| (0..3).map(|k| format!("SUM({})", (0..200).map(|f| format!("'{own}:S{}'!B{}", sheets - 1, from + k * 200 + f)).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join("+");
        let h = std::sync::Arc::make_mut(&mut l.sheets[0]);
        // The first reads itself, in the last of its references; the errors, only what comes from none.
        for f in 0..600u32 {
            let t = if f == 599 { sums(1) } else { sums(1000) };
            let col = if f == 599 { 1 } else { 2 };
            h.set_many(vec![(f, col, Some(crate::Cell { datum: 1, col: col as u16, style: 0, kind: Kind::Error, formula: true }), Some(crate::Formula::Own(t.into())))]);
            h.no_value.insert((f, col));
        }
        let t = testdir::CpuTimer::start();
        assert_eq!(l.precedents(0, 599, 1).len(), MAX_RANGES);
        assert!(l.is_circular(0, 599, 1) && !l.is_circular(0, 3, 2));
        assert_eq!(l.faulty_precedent(0, 3, 2), None);
        let v = l.faults(0, 1000);
        // Beyond what can be looked at, none is said to be where it starts.
        assert!(v.len() == 600 && v[0].origin && !v[598].origin, "{}", v.iter().filter(|x| x.origin).count());
        assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
        let _ = e.dependents(&l, 0, 0, 0);
    }

    /// Shifts that end the next day, and a week of them.
    #[test]
    fn hours_that_pass_a_day() {
        let (mut l, mut e) = workbook(&["8:00;17:30", "22:00;6:00", "9:00;18:00"]);
        e.write(&mut l, 0, (0..3).map(|f| (f, 2, format!("=RESIDUO(B{0}-A{0};1)", f + 1))).collect()).unwrap();
        e.write(&mut l, 0, vec![(3, 2, "=SUMA(C1:C3)".into())]).unwrap();
        e.write(&mut l, 0, vec![(4, 2, "=C4*24*10".into())]).unwrap();
        assert_eq!([0, 1, 2, 3, 4].map(|f| l.visible(&l.sheets[0], f, 2)), ["9:30", "8:00", "9:00", "26:30", "265"]);
    }

    #[test]
    fn precedents_dependents_and_errors() {
        // A1=2 B1=A1*2 C1=SUM(A1:B1) D1=1/0 E1=D1+C1
        let (mut l, mut e) = workbook(&["2;=A1*2;=SUM(A1:B1);=1/0;=D1+C1"]);
        assert_eq!(l.precedents(0, 0, 2), [(0, Range::read("A1:B1").unwrap())]);
        assert_eq!(l.precedents(0, 0, 4).len(), 2);
        assert!(l.precedents(0, 0, 0).is_empty());
        assert_eq!(e.dependents(&l, 0, 0, 0), [(0, 0, 1), (0, 0, 2)]);
        assert_eq!(e.dependents(&l, 0, 0, 3), [(0, 0, 4)]);
        // Also what is written later.
        e.write(&mut l, 0, vec![(1, 0, "=A1".into())]).unwrap();
        assert_eq!(e.dependents(&l, 0, 0, 0), [(0, 0, 1), (0, 0, 2), (0, 1, 0)]);
        let v = l.faults(0, 100);
        assert_eq!(v.iter().map(|x| (x.cell, x.origin)).collect::<Vec<_>>(), [((0, 3), true), ((0, 4), false)]);
        assert_eq!(l.faulty_precedent(0, 0, 4), Some((0, 0, 3)));
    }
}
