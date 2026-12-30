//! Cross-references to headings, captions, notes and numbered paragraphs, and bringing them up
//! to date. Each one is a Word field (`REF`, `PAGEREF`, `NOTEREF`) that points at a hidden
//! `_Ref…` bookmark on its target.
//!
//! Nothing here runs while typing: the document is walked when the list of targets is asked for
//! or when the fields are updated.
use super::cell_formulas::set_results;
use super::comments::put_at;
use super::legends::sequence_of;
use super::*;
use std::cell::OnceCell;

/// The item that each one of a list is under.
type Above = HashMap<u32, u32>;

/// Most targets listed.
const MAX_TARGETS: usize = 20_000;
/// Longest text a reference shows, in characters.
const MAX_TEXT: usize = 300;
/// Most paragraphs a bookmark may span to be read as text.
const MAX_SPAN: usize = 50;

#[derive(Clone, Debug, PartialEq)]
pub enum RefKind {
    Heading,
    /// A paragraph of a numbered list.
    Numbered,
    /// A caption, with the name of its sequence.
    Caption(String),
    Footnote,
    Endnote,
    /// A bookmark that somebody put: its name is the text.
    Bookmark,
}
/// Something a cross-reference can point at.
#[derive(Clone, Debug, PartialEq)]
pub struct RefTarget {
    pub kind: RefKind,
    /// Paragraph it is in.
    pub p: u32,
    /// Outline level of a heading.
    pub level: u8,
    pub text: String,
    /// Its number, without the final full stop; empty if it has none.
    pub number: String,
    /// Element of the note reference.
    note: u32,
}
/// What the reference shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefShow {
    Text,
    Number,
    /// The number with those of the levels above.
    FullNumber,
    Page,
    /// «Figure 3» of a caption.
    Label,
    /// What follows the number of a caption.
    CaptionText,
}
/// What updating the document did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Updated {
    /// Fields whose text changed.
    pub fields: usize,
    /// References to something that is no longer there: they keep their text.
    pub broken: usize,
    pub indexes: usize,
    /// The style of the citations, when it is not one written here: they are left as they are.
    pub foreign_style: Option<String>,
}

/// The instruction of a field of a paragraph.
pub(super) fn instruction(p: &Elem, c: &Field) -> String {
    if c.simple {
        return c.begin.and_then(|id| p.find(id)).and_then(|x| x.attr("instr")).unwrap_or_default();
    }
    let mut s = String::new();
    for x in c.marks.iter().filter_map(|m| p.find(*m)).filter(|x| x.is("instrText")) {
        if s.len() < 2000 {
            s.push_str(&x.text());
        }
    }
    s
}
/// Where the result of a field is in the paragraph.
pub(super) fn result_span(f: &[Font], c: &Field) -> Option<(u32, u32)> {
    let mut v = runs(f).filter(|(_, x)| x.len > 0 && c.inside.contains(&x.id));
    let first = v.next()?;
    let last = v.last().unwrap_or(first);
    Some((first.0, last.0 + last.1.len))
}
/// Bookmarks that start and end in this paragraph, with their span.
fn bookmark_spans(p: &Elem, f: &[Font]) -> Vec<(String, u32, u32)> {
    let ends: HashMap<u32, u32> = runs(f).filter(|(_, x)| x.id != 0).map(|(a, x)| (x.id, a + x.len)).collect();
    let mut at = 0;
    let mut open: Vec<(String, String, u32)> = vec![];
    let mut v = vec![];
    p.walk(&mut |x| {
        if let Some(e) = ends.get(&x.id) {
            at = *e;
        } else if x.is("bookmarkStart") {
            open.push((x.attr("id").unwrap_or_default(), x.attr("name").unwrap_or_default(), at));
        } else if x.is("bookmarkEnd") {
            let id = x.attr("id").unwrap_or_default();
            if let Some(k) = open.iter().position(|o| o.0 == id) {
                let (_, n, a) = open.remove(k);
                v.push((n, a, at));
            }
        }
    });
    v
}
/// The number of a list item without the final full stop, as Word shows it; `None` for bullets.
pub(super) fn item_number(p: &Paragraph) -> Option<String> {
    p.prop.num?;
    let t = p.mark.as_ref()?.text.trim();
    t.chars().any(char::is_alphanumeric).then(|| t.trim_end_matches('.').to_string())
}
/// The number of a heading without the words around it («1» in «Chapter 1.»), as `STYLEREF 1 \s`
/// shows it.
pub(super) fn chapter_number(p: &Paragraph) -> Option<String> {
    let m = p.mark.as_ref().filter(|_| p.prop.num.is_some())?;
    m.text.get(m.number.0 as usize..m.number.1 as usize).filter(|t| !t.is_empty()).map(Into::into)
}
/// Visible text in one line.
fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect()
}
/// `REF`, `PAGEREF` or `NOTEREF`, the bookmark and the switches of an instruction.
fn parse_reference(instr: &str) -> Option<(String, String, Vec<String>)> {
    let mut w = ooxml::word_fields::words(instr).into_iter();
    let kind = w.next()?.to_ascii_uppercase();
    if !matches!(kind.as_str(), "REF" | "PAGEREF" | "NOTEREF") {
        return None;
    }
    let rest: Vec<String> = w.collect();
    let name = rest.iter().find(|x| !x.starts_with('\\'))?.clone();
    Some((kind, name, rest.into_iter().filter(|x| x.starts_with('\\')).map(|x| x.to_ascii_lowercase()).collect()))
}

/// What the references need to know of a bookmark.
#[derive(Default)]
struct Pointed {
    p: u32,
    text: String,
    paragraphs: usize,
    /// Where it is itself, which may be a paragraph of a box in `p`.
    own: u32,
    /// The note whose reference is inside.
    note: Option<(bool, String)>,
}
impl Pointed {
    fn is_empty(&self) -> bool {
        self.note.is_none() && self.text.trim().is_empty()
    }
}
/// Each element inside of one, the paragraph it is in and whether it is struck out.
fn not_struck(e: &Elem, p: u32, struck: bool, f: &mut impl FnMut(&Elem, u32, bool)) {
    let p = if e.is("p") { e.id } else { p };
    for x in e.elems() {
        let struck = struck || resolve::deletes(x);
        f(x, p, struck);
        not_struck(x, p, struck, f);
    }
}

impl Editor {
    /// The paragraphs of the body as they are written, in a single walk.
    pub(super) fn body_elems(&self) -> Vec<&Elem> {
        let mut v = vec![];
        self.tree.root.walk(&mut |x| {
            if x.is("p") && self.groups.get(&x.id) == Some(&0) {
                v.push(x);
            }
        });
        v
    }
    /// The paragraphs as they are shown, by their identifier.
    pub(super) fn shown(&self) -> HashMap<u32, &Paragraph> {
        let mut m = HashMap::new();
        all_paragraphs(&self.doc, &mut |p| {
            if p.id != 0 {
                m.entry(p.id).or_insert(p);
            }
        });
        m
    }

    /// Everything in the body a cross-reference can point at, in order.
    pub fn reference_targets(&self) -> Vec<RefTarget> {
        let (shown, above) = (self.shown(), OnceCell::new());
        let notes: HashMap<(bool, &str), &Note> = self.doc.notes.iter().map(|n| ((n.final_, n.id.as_str()), n)).collect();
        let mut v = vec![];
        for x in self.body_elems() {
            let Some(p) = shown.get(&x.id) else { continue };
            if v.len() >= MAX_TARGETS {
                break;
            }
            let text = one_line(&p.text());
            let number = item_number(p);
            if let Some((name, n)) = sequence_of(x) {
                v.push(RefTarget { kind: RefKind::Caption(name), p: p.id, level: 0, text, number: n, note: 0 });
            } else if let Some(level) = p.prop.outline.filter(|_| !text.is_empty()) {
                v.push(RefTarget { kind: RefKind::Heading, p: p.id, level, text, number: number.unwrap_or_default(), note: 0 });
            } else if let Some(n) = number {
                v.push(RefTarget { kind: RefKind::Numbered, p: p.id, level: 0, text, number: self.full_number(p.id, None, above.get_or_init(|| self.items_above())).unwrap_or(n), note: 0 });
            }
            if !p.chunks.iter().any(|c| matches!(c.content, RunContent::Note(_))) {
                continue;
            }
            x.walk(&mut |y| {
                let final_ = y.is("endnoteReference");
                if !final_ && !y.is("footnoteReference") {
                    return;
                }
                let id = y.attr("id").unwrap_or_default();
                let Some(n) = notes.get(&(final_, id.as_str())) else { return };
                let mut t = String::new();
                paragraphs(&n.blocks, &mut |q| {
                    if t.len() < MAX_TEXT {
                        t.push_str(&q.text());
                        t.push(' ');
                    }
                });
                v.push(RefTarget { kind: if final_ { RefKind::Endnote } else { RefKind::Footnote }, p: p.id, level: 0, text: one_line(t.trim_start().strip_prefix(n.mark.as_str()).unwrap_or(&t)), number: n.mark.clone(), note: y.id });
            });
        }
        let room = MAX_TARGETS.saturating_sub(v.len());
        v.extend(self.bookmarks().into_iter().take(room).map(|(text, at)| RefTarget { kind: RefKind::Bookmark, p: at.p, level: 0, text, number: String::new(), note: 0 }));
        v
    }

    /// The stretch of its paragraph a reference points at.
    fn target_span(&self, t: &RefTarget, show: RefShow) -> R<(u32, u32)> {
        let gone = "eso a lo que apunta la referencia ya no está";
        let p = self.paragraph(t.p).ok_or(gone)?;
        let end = len(&p.fonts);
        match t.kind {
            RefKind::Footnote | RefKind::Endnote => runs(&p.fonts).find(|(_, x)| x.id == t.note).map(|(a, x)| (a, a + x.len)).ok_or_else(|| gone.into()),
            RefKind::Caption(ref name) if matches!(show, RefShow::Label | RefShow::Number | RefShow::CaptionText) => {
                let (_, _, x) = self.place(t.p)?;
                let c = fields(&x).into_iter().find(|c| super::legends::is_sequence(&instruction(&x, c), name)).ok_or(gone)?;
                let (a, b) = result_span(&p.fonts, &c).ok_or(gone)?;
                Ok(match show {
                    RefShow::Label => (0, b),
                    RefShow::Number => (a, b),
                    _ => {
                        let l = p.logical();
                        let rest = l.get(b as usize..).unwrap_or("");
                        let cut = rest.len() - rest.trim_start_matches([':', '.', ' ', '-', '–', '—', '\t', '\u{a0}']).len();
                        if cut == rest.len() {
                            return Err("esa leyenda no tiene texto".into());
                        }
                        (b + cut as u32, end)
                    }
                })
            }
            _ => Ok((0, end)),
        }
    }
    /// Hidden bookmark on a stretch of a paragraph: the one there is, or a new one.
    pub(super) fn hidden_bookmark(&mut self, p: u32, a: u32, b: u32) -> R<String> {
        let (pp, k, mut x) = self.place(p)?;
        let mut f = self.fonts(p);
        if let Some(m) = bookmark_spans(&x, &f).into_iter().find(|m| m.0.starts_with("_Ref") && (m.1, m.2) == (a, b)) {
            return Ok(m.0);
        }
        let id = self.annotation_id();
        let name = format!("_Ref{}", 200_000_000 + id.parse::<u64>().unwrap_or(0));
        let begin = self.e("bookmarkStart", &[("id", &id), ("name", &name)]);
        let end = self.e("bookmarkEnd", &[("id", &id)]);
        if b >= len(&f) {
            x.children.push(Child::E(end));
        } else {
            put_at(&mut self.tree, &mut x, &mut f, b, vec![end]);
        }
        if a == 0 {
            let k = after_ppr(&x);
            x.children.insert(k, Child::E(begin));
        } else {
            put_at(&mut self.tree, &mut x, &mut f, a, vec![begin]);
        }
        self.set_paragraph(pp, k, x);
        Ok(name)
    }

    /// How the number of each page is written, in order from the first one: `i`, `ii`, `1`… The
    /// pages that indexes and references are given count from 1. Without this, they are written
    /// as they are.
    pub fn lend_page_labels(&mut self, v: Vec<String>) {
        self.page_labels = v;
    }
    pub(super) fn page_label(&self, n: usize) -> String {
        n.checked_sub(1).and_then(|i| self.page_labels.get(i)).cloned().unwrap_or_else(|| n.to_string())
    }
    /// Cross-reference at the cursor; `link` makes it lead to its target.
    pub fn insert_cross_reference(&mut self, sel: Selection, t: &RefTarget, show: RefShow, link: bool, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        if t.kind == RefKind::Bookmark {
            return self.insert_reference(sel, &t.text, (show == RefShow::Page).then(|| page(t.p).unwrap_or(1)), link);
        }
        let (a, b) = self.target_span(t, show)?;
        let note = matches!(t.kind, RefKind::Footnote | RefKind::Endnote);
        let caption = matches!(t.kind, RefKind::Caption(_));
        if matches!(show, RefShow::Number | RefShow::FullNumber) && t.number.is_empty() {
            return Err("ese párrafo no tiene número".into());
        }
        if a == b {
            return Err("ese párrafo está vacío".into());
        }
        self.step(sel, false, |e| {
            let name = e.hidden_bookmark(t.p, a, b)?;
            e.reread()?;
            let (kind, extra) = match show {
                RefShow::Page => ("PAGEREF", ""),
                _ if note => ("NOTEREF", ""),
                RefShow::Number if !caption => ("REF", " \\r"),
                RefShow::FullNumber => ("REF", " \\w"),
                _ => ("REF", ""),
            };
            let instr = format!("{kind} {name}{extra}{}", if link { " \\h" } else { "" });
            let known = e.pointed(&HashSet::from([name.to_lowercase()]));
            let res = e.reference_value(sel.0.p, &instr, &known, &OnceCell::new(), page).flatten().unwrap_or_else(|| "?".into());
            e.put_field(sel, &instr, &res)
        })
    }

    /// The text between the ends of a bookmark, if there is any.
    pub(super) fn bookmark_text(&self, name: &str) -> Option<String> {
        let n = name.to_lowercase();
        let z = self.pointed(&HashSet::from([n.clone()])).remove(&n)?;
        Some(z.text.chars().take(MAX_TEXT).collect::<String>()).filter(|t| !t.trim().is_empty())
    }
    /// The bookmarks asked for (in lower case), with their text and what they hold: not what is struck out. Of
    /// what has been moved with the changes tracked, what counts is where it is now.
    fn pointed(&self, wanted: &HashSet<String>) -> HashMap<String, Pointed> {
        let mut m: HashMap<String, Pointed> = HashMap::new();
        if wanted.is_empty() {
            return m;
        }
        // Those that have another name until that is decided: the last place of each.
        let mut moved: HashMap<String, (u32, String)> = HashMap::new();
        // Bookmarks open now: their identifier and name.
        let mut open: Vec<(String, String)> = vec![];
        for x in self.body_elems() {
            for (_, n) in &open {
                if let Some(z) = m.get_mut(n) {
                    z.paragraphs += 1;
                    if !z.text.is_empty() {
                        z.text.push(' ');
                    }
                }
            }
            open.retain(|(_, n)| m.get(n).is_some_and(|z| z.paragraphs < MAX_SPAN));
            not_struck(x, x.id, false, &mut |y, own, struck| match y.local() {
                "bookmarkStart" => {
                    let n = y.attr("name").unwrap_or_default().to_lowercase();
                    let other = anchors::moved_name(&n).filter(|k| wanted.contains(k.1));
                    if (other.is_some() || wanted.contains(&n)) && !m.contains_key(&n) {
                        if let Some((k, name)) = other {
                            let last = moved.entry(name.to_string()).or_default();
                            if k >= last.0 {
                                *last = (k, n.clone());
                            }
                        }
                        m.insert(n.clone(), Pointed { p: x.id, own, ..Default::default() });
                        open.push((y.attr("id").unwrap_or_default(), n));
                    }
                }
                "bookmarkEnd" => {
                    let id = y.attr("id").unwrap_or_default();
                    open.retain(|o| o.0 != id);
                }
                _ if struck => {}
                "footnoteReference" | "endnoteReference" => {
                    for (_, n) in &open {
                        if let Some(z) = m.get_mut(n).filter(|z| z.note.is_none()) {
                            z.note = Some((y.is("endnoteReference"), y.attr("id").unwrap_or_default()));
                        }
                    }
                }
                "t" | "tab" | "br" | "noBreakHyphen" if !open.is_empty() => {
                    let t = match y.local() {
                        "t" => y.text(),
                        "noBreakHyphen" => "\u{2011}".into(),
                        _ => " ".into(),
                    };
                    for (_, n) in &open {
                        if let Some(z) = m.get_mut(n).filter(|z| z.text.len() < MAX_TEXT * 4) {
                            z.text.push_str(&t);
                        }
                    }
                }
                _ => {}
            });
        }
        for (name, (_, other)) in moved {
            let Some(there) = m.remove(&other).filter(|z| !z.is_empty()) else { continue };
            if m.get(&name).is_none_or(Pointed::is_empty) {
                m.insert(name, there);
            }
        }
        m
    }
    /// What a reference shows now, if it is one and points at something.
    pub(super) fn reference_now(&self, at: u32, instr: &str, page: &dyn Fn(u32) -> Option<usize>) -> Option<String> {
        let (_, name, _) = parse_reference(instr)?;
        let known = self.pointed(&HashSet::from([name.to_lowercase()]));
        self.reference_value(at, instr, &known, &OnceCell::new(), page).flatten()
    }
    /// The new result of a reference in the paragraph `at`: `None` if it is not one (or it is one we leave alone), and
    /// `Some(None)` if its target is gone.
    fn reference_value(&self, at: u32, instr: &str, known: &HashMap<String, Pointed>, above: &OnceCell<Above>, page: &dyn Fn(u32) -> Option<usize>) -> Option<Option<String>> {
        let (kind, name, sw) = parse_reference(instr)?;
        let has = |s: &str| sw.iter().any(|x| x == s);
        // «Above» and «below» stay as they were written.
        if has("\\p") {
            return None;
        }
        // One of ours with nothing left inside points at something that was deleted.
        let Some(z) = known.get(&name.to_lowercase()).filter(|z| !name.starts_with("_Ref") || !z.is_empty()) else { return Some(None) };
        let text = |s: &str| Some(s.chars().take(MAX_TEXT).collect::<String>()).filter(|s| !s.trim().is_empty());
        Some(match kind.as_str() {
            "PAGEREF" => page(z.p).map(|n| self.page_label(n)),
            "NOTEREF" => z.note.as_ref().and_then(|(f, id)| self.doc.notes.iter().position(|n| n.final_ == *f && n.id == *id)).map(|i| self.mark_on_page(i, page)),
            _ if has("\\w") => self.full_number(z.p, None, above.get_or_init(|| self.items_above())),
            _ if has("\\r") => self.full_number(z.p, Some(at), above.get_or_init(|| self.items_above())),
            _ if has("\\n") => self.paragraph(z.p).and_then(item_number),
            _ => text(&z.text),
        })
    }
    /// The mark of a note, which may be counted from the first one of its page.
    fn mark_on_page(&self, i: usize, page: &dyn Fn(u32) -> Option<usize>) -> String {
        if !self.doc.notes_by_page() || self.doc.notes[i].final_ {
            return self.doc.notes[i].mark.clone();
        }
        let mut pages: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
        for s in &self.doc.sections {
            paragraphs(&s.blocks, &mut |p| {
                for c in &p.chunks {
                    if let RunContent::Note(k) = c.content {
                        pages.entry(page(p.id).unwrap_or(0)).or_default().push(k);
                    }
                }
            });
        }
        self.doc.marks_by_page(pages.values().map(|v| &v[..])).swap_remove(i)
    }
    /// The item each one of a list is under: the nearest before it of a level above, in the same text.
    fn items_above(&self) -> Above {
        let shown = self.shown();
        let (mut o, mut open) = (Above::new(), HashMap::<_, Vec<(usize, u32)>>::new());
        for id in &self.ids {
            let Some((num, level)) = shown.get(id).and_then(|p| p.prop.num) else { continue };
            let v = open.entry((self.groups.get(id), num)).or_default();
            while v.pop_if(|x| x.0 >= level).is_some() {}
            if let Some(x) = v.last() {
                o.insert(*id, x.1);
            }
            v.push((level, *id));
        }
        o
    }
    /// The number of a list item with those of the levels above it: «2.a)». Read in `from`, without
    /// those it is under too: «a)» in the item 2, or in another one of it.
    fn full_number(&self, p: u32, from: Option<u32>, above: &Above) -> Option<String> {
        let mut o = item_number(self.paragraph(p)?)?;
        let up = |p: &u32| above.get(p).copied();
        let near: Vec<u32> = std::iter::successors(from, up).collect();
        for q in std::iter::successors(up(&p), up) {
            if near.contains(&q) {
                break;
            }
            if let Some(t) = self.paragraph(q).and_then(item_number) {
                // A legal numbering («2.1») already carries the levels above.
                if !o.starts_with(&t) {
                    o = if t.ends_with(|c: char| c.is_alphanumeric()) && o.starts_with(|c: char| c.is_alphanumeric()) { format!("{t}.{o}") } else { format!("{t}{o}") };
                }
            }
        }
        Some(o)
    }

    /// Brings captions' numbers and every cross-reference up to date.
    pub fn update_references(&mut self, sel: Selection, page: &dyn Fn(u32) -> Option<usize>) -> R<(Selection, Updated)> {
        let mut done = Updated::default();
        // Who has fields, in one walk.
        let (mut sequences, mut references, mut wanted) = (vec![], vec![], HashSet::new());
        let mut look = |x: &Elem, body: bool| {
            let v = fields(x);
            if v.is_empty() {
                return;
            }
            let (mut s, mut r) = (false, false);
            for c in &v {
                let i = instruction(x, c);
                if let Some((_, n, _)) = parse_reference(&i) {
                    r = true;
                    wanted.insert(n.to_lowercase());
                }
                s |= super::legends::parse_sequence(&i).is_some();
            }
            if s && body {
                sequences.push(x.id);
            }
            if r {
                references.push(x.id);
            }
        };
        for x in self.body_elems() {
            look(x, true);
        }
        for part in &self.others {
            part.tree.root.walk(&mut |x| {
                if x.is("p") && self.order.contains_key(&x.id) {
                    look(x, false);
                }
            });
        }
        if sequences.is_empty() && references.is_empty() {
            return Ok((sel, done));
        }
        let r = self.step(sel, false, |e| {
            e.renumber_captions(&sequences, &mut done.fields)?;
            let (known, above) = (e.pointed(&wanted), OnceCell::new());
            for p in references {
                let mut broken = 0;
                e.refresh_fields(p, &mut done.fields, &mut |e, i| match e.reference_value(p, i, &known, &above, page) {
                    Some(None) => {
                        broken += 1;
                        None
                    }
                    v => v.flatten(),
                })?;
                done.broken += broken;
            }
            Ok(sel)
        })?;
        let r = self.valid(r);
        Ok((r, done))
    }
    /// The references to the text of these paragraphs, up to date: those that say a page or a
    /// number of a list wait to be asked for.
    pub(super) fn follow_references(&mut self, to: &HashSet<u32>) -> R<()> {
        if to.is_empty() {
            return Ok(());
        }
        let text = |i: &str| parse_reference(i).filter(|(k, _, sw)| k == "REF" && !sw.iter().any(|s| matches!(s.as_str(), "\\p" | "\\w" | "\\r" | "\\n"))).map(|r| r.1.to_lowercase());
        let (mut references, mut wanted) = (vec![], HashSet::new());
        for root in std::iter::once(&self.tree.root).chain(self.others.iter().map(|o| &o.tree.root)) {
            root.walk(&mut |x| {
                if x.is("p") && self.order.contains_key(&x.id) {
                    let v: Vec<String> = fields(x).iter().filter_map(|c| text(&instruction(x, c))).collect();
                    if !v.is_empty() {
                        references.push(x.id);
                        wanted.extend(v);
                    }
                }
            });
        }
        let mut known = self.pointed(&wanted);
        known.retain(|_, z| to.contains(&z.p) || to.contains(&z.own));
        if known.is_empty() {
            return Ok(());
        }
        let above = OnceCell::new();
        for p in references {
            self.refresh_fields(p, &mut 0, &mut |e, i| if text(i).is_some() { e.reference_value(p, i, &known, &above, &|_| None).flatten() } else { None })?;
        }
        Ok(())
    }
    /// Puts new results in the fields of a paragraph, only if something changes.
    pub(super) fn refresh_fields(&mut self, p: u32, changed: &mut usize, value: &mut dyn FnMut(&Editor, &str) -> Option<String>) -> R<()> {
        let (pp, k, mut x) = self.place(p)?;
        let n = self.say_in_fields(&mut x, value);
        if n > 0 {
            *changed += n;
            self.set_paragraph(pp, k, x);
        }
        Ok(())
    }
    /// Puts what `value` gives in the fields of a paragraph that say something else. How many.
    pub(super) fn say_in_fields(&mut self, x: &mut Elem, value: &mut dyn FnMut(&Editor, &str) -> Option<String>) -> usize {
        // Values are worked out first: `set_results` needs the editor to create elements.
        let mut pending: Vec<(String, Option<String>)> = vec![];
        for c in fields(x) {
            let i = instruction(x, &c);
            // Asked also for one that is locked, which stays as it is: it counts for those after it.
            let v = value(self, &i).filter(|v| {
                if crate::fields::locked(c.begin.and_then(|b| x.find(b)).and_then(|b| b.attr("fldLock")).as_deref()) {
                    return false;
                }
                let mut old = String::new();
                field_text(x, &c, &mut old);
                old != *v
            });
            pending.push((i, v));
        }
        let n = pending.iter().filter(|v| v.1.is_some()).count();
        if n > 0 {
            set_results(self, x, &mut |i| {
                // In order: the same field may be there twice, and only one of them be out of date.
                let k = pending.iter().position(|v| v.0.trim() == i.trim())?;
                pending.remove(k).1
            });
        }
        n
    }
    /// A selection that exists: that one, or the start.
    pub(super) fn valid(&self, s: Selection) -> Selection {
        let fit = |x: TextPos| if self.order.contains_key(&x.p) { TextPos { p: x.p, i: x.i.min(self.len(x.p)) } } else { self.start() };
        (fit(s.0), fit(s.1))
    }
    /// Where the undo steps are now, for `merge_since`.
    pub fn step_mark(&self) -> u64 {
        self.next
    }
    /// The number of the step that would be undone now.
    pub fn last_step(&self) -> Option<u64> {
        self.done.last().map(|s| s.id)
    }
    pub(super) fn steps_since(&self, mark: u64) -> usize {
        self.done.iter().rev().take_while(|s| s.id >= mark).count()
    }
    /// Joins the steps made since the mark into one.
    pub fn merge_since(&mut self, mark: u64) {
        for _ in 1..self.steps_since(mark) {
            self.merge_undo_steps();
        }
    }
    /// Several operations as a single undo step; if one fails, none stays.
    pub fn as_one<T>(&mut self, f: impl FnOnce(&mut Editor) -> R<T>) -> R<T> {
        // What was being typed before is not part of it.
        self.close_step();
        let mark = self.step_mark();
        self.gathering += 1;
        let r = f(self);
        self.gathering -= 1;
        if r.is_ok() {
            self.merge_since(mark);
            self.forget_old_steps(MAX_WEIGHT);
        } else {
            for _ in 0..self.steps_since(mark) {
                self.undo(false);
                self.undone.pop();
            }
        }
        r
    }
    /// Updates everything worked out from the rest: caption numbers, references, citations, table formulas and
    /// the indexes there are. A single undo step.
    pub fn update_all(&mut self, sel: Selection, page: &dyn Fn(u32) -> Option<usize>) -> R<(Selection, Updated)> {
        self.as_one(|e| {
            // First what others may repeat: a heading, or a text with a bookmark.
            let (s, n) = e.update_data_fields(sel)?;
            let (mut s, mut done) = e.update_references(s, page)?;
            done.fields += n;
            let (z, n) = e.update_citations(s)?;
            s = e.valid(z);
            done.fields += n;
            done.foreign_style = e.foreign_citation_style();
            let (z, _, n) = e.work_out_formulas(s)?;
            s = e.valid(z);
            done.fields += n;
            let (z, n) = e.update_tocs(s, page)?;
            s = z;
            done.indexes += n;
            for (name, tag) in e.figure_tables() {
                s = e.insert_table_of_figures(s, &name, &tag, page)?;
                s = e.valid(s);
                done.indexes += 1;
            }
            if let Some(letters) = e.alphabetical_index_letters() {
                s = e.update_alphabetical_index(s, letters, page)?;
                s = e.valid(s);
                done.indexes += 1;
            }
            s = e.work_out_sections(s)?;
            Ok((e.valid(s), done))
        })
    }
}
/// The text a field shows now.
pub(super) fn field_text(p: &Elem, c: &Field, o: &mut String) {
    let mut result = c.simple;
    let mut depth = 0;
    p.walk(&mut |y| {
        if !c.inside.contains(&y.id) {
            return;
        }
        match y.local() {
            "fldChar" => match y.attr("fldCharType").as_deref() {
                Some("begin") => depth += 1,
                Some("separate") if depth == 1 => result = true,
                Some("end") => depth -= 1,
                _ => {}
            },
            "t" if result => o.push_str(&y.text()),
            "tab" if result => o.push('\t'),
            _ => {}
        }
    });
}

#[cfg(test)]
mod undo_tests {
    use super::super::*;

    /// What can be undone has a limit by its size, the last step is always there, and an operation of
    /// many steps fails or is undone as one however long the day has been.
    #[test]
    fn undo_is_limited_by_size() {
        let mut e = Editor::blank();
        let at = e.start();
        let mut s = e.write((at, at), &"palabra ".repeat(200), &[]).unwrap();
        for i in 0..30 {
            e.format_value((at, s.1), &[CharFormat::Size(10. + i as f32)]).unwrap();
        }
        assert!(e.done.len() > 30 && e.done[5].weight > 1600);
        let each = e.done[20].weight;
        e.forget_old_steps(each * 4);
        assert!((3..=5).contains(&e.done.len()), "{}", e.done.len());
        e.forget_old_steps(0);
        assert_eq!(e.done.len(), 1);
        let xml = e.tree.write();
        let many = |e: &mut Editor, s: &mut Selection| (0..MAX_STEPS + 20).try_for_each(|_| e.split(*s).map(|x| *s = x));
        let before = s;
        e.as_one(|e| many(e, &mut s)).unwrap();
        assert_eq!(e.done.len(), 2);
        s = before;
        e.undo(false);
        assert!(e.tree.write() == xml);
        assert!(e.as_one(|e| many(e, &mut s).and(Err::<(), _>(String::new()))).is_err());
        assert!(e.tree.write() == xml && e.done.len() == 1);
    }

    /// Typing where a comment goes over several paragraphs reads only the one that changes.
    #[test]
    fn typing_inside_a_long_comment_reads_one_paragraph() {
        let mut e = Editor::blank();
        let at = e.start();
        let mut s = e.write((at, at), "antes uno dos", &[]).unwrap();
        for t in ["tres cuatro", "cinco seis", "", "fuera"] {
            s = e.split((s.1, s.1)).unwrap();
            s = e.write(s, t, &[]).unwrap();
        }
        let ids: Vec<u32> = e.ids.clone();
        let p = |k: usize, i: u32| TextPos { p: ids[k], i };
        e.set_comment((p(0, 6), p(2, 5)), "ojo").unwrap();
        e.set_comment((p(1, 0), p(1, 4)), "dentro").unwrap();
        let with = |e: &Editor, k: usize| commented(e.paragraph(ids[k]).unwrap()).iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // Before it, inside and after it in the first and the last; in the middle; and out of it.
        for (k, i) in [(0, 2), (0, 9), (0, 0), (1, 2), (1, 8), (2, 1), (2, 8), (4, 1)] {
            let was = with(&e, k);
            e.write((p(k, i), p(k, i)), "x", &[]).unwrap();
            assert!(e.reread_alone, "{k} {i}");
            assert_eq!(with(&e, k), was);
        }
        assert_eq!([with(&e, 0).len(), with(&e, 1).len(), with(&e, 2).len(), with(&e, 4).len()], [1, 2, 1, 0]);
        // The one that is left without text, and Enter, are read with all the rest.
        e.write((p(2, 0), p(2, e.len(ids[2]))), "", &[]).unwrap();
        let s = e.split((p(1, 3), p(1, 3))).unwrap();
        e.write(s, "nueva", &[]).unwrap();
        while e.undo(false).is_some() {}
        // Its only text goes, and the comment is shown where it ends, in the next paragraph.
        let mut e = Editor::blank();
        let at = e.start();
        let s = e.write((at, at), "uno dos", &[]).unwrap();
        let first = s.1.p;
        let s = e.split((s.1, s.1)).unwrap();
        let s = e.write(s, "tres", &[]).unwrap();
        let p = |i: u32| TextPos { p: first, i };
        e.set_comment((p(4), TextPos { p: s.1.p, i: 0 }), "ojo").unwrap();
        let has = |e: &Editor| [first, s.1.p].map(|x| commented(e.paragraph(x).unwrap()).len());
        assert_eq!(has(&e), [1, 0]);
        e.write((p(4), p(7)), "", &[]).unwrap();
        assert_eq!(has(&e), [0, 1]);
        e.undo(false);
        assert_eq!(has(&e), [1, 0]);
    }

    /// With more comments open than are kept, the first letter of an empty paragraph was in none.
    #[test]
    fn an_empty_paragraph_inside_many_comments() {
        let mut e = Editor::blank();
        let at = e.start();
        let s = e.write((at, at), "uno", &[]).unwrap();
        let first = s.1.p;
        let s = e.split((s.1, s.1)).unwrap();
        let s = e.insert_table(s, 1, 2).unwrap();
        let cell = s.1;
        let mut last = cell.p;
        while let Some(p) = e.neighbor(last, 1) {
            last = p;
        }
        let at = TextPos { p: last, i: 0 };
        let s = e.write((at, at), "fin", &[]).unwrap();
        for _ in 0..25 {
            e.set_comment((TextPos { p: first, i: 0 }, s.1), "ojo").unwrap();
        }
        e.write((cell, cell), "r", &[]).unwrap();
        assert_eq!(commented(e.paragraph(cell.p).unwrap()).len(), 25);
        // And in one that is not in a table.
        let s = e.split((TextPos { p: first, i: 3 }, TextPos { p: first, i: 3 })).unwrap();
        e.write(s, "x", &[]).unwrap();
        assert_eq!(commented(e.paragraph(s.1.p).unwrap()).len(), 25);
    }

    /// With each letter, the styles are not read again until they change, nor the comments of
    /// other paragraphs.
    #[test]
    fn typing_reads_only_what_it_needs() {
        let mut e = Editor::blank();
        let at = e.start();
        let s = e.write((at, at), "una palabra", &[]).unwrap();
        e.set_comment((at, at), "ojo").unwrap();
        let s = e.split((s.1, s.1)).unwrap();
        let s = e.write(s, "ab", &[]).unwrap();
        let kept = |e: &Editor| e.apart.iter().map(|(k, x)| (k.clone(), x.1.children.as_ptr())).collect::<HashMap<_, _>>();
        let before = kept(&e);
        let styles = before.keys().find(|k| k.ends_with("styles.xml")).unwrap().clone();
        let s = e.write(s, "c", &[]).unwrap();
        assert!(kept(&e) == before);
        let (with, without) = (e.tree.root.clone(), e.place(s.1.p).unwrap().2);
        // What was read before is kept, or what is read later could take its same place in memory.
        let mut alive = vec![];
        let mut comments = |e: &mut Editor, x: &Elem| {
            let p = e.parts_apart().unwrap();
            assert!(!p.keys().any(|k| k.contains("comments")));
            alive.push(p);
            e.comments_named(x, &HashMap::new()).len()
        };
        assert_eq!((comments(&mut e, &without), comments(&mut e, &with)), (0, 1));
        let b = e.q.part(&styles).unwrap();
        e.q.set(&styles, b);
        e.write(s, "d", &[]).unwrap();
        assert!(kept(&e)[&styles] != before[&styles]);
        drop(alive);
    }
}
