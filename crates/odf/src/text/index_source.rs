//! What an index of an ODT says of itself that a DOCX has no place for: its name, whether it is
//! protected and its source, with what each entry is made of.
//!
//! It goes in the control around the index and comes back while the index is still of the same.
use super::dom::{xml_escape, E};
use super::model::*;
use super::references::{index_instruction, odf_index};
use ooxml::toc_entry::{CHAPTER, Entries};
use std::fmt::Write;
use std::sync::Arc;

/// The longest one that is kept.
const MAX: usize = 32 << 10;
const TAGS: [&str; 7] = ["table-of-content", "alphabetical-index", "bibliography", "illustration-index", "table-index", "object-index", "user-index"];
/// Those that Word may not have.
pub const OTHERS: &[&str] = TAGS.split_at(3).1;
const TITLE: &str = "</text:index-title-template>";

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    tag: &'static str,
    name: String,
    protected: bool,
    /// Its `text:…-source`, without the title.
    xml: String,
    /// The instruction of the index it makes, and what fills the space before its page numbers.
    made: String,
    fill: Option<Option<char>>,
}

/// That of an index with no other.
pub fn kind(c: &E) -> Option<IndexKind> {
    c.child(&format!("{}-source", c.n))?;
    OTHERS.iter().find(|t| c.n.strip_prefix("text:") == Some(t)).map(|t| IndexKind::Other(t))
}
/// The index that a control holds, of those that Word does not have, and how many blocks its title takes.
pub fn other(sdt: &E) -> Option<(Index, usize)> {
    let c = sdt.child("w:sdtPr")?.child("w:docPartObj")?;
    let titles = c.attr("ro:titles")?.parse().ok()?;
    let source = Source::from_word(c)?;
    let kind = IndexKind::Other(OTHERS.iter().find(|t| **t == source.tag && !source.xml.is_empty())?);
    Some((Index { kind, before: before(c), source: Some(source), ..Default::default() }, titles))
}
/// The instruction of an index, without what is marked for it, which depends on the document.
fn made(x: &Index) -> String {
    match &x.kind {
        IndexKind::Contents { levels, links, pages, styles, entries, within, .. } => {
            let within = within.as_ref().map(|_| CHAPTER.to_string());
            let kind = IndexKind::Contents { levels: *levels, links: *links, pages: *pages, styles: styles.clone(), marks: None, entries: entries.clone(), within };
            index_instruction(&Index { kind, ..Default::default() }).0 + &entries.code()
        }
        _ => index_instruction(x).0,
    }
}
/// Whether there is something marked for the table of contents.
pub fn marked(sections: &[Section]) -> bool {
    let mut on = false;
    for s in sections {
        super::references::each_paragraph(&s.blocks, &mut |p| on |= p.ins.iter().any(|i| matches!(i, Ins::Field { field: Field::TocEntry { index: None, .. }, .. })));
    }
    on
}
/// The tables of contents of an ODT list what is marked, but in Word that is only said if there is something.
pub fn unmarked(sections: &mut [Section]) {
    fn each(b: &mut [Block]) {
        for b in b {
            match b {
                Block::Index(Index { kind: IndexKind::Contents { marks, .. }, .. }) => *marks = None,
                Block::T(t) => t.rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| each(&mut c.blocks)),
                _ => {}
            }
        }
    }
    if !marked(sections) {
        sections.iter_mut().for_each(|s| each(&mut s.blocks));
    }
}
/// Those of a chapter keep to a bookmark in Word: it goes from the heading of the first level before the
/// index to the next one, or over the whole document if there is none before, as in LibreOffice.
pub fn chapters(d: &mut Doc) {
    let of_styles = d.outlines();
    // Where the headings are, and the indexes with the number of headings before them.
    let (mut headings, mut wanted) = (vec![], vec![]);
    for (i, s) in d.sections.iter().enumerate() {
        for (k, b) in s.blocks.iter().enumerate() {
            match b {
                Block::P(p) => {
                    let level = p.pp.outline.or_else(|| of_styles.get(p.style.as_deref()?).copied());
                    if level == Some(1) && !p.text().trim().is_empty() {
                        headings.push((i, k));
                    }
                }
                Block::Index(Index { kind: IndexKind::Contents { within: Some(_), .. }, .. }) => wanted.push((i, k, headings.len())),
                _ => {}
            }
        }
    }
    if wanted.is_empty() {
        return;
    }
    let edge = |d: &Doc, last: bool| {
        let mut all = d.sections.iter().enumerate().flat_map(|(i, s)| s.blocks.iter().enumerate().filter(|b| matches!(b.1, Block::P(_))).map(move |b| (i, b.0)));
        if last { all.last() } else { all.next() }
    };
    let (Some(first), Some(last)) = (edge(d, false), edge(d, true)) else { return };
    let mut put = |(i, k): (usize, usize), end: bool, x: Ins| {
        if let Block::P(p) = &mut d.sections[i].blocks[k] {
            let at = if end { p.ins.len() } else { 0 };
            p.ins.insert(at, x);
        }
    };
    // Those of the same chapter keep to the same bookmark.
    let mut names = vec![];
    let mut last_one: Option<(usize, String)> = None;
    for (i, k, before) in wanted {
        if let Some((_, name)) = last_one.as_ref().filter(|x| x.0 == before) {
            names.push((i, k, name.clone()));
            continue;
        }
        let name = format!("{CHAPTER}{}", names.len() + 1);
        match before.checked_sub(1) {
            Some(own) => {
                put(headings[own], false, Ins::BookmarkStart(name.clone()));
                let next = headings.get(before);
                put(*next.unwrap_or(&last), next.is_none(), Ins::BookmarkEnd(name.clone()));
            }
            None => {
                put(first, false, Ins::BookmarkStart(name.clone()));
                put(last, true, Ins::BookmarkEnd(name.clone()));
            }
        }
        last_one = Some((before, name.clone()));
        names.push((i, k, name));
    }
    for (i, k, name) in names {
        if let Block::Index(Index { kind: IndexKind::Contents { within, .. }, .. }) = &mut d.sections[i].blocks[k] {
            *within = Some(name);
        }
    }
}
/// ODF only has those of a chapter: that of any other bookmark becomes one.
pub fn warn_within(d: &mut Doc) {
    let mut on = false;
    let own = |b: &Block| matches!(b, Block::Index(Index { kind: IndexKind::Contents { within: Some(n), .. }, .. }) if !n.starts_with(CHAPTER));
    d.sections.iter().for_each(|s| on |= s.blocks.iter().any(own));
    if on {
        d.warn("El índice limitado a un marcador se guarda en ODT como índice de su capítulo.");
    }
}
/// What the control of a table of contents says of its entries, that its field cannot (`ro:entry`).
pub fn entry(x: &Index) -> String {
    match &x.kind {
        IndexKind::Contents { entries, pages, .. } if !entries.in_word(*pages) => format!(" ro:entry=\"{}\"", xml_escape(&entries.code())),
        _ => String::new(),
    }
}
pub fn read_entry(c: &E, x: &mut Index) {
    if let (IndexKind::Contents { entries, pages, .. }, Some(e)) = (&mut x.kind, c.attr("ro:entry").and_then(Entries::read_code)) {
        *pages = e.pages(*pages);
        *entries = e;
    }
}
/// Its title goes before its section, if it is only of paragraphs.
pub fn take_title(x: &mut Index) -> Vec<Block> {
    if x.source.is_none() || x.title.is_empty() || !x.title.iter().all(|b| matches!(b, Block::P(_))) {
        return vec![];
    }
    x.before = Some((x.title.len(), sum(&x.title)));
    std::mem::take(&mut x.title)
}
/// The titles that are before the section of their index, still as they were, are its own.
pub fn titles_back(sections: &mut [Section]) {
    for i in 1..sections.len() {
        let (past, now) = sections.split_at_mut(i);
        let (Some(past), Some(Section { continuous: true, blocks, .. })) = (past.last_mut(), now.first_mut()) else { continue };
        let [Block::Index(x)] = &mut blocks[..] else { continue };
        let Some((n, sum_of)) = x.before.take() else { continue };
        let Some(k) = past.blocks.len().checked_sub(n) else { continue };
        if x.title.is_empty() && past.blocks[k..].iter().all(|b| matches!(b, Block::P(_))) && sum(&past.blocks[k..]) == sum_of {
            x.title = past.blocks.split_off(k);
        }
    }
}
/// A number for the text of some paragraphs.
fn sum(b: &[Block]) -> u64 {
    let texts = b.iter().filter_map(|b| if let Block::P(p) = b { Some(p.text() + "\n") } else { None });
    texts.flat_map(String::into_bytes).fold(0xcbf2_9ce4_8422_2325, |h, c| (h ^ u64::from(c)).wrapping_mul(0x100_0000_01b3))
}
pub fn before(c: &E) -> Option<(usize, u64)> {
    let (n, sum) = c.attr("ro:before")?.split_once(' ')?;
    Some((n.parse().ok()?, u64::from_str_radix(sum, 16).ok()?))
}
/// What fills the space before the page numbers, if the entries have one.
pub fn fill(x: &Index) -> Option<Option<char>> {
    x.blocks.iter().find_map(|b| if let Block::P(p) = b { p.pp.tabs.as_ref()?.last().map(|t| t.fill) } else { None })
}
/// The same as a source says it.
fn leader(c: &E) -> Option<Option<char>> {
    let stop = c.elems().find_map(|t| t.child("text:index-entry-tab-stop"))?;
    Some(stop.attr("style:leader-char").and_then(|c| c.chars().next()).filter(|c| *c != ' '))
}
fn copy(x: &E, deep: u8, o: &mut String) -> Option<()> {
    let _ = write!(o, "<{}", x.n);
    // RustyOffice wrote it so until 0.6.3; nobody else reads it.
    let name = |n| if n == "text:alphabetic-separators" { "text:alphabetical-separators" } else { n };
    for (n, v) in crate::sound::attributes(x.a.iter().map(|(n, v)| (name(n.as_str()), v.as_str())).filter(|(n, _)| ["fo:", "style:", "text:", "loext:"].iter().any(|p| n.starts_with(p)))) {
        (o.len() + n.len() + v.len() <= MAX).then_some(())?;
        let _ = write!(o, " {n}=\"{}\"", xml_escape(v));
    }
    o.push('>');
    let start = o.len();
    if x.is("text:index-entry-span") {
        let t = x.text();
        (o.len() + t.len() <= MAX).then_some(())?;
        o.push_str(&xml_escape(&t));
    }
    for y in x.elems().filter(|y| deep < 3 && (y.n.starts_with("text:index-") || y.n.ends_with("-entry-template") && y.n.starts_with("text:")) && crate::sound::good_name(&y.n)) {
        copy(y, deep + 1, o)?;
    }
    if o.len() == start && !x.is("text:index-title-template") {
        o.insert(start - 1, '/');
    } else {
        let _ = write!(o, "</{}>", x.n);
    }
    (o.len() <= MAX).then_some(())
}

impl Source {
    /// That of an index of an ODT that has been read as `x`.
    pub fn read(c: &E, x: &Index) -> Option<Arc<Source>> {
        Source::parts(c, fill(x)).map(Arc::new)
    }
    fn parts(c: &E, fill: Option<Option<char>>) -> Option<Source> {
        let tag = TAGS.into_iter().find(|t| c.n.strip_prefix("text:") == Some(t))?;
        let mut xml = String::new();
        let source = c.child(&format!("text:{tag}-source"))?;
        copy(source, 0, &mut xml)?;
        let name = c.attr("text:name").unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect();
        Some(Source { tag, name, protected: c.attr("text:protected") == Some("true"), xml, made: made(&odf_index(c)?), fill: fill.or(leader(source)) })
    }
    /// The attributes of its `w:docPartObj`.
    pub fn word(&self, x: &Index) -> String {
        let fill = fill(x).map_or(String::new(), |c| format!(" ro:fill=\"{}\"", xml_escape(&c.unwrap_or(' ').to_string())));
        // One that is another by now only has its name.
        let xml = if self.holds(x) { format!(" ro:source=\"{}\"", xml_escape(&self.xml)) } else { String::new() };
        let before = x.before.map_or(String::new(), |(n, sum)| format!(" ro:before=\"{n} {sum:x}\""));
        format!(" ro:index=\"{} {} {}\"{fill}{before}{xml}", self.tag, if self.protected { "protected" } else { "free" }, xml_escape(&self.name))
    }
    pub fn from_word(c: &E) -> Option<Arc<Source>> {
        let mut w = c.attr("ro:index")?.splitn(3, ' ');
        let tag = w.next().and_then(|t| TAGS.into_iter().find(|k| *k == t))?;
        let protected = w.next() == Some("protected");
        let name: String = w.next().unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect();
        let fill = c.attr("ro:fill").map(|f| f.chars().next().filter(|c| *c != ' '));
        let whole = |xml: &str| {
            let x = format!("<text:{tag} xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:loext=\"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0\">{xml}</text:{tag}>");
            Source::parts(&super::dom::read(x.as_bytes()).ok()?, fill)
        };
        let s = c.attr("ro:source").filter(|x| x.len() <= MAX).and_then(whole);
        let none = || Source { tag, name: String::new(), protected, xml: String::new(), made: String::new(), fill: None };
        Some(Arc::new(Source { name, protected, ..s.unwrap_or_else(none) }))
    }
    fn holds(&self, x: &Index) -> bool {
        !self.xml.is_empty() && self.made == made(x) && (matches!(x.kind, IndexKind::Other(_)) || fill(x).is_none_or(|f| self.fill.is_none_or(|g| f == g)))
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn protected(&self) -> &'static str {
        if self.protected { " text:protected=\"true\"" } else { "" }
    }
    /// The element of the index and its source, if it still says how it is. `style` tells how a
    /// style of paragraph, or of letters, is called now.
    pub fn written(&self, x: &Index, title: &str, style: &dyn Fn(&str, bool) -> Option<String>) -> Option<(&'static str, String)> {
        self.holds(x).then_some(())?;
        const NAME: &str = " text:style-name=\"";
        let mut o = String::new();
        for part in self.xml.split_inclusive('>') {
            let at = part.find(NAME).map(|i| i + NAME.len()).and_then(|i| Some((i, i + part[i..].find('"')?)));
            match at.and_then(|(a, b)| Some((a, b, style(&part[a..b], part.starts_with("<text:index-entry-"))?))) {
                Some((a, b, n)) => o.extend([&part[..a], &xml_escape(&n), &part[b..]]),
                None => o.push_str(part),
            }
        }
        Some((self.tag, o.replacen(TITLE, &format!("{title}{TITLE}"), 1)))
    }
}
