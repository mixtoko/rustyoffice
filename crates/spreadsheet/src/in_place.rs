//! Moving the rows and columns of a sheet that is not in its part yet, as one made from a CSV: with
//! nothing but cells there is nothing else to fix, and there is no need to write it and read it again.
use crate::edit::{Axis2, Editor, R};
use crate::structure::{fix, move_range, Op};
use crate::{Axis, Cell, Formula, Kind, Range, Row, Sheet, Workbook, MAX_COLS};
use std::sync::Arc;

impl Editor {
    /// The sheet only has cells and widths, and none of it has been written yet.
    pub(crate) fn only_cells(&self, l: &Workbook, i: usize) -> bool {
        let [h] = &l.sheets[..] else { return false };
        let k = &self.k[0];
        i == 0
            && self.is_fresh()
            && l.names.is_empty()
            && k.rows.is_empty()
            && k.cols.iter().all(|x| x.2.is_some() && x.3.is_none())
            && !(k.merged || k.filter || k.print || k.outline)
            && k.drawing.is_none()
            && h.merged.is_empty()
            && h.conditional.is_empty()
            && h.validations.is_empty()
            && h.sparklines.is_empty()
            && h.links.is_empty()
            && h.comments.is_empty()
            && h.objects.is_empty()
            && h.controls.is_empty()
            && h.tables.is_empty()
            && h.pivots.is_empty()
            && h.data_tables.is_empty()
            && h.scenarios.is_empty()
            && h.arrays.is_empty()
            && h.no_value.is_empty()
            && h.bases.is_empty()
            && h.col_styles.is_empty()
            && h.filter.is_none()
            && h.fixed_heights.is_empty()
            && h.previous_heights.is_empty()
            && h.previous_widths.is_empty()
            && h.height.list().next().is_none()
            && h.print.breaks.0.is_empty()
            && h.print.breaks.1.is_empty()
            && h.outline.rows.empty()
            && h.outline.columns.empty()
            && h.rows.iter().all(|r| !r.is_shared())
    }
    /// Does the operation on a sheet with `only_cells`. Leaves the formulas to be computed.
    pub(crate) fn move_cells(&mut self, l: &mut Workbook, op: &Op) {
        let h = Arc::make_mut(&mut l.sheets[0]);
        let (rows, cells) = (std::mem::take(&mut h.rows), std::mem::take(&mut h.cells));
        h.cells.reserve_exact(cells.len());
        h.rows.reserve_exact(rows.len());
        let columns = matches!(op, Op::Shift { axis: Axis2::Columns, .. });
        let col = |c: u16| move_range(Range::single(0, c as u32), op).map(|r| r.c0 as u16);
        for r in rows {
            let Some(to) = move_range(Range { f0: r.num, c0: 0, f1: r.num, c1: MAX_COLS - 1 }, op) else { continue };
            let mut new = r.at(h.cells.len() as u32);
            new.num = to.f0;
            h.rows.push(new);
            let of = &cells[r.range()];
            if columns {
                h.cells.extend(of.iter().filter_map(|c| Some(Cell { col: col(c.col)?, ..*c })));
            } else {
                h.cells.extend_from_slice(of);
            }
            h.end_row();
        }
        let name = h.name.clone();
        h.formulas = std::mem::take(&mut h.formulas)
            .into_iter()
            .filter_map(|(f, c, t)| {
                let to = move_range(Range::single(f, c as u32), op)?;
                let t = match t {
                    Formula::Own(t) => Formula::Own(fix(&t, true, &name, op).map_or(t, String::into)),
                    shared => shared,
                };
                Some((to.f0, to.c0 as u16, t))
            })
            .collect();
        if let Op::Shift { axis: Axis2::Columns, en, n } = op {
            // New ones take the width of the column on their left.
            let end = |b: u32| if *n > 0 && b == *en { b as i64 + n } else { 0 };
            let widths = h.width.list().filter_map(|(a, b, w)| {
                let r = move_range(Range { f0: 0, c0: a, f1: 0, c1: b - 1 }, op)?;
                Some((r.c0, (r.c1 + 1).max(end(b) as u32).min(MAX_COLS), w))
            });
            h.width = Axis::new(h.width.default, widths.collect());
        }
        self.after_moving(l);
    }
    /// Puts in each row of `positions` the matching row of `from`, within the columns of `r`; what is left
    /// over at the end is emptied. Only without formulas. `false`: not done.
    pub(crate) fn order_cells(&mut self, l: &mut Workbook, i: usize, r: Range, positions: &[u32], from: &[u32]) -> R<bool> {
        if !self.only_cells(l, i) || !l.sheets[0].formulas.is_empty() || l.sheets[0].protected {
            return Ok(false);
        }
        self.whole(l, (i, r), |e, l| {
            let old = l.sheets[0].clone();
            let h = Arc::make_mut(&mut l.sheets[0]);
            h.rows.clear();
            h.cells.clear();
            let range = r.c0 as u16..=r.c1 as u16;
            let mut next = positions.iter().enumerate().peekable();
            let mut rows = old.rows.iter().peekable();
            while let Some(f) = [rows.peek().map(|x| x.num), next.peek().map(|x| *x.1)].into_iter().flatten().min() {
                let own = rows.next_if(|x| x.num == f);
                h.rows.push(own.copied().unwrap_or_else(|| Row::new(f, 0, None)).at(h.cells.len() as u32));
                let own = own.map_or(&[][..], |x| &old.cells[x.range()]);
                let Some((k, _)) = next.next_if(|x| *x.1 == f) else {
                    h.cells.extend_from_slice(own);
                    h.end_row();
                    continue;
                };
                h.cells.extend(own.iter().take_while(|c| c.col < *range.start()));
                match from.get(k) {
                    Some(from) => h.cells.extend(old.row(*from).iter().filter(|c| range.contains(&c.col))),
                    None => h.cells.extend(own.iter().filter(|c| c.style != 0 && range.contains(&c.col)).map(|c| Cell { kind: Kind::Blank, datum: 0, ..*c })),
                }
                h.cells.extend(own.iter().filter(|c| c.col > *range.end()));
                h.end_row();
            }
            e.after_moving(l);
            Ok(())
        })?;
        Ok(true)
    }
    fn after_moving(&mut self, l: &mut Workbook) {
        let h = Arc::make_mut(&mut l.sheets[0]);
        h.used = used(h);
        self.k[0].cells.clear();
        self.k[0].cols = h.width.list().map(|(a, b, w)| (a, b - 1, Some(w), None)).collect();
        self.forget_graph();
        self.late.moved();
        self.compute = true;
    }
}
fn used(h: &Sheet) -> (u32, u32) {
    let mut u = (0, 0);
    for r in &h.rows {
        if let Some(c) = h.cells[r.range()].iter().rfind(|c| c.kind != Kind::Blank) {
            u = (r.num + 1, u.1.max(c.col as u32 + 1));
        }
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The same as writing the sheet and reading it again.
    #[test]
    fn as_through_the_file() {
        let mut n = 5u64;
        let mut rnd = move |k: u64| {
            n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (n >> 33) % k
        };
        for round in 0..60 {
            let src: String = (0..12).map(|f| format!("{};{};x{f};{}\n", rnd(50), ["", "a", "05/01/2026"][rnd(3) as usize], rnd(9))).collect();
            let open = || {
                let mut l = crate::csv::read(src.clone(), "a".into());
                let mut e = Editor::new(src.clone().into_bytes(), true).unwrap();
                e.to_excel(&mut l).unwrap();
                e.write(&mut l, 0, vec![(12, 0, "=SUMA(A2:A9)+D3".into()), (3, 5, "=FILA(B7)*A4".into())]).unwrap();
                e.width(&mut l, 0, 1, 2, 90.).unwrap();
                (l, e)
            };
            let ((mut a, mut ea), (mut b, mut eb)) = (open(), open());
            for turn in 0..3 {
                // A formula that lost its cell has no value: the long way too.
                let short = ea.only_cells(&a, 0);
                assert!(short || turn > 0 && !a.sheets[0].no_value.is_empty(), "{turn}");
                if !short {
                    break;
                }
                // Once written, it goes the long way.
                eb.dump(&b).unwrap();
                assert!(!eb.only_cells(&b, 0));
                let (axis, at, k) = (if rnd(2) == 0 { Axis2::Rows } else { Axis2::Columns }, rnd(5) as u32, [1, 2, -1, -2][rnd(4) as usize]);
                for (l, e) in [(&mut a, &mut ea), (&mut b, &mut eb)] {
                    match round % 3 {
                        0 => e.insert(l, 0, axis, at, k).unwrap(),
                        1 => e.remove_rows_at(l, 0, vec![at, at + 2, at + 3]).unwrap(),
                        _ => e.insert_rows_at(l, 0, vec![at, at, at + 4]).unwrap(),
                    }
                }
                let show = |l: &Workbook| {
                    let h = &l.sheets[0];
                    let mut s = format!("{:?} {:?}\n", h.used, h.width.list().collect::<Vec<_>>());
                    for f in 0..h.used.0 {
                        for c in 0..h.used.1 {
                            s += &format!("{}|{:?}|{};", l.visible(h, f, c), h.formula(f, c), l.styles.format(h.style(f, c)).code());
                        }
                    }
                    s
                };
                assert_eq!(show(&a), show(&b), "{src}");
            }
            assert_eq!(ea.csv_bytes(&a), eb.csv_bytes(&b));
            // The file is checked against the workbook as it is written.
            ea.bytes(&a).unwrap();
        }
    }
    #[test]
    fn sorted_and_without_repeated_rows() {
        let src = "n;t\n3;c\n1;a\n3;c\n;x\n2;b\n";
        let mut l = crate::csv::read(src.into(), "a".into());
        let mut e = Editor::new(src.into(), true).unwrap();
        e.to_excel(&mut l).unwrap();
        let r = Range { f0: 0, c0: 0, f1: 5, c1: 1 };
        let show = |l: &Workbook| (1..6).map(|f| l.visible(&l.sheets[0], f, 0) + &l.visible(&l.sheets[0], f, 1)).collect::<Vec<_>>().join(" ");
        e.sort_by(&mut l, 0, r, &[(0, true)], true).unwrap();
        assert_eq!(show(&l), "3c 3c 2b 1a x");
        assert_eq!(e.remove_duplicates(&mut l, 0, r, &[0, 1], true), Ok(1));
        assert_eq!((show(&l), l.sheets[0].used), ("3c 2b 1a x ".into(), (5, 2)));
        // Only one column of it.
        e.sort(&mut l, 0, Range { f0: 1, c0: 1, f1: 4, c1: 1 }, 1, false).unwrap();
        assert_eq!(show(&l), "3a 2b 1c x ");
        while e.undo(&mut l, false).is_some() {}
        assert_eq!(e.csv_bytes(&l).unwrap(), src.as_bytes());
        // With formulas, the usual way.
        e.write(&mut l, 0, vec![(6, 0, "=SUMA(A2:A6)".into())]).unwrap();
        e.sort_by(&mut l, 0, r, &[(0, false)], true).unwrap();
        assert_eq!((show(&l), l.visible(&l.sheets[0], 6, 0)), ("1a 2b 3c 3c x".into(), "9".into()));
        e.bytes(&l).unwrap();
    }
}
