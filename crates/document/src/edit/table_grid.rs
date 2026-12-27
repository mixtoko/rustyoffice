//! Tables by their grid, so that merged cells are no obstacle: inserting and removing columns,
//! exact widths and heights, sharing them out, and borders side by side.
use super::table_tools::TBLPR_ORDER;
use super::table_layout::{cells, rows, span, vmerge, InTable, TCPR_ORDER, TRPR_ORDER};
use super::*;

/// Word's limit of columns.
const MAX_COLUMNS: usize = 63;

/// Which sides of the chosen cells a border goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    pub top: bool,
    pub bottom: bool,
    pub left: bool,
    pub right: bool,
    /// Between the chosen rows and between the chosen columns.
    pub rows: bool,
    pub columns: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineKind {
    Single,
    Double,
    Dashed,
    Dotted,
}
/// A border: its kind, its thickness in points and its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellLine {
    pub kind: LineKind,
    pub width: f32,
    pub color: u32,
}

fn skipped(f: &Elem, n: &str) -> usize {
    f.child("trPr").and_then(|p| p.child(n)).and_then(|g| g.attr("val")).and_then(|v| v.parse().ok()).unwrap_or(0).min(MAX_COLUMNS)
}
/// Columns of the grid each cell of a row covers.
pub(super) fn places(f: &Elem) -> Vec<(usize, usize)> {
    let mut g = skipped(f, "gridBefore");
    cells(f)
        .map(|c| {
            let a = g;
            g += span(c);
            (a, g)
        })
        .collect()
}
pub(super) fn cell_indexes(f: &Elem) -> Vec<usize> {
    f.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("tc"))).map(|x| x.0).collect()
}
fn grid(t: &Elem) -> Vec<f32> {
    t.child("tblGrid").map(|g| g.elems().filter(|c| c.is("gridCol")).map(|c| c.attr("w").and_then(|w| w.parse::<f32>().ok()).filter(|w| w.is_finite()).unwrap_or(0.) / 20.).collect()).unwrap_or_default()
}

/// The chosen cells: their rows (children of the table) and their columns of the grid.
pub(super) struct Chosen {
    pub t: InTable,
    pub rows: Vec<usize>,
    pub from: usize,
    pub to: usize,
}

impl Editor {
    /// Cells between two places of a table. A merged cell brings the rows it goes down.
    pub(super) fn chosen(&self, sel: Selection) -> R<Chosen> {
        let (a, b) = self.normalized(sel);
        let (ta, tb) = (self.in_table_of(a.p)?, self.in_table_of(b.p)?);
        if ta.table.id != tb.table.id {
            return Err("elige celdas de una misma tabla".into());
        }
        let row = |k: usize| if let Child::E(f) = &ta.table.children[k] { places(f) } else { vec![] };
        let (pa, pb) = (row(ta.row).get(ta.cell).copied().unwrap_or((0, 1)), row(tb.row).get(tb.cell).copied().unwrap_or((0, 1)));
        let (from, to) = (pa.0.min(pb.0), pa.1.max(pb.1));
        let all: Vec<usize> = rows(&ta.table).map(|x| x.0).collect();
        let (first, mut last) = (ta.row.min(tb.row), ta.row.max(tb.row));
        for &k in all.iter().skip_while(|k| **k <= ta.row.max(tb.row)) {
            let Child::E(f) = &ta.table.children[k] else { break };
            let goes_on = places(f).iter().zip(cells(f)).any(|(p, c)| p.0 < to && from < p.1 && vmerge(c) == Some(false));
            if !goes_on {
                break;
            }
            last = k;
        }
        let rows = all.into_iter().filter(|k| (first..=last).contains(k)).collect();
        Ok(Chosen { t: ta, rows, from, to })
    }
    /// The grid column where the cursor's cell starts and how many it covers.
    pub fn grid_columns_of(&self, p: u32) -> Option<(usize, usize)> {
        let c = self.chosen((TextPos { p, i: 0 }, TextPos { p, i: 0 })).ok()?;
        Some((c.from, c.to - c.from))
    }
    /// Whether two paragraphs are in the same table.
    pub fn same_table(&self, p: u32, q: u32) -> bool {
        matches!((self.in_table_of(p), self.in_table_of(q)), (Ok(a), Ok(b)) if a.table.id == b.table.id)
    }
    pub fn table_rows(&self, p: u32) -> usize {
        self.in_table_of(p).map_or(0, |t| rows(&t.table).count())
    }

    /// A column before or after the one of the cursor. The cells that go across it get wider.
    pub fn insert_column(&mut self, cur: TextPos, after: bool) -> R<Selection> {
        let c = self.chosen((cur, cur))?;
        let g = if after { c.to } else { c.from };
        self.step((cur, cur), false, |e| {
            let InTable { parent, i, mut table, .. } = c.t;
            if table.elems().any(|x| x.is("sdt")) {
                return Err("esta tabla tiene una estructura que no se puede cambiar aquí".into());
            }
            let columns = rows(&table).filter_map(|(_, f)| places(f).last().map(|p| p.1 + skipped(f, "gridAfter"))).max().unwrap_or(1);
            if columns >= MAX_COLUMNS {
                return Err("la tabla ya tiene todas las columnas que caben".into());
            }
            let mut target = None;
            let was = table.clone();
            // With a cell across the new column, LibreOffice would take that one too on rejecting,
            // with its text: the column is not recorded then.
            let recorded = e.doc.track_changes && !rows(&table).any(|(_, f)| places(f).iter().any(|p| p.0 < g && g < p.1));
            e.unrecorded |= e.doc.track_changes && !recorded;
            let width: f32 = grid(&table).iter().sum();
            let of_cursor = c.t.row;
            for (k, f) in table.children.iter_mut().enumerate() {
                let Child::E(f) = f else { continue };
                if f.is("tblGrid") {
                    let v = f.elems().filter(|x| x.is("gridCol")).count();
                    let like = f.elems().filter(|x| x.is("gridCol")).nth(if after { g - 1 } else { g }).cloned();
                    if let Some(x) = like {
                        let x = e.tree.copy(&x);
                        let j = f.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("gridCol"))).map(|x| x.0).nth(g.min(v)).unwrap_or(f.children.len());
                        f.children.insert(j, Child::E(x));
                    }
                    continue;
                }
                if !f.is("tr") {
                    continue;
                }
                let (p, at) = (places(f), cell_indexes(f));
                let (Some(first), Some(last)) = (p.first().copied(), p.last().copied()) else { continue };
                if g < first.0 {
                    e.set_skipped(f, "gridBefore", first.0 + 1);
                } else if g > last.1 {
                    let n = skipped(f, "gridAfter") + 1;
                    e.set_skipped(f, "gridAfter", n);
                } else if let Some(j) = p.iter().position(|x| x.0 < g && g < x.1) {
                    if let Child::E(x) = &mut f.children[at[j]] {
                        e.set_span(x, p[j].1 - p[j].0 + 1);
                    }
                } else {
                    // Next to a cell: a new one like it.
                    let j = p.iter().position(|x| x.0 == g).unwrap_or(p.len());
                    let like = if after && j > 0 || j == p.len() { j - 1 } else { j };
                    let Child::E(x) = f.children[at[like]].clone() else { continue };
                    let mut x = e.empty_cell(&x);
                    e.set_span(&mut x, 1);
                    if recorded {
                        e.mark_cell(&mut x);
                    }
                    if k == of_cursor {
                        target = x.child("p").map(|p| p.id);
                    }
                    let place = if j < p.len() { at[j] } else { at[p.len() - 1] + 1 };
                    f.children.insert(place, Child::E(x));
                }
            }
            if e.tree.root.path(table.id).is_some_and(|c| c.len() == 2) {
                e.keep_in_page(&mut table, width);
            }
            e.fit_cells(&mut table);
            table_styles::forget_places(&mut table);
            if recorded {
                e.note_table(&was, &mut table);
            }
            e.subst(parent, i, 1, vec![Child::E(table)]);
            e.near(cur, target)
        })
    }
    /// A table that fitted in the page goes on fitting: all its columns make room.
    fn keep_in_page(&mut self, table: &mut Elem, before: f32) {
        let g = grid(table);
        let now: f32 = g.iter().sum();
        let room = self.doc.sections.get(self.section_of(table.id)).map_or(f32::MAX, |s| s.width - s.margin[1] - s.margin[3]);
        // As wide as the text, give or take the margins of the cells.
        if before <= 0. || before > room + 12. || now <= room.max(before) {
            return;
        }
        let k = room.max(before) / now;
        let pre = self.pre.clone();
        if let Some(x) = table.child_mut("tblGrid") {
            for (c, w) in x.elems_mut().filter(|c| c.is("gridCol")).zip(g) {
                c.set_attr(&format!("{pre}:w"), &((w * k * 20.).round() as i64).to_string());
            }
        }
    }
    /// Removes the columns of the cursor's cell; with the last one goes the table.
    pub fn remove_column(&mut self, cur: TextPos) -> R<Selection> {
        self.remove_columns((cur, cur))
    }
    /// All those that are chosen, at once.
    pub fn remove_columns(&mut self, sel: Selection) -> R<Selection> {
        let (c, cur) = (self.chosen(sel)?, self.normalized(sel).0);
        let (a, b) = (c.from, c.to);
        self.step((cur, cur), false, |e| {
            let InTable { parent, i, mut table, .. } = c.t;
            if table.elems().any(|x| x.is("sdt")) {
                return Err("esta tabla tiene una estructura que no se puede cambiar aquí".into());
            }
            let was = table.clone();
            if e.doc.track_changes && e.strike_columns(&mut table, (a, b)) {
                let left = |f: &Elem| cells(f).filter(|x| crate::compare::table_cells::mark(x).is_none_or(|m| !resolve::deletes(m))).map(|x| x.child("p").map(|p| p.id)).collect::<Vec<_>>();
                let here = match table.children.get(c.t.row) {
                    Some(Child::E(f)) if !e.is_gone(f) => left(f),
                    _ => vec![],
                };
                let target = match here.get(c.t.cell.min(here.len().saturating_sub(1))) {
                    Some(p) => *p,
                    None => e.first_in(&was).map(|p| e.past(&was, p)).transpose()?,
                };
                e.subst(parent, i, 1, vec![Child::E(table)]);
                return e.near(cur, target);
            }
            let recorded = !rows(&table).any(|(_, f)| places(f).iter().any(|p| (p.0 < a || b < p.1) && p.0 < b && a < p.1));
            e.unrecorded |= e.doc.track_changes && !recorded;
            let common = |x: (usize, usize)| x.1.min(b).saturating_sub(x.0.max(a));
            let mut empty = vec![];
            for (k, f) in table.children.iter_mut().enumerate() {
                let Child::E(f) = f else { continue };
                if f.is("tblGrid") {
                    let mut n = 0;
                    f.children.retain(|h| {
                        let col = matches!(h, Child::E(x) if x.is("gridCol"));
                        n += col as usize;
                        !(col && (a..b).contains(&(n - 1)))
                    });
                    continue;
                }
                if !f.is("tr") {
                    continue;
                }
                let (p, at) = (places(f), cell_indexes(f));
                let (before, after) = (skipped(f, "gridBefore"), skipped(f, "gridAfter"));
                let end = p.last().map_or(before, |x| x.1);
                let (lost_before, lost_after) = (common((0, before)), common((end, end + after)));
                if lost_before > 0 {
                    e.set_skipped(f, "gridBefore", before - lost_before);
                }
                if lost_after > 0 {
                    e.set_skipped(f, "gridAfter", after - lost_after);
                }
                for (x, j) in p.iter().zip(&at).rev() {
                    let n = common(*x);
                    if n == x.1 - x.0 {
                        f.children.remove(*j);
                    } else if let (true, Child::E(x1)) = (n > 0, &mut f.children[*j]) {
                        e.set_span(x1, x.1 - x.0 - n);
                    }
                }
                if cells(f).next().is_none() {
                    empty.push(k);
                }
            }
            for k in empty.into_iter().rev() {
                table.children.remove(k);
            }
            if rows(&table).next().is_none() {
                e.subst(parent, i, 1, vec![]);
                return e.near(cur, None);
            }
            // The cell that takes the place of the removed one.
            let target = match table.children.get(c.t.row) {
                Some(Child::E(f)) => cells(f).nth(c.t.cell.min(cells(f).count().saturating_sub(1))).and_then(|x| x.child("p")).map(|p| p.id),
                _ => None,
            };
            e.fit_cells(&mut table);
            table_styles::forget_places(&mut table);
            if recorded {
                e.note_table(&was, &mut table);
            }
            e.subst(parent, i, 1, vec![Child::E(table)]);
            e.near(cur, target)
        })
    }
    pub(super) fn set_span(&mut self, c: &mut Elem, n: usize) {
        let pr = self.tcpr_mut(c);
        if n > 1 {
            self.set_in(pr, "gridSpan", &[("val", &n.to_string())], TCPR_ORDER);
        } else {
            pr.remove("gridSpan");
        }
    }
    pub(super) fn trpr_of<'a>(&mut self, f: &'a mut Elem) -> &'a mut Elem {
        if f.child("trPr").is_none() {
            let x = self.e("trPr", &[]);
            let j = f.children.iter().position(|h| matches!(h, Child::E(x) if !x.is("tblPrEx"))).unwrap_or(f.children.len());
            f.children.insert(j, Child::E(x));
        }
        f.child_mut("trPr").expect("recién puesto")
    }
    pub(super) fn set_skipped(&mut self, f: &mut Elem, what: &str, n: usize) {
        let pr = self.trpr_of(f);
        // The width that goes with it is worked out from the grid.
        pr.remove(if what == "gridBefore" { "wBefore" } else { "wAfter" });
        if n > 0 {
            self.set_in(pr, what, &[("val", &n.to_string())], TRPR_ORDER);
        } else {
            pr.remove(what);
        }
    }
    /// The widths of the cells and of the table, from the grid.
    fn fit_cells(&self, table: &mut Elem) {
        crate::compare::table_cells::fit(table);
    }

    /// The same width for the chosen columns, or for all of them with a single cell. `widths`
    /// are the ones they have now, as shown.
    pub fn distribute_columns(&mut self, sel: Selection, widths: &[f32]) -> R<Selection> {
        let c = self.chosen(sel)?;
        let mut w = if widths.is_empty() { grid(&c.t.table) } else { widths.to_vec() };
        let one = sel.0.p == sel.1.p || self.same_cell(sel.0.p, sel.1.p);
        let (a, b) = if one { (0, w.len()) } else { (c.from, c.to.min(w.len())) };
        if b <= a {
            return Err("anchos no válidos".into());
        }
        let each = w[a..b].iter().sum::<f32>() / (b - a) as f32;
        w[a..b].fill(each.max(1.));
        self.column_widths(sel.1, &w)?;
        Ok(sel)
    }
    /// An exact width for the chosen columns, in points; the others stay as they are.
    pub fn set_columns_width(&mut self, sel: Selection, widths: &[f32], width: f32) -> R<Selection> {
        let c = self.chosen(sel)?;
        let mut w = if widths.is_empty() { grid(&c.t.table) } else { widths.to_vec() };
        let (a, b) = (c.from.min(w.len()), c.to.min(w.len()));
        // A merged cell shares it out.
        let covered = if sel.0.p == sel.1.p { (b - a).max(1) as f32 } else { 1. };
        w[a..b].fill(width / covered);
        self.fixed_widths(sel, &w)
    }
    /// The columns get these widths, whatever the table or its text said.
    pub(super) fn fixed_widths(&mut self, sel: Selection, w: &[f32]) -> R<Selection> {
        self.as_one(|e| {
            e.column_widths(sel.1, w)?;
            // Without this its text could make a column wider.
            let t = e.in_table_of(sel.1.p)?;
            e.step(sel, false, |e| {
                let InTable { parent, i, mut table, .. } = t;
                let was = table.clone();
                let mut pr = table.child("tblPr").cloned().unwrap_or_else(|| e.e("tblPr", &[]));
                // Nor may a width in percentages stretch them.
                let total = (w.iter().sum::<f32>() * 20.).round() as i64;
                e.set_in(&mut pr, "tblW", &[("w", &total.to_string()), ("type", "dxa")], TBLPR_ORDER);
                e.set_in(&mut pr, "tblLayout", &[("type", "fixed")], TBLPR_ORDER);
                table.remove("tblPr");
                table.children.insert(0, Child::E(pr));
                e.note_table(&was, &mut table);
                e.subst(parent, i, 1, vec![Child::E(table)]);
                Ok(sel)
            })
        })
    }
    pub(super) fn same_cell(&self, p: u32, q: u32) -> bool {
        matches!((self.in_table_of(p), self.in_table_of(q)), (Ok(a), Ok(b)) if a.table.id == b.table.id && (a.row, a.cell) == (b.row, b.cell))
    }
    /// Height of the chosen rows (or of all of them) in points: at least that, or exactly.
    /// `None` makes them as high as their text.
    pub fn set_rows_height(&mut self, sel: Selection, all: bool, height: Option<(f32, bool)>) -> R<Selection> {
        let c = self.chosen(sel)?;
        self.step(sel, false, |e| {
            let InTable { parent, i, mut table, .. } = c.t;
            let was = table.clone();
            let ks: Vec<usize> = if all { rows(&table).map(|x| x.0).collect() } else { c.rows };
            for k in ks {
                let Child::E(f) = &mut table.children[k] else { continue };
                let pr = e.trpr_of(f);
                match height {
                    Some((h, exact)) => e.set_in(pr, "trHeight", &[("val", &((h.clamp(1., 1500.) * 20.).round() as i64).to_string()), ("hRule", if exact { "exact" } else { "atLeast" })], TRPR_ORDER),
                    None => {
                        pr.remove("trHeight");
                    }
                }
            }
            e.note_table(&was, &mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok(sel)
        })
    }
    /// Height of the cursor's row, if it has its own, and whether it is exact.
    pub fn row_height(&self, p: u32) -> Option<(f32, bool)> {
        let t = self.in_table_of(p).ok()?;
        let Child::E(f) = t.table.children.get(t.row)? else { return None };
        let h = f.child("trPr")?.child("trHeight")?;
        Some((h.attr("val")?.parse::<f32>().ok()? / 20., h.attr("hRule").as_deref() == Some("exact")))
    }

    /// A line (or none) on some sides of the chosen cells; the other sides stay as they are.
    pub fn cell_borders(&mut self, sel: Selection, on: Sides, line: Option<CellLine>) -> R<Selection> {
        let c = self.chosen(sel)?;
        let attrs = line.map(|l| {
            let kind = match l.kind {
                LineKind::Single => "single",
                LineKind::Double => "double",
                LineKind::Dashed => "dashed",
                LineKind::Dotted => "dotted",
            };
            (kind, ((l.width.clamp(0.25, 12.) * 8.).round() as i64).to_string(), l.color)
        });
        self.step(sel, false, |e| {
            let InTable { parent, i, mut table, .. } = c.t;
            let was = table.clone();
            let (first, last) = (c.rows.first().copied().unwrap_or(0), c.rows.last().copied().unwrap_or(0));
            let all: Vec<usize> = rows(&table).map(|x| x.0).collect();
            let above = all.iter().rev().find(|k| **k < first).copied();
            let below = all.iter().find(|k| **k > last).copied();
            for k in all {
                let chosen = c.rows.contains(&k);
                if !chosen && Some(k) != above && Some(k) != below {
                    continue;
                }
                let Child::E(f) = &mut table.children[k] else { continue };
                for ((a, b), j) in places(f).into_iter().zip(cell_indexes(f)) {
                    let over = a < c.to && c.from < b;
                    let mut sides: Vec<&str> = vec![];
                    if chosen && over {
                        sides.extend((if k == first { on.top } else { on.rows }).then_some("top"));
                        sides.extend((if a <= c.from { on.left } else { on.columns }).then_some("left"));
                        sides.extend((if k == last { on.bottom } else { on.rows }).then_some("bottom"));
                        sides.extend((if b >= c.to { on.right } else { on.columns }).then_some("right"));
                    } else if chosen {
                        // The neighbours share the line: theirs would win or be drawn too.
                        sides.extend((b == c.from && on.left).then_some("right"));
                        sides.extend((a == c.to && on.right).then_some("left"));
                    } else if c.from <= a && b <= c.to {
                        // A wider one is left alone: the line would go on past the chosen cells.
                        sides.extend((Some(k) == above && on.top).then_some("bottom"));
                        sides.extend((Some(k) == below && on.bottom).then_some("top"));
                    }
                    let Child::E(x) = &mut f.children[j] else { continue };
                    if sides.is_empty() {
                        continue;
                    }
                    let pr = e.tcpr_mut(x);
                    let mut b = pr.child("tcBorders").cloned().unwrap_or_else(|| e.e("tcBorders", &[]));
                    for side in sides {
                        // The same side by its other name.
                        b.remove(match side {
                            "left" => "start",
                            "right" => "end",
                            s => s,
                        });
                        match &attrs {
                            Some((kind, size, color)) => {
                                b.remove(side);
                                let mut x = e.e(side, &[("val", kind), ("sz", size), ("space", "0")]);
                                e.paint(&mut x, "color", Some(*color));
                                insert(&mut b, x, SIDES_ORDER);
                            }
                            None => e.set_in(&mut b, side, &[("val", "nil")], SIDES_ORDER),
                        }
                    }
                    pr.remove("tcBorders");
                    insert(pr, b, TCPR_ORDER);
                }
            }
            e.note_table(&was, &mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok(sel)
        })
    }
}
const SIDES_ORDER: &[&str] = &["top", "start", "left", "bottom", "end", "right", "insideH", "insideV", "tl2br", "tr2bl"];
