//! Zoom that fits the window, and several pages side by side.
use super::*;

/// What the pages are fitted to, also when the window changes size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Width,
    Page,
    /// As many pages in a row as this, whole.
    Pages(u8),
}
/// The most pages in a row.
pub const MAX_COLUMNS: u8 = 6;

impl WordView {
    /// Pages in a row.
    pub fn columns(&self) -> usize {
        self.cols.max(1) as usize
    }
    /// The row of a page; past the last page, the number of rows.
    pub(super) fn row(&self, i: usize) -> usize {
        if i >= self.pages.len() { self.pages.len().div_ceil(self.columns()) } else { i / self.columns() }
    }
    /// Width of a row of pages in logical pixels, with the gaps between them.
    pub(super) fn row_width(&self) -> f32 {
        let n = self.columns() as f32;
        (self.width * n + self.extra) * self.k() + (n - 1.) * FIGURE_SPACE
    }
    pub fn set_columns(&mut self, n: u8) {
        let page = self.current_page();
        self.cols = n.clamp(1, MAX_COLUMNS);
        self.measure();
        self.measure_balloons();
        self.go_to_page(page);
    }
    pub fn fitted(&self) -> Option<Fit> {
        self.fit
    }
    /// If its zoom was already chosen, by the user or by the last one used.
    pub fn zoom_chosen(&self) -> bool {
        self.touched || self.fit.is_some()
    }
    pub fn set_fit(&mut self, f: Fit) {
        if self.width <= 0. || self.pages.is_empty() {
            return;
        }
        let n = if let Fit::Pages(n) = f { n } else { 1 };
        if self.columns() != n as usize {
            self.set_columns(n);
        }
        let page = self.current_page();
        let height = self.pages.iter().skip(page).take(self.columns()).map(|p| p.height).fold(1., f32::max);
        let gaps = FIGURE_SPACE * (self.columns() + 1) as f32;
        let across = (self.area[2] - gaps) / ((self.width * self.columns() as f32 + self.extra) * PX_PER_PT);
        let down = (self.area[3] - 2. * FIGURE_SPACE) / (height * PX_PER_PT);
        self.set_zoom(if f == Fit::Width { across } else { across.min(down) });
        self.x = 0.;
        if f != Fit::Width {
            self.go_to_page(page);
        }
        self.fit = Some(f);
    }
    /// Fitted at the next painting, when the size of the window is known.
    pub fn fit_later(&mut self, f: Fit) {
        self.fit = Some(f);
        self.area = [0.; 4];
    }
    /// Zoom that keeps what is under the mouse where it is.
    pub fn set_zoom_at(&mut self, z: f32, mouse: (f32, f32)) {
        if !crate::inside(self.area, mouse.0, mouse.1) {
            return self.set_zoom(z);
        }
        let Some((i, px, py)) = self.in_page(mouse.0, mouse.1) else { return self.set_zoom(z) };
        self.set_zoom(z);
        let (x, y) = self.origin(i);
        let k = self.k();
        self.shift((x + px * k - mouse.0) as f64, (y + py * k - mouse.1) as f64);
    }
    /// The window has another size: what was fitted is fitted again.
    pub(super) fn refit(&mut self) {
        if self.is_reading() {
            return self.fit_reading();
        }
        if self.is_web() {
            return;
        }
        if let Some(f) = self.fit {
            self.set_fit(f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(n: usize) -> WordView {
        let p = Page { width: 200., height: 100., ..Default::default() };
        let mut v = WordView::fresh(vec![p; n]);
        v.area = [0., 0., 600., 400.];
        v
    }
    #[test]
    fn fits_width_and_page() {
        let mut v = view(3);
        v.set_fit(Fit::Width);
        assert!((v.row_width() + 2. * FIGURE_SPACE - 600.).abs() < 0.5, "{}", v.row_width());
        v.area[2] = 400.;
        v.refit();
        assert!((v.row_width() + 2. * FIGURE_SPACE - 400.).abs() < 0.5);
        v.area = [0., 0., 2000., 200.];
        v.set_fit(Fit::Page);
        assert!((100. * v.k() + 2. * FIGURE_SPACE - 200.).abs() < 0.5);
        // A zoom by hand is no longer fitted.
        v.set_zoom(1.);
        assert_eq!(v.fitted(), None);
    }
    #[test]
    fn pages_side_by_side() {
        let mut v = view(5);
        v.set_fit(Fit::Pages(2));
        assert_eq!((v.row(0), v.row(1), v.row(2), v.row(4), v.row(5)), (0, 0, 1, 2, 3));
        let (a, b, c) = (v.origin(0), v.origin(1), v.origin(2));
        assert!(b.0 > a.0 + 200. * v.k() && a.1 == b.1 && c.1 > a.1 && c.0 == a.0);
        // A click finds the page of its column.
        assert_eq!(v.in_page(b.0 + 5., b.1 + 5.).map(|x| x.0), Some(1));
        assert_eq!(v.in_page(c.0 + 5., c.1 + 5.).map(|x| x.0), Some(2));
        // The last row has only one page: beside it there is none.
        v.scroll_to(true, f64::MAX);
        let e = v.origin(4);
        assert_eq!(v.in_page(e.0 + 300. * v.k(), e.1 + 5.).map(|x| x.0), Some(4));
        v.go_to_page(3);
        assert_eq!(v.current_page(), 2, "the row starts in the third");
        v.set_fit(Fit::Width);
        assert_eq!(v.columns(), 1);
    }
    #[test]
    fn wheel_keeps_the_point() {
        let mut v = view(9);
        v.area = [10., 20., 300., 200.];
        v.scroll_to(true, 500.);
        let m = (150., 90.);
        let before = v.in_page(m.0, m.1).unwrap();
        v.set_zoom_at(2., m);
        let after = v.in_page(m.0, m.1).unwrap();
        assert_eq!(before.0, after.0);
        assert!((before.1 - after.1).abs() < 0.5 && (before.2 - after.2).abs() < 0.5, "{before:?} {after:?}");
    }
}
