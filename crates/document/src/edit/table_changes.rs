//! With the changes tracked, the columns, the widths and the looks of a table; and what of it is
//! accepted or rejected alone.
use super::changes::Blank;
use super::*;
use crate::compare::table_cells::{self, cells, rows};

/// What a paragraph of a table is in besides its own changes: a row, or a column of cells, inserted
/// or deleted, with whether it is the first paragraph of it; and, if it is the first one of a table
/// whose properties have changed, that table.
#[derive(Clone, Copy, Default)]
pub(super) struct Around {
    pub whole: Option<(Blank, bool)>,
    /// Who inserted and who deleted that row or column: what others did in it is apart.
    pub who: [u64; 2],
    pub table: Option<u32>,
}
/// Something to tell an author from the others.
pub(super) fn who(mark: Option<&Elem>) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    mark.and_then(|m| m.attr("author")).hash(&mut h);
    h.finish()
}
/// Those of a changed row or cell.
pub(super) fn authors(x: &Elem) -> [u64; 2] {
    let marks: Vec<&Elem> = if x.is("tr") { x.child("trPr").into_iter().flat_map(|q| q.elems()).filter(|m| changes::is_rev(m)).collect() } else { table_cells::mark(x).into_iter().collect() };
    let of = |del: bool| marks.iter().copied().find(|m| resolve::deletes(m) == del).or(marks.first().copied());
    [who(of(false)), who(of(true))]
}
/// Settles what somebody inserted, or deleted, in a row or a cell that stays; not what others did.
pub(super) fn settle_those(e: &mut Elem, by: u64, del: bool) {
    let theirs = |x: &Elem| (changes::is_rev(x) || table_cells::is_mark(x)) && resolve::deletes(x) == del && who(Some(x)) == by;
    let mut v = Vec::with_capacity(e.children.len());
    let marks = matches!(e.local(), "trPr" | "rPr" | "tcPr");
    for h in std::mem::take(&mut e.children) {
        match h {
            Child::E(x) if theirs(&x) && marks => {}
            Child::E(mut x) if theirs(&x) => {
                if del {
                    x.children.iter_mut().for_each(|h| if let Child::E(y) = h { resolve::undelete(y) });
                }
                settle_those(&mut x, by, del);
                v.append(&mut x.children);
            }
            Child::E(mut x) => {
                settle_those(&mut x, by, del);
                v.push(Child::E(x));
            }
            h => v.push(h),
        }
    }
    e.children = v;
}
fn first_paragraph(e: &Elem) -> Option<u32> {
    e.elems().find_map(|x| if x.is("p") { Some(x.id) } else { first_paragraph(x) })
}
pub(super) fn is_changed_row(e: &Elem) -> bool {
    e.is("tr") && e.child("trPr").is_some_and(|t| t.elems().any(changes::is_rev))
}
/// The properties of a table that are a change of their own: not with a column still to accept,
/// which settles the widths that changed for it.
pub(super) fn changed_table(t: &Elem) -> Option<&Elem> {
    if !t.is("tbl") || rows(t).any(|r| cells(r).any(|c| table_cells::mark(c).is_some())) {
        return None;
    }
    table_cells::change_of(t)
}

impl Editor {
    pub(super) fn changed_around(&self, p: u32) -> Around {
        let mut a = Around::default();
        if !self.doc.has_changes || !self.in_table(p) {
            return a;
        }
        let r = self.root(p);
        let Some(c) = r.path(p) else { return a };
        let up: Vec<&Elem> = (0..c.len()).rev().filter_map(|k| r.at_path(&c[..k])).collect();
        // From the outside in: what is in it is apart if it is of another author, as in the list.
        for (k, x) in up.iter().enumerate().rev() {
            let new = |a: &Around, x: &Elem| a.whole.is_none() || authors(x).iter().any(|w| !a.who.contains(w));
            if is_changed_row(x) && new(&a, x) {
                a.whole = Some((Blank::Row(x.id), first_paragraph(x) == Some(p)));
                a.who = authors(x);
            }
            if x.is("tc") && table_cells::mark(x).is_some() && new(&a, x) {
                let of = up[k..].iter().find(|t| t.is("tbl")).and_then(|t| table_cells::columns(t).into_iter().find(|v| v.contains(&x.id)));
                if let Some(v) = of {
                    a.whole = Some((Blank::Column(v[0]), v[0] == x.id && first_paragraph(x) == Some(p)));
                    a.who = authors(x);
                }
            }
            if a.table.is_none() && x.is("tbl") && first_paragraph(x) == Some(p) && changed_table(x).is_some() {
                a.table = Some(x.id);
            }
        }
        a
    }
    /// Accepts or rejects a column, or the properties of a table.
    pub(super) fn resolve_in_table(&mut self, b: Blank, accept: bool) -> R<()> {
        let id = match b {
            Blank::Column(id) | Blank::Table(id) => id,
            _ => return Ok(()),
        };
        let root = self.root(id);
        let c = root.path(id).ok_or("no se encuentra la tabla")?;
        let k = (0..=c.len()).rev().find(|k| root.at_path(&c[..*k]).is_some_and(|x| x.is("tbl"))).ok_or("no se encuentra la tabla")?;
        let mut t = root.at_path(&c[..k]).ok_or("no se encuentra la tabla")?.clone();
        if let Blank::Table(_) = b {
            table_cells::resolve_properties(&mut t, accept);
        } else {
            let ids: HashSet<u32> = table_cells::columns(&t).into_iter().find(|v| v.contains(&id)).ok_or("no se encuentra la tabla")?.into_iter().collect();
            let marks: HashMap<u32, (u64, bool)> = rows(&t).flat_map(cells).filter(|c| ids.contains(&c.id)).filter_map(|c| table_cells::mark(c).map(|m| (c.id, (who(Some(m)), resolve::deletes(m))))).collect();
            table_cells::resolve_cells(&mut t, accept, Some(&ids));
            for x in t.elems_mut().filter(|x| x.is("tr")).flat_map(|r| r.elems_mut()) {
                if let Some((by, del)) = marks.get(&x.id) {
                    settle_those(x, *by, *del);
                }
            }
            t.children.retain(|h| !matches!(h, Child::E(r) if r.is("tr") && !r.elems().any(|x| matches!(x.local(), "tc" | "sdt" | "customXml"))));
            if rows(&t).next().is_none() && !t.elems().any(|x| matches!(x.local(), "sdt" | "customXml")) {
                self.change_elem(t.id, None);
                return Ok(());
            }
        }
        self.change_elem(t.id, Some(t));
        Ok(())
    }
    fn is_own_cell(&self, c: &Elem) -> bool {
        c.child("tcPr").and_then(|q| q.child("cellIns")).is_some_and(|m| self.is_own(m))
    }
    /// A cell that is new, with what it holds.
    pub(super) fn mark_cell(&mut self, c: &mut Elem) {
        clear_changes(c);
        self.mark_cells(c);
        let w = self.rev_mark("cellIns");
        self.tcpr_mut(c).children.push(Child::E(w));
    }
    /// Leaves struck out the cells of these columns of the grid. `false` if all of them are new, and
    /// there is nothing to leave. With a cell across them, only their text: of the cells LibreOffice
    /// would take that one too on accepting. Once it is gone, there is nothing to leave either.
    pub(super) fn strike_columns(&mut self, table: &mut Elem, (a, b): (usize, usize)) -> bool {
        let inside = |r: &Elem| -> Vec<u32> { cells(r).zip(table_cells::places(r)).filter(|(_, p)| a <= p.0 && p.1 <= b).map(|(c, _)| c.id).collect() };
        if rows(table).all(|r| self.is_own_row(r) || cells(r).filter(|c| inside(r).contains(&c.id)).all(|c| self.is_own_cell(c))) {
            return false;
        }
        let across = rows(table).any(|r| table_cells::places(r).iter().any(|p| (p.0 < a || b < p.1) && p.0 < b && a < p.1));
        if across {
            let holds = |c: &Elem| c.elems().any(|x| if x.is("p") { !resolve::is_empty(x) } else { !x.is("tcPr") });
            if !rows(table).any(|r| cells(r).filter(|c| inside(r).contains(&c.id)).any(holds)) {
                return false;
            }
        }
        for r in table.elems_mut().filter(|x| x.is("tr")) {
            let ids = inside(r);
            if !across && !ids.is_empty() && ids.len() == cells(r).count() {
                self.strike_one(r, false);
                continue;
            }
            for c in r.elems_mut().filter(|c| ids.contains(&c.id)) {
                self.strike_cell(c);
                if across || c.child("tcPr").is_some_and(|q| q.child("cellDel").is_some()) {
                    continue;
                }
                let w = self.rev_mark("cellDel");
                let q = self.tcpr_mut(c);
                let k = q.children.iter().position(|h| matches!(h, Child::E(x) if x.is("tcPrChange"))).unwrap_or(q.children.len());
                q.children.insert(k, Child::E(w));
            }
        }
        true
    }
    /// Says how the properties of a table, its rows and its cells were, if they are others now.
    pub(super) fn note_table(&mut self, was: &Elem, now: &mut Elem) {
        // Of a new one there is nothing to say.
        if !self.doc.track_changes || rows(now).all(|r| self.is_own_row(r)) {
            return;
        }
        self.note_part(was, now, "tblPr");
        let grid = |t: &Elem| t.child("tblGrid").cloned();
        let widths = |g: &Elem| -> Vec<Option<String>> { g.elems().filter(|x| x.is("gridCol")).map(|x| x.attr("w")).collect() };
        if let (Some(mut old), Some(new)) = (grid(was), now.child_mut("tblGrid")) {
            if new.child("tblGridChange").is_none() && widths(&old) != widths(new) {
                old.remove("tblGridChange");
                let id = self.annotation_id();
                let mut c = self.e("tblGridChange", &[("id", &id)]);
                c.children.push(Child::E(self.tree.copy(&old)));
                new.children.push(Child::E(c));
            }
        }
        let before: HashMap<u32, &Elem> = rows(was).flat_map(|r| std::iter::once(r).chain(cells(r))).map(|x| (x.id, x)).collect();
        for r in now.elems_mut().filter(|x| x.is("tr")) {
            let Some(old) = before.get(&r.id).filter(|_| !self.is_own_row(r)) else { continue };
            self.note_part(old, r, "trPr");
            self.note_part(old, r, "tblPrEx");
            for c in r.elems_mut().filter(|x| x.is("tc")) {
                if let Some(old) = before.get(&c.id).filter(|_| !self.is_own_cell(c)) {
                    self.note_part(old, c, "tcPr");
                    // Those in it get narrower or wider with it.
                    for x in c.elems_mut().filter(|x| x.is("tbl")) {
                        if let Some(old) = old.elems().find(|y| y.id == x.id) {
                            self.note_table(old, x);
                        }
                    }
                }
            }
        }
    }
    fn note_part(&mut self, was: &Elem, now: &mut Elem, name: &str) {
        // Most of a table is as it was.
        let says = |e: &Elem| {
            let mut s = String::new();
            e.child(name).into_iter().for_each(|x| x.write(&mut s));
            s
        };
        if says(was) == says(now) {
            return;
        }
        let empty = self.e(name, &[]);
        if let Some(q) = now.child_mut(name) {
            self.note_format(q, was.child(name).cloned().unwrap_or(empty));
        }
    }
}
