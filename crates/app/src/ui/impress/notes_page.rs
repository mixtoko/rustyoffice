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
    /// Font and size of the notes on the screen: `size` in the panel, and in the page those of
    /// the notes master, as they will be printed.
    pub(super) fn notes_type(&mut self, size: f32) -> (String, f32) {
        if self.extra.mode != Mode::NotesPage {
            return ("Carlito".into(), size);
        }
        let look = self.notes_page();
        let z = self.position.canvas[2] / look.size.0;
        (look.font.unwrap_or_else(|| "Carlito".into()), (look.letters * z).max(7.))
    }
    /// What the page has around: the line of the slide, header, date, footer and number.
    pub(super) fn notes_page_edges(&mut self, f: &mut Fonts, t: &Theme) -> Vec<Command> {
        use crate::ui::imposition::{fit, notes_edges, scale_cmd, sheet};
        if self.extra.mode != Mode::NotesPage {
            return vec![];
        }
        let look = self.notes_page();
        let ((sw, sh), p) = (self.sizes(), self.position);
        let mut o: Vec<Command> = render::frame(p.ox, p.oy, sw * p.k, sh * p.k, 1., t.line).into_iter().collect();
        // They are placed on the paper, where the page of the master is centred.
        let (kp, px, py) = fit(look.size, [0., 0., sheet().0, sheet().1]);
        let z = p.canvas[2] / look.size.0 / kp;
        let mut edges = notes_edges(&look, self.current, f);
        edges.iter_mut().for_each(|c| scale_cmd(c, z, p.canvas[0] - px * z, p.canvas[1] - py * z));
        // Whole inside the page, all the lines of the header together, and those of the footer.
        let (top, foot) = (p.canvas[1], p.canvas[1] + p.canvas[3]);
        let (mut down, mut up) = (0f32, 0f32);
        for c in &edges {
            if let Command::Text { y, size, .. } = c {
                if *y < (top + foot) / 2. {
                    down = down.max(top + size - y);
                } else {
                    up = up.max(y - (foot - size / 2.));
                }
            }
        }
        for c in &mut edges {
            if let Command::Text { y, .. } = c {
                *y += if *y < (top + foot) / 2. { down } else { -up };
            }
        }
        o.extend(edges);
        o
    }
}
