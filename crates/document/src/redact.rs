//! Redaction: text and objects are marked in the document, and a copy is made where what is marked
//! does not exist any more, to export it. Nothing is hidden behind anything: the copy has other text.
//! A mark is a background colour of its own, so it is saved in any format and undone as any other.
use ooxml::light_sort::LightSort as _;
use crate::*;
use letters::{dense, folded, with_unseen};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod letters;

/// Background of what is marked.
pub const MARK: Color = 0xF7B3B9;
/// What is written instead, in black on black: one for each eight letters, so as not to tell how many there were.
const BLOCK: &str = "XXXXXXXX";
/// A marked text with fewer letters is not looked for in the rest of the document.
const MIN_LETTERS: usize = 3;
/// In Chinese or Japanese two are already a whole name.
const MIN_DENSE: usize = 2;
const MAX_DEPTH: usize = 40;

/// A word of what is marked with fewer letters says nothing by itself, unless it has digits.
const MIN_WORD: usize = 4;
/// With more words than these, what is not seen on the page is not even looked at: it does not go.
const MAX_WORDS: usize = 2000;

/// Texts that must not be anywhere, already folded, and the words in them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Secrets(Vec<Vec<char>>, HashSet<String>);

fn letters(s: &str) -> Vec<char> {
    folded(&s.chars().collect::<Vec<_>>()).into_iter().map(|x| x.0).collect()
}
/// Every place where one of `v` is, in characters of `text`. With `whole`, only as whole words.
fn find(v: &[Vec<char>], text: &[char], whole: bool) -> Vec<(usize, usize)> {
    let mut by_first: HashMap<char, Vec<&Vec<char>>> = HashMap::new();
    v.iter().filter(|s| !s.is_empty()).for_each(|s| by_first.entry(s[0]).or_default().push(s));
    let t = folded(text);
    // A word goes on here. Where words are written together, nobody can tell.
    let goes_on = |i: usize| t[i - 1].0.is_alphanumeric() && t[i].0.is_alphanumeric() && !dense(t[i - 1].0) && !dense(t[i].0);
    let mut o = vec![];
    let mut i = 0;
    while i < t.len() {
        let hit = by_first.get(&t[i].0).and_then(|v| {
            v.iter().map(|s| (i + s.len(), s)).find(|(end, s)| {
                *end <= t.len() && t[i..*end].iter().zip(s.iter()).all(|(a, b)| a.0 == *b) && !(whole && (i > 0 && goes_on(i) || *end < t.len() && goes_on(*end)))
            })
        });
        match hit {
            Some((end, _)) => {
                o.push((t[i].1, with_unseen(text, t[end - 1].1 + 1)));
                i = end;
            }
            None => i += 1,
        }
    }
    o
}
/// Where a text is, also inside a word: from which byte to which.
pub fn places(s: &str, want: &str) -> Vec<(usize, usize)> {
    let w: Vec<char> = letters(want.trim());
    let (mut at, text): (Vec<usize>, Vec<char>) = s.char_indices().unzip();
    at.push(s.len());
    find(&[w], &text, false).into_iter().map(|(a, b)| (at[a], at[b])).collect()
}

impl Secrets {
    pub fn new<'a>(v: impl IntoIterator<Item = &'a str>) -> Secrets {
        let all: Vec<Vec<char>> = v
            .into_iter()
            .map(|s| {
                // The signs around it were marked with it, but the name is the same without them.
                let l = letters(s);
                let end = l.iter().rposition(|c| c.is_alphanumeric()).map_or(0, |i| i + 1);
                l[l.iter().position(|c| c.is_alphanumeric()).unwrap_or(0)..end].to_vec()
            })
            .collect();
        let named = |w: &[char]| w.iter().filter(|c| dense(**c)).count() >= MIN_DENSE;
        let long = |w: &&[char]| w.len() >= MIN_WORD || w.len() >= MIN_LETTERS && w.iter().any(|c| c.is_ascii_digit()) || named(w);
        let words = all.iter().flat_map(|s| s.split(|c| !c.is_alphanumeric())).filter(long).map(|w| w.iter().collect()).collect();
        let mut o: Vec<Vec<char>> = all.into_iter().filter(|s| s.iter().filter(|c| c.is_alphanumeric()).count() >= MIN_LETTERS || named(s)).collect();
        // The longest first: they take in the shorter ones.
        o.light_sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        o.dedup();
        Secrets(o, words)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Whether it says any of them, as whole words.
    pub fn are_in(&self, s: &str) -> bool {
        !self.0.is_empty() && !find(&self.0, &s.chars().collect::<Vec<_>>(), true).is_empty()
    }
    /// Whether it says any of them, also inside a word or with other spaces: for what is covered as a whole.
    pub fn within(&self, s: &str) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let close = |v: &[char]| v.iter().copied().filter(|c| *c != ' ').collect::<Vec<_>>();
        let v: Vec<Vec<char>> = self.0.iter().map(|s| close(s)).collect();
        !find(&v, &close(&letters(s)), false).is_empty()
    }
    /// For what goes in the file without being seen: whether it has any word of them, even inside another.
    pub fn touch(&self, s: &str) -> bool {
        if s.trim().is_empty() {
            return false;
        }
        let f: String = letters(s).into_iter().collect();
        self.1.len() > MAX_WORDS || self.within(s) || self.1.iter().any(|w| f.contains(w))
    }
    /// The same for an address, also with its `%20` as what they are.
    pub fn touch_link(&self, s: &str) -> bool {
        self.touch(s) || self.touch(&unescaped(s))
    }
    /// The text without them.
    pub fn clean(&self, s: &str) -> String {
        let c: Vec<char> = s.chars().collect();
        let mut o = String::new();
        let mut from = 0;
        for (a, b) in find(&self.0, &c, true) {
            o.extend(&c[from..a]);
            o.push_str(BLOCK);
            from = b;
        }
        o.extend(&c[from..]);
        o
    }
}

/// The document without what was marked.
pub struct Redacted {
    pub doc: Document,
    pub secrets: Secrets,
    /// Places covered, counting those that were not marked but said the same.
    pub covered: usize,
}

pub(crate) fn is_marked(p: &PropC) -> bool {
    p.background == Some(MARK)
}
fn gone(p: &PropC) -> bool {
    p.hidden || p.change.as_ref().is_some_and(|c| c.kind == RevisionKind::Deleted)
}
/// All the paragraphs of the document, each once.
pub(crate) fn every<'a>(d: &'a Document, f: &mut dyn FnMut(&'a Paragraph)) {
    d.sections.iter().for_each(|s| paragraphs(&s.blocks, f));
    d.notes.iter().for_each(|n| paragraphs(&n.blocks, f));
    let mut seen = HashSet::new();
    for z in d.sections.iter().flat_map(|s| s.headers.iter().chain(&s.footers).flatten()) {
        if seen.insert(Arc::as_ptr(z)) {
            paragraphs(z, f);
        }
    }
}
pub fn has_marks(d: &Document) -> bool {
    let mut any = false;
    every(d, &mut |p| any = any || p.chunks.iter().any(|t| is_marked(&t.prop) && !gone(&t.prop)));
    any
}
/// The texts marked, each piece on its own.
fn marked_texts(d: &Document) -> Vec<String> {
    let mut o = vec![];
    every(d, &mut |p| {
        let mut s = String::new();
        for t in p.chunks.iter().filter(|t| !gone(&t.prop)) {
            match &t.content {
                RunContent::Text(x) if is_marked(&t.prop) => s.push_str(x),
                RunContent::Tab | RunContent::LineBreak if is_marked(&t.prop) => s.push(' '),
                _ => o.push(std::mem::take(&mut s)),
            }
        }
        o.push(s);
    });
    o
}

/// A copy without anything marked, nor what says the same in any other place, comments, hidden text
/// or tracked changes.
pub fn redact(d: &Document) -> Redacted {
    let mut doc = d.clone();
    // On paper, not as it is seen on the screen: the codes of its fields are not to go out.
    doc.screen = None;
    let texts = marked_texts(d);
    let mut w = Walk { secrets: Secrets::new(texts.iter().map(|s| s.as_str())), covered: 0, notes: HashSet::new(), chains: HashSet::new() };
    doc.comments.clear();
    (doc.show_changes, doc.track_changes, doc.has_changes, doc.forms) = (false, false, false, false);
    for s in &mut doc.sections {
        w.blocks(&mut s.blocks, false, 0);
    }
    let mut done: HashMap<*const Vec<Block>, Arc<Vec<Block>>> = HashMap::new();
    for z in doc.sections.iter_mut().flat_map(|s| s.headers.iter_mut().chain(&mut s.footers).flatten()) {
        let k = Arc::as_ptr(z);
        *z = done
            .entry(k)
            .or_insert_with(|| {
                let mut v = (**z).clone();
                w.blocks(&mut v, false, 0);
                Arc::new(v)
            })
            .clone();
    }
    for i in 0..doc.notes.len() {
        // A marked reference takes its note with it.
        let all = w.notes.contains(&i);
        w.blocks(&mut doc.notes[i].blocks, all, 0);
    }
    w.cover_chains(&mut doc);
    let f = &mut doc.field_data;
    for s in [&mut f.title, &mut f.subject, &mut f.author] {
        if w.secrets.touch(s) {
            *s = BLOCK.into();
        }
    }
    if f.custom.as_ref() != &Default::default() {
        let c = std::sync::Arc::make_mut(&mut f.custom);
        for p in &mut c.properties {
            if w.secrets.touch(&p.value) {
                // A block in place of a number is text.
                (p.kind, p.value) = (Default::default(), BLOCK.into());
            }
        }
        for v in &mut c.variables {
            if w.secrets.touch(&v.value) {
                (v.typed, v.value) = (None, BLOCK.into());
            }
        }
    }
    f.path = f.path.take().map(|p| if w.secrets.touch(&p) { BLOCK.into() } else { p });
    Redacted { doc, covered: w.covered, secrets: w.secrets }
}

struct Walk {
    secrets: Secrets,
    covered: usize,
    /// Notes whose reference was marked.
    notes: HashSet<usize>,
    /// Chains of text boxes with some of them covered whole: see `cover_chains`.
    chains: HashSet<u32>,
}
/// The chains with some text box in a drawing that is going to be covered.
fn chains_in(d: &Drawing, o: &mut HashSet<u32>) {
    match d {
        Drawing::Rect { blocks, linked, .. } => {
            o.extend(linked.map(|l| l.id));
            chains_in_blocks(blocks, o);
        }
        Drawing::Group(v) => v.iter().for_each(|x| chains_in(&x.1, o)),
        Drawing::Figure { inside: Some(d), .. } | Drawing::Washout(d) | Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => chains_in(d, o),
        Drawing::Art(a) => a.inside.iter().for_each(|d| chains_in(d, o)),
        Drawing::Image { .. } | Drawing::Figure { inside: None, .. } | Drawing::Chart(_) | Drawing::Label(_) | Drawing::Stub(_) | Drawing::Line { .. } | Drawing::Hidden => {}
    }
}
fn chains_in_blocks(v: &[Block], o: &mut HashSet<u32>) {
    for b in v {
        match b {
            Block::Paragraph(p) => p.chunks.iter().for_each(|t| if let RunContent::Object(x) = &t.content { chains_in(&x.drawing, o) }),
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| chains_in_blocks(&c.blocks, o)),
        }
    }
}
/// The drawings of some blocks, one by one and before what is inside them.
fn each_drawing(v: &mut [Block], f: &mut dyn FnMut(&mut Drawing)) {
    fn inside(d: &mut Drawing, f: &mut dyn FnMut(&mut Drawing)) {
        f(d);
        match d {
            Drawing::Rect { blocks, .. } => each_drawing(blocks, f),
            Drawing::Group(v) => v.iter_mut().for_each(|x| inside(&mut x.1, f)),
            Drawing::Figure { inside: Some(d), .. } | Drawing::Washout(d) | Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => inside(d, f),
            Drawing::Art(a) => a.inside.iter_mut().for_each(|d| inside(d, f)),
            _ => {}
        }
    }
    for b in v {
        match b {
            Block::Paragraph(p) => {
                for t in &mut p.chunks {
                    if let RunContent::Object(x) = &mut t.content {
                        inside(&mut Arc::make_mut(x).drawing, f);
                    }
                }
            }
            Block::Table(t) => t.rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| each_drawing(&mut c.blocks, f)),
        }
    }
}
/// Passes looking for more chains, one box inside another, before all of them are covered.
const MAX_ROUNDS: usize = 20;
impl Walk {
    fn blocks(&mut self, v: &mut Vec<Block>, all: bool, depth: usize) {
        if depth > MAX_DEPTH {
            // Nobody has looked at it: it does not go.
            chains_in_blocks(v, &mut self.chains);
            v.clear();
            return;
        }
        v.retain(|b| !b.is_deleted());
        for b in v {
            match b {
                Block::Paragraph(p) => self.paragraph(p, all, depth),
                Block::Table(t) => {
                    t.rows.retain(|r| !r.deleted);
                    t.rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| self.blocks(&mut c.blocks, all, depth + 1));
                }
            }
        }
    }
    fn paragraph(&mut self, p: &mut Paragraph, all: bool, depth: usize) {
        p.fonts.clear();
        if p.end.comment.is_some() {
            Arc::make_mut(&mut p.end).comment = None;
        }
        p.chunks.retain(|t| !gone(&t.prop));
        if let Some(m) = &mut p.mark {
            if self.secrets.are_in(&m.text) {
                m.text = self.secrets.clean(&m.text);
            }
        }
        // What the paragraph says, to find it even if it is cut in pieces of different format.
        let mut said: Vec<char> = vec![];
        for t in &p.chunks {
            match &t.content {
                RunContent::Text(s) => said.extend(s.chars()),
                RunContent::Tab | RunContent::LineBreak => said.push(' '),
                _ => said.push('\u{1}'),
            }
        }
        let hits = find(&self.secrets.0, &said, true);
        let mut next = hits.iter().peekable();
        let mut covered = |i: usize| {
            while next.next_if(|h| h.1 <= i).is_some() {}
            next.peek().is_some_and(|h| h.0 <= i)
        };
        let mut o: Vec<Run> = Vec::with_capacity(p.chunks.len());
        let mut hidden: Option<(Arc<PropC>, usize)> = None;
        let mut i = 0;
        for mut t in std::mem::take(&mut p.chunks) {
            let whole = all || is_marked(&t.prop) || matches!(&t.content, RunContent::Equation(e) if self.secrets.within(&e.text()));
            let clean = {
                let q = &t.prop;
                let link = q.link.as_ref().filter(|l| !whole && !self.secrets.touch_link(l)).cloned();
                if link != q.link || q.comment.is_some() || q.change.is_some() || is_marked(q) {
                    Arc::new(PropC { link, comment: None, change: None, background: q.background.filter(|c| *c != MARK), ..(**q).clone() })
                } else {
                    q.clone()
                }
            };
            t.prop = clean;
            match t.content {
                RunContent::Text(s) => {
                    let mut plain = String::new();
                    for c in s.chars() {
                        if whole || covered(i) {
                            self.show(&mut o, &t.prop, &mut plain);
                            hidden.get_or_insert_with(|| (t.prop.clone(), 0)).1 += 1;
                        } else {
                            self.cover(&mut o, &mut hidden);
                            plain.push(c);
                        }
                        i += 1;
                    }
                    self.show(&mut o, &t.prop, &mut plain);
                }
                RunContent::Tab | RunContent::PageNum | RunContent::PageCount | RunContent::Field(_) | RunContent::Equation(_) if whole => {
                    hidden.get_or_insert_with(|| (t.prop.clone(), 0)).1 += 1;
                    i += 1;
                }
                content => {
                    self.cover(&mut o, &mut hidden);
                    let content = match content {
                        RunContent::Object(x) => RunContent::Object(Arc::new(self.object((*x).clone(), whole, depth))),
                        RunContent::Note(n) => {
                            if whole {
                                self.notes.insert(n);
                                self.covered += 1;
                            }
                            RunContent::Note(n)
                        }
                        x => x,
                    };
                    o.push(Run { prop: t.prop, content });
                    i += 1;
                }
            }
        }
        self.cover(&mut o, &mut hidden);
        p.chunks = o;
    }
    fn show(&self, o: &mut Vec<Run>, prop: &Arc<PropC>, s: &mut String) {
        if !s.is_empty() {
            o.push(Run { prop: prop.clone(), content: RunContent::Text(std::mem::take(s)) });
        }
    }
    fn cover(&mut self, o: &mut Vec<Run>, hidden: &mut Option<(Arc<PropC>, usize)>) {
        let Some((p, n)) = hidden.take() else { return };
        self.covered += 1;
        // Black whatever format it had, that could tell something too.
        let prop = PropC { background: Some(0), color: Some(0), underline: None, underline_color: None, overline: None, strike: false, double_strike: false, small_caps: false, fx: Default::default(), position: 0, raise: 0., char_spacing: 0., link: None, ..(*p).clone() };
        o.push(Run { prop: Arc::new(prop), content: RunContent::Text(vec![BLOCK; n.div_ceil(8)].join(" ")) });
    }
    /// Text boxes whose text goes on from one to the next: the first one has all of it, and what
    /// each one shows is not known until the lines are made. If one of them is covered, its text
    /// would be seen in the next one, or go in the file out of sight: all of them are.
    fn cover_chains(&mut self, doc: &mut Document) {
        let mut done = 0;
        for round in 0.. {
            if self.chains.len() == done {
                break;
            }
            done = self.chains.len();
            let (chains, covered) = (&mut self.chains, &mut self.covered);
            let mut f = |d: &mut Drawing| {
                if matches!(d, Drawing::Rect { linked: Some(l), .. } if round >= MAX_ROUNDS || chains.contains(&l.id)) {
                    chains_in(d, chains);
                    *covered += 1;
                    *d = black();
                }
            };
            doc.sections.iter_mut().for_each(|s| each_drawing(&mut s.blocks, &mut f));
            doc.sections.iter_mut().flat_map(|s| s.headers.iter_mut().chain(&mut s.footers).flatten()).for_each(|z| each_drawing(Arc::make_mut(z).as_mut_slice(), &mut f));
            doc.notes.iter_mut().for_each(|n| each_drawing(&mut n.blocks, &mut f));
        }
    }
    fn object(&mut self, mut x: Object, whole: bool, depth: usize) -> Object {
        if whole {
            self.covered += 1;
            chains_in(&x.drawing, &mut self.chains);
            (x.drawing, x.alt) = (black(), String::new());
            return x;
        }
        self.drawing(&mut x.drawing, depth);
        if self.secrets.touch(&x.alt) {
            // It is needed, as the object is still there.
            x.alt = BLOCK.into();
        }
        x
    }
    fn drawing(&mut self, d: &mut Drawing, depth: usize) {
        let said = match d {
            Drawing::Chart(c) => Some(undebugged(&format!("{c:?}"))),
            Drawing::Label(l) => Some(l.text.clone()),
            Drawing::Stub(s) => Some(s.clone()),
            Drawing::Art(a) => a.warp.as_ref().map(|w| w.lines.iter().map(|l| l.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n")),
            _ => None,
        };
        if depth > MAX_DEPTH || said.is_some_and(|s| self.secrets.within(&s)) {
            self.covered += 1;
            chains_in(d, &mut self.chains);
            *d = black();
            return;
        }
        match d {
            Drawing::Image { data, .. } => clean_image(data),
            Drawing::Rect { blocks, .. } => self.blocks(blocks, false, depth + 1),
            Drawing::Group(v) => v.iter_mut().for_each(|x| self.drawing(&mut x.1, depth + 1)),
            Drawing::Figure { inside: Some(d), .. } | Drawing::Washout(d) | Drawing::Turned(d, _) | Drawing::Grows(d) | Drawing::Placed(d, ..) => self.drawing(d, depth + 1),
            Drawing::Art(a) => {
                if let Some(art::Fill::Picture(b, _)) = &mut a.fill {
                    clean_image(b);
                }
                if let Some(d) = &mut a.inside {
                    self.drawing(d, depth + 1);
                }
            }
            // One by one: a new kind of drawing has to be thought about here.
            Drawing::Figure { inside: None, .. } | Drawing::Chart(_) | Drawing::Label(_) | Drawing::Stub(_) | Drawing::Line { .. } | Drawing::Hidden => {}
        }
    }
}
fn black() -> Drawing {
    Drawing::Rect { blocks: vec![], background: Some(0), border: None, margin: [0.; 4], vertical: Vertical::Top, ellipse: false, linked: None }
}
/// Without the `\u{ad}` that debugging writes for what cannot be seen.
fn undebugged(s: &str) -> String {
    let mut o = String::new();
    let mut rest = s;
    while let Some((a, b)) = rest.split_once("\\u{") {
        o.push_str(a);
        let (code, after) = b.split_once('}').unwrap_or((b, ""));
        o.extend(u32::from_str_radix(code, 16).ok().and_then(char::from_u32));
        rest = after;
    }
    o + rest
}
/// An address with its `%20` as what they are.
fn unescaped(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = vec![];
    let mut i = 0;
    while i < b.len() {
        let code = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        o.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&o).into_owned()
}
/// A JPEG goes as it is to the PDF: without what cameras and editors write in it.
fn clean_image(d: &mut Arc<Vec<u8>>) {
    if let Some(b) = clean_jpeg(d) {
        *d = Arc::new(b);
    }
}
pub fn clean_jpeg(b: &[u8]) -> Option<Vec<u8>> {
    if !b.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut o = b[..2].to_vec();
    let mut i = 2;
    while let Some(&[0xFF, kind]) = b.get(i..i + 2) {
        if kind == 0xFF {
            i += 1;
            continue;
        }
        // Nothing goes after the end: that is where phones put a video or another photo.
        if kind == 0xD9 {
            o.extend([0xFF, 0xD9]);
            break;
        }
        let Some(&[hi, lo]) = b.get(i + 2..i + 4) else { break };
        let mut end = (i + 2 + u16::from_be_bytes([hi, lo]) as usize).clamp(i + 4, b.len());
        if kind == 0xDA {
            // The picture itself, up to the next marker that is not a part of it.
            let next = b[end..].windows(2).position(|w| w[0] == 0xFF && !matches!(w[1], 0 | 0xD0..=0xD7 | 0xFF));
            end = next.map_or(b.len(), |n| end + n);
        }
        // What is needed to see it well: JFIF, but not the thumbnail it may have, of the photo before
        // it was edited; the colour profile and Adobe's colour model.
        match kind {
            0xE0 if b[i + 4..end].starts_with(b"JFIF\0") && end >= i + 18 => {
                o.extend([0xFF, 0xE0, 0, 16]);
                o.extend(&b[i + 4..i + 16]);
                o.extend([0, 0]);
            }
            0xE2 if b[i + 4..end].starts_with(b"ICC_PROFILE\0") => o.extend(&b[i..end]),
            0xE0..=0xED | 0xEF | 0xFE => {}
            _ => o.extend(&b[i..end]),
        }
        i = end;
    }
    Some(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit_tests::editor_with;

    fn all_text(d: &Document) -> String {
        let mut s = String::new();
        every(d, &mut |p| {
            s.push_str(&p.text());
            s.push('\n');
        });
        s
    }
    const M: &str = r#"<w:rPr><w:shd w:val="clear" w:color="auto" w:fill="F7B3B9"/></w:rPr>"#;

    #[test]
    fn what_is_marked_is_not_there() {
        let e = editor_with(&format!(
            r#"<w:p><w:r><w:t xml:space="preserve">Don </w:t></w:r><w:r>{M}<w:t>Juan</w:t></w:r><w:r>{M}<w:t xml:space="preserve"> Pérez</w:t></w:r><w:r><w:t xml:space="preserve"> vive en </w:t></w:r><w:r>{M}<w:t>Li</w:t></w:r></w:p>
            <w:p><w:r><w:t xml:space="preserve">JUAN </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>PÉREZ</w:t></w:r><w:r><w:t>, Juan Pérezoso, Lima, Li</w:t></w:r><w:r><w:rPr><w:vanish/></w:rPr><w:t>oculto</w:t></w:r><w:del w:id="1" w:author="A"><w:r><w:delText>borrado</w:delText></w:r></w:del></w:p>"#
        ));
        let r = redact(&e.doc);
        assert_eq!(all_text(&r.doc), "Don XXXXXXXX XXXXXXXX vive en XXXXXXXX\nXXXXXXXX XXXXXXXX, Juan Pérezoso, Lima, Li\n");
        assert_eq!(r.covered, 3);
        assert!(!format!("{:?}", r.doc.sections).to_lowercase().contains("juan pérez\""));
        // The original is as it was, and what is covered is black on black.
        assert!(has_marks(&e.doc) && !has_marks(&r.doc));
        every(&r.doc, &mut |p| assert!(p.chunks.iter().filter(|t| matches!(&t.content, RunContent::Text(s) if s.starts_with("XXX"))).all(|t| (t.prop.color, t.prop.background) == (Some(0), Some(0)))));
    }

    /// A comment at a point splits the text it is shown on: nothing of it is left, and what is covered stays in one piece.
    #[test]
    fn comments_at_a_point() {
        let of = |c: &str| {
            let mut e = editor_with(&format!("<w:p><w:r>{M}<w:t>Juan Pérez</w:t></w:r><w:r>{c}</w:r><w:r><w:t> vive</w:t></w:r></w:p><w:p><w:r>{c}</w:r></w:p>"));
            let s = e.start();
            if !c.is_empty() {
                e.set_comment((crate::edit::TextPos { i: 0, ..s }, crate::edit::TextPos { i: 1, ..s }), "secreto").unwrap();
                let mut q = ooxml::Package::from_bytes(e.bytes().unwrap()).unwrap();
                let x = String::from_utf8(q.part("word/document.xml").unwrap()).unwrap();
                let id = x.split("commentRangeStart w:id=\"").nth(1).unwrap().split('"').next().unwrap().to_string();
                let x = x.replace(&format!("<w:commentRangeStart w:id=\"{id}\"/>"), "").replace(&format!("<w:commentRangeEnd w:id=\"{id}\"/>"), "").replace("w:id=\"999\"", &format!("w:id=\"{id}\""));
                q.set("word/document.xml", x.into_bytes());
                e = crate::edit::Editor::new(q.write().unwrap()).unwrap();
                assert!(format!("{:?}", e.doc.sections).contains("comment: Some"));
            }
            redact(&e.doc)
        };
        let (with, without) = (of("<w:commentReference w:id=\"999\"/>"), of(""));
        assert_eq!((all_text(&with.doc), with.covered), (all_text(&without.doc), without.covered));
        assert!(!format!("{:?}", with.doc.sections).contains("comment: Some") && with.doc.comments.is_empty());
    }

    #[test]
    fn links_names_and_pictures() {
        let s = Secrets::new(["Ana Ruiz", "x1", " ", "ana ruiz"]);
        assert_eq!(s.0.len(), 1);
        assert_eq!(s.clean("Contrato de ANA\u{a0}ruiz."), "Contrato de XXXXXXXX.");
        assert!(s.touch("https://a.es/anaruíz") && !s.touch("Ana") && !s.touch(" "));
        assert!(!s.are_in("Mariana Ruiz") && s.touch_link("mailto:ana%20ruiz@a.es"));
        let jfif = |t: [u8; 2]| [&[0xFF, 0xE0, 0, if t[0] > 0 { 19 } else { 16 }][..], b"JFIF\0", &[1, 2, 0, 0, 1, 0, 1], &t, if t[0] > 0 { b"Ana" } else { b"" }].concat();
        let profile = [&[0xFF, 0xE2, 0, 15][..], b"ICC_PROFILE\0", &[1]].concat();
        let jpeg = [
            &[0xFF, 0xD8][..], &jfif([1, 1]), &[0xFF, 0xE0, 0, 10], b"JFXX\0Ana", &[0xFF, 0xE1, 0, 5], b"Ana", &[0xFF, 0xE2, 0, 9], b"MPF\0Ana", &profile,
            &[0xFF, 0xFE, 0, 3, 9, 0xFF, 0xDA, 1, 2, 3],
        ].concat();
        assert_eq!(clean_jpeg(&jpeg).unwrap(), [&[0xFF, 0xD8][..], &jfif([0, 0]), &profile, &[0xFF, 0xDA, 1, 2, 3]].concat());
        assert_eq!(clean_jpeg(&jpeg[..12]).unwrap(), [0xFF, 0xD8]);
        assert!(clean_jpeg(b"\x89PNG").is_none());
        // Two scans, and what a phone leaves after the end.
        let two = [&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2, 8, 0xFF, 0, 0xFF, 0xD0, 9, 0xFF, 0xDA, 0, 2, 7, 0xFF, 0xD9][..], b"Ana"].concat();
        assert_eq!(clean_jpeg(&two).unwrap(), two[..two.len() - 3]);
    }

    #[test]
    fn found_however_it_is_written() {
        let s = Secrets::new(["(Quintanilla),", "Jose\u{301} Pe\u{301}rez", "山田", "\u{AD}", "¡!"]);
        for t in ["Quinta\u{AD}nilla", "QUINTA\u{200B}NILLA.", "José  Pérez", "jose\u{A0}perez", "J\u{2060}osé Pe\u{301}rez", "ｑｕｉｎｔａｎｉｌｌａ", "会社の山田さん"] {
            assert!(s.are_in(t), "{t:?}");
        }
        for t in ["Quintanillas", "José Pérezoso", "山本田", "Jose", ""] {
            assert!(!s.are_in(t), "{t:?}");
        }
        assert!(s.within("laquintanillas") && s.within("JoséPérez") && !s.within("quintana"));
        // With its accent, that does not stay behind.
        assert_eq!(s.clean("a José Pe\u{301}rez\u{301}: Quintanilla"), "a XXXXXXXX: XXXXXXXX");
        assert_eq!(places("a\u{AD}n\u{301}a, Ana y mañana", "ana"), [(0, 7), (9, 12), (16, 20)]);
        assert!(places("abc", "\u{AD} ").is_empty());
        assert_eq!(undebugged(r"Qu\u{ad}in\u{x}"), "Qu\u{AD}in");
    }
    #[test]
    fn equations_and_charts() {
        let e = editor_with(&format!(
            r#"<w:p><w:r>{M}<w:t>Zoraida</w:t></w:r><m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:r><m:t>xzoraida</m:t></m:r></m:oMath><m:oMath xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:r><m:t>y+1</m:t></m:r></m:oMath></w:p>"#
        ));
        let count = |d: &Document| {
            let mut n = 0;
            every(d, &mut |p| n += p.chunks.iter().filter(|t| matches!(t.content, RunContent::Equation(_))).count());
            n
        };
        assert_eq!((count(&e.doc), count(&redact(&e.doc).doc)), (2, 1));
        let mut w = Walk { secrets: Secrets::new(["zoraida"]), covered: 0, notes: HashSet::new(), chains: HashSet::new() };
        for (d, gone) in [(Drawing::Stub("ventasZoraida2".into()), true), (Drawing::Stub("ventas".into()), false)] {
            let mut d = d;
            w.drawing(&mut d, 0);
            assert_eq!(matches!(d, Drawing::Rect { .. }), gone);
        }
    }
    #[test]
    fn boxes_of_every_kind() {
        let blocks = editor_with(&format!("<w:p><w:r>{M}<w:t>Zoraida</w:t></w:r><w:r><w:t xml:space=\"preserve\"> y zoraida</w:t></w:r></w:p>")).doc.sections[0].blocks.clone();
        let text = |b: &[Block]| {
            let mut s = String::new();
            paragraphs(b, &mut |p| p.chunks.iter().for_each(|t| if let RunContent::Text(x) = &t.content { s.push_str(x) }));
            s
        };
        assert_eq!(text(&blocks), "Zoraida y zoraida");
        let bbox = || Box::new(Drawing::Rect { blocks: blocks.clone(), background: None, border: None, margin: [0.; 4], vertical: Vertical::Top, ellipse: false, linked: None });
        let figure = Drawing::Figure { geometry: "rect".into(), dash: None, background: None, border: None, inside: Some(bbox()) };
        for d in [*bbox(), Drawing::Grows(bbox()), Drawing::Turned(bbox(), 1), Drawing::Washout(bbox()), figure, Drawing::Group(vec![([0.; 4], Drawing::Grows(bbox()))])] {
            let mut d = d;
            let mut w = Walk { secrets: Secrets::new(["zoraida"]), covered: 0, notes: HashSet::new(), chains: HashSet::new() };
            w.drawing(&mut d, 0);
            assert!(w.covered == 2 && !format!("{d:?}").to_lowercase().contains("zoraida"), "{d:?}");
        }
    }
}
