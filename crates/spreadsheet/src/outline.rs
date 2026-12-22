//! Outline: grouped rows and columns (`outlineLevel`), folding them, and Data > Subtotals.
//! Levels are kept as runs, so nothing here walks every row of the sheet.
use ooxml::light_sort::LightSort as _;
use crate::edit::{Editor, R};
use crate::dump::{insert, Changes};
use crate::{Workbook, Range, MAX_COLS, MAX_ROWS};
use ooxml::tree::Tree;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Deepest level Excel allows.
pub const MAX_LEVEL: u8 = 7;

/// Levels along one axis: start, end (excluded) and level above zero, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Levels(Vec<(u32, u32, u8)>);

impl Levels {
    pub fn level(&self, i: u32) -> u8 {
        let k = self.0.partition_point(|t| t.1 <= i);
        self.0.get(k).filter(|t| t.0 <= i).map_or(0, |t| t.2)
    }
    pub fn maximum(&self) -> u8 {
        self.0.iter().map(|t| t.2).max().unwrap_or(0)
    }
    pub fn empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn runs(&self) -> &[(u32, u32, u8)] {
        &self.0
    }
    /// Adds `[a, b)` at level `n`, after everything already there (reading in order).
    pub(crate) fn add(&mut self, a: u32, b: u32, n: u8) {
        let n = n.min(MAX_LEVEL);
        let a = a.max(self.0.last().map_or(0, |t| t.1));
        if n == 0 || b <= a {
            return;
        }
        match self.0.last_mut() {
            Some(t) if t.1 == a && t.2 == n => t.1 = b,
            _ => self.0.push((a, b, n)),
        }
    }
    /// Raises or lowers by `d` the level of `a..=b`.
    pub(crate) fn change(&mut self, a: u32, b: u32, d: i8) {
        let mut points: Vec<u32> = self.0.iter().flat_map(|t| [t.0, t.1]).chain([a, b + 1]).collect();
        points.light_sort();
        points.dedup();
        let mut new = Levels::default();
        for w in points.windows(2) {
            let mut n = self.level(w[0]);
            if w[0] >= a && w[1] <= b + 1 {
                n = (n as i8 + d).clamp(0, MAX_LEVEL as i8) as u8;
            }
            new.add(w[0], w[1], n);
        }
        *self = new;
    }
    /// Groups at level `n`: widest stretches with that level or deeper, inclusive, touching `from..=until`.
    pub fn groups(&self, n: u8, from: u32, until: u32) -> Vec<(u32, u32)> {
        let mut v: Vec<(u32, u32)> = vec![];
        for t in self.0.iter().filter(|t| t.2 >= n) {
            match v.last_mut() {
                Some(g) if g.1 + 1 == t.0 => g.1 = t.1 - 1,
                _ => {
                    if v.last().is_some_and(|g| g.0 > until) {
                        break;
                    }
                    v.push((t.0, t.1 - 1));
                }
            }
        }
        v.retain(|g| g.1 >= from && g.0 <= until);
        v
    }
    /// The group at level `n` holding `i`.
    pub fn group(&self, n: u8, i: u32) -> Option<(u32, u32)> {
        self.groups(n, i, i).into_iter().next()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub rows: Levels,
    pub columns: Levels,
    /// Summary rows and columns of folded groups (`collapsed="1"`).
    pub collapsed_rows: BTreeSet<u32>,
    pub collapsed_cols: BTreeSet<u32>,
    /// Summary row below each group, and summary column to its right.
    pub below: bool,
    pub right_side: bool,
}
impl Default for Outline {
    fn default() -> Self {
        Outline { rows: Levels::default(), columns: Levels::default(), collapsed_rows: BTreeSet::new(), collapsed_cols: BTreeSet::new(), below: true, right_side: true }
    }
}
impl Outline {
    pub fn axis(&self, rows: bool) -> &Levels {
        if rows { &self.rows } else { &self.columns }
    }
    pub fn collapsed(&self, rows: bool) -> &BTreeSet<u32> {
        if rows { &self.collapsed_rows } else { &self.collapsed_cols }
    }
    /// Row or column with the button of a group.
    pub fn summary(&self, rows: bool, g: (u32, u32)) -> Option<u32> {
        let (max, after) = if rows { (MAX_ROWS, self.below) } else { (MAX_COLS, self.right_side) };
        if after { (g.1 + 1 < max).then_some(g.1 + 1) } else { g.0.checked_sub(1) }
    }
    /// The group whose summary is `i`, if it is one.
    pub fn from_summary(&self, rows: bool, i: u32) -> Option<(u32, u32)> {
        let e = self.axis(rows);
        let after = if rows { self.below } else { self.right_side };
        let neighbor = if after { i.checked_sub(1)? } else { i + 1 };
        let n = e.level(i) + 1;
        (e.level(neighbor) >= n).then(|| e.group(n, neighbor)).flatten()
    }
    fn axis_mut(&mut self, rows: bool) -> (&mut Levels, &mut BTreeSet<u32>) {
        if rows { (&mut self.rows, &mut self.collapsed_rows) } else { (&mut self.columns, &mut self.collapsed_cols) }
    }
}

/// Rows or columns of `a..=b` that show when its group at level `n` opens:
/// subgroups that stay folded keep their rows hidden.
fn visible(e: &Outline, rows: bool, a: u32, b: u32, n: u8, o: &mut Vec<(u32, u32)>) {
    let mut from = a;
    for (ga, gb) in e.axis(rows).groups(n + 1, a, b) {
        let (ga, gb) = (ga.max(a), gb.min(b));
        if from < ga {
            o.push((from, ga - 1));
        }
        let open_call = e.summary(rows, (ga, gb)).is_none_or(|r| !e.collapsed(rows).contains(&r));
        if open_call {
            visible(e, rows, ga, gb, n + 1, o);
        }
        from = gb + 1;
    }
    if from <= b {
        o.push((from, b));
    }
}

/// First, last and size of rows that follow each other with the same size.
pub(crate) type Run = (u32, u32, f32);
pub(crate) fn runs_of(v: impl Iterator<Item = (u32, f32)>) -> Vec<Run> {
    let mut o: Vec<Run> = vec![];
    for (f, t) in v {
        match o.last_mut() {
            Some(x) if x.1 + 1 == f && x.2 == t => x.1 = f,
            _ => o.push((f, f, t)),
        }
    }
    o
}

impl Editor {
    /// Shows or hides rows or columns `a..=b`, keeping the size they had.
    pub(crate) fn show(&mut self, l: &mut Workbook, i: usize, rows: bool, a: u32, b: u32, show: bool) {
        let h = Arc::make_mut(&mut l.sheets[i]);
        let k = &mut self.k[i];
        if rows {
            if show {
                let default = h.height.default.max(1.) as f32;
                let mut back = vec![];
                for f in a..=b {
                    if h.height.size(f) > 0. {
                        continue;
                    }
                    let t = h.previous_heights.remove(&f).unwrap_or(default);
                    k.rows.entry(f).or_default().0 = Some((t, h.fixed_heights.binary_search(&f).is_ok()));
                    back.push((f, t));
                }
                for x in runs_of(back.into_iter()) {
                    h.height.set(x.0, x.1, x.2);
                }
            } else {
                for f in a..=b {
                    let t = h.height.size(f) as f32;
                    if t > 0. {
                        h.previous_heights.insert(f, t);
                        k.rows.entry(f).or_default().0 = Some((0., false));
                    }
                }
                h.height.set(a, b, 0.);
            }
        } else {
            let default = h.width.default.max(8.) as f32;
            for c in a..=b {
                let w = h.width.size(c) as f32;
                if show && w == 0. {
                    let w = h.previous_widths.remove(&c).unwrap_or(default);
                    h.width.set(c, c, w);
                    k.cols.push((c, c, Some(w), None));
                } else if !show && w > 0. {
                    h.previous_widths.insert(c, w);
                    h.width.set(c, c, 0.);
                    k.cols.push((c, c, Some(0.), None));
                }
            }
        }
    }
    /// Rows `a..=b` will be written again with their outline attributes.
    fn mark(&mut self, i: usize, rows: bool, a: u32, b: u32) {
        let k = &mut self.k[i];
        k.outline = true;
        if rows {
            for f in a..=b.min(MAX_ROWS - 1) {
                k.rows.entry(f).or_default();
            }
        }
    }
    fn outline_unlocked(&self, l: &Workbook, i: usize) -> R<()> {
        if self.is_csv() {
            return Err("Un CSV no guarda grupos: guárdalo antes como Excel".into());
        }
        if l.sheets[i].protected {
            return Err("La hoja está protegida".into());
        }
        Ok(())
    }
    /// Groups (or ungroups) rows or columns `a..=b`, one level more (or less).
    pub fn group(&mut self, l: &mut Workbook, i: usize, rows: bool, a: u32, b: u32, on: bool) -> R<()> {
        self.outline_unlocked(l, i)?;
        let (a, b) = (a.min(b), a.max(b));
        let e = &l.sheets[i].outline;
        let runs = e.axis(rows).runs();
        let inside = runs.iter().filter(|t| t.0 <= b && t.1 > a);
        if on {
            if inside.clone().any(|t| t.2 >= MAX_LEVEL) {
                return Err("Como mucho se agrupan 7 niveles".into());
            }
            if rows && b - a > 1_000_000 {
                return Err("Son demasiadas filas de una vez".into());
            }
        } else if inside.clone().next().is_none() {
            return Err(if rows { "Esas filas no están agrupadas" } else { "Esas columnas no están agrupadas" }.into());
        }
        let focus = if rows { Range { f0: a, c0: 0, f1: b, c1: MAX_COLS - 1 } } else { Range { f0: 0, c0: a, f1: MAX_ROWS - 1, c1: b } };
        self.whole(l, (i, focus), |s, l| {
            let h = Arc::make_mut(&mut l.sheets[i]);
            let (n, collapsed) = h.outline.axis_mut(rows);
            n.change(a, b, if on { 1 } else { -1 });
            // A group that no longer exists cannot stay folded.
            let remove: Vec<u32> = collapsed.range(a.saturating_sub(1)..=b.saturating_add(1)).copied().collect();
            for r in remove {
                if h.outline.from_summary(rows, r).is_none() {
                    h.outline.axis_mut(rows).1.remove(&r);
                }
            }
            s.mark(i, rows, a.saturating_sub(1), b + 1);
            Ok(())
        })
    }
    /// Folds or unfolds the group under `pos`, or the one whose summary is `pos`.
    pub fn detail(&mut self, l: &mut Workbook, i: usize, rows: bool, pos: u32, show: bool) -> R<()> {
        self.outline_unlocked(l, i)?;
        let e = &l.sheets[i].outline;
        let n = e.axis(rows).level(pos);
        let g = match e.from_summary(rows, pos) {
            Some(g) => Some((g, n + 1)),
            None => (n > 0).then(|| e.axis(rows).group(n, pos).map(|g| (g, n))).flatten(),
        };
        let Some((g, n)) = g else { return Err("Aquí no hay ningún grupo".into()) };
        self.fold(l, i, rows, g, n, !show)
    }
    /// Button of a group in the margin: folds it if open, unfolds it if folded.
    pub fn group_button(&mut self, l: &mut Workbook, i: usize, rows: bool, summary: u32) -> R<()> {
        let e = &l.sheets[i].outline;
        let Some(g) = e.from_summary(rows, summary) else { return Err("Aquí no hay ningún grupo".into()) };
        let n = e.axis(rows).level(summary) + 1;
        let collapsed = e.collapsed(rows).contains(&summary);
        self.fold(l, i, rows, g, n, !collapsed)
    }
    fn fold(&mut self, l: &mut Workbook, i: usize, rows: bool, g: (u32, u32), n: u8, fold: bool) -> R<()> {
        let focus = if rows { Range { f0: g.0, c0: 0, f1: g.1, c1: MAX_COLS - 1 } } else { Range { f0: 0, c0: g.0, f1: MAX_ROWS - 1, c1: g.1 } };
        self.whole(l, (i, focus), |s, l| {
            let e = l.sheets[i].outline.clone();
            let r = e.summary(rows, g);
            {
                let h = Arc::make_mut(&mut l.sheets[i]);
                let p = h.outline.axis_mut(rows).1;
                if let Some(r) = r {
                    if fold {
                        p.insert(r);
                    } else {
                        p.remove(&r);
                    }
                }
            }
            if fold {
                s.show(l, i, rows, g.0, g.1, false);
            } else {
                let mut v = vec![];
                visible(&l.sheets[i].outline, rows, g.0, g.1, n, &mut v);
                for (a, b) in v {
                    s.show(l, i, rows, a, b, true);
                }
            }
            s.mark(i, rows, g.0, r.unwrap_or(g.1).max(g.1));
            Ok(())
        })
    }
    /// Level button: shows levels up to `n` and folds the rest.
    pub fn outline_level(&mut self, l: &mut Workbook, i: usize, rows: bool, n: u8) -> R<()> {
        self.outline_unlocked(l, i)?;
        let e = l.sheets[i].outline.clone();
        let runs = e.axis(rows).runs().to_vec();
        let (Some(a), Some(b)) = (runs.first().map(|t| t.0), runs.last().map(|t| t.1 - 1)) else { return Err("La hoja no tiene grupos".into()) };
        let focus = if rows { Range { f0: a, c0: 0, f1: b, c1: MAX_COLS - 1 } } else { Range { f0: 0, c0: a, f1: MAX_ROWS - 1, c1: b } };
        self.whole(l, (i, focus), |s, l| {
            let mut folded = BTreeSet::new();
            for m in n.max(1)..=MAX_LEVEL {
                for g in e.axis(rows).groups(m, 0, u32::MAX) {
                    folded.extend(e.summary(rows, g));
                }
            }
            {
                let h = Arc::make_mut(&mut l.sheets[i]);
                let p = h.outline.axis_mut(rows).1;
                p.retain(|x| *x < a.saturating_sub(1) || *x > b + 1);
                p.extend(folded);
            }
            for (x, y, m) in runs {
                s.show(l, i, rows, x, y - 1, m < n);
            }
            s.mark(i, rows, a.saturating_sub(1), b + 1);
            Ok(())
        })
    }
    /// Takes the outline away from rows or columns, showing what it kept folded.
    pub fn remove_outline(&mut self, l: &mut Workbook, i: usize, rows: bool) -> R<()> {
        self.outline_unlocked(l, i)?;
        let e = l.sheets[i].outline.clone();
        let runs = e.axis(rows).runs().to_vec();
        let (Some(a), Some(b)) = (runs.first().map(|t| t.0), runs.last().map(|t| t.1 - 1)) else { return Err("No hay grupos que quitar".into()) };
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            for g in e.axis(rows).groups(1, 0, u32::MAX) {
                if e.summary(rows, g).is_some_and(|r| e.collapsed(rows).contains(&r)) {
                    s.show(l, i, rows, g.0, g.1, true);
                }
            }
            let h = Arc::make_mut(&mut l.sheets[i]);
            let (n, p) = h.outline.axis_mut(rows);
            *n = Levels::default();
            p.clear();
            s.mark(i, rows, a.saturating_sub(1), b + 1);
            Ok(())
        })
    }
}

/// Data > Subtotals: a total row after each change in one column, and an outline.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtotals {
    /// The table, with its header row.
    pub range: Range,
    /// Column whose changes start a new group.
    pub by: u32,
    /// Code of SUBTOTAL: 9 sum, 3 count, 1 average, 4 max, 5 min, 6 product.
    pub function: u8,
    pub columns: Vec<u32>,
}
/// Functions offered, by SUBTOTAL code.
pub const FUNCTIONS: [(u8, &str); 6] = [(9, "Suma"), (3, "Cuenta"), (1, "Promedio"), (4, "Máx."), (5, "Mín."), (6, "Producto")];
const MAX_GROUPS: usize = 2000;

impl Editor {
    /// Adds the totals and the outline. Returns where the table ends up.
    pub fn subtotals(&mut self, l: &mut Workbook, i: usize, s: &Subtotals) -> R<Range> {
        self.outline_unlocked(l, i)?;
        let r = s.range;
        if r.f1 <= r.f0 {
            return Err("Elige una tabla con títulos y al menos una fila de datos".into());
        }
        if s.columns.is_empty() {
            return Err("Elige al menos una columna que totalizar".into());
        }
        if !(r.c0..=r.c1).contains(&s.by) || s.columns.iter().any(|c| !(r.c0..=r.c1).contains(c)) {
            return Err("Las columnas tienen que ser de la tabla".into());
        }
        // Groups of data rows with the same value in `by`, compared without case.
        let h = l.sheets[i].clone();
        let key = |f: u32| l.visible(&h, f, s.by).to_lowercase();
        let mut groups: Vec<(u32, u32, String)> = vec![];
        for f in r.f0 + 1..=r.f1 {
            let k = key(f);
            match groups.last_mut() {
                Some(g) if g.2.to_lowercase() == k => g.1 = f,
                _ => groups.push((f, f, l.visible(&h, f, s.by))),
            }
            if groups.len() > MAX_GROUPS {
                return Err(format!("Salen más de {MAX_GROUPS} grupos: ordena antes la tabla por esa columna"));
            }
        }
        let n = groups.len() as u32;
        let focus = Range { f1: r.f1 + n + 1, ..r };
        self.whole(l, (i, focus), |e, l| {
            // One row after each group and one for the grand total, in a single pass.
            let pos: Vec<u32> = groups.iter().map(|g| g.1 + 1).chain([r.f1 + 1]).collect();
            e.insert_rows_at(l, i, pos)?;
            let mut v = vec![];
            let bold = |e: &mut Editor, l: &mut Workbook, f: u32, c: u32| e.derive(l, l.sheets[i].style(f, c), &crate::Restyle::Bold(true));
            let total = |e: &mut Editor, l: &mut Workbook, v: &mut Vec<_>, f: u32, text: String, a: u32, b: u32| -> R<()> {
                let st = bold(e, l, f, s.by)?;
                v.push((f, s.by, Some(crate::edit::Content::from_value(crate::eval::Value::Txt(text))), Some(st)));
                for &c in &s.columns {
                    let col = crate::letters(c);
                    let x = crate::edit::Content { formula: Some(format!("SUBTOTAL({},{col}{}:{col}{})", s.function, a + 1, b + 1)), ..crate::edit::Content::empty() };
                    let st = bold(e, l, f, c)?;
                    v.push((f, c, Some(x), Some(st)));
                }
                Ok(())
            };
            let mut level = Levels::default();
            for (j, g) in groups.iter().enumerate() {
                let (a, b) = (g.0 + j as u32, g.1 + j as u32);
                let title = format!("{} Total", if g.2.is_empty() { crate::labels::label("(vacío)") } else { &g.2 });
                total(e, l, &mut v, b + 1, title, a, b)?;
                level.change(a, b, 1);
            }
            let end = r.f1 + n;
            total(e, l, &mut v, end + 1, crate::labels::label("Total general").to_string(), r.f0 + 1, end)?;
            e.change_unrecorded(l, vec![(i, v)])?;
            let h = Arc::make_mut(&mut l.sheets[i]);
            h.outline.rows.change(r.f0 + 1, end, 1);
            for t in level.runs() {
                h.outline.rows.change(t.0, t.1 - 1, 1);
            }
            e.mark(i, true, r.f0, end + 1);
            Ok(focus)
        })
    }
}

/// Writes the outline of the sheet into its `cols`, `sheetFormatPr` and `sheetPr`.
pub(crate) fn dump(a: &mut Tree, pre: &str, e: &Outline, k: &Changes, order: &[&str]) {
    if !k.outline {
        return;
    }
    // Columns: split the `col` entries at the edges of every stretch, then mark them.
    for &(x, y, _) in e.columns.runs() {
        crate::dump::columns(a, pre, x, y - 1, None, None);
    }
    if let Some(cols) = a.root.child_mut("cols") {
        for c in cols.elems_mut() {
            let Some(x) = c.attr("min").and_then(|m| m.parse::<u32>().ok()).and_then(|m| m.checked_sub(1)) else { continue };
            match e.columns.level(x) {
                0 => c.remove_attr("outlineLevel"),
                n => c.set_attr("outlineLevel", &n.to_string()),
            }
            let y = c.attr("max").and_then(|m| m.parse::<u32>().ok()).map_or(x, |m| m.saturating_sub(1));
            if e.collapsed_cols.range(x..=y).next().is_some() {
                c.set_attr("collapsed", "1");
            } else {
                c.remove_attr("collapsed");
            }
        }
    }
    if a.root.child("sheetFormatPr").is_none() {
        let mut f = a.new(&format!("{pre}sheetFormatPr"));
        f.set_attr("defaultRowHeight", "15");
        insert(&mut a.root, f, order);
    }
    if let Some(f) = a.root.child_mut("sheetFormatPr") {
        for (n, m) in [("outlineLevelRow", e.rows.maximum()), ("outlineLevelCol", e.columns.maximum())] {
            if m > 0 {
                f.set_attr(n, &m.to_string());
            } else {
                f.remove_attr(n);
            }
        }
    }
}

/// Outline attributes of row `f`.
pub(crate) fn row_attrs(e: &Outline, f: u32) -> [(&'static str, Option<String>); 2] {
    let n = e.rows.level(f);
    [("outlineLevel", (n > 0).then(|| n.to_string())), ("collapsed", e.collapsed_rows.contains(&f).then(|| "1".into()))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    #[test]
    fn levels_by_runs() {
        let mut n = Levels::default();
        n.change(2, 9, 1);
        n.change(4, 5, 1);
        assert_eq!(n.runs(), &[(2, 4, 1), (4, 6, 2), (6, 10, 1)]);
        assert_eq!((n.level(1), n.level(2), n.level(5), n.level(9), n.level(10)), (0, 1, 2, 1, 0));
        assert_eq!(n.groups(1, 0, 100), vec![(2, 9)]);
        assert_eq!(n.groups(2, 0, 100), vec![(4, 5)]);
        n.change(4, 5, -1);
        assert_eq!(n.runs(), &[(2, 10, 1)]);
        n.change(0, 20, -1);
        assert!(n.empty());
    }

    #[test]
    fn group_fold_and_save() {
        let (mut l, mut e) = workbook(&["a;1", "b;2", "c;3", "d;4", "e;5", "f;6", "g;7"]);
        // Rows 2..4 (B..D) and inside them row 3.
        e.group(&mut l, 0, true, 1, 3, true).unwrap();
        e.group(&mut l, 0, true, 2, 2, true).unwrap();
        e.group(&mut l, 0, false, 1, 1, true).unwrap();
        let h = &l.sheets[0];
        assert_eq!((h.outline.rows.level(2), h.outline.rows.level(4)), (2, 0));
        // Fold the inner group from its summary row, then the outer one.
        e.detail(&mut l, 0, true, 3, false).unwrap();
        assert_eq!(l.sheets[0].height.size(2), 0.);
        e.group_button(&mut l, 0, true, 4).unwrap();
        assert!((1..=3).all(|f| l.sheets[0].height.size(f) == 0.));
        // Opening the outer group leaves the inner one folded.
        e.group_button(&mut l, 0, true, 4).unwrap();
        assert_eq!((l.sheets[0].height.size(1) > 0., l.sheets[0].height.size(2), l.sheets[0].height.size(3) > 0.), (true, 0., true));
        let b = e.bytes(&l).unwrap();
        let mut l2 = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e2 = Editor::new(b, false).unwrap();
        let h = &l2.sheets[0];
        assert_eq!(h.outline.rows, l.sheets[0].outline.rows);
        assert_eq!(h.outline.columns.level(1), 1);
        assert!(h.outline.collapsed_rows.contains(&3));
        assert_eq!(h.height.size(2), 0.);
        // Level 1 folds everything; level 3 opens everything.
        e2.outline_level(&mut l2, 0, true, 1).unwrap();
        assert!((1..=3).all(|f| l2.sheets[0].height.size(f) == 0.));
        e2.outline_level(&mut l2, 0, true, 3).unwrap();
        assert!((1..=3).all(|f| l2.sheets[0].height.size(f) > 0.));
        e2.remove_outline(&mut l2, 0, true).unwrap();
        assert!(l2.sheets[0].outline.rows.empty());
        e2.undo(&mut l2, false);
        assert!(!l2.sheets[0].outline.rows.empty());
        assert!(e2.group(&mut l2, 0, true, 5, 6, false).is_err());
    }

    #[test]
    fn subtotals_with_outline() {
        let (mut l, mut e) = workbook(&["Zona;Ventas;Uds", "Norte;10;1", "norte;5;2", "Sur;20;3", "Este;7;4", "Este;1;5", "fin;;"]);
        let s = Subtotals { range: Range::read("A1:C6").unwrap(), by: 0, function: 9, columns: vec![1, 2] };
        let r = e.subtotals(&mut l, 0, &s).unwrap();
        assert_eq!(r, Range::read("A1:C10").unwrap());
        let ve = |l: &Workbook, a: &str| {
            let p = crate::cell_ref(a).unwrap();
            l.visible(&l.sheets[0], p.0, p.1)
        };
        assert_eq!((ve(&l, "A4"), ve(&l, "B4"), ve(&l, "C4")), ("Norte Total".into(), "15".into(), "3".into()));
        assert_eq!((ve(&l, "A6"), ve(&l, "B6")), ("Sur Total".into(), "20".into()));
        assert_eq!((ve(&l, "A9"), ve(&l, "B9")), ("Este Total".into(), "8".into()));
        // The grand total skips the other subtotals.
        assert_eq!((ve(&l, "A10"), ve(&l, "B10"), ve(&l, "A11")), ("Total general".into(), "43".into(), "fin".into()));
        let n = &l.sheets[0].outline.rows;
        assert_eq!((0..11).map(|f| n.level(f)).collect::<Vec<_>>(), vec![0, 2, 2, 1, 2, 1, 2, 2, 1, 0, 0]);
        // Level 2 leaves only the totals.
        e.outline_level(&mut l, 0, true, 2).unwrap();
        assert_eq!((l.sheets[0].height.size(1), l.sheets[0].height.size(3) > 0.), (0., true));
        let b = e.bytes(&l).unwrap();
        // To open it with other programs: ESQUEMA=/path/file.xlsx cargo test subtotals_with_outline
        if let Ok(p) = std::env::var("ESQUEMA") {
            std::fs::write(p, &b).unwrap();
        }
        let l2 = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(l2.sheets[0].outline.rows, l.sheets[0].outline.rows);
        assert_eq!(ve(&l2, "B10"), "43");
        // One undo step takes it all back.
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!((ve(&l, "A4"), ve(&l, "A7")), ("Sur".into(), "fin".into()));
        assert!(l.sheets[0].outline.rows.empty());
    }

    /// cargo test --release -p spreadsheet time_subtotals -- --ignored --nocapture
    #[test]
    #[ignore]
    fn time_subtotals() {
        let rows: Vec<String> = std::iter::once("Grupo;Valor".to_string()).chain((0..20_000).map(|i| format!("g{:03};{i}", i / 400))).collect();
        let v: Vec<&str> = rows.iter().map(String::as_str).collect();
        let (l, mut e) = workbook(&v);
        let b = e.bytes(&l).unwrap();
        let mut l = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let t = std::time::Instant::now();
        let s = Subtotals { range: Range { f0: 0, c0: 0, f1: 20_000, c1: 1 }, by: 0, function: 9, columns: vec![1] };
        e.subtotals(&mut l, 0, &s).unwrap();
        eprintln!("subtotales de 20.000 filas en 50 grupos: {:?}", t.elapsed());
    }
}
