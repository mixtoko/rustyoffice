//! Rows and columns that come and go, and sheets that change their name, without writing the rows of
//! the parts each time.
//!
//! Writing them again takes longer than all the rest together, and it is only needed to save. Until
//! then the part of a sheet has everything but its rows, and what they were is in its `Changes`, with
//! what has been done to them since. `Editor::dump`, which goes before whatever reads the parts, writes
//! them in one pass: each cell where all of it takes it, and the formulas as the workbook has them.
//! What was typed before is written after, so its places are moved as well.
use crate::dump::{Changes, VALUE};
use crate::edit::{err, Axis2, Editor, R};
use crate::in_place::{any_changes, can, says_height};
use crate::structure::{fix_rows, place, Op, Walk};
use crate::{Sheet, Workbook};
use ooxml::Error;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

/// From this number of changes on the rows are written: all of them are looked at for each row.
const MOST: usize = 64;

/// The rows that are not in the part of their sheet.
#[derive(Clone, Debug)]
pub(crate) struct Moved {
    /// The part as it was, and where its rows are.
    part: Arc<Vec<u8>>,
    rows: Range<usize>,
    /// What the package had: nothing if it was as in the file.
    was: Option<(String, Option<Arc<Vec<u8>>>)>,
    /// The part without rows, as it was left.
    stub: Arc<Vec<u8>>,
    /// What has moved its rows and columns, in order.
    ops: Vec<Op>,
    /// The formulas are no longer the ones of the part.
    formulas: bool,
    /// Rows the workbook had after the last change.
    pub count: usize,
}
impl Moved {
    /// The bytes it keeps from being freed.
    pub fn parts(&self) -> [&Arc<Vec<u8>>; 2] {
        [&self.part, &self.stub]
    }
    fn text(&self) -> Result<&str, Error> {
        self.part.get(self.rows.clone()).and_then(|b| std::str::from_utf8(b).ok()).ok_or_else(|| Error::Corrupt("hoja no válida".into()))
    }
    /// The rows as they have to be now, but for what is in `Changes`.
    pub fn rows(&self, h: &Sheet) -> Result<String, Error> {
        let s = self.text()?;
        if !self.formulas && self.ops.is_empty() {
            return Ok(s.into());
        }
        fix_rows(s, "", &Walk { h, ops: &self.ops, fixing: None })
    }
}

#[cfg(test)]
thread_local! {
    /// Everything is done by `structure`'s `operate`, to compare.
    pub(crate) static AT_ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Changes made without writing the rows.
    pub(crate) static LATER: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

pub(crate) fn key(part: &str) -> String {
    part.trim_start_matches('/').to_ascii_lowercase()
}
/// Some formula of these rows has no result.
fn any_without_result(b: &[u8]) -> bool {
    memchr::memmem::find(b, b"</f></c>").is_some() || memchr::memmem::find_iter(b, "/></c>").any(|k| memchr::memrchr(b'<', &b[..k]).is_some_and(|k| b[k + 1..].starts_with(b"f")))
}

impl Editor {
    /// Takes its rows out of the part of a sheet. `false`: it is not as programs write them.
    fn lift(&mut self, h: &Sheet, i: usize) -> R<bool> {
        if self.k[i].moved.is_some() {
            return Ok(true);
        }
        if self.k[i].all || h.truncated || !h.loaded || h.listed_height.is_some() {
            return Ok(false);
        }
        let name = self.parts[i].clone();
        let part = self.package.shared(&name).map_err(err)?;
        let Ok(s) = std::str::from_utf8(&part) else { return Ok(false) };
        let Ok(p) = crate::chunks::split(s) else { return Ok(false) };
        if !p.pre.is_empty() || p.after.contains("<sheetData") || p.rows.contains("<sheetData") {
            return Ok(false);
        }
        let begin = if p.rows.is_empty() { 0 } else { p.rows.as_ptr() as usize - s.as_ptr() as usize };
        let rows = begin..begin + p.rows.len();
        let stub = format!("{}<sheetData{}/>{}", p.before, p.attrs, p.after);
        let was = self.package.changes.get(&key(&name)).cloned();
        self.package.set(&name, stub.into_bytes());
        let stub = self.package.shared(&name).map_err(err)?;
        self.k[i].moved = Some(Moved { part, rows, was, stub, ops: vec![], formulas: false, count: 0 });
        Ok(true)
    }
    /// Leaves the part as it was if nothing has been done to the sheet since its rows were taken out.
    pub(crate) fn put_rows_back(&mut self, i: usize) -> bool {
        let k = &mut self.k[i];
        let Some(m) = k.moved.take() else { return false };
        let same = k.empty() && !m.formulas && m.ops.is_empty() && self.package.shared(&self.parts[i]).is_ok_and(|b| Arc::ptr_eq(&b, &m.stub));
        if !same {
            k.moved = Some(m);
            return false;
        }
        match m.was {
            Some(x) => self.package.changes.insert(key(&self.parts[i]), x),
            None => self.package.changes.remove(&key(&self.parts[i])),
        };
        self.k[i] = Changes::default();
        true
    }
    /// Writes in the part what is around the rows, and leaves the rest waiting.
    fn write_around(&mut self, l: &Workbook, i: usize) -> R<()> {
        let k = std::mem::take(&mut self.k[i]);
        let waiting = Changes { cells: k.cells, rows: k.rows, outline: k.outline, moved: k.moved, results: k.results, ..Default::default() };
        self.k[i] = Changes { cells: Default::default(), rows: Default::default(), moved: None, ..k };
        let r = self.write_sheet(l, i);
        self.k[i] = waiting;
        r
    }
    /// The same as `dump` for whoever only changes what is around the rows: those of the sheets with
    /// something pending go on waiting.
    pub(crate) fn dump_around(&mut self, l: &Workbook) -> R<()> {
        #[cfg(test)]
        if AT_ONCE.get() {
            return self.dump(l);
        }
        if self.is_fresh() || !self.each_its_part(l) {
            return self.dump(l);
        }
        self.prepare_dump(l)?;
        for (j, h) in l.sheets.iter().enumerate() {
            if self.k[j].empty() {
                continue;
            }
            if !self.lift(h, j)? {
                self.write_sheet(l, j)?;
                continue;
            }
            if !self.k[j].rows.is_empty() {
                self.free_objects(l, j, None, |_| true)?;
            }
            self.write_around(l, j)?;
            if let Some(m) = &mut self.k[j].moved {
                m.count = h.rows.len();
            }
        }
        if self.compute {
            crate::structure::request_calc(&mut self.package, &self.workbook_part).map_err(err)?;
        }
        #[cfg(test)]
        LATER.set(LATER.get() + 1);
        Ok(())
    }
    /// Before many changes, each of which looks at what is around the rows of the parts: they have
    /// nothing else until they are written again.
    pub(crate) fn rows_later(&mut self, l: &Workbook) -> R<()> {
        #[cfg(test)]
        if AT_ONCE.get() {
            return Ok(());
        }
        if self.is_fresh() || !self.each_its_part(l) {
            return Ok(());
        }
        self.dump_around(l)?;
        for (j, h) in l.sheets.iter().enumerate() {
            if self.k[j].moved.is_none() && self.lift(h, j)? {
                if let Some(m) = &mut self.k[j].moved {
                    m.count = h.rows.len();
                }
            }
        }
        Ok(())
    }
    /// All the sheets are known, and each one has its own part.
    fn each_its_part(&self, l: &Workbook) -> bool {
        let count = self.parts.len();
        self.unknown.is_empty() && l.sheets.len() == count && self.parts.iter().map(|p| key(p)).collect::<HashSet<_>>().len() == count
    }
    /// `structure`'s `operate` for what moves rows or columns or changes a name, when all the sheets
    /// are known. `false`: it has to be done there.
    pub(crate) fn operate_later(&mut self, l: &mut Workbook, i: usize, op: &Op) -> R<bool> {
        #[cfg(test)]
        if AT_ONCE.get() {
            return Ok(false);
        }
        let count = self.parts.len();
        if !(op.moves() || matches!(op, Op::Rename(_))) || !self.each_its_part(l) {
            return Ok(false);
        }
        if self.is_fresh() || self.k.iter().any(|k| k.moved.as_ref().is_some_and(|m| m.ops.len() >= MOST)) {
            self.dump(l)?;
        } else {
            self.prepare_dump(l)?;
        }
        for (j, h) in l.sheets.iter().enumerate() {
            if !self.lift(h, j)? {
                return Ok(false);
            }
        }
        let name = l.sheets[i].name.clone();
        let mut touched = vec![];
        for (j, h) in l.sheets.iter().enumerate() {
            let own = j == i;
            if !(own && op.moves() || any_changes(h, own, &name, op)) {
                continue;
            }
            let k = &self.k[j];
            let height = |f: u32| k.moved.as_ref().is_some_and(|m| m.ops.is_empty() && !k.rows.contains_key(&f) && m.text().is_ok_and(|s| says_height(s, f)));
            if !can(l, j, own, op, &height) {
                return Ok(false);
            }
            touched.push(j);
        }
        if op.moves() {
            self.results_later(l);
        }
        for j in 0..count {
            // What does not go with the cells, before the rows get another height.
            if !self.k[j].rows.is_empty() || j == i && op.moves() {
                let alone = self.k[j].rows.is_empty() && self.k[j].cols.is_empty();
                self.free_objects(l, j, Some(op).filter(|_| alone), |_| true)?;
            }
            self.write_around(l, j)?;
        }
        self.fix_around(i, &name, op)?;
        for j in touched {
            let own = j == i && op.moves();
            crate::in_place::operate(l, j, j == i, &name, op);
            let k = &mut self.k[j];
            if own {
                k.follow(op);
            }
            if let Some(m) = &mut k.moved {
                m.formulas = true;
                if own {
                    m.ops.push(op.clone());
                }
            }
        }
        for (k, h) in self.k.iter_mut().zip(&l.sheets) {
            if let Some(m) = &mut k.moved {
                m.count = h.rows.len();
            }
        }
        self.operate_parts(i, &name, op)?;
        #[cfg(test)]
        LATER.set(LATER.get() + 1);
        Ok(true)
    }
    /// Formulas that the file has without a result were computed when it was opened: as their cells
    /// are not read again, the results have to go to the file.
    fn results_later(&mut self, l: &Workbook) {
        for (k, h) in self.k.iter_mut().zip(&l.sheets).filter(|x| !x.0.results) {
            k.results = true;
            let Some(m) = &k.moved else { continue };
            if h.formulas.is_empty() || !any_without_result(m.part.get(m.rows.clone()).unwrap_or_default()) {
                continue;
            }
            // Which ones, only reading them would tell.
            for p in h.formulas.iter().map(|x| (x.0, x.1 as u32)).filter(|p| !h.no_value.contains(p)) {
                *k.cells.entry(p).or_default() |= VALUE;
            }
        }
    }
    /// The parts whose rows wait, once written, are what the workbook has.
    #[cfg(test)]
    pub(crate) fn check_waiting(&mut self, l: &Workbook) {
        if crate::in_place::UNCHECKED.get() {
            return;
        }
        let (k, parts) = (self.k.clone(), self.package.changes.clone());
        for i in 0..k.len() {
            self.write_sheet(l, i).unwrap();
        }
        self.package.refresh();
        crate::in_place::check(l, &Workbook::from_package(&mut self.package, &mut |_| {}).unwrap(), false);
        (self.k, self.package.changes) = (k, parts);
        self.package.refresh();
    }
}
impl Changes {
    /// The cells and rows that wait go where `op` takes them.
    fn follow(&mut self, op: &Op) {
        self.cells = std::mem::take(&mut self.cells).into_iter().filter_map(|(p, q)| Some((place(op, p.0, p.1)?, q))).collect::<Vec<_>>().into_iter().collect();
        if !matches!(op, Op::Shift { axis: Axis2::Columns, .. }) {
            self.rows = std::mem::take(&mut self.rows).into_iter().filter_map(|(f, x)| Some((place(op, f, 0)?.0, x))).collect();
        }
    }
}
