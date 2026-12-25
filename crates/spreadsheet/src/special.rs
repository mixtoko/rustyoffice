//! «Go To Special»: the cells of a sheet that are of one kind, joined in as few ranges as they fit.
use crate::{Kind, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Special {
    Blanks,
    /// Texts, numbers and dates typed in.
    Constants,
    Texts,
    Numbers,
    Formulas,
    Errors,
    /// What is left in sight with rows or columns hidden.
    Visible,
    /// What can be changed with the sheet protected.
    Unlocked,
    Notes,
    Validated,
    Conditional,
    /// The last cell with something.
    Last,
}

/// Runs of consecutive numbers.
fn runs(v: impl Iterator<Item = u32>) -> Vec<(u32, u32)> {
    let mut o: Vec<(u32, u32)> = vec![];
    for x in v {
        match o.last_mut() {
            Some(r) if r.1 + 1 == x => r.1 = x,
            _ => o.push((x, x)),
        }
    }
    o
}
/// Joins the runs of each row, which come in order, with the same ones of the row above.
#[derive(Default)]
struct Joined {
    done: Vec<Range>,
    /// Those that reach the last row, by column.
    open: Vec<Range>,
}
impl Joined {
    fn row(&mut self, f: u32, v: &[(u32, u32)]) {
        let mut before = std::mem::take(&mut self.open).into_iter().peekable();
        for &(a, b) in v {
            let mut r = Range { f0: f, c0: a, f1: f, c1: b };
            while let Some(p) = before.next_if(|p| p.c0 <= a) {
                if (p.c0, p.c1, p.f1 + 1) == (a, b, f) {
                    r.f0 = p.f0;
                } else {
                    self.done.push(p);
                }
            }
            self.open.push(r);
        }
        self.done.extend(before);
    }
    fn end(mut self) -> Vec<Range> {
        self.done.append(&mut self.open);
        self.done.sort_by_key(|r| (r.f0, r.c0));
        self.done
    }
}

fn sees(h: &Sheet, r: Range) -> Vec<Range> {
    // Only the borders of the runs of sizes can change it.
    let shown = |axis: &crate::Axis, a: u32, b: u32| {
        let mut v = vec![];
        let mut at = a;
        for (x, y, _) in axis.list().filter(|t| t.2 == 0.) {
            if y <= at {
                continue;
            }
            if x > b {
                break;
            }
            if x > at {
                v.push((at, x - 1));
            }
            at = y;
        }
        if at <= b {
            v.push((at, b));
        }
        v
    };
    let columns = shown(&h.width, r.c0, r.c1);
    shown(&h.height, r.f0, r.f1).into_iter().flat_map(|(f0, f1)| columns.iter().map(move |&(c0, c1)| Range { f0, c0, f1, c1 })).collect()
}

impl Workbook {
    /// The cells of that kind inside the ranges, or in all the sheet if they are a single cell.
    pub fn special(&self, i: usize, within: &[Range], what: Special) -> Vec<Range> {
        let Some(h) = self.sheets.get(i) else { return vec![] };
        let used = Range { f0: 0, c0: 0, f1: h.used.0.max(1) - 1, c1: h.used.1.max(1) - 1 };
        if what == Special::Last {
            return vec![Range::single(used.f1, used.c1)];
        }
        let whole = matches!(within, [] | [Range { .. }]) && within.iter().all(Range::is_single);
        // A note may be in an empty cell after all the others.
        let all = if what == Special::Notes { Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 } } else { used };
        let within = if whole { vec![all] } else { crate::areas::disjoint(within) };
        let clipped = |v: &mut dyn Iterator<Item = Range>| {
            let v: Vec<Range> = v.collect();
            let v: Vec<Range> = v.iter().flat_map(|r| within.iter().filter_map(|w| crate::areas::intersect(*r, *w))).collect();
            crate::areas::disjoint(&v)
        };
        match what {
            Special::Visible => return within.iter().flat_map(|r| sees(h, *r)).collect(),
            Special::Validated => return clipped(&mut h.validations.iter().flat_map(|v| v.ranges.iter().copied())),
            Special::Conditional => return clipped(&mut h.conditional.iter().flat_map(|v| v.ranges.iter().copied())),
            _ => {}
        }
        let mut o = vec![];
        for r in within {
            // Beyond what is used there is nothing, and it is not looked at row by row.
            let r = if whole { r } else { match crate::areas::intersect(r, all) { Some(r) => r, None => continue } };
            let mut j = Joined::default();
            if what == Special::Notes {
                let mut notes = h.comments.range((r.f0, 0)..=(r.f1, MAX_COLS)).map(|x| *x.0).filter(|p| r.contains(p.0, p.1)).peekable();
                while let Some((f, c)) = notes.next() {
                    let mut v = vec![c];
                    while let Some(p) = notes.next_if(|p| p.0 == f) {
                        v.push(p.1);
                    }
                    j.row(f, &runs(v.into_iter()));
                }
                o.extend(j.end());
                continue;
            }
            for f in r.f0..=r.f1.min(MAX_ROWS - 1) {
                let cells = h.row(f).iter().filter(|x| (r.c0..=r.c1).contains(&(x.col as u32)));
                let is = |x: &crate::Cell| {
                    let filled = x.formula || h.array(f, x.col as u32).is_some();
                    let text = matches!(x.kind, Kind::SharedStr | Kind::Inline);
                    let number = matches!(x.kind, Kind::Num | Kind::Bool);
                    match what {
                        Special::Constants => !filled && (text || number || x.kind == Kind::Error),
                        Special::Texts => !filled && text,
                        Special::Numbers => !filled && number,
                        Special::Formulas => filled,
                        Special::Errors => x.kind == Kind::Error,
                        _ => filled || x.kind != Kind::Blank,
                    }
                };
                let v = match what {
                    Special::Unlocked => runs((r.c0..=r.c1).filter(|c| self.is_open_as(h, f, *c, h.style(f, *c)))),
                    Special::Blanks => {
                        // Between those that have something, and the rest of a merged one is not empty.
                        let mut full = cells.filter(|x| is(x)).map(|x| x.col as u32).peekable();
                        runs((r.c0..=r.c1).filter(|c| {
                            while full.next_if(|x| x < c).is_some() {}
                            full.peek() != Some(c) && h.merged_at(f, *c).is_none_or(|m| (m.f0, m.c0) == (f, *c))
                        }))
                    }
                    _ => runs(cells.filter(|x| is(x)).map(|x| x.col as u32)),
                };
                j.row(f, &v);
            }
            o.extend(j.end());
        }
        o
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Editor;

    fn found(cells: &[(&str, &str)], within: &str, what: Special) -> String {
        let (l, _) = book(cells);
        text(&l, within, what)
    }
    fn book(cells: &[(&str, &str)]) -> (Workbook, Editor) {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, cells.iter().map(|x| crate::cell_ref(x.0).map(|p| (p.0, p.1, x.1.to_string())).unwrap()).collect()).unwrap();
        (l, e)
    }
    fn text(l: &Workbook, within: &str, what: Special) -> String {
        l.special(0, &Range::list(within), what).iter().map(Range::a1).collect::<Vec<_>>().join(" ")
    }
    const CELLS: &[(&str, &str)] = &[("A1", "uno"), ("B1", "2"), ("A2", "tres"), ("B2", "=B1*2"), ("A4", "=1/0"), ("C4", "x"), ("D5", "7")];

    #[test]
    fn each_kind() {
        let f = |what| found(CELLS, "A1", what);
        assert_eq!(f(Special::Constants), "A1:B1 A2 C4 D5");
        assert_eq!(f(Special::Texts), "A1:A2 C4");
        assert_eq!(f(Special::Numbers), "B1 D5");
        assert_eq!(f(Special::Formulas), "B2 A4");
        assert_eq!(f(Special::Errors), "A4");
        assert_eq!(f(Special::Last), "D5");
        assert_eq!(f(Special::Blanks), "C1:D2 A3:D3 B4 D4 A5:C5");
        assert_eq!(f(Special::Unlocked), "");
        // Only in what is chosen.
        assert_eq!(found(CELLS, "B1:C2", Special::Blanks), "C1:C2");
        assert_eq!(found(CELLS, "B1:C2 A4:D5", Special::Formulas), "B2 A4");
        assert_eq!(found(CELLS, "K40:L90", Special::Blanks), "");
    }
    #[test]
    fn what_is_in_sight() {
        let (mut l, mut e) = book(CELLS);
        e.show_rows(&mut l, 0, true, &[(1, 2)], false).unwrap();
        e.show_rows(&mut l, 0, false, &[(1, 1)], false).unwrap();
        assert_eq!(text(&l, "A1:D5", Special::Visible), "A1 C1:D1 A4:A5 C4:D5");
        // Whole columns cost what their hidden runs do, not their rows.
        assert_eq!(text(&l, "A1:C1048576", Special::Visible), "A1 C1 A4:A1048576 C4:C1048576");
    }
    #[test]
    fn notes_and_merged_ones() {
        let (mut l, mut e) = book(CELLS);
        for p in [(0, 0), (1, 0), (1, 3), (8, 1)] {
            e.set_comment(&mut l, 0, p, Some("n".into())).unwrap();
        }
        assert_eq!(text(&l, "A1:J20", Special::Notes), "A1:A2 D2 B9");
        assert_eq!(text(&l, "C3", Special::Notes), "A1:A2 D2 B9");
        e.merge(&mut l, 0, Range::read("C1:D2").unwrap()).unwrap();
        assert_eq!(text(&l, "A1:D2", Special::Blanks), "C1");
    }
    #[test]
    fn a_long_sheet_is_quick() {
        let mut q = crate::blank::template("H");
        let mut l = Workbook::from_package(&mut q, &mut |_| {}).unwrap();
        let mut e = Editor::from_package(q).unwrap();
        e.write(&mut l, 0, (0..60_000).flat_map(|f| [(f, 0, "1".to_string()), (f, 2 + f % 2, "x".to_string())]).collect()).unwrap();
        let t = testdir::CpuTimer::start();
        assert_eq!(l.special(0, &[], Special::Numbers).len(), 1);
        assert_eq!(l.special(0, &[], Special::Texts).len(), 60_000);
        assert!(t.elapsed().as_secs() < 5);
    }
}
