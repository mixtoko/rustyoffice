//! Named sections: put around some paragraphs, renamed, protected, hidden and taken away. A
//! section cut in parts by a change of page is several elements with the same name.
use super::*;
use ooxml::named_section::{clean_name, hide_text};

const INSIDE: &str = "el texto está en una sección protegida";
const AROUND: &str = "ahí hay una sección oculta o protegida: muéstrala o desprotégela antes";

/// The same elements, without the sections around some of them. What is hidden is left out.
pub(super) fn without_sections(e: Elem) -> Vec<Elem> {
    match NamedSection::of(&e) {
        Some(s) if s.hidden => vec![],
        Some(_) => {
            let content = e.children.into_iter().find_map(|h| if let Child::E(x) = h { x.is("sdtContent").then_some(x) } else { None });
            content.into_iter().flat_map(|c| c.children).filter_map(|h| if let Child::E(x) = h { Some(x) } else { None }).flat_map(without_sections).collect()
        }
        None => vec![e],
    }
}
fn written(e: &Elem) -> String {
    let mut o = String::new();
    e.write(&mut o);
    o
}
/// What can hold a section.
fn holds_blocks(e: &Elem) -> bool {
    matches!(e.local(), "body" | "tc" | "txbxContent" | "hdr" | "ftr" | "footnote" | "endnote")
}
fn ends_page_section(e: &Elem) -> bool {
    e.child("pPr").is_some_and(|q| q.child("sectPr").is_some())
}

impl Editor {
    /// Refuses a change inside a protected section, or one that takes away a protected or a
    /// hidden one with what it holds.
    pub(super) fn guard_sections(&mut self, parent: u32, i: usize, n: usize, new: &[Child]) {
        let guarded = |s: &NamedSection| s.hidden || s.protected;
        if self.refused.is_some() || self.on_sections || !self.doc.named_sections.iter().any(|s| guarded(&s.section)) {
            return;
        }
        let root = self.root(parent);
        let Some(path) = root.path(parent) else { return };
        let mut at = root;
        let mut inside = false;
        for k in path {
            let Some(Child::E(x)) = at.children.get(k) else { return };
            at = x;
            inside |= NamedSection::of(at).is_some_and(|s| s.protected);
        }
        let mut lost = false;
        for h in at.children.iter().skip(i).take(n) {
            let Child::E(x) = h else { continue };
            x.walk(&mut |x| {
                let Some(s) = NamedSection::of(x).filter(guarded) else { return };
                let kept = new.iter().find_map(|h| if let Child::E(e) = h { e.find(x.id) } else { None });
                lost |= kept.is_none_or(|k| s.protected && written(k) != written(x));
            });
        }
        self.refused = if inside {
            Some(INSIDE)
        } else if lost {
            Some(AROUND)
        } else {
            None
        };
    }
    /// The paragraphs inside protected sections.
    pub(super) fn protected_paragraphs(&self) -> HashSet<u32> {
        let mut v = HashSet::new();
        for s in self.doc.named_sections.iter().filter(|s| s.section.protected) {
            if let Some(x) = self.root(s.id).find(s.id) {
                x.walk(&mut |x| {
                    if x.is("p") {
                        v.insert(x.id);
                    }
                });
            }
        }
        v
    }

    /// The sections there are, in order.
    pub fn named_sections(&self) -> Vec<NamedSection> {
        let mut v: Vec<NamedSection> = vec![];
        for s in &self.doc.named_sections {
            if !v.iter().any(|x| x.name == s.section.name) {
                v.push(s.section.clone());
            }
        }
        v
    }
    /// The innermost section a paragraph is in.
    pub fn named_section_at(&self, p: u32) -> Option<NamedSection> {
        if self.doc.named_sections.is_empty() {
            return None;
        }
        let root = self.root(p);
        let c = root.path(p)?;
        (0..c.len()).rev().find_map(|n| NamedSection::of(root.at_path(&c[..n])?))
    }
    /// A name nobody has yet: the one given with a number after it.
    pub fn free_section_name(&self, base: &str) -> String {
        (1..).map(|n| format!("{base}{n}")).find(|n| !self.doc.named_sections.iter().any(|s| s.section.name == *n)).unwrap_or_default()
    }
    fn checked_name(&self, name: &str, before: Option<&str>) -> R<String> {
        let name = clean_name(name);
        if name.is_empty() {
            return Err("la sección necesita un nombre".into());
        }
        if before != Some(&*name) && self.doc.named_sections.iter().any(|s| s.section.name == name) {
            return Err("ya hay una sección con ese nombre".into());
        }
        Ok(name)
    }
    /// A step that changes the sections themselves.
    fn section_step(&mut self, sel: Selection, f: impl FnOnce(&mut Self) -> R<Selection>) -> R<Selection> {
        self.on_sections = true;
        let r = self.step(sel, false, f);
        self.on_sections = false;
        r
    }
    /// New elements made without the tree get their identifiers.
    fn number_new(&mut self, e: &mut Elem) {
        let tree = &mut self.tree;
        e.walk_mut(&mut |x| {
            if x.id == 0 {
                x.id = tree.new_id();
            }
        });
    }
    fn section_properties(&mut self, s: &NamedSection) -> Elem {
        let mut max = 0;
        self.tree.root.walk(&mut |x| {
            if x.is("sdtPr") {
                max = max.max(x.child("id").and_then(|i| i.attr("val")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0));
            }
        });
        let id = u32::try_from(max + 1).unwrap_or(1).min(i32::MAX as u32);
        self.xml(&s.properties(id))
    }

    /// Puts the selected paragraphs (whole tables too) in a section.
    pub fn insert_named_section(&mut self, sel: Selection, s: &NamedSection) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        let s = NamedSection { name: self.checked_name(&s.name, None)?, ..s.clone() };
        self.section_step(sel, |e| {
            let root = e.root(a.p);
            let (ca, cb) = (root.path(a.p).ok_or("no se encuentra el párrafo")?, root.path(b.p).ok_or("la selección no está en un solo texto")?);
            // The closest place that holds both ends, not counting the control of an index.
            let common = ca.iter().zip(&cb).take_while(|(x, y)| x == y).count().min(ca.len() - 1).min(cb.len() - 1);
            let fits = |k: &usize| {
                let x = root.at_path(&ca[..*k]);
                x.is_some_and(holds_blocks) || x.is_some_and(|x| x.is("sdtContent")) && *k > 0 && root.at_path(&ca[..*k - 1]).is_some_and(|x| NamedSection::of(x).is_some())
            };
            let k = (0..=common).rev().find(fits).ok_or("aquí no se puede poner una sección")?;
            let place = root.at_path(&ca[..k]).ok_or("aquí no se puede poner una sección")?;
            let (i, j) = (ca[k], cb[k]);
            let (id, own) = (place.id, !place.is("sdtContent"));
            let mut new: Vec<Child> = place.children[i..=j].to_vec();
            let elems = || place.children[i..=j].iter().filter_map(|h| if let Child::E(x) = h { Some(x) } else { None });
            // Only the last one may end a page section, and then that end stays out.
            if place.children[i..j].iter().any(|h| matches!(h, Child::E(x) if ends_page_section(x))) {
                return Err("la selección pasa de una sección a otra".into());
            }
            let mut depth = 0i32;
            let mut cut = false;
            for x in elems() {
                x.walk(&mut |x| {
                    if x.is("fldChar") {
                        match x.attr("fldCharType").as_deref() {
                            Some("begin") => depth += 1,
                            Some("end") => depth -= 1,
                            _ => {}
                        }
                        cut |= depth < 0;
                    }
                });
            }
            if cut || depth != 0 {
                return Err("la selección corta un índice o un campo: cógelo entero".into());
            }
            // There is always somewhere to go on writing after it.
            let last = !place.children[j + 1..].iter().any(|h| matches!(h, Child::E(x) if !x.is("sectPr") && !x.local().starts_with("bookmark")));
            let mut after = None;
            if let Some(Child::E(x)) = new.last_mut() {
                if let Some(q) = x.child_mut("pPr").filter(|q| q.child("sectPr").is_some()) {
                    let sect = q.child("sectPr").cloned();
                    q.remove("sectPr");
                    let (mut p, mut q) = (e.e("p", &[]), e.e("pPr", &[]));
                    q.children.extend(sect.map(Child::E));
                    p.children.push(Child::E(q));
                    after = Some(p);
                }
            }
            if after.is_none() && last && own {
                after = Some(e.e("p", &[]));
            }
            if s.hidden {
                new.iter_mut().for_each(|h| if let Child::E(x) = h { hide_text(x, true) });
            }
            let mut sdt = e.e("sdt", &[]);
            let mut content = e.e("sdtContent", &[]);
            content.children = new;
            let p = e.section_properties(&s);
            sdt.children = vec![Child::E(p), Child::E(content)];
            e.number_new(&mut sdt);
            let mut v = vec![Child::E(sdt)];
            v.extend(after.map(Child::E));
            e.pending.all = true;
            e.subst(id, i, j - i + 1, v);
            e.near(sel.1, None)
        })
    }

    /// Renames, protects, hides or shows a section, all its parts at once.
    pub fn change_named_section(&mut self, sel: Selection, name: &str, s: &NamedSection) -> R<Selection> {
        let s = NamedSection { name: self.checked_name(&s.name, Some(name))?, ..s.clone() };
        let parts: Vec<(u32, NamedSection)> = self.doc.named_sections.iter().filter(|x| x.section.name == name).map(|x| (x.id, x.section.clone())).collect();
        if parts.is_empty() {
            return Err("esa sección ya no está".into());
        }
        if parts.iter().all(|x| x.1 == s) {
            return Ok(sel);
        }
        self.section_step(sel, |e| {
            for (id, before) in parts {
                let x = e.root(id).find(id).ok_or("esa sección ya no está")?;
                let at = |k: &str| x.children.iter().position(|h| matches!(h, Child::E(y) if y.is(k)));
                let (k, c) = (at("sdtPr").ok_or("esa sección ya no está")?, x.child("sdtContent").cloned());
                let p = e.section_properties(&s);
                e.pending.all = true;
                e.subst(id, k, 1, vec![Child::E(p)]);
                if let Some(mut c) = c.filter(|_| before.hidden != s.hidden) {
                    c.elems_mut().for_each(|x| hide_text(x, s.hidden));
                    e.number_new(&mut c);
                    e.subst(c.id, 0, c.children.len(), std::mem::take(&mut c.children));
                }
            }
            e.pending.all = true;
            e.near(sel.1, None)
        })
    }

    /// Takes a section away; what it holds stays, and is seen.
    pub fn remove_named_section(&mut self, sel: Selection, name: &str) -> R<Selection> {
        let parts: Vec<(u32, bool)> = self.doc.named_sections.iter().filter(|x| x.section.name == name).map(|x| (x.id, x.section.hidden)).collect();
        if parts.is_empty() {
            return Err("esa sección ya no está".into());
        }
        self.section_step(sel, |e| {
            for (id, hidden) in parts {
                let (parent, i, x) = e.place(id)?;
                let mut v = x.child("sdtContent").map(|c| c.children.clone()).unwrap_or_default();
                if hidden {
                    v.iter_mut().for_each(|h| if let Child::E(x) = h { hide_text(x, false) });
                }
                e.pending.all = true;
                e.subst(parent, i, 1, v);
            }
            e.near(sel.1, None)
        })
    }
}
