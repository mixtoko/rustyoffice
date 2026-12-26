//! Looking for the ends of the paragraphs of a text, that are [`PARAGRAPH`] in it.
use super::*;
use std::borrow::Cow;

impl Pattern {
    /// For a text of several paragraphs. With regular expressions, `\n` is the end of a paragraph or
    /// a line break, and `$` alone the end of a paragraph; without them, `^p`, `^l` and `^t` are the
    /// end of a paragraph, a line break and a tab, as in Word, and `^^` is `^`.
    pub fn lines(what: &str, o: Options) -> Result<Pattern, RegexError> {
        if !o.regex {
            let mut p = Self::read(&signs(what), o, true)?;
            p.across = !p.o.similar && p.literal.contains(&PARAGRAPH);
            return Ok(p);
        }
        let mut p = Self::read(if what == "$" { "\u{2029}" } else { what }, o, true)?;
        p.across |= what == "$";
        Ok(p)
    }
    /// Whether it asks for the end of a paragraph.
    pub fn across(&self) -> bool {
        self.across
    }
    /// Whether it is what a whole paragraph has to be, and an empty one is.
    pub fn blank(&self) -> bool {
        self.blank
    }
    /// Whether all of a text is what it asks for, though it is empty.
    pub fn fits(&self, t: &str) -> bool {
        let x = Text::new(t, self.o);
        Machine::fresh(self, &x).attempt(self, &x, 0) == Some(x.c.len())
    }
    /// What replaces all of a text that [`Pattern::fits`].
    pub fn instead(&self, t: &str, by: &str) -> String {
        let x = Text::new(t, self.o);
        let mut m = Machine::fresh(self, &x);
        m.attempt(self, &x, 0);
        let g: Vec<Option<usize>> = (0..m.caps.len()).map(|k| m.byte(&x, k)).collect();
        self.expand(t, &g, by)
    }
}
/// `^p`, `^l`, `^t` and `^^` as what they are.
fn signs(s: &str) -> Cow<'_, str> {
    if !s.contains('^') {
        return s.into();
    }
    let mut o = String::with_capacity(s.len());
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        let sign = match c.peek().filter(|_| x == '^') {
            Some('p' | 'P') => PARAGRAPH,
            Some('l' | 'L') => '\n',
            Some('t' | 'T') => '\t',
            Some('^') => '^',
            _ => {
                o.push(x);
                continue;
            }
        };
        c.next();
        o.push(sign);
    }
    o.into()
}
/// What replaces what [`Pattern::lines`] finds, with the ends of paragraph as they are: `\n` with
/// regular expressions, and `^p` without them.
pub fn replacement(by: &str, regex: bool) -> Cow<'_, str> {
    if !regex {
        return signs(by);
    }
    if !by.contains("\\n") {
        return by.into();
    }
    let mut o = String::with_capacity(by.len());
    let mut c = by.chars();
    while let Some(x) = c.next() {
        if x != '\\' {
            o.push(x);
            continue;
        }
        match c.next() {
            Some('n') => o.push(PARAGRAPH),
            next => o.extend([x].into_iter().chain(next)),
        }
    }
    o.into()
}
