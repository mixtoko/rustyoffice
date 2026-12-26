//! The documents inside this one (`w:altChunk`) whose text becomes its own.
use super::*;
use crate::alt_chunk::{read, Left};
use crate::compare::{rels_of, run, Patch, Snapshot, Task};

impl Editor {
    /// Those of the text of the document, in order, by their element and their relationship.
    fn chunk_places(&self) -> Vec<(u32, String)> {
        let mut v = vec![];
        self.tree.root.walk(&mut |x| {
            if let Some(r) = x.is("altChunk").then(|| x.attr("id")).flatten() {
                v.push((x.id, r));
            }
        });
        v
    }
    /// A document with nothing else has where to write after them.
    pub(super) fn room_after_chunks(&mut self) {
        let Some(body) = self.tree.root.child("body") else { return };
        let (mut any, mut chunk) = (false, false);
        body.walk(&mut |x| {
            any |= x.is("p");
            chunk |= x.is("altChunk");
        });
        if chunk && !any {
            let at = body.children.iter().position(|h| matches!(h, Child::E(x) if x.is("sectPr"))).unwrap_or(body.children.len());
            let p = self.e("p", &[]);
            if let Some(b) = self.tree.root.child_mut("body") {
                b.children.insert(at, Child::E(p));
            }
        }
    }
    /// The text of all of them, with its styles, lists, pictures and notes, takes their place. Those
    /// that are not understood stay as they are. It gives how many it was.
    pub fn dissolve_chunks(&mut self, sel: Selection) -> R<(Selection, usize)> {
        self.dissolve_within(sel, &Left::to_dissolve(), true)
    }
    /// The same to give it to who does not know them: of one with others inside that are not understood, its
    /// text goes without them.
    pub(crate) fn dissolve_what_is_seen(&mut self, sel: Selection) -> R<(Selection, usize)> {
        self.dissolve_within(sel, &Left::to_dissolve(), false)
    }
    /// `whole`: one that would lose something of what it has inside stays as it is.
    fn dissolve_within(&mut self, sel: Selection, left: &Left, whole: bool) -> R<(Selection, usize)> {
        let rels = self.q.relationships(&self.part);
        let places = self.chunk_places();
        let mut n = 0;
        // All in a step, that reads the document only once.
        let s = self.step(sel, false, |e| {
            let mut last = None;
            for (id, r) in places {
                let Some(part) = rels.get(&r).filter(|r| !r.external).map(|r| r.target.clone()) else { continue };
                let Some(p) = e.brought(&part, left, whole) else { continue };
                let new = e.put_pieces(p)?;
                let (parent, i, _) = e.place(id)?;
                last = new.iter().find_map(|h| if let Child::E(y) = h { y.is("p").then_some(y.id) } else { None }).or(last);
                e.subst(parent, i, 1, new);
                n += 1;
            }
            if n == 0 {
                return Err("no hay contenido incrustado que se entienda".into());
            }
            e.pending.all = true;
            e.reread()?;
            let s = last.filter(|p| e.exists(TextPos { p: *p, i: 0 })).map_or(sel.1, |p| TextPos { p, i: e.len(p) });
            Ok((s, s))
        })?;
        Ok((s, n))
    }
    /// The text of one, ready to be put here. `None` if it is not understood or there is no room for all of it.
    fn brought(&mut self, part: &str, left: &Left, whole: bool) -> Option<Patch> {
        let (c, inner) = read(&mut self.q, part, left)?;
        let mut inside = Editor::from_package(left.package(c.bytes).ok()?).ok()?;
        if inside.doc.alt_chunks {
            let at = inside.start();
            let _ = inside.dissolve_within((at, at), &inner, whole);
            if whole && !inside.chunk_places().is_empty() {
                return None;
            }
        }
        let b = inside.bytes().ok()?;
        drop(inside);
        let here = self.shell(left)?;
        run(here, left.package(b.into()).ok()?, Task::Insert).ok().filter(|_| !left.is_spent())
    }
    /// What there is to know of the document to put something in it, without its text: asked for with each
    /// one, it is taken from what is left.
    fn shell(&mut self, left: &Left) -> Option<Snapshot> {
        self.q.refresh();
        self.write_parts();
        let mut root = self.tree.root.childless();
        root.children = vec![Child::E(self.tree.root.child("body")?.childless())];
        let mut parts = vec![(self.part.clone(), root)];
        let mut rels = vec![rels_of(&mut self.q, &self.part)];
        let mut all = rels[0].len() + self.q.names().count();
        for p in self.others.iter().filter(|p| matches!(p.tree.root.local(), "footnotes" | "endnotes" | "hdr" | "ftr")) {
            let mut root = p.tree.root.childless();
            if !matches!(p.tree.root.local(), "hdr" | "ftr") {
                root.children = p.tree.root.elems().map(|x| Child::E(x.childless())).collect();
            }
            all += 1 + root.children.len();
            parts.push((p.name.clone(), root));
            rels.push(Default::default());
        }
        for k in ["styles", "numbering"] {
            if let Some(b) = self.part_of(k).and_then(|n| self.q.part(&n).ok()) {
                left.take_text(&b).then_some(())?;
            }
        }
        left.take_elements(all).then(|| self.snapshot_of(parts, rels))
    }
}
