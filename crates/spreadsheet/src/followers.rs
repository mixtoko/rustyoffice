//! What names cells without being in the part of a sheet: the shapes whose text is that of a cell, the source of the
//! pivot tables, the formulas of the columns of a table and the cells that a query asks for.
use crate::edit::{err, Editor, R};
use crate::structure::{dangling, fix, has_formula, move_range, Op};
use crate::Range;
use ooxml::tree::{Elem, Tree};

/// Where a range that is said by itself, next to the name of its sheet, ends up. `None` if it goes away.
pub(crate) fn source_after(r: Range, op: &Op) -> Option<Range> {
    match op {
        Op::Send { de, df, dc, .. } if crate::areas::inside(r, *de) => move_range(r, &Op::Move { de: *de, df: *df, dc: *dc, areas: false }),
        _ => move_range(r, op),
    }
}
/// Changes the cells and the sheet that `e` says in `ref` and `sheet`, if they are of the sheet `name`. Returns
/// whether it did. What goes away is left without cells.
pub(crate) fn fix_source(e: &mut Elem, own: bool, name: &str, op: &Op) -> bool {
    if !e.attr("sheet").map_or(own, |s| s.eq_ignore_ascii_case(name)) {
        return false;
    }
    match op {
        Op::Rename(n) if e.attr("sheet").is_some() => {
            e.set_attr("sheet", n);
            return true;
        }
        Op::Rename(_) | Op::Remove { .. } => return false,
        _ => {}
    }
    let Some(r) = e.attr("ref").and_then(|r| Range::read(&r)) else { return false };
    let now = source_after(r, op);
    match op {
        Op::Send { de, to, .. } if crate::areas::inside(r, *de) => e.set_attr("sheet", to),
        _ if now == Some(r) => return false,
        _ => {}
    }
    e.set_attr("ref", &now.map(|r| r.a1()).unwrap_or_default());
    true
}
/// Some shape of a drawing shows a cell.
pub(crate) fn shows_cells(b: &[u8]) -> bool {
    const KEY: &[u8] = b"textlink=";
    memchr::memmem::find_iter(b, KEY).any(|k| b.get(k + KEY.len()).zip(b.get(k + KEY.len() + 1)).is_some_and(|(q, x)| q != x))
}

impl Editor {
    /// The shapes whose text is that of a cell, after a change in sheet `i`, called `name`. Returns whether any of
    /// them changes; without `set`, it only looks.
    pub(crate) fn carry_texts(&mut self, i: usize, name: &str, op: &Op, set: bool) -> R<bool> {
        let own = dangling(&mut self.package, &self.parts[i], "drawing");
        let q = &mut self.package;
        // Also those that are drawn on a chart.
        let all: Vec<String> = q.names().filter(|n| n.starts_with("xl/drawings/") && n.ends_with(".xml")).map(String::from).collect();
        let mut any = false;
        for p in all {
            let own = own.iter().any(|d| d.trim_start_matches('/').eq_ignore_ascii_case(&p));
            if own && matches!(op, Op::Remove { .. }) || !q.shared(&p).is_ok_and(|b| shows_cells(&b)) {
                continue;
            }
            let mut a = Tree::read(&q.part(&p).map_err(err)?).map_err(err)?;
            let mut changed = false;
            a.root.walk_mut(&mut |e| {
                if let Some(n) = e.attr("textlink").filter(|t| !t.is_empty()).and_then(|t| fix(&t, own, name, op)) {
                    e.set_attr("textlink", &n);
                    changed = true;
                }
            });
            if changed && set {
                q.set(&p, a.write());
            }
            any |= changed;
        }
        Ok(any)
    }
    /// Whether a pivot table, a column of a table or a query uses what is going to be moved.
    pub(crate) fn parts_use(&mut self, i: usize, name: &str, op: &Op) -> R<bool> {
        let own = dangling(&mut self.package, &self.parts[i], "table");
        let q = &mut self.package;
        let all: Vec<String> = q.names().filter(|n| n.starts_with("xl/tables/") || n.starts_with("xl/pivotcache/pivotcachedefinition") || *n == "xl/connections.xml").map(String::from).collect();
        for p in all {
            let b = q.shared(&p).map_err(err)?;
            let mut found = false;
            if p.starts_with("xl/pivotcache/") {
                // The rest of it may be as big as the data.
                const KEY: &[u8] = b"worksheetSource";
                let tag = memchr::memmem::find(&b, KEY).and_then(|k| Some(&b[k..k + memchr::memchr(b'>', &b[k..])?]));
                let tag = tag.map(|t| format!("<{}/>", String::from_utf8_lossy(t).trim_end_matches('/')));
                found = tag.and_then(|t| Tree::read(t.as_bytes()).ok()).is_some_and(|mut a| fix_source(&mut a.root, false, name, op));
            } else if memchr::memmem::find(&b, if p.starts_with("xl/tables/") { &b"Formula"[..] } else { b"cell=" }).is_some() {
                let own = own.iter().any(|t| t.trim_start_matches('/').eq_ignore_ascii_case(&p));
                Tree::read(&b).map_err(err)?.root.walk(&mut |e| {
                    let t = if has_formula(e) { Some(e.text()) } else { e.attr("cell").filter(|_| e.is("parameter")) };
                    found |= t.is_some_and(|t| fix(&t, own, name, op).is_some());
                });
            }
            if found {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
#[path = "followers_tests.rs"]
mod tests;
