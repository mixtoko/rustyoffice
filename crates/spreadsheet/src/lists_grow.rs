//! A row typed below a list goes on with what the rows above share, as Excel does with «Extend data
//! range formats and formulas»: what is typed takes the format of its column, the formulas that
//! read it are put beside it, and a total below counts it.
use crate::edit::{Editor, R};
use crate::eval::Value;
use crate::functions::shift;
use crate::parse::{bbox, deps, parse, Deps, Expr};
use crate::{Kind, Range, Restyle, Sheet, Workbook, MAX_COLS, MAX_ROWS};
use ooxml::format::Format;

/// The rows above that are looked at, and how many of them have to agree.
const LAST: u32 = 5;
const AGREE: usize = 3;
/// Columns of the list looked at on each side of what is typed.
const SIDE: u32 = 256;
/// Empty rows between a list and its total.
const GAP: u32 = 5;

fn full(h: &Sheet, f: u32, c: u32) -> bool {
    h.cell(f, c).is_some_and(|x| x.kind != Kind::Blank || x.formula)
}
fn above(f: u32) -> std::ops::Range<u32> {
    f.saturating_sub(LAST)..f
}
/// Tables and pivot tables have their own rows.
fn ruled(h: &Sheet, r: Range) -> bool {
    let hit = |x: &Range| crate::areas::intersect(*x, r).is_some();
    h.tables.iter().any(|t| hit(&t.range)) || h.pivots.iter().any(hit)
}
/// The style that the rows above `f` share in a column, if it is one.
fn shared_style(h: &Sheet, f: u32, c: u32) -> Option<u16> {
    let v: Vec<u16> = above(f).filter_map(|g| h.cell(g, c)).filter(|x| x.kind != Kind::Blank || x.formula).map(|x| x.style).collect();
    v.iter().rev().copied().find(|s| v.iter().filter(|x| *x == s).count() >= AGREE).filter(|s| *s != 0)
}
/// The formula that the rows above `f` share in a column, as it is for that row, and the rows that have it.
fn shared_formula(h: &Sheet, f: u32, c: u32) -> Option<(String, Vec<u32>)> {
    let v: Vec<(u32, String)> = above(f).filter(|g| h.cell(*g, c).is_some_and(|x| x.formula) && h.array(*g, c).is_none()).filter_map(|g| Some((g, h.formula(g, c)?))).collect();
    if v.len() < AGREE {
        return None;
    }
    v.iter().rev().find_map(|(g, x)| {
        let same: Vec<u32> = v.iter().filter(|(k, y)| k == g || shift(x, *k as i64 - *g as i64, 0) == *y).map(|y| y.0).collect();
        (same.len() >= AGREE).then(|| (shift(x, f as i64 - *g as i64, 0), same))
    })
}
/// The first and the last column of the list above `f` around `c`: without an empty one between them.
fn columns(h: &Sheet, f: u32, c: u32) -> (u32, u32) {
    let used = |c: u32| above(f).any(|g| full(h, g, c)) && !ruled(h, Range { f0: f.saturating_sub(LAST), c0: c, f1: f, c1: c });
    let (mut a, mut b) = (c, c);
    while a > 0 && c - a < SIDE && used(a - 1) {
        a -= 1;
    }
    while b + 1 < MAX_COLS && b - c < SIDE && used(b + 1) {
        b += 1;
    }
    (a, b)
}
/// The columns of row `f` that a formula of it reads with references that move with it.
fn reads(l: &Workbook, i: usize, (f, c): (u32, u32), x: &str, (a, b): (u32, u32)) -> Vec<u32> {
    let mut d = Deps::default();
    deps(l, i, (f, c), x, 0, &mut d);
    let mut v: Vec<u32> = d.ranges.iter().filter(|(j, p, q)| *j == i && !(p.3 && q.3)).map(|(_, p, q)| bbox(p, q)).filter(|r| r.f0 <= f && f <= r.f1 && (r.f0, r.f1) != (0, MAX_ROWS - 1)).flat_map(|r| r.c0.max(a)..=r.c1.min(b)).collect();
    v.sort_unstable();
    v.dedup();
    v
}
/// Whether a cell has a formula of its own that reads the rows above, as a total does.
fn sums_up(l: &Workbook, i: usize, (f, c): (u32, u32)) -> bool {
    let h = &l.sheets[i];
    let Some(x) = h.formula(f, c) else { return false };
    if shared_formula(h, f, c).is_some_and(|(y, _)| y == x) {
        return false;
    }
    let mut d = Deps::default();
    deps(l, i, (f, c), &x, 0, &mut d);
    d.ranges.iter().filter(|(j, ..)| *j == i).map(|(_, p, q)| bbox(p, q)).any(|r| above(f).any(|g| r.f0 <= g && g <= r.f1) && r.c0 <= c && c <= r.c1)
}
/// The formulas that row `f` of a list gets once `typed` is written. One waits for the cells of its
/// row that it reads, but not for those that the rows above leave empty too. What comes after an empty
/// row, or sums up those above, is not one more of the list: the mean of a class had a mark and a place.
fn formulas(l: &Workbook, i: usize, (f, typed): (u32, u32)) -> Vec<(u32, String, Option<u16>)> {
    let h = &l.sheets[i];
    let (a, b) = columns(h, f, typed);
    if f == 0 || !(a..=b).any(|c| full(h, f - 1, c)) || sums_up(l, i, (f, typed)) {
        return vec![];
    }
    let mut waiting: Vec<_> = (a..=b).filter(|c| !full(h, f, *c) && h.merged_at(f, *c).is_none() && h.arrays.covering(f, *c).is_none()).filter_map(|c| {
        let (x, rows) = shared_formula(h, f, c)?;
        let (look, own) = (shared_style(h, f, c), h.style(f, c));
        // One that somebody gave another format is for something else.
        if own != 0 && Some(own) != look {
            return None;
        }
        let v = reads(l, i, (f, c), &x, (a, b));
        let needed: Vec<u32> = v.iter().copied().filter(|k| rows.iter().all(|g| full(h, *g, *k))).collect();
        Some((c, x, look.filter(|_| own == 0), v, needed))
    }).collect();
    let mut new: Vec<u32> = vec![typed];
    let mut o = vec![];
    // The ones put now may be what others wait for.
    while let Some(k) = waiting.iter().position(|(.., v, needed)| v.iter().any(|c| new.contains(c)) && needed.iter().all(|c| new.contains(c) || full(h, f, *c))) {
        let (c, x, look, ..) = waiting.swap_remove(k);
        new.push(c);
        o.push((c, x, look));
    }
    o
}
/// The total of the column that ends just above `f`, a few empty cells below, with this row in it.
/// Excel does it when a number is typed and the total is of three cells or more. A mean beside a sum
/// counts the same rows as it, and so do the others that AutoSum writes. Those of the columns
/// whose formula is put here go with it: of two totals side by side, one would leave the row out.
fn total(h: &Sheet, f: u32, c: u32) -> Option<(u32, String)> {
    let g = (f + 1..=(f + 1 + GAP).min(MAX_ROWS - 1)).find(|g| full(h, *g, c))?;
    let x = h.formula(g, c).filter(|_| h.array(g, c).is_none())?;
    let Expr::F(name, v) = parse(&x)? else { return None };
    // Those of Subtotals, and of a list that is filtered.
    let (code, r) = match &v[..] {
        [Expr::R(r)] if ["SUM", "AVERAGE", "COUNT", "MAX", "MIN"].contains(&&*name) => (String::new(), r),
        [Expr::V(Value::Num(k)), Expr::R(r)] if name == "SUBTOTAL" && matches!(*k as u32 % 100, 1..=5 | 9) => (format!("{k},"), r),
        _ => return None,
    };
    let (a, b) = (r.a, r.b);
    if r.sheet.is_some() || (a.0, b.0) != (c, c) || b.3 || b.2 + 1 != f || a.2 + AGREE as u32 > f {
        return None;
    }
    let fixed = |x: bool| if x { "$" } else { "" };
    let n = crate::letters(c);
    Some((g, format!("{name}({code}{}{n}{}{}:{}{n}{})", fixed(a.1), fixed(a.3), a.2 + 1, fixed(b.1), f + 1)))
}

impl Editor {
    /// `write` puts in a cell the text that was typed in it. If it is the first thing in a cell
    /// below a list, the list goes on in that row. All of it is one step.
    pub fn write_in_list(&mut self, l: &mut Workbook, i: usize, (f, c): (u32, u32), text: &str, write: impl FnOnce(&mut Editor, &mut Workbook) -> R<()>) -> R<()> {
        let h = &l.sheets[i];
        let near = Range { f0: f.saturating_sub(1), c0: c.saturating_sub(1), f1: f + 1, c1: c + 1 };
        if text.is_empty() || f < AGREE as u32 || self.is_csv() || h.protected || full(h, f, c) || h.merged_at(f, c).is_some() || ruled(h, near) || ruled(h, Range { f0: f.saturating_sub(LAST), c0: c, f1: f, c1: c }) {
            return write(self, l);
        }
        let look = shared_style(h, f, c).filter(|_| h.style(f, c) == 0);
        self.joined(l, |s, l| {
            if let Some(look) = look {
                if let Some(style) = s.look_for(l, i, (f, c), look, text)? {
                    s.change(l, i, vec![(f, c, None, Some(style))], Range::single(f, c))?;
                }
            }
            write(s, l)?;
            let h = &l.sheets[i];
            // Something else may have been made of it: a table beside that took it in.
            if !full(h, f, c) || ruled(h, near) {
                return Ok(());
            }
            let mut v: Vec<_> = formulas(l, i, (f, c)).into_iter().map(|(c, x, look)| (f, c, Some(Self::formula_at(l, i, f, c, &x)), look)).collect();
            // The count of a subtotal just below is of texts too.
            let counted = h.formula(f + 1, c).is_some_and(|x| x.starts_with("SUBTOTAL(3,") || x.starts_with("SUBTOTAL(103,"));
            let number = counted || h.cell(f, c).is_some_and(|x| x.kind == Kind::Num && !x.formula);
            let grown: Vec<u32> = v.iter().map(|x| x.1).chain(number.then_some(c)).collect();
            v.extend(grown.into_iter().filter_map(|c| total(h, f, c).map(|(g, x)| (g, c, Some(Self::formula_at(l, i, g, c, &x)), None))));
            if let Some(focus) = crate::edit::bbox(v.iter().map(|x| (x.0, x.1))) {
                // What was typed stays even if the rest cannot be.
                let _ = s.joined(l, |s, l| {
                    s.change(l, i, v, focus)?;
                    s.heights(l, i, vec![f]);
                    Ok(())
                });
            }
            Ok(())
        })
    }
    /// The style of the list for a text typed below it. A date, a percentage or an amount typed as
    /// such is still one below plain numbers.
    fn look_for(&mut self, l: &mut Workbook, i: usize, at: (u32, u32), look: u16, text: &str) -> R<Option<u16>> {
        if text.starts_with('=') {
            return Ok(Some(look).filter(|s| !l.styles.format(*s).is_text()));
        }
        let list = l.styles.format(look);
        if list.is_general() || list.is_text() {
            return Ok(Some(look));
        }
        // As if there was no list.
        let Ok((_, Some(code))) = self.read_as(l, i, at, 0, text) else { return Ok(Some(look)) };
        if !crate::inherit::says_more(&Format::parse(&code), list) {
            return Ok(Some(look));
        }
        self.derive(l, look, &Restyle::Format(code.into())).map(Some)
    }
}

#[cfg(test)]
#[path = "lists_grow_tests.rs"]
mod tests;
