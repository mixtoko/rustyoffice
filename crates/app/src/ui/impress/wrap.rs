//! Text wrapped to the width it is shown in, for the speaker notes (the panel below the slide and
//! the notes page) and the outline view. A text's rows are given by the byte where each starts:
//! every '\n' starts one, and long lines break after a space, or inside a word only when the word
//! does not fit alone. Only the rows in sight are drawn.
use super::*;
use ooxml::light_sort::LightSort as _;
use render::Face;

/// Bytes where the rows of `text` start when it is `w` points wide at `size`.
pub(crate) fn wrap(f: &mut Fonts, face: &Arc<Face>, text: &str, w: f32, size: f32) -> Vec<usize> {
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
                for (k, advance) in in_text_order(&s) {
                    let space = b.get(k) == Some(&b' ');
                    if k > start && !space && (x + advance - x0) * size > w {
                        let (nk, nx) = after_space.filter(|p| p.0 > start).unwrap_or((k, x));
                        starts.push(begin + nk);
                        (start, x0, after_space) = (nk, nx, None);
                    }
                    x += advance;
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
/// The letters of a line as they are read, with the byte and the width of each: those of a
/// right-to-left word are kept the other way round.
pub(super) fn in_text_order(s: &render::Shape) -> Vec<(usize, f32)> {
    let mut v: Vec<_> = s.glyphs.iter().map(|g| (g.byte as usize, g.advance)).collect();
    if render::bidi::has_rtl(&s.text) {
        v.light_sort_by_key(|g| g.0);
    }
    v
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
    if let Some(r) = &e.rich {
        return r.byte_at(x - e.bbox[0], y - e.y0);
    }
    let r = (((y - e.y0) / e.step).floor().max(0.) as usize).min(e.wrap.len().saturating_sub(1));
    let (a, b) = row(text, &e.wrap, r);
    let s = f.shape_line(&e.face, &text[a..b], None);
    a + s.byte_at((x - e.bbox[0] + e.dx - bar::from_right(&s, e.bbox[2], e.size)) / e.size).min(b - a)
}
/// Row of byte `a` and its bytes, for the marks of the spell checker.
pub(in crate::ui) fn row_around(text: &str, starts: &[usize], a: usize) -> (usize, usize, usize) {
    let r = row_of(starts, a);
    let (begin, end) = row(text, starts, r);
    (r, begin, end)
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
