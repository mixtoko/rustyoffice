//! What a deletion would take that is not in the record: rejecting it would not leave things as they were.
use super::record::runs;
use super::refs::{ends_in, parse, Piece, Ref};
use super::{Axis, Track, NOT_NOW};
use crate::edit::{Editor, R};
use crate::structure::{fix, Op};
use crate::tables::{without_columns, Total};
use crate::{Range, Table, Workbook};

impl Editor {
    /// Before rows, columns or the whole sheet `i` are deleted. Only while changes are recorded.
    pub(crate) fn can_come_back(&self, l: &Workbook, i: usize, op: &Op) -> R<()> {
        if !self.tracks(l) {
            return Ok(());
        }
        let gone: Vec<(Axis, u32, u32)> = match op {
            Op::Remove { .. } => vec![(Axis::Sheets, i as u32, 1)],
            _ => runs(op).into_iter().filter(|r| r.2 < 0).map(|r| (r.0, r.1, r.2.unsigned_abs() as u32)).collect(),
        };
        if gone.is_empty() {
            return Ok(());
        }
        // A filter with no rows or no columns left is gone, with what it asked for.
        // So is what it asked of a column.
        let unfiltered = l.sheets[i].filter.as_ref().is_some_and(|g| gone.iter().any(|(axis, p, n)| match axis {
            Axis::Columns if (g.range.c0..=g.range.c1).any(|c| c >= *p && c - p < *n && g.uses(c)) => true,
            Axis::Rows => *p <= g.range.f0 && g.range.f1 - p < *n,
            Axis::Columns => *p <= g.range.c0 && g.range.c1 - p < *n,
            Axis::Sheets => false,
        }));
        let lost = unfiltered || l.sheets[i].tables.iter().any(|t| gone.iter().any(|g| table_loses(l, i, t, *g))) || own_names(l, i, op) || rules_lose(l, i, op, &gone);
        if lost { Err(NOT_NOW.into()) } else { Ok(()) }
    }
}
/// Somebody would no longer find what they name of the table, or it would not come back at all.
fn table_loses(l: &Workbook, i: usize, t: &Table, (axis, p, n): (Axis, u32, u32)) -> bool {
    let has = |x: u32| x >= p && x - p < n;
    let r: Range = t.range;
    match axis {
        Axis::Rows => t.id == 0 && has(r.f1) || p <= r.f0 && has(r.f1),
        Axis::Columns if p > r.c1 || p + n <= r.c0 => false,
        Axis::Columns => {
            let out = |j: usize| has(r.c0 + j as u32);
            let more = (0..t.columns.len()).filter(|j| out(*j)).any(|j| t.calculated.get(j).is_some_and(|x| x.is_some()) || t.totals_row.get(j).is_some_and(|x| *x != Total::None));
            let filtered = t.filter.as_ref().is_some_and(|g| g.criteria.keys().any(|c| has(*c)));
            // Without a row of titles its names are nowhere else.
            !t.header || t.id == 0 || (0..t.columns.len()).all(out) || more || filtered || named(l, i, t, &out, &|_, _, _| false)
        }
        // It is not in the record, not even for the formulas of its own sheet.
        Axis::Sheets => named(l, i, t, &|_| true, &|_, _, _| false),
    }
}
/// Whether a formula, or a name, says some of those columns; but for those of the cells of `but`.
pub(super) fn named(l: &Workbook, i: usize, t: &Table, out: &dyn Fn(usize) -> bool, but: &dyn Fn(usize, u32, u32) -> bool) -> bool {
    let says = |f: &str, here: bool| without_columns(f, t, here, out).is_some();
    let cells = l.sheets.iter().enumerate().any(|(j, h)| h.formulas.iter().any(|(f, c, _)| h.formula(*f, *c as u32).is_some_and(|x| says(&x, j == i && t.range.contains(*f, *c as u32))) && !but(j, *f, *c as u32)));
    cells || l.names.iter().any(|n| says(&n.formula, false)) || l.sheets.iter().any(|h| rules(h).any(|(_, f)| says(f, false)))
}
/// A sheet would come back without the names that are only its own.
fn own_names(l: &Workbook, i: usize, op: &Op) -> bool {
    matches!(op, Op::Remove { .. }) && l.names.iter().any(|n| n.sheet == Some(i) && !n.name.to_ascii_lowercase().starts_with("_xlnm"))
}
/// The formulas of the validations and the conditional formats of a sheet, with the cells they are for.
fn rules(h: &crate::Sheet) -> impl Iterator<Item = (&[Range], &str)> {
    let v = h.validations.iter().flat_map(|v| [(&v.ranges[..], &*v.f1), (&v.ranges[..], &*v.f2)]);
    v.chain(h.conditional.iter().flat_map(|c| {
        let limits = c.def.limits.iter().filter(|x| x.kind == "formula").map(|x| &x.value);
        c.def.formulas.iter().chain(limits).map(|f| (&c.ranges[..], &**f))
    }))
}
/// One of other cells that are not deleted would read less for ever.
fn rules_lose(l: &Workbook, i: usize, op: &Op, gone: &[(Axis, u32, u32)]) -> bool {
    let name = &*l.sheets[i].name;
    let names = Track::new(l).names;
    // What says no `$` goes with the cells it is for.
    let fixed = |r: &Ref, axis: Axis| match axis {
        Axis::Rows => r.marks[1] || r.two && r.marks[3],
        Axis::Columns => r.marks[0] || r.two && r.marks[2],
        Axis::Sheets => true,
    };
    l.sheets.iter().enumerate().any(|(j, h)| {
        rules(h).any(|(cells, f)| {
            // Those that go with their cells are not in the record, and it is said.
            let goes = j == i && cells.iter().all(|r| gone.iter().any(|(axis, p, n)| match axis {
                Axis::Rows => r.f0 >= *p && r.f1 - p < *n,
                Axis::Columns => r.c0 >= *p && r.c1 - p < *n,
                Axis::Sheets => true,
            }));
            !goes
                && !f.is_empty()
                && fix(f, j == i, name, op).is_some()
                && parse(f, Some(j), &names).is_some_and(|v| {
                    v.iter().any(|x| match x {
                        Piece::Ref(r) => gone.iter().any(|(axis, p, n)| ends_in(r, *axis, i, *p, *n) && (j != i || fixed(r, *axis))),
                        Piece::Span(a, b, _) => matches!(op, Op::Remove { .. }) && (a.n == i as u32 || b.n == i as u32),
                        Piece::Text(_) => false,
                    })
                })
        })
    })
}
