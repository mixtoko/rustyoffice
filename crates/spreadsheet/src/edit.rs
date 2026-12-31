//! Editor of an open workbook: each change is applied to the model and recorded to be saved.
use ooxml::light_sort::LightSort as _;
use crate::stylize::{Restyle, Sheets};
use crate::eval::Value;
use crate::recalc::{complete_with, runs::Were, Snapshot, Graph, PendingGraph, Pos};
use crate::dump::{self, Changes, CONTENT, STYLE, VALUE};
use crate::{csv, input, functions, Cell, Error, Row, Formula, Sheet, Workbook, Range, Kind, MAX_COLS, MAX_ROWS};
use crate::bulk::area;
use crate::changes::Grown;
use ooxml::Package;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

/// What a cell holds, without its format.
#[derive(Clone, Debug, PartialEq)]
pub struct Content {
    pub value: Value,
    /// Shared string, which may have letters in several formats; with an error, the picture of the cell.
    pub(crate) shared: Option<u64>,
    /// In English and without the equals sign.
    pub formula: Option<String>,
    /// The cells the formula takes.
    pub(crate) array: Fills,
    /// It is a value of the array that starts in another cell.
    pub(crate) covered: bool,
}
/// The cells a formula that is being written takes.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum Fills {
    #[default]
    One,
    /// As many as its result has.
    Dynamic,
    /// Always those rows and columns.
    Fixed(u32, u32),
    /// The same as before: only its references have changed.
    Same,
}
impl Content {
    pub fn empty() -> Content {
        Content { value: Value::Empty, shared: None, formula: None, array: Fills::One, covered: false }
    }
    pub fn from_value(v: Value) -> Content {
        Content { value: v.finite(), ..Content::empty() }
    }
    /// The formula a cell already had, with other references.
    pub(crate) fn rewritten(formula: String) -> Content {
        Content { formula: Some(formula), array: Fills::Same, ..Content::empty() }
    }
}

pub(crate) struct State {
    workbook: Workbook,
    parts: Vec<String>,
    package: ooxml::Changes,
    k: Vec<Changes>,
    styles: Option<Sheets>,
    late: crate::calculation::Late,
    /// The cells of a workbook made from a CSV were not in its part yet.
    fresh: bool,
    unselected: bool,
}
impl State {
    /// Bytes that `o`, the next one kept, does not have.
    fn weight_without(&self, o: Option<&State>) -> usize {
        let sheet = |(i, h): (usize, &Arc<Sheet>)| match o.and_then(|o| o.workbook.sheets.get(i)) {
            Some(x) if Arc::ptr_eq(x, h) => 0,
            Some(x) => h.weight_without(x),
            None => h.weight(),
        };
        let sheets: usize = self.workbook.sheets.iter().enumerate().map(sheet).sum();
        // What is noted of each cell written since the file was opened.
        let noted: usize = self.k.iter().map(|k| k.cells.weight() + k.rows.len() * 24 + k.cols.len() * 24).sum();
        // The changes that were recorded: their list is another one after each step.
        let theirs = o.and_then(|o| o.workbook.changes.as_ref());
        let track = self.workbook.changes.as_ref().filter(|t| !theirs.is_some_and(|x| Arc::ptr_eq(x, t))).map_or(0, |t| t.weight());
        sheets + noted + track + o.map_or(0, |o| self.parts_without(o)) + 1000
    }
    /// The same of the parts of the file alone: each saving writes those of the sheets that changed.
    fn parts_without(&self, o: &State) -> usize {
        let theirs = o.parts_kept();
        self.parts_kept().iter().filter(|(p, _)| !theirs.contains_key(*p)).map(|x| x.1).sum()
    }
    /// The parts it keeps, each once, and their size.
    pub(crate) fn parts_kept(&self) -> HashMap<*const Vec<u8>, usize> {
        let lifted = self.k.iter().filter_map(|k| k.moved.as_ref()).flat_map(|m| m.parts());
        self.package.values().filter_map(|x| x.1.as_ref()).chain(lifted).map(|b| (Arc::as_ptr(b), b.len())).collect()
    }
}
/// The last state that is kept whole in a step made of several.
pub(crate) fn last_whole(w: &What) -> Option<&State> {
    match w {
        What::All(e) => Some(e),
        What::Several(v) => v.iter().rev().find_map(|p| last_whole(&p.what)),
        _ => None,
    }
}
/// The size of a row or a column without one of its own.
pub(crate) const USUAL: f32 = f32::NAN;
/// A row, its height, and whether it was going to be written; `None`: it is as its part says.
type Tall = (u32, f32, Option<bool>);
/// See [`Editor::write_apart`].
struct Apart {
    i: usize,
    name: String,
    /// What the package had of its part.
    was: Option<(String, Option<Arc<Vec<u8>>>)>,
    rows: Option<ooxml::Packer>,
}
impl Apart {
    /// The part, with the rows in the place that `shell` has for them.
    fn whole(&mut self, shell: &[u8]) -> Option<Result<ooxml::Packed, ooxml::Error>> {
        let at = dump::rows_at(shell)?;
        let rows = self.rows.take()?;
        let mut o = ooxml::Packer::default();
        Some(o.push(&shell[..at]).and_then(|()| o.append(rows)).and_then(|()| o.push(&shell[at..])).and_then(|()| o.finish(&self.name)))
    }
}
pub(crate) enum What {
    Cells(Vec<Snapshot>),
    All(Box<State>),
    /// Cells, and the tables of a sheet as they were: those that grew as they were typed in.
    Tables(Vec<Snapshot>, usize, Vec<crate::Table>),
    /// The same on several sheets, in the order it was done.
    Several(Vec<Step>),
    /// Widths of columns of a sheet that followed from another change; [`USUAL`] for none of its own.
    Widths(usize, Vec<(u32, u32, f32)>),
    /// The same with the heights of rows.
    Heights(usize, Vec<Tall>),
    /// The results of long columns of formulas that another change made different.
    Results(Vec<Were>),
}
pub(crate) type Memo = HashMap<(u16, String), u16>;
type Restyler<'a> = &'a mut dyn FnMut(&mut Editor, &mut Workbook, u16, u32, u32) -> R<u16>;

pub(crate) struct Step {
    before: u64,
    after: u64,
    pub(crate) what: What,
    /// Sheet and cells to show.
    pub(crate) focus: (usize, Range),
    pub(crate) weight: usize,
    /// The recorded changes it added.
    grown: Option<Grown>,
    pub(crate) moved: Vec<crate::watch::Moved>,
    /// Of a whole change, which only has how it all was: the cells it wrote or gave a format to.
    wrote: Wrote,
}
/// Rows from the first to the last one, by sheet and column.
type Wrote = HashMap<(usize, u32), (u32, u32)>;
fn note_written(o: &mut Wrote, v: &[Snapshot]) {
    for (i, f, c) in v.iter().map(|x| x.pos) {
        let r = o.entry((i, c)).or_insert((f, f));
        *r = (r.0.min(f), r.1.max(f));
    }
}

impl Step {
    fn take_moved(self, o: &mut Vec<crate::watch::Moved>) {
        if let What::Several(v) = self.what {
            v.into_iter().for_each(|p| p.take_moved(o));
        }
        o.extend(self.moved);
    }
}

#[cfg(test)]
thread_local! {
    /// Times all the formats, or one of them, were written.
    pub(crate) static STYLES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// No sheet is written apart, as those that are not big.
    pub(crate) static TOGETHER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub struct Editor {
    pub(crate) package: Package,
    pub(crate) csv: Option<csv::Origin>,
    /// The CSV it was before being edited as a workbook.
    from_csv: Option<csv::Origin>,
    /// Every cell is new: none is in its part yet.
    fresh: bool,
    fresh_part: String,
    /// Parts of the workbook made from a CSV.
    plain_parts: usize,
    pub(crate) parts: Vec<String>,
    pub(crate) workbook_part: String,
    pub(crate) k: Vec<Changes>,
    /// Some part may not say, as the workbook does, which sheet is in front.
    pub(crate) unselected: bool,
    styles: Option<Sheets>,
    pub(crate) graph: Option<Graph>,
    /// To compare both ways of doing the same.
    #[cfg(test)]
    pub(crate) one_by_one: bool,
    /// The graph being built in another thread since the workbook was read.
    pending_graph: Option<PendingGraph>,
    pub(crate) done: Vec<Step>,
    pub(crate) undone: Vec<Step>,
    /// Whole changes being made, one inside another.
    pub(crate) within: usize,
    /// What the one that is being made has written so far.
    wrote: Wrote,
    id: u64,
    next: u64,
    saved: u64,
    /// Excel has to be asked to compute on opening.
    pub(crate) compute: bool,
    /// How many times a drawing has been changed.
    pub(crate) drawn: u64,
    /// Cells are being moved with what hangs from them: the header of a table goes too.
    pub(crate) moving: bool,
    /// The results of the multiple operations are being computed.
    pub(crate) in_tables: bool,
    /// Formulas that read tables that have other cells now, to be computed with the change being made.
    pub(crate) resized: Vec<Pos>,
    /// How the results of long columns were before the change being made, if it wants them apart.
    were: Option<Vec<Were>>,
    /// Some table may differ from its part.
    pub(crate) tables_dirty: bool,
    /// Some link to another workbook may differ from its part.
    pub(crate) books_dirty: bool,
    /// Tables some columns are being inserted into or deleted from, as they will be.
    pub(crate) cut: Vec<crate::Table>,
    /// The header of a table is being written: its columns are renamed.
    pub(crate) renaming: bool,
    /// Texts with several formats of the cells whose whole format is being changed.
    pub(crate) restyled: crate::rich::Restyled,
    /// Steps that will be a single one are being made: none can be forgotten.
    pub(crate) gathering: bool,
    /// While the same is done on several sheets: what moved in each of them.
    pub(crate) in_group: Option<Vec<(usize, crate::structure::Op)>>,
    /// The cells somebody follows, and what has moved cells since the last step (see `watch`).
    pub(crate) watching: Vec<crate::watch::Watched>,
    pub(crate) moved: Vec<crate::watch::Moved>,
    pub(crate) serial: u64,
    /// Changes, undone ones included, that may have moved cells to another place.
    moves: u64,
    /// In a workbook computed by hand, what is waiting; and it has been asked for.
    pub(crate) late: crate::calculation::Late,
    /// Every formula has been computed since it was opened, in a workbook computed by hand: the file
    /// may have the results of before.
    pub(crate) computed: bool,
    /// Which charts may no longer say what their cells do.
    pub(crate) stale: crate::chart_caches::Stale,
    pub(crate) computing: bool,
    /// What is seen of the shapes with equations by who does not know them.
    pub(crate) equations: crate::equations::Made,
    /// The same with the live pictures of cells; whether there is any, and those that have just lost their cells.
    pub(crate) shots: crate::cameras::Made,
    pub(crate) cameras: bool,
    pub(crate) lost_cameras: Vec<(String, Vec<((usize, usize), String)>)>,
    /// Parts of the sheets whose cells have to be read again: the workbook does not have them as
    /// they are in the package.
    pub(crate) unknown: std::collections::BTreeSet<String>,
    /// The charts as they were read the last time.
    pub(crate) charts: crate::reader::Charts,
    /// Part of a sheet, and that of another just made with the same cells.
    pub(crate) copied: Option<(String, String)>,
    /// Some conditional format or validation did not go with its cells, for being in too many
    /// pieces. Whoever tells it takes it away.
    pub rules_left: bool,
    /// Who makes the changes that are recorded.
    pub(crate) author: Arc<str>,
    /// What is done is not recorded.
    pub(crate) untracked: bool,
    /// Changes there were before those that the step being made adds.
    pub(crate) grown: Option<usize>,
}

/// The cells that no longer have what they had.
fn different(l: &Workbook, before: &[Snapshot]) -> Vec<Pos> {
    if !l.calculation.manual {
        return vec![];
    }
    let data = |c: &Option<Cell>| c.map(|c| (c.kind, c.datum));
    before.iter().filter(|f| data(&f.cell) != data(&l.sheets[f.pos.0].snapshot(f.pos).cell) || f.formula.as_ref() != l.sheets[f.pos.0].formula_at(f.pos.1, f.pos.2)).map(|f| f.pos).collect()
}

/// Maximum memory for undo.
pub(crate) const MAX_WEIGHT: usize = 256 << 20;
pub const MAX_CELLS: u64 = MAX_ROWS as u64;
/// Rows below what is written that a whole column takes with its look, when it has a cell with one further down.
const FAR: u32 = 10_000;
pub(crate) type R<T> = Result<T, String>;
pub(crate) fn err(e: Error) -> String {
    e.to_string()
}

/// Copied cells, to paste them with their format and their formulas.
#[derive(Clone, Debug)]
pub struct Clipboard {
    /// The same that was put on the clipboard.
    pub text: String,
    pub cut: bool,
    pub(crate) sheet: usize,
    pub(crate) range: Range,
    /// What was copied, to highlight it.
    pub mark: Range,
    /// Position, style, content and the result if it is a formula.
    pub(crate) cells: Vec<CopiedCell>,
    /// The workbook as it was, and what was copied of it, when there are too many cells to keep them twice:
    /// `cells` is empty and `all_cells` gives them.
    pub(crate) later: Option<(Arc<Workbook>, usize, Range)>,
    /// Merged cells, counted from the corner of the range.
    pub(crate) merged: Vec<Range>,
    /// Notes, counted from the corner, and validations with the cell their formulas are seen from.
    pub(crate) notes: Vec<(u32, u32, CopiedNote)>,
    /// Links, counted from the corner.
    pub(crate) links: Vec<crate::Link>,
    pub(crate) rules: Vec<(Range, (u32, u32), crate::validation::Validation)>,
    /// The conditional formats and validations, as the sheet has them.
    pub(crate) carries: crate::carried_rules::CellRules,
    /// Row and column of the sheet each row and column of the block comes from, when they were
    /// not together: of only what a filter leaves, or of several ranges.
    pub(crate) apart: Option<(Vec<u32>, Vec<u32>)>,
    /// The styles of the rows and columns, which are seen where there is no cell.
    pub(crate) under: Under,
}
#[derive(Clone, Debug)]
pub(crate) enum CopiedNote {
    Note(String),
    Thread(Arc<crate::threads::Thread>),
}
impl CopiedNote {
    fn of(h: &crate::Sheet, (p, t): (&(u32, u32), &String)) -> CopiedNote {
        h.threads.get(p).map_or_else(|| CopiedNote::Note(t.clone()), |t| CopiedNote::Thread(t.clone()))
    }
}
pub(crate) type CopiedCell = (u32, u32, u16, Content, Value);
#[derive(Clone, Debug, Default)]
pub(crate) struct Under {
    rows: Vec<(u32, u16)>,
    cols: Vec<(u32, u32, u16)>,
}
impl Under {
    pub fn of(h: &Sheet, f0: u32, f1: u32) -> Under {
        let first = h.rows.partition_point(|x| x.num < f0);
        Under { rows: h.rows[first..].iter().take_while(|x| x.num <= f1).filter_map(|x| Some((x.num, x.style()?))).collect(), cols: h.col_styles.clone() }
    }
    fn style(&self, (f, c): (u32, u32)) -> u16 {
        let row = self.rows.binary_search_by_key(&f, |x| x.0).ok().map(|k| self.rows[k].1);
        row.or_else(|| self.cols.get(self.cols.partition_point(|e| e.1 < c)).filter(|e| e.0 <= c).map(|e| e.2)).unwrap_or(0)
    }
}
impl Clipboard {
    /// How many cells it takes, with those that are empty.
    pub fn num_cells(&self) -> u64 {
        let Some((l, i, r)) = &self.later else { return area(&self.range) };
        l.sheets.get(*i).map_or(0, |h| area(&h.in_use(*r)))
    }
    /// Its cells, wherever they are.
    pub(crate) fn all_cells(&self) -> std::borrow::Cow<'_, [CopiedCell]> {
        match &self.later {
            Some((l, i, r)) => Editor::cells_of(l, *i, *r, self.cut).into(),
            None => self.cells.as_slice().into(),
        }
    }
    /// The style of a place of the block without a cell.
    pub(crate) fn style_under(&self, k: (u32, u32)) -> u16 {
        self.under.style(self.source(k))
    }
    /// The same. Nothing if pasting it at `(f, c)` changes
    /// nothing: whole columns with a format would leave thousands of cells that say what they do.
    pub(crate) fn blank(&self, k: (u32, u32), h: &Sheet, f: u32, c: u32, styled: bool) -> Option<u16> {
        let style = self.style_under(k);
        let same = h.cell(f, c).is_none() && h.arrays.is_empty() && (!styled || style == h.style(f, c));
        // There is always a first one, or there would be no step to undo.
        (!same || k == (0, 0)).then_some(style)
    }
    /// The cell of the sheet that this one of the block comes from: its formula is as it is there.
    pub(crate) fn source(&self, (f, c): (u32, u32)) -> (u32, u32) {
        let at = |v: Option<&Vec<u32>>, k: u32, from: u32| v.and_then(|v| v.get(k as usize)).copied().unwrap_or(from + k);
        (at(self.apart.as_ref().map(|a| &a.0), f, self.range.f0), at(self.apart.as_ref().map(|a| &a.1), c, self.range.c0))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Axis2 {
    Rows,
    Columns,
}

const HEADER: &str = "Es la cabecera de una tabla: escribe un nombre de columna";

impl Editor {
    pub fn new(bytes: Vec<u8>, is_csv: bool) -> Result<Editor, Error> {
        if is_csv {
            return Ok(Self::from_csv(bytes, false));
        }
        Self::from_package(Package::from_bytes(bytes)?)
    }
    /// A text file of values. With `tabs`, tabs separate them if there is any.
    pub fn from_csv(bytes: Vec<u8>, tabs: bool) -> Editor {
        let mut e = Self::from_parts(Package::new(&[]), vec![String::new()], String::new());
        e.csv = Some(csv::Origin::new(bytes, tabs));
        e
    }
    pub fn from_package(mut q: Package) -> Result<Editor, Error> {
        let part = q.primary()?;
        let parts = crate::reader::parts(&mut q, &part)?;
        Ok(Self::from_parts(q, parts, part))
    }
    /// To try values on a copy of a workbook, without a file behind.
    pub(crate) fn scratch(l: &Workbook) -> Editor {
        Self::from_parts(Package::new(&[]), vec![String::new(); l.sheets.len()], String::new())
    }
    fn from_parts(mut package: Package, parts: Vec<String>, workbook_part: String) -> Editor {
        let k = vec![Changes::default(); parts.len()];
        package.watch_media();
        Editor { package, drawn: 0, csv: None, from_csv: None, fresh: false, unselected: false, fresh_part: String::new(), plain_parts: 0, parts, workbook_part, k, styles: None, graph: None, #[cfg(test)] one_by_one: false, pending_graph: None, done: vec![], undone: vec![], within: 0, wrote: Default::default(), id: 0, next: 1, saved: 0, compute: false, moving: false, in_tables: false, resized: vec![], were: None, tables_dirty: false, books_dirty: false, cut: vec![], renaming: false, restyled: Default::default(), gathering: false, in_group: None, watching: vec![], moved: vec![], serial: 0, moves: 0, late: Default::default(), computed: false, stale: Default::default(), computing: false, unknown: Default::default(), copied: None, charts: Default::default(), equations: Default::default(), shots: Default::default(), cameras: false, lost_cameras: vec![], rules_left: false, author: "".into(), untracked: false, grown: None }
    }
    /// The pictures outside of the workbook that it names.
    pub fn linked_names(&mut self) -> Vec<String> {
        self.package.linked_names()
    }
    /// Shows those that have been read. The workbook is the same as it was.
    pub fn show_linked(&mut self, l: &mut Workbook, linked: ooxml::outside::Linked) -> Result<(), String> {
        self.package.set_linked(linked);
        for i in 0..l.sheets.len() {
            let Some(d) = self.drawing(i) else { continue };
            if self.package.relationships(&d).values().any(|r| r.external && r.kind == "image") {
                // The old cameras are not in the drawing.
                let here = self.package.xml(&d).map_or(0, |n| n.children.len());
                let all: Vec<usize> = l.sheets[i].objects.iter().enumerate().filter(|o| o.1.n < here).map(|o| o.0).collect();
                self.read_those_again(l, i, &all)?;
            }
        }
        Ok(())
    }
    pub fn is_csv(&self) -> bool {
        self.csv.is_some()
    }
    /// The cells have not been written to the part of their sheet yet.
    pub(crate) fn is_fresh(&self) -> bool {
        self.fresh
    }
    pub fn is_modified(&self) -> bool {
        self.id != self.saved
    }
    /// Number of the current state, to know later whether it has changed.
    pub fn version(&self) -> u64 {
        self.id
    }
    /// It is another number after any change that may move cells: of sheets, rows, columns…
    pub fn moves(&self) -> u64 {
        self.moves
    }
    /// What is in the file is that version, and something may have changed since.
    pub fn mark_saved_at(&mut self, version: u64) {
        self.saved = version;
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.id;
    }
    /// It stays with unsaved changes even if it has not been edited (a recovered workbook).
    pub fn unsaved(&mut self) {
        self.saved = u64::MAX;
    }
    /// Takes the graph `recalc::prepare` started when the workbook was read.
    pub fn receive_graph(&mut self, g: Option<PendingGraph>) {
        if self.graph.is_none() {
            self.pending_graph = g;
        }
    }
    /// Waits for the graph being built, if any, and keeps it if it still fits the workbook.
    /// Before any change: until then the thread holds a copy of the sheets.
    pub(crate) fn wait_graph(&mut self, l: &Workbook) {
        if let Some(e) = self.pending_graph.take() {
            let g = e.collect(l);
            if self.graph.is_none() {
                self.graph = g;
            }
        }
    }
    /// The graph, ready or built now, taken out to be used and put back.
    pub(crate) fn take_graph(&mut self, l: &Workbook) -> Graph {
        self.wait_graph(l);
        self.graph.take().unwrap_or_else(|| Graph::new(l))
    }
    pub(crate) fn leave_graph(&mut self, g: Graph) {
        self.graph = Some(g);
    }
    /// The workbook is replaced: the graph no longer fits.
    pub(crate) fn forget_graph(&mut self) {
        if let Some(e) = self.pending_graph.take() {
            e.discard();
        }
        self.graph = None;
    }
    pub fn can(&self) -> (bool, bool) {
        (!self.done.is_empty(), !self.undone.is_empty())
    }
    fn record(&mut self, what: What, focus: (usize, Range)) {
        let weight = match &what {
            What::Cells(v) | What::Tables(v, ..) => v.len() * std::mem::size_of::<Snapshot>() + 100,
            What::Several(v) => v.iter().map(|p| p.weight).sum(),
            What::Widths(..) => 100,
            What::Results(v) => v.iter().map(Were::weight).sum(),
            What::Heights(_, v) => v.len() * 8 + 100,
            What::All(e) => {
                // What the one before has and this one does not is only there for it.
                if let Some((u, b, alone)) = self.done.iter_mut().rev().find_map(|u| Some((&mut u.weight, last_whole(&u.what)?, matches!(u.what, What::All(_))))) {
                    let own = b.weight_without(Some(e));
                    *u = if alone { own } else { own.max(*u) };
                }
                e.weight_without(None)
            }
        };
        let grown = self.grown.take().filter(|_| !matches!(what, What::All(_))).map(|from| Grown { from, ..Default::default() });
        let moved = std::mem::take(&mut self.moved);
        let weight = weight + moved.iter().map(|m| m.weight()).sum::<usize>();
        self.done.push(Step { before: self.id, after: self.next, what, focus, weight, grown, moved, wrote: Default::default() });
        self.watch_sheets();
        self.undone.clear();
        self.id = self.next;
        self.next += 1;
        if self.gathering {
            return;
        }
        self.forget_old_steps(MAX_WEIGHT);
    }
    pub(crate) fn forget_old_steps(&mut self, most: usize) {
        let mut total: usize = self.done.iter().map(|p| p.weight).sum();
        while self.done.len() > 1 && (total > most || self.done.len() > 500) {
            total -= self.done.remove(0).weight;
        }
    }
    fn state(&self, l: &Workbook) -> State {
        State { workbook: l.clone(), parts: self.parts.clone(), package: self.package.changes.clone(), k: self.k.clone(), styles: self.styles.clone(), late: self.late.clone(), fresh: self.fresh, unselected: self.unselected }
    }
    fn set_state(&mut self, l: &mut Workbook, e: State) {
        // Whether changes are recorded is not one of them.
        let recording = l.is_recording();
        *l = e.workbook;
        if recording != l.is_recording() {
            let t = l.changes.take().unwrap_or_else(|| Arc::new(crate::changes::Track::new(l)));
            let mut t = t;
            Arc::make_mut(&mut t).recording = recording;
            l.changes = (!t.is_idle()).then_some(t);
        }
        self.grown = None;
        self.parts = e.parts;
        self.package.changes = e.package;
        self.k = e.k;
        self.styles = e.styles;
        self.late = e.late;
        self.fresh = e.fresh;
        self.unselected = e.unselected;
        self.unknown.clear();
        self.copied = None;
        // The tables may have been written to parts that are now what they were.
        self.tables_dirty = true;
        self.books_dirty = true;
        self.forget_graph();
        self.compute = true;
    }
    /// A change that is not only cells: the whole state is saved to undo it. If it fails, nothing is left half done.
    pub(crate) fn whole<T>(&mut self, l: &mut Workbook, focus: (usize, Range), f: impl FnOnce(&mut Editor, &mut Workbook) -> R<T>) -> R<T> {
        let mut out = None;
        self.whole_boxed(l, focus, Box::new(|e, l| {
            out = Some(f(e, l)?);
            Ok(())
        }))?;
        out.ok_or_else(Default::default)
    }
    /// One copy of the code for the many changes there are.
    #[allow(clippy::type_complexity)]
    fn whole_boxed(&mut self, l: &mut Workbook, focus: (usize, Range), f: Box<dyn FnOnce(&mut Editor, &mut Workbook) -> R<()> + '_>) -> R<()> {
        // Nothing is half done yet, and what is let go is still in the steps that need it.
        if self.within == 0 && !self.gathering {
            self.package.let_go_of_unnamed();
        }
        crate::apart::go_on()?;
        self.cameras = l.has_cameras();
        if self.cameras {
            self.settle_cameras(l);
        }
        l.share();
        let before = self.state(l);
        self.late.moved();
        let (i, drawn) = (focus.0, self.drawn);
        let (watching, moved) = (self.watching.clone(), self.moved.len());
        if self.within == 0 {
            self.wrote.clear();
        }
        self.within += 1;
        let done = f(self, l).map(|()| self.recompute_resized(l)).and_then(|_| match before.workbook.sheets.get(i) {
            Some(old) if drawn == self.drawn && l.sheets.get(i).is_some_and(|h| !Arc::ptr_eq(h, old)) => self.follow_cells(l, i, old),
            _ => Ok(()),
        });
        let done = done.and_then(|_| self.track_sheets(l));
        let done = if self.lost_cameras.is_empty() { done } else { done.and_then(|_| self.keep_last_cameras(l, (&before.workbook, &before.parts))) };
        let done = done.and_then(|_| crate::apart::go_on());
        self.within -= 1;
        match done {
            Ok(()) => {
                self.moves += 1;
                self.record(What::All(Box::new(before)), focus);
                if self.within == 0 {
                    if let Some(p) = self.done.last_mut() {
                        p.wrote = std::mem::take(&mut self.wrote);
                    }
                }
                Ok(())
            }
            Err(e) => {
                self.set_state(l, before);
                self.resized.clear();
                self.lost_cameras.clear();
                self.watching = watching;
                self.moved.truncate(moved);
                Err(e)
            }
        }
    }
    /// Undoes the last step without leaving it for redo: what should not have been done.
    pub fn revert(&mut self, l: &mut Workbook) -> Option<(usize, Range)> {
        let r = self.undo(l, false);
        self.undone.pop();
        r
    }
    /// Performs several operations without leaving a step for each one.
    pub(crate) fn unrecorded<T>(&mut self, f: impl FnOnce(&mut Editor) -> T) -> T {
        let (done, id) = (std::mem::take(&mut self.done), self.id);
        let r = f(self);
        // What moved is of the step that will be made.
        let mut moved = vec![];
        std::mem::replace(&mut self.done, done).into_iter().for_each(|p| p.take_moved(&mut moved));
        moved.append(&mut self.moved);
        (self.moved, self.id) = (moved, id);
        r
    }
    /// The same change on several sheets, as one step. If one of them does not take it, none does.
    /// Returns what the first one gives.
    pub fn on_sheets<T>(&mut self, l: &mut Workbook, sheets: &[usize], f: &dyn Fn(&mut Editor, &mut Workbook, usize) -> R<T>) -> R<T> {
        let [first, rest @ ..] = sheets else { return Err("la hoja ya no está".into()) };
        if rest.is_empty() {
            return f(self, l, *first);
        }
        let outer = self.in_group.replace(vec![]);
        let r = self.joined(l, |e, l| {
            let r = f(e, l, *first)?;
            for i in rest {
                f(e, l, *i)?;
            }
            e.move_spans(l, sheets)?;
            Ok(r)
        });
        self.in_group = outer;
        r
    }
    /// Several changes as one step. If one of them cannot be made, none is.
    pub(crate) fn joined<T>(&mut self, l: &mut Workbook, f: impl FnOnce(&mut Editor, &mut Workbook) -> R<T>) -> R<T> {
        let (done, undone, before) = (std::mem::take(&mut self.done), std::mem::take(&mut self.undone), self.id);
        let nested = std::mem::replace(&mut self.gathering, true);
        let mut moved = std::mem::take(&mut self.moved);
        let r = f(self, l);
        self.gathering = nested;
        if r.is_err() {
            while self.undo(l, false).is_some() {}
        }
        moved.append(&mut self.moved);
        self.moved = moved;
        let mut steps = std::mem::replace(&mut self.done, done);
        if r.is_err() || steps.is_empty() {
            (self.undone, self.id) = (undone, before);
            return r;
        }
        self.undone.clear();
        let (after, weight) = (self.id, steps.iter().map(|p| p.weight).sum());
        let focus = steps.first().map_or((0, Range::single(0, 0)), |p| p.focus);
        self.done.push(if steps.len() == 1 { steps.remove(0) } else { Step { before, after, what: What::Several(steps), focus, weight, grown: None, moved: vec![], wrote: Default::default() } });
        if !self.gathering {
            self.forget_old_steps(MAX_WEIGHT);
        }
        r
    }
    /// The changes made since version `before` are one step.
    pub fn join_since(&mut self, before: u64) {
        let Some(at) = self.done.iter().rposition(|p| p.before == before).filter(|at| at + 1 < self.done.len()) else { return };
        let steps = self.done.split_off(at);
        let (focus, weight) = (steps[0].focus, steps.iter().map(|p| p.weight).sum());
        self.done.push(Step { before, after: self.id, what: What::Several(steps), focus, weight, grown: None, moved: vec![], wrote: Default::default() });
    }
    /// The cells that the steps since a version wrote or gave a format to, one range for each column.
    pub fn written_since(&self, version: u64) -> Vec<(usize, Range)> {
        fn walk(p: &Step, o: &mut Wrote) {
            for (k, (a, b)) in &p.wrote {
                let r = o.entry(*k).or_insert((*a, *b));
                *r = (r.0.min(*a), r.1.max(*b));
            }
            match &p.what {
                What::Cells(v) | What::Tables(v, ..) => note_written(o, v),
                What::Several(v) => v.iter().for_each(|p| walk(p, o)),
                _ => {}
            }
        }
        let mut o = Wrote::new();
        if let Some(at) = self.done.iter().rposition(|p| p.before == version) {
            self.done[at..].iter().for_each(|p| walk(p, &mut o));
        }
        let mut v: Vec<(usize, Range)> = o.into_iter().map(|((i, c), (f0, f1))| (i, Range { f0, c0: c, f1, c1: c })).collect();
        v.light_sort_by_key(|x| (x.0, x.1.c0));
        v
    }
    /// Undoes or redoes. Returns where to look.
    pub fn undo(&mut self, l: &mut Workbook, redo: bool) -> Option<(usize, Range)> {
        let mut p = if redo { self.undone.pop()? } else { self.done.pop()? };
        let sheets: Vec<String> = l.sheets.iter().map(|h| h.name.clone()).collect();
        p.what = self.swap(l, p.what, redo);
        if let Some(g) = &mut p.grown {
            self.track_swap(l, g, redo);
        }
        self.id = if redo { p.after } else { p.before };
        self.watch_step(&p, redo);
        // A sheet that is made again is shown, as when it was made.
        let made = (redo && l.sheets.len() > sheets.len()).then(|| l.sheets.iter().position(|h| !sheets.contains(&h.name))).flatten();
        let focus = made.map_or(p.focus, |i| (i, Range::single(0, 0)));
        if redo { self.done.push(p) } else { self.undone.push(p) }
        Some(focus)
    }
    /// Puts back what a step keeps. Returns what there was.
    fn swap(&mut self, l: &mut Workbook, what: What, redo: bool) -> What {
        match what {
            What::Several(mut v) => {
                if !redo {
                    v.reverse();
                }
                let mut now: Vec<Step> = Vec::with_capacity(v.len());
                for mut p in v {
                    p.what = self.swap(l, p.what, redo);
                    if let Some(g) = &mut p.grown {
                        self.track_swap(l, g, redo);
                    }
                    now.push(p);
                }
                if !redo {
                    now.reverse();
                }
                What::Several(now)
            }
            What::Cells(v) => {
                let now: Vec<Snapshot> = v.iter().map(|f| l.sheets[f.pos.0].snapshot(f.pos)).collect();
                self.restore(l, v);
                self.late_after(l, &different(l, &now));
                What::Cells(now)
            }
            What::All(e) => {
                self.moves += 1;
                l.share();
                let now = self.state(l);
                self.set_state(l, *e);
                What::All(Box::new(now))
            }
            What::Tables(v, i, t) => {
                let now: Vec<Snapshot> = v.iter().map(|f| l.sheets[f.pos.0].snapshot(f.pos)).collect();
                let old = self.swap_tables(l, i, t);
                // Their results are among what is restored.
                self.resized.clear();
                self.restore(l, v);
                self.late_after(l, &different(l, &now));
                What::Tables(now, i, old)
            }
            What::Widths(i, v) => What::Widths(i, self.swap_widths(l, i, &v)),
            What::Heights(i, v) => What::Heights(i, self.swap_heights(l, i, &v)),
            What::Results(mut v) => {
                v.iter_mut().for_each(|w| w.swap(l));
                self.computed_cells(l, v.iter().map(Were::range), &[], &[]);
                if l.calculation.manual {
                    let all: Vec<Pos> = v.iter().map(Were::range).flat_map(|(i, r)| (r.f0..=r.f1).map(move |f| (i, f, r.c0))).collect();
                    self.late_after(l, &all);
                }
                What::Results(v)
            }
        }
    }
    /// Gives columns those widths. Returns the ones they had.
    fn swap_widths(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, f32)]) -> Vec<(u32, u32, f32)> {
        let was = v.iter().flat_map(|(a, b, _)| (*a..=*b).map(|c| (c, c, l.sheets[i].width.own(c).unwrap_or(USUAL)))).collect();
        let csv = self.is_csv();
        for (a, b, w) in v {
            let width = &mut Arc::make_mut(&mut l.sheets[i]).width;
            if w.is_nan() { width.clear(*a, *b) } else { width.set(*a, *b, *w) }
            if !csv {
                self.k[i].column((*a, *b, Some(*w), None));
            }
        }
        was
    }
    /// Widths that follow from the last change, undone and done again with it.
    pub(crate) fn widths_after(&mut self, l: &mut Workbook, i: usize, v: &[(u32, u32, f32)]) {
        // An order that changed nothing left no step: with what would they be undone?
        if self.done.is_empty() {
            return;
        }
        let was = self.swap_widths(l, i, v);
        self.follows(What::Widths(i, was), 100);
    }
    /// The same with the rows.
    fn swap_heights(&mut self, l: &mut Workbook, i: usize, v: &[Tall]) -> Vec<Tall> {
        let was = v.iter().map(|(f, _, _)| (*f, l.sheets[i].height.own(*f).unwrap_or(USUAL), self.says_height(i, *f))).collect();
        // A row may be as tall as its text without its part saying it: it is not said now either.
        let doubts: Vec<u32> = v.iter().filter(|x| x.2.is_none() && !x.1.is_nan()).map(|x| x.0).collect();
        let silent = if doubts.is_empty() || v.len() > 8 { vec![] } else { self.without_height(i, doubts) };
        for (f, t, said) in v {
            let height = &mut Arc::make_mut(&mut l.sheets[i]).height;
            if t.is_nan() { height.clear(*f, *f) } else { height.set(*f, *f, *t) }
            let silent = *said == Some(false) || silent.contains(f);
            self.k[i].rows.entry(*f).or_default().0 = Some((if silent { USUAL } else { *t }, false));
        }
        was
    }
    /// The height of that row is going to be written.
    fn says_height(&self, i: usize, f: u32) -> Option<bool> {
        self.k[i].rows.get(&f)?.0.map(|x| !x.0.is_nan())
    }
    /// What followed from the last step is part of it.
    fn follows(&mut self, what: What, weight: usize) {
        let Some(last) = self.done.last_mut() else { return };
        let step = Step { before: last.after, after: last.after, what, focus: last.focus, weight, grown: None, moved: vec![], wrote: Default::default() };
        last.weight += step.weight;
        if let What::Several(v) = &mut last.what {
            return v.push(step);
        }
        let first = Step { before: last.before, after: last.after, what: std::mem::replace(&mut last.what, What::Several(vec![])), focus: last.focus, weight: last.weight, grown: last.grown.take(), moved: std::mem::take(&mut last.moved), wrote: std::mem::take(&mut last.wrote) };
        last.what = What::Several(vec![first, step]);
    }
    fn restore(&mut self, l: &mut Workbook, v: Vec<Snapshot>) {
        self.wait_graph(l);
        let mut by: BTreeMap<usize, Vec<Snapshot>> = BTreeMap::new();
        v.into_iter().for_each(|f| by.entry(f.pos.0).or_default().push(f));
        for (i, mut v) in by {
            // What an array takes or leaves may be there twice: the first one is as it was.
            if !l.sheets[i].arrays.is_empty() || v.iter().any(|f| f.array.is_some()) {
                let mut seen = std::collections::HashSet::new();
                v.retain(|f| seen.insert(f.pos));
            }
            self.k[i].cells.extend(v.iter().map(|f| ((f.pos.1, f.pos.2), CONTENT | STYLE)));
            let h = Arc::make_mut(&mut l.sheets[i]);
            // Most only had another result: who reads what is still the same.
            let were: Vec<Pos> = v.iter().filter(|f| f.formula.as_ref() != h.formula_at(f.pos.1, f.pos.2)).map(|f| f.pos).collect();
            for f in &v {
                if f.no_value { h.no_value.insert((f.pos.1, f.pos.2)) } else { h.no_value.remove(&(f.pos.1, f.pos.2)) };
            }
            for f in &v {
                let p = (f.pos.1, f.pos.2);
                if f.array.is_some() || h.arrays.at(p.0, p.1).is_some() {
                    h.arrays.set(p, f.array.as_deref().copied());
                }
            }
            let cells: Vec<(u32, u32)> = v.iter().map(|f| (f.pos.1, f.pos.2)).collect();
            h.set_many(v.into_iter().map(|f| (f.pos.1, f.pos.2, f.cell, f.formula)).collect());
            if let Some(g) = &mut self.graph {
                were.iter().for_each(|p| g.change(l, *p));
            }
            Arc::make_mut(&mut l.sheets[i]).forget(&cells);
        }
        self.compute = true;
    }

    /// The step made since version `before` also gives back these tables of sheet `i`.
    pub(crate) fn attach_tables(&mut self, before: u64, i: usize, old: Vec<crate::Table>) {
        if self.id == before {
            return;
        }
        let Some(mut p) = self.done.last_mut().map(|p| &mut p.what) else { return };
        // With what followed from it, it is the first one.
        while let What::Several(v) = p {
            let Some(first) = v.first_mut() else { return };
            p = &mut first.what;
        }
        if let What::Cells(v) = p {
            *p = What::Tables(std::mem::take(v), i, old);
        }
    }
    /// The last step changed more of the record than its list of changes: `areas`, as they were.
    pub(crate) fn areas_before(&mut self, areas: &Arc<Vec<crate::changes::Area>>) {
        if let Some(g) = self.done.last_mut().and_then(|p| p.grown.as_mut()) {
            g.areas = Some(areas.clone());
        }
    }
    /// A step with only the tables of a sheet, as they were.
    pub(crate) fn record_tables(&mut self, i: usize, old: Vec<crate::Table>, focus: Range) {
        self.record(What::Tables(vec![], i, old), (i, focus));
    }
    pub(crate) fn record_cells(&mut self, photos: Vec<Snapshot>, focus: (usize, Range)) {
        if !photos.is_empty() {
            self.record(What::Cells(photos), focus);
        }
    }
    /// Changes contents and styles, computes whatever depends on them and records it as a single step.
    pub(crate) fn change(&mut self, l: &mut Workbook, i: usize, v: Vec<(u32, u32, Option<Content>, Option<u16>)>, focus: Range) -> R<()> {
        self.change_several(l, vec![(i, v)], (i, focus), |_, _, photos| photos)
    }
    /// The same in some sheets. `done` goes over how the cells were before that is kept.
    #[allow(clippy::type_complexity)]
    pub(crate) fn change_several(&mut self, l: &mut Workbook, all: Vec<(usize, Vec<(u32, u32, Option<Content>, Option<u16>)>)>, (i, focus): (usize, Range), done: impl FnOnce(&mut Editor, &Workbook, Vec<Snapshot>) -> Vec<Snapshot>) -> R<()> {
        // The multiple operations look for what they read among all that changed.
        self.were = l.sheets.iter().all(|h| h.data_tables.is_empty()).then(Vec::new);
        let photos = self.change_unrecorded(l, all);
        let were = self.were.take().unwrap_or_default();
        let photos = done(self, l, photos?);
        if !photos.is_empty() {
            self.record(What::Cells(photos), (i, focus));
            if !were.is_empty() {
                let weight = were.iter().map(Were::weight).sum();
                self.follows(What::Results(were), weight);
            }
        }
        Ok(())
    }
    #[allow(clippy::type_complexity)]
    pub(crate) fn change_unrecorded(&mut self, l: &mut Workbook, all: Vec<(usize, Vec<(u32, u32, Option<Content>, Option<u16>)>)>) -> R<Vec<Snapshot>> {
        self.wait_graph(l);
        let all: Vec<_> = all.into_iter().map(|(i, v)| (i, once(v))).collect();
        for (i, v) in &all {
            self.allowed(l, *i, v.iter().map(|x| (x.0, x.1, x.2.is_some())))?;
        }
        self.arrays_allowed(l, &all)?;
        // A few at a time nobody gets there: the limit has room to spare for them.
        let many: usize = all.iter().map(|x| x.1.len()).sum();
        if many > 1000 {
            l.room_for(all.iter().map(|(i, v)| (*i, v.iter().map(|x| (x.0, x.1)))))?;
        }
        let tracked = if l.changes.is_some() { self.track_before(l, &all)? } else { None };
        if self.graph.is_none() && l.sheets.iter().any(|h| !h.formulas.is_empty()) && all.iter().any(|t| t.1.iter().any(|x| x.2.is_some())) {
            self.graph = Some(Graph::new(l));
        }
        let far = |x: &&(u32, u32, Option<Content>, Option<u16>)| x.2.as_ref().is_some_and(|x| x.array != Fills::Same && x.formula.as_ref().is_some_and(|t| t.contains('[')));
        if !l.books.is_empty() && all.iter().any(|t| t.1.iter().any(|x| far(&x))) {
            let new = all.iter().flat_map(|t| t.1.iter().filter(far)).filter_map(|x| x.2.as_ref()?.formula.as_deref());
            let v = l.uncovered(new);
            self.books_dirty |= !v.is_empty();
            l.miss(v);
        }
        crate::apart::go_on()?;
        let mut photos: Vec<Snapshot> = vec![];
        let (mut changed, mut formulas): (Vec<Pos>, Vec<Pos>) = (vec![], vec![]);
        let mut redo: Vec<Pos> = vec![];
        let mut called = functions::Called::default();
        let to_the_end = self.arrays_to_the_end(l);
        let rows = rows_in_use(l, &to_the_end);
        for (i, v) in all {
            let h = Arc::make_mut(&mut l.sheets[i]);
            let arrays = !h.arrays.is_empty() || v.iter().any(|x| x.2.as_ref().is_some_and(|x| x.array != Fills::One));
            let (v, sets) = if arrays {
                let x = h.fold(v);
                for (f, c) in x.redo {
                    photos.push(h.snapshot((i, f, c)));
                    self.k[i].cells.add((f, c), CONTENT);
                    redo.push((i, f, c));
                }
                (x.items, x.sets)
            } else {
                (v, vec![])
            };
            let mut new_items = Vec::with_capacity(v.len());
            let mut marks = Vec::with_capacity(v.len());
            for (f, c, x, e) in v {
                let p = (i, f, c);
                let snapshot = h.snapshot(p);
                let style = e.unwrap_or_else(|| h.style(f, c));
                let mut q = if snapshot.cell.map_or(style != 0, |k| k.style != style) { STYLE } else { 0 };
                let (cell, formula) = match x {
                    None => {
                        let mut cell = snapshot.cell.map(|k| Cell { style, ..k });
                        if let (Some(k), Some(x)) = (&mut cell, self.restyled.get(&p)) {
                            q |= CONTENT;
                            (k.kind, k.datum) = match x {
                                crate::rich::After::Shared(d) => (Kind::SharedStr, *d),
                                crate::rich::After::Plain(t) => (Kind::Inline, h.save_text(t)),
                            };
                        }
                        (cell, snapshot.formula.clone())
                    }
                    Some(x) => {
                        q |= CONTENT;
                        changed.push(p);
                        h.no_value.remove(&(f, c));
                        let mut unknown = false;
                        if let Some(t) = &x.formula {
                            formulas.push(p);
                            let named = match x.array {
                                Fills::Same => snapshot.cell.is_some_and(|k| k.misnamed()),
                                _ => x.value == Value::Error(crate::eval::NAME),
                            };
                            unknown = named && called.unknown(t, &|n| l.names.called(n).next().is_some());
                            if !unknown {
                                h.no_value.insert((f, c));
                            }
                        }
                        if x.formula.is_some() || snapshot.formula.is_some() {
                            self.compute = true;
                        }
                        let (kind, datum) = match (&x.formula, x.shared, x.value.finite()) {
                            (Some(_), ..) if unknown => (Kind::Error, crate::eval::NAME as u64),
                            (Some(t), ..) => (Kind::Inline, h.save_text(&format!("={}", l.books.local(t)))),
                            (_, Some(d), Value::Error(_)) => (Kind::Error, d),
                            (_, Some(d), _) => (Kind::SharedStr, d),
                            (_, _, Value::Num(n)) => (Kind::Num, n.to_bits()),
                            (_, _, Value::Log(b)) => (Kind::Bool, b as u64),
                            (_, _, Value::Error(e)) => (Kind::Error, e as u64),
                            (_, _, Value::Empty) => (Kind::Blank, 0),
                            (_, _, Value::Txt(t)) => (Kind::Inline, h.save_text(&t)),
                        };
                        (Some(Cell { datum, col: c as u16, style, kind, formula: x.formula.is_some() }), x.formula.map(|t| Formula::Own(t.into())))
                    }
                };
                // One without a style where its row or its column has one is not like one that is not there.
                let seen = style != 0 || h.style_without(f, c) != 0;
                let cell = cell.or(seen.then_some(Cell { datum: 0, col: c as u16, style, kind: Kind::Blank, formula: false })).filter(|k| k.kind != Kind::Blank || seen || k.formula);
                marks.push(((f, c), q));
                photos.push(snapshot);
                new_items.push((f, c, cell, formula));
            }
            self.k[i].cells.extend(marks);
            sets.into_iter().for_each(|(p, a)| h.arrays.set(p, a));
            let cells: Vec<(u32, u32)> = new_items.iter().map(|x| (x.0, x.1)).collect();
            h.set_many(new_items);
            h.forget(&cells);
        }
        if let Some(g) = &mut self.graph {
            let views: std::collections::HashSet<Pos> = formulas.iter().copied().collect();
            for p in photos.iter().filter(|f| f.formula.is_some()).map(|f| f.pos).filter(|p| !views.contains(p)).chain(formulas.iter().copied()) {
                g.change(l, p);
            }
        } else if !formulas.is_empty() {
            self.graph = Some(Graph::new(l));
        }
        let resized = self.take_resized(l);
        changed.extend(&resized);
        redo.extend(resized);
        // The same for whoever depends on them.
        let mut what = if l.sheets.iter().all(|h| h.arrays.is_empty()) {
            self.graph.as_ref().map(|g| g.affected(l, &changed)).unwrap_or_default()
        } else {
            // An array changes whole, and one that did not fit may now.
            let mut v: Vec<(usize, Range)> = changed.iter().chain(&redo).map(|p| (p.0, l.sheets[p.0].arrays.at(p.1, p.2).map_or(Range::single(p.1, p.2), |a| a.range))).collect();
            if l.sheets.iter().any(|h| h.arrays.blocked().next().is_some()) {
                redo.extend(crate::recalc::waiting(l, &v));
            }
            // One that reads whole columns goes as far as there is something anywhere.
            if rows != rows_in_use(l, &to_the_end) {
                redo.extend(to_the_end.into_iter().filter(|p| l.sheets[p.0].arrays.at(p.1, p.2).is_some_and(|a| a.is_dynamic())));
            }
            v.extend(redo.iter().map(|p| (p.0, Range::single(p.1, p.2))));
            self.graph.as_ref().map(|g| g.reach(l, &v, true)).unwrap_or_default()
        };
        what.extend(redo);
        what.extend(formulas);
        what.light_sort();
        what.dedup();
        self.recompute(l, &what, &mut photos);
        if !self.in_tables && l.sheets.iter().any(|h| !h.data_tables.is_empty()) {
            crate::data_table::refresh(self, l, &changed, &mut photos)?;
        }
        if let Some(t) = tracked {
            self.track_after(l, t)?;
        }
        if self.within > 0 {
            note_written(&mut self.wrote, &photos);
        }
        Ok(photos)
    }
    /// The dynamic arrays that read whole columns, or what does.
    fn arrays_to_the_end(&self, l: &Workbook) -> Vec<Pos> {
        let Some(g) = self.graph.as_ref().filter(|_| l.sheets.iter().any(|h| !h.arrays.is_empty())) else { return vec![] };
        let end = Range { f0: MAX_ROWS - 1, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 };
        let ends: Vec<_> = (0..l.sheets.len()).map(|i| (i, end)).collect();
        g.reach(l, &ends, false).into_iter().filter(|p| l.sheets[p.0].arrays.at(p.1, p.2).is_some_and(|a| a.is_dynamic())).collect()
    }
    /// Computes and records for saving whatever changes.
    pub(crate) fn recompute(&mut self, l: &mut Workbook, what: &[Pos], photos: &mut Vec<Snapshot>) {
        let now = self.leave_for_later(l, what);
        let what = now.as_deref().unwrap_or(what);
        if what.is_empty() {
            return;
        }
        let (new, more) = match &mut self.were {
            Some(were) if !l.calculation.iterate => {
                let (new, more, changed) = crate::recalc::complete_apart(l, what, self.graph.as_ref(), were);
                self.computed_cells(l, changed.iter().copied(), &[], &[]);
                (new, more)
            }
            _ => complete_with(l, what, self.graph.as_ref()),
        };
        self.mark_arrays(l, &new);
        self.computed_cells(l, new.iter().map(|f| (f.pos.0, Range::single(f.pos.1, f.pos.2))), what, &more);
        if photos.is_empty() {
            *photos = new;
        } else {
            let already: std::collections::HashSet<Pos> = photos.iter().map(|f| f.pos).collect();
            photos.extend(new.into_iter().filter(|f| !already.contains(&f.pos)));
        }
    }
    /// The same inside a step that keeps everything. Whether anything changed.
    pub(crate) fn recompute_all(&mut self, l: &mut Workbook, what: &[Pos]) -> bool {
        if l.sheets.iter().any(|h| !h.arrays.is_empty()) || l.calculation.manual {
            let mut photos = vec![];
            self.recompute(l, what, &mut photos);
            return !photos.is_empty();
        }
        let (new, more) = crate::recalc::complete_all(l, what, self.graph.as_ref());
        self.computed_cells(l, new.iter().copied(), what, &more);
        !new.is_empty()
    }
    /// What reading the parts again has computed: it is not in them.
    pub(crate) fn computed_on_reading(&mut self, l: &mut Workbook, new: &[Snapshot]) {
        if !new.is_empty() {
            self.mark_arrays(l, new);
            self.computed_cells(l, new.iter().map(|f| (f.pos.0, Range::single(f.pos.1, f.pos.2))), &[], &[]);
        }
    }
    /// `new` have another result, after computing `what` and `more`.
    fn computed_cells(&mut self, l: &mut Workbook, new: impl Iterator<Item = (usize, Range)> + Clone, what: &[Pos], more: &[Pos]) {
        for i in 0..l.sheets.len() {
            let h = &l.sheets[i];
            for (_, r) in new.clone().filter(|x| x.0 == i) {
                self.k[i].cells.add_rect(r, VALUE);
            }
            // Those still without a result are also saved without one.
            if !h.no_value.is_empty() {
                for p in what.iter().chain(more).filter(|p| p.0 == i && h.no_value.contains(&(p.1, p.2))) {
                    self.k[i].cells.add((p.1, p.2), VALUE);
                }
            }
            if !h.conditional.is_empty() {
                let corners = new.clone().flat_map(|(i, r)| [(i, r.f0, r.c0), (i, r.f1, r.c1)]);
                let cells: Vec<(u32, u32)> = corners.chain(what.iter().copied()).chain(more.iter().copied()).filter(|p| p.0 == i).map(|p| (p.1, p.2)).collect();
                if !cells.is_empty() {
                    Arc::make_mut(&mut l.sheets[i]).forget(&cells);
                }
            }
        }
        self.compute = true;
    }
    fn allowed(&self, l: &Workbook, i: usize, v: impl Iterator<Item = (u32, u32, bool)>) -> R<()> {
        let h = &l.sheets[i];
        for (f, c, content) in v {
            if f >= MAX_ROWS || c >= MAX_COLS {
                return Err("No cabe en la hoja".into());
            }
            if !l.is_open(h, f, c) {
                return Err("La hoja está protegida: estas celdas no se pueden cambiar".into());
            }
            if content {
                if h.pivots.iter().any(|g| g.contains(f, c)) {
                    return Err("Las tablas dinámicas no se pueden cambiar aquí".into());
                }
                if !self.moving && !self.renaming && h.tables.iter().any(|t| t.header && f == t.range.f0 && t.range.contains(f, c)) {
                    return Err(HEADER.into());
                }
            }
        }
        Ok(())
    }

    /// Understands what the user typed. Also returns the format that suits it.
    pub(crate) fn read(&self, l: &Workbook, i: usize, f: u32, c: u32, t: &str) -> R<(Content, Option<std::borrow::Cow<'static, str>>)> {
        self.read_as(l, i, (f, c), l.sheets[i].style(f, c), t)
    }
    /// The same if the cell had that style.
    pub(crate) fn read_as(&self, l: &Workbook, i: usize, (f, c): (u32, u32), style: u16, t: &str) -> R<(Content, Option<std::borrow::Cow<'static, str>>)> {
        // An apostrophe that only says that it is a text is not one of them.
        let is_mark = t.starts_with('\'') && self.csv.is_none() && !l.styles.format(style).is_text();
        if t.chars().take(32_769).count() > 32_767 + is_mark as usize {
            return Err("Una celda admite como mucho 32.767 caracteres".into());
        }
        let txt = |t: &str| Ok((Content::from_value(Value::Txt(t.replace("\r\n", "\n").replace('\r', "\n"))), None));
        if t.is_empty() {
            return Ok((Content::empty(), None));
        }
        if self.csv.is_some() {
            return txt(t);
        }
        let fmt = l.styles.format(style);
        if fmt.is_text() {
            return txt(t);
        }
        if let Some(r) = t.strip_prefix('\'') {
            return txt(r);
        }
        if t.starts_with('=') && t.len() > 1 {
            let near = l.typed(t, &mut |_| Err("No existe ese libro".into()))?;
            let x = functions::from_typed(near.as_deref().unwrap_or(t), &|n| l.defined(n))?;
            let x = crate::tables_edit::qualify(l, i, (f, c), x);
            if crate::tables_edit::no_table(l, &x) {
                return Err("La fórmula lee una tabla que no existe".into());
            }
            let plain = crate::inherit::without_tables(l, i, (f, c), &x);
            let y = plain.as_deref().unwrap_or(&x);
            let suits = (fmt.is_general() && !crate::inherit::is_days(l, i, y)).then(|| functions::returns_date(&x).map(Into::into).or_else(|| crate::inherit::code(l, i, y).map(Into::into))).flatten();
            let unknown: Vec<String> = functions::unknown_functions(&x, &|n| l.defined(n)).collect();
            let mut x = Self::typed_formula(l, i, f, c, x);
            if !unknown.is_empty() {
                l.misspelt.add(l, unknown);
                x.value = Value::Error(crate::eval::NAME);
            }
            return Ok((x, suits));
        }
        let s = t.trim();
        let cv = ooxml::regional::current();
        for (n, b) in [(cv.true_word, true), (cv.fake, false)] {
            if s.eq_ignore_ascii_case(n) {
                return Ok((Content::from_value(Value::Log(b)), None));
            }
        }
        if let Some(e) = crate::error_index(s) {
            return Ok((Content::from_value(Value::Error(e as u8)), None));
        }
        if let Some((v, code)) = input::fraction(s) {
            return Ok((Content::from_value(Value::Num(v)), fmt.is_general().then_some(code.into())));
        }
        // In a percentage cell, «5» is 5 %.
        if let Some((v, k)) = input::typed(s, crate::eval::today(l.f1904), l.f1904) {
            use input::Class::*;
            let code: std::borrow::Cow<'static, str> = match k {
                Number if s.contains(['e', 'E']) => "0.00E+00".into(),
                Number => "".into(),
                Percent(0) => "0%".into(),
                Percent(_) => "0.00%".into(),
                Currency(_, '¤', _) => local_currency(cv, matches!(k, Currency(1.., ..))).into(),
                Currency(d, x, before) => {
                    let n = if d > 0 { "#,##0.00" } else { "#,##0" };
                    if before { format!("\"{x}\"{n}").into() } else { format!("{n}\\ \"{x}\"").into() }
                }
                Code(d, x, before) => {
                    let n = if d > 0 { "#,##0.00" } else { "#,##0" };
                    if before { format!("\"{x}\"\\ {n}").into() } else { format!("{n}\\ \"{x}\"").into() }
                }
                Thousands(0) => "#,##0".into(),
                Thousands(_) => "#,##0.00".into(),
                Date => "dd/mm/yyyy".into(),
                DayMonth if cv.language == ooxml::regional::Language::De => "d. mmm".into(),
                DayMonth => "d-mmm".into(),
                MonthYear => "mmm-yy".into(),
                // More than a day is not started again: «25:00».
                Hour(false) if v >= 1. => "[h]:mm".into(),
                Hour(true) if v >= 1. => "[h]:mm:ss".into(),
                Hour(false) => "h:mm".into(),
                Hour(true) => "h:mm:ss".into(),
                Hour12(false) => "h:mm AM/PM".into(),
                Hour12(true) => "h:mm:ss AM/PM".into(),
                DateTime => "dd/mm/yyyy h:mm".into(),
            };
            let code = match k {
                Hour(_) | Hour12(_) | DateTime if input::has_parts_of_second(s) => match k {
                    DateTime => format!("{} h:mm:ss.000", cv.short_date).into(),
                    _ => code.replace("ss", "ss.000").into(),
                },
                _ => code,
            };
            let v = if k == Number && fmt.is_percent() { v / 100. } else { v };
            return Ok((Content::from_value(Value::Num(v)), (!code.is_empty() && fmt.is_general()).then_some(code)));
        }
        txt(t)
    }
    /// What is typed with a sign first may be a formula without its `=`: `+A1*2`, `-(3+4)`. A
    /// number, a date, a telephone with its spaces or a word after a dash are not.
    pub fn is_signed_formula(l: &Workbook, i: usize, (f, c): (u32, u32), t: &str) -> bool {
        let t = t.trim();
        if !t.starts_with(['+', '-']) || l.csv || l.styles.format(l.sheets[i].style(f, c)).is_text() || input::typed(t, crate::eval::today(l.f1904), l.f1904).is_some() || input::fraction(t).is_some() {
            return false;
        }
        let near = l.typed(t, &mut |_| Err(String::new())).ok().flatten();
        let Ok(x) = functions::from_local_with(near.as_deref().unwrap_or(t), &|n| l.defined(n)) else { return false };
        let v = functions::tokens(&x);
        v.iter().enumerate().all(|(k, x)| match x {
            functions::Token::Ident(n) => n.ends_with('!') || functions::ref_a1(n).is_some() || matches!(n.as_ref(), "TRUE" | "FALSE") || l.defined(n) || v.get(k + 1) == Some(&functions::Token::Op("(".into())),
            _ => true,
        })
    }
    /// Writes texts as if the user typed them.
    pub fn write(&mut self, l: &mut Workbook, i: usize, v: Vec<(u32, u32, String)>) -> R<()> {
        if v.len() as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        if let [(f, c, t)] = &v[..] {
            if !t.starts_with('=') {
                if let Some(r) = self.rename_in_pivot(l, i, *f, *c, t) {
                    return r;
                }
            }
        }
        self.name_books(l, v.iter().map(|x| &*x.2))?;
        if let Some(r) = self.write_in_tables(l, i, &v) {
            return r;
        }
        let Some(focus) = bbox(v.iter().map(|x| (x.0, x.1))) else { return Ok(()) };
        let mut r = vec![];
        // The same text over a whole selection is made out once for each style.
        let mut last: Option<(String, u16, Content, Option<u16>)> = None;
        for (f, c, t) in v {
            crate::apart::go_on_at(f)?;
            // A picture says the error it is for the formulas: leaving that as it was keeps it.
            if l.sheets[i].cell(f, c).is_some_and(|x| x.vm().is_some() && l.raw(&l.sheets[i], x) == t) {
                continue;
            }
            let style = l.sheets[i].style(f, c);
            if let Some((_, _, x, e)) = last.as_ref().filter(|u| u.1 == style && u.0 == t) {
                r.push((f, c, Some(x.clone()), *e));
                continue;
            }
            let (x, fmt) = self.read(l, i, f, c, &t)?;
            let mut e = self.typed_look(l, i, (f, c), x.formula.as_deref().unwrap_or(""), fmt)?;
            if self.csv.is_some() {
                e = Some(0);
            }
            // A formula says something else in each cell.
            last = (!t.starts_with('=')).then(|| (t, style, x.clone(), e));
            r.push((f, c, Some(x), e));
        }
        if r.is_empty() {
            return Ok(());
        }
        let rows: Vec<u32> = r.iter().map(|x| x.0).collect();
        self.change(l, i, r, focus)?;
        self.heights(l, i, rows);
        Ok(())
    }
    pub fn delete(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<()> {
        self.delete_by(l, i, r, 1 << 20)
    }
    /// So many cells at a time. To undo more than those the whole sheet is kept, that is there already:
    /// each one with its place would take several times as much.
    pub(crate) fn delete_by(&mut self, l: &mut Workbook, i: usize, r: Range, most: usize) -> R<()> {
        let h = &l.sheets[i];
        let used = h.in_use(r);
        if self.in_bulk(l, i, used, true) {
            let links = self.links_change(l, i, r, false);
            return self.whole(l, (i, r), |s, l| {
                s.lay_nothing(l, i, used)?;
                if links { s.put_links(l, i, &[r], vec![]) } else { Ok(()) }
            });
        }
        let plain = self.csv.is_none() && l.changes.is_none() && l.sheets.iter().all(|h| h.arrays.is_empty() && h.data_tables.is_empty());
        if plain && h.num_cells() > most && h.in_range(r).nth(most).is_some() {
            let (mut pieces, mut n, mut f0) = (vec![], 0, r.f0);
            for x in h.rows.iter().filter(|x| x.num >= r.f0 && x.num <= r.f1) {
                if n > 0 && n + x.len() > most && x.num > f0 {
                    pieces.push(Range { f0, f1: x.num - 1, ..r });
                    (f0, n) = (x.num, 0);
                }
                n += x.len();
            }
            pieces.push(Range { f0, ..r });
            if pieces.len() > 1 {
                return self.whole(l, (i, r), |s, l| {
                    for r in pieces {
                        s.unrecorded(|s| s.delete_by(l, i, r, usize::MAX))?;
                    }
                    Ok(())
                });
            }
        }
        let v: Vec<_> = h.in_range(r).filter(|(f, c)| (c.kind != Kind::Blank || c.formula) && !h.filtered(*f)).map(|(f, c)| (f, c.col as u32, Some(Content::empty()), None)).collect();
        self.empty(l, i, v, r, &[r])
    }
    /// Empties those cells. A link is of the text there was, and goes with it.
    pub(crate) fn empty(&mut self, l: &mut Workbook, i: usize, v: Vec<crate::cells::Change>, focus: Range, of: &[Range]) -> R<()> {
        // What a filter hides stays.
        let of: Vec<Range> = of.iter().copied().filter(|r| self.links_change(l, i, *r, false) && !l.sheets[i].has_filtered(r.f0, r.f1)).collect();
        if of.is_empty() {
            return self.change(l, i, v, focus);
        }
        self.whole(l, (i, focus), |s, l| {
            s.unrecorded(|s| s.change(l, i, v, focus))?;
            s.put_links(l, i, &of, vec![])
        })
    }
    pub(crate) fn content(l: &Workbook, i: usize, f: u32, c: u32) -> Content {
        let h = &l.sheets[i];
        let Some(x) = h.cell(f, c) else { return Content::empty() };
        let mut array = Fills::One;
        if let Some(a) = h.array(f, c) {
            if a.anchor() != (f, c) {
                return Content { covered: true, ..Content::empty() };
            }
            array = if a.is_dynamic() { Fills::Dynamic } else { Fills::Fixed(a.range.f1 - a.range.f0 + 1, a.range.c1 - a.range.c0 + 1) };
        }
        Content {
            array,
            covered: false,
            value: if !x.formula || x.misnamed() { crate::eval::cell_value(l, h, f, c) } else { Value::Empty },
            shared: x.kept(),
            formula: if x.formula { h.formula(f, c) } else { None },
        }
    }

    /// The same for a cell copied with the rest of `r`: what an array leaves out are its values.
    pub(crate) fn copied(l: &Workbook, i: usize, r: Range, f: u32, c: u32) -> Content {
        let mut x = Self::content(l, i, f, c);
        // Data tables stay where they are: of them go the results.
        if x.array != Fills::One && x.formula.is_none() || x.covered && l.sheets[i].data_tables.iter().any(|t| t.range.contains(f, c)) {
            return Content::from_value(crate::eval::cell_value(l, &l.sheets[i], f, c));
        }
        if x.covered && !l.sheets[i].array(f, c).is_some_and(|a| r.contains(a.range.f0, a.range.c0)) {
            return Content::from_value(crate::eval::cell_value(l, &l.sheets[i], f, c));
        }
        if let Fills::Fixed(rows, cols) = x.array {
            x.array = Fills::Fixed(rows.min(r.f1 - f + 1), cols.min(r.c1 - c + 1));
        }
        x
    }

    // ---------- Copy, paste and fill ----------

    pub fn copy(l: &Workbook, i: usize, r: Range, text: String, cut: bool) -> Clipboard {
        Clipboard { cells: Self::cells_of(l, i, r, cut), ..Self::copy_but_cells(l, i, r, text, cut) }
    }
    /// The same, taking the cells from `l`, which stays as it is, only when they are pasted.
    pub fn copy_later(l: &Arc<Workbook>, i: usize, r: Range, text: String, cut: bool) -> Clipboard {
        Clipboard { later: Some((l.clone(), i, r)), ..Self::copy_but_cells(l, i, r, text, cut) }
    }
    fn cells_of(l: &Workbook, i: usize, r: Range, cut: bool) -> Vec<CopiedCell> {
        let h = &l.sheets[i];
        let cell = |f: u32, k: u32, c: &Cell| (k, c.col as u32 - r.c0, c.style, Self::copied(l, i, r, f, c.col as u32), crate::eval::cell_value(l, h, f, c.col as u32));
        if !cut && h.has_filtered(r.f0, r.f1) {
            // Only what is visible, together.
            let view: HashMap<u32, u32> = (r.f0..=r.f1.min(h.used.0)).filter(|f| !h.filtered(*f)).zip(0..).collect();
            return h.in_range(r).filter_map(|(f, c)| Some((f, *view.get(&f)?, c))).take(MAX_CELLS as usize).map(|(f, k, c)| cell(f, k, c)).collect();
        }
        h.in_range(r).take(MAX_CELLS as usize).map(|(f, c)| cell(f, f - r.f0, c)).collect()
    }
    fn copy_but_cells(l: &Workbook, i: usize, r: Range, text: String, cut: bool) -> Clipboard {
        let h = &l.sheets[i];
        if !cut && h.has_filtered(r.f0, r.f1) {
            // Only what is visible, together.
            let view: HashMap<u32, u32> = (r.f0..=r.f1.min(h.used.0)).filter(|f| !h.filtered(*f)).zip(0..).collect();
            let n = (view.len() as u32).max(1);
            // The rows together that are seen, and where they get to.
            let mut runs: Vec<(u32, u32, u32)> = vec![];
            let mut seen: Vec<_> = view.iter().map(|x| (*x.0, *x.1)).collect();
            seen.light_sort();
            let apart = Some((seen.iter().map(|x| x.0).collect(), vec![]));
            for (f, k) in seen {
                match runs.last_mut() {
                    Some(x) if x.1 + 1 == f => x.1 = f,
                    _ => runs.push((f, f, k)),
                }
            }
            let spans = runs;
            let runs: Vec<_> = spans.iter().map(|&(a, b, k)| crate::carried_rules::Spread { from: Range { f0: a, f1: b, ..r }, to: Range { f0: r.f0 + k, f1: r.f0 + k + b - a, ..r }, transpose: false }).collect();
            let carries = crate::carried_rules::CellRules::gathered(h, &runs);
            let notes = h.comments.range((r.f0, 0)..=(r.f1, u32::MAX)).filter(|x| r.contains(x.0 .0, x.0 .1)).filter_map(|x| Some((*view.get(&x.0 .0)?, x.0 .1 - r.c0, CopiedNote::of(h, x)))).collect();
            let links = crate::links::copied_rows(h, r, &|a, b| {
                let some = spans.get(spans.partition_point(|s| s.1 < a)..spans.partition_point(|s| s.0 <= b))?;
                let (x, y) = (some.first()?, some.last()?);
                Some((x.2 + a.max(x.0) - x.0, y.2 + b.min(y.1) - y.0))
            });
            return Clipboard { text, cut, sheet: i, range: Range { f1: r.f0 + n - 1, ..r }, mark: r, cells: vec![], later: None, merged: vec![], links, notes, rules: vec![], carries, apart, under: Under::of(h, r.f0, r.f1) };
        }
        let merged = h.merged.iter().filter(|m| crate::areas::inside(**m, r)).map(|m| Range { f0: m.f0 - r.f0, f1: m.f1 - r.f0, c0: m.c0 - r.c0, c1: m.c1 - r.c0 }).collect();
        let notes = h.comments.range((r.f0, 0)..=(r.f1, u32::MAX)).filter(|x| r.contains(x.0.0, x.0.1)).map(|x| (x.0 .0 - r.f0, x.0 .1 - r.c0, CopiedNote::of(h, x))).collect();
        let mut rules = vec![];
        for v in &h.validations {
            let corner = (v.ranges.iter().map(|g| g.f0).min().unwrap_or(0), v.ranges.iter().map(|g| g.c0).min().unwrap_or(0));
            rules.extend(v.ranges.iter().filter_map(|g| crate::areas::intersect(*g, r)).map(|g| (g, corner, v.clone())));
        }
        Clipboard { text, cut, sheet: i, range: r, mark: r, cells: vec![], later: None, merged, links: crate::links::copied(h, r), notes, rules, carries: crate::carried_rules::CellRules::of(h, r), apart: None, under: Under::of(h, r.f0, r.f1) }
    }
    /// Pastes what was copied with formulas and formats. Returns the cells written.
    pub fn paste(&mut self, l: &mut Workbook, i: usize, en: Range, what: &Clipboard, values: bool) -> R<Range> {
        self.pasted_in_tables(l, i, en, |s, l| s.paste_only(l, i, en, what, values))
    }
    fn paste_only(&mut self, l: &mut Workbook, i: usize, en: Range, what: &Clipboard, values: bool) -> R<Range> {
        let (o, id) = (what.range, self.id);
        let whole = (o.f1 - o.f0 == MAX_ROWS - 1, o.c1 - o.c0 == MAX_COLS - 1);
        let h = &l.sheets[what.sheet.min(l.sheets.len() - 1)];
        let (mut al, mut an) = (
            if whole.0 { h.used.0.max(1) } else { o.f1 - o.f0 + 1 },
            if whole.1 { h.used.1.max(1) } else { o.c1 - o.c0 + 1 },
        );
        // A target that is a multiple of what was copied is filled entirely. A whole row goes once,
        // however many of its columns are used.
        let times = |a: u32, b: u32, n: u32, whole: bool| if !what.cut && !whole && (b - a + 1).is_multiple_of(n) && b - a < 100_000 { (b - a + 1) / n } else { 1 };
        let (vf, vc) = (times(en.f0, en.f1, al, whole.0), times(en.c0, en.c1, an, whole.1));
        // It takes the place of all that the row had there.
        let used = l.sheets[i].used;
        let to_merged = (al, an) == (1, 1) && l.sheets[i].merged.iter().any(|m| crate::areas::inside(*m, en));
        let plain = self.plain_source(what).filter(|_| !to_merged && area(&Range { f1: o.f0 + al - 1, c1: o.c0 + an - 1, ..o }).max(area(&en)) >= crate::bulk::MANY);
        let cells = if plain.is_some() { Default::default() } else { what.all_cells() };
        // The empty cells with a look of their own, below what is written, go too if they fit.
        let own = match plain {
            Some(h) => h.in_range(o).fold((0, 0), |a, (f, c)| (a.0.max(f - o.f0 + 1), a.1.max(c.col as u32 - o.c0 + 1))),
            None => cells.iter().fold((0, 0), |a, c| (a.0.max(c.0 + 1), a.1.max(c.1 + 1))),
        };
        let own = (own.0.min(MAX_ROWS.saturating_sub(en.f0)), own.1.min(MAX_COLS.saturating_sub(en.c0)));
        let more = (if whole.0 { al.max(own.0).max(used.0.saturating_sub(en.f0)) } else { al }, if whole.1 { an.max(own.1).max(used.1.saturating_sub(en.c0)) } else { an });
        // One of those cells may be at the end of the sheet: what is between is not filled with the look of the column,
        // that would be a cell in each row.
        let mut near = u32::MAX;
        if more.0 as u64 * more.1 as u64 * vf as u64 * vc as u64 <= MAX_CELLS {
            if whole.0 && more.0 - al > FAR {
                near = al;
            }
            (al, an) = more;
        }
        let total = al as u64 * an as u64 * vf as u64 * vc as u64;
        let end = (en.f0 as u64 + al as u64 * vf as u64 - 1, en.c0 as u64 + an as u64 * vc as u64 - 1);
        if end.0 >= MAX_ROWS as u64 || end.1 >= MAX_COLS as u64 {
            return Err("No cabe en la hoja".into());
        }
        let dest = Range { f0: en.f0, c0: en.c0, f1: end.0 as u32, c1: end.1 as u32 };
        let unseen = Self::unseen(&l.sheets[i], dest, what, al);
        let plain = plain.filter(|_| unseen.is_empty() && self.in_bulk(l, i, dest, true));
        if total > MAX_CELLS && plain.is_none() {
            return Err("Son demasiadas celdas de una vez".into());
        }
        // The ones that were going to be laid at once, if they cannot be after all.
        let cells = if cells.is_empty() && plain.is_none() { what.all_cells() } else { cells };
        let de: HashMap<(u32, u32), (u16, &Content, &Value)> = cells.iter().map(|c| ((c.0, c.1), (c.2, &c.3, &c.4))).collect();
        let mut v = Vec::with_capacity(cells.len());
        for f in (dest.f0..=dest.f1).filter(|f| plain.is_none() && !unseen.contains(f)) {
            for c in dest.c0..=dest.c1 {
                let k = ((f - dest.f0) % al, (c - dest.c0) % an);
                let (e, mut x, value) = match de.get(&k) {
                    Some((e, x, v)) => (*e, (*x).clone(), (*v).clone()),
                    None if k.0 >= near && l.sheets[i].cell(f, c).is_none() => continue,
                    None => match what.blank(k, &l.sheets[i], f, c, !values) {
                        Some(e) => (e, Content::empty(), Value::Empty),
                        None => continue,
                    },
                };
                if !what.cut {
                    let from = what.source(k);
                    let (df, dc) = (f as i64 - from.0 as i64, c as i64 - from.1 as i64);
                    x.formula = x.formula.map(|t| functions::shift(&t, df, dc));
                }
                if values && (x.formula.is_some() || x.covered) {
                    x = Content::from_value(value);
                }
                v.push((f, c, Some(x), (!values).then_some(e)));
            }
        }
        // The merged cells that come with it, in each repetition.
        let brings: Vec<Range> = if values || self.is_csv() {
            vec![]
        } else {
            (0..vf).flat_map(|a| (0..vc).map(move |b| (dest.f0 + a * al, dest.c0 + b * an))).flat_map(|(f, c)| what.merged.iter().map(move |m| Range { f0: m.f0 + f, f1: m.f1 + f, c0: m.c0 + c, c1: m.c1 + c })).filter(|m| crate::areas::inside(*m, dest) && !unseen.contains(&m.f0)).collect()
        };
        if !what.cut {
            let notes = !values && !self.is_csv() && !what.notes.is_empty();
            let rules = if values { Default::default() } else { self.pasted_rules(l, i, what, dest, false) };
            let linked = !values && self.links_change(l, i, dest, !what.links.is_empty());
            // One cell repeated in all of a merged one is written once in it.
            let below = Self::below_one(&l.sheets[i], dest, (al, an));
            v.iter_mut().filter(|x| below.contains(&(x.0, x.1))).for_each(|x| x.2 = Some(Content::empty()));
            let mut over = if self.is_csv() { vec![] } else { Self::may_hide(&l.sheets[i], dest, (al, an) != (1, 1) || (vf, vc) == (1, 1)) };
            over.retain(|m| !brings.contains(m));
            let as_it_comes = plain.is_some() || !brings.is_empty() || notes || linked || !rules.is_empty();
            if !as_it_comes && over.is_empty() {
                self.change(l, i, v, dest)?;
            } else {
                self.whole(l, (i, dest), |s, l| {
                    match plain {
                        Some(h) => s.lay_pasted(l, i, dest, h, what, (al, an), near, values)?,
                        None => drop(s.change_unrecorded(l, vec![(i, v)])?),
                    }
                    s.unmerge_hiding(l, i, dest, &over);
                    if as_it_comes {
                        s.merge_pasted(l, i, dest, brings)?;
                    }
                    if notes {
                        s.bring(l, i, dest, what, false, (true, false))?;
                    }
                    if linked {
                        s.bring_links(l, i, dest, what, false, false)?;
                    }
                    s.put_rules(l, i, rules)
                })?;
            }
            self.heights_since(l, i, dest.f0..=dest.f1, id);
            return Ok(dest);
        }
        // Move: the formulas that used those cells follow them to their new place.
        let (df, dc) = (dest.f0 as i64 - o.f0 as i64, dest.c0 as i64 - o.c0 as i64);
        if (df, dc) == (0, 0) && what.sheet == i {
            return Ok(dest);
        }
        let h = &l.sheets[i];
        if h.merged.iter().any(|m| !crate::areas::inside(*m, dest) && crate::areas::intersect(*m, dest).is_some() && !(what.sheet == i && crate::areas::inside(*m, o))) {
            return Err("Cortaría celdas combinadas: sepáralas antes o elige todo su ancho".into());
        }
        if what.sheet == i && h.tables.iter().any(|t| !crate::areas::inside(t.range, o) && (crate::areas::intersect(t.range, o).is_some_and(|x| x.f0 == t.range.f0) || crate::areas::inside(t.range, dest))) {
            return Err("Rompería una tabla: esta operación no se puede hacer aquí".into());
        }
        // What arrives would not be the name of its column.
        if what.sheet == i && h.tables.iter().any(|t| t.header && !crate::areas::inside(t.range, o) && crate::areas::intersect(Range { f1: t.range.f0, ..t.range }, dest).is_some()) {
            return Err(HEADER.into());
        }
        let away = what.sheet != i;
        let from = &l.sheets[what.sheet];
        if away && from.tables.iter().any(|t| crate::areas::intersect(t.range, o).is_some_and(|x| x.f0 == t.range.f0)) {
            return Err("Rompería una tabla: esta operación no se puede hacer aquí".into());
        }
        let name = from.name.clone();
        let op = |own| if away { crate::structure::Op::Send { de: o, df, dc, to: h.name.clone(), own } } else { crate::structure::Op::Move { de: o, df, dc, areas: !self.is_csv() } };
        let (mine, op) = (op(true), op(false));
        let mut all: Vec<(usize, Vec<_>)> = vec![];
        for (j, h) in l.sheets.iter().enumerate() {
            for (f, c, x) in &h.formulas {
                let (f, c) = (*f, *c as u32);
                if j == what.sheet && o.contains(f, c) || j == i && dest.contains(f, c) {
                    continue;
                }
                let own = |t: &str| crate::structure::fix(t, j == what.sheet, &name, &op);
                let new = if let Formula::Own(t) = x { own(t) } else { h.formula(f, c).and_then(|t| own(&t)) };
                let Some(n) = new else { continue };
                let x = Content::rewritten(n);
                match all.last_mut().filter(|t| t.0 == j) {
                    Some(t) => t.1.push((f, c, Some(x), None)),
                    None => all.push((j, vec![(f, c, Some(x), None)])),
                }
            }
        }
        for x in &mut v {
            if let Some(t) = x.2.as_ref().and_then(|x| x.formula.clone()) {
                let n = crate::structure::fix(&t, true, &name, &mine).unwrap_or(t);
                x.2 = x.2.take().map(|x| Content { formula: Some(n), shared: None, covered: false, ..x });
            }
        }
        let origin: Vec<_> = l.sheets[what.sheet].in_range(o).filter(|(f, c)| !(what.sheet == i && dest.contains(*f, c.col as u32))).map(|(f, c)| (f, c.col as u32, Some(Content::empty()), Some(0))).collect();
        all.push((what.sheet, origin));
        all.push((i, v));
        if !away {
            self.moved_cells(l, i, &op, all, dest, dest)?;
            return Ok(dest);
        }
        let used = self.is_used(l, what.sheet, &op)?;
        let (arrive, leave) = (self.sent_rules(l, i, what, dest, &name, &mine), self.emptied_rules(l, what.sheet, o));
        // Merged cells that were there would hide what arrives.
        let merges = !brings.is_empty() || l.sheets[i].merged.iter().any(|m| crate::areas::inside(*m, dest));
        let linked = self.links_change(l, i, dest, !what.links.is_empty());
        if !used && !linked && !merges && what.notes.is_empty() && arrive.is_empty() && leave.is_empty() && (l.changes.is_none() || self.untracked) {
            let photos = self.change_unrecorded(l, all)?;
            self.note_move(l, what.sheet, &op);
            self.record_cells(photos, (i, dest));
            self.heights_since(l, i, dest.f0..=dest.f1.min(dest.f0.saturating_add(5000)), id);
            return Ok(dest);
        }
        self.whole(l, (i, dest), |s, l| {
            s.track_op(l, what.sheet, &op)?;
            s.note_move(l, what.sheet, &op);
            s.untracked(|s| s.change_unrecorded(l, all))?;
            if merges {
                Arc::make_mut(&mut l.sheets[what.sheet]).merged.retain(|m| !crate::areas::inside(*m, o));
                s.k[what.sheet].merged = true;
                s.merge_pasted(l, i, dest, brings)?;
            }
            // Notes and rules go too, before what they name is fixed.
            s.bring(l, i, dest, what, false, (true, false))?;
            s.put_rules(l, i, arrive)?;
            s.put_rules(l, what.sheet, leave)?;
            if linked {
                s.put_links(l, what.sheet, &[o], vec![])?;
                s.bring_links(l, i, dest, what, false, false)?;
            }
            s.unrecorded(|s| {
                what.notes.iter().try_for_each(|(f, c, _)| s.set_comment(l, what.sheet, (o.f0 + f, o.c0 + c), None))
            })?;
            if used { s.carry(l, what.sheet, &op, dest) } else { Ok(()) }
        })?;
        self.heights_since(l, i, dest.f0..=dest.f1.min(dest.f0.saturating_add(5000)), id);
        Ok(dest)
    }
    /// Merged cells that arrive with what is pasted: they replace the ones there were.
    pub(crate) fn merge_pasted(&mut self, l: &mut Workbook, i: usize, dest: Range, brings: Vec<Range>) -> R<()> {
        let h = Arc::make_mut(&mut l.sheets[i]);
        h.merged.retain(|m| !crate::areas::inside(*m, dest));
        if h.merged.iter().any(|m| brings.iter().any(|b| crate::areas::intersect(*m, *b).is_some())) || h.tables.iter().any(|t| brings.iter().any(|b| crate::areas::intersect(t.range, *b).is_some())) {
            return Err("La selección corta otras celdas combinadas".into());
        }
        h.merged.extend(brings);
        self.k[i].merged = true;
        Ok(())
    }
    /// The rows of the target that a filter hides, when a single row is repeated in all of them: they
    /// stay as they are, as in Excel and in LibreOffice. `rows` is how many are pasted each time.
    pub(crate) fn unseen(h: &Sheet, dest: Range, what: &Clipboard, rows: u32) -> std::collections::HashSet<u32> {
        if what.cut || rows != 1 || dest.f0 == dest.f1 || !h.has_filtered(dest.f0, dest.f1) {
            return Default::default();
        }
        (dest.f0..=dest.f1).filter(|f| h.filtered(*f)).collect()
    }
    /// Text from another program: rows with tabs.
    pub fn paste_text(&mut self, l: &mut Workbook, i: usize, en: (u32, u32), t: &str) -> R<Range> {
        let rows = crate::csv::table(t, b'\t');
        // One that cannot be is left as text.
        rows.iter().flatten().for_each(|t| drop(self.name_books(l, std::iter::once(&**t))));
        let mut v = vec![];
        for (f, row) in rows.into_iter().enumerate() {
            for (c, t) in row.into_iter().enumerate() {
                let (f, c) = (en.0.saturating_add(f as u32), en.1.saturating_add(c as u32));
                let figure = if self.csv.is_none() && !l.styles.format(l.sheets[i].style(f, c)).is_text() && !input::loses_digits(&t) { input::plain_figure(&t, false) } else { None };
                let t = figure.unwrap_or(t);
                let broken = t.starts_with('=') && self.read(l, i, f, c, &t).is_err();
                // An account is not a number: it would lose its last figures.
                let long = self.csv.is_none() && input::loses_digits(&t) && !l.styles.format(l.sheets[i].style(f, c)).is_text() && input::typed(&t, 0., false).is_some();
                v.push((f, c, if broken || long { format!("'{t}") } else { t }));
            }
        }
        let r = bbox(v.iter().map(|x| (x.0, x.1))).unwrap_or(Range::single(en.0, en.1));
        let over = Self::may_hide(&l.sheets[i], r, true);
        if over.is_empty() {
            self.write(l, i, v)?;
            return Ok(r);
        }
        self.whole(l, (i, r), |s, l| {
            s.unrecorded(|s| s.write(l, i, v))?;
            s.unmerge_hiding(l, i, r, &over);
            Ok(r)
        })
    }
    /// Merged cells with more in a range than their first one, which is the only one that is seen: with `inside`,
    /// also those that are whole in it.
    pub(crate) fn may_hide(h: &Sheet, r: Range, inside: bool) -> Vec<Range> {
        h.merged.iter().filter(|m| crate::areas::intersect(**m, r).is_some_and(|x| (x.f1, x.c1) != (m.f0, m.c0)) && (inside || !crate::areas::inside(**m, r))).copied().collect()
    }
    /// Where a single cell is pasted, those that are not seen of the merged cells that are whole there.
    pub(crate) fn below_one(h: &Sheet, r: Range, size: (u32, u32)) -> std::collections::HashSet<(u32, u32)> {
        let all = h.merged.iter().filter(|m| size == (1, 1) && crate::areas::inside(**m, r));
        all.flat_map(|m| (m.f0..=m.f1).flat_map(move |f| (m.c0..=m.c1).map(move |c| (f, c))).filter(move |x| *x != (m.f0, m.c0))).collect()
    }
    /// Takes apart those of them that hide something of what has been written in the range.
    pub(crate) fn unmerge_hiding(&mut self, l: &mut Workbook, i: usize, r: Range, v: &[Range]) {
        let h = &l.sheets[i];
        let hides = |m: &Range| crate::areas::intersect(*m, r).is_some_and(|x| h.in_range(x).any(|(f, c)| (f, c.col as u32) != (m.f0, m.c0) && (c.kind != crate::Kind::Blank || c.formula)));
        let gone: std::collections::HashSet<(u32, u32)> = v.iter().filter(|m| hides(m)).map(|m| (m.f0, m.c0)).collect();
        if !gone.is_empty() {
            Arc::make_mut(&mut l.sheets[i]).merged.retain(|m| !gone.contains(&(m.f0, m.c0)));
            self.k[i].merged = true;
        }
    }
    /// Extends a block up to `until`, which contains it and grows in a single direction.
    pub fn fill_in(&mut self, l: &mut Workbook, i: usize, de: Range, until: Range) -> R<()> {
        let vertical = until.c0 == de.c0 && until.c1 == de.c1;
        if vertical && self.in_bulk(l, i, until, true) {
            return self.fill_down(l, i, de, until);
        }
        if (until.f1 - until.f0 + 1) as u64 * (until.c1 - until.c0 + 1) as u64 > MAX_CELLS {
            return Err("Son demasiadas celdas de una vez".into());
        }
        let way = crate::fill::Way::of(l, i, de, until);
        let mut v = vec![];
        let rules = if l.sheets[i].has_filtered(until.f0, until.f1) { Default::default() } else { self.filled_rules(l, i, &[crate::carried_rules::Spread { from: de, to: until, transpose: false }]) };
        for x in if vertical { de.c0..=de.c1 } else { de.f0..=de.f1 } {
            let pos = |k: u32| if vertical { (k, x) } else { (x, k) };
            let source = |f: u32, c: u32| Self::copied(l, i, Range::single(f, c), f, c);
            let origin: Vec<(Content, u16)> = way.sources.iter().map(|k| (source(pos(*k).0, pos(*k).1), l.sheets[i].style(pos(*k).0, pos(*k).1))).collect();
            let line = if way.filtered { crate::fill::Line::Again } else { crate::fill::Line::of(l, &origin) };
            for &(k, d) in &way.targets {
                let s = way.source(d);
                let o = &origin[s];
                let c = line.at(d).map(Content::from_value).unwrap_or_else(|| {
                    let mut c = o.0.clone();
                    if let Some(t) = &c.formula {
                        c.formula = Some(way.moved(t, s, k));
                    }
                    c
                });
                let (f, q) = pos(k);
                // What the filter hides is not touched.
                if !l.sheets[i].filtered(f) {
                    v.push((f, q, Some(c), Some(o.1)));
                }
            }
        }
        self.change_with_rules(l, i, v, until, rules)
    }
    /// Sorts the rows of the range by one column. Numbers go before texts, and empty ones at the end.
    pub fn sort(&mut self, l: &mut Workbook, i: usize, r: Range, col: u32, descending: bool) -> R<()> {
        self.sort_by(l, i, r, &[(col, descending)], false)
    }

    // ---------- Format ----------

    pub(crate) fn table_styles(&mut self) -> R<&mut Sheets> {
        if self.csv.is_some() {
            return Err("Un CSV no guarda formatos: guárdalo como Excel para dárselos".into());
        }
        if self.styles.is_none() {
            let part = self.workbook_part.clone();
            self.styles = Some(Sheets::open(&mut self.package, &part).map_err(err)?);
        }
        self.styles.as_mut().ok_or_else(String::new)
    }
    /// Style equal to `base` except for that. Creates it if it does not exist.
    pub(crate) fn derive(&mut self, l: &mut Workbook, base: u16, e: &Restyle) -> R<u16> {
        self.theme_for(e.color().into_iter())?;
        let n = self.table_styles()?.derive(base, e)?;
        self.styles_written(l);
        Ok(n)
    }
    /// Keeps the styles in the package and the workbook, if they changed.
    pub(crate) fn styles_written(&mut self, l: &mut Workbook) {
        let Some(t) = self.styles.as_mut().filter(|t| t.is_modified) else { return };
        t.is_modified = false;
        t.forget_said();
        #[cfg(test)]
        STYLES_READ.set(STYLES_READ.get() + 1);
        let (p, b) = (t.part.clone(), t.tree.write());
        l.styles = Arc::new(l.styles.again(&t.tree.root.to_node()));
        self.package.set(&p, b);
    }
    /// Changes the format of a range. `what` says what to change in each cell.
    pub fn style(&mut self, l: &mut Workbook, i: usize, r: Range, what: &dyn Fn(u32, u32) -> Vec<Restyle>) -> R<()> {
        let mut memo = Memo::new();
        self.restyle_runs(l, i, &[r], &|_, f, c| what(f, c));
        // Nearly always there are a few styles, one for each column, and all of them change the same.
        let mut seen: Vec<(u16, Vec<Restyle>, u16)> = vec![];
        let done = self.style_with(l, i, r, &mut |s, _, base, f, c| {
            let what = what(f, c);
            if let Some(x) = seen.iter().find(|x| x.0 == base && x.1 == what) {
                return Ok(x.2);
            }
            let e = s.restyled_unwritten(&mut memo, base, what.clone())?;
            if seen.len() < 32 {
                seen.push((base, what, e));
            }
            Ok(e)
        });
        self.styles_written(l);
        self.restyled.clear();
        done
    }
    /// Style that results from changing another; the ones already seen are not looked for again.
    /// `style_with` writes them all together once it has them: reading them again for each one takes
    /// minutes in a sheet with thousands.
    fn restyled_unwritten(&mut self, memo: &mut Memo, base: u16, what: Vec<Restyle>) -> R<u16> {
        let mut e = base;
        for x in what {
            let k = (e, format!("{x:?}"));
            e = match memo.get(&k) {
                Some(y) => *y,
                None => {
                    self.theme_for(x.color().into_iter())?;
                    let y = self.table_styles()?.derive(e, &x)?;
                    memo.insert(k, y);
                    y
                }
            };
        }
        Ok(e)
    }
    pub(crate) fn restyled(&mut self, l: &mut Workbook, memo: &mut Memo, base: u16, what: Vec<Restyle>) -> R<u16> {
        let e = self.restyled_unwritten(memo, base, what);
        self.styles_written(l);
        e
    }
    /// Style `s` that also says it comes from `base`.
    pub(crate) fn marked(&mut self, l: &mut Workbook, memo: &mut Memo, s: u16, base: u16) -> R<u16> {
        let k = (s, format!("from {base}"));
        if let Some(y) = memo.get(&k) {
            return Ok(*y);
        }
        let y = self.table_styles()?.marked(s, base)?;
        self.styles_written(l);
        memo.insert(k, y);
        Ok(y)
    }
    /// The same with the style of each cell said by a function, from the one it has and its place.
    pub(crate) fn style_with(&mut self, l: &mut Workbook, i: usize, r: Range, new: Restyler<'_>) -> R<()> {
        self.table_styles()?;
        let h = l.sheets[i].clone();
        crate::protection::allowed(&h, crate::protection::Permission::FormatCells)?;
        let (rows, cols) = (r.f1 - r.f0 == MAX_ROWS - 1, r.c1 - r.c0 == MAX_COLS - 1);
        if !rows && !cols {
            if self.in_bulk(l, i, r, false) {
                drop(h);
                self.whole(l, (i, r), |s, l| s.lay_styles(l, i, r, new))?;
                self.heights(l, i, (r.f0..=r.f1.min(r.f0 + 5000)).collect());
                return Ok(());
            }
            if (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 > MAX_CELLS {
                return Err("Son demasiadas celdas de una vez".into());
            }
            let mut v = vec![];
            for f in (r.f0..=r.f1).filter(|f| !h.filtered(*f)) {
                for c in r.c0..=r.c1 {
                    v.push((f, c, None, Some(new(self, l, h.style(f, c), f, c)?)));
                }
            }
            drop(h);
            self.styles_written(l);
            let id = self.id;
            self.change(l, i, v, r)?;
            self.heights_since(l, i, r.f0..=r.f1.min(r.f0 + 5000), id);
            return Ok(());
        }
        self.whole(l, (i, r), |s, l| {
            let mut v = vec![];
            // Also the empty ones with a look, which do not count as used.
            let ends = h.rows.iter().filter_map(|x| h.cells[x.range()].last().map(|c| (x.num, c.col as u32)));
            let ends = ends.fold((r.f0, r.c0), |a, b| (a.0.max(b.0), a.1.max(b.1)));
            let there = Range { f1: ends.0.min(r.f1), c1: ends.1.min(r.c1), ..r };
            let mut taller: std::collections::BTreeSet<u32> = Default::default();
            for (f, c) in h.bare.iter().map(|x| (x.0, x.1 as u32)).filter(|x| r.contains(x.0, x.1) && (rows || !h.filtered(x.0)) && h.cell(x.0, x.1).is_none()) {
                v.push((f, c, None, Some(new(s, l, h.style(f, c), f, c)?)));
            }
            if rows && s.in_bulk(l, i, there, false) {
                s.lay_styles_in_columns(l, i, there, new)?;
                taller.extend(h.in_range(Range { f1: there.f1.min(4999), ..there }).map(|x| x.0));
            } else {
                for (f, c) in h.in_range(r) {
                    v.push((f, c.col as u32, None, Some(new(s, l, c.style, f, c.col as u32)?)));
                }
            }
            if rows {
                // Where a row with its own style crosses the column, a cell is needed; the whole of the
                // row only needs its style.
                for f in h.rows.iter().filter(|f| f.style().is_some()) {
                    if cols {
                        let e = new(s, l, f.style().unwrap_or(0), f.num, MAX_COLS - 1)?;
                        let hm = Arc::make_mut(&mut l.sheets[i]);
                        if let Ok(k) = hm.rows.binary_search_by_key(&f.num, |x| x.num) {
                            hm.rows[k].set_style(Some(e));
                        }
                        s.k[i].rows.entry(f.num).or_default().1 = true;
                        continue;
                    }
                    for c in (r.c0..=r.c1).take(1000).filter(|c| h.cell(f.num, *c).is_none()) {
                        v.push((f.num, c, None, Some(new(s, l, h.style(f.num, c), f.num, c)?)));
                    }
                }
                let mut runs: Vec<(u32, u32, u16)> = vec![];
                let mut c = r.c0;
                while c <= r.c1 {
                    let t = h.col_style(c);
                    let next = h.col_styles.partition_point(|e| e.0 <= c);
                    let end = t.map_or_else(|| h.col_styles.get(next).map_or(r.c1, |x| x.0 - 1), |e| e.1).min(r.c1);
                    let x = new(s, l, t.map_or(0, |e| e.2), 0, c)?;
                    match runs.last_mut() {
                        Some(u) if u.2 == x => u.1 = end,
                        _ => runs.push((c, end, x)),
                    }
                    c = end + 1;
                }
                let hm = Arc::make_mut(&mut l.sheets[i]);
                let mut rest = vec![];
                for e in &hm.col_styles {
                    if e.0 < r.c0 {
                        rest.push((e.0, e.1.min(r.c0 - 1), e.2));
                    }
                    if e.1 > r.c1 {
                        rest.push((e.0.max(r.c1 + 1), e.1, e.2));
                    }
                }
                for t in runs {
                    s.k[i].column((t.0, t.1, None, Some(t.2)));
                    rest.push(t);
                }
                rest.light_sort();
                hm.col_styles = rest;
            } else {
                if r.f1 - r.f0 > 20_000 {
                    return Err("Son demasiadas filas de una vez".into());
                }
                // A row without a style takes that of the columns that go on to the end, and only the
                // others that have one, or the ones before with none, need cells.
                let end = h.col_style(MAX_COLS - 1).filter(|e| e.0 < 1000);
                let usual = end.map_or(0, |e| e.2);
                let mut crossed: Vec<u32> = match end {
                    Some(e) => (0..e.0).collect(),
                    None => h.col_styles.iter().flat_map(|(a, b, _)| (*a..=*b).take(1000)).collect(),
                };
                crossed.retain(|c| h.col_style(*c).map_or(0, |e| e.2) != usual);
                for f in (r.f0..=r.f1).filter(|f| !h.filtered(*f)) {
                    let own = h.rows.binary_search_by_key(&f, |x| x.num).ok().and_then(|k| h.rows[k].style());
                    if own.is_none() {
                        for c in crossed.iter().filter(|c| h.cell(f, **c).is_none()) {
                            v.push((f, *c, None, Some(new(s, l, h.style(f, *c), f, *c)?)));
                        }
                    }
                    let base = own.unwrap_or(usual);
                    let e = new(s, l, base, f, MAX_COLS - 1)?;
                    let hm = Arc::make_mut(&mut l.sheets[i]);
                    match hm.rows.binary_search_by_key(&f, |x| x.num) {
                        Ok(k) => hm.rows[k].set_style(Some(e)),
                        Err(k) => hm.rows.insert(k, Row::new(f, 0, Some(e))),
                    }
                    s.k[i].rows.entry(f).or_default().1 = true;
                }
            }
            s.styles_written(l);
            v.light_sort_by_key(|x| (x.0, x.1));
            v.dedup_by_key(|x| (x.0, x.1));
            taller.extend(v.iter().map(|x| x.0).filter(|f| *f < 5000));
            s.change_unrecorded(l, vec![(i, v)])?;
            s.grow_rows(l, i, taller.into_iter().collect());
            Ok(())
        })
    }
    /// Column width, in pixels, that the program gives. Zero hides them.
    pub fn width(&mut self, l: &mut Workbook, i: usize, c0: u32, c1: u32, w: f32) -> R<()> {
        let r = Range { f0: 0, c0, f1: MAX_ROWS - 1, c1 };
        let w = w.clamp(0., l.styles.widest());
        if self.csv.is_some() {
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.width.set(c0, c1, w);
            h.hold_widths(c0, c1, false);
            return Ok(());
        }
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::FormatColumns)?;
        self.whole(l, (i, r), |s, l| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.width.set(c0, c1, w);
            h.hold_widths(c0, c1, false);
            s.k[i].column((c0, c1, Some(w), None));
            Ok(())
        })
    }
    pub fn height(&mut self, l: &mut Workbook, i: usize, f0: u32, f1: u32, t: f32) -> R<()> {
        let r = Range { f0, c0: 0, f1, c1: MAX_COLS - 1 };
        let t = t.clamp(0., 546.);
        if self.csv.is_some() {
            Arc::make_mut(&mut l.sheets[i]).height.set(f0, f1, t);
            return Ok(());
        }
        if f1 - f0 > 100_000 {
            return Err("Son demasiadas filas de una vez".into());
        }
        crate::protection::allowed(&l.sheets[i], crate::protection::Permission::FormatRows)?;
        self.whole(l, (i, r), |s, l| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            let hides = t == 0. || (f0..=f1).any(|f| h.height.size(f) == 0.);
            h.height.set(f0, f1, t);
            for f in f0..=f1 {
                s.k[i].rows.entry(f).or_default().0 = Some((t, true));
                if let Err(k) = h.fixed_heights.binary_search(&f) {
                    h.fixed_heights.insert(k, f);
                }
            }
            if hides {
                s.count_shown(l);
            }
            Ok(())
        })
    }
    /// If the text no longer fits, the row grows, unless the user gave it a height: after a step,
    /// and undone with it.
    pub(crate) fn heights(&mut self, l: &mut Workbook, i: usize, rows: Vec<u32>) {
        let was = self.grow_rows(l, i, rows);
        if !was.is_empty() {
            let weight = was.len() * 8 + 100;
            self.follows(What::Heights(i, was), weight);
        }
    }
    /// The same after what was done since version `before`. If nothing changed no row grows: it would be
    /// undone with an older step, or never.
    pub(crate) fn heights_since(&mut self, l: &mut Workbook, i: usize, rows: impl Iterator<Item = u32>, before: u64) {
        if self.id != before {
            self.heights(l, i, rows.collect());
        }
    }
    /// The same inside a step that keeps everything. Returns the heights there were.
    pub(crate) fn grow_rows(&mut self, l: &mut Workbook, i: usize, mut rows: Vec<u32>) -> Vec<Tall> {
        let mut was = vec![];
        rows.light_sort();
        rows.dedup();
        // The merged ranges, from the last one to begin: those that each row meets are taken from the end.
        let (first, last) = (rows.first().copied().unwrap_or(0), rows.last().copied().unwrap_or(0));
        let mut coming: Vec<Range> = l.sheets[i].merged.iter().filter(|r| r.f0 <= last && r.f1 >= first).copied().collect();
        coming.sort_unstable_by_key(|r| std::cmp::Reverse(r.f0));
        let mut met: Vec<Range> = vec![];
        for f in rows {
            while let Some(r) = coming.pop_if(|r| r.f0 <= f) {
                met.push(r);
            }
            met.retain(|r| r.f1 >= f);
            let h = &l.sheets[i];
            let current = h.height.size(f) as f32;
            if current == 0. || h.fixed_heights.binary_search(&f).is_ok() {
                continue;
            }
            let mut t = 0f32;
            for c in h.row(f).iter().filter(|c| c.kind != Kind::Blank) {
                let col = c.col as u32;
                match met.iter().find(|r| r.contains(f, col)) {
                    Some(r) if r.f1 > r.f0 => {}
                    Some(r) => t = t.max(crate::reader::auto_height(&l.styles, &l.texts, h, c, h.width.pos(r.c1 + 1) - h.width.pos(r.c0))),
                    None => t = t.max(crate::reader::auto_height(&l.styles, &l.texts, h, c, h.width.size(col))),
                }
            }
            if t > current + 1. {
                was.push((f, h.height.own(f).unwrap_or(USUAL), self.says_height(i, f)));
                Arc::make_mut(&mut l.sheets[i]).height.set(f, f, t);
                self.k[i].rows.entry(f).or_default().0 = Some((t, false));
            }
        }
        was
    }
    /// Merges the cells of the range, or unmerges them if they already are.
    pub fn merge(&mut self, l: &mut Workbook, i: usize, r: Range) -> R<()> {
        self.table_styles()?;
        let h = &l.sheets[i];
        let inside = |m: &Range| m.f0 >= r.f0 && m.f1 <= r.f1 && m.c0 >= r.c0 && m.c1 <= r.c1;
        let any = h.merged.iter().any(&inside);
        if !any && (r.f0, r.c0) == (r.f1, r.c1) {
            return Err("Selecciona varias celdas para combinarlas".into());
        }
        if h.tables.iter().any(|t| t.range.f0 <= r.f1 && t.range.f1 >= r.f0 && t.range.c0 <= r.c1 && t.range.c1 >= r.c0) {
            return Err("Las celdas de una tabla no se pueden combinar".into());
        }
        if !any && h.arrays.wide().any(|a| crate::areas::intersect(a.range, r).is_some()) {
            return Err("Las fórmulas matriciales no pueden ocupar celdas combinadas".into());
        }
        if !any {
            let filled = h.in_range(r).filter(|(_, c)| c.kind != Kind::Blank).count();
            let first_line = h.cell(r.f0, r.c0).is_some_and(|c| c.kind != Kind::Blank);
            if filled > first_line as usize {
                return Err("Al combinar solo quedaría el primer dato: vacía antes las demás celdas".into());
            }
        }
        self.joined(l, |s, l| s.merge_or_not(l, i, r, any))
    }
    /// What is merged inside `r` is now `v`, that does not overlap; nothing else is changed.
    pub(crate) fn put_merged(&mut self, l: &mut Workbook, i: usize, r: Range, v: Vec<Range>) -> R<()> {
        let before = self.id;
        self.put_merged_as_tall(l, i, r, v)?;
        // A long text has now another width to fit in: the row is as tall as it will be when the file is opened.
        let mut rows: Vec<u32> = vec![];
        for (f, _) in l.sheets[i].in_range(r) {
            if rows.last() != Some(&f) {
                rows.push(f);
            }
            if rows.len() > 5000 {
                break;
            }
        }
        self.heights_since(l, i, rows.into_iter(), before);
        Ok(())
    }
    /// The same, with the rows as tall as they are.
    pub(crate) fn put_merged_as_tall(&mut self, l: &mut Workbook, i: usize, r: Range, v: Vec<Range>) -> R<()> {
        self.whole(l, (i, r), |s, l| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.merged.retain(|m| !crate::areas::inside(*m, r));
            if !v.is_empty() && h.merged.iter().any(|m| crate::areas::intersect(*m, r).is_some()) {
                return Err("La selección corta otras celdas combinadas".into());
            }
            h.merged.extend(v);
            s.k[i].merged = true;
            s.unblock(l, i, r);
            Ok(())
        })
    }
    /// Whether what `r` has lets its cells be merged, whatever is written in them.
    pub(crate) fn may_merge(&mut self, h: &Sheet, r: Range) -> R<()> {
        self.table_styles()?;
        if h.tables.iter().any(|t| crate::areas::intersect(t.range, r).is_some()) {
            return Err("Las celdas de una tabla no se pueden combinar".into());
        }
        if h.arrays.wide().any(|a| crate::areas::intersect(a.range, r).is_some()) {
            return Err("Las fórmulas matriciales no pueden ocupar celdas combinadas".into());
        }
        Ok(())
    }
    fn merge_or_not(&mut self, l: &mut Workbook, i: usize, r: Range, any: bool) -> R<()> {
        self.put_merged(l, i, r, if any { vec![] } else { vec![r] })?;
        if !any {
            self.style(l, i, Range::single(r.f0, r.c0), &|_, _| vec![Restyle::HAlign(crate::styles::HAlign::Center)])?;
        }
        Ok(())
    }
    /// Changes the header or footer that comes out on paper.
    pub fn set_header_footer(&mut self, l: &mut Workbook, i: usize, footer: bool, text: &str, number: bool) -> R<()> {
        let t = text.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&&");
        let z = match (t.is_empty(), number) {
            (false, true) => format!("&L{t}&R&P"),
            (false, false) => format!("&C{t}"),
            (true, true) => "&C&P".into(),
            (true, false) => String::new(),
        };
        if z.encode_utf16().count() > 255 {
            return Err("Excel no admite más de 255 caracteres ahí".into());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.sheets[i]).print;
            *(if footer { &mut p.footer } else { &mut p.header }) = z;
            s.k[i].print = true;
            Ok(())
        })
    }
    /// Changes how the sheet comes out on paper.
    pub fn page(&mut self, l: &mut Workbook, i: usize, what: ooxml::paper::Page) -> R<()> {
        use ooxml::paper::{Page, PAPERS};
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            let p = &mut Arc::make_mut(&mut l.sheets[i]).print;
            let rotated = |p: &crate::Print| p.paper.0 > p.paper.1;
            match what {
                Page::Rotated(g) if g != rotated(p) => p.paper = (p.paper.1, p.paper.0),
                Page::Rotated(_) => {}
                Page::Paper(n) => {
                    let k = PAPERS[n as usize % PAPERS.len()];
                    let (a, b) = (k.1 as f32 / 20., k.2 as f32 / 20.);
                    p.paper = if rotated(p) { (b, a) } else { (a, b) };
                }
                Page::Margins(n) => {
                    let k = ooxml::paper::margin_presets(true)[n as usize % 4];
                    let (v, h) = (k.1 as f32 / 20., k.2 as f32 / 20.);
                    p.margin[..4].copy_from_slice(&[h, h, v, v]);
                }
                Page::Fit(a) => {
                    p.fit = a;
                    p.scale = 1.;
                }
                Page::Gridlines(c) => p.gridlines = c,
            }
            s.k[i].print = true;
            Ok(())
        })
    }
    /// Freezes what is above and to the left of that cell; with the first one, nothing.
    pub fn freeze(&mut self, l: &mut Workbook, i: usize, f: u32, c: u32) -> R<()> {
        self.table_styles()?;
        if f > 1000 || c > 100 {
            return Err("Es demasiado para inmovilizarlo".into());
        }
        self.whole(l, (i, Range::single(f, c)), |s, l| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.frozen = (f, c);
            h.division = (0., 0.);
            s.k[i].frozen = true;
            Ok(())
        })
    }

    // ---------- Save ----------

    /// Moves into the package what has been recorded so far.
    pub(crate) fn dump(&mut self, l: &Workbook) -> R<()> {
        self.prepare_dump(l)?;
        for i in 0..self.parts.len() {
            self.write_sheet(l, i)?;
        }
        if self.compute {
            crate::structure::request_calc(&mut self.package, &self.workbook_part).map_err(err)?;
        }
        Ok(())
    }
    /// What goes before writing the sheets: the parts of what is over them.
    pub(crate) fn prepare_dump(&mut self, l: &Workbook) -> R<()> {
        self.package.refresh();
        self.trust_rows(l);
        self.sync_tables(l)?;
        self.sync_books(l)?;
        self.sync_controls(l)?;
        if std::mem::take(&mut self.fresh) {
            // The first sheet is found by its part: it may have been moved.
            let i = self.parts.iter().position(|p| *p == self.fresh_part).unwrap_or(0);
            self.k[i].all = true;
        }
        self.sync_axes(l);
        Ok(())
    }
    /// All the sheets were read: their parts may be read again, however long they are.
    pub(crate) fn trust_rows(&mut self, l: &Workbook) {
        if l.sheets.iter().any(|h| h.truncated) {
            return;
        }
        let long = l.sheets.iter().map(|h| h.longest()).sum::<u64>() + 6 * l.texts.arena.len() as u64;
        self.package.rows_known((1 << 30) + long);
    }
    /// The text of a big sheet, that is not read whole. `None` if it is not one, or cannot be so.
    fn in_pieces(&mut self, l: &Workbook, i: usize) -> Option<Result<String, ooxml::Error>> {
        // In the tests, any of them goes this way.
        const BIG: u64 = if cfg!(test) { 0 } else { 8 << 20 };
        const SIZE: usize = if cfg!(test) { 3000 } else { 1 << 20 };
        let p = &self.parts[i];
        if self.k[i].moved.is_some() || self.package.changed(p).is_some() || self.package.fingerprint(p)? & 0xFFFF_FFFF < BIG {
            return None;
        }
        self.package.with_part(p, |r| Ok(dump::sheet_from(r, SIZE, l, &l.sheets[i], &self.k[i]))).ok()?
    }
    /// Moves into its part what has been recorded of a sheet.
    pub(crate) fn write_sheet(&mut self, l: &Workbook, i: usize) -> R<()> {
        if self.k[i].empty() || self.put_rows_back(i) {
            return Ok(());
        }
        self.before_writing(l, i)?;
        self.bring_rows(i).map_err(err)?;
        let n = match self.in_pieces(l, i) {
            Some(n) => n,
            None => {
                let s = crate::chunks::into_text(self.package.part(&self.parts[i]).map_err(err)?).map_err(err)?;
                dump::sheet(&s, l, &l.sheets[i], &self.k[i])
            }
        }
        .map_err(err)?;
        self.package.set(&self.parts[i].clone(), n.into_bytes());
        self.stale.touch(&self.parts[i], &self.k[i]);
        self.k[i] = Changes::default();
        Ok(())
    }
    /// What the other parts need for a sheet to be written.
    fn before_writing(&mut self, l: &Workbook, i: usize) -> R<()> {
        if !l.sheets[i].arrays.is_empty() || !l.sheets[i].arrays.left.is_empty() {
            self.mark_fresh(i, &l.sheets[i]);
            if l.sheets[i].arrays.iter().any(|a| a.is_dynamic()) {
                self.k[i].dynamic = crate::metadata::dynamic_index(&mut self.package, &self.workbook_part).map_err(err)?;
            }
        }
        if !self.k[i].rows.is_empty() || !self.k[i].cols.is_empty() {
            self.free_objects(l, i, None, |_| true)?;
        }
        Ok(())
    }
    /// The rows of a big sheet, compressed as they are written: they are many times what the sheet takes
    /// in memory, and they only go to the file. Its part is left without them, and what has been recorded
    /// goes on recorded: [`Editor::file`] leaves the part as it was. `None`: it is written whole.
    fn write_apart(&mut self, l: &Workbook, i: usize) -> R<Option<Apart>> {
        // In the tests, any of them goes this way.
        const BIG: (usize, u64) = if cfg!(test) { (0, 0) } else { (100_000, 8 << 20) };
        const SIZE: usize = if cfg!(test) { 3000 } else { 1 << 20 };
        let (h, name) = (&l.sheets[i], self.parts[i].clone());
        #[cfg(test)]
        if TOGETHER.get() {
            return Ok(None);
        }
        // The tracked changes say what the parts have.
        if l.changes.as_ref().is_some_and(|t| !t.is_idle()) || self.k[i].empty() || self.k[i].moved.is_some() || self.parts.iter().filter(|p| **p == name).count() > 1 {
            return Ok(None);
        }
        let all = self.k[i].all;
        let mut long = || match self.package.changed(&name) {
            Some(b) => b.len() as u64,
            None => self.package.fingerprint(&name).unwrap_or(0) & 0xFFFF_FFFF,
        };
        if if all { h.num_cells() < BIG.0 } else { long() < BIG.1 } {
            return Ok(None);
        }
        self.before_writing(l, i)?;
        let mut rows = ooxml::Packer::default();
        let k = &self.k[i];
        let mut out = |x: &str| rows.push(x.as_bytes());
        let shell = if all {
            let s = crate::chunks::into_text(self.package.part(&name).map_err(err)?).map_err(err)?;
            Some(dump::pieces_of(&s, l, h, k, &mut out))
        } else {
            self.package.with_part(&name, |r| Ok(dump::pieces_from(r, SIZE, l, h, k, &mut out))).ok().flatten()
        };
        let Some(shell) = shell.transpose().map_err(err)?.filter(|s| dump::rows_at(s.as_bytes()).is_some()) else { return Ok(None) };
        let was = self.package.changes.get(&crate::later::key(&name)).cloned();
        self.package.set(&name, shell.into_bytes());
        self.stale.touch(&name, &self.k[i]);
        Ok(Some(Apart { i, name, was, rows: Some(rows) }))
    }
    /// Another editor with the same to save, for doing it in another thread while this one goes on
    /// changing. It cannot undo. `None` if it cannot be made.
    /// Every field is written here: of a new one it has to be decided whether what is saved needs it.
    pub fn fork(&self) -> Option<Editor> {
        Some(Editor {
            package: self.package.fork()?,
            drawn: 0,
            csv: self.csv.clone(),
            from_csv: self.from_csv.clone(),
            fresh: self.fresh,
            fresh_part: self.fresh_part.clone(),
            plain_parts: self.plain_parts,
            parts: self.parts.clone(),
            workbook_part: self.workbook_part.clone(),
            k: self.k.clone(),
            unselected: self.unselected,
            styles: self.styles.clone(),
            compute: self.compute,
            tables_dirty: self.tables_dirty,
            books_dirty: self.books_dirty,
            computed: self.computed,
            stale: self.stale.clone(),
            unknown: self.unknown.clone(),
            copied: self.copied.clone(),
            charts: Default::default(),
            equations: self.equations.clone(),
            shots: self.shots.clone(),
            cameras: self.cameras,
            lost_cameras: vec![],
            rules_left: self.rules_left,
            id: self.id,
            next: self.next,
            saved: self.saved,
            moves: self.moves,
            // Only for changing and computing.
            graph: None,
            #[cfg(test)]
            one_by_one: false,
            pending_graph: None,
            done: vec![],
            undone: vec![],
            within: 0,
            wrote: Default::default(),
            moving: false,
            in_tables: false,
            resized: vec![],
            were: None,
            cut: vec![],
            renaming: false,
            restyled: Default::default(),
            gathering: false,
            watching: vec![],
            moved: vec![],
            serial: 0,
            in_group: None,
            late: Default::default(),
            computing: false,
            untracked: false,
            grown: None,
            // The tracked changes go in the workbook. This is who makes the next one.
            author: self.author.clone(),
        })
    }
    /// The file with all the changes, or without the tracked ones if they could not be read again: then
    /// it says so, and whoever asks for it has to tell it with [`crate::changes::LEFT_OUT`].
    pub fn bytes_or_without<T>(&mut self, l: &Workbook, then: impl Fn(&[u8]) -> T) -> R<(Vec<u8>, T, bool)> {
        match self.bytes_and(l, &then) {
            Err(e) if e == crate::changes::UNREADABLE => {
                let mut l = l.clone();
                l.changes = None;
                self.bytes_and(&l, then).map(|(b, t)| (b, t, true))
            }
            r => r.map(|(b, t)| (b, t, false)),
        }
    }
    /// The file with all the changes, already checked.
    pub fn bytes(&mut self, l: &Workbook) -> R<Vec<u8>> {
        // In the tests, whatever is saved has to be the same from another thread.
        #[cfg(test)]
        let other = self.fork().map(|e| e.into_bytes(l));
        let b = self.bytes_and(l, |_| ()).map(|x| x.0);
        #[cfg(test)]
        assert!(other.is_none_or(|o| o == b), "another file from a fork");
        b
    }
    /// The same, giving the file to `then` while it is still being checked: whatever comes of it
    /// is only returned if the file is right.
    pub fn bytes_and<T>(&mut self, l: &Workbook, then: impl Fn(&[u8]) -> T) -> R<(Vec<u8>, T)> {
        if let Some(c) = &self.csv {
            let b = c.write(l, 0);
            let t = then(&b);
            return Ok((b, t));
        }
        let b = self.file(l)?;
        match Self::check(b, l, &then) {
            Err(e) if e != crate::changes::UNREADABLE => {
                // In another one: if it is not enough, the next time has to fail as well.
                let mut again = self.fork().ok_or_else(|| e.clone())?;
                again.write_all_results(l);
                let made = Self::check_again(again.file(l)?, l, then).map_err(|_| e)?;
                self.write_all_results(l);
                Ok(made)
            }
            r => r,
        }
    }
    /// Changes a cell without anything else knowing, for the tests of whoever saves: there should be no other
    /// way to have a file that does not say the same as the workbook.
    #[doc(hidden)]
    pub fn spoil(l: &mut Workbook, i: usize, from: (u32, u32), to: (u32, u32)) {
        let h = Arc::make_mut(&mut l.sheets[i]);
        let Some(x) = h.cell(from.0, from.1).copied() else { return };
        if let Some(c) = h.cell_mut(to.0, to.1) {
            (c.kind, c.datum) = (x.kind, x.datum);
        }
    }
    /// The same with a formula, and what it gives.
    #[cfg(test)]
    pub(crate) fn spoil_formula(l: &mut Workbook, i: usize, at: (u32, u32), t: &str, gives: f64) {
        let h = Arc::make_mut(&mut l.sheets[i]);
        let c = *h.cell(at.0, at.1).unwrap();
        h.set_many(vec![(at.0, at.1, Some(Cell { kind: Kind::Num, datum: gives.to_bits(), ..c }), Some(crate::Formula::Own(t.into())))]);
    }
    /// Every result goes to the file as it is here, and not only those known to have changed: what is
    /// tried when the file does not say the same as the workbook.
    fn write_all_results(&mut self, l: &Workbook) {
        for (h, k) in l.sheets.iter().zip(&mut self.k) {
            h.formulas.iter().for_each(|x| k.cells.add((x.0, x.1 as u32), VALUE));
            h.arrays.wide().for_each(|a| k.cells.add_rect(a.range, VALUE));
        }
        self.compute = true;
    }
    /// The file as it is written, still to be checked.
    pub(crate) fn file(&mut self, l: &Workbook) -> R<Arc<Vec<u8>>> {
        let (fresh, mut apart) = (self.fresh, vec![]);
        let b = self.file_with(l, &mut apart);
        for x in apart {
            let key = crate::later::key(&x.name);
            match x.was {
                Some(was) => self.package.changes.insert(key, was),
                None => self.package.changes.remove(&key),
            };
            self.fresh |= fresh && self.k[x.i].all;
            self.k[x.i].all = false;
        }
        b
    }
    /// A sheet seen by pages, or no longer, says so even with nothing else to save.
    fn sync_page_view(&mut self, l: &Workbook) {
        for (i, h) in l.sheets.iter().enumerate().take(self.parts.len()) {
            let Some(place) = l.place_of(h).filter(|_| self.k[i].empty()) else { continue };
            // It is said before the cells.
            let head = self.package.with_part(&self.parts[i], |r| {
                let mut b = vec![];
                let _ = std::io::Read::read_to_end(&mut std::io::Read::take(r, 16 << 10), &mut b);
                Ok(b)
            });
            let Ok(head) = head else { continue };
            let was = memchr::memmem::find(&head, b"sheetView ").is_some_and(|a| head[a..].split(|c| *c == b'>').next().is_some_and(|t| memchr::memmem::find(t, b"pageLayout").is_some()));
            self.k[i].view |= was != place.paged;
        }
    }
    fn file_with(&mut self, l: &Workbook, apart: &mut Vec<Apart>) -> R<Arc<Vec<u8>>> {
        self.prepare_dump(l)?;
        self.sync_page_view(l);
        for i in 0..self.parts.len() {
            match self.write_apart(l, i)? {
                Some(x) => apart.push(x),
                None => self.write_sheet(l, i)?,
            }
        }
        if self.compute {
            crate::structure::request_calc(&mut self.package, &self.workbook_part).map_err(err)?;
        }
        let mend = self.unselected || l.warnings.iter().any(|a| a == crate::DAMAGED);
        // The parts written apart go back to what they said of it: they are looked at again the next time.
        self.unselected = self.open_on(l.active, mend)? && !apart.is_empty();
        self.refresh_charts(l)?;
        self.refresh_cameras(l)?;
        self.refresh_linked_texts(l)?;
        // If the list cannot be put right, the file is as good as it was.
        let _ = ooxml::untyped::say_types(&mut self.package);
        // What has been deleted stays here, for undo, and not in the file.
        let kept = self.package.changes.clone();
        self.pair_equations(l);
        if let Ok(Some((part, texts))) = self.without_old_texts(l) {
            self.package.set(&part, texts);
        }
        // The same with these: without the list right, the file is as good as it was.
        let _ = self.without_chart_names(l);
        // The last thing: they say what the other parts are.
        let changes = crate::changes::save(&mut self.package, &self.workbook_part, &self.parts, l);
        let b = changes.and_then(|_| {
            self.package.write_linked_filling(&mut |n, b| {
                let n = crate::later::key(n);
                apart.iter_mut().find(|x| crate::later::key(&x.name) == n)?.whole(b)
            })
        });
        self.package.changes = kept;
        Ok(Arc::new(b.map_err(err)?))
    }
    /// The same from one that is not needed after: what it has written goes away before the file is
    /// read again, and the biggest sheet is not twice in memory.
    pub fn into_bytes(mut self, l: &Workbook) -> R<Vec<u8>> {
        if self.csv.is_some() {
            return self.bytes_and(l, |_| ()).map(|x| x.0);
        }
        // It has the same parts as this one, and not what is written now.
        let again = self.fork();
        let b = self.file(l)?;
        drop(self);
        match Self::check(b, l, |_| ()).map(|x| x.0) {
            Err(e) if e != crate::changes::UNREADABLE => {
                let mut again = again.ok_or_else(|| e.clone())?;
                again.write_all_results(l);
                Self::check_again(again.file(l)?, l, |_| ()).map(|x| x.0).map_err(|_| e)
            }
            r => r,
        }
    }
    /// The same for a copy to be recovered: it is better than none though it does not say the same as the
    /// workbook, if it can be opened.
    pub fn into_copy(self, l: &mut Workbook) -> R<(Vec<u8>, bool)> {
        let again = self.fork();
        self.into_bytes_or_without(l).or_else(|e| {
            let mut again = again.ok_or_else(|| e.clone())?;
            // All that is seen, changed or not.
            for (h, k) in l.sheets.iter().zip(&mut again.k) {
                if h.used.0 > 0 && h.used.1 > 0 {
                    k.cells.add_rect(Range { f0: 0, c0: 0, f1: h.used.0 - 1, c1: h.used.1 - 1 }, dump::CONTENT | dump::STYLE);
                }
            }
            again.compute = true;
            let b = again.file(l)?;
            drop(again);
            Package::from_shared(b.clone()).and_then(|mut q| Workbook::from_package(&mut q, &mut |_| {})).map_err(|_| e)?;
            Ok((Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()), false))
        })
    }
    /// The same, as [`Editor::bytes_or_without`]: if the tracked changes could not be read again they go
    /// first, then it is written, and what was written is read whole.
    pub fn into_bytes_or_without(mut self, l: &mut Workbook) -> R<(Vec<u8>, bool)> {
        if self.csv.is_some() {
            return self.bytes_or_without(l, |_| ()).map(|x| (x.0, x.2));
        }
        let unreadable = |e: &String| e == crate::changes::UNREADABLE;
        let again = self.fork();
        let (b, without) = match self.file(l) {
            Err(e) if unreadable(&e) => {
                l.changes = None;
                (self.file(l)?, true)
            }
            r => (r?, false),
        };
        drop(self);
        match Self::verify(&b, l, |_| ()) {
            Err(e) if unreadable(&e) => {
                l.changes = None;
                Self::check(Self::without_log(b)?, l, |_| ()).map(|x| (x.0, true))
            }
            Err(e) => {
                let mut again = again.ok_or_else(|| e.clone())?;
                again.write_all_results(l);
                Self::check_again(again.file(l)?, l, |_| ()).map(|x| (x.0, without)).map_err(|_| e)
            }
            r => r.map(|()| (Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()), without)),
        }
    }
    /// A file already written, without its tracked changes.
    pub(crate) fn without_log(b: Arc<Vec<u8>>) -> R<Arc<Vec<u8>>> {
        let mut q = Package::from_shared(b).map_err(err)?;
        let w = q.primary().map_err(err)?;
        crate::changes::remove(&mut q, &w);
        q.write_linked().map(Arc::new).map_err(err)
    }
    /// The file, and what comes of it, if reading it gives this workbook.
    fn check<T>(b: Arc<Vec<u8>>, l: &Workbook, then: impl FnOnce(&[u8]) -> T) -> R<(Vec<u8>, T)> {
        let t = Self::verify(&b, l, then)?;
        Ok((Arc::try_unwrap(b).unwrap_or_else(|b| b.to_vec()), t))
    }
    /// The same after writing all the results: with them, a cell with another formula in the file would no
    /// longer be told by what it gives.
    fn check_again<T>(b: Arc<Vec<u8>>, l: &Workbook, then: impl FnOnce(&[u8]) -> T) -> R<(Vec<u8>, T)> {
        let r = Workbook::from_package(&mut Package::from_shared(b.clone()).map_err(err)?, &mut |_| {}).map_err(err)?;
        let other = |(x, y): (&Arc<crate::Sheet>, &Arc<crate::Sheet>)| {
            x.formulas.len() != y.formulas.len() || x.formulas.iter().any(|c| x.formula(c.0, c.1 as u32) != y.formula(c.0, c.1 as u32))
        };
        if l.sheets.iter().zip(&r.sheets).any(other) {
            return Err("other formulas".into());
        }
        drop(r);
        Self::check(b, l, then)
    }
    pub(crate) fn verify<T>(b: &Arc<Vec<u8>>, l: &Workbook, then: impl FnOnce(&[u8]) -> T) -> R<T> {
        // It is read again in full before touching the user's file.
        let check = || -> R<()> {
            let mut q = Package::from_shared(b.clone()).map_err(err)?;
            let r = Workbook::from_package(&mut q, &mut |_| {}).map_err(err)?;
            // One that is not read again would be lost without anybody knowing.
            if crate::changes::is_lost(l, &r) {
                return Err(crate::changes::UNREADABLE.into());
            }
            match distinct(l, &r) {
                Some(d) => Err(format!("La comprobación ha fallado en {d} y no se ha guardado nada")),
                None => Ok(()),
            }
        };
        // Below this a thread is not worth it.
        if b.len() < 256 << 10 {
            check()?;
            Ok(then(b))
        } else {
            std::thread::scope(|s| {
                let h = std::thread::Builder::new().name("check".into()).stack_size(16 << 20).spawn_scoped(s, &check).map_err(|e| e.to_string())?;
                let t = then(b);
                h.join().unwrap_or_else(|p| std::panic::resume_unwind(p)).map(|_| t)
            })
        }
    }
    /// The CSV it came from with the first sheet as it is now, if it came from one.
    pub fn csv_bytes(&self, l: &Workbook) -> Option<Vec<u8>> {
        self.csv.as_ref().or(self.from_csv.as_ref()).map(|c| c.write(l, self.csv_sheet()))
    }
    /// The sheet that goes in it: the one that it brought, wherever it is now.
    pub fn csv_sheet(&self) -> usize {
        self.parts.iter().position(|p| *p == self.fresh_part).unwrap_or(0)
    }
    /// The CSV that is on disk, for a workbook that was one (a recovered copy).
    pub fn set_csv(&mut self, b: Vec<u8>, tabs: bool) {
        self.from_csv = Some(csv::Origin::new(b, tabs));
        // The sheet that goes in it, wherever it is moved to.
        if !self.parts.contains(&self.fresh_part) {
            self.fresh_part = self.parts.first().cloned().unwrap_or_default();
        }
    }
    pub fn was_csv(&self) -> bool {
        self.from_csv.is_some()
    }
    /// It has been made from this one.
    pub(crate) fn read_from(&mut self, o: Option<csv::Origin>) {
        self.from_csv = o;
    }
    /// Whether it was one, and a file with tabs or without them may go on as it.
    pub fn goes_on_as_csv(&self, tabs: bool) -> bool {
        self.from_csv.as_ref().is_some_and(|o| o.has_tabs() == tabs)
    }
    /// What a CSV of this workbook does not keep.
    pub fn csv_losses(&self, l: &Workbook) -> Vec<&'static str> {
        let mut v = vec![];
        if l.sheets.len() > 1 {
            v.push("un CSV solo guarda una hoja");
        }
        if l.sheets.iter().any(|h| !h.formulas.is_empty()) {
            v.push("las fórmulas se guardan como valores");
        }
        let dressed = |e: &crate::styles::Style| e.font != 0 || e.fill.is_some() || e.border != 0;
        // Any workbook has these; more than them is a chart, a picture, a comment...
        let common = |n: &str| ["[content_types].xml", "_rels/", "docprops/", "xl/workbook.xml", "xl/_rels/", "xl/worksheets/sheet", "xl/styles.xml", "xl/theme/", "xl/sharedstrings.xml", "xl/calcchain.xml"].iter().any(|p| n.starts_with(p));
        let more = if self.plain_parts > 0 { self.package.names().count() > self.plain_parts } else { self.package.names().any(|n| !common(n)) };
        if more || l.sheets.iter().any(|h| (0..h.rows.len()).any(|i| h.row_range(i).iter().any(|c| c.style != 0 && dressed(l.styles.style(c.style))))) {
            v.push("los formatos y los gráficos no se guardan");
        }
        if l.sheets.iter().any(|h| !h.merged.is_empty() || !h.validations.is_empty() || !h.conditional.is_empty()) {
            v.push("las celdas combinadas, las reglas de validación y los formatos condicionales no se guardan");
        }
        if l.changes.is_some() {
            v.push("los cambios registrados no se guardan");
        }
        v
    }
    /// That sheet was filled in from outside: it is written whole when saving.
    pub(crate) fn made_anew(&mut self, i: usize) {
        if i > 0 {
            self.k[i].all = true;
            return;
        }
        self.fresh = true;
        self.fresh_part = self.parts[0].clone();
    }
    /// Turns what was a CSV into a workbook, with everything that can be done in one. It counts as the same state:
    /// with no changes before, it has none now.
    pub fn to_excel(&mut self, l: &mut Workbook) -> R<()> {
        let Some(origin) = self.csv.take() else { return Ok(()) };
        let mut q = crate::blank::template(&l.sheets[0].name);
        let mut n = Workbook::from_package(&mut q, &mut |_| {}).map_err(err)?;
        let mut e = Editor::from_package(q).map_err(err)?;
        let mut styles = vec![0u16];
        for i in 1..l.styles.count() {
            let code = l.styles.format(i as u16).code().to_string();
            styles.push(e.derive(&mut n, 0, &Restyle::Format(code))?);
        }
        let mut h = std::mem::take(&mut l.sheets[0]);
        {
            let h = Arc::make_mut(&mut h);
            h.warnings.clear();
            for c in h.cells.iter_mut() {
                c.style = styles.get(c.style as usize).copied().unwrap_or(0);
            }
            h.print = n.sheets[0].print.clone();
        }
        for (a, b, w) in h.width.list() {
            e.k[0].column((a, b - 1, Some(w), None));
        }
        n.sheets[0] = h;
        e.fresh = true;
        e.fresh_part = e.parts[0].clone();
        e.plain_parts = e.package.names().count();
        (e.id, e.next, e.saved) = (self.id, self.next, self.saved);
        e.from_csv = Some(origin);
        *self = e;
        *l = n;
        Ok(())
    }
}

pub(crate) fn bbox(v: impl Iterator<Item = (u32, u32)>) -> Option<Range> {
    v.fold(None, |r: Option<Range>, (f, c)| {
        Some(r.map_or(Range::single(f, c), |r| Range { f0: r.f0.min(f), c0: r.c0.min(c), f1: r.f1.max(f), c1: r.c1.max(c) }))
    })
}

/// The formats of the letters change at the same places.
fn same_runs(a: Option<&[crate::Run]>, b: Option<&[crate::Run]>) -> bool {
    match (a, b) {
        (None, None) => true,
        (a, b) => a.unwrap_or(&[]).iter().map(|r| r.begin).eq(b.unwrap_or(&[]).iter().map(|r| r.begin)),
    }
}

/// Where the arrays begin that do not take the same cells in both sheets, with an error in both as their result.
fn arrays_astray(x: &Sheet, y: &Sheet) -> HashSet<(u32, u32)> {
    let error = |h: &Sheet, p: (u32, u32)| h.cell(p.0, p.1).is_some_and(|c| c.formula && c.kind == Kind::Error);
    let of = |h: &Sheet, other: &Sheet, v: &mut HashSet<(u32, u32)>| {
        for a in h.arrays.wide() {
            let p = a.anchor();
            if other.arrays.covering(p.0, p.1).is_none_or(|b| b.range != a.range) && error(x, p) && error(y, p) {
                v.insert(p);
            }
        }
    };
    let mut v = HashSet::new();
    of(x, y, &mut v);
    of(y, x, &mut v);
    v
}

/// How many rows have something in the longest sheet, if there are arrays that want to know.
fn rows_in_use(l: &Workbook, arrays: &[Pos]) -> Option<u32> {
    (!arrays.is_empty()).then(|| l.sheets.iter().map(|h| h.rows_in_use()).max().unwrap_or(0))
}

/// Each cell once, with the last thing said of it: ranges that are chosen may share some.
fn once(v: Vec<crate::cells::Change>) -> Vec<crate::cells::Change> {
    if v.windows(2).all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1)) || v.windows(2).all(|w| (w[0].1, w[0].0) < (w[1].1, w[1].0)) {
        return v;
    }
    let mut at = std::collections::HashMap::with_capacity(v.len());
    let mut o: Vec<crate::cells::Change> = Vec::with_capacity(v.len());
    for x in v {
        match at.entry((x.0, x.1)) {
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(o.len());
                o.push(x);
            }
            std::collections::hash_map::Entry::Occupied(e) => {
                let k = &mut o[*e.get()];
                (k.2, k.3) = (x.2.or(k.2.take()), x.3.or(k.3));
            }
        }
    }
    o
}

/// Whether two texts say the same. The carriage returns that a formula gives (`CHAR(13)`) are written, and
/// reading leaves them out, as they are not seen.
fn same_text(a: &str, b: &str) -> bool {
    a == b || a.contains('\r') && a.chars().filter(|c| *c != '\r').eq(b.chars().filter(|c| *c != '\r'))
}
/// First difference between what is visible and what has been saved.
fn distinct(a: &Workbook, b: &Workbook) -> Option<String> {
    if a.sheets.len() != b.sheets.len() {
        return Some("el número de hojas".into());
    }
    for (x, y) in a.sheets.iter().zip(&b.sheets) {
        let all = Range { f0: 0, c0: 0, f1: MAX_ROWS, c1: MAX_COLS };
        // What an array fills has no result if its formula has none, and that one is tried again.
        let unknown = |f: u32, c: &Cell| !x.arrays.is_empty() && !c.formula && [x, y].iter().any(|h| h.arrays.covering(f, c.col as u32).is_some_and(|a| h.no_value.contains(&a.anchor())));
        // An array with an error may take other cells when it is read, if what it lacks is not known
        // there. Its formula is what matters: those cells do not stop the workbook from being saved.
        let astray = arrays_astray(x, y);
        // Those are the ones it fills in the sheet where they are, whatever they say: something written
        // where only the other sheet has the array is lost if it is not there.
        let by = |h: &Sheet, f: u32, c: &Cell| h.arrays.covering(f, c.col as u32).is_some_and(|a| astray.contains(&a.anchor()));
        let filled = |h: &Sheet, f: u32, c: &Cell| !c.formula && (by(h, f, c) || c.kind == Kind::Blank && (by(x, f, c) || by(y, f, c)));
        let useful = |h: &Sheet, f: u32, c: &Cell| (c.kind != Kind::Blank || c.style != 0 || c.formula) && !unknown(f, c) && !(!astray.is_empty() && filled(h, f, c));
        let mut p = x.in_range(all).filter(|(f, c)| useful(x, *f, c));
        let mut q = y.in_range(all).filter(|(f, c)| useful(y, *f, c));
        loop {
            let (m, n) = (p.next(), q.next());
            let same = match (&m, &n) {
                (None, None) => break,
                (Some((f, c)), Some((g, d))) => {
                    let pos = (*f, c.col) == (*g, d.col) && c.style == d.style && c.formula == d.formula;
                    // Those with an unknown result are tried again when reading.
                    let sv = |h: &Sheet| h.no_value.contains(&(*f, c.col as u32));
                    let value = sv(x) || sv(y) || c.kind == Kind::Error && d.kind == Kind::Error || match (c.kind, d.kind) {
                        (Kind::Num, Kind::Num) => c.datum == d.datum,
                        (Kind::Inline | Kind::SharedStr, Kind::Inline | Kind::SharedStr) => same_text(a.raw(x, c), b.raw(y, d)) && same_runs(a.rich_runs(c), b.rich_runs(d)),
                        (s, t) => s == t && c.datum == d.datum,
                    };
                    pos && value
                }
                _ => false,
            };
            if !same {
                // The first of the two, if only one of them has it.
                let (f, c) = [m, n].into_iter().flatten().map(|x| (x.0, x.1.col as u32)).min().unwrap_or_default();
                return Some(format!("la celda {}{} de «{}»", crate::letters(c), f + 1, x.name));
            }
        }
        // One of a single cell may have been a plain formula in the file.
        let arrays = |h: &Sheet| h.arrays.wide().filter(|a| !astray.contains(&a.anchor())).map(|a| (a.range, a.fill)).collect::<Vec<_>>();
        if arrays(x) != arrays(y) {
            return Some(format!("las fórmulas matriciales de «{}»", x.name));
        }
        if x.name != y.name || x.merged.len() != y.merged.len() {
            return Some(format!("la hoja «{}»", x.name));
        }
    }
    None
}

impl Sheet {
    /// Whatever was computed from the data is no longer valid.
    /// Those cells have changed: what the conditional formats that look at them had gathered is
    /// no longer good.
    fn forget(&mut self, cells: &[(u32, u32)]) {
        let Some(all) = bbox(cells.iter().copied()) else { return };
        for r in &mut self.conditional {
            let near: Vec<Range> = r.ranges.iter().filter_map(|g| crate::areas::intersect(*g, all)).collect();
            // With too much to look at, better to gather it again.
            if near.len() * cells.len() > 100_000 || cells.iter().any(|c| near.iter().any(|g| g.contains(c.0, c.1))) {
                r.forget();
            }
        }
    }
    /// Sets, changes or removes many cells at once.
    #[allow(clippy::type_complexity)]
    pub(crate) fn set_many(&mut self, v: Vec<(u32, u32, Option<Cell>, Option<Formula>)>) {
        let (rows, cols) = self.used;
        // Whether something may have gone from the last row and from the last column.
        let (mut last_row, mut last_col) = (false, false);
        for x in &v {
            if x.2.is_some_and(|c| c.kind != Kind::Blank) {
                self.used = (self.used.0.max(x.0 + 1), self.used.1.max(x.1 + 1));
            } else {
                last_row |= x.0 + 1 == rows;
                last_col |= x.1 + 1 == cols;
            }
        }
        self.put_many(v);
        if last_row && self.used.0 == rows || last_col && self.used.1 == cols {
            self.tighten(last_row, last_col);
        }
    }
    /// The last row and the last column with something, when what was there may have gone.
    pub(crate) fn tighten(&mut self, rows: bool, cols: bool) {
        let something = |c: &Cell| c.kind != Kind::Blank || c.formula;
        // What is over the cells counts too, as when they are read.
        let (mut f, mut c) = self.objects.iter().map(|o| crate::objects::end(self, &o.anchor)).fold((0, 0), |a, b| (a.0.max(b.0), a.1.max(b.1)));
        if rows {
            f = f.max(self.rows.iter().rev().find(|r| self.cells[r.range()].iter().any(something)).map_or(0, |r| r.num + 1));
            self.used.0 = self.used.0.min(f);
        }
        if cols {
            for r in &self.rows {
                if c >= self.used.1 {
                    return;
                }
                c = c.max(self.cells[r.range()].iter().rfind(|c| something(c)).map_or(0, |x| x.col as u32 + 1));
            }
            self.used.1 = self.used.1.min(c);
        }
    }
    #[allow(clippy::type_complexity)]
    fn put_many(&mut self, mut v: Vec<(u32, u32, Option<Cell>, Option<Formula>)>) {
        v.light_sort_by_key(|x| (x.0, x.1));
        let any = |h: &Sheet, f: u32, c: u32| h.formulas.binary_search_by_key(&(f, c as u16), |x| (x.0, x.1));
        // Both are in order: each one is looked for from where the last one was.
        let mut k = 0;
        let mut same = |x: &(u32, u32, Option<Cell>, Option<Formula>)| {
            let v = &self.formulas[k..];
            let p = (x.0, x.1 as u16);
            // Nearly always very near.
            let near = v.iter().take(8).position(|y| (y.0, y.1) >= p);
            k += near.unwrap_or_else(|| v.partition_point(|y| (y.0, y.1) < p));
            self.formulas.get(k).filter(|y| (y.0, y.1) == p).map(|y| &y.2) == x.3.as_ref()
        };
        // Without new, removed or different formulas there is no need to touch their list.
        if !v.iter().all(&mut same) {
            if v.len() < 16 {
                for x in &mut v {
                    match (any(self, x.0, x.1), x.3.take()) {
                        (Ok(k), Some(n)) => self.formulas[k].2 = n,
                        (Ok(k), None) => {
                            self.formulas.remove(k);
                        }
                        (Err(k), Some(n)) => self.formulas.insert(k, (x.0, x.1 as u16, n)),
                        _ => {}
                    }
                }
            } else {
                let remove: std::collections::HashSet<(u32, u16)> = v.iter().map(|x| (x.0, x.1 as u16)).collect();
                self.formulas.retain(|x| !remove.contains(&(x.0, x.1)));
                self.formulas.extend(v.iter_mut().filter_map(|x| x.3.take().map(|n| (x.0, x.1 as u16, n))));
                self.formulas.light_sort_by_key(|x| (x.0, x.1));
            }
        }
        if v.iter().all(|x| x.2.is_some() && self.cell(x.0, x.1).is_some()) {
            for (f, c, n, _) in v {
                if let (Some(k), Some(n)) = (self.cell_mut(f, c), n) {
                    *k = n;
                }
            }
            return;
        }
        if self.put_few(&v) {
            return;
        }
        let (rows, cells) = (std::mem::take(&mut self.rows), std::mem::take(&mut self.cells));
        self.cells.reserve(cells.len() + v.len());
        let mut v = v.into_iter().peekable();
        let mut i = 0;
        // The last shared cells: where they were and where they are.
        let mut shared: Option<(u32, u32)> = None;
        loop {
            let a = rows.get(i).map(|f| f.num);
            let f = match (a, v.peek().map(|x| x.0)) {
                (None, None) => break,
                (Some(a), Some(b)) => a.min(b),
                (a, b) => a.or(b).unwrap_or(0),
            };
            let begin = self.cells.len() as u32;
            let (mut old, mut style): (&[Cell], _) = (&[], None);
            if a == Some(f) {
                let r = rows[i];
                old = &cells[r.range()];
                style = r.style();
                i += 1;
                if r.is_shared() && v.peek().is_none_or(|x| x.0 != f) {
                    let begin = match shared.filter(|x| x.0 == r.begin) {
                        Some(x) => x.1,
                        None => {
                            self.cells.extend_from_slice(old);
                            shared = Some((r.begin, begin));
                            begin
                        }
                    };
                    self.rows.push(r.at(begin));
                    continue;
                }
            }
            let mut k = 0;
            while let Some((_, c, n, _)) = v.next_if(|x| x.0 == f) {
                let j = k + old[k..].partition_point(|x| (x.col as u32) < c);
                self.cells.extend_from_slice(&old[k..j]);
                k = j + old.get(j).is_some_and(|x| x.col as u32 == c) as usize;
                self.cells.extend(n);
            }
            self.cells.extend_from_slice(&old[k..]);
            if self.cells.len() as u32 > begin || style.is_some() {
                self.rows.push(Row::new(f, begin, style));
                self.end_row();
            }
        }
    }
    /// The same when they are few for the size of the sheet: the rows that change get their cells after
    /// those of all the others, and what they had is left there, of nobody, until there is too much of it
    /// and all of them are put together again. `false`: they are not few, or that is what has to be done.
    fn put_few(&mut self, v: &[(u32, u32, Option<Cell>, Option<Formula>)]) -> bool {
        const FEW: usize = 64;
        let rows = || v.chunk_by(|a, b| a.0 == b.0);
        if v.len() > FEW || self.cells.len() < 100 * v.len() && !cfg!(test) {
            return false;
        }
        let place = |h: &Sheet, f: u32| h.rows.binary_search_by_key(&f, |r| r.num);
        let more: usize = rows().map(|v| v.len() + place(self, v[0].0).map_or(0, |i| self.rows[i].len())).sum();
        if self.cells.capacity() - self.cells.len() < more {
            // Making room for more costs less than putting all of them together, unless there is much to tidy up.
            let own: usize = self.num_cells();
            if self.cells.len() > own + own / 16 {
                return false;
            }
            self.cells.reserve_exact(more + own / 32);
        }
        for v in rows() {
            let f = v[0].0;
            let begin = self.cells.len();
            let at = place(self, f);
            let (old, style) = at.map_or((0..0, None), |i| (self.rows[i].range(), self.rows[i].style()));
            let mut k = old.start;
            for (_, c, n, _) in v {
                let j = k + self.cells[k..old.end].partition_point(|x| (x.col as u32) < *c);
                self.cells.extend_from_within(k..j);
                k = j + (j < old.end && self.cells[j].col as u32 == *c) as usize;
                self.cells.extend(*n);
            }
            self.cells.extend_from_within(k..old.end);
            let row = Row::new(f, begin as u32, style).sized(self.cells.len() - begin);
            match at {
                Ok(i) if row.len() == 0 && style.is_none() => drop(self.rows.remove(i)),
                Ok(i) => self.rows[i] = row,
                Err(_) if row.len() == 0 => {}
                Err(i) => self.rows.insert(i, row),
            }
        }
        true
    }
}

/// Format code of an amount typed with the locale's currency (`R$ 5`, `5 ₹`): symbol where the
/// locale puts it. Leaked once per locale and kind: the codes are few and live as long as the program.
fn local_currency(cv: &ooxml::regional::Conventions, decimals: bool) -> &'static str {
    use std::sync::Mutex;
    static MADE: Mutex<Vec<(&str, bool, &str)>> = Mutex::new(Vec::new());
    let mut m = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(x) = m.iter().find(|x| x.0 == cv.code && x.1 == decimals) {
        return x.2;
    }
    let n = if decimals { "#,##0.00" } else { "#,##0" };
    let code = if cv.currency_first { format!("\"{}\" {n}", cv.currency) } else { format!("{n}\\ \"{}\"", cv.currency) };
    let code: &'static str = Box::leak(code.into_boxed_str());
    m.push((cv.code, decimals, code));
    code
}
