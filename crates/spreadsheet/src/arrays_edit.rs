//! What an edit does to the arrays of a sheet: typing on them, deleting them, moving them.
use crate::arrays::{classify, Array, Fill};
use crate::areas::{inside, intersect};
use crate::dump::CONTENT;
use crate::edit::{Content, Editor, Fills, R};
use crate::eval::Value;
use crate::recalc::{Pos, Snapshot};
use crate::{functions, Kind, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

type Item = (u32, u32, Option<Content>, Option<u16>);
/// Cells of an array of fixed size, the same that are computed.
const MAX_FIXED: u64 = 100_000;

/// The changes of a sheet once its arrays have been taken into account.
#[derive(Default)]
pub(crate) struct Folded {
    pub items: Vec<Item>,
    /// Arrays that start, end or change at a cell.
    pub sets: Vec<((u32, u32), Option<Array>)>,
    /// Arrays that something has been written on: they have to be computed again.
    pub redo: Vec<(u32, u32)>,
}
impl Sheet {
    /// Writing on an array takes its cells from it, and replacing its formula, all of them.
    pub(crate) fn fold(&self, v: Vec<Item>) -> Folded {
        let mut r = Folded::default();
        let written: HashMap<(u32, u32), bool> = v.iter().filter_map(|x| Some(((x.0, x.1), matches!(x.2.as_ref()?.array, Fills::Same)))).collect();
        let mut clear: HashSet<(u32, u32)> = HashSet::new();
        let mut again: HashSet<(u32, u32)> = HashSet::new();
        let emptied = |a: &Array, clear: &mut HashSet<(u32, u32)>| {
            clear.extend(self.in_range(a.range).map(|(f, c)| (f, c.col as u32)).filter(|p| *p != a.anchor() && !written.contains_key(p)));
        };
        for (f, c, mut x, e) in v {
            if let Some(n) = &x {
                let p = (f, c);
                if let Some(a) = self.arrays.at(f, c).filter(|a| n.array != Fills::Same && a.fill != Fill::Table) {
                    emptied(a, &mut clear);
                    r.sets.push((p, None));
                } else if let Some(a) = self.arrays.filling(f, c).filter(|a| a.is_dynamic() && written.get(&a.anchor()).is_none_or(|same| *same)) {
                    if n.formula.is_none() && n.value == Value::Empty && n.shared.is_none() {
                        // What is not there cannot be deleted.
                        x = None;
                    } else if again.insert(a.anchor()) {
                        emptied(a, &mut clear);
                        let size = (a.range.f1 - a.range.f0 + 1, a.range.c1 - a.range.c0 + 1);
                        r.sets.push((a.anchor(), Some(Array { range: Range::single(a.range.f0, a.range.c0), wanted: Some(size), ..*a })));
                        r.redo.push(a.anchor());
                    }
                }
                if let Some(n) = x.as_ref().filter(|n| n.formula.is_some()) {
                    match n.array {
                        Fills::Dynamic => r.sets.push((p, Some(Array::single(f, c)))),
                        Fills::Fixed(rows, cols) => {
                            let range = Range { f0: f, c0: c, f1: (f + rows.max(1) - 1).min(MAX_ROWS - 1), c1: (c + cols.max(1) - 1).min(MAX_COLS - 1) };
                            r.sets.push((p, Some(Array { range, fill: Fill::Fixed, ..Array::single(f, c) })));
                        }
                        _ => {}
                    }
                }
            }
            r.items.push((f, c, x, e));
        }
        r.items.extend(clear.into_iter().map(|(f, c)| (f, c, Some(Content::empty()), None)));
        r
    }
}

impl Editor {
    /// Arrays of a fixed size are changed whole or not at all.
    pub(crate) fn arrays_allowed(&self, l: &Workbook, all: &[(usize, Vec<Item>)]) -> R<()> {
        for (i, h) in l.sheets.iter().enumerate() {
            if h.arrays.is_empty() || h.arrays.iter().all(|a| a.is_dynamic()) {
                continue;
            }
            let v: HashMap<(u32, u32), Fills> = all.iter().filter(|x| x.0 == i).flat_map(|x| x.1.iter().filter_map(|x| Some(((x.0, x.1), x.2.as_ref()?.array)))).collect();
            if v.is_empty() {
                continue;
            }
            // How many cells of each one are written.
            let mut touched: HashMap<(u32, u32), (Array, usize)> = HashMap::new();
            for (f, c) in v.keys() {
                // Only their own calculation writes in the multiple operations.
                if let Some(a) = h.arrays.covering(*f, *c).filter(|a| !a.is_dynamic() && !(self.in_tables && a.fill == Fill::Table)) {
                    touched.entry(a.anchor()).or_insert((*a, 0)).1 += 1;
                }
            }
            for (a, n) in touched.values() {
                let whole = || h.in_range(a.range).filter(|(_, c)| c.kind != Kind::Blank || c.formula).all(|(f, c)| v.contains_key(&(f, c.col as u32)));
                let only_anchor = || v.get(&a.anchor()) == Some(&Fills::Same) && *n == 1;
                if a.fill == Fill::Table || !whole() && !only_anchor() {
                    return Err("Esta celda es parte de una fórmula matricial y no se puede cambiar aquí".into());
                }
            }
        }
        Ok(())
    }
    /// The array of that cell if it has a fixed range: it is edited as a whole.
    pub fn fixed_array(l: &Workbook, i: usize, f: u32, c: u32) -> Option<Range> {
        l.sheets.get(i)?.array(f, c).filter(|a| a.fill == Fill::Fixed).map(|a| a.range)
    }
    /// `{=...}`: a formula as typed that fills all of `r`, or the whole array `r` is part of.
    /// Returns the cells it takes.
    pub fn write_array(&mut self, l: &mut Workbook, i: usize, r: Range, t: &str) -> R<Range> {
        if self.is_csv() {
            return Err("Un CSV no guarda fórmulas: guárdalo como Excel para usarlas".into());
        }
        let r = l.sheets[i].arrays.iter().filter(|a| a.fill == Fill::Fixed).map(|a| a.range).find(|a| inside(r, *a)).unwrap_or(r);
        if (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 > MAX_FIXED {
            return Err("Son demasiadas celdas de una vez".into());
        }
        self.name_books(l, std::iter::once(t.trim()))?;
        let h = &l.sheets[i];
        let hit = |x: &Range| intersect(*x, r).is_some();
        if h.merged.iter().any(hit) {
            return Err("Las fórmulas matriciales no pueden ocupar celdas combinadas".into());
        }
        if !r.is_single() && h.tables.iter().any(|t| hit(&t.range)) {
            return Err("Las fórmulas matriciales de varias celdas no pueden ir en una tabla".into());
        }
        let t = t.trim();
        let t = t.strip_prefix("{=").and_then(|t| t.strip_suffix('}')).unwrap_or(t);
        let near = l.books.typed(t, &mut |_| Err("Ese libro no está en la lista".into()))?;
        let x = functions::from_local_with(near.as_deref().unwrap_or(t), &|n| l.defined(n))?;
        let array = Fills::Fixed(r.f1 - r.f0 + 1, r.c1 - r.c0 + 1);
        let mut v: Vec<Item> = h.in_range(r).map(|(f, c)| (f, c.col as u32)).filter(|p| *p != (r.f0, r.c0)).map(|(f, c)| (f, c, Some(Content::empty()), None)).collect();
        v.push((r.f0, r.c0, Some(Content { formula: Some(x), array, ..Content::empty() }), None));
        self.change(l, i, v, r)?;
        Ok(r)
    }
    /// A formula typed in a cell, ready to be written there.
    pub(crate) fn typed_formula(l: &Workbook, i: usize, f: u32, c: u32, x: String) -> Content {
        let (x, dynamic) = classify(l, i, (f, c), x);
        Content { formula: Some(x), array: if dynamic { Fills::Dynamic } else { Fills::One }, ..Content::empty() }
    }
    /// Takes their cells from the dynamic arrays that `cut` says, before the rows and columns
    /// they are on change. Returns their anchors, which have to be computed again, and the cells
    /// that lost their value: whoever reads them does too, also if they have no room later.
    pub(crate) fn fold_arrays(&mut self, l: &mut Workbook, i: usize, cut: &dyn Fn(&Range) -> bool) -> Vec<Pos> {
        let v: Vec<Array> = l.sheets[i].arrays.wide().filter(|a| a.is_dynamic() && cut(&a.range)).copied().collect();
        if v.is_empty() {
            return vec![];
        }
        let h = Arc::make_mut(&mut l.sheets[i]);
        let mut gone = vec![];
        for a in &v {
            for (f, c) in h.in_range(a.range).map(|(f, c)| (f, *c)).filter(|(f, c)| (*f, c.col as u32) != a.anchor()) {
                gone.push((f, c.col as u32, (c.style != 0).then_some(crate::Cell { kind: Kind::Blank, datum: 0, formula: false, ..c }), None));
            }
        }
        for a in &v {
            h.arrays.set(a.anchor(), Some(Array { range: Range::single(a.range.f0, a.range.c0), ..*a }));
            gone.iter().map(|x| (x.0, x.1)).chain([a.anchor()]).for_each(|p| *self.k[i].cells.entry(p).or_default() |= CONTENT);
        }
        let changed = v.iter().map(|a| a.anchor()).chain(gone.iter().map(|x| (x.0, x.1))).map(|(f, c)| (i, f, c)).collect();
        h.set_many(gone);
        changed
    }
    /// Computes the arrays that were waiting for those cells.
    pub(crate) fn unblock(&mut self, l: &mut Workbook, i: usize, r: Range) {
        let what = crate::recalc::waiting(l, &[(i, r)]);
        if !what.is_empty() {
            let g = self.take_graph(l);
            let mut every = g.affected(l, &what);
            self.graph = Some(g);
            every.extend(what);
            self.recompute(l, &every, &mut vec![]);
        }
    }
    /// Marks to be saved what changed with a calculation: an array writes its range again.
    pub(crate) fn mark_arrays(&mut self, l: &Workbook, photos: &[Snapshot]) {
        for f in photos {
            let (i, y, x) = f.pos;
            let now = l.sheets[i].arrays.at(y, x);
            if now.map(|a| (a.range, a.wanted)) != f.array.as_ref().map(|a| (a.range, a.wanted)) {
                *self.k[i].cells.entry((y, x)).or_default() |= CONTENT;
            }
        }
    }
    /// The arrays computed on opening, with what the file does not have of them.
    pub(crate) fn mark_fresh(&mut self, i: usize, h: &Sheet) {
        for p in &h.arrays.left {
            *self.k[i].cells.entry(*p).or_default() |= CONTENT;
        }
        for a in h.arrays.iter().filter(|a| a.fresh) {
            for (f, c) in h.in_range(a.range) {
                *self.k[i].cells.entry((f, c.col as u32)).or_default() |= CONTENT;
            }
        }
    }
}
