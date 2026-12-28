//! View of a Word document: separate pages with continuous scrolling.
mod edit;
pub mod access;
pub(crate) mod aloud;
mod blank;
pub mod more;
mod book_fonts;
mod cells;
mod drop;
mod margin;
mod marks;
mod multi;
mod panes;
pub mod opening;
mod paper;
mod reading;
mod screen;
mod ruler;
pub mod spelling;
mod find_across;
mod find_format;
mod forms;
pub mod habits;
mod zoom;
pub use zoom::{Fit, MAX_COLUMNS};
pub use panes::Panes;
pub use edit::{lines_of, ColumnBorder, Line, Gap, NavChanges, ObjectView, Operation, TableBox};
pub use ruler::RuledPage;
use ooxml::light_sort::LightSort as _;
use crate::{Rect, Theme};
use render::{Canvas, Command, Painter};
use layout::{Page, PageText, After};

const FIGURE_SPACE: f32 = 14.;
/// Pixels per point at 100 %.
const PX_PER_PT: f32 = 96. / 72.;

#[cfg(test)]
thread_local! {
    /// Times the last paragraphs of all the cells were looked for.
    pub(crate) static CELL_ENDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Pos {
    page_idx: usize,
    txt: usize,
    byte: usize,
}
/// Presentations already have their own view (`ui::impress`).
pub struct Slides;
#[derive(Default)]
pub struct WordView {
    pub pages: Vec<Page>,
    /// Vertical start of each page, in points and without counting the gaps.
    cap: Vec<f64>,
    width: f32,
    pub zoom: f32,
    x: f64,
    y: f64,
    area: Rect,
    sel: Option<(Pos, Pos)>,
    pub matches: Vec<(usize, Vec<(usize, usize, usize)>)>,
    pub which: usize,
    /// Match case and whole words only.
    pub search: document::edit::Search,
    /// Only what looks like this.
    pub format: search::Format,
    /// Zoom set by the user: it is not fitted to the width again.
    touched: bool,
    editing: Option<Box<edit::EditState>>,
    /// If it is a presentation, what is not on the pages.
    pub slides: Option<Slides>,
    /// Why it cannot be edited.
    pub read_only: Option<String>,
    /// Mail merge preview.
    preview: Option<Box<edit::merge::Preview>>,
    /// Comments column to the right of the pages, in points.
    extra: f32,
    /// The headers and footers are being edited, not the body.
    in_story: bool,
    /// Where the cursor was in the body before that.
    before_story: Option<document::edit::TextPos>,
    count: more::WordCounts,
    /// Unknown words on each page.
    pub misspellings: spelling::Misspellings,
    /// Where the text being dragged would go.
    dropping: Option<Pos>,
    /// Spaces, tabs and ends of paragraph are shown.
    pub marks: bool,
    /// Hint the edges of the cells without lines.
    pub cell_edges: bool,
    /// What the zoom follows, and pages in a row (0 or 1: one under another).
    shades: forms::Shades,
    /// The same for the merge fields, when they are to be seen.
    merge_shades: Option<Box<forms::Shades>>,
    fit: Option<Fit>,
    cols: u8,
    cells: cells::Cells,
    no_comments: bool,
    /// Other selections besides `sel`.
    multi: multi::Multi,
    /// The cursor of a document just opened.
    opening: Option<Box<opening::Opening>>,
    /// The styles for the gallery until there is an editor, by their names in Spanish.
    pub first_looks: Vec<(&'static str, document::PropC)>,
    tracks: bool,
    /// Being read, or opened only to read.
    pub locked: bool,
    /// The other pane of a split window.
    split: Option<Box<panes::Split>>,
    /// The pane that is being painted or moved is not the one with the keyboard.
    resting: bool,
    /// An object is chosen: what is typed does not go where the cursor was.
    pub no_cursor: bool,
    /// Being read page by page, and how it was before.
    reading: Option<Box<reading::Reading>>,
    seen: screen::Seen,
    /// The blank between the pages is not to be seen: its margins above and below.
    pub no_blank: bool,
    /// The mouse is choosing: nothing moves below it.
    pub held: bool,
    blank: blank::Blank,
    aloud: aloud::Aloud,
    /// A selection that was begun in the left margin.
    margin: Option<margin::Chosen>,
}

/// A stretch of a line without what the stretch before it already covers.
fn beside(last: Option<[f32; 4]>, b: [f32; 4]) -> [f32; 4] {
    let [x, y, w, h] = b;
    match last {
        Some([lx, ly, lw, lh]) if y + h / 2. > ly && y + h / 2. < ly + lh => {
            if x >= lx && x < lx + lw {
                [lx + lw, y, (x + w - lx - lw).max(0.), h]
            } else if x < lx && x + w > lx && x + w <= lx + lw {
                // Right to left.
                [x, y, lx - x, h]
            } else {
                b
            }
        }
        _ => b,
    }
}

/// Whether that text of the page is of its header or its footer.
fn in_edges(editing: Option<&edit::EditState>, p: &Page, txt: usize) -> bool {
    p.texts.get(txt).is_some_and(|t| match editing {
        Some(e) if t.source.p != 0 => e.ed.in_story(t.source.p),
        _ => t.y + t.h <= p.margin[0] || t.y >= p.height - p.margin[2],
    })
}

impl WordView {
    pub fn fresh(p: Vec<Page>) -> Self {
        let mut v = WordView { zoom: 1., ..Default::default() };
        v.update(p);
        v
    }
    /// Pages from a new read of the file.
    pub fn update(&mut self, p: Vec<Page>) {
        (self.editing, self.read_only, self.preview) = (None, None, None);
        self.set_pages(p);
    }
    /// Back to the pages without an editor behind.
    pub fn leave_editing(&mut self) {
        if self.editing.take().is_some() {
            self.sel = None;
        }
    }
    fn set_pages(&mut self, p: Vec<Page>) {
        self.pages = p;
        self.measure();
        self.sel = None;
        self.matches.clear();
        self.measure_balloons();
    }
    /// Where each page (or row of pages) starts.
    fn measure(&mut self) {
        self.width = self.pages.iter().map(|g| g.width).fold(0., f32::max);
        self.measure_port();
        self.measure_other();
    }
    fn measure_port(&mut self) {
        self.cap.clear();
        let mut y = 0f64;
        if self.measure_blank() {
            return;
        }
        for row in self.pages.chunks(self.columns()) {
            self.cap.resize(self.cap.len() + row.len(), y);
            y += row.iter().map(|g| g.height).fold(0., f32::max) as f64;
        }
        self.cap.push(y);
    }
    pub(crate) fn k(&self) -> f32 {
        self.zoom * PX_PER_PT
    }
    pub fn set_zoom(&mut self, z: f32) {
        let z = z.clamp(0.25, 5.);
        // What is in the centre stays in place.
        let middle = self.area[3] as f64 / 2.;
        let i = self.page_at(self.y + middle);
        let inside = (self.y + middle - self.top(i)) / self.k() as f64;
        self.zoom = z;
        (self.touched, self.fit) = (true, None);
        self.y = self.top(i) + inside * self.k() as f64 - middle;
        self.shift(0., 0.);
    }
    /// Fits a narrow window, until the user chooses a zoom.
    fn fit_width(&mut self) {
        if self.width > 0. {
            self.set_zoom((self.area[2] - 2. * FIGURE_SPACE) / ((self.width + self.extra) * PX_PER_PT));
            self.x = 0.;
        }
    }
    /// Top edge of the page in logical pixels from the start, whether or not it is seen.
    fn top(&self, i: usize) -> f64 {
        self.starts(i) - self.blank.over(i) as f64 * self.k() as f64
    }
    /// Where what is seen of the page begins.
    fn starts(&self, i: usize) -> f64 {
        self.cap.get(i).copied().unwrap_or(0.) * self.k() as f64 + self.gaps(self.row(i))
    }
    fn page_at(&self, y: f64) -> usize {
        let (mut a, mut b) = (0, self.pages.len());
        while a + 1 < b {
            let m = (a + b) / 2;
            if self.starts(m) <= y {
                a = m
            } else {
                b = m
            }
        }
        // The first of its row.
        a - a % self.columns()
    }
    pub fn current_page(&self) -> usize {
        self.page_at(self.y + self.area[3] as f64 * 0.4)
    }
    pub fn bar(&self, vertical: bool) -> (f64, f64, f64) {
        if vertical {
            (self.y, self.area[3] as f64, self.top(self.pages.len()).max(self.area[3] as f64))
        } else {
            if self.laid_as_web() {
                return (self.x, self.area[2] as f64, (self.row_width() as f64 - 1.).max(self.area[2] as f64));
            }
            (self.x, self.area[2] as f64, ((self.row_width() + 2. * FIGURE_SPACE) as f64).max(self.area[2] as f64))
        }
    }
    pub fn scroll_to(&mut self, vertical: bool, p: f64) {
        let (_, v, t) = self.bar(vertical);
        let p = p.clamp(0., (t - v).max(0.));
        if vertical {
            self.y = p
        } else {
            self.x = p
        }
    }
    /// What part of the document is seen, to see it again after a change.
    pub fn seen_from(&self) -> (f64, f64) {
        (self.x, self.y)
    }
    pub fn see_from(&mut self, (x, y): (f64, f64)) {
        self.scroll_to(false, x);
        self.scroll_to(true, y);
    }
    pub fn shift(&mut self, dx: f64, dy: f64) {
        self.scroll_to(false, self.x + dx);
        self.scroll_to(true, self.y + dy);
    }
    pub fn screen(&mut self, d: f64) {
        self.shift(0., d * self.area[3] as f64 * 0.9);
    }
    pub fn go_to_page(&mut self, i: usize) {
        self.scroll_to(true, self.starts(i.min(self.pages.len().saturating_sub(1))) - FIGURE_SPACE as f64);
    }
    pub(crate) fn origin(&self, i: usize) -> (f32, f32) {
        let w = self.pages[i].width * self.k();
        let free = self.area[2] - self.row_width().max(w);
        let edge = if self.laid_as_web() { 0. } else { FIGURE_SPACE };
        let column = (i % self.columns()) as f32 * (self.width * self.k() + FIGURE_SPACE);
        let x = self.area[0] + (free / 2.).max(edge) + column + (self.width * self.k() - w) / 2. - self.x as f32;
        (x, self.area[1] + (self.top(i) - self.y) as f32)
    }

    pub fn paint(&mut self, l: &mut Canvas, p: &mut Painter, area: Rect, e: f32, t: &Theme) {
        let fresh = self.area[2] != area[2];
        let resized = fresh || self.area[3] != area[3];
        self.area = area;
        if resized {
            self.refit();
        }
        if fresh && !self.zoom_chosen() && !self.is_web() && self.width * PX_PER_PT + 2. * FIGURE_SPACE > area[2] {
            // Narrow window: fit to width.
            self.fit_width();
            self.touched = false;
        }
        self.follow_blank();
        self.shift(0., 0.);
        let [ax, ay, aw, ah] = area;
        l.push_clip(ax * e, ay * e, aw * e, ah * e);
        l.rect(ax * e, ay * e, aw * e, ah * e, if self.laid_as_web() { 0xFFFFFF } else { t.workspace });
        self.collect_forms();
        let k = self.k();
        let mut i = self.page_at(self.y);
        let cursor = if self.resting || self.no_cursor || self.is_reading() { None } else { self.cursor().or_else(|| self.waiting_cursor()) };
        let cells = self.chosen_cells();
        while i < self.pages.len() {
            let (x, y) = self.origin(i);
            let g = &self.pages[i];
            let [from, h] = self.blank.seen(i, g.height).map(|v| v * k);
            if y + from > ay + ah {
                break;
            }
            let w = g.width * k;
            let (dx, dy) = ((x * e).round(), (y * e).round());
            let sy = if from == 0. { dy } else { ((y + from) * e).round() };
            if !self.laid_as_web() {
                l.rect(dx - 1., sy - 1., w * e + 2., h * e + 2., t.sheet_border);
                l.rect(dx, sy, w * e, h * e, 0xFFFFFF);
            }
            l.push_clip(dx, sy, w * e, h * e);
            if self.cell_edges {
                // Below everything: a line of the document covers them.
                let seen = ((ay - y) / k, (ay + ah - y) / k);
                let mut hints = vec![];
                for c in g.tables.iter().flat_map(|t| &t.cells).filter(|c| c.bbox[1] <= seen.1 && c.bbox[1] + c.bbox[3] >= seen.0) {
                    let [x, y, w, h] = c.bbox;
                    let sides = [[x, y, x + w, y], [x + w, y, x + w, y + h], [x, y + h, x + w, y + h], [x, y, x, y + h]];
                    let bare = sides.into_iter().zip(c.bare).filter(|s| s.1);
                    hints.extend(bare.map(|([x0, y0, x1, y1], _)| Command::Line { x0, y0, x1, y1, thickness: 0.5, color: 0xB8C4D0, dash: render::Dash::Dashed }));
                }
                p.paint(l, &hints, k * e, dx, dy);
            }
            let lines = if (self.extra - 12.) * k >= 50. { more::balloon_lines(g, k) } else { vec![] };
            if lines.is_empty() {
                p.paint(l, &g.commands, k * e, dx, dy);
            } else {
                // From the commented text to the margin, below the floating objects.
                let (below, above) = g.commands.split_at(g.below.min(g.commands.len()));
                p.paint(l, below, k * e, dx, dy);
                p.paint(l, &lines, k * e, dx, dy);
                p.paint(l, above, k * e, dx, dy);
            }
            let mut overlays: Vec<Command> = g.comments.iter().filter(|_| !self.no_comments).map(|c| layout::turned_box(c.bbox, c.turn, 0xFFC400, 0.25)).collect();
            if self.reading.is_none() {
                spelling::paint(&mut self.misspellings, i, g, self.sel.filter(|s| s.0 == s.1 && self.editing.is_some()).map(|s| s.1), k, &mut overlays);
            }
            self.paint_forms(g, &mut overlays);
            marks::spills(g, k, &mut overlays);
            if self.marks {
                marks::paint(g, ((ay - y) / k, (ay + ah - y) / k), &mut overlays);
            }
            self.paint_aloud(g, &mut overlays);
            let mut mark = |t: &PageText, (a, b): (usize, usize), least: f32, color, alpha| {
                let (xa, xb) = (edit::x_of(t, a), edit::x_of(t, b));
                overlays.push(layout::turned_box(t.part(xa, xb.max(xa + least)), t.angle.degrees(), color, alpha));
            };
            let n = self.matches.partition_point(|h| h.0 < i);
            for (j, (_, v)) in self.matches[n..].iter().enumerate().take_while(|(_, h)| h.0 == i) {
                let color = if n + j == self.which { 0xFF8C00 } else { 0xFFE000 };
                // The end of a paragraph or an empty one: there is nothing, but it is seen.
                let least = if v.iter().all(|x| x.1 == x.2) { 4. } else { 0. };
                for (q, a, b) in v {
                    mark(&g.texts[*q], (*a, *b), least, color, 0.45);
                }
            }
            // Two texts of a line may share a point: it would be painted twice.
            let mut last: Option<[f32; 4]> = None;
            for (a, b) in self.ordered_sel().filter(|_| cells.is_none()).into_iter().chain(self.more().iter().copied()) {
                if a.page_idx <= i && b.page_idx >= i {
                    let ours = self.between((a, b));
                    let q0 = if a.page_idx == i { a.txt } else { 0 };
                    let q1 = if b.page_idx == i { b.txt + 1 } else { g.texts.len() };
                    for q in (q0..q1.min(g.texts.len())).filter(|q| ours(g, *q)) {
                        let t2 = &g.texts[q];
                        let begin = if a.page_idx == i && q == a.txt { a.byte } else { 0 };
                        let end = if b.page_idx == i && q == b.txt { b.byte } else { usize::MAX };
                        let angle = t2.angle.degrees();
                        let bbox = t2.part(edit::x_of(t2, begin), edit::x_of(t2, end));
                        let bbox = if angle == 0. && t2.turn == 0 { beside(last, bbox) } else { bbox };
                        last = Some(bbox);
                        overlays.push(layout::turned_box(bbox, angle, t.accent, 0.3));
                    }
                }
            }
            if let Some(c) = &cells {
                self.paint_cells(c, g, t.accent, &mut overlays);
            }
            if let Some((_, c)) = cursor.filter(|c| c.0 == i) {
                let g = (1.5 / k).max(1. / (k * e));
                // Lying down in turned text.
                let (w, h) = if c[2] > 0. { (c[2], g) } else { (g, c[3]) };
                let bbox = [if c[2] > 0. { c[0] } else { c[0] - g / 2. }, if c[2] > 0. { c[1] - g / 2. } else { c[1] }, w, h];
                overlays.push(match self.cursor_angle() {
                    0. => Command::Rect { x: bbox[0], y: bbox[1], w, h, color: 0x1F2328 },
                    angle => layout::turned_box(bbox, angle, 0x1F2328, 1.),
                });
            }
            self.paint_drop(i, k, e, &mut overlays);
            p.paint(l, &overlays, k * e, dx, dy);
            l.pop_clip();
            i += 1;
        }
        l.pop_clip();
    }

    // ---------- Selection ----------

    /// The ends of what is selected, with the tables that are taken whole.
    fn ordered_sel(&self) -> Option<(Pos, Pos)> {
        let s = self.ordered_ends()?;
        Some(self.with_tables(s).unwrap_or(s))
    }
    /// From the top of the first line chosen to the bottom of the last one, on the screen.
    pub fn selected_span(&self) -> Option<(f32, f32)> {
        let (a, b) = self.ordered_ends()?;
        let line = |p: Pos| {
            let t = self.pages.get(p.page_idx)?.texts.get(p.txt)?;
            Some(self.to_screen(p.page_idx, [t.x, t.y, t.w, t.h]))
        };
        let (a, b) = (line(a)?, line(b)?);
        Some((a[1].min(b[1]), (a[1] + a[3]).max(b[1] + b[3])))
    }
    fn ordered_ends(&self) -> Option<(Pos, Pos)> {
        self.sel.map(|(a, b)| if a <= b { (a, b) } else { (b, a) }).filter(|(a, b)| a != b)
    }
    /// How the text with the cursor is turned, besides reading up or down.
    fn cursor_angle(&self) -> f32 {
        self.sel.and_then(|s| self.pages.get(s.1.page_idx)?.texts.get(s.1.txt)).map_or(0., |t| t.angle.degrees())
    }
    fn in_page(&self, x: f32, y: f32) -> Option<(usize, f32, f32)> {
        if self.pages.is_empty() {
            return None;
        }
        let mut i = self.page_at(self.y + (y - self.area[1]) as f64);
        while (i + 1) % self.columns() != 0 && i + 1 < self.pages.len() && x >= self.origin(i + 1).0 - FIGURE_SPACE / 2. {
            i += 1;
        }
        let (ox, oy) = self.origin(i);
        Some((i, (x - ox) / self.k(), (y - oy) / self.k()))
    }
    fn byte_at(&self, t: &PageText, x: f32, y: f32) -> usize {
        let d = t.along(x, y);
        if t.shape.rtl {
            return crate::word_view::edit::rtl_byte_at(t, d);
        }
        if t.source.fixed {
            return (d > t.length() / 2.) as usize * t.shape.text.len().max(1);
        }
        if d >= t.length() { t.shape.text.len() } else { t.shape.byte_at(d / t.size.max(0.1)) }
    }
    fn page_pos_at(&self, x: f32, y: f32) -> Option<Pos> {
        // In the shape that is written in, its text, whatever is behind it.
        self.pos_with(x, y, false, self.inside_written(x, y).filter(|p| *p != 0))
    }
    fn editable_pos(&self, x: f32, y: f32) -> Option<Pos> {
        self.pos_with(x, y, true, None)
    }
    /// The text of a shape is only for a point inside of it, or for what began there (`from`).
    fn pos_with(&self, x: f32, y: f32, editable: bool, from: Option<u32>) -> Option<Pos> {
        let (page_idx, x, y) = self.in_page(x, y)?;
        let far = |p: f32, a: f32, t: f32| if p < a { a - p } else { (p - a - t).max(0.) };
        let g = &self.pages[page_idx];
        let within = |b: &[f32; 4], x: f32, y: f32| x >= b[0] && x < b[0] + b[2] && y >= b[1] && y < b[1] + b[3];
        // With the text of the shapes that the point is out of, only if there is no other.
        let boxed = self.boxed_texts(page_idx, (x, y), from);
        let nearest = |cell: Option<&[f32; 4]>, any: bool| {
            let texts = g.texts.iter().enumerate().filter(|t| (!editable || t.1.source.p != 0) && self.accepts(t.1.source.p));
            texts.filter(|(i, _)| any || boxed.get(*i) != Some(&true)).filter(|(_, t)| cell.is_none_or(|b| within(b, t.x + 0.5, t.y + t.h / 2.))).min_by(|(_, a), (_, b)| {
                let d = |t: &PageText| {
                    let (x, y) = t.flat(x, y);
                    far(y, t.y, t.h) * 100. + far(x, t.x, t.w)
                };
                d(a).total_cmp(&d(b))
            })
        };
        // In the empty part of a cell, its text, even if that of the one beside is nearer.
        let cell = g.tables.iter().filter(|t| within(&t.bbox, x, y)).flat_map(|t| &t.cells).map(|c| &c.bbox).find(|b| within(b, x, y));
        let (txt, t) = cell.and_then(|b| nearest(Some(b), false)).or_else(|| nearest(None, false)).or_else(|| nearest(None, true))?;
        Some(Pos { page_idx, txt, byte: self.byte_at(t, x, y) })
    }
    pub fn press(&mut self, x: f32, y: f32, extend: bool, times: u32) {
        self.exit_preview();
        self.margin = None;
        self.touch_story(x, y, times);
        let slipped = self.slipped(times);
        let Some(mut p) = slipped.or_else(|| self.page_pos_at(x, y)) else { return };
        // On the number of a list, the cursor is seen where it writes.
        if self.editing.is_some() && self.pages[p.page_idx].texts.get(p.txt).is_some_and(|t| t.source.p == 0) {
            p = self.past_marker(p).unwrap_or(p);
        }
        self.cursor_moved();
        self.sel = Some(match (extend, self.sel) {
            (true, Some((a, _))) => (a, p),
            _ => (p, p),
        });
        if times >= 2 {
            self.expand_selection(p, times >= 3);
        }
    }
    /// Selects the word or the paragraph.
    fn expand_selection(&mut self, p: Pos, paragraph: bool) {
        if paragraph {
            self.sel = Some(self.whole_paragraph(p));
            return;
        }
        let v = &self.pages[p.page_idx].texts;
        let space = |t: &PageText| !t.floats() && t.shape.text.chars().all(char::is_whitespace);
        let joined = |i: usize| v[i].following == After::Nothing && !space(&v[i]) && !space(&v[i + 1]);
        let (mut a, mut b) = (p.txt, p.txt);
        while a > 0 && joined(a - 1) {
            a -= 1;
        }
        while b + 1 < v.len() && joined(b) {
            b += 1;
        }
        // Of what is between two spaces, the word that was clicked: without the signs around it.
        let long = |t: &PageText| t.shape.text.len();
        let all: String = v[a..=b].iter().map(|t| &*t.shape.text).collect();
        let (from, until) = ooxml::word_ends::word_at(&all, v[a..p.txt].iter().map(long).sum::<usize>() + p.byte.min(long(&v[p.txt])));
        let place = |at: usize, end: bool| {
            let (mut txt, mut left) = (a, at);
            while txt < b && (left > long(&v[txt]) || !end && left == long(&v[txt])) {
                left -= long(&v[txt]);
                txt += 1;
            }
            Pos { txt, byte: left.min(long(&v[txt])), ..p }
        };
        self.sel = Some((place(from, false), place(until, true)));
    }
    /// The ends of the paragraph in its page.
    fn whole_paragraph(&self, p: Pos) -> (Pos, Pos) {
        let v = &self.pages[p.page_idx].texts;
        let (mut a, mut b) = (p.txt, p.txt);
        while a > 0 && v[a - 1].following != After::Paragraph {
            a -= 1;
        }
        while b + 1 < v.len() && v[b].following != After::Paragraph {
            b += 1;
        }
        (Pos { txt: a, byte: 0, ..p }, Pos { txt: b, byte: v[b].shape.text.len(), ..p })
    }
    pub fn drag(&mut self, x: f32, y: f32) {
        let a = self.area;
        if y < a[1] {
            self.shift(0., (y - a[1]) as f64 * 0.6);
        } else if y > a[1] + a[3] {
            self.shift(0., (y - a[1] - a[3]) as f64 * 0.6);
        }
        let several = self.multi.is_of(self.sel);
        // What began in a shape stays in it, and out of them it does not go into one.
        let from = self.sel.and_then(|s| self.position(s.0)).map(|s| s.p);
        let mut to = self.pos_with(x, y, false, from);
        if to.is_some_and(|p| self.is_stale(p.page_idx)) && self.finish_layout() {
            to = self.pos_with(x, y, false, from);
        }
        if self.drag_margin(to) {
            return;
        }
        if let (Some(p), Some(s)) = (to, &mut self.sel) {
            s.1 = p;
        }
        if several {
            self.drag_ranges(x, y);
        }
    }
    pub fn with_cursor(&self) -> bool {
        self.sel.is_some()
    }
    /// Whether the point falls inside what is already selected.
    pub fn in_selection(&self, x: f32, y: f32) -> bool {
        if let Some(c) = self.chosen_cells() {
            return self.page_pos_at(x, y).is_some_and(|p| c.contains(&self.pages[p.page_idx].texts[p.txt].source.p));
        }
        self.ordered_sel().zip(self.page_pos_at(x, y)).is_some_and(|((a, b), p)| a <= p && p <= b || self.in_more(p))
    }
    pub fn has_selection(&self) -> bool {
        self.ordered_ends().is_some()
    }
    /// The whole of the text the cursor is in: the body, or a note, a header or a box.
    pub fn all(&mut self) {
        self.finish_layout();
        // In a table, the cell first and then the table.
        if let Some(n) = self.current_selection().zip(self.editor()).and_then(|(s, e)| e.select_wider(s)) {
            return self.go_to_pos(n);
        }
        self.all_text();
    }
    fn all_text(&mut self) {
        self.finish_layout();
        let ends = self.editing.as_ref().and_then(|e| {
            let p = self.sel.and_then(|s| self.position(s.1)).map_or_else(|| e.ed.start().p, |s| s.p);
            e.ed.whole_text(p)
        });
        if let Some(s) = ends.and_then(|s| self.pos_of(s.0).zip(self.pos_of(s.1))) {
            self.sel = Some(s);
            return;
        }
        let Some((page_idx, t)) = self.pages.iter().enumerate().rev().find_map(|(i, p)| p.texts.last().map(|t| (i, t))) else { return };
        let end = Pos { page_idx, txt: self.pages[page_idx].texts.len() - 1, byte: t.shape.text.len() };
        self.sel = Some((Pos::default(), end));
    }
    pub fn copy(&self) -> String {
        if self.has_ranges() {
            return self.ranges_text();
        }
        let Some((a, b)) = self.ordered_sel() else { return String::new() };
        if let Some(s) = self.copied_cells() {
            return s;
        }
        self.text_of(a, b)
    }
    /// Whether a text of a page between the ends of a selection is of it. The headers, footers and
    /// notes of the pages it goes through are not of a selection of the body.
    fn between(&self, (a, b): (Pos, Pos)) -> impl Fn(&Page, usize) -> bool + '_ {
        let ends = self.editing.as_ref().and_then(|e| Some((&e.ed, self.pos_near(a, false)?.p, self.pos_near(b, true)?.p)));
        move |g, q| {
            let Some((ed, a, b)) = ends else { return true };
            // The marker of a list goes with its text.
            let first = &g.texts[q];
            let Some(p) = g.texts[q..].iter().take_while(|t| (first.corner_of(t).1 - first.y).abs() < 1.).map(|t| t.source.p).find(|p| *p != 0) else { return true };
            if ed.same_text(a, b) { ed.same_text(a, p) } else { ed.in_story(a) == ed.in_story(p) }
        }
    }
    fn text_of(&self, a: Pos, b: Pos) -> String {
        self.text_with(a, b, &mut None)
    }
    /// With the last paragraphs of the cells, which are found the first time: a selection may have
    /// thousands of stretches.
    fn text_with(&self, a: Pos, b: Pos, ends: &mut Option<std::collections::HashSet<u32>>) -> String {
        let mut s = String::new();
        let ours = self.between((a, b));
        let none = Default::default();
        let ends = match self.editor() {
            Some(e) if self.pages[a.page_idx..=b.page_idx].iter().any(|p| !p.tables.is_empty()) => {
                #[cfg(test)]
                CELL_ENDS.set(CELL_ENDS.get() + ends.is_none() as usize);
                &*ends.get_or_insert_with(|| e.cell_ends())
            }
            _ => &none,
        };
        // Paragraphs of a table already read: its titles come again on every page.
        let mut read = std::collections::HashSet::<u32>::new();
        for i in a.page_idx..=b.page_idx {
            for (q, t) in self.pages[i].texts.iter().enumerate() {
                let (begin, end) = ((a.page_idx == i && q <= a.txt).then_some(a), (b.page_idx == i && q >= b.txt).then_some(b));
                if begin.is_some_and(|a| q < a.txt) || end.is_some_and(|b| q > b.txt) || !ours(&self.pages[i], q) {
                    continue;
                }
                let x = &t.shape.text;
                if t.source.p != 0 && read.contains(&t.source.p) {
                    continue;
                }
                if t.following == After::Paragraph && !self.pages[i].tables.is_empty() {
                    read.insert(t.source.p);
                }
                let (d, h) = (begin.map_or(0, |a| a.byte), end.map_or(x.len(), |b| b.byte));
                s += x.get(d..h.max(d)).unwrap_or("");
                if end.is_none() {
                    match t.following {
                        After::Nothing => {}
                        After::Tab => s.push('\t'),
                        After::Paragraph if ends.contains(&t.source.p) => s.push('\t'),
                        After::Paragraph if self.pages[i].texts.get(q + 1).is_some_and(|n| spelling::is_drop_cap(t, n)) => {}
                        After::Line | After::Paragraph => s.push('\n'),
                    }
                }
            }
        }
        s
    }
    pub fn comment_at(&self, x: f32, y: f32) -> Option<String> {
        let (i, x, y) = self.in_page(x, y)?;
        self.pages[i].comments.iter().find(|e| e.holds(x, y)).map(|e| e.target.to_string())
    }
    pub fn link_at(&self, x: f32, y: f32) -> Option<String> {
        let (i, x, y) = self.in_page(x, y)?;
        self.pages[i].links.iter().rev().find(|e| e.holds(x, y)).map(|e| e.target.to_string())
    }
    /// Where the piece of text under a point starts: what counts as one character, such as the mark of
    /// a note, is a piece.
    pub fn piece_at(&self, x: f32, y: f32) -> Option<document::edit::TextPos> {
        let (i, x, y) = self.in_page(x, y)?;
        let t = self.pages[i].texts.iter().find(|t| !t.source.brk && t.source.p != 0 && t.holds(x, y))?;
        Some(document::edit::TextPos { p: t.source.p, i: t.source.begin })
    }
    pub fn over_text(&self, x: f32, y: f32) -> bool {
        self.in_page(x, y).is_some_and(|(i, x, y)| self.pages[i].texts.iter().any(|t| t.holds(x, y)))
    }

    // ---------- Search ----------

    pub fn find(&mut self, what: &str) {
        self.find_matches(what);
        // From the cursor on or, without one, from what is in view.
        // A header or a footer goes after the text of its page: it is only for who is in one.
        let place = |page: usize, txt: usize, byte: usize| (page, self.pages.get(page).is_some_and(|p| in_edges(self.editing.as_deref(), p, txt)), txt, byte);
        let here = self.sel.map(|(a, b)| a.min(b)).map_or((self.page_at(self.y), false, 0, 0), |a| place(a.page_idx, a.txt, a.byte));
        let from_here = |h: (usize, bool, usize, usize)| h >= here && (h.0 > here.0 || h.1 == here.1);
        self.which = self.matches.iter().position(|h| h.1.first().is_some_and(|q| from_here(place(h.0, q.0, q.1)))).unwrap_or(0);
        self.show();
    }
    /// Searches again after a change, without moving the view.
    pub fn find_again(&mut self, what: &str) {
        let before = self.which;
        self.find_matches(what);
        self.which = before.min(self.matches.len().saturating_sub(1));
    }
    fn find_matches(&mut self, what: &str) {
        self.matches.clear();
        self.which = 0;
        let Ok(master) = search::Pattern::lines(what, self.search) else { return };
        if (master.across() || master.blank()) && self.find_across(&master) {
            return;
        }
        // Where the text has the format being looked for.
        let ok = match &self.editing {
            _ if self.format.empty() => None,
            Some(e) => Some(e.ed.format_ranges(&self.format)),
            None => return,
        };
        if master.empty() {
            if let Some(ok) = ok {
                let ok = self.cut_to_within(ok);
                self.find_ranges(&ok);
            }
            return;
        }
        for (i, p) in self.pages.iter().enumerate() {
            // The page as one text, with where each piece begins.
            let (mut s, mut begins) = (String::new(), vec![]);
            for (q, t) in p.texts.iter().enumerate() {
                begins.push(s.len());
                s.push_str(&t.shape.text);
                // The letters of a drop cap are of the first word of the text beside them.
                if t.following != After::Nothing && !p.texts.get(q + 1).is_some_and(|n| spelling::is_drop_cap(t, n)) {
                    s.push(match t.following {
                        // After the mark of a list there is none in its text.
                        After::Tab if t.source.p != 0 => '\t',
                        After::Paragraph => search::PARAGRAPH,
                        _ => '\n',
                    });
                }
            }
            let first = self.matches.len();
            let remaining = search::MAX_MATCHES.saturating_sub(first);
            for (a, b) in master.find_matches_up_to(&s, remaining) {
                let (k0, k1) = (begins.partition_point(|x| *x <= a).saturating_sub(1), begins.partition_point(|x| *x < b));
                let part = |q: usize| (q, a.saturating_sub(begins[q]), (b - begins[q]).min(p.texts[q].shape.text.len()));
                let mut r: Vec<(usize, usize, usize)> = (k0..k1).map(part).filter(|x| x.1 < x.2).collect();
                if r.is_empty() && !p.texts.is_empty() {
                    // A tab or a line break alone is seen where the text before it ends.
                    let n = p.texts[k0].shape.text.len();
                    r.push((k0, n, n));
                }
                if [ok.as_ref(), self.within()].into_iter().flatten().any(|ok| !Self::in_ranges(p, &r, ok)) {
                    continue;
                }
                if !r.is_empty() {
                    self.matches.push((i, r));
                }
            }
            // The header and the footer come before the text in the page: they are left for the end.
            let editing = self.editing.as_deref();
            self.matches[first..].light_sort_by_key(|h| h.1.first().is_some_and(|q| in_edges(editing, p, q.0)));
        }
    }
    pub fn next(&mut self, d: i32) {
        let n = self.matches.len() as i32;
        if n > 0 {
            self.which = (self.which as i32 + d).rem_euclid(n) as usize;
            self.show();
            self.select_match();
        }
    }
    /// The result in turn is the one that is selected, if one of them is. Whether it is so.
    pub fn hit_selected(&mut self) -> bool {
        let Some((a, _)) = self.ordered_sel() else { return false };
        let at = |h: &(usize, Vec<(usize, usize, usize)>)| h.0 == a.page_idx && h.1.first().is_some_and(|q| (q.0, q.1) == (a.txt, a.byte) || q.1 == 0 && q.0 == a.txt + 1);
        let i = self.matches.iter().position(at);
        self.which = i.unwrap_or(self.which);
        i.is_some()
    }
    /// The cursor goes to the result it is at, so it stays there once the search is closed.
    pub fn select_match(&mut self) {
        let Some((i, v)) = self.matches.get(self.which) else { return };
        let (Some(a), Some(b)) = (v.first(), v.last()) else { return };
        let s = (Pos { page_idx: *i, txt: a.0, byte: a.1 }, Pos { page_idx: *i, txt: b.0, byte: b.2 });
        // Before there is an editor no text says where it comes from.
        if self.editing.is_none() || self.position(s.0).is_some() && self.position(s.1).is_some() {
            self.sel = Some(s);
            self.found_out_of_story();
        }
    }
    fn show(&mut self) {
        let Some((i, v)) = self.matches.get(self.which) else { return };
        let Some(t) = v.first().and_then(|q| self.pages[*i].texts.get(q.0)) else { return };
        let y = self.top(*i) + (t.y * self.k()) as f64;
        let height = self.area[3] as f64;
        if y < self.y + 20. || y + (t.h * self.k()) as f64 > self.y + height - 20. {
            self.scroll_to(true, y - height / 3.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    fn view() -> WordView {
        let mut f = render::Fonts::default();
        let c = f.find("Carlito", false, false);
        let mut p = Page { width: 200., height: 100., ..Default::default() };
        for (i, (s, following)) in [("Hola", After::Nothing), (" ", After::Nothing), ("MUN", After::Nothing), ("do", After::Paragraph), ("fin", After::Paragraph)].iter().enumerate() {
            let shape = f.shape_text(&c, s);
            p.texts.push(PageText { turn: 0, angle: layout::Angle::NONE, x: 20. * i as f32, y: 10., w: shape.width * 10., h: 12., size: 10., shape: Arc::clone(&shape), following: *following, source: Default::default() });
        }
        let mut v = WordView::fresh(vec![p.clone(), p]);
        v.area = [0., 0., 600., 400.];
        v
    }
    #[test]
    fn finds_across_pieces_and_copies() {
        let mut v = view();
        v.find("la mundo");
        assert_eq!(v.matches.len(), 2);
        assert_eq!(v.matches[0].1, [(0, 2, 4), (1, 0, 1), (2, 0, 3), (3, 0, 2)]);
        v.find("dofin");
        assert!(v.matches.is_empty());
        v.all();
        assert_eq!(v.copy(), "Hola MUNdo\nfin\nHola MUNdo\nfin");
        v.expand_selection(Pos { page_idx: 0, txt: 3, byte: 1 }, false);
        assert_eq!(v.copy(), "MUNdo");
        v.expand_selection(Pos { page_idx: 1, txt: 1, byte: 0 }, true);
        assert_eq!(v.copy(), "Hola MUNdo");
    }
    /// The caret and the clicks in text that reads up or down.
    #[test]
    fn turned_text_is_clicked_along_its_line() {
        let v = view();
        let t = v.pages[0].texts[0].clone();
        for turn in [-1, 1] {
            let t = PageText { turn, angle: layout::Angle::NONE, x: 50., y: 20., w: 12., h: t.w, ..t.clone() };
            for byte in 0..=4 {
                let [x, y, w, h] = t.part(edit::x_of(&t, byte), edit::x_of(&t, byte));
                assert!(w == 12. && h == 0. && x == 50. && y >= 19.99 && y <= 20.01 + t.h);
                assert_eq!(v.byte_at(&t, x + 6., y), byte, "{turn}");
            }
            assert_eq!(v.byte_at(&t, 56., if turn < 0 { 0. } else { 90. }), 4);
        }
    }
}
