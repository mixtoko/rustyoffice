//! One page on several sheets of paper, to cut and glue: a poster on a home printer.
//! Each sheet repeats a strip of the one before it, and marks in the margin say where to cut
//! and up to where the next sheet goes.
use super::imposition::put;
use layout::Page;
use render::{Command, Dash, Fonts};

const MM: f32 = 72. / 25.4;
/// Room around each piece: printers do not reach the edge, and the marks need their place.
const EDGE: (f32, f32) = (5. * MM, 10. * MM);
/// Of a mark: away from the picture, and how long.
const MARK: (f32, f32) = (3., 10.);
/// More sheets than these in one direction is a mistake in the size of the page.
const MOST: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Poster {
    /// Sheets across; 0 leaves the page at its own size.
    pub wide: u8,
    /// In millimetres.
    pub overlap: u8,
    pub marks: bool,
}

/// How a page is shared out.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    scale: f32,
    cols: usize,
    rows: usize,
}
pub struct Tiles {
    poster: Poster,
    /// Size of the paper, as it is held.
    paper: (f32, f32),
    grids: Vec<Grid>,
}
impl Tiles {
    /// `pages`: the size of each one.
    pub fn new(poster: Poster, paper: (f32, f32), pages: impl Iterator<Item = (f32, f32)>) -> Tiles {
        let mut t = Tiles { poster, paper, grids: vec![] };
        t.grids = pages.map(|p| t.grid(p)).collect();
        t
    }
    fn margin(&self) -> f32 {
        if self.poster.marks { EDGE.1 } else { EDGE.0 }
    }
    /// What each sheet shows of the picture, and how much further the next one starts.
    fn piece(&self) -> ((f32, f32), (f32, f32)) {
        let m = 2. * self.margin();
        let (w, h) = ((self.paper.0 - m).max(36.), (self.paper.1 - m).max(36.));
        let o = (self.poster.overlap as f32 * MM).min(w.min(h) / 2.);
        ((w, h), (w - o, h - o))
    }
    fn grid(&self, (pw, ph): (f32, f32)) -> Grid {
        let ((w, h), (sx, sy)) = self.piece();
        // A hair more than what fits does not take another sheet.
        let n = |total: f32, one: f32, step: f32| 1 + ((((total - one) / step) - 0.002).ceil().max(0.) as usize).min(MOST - 1);
        let at = |scale: f32| Grid { scale, cols: n(pw * scale, w, sx), rows: n(ph * scale, h, sy) };
        let across = match self.poster.wide {
            0 => return at(1.),
            n => (n - 1) as f32 * sx + w,
        };
        let g = at(across / pw.max(1.));
        // A little smaller, if that saves a row of sheets with hardly anything: an A4 drawing
        // two sheets wide takes four and not six, though the margins change its proportions.
        let less = at(((g.rows.max(2) - 2) as f32 * sy + h) / ph.max(1.));
        if g.rows > 1 && less.cols == g.cols && less.rows < g.rows && less.scale > g.scale * 0.85 { less } else { g }
    }
    pub fn count(&self) -> usize {
        self.grids.iter().map(|g| g.cols * g.rows).sum()
    }
    pub fn size(&self) -> (f32, f32) {
        self.paper
    }
    /// Page, column and row of a sheet: from left to right and down.
    fn place(&self, mut i: usize) -> Option<(usize, usize, usize)> {
        for (k, g) in self.grids.iter().enumerate() {
            let n = g.cols * g.rows;
            if i < n {
                return Some((k, i % g.cols, i / g.cols));
            }
            i -= n;
        }
        None
    }
    pub fn page_of(&self, i: usize) -> Option<usize> {
        self.place(i).map(|x| x.0)
    }
    /// A sheet, out of its whole page.
    pub fn sheet(&self, i: usize, p: &Page, f: &mut Fonts) -> Option<Page> {
        let (k, col, row) = self.place(i)?;
        let g = self.grids[k];
        let ((w, h), (sx, sy)) = self.piece();
        let m = self.margin();
        let (dx, dy) = (col as f32 * sx, row as f32 * sy);
        // The last ones may not be full.
        let (w, h) = (w.min(p.width * g.scale - dx).max(0.), h.min(p.height * g.scale - dy).max(0.));
        let mut o = Page { width: self.paper.0, height: self.paper.1, ..Default::default() };
        o.commands.push(Command::Clip { x: m, y: m, w, h });
        put(&mut o, p, g.scale, m - dx, m - dy);
        o.commands.push(Command::EndClip);
        // On paper there is nothing to click, and what fell outside would still be there.
        o.links.clear();
        o.comments.clear();
        if self.poster.marks {
            let mut line = |x0: f32, y0: f32, x1: f32, y1: f32, dash: Dash| o.commands.push(Command::Line { x0, y0, x1, y1, thickness: 0.5, color: 0, dash });
            let out = [(m - MARK.0, m - MARK.0 - MARK.1), (m + h + MARK.0, m + h + MARK.0 + MARK.1)];
            let side = [(m - MARK.0, m - MARK.0 - MARK.1), (m + w + MARK.0, m + w + MARK.0 + MARK.1)];
            // Where to cut, and dashed, up to where the next sheet goes.
            let glue = |last: bool, at: f32| (!last).then_some((m + at, Dash::Dashed));
            for (x, d) in [Some((m, Dash::Solid)), Some((m + w, Dash::Solid)), glue(col + 1 == g.cols, sx)].into_iter().flatten() {
                out.iter().for_each(|y| line(x, y.0, x, y.1, d));
            }
            for (y, d) in [Some((m, Dash::Solid)), Some((m + h, Dash::Solid)), glue(row + 1 == g.rows, sy)].into_iter().flatten() {
                side.iter().for_each(|x| line(x.0, y, x.1, y, d));
            }
            // Which one it is: rows by letter and columns by number.
            let r = if row < 26 { char::from(b'A' + row as u8).to_string() } else { format!("{}-", row + 1) };
            let name = if self.grids.len() > 1 { format!("{} · {r}{}", k + 1, col + 1) } else { format!("{r}{}", col + 1) };
            let face = f.find("Carlito", false, false);
            let shape = f.shape_text(&face, &name);
            o.commands.push(Command::Text { x: m + 8., y: m + h + 13., size: 8., color: 0x404040, shape, rotation: 0. });
        }
        Some(o)
    }
}

#[cfg(test)]
mod tests {
    use super::super::imposition::{Comments, Content, Source, sheet};
    use super::super::sheets::{Composed, Sheets};
    use super::*;
    use layout::PageList;
    use std::sync::Arc;

    /// An A2 page with a red square at that place.
    fn page(x: f32, y: f32) -> Page {
        Page { width: 1190.6, height: 1683.8, commands: vec![Command::Rect { x, y, w: 10., h: 10., color: 0xFF0000 }], ..Default::default() }
    }
    /// Where the square is seen on a sheet, if it is.
    fn seen(p: &Page) -> Option<(f32, f32)> {
        let Command::Clip { x, y, w, h } = p.commands[0] else { panic!("not clipped") };
        p.commands.iter().find_map(|c| match c {
            Command::Rect { x: a, y: b, w: c, h: d, color: 0xFF0000 } => (a + c > x && *a < x + w && b + d > y && *b < y + h).then_some((*a, *b)),
            _ => None,
        })
    }
    #[test]
    fn shares_out_and_repeats_the_strip() {
        let mut f = Fonts::default();
        let p = page(0., 0.);
        let t = Tiles::new(Poster { wide: 3, overlap: 10, marks: true }, sheet(), [(p.width, p.height)].into_iter());
        // Three across: the picture ends on the third sheet, or right at its end.
        let ((w, _), (sx, sy)) = t.piece();
        let end = t.grids[0].scale * p.width;
        assert!(end > sx + w && end < 2. * sx + w + 0.01);
        // The proportions of a sheet of paper turn into as many down as across.
        for paper in [sheet(), (sheet().1, sheet().0)] {
            for wide in 2..=4 {
                assert_eq!(Tiles::new(Poster { wide, overlap: 10, marks: true }, paper, [paper].into_iter()).count(), wide as usize * wide as usize);
            }
        }
        // One long and narrow is not made smaller for that.
        let long = Tiles::new(Poster { wide: 2, overlap: 0, marks: false }, sheet(), [(1000., 300.)].into_iter());
        assert_eq!((long.grids[0].cols, long.grids[0].rows), (2, 1));
        assert_eq!((t.grids[0].cols, t.count()), (3, 3 * t.grids[0].rows));
        // What is in the strip is on both sheets, and one step further on the first.
        let k = t.grids[0].scale;
        let q = page((sx + 5.) / k, 20.);
        let (a, b) = (seen(&t.sheet(0, &q, &mut f).unwrap()), seen(&t.sheet(1, &q, &mut f).unwrap()));
        let (a, b) = (a.unwrap(), b.unwrap());
        assert!((a.0 - b.0 - sx).abs() < 0.01 && a.1 == b.1);
        // And what is before it, on one alone.
        let q = page((sx - 80.) / k, (sy - 80.) / k);
        assert_eq!((0..t.count()).filter(|i| seen(&t.sheet(*i, &q, &mut f).unwrap()).is_some()).count(), 1);
        assert!(t.sheet(t.count(), &q, &mut f).is_none());
    }
    #[test]
    fn at_its_size_and_never_without_end() {
        let one = |poster, p| Tiles::new(poster, sheet(), [p].into_iter()).count();
        let real = Poster { wide: 0, overlap: 0, marks: false };
        // What fits in a sheet takes one, and an A2 with its margins, nine.
        assert_eq!((one(real, (500., 700.)), one(real, (1190.6, 1683.8))), (1, 9));
        for p in [(0., 0.), (f32::NAN, 10.), (1e9, 1e9), (-5., 3.)] {
            for wide in [0, 1, 4] {
                let n = one(Poster { wide, overlap: 200, marks: true }, p);
                assert!((1..=MOST * MOST).contains(&n), "{p:?}: {n}");
            }
        }
    }
    #[test]
    fn goes_through_the_paper_as_it_is() {
        let mut f = Fonts::default();
        let s = Sheets { landscape: true, poster: Some(Poster { wide: 2, overlap: 5, marks: true }), ..Default::default() };
        let mut src = Source::new(Arc::new(vec![page(0., 0.), page(5., 5.)]), Arc::default(), Default::default(), &[], vec![0, 1], Content::Pages, Comments::No, &mut f);
        assert!(src.as_is());
        src.for_paper(&s);
        assert!(!src.as_is());
        let out = Composed::new(&src, Some(&s));
        assert_eq!((out.len(), out.len() % 2), (src.count(), 0));
        for i in 0..out.len() {
            let p = out.page(i).unwrap();
            assert_eq!((Some((p.width, p.height)), p.width > p.height), (out.size(i), true));
            assert_eq!(src.used_by(i), [if i < out.len() / 2 { 0 } else { 1 }]);
        }
    }
}
