//! The controls follow the cells: when rows, columns or cells move, or a sheet changes its name,
//! so do their corners, the cell they change and the cells of their list. A control says all that
//! in up to four places (the VML drawing, its `ctrlProp`, the `controls` of the sheet and the
//! copy in its drawing) and they must all say the same.
use crate::dump::around;
use crate::edit::{err, Axis2, Editor, R};
use crate::structure::{dangling, fix, inside_strip, move_range, Op};
use crate::{Range, MAX_COLS, MAX_ROWS};
use ooxml::form_controls::{has_controls, well_formed};
use ooxml::tree::{Elem, Tree};
use std::collections::{HashMap, HashSet};

/// Where a control ends up: its columns and rows, from and to, and which of the four corners
/// lost its cell, so that its pixels say nothing any more.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Place {
    cells: [u32; 4],
    cut: [bool; 4],
}
/// How a control follows its cells, as its properties say.
#[derive(Clone, Copy, PartialEq)]
enum Follow {
    /// Stays where it is.
    Not,
    /// Moves, but keeps its size.
    Moves,
    Sizes,
}

/// Where the span `a..=b` of a control goes.
fn span(a: u32, b: u32, rows: bool, op: &Op, follow: Follow) -> ((u32, u32), (bool, bool)) {
    let max = if rows { MAX_ROWS } else { MAX_COLS } - 1;
    if rows == matches!(op, Op::Shift { axis: Axis2::Columns, .. }) {
        return ((a, b), (false, false));
    }
    let (a, b) = (a.min(max), b.clamp(a.min(max), max));
    let to = |x: u32| {
        let r = if rows { Range { f0: x, f1: x, c0: 0, c1: 0 } } else { Range { f0: 0, f1: 0, c0: x, c1: x } };
        match (move_range(r, op), op) {
            (Some(r), _) => (if rows { r.f0 } else { r.c0 }, false),
            // What comes after takes its place.
            (None, Op::Gone(v)) => (x - v.partition_point(|p| *p < x) as u32, true),
            (None, Op::Shift { en, .. }) => (*en, true),
            (None, _) => (x, false),
        }
    };
    let (first, last) = (to(a), to(b));
    if follow == Follow::Sizes && !(first.1 && last.1) {
        return ((first.0, last.0), (first.1, last.1));
    }
    ((first.0, first.0.saturating_add(b - a).min(max)), (false, false))
}
/// Where a control with these cells (column and row from, column and row to) goes.
fn place(c: [u32; 4], op: &Op, follow: Follow) -> Place {
    let still = Place { cells: c, cut: [false; 4] };
    if follow == Follow::Not {
        return still;
    }
    if op.moves() {
        let ((c0, c1), (x0, x1)) = span(c[0], c[2], false, op, follow);
        let ((f0, f1), (y0, y1)) = span(c[1], c[3], true, op, follow);
        return Place { cells: [c0, f0, c1, f1], cut: [x0, y0, x1, y1] };
    }
    let a = (c[1].min(MAX_ROWS - 1), c[0].min(MAX_COLS - 1));
    let r = Range { f0: a.0, c0: a.1, f1: c[3].clamp(a.0, MAX_ROWS - 1), c1: c[2].clamp(a.1, MAX_COLS - 1) };
    if !op.areas() || !inside_strip(r, op) {
        return still;
    }
    let to = match (move_range(r, op), op) {
        (Some(x), Op::Cells { .. }) if follow == Follow::Moves => Range { f1: (x.f0 + r.f1 - r.f0).min(MAX_ROWS - 1), c1: (x.c0 + r.c1 - r.c0).min(MAX_COLS - 1), ..x },
        (Some(x), _) => x,
        // One whose cells go away stays where they were.
        (None, Op::Cells { axis: Axis2::Rows, en, .. }) => Range { f0: *en, f1: en + r.f1 - r.f0, ..r },
        (None, Op::Cells { en, .. }) => Range { c0: *en, c1: en + r.c1 - r.c0, ..r },
        (None, _) => r,
    };
    Place { cells: [to.c0, to.f0, to.c1, to.f1], cut: [false; 4] }
}

/// Whether a mark of a VML drawing is there and does not say no.
fn marked(d: &Elem, k: &str) -> bool {
    d.child(k).is_some_and(|x| !matches!(x.text().trim(), "False" | "false" | "f" | "0"))
}
fn number(e: &Elem, k: &str) -> Option<u32> {
    e.child(k)?.text().trim().parse().ok()
}
/// Puts the `from` and the `to` of an anchor in their cells.
fn put(e: &mut Elem, p: &Place) -> bool {
    let mut changed = false;
    for (k, tag) in ["from", "to"].into_iter().enumerate() {
        let Some(x) = e.child_mut(tag) else { continue };
        for (j, (cell, pixels)) in [("col", "colOff"), ("row", "rowOff")].into_iter().enumerate() {
            let (n, cut) = (p.cells[k * 2 + j], p.cut[k * 2 + j]);
            if number(x, cell) != Some(n) {
                changed = true;
                if let Some(x) = x.child_mut(cell) {
                    x.set_text(&n.to_string());
                }
            }
            if let Some(x) = x.child_mut(pixels).filter(|_| cut) {
                changed = true;
                x.set_text("0");
            }
        }
    }
    changed
}

/// The name of the shape of a control, by its number.
pub(crate) fn shape_id(number: &str) -> String {
    format!("_x0000_s{number}")
}
/// Puts the `from` and the `to` of an anchor in some corners, with their pixels.
pub(crate) fn set_corners(e: &mut Elem, a: &[u32; 8]) {
    for (k, tag) in ["from", "to"].into_iter().enumerate() {
        let Some(x) = e.child_mut(tag) else { continue };
        for (j, cell) in ["col", "colOff", "row", "rowOff"].into_iter().enumerate() {
            let n = a[k * 4 + j] as u64 * if j % 2 == 1 { 9525 } else { 1 };
            if let Some(x) = x.child_mut(cell) {
                x.set_text(&n.to_string());
            }
        }
    }
}

/// The change that the controls of a sheet follow.
struct Change<'a> {
    /// The sheet of the controls is the one that changes.
    own: bool,
    name: &'a str,
    op: &'a Op,
    places: HashMap<String, Place>,
    changed: bool,
}
impl Change<'_> {
    fn attrs(&mut self, e: &mut Elem, keys: &[&str]) {
        for k in keys {
            if let Some(n) = e.attr(k).and_then(|t| fix(&t, self.own, self.name, self.op)) {
                e.set_attr(k, &n);
                self.changed = true;
            }
        }
    }
    /// A shape of the VML drawing.
    fn shape(&mut self, e: &mut Elem) {
        let id = e.attr("id");
        let Some(d) = e.child_mut("ClientData") else { return };
        let Some(kind) = d.attr("ObjectType").filter(|k| k != "Note") else { return };
        // The macros are not cells.
        for x in d.elems_mut().filter(|x| x.local().starts_with("Fmla") && !x.is("FmlaMacro")) {
            if let Some(n) = fix(&x.text(), self.own, self.name, self.op) {
                x.set_text(&n);
                self.changed = true;
            }
        }
        if !self.own {
            return;
        }
        // The marks say what it does not do. The option buttons in a box are its group, so it
        // grows with what is in it.
        let follow = if marked(d, "MoveWithCells") {
            Follow::Not
        } else if marked(d, "SizeWithCells") && kind != "GBox" {
            Follow::Moves
        } else {
            Follow::Sizes
        };
        let Some(x) = d.child_mut("Anchor") else { return };
        let v: Vec<i64> = x.text().split(',').filter_map(|t| t.trim().parse().ok()).collect();
        let Ok(mut v) = <[i64; 8]>::try_from(v) else { return };
        let old = [0, 2, 4, 6].map(|k| v[k].clamp(0, 1 << 20) as u32);
        let p = place(old, self.op, follow);
        for k in 0..4 {
            if p.cells[k] != old[k] {
                v[k * 2] = p.cells[k].into();
            }
            if p.cut[k] {
                v[k * 2 + 1] = 0;
            }
        }
        if p.cells != old || p.cut.contains(&true) {
            self.changed = true;
            x.set_text(&v.map(|x| x.to_string()).join(", "));
        }
        self.places.extend(id.map(|id| (id, p)));
    }
    /// What the sheet says of each control.
    fn listed(&mut self, e: &mut Elem) {
        if !e.is("control") && !e.is("oleObject") {
            return;
        }
        let id = e.attr("shapeId").map(|i| shape_id(&i));
        let Some(c) = e.elems_mut().find(|p| p.is("controlPr") || p.is("objectPr")) else { return };
        self.attrs(c, &["linkedCell", "listFillRange"]);
        let Some(a) = c.child_mut("anchor").filter(|_| self.own) else { return };
        let p = id.as_ref().and_then(|i| self.places.get(i)).copied().or_else(|| {
            let on = |k: &str| a.attr(k).is_some_and(|v| matches!(v.as_str(), "1" | "true"));
            let (from, to) = (a.child("from")?, a.child("to")?);
            let old = [number(from, "col")?, number(from, "row")?, number(to, "col")?, number(to, "row")?];
            Some(place(old, self.op, if on("sizeWithCells") { Follow::Sizes } else if on("moveWithCells") { Follow::Moves } else { Follow::Not }))
        });
        let Some(p) = p else { return };
        self.changed |= put(a, &p);
        self.places.extend(id.map(|id| (id, p)));
    }
    /// The copy of a control that the drawing of the sheet has.
    fn drawn(&mut self, e: &mut Elem) {
        if !e.is("twoCellAnchor") {
            return;
        }
        let mut id = None;
        e.walk(&mut |x| {
            if x.is("compatExt") {
                id = x.attr("spid");
            }
        });
        if let Some(p) = id.and_then(|i| self.places.get(&i).copied()) {
            self.changed |= put(e, &p);
        }
    }
}

impl Editor {
    /// The controls of all the sheets after a change in sheet `i`, called `name`. Returns whether
    /// anything of them changes; without `set`, it only looks.
    pub(crate) fn carry_controls(&mut self, i: usize, name: &str, op: &Op, set: bool) -> R<bool> {
        let mut changes = false;
        // A broken file may have a thousand sheets that are the same part: once is enough.
        let mut seen: HashSet<&String> = HashSet::new();
        for (j, part) in self.parts.iter().enumerate() {
            let own = j == i;
            if !own && *part == self.parts[i] || !seen.insert(part) {
                continue;
            }
            if own && matches!(op, Op::Remove { .. }) {
                continue;
            }
            let q = &mut self.package;
            let own_parts = dangling(q, part, "ctrlProp");
            let mut c = Change { own, name, op, places: HashMap::new(), changed: false };
            // An object has its place there too.
            let listed = !own_parts.is_empty() || own && q.relationships(part).values().any(|r| matches!(r.kind.as_str(), "package" | "oleObject"));
            let mut any = listed;
            let mut keep = |q: &mut ooxml::Package, c: &mut Change, p: &str, b: Vec<u8>| {
                if std::mem::take(&mut c.changed) {
                    changes = true;
                    if set {
                        q.set(p, b);
                    }
                }
            };
            for p in dangling(q, part, "vmlDrawing") {
                let Ok(b) = q.part(&p) else { continue };
                if !has_controls(&b) {
                    continue;
                }
                any = true;
                let mut a = Tree::read(&well_formed(b)).map_err(|_| "La hoja tiene controles que RustyOffice no sabe mover")?;
                a.root.walk_mut(&mut |e| {
                    if e.is("shape") {
                        c.shape(e);
                    }
                });
                keep(q, &mut c, &p, a.write());
            }
            if !any {
                continue;
            }
            for p in &own_parts {
                let Ok(b) = q.part(p) else { continue };
                let mut a = Tree::read(&b).map_err(|_| "La hoja tiene controles que RustyOffice no sabe mover")?;
                c.attrs(&mut a.root, &["fmlaLink", "fmlaRange", "fmlaGroup", "fmlaTxbx"]);
                keep(q, &mut c, p, a.write());
            }
            if listed {
                let s = crate::chunks::text(&q.part(part).map_err(err)?).map_err(err)?;
                let (n, ()) = around(
                    &s,
                    |a, _| {
                        a.root.walk_mut(&mut |e| c.listed(e));
                        Ok(())
                    },
                    |f, _, o| {
                        o.push_str(f);
                        Ok(())
                    },
                )
                .map_err(err)?;
                keep(q, &mut c, part, n.into_bytes());
            }
            if own && !c.places.is_empty() {
                for p in dangling(q, part, "drawing") {
                    let b = q.part(&p).map_err(err)?;
                    if !b.windows(9).any(|w| w == b"compatExt") {
                        continue;
                    }
                    let mut a = Tree::read(&b).map_err(err)?;
                    a.root.walk_mut(&mut |e| c.drawn(e));
                    keep(q, &mut c, &p, a.write());
                }
            }
        }
        Ok(changes)
    }
}

#[cfg(test)]
#[path = "controls_move_tests.rs"]
pub(crate) mod tests;
