//! Text with format in rows, for the speaker notes: the panel below the slide, the notes page,
//! the presenter console and the printer. Rows break as in `wrap`; each one has its stretches of
//! letters that look the same, and the first of a list its sign or number.
use super::*;
use presentation::{NoteLook, Notes};
use render::{Dash, Face, Shape};

/// Indent of a list, and of each level, over the size of the letters.
const INDENT: f32 = 1.5;

#[derive(Debug)]
struct Piece {
    a: usize,
    x: f32,
    look: NoteLook,
    shape: Arc<Shape>,
}
#[derive(Debug)]
struct Row {
    /// Bytes of the text, without the line break.
    a: usize,
    b: usize,
    /// Where the text starts.
    x: f32,
    mark: Option<Arc<Shape>>,
    pieces: Vec<Piece>,
}
#[derive(Debug)]
pub(in crate::ui) struct Rich {
    rows: Vec<Row>,
    pub step: f32,
    size: f32,
    /// From the top of a row to its base line.
    ascent: f32,
}

/// Lays the notes out in `w` points at `size`, with the font `font`.
pub(in crate::ui) fn layout(f: &mut Fonts, n: &Notes, font: &str, w: f32, size: f32) -> Rich {
    let normal = f.find(font, false, false);
    let mut faces: HashMap<(bool, bool), Arc<Face>> = HashMap::new();
    let marks = n.marks();
    let mut rows: Vec<Row> = vec![];
    for (k, (begin, end)) in n.line_ranges().into_iter().enumerate() {
        let line = n.lines.get(k).cloned().unwrap_or_default();
        let list = line.list != presentation::NoteList::None;
        let indent = (line.level as f32 + list as u8 as f32) * INDENT * size;
        let x = indent.min((w - 4. * size).max(0.));
        let w = (w - x).max(size);
        let mut mark = marks.get(k).filter(|m| !m.is_empty()).map(|m| f.shape_text(&normal, m));
        // Stretches of the line that look the same.
        let mut parts: Vec<(usize, usize, NoteLook)> = vec![];
        let mut at = begin;
        for (e, look) in &n.runs {
            if *e > at && at < end {
                parts.push((at, (*e).min(end), *look));
                at = (*e).min(end);
            }
        }
        if at < end {
            parts.push((at, end, NoteLook::default()));
        }
        let mut face = |f: &mut Fonts, l: &NoteLook| faces.entry((l.bold, l.italic)).or_insert_with(|| f.find(font, l.bold, l.italic)).clone();
        // Where the rows start.
        let mut starts = vec![begin];
        let shaped: Vec<Arc<Shape>> = parts.iter().map(|(a, b, l)| { let face = face(f, l); f.shape_text(&face, &n.text[*a..*b]) }).collect();
        if shaped.iter().map(|s| s.width).sum::<f32>() * size > w {
            let bytes = n.text.as_bytes();
            let (mut start, mut x0, mut x) = (begin, 0f32, 0f32);
            let mut after_space: Option<(usize, f32)> = None;
            for (s, (a, ..)) in shaped.iter().zip(&parts) {
                for g in s.glyphs.iter() {
                    let k = a + g.byte as usize;
                    let space = bytes.get(k) == Some(&b' ');
                    if k > start && !space && (x + g.advance - x0) * size > w {
                        let (nk, nx) = after_space.filter(|p| p.0 > start).unwrap_or((k, x));
                        starts.push(nk);
                        (start, x0, after_space) = (nk, nx, None);
                    }
                    x += g.advance;
                    if space {
                        after_space = Some((k + 1, x));
                    }
                }
            }
        }
        for (j, a) in starts.iter().enumerate() {
            let b = starts.get(j + 1).copied().unwrap_or(end);
            let mut at = x;
            let mut pieces = vec![];
            for (pa, pb, look) in &parts {
                let (pa, pb) = ((*pa).max(*a), (*pb).min(b));
                if pa < pb {
                    let face = face(f, look);
                    let shape = f.shape_text(&face, &n.text[pa..pb]);
                    let width = shape.width * size;
                    pieces.push(Piece { a: pa, x: at, look: *look, shape });
                    at += width;
                }
            }
            rows.push(Row { a: *a, b, x, mark: mark.take(), pieces });
        }
    }
    Rich { rows, step: normal.height() * size, size, ascent: (normal.ascent + normal.line_gap) * size }
}

impl Rich {
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn starts(&self) -> Vec<usize> {
        self.rows.iter().map(|r| r.a).collect()
    }
    /// Where byte `i` is within a row.
    pub fn x_in(&self, row: usize, i: usize) -> f32 {
        let Some(r) = self.rows.get(row) else { return 0. };
        match r.pieces.iter().rev().find(|p| p.a <= i) {
            Some(p) => p.x + p.shape.x_of(i - p.a) * self.size,
            None => r.x,
        }
    }
    fn end(&self, row: usize) -> f32 {
        self.rows.get(row).map_or(0., |r| r.pieces.last().map_or(r.x, |p| p.x + p.shape.width * self.size))
    }
    /// Byte under a point, from the top left corner of the text.
    pub fn byte_at(&self, x: f32, y: f32) -> usize {
        let k = ((y / self.step).floor().max(0.) as usize).min(self.rows.len().saturating_sub(1));
        let Some(r) = self.rows.get(k) else { return 0 };
        match r.pieces.iter().rev().find(|p| p.x <= x).or(r.pieces.first()) {
            Some(p) => (p.a + p.shape.byte_at((x - p.x) / self.size)).min(r.b),
            None => r.a,
        }
    }
    /// The rows from `first` to `last`, with the top of the text at `y`.
    pub fn paint(&self, o: &mut Vec<Command>, x: f32, y: f32, color: u32, rows: std::ops::Range<usize>) {
        let size = self.size;
        for k in rows {
            let Some(r) = self.rows.get(k) else { break };
            let base = y + k as f32 * self.step + self.ascent;
            if let Some(m) = &r.mark {
                o.push(Command::Text { x: x + (r.x - INDENT * size).max(0.), y: base, size, color, shape: m.clone(), rotation: 0. });
            }
            for p in &r.pieces {
                let color = p.look.color.unwrap_or(color);
                let width = p.shape.width * size;
                o.push(Command::Text { x: x + p.x, y: base, size, color, shape: p.shape.clone(), rotation: 0. });
                for y in [p.look.underline.then_some(base + size * 0.12), p.look.strike.then_some(base - size * 0.27)].into_iter().flatten() {
                    o.push(Command::Line { x0: x + p.x, y0: y, x1: x + p.x + width, y1: y, thickness: (size / 15.).max(0.6), color, dash: Dash::Solid });
                }
            }
        }
    }
}

/// The last notes laid out, while they, their width and their size are the same.
#[derive(Default)]
pub(in crate::ui) struct Cache {
    last: Option<(Notes, String, u32, u32, Arc<Rich>)>,
}
impl Cache {
    pub(in crate::ui) fn of(&mut self, f: &mut Fonts, n: &Notes, font: &str, w: f32, size: f32) -> Arc<Rich> {
        if let Some((m, t, a, b, r)) = &self.last {
            if (*a, *b) == (w.to_bits(), size.to_bits()) && t == font && m == n {
                return r.clone();
            }
        }
        let r = Arc::new(layout(f, n, font, w, size));
        self.last = Some((n.clone(), font.into(), w.to_bits(), size.to_bits(), r.clone()));
        r
    }
}

impl App {
    /// The notes being typed, with their selection and the cursor's row in sight.
    pub(super) fn paint_rich_field(&mut self, o: &mut Vec<Command>, c: &TextField, bbox: Rect, r: &Arc<Rich>, size: f32, color: u32, t: &Theme) -> bar::DrawnField {
        let [x, y, w, h] = bbox;
        let (step, starts) = (r.step, r.starts());
        let lc = wrap::row_of(&starts, c.cur);
        let y0 = y + 1. - ((lc + 1) as f32 * step - h + 2.).max(0.);
        let first = (((y - y0) / step).floor().max(0.) as usize).min(r.len());
        let last = ((((y + h - y0) / step).ceil().max(0.)) as usize + 1).min(r.len());
        o.push(Command::Clip { x: x - 1., y, w: w + 2., h });
        let (sa, sb) = c.range();
        for k in first..last {
            let (a, b) = (r.rows[k].a, r.rows[k].b);
            if sa != sb && sa <= b && sb > a {
                let p = if sa > a { r.x_in(k, sa) } else { r.rows[k].x };
                let q = if sb < b { r.x_in(k, sb) } else { r.end(k) + size * 0.3 };
                o.push(Command::Overlay { x: x + p, y: y0 + k as f32 * step, w: (q - p).max(0.), h: step, color: t.accent, alpha: 0.3 });
            }
        }
        r.paint(o, x, y0, color, first..last);
        o.push(Command::Rect { x: x + r.x_in(lc, c.cur), y: y0 + lc as f32 * step, w: 1.3, h: step, color });
        o.push(Command::EndClip);
        let face = self.fonts.find("Carlito", false, false);
        bar::DrawnField { bbox, dx: 0., y0, step, size, face, wrap: starts, rich: Some(r.clone()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presentation::NoteList;

    #[test]
    fn rows_bytes_and_places() {
        let mut f = Fonts::default();
        let bold = NoteLook { bold: true, ..Default::default() };
        let mut n = Notes::from("uno dos tres cuatro cinco seis siete ocho nueve\nlista corta\n\nfin");
        let end = n.text.len();
        n.runs = vec![(4, NoteLook::default()), (30, bold), (end, NoteLook { color: Some(0xFF0000), ..Default::default() })];
        n.lines[1].list = NoteList::Bullet('•');
        let r = layout(&mut f, &n, "Carlito", 90., 10.);
        assert!(r.len() > 5);
        let starts = r.starts();
        assert!(starts.windows(2).all(|p| p[0] < p[1]));
        assert!(r.rows.iter().all(|k| r.rows.iter().position(|x| x.a == k.a).is_some() && k.pieces.last().is_none_or(|p| p.x + f.shape_text(&p.shape.faces[0], p.shape.text.trim_end()).width * 10. <= 91.)));
        // Each byte is found again where it is drawn.
        for i in (0..end).filter(|i| n.text.is_char_boundary(*i)) {
            let k = wrap::row_of(&starts, i);
            assert_eq!(r.byte_at(r.x_in(k, i) + 0.01, (k as f32 + 0.5) * r.step), i, "byte {i}");
        }
        let k = wrap::row_of(&starts, n.text.find("lista").unwrap());
        assert!(r.rows[k].mark.is_some() && r.rows[k].x > 10. && r.rows[0].mark.is_none());
        let mut o = vec![];
        r.paint(&mut o, 0., 0., 0, 0..r.len());
        assert!(o.iter().any(|c| matches!(c, Command::Text { color: 0xFF0000, .. })) && o.iter().any(|c| matches!(c, Command::Text { color: 0, .. })));
        assert_eq!(layout(&mut f, &Notes::from(""), "Carlito", 90., 10.).byte_at(50., 50.), 0);
    }
}
