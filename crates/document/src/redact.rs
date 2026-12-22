//! Redaction: text and objects are marked in the document, and a copy is made where what is marked
//! does not exist any more, to export it. Nothing is hidden behind anything: the copy has other text.
//! A mark is a background colour of its own, so it is saved in any format and undone as any other.
use crate::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Background of what is marked.
pub const MARK: Color = 0xF7B3B9;
/// What is written instead, in black on black: one for each eight letters, so as not to tell how many there were.
const BLOCK: &str = "XXXXXXXX";
/// A marked text with fewer letters is not looked for in the rest of the document.
const MIN_LETTERS: usize = 3;
const MAX_DEPTH: usize = 40;

/// A word of what is marked with fewer letters says nothing by itself, unless it has digits.
const MIN_WORD: usize = 4;
/// With more words than these, what is not seen on the page is not even looked at: it does not go.
const MAX_WORDS: usize = 2000;

/// Texts that must not be anywhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Secrets(Vec<Vec<char>>, HashSet<String>);

/// Without case or accents, one letter for each.
fn fold(c: char) -> char {
    if c.is_whitespace() || c.is_control() {
        return ' ';
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'à'..='å' => 'a',
        'ç' => 'c',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ñ' => 'n',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        'ý' | 'ÿ' => 'y',
        c => c,
    }
}
impl Secrets {
    pub fn new<'a>(v: impl IntoIterator<Item = &'a str>) -> Secrets {
        let all: Vec<Vec<char>> = v.into_iter().map(|s| s.trim().chars().map(fold).collect()).collect();
        let long = |w: &&[char]| w.len() >= MIN_WORD || w.len() >= MIN_LETTERS && w.iter().any(|c| c.is_ascii_digit());
        let words = all.iter().flat_map(|s| s.split(|c| !c.is_alphanumeric())).filter(long).map(|w| w.iter().collect()).collect();
        let mut o: Vec<Vec<char>> = all.into_iter().filter(|s| s.iter().filter(|c| c.is_alphanumeric()).count() >= MIN_LETTERS).collect();
        // The longest first: they take in the shorter ones.
        o.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        o.dedup();
        Secrets(o, words)
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Where they are, in characters: whole words, without looking at the case.
    fn find(&self, text: &[char]) -> Vec<(usize, usize)> {
        let mut by_first: HashMap<char, Vec<&Vec<char>>> = HashMap::new();
        self.0.iter().for_each(|s| by_first.entry(s[0]).or_default().push(s));
        let word = |i: usize| text[i].is_alphanumeric();
        let mut o = vec![];
        let mut i = 0;
        while i < text.len() {
            let hit = by_first.get(&text[i]).and_then(|v| {
                v.iter().map(|s| (i + s.len(), s)).find(|(end, s)| {
                    *end <= text.len() && text[i..*end] == s[..] && !(i > 0 && word(i) && word(i - 1)) && !(*end < text.len() && word(*end - 1) && word(*end))
                })
            });
            match hit {
                Some((end, _)) => {
                    o.push((i, end));
                    i = end;
                }
                None => i += 1,
            }
        }
        o
    }
    pub fn are_in(&self, s: &str) -> bool {
        !self.0.is_empty() && !self.find(&s.chars().map(fold).collect::<Vec<_>>()).is_empty()
    }
    /// For what goes in the file without being seen: whether it has any word of them, even inside another.
    pub fn touch(&self, s: &str) -> bool {
        if s.trim().is_empty() {
            return false;
        }
        let f: String = s.chars().map(fold).collect();
        self.1.len() > MAX_WORDS || self.are_in(s) || self.1.iter().any(|w| f.contains(w))
    }
    /// The text without them.
    pub fn clean(&self, s: &str) -> String {
        let c: Vec<char> = s.chars().collect();
        let mut o = String::new();
        let mut from = 0;
        for (a, b) in self.find(&c.iter().map(|c| fold(*c)).collect::<Vec<_>>()) {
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
    let texts = marked_texts(d);
    let mut w = Walk { secrets: Secrets::new(texts.iter().map(|s| s.as_str())), covered: 0, notes: HashSet::new() };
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
    let f = &mut doc.field_data;
    for s in [&mut f.title, &mut f.subject, &mut f.author] {
        *s = w.secrets.clean(s);
    }
    f.path = f.path.take().map(|p| w.secrets.clean(&p).into());
    Redacted { doc, covered: w.covered, secrets: w.secrets }
}

struct Walk {
    secrets: Secrets,
    covered: usize,
    /// Notes whose reference was marked.
    notes: HashSet<usize>,
}
impl Walk {
    fn blocks(&mut self, v: &mut Vec<Block>, all: bool, depth: usize) {
        if depth > MAX_DEPTH {
            // Nobody has looked at it: it does not go.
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
                RunContent::Text(s) => said.extend(s.chars().map(fold)),
                RunContent::Tab | RunContent::LineBreak => said.push(' '),
                _ => said.push('\u{1}'),
            }
        }
        let hits = self.secrets.find(&said);
        let mut next = hits.iter().peekable();
        let mut covered = |i: usize| {
            while next.next_if(|h| h.1 <= i).is_some() {}
            next.peek().is_some_and(|h| h.0 <= i)
        };
        let mut o: Vec<Run> = Vec::with_capacity(p.chunks.len());
        let mut hidden: Option<(Arc<PropC>, usize)> = None;
        let mut i = 0;
        for mut t in std::mem::take(&mut p.chunks) {
            let whole = all || is_marked(&t.prop);
            let clean = {
                let q = &t.prop;
                let link = q.link.as_ref().filter(|l| !whole && !self.secrets.touch(l) && !self.secrets.touch(&unescaped(l))).cloned();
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
        let prop = PropC { background: Some(0), color: Some(0), underline: None, underline_color: None, strike: false, double_strike: false, small_caps: false, position: 0, raise: 0., char_spacing: 0., link: None, ..(*p).clone() };
        o.push(Run { prop: Arc::new(prop), content: RunContent::Text(vec![BLOCK; n.div_ceil(8)].join(" ")) });
    }
    fn object(&mut self, mut x: Object, whole: bool, depth: usize) -> Object {
        if whole {
            self.covered += 1;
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
            Drawing::Chart(c) => Some(format!("{c:?}")),
            Drawing::Label(l) => Some(l.text.clone()),
            Drawing::Stub(s) => Some(s.clone()),
            Drawing::Art(a) => a.warp.as_ref().map(|w| w.lines.iter().map(|l| l.iter().map(|p| p.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n")),
            _ => None,
        };
        if depth > MAX_DEPTH || said.is_some_and(|s| self.secrets.are_in(&s)) {
            self.covered += 1;
            *d = black();
            return;
        }
        match d {
            Drawing::Image { data, .. } => clean_image(data),
            Drawing::Rect { blocks, .. } => self.blocks(blocks, false, depth + 1),
            Drawing::Group(v) => v.iter_mut().for_each(|x| self.drawing(&mut x.1, depth + 1)),
            Drawing::Figure { inside: Some(d), .. } | Drawing::Washout(d) | Drawing::Turned(d, _) => self.drawing(d, depth + 1),
            Drawing::Art(a) => {
                if let Some(art::Fill::Picture(b)) = &mut a.fill {
                    clean_image(b);
                }
                if let Some(d) = &mut a.inside {
                    self.drawing(d, depth + 1);
                }
            }
            _ => {}
        }
    }
}
fn black() -> Drawing {
    Drawing::Rect { blocks: vec![], background: Some(0), border: None, margin: [0.; 4], vertical: Vertical::Top, ellipse: false }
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
fn clean_jpeg(b: &[u8]) -> Option<Vec<u8>> {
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
        // What is needed to see it well: JFIF, the colour profile and Adobe's colour model.
        if !matches!(kind, 0xE1 | 0xE3..=0xED | 0xEF | 0xFE) {
            o.extend(&b[i..end]);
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

    #[test]
    fn links_names_and_pictures() {
        let s = Secrets::new(["Ana Ruiz", "x1", " ", "ana ruiz"]);
        assert_eq!(s.0.len(), 1);
        assert_eq!(s.clean("Contrato de ANA\u{a0}ruiz."), "Contrato de XXXXXXXX.");
        assert!(s.touch("https://a.es/anaruíz") && !s.touch("Ana") && !s.touch(" "));
        assert!(!s.are_in("Mariana Ruiz") && s.are_in(&unescaped("mailto:ana%20ruiz@a.es")));
        let jpeg = [&[0xFF, 0xD8, 0xFF, 0xE0, 0, 3, 7][..], &[0xFF, 0xE1, 0, 5, b'A', b'n', b'a'], &[0xFF, 0xFE, 0, 3, 9], &[0xFF, 0xDA, 1, 2, 3]].concat();
        assert_eq!(clean_jpeg(&jpeg).unwrap(), [0xFF, 0xD8, 0xFF, 0xE0, 0, 3, 7, 0xFF, 0xDA, 1, 2, 3]);
        assert_eq!(clean_jpeg(&jpeg[..12]).unwrap(), [0xFF, 0xD8, 0xFF, 0xE0, 0, 3, 7]);
        assert!(clean_jpeg(b"\x89PNG").is_none());
        // Two scans, and what a phone leaves after the end.
        let two = [&[0xFF, 0xD8, 0xFF, 0xDA, 0, 2, 8, 0xFF, 0, 0xFF, 0xD0, 9, 0xFF, 0xDA, 0, 2, 7, 0xFF, 0xD9][..], b"Ana"].concat();
        assert_eq!(clean_jpeg(&two).unwrap(), two[..two.len() - 3]);
    }
}
