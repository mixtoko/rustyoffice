//! Who a formula reads and who reads it, and the errors of a sheet with where they come from.
use ooxml::light_sort::LightSort as _;
use crate::edit::Editor;
use crate::parse::{bbox, deps, Deps};
use crate::recalc::Pos;
use crate::{Kind, Range, Workbook};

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

impl Workbook {
    /// The ranges read by the formula of a cell, without repeating them.
    pub fn precedents(&self, i: usize, f: u32, c: u32) -> Vec<(usize, Range)> {
        let Some(h) = self.sheets.get(i) else { return vec![] };
        // The cells of an array have the formula in the first one.
        let (f, c) = h.arrays.covering(f, c).map_or((f, c), |a| a.anchor());
        let Some(t) = h.formula(f, c) else { return vec![] };
        let mut d = Deps::default();
        deps(self, i, (f, c), &t, 0, &mut d);
        let mut v: Vec<(usize, Range)> = vec![];
        let several = d.spans.iter().take(1000).flat_map(|(x, y, a, b)| (*x..=*y).map(move |j| (j, *a, *b)));
        for (j, a, b) in d.ranges.iter().copied().chain(several) {
            let r = (j, bbox(&a, &b));
            if !v.contains(&r) && j < self.sheets.len() {
                v.push(r);
            }
        }
        v
    }
    /// Whether a formula has no value because it reads its own cell, straight or through others.
    pub fn is_circular(&self, i: usize, f: u32, c: u32) -> bool {
        // Those of a circle have no value: only they are followed.
        if self.sheets.get(i).is_none_or(|h| !h.no_value.contains(&(f, c))) {
            return false;
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut stack = vec![(i, f, c)];
        while let Some((j, y, x)) = stack.pop() {
            for (k, r) in self.precedents(j, y, x) {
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
        self.sheets.get(i)?.cell(f, c).filter(|x| x.kind == Kind::Error).map(|x| x.datum.min(99) as u8)
    }
    /// First cell with an error among those that a formula reads.
    pub fn faulty_precedent(&self, i: usize, f: u32, c: u32) -> Option<Pos> {
        self.precedents(i, f, c).into_iter().find_map(|(j, r)| {
            let h = &self.sheets[j];
            h.in_range(r).take(MAX_CELLS).find(|(g, x)| x.kind == Kind::Error && (j, *g, x.col as u32) != (i, f, c)).map(|(g, x)| (j, g, x.col as u32))
        })
    }
    /// The errors of a sheet, by rows; at most `max`.
    pub fn faults(&self, i: usize, max: usize) -> Vec<Fault> {
        let Some(h) = self.sheets.get(i) else { return vec![] };
        let all = Range { f0: 0, c0: 0, f1: crate::MAX_ROWS - 1, c1: crate::MAX_COLS - 1 };
        h.in_range(all)
            .filter(|(_, x)| x.kind == Kind::Error)
            .take(max)
            .map(|(f, x)| {
                let cell = (f, x.col as u32);
                Fault { cell, error: x.datum.min(99) as u8, origin: self.faulty_precedent(i, cell.0, cell.1).is_none() }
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
