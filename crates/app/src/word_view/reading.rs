//! Reading: whole pages one after another, without anything that changes them. What the view was
//! like before is kept aside, and comes back on leaving, at the page that was being read.
use super::*;

pub struct Reading {
    zoom: f32,
    touched: bool,
    fit: Option<Fit>,
    cols: u8,
    split: Option<Box<panes::Split>>,
    /// The page to be at once the size of the window is known.
    page: Option<usize>,
    /// As wide as the window, instead of whole.
    wide: bool,
}

impl WordView {
    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }
    pub fn reads_wide(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| r.wide)
    }
    pub fn start_reading(&mut self, wide: bool) {
        if self.reading.is_some() {
            return;
        }
        let page = Some(self.shown_page());
        self.exit_preview();
        self.leave_story();
        self.reading = Some(Box::new(Reading { zoom: self.zoom, touched: self.touched, fit: self.fit, cols: self.cols, split: self.split.take(), page, wide }));
        self.blank_again();
        self.measure_balloons();
        self.read_again();
    }
    /// Pages as wide as the window, or whole.
    pub fn read_wide(&mut self, wide: bool) {
        let page = self.first_seen();
        if let Some(r) = &mut self.reading {
            (r.wide, r.page) = (wide, Some(page));
            self.read_again();
        }
    }
    /// Fitted at the next painting.
    fn read_again(&mut self) {
        self.area = [0.; 4];
    }
    pub fn leave_reading(&mut self) {
        let page = self.first_seen();
        let Some(r) = self.reading.take() else { return };
        (self.cols, self.split) = (r.cols, r.split);
        self.measure();
        self.measure_balloons();
        self.set_zoom(r.zoom);
        self.x = 0.;
        // What was fitted to the window is fitted again when it is painted.
        (self.touched, self.fit) = (r.touched, r.fit);
        self.go_to_page(page);
    }
    /// The first page of the row that is seen best.
    fn first_seen(&self) -> usize {
        self.page_at(self.y + self.area[3] as f64 * 0.4)
    }
    /// One page, or two if there is room for both.
    pub(super) fn fit_reading(&mut self) {
        let Some(r) = &mut self.reading else { return };
        let (wide, page) = (r.wide, r.page.take());
        let page = page.unwrap_or_else(|| self.first_seen());
        if self.pages.is_empty() {
            return;
        }
        if wide {
            // Letters a hand wide are no easier to read.
            self.set_fit(Fit::Width);
            if self.zoom > 2. {
                self.set_zoom(2.);
            }
        } else {
            let height = self.pages.iter().map(|p| p.height).fold(1., f32::max);
            let across = (self.area[2] - 3. * FIGURE_SPACE) / (2. * self.width.max(1.));
            let down = (self.area[3] - 2. * FIGURE_SPACE) / height;
            self.set_fit(Fit::Pages(if self.pages.len() > 1 && across >= down { 2 } else { 1 }));
        }
        self.go_to_page(page);
    }
    /// Goes on reading: the next pages, or what is left of these if they are not seen whole.
    pub fn turn_over(&mut self, back: bool) {
        let gap = FIGURE_SPACE as f64;
        let (height, n) = (self.area[3] as f64, self.columns());
        let i = self.page_at(self.y + gap + 1.);
        // Where the row of a page is seen from, and how far it goes.
        let (top, end) = (self.top(i) - gap, self.top(i + n) - height);
        let step = height * 0.9;
        let to = match back {
            false if self.y + 1. < end => (self.y + step).min(end),
            false if i + n < self.pages.len() => self.top(i + n) - gap,
            true if self.y > top + 1. => (self.y - step).max(top),
            true if i > 0 => {
                let (top, end) = (self.top(i - n) - gap, self.top(i) - height);
                end.max(top)
            }
            _ => return,
        };
        self.scroll_to(true, to);
    }
    /// The pages in sight, from 1.
    pub fn pages_read(&self) -> (usize, usize) {
        let i = self.first_seen();
        (i + 1, (i + self.columns()).min(self.pages.len()).max(i + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn view(area: Rect) -> WordView {
        let mut v = WordView::fresh(vec![Page { width: 600., height: 800., ..Default::default() }; 5]);
        v.area = [0., 0., 900., 700.];
        v.set_zoom(1.5);
        v.go_to_page(2);
        v.start_reading(false);
        v.area = area;
        v.fit_reading();
        v
    }
    #[test]
    fn turns_whole_pages_and_comes_back() {
        let mut v = view([0., 0., 700., 800.]);
        assert_eq!((v.columns(), v.pages_read()), (1, (3, 3)));
        v.turn_over(false);
        assert_eq!(v.pages_read(), (4, 4));
        v.turn_over(true);
        v.turn_over(true);
        assert_eq!(v.pages_read(), (2, 2));
        v.leave_reading();
        assert_eq!((v.zoom, v.page_at(v.y + 20.), v.is_reading()), (1.5, 1, false));
    }
    #[test]
    fn two_pages_where_they_fit() {
        let mut v = view([0., 0., 1900., 900.]);
        assert_eq!((v.columns(), v.pages_read()), (2, (3, 4)));
        v.turn_over(false);
        assert_eq!(v.pages_read(), (5, 5));
        v.turn_over(false);
        assert_eq!(v.pages_read(), (5, 5));
        v.leave_reading();
        assert_eq!((v.columns(), v.page_at(v.y + 20.)), (1, 4));
    }
    #[test]
    fn a_page_that_does_not_fit_is_read_by_parts() {
        let mut v = view([0., 0., 700., 400.]);
        v.read_wide(true);
        v.area = [0., 0., 700., 400.];
        v.fit_reading();
        let mut seen = vec![];
        for _ in 0..40 {
            seen.push((v.page_at(v.y + 20.), v.y));
            v.turn_over(false);
        }
        assert!(seen.windows(2).all(|w| w[1].1 >= w[0].1 && w[1].1 - w[0].1 <= 400.), "{seen:?}");
        assert_eq!(v.pages_read().1, 5);
        for _ in 0..40 {
            v.turn_over(true);
        }
        assert_eq!(v.y, 0.);
    }
}
