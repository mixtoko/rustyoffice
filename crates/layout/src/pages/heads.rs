//! Drawing again only the headers and footers. What is typed in one is on every page, but the text
//! of the pages stays where it is while the header takes no more of them than it did.
use super::*;

/// What a header or footer leaves for the text of the pages that have it.
#[derive(Clone)]
pub(crate) struct Room {
    sec: usize,
    footer: bool,
    /// Which of the three of its section it is.
    slot: usize,
    story: Arc<Vec<Block>>,
    /// Number of the page it was measured on, and whether it was the first of its section.
    page: (i64, bool),
    /// Where the text of the page begins, or how far from its lower edge it ends.
    edge: f32,
    boxes: Vec<Excluded>,
}
impl Room {
    fn is_of(&self, o: &Room) -> bool {
        (self.sec, self.footer, self.slot) == (o.sec, o.footer, o.slot)
    }
}
/// Adds the ones that were not known yet.
pub(crate) fn add_rooms(to: &mut Vec<Room>, new: Vec<Room>) {
    for r in new {
        if !to.iter().any(|x| x.is_of(&r)) {
            to.push(r);
        }
    }
}

/// How much of a page is its header and footer: the first of everything there is on it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Head {
    sec: u32,
    num: i64,
    first_line: bool,
    /// The last section with something on the page.
    until: u32,
    counts: [u32; 6],
}
/// The first and the last page, from 0, with something of each section, or on whose header it is.
pub(crate) type Ranges = Vec<(u32, u32)>;
/// Those of some pages, by the first and the last section of each one.
pub(super) fn ranges(n: usize, pages: impl Iterator<Item = (usize, usize)>) -> Ranges {
    let mut v = vec![(u32::MAX, 0); n];
    for (i, (first, last)) in pages.enumerate() {
        for r in v.iter_mut().take(last + 1).skip(first) {
            *r = (r.0.min(i as u32), i as u32);
        }
    }
    v
}
/// How many pages each section has.
pub(crate) fn counts(v: &[(u32, u32)]) -> Arc<[u32]> {
    v.iter().map(|r| if r.0 == u32::MAX { 1 } else { r.1 - r.0 + 1 }).collect()
}
/// The ranges of pages already closed.
pub(crate) fn ranges_of(n: usize, pages: &[Page]) -> Ranges {
    ranges(n, pages.iter().map(|p| p.head.sections()))
}
impl Head {
    pub(super) fn sections(&self) -> (usize, usize) {
        (self.sec as usize, self.until as usize)
    }
    /// The section of the page, and whether it is its first one and its number is even.
    pub fn place(&self) -> (usize, bool, bool) {
        (self.sec as usize, self.first_line, self.num % 2 == 0)
    }
}
impl Page {
    /// Where what is between its header and its footer begins and ends: its margins, or more if
    /// there is something of the text in them, footnotes and floating objects included.
    pub fn between_edges(&self) -> (f32, f32) {
        let [head_texts, _, _, objects, tables] = [1, 2, 3, 4, 5].map(|i| self.head.counts[i] as usize);
        let (mut top, mut bottom) = (self.margin[0].abs(), self.height - self.margin[2].abs());
        for t in self.texts.iter().take(head_texts) {
            let [_, y, _, h] = t.part(0., t.length());
            if y + h < self.height / 2. {
                top = top.max(y + h);
            } else if y > self.height / 2. {
                bottom = bottom.min(y);
            }
        }
        let texts = self.texts.iter().skip(head_texts).map(|t| t.part(0., t.length()));
        let objects = self.objects.iter().skip(objects).filter(|o| !o.of_story).map(|o| layout_box(o));
        for [_, y, _, h] in texts.chain(objects).chain(self.tables.iter().skip(tables).map(|t| t.bbox)) {
            top = top.min(y);
            bottom = bottom.max(y + h);
        }
        let top = top.clamp(0., self.height);
        (top, bottom.clamp(top, self.height))
    }
}
/// The box of an object as it is seen, turned.
fn layout_box(o: &crate::PageObject) -> [f32; 4] {
    let [x, y, w, h] = o.bbox;
    let ys = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)].map(|p| o.seen(p.0, p.1).1);
    let (a, b) = ys.iter().fold((f32::MAX, f32::MIN), |m, y| (m.0.min(*y), m.1.max(*y)));
    [x, a, w, b - a]
}
impl DrawList {
    fn counts(&self) -> [u32; 6] {
        [self.cmds.len(), self.texts.len(), self.links.len(), self.comments.len(), self.objects.len(), self.tables.len()].map(|n| n as u32)
    }
}
/// The first `n` of a list are now others.
fn swap_first<T>(v: &mut Vec<T>, n: u32, new: Vec<T>) {
    let n = (n as usize).min(v.len());
    if n == new.len() {
        v.iter_mut().zip(new).for_each(|(a, b)| *a = b);
    } else {
        v.splice(..n, new);
    }
}

impl Engine<'_> {
    pub(super) fn slot(&self, p: &PageState) -> usize {
        if self.doc.shape(p.sec).title_page && p.first_line {
            1
        } else if self.doc.even_and_odd_headers && p.num % 2 == 0 {
            2
        } else {
            0
        }
    }
    /// Remembers what the header or footer just measured leaves.
    pub(super) fn keep_room(&mut self, p: &PageState, footer: bool, story: &Arc<Vec<Block>>, h: f32) {
        let s = self.doc.shape(p.sec);
        let (margin, dist) = if footer { (s.margin[2], s.footer_dist) } else { (s.margin[0], s.header_dist) };
        let boxes = self.story_boxes.get(&(Arc::as_ptr(story) as usize, p.sec, footer)).cloned().unwrap_or_default();
        self.rooms.push(Room { sec: p.sec, footer, slot: self.slot(p), story: story.clone(), page: (p.num, p.first_line), edge: if h > 0. { margin.max(dist + h) } else { margin }, boxes });
    }
    /// The header and footer of a page, with what is behind them and the borders of the page.
    pub(super) fn head(&mut self, p: &PageState, provisional: bool) -> DrawList {
        let s = self.doc.shape(p.sec);
        self.page_num = number(p.num, &s.page_num_format);
        self.page_value = (p.num, p.sec);
        let margin = s.margins(self.doc.mirrored, p.num);
        let w = s.width - margin[1] - margin[3];
        let mut d = DrawList::default();
        if let Some(color) = self.doc.background.filter(|c| *c != 0xFFFFFF) {
            d.cmds.push(Command::Rect { x: 0., y: 0., w: s.width, h: s.height, color });
        }
        let (whole, tall) = self.both(p, provisional, (margin[3], w), [f32::INFINITY; 2]);
        // Those that leave no room for the text are cut.
        let (behind, texts) = crowded::rooms(s, tall).map_or(whole, |rooms| self.both(p, provisional, (margin[3], w), rooms).0);
        d.put(behind, 0., 0.);
        // Like Word and LibreOffice, the border goes round the header and the footer too, and over what
        // is behind the page.
        let areas = [false, true].map(|footer| self.area(footer, p).is_some_and(|z| !z.is_empty()));
        if s.borders_on_first.is_none_or(|on| on == p.first_line) {
            page_borders(&mut d.cmds, s, margin, areas);
        }
        d.put(texts, 0., 0.);
        d
    }
    /// The header and the footer of a page, as tall as there is room: what is behind them, their
    /// texts and their heights.
    fn both(&mut self, p: &PageState, provisional: bool, (left, w): (f32, f32), rooms: [f32; 2]) -> ((DrawList, DrawList), [crowded::Tall; 2]) {
        let s = self.doc.shape(p.sec);
        let (mut behind, mut texts, mut tall) = (DrawList::default(), DrawList::default(), [crowded::Tall::default(); 2]);
        for footer in [false, true] {
            let Some(z) = self.area(footer, p) else { continue };
            if provisional && z.is_empty() {
                continue;
            }
            let (layer, h) = self.story(&z, p.sec, (left, w), footer, rooms[footer as usize], &mut behind);
            texts.put(layer, left, if footer { s.height - s.footer_dist - h.all } else { s.header_dist });
            tall[footer as usize] = h;
        }
        ((behind, texts), tall)
    }
    /// The mark that says what of a page is of its head, just drawn.
    pub(super) fn head_mark(p: &PageState, d: &DrawList) -> Head {
        Head { sec: p.sec as u32, num: p.num, first_line: p.first_line, until: p.until as u32, counts: d.counts() }
    }

    /// After a change in the text of headers and footers: whether that of the pages stays where it
    /// is, and `redo_heads` is all there is to do.
    pub fn heads_stay(&mut self, c: &mut Checkpoints) -> bool {
        // What they show depends on the text of the pages.
        if self.doc.shows_headings || self.doc.linked_boxes || c.fresh == 0 {
            return false;
        }
        let mut rooms = c.rooms.clone();
        for i in 0..rooms.len() {
            let r = &rooms[i];
            let Some(s) = (r.sec < self.doc.sections.len()).then(|| self.doc.shape(r.sec)) else { return false };
            let Some(z) = (if r.footer { &s.footers } else { &s.headers })[r.slot].clone() else { return false };
            if Arc::ptr_eq(&z, &r.story) {
                continue;
            }
            let (old, footer) = (r.story.clone(), r.footer);
            let p = PageState { sec: r.sec, num: r.page.0, first_line: r.page.1, ..Default::default() };
            self.page_num = number(p.num, &s.page_num_format);
            self.page_value = (p.num, p.sec);
            // A comment has its place among those of the text.
            let w = s.width - s.margin[1] - s.margin[3];
            for z in [&old, &z] {
                let mut b = DrawList::default();
                let d = self.painted_area(z, s, (s.margin[3], w), footer, f32::INFINITY, &mut b).0;
                if !d.balloons.is_empty() || !b.balloons.is_empty() {
                    return false;
                }
            }
            // Its height may depend on how many pages it says there are, known or not.
            for total in [1, c.count.max(1)] {
                (self.total, self.sec, self.page_list) = (total, p.sec, vec![p.clone()]);
                self.sections = if total == 1 { Default::default() } else { c.sections.clone() };
                self.heights.clear();
                self.flows.clear();
                self.story_boxes.clear();
                self.rooms.clear();
                self.story_height(footer);
                let Some(new) = self.rooms.pop() else { return false };
                let r = &rooms[i];
                if new.edge.to_bits() != r.edge.to_bits() || new.boxes != r.boxes || new.slot != r.slot {
                    return false;
                }
            }
            rooms[i].story = z;
        }
        // One of the pages still to come may be among those that have changed.
        let known = |sec: usize, footer: bool, slot: usize| rooms.iter().any(|r| (r.sec, r.footer, r.slot) == (sec, footer, slot));
        let every = || (0..self.doc.sections.len()).map(|i| (i, self.doc.shape(i))).all(|(i, s)| [(false, &s.headers), (true, &s.footers)].into_iter().all(|(f, z)| (0..z.len()).all(|k| z[k].is_none() || known(i, f, k))));
        if c.stale().is_some() && !every() {
            return false;
        }
        c.rooms = rooms;
        true
    }
    /// Draws again the header and footer of these pages.
    pub fn redo_heads(&mut self, pages: &mut [Page], c: &mut Checkpoints) {
        self.total = c.count.max(1);
        self.sections = c.sections.clone();
        for g in pages {
            let Some(s) = ((g.head.sec as usize) < self.doc.sections.len()).then(|| self.doc.shape(g.head.sec as usize)) else { continue };
            // The pages after a change may still be those of another section.
            if (s.width, s.height) != (g.width, g.height) {
                continue;
            }
            let p = PageState { sec: g.head.sec as usize, num: g.head.num, first_line: g.head.first_line, until: g.head.until as usize, ..Default::default() };
            let d = self.head(&p, false);
            let (new, [cmds, texts, links, comments, objects, tables]) = (Self::head_mark(&p, &d), g.head.counts);
            g.below = (g.below + d.cmds.len()).saturating_sub(cmds as usize);
            swap_first(&mut g.commands, cmds, d.cmds);
            swap_first(&mut g.texts, texts, d.texts);
            swap_first(&mut g.links, links, d.links);
            swap_first(&mut g.comments, comments, d.comments);
            swap_first(&mut g.objects, objects, d.objects);
            swap_first(&mut g.tables, tables, d.tables);
            g.head = new;
        }
        c.shows_total |= self.shows_total;
    }
}
