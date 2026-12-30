//! The rows down to the end of the sheet, hidden all at once: «only the table is seen». The file says
//! that the rows it does not have are hidden (`zeroHeight`), and has those that are seen; a million
//! hidden rows, one by one, would be tens of megabytes. Here the usual height is zero then, and
//! `listed_height` is that of the rows that say nothing.
use crate::edit::Editor;
use crate::{Axis, Sheet, Workbook, MAX_ROWS};
use std::collections::BTreeSet;
use std::sync::Arc;

impl Sheet {
    /// The height of a row that says nothing, once it is seen.
    pub fn usual_height(&self) -> f32 {
        self.listed_height.unwrap_or(self.height.default as f32).max(1.)
    }
    pub(crate) fn rest_is_hidden(&self) -> bool {
        self.height.default == 0.
    }
    /// The rows that are not seen, in stretches: the first and the last of each one.
    pub(crate) fn hidden_rows(&self) -> Vec<(u32, u32)> {
        let rest = self.rest_is_hidden();
        let mut v: Vec<(u32, u32)> = vec![];
        let mut add = |a: u32, b: u32| match v.last_mut() {
            _ if a >= b => {}
            Some(u) if u.1 + 1 == a => u.1 = b - 1,
            _ => v.push((a, b - 1)),
        };
        let mut at = 0;
        for (a, b, t) in self.height.list().map(|t| (t.0.min(MAX_ROWS), t.1.min(MAX_ROWS), t.2)) {
            if rest {
                add(at, a);
            }
            if t == 0. {
                add(a, b);
            }
            at = b;
        }
        if rest {
            add(at, MAX_ROWS);
        }
        v
    }
}
impl Editor {
    /// Shows or hides the rows from `from` to the end of the sheet. What a filter hides stays hidden.
    pub(crate) fn rest(&mut self, l: &mut Workbook, i: usize, from: u32, show: bool) {
        if !show {
            return self.hide_rest(l, i, from);
        }
        let h = l.sheets[i].clone();
        self.show_rest(l, i, from);
        for r in h.filtering() {
            for f in (r.f0 + 1).max(from)..=r.f1.min(MAX_ROWS - 1) {
                if h.filtered(f) {
                    self.show(l, i, true, f, f, false);
                }
            }
        }
    }
    /// Hides the rows from `from` to the end of the sheet.
    pub(crate) fn hide_rest(&mut self, l: &mut Workbook, i: usize, from: u32) {
        let seen: Vec<(u32, u32)> = l.sheets[i].height.list().filter(|t| t.2 > 0. && t.1 > from).map(|t| (t.0.max(from), t.1.min(MAX_ROWS))).collect();
        let listed: Vec<u32> = l.sheets[i].rows.iter().map(|r| r.num).chain(self.k[i].rows.keys().copied()).filter(|f| *f >= from).collect();
        // Those that the file has, or that have their own height, say so themselves.
        seen.iter().for_each(|(a, b)| self.show(l, i, true, *a, *b - 1, false));
        listed.iter().for_each(|f| {
            if l.sheets[i].height.size(*f) > 0. {
                self.show(l, i, true, *f, *f, false);
            }
        });
        let h = Arc::make_mut(&mut l.sheets[i]);
        if h.rest_is_hidden() {
            return;
        }
        let k = &mut self.k[i];
        let usual = h.height.default as f32;
        let mut v = vec![];
        for f in 0..from {
            let t = h.height.size(f) as f32;
            // Without anything in the file it would be one of the hidden ones.
            k.rows.entry(f).or_default().0.get_or_insert((t, h.fixed_heights.binary_search(&f).is_ok()));
            v.push((f, f + 1, t));
        }
        (h.height, h.listed_height, k.rest) = (Axis::new(0., v), Some(usual), true);
    }
    /// Rows put in among those that are seen are seen too, though the file would say nothing of them.
    pub(crate) fn see_inserted(&mut self, l: &mut Workbook, i: usize, from: u32, n: u32) {
        let h = &l.sheets[i];
        if h.rest_is_hidden() && (from == 0 || h.height.size(from - 1) > 0.) {
            self.show(l, i, true, from, from + n - 1, true);
        }
    }
    /// Shows them, when they were hidden all at once. Those before `from` stay as they are.
    pub(crate) fn show_rest(&mut self, l: &mut Workbook, i: usize, from: u32) {
        let h = Arc::make_mut(&mut l.sheets[i]);
        if !h.rest_is_hidden() {
            return;
        }
        let k = &mut self.k[i];
        let usual = h.usual_height();
        let mut v: Vec<(u32, u32, f32)> = h.height.list().filter(|t| t.2 > 0.).collect();
        // Those that say that they are hidden.
        let zeros = h.height.list().filter(|t| t.2 == 0.).flat_map(|t| t.0..t.1.min(MAX_ROWS));
        let own: BTreeSet<u32> = zeros.chain(h.rows.iter().map(|r| r.num)).chain(k.rows.keys().copied()).chain(h.previous_heights.keys().copied()).filter(|f| *f >= from).collect();
        for f in own.into_iter().filter(|f| h.height.size(*f) == 0.) {
            let t = h.previous_heights.remove(&f).unwrap_or(usual);
            k.rows.entry(f).or_default().0 = Some((t, h.fixed_heights.binary_search(&f).is_ok()));
            v.push((f, f + 1, t));
        }
        for (a, b) in h.hidden_rows() {
            for f in a..(b + 1).min(from) {
                k.rows.entry(f).or_default().0 = Some((0., false));
            }
            if a < from {
                v.push((a, (b + 1).min(from), 0.));
            }
        }
        (h.height, h.listed_height, k.rest) = (Axis::new(usual as f64, v), None, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Axis2;
    use ooxml::Package;

    fn book() -> (Workbook, Editor) {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, vec![(0, 0, "a".into()), (4, 1, "2".into()), (40, 0, "far".into())]).unwrap();
        (l, e)
    }
    /// What is seen, after checking that the file says the same, and that it is small.
    fn seen(l: &Workbook, e: &mut Editor) -> Vec<(u32, u32)> {
        let b = e.bytes(l).unwrap();
        assert!(b.len() < 60_000, "{}", b.len());
        let again = Workbook::from_package(&mut Package::from_bytes(b).unwrap(), &mut |_| {}).unwrap();
        let v = l.sheets[0].hidden_rows();
        assert_eq!(again.sheets[0].hidden_rows(), v);
        for f in 0..60 {
            assert!((again.sheets[0].height.size(f) - l.sheets[0].height.size(f)).abs() < 0.1, "row {f}");
        }
        v
    }
    const END: u32 = MAX_ROWS - 1;

    /// A row that is hidden with the rest is still hidden when it gets something in it.
    #[test]
    fn what_is_written_in_a_hidden_row() {
        let (mut l, mut e) = book();
        e.show_rows(&mut l, 0, true, &[(10, END)], false).unwrap();
        let b = e.bytes(&l).unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        // An array that reaches them, and one written there.
        e.write(&mut l, 0, vec![(8, 3, "=SEQUENCE(6)".into()), (20, 0, "b".into())]).unwrap();
        assert_eq!(l.visible(&l.sheets[0], 13, 3), "6");
        assert_eq!(seen(&l, &mut e), [(10, END)]);
    }
    #[test]
    fn only_the_table_is_seen() {
        let (mut l, mut e) = book();
        e.heights_of(&mut l, 0, &[(2, 2), (30, 30)], crate::cells::Size::Pixels(33.)).unwrap();
        e.show_rows(&mut l, 0, true, &[(1, 1)], false).unwrap();
        e.show_rows(&mut l, 0, true, &[(10, END)], false).unwrap();
        assert_eq!(seen(&l, &mut e), [(1, 1), (10, END)]);
        // Some of them, and others from a row on.
        e.show_rows(&mut l, 0, true, &[(9, 12)], true).unwrap();
        assert_eq!(seen(&l, &mut e), [(1, 1), (13, END)]);
        assert_eq!(l.sheets[0].height.size(11), l.sheets[0].height.size(3));
        e.show_rows(&mut l, 0, true, &[(20, END)], true).unwrap();
        assert_eq!(seen(&l, &mut e), [(1, 1), (13, 19)]);
        assert_eq!(l.sheets[0].height.size(30), 33.);
        for v in [vec![(1, 1), (13, END)], vec![(1, 1), (10, END)], vec![(1, 1)]] {
            e.undo(&mut l, false).unwrap();
            assert_eq!(seen(&l, &mut e), v);
        }
        e.undo(&mut l, true).unwrap();
        e.show_rows(&mut l, 0, true, &[(0, END)], true).unwrap();
        assert_eq!(seen(&l, &mut e), []);
    }
    #[test]
    fn rows_put_in_are_seen() {
        let (mut l, mut e) = book();
        e.show_rows(&mut l, 0, true, &[(10, END)], false).unwrap();
        e.insert(&mut l, 0, Axis2::Rows, 3, 2).unwrap();
        assert_eq!(seen(&l, &mut e), [(12, END)]);
        e.insert(&mut l, 0, Axis2::Rows, 3, -4).unwrap();
        assert_eq!(seen(&l, &mut e), [(8, END)]);
    }
    #[test]
    fn a_height_for_all_shows_them() {
        let (mut l, mut e) = book();
        e.show_rows(&mut l, 0, true, &[(10, END)], false).unwrap();
        e.heights_of(&mut l, 0, &[(0, END)], crate::cells::Size::Pixels(30.)).unwrap();
        assert_eq!(seen(&l, &mut e), []);
        assert_eq!(l.sheets[0].height.size(500_000), 30.);
    }
}
