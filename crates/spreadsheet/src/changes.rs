//! Tracked changes: who changed what and when, to be seen, accepted or rejected.
//!
//! Every place that is kept follows its cells. A line (a row, a column or a sheet) is either one
//! there is now or one that a deletion took, counted from the first it took: putting back what was
//! deleted gives each thing its place, in whatever order the changes are decided. The cells that
//! went with a deletion, or that a move covered, are kept apart, and are what a cell is there. The
//! same goes for formulas that lost something they read: what they read is kept as lines too.
mod back;
mod follow;
mod part;
mod ranges;
mod record;
mod refs;
mod resolve;
mod standard;
#[cfg(test)]
mod cost_tests;
#[cfg(test)]
mod limits_tests;
#[cfg(test)]
mod ranges_tests;
#[cfg(test)]
mod tests;

use crate::edit::{Content, Fills};
use crate::eval::Value;
use crate::{Range, Sheet, Workbook};
pub(crate) use part::{any, before_ods, for_ods, is_notice, load, remove, save};
pub use part::{LEFT_OUT, UNREADABLE};
pub(crate) use ranges::Area;
pub(crate) use record::Grown;
pub use resolve::Decided;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Changes and cells taken by them that a workbook can keep.
pub const MAX_CHANGES: usize = 1_000_000;
/// Bytes of all the texts and formulas they keep.
pub const MAX_TEXTS: usize = 64 << 20;
/// Different authors.
pub const MAX_AUTHORS: usize = 1_000;
pub(crate) const FULL: &str = "Hay demasiados cambios registrados: acepta o rechaza algunos, o deja de registrarlos";
pub(crate) const NOT_NOW: &str = "Esto no se puede hacer mientras se registran los cambios: deja antes de registrarlos";
/// Characters of what is said of a change.
const MAX_NOTE: usize = 4_000;
/// Cells of all the arrays that the changes found or took, and those of one of them.
const MAX_FILLED: u64 = 1 << 22;
const MAX_ARRAY: u64 = 1 << 20;
/// Pieces of places and of formulas that they keep.
const MAX_PIECES: usize = 4 * MAX_CHANGES;
/// What blocks a move that can no longer be undone.
pub(crate) const NEVER: u32 = u32::MAX;

/// A row, a column or a sheet: one of now or, with `gone`, one that deletion took.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Line {
    pub gone: u32,
    pub n: u32,
}
impl Line {
    pub const fn at(n: u32) -> Line {
        Line { gone: 0, n }
    }
}
/// The place of a cell. With `under`, that move covered it, and its row and its column count from
/// the first ones of where the cells were moved to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Spot {
    pub sheet: Line,
    pub row: Line,
    pub col: Line,
    pub under: u32,
}
impl Spot {
    pub const fn new(sheet: usize, row: u32, col: u32) -> Spot {
        Spot { sheet: Line::at(sheet as u32), row: Line::at(row), col: Line::at(col), under: 0 }
    }
    /// Sheet, row and column, if the cell is there now.
    pub fn now(&self) -> Option<(usize, u32, u32)> {
        (self.under == 0 && self.sheet.gone == 0 && self.row.gone == 0 && self.col.gone == 0).then_some((self.sheet.n as usize, self.row.n, self.col.n))
    }
}
/// Several lines in a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub line: Line,
    pub n: u32,
}
/// Some cells that go together. In more than one piece, something came in between.
#[derive(Clone, PartialEq, Debug)]
pub struct Rect {
    pub sheet: Line,
    pub rows: Vec<Span>,
    pub cols: Vec<Span>,
    /// Later moves that took or covered a part.
    pub blocked: Vec<u32>,
}
impl Rect {
    pub fn new(sheet: usize, r: Range) -> Rect {
        Rect { sheet: Line::at(sheet as u32), rows: vec![Span { line: Line::at(r.f0), n: r.f1 - r.f0 + 1 }], cols: vec![Span { line: Line::at(r.c0), n: r.c1 - r.c0 + 1 }], blocked: vec![] }
    }
    /// From the first to the last cell there is now.
    pub fn now(&self) -> Option<(usize, Range)> {
        let (f0, f1) = ends(&self.rows)?;
        let (c0, c1) = ends(&self.cols)?;
        (self.sheet.gone == 0).then_some((self.sheet.n as usize, Range { f0, f1, c0, c1 }))
    }
    /// The same, if it is in one piece.
    pub(crate) fn whole(&self) -> Option<(usize, Range)> {
        (self.rows.len() == 1 && self.cols.len() == 1).then(|| self.now()).flatten()
    }
}
/// First and last of the lines there are now.
pub fn ends(v: &[Span]) -> Option<(u32, u32)> {
    // A broken file may have them in any order.
    let v = v.iter().filter(|s| s.line.gone == 0 && s.n > 0).map(|s| (s.line.n, s.line.n.saturating_add(s.n - 1)));
    v.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}
/// What a cell had.
#[derive(Clone, PartialEq, Debug)]
pub struct Was {
    /// With a formula, its result.
    pub value: Value,
    pub(crate) shared: Option<u64>,
    /// In English and without the equals sign.
    pub formula: Option<Box<str>>,
    pub(crate) array: Fills,
    pub(crate) style: u16,
}
impl Was {
    pub(crate) fn empty() -> Was {
        Was { value: Value::Empty, shared: None, formula: None, array: Fills::One, style: 0 }
    }
    /// What a cell of `h` has. `None` if it is a result of the array of another one.
    pub(crate) fn of(l: &Workbook, h: &Sheet, f: u32, c: u32) -> Option<Was> {
        let Some(x) = h.cell(f, c) else { return Some(Was { style: h.style(f, c), ..Was::empty() }) };
        let mut array = Fills::One;
        if let Some(a) = h.array(f, c) {
            if a.anchor() != (f, c) {
                return None;
            }
            array = if a.is_dynamic() { Fills::Dynamic } else { Fills::Fixed(a.range.f1 - a.range.f0 + 1, a.range.c1 - a.range.c0 + 1) };
        }
        // Without a result, what the cell has is the text of the formula.
        let value = if x.formula && h.no_value.contains(&(f, c)) { Value::Empty } else { crate::eval::cell_value(l, h, f, c) };
        Some(Was { value, shared: (x.kind == crate::Kind::SharedStr && !x.formula).then_some(x.datum), formula: if x.formula { h.formula(f, c).map(Into::into) } else { None }, array, style: x.style })
    }
    /// The same for what a deletion or a move takes: of a result of an array, only its format.
    pub(crate) fn taken(l: &Workbook, h: &Sheet, f: u32, c: u32) -> Was {
        Self::of(l, h, f, c).unwrap_or_else(|| Was { style: h.style(f, c), array: Fills::Same, ..Was::empty() })
    }
    pub(crate) fn is_covered(&self) -> bool {
        self.array == Fills::Same
    }
    pub(crate) fn content(&self) -> Content {
        match &self.formula {
            Some(t) => Content { formula: Some(t.to_string()), array: self.array, ..Content::empty() },
            None => Content { shared: self.shared, ..Content::from_value(self.value.clone()) },
        }
    }
    /// As it is typed or seen. Empty if there was nothing.
    pub fn said(&self, l: &Workbook) -> String {
        /// Nobody reads more in a line.
        const LONG: usize = 1_000;
        let t = match (&self.formula, &self.value) {
            (Some(f), _) if f.len() > LONG => "=…".into(),
            (Some(f), _) => format!("={}", l.books.local(f)),
            (None, Value::Num(n)) => l.styles.format(self.style).number(*n, l.f1904).text,
            (None, Value::Txt(t)) => t.clone(),
            (None, Value::Log(b)) => crate::logical(*b).into(),
            (None, Value::Error(e)) => crate::functions::error_local(*e as usize).into(),
            (None, _) => String::new(),
        };
        if t.len() > LONG { t.chars().take(LONG).chain(['…']).collect() } else { t }
    }
    pub fn is_empty(&self) -> bool {
        self.value == Value::Empty && self.formula.is_none()
    }
    /// The same for whoever looks at the cell.
    pub(crate) fn same(&self, x: &Was) -> bool {
        self.formula == x.formula && (self.formula.is_some() && self.array == x.array || self.formula.is_none() && self.value == x.value)
    }
    /// Cells that its array takes: more than there can be, if they are too many for one.
    fn filled(&self) -> u64 {
        match self.array {
            Fills::Fixed(r, c) => Some(r as u64 * c as u64).filter(|n| *n <= MAX_ARRAY).unwrap_or(MAX_FILLED + 1),
            _ => 0,
        }
    }
    fn weight(&self) -> usize {
        (if let Value::Txt(t) = &self.value { t.len() } else { 0 }) + self.formula.as_ref().map_or(0, |t| t.len())
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Axis {
    Rows,
    Columns,
    Sheets,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Deletion {
    pub axis: Axis,
    pub sheet: Line,
    /// The line that follows what was deleted.
    pub at: Line,
    /// Several can be at the same line: which of them went first in the sheet.
    pub(crate) tie: u32,
    pub n: u32,
    /// Of a sheet.
    pub name: Option<Arc<str>>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Moved {
    pub from: Rect,
    pub to: Rect,
}
#[derive(Clone, PartialEq, Debug)]
pub enum What {
    /// The content of a cell: what it had before and, if the change gave it another format, which.
    Cell { at: Spot, was: Was, dress: Option<u16> },
    Insert { axis: Axis, sheet: Line, spans: Vec<Span> },
    Delete(Deletion),
    Move(Box<Moved>),
    /// Some program noted that another change was rejected.
    Rejection,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Pending,
    Accepted,
    Rejected,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Change {
    /// Its number: later ones have higher ones.
    pub id: u32,
    pub author: u16,
    /// ISO date, as the file has it: with no zone, local time.
    pub date: Arc<str>,
    pub note: Option<Arc<str>>,
    /// Only files of other programs have changes already decided: here they are forgotten.
    pub state: State,
    /// The one that this one rejects.
    pub rejects: u32,
    pub what: What,
}
/// A cell that a deletion or a move took.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Ghost {
    pub at: Spot,
    pub was: Was,
}
/// How a deleted row or column looked: its height or width and the format of all of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Look {
    pub axis: Axis,
    pub sheet: Line,
    pub line: Line,
    pub size: Option<f32>,
    /// That of a hidden row before it was hidden.
    pub shown: Option<f32>,
    /// The height was given by the user.
    pub fixed: bool,
    pub style: Option<u16>,
}
/// Merged cells that a deletion or a move took, or a part of them.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Union {
    pub rect: Rect,
    pub under: u32,
    /// None of its cells stayed.
    pub alone: bool,
}
/// Whose formula it is.
#[derive(Clone, PartialEq, Eq, Debug, Hash)]
pub(crate) enum Home {
    Cell(Spot),
    /// What that change found.
    Was(u32),
    /// A defined name, and the sheet it is of.
    Name(Arc<str>, Option<Line>),
}
/// A formula that lost something it read.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Kept {
    pub home: Home,
    /// What it says now: if it says anything else, somebody has changed it.
    pub now: Box<str>,
    pub pieces: Vec<refs::Piece>,
}
#[derive(Clone, Debug)]
pub struct Track {
    pub(crate) recording: bool,
    pub(crate) authors: Arc<Vec<Arc<str>>>,
    pub(crate) list: Vec<Arc<Change>>,
    pub(crate) ghosts: Arc<Vec<Ghost>>,
    pub(crate) looks: Arc<Vec<Look>>,
    pub(crate) merged: Arc<Vec<Union>>,
    pub(crate) kept: Arc<Vec<Kept>>,
    pub(crate) areas: Arc<Vec<ranges::Area>>,
    /// Only while some are rejected: sheets and rows that had taken the place of the titles of a filter, and
    /// may have to be hidden again once their cells have what they had.
    pub(crate) shown: Vec<(Line, Line)>,
    pub(crate) next: u32,
    /// The names of the sheets the places are of.
    pub(crate) names: Arc<Vec<String>>,
    /// Attributes of the password that protects them, as the file has them.
    pub(crate) key: Option<Arc<str>>,
    pub(crate) texts: usize,
    /// Cells of the arrays they keep, and pieces of places and of formulas.
    filled: u64,
    pieces: usize,
    /// Another number after anything but adding changes at the end.
    generation: u64,
}
static GENERATION: AtomicU64 = AtomicU64::new(1);

/// Whether a workbook, as it is saved, has any or records them.
pub fn in_file(b: &[u8]) -> bool {
    // Their part has that name, and it can be seen without opening it.
    let may = memchr::memmem::find_iter(b, b"ustom").any(|k| b.get(k + 5..k + 13).is_some_and(|n| n.eq_ignore_ascii_case(b"xml/item")));
    may && ooxml::Package::from_bytes(b.to_vec()).is_ok_and(|mut q| part::any(&mut q))
}

/// The texts with letters of several formats that the changes keep, among those of the workbook read again.
pub(crate) fn rebind(l: &mut Workbook, from: &Arc<crate::SharedStrings>) {
    let Some(t) = &mut l.changes else { return };
    let rich = |w: &Was| w.shared.is_some();
    let some = t.ghosts.iter().any(|g| rich(&g.was)) || t.list.iter().any(|c| matches!(&c.what, What::Cell { was, .. } if rich(was)));
    if !some || from.is_plain() || Arc::ptr_eq(from, &l.texts) {
        return;
    }
    let mut known: HashMap<u64, Option<u64>> = HashMap::new();
    let mut now = |w: &Was| {
        let (Value::Txt(x), Some(d)) = (&w.value, w.shared) else { return None };
        *known.entry(d).or_insert_with(|| {
            let v = from.runs(d, x, false)?;
            // Most of the times they are where they were.
            if l.texts.runs(d, x, false).is_some_and(|w| w.len() == v.len() && w.iter().zip(&*v).all(|(a, b)| a.begin == b.begin && (Arc::ptr_eq(&a.font, &b.font) || a.font.looks_like(&b.font)))) {
                return Some(d);
            }
            Arc::make_mut(&mut l.texts).add(x, v.into_owned())
        })
    };
    let t = Arc::make_mut(t);
    for c in &mut t.list {
        if matches!(&c.what, What::Cell { was, .. } if rich(was)) {
            if let What::Cell { was, .. } = &mut Arc::make_mut(c).what {
                was.shared = now(was);
            }
        }
    }
    if t.ghosts.iter().any(|g| rich(&g.was)) {
        Arc::make_mut(&mut t.ghosts).iter_mut().filter(|g| rich(&g.was)).for_each(|g| g.was.shared = now(&g.was));
    }
}
/// Whether the workbook read again has fewer than the one that was saved.
pub(crate) fn is_lost(l: &Workbook, again: &Workbook) -> bool {
    let of = |l: &Workbook| l.changes.as_ref().filter(|t| !t.is_idle()).map(|t| (t.list.len(), t.items()));
    of(l) != of(again)
}

impl Track {
    /// One that cannot be read again, for the tests of whoever saves: there should be no other way to have it.
    #[doc(hidden)]
    pub fn spoil(l: &mut Workbook, with_key: bool) {
        if let Some(t) = l.changes.as_mut().map(Arc::make_mut) {
            t.next = 0;
            t.key = with_key.then(|| "key".into());
        }
    }
    pub(crate) fn new(l: &Workbook) -> Track {
        let mut t = Track { recording: false, authors: Default::default(), list: vec![], ghosts: Default::default(), looks: Default::default(), merged: Default::default(), kept: Default::default(), areas: Default::default(), shown: vec![], next: 1, names: Arc::new(l.sheets.iter().map(|h| h.name.clone()).collect()), key: None, texts: 0, filled: 0, pieces: 0, generation: 0 };
        t.touched();
        t
    }
    pub fn recording(&self) -> bool {
        self.recording
    }
    pub fn list(&self) -> &[Arc<Change>] {
        &self.list
    }
    pub fn author(&self, c: &Change) -> &str {
        self.authors.get(c.author as usize).map_or("", |a| a)
    }
    /// It is another number when anything but the end of the list may have changed.
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn get(&self, id: u32) -> Option<&Arc<Change>> {
        self.place(id).map(|k| &self.list[k])
    }
    fn place(&self, id: u32) -> Option<usize> {
        self.list.binary_search_by_key(&id, |c| c.id).ok()
    }
    pub fn pending(&self) -> usize {
        self.list.iter().filter(|c| c.state == State::Pending && !matches!(c.what, What::Rejection)).count()
    }
    /// Nothing to keep.
    pub(crate) fn is_idle(&self) -> bool {
        !self.recording && self.list.is_empty() && self.key.is_none()
    }
    fn touched(&mut self) {
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
    }
    fn items(&self) -> usize {
        self.list.len() + self.ghosts.len() + self.looks.len() + self.merged.len() + self.kept.len()
    }
    /// Bytes, more or less. The changes themselves are shared with the steps to undo.
    pub(crate) fn weight(&self) -> usize {
        self.items() * 16 + self.texts
    }
    fn room(&self, more: usize) -> Result<(), String> {
        if self.items() + more > MAX_CHANGES || self.texts > MAX_TEXTS || self.filled > MAX_FILLED || self.pieces > MAX_PIECES || self.next > NEVER / 2 { Err(FULL.into()) } else { Ok(()) }
    }
    pub(crate) fn author_id(&mut self, name: &str) -> Result<u16, String> {
        if let Some(k) = self.authors.iter().position(|a| **a == *name) {
            return Ok(k as u16);
        }
        if self.authors.len() >= MAX_AUTHORS {
            return Err(FULL.into());
        }
        Arc::make_mut(&mut self.authors).push(name.into());
        Ok(self.authors.len() as u16 - 1)
    }
    /// What some changes left in their cells: what the next one found or, after the last one, what
    /// there is. The list is gone over once for all of them.
    pub fn left(&self, l: &Workbook, which: &[usize]) -> Vec<Option<Was>> {
        let at = |k: usize| match &self.list.get(k)?.what {
            What::Cell { at, .. } => Some(at),
            _ => None,
        };
        // Those of each cell that still wait for the next one.
        let mut wait: HashMap<&Spot, Vec<usize>> = HashMap::new();
        which.iter().enumerate().for_each(|(n, k)| at(*k).into_iter().for_each(|p| wait.entry(p).or_default().push(n)));
        let mut o = vec![None; which.len()];
        for (k, c) in self.list.iter().enumerate().skip(which.iter().min().map_or(self.list.len(), |k| k + 1)) {
            if wait.is_empty() {
                break;
            }
            let What::Cell { at, was, .. } = &c.what else { continue };
            if let Some(v) = wait.get_mut(at) {
                v.retain(|n| {
                    let found = which[*n] < k;
                    if found {
                        o[*n] = Some(was.clone());
                    }
                    !found
                });
                if v.is_empty() {
                    wait.remove(at);
                }
            }
        }
        for (at, v) in wait {
            let now = match at.now() {
                Some((i, f, c)) => l.sheets.get(i).and_then(|h| Was::of(l, h, f, c)),
                None => Some(self.ghosts.iter().find(|g| g.at == *at).map_or(Was::empty(), |g| g.was.clone())),
            };
            v.into_iter().for_each(|n| o[n] = now.clone());
        }
        o
    }
}

/// Lines and frames of changes drawn at once in a piece of a sheet, at most: the last ones.
const MAX_DRAWN: usize = 2000;
/// Pieces of a sheet that are seen at once: with frozen rows and columns, four.
const PIECES: usize = 4;
type Piece = (u32, Range, Vec<(Range, u32)>);
/// Where the pending changes are seen, made again only when it has to be.
#[derive(Default)]
pub struct Marks {
    seen: (u64, usize),
    /// Last change of each cell, by its place in the list.
    pub cells: HashMap<(u32, u32, u32), u32>,
    /// Inserted lines, deletions and moves: the sheet, where it is seen and its place in the list.
    pub others: Vec<(u32, Range, u32)>,
    /// Those of `others` to draw in the pieces of a sheet that were seen last.
    pieces: Vec<Piece>,
}
impl Marks {
    /// The lines and moves to draw in a piece of a sheet. Of those that are seen at the same place,
    /// however many, only the last one.
    pub fn drawn(&mut self, t: &Track, i: u32, vis: &Range) -> &[(Range, u32)] {
        let at = self.pieces.iter().position(|p| p.0 == i && p.1 == *vis).unwrap_or_else(|| {
            let mut seen = std::collections::HashSet::new();
            let near = |r: &Range| r.f0 <= vis.f1 && r.f1 >= vis.f0 && r.c0 <= vis.c1 && r.c1 >= vis.c0;
            let mut v: Vec<(Range, u32)> = self.others.iter().rev().filter(|m| m.0 == i && near(&m.1)).filter(|(_, r, k)| {
                let kind = match t.list.get(*k as usize).map(|c| &c.what) {
                    Some(What::Delete(d)) => 1 + (d.axis == Axis::Rows) as u8,
                    Some(What::Insert { .. }) => 3,
                    _ => 0,
                };
                seen.insert((kind, r.f0, r.c0, r.f1, r.c1))
            }).take(MAX_DRAWN).map(|m| (m.1, m.2)).collect();
            v.reverse();
            if self.pieces.len() >= PIECES {
                self.pieces.remove(0);
            }
            self.pieces.push((i, *vis, v));
            self.pieces.len() - 1
        });
        &self.pieces[at].2
    }
    pub fn update(&mut self, t: &Track) {
        if self.seen.0 != t.generation || self.seen.1 > t.list.len() {
            *self = Marks::default();
        }
        for (k, c) in t.list.iter().enumerate().skip(self.seen.1).filter(|x| x.1.state == State::Pending) {
            match &c.what {
                What::Cell { at, .. } => {
                    if let Some((i, f, c)) = at.now() {
                        self.cells.insert((i as u32, f, c), k as u32);
                    }
                }
                What::Rejection => {}
                What::Insert { axis, sheet, spans } if *axis != Axis::Sheets => {
                    self.others.extend(spans.iter().filter(|s| sheet.gone == 0 && s.line.gone == 0 && s.n > 0).map(|s| (sheet.n, whole_lines(*axis, s.line.n, s.line.n + s.n - 1), k as u32)));
                }
                What::Insert { .. } => {}
                What::Delete(d) if d.axis == Axis::Sheets => {}
                x => self.others.extend(x.shown().map(|(i, r)| (i as u32, r, k as u32))),
            }
        }
        if self.seen != (t.generation, t.list.len()) {
            self.pieces.clear();
        }
        self.seen = (t.generation, t.list.len());
    }
}
/// All the cells of some rows or columns.
pub(crate) fn whole_lines(axis: Axis, a: u32, b: u32) -> Range {
    if axis == Axis::Rows { Range { f0: a, f1: b.min(crate::MAX_ROWS - 1), c0: 0, c1: crate::MAX_COLS - 1 } } else { Range { f0: 0, f1: crate::MAX_ROWS - 1, c0: a, c1: b.min(crate::MAX_COLS - 1) } }
}
/// The day it was some days ago, as the dates of the changes begin.
pub fn day(ago: i64) -> String {
    date_of(ago).chars().take(10).collect()
}
/// The time here, as the files have it.
pub(crate) fn now() -> String {
    date_of(0)
}
fn date_of(days_ago: i64) -> String {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64 - days_ago * 86400;
    let s = s + ooxml::local_utc_offset(s);
    let (d, r) = (s.div_euclid(86400), s.rem_euclid(86400));
    // From days since 1970 to a date (Howard Hinnant's algorithm).
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{month:02}-{:02}T{:02}:{:02}:{:02}", yoe + era * 400 + (month <= 2) as i64, doy - (153 * mp + 2) / 5 + 1, r / 3600, r % 3600 / 60, r % 60)
}
