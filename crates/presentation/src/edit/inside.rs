//! Editing a group from inside: while one is entered, every change to the shapes of its slide
//! goes to the group's own (`Tree::scope`).
//!
//! The shapes of an entered group are written in slide measurements, so that they are moved,
//! sized and drawn as any other. That does not change how the group looks and is no step by
//! itself: `raw` keeps the state as it was until the first real change takes it as its past.
use super::*;
use stroke::{carry_out, reconnect, set_xf, xf_of, Xf};

pub(super) struct Inside {
    /// Part of the slide it is in: slides move, their parts do not.
    part: String,
    /// The groups entered, the outer one first.
    path: Vec<u32>,
    raw: Option<State>,
}

/// Its shapes are in the measurements of what surrounds it.
fn plain(g: &Elem) -> bool {
    let Some(x) = xfrm_of(g) else { return false };
    let same = |a: &str, b: &str, k: [&str; 2]| match (x.child(a), x.child(b)) {
        (Some(a), Some(b)) => k.iter().all(|k| a.attr(k).is_some() && a.attr(k) == b.attr(k)),
        _ => false,
    };
    let f = xf_of(g).unwrap_or_default();
    f.rot == 0. && !f.fh && !f.fv && same("off", "chOff", ["x", "y"]) && same("ext", "chExt", ["cx", "cy"])
}
fn places(g: &Elem) -> Vec<(u32, Option<Xf>)> {
    g.elems().filter(|e| is_shape(e)).map(|e| (e.id, xf_of(e))).collect()
}
fn is_shape(e: &Elem) -> bool {
    matches!(e.local(), "sp" | "cxnSp" | "pic" | "grpSp" | "graphicFrame" | "AlternateContent" | "contentPart")
}
/// Box around the shapes of a group.
fn bounds(g: &Elem) -> Option<[f32; 4]> {
    let b = g.elems().filter_map(xf_of).map(|x| x.bounding_box()).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |m, c| [m[0].min(c[0]), m[1].min(c[1]), m[2].max(c[0] + c[2]), m[3].max(c[1] + c[3])]);
    (b[0] <= b[2]).then(|| [b[0], b[1], b[2] - b[0], b[3] - b[1]])
}
/// The frame of the entered group, around its shapes and in their measurements.
fn frame(x: &mut Tree, pa: &str) {
    let Some((b, pp, own)) = scoped(x).and_then(|g| Some((bounds(g)?, g.prefix().to_string(), g.child("grpSpPr").cloned()))) else { return };
    // Only its place is needed, not a copy of all it has.
    let mut g = x.new(&format!("{pp}:grpSp"));
    g.children.extend(own.map(Child::E));
    set_frame(x, &mut g, b, pa);
    let Some(pr) = g.children.pop() else { return };
    if let Some(d) = scoped_mut(x) {
        match d.children.iter_mut().find(|h| matches!(h, Child::E(e) if e.is("grpSpPr"))) {
            Some(h) => *h = pr,
            None => d.children.insert(1.min(d.children.len()), pr),
        }
    }
}
/// Puts a group in a box, with its shapes in the measurements of what surrounds it.
pub(super) fn set_frame(x: &mut Tree, g: &mut Elem, b: [f32; 4], pa: &str) {
    set_xf(x, g, Xf { x: b[0], y: b[1], w: b[2], h: b[3], ..Default::default() }, pa);
    let Some(f) = g.child_mut("grpSpPr").and_then(|p| p.child_mut("xfrm")) else { return };
    for (k, names) in [("chOff", ["x", "y"]), ("chExt", ["cx", "cy"])] {
        if f.child(k).is_none() {
            let e = x.new(&format!("{pa}:{k}"));
            f.children.push(Child::E(e));
        }
        let c = f.child_mut(k).expect("added");
        c.set_attr(names[0], &emu(if k == "chOff" { b[0] } else { b[2] }));
        c.set_attr(names[1], &emu(if k == "chOff" { b[1] } else { b[3] }));
    }
}

impl Editor {
    /// Enters a group of slide `i`, or one of those of the group being edited.
    pub fn enter_group(&mut self, i: usize, id: u32) -> R<()> {
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        if !scoped(&self.xml(i)?.0).is_some_and(|t| t.elems().any(|e| e.id == id && e.is("grpSp") && e.elems().any(is_shape))) {
            return Err("no es un grupo".into());
        }
        self.close_group();
        let mut path = self.inside.as_ref().filter(|d| d.part == part).map_or(vec![], |d| d.path.clone());
        path.push(id);
        self.go_inside(part, path);
        Ok(())
    }
    /// Enters the groups that hold a shape of slide `i`, and goes out of any other.
    pub fn reach(&mut self, i: usize, id: u32) -> R<()> {
        fn path(e: &Elem, id: u32) -> Option<Vec<u32>> {
            e.elems().find_map(|f| match f.id == id {
                true => Some(vec![]),
                false if f.is("grpSp") => path(f, id).map(|mut p| {
                    p.insert(0, f.id);
                    p
                }),
                false => None,
            })
        }
        let way = tree_of(&self.xml(i)?.0.root).and_then(|t| path(t, id)).unwrap_or_default();
        if self.inside_of().map_or(way.is_empty(), |d| d == (i, &way[..])) {
            return Ok(());
        }
        let part = self.d(i).ok_or("no existe esa diapositiva")?.part.clone();
        self.close_group();
        self.go_inside(part, way);
        Ok(())
    }
    /// Goes out of the group being edited, to the one that holds it or to the slide. Returns it.
    pub fn leave_group(&mut self) -> Option<u32> {
        let d = self.inside.as_ref()?;
        let (part, mut path) = (d.part.clone(), d.path.clone());
        let id = path.pop();
        self.close_group();
        self.go_inside(part, path);
        id
    }
    /// Goes out of every group.
    pub fn leave_groups(&mut self) {
        if let Some(d) = &self.inside {
            let part = d.part.clone();
            self.close_group();
            self.go_inside(part, vec![]);
        }
    }
    /// The slide and the groups being edited, the outer one first.
    pub fn inside_of(&self) -> Option<(usize, &[u32])> {
        let d = self.inside.as_ref()?;
        Some((self.place_of(&d.part)?, &d.path))
    }
    fn place_of(&self, part: &str) -> Option<usize> {
        let k = self.state.slides.iter().position(|s| s.part == part);
        k.or_else(|| self.state.masters.iter().position(|s| s.part == part).map(|k| MASTER + k))
    }
    fn go_inside(&mut self, part: String, path: Vec<u32>) {
        if let Some(raw) = self.raw_state() {
            self.state = raw;
        }
        self.inside = (!path.is_empty()).then_some(Inside { part, path, raw: None });
        self.sync_scope();
    }
    /// The state before entering, when nothing was changed since.
    pub(super) fn raw_state(&mut self) -> Option<State> {
        self.inside.as_mut()?.raw.take()
    }
    /// Another state is in place: the group being edited is entered in it too, as far as it is there.
    pub(super) fn sync_scope(&mut self) {
        let part = self.inside.as_ref().map(|d| d.part.clone());
        for s in self.state.slides.iter_mut().chain(&mut self.state.masters) {
            if s.x.as_ref().is_some_and(|x| !x.0.scope.is_empty()) && Some(&s.part) != part.as_ref() {
                let s = Arc::make_mut(s);
                s.show = self.next_version;
                self.next_version += 1;
                s.x.as_mut().expect("loaded").0.scope.clear();
            }
        }
        let Some(mut d) = self.inside.take() else { return };
        let Some(i) = self.place_of(&d.part).filter(|i| self.load(*i).is_ok()) else { return };
        let before = self.state.clone();
        let version = self.next_version;
        self.next_version += 1;
        let s = Arc::make_mut(self.d_mut(i));
        s.show = version;
        let x = &mut s.x.as_mut().expect("loaded").0;
        let mut changed = false;
        let pa = prefix(&mut x.root, A, "a");
        x.scope.clear();
        for id in std::mem::take(&mut d.path) {
            let Some(g) = scoped(x).and_then(|t| t.elems().find(|e| e.id == id && e.is("grpSp"))) else { break };
            let rest = if plain(g) { None } else { Some(g.clone()) };
            x.scope.push(id);
            if let Some(g) = rest {
                let mut own = carry_out(x, g, &pa).into_iter();
                if let Some(t) = scoped_mut(x) {
                    // The same shapes in the same order: each in its place among what else there is.
                    for h in &mut t.children {
                        if matches!(h, Child::E(e) if is_shape(e) && !e.is("contentPart")) {
                            if let Some(n) = own.next() {
                                *h = Child::E(n);
                            }
                        }
                    }
                }
                frame(x, &pa);
                changed = true;
            }
        }
        d.path = x.scope.clone();
        s.changed |= changed;
        if !d.path.is_empty() {
            d.raw = changed.then_some(before);
            self.inside = Some(d);
        }
    }
    /// After a change: the frames of the groups entered are around their shapes again, and a group
    /// left with none goes away.
    pub(super) fn fit_groups(&mut self, before: &State) {
        let Some(d) = &self.inside else { return };
        let Some(i) = self.place_of(&d.part) else {
            self.inside = None;
            return;
        };
        let old = before.slides.iter().chain(&before.masters).find(|s| s.part == d.part);
        let now = self.d(i).expect("found");
        if old.is_some_and(|o| Arc::ptr_eq(o, now)) {
            return;
        }
        let of = |s: &Arc<Slide>| s.x.as_ref().and_then(|x| scoped(&x.0)).map(places);
        let place = of(now);
        if place.is_some() && place == old.and_then(of) {
            return;
        }
        let x = &mut Arc::make_mut(self.d_mut(i)).x.as_mut().expect("loaded").0;
        let pa = prefix(&mut x.root, A, "a");
        let mut path = x.scope.clone();
        while !x.scope.is_empty() {
            match scoped(x).map(|g| g.elems().any(is_shape)) {
                Some(true) => frame(x, &pa),
                empty => {
                    path = x.scope.clone();
                    let id = path.pop();
                    if empty.is_some() {
                        x.scope.pop();
                        if let Some(t) = scoped_mut(x) {
                            let gone = crate::animation::ids_of(t, &[id.unwrap_or(0)]);
                            t.children.retain(|h| !matches!(h, Child::E(e) if Some(e.id) == id));
                            crate::animation::prune(&mut x.root, &gone);
                        }
                        // Connectors out here can follow what moved.
                        reconnect(x);
                        continue;
                    }
                }
            }
            x.scope.pop();
            reconnect(x);
        }
        x.scope = path.clone();
        if let Some(d) = &mut self.inside {
            d.path = path;
        }
        if self.inside.as_ref().is_some_and(|d| d.path.is_empty()) {
            self.inside = None;
        }
    }
}

#[cfg(test)]
#[path = "inside_tests.rs"]
mod tests;
