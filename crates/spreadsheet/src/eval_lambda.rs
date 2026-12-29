//! LAMBDA and the functions that take one: MAP, REDUCE, SCAN, BYROW, BYCOL and MAKEARRAY.
//!
//! In an expression, calling something that is not a function of the catalog has these shapes:
//! `_XLPM.F(…)` a name of LET or a parameter, `()(what, …)` a function just written and
//! `NAME(…)` a defined name whose formula is a LAMBDA.
use super::more::{Bound, CALC, MAX_MAT};
use super::*;
use std::rc::Rc;

/// What each call spends of the calculation's budget.
const CALL: u64 = 10;
/// Calls one inside another, and the stack they may use: the smallest one that calculates has
/// 2 MB (a thread; the build script gives more to the first one on Windows). It is enough for
/// some 300 levels.
const MAX_CALLS: u32 = 1000;
const MAX_STACK: usize = 1200 << 10;

/// A function with what it could see where it was written.
pub(crate) struct Closure<'a> {
    /// Names of the parameters, and whether they can be left out.
    params: Vec<(String, bool)>,
    body: Rc<Expr>,
    vars: Vec<(String, Bound<'a>)>,
    /// Cell its references are relative to.
    base: (u32, u32),
}

impl<'a> Ctx<'a> {
    /// A call to something that is not in the catalog, whether the workbook has names or not: what it is
    /// given is not computed, or a range in it would leave the formula without a result.
    pub(super) fn is_call(&self, n: &str) -> bool {
        n.starts_with("_XLPM.") || n == "()" || crate::parse::signature(n).is_none()
    }
    /// The value of an expression without forcing it into cells: a reference stays one, and a
    /// function too.
    pub(super) fn bound(&self, e: &Expr) -> Bound<'a> {
        let value = |r: Result<Mat, u8>| match r {
            Ok(m) => Bound::Mat(Rc::new(m)),
            Err(e) => Bound::Value(Error(e)),
        };
        match e {
            Expr::F(n, a) if n == "LAMBDA" => return self.closure(a).map_or_else(|e| Bound::Value(Error(e)), Bound::Fun),
            Expr::F(n, a) if n == "LET" => return self.with_variables(a, |c, e| Ok(c.bound(e))).unwrap_or_else(|e| Bound::Value(Error(e))),
            Expr::F(n, a) if self.is_call(n) => return self.depth(|| self.call_named(n, a)).unwrap_or(Bound::Value(Error(NUM))),
            Expr::Name(n) => {
                if let Some(v) = self.variable(n) {
                    return v;
                }
                if let Some(f) = self.function_named(n) {
                    return Bound::Fun(f);
                }
            }
            _ => {}
        }
        match self.range(e) {
            Some(Ok((h, r))) => Bound::Range(h, r),
            Some(Err(e)) => Bound::Value(Error(e)),
            None if self.returns_array(e) => value(self.matrix(e)),
            None => Bound::Value(self.eval(e)),
        }
    }
    /// As the cells of an array; a function has no value.
    pub(super) fn cells_of(&self, b: Bound<'a>) -> Result<Mat, u8> {
        let one = |v| Ok(Mat { f: 1, c: 1, v: vec![v] });
        match b {
            Bound::Value(Error(e)) => Err(e),
            Bound::Value(v) => one(v),
            Bound::Omitted => one(Empty),
            Bound::Mat(m) => Ok(Rc::unwrap_or_clone(m)),
            Bound::Range(h, r) => self.range_values(h, r),
            Bound::Fun(_) => Err(CALC),
        }
    }
    /// As a single value: that is what fits in a cell of the result of MAP and company.
    fn single(&self, b: Bound<'a>) -> Value {
        match b {
            Bound::Value(v) => v,
            Bound::Omitted => Empty,
            Bound::Mat(m) if m.v.len() == 1 => m.v[0].clone(),
            Bound::Range(h, r) if (r.f0, r.c0) == (r.f1, r.c1) => cell_value(self.workbook, h, r.f0, r.c0),
            _ => Error(CALC),
        }
    }
    fn closure(&self, a: &[Expr]) -> Result<Rc<Closure<'a>>, u8> {
        let (body, params) = a.split_last().ok_or(VALUE)?;
        let mut names = Vec::with_capacity(params.len());
        for p in params {
            let Expr::Name(n) = p else { return Err(VALUE) };
            let u = n.to_uppercase();
            let optional = u.strip_prefix("_XLOP.");
            names.push((optional.map_or_else(|| more::variable_name(n), String::from), optional.is_some()));
        }
        Ok(Rc::new(Closure { params: names, body: Rc::new(body.clone()), vars: self.vars.borrow().clone(), base: self.base }))
    }
    /// A function of the catalog by its name (`BYROW(A1:C3;SUMA)`), or a defined name that
    /// holds a LAMBDA.
    fn function_named(&self, n: &str) -> Option<Rc<Closure<'a>>> {
        let u = n.to_uppercase();
        if let Some(f) = u.strip_prefix("_XLETA.") {
            let (min, max, _) = crate::parse::signature(f).filter(|s| s.2 != 'x')?;
            // As many arguments as it is given, up to three.
            let params: Vec<(String, bool)> = (0..max.min(3)).map(|i| (format!("·{i}"), i >= min.max(1))).collect();
            let body = Expr::F(f.into(), params.iter().map(|p| Expr::Name(p.0.clone())).collect());
            return Some(Rc::new(Closure { params, body: Rc::new(body), vars: vec![], base: self.base }));
        }
        if self.workbook.names.is_empty() {
            return None;
        }
        if let Some(f) = self.functions.borrow().iter().find(|f| f.0 == u) {
            return f.1.clone();
        }
        let i = self.workbook.sheets.iter().position(|h| h.name == self.sheet.name).unwrap_or(0);
        let f = self.workbook.name(n, i).filter(|d| d.formula.contains("LAMBDA")).and_then(|d| crate::parse::compile(&d.formula)).and_then(|e| match e {
            Expr::F(n, a) if n == "LAMBDA" => {
                let mut c = self.closure(&a).ok()?;
                let c2 = Rc::get_mut(&mut c)?;
                // The references of a name do not move, and it sees nothing of who calls it.
                (c2.vars, c2.base) = (vec![], self.cell);
                Some(c)
            }
            _ => None,
        });
        self.functions.borrow_mut().push((u, f.clone()));
        f
    }
    /// The function an argument of MAP and company is.
    fn function_of(&self, e: &Expr) -> Result<Rc<Closure<'a>>, u8> {
        match self.bound(e) {
            Bound::Fun(f) => Ok(f),
            Bound::Value(Error(e)) => Err(e),
            _ => Err(VALUE),
        }
    }
    fn call_named(&self, n: &str, a: &[Expr]) -> Bound<'a> {
        let (f, a) = match n {
            "()" => match a.split_first() {
                Some((f, a)) => (self.function_of(f), a),
                None => return Bound::Value(Error(VALUE)),
            },
            _ => match self.variable(n).filter(|_| n.starts_with("_XLPM.")) {
                Some(Bound::Fun(f)) => (Ok(f), a),
                Some(_) => (Err(VALUE), a),
                None => match self.function_named(n) {
                    Some(f) => (Ok(f), a),
                    None => {
                        // Neither a function of ours nor of the workbook.
                        self.unknown_call(n);
                        (Err(NAME), a)
                    }
                },
            },
        };
        match f {
            Ok(f) => {
                let args = a.iter().map(|e| if matches!(e, Expr::V(Empty)) { Bound::Omitted } else { self.bound(e) }).collect();
                self.call(&f, args)
            }
            Err(e) => Bound::Value(Error(e)),
        }
    }
    fn call(&self, f: &Closure<'a>, mut args: Vec<Bound<'a>>) -> Bound<'a> {
        if !self.spend(CALL) {
            return Bound::Value(Error(NUM));
        }
        let missing = f.params.len().saturating_sub(args.len());
        if args.len() > f.params.len() || f.params[args.len()..].iter().any(|p| !p.1) {
            return Bound::Value(Error(VALUE));
        }
        args.extend((0..missing).map(|_| Bound::Omitted));
        let mut vars = Vec::with_capacity(f.vars.len() + args.len());
        vars.extend(f.vars.iter().cloned());
        vars.extend(f.params.iter().map(|p| p.0.clone()).zip(args));
        // A catalog function gets only the arguments there are.
        let shorter = match &*f.body {
            Expr::F(n, a) if missing > 0 && matches!(a.first(), Some(Expr::Name(x)) if x.starts_with('·')) => Some(Expr::F(n.clone(), a[..a.len() - missing].to_vec())),
            _ => None,
        };
        let body = shorter.as_ref().unwrap_or(&f.body);
        let here = &raw const missing as usize;
        let (calls, first) = self.count.calls.get();
        let first = if calls == 0 { here } else { first };
        if calls >= MAX_CALLS || here.abs_diff(first) > MAX_STACK {
            // Nothing that is around it can do anything with this.
            self.count.endless.set(true);
            self.doubt();
            return Bound::Value(Error(NUM));
        }
        let run = |c: &Ctx<'a>| {
            let before = (c.vars.replace(vars), c.is_array.replace(true));
            let depth = c.count.depth.replace(0);
            c.count.calls.set((calls + 1, first));
            let r = c.bound(body);
            c.count.calls.set((calls, first));
            c.count.depth.set(depth);
            c.vars.replace(before.0);
            c.is_array.set(before.1);
            r
        };
        if f.base == self.base {
            return run(self);
        }
        // Written for another cell (a defined name): its references are not relative to this one.
        let mut c = Ctx::new(self.workbook, self.sheet, self.cell, f.base);
        (c.pending_items, c.without_result, c.cache, c.lacking) = (self.pending_items, self.without_result, self.cache, self.lacking);
        c.functions.replace(self.functions.take());
        c.count.cells.set(self.count.cells.get());
        c.count.most.set(self.count.most.get());
        c.count.only_names.set(self.count.only_names.get());
        c.count.here.set(self.count.here.get());
        let r = run(&c);
        self.functions.replace(c.functions.take());
        self.count.cells.set(c.count.cells.get());
        if c.count.doubtful.get() {
            self.doubt();
        }
        self.count.endless.set(self.count.endless.get() || c.count.endless.get());
        if let Some(p) = c.count.is_missing.get() {
            self.count.is_missing.set(Some(p));
        }
        r
    }

    /// ISOMITTED: whether an optional parameter was left out.
    pub(super) fn is_omitted(&self, e: &Expr) -> Value {
        Log(matches!(e, Expr::Name(n) if matches!(self.variable(n), Some(Bound::Omitted))))
    }
    /// The functions of this module that return an array. `None`: not one of them.
    pub(super) fn lambda_array(&self, n: &str, a: &[Expr]) -> Option<Result<Mat, u8>> {
        let fits = |f: usize, c: usize| {
            if f.saturating_mul(c) > MAX_MAT || !self.spend((f * c) as u64) {
                self.doubt();
                return Err(NUM);
            }
            Ok(())
        };
        Some((|| match n {
            "MAP" => {
                let (f, arrays) = a.split_last().ok_or(VALUE)?;
                let f = self.function_of(f)?;
                let m = arrays.iter().map(|e| self.cells_of(self.bound(e))).collect::<Result<Vec<_>, _>>()?;
                let (rows, cols) = (m.iter().map(|m| m.f).max().ok_or(VALUE)?, m.iter().map(|m| m.c).max().unwrap_or(1));
                fits(rows, cols)?;
                let mut v = Vec::with_capacity(rows * cols);
                for y in 0..rows {
                    for x in 0..cols {
                        let args = m.iter().map(|m| Bound::Value(if y < m.f && x < m.c { m.v[y * m.c + x].clone() } else { Error(ND) })).collect();
                        v.push(self.single(self.call(&f, args)));
                    }
                }
                Ok(Mat { f: rows, c: cols, v })
            }
            "REDUCE" | "SCAN" => {
                let f = self.function_of(&a[2])?;
                let m = self.cells_of(self.bound(&a[1]))?;
                fits(m.f, m.c)?;
                // Without an initial value, it is the first one of the array.
                let first = matches!(a[0], Expr::V(Empty));
                let mut total = if first { Bound::Value(m.v[0].clone()) } else { self.bound(&a[0]) };
                let mut v = Vec::with_capacity(m.v.len());
                for (i, x) in m.v.iter().enumerate() {
                    if i > 0 || !first {
                        total = self.call(&f, vec![total, Bound::Value(x.clone())]);
                    }
                    if self.count.doubtful.get() {
                        return Err(NUM);
                    }
                    if n == "SCAN" {
                        v.push(self.single(total.clone()));
                    }
                }
                if n == "SCAN" { Ok(Mat { f: m.f, c: m.c, v }) } else { self.cells_of(total) }
            }
            "BYROW" | "BYCOL" => {
                let f = self.function_of(&a[1])?;
                let by_row = n == "BYROW";
                let source = self.bound(&a[0]);
                let v: Vec<Value> = match &source {
                    // Cells are passed as references, without copying them.
                    Bound::Range(h, r) => {
                        let mut r = *r;
                        if r.f1 - r.f0 == MAX_ROWS - 1 {
                            r.f1 = h.used.0.max(1) - 1;
                        }
                        let count = if by_row { r.f1 - r.f0 } else { r.c1 - r.c0 } + 1;
                        fits(count as usize, 1)?;
                        (0..count)
                            .map(|i| {
                                let line = if by_row { Range { f0: r.f0 + i, f1: r.f0 + i, ..r } } else { Range { c0: r.c0 + i, c1: r.c0 + i, ..r } };
                                self.single(self.call(&f, vec![Bound::Range(h, line)]))
                            })
                            .collect()
                    }
                    _ => {
                        let m = self.cells_of(source)?;
                        let t = if by_row { m } else { m.transposed() };
                        (0..t.f)
                            .map(|i| {
                                let line = Mat { f: 1, c: t.c, v: t.row(i).to_vec() };
                                let line = if by_row { line } else { line.transposed() };
                                self.single(self.call(&f, vec![Bound::Mat(Rc::new(line))]))
                            })
                            .collect()
                    }
                };
                Ok(if by_row { Mat { f: v.len(), c: 1, v } } else { Mat { f: 1, c: v.len(), v } })
            }
            "MAKEARRAY" => {
                let side = |i: usize| self.number(&self.eval(&a[i])).and_then(|x| if x >= 1. { Ok(x.min(1e7) as usize) } else { Err(VALUE) });
                let (rows, cols, f) = (side(0)?, side(1)?, self.function_of(&a[2])?);
                fits(rows, cols)?;
                let mut v = Vec::with_capacity(rows * cols);
                for i in 0..rows * cols {
                    let args = vec![Bound::Value(Num((i / cols + 1) as f64)), Bound::Value(Num((i % cols + 1) as f64))];
                    v.push(self.single(self.call(&f, args)));
                    if self.count.doubtful.get() {
                        return Err(NUM);
                    }
                }
                Ok(Mat { f: rows, c: cols, v })
            }
            _ => Err(u8::MAX),
        })())
        .filter(|r| !matches!(r, Err(u8::MAX)))
    }
    /// A call where a single value goes.
    pub(super) fn call_value(&self, n: &str, a: &[Expr]) -> R {
        match self.call_named(n, a) {
            Bound::Fun(_) => Err(CALC),
            b => {
                let m = self.cells_of(b)?;
                if m.v.len() != 1 {
                    self.doubt();
                    return Err(SPILL);
                }
                Ok(m.v[0].clone())
            }
        }
    }
}
