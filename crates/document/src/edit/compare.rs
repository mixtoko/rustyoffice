//! Compare and combine with another version: what the comparison needs and putting its result.
use super::*;
use crate::compare::{resolve, Op, Patch, Snapshot, NEW_ID};

impl Editor {
    /// The document as it is, to compare it on another thread while the window goes on.
    pub fn snapshot(&mut self) -> Snapshot {
        self.q.refresh();
        self.parsed_parts();
        let mut parts = vec![(self.part.clone(), self.tree.root.clone())];
        parts.extend(self.others.iter().filter(|p| matches!(p.tree.root.local(), "footnotes" | "endnotes" | "hdr" | "ftr")).map(|p| (p.name.clone(), p.tree.root.clone())));
        let rels = parts.iter().map(|p| crate::compare::rels_of(&mut self.q, &p.0)).collect();
        self.snapshot_of(parts, rels)
    }
    pub(super) fn snapshot_of(&mut self, parts: Vec<(String, Elem)>, rels: Vec<crate::compare::Rels>) -> Snapshot {
        let mut tree = |kind: &str| {
            let n = self.part_of(kind)?;
            Tree::read(&self.q.part(&n).ok()?).ok().map(|t| t.root)
        };
        Snapshot {
            parts,
            rels,
            styles: tree("styles"),
            numbering: tree("numbering"),
            names: self.q.names().map(String::from).collect(),
            next: self.tree.next_id(),
            version: self.version(),
            author: self.author.clone(),
            date: now(),
            pre: self.pre.clone(),
        }
    }
    /// Leaves the result of a comparison as tracked changes, in one step. The cursor goes to the first.
    pub fn apply_patch(&mut self, sel: Selection, p: Patch) -> R<Selection> {
        if p.version != self.version() {
            return Err("el documento ha cambiado mientras se comparaba: repítelo".into());
        }
        let r = self.put_patch_ops(sel, p, None)?;
        Ok(self.next_change(self.start(), 1).map_or(r, |s| (s.0, s.0)))
    }
    /// The only piece of a patch goes where `put` says, which tells the paragraph of the cursor.
    pub(super) fn put_patch(&mut self, sel: Selection, p: Patch, put: impl FnOnce(&mut Editor, Vec<Child>) -> R<Option<u32>>) -> R<Selection> {
        self.put_patch_ops(sel, p, Some(Box::new(put)))
    }
    #[allow(clippy::type_complexity)]
    fn put_patch_ops<'f>(&mut self, sel: Selection, p: Patch, put: Option<Box<dyn FnOnce(&mut Editor, Vec<Child>) -> R<Option<u32>> + 'f>>) -> R<Selection> {
        self.step(sel, false, |e| {
            if let Some(put) = put {
                let new = e.put_pieces(p)?;
                let target = put(e, new)?;
                e.pending.all = true;
                e.reread()?;
                let s = target.filter(|p| e.exists(TextPos { p: *p, i: 0 })).map_or(sel.1, |p| TextPos { p, i: e.len(p) });
                return Ok((s, s));
            }
            if p.accept {
                e.resolve_parts(true);
            }
            let (first, shift) = (p.ids.start, e.make_room(&p.ids));
            let mut ready = |e: &mut Editor, x: &mut Elem| e.renumber(x, first, shift);
            e.bring(p.brought, &mut ready)?;
            for mut o in e.gather(p.ops).into_iter().rev() {
                for h in &mut o.new {
                    if let Child::E(x) = h {
                        ready(e, x);
                    }
                }
                e.subst(o.parent, o.i, o.n, o.new);
            }
            e.pending.all = true;
            e.reread()?;
            let s = if e.exists(sel.1) { sel.1 } else { e.start() };
            Ok((s, s))
        })
    }
    /// Brings what a patch with only one piece needs, and gives the piece, ready to be put. In a step.
    pub(super) fn put_pieces(&mut self, p: Patch) -> R<Vec<Child>> {
        let shift = self.make_room(&p.ids);
        let mut ready = |e: &mut Editor, x: &mut Elem| e.renumber(x, p.ids.start, shift);
        self.bring(p.brought, &mut ready)?;
        let mut new = p.ops.into_iter().next().map(|o| o.new).unwrap_or_default();
        for h in &mut new {
            if let Child::E(x) = h {
                ready(self, x);
            }
        }
        Ok(new)
    }
    /// The new elements were numbered elsewhere: their identifiers may be taken by now.
    fn make_room(&mut self, ids: &std::ops::Range<u32>) -> u32 {
        let shift = self.tree.next_id().saturating_sub(ids.start);
        self.tree.skip_ids(ids.end - ids.start);
        shift
    }
    fn renumber(&mut self, x: &mut Elem, first: u32, shift: u32) {
        x.walk_mut(&mut |y| {
            if y.id >= first {
                y.id += shift;
            }
            if (matches!(y.local(), "ins" | "del") || y.local().ends_with("Change")) && y.attr("id").as_deref() == Some(NEW_ID) {
                let id = self.annotation_id();
                y.set_attr("id", &id);
            }
        })
    }
    /// With linked controls every replacement looks at the whole document: one for each container.
    fn gather(&self, v: Vec<Op>) -> Vec<Op> {
        if !self.linked {
            return v;
        }
        let mut out: Vec<Op> = vec![];
        for o in v {
            match out.last_mut().filter(|u| u.parent == o.parent && u.i + u.n <= o.i) {
                Some(u) => {
                    let end = u.i + u.n;
                    if let Some(c) = self.root(o.parent).find(o.parent) {
                        u.new.extend_from_slice(&c.children[end..o.i]);
                    }
                    u.n = o.i + o.n - u.i;
                    u.new.extend(o.new);
                }
                None => out.push(o),
            }
        }
        out
    }
    /// Styles, lists, notes and parts that the deleted text needs.
    fn bring(&mut self, b: crate::compare::Brought, ready: &mut dyn FnMut(&mut Editor, &mut Elem)) -> R<()> {
        for x in b.styles {
            let mut s = String::new();
            x.write(&mut s);
            self.insert_style(&s)?;
        }
        if !b.nums.is_empty() {
            let is_blank = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W}\"/>");
            let (part, mut a) = self.read_part("numbering", "numbering", &is_blank)?;
            for x in b.nums {
                insert(&mut a.root, x, &["numPicBullet", "abstractNum", "num", "numIdMacAtCleanup"]);
            }
            say_ours(&mut a.root);
            self.q.set(&part, a.write());
        }
        let mut kinds = vec![];
        for (name, bytes, kind) in b.parts {
            self.q.set(&name, bytes);
            if !kind.is_empty() {
                kinds.push((name, kind));
            }
        }
        // Each list is read and written once, however many they are.
        if !kinds.is_empty() {
            ooxml::parts::edit(&mut self.q, "[Content_Types].xml", |a| {
                let pre = a.root.prefix().to_string();
                for (name, kind) in kinds {
                    let mut e = a.new(&if pre.is_empty() { "Override".into() } else { format!("{pre}:Override") });
                    e.set_attr("PartName", &format!("/{name}"));
                    e.set_attr("ContentType", &kind);
                    a.root.children.push(Child::E(e));
                }
                Ok(())
            })
            .map_err(err)?;
        }
        let mut rels = std::collections::BTreeMap::<String, Vec<_>>::new();
        for r in b.rels {
            rels.entry(ooxml::parts::rels_path(&r.from)).or_default().push(r);
        }
        for (path, v) in rels {
            if !self.q.exists(&path) {
                self.q.set(&path, b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
            }
            ooxml::parts::edit(&mut self.q, &path, |a| {
                let pre = a.root.prefix().to_string();
                for r in v {
                    let mut e = a.new(&if pre.is_empty() { "Relationship".into() } else { format!("{pre}:Relationship") });
                    e.set_attr("Id", &r.id);
                    e.set_attr("Type", &r.kind);
                    e.set_attr("Target", &if r.external { r.target.clone() } else { format!("/{}", r.target) });
                    if r.external {
                        e.set_attr("TargetMode", "External");
                    }
                    a.root.children.push(Child::E(e));
                }
                Ok(())
            })
            .map_err(err)?;
        }
        for (end, mut x) in b.notes {
            let k = self.notes_part(end)?;
            ready(self, &mut x);
            let r = &self.others[k].tree.root;
            let (id, n) = (r.id, r.children.len());
            self.subst(id, n, 0, vec![Child::E(x)]);
        }
        Ok(())
    }
    /// Accepts or rejects everything in the text, the notes, the headers and the footers. Within a step.
    pub(super) fn resolve_parts(&mut self, accept: bool) {
        let mut v: Vec<Op> = vec![];
        for r in std::iter::once(&self.tree.root).chain(self.others.iter().map(|p| &p.tree.root)) {
            resolve::containers(r).into_iter().for_each(|c| v.extend(resolve::ops(c, accept)));
        }
        for o in self.gather(v).into_iter().rev() {
            self.subst(o.parent, o.i, o.n, o.new);
        }
        self.pending.all = true;
    }
}
