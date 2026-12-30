//! Tables with a place of their own (`w:tblpPr`): the text goes round them. They hang from the
//! paragraph that comes next, as in Word and LibreOffice.
use super::{ColumnStart, Engine, Excluded, Frame, MAX_BESIDE, Piece, locate_axis, spaces};
use crate::DrawList;
use crate::table::LaidTable;
use document::typography::TableFloat;
use document::{Block, Paragraph, RelativeTo, Section, Table, WrapSide};

/// More of them on a page go in the text, one after another.
const MOST: usize = 100;
/// Times a page is laid out again because one of them goes over the text before it.
const AGAIN: usize = 12;

pub(super) fn floats(b: &Block) -> bool {
    matches!(b, Block::Table(t) if t.float.is_some())
}
/// What comes next in the text.
pub(super) fn next_of(b: &[Block]) -> Option<&Block> {
    b.iter().find(|b| !floats(b))
}

/// Where a header or a footer is on the paper.
#[derive(Clone, Copy)]
pub(super) struct Paper {
    pub page: (f32, f32),
    pub margin: [f32; 4],
    /// Of the first line of its text.
    pub top: f32,
}
impl Paper {
    pub fn of(s: &Section, left: f32, w: f32, top: f32) -> Paper {
        Paper { page: (s.width, s.height), margin: [left, s.margin[0], w, s.height - s.margin[0] - s.margin[2]], top }
    }
}

/// A page that is laid out again from its first block, with the tables of `fixed` where they were
/// the first time, by their blocks.
#[derive(Default)]
pub(super) struct Again {
    start: Option<ColumnStart>,
    page: usize,
    col: usize,
    y_max: f32,
    times: usize,
    fixed: Vec<(usize, Option<((f32, f32), Excluded)>)>,
}

impl<'a> Engine<'a> {
    /// What comes after the block `i` of the text. Looked for once for all the tables in a row.
    pub(super) fn next_text<'b>(&mut self, b: &'b [Block], i: usize) -> Option<&'b Block> {
        if !(self.gap.0..self.gap.1).contains(&i) {
            self.gap = (i, i + 1 + b[i + 1..].iter().take_while(|b| floats(b)).count());
        }
        b.get(self.gap.1)
    }
    /// Where a header or a footer goes. The place of a footer depends on the height of its text.
    pub(super) fn paper_of(&mut self, z: &[Block], s: &Section, left: f32, footer: bool, w: f32) -> Paper {
        let top = if footer {
            let text: Vec<Block> = z.iter().filter(|b| !floats(b)).cloned().collect();
            let room = std::mem::replace(&mut self.room, s.height);
            let h = self.stack_up(&text, w).iter().map(|p| p.height).sum::<f32>();
            self.room = room;
            s.height - s.footer_dist - h
        } else {
            s.header_dist
        };
        Paper::of(s, left, w, top)
    }
    /// The table drawn in one piece, at the corner.
    pub(super) fn whole_table(t: &mut LaidTable) -> (DrawList, Vec<usize>, f32) {
        let (mut d, mut borders, mut notes, mut y) = (DrawList::default(), vec![], vec![], 0.);
        for i in 0..t.rows.len() {
            Engine::paint_row(t, i, &mut d, &mut borders, &mut notes, y, false);
            y += t.rows[i].height;
        }
        d.cmds.append(&mut borders);
        (d, notes, y)
    }

    /// One of a cell, a box, a note, a header or a footer, whose text goes round it: `false` if it
    /// has to go in its place of the text. `used` is what there is above it, and `seen`, that the pages
    /// have to know of the table.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn stack_table(&mut self, t: &Table, ant: Option<&Paragraph>, rest: &[Block], w: f32, used: f32, (paper, seen): (Option<Paper>, bool), beside: &mut Vec<Excluded>, v: &mut Vec<Piece>) -> bool {
        let Some(f) = &t.float else { return false };
        let Some(Block::Paragraph(q)) = next_of(rest) else { return false };
        if beside.len() >= MAX_BESIDE || paper.is_none() && f.v.0 != RelativeTo::Text {
            return false;
        }
        let source = t;
        let before = std::mem::take(&mut self.says_page);
        let mut t = self.measure_table(t, w);
        let says = std::mem::replace(&mut self.says_page, before);
        self.says_page |= says;
        t.x = 0.;
        let (wide, high) = (t.borders.last().copied().unwrap_or(0.), t.rows.iter().map(|r| r.height).sum::<f32>());
        let start = used + spaces(q, ant, None, self.doc.add_spacing).0;
        let at = match paper {
            None => Frame { page: [0., 0., w, 0.], margin: [0., 0., w, 0.], column: (0., w), paragraph: start, odd: true },
            Some(p) => {
                let (x, y) = (p.margin[0], p.top);
                Frame { page: [-x, -y, p.page.0, p.page.1], margin: [0., p.margin[1] - y, p.margin[2], p.margin[3]], column: (0., w), paragraph: start, odd: true }
            }
        };
        let (mut x, mut y) = locate_axis(f.h, f.v, (wide, high), &at);
        if paper.is_none() {
            (x, y) = (x.clamp(0., (w - wide).max(0.)), y.max(0.));
        }
        if !f.overlap {
            y = below(beside, [x, y, wide, high]);
        }
        beside.push(kept_free(f, [x, y, wide, high]));
        let (mut d, notes, mut top) = Engine::whole_table(&mut t);
        for i in (0..t.rows.len()).rev().filter(|_| seen) {
            top -= t.rows[i].height;
            d.tables.extend(t.on_page(i, top));
        }
        d.tables.reverse();
        // Nothing of it goes to another page than the text it hangs from.
        let mut z = Piece { notes, floating: true, tied: true, ..Default::default() };
        z.d.put(d, x, y - used);
        if says {
            self.keep_around(source, w, (x, y - used), &mut z);
        }
        v.push(z);
        true
    }

    /// Takes the page that is being filled as it is before its first block, to come back to it:
    /// `block`, or the one before if it is all here.
    pub(super) fn remember_start(&mut self, a: &mut Again, block: usize, last: Option<usize>) {
        let began = self.began.take();
        if self.page_list.len() == a.page {
            return;
        }
        *a = Again { page: self.page_list.len(), ..Default::default() };
        if let (Some(mut start), Some(k)) = (began, last) {
            start.6 = k;
            (a.col, a.y_max, a.start) = (0, start.2, Some(start));
        } else if self.remaining_notes.is_empty() && self.drop.is_none() {
            (a.start, a.col, a.y_max) = (Some(self.column_start(block)), self.col, self.y_max);
        }
    }
    /// Lays out the page again from its first block, once the table of `block` is known to go at `at`,
    /// or not to stay on this page. Says from which block to go on.
    fn go_again(&mut self, a: &mut Again, block: usize, at: Option<((f32, f32), Excluded)>) -> Option<usize> {
        let start = a.start.as_ref().filter(|s| s.6 < block && a.times < AGAIN)?;
        let mut page = start.1.clone()?;
        a.times += 1;
        a.fixed.retain(|f| f.0 != block);
        a.fixed.push((block, at));
        page.exclusions.extend(a.fixed.iter().filter_map(|f| Some(f.1.as_ref()?.1.clone())));
        self.page_list.truncate(a.page);
        // Those taken of what is laid out again.
        if let Some(v) = &mut self.checkpoints {
            while v.pop_if(|h| h.page_list > a.page || h.page_list == a.page && h.block > start.6).is_some() {}
        }
        *self.page_list.last_mut()? = page;
        (self.y, self.ceiling, self.floor, self.is_blank, self.col, self.y_max) = (start.2, start.3, start.4, start.5, a.col, a.y_max);
        self.remaining_notes.clear();
        self.say_page();
        Some(start.6)
    }
    /// The text pushed aside took a table from `block` on, and its paragraph, to another page: the one
    /// before is laid out again without it.
    pub(super) fn strayed(&mut self, a: &mut Again, block: usize) -> Option<usize> {
        if self.page_list.len() == a.page {
            return None;
        }
        let table = a.fixed.iter().find(|f| f.0 >= block && f.1.is_some())?.0;
        self.go_again(a, table, None)
    }

    /// Lays out the table `b[i]` where it says. If it goes over the text before it on the page, the
    /// block from which that text has to be laid out again.
    pub(super) fn place_table(&mut self, b: &'a [Block], i: usize, ant: Option<&'a Paragraph>, again: &mut Again) -> Option<usize> {
        let Block::Table(source) = &b[i] else { return None };
        let f = source.float.as_deref()?;
        let next = match self.next_text(b, i) {
            Some(Block::Paragraph(q)) => Some(q),
            _ => None,
        };
        // It goes to the page of its paragraph.
        let mut before = 0.;
        if let Some(q) = next {
            if q.prop.page_break_before && !self.is_blank {
                self.new_page();
            }
            before = spaces(q, ant, None, self.doc.add_spacing).0;
            if !self.is_blank && self.y + before + self.empty_height(q) > self.background() {
                self.next_column();
            }
            if self.is_blank && self.page_list.len() > 1 && self.col == 0 && !self.page_idx().first_line {
                before = 0.;
            }
        }
        if let Some(from) = self.strayed(again, i) {
            return Some(from);
        }
        let (mut t, mut how) = self.table_plan(source, self.col_width());
        let n = t.rows.len();
        self.measure_rows(&mut t, &mut how, n);
        let mut how = super::rows::Rows::whole(source, how);
        if t.rows.is_empty() {
            return None;
        }
        t.x = 0.;
        let (wide, high) = (t.borders.last().copied().unwrap_or(0.), t.rows.iter().map(|r| r.height).sum::<f32>());
        let known = if again.page == self.page_list.len() { again.fixed.iter().rev().find(|x| x.0 == i).map(|x| x.1.as_ref().map(|k| k.0)) } else { None };
        let (x, mut y) = match known {
            Some(Some(at)) => at,
            _ => self.place_of(f, (wide, high), self.y + before),
        };
        let (s, floor) = (self.s(), self.background());
        // What says that it goes under the text of the body stays whole there.
        let under = f.v.0 != RelativeTo::Text && y + t.rows[0].height > floor + 0.1 && high <= s.height;
        if under {
            y = y.min(s.height - high);
        } else if y + t.rows[0].height > floor && y > self.ceiling + 0.5 && t.rows[0].height < self.floor - self.ceiling {
            // Not even its first row fits.
            self.next_column();
            y = if f.v.0 == RelativeTo::Text { self.place_of(f, (wide, high), self.y).1.max(self.ceiling) } else { self.ceiling };
        }
        if !f.overlap {
            let of_story = self.page_idx().of_story;
            y = below(&self.page_idx().exclusions[of_story..], [x, y, wide, high]);
        }
        let end = if under { y + high } else { (y + high).min(floor) };
        let free = kept_free(f, [x, y, wide, end - y]);
        if known.is_none() && self.over_text(&free, again) {
            if let Some(from) = self.go_again(again, i, Some(((x, y), free))) {
                return Some(from);
            }
        }
        let (page, col) = (self.page_list.len(), self.col);
        let (old, blank, most) = (self.y, self.is_blank, self.y_max);
        if under {
            let (mut d, notes, _) = Engine::whole_table(&mut t);
            let mut top = 0.;
            for i in 0..t.rows.len() {
                d.tables.extend(t.on_page(i, top));
                top += t.rows[i].height;
            }
            self.page_idx().body.put(d, x, y);
            self.touch();
            let notes = self.measure_notes(&notes);
            self.set_notes(notes);
        } else {
            // At the top of the text, its first row is split if it has to.
            (self.y, self.is_blank) = (y, y <= self.ceiling + 0.5);
            y = self.place_rows(t, &mut how, Some((x, f, (wide, high))), false, &[]);
        }
        let end = if under { y + high } else { self.y };
        let moved = (page, col) != (self.page_list.len(), self.col);
        let x = if moved { self.place_of(f, (wide, high), 0.).0 } else { x };
        if moved || !matches!(known, Some(Some(_))) {
            self.page_idx().exclusions.push(kept_free(f, [x, y, wide, end - y]));
        }
        (self.y, self.is_blank, self.y_max) = if moved { (self.ceiling, true, self.ceiling) } else { (old, blank, most) };
        // With no room left beside it nor under it, the text goes to the next page.
        if self.is_blank {
            let line = next.map_or(12., |q| self.empty_height(q));
            self.is_blank = self.band(self.y, line).0 + line <= self.background();
        }
        None
    }
    pub(super) fn has_room_for_float(&self) -> bool {
        self.page_list.last().is_some_and(|p| p.exclusions.len() < p.of_story + MOST)
    }
    /// Its corner on the page, if its paragraph is at `paragraph`.
    pub(super) fn place_of(&self, f: &TableFloat, size: (f32, f32), paragraph: f32) -> (f32, f32) {
        let s = self.s();
        let at = Frame {
            page: [0., 0., s.width, s.height],
            margin: [self.margins()[3], s.margin[0], s.width - s.margin[1] - s.margin[3], s.height - s.margin[0] - s.margin[2]],
            column: (self.x_col(), self.col_width()),
            paragraph,
            odd: true,
        };
        let (x, y) = locate_axis(f.h, f.v, size, &at);
        // Never off the paper.
        (x.clamp(-size.0 / 2., s.width - size.0 / 2.), y.max(0.))
    }
    /// A table of the text where an object takes part of the width: past it if there is room for the
    /// table, and if not, under it.
    pub(super) fn beside_or_under(&mut self, t: &mut LaidTable, (a, b): (f32, f32), w: f32) {
        let wide = t.borders.last().copied().unwrap_or(0.);
        let x = self.x_col();
        let meets = |e: &Excluded, y: f32, h: f32| e.bbox[1] < y + h && e.bbox[1] + e.bbox[3] > y + 0.01 && e.bbox[0] < x + t.x + wide && e.bbox[0] + e.bbox[2] > x + t.x;
        let Some(p) = self.page_list.last() else { return };
        let first = t.rows.first().map_or(10., |r| r.height);
        if !p.exclusions.iter().any(|e| meets(e, self.y, first)) {
            return;
        }
        if wide <= b - a + 0.5 {
            t.x = t.x.clamp(a, (b - wide).max(a));
            return;
        }
        if wide > w + 0.5 {
            return;
        }
        for _ in 0..p.exclusions.len() {
            let Some(e) = p.exclusions.iter().find(|e| meets(e, self.y, first)) else { break };
            self.y = e.bbox[1] + e.bbox[3];
        }
    }
    /// Whether there is text already where a table goes, of the blocks that can be laid out again.
    fn over_text(&self, free: &Excluded, a: &Again) -> bool {
        let (Some(p), Some(before)) = (self.page_list.last(), a.start.as_ref().and_then(|s| s.1.as_ref())) else { return false };
        let [x, y, w, h] = free.bbox;
        // What other tables with a place of their own say is not moved.
        let still = |t: &crate::PageText| p.exclusions.iter().any(|e| e.bbox[0] <= t.x + 0.1 && e.bbox[0] + e.bbox[2] >= t.x + t.w - 0.1 && e.bbox[1] <= t.y + 0.1 && e.bbox[1] + e.bbox[3] >= t.y + t.h - 0.1);
        a.page == self.page_list.len() && p.body.texts.iter().skip(before.body.texts.len()).any(|t| t.w > 0. && t.x < x + w && t.x + t.w > x && t.y + 0.1 < y + h && t.y + t.h > y + 0.1 && !still(t))
    }
}

/// What the text leaves free for a table at `[x, y, w, h]`.
fn kept_free(f: &TableFloat, [x, y, w, h]: [f32; 4]) -> Excluded {
    let d = f.distance;
    Excluded { bbox: [x - d[3], y - d[0], w + d[1] + d[3], h + d[0] + d[2]], whole: false, side: WrapSide::Both, contour: None }
}
/// The first height from that of `bbox` on where it is not over any other.
fn below(others: &[Excluded], [x, mut y, w, h]: [f32; 4]) -> f32 {
    for _ in 0..=others.len() {
        let meets = |e: &&Excluded| e.bbox[0] < x + w && e.bbox[0] + e.bbox[2] > x && e.bbox[1] < y + h && e.bbox[1] + e.bbox[3] > y + 0.01;
        let Some(e) = others.iter().find(meets) else { break };
        y = e.bbox[1] + e.bbox[3];
    }
    y
}
