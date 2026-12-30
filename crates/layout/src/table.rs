//! Tables: widths, heights and splitting across pages.
use crate::pages::{Engine, Piece};
use crate::DrawList;
use render::{Command, Dash};
use std::collections::VecDeque;
use std::sync::Arc;
use document::*;

#[derive(Clone, Debug)]
pub(crate) struct LaidCell {
    /// The line under the cell above, for one without a line there that is the first of a page.
    pub above: Option<Side>,
    x: f32,
    w: f32,
    pieces: VecDeque<Piece>,
    height: f32,
    background: Option<Color>,
    borders: Borders,
    margin: [f32; 4],
    vertical: Vertical,
    union: UnionV,
    /// Rows it spans if it starts a vertical merge.
    spans: usize,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct LaidRow {
    pub height: f32,
    exact: bool,
    pub cant_split: bool,
    /// Its paragraphs stay with the next row, or with what follows the table.
    pub keep: bool,
    /// The last one of the table: the rule below takes its place inside.
    last: bool,
    cells: Vec<LaidCell>,
}
#[derive(Clone, Debug)]
pub(crate) struct LaidTable {
    pub x: f32,
    pub rows: Vec<LaidRow>,
    /// Column edges from `x`, to change their widths, and the first paragraph of the table.
    pub borders: Vec<f32>,
    pub p: u32,
    /// Its first column is on the right: the edges count from there.
    pub rtl: bool,
}

impl LaidRow {
    /// Whether as much is left of a row as of another with the same text.
    pub fn as_tall(&self, o: &LaidRow) -> bool {
        let piece = |(a, b): (&Piece, &Piece)| {
            a.height.to_bits() == b.height.to_bits()
                && a.d.texts.len() == b.d.texts.len()
                && match (&a.row, &b.row) {
                    (Some(a), Some(b)) => a.rows.len() == b.rows.len() && a.rows.iter().zip(&b.rows).all(|(a, b)| a.as_tall(b)),
                    (a, b) => a.is_none() && b.is_none(),
                }
        };
        let cell = |(a, b): (&LaidCell, &LaidCell)| a.height.to_bits() == b.height.to_bits() && a.pieces.len() == b.pieces.len() && a.pieces.iter().zip(&b.pieces).all(piece);
        self.height.to_bits() == o.height.to_bits() && self.cells.len() == o.cells.len() && self.cells.iter().zip(&o.cells).all(cell)
    }
    pub(crate) fn pieces(&self) -> impl Iterator<Item = &Piece> {
        self.cells.iter().flat_map(|c| &c.pieces)
    }
    pub(crate) fn pieces_mut(&mut self) -> impl Iterator<Item = &mut Piece> {
        self.cells.iter_mut().flat_map(|c| &mut c.pieces)
    }
    /// The notes its text refers to.
    pub fn notes(&self) -> Vec<usize> {
        self.cells.iter().flat_map(|c| &c.pieces).flat_map(|p| p.notes.iter().copied()).collect()
    }
}
/// Whether a row stays with the next one: every cell begins with a paragraph that does.
pub(crate) fn keeps(f: &Row) -> bool {
    !f.cells.is_empty() && f.cells.iter().all(|c| c.union == UnionV::Continue || matches!(c.blocks.first(), Some(Block::Paragraph(p)) if p.prop.keep_next))
}

impl LaidTable {
    /// The cells of a row, with the row at the top.
    /// The row `i` as the pages have it, if it is of a table that is seen as such.
    pub(crate) fn on_page(&self, i: usize, y: f32) -> Option<crate::PageTable> {
        let w = self.borders.last().copied().unwrap_or(0.);
        (self.p != 0).then(|| crate::PageTable { bbox: [self.x, y, w, self.rows[i].height], borders: self.borders.clone(), p: self.p, rtl: self.rtl, cells: self.page_cells(i) })
    }
    pub fn page_cells(&self, i: usize) -> Vec<crate::PageCell> {
        let f = &self.rows[i];
        let above = i.checked_sub(1).map_or(&[][..], |k| &self.rows[k].cells);
        // Sorted, so that a row of many cells does not look at all of them for each one: where a
        // line goes down, and how far the lines under the row above reach, by where they start.
        let mut down: Vec<f32> = f.cells.iter().flat_map(|q| [q.borders[3].map(|_| q.x), q.borders[1].map(|_| q.x + q.w)]).flatten().collect();
        down.sort_by(f32::total_cmp);
        let ruled = |x: f32| down.get(down.partition_point(|v| *v <= x - 0.5)).is_some_and(|v| *v < x + 0.5);
        let mut under: Vec<(f32, f32)> = above.iter().filter(|q| q.borders[2].is_some()).map(|q| (q.x, q.x + q.w - 0.5)).collect();
        under.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut far = f32::MIN;
        under.iter_mut().for_each(|q| {
            far = far.max(q.1);
            q.1 = far;
        });
        let cell = |(j, c): (usize, &LaidCell)| {
            let height = self.rows[i..].iter().take(c.spans.max(1)).map(|f| f.height).sum();
            let over = || under[..under.partition_point(|q| q.0 < c.x + c.w - 0.5)].last().is_some_and(|q| c.x < q.1);
            let bare = if c.union == UnionV::Continue {
                [false; 4]
            } else {
                let last = i + c.spans.max(1) >= self.rows.len();
                [c.borders[0].is_none() && !over(), j + 1 == f.cells.len() && !ruled(c.x + c.w), last && c.borders[2].is_none(), !ruled(c.x)]
            };
            crate::PageCell { bbox: [self.x + c.x, 0., c.w, height], bare, inset: c.margin[3] }
        };
        f.cells.iter().enumerate().map(cell).collect()
    }
}

/// Longest line of the text of a turned cell that decides the height of its row.
const LONGEST: f32 = 250.;

/// Whether a row goes on with the vertical merge of the column at `x`.
fn continues(f: &Row, widths: &[f32], x: f32) -> bool {
    let mut c = f.before;
    f.cells.iter().any(|k| {
        let at: f32 = widths.iter().take(c).sum();
        c += k.columns;
        k.union == UnionV::Continue && (at - x).abs() < 0.5
    })
}
/// Longest line of some texts, wherever it is aligned.
fn line_length(v: &[crate::PageText]) -> f32 {
    let mut longest = 0f32;
    let mut i = 0;
    while i < v.len() {
        let y = v[i].y;
        let n = v[i..].iter().take_while(|t| (t.y - y).abs() < 0.5).count();
        let line = &v[i..i + n];
        let from = line.iter().map(|t| t.x).fold(f32::MAX, f32::min);
        longest = longest.max(line.iter().map(|t| t.x + t.w).fold(0f32, f32::max) - from);
        i += n;
    }
    longest
}

pub(crate) fn side(o: &mut Vec<Command>, l: &Option<Side>, x0: f32, y0: f32, x1: f32, y1: f32) {
    let Some(l) = l else { return };
    let dash = match l.style {
        BorderStyle::Points => Dash::Points,
        BorderStyle::Dashed => Dash::Dashed,
        _ => Dash::Solid,
    };
    let mut put = |d: f32, g: f32| {
        let (dx, dy) = if x0 == x1 { (d, 0.) } else { (0., d) };
        o.push(Command::Line { x0: x0 + dx, y0: y0 + dy, x1: x1 + dx, y1: y1 + dy, thickness: g, color: l.color, dash });
    };
    if l.style == BorderStyle::Double {
        put(-l.thickness, l.thickness);
        put(l.thickness, l.thickness);
    } else {
        put(0., l.thickness);
    }
}

/// Height or width a border takes.
fn border_width(l: &Option<Side>) -> f32 {
    l.map_or(0., |l| if l.style == BorderStyle::Double { 3. * l.thickness } else { l.thickness })
}

impl LaidTable {
    /// What there is in it, to know what it takes.
    pub(crate) fn size(&self) -> usize {
        self.rows.iter().flat_map(|r| &r.cells).flat_map(|c| &c.pieces).map(|p| 1 + p.d.texts.len() + p.d.cmds.len() + p.row.as_ref().map_or(0, |r| r.size())).sum()
    }
    /// Row `i` in a table of its own, if it can be split when it is inside a cell.
    pub(crate) fn alone(&mut self, i: usize) -> Option<LaidTable> {
        let f = self.rows.get_mut(i)?;
        if f.exact || f.cant_split || f.cells.iter().any(|c| c.union != UnionV::No) || f.cells.iter().all(|c| c.pieces.len() < 2 && c.pieces.iter().all(|p| p.row.is_none())) {
            return None;
        }
        let row = LaidRow { height: f.height, exact: false, cant_split: false, keep: false, last: f.last, cells: std::mem::take(&mut f.cells) };
        Some(LaidTable { x: self.x, rows: vec![row], borders: vec![], p: 0, rtl: self.rtl })
    }
}

/// A row of an inner table that waits to be drawn until its page is known, so that it can be split.
pub(crate) fn waiting(t: LaidTable) -> Piece {
    let mut z = Piece::default();
    z.height = t.rows[0].height;
    z.row = Some(Box::new(t));
    z
}
/// The piece as it is seen: a row that was waiting is drawn.
pub(crate) fn drawn(mut z: Piece) -> Piece {
    if let Some(mut t) = z.row.take() {
        let mut borders = vec![];
        Engine::paint_row(&mut t, 0, &mut z.d, &mut borders, &mut z.notes, 0., false);
        z.d.cmds.append(&mut borders);
    }
    z
}

/// What of each cell of a row fits in a page: whole pieces and their height with the margins,
/// and what fits of the next one if it is a row of an inner table.
struct Fit {
    cells: Vec<(usize, f32, Option<Fit>)>,
    height: f32,
}
/// Pieces whose heights are added up again after a split, so that the sum does not drift;
/// with more, only what leaves is taken away: a row through many pages is not walked in each one.
const ADDED: usize = 256;
/// Rows measured at once when only some are needed: those of a page or two, and then twice as many.
const STEP: usize = 32;
// Rows measured.
#[cfg(test)]
thread_local!(pub(crate) static MEASURED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

/// The rows of a table that are still to be measured.
pub(crate) struct Measuring<'b> {
    shown: Vec<&'b Row>,
    an: Vec<f32>,
    total: f32,
    /// Those before this one are, but for those skipped.
    to: usize,
    step: usize,
    /// Some of what has been measured does not depend only on its text.
    pub varies: bool,
    /// And it cannot.
    pub careful: bool,
}
impl Measuring<'_> {
    /// The row has a cell of the one above.
    fn goes_on(&self, i: usize) -> bool {
        self.shown.get(i).is_some_and(|f| f.cells.iter().any(|c| c.union == UnionV::Continue))
    }
    /// How many rows are its heading, repeated in each page.
    pub fn header(&self) -> usize {
        let n = self.shown.iter().take_while(|f| f.header).count();
        if n < self.shown.len() { n } else { 0 }
    }
    /// The rows before `row` are not needed, but those it is joined to.
    pub fn skip_to(&mut self, mut row: usize) {
        while self.goes_on(row) && row > 0 {
            row -= 1;
        }
        self.to = self.to.max(row);
        self.step = STEP;
    }
}

/// The rows that are joined to row `i`, that one included.
pub(crate) fn joined(shown: &[&Row], i: usize) -> std::ops::Range<usize> {
    let goes_on = |i: usize| shown.get(i).is_some_and(|f| f.cells.iter().any(|c| c.union == UnionV::Continue));
    let (mut a, mut b) = (i, i + 1);
    while a > 0 && goes_on(a) {
        a -= 1;
    }
    while goes_on(b) {
        b += 1;
    }
    a..b
}
/// Some rows of a table that are joined, with those above and below them, but without their text: what
/// measuring one of them again looks at.
#[derive(Debug)]
pub(crate) struct Around {
    rows: Vec<Row>,
    /// How high they are, and which of `rows` the first one is.
    heights: Vec<f32>,
    first: usize,
    widths: Arc<[f32]>,
    x: f32,
    rtl: bool,
}
impl Around {
    pub(crate) fn new(shown: &[&Row], joined: std::ops::Range<usize>, laid: &LaidTable, widths: Arc<[f32]>) -> Self {
        let bare = |r: &&Row| Row {
            before: r.before,
            cells: r.cells.iter().map(|c| Cell { columns: c.columns, union: c.union, blocks: vec![], background: c.background, borders: c.borders, margin: c.margin, vertical: c.vertical, turn: 0, width: c.width }).collect(),
            height: r.height,
            exact: r.exact,
            rtl: r.rtl,
            ..Default::default()
        };
        let first = joined.start.min(1);
        let heights = laid.rows[joined.clone()].iter().map(|r| r.height).collect();
        Self { rows: shown[joined.start - first..(joined.end + 1).min(shown.len())].iter().map(bare).collect(), heights, first, widths, x: laid.x, rtl: laid.rtl }
    }
    /// The table with row `i` of them measured, and its place in it.
    pub(crate) fn measure(&self, e: &mut Engine, row: &Row, i: usize) -> (LaidTable, usize) {
        let mut shown: Vec<&Row> = self.rows.iter().collect();
        shown[self.first + i] = row;
        let m = Measuring { shown, an: self.widths.to_vec(), total: self.widths.iter().sum(), to: 0, step: STEP, varies: false, careful: false };
        let mut rows = vec![LaidRow::default(); self.first];
        rows.append(&mut e.rows_between(&m, self.first, self.first + self.heights.len()));
        rows[self.first..].iter_mut().zip(&self.heights).for_each(|(r, h)| r.height = *h);
        (LaidTable { x: self.x, rows, borders: vec![], p: 0, rtl: self.rtl }, self.first + i)
    }
}

impl Engine<'_> {
    pub(crate) fn measure_table(&mut self, t: &Table, disp: f32) -> LaidTable {
        let (mut l, mut m) = self.table_plan(t, disp);
        let n = l.rows.len();
        self.measure_rows(&mut l, &mut m, n);
        l
    }
    /// A table with its columns, and its rows still to be measured.
    pub(crate) fn table_plan<'b>(&self, t: &'b Table, disp: f32) -> (LaidTable, Measuring<'b>) {
        let an = t.column_widths(disp);
        let total: f32 = an.iter().sum();
        let x = match t.align {
            Align::Center => (disp - total) / 2.,
            Align::Right => disp - total,
            _ => t.indent,
        };
        // Right to left (`w:bidiVisual`): the first column on the right, and the start is the right.
        let rtl = t.rows.first().is_some_and(|f| f.rtl);
        let x = if rtl { disp - total - x } else { x };
        let shown: Vec<&Row> = t.rows.iter().filter(|f| self.doc.show_changes || !f.deleted).collect();
        let borders = std::iter::once(0.).chain(an.iter().scan(0., |a, w| {
            *a += w;
            Some(*a)
        })).collect();
        let p = t.rows.first().and_then(|f| f.cells.first()).and_then(|c| c.blocks.first()).map_or(0, |b| if let Block::Paragraph(p) = b { p.id } else { 0 });
        let rows = shown.iter().map(|_| LaidRow::default()).collect();
        (LaidTable { x, rows, borders, p, rtl }, Measuring { shown, an, total, to: 0, step: STEP, varies: false, careful: false })
    }
    /// Measures the rows up to `until`, that one included, and some more.
    pub(crate) fn measure_rows(&mut self, t: &mut LaidTable, m: &mut Measuring, until: usize) {
        if until < m.to || m.to >= m.shown.len() {
            return;
        }
        let from = m.to;
        m.to = (until + 1).max(from + m.step).min(m.shown.len());
        m.step *= 2;
        // Cells that go down several rows are measured whole.
        while m.goes_on(m.to) {
            m.to += 1;
        }
        let before = std::mem::take(&mut self.varies);
        let rows = self.rows_between(m, from, m.to);
        m.varies |= self.varies;
        self.varies |= before;
        // What says the number of its page was to be measured where the table begins.
        self.broken |= m.varies && m.careful;
        t.rows.splice(from..m.to, rows);
    }
    /// A row that was measured on another page and says its number, as it is on this one: nothing if it
    /// has a part in others.
    pub(crate) fn measure_again(&mut self, t: &mut LaidTable, m: &Measuring, i: usize) -> bool {
        if m.goes_on(i) || m.goes_on(i + 1) || !t.rows[i].pieces().any(|z| self.is_of_another(z)) {
            return false;
        }
        let Some(row) = self.rows_between(m, i, i + 1).pop() else { return false };
        t.rows[i] = row;
        true
    }
    fn rows_between(&mut self, m: &Measuring, from: usize, to: usize) -> Vec<LaidRow> {
        #[cfg(test)]
        MEASURED.set(MEASURED.get() + to - from);
        let (shown, an, total) = (&m.shown, &m.an, m.total);
        let mut rows: Vec<LaidRow> = vec![];
        // The rules between rows take their place: the widest above each row, and the last one below.
        let rule = |f: Option<&&Row>, k: usize| f.map_or(0., |f| f.cells.iter().map(|c| border_width(&c.borders[k])).fold(0f32, f32::max));
        for (r, f) in shown.iter().enumerate().take(to).skip(from) {
            let above = rule(Some(f), 0).max(r.checked_sub(1).map_or(0., |r| rule(shown.get(r), 2)));
            let below = if r + 1 == shown.len() { rule(Some(f), 2) } else { 0. };
            let mut c = f.before;
            let mut cx: f32 = an.iter().take(c).sum();
            let (mut over, mut over_at) = r.checked_sub(1).and_then(|r| shown.get(r)).map_or(([].iter(), 0), |r| (r.cells.iter(), r.before));
            let mut m = LaidRow { height: f.height, exact: f.exact && f.height > 0., cant_split: f.cant_split, keep: keeps(f), last: r + 1 == shown.len(), cells: vec![] };
            for k in &f.cells {
                let margin = [k.margin[0] + above, k.margin[1], k.margin[2] + below, k.margin[3]];
                let w: f32 = an.iter().skip(c).take(k.columns).sum();
                let outside = self.over;
                self.over = k.background.or(outside);
                let pieces = if k.union == UnionV::Continue || k.turn != 0 {
                    VecDeque::new()
                } else {
                    self.cell_pieces(k, f.texts.get(m.cells.len()), (w - k.margin[1] - k.margin[3]).max(4.)).into()
                };
                self.over = outside;
                let height = pieces.iter().map(|p| p.height).sum::<f32>() + margin[0] + margin[2];
                // The cell above is the first one that ends after this one begins.
                while let Some(q) = over.as_slice().first().filter(|q| over_at + q.columns <= c) {
                    over_at += q.columns;
                    over.next();
                }
                if !m.exact && k.union == UnionV::No {
                    m.height = m.height.max(height);
                }
                m.cells.push(LaidCell {
                    above: over.as_slice().first().filter(|_| over_at < c + k.columns).and_then(|q| q.borders[2]),
                    x: cx,
                    w,
                    pieces,
                    height,
                    background: k.background,
                    borders: k.borders,
                    margin,
                    vertical: k.vertical,
                    union: k.union,
                    spans: 1,
                });
                cx += w;
                c += k.columns;
            }
            for (j, k) in f.cells.iter().enumerate().filter(|(_, k)| k.turn != 0 && k.union != UnionV::Continue) {
                // As long as the rows it spans, if they say it; if not, as its longest line.
                let x = m.cells[j].x;
                let below = shown[r + 1..].iter().take_while(|f| k.union == UnionV::Start && continues(f, an, x)).map(|f| f.height).sum::<f32>();
                let c = &mut m.cells[j];
                let room = m.height + below - c.margin[0] - c.margin[2];
                let across = (c.w - k.margin[1] - k.margin[3]).max(4.);
                let outside = self.over;
                self.over = k.background.or(outside);
                let said = (f.height + below > 0., f.height > 0. && f.exact);
                let before = std::mem::take(&mut self.says_page);
                let mut p = self.turned_cell(k, room, said, across);
                if self.says_page {
                    self.keep_turned(k, room, said, across, &mut p);
                }
                self.says_page |= before;
                self.over = outside;
                c.height = p.height + c.margin[0] + c.margin[2];
                (c.pieces, c.vertical) = (VecDeque::from([p]), Vertical::Top);
                if !m.exact && k.union == UnionV::No {
                    m.height = m.height.max(c.height);
                }
            }
            if !m.exact {
                m.height = m.height.max(2.);
            }
            if f.rtl {
                for c in &mut m.cells {
                    c.x = total - c.x - c.w;
                    c.borders.swap(1, 3);
                    c.margin.swap(1, 3);
                }
            }
            rows.push(m);
        }
        // Vertical merges: how many rows they span and whether their text forces the last one to grow.
        for i in 0..rows.len() {
            for j in 0..rows[i].cells.len() {
                let k = &rows[i].cells[j];
                if k.union != UnionV::Start {
                    continue;
                }
                let (x, height) = (k.x, k.height);
                let mut end = i + 1;
                while end < rows.len() && rows[end].cells.iter().any(|q| q.union == UnionV::Continue && (q.x - x).abs() < 0.5) {
                    end += 1;
                }
                let any: f32 = rows[i..end].iter().map(|f| f.height).sum();
                if height > any && !rows[end - 1].exact {
                    rows[end - 1].height += height - any;
                }
                let (background, ab) = (rows[i].cells[j].background, rows[end - 1].cells.iter().find(|q| (q.x - x).abs() < 0.5).map(|q| q.borders[2]));
                for (n, f) in rows[i + 1..end].iter_mut().enumerate() {
                    if let Some(q) = f.cells.iter_mut().find(|q| (q.x - x).abs() < 0.5) {
                        q.background = q.background.or(background);
                        q.borders[0] = None;
                        if i + 1 + n + 1 < end {
                            q.borders[2] = None;
                        }
                    }
                }
                let q = &mut rows[i].cells[j];
                q.spans = end - i;
                if end > i + 1 {
                    q.borders[2] = None;
                    let _ = ab;
                }
            }
        }
        rows
    }

    /// The text of a cell turned a quarter, `across` wide and at least `room` high, which the
    /// document may have said, and be exact.
    pub(crate) fn turned_cell(&mut self, k: &Cell, room: f32, (said, exact): (bool, bool), across: f32) -> Piece {
        self.in_cell = true;
        let mut length = room.max(4.);
        // One inside another does not measure: each level would double the work.
        let nested = std::mem::replace(&mut self.in_turned, true);
        if nested && !said {
            length = LONGEST / 4.;
        } else if !exact && !nested {
            // At least its longest word; if nothing says the height, its longest line.
            let v = self.stack_up(&k.blocks, LONGEST);
            let texts = v.iter().map(|p| &p.d.texts);
            let least = if said { texts.flatten().map(|t| t.w).fold(0f32, f32::max) } else { texts.map(|t| line_length(t)).fold(0f32, f32::max) + 0.5 };
            length = length.max(least.min(LONGEST));
        }
        self.in_cell = true;
        let mut v = self.stack_up(&k.blocks, length);
        let tall = |v: &[Piece]| v.iter().map(|p| p.height).sum::<f32>();
        let mut total = tall(&v);
        // What does not fit across would be over the next cell: the row grows, up to a page.
        let most = self.text_height() * 0.9;
        for _ in 0..4 {
            if exact || nested || total <= across + 0.5 || length >= most {
                break;
            }
            length = (length * (total / across).clamp(1.1, 4.)).min(most);
            self.in_cell = true;
            v = self.stack_up(&k.blocks, length);
            total = tall(&v);
        }
        self.in_turned = nested;
        let free = (across - total).max(0.);
        let mut y = match k.vertical {
            Vertical::Top => 0.,
            Vertical::Center => free / 2.,
            Vertical::Bottom => free,
        };
        let mut o = Piece::default();
        o.height = length;
        for p in v {
            o.notes.extend(p.notes);
            o.d.put(p.d, 0., y);
            y += p.height;
        }
        o.d = o.d.turned(k.turn, length, across);
        o
    }

    /// Splits the content of the vertical merges that start at row `i`: what does not fit in
    /// `stub` moves to the first row of the next page.
    pub(crate) fn split_merges(t: &mut LaidTable, i: usize, stub: f32) {
        for j in 0..t.rows[i].cells.len() {
            let (x, spans, height) = (t.rows[i].cells[j].x, t.rows[i].cells[j].spans, t.rows[i].cells[j].height);
            if spans < 2 || t.rows[i].exact {
                continue;
            }
            let end = (i + spans).min(t.rows.len());
            let mut n = i;
            let mut any = 0f32;
            while n < end && (n == i || any + t.rows[n].height <= stub + 0.1) {
                any += t.rows[n].height;
                n += 1;
            }
            let Some(k) = t.rows.get(n).filter(|_| n < end).and_then(|f| f.cells.iter().position(|q| (q.x - x).abs() < 0.5)) else { continue };
            let c = &mut t.rows[i].cells[j];
            c.spans = n - i;
            if height <= any + 0.1 {
                continue;
            }
            let m = c.margin[0] + c.margin[2];
            let mut in_use = m;
            let mut fit = 0;
            while fit < c.pieces.len() && in_use + c.pieces[fit].height <= any + 0.1 {
                in_use += c.pieces[fit].height;
                fit += 1;
            }
            // Nor here is a first line left alone, if something else stays.
            if let Some(k) = (0..fit).rev().find(|k| !c.pieces[*k].tied).filter(|_| fit < c.pieces.len()) {
                in_use -= c.pieces.range(k + 1..fit).map(|p| p.height).sum::<f32>();
                fit = k + 1;
            }
            let queue = c.pieces.split_off(fit);
            (c.height, c.vertical) = (in_use, Vertical::Top);
            let margin = c.margin;
            let height = queue.iter().map(|p| p.height).sum::<f32>() + m;
            let q = &mut t.rows[n].cells[k];
            (q.pieces, q.height, q.margin, q.vertical) = (queue, height, margin, Vertical::Top);
            (q.union, q.spans) = (UnionV::Start, end - n);
            Self::grow(t, n, k);
        }
    }
    pub(crate) fn fit_merges(t: &mut LaidTable, i: usize) {
        for j in 0..t.rows[i].cells.len() {
            if t.rows[i].cells[j].spans > 1 {
                Self::grow(t, i, j);
            }
        }
    }
    /// The last row of a merge grows if its content does not fit.
    fn grow(t: &mut LaidTable, i: usize, j: usize) {
        let c = &t.rows[i].cells[j];
        let end = (i + c.spans).min(t.rows.len());
        let is_missing = c.height - t.rows[i..end].iter().map(|f| f.height).sum::<f32>();
        if is_missing > 0. && !t.rows[end - 1].exact {
            t.rows[end - 1].height += is_missing;
        }
    }

    /// Row `i` is the first one of a page: the line that it shares with the row above is drawn here too.
    pub(crate) fn begins(t: &mut LaidTable, i: usize) {
        for c in t.rows.get_mut(i).into_iter().flat_map(|r| &mut r.cells) {
            c.borders[0] = c.borders[0].or(c.above);
        }
    }

    /// Draws row `i`. Borders go separately so they end up above the shading.
    pub(crate) fn paint_row(t: &mut LaidTable, i: usize, d: &mut DrawList, borders: &mut Vec<Command>, notes: &mut Vec<usize>, y: f32, repeat: bool) {
        let most = t.rows[i].cells.iter().map(|c| c.spans).max().unwrap_or(1).min(1000);
        let heights: Vec<f32> = t.rows[i..].iter().take(most).map(|f| f.height).collect();
        let f = &mut t.rows[i];
        let h = f.height;
        for c in &mut f.cells {
            let x = t.x + c.x;
            // A merge down takes the shading of its first cell, over all its rows.
            if let Some(color) = c.background.filter(|_| c.union != UnionV::Continue) {
                let h = if c.spans > 1 { heights.iter().take(c.spans).sum() } else { h };
                d.cmds.push(Command::Rect { x, y, w: c.w, h, color });
            }
            // The rules take the place that the rows leave for them: under the edge, but the last one.
            let top = y + border_width(&c.borders[0]) / 2.;
            let below = border_width(&c.borders[2]) / 2.;
            let bottom = y + h + if f.last { -below } else { below };
            side(borders, &c.borders[0], x, top, x + c.w, top);
            side(borders, &c.borders[2], x, bottom, x + c.w, bottom);
            // At the top and the bottom they meet the middle of the thin rules: on the screen, those
            // that went on to the edge stuck out a pixel.
            let corner = |k: usize| (border_width(&c.borders[k]) / 2.).min(0.25);
            let (from, to) = (y + if i == 0 { corner(0) } else { 0. }, y + h - if f.last { corner(2) } else { 0. });
            side(borders, &c.borders[3], x, from, x, to);
            side(borders, &c.borders[1], x + c.w, from, x + c.w, to);
            let total: f32 = heights.iter().take(c.spans).sum();
            let free = (total - c.height).max(0.);
            let mut cy = y + c.margin[0]
                + match c.vertical {
                    Vertical::Top => 0.,
                    Vertical::Center => free / 2.,
                    Vertical::Bottom => free,
                };
            if f.exact {
                d.cmds.push(Command::Clip { x, y, w: c.w, h });
            }
            let pieces = if repeat { c.pieces.clone() } else { std::mem::take(&mut c.pieces) };
            for p in pieces {
                let inner = p.row.is_some();
                let mut p = drawn(p);
                notes.extend(&p.notes);
                let a = p.height;
                // The bar of a changed line goes in the margin of the page, not in the cell beside it.
                let from = if inner { 0 } else { p.d.cmds.len().saturating_sub(1) };
                for k in (from..p.d.cmds.len()).rev() {
                    if let Command::Line { x0, x1, y0, y1, color: 0x404040, thickness, dash } = p.d.cmds[k] {
                        if x0 == crate::paragraph::BAR && x1 == x0 {
                            p.d.cmds.remove(k);
                            borders.push(Command::Line { x0, x1, y0: y0 + cy, y1: y1 + cy, color: 0x404040, thickness, dash });
                        }
                    }
                }
                d.put(p.d, x + c.margin[3], cy);
                cy += a;
            }
            if f.exact {
                d.cmds.push(Command::EndClip);
            }
        }
    }

    /// Separates what fits in `stub`. The original row keeps the rest. `None` if nothing fits.
    pub(crate) fn split_row(f: &mut LaidRow, stub: f32, forced: bool) -> Option<LaidRow> {
        let fit = Self::fitting(f, stub, forced)?;
        Some(Self::take(f, fit))
    }

    /// It only looks at the pieces that fit, and at the next one.
    fn fitting(f: &LaidRow, stub: f32, forced: bool) -> Option<Fit> {
        // With a merge that continues further down, it is only split if there is no other way.
        let joins = f.cells.iter().any(|c| c.spans > 1 && !c.pieces.is_empty());
        if (f.exact || f.cant_split || joins) && !forced {
            return None;
        }
        let mut cells = vec![];
        for c in &f.cells {
            let mut h = c.margin[0] + c.margin[2];
            let mut n = 0;
            let mut part = None;
            for p in &c.pieces {
                if h + p.height > stub {
                    part = p.row.as_ref().and_then(|t| Self::fitting(&t.rows[0], stub - h, forced && n == 0));
                    if part.is_some() || !(forced && n == 0) {
                        break;
                    }
                }
                h += p.height;
                n += 1;
            }
            // A first line is not left alone, unless the row is already at the top of the page.
            if n < c.pieces.len() && part.is_none() && !forced {
                let k = (0..n).rev().find(|k| !c.pieces[*k].tied).map_or(0, |k| k + 1);
                h -= c.pieces.range(k..n).map(|p| p.height).sum::<f32>();
                n = k;
            }
            if n == 0 && part.is_none() && !c.pieces.is_empty() {
                return None;
            }
            h += part.as_ref().map_or(0., |p| p.height);
            cells.push((n, h, part));
        }
        if cells.iter().zip(&f.cells).all(|(k, c)| k.0 == c.pieces.len()) {
            return None;
        }
        let height = cells.iter().map(|k| k.1).fold(0f32, f32::max).min(stub.max(1.));
        Some(Fit { cells, height })
    }

    /// Takes out of the row what fits, without copying what stays.
    fn take(f: &mut LaidRow, fit: Fit) -> LaidRow {
        let mut part = LaidRow { height: fit.height, exact: false, cant_split: false, keep: false, last: false, cells: vec![] };
        let mut rest = 0f32;
        for (c, (n, _, inner)) in f.cells.iter_mut().zip(fit.cells) {
            let mut pieces: VecDeque<Piece> = c.pieces.drain(..n).collect();
            let mut taken: f32 = pieces.iter().map(|p| p.height).sum();
            if let (Some(inner), Some(p)) = (inner, c.pieces.front_mut()) {
                if let Some(t) = &mut p.row {
                    let first = Self::take(&mut t.rows[0], inner);
                    let height = t.rows[0].height;
                    pieces.push_back(waiting(LaidTable { x: t.x, rows: vec![first], borders: vec![], p: 0, rtl: t.rtl }));
                    taken += p.height - height;
                    p.height = height;
                }
            }
            let m = c.margin[0] + c.margin[2];
            part.cells.push(LaidCell {
                above: None,
                x: c.x,
                w: c.w,
                height: pieces.iter().map(|p| p.height).sum::<f32>() + m,
                pieces,
                background: c.background,
                borders: [c.borders[0], c.borders[1], c.borders[2].or(c.borders[0]), c.borders[3]],
                margin: c.margin,
                vertical: Vertical::Top,
                union: c.union,
                spans: 1,
            });
            c.height = if c.pieces.len() <= ADDED { c.pieces.iter().map(|p| p.height).sum::<f32>() + m } else { (c.height - taken).max(m) };
            c.vertical = Vertical::Top;
            c.borders[0] = c.borders[0].or(c.borders[2]);
            // What remains of a merge also gets the following rows.
            if c.spans == 1 {
                rest = rest.max(c.height);
            }
        }
        // One of an exact height is still cut where it said.
        f.height = if f.exact { (f.height - part.height).max(2.) } else { rest.max(2.) };
        part
    }
}
