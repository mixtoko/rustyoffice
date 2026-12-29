//! Blocks of cells: a selection that starts in one cell of a table and ends in another is every
//! cell between them, whole, by the grid. Formatting, deleting, copying and merging go over it.
use super::table_grid::places;
use super::table_layout::{cells, rows};
use super::*;

/// Paragraphs of each cell, in each row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellBlock {
    pub rows: Vec<Vec<Vec<u32>>>,
    /// Columns of the grid it covers.
    from: usize,
    to: usize,
}
impl CellBlock {
    pub(super) fn columns(&self) -> (usize, usize) {
        (self.from, self.to)
    }
    pub fn paragraphs(&self) -> impl Iterator<Item = u32> + '_ {
        self.rows.iter().flatten().flatten().copied()
    }
}
/// What a menu selects around the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TablePart {
    Cell,
    Row,
    Column,
    Table,
}

fn shared_columns(x: (usize, usize), from: usize, to: usize) -> usize {
    x.1.min(to).saturating_sub(x.0.max(from))
}

impl Editor {
    /// The cells between two paragraphs, if they are in different cells of a table.
    pub fn cell_block(&self, a: u32, b: u32) -> Option<CellBlock> {
        if a == b || self.part_of_id(a) != self.part_of_id(b) {
            return None;
        }
        let r = self.root(a);
        let (ca, cb) = (r.path(a)?, r.path(b)?);
        let same = ca.iter().zip(&cb).take_while(|x| x.0 == x.1).count();
        // What the two have in common, from the inside out: a cell first means the same cell.
        let depth = (0..=same).rev().find(|k| r.at_path(&ca[..*k]).is_some_and(|x| x.is("tbl") || x.is("tc") || x.is("txbxContent")))?;
        let t = r.at_path(&ca[..depth]).filter(|x| x.is("tbl"))?;
        let place = |c: &[usize]| {
            let f = t.at_path(&c[depth..depth + 1]).filter(|f| f.is("tr"))?;
            let h = *c.get(depth + 1)?;
            let n = f.children.get(..h)?.iter().filter(|x| matches!(x, Child::E(x) if x.is("tc"))).count();
            matches!(f.children.get(h), Some(Child::E(x)) if x.is("tc")).then(|| places(f).get(n).copied())?.map(|p| (c[depth], p))
        };
        let ((ra, pa), (rb, pb)) = (place(&ca)?, place(&cb)?);
        let (from, to) = (pa.0.min(pb.0), pa.1.max(pb.1));
        let known = |c: &Elem| {
            let mut v = vec![];
            c.walk(&mut |x| {
                if x.is("p") && self.order.contains_key(&x.id) {
                    v.push(x.id);
                }
            });
            v
        };
        let rows = rows(t).filter(|(k, _)| (ra.min(rb)..=ra.max(rb)).contains(k));
        let rows = rows.map(|(_, f)| places(f).into_iter().zip(cells(f)).filter(|(p, _)| shared_columns(*p, from, to) > 0).map(|(_, c)| known(c)).collect()).collect();
        Some(CellBlock { rows, from, to })
    }
    /// A selection in order; between cells of a table, from the start of the first one to the
    /// end of the last one.
    pub(super) fn reach(&self, s: Selection) -> Selection {
        let s = self.normalized(s);
        let Some(k) = self.cell_block(s.0.p, s.1.p) else { return s };
        let at = |p: &u32| self.order.get(p).copied();
        match (k.paragraphs().min_by_key(at), k.paragraphs().max_by_key(at)) {
            (Some(a), Some(b)) => (TextPos { p: a, i: 0 }, TextPos { p: b, i: self.len(b) }),
            _ => s,
        }
    }
    /// Selects a part of the table around a place.
    pub fn select_cells(&self, at: u32, part: TablePart) -> R<Selection> {
        let t = self.in_table_of(at)?;
        let row = |k: usize| if let Child::E(f) = &t.table.children[k] { places(f).into_iter().zip(cells(f)).collect() } else { vec![] };
        let here = row(t.row);
        let (place, cell) = *here.get(t.cell).ok_or("celda no válida")?;
        let all: Vec<usize> = rows(&t.table).map(|x| x.0).collect();
        let ends = |a: &Elem, b: &Elem| {
            let texts = |c: &Elem| {
                let mut v = vec![];
                c.walk(&mut |x| if x.is("p") && self.order.contains_key(&x.id) { v.push(x.id) });
                v
            };
            let (a, b) = (*texts(a).first()?, *texts(b).last()?);
            Some((TextPos { p: a, i: 0 }, TextPos { p: b, i: self.len(b) }))
        };
        let s = match part {
            TablePart::Cell => ends(cell, cell),
            TablePart::Row => here.first().zip(here.last()).and_then(|(a, b)| ends(a.1, b.1)),
            // A title across the table does not bring the other columns.
            TablePart::Column => {
                let v: Vec<&Elem> = all.iter().filter_map(|k| row(*k).into_iter().find(|c| c.0 == place).map(|c| c.1)).collect();
                v.first().zip(v.last()).and_then(|(a, b)| ends(a, b))
            }
            TablePart::Table => {
                let (a, b) = (all.first().map(|k| row(*k)).unwrap_or_default(), all.last().map(|k| row(*k)).unwrap_or_default());
                a.first().zip(b.last()).and_then(|(a, b)| ends(a.1, b.1))
            }
        };
        s.ok_or_else(|| "celda no válida".into())
    }
    /// What selecting everything takes in a table: first the text of the cell, then the table.
    /// `None` if it is all chosen already, or some of it is outside.
    pub fn select_wider(&self, (a, b): Selection) -> Option<Selection> {
        if !self.same_table(a.p, b.p) {
            return None;
        }
        let covers = |n: &Selection| (*n == (a, b) || *n == (b, a)) || n.0 == n.1;
        let cell = self.select_cells(b.p, TablePart::Cell).ok().filter(|n| self.same_cell(a.p, b.p) && !covers(n));
        cell.or_else(|| self.select_cells(b.p, TablePart::Table).ok().filter(|n| !covers(n)))
    }
    /// The last paragraph of each cell with another at its right: a tab goes after it, not a line.
    pub fn cell_ends(&self) -> std::collections::HashSet<u32> {
        let mut v = std::collections::HashSet::new();
        self.tree.root.walk(&mut |f| {
            if !f.is("tr") {
                return;
            }
            let n = cells(f).count();
            for c in cells(f).take(n.saturating_sub(1)) {
                let mut last = None;
                c.walk(&mut |x| {
                    if x.is("p") && self.order.contains_key(&x.id) {
                        last = Some(x.id);
                    }
                });
                v.extend(last);
            }
        });
        v
    }
    /// Text of the chosen cells: tabs between cells and a line for each row.
    pub fn cells_text(&self, sel: Selection) -> Option<String> {
        let k = self.cell_block(sel.0.p, sel.1.p)?;
        let cell = |c: &Vec<u32>| c.iter().map(|p| self.logical(*p).replace('\u{fffc}', "")).collect::<Vec<_>>().join("\n");
        Some(k.rows.iter().map(|f| f.iter().map(cell).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n"))
    }
    /// The chosen cells as a table of their own.
    pub(super) fn copy_cells(&self, sel: Selection) -> Option<Clip> {
        let (a, b) = self.normalized(sel);
        let k = self.cell_block(a.p, b.p)?;
        let t = self.in_common_table(&k)?;
        let first = k.rows.first()?.iter().flatten().next()?;
        let from = rows(t).position(|(_, f)| f.find(*first).is_some())?;
        let mut n = t.childless();
        n.children.extend(t.child("tblPr").cloned().map(Child::E));
        if let Some(g) = t.child("tblGrid") {
            let mut x = g.childless();
            x.children = g.elems().filter(|c| c.is("gridCol")).skip(k.from).take(k.to - k.from).cloned().map(Child::E).collect();
            n.children.push(Child::E(x));
        }
        for (j, (_, f)) in rows(t).skip(from).take(k.rows.len()).enumerate() {
            let mut r = f.childless();
            let mut pr = f.child("trPr").cloned();
            if let Some(p) = &mut pr {
                for x in ["gridBefore", "gridAfter", "wBefore", "wAfter"] {
                    p.remove(x);
                }
            }
            r.children.extend(pr.map(Child::E));
            for (p, c) in places(f).into_iter().zip(cells(f)) {
                let w = shared_columns(p, k.from, k.to);
                if w == 0 {
                    continue;
                }
                let mut c = c.clone();
                if let Some(q) = c.child_mut("tcPr") {
                    // Merged with something that is not copied.
                    if j == 0 && q.child("vMerge").is_some_and(|m| m.attr("val").as_deref() != Some("restart")) {
                        q.remove("vMerge");
                    }
                    if w == 1 {
                        q.remove("gridSpan");
                    } else if let Some(g) = q.child_mut("gridSpan") {
                        let name = format!("{}:val", g.prefix());
                        g.set_attr(&name, &w.to_string());
                    }
                }
                r.children.push(Child::E(c));
            }
            n.children.push(Child::E(r));
        }
        n.remove("tblPrEx");
        Some(Clip(vec![n], self.part_at(sel.0.p), false, vec![]))
    }
    /// The table a block is in.
    fn in_common_table(&self, k: &CellBlock) -> Option<&Elem> {
        let (a, b) = (k.paragraphs().next()?, k.paragraphs().last()?);
        let r = self.root(a);
        let (ca, cb) = (r.path(a)?, r.path(b)?);
        let same = ca.iter().zip(&cb).take_while(|x| x.0 == x.1).count();
        (0..=same).rev().find_map(|n| r.at_path(&ca[..n]).filter(|x| x.is("tbl")))
    }
    /// Pastes copied cells: over the ones from the cursor on, or as a new table.
    pub(super) fn paste_cells(&mut self, sel: Selection, clip: &Elem) -> R<Selection> {
        let at = self.reach(sel).0;
        let Ok(t) = self.in_table_of(at.p) else {
            return self.step(sel, false, |e| {
                let a = e.delete_for_blocks(sel)?;
                e.reread()?;
                let a = e.at_the_start(a);
                let mut n = e.tree.copy(clip);
                e.make_own(std::slice::from_mut(&mut n), a.p)?;
                if e.doc.track_changes {
                    e.mark_pasted(std::slice::from_mut(&mut n), false);
                }
                let mut target = None;
                n.walk(&mut |x| if target.is_none() && x.is("p") { target = Some(x.id) });
                let f = e.fonts(a.p);
                let (pp, i, mut x) = e.place(a.p)?;
                if a.i == 0 {
                    e.subst(pp, i, 0, vec![Child::E(n)]);
                } else {
                    let line = e.line_of(a.p);
                    let start = e.all_struck_before(&f, a.i);
                    let mut end = e.split_at_pos(&mut x, &f, a.i);
                    e.as_what_follows(&mut x);
                    let format = x.child("pPr").cloned();
                    if e.doc.track_changes {
                        // The end of the paragraph before a table cannot go: if it was already at
                        // its end, what is new is the empty one after the table.
                        let next = e.root(pp).find(pp).and_then(|q| q.children[i + 1..].iter().find_map(|h| if let Child::E(y) = h { Some(y.is("p")) } else { None }));
                        let plain = resolve::mark_change(&end).is_none() && end.child("pPr").is_none_or(|q| q.child("sectPr").is_none());
                        if next == Some(true) && plain && resolve::is_empty(&end) {
                            e.mark_paragraph(&mut end, "ins");
                        } else {
                            e.mark_paragraph(&mut x, "ins");
                        }
                    }
                    e.touched.insert(x.id);
                    e.subst(pp, i, 1, vec![Child::E(x), Child::E(n), Child::E(end)]);
                    if !start {
                        e.line_as(sel, &line, format)?;
                    }
                }
                e.near(sel.0, target)
            });
        };
        let whole = |t: &Elem| rows(t).filter_map(|(_, f)| places(f).last().map(|p| p.1)).max().unwrap_or(0);
        let from = match &t.table.children[t.row] {
            Child::E(f) => places(f).get(t.cell).map_or(0, |p| p.0),
            _ => 0,
        };
        if from + whole(clip) > whole(&t.table) {
            return Err("lo copiado tiene más columnas de las que quedan en la tabla".into());
        }
        self.step(sel, false, |e| {
            let (parent, i, mut table, row) = (t.parent, t.i, t.table, t.row);
            let mut target = None;
            let mut k = row;
            let mut fresh = vec![];
            let mut own = e.tree.copy(clip);
            e.make_own(std::slice::from_mut(&mut own), at.p)?;
            for (_, source) in rows(&own) {
                // Past the last row, new ones like it.
                while !matches!(table.children.get(k), Some(Child::E(f)) if f.is("tr")) {
                    if k < table.children.len() {
                        k += 1;
                        continue;
                    }
                    let Some((_, last)) = rows(&table).last() else { return Err("fila no válida".into()) };
                    let last = last.clone();
                    fresh.push(table.children.len());
                    let mut f = last.childless();
                    f.remove_attr("paraId");
                    f.remove_attr("textId");
                    f.children.extend(last.child("trPr").map(|p| Child::E(e.tree.copy(p))));
                    for c in cells(&last) {
                        let c = e.empty_cell(c);
                        f.children.push(Child::E(c));
                    }
                    clear_changes(&mut f);
                    f.id = e.tree.new_id();
                    table.children.push(Child::E(f));
                }
                let Child::E(f) = &mut table.children[k] else { continue };
                let here = places(f);
                for (p, c) in places(source).into_iter().zip(cells(source)) {
                    let Some(j) = here.iter().position(|q| q.0 <= from + p.0 && from + p.0 < q.1) else { continue };
                    let Some(x) = f.elems_mut().filter(|x| x.is("tc")).nth(j) else { continue };
                    let new = c.children.iter().filter(|h| !matches!(h, Child::E(y) if y.is("tcPr"))).cloned().collect();
                    if fresh.contains(&k) {
                        x.children.retain(|h| matches!(h, Child::E(y) if y.is("tcPr")));
                        x.children.extend::<Vec<Child>>(new);
                    } else {
                        e.put_in_cell(x, new);
                    }
                    target = target.or(x.child("p").map(|p| p.id));
                }
                k += 1;
            }
            let fresh = if e.doc.track_changes { fresh } else { vec![] };
            for k in fresh {
                if let Child::E(f) = &mut table.children[k] {
                    e.mark_row(f);
                }
            }
            e.subst(parent, i, 1, vec![Child::E(table)]);
            e.near(sel.0, target)
        })
    }
    /// Merges a block of cells of several rows and columns.
    pub(super) fn merge_block(&mut self, sel: Selection) -> R<Selection> {
        let (a, b) = self.normalized(sel);
        let k = self.cell_block(a.p, b.p).ok_or("elige celdas de una misma tabla")?;
        let t = self.in_common_table(&k).ok_or("elige celdas de una misma tabla")?;
        let first = |c: &Vec<u32>| c.first().copied();
        let ends: Option<Vec<(u32, u32)>> = k.rows.iter().map(|f| Some((f.first().and_then(first)?, f.last().and_then(first)?))).collect();
        let ends = ends.filter(|v| !v.is_empty()).ok_or("las filas no tienen esa celda")?;
        let square = ends.iter().all(|(a, _)| {
            rows(t).find(|(_, f)| f.find(*a).is_some()).is_some_and(|(_, f)| {
                let v: Vec<_> = places(f).into_iter().filter(|p| shared_columns(*p, k.from, k.to) > 0).collect();
                v.first().is_some_and(|x| x.0 == k.from) && v.last().is_some_and(|x| x.1 == k.to)
            })
        });
        if !square {
            return Err("las celdas elegidas no forman un rectángulo".into());
        }
        let merge = |e: &mut Self| {
            for (a, b) in ends.iter().filter(|x| x.0 != x.1) {
                e.merge_cells((TextPos { p: *a, i: 0 }, TextPos { p: *b, i: 0 }))?;
            }
            let (a, b) = (ends[0].0, ends[ends.len() - 1].0);
            if ends.iter().any(|x| e.column_of(x.0) != e.column_of(a)) {
                return Err("las filas no tienen esa celda".into());
            }
            e.merge_cells((TextPos { p: a, i: 0 }, TextPos { p: b, i: 0 }))
        };
        if !self.doc.track_changes {
            return self.as_one(merge);
        }
        // All of it is a single change.
        let was = t.clone();
        self.as_one(|e| {
            e.doc.track_changes = false;
            let s = merge(e);
            e.doc.track_changes = true;
            let s = s?;
            e.step(s, false, |e| {
                let (parent, i, table) = e.table_at(s.1.p)?;
                let (table, ids) = e.note_rows(was, table, s.1.p)?;
                let s = e.in_copy(s.1, &ids);
                e.subst(parent, i, 1, vec![Child::E(table)]);
                Ok((s, s))
            })
        })
    }
    /// Several rows or columns at once, after the cursor or before it.
    pub fn insert_many(&mut self, cur: TextPos, column: bool, after: bool, n: usize) -> R<Selection> {
        self.as_one(|e| {
            let mut s = (cur, cur);
            for _ in 0..n.clamp(1, 500) {
                s = match (after, column) {
                    (true, c) => e.table(cur, c, false)?,
                    (false, c) => e.table_before(cur, c)?,
                };
            }
            Ok(s)
        })
    }
    /// Widths for the chosen columns so that their text needs no more lines than it has to.
    /// `needed` is what each column of the grid would like, `widths` what they have now.
    pub fn fit_columns(&mut self, sel: Selection, widths: &[f32], needed: &[f32]) -> R<Selection> {
        let k = self.cell_block(sel.0.p, sel.1.p);
        self.fit_some(sel, k.map_or((0, widths.len()), |k| (k.from, k.to)), widths, needed)
    }
    /// The same for the columns from one to another, whatever is chosen.
    pub fn fit_some(&mut self, sel: Selection, (from, to): (usize, usize), widths: &[f32], needed: &[f32]) -> R<Selection> {
        let total: f32 = widths.iter().sum();
        let mut w: Vec<f32> = widths.to_vec();
        for (i, x) in w.iter_mut().enumerate() {
            if let Some(n) = needed.get(i).filter(|_| (from..to).contains(&i)) {
                *x = n.max(12.);
            }
        }
        // Never wider than it was: the widest columns give way.
        let mut over = w.iter().sum::<f32>() - total;
        while over > 0.5 {
            let top = w.iter().copied().fold(0f32, f32::max);
            let next = w.iter().copied().filter(|x| *x < top - 0.1).fold(0f32, f32::max);
            let n = w.iter().filter(|x| **x >= top - 0.1).count() as f32;
            let cut = (top - next).min(over / n);
            if cut <= 0.01 {
                break;
            }
            w.iter_mut().filter(|x| **x >= top - 0.1).for_each(|x| *x -= cut);
            over -= cut * n;
        }
        self.fixed_widths(sel, &w)
    }
}
/// A table with only some of its cells.
pub(super) fn cut_table(t: &Table, chosen: &HashSet<u32>) -> Table {
    let mut out = Table { rows: vec![], ..t.clone() };
    let (mut from, mut to) = (usize::MAX, 0);
    for r in &t.rows {
        let mut g = r.before;
        let mut row = Row { cells: vec![], before: 0, ..r.clone() };
        for c in &r.cells {
            let mut here = false;
            crate::paragraphs(&c.blocks, &mut |p| here |= chosen.contains(&p.id));
            if here {
                let mut c = c.clone();
                if out.rows.is_empty() && c.union == UnionV::Continue {
                    c.union = UnionV::No;
                }
                (from, to) = (from.min(g), to.max(g + c.columns));
                row.cells.push(c);
            }
            g += c.columns;
        }
        if !row.cells.is_empty() {
            out.rows.push(row);
        }
    }
    out.grid = t.grid.get(from.min(t.grid.len())..to.min(t.grid.len())).map(<[f32]>::to_vec).unwrap_or_default();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three rows of three cells, a1 to c3, and where each paragraph is.
    fn table() -> (Editor, Vec<u32>) {
        let mut e = Editor::blank();
        let s = e.start();
        let (s, _) = e.insert_table((s, s), 3, 3).unwrap();
        let mut ps = vec![s.p];
        while ps.len() < 9 {
            ps.push(e.neighbor(ps[ps.len() - 1], 1).unwrap());
        }
        for (i, p) in ps.iter().enumerate() {
            let at = TextPos { p: *p, i: 0 };
            e.write((at, at), &format!("{}{}", ["a", "b", "c"][i % 3], i / 3 + 1), &[]).unwrap();
        }
        (e, ps)
    }
    fn sel(e: &Editor, a: u32, b: u32) -> Selection {
        (TextPos { p: a, i: 1 }, TextPos { p: b, i: e.len(b).min(1) })
    }
    fn texts(e: &Editor, ps: &[u32]) -> Vec<String> {
        ps.iter().map(|p| e.logical(*p)).collect()
    }
    #[test]
    fn a_column_is_formatted_and_emptied_alone() {
        let (mut e, ps) = table();
        // From the second row up to the first, from the right to the left: whole cells anyway.
        let s = sel(&e, ps[5], ps[1]);
        assert_eq!(e.cells_text(s).unwrap(), "b1\tc1\nb2\tc2");
        e.format_value(s, &[CharFormat::Bold(true)]).unwrap();
        let bold = e.format_ranges(&search::Format { bold: Some(true), ..Default::default() });
        let mut v: Vec<u32> = bold.keys().copied().collect();
        v.sort_by_key(|p| ps.iter().position(|q| q == p));
        assert_eq!(v, [ps[1], ps[2], ps[4], ps[5]]);
        let column = e.select_cells(ps[4], TablePart::Column).unwrap();
        assert_eq!((column.0.p, column.1.p), (ps[1], ps[7]));
        e.paragraphs_with(column, &ParaFormat::Align(Align::Right)).unwrap();
        assert!(ps.iter().enumerate().all(|(i, p)| (e.paragraph(*p).unwrap().prop.align == Align::Right) == (i % 3 == 1)));
        e.delete(column).unwrap();
        assert_eq!(texts(&e, &ps), ["a1", "", "c1", "a2", "", "c2", "a3", "", "c3"]);
        e.undo(false).unwrap();
        // Typing replaces it, in the first cell.
        e.write(column, "x", &[]).unwrap();
        assert_eq!(texts(&e, &ps), ["a1", "x", "c1", "a2", "", "c2", "a3", "", "c3"]);
        e.undo(false).unwrap();
        e.doc.track_changes = true;
        e.delete(column).unwrap();
        e.resolve_all_changes(column, true).unwrap();
        assert_eq!(texts(&e, &ps), ["a1", "", "c1", "a2", "", "c2", "a3", "", "c3"]);
    }
    #[test]
    fn copies_cells_over_others_and_as_a_table() {
        let (mut e, ps) = table();
        let c = e.copy(sel(&e, ps[0], ps[4])).unwrap();
        assert!(!e.excerpt(sel(&e, ps[0], ps[4])).html().contains("c1"));
        let at = TextPos { p: ps[7], i: 0 };
        e.paste((at, at), &c).unwrap();
        // A row more for what did not fit.
        assert_eq!(e.table_rows(ps[0]), 4);
        let all = e.select_cells(ps[0], TablePart::Table).unwrap();
        assert_eq!(e.cells_text(all).unwrap(), "a1\tb1\tc1\na2\tb2\tc2\na3\ta1\tb1\n\ta2\tb2");
        let wrong = TextPos { p: ps[2], i: 0 };
        assert!(e.paste((wrong, wrong), &c).is_err());
        // Outside, a table of its own; and the file reads the same.
        let end = e.final_();
        e.paste((end, end), &c).unwrap();
        let mut again = Editor::new(e.bytes().unwrap()).unwrap();
        let tables = |e: &Editor| e.doc.sections[0].blocks.iter().filter_map(|b| if let Block::Table(t) = b { Some((t.rows.len(), t.rows[0].cells.len(), t.grid.len())) } else { None }).collect::<Vec<_>>();
        assert_eq!(tables(&again), [(4, 3, 3), (2, 2, 2)]);
        assert_eq!(tables(&e), tables(&again));
        let _ = again.start();
        again.bytes().unwrap();
    }
    #[test]
    fn merges_a_block() {
        let (mut e, ps) = table();
        e.merge_cells(sel(&e, ps[0], ps[4])).unwrap();
        let Block::Table(t) = &e.doc.sections[0].blocks[0] else { panic!() };
        assert_eq!((t.rows[0].cells.len(), t.rows[0].cells[0].columns, t.rows[0].cells[0].union), (2, 2, UnionV::Start));
        assert_eq!((t.rows[1].cells[0].columns, t.rows[1].cells[0].union, t.rows[2].cells.len()), (2, UnionV::Continue, 3));
        let mut s = String::new();
        crate::paragraphs(&t.rows[0].cells[0].blocks, &mut |p| s += &p.logical());
        assert_eq!(s, "a1b1a2b2");
        // A column that is not as wide does not bring the title.
        let c = e.select_cells(ps[6], TablePart::Column).unwrap();
        assert_eq!((c.0.p, c.1.p), (ps[6], ps[6]));
        assert!(e.merge_cells(sel(&e, ps[2], ps[7])).is_err());
        e.undo(false).unwrap();
        assert_eq!(texts(&e, &ps), ["a1", "b1", "c1", "a2", "b2", "c2", "a3", "b3", "c3"]);
    }
    #[test]
    fn several_rows_and_widths() {
        let (mut e, ps) = table();
        let at = TextPos { p: ps[0], i: 0 };
        e.insert_many(at, false, true, 3).unwrap();
        e.insert_many(at, true, false, 2).unwrap();
        let Block::Table(t) = &e.doc.sections[0].blocks[0] else { panic!() };
        assert_eq!((t.rows.len(), t.grid.len()), (6, 5));
        e.undo(false).unwrap();
        e.undo(false).unwrap();
        e.fit_columns((at, at), &[100., 100., 100.], &[30., 250., 40.]).unwrap();
        let Block::Table(t) = &e.doc.sections[0].blocks[0] else { panic!() };
        assert_eq!(t.grid, [30., 230., 40.]);
        let one = e.select_cells(ps[0], TablePart::Column).unwrap();
        e.fit_columns(one, &[100., 100., 100.], &[30., 250., 40.]).unwrap();
        let Block::Table(t) = &e.doc.sections[0].blocks[0] else { panic!() };
        assert_eq!(t.grid, [30., 100., 100.]);
    }
}
