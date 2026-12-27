//! Splitting a cell into columns and rows, whether it was merged or not.
use super::table_grid::{cell_indexes, places};
use super::table_layout::{rows, vmerge, InTable, TCPR_ORDER};
use super::*;

/// Word's limit of columns, and rows enough for a cell.
const MAX: (usize, usize) = (63, 100);
/// Two lines closer than this, in twentieths of a point, are the same one.
const SAME: i64 = 30;

/// The place of each line of the grid, from the first to the last of `n` columns.
fn lines(t: &Elem, n: usize) -> Vec<i64> {
    let w = |c: &Elem| c.attr("w").and_then(|w| w.parse::<f64>().ok()).filter(|w| *w >= 1. && *w < 1e5).unwrap_or(1000.) as i64;
    let v: Vec<i64> = t.child("tblGrid").map(|g| g.elems().filter(|c| c.is("gridCol")).take(4 * MAX.0).map(w).collect()).unwrap_or_default();
    let mut at = vec![0];
    for k in 0..n.max(v.len()) {
        at.push(at[k] + v.get(k).copied().unwrap_or(1000));
    }
    at
}

impl Editor {
    /// How many columns and rows were merged in the cell of the cursor.
    pub fn merged_shape(&self, p: u32) -> Option<(usize, usize)> {
        let c = self.chosen((TextPos { p, i: 0 }, TextPos { p, i: 0 })).ok()?;
        Some((c.to - c.from, c.rows.len()))
    }

    /// The cell of the cursor turns into some columns and rows, with its text in the first one.
    /// The rest of its row, or of its column, keeps its look.
    pub fn split_cell_into(&mut self, cur: TextPos, columns: usize, down: usize) -> R<Selection> {
        let c = self.chosen((cur, cur))?;
        let had = (c.to - c.from, c.rows.len());
        if !(1..=MAX.0).contains(&columns) || !(1..=MAX.1).contains(&down) || (columns, down) == (1, 1) {
            return Err("elige en cuántas columnas o filas se divide".into());
        }
        // What a merge joined in one direction comes apart, also as a tracked change.
        if (columns, down) == had && (had.0 == 1 || had.1 == 1) {
            return self.split_cell(cur);
        }
        if had.1 > 1 && down > had.1 {
            return Err("esa celda no se puede dividir en más filas de las que tiene combinadas".into());
        }
        if c.t.table.elems().any(|x| x.is("sdt")) {
            return Err("esta tabla tiene una estructura que no se puede cambiar aquí".into());
        }
        let widest = rows(&c.t.table).filter_map(|(_, f)| places(f).last().map(|p| p.1)).max().unwrap_or(1);
        let old = lines(&c.t.table, widest);
        // Where the new cells end: on the lines there are, or on new ones.
        let mut new = old.clone();
        let ends: Vec<i64> = match columns {
            1 => vec![old[c.to]],
            n if n == had.0 => old[c.from + 1..=c.to].to_vec(),
            n => (1..=n as i64)
                .map(|k| {
                    let x = old[c.from] + (old[c.to] - old[c.from]) * k / n as i64;
                    old[c.from + 1..=c.to].iter().copied().find(|y| (x - y).abs() < SAME).unwrap_or(x)
                })
                .collect(),
        };
        if ends.iter().zip(&ends[1..]).any(|(a, b)| a >= b) || ends[0] <= old[c.from] {
            return Err("esa celda es demasiado estrecha para tantas columnas".into());
        }
        new.extend(&ends);
        new.sort_unstable();
        new.dedup();
        if new.len() - 1 > MAX.0 {
            return Err("la tabla ya tiene todas las columnas que caben".into());
        }
        let at = |x: i64| new.binary_search(&x).unwrap_or(0);
        self.step((cur, cur), false, |e| {
            let InTable { parent, i, mut table, .. } = c.t;
            e.unrecorded |= e.doc.track_changes;
            if new.len() != old.len() {
                let mut g = e.e("tblGrid", &[]);
                for w in new.windows(2) {
                    g.children.push(Child::E(e.e("gridCol", &[("w", &(w[1] - w[0]).to_string())])));
                }
                match table.children.iter().position(|h| matches!(h, Child::E(x) if x.is("tblGrid"))) {
                    Some(k) => table.children[k] = Child::E(g),
                    None => return Err("esta tabla tiene una estructura que no se puede cambiar aquí".into()),
                }
            }
            let mut more = vec![];
            for (k, f) in table.children.iter_mut().enumerate() {
                let Child::E(f) = f else { continue };
                if !f.is("tr") {
                    continue;
                }
                let (p, cells) = (places(f), cell_indexes(f));
                e.widen_skipped(f, &p, |a, b| at(old[b.min(old.len() - 1)]) - at(old[a.min(old.len() - 1)]));
                let turn = c.rows.iter().position(|r| *r == k);
                for (h, (a, b)) in cells.into_iter().zip(p).rev() {
                    let Child::E(cell) = &mut f.children[h] else { continue };
                    if turn.is_none() || a != c.from {
                        let n = at(old[b]) - at(old[a]);
                        if n != b - a {
                            e.set_span(cell, n);
                        }
                        continue;
                    }
                    // Of a merged column, the first of each new cell starts it again.
                    let n = turn.unwrap_or(0);
                    if down > 1 && had.1 > 1 {
                        let of = |n: usize| n * down / had.1;
                        let (first, last) = (n == 0 || of(n) != of(n - 1), n + 1 == had.1 || of(n) != of(n + 1));
                        e.set_merge(cell, if first && last { None } else { Some(first) });
                    }
                    if columns == 1 {
                        continue;
                    }
                    let merge = vmerge(cell);
                    let mut from = old[a];
                    let mut others = vec![];
                    for (j, &to) in ends.iter().enumerate() {
                        let mut x = if j == 0 { None } else { Some(e.empty_cell(cell)) };
                        let y = x.as_mut().unwrap_or(cell);
                        e.set_span(y, at(to) - at(from));
                        e.set_merge(y, merge);
                        let pr = e.tcpr_mut(y);
                        e.set_in(pr, "tcW", &[("w", &(to - from).to_string()), ("type", "dxa")], TCPR_ORDER);
                        others.extend(x.map(Child::E));
                        from = to;
                    }
                    f.children.splice(h + 1..h + 1, others);
                }
                if turn.is_some() && had.1 == 1 && down > 1 {
                    e.share_height(f, down);
                    more = e.rows_below(f, (at(old[c.from]), at(old[c.to])), down - 1);
                    more.insert(0, Child::E(f.clone()));
                }
            }
            if !more.is_empty() {
                table.children.splice(c.rows[0]..=c.rows[0], more);
                table_styles::forget_places(&mut table);
            }
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok((cur, cur))
        })
    }

    /// Alone, the first of a merge down with `true`, or one that goes on.
    fn set_merge(&mut self, c: &mut Elem, first: Option<bool>) {
        let pr = self.tcpr_mut(c);
        match first {
            None => drop(pr.remove("vMerge")),
            Some(true) => self.set_in(pr, "vMerge", &[("val", "restart")], TCPR_ORDER),
            Some(false) => self.set_in(pr, "vMerge", &[], TCPR_ORDER),
        }
    }
    /// The columns a row leaves empty at its ends, in the new grid.
    fn widen_skipped(&mut self, f: &mut Elem, p: &[(usize, usize)], wide: impl Fn(usize, usize) -> usize) {
        let (Some(first), Some(last)) = (p.first(), p.last()) else { return };
        let Some(pr) = f.child("trPr") else { return };
        let after = pr.child("gridAfter").and_then(|g| g.attr("val")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0).min(MAX.0);
        for (n, a, b) in [("gridBefore", 0, first.0), ("gridAfter", last.1, last.1 + after)] {
            if b > a && wide(a, b) != b - a {
                self.set_skipped(f, n, wide(a, b));
            }
        }
    }
    /// The height of a row, shared among those it turns into.
    fn share_height(&mut self, f: &mut Elem, n: usize) {
        let Some(h) = f.child_mut("trPr").and_then(|p| p.child_mut("trHeight")) else { return };
        if let Some(v) = h.attr("val").and_then(|v| v.parse::<i64>().ok()) {
            let name = format!("{}:val", h.prefix());
            h.set_attr(&name, &(v / n as i64).to_string());
        }
    }
    /// Rows under one: the cells in some columns are new ones, and the rest go on from those above.
    fn rows_below(&mut self, f: &mut Elem, (from, to): (usize, usize), n: usize) -> Vec<Child> {
        let split: Vec<bool> = places(f).iter().map(|p| p.0 >= from && p.1 <= to).collect();
        let mut pr = f.child("trPr").map(|p| self.tree.copy(p));
        if let Some(p) = &mut pr {
            for x in ["ins", "del", "trPrChange"] {
                p.remove(x);
            }
        }
        let mut v = vec![];
        for _ in 0..n {
            let mut new = self.e("tr", &[]);
            new.children.extend(pr.as_ref().map(|p| Child::E(self.tree.copy(p))));
            for (c, split) in f.elems().filter(|x| x.is("tc")).zip(&split) {
                let mut c = self.empty_cell(c);
                if !split {
                    self.set_merge(&mut c, Some(false));
                }
                new.children.push(Child::E(c));
            }
            v.push(Child::E(new));
        }
        for (c, split) in f.elems_mut().filter(|x| x.is("tc")).zip(split) {
            if !split && vmerge(c).is_none() {
                self.set_merge(c, Some(true));
            }
        }
        v
    }
}
