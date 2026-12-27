//! The window split in two: the same pages seen from two places, each with its scroll and its zoom.
//! What is written in one is in the other, for there is one text and one layout of it.
//!
//! The fields of `WordView` are always those of the pane with the keyboard. The other one waits in
//! a `Port`, and is swapped in to paint it, to move it with the wheel, or when it is clicked.
use super::*;
use document::edit::TextPos;

/// Height of the bar between the panes.
const DIVIDER: f32 = 6.;
/// The least height of a pane, with its scroll bar.
const LEAST: f32 = 70.;

/// Where a pane looks at, and how.
#[derive(Default)]
struct Port {
    x: f64,
    y: f64,
    area: Rect,
    zoom: f32,
    touched: bool,
    fit: Option<Fit>,
    cols: u8,
    cap: Vec<f64>,
    extra: f32,
    blank: blank::Blank,
}
pub(super) struct Split {
    port: Port,
    /// Its cursor, to go back to it with the keyboard.
    sel: Option<(TextPos, TextPos)>,
    /// How much of the height the upper pane takes.
    share: f32,
    /// The pane with the keyboard is the lower one.
    below: bool,
}
/// Where the two panes and what is between them go, without their scroll bars.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Panes {
    pub active: Rect,
    pub other: Rect,
    pub divider: Rect,
}

impl WordView {
    pub fn is_split(&self) -> bool {
        self.split.is_some()
    }
    /// The pane with the keyboard is the lower one.
    pub fn is_below(&self) -> bool {
        self.split.as_ref().is_some_and(|s| s.below)
    }
    /// The panes that `whole` is shared out in, with horizontal scroll bars of this height. `None`
    /// in one piece, or when there is no room for two.
    pub fn panes(&self, whole: Rect, scrollbar: f32) -> Option<Panes> {
        let s = self.split.as_ref()?;
        let [x, y, w, h] = whole;
        let room = h + scrollbar - DIVIDER;
        if room < 2. * LEAST {
            return None;
        }
        let upper = (room * s.share).clamp(LEAST, room - LEAST).round();
        let a = [x, y, w, upper - scrollbar];
        let b = [x, y + upper + DIVIDER, w, room - upper - scrollbar];
        let (active, other) = if s.below { (b, a) } else { (a, b) };
        Some(Panes { active, other, divider: [x, y + upper, w + scrollbar, DIVIDER] })
    }
    /// In two, both looking at the same place, or in one piece again: the pane with the keyboard stays.
    pub fn toggle_split(&mut self) {
        if self.split.take().is_some() {
            return;
        }
        let port = Port { x: self.x, y: self.y, area: self.area, zoom: self.zoom, touched: self.touched, fit: self.fit, cols: self.cols, cap: self.cap.clone(), extra: self.extra, blank: self.blank.clone() };
        // The cursor was in sight, and now it may be under the other pane.
        let seen = self.cursor().is_some_and(|(i, c)| {
            let y = self.origin(i).1 + c[1] * self.k();
            y >= self.area[1] && y <= self.area[1] + self.area[3]
        });
        self.split = Some(Box::new(Split { port, sel: None, share: 0.5, below: false }));
        self.area[3] = (self.area[3] / 2. - DIVIDER).max(0.);
        if seen {
            self.reveal_cursor();
        }
    }
    /// The bar between the panes goes to this height of the window. Returns whether it is out of
    /// them, that is, one of them is not wanted.
    pub fn move_divider(&mut self, whole: Rect, scrollbar: f32, y: f32) -> bool {
        let Some(s) = &mut self.split else { return false };
        let room = (whole[3] + scrollbar - DIVIDER).max(1.);
        let upper = y - whole[1] - DIVIDER / 2.;
        s.share = (upper / room).clamp(0., 1.);
        upper < LEAST / 2. || upper > room - LEAST / 2.
    }
    /// The bar was let go at an edge: the pane that was left with no room goes away.
    pub fn close_pane(&mut self) {
        let Some(s) = &self.split else { return };
        if (s.share > 0.5) == s.below {
            self.swap_panes();
        }
        self.split = None;
    }
    fn swap_panes(&mut self) {
        let Some(s) = &mut self.split else { return };
        let p = &mut s.port;
        std::mem::swap(&mut self.x, &mut p.x);
        std::mem::swap(&mut self.y, &mut p.y);
        std::mem::swap(&mut self.area, &mut p.area);
        std::mem::swap(&mut self.zoom, &mut p.zoom);
        std::mem::swap(&mut self.touched, &mut p.touched);
        std::mem::swap(&mut self.fit, &mut p.fit);
        std::mem::swap(&mut self.cols, &mut p.cols);
        std::mem::swap(&mut self.cap, &mut p.cap);
        std::mem::swap(&mut self.extra, &mut p.extra);
        std::mem::swap(&mut self.blank, &mut p.blank);
        s.below = !s.below;
    }
    /// Does something in the other pane, if there is one, and comes back to this one.
    pub fn in_other<T>(&mut self, f: impl FnOnce(&mut WordView) -> T) -> Option<T> {
        self.split.as_ref()?;
        self.swap_panes();
        let was = std::mem::replace(&mut self.resting, true);
        let r = f(self);
        self.resting = was;
        self.swap_panes();
        Some(r)
    }
    /// The other pane is the one that everything is done in, until this is called again.
    pub fn turn_pane(&mut self) {
        if self.split.is_some() {
            self.swap_panes();
            self.resting = !self.resting;
        }
    }
    /// The keyboard goes to the other pane. With `back`, to where its cursor was; otherwise what is
    /// selected stays, for a click or a selection that goes on there.
    pub fn change_pane(&mut self, back: bool) {
        if self.split.is_none() {
            return;
        }
        let now = self.selection().ok();
        self.swap_panes();
        let was = self.split.as_mut().and_then(|s| std::mem::replace(&mut s.sel, now));
        if back && self.editing.is_some() {
            self.come_back(was);
        }
    }
    fn come_back(&mut self, was: Option<(TextPos, TextPos)>) {
        self.cursor_moved();
        let whole = |s: TextPos| self.editing.as_ref().map(|e| e.ed.whole_letters(s)).filter(|s| self.pos_of(*s).is_some());
        match was.and_then(|s| whole(s.0).zip(whole(s.1))) {
            Some(s) => {
                self.in_story = self.editing.as_ref().is_some_and(|e| e.ed.in_story(s.1.p));
                self.sel = self.pos_of(s.0).zip(self.pos_of(s.1));
            }
            // It never had one, or its text is gone: the first line in sight.
            None => {
                self.in_story = false;
                self.sel = None;
                self.start_here();
            }
        }
    }
    /// The pages of the other pane have been made again.
    pub(super) fn measure_other(&mut self) {
        self.in_other(|v| {
            v.measure_port();
            v.measure_balloons_here();
        });
    }
    /// The first page in sight in the other pane.
    pub(super) fn other_page(&mut self) -> Option<usize> {
        self.in_other(|v| v.page_at(v.y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WHOLE: Rect = [0., 100., 600., 600.];
    fn view(n: usize) -> WordView {
        let mut v = WordView::fresh(vec![Page { width: 200., height: 300., ..Default::default() }; n]);
        v.area = WHOLE;
        v
    }

    #[test]
    fn each_pane_has_its_place_and_its_zoom() {
        let mut v = view(20);
        v.go_to_page(3);
        assert_eq!(v.panes(WHOLE, 14.), None);
        v.toggle_split();
        let p = v.panes(WHOLE, 14.).unwrap();
        // All the height is shared out, each with its scroll bar.
        assert_eq!(p.active[1], 100.);
        assert_eq!(p.divider[1], p.active[1] + p.active[3] + 14.);
        assert_eq!(p.other[1] + p.other[3], 700.);
        // Both look at the same, until one of them moves.
        assert_eq!(v.other_page(), Some(2), "its end is in sight");
        v.go_to_page(9);
        assert_eq!(v.other_page(), Some(2), "its end is in sight");
        v.in_other(|v| v.set_zoom(2.));
        assert_eq!((v.zoom, v.is_below()), (1., false));
        v.change_pane(false);
        assert_eq!((v.zoom, v.is_below(), v.page_at(v.y + 20.)), (2., true, 3));
        assert_eq!(v.panes(WHOLE, 14.).map(|q| (q.active, q.other)), Some((p.other, p.active)));
        // Pages in a row are of one of them, also after they are made again.
        v.set_columns(2);
        let n = v.pages.clone();
        v.set_pages(n);
        assert_eq!(v.columns(), 2);
        assert_eq!(v.cap.last(), Some(&3000.));
        assert_eq!(v.in_other(|v| (v.columns(), v.cap.last().copied())), Some((1, Some(6000.))));
        v.toggle_split();
        assert!(!v.is_split() && v.zoom == 2.);
    }
    #[test]
    fn the_divider_moves_and_closes() {
        let mut v = view(20);
        v.toggle_split();
        v.in_other(|v| v.go_to_page(7));
        assert!(!v.move_divider(WHOLE, 14., 300.));
        let p = v.panes(WHOLE, 14.).unwrap();
        assert!((p.divider[1] + DIVIDER / 2. - 300.).abs() <= 1., "{p:?}");
        // Up to the edge: the upper one goes, and the lower one stays.
        assert!(v.move_divider(WHOLE, 14., 101.));
        assert!(v.panes(WHOLE, 14.).is_some_and(|p| p.active[3] > 0.));
        v.close_pane();
        assert_eq!((v.is_split(), v.page_at(v.y + 20.)), (false, 7));
        v.toggle_split();
        v.go_to_page(2);
        assert!(v.move_divider(WHOLE, 14., 699.));
        v.close_pane();
        assert_eq!((v.is_split(), v.page_at(v.y + 20.)), (false, 2));
        // With no room, one of them is what is seen.
        v.toggle_split();
        assert_eq!(v.panes([0., 0., 600., 100.], 14.), None);
    }
}
