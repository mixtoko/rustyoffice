//! Named sections: put around some paragraphs, renamed, protected, hidden and taken away. A
//! section cut in parts by a change of page is several elements with the same name.
use super::*;
use crate::compare::Patch;
use crate::fields::FieldData;
use ooxml::condition::Condition;
use std::collections::HashMap;
use ooxml::named_section::{clean_name, hide_text};

const INSIDE: &str = "el texto está en una sección protegida: quítale la protección en Insertar > Secciones con nombre";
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
        let mut seen = HashSet::new();
        self.doc.named_sections.iter().filter(|s| seen.insert(s.section.name.as_str())).map(|s| s.section.clone()).collect()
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
        self.not_recorded();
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
    /// An identifier for a control larger than those there are.
    fn free_control_id(&self) -> i64 {
        let mut max = 0;
        self.tree.root.walk(&mut |x| {
            if x.is("sdtPr") {
                max = max.max(x.child("id").and_then(|i| i.attr("val")).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0));
            }
        });
        max + 1
    }
    fn section_properties(&mut self, s: &NamedSection, id: i64) -> Elem {
        let id = u32::try_from(id).unwrap_or(1).min(i32::MAX as u32);
        self.xml(&s.properties(id))
    }

    /// Puts the selected paragraphs (whole tables too) in a section.
    pub fn insert_named_section(&mut self, sel: Selection, s: &NamedSection) -> R<Selection> {
        let (mut a, mut b) = self.normalized(sel);
        // The big letter that begins a paragraph goes in with it.
        a.p = self.cap_and_rest(a.p, true).map_or(a.p, |c| c.0);
        b.p = self.cap_and_rest(b.p, true).map_or(b.p, |c| c.1);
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
            let own_id = e.free_control_id();
            let p = e.section_properties(&s, own_id);
            sdt.children = vec![Child::E(p), Child::E(content)];
            e.number_new(&mut sdt);
            let mut v = vec![Child::E(sdt)];
            v.extend(after.map(Child::E));
            e.pending.all = true;
            e.subst(id, i, j - i + 1, v);
            e.near(sel.1, None)
        })
    }

    /// Puts what `f` makes of each part in its place. Those of the same container go in one change:
    /// a file may have thousands, and each change goes through the whole document.
    fn replace_parts(&mut self, parts: impl Iterator<Item = u32>, mut f: impl FnMut(&mut Self, Elem) -> R<Vec<Child>>) -> R<()> {
        let mut left: Vec<u32> = parts.collect();
        let mut pending: HashSet<u32> = left.iter().copied().collect();
        // From the outside in: one that was inside another is found again where it is left.
        left.reverse();
        while let Some(id) = left.pop() {
            if !pending.contains(&id) {
                continue;
            }
            let root = self.root(id);
            let path = root.path(id).ok_or("esa sección ya no está")?;
            let parent = path.split_last().and_then(|(_, up)| root.at_path(up)).ok_or("esa sección ya no está")?;
            let ours = |h: &Child| matches!(h, Child::E(x) if pending.contains(&x.id));
            let (Some(i), Some(j)) = (parent.children.iter().position(ours), parent.children.iter().rposition(ours)) else { return Err("esa sección ya no está".into()) };
            let (parent, old) = (parent.id, parent.children[i..=j].to_vec());
            let n = old.len();
            let mut new = Vec::with_capacity(n);
            for h in old {
                match h {
                    Child::E(x) if pending.remove(&x.id) => new.extend(f(self, x)?),
                    h => new.push(h),
                }
            }
            self.pending.all = true;
            self.subst(parent, i, n, new);
        }
        Ok(())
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
        self.put_sections(sel, parts.into_iter().map(|(id, before)| (id, (before.hidden, s.clone()))).collect())
    }
    /// Changes all these at once, each with whether it was hidden: one by one, the whole document would be
    /// gone over for each of them.
    fn put_sections(&mut self, sel: Selection, parts: Vec<(u32, (bool, NamedSection))>) -> R<Selection> {
        self.section_step(sel, |e| {
            let ids: Vec<u32> = parts.iter().map(|x| x.0).collect();
            let said: HashMap<u32, (bool, NamedSection)> = parts.into_iter().collect();
            let mut id = e.free_control_id();
            e.replace_parts(ids.into_iter(), |e, mut x| {
                let k = x.children.iter().position(|h| matches!(h, Child::E(y) if y.is("sdtPr"))).ok_or("esa sección ya no está")?;
                let (was, s) = said.get(&x.id).ok_or("esa sección ya no está")?;
                x.children[k] = Child::E(e.section_properties(s, id));
                id += 1;
                if *was != s.hidden {
                    if let Some(c) = x.child_mut("sdtContent") {
                        c.elems_mut().for_each(|x| hide_text(x, s.hidden));
                        e.number_new(c);
                    }
                }
                Ok(vec![Child::E(x)])
            })?;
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
            let hidden: HashMap<u32, bool> = parts.iter().copied().collect();
            e.replace_parts(parts.iter().map(|x| x.0), |_, mut x| {
                let mut v = x.child_mut("sdtContent").map(|c| std::mem::take(&mut c.children)).unwrap_or_default();
                if hidden.get(&x.id) == Some(&true) {
                    v.iter_mut().for_each(|h| if let Child::E(x) = h { hide_text(x, false) });
                }
                Ok(v)
            })?;
            e.near(sel.1, None)
        })
    }

    /// Whether a condition holds now: the names in it are the variables of the document. `None` if it
    /// is of something else, that only the program that wrote it knows.
    fn holds(&self, condition: &str, d: &FieldData) -> Option<bool> {
        let bare = condition.trim();
        let bare = bare.strip_prefix("ooow:").unwrap_or(bare).trim();
        match bare.to_ascii_lowercase().as_str() {
            "true" => return Some(true),
            "false" => return Some(false),
            b => {
                if let Ok(n) = b.parse::<f64>() {
                    return Some(n != 0.);
                }
            }
        }
        let known = |n: &str| ooxml::custom::find(&d.custom.variables, n).is_some();
        let c = Condition::from_odf(condition, "1", "", None, &known)?;
        let mut all = true;
        c.each_field(&mut |i| all &= matches!(crate::fields::parse(i), Some(crate::fields::LiveField::Variable { .. })));
        all.then(|| c.evaluate(&|i| d.of(i, "")) == "1")
    }
    /// Hides the sections whose condition holds, and shows the others that have one.
    pub fn work_out_sections(&mut self, sel: Selection) -> R<Selection> {
        if self.doc.named_sections.iter().all(|s| s.section.condition.is_none()) {
            return Ok(sel);
        }
        let d = FieldData { custom: self.custom_data().into(), ..Default::default() };
        let wrong: HashMap<String, NamedSection> = self.named_sections().into_iter().filter_map(|s| {
            let hidden = self.holds(s.condition.as_deref()?, &d)?;
            (hidden != s.hidden).then(|| (s.name.clone(), NamedSection { hidden, ..s }))
        }).collect();
        if wrong.is_empty() {
            return Ok(sel);
        }
        let parts = self.doc.named_sections.iter().filter_map(|x| Some((x.id, (x.section.hidden, wrong.get(&x.section.name)?.clone())))).collect();
        self.put_sections(sel, parts)
    }
    /// Puts in a linked section what its file has, read by `compare::run`: what it had goes away.
    pub fn fill_section(&mut self, sel: Selection, name: &str, p: Patch) -> R<Selection> {
        if p.version != self.version() {
            return Err("el documento ha cambiado mientras se leía el otro: repítelo".into());
        }
        let mut parts = self.doc.named_sections.iter().filter(|x| x.section.name == name);
        let (id, hidden) = parts.next().map(|x| (x.id, x.section.hidden)).ok_or("esa sección ya no está")?;
        if parts.next().is_some() {
            return Err("esa sección pasa de una página a otra distinta: no se puede cambiar entera".into());
        }
        if self.tree.root.find(id).is_none() {
            return Err("esto va en el texto del documento".into());
        }
        self.on_sections = true;
        self.not_recorded();
        let r = self.put_patch(sel, p, |e, mut new| {
            let (content, n) = e.tree.root.find(id).and_then(|x| x.child("sdtContent")).map(|c| (c.id, c.children.len())).ok_or("esa sección ya no está")?;
            let mut used: std::collections::HashSet<String> = e.doc.named_sections.iter().map(|s| s.section.name.clone()).collect();
            let (mut control, mut count) = (e.free_control_id(), 1);
            for h in &mut new {
                let Child::E(x) = h else { continue };
                x.walk_mut(&mut |x| {
                    // The pages are those of this document.
                    if x.is("pPr") {
                        x.remove("sectPr");
                    }
                    // Its own sections have other names, and no files: one link does not lead to another.
                    let Some(mut s) = NamedSection::of(x) else { return };
                    s.link = None;
                    let base = s.name.clone();
                    while !used.insert(s.name.clone()) {
                        count += 1;
                        s.name = format!("{base} ({count})");
                    }
                    if let Some(p) = x.child_mut("sdtPr") {
                        *p = e.section_properties(&s, control);
                        control += 1;
                    }
                });
                if hidden {
                    hide_text(x, true);
                    e.number_new(x);
                }
            }
            if !matches!(new.last(), Some(Child::E(x)) if x.is("p")) {
                new.push(Child::E(e.e("p", &[])));
            }
            let first = new.iter().find_map(|h| if let Child::E(x) = h { x.is("p").then_some(x.id) } else { None });
            e.subst(content, 0, n, new);
            Ok(first.filter(|_| !hidden))
        });
        self.on_sections = false;
        let s = r?;
        Ok(self.valid(s))
    }
}
