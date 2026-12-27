//! Find and replace the way LibreOffice does it: match case, whole words and regular
//! expressions, the same in every app.
//!
//! Regular expressions run on a small engine of our own: a backtracking machine that never
//! visits the same (instruction, position) twice (RE2's "bit state"), so the time grows with
//! text × pattern and no pattern can hang the window. The pattern has no backreferences;
//! the replacement does (`$1`, `&`). Pure Rust, no dependencies.

mod format;
mod lines;
#[cfg(test)]
mod tests;

pub use format::{covers, join, Format, Letters};
pub use lines::replacement;

/// The end of a paragraph, in a text that has several: a line break is `\n`.
pub const PARAGRAPH: char = '\u{2029}';

/// How to search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Options {
    /// Match case.
    pub caps: bool,
    /// Whole words only.
    pub word: bool,
    /// Regular expression.
    pub regex: bool,
    /// A letter with an accent is the same as without it; ñ is a letter of its own.
    pub accents: bool,
    /// Whole words that are almost these, accents aside: with one letter more, less, changed or
    /// swapped with the next, or two if they are long. Not with regular expressions.
    pub similar: bool,
}

/// Why a regular expression is not valid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegexError {
    /// A `(` without `)`, or the other way round.
    Paren,
    /// A `[` without `]`, or a bad range.
    Bracket,
    /// `*`, `+`, `?` or `{n,m}` with nothing to repeat, or a bad `{n,m}`.
    Repeat,
    /// An unknown `\` escape.
    Escape,
    /// Too long or too deeply nested.
    TooComplex,
}

/// No search returns more than this.
pub const MAX_MATCHES: usize = 100_000;
const MAX_PATTERN: usize = 2000;
const MAX_INS: usize = 20_000;
const MAX_DEPTH: usize = 64;
const MAX_COUNT: u32 = 1000;
/// Above this many (instruction, position) pairs the visited set would be too big: the
/// machine counts steps instead.
const MAX_BITS: usize = 1 << 26;
/// Steps for one search at most, whatever the text.
const MAX_STEPS: u64 = 60_000_000;

/// Letter, digit or underscore: what joins a word.
pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// One character as it is compared, the same width as the original (one character).
fn fold(c: char, o: Options) -> char {
    let c = match c {
        '\u{a0}' => ' ',
        '\u{c0}'..='\u{17f}' if o.accents => plain(c),
        c => c,
    };
    if o.caps {
        c
    } else if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}
/// The longest word that is compared letter by letter.
const MAX_WORD: usize = 40;
/// How many letters may be different from this word: none if it is short or has numbers.
fn slack(w: &[char]) -> usize {
    match w.len() {
        _ if w.iter().any(|c| c.is_numeric()) => 0,
        0..=2 | MAX_WORD.. => 0,
        3..=5 => 1,
        _ => 2,
    }
}
/// Whether one word becomes the other with that many changes.
fn close(a: &[char], b: &[char], slack: usize) -> bool {
    if slack == 0 || a == b || a.len().abs_diff(b.len()) > slack {
        return a == b;
    }
    // Both are short here. The last three rows of the table of distances.
    let mut rows = [[0u8; MAX_WORD + 4]; 3];
    (0..=b.len()).for_each(|j| rows[0][j] = j as u8);
    for i in 1..=a.len() {
        let (now, last, before) = (i % 3, (i + 2) % 3, (i + 1) % 3);
        rows[now][0] = i as u8;
        for j in 1..=b.len() {
            let mut n = (rows[last][j - 1] + (a[i - 1] != b[j - 1]) as u8).min(rows[last][j] + 1).min(rows[now][j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                n = n.min(rows[before][j - 2] + 1);
            }
            rows[now][j] = n;
        }
    }
    rows[a.len() % 3][b.len()] as usize <= slack
}
/// Where the words of a text are.
fn words(c: &[char]) -> Vec<(usize, usize)> {
    let mut v = vec![];
    let mut from = None;
    for (i, c) in c.iter().chain([&' ']).enumerate() {
        match (is_word_char(*c), from) {
            (true, None) => from = Some(i),
            (false, Some(a)) => {
                v.push((a, i));
                from = None;
            }
            _ => {}
        }
    }
    v
}
/// The letter without its accent.
fn plain(c: char) -> char {
    // From À to ÿ and from Ā to ſ, in order; a dot, one that stays as it is.
    const LATIN: &str = "AAAAAA.CEEEEIIII..OOOOO..UUUUY..aaaaaa.ceeeeiiii..ooooo..uuuuy.y\
        AaAaAaCcCcCcCcDd..EeEeEeEeEeGgGgGgGgHh..IiIiIiIiI...JjKk.LlLlLl....NnNnNn...OoOoOo..RrRrRrSsSsSsSsTtTt..UuUuUuUuUuUuWwYyYZzZzZz.";
    match LATIN.as_bytes().get((c as usize).wrapping_sub(0xC0)) {
        None | Some(b'.') => c,
        Some(b) => *b as char,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Digit,
    Word,
    Space,
}
impl Kind {
    fn matches(self, c: char) -> bool {
        match self {
            Kind::Digit => c.is_numeric(),
            Kind::Word => is_word_char(c),
            Kind::Space => c.is_whitespace(),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Class {
    neg: bool,
    ranges: Vec<(char, char)>,
    /// `\d`, `\w`, `\s`, and whether negated (`\D`…).
    kinds: Vec<(Kind, bool)>,
}
impl Class {
    fn dot_matches(c: char) -> bool {
        c != '\n' && c != PARAGRAPH
    }
    fn has(&self, c: char) -> bool {
        self.ranges.iter().any(|r| r.0 <= c && c <= r.1) || self.kinds.iter().any(|(t, n)| t.matches(c) != *n)
    }
    /// `c` is the original character; without case both of its forms count.
    fn contains(&self, c: char, shift: bool) -> bool {
        // Only who says so goes past the end of a paragraph, and not who asks for anything but a letter.
        if c == PARAGRAPH {
            return !self.neg && self.ranges.iter().any(|r| r.0 <= c && c <= r.1);
        }
        let on = self.has(c) || !shift && (c.to_lowercase().any(|x| self.has(x)) || c.to_uppercase().any(|x| self.has(x)));
        on != self.neg
    }
}

#[derive(Clone, Debug)]
enum Node {
    Char(char),
    Point,
    Class(Class),
    Start,
    End,
    Border(bool),
    Group(Box<Node>, Option<usize>),
    Series(Vec<Node>),
    Alt(Vec<Node>),
    /// What, at least, at most (`None`: no limit), greedy.
    Rep(Box<Node>, u32, Option<u32>, bool),
}

#[derive(Clone, Copy, Debug)]
enum Ins {
    Char(char),
    Point,
    Class(usize),
    /// Try the first, then the second.
    Split(usize, usize),
    Break(usize),
    Mark(usize),
    Start,
    End,
    Border(bool),
    Done,
}

struct Reader {
    v: Vec<char>,
    i: usize,
    groups: usize,
    /// `\n` is also the end of a paragraph.
    lines: bool,
    /// It asks for the end of a paragraph.
    across: bool,
}
impl Reader {
    fn show(&self) -> Option<char> {
        self.v.get(self.i).copied()
    }
    fn alt(&mut self, depth: usize) -> Result<Node, RegexError> {
        if depth > MAX_DEPTH {
            return Err(RegexError::TooComplex);
        }
        let mut v = vec![self.series(depth)?];
        while self.show() == Some('|') {
            self.i += 1;
            v.push(self.series(depth)?);
        }
        Ok(if v.len() == 1 { v.pop().unwrap_or(Node::Series(vec![])) } else { Node::Alt(v) })
    }
    fn series(&mut self, depth: usize) -> Result<Node, RegexError> {
        let mut v = vec![];
        while let Some(c) = self.show() {
            if c == '|' || c == ')' {
                break;
            }
            let a = self.atom(depth)?;
            let a = self.count(a)?;
            v.push(a);
        }
        Ok(Node::Series(v))
    }
    /// A letter as it is written, that may be the end of a line.
    fn letter(&mut self, c: char) -> Node {
        if !self.lines || c != '\n' && c != PARAGRAPH {
            return Node::Char(c);
        }
        self.across = true;
        if c == PARAGRAPH { Node::Char(c) } else { Node::Class(Class { ranges: vec![(c, c), (PARAGRAPH, PARAGRAPH)], ..Default::default() }) }
    }
    fn number(&mut self) -> Option<u32> {
        let begin = self.i;
        while self.show().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        if self.i == begin {
            return None;
        }
        self.v[begin..self.i].iter().collect::<String>().parse().ok()
    }
    fn count(&mut self, a: Node) -> Result<Node, RegexError> {
        let (min, max) = match self.show() {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('?') => (0, Some(1)),
            Some('{') => {
                self.i += 1;
                let min = self.number().ok_or(RegexError::Repeat)?;
                let max = if self.show() == Some(',') {
                    self.i += 1;
                    self.number()
                } else {
                    Some(min)
                };
                if self.show() != Some('}') || max.is_some_and(|m| m < min) || min > MAX_COUNT || max.unwrap_or(0) > MAX_COUNT {
                    return Err(RegexError::Repeat);
                }
                (min, max)
            }
            _ => return Ok(a),
        };
        self.i += 1;
        if matches!(a, Node::Start | Node::End | Node::Border(_)) {
            return Err(RegexError::Repeat);
        }
        let greedy = if self.show() == Some('?') {
            self.i += 1;
            false
        } else {
            true
        };
        if matches!(self.show(), Some('*' | '+' | '?' | '{')) {
            return Err(RegexError::Repeat);
        }
        Ok(Node::Rep(Box::new(a), min, max, greedy))
    }
    fn atom(&mut self, depth: usize) -> Result<Node, RegexError> {
        let c = self.show().ok_or(RegexError::Repeat)?;
        self.i += 1;
        Ok(match c {
            '(' => {
                let num = if self.v.get(self.i..self.i + 2) == Some(&['?', ':']) {
                    self.i += 2;
                    None
                } else {
                    self.groups += 1;
                    Some(self.groups)
                };
                let n = self.alt(depth + 1)?;
                if self.show() != Some(')') {
                    return Err(RegexError::Paren);
                }
                self.i += 1;
                Node::Group(Box::new(n), num)
            }
            ')' => return Err(RegexError::Paren),
            '*' | '+' | '?' => return Err(RegexError::Repeat),
            '[' => Node::Class(self.class()?),
            '.' => Node::Point,
            '^' => Node::Start,
            '$' => Node::End,
            '\\' => match self.show().ok_or(RegexError::Escape)? {
                'b' | 'B' => {
                    self.i += 1;
                    Node::Border(self.v[self.i - 1] == 'b')
                }
                _ => match self.escape()? {
                    Ok(c) => self.letter(c),
                    Err(t) => Node::Class(Class { kinds: vec![t], ..Default::default() }),
                },
            },
            c => self.letter(c),
        })
    }
    /// After a `\`: a character, or a kind of character.
    fn escape(&mut self) -> Result<Result<char, (Kind, bool)>, RegexError> {
        let c = self.show().ok_or(RegexError::Escape)?;
        self.i += 1;
        let hex = |l: &mut Self, n: usize| -> Result<char, RegexError> {
            let s: String = l.v.get(l.i..l.i + n).ok_or(RegexError::Escape)?.iter().collect();
            l.i += n;
            u32::from_str_radix(&s, 16).ok().and_then(char::from_u32).ok_or(RegexError::Escape)
        };
        Ok(match c {
            'd' | 'D' => Err((Kind::Digit, c == 'D')),
            'w' | 'W' => Err((Kind::Word, c == 'W')),
            's' | 'S' => Err((Kind::Space, c == 'S')),
            'n' => Ok('\n'),
            't' => Ok('\t'),
            'r' => Ok('\r'),
            'x' => Ok(hex(self, 2)?),
            'u' => Ok(hex(self, 4)?),
            c if c.is_alphanumeric() => return Err(RegexError::Escape),
            c => Ok(c),
        })
    }
    fn class(&mut self) -> Result<Class, RegexError> {
        let mut k = Class::default();
        if self.show() == Some('^') {
            self.i += 1;
            k.neg = true;
        }
        let mut first = true;
        loop {
            let c = self.show().ok_or(RegexError::Bracket)?;
            self.i += 1;
            if c == ']' && !first {
                return Ok(k);
            }
            first = false;
            let from = match c {
                '\\' => match self.escape()? {
                    Ok(c) => c,
                    Err(t) => {
                        k.kinds.push(t);
                        continue;
                    }
                },
                c => c,
            };
            if self.show() == Some('-') && self.v.get(self.i + 1).is_some_and(|c| *c != ']') {
                self.i += 1;
                let h = self.show().ok_or(RegexError::Bracket)?;
                self.i += 1;
                let until = if h == '\\' {
                    self.escape()?.map_err(|_| RegexError::Bracket)?
                } else {
                    h
                };
                if until < from {
                    return Err(RegexError::Bracket);
                }
                k.ranges.push((from, until));
            } else {
                k.ranges.push((from, from));
            }
            if self.lines && !k.neg && k.ranges.last().is_some_and(|r| r.0 == '\n' || r.0 == PARAGRAPH) {
                self.across = true;
                k.ranges.push((PARAGRAPH, PARAGRAPH));
            }
        }
    }
}

/// A search ready to run on any number of texts.
#[derive(Clone, Debug)]
pub struct Pattern {
    o: Options,
    /// Without regular expressions: the characters to find, without case if so.
    literal: Vec<char>,
    /// As it was typed.
    typed: String,
    /// What replaces it goes as it is written, whatever the capitals of what is found.
    exact: bool,
    /// Its words, to find those almost like them, and how many letters may be different.
    words: Vec<(Vec<char>, usize)>,
    prog: Vec<Ins>,
    classes: Vec<Class>,
    /// Capture groups, the whole match included.
    groups: usize,
    /// Only where it looks like this. Whoever looks for it has to check it.
    format: Format,
    /// The text has to be all of it.
    whole: bool,
    /// It asks for the end of a paragraph, and so has to be looked for in several at once.
    across: bool,
    /// It is what a whole paragraph has to be, and an empty one is: `^$`, `^\s*$`.
    blank: bool,
}

impl Pattern {
    pub fn new(what: &str, o: Options) -> Result<Pattern, RegexError> {
        Self::read(what, o, false)
    }
    fn read(what: &str, mut o: Options, lines: bool) -> Result<Pattern, RegexError> {
        o.similar &= !o.regex && what.chars().any(is_word_char);
        o.accents |= o.similar;
        let mut p = Pattern { o, literal: vec![], typed: String::new(), exact: false, words: vec![], prog: vec![], classes: vec![], groups: 1, format: Format::default(), whole: false, across: false, blank: false };
        if !o.regex {
            p.typed = what.to_string();
            p.literal = Text::new(what, o).c;
            if o.similar {
                p.words = words(&p.literal).into_iter().map(|(a, b)| (p.literal[a..b].to_vec(), slack(&p.literal[a..b]))).collect();
            }
            return Ok(p);
        }
        if what.chars().count() > MAX_PATTERN {
            return Err(RegexError::TooComplex);
        }
        let mut l = Reader { v: if in_pieces(what, o) { Text::new(what, o).o } else { what.chars().collect() }, i: 0, groups: 0, lines, across: false };
        let n = l.alt(0)?;
        if l.i < l.v.len() {
            return Err(RegexError::Paren);
        }
        p.groups = l.groups + 1;
        p.across = l.across;
        p.prog.push(Ins::Mark(0));
        p.emit(&n)?;
        p.prog.push(Ins::Mark(1));
        p.prog.push(Ins::Done);
        if let (true, Node::Series(v)) = (lines, &n) {
            p.blank = v.len() > 1 && matches!((&v[0], &v[v.len() - 1]), (Node::Start, Node::End)) && p.fits("");
        }
        Ok(p)
    }
    /// Finds nothing.
    pub fn nothing() -> Pattern {
        Pattern { o: Options::default(), literal: vec![], typed: String::new(), exact: false, words: vec![], prog: vec![], classes: vec![], groups: 1, format: Format::default(), whole: false, across: false, blank: false }
    }
    pub fn options(&self) -> Options {
        self.o
    }
    pub fn with_format(mut self, f: Format) -> Pattern {
        self.format = f;
        self
    }
    /// What replaces what is found does not take its capitals, as in Excel.
    pub fn as_written(mut self) -> Pattern {
        self.exact = true;
        self
    }
    /// Only texts that are what is looked for from one end to the other (a whole cell).
    pub fn whole(mut self) -> Pattern {
        self.whole = true;
        if self.o.regex && self.prog.len() > 3 {
            // Before the mark of the end: whoever went there goes through it too.
            self.prog.insert(self.prog.len() - 2, Ins::End);
        }
        self
    }
    pub fn format(&self) -> &Format {
        &self.format
    }
    /// Nothing to find.
    pub fn empty(&self) -> bool {
        self.no_text() && self.format.empty()
    }
    /// Any text, if it has the format.
    pub fn no_text(&self) -> bool {
        if self.o.regex { self.prog.len() <= 3 } else { self.literal.is_empty() }
    }
    fn set(&mut self, i: Ins) -> Result<usize, RegexError> {
        if self.prog.len() >= MAX_INS {
            return Err(RegexError::TooComplex);
        }
        self.prog.push(i);
        Ok(self.prog.len() - 1)
    }
    fn emit(&mut self, n: &Node) -> Result<(), RegexError> {
        match n {
            Node::Char(c) => {
                self.set(Ins::Char(fold(*c, self.o)))?;
            }
            Node::Point => {
                self.set(Ins::Point)?;
            }
            Node::Class(k) => {
                self.classes.push(k.clone());
                self.set(Ins::Class(self.classes.len() - 1))?;
            }
            Node::Start => {
                self.set(Ins::Start)?;
            }
            Node::End => {
                self.set(Ins::End)?;
            }
            Node::Border(b) => {
                self.set(Ins::Border(*b))?;
            }
            Node::Group(n, num) => {
                if let Some(k) = num {
                    self.set(Ins::Mark(2 * k))?;
                }
                self.emit(n)?;
                if let Some(k) = num {
                    self.set(Ins::Mark(2 * k + 1))?;
                }
            }
            Node::Series(v) => {
                for n in v {
                    self.emit(n)?;
                }
            }
            Node::Alt(v) => {
                let mut breaks = vec![];
                for (i, n) in v.iter().enumerate() {
                    if i + 1 == v.len() {
                        self.emit(n)?;
                        break;
                    }
                    let r = self.set(Ins::Split(0, 0))?;
                    self.emit(n)?;
                    breaks.push(self.set(Ins::Break(0))?);
                    self.prog[r] = Ins::Split(r + 1, self.prog.len());
                }
                let end = self.prog.len();
                for s in breaks {
                    self.prog[s] = Ins::Break(end);
                }
            }
            Node::Rep(n, min, max, greedy) => {
                for _ in 0..*min {
                    self.emit(n)?;
                }
                let branch = |a: usize, b: usize| if *greedy { Ins::Split(a, b) } else { Ins::Split(b, a) };
                match max {
                    None => {
                        let r = self.set(Ins::Split(0, 0))?;
                        self.emit(n)?;
                        self.set(Ins::Break(r))?;
                        self.prog[r] = branch(r + 1, self.prog.len());
                    }
                    Some(m) => {
                        let mut branches = vec![];
                        for _ in *min..*m {
                            branches.push(self.set(Ins::Split(0, 0))?);
                            self.emit(n)?;
                        }
                        let end = self.prog.len();
                        for r in branches {
                            self.prog[r] = branch(r + 1, end);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Byte ranges of the matches, in order and not overlapping.
    pub fn find_matches(&self, t: &str) -> Vec<(usize, usize)> {
        self.find_matches_up_to(t, MAX_MATCHES)
    }
    pub fn find_matches_up_to(&self, t: &str, max: usize) -> Vec<(usize, usize)> {
        self.walk(t, max).into_iter().map(|g| (g[0].unwrap_or(0), g[1].unwrap_or(0))).collect()
    }
    /// Whether there is at least one match.
    pub fn any(&self, t: &str) -> bool {
        !self.walk(t, 1).is_empty()
    }
    /// Each match with the text that replaces it (`$1`, `&`… expanded with regular expressions).
    pub fn replacements(&self, t: &str, by: &str) -> Vec<(usize, usize, String)> {
        self.walk(t, MAX_MATCHES).into_iter().map(|g| (g[0].unwrap_or(0), g[1].unwrap_or(0), self.expand(t, &g, by))).collect()
    }
    /// The text with every match replaced, and how many there were.
    pub fn replace(&self, t: &str, by: &str) -> (String, usize) {
        let v = self.replacements(t, by);
        let mut s = String::with_capacity(t.len());
        let mut end = 0;
        for (a, b, x) in &v {
            s += &t[end..*a];
            s += x;
            end = *b;
        }
        s += &t[end..];
        (s, v.len())
    }
    /// What replaces the match at bytes `a..b` of `t` (the place must be one `find_matches` gave).
    pub fn substitute(&self, t: &str, (a, b): (usize, usize), by: &str) -> String {
        if !self.o.regex {
            return self.as_found(t.get(a..b).unwrap_or(""), by);
        }
        let x = Text::new(t, self.o);
        let Some(i) = x.b.iter().position(|p| *p == a) else { return by.to_string() };
        let mut m = Machine::fresh(self, &x);
        match m.attempt(self, &x, i) {
            Some(_) if m.byte(&x, 1) == Some(b) => {
                let g: Vec<Option<usize>> = (0..m.caps.len()).map(|k| m.byte(&x, k)).collect();
                self.expand(t, &g, by)
            }
            _ => self.expand(t, &[Some(a), Some(b)], by),
        }
    }
    /// When capitals do not matter, what replaces a word in capitals or with the first one has
    /// them too, as in Word. Not if it was found as it was typed, nor if only its capitals change:
    /// then what is asked for is just that.
    fn as_found(&self, found: &str, by: &str) -> String {
        if self.exact || self.o.caps || found == self.typed || found.to_lowercase() == by.to_lowercase() || !found.starts_with(char::is_uppercase) {
            return by.to_string();
        }
        if found.chars().filter(|c| c.is_alphabetic()).count() > 1 && !found.contains(char::is_lowercase) {
            return by.to_uppercase();
        }
        let mut c = by.chars();
        c.next().map_or(String::new(), |x| x.to_uppercase().chain(c).collect())
    }
    /// `&` and `$0` the whole match, `$1`…`$9` a group, `\n` and `\t`, `\\`, `\&`, `\$`.
    fn expand(&self, t: &str, g: &[Option<usize>], by: &str) -> String {
        if !self.o.regex {
            return self.as_found(g[0].zip(g[1]).and_then(|(a, b)| t.get(a..b)).unwrap_or(""), by);
        }
        let group = |k: usize| match (g.get(2 * k).copied().flatten(), g.get(2 * k + 1).copied().flatten()) {
            (Some(a), Some(b)) if a <= b && b <= t.len() => t.get(a..b).unwrap_or(""),
            _ => "",
        };
        let mut s = String::new();
        let mut c = by.chars().peekable();
        while let Some(x) = c.next() {
            match x {
                '\\' => match c.next() {
                    Some('n') => s.push('\n'),
                    Some('t') => s.push('\t'),
                    Some(o) => s.push(o),
                    None => s.push('\\'),
                },
                '&' => s += group(0),
                '$' => match c.peek().and_then(|d| d.to_digit(10)) {
                    Some(d) => {
                        c.next();
                        s += group(d as usize);
                    }
                    None => s.push('$'),
                },
                o => s.push(o),
            }
        }
        s
    }
    /// Groups (as byte places) of each match.
    fn walk(&self, t: &str, max: usize) -> Vec<Vec<Option<usize>>> {
        if !self.whole {
            return self.walk_all(t, max);
        }
        let mut v = self.walk_all(t, max.min(1));
        v.retain(|g| g[0] == Some(0) && g[1] == Some(t.len()));
        v
    }
    fn walk_all(&self, t: &str, max: usize) -> Vec<Vec<Option<usize>>> {
        let mut r = vec![];
        if self.empty() || max == 0 {
            return r;
        }
        if self.o.similar {
            return self.similar(t, max);
        }
        if !self.o.regex && !in_pieces(t, self.o) {
            // Without copying the text: this runs on every cell of a sheet at each key.
            let (a, m) = (&self.literal, self.o);
            // What may become the first letter: itself, its capital, or something that is not ASCII.
            let lower = if a[0].is_ascii() { a[0] as u8 } else { u8::MAX };
            let upper = lower.to_ascii_uppercase();
            let mut i = 0;
            while let Some(n) = t.as_bytes()[i..].iter().position(|x| *x == lower || *x == upper || *x >= 0xc0) {
                i += n;
                let Some(c) = t[i..].chars().next() else { break };
                if fold(c, m) == a[0] {
                    let mut end = i;
                    let mut k = 0;
                    for (j, d) in t[i..].char_indices() {
                        if k == a.len() || fold(d, m) != a[k] {
                            break;
                        }
                        k += 1;
                        end = i + j + d.len_utf8();
                    }
                    let loose = !self.o.word || (!t[..i].chars().next_back().is_some_and(is_word_char) && !t[end..].chars().next().is_some_and(is_word_char));
                    if k == a.len() && loose {
                        r.push(vec![Some(i), Some(end)]);
                        if r.len() >= max {
                            break;
                        }
                        i = end;
                        continue;
                    }
                }
                i += c.len_utf8();
            }
            return r;
        }
        let x = Text::new(t, self.o);
        let n = x.c.len();
        if !self.o.regex {
            let (a, mut i) = (&self.literal, 0);
            while i + a.len() <= n && r.len() < max {
                let found = x.c[i..].starts_with(a) && self.loose(&x, i, i + a.len());
                if found {
                    r.push(vec![Some(x.byte(i)), Some(x.byte(i + a.len()))]);
                }
                i += if found { a.len() } else { 1 };
            }
            return r;
        }
        let mut m = Machine::fresh(self, &x);
        let mut from = 0;
        'outside: while from <= n && r.len() < max {
            let start = from;
            for s in start..=n {
                let end = m.attempt(self, &x, s);
                if m.exhausted() {
                    break 'outside;
                }
                let Some(e) = end else { continue };
                if e > s && self.loose(&x, s, e) {
                    r.push((0..m.caps.len()).map(|k| m.byte(&x, k)).collect());
                    from = e;
                    m.clear();
                    continue 'outside;
                }
                // Empty or not a whole word: what it visited is not a failure, forget it.
                m.clear();
            }
            break;
        }
        r
    }
    /// As many words in a row as there are to find, each one almost like its own.
    fn similar(&self, t: &str, max: usize) -> Vec<Vec<Option<usize>>> {
        let find = &self.words;
        // Most texts have none: they are told without copying them.
        if !in_pieces(t, self.o) && find.first().is_some_and(|w| w.0.len() <= MAX_WORD) {
            let v = self.like_first(t, if find.len() == 1 { max } else { 1 });
            if find.len() == 1 || v.is_empty() {
                return v;
            }
        }
        let x = Text::new(t, self.o);
        let v = words(&x.c);
        let (mut r, mut i) = (vec![], 0);
        while i + find.len() <= v.len() && r.len() < max {
            let found = find.iter().zip(&v[i..]).all(|((w, slack), (a, b))| close(w, &x.c[*a..*b], *slack));
            if found {
                r.push(vec![Some(x.byte(v[i].0)), Some(x.byte(v[i + find.len() - 1].1))]);
            }
            i += if found { find.len() } else { 1 };
        }
        r
    }
    /// The words that are almost the first one there is to find, which is not a long one.
    fn like_first(&self, t: &str, max: usize) -> Vec<Vec<Option<usize>>> {
        let mut r = vec![];
        let Some((w, slack)) = self.words.first() else { return r };
        let mut word = [' '; MAX_WORD + 3];
        let (mut n, mut from) = (0, 0);
        for (i, c) in t.char_indices().chain([(t.len(), ' ')]) {
            if is_word_char(c) {
                if n == 0 {
                    from = i;
                }
                // One that does not fit is not like it.
                if let Some(x) = word.get_mut(n) {
                    *x = fold(c, self.o);
                }
                n += 1;
            } else if n > 0 {
                if word.get(..n).is_some_and(|x| close(w, x, *slack)) {
                    r.push(vec![Some(from), Some(i)]);
                    if r.len() >= max {
                        break;
                    }
                }
                n = 0;
            }
        }
        r
    }
    fn loose(&self, x: &Text, a: usize, b: usize) -> bool {
        !self.o.word || ((a == 0 || !is_word_char(x.o[a - 1])) && (b >= x.o.len() || !is_word_char(x.o[b])))
    }
}

/// Whether accents do not count and some of them are apart from their letter, as other systems
/// write them. By its bytes, which takes nothing.
fn in_pieces(t: &str, o: Options) -> bool {
    o.accents && t.bytes().any(|b| matches!(b, 0xCC | 0xCD))
}
/// The text character by character: without case, original, and byte where it starts.
struct Text {
    c: Vec<char>,
    o: Vec<char>,
    b: Vec<usize>,
    end: usize,
}
impl Text {
    fn new(t: &str, o: Options) -> Text {
        let mut x = Text { c: vec![], o: vec![], b: vec![], end: t.len() };
        let pieces = in_pieces(t, o);
        for (i, c) in t.char_indices() {
            // An accent apart belongs to the letter before it.
            if let Some(l) = x.o.last_mut().filter(|l| pieces && ('\u{300}'..='\u{36f}').contains(&c) && l.is_alphabetic()) {
                if c == '\u{303}' && matches!(l, 'n' | 'N') {
                    *l = if *l == 'n' { 'ñ' } else { 'Ñ' };
                    if let Some(k) = x.c.last_mut() {
                        *k = fold(*l, o);
                    }
                }
                continue;
            }
            x.c.push(fold(c, o));
            x.o.push(c);
            x.b.push(i);
        }
        x
    }
    fn byte(&self, i: usize) -> usize {
        self.b.get(i).copied().unwrap_or(self.end)
    }
}

enum Step {
    GoTo(usize, usize),
    Restore(usize, Option<usize>),
}

struct Machine {
    bits: Vec<u64>,
    touched: Vec<usize>,
    /// Without a visited set (too big): steps are counted instead.
    tally: bool,
    steps: u64,
    width: usize,
    /// Character positions of each group mark.
    caps: Vec<Option<usize>>,
    stack: Vec<Step>,
}
impl Machine {
    fn fresh(p: &Pattern, x: &Text) -> Machine {
        let width = x.c.len() + 1;
        let total = p.prog.len().saturating_mul(width);
        let tally = total > MAX_BITS;
        Machine { bits: if tally { vec![] } else { vec![0; total.div_ceil(64)] }, touched: vec![], tally, steps: 0, width, caps: vec![None; 2 * p.groups], stack: vec![] }
    }
    fn exhausted(&self) -> bool {
        self.steps > MAX_STEPS
    }
    fn clear(&mut self) {
        for i in self.touched.drain(..) {
            self.bits[i] = 0;
        }
    }
    fn byte(&self, x: &Text, k: usize) -> Option<usize> {
        self.caps.get(k).copied().flatten().map(|i| x.byte(i))
    }
    /// Already been here; if not, now it has.
    fn seen(&mut self, pc: usize, pos: usize) -> bool {
        self.steps += 1;
        if self.tally {
            return false;
        }
        let k = pc * self.width + pos;
        let (w, b) = (k / 64, 1u64 << (k % 64));
        if self.bits[w] & b != 0 {
            return true;
        }
        if self.bits[w] == 0 {
            self.touched.push(w);
        }
        self.bits[w] |= b;
        false
    }
    /// The end of the best match that starts at `start`, if any.
    fn attempt(&mut self, p: &Pattern, x: &Text, start: usize) -> Option<usize> {
        let n = x.c.len();
        self.caps.iter_mut().for_each(|c| *c = None);
        self.stack.clear();
        self.stack.push(Step::GoTo(0, start));
        while let Some(step) = self.stack.pop() {
            let (mut pc, mut pos) = match step {
                Step::Restore(k, v) => {
                    self.caps[k] = v;
                    continue;
                }
                Step::GoTo(pc, pos) => (pc, pos),
            };
            loop {
                if self.seen(pc, pos) || self.exhausted() {
                    break;
                }
                let continues = match p.prog[pc] {
                    Ins::Char(c) => pos < n && x.c[pos] == c,
                    Ins::Point => pos < n && Class::dot_matches(x.o[pos]),
                    Ins::Class(k) => pos < n && (p.classes[k].contains(x.o[pos], p.o.caps) || p.o.accents && p.classes[k].contains(x.c[pos], p.o.caps)),
                    Ins::Split(a, b) => {
                        self.stack.push(Step::GoTo(b, pos));
                        pc = a;
                        continue;
                    }
                    Ins::Break(a) => {
                        pc = a;
                        continue;
                    }
                    Ins::Mark(k) => {
                        self.stack.push(Step::Restore(k, self.caps[k]));
                        self.caps[k] = Some(pos);
                        pc += 1;
                        continue;
                    }
                    Ins::Start => {
                        if pos == 0 || matches!(x.o[pos - 1], '\n' | PARAGRAPH) {
                            pc += 1;
                            continue;
                        }
                        false
                    }
                    Ins::End => {
                        if pos == n || matches!(x.o[pos], '\n' | PARAGRAPH) {
                            pc += 1;
                            continue;
                        }
                        false
                    }
                    Ins::Border(b) => {
                        let before = pos > 0 && is_word_char(x.o[pos - 1]);
                        let after = pos < n && is_word_char(x.o[pos]);
                        if (before != after) == b {
                            pc += 1;
                            continue;
                        }
                        false
                    }
                    Ins::Done => return Some(pos),
                };
                if !continues {
                    break;
                }
                pc += 1;
                pos += 1;
            }
        }
        None
    }
}
