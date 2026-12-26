//! Table of contents and tables of figures: Word's `TOC` field, with or without the content
//! control around it, built with the options chosen or with those of the one there is.
use super::references::instruction;
use ooxml::word_fields::{TocMarks, toc_levels};
use super::*;
use crate::compare::resolve;

/// Most entries of a table.
const MAX_ENTRIES: usize = 10_000;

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
}
impl Default for TocOptions {
    fn default() -> Self {
        TocOptions { title: "Índice".into(), levels: 3, leader: Some('.'), links: true, pages: true, styles: vec![], marks: None }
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

impl TocOptions {
    fn instruction(&self) -> String {
        let mut s = if self.levels == 0 { "TOC".into() } else { format!("TOC \\o \"1-{}\"", self.levels.min(9)) };
        if !self.pages {
            s += " \\n";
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
        // `\n` alone leaves out all the page numbers.
        let pages = !has("\\n") || after("\\n").is_some();
        TocOptions { title: String::new(), levels: toc_levels(instr), leader: Some('.'), links: has("\\h"), pages, styles, marks: TocMarks::read(instr) }
    }
}

/// The children of an element a field spans: the first and how many.
fn spanned(e: &Elem, is: &dyn Fn(&str) -> bool) -> Option<(usize, usize)> {
    let mut start = None;
    let mut depth = 0i32;
    for (i, h) in e.children.iter().enumerate() {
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
            if let Some((i, n)) = spanned(c, is) {
                let title = c.children[..i].iter().rev().take_while(|h| matches!(h, Child::E(x) if x.is("p") && !has_field(x))).count();
                // A control that is not of an index may have any other text before it.
                let title = if g.is_some() { title } else { title.min(1) };
                return Some(Found { parent: c.id, i, n, title, control: true });
            }
            if empty.is_none() && !gallery.is_empty() && g.as_deref() == Some(gallery) && !has_field(c) {
                let title = usize::from(c.children.len() > 1);
                empty = Some(Found { parent: c.id, i: title, n: c.children.len() - title, title, control: true });
            }
        }
        spanned(body, is).map(|(i, n)| Found { parent: body.id, i, n, title: 0, control: false }).or(empty)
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
        let shown = self.shown();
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
        let same = old.iter().filter_map(|p| shown.get(&p.id)).map(|p| p.text().trim().to_string()).collect::<Vec<_>>().join(" ") == title.trim();
        if same {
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
    fn toc_styles(&mut self) -> [Option<(String, Vec<String>)>; 9] {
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
    /// The paragraphs of a table of contents or of figures: level (from 0), paragraph and text.
    pub(super) fn index_paragraphs(&mut self, instr: &str, entries: &[(u8, u32, String)], o: &TocOptions, empty: &str, width: f32, page: &dyn Fn(u32) -> Option<usize>) -> Vec<Elem> {
        let pos = ((width * 20.) as i32).to_string();
        let styles = self.toc_styles();
        let leader = match o.leader {
            Some('.') => " w:leader=\"dot\"",
            Some('-') => " w:leader=\"hyphen\"",
            Some('_') => " w:leader=\"underscore\"",
            _ => "",
        };
        let tabs = if o.pages { format!("<w:tabs><w:tab w:val=\"right\"{leader} w:pos=\"{pos}\"/></w:tabs>") } else { String::new() };
        let mut out: Vec<Elem> = vec![];
        for (level, p, text) in entries.iter().take(MAX_ENTRIES) {
            // Each target carries its bookmark so the entry leads to it.
            let mark = self.toc_bookmark(*p);
            let look = match &styles[(*level).min(8) as usize] {
                Some((id, theirs)) => {
                    // One of the style before the edge of the text, as LibreOffice has them, would catch the page number.
                    let clear: String = theirs.iter().filter(|x| **x != pos).map(|x| format!("<w:tab w:val=\"clear\" w:pos=\"{}\"/>", ooxml::tree::escape(x))).collect();
                    format!("<w:pStyle w:val=\"{}\"/>{}", ooxml::tree::escape(id), tabs.replacen("<w:tabs>", &format!("<w:tabs>{clear}"), 1))
                }
                None => format!("{tabs}<w:spacing w:after=\"60\"/><w:ind w:left=\"{}\"/>", *level as u32 * 220),
            };
            let mut para = self.xml(&format!("<w:p><w:pPr>{look}</w:pPr></w:p>"));
            let mut v = vec![Child::E(self.run(text, None))];
            if o.pages {
                v.push(Child::E(self.run("\t", None)));
                v.push(Child::E(self.run(&page(*p).map_or("?".into(), |n| self.page_label(n)), None)));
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
    /// Where a new index goes: before the paragraph at the cursor.
    pub(super) fn index_place(&self, sel: Selection) -> R<(u32, usize)> {
        let body = self.tree.root.child("body").map(|b| b.id).ok_or("el documento no tiene cuerpo")?;
        let (parent, i, _) = self.place(sel.1.p)?;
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
        self.toc_entries(3, &HashMap::new(), None).into_iter().map(|(l, p, t)| (p, l, t)).collect()
    }
    fn toc_entries(&self, levels: u8, styles: &HashMap<String, u8>, marks: Option<&TocMarks>) -> Vec<(u8, u32, String)> {
        let mut v = vec![];
        for p in self.doc.sections.iter().flat_map(|s| &s.blocks) {
            let Block::Paragraph(p) = p else { continue };
            let Some(n) = styles.get(&p.prop.style).map(|l| l.saturating_sub(1)).or(p.prop.outline.filter(|n| *n < levels)) else { continue };
            let t: String = seen(p).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect();
            if t.is_empty() || p.id == 0 {
                continue;
            }
            // With its number, as Word lists it.
            let mark = p.mark.as_ref().map(|m| m.text.trim()).filter(|_| super::references::item_number(p).is_some());
            v.push((n, p.id, mark.map_or(t.clone(), |m| format!("{m} {t}"))));
        }
        let Some(marks) = marks else { return v };
        // Those of a paragraph go after it, if it is a heading.
        let mut headings = v.into_iter().peekable();
        let mut v = vec![];
        for p in &self.ids {
            v.extend(headings.next_if(|h| h.1 == *p));
            if v.len() >= MAX_ENTRIES || !self.in_body(*p) {
                continue;
            }
            let Ok((_, _, x)) = self.place(*p) else { continue };
            let found = super::alpha_index::fields_of(&x, &ooxml::word_fields::parse_tc).into_iter();
            v.extend(found.filter(|(_, l, name)| marks.lists(*l, name.as_deref())).map(|(t, l, _)| (l - 1, *p, t)));
        }
        v.extend(headings);
        v
    }
    fn current_toc(&self) -> Option<Found> {
        self.find_index("Table of Contents", &is_toc)
    }
    pub fn has_toc(&self) -> bool {
        self.current_toc().is_some()
    }
    /// The options of the table of contents there is.
    pub fn toc_options(&self) -> Option<TocOptions> {
        let z = self.current_toc()?;
        let blocks = self.blocks_of(&z);
        let instr = blocks.iter().find_map(|h| if let Child::E(x) = h { instruction_in(x, &is_toc) } else { None });
        let mut o = instr.map_or_else(Default::default, |i| TocOptions::read(&i));
        o.title = self.title_text(&z);
        // The leader is that of the first entry with a page number.
        let shown = self.shown();
        let mut leader = None;
        for h in blocks {
            let Child::E(x) = h else { continue };
            x.walk(&mut |y| {
                if leader.is_none() && y.is("p") {
                    leader = shown.get(&y.id).filter(|p| p.text().contains('\t')).and_then(|p| p.prop.tabs.last()).map(|t| t.leader);
                }
            });
        }
        if let Some(l) = leader {
            o.leader = l.map(|c| if matches!(c, '.' | '-' | '_') { c } else { '.' });
        }
        Some(o)
    }
    /// Puts the table of contents before the paragraph at the cursor, or brings up to date the
    /// one there is, with its options.
    pub fn insert_toc(&mut self, sel: Selection, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        let o = self.toc_options().unwrap_or_default();
        self.put_toc(sel, &o, page)
    }
    /// The same with these options. The title of one that is loose in the text is not touched.
    pub fn put_toc(&mut self, sel: Selection, o: &TocOptions, page: &dyn Fn(u32) -> Option<usize>) -> R<Selection> {
        if self.current_toc().is_none() && sel.0 != sel.1 {
            return self.as_one(|e| {
                let s = e.index_room(sel)?;
                e.put_toc(s, o, page)
            });
        }
        let o = o.clone();
        // The names of the styles listed, by their identifier.
        let mut styles = HashMap::new();
        if !o.styles.is_empty() {
            let n = self.part_of("styles").and_then(|p| self.q.xml(&p).ok()).unwrap_or_default();
            self.q.refresh();
            for s in n.all_items("style") {
                let (Some(id), Some(name)) = (s.attr("styleId"), s.child("name").and_then(|x| x.attr("val"))) else { continue };
                if let Some(x) = o.styles.iter().find(|x| x.0.eq_ignore_ascii_case(name)) {
                    styles.insert(id.to_string(), x.1);
                }
            }
        }
        let entries = self.toc_entries(o.levels.min(9), &styles, o.marks.as_ref());
        let title: String = o.title.chars().filter(|c| !c.is_control()).take(200).collect();
        let instr = o.instruction();
        let empty = "No hay títulos: usa los estilos Título 1, 2 o 3.";
        let current = self.current_toc();
        let place = if current.is_none() { Some(self.index_place(sel)?) } else { None };
        let width = self.index_width(current.as_ref(), sel);
        let r = self.step(sel, false, |e| {
            let old = current.as_ref().map(|z| e.index_title(z)).unwrap_or_default();
            let v = e.index_paragraphs(&instr, &entries, &o, empty, width, page);
            let mut sel = sel;
            match (current, place) {
                (Some(z), _) if !z.control => e.replace_index(&z, vec![], v),
                (Some(z), _) => {
                    let t = e.title_paragraphs(&title, old, 32);
                    e.replace_index(&z, t, v);
                }
                (None, Some((body, i))) => {
                    let mut t = e.title_paragraphs(&title, vec![], 32);
                    t.extend(v);
                    let x = e.index_control("Table of Contents", t);
                    sel = e.put_index(sel, body, i, vec![Child::E(x)]);
                }
                _ => {}
            }
            Ok(sel)
        });
        r.map(|s| self.valid(s))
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
        let entries: Vec<(u8, u32, String)> = self
            .body_elems()
            .into_iter()
            .filter(|x| fields(x).iter().any(|c| super::legends::is_sequence(&instruction(x, c), &name)))
            .filter_map(|x| Some((0, x.id, seen(shown.get(&x.id)?))))
            .collect();
        let current = self.current_table_of_figures(&name);
        let place = if current.is_none() { Some(self.index_place(sel)?) } else { None };
        let instr = format!("TOC \\h \\z \\c \"{name}\"");
        let o = TocOptions::default();
        let width = self.index_width(current.as_ref(), sel);
        let r = self.step(sel, false, |e| {
            let old = current.as_ref().map(|z| e.index_title(z)).unwrap_or_default();
            let v = e.index_paragraphs(&instr, &entries, &o, "No hay leyendas de este tipo.", width, page);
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
/// The text of a paragraph without what is struck out, which an index does not list.
fn seen(p: &Paragraph) -> String {
    let gone = |c: &&Run| c.prop.change.as_ref().is_some_and(|r| r.kind == RevisionKind::Deleted);
    if !p.chunks.iter().any(|c| gone(&c)) {
        return p.text();
    }
    Paragraph { chunks: p.chunks.iter().filter(|c| !gone(c)).cloned().collect(), ..p.clone() }.text()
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
