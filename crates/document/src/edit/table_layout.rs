//! More table changes: rows and columns before, merging and splitting cells, cell and row
//! properties, sorting rows, and turning text into a table and back.
use super::*;

/// Borders for the chosen cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellBorders {
    All,
    Exterior,
    Nothing,
}
/// What changes in the chosen cells; `None` leaves it as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CellProps {
    /// Shading; `Some(None)` takes it away.
    pub shading: Option<Option<u32>>,
    pub vertical: Option<Vertical>,
    pub borders: Option<CellBorders>,
    /// Repeat the row at the top of each page.
    pub header: Option<bool>,
    /// The row is not split between pages.
    pub cant_split: Option<bool>,
}

pub(super) const TCPR_ORDER: &[&str] = &["cnfStyle", "tcW", "gridSpan", "hMerge", "vMerge", "tcBorders", "shd", "noWrap", "tcMar", "textDirection", "tcFitText", "vAlign", "hideMark"];
pub(super) const TRPR_ORDER: &[&str] = &["cnfStyle", "divId", "gridBefore", "gridAfter", "wBefore", "wAfter", "cantSplit", "trHeight", "tblHeader", "tblCellSpacing", "jc", "hidden"];

/// Where a paragraph is in its table: the table, the row among the table's children and the
/// cell among the row's cells.
pub(super) struct InTable {
    pub parent: u32,
    pub i: usize,
    pub table: Elem,
    pub row: usize,
    pub cell: usize,
}
pub(super) fn cells(f: &Elem) -> impl Iterator<Item = &Elem> {
    f.elems().filter(|x| x.is("tc"))
}
pub(super) fn rows(t: &Elem) -> impl Iterator<Item = (usize, &Elem)> {
    t.children.iter().enumerate().filter_map(|(i, h)| if let Child::E(x) = h { x.is("tr").then_some((i, x)) } else { None })
}
pub(super) fn span(c: &Elem) -> usize {
    c.child("tcPr").and_then(|p| p.child("gridSpan")).and_then(|g| g.attr("val")).and_then(|v| v.parse().ok()).unwrap_or(1).clamp(1, 64)
}
pub(super) fn vmerge(c: &Elem) -> Option<bool> {
    c.child("tcPr").and_then(|p| p.child("vMerge")).map(|m| m.attr("val").as_deref() == Some("restart"))
}
/// What there is of a kind in a table, a row or a cell, also inside the controls around it.
fn held<'a>(e: &'a Elem, name: &str) -> Vec<&'a Elem> {
    fn look<'a>(e: &'a Elem, name: &str, v: &mut Vec<&'a Elem>) {
        for x in e.elems() {
            if x.is(name) {
                v.push(x);
            } else if matches!(x.local(), "sdt" | "sdtContent" | "customXml") {
                look(x, name, v);
            }
        }
    }
    let mut v = vec![];
    look(e, name, &mut v);
    v
}
/// Text of a cell or a row, for sorting.
fn text_of(e: &Elem) -> String {
    let mut s = String::new();
    e.walk(&mut |x| {
        if x.is("t") {
            s.push_str(&x.text())
        }
    });
    s
}

impl Editor {
    pub(super) fn in_table_of(&self, p: u32) -> R<InTable> {
        let outside = "el cursor no está en una tabla";
        let r = self.root(p);
        let c = self.path(p).ok_or(outside)?;
        let rise = |n: &str, c: &[usize]| (0..c.len()).rev().find(|k| r.at_path(&c[..*k]).is_some_and(|x| x.is(n)));
        let kf = rise("tr", &c).ok_or(outside)?;
        let kc = rise("tc", &c).ok_or(outside)?;
        let kt = rise("tbl", &c[..kf]).ok_or(outside)?;
        if kf != kt + 1 || kc != kf + 1 {
            return Err("esta tabla tiene una estructura que no se puede cambiar aquí".into());
        }
        Ok(InTable { parent: r.at_path(&c[..kt - 1]).ok_or(outside)?.id, i: c[kt - 1], table: r.at_path(&c[..kt]).ok_or(outside)?.clone(), row: c[kt], cell: r.at_path(&c[..kf]).ok_or(outside)?.children[..c[kf]].iter().filter(|h| matches!(h, Child::E(x) if x.is("tc"))).count() })
    }
    /// A cell like this one, empty.
    pub(super) fn empty_cell(&mut self, tc: &Elem) -> Elem {
        let mut n = self.tree.copy(tc);
        let pp = n.child("p").and_then(|p| p.child("pPr")).cloned();
        n.children.retain(|h| matches!(h, Child::E(x) if x.is("tcPr")));
        if let Some(p) = n.child_mut("tcPr") {
            p.remove("vMerge");
        }
        clear_changes(&mut n);
        let mut p = self.e("p", &[]);
        p.children.extend(pp.map(Child::E));
        clear_changes(&mut p);
        n.children.push(Child::E(p));
        n
    }
    pub(super) fn tcpr_mut<'a>(&mut self, c: &'a mut Elem) -> &'a mut Elem {
        if c.child("tcPr").is_none() {
            let p = self.e("tcPr", &[]);
            c.children.insert(0, Child::E(p));
        }
        c.child_mut("tcPr").expect("recién puesto")
    }
    pub(super) fn set_in(&mut self, parent: &mut Elem, n: &str, attrs: &[(&str, &str)], order: &[&str]) {
        parent.remove(n);
        let x = self.e(n, attrs);
        insert(parent, x, order);
    }

    /// Where the text of the cell of a paragraph is, as the cell says it: found without going through the document.
    pub fn cell_vertical(&self, p: u32) -> Option<crate::Vertical> {
        let (r, c) = (self.root(p), self.path(p)?);
        let cell = (1..c.len()).rev().find_map(|k| r.at_path(&c[..k]).filter(|x| x.is("tc")))?;
        Some(match cell.child("tcPr").and_then(|x| x.child("vAlign")).and_then(|v| v.attr("val")).as_deref() {
            Some("center") => crate::Vertical::Center,
            Some("bottom") => crate::Vertical::Bottom,
            _ => crate::Vertical::Top,
        })
    }
    /// Whether the row of the cursor repeats as a header and whether it may not be split.
    pub fn table_row(&self, p: u32) -> Option<(bool, bool)> {
        let t = self.in_table_of(p).ok()?;
        let Child::E(f) = t.table.children.get(t.row)? else { return None };
        let pr = f.child("trPr");
        Some((pr.is_some_and(|x| x.child("tblHeader").is_some()), pr.is_some_and(|x| x.child("cantSplit").is_some())))
    }
    /// Whether the chosen rows would repeat as titles: those of every page are the first ones, with no gap.
    pub fn may_repeat(&self, sel: Selection) -> bool {
        self.cell_range(sel).is_ok_and(|(t, fs, ..)| rows(&t.table).take_while(|(i, _)| !fs.contains(i)).all(|(_, f)| f.child("trPr").is_some_and(|p| super::table_tools::is_on(p, "tblHeader"))))
    }
    /// Position of the cursor's cell in its row.
    pub fn column_of(&self, p: u32) -> Option<usize> {
        self.in_table_of(p).ok().map(|t| t.cell)
    }
    /// Text of the cells of the first row, to name the columns.
    pub fn table_columns(&self, p: u32) -> Vec<String> {
        let Ok(t) = self.in_table_of(p) else { return vec![] };
        let v = rows(&t.table).next().map(|(_, f)| cells(f).map(|c| text_of(c).chars().take(40).collect()).collect()).unwrap_or_default();
        v
    }
    /// Row above or column to the left of the cursor.
    pub fn table_before(&mut self, cur: TextPos, column: bool) -> R<Selection> {
        if column {
            return self.insert_column(cur, false);
        }
        let t = self.in_table_of(cur.p)?;
        self.step((cur, cur), false, |e| {
            let InTable { parent, i, mut table, row, .. } = t;
            let mut target = None;
            if let Child::E(f) = table.children[row].clone() {
                let mut n = e.tree.copy(&f);
                n.remove_attr("paraId");
                n.remove_attr("textId");
                let v: Vec<Elem> = cells(&n).cloned().collect();
                n.children.retain(|h| matches!(h, Child::E(x) if x.is("trPr") || x.is("tblPrEx")));
                for c in &v {
                    let c = e.empty_cell(c);
                    target = target.or(c.child("p").map(|p| p.id));
                    n.children.push(Child::E(c));
                }
                // The merges that went through the old row start in the new one.
                if let Child::E(f) = &mut table.children[row] {
                    let pre = e.pre.clone();
                    for (c, fresh) in f.elems_mut().filter(|x| x.is("tc")).zip(n.elems_mut().filter(|x| x.is("tc"))) {
                        if vmerge(c) == Some(true) {
                            if let Some(m) = c.child_mut("tcPr").and_then(|p| p.child_mut("vMerge")) {
                                m.remove_attr(&format!("{pre}:val"));
                            }
                            let m = e.e("vMerge", &[("val", "restart")]);
                            let p = e.tcpr_mut(fresh);
                            insert(p, m, TCPR_ORDER);
                        }
                    }
                }
                clear_changes(&mut n);
                if e.doc.track_changes {
                    e.mark_row(&mut n);
                }
                table.children.insert(row, Child::E(n));
            }
            table_styles::forget_places(&mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            e.near(cur, target)
        })
    }

    /// Cells between two places of the same table: rows (children of the table) and range of
    /// cells, by their position in the row.
    fn cell_range(&self, sel: Selection) -> R<(InTable, Vec<usize>, usize, usize)> {
        let (a, b) = self.normalized(sel);
        let ta = self.in_table_of(a.p)?;
        let tb = self.in_table_of(b.p)?;
        if ta.table.id != tb.table.id {
            return Err("elige celdas de una misma tabla".into());
        }
        let (f0, f1) = (ta.row.min(tb.row), ta.row.max(tb.row));
        let (c0, c1) = (ta.cell.min(tb.cell), ta.cell.max(tb.cell));
        let fs = rows(&ta.table).map(|x| x.0).filter(|i| (f0..=f1).contains(i)).collect();
        Ok((ta, fs, c0, c1))
    }
    /// Shading, vertical alignment and borders of the chosen cells, and whether their rows
    /// repeat as headers and may be split.
    pub fn cell_props(&mut self, sel: Selection, p: &CellProps) -> R<Selection> {
        let (t, fs, c0, c1) = self.cell_range(sel)?;
        let p = p.clone();
        self.step(sel, false, |e| {
            let InTable { parent, i, mut table, .. } = t;
            let was = table.clone();
            let (first_line, last) = (fs.first().copied().unwrap_or(0), fs.last().copied().unwrap_or(0));
            for &k in &fs {
                let Child::E(f) = &mut table.children[k] else { continue };
                for v in [(p.header, "tblHeader"), (p.cant_split, "cantSplit")] {
                    let (Some(on), n) = v else { continue };
                    if f.child("trPr").is_none() {
                        let x = e.e("trPr", &[]);
                        let j = f.children.iter().position(|h| matches!(h, Child::E(x) if x.is("tc"))).unwrap_or(f.children.len());
                        f.children.insert(j, Child::E(x));
                    }
                    let tr = f.child_mut("trPr").expect("recién puesto");
                    if on {
                        e.set_in(tr, n, &[], TRPR_ORDER);
                    } else {
                        tr.remove(n);
                    }
                }
                let cs: Vec<usize> = f.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("tc"))).map(|x| x.0).collect();
                for (j, &h) in cs.iter().enumerate().filter(|(j, _)| (c0..=c1).contains(j)) {
                    let Child::E(c) = &mut f.children[h] else { continue };
                    let pr = e.tcpr_mut(c);
                    if let Some(s) = p.shading {
                        match s {
                            Some(color) => {
                                pr.remove("shd");
                                let x = e.shaded(Some(color));
                                insert(pr, x, TCPR_ORDER);
                            }
                            None => {
                                pr.remove("shd");
                            }
                        }
                    }
                    if let Some(v) = p.vertical {
                        let val = match v {
                            Vertical::Top => "top",
                            Vertical::Center => "center",
                            Vertical::Bottom => "bottom",
                        };
                        e.set_in(pr, "vAlign", &[("val", val)], TCPR_ORDER);
                    }
                    if let Some(b) = p.borders {
                        pr.remove("tcBorders");
                        let mut x = e.e("tcBorders", &[]);
                        for (side, outside) in [("top", k == first_line), ("left", j == c0), ("bottom", k == last), ("right", j == c1)] {
                            let line = match b {
                                CellBorders::All => true,
                                CellBorders::Exterior => outside,
                                CellBorders::Nothing => false,
                            };
                            let l = if line { e.e(side, &[("val", "single"), ("sz", "4"), ("space", "0"), ("color", "000000")]) } else { e.e(side, &[("val", "nil")]) };
                            x.children.push(Child::E(l));
                        }
                        // Exterior only touches the outside of the cells in the middle.
                        if b == CellBorders::Exterior {
                            x.children.retain(|h| !matches!(h, Child::E(l) if l.attr("val").as_deref() == Some("nil")));
                        }
                        insert(pr, x, TCPR_ORDER);
                    }
                }
            }
            e.note_table(&was, &mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok(sel)
        })
    }
    /// Merges the chosen cells: those of a row, of a column or a block of them.
    pub fn merge_cells(&mut self, sel: Selection) -> R<Selection> {
        let (t, fs, c0, c1) = self.cell_range(sel)?;
        let wide = |k: CellBlock| k.rows.iter().any(|f| f.len() > 1);
        if fs.len() > 1 && (c0 != c1 || self.cell_block(sel.0.p, sel.1.p).is_some_and(wide)) {
            return self.merge_block(sel);
        }
        if fs.len() == 1 && c0 == c1 {
            return Err("elige varias celdas de una misma fila o de una misma columna".into());
        }
        // LibreOffice would take the merged one, with its text, along with the column.
        if let Some(Child::E(f)) = t.table.children.get(fs[0]).filter(|_| c0 != c1) {
            let mut marks = cells(f).skip(c0).take(c1 - c0 + 1).map(|c| crate::compare::table_cells::mark(c).map(resolve::deletes));
            let first = marks.next();
            if marks.any(|m| Some(m) != first) {
                return Err("acepta o rechaza antes la columna insertada o eliminada".into());
            }
        }
        self.step(sel, false, |e| {
            let InTable { parent, i, mut table, .. } = t;
            let was = table.clone();
            let mut target = None;
            if fs.len() == 1 {
                let Child::E(f) = &mut table.children[fs[0]] else { return Err("fila no válida".into()) };
                let cs: Vec<usize> = f.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("tc"))).map(|x| x.0).collect();
                let remove: Vec<usize> = cs[c0 + 1..=c1.min(cs.len() - 1)].to_vec();
                let mut total = 0;
                let mut content = vec![];
                for &h in &cs[c0..=c1.min(cs.len() - 1)] {
                    if let Child::E(c) = &f.children[h] {
                        total += span(c);
                        if h != cs[c0] && !text_of(c).trim().is_empty() {
                            content.extend(c.children.iter().filter(|x| !matches!(x, Child::E(y) if y.is("tcPr"))).cloned());
                        }
                    }
                }
                for h in remove.iter().rev() {
                    f.children.remove(*h);
                }
                let Child::E(c) = &mut f.children[cs[c0]] else { return Err("celda no válida".into()) };
                c.children.extend(content);
                target = c.child("p").map(|p| p.id);
                let pr = e.tcpr_mut(c);
                pr.remove("tcW");
                e.set_in(pr, "gridSpan", &[("val", &total.to_string())], TCPR_ORDER);
            } else {
                let mut content = vec![];
                for (n, &k) in fs.iter().enumerate() {
                    let Child::E(f) = &mut table.children[k] else { continue };
                    let Some(h) = f.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("tc"))).map(|x| x.0).nth(c0) else { return Err("las filas no tienen esa celda".into()) };
                    let Child::E(c) = &mut f.children[h] else { continue };
                    if n > 0 {
                        if !text_of(c).trim().is_empty() {
                            content.extend(c.children.iter().filter(|x| !matches!(x, Child::E(y) if y.is("tcPr"))).cloned());
                            let pp = c.child("p").and_then(|p| p.child("pPr")).cloned();
                            c.children.retain(|x| matches!(x, Child::E(y) if y.is("tcPr")));
                            let mut p = e.e("p", &[]);
                            p.children.extend(pp.map(Child::E));
                            c.children.push(Child::E(p));
                        }
                        let pr = e.tcpr_mut(c);
                        e.set_in(pr, "vMerge", &[], TCPR_ORDER);
                    } else {
                        target = c.child("p").map(|p| p.id);
                        let pr = e.tcpr_mut(c);
                        e.set_in(pr, "vMerge", &[("val", "restart")], TCPR_ORDER);
                    }
                }
                if let Some(Child::E(f)) = table.children.get_mut(fs[0]) {
                    if let Some(c) = f.elems_mut().filter(|x| x.is("tc")).nth(c0) {
                        c.children.extend(content);
                    }
                }
            }
            let (table, ids) = e.note_rows(was, table, sel.0.p)?;
            let (cur, target) = (e.in_copy(sel.0, &ids), target.map(|p| ids.get(&p).copied().unwrap_or(p)));
            e.subst(parent, i, 1, vec![Child::E(table)]);
            e.near(cur, target)
        })
    }
    /// Undoes a merge: the cell goes back to one column and one row.
    pub fn split_cell(&mut self, cur: TextPos) -> R<Selection> {
        let t = self.in_table_of(cur.p)?;
        self.step((cur, cur), false, |e| {
            let InTable { parent, i, mut table, row, cell } = t;
            let was = table.clone();
            let Child::E(f) = &table.children[row] else { return Err("fila no válida".into()) };
            let c = cells(f).nth(cell).ok_or("celda no válida")?.clone();
            let n = span(&c);
            if n > 1 {
                let Child::E(f) = &mut table.children[row] else { return Err("fila no válida".into()) };
                let h = f.children.iter().enumerate().filter(|(_, h)| matches!(h, Child::E(x) if x.is("tc"))).map(|x| x.0).nth(cell).ok_or("celda no válida")?;
                let mut new_items = vec![];
                for _ in 1..n {
                    let mut v = e.empty_cell(&c);
                    if let Some(p) = v.child_mut("tcPr") {
                        p.remove("gridSpan");
                    }
                    new_items.push(Child::E(v));
                }
                if let Child::E(x) = &mut f.children[h] {
                    if let Some(p) = x.child_mut("tcPr") {
                        p.remove("gridSpan");
                    }
                }
                f.children.splice(h + 1..h + 1, new_items);
            } else if vmerge(&c).is_some() {
                // From the first cell of the merge down, while they continue it.
                let ks: Vec<usize> = rows(&table).map(|x| x.0).collect();
                let from = ks.iter().position(|k| *k == row).unwrap_or(0);
                let continues = |k: usize| matches!(&table.children[k], Child::E(f) if cells(f).nth(cell).is_some_and(|x| vmerge(x) == Some(false)));
                let mut begin = from;
                while begin > 0 && continues(ks[begin]) {
                    begin -= 1;
                }
                for (n, &k) in ks.iter().enumerate().skip(begin) {
                    let Child::E(f) = &mut table.children[k] else { continue };
                    let Some(x) = f.elems_mut().filter(|x| x.is("tc")).nth(cell) else { break };
                    let m = vmerge(x);
                    if n > begin && m != Some(false) {
                        break;
                    }
                    if let Some(p) = x.child_mut("tcPr") {
                        p.remove("vMerge");
                    }
                }
            } else {
                return Err("esa celda no está combinada".into());
            }
            let (table, ids) = e.note_rows(was, table, cur.p)?;
            let cur = e.in_copy(cur, &ids);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok((cur, cur))
        })
    }
    /// New widths of the grid columns, in points: the grid, the cells and the table follow.
    pub fn column_widths(&mut self, cur: TextPos, widths: &[f32]) -> R<Selection> {
        let t = self.in_table_of(cur.p)?;
        if widths.is_empty() || widths.len() > 63 || widths.iter().any(|w| !w.is_finite() || *w < 1.) {
            return Err("anchos no válidos".into());
        }
        let tw: Vec<i64> = widths.iter().map(|w| (w * 20.).round() as i64).collect();
        self.step((cur, cur), false, |e| {
            let InTable { parent, i, mut table, .. } = t;
            let was = table.clone();
            let mut g = e.e("tblGrid", &[]);
            for w in &tw {
                g.children.push(Child::E(e.e("gridCol", &[("w", &w.to_string())])));
            }
            // How they were before a tracked change is still that.
            g.children.extend(table.child("tblGrid").and_then(|g| g.child("tblGridChange")).cloned().map(Child::E));
            match table.children.iter().position(|h| matches!(h, Child::E(x) if x.is("tblGrid"))) {
                Some(k) => table.children[k] = Child::E(g),
                None => {
                    let k = table.children.iter().position(|h| matches!(h, Child::E(x) if x.is("tblPr"))).map_or(0, |k| k + 1);
                    table.children.insert(k, Child::E(g));
                }
            }
            let total: i64 = tw.iter().sum();
            let pre = e.pre.clone();
            if let Some(w) = table.child_mut("tblPr").and_then(|p| p.child_mut("tblW")) {
                if w.attr("type").as_deref() == Some("dxa") {
                    w.set_attr(&format!("{pre}:w"), &total.to_string());
                }
            }
            for f in table.elems_mut().filter(|x| x.is("tr")) {
                let before = f.child("trPr").and_then(|p| p.child("gridBefore")).and_then(|g| g.attr("val")).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                let mut c = before;
                for x in f.elems_mut().filter(|x| x.is("tc")) {
                    let n = span(x);
                    let w: i64 = tw.iter().skip(c).take(n).sum();
                    c += n;
                    let pr = e.tcpr_mut(x);
                    e.set_in(pr, "tcW", &[("w", &w.to_string()), ("type", "dxa")], TCPR_ORDER);
                }
            }
            e.note_table(&was, &mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok((cur, cur))
        })
    }
    /// Sorts the rows by the text of some columns. Header rows stay on top.
    pub fn sort_table(&mut self, cur: TextPos, how: &SortBy) -> R<Selection> {
        let t = self.in_table_of(cur.p)?;
        if t.table.elems().filter(|x| x.is("tr")).any(|f| cells(f).any(|c| vmerge(c).is_some())) {
            return Err("la tabla tiene celdas combinadas en vertical: no se puede ordenar".into());
        }
        self.step((cur, cur), false, |e| {
            let InTable { parent, i, mut table, .. } = t;
            let ks: Vec<usize> = rows(&table).map(|x| x.0).collect();
            let fixed_layout = |f: &Elem| f.child("trPr").is_some_and(|p| p.child("tblHeader").is_some());
            let mut n = ks.iter().take_while(|k| matches!(&table.children[**k], Child::E(f) if fixed_layout(f))).count();
            if how.header {
                n = n.max(1);
            }
            paragraph_tools::can_be_sorted(ks[n.min(ks.len())..].iter().filter_map(|k| if let Child::E(f) = &table.children[*k] { Some(f) } else { None }))?;
            let key = |f: &Elem| how.keys_of(|c| match c {
                Some(c) => cells(f).nth(c).map(text_of).unwrap_or_default(),
                None => text_of(f),
            });
            let mut v: Vec<_> = ks[n.min(ks.len())..].iter().map(|k| match &table.children[*k] {
                Child::E(f) => (key(f), table.children[*k].clone()),
                h => (vec![], h.clone()),
            }).collect();
            v.light_sort_by(|a, b| how.compare(&a.0, &b.0));
            if e.doc.track_changes {
                let old = &ks[n.min(ks.len())..];
                let sorted: Vec<Elem> = v.into_iter().filter_map(|(_, h)| if let Child::E(f) = h { Some(f) } else { None }).collect();
                if sorted.iter().zip(old).all(|(f, k)| matches!(&table.children[*k], Child::E(g) if g.id == f.id)) {
                    return Ok((cur, cur));
                }
                let sorted: Vec<Elem> = sorted.into_iter().filter(|f| !e.is_gone(f)).collect();
                let (new, ids) = e.copies(&sorted, cur.p)?;
                let to = e.in_copy(cur, &ids);
                e.put_rows(&mut table, old, new);
                table_styles::forget_places(&mut table);
                e.subst(parent, i, 1, vec![Child::E(table)]);
                return Ok((to, to));
            }
            for (k, (_, h)) in ks[n.min(ks.len())..].iter().zip(v) {
                table.children[*k] = h;
            }
            table_styles::forget_places(&mut table);
            e.subst(parent, i, 1, vec![Child::E(table)]);
            Ok((cur, cur))
        })
    }
    /// The table becomes paragraphs, one per row, with a tab or another text between the cells; or
    /// one per paragraph of each cell, if what goes between them is a line break.
    pub fn table_to_text(&mut self, cur: TextPos, between: &str) -> R<Selection> {
        let between: String = between.chars().filter(|c| !c.is_control() || matches!(c, '\t' | '\n')).take(20).collect();
        let t = self.in_table_of(cur.p)?;
        self.step((cur, cur), false, |e| {
            let InTable { parent, i, table, .. } = t;
            let mut v = vec![];
            let mut target = None;
            let there: Vec<&Elem> = held(&table, "tr").into_iter().filter(|r| !e.doc.track_changes || !e.is_gone(r)).collect();
            if between == "\n" {
                for q in there.iter().flat_map(|f| held(f, "tc")).flat_map(|c| c.elems()).filter(|x| !x.is("tcPr")) {
                    // Two tables in a row would be a single one.
                    if q.is("tbl") && matches!(v.last(), Some(Child::E(x)) if x.is("tbl")) {
                        v.push(Child::E(e.e("p", &[])));
                    }
                    let q = e.tree.copy(q);
                    if target.is_none() {
                        q.walk(&mut |x| target = target.or(x.is("p").then_some(x.id)));
                    }
                    v.push(Child::E(q));
                }
                if !matches!(v.last(), Some(Child::E(x)) if x.is("p")) {
                    v.push(Child::E(e.e("p", &[])));
                }
                e.replace_blocks(parent, i, 1, v, cur.p)?;
                return e.near(cur, target);
            }
            for f in there {
                let mut p = e.e("p", &[]);
                let mut ppr = None;
                // A table in a cell goes whole after the text of its row.
                let mut whole: Vec<Child> = vec![];
                for (j, c) in held(f, "tc").into_iter().enumerate() {
                    if j > 0 {
                        let mut r = e.e("r", &[]);
                        if between == "\t" {
                            r.children.push(Child::E(e.e("tab", &[])));
                        } else {
                            let mut w = e.e("t", &[]);
                            w.children.push(Child::T(between.as_str().into()));
                            w.set_attr("xml:space", "preserve");
                            r.children.push(Child::E(w));
                        }
                        p.children.push(Child::E(r));
                    }
                    for t in held(c, "tbl").into_iter().chain(held(c, "altChunk")) {
                        if !whole.is_empty() {
                            whole.push(Child::E(e.e("p", &[])));
                        }
                        whole.push(Child::E(e.tree.copy(t)));
                    }
                    for (k, q) in held(c, "p").into_iter().enumerate() {
                        if ppr.is_none() {
                            ppr = q.child("pPr").cloned();
                        }
                        if k > 0 {
                            let mut r = e.e("r", &[]);
                            let mut w = e.e("t", &[]);
                            w.children.push(Child::T(" ".into()));
                            w.set_attr("xml:space", "preserve");
                            r.children.push(Child::E(w));
                            p.children.push(Child::E(r));
                        }
                        p.children.extend(q.children.iter().filter(|h| !matches!(h, Child::E(x) if x.is("pPr"))).map(|h| match h {
                            Child::E(x) => Child::E(e.tree.copy(x)),
                            o => o.clone(),
                        }));
                    }
                }
                if let Some(x) = ppr {
                    let x = e.tree.copy(&x);
                    p.children.insert(0, Child::E(x));
                }
                target = target.or(Some(p.id));
                v.push(Child::E(p));
                v.extend(whole);
            }
            // Word needs a paragraph after the last table, and does not join two if there is one.
            if !matches!(v.last(), Some(Child::E(x)) if x.is("p")) {
                v.push(Child::E(e.e("p", &[])));
            }
            e.replace_blocks(parent, i, 1, v, cur.p)?;
            e.near(cur, target)
        })
    }
    /// Chosen paragraphs of the body become a table; `between` separates the cells, and the first row
    /// may be the heading.
    pub fn text_to_table(&mut self, sel: Selection, between: &str, header: bool) -> R<Selection> {
        if between.is_empty() {
            return Err("falta lo que separa las celdas".into());
        }
        let (a, b) = self.normalized(sel);
        let body = self.tree.root.child("body").ok_or("el documento no tiene cuerpo")?;
        let pos = |p: u32| body.children.iter().position(|h| matches!(h, Child::E(x) if x.id == p));
        let (Some(i0), Some(i1)) = (pos(a.p), pos(b.p)) else { return Err("solo se convierten párrafos del cuerpo, fuera de las tablas".into()) };
        let ps: Vec<Elem> = body.children[i0..=i1].iter().filter_map(|h| if let Child::E(x) = h { Some(x.clone()) } else { None }).collect();
        if ps.iter().any(|x| !x.is("p") || x.child("pPr").is_some_and(|q| q.child("sectPr").is_some())) {
            return Err("en lo elegido hay algo que no es un párrafo de texto".into());
        }
        let mut ps: Vec<Elem> = ps.into_iter().filter(|p| !self.doc.track_changes || !self.is_gone(p)).collect();
        if ps.is_empty() {
            return Err("en lo elegido no hay ningún texto".into());
        }
        if self.doc.track_changes {
            // The table has a copy of what is seen, with the tabs somebody inserted and not those deleted.
            ps = tracked_blocks::joined(ps);
            ps.iter_mut().for_each(clear_changes);
        }
        // Each paragraph, cut at its tabs.
        let parts = ps.iter().map(|p| split_at(p, between)).collect::<Option<Vec<Vec<Vec<Child>>>>>();
        // A field that goes on in another paragraph would start in a cell and end in another.
        let parts = parts.ok_or("en lo elegido hay algo que no es un párrafo de texto")?;
        let n = parts.iter().map(Vec::len).max().unwrap_or(1).max(1);
        if n > new_table::MAX_TABLE.1 {
            return Err("la tabla es demasiado grande".into());
        }
        let s = &self.doc.sections[self.section_of(a.p).min(self.doc.sections.len().saturating_sub(1))];
        let useful = (s.width - s.margin[1] - s.margin[3]).max(72.);
        let width = ((useful / n as f32) * 20.) as i64;
        let id = body.id;
        self.step(sel, false, |e| {
            let mut t = e.e("tbl", &[]);
            let mut pr = e.e("tblPr", &[]);
            pr.children.push(Child::E(e.e("tblW", &[("w", "0"), ("type", "auto")])));
            let mut borders = e.e("tblBorders", &[]);
            for l in ["top", "left", "bottom", "right", "insideH", "insideV"] {
                borders.children.push(Child::E(e.e(l, &[("val", "single"), ("sz", "4"), ("space", "0"), ("color", "000000")])));
            }
            pr.children.push(Child::E(borders));
            pr.children.push(Child::E(e.e("tblLook", &[("val", "04A0")])));
            t.children.push(Child::E(pr));
            let mut g = e.e("tblGrid", &[]);
            for _ in 0..n {
                g.children.push(Child::E(e.e("gridCol", &[("w", &width.to_string())])));
            }
            t.children.push(Child::E(g));
            let mut target = None;
            for (p, cells) in ps.iter().zip(parts) {
                let mut f = e.e("tr", &[]);
                if header && target.is_none() {
                    let mut pr = e.e("trPr", &[]);
                    pr.children.push(Child::E(e.e("tblHeader", &[])));
                    f.children.push(Child::E(pr));
                }
                let ppr = p.child("pPr").cloned();
                for k in 0..n {
                    let mut c = e.e("tc", &[]);
                    let mut cp = e.e("tcPr", &[]);
                    cp.children.push(Child::E(e.e("tcW", &[("w", &width.to_string()), ("type", "dxa")])));
                    c.children.push(Child::E(cp));
                    let mut q = e.e("p", &[]);
                    if let Some(x) = &ppr {
                        q.children.push(Child::E(e.tree.copy(x)));
                    }
                    for h in cells.get(k).into_iter().flatten() {
                        q.children.push(match h {
                            Child::E(x) => Child::E(e.tree.copy(x)),
                            o => o.clone(),
                        });
                    }
                    target = target.or(Some(q.id));
                    c.children.push(Child::E(q));
                    f.children.push(Child::E(c));
                }
                t.children.push(Child::E(f));
            }
            // Word needs a paragraph after a table at the end.
            let mut v = vec![Child::E(t)];
            let last = e.tree.root.child("body").is_some_and(|c| c.children[i1 + 1..].iter().all(|h| !matches!(h, Child::E(x) if x.is("p") || x.is("tbl"))));
            if last {
                v.push(Child::E(e.e("p", &[])));
            }
            // The table before what is struck out: a paragraph just before a table cannot go. But not
            // next to another table, which it would join, nor before an empty one, which would take
            // the format of what is struck out.
            let joins = i0.checked_sub(1).and_then(|k| e.tree.root.child("body")?.children.get(k)).is_some_and(|h| matches!(h, Child::E(x) if x.is("tbl")))
                || e.tree.root.child("body").and_then(|c| c.children[i1 + 1..].iter().find_map(|h| if let Child::E(x) = h { Some(x) } else { None })).is_some_and(|x| x.is("p") && resolve::is_empty(x));
            if e.doc.track_changes && !joins {
                let rest = v.split_off(1);
                e.replace_blocks(id, i1 + 1, 0, rest, a.p)?;
                e.replace_blocks(id, i0, i1 - i0 + 1, vec![], a.p)?;
                e.replace_blocks(id, i0, 0, v, a.p)?;
            } else {
                e.replace_blocks(id, i0, i1 - i0 + 1, v, a.p)?;
            }
            e.near(a, target)
        })
    }
}

/// The content of a paragraph cut at its tabs, or at another text: runs before the first one, between
/// them and after. A field is not cut; there are none if it does not start and end here.
fn split_at(p: &Elem, between: &str) -> Option<Vec<Vec<Child>>> {
    let mut p = p.clone();
    // Fields open at each point.
    let mut open = 0u32;
    for r in p.elems_mut().filter(|r| r.is("r")) {
        for h in std::mem::take(&mut r.children) {
            match h {
                Child::E(x) if x.is("fldChar") => {
                    match x.attr("fldCharType").as_deref() {
                        Some("begin") => open += 1,
                        Some("end") => open = open.checked_sub(1)?,
                        _ => {}
                    }
                    r.children.push(Child::E(x));
                }
                h if open > 0 => r.children.push(h),
                Child::E(mut t) if between == "\t" && t.is("tab") => {
                    t.name = CUT.into();
                    r.children.push(Child::E(t));
                }
                Child::E(t) if t.is("t") && text_of(&t).contains(between) => {
                    for (k, s) in text_of(&t).split(between).enumerate() {
                        if k > 0 {
                            let mut m = t.childless();
                            m.name = CUT.into();
                            r.children.push(Child::E(m));
                        }
                        // The space after the sign is not of the cell.
                        let s = if k > 0 { s.trim_start_matches(' ') } else { s };
                        if !s.is_empty() {
                            let mut x = t.childless();
                            set_t(&mut x, s);
                            r.children.push(Child::E(x));
                        }
                    }
                }
                h => r.children.push(h),
            }
        }
    }
    (open == 0).then(|| split_at_marks(&p))
}
/// Where a cell ends, only while it is worked out.
const CUT: &str = "cut";
fn split_at_marks(p: &Elem) -> Vec<Vec<Child>> {
    let mut v: Vec<Vec<Child>> = vec![vec![]];
    for h in &p.children {
        match h {
            Child::E(x) if x.is("pPr") => {}
            Child::E(r) if r.is("r") && r.elems().any(|y| y.is(CUT)) => {
                let rpr = r.child("rPr").cloned();
                let fresh = |children: Vec<Child>| {
                    let mut n = r.childless();
                    n.children.extend(rpr.clone().map(Child::E));
                    n.children.extend(children);
                    n
                };
                let mut current = vec![];
                for y in &r.children {
                    match y {
                        Child::E(z) if z.is("rPr") => {}
                        Child::E(z) if z.is(CUT) => {
                            if !current.is_empty() {
                                v.last_mut().expect("hay una").push(Child::E(fresh(std::mem::take(&mut current))));
                            }
                            v.push(vec![]);
                        }
                        o => current.push(o.clone()),
                    }
                }
                if !current.is_empty() {
                    v.last_mut().expect("hay una").push(Child::E(fresh(current)));
                }
            }
            o => v.last_mut().expect("hay una").push(o.clone()),
        }
    }
    v
}
