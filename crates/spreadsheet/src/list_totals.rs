//! The totals of a list, that are not rows of it: sorted with the rest, they sum other rows or none.
use crate::edit::R;
use crate::parse::{parse, Expr};
use crate::Formula;
use crate::{Range, Sheet};

/// Functions that a total is made with.
const TOTALS: [&str; 10] = ["SUM", "AVERAGE", "COUNT", "COUNTA", "MAX", "MIN", "PRODUCT", "MEDIAN", "SUBTOTAL", "AGGREGATE"];
/// Rows that may come after a list with its total: the tax, the total with it…
const MOST: u32 = 12;

/// The rows of its own column that a cell sums up, when that is all it does.
fn summed(h: &Sheet, k: usize) -> Option<(u32, u32, u32)> {
    let (f, c, x) = &h.formulas[k];
    // Without making the text of each formula of a long list.
    let base = match x {
        Formula::Own(t) => t,
        Formula::Shared(on) => &h.bases.get(on)?.2,
    };
    let name = base.trim_start_matches('=').split_once('(')?.0;
    if !TOTALS.iter().any(|t| t.eq_ignore_ascii_case(name.trim())) {
        return None;
    }
    let Expr::F(_, v) = parse(&h.formula(*f, *c as u32)?)? else { return None };
    let Expr::R(r) = v.last()? else { return None };
    let c = *c as u32;
    (r.sheet.is_none() && (r.a.0, r.b.0) == (c, c)).then(|| (*f, r.a.2.min(r.b.2), r.a.2.max(r.b.2))).filter(|(f, a, b)| a < b && !(*a..=*b).contains(f))
}

/// Of the rows `a..=b` of a list, in the columns of `r`, the first of the totals below it, or `b + 1` without
/// them. With totals among its rows it is an error, as putting them in another order leaves no sense in them.
pub(crate) fn end_of_data(h: &Sheet, r: Range, a: u32, b: u32) -> R<u32> {
    let from = h.formulas.partition_point(|x| x.0 < a);
    let v: Vec<(u32, u32, u32)> = (from..h.formulas.len()).take_while(|k| h.formulas[*k].0 <= b).filter(|k| (r.c0..=r.c1).contains(&(h.formulas[*k].1 as u32))).filter_map(|k| summed(h, k)).filter(|(_, p, q)| *p <= b && *q >= a).collect();
    let Some(&(t, ..)) = v.first() else { return Ok(b + 1) };
    // What the first one sums is all there is above it, and the others do not sum rows of below: only that total
    // with what comes after it, such as the tax.
    let below = |f: u32| h.in_range(Range { f0: f, f1: t - 1, ..r }).any(|x| x.1.kind != crate::Kind::Blank || x.1.formula);
    let whole = v.iter().filter(|x| x.0 == t).any(|x| x.1 <= a && (x.2 + 1 >= t || !below(x.2 + 1)));
    if whole && b - t < MOST && v.iter().all(|x| x.1 <= t) {
        // Nor the empty rows before it.
        return Ok((a..t).rev().find(|f| h.in_range(Range { f0: *f, f1: *f, ..r }).any(|x| x.1.kind != crate::Kind::Blank || x.1.formula)).map_or(a, |f| f + 1));
    }
    Err("La lista tiene totales entre sus filas, que dejarían de sumar lo suyo: quítalos antes, o elige solo las filas de un grupo".into())
}

#[cfg(test)]
#[path = "list_totals_tests.rs"]
mod tests;
