//! Pages on sheets of paper: several on each side, brochures, the order they come out in and
//! the size. The preview shows exactly what is sent, because both are made here.
use super::imposition::{fit, put, Source};
use layout::{Page, PageList};
use render::Fonts;
use std::borrow::Cow;
use std::cell::RefCell;

/// Pages on one side of the paper; `None` leaves a gap.
pub type Side = Vec<Option<usize>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Sheets {
    /// 1, 2, 4, 6, 9 or 16.
    pub per_sheet: u8,
    /// Two pages on each side, in the order that makes a booklet when folded.
    pub brochure: bool,
    /// Portrait, in points.
    pub paper: (f32, f32),
    pub landscape: bool,
    /// With one page per sheet, turn it even if it is the other way round.
    pub forced: bool,
    /// Room left around the page when it is scaled to the paper.
    pub margin: f32,
    pub reverse: bool,
    /// Printed on both sides.
    pub duplex: bool,
    /// Only the fronts (`true`) or the backs, to turn the paper by hand.
    pub only: Option<bool>,
    /// Each page on several sheets, to glue them. Only with one page per sheet.
    pub poster: Option<super::poster::Poster>,
    /// Per cent of its size that a page alone on the paper has. 0: as it is, or fitted if the paper is another one.
    pub scale: u16,
    /// Black letters and lines and white fills (`render::ink`).
    pub ink: bool,
}
impl Default for Sheets {
    fn default() -> Self {
        Sheets { per_sheet: 1, brochure: false, paper: super::imposition::sheet(), landscape: false, forced: false, margin: 0., reverse: false, duplex: false, only: None, poster: None, scale: 0, ink: false }
    }
}

impl Sheets {
    pub fn slots(&self) -> usize {
        if self.brochure { 2 } else { self.per_sheet.max(1) as usize }
    }
    /// Size of a side as it is seen: with two or six pages it goes the other way round.
    pub fn size(&self) -> (f32, f32) {
        let (w, h) = self.paper;
        if self.landscape != matches!(self.slots(), 2 | 6) { (h, w) } else { (w, h) }
    }
    /// Columns and rows of pages on a side.
    fn grid(&self) -> (usize, usize) {
        let (w, h) = self.size();
        match (self.slots(), w > h) {
            (2, true) => (2, 1),
            (2, false) => (1, 2),
            (6, true) => (3, 2),
            (6, false) => (2, 3),
            (n, _) => {
                let c = (1..=4).find(|c| c * c >= n).unwrap_or(4);
                (c, c)
            }
        }
    }
    /// The sides that come out, in order.
    pub fn sides(&self, pages: usize) -> Vec<Side> {
        let mut v: Vec<Side> = if self.brochure {
            // Four pages per sheet of paper: the last beside the first, and so on inwards.
            let n = pages.div_ceil(4) * 4;
            let at = |i: usize| (i < pages).then_some(i);
            (0..n / 2).map(|k| if k % 2 == 0 { vec![at(n - 1 - k), at(k)] } else { vec![at(k), at(n - 1 - k)] }).collect()
        } else {
            let n = self.slots();
            (0..pages.div_ceil(n)).map(|s| (0..n).map(|j| Some(s * n + j).filter(|i| *i < pages)).collect()).collect()
        };
        // Whole sheets of paper, each with its two sides.
        let both = self.duplex || self.only.is_some() || self.brochure;
        if let Some(front) = self.only {
            if !front && v.len() % 2 == 1 {
                v.push(vec![None]);
            }
            v = v.into_iter().enumerate().filter(|(i, _)| (i % 2 == 0) == front).map(|x| x.1).collect();
        }
        if self.reverse {
            if both && self.only.is_none() {
                if v.len() % 2 == 1 {
                    v.push(vec![None]);
                }
                v = v.chunks(2).rev().flat_map(<[Side]>::to_vec).collect();
            } else {
                v.reverse();
            }
        }
        v
    }
    /// Sheets of paper for that many sides.
    pub fn papers(&self, sides: usize) -> usize {
        if self.duplex { sides.div_ceil(2) } else { sides }
    }
    /// Size of the paper for a page alone on it.
    fn alone(&self, p: (f32, f32)) -> (f32, f32) {
        let (w, h) = self.paper;
        let landscape = if self.forced { self.landscape } else { p.0 > p.1 };
        if landscape { (h, w) } else { (w, h) }
    }
    /// The page already has the size of the paper.
    fn fits(&self, p: (f32, f32)) -> bool {
        let q = self.alone(p);
        (p.0 - q.0).abs() < 1.5 && (p.1 - q.1).abs() < 1.5
    }
    /// The pages go to the paper in their order and as they are: nothing to copy.
    pub fn changes_nothing(&self, pages: &dyn PageList) -> bool {
        !self.ink && self.slots() == 1 && matches!(self.scale, 0 | 100) && !self.reverse && self.only.is_none() && (0..pages.len()).all(|i| pages.size(i).is_some_and(|p| self.fits(p)))
    }
    /// A page in the ink asked for: before it is made smaller, to tell its background from the shapes.
    fn page(&self, s: &Source, i: usize, f: &mut Fonts) -> Option<Page> {
        let mut p = s.page(i, f)?;
        if self.ink {
            render::ink::black_and_white(&mut p.commands, (p.width, p.height));
        }
        Some(p)
    }
    pub fn compose(&self, side: &Side, s: &Source, f: &mut Fonts) -> Page {
        if self.slots() == 1 {
            let Some(p) = side.first().copied().flatten().and_then(|i| self.page(s, i, f)) else { return self.blank() };
            let size = (p.width, p.height);
            if self.fits(size) && matches!(self.scale, 0 | 100) {
                return p;
            }
            let (w, h) = self.alone(size);
            let mut o = Page { width: w, height: h, ..Default::default() };
            let m = self.margin;
            let (k, x, y) = match self.scale {
                0 => fit(size, [m, m, w - 2. * m, h - 2. * m]),
                // Centred: what does not fit is cut on all sides.
                n => {
                    let k = n as f32 / 100.;
                    (k, (w - size.0 * k) / 2., (h - size.1 * k) / 2.)
                }
            };
            put(&mut o, &p, k, x, y);
            return o;
        }
        let mut o = self.blank();
        let (cols, rows) = self.grid();
        let (cw, ch) = (o.width / cols as f32, o.height / rows as f32);
        // A small margin around each one. In a brochure they meet at the fold.
        let m = if self.brochure { 0. } else { cw.min(ch) * 0.03 };
        for (j, i) in side.iter().enumerate() {
            let Some(p) = i.and_then(|i| self.page(s, i, f)) else { continue };
            let (cx, cy) = ((j % cols) as f32 * cw, (j / cols) as f32 * ch);
            let (k, x, y) = fit((p.width, p.height), [cx + m, cy + m, cw - 2. * m, ch - 2. * m]);
            put(&mut o, &p, k, x, y);
        }
        o
    }
    /// Size of a side, without making it.
    fn side_size(&self, side: &Side, s: &Source) -> (f32, f32) {
        match side.first().copied().flatten().filter(|_| self.slots() == 1).and_then(|i| s.size(i)) {
            Some(p) if self.fits(p) => p,
            Some(p) => self.alone(p),
            None => self.size(),
        }
    }
    fn blank(&self) -> Page {
        let (w, h) = self.size();
        Page { width: w, height: h, ..Default::default() }
    }
}

/// What comes out, made one side at a time.
pub struct Composed<'a> {
    source: &'a Source,
    /// How they go on the paper, if they go on it.
    sheets: Option<(&'a Sheets, Vec<Side>)>,
    fonts: RefCell<Fonts>,
}
impl<'a> Composed<'a> {
    pub fn new(source: &'a Source, sheets: Option<&'a Sheets>) -> Self {
        Composed { source, sheets: sheets.map(|s| (s, s.sides(source.count()))), fonts: Default::default() }
    }
    /// The pages of the document in the order they are going to be needed.
    pub fn order(&self) -> Vec<usize> {
        match &self.sheets {
            Some((_, v)) => v.iter().flatten().flatten().flat_map(|i| self.source.used_by(*i)).copied().collect(),
            None => (0..self.len()).flat_map(|i| self.source.used_by(i)).copied().collect(),
        }
    }
}
impl PageList for Composed<'_> {
    fn len(&self) -> usize {
        self.sheets.as_ref().map_or(self.source.count(), |s| s.1.len())
    }
    fn size(&self, i: usize) -> Option<(f32, f32)> {
        match &self.sheets {
            Some((s, v)) => v.get(i).map(|x| s.side_size(x, self.source)),
            None => self.source.size(i),
        }
    }
    fn page(&self, i: usize) -> Option<Cow<'_, Page>> {
        let f = &mut *self.fonts.borrow_mut();
        match &self.sheets {
            Some((s, v)) => v.get(i).map(|x| s.compose(x, self.source, f)),
            None => self.source.page(i, f),
        }
        .map(Cow::Owned)
    }
}

#[cfg(test)]
mod tests {
    use super::super::imposition::{Comments, Content};
    use super::*;
    use std::sync::Arc;

    /// The size said beforehand is that of the side that comes out.
    #[test]
    fn sides_know_their_size() {
        let page = |w, h| Page { width: w, height: h, ..Default::default() };
        let mut f = Fonts::default();
        let font = Arc::new(vec![page(595., 842.), page(842., 595.), page(720., 405.)]);
        for content in [Content::Pages, Content::Notes, Content::Booklet(2)] {
            for s in [
                Sheets::default(),
                Sheets { landscape: true, forced: true, ..Default::default() },
                Sheets { per_sheet: 2, ..Default::default() },
                Sheets { reverse: true, duplex: true, ..Default::default() },
                Sheets { brochure: true, ..Default::default() },
            ] {
                let src = Source::new(font.clone(), Arc::default(), Default::default(), &[], vec![2, 0, 1], content, Comments::No, &mut f);
                let sides = s.sides(src.count());
                let made: Vec<_> = sides.iter().map(|x| s.compose(x, &src, &mut f)).map(|p| (p.width, p.height)).collect();
                let out = Composed::new(&src, Some(&s));
                assert_eq!((0..out.len()).map(|i| out.size(i).unwrap()).collect::<Vec<_>>(), made);
            }
            let src = Source::new(font.clone(), Arc::default(), Default::default(), &[], vec![2, 0, 1], content, Comments::No, &mut f);
            let out = Composed::new(&src, None);
            assert!((0..src.count()).all(|i| src.page(i, &mut f).map(|p| (p.width, p.height)) == out.size(i)));
        }
    }
    fn numbers(v: &[Side]) -> Vec<Vec<usize>> {
        // From 1, and 0 for a gap.
        v.iter().map(|s| s.iter().map(|i| i.map_or(0, |i| i + 1)).collect()).collect()
    }
    #[test]
    fn brochure_folds_in_order() {
        let s = Sheets { brochure: true, duplex: true, ..Default::default() };
        assert_eq!(numbers(&s.sides(8)), [[8, 1], [2, 7], [6, 3], [4, 5]]);
        assert_eq!(numbers(&s.sides(5)), [[0, 1], [2, 0], [0, 3], [4, 5]]);
        assert_eq!((s.size(), s.papers(4)), ((841.9, 595.3), 2));
        assert!(s.sides(0).is_empty());
        // By hand: first the fronts, and then the backs.
        assert_eq!(numbers(&Sheets { only: Some(true), duplex: false, ..s.clone() }.sides(8)), [[8, 1], [6, 3]]);
        assert_eq!(numbers(&Sheets { only: Some(false), duplex: false, ..s.clone() }.sides(8)), [[2, 7], [4, 5]]);
        // Backwards, whole sheets.
        assert_eq!(numbers(&Sheets { reverse: true, ..s }.sides(8)), [[6, 3], [4, 5], [8, 1], [2, 7]]);
    }
    #[test]
    fn backwards_keeps_each_back_behind_its_front() {
        let s = Sheets { reverse: true, ..Default::default() };
        assert_eq!(numbers(&s.sides(3)), [[3], [2], [1]]);
        assert_eq!(numbers(&Sheets { duplex: true, ..s.clone() }.sides(3)), [[3], [0], [1], [2]]);
        assert_eq!(numbers(&Sheets { per_sheet: 2, ..s }.sides(3)), [[3, 0], [1, 2]]);
    }
    #[test]
    fn grids_follow_the_paper() {
        let g = |n, landscape| Sheets { per_sheet: n, landscape, ..Default::default() }.grid();
        assert_eq!([g(1, false), g(2, false), g(2, true), g(4, false), g(6, false), g(6, true), g(9, false), g(16, true)], [(1, 1), (2, 1), (1, 2), (2, 2), (3, 2), (2, 3), (3, 3), (4, 4)]);
    }
    #[test]
    fn pages_are_fitted_only_when_they_have_to() {
        let page = |w, h| {
            let mut p = Page { width: w, height: h, ..Default::default() };
            p.commands.push(render::Command::Rect { x: 0., y: 0., w, h, color: 7 });
            p
        };
        let mut f = Fonts::default();
        let font = Arc::new(vec![page(595., 842.), page(842., 595.), page(720., 405.)]);
        let src = Source::new(font.clone(), Arc::default(), Default::default(), &[], vec![0, 1, 2], Content::Pages, Comments::No, &mut f);
        let s = Sheets::default();
        // Each page keeps its own orientation, and an A4 one is not touched.
        assert!(s.changes_nothing(&&font[..2]) && !s.changes_nothing(&*font));
        let v: Vec<Page> = s.sides(3).iter().map(|x| s.compose(x, &src, &mut f)).collect();
        assert_eq!(v.iter().map(|p| (p.width, p.height)).collect::<Vec<_>>(), [(595., 842.), (842., 595.), (841.9, 595.3)]);
        assert_eq!((v[0].commands.len(), v[2].commands.len()), (1, 3));
        // Asked for the other way round.
        let t = Sheets { forced: true, landscape: true, ..Default::default() };
        let p = t.compose(&vec![Some(0)], &src, &mut f);
        assert_eq!((p.width, p.height), (841.9, 595.3));
        // At a scale it stays centred, and the size it has is not the one of the paper.
        let half = Sheets { scale: 50, ..Default::default() };
        assert!(!half.changes_nothing(&&font[..2]) && Sheets { scale: 100, ..Default::default() }.changes_nothing(&&font[..2]));
        let rect = |p: &Page| p.commands.iter().find_map(|o| if let render::Command::Rect { x, y, w, h, .. } = o { Some([*x, *y, *w, *h]) } else { None }).unwrap();
        let p = half.compose(&vec![Some(0)], &src, &mut f);
        assert_eq!(((p.width, p.height), rect(&p).map(f32::round)), ((595.3, 841.9), [149., 210., 298., 421.]));
        let p = Sheets { scale: 100, margin: 14., ..Default::default() }.compose(&vec![Some(2)], &src, &mut f);
        assert_eq!(rect(&p)[2..], [720., 405.]);
        // Four on a side, all inside it.
        let q = Sheets { per_sheet: 4, ..Default::default() };
        let p = q.compose(&q.sides(3)[0], &src, &mut f);
        assert_eq!(p.commands.len(), 9);
        assert!(p.commands.iter().all(|o| !matches!(o, render::Command::Rect { x, y, w, h, .. } if *x < 0. || *y < 0. || x + w > p.width || y + h > p.height)));
    }
}
