//! What is said of a document when it is read aloud: its text as it is seen, cut into phrases that
//! know where each of their letters comes from, and in which language they are. It goes block by
//! block, and by parts in a long table, so that beginning costs the same in a document of any length.
use crate::edit::TextPos;
use crate::{lang, Block, Document, Paragraph, RevisionKind, Run, RunContent, UnionV};
use std::collections::HashSet;

/// Longest phrase, in bytes: what is said again if the voice does not tell which word it is at.
const LONGEST: usize = 500;
/// Boxes inside boxes and tables inside tables.
const DEEPEST: usize = 30;
/// Paragraphs of a table that are read at a time, and bytes after which no more are.
const MOST: usize = 500;
const ENOUGH: usize = 1 << 17;
/// Languages that are counted in a paragraph.
const LANGS: usize = 50;

/// Some bytes of a phrase, and the part of a paragraph they come from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    at: usize,
    len: usize,
    p: u32,
    from: u32,
    until: u32,
}
impl Part {
    /// Its letters are those of the paragraph, one by one, and not what something shows.
    fn letters(&self) -> bool {
        (self.until - self.from) as usize == self.len
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Phrase {
    pub text: String,
    /// See `lang`: that of most of its paragraph.
    pub lang: u16,
    /// Its paragraph, counting from the first of the blocks. That of a note is the one that cites it.
    pub para: usize,
    parts: Vec<Part>,
}
impl Phrase {
    /// Where some of its bytes are in the document. Both ends are the same for the number of a list.
    pub fn source(&self, from: usize, until: usize) -> Option<(TextPos, TextPos)> {
        let mut parts = self.parts.iter().filter(|x| x.at < until && x.at + x.len > from);
        let a = parts.next()?;
        // A word is of one paragraph, unless it begins with a drop cap: then it is seen from there.
        let z = parts.rfind(|x| x.p == a.p).unwrap_or(a);
        let begin = if a.letters() { a.from + from.saturating_sub(a.at) as u32 } else { a.from };
        let end = if z.letters() { z.from + (until - z.at).min(z.len) as u32 } else { z.until };
        Some((TextPos { p: a.p, i: begin }, TextPos { p: a.p, i: end.max(begin) }))
    }
    /// The words from a byte on, as they are written.
    pub fn words(&self, from: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
        words(&self.text, from)
    }
    /// The start of the word a byte is in.
    pub fn word_start(&self, at: usize) -> usize {
        let at = floor(&self.text, at);
        self.text[..at].rfind(char::is_whitespace).map_or(0, |i| i + self.text[i..].chars().next().map_or(1, char::len_utf8))
    }
}
fn floor(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}
/// The words of a text from a byte on: where each one begins and ends.
pub fn words(s: &str, from: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut at = floor(s, from);
    std::iter::from_fn(move || {
        at += s[at..].find(|c: char| !c.is_whitespace())?;
        let a = at;
        at += s[at..].find(char::is_whitespace).unwrap_or(s.len() - at);
        Some((a, at))
    })
}

/// What is said of some blocks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub phrases: Vec<Phrase>,
    /// Every paragraph that was gone through, also the empty ones, with its number and the first phrase from it on.
    paragraphs: Vec<(u32, usize, usize)>,
}
impl Said {
    pub fn has(&self, p: u32) -> bool {
        self.paragraphs.iter().any(|x| x.0 == p)
    }
    /// The phrase, and the byte in it, that a place of the document is at, or the first one after it.
    pub fn place(&self, s: TextPos) -> Option<(usize, usize)> {
        let (_, para, first) = *self.paragraphs.iter().find(|x| x.0 == s.p)?;
        for (i, f) in self.phrases.iter().enumerate().skip(first).take_while(|f| f.1.para <= para) {
            let Some(x) = f.parts.iter().find(|x| x.p == s.p && x.until > s.i) else { continue };
            let inside = if x.letters() { s.i.saturating_sub(x.from) as usize } else { 0 };
            // From the beginning, with its number.
            let whole = s.i == 0 && f.parts[0].p == s.p;
            return Some((i, if whole { 0 } else { floor(&f.text, x.at + inside) }));
        }
        let after = self.phrases.iter().position(|f| f.para > para).unwrap_or(self.phrases.len());
        Some((after, 0))
    }
}

/// What a field or a number shows, by its paragraph and its place in it.
pub type Shown<'a> = &'a dyn Fn(TextPos) -> Option<String>;

/// The block where the reading of block `k` has to begin: a drop cap goes with the paragraph after it.
fn first_of(b: &[Block], k: usize) -> usize {
    let cap = |k: usize| matches!(b.get(k), Some(Block::Paragraph(p)) if p.prop.drop_cap.is_some());
    if k > 0 && cap(k - 1) && !cap(k) { k - 1 } else { k }
}
/// A paragraph of a block, or of a cell of a table, with the boxes it carries.
struct Unit<'a> {
    p: &'a Paragraph,
    /// The last one of its cell: a drop cap does not go with what follows.
    last: bool,
}
impl Unit<'_> {
    /// Whether it goes with the next one.
    fn cap(&self) -> bool {
        self.p.prop.drop_cap.is_some() && !self.last
    }
}
fn flat<'a>(b: &'a Block, depth: usize, v: &mut Vec<Unit<'a>>) {
    if depth > DEEPEST || b.is_deleted() {
        return;
    }
    match b {
        Block::Paragraph(p) => v.push(Unit { p, last: false }),
        Block::Table(t) => {
            for c in t.rows.iter().filter(|r| !r.deleted).flat_map(|r| &r.cells).filter(|c| c.union != UnionV::Continue) {
                let n = v.len();
                c.blocks.iter().for_each(|b| flat(b, depth + 1, v));
                if let Some(u) = v[n..].last_mut() {
                    u.last = true;
                }
            }
        }
    }
}
/// The paragraphs of block `k`, or only some of them, and the next block to go on with.
fn units<'a>(b: &'a [Block], k: usize, only: Option<&HashSet<u32>>) -> (Vec<Unit<'a>>, usize) {
    let (mut v, mut next) = (vec![], k);
    while let Some(x) = b.get(next) {
        next += 1;
        flat(x, 0, &mut v);
        if !v.last().is_some_and(Unit::cap) {
            break;
        }
    }
    if let Some(only) = only {
        v.retain(|u| only.contains(&u.p.id));
    }
    (v, next)
}
/// Where to begin to read one of them: at the drop cap before it.
fn with_cap(v: &[Unit], mut i: usize) -> usize {
    while i > 0 && v.get(i - 1).is_some_and(Unit::cap) {
        i -= 1;
    }
    i
}
/// What is said of some paragraphs, and how many of them it is. `note`: they are those of a note.
fn read<'a>(d: &'a Document, v: &[Unit<'a>], note: bool, shown: Shown<'a>) -> (Said, usize) {
    let mut r = Reader { d, shown, out: Said::default(), para: 0, note, cap: None, bytes: 0 };
    let mut n = 0;
    for u in v {
        r.unit(u);
        n += 1;
        if r.cap.is_none() && (n >= MOST || r.bytes >= ENOUGH) {
            break;
        }
    }
    r.end_cap();
    (r.out, n)
}

/// Which text of a document: the body from a section on, a note, or a header or footer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Story {
    Body(usize),
    Note(usize),
    Edge(usize, usize),
}
fn blocks(d: &Document, s: Story) -> &[Block] {
    let v = match s {
        Story::Body(i) => d.sections.get(i).map(|s| &s.blocks[..]),
        Story::Note(i) => d.notes.get(i).map(|n| &n.blocks[..]),
        Story::Edge(i, k) => d.sections.get(i).and_then(|s| s.headers.iter().chain(&s.footers).nth(k)?.as_ref()).map(|b| &b[..]),
    };
    v.unwrap_or(&[])
}
/// Whether a paragraph is in a box of another one.
fn has(p: &Paragraph, q: u32) -> bool {
    p.chunks.iter().any(|t| matches!(&t.content, RunContent::Object(o) if o.drawing.holds(q)))
}
/// Where a paragraph is: its text and its block there.
fn find(d: &Document, p: u32) -> Option<(Story, usize)> {
    let edges = d.sections.iter().enumerate().flat_map(|(i, _)| (0..6).map(move |k| Story::Edge(i, k)));
    let all = (0..d.sections.len()).map(Story::Body).chain((0..d.notes.len()).map(Story::Note)).chain(edges);
    all.into_iter().find_map(|s| {
        let k = blocks(d, s).iter().position(|b| {
            let mut has = false;
            crate::paragraphs(std::slice::from_ref(b), &mut |q| has |= q.id == p);
            has
        })?;
        Some((s, k))
    })
}
/// A reading: its phrases, taken from the document as they are needed.
#[derive(Clone, Debug)]
pub struct Course {
    phrases: Vec<Phrase>,
    /// The first block that has been taken, and the next one to take, with the paragraphs of it that are before.
    first: (Story, usize, usize),
    next: (Story, usize, usize),
    /// Where what was selected ends.
    until: Option<TextPos>,
    /// Only these paragraphs of the first block.
    only: Option<HashSet<u32>>,
    over: bool,
    /// Only a part is read: there is nothing before it.
    part: bool,
}
impl Course {
    /// From a place on, or up to another one, or only some paragraphs of the table that place is in.
    /// With the phrase, and its byte, to begin at.
    pub fn new(d: &Document, from: TextPos, until: Option<TextPos>, only: Option<&HashSet<u32>>, shown: Shown) -> Option<(Course, usize, usize)> {
        let (story, k) = find(d, from.p)?;
        let k = first_of(blocks(d, story), k);
        let (v, _) = units(blocks(d, story), k, None);
        let at = v.iter().position(|u| u.p.id == from.p || has(u.p, from.p))?;
        let at = if only.is_some() { 0 } else { with_cap(&v, at) };
        let first = (story, k, at);
        let mut c = Course { phrases: vec![], first, next: first, until, only: only.cloned(), over: false, part: until.is_some() || only.is_some() };
        let said = c.take(d, shown)?;
        if only.is_some() {
            return Some((c, 0, 0));
        }
        let (i, at) = said.place(from)?;
        Some((c, i, at))
    }
    /// The next block, or the next part of it, with what is said.
    fn take(&mut self, d: &Document, shown: Shown) -> Option<Said> {
        loop {
            let (story, k, _) = self.next;
            if self.over || k < blocks(d, story).len() {
                break;
            }
            match story {
                Story::Body(i) if i + 1 < d.sections.len() => self.next = (Story::Body(i + 1), 0, 0),
                _ => self.over = true,
            }
        }
        if self.over {
            return None;
        }
        let (story, k, from) = self.next;
        let (v, next) = units(blocks(d, story), k, self.only.as_ref());
        let rest = v.get(from..).unwrap_or(&[]);
        let (said, n) = read(d, rest, matches!(story, Story::Note(_)), shown);
        if n < rest.len() {
            self.next = (story, k, from + n);
        } else {
            self.next = (story, next, 0);
            self.over |= self.only.is_some();
        }
        let mut new = said.phrases.clone();
        if let Some(u) = self.until.filter(|u| said.has(u.p)) {
            self.over = true;
            let (i, at) = said.place(u).unwrap_or((0, 0));
            new.truncate(if at > 0 { i + 1 } else { i });
            if let Some(f) = new.get_mut(i) {
                f.text.truncate(at);
            }
        }
        let base = self.phrases.last().map_or(0, |f| f.para + 1);
        self.phrases.extend(new.into_iter().map(|f| Phrase { para: base + f.para, ..f }));
        Some(said)
    }
    /// A phrase, if the reading gets there.
    pub fn get(&mut self, d: &Document, i: usize, shown: Shown) -> Option<&Phrase> {
        while i >= self.phrases.len() && self.take(d, shown).is_some() {}
        self.phrases.get(i)
    }
    /// The first phrase of the next paragraph.
    pub fn after(&mut self, d: &Document, i: usize, shown: Shown) -> Option<usize> {
        let para = self.get(d, i, shown)?.para;
        let mut k = i + 1;
        while self.get(d, k, shown)?.para == para {
            k += 1;
        }
        Some(k)
    }
    /// Where to go back to from a phrase, `far` in it or not: the start of its paragraph, or the one
    /// before when it is already there. And how many phrases have been put before those there were.
    pub fn before(&mut self, d: &Document, i: usize, far: bool, shown: Shown) -> (usize, usize) {
        let i = i.min(self.phrases.len().saturating_sub(1));
        let start = |v: &[Phrase], i: usize| v.get(i).map_or(0, |f| v.partition_point(|x| x.para < f.para));
        let s = start(&self.phrases, i);
        if far || s < i {
            return (s, 0);
        }
        let mut put = 0;
        while s + put == 0 && !self.part {
            let (story, k, from) = self.first;
            let k = match (story, k, from) {
                (_, _, 1..) => k,
                (_, 1.., 0) => first_of(blocks(d, story), k - 1),
                (Story::Body(i @ 1..), 0, 0) => {
                    self.first = (Story::Body(i - 1), blocks(d, Story::Body(i - 1)).len(), 0);
                    continue;
                }
                _ => break,
            };
            let (v, _) = units(blocks(d, story), k, None);
            // The last one that says something.
            let mut end = if from > 0 { from.min(v.len()) } else { v.len() };
            let mut said = Said::default();
            while end > 0 && said.phrases.is_empty() {
                let a = with_cap(&v, end - 1);
                said = read(d, &v[a..end], matches!(story, Story::Note(_)), shown).0;
                end = a;
            }
            self.first = (story, k, end);
            if said.phrases.is_empty() {
                continue;
            }
            let n = said.phrases.last().map_or(0, |f| f.para + 1);
            put = said.phrases.len();
            self.phrases.iter_mut().for_each(|f| f.para += n);
            self.phrases.splice(0..0, said.phrases);
        }
        ((s + put).checked_sub(1).map_or(0, |k| start(&self.phrases, k)), put)
    }
}

struct Reader<'a> {
    d: &'a Document,
    shown: Shown<'a>,
    out: Said,
    para: usize,
    note: bool,
    /// A drop cap, for the paragraph after it.
    cap: Option<Line>,
    /// Text that has been gone through.
    bytes: usize,
}
/// A paragraph before it is cut.
#[derive(Default)]
struct Line {
    text: String,
    parts: Vec<Part>,
    langs: Vec<(u16, usize)>,
    /// Notes cited, and where.
    notes: Vec<(usize, usize)>,
    /// Up to here, no phrase ends: the number of a list goes with its text.
    hold: usize,
}
fn deleted(t: &Run) -> bool {
    t.prop.hidden || t.prop.screen_only || t.prop.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted)
}
/// What is not seen, or has no sound: optional hyphens, marks of direction, letters of a font of symbols.
fn mute(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{fffc}' | '\u{fffe}' | '\u{ffff}' | '\u{e000}'..='\u{f8ff}') || c.is_control() && !c.is_ascii()
}
impl Line {
    /// Text of a paragraph from one of its places on. With `until`, all of it is one thing there.
    fn push(&mut self, s: &str, p: u32, from: u32, until: Option<u32>) {
        let begin = self.text.len();
        for (i, x) in s.split_inclusive(mute).scan(0, |i, x| Some((std::mem::replace(i, *i + x.len()), x))) {
            let x = x.trim_end_matches(mute);
            if x.is_empty() {
                continue;
            }
            if until.is_none() {
                let from = from + i as u32;
                self.parts.push(Part { at: self.text.len(), len: x.len(), p, from, until: from + x.len() as u32 });
            }
            self.text.extend(x.chars().map(|c| if c.is_control() && c != '\n' { ' ' } else { c }));
        }
        if let Some(until) = until.filter(|_| self.text.len() > begin) {
            self.parts.push(Part { at: begin, len: self.text.len() - begin, p, from, until });
        }
    }
    fn count(&mut self, lang: u16, n: usize) {
        match self.langs.iter().position(|x| x.0 == lang) {
            Some(i) => self.langs[i].1 += n,
            None if self.langs.len() < LANGS => self.langs.push((lang, n)),
            None => {}
        }
    }
    fn phrase(&self, a: usize, b: usize, lang: u16, para: usize) -> Option<Phrase> {
        let s = &self.text[a..b];
        let (a, b) = (a + s.len() - s.trim_start().len(), a + s.trim_end().len());
        let s = self.text.get(a..b)?;
        if !s.contains(char::is_alphanumeric) {
            return None;
        }
        let first = self.parts.partition_point(|x| x.at + x.len <= a);
        let parts = self.parts[first..].iter().take_while(|x| x.at < b).map(|x| {
            if !x.letters() {
                let at = x.at.max(a);
                return Part { at: at - a, len: (x.at + x.len).min(b) - at, ..*x };
            }
            let (from, to) = (a.saturating_sub(x.at), (b - x.at).min(x.len));
            Part { at: x.at + from - a, len: to - from, p: x.p, from: x.from + from as u32, until: x.from + to as u32 }
        });
        Some(Phrase { parts: parts.collect(), text: s.replace('\n', " "), lang, para })
    }
}

impl<'a> Reader<'a> {
    fn unit(&mut self, u: &Unit<'a>) {
        self.paragraph(u.p, false);
        if u.last {
            self.end_cap();
        }
    }
    /// `boxed`: it is in a box, and those of the boxes it has come by themselves.
    fn paragraph(&mut self, p: &'a Paragraph, boxed: bool) {
        let mut l = self.cap.take().unwrap_or_default();
        self.out.paragraphs.push((p.id, self.para, self.out.phrases.len()));
        if let Some(m) = p.mark.as_ref().filter(|m| m.number.1 > m.number.0) {
            l.push(m.text.trim(), p.id, 0, Some(0));
            l.push(" ", p.id, 0, Some(0));
            l.hold = l.text.len();
        }
        let mut i = 0;
        let mut boxes = vec![];
        for (k, t) in p.chunks.iter().enumerate() {
            let (from, until) = (i, i + t.content.len() as u32);
            i = until;
            if deleted(t) {
                continue;
            }
            let at = l.text.len();
            let whole = |l: &mut Line, s: &str| l.push(s, p.id, from, Some(until));
            match &t.content {
                RunContent::Text(s) => {
                    l.push(s, p.id, from, None);
                    // The number that a note begins with.
                    if self.note && k == 0 && p.fonts.first().is_some_and(|f| !f.text) {
                        let apart = matches!(p.chunks.get(1).map(|t| &t.content), Some(RunContent::Text(s)) if !s.starts_with(char::is_whitespace));
                        l.push(if apart { ". " } else { "." }, p.id, until, Some(until));
                        l.hold = l.text.len();
                    }
                }
                RunContent::Tab => l.push(" ", p.id, from, None),
                RunContent::LineBreak | RunContent::PageBreak | RunContent::ColumnBreak => l.push("\n", p.id, from, None),
                RunContent::Note(n) => l.notes.push((at, *n)),
                RunContent::Equation(e) => whole(&mut l, &format!(" {} ", e.said())),
                RunContent::PageNum | RunContent::PageCount | RunContent::Field(_) => {
                    if let Some(s) = (self.shown)(TextPos { p: p.id, i: from }) {
                        whole(&mut l, &s);
                    }
                }
                RunContent::Object(o) if !boxed => o.drawing.paragraphs(&mut |q| boxes.push(q)),
                RunContent::Object(_) | RunContent::Gone(_) => {}
            }
            let n = l.text.len() - at;
            l.count(t.prop.lang, n);
        }
        if p.prop.drop_cap.is_some() {
            self.cap = Some(l);
            return;
        }
        self.end(l);
        for q in boxes {
            self.paragraph(q, true);
        }
    }
    /// One that nothing follows.
    fn end_cap(&mut self) {
        if let Some(l) = self.cap.take() {
            self.end(l);
        }
    }
    fn end(&mut self, l: Line) {
        let lang = l.langs.iter().filter(|x| x.0 != lang::UNSPECIFIED && x.0 != lang::NO_PROOFING).max_by_key(|x| x.1).map_or(lang::UNSPECIFIED, |x| x.0);
        let para = self.para;
        self.bytes += l.text.len();
        let mut notes = l.notes.iter().peekable();
        // Once in each paragraph, however many times it is cited.
        let mut read = HashSet::new();
        let ends = sentences(&l.text, l.hold);
        let mut a = 0;
        for b in ends {
            for (a, b) in pieces(&l.text, a, b) {
                self.out.phrases.extend(l.phrase(a, b, lang, para));
            }
            while let Some((_, n)) = notes.next_if(|n| n.0 <= b || b == l.text.len()) {
                if read.insert(*n) {
                    self.cited(*n);
                }
            }
            a = b;
        }
        self.para = para + 1;
    }
    /// The note cited by what has just been said.
    fn cited(&mut self, n: usize) {
        let Some(n) = self.d.notes.get(n).filter(|_| !self.note) else { return };
        let mut r = Reader { d: self.d, shown: self.shown, out: Said::default(), para: 0, note: true, cap: None, bytes: 0 };
        let mut v = vec![];
        n.blocks.iter().for_each(|b| flat(b, 0, &mut v));
        v.iter().for_each(|u| r.unit(u));
        r.end_cap();
        self.bytes += r.bytes;
        self.out.phrases.extend(r.out.phrases.into_iter().map(|f| Phrase { para: self.para, ..f }));
    }
}

/// Where the sentences of a paragraph end; the last one, at its end. None ends before `hold`.
fn sentences(s: &str, hold: usize) -> Vec<usize> {
    let mut v = vec![];
    let mut it = s.char_indices().peekable();
    // Where the last text that was looked for begins: a run of spaces is gone through once.
    let mut text = 0;
    while let Some((i, c)) = it.next() {
        let wide = matches!(c, '。' | '！' | '？' | '｡');
        if !wide && !matches!(c, '.' | '!' | '?' | '…' | '\n' | '؟' | '।') {
            continue;
        }
        // With what closes it.
        while it.next_if(|x| matches!(x.1, '.' | '!' | '?' | '…' | ')' | ']' | '"' | '\'' | '»' | '”' | '’' | '」' | '』' | '）')).is_some() {}
        let end = it.peek().map_or(s.len(), |x| x.0);
        let rest = &s[end..];
        let spaced = c == '\n' || rest.starts_with(char::is_whitespace);
        if end <= hold || !(wide || spaced) {
            continue;
        }
        if text < end {
            text = s.len() - rest.trim_start().len();
        }
        let next = s[text..].chars().next();
        if next.is_none_or(char::is_lowercase) {
            continue;
        }
        if c == '.' && end == i + 1 {
            // «Sr. López», «A. Pérez», «1. Algo».
            let start = s[..i].rfind(char::is_whitespace).map_or(0, |k| k + s[k..].chars().next().map_or(1, char::len_utf8));
            let word = s[start..i].trim_start_matches(['(', '«', '"', '“', '¿', '¡']);
            let short = word.chars().next().is_some_and(char::is_uppercase) && word.chars().count() <= 3;
            let count = !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()) && s[v.last().copied().unwrap_or(0)..start].trim().is_empty();
            if short || count {
                continue;
            }
        }
        v.push(end);
    }
    v.push(s.len());
    v
}
/// A sentence in pieces that are not too long, cut where it breathes.
fn pieces(s: &str, mut a: usize, b: usize) -> Vec<(usize, usize)> {
    let mut v = vec![];
    while b - a > LONGEST {
        let part = &s[a..floor(s, a + LONGEST)];
        let breath = part.char_indices().rev().find(|(i, c)| *i > 0 && c.is_whitespace() && part[..*i].ends_with([',', ';', ':', ')', '—', '–']));
        let cut = breath.or_else(|| part.char_indices().rev().find(|(i, c)| *i > 0 && c.is_whitespace())).map_or(part.len(), |x| x.0);
        v.push((a, a + cut));
        a += cut;
    }
    v.push((a, b));
    v
}

#[cfg(test)]
#[path = "aloud_tests.rs"]
mod tests;
