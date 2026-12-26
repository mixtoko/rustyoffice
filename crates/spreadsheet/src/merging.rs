//! Merging cells with something in several of them: what stays in the merged one.
use crate::edit::{Content, Editor, R};
use crate::{Cell, Kind, Range, Sheet, Workbook};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keep {
    /// The first cell with something, by rows.
    First,
    /// The texts of all of them, with a space between.
    Joined,
}
/// Longest text of a cell in Excel.
pub(crate) const MAX_TEXT: usize = 32_767;

/// Cells of the range that would lose what they have if it were merged now. None if all say the same:
/// one of them says it all.
pub fn at_stake(l: &Workbook, h: &Sheet, r: Range) -> usize {
    if h.merged.iter().any(|m| crate::areas::inside(*m, r)) {
        // It unmerges.
        return 0;
    }
    let full = || h.in_range(r).filter(|(_, c)| c.kind != Kind::Blank || c.formula).map(|x| x.1);
    let Some(first) = full().next() else { return 0 };
    // `raw` is only of the texts.
    let same = |c: &Cell| if matches!(c.kind, Kind::SharedStr | Kind::Inline) { l.raw(h, c) == l.raw(h, first) } else { c.datum == first.datum };
    if full().all(|c| !c.formula && c.kind == first.kind && same(c)) {
        return 0;
    }
    full().count() - 1
}

impl Editor {
    /// Merges the cells when several of them have something. With one only, wherever it is, it stays.
    pub fn merge_keeping(&mut self, l: &mut Workbook, i: usize, r: Range, keep: Keep) -> R<()> {
        self.joined(l, |e, l| {
            let h = l.sheets[i].clone();
            let full: Vec<(u32, u32)> = h.in_range(r).filter(|(_, c)| c.kind != Kind::Blank || c.formula).map(|(f, c)| (f, c.col as u32)).collect();
            let corner = (r.f0, r.c0);
            let Some(&first) = full.first() else { return e.merge(l, i, r) };
            let rest = |stays: (u32, u32)| full.iter().filter(|p| **p != stays).map(|p| (p.0, p.1, Some(Content::empty()), None)).collect::<Vec<_>>();
            if keep == Keep::Joined && full.len() > 1 {
                let mut t = String::new();
                for (f, c) in &full {
                    let x = l.visible(&h, *f, *c);
                    if !t.is_empty() && !x.is_empty() {
                        t.push(' ');
                    }
                    t.push_str(&x);
                    if t.len() > 4 * MAX_TEXT {
                        break;
                    }
                }
                let t: String = t.chars().take(MAX_TEXT).collect();
                let mut v = rest(corner);
                v.push((corner.0, corner.1, Some(Content::from_value(crate::eval::Value::Txt(t))), None));
                e.change(l, i, v, r)?;
            } else {
                let v = rest(first);
                if !v.is_empty() {
                    e.change(l, i, v, r)?;
                }
                if first != corner {
                    // Moved, so the formulas that use it follow it.
                    let what = Editor::copy(l, i, Range::single(first.0, first.1), String::new(), true);
                    e.paste(l, i, Range::single(corner.0, corner.1), &what, false)?;
                }
            }
            e.merge(l, i, r)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    #[test]
    fn what_stays_is_chosen() {
        let see = |l: &Workbook, a: &str| crate::cell_ref(a).map(|p| l.visible(&l.sheets[0], p.0, p.1)).unwrap();
        let r = Range::read("A1:C1").unwrap();
        // Only one, not in the corner: it goes there with who uses it.
        let (mut l, mut e) = workbook(&[";5;", "=B1*2;;"]);
        assert_eq!(at_stake(&l, &l.sheets[0], r), 0);
        e.merge_keeping(&mut l, 0, r, Keep::First).unwrap();
        assert_eq!((see(&l, "A1"), see(&l, "A2"), l.sheets[0].merged.len()), ("5".into(), "10".into(), 1));
        e.undo(&mut l, false).unwrap();
        assert_eq!((see(&l, "A1"), see(&l, "B1"), l.sheets[0].merged.len()), ("".into(), "5".into(), 0));
        for (keep, text) in [(Keep::First, "lunes"), (Keep::Joined, "lunes 3")] {
            let (mut l, mut e) = workbook(&[";lunes;3"]);
            assert_eq!(at_stake(&l, &l.sheets[0], r), 1);
            assert!(e.merge(&mut l, 0, r).is_err());
            e.merge_keeping(&mut l, 0, r, keep).unwrap();
            assert_eq!((see(&l, "A1"), see(&l, "C1"), at_stake(&l, &l.sheets[0], r)), (text.into(), "".into(), 0));
        }
    }

    #[test]
    fn what_says_the_same_is_not_lost() {
        let r = Range::read("A1:C1").unwrap();
        for (line, stake) in [("Lengua;Lengua;Lengua", 0), ("3;3;", 0), ("3;4;", 1), ("3;3;3,5", 2), ("TRUE;FALSE;", 1), ("Lengua;lengua;", 1), ("3;=1+2;", 1), ("Lengua;;3", 1)] {
            let (mut l, mut e) = workbook(&[line]);
            assert_eq!(at_stake(&l, &l.sheets[0], r), stake, "{line}");
            if stake == 0 {
                e.merge_keeping(&mut l, 0, r, Keep::First).unwrap();
                assert_eq!((l.sheets[0].merged.len(), l.sheets[0].in_range(r).filter(|x| x.1.kind != Kind::Blank).count()), (1, 1));
            }
        }
    }
}
