//! Cells that are followed wherever they are: the list of those watched while working elsewhere.
//! They move at once with each change and go back with it when it is undone. What cannot be
//! followed is said to be gone: another cell is never shown in its place.
use crate::edit::{Editor, Step, What};
use crate::structure::{place, Op};
use crate::{Range, Workbook, MAX_COLS, MAX_ROWS};

/// What moved cells in a step. Kept in it, to undo it also for cells watched afterwards.
pub(crate) struct Moved {
    /// No other one has it.
    serial: u64,
    part: String,
    /// Where cells sent to another sheet went.
    to: Option<String>,
    op: Op,
}
impl Moved {
    pub(crate) fn weight(&self) -> usize {
        std::mem::size_of::<Moved>() + if let Op::Rows(v) | Op::Gone(v) = &self.op { v.len() * 4 } else { 0 }
    }
    fn away(&self) -> Option<(&str, Range, Range)> {
        let (Op::Send { de, df, dc, .. }, Some(to)) = (&self.op, &self.to) else { return None };
        let m = |x: u32, d: i64| (x as i64 + d) as u32;
        Some((to, *de, Range { f0: m(de.f0, *df), f1: m(de.f1, *df), c0: m(de.c0, *dc), c1: m(de.c1, *dc) }))
    }
    /// Where a cell goes, or where it came from. `None` if there is no such cell on that side.
    fn carry(&self, sheet: &str, (f, c): (u32, u32), back: bool) -> Option<(String, (u32, u32))> {
        if let Some((to, de, dest)) = self.away() {
            let (a, x, b, y) = if back { (to, dest, &*self.part, de) } else { (&*self.part, de, to, dest) };
            return if sheet == a && x.contains(f, c) {
                Some((b.to_string(), (y.f0 + f - x.f0, y.c0 + c - x.c0)))
            } else {
                (!(sheet == b && y.contains(f, c))).then(|| (sheet.to_string(), (f, c)))
            };
        }
        if sheet != self.part {
            return Some((sheet.to_string(), (f, c)));
        }
        let at = if back { origin(&self.op, f, c) } else { place(&self.op, f, c) };
        at.map(|p| (sheet.to_string(), p))
    }
}
/// The cell that ended up there. `None` if it was not anywhere: it is one of those inserted.
fn origin(op: &Op, f: u32, c: u32) -> Option<(u32, u32)> {
    let less = |x: u32, en: u32, n: i64| if x < en { Some(x) } else { u32::try_from(x as i64 - n).ok() };
    let shift = |axis: &crate::edit::Axis2, en: u32, n: i64| match axis {
        crate::edit::Axis2::Rows => Some((less(f, en, n)?, c)),
        crate::edit::Axis2::Columns => Some((f, less(c, en, n)?)),
    };
    let p = match op {
        Op::Shift { axis, en, n } => shift(axis, *en, *n)?,
        Op::Cells { axis, band, en, n } => {
            let x = if *axis == crate::edit::Axis2::Rows { c } else { f };
            if (band.0..=band.1).contains(&x) { shift(axis, *en, *n)? } else { (f, c) }
        }
        Op::Move { de, df, dc, .. } => {
            let back = (f as i64 - df, c as i64 - dc);
            match (u32::try_from(back.0), u32::try_from(back.1)) {
                (Ok(a), Ok(b)) if de.contains(a, b) => (a, b),
                _ if de.contains(f, c) => return None,
                _ => (f, c),
            }
        }
        Op::Rows(v) => (nearest(f + 1, |x| x as usize + v.partition_point(|p| *p <= x) >= f as usize), c),
        // The last one that has as many rows above: those before it are the ones that went.
        Op::Gone(v) => (nearest(MAX_ROWS, |x| x as usize - v.partition_point(|p| *p < x) > f as usize).checked_sub(1)?, c),
        _ => (f, c),
    };
    (p.0 < MAX_ROWS && p.1 < MAX_COLS && place(op, p.0, p.1) == Some((f, c))).then_some(p)
}
/// The first number up to `end` that is of that kind, when all those after it are.
fn nearest(end: u32, is: impl Fn(u32) -> bool) -> u32 {
    let (mut a, mut b) = (0, end);
    while a < b {
        let m = a + (b - a) / 2;
        if is(m) { b = m } else { a = m + 1 }
    }
    a
}

/// A cell, by the part of its sheet. Without place, it is no longer there.
#[derive(Clone, Debug)]
pub struct Watched {
    pub sheet: String,
    pub at: Option<(u32, u32)>,
    /// The change that took it, and where it was: going over it the other way brings it back.
    taken: Option<(u64, String, (u32, u32))>,
    /// Its sheet is not in the workbook now.
    away: bool,
}
impl Watched {
    fn carry(&mut self, m: &Moved, back: bool) {
        match (self.at, &self.taken) {
            (Some(at), _) => match m.carry(&self.sheet, at, back) {
                Some((sheet, at)) => (self.sheet, self.at) = (sheet, Some(at)),
                None => (self.at, self.taken) = (None, Some((m.serial, self.sheet.clone(), at))),
            },
            (None, Some((serial, ..))) if *serial == m.serial => {
                if let Some((_, sheet, at)) = self.taken.take() {
                    (self.sheet, self.at) = (sheet, Some(at));
                }
            }
            _ => {}
        }
    }
}
fn of_step<'a>(p: &'a Step, o: &mut Vec<&'a Moved>) {
    if let What::Several(v) = &p.what {
        v.iter().for_each(|p| of_step(p, o));
    }
    o.extend(&p.moved);
}

impl Editor {
    /// Before a change that moves cells of a sheet is kept as a step.
    pub(crate) fn note_move(&mut self, l: &Workbook, i: usize, op: &Op) {
        let Some(part) = self.parts.get(i).cloned() else { return };
        let to = if let Op::Send { to, .. } = op { l.sheets.iter().position(|h| h.name == *to).and_then(|k| self.parts.get(k).cloned()) } else { None };
        self.serial += 1;
        let m = Moved { serial: self.serial, part, to, op: op.clone() };
        self.watching.iter_mut().for_each(|w| w.carry(&m, false));
        self.moved.push(m);
    }
    /// The watched cells go over a step, which is done again or undone.
    pub(crate) fn watch_step(&mut self, p: &Step, redo: bool) {
        if self.watching.is_empty() {
            return;
        }
        let mut v = vec![];
        of_step(p, &mut v);
        if !redo {
            v.reverse();
        }
        for w in &mut self.watching {
            v.iter().for_each(|m| w.carry(m, !redo));
        }
        for w in &mut self.watching {
            w.away = !self.parts.contains(&w.sheet);
        }
    }
    /// After something new is done, a sheet that was not there is another one with the same part.
    pub(crate) fn watch_sheets(&mut self) {
        for w in &mut self.watching {
            let away = !self.parts.contains(&w.sheet);
            if std::mem::replace(&mut w.away, away) && !away {
                (w.at, w.taken) = (None, None);
            }
        }
    }
    pub fn watching(&self) -> &[Watched] {
        &self.watching
    }
    pub fn watch(&mut self, i: usize, cells: impl Iterator<Item = (u32, u32)>) {
        let Some(part) = self.parts.get(i).cloned() else { return };
        for at in cells {
            if !self.watching.iter().any(|w| w.sheet == part && w.at == Some(at)) {
                self.watching.push(Watched { sheet: part.clone(), at: Some(at), taken: None, away: false });
            }
        }
    }
    /// Those that the file says, as it was opened.
    pub fn watch_those_of(&mut self, l: &Workbook, most: usize) {
        for (i, h) in l.sheets.iter().enumerate() {
            let left = most.saturating_sub(self.watching.len());
            self.watch(i, h.watches.iter().copied().take(left));
        }
    }
    pub fn unwatch(&mut self, k: usize) {
        if k < self.watching.len() {
            self.watching.remove(k);
        }
    }
    /// The sheet a watched cell is in now, and the cell.
    pub fn watched(&self, l: &Workbook, k: usize) -> Option<(usize, u32, u32)> {
        let w = self.watching.get(k)?;
        let (f, c) = w.at?;
        let i = self.parts.iter().position(|p| *p == w.sheet)?;
        (i < l.sheets.len()).then_some((i, f, c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Axis2;

    fn book() -> (Workbook, Editor) {
        let mut q = crate::blank::template("H");
        let l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        (l, Editor::from_package(q).unwrap())
    }
    #[test]
    fn they_go_with_their_cells() {
        let (mut l, mut e) = book();
        e.write(&mut l, 0, vec![(4, 1, "5".into()), (5, 1, "6".into())]).unwrap();
        e.watch(0, [(4, 1), (5, 1), (4, 1)].into_iter());
        assert_eq!(e.watching().len(), 2);
        let at = |l: &Workbook, e: &Editor| [e.watched(l, 0), e.watched(l, 1)];
        assert_eq!(at(&l, &e), [Some((0, 4, 1)), Some((0, 5, 1))]);
        e.insert(&mut l, 0, Axis2::Rows, 2, 3).unwrap();
        assert_eq!(at(&l, &e), [Some((0, 7, 1)), Some((0, 8, 1))]);
        e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
        e.remove_rows(&mut l, 0, 7, 1).unwrap();
        assert_eq!(at(&l, &e), [None, Some((0, 7, 1))]);
        // Undoing brings back even the deleted one, and doing it again too.
        e.undo(&mut l, false);
        assert_eq!(at(&l, &e), [Some((0, 7, 1)), Some((0, 8, 1))]);
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!(at(&l, &e), [Some((0, 4, 1)), Some((0, 5, 1))]);
        e.undo(&mut l, true);
        assert_eq!(at(&l, &e), [Some((0, 7, 1)), Some((0, 8, 1))]);
        // A sheet before it.
        e.add_sheet(&mut l, 0).unwrap();
        e.move_sheet(&mut l, 1, 0).unwrap();
        assert_eq!(at(&l, &e), [Some((1, 7, 1)), Some((1, 8, 1))]);
        e.remove_sheet(&mut l, 1).unwrap();
        assert_eq!(at(&l, &e), [None, None]);
        e.undo(&mut l, false);
        assert_eq!(at(&l, &e), [Some((1, 7, 1)), Some((1, 8, 1))]);
    }
    #[test]
    fn what_was_done_before_watching_is_undone_too() {
        let (mut l, mut e) = book();
        e.write(&mut l, 0, vec![(6, 1, "siete".into())]).unwrap();
        e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
        e.watch(0, [(7, 1), (0, 0)].into_iter());
        e.undo(&mut l, false);
        assert_eq!(e.watched(&l, 0), Some((0, 6, 1)));
        assert_eq!(e.watched(&l, 1), None, "it was in the row that is not there");
        e.undo(&mut l, true);
        assert_eq!([e.watched(&l, 0), e.watched(&l, 1)], [Some((0, 7, 1)), Some((0, 0, 0))]);
        // Many, one after another.
        for _ in 0..600 {
            e.insert(&mut l, 0, Axis2::Columns, 0, 1).unwrap();
        }
        assert_eq!(e.watched(&l, 0), Some((0, 7, 601)));
    }
    #[test]
    fn a_new_sheet_is_not_the_one_there_was() {
        let (mut l, mut e) = book();
        e.write(&mut l, 0, vec![(0, 0, "x".into())]).unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        e.watch(1, [(2, 2)].into_iter());
        e.undo(&mut l, false);
        assert_eq!(e.watched(&l, 0), None);
        e.add_sheet(&mut l, 0).unwrap();
        assert_eq!(e.watched(&l, 0), None);
    }
    /// Cells with something no other one has, after changes, undone and done again at random.
    #[test]
    fn it_is_always_the_same_cell() {
        let mut seed = 7u64;
        let mut dice = |n: u32| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % n as u64) as u32
        };
        let mut lived = 0;
        for round in 0..25 {
            let (mut l, mut e) = book();
            e.add_sheet(&mut l, 0).unwrap();
            for i in 0..2 {
                e.write(&mut l, i, (0..60).map(|k| (k / 6, k % 6, format!("{i}-{k}"))).collect()).unwrap();
            }
            if round % 2 == 1 {
                // With something that hangs from the cells, it is another way.
                e.write(&mut l, 0, vec![(30, 0, "=SUM(A1:C9)".into())]).unwrap();
                e.set_comment(&mut l, 0, (3, 3), Some("n".into())).unwrap();
            }
            let made = e.done.len();
            let mut names: Vec<String> = vec![];
            for step in 0..60 {
                let (i, f, c) = (dice(2) as usize, dice(12), dice(7));
                let r = Range { f0: f, c0: c, f1: f + dice(3), c1: c + dice(2) };
                match dice(12) {
                    0 => drop(e.insert(&mut l, i, Axis2::Rows, f, 1 + dice(3) as i64)),
                    1 => drop(e.insert(&mut l, i, Axis2::Columns, c, 1)),
                    2 => drop(e.remove_rows(&mut l, i, f, 1 + dice(2))),
                    3 => drop(e.insert_cells(&mut l, i, r, if dice(2) == 0 { Axis2::Rows } else { Axis2::Columns })),
                    4 => {
                        let clip = Editor::copy(&l, i, r, String::new(), true);
                        let (j, f, c) = (dice(2) as usize, dice(12), dice(7));
                        drop(e.paste(&mut l, j, Range::single(f, c), &clip, false));
                    }
                    5..=7 => {
                        // Not as far as the sheets and what they have.
                        if e.done.len() > made {
                            e.undo(&mut l, false);
                        }
                    }
                    8 | 9 => drop(e.undo(&mut l, true)),
                    _ => {
                        let t = l.visible(&l.sheets[i], f, c);
                        if t.contains('-') && !names.contains(&t) {
                            e.watch(i, [(f, c)].into_iter());
                            if e.watching().len() > names.len() {
                                names.push(t);
                            }
                        }
                    }
                }
                for (k, name) in names.iter().enumerate() {
                    if let Some((i, f, c)) = e.watched(&l, k) {
                        assert_eq!(l.visible(&l.sheets[i], f, c), *name, "round {round}, step {step}");
                        lived += 1;
                    } else {
                        // Not lost if it is still somewhere.
                        let there = (0..2).any(|i| (0..90).any(|f| (0..90).any(|c| l.visible(&l.sheets[i], f, c) == *name)));
                        assert!(!there, "round {round}, step {step}: {name}");
                    }
                }
            }
        }
        assert!(lived > 2000, "{lived}");
    }
    #[test]
    fn those_of_the_file() {
        let mut q = crate::blank::template("H");
        let part = "xl/worksheets/sheet1.xml";
        let s = String::from_utf8(q.part(part).unwrap().to_vec()).unwrap();
        // They go before the drawing, after the breaks.
        let s = s.replace("</worksheet>", "<cellWatches><cellWatch r=\"B5\"/><cellWatch r=\"C9\"/></cellWatches></worksheet>");
        q.set(part, s.into_bytes());
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.watch_those_of(&l, 10);
        assert_eq!([e.watched(&l, 0), e.watched(&l, 1)], [Some((0, 4, 1)), Some((0, 8, 2))]);
        e.write(&mut l, 0, vec![(4, 1, "5".into())]).unwrap();
        let read = |b: Vec<u8>| Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        let kept = |e: &mut Editor, l: &Workbook| read(e.bytes(l).unwrap()).sheets[0].watches.clone();
        assert_eq!(kept(&mut e, &l), [(4, 1), (8, 2)]);
        e.insert(&mut l, 0, Axis2::Rows, 2, 3).unwrap();
        assert_eq!(kept(&mut e, &l), [(7, 1), (11, 2)]);
        e.insert_cells(&mut l, 0, Range::single(0, 1), Axis2::Rows).unwrap();
        assert_eq!(kept(&mut e, &l), [(8, 1), (11, 2)]);
        e.remove_rows(&mut l, 0, 8, 1).unwrap();
        assert_eq!(kept(&mut e, &l), [(10, 2)]);
        e.remove_rows(&mut l, 0, 10, 1).unwrap();
        assert!(kept(&mut e, &l).is_empty());
        let b = e.bytes(&l).unwrap();
        assert!(!String::from_utf8_lossy(&ooxml::Package::from_bytes(b).unwrap().part(part).unwrap()).contains("cellWatch"));
    }
}
