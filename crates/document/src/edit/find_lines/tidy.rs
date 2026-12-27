//! Text that came from a PDF, a mail or a web page: the lines it was cut in, joined again, and the empty
//! ones taken away.
use super::*;

/// What to do with the lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tidy {
    /// Joins the lines that a paragraph was cut in, as far as they tell it.
    Cut,
    /// All the chosen lines are one paragraph.
    One,
    /// Takes away the empty ones.
    Blank,
}
/// Lines shorter than this are a list or an address, not a text that was cut.
const NARROW: usize = 35;
/// Longer than this, it is a whole paragraph.
const WHOLE: usize = 200;

/// A line of the text: a paragraph, or what is between two line breaks of it. Without the spaces around it.
struct Piece {
    k: usize,
    a: usize,
    b: usize,
}
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{a0}' | '\u{200b}' | '\u{feff}' | '\u{3000}')
}
/// Written without spaces between the words.
fn is_wide(c: char) -> bool {
    matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
}
fn width(t: &str) -> usize {
    t.chars().map(|c| 1 + is_wide(c) as usize).sum()
}
/// Whether a line begins as an item of a list: `• x`, `- x`, `3. x`, `b) x`.
fn is_item(t: &str) -> bool {
    let Some((first, _)) = t.split_once(is_space) else { return false };
    let mark = first.strip_suffix(['.', ')']).map(|x| x.trim_start_matches('('));
    matches!(first, "•" | "·" | "▪" | "■" | "◦" | "○" | "●" | "‣" | "➢" | "✓" | "*" | "-" | "–" | "—" | "o")
        || mark.is_some_and(|m| !m.is_empty() && m.len() <= 3 && m.bytes().all(|b| b.is_ascii_digit()) || m.len() == 1 && m.bytes().all(|b| b.is_ascii_alphabetic()))
}
/// A word cut at the end of the line, that goes on in the next one: what is left of its hyphen is this.
fn cut_word(a: &str, b: &str) -> Option<usize> {
    let hyphen = a.chars().next_back().filter(|c| matches!(c, '-' | '\u{ad}' | '\u{2010}'))?;
    let before = a[..a.len() - hyphen.len_utf8()].chars().next_back()?;
    (before.is_lowercase() && b.starts_with(char::is_lowercase)).then_some(hyphen.len_utf8())
}
/// It is the end of a sentence.
fn ends(t: &str) -> bool {
    t.trim_end_matches(['"', '\'', '”', '’', '»', ')', ']']).ends_with(['.', '!', '?', '…', '。', '！', '？'])
}
/// Among narrow lines, that somebody chose: the second one goes on with a sentence of the first, that
/// ends further on. Without an end there, or with a word or two in the line, it is a list or an address.
fn sentence_goes_on(a: &str, b: &str, ends_later: bool) -> bool {
    ends_later && b.starts_with(char::is_lowercase) && !ends(a) && !a.ends_with([':', ';']) && !a.contains('\t') && !b.contains('\t') && a.split_whitespace().take(3).count() == 3
}
/// Whether the second line goes on with the text of the first, among lines as long as `most`.
fn goes_on(a: &str, b: &str, most: usize) -> bool {
    // With tabs it is a table or an index, and without letters a picture on its own.
    let bare = |t: &str| t.contains('\t') || !t.contains(char::is_alphanumeric);
    if is_item(b) || bare(a) || bare(b) {
        return false;
    }
    if cut_word(a, b).is_some() {
        return true;
    }
    if most < NARROW {
        return false;
    }
    if b.starts_with(char::is_lowercase) {
        return true;
    }
    let ends = ends(a) || a.ends_with(':');
    // After a full stop, only if there was no more room in the line.
    width(a) * 10 >= most * if ends { 9 } else { 6 }
}

impl Story {
    fn pieces(&self) -> Vec<Piece> {
        let mut v = vec![];
        for k in 0..self.lines.len() {
            let mut at = self.lines[k].start;
            for t in self.of(k).split('\n') {
                let a = at + (t.len() - t.trim_start_matches(is_space).len());
                let b = a.max(at + t.trim_end_matches(is_space).len());
                v.push(Piece { k, a, b });
                at += t.len() + 1;
            }
        }
        v
    }
}
impl Editor {
    /// Tidies the chosen lines or, without any, all the text of the document. Returns how many were joined or
    /// taken away.
    pub fn tidy_lines(&mut self, sel: Selection, what: Tidy) -> R<(usize, Selection)> {
        let all = sel.0 == sel.1 && !self.has_ranges();
        if all && what == Tidy::One {
            return Err("Selecciona las líneas que quieres unir".into());
        }
        let chosen = self.stretches_of(&[sel]);
        self.rewrite_lines(sel, None, (false, what == Tidy::Blank), find_format::Look::default(), &|e, s| match what {
            Tidy::Blank => e.blank_lines(s, (!all).then_some(&chosen)),
            _ => e.lines_to_join(s, (!all).then_some(&chosen), what == Tidy::One),
        })
    }
    /// Whether a place of the text is among what was chosen.
    fn is_chosen(&self, l: &Line, i: usize, chosen: Option<&HashMap<u32, Vec<(u32, u32)>>>) -> bool {
        match chosen {
            None => self.in_body(l.p),
            Some(m) => m.get(&l.p).is_some_and(|v| l.len == 0 || v.iter().any(|x| x.0 as usize <= i && i <= x.1 as usize)),
        }
    }
    fn is_gone_at(&self, l: &Line, a: usize, b: usize) -> bool {
        self.doc.has_changes && runs(&self.fonts(l.p)).any(|(at, x)| x.deleted && x.len > 0 && (at as usize) < b && a < (at + x.len) as usize)
    }
    fn blank_lines(&self, s: &Story, chosen: Option<&HashMap<u32, Vec<(u32, u32)>>>) -> Vec<Hit> {
        let mut v = vec![];
        for (k, l) in s.lines.iter().enumerate() {
            let t = s.of(k);
            if t.chars().all(|c| is_space(c) || c == '\n') {
                // A line drawn with its border is something.
                let drawn = self.paragraph(l.p).is_some_and(|p| p.prop.borders.iter().any(|b| b.is_some()));
                if !drawn && !l.keep && self.is_chosen(l, 0, chosen) && !self.is_gone_at(l, 0, l.len) {
                    v.push(Hit { a: l.start, b: l.end(), by: String::new() });
                }
                continue;
            }
            // And those between line breaks.
            let mut at = 0;
            while let Some(a) = t[at..].find('\n').map(|x| at + x) {
                let rest = &t[a..];
                let blank = &rest[..rest.len() - rest.trim_start_matches(|c| is_space(c) || c == '\n').len()];
                let b = a + blank.rfind('\n').map_or(1, |x| x + 1);
                if b > a + 1 && self.is_chosen(l, a, chosen) && self.is_chosen(l, b, chosen) && !self.is_gone_at(l, a, b) {
                    v.push(Hit { a: l.start + a, b: l.start + b, by: "\n".into() });
                }
                at = b;
            }
        }
        v
    }
    fn lines_to_join(&self, s: &Story, chosen: Option<&HashMap<u32, Vec<(u32, u32)>>>, all: bool) -> Vec<Hit> {
        let v = s.pieces();
        let text = |p: &Piece| &s.text[p.a..p.b];
        let plain = |k: usize| self.paragraph(s.lines[k].p).is_some_and(|p| p.prop.outline.is_none() && p.prop.frame.is_none());
        let plain: Vec<bool> = if all { vec![] } else { (0..s.lines.len()).map(plain).collect() };
        // A line that can be a part of a paragraph.
        let part = |p: &Piece| plain[p.k] && p.a < p.b && width(text(p)) <= WHOLE;
        let mut most = vec![0; v.len()];
        // The last line of each stretch that ends a sentence.
        let mut full = vec![0; v.len()];
        let mut from = 0;
        while !all && from < v.len() {
            let to = from + v[from..].iter().take_while(|p| part(p)).count();
            let w = v[from..to].iter().map(|p| width(text(p))).max().unwrap_or(0);
            most[from..to].fill(w);
            full[from..to].fill(v[from..to].iter().rposition(|p| ends(text(p))).map_or(0, |k| from + k));
            from = to + 1;
        }
        // Where a narrow sentence can begin: not in the small letter of an item, after another line.
        let narrow = |m: usize, joined: usize| {
            let first = || m.checked_sub(1).map(|k| (&v[k], &s.lines[v[k].k])).is_none_or(|(p, l)| p.a == p.b || !self.is_chosen(l, p.b - l.start, chosen));
            chosen.is_some() && (joined == m || !text(&v[m]).starts_with(char::is_lowercase) || first())
        };
        let mut o = vec![];
        // The last line that was joined to the one before.
        let mut joined = usize::MAX;
        let mut last: Option<usize> = None;
        for (n, q) in v.iter().enumerate() {
            let blank = q.a == q.b;
            let at = last;
            if !blank || !all {
                last = Some(n);
            }
            let Some((m, p)) = at.map(|m| (m, &v[m])).filter(|_| !blank) else { continue };
            let (a, b) = (text(p), text(q));
            let (l, r) = (&s.lines[p.k], &s.lines[q.k]);
            if !self.is_chosen(l, p.b - l.start, chosen) || !self.is_chosen(r, q.a - r.start, chosen) {
                continue;
            }
            if !all {
                let item = p.k != q.k && self.paragraph(r.p).is_some_and(|x| x.prop.num.is_some());
                if !part(p) || !part(q) || item || r.keep || !goes_on(a, b, most[m]) && !(narrow(m, joined) && sentence_goes_on(a, b, full[m] >= n)) {
                    continue;
                }
            }
            let hyphen = cut_word(a, b);
            let wide = a.chars().next_back().is_some_and(is_wide) && b.chars().next().is_some_and(is_wide);
            let from = p.b - hyphen.unwrap_or(0);
            if s.portions(from, q.a).any(|(k, a, b)| self.is_gone_at(&s.lines[k], a as usize, b as usize)) {
                continue;
            }
            joined = n;
            o.push(Hit { a: from, b: q.a, by: if hyphen.is_some() || wide { String::new() } else { " ".into() } });
        }
        o
    }
}

#[cfg(test)]
#[path = "tidy_tests.rs"]
mod tests;
