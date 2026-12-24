//! Text boxes whose text goes on in the next one: in Word the first one (`wps:txbx id`) has all
//! the text and the others (`wps:linkedTxbx id seq`) only say their place.
use super::objects::{figure, frame};
use super::*;
use std::collections::BTreeMap;

/// The largest number both attributes can have.
const MOST: u32 = 65_535;
/// Paragraphs changed at once.
const MAX_CHANGED: usize = 500;

/// What a text box can do about the text of others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BoxLinks {
    /// Its text can go on in another one.
    pub free: bool,
    /// It goes on in another one.
    pub goes_on: bool,
    /// It comes from another one.
    pub comes_from: bool,
}
/// A box of the document that is linked, or could be.
struct Shape {
    /// `wps:wsp`, its `w:drawing` and the paragraph it is in.
    id: u32,
    drawing: u32,
    p: u32,
    link: Option<BoxLink>,
    /// 0 for the body, and from there the other parts.
    part: usize,
    /// It is in the text of another one.
    inside: bool,
}
/// What a box becomes.
#[derive(Clone, Copy)]
enum Role {
    /// It has a text: its own, or that of a chain.
    First(Option<u32>),
    Next(BoxLink),
}

fn number(e: &Elem, k: &str) -> Option<u32> {
    e.attr(k)?.trim().parse().ok()
}
fn link_of(w: &Elem) -> Option<BoxLink> {
    match w.child("linkedTxbx") {
        Some(l) => Some(BoxLink { id: number(l, "id")?, seq: number(l, "seq").filter(|s| *s > 0)? }),
        None => Some(BoxLink { id: number(w.child("txbx")?, "id")?, seq: 0 }),
    }
}
/// Whether some of these have a linked box.
pub(super) fn any(v: &[Child]) -> bool {
    let mut any = false;
    for h in v {
        if let Child::E(e) = h {
            e.walk(&mut |x| any |= x.is("linkedTxbx") || x.is("txbx") && x.attr("id").is_some());
        }
    }
    any
}
fn shapes(e: &Elem, (drawing, p, part, inside): (u32, u32, usize, bool), v: &mut Vec<Shape>) {
    for x in e.elems() {
        match x.local() {
            // The same again, for old programs.
            "Fallback" => {}
            "p" => shapes(x, (drawing, x.id, part, inside), v),
            "drawing" => shapes(x, (x.id, p, part, inside), v),
            "wsp" => {
                v.push(Shape { id: x.id, drawing, p, link: link_of(x), part, inside });
                shapes(x, (drawing, p, part, true), v);
            }
            _ => shapes(x, (drawing, p, part, inside), v),
        }
    }
}
/// Without anything to read in it.
fn is_blank(w: &Elem) -> bool {
    let mut blank = true;
    let c = w.child("txbx").and_then(|t| t.child("txbxContent"));
    c.into_iter().for_each(|c| c.walk(&mut |x| blank &= !matches!(x.local(), "t" | "tab" | "br" | "drawing" | "pict" | "object" | "tbl" | "sdt" | "fldChar" | "fldSimple" | "sym" | "oMath" | "footnoteReference" | "endnoteReference")));
    blank
}

impl Editor {
    fn shapes(&self) -> Vec<Shape> {
        let mut v = vec![];
        shapes(&self.tree.root, (0, 0, 0, false), &mut v);
        for (i, o) in self.others.iter().enumerate() {
            shapes(&o.tree.root, (0, 0, i + 1, false), &mut v);
        }
        v
    }
    /// The shape of a drawing with only one.
    fn shape_of(&self, drawing: u32) -> Option<&Elem> {
        self.root(drawing).find(drawing).filter(|e| e.is("drawing")).and_then(frame).and_then(figure).filter(|f| f.is("wsp"))
    }
    /// What can be done with a box, for its menu.
    pub fn box_links(&self, drawing: u32) -> BoxLinks {
        let Some(w) = self.shape_of(drawing) else { return BoxLinks::default() };
        let text = w.child("cNvCnPr").is_none() && w.child("bodyPr").is_none_or(|b| b.child("prstTxWarp").is_none());
        let Some(l) = link_of(w).filter(|_| self.doc.linked_boxes) else { return BoxLinks { free: text, ..Default::default() } };
        let goes_on = self.shapes().iter().any(|s| s.link.is_some_and(|x| x.id == l.id && x.seq > l.seq));
        BoxLinks { free: text && !goes_on, goes_on, comes_from: l.seq > 0 }
    }
    /// The drawing that has the text a box shows: itself, or the first of its chain.
    pub(super) fn text_owner(&self, drawing: u32) -> u32 {
        let Some(l) = self.shape_of(drawing).and_then(link_of).filter(|l| l.seq > 0) else { return drawing };
        self.shapes().iter().find(|s| s.link == Some(BoxLink { seq: 0, ..l })).map_or(drawing, |s| s.drawing)
    }
    /// Whether the text of a paragraph goes from one box to the next.
    pub fn in_linked_box(&self, p: u32) -> bool {
        if !self.doc.linked_boxes {
            return false;
        }
        let r = self.root(p);
        let Some(c) = self.path(p) else { return false };
        // Only the closest box, and not in its tables.
        for k in (0..c.len()).rev() {
            match r.at_path(&c[..k]) {
                Some(x) if x.is("tbl") => return false,
                Some(x) if x.is("txbx") => return x.attr("id").is_some(),
                _ => {}
            }
        }
        false
    }

    /// Whether some box of the chain that has this paragraph is turned.
    pub(super) fn chain_turns(&self, p: u32) -> bool {
        let first = self.box_of(p);
        let all = self.shapes();
        let has = |s: &&Shape| s.link.is_some_and(|l| l.seq == 0) && self.root(s.id).find(s.id).and_then(|w| w.child("txbx")?.child("txbxContent")).is_some_and(|c| c.id == first);
        let Some(id) = all.iter().find(has).and_then(|s| s.link).map(|l| l.id) else { return false };
        all.iter().filter(|s| s.link.is_some_and(|l| l.id == id)).any(|s| {
            let at = self.root(s.id).find(s.id).and_then(|w| w.child("spPr")?.child("xfrm"));
            at.is_some_and(|x| ["rot", "flipV"].iter().any(|k| x.attr(k).is_some_and(|v| !matches!(&*v, "0" | "false"))))
        })
    }
    /// Whether two paragraphs are in the text of the same box, and not in its tables.
    pub fn same_box(&self, p: u32, q: u32) -> bool {
        match (self.root(p).path(p), self.root(q).path(q)) {
            (Some(a), Some(b)) => a.len() == b.len() && a[..a.len() - 1] == b[..b.len() - 1],
            _ => false,
        }
    }

    /// The text of the box `from` goes on in the box `to`, which has to be empty.
    pub fn link_boxes(&mut self, sel: Selection, from: u32, to: u32) -> R<Selection> {
        const NO: &str = "solo se enlazan los cuadros de texto y las formas con texto, que no estén en un grupo";
        if from == to {
            return Err("elige otro cuadro, no el mismo".into());
        }
        let (a, b) = (self.shape_of(from).ok_or(NO)?, self.shape_of(to).ok_or(NO)?);
        if [a, b].iter().any(|w| w.child("cNvCnPr").is_some() || w.child("bodyPr").is_some_and(|b| b.child("prstTxWarp").is_some())) {
            return Err(NO.into());
        }
        let blank = is_blank(b);
        let (a, b) = (a.id, b.id);
        let v = self.shapes();
        let find = |id: u32| v.iter().find(|s| s.id == id).ok_or(NO);
        let (a, b) = (find(a)?, find(b)?);
        let others = |s: &Shape| v.iter().filter(|x| x.id != s.id && s.link.is_some_and(|l| x.link.is_some_and(|x| x.id == l.id))).filter_map(|x| x.link).map(|l| l.seq).max();
        let last = others(a);
        if last.is_some_and(|n| a.link.is_some_and(|l| n > l.seq)) {
            return Err("ese cuadro ya sigue en otro: quita antes su enlace".into());
        }
        if b.link.is_some_and(|l| l.seq > 0) || others(b).is_some() {
            return Err("ese cuadro ya está enlazado con otros".into());
        }
        if !blank {
            return Err("el cuadro donde sigue el texto tiene que estar vacío".into());
        }
        if a.part != b.part || a.inside || b.inside {
            return Err("los dos cuadros tienen que estar en el mismo texto: los dos en el documento, o los dos en la misma cabecera o pie".into());
        }
        let link = match a.link.filter(|l| l.seq > 0 || last.is_some()) {
            Some(l) => BoxLink { seq: l.seq.saturating_add(1), ..l },
            None => BoxLink { id: self.new_link(&v)?, seq: 1 },
        };
        if link.seq > MOST {
            return Err("esa cadena ya tiene demasiados cuadros".into());
        }
        let mut c = vec![(b.p, b.id, Role::Next(link))];
        if link.seq == 1 {
            c.push((a.p, a.id, Role::First(Some(link.id))));
        }
        self.step(sel, false, |e| {
            e.set_roles(&c)?;
            Ok(sel)
        })
    }
    /// The text no longer goes on after this box: those that came after it are left empty, linked
    /// among them, and all the text is in the ones up to it.
    pub fn unlink_box(&mut self, sel: Selection, drawing: u32) -> R<Selection> {
        const NO: &str = "este cuadro no sigue en otro";
        let l = self.shape_of(drawing).and_then(link_of).ok_or(NO)?;
        let v = self.shapes();
        let mut chain: Vec<(BoxLink, &Shape)> = v.iter().filter_map(|s| Some((s.link.filter(|x| x.id == l.id)?, s))).collect();
        chain.light_sort_by(|a, b| a.0.seq.cmp(&b.0.seq));
        let later: Vec<&Shape> = chain.iter().filter(|x| x.0.seq > l.seq).map(|x| x.1).collect();
        if later.is_empty() {
            return Err(NO.into());
        }
        let id = if later.len() > 1 { Some(self.new_link(&v)?) } else { None };
        let mut c: Vec<(u32, u32, Role)> = vec![];
        if l.seq == 0 {
            c.extend(chain.first().map(|x| (x.1.p, x.1.id, Role::First(None))));
        }
        for (i, s) in later.iter().enumerate() {
            c.push((s.p, s.id, match (i as u32, id) {
                (0, id) => Role::First(id),
                (seq, Some(id)) => Role::Next(BoxLink { id, seq }),
                _ => Role::First(None),
            }));
        }
        self.step(sel, false, |e| {
            e.set_roles(&c)?;
            Ok(sel)
        })
    }
    /// A number for a chain that no other has.
    fn new_link(&self, v: &[Shape]) -> R<u32> {
        let used: HashSet<u32> = v.iter().filter_map(|s| s.link).map(|l| l.id).collect();
        (1..=MOST).find(|n| !used.contains(n)).ok_or_else(|| "el documento ya tiene demasiados cuadros enlazados".into())
    }
    /// Changes boxes: the paragraph of each one, its `wps:wsp` and what it becomes.
    fn set_roles(&mut self, v: &[(u32, u32, Role)]) -> R<()> {
        let mut by: BTreeMap<u32, Vec<(u32, Role)>> = BTreeMap::new();
        for (p, id, r) in v {
            by.entry(*p).or_default().push((*id, *r));
        }
        if by.len() > MAX_CHANGED {
            return Err("son demasiados cuadros enlazados para cambiarlos a la vez".into());
        }
        for (p, v) in by {
            let (parent, i, mut x) = self.place(p)?;
            for (id, role) in v {
                open_alternate(&mut x, id);
                let w = x.find_mut(id).ok_or("no se encuentra el cuadro")?;
                self.set_role(w, role);
            }
            self.set_paragraph(parent, i, x);
        }
        Ok(())
    }
    fn set_role(&mut self, w: &mut Elem, role: Role) {
        let pre = w.prefix().to_string();
        let name = |n: &str| if pre.is_empty() { n.to_string() } else { format!("{pre}:{n}") };
        let place = |w: &Elem| w.elems().find(|x| x.is("txbx") || x.is("linkedTxbx")).map(|x| x.id);
        let old = place(w).and_then(|id| w.children.iter().position(|h| matches!(h, Child::E(x) if x.id == id)));
        let at = old.or_else(|| w.children.iter().position(|h| matches!(h, Child::E(x) if x.is("bodyPr")))).unwrap_or(w.children.len());
        // A box that goes on in another does not grow with its text.
        if !matches!(role, Role::First(None)) {
            if let Some(b) = w.child_mut("bodyPr") {
                if let Some(Child::E(x)) = b.children.iter_mut().find(|h| matches!(h, Child::E(x) if x.is("spAutoFit"))) {
                    let a = x.prefix().to_string();
                    *x = self.tree.new(&if a.is_empty() { "noAutofit".into() } else { format!("{a}:noAutofit") });
                }
            }
        }
        match role {
            Role::First(id) => {
                if w.child("txbx").is_none() {
                    let mut t = self.tree.new(&name("txbx"));
                    let mut c = self.e("txbxContent", &[]);
                    c.children.push(Child::E(self.e("p", &[])));
                    t.children.push(Child::E(c));
                    w.children.splice(at..at + old.is_some() as usize, [Child::E(t)]);
                }
                if let Some(t) = w.child_mut("txbx") {
                    match id {
                        Some(id) => t.set_attr("id", &id.to_string()),
                        None => t.remove_attr("id"),
                    }
                }
            }
            Role::Next(l) => {
                let mut t = self.tree.new(&name("linkedTxbx"));
                t.set_attr("id", &l.id.to_string());
                t.set_attr("seq", &l.seq.to_string());
                w.children.splice(at..at + old.is_some() as usize, [Child::E(t)]);
            }
        }
    }

    /// Before a box is taken away: if it is the first of a chain, the next one gets its text.
    pub(super) fn hand_over(&mut self, drawing: u32) -> R<()> {
        if !self.doc.linked_boxes {
            return Ok(());
        }
        let v = self.shapes();
        let Some(l) = v.iter().find(|s| s.drawing == drawing && s.link.is_some_and(|l| l.seq == 0)).and_then(|s| s.link.map(|l| (l, s.id))) else { return Ok(()) };
        let next = v.iter().filter(|s| s.drawing != drawing && !s.inside).filter_map(|s| Some((s.link.filter(|x| x.id == l.0.id && x.seq > 0)?.seq, s))).min_by_key(|x| x.0);
        let Some((_, next)) = next else { return Ok(()) };
        let Some(text) = self.root(l.1).find(l.1).and_then(|w| w.child("txbx")).cloned() else { return Ok(()) };
        let (parent, i, mut x) = self.place(next.p)?;
        open_alternate(&mut x, next.id);
        // Both may be in the same paragraph: the old one goes later, whole.
        if let Some(h) = x.find_mut(l.1).and_then(|w| w.children.iter_mut().find(|h| matches!(h, Child::E(t) if t.is("txbx")))) {
            *h = Child::E(self.tree.new("w:txbx"));
        }
        let k = x.find_mut(next.id).and_then(|w| w.children.iter_mut().find(|h| matches!(h, Child::E(t) if t.is("linkedTxbx"))));
        *k.ok_or("no se encuentra el cuadro")? = Child::E(text);
        self.set_paragraph(parent, i, x);
        Ok(())
    }
    /// After something with linked boxes was put or taken away: what was pasted has numbers of its
    /// own, those left without the first one are boxes like any other, and the places have no gaps.
    /// Whether something had to be changed.
    pub(super) fn mend_links(&mut self) -> R<bool> {
        let v = self.shapes();
        // Those with the same number: the first ones, and the others by their place. What was
        // pasted later has higher identifiers, so the oldest of each go together.
        let mut chains: BTreeMap<u32, BTreeMap<u32, Vec<&Shape>>> = BTreeMap::new();
        for s in &v {
            if let Some(l) = s.link {
                chains.entry(l.id).or_default().entry(l.seq).or_default().push(s);
            }
        }
        let mut used: HashSet<u32> = chains.keys().copied().collect();
        let mut free = 1;
        let mut c = vec![];
        for (id, mut places) in chains {
            places.values_mut().for_each(|v| v.light_sort_by(|a, b| a.id.cmp(&b.id)));
            let copies = places.values().map(Vec::len).max().unwrap_or(0);
            let mut put: Vec<Vec<&Shape>> = vec![vec![]; copies];
            places.values().flat_map(|v| v.iter().enumerate()).for_each(|(k, s)| put[k].push(s));
            for (k, members) in put.into_iter().enumerate() {
                let first = members.first().is_some_and(|s| s.link.is_some_and(|l| l.seq == 0));
                if !first {
                    c.extend(members.iter().map(|s| (s.p, s.id, Role::First(None))));
                    continue;
                }
                let new = if k == 0 {
                    id
                } else if members.len() == 1 {
                    c.push((members[0].p, members[0].id, Role::First(None)));
                    continue;
                } else {
                    while used.contains(&free) {
                        free += 1;
                    }
                    used.insert(free);
                    c.push((members[0].p, members[0].id, Role::First(Some(free))));
                    free
                };
                for (n, s) in members.iter().enumerate().skip(1) {
                    let l = BoxLink { id: new, seq: n as u32 };
                    if s.link != Some(l) {
                        c.push((s.p, s.id, Role::Next(l)));
                    }
                }
            }
        }
        // So many are not worth the wait, nor what is not for Word any more.
        let paragraphs: HashSet<u32> = c.iter().map(|x| x.0).collect();
        if c.is_empty() || paragraphs.len() > MAX_CHANGED || free > MOST {
            return Ok(false);
        }
        self.set_roles(&c)?;
        Ok(true)
    }
}

#[cfg(test)]
#[path = "linked_tests.rs"]
mod tests;
