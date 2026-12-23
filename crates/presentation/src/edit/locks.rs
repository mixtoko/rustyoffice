//! Shapes whose place or size is protected (`a:spLocks` and the like, with `noMove` and
//! `noResize`). What would change them refuses, for all of what is chosen at once, and says why.
use super::*;
use crate::is_true;
use ooxml::xml::Node;

/// What of a shape cannot be changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lock {
    pub place: bool,
    pub size: bool,
}
impl Lock {
    pub fn any(&self) -> bool {
        self.place || self.size
    }
}
/// The non-visual properties that hold the locks of each kind of shape, and their element.
fn holder(kind: &str) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        "sp" => ("cNvSpPr", "spLocks"),
        "pic" => ("cNvPicPr", "picLocks"),
        "cxnSp" => ("cNvCxnSpPr", "cxnSpLocks"),
        "grpSp" => ("cNvGrpSpPr", "grpSpLocks"),
        "graphicFrame" => ("cNvGraphicFramePr", "graphicFrameLocks"),
        _ => return None,
    })
}
/// That of a shape as it was read.
pub(crate) fn of_node(s: &Node) -> Lock {
    let s = if s.is("AlternateContent") { s.children.first().and_then(|c| c.children.first()).unwrap_or(s) } else { s };
    let Some((h, l)) = holder(&s.name) else { return Lock::default() };
    let l = s.children.first().and_then(|n| n.child(h)?.child(l));
    let on = |k: &str| l.is_some_and(|l| is_true(l.attr(k)));
    Lock { place: on("noMove"), size: on("noResize") }
}
fn of_elem(s: &Elem) -> Lock {
    let Some((h, l)) = holder(s.local()) else { return Lock::default() };
    let l = s.elems().find(|e| e.local().starts_with("nv")).and_then(|n| n.child(h)?.child(l));
    let on = |k: &str| l.is_some_and(|l| is_true(l.attr(k).as_deref()));
    Lock { place: on("noMove"), size: on("noResize") }
}
/// Sets or takes away locks of a shape; `values` has the attribute of each one.
pub(super) fn put(x: &mut Tree, s: &mut Elem, pa: &str, values: &[(&str, bool)]) {
    let Some((h, l)) = holder(s.local()) else { return };
    let Some(c) = s.elems_mut().find(|e| e.local().starts_with("nv")).and_then(|n| n.child_mut(h)) else { return };
    if c.child(l).is_none() {
        if values.iter().all(|v| !v.1) {
            return;
        }
        let e = x.new(&format!("{pa}:{l}"));
        c.children.insert(0, Child::E(e));
    }
    let Some(e) = c.child_mut(l) else { return };
    for (k, on) in values {
        if *on {
            e.set_attr(k, "1");
        } else {
            e.remove_attr(k);
        }
    }
}

impl Editor {
    /// Protects the place or the size of these shapes, or no longer; `None` leaves it as it is.
    pub fn set_lock(&mut self, i: usize, ids: &[u32], place: Option<bool>, size: Option<bool>) -> R<()> {
        let values: Vec<(&str, bool)> = [("noMove", place), ("noResize", size)].into_iter().filter_map(|(k, v)| Some((k, v?))).collect();
        self.put_locks(i, ids, &values)
    }
    pub(super) fn put_locks(&mut self, i: usize, ids: &[u32], values: &[(&str, bool)]) -> R<()> {
        self.make(None, |e| {
            let x = e.touch(i)?;
            let pa = prefix(&mut x.0.root, A, "a");
            for id in ids {
                let mut f = Self::shape_mut(&mut x.0, *id)?.clone();
                for s in sites_mut(&mut f) {
                    put(&mut x.0, s, &pa, values);
                }
                *Self::shape_mut(&mut x.0, *id)? = f;
            }
            Ok(())
        })
    }
    /// What is protected of each of these shapes.
    fn locks(&mut self, i: usize, ids: &[u32]) -> R<Vec<(u32, Lock)>> {
        let ids: HashSet<u32> = ids.iter().copied().collect();
        let x = &self.xml(i)?.0;
        let Some(t) = scoped(x) else { return Ok(vec![]) };
        let lock = |e: &Elem| match e.is("AlternateContent") {
            true => e.elems().filter_map(|c| c.elems().next()).map(of_elem).find(Lock::any).unwrap_or_default(),
            false => of_elem(e),
        };
        Ok(t.elems().filter(|e| ids.contains(&e.id)).map(|e| (e.id, lock(e))).filter(|l| l.1.any()).collect())
    }
    /// Refuses if any of these shapes cannot be moved.
    pub(super) fn free_to_move(&mut self, i: usize, ids: &[u32]) -> R<()> {
        if self.locks(i, ids)?.iter().any(|l| l.1.place) { Err(HELD.into()) } else { Ok(()) }
    }
    /// Refuses if any of these shapes has something protected: turning, cutting up or joining
    /// changes both its place and its size.
    pub(super) fn free(&mut self, i: usize, ids: &[u32]) -> R<()> {
        match self.locks(i, ids)?.first() {
            Some((_, l)) => Err(if l.place { HELD } else { SIZED }.into()),
            None => Ok(()),
        }
    }
    /// Refuses if one of these boxes changes what its shape has protected.
    pub(super) fn free_for(&mut self, i: usize, boxes: &[(u32, [f32; 4])]) -> R<()> {
        let ids: Vec<u32> = boxes.iter().map(|b| b.0).collect();
        for (id, l) in self.locks(i, &ids)? {
            let now = self.site_of(i, id).map(|s| s.0);
            for (_, b) in boxes.iter().filter(|b| b.0 == id) {
                let same = |k: usize| now.is_some_and(|n| (n[k] - b[k]).abs() < 0.02);
                if l.place && !(same(0) && same(1)) {
                    return Err(HELD.into());
                }
                if l.size && !(same(2) && same(3)) {
                    return Err(SIZED.into());
                }
            }
        }
        Ok(())
    }
}
pub const HELD: &str = "la posición está protegida: se quita en Posición, tamaño y efectos (F4)";
pub const SIZED: &str = "el tamaño está protegido: se quita en Posición, tamaño y efectos (F4)";

#[cfg(test)]
mod tests {
    use super::*;

    fn lock_of(e: &mut Editor, id: u32) -> Lock {
        e.draw(0, &mut Fonts::default()).unwrap().1.iter().find(|s| s.id == id).unwrap().lock
    }

    #[test]
    fn what_is_protected_stays() {
        let mut e = Editor::blank_drawing();
        let a = e.insert_shape(0, 0, [100., 100., 80., 60.]).unwrap();
        let b = e.insert_shape(0, 2, [300., 100., 80., 60.]).unwrap();
        e.set_lock(0, &[a], Some(true), None).unwrap();
        assert_eq!(lock_of(&mut e, a), Lock { place: true, size: false });
        let steps = e.done.len();
        // Neither alone nor with others: nothing moves by half.
        for r in [
            e.set_boxes(0, &[(b, [310., 100., 80., 60.]), (a, [110., 100., 80., 60.])]),
            e.delete_shapes(0, &[b, a]),
            e.rotate_shapes(0, &[(a, [100., 100., 80., 60.], 30.)]),
            e.flip_shapes(0, &[a], true),
            e.group_shapes(0, &[(a, [100., 100., 80., 60.]), (b, [300., 100., 80., 60.])]).map(|_| ()),
            e.combine_shapes(0, &[a, b], crate::boolean::BoolOp::Merge).map(|_| ()),
            e.same_size(0, &[b, a], true, true),
        ] {
            assert_eq!(r.unwrap_err(), HELD);
        }
        assert_eq!(e.done.len(), steps);
        // Its size can still change, in place; what is not protected moves.
        e.set_boxes(0, &[(a, [100., 100., 90., 60.])]).unwrap();
        e.set_lock(0, &[a], Some(false), Some(true)).unwrap();
        e.set_boxes(0, &[(a, [10., 100., 90., 60.])]).unwrap();
        assert_eq!(e.set_boxes(0, &[(a, [10., 100., 91., 60.])]).unwrap_err(), SIZED);
        // A copy keeps it, and goes where it is put.
        let c = e.duplicate_shapes(0, &[(a, [10., 100., 90., 60.], 0.)], 1, (20., 20.), 0.).unwrap();
        assert!(lock_of(&mut e, c[0]).size);
        e.set_lock(0, &[a], None, Some(false)).unwrap();
        e.delete_shapes(0, &[a]).unwrap();
        e.undo(false);
        e.undo(false);
        assert!(lock_of(&mut e, a).size);
    }
    #[test]
    fn every_kind_of_object_has_its_own() {
        let mut e = Editor::blank();
        let boxes = [[100., 100., 80., 60.], [300., 100., 80., 60.]];
        let a = e.insert_shape(0, 0, boxes[0]).unwrap();
        let b = e.insert_shape(0, 2, boxes[1]).unwrap();
        let line = e.insert_line(0, (10., 10.), (90., 50.), ["none", "none"], [None, None]).unwrap();
        let table = e.insert_table(0, 2, 2).unwrap();
        let g = e.group_shapes(0, &[(a, boxes[0]), (b, boxes[1])]).unwrap();
        for id in [line, table, g] {
            e.set_lock(0, &[id], Some(true), Some(true)).unwrap();
        }
        let b = e.bytes().unwrap();
        let mut e2 = Editor::new(b).unwrap();
        let v = e2.draw(0, &mut Fonts::default()).unwrap().1;
        assert_eq!(v.iter().filter(|s| s.lock == Lock { place: true, size: true }).count(), 3);
        let g = v.iter().find(|s| s.group).unwrap().id;
        assert_eq!(e2.ungroup(0, g).unwrap_err(), HELD);
        let l = v.iter().find(|s| s.line).unwrap().id;
        assert_eq!(e2.set_ends(0, l, (0., 0.), (9., 9.), [None, None]).unwrap_err(), HELD);
    }
}
