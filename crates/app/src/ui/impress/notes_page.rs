//! Notes Page view: a portrait page with the slide on top and its speaker notes below, as it is
//! printed. The slide and the notes are edited as in the normal view; only the place changes.
use super::more::Mode;
use super::*;

/// Width over height of the page (PowerPoint's notes page, 7.5 × 10 in).
const PAGE: f32 = 0.75;

impl SlidesView {
    /// After the normal layout: the page takes the slide's and the notes' space.
    pub(super) fn notes_page_layout(&mut self) {
        if self.extra.mode != Mode::NotesPage {
            return;
        }
        let (sw, sh) = self.sizes();
        let s = &mut self.position;
        let [x, y, w, _] = s.canvas;
        let h = s.notes[1] + s.notes[3] - y;
        let mut ph = (h - 32.).max(40.);
        let mut pw = ph * PAGE;
        if pw > w - 40. {
            pw = (w - 40.).max(30.);
            ph = pw / PAGE;
        }
        let page = [(x + (w - pw) / 2.).round(), y + 16., pw.round(), ph.round()];
        let k = (pw * 0.8 / sw.max(1.)).min(ph * 0.42 / sh.max(1.)).max(0.01);
        s.k = k;
        s.ox = (page[0] + (pw - sw * k) / 2.).round();
        s.oy = (page[1] + ph * 0.07).round();
        let top = s.oy + sh * k + ph * 0.05;
        s.notes = [page[0] + pw * 0.08, top, pw * 0.84, (page[1] + ph * 0.94 - top).max(20.)];
        s.canvas = page;
    }
    /// The white page under the slide and the notes.
    pub(super) fn paint_notes_page(&self, l: &mut Canvas, e: f32, t: &Theme) {
        if self.extra.mode != Mode::NotesPage {
            return;
        }
        let p = self.position.canvas;
        l.rect(p[0] * e, p[1] * e, p[2] * e, p[3] * e, t.line);
        l.rect((p[0] + 1.) * e, (p[1] + 1.) * e, (p[2] - 2.) * e, (p[3] - 2.) * e, 0xFFFFFF);
    }
}
