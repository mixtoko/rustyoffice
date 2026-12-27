//! Where the cursor was before each change, to go back there when it is undone.
use super::{range, Range, SheetView};
use spreadsheet::objects_many::Item;
use std::collections::BTreeMap;

/// The oldest ones go: undoing those goes to the cells that change.
const MOST: usize = 500;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    idx: usize,
    /// The sheet's, in case it is another one there now.
    name: String,
    group: Vec<usize>,
    anchor: (u32, u32),
    cur: (u32, u32),
    others: Vec<Range>,
    picks: Vec<Item>,
}
/// By the version of the workbook that the change left behind.
#[derive(Default)]
pub struct Places(BTreeMap<u64, Place>);

impl SheetView {
    pub fn place_now(&self) -> Option<Place> {
        let s = self.est.get(self.idx)?;
        Some(Place { idx: self.idx, name: self.workbook.sheets.get(self.idx)?.name.clone(), group: self.group.clone(), anchor: s.anchor, cur: s.cur, others: s.others.clone(), picks: self.picks() })
    }
    pub fn keep_place(&mut self, version: u64, p: Option<Place>) {
        let Some(p) = p else { return };
        self.places.0.insert(version, p);
        if self.places.0.len() > MOST {
            self.places.0.pop_first();
        }
    }
    pub fn sheet_of_place(&self, version: u64) -> Option<usize> {
        self.places.0.get(&version).map(|p| p.idx)
    }
    /// Several ranges were chosen then, and `r` is one of them or goes from the first to the last.
    pub fn one_of_several(&self, version: u64, sheet: usize, r: Range) -> bool {
        let Some(p) = self.places.0.get(&version).filter(|p| p.idx == sheet && !p.others.is_empty()) else { return false };
        let last = Range { f0: p.anchor.0.min(p.cur.0), c0: p.anchor.1.min(p.cur.1), f1: p.anchor.0.max(p.cur.0), c1: p.anchor.1.max(p.cur.1) };
        let all = p.others.iter().fold(last, |a, b| Range { f0: a.f0.min(b.f0), c0: a.c0.min(b.c0), f1: a.f1.max(b.f1), c1: a.c1.max(b.c1) });
        r == all || r == last || p.others.contains(&r)
    }
    /// The workbook is again as it was in that version. Returns whether it is known where to go.
    pub fn go_back_to(&mut self, version: u64) -> bool {
        let Some(p) = self.places.0.get(&version).cloned() else { return false };
        if self.workbook.sheets.get(p.idx).is_none_or(|h| h.hidden || h.name != p.name) {
            return false;
        }
        if self.idx != p.idx {
            self.go_to_sheet(p.idx);
        }
        self.restore_group(&p.group);
        self.leave_entry(p.cur);
        let s = &mut self.est[p.idx];
        (s.anchor, s.cur, s.others) = (p.anchor, p.cur, p.others);
        let r = range(s);
        if !p.picks.is_empty() {
            self.pick(p.picks);
            self.reveal_picks();
        } else if r.f1 - r.f0 < 100 && r.c1 - r.c0 < 50 {
            self.focus();
        }
        true
    }
}
