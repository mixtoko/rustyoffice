//! The rows of the source that a value of a pivot table comes from, copied to a new sheet: what a
//! double click on the value does in Excel and LibreOffice.
use crate::edit::{Content, Editor, R};
use crate::pivot::compute_with;
use crate::{Kind, Range, Workbook};

impl Editor {
    /// Makes that sheet. Returns its number and what is in it.
    pub fn pivot_details(&mut self, l: &mut Workbook, sheet: usize, f: u32, c: u32) -> R<(usize, Range)> {
        const WHERE: &str = "Elige un valor de la tabla dinámica";
        let k = Self::pivot_at(l, sheet, f, c).ok_or(WHERE)?;
        let (d, corner) = self.pivot_and_corner(l, sheet, k)?;
        let at = f.checked_sub(corner.0).zip(c.checked_sub(corner.1)).ok_or(WHERE)?;
        let rows = compute_with(l, &d, Some(at))?.behind;
        if rows.is_empty() {
            return Err(WHERE.into());
        }
        let o = d.origin;
        let mut v = vec![];
        for (new, old) in std::iter::once(o.f0).chain(rows).enumerate() {
            let h = &l.sheets[d.sheet];
            for x in h.row(old).iter().filter(|x| (o.c0..=o.c1).contains(&(x.col as u32))) {
                let col = x.col as u32;
                // Formulas would look at other cells: what they give goes.
                let shared = (x.kind == Kind::SharedStr && !x.formula).then_some(x.datum);
                let content = Content { shared, ..Content::from_value(crate::eval::cell_value(l, h, old, col)) };
                v.push((new as u32, col - o.c0, Some(content), Some(x.style)));
            }
        }
        let last = v.last().map_or(0, |x| x.0);
        let all = Range { f0: 0, c0: 0, f1: last, c1: o.c1 - o.c0 };
        self.whole(l, (sheet, Range::single(f, c)), |s, l| {
            let i = s.unrecorded(|s| s.add_sheet(l, sheet))?;
            s.change_unrecorded(l, vec![(i, v)])?;
            s.fit_pivot(l, i, all)?;
            Ok((i, all))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::{workbook, SALES};
    use crate::pivot::{Data, Definition, Function};
    use crate::pivot_edit::Target;

    #[test]
    fn rows_behind_a_value() {
        let (mut l, mut e) = workbook(SALES);
        let mut d = Definition::fresh(0, Range::read("A1:D7").unwrap());
        (d.rows, d.columns, d.values) = (vec![0], vec![1], vec![Data::new(2, Function::Sum)]);
        let (i, r) = e.create_pivot(&mut l, &d, Target::NewSheet).unwrap();
        let see = |l: &Workbook, i: usize| {
            let h = &l.sheets[i];
            (0..h.used.0).map(|f| (0..4).map(|c| l.visible(h, f, c)).collect::<Vec<_>>().join(";")).collect::<Vec<_>>()
        };
        // Whatever it shows, its rows add it up; and a total has them all.
        let mut seen = 0;
        for f in r.f0..=r.f1 {
            for c in r.c0..=r.c1 {
                let shown = l.visible(&l.sheets[i], f, c);
                let was = l.sheets.len();
                match (e.pivot_details(&mut l, i, f, c), shown.parse::<f64>()) {
                    (Ok((n, _)), Ok(x)) => {
                        let v = see(&l, n);
                        assert_eq!((n, &*v[0]), (i + 1, SALES[0]));
                        assert_eq!(v[1..].iter().map(|x| x.split(';').nth(2).unwrap().parse::<f64>().unwrap()).sum::<f64>(), x, "{f} {c}");
                        assert!(v[1..].iter().all(|x| SALES.contains(&&**x)), "{v:?}");
                        seen += 1;
                        e.undo(&mut l, false).unwrap();
                    }
                    (Err(_), Err(_)) => {}
                    x => panic!("{f} {c} {shown:?} {x:?}"),
                }
                assert_eq!(l.sheets.len(), was);
            }
        }
        // Five values, three totals of rows, three of columns and the one of everything.
        assert_eq!(seen, 12);
        assert!(e.pivot_details(&mut l, 0, 1, 1).is_err());
        // Without rows nor columns, with a filter, and kept in the file.
        d.columns.clear();
        d.filters = vec![1];
        d.hidden.insert(1, [crate::pivot::Item::Txt("Peras".into()).key()].into());
        e.change_pivot(&mut l, i, 0, &d).unwrap();
        let p = l.sheets[i].pivots[0];
        let (n, _) = e.pivot_details(&mut l, i, p.f1, p.c1).unwrap();
        assert_eq!(see(&l, n), [SALES[0], SALES[3], SALES[4], SALES[5]]);
        let b = e.bytes(&l).unwrap();
        let l = Workbook::from_package(&mut ooxml::Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        assert_eq!(see(&l, n), [SALES[0], SALES[3], SALES[4], SALES[5]]);
    }
}
