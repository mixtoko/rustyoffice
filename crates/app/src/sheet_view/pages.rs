//! The pages of a workbook, worked out all at once but drawn when they are asked for: a sheet of
//! 100,000 rows has thousands of them, and drawn they take some 80 KB each.
use super::*;
use layout::{Page, PageList};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// More makes no sense on paper, and this avoids filling up memory.
const MAX_PAGES: usize = 20_000;
/// Blank pages drawn to find out that they are: enough for a sheet with odd things down to its end.
const MAX_BLANK: usize = 4 * MAX_PAGES;
/// Pages drawn at a time by the thread that goes ahead, and how many of those wait to be read.
const BATCH: usize = 16;
const BATCHES: usize = 4;
/// Cells looked at to tell that a page is not blank before drawing it to find out.
const GLANCE: usize = 64;

/// Where a page comes from.
struct Planned {
    sheet: usize,
    range: Range,
    /// Title rows and columns repeated on it.
    titles: (Option<(u32, u32)>, Option<(u32, u32)>),
    /// Points per sheet pixel.
    z: f32,
    /// Where it starts in a row or a column larger than the paper.
    part: Option<(f64, f64)>,
    /// The number printed on it, and whether it is the first of its sheet.
    number: usize,
    first: bool,
    /// The only page of a workbook with nothing in it: just its header and footer.
    blank: bool,
    /// Instead of cells, this part of the comments.
    comments: Vec<CommentLine>,
}
/// A line of a page of comments: which cell it is of, in its first one, and how far down it goes.
struct CommentLine {
    cell: Option<(u32, u32)>,
    y: f32,
    text: String,
}
/// Size of the letters of the comments, height of their lines, and room for the names of the cells.
const COMMENT: (f32, f32, f32) = (10., 13., 60.);
/// What draws, one page at a time.
struct Artist {
    view: SheetView,
    fonts: Fonts,
}
struct Inner {
    plan: Vec<Planned>,
    workbook: Workbook,
    file: String,
    /// When it is printed, the same on every page.
    date: String,
    time: String,
    artist: Mutex<Artist>,
}
/// Pages that a thread draws before they are asked for, in that order.
struct Ahead {
    order: VecDeque<usize>,
    ready: VecDeque<Page>,
    batches: Receiver<Vec<Page>>,
}
pub struct SheetPages {
    inner: Arc<Inner>,
    ahead: Mutex<Option<Ahead>>,
    /// Sheets with their first page.
    pub first: Vec<(usize, usize)>,
    /// There were more than are made.
    pub cut: bool,
}

/// What a panic left half done is only caches: the next page starts from scratch.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl SheetPages {
    /// Pages of the requested sheets. `only` replaces the print area of the first one (printing
    /// the selection).
    pub fn new(mut workbook: Workbook, edited: bool, sheets: &[usize], file: &str, cancel: &AtomicBool, mut only: Option<Range>) -> SheetPages {
        workbook.on_paper();
        let mut view = SheetView::fresh(workbook.clone());
        (view.paper, view.edited) = (true, edited);
        // Thin line of three quarters of a point.
        view.e = 96. / 72.;
        let mut fonts = Fonts::default();
        view.wider = view.on_print(&mut fonts);
        let mut artist = Artist { view, fonts };
        let (mut plan, mut first) = (vec![], vec![]);
        let selection = only.is_some();
        let mut cut = false;
        for i in sheets {
            if cancel.load(Relaxed) || plan.len() >= MAX_PAGES {
                break;
            }
            artist.view.go_to_sheet(*i);
            first.push((*i, plan.len()));
            cut |= artist.plan(*i, &mut plan, cancel, only.take());
            if !selection {
                artist.plan_comments(*i, &mut plan, cancel);
            }
        }
        // A workbook with nothing in it still prints one page, with the header of its first sheet.
        if let (true, false, Some((sheet, _))) = (plan.is_empty(), selection || cancel.load(Relaxed), first.first().copied()) {
            plan.push(Planned { sheet, range: Range { f0: 0, c0: 0, f1: 0, c1: 0 }, titles: (None, None), z: 0.75, part: None, number: 0, first: false, blank: true, comments: vec![] });
            first.iter_mut().skip(1).for_each(|x| x.1 = 1);
        }
        // Numbered one sheet after another.
        let mut number = 0;
        for (n, (sheet, from)) in first.iter().enumerate() {
            let Some(h) = workbook.sheets.get(*sheet) else { continue };
            let to = first.get(n + 1).map_or(plan.len(), |x| x.1);
            if let Some(k) = h.print.first_page {
                number = k as usize - 1;
            }
            for (i, p) in plan[*from..to].iter_mut().enumerate() {
                number += 1;
                (p.number, p.first) = (number, i == 0);
            }
        }
        cut |= plan.len() >= MAX_PAGES;
        let (date, time) = clock();
        let inner = Inner { plan, workbook, file: file.to_string(), date, time, artist: Mutex::new(artist) };
        SheetPages { inner: Arc::new(inner), ahead: Mutex::new(None), first, cut }
    }
    #[cfg(test)]
    pub fn ranges(&self) -> Vec<Range> {
        self.inner.plan.iter().map(|p| p.range).collect()
    }
    /// Asking for them in another order is slower and nothing else.
    fn draw_ahead(&self, order: Vec<usize>) {
        let (tx, batches) = sync_channel(BATCHES);
        let (inner, list) = (self.inner.clone(), order.clone());
        let draw = move || {
            for c in list.chunks(BATCH) {
                let v = {
                    let mut a = lock(&inner.artist);
                    c.iter().map(|i| inner.draw(&mut a, *i).unwrap_or_default()).collect()
                };
                // Nobody waits for them any more.
                if tx.send(v).is_err() {
                    return;
                }
            }
        };
        // Without a thread the pages are drawn as they are asked for.
        if order.len() > 1 && std::thread::Builder::new().name("pages".into()).stack_size(16 << 20).spawn(draw).is_ok() {
            *lock(&self.ahead) = Some(Ahead { order: order.into(), ready: VecDeque::new(), batches });
        }
    }
    fn from_ahead(&self, i: usize) -> Option<Page> {
        let mut g = lock(&self.ahead);
        let a = g.as_mut().filter(|a| a.order.front() == Some(&i))?;
        if a.ready.is_empty() {
            match a.batches.recv() {
                Ok(v) => a.ready = v.into(),
                // The thread found something it could not draw: found out again here, where it is reported.
                Err(_) => {
                    *g = None;
                    return None;
                }
            }
        }
        a.order.pop_front();
        a.ready.pop_front()
    }
}
impl PageList for SheetPages {
    fn len(&self) -> usize {
        self.inner.plan.len()
    }
    fn size(&self, i: usize) -> Option<(f32, f32)> {
        let p = self.inner.plan.get(i)?;
        self.inner.workbook.sheets.get(p.sheet).map(|h| h.print.paper)
    }
    fn page(&self, i: usize) -> Option<Cow<'_, Page>> {
        self.from_ahead(i).or_else(|| self.inner.draw(&mut lock(&self.inner.artist), i)).map(Cow::Owned)
    }
    fn go_ahead(&self, order: Vec<usize>) {
        self.draw_ahead(order);
    }
}

impl Inner {
    fn draw(&self, a: &mut Artist, i: usize) -> Option<Page> {
        let p = self.plan.get(i)?;
        if a.view.idx != p.sheet {
            a.view.go_to_sheet(p.sheet);
        }
        let h = a.view.sheet()?;
        let mut page = if !p.comments.is_empty() {
            comments_page(&h, &p.comments, &mut a.fonts)
        } else if p.blank {
            Page { width: h.print.paper.0, height: h.print.paper.1, ..Default::default() }
        } else {
            a.view.on_paper_from(&h, &h.print, p.range, p.titles, p.z, p.part, &mut a.fonts)
        };
        // Only title rows and columns are looked at again on other pages.
        if a.view.effects.len() > 20_000 {
            a.view.effects.clear();
        }
        self.header_footer(p, &h, &mut page, &mut a.fonts);
        Some(page)
    }
    fn header_footer(&self, p: &Planned, h: &Sheet, page: &mut Page, f: &mut Fonts) {
        let fields = spreadsheet::header_footer::Fields { page: p.number, pages: self.plan.len(), date: &self.date, time: &self.time, file: &self.file, sheet: &h.name };
        letterhead(&self.workbook.styles, &h.print, &fields, p.first, p.z, f, &mut page.commands);
    }
}
/// The date and the time, as headers and footers say them.
pub(super) fn clock() -> (String, String) {
    let (now, local) = (spreadsheet::eval::now(false), |v: f64, id: u32| ooxml::format::Format::builtin(id).number(v, false).text);
    (local(now, 14), local(now, 20))
}
/// The header and the footer of a page of the paper that `im` says, at the scale `z`. The first one is
/// that of its sheet.
pub(super) fn letterhead(styles: &spreadsheet::styles::Styles, im: &spreadsheet::Print, fields: &spreadsheet::header_footer::Fields, first: bool, z: f32, f: &mut Fonts, o: &mut Vec<Command>) {
    // The first one is that of each sheet; even or odd, by its number.
    let (header, footer) = im.header_footer(first, fields.page);
    let kind = if first && im.first.is_some() { 2 } else { usize::from(im.even.is_some() && fields.page.is_multiple_of(2)) };
    // Smaller or larger with the page.
    let scale = if im.header_unscaled { 1. } else { z / 0.75 };
    let usual = styles.font(styles.style(0)).name.to_string();
    for (s, foot) in [(header, false), (footer, true)] {
        for (k, runs) in spreadsheet::header_footer::printed_runs(s, fields).into_iter().enumerate() {
            let logo = im.logos.get(spreadsheet::logos::place(kind, foot, k)).filter(|_| runs.iter().any(|r| r.picture));
            if logo.is_none() && runs.iter().all(|r| r.text.trim().is_empty()) {
                continue;
            }
            // Shaped and by lines: height, width and pieces of each one.
            let mut lines: Vec<(f32, f32, Vec<_>)> = vec![];
            // The picture: its line, and how far in it.
            let mut picture = None;
            // What would go out of the paper goes on in the next line.
            let room = (im.paper.0 - im.margin[0] - im.margin[1]).max(72.);
            for r in &runs {
                if let (true, Some(g)) = (r.picture, logo) {
                    if lines.is_empty() {
                        lines.push((0., 0., vec![]));
                    }
                    let n = lines.len() - 1;
                    let size = (g.size.0 * scale, g.size.1 * scale);
                    picture = Some((n, lines[n].1, g, size));
                    lines[n].1 += size.0;
                }
                if r.text.is_empty() {
                    continue;
                }
                let size = r.size.unwrap_or(10.) * scale;
                let face = f.find(r.font.as_deref().unwrap_or(&usual), r.bold, r.italic);
                for (j, l) in r.text.split('\n').enumerate() {
                    if j > 0 || lines.is_empty() {
                        lines.push((size, 0., vec![]));
                    }
                    let l = l.trim_end_matches('\r');
                    let shape = f.shape_text(&face, l);
                    let before = lines.last().map_or(0., |l| l.1);
                    let parts = if before + shape.width * size <= room {
                        vec![shape]
                    } else {
                        if before > 0. {
                            lines.push((size, 0., vec![]));
                        }
                        let starts = crate::ui::wrap_text(f, &face, l, room, size);
                        let ends = starts.iter().skip(1).copied().chain([l.len()]);
                        starts.iter().zip(ends).take(50).map(|(a, b)| f.shape_text(&face, l[*a..b].trim_end())).collect()
                    };
                    for (n, shape) in parts.into_iter().enumerate() {
                        if n > 0 {
                            lines.push((size, 0., vec![]));
                        }
                        let line = lines.last_mut().expect("just added");
                        let x = line.1;
                        line.0 = line.0.max(size);
                        line.1 += shape.width * size;
                        line.2.push((x, size, r, shape));
                    }
                }
            }
            lines.truncate(50);
            // The header hangs from its margin and the footer stands on its own.
            // A picture stands on the line of the text, and makes room for itself above it.
            let above = |n: usize, height: f32| picture.filter(|g| g.0 == n).map_or(0., |g| (g.3.1 - height * 0.8).max(0.));
            let mut y = if foot { im.paper.1 - im.margin[5] - lines.iter().enumerate().map(|(n, l)| l.0 * 1.2 + above(n, l.0)).sum::<f32>() } else { im.margin[4] - lines[0].0 * 0.4 };
            for (n, (height, wide, pieces)) in lines.into_iter().enumerate() {
                y += height * 1.2 + above(n, height);
                let x0 = match k {
                    0 => im.margin[0],
                    1 => (im.paper.0 - wide) / 2.,
                    _ => im.paper.0 - im.margin[1] - wide,
                };
                if let Some((_, x, g, (w, h))) = picture.filter(|g| g.0 == n) {
                    o.push(Command::Image { x: x0 + x, y: y - h, w, h, data: g.data.clone(), clip: [0.; 4] });
                }
                for (x, size, r, shape) in pieces {
                    let (color, x, w) = (r.color.unwrap_or(0), x0 + x, shape.width * size);
                    o.push(Command::Text { x, y, size, color, shape, rotation: 0. });
                    if r.underline {
                        o.push(Command::Rect { x, y: y + size * 0.1, w, h: size * 0.06, color });
                    }
                }
            }
        }
    }
}

fn comments_page(h: &Sheet, lines: &[CommentLine], f: &mut Fonts) -> Page {
    let im = &h.print;
    let mut p = Page { width: im.paper.0, height: im.paper.1, ..Default::default() };
    let (usual, bold) = (f.find("Carlito", false, false), f.find("Carlito", true, false));
    for l in lines {
        let mut put = |x: f32, face, t: &str| {
            let shape = f.shape_text(face, t);
            p.commands.push(Command::Text { x: im.margin[0] + x, y: im.margin[2] + l.y, size: COMMENT.0, color: 0, shape, rotation: 0. });
        };
        if let Some((row, col)) = l.cell {
            put(0., &bold, &spreadsheet::r1c1::name(Range::single(row, col)));
        }
        put(COMMENT.2, &usual, &l.text);
    }
    if h.rtl {
        super::mirror::page(&mut p, (im.margin[0], im.margin[1]));
    }
    p
}

impl Artist {
    /// Those of the cells that are printed, one below another, if the sheet asks for them.
    fn plan_comments(&mut self, sheet: usize, plan: &mut Vec<Planned>, cancel: &AtomicBool) {
        let Some(h) = self.view.sheet().filter(|h| h.print.comments) else { return };
        let areas = self.view.workbook.print_area(sheet).0;
        let printed = |f: u32, c: u32| h.height.size(f) > 0. && h.width.size(c) > 0. && (areas.is_empty() || areas.iter().any(|r| r.contains(f, c)));
        let im = &h.print;
        let (wide, tall) = ((im.paper.0 - im.margin[0] - im.margin[1] - COMMENT.2).max(50.), (im.paper.1 - im.margin[2] - im.margin[3]).max(50.));
        let face = self.fonts.find("Carlito", false, false);
        let new = |comments| Planned { sheet, range: Range { f0: 0, c0: 0, f1: 0, c1: 0 }, titles: (None, None), z: 0.75, part: None, number: 0, first: false, blank: false, comments };
        let (mut lines, mut y) = (vec![], 0.);
        for (cell, text) in h.comments.iter().filter(|c| printed(c.0 .0, c.0 .1)) {
            let text = text.trim_end().replace('\r', "").replace('\t', "    ");
            let starts = crate::ui::wrap_text(&mut self.fonts, &face, &text, wide, COMMENT.0);
            for (n, a) in starts.iter().enumerate() {
                if y + COMMENT.1 > tall && !lines.is_empty() {
                    if plan.len() + 1 >= MAX_PAGES || cancel.load(Relaxed) {
                        return;
                    }
                    plan.push(new(std::mem::take(&mut lines)));
                    y = 0.;
                }
                y += COMMENT.1;
                let line = text[*a..starts.get(n + 1).map_or(text.len(), |b| *b)].trim_end().to_string();
                lines.push(CommentLine { cell: (n == 0).then_some(*cell), y, text: line });
            }
            y += COMMENT.1 / 2.;
        }
        if !lines.is_empty() && plan.len() < MAX_PAGES {
            plan.push(new(lines));
        }
    }
    /// The pages of the sheet in view. Whether it gave up before the end.
    fn plan(&mut self, sheet: usize, plan: &mut Vec<Planned>, cancel: &AtomicBool, only: Option<Range>) -> bool {
        let Some(h) = self.view.sheet() else { return false };
        let titles = self.view.workbook.print_area(sheet).1;
        let title_cols = self.view.workbook.repeated_columns(sheet);
        let Some(overlay::PageLayout { areas, scale: k }) = self.view.page_layout(&h, only, self.view.wider, &mut self.fonts) else { return false };
        let z = k * 0.75;
        // A page with nothing but backgrounds is not printed, as in LibreOffice.
        let solid = self.view.solid_range(&h, &mut self.fonts);
        let used = solid.and_then(|_| rows_that_show(&self.view.workbook, &h, &self.view.beyond(&h, self.view.wider, &mut self.fonts)));
        let mut blank = 0;
        for (_, mut rows, cols) in areas {
            if let Some(v) = &used {
                rows.retain(|r| v.get(v.partition_point(|x| x.1 < r.0)).is_some_and(|x| x.0 <= r.1));
            }
            let (rows, cols) = (&rows, &cols);
            let (outer, inner) = if h.print.across { (rows, cols) } else { (cols, rows) };
            for a in outer {
                for b in inner {
                    let ((f0, f1), (c0, c1)) = if h.print.across { (a, b) } else { (b, a) };
                    if plan.len() >= MAX_PAGES || blank >= MAX_BLANK || cancel.load(Relaxed) {
                        return true;
                    }
                    let range = Range { f0: *f0, c0: *c0, f1: *f1, c1: *c1 };
                    let titles = SheetView::titles_on(&h, range, (titles, title_cols), (k, self.view.wider));
                    if out_of(solid, range) {
                        continue;
                    }
                    let parts = SheetView::parts_of(&h, range, (k, self.view.wider));
                    if parts.len() > 1 {
                        for part in parts {
                            if plan.len() < MAX_PAGES && self.view.prints_part(&h, range, titles, z, part, &mut self.fonts) {
                                plan.push(Planned { sheet, range, titles, z, part: Some(part), number: 0, first: false, blank: false, comments: vec![] });
                            }
                        }
                        continue;
                    }
                    // Pages that would be blank are not used.
                    if self.view.prints(&h, range, titles, z, solid, &mut self.fonts) {
                        plan.push(Planned { sheet, range, titles, z, part: None, number: 0, first: false, blank: false, comments: vec![] });
                    } else {
                        blank += 1;
                    }
                }
            }
        }
        false
    }
}

/// Up to where there is more than backgrounds; the outer `None` when it does not matter.
type Solid = Option<Option<Range>>;
fn out_of(solid: Solid, r: Range) -> bool {
    solid.is_some_and(|s| s.is_none_or(|s| r.f0 > s.f1 || r.c0 > s.c1))
}
impl SheetView {
    fn solid_range(&self, h: &Arc<Sheet>, f: &mut Fonts) -> Solid {
        (!h.print.gridlines && !h.print.headings).then(|| self.content_range(h, f, true, self.wider))
    }
    /// Whether a page has something to print.
    fn prints(&mut self, h: &Arc<Sheet>, range: Range, titles: (Option<(u32, u32)>, Option<(u32, u32)>), z: f32, solid: Solid, f: &mut Fonts) -> bool {
        shows_something(&self.workbook, h, range, &self.lookups) || {
            let background = solid.is_some() && !has_solid(&self.workbook, h, range, self.wider, &self.beyond(h, self.wider, f));
            let titles = if background { (None, None) } else { titles };
            let p = self.on_paper(h, range, titles, z, f);
            p.commands.iter().any(|o| !matches!(o, Command::Clip { .. } | Command::EndClip) && !(background && matches!(o, Command::Rect { .. })))
        }
    }
    /// The same for a part of a row or a column larger than the paper.
    fn prints_part(&mut self, h: &Arc<Sheet>, range: Range, titles: (Option<(u32, u32)>, Option<(u32, u32)>), z: f32, part: (f64, f64), f: &mut Fonts) -> bool {
        let background = !h.print.gridlines && !h.print.headings;
        let titles = if background { (None, None) } else { titles };
        let p = self.on_paper_from(h, &h.print, range, titles, z, Some(part), f);
        p.commands.iter().any(|o| !matches!(o, Command::Clip { .. } | Command::EndClip) && !(background && matches!(o, Command::Rect { .. })))
    }
    /// Which of these pages, in the order they are printed, are not, for they would be blank.
    pub(super) fn blank_pages(&self, h: &Arc<Sheet>, pages: &[Range], titles: [Option<(u32, u32)>; 2], z: f32, wider: f64, f: &mut Fonts) -> Vec<usize> {
        // Those with a doubt are drawn, in a view of their own: this one keeps what is on the screen.
        let mut paper: Option<(SheetView, Arc<Sheet>)> = None;
        let mut blank = |r: Range| {
            if shows_something(&self.workbook, h, r, &self.lookups) {
                return false;
            }
            let (v, h) = paper.get_or_insert_with(|| {
                let mut l = self.workbook.clone();
                l.on_paper();
                let mut v = SheetView::fresh(l);
                (v.paper, v.edited, v.wider, v.e) = (true, self.edited, wider, 96. / 72.);
                v.go_to_sheet(self.idx);
                let h = v.sheet().unwrap_or_else(|| h.clone());
                (v, h)
            });
            // Where the last thing is would only save drawing some of them, and costs more to find.
            let solid = (!h.print.gridlines && !h.print.headings).then_some(Some(r));
            !v.prints(h, r, SheetView::titles_on(h, r, (titles[0], titles[1]), (z / 0.75, wider)), z, solid, f)
        };
        pages.iter().enumerate().filter(|p| blank(*p.1)).map(|p| p.0).collect()
    }
}

/// The rows, in stretches, that may have something else than backgrounds. The pages out of them are
/// blank for sure. `None` if there is no telling.
fn rows_that_show(l: &Workbook, h: &Sheet, beyond: &beyond::Beyond) -> Option<Vec<(u32, u32)>> {
    let mut v = h.rows_that_show(&l.styles)?;
    // What is over the cells, with something to spare for its edges.
    let mut over = |y: f64, end: f64| v.push((h.height.index((y - 50.).max(0.), MAX_ROWS), h.height.index((end + 50.).max(0.), MAX_ROWS)));
    for o in &h.objects {
        let (_, (y0, y1)) = seen_ends(o, h, 1.);
        over(y0, y1);
    }
    for c in h.controls.iter().filter(|c| c.printed) {
        let (y0, y1) = ends(spreadsheet::controls::anchor(c), h, true, 1.);
        over(y0, y1);
    }
    beyond.boxes().for_each(|b| over(b[1], b[1] + b[3]));
    v.sort_unstable();
    v.dedup_by(|b, a| {
        let joined = b.0 <= a.1.saturating_add(1);
        if joined {
            a.1 = a.1.max(b.1);
        }
        joined
    });
    Some(v)
}

/// Whether a stretch has something more than backgrounds: a value, a border or an object.
fn has_solid(l: &Workbook, h: &Sheet, r: Range, wider: f64, beyond: &beyond::Beyond) -> bool {
    let inside = |f0: u32, c0: u32, f1: u32, c1: u32| f0 <= r.f1 && f1 >= r.f0 && c0 <= r.c1 && c1 >= r.c0;
    let boxed = |[x, y, w, a]: [f64; 4]| inside(h.height.index(y.max(0.), MAX_ROWS), h.width.index(x.max(0.), MAX_COLS), h.height.index((y + a).max(0.), MAX_ROWS), h.width.index((x + w).max(0.), MAX_COLS));
    h.in_range(r).any(|(_, c)| {
        let b = l.styles.border(l.styles.style(c.style));
        c.kind != Kind::Blank || [&b.left, &b.right, &b.up, &b.bottom].iter().any(|s| s.is_some())
    }) || h.controls.iter().any(|c| c.printed && boxed(spreadsheet::controls::place(h, c)))
        || h.objects.iter().any(|o| {
            let ((x0, x1), (y0, y1)) = seen_ends(o, h, wider);
            boxed([x0, y0, x1 - x0, y1 - y0])
        })
        || beyond.boxes().any(boxed)
}

/// Whether one of the first cells is sure to be drawn. `false` when it is not known.
fn shows_something(l: &Workbook, h: &Sheet, r: Range, lookups: &spreadsheet::eval::Cache) -> bool {
    // A sheet that hides its zeros has cells with a value that are not seen.
    h.zeros && h.in_range(r).take(GLANCE).any(|(row, c)| {
        let e = l.styles.style(c.style);
        // Room for the margins of the cell, so that the text starts inside the page.
        let seen = h.height.size(row) > 0. && h.width.size(c.col as u32) > 8.;
        let plain = e.rotation == 0 && e.indent == 0 && e.h != HAlign::CenterContinuous;
        seen && plain && c.kind != Kind::Blank && h.merged_at(row, c.col as u32).is_none() && !l.text(h, c).formatted.text.trim().is_empty()
            && (h.conditional.is_empty() || !spreadsheet::conditional::effect_with(l, h, row, c.col as u32, Some(lookups)).is_some_and(|e| e.no_value))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workbook(cells: Vec<(u32, u32, String)>) -> (Workbook, spreadsheet::edit::Editor) {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, cells).unwrap();
        (l, e)
    }
    fn pages(l: &Workbook, sheets: &[usize]) -> SheetPages {
        SheetPages::new(l.clone(), true, sheets, "x", &AtomicBool::new(false), None)
    }
    fn draw(p: &SheetPages, i: usize) -> String {
        format!("{:?}", p.page(i).unwrap().commands)
    }

    /// The comments go after their sheet, only if it asks for them, those of the cells that are printed.
    #[test]
    fn comments_after_the_sheet() {
        let (mut l, mut e) = workbook(vec![(0, 0, "1".into()), (1, 0, "2".into())]);
        e.set_comment(&mut l, 0, (0, 0), Some("uno\ndos".into())).unwrap();
        e.set_comment(&mut l, 0, (5, 27), Some("palabra ".repeat(2000))).unwrap();
        assert_eq!(pages(&l, &[0]).len(), 1);
        use spreadsheet::pages::{PageLook, PageSize};
        e.set_pages(&mut l, 0, PageSize { fit: None, scale: 1., rows: None, cols: None }, PageLook { comments: true, ..Default::default() }).unwrap();
        let texts = |p: &SheetPages, i: usize| p.page(i).unwrap().commands.iter().filter_map(|c| if let Command::Text { x, y, shape, size, .. } = c { Some((*x, *y, x + shape.width * size, shape.text.to_string())) } else { None }).collect::<Vec<_>>();
        let p = pages(&l, &[0]);
        assert!(p.len() > 2, "{}", p.len());
        let v = texts(&p, 1);
        assert_eq!(v.iter().map(|t| &*t.3).take(4).collect::<Vec<_>>(), ["A1", "uno", "dos", "AB6"]);
        let im = l.sheets[0].print.clone();
        let mut words = 0;
        for t in (1..p.len()).flat_map(|i| texts(&p, i)) {
            assert!(t.2 <= im.paper.0 - im.margin[1] + 1. && t.1 <= im.paper.1 - im.margin[3], "{t:?}");
            words += t.3.matches("palabra").count();
        }
        assert_eq!(words, 2000);
        // A selection is printed alone, and the print area leaves the rest out.
        assert_eq!(SheetPages::new(l.clone(), true, &[0], "x", &AtomicBool::new(false), Some(Range { f0: 0, c0: 0, f1: 1, c1: 0 })).len(), 1);
        e.set_print_area(&mut l, 0, Some(Range { f0: 0, c0: 0, f1: 1, c1: 0 })).unwrap();
        assert_eq!(pages(&l, &[0]).len(), 2);
        // Saved in both formats.
        let x = e.bytes(&l).unwrap();
        let ods = odf::sheets::to_xlsx(&odf::sheets::from_xlsx(&x).unwrap().bytes).unwrap().bytes;
        for x in [x, ods] {
            assert!(Workbook::from_package(&mut ooxml::Package::from_bytes(x).unwrap(), &mut |_| {}).unwrap().sheets[0].print.comments);
        }
    }

    /// Pages with only a background do not count, wherever they are; those with borders do.
    #[test]
    fn a_background_alone_takes_no_paper() {
        use spreadsheet::{styles::Stroke, BorderSide, Restyle};
        let of = |look: &dyn Fn(u32) -> Restyle, rows: (u32, u32)| {
            let (mut l, mut e) = workbook(vec![(0, 0, "1".into()), (400, 0, "2".into())]);
            for r in rows.0..rows.1 {
                e.style(&mut l, 0, Range { f0: r, c0: 0, f1: r, c1: 3 }, &|_, _| vec![look(r)]).unwrap();
            }
            pages(&l, &[0]).len()
        };
        let stripes = |r: u32| Restyle::Fill(Some([0xDDEEFF, 0xFFEEDD][r as usize % 2]));
        // The first one and that of the last value, though all are painted.
        assert_eq!(of(&stripes, (1, 1200)), 2);
        let all = of(&|r| Restyle::Border(BorderSide::Down, Some((Stroke::Thin, r))), (1, 390));
        assert!(all > 5, "{all}");
    }

    /// In order with the thread, out of order, and again: always the same page.
    #[test]
    fn the_same_in_any_order() {
        let (l, _) = workbook((0..2000).flat_map(|r| [(r, 0, format!("fila {r}")), (r, 1, r.to_string()), (r, 9, format!("=B{}*2", r + 1))]).collect());
        let p = pages(&l, &[0]);
        let n = p.len();
        assert!(n > 40, "{n}");
        let alone: Vec<String> = (0..n).rev().map(|i| draw(&p, i)).rev().collect();
        p.go_ahead((0..n).collect());
        // One asked for out of turn does not disturb the ones that follow.
        assert_eq!(draw(&p, 5), alone[5]);
        for (i, a) in alone.iter().enumerate() {
            assert_eq!(draw(&p, i), *a, "{i}");
        }
        assert_eq!(draw(&p, 0), alone[0]);
        // Left halfway, the thread ends and lets go of the workbook.
        p.go_ahead((0..n).collect());
        draw(&p, 0);
        let inner = Arc::downgrade(&p.inner);
        drop(p);
        let start = std::time::Instant::now();
        while inner.strong_count() > 0 {
            assert!(start.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// With the whole sheet or whole columns selected, only what is written is printed.
    #[test]
    fn whole_columns_end_where_the_content_does() {
        let (l, _) = workbook(vec![(0, 0, "a".into()), (1, 1, "b".into())]);
        let with = |l: &Workbook, only| SheetPages::new(l.clone(), true, &[0], "x", &AtomicBool::new(false), only);
        let (rows, cols) = (spreadsheet::MAX_ROWS - 1, spreadsheet::MAX_COLS - 1);
        for (f1, c1) in [(rows, cols), (rows, 1), (1, cols)] {
            let p = with(&l, Some(Range { f0: 0, c0: 0, f1, c1 }));
            assert_eq!(p.inner.plan.iter().map(|p| p.range).collect::<Vec<_>>(), [Range { f0: 0, c0: 0, f1: 1, c1: 1 }]);
        }
        assert_eq!(with(&l, Some(Range { f0: 0, c0: 7, f1: rows, c1: 7 })).inner.plan.len(), 0);
    }

    /// Something in the last row, with nothing on the way: it is printed, and the pages between take
    /// neither paper nor time.
    #[test]
    fn the_last_row_is_printed() {
        let end = spreadsheet::MAX_ROWS - 1;
        let (mut l, mut e) = workbook(vec![(0, 0, "a".into()), (end, 0, "z".into()), (500_000, 30, "m".into())]);
        let ranges = |l: &Workbook| {
            let p = pages(l, &[0]);
            assert!(!p.cut);
            p.inner.plan.iter().map(|p| (p.range.f0, p.range.f1, p.range.c0 > 0)).collect::<Vec<_>>()
        };
        let right = |v: &[(u32, u32, bool)]| {
            assert_eq!(v.len(), 3, "{v:?}");
            assert!(v[0].0 == 0 && v[1].1 == end && v[2].0 <= 500_000 && v[2].1 >= 500_000 && v[2].2, "{v:?}");
        };
        let start = testdir::CpuTimer::start();
        right(&ranges(&l));
        // Painted, or with a rule in whole columns that only paints.
        e.style(&mut l, 0, Range { f0: 0, c0: 2, f1: end, c1: 2 }, &|_, _| vec![spreadsheet::Restyle::Fill(Some(0xDDEEFF))]).unwrap();
        right(&ranges(&l));
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    /// The rows left out without drawing them are those that drawn show nothing.
    #[test]
    fn rows_left_out_are_blank() {
        use spreadsheet::{styles::Stroke, BorderSide, Restyle};
        let mut q = 3u32;
        let mut next = |n: u32| {
            q = q.wrapping_mul(1664525).wrapping_add(1013904223);
            (q >> 16) % n
        };
        let (mut left_out, mut kept) = (0, 0);
        for _ in 0..40 {
            let (mut l, mut e) = workbook((0..3).map(|_| (next(900), next(6), "texto que se sale de su celda".to_string())).collect());
            let (row, col) = (next(900), next(6));
            match next(6) {
                0 => e.merge(&mut l, 0, Range { f0: row, c0: col, f1: row + 80, c1: col + 2 }).unwrap_or(()),
                1 => e.style(&mut l, 0, Range { f0: row, c0: 0, f1: row + 60, c1: 3 }, &|_, _| vec![Restyle::Border(BorderSide::Down, Some((Stroke::Thin, 0)))]).map(|_| ()).unwrap(),
                2 => e.style(&mut l, 0, Range { f0: 0, c0: col, f1: spreadsheet::MAX_ROWS - 1, c1: col }, &|_, _| vec![Restyle::Border(BorderSide::Down, Some((Stroke::Thin, 0)))]).map(|_| ()).unwrap(),
                3 => {
                    let mut b = vec![];
                    image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
                    e.insert_image(&mut l, 0, (row, col), b, "png", (128, 900)).map(|_| ()).unwrap();
                }
                4 => e.style(&mut l, 0, Range { f0: row, c0: 0, f1: row + 60, c1: 3 }, &|_, _| vec![Restyle::Fill(Some(0xFF))]).map(|_| ()).unwrap(),
                _ => {}
            }
            let mut v = SheetView::fresh(l.clone());
            v.paper = true;
            let h = v.sheet().unwrap();
            let used = rows_that_show(&l, &h, &Default::default());
            for f0 in (0..1000).step_by(20) {
                let r = Range { f0, c0: 0, f1: f0 + 19, c1: 9 };
                let out = used.as_ref().is_some_and(|v| v.iter().all(|x| x.1 < r.f0 || x.0 > r.f1));
                if out {
                    let o = v.on_paper(&h, r, (None, None), 0.75, &mut Fonts::default()).commands;
                    assert!(o.iter().all(|o| matches!(o, Command::Clip { .. } | Command::EndClip | Command::Rect { .. })), "{f0}: {o:?}");
                    left_out += 1;
                } else {
                    kept += 1;
                }
            }
        }
        assert!(left_out > 500 && kept > 100, "{left_out} {kept}");
    }

    /// Across and then down if the sheet says so, and no page for zeros that are not seen.
    #[test]
    fn page_order_and_hidden_zeros() {
        let (mut l, _) = workbook((0..100).flat_map(|r| [(r, 0, "0".to_string()), (r, 12, "7".to_string())]).collect());
        let order = |l: &Workbook| pages(l, &[0]).inner.plan.iter().map(|p| (p.range.f0 > 0, p.range.c0 > 0)).take(2).collect::<Vec<_>>();
        assert_eq!(order(&l), [(false, false), (true, false)]);
        Arc::make_mut(&mut l.sheets[0]).print.across = true;
        assert_eq!(order(&l), [(false, false), (false, true)]);
        Arc::make_mut(&mut l.sheets[0]).zeros = false;
        assert_eq!(order(&l), [(false, true), (true, true)]);
    }

    /// The zeros and the charts that are seen in the sheet stay out of its pages, if it says so.
    #[test]
    fn what_is_not_printed() {
        let (mut l, mut e) = workbook(vec![(0, 0, "7".into()), (1, 0, "5".into()), (99, 0, "0".into())]);
        e.insert_chart(&mut l, 0, spreadsheet::Range { f0: 0, c0: 0, f1: 1, c1: 0 }, 0).unwrap();
        let count = |l: &Workbook| pages(l, &[0]).inner.plan.len();
        let (with, long) = (draw(&pages(&l, &[0]), 0), count(&l));
        Arc::make_mut(&mut l.sheets[0]).print.without = [true, true, false, false];
        assert!(draw(&pages(&l, &[0]), 0).len() < with.len() / 2);
        assert!(count(&l) < long, "{long}");
        assert!(l.sheets[0].zeros && l.sheets[0].objects.len() == 1);
        Arc::make_mut(&mut l.sheets[0]).print.without = [false, false, true, true];
        assert_eq!((draw(&pages(&l, &[0]), 0).len(), count(&l)), (with.len(), long));
    }

    /// Every kind of underline and the strike are drawn once, whichever way the text goes.
    #[test]
    fn underlines_of_turned_and_accounting_cells() {
        use spreadsheet::{styles::HAlign, Restyle};
        let code = "_($* #,##0.00_);_($* (#,##0.00);_(@_)";
        for (rotation, format) in [(0, "General"), (0, code), (30, "General"), (90, "General"), (-45, "General"), (255, "General")] {
            for (single, double, accounting, strike) in [(false, false, false, false), (true, false, false, false), (true, false, true, false), (true, true, false, false), (true, true, true, false), (true, false, false, true), (false, false, false, true)] {
                let (mut l, mut e) = workbook(vec![(0, 0, "12".into())]);
                let mut v = vec![Restyle::Rotation(rotation), Restyle::Format(format.into()), Restyle::HAlign(HAlign::General)];
                if single {
                    v.push(Restyle::Underlined { double, accounting });
                }
                v.push(Restyle::Strike(strike));
                e.style(&mut l, 0, Range::single(0, 0), &|_, _| v.clone()).unwrap();
                e.width(&mut l, 0, 0, 0, 150.).unwrap();
                let mut v = SheetView::fresh(l);
                v.paper = true;
                let h = v.sheet().unwrap();
                let o = v.on_paper(&h, Range::single(0, 0), (None, None), 1., &mut Fonts::default()).commands;
                let lines: Vec<_> = o.iter().filter_map(|c| match c { Command::Line { x0, y0, x1, y1, .. } => Some((*x0, *y0, *x1, *y1)), _ => None }).collect();
                let what = format!("{rotation} {format} {single} {double} {accounting} {strike}");
                let letters = if rotation == 255 { 2 } else { 1 };
                // The symbol and the figure of accounting are struck each on its side.
                let strikes = if format == code { 2 } else { 1 };
                assert_eq!(lines.len(), letters * (single as usize + double as usize + strike as usize * strikes), "{what}: {lines:?}");
                for (i, a) in lines.iter().enumerate() {
                    assert!((a.0 - a.2).hypot(a.1 - a.3) > 3., "{what}: {a:?}");
                    assert!(lines[..i].iter().all(|b| (a.0 - b.0).hypot(a.1 - b.1) > 0.5), "{what}: twice at the same place {lines:?}");
                    if rotation != 255 {
                        let turned = (a.1 - a.3).atan2(a.2 - a.0).to_degrees();
                        assert!((turned - rotation as f32).abs() < 0.1, "{what}: {turned}");
                    }
                }
            }
        }
    }
    /// A filled cell repeats what it has as many times as it fits, and a distributed one reaches both sides in all its lines.
    #[test]
    fn filled_and_distributed_cells() {
        use spreadsheet::{styles::HAlign, Restyle};
        let words = "una casa con jardin grande y tres perros";
        let (mut l, mut e) = workbook(vec![(0, 0, "ab".into()), (1, 0, "12".into()), (2, 0, words.into()), (3, 0, "sola".into())]);
        e.width(&mut l, 0, 0, 0, 100.).unwrap();
        e.style(&mut l, 0, Range { f0: 0, c0: 0, f1: 1, c1: 0 }, &|_, _| vec![Restyle::HAlign(HAlign::Fill)]).unwrap();
        e.style(&mut l, 0, Range { f0: 2, c0: 0, f1: 3, c1: 0 }, &|_, _| vec![Restyle::HAlign(HAlign::Justify)]).unwrap();
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let x = String::from_utf8(q.part("xl/styles.xml").unwrap()).unwrap();
        q.set("xl/styles.xml", x.replace("horizontal=\"justify\"", "horizontal=\"distributed\"").into_bytes());
        let mut v = SheetView::fresh(Workbook::from_package(&mut q, &mut |_| {}).unwrap());
        v.paper = true;
        let h = v.sheet().unwrap();
        let mut texts = |f0: u32| -> Vec<(String, f32, f32, f32)> {
            let o = v.on_paper(&h, Range::single(f0, 0), (None, None), 1., &mut Fonts::default()).commands;
            o.iter().filter_map(|c| if let Command::Text { x, y, size, shape, .. } = c { Some((shape.text.to_string(), *x, *y, x + shape.x_of(shape.text.trim_end().len()) * size)) } else { None }).collect()
        };
        let left = texts(0)[0].1 - 2.5;
        for (f, t) in [(0, "ab"), (1, "12")] {
            let v = texts(f);
            assert!(v.len() == 1 && v[0].0.len() >= 6 && v[0].0.replace(t, "").is_empty() && v[0].3 <= left + 100., "{v:?}");
        }
        let v = texts(2);
        let mut lines: Vec<f32> = v.iter().map(|t| t.2).collect();
        lines.dedup();
        assert!(lines.len() > 1, "{v:?}");
        for y in lines {
            let ends = v.iter().filter(|t| t.2 == y).fold((f32::MAX, 0f32), |a, t| (a.0.min(t.1), a.1.max(t.3)));
            assert!(ends.0 < left + 4. && ends.1 > left + 93., "{ends:?} {v:?}");
        }
        // One alone goes in the middle.
        let v = texts(3);
        assert!((v[0].1 + v[0].3 - 2. * left - 100.).abs() < 3., "{v:?}");
    }
    /// A page is only taken as good without drawing it when drawing it would say the same.
    #[test]
    fn a_glance_agrees_with_drawing() {
        let texts = ["", " ", "x", "12", "=1/0", "=\"\"", "-3.5", "una frase bastante larga para una celda", "TRUE", "a\nb"];
        let (mut l, mut e) = workbook((0..texts.len() as u32).map(|i| (i * 100, i % 3, texts[i as usize].to_string())).collect());
        let mut q = 1u32;
        let mut next = |n: u32| {
            q = q.wrapping_mul(1664525).wrapping_add(1013904223);
            (q >> 16) % n
        };
        let (mut seen, mut blank) = (0, 0);
        for round in 0..200 {
            let w = [0., 3., 9., 60., 200.][next(5) as usize];
            e.width(&mut l, 0, 0, 2, w).unwrap();
            use spreadsheet::Restyle;
            let h = [HAlign::General, HAlign::Left, HAlign::Center, HAlign::Right, HAlign::Justify, HAlign::CenterContinuous][next(6) as usize];
            let look = vec![
                Restyle::HAlign(h),
                Restyle::Fit(next(2) == 0),
                Restyle::Shrink(next(4) == 0),
                Restyle::Indent(if next(3) == 0 { 40 } else { 0 }),
                Restyle::Rotation([0, 0, 0, 45, 90, 255][next(6) as usize]),
            ];
            e.style(&mut l, 0, Range { f0: 0, c0: 0, f1: 1000, c1: 2 }, &|_, _| look.clone()).unwrap();
            let mut v = SheetView::fresh(l.clone());
            v.paper = true;
            let h = v.sheet().unwrap();
            let row = next(texts.len() as u32) * 100;
            let r = Range { f0: row, c0: next(3), f1: row + 5, c1: 2 };
            let drawn = v.on_paper(&h, r, (None, None), 0.75, &mut Fonts::default()).commands.iter().any(|o| !matches!(o, Command::Clip { .. } | Command::EndClip));
            if shows_something(&l, &h, r, &Default::default()) {
                assert!(drawn, "round {round}, row {row}");
                seen += 1;
            } else if !drawn {
                blank += 1;
            }
        }
        assert!(seen > 10 && blank > 20, "{seen} {blank}");
    }
}
