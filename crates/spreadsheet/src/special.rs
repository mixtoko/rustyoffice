//! «Go To Special»: the cells of a sheet that are of one kind, joined in as few ranges as they fit.
use crate::{Cell, Kind, Range, Sheet, Workbook, MAX_COLS, MAX_ROWS};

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

/// Cells and runs gone over before leaving it: more than any real sheet has.
const WORK: u64 = 1_000_000_000;

/// Runs of consecutive numbers.
fn runs(v: impl Iterator<Item = u32>) -> Vec<(u32, u32)> {
    let mut o: Vec<(u32, u32)> = vec![];
    for x in v {
        add(&mut o, x, x);
    }
    o
}
/// Adds a run after the others, or to the last one if they touch.
fn add(o: &mut Vec<(u32, u32)>, a: u32, b: u32) {
    match o.last_mut() {
        Some(r) if r.1 + 1 >= a => r.1 = r.1.max(b),
        _ => o.push((a, b)),
    }
}
/// Those of several lists, in order and joined.
fn union(mut v: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    v.sort_unstable();
    let mut o = vec![];
    v.into_iter().for_each(|(a, b)| add(&mut o, a, b));
    o
}
fn has(v: &[(u32, u32)], c: u32) -> bool {
    v.get(v.partition_point(|r| r.1 < c)).is_some_and(|r| r.0 <= c)
}
/// The runs, with some cells, in order, that are or are not whatever these say.
fn patched(base: &[(u32, u32)], cells: impl Iterator<Item = (u32, bool)>) -> Vec<(u32, u32)> {
    let mut o = vec![];
    let mut base = base.iter().copied().peekable();
    // The runs that go on up to a column.
    let mut before = |o: &mut Vec<(u32, u32)>, c: u32| {
        while let Some(r) = base.peek_mut().filter(|r| r.0 < c) {
            add(o, r.0, r.1.min(c - 1));
            if r.1 >= c {
                r.0 = c;
                break;
            }
            base.next();
        }
        if let Some(r) = base.peek_mut().filter(|r| r.0 == c) {
            r.0 += 1;
        }
        while base.next_if(|r| r.0 > r.1).is_some() {}
    };
    for (c, on) in cells {
        before(&mut o, c);
        if on {
            add(&mut o, c, c);
        }
    }
    before(&mut o, MAX_COLS);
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
    /// Some rows, all with the same runs.
    fn rows(&mut self, f0: u32, f1: u32, v: &[(u32, u32)]) {
        let mut before = std::mem::take(&mut self.open).into_iter().peekable();
        for &(a, b) in v {
            let mut r = Range { f0, c0: a, f1, c1: b };
            while let Some(p) = before.next_if(|p| p.c0 <= a) {
                if (p.c0, p.c1, p.f1 + 1) == (a, b, f0) {
                    r.f0 = p.f0;
                } else {
                    self.done.push(p);
                }
            }
            self.open.push(r);
        }
        self.done.extend(before);
    }
    fn count(&self) -> usize {
        self.done.len() + self.open.len()
    }
    /// The first ones: no other begins above them.
    fn end(mut self) -> Vec<Range> {
        self.done.append(&mut self.open);
        self.done.sort_by_key(|r| (r.f0, r.c0));
        self.done
    }
}

fn sees(h: &Sheet, r: Range) -> impl Iterator<Item = Range> {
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
    shown(&h.height, r.f0, r.f1).into_iter().flat_map(move |(f0, f1)| columns.clone().into_iter().map(move |(c0, c1)| Range { f0, c0, f1, c1 }))
}
/// It has something, or shows it.
fn holds(h: &Sheet, f: u32, x: &Cell) -> bool {
    x.kind != Kind::Blank || filled(h, f, x)
}
fn filled(h: &Sheet, f: u32, x: &Cell) -> bool {
    x.formula || h.array(f, x.col as u32).is_some()
}
/// The rows there are between two, and which ones they are.
fn rows_in(h: &Sheet, f0: u32, f1: u32) -> std::ops::Range<usize> {
    h.rows.partition_point(|x| x.num < f0)..h.rows.partition_point(|x| x.num <= f1)
}
fn cells_in(h: &Sheet, row: usize, c0: u32, c1: u32) -> &[Cell] {
    let v = h.row_range(row);
    &v[v.partition_point(|x| (x.col as u32) < c0)..v.partition_point(|x| x.col as u32 <= c1)]
}

impl Workbook {
    /// The cells of that kind inside the ranges, or in all the sheet if they are a single cell:
    /// the first `most` groups of them, and whether there are more. It takes what the cells that
    /// there are do, not the size of the sheet.
    pub fn special(&self, i: usize, within: &[Range], what: Special, most: usize) -> (Vec<Range>, bool) {
        let Some(h) = self.sheets.get(i) else { return (vec![], false) };
        if what == Special::Last {
            let (mut last, mut column) = (None, 0);
            for k in 0..h.rows.len() {
                let f = h.rows[k].num;
                if let Some(x) = h.row_range(k).iter().rev().find(|x| holds(h, f, x)) {
                    (last, column) = (Some(f), column.max(x.col as u32));
                }
            }
            return (last.map(|f| Range::single(f, column)).into_iter().collect(), false);
        }
        let used = Range { f0: 0, c0: 0, f1: h.used.0.clamp(1, MAX_ROWS) - 1, c1: h.used.1.clamp(1, MAX_COLS) - 1 };
        let whole = matches!(within, [] | [Range { .. }]) && within.iter().all(Range::is_single);
        // A note may be in an empty cell after all the others.
        let all = if what == Special::Notes { Range { f0: 0, c0: 0, f1: MAX_ROWS - 1, c1: MAX_COLS - 1 } } else { used };
        let within = if whole { vec![all] } else { crate::areas::disjoint(within) };
        let cut = |mut v: Vec<Range>| {
            let more = v.len() > most;
            v.truncate(most);
            (v, more)
        };
        let clipped = |v: &mut dyn Iterator<Item = Range>| {
            // Many rules are of the same cells.
            let mut seen = std::collections::HashSet::new();
            let v: Vec<Range> = v.filter(|r| seen.insert((r.f0, r.c0, r.f1, r.c1))).flat_map(|r| within.iter().filter_map(move |w| crate::areas::intersect(r, *w))).take(most + 1).collect();
            let (o, more) = cut(crate::areas::disjoint(&v));
            (o, more || v.len() > most)
        };
        match what {
            Special::Visible => return cut(within.iter().flat_map(|r| sees(h, *r)).take(most + 1).collect()),
            Special::Validated => return clipped(&mut h.validations.iter().flat_map(|v| v.ranges.iter().copied())),
            Special::Conditional => return clipped(&mut h.conditional.iter().flat_map(|v| v.ranges.iter().copied())),
            _ => {}
        }
        let mut o = vec![];
        let mut work = 0u64;
        for r in within {
            if o.len() > most || work > WORK {
                break;
            }
            // Beyond what is used there is nothing.
            let r = if whole { r } else { match crate::areas::intersect(r, all) { Some(r) => r, None => continue } };
            let mut j = Joined::default();
            let left = most - o.len();
            match what {
                Special::Notes => {
                    let mut notes = h.comments.range((r.f0, 0)..=(r.f1, MAX_COLS)).map(|x| *x.0).filter(|p| r.contains(p.0, p.1)).peekable();
                    while let Some((f, c)) = notes.next().filter(|_| j.count() <= left) {
                        let mut v = vec![c];
                        while let Some(p) = notes.next_if(|p| p.0 == f) {
                            v.push(p.1);
                        }
                        j.rows(f, f, &runs(v.into_iter()));
                    }
                }
                Special::Blanks | Special::Unlocked => self.gaps(h, r, what == Special::Blanks, &mut j, left, &mut work),
                _ => {
                    for k in rows_in(h, r.f0, r.f1) {
                        let f = h.rows[k].num;
                        let is = |x: &&Cell| {
                            let filled = filled(h, f, x);
                            let text = matches!(x.kind, Kind::SharedStr | Kind::Inline);
                            let number = matches!(x.kind, Kind::Num | Kind::Bool);
                            match what {
                                Special::Constants => !filled && (text || number || x.kind == Kind::Error),
                                Special::Texts => !filled && text,
                                Special::Numbers => !filled && number,
                                Special::Formulas => filled,
                                _ => x.kind == Kind::Error,
                            }
                        };
                        let cells = cells_in(h, k, r.c0, r.c1);
                        work += cells.len() as u64;
                        j.rows(f, f, &runs(cells.iter().filter(is).map(|x| x.col as u32)));
                        if j.count() > left || work > WORK {
                            break;
                        }
                    }
                }
            }
            o.extend(j.end());
        }
        let (o, more) = cut(o);
        (o, more || work > WORK)
    }
    /// Those without anything, or those that can be written: nearly all the rows are not there, or
    /// have nothing to say about it, and they go together.
    fn gaps(&self, h: &Sheet, r: Range, blanks: bool, j: &mut Joined, left: usize, work: &mut u64) {
        let open = |style: u16| self.styles.style(style).unlocked;
        // The rest of a merged cell is not empty: all but the first one.
        let areas = |m: &Range| {
            let below = Range { f0: m.f0 + 1, ..*m };
            [(m.c1 > m.c0).then_some(Range { c0: m.c0 + 1, f1: m.f0, ..*m }), (m.f1 > m.f0).then_some(below)].into_iter().flatten()
        };
        let clip = |x: Range| crate::areas::intersect(x, r);
        let mut areas: Vec<Range> = if blanks { h.merged.iter().flat_map(areas).filter_map(clip).collect() } else { h.open_ranges.iter().copied().filter_map(clip).collect() };
        areas.sort_unstable_by_key(|x| x.f0);
        let mut borders: Vec<u32> = areas.iter().flat_map(|x| [x.f0, x.f1 + 1]).collect();
        borders.sort_unstable();
        borders.dedup();
        let (mut borders, mut areas) = (borders.into_iter().peekable(), areas.into_iter().peekable());
        let mut active: Vec<Range> = vec![];
        // The columns inside of one of them, and those that are so in a row that says nothing.
        let mut inside = vec![];
        let by_column = if blanks { vec![] } else {
            let mut v = vec![];
            let mut at = r.c0;
            for e in h.col_styles.iter().filter(|e| e.1 >= r.c0 && e.0 <= r.c1) {
                if e.0 > at && open(0) {
                    add(&mut v, at, e.0 - 1);
                }
                if open(e.2) {
                    add(&mut v, e.0.max(r.c0), e.1.min(r.c1));
                }
                at = e.1 + 1;
            }
            if at <= r.c1 && open(0) {
                add(&mut v, at, r.c1);
            }
            v
        };
        let usual = |inside: &[(u32, u32)]| {
            if !blanks {
                return union([&by_column, inside].concat());
            }
            let mut v = vec![];
            let mut at = r.c0;
            for x in inside {
                if x.0 > at {
                    v.push((at, x.0 - 1));
                }
                at = x.1 + 1;
            }
            if at <= r.c1 {
                v.push((at, r.c1));
            }
            v
        };
        let mut base = usual(&inside);
        let mut rows = rows_in(h, r.f0, r.f1).peekable();
        let mut f = r.f0;
        while f <= r.f1 {
            if borders.next_if(|b| *b <= f).is_some() {
                active.retain(|x| x.f1 >= f);
                while let Some(x) = areas.next_if(|x| x.f0 <= f) {
                    active.push(x);
                }
                *work += active.len() as u64;
                inside = union(active.iter().map(|x| (x.c0, x.c1)).collect());
                base = usual(&inside);
            }
            let row = rows.next_if(|k| h.rows[*k].num == f);
            let last = match (row, borders.peek(), rows.peek()) {
                (Some(_), ..) => f,
                (_, a, b) => a.copied().unwrap_or(MAX_ROWS).min(b.map_or(MAX_ROWS, |k| h.rows[*k].num)).min(r.f1 + 1) - 1,
            };
            let own = row.and_then(|k| h.rows[k].style()).filter(|_| !blanks);
            let whole;
            let base = match own {
                Some(s) if open(s) => {
                    whole = vec![(r.c0, r.c1)];
                    &whole
                }
                Some(_) => &inside,
                None => &base,
            };
            let cells = row.map_or(&[][..], |k| cells_in(h, k, r.c0, r.c1));
            *work += (base.len() + cells.len()) as u64;
            if cells.is_empty() {
                j.rows(f, last, base);
            } else if blanks {
                j.rows(f, last, &patched(base, cells.iter().filter(|x| holds(h, f, x)).map(|x| (x.col as u32, false))));
            } else {
                j.rows(f, last, &patched(base, cells.iter().map(|x| (x.col as u32, open(x.style) || has(&inside, x.col as u32)))));
            }
            if j.count() > left || *work > WORK {
                return;
            }
            f = last + 1;
        }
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
        l.special(0, &Range::list(within), what, 5000).0.iter().map(Range::a1).collect::<Vec<_>>().join(" ")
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
        assert_eq!(l.special(0, &[], Special::Numbers, 100_000).0.len(), 1);
        assert_eq!(l.special(0, &[], Special::Texts, 100_000).0.len(), 60_000);
        assert!(t.elapsed().as_secs() < 5);
    }
    /// What says the same cell by cell: slow, and easy to see that it is right.
    fn one_by_one(l: &Workbook, r: Range, what: Special) -> std::collections::BTreeSet<(u32, u32)> {
        let h = &l.sheets[0];
        let is = |f: u32, c: u32| match what {
            Special::Blanks => h.cell(f, c).is_none_or(|x| !holds(h, f, x)) && h.merged_at(f, c).is_none_or(|m| (m.f0, m.c0) == (f, c)),
            _ => l.is_open_as(h, f, c, h.style(f, c)),
        };
        (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c))).filter(|p| is(p.0, p.1)).collect()
    }
    #[test]
    fn the_same_as_cell_by_cell() {
        let mut seed = 3u64;
        let mut dice = |n: u32| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % n as u64) as u32
        };
        for _ in 0..60 {
            let (mut l, mut e) = book(&[("L30", "x")]);
            for _ in 0..12 {
                let (f, c) = (dice(26), dice(9));
                let r = Range { f0: f, c0: c, f1: f + dice(4), c1: c + dice(3) };
                let free = |_: u32, _: u32| vec![crate::stylize::Restyle::Locked(false)];
                match dice(6) {
                    0 => drop(e.merge(&mut l, 0, r)),
                    1 => e.style(&mut l, 0, r, &free).unwrap(),
                    2 => e.style(&mut l, 0, Range { f0: 0, f1: MAX_ROWS - 1, ..r }, &free).unwrap(),
                    3 => e.style(&mut l, 0, Range { c0: 0, c1: MAX_COLS - 1, ..r }, &free).unwrap(),
                    4 => std::sync::Arc::make_mut(&mut l.sheets[0]).open_ranges.push(r),
                    _ => e.write(&mut l, 0, vec![(f, c, "1".into()), (f, c + 2, "2".into())]).unwrap(),
                }
            }
            for what in [Special::Blanks, Special::Unlocked] {
                let within = Range { f0: dice(3), c0: dice(3), f1: 20 + dice(9), c1: 6 + dice(5) };
                for r in [Range { f0: 0, c0: 0, f1: 29, c1: 11 }, within] {
                    let (v, more) = l.special(0, &[r], what, 10_000);
                    assert!(!more);
                    let cells: Vec<(u32, u32)> = v.iter().flat_map(|r| (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (f, c)))).collect();
                    let wanted = one_by_one(&l, r, what);
                    assert_eq!(cells.len(), wanted.len(), "{what:?} {v:?}");
                    assert_eq!(cells.into_iter().collect::<std::collections::BTreeSet<_>>(), wanted, "{what:?} {v:?}");
                }
            }
        }
    }
    #[test]
    fn a_lonely_cell_at_the_very_end() {
        let (l, _) = book(&[("A1", "1"), ("XFD1048576", "2")]);
        let t = testdir::CpuTimer::start();
        assert_eq!(text(&l, "A1", Special::Blanks), "B1:XFD1 A2:XFD1048575 A1048576:XFC1048576");
        assert_eq!(text(&l, "A1", Special::Unlocked), "");
        assert_eq!(text(&l, "A1", Special::Last), "XFD1048576");
        assert!(t.elapsed().as_millis() < 500, "{:?}", t.elapsed());
    }
    #[test]
    fn there_is_a_limit() {
        let (mut l, _) = book(&[("A1", "1"), ("XFD1048576", "2")]);
        let h = std::sync::Arc::make_mut(&mut l.sheets[0]);
        h.height = crate::Axis::new(20., (0..500_000).map(|f| (2 * f, 2 * f + 1, 0.)).collect());
        h.width = crate::Axis::new(80., (0..8000).map(|c| (2 * c, 2 * c + 1, 0.)).collect());
        let t = testdir::CpuTimer::start();
        let (v, more) = l.special(0, &[], Special::Visible, 2000);
        assert!(v.len() == 2000 && more && v[0].a1() == "B2", "{:?}", v[0]);
        assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());
        let (l, _) = book(&[("A1", "1"), ("A3", "1"), ("A5", "1"), ("B3", "x")]);
        let first = |n| {
            let (v, more) = l.special(0, &[], Special::Numbers, n);
            (v.iter().map(Range::a1).collect::<Vec<_>>().join(" "), more)
        };
        assert_eq!((first(2), first(3)), (("A1 A3".into(), true), ("A1 A3 A5".into(), false)));
        assert_eq!(l.special(0, &[], Special::Blanks, 1).0.len(), 1);
    }
    #[test]
    fn a_format_is_not_data() {
        let (mut l, mut e) = book(&[("B2", "1")]);
        e.style(&mut l, 0, Range::single(9, 9), &|_, _| vec![crate::stylize::Restyle::Bold(true)]).unwrap();
        assert_eq!(text(&l, "A1", Special::Last), "B2");
        e.write(&mut l, 0, vec![(1, 1, "".into())]).unwrap();
        assert_eq!(text(&l, "A1", Special::Last), "");
    }
    #[test]
    #[ignore = "to measure it"]
    fn measured() {
        let (mut l, mut e) = book(&[]);
        for k in 0..20u32 {
            e.write(&mut l, 0, (0..50_000).flat_map(|f| (0..20).map(move |c| (k * 50_000 + f, c, "1".to_string()))).collect()).unwrap();
        }
        for what in [Special::Blanks, Special::Unlocked, Special::Numbers, Special::Formulas, Special::Last, Special::Visible] {
            let t = testdir::CpuTimer::start();
            let n = l.special(0, &[], what, 2000).0.len();
            eprintln!("{what:?}: {n} in {:?}", t.elapsed());
        }
    }
}
