//! Text wrapped to the width it is shown in, for the speaker notes (the panel below the slide and
//! the notes page) and the outline view. A text's rows are given by the byte where each starts:
//! every '\n' starts one, and long lines break after a space, or inside a word only when the word
//! does not fit alone. Only the rows in sight are drawn.
use super::*;
use render::Face;

/// Bytes where the rows of `text` start when it is `w` points wide at `size`.
pub(in crate::ui) fn wrap(f: &mut Fonts, face: &Arc<Face>, text: &str, w: f32, size: f32) -> Vec<usize> {
    let w = w.max(size);
    let mut starts = vec![];
    let mut begin = 0;
    for line in text.split('\n') {
        starts.push(begin);
        let b = line.as_bytes();
        // Rows of short lines are known without shaping them glyph by glyph.
        if !line.is_empty() {
            let s = f.shape_text(face, line);
            if s.width * size > w {
                let (mut start, mut x0, mut x) = (0usize, 0f32, 0f32);
                let mut after_space: Option<(usize, f32)> = None;
                for g in s.glyphs.iter() {
                    let k = g.byte as usize;
                    let space = b.get(k) == Some(&b' ');
                    if k > start && !space && (x + g.advance - x0) * size > w {
                        let (nk, nx) = after_space.filter(|p| p.0 > start).unwrap_or((k, x));
                        starts.push(begin + nk);
                        (start, x0, after_space) = (nk, nx, None);
                    }
                    x += g.advance;
                    if space {
                        after_space = Some((k + 1, x));
                    }
                }
            }
        }
        begin += line.len() + 1;
    }
    starts
}
/// Row of byte `i`.
pub(in crate::ui) fn row_of(starts: &[usize], i: usize) -> usize {
    starts.partition_point(|s| *s <= i).saturating_sub(1)
}
/// Bytes of row `r`, without its '\n'.
pub(in crate::ui) fn row(text: &str, starts: &[usize], r: usize) -> (usize, usize) {
    let a = starts.get(r).copied().unwrap_or(text.len()).min(text.len());
    let b = match starts.get(r + 1) {
        Some(&n) if n > 0 && text.as_bytes().get(n - 1) == Some(&b'\n') => n - 1,
        Some(&n) => n,
        None => text.len(),
    };
    (a, b.max(a).min(text.len()))
}
/// Byte under the point (`x`, `y`) of a field drawn with rows.
pub(in crate::ui) fn byte_at(f: &mut Fonts, text: &str, e: &bar::DrawnField, x: f32, y: f32) -> usize {
    let r = (((y - e.y0) / e.step).floor().max(0.) as usize).min(e.wrap.len().saturating_sub(1));
    let (a, b) = row(text, &e.wrap, r);
    let s = f.shape_text(&e.face, &text[a..b]);
    a + s.byte_at((x - e.bbox[0] + e.dx) / e.size).min(b - a)
}
/// Row of byte `a` and its bytes, for the marks of the spell checker.
pub(in crate::ui) fn row_around(text: &str, starts: &[usize], a: usize) -> (usize, usize, usize) {
    let r = row_of(starts, a);
    let (begin, end) = row(text, starts, r);
    (r, begin, end)
}

/// Rows of the last text wrapped, by a key of the text and its width.
#[derive(Default)]
pub(in crate::ui) struct Rows {
    key: u64,
    starts: Vec<usize>,
}
impl Rows {
    /// Rows of `text`, wrapped again only when it or its width changed.
    pub(in crate::ui) fn of(&mut self, f: &mut Fonts, face: &Arc<Face>, text: &str, w: f32, size: f32) -> Vec<usize> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (text, w.to_bits(), size.to_bits(), face.key).hash(&mut h);
        let key = h.finish();
        if key != self.key || self.starts.is_empty() {
            (self.key, self.starts) = (key, wrap(f, face, text, w, size));
        }
        self.starts.clone()
    }
}

impl App {
    /// Rows of the speaker notes shown in the box `c`.
    pub(in crate::ui) fn notes_rows(&mut self, text: &str, c: Rect, face: &Arc<Face>, size: f32) -> Vec<usize> {
        let f = &mut self.fonts;
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Slides(v)) => v.extra.notes_rows.of(f, face, text, c[2], size),
            _ => wrap(f, face, text, c[2], size),
        }
    }
    /// An editable text in rows, with its selection and the cursor's row in sight.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui) fn paint_wrapped_field(&mut self, o: &mut Vec<Command>, c: &TextField, bbox: Rect, face: &Arc<Face>, size: f32, color: u32, t: &Theme, starts: Vec<usize>) -> bar::DrawnField {
        let [x, y, w, h] = bbox;
        let step = face.height() * size;
        let text = c.text.as_str();
        let position = |f: &mut Fonts, i: usize| {
            let r = row_of(&starts, i);
            let (a, b) = row(text, &starts, r);
            (r, f.shape_text(face, &text[a..b]).x_of(i.min(b) - a) * size)
        };
        let (lc, xc) = position(&mut self.fonts, c.cur);
        let y0 = y + 1. - ((lc + 1) as f32 * step - h + 2.).max(0.);
        let first = (((y - y0) / step).floor().max(0.) as usize).min(starts.len());
        let last = ((((y + h - y0) / step).ceil().max(0.)) as usize + 1).min(starts.len());
        o.push(Command::Clip { x: x - 1., y, w: w + 2., h });
        let (sa, sb) = c.range();
        for r in first..last {
            let (a, b) = row(text, &starts, r);
            let shape = self.fonts.shape_text(face, &text[a..b]);
            let top = y0 + r as f32 * step;
            if sa != sb && sa <= b && sb > a {
                let p = if sa > a { shape.x_of(sa - a) * size } else { 0. };
                let q = if sb < b { shape.x_of(sb - a) * size } else { shape.width * size + size * 0.3 };
                o.push(Command::Overlay { x: x + p, y: top, w: (q - p).max(0.), h: step, color: t.accent, alpha: 0.3 });
            }
            o.push(Command::Text { x, y: top + (face.ascent + face.line_gap) * size, size, color, shape, rotation: 0. });
        }
        o.push(Command::Rect { x: x + xc, y: y0 + lc as f32 * step, w: 1.3, h: step, color });
        o.push(Command::EndClip);
        bar::DrawnField { bbox, dx: 0., y0, step, size, face: face.clone(), wrap: starts }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_break_after_spaces() {
        let mut f = Fonts::default();
        let face = f.find("Carlito", false, false);
        let text = "uno dos tres cuatro cinco seis siete ocho\ncorta\n\nsupercalifragilisticoespialidoso";
        let one = f.shape_text(&face, "uno dos tres ").width * 10.;
        let s = wrap(&mut f, &face, text, one + 2., 10.);
        let rows: Vec<&str> = (0..s.len()).map(|r| row(text, &s, r)).map(|(a, b)| &text[a..b]).collect();
        assert_eq!(rows[0], "uno dos tres ");
        assert!(rows.iter().all(|r| f.shape_text(&face, r.trim_end()).width * 10. <= one + 2.), "{rows:?}");
        assert_eq!(rows.concat().replace(' ', ""), text.replace(['\n', ' '], ""));
        assert!(rows.contains(&"corta") && rows.contains(&""));
        // A word longer than the row is cut where it no longer fits.
        assert!(rows.iter().filter(|r| r.starts_with("super") || r.ends_with("doso")).count() >= 1);
        assert!(s.len() > 6);
        assert_eq!(row_of(&s, 0), 0);
        assert_eq!(row_of(&s, text.find("corta").unwrap() + 2), rows.iter().position(|r| *r == "corta").unwrap());
        // Without room problems, one row per line.
        assert_eq!(wrap(&mut f, &face, text, 10_000., 10.).len(), 4);
    }
}
