//! Page sections that go with the text that is copied. In a DOCX a section is said in its last
//! paragraph: one goes whole when what is copied begins where it does and takes the mark of that
//! paragraph. Where it is pasted, what is before and after stays in the section it was in.
use super::links::R_NS;
use super::page_setup::SECTPR_ORDER;
use super::sections::{ends_section, goes_on};
use super::*;

/// The sections that a copy takes whole: the paragraph that ends each one, and what it says with all
/// its headers, also those it had from the ones before.
pub(crate) type Taken = Vec<(u32, Elem)>;

/// Which header or footer it is: its element and its kind of page.
type Kind = (String, String);
/// The headers and footers that a section has, by relationship.
type Heads = Vec<(Kind, String)>;

fn heads(s: &Elem) -> impl Iterator<Item = (Kind, String)> + '_ {
    let refs = s.elems().filter(|r| r.is("headerReference") || r.is("footerReference"));
    refs.filter_map(|r| Some(((r.local().to_string(), r.attr("type").unwrap_or_else(|| "default".into())), r.attr("id")?)))
}
fn has(v: &Heads, k: &Kind) -> Option<String> {
    v.iter().find(|h| h.0 == *k).map(|h| h.1.clone())
}
/// What a section says goes over what it takes from the one before.
fn over(v: &mut Heads, s: &Elem) {
    for (k, id) in heads(s) {
        match v.iter_mut().find(|h| h.0 == k) {
            Some(h) => h.1 = id,
            None => v.push((k, id)),
        }
    }
}
/// The section that a child of the body ends.
fn section_in(h: &Child) -> Option<&Elem> {
    match h {
        Child::E(x) if x.is("sectPr") => Some(x),
        Child::E(x) if x.is("p") => x.child("pPr")?.child("sectPr"),
        _ => None,
    }
}
fn heads_until(v: &[Child]) -> Heads {
    let mut all = vec![];
    v.iter().filter_map(section_in).for_each(|s| over(&mut all, s));
    all
}
/// The last thing with text, or that can have it.
fn last_block(v: &[Child]) -> Option<(usize, &Elem)> {
    v.iter().enumerate().rev().find_map(|(i, h)| match h {
        Child::E(x) if matches!(x.local(), "p" | "tbl" | "sdt") => Some((i, x)),
        _ => None,
    })
}
fn same_paper(a: &Elem, b: &Elem) -> bool {
    let of = |s: &Elem| s.child("pgSz").map(|z| (z.attr("w"), z.attr("h")));
    of(a) == of(b)
}

impl Editor {
    /// The body, and which of its children a paragraph is in.
    fn in_which(&self, p: u32) -> Option<(&Elem, usize)> {
        let c = self.tree.root.path(p)?;
        let body = self.tree.root.at_path(c.get(..1)?).filter(|b| b.is("body"))?;
        Some((body, *c.get(1)?))
    }
    /// Whether a place is the very start of a section.
    pub(super) fn begins_section(&self, a: TextPos) -> bool {
        let Some((body, i)) = self.in_which(a.p).filter(|_| a.i == 0) else { return false };
        let first = matches!(&body.children[i], Child::E(x) if x.id == a.p || !x.is("p") && self.last_or_first(x, false) == Some(a.p));
        first && last_block(&body.children[..i]).is_none_or(|x| ends_section(x.1))
    }
    /// The sections that go whole in what is copied. With tracked changes, none: the end of one that is
    /// struck out is still there.
    pub(super) fn sections_taken(&self, sel: Selection, clip: &Clip) -> Taken {
        let (a, b) = self.normalized(sel);
        if self.doc.sections.len() < 2 || self.doc.has_changes || self.doc.track_changes || clip.0.len() < 2 || clip.1 != self.part || !self.begins_section(a) {
            return vec![];
        }
        let (Some((body, i)), Some((_, j))) = (self.in_which(a.p), self.in_which(b.p)) else { return vec![] };
        let mut said = heads_until(&body.children[..i]);
        let mut v = vec![];
        for h in &body.children[i..j.max(i)] {
            let (Child::E(p), Some(s)) = (h, section_in(h)) else { continue };
            over(&mut said, s);
            if clip.0.iter().any(|e| e.id == p.id) {
                let mut s = s.clone();
                self.say_heads(&mut s, &said);
                v.push((p.id, s));
            }
        }
        v
    }
    /// Its headers are these, and no others.
    fn say_heads(&self, s: &mut Elem, v: &Heads) {
        s.children.retain(|h| !matches!(h, Child::E(y) if y.is("headerReference") || y.is("footerReference")));
        for ((name, kind), id) in v.iter().rev() {
            let mut r = Elem::new(0, &if self.pre.is_empty() { name.clone() } else { format!("{}:{name}", self.pre) });
            r.set_attr("xmlns:r", R_NS);
            r.set_attr(&if self.pre.is_empty() { "type".into() } else { format!("{}:type", self.pre) }, kind);
            r.set_attr("r:id", id);
            s.children.insert(0, Child::E(r));
        }
    }
    /// Whether the sections of a copy can go where it is pasted: only straight in the text of the same document.
    pub(super) fn takes_sections(&mut self, sel: Selection, c: &Clip) -> bool {
        if c.3.is_empty() || c.1 != self.part || self.doc.has_changes || self.doc.track_changes || self.guard.is_some() {
            return false;
        }
        let Some(body) = self.tree.root.child("body") else { return false };
        let straight = |p: u32| body.children.iter().any(|h| matches!(h, Child::E(x) if x.is("p") && x.id == p));
        if !straight(sel.0.p) || !straight(sel.1.p) || !body.children.iter().any(|h| matches!(h, Child::E(x) if x.is("sectPr"))) {
            return false;
        }
        let rels = self.q.relationships(&self.part);
        c.3.iter().flat_map(|s| heads(&s.1)).all(|((name, _), id)| rels.get(&id).is_some_and(|r| !r.external && name.starts_with(r.kind.as_str())))
    }
    /// Makes a section say the headers that it does not get from the one before, `before`, which are
    /// from then on those that the next one gets. One that has none gets an empty one if it would
    /// show that of another.
    fn head_as(&mut self, s: &mut Elem, own: &Heads, before: &mut Heads, blank: &mut HashMap<String, String>) -> R<()> {
        let mut now: Heads = own.iter().filter(|(k, id)| has(before, k).as_ref() != Some(id)).cloned().collect();
        for (k, id) in before.iter().filter(|h| has(own, &h.0).is_none()) {
            if blank.values().any(|b| b == id) {
                continue;
            }
            let rel = match blank.get(&k.0) {
                Some(r) => r.clone(),
                None => {
                    let r = self.empty_story(k.0 == "footerReference")?;
                    blank.insert(k.0.clone(), r.clone());
                    r
                }
            };
            now.push((k.clone(), rel));
        }
        self.say_heads(s, &now);
        *s = self.tree.copy(s);
        for (k, id) in now {
            before.retain(|h| h.0 != k);
            before.push((k, id));
        }
        Ok(())
    }
    /// A paragraph ends this section.
    fn ending(&mut self, p: &mut Elem, s: Elem) {
        if p.child("pPr").is_none() {
            let q = self.e("pPr", &[]);
            p.children.insert(0, Child::E(q));
        }
        if let Some(q) = p.child_mut("pPr") {
            q.remove("sectPr");
            insert(q, s, PPR_ORDER);
        }
    }
    /// Puts what was copied, `v`, with its sections, `taken`, at a place of a paragraph of the text.
    /// `bare`: it begins with a table, after a paragraph that was not in the text.
    pub(super) fn paste_with_sections(&mut self, at: TextPos, mut v: Vec<Elem>, taken: Taken, bare: bool) -> R<Selection> {
        let f = self.fonts(at.p);
        let (body, i, x) = self.place(at.p)?;
        let children = &self.tree.root.find(body).ok_or("el documento no tiene cuerpo")?.children;
        // The section it is pasted in, and where it is said.
        let (k, own) = children.iter().enumerate().skip(i).find_map(|(k, h)| Some((k, section_in(h)?.clone()))).ok_or("sección no válida")?;
        let mut before = heads_until(&children[..i]);
        let mut own_heads = before.clone();
        over(&mut own_heads, &own);
        let previous = last_block(&children[..i]).map(|(n, e)| (n, e.clone()));
        let begins = self.begins_section(at);
        let mut blank = HashMap::new();
        let mut first_part = None;
        if !begins {
            let mut s = own.clone();
            self.head_as(&mut s, &own_heads, &mut before, &mut blank)?;
            first_part = Some(s);
        }
        let mut new_ones: Vec<Child> = vec![];
        // What was before the cursor ends its section there, and what follows is a paragraph apart.
        let mut end = x;
        if at.i > 0 {
            let mut x = end;
            end = self.split_at_pos(&mut x, &f, at.i);
            if let Some(s) = first_part.take() {
                self.ending(&mut x, s);
            }
            self.touched.insert(x.id);
            new_ones.push(Child::E(x));
        }
        let mut last = v.pop().ok_or("no hay nada que pegar")?;
        if bare {
            v.remove(0);
        }
        let mut tail = None;
        for (id, mut s) in taken {
            let theirs: Heads = heads(&s).collect();
            self.head_as(&mut s, &theirs, &mut before, &mut blank)?;
            tail = Some((s.child("type").and_then(|t| t.attr("val")).as_deref() == Some("continuous"), same_paper(&s, &own)));
            let p = v.iter_mut().find(|p| p.id == id).ok_or("sección no válida")?;
            self.ending(p, s);
        }
        new_ones.extend(v.into_iter().map(Child::E));

        // The rest of the section goes on after them.
        let mut rest = own;
        if !begins {
            goes_on(&mut rest);
            rest.remove("type");
            let t = self.e("type", &[("val", if tail == Some((true, true)) { "continuous" } else { "nextPage" })]);
            insert(&mut rest, t, SECTPR_ORDER);
        }
        self.head_as(&mut rest, &own_heads, &mut before, &mut blank)?;
        let remaining = len(&f) - at.i;
        if resolve::is_empty(&last) {
            last = end;
        } else {
            let joins = len(&f) > 0;
            self.join_at(&mut last, &mut end, joins, !joins);
        }
        if k == i {
            self.ending(&mut last, rest);
        } else {
            let mut h = self.tree.root.find(body).and_then(|b| match b.children.get(k) { Some(Child::E(h)) => Some(h.clone()), _ => None }).ok_or("sección no válida")?;
            if h.is("sectPr") {
                h = rest;
            } else {
                self.ending(&mut h, rest);
            }
            self.subst(body, k, 1, vec![Child::E(h)]);
        }
        let mark = last.id;
        self.touched.insert(mark);
        new_ones.push(Child::E(last));
        self.subst(body, i, 1, new_ones);
        if let (Some(s), Some((n, p))) = (first_part, previous) {
            self.close_section(body, n, p, s);
        }
        self.pending.all = true;
        self.reread()?;
        let s = TextPos { p: mark, i: self.len(mark) - remaining };
        Ok((s, s))
    }
}
