//! Tables on their way to OpenDocument, which only has named ranges: other programs get their look
//! as formats of the cells and their formulas with references to cells, and next to that goes how
//! both were, for the file to come back here with its tables.
use crate::edit::{err, Content, Editor, MAX_CELLS, R};
use crate::{tables, Name, Range, Table, Workbook};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

/// Where the formulas with references to tables are, for `odf::sheets::from_xlsx`.
const NOTES: &str = "rustyoffice/structured.xml";

/// Cells of all the tables and pivot tables that get their look as formats. A small file can say that a table is the
/// whole sheet; the rest of it has its style anyway, that only this program reads.
const MAX_LOOK: u64 = 2 * MAX_CELLS;

/// The workbook ready for OpenDocument. `None` if it has no tables nor pivot tables with a style, nor tracked changes,
/// nor charts that only say where their data is.
///
/// The formats that come from the style of a table say in `roBase` the one the cell had, and the
/// part `NOTES` has the formulas as they were: `s` for each sheet with an `f` for each cell, and an
/// `n` for each defined name.
pub fn for_ods(b: &[u8]) -> R<Option<Vec<u8>>> {
    for_ods_and(b).map(|x| x.0)
}
/// The same, and what is left of its tracked changes on the way.
pub fn for_ods_and(b: &[u8]) -> R<(Option<Vec<u8>>, Vec<String>)> {
    let mut q = ooxml::Package::from_bytes(b.to_vec()).map_err(err)?;
    if let Some(b) = crate::cameras::as_pictures(&mut q)? {
        let (more, mut lost) = for_ods_and(&b)?;
        lost.push(crate::cameras::STILL.into());
        return Ok((Some(more.unwrap_or(b)), lost));
    }
    let tracked = crate::changes::any(&mut q);
    let bare = crate::chart_caches::any_bare(&mut q);
    if !tracked && !bare && !q.names().any(|n| n.starts_with("xl/tables/") || n.starts_with("xl/pivottables/")) {
        return Ok((None, vec![]));
    }
    let mut l = Workbook::from_package(&mut q, &mut |_| {}).map_err(err)?;
    if bare {
        crate::chart_caches::fill_bare(&mut q, &l);
    }
    let mut lost: Vec<String> = l.warnings.iter().filter(|w| crate::changes::is_notice(w)).cloned().collect();
    crate::changes::before_ods(&mut l);
    if l.changes.is_some() && l.sheets.iter().all(|h| h.tables.is_empty() && h.pivot_looks.iter().all(Option::is_none)) {
        crate::changes::for_ods(&mut q, &l);
        return q.write().map(|b| (Some(b), lost)).map_err(err);
    }
    if l.sheets.iter().all(|h| h.tables.is_empty() && h.pivot_looks.iter().all(Option::is_none)) {
        return if bare { q.write().map(|b| (Some(b), lost)).map_err(err) } else { Ok((None, lost)) };
    }
    let mut e = Editor::from_package(q).map_err(err)?;
    // Nobody is editing a protected sheet here.
    let locked: Vec<bool> = l.sheets.iter().map(|h| h.protected).collect();
    for h in l.sheets.iter_mut().filter(|h| h.protected) {
        Arc::make_mut(h).protected = false;
    }
    let mut left = MAX_LOOK;
    // As many rows as can be changed at once.
    let mut in_steps = |r: Range, bake: &mut dyn FnMut(Range) -> R<()>| -> R<()> {
        let wide = (r.c1 - r.c0 + 1) as u64;
        let step = (MAX_CELLS / wide).max(1) as u32;
        let mut f0 = r.f0;
        while f0 <= r.f1 {
            let f1 = r.f1.min(f0.saturating_add(step - 1));
            let Some(n) = left.checked_sub((f1 - f0 + 1) as u64 * wide) else { break };
            left = n;
            bake(Range { f0, f1, ..r })?;
            f0 = f1 + 1;
        }
        Ok(())
    };
    for i in 0..l.sheets.len() {
        for k in 0..l.sheets[i].tables.len() {
            let t = l.sheets[i].tables[k].clone();
            // A style of this file does not go with it: its look stays in the cells.
            let known = t.style.as_deref().and_then(crate::table_styles::index).is_some();
            in_steps(t.range, &mut |r| e.bake(&mut l, i, &t, r, known))?;
        }
        for k in 0..l.sheets[i].pivot_looks.len() {
            let Some(p) = l.sheets[i].pivot_looks[k].clone() else { continue };
            // One that does not stay as such keeps its look as if it were of its cells.
            let stays = p.built_in && e.read_pivot(&l, i, k).is_ok();
            for r in p.zones() {
                in_steps(r, &mut |r| e.bake_look(&mut l, i, r, stays, &|f, c| p.at(f, c)))?;
            }
        }
    }
    let notes = e.untracked(|e| e.to_cells(&mut l))?;
    for (h, p) in l.sheets.iter_mut().zip(locked).filter(|x| x.1) {
        Arc::make_mut(h).protected = p;
    }
    // Nothing leads to that part, so it is not saved with the others.
    let (b, _, without) = e.bytes_or_without(&l, |_| ())?;
    if without {
        l.changes = None;
        lost.push(crate::changes::LEFT_OUT.into());
    }
    let mut q = ooxml::Package::from_bytes(b).map_err(err)?;
    q.set(NOTES, notes.into_bytes());
    crate::changes::for_ods(&mut q, &l);
    q.write().map(|b| (Some(b), lost)).map_err(err)
}

impl Editor {
    /// Writes with references to cells every formula that has some to a table; gives back those
    /// they had.
    fn to_cells(&mut self, l: &mut Workbook) -> R<String> {
        let mut o = String::from("<r>");
        let mut changes = vec![];
        let mut names: Vec<Name> = vec![];
        {
            let all: HashMap<String, (usize, &Table)> = l.sheets.iter().enumerate().flat_map(|(i, h)| h.tables.iter().map(move |t| (t.name.to_lowercase(), (i, t)))).collect();
            let cells = |i: usize, at: (u32, u32), f: &str| {
                tables::all_to_a1(f, at, &|n| {
                    if n.is_empty() {
                        return l.sheets.get(i)?.tables.iter().find(|t| t.range.contains(at.0, at.1)).map(|t| (t, None));
                    }
                    let (j, t) = all.get(&n.to_lowercase())?;
                    Some((*t, (*j != i).then(|| l.sheets[*j].name.as_str())))
                })
            };
            for (i, h) in l.sheets.iter().enumerate() {
                let mut v = vec![];
                for (row, col, _) in &h.formulas {
                    let Some(t) = h.formula(*row, *col as u32) else { continue };
                    let Some(n) = cells(i, (*row, *col as u32), &t) else { continue };
                    if v.is_empty() {
                        let _ = write!(o, "<s name=\"{}\">", crate::clip_table::escape(&h.name));
                    }
                    let _ = write!(o, "<f r=\"{row}\" c=\"{col}\">{}</f>", crate::clip_table::escape(&t));
                    v.push((*row, *col as u32, Some(Content::rewritten(n)), None));
                }
                if !v.is_empty() {
                    o.push_str("</s>");
                    changes.push((i, v));
                }
            }
            for n in l.names.iter() {
                if let Some(f) = cells(usize::MAX, (0, 0), &n.formula) {
                    let sheet = n.sheet.map(|s| format!(" s=\"{s}\"")).unwrap_or_default();
                    let _ = write!(o, "<n name=\"{}\"{sheet}>{}</n>", crate::clip_table::escape(&n.name), crate::clip_table::escape(&n.formula));
                    names.push(Name { formula: f, ..n.clone() });
                }
            }
        }
        for n in names {
            self.write_names(l, Some(&(n.name.clone(), n.sheet)), Some(&n))?;
        }
        self.put_rewritten(l, changes)?;
        o.push_str("</r>");
        Ok(o)
    }
}
