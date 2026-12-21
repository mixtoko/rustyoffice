//! Splits the sheets into pages, for printing or exporting.
use super::*;
use layout::{PageLink, Page};

/// More makes no sense on paper, and this avoids filling up memory.
const MAX_PAGES: usize = 3000;

/// Cuts an axis into pieces that fit, respecting manual page breaks.
fn cuts(e: &Axis, a: u32, b: u32, fits: f64, breaks: &[u32]) -> Vec<(u32, u32)> {
    let mut v = vec![];
    let mut begin = a;
    while begin <= b && v.len() < MAX_PAGES {
        // Hidden rows or columns do not start a page.
        let p = e.pos(begin);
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


/// The three parts of a header or footer, with the codes already replaced.
fn header(s: &str, page_idx: usize, total: usize, sheet: &str, file: &str) -> [String; 3] {
    let mut v: [String; 3] = Default::default();
    let mut k = 1;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '&' {
            v[k].push(c);
            continue;
        }
        match it.next() {
            Some('L') => k = 0,
            Some('C') => k = 1,
            Some('R') => k = 2,
            Some('P') => v[k] += &page_idx.to_string(),
            Some('N') => v[k] += &total.to_string(),
            Some('A') => v[k] += sheet,
            Some('F') => v[k] += file,
            Some('&') => v[k].push('&'),
            // Quoted font, colour and size: they are ignored.
            Some('"') => while it.next().is_some_and(|c| c != '"') {},
            Some('K') => {
                it.nth(5);
            }
            Some(d) if d.is_ascii_digit() => while it.peek().is_some_and(char::is_ascii_digit) {
                it.next();
            },
            _ => {}
        }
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
        for i in sheets {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) || every.len() >= MAX_PAGES {
                break;
            }
            v.go_to_sheet(*i);
            first.push((*i, every.len()));
            v.one_sheet(file, f, &mut every, cancel, only.take());
        }
        let cut = every.len() >= MAX_PAGES;
        (every, cut, first)
    }
    fn one_sheet(&mut self, file: &str, f: &mut Fonts, every: &mut Vec<Page>, cancel: &std::sync::atomic::AtomicBool, only: Option<Range>) {
        let Some(h) = self.sheet() else { return };
        let im = h.print.clone();
        let (mut areas, titles) = self.workbook.print_area(self.idx);
        let title_cols = self.workbook.repeated_columns(self.idx);
        if let Some(r) = only {
            areas = vec![r];
        }
        if areas.is_empty() {
            let Some(r) = self.content_range(&h, f) else { return };
            areas.push(r);
        }
        let useful = ((im.paper.0 - im.margin[0] - im.margin[1]).max(50.), (im.paper.1 - im.margin[2] - im.margin[3]).max(50.));
        // Height of the title rows, in sheet pixels.
        let title_height = |r: &Range| titles.filter(|t| t.0 < r.f1).map_or(0., |t| h.height.pos(t.1 + 1) - h.height.pos(t.0));
        let title_width = |r: &Range| title_cols.filter(|t| t.0 < r.c1).map_or(0., |t| h.width.pos(t.1 + 1) - h.width.pos(t.0));
        let dispatch = |r: &Range, k: f32| {
            let z = k as f64 * 0.75;
            let cols = cuts(&h.width, r.c0, r.c1, (useful.0 as f64 / z - title_width(r)).max(20.), &im.breaks.1);
            let rows = cuts(&h.height, r.f0, r.f1, (useful.1 as f64 / z - title_height(r)).max(20.), &im.breaks.0);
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
        let first_line = every.len();
        for r in &areas {
            let (rows, cols) = dispatch(r, k);
            for (c0, c1) in &cols {
                for (f0, f1) in &rows {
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
        let total = every.len() - first_line;
        let face = f.find("Carlito", false, false);
        for (i, p) in every[first_line..].iter_mut().enumerate() {
            let own = if i == 0 && im.first.is_some() { &im.first } else if i % 2 == 1 { &im.even } else { &None };
            let (above, below) = own.as_ref().map_or((&im.header, &im.footer), |o| (&o.0, &o.1));
            for (s, y) in [(above, im.margin[4] + 8.), (below, im.paper.1 - im.margin[5])] {
                for (k, t) in header(s, i + 1, total, &h.name, file).iter().enumerate().filter(|t| !t.1.trim().is_empty()) {
                    for (j, l) in t.lines().take(6).enumerate() {
                        let shape = f.shape_text(&face, l);
                        let an = shape.width * 10.;
                        let x = match k {
                            0 => im.margin[0],
                            1 => (im.paper.0 - an) / 2.,
                            _ => im.paper.0 - im.margin[1] - an,
                        };
                        p.commands.push(Command::Text { x, y: y + j as f32 * 12., size: 10., color: 0, shape, rotation: 0. });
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
                let (p0, p1) = (h.height.pos(from), h.height.pos(until + 1));
                let mut begin = p0;
                // Thousands of very short rows fit: `visible` gives at most 5000 at a time.
                while begin < p1 {
                    let vf = visible(&h.height, begin, p1 - begin, until + 1);
                    let Some(u) = vf.last().copied() else { break };
                    if vc.is_empty() {
                        break;
                    }
                    let o = &mut p.commands;
                    o.push(Command::Clip { x: x0 as f32 - 1., y: (y + (begin - p0) * zd) as f32 - 1., w: w as f32 + 2., h: ((u.1 + u.2 - begin) * zd) as f32 + 2. });
                    self.area(h, &vf, &vc, &|q| (x0 + (q - px) * zd) as f32, &|q| (y + (q - p0) * zd) as f32, z, f, o, &crate::LIGHT);
                    o.push(Command::EndClip);
                    begin = u.1 + u.2;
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
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_into_pages() {
        let e = Axis::new(20., vec![(5, 6, 0.), (10, 11, 500.)]);
        let v = cuts(&e, 0, 12, 100., &[3]);
        assert_eq!(v, [(0, 2), (3, 8), (9, 9), (10, 10), (11, 12)]);
        assert_eq!(header("&LIzq&C&\"Arial,Bold\"&12Pág. &P de &N&R&A && &F", 2, 5, "H", "f"), ["Izq".to_string(), "Pág. 2 de 5".into(), "H & f".into()]);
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
}
