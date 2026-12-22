//! Text runs to editable text: the pieces of one line joined in one box, and consecutive lines
//! of a paragraph (same left edge, same size, regular spacing, each line full up to where the
//! next word would not fit) in one wrapping box.
use crate::content::{Paint, Run};
use crate::embed;
use crate::font::Font;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub struct Span {
    pub text: String,
    pub font: Rc<Font>,
    pub size: f64,
    pub paint: Paint,
    pub variant: u16,
    pub strong: bool,
    /// Advances of the text at size 1, by the font of the file, and that of a space.
    pub ems: f64,
    space: f64,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub width: f64,
    pub size: f64,
    pub ascent: f64,
    pub spans: Vec<Span>,
    pub first_word: f64,
    /// The first word has ended (a space came after it).
    first_done: bool,
}

#[derive(Debug)]
pub struct Block {
    pub lines: Vec<Line>,
    /// Distance between baselines, for a paragraph of several lines.
    pub step: f64,
    pub justify: bool,
    /// Where its longest line ends.
    right: f64,
}

impl Line {
    fn end(&self) -> f64 {
        self.x + self.width
    }
    fn last_char(&self) -> Option<char> {
        self.spans.last().and_then(|s| s.text.chars().last())
    }
    fn push(&mut self, text: &str, r: &Run) {
        // Spaces cut from the start.
        let ems = r.ems - (r.text.chars().count() - text.chars().count()) as f64 * r.space;
        match self.spans.last_mut() {
            Some(s) if Rc::ptr_eq(&s.font, &r.font) && (s.size - r.size).abs() < 0.01 * r.size && s.paint == r.paint && s.variant == r.variant && s.strong == r.strong => {
                s.text.push_str(text);
                s.ems += ems;
            }
            _ => self.spans.push(Span { text: text.to_string(), font: r.font.clone(), size: r.size, paint: r.paint, variant: r.variant, strong: r.strong, ems, space: r.space }),
        }
    }
}

/// Where `r` would go in `l`: the gap before it, if it is on the same baseline.
fn gap(l: &Line, r: &Run) -> Option<f64> {
    if (l.angle - r.angle).abs() > 0.01 {
        return None;
    }
    let (dx, dy) = (r.x - l.x, r.y - l.y);
    let (c, s) = (l.angle.cos(), l.angle.sin());
    let along = dx * c + dy * s;
    let across = -dx * s + dy * c;
    let size = l.size.max(r.size);
    let same_size = (l.size - r.size).abs() < 0.2 * size;
    // Superscripts and subscripts of a smaller size may sit off the baseline.
    let limit = if same_size { 0.2 } else { 0.4 };
    if across.abs() > limit * size {
        return None;
    }
    let g = along - l.width;
    (g > -0.3 * size && g < 3. * size).then_some(g)
}

/// Height above the baseline at size 1, in the font it will be drawn with.
fn ascent(r: &Run) -> f64 {
    if r.variant == embed::NONE { r.font.ascent as f64 } else { embed::ASCENT as f64 }
}

/// Runs to lines, in the order of the content (which is almost always the reading order).
pub fn lines(runs: Vec<Run>) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    for r in runs {
        // The same text drawn again a hair away (a fake bold): once is enough.
        let dup = out.iter_mut().rev().take(4).find(|l| l.spans.iter().rev().take(8).any(|s| s.text.trim_end() == r.text.trim_end()) && (l.x - r.x).abs() < 0.15 * r.size && (l.y - r.y).abs() < 0.15 * r.size);
        if let Some(l) = dup {
            if l.spans.len() == 1 {
                l.spans[0].strong = true;
            }
            continue;
        }
        let n = out.len();
        let found = (n.saturating_sub(4)..n).rev().find_map(|i| gap(&out[i], &r).map(|g| (i, g)));
        match found {
            Some((i, g)) => {
                let l = &mut out[i];
                let starts = r.text.starts_with(' ');
                let spaced = g > 0.15 * r.size.min(l.size) && !starts && l.last_char() != Some(' ');
                if spaced {
                    if let Some(s) = l.spans.last_mut() {
                        s.text.push(' ');
                        s.ems += s.space;
                    }
                }
                if !l.first_done {
                    if spaced || starts {
                        l.first_done = true;
                    } else {
                        l.first_word = l.width + g + r.first_word;
                        l.first_done = r.text.contains(' ');
                    }
                }
                l.push(&r.text, &r);
                l.width = (g + l.width + r.width).max(l.width);
                if l.size < r.size {
                    l.ascent = ascent(&r) * r.size;
                    l.size = r.size;
                }
            }
            None => {
                let text = r.text.trim_start();
                let lead = r.width * (1. - text.chars().count() as f64 / r.text.chars().count().max(1) as f64);
                let mut l = Line { x: r.x + lead * r.angle.cos(), y: r.y + lead * r.angle.sin(), angle: r.angle, width: r.width - lead, size: r.size, ascent: ascent(&r) * r.size, spans: vec![], first_word: r.first_word - lead, first_done: text.contains(' ') };
                l.push(text, &r);
                out.push(l);
            }
        }
    }
    for l in &mut out {
        // Trailing spaces do not count in the width that is shown.
        if let Some(s) = l.spans.last_mut() {
            let t = s.text.trim_end().len();
            if t < s.text.len() {
                let gone = s.text[t..].chars().count() as f64;
                s.text.truncate(t);
                l.width = (l.width - gone * s.space * s.size).max(0.);
                s.ems -= gone * s.space;
            }
        }
        l.spans.retain(|s| !s.text.is_empty());
    }
    out.retain(|l| !l.spans.is_empty());
    out
}

fn horizontal(l: &Line) -> bool {
    l.angle.abs() < 0.001
}

/// Lines to boxes.
pub fn blocks(lines: Vec<Line>) -> Vec<Block> {
    let mut out: Vec<Block> = vec![];
    for l in lines {
        if let Some(b) = out.last_mut() {
            if joins(b, &l) {
                if b.lines.len() == 1 {
                    b.step = l.y - b.lines[0].y;
                }
                b.right = b.right.max(l.end());
                b.lines.push(l);
                continue;
            }
        }
        let right = l.end();
        out.push(Block { lines: vec![l], step: 0., justify: false, right });
    }
    // A longer line that came later may show that one before was not full: it ended there.
    let mut whole = vec![];
    for b in out {
        if b.lines.len() == 1 {
            whole.push(b);
            continue;
        }
        let mut rights: Vec<f64> = b.lines.iter().rev().scan(f64::MIN, |m, l| { *m = m.max(l.end()); Some(*m) }).collect();
        rights.reverse();
        let mut from = 0;
        let mut lines: Vec<Line> = vec![];
        for (i, l) in b.lines.into_iter().enumerate() {
            if let Some(p) = lines.last().filter(|p| !full(p, &l, rights[from])) {
                let right = lines.iter().map(|l| l.end()).fold(p.end(), f64::max);
                whole.push(Block { lines: std::mem::take(&mut lines), step: b.step, justify: false, right });
                from = i;
            }
            lines.push(l);
        }
        whole.push(Block { lines, step: b.step, justify: false, right: rights[from] });
    }
    let mut out = whole;
    for b in &mut out {
        let n = b.lines.len();
        if n >= 3 {
            let right = b.right;
            b.justify = b.lines[..n - 1].iter().all(|l| (right - l.end()).abs() < 1.5);
        }
    }
    out
}

fn joins(b: &Block, l: &Line) -> bool {
    let p = b.lines.last().expect("blocks are never empty");
    if !horizontal(p) || !horizontal(l) {
        return false;
    }
    let size = p.size;
    if (l.size - size).abs() > 0.05 * size || (l.x - b.lines[0].x).abs() > 0.3 * size {
        return false;
    }
    let step = l.y - p.y;
    if step < 0.9 * size || step > 1.7 * size || (b.lines.len() > 1 && (step - b.step).abs() > 0.06 * size) {
        return false;
    }
    // The previous line was full: the first word of this one would not have fitted after it.
    let right = b.right.max(l.end());
    full(p, l, right)
}

/// Whether the first word of `l` would not have fitted after `p`.
fn full(p: &Line, l: &Line, right: f64) -> bool {
    p.end() + 0.25 * p.size + l.first_word > right - 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::Run;

    fn run(x: f64, y: f64, text: &str, size: f64, font: &Rc<Font>) -> Run {
        let w = text.chars().count() as f64 * size * 0.5;
        let first = text.find(' ').map_or(w, |i| i as f64 * size * 0.5);
        Run { x, y, angle: 0., size, width: w, text: text.into(), font: font.clone(), paint: Paint { rgb: 0, alpha: 1. }, first_word: first, variant: embed::NONE, strong: false, ems: w / size, space: 0.5 }
    }

    #[test]
    fn pieces_lines_and_paragraphs() {
        let f = Rc::new(Font::fallback());
        let b = Rc::new(Font::fallback());
        // A line in three pieces, one bold, with a gap for a space and a kerning nudge.
        let runs = vec![
            run(10., 20., "Hola", 10., &f),
            run(32., 20., "mundo", 10., &b),
            run(57.2, 20., "!", 10., &b),
            // A paragraph of three lines: full, full, short.
            run(10., 40., "aaaa bbbb cccc", 10., &f),
            run(10., 52., "dddd eeee ffff", 10., &f),
            run(10., 64., "gg", 10., &f),
            // Next paragraph: its first word would have fitted after "gg".
            run(10., 76., "hhhh iiii jjjj", 10., &f),
            // A column far to the right.
            run(300., 76., "x", 10., &f),
        ];
        let ls = lines(runs);
        assert_eq!(ls.len(), 6, "{ls:#?}");
        assert_eq!(ls[0].spans.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(), ["Hola ", "mundo!"]);
        let bs = blocks(ls);
        assert_eq!(bs.iter().map(|b| b.lines.len()).collect::<Vec<_>>(), [1, 3, 1, 1]);
        assert!((bs[1].step - 12.).abs() < 1e-9);
        assert!(bs[1].justify);
    }

    #[test]
    fn fake_bold_and_superscripts() {
        let f = Rc::new(Font::fallback());
        let ls = lines(vec![run(10., 20., "Title", 12., &f), run(10.3, 20., "Title", 12., &f), run(40., 16., "2", 7., &f)]);
        assert_eq!(ls.len(), 1);
        assert_eq!(ls[0].spans.len(), 2);
    }
}
