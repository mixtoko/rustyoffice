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
use ooxml::xml::Reader;
use ooxml::{Error, Package};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

/// From this number of changes on the rows are written: all of them are looked at for each row.
const MOST: usize = 64;

/// What there is around the rows of a sheet that has many: to take them out of its part there is no need
/// to read it again.
#[derive(Clone)]
pub(crate) struct Shell {
    /// The part without its rows.
    text: String,
    /// Where they begin in it, and where what closes them ends.
    rows: Range<usize>,
    /// Some formula has no result.
    bare: bool,
    /// The part, as `Package::fingerprint` tells it.
    mark: Option<u64>,
}
/// It is of the file, and not of what is seen: two sheets are the same with another.
impl std::fmt::Debug for Shell {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Shell")
    }
}
impl Shell {
    /// `l` has just read what opens the rows.
    pub fn begin(l: &Reader) -> Option<Shell> {
        let text = std::str::from_utf8(l.so_far()?).ok()?;
        let start = text.len();
        Some(Shell { text: text.into(), rows: start..start, bare: false, mark: None })
    }
    /// And now what closes them. Of a few rows it is not worth it.
    pub fn rows_end(self, l: &mut Reader) -> Option<Shell> {
        const MANY: usize = if cfg!(test) { 0 } else { 1 << 20 };
        let end = usize::try_from(l.place()).ok()?;
        (end.checked_sub(self.rows.start)? > MANY).then(|| l.keep())?;
        Some(Shell { rows: self.rows.start..end, ..self })
    }
    /// And all that there was.
    pub fn end(mut self, l: &mut Reader, bare: bool) -> Option<Shell> {
        self.text.push_str("</sheetData>");
        self.text.push_str(std::str::from_utf8(&l.take_kept()?).ok()?);
        self.text.shrink_to_fit();
        Some(Shell { bare, ..self })
    }
    /// Whose it is, once the part can be looked at.
    pub fn of(self: Arc<Shell>, q: &mut Package, part: &str) -> Option<Arc<Shell>> {
        let mark = if self.mark.is_some() { return Some(self) } else { q.fingerprint(part)? };
        Some(Arc::new(Shell { mark: Some(mark), ..Arc::unwrap_or_clone(self) }))
    }
}

/// The part as it was.
#[derive(Clone, Debug)]
enum Part {
    Here(Arc<Vec<u8>>),
    /// The one of the file: it is read when it is needed. Whether some formula has no result in it.
    File { bare: bool },
}
/// The rows that are not in the part of their sheet.
#[derive(Clone, Debug)]
pub(crate) struct Moved {
    /// The part as it was, and where its rows are.
    part: Part,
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
    pub fn parts(&self) -> impl Iterator<Item = &Arc<Vec<u8>>> {
        let part = if let Part::Here(b) = &self.part { Some(b) } else { None };
        part.into_iter().chain([&self.stub])
    }
    /// Reads the part, if it is still in the file.
    fn bring(&mut self, q: &mut Package, name: &str) -> Result<(), Error> {
        if let Part::File { .. } = self.part {
            let b = q.original(name)?;
            let end = b.get(..self.rows.end).and_then(|b| memchr::memrchr(b'<', b)).filter(|z| *z >= self.rows.start);
            self.rows.end = end.ok_or_else(|| Error::Corrupt("hoja no válida".into()))?;
            let b = match std::str::from_utf8(&b[self.rows.clone()]) {
                Ok(_) => b,
                // As it was read.
                Err(_) => {
                    let s = String::from_utf8_lossy(&b[self.rows.clone()]).into_owned();
                    self.rows = 0..s.len();
                    s.into_bytes()
                }
            };
            self.part = Part::Here(Arc::new(b));
        }
        Ok(())
    }
    fn bare(&self) -> bool {
        match &self.part {
            Part::Here(b) => any_without_result(b.get(self.rows.clone()).unwrap_or_default()),
            Part::File { bare } => *bare,
        }
    }
    fn text(&self) -> Result<&str, Error> {
        let Part::Here(part) = &self.part else { return Err(Error::Corrupt("hoja no válida".into())) };
        part.get(self.rows.clone()).and_then(|b| std::str::from_utf8(b).ok()).ok_or_else(|| Error::Corrupt("hoja no válida".into()))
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
/// Longest part of a sheet that is read for the height of a row.
const LONG: usize = 8 << 20;
/// Where row `f` was before `op`: nowhere if it is one that came with it.
fn came_from(op: &Op, f: u32) -> Option<u32> {
    match op {
        Op::Shift { axis: Axis2::Rows, en, .. } if f < *en => Some(f),
        Op::Shift { axis: Axis2::Rows, en, n } if *n > 0 => f.checked_sub(*n as u32).filter(|x| x >= en),
        Op::Shift { axis: Axis2::Rows, n, .. } => Some(f.saturating_add(n.unsigned_abs() as u32)),
        Op::Rows(v) => {
            let before = v.iter().zip(0..).take_while(|(p, k)| **p + k <= f).count() as u32;
            (before == 0 || v[before as usize - 1] + before - 1 != f).then(|| f - before)
        }
        Op::Gone(v) => Some(v.iter().fold(f, |f, p| if *p <= f { f + 1 } else { f })),
        _ => Some(f),
    }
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
        if self.lift_unread(h, i, &name) {
            return Ok(true);
        }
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
        self.k[i].moved = Some(Moved { part: Part::Here(part), rows, was, stub, ops: vec![], formulas: false, count: 0 });
        Ok(true)
    }
    /// The same when it is known what is around them, and the part is the one of the file.
    fn lift_unread(&mut self, h: &Sheet, i: usize, name: &str) -> bool {
        let Some(x) = h.shell.as_ref().filter(|x| x.mark.is_some()) else { return false };
        if self.package.changes.contains_key(&key(name)) || self.package.fingerprint(name) != x.mark {
            return false;
        }
        let Ok(p) = crate::chunks::split(&x.text) else { return false };
        // The ones that were read are those of the sheet, and there are no others.
        let there = x.text.len() - p.after.len() == x.rows.start + "</sheetData>".len();
        if !there || !p.pre.is_empty() || !p.rows.is_empty() || p.after.contains("sheetData") {
            return false;
        }
        let stub = Arc::new(format!("{}<sheetData{}/>{}", p.before, p.attrs, p.after).into_bytes());
        self.package.set_shared(name, stub.clone());
        self.k[i].moved = Some(Moved { part: Part::File { bare: x.bare }, rows: x.rows.clone(), was: None, stub, ops: vec![], formulas: false, count: 0 });
        true
    }
    /// The rows of the part of a sheet are going to be needed.
    pub(crate) fn bring_rows(&mut self, i: usize) -> Result<(), Error> {
        self.k[i].moved.as_mut().map_or(Ok(()), |m| m.bring(&mut self.package, &self.parts[i]))
    }
    /// Which of these rows have no height in the part of their sheet, or are not in it.
    pub(crate) fn without_height(&mut self, i: usize, mut rows: Vec<u32>) -> Vec<u32> {
        if self.bring_rows(i).is_err() {
            return vec![];
        }
        if let Some(m) = &self.k[i].moved {
            let Ok(s) = m.text() else { return vec![] };
            rows.retain(|f| m.ops.iter().rev().try_fold(*f, |f, op| came_from(op, f)).is_none_or(|f| !says_height(s, f)));
            return rows;
        }
        // A very long one is not read again only for this: undoing would take too long.
        let part = &self.parts[i];
        let b = match self.package.changed(part) {
            Some(b) => b,
            None => match self.package.start(part, LONG + 1) {
                Some(b) if b.len() <= LONG => b.into(),
                _ => return vec![],
            },
        };
        let Ok(s) = std::str::from_utf8(&b) else { return vec![] };
        rows.retain(|f| !says_height(s, *f));
        rows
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
            let bring = std::cell::RefCell::new((&mut self.k[j], &mut self.package));
            let height = |f: u32| {
                let (k, q) = &mut *bring.borrow_mut();
                let written = k.rows.contains_key(&f);
                k.moved.as_mut().is_some_and(|m| m.ops.is_empty() && !written && m.bring(q, &self.parts[j]).is_ok() && m.text().is_ok_and(|s| says_height(s, f)))
            };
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
            if h.formulas.is_empty() || !m.bare() {
                continue;
            }
            // Which ones, only reading them would tell.
            for p in h.formulas.iter().map(|x| (x.0, x.1 as u32)).filter(|p| !h.no_value.contains(p)) {
                k.cells.add(p, VALUE);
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
        let old = std::mem::take(&mut self.cells);
        self.cells.extend(old.iter().filter_map(|(p, q)| Some((place(op, p.0, p.1)?, q))));
        if !matches!(op, Op::Shift { axis: Axis2::Columns, .. }) {
            self.rows = std::mem::take(&mut self.rows).into_iter().filter_map(|(f, x)| Some((place(op, f, 0)?.0, x))).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::tests::package;
    fn open(b: &[u8]) -> (Workbook, Editor) {
        (Workbook::from_package(&mut Package::from_bytes(b.to_vec()).unwrap(), &mut |_| {}).unwrap(), Editor::new(b.to_vec(), false).unwrap())
    }
    #[test]
    fn where_a_row_came_from() {
        let rows = |en, n| Op::Shift { axis: Axis2::Rows, en, n };
        for op in [rows(3, 2), rows(3, -2), rows(0, 1), rows(0, -4), Op::Rows(vec![0, 3, 3, 7]), Op::Gone(vec![0, 3, 4, 9]), Op::Shift { axis: Axis2::Columns, en: 1, n: 2 }] {
            let mut to: Vec<Option<u32>> = vec![None; 60];
            for f in 0..40 {
                if let Some((n, _)) = place(&op, f, 0) {
                    to[n as usize] = Some(f);
                }
            }
            for (f, was) in to.iter().enumerate().take(30) {
                assert_eq!(came_from(&op, f as u32), *was, "{op:?} {f}");
            }
        }
    }
    /// More of them than were let through at once, with formulas on both sides.
    #[test]
    fn hundreds_of_thousands_of_rows() {
        const N: u32 = 150_000;
        let row = |f: u32| format!("<row r=\"{f}\"><c r=\"A{f}\"><v>{f}</v></c>{}</row>", if f % 50_000 == 7 { format!("<c r=\"B{f}\"><f>SUM(A1:A{f})</f><v>{}</v></c>", f as u64 * (f as u64 + 1) / 2) } else { String::new() });
        let b = package(&format!("<sheetData>{}</sheetData>", (1..=N).map(row).collect::<String>()), &[], "");
        let (mut l, mut e) = open(&b);
        let before = l.clone();
        e.insert(&mut l, 0, Axis2::Rows, 10, -120_000).unwrap();
        assert!(matches!(e.k[0].moved.as_ref().unwrap().part, Part::File { .. }), "the rows are not read again");
        let h = &l.sheets[0];
        assert_eq!((h.used.0, h.formula(7, 1), l.visible(h, 10, 0)), (30_000, None, "120011".into()));
        assert_eq!((h.formula(6, 1).as_deref(), h.formulas.len()), (Some("SUM(A1:A7)"), 1));
        let deleted = l.clone();
        e.undo(&mut l, false).unwrap();
        assert!(Arc::ptr_eq(&l.sheets[0], &before.sheets[0]));
        e.insert(&mut l, 0, Axis2::Rows, 100_006, 400_000).unwrap();
        assert_eq!(l.sheets[0].formula(500_006, 1).as_deref(), Some("SUM(A1:A500007)"));
        assert!(e.insert(&mut l, 0, Axis2::Rows, 0, 600_000).is_err());
        let r = open(&e.bytes(&l).unwrap()).0;
        crate::in_place::check(&l, &r, false);
        // Undo only keeps what is not shared: many of them fit.
        for _ in 0..20 {
            e.insert(&mut l, 0, Axis2::Rows, 3, 1).unwrap();
        }
        e.forget_old_steps(l.sheets[0].weight() + (60 << 20));
        for _ in 0..20 {
            e.undo(&mut l, false).unwrap();
        }
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, true).unwrap();
        e.undo(&mut l, false).unwrap();
        assert!(Arc::ptr_eq(&l.sheets[0], &before.sheets[0]));
        e.insert(&mut l, 0, Axis2::Rows, 10, -120_000).unwrap();
        crate::in_place::check(&l, &deleted, false);
    }
    /// Whatever is around the rows, the sheet that is written is the one that is seen.
    #[test]
    fn strange_parts() {
        let rows = "<row r=\"1\"><c r=\"A1\"><v>1</v></c></row><row r=\"3\"><c r=\"A3\" t=\"inlineStr\"><is><t>x</t></is></c></row>";
        for (s, quick) in [
            (format!("<!-- <sheetData> --><sheetData>{rows}</sheetData><mergeCells count=\"1\"><mergeCell ref=\"A3:B4\"/></mergeCells>"), true),
            (format!("<sheetData a='1' >{rows}</sheetData ><!-- end -->"), true),
            (format!("<sheetData>{rows}</sheetData><sheetData><row r=\"9\"/></sheetData>"), false),
            (format!("<sheetData>{rows}</sheetData><!-- sheetData -->"), false),
            (format!("<x><sheetData>{rows}</sheetData></x><sheetData/>"), false),
            (format!("<x>{}</x><sheetData>{rows}</sheetData>", "y".repeat(200_000)), false),
        ] {
            let (mut l, mut e) = open(&package(&s, &[], ""));
            let done = e.insert(&mut l, 0, Axis2::Rows, 1, 2);
            let unread = e.k[0].moved.as_ref().is_some_and(|m| matches!(m.part, Part::File { .. }));
            assert_eq!(unread, quick, "{}", &s[..s.len().min(300)]);
            if done.is_ok() {
                crate::in_place::check(&l, &open(&e.bytes(&l).unwrap()).0, false);
            }
        }
    }
    /// A text that is not well written in the file is saved as it is seen.
    #[test]
    fn broken_letters() {
        let b = package("<sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>QQQQ</t></is></c></row></sheetData>", &[], "");
        let mut q = Package::from_bytes(b).unwrap();
        let mut part = q.part("xl/worksheets/h.xml").unwrap();
        let i = memchr::memmem::find(&part, b"QQQQ").unwrap();
        part[i] = 0xFF;
        q.set("xl/worksheets/h.xml", part);
        let (mut l, mut e) = open(&q.write().unwrap());
        let seen = l.visible(&l.sheets[0], 0, 0);
        e.insert(&mut l, 0, Axis2::Rows, 0, 1).unwrap();
        let r = open(&e.bytes(&l).unwrap()).0;
        assert_eq!((l.visible(&l.sheets[0], 1, 0), r.visible(&r.sheets[0], 1, 0)), (seen.clone(), seen));
    }
}
