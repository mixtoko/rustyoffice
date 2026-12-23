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
    /// How far over the baseline of the line it is, if it is a superscript, or under it.
    pub rise: f64,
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
    /// Its pieces were joined here.
    joints: Vec<Joint>,
    /// The space between its letters, if it was written with them apart ("T I T L E").
    pub apart: Option<f64>,
    /// After the bullet or number it begins with there is a tab: how far from its start the text is.
    pub hang: Option<f64>,
}

/// Where a run was joined to a line.
#[derive(Debug, Clone, Copy)]
struct Joint {
    /// The gap between both, at size 1, and the length of the line before it.
    gap: f64,
    before: f64,
    /// The space that was put there: its span and byte.
    space: Option<(usize, usize)>,
    /// A letter or two on each side.
    small: bool,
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
    /// Letters written one by one with a gap between them are words, not letters with spaces: only
    /// where the gap is clearly wider does a word end.
    fn close_up(&mut self) {
        let mut gaps: Vec<f64> = self.joints.iter().filter(|j| j.small).map(|j| j.gap).collect();
        if gaps.len() < 3 || gaps.len() * 5 < self.joints.len() * 4 {
            return;
        }
        gaps.sort_by(f64::total_cmp);
        let usual = gaps[gaps.len() / 2];
        let limit = usual + 0.1;
        let words = gaps.last().is_some_and(|g| *g > limit);
        let space = self.spans.first().map_or(0.25, |s| s.space);
        let letters = self.spans.iter().flat_map(|s| s.text.chars());
        let (named, all) = letters.filter(|c| *c != ' ').fold((0, 0), |n, c| (n.0 + usize::from(c.is_alphabetic()), n.1 + 1));
        // As wide as a space, or figures in columns: they may be on their own.
        if !(0.15..0.7).contains(&usual) || !words && (usual > 0.9 * space && usual < 1.1 * space || named * 2 < all) {
            return;
        }
        for (k, at) in self.joints.iter().rev().filter(|j| j.gap <= limit).filter_map(|j| j.space) {
            if let Some(s) = self.spans.get_mut(k).filter(|s| s.text[at..].starts_with(' ')) {
                s.text.remove(at);
                s.ems -= s.space;
            }
        }
        self.first_word = self.joints.iter().find(|j| j.gap > limit).map_or(self.width, |j| j.before);
        self.apart = Some(usual * self.size);
    }
    fn push(&mut self, text: &str, r: &Run, rise: f64) {
        // Spaces cut from the start.
        let ems = r.ems - (r.text.chars().count() - text.chars().count()) as f64 * r.space;
        match self.spans.last_mut() {
            Some(s) if Rc::ptr_eq(&s.font, &r.font) && (s.size - r.size).abs() < 0.01 * r.size && s.paint == r.paint && s.variant == r.variant && s.strong == r.strong && s.rise == rise => {
                s.text.push_str(text);
                s.ems += ems;
            }
            _ => self.spans.push(Span { text: text.to_string(), font: r.font.clone(), size: r.size, paint: r.paint, variant: r.variant, strong: r.strong, ems, space: r.space, rise }),
        }
    }
}

/// Where `r` would go in `l`: the gap before it, and how far under its baseline, if it is on the same
/// one or almost.
fn gap(l: &Line, r: &Run) -> Option<(f64, f64)> {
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
    // Next to letters of another size, something further than a space is another text.
    let most = if same_size { 3. } else { 0.5 };
    (g > -0.3 * size && g < most * size).then_some((g, across))
}

/// Height above the baseline at size 1, in the font it will be drawn with.
fn ascent(r: &Run) -> f64 {
    if r.variant == embed::NONE { r.font.ascent as f64 } else { embed::ASCENT as f64 }
}

/// Runs to lines, in the order of the content (which is almost always the reading order).
pub fn lines(runs: Vec<Run>) -> Vec<Line> {
    let mut out = vec![];
    for (l, mut runs) in joined(runs) {
        let mut cuts = columns(&l, &runs);
        if cuts.is_empty() {
            out.push(l);
            continue;
        }
        cuts.reverse();
        let mut cells: Vec<Vec<Run>> = cuts.into_iter().map(|at| runs.split_off(at)).collect();
        cells.push(runs);
        out.extend(cells.into_iter().rev().flat_map(joined).map(|x| x.0));
    }
    out
}

/// Runs of a line that begin another column: after a gap that no space between words has, neither
/// those of its own text nor those that justify it. The cells of a table are not one text.
fn columns(l: &Line, runs: &[Run]) -> Vec<usize> {
    // Letters written apart were already told from words, and what was left out is not known here.
    if l.apart.is_some() || l.joints.is_empty() || l.joints.len() + 1 != runs.len() {
        return vec![];
    }
    // The spaces inside the runs, as wide as they are drawn.
    let (mut wide, mut spaces) = (0., 0.);
    for r in runs {
        let n = r.text.trim().matches(' ').count() as f64;
        if n > 0. && r.size > 0. {
            wide += n * r.space + (r.width / r.size - r.ems);
            spaces += n;
        }
    }
    let gaps = || l.joints.iter().map(|j| j.gap);
    let (least, most) = (gaps().fold(f64::MAX, f64::min), gaps().fold(f64::MIN, f64::max));
    let limit = if spaces > 0. {
        let usual = (wide / spaces).clamp(0.1, 1.);
        (usual + 0.35).max(1.8 * usual).max(0.8)
    } else if l.joints.len() == 1 {
        1.2
    } else if most - least < 0.05 {
        // All the same: a justified line, unless they are too far.
        2.
    } else {
        // Word by word nothing says how wide a space is.
        1.4
    };
    let cut = |(i, j): &(usize, &Joint)| j.gap > limit && !(*i == 0 && is_label(&runs[0].text));
    let cuts: Vec<usize> = l.joints.iter().enumerate().filter(cut).map(|x| x.0 + 1).collect();
    // A heading with its number and a tab: in a table there would be more, or other numbers.
    if cuts == [1] && is_number(&runs[0].text) && runs[1].text.trim_start().starts_with(char::is_alphabetic) {
        return vec![];
    }
    cuts
}
/// The number of a heading, without a sign at its end: 1, 1.1.
fn is_number(s: &str) -> bool {
    let s = s.trim();
    s.len() <= 8 && s.split('.').all(|n| (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}
/// The bullet or the number of an item of a list, which goes with its text.
fn is_label(s: &str) -> bool {
    let s = s.trim();
    let sign = s.chars().last().is_some_and(|c| matches!(c, '.' | ')' | '-' | ':'));
    s.chars().count() <= 6 && (sign || !s.chars().any(char::is_alphanumeric))
}

/// The lines, each with the runs it was made of.
fn joined(runs: Vec<Run>) -> Vec<(Line, Vec<Run>)> {
    let mut out: Vec<Line> = vec![];
    let mut of: Vec<Vec<Run>> = vec![];
    for r in runs {
        // The same text drawn again a hair away (a fake bold): once is enough.
        let dup = out.iter_mut().zip(&mut of).rev().take(4).find(|(l, _)| (l.x - r.x).abs() < 0.15 * r.size && (l.y - r.y).abs() < 0.15 * r.size && l.spans.iter().rev().take(8).any(|s| s.text.trim_end() == r.text.trim_end()));
        if let Some((l, of)) = dup {
            if l.spans.len() == 1 {
                l.spans[0].strong = true;
                of.iter_mut().for_each(|r| r.strong = true);
            }
            continue;
        }
        let n = out.len();
        let found = (n.saturating_sub(4)..n).rev().find_map(|i| gap(&out[i], &r).map(|g| (i, g.0, g.1)));
        match found {
            Some((i, g, under)) => {
                let l = &mut out[i];
                // The largest letters say where the baseline is; the others are over or under it.
                let mut rise = 0.;
                if r.size < 0.8 * l.size {
                    rise = if under.abs() > 0.05 * l.size { -under } else { 0. };
                    l.ascent = l.ascent.max(ascent(&r) * r.size + rise);
                } else if l.size < 0.8 * r.size && under.abs() > 0.05 * r.size {
                    l.x -= under * l.angle.sin();
                    l.y += under * l.angle.cos();
                    l.spans.iter_mut().for_each(|s| s.rise += under);
                    l.ascent += under;
                }
                let starts = r.text.starts_with(' ');
                let spaced = g > 0.15 * r.size.min(l.size) && !starts && l.last_char() != Some(' ');
                let few = |t: &str| t.chars().nth(2).is_none();
                let small = few(&r.text) && l.joints.last().map_or_else(|| l.spans.iter().all(|s| few(&s.text)), |j| j.small);
                let space = l.spans.last().filter(|_| spaced).map(|s| (l.spans.len() - 1, s.text.len()));
                // The text of an item starts where it did, not at a space from its bullet.
                let label = l.joints.is_empty() && l.spans.len() == 1 && (is_label(&l.spans[0].text) || is_number(&l.spans[0].text) && r.text.starts_with(char::is_alphabetic));
                let tab = spaced && label && horizontal(l) && g > 0.45 * l.size;
                l.joints.push(Joint { gap: g / l.size, before: l.width, space, small });
                if tab {
                    l.hang = Some(l.width + g);
                    if let Some(s) = l.spans.last_mut() {
                        s.text.push('\t');
                        s.ems += g / s.size;
                    }
                } else if spaced {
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
                l.push(&r.text, &r, rise);
                l.width = (g + l.width + r.width).max(l.width);
                if l.size < r.size {
                    l.ascent = l.ascent.max(ascent(&r) * r.size);
                    l.size = r.size;
                }
                of[i].push(r);
            }
            None => {
                let text = r.text.trim_start();
                let lead = r.width * (1. - text.chars().count() as f64 / r.text.chars().count().max(1) as f64);
                let mut l = Line { x: r.x + lead * r.angle.cos(), y: r.y + lead * r.angle.sin(), angle: r.angle, width: r.width - lead, size: r.size, ascent: ascent(&r) * r.size, spans: vec![], first_word: r.first_word - lead, first_done: text.contains(' '), joints: vec![], apart: None, hang: None };
                l.push(text, &r, 0.);
                out.push(l);
                of.push(vec![r]);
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
        l.close_up();
        l.spans.retain(|s| !s.text.is_empty());
    }
    out.into_iter().zip(of).filter(|x| !x.0.spans.is_empty()).collect()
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
    // The lines of an item go on under its text; another one begins with its own bullet.
    let start = b.lines[0].x + b.lines[0].hang.unwrap_or(0.);
    if l.hang.is_some() || (l.size - size).abs() > 0.05 * size || (l.x - start).abs() > 0.3 * size {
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
    fn letters_written_apart_are_words() {
        let f = Rc::new(Font::fallback());
        // Each letter is 5 wide: those of a word are `by` apart, and the words `more`.
        let line = |t: &str, by: f64, more: f64| {
            let mut x = 10.;
            let mut v = vec![];
            for c in t.chars() {
                if c == ' ' {
                    x += more - by;
                    continue;
                }
                v.push(run(x, 20., &c.to_string(), 10., &f));
                x += 5. + by;
            }
            let l = lines(v).remove(0);
            (l.spans.iter().map(|s| s.text.as_str()).collect::<String>(), l.apart, l.first_word, l.spans[0].ems)
        };
        let (t, apart, first, ems) = line("ANNUAL REPORT 26", 2., 9.);
        assert_eq!((t.as_str(), first), ("ANNUAL REPORT 26", 6. * 7. - 2.));
        assert!((apart.unwrap() - 2.).abs() < 1e-6 && (ems - 16. * 0.5).abs() < 1e-6, "{apart:?} {ems}");
        // As far as a space is wide, or more.
        assert_eq!(line("BIG TITLE", 5., 15.).0, "BIG TITLE");
        assert_eq!(line("MENU", 4., 0.).0, "MENU");
        // Nothing says that these are not letters or figures on their own.
        assert_eq!(line("abcd", 5., 0.).0, "a b c d");
        assert_eq!(line("12345", 4., 0.).0, "1 2 3 4 5");
        assert_eq!(line("ab", 2., 0.).0, "a b");
        // Words are not touched.
        let words: Vec<Run> = ["one", "two", "x", "y", "six"].iter().enumerate().map(|(i, t)| run(10. + 18. * i as f64, 20., t, 10., &f)).collect();
        assert_eq!(lines(words)[0].spans[0].text, "one two x y six");
    }
    #[test]
    fn the_cells_of_a_table_are_not_one_text() {
        let f = Rc::new(Font::fallback());
        let texts = |v: &[(f64, &str)]| {
            let l = lines(v.iter().map(|(x, t)| run(*x, 20., t, 10., &f)).collect());
            l.iter().map(|l| l.spans.iter().map(|s| s.text.as_str()).collect::<String>()).collect::<Vec<_>>()
        };
        // Figures, a text with spaces and an amount, closer than three letters.
        assert_eq!(texts(&[(10., "10"), (40., "Member number ten"), (150., "15.00")]), ["10", "Member number ten", "15.00"]);
        assert_eq!(texts(&[(10., "N"), (30., "Member"), (85., "Fee")]), ["N", "Member", "Fee"]);
        // Two words of a cell and the next one.
        assert_eq!(texts(&[(10., "one"), (30., "two"), (60., "three")]), ["one two", "three"]);
        // Word by word, justified: no gap is wider than the others.
        assert_eq!(texts(&[(10., "one"), (40., "two"), (70., "six")]), ["one two six"]);
        // The label of an item goes with its text.
        assert_eq!(texts(&[(10., "\u{2022}"), (30., "Item of a list")]), ["\u{2022}\tItem of a list"]);
        assert_eq!(texts(&[(10., "1."), (35., "Item of a list")]), ["1.\tItem of a list"]);
        // So does the number of a heading, but not a figure and an amount.
        for n in ["1", "1.1", "12.3.4"] {
            assert_eq!(texts(&[(10., n), (30. + 5. * n.len() as f64, "Introduction to it")]), [format!("{n}\tIntroduction to it")]);
        }
        assert_eq!(texts(&[(10., "10"), (40., "15.00")]), ["10", "15.00"]);
        assert_eq!(texts(&[(10., "2024"), (50., "ab cd")]), ["2024", "ab cd"]);
        // Each cell keeps its place, and its own first word.
        let l = lines(vec![run(10., 20., "N1", 10., &f), run(40., 20., "ab cd", 10., &f)]);
        assert_eq!((l[1].x, l[1].width, l[1].first_word), (40., 25., 10.));
    }
    #[test]
    fn the_lines_of_an_item_are_one_text() {
        let f = Rc::new(Font::fallback());
        let bs = blocks(lines(vec![
            run(10., 20., "\u{2022}", 10., &f),
            run(28., 20., "aaaa bbbb cccc", 10., &f),
            run(28., 32., "dddd eeee", 10., &f),
            run(10., 44., "\u{2022}", 10., &f),
            run(28., 44., "ffff", 10., &f),
        ]));
        assert_eq!(bs.iter().map(|b| b.lines.len()).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(bs[0].lines[0].hang, Some(18.));
        assert!((bs[0].lines[0].spans[0].ems * 10. - bs[0].lines[0].width).abs() < 1e-6);
    }
    #[test]
    fn fake_bold_and_superscripts() {
        let f = Rc::new(Font::fallback());
        let ls = lines(vec![run(10., 20., "Title", 12., &f), run(10.3, 20., "Title", 12., &f), run(40., 16., "2", 7., &f)]);
        assert_eq!(ls.len(), 1);
        assert_eq!(ls[0].spans.len(), 2);
        assert_eq!((ls[0].spans[0].rise, ls[0].spans[1].rise, ls[0].y), (0., 4., 20.));
        // The mark of a note before its text: the line is where the text is.
        let ls = lines(vec![run(10., 17., "(1)", 6., &f), run(19.5, 20., "V", 10., &f), run(24.5, 20., "alue", 10., &f)]);
        assert_eq!(ls.iter().map(|l| (l.y, l.spans.iter().map(|s| (s.text.as_str(), s.rise)).collect::<Vec<_>>())).collect::<Vec<_>>(), [(20., vec![("(1)", 3.), ("Value", 0.)])]);
    }
    /// A title and what is at its side, on the same baseline, are not one text.
    #[test]
    fn small_letters_next_to_a_title() {
        let f = Rc::new(Font::fallback());
        let n = |x: f64| lines(vec![run(10., 20., "TITLE", 20., &f), run(x, 20., "Second 2", 8., &f)]).len();
        assert_eq!((n(64.), n(74.)), (1, 2));
    }
}
