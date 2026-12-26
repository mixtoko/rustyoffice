//! Brings a piece of the other document with what it needs: styles, lists, notes, pictures and links.
use ooxml::light_sort::LightSort as _;
use super::atoms::{Atom, What};
use super::resolve::is_wrapper;
use super::side::{rels_of, Hash, Rel, Side};
use super::{Engine, NewRel, NEW_ID};
use ooxml::tree::{Child, Elem, Tree};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const MAX_PARTS: usize = 2000;
const MAX_BYTES: usize = 256 << 20;
/// More styles than any document uses, and elements of all the lists that are brought: each list brings a
/// copy of what it is based on.
const MAX_STYLES: usize = 20_000;
const MAX_IN_LISTS: usize = 200_000;

#[derive(Default)]
pub(super) struct Import {
    names: HashSet<String>,
    bytes: usize,
    count: usize,
    /// Where the styles and the lists of the other one are.
    b_styles: HashMap<String, usize>,
    lists: Lists,
    in_lists: usize,
    /// What the relationships of each part of the open document lead to, and the first one of each.
    known: Vec<HashMap<(bool, u64, String, String), String>>,
    /// The prefixes that a piece of each part may have to declare, by whether they are all its own.
    declared: HashMap<(usize, bool), Rc<HashMap<String, String>>>,
    declared_own: HashMap<&'static str, Rc<HashMap<String, String>>>,
    /// Prefixes declared the same in every part of the open document.
    common: HashMap<String, String>,
    runs: HashMap<(u32, usize), u32>,
    styles: HashMap<String, Option<String>>,
    style_by_name: HashMap<String, String>,
    style_ids: HashSet<String>,
    nums: HashMap<String, Option<String>>,
    /// Lists of the open document by what they look like, and the next free numbers.
    num_keys: HashMap<String, u64>,
    num_of_key: HashMap<u64, String>,
    next_num: [i64; 2],
    rels: HashMap<(usize, usize, String), Option<String>>,
    parts: HashMap<String, Option<String>>,
    notes: HashMap<(bool, String), Option<String>>,
    next_note: [i64; 2],
    types: Option<(HashMap<String, String>, HashMap<String, String>)>,
    serial: usize,
    /// The object being brought misses something.
    broken: bool,
}

fn declared(root: &Elem) -> HashMap<String, String> {
    root.list().into_iter().filter_map(|(k, _)| Some((k.strip_prefix("xmlns:")?.to_string(), root.attr(k)?))).collect()
}
fn number(e: &Elem, k: &str) -> i64 {
    e.attr(k).and_then(|v| v.parse().ok()).unwrap_or(0)
}
/// The lists of a document, by their identifiers.
#[derive(Default)]
struct Lists {
    nums: HashMap<String, usize>,
    bases: HashMap<String, usize>,
    /// What each base says, that many lists can have.
    looks: HashMap<String, Hash>,
}
impl Lists {
    fn of(root: Option<&Elem>) -> Lists {
        let mut l = Lists::default();
        for (i, x) in elems_at(root) {
            let (m, id) = match x.local() {
                "num" => (&mut l.nums, "numId"),
                "abstractNum" => (&mut l.bases, "abstractNumId"),
                _ => continue,
            };
            if let Some(id) = x.attr(id) {
                m.entry(id).or_insert(i);
            }
        }
        l
    }
    /// Look of a list, without its identifiers.
    fn key(&mut self, root: &Elem, num: &Elem) -> Option<u64> {
        let feed = |x: &Elem, h: &mut Hash| {
            x.walk(&mut |y| {
                if matches!(y.local(), "nsid" | "tmpl" | "abstractNum" | "num" | "abstractNumId" | "name") {
                    return;
                }
                h.tag(y.local());
                for (k, v) in y.list() {
                    if !k.contains("rsid") && !k.ends_with("tplc") && !k.ends_with("Id") {
                        h.tag(k);
                        h.tag(v);
                    }
                }
            })
        };
        let base = num.child("abstractNumId")?.attr("val")?;
        let a = super::child(root, *self.bases.get(&base)?)?;
        let mut h = *self.looks.entry(base).or_insert_with(|| {
            let mut h = Hash::new();
            feed(a, &mut h);
            h
        });
        feed(num, &mut h);
        Some(h.0)
    }
}
/// The elements in another one, with their place in it.
fn elems_at(root: Option<&Elem>) -> impl Iterator<Item = (usize, &Elem)> {
    root.into_iter().flat_map(|r| r.children.iter().enumerate()).filter_map(|(i, h)| if let Child::E(x) = h { Some((i, x)) } else { None })
}
fn last(s: &str) -> String {
    s.rsplit('/').next().unwrap_or("").to_string()
}
/// What it leads to: two that say the same are the same one.
fn leads_to(r: &Rel) -> (bool, u64, String, String) {
    (r.external, r.print, last(&r.kind), if r.external { r.target.clone() } else { String::new() })
}

fn declare_in(x: &mut Elem, extra: &HashMap<String, String>) {
    if extra.is_empty() {
        return;
    }
    let mut used = std::collections::BTreeSet::new();
    x.walk(&mut |y| {
        used.insert(y.prefix().to_string());
        for (k, v) in y.list() {
            if let Some((p, _)) = k.split_once(':') {
                used.insert(p.to_string());
            }
            if matches!(k, "Requires" | "mc:Ignorable") {
                used.extend(v.split_whitespace().map(String::from));
            }
        }
    });
    for k in used {
        let Some(v) = extra.get(&k) else { continue };
        let name = format!("xmlns:{k}");
        if !x.list().iter().any(|a| a.0 == name) {
            x.set_attr(&name, v);
        }
    }
}

impl Import {
    pub fn new(a: &Side, b: &Side, names: HashSet<String>) -> Import {
        let mut m = Import { names: names.into_iter().map(|n| n.to_lowercase()).collect(), next_num: [0, 1], next_note: [1, 1], ..Default::default() };
        let mut decls = a.parts.iter().map(|p| declared(&p.root));
        m.common = decls.next().unwrap_or_default();
        for d in decls {
            m.common.retain(|k, v| d.get(k) == Some(v));
        }
        for (id, n) in &a.style_names {
            m.style_by_name.insert(n.clone(), id.clone());
        }
        m.style_ids = a.style_names.keys().map(|k| k.to_lowercase()).collect();
        for (i, x) in elems_at(b.styles.as_ref()).filter(|x| x.1.is("style")) {
            if let Some(id) = x.attr("styleId") {
                m.b_styles.entry(id).or_insert(i);
            }
        }
        m.lists = Lists::of(b.numbering.as_ref());
        for p in &a.parts {
            let mut v = HashMap::new();
            for (id, r) in &p.rels {
                let first = v.entry(leads_to(r)).or_insert_with(|| id.clone());
                if id < first {
                    first.clone_from(id);
                }
            }
            m.known.push(v);
        }
        if let Some(r) = &a.numbering {
            let mut lists = Lists::of(Some(r));
            for x in r.elems() {
                match x.local() {
                    "abstractNum" => m.next_num[0] = m.next_num[0].max(number(x, "abstractNumId").min(i32::MAX as i64) + 1),
                    "num" => {
                        m.next_num[1] = m.next_num[1].max(number(x, "numId").min(i32::MAX as i64) + 1);
                        if let (Some(id), Some(k)) = (x.attr("numId"), lists.key(r, x)) {
                            let first = m.num_of_key.entry(k).or_insert_with(|| id.clone());
                            if id < *first {
                                first.clone_from(&id);
                            }
                            m.num_keys.insert(id, k);
                        }
                    }
                    _ => {}
                }
            }
        }
        for p in &a.parts {
            let end = p.root.is("endnotes");
            if end || p.root.is("footnotes") {
                let n = p.root.elems().map(|x| number(x, "id")).max().unwrap_or(0).min(i32::MAX as i64) + 1;
                m.next_note[end as usize] = m.next_note[end as usize].max(n);
            }
        }
        m
    }
}

impl Engine<'_> {
    /// Copy of a piece of the other document, ready to be here. `to`: part it goes to; `from`: part it is in.
    pub(super) fn adopt(&mut self, e: &Elem, to: Option<usize>, from: usize) -> Option<Elem> {
        let mut x = self.clean(e, to, from)?;
        self.declare(&mut x, from, to.is_none());
        Some(x)
    }
    pub(super) fn adopt_atom(&mut self, a: Atom, to: usize, from: usize) -> Option<Atom> {
        let what = match a.what {
            What::Text(v) => What::Text(v.into_iter().map(|(k, s)| (self.adopt_run(k, to, from), s)).collect()),
            What::InRun(k, e) => What::InRun(self.adopt_run(k, to, from), self.adopt(&e, Some(to), from)?),
            What::Whole(v) => What::Whole(v.iter().filter_map(|e| self.adopt(e, Some(to), from)).collect()),
            What::Loose(_) => return None,
            What::Mark(e) => What::Mark(self.adopt(&e, Some(to), from)?),
        };
        Some(Atom { what, ..a })
    }
    pub(super) fn adopt_run(&mut self, k: u32, to: usize, from: usize) -> u32 {
        if let Some(r) = self.imp.runs.get(&(k, to)) {
            return *r;
        }
        let shell = self.runs[k as usize].clone();
        let r = self.adopt(&shell, Some(to), from).unwrap_or(shell);
        self.runs.push(r);
        let n = self.runs.len() as u32 - 1;
        self.imp.runs.insert((k, to), n);
        n
    }
    /// A change of the other document, with its author and date.
    pub(super) fn wrapper_of(&mut self, x: &Elem) -> Elem {
        let mut w = self.elem(if super::resolve::deletes(x) { "del" } else { "ins" });
        w.set_attr(&format!("{}:id", self.pre), NEW_ID);
        w.set_attr(&format!("{}:author", self.pre), &x.attr("author").unwrap_or_default());
        if let Some(d) = x.attr("date") {
            w.set_attr(&format!("{}:date", self.pre), &d);
        }
        w
    }

    fn clean(&mut self, e: &Elem, to: Option<usize>, from: usize) -> Option<Elem> {
        let n = e.local();
        let val = |s: &Self, v: String| {
            let mut x = e.childless();
            x.set_attr(&format!("{}:val", s.pre), &v);
            x
        };
        match n {
            // Its bookmarks, comments and sections are not brought.
            "bookmarkStart" | "bookmarkEnd" | "commentRangeStart" | "commentRangeEnd" | "commentReference" | "proofErr" | "permStart" | "permEnd" | "lastRenderedPageBreak" | "sectPr"
            | "moveFromRangeStart" | "moveFromRangeEnd" | "moveToRangeStart" | "moveToRangeEnd" | "dataBinding" | "altChunk" | "cnfStyle" => return None,
            "pStyle" | "rStyle" | "tblStyle" => {
                let id = self.style(&e.attr("val")?, 0)?;
                let mut x = val(self, id);
                x.id = self.id();
                return Some(x);
            }
            "numId" => {
                let id = self.list(&e.attr("val")?)?;
                let mut x = val(self, id);
                x.id = self.id();
                return Some(x);
            }
            "numPr" if e.child("numId").and_then(|x| x.attr("val")).is_some_and(|v| self.list(&v).is_none()) => return None,
            "footnoteReference" | "endnoteReference" => {
                let id = self.note(e)?;
                let mut x = e.childless();
                x.set_attr(&format!("{}:id", self.pre), &id);
                x.id = self.id();
                return Some(x);
            }
            _ => {}
        }
        if is_wrapper(e) {
            let mut w = self.wrapper_of(e);
            w.children = self.clean_children(e, to, from);
            return Some(w);
        }
        let object = matches!(n, "drawing" | "pict" | "object" | "AlternateContent");
        let outer = object.then(|| std::mem::take(&mut self.imp.broken));
        let mut x = e.childless();
        x.id = self.id();
        for (k, v) in e.list() {
            let l = k.rsplit(':').next().unwrap_or("");
            if n == "p" && matches!(l, "paraId" | "textId") || n == "id" && l == "val" {
                x.remove_attr(l);
            } else if n.ends_with("Change") && l == "id" {
                x.set_attr(k, NEW_ID);
            } else if n == "docPr" && k == "id" {
                self.imp.serial += 1;
                x.set_attr(k, &(100_000 + self.imp.serial).to_string());
            } else if k.starts_with("r:") && !v.is_empty() {
                match self.rel(v, to, from) {
                    Some(id) => x.set_attr(k, &id),
                    None => {
                        self.imp.broken = true;
                        x.remove_attr(k);
                    }
                }
            }
        }
        x.children = self.clean_children(e, to, from);
        if let Some(outer) = outer {
            if std::mem::replace(&mut self.imp.broken, outer) {
                self.report.lost += 1;
                return None;
            }
        }
        // A cell or a control always needs a paragraph; they keep theirs, since none is removed.
        Some(x)
    }
    fn clean_children(&mut self, e: &Elem, to: Option<usize>, from: usize) -> Vec<Child> {
        let sdt = e.is("sdtPr");
        e.children
            .iter()
            .filter_map(|h| match h {
                Child::E(x) if sdt && x.is("id") => None,
                Child::E(x) => self.clean(x, to, from).map(Child::E),
                Child::T(t) => Some(Child::T(t.clone())),
            })
            .collect()
    }
    /// Declares the prefixes that this document does not have, or has for something else.
    fn declare(&mut self, x: &mut Elem, from: usize, only_own: bool) {
        let root = &self.b.parts[from].root;
        let extra = self.imp.declared.get(&(from, only_own)).cloned().unwrap_or_else(|| {
            let v = Rc::new(self.to_declare(root, only_own));
            self.imp.declared.insert((from, only_own), v.clone());
            v
        });
        declare_in(x, &extra);
    }
    fn declare_own(&mut self, x: &mut Elem, what: &'static str, root: &Elem) {
        let extra = self.imp.declared_own.get(what).cloned().unwrap_or_else(|| {
            let v = Rc::new(self.to_declare(root, true));
            self.imp.declared_own.insert(what, v.clone());
            v
        });
        declare_in(x, &extra);
    }
    fn to_declare(&self, root: &Elem, only_own: bool) -> HashMap<String, String> {
        declared(root).into_iter().filter(|(k, v)| *k != self.pre && (only_own || self.imp.common.get(k) != Some(v))).collect()
    }

    // ---------- What it needs ----------

    fn style(&mut self, id: &str, depth: usize) -> Option<String> {
        if let Some(r) = self.imp.styles.get(id) {
            return r.clone();
        }
        let b = self.b;
        let name = b.style_names.get(id)?;
        let r = match self.imp.style_by_name.get(name) {
            Some(x) => Some(x.clone()),
            None if depth < 20 => self.bring_style(id, name, depth),
            None => None,
        };
        self.imp.styles.insert(id.to_string(), r.clone());
        r
    }
    fn bring_style(&mut self, id: &str, name: &str, depth: usize) -> Option<String> {
        let b = self.b;
        let root = b.styles.as_ref()?;
        let s = super::child(root, *self.imp.b_styles.get(id)?).filter(|_| self.out.styles.len() < MAX_STYLES)?;
        let mut free = id.to_string();
        let mut n = 1;
        while self.imp.style_ids.contains(&free.to_lowercase()) {
            n += 1;
            free = format!("{id}{n}");
        }
        self.imp.style_ids.insert(free.to_lowercase());
        // Before what it is based on, in case it is based on itself.
        self.imp.styles.insert(id.to_string(), Some(free.clone()));
        self.imp.style_by_name.insert(name.to_string(), free.clone());
        let based = s.child("basedOn").and_then(|x| x.attr("val")).and_then(|x| self.style(&x, depth + 1));
        let mut x = self.clean(s, None, 0)?;
        x.set_attr(&format!("{}:styleId", self.pre), &free);
        x.remove_attr("default");
        x.children.retain(|h| !matches!(h, Child::E(y) if matches!(y.local(), "link" | "next")));
        match (x.child_mut("basedOn"), based) {
            (Some(y), Some(v)) => y.set_attr(&format!("{}:val", self.pre), &v),
            _ => {
                x.remove("basedOn");
            }
        }
        self.declare_own(&mut x, "styles", root);
        self.out.styles.push(x);
        Some(free)
    }

    fn list(&mut self, id: &str) -> Option<String> {
        if id == "0" {
            return Some("0".into());
        }
        if let Some(r) = self.imp.nums.get(id) {
            return r.clone();
        }
        self.imp.nums.insert(id.to_string(), None);
        let r = self.bring_list(id);
        self.imp.nums.insert(id.to_string(), r.clone());
        r
    }
    fn bring_list(&mut self, id: &str) -> Option<String> {
        let b = self.b;
        let root = b.numbering.as_ref()?;
        let num = super::child(root, *self.imp.lists.nums.get(id)?)?;
        let k = self.imp.lists.key(root, num)?;
        if self.imp.num_keys.get(id) == Some(&k) {
            return Some(id.to_string());
        }
        if let Some(x) = self.imp.num_of_key.get(&k) {
            return Some(x.clone());
        }
        let abs = num.child("abstractNumId")?.attr("val")?;
        let a = super::child(root, *self.imp.lists.bases.get(&abs)?)?;
        [a, num].into_iter().for_each(|x| x.walk(&mut |_| self.imp.in_lists += 1));
        if self.imp.in_lists > MAX_IN_LISTS {
            return None;
        }
        let [na, nn] = self.imp.next_num;
        self.imp.next_num = [na + 1, nn + 1];
        let mut x = self.clean(a, None, 0)?;
        x.set_attr(&format!("{}:abstractNumId", self.pre), &na.to_string());
        x.children.retain(|h| !matches!(h, Child::E(y) if matches!(y.local(), "nsid" | "styleLink" | "numStyleLink")));
        x.elems_mut().for_each(|l| {
            l.remove("lvlPicBulletId");
            l.remove("pStyle");
        });
        self.declare_own(&mut x, "numbering", root);
        let mut y = self.clean(num, None, 0)?;
        y.set_attr(&format!("{}:numId", self.pre), &nn.to_string());
        if let Some(r) = y.child_mut("abstractNumId") {
            r.set_attr("val", &na.to_string());
        }
        y.elems_mut().filter_map(|o| o.child_mut("lvl")).for_each(|l| {
            l.remove("lvlPicBulletId");
            l.remove("pStyle");
        });
        self.declare_own(&mut y, "numbering", root);
        self.imp.num_keys.insert(nn.to_string(), k);
        self.imp.num_of_key.insert(k, nn.to_string());
        self.out.nums.extend([x, y]);
        Some(nn.to_string())
    }

    fn note(&mut self, reference: &Elem) -> Option<String> {
        let end = reference.is("endnoteReference");
        let k = (end, reference.attr("id")?);
        if let Some(r) = self.imp.notes.get(&k) {
            return r.clone();
        }
        // In case the note refers to itself.
        self.imp.notes.insert(k.clone(), None);
        let b = self.b;
        let (from, n) = b.note(reference)?;
        let to = self.a.parts.iter().position(|p| p.root.is(if end { "endnotes" } else { "footnotes" }));
        let mut x = self.adopt(n, to, from)?;
        let id = self.imp.next_note[end as usize].to_string();
        self.imp.next_note[end as usize] += 1;
        x.set_attr(&format!("{}:id", self.pre), &id);
        self.out.notes.push((end, x));
        self.imp.notes.insert(k, Some(id.clone()));
        Some(id)
    }

    fn rel(&mut self, id: &str, to: Option<usize>, from: usize) -> Option<String> {
        let to = to?;
        let k = (to, from, id.to_string());
        if let Some(r) = self.imp.rels.get(&k) {
            return r.clone();
        }
        let r = self.bring_rel(id, to, from);
        self.imp.rels.insert(k, r.clone());
        r
    }
    fn bring_rel(&mut self, id: &str, to: usize, from: usize) -> Option<String> {
        let (a, b) = (self.a, self.b);
        let r: &Rel = b.parts[from].rels.get(id)?;
        // The same picture or address is probably here already.
        let simple = r.external || r.kind.ends_with("/image");
        if let Some(i) = self.imp.known[to].get(&leads_to(r)).filter(|_| simple) {
            return Some(i.clone());
        }
        let target = if r.external { r.target.clone() } else { self.part(&r.target, 0)? };
        self.imp.serial += 1;
        let mut new = format!("rIdCmp{}", self.imp.serial);
        while a.parts[to].rels.contains_key(&new) {
            new.push('x');
        }
        self.out.rels.push(NewRel { from: a.parts[to].name.clone(), id: new.clone(), kind: r.kind.clone(), target, external: r.external });
        Some(new)
    }
    /// Copies a part and those it needs, with new names.
    fn part(&mut self, name: &str, depth: usize) -> Option<String> {
        if let Some(r) = self.imp.parts.get(name) {
            return r.clone();
        }
        self.imp.parts.insert(name.to_string(), None);
        self.imp.count += 1;
        if depth > 8 || self.imp.count > MAX_PARTS {
            return None;
        }
        let bytes = self.q.part(name).ok()?;
        self.imp.bytes += bytes.len();
        if self.imp.bytes > MAX_BYTES {
            return None;
        }
        let kind = self.type_of(name);
        let (base, ext) = name.rsplit_once('.').unwrap_or((name, "bin"));
        let mut n = 1;
        let new = loop {
            let x = format!("{base}_c{n}.{ext}");
            if self.imp.names.insert(x.to_lowercase()) {
                break x;
            }
            n += 1;
        };
        let rels = rels_of(self.q, name);
        if !rels.is_empty() {
            let mut t = Tree::read(b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>").ok()?;
            let mut v: Vec<_> = rels.into_iter().collect();
            v.light_sort_by(|x, y| x.0.cmp(&y.0));
            for (id, r) in v {
                let target = if r.external { r.target.clone() } else { format!("/{}", self.part(&r.target, depth + 1)?) };
                let mut x = t.new("Relationship");
                for (k, v) in [("Id", &id), ("Type", &r.kind), ("Target", &target)] {
                    x.set_attr(k, v);
                }
                if r.external {
                    x.set_attr("TargetMode", "External");
                }
                t.root.children.push(Child::E(x));
            }
            self.out.parts.push((ooxml::parts::rels_path(&new), t.write(), String::new()));
        }
        self.out.parts.push((new.clone(), bytes, kind));
        self.imp.parts.insert(name.to_string(), Some(new.clone()));
        Some(new)
    }
    fn type_of(&mut self, name: &str) -> String {
        if self.imp.types.is_none() {
            let (mut parts, mut exts) = (HashMap::new(), HashMap::new());
            if let Some(t) = self.q.part("[Content_Types].xml").ok().and_then(|b| Tree::read(&b).ok()) {
                for x in t.root.elems() {
                    let c = x.attr("ContentType").unwrap_or_default();
                    if let Some(n) = x.attr("PartName") {
                        parts.insert(n.trim_start_matches('/').to_lowercase(), c);
                    } else if let Some(n) = x.attr("Extension") {
                        exts.insert(n.to_lowercase(), c);
                    }
                }
            }
            self.imp.types = Some((parts, exts));
        }
        let (parts, exts) = self.imp.types.as_ref().map(|t| (&t.0, &t.1)).unwrap();
        let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
        parts.get(&name.trim_start_matches('/').to_lowercase()).or_else(|| exts.get(&ext)).cloned().unwrap_or_else(|| "application/octet-stream".into())
    }
}
