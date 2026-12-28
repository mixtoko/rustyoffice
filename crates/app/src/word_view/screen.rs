//! What is seen on the screen and not on paper: the codes of the fields, and the text without pages
//! as wide as the window. There is one layout: printing, exporting and all that asks for pages puts
//! them back first (`as_printed`), and the next painting brings this again.
use super::*;
use document::edit::TextPos;
use render::Fonts;

/// White space over the first line.
const TOP: f32 = 12.;

/// What was chosen, whether or not the pages are like that now.
#[derive(Default)]
pub(super) struct Seen {
    codes: bool,
    web: bool,
    /// How the zoom followed the window, and the pages in a row, before.
    before: (Option<Fit>, u8),
}

impl WordView {
    pub fn is_web(&self) -> bool {
        self.seen.web
    }
    pub fn sees_codes(&self) -> bool {
        self.seen.codes
    }
    pub fn toggle_codes(&mut self) {
        self.seen.codes = !self.seen.codes;
    }
    pub fn set_web(&mut self, on: bool) {
        if on == self.seen.web {
            return;
        }
        self.seen.web = on;
        if on {
            self.leave_story();
            self.seen.before = (self.fit.take(), std::mem::replace(&mut self.cols, 1));
            self.in_other(|v| (v.fit, v.cols) = (None, 1));
        } else {
            (self.fit, self.cols) = self.seen.before;
            // Fitted again at the next painting.
            if self.fit.is_some() {
                self.area = [0.; 4];
            }
        }
        self.x = 0.;
        self.measure();
    }
    /// The pages laid out are of the text without pages.
    pub(super) fn laid_as_web(&self) -> bool {
        self.seen.web && self.preview.is_none() && self.editor().is_some_and(|e| e.doc.is_web())
    }
    /// Over the page of a row, in logical pixels.
    pub(super) fn gaps(&self, row: usize) -> f64 {
        if self.laid_as_web() {
            TOP as f64
        } else if self.blank.is_hidden() {
            blank::gaps(row)
        } else {
            FIGURE_SPACE as f64 * (row + 1) as f64
        }
    }
    /// Before painting in `width` logical pixels: the pages are made again if they are not as chosen.
    pub fn as_on_screen(&mut self, f: &mut Fonts, width: f32) {
        let on = !self.is_reading();
        let web = (self.seen.web && on && width > 0.).then(|| ((width / self.k() - self.extra).max(60.) * 4.).round() / 4.);
        self.see(f, self.seen.codes && on, web);
    }
    /// The pages as they are printed.
    pub(super) fn on_paper(&mut self, f: &mut Fonts) {
        self.see(f, false, None);
        // The gaps between them are back.
        self.shift(0., 0.);
    }
    fn see(&mut self, f: &mut Fonts, codes: bool, web: Option<f32>) {
        // The preview of a mail merge has its own pages, always as they are printed.
        if self.preview.is_some() {
            return;
        }
        let Some(e) = &mut self.editing else { return };
        let now = e.ed.doc.screen.as_ref().map_or((false, None), |s| (s.codes.is_some(), s.width));
        if now == (codes, web) {
            return;
        }
        // What is on top stays there.
        let top = self.top_text();
        let (s, more) = (self.ends(), self.more_texts());
        let Some(e) = &mut self.editing else { return };
        e.ed.see_codes(codes);
        e.ed.see_as_web(web);
        let doc = &e.ed.doc;
        let start = e.ed.start();
        // Not inside what is not seen now.
        let out = |p: TextPos| TextPos { i: doc.past_code(p.p, p.i, false), ..p };
        let t = s.as_ref().map_or((start, start), |s| (out(s.0), out(s.1)));
        self.matches.clear();
        self.redo(f, t);
        if s.is_err() {
            self.sel = None;
        }
        self.keep_ranges(more);
        self.measure();
        if let Some((p, d)) = top {
            if let Some(y) = self.pos_of(p).and_then(|p| self.height_of(p)) {
                self.scroll_to(true, y - d);
            }
        }
    }
    /// Whether the cursor is inside the window now.
    pub fn cursor_in_sight(&self) -> bool {
        self.cursor().is_some_and(|(page_idx, c)| {
            let y = self.top(page_idx) + (c[1] * self.k()) as f64;
            y + (c[3] * self.k()) as f64 > self.y && y < self.y + self.area[3] as f64
        })
    }
    pub fn show_cursor(&mut self) {
        self.reveal_cursor();
    }
    /// The first text in sight, and how far down it is.
    fn top_text(&self) -> Option<(TextPos, f64)> {
        if self.y <= 0. || self.area[3] <= 0. {
            return None;
        }
        let i = self.page_at(self.y);
        (i..self.pages.len().min(i + 3)).find_map(|page_idx| {
            let g = &self.pages[page_idx];
            let seen = |t: &&PageText| self.top(page_idx) + ((t.y + t.h) * self.k()) as f64 > self.y;
            let body = |t: &&PageText| t.source.p != 0 && self.editor().is_some_and(|e| e.in_body(t.source.p));
            let t = g.texts.iter().filter(body).find(seen)?;
            let y = self.top(page_idx) + (t.y * self.k()) as f64;
            Some((TextPos { p: t.source.p, i: t.source.begin }, y - self.y))
        })
    }
    fn height_of(&self, p: Pos) -> Option<f64> {
        let t = self.pages.get(p.page_idx)?.texts.get(p.txt)?;
        Some(self.top(p.page_idx) + (t.y * self.k()) as f64)
    }
    /// The code beside the cursor, that a key that deletes takes whole: first it is chosen.
    pub fn choose_code(&mut self, back: bool) -> bool {
        let Some((s, e)) = self.selection().ok().filter(|s| s.0 == s.1).zip(self.editor()) else { return false };
        let c = e.doc.codes(s.1.p).iter().find(|c| c.from < c.until && s.1.i == if back { c.until } else { c.from }).map(|c| (c.from, c.until));
        let Some((a, b)) = c else { return false };
        let at = |i| TextPos { p: s.1.p, i };
        self.go_to_pos((at(a), at(b)));
        true
    }
}
