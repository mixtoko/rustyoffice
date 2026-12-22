//! What the styles panel, the navigator and the floating objects need from the open document,
//! and the whole layout in another thread after a change that touches everything (a style).
use super::*;
use std::sync::mpsc;

/// Documents shorter than this are laid out again at once: it takes less than a frame.
const BACKGROUND_LAYOUT_FROM: usize = 40;
/// Changes kept for the navigator; with more, it is rebuilt.
const MAX_CHANGES: usize = 64;

/// Layout being made in another thread, and changes not yet seen by the navigator.
#[derive(Default)]
pub(super) struct Background {
    rx: Option<mpsc::Receiver<(Vec<Page>, layout::Checkpoints)>>,
    changes: Vec<(usize, usize)>,
    /// The navigator has to be built again.
    all: bool,
    /// The navigator has seen this editor.
    seen: bool,
    review: Feed,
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
            Change::All => return *self = Feed::default(),
            Change::Paragraph(s, b) => (s, b),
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
impl Background {
    pub(super) fn change(&mut self, c: Change) {
        // Any other change makes the pending layout useless (the next one is done here).
        self.rx = None;
        self.review.change(c);
        match c {
            Change::Nothing => {}
            Change::Paragraph(s, b) if self.changes.len() < MAX_CHANGES => {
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

    fn seen(&self, page_idx: usize, o: &layout::PageObject) -> Option<ObjectView> {
        let e = self.editing.as_ref()?;
        let position = TextPos { p: o.source.p, i: o.source.begin };
        let id = e.ed.object_at(position)?;
        Some(ObjectView { id, position, floating: o.floating, page_idx, bbox: o.bbox })
    }
    /// Object under a point of the window; the ones in front first.
    pub fn object_at_point(&self, x: f32, y: f32) -> Option<ObjectView> {
        let (page_idx, px, py) = self.in_page(x, y)?;
        let g = self.pages.get(page_idx)?;
        g.objects.iter().rev().filter(|o| o.source.p != 0 && in_box(o.bbox, px, py, 0.)).find_map(|o| self.seen(page_idx, o))
    }
    /// An object that was seen before, where it is now. Usually it is where it was; if not, it is
    /// looked for by its element.
    pub fn object_now(&self, e: ObjectView) -> Option<ObjectView> {
        let same = self.pages.get(e.page_idx).and_then(|g| g.objects.iter().find(|o| o.source.p == e.position.p && o.source.begin == e.position.i)).map(|o| ObjectView { bbox: o.bbox, floating: o.floating, ..e });
        same.or_else(|| self.find_object(e.id, e.page_idx))
    }
    /// Where an object is now, after the pages were laid out again.
    pub fn find_object(&self, id: u32, near: usize) -> Option<ObjectView> {
        let n = self.pages.len();
        // From the page where it was, outwards.
        (0..n).flat_map(|d| [near.checked_sub(d), (d > 0).then_some(near + d)]).flatten().filter(|p| *p < n).take(n).find_map(|page_idx| self.pages[page_idx].objects.iter().filter(|o| o.source.p != 0).find_map(|o| self.seen(page_idx, o).filter(|v| v.id == id)))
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
    /// Editable paragraph next to a point, and the top of its first line on that page.
    pub fn paragraph_at(&self, x: f32, y: f32) -> Option<(TextPos, f32)> {
        let (page_idx, px, py) = self.in_page(x, y)?;
        let g = self.pages.get(page_idx)?;
        // Not the text inside shapes and text boxes.
        let outside = |t: &PageText| !g.objects.iter().any(|o| in_box(o.bbox, t.x + t.w / 2., t.y + t.h / 2., 0.));
        let far = |p: f32, a: f32, t: f32| if p < a { a - p } else { (p - a - t).max(0.) };
        let (txt, t) = g.texts.iter().enumerate().filter(|t| t.1.source.p != 0 && outside(t.1)).min_by(|(_, a), (_, b)| {
            let d = |t: &PageText| far(py, t.y, t.h) * 100. + far(px, t.x, t.w);
            d(a).total_cmp(&d(b))
        })?;
        let p = Pos { page_idx, txt, byte: self.byte_at(t, px, py) };
        let s = self.position(p)?;
        let top = g.texts.iter().filter(|t| t.source.p == s.p).map(|t| t.y).fold(f32::MAX, f32::min);
        Some((s, top))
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

    /// Like `edit`, but if everything has to be laid out again in a long document, the visible
    /// pages are laid out at once and the rest in another thread; `wake` is called when it
    /// is ready (then `receive_background`).
    pub fn edit_background(&mut self, f: &mut Fonts, op: impl FnOnce(&mut Editor, Selection) -> Result<Selection, String>, wake: impl FnOnce() + Send + 'static) -> Result<(), String> {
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
        e.ed.lend_ranges(s, &more);
        let r = op(&mut e.ed, s);
        e.ed.drop_ranges();
        let r = r?;
        if r != s {
            more.clear();
        }
        if e.ed.pending_change() != Change::All || self.pages.len() < BACKGROUND_LAYOUT_FROM {
            self.redo(f, r);
            self.keep_ranges(more);
            return Ok(());
        }
        // What can be seen, at once, starting from the closest milestone.
        let from = self.page_at(self.y);
        let mut until = from;
        while until + 1 < self.pages.len() && self.top(until + 1) < self.y + self.area[3] as f64 {
            until += 1;
        }
        let e = self.editing.as_mut().ok_or("sin editor")?;
        let c = e.ed.take_change();
        e.background.change(c);
        if let Some((d, v)) = layout::preview(&e.ed.doc, f, from, until - from + 1, &e.checkpoints) {
            for (i, p) in v.into_iter().enumerate() {
                if let Some(x) = self.pages.get_mut(d + i) {
                    *x = p;
                }
            }
        }
        // Until the whole layout arrives, the next change lays out everything here.
        e.checkpoints = Default::default();
        let doc = e.ed.doc.clone();
        let (tx, rx) = mpsc::channel();
        e.background.rx = Some(rx);
        std::thread::spawn(move || {
            // Its own fonts: the shapes cached here are not shared with the window.
            let mut f = Fonts::default();
            let r = layout::layout_editable(&doc, &mut f);
            drop(doc);
            if tx.send(r).is_ok() {
                wake();
            }
        });
        self.sel = self.pos_of(r.0).zip(self.pos_of(r.1));
        self.keep_ranges(more);
        Ok(())
    }
    /// Takes the whole layout if it is ready. Returns if anything changed.
    pub fn receive_background(&mut self) -> bool {
        let Some(e) = &mut self.editing else { return false };
        let Some(Ok((p, h))) = e.background.rx.as_ref().map(|r| r.try_recv()) else { return false };
        e.background.rx = None;
        e.checkpoints = h;
        let s = self.selection().ok();
        let more = self.more_texts();
        self.set_pages(p);
        if let Some(s) = s {
            self.sel = self.pos_of(s.0).zip(self.pos_of(s.1));
        }
        self.keep_ranges(more);
        self.shift(0., 0.);
        true
    }
    /// A layout is being made in another thread.
    pub fn in_background(&self) -> bool {
        self.editing.as_ref().is_some_and(|e| e.background.rx.is_some())
    }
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
        // A table over several pages is there once for each one.
        for t in self.pages.iter().flat_map(|g| &g.tables).filter(|t| e.same_table(t.p, p)) {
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
        g.tables.iter().filter(|t| py >= t.bbox[1] && py <= t.bbox[1] + t.bbox[3]).find_map(|t| {
            let px = if t.rtl { t.bbox[0] + t.bbox[2] - px } else { px - t.bbox[0] };
            let i = t.borders.iter().enumerate().skip(1).find(|(_, b)| (px - **b).abs() * k <= 3.)?.0;
            Some(ColumnBorder { p: t.p, k: i, borders: t.borders.clone(), rtl: t.rtl, bbox: self.to_screen(page_idx, t.bbox), scale: k })
        })
    }
}
