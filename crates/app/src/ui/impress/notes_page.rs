//! Notes Page view: a portrait page with the slide on top and its speaker notes below, as it is
//! printed: with the places the notes master says. The slide and the notes are edited as in the normal view; only the place changes.
use super::more::Mode;
use super::*;

impl SlidesView {
    /// After the normal layout: the page takes the slide's and the notes' space.
    pub(super) fn notes_page_layout(&mut self) {
        if self.extra.mode != Mode::NotesPage {
            return;
        }
        let (sw, sh) = self.sizes();
        let look = self.notes_page();
        let ratio = look.size.0 / look.size.1;
        let s = &mut self.position;
        let [x, y, w, _] = s.canvas;
        let h = s.notes[1] + s.notes[3] - y;
        let mut ph = (h - 32.).max(40.);
        let mut pw = ph * ratio;
        if pw > w - 40. {
            pw = (w - 40.).max(30.);
            ph = pw / ratio;
        }
        let page = [(x + (w - pw) / 2.).round(), y + 16., pw.round(), ph.round()];
        let z = pw / look.size.0;
        let [bx, by, bw, bh] = look.slide.map(|v| v * z);
        let k = (bw / sw.max(1.)).min(bh / sh.max(1.)).max(0.01);
        s.k = k;
        s.ox = (page[0] + bx + (bw - sw * k) / 2.).round();
        s.oy = (page[1] + by + (bh - sh * k) / 2.).round();
        // Whole within the page, wherever the master says, and down to its foot as on paper.
        let [bx, by, bw, bh] = look.body.map(|v| v * z);
        let (left, top) = (bx.clamp(0., pw - 20.), by.clamp(0., (ph - 20.).max(0.)));
        s.notes = [page[0] + left, page[1] + top, bw.clamp(20., pw - left), bh.max(ph * 0.94 - top).clamp(20., (ph - top).max(20.))];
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
