//! Splits the sheets into pages, for printing or exporting.
use super::*;
use layout::{PageLink, Page};

/// More makes no sense on paper, and this avoids filling up memory.
const MAX_PAGES: usize = 20_000;

/// Cuts an axis into pieces that fit, respecting manual page breaks. The titles that repeat take
/// room only on the pages after them: on their own they are already part of what is printed.
fn cuts(e: &Axis, a: u32, b: u32, paper: f64, titles: Option<(u32, u32)>, breaks: &[u32]) -> Vec<(u32, u32)> {
    let mut v = vec![];
    let mut begin = a;
    while begin <= b && v.len() < MAX_PAGES {
        // Hidden rows or columns do not start a page.
        let p = e.pos(begin);
        let fits = (paper - titles.filter(|t| t.1 < begin).map_or(0., |t| e.pos(t.1 + 1) - e.pos(t.0))).max(20.);
        let mut end = if e.pos(b + 1) - p <= fits + 0.5 { b + 1 } else { e.index(p + fits + 0.5, b + 1).max(begin + 1).min(b + 1) };
        if let Some(s) = breaks.iter().filter(|s| **s > begin && **s < end).min() {
            end = *s;
        }
        if e.pos(end) > p {
            v.push((begin, end - 1));
        }
        begin = end;
    }
    v
}

impl SheetView {
    /// Pages of the requested sheets. Also returns whether it was cut short for being too long.
    /// `only` replaces the print area of the first sheet (printing the selection); also returns each sheet's first page.
    #[allow(clippy::too_many_arguments)]
    pub fn pages_with(workbook: Workbook, edited: bool, sheets: &[usize], file: &str, f: &mut Fonts, cancel: &std::sync::atomic::AtomicBool, mut only: Option<Range>) -> (Vec<Page>, bool, Vec<(usize, usize)>) {
        let mut v = SheetView::fresh(workbook);
        (v.paper, v.edited) = (true, edited);
        // Thin line of three quarters of a point.
        v.e = 96. / 72.;
        let mut every = vec![];
        let mut first = vec![];
        let selection = only.is_some();
        for i in sheets {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) || every.len() >= MAX_PAGES {
                break;
            }
            v.go_to_sheet(*i);
            first.push((*i, every.len()));
            v.one_sheet(f, &mut every, cancel, only.take());
        }
        // A workbook with nothing in it still prints one page, with the header of its first sheet.
        if let (true, false, Some((sheet, _))) = (every.is_empty(), selection || cancel.load(std::sync::atomic::Ordering::Relaxed), first.first()) {
            let paper = v.workbook.sheets.get(*sheet).map(|h| h.print.paper).unwrap_or((595.3, 841.9));
            every.push(Page { width: paper.0, height: paper.1, ..Default::default() });
            first.iter_mut().skip(1).for_each(|x| x.1 = 1);
        }
        v.page_headers(file, f, &mut every, &first);
        let cut = every.len() >= MAX_PAGES;
        (every, cut, first)
    }
    /// The pages of a sheet. `only` replaces the print area.
    pub(super) fn page_layout(&self, h: &Arc<Sheet>, only: Option<Range>, f: &mut Fonts) -> Option<overlay::PageLayout> {
        let im = &h.print;
        let (mut areas, titles) = self.workbook.print_area(self.idx);
        let title_cols = self.workbook.repeated_columns(self.idx);
        if let Some(r) = only {
            areas = vec![r];
        }
        if areas.is_empty() {
            areas.push(self.content_range(h, f)?);
        }
        let useful = ((im.paper.0 - im.margin[0] - im.margin[1]).max(50.), (im.paper.1 - im.margin[2] - im.margin[3]).max(50.));
        let dispatch = |r: &Range, k: f32| {
            let z = k as f64 * 0.75;
            let cols = cuts(&h.width, r.c0, r.c1, useful.0 as f64 / z, title_cols, &im.breaks.1);
            let rows = cuts(&h.height, r.f0, r.f1, useful.1 as f64 / z, titles, &im.breaks.0);
            (rows, cols)
        };
        let mut k = im.scale;
        if let Some((an, al)) = im.fit {
            // The largest scale, up to natural size, at which it fits in those pages.
            let fits = |k: f32| areas.iter().all(|r| {
                let (f, c) = dispatch(r, k);
                (an == 0 || c.len() <= an as usize) && (al == 0 || f.len() <= al as usize)
            });
            k = 1.;
            while k > 0.1 && !fits(k) {
                k -= 0.01;
            }
        }
        let areas = areas.into_iter().map(|r| {
            let (rows, cols) = dispatch(&r, k);
            (r, rows, cols)
        });
        Some(overlay::PageLayout { areas: areas.collect(), scale: k })
    }
    fn one_sheet(&mut self, f: &mut Fonts, every: &mut Vec<Page>, cancel: &std::sync::atomic::AtomicBool, only: Option<Range>) {
        let Some(h) = self.sheet() else { return };
        let titles = self.workbook.print_area(self.idx).1;
        let title_cols = self.workbook.repeated_columns(self.idx);
        let Some(overlay::PageLayout { areas, scale: k }) = self.page_layout(&h, only, f) else { return };
        for (_, rows, cols) in &areas {
            for (c0, c1) in cols {
                for (f0, f1) in rows {
                    if every.len() >= MAX_PAGES || cancel.load(std::sync::atomic::Ordering::Relaxed) {
                        return;
                    }
                    let t = titles.filter(|t| t.1 < *f0);
                    let tc = title_cols.filter(|t| t.1 < *c0);
                    let p = self.on_paper(&h, Range { f0: *f0, c0: *c0, f1: *f1, c1: *c1 }, (t, tc), k * 0.75, f);
                    // Pages that would be blank are not used.
                    if p.commands.iter().any(|o| !matches!(o, Command::Clip { .. } | Command::EndClip)) {
                        every.push(p);
                    }
                }
            }
        }
    }
    /// The header and the footer of the pages, which are numbered one sheet after another.
    fn page_headers(&mut self, file: &str, f: &mut Fonts, every: &mut [Page], first: &[(usize, usize)]) {
        let total = every.len();
        let usual = self.workbook.styles.font(self.workbook.styles.style(0)).name.to_string();
        let (now, local) = (spreadsheet::eval::now(false), |v: f64, id: u32| ooxml::format::Format::builtin(id).number(v, false).text);
        let (date, time) = (local(now, 14), local(now, 20));
        let mut page = 0;
        for (n, (sheet, from)) in first.iter().enumerate() {
            let Some(h) = self.workbook.sheets.get(*sheet).cloned() else { continue };
            let im = &h.print;
            let to = first.get(n + 1).map_or(total, |x| x.1);
            if let Some(k) = im.first_page {
                page = k as usize - 1;
            }
            for (i, p) in every[*from..to].iter_mut().enumerate() {
                page += 1;
                let fields = spreadsheet::header_footer::Fields { page, pages: total, date: &date, time: &time, file, sheet: &h.name };
                // The first one is that of each sheet; even or odd, by its number.
                let (header, footer) = im.header_footer(i == 0, page);
                for (s, foot) in [(header, false), (footer, true)] {
                    for (k, runs) in spreadsheet::header_footer::printed_runs(s, &fields).into_iter().enumerate() {
                        // Shaped and by lines: height, width and pieces of each one.
                        let mut lines: Vec<(f32, f32, Vec<_>)> = vec![];
                        for r in &runs {
                            let size = r.size.unwrap_or(10.);
                            let face = f.find(r.font.as_deref().unwrap_or(&usual), r.bold, r.italic);
                            for (j, l) in r.text.split('\n').enumerate() {
                                if j > 0 || lines.is_empty() {
                                    lines.push((size, 0., vec![]));
                                }
                                let shape = f.shape_text(&face, l.trim_end_matches('\r'));
                                let line = lines.last_mut().expect("just added");
                                let x = line.1;
                                line.0 = line.0.max(size);
                                line.1 += shape.width * size;
                                line.2.push((x, size, r, shape));
                            }
                        }
                        lines.truncate(6);
                        if runs.iter().all(|r| r.text.trim().is_empty()) {
                            continue;
                        }
                        // The header hangs from its margin and the footer stands on its own.
                        let mut y = if foot { im.paper.1 - im.margin[5] - lines.iter().map(|l| l.0 * 1.2).sum::<f32>() } else { im.margin[4] - lines[0].0 * 0.4 };
                        for (height, wide, pieces) in lines {
                            y += height * 1.2;
                            let x0 = match k {
                                0 => im.margin[0],
                                1 => (im.paper.0 - wide) / 2.,
                                _ => im.paper.0 - im.margin[1] - wide,
                            };
                            for (x, size, r, shape) in pieces {
                                let (color, x, w) = (r.color.unwrap_or(0), x0 + x, shape.width * size);
                                p.commands.push(Command::Text { x, y, size, color, shape, rotation: 0. });
                                if r.underline {
                                    p.commands.push(Command::Rect { x, y: y + size * 0.1, w, h: size * 0.06, color });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    /// Up to where there is something to show, counting what spills out of its cell.
    fn content_range(&self, h: &Arc<Sheet>, f: &mut Fonts) -> Option<Range> {
        let (mut fi, mut co): (Option<u32>, Option<u32>) = (None, None);
        let mut until = |a: u32, b: u32| (fi, co) = (fi.max(Some(a)), co.max(Some(b)));
        let all = Range { f0: 0, c0: 0, f1: h.used.0.min(MAX_ROWS - 1), c1: h.used.1.min(MAX_COLS - 1) };
        let est = &self.workbook.styles;
        for (n, (row, c)) in h.in_range(all).enumerate() {
            let e = est.style(c.style);
            let b = est.border(e);
            let painted = e.fill.is_some() || b.left.is_some() || b.right.is_some() || b.up.is_some() || b.bottom.is_some();
            if c.kind == Kind::Blank && !painted {
                continue;
            }
            until(row, c.col as u32);
            if !matches!(c.kind, Kind::Num | Kind::Blank) && !e.wrap_text && n < 20_000 {
                let fu = est.font(e);
                let face = f.find(&fu.name, fu.bold, fu.italic);
                let t = self.workbook.text(h, c).formatted.text;
                let w = t.lines().take(5).map(|s| f.width(&face, s)).fold(0f32, f32::max) * fu.size * 96. / 72.;
                let end = h.width.index(h.width.pos(c.col as u32) + w as f64, MAX_COLS);
                let free = (c.col as u32 + 1..=end.min(c.col as u32 + 60)).take_while(|k| h.cell(row, *k).is_none_or(|x| x.kind == Kind::Blank)).last();
                until(row, free.unwrap_or(0));
            }
        }
        for m in &h.merged {
            if h.cell(m.f0, m.c0).is_some_and(|c| c.kind != Kind::Blank) {
                until(m.f1, m.c1);
            }
        }
        for o in &h.objects {
            let ((_, x), (_, y)) = (ends(o.anchor, h, false), ends(o.anchor, h, true));
            until(h.height.index((y - 1.).max(0.), MAX_ROWS), h.width.index((x - 1.).max(0.), MAX_COLS));
        }
        Some(Range { f0: 0, c0: 0, f1: fi?, c1: co? })
    }
    /// One page: the range `r`, with the title rows above it and the title columns at its left.
    fn on_paper(&mut self, h: &Arc<Sheet>, r: Range, (titles, title_cols): (Option<(u32, u32)>, Option<(u32, u32)>), z: f32, f: &mut Fonts) -> Page {
        let im = &h.print;
        let mut p = Page { width: im.paper.0, height: im.paper.1, ..Default::default() };
        let zd = z as f64;
        let (px, py) = (h.width.pos(r.c0), h.height.pos(r.f0));
        let (w, a) = ((h.width.pos(r.c1 + 1) - px) * zd, (h.height.pos(r.f1 + 1) - py) * zd);
        let at = titles.map_or(0., |t| (h.height.pos(t.1 + 1) - h.height.pos(t.0)) * zd);
        let wt = title_cols.map_or(0., |t| (h.width.pos(t.1 + 1) - h.width.pos(t.0)) * zd);
        let free = |paper: f32, m: f32, n: f32, uses: f64, centers: bool| m as f64 + if centers { ((paper - m - n) as f64 - uses).max(0.) / 2. } else { 0. };
        let x0 = free(im.paper.0, im.margin[0], im.margin[1], w + wt, im.centered.0);
        let y0 = free(im.paper.1, im.margin[2], im.margin[3], a + at, im.centered.1);
        let columns: Vec<(u32, f64, f64, Vec<_>)> = title_cols
            .map(|t| (t.0, t.1, x0))
            .into_iter()
            .chain([(r.c0, r.c1, x0 + wt)])
            .map(|(c0, c1, x)| {
                let (q0, q1) = (h.width.pos(c0), h.width.pos(c1 + 1));
                (c0, q0, x, visible(&h.width, q0, q1 - q0, c1 + 1))
            })
            .collect();
        for (_, qx, x, vc) in &columns {
            let (px, x0, w) = (*qx, *x, vc.last().map_or(0., |u| (u.1 + u.2 - *qx) * zd));
            for (from, until, y) in titles.map(|t| (t.0, t.1, y0)).into_iter().chain([(r.f0, r.f1, y0 + at)]) {
                let p0 = h.height.pos(from);
                let p1 = h.height.pos(until + 1);
                let mut row = from;
                // Thousands of very short rows fit: `visible` gives at most 5000 at a time.
                // Goes on by rows: adding heights up, the end might never be reached.
                while row <= until {
                    let begin = h.height.pos(row);
                    let vf = visible(&h.height, begin, p1 - begin, until + 1);
                    let Some(u) = vf.last().copied() else { break };
                    if vc.is_empty() {
                        break;
                    }
                    let o = &mut p.commands;
                    let (cx, cw) = (x0 as f32 - 1., w as f32 + 2.);
                    o.push(Command::Clip { x: cx, y: (y + (begin - p0) * zd) as f32 - 1., w: cw, h: ((u.1 + u.2 - begin) * zd) as f32 + 2. });
                    let start = o.len();
                    self.area(h, &vf, &vc, &|q| (x0 + (q - px) * zd) as f32, &|q| (y + (q - p0) * zd) as f32, z, f, o, &crate::LIGHT);
                    // Texts of the cells beside the page are cut away: in the PDF they would
                    // still be found and copied.
                    let mut drawn = o.split_off(start);
                    drawn.retain(|c| !matches!(c, Command::Text { x, size, shape, rotation, .. } if *rotation == 0. && (*x >= cx + cw || *x + shape.width * *size <= cx)));
                    o.extend(drawn);
                    o.push(Command::EndClip);
                    row = u.0.max(row) + 1;
                }
            }
        }
        let x0 = x0 + wt;
        for e in &h.links {
            let g = e.range;
            if g.f0 <= r.f1 && g.f1 >= r.f0 && g.c0 <= r.c1 && g.c1 >= r.c0 {
                let (fa, fb, ca, cb) = (g.f0.max(r.f0), g.f1.min(r.f1), g.c0.max(r.c0), g.c1.min(r.c1));
                let (x, y) = (x0 + (h.width.pos(ca) - px) * zd, y0 + at + (h.height.pos(fa) - py) * zd);
                let bbox = [x as f32, y as f32, ((h.width.pos(cb + 1) - h.width.pos(ca)) * zd) as f32, ((h.height.pos(fb + 1) - h.height.pos(fa)) * zd) as f32];
                p.links.push(PageLink { bbox, target: e.target.as_str().into() });
            }
        }
        if h.rtl {
            super::mirror::page(&mut p, (im.margin[0], im.margin[1]));
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_into_pages() {
        let e = Axis::new(20., vec![(5, 6, 0.), (10, 11, 500.)]);
        let v = cuts(&e, 0, 12, 100., None, &[3]);
        assert_eq!(v, [(0, 2), (3, 8), (9, 9), (10, 10), (11, 12)]);
    }

    #[test]
    fn first_and_even_pages_have_their_own_header() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..200).map(|r| (r, 0, "x".to_string())).collect()).unwrap();
        let print = |first: bool, even: bool| {
            let mut l = l.clone();
            let h = Arc::make_mut(&mut l.sheets[0]);
            h.print.header = "odd".into();
            h.print.first = first.then(|| ("first".into(), String::new()));
            h.print.even = even.then(|| ("even".into(), String::new()));
            let (p, _, _) = SheetView::pages_with(l, true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
            p.iter().take(4).map(|pg| pg.commands.iter().find_map(|o| match o {
                Command::Text { shape, .. } if &*shape.text != "x" => Some(shape.text.to_string()),
                _ => None,
            }).unwrap_or_default()).collect::<Vec<_>>()
        };
        assert_eq!(print(false, false), ["odd"; 4]);
        assert_eq!(print(true, true), ["first", "even", "odd", "even"]);
    }

    #[test]
    fn pages_are_numbered_through_the_sheets() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..60).map(|r| (r, 0, "x".to_string())).collect()).unwrap();
        Arc::make_mut(&mut l.sheets[0]).print.footer = "&P/&N".into();
        let other = l.sheets[0].clone();
        l.sheets.push(other);
        let numbers = |l: Workbook| {
            let (p, _, _) = SheetView::pages_with(l, true, &[0, 1], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
            p.iter().flat_map(|pg| pg.commands.iter().filter_map(|o| match o {
                Command::Text { shape, .. } if shape.text.contains('/') => Some(shape.text.to_string()),
                _ => None,
            })).collect::<Vec<_>>()
        };
        assert_eq!(numbers(l.clone()), ["1/4", "2/4", "3/4", "4/4"]);
        Arc::make_mut(&mut l.sheets[1]).print.first_page = Some(7);
        assert_eq!(numbers(l), ["1/4", "2/4", "7/4", "8/4"]);
    }

    #[test]
    fn heights_with_fractions_end() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..3000).map(|r| (r, 0, "x".to_string())).collect()).unwrap();
        for default in [14.08 * 96. / 72., 12.8 * 96. / 72., 0.1 + 0.2 + 16.] {
            Arc::make_mut(&mut l.sheets[0]).height = Axis::new(default, vec![(7, 8, 33.3)]);
            let (p, _, _) = SheetView::pages_with(l.clone(), true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
            let n = p.iter().flat_map(|pg| &pg.commands).filter(|o| matches!(o, Command::Text { .. })).count();
            assert_eq!(n, 3000);
        }
    }

    #[test]
    fn repeated_columns() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..6).map(|c| (0, c, if c == 0 { "Título".to_string() } else { format!("dato{c}") })).collect()).unwrap();
        e.width(&mut l, 0, 1, 5, 500.).unwrap();
        e.print_titles(&mut l, 0, None, Some((0, 0))).unwrap();
        let (p, _, _) = SheetView::pages_with(l, true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
        assert!(p.len() >= 3, "{}", p.len());
        let has = |pg: &Page, t: &str| pg.commands.iter().any(|o| matches!(o, Command::Text { shape, .. } if &*shape.text == t));
        assert!(p.iter().all(|pg| has(pg, "Título")));
        // Each data column is printed once, after the titles.
        assert_eq!((1..6).filter(|c| p.iter().any(|pg| has(pg, &format!("dato{c}")))).count(), 5);
    }

    /// The repeated column takes room beside the others, not also where it is one of them.
    #[test]
    fn titles_in_the_first_page_take_their_room_once() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..3).map(|c| (0, c, format!("dato{c}"))).collect()).unwrap();
        e.width(&mut l, 0, 0, 2, 200.).unwrap();
        e.print_titles(&mut l, 0, None, Some((0, 0))).unwrap();
        let (p, _, _) = SheetView::pages_with(l, true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
        assert_eq!(p.len(), 1);
    }

    /// A cell is printed only on the page of its column, not cut away at the edge of the next.
    #[test]
    fn each_cell_on_one_page() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..6).map(|c| (0, c, format!("dato{c}"))).collect()).unwrap();
        e.width(&mut l, 0, 0, 5, 300.).unwrap();
        let (p, _, _) = SheetView::pages_with(l, true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
        assert!(p.len() >= 3, "{}", p.len());
        for c in 0..6 {
            let t = format!("dato{c}");
            let n = p.iter().filter(|pg| pg.commands.iter().any(|o| matches!(o, Command::Text { shape, .. } if *shape.text == *t))).count();
            assert_eq!(n, 1, "{t}");
        }
    }
    /// LibreOffice prints a page of a workbook where every sheet is empty, and none of an empty
    /// sheet beside others that are not.
    #[test]
    fn an_empty_workbook_prints_one_page() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.add_sheet(&mut l, 0).unwrap();
        let pages = |l: &Workbook, only| SheetView::pages_with(l.clone(), true, &[0, 1], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), only).0;
        let p = pages(&l, None);
        assert!(p.len() == 1 && p[0].width > 500. && p[0].height > 700., "{}", p.len());
        assert!(pages(&l, Some(Range { f0: 0, c0: 0, f1: 3, c1: 3 })).is_empty());
        e.write(&mut l, 1, vec![(0, 0, "text".into())]).unwrap();
        assert_eq!(pages(&l, None).len(), 1);
    }
}
