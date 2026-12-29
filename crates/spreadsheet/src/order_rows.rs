//! Sorting many rows, or taking the repeated ones out, without going through their cells one by one:
//! the rows are laid again with the cells of others, and only what does not follow them is computed.
use crate::dump::{CONTENT, STYLE};
use crate::edit::{Editor, R};
use crate::functions::{carried, shift};
use crate::recalc::{Graph, Pos, Read, Reader};
use crate::{Cell, Formula, Kind, Range, Row, Sheet, Workbook, MAX_ROWS};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// Fewer cells than this go one by one, and undo only keeps those.
const FROM: u64 = 5_000;

/// How far up and down the formulas of a shared one read, from their row. `None`: not known, or
/// not all that they read goes with them.
type Reach = Option<(u32, u32)>;
fn reach(base: &(u32, u16, Box<str>), own: &str) -> Reach {
    if base.2.contains('!') && carried(&base.2, 1, 0, own) != shift(&base.2, 1, 0) {
        return None;
    }
    let (mut up, mut down) = (0, 0);
    crate::plain::rewrite(&base.2, false, |_, x| {
        for k in std::iter::once(&x.a).chain(&x.b).filter(|k| !k.3 && !x.columns) {
            up = up.max(base.0.saturating_sub(k.2));
            down = down.max(k.2.saturating_sub(base.0));
        }
    })?;
    Some((up, down))
}
/// From row `f` it does not read out of the sheet.
fn fits(r: &Reach, f: u32) -> bool {
    r.is_some_and(|(up, down)| f >= up && f.saturating_add(down) < MAX_ROWS)
}
/// The formula of row `from` in row `to`, as copied there.
fn moved(h: &Sheet, reaches: &mut HashMap<u32, Reach>, (from, c, x): &(u32, u16, Formula), to: u32) -> (u32, u16, Formula) {
    let d = to as i64 - *from as i64;
    let t = match x {
        _ if d == 0 => x.clone(),
        Formula::Own(t) => Formula::Own(carried(t, d, 0, &h.name).into()),
        // The same, unless it reads out of the sheet: from there on it says #REF! wherever it goes.
        Formula::Shared(k) => match reaches.entry(*k).or_insert_with(|| h.bases.get(k).and_then(|b| reach(b, &h.name))) {
            r if fits(r, *from) && fits(r, to) => x.clone(),
            _ => h.formula(*from, *c as u32).map_or_else(|| x.clone(), |t| Formula::Own(carried(&t, d, 0, &h.name).into())),
        },
    };
    (to, *c, t)
}

impl Editor {
    /// Puts in each row of `positions` the matching row of `from`, within the columns of `r`; what is
    /// left over at the end is emptied. `false`: not done, there are few or something that is not only rows.
    pub(crate) fn order_rows(&mut self, l: &mut Workbook, i: usize, r: Range, positions: &[u32], from: &[u32]) -> R<bool> {
        if positions.len() as u64 * (r.c1 - r.c0 + 1) as u64 <= FROM {
            return Ok(false);
        }
        self.lay_rows(l, i, r, positions, from)
    }
    pub(crate) fn lay_rows(&mut self, l: &mut Workbook, i: usize, r: Range, positions: &[u32], from: &[u32]) -> R<bool> {
        let h = &l.sheets[i];
        let (Some(first), Some(last)) = (positions.first(), positions.last()) else { return Ok(false) };
        let area = Range { f0: *first, f1: *last, ..r };
        let touches = |x: &Range| crate::areas::intersect(*x, area).is_some();
        if self.is_csv()
            || h.protected
            || h.truncated
            || !l.books.is_empty()
            || !positions.is_sorted_by(|a, b| a < b)
            || l.sheets.iter().any(|h| !h.loaded || !h.arrays.is_empty() || !h.data_tables.is_empty())
            || h.pivots.iter().any(touches)
            || h.tables.iter().any(|t| t.header && touches(&Range { f1: t.range.f0, ..t.range }))
            || !h.rows.is_sorted_by(|a, b| a.num < b.num)
            // A cell twice is only in a broken file.
            || (0..h.rows.len()).any(|k| !h.row_range(k).is_sorted_by(|a, b| a.col < b.col))
        {
            return Ok(false);
        }
        self.wait_graph(l);
        self.whole(l, (i, r), |e, l| {
            let old = l.clone();
            let h = Arc::make_mut(&mut l.sheets[i]);
            let marks = lay(h, &old.sheets[i], r, positions, from);
            // Without a result, they show the formula.
            for (f, c) in h.no_value.iter().copied().filter(|p| area.contains(p.0, p.1)).collect::<Vec<_>>() {
                let Some(t) = h.formula(f, c) else { continue };
                let datum = h.save_text(&format!("={}", old.books.local(&t)));
                if let Some(x) = h.cell_mut(f, c) {
                    (x.kind, x.datum) = (Kind::Inline, datum);
                }
            }
            for x in &mut h.conditional {
                if x.ranges.iter().any(touches) {
                    x.forget();
                }
            }
            marks.into_iter().for_each(|(f, a, b)| e.k[i].cells.add_rect(Range { f0: f, f1: f, c0: a, c1: b }, CONTENT | STYLE));
            e.graph = None;
            if l.sheets.iter().any(|h| !h.formulas.is_empty()) {
                e.compute = true;
                let start = left_behind(&old, l, i, area, &positions.iter().copied().zip(from.iter().copied()).collect::<Vec<_>>());
                if !start.is_empty() {
                    let g = Graph::new(l);
                    let mut what: BTreeSet<Pos> = g.affected(l, &start).into_iter().collect();
                    what.extend(start.iter().filter(|p| l.sheets[p.0].cell(p.1, p.2).is_some_and(|c| c.formula)));
                    e.graph = Some(g);
                    e.recompute(l, &what.into_iter().collect::<Vec<_>>(), &mut vec![]);
                }
            }
            Ok(())
        })?;
        Ok(true)
    }
}

/// Lays the rows of `h`, which is `old`, and returns the cells that changed: their row, and the first and last column of those side by side.
fn lay(h: &mut Sheet, old: &Sheet, r: Range, positions: &[u32], from: &[u32]) -> Vec<(u32, u32, u32)> {
    let cols = r.c0 as u16..=r.c1 as u16;
    let (mut reaches, mut marks) = (HashMap::new(), vec![]);
    h.rows.clear();
    h.cells.clear();
    h.formulas.clear();
    h.cells.reserve(old.cells.len());
    h.formulas.reserve(old.formulas.len());
    let of_row = |f: u32| {
        let a = old.formulas.partition_point(|x| x.0 < f);
        &old.formulas[a..a + old.formulas[a..].partition_point(|x| x.0 == f)]
    };
    let mut no_value: Vec<(u32, u32)> = vec![];
    let mut next = positions.iter().enumerate().peekable();
    let mut rows = old.rows.iter().peekable();
    while let Some(f) = [rows.peek().map(|x| x.num), next.peek().map(|x| *x.1)].into_iter().flatten().min() {
        let row = rows.next_if(|x| x.num == f);
        let own = row.map_or(&[][..], |x| &old.cells[x.range()]);
        let at = next.next_if(|x| *x.1 == f).map(|x| from.get(x.0).copied());
        h.rows.push(row.map_or_else(|| Row::new(f, 0, None), |x| x.like(x)).alone(h.cells.len() as u32));
        if at.is_none() || at == Some(Some(f)) {
            h.cells.extend_from_slice(own);
            h.formulas.extend(of_row(f).iter().cloned());
            h.end_row();
            continue;
        }
        let from = at.flatten();
        let there = from.map_or(&[][..], |d| old.row(d));
        let inside = |v: &[Cell]| (v.partition_point(|c| c.col < *cols.start()), v.partition_point(|c| c.col <= *cols.end()));
        let ((a, b), (p, q)) = (inside(own), inside(there));
        h.cells.extend_from_slice(&own[..a]);
        let (mut x, mut y) = (own[a..b].iter().peekable(), there[p..q].iter().peekable());
        let from_row = from.and_then(|d| old.row_index(d)).map(|k| &old.rows[k]);
        while let Some(c) = [x.peek().map(|c| c.col), y.peek().map(|c| c.col)].into_iter().flatten().min() {
            let (mine, new) = (x.next_if(|k| k.col == c), y.next_if(|k| k.col == c));
            match marks.last_mut() {
                Some((g, _, b)) if (*g, *b + 1) == (f, c as u32) => *b += 1,
                _ => marks.push((f, c as u32, c as u32)),
            }
            let cell = match (new, from) {
                (Some(new), _) => *new,
                // An empty one looks as the row it comes from; what is left over, as it was.
                (None, Some(_)) => Cell { col: c, style: old.style_in(from_row, c as u32), kind: Kind::Blank, datum: 0, formula: false },
                (None, None) => Cell { kind: Kind::Blank, datum: 0, formula: false, ..mine.copied().unwrap_or(Cell { col: c, style: 0, kind: Kind::Blank, datum: 0, formula: false }) },
            };
            if cell.kind != Kind::Blank || cell.formula || cell.style != 0 || old.style_in(row, c as u32) != 0 {
                h.cells.push(cell);
            }
        }
        h.cells.extend_from_slice(&own[b..]);
        let mine = of_row(f);
        h.formulas.extend(mine.iter().filter(|x| x.1 < *cols.start()).cloned());
        if let Some(d) = from {
            h.formulas.extend(of_row(d).iter().filter(|x| cols.contains(&x.1)).map(|x| moved(old, &mut reaches, x, f)));
            if !old.no_value.is_empty() {
                no_value.extend(there[p..q].iter().filter(|c| old.no_value.contains(&(d, c.col as u32))).map(|c| (f, c.col as u32)));
            }
        }
        h.formulas.extend(mine.iter().filter(|x| x.1 > *cols.end()).cloned());
        h.end_row();
    }
    if !old.no_value.is_empty() {
        let laid: std::collections::HashSet<u32> = positions.iter().copied().zip(from.iter().map(|x| Some(*x)).chain(std::iter::repeat(None))).filter(|x| x.1 != Some(x.0)).map(|x| x.0).collect();
        h.no_value.retain(|p| !(laid.contains(&p.0) && p.1 >= r.c0 && p.1 <= r.c1));
        h.no_value.extend(no_value);
    }
    marks
}

/// The formulas whose result may not be the one they had, or came with: all but those that read their
/// own row, which came with them, and what has not moved. `order`: each row and where it comes from.
fn left_behind(old: &Workbook, l: &Workbook, i: usize, area: Range, order: &[(u32, u32)]) -> Vec<Pos> {
    let (mut now, mut before) = (Reader::default(), Reader::default());
    let from: HashMap<u32, u32> = order.iter().copied().filter(|x| x.0 != x.1).collect();
    let touches = |x: &Read| x.reads(i) && crate::areas::intersect(x.range, area).is_some();
    let mut start = vec![];
    for (j, h) in l.sheets.iter().enumerate() {
        let looking: std::collections::HashSet<u32> = h.bases.iter().filter(|b| crate::structure::looks(&b.1 .2)).map(|b| *b.0).collect();
        for (f, c, t) in &h.formulas {
            let p = (j, *f, *c as u32);
            let came = if j == i && p.2 >= area.c0 && p.2 <= area.c1 { from.get(f) } else { None };
            let places = || match t {
                Formula::Own(t) => t.contains("#REF!") || crate::structure::looks(t),
                Formula::Shared(k) => looking.contains(k),
            };
            let (reads, always) = now.read(l, p);
            let stays = !always
                && !h.no_value.contains(&(p.1, p.2))
                && match came {
                    None => !reads.iter().any(touches),
                    Some(d) => {
                        let own = |x: &Read, f: u32| x.sheets == (i, i) && x.range.f0 == f && x.range.f1 == f && x.range.c0 >= area.c0 && x.range.c1 <= area.c1;
                        // One of several rows may give only the cell of the row of the formula.
                        let same = |a: &Read, b: &Read| a == b && a.range.f0 == a.range.f1 && !touches(a) || own(a, *f) && own(b, *d) && (a.range.c0, a.range.c1) == (b.range.c0, b.range.c1);
                        !places() && {
                            let was = before.read(old, (i, *d, p.2)).0;
                            reads.len() == was.len() && reads.iter().zip(&was).all(|(a, b)| same(a, b))
                        }
                    }
                };
            if !stays {
                start.push(p);
            }
        }
    }
    start
}

#[cfg(test)]
mod tests {
    use super::*;
    use ooxml::Package;

    /// A sheet that comes from a file, big enough: only what does not come with its row is computed.
    #[test]
    fn a_big_sheet_is_sorted_at_once() {
        const N: u32 = 1_500;
        let mut q = Package::from_bytes(crate::blank::template("H").write().unwrap()).unwrap();
        let part = "xl/worksheets/sheet1.xml";
        let mut rows = String::from("<row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>n</t></is></c><c r=\"F1\"><f>SUM(C2:C1501)</f><v>1</v></c><c r=\"G1\"><f>B2*1</f><v>1</v></c></row>");
        for f in 2..=N + 1 {
            let n = (f * 7919) % 1_511;
            let shared = if f == 2 { format!("<f t=\"shared\" ref=\"C2:C{}\" si=\"0\">A2+B2</f>", N + 1) } else { "<f t=\"shared\" si=\"0\"/>".into() };
            // The saved result of D is wrong on purpose: it stays if it is not computed again.
            rows += &format!("<row r=\"{f}\"><c r=\"A{f}\"><v>{n}</v></c><c r=\"B{f}\"><v>{f}</v></c><c r=\"C{f}\">{shared}<v>{}</v></c><c r=\"D{f}\"><f>A{f}*$B$1</f><v>7</v></c></row>", n + f);
        }
        let s = String::from_utf8(q.part(part).unwrap()).unwrap().replace("<sheetData/>", &format!("<sheetData>{rows}</sheetData>"));
        q.set(part, s.into_bytes());
        let b = q.write().unwrap();
        let mut l = Workbook::from_package(&mut Package::from_bytes(b.clone()).unwrap(), &mut |_| {}).unwrap();
        let mut e = Editor::new(b, false).unwrap();
        let show = |l: &Workbook, p: &str| { let (f, c) = crate::cell_ref(p).unwrap(); l.visible(&l.sheets[0], f, c) };
        let (was, moves) = (show(&l, "A2"), e.moves());
        e.sort_by(&mut l, 0, Range { f0: 0, c0: 0, f1: N, c1: 3 }, &[(0, false)], true).unwrap();
        assert_eq!(e.moves(), moves + 1);
        let num = |l: &Workbook, p: &str| show(l, p).parse::<u32>().unwrap();
        let all: Vec<u32> = (2..=N + 1).map(|f| num(&l, &format!("A{f}"))).collect();
        assert!(all.is_sorted());
        for f in [2, 700, N + 1] {
            assert_eq!(num(&l, &format!("C{f}")), num(&l, &format!("A{f}")) + num(&l, &format!("B{f}")));
            assert_eq!(l.sheets[0].formula(f - 1, 2), Some(format!("A{f}+B{f}")));
            assert_eq!(l.sheets[0].formula(f - 1, 3), Some(format!("A{f}*$B$1")));
        }
        assert_eq!((show(&l, "D700"), show(&l, "G1")), ("7".into(), show(&l, "B2")));
        let again = Workbook::from_package(&mut Package::from_bytes(e.bytes(&l).unwrap()).unwrap(), &mut |_| {}).unwrap();
        crate::in_place::check(&l, &again, true);
        // What is changed next reaches who reads it where it is now.
        e.write(&mut l, 0, vec![(1, 1, "5000".into())]).unwrap();
        assert_eq!((num(&l, "C2"), show(&l, "G1")), (num(&l, "A2") + 5000, "5000".into()));
        e.undo(&mut l, false);
        e.undo(&mut l, false);
        assert_eq!(show(&l, "A2"), was);
    }
}
