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
    /// The same levels with their stretches in other places, in order.
    pub(crate) fn moved(&self, to: impl Fn(u32, u32) -> Vec<(u32, u32)>) -> Levels {
        let mut new = Levels::default();
        for (a, b, n) in &self.0 {
            to(*a, *b).into_iter().for_each(|(a, b)| new.add(a, b, *n));
        }
        new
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
    pub(crate) fn axis_mut(&mut self, rows: bool) -> (&mut Levels, &mut BTreeSet<u32>) {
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

impl crate::Sheet {
    /// Whether the group of a summary is folded: it says so, or all of it is hidden and not by a filter, as in the
    /// files that do not say it.
    pub fn folded(&self, rows: bool, summary: u32) -> bool {
        let e = &self.outline;
        let axis = if rows { &self.height } else { &self.width };
        e.collapsed(rows).contains(&summary) || e.from_summary(rows, summary).is_some_and(|(a, b)| axis.pos(b + 1) - axis.pos(a) == 0. && !(rows && (a..=b).any(|f| self.filtered(f))))
    }
}

impl Editor {
    /// Shows or hides rows or columns `a..=b`, keeping the size they had.
    pub(crate) fn show(&mut self, l: &mut Workbook, i: usize, rows: bool, a: u32, b: u32, show: bool) {
        let h = Arc::make_mut(&mut l.sheets[i]);
        let k = &mut self.k[i];
        if rows {
            if show {
                let default = h.usual_height();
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
            let mut new = vec![];
            for c in a..=b {
                let w = h.width.size(c) as f32;
                if show && w == 0. {
                    new.push((c, h.previous_widths.remove(&c).unwrap_or(default)));
                } else if !show && w > 0. {
                    h.previous_widths.insert(c, w);
                    new.push((c, 0.));
                }
            }
            for (a, b, w) in runs_of(new.into_iter()) {
                h.width.set(a, b, w);
                k.column((a, b, Some(w), None));
            }
        }
    }
    /// Rows `a..=b` will be written again with their outline attributes.
    pub(crate) fn mark(&mut self, i: usize, rows: bool, a: u32, b: u32) {
        let k = &mut self.k[i];
        k.outline = true;
        if rows {
            for f in a..=b.min(MAX_ROWS - 1) {
                k.rows.entry(f).or_default();
            }
        }
    }
    pub(crate) fn outline_unlocked(&self, l: &Workbook, i: usize) -> R<()> {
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
            if rows {
                s.count_shown(l);
            }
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
        let folded = l.sheets[i].folded(rows, summary);
        self.fold(l, i, rows, g, n, !folded)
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
            if rows {
                s.count_shown(l);
            }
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
            if rows {
                s.count_shown(l);
            }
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
            if rows {
                s.count_shown(l);
            }
            Ok(())
        })
    }
}

pub use crate::subtotals::{Subtotals, FUNCTIONS};

/// Writes the outline of the sheet into its `cols`, `sheetFormatPr` and `sheetPr`.
pub(crate) fn dump(a: &mut Tree, pre: &str, e: &Outline, k: &Changes, order: &[&str]) {
    if !k.outline {
        return;
    }
    // Columns: split the `col` entries at the edges of every stretch, then mark them.
    // The one that says whether a group is folded needs an entry too.
    let mut edges: Vec<_> = e.columns.runs().iter().map(|&(x, y, _)| (x, y - 1, None, None)).collect();
    edges.extend(e.collapsed_cols.iter().map(|&c| (c, c, None, None)));
    edges.sort_by_key(|t| t.0);
    crate::dump::columns_apart(a, pre, 1., &edges, &|c| e.columns.level(c) | u8::from(e.collapsed_cols.contains(&c)) << 7);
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
    use crate::stylize::Restyle;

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

    /// Hiding, showing and formatting all the columns again and again leaves what doing it once does.
    #[test]
    fn columns_do_not_pile_up() {
        let (mut l, mut e) = workbook(&["a;1", "b;2"]);
        e.width(&mut l, 0, 3, 5, 200.).unwrap();
        let all = Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 };
        let two = Range { c0: 1, c1: 2, ..all };
        for i in 0..200 {
            e.show(&mut l, 0, false, 0, MAX_COLS - 1, false);
            e.show(&mut l, 0, false, 0, MAX_COLS - 1, true);
            e.style(&mut l, 0, all, &|_, _| vec![Restyle::Bold(i % 2 == 0)]).unwrap();
            e.style(&mut l, 0, two, &|_, _| vec![Restyle::Italic(true)]).unwrap();
            e.width(&mut l, 0, 7, 7, 100. + i as f32).unwrap();
        }
        assert!(e.k[0].cols.len() < 140, "{}", e.k[0].cols.len());
        assert!(l.sheets[0].col_styles.len() < 6, "{:?}", l.sheets[0].col_styles);
        let b = e.bytes(&l).unwrap();
        let mut q = ooxml::Package::from_bytes(b).unwrap();
        let part = q.names().find(|n| n.contains("worksheets/sheet")).unwrap().to_string();
        let x = String::from_utf8(q.part(&part).unwrap()).unwrap();
        assert!(x.matches("<col ").count() < 12, "{x}");
        // Side by side but not one after another.
        [20, 22, 21, 23].iter().for_each(|c| e.width(&mut l, 0, *c, *c, 91.).unwrap());
        let x = String::from_utf8(ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap().part(&part).unwrap()).unwrap();
        assert!(x.contains("min=\"21\" max=\"24\""), "{x}");
        let r = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        for c in 0..12 {
            assert_eq!(r.sheets[0].width.size(c), l.sheets[0].width.size(c), "{c}");
            let look = |l: &Workbook| { let f = l.styles.font(l.styles.style(l.sheets[0].style(5, c))); (f.bold, f.italic) };
            assert_eq!(look(&r), look(&l), "{c}");
        }
    }
    /// Rows formatted over columns that have a format, and the whole sheet over rows that have one,
    /// make no cells but where columns with different formats need them.
    #[test]
    fn whole_rows_and_sheets_make_no_cells() {
        let all = Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 };
        let rows = |f0, f1| Range { f0, f1, ..all };
        let (mut l, mut e) = workbook(&["a;1", "b;2"]);
        let had = l.sheets[0].num_cells();
        e.style(&mut l, 0, all, &|_, _| vec![Restyle::Italic(true)]).unwrap();
        e.style(&mut l, 0, rows(10, 210), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        e.style(&mut l, 0, rows(20, 30), &|_, _| vec![Restyle::Strike(true)]).unwrap();
        e.style(&mut l, 0, all, &|_, _| vec![Restyle::Underline(true)]).unwrap();
        assert_eq!(l.sheets[0].num_cells(), had);
        // Bold, italic, struck out and underlined.
        let look = |l: &Workbook, f: u32, c: u32| {
            let x = l.styles.font(l.styles.style(l.sheets[0].style(f, c)));
            (x.bold, x.italic, x.strike, x.underline)
        };
        let seen = |l: &Workbook| [(0, 0), (0, 9), (5, 9), (10, 0), (15, 16_000), (25, 3), (300, 3)].map(|(f, c)| look(l, f, c));
        let (t, f) = (true, false);
        assert_eq!(seen(&l), [(f, t, f, t), (f, t, f, t), (f, t, f, t), (t, t, f, t), (t, t, f, t), (t, t, t, t), (f, t, f, t)]);
        // Two columns without the format of the rest: only they have cells in the rows.
        e.style(&mut l, 0, Range { c0: 2, c1: 3, ..all }, &|_, _| vec![Restyle::Italic(false)]).unwrap();
        let had = l.sheets[0].num_cells();
        e.style(&mut l, 0, rows(400, 409), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        assert!(l.sheets[0].num_cells() - had <= 40, "{}", l.sheets[0].num_cells() - had);
        assert_eq!([1, 2, 3, 4, 16_000].map(|c| look(&l, 405, c).1), [t, f, f, t, t]);
        let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
        let r = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        assert_eq!(seen(&r), seen(&l));
        assert_eq!([1, 2, 3, 4, 16_000].map(|c| look(&r, 405, c)), [1, 2, 3, 4, 16_000].map(|c| look(&l, 405, c)));
        while e.undo(&mut l, false).is_some() {}
        assert_eq!((l.sheets[0].num_cells(), look(&l, 15, 3)), (0, (f, f, f, f)));
    }
    /// Each saving writes the parts again, and the steps that can be undone keep those there were:
    /// their size counts.
    #[test]
    fn the_parts_kept_to_undo_have_a_limit() {
        crate::edit::TOGETHER.set(true);
        let lines: Vec<String> = (0..2000).map(|i| format!("{i};texto {i}")).collect();
        let (mut l, mut e) = workbook(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        e.style(&mut l, 0, Range { f0: 0, c0: 0, f1: 1999, c1: 1 }, &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let kept = |e: &Editor| {
            let v: std::collections::HashMap<_, usize> = e.done.iter().filter_map(|s| crate::edit::last_whole(&s.what)).flat_map(|s| s.parts_kept()).collect();
            v.values().sum::<usize>()
        };
        for i in 0..30 {
            e.write(&mut l, 0, vec![(5, 5, format!("{i}"))]).unwrap();
            e.bytes(&l).unwrap();
            e.width(&mut l, 0, 0, 0, 50. + i as f32).unwrap();
        }
        let (all, said) = (kept(&e), e.done.iter().map(|s| s.weight).sum::<usize>());
        assert!(all > 2_000_000 && said >= all * 9 / 10, "{all} {said}");
        e.forget_old_steps(1_000_000);
        assert!(kept(&e) < 1_300_000 && e.done.len() > 3, "{} {}", kept(&e), e.done.len());
        while e.undo(&mut l, false).is_some() {}
        assert!(e.bytes(&l).is_ok());
    }
    /// What has no cell is pasted as it is seen, with the format of its column, and makes a cell only
    /// where it changes something.
    #[test]
    fn empty_places_are_pasted_as_they_are_seen() {
        let col = |c0, c1| Range { f0: 0, c0, f1: MAX_ROWS - 1, c1 };
        let (mut l, mut e) = workbook(&["a;1", "b;2", "c;3"]);
        e.style(&mut l, 0, col(3, 9000), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        let had = l.sheets[0].num_cells();
        let bold = |l: &Workbook, f, c| l.styles.font(l.styles.style(l.sheets[0].style(f, c))).bold;
        let all = Editor::copy(&l, 0, col(0, 9999), String::new(), false);
        e.paste(&mut l, 0, Range::single(0, 0), &all, false).unwrap();
        assert_eq!(l.sheets[0].num_cells(), had);
        // From columns with a format to others without it, and the other way round.
        let some = Editor::copy(&l, 0, Range { f0: 0, c0: 2, f1: 1, c1: 3 }, String::new(), false);
        e.paste(&mut l, 0, Range::single(10, 9500), &some, false).unwrap();
        assert_eq!([9500, 9501].map(|c| bold(&l, 10, c)), [false, true]);
        e.paste_special(&mut l, 0, Range::single(10, 20), &some, crate::paste::Special::default()).unwrap();
        assert_eq!([20, 21, 22].map(|c| bold(&l, 10, c)), [false, true, true]);
        // Values leave the formats there are, and empty what there was.
        e.write(&mut l, 0, vec![(10, 40, "x".into())]).unwrap();
        e.paste(&mut l, 0, Range::single(10, 40), &some, true).unwrap();
        assert!(bold(&l, 10, 40) && l.visible(&l.sheets[0], 10, 40).is_empty());
    }
    /// The height of all the rows is that of the sheet, and only the ones with something say it, also
    /// if the last one has.
    #[test]
    fn the_height_of_all_the_rows_is_one() {
        let (mut l, mut e) = workbook(&["a;1", "b;2"]);
        let last = MAX_ROWS - 1;
        e.write(&mut l, 0, vec![(last, 0, "fin".into())]).unwrap();
        e.heights_of(&mut l, 0, &[(4, 5)], crate::cells::Size::Pixels(80.)).unwrap();
        e.heights_of(&mut l, 0, &[(0, last)], crate::cells::Size::Pixels(40.)).unwrap();
        assert!(e.k[0].rows.len() < 10 && l.sheets[0].fixed_heights.len() < 10, "{}", e.k[0].rows.len());
        let b = e.bytes(&l).unwrap();
        assert!(b.len() < 50_000);
        let r = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        for f in [0, 1, 3, 4, 5, 6, 500_000, last - 1, last] {
            assert_eq!([l.sheets[0].height.size(f), r.sheets[0].height.size(f)], [40., 40.], "{f}");
        }
        e.heights_of(&mut l, 0, &[(0, last)], crate::cells::Size::Optimal).unwrap();
        assert!(l.sheets[0].fixed_heights.is_empty());
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!([3, 4, last].map(|f| l.sheets[0].height.size(f) == 80.), [false, true, false]);
    }
    /// A row copied whole goes once in another row, however many columns the sheet uses.
    #[test]
    fn a_whole_row_is_pasted_once() {
        let row = |f| Range { f0: f, c0: 0, f1: f, c1: MAX_COLS - 1 };
        let (mut l, mut e) = workbook(&["a;1", "b;2"]);
        let what = Editor::copy(&l, 0, row(0), "a\t1".into(), false);
        e.paste(&mut l, 0, row(4), &what, false).unwrap();
        assert_eq!(l.sheets[0].num_cells(), 6);
        // Over a longer one, nothing of it is left.
        e.write(&mut l, 0, vec![(7, 5, "queda".into())]).unwrap();
        e.paste(&mut l, 0, Range { f1: 8, ..row(7) }, &what, false).unwrap();
        assert_eq!(l.sheets[0].num_cells(), 10);
        assert!(l.sheets[0].cell(7, 5).is_none() && l.sheets[0].cell(8, 1).is_some());
        // Cut, it takes the place of all the row too, and a column of all the column, in another sheet.
        assert_eq!(e.add_sheet(&mut l, 0), Ok(1));
        for (cut, to) in [(row(0), row(3)), (Range { f0: 0, c0: 1, f1: MAX_ROWS - 1, c1: 1 }, Range { f0: 0, c0: 6, f1: MAX_ROWS - 1, c1: 6 })] {
            let at = if cut.f0 == cut.f1 { (3, 40) } else { (60, 6) };
            e.write(&mut l, 1, vec![(at.0, at.1, "queda".into()), (at.0 + 1, at.1 + 1, "fuera".into())]).unwrap();
            let what = Editor::copy(&l, 0, cut, String::new(), true);
            e.paste(&mut l, 1, to, &what, false).unwrap();
            assert!(l.visible(&l.sheets[1], at.0, at.1).is_empty(), "{at:?}");
            assert_eq!(l.visible(&l.sheets[1], at.0 + 1, at.1 + 1), "fuera");
            assert!(!l.visible(&l.sheets[1], if at.0 == 3 { 3 } else { 1 }, to.c0).is_empty());
            e.undo(&mut l, false);
            assert_eq!(l.visible(&l.sheets[1], at.0, at.1), "queda");
        }
        // One cell does fill the columns that are chosen.
        let one = Editor::copy(&l, 0, Range { f0: 0, c0: 0, f1: 0, c1: 0 }, "a".into(), false);
        e.paste(&mut l, 0, Range { f0: 20, c0: 0, f1: 20, c1: 7 }, &one, false).unwrap();
        assert_eq!(l.sheets[0].num_cells(), 18);
    }
    /// Side by side and of the same width, the columns of a group, of the one inside it and hidden ones were
    /// saved as one stretch with the level of the first.
    #[test]
    fn groups_of_columns_side_by_side_are_saved() {
        for fold in [false, true] {
            let (mut l, mut e) = workbook(&["a;b;c;d;e;f;g;h"]);
            e.group(&mut l, 0, false, 2, 5, true).unwrap();
            e.group(&mut l, 0, false, 3, 4, true).unwrap();
            e.show_rows(&mut l, 0, false, &[(1, 1)], false).unwrap();
            if fold {
                e.outline_level(&mut l, 0, false, 1).unwrap();
            }
            let mut q = ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap();
            let n = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
            let levels = |l: &Workbook| (0..8).map(|c| (l.sheets[0].outline.columns.level(c), l.sheets[0].width.size(c) == 0.)).collect::<Vec<_>>();
            assert_eq!(levels(&n), levels(&l), "{fold}");
            assert_eq!(levels(&n).iter().map(|x| x.0).collect::<Vec<_>>(), [0, 0, 1, 2, 2, 1, 0, 0]);
            assert_eq!(n.sheets[0].outline.collapsed_cols, l.sheets[0].outline.collapsed_cols, "{fold}");
        }
    }
    /// The button of a folded group is over a column with nothing of its own: it was not saved, and the first click
    /// on it after opening the file did nothing.
    #[test]
    fn a_folded_group_of_columns_opens_with_one_click() {
        let (mut l, mut e) = workbook(&["a;b;c;d"]);
        e.group(&mut l, 0, false, 1, 2, true).unwrap();
        e.group_button(&mut l, 0, false, 3).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut n = Workbook::from_package(&mut ooxml::Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(n.sheets[0].width.size(1), 0.);
        assert_eq!(n.sheets[0].outline.collapsed_cols, [3].into());
        Editor::new(b, false).unwrap().group_button(&mut n, 0, false, 3).unwrap();
        assert!(n.sheets[0].width.size(1) > 0. && n.sheets[0].width.size(3) > 0.);
    }
    /// Hidden without saying it is folded, as other programs may leave it.
    #[test]
    fn a_hidden_group_opens_with_one_click() {
        for rows in [false, true] {
            let (mut l, mut e) = workbook(&["a;b;c;d", "1;2;3;4", "5;6;7;8", "9;10;11;12"]);
            e.group(&mut l, 0, rows, 1, 2, true).unwrap();
            e.show_rows(&mut l, 0, rows, &[(1, 2)], false).unwrap();
            assert!(l.sheets[0].outline.collapsed(rows).is_empty() && l.sheets[0].folded(rows, 3));
            e.group_button(&mut l, 0, rows, 3).unwrap();
            assert!(!l.sheets[0].folded(rows, 3));
            let h = &l.sheets[0];
            assert!(if rows { h.height.size(1) } else { h.width.size(1) } > 0.);
            e.group_button(&mut l, 0, rows, 3).unwrap();
            assert!(l.sheets[0].folded(rows, 3));
        }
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
        let s = Subtotals { range: Range::read("A1:C6").unwrap(), by: 0, function: 9, columns: vec![1, 2], sort: false, breaks: false, more: vec![] };
        let r = e.subtotals(&mut l, 0, &s).unwrap();
        assert_eq!(r, Range::read("A1:C10").unwrap());
        let ve = |l: &Workbook, a: &str| {
            let p = crate::cell_ref(a).unwrap();
            l.visible(&l.sheets[0], p.0, p.1)
        };
        assert_eq!((ve(&l, "A4"), ve(&l, "B4"), ve(&l, "C4")), ("Total Norte".into(), "15".into(), "3".into()));
        assert_eq!((ve(&l, "A6"), ve(&l, "B6")), ("Total Sur".into(), "20".into()));
        assert_eq!((ve(&l, "A9"), ve(&l, "B9")), ("Total Este".into(), "8".into()));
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
        let s = Subtotals { range: Range { f0: 0, c0: 0, f1: 20_000, c1: 1 }, by: 0, function: 9, columns: vec![1], sort: false, breaks: false, more: vec![] };
        e.subtotals(&mut l, 0, &s).unwrap();
        eprintln!("subtotales de 20.000 filas en 50 grupos: {:?}", t.elapsed());
    }
}
