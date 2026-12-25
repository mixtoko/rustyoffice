//! The groups as they were last drawn: while they say the same, their pixels are put there
//! again instead of drawing hundreds of strokes at each key.
use super::*;
use render::{red, Canvas};

pub(super) struct Kept {
    commands: Vec<Command>,
    /// Width of the window and scale.
    size: (usize, u32),
    px: Vec<u32>,
}

/// The same drawing. The texts are kept once shaped, so that the same one is in the same place.
fn same(a: &Command, b: &Command) -> bool {
    use Command::*;
    match (a, b) {
        (Rect { x, y, w, h, color }, Rect { x: x2, y: y2, w: w2, h: h2, color: c2 }) => (x, y, w, h, color) == (x2, y2, w2, h2, c2),
        (Line { x0, y0, x1, y1, thickness, color, dash }, Line { x0: a0, y0: b0, x1: a1, y1: b1, thickness: t, color: c, dash: d }) => (x0, y0, x1, y1, thickness, color, dash) == (a0, b0, a1, b1, t, c, d),
        (Polygon { points, color }, Polygon { points: p, color: c }) => color == c && points == p,
        (Text { x, y, size, color, shape, rotation }, Text { x: x2, y: y2, size: s, color: c, shape: f, rotation: r }) => (x, y, size, color, rotation) == (x2, y2, s, c, r) && std::sync::Arc::ptr_eq(shape, f),
        (Clip { x, y, w, h }, Clip { x: x2, y: y2, w: w2, h: h2 }) => (x, y, w, h) == (x2, y2, w2, h2),
        (EndClip, EndClip) => true,
        _ => false,
    }
}

impl App {
    /// Paints everything over the document. What is drawn with `from..to` are the groups, which
    /// cover all that is under them.
    pub(in crate::ui) fn paint_commands(&mut self, l: &mut Canvas, o: &[Command], e: f32) {
        let Some((from, to)) = self.ribbon.drawn.take() else {
            self.ribbon.kept = None;
            return self.painter.paint(l, o, e, 0., 0.);
        };
        self.painter.paint(l, &o[..from], e, 0., 0.);
        let top = TAB_HEIGHT + BAR_HEIGHT;
        let (y0, y1) = (red((top - 1.) * e).max(0) as usize, (red((top + HEIGHT) * e).max(0) as usize).min(l.height));
        let size = (l.width, e.to_bits());
        let mine = &o[from..to];
        match self.ribbon.kept.take().filter(|k| k.size == size && k.px.len() == y1.saturating_sub(y0) * l.width && k.commands.len() == mine.len() && k.commands.iter().zip(mine).all(|(a, b)| same(a, b))) {
            Some(k) => {
                l.dump(0, y0 as i32, l.width, y1.saturating_sub(y0), &k.px);
                self.ribbon.kept = Some(k);
            }
            None => {
                self.painter.paint(l, mine, e, 0., 0.);
                self.ribbon.kept = Some(Kept { commands: mine.to_vec(), size, px: l.rows(y0, y1).to_vec() });
            }
        }
        self.painter.paint(l, &o[to..], e, 0., 0.);
    }
}
