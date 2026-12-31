//! Placement on pages: columns, notes, floating objects, headers and footers.
use ooxml::light_sort::LightSort as _;
use crate::paragraph::{Atom, Line, Break, Kind};
use crate::table::side;
use crate::{Checkpoints, Relaid, DrawList, Page, After, SourcePos};
use render::{Fonts, Command, Dash};
use document::*;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

mod crowded;
mod drop_cap;
mod float_tables;
mod frames;
pub(crate) mod heads;
mod letterhead;
mod line_numbers;
pub(crate) mod page_fields;
mod rows;
pub(crate) mod linked;

/// Indivisible piece of a content stack.
#[derive(Clone, Debug, Default)]
pub(crate) struct Piece {
    pub height: f32,
    pub d: DrawList,
    pub notes: Vec<usize>,
    /// A floating object: in the body it does not take height.
    floating: bool,
    /// What its last line does not need at the end of a page.
    lead: f32,
    /// A line that is not left alone, without the next one, at the end of a page.
    pub tied: bool,
    /// The row of a table inside a cell, still to be drawn (`table::drawn`).
    pub row: Option<Box<crate::table::LaidTable>>,
    /// If what it says depends on its page, how to lay it out again on another one.
    pub page: Option<Box<page_fields::Paged>>,
}
#[derive(Clone, PartialEq)]
struct Excluded {
    bbox: [f32; 4],
    whole: bool,
    side: WrapSide,
    /// The text goes round this in that box, and not round all of it.
    contour: Option<Arc<crate::contour::Strips>>,
}
impl Excluded {
    /// What the text leaves free for an object in `x`, `y`.
    fn of(o: &Object, a: &Anchor, x: f32, y: f32) -> Excluded {
        Excluded::within(o, a, x, y, &mut 0)
    }
    /// The same when the outlines of its page have already cost so much.
    fn within(o: &Object, a: &Anchor, x: f32, y: f32, spent: &mut usize) -> Excluded {
        let whole = a.fitting == Wrap::TopAndBottom;
        let strips = if whole || *spent >= crate::contour::PER_PAGE { None } else { crate::contour::Strips::of(o, a) };
        match strips.inspect(|(c, _)| *spent += c.cost) {
            Some((c, b)) => Excluded { bbox: [x + b[0], y + b[1], b[2], b[3]], whole, side: a.side, contour: Some(Arc::new(c)) },
            None => Excluded { bbox: kept_free(o, a, x, y), whole, side: a.side, contour: None },
        }
    }
    /// From where to where it goes in the lines from `y` down to `y + height`.
    fn parts(&self, y: f32, height: f32) -> Parts {
        match &self.contour {
            None => Parts::One([self.bbox[0], self.bbox[0] + self.bbox[2]]),
            Some(c) => {
                let mut v = c.within(y - self.bbox[1], height);
                v.iter_mut().flatten().for_each(|x| *x += self.bbox[0]);
                Parts::Several(v)
            }
        }
    }
    /// Where a line that does not fit beside it may go: under it or, if it is not a box, where all
    /// of its parts leave room.
    fn under(&self, y: f32, height: f32, leaves: &dyn Fn([f32; 2]) -> bool) -> f32 {
        let [x, top, _, h] = self.bbox;
        match &self.contour {
            None => top + h,
            Some(c) => top + c.next(y - top, height, &|p| leaves(p.map(|v| v + x))),
        }
    }
}
enum Parts {
    One([f32; 2]),
    Several(Vec<[f32; 2]>),
}
impl std::ops::Deref for Parts {
    type Target = [[f32; 2]];
    fn deref(&self) -> &[[f32; 2]] {
        match self {
            Parts::One(p) => std::slice::from_ref(p),
            Parts::Several(v) => v,
        }
    }
}
#[derive(Clone, Default)]
struct PageState {
    sec: usize,
    /// The last section with something on it: one may begin in the middle of a page.
    until: usize,
    num: i64,
    first_line: bool,
    body: DrawList,
    behind: DrawList,
    in_front: DrawList,
    /// The floating objects in those two, to order them by depth.
    layers: Vec<crate::depth::Layer>,
    notes: Vec<Piece>,
    notes_height: f32,
    exclusions: Vec<Excluded>,
    /// What the outlines of the objects of the text have cost.
    outlined: usize,
    /// How many of them, the first ones, are of the header and the footer: every page has them.
    of_story: usize,
    /// Body lines to number, and the number of the first one.
    lines: Vec<line_numbers::Numbered>,
    first_number: u32,
    /// Where the texts of the current section start in `body`.
    section_texts: usize,
    /// Notes referred to, if they are numbered by page.
    refs: Vec<usize>,
    /// Where the text placed so far ends.
    bottom: f32,
    /// If some field shows them, the headings that begin on the page, and the last ones before it.
    headings: Vec<Heading>,
    earlier: Arc<Vec<Heading>>,
}
/// Pages just laid out, with what is needed to go on from them.
#[derive(Default)]
pub(crate) struct Laid {
    pub pages: Vec<Page>,
    pub points: Vec<Checkpoint>,
    pub rooms: Vec<heads::Room>,
    /// The number of pages, of the document or of a section, is written somewhere; the last, in the
    /// text itself, that may have been laid out before knowing it.
    pub shows_total: bool,
    pub shows_sections: bool,
    pub uses_total: bool,
}
/// How many pages there are, as the ones laid out say.
pub(crate) struct Counted {
    pub count: usize,
    pub shows_total: bool,
    pub sections: Arc<[u32]>,
    pub shows_sections: bool,
    /// The pages of each section as they are now, up to where they are right.
    pub ranges: heads::Ranges,
}
type StoryKey = (usize, usize, bool, u32, u32, u32);
/// Style, outline level and text of a paragraph.
type Heading = (String, Option<u8>, String);

impl PageState {
    /// The heading a field shows: the first or the last one of the page, or the one before it.
    fn heading(&self, r: &document::fields::StyleRef, last: bool) -> Option<&str> {
        let is = |h: &&Heading| r.is(&h.0, h.1);
        let here = if last { self.headings.iter().rev().find(is) } else { self.headings.iter().find(is) };
        here.or_else(|| self.earlier.iter().find(is)).map(|h| h.2.as_str())
    }
    /// The last ones there are at its end, one of each style.
    fn last_headings(&self) -> Arc<Vec<Heading>> {
        if self.headings.is_empty() {
            return self.earlier.clone();
        }
        let mut v: Vec<Heading> = vec![];
        for h in self.headings.iter().rev().chain(self.earlier.iter()) {
            if !v.iter().any(|x| x.0 == h.0 && x.1 == h.1) {
                v.push(h.clone());
            }
        }
        Arc::new(v)
    }
}

impl PageState {
    fn is_empty(&self) -> bool {
        [&self.body, &self.behind, &self.in_front].iter().all(|d| d.cmds.is_empty() && d.texts.is_empty()) && self.notes.is_empty()
    }
}

/// State when starting the first block of a page: layout can continue from here.
#[derive(Clone)]
pub(crate) struct Checkpoint {
    sec: usize,
    block: usize,
    /// In the middle of that block, which is a table.
    row: Option<rows::AtRow>,
    /// Open pages, counting the current one.
    pub(crate) page_list: usize,
    page_idx: PageState,
    y: f32,
    y_max: f32,
    ceiling: f32,
    floor: f32,
    col: usize,
    is_blank: bool,
}
impl Checkpoint {
    fn set_prints(&mut self, now: &Arc<rows::Prints>) {
        if let Some(r) = &mut self.row {
            r.prints = now.clone();
        }
    }
    /// What comes after `o`, which was laid out later: both see the same table.
    pub(crate) fn follows(&mut self, o: &Checkpoint) {
        if let Some(r) = o.row.as_ref().filter(|_| o.at(self.sec, self.block)) {
            self.set_prints(&r.prints);
        }
    }
    pub(crate) fn at(&self, sec: usize, block: usize) -> bool {
        self.sec == sec && self.block == block
    }
    /// It is not after that place.
    pub(crate) fn until(&self, at: (usize, usize)) -> bool {
        (self.sec, self.block) <= at
    }
    /// Blocks after `block` of section `sec` moved by `d` places.
    pub(crate) fn translate(&mut self, sec: usize, block: usize, d: isize) {
        if self.sec == sec && self.block > block {
            self.block = self.block.saturating_add_signed(d);
        }
    }
    /// Whether from here on everything comes out the same as from the other one.
    pub(crate) fn same(&self, o: &Checkpoint) -> bool {
        let a = |h: &Checkpoint| (h.sec, h.block, h.page_list, h.y.to_bits(), h.y_max.to_bits(), h.ceiling.to_bits(), h.floor.to_bits(), h.col, h.is_blank);
        let p = |h: &Checkpoint| (h.page_idx.sec, h.page_idx.until, h.page_idx.num, h.page_idx.first_line, h.page_idx.body.cmds.len(), h.page_idx.body.texts.len());
        let t = |(x, y): (&crate::PageText, &crate::PageText)| (x.x.to_bits(), x.y.to_bits(), x.source) == (y.x.to_bits(), y.y.to_bits(), y.source) && x.shape.text == y.shape.text;
        let drawn = |x: &DrawList, y: &DrawList| (x.cmds.len(), x.objects.len(), x.texts.len()) == (y.cmds.len(), y.objects.len(), y.texts.len()) && x.texts.iter().zip(&y.texts).all(t);
        // What the end of the block before has at the foot of the page and beside the text.
        let around = |a: &PageState, b: &PageState| {
            let n = |p: &PageState| (p.notes.len(), p.notes_height.to_bits(), p.bottom.to_bits(), p.lines.len(), p.lines.last().map(|l| (l.3, l.4)), p.first_number);
            n(a) == n(b) && a.refs == b.refs && a.exclusions == b.exclusions && drawn(&a.behind, &b.behind) && drawn(&a.in_front, &b.in_front)
                && a.notes.iter().zip(&b.notes).all(|(x, y)| x.height.to_bits() == y.height.to_bits() && drawn(&x.d, &y.d))
        };
        let row = match (&self.row, &o.row) {
            (Some(a), Some(b)) => a.same(b),
            (a, b) => a.is_none() && b.is_none(),
        };
        row && a(self) == a(o) && p(self) == p(o) && around(&self.page_idx, &o.page_idx) && self.page_idx.earlier == o.page_idx.earlier && self.page_idx.body.texts.iter().zip(&o.page_idx.body.texts).all(t)
    }
}
struct Query {
    /// Section and block that change now, and the furthest one that has since the pages were right.
    at: (usize, usize),
    touched: (usize, usize),
    old: Vec<Checkpoint>,
    /// The first ones, laid out after those earlier changes.
    fresh: usize,
    /// Pages that were right before this change.
    valid: usize,
    /// If what changes is a table with pages of its own, what it is now and its last row that is another.
    prints: Option<Arc<rows::Prints>>,
    last_row: Option<usize>,
}
/// Whether a row is one of the heading that is repeated in each page, and drawn once more.
#[derive(Clone, Copy, PartialEq)]
enum HeadRow {
    No,
    First,
    Again,
}

/// Whether a block (with its section) is far enough after another for nothing of it to matter:
/// the previous and the next block affect spacing and borders.
fn past(at: (usize, usize), touched: (usize, usize)) -> bool {
    at > (touched.0, touched.1 + 1)
}
/// How tall a cut of the text without pages is: down to its last line, or its lowest object.
fn web_height(text: f32, d: &DrawList) -> f32 {
    let objects = d.objects.iter().map(|o| o.bbox[1] + o.bbox[3]);
    objects.chain(d.texts.iter().map(|t| t.y + t.h)).fold(text, f32::max).max(1.)
}
/// Following blocks that a heading looks at so it is not left alone.
const CHAIN_LEN: usize = 8;

/// Height of the line above the footnotes: Word gives it a paragraph of 11 point text.
const NOTES_SEPARATOR: f32 = 13.4;
/// Room an object needs at each side for the text to go round both, as in Word.
const BOTH_SIDES: f32 = 72.;
const MAX_PAGES: usize = 20_000;
/// Objects of a cell or a box that its text goes round.
const MAX_BESIDE: usize = 50;
/// Rows of a table looked at to know what stays with the paragraph above it: more do not fit a page.
const MAX_TOGETHER: usize = 300;
const FIRST: usize = 3;
// Headers and footers laid out to be drawn.
#[cfg(test)]
thread_local!(pub(crate) static STORIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
// Blocks of the text and of the notes at its end that are placed.
#[cfg(test)]
thread_local!(pub(crate) static PLACED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
/// Headers and footers kept while the pages are closed: those of a few sections.
const MAX_STORIES: usize = 12;

pub(crate) struct Engine<'a> {
    pub doc: &'a Document,
    pub f: &'a mut Fonts,
    pub page_num: String,
    /// The same, to count from it, and the section it is in.
    pub page_value: (i64, usize),
    pub total: usize,
    pub uses_total: bool,
    /// The number of pages is written somewhere, headers included.
    pub shows_total: bool,
    /// The pages of each section, once known, and whether they are written somewhere.
    pub sections: Arc<[u32]>,
    pub shows_sections: bool,
    /// What is laid out is of the body, its cells, its boxes and its notes, and not of a header.
    pub in_body: bool,
    page_list: Vec<PageState>,
    sec: usize,
    /// Vertical limits of the text on the current page and column.
    ceiling: f32,
    floor: f32,
    y: f32,
    col: usize,
    /// Nothing has been placed in the column yet.
    is_blank: bool,
    y_max: f32,
    limit: Option<f32>,
    remaining_notes: VecDeque<Piece>,
    heights: HashMap<(usize, usize, bool), f32>,
    /// The same without what floats in them.
    flows: HashMap<(usize, usize, bool), crowded::Tall>,
    /// What they leave for the text.
    pub rooms: Vec<heads::Room>,
    /// Something laid out does not depend only on its text: it shows the number of the page, a
    /// field, a note or a comment.
    pub varies: bool,
    /// Something laid out since this was last cleared shows the number of its page.
    pub says_page: bool,
    /// Some piece has to be laid out again if it goes to another page.
    any_paged: bool,
    /// The next line has all its atoms, whatever they take: whether it is the last one of its paragraph.
    pub(crate) whole_line: Option<bool>,
    /// Room for the pieces of a text, kept from one to the next.
    pub chunks: Vec<(usize, usize, bool, bool)>,
    /// The cells already laid out, while a change is.
    pub cells: Option<crate::cells::Cells>,
    /// The headers and footers that are the same in all the pages, laid out: which one, section,
    /// left margin and width; what goes behind, the text and its height.
    stories: Vec<(StoryKey, Arc<(DrawList, DrawList, crowded::Tall)>)>,
    /// What the headers and footers push aside, by the same key.
    story_boxes: HashMap<(usize, usize, bool), Vec<Excluded>>,
    pub(crate) depth: usize,
    pub in_cell: bool,
    /// Inside a turned cell.
    pub in_turned: bool,
    /// The text of a box is being measured, to see how tall it is.
    pub in_grown: bool,
    /// What was drawn last has text that is past its lower edge.
    pub spills: bool,
    /// The colour behind the text that is being laid out: that of its cell, its shape or the page.
    pub over: Option<Color>,
    /// Only recorded if it is going to be edited.
    pub checkpoints: Option<Vec<Checkpoint>>,
    /// When laying out again: what changes, and the earlier milestones.
    query: Option<Query>,
    /// While the notes that go at the end are laid out, which one of all their blocks is the first of
    /// this one: for the milestones they are one more section.
    tail: Option<usize>,
    found: Option<usize>,
    /// Stops the body once this many pages are open (a quick look at a few pages).
    until: usize,
    /// Pages to lay out after the one where the change ends, and the last of them once known.
    more: Option<usize>,
    enough: Option<usize>,
    /// It stopped there.
    cut: bool,
    /// What was to be the same as before is not: everything has to be laid out.
    pub broken: bool,
    /// The row to go on from.
    start_row: Option<rows::AtRow>,
    pub stop: Option<&'a std::sync::atomic::AtomicBool>,
    /// While a section with balanced columns is laid out: the state at the first block of the last page.
    last_page: Option<ColumnStart>,
    /// A drop cap waiting for its paragraph.
    pub(crate) drop: Option<drop_cap::Pending>,
    /// Lines in a row ending with a hyphen: paragraph, where the next line starts, and how many.
    pub(crate) hyphen_run: (usize, usize, u8),
    /// Height beyond which the next `stack_up` stops (a header or footer is not laid out
    /// beyond the page, where it cannot be seen). Taken by that call; nested ones have no limit.
    room: f32,
    /// Marks of the notes numbered by page, in place of those in the document.
    pub marks: Option<Vec<String>>,
    /// The note whose first paragraph comes next: its text starts with its mark.
    pub(crate) note_now: Option<usize>,
    /// The headings of the page whose header and footer are being drawn.
    closing: Option<(Vec<Heading>, Arc<Vec<Heading>>)>,
    /// Levels of the bidirectional algorithm of the paragraph whose atoms are being made.
    pub(crate) bidi: Option<crate::bidi_line::ParaBidi>,
    /// The text boxes whose text goes on in others, once one is met.
    chains: Option<Box<linked::Chains<'a>>>,
    /// The paragraph being written, whose shapes are seen straight; 0, none.
    pub(crate) straight: u32,
    /// The chain of boxes that has it: all of them are.
    straight_chain: Option<u32>,
    /// Pictures of the effects of its shapes.
    shining: crate::art::Kept,
    /// The header or footer that the next `stack_up` lays out, and what its tables with text around
    /// them take of it, by its corner.
    paper: Option<float_tables::Paper>,
    /// What is stacked is the header or the footer that is drawn: the pages know of its tables.
    story: bool,
    /// While there may be tables with text around them: the last page as it began, if the block that
    /// is being laid out is whole in it.
    watch: bool,
    began: Option<ColumnStart>,
    /// Between these two blocks of the text there are only such tables.
    gap: (usize, usize),
    taken: Vec<Excluded>,
    /// The grid of the section (`Section::grid`).
    pub(crate) grid: f32,
}

/// Pages, the last one, `y`, `ceiling`, `floor`, `is_blank` and the block where columns start.
type ColumnStart = (usize, Option<PageState>, f32, f32, f32, bool, usize);

/// What an object draws, with the link of the whole of it and, over that, those of its areas: of
/// several links at a place, the last one counts.
fn linked(mut d: DrawList, o: &Object, link: &Option<Arc<str>>) -> DrawList {
    if let Some(target) = link.clone() {
        d.links.insert(0, crate::PageLink { turn: 0., bbox: [0., 0., o.width, o.height], target });
    }
    d.links.extend(o.areas().into_iter().rev().map(|(bbox, target)| crate::PageLink { turn: 0., bbox, target }));
    d
}
/// The blocks of a header or footer without their floating objects, and these with their paragraph,
/// their link and where they are in the text.
#[allow(clippy::type_complexity)]
fn apart(z: &[Block]) -> (Vec<Block>, Vec<(usize, Arc<Object>, Option<Arc<str>>, SourcePos)>) {
    let mut clean = z.to_vec();
    let mut floating = vec![];
    for (i, b) in clean.iter_mut().enumerate() {
        let Block::Paragraph(p) = b else { continue };
        let mut source = SourcePos { p: p.id, ..Default::default() };
        p.chunks.retain(|t| {
            let at = source;
            source.begin += t.content.len() as u32;
            match &t.content {
                RunContent::Object(o) if matches!(o.drawing, document::Drawing::Hidden) => false,
                RunContent::Object(o) if o.anchor.is_some() => {
                    floating.push((i, o.clone(), t.prop.link.clone(), at));
                    false
                }
                _ => true,
            }
        });
    }
    (clean, floating)
}
/// A floating object drawn at its own corner, to be chosen there.
fn floating_object(o: &Object, turn: f32, spills: bool, source: SourcePos) -> crate::PageObject {
    crate::PageObject { bbox: [0., 0., o.width, o.height], source, floating: true, turn, of_story: false, spills }
}
/// Whether the text of a cell or a box goes round an object. One placed on the page takes its own
/// space instead: where it would fall is not known there.
fn goes_beside(a: &Anchor) -> bool {
    a.fitting == Wrap::Square && a.v.0 == RelativeTo::Text
}
/// First gap from `y` beside the objects of a stack of width `w`: where it is and its two ends.
fn free_beside(boxes: &[Excluded], mut y: f32, height: f32, w: f32) -> (f32, f32, f32) {
    // Beside an outline there may be room before its end.
    let most = if boxes.iter().any(|e| e.contour.is_some()) { 200 } else { boxes.len() };
    for _ in 0..=most {
        let (mut a, mut b) = (0f32, w);
        let mut down = None;
        for c in boxes.iter().filter(|e| e.bbox[1] < y + height && e.bbox[1] + e.bbox[3] > y + 0.01) {
            for &[x0, x1] in c.parts(y, height).iter() {
                let on_left = |left: f32, right: f32| match c.side {
                    WrapSide::Left => true,
                    WrapSide::Right => false,
                    _ => left > right,
                };
                let least = 40f32.min(w * 0.5);
                let room = |[x0, x1]: [f32; 2]| if on_left(x0 - a, b - x1) { x0 - a } else { b - x1 };
                if room([x0, x1]) < least {
                    let end = c.under(y, height, &|p| room(p) >= least);
                    down = Some(down.map_or(end, |v: f32| v.max(end)));
                } else if on_left(x0 - a, b - x1) {
                    b = b.min(x0);
                } else {
                    a = a.max(x1);
                }
            }
        }
        match down {
            Some(d) => y = d,
            None => return (y, a, b),
        }
    }
    (y, 0., w)
}
/// Whether an atom is a picture, or something else with its own size, in the line.
fn is_inline(a: &Atom) -> bool {
    matches!(&a.kind, Kind::Object(o) if o.anchor.is_none())
}
/// Free room for a line: where it is, its two ends, and what is left past an object with text on both sides.
type Band = (f32, f32, f32, Option<(f32, f32)>);
/// Atoms of a line that may be laid out again: those of longer ones stay as they come.
const AGAIN: usize = 1000;
/// Where the part of a paragraph that starts at `i` ends: after its page or column break, or at its end.
fn until_break(at: &[Atom], i: usize) -> usize {
    at[i..].iter().position(|a| matches!(a.kind, Kind::PageBreak | Kind::ColumnBreak)).map_or(at.len(), |k| i + k + 1)
}
/// Boxes relative to which floating objects are placed.
struct Frame {
    page: [f32; 4],
    margin: [f32; 4],
    column: (f32, f32),
    paragraph: f32,
    /// Whether the number of the page is odd, for the inside and outside margins.
    odd: bool,
}

/// The place that the text leaves free for an object in `x`, `y`, with its distances: that of its
/// turned box.
fn kept_free(o: &Object, a: &Anchor, x: f32, y: f32) -> [f32; 4] {
    let (d, (across, down)) = (a.distance, o.overhang());
    [x - across - d[3], y - down - d[0], o.width + 2. * across + d[1] + d[3], o.height + 2. * down + d[0] + d[2]]
}
fn locate(o: &Object, a: &Anchor, m: &Frame) -> (f32, f32) {
    locate_axis(a.h, a.v, (o.width, o.height), m)
}
/// The same in a header or a footer. One that goes with its paragraph and does not fit under it
/// goes up, as in LibreOffice. What neither pushes the text nor grows with its own, such as the
/// picture of a letterhead, may be cut by the edge of the paper: Word and LibreOffice leave it there.
fn locate_on_paper(o: &Object, a: &Anchor, m: &Frame) -> (f32, f32) {
    let (x, y) = locate(o, a, m);
    let goes_up = a.v.0 == RelativeTo::Text && (a.fitting != Wrap::Nothing || matches!(o.drawing, document::Drawing::Grows(_)));
    (x, if goes_up { raised(y, o.height, m.page[3]) } else { y })
}
/// Where something so tall is, if it is not to go off the paper.
fn raised(y: f32, height: f32, paper: f32) -> f32 {
    if y + height > paper { (paper - height).max(0.).min(y) } else { y }
}
fn locate_axis(h: (RelativeTo, Place), v: (RelativeTo, Place), size: (f32, f32), m: &Frame) -> (f32, f32) {
    let axis = |r: RelativeTo, d: Place, page_idx: (f32, f32), mar: (f32, f32), tex: (f32, f32), t: f32, odd: bool| {
        let (start, end) = ((page_idx.0, mar.0 - page_idx.0), (mar.0 + mar.1, page_idx.0 + page_idx.1 - mar.0 - mar.1));
        let (begin, size) = match r {
            RelativeTo::Page => page_idx,
            RelativeTo::Margin => mar,
            RelativeTo::Text => tex,
            RelativeTo::StartMargin => start,
            RelativeTo::EndMargin => end,
            RelativeTo::Inside => if odd { start } else { end },
            RelativeTo::Outside => if odd { end } else { start },
        };
        match d {
            Place::Offset(x) => begin + x,
            Place::Aligned(k) => begin + (size - t) * k,
        }
    };
    let (p, g) = (m.page, m.margin);
    (
        axis(h.0, h.1, (p[0], p[2]), (g[0], g[2]), m.column, size.0, m.odd),
        axis(v.0, v.1, (p[1], p[3]), (g[1], g[3]), (m.paragraph, 0.), size.1, true),
    )
}

impl<'a> Engine<'a> {
    pub fn new(doc: &'a Document, f: &'a mut Fonts, total: Option<usize>) -> Engine<'a> {
        Engine {
            doc,
            f,
            page_num: "1".into(),
            page_value: (1, 0),
            total: total.unwrap_or(1),
            uses_total: false,
            shows_total: false,
            sections: Default::default(),
            shows_sections: false,
            in_body: false,
            page_list: vec![],
            sec: 0,
            ceiling: 0.,
            floor: 0.,
            y: 0.,
            col: 0,
            is_blank: true,
            y_max: 0.,
            limit: None,
            remaining_notes: VecDeque::new(),
            heights: HashMap::new(),
            flows: HashMap::new(),
            rooms: vec![],
            varies: false,
            says_page: false,
            any_paged: false,
            whole_line: None,
            chunks: vec![],
            over: doc.background,
            cells: None,
            stories: vec![],
            story_boxes: HashMap::new(),
            depth: 0,
            in_cell: false,
            in_turned: false,
            in_grown: false,
            spills: false,
            checkpoints: None,
            query: None,
            tail: None,
            found: None,
            until: MAX_PAGES,
            more: None,
            enough: None,
            cut: false,
            broken: false,
            start_row: None,
            stop: None,
            last_page: None,
            drop: None,
            hyphen_run: (0, 0, 0),
            room: f32::INFINITY,
            marks: None,
            note_now: None,
            closing: None,
            bidi: None,
            chains: None,
            straight: doc.straight,
            straight_chain: linked::chain_of(doc, doc.straight),
            shining: Default::default(),
            paper: None,
            story: false,
            watch: false,
            began: None,
            gap: (0, 0),
            taken: vec![],
            grid: doc.sections.first().map_or(0., |s| s.grid),
        }
    }

    fn s(&self) -> &'a Section {
        self.doc.shape(self.sec)
    }
    fn col_width(&self) -> f32 {
        let s = self.s();
        s.column(self.col).1
    }
    fn x_col(&self) -> f32 {
        self.margins()[3] + self.s().column(self.col).0
    }
    /// Those of the page that is being filled.
    fn margins(&self) -> [f32; 4] {
        self.s().margins(self.doc.mirrored, self.page_list.last().map_or(1, |p| p.num))
    }
    fn page_idx(&mut self) -> &mut PageState {
        self.page_list.last_mut().expect("siempre hay una página abierta")
    }
    fn background(&self) -> f32 {
        let p = self.page_list.last().expect("siempre hay una página abierta");
        let n = if p.notes_height > 0. { p.notes_height + self.note_gap() } else { 0. };
        let b = self.floor - n;
        self.limit.map_or(b, |l| b.min(l))
    }

    /// The room for the text from the top to the bottom of the page.
    pub(crate) fn text_height(&self) -> f32 {
        self.floor - self.ceiling
    }
    fn note_gap(&self) -> f32 {
        self.doc.note_gap.unwrap_or(NOTES_SEPARATOR)
    }

    fn area(&self, footer: bool, p: &PageState) -> Option<Arc<Vec<Block>>> {
        let s = self.doc.shape(p.sec);
        let z = if footer { &s.footers } else { &s.headers };
        z[self.slot(p)].clone()
    }
    fn story_height(&mut self, footer: bool) -> f32 {
        let p = self.page_list.last().cloned().unwrap_or_default();
        let Some(z) = self.area(footer, &p) else { return 0. };
        let k = (Arc::as_ptr(&z) as usize, p.sec, footer);
        if let Some(h) = self.heights.get(&k) {
            return *h;
        }
        let s = self.doc.shape(p.sec);
        self.room = s.height;
        let w = s.width - s.margin[1] - s.margin[3];
        let (clean, mut floating) = apart(&z);
        self.grow_all(&mut floating);
        let tables = z.iter().any(float_tables::floats);
        if tables {
            self.paper = Some(self.paper_of(&clean, s, s.margin[3], footer, w));
        }
        let pieces = self.stack_up(&clean, w);
        let mut h = pieces.iter().map(|p| p.height).sum();
        // What is in a frame has its own place.
        let framed = |b: &Block| matches!(b, Block::Paragraph(p) if p.prop.frame.is_some());
        let flow = if clean.iter().any(framed) {
            let rest: Vec<Block> = clean.iter().filter(|b| !framed(b)).cloned().collect();
            crowded::Tall::of(&self.stack_up(&rest, w))
        } else {
            crowded::Tall::of(&pieces)
        };
        self.flows.insert(k, flow);
        if tables {
            let (x, y) = (s.margin[3], if footer { s.height - s.footer_dist - h } else { s.header_dist });
            let taken = std::mem::take(&mut self.taken).into_iter().map(|e| Excluded { bbox: [e.bbox[0] + x, e.bbox[1] + y, e.bbox[2], e.bbox[3]], ..e });
            self.story_boxes.insert(k, taken.collect());
        }
        if floating.iter().any(|o| o.1.anchor.as_ref().is_some_and(|a| a.fitting != Wrap::Nothing)) {
            let mut starts = vec![0.];
            for i in 0..clean.len() {
                let y = starts[i];
                if y > s.height || float_tables::floats(&clean[i]) {
                    starts.push(y);
                    continue;
                }
                // For this one only: what is left over would cut what is stacked next.
                self.room = s.height - y;
                starts.push(y + self.stack_up(&clean[i..i + 1], w).iter().map(|p| p.height).sum::<f32>());
            }
            let boxes = floating.into_iter().map(|(i, o, ..)| (starts[i], o)).collect();
            self.story_objects(boxes, footer, &mut h, k);
        }
        self.heights.insert(k, h);
        self.keep_room(&p, footer, &z, h);
        h
    }
    /// Where the text of a page begins and ends, once its header and footer are measured.
    fn text_place(&self, p: &PageState) -> (f32, f32) {
        let v = [false, true].map(|footer| {
            let Some(k) = self.area(footer, p).map(|z| (Arc::as_ptr(&z) as usize, p.sec, footer)) else { return Default::default() };
            (self.heights.get(&k).copied().unwrap_or(0.), self.flows.get(&k).copied().unwrap_or_default())
        });
        crowded::place(self.doc.shape(p.sec), v.map(|x| x.0), v.map(|x| x.1))
    }
    /// The objects of a header or footer that push the text aside, each with where its paragraph
    /// starts. Those with nothing beside them make it taller; the others also push the text of the
    /// body, as in Word and LibreOffice.
    fn story_objects(&mut self, boxes: Vec<(f32, Arc<Object>)>, footer: bool, h: &mut f32, k: (usize, usize, bool)) {
        let s = self.doc.shape(k.1);
        let w = s.width - s.margin[1] - s.margin[3];
        let base = if footer { s.height - s.footer_dist - *h } else { s.header_dist };
        for (from, o) in &boxes {
            if let Some(a) = o.anchor.as_ref().filter(|a| a.fitting == Wrap::TopAndBottom && a.v.0 == RelativeTo::Text) {
                let m = Frame { page: [0., 0., s.width, s.height], margin: [0., 0., w, s.height], column: (0., w), paragraph: *from, odd: true };
                *h = h.max(locate(o, a, &m).1 + o.height + o.overhang().1 + a.distance[2]);
            }
        }
        let mut v = vec![];
        for (from, o) in &boxes {
            let Some(a) = o.anchor.as_ref().filter(|a| a.fitting == Wrap::Square) else { continue };
            if v.len() >= MAX_BESIDE {
                break;
            }
            let m = Frame {
                page: [0., 0., s.width, s.height],
                margin: [s.margin[3], s.margin[0], w, s.height - s.margin[0] - s.margin[2]],
                column: (s.margin[3], w),
                paragraph: base + from,
                odd: true,
            };
            let (x, y) = locate_on_paper(o, a, &m);
            v.push(Excluded::of(o, a, x, y));
        }
        if !v.is_empty() {
            self.story_boxes.entry(k).or_default().append(&mut v);
        }
    }
    /// The lines between the columns of the section that ends or leaves this page.
    fn close_columns(&mut self) {
        let Some(p) = self.page_list.last_mut() else { return };
        let s = self.doc.shape(self.sec);
        if s.column_line && s.columns > 1 {
            let from = p.section_texts.min(p.body.texts.len());
            let left = s.margins(self.doc.mirrored, p.num)[3];
            column_lines(&mut p.body.cmds, s, left, &p.body.texts[from..]);
        }
        p.section_texts = p.body.texts.len();
    }

    /// The number of the page that is `after` pages from this one; nothing if there is none, as in LibreOffice.
    pub fn page_at(&self, after: i64, format: Option<&str>) -> String {
        let (now, sec) = self.page_value;
        let s = self.doc.shape(sec);
        // It does not look for the last one if some page of the document has a number of its own.
        let last = if self.doc.sections.iter().any(|s| s.page_num_start.is_some()) { i64::MAX } else { self.total as i64 };
        let n = now.saturating_add(after);
        if n < 0 || after != 0 && n > last { String::new() } else { number(n, format.unwrap_or(&s.page_num_format)) }
    }
    /// How many pages there are, in a format.
    pub fn page_total(&self, format: &str) -> String {
        number(self.total as i64, format)
    }
    /// How many pages the section has. In a header, the one the page is of.
    pub fn section_pages(&self, format: &str) -> String {
        let sec = if self.in_body { self.sec } else { self.page_value.1 };
        number(self.sections.get(sec).copied().unwrap_or(1).into(), format)
    }
    /// The page that is open has something of this section.
    fn touch(&mut self) {
        let sec = self.sec;
        self.page_idx().until = sec;
    }
    /// The pages of each section, now that all of them are open.
    fn count_sections(&mut self) {
        self.sections = heads::counts(&heads::ranges(self.doc.sections.len(), self.page_list.iter().map(|p| (p.sec, p.until))));
    }
    fn new_page(&mut self) {
        self.close_columns();
        if self.doc.is_web() {
            // The space after its last paragraph.
            let y = self.y.max(self.y_max).min(self.floor);
            if let Some(p) = self.page_list.last_mut() {
                p.bottom = p.bottom.max(y);
            }
        }
        let (num, first_line) = match self.page_list.last() {
            None => (self.s().page_num_start.unwrap_or(1), true),
            Some(p) if p.sec != self.sec => (self.s().page_num_start.unwrap_or(p.num + 1), true),
            Some(p) => (p.num + 1, false),
        };
        let first_number = self.first_line_number(self.page_list.last());
        let earlier = self.page_list.last().map(|p| p.last_headings()).unwrap_or_default();
        self.page_list.push(PageState { sec: self.sec, until: self.sec, num, first_line, first_number, earlier, ..Default::default() });
        self.say_page();
        let en = std::mem::replace(&mut self.in_body, false);
        self.story_height(false);
        self.story_height(true);
        self.in_body = en;
        if let Some(p) = self.page_list.last() {
            (self.ceiling, self.floor) = self.text_place(p);
        }
        let beside = self.beside_story();
        self.page_idx().of_story = beside.len();
        self.page_idx().exclusions = beside;
        self.y = self.ceiling;
        self.y_max = self.ceiling;
        self.col = 0;
        self.is_blank = true;
        self.limit = None;
        // Only what fits is taken out: the rest may go through many pages.
        let mut rest = std::mem::take(&mut self.remaining_notes);
        while let Some(p) = rest.pop_front() {
            if let Some(p) = self.place_note(p) {
                rest.push_front(p);
                break;
            }
        }
        self.remaining_notes = rest;
        if self.watch {
            self.began = Some(self.column_start(0)).filter(|_| self.remaining_notes.is_empty() && self.drop.is_none());
        }
    }

    fn next_column(&mut self) {
        self.y_max = self.y_max.max(self.y);
        if self.col + 1 < self.s().columns {
            self.col += 1;
            self.y = self.ceiling;
            self.is_blank = true;
        } else {
            self.new_page();
        }
    }

    fn set_notes(&mut self, v: Vec<Piece>) {
        for p in v {
            let left = if self.remaining_notes.is_empty() { self.place_note(p) } else { Some(p) };
            self.remaining_notes.extend(left);
        }
    }
    /// Puts a piece of a note at the foot of the page, saying its number: given back if it does not fit.
    fn place_note(&mut self, p: Piece) -> Option<Piece> {
        let fits = self.page_idx().notes_height + p.height <= (self.floor - self.ceiling) * 0.8;
        if !fits && !self.page_idx().notes.is_empty() {
            return Some(p);
        }
        let p = crate::table::drawn(self.on_this_page(p));
        let g = self.page_idx();
        g.notes_height += p.height;
        g.notes.push(p);
        None
    }
    fn measure_notes(&mut self, v: &[usize]) -> Vec<Piece> {
        let s = self.s();
        let w = s.width - s.margin[1] - s.margin[3];
        let mut o = vec![];
        for i in v {
            let Some(n) = self.doc.notes.get(*i).filter(|n| !self.at_the_end(n)) else { continue };
            self.note_now = self.marks.is_some().then_some(*i);
            // The rows of a table are drawn in their page.
            o.append(&mut self.stack_waiting(&n.blocks, w));
            self.note_now = None;
        }
        o
    }
    fn at_the_end(&self, n: &Note) -> bool {
        self.doc.goes_at_the_end(n)
    }

    // ---------- Unpaginated stacks: cells, boxes, headers and notes ----------

    pub(crate) fn stack_up(&mut self, b: &[Block], w: f32) -> Vec<Piece> {
        self.stack_waiting(b, w).into_iter().map(crate::table::drawn).collect()
    }
    /// The same, with the rows of the tables that can be split still to be drawn.
    pub(crate) fn stack_waiting(&mut self, b: &[Block], w: f32) -> Vec<Piece> {
        self.depth += 1;
        let cell = std::mem::take(&mut self.in_cell);
        let grid = self.grid;
        // The grid is of the text of the body, and of its tables if they say so: not of notes, headers or boxes.
        if !(cell && self.doc.grid_in_tables) {
            self.grid = 0.;
        }
        let room = std::mem::replace(&mut self.room, f32::INFINITY);
        let (paper, story) = (self.paper.take(), std::mem::take(&mut self.story));
        let (mut used, mut counted) = (0f32, 0);
        let mut v: Vec<Piece> = vec![];
        let mut beside: Vec<Excluded> = vec![];
        if self.depth < 60 {
            let mut ant: Option<&Paragraph> = None;
            for (i, x) in b.iter().enumerate() {
                used += v[counted..].iter().map(|p| p.height).sum::<f32>();
                counted = v.len();
                if used > room {
                    break;
                }
                if self.doc.is_unseen(x) {
                    continue;
                }
                match x {
                    Block::Paragraph(p) => {
                        let next = float_tables::next_of(&b[i + 1..]);
                        // Word requires an empty paragraph after a table at the end of a cell: it is not shown.
                        let excess = cell && i + 1 == b.len() && i > 0 && p.chunks.is_empty() && matches!(b[i - 1], Block::Table(_)) && !float_tables::floats(&b[i - 1]);
                        if !excess {
                            self.stack_paragraph(p, ant, next, w, room - used, &mut v, Some((used, &mut beside)));
                        }
                        ant = Some(p);
                    }
                    Block::Table(t) if t.float.is_some() && self.stack_table(t, ant, &b[i + 1..], w, used, (paper, story), &mut beside, &mut v) => {}
                    Block::Table(t) => {
                        let mut parts = page_fields::Parts::new(t, w);
                        let mut t = self.measure_table(t, w);
                        let mut borders = vec![];
                        let n = t.rows.len();
                        for i in 0..n {
                            if let Some(row) = if story { None } else { t.alone(i) } {
                                v.push(crate::table::waiting(row));
                                continue;
                            }
                            let mut z = Piece { height: t.rows[i].height, ..Default::default() };
                            if story {
                                z.d.tables.extend(t.on_page(i, 0.));
                            }
                            z.page = self.part_of(&mut parts, &t, i);
                            let mut notes = vec![];
                            Engine::paint_row(&mut t, i, &mut z.d, &mut borders, &mut notes, 0., false);
                            z.d.cmds.append(&mut borders);
                            z.notes = notes;
                            v.push(z);
                        }
                        ant = None;
                    }
                }
            }
        }
        // Those of a header may end below it, over the text of the page.
        if paper.is_some() {
            self.taken = std::mem::take(&mut beside);
        }
        // An object that ends below its text still has to fit.
        let end = beside.iter().map(|e| e.bbox[1] + e.bbox[3]).fold(0f32, f32::max).min(room);
        if end > 0. {
            let height = end - v.iter().map(|p| p.height).sum::<f32>();
            if height > 0.1 {
                v.push(Piece { height, ..Default::default() });
            }
        }
        self.depth -= 1;
        self.grid = grid;
        v
    }

    /// Lines of `p` until they pass `room` in height. `beside`: where it starts in its stack and the
    /// objects of the stack that its lines go round.
    #[allow(clippy::too_many_arguments)]
    fn stack_paragraph(&mut self, p: &Paragraph, ant: Option<&Paragraph>, next: Option<&Block>, w: f32, room: f32, v: &mut Vec<Piece>, mut beside: Option<(f32, &mut Vec<Excluded>)>) {
        let space = spaces(p, ant, next, self.doc.add_spacing);
        // With a limit, the text is taken in growing pieces: only what reaches it is shaped.
        let mut budget = if room.is_finite() { 16 << 10 } else { usize::MAX };
        let mut ls: Vec<Line> = vec![];
        let before = std::mem::take(&mut self.says_page);
        let start = beside.as_ref().map_or(0., |b| b.0);
        let drawn = beside.as_mut().map_or(vec![], |(y, boxes)| self.stack_floats(p, *y, space.0, w, boxes));
        let beside_says = std::mem::take(&mut self.says_page);
        let mut says = beside_says;
        // The lines that depend on the page.
        let mut kept: Vec<page_fields::Kept> = vec![];
        let mut fields: Option<Arc<page_fields::Fields>> = None;
        let atoms;
        let around = beside.filter(|(y, boxes)| boxes.iter().any(|e| e.bbox[1] + e.bbox[3] > *y));
        // How far down each line goes to pass an object.
        let mut gaps: Vec<f32> = vec![];
        loop {
            let (mut at, complete) = self.atoms_upto(p, budget);
            let shown = std::mem::take(&mut self.says_page);
            says |= shown;
            kept.clear();
            let pictures = around.is_some() && at.iter().any(is_inline);
            let mut i = 0;
            let mut height = space.0;
            ls.clear();
            gaps.clear();
            loop {
                let mut limits = (0., w);
                let (l, j) = match &around {
                    _ if at.is_empty() => {
                        if let Some((y, boxes)) = &around {
                            let y = y + height;
                            let gap = free_beside(boxes, y, self.empty_height(p), w).0 - y;
                            gaps.push(gap);
                            height += gap;
                        }
                        (self.empty_line(p, w), 1)
                    }
                    Some((y, boxes)) => {
                        let y = y + height;
                        let band = |_: &Self, y: f32, h: f32| {
                            let (y, a, b) = free_beside(boxes, y, h, w);
                            (y, a, b, None)
                        };
                        let ends = |_: &Self, y: f32, h: f32| boxes.iter().map(|e| [e.bbox[1], e.bbox[1] + e.bbox[3]]).filter(|[a, b]| *a < y + h && *b > y + 0.01).map(|e| e[1]).reduce(f32::min);
                        let (free, _, l, j) = self.line_around(p, &mut at, i, y, w, 0., pictures, &band, &ends);
                        gaps.push(free.0 - y);
                        limits = (free.1, free.2);
                        height += free.0 - y;
                        (l, j)
                    }
                    None => self.line(p, &mut at, i, 0., w, w),
                };
                // An object with text shows it when it is drawn: those that hang from the line, later.
                let inside = std::mem::take(&mut self.says_page);
                if inside || beside_says && ls.is_empty() || self.in_body && !at.is_empty() && (shown || l.floats.iter().any(|f| page_fields::has_text(&f.0.drawing))) && fields.get_or_insert_with(|| page_fields::Fields::of(p, self.doc)).in_atoms(p, &at[i..j]) {
                    kept.push(page_fields::Kept { line: ls.len(), atoms: i..j.min(at.len()), room: limits });
                }
                height += l.height;
                ls.push(l);
                i = j;
                if i >= at.len() || height > room {
                    break;
                }
            }
            // The lines are those of the whole text if more atoms than the next one were left.
            if complete || i + 1 < at.len() {
                atoms = page_fields::Atoms::of_lines(if kept.is_empty() { vec![] } else { at }, &kept);
                break;
            }
            budget = budget.saturating_mul(4);
        }
        let n = ls.len();
        let e = Edges::of(space, p, ant, next);
        let from = v.len();
        // Those that hang from the lines and are already drawn.
        let mut done = drawn.len();
        // A gradient goes over all the lines, and each one is drawn on its own.
        let whole: f32 = if p.prop.gradient.is_some() { ls.iter().map(|l| l.height).sum() } else { 0. };
        let mut above = 0.;
        let own = (!kept.is_empty()).then(|| (Arc::new(p.clone()), fields.unwrap_or_else(|| page_fields::Fields::of(p, self.doc))));
        let mut kept = kept.into_iter().zip(atoms).peekable();
        for (k, l) in ls.into_iter().enumerate() {
            let part = if whole > 0. { (above, (whole - above - l.height).max(0.)) } else { (0., 0.) };
            above += l.height;
            if let Some(height) = gaps.get(k).copied().filter(|g| *g > 0.) {
                // It goes with the line under it, so what ties the one above ties it too.
                let tied = k > 0 && v.last().is_some_and(|z| z.tied);
                v.push(Piece { height, tied, ..Default::default() });
            }
            let (first, drawn_yet, ends) = (v.len(), done, (k == 0, k + 1 == n));
            let again = kept.next_if(|x| x.0.line == k);
            let sure = again.is_some() && (says || l.floats.is_empty());
            self.stack_line(p, l, &e, ends, part, w, &mut done, v);
            let hanging = std::mem::take(&mut self.says_page);
            says |= sure || hanging;
            if let (Some(x), Some(p)) = (again.filter(|_| sure || hanging), &own) {
                self.keep_line(p, (x.1, x.0.room), &e, ends, part, w, drawn_yet, &mut v[first..]);
            }
        }
        self.says_page = before || says;
        if !drawn.is_empty() {
            if let Some(z) = v.get_mut(from) {
                let text = std::mem::take(&mut z.d);
                drawn.into_iter().for_each(|(d, x, y)| z.d.put(d, x, y));
                z.d.put(text, 0., 0.);
                if let Some(p) = own.as_ref().filter(|_| beside_says) {
                    self.keep_beside(&p.0, start, space.0, w, z);
                }
            }
        }
    }
    /// The objects of `p` that its text goes round, drawn, with their place from the start of the
    /// paragraph, which is at `start` of its stack and has `before` over its text. They are added
    /// to `boxes`.
    fn stack_floats(&mut self, p: &Paragraph, start: f32, before: f32, w: f32, boxes: &mut Vec<Excluded>) -> Vec<(DrawList, f32, f32)> {
        let mut r = vec![];
        let mut next = SourcePos { p: p.id, ..Default::default() };
        for t in &p.chunks {
            let source = next;
            next.begin += t.content.len() as u32;
            let RunContent::Object(o) = &t.content else { continue };
            let Some(a) = o.anchor.as_ref().filter(|a| goes_beside(a)) else { continue };
            let deleted = t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted);
            if deleted && !self.doc.show_changes {
                continue;
            }
            if boxes.len() >= MAX_BESIDE {
                break;
            }
            let o = &self.grown(o);
            let m = Frame { page: [0., 0., w, 0.], margin: [0., 0., w, 0.], column: (0., w), paragraph: start + before, odd: true };
            let (x, top) = locate(o, a, &m);
            let (x, top) = (x.clamp(0., (w - o.width).max(0.)), top.max(0.));
            boxes.push(Excluded::of(o, a, x, top));
            let mut d = linked(self.object(&o.drawing, o.width, o.height), o, &t.prop.link);
            self.cross_out(&mut d, o, &t.prop);
            d.objects.push(floating_object(o, self.turn_of(&o.drawing), std::mem::take(&mut self.spills), source));
            r.push((d, x, top - start));
        }
        r
    }
    /// A line of `p` in a stack of width `w`, with the floating objects that hang from it: whether
    /// it is the first and the last one. The first `done` that the text goes round are already drawn.
    #[allow(clippy::too_many_arguments)]
    fn stack_line(&mut self, p: &Paragraph, l: Line, e: &Edges, (first, last): (bool, bool), part: (f32, f32), w: f32, done: &mut usize, v: &mut Vec<Piece>) {
        let (a, d) = (if first { e.before } else { 0. }, if last { e.after } else { 0. });
        let mut z = Piece { height: a + l.height + d, lead: l.lead, notes: l.notes, tied: !last && (p.prop.keep_lines || p.prop.widow_control && first), ..Default::default() };
        decorations(p, &mut z.d.cmds, 0., a, w, l.height, e.borders.cut(first, last), part);
        z.d.put(l.d, 0., a);
        for (o, prop, source) in &l.floats {
            let Some(an) = &o.anchor else { continue };
            if *done > 0 && goes_beside(an) {
                *done -= 1;
                continue;
            }
            let mut drawing = linked(self.object(&o.drawing, o.width, o.height), o, &prop.link);
            self.cross_out(&mut drawing, o, prop);
            drawing.objects.push(floating_object(o, self.turn_of(&o.drawing), std::mem::take(&mut self.spills), *source));
            if an.fitting == Wrap::Nothing {
                let m = Frame { page: [0., 0., w, 0.], margin: [0., 0., w, 0.], column: (0., w), paragraph: a, odd: true };
                let (x, y) = locate(o, an, &m);
                if an.behind {
                    let rest = std::mem::take(&mut z.d);
                    z.d.put(drawing, x, y);
                    z.d.put(rest, 0., 0.);
                } else {
                    z.d.put(drawing, x, y);
                }
            } else {
                // In a cell, the object takes its own space.
                let x = match an.h.1 {
                    Place::Aligned(k) => (w - o.width) * k,
                    Place::Offset(x) => x.clamp(0., (w - o.width).max(0.)),
                };
                let down = o.overhang().1;
                let mut q = Piece { height: o.height + 2. * down + 4., floating: true, ..Default::default() };
                q.d.put(drawing, x, 2. + down);
                v.push(q);
            }
        }
        v.push(z);
    }

    fn empty_line(&mut self, p: &Paragraph, w: f32) -> Line {
        let height = self.empty_height(p);
        let mut l = Line { height, ..Default::default() };
        let c = self.face_of(&p.end);
        l.base = (height - c.descent * p.end.size).max(0.);
        let shape = self.f.shape_text(&c, "");
        let begin = p.prop.left + p.prop.first_line;
        let free = (w - p.prop.right - begin).max(0.);
        let x = begin
            + match p.prop.align {
                Align::Center => free / 2.,
                Align::Right => free,
                _ => 0.,
            };
        let x = if p.prop.rtl { w - x } else { x };
        let source = crate::SourcePos { p: p.id, ..Default::default() };
        l.d.texts.push(crate::PageText { turn: 0, angle: crate::Angle::NONE, x, y: 0., w: 0., h: height, size: p.end.size, shape, following: After::Paragraph, source });
        if let Some(d) = &p.end.comment {
            self.balloons(&mut l.d.balloons, d, x, height);
        }
        l
    }

    /// The object with the height of its text, if it is a box that grows with it.
    pub(crate) fn grown(&mut self, o: &Arc<Object>) -> Arc<Object> {
        let Drawing::Grows(d) = &o.drawing else { return o.clone() };
        let bbox = match &**d {
            Drawing::Art(a) => a.inside.as_deref(),
            d => Some(d),
        };
        let Some(Drawing::Rect { blocks, margin, linked, .. }) = bbox else { return o.clone() };
        // What does not fit goes to the next one.
        if self.goes_on(*linked) {
            return o.clone();
        }
        // One inside another does not measure: each level would double the work.
        if std::mem::replace(&mut self.in_grown, true) {
            return o.clone();
        }
        let height = self.stack_up(blocks, (o.width - margin[1] - margin[3]).max(4.)).iter().map(|p| p.height).sum::<f32>() + margin[0] + margin[2];
        self.in_grown = false;
        if height <= o.height + 0.1 { o.clone() } else { Arc::new(Object { height: height.min(4000.), ..Object::clone(o) }) }
    }

    /// The boxes of a header or a footer, as tall as their text.
    fn grow_all(&mut self, v: &mut [(usize, Arc<Object>, Option<Arc<str>>, SourcePos)]) {
        for (_, o, ..) in v {
            *o = self.grown(o);
        }
    }

    /// Whether it has the paragraph being written.
    fn is_straight(&self, d: &Drawing) -> bool {
        self.straight != 0 && (d.holds(self.straight) || self.straight_chain.is_some_and(|c| linked::has_chain(d, c)))
    }
    /// The degrees a drawing is seen turned.
    pub(crate) fn turn_of(&self, d: &Drawing) -> f32 {
        match d {
            // Its letters are already level.
            Drawing::Art(a) if a.letters.level => a.rotation,
            _ if self.is_straight(d) => 0.,
            _ => d.turn(),
        }
    }
    pub(crate) fn object(&mut self, d: &Drawing, w: f32, h: f32) -> DrawList {
        let straight = self.is_straight(d);
        let mut r = DrawList::default();
        self.depth += 1;
        let outside = self.over;
        self.over = match d {
            Drawing::Rect { background: None, border: Some(_), ellipse: true, .. } => Some(0xFFFFFF),
            Drawing::Rect { background: Some(c), .. } | Drawing::Figure { background: Some(c), .. } => Some(*c),
            Drawing::Art(a) => match a.fill {
                Some(art::Fill::Solid(c, seen)) if seen >= 0.5 => Some(c),
                None | Some(art::Fill::Solid(..)) => outside,
                // Dark only if it is all along: white letters would not be seen over a light end.
                Some(art::Fill::Gradient { ref stops, .. }) => stops.iter().all(|s| ooxml::shade::is_dark(s.1, s.2)).then(|| stops.first().map(|s| s.1)).flatten(),
                _ => None,
            },
            _ => outside,
        };
        match d {
            Drawing::Hidden => {}
            _ if self.depth > 60 => {}
            Drawing::Image { data, clip, look } => {
                r.cmds.push(render::look::command([0., 0., w, h], data.clone(), *clip, render::look::Filter::of(data, look)))
            }
            Drawing::Chart(g) => r.cmds = render::charts::draw(g, 0., 0., w, h, self.f),
            Drawing::Stub(s) => render::stub(&mut r.cmds, self.f, 0., 0., w, h, s),
            Drawing::Washout(d) => {
                r = self.object(d, w, h);
                r.cmds.push(Command::Overlay { x: 0., y: 0., w, h, color: 0xFFFFFF, alpha: document::watermark::WASHOUT });
            }
            Drawing::Grows(d) => r = self.object(d, w, h),
            Drawing::Placed(d, turn, flip) => r = self.object(d, w, h).placed(if straight { 0. } else { *turn }, *flip, w, h),
            Drawing::Turned(d, turn) => r = self.object(d, h, w).turned(*turn, h, w),
            Drawing::Label(t) => label(&mut r.cmds, self.f, t, w, h),
            Drawing::Line { thickness, color, rise } => {
                let (y0, y1) = if *rise { (h, 0.) } else { (0., h) };
                r.cmds.push(Command::Line { x0: 0., y0, x1: w, y1, thickness: *thickness, color: *color, dash: Dash::Solid });
            }
            Drawing::Group(v) => {
                for (c, x) in v {
                    let q = self.object(x, c[2], c[3]);
                    r.put(q, c[0], c[1]);
                }
            }
            Drawing::Art(a) if a.warp.is_some() && render::fontwork::is_warp(a.warp.as_ref().map_or("", |x| x.preset.as_str())) => {
                r.cmds = crate::art::fontwork(a, w, h, self.f).unwrap_or_default();
            }
            Drawing::Art(a) => {
                let (under, over) = crate::art::draw(a, if straight && !a.letters.level { 0. } else { a.rotation }, w, h, &mut self.shining);
                r.cmds = under;
                if let Some(d) = a.inside.as_ref().filter(|d| !matches!(***d, Drawing::Image { .. })) {
                    let (bw, bh) = if a.letters.across { (h, w) } else { (w, h) };
                    let q = self.object(d, bw, bh);
                    let q = if a.letters.turn == 0. || straight { q } else { q.placed(a.letters.turn, (false, false), bw, bh) };
                    r.put(q, (w - bw) / 2., (h - bh) / 2.);
                }
                r.cmds.extend(over);
            }
            Drawing::Figure { geometry, background, border, dash, inside } => {
                let dash = dash.as_deref().map_or(Dash::Solid, Dash::preset);
                let v = render::geometry::preset(geometry, &|_| None, w, h).or_else(|| render::geometry::preset("rect", &|_| None, w, h)).unwrap_or_default();
                let shapes: Vec<render::Figure> = v
                    .into_iter()
                    .map(|t| render::Figure {
                        fill: background.filter(|_| t.fill).map(|c| render::Paint::Solid(t.tint(c), 1.)),
                        stroke: border.filter(|_| t.line).map(|(g, c)| render::Stroke { thickness: g, color: c, alpha: 1., dash, cap: Default::default(), join: render::LineJoin::SHARP }),
                        contours: t.contours,
                    })
                    .collect();
                // Fill first, then what goes inside, then the outline on top.
                for f in &shapes {
                    if f.fill.is_some() {
                        r.cmds.push(Command::Figure(render::Figure { stroke: None, ..f.clone() }.into()));
                    }
                }
                if let Some(d) = inside {
                    let q = self.object(d, w, h);
                    r.put(q, 0., 0.);
                }
                for f in shapes {
                    if f.stroke.is_some() {
                        r.cmds.push(Command::Figure(render::Figure { fill: None, ..f }.into()));
                    }
                }
            }
            Drawing::Rect { blocks, background, border, margin, vertical, ellipse, linked } => {
                if *ellipse {
                    let p = |k: f32| {
                        (0..48)
                            .map(|i| {
                                let t = i as f32 / 48. * std::f32::consts::TAU;
                                (w / 2. + (w / 2. - k) * t.cos(), h / 2. + (h / 2. - k) * t.sin())
                            })
                            .collect::<Vec<_>>()
                    };
                    if let Some((_, c)) = border {
                        r.cmds.push(Command::Polygon { points: p(0.), color: *c });
                    }
                    if background.is_some() || border.is_some() {
                        r.cmds.push(Command::Polygon { points: p(border.map_or(0., |b| b.0)), color: background.unwrap_or(0xFFFFFF) });
                    }
                } else {
                    if let Some(c) = background {
                        r.cmds.push(Command::Rect { x: 0., y: 0., w, h, color: *c });
                    }
                    if let Some((g, c)) = border {
                        r.cmds.extend(render::frame(0., 0., w, h, *g, *c));
                    }
                }
                let part = linked.and_then(|l| self.linked_part(l, blocks));
                let ps = part.unwrap_or_else(|| self.stack_up(blocks, (w - margin[1] - margin[3]).max(4.)));
                let height: f32 = ps.iter().map(|p| p.height).sum();
                let free = (h - margin[0] - margin[2] - height).max(0.);
                let mut y = margin[0]
                    + match vertical {
                        Vertical::Top => 0.,
                        Vertical::Center => free / 2.,
                        Vertical::Bottom => free,
                    };
                let mut spills = false;
                for p in ps {
                    // The text of a chain is laid out once for all its boxes.
                    let p = crate::table::drawn(self.on_this_page(p));
                    // The space after the last line may be past it.
                    let past = |low: f32| y + low > h + 0.5;
                    spills |= past(p.height) && (p.d.objects.iter().any(|o| past(o.bbox[1] + o.bbox[3])) || p.d.texts.iter().any(|t| past(t.y + t.h) && !t.shape.text.is_empty()));
                    r.put(p.d, margin[3], y);
                    y += p.height;
                }
                self.spills |= spills;
            }
        }
        self.over = outside;
        self.depth -= 1;
        r
    }

    // ---------- Body ----------

    /// First free gap from `y`: (y, x0, x1) relative to the column.
    fn band(&self, y: f32, height: f32) -> (f32, f32, f32) {
        let (y, a, b, _) = self.band_within(y, height, (0., self.col_width()), false);
        (y, a, b)
    }

    /// The same between two limits, and what is left past an object that the text goes round on
    /// both sides, which from right to left is what comes before it.
    fn band_within(&self, mut y: f32, height: f32, (from, w): (f32, f32), rtl: bool) -> (f32, f32, f32, Option<(f32, f32)>) {
        let cx = self.x_col();
        let exclusions = &self.page_list.last().expect("hay página").exclusions;
        for _ in 0..200 {
            let (mut a, mut b) = (from, w);
            let mut other = None;
            let mut down: Option<f32> = None;
            for e in exclusions {
                let c = e.bbox;
                if c[1] >= y + height || c[1] + c[3] <= y + 0.01 || c[0] >= cx + b || c[0] + c[2] <= cx + a {
                    continue;
                }
                for &[x0, x1] in e.parts(y, height).iter() {
                    if x0 >= cx + b || x1 <= cx + a {
                        continue;
                    }
                    let (left, right) = (x0 - cx - a, cx + b - x1);
                    // The side the text may take, if it has room.
                    let room = |[x0, x1]: [f32; 2]| match e.side {
                        WrapSide::Left => x0 - cx - a,
                        WrapSide::Right => cx + b - x1,
                        _ => (x0 - cx - a).max(cx + b - x1),
                    };
                    if e.whole || room([x0, x1]) < 40. {
                        let end = e.under(y, height, &|p| room(p) >= 40.);
                        down = Some(down.map_or(end, |v| v.max(end)));
                    } else if e.side == WrapSide::Both && left.min(right) >= BOTH_SIDES && rtl {
                        other = Some((a, x0 - cx));
                        a = x1 - cx;
                    } else if e.side == WrapSide::Both && left.min(right) >= BOTH_SIDES {
                        other = Some((x1 - cx, b));
                        b = x0 - cx;
                    } else if e.side == WrapSide::Left || e.side != WrapSide::Right && left + 0.1 >= right {
                        b = x0 - cx;
                    } else {
                        a = x1 - cx;
                    }
                }
            }
            match down {
                Some(f) if f > y => y = f,
                _ => return (y, a, b, other),
            }
        }
        (y, from, w, None)
    }

    /// A line among floating objects. Its room is looked for with the height of a line of text; with a
    /// picture in it, it has to be free for all its height, and if the picture does not fit beside
    /// the objects it goes under them, as in Word and LibreOffice. Returns also the height it was free for.
    #[allow(clippy::too_many_arguments)]
    fn line_around(&mut self, p: &Paragraph, at: &mut Vec<Atom>, k: usize, y: f32, w: f32, drop: f32, pictures: bool, band: &dyn Fn(&Self, f32, f32) -> Band, ends: &dyn Fn(&Self, f32, f32) -> Option<f32>) -> (Band, f32, Line, usize) {
        let guide = self.empty_height(p);
        let (mut y, mut height) = (y, guide);
        for turn in 0.. {
            let mut free = band(self, y, height);
            free.1 = free.1.max(drop);
            let (len, was) = (at.len(), if pictures && turn < 8 { at[k..at.len().min(k + AGAIN)].to_vec() } else { vec![] });
            let (l, j) = self.line(p, at, k, free.1, free.2, w);
            let widest = at[k..j].iter().filter(|a| is_inline(a)).map(|a| a.width).reduce(f32::max);
            let Some(widest) = widest.filter(|_| turn < 8 && j < k + was.len().max(1)) else { return (free, height, l, j) };
            let room = free.2 - free.1;
            let under = if widest > room + 0.5 && room < w - 0.5 { ends(self, free.0, height.max(l.height)).filter(|e| *e > free.0) } else { None };
            if let Some(end) = under {
                (y, height) = (end, guide);
            } else if l.height > height + 0.5 && band(self, free.0, l.height) != band(self, free.0, height) {
                (y, height) = (free.0, l.height);
            } else {
                return (free, height, l, j);
            }
            let n = was.len() + at.len() - len;
            at.splice(k..k + n, was);
        }
        unreachable!()
    }
    /// Where the first of the objects that are beside a line ends.
    fn end_beside(&self, y: f32, height: f32) -> Option<f32> {
        let g = self.page_list.last()?;
        g.exclusions.iter().map(|e| [e.bbox[1], e.bbox[1] + e.bbox[3]]).filter(|[a, b]| *a < y + height && *b > y + 0.01).map(|e| e[1]).reduce(f32::min)
    }

    /// Places the floating objects of the paragraph that starts at `y`.
    fn floats(&mut self, at: &[Atom], y: f32) {
        for a in at {
            let Kind::Object(o) = &a.kind else { continue };
            let Some(an) = &o.anchor else { continue };
            let odd = self.page_idx().num % 2 != 0;
            let s = self.s();
            let (x_col, w_col) = (self.x_col(), self.col_width());
            let m = Frame {
                page: [0., 0., s.width, s.height],
                margin: [self.margins()[3], s.margin[0], s.width - s.margin[1] - s.margin[3], s.height - s.margin[0] - s.margin[2]],
                column: (x_col, w_col),
                paragraph: y,
                odd,
            };
            let (x, mut y) = locate(o, an, &m);
            // It is not allowed off the bottom of the page. If it is in line with the text and pushes it
            // aside, not off the margin either, like LibreOffice: it would cover the footer.
            let body = self.floor - self.ceiling;
            if an.v.0 == RelativeTo::Text && an.fitting != Wrap::Nothing && o.height <= body {
                y = y.min(self.floor - o.height);
            }
            if y + o.height > s.height {
                y = (s.height - o.height).max(0.);
            }
            let mut d = linked(self.object(&o.drawing, o.width, o.height), o, &a.prop.link);
            self.cross_out(&mut d, o, &a.prop);
            let turn = self.turn_of(&o.drawing);
            let spills = std::mem::take(&mut self.spills);
            let g = self.page_idx();
            let cmds = if an.behind { &g.behind } else { &g.in_front }.cmds.len();
            g.layers.push(crate::depth::Layer { behind: an.behind, depth: an.depth, cmds, objects: g.in_front.objects.len() });
            if an.behind { &mut g.behind } else { &mut g.in_front }.put(d, x, y);
            g.in_front.objects.push(crate::PageObject { bbox: [x, y, o.width, o.height], source: a.source, floating: true, turn, of_story: false, spills });
            if an.fitting != Wrap::Nothing {
                let e = Excluded::within(o, an, x, y, &mut g.outlined);
                g.exclusions.push(e);
            }
        }
    }

    /// What a field about the headings of the page shows.
    pub(crate) fn heading_shown(&self, f: &document::fields::Field, r: &document::fields::StyleRef) -> String {
        let found = match &self.closing {
            Some((headings, earlier)) => PageState { headings: headings.clone(), earlier: earlier.clone(), ..Default::default() }.heading(r, r.last).map(String::from),
            // In the text it is the one that it is under, as in LibreOffice.
            None => self.page_list.last().and_then(|p| p.heading(r, true)).map(String::from),
        };
        found.map_or_else(|| f.cached.clone(), |t| f.of_heading(&t))
    }

    /// How far down the objects anchored at the start of a paragraph push its text, when they
    /// leave no room beside them and would fit in a page of their own with it.
    fn under_objects(&self, at: &[Atom]) -> f32 {
        let s = self.s();
        let m = Frame { page: [0., 0., s.width, s.height], margin: [0., 0., s.width, s.height], column: (0., self.col_width()), paragraph: 0., odd: true };
        let mut h = 0f32;
        for a in at {
            let Kind::Object(o) = &a.kind else { continue };
            let Some(an) = o.anchor.as_ref().filter(|an| an.fitting == Wrap::TopAndBottom && an.v.0 == RelativeTo::Text) else { continue };
            let y = locate(o, an, &m).1;
            if (-0.5..1.).contains(&y) {
                h = h.max(y + o.height + o.overhang().1 + an.distance[2]);
            }
        }
        if h < (self.floor - self.ceiling) * 0.8 { h } else { 0. }
    }

    fn paragraph(&mut self, p: &'a Paragraph, ant: Option<&'a Paragraph>, rest: &'a [Block]) {
        let next = float_tables::next_of(rest);
        if let Some(Block::Paragraph(q)) = next.filter(|_| p.prop.drop_cap.is_some()) {
            if self.prepare_drop_cap(p, q) {
                return;
            }
        }
        if p.prop.page_break_before && !self.is_blank {
            self.new_page();
        }
        let (mut before, mut after) = spaces(p, ant, next, self.doc.add_spacing);
        self.says_page = false;
        let mut at = self.atoms(p);
        // Only what says the page is written again if it goes to another one.
        let says = std::mem::take(&mut self.says_page);
        let mut fresh = page_fields::Fresh::new(self.page_list.len());
        // One with a break inside goes on where that says, and what follows it with it.
        if p.prop.keep_next && !self.is_blank && !at.iter().any(|a| matches!(a.kind, Kind::PageBreak | Kind::ColumnBreak)) {
            let (h, last) = self.chain_height(p, ant, rest);
            // An object on the way takes the last line down with it.
            let y = self.y + h;
            let y = y.max(self.band(y - last, last).0 + last);
            if y > self.background() && h < (self.floor - self.ceiling) * 0.9 {
                self.next_column();
            }
        }
        if self.is_blank && self.page_list.len() > 1 && self.col == 0 && !self.page_idx().first_line && !self.doc.is_web() {
            before = 0.;
        }
        // The borders take their place: they are not drawn over the neighbours.
        let ends = visible_borders(p, ant, next);
        let room = border_room(p, &ends);
        before += room.0;
        after += room.1;
        let mut without_floats = None;
        let has_floating = at.iter().any(|a| matches!(&a.kind, Kind::Object(o) if o.anchor.is_some()));
        if has_floating {
            // If the paragraph does not fit here, its objects go with it.
            if !self.is_blank && self.y + before + self.under_objects(&at[..until_break(&at, 0)]) + self.empty_height(p) > self.background() {
                self.next_column();
                before = room.0;
            }
            // Close to the end its lines may still go to the next column: then this is undone.
            if !self.is_blank && self.y + before + 4. * self.empty_height(p) > self.background() || p.prop.keep_lines {
                without_floats = self.page_list.last().cloned();
            }
            self.floats(&at[..until_break(&at, 0)], self.y + before);
        }
        let mut w;
        let mut i = 0;
        let mut beginning = true;
        let mut y = self.y + before;
        loop {
            // Unequal columns: each one has its width.
            w = self.col_width();
            // With objects around, line by line; without them, the whole paragraph at once.
            let free = !self.page_idx().exclusions.iter().any(|e| e.bbox[1] + e.bbox[3] > y);
            let mut ls: Vec<(Line, f32, usize)> = vec![];
            if at.is_empty() {
                let l = self.empty_line(p, w);
                let (yy, ..) = self.band(y, l.height);
                ls.push((l, yy, 1));
            } else if free {
                let mut k = i;
                let mut yy = y;
                let cap = self.s().height;
                loop {
                    if says {
                        let moved = self.freshen(p, &mut fresh, &mut at, i, k, w);
                        shift(moved, &mut i, &mut k, &mut ls);
                    }
                    let x0 = self.drop_cap_left(p, ls.len());
                    let (l, j) = self.line(p, &mut at, k, x0, w, w);
                    let h = l.height;
                    let short = l.brk.is_some();
                    ls.push((l, yy, j));
                    yy += h;
                    k = j;
                    // A few extra lines are enough to decide widows.
                    if k >= at.len() || short || yy > cap + 3. * h {
                        break;
                    }
                }
            } else {
                let mut k = i;
                let mut yy = y;
                let pictures = at[k..].iter().any(is_inline);
                let rtl = p.prop.rtl;
                loop {
                    if says {
                        let moved = self.freshen(p, &mut fresh, &mut at, i, k, w);
                        shift(moved, &mut i, &mut k, &mut ls);
                    }
                    let drop = self.drop_cap_left(p, ls.len());
                    let ((y2, _, _, mut other), guide, l, j) = self.line_around(p, &mut at, k, yy, w, drop, pictures, &|e, y, h| e.band_within(y, h, (0., w), rtl), &|e, y, h| e.end_beside(y, h));
                    let mut h = l.height;
                    let mut short = l.brk.is_some();
                    let mut ends = l.d.texts.last().is_some_and(|t| t.following == After::Line);
                    ls.push((l, y2, j));
                    k = j;
                    // The rest of the line, past the object.
                    while let Some(gap) = other.filter(|_| k < at.len() && !short && !ends) {
                        let (y3, a, b, next) = self.band_within(y2, guide, gap, p.prop.rtl);
                        // A picture that does not fit there starts the next line.
                        if y3 != y2 || at[k..].iter().find(|a| a.width > 0.).is_some_and(|x| is_inline(x) && x.width > b - a + 0.5) {
                            break;
                        }
                        if says {
                            let moved = self.freshen(p, &mut fresh, &mut at, i, k, w);
                            shift(moved, &mut i, &mut k, &mut ls);
                        }
                        let (l, j) = self.line(p, &mut at, k, a, b, w);
                        h = h.max(l.height);
                        short = l.brk.is_some();
                        ends = l.d.texts.last().is_some_and(|t| t.following == After::Line);
                        ls.push((l, y2, j));
                        k = j;
                        other = next;
                    }
                    yy = y2 + h;
                    if k >= at.len() || short || yy > self.floor + 3. * h {
                        break;
                    }
                }
            }
            let full = ls.last().is_some_and(|l| l.2 >= at.len().max(1) || l.0.brk.is_some());
            let total = ls.len();
            // How many fit, counting the notes they drag along.
            let mut n = 0;
            let mut notes: Vec<Piece> = vec![];
            let mut notes_height = 0.;
            for (l, yy, _) in &ls {
                let new_items = if l.notes.is_empty() { vec![] } else { self.measure_notes(&l.notes) };
                let mut h: f32 = new_items.iter().map(|q| q.height).sum();
                if h > 0. && notes_height == 0. && self.page_idx().notes_height == 0. {
                    h += self.note_gap();
                }
                // A huge note may continue on the next page.
                let count = h.min((self.floor - self.ceiling) * 0.5);
                if yy + l.height - l.lead > self.background() - notes_height - count + 0.1 {
                    break;
                }
                notes_height += count;
                notes.extend(new_items);
                n += 1;
            }
            if n < total || !full {
                if p.prop.keep_lines && beginning && !self.is_blank && full {
                    n = 0;
                }
                // The parts of a line that an object cuts in two are one line, and go together.
                let starts: Vec<usize> = (0..total).filter(|k| *k == 0 || ls[*k].1 != ls[k - 1].1).collect();
                let mut fit = starts.iter().filter(|k| **k < n).count();
                if n < total && !starts.contains(&n) {
                    fit -= 1;
                }
                if p.prop.widow_control && fit > 0 {
                    if full && starts.len() - fit == 1 && fit > 1 {
                        fit -= 1;
                    }
                    if beginning && fit == 1 && starts.len() > 1 && !self.is_blank {
                        fit = 0;
                    }
                }
                if fit == 0 && self.is_blank {
                    fit = 1;
                }
                n = starts.get(fit).copied().unwrap_or(total);
                notes = (0..n).flat_map(|k| ls[k].0.notes.clone()).collect::<Vec<_>>().pipe(|v| self.measure_notes(&v));
            }
            let para_end = full && n == total && ls.last().is_some_and(|l| l.2 >= at.len());
            if n > 0 {
                if self.doc.shows_headings && beginning && !(p.prop.style.is_empty() && p.prop.outline.is_none()) {
                    let t = p.text();
                    if !t.trim().is_empty() {
                        self.page_idx().headings.push((p.prop.style.clone(), p.prop.outline, t.trim().replace(['\t', '\n'], " ")));
                    }
                }
                let (y0, y1) = (ls[0].1, ls[..n].iter().fold(0f32, |m, l| m.max(l.1 + l.0.height)));
                let x = self.x_col();
                let mut cmds = vec![];
                decorations(p, &mut cmds, x, y0, w, y1 - y0, ends.cut(beginning, para_end), (0., 0.));
                self.page_idx().body.cmds.append(&mut cmds);
                let letter_bottom = if self.drop.is_some() {
                    let v: Vec<(f32, f32)> = ls.iter().map(|(l, yy, _)| (*yy, yy + l.base)).collect();
                    self.place_drop_cap(p, x, &v)
                } else {
                    None
                };
                if self.marks.is_some() {
                    let refs: Vec<usize> = ls[..n].iter().flat_map(|l| l.0.notes.iter().copied()).collect();
                    self.page_idx().refs.extend(refs);
                }
                let bases: Vec<f32> = ls[..n].iter().map(|(l, yy, _)| yy + l.base).collect();
                self.number_lines(p, x, &bases);
                let g = self.page_idx();
                i = ls[n - 1].2;
                let brk = ls[n - 1].0.brk;
                // The end of the paragraph goes after a column break, with a line of its own there. The
                // one after a page break has none.
                let mark = if brk == Some(Break::Column) && i >= at.len() { ls[n - 1].0.d.texts.last_mut() } else { None };
                let mark = mark.map(|t| {
                    t.following = After::Line;
                    t.source.begin + 1
                });
                for (l, yy, _) in ls.into_iter().take(n) {
                    g.body.put(l.d, x, yy);
                }
                // A paragraph shorter than its drop cap does not let the next one under the letter.
                let y1 = if i >= at.len() { letter_bottom.map_or(y1, |f| y1.max(f)) } else { y1 };
                self.set_notes(notes);
                self.y = y1;
                let g = self.page_idx();
                g.bottom = g.bottom.max(y1);
                self.is_blank = false;
                self.touch();
                beginning = false;
                if i >= at.len() {
                    if mark.is_none() {
                        self.y += after;
                    }
                    self.y_max = self.y_max.max(self.y);
                    match brk {
                        Some(Break::Page) => self.new_page(),
                        Some(Break::Column) => self.next_column(),
                        None => {}
                    }
                    if let Some(begin) = mark {
                        let mut l = self.empty_line(p, w);
                        l.d.texts.iter_mut().for_each(|t| t.source.begin = begin);
                        let (x, y) = (self.x_col(), self.y);
                        self.page_idx().body.put(l.d, x, y);
                        self.y += l.height + after;
                        self.y_max = self.y_max.max(self.y);
                        self.is_blank = false;
                        self.touch();
                        // The paragraph began before.
                        self.began = None;
                    }
                    return;
                }
                match brk {
                    Some(k) => {
                        match k {
                            Break::Page => self.new_page(),
                            Break::Column => self.next_column(),
                        }
                        self.began = None;
                        y = self.y;
                        // What hangs from the text after the break goes there with it.
                        self.floats(&at[i..until_break(&at, i)], y);
                        continue;
                    }
                    None => {}
                }
            }
            if self.page_list.len() >= MAX_PAGES {
                return;
            }
            // Its objects are where the paragraph begins, not where it did not fit.
            let moved = without_floats.take().filter(|_| beginning);
            let again = moved.is_some();
            if let Some(state) = moved {
                *self.page_idx() = state;
            }
            self.next_column();
            if !beginning {
                self.began = None;
            }
            y = self.y;
            if again {
                self.floats(&at[..until_break(&at, 0)], y);
            }
        }
    }

    /// Height of a heading and of what must stay with it, and that of the last line of it all.
    fn chain_height(&mut self, p: &Paragraph, ant: Option<&Paragraph>, rest: &[Block]) -> (f32, f32) {
        let w = self.col_width();
        let mut h = 0.;
        let (mut ant, mut current) = (ant, p);
        for (k, b) in std::iter::once(None).chain(rest.iter().filter(|b| !float_tables::floats(b)).map(Some)).take(8).enumerate() {
            match b {
                Some(Block::Table(t)) => {
                    // Whatever moves to the next page together takes this along: the rows that stay
                    // with the next one, or the heading with some of the first one under it.
                    let shown = |f: &&Row| self.doc.show_changes || !f.deleted;
                    let header = t.rows.iter().filter(shown).take_while(|f| f.header).count();
                    let together = t.rows.iter().filter(shown).take_while(|f| crate::table::keeps(f)).count();
                    // Only those are measured: the table may have thousands, and all of them are
                    // measured again when it is placed.
                    let rows: Vec<Row> = t.rows.iter().filter(shown).take((header.max(together) + 1).min(MAX_TOGETHER)).cloned().collect();
                    let header = if header < rows.len() { header } else { 0 };
                    let group = together > 0 && together < MAX_TOGETHER;
                    let above = if self.doc.add_spacing { t.space[0] } else { (t.space[0] - current.prop.after).max(0.) };
                    let t = Table { rows, grid: t.grid.clone(), float: None, web: None, ..*t };
                    let t = self.measure_table(&t, w);
                    let first = t.rows.first().map_or(0., |f| f.height.min(60.));
                    let group = if group { self.rows_together(&t, 0, &rest[k..]) } else { 0. };
                    let heading = if header > 0 { t.rows[..header].iter().map(|f| f.height).sum::<f32>() + t.rows[header].height.min(40.) } else { 0. };
                    let page = (self.floor - self.ceiling) * 0.9;
                    // One too tall for the page is cut, right under this.
                    let least = [group, heading].into_iter().filter(|x| h + above + x < page).fold(first, f32::max);
                    return (h + above + least, least);
                }
                Some(Block::Paragraph(q)) => ant = Some(std::mem::replace(&mut current, q)),
                None => {}
            }
            let mut v = vec![];
            self.stack_paragraph(current, ant, None, w, f32::INFINITY, &mut v, None);
            v.retain(|z| !z.floating);
            if k > 0 && !current.prop.keep_next {
                // Of three lines, two do not stay without the third; and the space under the last
                // one is not needed.
                // Where loose lines are allowed, the first one is enough; a paragraph that is not to be split needs all.
                let loose = !current.prop.widow_control;
                let least = if loose { 1 } else { 2 };
                let all = v.len() <= least || v.len() == 3 && current.prop.widow_control || current.prop.keep_lines;
                let under = if all { spaces(current, ant, None, self.doc.add_spacing).1 } else { 0. };
                let n = if all { v.len() } else { least };
                let last = (v[n - 1].height - v[n - 1].lead - under).max(0.);
                return (h + v[..n - 1].iter().map(|z| z.height).sum::<f32>() + last, last);
            }
            h += v.iter().map(|z| z.height).sum::<f32>();
        }
        (h, 0.)
    }

    /// The height of the rows that stay together from `i` on, with the start of what follows the
    /// table if the last one stays with it; 0 if none does or they do not fit a page.
    fn rows_together(&mut self, t: &crate::table::LaidTable, i: usize, rest: &[Block]) -> f32 {
        let (mut h, max) = (0., (self.floor - self.ceiling) * 0.95);
        for f in &t.rows[i..] {
            h += f.height;
            if h > max {
                return 0.;
            }
            if !f.keep {
                return h;
            }
        }
        let next = match float_tables::next_of(rest) {
            Some(Block::Paragraph(q)) => {
                let mut v = vec![];
                self.stack_paragraph(q, None, None, self.col_width(), f32::INFINITY, &mut v, None);
                v.iter().filter(|z| !z.floating).take(2).map(|z| z.height).sum()
            }
            _ => 0.,
        };
        if h + next > max { 0. } else { h + next }
    }

    /// `follows`: it is under a paragraph that stays with it, which has already looked for the page
    /// where both fit.
    fn table(&mut self, t: &'a Table, (block, points): (usize, bool), follows: bool, rest: &[Block]) {
        // A page break in the first paragraph of the table goes before the table, as in Word
        // and LibreOffice.
        let first = t.rows.first().and_then(|r| r.cells.first()).and_then(|c| c.blocks.first());
        if matches!(first, Some(Block::Paragraph(p)) if p.prop.page_break_before) && !self.is_blank {
            self.new_page();
        }
        let w = self.col_width();
        let (t, mut how) = self.rows_of(t, block, w, points);
        let (y, a, b) = self.band(self.y, t.rows.first().map_or(10., |f| f.height));
        self.y = y;
        let mut t = t;
        if a > 0. || b < w {
            self.beside_or_under(&mut t, (a, b), w);
        }
        self.place_rows(t, &mut how, None, follows, rest);
        self.y_max = self.y_max.max(self.y);
    }
    /// The rows of a table from here on, through the columns and pages it needs. `float`: across, how
    /// one with a place of its own says it and its size. Says where it begins in the last of them.
    fn place_rows(&mut self, mut t: crate::table::LaidTable, how: &mut rows::Rows<'a>, float: Option<(f32, &document::typography::TableFloat, (f32, f32))>, follows: bool, rest: &[Block]) -> f32 {
        let across = |e: &Self| float.map_or_else(|| e.x_col(), |f| e.place_of(f.1, f.2, 0.).0);
        let mut x = float.map_or_else(|| self.x_col(), |f| f.0);
        let mut from = self.y;
        let start = how.starts(&mut t);
        let header = how.measuring.header();
        self.measure_rows(&mut t, &mut how.measuring, header);
        let header_height: f32 = t.rows[..header].iter().map(|f| f.height).sum();
        let repeat_header = header > 0 && header_height < (self.floor - self.ceiling) * 0.5;
        let mut borders: Vec<Command> = vec![];
        let mut i = 0;
        // The last row that has a part in another page.
        let mut parted = None;
        if let Some(row) = start {
            i = row;
            parted = how.is_split().then_some(i);
            if self.record_row(&t, how, i, parted.is_some()) {
                return from;
            }
            for k in (0..header).filter(|_| repeat_header) {
                self.row(&mut t, x, k, &mut borders, HeadRow::Again);
            }
            if !repeat_header && parted.is_none() {
                self.measure_rows(&mut t, &mut how.measuring, i);
                Engine::begins(&mut t, i);
            }
            self.is_blank = true;
        }
        // The last row that began a page.
        let mut top = start.filter(|_| !repeat_header && parted.is_none());
        // Safety net: each new page places at least something.
        while i < t.rows.len() {
            self.measure_rows(&mut t, &mut how.measuring, i);
            if self.any_paged && i >= header && parted != Some(i) && self.measure_again(&mut t, &how.measuring, i) && top == Some(i) {
                Engine::begins(&mut t, i);
            }
            if self.broken {
                return from;
            }
            let mut stub = self.background() - self.y;
            let notes = t.rows[i].notes();
            if !notes.is_empty() && !self.is_blank {
                // Its notes go with it; a huge one may go on in the next page.
                let gap = if self.page_idx().notes_height == 0. { self.note_gap() } else { 0. };
                let h = self.measure_notes(&notes).iter().map(|n| n.height).sum::<f32>();
                if h > 0. {
                    stub -= (h + gap).min((self.floor - self.ceiling) * 0.5);
                }
            }
            let mut height = t.rows[i].height;
            // Looked at once for all those that stay together.
            if t.rows[i].keep && (i == 0 && !follows || i > 0 && !t.rows[i - 1].keep) && !self.is_blank {
                let (mut k, mut h) = (i, 0.);
                while let Some(f) = t.rows.get(k).filter(|f| f.keep && h <= self.floor - self.ceiling) {
                    (h, k) = (h + f.height, k + 1);
                    self.measure_rows(&mut t, &mut how.measuring, k);
                }
                let h = self.rows_together(&t, i, rest);
                if h > stub + 0.1 {
                    self.page_idx().body.cmds.append(&mut borders);
                    if self.page_list.len() >= MAX_PAGES {
                        return from;
                    }
                    self.next_column();
                    (x, from) = (across(self), self.y);
                    if self.leaves(&t, how, i, parted == Some(i), float.is_some()) {
                        return from;
                    }
                    if repeat_header && i >= header {
                        for k in 0..header {
                            self.row(&mut t, x, k, &mut borders, HeadRow::Again);
                        }
                        self.is_blank = true;
                    } else if parted != Some(i) {
                        top = Some(i);
                        Engine::begins(&mut t, i);
                    }
                    continue;
                }
            }
            if i < header {
                // The heading is not left alone at the bottom.
                height = header_height + t.rows.get(header).map_or(0., |f| f.height.min(40.));
            }
            if height <= stub + 0.1 {
                if i >= header {
                    Engine::split_merges(&mut t, i, stub);
                }
                self.row(&mut t, x, i, &mut borders, if i < header && repeat_header { HeadRow::First } else { HeadRow::No });
                i += 1;
                continue;
            }
            let forced = self.is_blank;
            if i >= header || forced {
                if let Some(part) = Engine::split_row(&mut t.rows[i], stub, forced) {
                    t.rows.insert(i, part);
                    self.row(&mut t, x, i, &mut borders, HeadRow::No);
                    t.rows.remove(i);
                    Engine::fit_merges(&mut t, i);
                    parted = Some(i);
                } else if forced {
                    self.row(&mut t, x, i, &mut borders, if i < header && repeat_header { HeadRow::First } else { HeadRow::No });
                    i += 1;
                    if i >= t.rows.len() {
                        break;
                    }
                }
            }
            self.page_idx().body.cmds.append(&mut borders);
            if self.page_list.len() >= MAX_PAGES {
                return from;
            }
            self.next_column();
            (x, from) = (across(self), self.y);
            if self.leaves(&t, how, i, parted == Some(i), float.is_some()) {
                return from;
            }
            if repeat_header && i >= header {
                for k in 0..header {
                    self.row(&mut t, x, k, &mut borders, HeadRow::Again);
                }
                self.is_blank = true;
            } else if parted != Some(i) {
                top = Some(i);
                Engine::begins(&mut t, i);
            }
        }
        self.page_idx().body.cmds.append(&mut borders);
        from
    }

    /// A page has just been opened for row `i`: whether what is left of the table is not needed.
    fn leaves(&mut self, t: &crate::table::LaidTable, how: &mut rows::Rows<'a>, i: usize, split: bool, floats: bool) -> bool {
        if floats {
            return false;
        }
        if self.page_list.len() >= self.until || self.stopped() {
            self.cut |= self.until < MAX_PAGES;
            return true;
        }
        self.record_row(t, how, i, split)
    }
    fn row(&mut self, t: &mut crate::table::LaidTable, x: f32, i: usize, borders: &mut Vec<Command>, heading: HeadRow) {
        let mut d = DrawList::default();
        let (mut b, mut notes) = (vec![], vec![]);
        if self.any_paged {
            self.row_on_this_page(&mut t.rows[i]);
        }
        Engine::paint_row(t, i, &mut d, &mut b, &mut notes, 0., heading != HeadRow::No);
        d.tables.extend(t.on_page(i, 0.));
        let y = self.y;
        b.iter_mut().for_each(|o| crate::translate(o, x, y));
        borders.append(&mut b);
        self.page_idx().body.put(d, x, y);
        // The notes of a heading are at the foot of the first page only.
        if !notes.is_empty() && heading != HeadRow::Again {
            let v = self.measure_notes(&notes);
            self.set_notes(v);
            if self.marks.is_some() && heading == HeadRow::No {
                self.page_idx().refs.append(&mut notes);
            }
        }
        self.y += t.rows[i].height;
        let y = self.y;
        let g = self.page_idx();
        g.bottom = g.bottom.max(y);
        self.is_blank = false;
        self.touch();
    }

    fn column_start(&self, block: usize) -> ColumnStart {
        (self.page_list.len(), self.page_list.last().cloned(), self.y, self.ceiling, self.floor, self.is_blank, block)
    }

    /// A block for the milestones: its section and which one it is.
    fn place(&self, block: usize) -> (usize, usize) {
        self.tail.map_or((self.sec, block), |k| (self.doc.sections.len(), k + block))
    }
    /// The block at one of those places.
    fn block_at(&self, (sec, mut block): (usize, usize)) -> Option<&'a Block> {
        if let Some(s) = self.doc.sections.get(sec) {
            return s.blocks.get(block);
        }
        self.doc.notes_at_the_end().find_map(|n| {
            let found = n.blocks.get(block);
            block = block.wrapping_sub(n.blocks.len());
            found
        })
    }

    /// Records a milestone if this is the first block of the page, or if `last` is and may have to be
    /// laid out again. `true` if it can already stop.
    fn record(&mut self, block: usize, last: Option<usize>) -> bool {
        let Some(v) = &self.checkpoints else { return false };
        let n = self.page_list.len();
        if v.last().is_some_and(|h| h.page_list == n) || !self.remaining_notes.is_empty() || self.limit.is_some() || self.drop.is_some() {
            return false;
        }
        // Its columns are balanced from the block where that began: going on from another one would not be the same.
        if self.last_page.as_ref().is_some_and(|m| if m.0 == n { m.6 != block } else { self.watch }) {
            return false;
        }
        let whole = self.began.as_ref().filter(|b| b.0 == n).zip(last);
        let page = whole.map_or(self.page_list.last(), |(b, _)| b.1.as_ref());
        // Tables with text around them may go back over what is on the page.
        let bare = |p: &&PageState| p.notes.is_empty() && p.exclusions.len() == p.of_story && p.behind.cmds.is_empty() && p.in_front.cmds.is_empty();
        let Some(p) = page.filter(|p| !self.watch || bare(p)) else { return false };
        let (block, h) = match whole {
            Some((b, k)) => (k, Checkpoint { sec: self.place(k).0, block: self.place(k).1, row: None, page_list: n, page_idx: p.clone(), y: b.2, y_max: b.2, ceiling: b.3, floor: b.4, col: 0, is_blank: b.5 }),
            None => (block, Checkpoint { sec: self.place(block).0, block: self.place(block).1, row: None, page_list: n, page_idx: p.clone(), y: self.y, y_max: self.y_max, ceiling: self.ceiling, floor: self.floor, col: self.col, is_blank: self.is_blank }),
        };
        let here = self.place(block);
        if let Some(q) = self.query.as_ref().filter(|q| past(here, q.at)) {
            let i = q.old.binary_search_by_key(&n, |v| v.page_list).ok();
            self.found = i.filter(|i| (*i < q.fresh || past(here, q.touched)) && q.old[*i].same(&h));
            if self.found.is_some() {
                return true;
            }
        }
        self.checkpoints.as_mut().expect("hay hitos").push(h);
        false
    }
    fn body_from(&mut self, b: &'a [Block], from: usize, points: bool) {
        // Tables with a place of their own are not in between.
        let before = |from: usize| match b[..from].iter().rfind(|b| !float_tables::floats(b)) {
            Some(Block::Paragraph(p)) => Some(p),
            _ => None,
        };
        let mut ant: Option<&Paragraph> = before(from);
        let mut framed = 0;
        // Of all the blocks, or the milestones would not be the same when it goes on from one.
        let mut again = b.iter().any(float_tables::floats).then(float_tables::Again::default);
        self.watch = again.is_some();
        self.gap = (0, 0);
        let (mut next, mut last) = (from, None);
        while let Some(x) = b.get(next) {
            let i = next;
            next += 1;
            // Laid out with the first one of its frame.
            if i < framed {
                ant = None;
                continue;
            }
            // Before anything takes the pages up to here as finished.
            if let Some(from) = again.as_mut().and_then(|a| self.strayed(a, i)) {
                next = from;
                framed = 0;
                ant = before(from);
                continue;
            }
            if self.page_list.len() >= self.until || self.stopped() {
                self.cut |= self.until < MAX_PAGES;
                return;
            }
            let row = self.start_row.take();
            if points && row.is_none() && self.record(i, last) {
                return;
            }
            // Not while trying heights for balanced columns.
            if self.query.as_ref().is_some_and(|q| past(self.place(i), q.at)) && self.is_enough() {
                return;
            }
            // Where the last page starts, to balance its columns.
            if let Some(a) = &mut again {
                self.remember_start(a, i, last);
                last = matches!(x, Block::Paragraph(p) if p.prop.frame.is_none() && self.drop.is_none()).then_some(i);
            }
            if row.is_none() && self.last_page.as_ref().is_some_and(|m| m.0 < self.page_list.len()) && self.col == 0 && self.remaining_notes.is_empty() {
                self.last_page = Some(self.column_start(i));
            }
            #[cfg(test)]
            PLACED.set(PLACED.get() + 1);
            // As if it were accepted: not even its empty line.
            if self.doc.is_unseen(x) {
                continue;
            }
            match x {
                // An empty paragraph that only holds the end of its section takes no height.
                Block::Paragraph(p) if i > 0 && i + 1 == b.len() && ant.is_some() && self.is_section_mark(p, b) => self.section_mark(p),
                Block::Paragraph(p) if p.prop.frame.is_some() => {
                    if let Some((f, n)) = frames::run_of(&b[i..]) {
                        self.place_frame(f, &b[i..i + n]);
                        framed = i + n;
                    }
                    ant = None;
                }
                Block::Paragraph(p) => {
                    self.paragraph(p, ant, &b[i + 1..]);
                    ant = Some(p);
                }
                Block::Table(t) if t.float.is_some() && self.has_room_for_float() => {
                    if let Some(from) = again.as_mut().and_then(|a| self.place_table(b, i, ant, a)) {
                        next = from;
                        framed = 0;
                        ant = before(from);
                    }
                }
                Block::Table(t) => {
                    let rest = row.is_some();
                    // Like the space of two paragraphs, it is added or only the larger one stays.
                    let [mut above, mut below] = t.space;
                    if !self.doc.add_spacing {
                        above = (above - ant.map_or(0., |p| p.prop.after)).max(0.);
                        below = (below - if let Some(Block::Paragraph(q)) = self.next_text(b, i) { q.prop.before } else { 0. }).max(0.);
                    }
                    if !self.is_blank && !rest {
                        self.y += above;
                    }
                    if let Some(row) = row {
                        match self.rows_from(row, i, points) {
                            Some((t, mut how)) if again.is_none() => {
                                self.place_rows(t, &mut how, None, false, &b[i + 1..]);
                                self.y_max = self.y_max.max(self.y);
                            }
                            _ => self.broken = true,
                        }
                    } else {
                        self.table(t, (i, points && self.tail.is_none()), matches!(i.checked_sub(1).map(|k| &b[k]), Some(Block::Paragraph(p)) if p.prop.keep_next), &b[i + 1..]);
                    }
                    if self.found.is_some() || self.cut || self.broken {
                        return;
                    }
                    self.y += below;
                    ant = None;
                }
            }
        }
    }

    /// Already past the change, whether there are as many pages as were asked for.
    fn is_enough(&mut self) -> bool {
        let (Some(n), Some(q), None) = (self.more, &self.query, self.limit) else { return false };
        // If the pages from before are close, up to them: this change may undo the last one.
        let last = self.page_list.len() + n;
        let last = *self.enough.get_or_insert(if (last..last + 3).contains(&q.valid) { q.valid + 1 } else { last });
        let enough = self.page_list.len() > last;
        self.cut |= enough;
        enough
    }
    /// Whether `p`, the last block of `b`, is only there to end the section, as LibreOffice sees it.
    fn is_section_mark(&self, p: &Paragraph, b: &[Block]) -> bool {
        self.sec + 1 < self.doc.sections.len() && std::ptr::eq(b, &*self.doc.sections[self.sec].blocks) && p.chunks.is_empty() && p.prop.num.is_none() && !p.prop.page_break_before && p.prop.borders.iter().all(Option::is_none)
    }
    /// Its place is still there for the cursor.
    fn section_mark(&mut self, p: &Paragraph) {
        let w = self.col_width();
        let l = self.empty_line(p, w);
        let (x, y) = (self.x_col(), self.y.min(self.floor - l.height).max(self.ceiling));
        self.page_idx().body.put(l.d, x, y);
    }

    fn section(&mut self, i: usize) {
        let s = self.doc.shape(i);
        if i > 0 && !self.page_list.is_empty() {
            self.sec = i - 1;
            self.grid = self.doc.sections[i - 1].grid;
            self.close_columns();
        }
        let ant = self.page_list.last().map(|p| self.doc.shape(p.sec));
        let continues = s.start == Start::Continuous && ant.is_some_and(|a| a.width == s.width && a.height == s.height);
        self.sec = i;
        self.grid = s.grid;
        if continues {
            // Continues on the same page, below what came before.
            self.y = self.y.max(self.y_max);
            self.ceiling = self.y;
            self.y_max = self.y;
            self.col = 0;
            if let Some(n) = s.page_num_start.filter(|_| self.is_blank) {
                self.page_idx().num = n;
                self.say_page();
            }
        } else {
            // A page break right before: the page it opened is the one of this section.
            if self.page_list.len() > 1
                && self.remaining_notes.is_empty()
                && self.page_list.last().is_some_and(|p| p.section_texts == 0 && p.is_empty())
                // Not the page the previous section itself began, which is blank on purpose.
                && (self.page_list[self.page_list.len() - 2].sec + 1 == i || i > 0 && self.doc.shape(i - 1).start == Start::Continuous)
            {
                self.page_list.pop();
            }
            self.new_page();
            let n = self.page_idx().num;
            if s.page_num_start.is_none() && self.page_list.len() > 1 && (s.start == Start::EvenPage && n % 2 != 0 || s.start == Start::OddPage && n % 2 == 0) {
                self.new_page();
                self.page_idx().first_line = true;
            }
        }
        self.section_text(0, true);
    }
    /// The text of the section from a block on, with its columns balanced if they are to be.
    fn section_text(&mut self, from: usize, points: bool) {
        let i = self.sec;
        let text = &self.doc.sections[i].blocks;
        let balance = self.s().columns > 1 && self.doc.sections.get(i + 1).is_some_and(|q| q.start == Start::Continuous);
        if !balance {
            self.body_from(text, from, points);
            return;
        }
        // Balanced columns: look for the smallest height at which everything fits.
        // The page may have begun with the end of a block that goes on in another column, or of a table.
        let inside = self.col > 0 || self.start_row.is_some();
        self.last_page = Some(if inside { ColumnStart::default() } else { self.column_start(from) });
        self.body_from(text, from, points);
        let last = self.last_page.take();
        if self.is_over() {
            return;
        }
        // Only what is on the last page is balanced, from the first block that starts there.
        let Some(snapshot) = last.filter(|m| m.0 == self.page_list.len()) else { return };
        let from = snapshot.6;
        let number = (self.page_num.clone(), self.page_value);
        let go_back = |m: &mut Self| {
            m.page_list.truncate(snapshot.0);
            if let (Some(u), Some(f)) = (m.page_list.last_mut(), &snapshot.1) {
                *u = f.clone();
            }
            (m.y, m.ceiling, m.floor, m.is_blank, m.col, m.y_max) = (snapshot.2, snapshot.3, snapshot.4, snapshot.5, 0, snapshot.2);
            (m.page_num, m.page_value) = number.clone();
            m.limit = None;
            m.remaining_notes.clear();
        };
        let (mut a, mut b) = (snapshot.2, self.background());
        // A height that needs another page is not enough, whatever comes after.
        let until = std::mem::replace(&mut self.until, snapshot.0 + 1);
        for _ in 0..9 {
            go_back(self);
            let m = (a + b) / 2.;
            self.limit = Some(m);
            self.body_from(text, from, false);
            (self.cut, self.drop) = (false, None);
            if self.page_list.len() > snapshot.0 || self.y_max > m + 20. {
                a = m;
            } else {
                b = m;
            }
        }
        self.until = until;
        go_back(self);
        self.limit = Some(b);
        self.body_from(text, from, false);
        self.limit = None;
    }

    /// Ready to go on from a milestone, as if everything before it were laid out.
    fn resume_at(&mut self, h: Checkpoint) {
        // The earlier pages are not used: they only count for numbering.
        self.page_list = vec![PageState::default(); h.page_list - 1];
        self.page_list.push(h.page_idx);
        // The notes at the end are laid out with the last section.
        self.sec = h.sec.min(self.doc.sections.len().saturating_sub(1));
        self.grid = self.s().grid;
        (self.y, self.y_max, self.ceiling, self.floor, self.col, self.is_blank) = (h.y, h.y_max, h.ceiling, h.floor, h.col, h.is_blank);
        self.say_page();
        // Header and footer heights, needed to place the notes.
        self.story_height(false);
        self.story_height(true);
        self.in_body = true;
        self.start_row = h.row;
    }
    /// From the milestone it was left at to the end, or until it finds one that did not change or
    /// there are enough pages.
    fn go_on(&mut self, sec: usize, block: usize) {
        let doc = self.doc;
        let mut from = Some(block);
        if sec < doc.sections.len() {
            from = None;
            self.section_text(block, true);
            for i in sec + 1..doc.sections.len() {
                if self.is_over() {
                    return;
                }
                self.section(i);
            }
            if self.is_over() {
                return;
            }
            self.close_columns();
        }
        self.notes_at_the_end(from);
    }
    /// What comes after this is not to be laid out.
    fn is_over(&self) -> bool {
        self.found.is_some() || self.cut || self.broken
    }
    /// The notes that go after the text, from one of all their blocks on or from the line above them,
    /// and what is left of those at the foot of the pages.
    fn notes_at_the_end(&mut self, from: Option<usize>) {
        let (doc, mut first) = (self.doc, 0);
        for (i, n) in doc.notes_at_the_end().enumerate() {
            if i == 0 && from.is_none() {
                if doc.endnotes_apart && !self.is_blank {
                    self.new_page();
                }
                self.y += 8.;
                let (x, y) = (self.x_col(), self.y);
                self.page_idx().body.cmds.push(Command::Line { x0: x, y0: y, x1: x + 144., y1: y, thickness: 0.5, color: 0, dash: Dash::Solid });
                self.y += 6.;
            }
            let end = first + n.blocks.len();
            if from.is_none_or(|k| k < end) {
                self.grid = 0.;
                self.tail = Some(first);
                self.body_from(&n.blocks, from.unwrap_or(0).saturating_sub(first), true);
                self.tail = None;
                if self.is_over() || self.stopped() {
                    return;
                }
            }
            first = end;
        }
        while !self.remaining_notes.is_empty() && self.page_list.len() < MAX_PAGES.min(self.until) {
            self.new_page();
        }
    }
    /// The document ends here, and the pages before this layout started are still right.
    fn ends(&self, count: usize, shows_total: bool) -> bool {
        self.remaining_notes.is_empty() && (self.page_list.len() == count || !shows_total && !self.shows_total)
    }
    /// Notes numbered by page: those of the pages laid out again must keep their marks.
    fn same_marks(&self, base: usize, end: usize) -> bool {
        self.marks.as_ref().is_none_or(|m| {
            let now = self.doc.marks_by_page(self.page_list[base..end].iter().map(|p| &p.refs[..]));
            self.page_list[base..end].iter().flat_map(|p| &p.refs).all(|i| now.get(*i) == m.get(*i))
        })
    }

    /// Lays out again only the pages affected by the change of one paragraph, and at most `more`
    /// after the one where it ends. If the rest cannot be reused, the pages stay as they were.
    pub fn relayout(mut self, sec: usize, block: usize, more: Option<usize>, pages: &mut Vec<Page>, c: &mut Checkpoints) -> Relaid {
        // A new paragraph can change what the earlier headings decide.
        let (Some(k), prints) = self.start_for(&c.points[..c.fresh], sec, block) else { return Relaid::No };
        let last_row = prints.as_ref().and_then(|p| Self::last_changed(&c.points[..c.fresh], sec, block, p));
        let h = c.points[k].clone();
        let (base, start) = (h.page_list - 1, (h.sec, h.block));
        let touched = (sec, block).max(c.touched.unwrap_or((0, 0)));
        (self.total, self.sections, self.more) = (c.count, c.sections.clone(), more);
        self.resume_at(h);
        let old = std::mem::take(&mut c.points);
        self.checkpoints = Some(old[..k].to_vec());
        self.query = Some(Query { at: (sec, block), touched, old, fresh: c.fresh, valid: c.valid, prints: prints.clone(), last_row });
        self.cells = c.cells.take();
        if let Some(x) = &mut self.cells {
            x.turn();
        }
        self.go_on(start.0, start.1);
        c.cells = self.cells.take();
        let old = self.query.take().map(|q| q.old).unwrap_or_default();
        if self.broken {
            c.points = old;
            return Relaid::No;
        }
        // The page left halfway is of no use.
        let end = match self.found {
            Some(j) => old[j].page_list - 1,
            None => self.page_list.len() - self.cut as usize,
        };
        let right = self.found.is_some() || self.cut || self.ends(c.count, c.shows_total);
        // An old page would still show what has changed.
        let twice = self.cut && pages.get(end).is_some_and(|p| {
            let mut here = false;
            for (s, b) in [(sec, block), touched] {
                for (i, x) in (b.saturating_sub(1)..b + 2).filter_map(|i| Some((i, self.block_at((s, i))?))) {
                    // Of a table, only the rows that are not as in the old pages.
                    let then = prints.as_ref().filter(|_| (s, i) == (sec, block)).zip(old.iter().rfind(|h| h.at(s, i)));
                    let v = then.and_then(|(now, h)| self.changed_blocks(h, now)).unwrap_or_else(|| vec![x]);
                    for b in v {
                        document::paragraphs(std::slice::from_ref(b), &mut |q| here |= q.id != 0 && p.texts.iter().any(|t| t.source.p == q.id));
                    }
                }
            }
            here
        });
        let whole = !self.cut && (c.stale().is_none() || self.found.is_none_or(|j| j >= c.fresh));
        // The pages of each section: those of before, these and, if it does not end here, the rest.
        let rest = if self.found.is_some() || self.cut { pages.get(end..).unwrap_or_default() } else { &[] };
        let now = self.page_list[base..end].iter().map(|p| (p.sec, p.until));
        let ranges = heads::ranges(self.doc.sections.len(), pages.iter().take(base).map(|p| p.head.sections()).chain(now).chain(rest.iter().map(|p| p.head.sections())));
        let sections = heads::counts(&ranges);
        // The pages that are not laid out again would say how many there were.
        let miscounted = whole && (c.shows_sections || self.shows_sections) && sections != c.sections;
        if !right || twice || miscounted || !self.same_marks(base, end) {
            c.points = old;
            return Relaid::No;
        }
        c.shows_total |= self.shows_total;
        c.shows_sections |= self.shows_sections;
        c.ranges = ranges;
        if whole {
            c.sections = sections;
        }
        heads::add_rooms(&mut c.rooms, std::mem::take(&mut self.rooms));
        let new_items: Vec<PageState> = self.page_list.drain(base..end).collect();
        if self.found.is_none() && !self.cut {
            pages.truncate(end);
            c.count = end;
        }
        self.total = c.count;
        for (i, p) in new_items.into_iter().enumerate() {
            let p = self.close(p, false);
            match pages.get_mut(base + i) {
                Some(x) => *x = p,
                None => pages.push(p),
            }
        }
        c.points = self.checkpoints.take().unwrap_or_default();
        let new = c.points.len();
        if let Some(j) = self.found {
            let fresh = new + c.fresh.saturating_sub(j);
            c.points.extend(old.into_iter().skip(j));
            c.fresh = if whole { c.points.len() } else { fresh };
            c.apart = !whole;
        } else {
            // Those of the pages that are still the old ones: another change may lead back to them.
            if self.cut {
                let first = if c.stale().is_some() { c.fresh } else { 0 };
                let last = c.points.last().map_or(end, |h| h.page_list.max(end));
                c.points.extend(old.into_iter().skip(first).filter(|h| h.page_list > last));
            }
            c.fresh = new;
        }
        // Their pages are right with the table as it is now.
        if let Some(now) = &prints {
            c.points[..c.fresh].iter_mut().filter(|h| h.at(sec, block)).for_each(|h| h.set_prints(now));
        }
        if whole {
            (c.valid, c.touched) = (usize::MAX, None);
            return Relaid::Whole;
        }
        if self.cut {
            c.valid = end;
        }
        c.touched = Some(touched);
        Relaid::Cut
    }

    /// The pages from the one that starts at milestone `h` to the end. Nothing if they do not go
    /// with the earlier ones.
    /// And the cells it had, with those of now.
    #[allow(clippy::type_complexity)]
    pub fn rest(mut self, h: Checkpoint, known: &Counted) -> (Option<Laid>, Option<crate::cells::Cells>) {
        if let Some(x) = &mut self.cells {
            x.turn();
        }
        let done = self.rest_of(h, known);
        if let Some(x) = self.cells.as_mut().filter(|_| done.is_none()) {
            x.unused();
        }
        (done, self.cells)
    }
    fn rest_of(&mut self, h: Checkpoint, known: &Counted) -> Option<Laid> {
        let count = known.count;
        let (sec, from, base) = (h.sec, h.block, h.page_list - 1);
        if !self.is_there(&h, &mut None) {
            return None;
        }
        (self.total, self.sections) = (count, known.sections.clone());
        self.checkpoints = Some(vec![]);
        self.resume_at(h);
        self.go_on(sec, from);
        let end = self.page_list.len();
        if self.stopped() || self.broken || !self.ends(count, known.shows_total) || !self.same_marks(base, end) {
            return None;
        }
        // The pages before the milestone, and these.
        let mut ranges = heads::ranges(self.doc.sections.len(), self.page_list.iter().map(|p| (p.sec, p.until)).enumerate().map(|(i, p)| if i < base { (1, 0) } else { p }));
        for (r, old) in ranges.iter_mut().zip(&known.ranges) {
            if (old.0 as usize) < base {
                *r = if r.0 == u32::MAX { (old.0, old.1.min(base as u32 - 1)) } else { (old.0, r.1) };
            }
        }
        let (shows_total, shows_sections) = (known.shows_total || self.shows_total, known.shows_sections || self.shows_sections);
        let sections = heads::counts(&ranges);
        if shows_sections && sections != known.sections {
            return None;
        }
        let v: Vec<PageState> = self.page_list.drain(base..).collect();
        self.total = end;
        let points = self.checkpoints.take().unwrap_or_default();
        let pages = v.into_iter().map(|p| self.close(p, false)).collect();
        Some(Laid { pages, points, rooms: std::mem::take(&mut self.rooms), shows_total, shows_sections, uses_total: false })
    }
    /// The first `n` pages, in a document known to have `count`. Nothing if it ends before.
    pub fn first(mut self, n: usize, count: usize, sections: Arc<[u32]>) -> Option<Laid> {
        (self.total, self.sections) = (count, sections);
        self.checkpoints = Some(vec![]);
        self.until = (n + 1).min(MAX_PAGES - 1);
        self.in_body = true;
        for i in 0..self.doc.sections.len() {
            self.section(i);
            if self.cut {
                break;
            }
        }
        if !self.cut {
            return None;
        }
        // The one left halfway is of no use.
        self.page_list.pop();
        let v = std::mem::take(&mut self.page_list);
        let points = self.checkpoints.take().unwrap_or_default();
        let pages = v.into_iter().map(|p| self.close(p, false)).collect();
        Some(Laid { pages, points, rooms: self.rooms, shows_total: self.shows_total, shows_sections: self.shows_sections, uses_total: false })
    }
    /// Nobody waits for this any more.
    pub fn stopped(&self) -> bool {
        self.stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Lays out only `n` pages from page `from`, starting at the closest earlier milestone.
    /// They are an approximation (numbers and fields that count pages may be off), to show
    /// the visible pages at once while the whole document is laid out elsewhere.
    pub fn preview(mut self, from: usize, n: usize, checkpoints: &[Checkpoint]) -> Option<(usize, Vec<Page>)> {
        let mut looked = None;
        let n_sections = self.doc.sections.len();
        // The change may have taken away the section where a milestone is, or the one its page is of.
        let still = |h: &&Checkpoint| h.page_list <= from + 1 && h.sec <= n_sections && h.page_idx.sec < n_sections;
        let h = checkpoints.iter().rev().filter(still).find(|h| self.is_there(h, &mut looked))?.clone();
        let (sec, block) = (h.sec, h.block);
        self.resume_at(h);
        // One more page, so that the last one shown is complete.
        self.until = (from + n + 1).min(MAX_PAGES);
        let mut at = Some(block);
        if let Some(s) = self.doc.sections.get(sec) {
            at = None;
            self.section_text(block.min(s.blocks.len()), false);
            for i in sec + 1..n_sections {
                if self.page_list.len() >= self.until {
                    break;
                }
                self.section(i);
            }
            self.close_columns();
        }
        if self.page_list.len() < self.until {
            self.notes_at_the_end(at);
        }
        self.total = self.total.max(self.page_list.len());
        let end = self.page_list.len().min(from + n).max(from);
        let v: Vec<PageState> = self.page_list.drain(from.min(self.page_list.len())..end.min(self.page_list.len())).collect();
        Some((from, v.into_iter().map(|p| self.close(p, true)).collect()))
    }

    pub fn all_with(mut self, advance: &mut dyn FnMut(Vec<Page>)) -> Laid {
        if self.doc.sections.is_empty() {
            return Laid::default();
        }
        self.in_body = true;
        let mut warned = false;
        for i in 0..self.doc.sections.len() {
            self.section(i);
            if !warned && self.page_list.len() > FIRST {
                warned = true;
                let v = self.page_list[..FIRST].to_vec();
                let v = v.into_iter().map(|p| self.close(p, true)).collect();
                advance(v);
                // Back to the page where the text was.
                (self.in_body, self.closing) = (true, None);
                self.say_page();
            }
        }
        self.close_columns();
        self.notes_at_the_end(None);
        self.total = self.page_list.len();
        self.count_sections();
        let page_list = std::mem::take(&mut self.page_list);
        let uses = self.uses_total;
        let checkpoints = self.checkpoints.take().unwrap_or_default();
        let pages = page_list.into_iter().map(|p| self.close(p, false)).collect();
        Laid { pages, points: checkpoints, rooms: self.rooms, shows_total: self.shows_total, shows_sections: self.shows_sections, uses_total: uses }
    }

    /// Joins the layers of a page and adds header, footer and notes.
    fn close(&mut self, mut p: PageState, provisional: bool) -> Page {
        self.in_body = false;
        self.forget_areas();
        let s = self.doc.shape(p.sec);
        self.closing = self.doc.shows_headings.then(|| (p.headings.clone(), p.earlier.clone()));
        let margin = s.margins(self.doc.mirrored, p.num);
        let w = s.width - margin[1] - margin[3];
        let mut d = self.head(&p, provisional);
        let head = Self::head_mark(&p, &d);
        let mut overlay = DrawList::default();
        crate::depth::sort(&p.layers, &mut p.behind, &mut p.in_front);
        d.put(p.behind, 0., 0.);
        // Vertical margin of the section: only for single pages, such as covers.
        let mut down = 0.;
        if s.vertical != Vertical::Top && p.notes.is_empty() && p.in_front.cmds.is_empty() {
            let end = p.body.texts.iter().map(|t| t.y + t.h).fold(0f32, f32::max);
            let free = (s.height - s.margin[2] - end).max(0.);
            down = if s.vertical == Vertical::Center { free / 2. } else { free };
        }
        let mut numbers = DrawList::default();
        self.line_number_marks(&p.lines, &mut numbers.cmds);
        d.put(numbers, 0., down);
        d.put(p.body, 0., down);
        if !p.notes.is_empty() {
            let floor = self.text_place(&PageState { sec: p.sec, num: p.num, first_line: p.first_line, ..Default::default() }).1;
            let x = margin[3];
            // Those that do not fit at all begin at the top: their beginning is what is read.
            let mut y = (floor - p.notes_height).max(margin[0].min(floor));
            if self.doc.note_place == NotePlace::Beneath {
                y = y.min(p.bottom + down + self.note_gap());
            }
            let gap = (self.note_gap() / 2.).min(5.);
            let (x0, x1, thickness, color) = match self.doc.note_line {
                None => (x, x + 144f32.min(w), 0.5, 0),
                Some(l) => {
                    let (a, b) = l.sides();
                    (x + a * w, x + (1. - b) * w, l.thickness, l.color)
                }
            };
            if thickness > 0. && x1 > x0 {
                d.cmds.push(Command::Line { x0, y0: y - gap, x1, y1: y - gap, thickness, color, dash: Dash::Solid });
            }
            for n in p.notes {
                overlay.put(n.d, x, y);
                y += n.height;
            }
            d.put(overlay, 0., 0.);
        }
        let below = d.cmds.len();
        d.put(p.in_front, 0., 0.);
        d.cmds.shrink_to_fit();
        d.texts.shrink_to_fit();
        // One balloon per comment, in the order they appear.
        let mut seen = std::collections::HashSet::new();
        d.balloons.light_sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal));
        d.balloons.retain(|g| seen.insert(g.comment));
        // Without pages there is no room under the last line.
        let height = if self.doc.is_web() { web_height(p.bottom, &d) } else { s.height };
        Page { width: s.width, height, margin, commands: d.cmds, below, texts: d.texts, links: d.links, comments: d.comments, balloons: d.balloons, objects: d.objects, tables: d.tables, notes: p.refs, head, number: p.num.clamp(0, u32::MAX as i64) as u32, label: number(p.num, &s.page_num_format) }
    }

    /// Header or footer, with its height, of which there is `room` for so much. Most say the same in
    /// all the pages, and are laid out once.
    fn story(&mut self, z: &Arc<Vec<Block>>, sec: usize, (left, w): (f32, f32), footer: bool, room: f32, background: &mut DrawList) -> (DrawList, crowded::Tall) {
        let s = self.doc.shape(sec);
        let k = (Arc::as_ptr(z) as usize, sec, footer, left.to_bits(), w.to_bits(), room.to_bits());
        if let Some(x) = self.stories.iter().find(|x| x.0 == k).map(|x| x.1.clone()) {
            #[cfg(debug_assertions)]
            {
                let mut b = DrawList::default();
                let (d, h) = self.painted_area(z, s, (left, w), footer, room, &mut b);
                assert!(format!("{:?}", (&b, &d, h)) == format!("{:?}", (&x.0, &x.1, x.2)), "a header that is not the same in all the pages");
            }
            background.put(x.0.clone(), 0., 0.);
            return (x.1.clone(), x.2);
        }
        #[cfg(test)]
        STORIES.set(STORIES.get() + 1);
        let before = std::mem::take(&mut self.varies);
        let mut b = DrawList::default();
        let (d, h) = self.painted_area(z, s, (left, w), footer, room, &mut b);
        // Fields that show a heading of the page, and boxes whose text goes on in others, neither.
        if !self.varies && !self.doc.shows_headings && !self.doc.linked_boxes {
            if self.stories.len() >= MAX_STORIES {
                self.stories.remove(0);
            }
            self.stories.push((k, Arc::new((b.clone(), d.clone(), h))));
        }
        self.varies |= before;
        background.put(b, 0., 0.);
        (d, h)
    }
    /// Its floating objects are placed relative to the page, in `background`.
    fn painted_area(&mut self, z: &[Block], s: &Section, (left, w): (f32, f32), footer: bool, room: f32, background: &mut DrawList) -> (DrawList, crowded::Tall) {
        let (mut clean, mut floating) = apart(z);
        self.grow_all(&mut floating);
        let framed = if clean.iter().any(|b| matches!(b, Block::Paragraph(p) if p.prop.frame.is_some())) { self.frames_apart(&mut clean, w) } else { vec![] };
        let mut d = DrawList::default();
        let mut y = 0.;
        let mut starts = vec![];
        // Only what floats needs to know where each block begins.
        let blocks = if floating.is_empty() && framed.is_empty() { 0 } else { clean.len() };
        for i in 0..blocks {
            starts.push(y);
            if y <= s.height && !float_tables::floats(&clean[i]) {
                self.room = s.height - y;
                y += self.stack_up(&clean[i..i + 1], w).iter().map(|p| p.height).sum::<f32>();
            }
        }
        let mut yy = 0.;
        if z.iter().any(float_tables::floats) {
            self.paper = Some(self.paper_of(&clean, s, left, footer, w));
        }
        self.room = s.height;
        self.story = true;
        let pieces = self.stack_up(&clean, w);
        let mut tall = crowded::Tall::of(&pieces);
        for p in pieces {
            if yy + p.height > room + 0.01 {
                break;
            }
            d.put(p.d, 0., yy);
            yy += p.height;
        }
        tall.all = yy;
        let base = if footer { s.height - s.footer_dist - yy } else { s.header_dist };
        for (i, o, link, source) in floating {
            let Some(a) = &o.anchor else { continue };
            self.varies |= matches!(a.h.0, RelativeTo::Inside | RelativeTo::Outside);
            let m = Frame {
                page: [0., 0., s.width, s.height],
                margin: [left, s.margin[0], w, s.height - s.margin[0] - s.margin[2]],
                column: (left, w),
                paragraph: base + starts[i],
                odd: self.page_value.0 % 2 != 0,
            };
            let (x, y) = locate_on_paper(&o, a, &m);
            let mut q = linked(self.object(&o.drawing, o.width, o.height), &o, &link);
            let spills = std::mem::take(&mut self.spills);
            q.objects.push(crate::PageObject { of_story: true, ..floating_object(&o, self.turn_of(&o.drawing), spills, source) });
            background.put(q, x, y);
        }
        starts.push(y);
        for (i, f, q, fw, fh) in framed {
            let (x, y) = frames::in_margin(&f, (fw, fh), s, left, w, base + starts[i.min(starts.len() - 1)]);
            let y = if f.v.0 == RelativeTo::Text { raised(y, fh, s.height) } else { y };
            d.put(q, x - left, y - base);
        }
        (d, tall)
    }
}

/// Page borders, measured from the edge of the paper or from the text.
fn page_borders(o: &mut Vec<Command>, s: &Section, margin: [f32; 4], [header, footer]: [bool; 2]) {
    if s.borders.iter().all(Option::is_none) {
        return;
    }
    let e = |i: usize| s.borders[i].map_or(0., |b| b.space + b.thickness / 2.);
    let (x0, y0, x1, y1) = if s.text_borders {
        let top = if header { s.margin[0].min(s.header_dist) } else { s.margin[0] };
        let bottom = if footer { s.margin[2].min(s.footer_dist) } else { s.margin[2] };
        (margin[3] - e(3), top - e(0), s.width - margin[1] + e(1), s.height - bottom + e(2))
    } else {
        (e(3), e(0), s.width - e(1), s.height - e(2))
    };
    // Never off the paper.
    let (x0, y0, x1, y1) = (x0.max(0.), y0.max(0.), x1.min(s.width), y1.min(s.height));
    side(o, &s.borders[0], x0, y0, x1, y0);
    side(o, &s.borders[2], x0, y1, x1, y1);
    side(o, &s.borders[3], x0, y0, x0, y1);
    side(o, &s.borders[1], x1, y0, x1, y1);
}

/// The line between columns, as tall as the text of the columns after the first one.
fn column_lines(o: &mut Vec<Command>, s: &Section, left: f32, texts: &[crate::PageText]) {
    let bbox = |k: usize| s.column(k);
    // Halfway between the end of a column and the start of the next.
    let between = |k: usize| {
        let (a, b) = if s.rtl { (bbox(k), bbox(k - 1)) } else { (bbox(k - 1), bbox(k)) };
        left + (a.0 + a.1 + b.0) / 2.
    };
    let second = between(1);
    let (mut y0, mut y1) = (f32::MAX, f32::MIN);
    for t in texts.iter().filter(|t| (t.x >= second) != s.rtl && t.w > 0.) {
        y0 = y0.min(t.y);
        y1 = y1.max(t.y + t.h);
    }
    if y1 <= y0 {
        return;
    }
    for k in 1..s.columns {
        let x = between(k);
        o.push(Command::Line { x0: x, y0, x1: x, y1, thickness: 0.5, color: 0, dash: Dash::Solid });
    }
}

/// Text stretched across its box and turned about the centre (watermarks, WordArt).
fn label(o: &mut Vec<Command>, f: &mut render::Fonts, t: &Label, w: f32, h: f32) {
    if t.text.trim().is_empty() || w <= 0. || h <= 0. {
        return;
    }
    let face = f.find(&t.font, false, false);
    let shape = f.shape_text(&face, &t.text);
    if shape.width <= 0. {
        return;
    }
    let size = (w / shape.width).min(h).clamp(1., 1000.);
    // No transparency in text orders: the colour is mixed with the white paper.
    let a = t.opacity.clamp(0., 1.);
    let blend = |k: u32| ((((t.color >> k) & 0xFF) as f32) * a + 255. * (1. - a)).round() as u32;
    let color = (blend(16) << 16) | (blend(8) << 8) | blend(0);
    let (cx, cy) = (w / 2., h / 2.);
    let (dx, dy) = (-shape.width * size / 2., size * 0.35);
    let (sn, cs) = t.rotation.to_radians().sin_cos();
    let (x, y) = (cx + dx * cs + dy * sn, cy - dx * sn + dy * cs);
    o.push(Command::Text { x, y, size, color, shape, rotation: t.rotation });
}

trait Pipe: Sized {
    fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R {
        f(self)
    }
}
impl<T> Pipe for Vec<T> {}

/// The atoms from the first one of the page on are `moved` from where they were.
fn shift(moved: isize, i: &mut usize, k: &mut usize, ls: &mut [(Line, f32, usize)]) {
    if moved != 0 {
        ls.iter_mut().map(|l| &mut l.2).chain([i, k]).for_each(|n| *n = n.saturating_add_signed(moved));
    }
}
/// What a paragraph of a stack has above its first line and under the last one.
#[derive(Clone, Debug)]
struct Edges {
    before: f32,
    after: f32,
    borders: Ends,
}
impl Edges {
    fn of((before, after): (f32, f32), p: &Paragraph, ant: Option<&Paragraph>, next: Option<&Block>) -> Edges {
        let borders = visible_borders(p, ant, next);
        let room = border_room(p, &borders);
        Edges { before: before + room.0, after: after + room.1, borders }
    }
}
/// Space before and after `p`. Between two paragraphs only the larger of the two counts, as in
/// Word and LibreOffice, unless the document asks to add them (`add`).
fn spaces(p: &Paragraph, ant: Option<&Paragraph>, next: Option<&Block>, add: bool) -> (f32, f32) {
    let same = |q: &Paragraph| p.prop.contextual && q.prop.style == p.prop.style;
    let before = match ant {
        Some(q) if same(q) => 0.,
        Some(q) if !add && !(q.prop.contextual && q.prop.style == p.prop.style) => (p.prop.before - q.prop.after).max(0.),
        _ => p.prop.before,
    };
    // What is added to the lines goes under each one: the first one has it over it too, if the one before does not bring it.
    let added = |p: &Paragraph| if let LineRule::Added(v) = p.prop.line_spacing { v } else { 0. };
    let before = before + ant.map_or(0., |q| (added(p) - added(q)).max(0.));
    let after = match next {
        Some(Block::Paragraph(q)) if same(q) => 0.,
        _ => p.prop.after,
    };
    (before, after)
}

/// What a paragraph has of its box above and below: what is drawn there and its gap to the text.
#[derive(Clone, Copy, Debug)]
struct Ends {
    top: Option<Side>,
    bottom: Option<Side>,
    /// The box ends there, and does not go on in the next paragraph.
    first: bool,
    last: bool,
}
impl Ends {
    /// Of a piece of the paragraph, with its start and its end or not.
    fn cut(self, start: bool, end: bool) -> Ends {
        Ends { top: self.top.filter(|_| start), bottom: self.bottom.filter(|_| end), first: self.first && start, last: self.last && end }
    }
}
/// How far the shadow of a box falls.
const BOX_SHADOW: f32 = 3.;
const BOX_SHADOW_COLOR: u32 = 0x808080;

/// Consecutive paragraphs with the same borders form a single box, perhaps with a line between them.
fn visible_borders(p: &Paragraph, ant: Option<&Paragraph>, next: Option<&Block>) -> Ends {
    let pr = &p.prop;
    let same = |q: &Paragraph| q.prop.borders == pr.borders && q.prop.left == pr.left && q.prop.border_between == pr.border_between && q.prop.border_shadow == pr.border_shadow;
    let (first, last) = (!ant.is_some_and(same), !matches!(next, Some(Block::Paragraph(q)) if same(q)));
    // The line goes under the one above; the one below only leaves its gap.
    let gap = pr.border_between.map(|b| Side { thickness: 0., ..b });
    Ends { top: if first { pr.borders[0] } else { gap }, bottom: if last { pr.borders[2] } else { pr.border_between }, first, last }
}

/// Height the top and bottom borders of a paragraph add to it.
fn border_room(p: &Paragraph, e: &Ends) -> (f32, f32) {
    let of = |b: Option<Side>| b.map_or(0., |b| b.space + b.thickness);
    let shadow = if p.prop.border_shadow && e.last && e.bottom.is_some() { BOX_SHADOW } else { 0. };
    (of(e.top), of(e.bottom) + shadow)
}

/// `part` is how tall what is above and under this piece is, if it is not drawn all at once.
#[allow(clippy::too_many_arguments)]
fn decorations(p: &Paragraph, o: &mut Vec<Command>, x: f32, y: f32, w: f32, h: f32, ends: Ends, part: (f32, f32)) {
    let pr = &p.prop;
    if pr.background.is_none() && pr.border_between.is_none() && pr.borders.iter().all(Option::is_none) {
        return;
    }
    let e = |b: Option<Side>| b.map_or(0., |b| b.space);
    let (left, right) = if pr.rtl { (pr.right, pr.left + pr.first_line.min(0.)) } else { (pr.left + pr.first_line.min(0.), pr.right) };
    let (x0, x1) = (x + left - e(pr.borders[3]), x + w - right + e(pr.borders[1]));
    let (y0, y1) = (y - e(ends.top), y + h + e(ends.bottom));
    if pr.border_shadow {
        let s = BOX_SHADOW;
        let half = |b: &Option<Side>| b.map_or(0., |b| b.thickness / 2.);
        let (r, b) = (x1 + half(&pr.borders[1]), y1 + half(&ends.bottom));
        let below = ends.last && ends.bottom.is_some();
        if pr.borders[1].is_some() {
            let from = y0 + if ends.first { s } else { 0. };
            o.push(Command::Rect { x: r, y: from, w: s, h: (if below { b + s } else { y1 }) - from, color: BOX_SHADOW_COLOR });
        }
        if below {
            o.push(Command::Rect { x: x0 + s, y: b, w: (r - x0 - s).max(0.), h: s, color: BOX_SHADOW_COLOR });
        }
    }
    if let Some(color) = pr.background {
        o.push(match &pr.gradient {
            Some(g) => {
                let (above, below) = part;
                let up = if above > 0. { above + e(p.prop.borders[0]) } else { 0. };
                let down = if below > 0. { below + e(p.prop.borders[2]) } else { 0. };
                crate::art::shade(g, [x0, y0, x1 - x0, y1 - y0], up, up + y1 - y0 + down)
            }
            None => Command::Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0, color },
        });
    }
    let drawn = |b: Option<Side>| b.filter(|b| b.thickness > 0.);
    side(o, &drawn(ends.top), x0, y0, x1, y0);
    side(o, &drawn(ends.bottom), x0, y1, x1, y1);
    side(o, &pr.borders[1], x1, y0, x1, y1);
    side(o, &pr.borders[3], x0, y0, x0, y1);
}
