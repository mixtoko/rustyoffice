//! Citations and bibliography: the sources Word keeps in a `customXml` part, the `CITATION`
//! fields and the `BIBLIOGRAPHY` that lists them.
use ooxml::light_sort::LightSort;
use super::references::instruction;
use super::*;
pub use ooxml::bibliography::{Citation, STYLES as CITATION_STYLES, Source, Style as CitationStyle};
use ooxml::bibliography as bib;

fn is_bibliography(i: &str) -> bool {
    super::contents::first_word(i, "BIBLIOGRAPHY")
}

/// Inside the text of a citation, which is written again: where what is put goes after it, as an
/// element and its place there, and the position in the text.
pub(super) fn after_citation(x: &Elem, f: &[Font], i: u32) -> Option<(Vec<usize>, usize, u32)> {
    let (c, until) = fields(x).into_iter().find_map(|c| super::references::result_span(f, &c).filter(|(a, b)| *a < i && i < *b).map(|r| (c, r.1)))?;
    bib::parse_citation(&instruction(x, &c))?;
    let mut at = x.path(if c.simple { c.begin? } else { c.end? })?;
    if let Some(run) = (1..=at.len()).find(|n| x.at_path(&at[..*n]).is_some_and(|e| e.is("r") || e.child("sdtPr").is_some_and(|p| p.child("citation").is_some()))) {
        at.truncate(run);
    }
    let (k, parent) = at.split_last()?;
    Some((parent.to_vec(), k + 1, until))
}

impl Editor {
    /// The part with the sources, if the document has one.
    fn sources_part(&mut self) -> Option<usize> {
        if let Some(i) = self.others.iter().position(|p| p.tree.root.is("Sources")) {
            return Some(i);
        }
        let mut v: Vec<String> = self.q.relationships(&self.part).into_values().filter(|r| r.kind == "customXml" && !r.external).map(|r| r.target).collect();
        v.light_sort();
        let name = v.into_iter().take(200).find(|n| self.q.xml(n).is_ok_and(|x| x.is("Sources")))?;
        self.load_part(&name)
    }
    fn new_sources_part(&mut self) -> R<usize> {
        if let Some(i) = self.sources_part() {
            return Ok(i);
        }
        self.q.refresh();
        let n = (1..).find(|n| !self.q.exists(&format!("customXml/item{n}.xml"))).unwrap_or(1);
        let (item, props) = (format!("customXml/item{n}.xml"), format!("customXml/itemProps{n}.xml"));
        let part = self.part.clone();
        ooxml::parts::add_part(&mut self.q, &part, &item, bib::sources_xml(&[], Default::default()).into_bytes(), "customXml", "application/xml").map_err(err)?;
        ooxml::parts::add_part(&mut self.q, &item, &props, bib::properties_xml().into_bytes(), "customXmlProps", bib::PROPERTIES_TYPE).map_err(err)?;
        self.load_part(&item).ok_or_else(|| "no se puede leer una parte nueva".into())
    }
    /// The sources of the document, as they are listed.
    pub fn sources(&mut self) -> Vec<Source> {
        let Some(i) = self.sources_part() else { return vec![] };
        bib::read(&self.others[i].tree.root.to_node())
    }
    pub fn citation_style(&mut self) -> CitationStyle {
        let Some(i) = self.sources_part() else { return Default::default() };
        let root = &self.others[i].tree.root;
        CitationStyle::of(root.attr("StyleName").as_deref(), root.attr("SelectedStyle").as_deref()).unwrap_or_default()
    }
    /// The name of the style of the document when it is not one written here, such as GOST. Its
    /// citations and its bibliography are left as they are.
    pub fn foreign_citation_style(&mut self) -> Option<String> {
        let i = self.sources_part()?;
        let root = &self.others[i].tree.root;
        let (name, sheet) = bib::foreign_style(root.attr("StyleName").as_deref(), root.attr("SelectedStyle").as_deref())?;
        let stem = |s: &str| s.rsplit(['\\', '/']).next().unwrap_or("").trim_end_matches(".xsl").trim_end_matches(".XSL").to_string();
        Some(if name.is_empty() { stem(&sheet) } else { name })
    }
    /// Adds a source, or changes the one with that tag.
    pub fn set_source(&mut self, sel: Selection, s: &Source) -> R<Selection> {
        let mut s = s.clone();
        s.tag = s.tag.chars().filter(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')).take(60).collect();
        if s.tag.is_empty() {
            return Err("la fuente necesita un nombre corto".into());
        }
        let k = self.new_sources_part()?;
        self.step(sel, false, |e| {
            let root = &e.others[k].tree.root;
            let (id, pre) = (root.id, root.prefix().to_string());
            let pre = if pre.is_empty() { pre } else { pre + ":" };
            let at = root.children.iter().position(|h| matches!(h, Child::E(x) if x.is("Source") && x.child("Tag").is_some_and(|t| t.text().trim() == s.tag)));
            let n = root.children.len();
            let old = at.and_then(|i| if let Child::E(x) = &root.children[i] { Some(x.clone()) } else { None });
            // The rest of what it said is in the one it had.
            if old.is_some() {
                s.more.clear();
            }
            let mut x = e.tree.from_text(&bib::to_xml(&s, &pre));
            // What we do not know about stays.
            if let Some(old) = old {
                let ours = |y: &Elem| bib::OWN_ELEMENTS.contains(&y.local()) || bib::KINDS.iter().any(|k| y.is(k.2)) || y.is("InternetSiteTitle");
                x.children.extend(old.children.into_iter().filter(|h| matches!(h, Child::E(y) if !ours(y))));
            }
            match at {
                Some(i) => e.subst(id, i, 1, vec![Child::E(x)]),
                None => e.subst(id, n, 0, vec![Child::E(x)]),
            }
            Ok(sel)
        })
    }
    pub fn delete_source(&mut self, sel: Selection, tag: &str) -> R<Selection> {
        let k = self.sources_part().ok_or("no hay fuentes")?;
        self.step(sel, false, |e| {
            let root = &e.others[k].tree.root;
            let i = root.children.iter().position(|h| matches!(h, Child::E(x) if x.is("Source") && x.child("Tag").is_some_and(|t| t.text().trim() == tag))).ok_or("esa fuente ya no está")?;
            let id = root.id;
            e.subst(id, i, 1, vec![]);
            Ok(sel)
        })
    }
    /// One of `CITATION_STYLES` for the whole document: its citations and its bibliography change with it.
    pub fn set_citation_style(&mut self, sel: Selection, style: CitationStyle) -> R<Selection> {
        let k = self.new_sources_part()?;
        self.as_one(|e| {
            let s = e.step(sel, false, |e| {
                let mut root = e.others[k].tree.root.childless();
                if root.attr("StyleName").is_some_and(|n| CitationStyle::read(&n) == Some(style)) {
                    return Ok(sel);
                }
                let (name, version, sheet) = style.word();
                for (n, v) in [("SelectedStyle", sheet), ("StyleName", name), ("Version", version)] {
                    root.set_attr(n, v);
                }
                let id = root.id;
                let c = e.apply(Subst { parent: id, i: 0, n: 0, new_ones: vec![Child::E(root)] });
                e.in_progress.extend(c);
                Ok(sel)
            })?;
            Ok(e.update_citations(s)?.0)
        })
    }
    /// Citation of some sources at the cursor, with the pages of the first one.
    pub fn insert_citation(&mut self, sel: Selection, c: &Citation) -> R<Selection> {
        if c.items.is_empty() {
            return Err("elige una fuente".into());
        }
        let instr = bib::citation_instruction(c);
        let foreign = self.foreign_citation_style().is_some();
        self.as_one(|e| {
            // Apart from the word it goes after.
            let glued = sel.0 == sel.1 && e.logical(sel.1.p).get(..sel.1.i as usize).and_then(|t| t.chars().last()).is_some_and(|c| c.is_alphanumeric() || ".,;:!?…)]»”’%".contains(c));
            let sel = if glued { e.write(sel, " ", &[])? } else { sel };
            if foreign {
                // Only this one is written; those there are keep their text.
                let (sources, order, style, lang) = e.listed(&[]);
                let t = bib::cite(c, &bib::Cited::new(&sources, &order, style, &lang));
                return e.insert_field_xml(sel, &instr, &t);
            }
            // Its text comes with the rest: the numbers of the others may move.
            let s = e.insert_field_xml(sel, &instr, "?")?;
            let before = e.len(s.1.p);
            let (s, _) = e.update_citations(s)?;
            let i = (s.1.i + e.len(s.1.p)).saturating_sub(before);
            let p = TextPos { p: s.1.p, i: i.min(e.len(s.1.p)) };
            Ok((p, p))
        })
    }
    /// The language the citations are written in: that of the text.
    fn citation_language(&self) -> String {
        let l = self.doc.sections.iter().flat_map(|s| &s.blocks).find_map(|b| match b {
            Block::Paragraph(p) => p.chunks.iter().map(|c| c.prop.lang).find(|l| *l != crate::lang::UNSPECIFIED),
            _ => None,
        });
        l.and_then(crate::lang::name).map_or_else(|| ooxml::regional::current().code.to_string(), |x| x.to_string())
    }
    /// Works out the citations and the bibliography again. How many fields changed.
    pub fn update_citations(&mut self, sel: Selection) -> R<(Selection, usize)> {
        if self.foreign_citation_style().is_some() {
            return Ok((sel, 0));
        }
        let mut cited: Vec<(u32, Vec<String>)> = vec![];
        for x in self.body_elems() {
            let tags: Vec<String> = fields(x).iter().filter_map(|c| bib::parse_citation(&instruction(x, c))).flat_map(|c| c.items.into_iter().map(|i| i.0)).collect();
            if !tags.is_empty() {
                cited.push((x.id, tags));
            }
        }
        let mut in_notes = vec![];
        for part in &self.others {
            part.tree.root.walk(&mut |x| {
                if x.is("p") && self.order.contains_key(&x.id) && fields(x).iter().any(|c| bib::parse_citation(&instruction(x, c)).is_some()) {
                    in_notes.push(x.id);
                }
            });
        }
        let list = self.find_index("Bibliographies", &is_bibliography);
        if cited.is_empty() && in_notes.is_empty() && list.is_none() {
            return Ok((sel, 0));
        }
        let (sources, order, style, lang) = self.listed(&cited);
        let mut n = 0;
        let r = self.step(sel, false, |e| {
            let all = bib::Cited::new(&sources, &order, style, &lang);
            for p in cited.iter().map(|c| c.0).chain(in_notes) {
                e.refresh_fields(p, &mut n, &mut |_, i| {
                    let c = bib::parse_citation(i)?;
                    // A citation of something unknown keeps the text it had.
                    c.items.iter().any(|x| all.find(&x.0).is_some()).then(|| bib::cite(&c, &all))
                })?;
            }
            if let Some(z) = list {
                let t = e.index_title(&z);
                let v = e.bibliography_paragraphs(&sources, &order, style, &lang);
                e.replace_index(&z, t, v);
                n += 1;
            }
            Ok(sel)
        })?;
        Ok((self.valid(r), n))
    }
    /// The sources, the tags in the order they are listed, the style and the language.
    fn listed(&mut self, cited: &[(u32, Vec<String>)]) -> (Vec<Source>, Vec<String>, CitationStyle, String) {
        let sources = self.sources();
        let style = self.citation_style();
        let mut sorted: Vec<&Source> = sources.iter().collect();
        sorted.light_sort_by_cached_key(|s| super::alpha_index::sort_key(&bib::sort_key(s, style)));
        let mut order: Vec<String> = vec![];
        if style == CitationStyle::Ieee {
            for t in cited.iter().flat_map(|c| &c.1) {
                if !order.contains(t) && sources.iter().any(|s| s.tag == *t) {
                    order.push(t.clone());
                }
            }
        }
        for s in sorted {
            if !order.contains(&s.tag) {
                order.push(s.tag.clone());
            }
        }
        (sources, order, style, self.citation_language())
    }
    fn bibliography_paragraphs(&mut self, sources: &[Source], order: &[String], style: CitationStyle, lang: &str) -> Vec<Elem> {
        let mut out = vec![];
        let all = bib::Cited::new(sources, order, style, lang);
        let mut before = None;
        for s in order.iter().filter_map(|t| all.find(t)) {
            let tab = if style == CitationStyle::Ieee { "<w:tabs><w:tab w:val=\"left\" w:pos=\"567\"/></w:tabs>" } else { "" };
            let mut p = self.xml(&format!("<w:p><w:pPr>{tab}<w:spacing w:after=\"120\"/><w:ind w:left=\"567\" w:hanging=\"567\"/></w:pPr></w:p>"));
            for (t, italic) in bib::entry(s, &all, before) {
                let rpr = italic.then(|| self.xml("<w:rPr><w:i/></w:rPr>"));
                let r = self.run(&t, rpr.as_ref());
                p.children.push(Child::E(r));
            }
            out.push(p);
            before = Some(s);
        }
        if out.is_empty() {
            let mut p = self.xml("<w:p/>");
            let r = self.run("No hay fuentes en el documento.", None);
            p.children.push(Child::E(r));
            out.push(p);
        }
        let begin = self.field_begin("BIBLIOGRAPHY");
        let k = after_ppr(&out[0]);
        out[0].children.splice(k..k, begin);
        let end = self.xml("<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>");
        if let Some(l) = out.last_mut() {
            l.children.push(Child::E(end));
        }
        out
    }
    /// Puts the bibliography before the paragraph at the cursor, or updates the one there is.
    pub fn insert_bibliography(&mut self, sel: Selection, title: &str) -> R<Selection> {
        if self.find_index("Bibliographies", &is_bibliography).is_some() {
            return Ok(self.update_citations(sel)?.0);
        }
        if sel.0 != sel.1 {
            return self.as_one(|e| {
                let s = e.index_room(sel)?;
                e.insert_bibliography(s, title)
            });
        }
        let (body, i) = self.index_place(sel)?;
        // A heading right above it is its title.
        let above = self.tree.root.find(body).and_then(|b| {
            let mut v = b.children[..i.min(b.children.len())].iter().rev().filter_map(|h| if let Child::E(x) = h { Some(x) } else { None }).peekable();
            let mut x = v.next()?;
            // One with nothing to be seen goes on from that whose end is struck out.
            while self.struck(x.id, 0) {
                let Some(y) = v.next_if(|y| resolve::mark_change(y).is_some_and(resolve::deletes)) else { break };
                x = y;
            }
            Some(x.id)
        });
        let titled = above.and_then(|p| self.paragraph(p)).is_some_and(|p| !p.text().trim().is_empty() && (p.prop.outline.is_some_and(|n| n < 9) || p.text().trim().to_lowercase() == title.trim().to_lowercase()));
        let title = if titled { "" } else { title };
        let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
        // With a style that is not written here nothing updates it later: it is written now.
        let (sources, order, style, lang) = if self.foreign_citation_style().is_some() { self.listed(&[]) } else { Default::default() };
        self.as_one(|e| {
            let s = e.step(sel, false, |e| {
                let mut v = e.title_paragraphs(&title, vec![], 28);
                // As Word does, a heading: so it is in the table of contents too.
                if let Some(h) = v.first_mut().filter(|_| !title.trim().is_empty()) {
                    if let Some(k) = e.heading_style(0) {
                        let mut p = e.e("p", &[]);
                        let pr = e.xml(&format!("<w:pPr><w:pStyle w:val=\"{}\"/></w:pPr>", ooxml::xml::escape(&k)));
                        p.children.push(Child::E(pr));
                        let r = e.run(&title, None);
                        p.children.push(Child::E(r));
                        *h = p;
                    }
                }
                v.extend(e.bibliography_paragraphs(&sources, &order, style, &lang));
                let x = e.index_control("Bibliographies", v);
                Ok(e.put_index(sel, body, i, vec![Child::E(x)]))
            })?;
            Ok(e.update_citations(s)?.0)
        })
    }
}
