//! Splits a Word document into pages. Measurements in points.
mod cells;
mod art;
pub use art::{alone, shade};
mod contour;
mod depth;
mod bidi_line;
mod formula;
mod hyphenation;
mod letters;
mod pages;
mod paragraph;
pub use letters::{around, faded, marks, words};
pub use paragraph::{letter_space, look_of, wave};
mod table;
mod turned;
pub use turned::turned_box;

use render::{Shape, Fonts, Command};
use document::Document;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum After {
    Nothing,
    Tab,
    Line,
    Paragraph,
}
/// Degrees clockwise, from 0 to 360 and in hundredths: a long document has hundreds of thousands
/// of texts, and with two bytes more in each they take a sixth more memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Angle(u16);
impl Angle {
    pub const NONE: Angle = Angle(0);
    pub fn new(degrees: f32) -> Angle {
        // What is not a number is no angle at all.
        Angle((degrees.rem_euclid(360.) * 100.).round() as u16 % 36000)
    }
    pub fn degrees(self) -> f32 {
        self.0 as f32 / 100.
    }
}
/// Placed text: used to search, select and copy.
#[derive(Clone, Debug)]
pub struct PageText {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub size: f32,
    pub shape: Arc<Shape>,
    pub following: After,
    pub source: SourcePos,
    /// Turned a quarter, clockwise (1) or anticlockwise (-1): it reads down or up its box.
    pub turn: i8,
    /// Degrees its box is turned besides over its own centre, clockwise: the text of a turned shape.
    pub angle: Angle,
}
/// `PageText::turn` of a text drawn as figures: its box is that of all of them, and not its own. Only
/// for what looks for where a text is seen to cover it.
pub const DRAWN: i8 = 2;
/// Location of the editable paragraph a text comes from.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SourcePos {
    /// Paragraph identifier, or zero if it is not edited.
    pub p: u32,
    /// Position in `Paragraph::logical`.
    pub begin: u32,
    /// Counts as a single character, whatever it shows.
    pub fixed: bool,
    /// It is a page or column break.
    pub brk: bool,
    /// It counts as this many characters more: the code of a field, in place of what it shows.
    pub more: u32,
    /// Language of the text, for spell checking (`document::lang`).
    pub lang: u16,
}
impl PageText {
    /// It is only where something that floats is anchored, or something deleted without letters: it takes no
    /// room, and the word that goes on after it is the same.
    pub fn floats(&self) -> bool {
        self.source.fixed && !self.source.brk && self.w == 0. && self.source.lang == document::lang::NO_PROOFING && self.shape.text.is_empty()
    }
    /// Position in the paragraph of each byte of what is shown.
    pub fn position(&self, byte: usize) -> u32 {
        self.source.begin + if self.source.fixed { if byte > 0 { 1 + self.source.more } else { 0 } } else { byte as u32 }
    }
    /// The byte of what is shown at a position of the paragraph it spans: `position` backwards.
    /// The end of what counts as one character goes after all it shows.
    pub fn byte_of(&self, i: u32) -> usize {
        match i.saturating_sub(self.source.begin) as usize {
            0 => 0,
            _ if self.source.fixed => self.shape.text.len().max(1),
            n => n,
        }
    }
    /// Last position it spans.
    pub fn until(&self) -> u32 {
        self.source.begin + if self.source.fixed { 1 + self.source.more } else { self.shape.text.len() as u32 }
    }
}
#[derive(Clone, Debug)]
pub struct PageLink {
    pub bbox: [f32; 4],
    /// Degrees it is turned over its centre, clockwise.
    pub turn: f32,
    /// In comments, their positions in `Document::comments` separated by spaces.
    pub target: Arc<str>,
}
/// Place on the page where a comment starts, to show it in the margin.
#[derive(Clone, Debug)]
pub struct Balloon {
    pub x: f32,
    pub y: f32,
    /// Of the line of text it is about; 0 for a comment that is at a point.
    pub h: f32,
    /// Position in `Document::comments`.
    pub comment: usize,
    pub data: Arc<document::Comment>,
}
/// Image, shape or chart placed on the page, to select it and change it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageObject {
    pub bbox: [f32; 4],
    /// Paragraph and position of the object in it.
    pub source: SourcePos,
    pub floating: bool,
    /// The degrees what is seen is turned over the centre of its box, clockwise.
    pub turn: f32,
    /// It floats in a header or a footer: it is for who is editing them.
    pub of_story: bool,
    /// Some of its text is past its lower edge.
    pub spills: bool,
}
impl PageObject {
    /// Where a point of its box is on the page.
    pub fn seen(&self, x: f32, y: f32) -> (f32, f32) {
        if self.turn == 0. { (x, y) } else { turned::over(self.bbox, self.turn, (x, y)) }
    }
    /// A point of the page as its box would have it if it were not turned.
    pub fn flat(&self, x: f32, y: f32) -> (f32, f32) {
        if self.turn == 0. { (x, y) } else { turned::over(self.bbox, -self.turn, (x, y)) }
    }
    /// Whether a point of the page is on it, turned as it is seen.
    pub fn holds(&self, x: f32, y: f32) -> bool {
        self.near(x, y, 0.)
    }
    /// Whether it is on it, or that near across what is thinner: a line may have no height. Beside something
    /// larger the cursor goes to the text.
    pub fn near(&self, x: f32, y: f32, tol: f32) -> bool {
        let [a, b, w, h] = self.bbox;
        let (x, y) = self.flat(x, y);
        let (px, py) = (x - a - w / 2., y - b - h / 2.);
        px.abs() <= (w / 2.).max(tol) && py.abs() <= (h / 2.).max(tol)
    }
}
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    /// Margins of its section: top, right, bottom, left.
    pub margin: [f32; 4],
    pub commands: Vec<Command>,
    /// How many of them go below the floating objects.
    pub below: usize,
    pub texts: Vec<PageText>,
    pub links: Vec<PageLink>,
    /// Commented text; the target is the comment.
    pub comments: Vec<PageLink>,
    /// Comments that start on the page, one per comment and in order.
    pub balloons: Vec<Balloon>,
    pub objects: Vec<PageObject>,
    pub tables: Vec<PageTable>,
    /// Notes referred to on the page (positions in `Document::notes`), when they are numbered by page.
    pub notes: Vec<usize>,
    /// The number the page has, which may not be its place in the document.
    pub number: u32,
    /// That number as its section writes it, such as `iv`.
    pub label: String,
    #[doc(hidden)]
    pub head: pages::heads::Head,
}
impl Page {
    pub fn text(&self) -> String {
        let mut s = String::new();
        for t in &self.texts {
            s.push_str(&t.shape.text);
            match t.following {
                After::Nothing => {}
                After::Tab => s.push('\t'),
                After::Line | After::Paragraph => s.push('\n'),
            }
        }
        s
    }
}

/// The pages of a document in order, laid out already or made when they are asked for: a long
/// one never needs all of them at once.
pub trait PageList {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Width and height, known without making the page.
    fn size(&self, i: usize) -> Option<(f32, f32)>;
    fn page(&self, i: usize) -> Option<std::borrow::Cow<'_, Page>>;
    /// All of them, if they are laid out already.
    fn ready(&self) -> Option<&[Page]> {
        None
    }
    /// Pages about to be asked for, in that order: they may be made meanwhile.
    fn go_ahead(&self, _order: Vec<usize>) {}
}
impl PageList for &[Page] {
    fn len(&self) -> usize {
        <[Page]>::len(self)
    }
    fn size(&self, i: usize) -> Option<(f32, f32)> {
        self.get(i).map(|p| (p.width, p.height))
    }
    fn page(&self, i: usize) -> Option<std::borrow::Cow<'_, Page>> {
        self.get(i).map(std::borrow::Cow::Borrowed)
    }
    fn ready(&self) -> Option<&[Page]> {
        Some(self)
    }
}
impl PageList for Vec<Page> {
    fn len(&self) -> usize {
        self.as_slice().len()
    }
    fn size(&self, i: usize) -> Option<(f32, f32)> {
        self.get(i).map(|p| (p.width, p.height))
    }
    fn page(&self, i: usize) -> Option<std::borrow::Cow<'_, Page>> {
        self.get(i).map(std::borrow::Cow::Borrowed)
    }
    fn ready(&self) -> Option<&[Page]> {
        Some(self)
    }
}

/// A table of the body on a page: its box, its column edges from the left of the box and its
/// first paragraph, to change the widths by dragging.
#[derive(Clone, Debug, PartialEq)]
pub struct PageTable {
    pub bbox: [f32; 4],
    /// Column edges, from the side of the first column.
    pub borders: Vec<f32>,
    pub p: u32,
    /// The first column is on the right.
    pub rtl: bool,
    pub cells: Vec<PageCell>,
}
/// A cell on a page: its box and which of its sides, top, right, bottom and left, no line is
/// drawn on. A side shared by two cells counts in one of them.
#[derive(Clone, Debug, PartialEq)]
pub struct PageCell {
    pub bbox: [f32; 4],
    pub bare: [bool; 4],
    /// How far from its left side its text begins, without the indents.
    pub inset: f32,
}
/// Content with coordinates relative to its corner.
#[derive(Clone, Debug, Default)]
pub(crate) struct DrawList {
    pub cmds: Vec<Command>,
    pub texts: Vec<PageText>,
    pub links: Vec<PageLink>,
    pub comments: Vec<PageLink>,
    pub balloons: Vec<Balloon>,
    pub objects: Vec<PageObject>,
    pub tables: Vec<PageTable>,
}

/// Colour of each author of changes, like LibreOffice's.
pub fn author_color(a: &str) -> u32 {
    const C: [u32; 9] = [0xC69200, 0x0646A2, 0x579D1C, 0x692B9D, 0xC5000B, 0x008080, 0x8C8400, 0x35556B, 0xD17600];
    let h = a.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    C[h as usize % C.len()]
}

/// Updates the text of the comments without laying out the pages again.
pub fn refresh_balloons(d: &Document, p: &mut [Page]) {
    for g in p.iter_mut().flat_map(|p| &mut p.balloons) {
        if let Some(c) = d.comments.get(g.comment) {
            if *g.data != *c {
                g.data = Arc::new(c.clone());
            }
        }
    }
}

pub use render::translate;

impl DrawList {
    pub fn put(&mut self, mut d: DrawList, dx: f32, dy: f32) {
        d.cmds.iter_mut().for_each(|o| translate(o, dx, dy));
        d.texts.iter_mut().for_each(|t| {
            t.x += dx;
            t.y += dy;
        });
        d.links.iter_mut().chain(&mut d.comments).for_each(|e| {
            e.bbox[0] += dx;
            e.bbox[1] += dy;
        });
        d.balloons.iter_mut().for_each(|g| {
            g.x += dx;
            g.y += dy;
        });
        self.balloons.append(&mut d.balloons);
        d.objects.iter_mut().for_each(|o| {
            o.bbox[0] += dx;
            o.bbox[1] += dy;
        });
        self.objects.append(&mut d.objects);
        for mut t in d.tables {
            t.bbox[0] += dx;
            t.bbox[1] += dy;
            t.cells.iter_mut().for_each(|c| {
                c.bbox[0] += dx;
                c.bbox[1] += dy;
            });
            // The rows of one table, one after another, make one box.
            match self.tables.last_mut() {
                Some(u) if u.p == t.p && (u.bbox[1] + u.bbox[3] - t.bbox[1]).abs() < 0.5 && u.borders == t.borders => {
                    u.bbox[3] += t.bbox[3];
                    u.cells.append(&mut t.cells);
                }
                _ => self.tables.push(t),
            }
        }
        self.cmds.append(&mut d.cmds);
        self.texts.append(&mut d.texts);
        self.links.append(&mut d.links);
        self.comments.append(&mut d.comments);
    }
}

/// Raises only the letters that take the same space in upper case, so positions do not move.
pub(crate) fn caps(s: &str) -> String {
    s.chars()
        .map(|c| {
            let mut m = c.to_uppercase();
            m.next().filter(|x| m.next().is_none() && x.len_utf8() == c.len_utf8()).unwrap_or(c)
        })
        .collect()
}

pub fn layout(d: &Document, f: &mut Fonts) -> Vec<Page> {
    layout_with(d, f, &mut |_| {})
}

/// `advance` receives the first pages as soon as they are ready, without headers, to show something early.
pub fn layout_with(d: &Document, f: &mut Fonts, advance: &mut dyn FnMut(Vec<Page>)) -> Vec<Page> {
    settle(d, f, false, advance, None).0
}

/// Places from which layout can resume without starting from the beginning.
#[derive(Default)]
pub struct Checkpoints {
    points: Vec<pages::Checkpoint>,
    /// The first ones, up to which the pages are laid out. The others belong to pages from before
    /// some change.
    fresh: usize,
    /// Pages that are right: the later ones are from before some change.
    valid: usize,
    /// The furthest block changed since all of them were right.
    touched: Option<(usize, usize)>,
    /// Marks of the notes, if they are numbered by page.
    marks: Option<Vec<String>>,
    /// Pages of the last whole layout, and whether they say how many there are.
    count: usize,
    shows_total: bool,
    /// The same of each section, and the pages where each one is now.
    sections: Arc<[u32]>,
    shows_sections: bool,
    ranges: pages::heads::Ranges,
    /// The last change did not reach the pages that are not right, nor what `pending` gave for them.
    apart: bool,
    cells: Option<cells::Cells>,
    /// Those of the pages laid out apart, which are nearly all.
    far: Arc<std::sync::Mutex<cells::Cells>>,
    /// What the headers and footers of the pages laid out leave for the text.
    rooms: Vec<pages::heads::Room>,
}
impl Checkpoints {
    /// The cells of the tables that change are kept laid out, for the next change. Only if what is
    /// changed says so, as `document::Editor` does: see `document::TextStamp`.
    pub fn keep_cells(&mut self) {
        self.cells.get_or_insert_default();
    }
    /// What is being made with the `Pending` from before the last change is still good, unless it
    /// ends up being the whole document.
    pub fn apart(&self) -> bool {
        self.apart
    }
    /// The first page that is still the one from before a change, if there is one.
    pub fn stale(&self) -> Option<usize> {
        (self.valid != usize::MAX).then_some(self.valid)
    }
    /// The document has changed in a way that nothing laid out can be trusted: what there is only
    /// serves for `preview`.
    pub fn distrust(&mut self) {
        (self.fresh, self.valid) = (0, 0);
    }
    /// The text after a block (section and block) is not what was laid out, though its blocks are the
    /// same: the notes in it have other numbers. What is there only serves for `preview`.
    pub fn renumbered(&mut self, at: (usize, usize)) {
        let n = self.points[..self.fresh].iter().take_while(|h| h.until(at)).count();
        if let Some(h) = self.points[..self.fresh].get(n) {
            self.valid = self.valid.min(h.page_list - 1);
        }
        self.valid = self.valid.min(self.count);
        self.fresh = n;
        self.touched = Some((usize::MAX, 0));
    }
    /// What another thread needs to lay out the pages that are not right.
    pub fn pending(&self) -> Pending {
        Pending { far: self.cells.as_ref().map(|_| self.far.clone()), from: self.fresh.checked_sub(1).map(|i| self.points[i].clone()), marks: self.marks.clone(), known: pages::Counted { count: self.count, shows_total: self.shows_total, sections: self.sections.clone(), shows_sections: self.shows_sections, ranges: self.ranges.clone() } }
    }
    /// Puts in its place what `Pending::layout` made. Nothing that matters can have changed since.
    pub fn complete(&mut self, pages: &mut Vec<Page>, r: Rest) {
        let Rest { from, pages: new, points: h } = r;
        let at = from.and_then(|n| self.points[..self.fresh].iter().position(|h| h.page_list == n).zip(Some(n)));
        let Some((i, n)) = at else {
            let far = std::mem::take(&mut self.far);
            (*pages, *self) = (new, h);
            self.far = far;
            return;
        };
        pages.truncate(n - 1);
        pages.extend(new);
        let mut h = h;
        h.points.iter_mut().for_each(|h| h.follows(&self.points[i]));
        self.points.truncate(i);
        self.points.extend(h.points);
        pages::heads::add_rooms(&mut self.rooms, h.rooms);
        (self.fresh, self.valid, self.touched, self.count, self.shows_total) = (self.points.len(), usize::MAX, None, pages.len(), h.shows_total);
        (self.ranges, self.shows_sections) = (pages::heads::ranges_of(self.ranges.len(), pages), h.shows_sections);
        self.sections = pages::heads::counts(&self.ranges);
    }
}
/// The part of a document that is still to be laid out.
pub struct Pending {
    far: Option<Arc<std::sync::Mutex<cells::Cells>>>,
    from: Option<pages::Checkpoint>,
    marks: Option<Vec<String>>,
    known: pages::Counted,
}
/// Pages for `Checkpoints::complete`.
pub struct Rest {
    /// The number of the first one; without it they are all of them.
    from: Option<usize>,
    pages: Vec<Page>,
    points: Checkpoints,
}
impl Rest {
    /// They are all the pages.
    pub fn whole(&self) -> bool {
        self.from.is_none()
    }
}
impl Pending {
    /// Nothing if `stop` was set meanwhile.
    pub fn layout(self, d: &Document, f: &mut Fonts, stop: &AtomicBool) -> Option<Rest> {
        if let Some(h) = self.from.filter(|_| !d.notes_by_page() || self.marks.as_ref().is_some_and(|m| m.len() == d.notes.len())) {
            let n = h.page_list;
            let mut f = f.of_document(d.fonts.as_ref());
            let mut m = pages::Engine::new(d, &mut f, None);
            (m.marks, m.stop) = (self.marks, Some(stop));
            // If another one has them, without them.
            let mut kept = self.far.as_ref().and_then(|x| x.try_lock().ok());
            m.cells = kept.as_mut().map(|x| std::mem::take(&mut **x));
            let (done, cells) = m.rest(h, &self.known);
            if let (Some(k), Some(x)) = (&mut kept, cells) {
                **k = x;
            }
            if let Some(l) = done {
                return Some(Rest { from: Some(n), pages: l.pages, points: Checkpoints { points: l.points, shows_total: l.shows_total, shows_sections: l.shows_sections, rooms: l.rooms, ..Default::default() } });
            }
        }
        let (pages, points) = settle(d, f, true, &mut |_| {}, Some(stop));
        (!stop.load(Relaxed)).then_some(Rest { from: None, pages, points })
    }
}
/// How far `relayout_upto` got.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relaid {
    /// All the pages are right.
    Whole,
    /// Only those before `Checkpoints::stale`.
    Cut,
    /// Everything has to be laid out again; the pages stay as they were.
    No,
}

/// Like `layout`, but prepares what `relayout` needs.
pub fn layout_editable(d: &Document, f: &mut Fonts) -> (Vec<Page>, Checkpoints) {
    settle(d, f, true, &mut |_| {}, None)
}
/// Like `layout_editable`, only for the first `n` pages: the others stay as they were laid out
/// without preparing anything, and `Checkpoints::pending` gives them. Nothing if it cannot be done.
pub fn layout_first(d: &Document, f: &mut Fonts, n: usize, pages: &mut [Page]) -> Option<Checkpoints> {
    let count = pages.len();
    if d.notes_by_page() || n >= count {
        return None;
    }
    let mut f = f.of_document(d.fonts.as_ref());
    let ranges = pages::heads::ranges_of(d.sections.len(), pages);
    let sections = pages::heads::counts(&ranges);
    let l = pages::Engine::new(d, &mut f, None).first(n, count, sections.clone())?;
    let valid = l.pages.len();
    if valid == 0 || l.points.is_empty() {
        return None;
    }
    pages.iter_mut().zip(l.pages).for_each(|(p, x)| *p = x);
    Some(Checkpoints { fresh: l.points.len(), points: l.points, valid, count, shows_total: l.shows_total, sections, shows_sections: l.shows_sections, ranges, rooms: l.rooms, ..Default::default() })
}
/// The most times a document is laid out for its notes numbered by page to settle: a longer mark
/// may move a line, and with it a note, to another page.
const ROUNDS: usize = 4;
fn settle(d: &Document, f: &mut Fonts, editable: bool, advance: &mut dyn FnMut(Vec<Page>), stop: Option<&AtomicBool>) -> (Vec<Page>, Checkpoints) {
    let mut f = f.of_document(d.fonts.as_ref());
    // The first guess is that each page has one.
    let first = |_: &document::Note| document::number(d.note_rules[0].start, &d.note_rules[0].format);
    let mut marks: Option<Vec<String>> = d.notes_by_page().then(|| d.notes.iter().map(first).collect());
    // How many pages there are, as the text says: those of the last time, of each section too.
    let mut told: Option<(usize, Arc<[u32]>)> = None;
    let mut round = 0;
    loop {
        let mut m = pages::Engine::new(d, &mut f, told.as_ref().map(|t| t.0));
        m.sections = told.as_ref().map(|t| t.1.clone()).unwrap_or_default();
        // Only on the screen while it is edited.
        m.straight = if editable { d.straight } else { 0 };
        m.marks = marks.clone();
        m.stop = stop;
        if editable {
            m.checkpoints = Some(vec![]);
        }
        let mut l = if round == 0 { m.all_with(advance) } else { m.all_with(&mut |_| {}) };
        round += 1;
        let next = marks.as_ref().map(|_| d.marks_by_page(l.pages.iter().map(|p| &p.notes[..])));
        let ranges = pages::heads::ranges_of(d.sections.len(), &l.pages);
        let now = (l.pages.len(), pages::heads::counts(&ranges));
        // Another number may be wider and move a line to another page, and back the next time.
        let true_now = !l.uses_total || told.as_ref().is_some_and(|t| t.0 == now.0 && (!l.shows_sections || t.1 == now.1));
        if next == marks && true_now || round >= ROUNDS || stop.is_some_and(|s| s.load(Relaxed)) {
            // The text says another number of pages: it cannot be continued.
            if !true_now {
                l.points.clear();
            }
            return (l.pages, Checkpoints { fresh: l.points.len(), points: l.points, valid: usize::MAX, marks, count: now.0, shows_total: l.shows_total, sections: now.1, shows_sections: l.shows_sections, ranges, rooms: l.rooms, ..Default::default() });
        }
        if l.uses_total {
            told = Some(now);
        }
        marks = next;
    }
}
/// How many pages each section has, as `SECTIONPAGES` says: those with something of it, although
/// they begin or end with another.
pub fn section_pages(d: &Document, pages: &[Page]) -> Vec<u32> {
    pages::heads::counts(&pages::heads::ranges_of(d.sections.len(), pages)).to_vec()
}
/// Updates the pages after changing a single body paragraph. If everything has to be laid out
/// again it returns `false`, and the pages stay as they were.
pub fn relayout(d: &Document, f: &mut Fonts, sec: usize, block: usize, p: &mut Vec<Page>, h: &mut Checkpoints) -> bool {
    relayout_upto(d, f, (sec, block), 0, None, p, h) == Relaid::Whole
}
/// Like `relayout`, after the paragraph at `block` was cut in two (Enter).
pub fn relayout_split(d: &Document, f: &mut Fonts, sec: usize, block: usize, p: &mut Vec<Page>, h: &mut Checkpoints) -> bool {
    relayout_upto(d, f, (sec, block), 1, None, p, h) == Relaid::Whole
}
/// Like `relayout`, after the paragraph after `block` was joined to it (Backspace).
pub fn relayout_join(d: &Document, f: &mut Fonts, sec: usize, block: usize, p: &mut Vec<Page>, h: &mut Checkpoints) -> bool {
    relayout_upto(d, f, (sec, block), -1, None, p, h) == Relaid::Whole
}
/// Updates the pages after a change in the block at `at` (section and block; the notes that go at the
/// end are one more section, with all their blocks in a row): only that one, cut
/// in two (`blocks` 1) or joined to the next (-1). With `more`, at most that many pages are laid
/// out after the one where the change ends, so that it takes the same however long the document
/// is; the rest are done with `Checkpoints::pending` or by the next changes.
pub fn relayout_upto(d: &Document, f: &mut Fonts, at: (usize, usize), blocks: isize, more: Option<usize>, p: &mut Vec<Page>, h: &mut Checkpoints) -> Relaid {
    let (sec, mut block) = at;
    h.apart = false;
    if blocks < 0 {
        // The milestone of a page that began with the paragraph that is gone is of no use.
        h.fresh -= h.points[..h.fresh].iter().filter(|x| x.at(sec, block + 1)).count();
        h.points.retain(|x| !x.at(sec, block + 1));
    }
    if blocks != 0 {
        // The blocks after it moved one place, so the milestones after it are moved too before
        // looking for one that did not change.
        h.points.iter_mut().for_each(|x| x.translate(sec, block, blocks));
        if let Some(t) = h.touched.as_mut().filter(|t| t.0 == sec && t.1 > block) {
            t.1 = t.1.saturating_add_signed(blocks);
        }
    }
    block += (blocks > 0) as usize;
    if d.notes_by_page() && h.marks.as_ref().is_none_or(|m| m.len() != d.notes.len()) {
        return Relaid::No;
    }
    // The text of a box that goes on in another, which may be on any page.
    if sec >= d.sections.len() && d.linked_boxes || pages::linked::reaches_out(d, sec, block.saturating_sub((blocks > 0) as usize), block + 1) {
        return Relaid::No;
    }
    let mut f = f.of_document(d.fonts.as_ref());
    let mut m = pages::Engine::new(d, &mut f, None);
    m.marks = h.marks.clone();
    let r = m.relayout(sec, block, more, p, h);
    h.apart &= blocks == 0;
    r
}

/// After a change of what is written in headers and footers: whether the text of the pages stays
/// where it was. Then only [`redo_heads`] is left, for all the pages.
pub fn heads_stay(d: &Document, f: &mut Fonts, h: &mut Checkpoints) -> bool {
    let mut f = f.of_document(d.fonts.as_ref());
    pages::Engine::new(d, &mut f, None).heads_stay(h)
}
/// Draws again only the header and the footer of some pages.
pub fn redo_heads(d: &Document, f: &mut Fonts, pages: &mut [Page], h: &mut Checkpoints) {
    let mut f = f.of_document(d.fonts.as_ref());
    pages::Engine::new(d, &mut f, None).redo_heads(pages, h);
}

/// The pages from `from` (at most `n`) laid out at once from the closest milestone, as an
/// approximation while the whole document is laid out again in another thread.
pub fn preview(d: &Document, f: &mut Fonts, from: usize, n: usize, h: &Checkpoints) -> Option<(usize, Vec<Page>)> {
    let mut f = f.of_document(d.fonts.as_ref());
    let mut m = pages::Engine::new(d, &mut f, None);
    (m.marks, m.total, m.sections) = (h.marks.clone(), h.count.max(1), h.sections.clone());
    m.preview(from, n, &h.points)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_comments;
#[cfg(test)]
mod tests_float_tables;
#[cfg(test)]
mod tests_relayout;
#[cfg(test)]
mod tests_many_notes;
#[cfg(test)]
mod tests_page_fields;
#[cfg(test)]
mod layout_object_tests;
#[cfg(test)]
mod tests_letters;
#[cfg(test)]
mod tests_typography;
#[cfg(test)]
mod tests_tools;
#[cfg(test)]
mod tests_contour;
#[cfg(test)]
mod tests_fidelity;
#[cfg(test)]
mod tests_fonts;
#[cfg(test)]
mod tests_notes;
#[cfg(test)]
mod tests_rtl;
#[cfg(test)]
mod tests_linked;
#[cfg(test)]
mod tests_turned;
#[cfg(test)]
mod tests_effects;
#[cfg(test)]
mod tests_on_paper;
