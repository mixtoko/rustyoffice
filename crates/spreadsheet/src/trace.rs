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
        for (j, a, b) in &d.ranges {
            let r = (*j, bbox(a, b));
            if !v.contains(&r) && *j < self.sheets.len() {
                v.push(r);
            }
        }
        v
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
