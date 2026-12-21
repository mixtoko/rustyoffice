//! Arrays where a function takes a single value: it is computed once for each. And the other
//! way round, a range where a formula of a single value uses it: the cell in its row or column.
use super::*;
use crate::arrays::{takes, Takes};

/// Functions that do not compute all their arguments.
pub(super) fn is_lazy(n: &str) -> bool {
    matches!(n, "IF" | "IFS" | "SWITCH" | "CHOOSE" | "IFERROR" | "IFNA" | "INDIRECT")
}
fn one(v: Value) -> Mat {
    Mat { f: 1, c: 1, v: vec![v] }
}
/// Rows and columns that hold all of them.
fn size(v: &[&Mat]) -> (usize, usize) {
    (v.iter().map(|m| m.f).max().unwrap_or(1), v.iter().map(|m| m.c).max().unwrap_or(1))
}

impl<'a> Ctx<'a> {
    /// Implicit intersection: of a range, the cell in the row or the column of the formula.
    pub(super) fn crossing(&self, h: &Sheet, r: Range) -> Value {
        let (f, c) = self.cell;
        let p = match (r.f0 == r.f1, r.c0 == r.c1) {
            (false, true) if (r.f0..=r.f1).contains(&f) => (f, r.c0),
            (true, false) if (r.c0..=r.c1).contains(&c) => (r.f0, c),
            (false, false) if r.contains(f, c) => (f, c),
            (true, true) => (r.f0, r.c0),
            _ => return Error(VALUE),
        };
        cell_value(self.workbook, h, p.0, p.1)
    }
    /// The operator `@`.
    pub(super) fn one_of(&self, e: &Expr) -> R {
        match self.range(e) {
            Some(r) => {
                let (h, r) = r?;
                Ok(self.crossing(h, r))
            }
            None => Ok(self.matrix(e)?.v.into_iter().next().unwrap_or(Empty)),
        }
    }
    /// Last row with data for a dynamic array that reads whole columns.
    pub(super) fn rows_with_data(&self, h: &Sheet, r: Range, own: Range) -> u32 {
        let every = || self.workbook.sheets.iter().map(|s| s.rows_in_use()).max().unwrap_or(0);
        let top = || {
            self.spend(h.arrays.len() as u64);
            let mut t: super::cache::Tops = [None; 2];
            h.arrays.touching(r, |a| {
                if t[0].is_none_or(|x| x.f1 < a.f1) {
                    t = [Some(a), t[0]];
                } else if t[1].is_none_or(|x| x.f1 < a.f1) {
                    t[1] = Some(a);
                }
                false
            });
            t
        };
        // Thousands of formulas may read whole columns: it is looked up once.
        let (rows, tops) = match self.cache {
            Some(c) if !h.arrays.is_empty() => (c.rows(every), c.tops(self.index_of(h), r, top)),
            Some(c) => (c.rows(every), [None; 2]),
            None => (every(), top()),
        };
        let own = std::ptr::eq(h, self.sheet).then_some(own);
        let arrays = tops.into_iter().flatten().find(|a| Some(*a) != own).map_or(0, |a| a.f1 + 1);
        rows.max(arrays).max(1) - 1
    }
    /// The arguments that have several values where the function takes a single one.
    fn several(&self, n: &str, a: &[Expr]) -> Vec<usize> {
        let Some((_, _, kind)) = crate::parse::signature(n) else { return vec![] };
        (0..a.len()).filter(|i| takes(n, kind, *i) == Takes::Single && self.returns_array(&a[*i])).collect()
    }
    /// Whether a function that is not in the list of array functions gives several values here.
    pub(super) fn call_returns_array(&self, e: &Expr, n: &str, a: &[Expr]) -> bool {
        let Some((_, _, kind)) = crate::parse::signature(n) else { return true };
        if n == "SINGLE" {
            return false;
        }
        if a.iter().enumerate().any(|(i, x)| takes(n, kind, i) == Takes::Single && self.returns_array(x)) {
            return true;
        }
        if !self.is_array.get() {
            return false;
        }
        let wide = |e: &Expr| matches!(self.range(e), Some(Ok((_, r))) if !r.is_single());
        match n {
            "ROW" | "COLUMN" => a.first().is_some_and(wide),
            "INDEX" | "OFFSET" | "INDIRECT" | "ANCHORARRAY" => wide(e),
            "XLOOKUP" => match (self.range(&a[1]), a.get(2).and_then(|x| self.range(x))) {
                (Some(Ok((_, x))), Some(Ok((_, y)))) => if x.c0 == x.c1 { y.c0 != y.c1 } else { y.f0 != y.f1 },
                (_, None) => a.get(2).is_some_and(|x| self.returns_array(x)),
                _ => false,
            },
            _ => false,
        }
    }
    /// The function once per element, when it is one that has to be computed so. `None`: the
    /// usual way will do.
    pub(super) fn lifted(&self, e: &Expr, n: &str, a: &[Expr]) -> Option<Result<Mat, u8>> {
        let depth = |f: &dyn Fn() -> Result<Mat, u8>| self.depth(f).unwrap_or(Err(VALUE));
        match n {
            "IF" if a.len() > 1 => return Some(depth(&|| self.if_elements(a))),
            "IFERROR" | "IFNA" if a.len() > 1 => {
                return Some(depth(&|| {
                    let x = self.matrix(&a[0]).unwrap_or_else(|x| one(Error(x)));
                    let bad = |v: &Value| v.is_error() && (n == "IFERROR" || *v == Error(ND));
                    if !x.v.iter().any(bad) {
                        return Ok(x);
                    }
                    let y = self.matrix(&a[1]).unwrap_or_else(|x| one(Error(x)));
                    self.broadcast(size(&[&x, &y]), |f, c| {
                        let v = x.value_at(f, c);
                        if bad(&v) { y.value_at(f, c) } else { v }
                    })
                }));
            }
            // A single condition: whole ranges can come out of the branch it takes.
            "CHOOSE" | "SWITCH" | "IFS" if self.several(n, a).iter().all(|i| is_branch(n, *i, a.len())) => return Some(depth(&|| self.branch(n, a))),
            "ROW" | "COLUMN" => {
                let r = match self.range(a.first()?)? {
                    Ok((_, r)) => r,
                    Err(e) => return Some(Err(e)),
                };
                let rows = n == "ROW";
                let (from, k) = if rows { (r.f0, r.f1 - r.f0 + 1) } else { (r.c0, r.c1 - r.c0 + 1) };
                if !self.spend(k as u64) || k as u64 > MAX {
                    self.doubt();
                    return Some(Err(VALUE));
                }
                let v: Vec<Value> = (0..k).map(|i| Num((from + i) as f64 + 1.)).collect();
                return Some(Ok(if rows { Mat { f: v.len(), c: 1, v } } else { Mat { f: 1, c: v.len(), v } }));
            }
            _ => {}
        }
        let (_, _, kind) = crate::parse::signature(n)?;
        // Those of single values are computed directly with their values.
        if is_array(n) || kind == 'e' && !is_lazy(n) || n == "SINGLE" || n == "INDEX" && !self.is_reference(a.first()?) {
            return None;
        }
        let many = self.several(n, a);
        if many.is_empty() {
            return if n == "XLOOKUP" && self.call_returns_array(e, n, a) { Some(depth(&|| self.lookup_line(a))) } else { None };
        }
        Some(depth(&|| {
            let m = many.iter().map(|i| self.matrix(&a[*i]).unwrap_or_else(|x| one(Error(x)))).collect::<Vec<_>>();
            let mut call = Expr::F(n.into(), a.to_vec());
            self.broadcast(size(&m.iter().collect::<Vec<_>>()), |f, c| {
                if let Expr::F(_, x) = &mut call {
                    for (i, m) in many.iter().zip(&m) {
                        x[*i] = Expr::V(m.value_at(f, c));
                    }
                }
                let v = self.eval(&call);
                if self.count.doubtful.get() { Error(VALUE) } else { v }
            })
        }))
    }
    fn broadcast(&self, (f, c): (usize, usize), mut g: impl FnMut(usize, usize) -> Value) -> Result<Mat, u8> {
        if f.saturating_mul(c) as u64 > MAX || !self.spend((f * c) as u64) {
            self.doubt();
            return Err(VALUE);
        }
        let mut v = Vec::with_capacity(f * c);
        for y in 0..f {
            for x in 0..c {
                v.push(g(y, x));
                if self.count.doubtful.get() {
                    return Err(VALUE);
                }
            }
        }
        Ok(Mat { f, c, v })
    }
    fn if_elements(&self, a: &[Expr]) -> Result<Mat, u8> {
        let test = self.matrix(&a[0])?;
        let truth = |v: &Value| match v {
            Error(e) => Err(*e),
            Txt(_) => Err(VALUE),
            v => Ok(v.as_bool()),
        };
        // A single condition only computes its branch, as in a cell.
        if test.v.len() == 1 {
            return match (truth(&test.v[0])?, a.get(2)) {
                (true, _) => self.matrix(&a[1]),
                (_, Some(e)) => self.matrix(e),
                _ => Ok(one(Log(false))),
            };
        }
        let of = |e: Option<&Expr>| e.map_or(one(Log(false)), |e| self.matrix(e).unwrap_or_else(|x| one(Error(x))));
        let any = |t: bool| test.v.iter().any(|v| truth(v) == Ok(t));
        // A branch nobody takes is not computed, but its size would count.
        let (x, y) = (if any(true) || !matches!(a[1], Expr::F(..)) { of(Some(&a[1])) } else { one(Empty) }, if any(false) || !matches!(a.get(2), Some(Expr::F(..))) { of(a.get(2)) } else { one(Empty) });
        self.broadcast(size(&[&test, &x, &y]), |f, c| match truth(&test.value_at(f, c)) {
            Err(e) => Error(e),
            Ok(true) => x.value_at(f, c),
            Ok(false) => y.value_at(f, c),
        })
    }
    /// CHOOSE, SWITCH and IFS with a single choice: the whole of what they choose.
    fn branch(&self, n: &str, a: &[Expr]) -> Result<Mat, u8> {
        let truth = |e: &Expr| match self.eval(e) {
            Error(e) => Err(e),
            Txt(_) => Err(VALUE),
            v => Ok(v.as_bool()),
        };
        match n {
            "CHOOSE" => {
                let i = self.number(&self.eval(&a[0]))?.trunc();
                if i < 1. || i >= a.len() as f64 {
                    return Err(VALUE);
                }
                self.matrix(&a[i as usize])
            }
            "IFS" => {
                for p in a.chunks(2) {
                    if p.len() == 2 && truth(&p[0])? {
                        return self.matrix(&p[1]);
                    }
                }
                Err(ND)
            }
            _ => {
                let x = self.eval(&a[0]);
                if let Error(e) = x {
                    return Err(e);
                }
                let mut i = 1;
                while i + 1 < a.len() {
                    if compare(&x, &self.eval(&a[i])) == Some(Ordering::Equal) {
                        return self.matrix(&a[i + 1]);
                    }
                    i += 2;
                }
                a.get(i).map_or(Err(ND), |e| self.matrix(e))
            }
        }
    }
    /// XLOOKUP that gives a whole row or column of the table.
    fn lookup_line(&self, a: &[Expr]) -> Result<Mat, u8> {
        // Its place comes from looking up the position in the searched range itself.
        let option = |i: usize, or: f64| a.get(i).cloned().unwrap_or(Expr::V(Num(or)));
        let place = || self.search("XMATCH", &[a[0].clone(), a[1].clone(), option(4, 0.), option(5, 1.)]);
        let table = self.matrix(&a[2])?;
        let vertical = match self.range(&a[1]) {
            Some(r) => {
                let r = r?.1;
                r.c0 == r.c1
            }
            None => self.matrix(&a[1])?.c == 1,
        };
        let i = match place() {
            Ok(v) => self.number(&v)? as usize - 1,
            Err(ND) if a.len() > 3 && !matches!(a[3], Expr::V(Empty)) => return self.matrix(&a[3]),
            Err(e) => return Err(e),
        };
        let t = if vertical { table } else { table.transposed() };
        if i >= t.f {
            return Err(VALUE);
        }
        let line = Mat { f: 1, c: t.c, v: t.row(i).to_vec() };
        Ok(if vertical { line } else { line.transposed() })
    }
    /// The result of a dynamic array: rows, columns and values. Nothing if it cannot be trusted.
    pub(crate) fn compute_spill(&self, e: &Expr) -> Option<(usize, usize, Vec<Value>)> {
        let m = if self.returns_array(e) { self.matrix(e).unwrap_or_else(|x| one(Error(x))) } else { one(self.eval(e)) };
        if self.count.endless.get() {
            return Some((1, 1, vec![Error(NUM)]));
        }
        if m.v.is_empty() {
            return Some((1, 1, vec![Error(CALC)]));
        }
        (!self.count.doubtful.get()).then_some((m.f, m.c, m.v))
    }
}
/// The argument is a result of the function, not something it decides with.
fn is_branch(n: &str, i: usize, len: usize) -> bool {
    match n {
        "CHOOSE" => i > 0,
        "IFS" => i % 2 == 1,
        _ => i > 0 && (i % 2 == 0 || i + 1 == len),
    }
}
