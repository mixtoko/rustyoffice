//! Table of contents and tables of figures: Word's `TOC` field, with or without the content
//! control around it, built with the options chosen or with those of the one there is.
use super::references::instruction;
use ooxml::toc_entry::{self, Entries, Part};
use ooxml::word_fields::{TocMarks, toc_levels};
use super::*;
use crate::compare::resolve;
use std::rc::Rc;

/// What the entries are made of, in the control of the index (`ooxml::toc_entry`).
const ENTRY: &str = "ro:entry";
/// Where a chapter is.
struct Chapter {
    /// Its paragraphs, with the heading.
    all: Vec<u32>,
    /// Whether it has a heading.
    titled: bool,
    /// The heading of the next one.
    next: Option<u32>,
    /// The first and the last of them that are not of a table of contents.
    ends: (u32, u32),
}
/// What there is to know of the whole document to work out its tables of contents, once for all of them.
struct Known {
    /// The paragraphs that are not in a table or a box, in order: where each one is, and whether it begins a chapter.
    tops: Vec<(u32, usize, bool)>,
    /// All of them, and whether they are of those.
    all: Vec<(u32, bool)>,
    /// Those of the tables of contents and of their titles.
    of_indexes: HashSet<u32>,
    /// The styles of the document, by name, if a table lists any.
    styles: Vec<(String, String)>,
    /// What was listed, by what it was asked for.
    listed: Vec<(TocOptions, Rc<Vec<Entry>>)>,
}
/// A table of contents worked out and not written yet.
struct Plan {
    /// Which one of those there are, or where the new one goes.
    which: Option<usize>,
    place: Option<(u32, usize)>,
    o: TocOptions,
    /// The title it has.
    was: String,
    entries: Rc<Vec<Entry>>,
    chapter: Option<Chapter>,
    /// The bookmark of its chapter, or of what it lists.
    name: String,
    width: f32,
}
/// The style of the entries of each level, with its tab stops.
type LevelStyles = [Option<(String, Vec<String>)>; 9];
/// Most entries of a table.
const MAX_ENTRIES: usize = 10_000;

/// What of the document a table of contents lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Scope {
    #[default]
    All,
    /// From the heading of the first level before it to the next one.
    Chapter,
    /// What a bookmark holds.
    Bookmark(String),
}
/// How the table of contents looks and what it lists.
#[derive(Clone, Debug, PartialEq)]
pub struct TocOptions {
    pub title: String,
    /// Outline levels listed, from 1; 0 if the headings are not.
    pub levels: u8,
    /// What fills the space up to the page number: `.`, `-`, `_` or nothing.
    pub leader: Option<char>,
    /// The entries lead to their heading.
    pub links: bool,
    pub pages: bool,
    /// Styles listed besides the headings, with their level (Word's `\t`).
    pub styles: Vec<(String, u8)>,
    /// The entries listed that are marked in the text and not seen in it.
    pub marks: Option<TocMarks>,
    /// What each entry is made of, level by level.
    pub entries: Entries,
    pub scope: Scope,
}
/// A line of a table of contents or of figures.
#[derive(Clone)]
pub(super) struct Entry {
    /// From 0.
    pub level: u8,
    pub p: u32,
    pub number: String,
    pub text: String,
}
impl Default for TocOptions {
    fn default() -> Self {
        TocOptions { title: "Índice".into(), levels: 3, leader: Some('.'), links: true, pages: true, styles: vec![], marks: None, entries: Entries::default(), scope: Scope::All }
    }
}
/// Where an index is: some blocks of the body or of a content control.
pub(super) struct Found {
    pub parent: u32,
    pub i: usize,
    pub n: usize,
    /// Paragraphs of its title, right before it (only in a control).
    pub title: usize,
    /// In a content control, where a title can be told from the text around.
    pub control: bool,
}

fn is_toc(instr: &str) -> bool {
    first_word(instr, "TOC") && !instr.contains("\\c")
}
pub(super) fn first_word(instr: &str, w: &str) -> bool {
    instr.split_whitespace().next().is_some_and(|x| x.eq_ignore_ascii_case(w))
}
/// The first instruction in an element that passes a test.
pub(super) fn instruction_in(x: &Elem, is: &dyn Fn(&str) -> bool) -> Option<String> {
    let mut s = String::new();
    let mut found = None;
    x.walk(&mut |y| match y.local() {
        "fldChar" => {
            if found.is_none() && !s.is_empty() && is(&s) {
                found = Some(std::mem::take(&mut s));
            }
            s.clear();
        }
        "instrText" if s.len() < 2000 => s.push_str(&y.text()),
        _ => {}
    });
    found
}
fn visible(x: &Elem) -> bool {
    let mut on = false;
    x.walk(&mut |y| on |= matches!(y.local(), "t" | "drawing" | "pict" | "object" | "footnoteReference" | "endnoteReference" | "oMath"));
    on
}

/// An entry in pieces: the text, the tabs and the page.
fn said(parts: &[Part], number: &str, text: &str, page: &dyn Fn() -> String) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let mut now = String::new();
    let mut parts = parts.iter().peekable();
    while let Some(x) = parts.next() {
        match x {
            // Without a number, nothing of what goes with it.
            Part::Number if number.is_empty() => drop(parts.next_if(|x| matches!(x, Part::Say(_)))),
            Part::Number => {
                now += number;
                if parts.peek() == Some(&&Part::Text) {
                    now.push(' ');
                }
            }
            Part::Text => now += text,
            Part::Say(s) => now += s,
            Part::Tab | Part::Stop(_) | Part::Page => {
                if !now.is_empty() {
                    v.push(std::mem::take(&mut now));
                }
                v.push(if *x == Part::Page { page() } else { "\t".into() });
            }
        }
    }
    if !now.is_empty() || v.is_empty() {
        v.push(now);
    }
    v
}

impl TocOptions {
    /// `chapter` is the name of the bookmark around it.
    fn instruction(&self, chapter: &str) -> String {
        let mut s = if self.levels == 0 { "TOC".into() } else { format!("TOC \\o \"1-{}\"", self.levels.min(9)) };
        s += &self.entries.switches(self.pages);
        match &self.scope {
            Scope::All => {}
            Scope::Chapter => s += &format!(" \\b {chapter}"),
            Scope::Bookmark(n) => s += &format!(" \\b \"{n}\""),
        }
        if self.links {
            s += " \\h";
        }
        s += if self.levels == 0 { " \\z" } else { " \\z \\u" };
        if !self.styles.is_empty() {
            let v: Vec<String> = self.styles.iter().map(|(n, l)| format!("{},{l}", n.replace(['"', ','], ""))).collect();
            s += &format!(" \\t \"{}\"", v.join(","));
        }
        if let Some(m) = &self.marks {
            s += &m.switches();
        }
        s
    }
    fn read(instr: &str) -> TocOptions {
        let w = ooxml::word_fields::words(instr);
        let after = |k: &str| w.iter().position(|x| x.eq_ignore_ascii_case(k)).and_then(|i| w.get(i + 1)).filter(|x| !x.starts_with('\\'));
        let has = |k: &str| w.iter().any(|x| x.eq_ignore_ascii_case(k));
        let list: Vec<&str> = after("\\t").map(|s| s.split([',', ';']).map(str::trim).collect()).unwrap_or_default();
        let styles = list.chunks(2).filter_map(|c| Some((c.first()?.to_string(), c.get(1)?.parse::<u8>().ok()?.clamp(1, 9)))).take(50).collect();
        let (entries, pages) = Entries::from_word(instr);
        let scope = toc_entry::within(instr).map_or(Scope::All, |n| if n.starts_with(toc_entry::CHAPTER) { Scope::Chapter } else { Scope::Bookmark(n) });
        TocOptions { title: String::new(), levels: toc_levels(instr), leader: Some('.'), links: has("\\h"), pages, styles, marks: TocMarks::read(instr), entries, scope }
    }
}

/// The children of an element a field spans, after the first `from`: the first and how many.
fn spanned(e: &Elem, from: usize, is: &dyn Fn(&str) -> bool) -> Option<(usize, usize)> {
    let mut start = None;
    let mut depth = 0i32;
    for (i, h) in e.children.iter().enumerate().skip(from) {
        let Child::E(x) = h else { continue };
        if !x.is("p") && start.is_none() {
            continue;
        }
        // The marks of this block, with the instructions before each one.
        let mut ins = String::new();
        let mut events = vec![];
        x.walk(&mut |y| match y.local() {
            "fldChar" => events.push((y.attr("fldCharType").unwrap_or_default(), std::mem::take(&mut ins))),
            "instrText" if ins.len() < 2000 => ins.push_str(&y.text()),
            _ => {}
        });
        for (k, (kind, _)) in events.iter().enumerate() {
            match kind.as_str() {
                "begin" if start.is_some() => depth += 1,
                // The instruction comes before the next mark.
                "begin" if events.get(k + 1).is_some_and(|e| !e.1.trim().is_empty() && is(&e.1)) => {
                    start = Some(i);
                    depth = 1;
                }
                "end" if start.is_some() => {
                    depth -= 1;
                    if depth == 0 {
                        return start.map(|a| (a, i + 1 - a));
                    }
                }
                _ => {}
            }
        }
    }
    start.map(|a| (a, 1))
}
/// The index of a content control, if its field passes the test. `named` says whether the control is of one.
fn in_control(c: &Elem, named: bool, is: &dyn Fn(&str) -> bool) -> Option<Found> {
    let (i, n) = spanned(c, 0, is)?;
    let title = c.children[..i].iter().rev().take_while(|h| matches!(h, Child::E(x) if x.is("p") && !has_field(x))).count();
    // A control that is not of an index may have any other text before it.
    Some(Found { parent: c.id, i, n, title: if named { title } else { title.min(1) }, control: true })
}
fn without_field(c: &Elem) -> Found {
    let title = usize::from(c.children.len() > 1);
    Found { parent: c.id, i: title, n: c.children.len() - title, title, control: true }
}
fn has_field(x: &Elem) -> bool {
    let mut on = false;
    x.walk(&mut |y| on |= y.is("fldChar"));
    on
}

impl Editor {
    /// The index whose field passes the test, in the body or in a content control of it. One
    /// with nothing to list may have no field: then its control says which one it is.
    pub(super) fn find_index(&self, gallery: &str, is: &dyn Fn(&str) -> bool) -> Option<Found> {
        let body = self.tree.root.child("body")?;
        let mut empty = None;
        for x in body.elems().filter(|x| x.is("sdt")) {
            let Some(c) = x.child("sdtContent") else { continue };
            let g = x.child("sdtPr").and_then(|p| p.child("docPartObj")).and_then(|p| p.child("docPartGallery")).and_then(|g| g.attr("val"));
            if let Some(z) = in_control(c, g.is_some(), is) {
                return Some(z);
            }
            if empty.is_none() && !gallery.is_empty() && g.as_deref() == Some(gallery) && !has_field(c) {
                empty = Some(without_field(c));
            }
        }
        spanned(body, 0, is).map(|(i, n)| Found { parent: body.id, i, n, title: 0, control: false }).or(empty)
    }
    /// Every table of contents, in the order of the document.
    fn tocs(&self) -> Vec<Found> {
        let Some(body) = self.tree.root.child("body") else { return vec![] };
        let mut v = vec![];
        let mut from = 0;
        for (i, h) in body.children.iter().enumerate() {
            let Child::E(x) = h else { continue };
            if let Some(c) = x.child("sdtContent").filter(|_| x.is("sdt")) {
                let g = x.child("sdtPr").and_then(|p| p.child("docPartObj")).and_then(|p| p.child("docPartGallery")).and_then(|g| g.attr("val"));
                let empty = || (g.as_deref() == Some("Table of Contents") && !has_field(c)).then(|| without_field(c));
                v.extend(in_control(c, g.is_some(), &is_toc).or_else(empty));
            } else if i >= from && x.is("p") && instruction_in(x, &is_toc).is_some() {
                if let Some((i, n)) = spanned(body, i, &is_toc) {
                    from = i + n;
                    v.push(Found { parent: body.id, i, n, title: 0, control: false });
                }
            }
        }
        v
    }
    fn blocks_of(&self, z: &Found) -> &[Child] {
        self.tree.root.find(z.parent).and_then(|b| b.children.get(z.i..z.i + z.n)).unwrap_or(&[])
    }
    pub(super) fn index_blocks(&self, z: &Found) -> Vec<Elem> {
        self.blocks_of(z).iter().filter_map(|h| if let Child::E(x) = h { Some(x.clone()) } else { None }).collect()
    }
    /// Whether a section of the document ends inside of an index.
    pub(super) fn ends_section(&self, z: &Found) -> bool {
        self.blocks_of(z).iter().any(|h| matches!(h, Child::E(x) if x.child("pPr").is_some_and(|p| p.child("sectPr").is_some())))
    }
    /// The paragraphs before the field in a content control: its title.
    pub(super) fn index_title(&self, z: &Found) -> Vec<Elem> {
        let v = self.tree.root.find(z.parent).and_then(|b| b.children.get(z.i - z.title..z.i)).unwrap_or(&[]);
        v.iter().filter_map(|h| if let Child::E(x) = h { Some(x.clone()) } else { None }).collect()
    }
    /// The title in one line, to show it in the dialog.
    fn title_text(&self, z: &Found) -> String {
        self.title_in(z, &self.shown())
    }
    fn title_in(&self, z: &Found, shown: &HashMap<u32, &Paragraph>) -> String {
        self.index_title(z).iter().filter_map(|p| shown.get(&p.id)).map(|p| p.text().trim().to_string()).collect::<Vec<_>>().join(" ")
    }
    /// Puts the paragraphs of an index in the place of the old one, keeping the control around
    /// it, the section that ends there and any text that shares a paragraph with the field.
    pub(super) fn replace_index(&mut self, z: &Found, title: Vec<Elem>, mut v: Vec<Elem>) {
        let old = self.index_blocks(z);
        let mark = |h: &Child, kind: &str| {
            let mut on = false;
            if let Child::E(x) = h {
                x.walk(&mut |y| on |= y.is("fldChar") && y.attr("fldCharType").as_deref() == Some(kind));
            }
            on
        };
        // Text before the field, in its first paragraph.
        if let Some(a) = old.first() {
            let k = a.children.iter().position(|h| mark(h, "begin")).unwrap_or(0);
            let before: Vec<Child> = a.children[..k].iter().filter(|h| !matches!(h, Child::E(x) if x.is("pPr"))).cloned().collect();
            if before.iter().any(|h| matches!(h, Child::E(x) if visible(x))) {
                let mut p = a.childless();
                p.children = a.child("pPr").map(|x| Child::E(self.tree.copy(x))).into_iter().chain(before).collect();
                v.insert(0, p);
            }
        }
        if let Some(b) = old.last() {
            let k = b.children.iter().rposition(|h| mark(h, "end")).map_or(b.children.len(), |k| k + 1);
            let after: Vec<Child> = b.children[k..].to_vec();
            let sect = b.child("pPr").and_then(|r| r.child("sectPr")).cloned();
            if after.iter().any(|h| matches!(h, Child::E(x) if visible(x))) {
                let mut p = self.tree.copy(&b.childless());
                p.children = b.child("pPr").map(|x| Child::E(self.tree.copy(x))).into_iter().chain(after).collect();
                v.push(p);
            } else if let (Some(s), Some(last)) = (sect, v.last_mut()) {
                let s = self.tree.copy(&s);
                if last.child("pPr").is_none() {
                    let ppr = self.e("pPr", &[]);
                    last.children.insert(0, Child::E(ppr));
                }
                if let Some(ppr) = last.child_mut("pPr") {
                    ppr.remove("sectPr");
                    insert(ppr, s, PPR_ORDER);
                }
            }
        }
        // Bringing one up to date is not a change, but what was new still is.
        let own = !old.is_empty() && old.iter().all(|x| self.is_all_new(x));
        let (mut title, mut v) = (title, v);
        if own {
            self.mark_pasted(&mut title, false);
            self.mark_pasted(&mut v, false);
        }
        self.subst(z.parent, z.i - z.title, z.n + z.title, title.into_iter().chain(v).map(Child::E).collect());
    }
    /// The title of an index: the one there was if it says the same, or a new one.
    pub(super) fn title_paragraphs(&mut self, title: &str, old: Vec<Elem>, size: u32) -> Vec<Elem> {
        let shown = self.shown();
        let was = old.iter().filter_map(|p| shown.get(&p.id)).map(|p| p.text().trim().to_string()).collect::<Vec<_>>().join(" ");
        self.title_instead(&was, title, old, size)
    }
    fn title_instead(&mut self, was: &str, title: &str, old: Vec<Elem>, size: u32) -> Vec<Elem> {
        if was == title.trim() {
            return old;
        }
        if title.trim().is_empty() {
            return vec![];
        }
        // Another text with the look of the old one.
        if let Some(mut p) = old.into_iter().next() {
            let rpr = p.elems().find(|x| x.is("r")).and_then(|r| r.child("rPr")).cloned();
            p.children.retain(|h| matches!(h, Child::E(x) if x.is("pPr")));
            let r = self.run(title.trim(), rpr.as_ref());
            p.children.push(Child::E(r));
            return vec![p];
        }
        let mut t = self.xml("<w:p><w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"120\"/></w:pPr></w:p>");
        let mut r = self.xml(&format!("<w:r><w:rPr><w:b/><w:sz w:val=\"{size}\"/></w:rPr></w:r>"));
        r.children.extend(self.content(title.trim()));
        t.children.push(Child::E(r));
        vec![t]
    }
    /// The styles named «toc 1»… (Word) or «Contents 1»… (LibreOffice) of the document.
    /// With them, the tab stops they already have.
    pub(super) fn toc_styles(&mut self) -> LevelStyles {
        let n = self.part_of("styles").and_then(|p| self.q.xml(&p).ok()).unwrap_or_default();
        self.q.refresh();
        std::array::from_fn(|i| {
            let names = [format!("toc {}", i + 1), format!("contents {}", i + 1), ["índice", &(i + 1).to_string()].join(" ")];
            let named = |s: &ooxml::xml::Node| s.child("name").and_then(|x| x.attr("val")).is_some_and(|v| names.iter().any(|n| v.eq_ignore_ascii_case(n)));
            let s = n.all_items("style").find(|s| s.attr("type") == Some("paragraph") && named(s))?;
            let tabs = s.child("pPr").and_then(|p| p.child("tabs")).into_iter().flat_map(|t| t.all_items("tab"));
            // Word takes 64 of them at most; each entry of the index will carry what is taken here.
            let tabs = tabs.filter(|t| t.attr("val") != Some("clear")).filter_map(|t| t.attr("pos").map(String::from)).take(64).collect();
            Some((s.attr("styleId")?.to_string(), tabs))
        })
    }
    /// The paragraphs of a table of contents or of figures: what `o` says of each entry.
    pub(super) fn index_paragraphs(&mut self, instr: &str, entries: &[Entry], o: &TocOptions, empty: &str, width: f32, styles: &LevelStyles, page: &dyn Fn(u32) -> Option<usize>) -> Vec<Elem> {
        let pos = ((width * 20.) as i32).to_string();
        let leader = match o.leader {
            Some('.') => " w:leader=\"dot\"",
            Some('-') => " w:leader=\"hyphen\"",
            Some('_') => " w:leader=\"underscore\"",
            _ => "",
        };
        let edge = format!("<w:tab w:val=\"right\"{leader} w:pos=\"{pos}\"/>");
        let mut out: Vec<Elem> = vec![];
        for Entry { level, p, number, text } in entries.iter().take(MAX_ENTRIES) {
            let parts = o.entries.of(*level as usize, o.pages);
            let mut stops: Vec<u16> = parts.iter().filter_map(|x| if let Part::Stop(n) = x { Some(*n) } else { None }).collect();
            stops.sort();
            stops.dedup();
            let mut tabs: String = stops.iter().map(|n| format!("<w:tab w:val=\"left\" w:pos=\"{n}\"/>")).collect();
            if parts.contains(&Part::Tab) {
                tabs += &edge;
            }
            // Each target carries its bookmark so the entry leads to it.
            let mark = self.toc_bookmark(*p);
            let look = match &styles[(*level).min(8) as usize] {
                Some((id, theirs)) => {
                    // One of the style before the edge of the text, as LibreOffice has them, would catch the page number.
                    let kept = |x: &&String| **x == pos || stops.iter().any(|n| n.to_string() == **x);
                    let clear: String = theirs.iter().filter(|x| !tabs.is_empty() && !kept(x)).map(|x| format!("<w:tab w:val=\"clear\" w:pos=\"{}\"/>", ooxml::tree::escape(x))).collect();
                    if !tabs.is_empty() {
                        tabs = format!("<w:tabs>{clear}{tabs}</w:tabs>");
                    }
                    format!("<w:pStyle w:val=\"{}\"/>{tabs}", ooxml::tree::escape(id))
                }
                None => format!("{}<w:spacing w:after=\"60\"/><w:ind w:left=\"{}\"/>", if tabs.is_empty() { String::new() } else { format!("<w:tabs>{tabs}</w:tabs>") }, *level as u32 * 220),
            };
            let mut para = self.xml(&format!("<w:p><w:pPr>{look}</w:pPr></w:p>"));
            let mut v = vec![];
            for s in said(&parts, number, text, &|| page(*p).map_or("?".into(), |n| self.page_label(n))) {
                v.push(Child::E(self.run(&s, None)));
            }
            if o.links {
                let mut h = self.e("hyperlink", &[("anchor", &mark), ("history", "1")]);
                h.children = v;
                para.children.push(Child::E(h));
            } else {
                para.children.extend(v);
            }
            out.push(para);
        }
        if out.is_empty() {
            let mut p = self.xml("<w:p/>");
            let r = self.run(empty, None);
            p.children.push(Child::E(r));
            out.push(p);
        }
        let begin = self.field_begin(instr);
        let k = after_ppr(&out[0]);
        out[0].children.splice(k..k, begin);
        let end = self.xml("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
        if let Some(last) = out.last_mut() {
            last.children.push(Child::E(end));
        }
        out
    }
    /// An index in its content control, as Word leaves it.
    pub(super) fn index_control(&mut self, gallery: &str, v: Vec<Elem>) -> Elem {
        let mut sdt = self.xml(&format!("<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val=\"{gallery}\"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent/></w:sdt>"));
        if let Some(c) = sdt.child_mut("sdtContent") {
            c.children = v.into_iter().map(Child::E).collect();
        }
        sdt
    }
    /// Width of the text where an index is, or where it is going to be.
    fn index_width(&self, now: Option<&Found>, sel: Selection) -> f32 {
        let first = now.and_then(|z| self.tree.root.find(z.parent)?.children.get(z.i)).and_then(|h| if let Child::E(x) = h { Some(x.id) } else { None });
        self.text_width(first.unwrap_or(sel.1.p))
    }
    /// Where a new index goes: before the paragraph at the cursor, and before its drop cap.
    pub(super) fn index_place(&self, sel: Selection) -> R<(u32, usize)> {
        let body = self.tree.root.child("body").map(|b| b.id).ok_or("el documento no tiene cuerpo")?;
        let (parent, i, _) = self.place(self.cap_and_rest(sel.1.p, true).map_or(sel.1.p, |c| c.0))?;
        if parent != body {
            return Err("el índice va fuera de tablas y cuadros".into());
        }
        Ok((body, i))
    }

    /// A new index takes the place of what is selected; in the middle of a paragraph, it goes between
    /// its two halves. Nothing changes where there cannot be one.
    pub(super) fn index_room(&mut self, sel: Selection) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        self.index_place((a, a))?;
        self.index_place((b, b))?;
        if a == b {
            return Ok(sel);
        }
        let rest = self.len(b.p) - b.i;
        let (from, to) = (self.order.get(&a.p).copied().unwrap_or(0), self.order.get(&b.p).copied().unwrap_or(0));
        let chosen: Vec<u32> = self.ids.get(from..=to).unwrap_or_default().to_vec();
        let s = self.delete((a, b))?;
        if !self.doc.track_changes {
            return if s.1.i > 0 { self.split(s) } else { Ok(s) };
        }
        if s.1.i == 0 && !self.goes_on_from_above(s.1)? {
            return Ok(s);
        }
        // What is struck out stays above the index: the end of a field, of a comment or of a bookmark
        // that is there goes on being where it was, and not after the index.
        let p = chosen.into_iter().rev().find(|p| self.order.contains_key(p)).unwrap_or(s.1.p);
        let at = TextPos { p, i: self.len(p).saturating_sub(rest) };
        self.split_into((at, at), false)
    }
    /// A paragraph is seen as one with those before it, whose ends are struck out, and there is text in them.
    fn goes_on_from_above(&self, s: TextPos) -> R<bool> {
        let (body, i) = self.index_place((s, s))?;
        let Some(all) = self.tree.root.find(body).map(|b| &b.children) else { return Ok(false) };
        let joined = all[..i].iter().rev().map_while(|h| match h {
            Child::E(x) if x.is("p") && resolve::mark_change(x).is_some_and(resolve::deletes) => Some(x.id),
            _ => None,
        });
        Ok(joined.into_iter().any(|p| runs(&self.fonts(p)).any(|(_, x)| !x.deleted && x.len > 0)))
    }
    /// Puts a new index at its place. An empty paragraph at the cursor was there for it: the index
    /// takes its place, unless there is no other paragraph after it to go on writing.
    pub(super) fn put_index(&mut self, sel: Selection, body: u32, i: usize, v: Vec<Child>) -> Selection {
        let Some(all) = self.tree.root.find(body).map(|b| &b.children) else { return sel };
        let block = |k: usize| all.get(k).and_then(|h| if let Child::E(x) = h { x.is("p").then_some(x) } else { None });
        // Paragraphs whose end is struck out are one with the next one.
        let goes_on = |k: &usize| self.doc.track_changes && block(*k).is_some_and(|x| resolve::mark_change(x).is_some_and(resolve::deletes));
        let (mut a, mut b) = (i, i);
        while a.checked_sub(1).filter(goes_on).is_some() {
            a -= 1;
        }
        while goes_on(&b) && block(b + 1).is_some() {
            b += 1;
        }
        // Without anything to be seen. A comment or a bookmark all in them goes with its text.
        let tracks = self.doc.track_changes;
        let count = |n: &str| (a..=b).filter_map(block).flat_map(|x| x.elems()).filter(|y| y.is(n)).count();
        let whole = tracks && count("bookmarkStart") == count("bookmarkEnd") && count("commentRangeStart") == count("commentRangeEnd");
        let empty = |x: &Elem| x.children.iter().all(|h| {
            let Child::E(y) = h else { return true };
            match y.local() {
                "pPr" => y.child("sectPr").is_none(),
                "proofErr" => true,
                "moveFromRangeStart" | "moveFromRangeEnd" => tracks,
                "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" => whole,
                _ if resolve::is_wrapper(y) => tracks && (resolve::deletes(y) || y.elems().all(resolve::deletes)),
                _ => whole && resolve::is_sign(y),
            }
        });
        let next = block(b + 1).filter(|_| (a..=b).all(|k| block(k).is_some_and(empty))).map(|x| x.id);
        let (i, n) = (a, if next.is_some() { b + 1 - a } else { 0 });
        if self.doc.track_changes {
            let v = v.into_iter().filter_map(|h| if let Child::E(x) = h { Some(x) } else { None }).collect();
            self.put_struck(body, i, n, v);
        } else {
            self.subst(body, i, n, v);
        }
        next.map_or(sel, |p| (TextPos { p, i: 0 }, TextPos { p, i: 0 }))
    }

    // ---------- Table of contents ----------

    /// The paragraph styles of the document that a table of contents may list: the name that the file
    /// gives them and the one shown.
    pub fn styles_to_list(&mut self) -> Vec<(String, String)> {
        let shown: Vec<_> = self.style_names().into_iter().filter(|s| s.listed && !s.id.starts_with('+')).collect();
        let n = self.part_of("styles").and_then(|p| self.q.xml(&p).ok()).unwrap_or_default();
        self.q.refresh();
        let named: HashMap<&str, &str> = n.all_items("style").filter_map(|s| Some((s.attr("styleId")?, s.child("name")?.attr("val")?))).collect();
        // Those are the names that the field cannot say.
        shown.into_iter().filter_map(|s| Some((named.get(&*s.id)?.to_string(), s.name))).filter(|s| !s.0.contains(['"', ',', ';'])).collect()
    }

    /// Headings of the body for the table of contents: paragraph, level (from 0) and text.
    pub fn titles(&self) -> Vec<(u32, u8, String)> {
        self.toc_entries(3, &HashMap::new(), None).into_iter().map(|x| (x.p, x.level, if x.number.is_empty() { x.text } else { format!("{} {}", x.number, x.text) })).collect()
    }
    fn toc_entries(&self, levels: u8, styles: &HashMap<String, u8>, marks: Option<&TocMarks>) -> Vec<Entry> {
        let mut v = vec![];
        for p in self.doc.sections.iter().flat_map(|s| &s.blocks) {
            let Block::Paragraph(p) = p else { continue };
            let Some(n) = styles.get(&p.prop.style).map(|l| l.saturating_sub(1)).or(p.prop.outline.filter(|n| *n < levels)) else { continue };
            let t: String = seen(p, &self.doc.field_data).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
            if t.is_empty() || p.id == 0 {
                continue;
            }
            // With its number, as Word lists it.
            let mark = p.mark.as_ref().map(|m| m.text.trim()).filter(|_| super::references::item_number(p).is_some());
            v.push(Entry { level: n, p: p.id, number: mark.unwrap_or("").into(), text: t });
        }
        let Some(marks) = marks else { return v };
        // Those of a paragraph go after it, if it is a heading.
        let mut headings = v.into_iter().peekable();
        let mut v = vec![];
        for p in &self.ids {
            v.extend(headings.next_if(|h| h.p == *p));
            if v.len() >= MAX_ENTRIES || !self.in_body(*p) {
                continue;
            }
            let Ok((_, _, x)) = self.place(*p) else { continue };
            let found = super::alpha_index::fields_of(&x, &ooxml::word_fields::parse_tc).into_iter();
            v.extend(found.filter(|(_, l, name)| marks.lists(*l, name.as_deref())).map(|(t, l, _)| Entry { level: l - 1, p: *p, number: String::new(), text: t }));
        }
        v.extend(headings);
        v
    }
    pub fn has_toc(&self) -> bool {
        self.toc_count() > 0
    }
    pub fn toc_count(&self) -> usize {
        self.tocs().len()
    }
    /// What tells each one from the others until it is brought up to date.
    pub fn toc_marks(&self) -> Vec<u32> {
        self.tocs().iter().filter_map(|z| if let Some(Child::E(x)) = self.blocks_of(z).first() { Some(x.id) } else { None }).collect()
    }
    /// The one the cursor is in, from 0.
    pub fn toc_at(&self, p: u32) -> Option<usize> {
        self.tocs().iter().position(|z| self.paragraphs_of(z).contains(&p))
    }
    /// The paragraphs of an index and of its title.
    fn paragraphs_of(&self, z: &Found) -> HashSet<u32> {
        let mut v = HashSet::new();
        for h in self.tree.root.find(z.parent).and_then(|b| b.children.get(z.i - z.title..z.i + z.n)).unwrap_or(&[]) {
            if let Child::E(x) = h {
                x.walk(&mut |y| if y.is("p") { v.extend([y.id]) });
            }
        }
        v
    }
    /// The options of the first table of contents there is.
    pub fn toc_options(&self) -> Option<TocOptions> {
        self.toc_options_of(0)
    }
    /// The options of a table of contents, from 0.
    pub fn toc_options_of(&self, k: usize) -> Option<TocOptions> {
        Some(self.options_in(&self.tocs().into_iter().nth(k)?, &self.shown()))
    }
    fn options_in(&self, z: &Found, shown: &HashMap<u32, &Paragraph>) -> TocOptions {
        let blocks = self.blocks_of(z);
        let instr = blocks.iter().find_map(|h| if let Child::E(x) = h { instruction_in(x, &is_toc) } else { None });
        let mut o = instr.map_or_else(Default::default, |i| TocOptions::read(&i));
        o.title = self.title_in(z, shown);
        if let Some(e) = self.control_of(z).and_then(|x| x.child("sdtPr")?.child("docPartObj")?.plain_attr(ENTRY)).and_then(|s| Entries::read_code(&s)) {
            o.pages = e.pages(o.pages);
            o.entries = e;
        }
        // The leader is that of the first entry with a page number.
        let mut leader = None;
        for h in blocks {
            let Child::E(x) = h else { continue };
            x.walk(&mut |y| {
                if leader.is_none() && y.is("p") {
                    leader = shown.get(&y.id).filter(|p| p.text().contains('\t')).and_then(|p| p.prop.tabs.last()).filter(|t| t.kind == Align::Right).map(|t| t.leader);
                }
            });
        }
        if let Some(l) = leader {
            o.leader = l.map(|c| if matches!(c, '.' | '-' | '_') { c } else { '.' });
        }
        o
    }
    /// The content control an index is in.
    fn control_of(&self, z: &Found) -> Option<&Elem> {
        let body = self.tree.root.child("body")?;
        body.elems().find(|x| x.is("sdt") && x.child("sdtContent").is_some_and(|c| c.id == z.parent))
    }
    /// Puts the table of contents before the paragraph at the cursor, or brings up to date the first
    /// one there is, with its options.
    pub fn insert_toc(&mut self, sel: Selection, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        let o = self.toc_options().unwrap_or_default();
        self.put_toc(sel, &o, page)
    }
    /// The same with these options.
    pub fn put_toc(&mut self, sel: Selection, o: &TocOptions, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        self.put_toc_of(sel, self.has_toc().then_some(0), o, page)
    }
    /// Another table of contents at the cursor, or that of number `which` with these options. The title
    /// of one that is loose in the text is not touched.
    pub fn put_toc_of(&mut self, sel: Selection, which: Option<usize>, o: &TocOptions, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        if which.is_none() && sel.0 != sel.1 {
            return self.as_one(|e| {
                let s = e.index_room(sel)?;
                e.put_toc_of(s, None, o, page)
            });
        }
        let current = match which {
            Some(k) => Some(self.tocs().into_iter().nth(k).ok_or("ese índice ya no está")?),
            None => None,
        };
        let was = current.as_ref().map(|z| self.title_text(z)).unwrap_or_default();
        let mut known = self.known(std::slice::from_ref(o));
        let plan = self.plan_toc(sel, which.zip(current.as_ref()), o.clone(), was, &mut known)?;
        self.write_tocs(sel, vec![plan], page)
    }
    /// Brings all the tables of contents up to date, reading the document once. How many there are.
    pub(super) fn update_tocs(&mut self, sel: Selection, page: &dyn Fn(u32) -> Option<usize>) -> R<(Selection, usize)> {
        let tocs = self.tocs();
        if tocs.is_empty() {
            return Ok((sel, 0));
        }
        let shown = self.shown();
        let all: Vec<TocOptions> = tocs.iter().map(|z| self.options_in(z, &shown)).collect();
        let mut known = self.known(&all);
        let plans = tocs.iter().zip(all).enumerate().map(|(k, (z, o))| {
            let was = o.title.clone();
            self.plan_toc(sel, Some((k, z)), o, was, &mut known)
        });
        let plans = plans.collect::<R<Vec<_>>>()?;
        Ok((self.write_tocs(sel, plans, page)?, tocs.len()))
    }
    fn known(&mut self, wanted: &[TocOptions]) -> Known {
        let mut named = vec![];
        if wanted.iter().any(|o| !o.styles.is_empty()) {
            let n = self.part_of("styles").and_then(|p| self.q.xml(&p).ok()).unwrap_or_default();
            self.q.refresh();
            named.extend(n.all_items("style").filter_map(|s| Some((s.child("name")?.attr("val")?.to_string(), s.attr("styleId")?.to_string()))));
        }
        // Only those that list a part of it need to know where everything is.
        if wanted.iter().all(|o| o.scope == Scope::All) {
            return Known { tops: vec![], all: vec![], of_indexes: HashSet::new(), styles: named, listed: vec![] };
        }
        let top = |b: &Block| if let Block::Paragraph(p) = b { Some((p.id, *self.order.get(&p.id)?, p.prop.outline == Some(0) && !p.text().trim().is_empty())) } else { None };
        let tops: Vec<_> = self.doc.sections.iter().flat_map(|s| &s.blocks).filter_map(top).filter(|p| p.0 != 0).collect();
        let on: HashSet<u32> = tops.iter().map(|p| p.0).collect();
        let of_indexes = self.tocs().iter().flat_map(|z| self.paragraphs_of(z)).collect();
        Known { all: self.ids.iter().map(|p| (*p, on.contains(p))).collect(), tops, of_indexes, styles: named, listed: vec![] }
    }
    /// What a table of contents is going to say: one there is, or a new one at the cursor.
    fn plan_toc(&self, sel: Selection, current: Option<(usize, &Found)>, o: TocOptions, was: String, known: &mut Known) -> R<Plan> {
        let mut entries = self.entries_for(&o, known);
        let (which, current) = current.unzip();
        let mut place = if current.is_none() { Some(self.index_place(sel)?) } else { None };
        let (mut name, mut chapter) = (String::new(), None);
        if o.scope != Scope::All {
            let own = current.map(|z| self.paragraphs_of(z)).unwrap_or_default();
            let at = own.iter().copied().min_by_key(|p| self.order.get(p)).unwrap_or(sel.1.p);
            let held: HashSet<u32> = match &o.scope {
                Scope::Bookmark(n) => self.held_by(n),
                _ => {
                    let c = self.chapter(at, &own, known);
                    if let Some((_, i)) = &mut place {
                        let c = c.as_ref().filter(|c| c.titled).ok_or("pon el cursor en un capítulo, debajo de un título de primer nivel")?;
                        // From the heading itself, it goes under it.
                        *i += usize::from(c.all[0] == sel.1.p);
                    }
                    let held = c.iter().flat_map(|c| c.all.iter().copied()).collect();
                    chapter = c;
                    held
                }
            };
            if !held.is_empty() {
                let mut on = HashSet::new();
                // What is in the tables of it too.
                let mut inside = false;
                for (p, top) in known.all.iter().filter(|p| !own.contains(&p.0)) {
                    inside = held.contains(p) || !top && inside;
                    if inside {
                        on.insert(*p);
                    }
                }
                entries = Rc::new(entries.iter().filter(|x| on.contains(&x.p)).cloned().collect());
            }
            let old = current.and_then(|z| self.blocks_of(z).iter().find_map(|h| if let Child::E(x) = h { instruction_in(x, &is_toc) } else { None }));
            name = old.and_then(|i| toc_entry::within(&i)).filter(|n| n.starts_with(toc_entry::CHAPTER)).unwrap_or_default();
        }
        Ok(Plan { which, place, was, entries, chapter, name, width: self.index_width(current, sel), o })
    }
    /// The entries of the whole document for some options.
    fn entries_for(&self, o: &TocOptions, known: &mut Known) -> Rc<Vec<Entry>> {
        if let Some(x) = known.listed.iter().find(|x| x.0.levels == o.levels && x.0.styles == o.styles && x.0.marks == o.marks) {
            return x.1.clone();
        }
        // The names of the styles listed, by their identifier.
        let styles = known.styles.iter().filter_map(|(name, id)| Some((id.clone(), o.styles.iter().find(|x| x.0.eq_ignore_ascii_case(name))?.1))).collect();
        let v = Rc::new(self.toc_entries(o.levels.min(9), &styles, o.marks.as_ref()));
        // Nearly always they are one or two kinds: a file with hundreds does not hold all their lists at once.
        if known.listed.len() >= 8 {
            known.listed.remove(0);
        }
        known.listed.push((o.clone(), v.clone()));
        v
    }
    /// Writes them in one step.
    fn write_tocs(&mut self, sel: Selection, mut plans: Vec<Plan>, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        let empty = "No hay títulos: usa los estilos Título 1, 2 o 3.";
        let r = self.step(sel, false, |e| {
            e.mark_chapters(&mut plans);
            // A bookmark that goes may have been a block of its own before one of them.
            let mut tocs: Vec<Option<Found>> = e.tocs().into_iter().map(Some).collect();
            let styles = e.toc_styles();
            let mut sel = sel;
            // From the last one, what goes before stays where it is.
            for Plan { which, place, o, was, entries, name, width, .. } in plans.into_iter().rev() {
                let title: String = o.title.chars().filter(|c| !c.is_control()).take(200).collect();
                let said = if o.entries.in_word(o.pages) { None } else { Some(o.entries.code()) };
                let current = match which {
                    Some(k) => Some(tocs.get_mut(k).and_then(Option::take).ok_or("ese índice ya no está")?),
                    None => None,
                };
                let v = e.index_paragraphs(&o.instruction(&name), &entries, &o, empty, width, &styles, page);
                match (current, place) {
                    (Some(z), _) if !z.control => {
                        e.replace_index(&z, vec![], v);
                        if let Some(s) = said {
                            e.wrap_index(&z, &s)?;
                        }
                    }
                    (Some(z), _) => {
                        let old = e.index_title(&z);
                        let t = e.title_instead(&was, &title, old, 32);
                        e.say_entries(&z, said.as_deref());
                        e.replace_index(&z, t, v);
                    }
                    (None, Some((body, i))) => {
                        let mut t = e.title_paragraphs(&title, vec![], 32);
                        t.extend(v);
                        let mut x = e.index_control("Table of Contents", t);
                        if let (Some(s), Some(d)) = (said, x.child_mut("sdtPr").and_then(|p| p.child_mut("docPartObj"))) {
                            d.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                            d.set_attr(ENTRY, &s);
                        }
                        // Something to go on writing in, if there is nothing after it.
                        let last = e.tree.root.find(body).is_some_and(|b| !b.children[i.min(b.children.len())..].iter().any(|h| matches!(h, Child::E(x) if !x.is("sectPr"))));
                        if last {
                            let p = e.xml("<w:p/>");
                            e.subst(body, i, 0, vec![Child::E(p)]);
                        }
                        sel = e.put_index(sel, body, i, vec![Child::E(x)]);
                    }
                    _ => {}
                }
            }
            Ok(sel)
        });
        r.map(|s| self.valid(s))
    }

    // ---------- The chapter of a table of contents ----------

    /// The chapter a paragraph is in, without those of `own`. Before the first heading of the first
    /// level it is the whole document, as in LibreOffice.
    fn chapter(&self, at: u32, own: &HashSet<u32>, known: &Known) -> Option<Chapter> {
        let at = self.order.get(&at).copied().unwrap_or(0);
        let mut all = vec![];
        let (mut titled, mut next) = (false, None);
        for (p, place, heading) in known.tops.iter().filter(|p| !own.contains(&p.0)) {
            if *heading {
                if *place <= at {
                    all.clear();
                    titled = true;
                } else if titled {
                    next = Some(*p);
                    break;
                }
            }
            all.push(*p);
        }
        // Its bookmark does not begin nor end in a table of contents, that is written again.
        let kept = |p: &&u32| !known.of_indexes.contains(p);
        let ends = (*all.iter().find(kept)?, *all.iter().rfind(kept)?);
        Some(Chapter { all, titled, next, ends })
    }
    /// The bookmarks of the chapters, around what each one has now. One without a name gets a new one,
    /// and so does one whose name is that of another chapter.
    fn mark_chapters(&mut self, plans: &mut [Plan]) {
        let names: HashSet<&str> = plans.iter().filter(|p| p.chapter.is_some() && !p.name.is_empty()).map(|p| &*p.name).collect();
        if !names.is_empty() {
            let mut gone = HashSet::new();
            self.tree.root.walk(&mut |x| if x.is("bookmarkStart") && x.attr("name").is_some_and(|n| names.contains(&*n)) { gone.extend(x.attr("id")) });
            if !gone.is_empty() {
                self.drop_bookmarks(&gone);
            }
        }
        let mut done: HashMap<String, u32> = HashMap::new();
        // The bookmark does not change the text: it can also go in a protected section.
        let before = std::mem::replace(&mut self.on_sections, true);
        for plan in plans {
            let Some(c) = &plan.chapter else { continue };
            match done.get(&plan.name) {
                Some(first) if *first == c.ends.0 => continue,
                Some(_) => plan.name.clear(),
                None => {}
            }
            let id = self.annotation_id();
            if plan.name.is_empty() {
                plan.name = format!("{}{id}", toc_entry::CHAPTER);
            }
            done.insert(plan.name.clone(), c.ends.0);
            let begin = self.e("bookmarkStart", &[("id", &id), ("name", &plan.name)]);
            let end = self.e("bookmarkEnd", &[("id", &id)]);
            if let Ok((pp, i, mut x)) = self.place(c.next.unwrap_or(c.ends.1)) {
                let k = if c.next.is_some() { after_ppr(&x) } else { x.children.len() };
                x.children.insert(k, Child::E(end));
                self.set_paragraph(pp, i, x);
            }
            if let Ok((pp, i, mut x)) = self.place(c.ends.0) {
                let k = after_ppr(&x);
                x.children.insert(k, Child::E(begin));
                self.set_paragraph(pp, i, x);
            }
        }
        self.on_sections = before;
    }
    /// The paragraphs that a bookmark holds; the last one, only if there is something of it before the end.
    fn held_by(&self, name: &str) -> HashSet<u32> {
        let mut v = HashSet::new();
        let mut id: Option<String> = None;
        let mut over = false;
        let Some(body) = self.tree.root.child("body") else { return v };
        let mut last = None;
        body.walk(&mut |x| match x.local() {
            _ if over => {}
            "p" => {
                last = Some(x.id);
                if id.is_some() {
                    v.insert(x.id);
                }
            }
            "bookmarkStart" if id.is_none() && x.attr("name").is_some_and(|n| n.eq_ignore_ascii_case(name)) => {
                id = x.attr("id");
                v.extend(last.filter(|p| self.tree.root.find(*p).is_some_and(|p| p.find(x.id).is_some())));
            }
            "bookmarkEnd" if id.is_some() && x.attr("id") == id => {
                over = true;
                let empty = |p: &Elem| p.elems().take_while(|y| y.id != x.id).all(|y| matches!(y.local(), "pPr" | "bookmarkStart" | "bookmarkEnd")) && p.elems().any(|y| y.id == x.id);
                if let Some(p) = last.filter(|p| v.len() > 1 && self.tree.root.find(*p).is_some_and(empty)) {
                    v.remove(&p);
                }
            }
            _ => {}
        });
        v
    }
    /// The control of an index says what its entries are made of, when its field cannot.
    fn say_entries(&mut self, z: &Found, said: Option<&str>) {
        let Some(pr) = self.control_of(z).and_then(|x| x.child("sdtPr")).cloned() else { return };
        let mut new = pr.clone();
        if new.child("docPartObj").is_none() {
            if said.is_none() {
                return;
            }
            let d = self.xml("<w:docPartObj><w:docPartGallery w:val=\"Table of Contents\"/><w:docPartUnique/></w:docPartObj>");
            new.children.push(Child::E(d));
        }
        let Some(d) = new.child_mut("docPartObj") else { return };
        match said {
            Some(s) => {
                d.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
                d.set_attr(ENTRY, s);
            }
            None => d.remove_attr(ENTRY),
        }
        if new != pr {
            self.change_elem(pr.id, Some(new));
        }
    }
    /// One that is loose in the text goes in a control of its own, which can say it.
    fn wrap_index(&mut self, z: &Found, said: &str) -> R<()> {
        let body = self.tree.root.find(z.parent).ok_or("ese índice ya no está")?;
        let (i, n) = spanned(body, z.i, &is_toc).ok_or("ese índice ya no está")?;
        let v = body.children[i..i + n].to_vec();
        let whole = |h: &Child, first: bool| {
            let Child::E(x) = h else { return true };
            let of = |y: &Elem| { let mut on = false; y.walk(&mut |y| on |= y.is("fldChar")); on };
            let marks: Vec<&Child> = x.children.iter().filter(|h| !matches!(h, Child::E(y) if y.is("pPr") || y.is("bookmarkStart") || y.is("bookmarkEnd"))).collect();
            let edge = if first { marks.first() } else { marks.last() };
            matches!(edge, Some(Child::E(y)) if of(y))
        };
        let section = v.iter().any(|h| matches!(h, Child::E(x) if x.child("pPr").is_some_and(|p| p.child("sectPr").is_some())));
        if section || !v.first().is_some_and(|h| whole(h, true)) || !v.last().is_some_and(|h| whole(h, false)) {
            return Err("el índice comparte párrafo con otro texto: sepáralo antes de cambiar lo que lleva cada entrada".into());
        }
        let v = v.into_iter().filter_map(|h| if let Child::E(x) = h { Some(x) } else { None }).collect();
        let mut x = self.index_control("Table of Contents", v);
        if let Some(d) = x.child_mut("sdtPr").and_then(|p| p.child_mut("docPartObj")) {
            d.set_attr("xmlns:ro", ooxml::chart::ODF_URI);
            d.set_attr(ENTRY, said);
        }
        self.subst(z.parent, i, n, vec![Child::E(x)]);
        Ok(())
    }

    // ---------- Tables of figures ----------

    pub(super) fn current_table_of_figures(&self, name: &str) -> Option<Found> {
        self.find_index("", &|i| figures_of(i).is_some_and(|n| n == name))
    }
    /// The tables of figures there are: the name of their sequence and their title.
    pub(super) fn figure_tables(&self) -> Vec<(String, String)> {
        let mut names: Vec<String> = vec![];
        if let Some(body) = self.tree.root.child("body") {
            for x in body.elems() {
                if let Some(n) = instruction_in(x, &|i| figures_of(i).is_some()).and_then(|i| figures_of(&i)).filter(|n| !names.contains(n)) {
                    names.push(n);
                }
            }
        }
        names.into_iter().filter_map(|n| Some((n.clone(), self.title_text(&self.current_table_of_figures(&n)?)))).collect()
    }
    /// Puts the table of figures for a caption label before the cursor, or updates it.
    /// `page` gives the page of a paragraph.
    pub fn insert_table_of_figures(&mut self, sel: Selection, tag: &str, title: &str, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        let name = sequence_name(tag);
        if sel.0 != sel.1 && self.current_table_of_figures(&name).is_none() {
            return self.as_one(|e| {
                let s = e.index_room(sel)?;
                e.insert_table_of_figures(s, tag, title, page)
            });
        }
        let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
        let shown = self.shown();
        let entries: Vec<Entry> = self
            .body_elems()
            .into_iter()
            .filter(|x| fields(x).iter().any(|c| super::legends::is_sequence(&instruction(x, c), &name)))
            .filter_map(|x| Some(Entry { level: 0, p: x.id, number: String::new(), text: seen(shown.get(&x.id)?, &self.doc.field_data) }))
            .collect();
        let current = self.current_table_of_figures(&name);
        let place = if current.is_none() { Some(self.index_place(sel)?) } else { None };
        let instr = format!("TOC \\h \\z \\c \"{name}\"");
        let o = TocOptions::default();
        let width = self.index_width(current.as_ref(), sel);
        let r = self.step(sel, false, |e| {
            let old = current.as_ref().map(|z| e.index_title(z)).unwrap_or_default();
            let styles = e.toc_styles();
            let v = e.index_paragraphs(&instr, &entries, &o, "No hay leyendas de este tipo.", width, &styles, page);
            let mut sel = sel;
            match (current, place) {
                (Some(z), _) => {
                    let t = if z.control { e.title_paragraphs(&title, old, 28) } else { vec![] };
                    e.replace_index(&z, t, v);
                }
                (None, Some((body, i))) => {
                    let mut t = e.title_paragraphs(&title, vec![], 28);
                    t.extend(v);
                    let x = e.index_control("Table of Figures", t);
                    sel = e.put_index(sel, body, i, vec![Child::E(x)]);
                }
                _ => {}
            }
            Ok(sel)
        });
        r.map(|s| self.valid(s))
    }
}
/// The text of a paragraph without what is struck out, which an index does not list, and with what the
/// fields that say something of the document show.
fn seen(p: &Paragraph, d: &crate::fields::FieldData) -> String {
    let gone = |c: &Run| c.prop.change.as_ref().is_some_and(|r| r.kind == RevisionKind::Deleted);
    if !p.chunks.iter().any(|c| gone(c) || matches!(c.content, RunContent::Field(_))) {
        return p.text();
    }
    let chunks = p.chunks.iter().filter(|c| !gone(c)).map(|c| match &c.content {
        RunContent::Field(f) => Run { content: RunContent::Text(f.value(d, &crate::lang::name(c.prop.lang).unwrap_or_default()).into()), ..c.clone() },
        _ => c.clone(),
    });
    Paragraph { chunks: chunks.collect(), ..p.clone() }.text()
}
/// The sequence a `TOC \c "name"` lists.
fn figures_of(instr: &str) -> Option<String> {
    if !first_word(instr, "TOC") {
        return None;
    }
    let w = ooxml::word_fields::words(instr);
    let i = w.iter().position(|x| x.eq_ignore_ascii_case("\\c"))?;
    w.get(i + 1).cloned()
}
