//! Pages that begin in the middle of a table: a change in one of its cells is laid out again from the
//! page it is on, and until the rows fall where they were, instead of the whole table.
use super::{past, Checkpoint, Engine, MAX_PAGES};
use crate::table::{keeps, LaidRow, LaidTable, Measuring};
use document::{Block, Cell, Document, Row, Side, Table, UnionV};
use std::sync::Arc;

/// What a row was when it was laid out.
#[derive(Clone, Copy, PartialEq)]
struct Print {
    /// Everything but its text.
    look: u64,
    text: u64,
    /// It stays with the next one.
    keep: bool,
    /// It goes on with a cell of the row above.
    joined: bool,
}
/// What a table was when it was laid out.
#[derive(PartialEq)]
pub(super) struct Prints {
    table: u64,
    header: usize,
    rows: Vec<Print>,
}
/// Enough to tell one from another: nothing here comes from someone who wants two to be the same.
struct Mix(u64);
impl Mix {
    fn put(&mut self, x: u64) -> &mut Self {
        self.0 = (self.0.rotate_left(23) ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self
    }
    fn number(&mut self, x: f32) -> &mut Self {
        self.put(x.to_bits() as u64)
    }
    fn side(&mut self, s: &Option<Side>) {
        match s {
            None => self.put(1),
            Some(Side { thickness, color, style, space }) => self.number(*thickness).put(*color as u64).put(*style as u64 + 2).number(*space),
        };
    }
    fn cell(&mut self, c: &Cell) {
        let Cell { columns, union, blocks: _, background, borders, margin, vertical, width, turn } = c;
        self.put(*columns as u64 | (*union as u64) << 32 | (*vertical as u64) << 40 | (*turn as u8 as u64) << 48);
        self.put(background.map_or(u64::MAX, |b| b as u64));
        self.put(width.map_or(u64::MAX, |w| w.to_bits() as u64));
        borders.iter().for_each(|s| self.side(s));
        margin.iter().for_each(|m| {
            self.number(*m);
        });
    }
}
impl Prints {
    /// Nothing if it is not known which text each cell has.
    fn of(doc: &Document, t: &Table) -> Option<Prints> {
        let Table { grid, rows: _, align, indent, width, fixed_layout, space, float: None, web: _ } = t else { return None };
        let mut m = Mix(1);
        m.put(grid.len() as u64);
        grid.iter().chain(space).chain([indent]).for_each(|x| {
            m.number(*x);
        });
        let (kind, wide) = match width {
            document::TableWidth::Auto => (0, 0.),
            document::TableWidth::Points(p) => (1, *p),
            document::TableWidth::Fraction(p) => (2, *p),
        };
        m.put(*align as u64).put(kind).number(wide).put(*fixed_layout as u64 | (doc.show_changes as u64) << 1).put(doc.straight as u64);
        let mut rows = vec![];
        for r in shown(doc, t) {
            let Row { before, cells, texts, height, exact, header, cant_split, deleted, rtl } = r;
            if texts.len() != cells.len() {
                return None;
            }
            let mut look = Mix(2);
            look.put(*before as u64).put(cells.len() as u64).number(*height);
            look.put(*exact as u64 | (*header as u64) << 1 | (*cant_split as u64) << 2 | (*deleted as u64) << 3 | (*rtl as u64) << 4);
            cells.iter().for_each(|c| look.cell(c));
            let mut text = Mix(3);
            texts.iter().for_each(|t| {
                text.put(t.number());
            });
            rows.push(Print { look: look.0, text: text.0, keep: keeps(r), joined: cells.iter().any(|c| c.union == UnionV::Continue) });
        }
        let header = shown(doc, t).take_while(|r| r.header).count();
        Some(Prints { table: m.0, header: if header < rows.len() { header } else { 0 }, rows })
    }
    /// Only the text of some cells is another one.
    fn alike(&self, o: &Prints) -> bool {
        self.table == o.table && self.rows.len() == o.rows.len() && self.rows.iter().zip(&o.rows).all(|(a, b)| (a.look, a.keep) == (b.look, b.keep))
    }
    /// The rows that are not the same, if `alike`.
    fn changed<'b>(&'b self, o: &'b Prints) -> impl DoubleEndedIterator<Item = usize> + 'b {
        (0..self.rows.len().min(o.rows.len())).filter(|i| self.rows[*i] != o.rows[*i])
    }
    /// The last row does not look at what comes after the table.
    fn ends_alone(&self) -> bool {
        self.rows.last().is_some_and(|r| !r.keep)
    }
}
/// The rows that are seen.
pub(crate) fn shown<'b>(doc: &'b Document, t: &'b Table) -> impl Iterator<Item = &'b Row> {
    t.rows.iter().filter(|r| doc.show_changes || !r.deleted)
}

/// The page begins with a row of a table.
#[derive(Clone)]
pub(super) struct AtRow {
    row: usize,
    /// Where the table is across, and the room it was measured for.
    x: f32,
    room: f32,
    /// What is left of the row, if it began in the page before.
    rest: Option<Arc<LaidRow>>,
    pub prints: Arc<Prints>,
}
impl AtRow {
    pub fn same(&self, o: &AtRow) -> bool {
        (self.row, self.x.to_bits(), self.room.to_bits()) == (o.row, o.x.to_bits(), o.room.to_bits())
            && match (&self.rest, &o.rest) {
                (None, None) => true,
                (Some(a), Some(b)) => a.as_tall(b),
                _ => false,
            }
    }
}
/// How a table is being placed.
pub(super) struct Rows<'b> {
    block: usize,
    pub measuring: Measuring<'b>,
    source: &'b Table,
    room: f32,
    /// Its pages are recorded.
    points: bool,
    prints: Option<Arc<Prints>>,
    start: Option<AtRow>,
}
impl<'b> Rows<'b> {
    /// One that is always placed whole.
    pub fn whole(source: &'b Table, measuring: Measuring<'b>) -> Rows<'b> {
        Rows { block: 0, measuring, source, room: 0., points: false, prints: None, start: None }
    }
    /// Part of the row it goes on from is in the page before.
    pub fn is_split(&self) -> bool {
        self.start.as_ref().is_some_and(|s| s.rest.is_some())
    }
    /// The row it goes on from, the first time that it is asked.
    pub fn starts(&mut self, t: &mut LaidTable) -> Option<usize> {
        let s = self.start.as_ref()?;
        if let (Some(r), Some(k)) = (&s.rest, t.rows.get_mut(s.row)) {
            *k = LaidRow::clone(r);
        }
        Some(s.row)
    }
}

impl<'a> Engine<'a> {
    fn table_at(&self, sec: usize, block: usize) -> Option<&'a Table> {
        match self.doc.sections.get(sec)?.blocks.get(block)? {
            Block::Table(t) => Some(t),
            _ => None,
        }
    }
    /// The table at `block`, as far as it has to be measured to begin.
    pub(super) fn rows_of(&mut self, t: &'a Table, block: usize, w: f32, points: bool) -> (LaidTable, Rows<'a>) {
        let (mut l, mut m) = self.table_plan(t, w);
        // With what only depends on its text, a row may be measured on the page it goes; and a first
        // look at some pages is an approximation anyway.
        let look = self.checkpoints.is_none() && self.until < MAX_PAGES;
        let known = points && self.query.as_ref().is_some_and(|q| q.old.iter().any(|h| h.at(self.sec, block) && h.row.is_some()));
        m.careful = known && !look;
        let first = if look || known { 0 } else { l.rows.len() };
        self.measure_rows(&mut l, &mut m, first);
        let points = points && !m.varies && !self.doc.shows_headings && !self.doc.linked_boxes;
        (l, Rows { block, measuring: m, source: t, room: w, points, prints: None, start: None })
    }
    /// The same from the row where a page begins.
    pub(super) fn rows_from(&mut self, s: AtRow, block: usize, points: bool) -> Option<(LaidTable, Rows<'a>)> {
        let t = self.table_at(self.sec, block)?;
        let (mut l, mut m) = self.table_plan(t, s.room);
        if s.row >= l.rows.len() {
            return None;
        }
        l.x = s.x;
        m.careful = points;
        // The heading is repeated, and the row above says which borders are missing.
        let header = shown(self.doc, t).take_while(|r| r.header).count();
        if header > 0 && header < l.rows.len() {
            self.measure_rows(&mut l, &mut m, header);
        }
        m.skip_to(s.row - 1);
        self.measure_rows(&mut l, &mut m, s.row);
        Some((l, Rows { block, measuring: m, source: t, room: s.room, points, prints: None, start: Some(s) }))
    }
    /// At the beginning of a page: records it if what follows can be laid out from here. `true` if it
    /// can already stop. `split`: part of the row is in the page before.
    pub(super) fn record_row(&mut self, t: &LaidTable, r: &mut Rows<'a>, i: usize, split: bool) -> bool {
        if !r.points || self.limit.is_some() || self.drop.is_some() || self.watch || !self.remaining_notes.is_empty() {
            return false;
        }
        let Some(v) = &self.checkpoints else { return false };
        let n = self.page_list.len();
        // Columns that are balanced from further up on this page are not from here.
        if v.last().is_some_and(|h| h.page_list == n) || self.last_page.as_ref().is_some_and(|m| m.0 == n) {
            return false;
        }
        let bare = |p: &&super::PageState| p.notes.is_empty() && p.refs.is_empty() && p.exclusions.len() == p.of_story && p.behind.cmds.is_empty() && p.in_front.cmds.is_empty();
        let Some(page_idx) = self.page_list.last().filter(bare).cloned() else { return false };
        if r.prints.is_none() {
            r.prints = self.prints_of(self.sec, r.block, r.source);
            r.points = r.prints.is_some();
        }
        let Some(prints) = r.prints.clone() else { return false };
        if i < prints.header || i == 0 || prints.rows.get(i).is_none_or(|r| r.joined) {
            return false;
        }
        let rest = split.then(|| Arc::new(t.rows[i].clone()));
        let row = Some(AtRow { row: i, x: t.x, room: r.room, rest, prints: prints.clone() });
        let h = Checkpoint { sec: self.sec, block: r.block, row, page_list: n, page_idx, y: self.y, y_max: self.y_max, ceiling: self.ceiling, floor: self.floor, col: self.col, is_blank: self.is_blank };
        let here = (self.sec, r.block);
        if let Some(q) = self.query.as_ref().filter(|q| q.at <= here) {
            // From here on all its rows are those of then.
            let still = |o: &Checkpoint| o.row.as_ref().is_some_and(|o| o.prints.alike(&prints) && o.prints.changed(&prints).next_back().is_none_or(|k| k < i));
            let j = q.old.binary_search_by_key(&n, |v| v.page_list).ok();
            self.found = j.filter(|j| (*j < q.fresh || q.touched <= here) && q.old[*j].same(&h) && still(&q.old[*j]));
            if self.found.is_some() {
                return true;
            }
        }
        self.checkpoints.as_mut().expect("hay hitos").push(h);
        let after = self.query.as_ref().is_some_and(|q| past(here, q.at) || q.at == here && q.last_row.is_some_and(|k| i > k + 1));
        after && self.is_enough()
    }
    /// What the table at a block is now: made once for the one that changes.
    fn prints_of(&self, sec: usize, block: usize, t: &Table) -> Option<Arc<Prints>> {
        match &self.query {
            Some(q) if q.at == (sec, block) && q.prints.is_some() => q.prints.clone(),
            _ => Prints::of(self.doc, t).map(Arc::new),
        }
    }
    /// The last milestone from which a change in a block can be laid out, and what the table there
    /// is now, if one of them is in it.
    pub(super) fn start_for(&self, points: &[Checkpoint], sec: usize, block: usize) -> (Option<usize>, Option<Arc<Prints>>) {
        let now = points.iter().any(|h| h.at(sec, block) && h.row.is_some()).then(|| self.table_at(sec, block).and_then(|t| Prints::of(self.doc, t)).map(Arc::new)).flatten();
        // Nearly all of them have the same.
        let mut looked: Option<(&Arc<Prints>, Option<usize>)> = None;
        let k = points.iter().rposition(|h| {
            // Nothing of a section looks at the ones after it, nor the text at the notes at its end.
            if h.sec < sec {
                return h.row.is_none();
            }
            let Some(r) = h.row.as_ref().filter(|_| h.sec == sec) else {
                return h.row.is_none() && h.sec == sec && (h.block + super::CHAIN_LEN <= block || h.block == 0);
            };
            if h.block != block {
                return h.block < block && r.prints.ends_alone();
            }
            let Some(now) = &now else { return false };
            let first = match looked {
                Some((p, first)) if Arc::ptr_eq(p, &r.prints) => first,
                _ => r.prints.alike(now).then(|| r.prints.changed(now).next()).flatten(),
            };
            looked = Some((&r.prints, first));
            // A row that stays with the next ones looks at them before it is placed.
            first.is_some_and(|c| c > r.row && r.prints.rows[r.row..c].iter().any(|r| !r.keep))
        });
        (k, now)
    }
    /// The last row that is not as in one of the milestones, if there is one in that table.
    pub(super) fn last_changed(points: &[Checkpoint], sec: usize, block: usize, now: &Prints) -> Option<usize> {
        let r = points.iter().find(|h| h.at(sec, block) && h.row.is_some())?.row.as_ref()?;
        r.prints.alike(now).then(|| r.prints.changed(now).next_back()).flatten()
    }
    /// The blocks of a table whose text is not that of a milestone, or nothing if it is not known.
    pub(super) fn changed_blocks(&self, h: &Checkpoint, now: &Prints) -> Option<Vec<&'a Block>> {
        let (r, t) = (h.row.as_ref()?, self.table_at(h.sec, h.block)?);
        if !r.prints.alike(now) {
            return None;
        }
        let rows: Vec<&Row> = shown(self.doc, t).collect();
        Some(r.prints.changed(now).filter_map(|i| rows.get(i)).flat_map(|r| &r.cells).flat_map(|c| &c.blocks).collect())
    }
    /// Whether the document still has, up to the row where a page begins, what there was then.
    /// `looked`: the last table looked at, by its section and block.
    pub(super) fn is_there(&self, h: &Checkpoint, looked: &mut Option<((usize, usize), Option<Prints>)>) -> bool {
        let Some(r) = &h.row else { return true };
        let at = (h.sec, h.block);
        if looked.as_ref().is_none_or(|l| l.0 != at) {
            *looked = Some((at, self.table_at(h.sec, h.block).and_then(|t| Prints::of(self.doc, t))));
        }
        let Some((_, Some(now))) = looked else { return false };
        now.table == r.prints.table && now.header == r.prints.header && now.rows.len() > r.row && now.rows[..=r.row] == r.prints.rows[..=r.row]
    }
}
