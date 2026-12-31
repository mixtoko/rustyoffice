//! The page layout view: the sheet on the pages it is printed on, with their margins, their header and
//! their footer, and edited there as always. The cells keep their size, and it is the paper that grows
//! or shrinks with the scale it is printed at.
//!
//! Each axis of the sheet is cut into strips, one for each page, with the margins and a gap between one
//! and the next. Scrolling goes along that, and what is seen or pressed goes through it to the sheet:
//! the axes of the sheet do not change.
use super::*;

/// Between one page and the next, in pixels of the sheet.
const GAP: f64 = 16.;
/// Ranges to print that begin a page of their own; with more, those pages are where they would be without them.
const MAX_AREAS: usize = 64;
/// From this many cells on, finding again where the sheet ends after each change would be felt.
const MANY_CELLS: u64 = 2_000;
/// With more pages than these it is not looked at which ones are blank, that are not printed.
const MANY_PAGES: usize = 200;

/// The rows, or the columns, that go on one page.
#[derive(Debug)]
pub(super) struct Strip {
    first: u32,
    last: u32,
    /// Where they begin in the sheet, and what they take.
    from: f64,
    len: f64,
    /// Where the paper and they begin along the view, and what the paper takes.
    paper: f64,
    at: f64,
    whole: f64,
}
#[derive(Debug, Default)]
pub(super) struct Strips(Vec<Strip>);
impl Strips {
    fn new(e: &Axis, cuts: impl Iterator<Item = (u32, u32)>, margins: (f64, f64), size: f64) -> Strips {
        let mut paper = GAP;
        let strip = |(first, last): (u32, u32)| {
            let (from, end) = (e.pos(first), e.pos(last + 1));
            // A row taller than the paper makes room for itself.
            let whole = size.max(margins.0 + end - from + margins.1);
            let s = Strip { first, last, from, len: end - from, paper, at: paper + margins.0, whole };
            paper += whole + GAP;
            s
        };
        Strips(cuts.map(strip).collect())
    }
    /// Along the view, what begins at `p` in the sheet.
    pub(super) fn laid(&self, p: f64) -> f64 {
        let Some(s) = self.0.get(self.0.partition_point(|s| s.from <= p).saturating_sub(1)) else { return p };
        s.at + (p - s.from).clamp(0., s.len)
    }
    /// The same for what ends there, that may be on the page before.
    pub(super) fn laid_end(&self, p: f64) -> f64 {
        let Some(s) = self.0.get(self.0.partition_point(|s| s.from < p).saturating_sub(1)) else { return p };
        s.at + (p - s.from).clamp(0., s.len)
    }
    /// What there is of the sheet along the view; from a margin, the nearest of its page.
    pub(super) fn sheet(&self, q: f64) -> f64 {
        let Some(s) = self.0.get(self.0.partition_point(|s| s.paper <= q).saturating_sub(1)) else { return q };
        s.from + (q - s.at).clamp(0., (s.len - 0.01).max(0.))
    }
    pub(super) fn end(&self) -> f64 {
        self.0.last().map_or(0., |s| s.paper + s.whole + GAP)
    }
    /// Where the page with what ends at `p` ends.
    pub(super) fn page_end(&self, p: f64) -> f64 {
        self.0.get(self.0.partition_point(|s| s.from < p).saturating_sub(1)).map_or(p, |s| s.paper + s.whole)
    }
    /// Where to scroll for what begins at `p` to be the first thing in view: with the margin, if it is the first on its page.
    pub(super) fn start(&self, p: f64) -> f64 {
        self.edge(p).unwrap_or_else(|| self.laid(p))
    }
    fn edge(&self, p: f64) -> Option<f64> {
        let s = self.0.get(self.0.partition_point(|s| s.from <= p).checked_sub(1)?)?;
        (s.from == p).then_some(s.paper - GAP / 2.)
    }
    fn in_view(&self, from: f64, len: f64) -> std::ops::Range<usize> {
        self.0.partition_point(|s| s.paper + s.whole <= from)..self.0.partition_point(|s| s.paper < from + len)
    }
    fn at(&self, i: u32) -> usize {
        self.0.partition_point(|s| s.first < i)
    }
}

/// What the pages depend on: while it is the same, they are too.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    sheet: usize,
    axes: (u64, u64),
    used: (u32, u32),
    /// Up to where the objects go.
    objects: (usize, f64, f64),
    print: spreadsheet::Print,
    areas: Vec<Range>,
    titles: [Option<(u32, u32)>; 2],
    measured: bool,
}
/// Some pages that are printed: their strips down and across, and the number of the first one.
#[derive(Debug)]
struct Printed {
    rows: std::ops::Range<usize>,
    cols: std::ops::Range<usize>,
    first: usize,
    /// Which of them are not, for they are blank.
    blank: Vec<usize>,
}
#[derive(Debug)]
pub(super) struct Pages {
    pub(super) rows: Arc<Strips>,
    pub(super) cols: Arc<Strips>,
    printed: Vec<Printed>,
    total: usize,
    scale: f32,
    wider: f64,
    /// Up to where there is something, if it is not said what to print.
    content: Option<Range>,
    key: Key,
}
impl Pages {
    /// The number of a page, from zero, and whether it is the first of its sheet; none if it is not printed.
    fn number(&self, i: usize, j: usize, across: bool) -> Option<usize> {
        let p = self.printed.iter().find(|p| p.rows.contains(&i) && p.cols.contains(&j))?;
        let (i, j) = (i - p.rows.start, j - p.cols.start);
        let k = if across { i * p.cols.len() + j } else { j * p.rows.len() + i };
        p.blank.binary_search(&k).err().map(|before| p.first + k - before)
    }
}
/// What is under a point out of the cells of a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Margin {
    Header,
    Footer,
    Side,
}

impl SheetView {
    pub fn is_paged(&self) -> bool {
        self.est.get(self.idx).is_some_and(|s| s.paged)
    }
    /// The pages of the sheet in view, once they are known.
    pub(super) fn pages(&self) -> Option<&Pages> {
        self.overlay.pages.as_deref().filter(|p| p.key.sheet == self.idx && self.is_paged())
    }
    /// Sees the sheet by pages, or as always, with the same cell at the top.
    pub fn set_paged(&mut self, on: bool) {
        if on == self.is_paged() || self.est.is_empty() {
            return;
        }
        let Some(h) = self.sheet() else { return };
        let (origin, panes) = (self.origin(self.idx), self.panes(self.idx));
        self.overlay.pages = None;
        let s = &mut self.est[self.idx];
        s.panes = panes;
        s.paged = on;
        s.place(&h, origin);
        if on {
            self.show_breaks(false);
        }
        self.clamp_scroll();
    }
    /// Another sheet, or another version of this one, is about to be seen: the place is kept by its cell.
    pub(super) fn settle(&mut self) {
        if self.pages().is_some() {
            let at = self.origin(self.idx);
            self.est[self.idx].to = Some(at);
        }
    }
    /// The first cell in view of a sheet, of those that scroll; of the top left pane, if there are several.
    pub(super) fn origin(&self, i: usize) -> (u32, u32) {
        let (h, s) = (&self.workbook.sheets[i], &self.est[i]);
        match self.pages().filter(|_| i == self.idx) {
            _ if !s.paged => {
                let (y, x) = s.first(h);
                (h.height.index(y + h.height.pos(h.frozen.0), MAX_ROWS), h.width.index(x + h.width.pos(h.frozen.1), MAX_COLS))
            }
            Some(p) if s.to.is_none() => (h.height.index(p.rows.sheet(s.y), MAX_ROWS), h.width.index(p.cols.sheet(s.x), MAX_COLS)),
            _ => s.to.unwrap_or((0, 0)),
        }
    }
    /// Works out the pages, if something they depend on has changed.
    pub(super) fn lay_pages(&mut self, h: &Arc<Sheet>, f: &mut Fonts) {
        let known = self.pages().is_some() && self.est[self.idx].to.is_none();
        if !self.is_paged() || known && !self.overlay.stale {
            return;
        }
        let (areas, rows) = self.workbook.print_area(self.idx);
        let key = Key {
            sheet: self.idx,
            axes: (h.height.stamp(), h.width.stamp()),
            used: h.used,
            objects: h.objects.iter().filter(|o| !o.hidden).fold((h.objects.iter().filter(|o| !o.hidden).count() + h.controls.len() + if h.print.notes_in_place { h.visible_notes.len() } else { 0 }, 0., 0.), |k, o| (k.0, ends(o.anchor, h, false, 1.).1.max(k.1), ends(o.anchor, h, true, 1.).1.max(k.2))),
            print: h.print.clone(),
            areas,
            titles: [rows, self.workbook.repeated_columns(self.idx)],
            measured: self.workbook.measured,
        };
        self.overlay.stale = false;
        // Where a large sheet ends is only looked for again when it can be seen that it has changed.
        let many = h.used.0 as u64 * h.used.1 as u64 > MANY_CELLS;
        if known && (many || !key.areas.is_empty()) && self.overlay.pages.as_ref().is_some_and(|p| p.key == key) {
            return;
        }
        let wider = self.on_print(f);
        let mut on_paper = h.clone();
        if h.leaves_out() {
            Arc::make_mut(&mut on_paper).on_paper();
        }
        // One with more rows, or columns, goes on to there: the rest was already looked at.
        let grown = known.then(|| self.overlay.pages.as_ref()).flatten().and_then(|p| {
            let (used, more) = (p.key.used, h.used.0 >= p.key.used.0 && h.used.1 >= p.key.used.1);
            let same = many && more && p.key.objects == key.objects && p.key.print.without == key.print.without && p.key.areas.is_empty() && key.areas.is_empty();
            let end = |now: u32, before: u32, end: u32| if now > before { now - 1 } else { end };
            p.content.filter(|_| same).map(|r| Range { f1: end(h.used.0, used.0, r.f1), c1: end(h.used.1, used.1, r.c1), ..r })
        });
        // If only what is in the cells has changed, the cuts are where they were.
        let cut = self.overlay.pages.as_ref().filter(|p| {
            known && p.wider == wider && key.areas.is_empty() && key.print.fit.is_none()
                && p.key == Key { used: p.key.used, objects: p.key.objects, ..key.clone() }
        }).map(|p| (p.rows.clone(), p.cols.clone()));
        let (scale, there) = if cut.is_some() {
            let r = grown.or_else(|| self.content_range(&on_paper, f, false, wider));
            (h.print.scale, r.into_iter().collect::<Vec<_>>())
        } else {
            let l = self.page_layout(&on_paper, grown, wider, f);
            l.map_or((if h.print.fit.is_some() { 1. } else { h.print.scale }, vec![]), |l| (l.scale, l.areas.into_iter().map(|a| a.0).collect()))
        };
        let content = there.first().copied().filter(|_| key.areas.is_empty());
        let (im, z) = (&h.print, scale as f64 * 0.75);
        let (across, down) = (|x: f32| x as f64 / z / wider, |y: f32| y as f64 / z);
        // Each range that was asked for begins a page, and so does what comes after it. When it is only up to
        // where there is something, the page goes on with the empty cells that fit.
        let asked: &[_] = if key.areas.is_empty() { &[] } else { &there };
        let edges = |max: u32, of: fn(&Range) -> [u32; 2]| {
            let mut v: Vec<u32> = [0, max].into_iter().chain(asked.iter().take(MAX_AREAS).flat_map(of)).filter(|x| *x <= max).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        let strips = |rows: bool| {
            let v = if rows { edges(MAX_ROWS, |r| [r.f0, r.f1 + 1]) } else { edges(MAX_COLS, |r| [r.c0, r.c1 + 1]) };
            let cut = v.windows(2).flat_map(|w| self.cut_axis(h, rows, (w[0], w[1] - 1), key.titles[usize::from(!rows)], (scale, wider), usize::MAX)).collect::<Vec<_>>();
            if rows {
                Strips::new(&h.height, cut.into_iter(), (down(im.margin[2]), down(im.margin[3])), down(im.paper.1))
            } else {
                Strips::new(&h.width, cut.into_iter(), (across(im.margin[0]), across(im.margin[1])), across(im.paper.0))
            }
        };
        let (rows, cols) = cut.unwrap_or_else(|| (Arc::new(strips(true)), Arc::new(strips(false))));
        let mut total = 0;
        let mut printed = vec![];
        for r in &there {
            let mut p = Printed { rows: rows.at(r.f0)..rows.at(r.f1 + 1), cols: cols.at(r.c0)..cols.at(r.c1 + 1), first: total, blank: vec![] };
            let count = p.rows.len() * p.cols.len();
            if count <= MANY_PAGES {
                let page = |k: usize| {
                    let (i, j) = if on_paper.print.across { (k / p.cols.len(), k % p.cols.len()) } else { (k % p.rows.len(), k / p.rows.len()) };
                    let (r, c) = (&rows.0[p.rows.start + i], &cols.0[p.cols.start + j]);
                    Range { f0: r.first, c0: c.first, f1: r.last, c1: c.last }
                };
                let v: Vec<Range> = (0..count).map(page).collect();
                p.blank = self.blank_pages(&on_paper, &v, key.titles, scale * 0.75, wider, f);
            }
            total += count - p.blank.len();
            printed.push(p);
        }
        // With nothing in the sheet, what is written will go on the first one.
        if total == 0 {
            (total, printed) = (1, vec![Printed { rows: 0..1, cols: 0..1, first: 0, blank: vec![] }]);
        }
        self.overlay.pages = Some(Arc::new(Pages { rows, cols, printed, total, scale, wider, content, key }));
        let s = &mut self.est[self.idx];
        if let (Some(to), Some(p)) = (s.to.take(), &self.overlay.pages) {
            // From the beginning, with its margins.
            s.x = if to.1 == 0 { 0. } else { p.cols.start(h.width.pos(to.1)) };
            s.y = if to.0 == 0 { 0. } else { p.rows.start(h.height.pos(to.0)) };
        }
        let reveal = std::mem::take(&mut s.reveal);
        self.clamp_scroll();
        if reveal {
            self.scroll_to_cursor(true);
        }
    }
    #[cfg(test)]
    pub fn page_numbers(&self) -> [usize; 2] {
        let p = self.pages().unwrap();
        [p.number(0, 0, false).map_or(0, |n| n + 1), p.total]
    }
    /// The cells of each page that is printed, in order.
    #[cfg(test)]
    pub fn page_ranges(&self) -> Vec<Range> {
        let (p, across) = (self.pages().unwrap(), self.sheet().unwrap().print.across);
        let mut v = vec![];
        for q in &p.printed {
            for (i, j) in q.rows.clone().flat_map(|i| q.cols.clone().map(move |j| (i, j))) {
                let (r, c) = (&p.rows.0[i], &p.cols.0[j]);
                v.extend(p.number(i, j, across).map(|n| (n, Range { f0: r.first, c0: c.first, f1: r.last, c1: c.last })));
            }
        }
        v.sort_by_key(|x| x.0);
        v.into_iter().map(|x| x.1).collect()
    }
    /// What is there when it is not a cell: the edges of the pages.
    pub fn margin_at(&self, x: f32, y: f32) -> Option<Margin> {
        let p = self.pages()?;
        let [a, b, w, t] = self.body();
        if !inside([a, b, w, t], x, y) {
            return None;
        }
        let (z, s) = (self.zoom() as f64, &self.est[self.idx]);
        let (qx, qy) = (s.x + (x - a) as f64 / z, s.y + (y - b) as f64 / z);
        let near = |v: &Strips, q: f64| v.0.partition_point(|s| s.paper <= q).checked_sub(1);
        let (Some(i), Some(j)) = (near(&p.rows, qy), near(&p.cols, qx)) else { return Some(Margin::Side) };
        let (r, c) = (&p.rows.0[i], &p.cols.0[j]);
        let paper = qy < r.paper + r.whole && qx < c.paper + c.whole;
        Some(match () {
            _ if (r.at..=r.at + r.len).contains(&qy) && (c.at..=c.at + c.len).contains(&qx) => return None,
            _ if paper && qy < r.at => Margin::Header,
            _ if paper && qy >= r.paper + r.whole - (r.at - r.paper).min(r.whole - r.len - (r.at - r.paper)) => Margin::Footer,
            _ => Margin::Side,
        })
    }
    /// How far a point is from another one in the sheet, as pixels of the screen: the gap between two
    /// pages does not count.
    pub fn moved(&self, a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
        let there = |p: (f32, f32)| self.sheet_point(p.0, p.1);
        match (self.pages(), there(a), there(b)) {
            (Some(_), Some(a), Some(b)) => (((b.0 - a.0) * self.zoom() as f64) as f32, ((b.1 - a.1) * self.zoom() as f64) as f32),
            _ => (b.0 - a.0, b.1 - a.1),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_pages(&mut self, h: &Arc<Sheet>, l: &mut Canvas, p: &mut Painter, f: &mut Fonts, t: &Theme) {
        let Some(pages) = self.overlay.pages.clone() else { return };
        let g = self.geo(h);
        let (z, e) = (g.z as f64, self.e);
        let s = self.est[self.idx].clone();
        let [ax, ay, aw, ah] = self.area;
        let (ox, oy, w, t_all) = (ax + g.header.0, ay + g.header.1, aw - g.header.0, ah - g.header.1);
        let mut o = vec![Command::Clip { x: ax, y: ay, w: aw, h: ah }, Command::Rect { x: ax, y: ay, w: aw, h: ah, color: t.workspace }];
        if w <= 0. || t_all <= 0. {
            return;
        }
        let red = |v: f64| ((v * e as f64).round() / e as f64) as f32;
        let px = 1. / e;
        // Along the screen: from the strip, what is seen of it, and where its paper and its cells are.
        struct Seen {
            k: usize,
            spans: Spans,
            paper: (f32, f32),
            /// Its cells, cut to the window.
            pane: (f32, f32),
            from: f64,
            at: f64,
        }
        let look = |axis: &Axis, v: &Strips, scroll: f64, begin: f32, room: f32| -> Vec<Seen> {
            let to = |q: f64| red(begin as f64 + (q - scroll) * z);
            let one = |k: usize| {
                let c = &v.0[k];
                let (a, b) = (to(c.at).max(begin), to(c.at + c.len).min(begin + room));
                let from = c.from + (scroll - c.at).clamp(0., c.len);
                let len = (scroll + room as f64 / z - c.at).clamp(0., c.len) + c.from - from;
                let spans = if b > a { visible(axis, from, len, c.last + 1) } else { vec![] };
                Seen { k, spans, paper: (to(c.paper), to(c.paper + c.whole) - to(c.paper)), pane: (a, (b - a).max(0.)), from: c.from, at: begin as f64 + (c.at - scroll) * z }
            };
            v.in_view(scroll, room as f64 / z).map(one).collect()
        };
        let rows = look(&h.height, &pages.rows, s.y, oy, t_all);
        let cols = look(&h.width, &pages.cols, s.x, ox, w);
        let mut heads = vec![];
        for r in &rows {
            for c in &cols {
                let sheet = [c.paper.0, r.paper.0, c.paper.1, r.paper.1];
                o.push(Command::Rect { x: sheet[0], y: sheet[1], w: sheet[2], h: sheet[3], color: 0xFFFFFF });
                if !r.spans.is_empty() && !c.spans.is_empty() {
                    // The lines at the edge of the cells go half to each side of it.
                    o.push(Command::Clip { x: c.pane.0 - px, y: r.pane.0 - px, w: c.pane.1 + 2. * px, h: r.pane.1 + 2. * px });
                    self.area(h, &r.spans, &c.spans, &|p| red(c.at + (p - c.from) * z), &|p| red(r.at + (p - r.from) * z), g.z, f, &mut o, t);
                    o.push(Command::EndClip);
                }
                match pages.number(r.k, c.k, h.print.across) {
                    Some(n) => heads.push((n, sheet)),
                    // It is not printed.
                    None => o.push(Command::Overlay { x: sheet[0], y: sheet[1], w: sheet[2], h: sheet[3], color: 0x808890, alpha: 0.28 }),
                }
                o.extend(frame(sheet[0], sheet[1], sheet[2], sheet[3], px, 0xAEB3BA));
            }
        }
        o.push(Command::EndClip);
        if h.rtl {
            mirror::commands(&mut o, self.area);
        }
        p.paint(l, &o, e, 0., 0.);
        // From points of the paper to the screen.
        let u = (g.z as f64 / (pages.scale as f64 * 0.75)) as f32;
        if u > 0.15 && (!h.print.header.is_empty() || !h.print.footer.is_empty() || h.print.first.is_some() || h.print.even.is_some()) {
            let (body, (date, time)) = (self.seen([ox, oy, w, t_all]), pages::clock());
            let mut im = h.print.clone();
            (im.paper.0, im.margin[0], im.margin[1]) = (im.paper.0 / pages.wider as f32, im.margin[0] / pages.wider as f32, im.margin[1] / pages.wider as f32);
            let begin = im.first_page.unwrap_or(1).max(1) as usize;
            for (n, sheet) in heads {
                let [x, y, ..] = self.seen(sheet);
                let mut v = vec![Command::Clip { x: (body[0] - x) / u, y: (body[1] - y) / u, w: body[2] / u, h: body[3] / u }];
                let fields = spreadsheet::header_footer::Fields { page: begin + n, pages: pages.total, date: &date, time: &time, file: &self.overlay.file, sheet: &h.name };
                pages::letterhead(&self.workbook.styles, &im, &fields, n == 0, pages.scale * 0.75, f, &mut v);
                v.push(Command::EndClip);
                p.paint(l, &v, e * u, x * e, y * e);
            }
        }
        // Over them all, the letters and the numbers.
        let mut o = vec![Command::Clip { x: ax, y: ay, w: aw, h: ah }];
        let bands = |v: Vec<Seen>| v.into_iter().map(|c| Band { spans: c.spans, from: c.from, at: c.at, z, e, pane: c.pane }).collect::<Vec<_>>();
        let (row_bands, col_bands) = (bands(rows), bands(cols));
        if h.headers {
            self.headers(&g, &s, &row_bands, &col_bands, f, &mut o, t);
        }
        self.paint_outline(h, &g, &row_bands, &col_bands, f, &mut o, t);
        o.push(Command::EndClip);
        if h.rtl {
            mirror::commands(&mut o, self.area);
            self.mirror_buttons();
        }
        p.paint(l, &o, e, 0., 0.);
    }
}
