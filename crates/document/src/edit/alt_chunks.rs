//! The documents inside this one (`w:altChunk`) whose text becomes its own.
use super::*;
use crate::alt_chunk::{read, Left};
use crate::compare::{run, Task};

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
        self.dissolve_within(sel, &Left::default())
    }
    fn dissolve_within(&mut self, sel: Selection, left: &Left) -> R<(Selection, usize)> {
        let rels = self.q.relationships(&self.part);
        let mut ready = vec![];
        for (id, r) in self.chunk_places() {
            let Some(part) = rels.get(&r).filter(|r| !r.external).map(|r| r.target.clone()) else { continue };
            let Some((c, left)) = read(&mut self.q, &part, left) else { continue };
            let Ok(mut inside) = crate::alt_chunk::package(c.bytes).map_err(|e| e.to_string()).and_then(Editor::from_package) else { continue };
            if inside.doc.alt_chunks {
                let at = inside.start();
                let _ = inside.dissolve_within((at, at), &left);
            }
            if let Ok(b) = inside.bytes() {
                ready.push((id, b));
            }
        }
        let n = ready.len();
        if n == 0 {
            return Err("no hay contenido incrustado que se entienda".into());
        }
        let s = self.as_one(|e| {
            let mut at = sel;
            for (id, b) in ready {
                let other = crate::alt_chunk::package(b.into()).map_err(|e| e.to_string())?;
                let p = run(e.snapshot(), other, Task::Insert)?;
                at = e.put_patch(at, p, |e, new| {
                    let (parent, i, _) = e.place(id)?;
                    let target = new.iter().find_map(|h| if let Child::E(y) = h { y.is("p").then_some(y.id) } else { None });
                    e.subst(parent, i, 1, new);
                    Ok(target)
                })?;
            }
            Ok(at)
        })?;
        Ok((s, n))
    }
}
