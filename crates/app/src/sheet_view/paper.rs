//! Splits the sheets into pages, for printing or exporting.
use super::*;
use layout::{PageLink, Page};

/// Room for the numbers of the rows and the letters of the columns, in sheet pixels.
const HEADINGS: (f64, f64) = (42., 20.);

/// Cuts an axis into pieces that fit, respecting manual page breaks. The titles that repeat take
/// room only on the pages after them: on their own they are already part of what is printed.
/// With `most`, no more than those.
fn cuts(e: &Axis, a: u32, b: u32, paper: f64, titles: Option<(u32, u32)>, breaks: &[u32], most: usize) -> Vec<(u32, u32)> {
    let mut v = vec![];
    let mut begin = a;
    let mut breaks = breaks.to_vec();
    breaks.sort_unstable();
    while begin <= b && v.len() < most {
        // Hidden rows or columns do not start a page.
        let p = e.pos(begin);
        let fits = (paper - titles.filter(|t| t.1 < begin).map_or(0., |t| e.pos(t.1 + 1) - e.pos(t.0))).max(20.);
        let mut end = if e.pos(b + 1) - p <= fits + 0.5 { b + 1 } else { e.index(p + fits + 0.5, b + 1).max(begin + 1).min(b + 1) };
        if let Some(s) = breaks.get(breaks.partition_point(|s| *s <= begin)).filter(|s| **s < end) {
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
    /// Every page of the requested sheets, drawn; whether it was cut short, and each sheet's first page.
    #[cfg(test)]
    pub fn pages_with(workbook: Workbook, edited: bool, sheets: &[usize], file: &str, _: &mut Fonts, cancel: &std::sync::atomic::AtomicBool, only: Option<Range>) -> (Vec<Page>, bool, Vec<(usize, usize)>) {
        use layout::PageList;
        let p = super::pages::SheetPages::new(workbook, edited, sheets, file, cancel, only);
        ((0..p.len()).filter_map(|i| p.page(i)).map(|p| p.into_owned()).collect(), p.cut, p.first)
    }
    /// How much wider the columns are on paper than on screen. Excel keeps their widths in digits of
    /// the usual letter: on screen each one takes whole pixels, 7 in Calibri 11, and in a printer of
    /// 600 dpi, 47, which are 7.52 pixels of the screen. Heights are in points and do not change.
    pub(super) fn on_print(&self, f: &mut Fonts) -> f64 {
        if self.workbook.measured {
            return 1.;
        }
        let st = &self.workbook.styles;
        let font = st.font(st.style(0));
        let face = f.find(&font.name, font.bold, font.italic);
        let digit = f.shape_kern(&face, "0123456789", false).glyphs.iter().map(|g| g.advance).fold(0f32, f32::max);
        let dots = ((font.size * 600. / 72.).round() * digit).round() as f64;
        let k = dots * 96. / 600. / st.digit();
        if (0.25..4.).contains(&k) { k } else { 1. }
    }
    /// Some rows, or columns, by pages, at that scale and with the columns that much wider.
    pub(super) fn cut_axis(&self, h: &Sheet, rows: bool, of: (u32, u32), titles: Option<(u32, u32)>, (k, wider): (f32, f64), most: usize) -> Vec<(u32, u32)> {
        let (im, z) = (&h.print, k as f64 * 0.75);
        let room = if im.headings { HEADINGS } else { (0., 0.) };
        if rows {
            cuts(&h.height, of.0, of.1, (im.paper.1 - im.margin[2] - im.margin[3]).max(50.) as f64 / z - room.1, titles, &im.breaks.0, most)
        } else {
            cuts(&h.width, of.0, of.1, ((im.paper.0 - im.margin[0] - im.margin[1]).max(50.) as f64 / z - room.0) / wider, titles, &im.breaks.1, most)
        }
    }
    /// The pages of a sheet. `only` replaces the print area; `wider` is what [`SheetView::on_print`] says.
    pub(super) fn page_layout(&self, h: &Arc<Sheet>, only: Option<Range>, wider: f64, f: &mut Fonts) -> Option<overlay::PageLayout> {
        let im = &h.print;
        let (mut areas, titles) = self.workbook.print_area(self.idx);
        let title_cols = self.workbook.repeated_columns(self.idx);
        if let Some(r) = only {
            areas = vec![r];
        }
        if areas.is_empty() {
            areas.push(self.content_range(h, f, false, wider)?);
        }
        // Whole columns or rows go as far as there is something, not to the end of the sheet.
        if areas.iter().any(|r| r.f1 >= MAX_ROWS - 1 || r.c1 >= MAX_COLS - 1) {
            let there = self.content_range(h, f, false, wider)?;
            for r in &mut areas {
                if r.f1 >= MAX_ROWS - 1 {
                    r.f1 = there.f1.max(r.f0);
                }
                if r.c1 >= MAX_COLS - 1 {
                    r.c1 = there.c1.max(r.c0);
                }
            }
        }
        // All of them, though many may turn out to be blank: a value in the last row of an empty sheet
        // is as far as 30,000 pages down.
        let dispatch = |r: &Range, k: f32, most: (usize, usize)| {
            let cut = |rows: bool, of: (u32, u32), most: usize| self.cut_axis(h, rows, of, if rows { titles } else { title_cols }, (k, wider), most);
            (cut(true, (r.f0, r.f1), most.0), cut(false, (r.c0, r.c1), most.1))
        };
        let mut k = im.scale;
        if let Some((an, al)) = im.fit {
            // The largest scale, up to natural size, at which it fits in those pages.
            let most = |n: u32| if n == 0 { 0 } else { n as usize + 1 };
            let fits = |k: f32| areas.iter().all(|r| {
                let (f, c) = dispatch(r, k, (most(al), most(an)));
                (an == 0 || c.len() <= an as usize) && (al == 0 || f.len() <= al as usize)
            });
            k = 1.;
            while k > 0.1 && !fits(k) {
                k -= 0.01;
            }
        }
        let areas = areas.into_iter().map(|r| {
            let (rows, cols) = dispatch(&r, k, (usize::MAX, usize::MAX));
            (r, rows, cols)
        });
        Some(overlay::PageLayout { areas: areas.collect(), scale: k })
    }
    /// Up to where there is something to show, counting what spills out of its cell. With `solid`,
    /// without the cells that only have a background.
    pub(super) fn content_range(&self, h: &Arc<Sheet>, f: &mut Fonts, solid: bool, wider: f64) -> Option<Range> {
        let (mut fi, mut co): (Option<u32>, Option<u32>) = (None, None);
        let mut until = |a: u32, b: u32| (fi, co) = (fi.max(Some(a)), co.max(Some(b)));
        let all = Range { f0: 0, c0: 0, f1: h.used.0.min(MAX_ROWS - 1), c1: h.used.1.min(MAX_COLS - 1) };
        let est = &self.workbook.styles;
        for (n, (row, c)) in h.in_range(all).filter(|(_, c)| c.kind != Kind::Blank).enumerate() {
            let e = est.style(c.style);
            until(row, c.col as u32);
            if !matches!(c.kind, Kind::Num | Kind::Blank) && !e.wrap_text && n < 20_000 {
                let fu = est.font(e);
                let face = f.find(&fu.name, fu.bold, fu.italic);
                let t = self.workbook.text(h, c).formatted.text;
                let w = t.lines().take(5).map(|s| f.width(&face, s)).fold(0f32, f32::max) * fu.size * 96. / 72.;
                let end = h.width.index(h.width.pos(c.col as u32) + w as f64 / wider, MAX_COLS);
                let free = (c.col as u32 + 1..=end.min(c.col as u32 + 60)).take_while(|k| h.cell(row, *k).is_none_or(|x| x.kind == Kind::Blank)).last();
                until(row, free.unwrap_or(0));
            }
        }
        let last = h.in_range(all).filter(|(_, c)| c.kind != Kind::Blank).map(|(_, c)| c.col as u32).max();
        if let Some((a, b)) = h.painted_end(est, last, solid) {
            until(a, b);
        }
        for m in &h.merged {
            if h.cell(m.f0, m.c0).is_some_and(|c| c.kind != Kind::Blank) {
                until(m.f1, m.c1);
            }
        }
        for o in &h.objects {
            let ((_, x), (_, y)) = seen_ends(o, h, wider);
            until(h.height.index((y - 1.).max(0.), MAX_ROWS), h.width.index((x - 1.).max(0.), MAX_COLS));
        }
        // Their cells are usually empty.
        h.sparklines.iter().filter(|m| m.cell.0 < MAX_ROWS && m.cell.1 < MAX_COLS).for_each(|m| until(m.cell.0, m.cell.1));
        for c in h.controls.iter().filter(|c| c.printed) {
            let b = spreadsheet::controls::place(h, c);
            until(h.height.index((b[1] + b[3] - 1.).max(0.), MAX_ROWS), h.width.index((b[0] + b[2] - 1.).max(0.), MAX_COLS));
        }
        Some(Range { f0: 0, c0: 0, f1: fi?, c1: co? })
    }
    /// Letters above the columns and numbers beside the rows of a page. Each stretch says its
    /// first and last one and where it starts.
    #[allow(clippy::too_many_arguments)]
    fn paper_headings(&self, h: &Sheet, columns: &[(u32, u32, f64)], rows: &[(u32, u32, f64)], (left, top, hw, hh): (f64, f64, f64, f64), (zw, z): (f64, f64), f: &mut Fonts, o: &mut Vec<Command>) {
        let face = f.find("Carlito", false, false);
        let size = (13. * z) as f32;
        let mut put = |b: [f64; 4], t: String, f: &mut Fonts| {
            let b = b.map(|x| x as f32);
            let px = 1. / self.e;
            o.push(Command::Rect { x: b[0], y: b[1], w: b[2], h: b[3], color: 0xF0F0F0 });
            o.push(Command::Rect { x: b[0] + b[2] - px, y: b[1], w: px, h: b[3], color: 0xA0A0A0 });
            o.push(Command::Rect { x: b[0], y: b[1] + b[3] - px, w: b[2], h: px, color: 0xA0A0A0 });
            let shape = f.shape_text(&face, &t);
            let w = shape.width * size;
            if w <= b[2] + 1. && b[3] > size * 0.6 {
                o.push(Command::Text { x: b[0] + (b[2] - w) / 2., y: b[1] + b[3] / 2. + face.x_height * size * 0.65, size, color: 0, shape, rotation: 0. });
            }
        };
        for (c0, c1, x) in columns {
            for c in *c0..=*c1 {
                let w = h.width.size(c) * zw;
                if w > 0. {
                    put([x + (h.width.pos(c) - h.width.pos(*c0)) * zw, top, w, hh], spreadsheet::r1c1::column(c), f);
                }
            }
        }
        for (f0, f1, y) in rows {
            for n in *f0..=*f1 {
                let a = h.height.size(n) as f64 * z;
                if a > 0. {
                    put([left, y + (h.height.pos(n) - h.height.pos(*f0)) * z, hw, a], (n + 1).to_string(), f);
                }
            }
        }
    }
    /// One page: the range `r`, with the title rows above it and the title columns at its left.
    pub(super) fn on_paper(&mut self, h: &Arc<Sheet>, r: Range, titles: (Option<(u32, u32)>, Option<(u32, u32)>), z: f32, f: &mut Fonts) -> Page {
        self.on_that_paper(h, &h.print, r, titles, z, f)
    }
    /// The same on another paper than that of the sheet.
    pub(super) fn on_that_paper(&mut self, h: &Arc<Sheet>, im: &spreadsheet::Print, r: Range, (titles, title_cols): (Option<(u32, u32)>, Option<(u32, u32)>), z: f32, f: &mut Fonts) -> Page {
        self.forget_charts();
        let mut p = Page { width: im.paper.0, height: im.paper.1, ..Default::default() };
        let (zd, zw) = (z as f64, z as f64 * self.wider);
        let (px, py) = (h.width.pos(r.c0), h.height.pos(r.f0));
        let (w, a) = ((h.width.pos(r.c1 + 1) - px) * zw, (h.height.pos(r.f1 + 1) - py) * zd);
        let at = titles.map_or(0., |t| (h.height.pos(t.1 + 1) - h.height.pos(t.0)) * zd);
        let wt = title_cols.map_or(0., |t| (h.width.pos(t.1 + 1) - h.width.pos(t.0)) * zw);
        let (hw, hh) = if im.headings { (HEADINGS.0 * zd, HEADINGS.1 * zd) } else { (0., 0.) };
        let free = |paper: f32, m: f32, n: f32, uses: f64, centers: bool| m as f64 + if centers { ((paper - m - n) as f64 - uses).max(0.) / 2. } else { 0. };
        let x0 = free(im.paper.0, im.margin[0], im.margin[1], w + wt + hw, im.centered.0) + hw;
        let y0 = free(im.paper.1, im.margin[2], im.margin[3], a + at + hh, im.centered.1) + hh;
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
            let (px, x0, w) = (*qx, *x, vc.last().map_or(0., |u| (u.1 + u.2 - *qx) * zw));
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
                    self.area(h, &vf, &vc, &|q| (x0 + (q - px) * zw) as f32, &|q| (y + (q - p0) * zd) as f32, z, f, o, &crate::LIGHT);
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
        if im.headings {
            let rows: Vec<(u32, u32, f64)> = titles.map(|t| (t.0, t.1, y0)).into_iter().chain([(r.f0, r.f1, y0 + at)]).collect();
            self.paper_headings(h, &columns.iter().map(|c| (c.0, c.3.last().map_or(c.0, |u| u.0), c.2)).collect::<Vec<_>>(), &rows, (x0 - hw, y0 - hh, hw, hh), (zw, zd), f, &mut p.commands);
        }
        let x0 = x0 + wt;
        for e in &h.links {
            let g = e.range;
            if g.f0 <= r.f1 && g.f1 >= r.f0 && g.c0 <= r.c1 && g.c1 >= r.c0 {
                let (fa, fb, ca, cb) = (g.f0.max(r.f0), g.f1.min(r.f1), g.c0.max(r.c0), g.c1.min(r.c1));
                let (x, y) = (x0 + (h.width.pos(ca) - px) * zw, y0 + at + (h.height.pos(fa) - py) * zd);
                let bbox = [x as f32, y as f32, ((h.width.pos(cb + 1) - h.width.pos(ca)) * zw) as f32, ((h.height.pos(fb + 1) - h.height.pos(fa)) * zd) as f32];
                p.links.push(PageLink { turn: 0., bbox, target: e.target.as_str().into() });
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
        let v = cuts(&e, 0, 12, 100., None, &[3], 99);
        assert_eq!(v, [(0, 2), (3, 8), (9, 9), (10, 10), (11, 12)]);
    }

    /// On paper Excel measures the digits of its columns with the letters of the printer: those of a new
    /// workbook in A4 end in I, and fitted to a page its scale is the one it keeps in the file.
    #[test]
    fn columns_are_wider_on_paper() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..20).map(|c| (0, c, "x".to_string())).collect()).unwrap();
        Arc::make_mut(&mut l.sheets[0]).print.paper = (595.3, 841.9);
        let columns = |l: &Workbook| {
            let (v, mut f) = (SheetView::fresh(l.clone()), Fonts::default());
            let wider = v.on_print(&mut f);
            let p = v.page_layout(&l.sheets[0], None, wider, &mut f).unwrap();
            (p.areas[0].2.clone(), p.scale)
        };
        assert_eq!(columns(&l).0, [(0, 8), (9, 17), (18, 19)]);
        // The drawing goes with it: the second page starts in J.
        let (p, _, _) = SheetView::pages_with(l.clone(), true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
        let xs = |p: &Page| p.commands.iter().filter_map(|o| match o { Command::Text { x, .. } => Some(*x), _ => None }).collect::<Vec<_>>();
        assert_eq!((p.len(), xs(&p[0]).len(), xs(&p[1]).len()), (3, 9, 9));
        assert!((xs(&p[0])[8] - xs(&p[0])[0] - 8. * 51.57).abs() < 0.1, "{:?}", xs(&p[0]));
        Arc::make_mut(&mut l.sheets[0]).print.fit = Some((1, 0));
        assert!((columns(&l).1 - 0.47).abs() < 1e-3, "{}", columns(&l).1);
        // One of OpenDocument has them measured.
        Arc::make_mut(&mut l.sheets[0]).print.fit = None;
        l.measured = true;
        assert_eq!(columns(&l).0, [(0, 9), (10, 19)]);
    }

    /// Whatever the letter of the workbook, by its real digits: with a small one the columns are narrower
    /// than on screen. The breaks seen on the sheet are those of the pages.
    #[test]
    fn columns_go_by_the_digits_of_the_font() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..40).map(|c| (0, c, "1".to_string())).collect()).unwrap();
        // Dots of a digit at 600 dpi: 0.5068 of Calibri, 0.5562 of Arial and 0.6001 of Courier New.
        for (name, size, dots) in [("Calibri", 8., 34.), ("Calibri", 11., 47.), ("Calibri", 14., 59.), ("Arial", 8., 37.), ("Arial", 10., 46.), ("Courier New", 10., 50.)] {
            let mut l = l.clone();
            let font = &mut Arc::make_mut(&mut l.styles).fonts[0];
            (font.name, font.size) = (name.into(), size);
            let mut v = SheetView::fresh(l.clone());
            let (h, mut f) = (l.sheets[0].clone(), Fonts::default());
            let wider = v.on_print(&mut f);
            assert!((wider - dots * 0.16 / 7.).abs() < 1e-9, "{name} {size}: {}", wider * 7. / 0.16);
            // As many as fit in the paper, seen and printed.
            let p = v.page_layout(&h, None, wider, &mut f).unwrap();
            let room = (h.print.paper.0 - h.print.margin[0] - h.print.margin[1]) as f64 / 0.75;
            assert_eq!(p.areas[0].2[0], (0, (room / (64. * wider)) as u32 - 1), "{name} {size}");
            v.show_breaks(true);
            assert_eq!(v.breaks_seen(&h, &mut f), p.areas[0].2, "{name} {size}");
            let n = SheetView::pages_with(l, true, &[0], "x", &mut f, &std::sync::atomic::AtomicBool::new(false), None).0.len();
            assert_eq!(n, p.areas[0].2.len(), "{name} {size}");
        }
    }

    /// An object between two cells goes with them. One with a size of its own keeps it, and so its
    /// shape, from the cell where it starts.
    #[test]
    fn objects_on_the_wider_columns() {
        use spreadsheet::{Anchor, Point};
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        let mut b = vec![];
        image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        e.insert_image(&mut l, 0, (2, 2), b, "png", (128, 40)).unwrap();
        let place = |a: Anchor, l: &mut Workbook| {
            Arc::make_mut(&mut l.sheets[0]).objects[0].anchor = a;
            let p = SheetView::pages_with(l.clone(), true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None).0;
            let m = l.sheets[0].print.margin;
            p[0].commands.iter().find_map(|c| if let Command::Image { x, y, w, h, .. } = c { Some([x - m[0], y - m[2], *w, *h].map(|v| (v * 100.).round() / 100.)) } else { None }).unwrap()
        };
        let at = |row, col| Point { row, col, dx: 0., dy: 0. };
        // A column is 48 points on screen and 51.57 on paper; the rows are 15 on both.
        assert_eq!(place(Anchor::TwoCell(at(2, 2), at(4, 4)), &mut l), [103.13, 30., 103.13, 30.]);
        assert_eq!(place(Anchor::OneCell(at(2, 2), 128., 40.), &mut l), [103.13, 30., 96., 30.]);
        assert_eq!(place(Anchor::Absolute(128., 40., 128., 40.), &mut l), [103.13, 30., 96., 30.]);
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

    /// As in Excel and in LibreOffice, unless the sheet says otherwise.
    #[test]
    fn headers_take_the_scale_of_the_page() {
        let size = |scale: f32, unscaled: bool| {
            let mut q = spreadsheet::blank::template("H");
            let s = String::from_utf8(q.part("xl/worksheets/sheet1.xml").unwrap().to_vec()).unwrap();
            let s = s.replace("<sheetData/>", &format!("<sheetData><row r=\"1\"><c r=\"A1\"><v>1</v></c></row></sheetData><headerFooter{}><oddHeader>&amp;C&amp;20head&amp;R&amp;G</oddHeader></headerFooter>", if unscaled { " scaleWithDoc=\"0\"" } else { "" }));
            q.set("xl/worksheets/sheet1.xml", s.into_bytes());
            let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let print = &mut Arc::make_mut(&mut l.sheets[0]).print;
            print.scale = scale;
            Arc::make_mut(&mut print.logos).list.push((spreadsheet::logos::place(0, false, 2), spreadsheet::logos::Logo { data: Arc::new(vec![]), size: (40., 30.) }));
            let (p, _, _) = SheetView::pages_with(l, true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None);
            let text = p[0].commands.iter().find_map(|o| match o {
                Command::Text { shape, size, .. } if &*shape.text == "head" => Some(*size),
                _ => None,
            });
            let picture = p[0].commands.iter().find_map(|o| match o {
                Command::Image { w, h, .. } => Some((*w, *h)),
                _ => None,
            });
            (text.unwrap(), picture.unwrap())
        };
        assert_eq!([size(1., false), size(0.5, false), size(0.5, true)], [(20., (40., 30.)), (10., (20., 15.)), (20., (40., 30.))]);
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
    /// A sparkline is in a cell without a value, often past the last one that has it.
    #[test]
    fn sparklines_are_printed() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "1".into()), (0, 1, "3".into())]).unwrap();
        let bars = |l: &Workbook| {
            let p = SheetView::pages_with(l.clone(), true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None).0;
            p[0].commands.iter().filter(|c| matches!(c, Command::Rect { color: 0x123456, .. })).count()
        };
        assert_eq!(bars(&l), 0);
        let group = spreadsheet::sparklines::Group { class: spreadsheet::sparklines::Class::Column, series: 0x123456, ..Default::default() };
        let m = spreadsheet::sparklines::Sparkline { cell: (0, 3), sheet: None, data: Range { f0: 0, c0: 0, f1: 0, c1: 1 }, group: Arc::new(group) };
        Arc::make_mut(&mut l.sheets[0]).sparklines.push(m);
        assert_eq!(bars(&l), 2);
    }
    /// What is turned takes the rows that it is seen over, also after the last one with something.
    #[test]
    fn a_turned_shape_is_printed_whole() {
        let mut q = spreadsheet::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = spreadsheet::edit::Editor::from_package(q).unwrap();
        let k = e.insert_shape(&mut l, 0, [10., 800., 500., 20.], &spreadsheet::shapes::Shape::new("rect")).unwrap();
        let pages = |l: &Workbook| SheetView::pages_with(l.clone(), true, &[0], "x", &mut Fonts::default(), &std::sync::atomic::AtomicBool::new(false), None).0.len();
        assert_eq!(pages(&l), 1);
        // It goes from 560 to 1060 now.
        e.turn_shape(&mut l, 0, k, 90.).unwrap();
        assert_eq!(pages(&l), 2);
    }
}
