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
        let Some(i) = cut else { return self.raw_clipped(o, s, x, y + h / 2., w, SIZE, t.muted) };
        self.raw_label(o, &s[..i], x, y + h / 2. - SMALL * 0.6, SMALL, t.muted, false);
        self.raw_clipped(o, &s[i + 1..], x, y + h / 2. + SMALL * 0.6, w, SMALL, t.muted);
    }
}
