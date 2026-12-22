//! What the program says next to its menus: a long message takes two smaller lines.
use super::*;

const SMALL: f32 = SIZE - 2.;

impl App {
    pub(super) fn paint_note(&mut self, o: &mut Vec<Command>, s: &str, [x, y, w, h]: Rect, t: &Theme) {
        let mut cut = None;
        if self.raw_width(s, SIZE, false) > w {
            // As many words as fit in the first line.
            cut = s.match_indices(' ').map(|(i, _)| i).take(200).take_while(|i| self.raw_width(&s[..*i], SMALL, false) <= w).last();
        }
        if cut.is_none() && self.raw_width(s, SIZE, false) > w {
            self.note_over = Some(s.into());
            return;
        }
        let Some(i) = cut else { return self.raw_clipped(o, s, x, y + h / 2., w, SIZE, t.muted) };
        if self.raw_width(&s[i + 1..], SMALL, false) > w {
            // Not even in two lines: over the page, where all of it can be read.
            self.note_over = Some(s.into());
            return;
        }
        self.raw_label(o, &s[..i], x, y + h / 2. - SMALL * 0.6, SMALL, t.muted, false);
        self.raw_clipped(o, &s[i + 1..], x, y + h / 2. + SMALL * 0.6, w, SMALL, t.muted);
    }
    /// A notice for which the bar has no room, at the foot of the page.
    pub(super) fn paint_note_over(&mut self, o: &mut Vec<Command>, t: &Theme) {
        let Some(s) = self.note_over.take().filter(|_| self.prompt.is_none() && self.dialog.is_none()) else { return };
        let [x, y, w, h] = self.content;
        let lines = self.lines(&s, (w - 60.).clamp(100., 460.), SIZE, 4);
        let wide = lines.iter().map(|l| self.raw_width(l, SIZE, false)).fold(0f32, f32::max) + 24.;
        let high = lines.len() as f32 * 18. + 14.;
        let c = [x + (w - wide) / 2., y + h - high - 24., wide, high];
        o.push(Command::Overlay { x: c[0] + 2., y: c[1] + 3., w: wide, h: high, color: 0, alpha: 0.18 });
        o.push(Command::Rect { x: c[0], y: c[1], w: wide, h: high, color: t.bar });
        o.extend(render::frame(c[0], c[1], wide, high, 1., t.line));
        for (i, l) in lines.iter().enumerate() {
            self.raw_clipped(o, l, c[0] + 12., c[1] + 16. + i as f32 * 18., wide - 16., SIZE, t.text);
        }
    }
}
