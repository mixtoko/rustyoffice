//! What a screen reader is told about slides and drawings: which slide, its title, and the
//! selected shape with its name and text (`ui::access`).
use super::SlidesView;
use crate::Rect;

pub(in crate::ui) struct Slide {
    /// Slide in view (from 0) and how many there are.
    pub index: usize,
    pub count: usize,
    pub title: String,
    pub drawing: bool,
    /// Where the slide is drawn in the window.
    pub rect: Rect,
    pub shape: Option<Shape>,
}
pub(in crate::ui) struct Shape {
    pub id: u32,
    pub name: String,
    pub rect: Rect,
    /// Its text in drawn lines: text, and whether a paragraph ends there.
    pub lines: Vec<(String, bool)>,
    /// Being typed in: anchor and cursor as (line, byte in the line).
    pub sel: Option<((usize, usize), (usize, usize))>,
    /// How many are selected.
    pub selected: usize,
}

impl SlidesView {
    pub(in crate::ui) fn access_slide(&mut self) -> Slide {
        let (index, count, drawing) = (self.current, self.num(), self.is_drawing());
        let title = self.title(index);
        let s = self.position;
        let (w, h) = self.sizes();
        let rect = [s.ox, s.oy, w * s.k, h * s.k];
        let shape = self.access_shape();
        Slide { index, count, title, drawing, rect, shape }
    }
    fn access_shape(&mut self) -> Option<Shape> {
        let id = self.text.as_ref().map(|t| t.shape).or_else(|| self.sel.first().copied())?;
        let selected = self.sel.len().max(1);
        let sheet = self.sheet.as_ref().filter(|h| h.i == self.current)?;
        let v = sheet.shapes.iter().find(|f| f.id == id)?;
        let (x0, y0) = self.to_screen(None, (v.bbox[0], v.bbox[1]));
        let rect = [x0, y0, v.bbox[2] * self.position.k, v.bbox[3] * self.position.k];
        // Lines as drawn, and where each piece starts in them.
        let mut lines: Vec<(String, bool)> = vec![];
        let mut keys: Vec<(usize, usize)> = vec![];
        // The last is how long an equation is, which is a single letter for the cursor.
        let mut pieces: Vec<(usize, usize, usize, usize, Option<usize>)> = vec![];
        if let Some(t) = &v.text {
            for c in &t.checkpoints {
                if keys.last() != Some(&(c.para, c.line)) {
                    if let (Some(l), Some(k)) = (lines.last_mut(), keys.last()) {
                        l.1 = k.0 != c.para;
                    }
                    keys.push((c.para, c.line));
                    lines.push((String::new(), false));
                }
                let l = lines.len() - 1;
                pieces.push((c.para, c.begin, l, lines[l].0.len(), c.is_equation().then(|| c.said().len())));
                lines[l].0 += c.said();
            }
        }
        let sel = self.text.as_ref().filter(|t| t.shape == id).map(|t| {
            let place = |pp: usize, pi: usize| {
                pieces
                    .iter()
                    .rev()
                    .find(|x| x.0 == pp && x.1 <= pi)
                    .map(|&(_, begin, l, at, equation)| {
                        let mut i = (at + equation.filter(|_| pi > begin).unwrap_or(pi - begin)).min(lines[l].0.len());
                        while !lines[l].0.is_char_boundary(i) {
                            i -= 1;
                        }
                        (l, i)
                    })
                    .unwrap_or((0, 0))
            };
            (place(t.anchor.p, t.anchor.i), place(t.cur.p, t.cur.i))
        });
        let (name, text) = self.editor.as_mut().and_then(|e| e.shape_label(self.current, id)).unwrap_or_default();
        if lines.is_empty() && !text.is_empty() {
            lines = text.lines().map(|l| (l.to_string(), true)).collect();
        }
        Some(Shape { id, name, rect, lines, sel, selected })
    }
}
