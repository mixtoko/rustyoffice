//! Data > Group and outline > Automatic: groups the rows and columns that a formula of the sheet
//! sums up, as Excel does. The formula has to be next to them, on the side where the sheet keeps
//! its summaries.
use crate::edit::{Editor, R};
use crate::outline::{Levels, MAX_LEVEL};
use crate::parse::{CellRef, Expr};
use crate::{Range, Workbook, MAX_COLS, MAX_ROWS};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Formulas read at most: each one is taken apart.
const MAX_FORMULAS: usize = 200_000;
/// Summaries looked at inside others: totals of all that is above, one after another, would take forever.
const MAX_LOOKED: usize = 5_000_000;
/// Rows given a group at most: each one is written again.
const MAX_GROUPED: u32 = 200_000;
const SUMMARIES: [&str; 14] = ["SUM", "SUBTOTAL", "AGGREGATE", "AVERAGE", "COUNT", "COUNTA", "MIN", "MAX", "PRODUCT", "MEDIAN", "STDEV", "STDEV.S", "VAR", "VAR.S"];

/// What a formula sums up: ranges in the arguments of a summary, and cells added one by one.
#[derive(Default)]
struct Reads<'a> {
    ranges: Vec<&'a CellRef>,
    cells: Vec<&'a CellRef>,
}
fn reads<'a>(e: &'a Expr, summary: bool, o: &mut Reads<'a>) {
    match e {
        Expr::R(r) if summary && (r.a.0, r.a.2) != (r.b.0, r.b.2) => o.ranges.push(r),
        Expr::R(r) => o.cells.push(r),
        Expr::Neg(a) | Expr::Pct(a) => reads(a, summary, o),
        Expr::Bin("+" | "-", a, b) => {
            reads(a, summary, o);
            reads(b, summary, o);
        }
        Expr::F(n, v) if SUMMARIES.contains(&n.as_str()) => v.iter().for_each(|x| reads(x, true, o)),
        _ => {}
    }
}

/// The stretch summed up by the formula at `at` of its own line. `starts`: where the stretch of
/// each summary before it starts. Everything counts from the side where the details are.
fn stretch(at: u32, ranges: &[(u32, u32)], cells: &[u32], starts: &BTreeMap<u32, u32>, looked: &mut usize) -> Option<u32> {
    let mut from = at;
    let mut until = None;
    for (a, b) in ranges {
        // A moving total reads part of what another one has summed up: that is no outline.
        if *b >= at || starts.range(a..=b).any(|x| {
            *looked += 1;
            x.1 < a || *looked > MAX_LOOKED
        }) {
            return None;
        }
        from = from.min(*a);
        until = until.max(Some(*b));
    }
    if ranges.is_empty() && cells.len() < 3 && !cells.iter().any(|x| starts.contains_key(x)) {
        return None;
    }
    for x in cells {
        if *x >= at {
            return None;
        }
        from = from.min(starts.get(x).copied().unwrap_or(*x));
        until = until.max(Some(*x));
    }
    (until? + 1 == at).then_some(from)
}

/// The stretches of an axis, from the formulas in order: line, place and what they read.
#[derive(Default)]
struct Axis {
    /// For each place, the start of the stretch that its formulas sum up.
    starts: BTreeMap<u32, u32>,
    looked: usize,
}
impl Axis {
    fn add(&mut self, at: u32, ranges: &[(u32, u32)], cells: &[u32]) {
        if let Some(from) = stretch(at, ranges, cells, &self.starts, &mut self.looked) {
            let e = self.starts.entry(at).or_insert(from);
            *e = from.min(*e);
        }
    }
    /// The levels, with the places turned back if they were counted from the end.
    fn levels(&self, turned: Option<u32>) -> Levels {
        let mut o = Levels::default();
        // Wider ones first is not needed: each one adds a level to what it covers.
        let mut inside: Vec<(u32, u32)> = vec![];
        let mut points: Vec<(u32, i32)> = vec![];
        for (at, from) in &self.starts {
            // Crossing another one it is not an outline: the first one stays.
            while inside.last().is_some_and(|x| x.0 >= *from) {
                inside.pop();
            }
            if inside.last().is_some_and(|x| x.1 >= *from) {
                continue;
            }
            inside.push((*from, *at - 1));
            points.extend([(*from, 1), (*at, -1)]);
        }
        let mut changes: BTreeMap<u32, i32> = BTreeMap::new();
        for (p, d) in points {
            *changes.entry(p).or_default() += d;
        }
        let (mut level, mut last) = (0, 0);
        let mut runs = vec![];
        for (p, d) in changes {
            if level > 0 && p > last {
                let (a, b) = turned.map_or((last, p), |n| (n - p, n - last));
                runs.push((a, b, level.min(MAX_LEVEL as i32) as u8));
            }
            level += d;
            last = p;
        }
        if turned.is_some() {
            runs.reverse();
        }
        runs.into_iter().for_each(|(a, b, n)| o.add(a, b, n));
        o
    }
}

impl Workbook {
    /// The groups of rows and of columns that the formulas of a sheet ask for.
    fn found_outline(&self, i: usize) -> R<(Levels, Levels)> {
        let h = self.sheets.get(i).ok_or("No existe esa hoja")?;
        if h.formulas.len() > MAX_FORMULAS {
            return Err("La hoja tiene demasiadas fórmulas".into());
        }
        let (below, right) = (h.outline.below, h.outline.right_side);
        let row = |f: u32| if below { f } else { MAX_ROWS - 1 - f };
        let col = |c: u32| if right { c } else { MAX_COLS - 1 - c };
        let mut all = vec![];
        for (f, c, _) in &h.formulas {
            let (f, c) = (*f, *c as u32);
            let Some(e) = h.formula(f, c).and_then(|t| crate::parse::parse(&t)) else { continue };
            let mut r = Reads::default();
            reads(&e, false, &mut r);
            r.ranges.retain(|r| r.sheet.is_none());
            r.cells.retain(|r| r.sheet.is_none());
            if r.ranges.is_empty() && r.cells.is_empty() {
                continue;
            }
            // Only what is in the same column, or in the same row, is summed up along it.
            let side = |x: u32, y: u32, on: &dyn Fn(u32) -> u32| (on(x).min(on(y)), on(x).max(on(y)));
            let ranges = |rows: bool| -> Vec<(u32, u32)> {
                let v = r.ranges.iter().filter(|r| if rows { r.a.0 == c && r.b.0 == c } else { r.a.2 == f && r.b.2 == f });
                v.map(|r| if rows { side(r.a.2, r.b.2, &row) } else { side(r.a.0, r.b.0, &col) }).collect()
            };
            let cells = |rows: bool| -> Vec<u32> {
                let v = r.cells.iter().filter(|r| if rows { r.a.0 == c } else { r.a.2 == f });
                v.map(|r| if rows { row(r.a.2) } else { col(r.a.0) }).collect()
            };
            all.push((row(f), col(c), [(ranges(true), cells(true)), (ranges(false), cells(false))]));
        }
        let mut axes = [Axis::default(), Axis::default()];
        use ooxml::light_sort::LightSort as _;
        for (k, a) in axes.iter_mut().enumerate() {
            let mut order: Vec<(u32, usize)> = all.iter().enumerate().map(|(n, x)| (if k == 0 { x.0 } else { x.1 }, n)).collect();
            order.light_sort();
            for (at, n) in order {
                a.add(at, &all[n].2[k].0, &all[n].2[k].1);
            }
        }
        Ok((axes[0].levels((!below).then_some(MAX_ROWS)), axes[1].levels((!right).then_some(MAX_COLS))))
    }
}
impl Editor {
    /// Groups the rows and columns that the formulas sum up, instead of the groups there were.
    pub fn auto_outline(&mut self, l: &mut Workbook, i: usize) -> R<()> {
        self.outline_unlocked(l, i)?;
        let (rows, columns) = l.found_outline(i)?;
        if rows.empty() && columns.empty() {
            return Err("No hay fórmulas que resuman las filas o columnas de al lado".into());
        }
        if rows.runs().iter().map(|r| r.1 - r.0).sum::<u32>() > MAX_GROUPED {
            return Err("Son demasiadas filas de una vez".into());
        }
        self.whole(l, (i, Range::single(0, 0)), |s, l| {
            for is_rows in [true, false] {
                if !l.sheets[i].outline.axis(is_rows).empty() {
                    s.unrecorded(|s| s.remove_outline(l, i, is_rows))?;
                }
            }
            let h = Arc::make_mut(&mut l.sheets[i]);
            (h.outline.collapsed_rows, h.outline.collapsed_cols) = (BTreeSet::new(), BTreeSet::new());
            for r in rows.runs() {
                s.mark(i, true, r.0, r.1 - 1);
            }
            s.mark(i, false, 0, 0);
            (h.outline.rows, h.outline.columns) = (rows, columns);
            s.count_shown(l);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    fn put(v: &[(u32, u32, &str)]) -> (Workbook, Editor) {
        let (mut l, mut e) = workbook(&["x"]);
        e.write(&mut l, 0, v.iter().map(|x| (x.0, x.1, x.2.to_string())).collect()).unwrap();
        (l, e)
    }
    fn runs(l: &Workbook, rows: bool) -> Vec<(u32, u32, u8)> {
        l.sheets[0].outline.axis(rows).runs().to_vec()
    }

    /// Two quarters, their total and the total of each row: saved, read again and undone.
    #[test]
    fn totals_of_totals() {
        let mut v = vec![(4, 1, "=SUM(B2:B4)"), (8, 1, "=SUM(B6:B8)"), (9, 1, "=B5+B9")];
        v.extend([(1, 4, "=SUM(B2:D2)"), (2, 4, "=SUM(B3:D3)"), (1, 1, "5")]);
        let (mut l, mut e) = put(&v);
        e.group(&mut l, 0, true, 20, 25, true).unwrap();
        e.auto_outline(&mut l, 0).unwrap();
        let (rows, columns) = (vec![(1, 4, 2), (4, 5, 1), (5, 8, 2), (8, 9, 1)], vec![(1, 4, 1)]);
        assert_eq!((runs(&l, true), runs(&l, false)), (rows.clone(), columns.clone()));
        let b = e.bytes(&l).unwrap();
        let n = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        assert_eq!((runs(&n, true), runs(&n, false)), (rows, columns));
        e.undo(&mut l, false).unwrap();
        assert_eq!((runs(&l, true), runs(&l, false)), (vec![(20, 26, 1)], vec![]));
    }
    /// The summary above its rows, if the sheet has it so.
    #[test]
    fn summaries_above() {
        let (mut l, mut e) = put(&[(1, 1, "=SUM(B3:B5)"), (5, 1, "=SUM(B7:B8)"), (0, 1, "=SUM(B2,B6)")]);
        assert!(e.auto_outline(&mut l, 0).is_err());
        Arc::make_mut(&mut l.sheets[0]).outline.below = false;
        e.auto_outline(&mut l, 0).unwrap();
        assert_eq!(runs(&l, true), [(1, 2, 1), (2, 5, 2), (5, 6, 1), (6, 8, 2)]);
    }
    /// Running totals, moving averages, other sheets, and an empty sheet have nothing to group.
    #[test]
    fn what_is_no_outline() {
        let (mut l, mut e) = put(&[(2, 2, "=C2+B3"), (3, 2, "=C3+B4"), (4, 3, "=SUM(B2:B4)"), (5, 5, "=B2*2"), (3, 6, "=G1+G2"), (4, 6, "=G2+G4")]);
        assert!(e.auto_outline(&mut l, 0).is_err());
        let (mut l, mut e) = workbook(&[""]);
        assert!(e.auto_outline(&mut l, 0).is_err());
        let v: Vec<(u32, u32, String)> = (3..50).map(|f| (f, 1, format!("=AVERAGE(B{}:B{})", f - 2, f))).collect();
        e.write(&mut l, 0, v).unwrap();
        e.auto_outline(&mut l, 0).unwrap();
        assert_eq!(l.sheets[0].outline.rows.maximum(), 1);
    }
    /// Many totals cost what they are, not each one times the others.
    #[test]
    fn many_totals() {
        let (mut l, mut e) = workbook(&[""]);
        let v: Vec<(u32, u32, String)> = (1..10_000).map(|k| (k * 4, 1, format!("=SUM(B{}:B{})", k * 4 - 2, k * 4))).collect();
        e.write(&mut l, 0, v).unwrap();
        let t = testdir::CpuTimer::start();
        e.auto_outline(&mut l, 0).unwrap();
        assert!(t.elapsed().as_secs_f64() < 3., "{:?}", t.elapsed());
        assert_eq!(runs(&l, true).len(), 9_999);
        // Each one sums up all that is above.
        let v: Vec<(u32, u32, String)> = (3..40_000).map(|f| (f, 1, format!("=SUM(B1:B{f})"))).collect();
        e.write(&mut l, 0, v).unwrap();
        let t = testdir::CpuTimer::start();
        e.auto_outline(&mut l, 0).unwrap();
        assert!(t.elapsed().as_secs_f64() < 6., "{:?}", t.elapsed());
        assert_eq!(l.sheets[0].outline.rows.maximum(), MAX_LEVEL);
    }
}
