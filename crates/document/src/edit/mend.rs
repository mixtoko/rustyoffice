//! Documents that this editor reads but others do not open: 0.4.3 and earlier wrote prefixes without
//! declaring them, and loose `&`, and gave the pictures and links of headers and notes to the document.
use super::links::R_NS;
use super::*;

/// The prefixes that Word uses, with what it means by them.
pub(super) const KNOWN: &[(&str, &str)] = &[
    ("w", W),
    ("r", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"),
    ("wp", "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"),
    ("a", "http://schemas.openxmlformats.org/drawingml/2006/main"),
    ("pic", "http://schemas.openxmlformats.org/drawingml/2006/picture"),
    ("c", "http://schemas.openxmlformats.org/drawingml/2006/chart"),
    ("dgm", "http://schemas.openxmlformats.org/drawingml/2006/diagram"),
    ("m", "http://schemas.openxmlformats.org/officeDocument/2006/math"),
    ("mc", "http://schemas.openxmlformats.org/markup-compatibility/2006"),
    ("v", "urn:schemas-microsoft-com:vml"),
    ("o", "urn:schemas-microsoft-com:office:office"),
    ("w10", "urn:schemas-microsoft-com:office:word"),
    ("wne", "http://schemas.microsoft.com/office/word/2006/wordml"),
    ("wps", "http://schemas.microsoft.com/office/word/2010/wordprocessingShape"),
    ("wpg", "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"),
    ("wpc", "http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas"),
    ("wpi", "http://schemas.microsoft.com/office/word/2010/wordprocessingInk"),
    ("wp14", "http://schemas.microsoft.com/office/word/2010/wordprocessingDrawing"),
    ("w14", "http://schemas.microsoft.com/office/word/2010/wordml"),
    ("a14", "http://schemas.microsoft.com/office/drawing/2010/main"),
    ("w15", "http://schemas.microsoft.com/office/word/2012/wordml"),
    ("w16se", "http://schemas.microsoft.com/office/word/2015/wordml/symex"),
    ("w16cid", "http://schemas.microsoft.com/office/word/2016/wordml/cid"),
    ("w16", "http://schemas.microsoft.com/office/word/2018/wordml"),
    ("w16cex", "http://schemas.microsoft.com/office/word/2018/wordml/cex"),
];

/// The relationships that the pictures, links and charts of an element name.
pub(super) fn relationships_in(e: &Elem) -> Vec<String> {
    let mut v = vec![];
    e.walk(&mut |x| {
        if x.has_attrs_of("r") {
            v.extend(x.attributes().into_iter().filter(|a| a.0.starts_with("r:") && !a.1.is_empty()).map(|a| a.1));
        }
    });
    v
}

/// A part, mended, and whether it had to be.
fn mended(q: &mut Package, n: &str) -> Option<(bool, Tree)> {
    let mut t = Tree::read(&q.part(n).ok()?).ok()?;
    Some((t.mend(KNOWN), t))
}
/// What is said of a document that would be mended on saving.
pub const DAMAGED: &str = "este archivo lo escribió una versión anterior y otros programas no lo abren: guárdalo para repararlo";

/// Whether a document just read is one of those that [`Editor::mend`] mends. It is looked at closely
/// only if there is some sign of it, so it costs nothing with the others.
pub fn damaged(q: &mut Package) -> bool {
    let loose = ooxml::xml::loose_amps_seen();
    q.refresh();
    let Ok(part) = q.primary() else { return false };
    let rels = q.relationships(&part);
    let has = |b: &[u8], s: &str| b.windows(s.len()).any(|w| w == s.as_bytes());
    // Only this editor names what it adds from the root of the package.
    let ours = q.part(&ooxml::parts::rels_path(&part)).is_ok_and(|b| has(&b, "Target=\"/"));
    if !loose && !ours {
        return false;
    }
    let others: Vec<&str> = rels.values().filter(|r| !r.external && matches!(r.kind.as_str(), "footnotes" | "endnotes" | "header" | "footer")).map(|r| r.target.as_str()).collect();
    for n in others {
        let Some((bad, t)) = mended(q, n) else { continue };
        if bad || own_copies::marks_out_of_place(&t.root) {
            return true;
        }
        let used = relationships_in(&t.root);
        if !used.is_empty() {
            let own = q.relationships(n);
            if used.iter().any(|r| !own.contains_key(r) && rels.contains_key(r)) {
                return true;
            }
        }
    }
    let bare = q.head(&part, 4096).is_ok_and(|b| !has(&b, "xmlns:wp="));
    (loose || bare) && mended(q, &part).is_some_and(|x| x.0)
}

impl Editor {
    /// Makes valid the text, headers, footers, notes and comments as they will be written. `true` if
    /// there was something to mend, and so a reason to save although nothing has been edited.
    pub fn mend(&mut self) -> bool {
        let mut any = self.tree.mend(KNOWN) | std::mem::take(&mut self.moved_marks);
        for p in &mut self.others {
            let mended = p.tree.mend(KNOWN);
            p.dirty |= mended;
            any |= mended;
        }
        for i in 0..self.others.len() {
            any |= self.mend_relationships(i);
        }
        any
    }
    /// Those of a header or a note that only the document has are given to it, with the same name.
    fn mend_relationships(&mut self, i: usize) -> bool {
        let used = relationships_in(&self.others[i].tree.root);
        if used.is_empty() {
            return false;
        }
        let part = self.others[i].name.clone();
        self.q.refresh();
        let own = self.q.relationships(&part);
        let lost: Vec<String> = used.into_iter().filter(|r| !own.contains_key(r)).collect();
        if lost.is_empty() {
            return false;
        }
        let from = self.part.clone();
        self.give(&from, &part, &lost, true).is_ok_and(|v| !v.is_empty())
    }
    /// What was copied, with the relationships it uses also in the part where it goes.
    pub(super) fn carried(&mut self, c: &Clip, to: &str) -> R<Clip> {
        let mut used: Vec<String> = vec![];
        for r in c.0.iter().flat_map(relationships_in) {
            if !used.contains(&r) {
                used.push(r);
            }
        }
        self.q.refresh();
        let new = if used.is_empty() { vec![] } else { self.give(&c.1, to, &used, false)? };
        let mut v = c.0.clone();
        for e in &mut v {
            e.walk_mut(&mut |x| {
                if new.is_empty() || !x.has_attrs_of("r") {
                    return;
                }
                for (k, id) in x.attributes().into_iter().filter(|a| a.0.starts_with("r:")) {
                    if let Some(n) = new.iter().find(|n| n.0 == id) {
                        x.set_attr(&k, &n.1);
                    }
                }
                if x.plain_attr("xmlns:r").is_none() {
                    x.set_attr("xmlns:r", R_NS);
                }
            });
        }
        Ok(Clip(v, to.into(), c.2, vec![]))
    }
    /// The same with what is moved from the text of a paragraph to that of another, as from a header to the body.
    pub(super) fn take_along(&mut self, x: &mut Elem, from: u32, to: u32) -> R<()> {
        let [from, to] = [from, to].map(|p| self.part_of_id(p).map_or_else(|| self.part.clone(), |i| self.others[i].name.clone()));
        if from != to {
            let c = Clip(vec![x.clone()], from, Default::default(), vec![]);
            *x = self.carried(&c, &to)?.0.remove(0);
        }
        Ok(())
    }
    /// Copies relationships from a part to another one; the name of each there and here.
    fn give(&mut self, from: &str, to: &str, ids: &[String], same_name: bool) -> R<Vec<(String, String)>> {
        let path = ooxml::parts::rels_path;
        let Some(source) = self.q.part(&path(from)).ok().and_then(|b| Tree::read(&b).ok()) else { return Ok(vec![]) };
        let found: Vec<(&String, &Elem)> = ids.iter().filter_map(|i| Some((i, source.root.elems().find(|e| e.plain_attr("Id").as_ref() == Some(i))?))).collect();
        if found.is_empty() {
            return Ok(vec![]);
        }
        let r = path(to);
        if !self.q.exists(&r) {
            self.q.set(&r, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
        }
        let v = ooxml::parts::edit(&mut self.q, &r, |a| {
            let mut used = ooxml::parts::used_ids(&a.root);
            let pre = a.root.prefix().to_string();
            let mut v = vec![];
            for (id, e) in found {
                let new = if same_name { id.clone() } else { (1..).map(|i| format!("rId{i}")).find(|i| !used.contains(i)).unwrap_or_default() };
                let mut n = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
                for k in ["Type", "Target", "TargetMode"] {
                    if let Some(x) = e.plain_attr(k) {
                        n.set_attr(k, &x);
                    }
                }
                n.set_attr("Id", &new);
                a.root.children.push(Child::E(n));
                used.insert(new.clone());
                v.push((id.clone(), new));
            }
            Ok(v)
        })
        .map_err(err)?;
        self.q.refresh();
        Ok(v)
    }
}
