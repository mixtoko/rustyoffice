//! One of the two versions: its trees and what identifies each piece of content.
use ooxml::light_sort::LightSort as _;
use super::resolve;
use ooxml::tree::{Child, Elem, Tree};
use ooxml::Package;
use std::collections::HashMap;

/// FNV-1a: content is hashed as it is read, however it is split in runs.
#[derive(Clone, Copy)]
pub(super) struct Hash(pub u64);
impl Hash {
    pub fn new() -> Hash {
        Hash(0xcbf2_9ce4_8422_2325)
    }
    pub fn text(&mut self, s: &str) {
        for b in s.bytes() {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    /// Something that is not text: it cannot be mistaken for it, since no text has these bytes.
    pub fn tag(&mut self, s: &str) {
        self.0 = (self.0 ^ 0x1ff).wrapping_mul(0x0100_0000_01b3);
        self.text(s);
        self.0 = (self.0 ^ 0x1fe).wrapping_mul(0x0100_0000_01b3);
    }
    pub fn num(&mut self, n: u64) {
        for b in n.to_le_bytes() {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
}
pub(super) fn hash(s: &str) -> u64 {
    let mut h = Hash::new();
    h.text(s);
    h.0
}

/// Relationship as written.
#[derive(Clone, Debug)]
pub(crate) struct Rel {
    pub kind: String,
    /// Part, or address if external.
    pub target: String,
    pub external: bool,
    /// What identifies what it points to.
    pub print: u64,
}
pub(crate) type Rels = HashMap<String, Rel>;

pub(crate) fn rels_of(q: &mut Package, part: &str) -> Rels {
    let Some(t) = q.part(&ooxml::parts::rels_path(part)).ok().and_then(|b| Tree::read(&b).ok()) else { return Rels::new() };
    let dir = part.rsplit_once('/').map_or("", |d| d.0);
    let mut m = Rels::new();
    // As `Package::relationships` reads them: unprefixed attributes only, the first of each Id.
    for x in t.root.elems().filter(|x| x.is("Relationship")).take(100_000) {
        let a = |n: &str| x.plain_attr(n);
        let (Some(id), Some(kind), Some(target)) = (a("Id"), a("Type"), a("Target")) else { continue };
        if m.contains_key(&id) {
            continue;
        }
        let external = a("TargetMode").as_deref() == Some("External");
        let target = if external { target } else { ooxml::resolve(dir, &target) };
        let print = if external { hash(&target) } else { q.fingerprint(&target).unwrap_or(0) };
        m.insert(id, Rel { kind, target, external, print });
    }
    m
}

/// How to look at text with tracked changes.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Look {
    /// There are none, or they count as they are.
    Plain,
    /// As it was before them.
    Before,
    /// With all of them accepted.
    After,
}
impl Look {
    fn sees(self, wrapper: &Elem) -> bool {
        match self {
            Look::Plain => true,
            Look::Before => resolve::deletes(wrapper),
            Look::After => !resolve::deletes(wrapper),
        }
    }
}

/// Part of a side: what notes, headers and the body have in common.
pub(super) struct Part {
    pub name: String,
    pub root: Elem,
    pub rels: Rels,
}
pub(super) struct Side {
    /// The document first.
    pub parts: Vec<Part>,
    /// Footnotes and endnotes: part and position by identifier.
    notes: [HashMap<String, (usize, usize)>; 2],
    /// Name of each style, in lower case, and its position in `styles`.
    pub style_names: HashMap<String, String>,
    pub styles: Option<Elem>,
    pub numbering: Option<Elem>,
}

impl Side {
    pub fn new(parts: Vec<Part>, styles: Option<Elem>, numbering: Option<Elem>) -> Side {
        let mut s = Side { parts, notes: Default::default(), style_names: HashMap::new(), styles, numbering };
        s.index();
        for x in s.styles.iter().flat_map(|r| r.elems()).filter(|x| x.is("style")) {
            if let (Some(id), Some(n)) = (x.attr("styleId"), x.child("name").and_then(|n| n.attr("val"))) {
                s.style_names.insert(id, n.to_lowercase());
            }
        }
        s
    }
    pub fn read(q: &mut Package) -> Result<Side, String> {
        let e = |e: ooxml::Error| e.to_string();
        let name = q.primary().map_err(e)?;
        let root = Tree::read(&q.part(&name).map_err(e)?).map_err(e)?.root;
        if !root.is("document") {
            return Err("no es un documento de texto".into());
        }
        let rels = rels_of(q, &name);
        let mut parts = vec![Part { name: name.clone(), root, rels }];
        let (mut styles, mut numbering) = (None, None);
        let all = q.relationships(&name);
        let mut seen: Vec<_> = all.values().filter(|r| !r.external).collect();
        seen.light_sort_by(|a, b| a.target.cmp(&b.target));
        seen.dedup_by(|a, b| a.target == b.target);
        for r in seen {
            let mut tree = || q.part(&r.target).ok().and_then(|b| Tree::read(&b).ok()).map(|t| t.root);
            match r.kind.as_str() {
                "footnotes" | "endnotes" | "header" | "footer" => {
                    if let Some(root) = tree() {
                        let rels = rels_of(q, &r.target);
                        parts.push(Part { name: r.target.clone(), root, rels });
                    }
                }
                "styles" => styles = tree(),
                "numbering" => numbering = tree(),
                _ => {}
            }
        }
        Ok(Side::new(parts, styles, numbering))
    }
    fn index(&mut self) {
        self.notes = Default::default();
        for (k, p) in self.parts.iter().enumerate() {
            let end = p.root.is("endnotes");
            if !end && !p.root.is("footnotes") {
                continue;
            }
            for (i, x) in p.root.children.iter().enumerate() {
                if let Some(id) = if let Child::E(x) = x { x.attr("id") } else { None } {
                    self.notes[end as usize].insert(id, (k, i));
                }
            }
        }
    }
    pub fn has_changes(&self) -> bool {
        self.parts.iter().any(|p| resolve::has_changes(&p.root))
    }
    pub fn accept(&mut self) {
        self.parts.iter_mut().for_each(|p| resolve::apply(&mut p.root, true));
        self.index();
    }
    pub fn body(&self) -> Option<&Elem> {
        self.parts[0].root.child("body")
    }
    /// Note a reference leads to, with the part it is in.
    pub fn note(&self, reference: &Elem) -> Option<(usize, &Elem)> {
        let (k, i) = *self.notes[reference.is("endnoteReference") as usize].get(&reference.attr("id")?)?;
        Some((k, super::child(&self.parts[k].root, i)?))
    }
    pub fn part_named(&self, n: &str) -> Option<usize> {
        self.parts.iter().position(|p| p.name == n)
    }

    // ---------- Content ----------

    /// Adds to the hash what an element shows. `part` is where its relationships are.
    pub fn feed(&self, e: &Elem, part: usize, look: Look, h: &mut Hash) {
        self.feed_in(e, part, look, h, false)
    }
    fn feed_in(&self, e: &Elem, part: usize, look: Look, h: &mut Hash, in_note: bool) {
        let children = |h: &mut Hash| e.elems().for_each(|x| self.feed_in(x, part, look, h, in_note));
        match e.local() {
            "t" | "delText" => h.text(&e.text()),
            "tab" | "ptab" => h.tag("tab"),
            "br" => match e.attr("type").as_deref() {
                Some(t @ ("page" | "column")) => h.tag(t),
                _ => h.tag("br"),
            },
            "cr" => h.tag("br"),
            "noBreakHyphen" => h.text("\u{2011}"),
            "softHyphen" => h.text("\u{ad}"),
            "sym" => h.tag(&e.attr("char").unwrap_or_default().to_lowercase()),
            "footnoteReference" | "endnoteReference" => {
                h.tag(e.local());
                if let Some((k, n)) = self.note(e).filter(|_| !in_note) {
                    n.elems().for_each(|x| self.feed_in(x, k, look, h, true));
                    h.tag("end");
                }
            }
            "fldChar" => h.tag(e.attr("fldCharType").as_deref().unwrap_or("")),
            "instrText" | "delInstrText" => instruction(&e.text(), h),
            "fldSimple" => {
                h.tag("begin");
                instruction(&e.attr("instr").unwrap_or_default(), h);
                h.tag("separate");
                children(h);
                h.tag("end");
            }
            "hyperlink" => {
                let r = e.attr("id").and_then(|i| self.parts[part].rels.get(&i));
                // Those of a table of contents get a new name every time it is updated.
                let anchor = e.attr("anchor").filter(|a| !a.starts_with('_'));
                h.num(r.map_or(0, |r| r.print));
                h.tag(anchor.as_deref().unwrap_or(""));
                children(h);
                h.tag("link");
            }
            "ins" | "del" | "moveFrom" | "moveTo" => {
                if look.sees(e) {
                    children(h);
                }
            }
            "p" => {
                children(h);
                if super::resolve::mark_change(e).is_none_or(|m| look.sees(m)) {
                    h.tag("p");
                }
            }
            "tr" => {
                if e.child("trPr").and_then(|p| p.elems().find(|x| resolve::is_wrapper(x))).is_none_or(|m| look.sees(m)) {
                    children(h);
                    h.tag("tr");
                }
            }
            "tc" => {
                children(h);
                h.tag("tc");
            }
            "drawing" | "pict" | "object" => {
                h.tag("object");
                self.object(e, part, look, h);
                h.tag("end");
            }
            "AlternateContent" => {
                let c = e.child("Choice").or(e.child("Fallback"));
                c.into_iter().for_each(|c| c.elems().for_each(|x| self.feed_in(x, part, look, h, in_note)));
            }
            "oMath" => {
                h.tag("math");
                e.walk(&mut |x| match x.local() {
                    "t" => h.text(&x.text()),
                    n if n.ends_with("Pr") => {}
                    "chr" | "begChr" | "endChr" => h.tag(&x.attr("val").unwrap_or_default()),
                    n => h.tag(n),
                });
            }
            "ruby" => {
                for p in ["rubyBase", "rt"].into_iter().filter_map(|n| e.child(n)) {
                    h.tag("ruby");
                    p.elems().for_each(|x| self.feed_in(x, part, look, h, in_note));
                }
            }
            "lastRenderedPageBreak" | "proofErr" | "txbxContent" | "commentReference" | "annotationRef" => {}
            n if n.ends_with("Pr") || n == "tblGrid" => {}
            _ => children(h),
        }
    }
    fn object(&self, e: &Elem, part: usize, look: Look, h: &mut Hash) {
        if e.is("Fallback") {
            return;
        }
        for (k, v) in e.list() {
            let l = k.rsplit(':').next().unwrap_or("");
            if k.starts_with("r:") {
                h.num(self.parts[part].rels.get(v).map_or(0, |r| r.print));
            } else if matches!(l, "cx" | "cy" | "prst" | "uri") {
                h.tag(v);
            }
        }
        match e.local() {
            "txbxContent" => e.elems().for_each(|x| self.feed_in(x, part, look, h, true)),
            "t" => h.text(&e.text()),
            _ => e.elems().for_each(|x| self.object(x, part, look, h)),
        }
    }
    pub fn key(&self, e: &Elem, part: usize, look: Look) -> u64 {
        let mut h = Hash::new();
        self.feed(e, part, look, &mut h);
        h.0
    }

    /// Words of an element, to know how alike two are.
    pub fn words(&self, e: &Elem, look: Look, out: &mut Vec<(u64, u32)>) {
        let mut s = String::new();
        self.gather(e, look, &mut s);
        for w in s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
            if is_wide(w) {
                w.chars().for_each(|c| out.push((c as u64, 1)));
            } else {
                out.push((hash(w), w.chars().count() as u32));
            }
        }
    }
    fn gather(&self, e: &Elem, look: Look, o: &mut String) {
        match e.local() {
            "t" | "delText" => o.push_str(&e.text()),
            "ins" | "del" | "moveFrom" | "moveTo" if !look.sees(e) => {}
            "tab" | "br" | "cr" => o.push(' '),
            "Fallback" => {}
            n if n.ends_with("Pr") => {}
            n => {
                e.elems().for_each(|x| self.gather(x, look, o));
                if n == "p" {
                    o.push(' ');
                }
            }
        }
    }

    /// Direct formatting that is easy to see, by stretches of text: to tell when only that differs.
    pub fn format(&self, p: &Elem) -> u64 {
        let mut h = Hash::new();
        let style = |x: Option<String>| x.map(|i| self.style_names.get(&i).cloned().unwrap_or_default()).filter(|n| !n.starts_with("normal") && n != "default paragraph font").unwrap_or_default();
        let val = |p: &Elem, k: &str| p.child(k).and_then(|x| x.attr("val"));
        if let Some(pp) = p.child("pPr") {
            h.tag(&style(val(pp, "pStyle")));
            h.tag(match val(pp, "jc").as_deref() {
                Some("center") => "center",
                Some("right" | "end") => "right",
                Some("both" | "distribute") => "both",
                _ => "",
            });
        } else {
            h.tag("");
            h.tag("");
        }
        let mut last = String::new();
        p.walk(&mut |r| {
            if !r.is("r") || r.child("t").is_none() {
                return;
            }
            let mut f = String::new();
            if let Some(x) = r.child("rPr") {
                for k in ["b", "i", "strike", "u", "color", "sz", "highlight", "vertAlign", "rStyle"] {
                    let Some(y) = x.child(k) else { continue };
                    let v = y.attr("val").unwrap_or_default();
                    match (k, v.as_str()) {
                        (_, "0" | "false" | "none" | "off" | "auto" | "baseline") => {}
                        ("rStyle", _) => f += &style(Some(v)),
                        ("b" | "i" | "strike", _) => f += k,
                        _ => {
                            f += k;
                            f += &v.to_lowercase();
                        }
                    }
                    f.push(';');
                }
            }
            if f != last {
                h.tag(&f);
                last = f;
            }
            r.elems().filter(|t| t.is("t")).for_each(|t| h.text(&t.text()));
        });
        h.0
    }
}

/// Scripts without spaces: each character counts as a word.
pub(super) fn is_wide(s: &str) -> bool {
    s.chars().next().is_some_and(|c| (c as u32) >= 0x2E80 && (c as u32) < 0xAC00 || (c as u32) >= 0xF900)
}
/// The instruction of a field, without the bookmarks Word names again on its own.
fn instruction(s: &str, h: &mut Hash) {
    for w in s.split_whitespace().filter(|w| !w.trim_start_matches('"').starts_with('_')) {
        h.tag(w);
    }
}
