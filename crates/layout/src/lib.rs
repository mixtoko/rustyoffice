//! Splits a Word document into pages. Measurements in points.
mod art;
mod depth;
mod bidi_line;
mod formula;
mod hyphenation;
mod pages;
mod paragraph;
pub use paragraph::{letter_space, wave};
mod table;
mod turned;

use render::{Shape, Fonts, Command};
use document::Document;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum After {
    Nothing,
    Tab,
    Line,
    Paragraph,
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
}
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
    /// Language of the text, for spell checking (`document::lang`).
    pub lang: u16,
}
impl PageText {
    /// Position in the paragraph of each byte of what is shown.
    pub fn position(&self, byte: usize) -> u32 {
        self.source.begin + if self.source.fixed { (byte > 0) as u32 } else { byte as u32 }
    }
    /// Last position it spans.
    pub fn until(&self) -> u32 {
        self.source.begin + if self.source.fixed { 1 } else { self.shape.text.len() as u32 }
    }
}
#[derive(Clone, Debug)]
pub struct PageLink {
    pub bbox: [f32; 4],
    /// In comments, their positions in `Document::comments` separated by spaces.
    pub target: Arc<str>,
}
/// Place on the page where a comment starts, to show it in the margin.
#[derive(Clone, Debug)]
pub struct Balloon {
    pub x: f32,
    pub y: f32,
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
            // The rows of one table, one after another, make one box.
            match self.tables.last_mut() {
                Some(u) if u.p == t.p && (u.bbox[1] + u.bbox[3] - t.bbox[1]).abs() < 0.5 && u.borders == t.borders => u.bbox[3] += t.bbox[3],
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
    settle(d, f, false, advance).0
}

/// Places from which layout can resume without starting from the beginning.
#[derive(Default)]
pub struct Checkpoints {
    points: Vec<pages::Checkpoint>,
    /// Marks of the notes, if they are numbered by page.
    marks: Option<Vec<String>>,
}

/// Like `layout`, but prepares what `relayout` needs.
pub fn layout_editable(d: &Document, f: &mut Fonts) -> (Vec<Page>, Checkpoints) {
    settle(d, f, true, &mut |_| {})
}
/// The most times a document is laid out for its notes numbered by page to settle: a longer mark
/// may move a line, and with it a note, to another page.
const ROUNDS: usize = 4;
fn settle(d: &Document, f: &mut Fonts, editable: bool, advance: &mut dyn FnMut(Vec<Page>)) -> (Vec<Page>, Checkpoints) {
    // The first guess is that each page has one.
    let first = |_: &document::Note| document::number(d.note_rules[0].start, &d.note_rules[0].format);
    let mut marks: Option<Vec<String>> = d.notes_by_page().then(|| d.notes.iter().map(first).collect());
    let mut total = None;
    let mut round = 0;
    loop {
        let mut m = pages::Engine::new(d, f, total);
        m.marks = marks.clone();
        if editable && total.is_none() {
            m.checkpoints = Some(vec![]);
        }
        let (p, uses_total, points) = if round == 0 { m.all_with(advance) } else { m.all_with(&mut |_| {}) };
        round += 1;
        let next = marks.as_ref().map(|_| d.marks_by_page(p.iter().map(|p| &p.notes[..])));
        let settled = next == marks || round >= ROUNDS;
        if settled && (!uses_total || total.is_some()) {
            return (p, Checkpoints { points, marks });
        }
        if uses_total {
            total = Some(p.len());
        }
        marks = next;
    }
}
/// Updates the pages after changing a single body paragraph. If everything has to be laid out
/// again it returns `false`, and the pages stay as they were.
pub fn relayout(d: &Document, f: &mut Fonts, sec: usize, block: usize, p: &mut [Page], h: &mut Checkpoints) -> bool {
    resume(d, f, sec, block, p, h)
}

fn resume(d: &Document, f: &mut Fonts, sec: usize, block: usize, p: &mut [Page], h: &mut Checkpoints) -> bool {
    if d.notes_by_page() && h.marks.as_ref().is_none_or(|m| m.len() != d.notes.len()) {
        return false;
    }
    let mut m = pages::Engine::new(d, f, None);
    m.marks = h.marks.clone();
    m.relayout(sec, block, p, &mut h.points)
}

/// Like `relayout`, after the paragraph at `block` was cut in two (Enter): the blocks after it
/// moved one place, so the milestones after it are moved too before looking for one that
/// did not change.
pub fn relayout_split(d: &Document, f: &mut Fonts, sec: usize, block: usize, p: &mut [Page], h: &mut Checkpoints) -> bool {
    for x in &mut h.points {
        x.translate(sec, block, 1);
    }
    resume(d, f, sec, block + 1, p, h)
}

/// Like `relayout`, after the paragraph after `block` was joined to it (Backspace).
pub fn relayout_join(d: &Document, f: &mut Fonts, sec: usize, block: usize, p: &mut [Page], h: &mut Checkpoints) -> bool {
    // The milestone of a page that began with the paragraph that is gone is of no use.
    h.points.retain(|x| !x.at(sec, block + 1));
    for x in &mut h.points {
        x.translate(sec, block, -1);
    }
    resume(d, f, sec, block, p, h)
}

/// The pages from `from` (at most `n`) laid out at once from the closest milestone, as an
/// approximation while the whole document is laid out again in another thread.
pub fn preview(d: &Document, f: &mut Fonts, from: usize, n: usize, h: &Checkpoints) -> Option<(usize, Vec<Page>)> {
    let mut m = pages::Engine::new(d, f, None);
    m.marks = h.marks.clone();
    m.preview(from, n, &h.points)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod layout_object_tests;
#[cfg(test)]
mod tests_typography;
#[cfg(test)]
mod tests_tools;
#[cfg(test)]
mod tests_fidelity;
#[cfg(test)]
mod tests_notes;
#[cfg(test)]
mod tests_rtl;
