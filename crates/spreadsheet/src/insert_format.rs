//! Rows and columns put among others look like them: a line more in an invoice has the format of
//! money and the borders of the rest.
use ooxml::light_sort::LightSort as _;
use crate::edit::{Axis2, Content, Editor, R};
use crate::{Kind, Range, Workbook, MAX_COLS, MAX_ROWS};

/// Cells that get a format at most: beyond that the rows go in as blank ones.
const MAX_DRESSED: usize = 200_000;

impl Editor {
    /// [`Editor::insert`] with the format of the row above or the column before, in one step.
    /// Just under a title, that of what comes after.
    pub fn insert_formatted(&mut self, l: &mut Workbook, i: usize, axis: Axis2, at: u32, n: u32) -> R<()> {
        let rows = axis == Axis2::Rows;
        let h = l.sheets[i].clone();
        // A protected sheet lets rows in, but no formats.
        if at == 0 || n == 0 || h.protected || self.is_csv() {
            return self.insert(l, i, axis, at, n as i64);
        }
        // Style, whether it is a text, and whether it is a number, by its place along the row.
        let line = |k: u32| {
            let r = if rows { Range { f0: k, f1: k, c0: 0, c1: MAX_COLS - 1 } } else { Range { f0: 0, f1: MAX_ROWS - 1, c0: k, c1: k } };
            h.in_range(r).map(move |(f, c)| (if rows { c.col as u32 } else { f }, c)).take(MAX_DRESSED + 1)
        };
        let before: Vec<(u32, u16)> = line(at - 1).map(|(p, c)| (p, c.style)).collect();
        let texts: std::collections::BTreeSet<u32> = line(at - 1).filter(|x| matches!(x.1.kind, Kind::SharedStr | Kind::Inline)).map(|x| x.0).collect();
        let title = line(at).any(|(p, c)| c.kind == Kind::Num && texts.contains(&p));
        let mut looks = if title { line(at).map(|(p, c)| (p, c.style)).collect() } else { before };
        looks.retain(|x| x.1 != 0);
        if looks.len().saturating_mul(n as usize) > MAX_DRESSED {
            looks.clear();
        }
        let ruled = !title && !(h.conditional.is_empty() && h.validations.is_empty());
        let end = at.saturating_add(n - 1);
        let in_table = rows && h.tables.iter().any(|t| (t.range.f0 + 1..=t.range.f1).contains(&at));
        if looks.is_empty() && !ruled && !in_table {
            return self.insert(l, i, axis, at, n as i64);
        }
        let focus = if rows { Range { f0: at, f1: end, c0: 0, c1: MAX_COLS - 1 } } else { Range { f0: 0, f1: MAX_ROWS - 1, c0: at, c1: end } };
        self.whole(l, (i, focus), |s, l| {
            s.unrecorded(|s| s.insert(l, i, axis, at, n as i64))?;
            let mut v: Vec<(u32, u32, Option<Content>, Option<u16>)> = (at..=end).flat_map(|k| looks.iter().map(move |(p, e)| if rows { (k, *p, None, Some(*e)) } else { (*p, k, None, Some(*e)) })).collect();
            if !rows {
                v.light_sort_by_key(|x| (x.0, x.1));
            }
            s.change_unrecorded(l, vec![(i, v)])?;
            if in_table {
                s.fill_inserted(l, i, (at, end))?;
            }
            if !ruled {
                return Ok(());
            }
            // After the last of a rule, too.
            let from = if rows { Range { f0: at - 1, f1: at - 1, ..focus } } else { Range { c0: at - 1, c1: at - 1, ..focus } };
            let rules = s.filled_rules(l, i, &[crate::carried_rules::Spread { from, to: focus, transpose: false }]);
            s.put_rules(l, i, rules)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Restyle;

    #[test]
    fn a_line_more_looks_like_the_rest() {
        let mut q = crate::blank::template("Datos");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        let t = [["Concepto", "Precio"], ["Silla", "10"], ["Mesa", "20"], ["Total", "=SUM(B2:B3)"]];
        e.write(&mut l, 0, t.iter().enumerate().flat_map(|(f, v)| v.iter().enumerate().map(move |(c, t)| (f as u32, c as u32, t.to_string()))).collect()).unwrap();
        e.style(&mut l, 0, Range::read("A1:B1").unwrap(), &|_, _| vec![Restyle::Bold(true)]).unwrap();
        e.style(&mut l, 0, Range::read("B2:B4").unwrap(), &|_, _| vec![Restyle::Format("0.00".into())]).unwrap();
        let bold = |l: &Workbook, f: u32| l.styles.font(l.styles.style(l.sheets[0].style(f, 0))).bold;
        let put = |e: &mut Editor, l: &mut Workbook, f: u32| {
            e.write(l, 0, vec![(f, 1, "5".into())]).unwrap();
            let t = l.visible(&l.sheets[0], f, 1);
            assert!(t.len() == 4 && t.starts_with('5'), "{t}");
        };
        // In the middle, and two of them.
        e.insert_formatted(&mut l, 0, Axis2::Rows, 2, 2).unwrap();
        put(&mut e, &mut l, 2);
        put(&mut e, &mut l, 3);
        e.undo(&mut l, false).unwrap();
        e.undo(&mut l, false).unwrap();
        // The rows and their looks are one step.
        e.undo(&mut l, false).unwrap();
        assert_eq!((l.visible(&l.sheets[0], 2, 0), l.sheets[0].used.0), ("Mesa".into(), 4));
        // Under the titles, not as them.
        e.insert_formatted(&mut l, 0, Axis2::Rows, 1, 1).unwrap();
        assert!(bold(&l, 0) && !bold(&l, 1));
        put(&mut e, &mut l, 1);
        // Columns too, and saved so.
        e.insert_formatted(&mut l, 0, Axis2::Columns, 2, 1).unwrap();
        e.write(&mut l, 0, vec![(2, 2, "7".into())]).unwrap();
        let l = Workbook::from_package(&mut ooxml::Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(l.visible(&l.sheets[0], 2, 2).len(), 4);
    }
}
