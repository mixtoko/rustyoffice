//! The pages one after another without the blank between them: only what is between the header and
//! the footer of each one is seen, with a line where the next begins. The pages are the same, and
//! every place of them is where it was, counting from the corner of its page: that corner is above
//! what is seen.
use super::*;

/// Between two pages, in logical pixels.
const GAP: f64 = 5.;
/// Left of the blank over and under the text, in points.
const EDGE: f32 = 9.;
/// How far from the line between two pages the mouse still is on it.
const NEAR: f64 = 3.;

/// What is seen of each page, while the rest is hidden.
#[derive(Clone, Default)]
pub(super) struct Blank {
    on: bool,
    /// Where it begins and ends, in points. None if the pages are seen whole.
    bands: Vec<(f32, f32)>,
}
impl Blank {
    pub fn is_hidden(&self) -> bool {
        !self.bands.is_empty()
    }
    /// What is hidden over what is seen of a page.
    pub fn over(&self, i: usize) -> f32 {
        self.bands.get(i).map_or(0., |b| b.0)
    }
    /// Where what is seen of a page begins, and how much it is.
    pub fn seen(&self, i: usize, height: f32) -> [f32; 2] {
        self.bands.get(i).map_or([0., height], |b| [b.0, b.1 - b.0])
    }
}
/// Over the page of a row.
pub(super) fn gaps(row: usize) -> f64 {
    FIGURE_SPACE as f64 + GAP * row as f64
}

impl WordView {
    /// The blank is hidden now: with several pages in a row, as a web page or in a reading it is not.
    #[cfg(test)]
    pub fn hides_blank(&self) -> bool {
        self.blank.is_hidden()
    }
    /// Where each page begins, if the blank is hidden. Returns whether it is.
    pub(super) fn measure_blank(&mut self) -> bool {
        self.blank.bands.clear();
        if !self.blank.on || self.columns() > 1 || self.is_reading() || self.laid_as_web() {
            return false;
        }
        let mut y = 0f64;
        for g in &self.pages {
            let (a, b) = g.between_edges();
            let (a, b) = ((a - EDGE).max(0.), (b + EDGE).min(g.height));
            self.blank.bands.push((a, b));
            self.cap.push(y);
            y += (b - a) as f64;
        }
        self.cap.push(y);
        true
    }
    /// Some pages are others now, or are seen in another way.
    pub(super) fn blank_again(&mut self) {
        if self.blank.on {
            self.measure_port();
        }
        if self.in_other(|v| v.blank.on) == Some(true) {
            self.measure_other();
        }
    }
    /// Before painting: the blank goes or comes back, if it has to. The header and the footer that
    /// are being written are seen.
    pub(super) fn follow_blank(&mut self) {
        let on = self.no_blank && !self.in_story && self.slides.is_none();
        if on == self.blank.on || self.held {
            return;
        }
        // The cursor stays where it is seen, or what is in the middle.
        let height = self.area[3] as f64;
        let cursor = self.cursor().filter(|_| !self.resting).map(|(i, c)| (i, (c[1] + c[3] / 2.) as f64));
        let at = |v: &Self, (i, y): (usize, f64)| v.top(i) + y * v.k() as f64;
        let place = cursor.filter(|c| (self.y..=self.y + height).contains(&at(self, *c))).unwrap_or_else(|| {
            let i = self.page_at(self.y + height / 2.);
            (i, (self.y + height / 2. - self.top(i)) / self.k() as f64)
        });
        let (was, from_top) = (at(self, place), self.y < 1.);
        self.blank.on = on;
        self.measure_port();
        self.y = if from_top && at(self, place) <= height { 0. } else { self.y + at(self, place) - was };
        // Not under the first line, or past the last one.
        self.shift(0., 0.);
    }
    /// The mouse is between two pages, or over the first one.
    pub fn on_blank(&self, x: f32, y: f32) -> bool {
        if self.pages.is_empty() || self.columns() > 1 || self.laid_as_web() || self.is_reading() || self.slides.is_some() || !crate::inside(self.area, x, y) {
            return false;
        }
        let at = self.y + (y - self.area[1]) as f64;
        let near = if self.blank.is_hidden() { NEAR } else { 0. };
        // The page below the mouse, and the one after it.
        let i = self.page_at(at);
        [i, i + 1].into_iter().filter(|j| *j < self.pages.len()).any(|j| {
            let gap = if j == 0 { FIGURE_SPACE as f64 } else { self.gaps(1) - self.gaps(0) };
            let (left, wide) = (self.origin(j).0, self.pages[j].width * self.k());
            let end = self.starts(j);
            at < end + near && at >= end - gap - near && x >= left && x <= left + wide
        })
    }
}

#[cfg(test)]
#[path = "blank_tests.rs"]
mod tests;
