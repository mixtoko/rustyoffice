//! What the styles panel, the navigator and the floating objects need from the open document,
//! and the whole layout in another thread after a change that touches everything (a style).
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc};

/// Documents shorter than this are laid out again at once: it takes less than a frame.
pub(super) const BACKGROUND_LAYOUT_FROM: usize = 40;
/// Changes kept for the navigator; with more, it is rebuilt.
const MAX_CHANGES: usize = 64;
/// Pages whose header and footer are drawn again between two events.
const HEADS_AT_ONCE: usize = if cfg!(test) { 10 } else { 250 };

/// Layout being made in another thread, and changes not yet seen by the navigator.
#[derive(Default)]
pub(super) struct Background {
    pub(super) job: Option<Job>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    changes: Vec<(usize, usize)>,
    /// The navigator has to be built again.
    all: bool,
    /// The navigator has seen this editor.
    seen: bool,
    review: Feed,
    /// The pages from this one on still have the header and footer from before the last change,
    /// but for those that were seen.
    pub(super) heads: Option<usize>,
}
/// What the list of changes has not seen yet: blocks as they are numbered now.
#[derive(Default)]
struct Feed {
    /// Somebody looks at it, and everything there was then is known.
    on: bool,
    blocks: Vec<(usize, usize)>,
}
impl Feed {
    fn change(&mut self, c: Change) {
        if !self.on {
            return;
        }
        let (s, b) = match c {
            Change::Nothing | Change::Comments => return,
            Change::All | Change::Story => return *self = Feed::default(),
            Change::Paragraph(s, b) | Change::Block(s, b) | Change::Notes(s, b) | Change::End { at: (s, b), .. } => (s, b),
            Change::Split(s, b) => {
                self.blocks.iter_mut().filter(|x| x.0 == s && x.1 > b).for_each(|x| x.1 += 1);
                self.add(s, b + 1);
                (s, b)
            }
            Change::Join(s, b) => {
                self.blocks.retain(|x| *x != (s, b + 1));
                self.blocks.iter_mut().filter(|x| x.0 == s && x.1 > b).for_each(|x| x.1 -= 1);
                (s, b)
            }
        };
        self.add(s, b);
        if self.blocks.len() > MAX_CHANGES {
            *self = Feed::default();
        }
    }
    fn add(&mut self, s: usize, b: usize) {
        if !self.blocks.contains(&(s, b)) {
            self.blocks.push((s, b));
        }
    }
}
pub(super) struct Job {
    rx: mpsc::Receiver<layout::Rest>,
    /// Set when nobody wants it any more, so that it does not go on to the end.
    stop: Arc<AtomicBool>,
    /// Something changed since, outside the pages it was asked for.
    amended: bool,
    /// The headers and footers changed since: its pages have the ones from before.
    heads: bool,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}
impl Background {
    pub(super) fn change(&mut self, c: Change) {
        self.review.change(c);
        match c {
            Change::Nothing => {}
            Change::Paragraph(s, b) | Change::Block(s, b) if self.changes.len() < MAX_CHANGES => {
                if !self.changes.contains(&(s, b)) {
                    self.changes.push((s, b))
                }
            }
            _ => self.all = true,
        }
    }
}

/// Changes since the navigator last looked.
pub enum NavChanges {
    Nothing,
    All,
    Blocks(Vec<(usize, usize)>),
}

/// An object as it is on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectView {
    /// `w:drawing` element.
    pub id: u32,
    pub position: TextPos,
    pub floating: bool,
    pub page_idx: usize,
    /// Box on the page, in points.
    pub bbox: [f32; 4],
    /// The degrees it is turned over the centre of its box, clockwise.
    pub turn: f32,
}

impl WordView {
    pub fn with_editor<T>(&self, f: impl FnOnce(&Editor) -> T) -> Option<T> {
        self.editing.as_ref().map(|e| f(&e.ed))
    }
    pub fn with_editor_mut<T>(&mut self, f: impl FnOnce(&mut Editor) -> T) -> Option<T> {
        self.editing.as_mut().map(|e| f(&mut e.ed))
    }
    pub fn cursor_pos(&self) -> Option<TextPos> {
        self.selection().ok().map(|s| s.1)
    }
    /// Puts the cursor there, with the line near the top of the window.
    pub fn go_to(&mut self, s: TextPos) {
        self.cursor_moved();
        self.sel = self.pos_of(s).map(|p| (p, p));
        let Some((_, b)) = self.sel else { return };
        let Some(t) = self.pages.get(b.page_idx).and_then(|g| g.texts.get(b.txt)) else { return };
        let y = self.top(b.page_idx) + (t.y * self.k()) as f64;
        self.scroll_to(true, y - self.area[3] as f64 * 0.2);
    }
    /// Changes the navigator has not seen yet.
    pub fn nav_changes(&mut self) -> NavChanges {
        let Some(e) = &mut self.editing else { return NavChanges::Nothing };
        let f = &mut e.background;
        let r = if f.all || !f.seen {
            NavChanges::All
        } else if f.changes.is_empty() {
            NavChanges::Nothing
        } else {
            NavChanges::Blocks(std::mem::take(&mut f.changes))
        };
        (f.all, f.seen) = (false, true);
        f.changes.clear();
        r
    }

    /// Blocks changed since the list of changes last looked. `None`: everything.
    pub fn review_news(&mut self) -> Option<Vec<(usize, usize)>> {
        let f = &mut self.editing.as_mut()?.background.review;
        let known = std::mem::replace(&mut f.on, true);
        let v = std::mem::take(&mut f.blocks);
        known.then_some(v)
    }
    /// Next time the list is told that everything changed.
    pub fn review_again(&mut self) {
        if let Some(e) = &mut self.editing {
            e.background.review = Feed::default();
        }
    }

    // ---------- Objects ----------

    pub(in crate::word_view) fn seen(&self, page_idx: usize, o: &layout::PageObject) -> Option<ObjectView> {
        let e = self.editing.as_ref()?;
        let position = TextPos { p: o.source.p, i: o.source.begin };
        let id = e.ed.object_at(position)?;
        Some(ObjectView { id, position, floating: o.floating, page_idx, bbox: o.bbox, turn: o.turn })
    }
    /// Object under a point of the window; the ones in front first, and those struck out last: they
    /// may be where the one that took their place is.
    pub fn object_at_point(&self, x: f32, y: f32) -> Option<ObjectView> {
        self.object_below(x, y, None, false)
    }
    /// The same under the object `top`. One behind the text is not taken where there is text, unless
    /// `through` it.
    pub fn object_below(&self, x: f32, y: f32, top: Option<u32>, through: bool) -> Option<ObjectView> {
        let (page_idx, px, py) = self.in_page(x, y)?;
        let g = self.pages.get(page_idx)?;
        let text = !through && g.texts.iter().any(|t| t.source.p != 0 && t.holds(px, py));
        let behind = |o: &ObjectView| self.with_editor(|e| e.object_info(o.id)).flatten().is_some_and(|i| i.wrapper == document::edit::Wrapper::Behind);
        let mut all: Vec<ObjectView> = g.objects.iter().rev().filter(|o| self.reachable(o) && o.near(px, py, 3. / self.k().max(0.01))).filter_map(|o| self.seen(page_idx, o)).filter(|o| !text || !behind(o)).collect();
        if let Some(k) = top.and_then(|t| all.iter().position(|o| o.id == t)) {
            all.drain(..=k);
        }
        let struck = |o: &&ObjectView| self.with_editor(|e| e.drawing_is_struck(o.position.p, o.id)).unwrap_or(false);
        all.iter().find(|o| !struck(o)).or(all.first()).copied()
    }
    /// Whether it can be chosen now. What floats in a header, as a watermark, only while it is edited.
    pub(in crate::word_view) fn reachable(&self, o: &layout::PageObject) -> bool {
        o.source.p != 0 && (!o.of_story || self.in_story)
    }
    /// The object after another one, or before it, as they are seen from the top of the document to
    /// its end, without those struck out; after the last, the first.
    pub fn object_after(&self, now: ObjectView, back: bool) -> Option<ObjectView> {
        let mut all: Vec<ObjectView> = vec![];
        let mut known = std::collections::HashSet::new();
        for (i, g) in self.pages.iter().enumerate() {
            let from = all.len();
            // That of a header is in all of its pages, and counts once.
            let struck = |o: &ObjectView| self.with_editor(|e| e.drawing_is_struck(o.position.p, o.id)).unwrap_or(false);
            all.extend(g.objects.iter().filter(|o| self.reachable(o)).filter_map(|o| self.seen(i, o)).filter(|o| (o.id == now.id || !struck(o)) && known.insert(o.id)));
            all[from..].light_sort_by(|a, b| a.bbox[1].total_cmp(&b.bbox[1]).then(a.bbox[0].total_cmp(&b.bbox[0])));
        }
        let at = all.iter().position(|o| o.id == now.id)?;
        Some(all[(at + if back { all.len() - 1 } else { 1 }) % all.len()])
    }
    /// The first object from the page of the cursor on, or of the whole document.
    pub fn first_object(&self) -> Option<ObjectView> {
        let (n, from) = (self.pages.len(), self.cursor_page() - 1);
        (0..n).map(|k| (from + k) % n).find_map(|i| self.pages[i].objects.iter().filter(|o| self.reachable(o)).find_map(|o| self.seen(i, o)))
    }
    /// Moves the page as little as it takes for an object to be seen.
    pub fn reveal_object(&mut self, o: ObjectView) {
        let ([x, y, w, h], area) = (self.to_screen(o.page_idx, o.bbox), self.area);
        let by = |a: f32, len: f32, from: f32, room: f32| if a < from || len > room { a - from } else { (a + len - from - room).max(0.) };
        // With a little around it.
        let e = 24.;
        self.shift(by(x - e, w + 2. * e, area[0], area[2]).into(), by(y - e, h + 2. * e, area[1], area[3]).into());
    }
    /// Whether there is one there, also before the document can be changed.
    pub fn over_object(&self, x: f32, y: f32) -> bool {
        if self.editing.is_some() {
            return self.object_at_point(x, y).is_some() && !self.on_linked_text(x, y) && self.inside_written(x, y).is_none();
        }
        self.in_page(x, y).and_then(|(i, px, py)| Some(self.pages.get(i)?.objects.iter().any(|o| !o.of_story && o.holds(px, py)))).unwrap_or(false)
    }
    /// An object that was seen before, where it is now. Usually it is where it was; if not, it is
    /// looked for by its element.
    pub fn object_now(&self, e: ObjectView) -> Option<ObjectView> {
        let same = self.pages.get(e.page_idx).and_then(|g| g.objects.iter().find(|o| o.source.p == e.position.p && o.source.begin == e.position.i)).map(|o| ObjectView { bbox: o.bbox, floating: o.floating, turn: o.turn, ..e });
        same.or_else(|| self.find_object(e.id, e.page_idx))
    }
    /// Where an object is now, after the pages were laid out again.
    pub fn find_object(&self, id: u32, near: usize) -> Option<ObjectView> {
        let n = self.pages.len();
        // From the page where it was, outwards.
        (0..n).flat_map(|d| [near.checked_sub(d), (d > 0).then_some(near + d)]).flatten().filter(|p| *p < n).take(n).find_map(|page_idx| self.pages[page_idx].objects.iter().filter(|o| o.source.p != 0).find_map(|o| self.seen(page_idx, o).filter(|v| v.id == id)))
    }
    /// The objects of a page, the one in front first, with those that are hidden there: they are where
    /// the paragraph they hang from is.
    pub fn objects_listed(&self, page_idx: usize) -> Vec<document::edit::Listed> {
        let (Some(e), Some(g)) = (self.editor(), self.pages.get(page_idx)) else { return vec![] };
        let mut ids: Vec<u32> = g.objects.iter().filter(|o| self.reachable(o)).filter_map(|o| self.seen(page_idx, o)).map(|o| o.id).collect();
        let mut of: Vec<u32> = g.texts.iter().map(|t| t.source.p).filter(|p| *p != 0 && e.in_story(*p) <= self.in_story).collect();
        of.dedup();
        let mut known: std::collections::HashSet<u32> = ids.iter().copied().collect();
        let mut asked = std::collections::HashSet::new();
        ids.extend(of.into_iter().filter(|p| asked.insert(*p)).flat_map(|p| e.hidden_in(p)).filter(|id| known.insert(*id)));
        e.objects_listed(&ids)
    }
    /// Where the objects of the text are in the window.
    #[cfg(test)]
    pub fn object_places(&self) -> Vec<Rect> {
        self.pages.iter().enumerate().flat_map(|(i, g)| g.objects.iter().map(move |o| self.to_screen(i, o.bbox))).collect()
    }
    /// The picture that an object is, to paint it whole.
    pub fn picture_of(&self, ov: &ObjectView) -> Option<(Arc<Vec<u8>>, render::look::Filter, (bool, bool))> {
        use document::Drawing as D;
        let o = super::object_in(self.editor()?.paragraph(ov.position.p)?, ov.position.i)?;
        let (mut d, mut mirrored) = (&o.drawing, (false, false));
        loop {
            d = match d {
                D::Image { data, look, .. } => return Some((data.clone(), render::look::Filter::of(data, look), mirrored)),
                D::Placed(d, _, flip) => {
                    mirrored = *flip;
                    d
                }
                D::Figure { inside: Some(d), .. } | D::Washout(d) => d,
                _ => return None,
            };
        }
    }
    /// Box of the window for a box of a page.
    pub fn to_screen(&self, page_idx: usize, c: [f32; 4]) -> Rect {
        if page_idx >= self.pages.len() {
            return [0.; 4];
        }
        let (ox, oy) = self.origin(page_idx);
        let k = self.k();
        [ox + c[0] * k, oy + c[1] * k, c[2] * k, c[3] * k]
    }
    pub fn scale(&self) -> f32 {
        self.k()
    }
    /// Page and point (in points) under a point of the window.
    pub fn in_page_at(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        self.in_page(x, y)
    }
    /// Which texts of a page are not for a point: those of the shapes and text boxes that it is out
    /// of. With `from`, where a selection began, those that are not in the same box as that one.
    pub(in crate::word_view) fn boxed_texts(&self, page: usize, (x, y): (f32, f32), from: Option<u32>) -> Vec<bool> {
        let (Some(e), Some(g)) = (&self.editing, self.pages.get(page)) else { return vec![] };
        // Not a watermark, which has all the text of the page over it.
        let objects: Vec<_> = g.objects.iter().filter(|o| self.reachable(o)).collect();
        if objects.is_empty() {
            return vec![];
        }
        let own = from.map(|p| e.ed.box_of(p));
        let mut last = (0, 0);
        g.texts
            .iter()
            .map(|t| {
                let c = (t.x + t.w / 2., t.y + t.h / 2.);
                let mut over = objects.iter().filter(|o| o.holds(c.0, c.1)).peekable();
                // Looked up only for what is where a box is.
                let of = if t.source.p == 0 || over.peek().is_none() {
                    0
                } else {
                    if last.0 != t.source.p {
                        last = (t.source.p, e.ed.box_of(t.source.p));
                    }
                    last.1
                };
                match own {
                    Some(own) => t.source.p != 0 && of != own,
                    None => of != 0 && !over.any(|o| o.holds(x, y)),
                }
            })
            .collect()
    }
    /// The box of an object from where it is placed: the page, or the text of its cell and its paragraph.
    pub fn hung_box(&self, o: &ObjectView) -> [f32; 4] {
        let [x, y, w, h] = o.bbox;
        match self.pages.get(o.page_idx).and_then(|g| self.hung_left(g, o.position.p).map(|left| (left, self.hung_top(g, o.position.p)))) {
            Some((left, top)) => [x - left, y - top, w, h],
            None => o.bbox,
        }
    }
    /// Editable paragraph next to a point, and where what hangs from it is placed from: the edge of
    /// the page, or of the text of its cell, and the top of its first line on that page.
    pub fn paragraph_at(&self, x: f32, y: f32) -> Option<(TextPos, [f32; 2])> {
        let (page_idx, px, py) = self.in_page(x, y)?;
        let g = self.pages.get(page_idx)?;
        // Not the text inside shapes and text boxes.
        let last = std::cell::Cell::new((0, true));
        let outside = |t: &PageText| {
            if last.get().0 != t.source.p {
                last.set((t.source.p, self.accepts(t.source.p) && self.with_editor(|e| e.box_of(t.source.p)).is_none_or(|b| b == 0)));
            }
            last.get().1
        };
        let far = |p: f32, a: f32, t: f32| if p < a { a - p } else { (p - a - t).max(0.) };
        // In a cell, one of its own, however far it is from there. One that goes on with a merged cell has none.
        let own = |c: &[f32; 4], t: &PageText| in_box(*c, t.x + 0.5, t.y + t.h / 2., 0.5);
        let mut cells: Vec<[f32; 4]> = g.tables.iter().flat_map(|t| &t.cells).filter(|c| in_box(c.bbox, px, py, 0.)).map(|c| c.bbox).collect();
        cells.light_sort_by(|a, b| (a[2] * a[3]).total_cmp(&(b[2] * b[3])));
        let cell = cells.into_iter().find(|c| g.texts.iter().any(|t| t.source.p != 0 && own(c, t) && outside(t)));
        let around = |t: &PageText| cell.is_some_and(|c| !own(&c, t));
        let near = g.texts.iter().enumerate().filter(|t| t.1.source.p != 0 && outside(t.1)).min_by(|(_, a), (_, b)| {
            let d = |t: &PageText| far(py, t.y, t.h) * 100. + far(px, t.x, t.w);
            around(a).cmp(&around(b)).then(d(a).total_cmp(&d(b)))
        });
        let Some((txt, t)) = near else { return self.after_break(page_idx) };
        // What hangs from a break is on its page; from after it, on the next one.
        let p = Pos { page_idx, txt, byte: if t.source.brk { 0 } else { self.byte_at(t, px, py) } };
        let s = self.position(p)?;
        Some((s, [self.hung_left(g, s.p).unwrap_or(0.), self.hung_top(g, s.p)]))
    }
    /// The place after the page break that a paragraph ends with, on the page still without text that
    /// comes after it, and where that part starts.
    fn after_break(&self, page_idx: usize) -> Option<(TextPos, [f32; 2])> {
        let before = &self.pages.get(page_idx.checked_sub(1)?)?.texts;
        let t = before.iter().rev().find(|t| t.source.p != 0 && self.with_editor(|e| e.in_body(t.source.p)).unwrap_or(false)).filter(|t| t.source.brk)?;
        Some((TextPos { p: t.source.p, i: t.until() }, [0., self.pages[page_idx].margin[0]]))
    }
    /// The top of a paragraph: that of its first line on the page, unless what hangs from it pushed it down.
    fn hung_top(&self, g: &layout::Page, p: u32) -> f32 {
        let first = first_top(g, p);
        let over = g.objects.iter().filter(|o| o.floating && o.source.p == p && o.bbox[1] + o.bbox[3] < first + 1.);
        let place = |o: &layout::PageObject| {
            let e = &self.editing.as_ref()?.ed;
            Some(o.bbox[1] - e.hangs_down(e.object_at(TextPos { p, i: o.source.begin })?)?)
        };
        over.filter_map(place).fold(first, f32::min)
    }
    /// Where the text of the cell or of the footnote that has a paragraph begins, if it is in one: what
    /// hangs from it is placed from there.
    fn hung_left(&self, g: &layout::Page, p: u32) -> Option<f32> {
        cell_left(g, p).or_else(|| self.with_editor(|e| e.at_the_foot(p)).unwrap_or(false).then_some(g.margin[3]))
    }
    /// Where the cursor is: from the left edge of its page and from the top of its paragraph.
    pub fn cursor_point(&self) -> Option<(f32, f32)> {
        let (page_idx, c) = self.cursor()?;
        let p = self.cursor_pos()?.p;
        let top = self.pages[page_idx].texts.iter().filter(|t| t.source.p == p).map(|t| t.y).fold(f32::MAX, f32::min);
        Some((c[0], c[1] - top.min(c[1])))
    }
    /// Puts the cursor next to an object, so that the changes have a place to come back to.
    pub fn cursor_at(&mut self, s: TextPos) {
        self.cursor_moved();
        self.sel = self.pos_of(s).map(|p| (p, p));
    }

    // ---------- Layout in another thread ----------

    /// What to call when a layout made in another thread is ready (then `receive_background`).
    /// Without it everything is laid out at once.
    pub fn wake_with<F: Fn() + Send + Sync + 'static>(&mut self, wake: impl FnOnce() -> F) {
        if let Some(e) = self.editing.as_mut().filter(|e| e.background.wake.is_none()) {
            e.background.wake = Some(Arc::new(wake()));
        }
    }
    /// Like `edit` for a change that may touch the whole document: it does not need a cursor, and
    /// what is on the screen stays there.
    pub fn edit_background(&mut self, f: &mut Fonts, op: impl FnOnce(&mut Editor, Selection) -> Result<Selection, String>) -> Result<(), String> {
        self.edit_background_boxed(f, Box::new(op))
    }
    fn edit_background_boxed(&mut self, f: &mut Fonts, op: Operation) -> Result<(), String> {
        let s = match self.selection() {
            Ok(s) => s,
            Err(_) => {
                let i = self.editing.as_ref().ok_or("sin editor")?.ed.start();
                (i, i)
            }
        };
        let mut more = self.more_texts();
        let e = self.editing.as_mut().ok_or("sin editor")?;
        (e.column, e.pending) = (None, vec![]);
        let mark = e.ed.step_mark();
        e.ed.lend_ranges(s, &more);
        let r = op(&mut e.ed, s);
        e.ed.drop_ranges(r.as_ref().ok().copied());
        e.note_seen(mark, self.y);
        let r = r?;
        if r != s {
            more.clear();
        }
        if !matches!(e.ed.pending_change(), Change::All | Change::Story) || !self.may_wait() {
            self.redo(f, r);
            self.keep_ranges(more);
            return Ok(());
        }
        let e = self.editing.as_mut().ok_or("sin editor")?;
        let c = e.ed.take_change();
        e.background.change(c);
        e.background.heads = None;
        let from = self.page_at(self.y);
        self.look(f, from, self.pages_seen());
        self.rest_in_background();
        self.sel = self.pos_of(r.0).zip(self.pos_of(r.1));
        self.keep_ranges(more);
        Ok(())
    }
    /// The document is long enough for its layout to be noticed, and someone is told when it is ready.
    pub(super) fn may_wait(&self) -> bool {
        self.pages.len() >= BACKGROUND_LAYOUT_FROM && self.editing.as_ref().is_some_and(|e| e.background.wake.is_some())
    }
    /// How many pages may be seen at once.
    pub(super) fn pages_seen(&self) -> usize {
        self.page_at(self.y + self.area[3] as f64) - self.page_at(self.y) + self.columns()
    }
    /// Those pages laid out from the closest milestone, whatever changed: an approximation.
    pub(super) fn look(&mut self, f: &mut Fonts, from: usize, n: usize) {
        self.approximate(f, from, n);
        if let Some(e) = &mut self.editing {
            e.checkpoints.distrust();
        }
    }
    fn approximate(&mut self, f: &mut Fonts, from: usize, n: usize) {
        let Some(e) = &self.editing else { return };
        if let Some((d, v)) = layout::preview(&e.ed.doc, f, from, n, &e.checkpoints) {
            for (i, p) in v.into_iter().enumerate() {
                if let Some(x) = self.pages.get_mut(d + i) {
                    *x = p;
                }
            }
            self.blank_again();
        }
    }
    /// With pages still being made, those where a place has to be, by the note next to it.
    pub(super) fn look_beside(&mut self, f: &mut Fonts, s: TextPos) -> bool {
        let Some(e) = self.editing.as_ref().filter(|e| e.checkpoints.stale().is_some()) else { return false };
        let Some(p) = e.ed.note_beside(s.p) else { return false };
        let Some(i) = self.pos_of(TextPos { p, i: 0 }).map(|p| p.page_idx) else { return false };
        let n = self.pages_seen() + 2;
        self.approximate(f, i.saturating_sub(1), n);
        self.pos_of(s).is_some()
    }
    /// Before going to an end of the text (`edge`) with pages still being made: what will be seen
    /// there is laid out from the closest milestone, and the rest goes on in the other thread.
    /// Waits for it if that place cannot be shown yet.
    pub fn prepare_edge(&mut self, f: &mut Fonts, first: bool, extend: bool) {
        if !self.in_background() {
            return;
        }
        if !self.reaches_edge(f, first, extend) {
            self.finish_with(Some(f));
        }
    }
    fn reaches_edge(&mut self, f: &mut Fonts, first: bool, extend: bool) -> bool {
        // With nothing that can be trusted (everything changed), it is better to wait.
        let Some(valid) = self.editing.as_ref().and_then(|e| e.checkpoints.stale()).filter(|n| *n > 0) else { return false };
        let (Some(to), Ok(s)) = (self.edge(first, extend), self.selection()) else { return false };
        let found = |v: &Self| v.pos_of(to).filter(|p| v.position(*p) == Some(to)).map(|p| p.page_idx);
        if found(self).is_some_and(|i| i < valid) {
            return true;
        }
        if first {
            return false;
        }
        let (more, n) = (self.more_texts(), self.pages_seen() + 1);
        let from = self.pages.len().saturating_sub(n).max(valid);
        self.approximate(f, from, n);
        self.look_beyond(f, from, 3 * n);
        self.sel = self.pos_of(s.0).zip(self.pos_of(s.1));
        self.keep_ranges(more);
        self.sel.is_some() && found(self).is_some_and(|i| i >= from)
    }
    /// The same at the end of the document, with the pages that are too many for those there were.
    pub(super) fn look_beyond(&mut self, f: &mut Fonts, from: usize, n: usize) {
        let mut p = std::mem::take(&mut self.pages);
        if let Some((d, v)) = self.editing.as_ref().and_then(|e| layout::preview(&e.ed.doc, f, from, n, &e.checkpoints)).filter(|x| x.0 <= p.len()) {
            if d + v.len() > p.len() {
                p.truncate(d);
                p.extend(v);
            }
        }
        self.set_pages(p);
    }
    /// Lays out in another thread the pages that are not right, if there are any.
    pub(super) fn rest_in_background(&mut self) {
        let Some(e) = &mut self.editing else { return };
        e.background.job = None;
        if e.checkpoints.stale().is_none() {
            return;
        }
        let Some(wake) = e.background.wake.clone() else { return };
        let (doc, pending) = (e.ed.doc.clone(), e.checkpoints.pending());
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        e.background.job = Some(Job { rx, stop: stop.clone(), amended: false, heads: false });
        std::thread::spawn(move || {
            // Its own fonts: the shapes cached here are not shared with the window.
            let r = pending.layout(&doc, &mut Fonts::default(), &stop);
            drop(doc);
            if r.is_some_and(|r| tx.send(r).is_ok()) {
                wake();
            }
        });
    }
    /// Takes the layout of the other thread if it is ready. Returns if anything changed.
    pub fn receive_background(&mut self, f: &mut Fonts) -> bool {
        let heads = self.more_heads(f, HEADS_AT_ONCE);
        self.receive_job() || heads
    }
    fn receive_job(&mut self) -> bool {
        let Some(j) = self.editing.as_ref().and_then(|e| e.background.job.as_ref()) else { return false };
        match j.rx.try_recv() {
            // Everything had to be laid out, and something has changed since.
            Ok(r) if r.whole() && j.amended => {
                self.rest_in_background();
                return false;
            }
            Ok(r) => self.put_rest(Some(r)),
            Err(mpsc::TryRecvError::Empty) => return false,
            // It could not finish: here it is found out why.
            Err(mpsc::TryRecvError::Disconnected) => self.put_rest(None),
        }
        true
    }
    /// All the pages are needed now: waits for those being laid out. Returns if there were any.
    pub fn finish_layout(&mut self) -> bool {
        self.finish_with(None)
    }
    /// The same with fonts at hand.
    pub fn finish_with(&mut self, f: Option<&mut Fonts>) -> bool {
        let job = self.editing.as_ref().and_then(|e| e.background.job.as_ref());
        let there_is = job.is_some();
        if let Some(j) = job {
            let r = j.rx.recv().ok().filter(|r| !r.whole() || !j.amended);
            self.put_rest(r);
        }
        if self.editing.as_ref().is_none_or(|e| e.background.heads.is_none()) {
            return there_is;
        }
        match f {
            Some(f) => self.more_heads(f, usize::MAX),
            None => self.more_heads(&mut Fonts::default(), usize::MAX),
        }
    }
    /// Draws again the header and footer of the pages that can be seen, and leaves the rest for later.
    pub(super) fn heads_changed(&mut self, f: &mut Fonts) {
        let (now, later) = (self.page_at(self.y), self.may_wait());
        // Also the page of the cursor, wherever it is.
        let near = self.editing.as_ref().map_or(0, |e| e.near);
        let seen = self.pages_seen() + 1;
        let Some(e) = &mut self.editing else { return };
        e.background.heads = Some(0);
        if !later {
            self.more_heads(f, usize::MAX);
            return;
        }
        let n = self.pages.len();
        for r in [now..now + seen, near..near + 1] {
            layout::redo_heads(&e.ed.doc, f, &mut self.pages[r.start.min(n)..r.end.min(n)], &mut e.checkpoints);
        }
        if let Some(w) = &e.background.wake {
            w();
        }
    }
    /// The next pages that have the header from before.
    fn more_heads(&mut self, f: &mut Fonts, most: usize) -> bool {
        if self.editing.as_ref().is_none_or(|e| e.background.heads.is_none()) {
            return false;
        }
        // The texts of the header go before those of its page, and there may be more or fewer now.
        let (s, more) = (self.selection().ok(), self.more_texts());
        let Some(e) = &mut self.editing else { return false };
        let Some(from) = e.background.heads else { return false };
        let n = self.pages.len();
        let to = from.saturating_add(most).min(n);
        layout::redo_heads(&e.ed.doc, f, &mut self.pages[from.min(n)..to], &mut e.checkpoints);
        e.background.heads = (to < n).then_some(to);
        if let (Some(_), Some(w)) = (e.background.heads, &e.background.wake) {
            w();
        }
        if let Some(s) = s {
            self.sel = self.pos_of(s.0).zip(self.pos_of(s.1));
        }
        self.keep_ranges(more);
        true
    }
    /// After a change: what is being laid out is still good, or is started again.
    pub(super) fn after_change(&mut self, c: Change) {
        let Some(e) = &mut self.editing else { return };
        let apart = matches!(c, Change::Paragraph(..) | Change::Block(..) | Change::End { more: 0, .. }) && e.checkpoints.apart();
        match &mut e.background.job {
            Some(j) if apart => j.amended = true,
            // Its pages will be right but for their header.
            Some(j) if c == Change::Story => (j.amended, j.heads) = (true, true),
            None if c == Change::Story => {}
            Some(_) if c == Change::Nothing => {}
            _ => self.rest_in_background(),
        }
    }
    /// How far down the line where the cursor or the selection ends is.
    pub(super) fn end_height(&self) -> Option<f64> {
        let p = self.sel?.1;
        let t = self.pages.get(p.page_idx)?.texts.get(p.txt)?;
        Some(self.top(p.page_idx) + (t.y * self.k()) as f64)
    }
    fn put_rest(&mut self, r: Option<layout::Rest>) {
        let s = self.selection().ok();
        let (more, seen) = (self.more_texts(), self.end_height());
        let mut p = std::mem::take(&mut self.pages);
        let Some(e) = &mut self.editing else { return };
        let heads = e.background.job.take().is_some_and(|j| j.heads) && r.as_ref().is_some_and(|r| !r.whole());
        match r {
            Some(r) => e.checkpoints.complete(&mut p, r),
            None => (p, e.checkpoints) = layout::layout_editable(&e.ed.doc, &mut Fonts::default()),
        }
        let mut y = self.y;
        let seen = seen.filter(|c| *c >= y && *c <= y + self.area[3] as f64);
        self.set_pages(p);
        if let Some(s) = s {
            self.sel = self.pos_of(s.0).zip(self.pos_of(s.1));
        }
        // The cursor, if it was seen, stays where it was: there may be more pages before it now.
        if let Some((a, b)) = seen.zip(self.end_height()) {
            y += b - a;
        }
        self.keep_ranges(more);
        self.scroll_to(true, y);
        self.shift(0., 0.);
        if let Some(e) = self.editing.as_mut().filter(|_| heads) {
            e.background.heads = Some(0);
            if let Some(w) = &e.background.wake {
                w();
            }
        }
    }
    /// The right one of that page is still being made.
    pub fn is_stale(&self, page: usize) -> bool {
        self.in_background() && self.editing.as_ref().is_some_and(|e| e.checkpoints.stale().is_some_and(|n| page >= n))
    }
    /// What PgDn and PgUp may reach, from the cursor or from what is seen, is already right.
    pub fn next_pages_ready(&self) -> bool {
        let Some(valid) = self.editing.as_ref().and_then(|e| e.checkpoints.stale()) else { return true };
        let height = self.area[3] as f64;
        let cursor = self.sel.map_or(0., |s| self.top((s.1.page_idx + 1).min(self.pages.len().saturating_sub(1))));
        self.page_at(cursor.max(self.y + height) + height) + self.columns() < valid
    }
    /// A layout is being made in another thread.
    pub fn in_background(&self) -> bool {
        self.editing.as_ref().is_some_and(|e| e.background.job.is_some() || e.background.heads.is_some())
    }
}

fn first_top(g: &layout::Page, p: u32) -> f32 {
    g.texts.iter().filter(|t| t.source.p == p).map(|t| t.y).fold(f32::MAX, f32::min)
}
/// Where the text of the cell that has a paragraph begins, if it is in one.
fn cell_left(g: &layout::Page, p: u32) -> Option<f32> {
    let t = g.texts.iter().find(|t| t.source.p == p)?;
    let cells = g.tables.iter().flat_map(|t| &t.cells).filter(|c| in_box(c.bbox, t.x, t.y + t.h / 2., 0.5));
    // Without a margin, the text begins where the cell before ends. Then, the one inside of the others.
    let ends = |c: &layout::PageCell| t.x > c.bbox[0] + c.bbox[2] - 0.5;
    cells.min_by(|a, b| ends(a).cmp(&ends(b)).then((a.bbox[2] * a.bbox[3]).total_cmp(&(b.bbox[2] * b.bbox[3])))).map(|c| c.bbox[0] + c.inset)
}
fn in_box(c: [f32; 4], x: f32, y: f32, m: f32) -> bool {
    x >= c[0] - m && x <= c[0] + c[2] + m && y >= c[1] - m && y <= c[1] + c[3] + m
}

/// A column edge of a table under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnBorder {
    /// First paragraph of the table.
    pub p: u32,
    /// Edge, from 1 (the end of the first column).
    pub k: usize,
    /// Column edges, in points from the side of the first column.
    pub borders: Vec<f32>,
    /// The first column is on the right.
    pub rtl: bool,
    /// Box of the table on the screen, and the scale.
    pub bbox: [f32; 4],
    pub scale: f32,
}
impl ColumnBorder {
    /// Where a distance from the side of the first column is on the screen.
    pub fn place(&self, v: f32) -> f32 {
        if self.rtl { self.bbox[0] + self.bbox[2] - v * self.scale } else { self.bbox[0] + v * self.scale }
    }
    /// How far the edge goes, in points, when it is taken to `x`.
    pub fn moved(&self, x: f32) -> f32 {
        let d = (x - self.place(self.borders[self.k])) / self.scale;
        if self.rtl { -d } else { d }
    }
}
impl WordView {
    /// How the table of a paragraph is shown: the widths of its columns and the mean height of
    /// its rows, in points.
    pub fn table_measures(&self, p: u32) -> Option<(Vec<f32>, f32)> {
        let e = self.editor()?;
        let mut widths = None;
        let mut height = 0.;
        // A table over several pages is there once for each one; that of a header, whole.
        let story = !e.in_body(p);
        let first = self.pages.iter().position(|g| story && g.tables.iter().any(|t| e.same_table(t.p, p)));
        let pages = first.map_or(&self.pages[..], |i| &self.pages[i..=i]);
        for t in pages.iter().flat_map(|g| &g.tables).filter(|t| e.same_table(t.p, p)) {
            widths.get_or_insert_with(|| t.borders.windows(2).map(|b| b[1] - b[0]).collect::<Vec<f32>>());
            height += t.bbox[3];
        }
        Some((widths?, height / e.table_rows(p).max(1) as f32))
    }
    /// The column edge of a table at a point of the screen, if there is one.
    pub fn column_border(&self, x: f32, y: f32) -> Option<ColumnBorder> {
        self.editing.as_ref()?;
        let (page_idx, px, py) = self.in_page(x, y)?;
        let k = self.scale().max(0.01);
        let g = self.pages.get(page_idx)?;
        g.tables.iter().filter(|t| py >= t.bbox[1] && py <= t.bbox[1] + t.bbox[3] && self.accepts(t.p)).find_map(|t| {
            let x = px;
            let px = if t.rtl { t.bbox[0] + t.bbox[2] - px } else { px - t.bbox[0] };
            // In the middle of a merged cell there is none, and what is there is for the mouse.
            let within = |c: &layout::PageCell| in_box(c.bbox, x, py, 0.) && (x - c.bbox[0]).min(c.bbox[0] + c.bbox[2] - x) * k > 3.;
            if t.cells.iter().any(within) {
                return None;
            }
            let i = t.borders.iter().enumerate().skip(1).find(|(_, b)| (px - **b).abs() * k <= 3.)?.0;
            Some(ColumnBorder { p: t.p, k: i, borders: t.borders.clone(), rtl: t.rtl, bbox: self.to_screen(page_idx, t.bbox), scale: k })
        })
    }
}
