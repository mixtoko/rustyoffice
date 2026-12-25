//! Cells that are followed wherever they are: the list of those watched while working elsewhere.
use crate::edit::Editor;
use crate::structure::{place, Op};
use crate::Workbook;
use std::collections::HashMap;

/// Changes in a row that are remembered, and states of the workbook whose places are.
const MOVES: usize = 500;
const STATES: usize = 300;

/// A cell, by the part of its sheet, that no other one takes. Without place, it was deleted.
#[derive(Clone, PartialEq, Debug)]
pub struct Watched {
    pub sheet: String,
    pub at: Option<(u32, u32)>,
}
#[derive(Default)]
pub struct Watch {
    pub list: Vec<Watched>,
    /// The state of the workbook they are in, and where they were in others: undoing goes back to one.
    version: u64,
    states: HashMap<u64, Vec<Option<(u32, u32)>>>,
}

impl Editor {
    pub(crate) fn note_move(&mut self, i: usize, op: &Op) {
        let part = self.parts.get(i);
        if let (Some(v), Some(part)) = (&mut self.followed, part) {
            if v.len() < MOVES {
                v.push((part.clone(), op.clone()));
            }
        }
    }
    /// Which part a sheet is, to find it again when they change places.
    pub fn part(&self, i: usize) -> Option<&str> {
        self.parts.get(i).map(|s| s.as_str())
    }
}
impl Watch {
    pub fn add(&mut self, e: &mut Editor, i: usize, cells: impl Iterator<Item = (u32, u32)>) {
        self.update(e);
        let Some(part) = e.part(i).map(str::to_string) else { return };
        for at in cells {
            let x = Watched { sheet: part.clone(), at: Some(at) };
            if !self.list.contains(&x) {
                self.list.push(x);
            }
        }
        // What is known of the other states is of other cells.
        self.states.clear();
    }
    pub fn remove(&mut self, k: usize) {
        if k < self.list.len() {
            self.list.remove(k);
            self.states.clear();
        }
    }
    /// Where they are after the last changes.
    pub fn update(&mut self, e: &mut Editor) {
        let moves = e.followed.replace(vec![]);
        let now = e.version();
        let Some(moves) = moves else {
            self.version = now;
            return;
        };
        if now == self.version {
            return;
        }
        let places = |v: &[Watched]| v.iter().map(|w| w.at).collect::<Vec<_>>();
        if self.states.len() >= STATES {
            self.states.clear();
        }
        self.states.insert(self.version, places(&self.list));
        self.version = now;
        if let Some(v) = self.states.get(&now) {
            self.list.iter_mut().zip(v).for_each(|(w, at)| w.at = *at);
            return;
        }
        for (part, op) in &moves {
            for w in self.list.iter_mut().filter(|w| w.sheet == *part) {
                w.at = w.at.and_then(|(f, c)| place(op, f, c));
            }
        }
    }
    /// The sheet it is in now and the cell.
    pub fn find(&self, l: &Workbook, e: &Editor, k: usize) -> Option<(usize, u32, u32)> {
        let w = self.list.get(k)?;
        let (f, c) = w.at?;
        let i = e.parts.iter().position(|p| *p == w.sheet)?;
        (i < l.sheets.len()).then_some((i, f, c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Axis2;

    #[test]
    fn they_go_with_their_cells() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, vec![(4, 1, "5".into()), (5, 1, "6".into())]).unwrap();
        let mut w = Watch::default();
        w.add(&mut e, 0, [(4, 1), (5, 1), (4, 1)].into_iter());
        assert_eq!(w.list.len(), 2);
        let at = |w: &mut Watch, l: &Workbook, e: &mut Editor| {
            w.update(e);
            [w.find(l, e, 0), w.find(l, e, 1)]
        };
        assert_eq!(at(&mut w, &l, &mut e), [Some((0, 4, 1)), Some((0, 5, 1))]);
        e.insert(&mut l, 0, Axis2::Rows, 2, 3).unwrap();
        assert_eq!(at(&mut w, &l, &mut e), [Some((0, 7, 1)), Some((0, 8, 1))]);
        e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
        at(&mut w, &l, &mut e);
        e.remove_rows(&mut l, 0, 7, 1).unwrap();
        assert_eq!(at(&mut w, &l, &mut e), [None, Some((0, 7, 1))]);
        // Undoing brings back even the deleted one, at once or step by step, and doing it again too.
        e.undo(&mut l, false);
        assert_eq!(at(&mut w, &l, &mut e), [Some((0, 7, 1)), Some((0, 8, 1))]);
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!(at(&mut w, &l, &mut e), [Some((0, 4, 1)), Some((0, 5, 1))]);
        e.undo(&mut l, true);
        assert_eq!(at(&mut w, &l, &mut e), [Some((0, 7, 1)), Some((0, 8, 1))]);
        // A sheet before it.
        e.add_sheet(&mut l, 0).unwrap();
        e.move_sheet(&mut l, 1, 0).unwrap();
        assert_eq!(at(&mut w, &l, &mut e), [Some((1, 7, 1)), Some((1, 8, 1))]);
        e.remove_sheet(&mut l, 1).unwrap();
        assert_eq!(at(&mut w, &l, &mut e), [None, None]);
        e.undo(&mut l, false);
        assert_eq!(at(&mut w, &l, &mut e), [Some((1, 7, 1)), Some((1, 8, 1))]);
    }
}
