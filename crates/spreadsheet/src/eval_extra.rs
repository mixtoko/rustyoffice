//! More functions: dynamic arrays, LET, statistics, distributions, finance, databases
//! and information. The math follows LibreOffice when Excel and it disagree.
use super::*;
use std::collections::HashMap;
use std::f64::consts::PI;

pub const SPILL: u8 = 7;
pub const CALC: u8 = 8;
/// Most cells in a computed array.
pub(super) const MAX_MAT: usize = 2_000_000;

/// The value of a LET name.
#[derive(Clone)]
pub(crate) enum Bound<'a> {
    Range(&'a Sheet, Range),
    Value(Value),
    Mat(std::rc::Rc<Mat>),
    Fun(std::rc::Rc<super::lambda::Closure<'a>>),
    /// An optional parameter that was not given.
    Omitted,
}

/// Functions whose result is an array.
pub(crate) fn is_array(n: &str) -> bool {
    matches!(
        n,
        "FILTER" | "SORT" | "SORTBY" | "UNIQUE" | "SEQUENCE" | "RANDARRAY" | "TRANSPOSE" | "VSTACK" | "HSTACK" | "TOCOL" | "TOROW" | "TAKE" | "DROP" | "CHOOSECOLS" | "CHOOSEROWS" | "FREQUENCY" | "MODE.MULT" | "TREND" | "TEXTSPLIT"
            | "LINEST" | "LOGEST" | "GROWTH" | "MMULT" | "MINVERSE" | "MUNIT" | "FOURIER" | "EXPAND" | "WRAPROWS" | "WRAPCOLS" | "TRIMRANGE" | "REGEXEXTRACT" | "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY"
    ) || n.starts_with("FORECAST.ETS")
}

/// The rest of the functions that need their arguments without evaluating.
fn is_ranged(n: &str) -> bool {
    matches!(
        n,
        "Z.TEST" | "ZTEST" | "T.TEST" | "TTEST" | "F.TEST" | "FTEST" | "CHISQ.TEST" | "CHITEST" | "PROB" | "SKEW.P" | "MDETERM" | "SERIESSUM" | "PERCENTOF" | "RAWSUBTRACT" | "ARRAYTOTEXT" | "ERRORTYPE" | "IMSUM" | "IMPRODUCT"
    )
}
/// Array functions from before arrays spilled: in one cell they give their first value.
pub(crate) fn is_legacy(n: &str) -> bool {
    matches!(n, "FREQUENCY" | "MODE.MULT" | "TREND" | "GROWTH" | "LINEST" | "LOGEST" | "MMULT" | "MINVERSE" | "MUNIT" | "FOURIER") || n.starts_with("FORECAST.ETS")
}

/// LET names are saved with `_xlpm.` in front.
pub(crate) fn variable_name(n: &str) -> String {
    let u = n.to_uppercase();
    u.strip_prefix("_XLPM.").map(String::from).unwrap_or(u)
}

impl Mat {
    pub(super) fn row(&self, i: usize) -> &[Value] {
        &self.v[i * self.c..(i + 1) * self.c]
    }
    pub(super) fn transposed(&self) -> Mat {
        let mut v = Vec::with_capacity(self.v.len());
        for x in 0..self.c {
            for y in 0..self.f {
                v.push(self.v[y * self.c + x].clone());
            }
        }
        Mat { f: self.c, c: self.f, v }
    }
    fn from_rows(rows: Vec<Vec<Value>>, c: usize) -> Mat {
        Mat { f: rows.len(), c, v: rows.into_iter().flatten().collect() }
    }
}

/// Key to know whether two values are equal: texts case-insensitive.
fn key(v: &Value, s: &mut String) {
    use std::fmt::Write;
    let _ = match v {
        Num(n) => write!(s, "n{}|", if *n == 0. { 0. } else { *n }),
        Txt(t) => write!(s, "t{}|", t.to_lowercase()),
        Log(b) => write!(s, "l{b}|"),
        Empty => write!(s, "v|"),
        Error(e) => write!(s, "e{e}|"),
    };
}

/// Order of ORDENAR: numbers, texts, logicals, errors and, at the end, empty ones.
fn value_order(a: &Value, b: &Value) -> Ordering {
    let k = |v: &Value| match v {
        Num(_) => 0,
        Txt(_) => 1,
        Log(_) => 2,
        Error(_) => 3,
        Empty => 4,
    };
    match (a, b) {
        (Error(x), Error(y)) => x.cmp(y),
        _ if k(a) == k(b) => compare(a, b).unwrap_or(Ordering::Equal),
        _ => k(a).cmp(&k(b)),
    }
}

/// More terms than these are not added one by one.
const MANY_TERMS: f64 = 1000.;

/// Which days are worked.
pub(crate) struct Working {
    /// From Monday to Sunday, those that are not.
    pub rest: [bool; 7],
    pub holidays: std::collections::HashSet<i64>,
    pub f1904: bool,
}
impl Working {
    fn in_week(&self, d: i64) -> bool {
        !self.rest[(date(d, self.f1904).3 + 6) % 7]
    }
    fn is(&self, d: i64) -> bool {
        self.in_week(d) && !self.holidays.contains(&d)
    }
    fn a_week(&self) -> i64 {
        self.rest.iter().filter(|x| !**x).count() as i64
    }
    /// Holidays from one day to another that would have been worked.
    fn lost(&self, x: i64, y: i64) -> i64 {
        self.holidays.iter().filter(|d| (x..=y).contains(*d) && self.in_week(**d)).count() as i64
    }
    /// How many there are from `x` to `y`, both included.
    pub fn count(&self, x: i64, y: i64) -> i64 {
        let weeks = (y - x + 1) / 7;
        weeks * self.a_week() - self.lost(x, x + weeks * 7 - 1) + (x + weeks * 7..=y).filter(|d| self.is(*d)).count() as i64
    }
    /// The day that is `n` of them later, or earlier.
    pub fn after(&self, begin: i64, n: f64) -> Option<i64> {
        let days = 0..2_958_466;
        // More than the days that there are, or none in a week.
        if n.abs() > days.end as f64 || n != 0. && self.a_week() == 0 {
            return None;
        }
        let (mut d, mut left, way) = (begin, n.abs() as i64, n.signum() as i64);
        while left > 0 {
            // Whole weeks at once, always leaving one day for the end.
            let weeks = (left - 1) / self.a_week();
            if weeks > 0 {
                let to = d + way * weeks * 7;
                left -= weeks * self.a_week() - self.lost((d + 1).min(to), (d - 1).max(to));
                d = to;
            } else {
                d += way;
                left -= self.is(d) as i64;
            }
            if !days.contains(&d) {
                return None;
            }
        }
        Some(d)
    }
}

impl<'a> Ctx<'a> {
    pub(super) fn variable(&self, n: &str) -> Option<Bound<'a>> {
        let v = self.vars.borrow();
        if v.is_empty() {
            return None;
        }
        let n = variable_name(n);
        v.iter().rev().find(|x| x.0 == n).map(|x| x.1.clone())
    }
    /// It has to be computed as an array: an array function or an operation with arrays.
    pub(super) fn returns_array(&self, e: &Expr) -> bool {
        match e {
            Expr::Matrix(_) => true,
            Expr::R(r) => self.is_array.get() && r.a != r.b,
            Expr::Name(n) => match self.variable(n) {
                Some(Bound::Mat(m)) => m.v.len() > 1,
                Some(Bound::Range(_, r)) => self.is_array.get() && (r.f0, r.c0) != (r.f1, r.c1),
                _ => false,
            },
            Expr::Neg(a) | Expr::Pct(a) => self.returns_array(a),
            Expr::Bin(_, a, b) => self.returns_array(a) || self.returns_array(b),
            Expr::F(n, a) if is_array(n) => true,
            Expr::F(n, a) if n == "LET" => a.iter().skip(1).step_by(2).any(|x| self.returns_array(x)) || a.last().is_some_and(|x| self.returns_array(x)),
            Expr::F(n, a) if n == "INDEX" && a.first().is_some_and(|x| !self.is_reference(x)) => a.len() == 2 && matches!(a[1], Expr::V(Num(z)) if z == 0.) || a.len() > 2,
            Expr::F(n, a) => self.call_returns_array(e, n, a),
            _ => false,
        }
    }
    /// It can be treated as a reference to cells.
    pub(super) fn is_reference(&self, e: &Expr) -> bool {
        match e {
            Expr::R(_) => true,
            Expr::F(n, _) if n == "," => true,
            Expr::Name(n) => match self.variable(n) {
                Some(Bound::Value(_) | Bound::Mat(_) | Bound::Fun(_) | Bound::Omitted) => false,
                Some(_) => true,
                // A list of values with a name, or something that is computed.
                None => n.contains('[') || self.range(e).is_some() || !self.workbook.defined(n),
            },
            e => da_ref(e),
        }
    }
    /// LET: gives the names their values and computes the last argument.
    pub(super) fn with_variables<T>(&self, a: &[Expr], body: impl FnOnce(&Self, &Expr) -> Result<T, u8>) -> Result<T, u8> {
        if a.len() < 3 || a.len().is_multiple_of(2) {
            return Err(VALUE);
        }
        let base = self.vars.borrow().len();
        let r = (|| {
            for p in a[..a.len() - 1].chunks(2) {
                let Expr::Name(n) = &p[0] else { return Err(VALUE) };
                let l = self.bound(&p[1]);
                if self.vars.borrow().len() > 1000 {
                    return Err(VALUE);
                }
                self.vars.borrow_mut().push((variable_name(n), l));
            }
            body(self, &a[a.len() - 1])
        })();
        self.vars.borrow_mut().truncate(base);
        r
    }
    /// INDICE over a computed array, not over cells.
    pub(super) fn array_index(&self, a: &[Expr]) -> Result<Mat, u8> {
        let m = self.matrix(&a[0])?;
        let num = |i: usize| a.get(i).map_or(Ok(0.), |e| self.number(&self.eval(e)).map(f64::trunc));
        let (mut f, mut c) = (num(1)?, num(2)?);
        if m.f == 1 && a.len() == 2 {
            (f, c) = (0., f);
            if m.c == 1 {
                (f, c) = (c, 0.);
            }
        }
        if f < 0. || c < 0. || f > m.f as f64 || c > m.c as f64 || a.len() > 3 && num(3)? != 1. {
            return Err(REF);
        }
        let (f, c) = (f as usize, c as usize);
        Ok(match (f, c) {
            (0, 0) => m,
            (0, c) => Mat { f: m.f, c: 1, v: (0..m.f).map(|y| m.v[y * m.c + c - 1].clone()).collect() },
            (f, 0) => Mat { f: 1, c: m.c, v: m.row(f - 1).to_vec() },
            (f, c) => Mat { f: 1, c: 1, v: vec![m.v[(f - 1) * m.c + c - 1].clone()] },
        })
    }
    /// Numbers of the arguments counting texts as 0 and logicals as 0 or 1 (PROMEDIOA and family).
    fn nums_a(&self, a: &[Expr]) -> Result<Vec<f64>, u8> {
        let mut r = vec![];
        for (x, direct) in self.values(a) {
            match x {
                Error(e) => return Err(e),
                Num(n) => r.push(n),
                Log(b) => r.push(b as u8 as f64),
                Empty => {}
                Txt(_) if direct => r.push(self.number(&x)?),
                Txt(_) => r.push(0.),
            }
        }
        Ok(r)
    }
    /// Pairs of numbers from two arrays of the same size.
    pub(super) fn even_pages(&self, a: &Expr, b: &Expr) -> Result<Vec<(f64, f64)>, u8> {
        let (p, q) = (self.unfailed(a)?, self.unfailed(b)?);
        if p.v.len() != q.v.len() {
            return Err(ND);
        }
        let mut v = vec![];
        for para in p.v.iter().zip(&q.v) {
            match para {
                (Error(e), _) | (_, Error(e)) => return Err(*e),
                (Num(x), Num(y)) => v.push((*x, *y)),
                _ => {}
            }
        }
        Ok(v)
    }

    /// Functions with ranges that are not in `special`. `Err(u8::MAX)`: not handled here.
    pub(super) fn extra_special(&self, n: &str, a: &[Expr]) -> R {
        let v = |i: usize| a.get(i).map_or(Empty, |e| self.eval(e));
        let num = |i: usize| self.number(&v(i));
        let opt = |i: usize, d: f64| match a.get(i) {
            None | Some(Expr::V(Empty)) => Ok(d),
            Some(e) => self.number(&self.eval(e)),
        };
        if is_array(n) {
            let m = self.extra_array(n, a)?;
            if m.v.len() == 1 || is_legacy(n) {
                return Ok(m.v[0].clone());
            }
            // Several cells: it needs to spill.
            self.doubt();
            return Err(SPILL);
        }
        Ok(match n {
            "SINGLE" => self.one_of(&a[0])?,
            "LET" => {
                let m = self.with_variables(a, |c, e| if c.returns_array(e) { c.matrix(e) } else { Ok(Mat { f: 1, c: 1, v: vec![c.eval(e)] }) })?;
                if m.v.len() != 1 {
                    self.doubt();
                    return Err(SPILL);
                }
                m.v[0].clone()
            }
            "AVERAGEA" | "MAXA" | "MINA" | "STDEVA" | "STDEVPA" | "VARA" | "VARPA" => {
                let x = self.nums_a(a)?;
                let base = match n {
                    "AVERAGEA" => "AVERAGE",
                    "MAXA" => "MAX",
                    "MINA" => "MIN",
                    "STDEVA" => "STDEV",
                    "STDEVPA" => "STDEVP",
                    "VARA" => "VAR",
                    _ => "VARP",
                };
                return self.aggregate(base, &x);
            }
            "PERCENTILE.EXC" | "QUARTILE.EXC" => {
                let mut x = self.nums(&a[..1])?;
                let k = num(1)?;
                let p = if n.starts_with('Q') {
                    let q = k.trunc();
                    if q <= 0. || q >= 4. {
                        return Err(NUM);
                    }
                    q / 4.
                } else {
                    k
                };
                x.sort_by(f64::total_cmp);
                return percentile_exc(&x, p).map(Num);
            }
            "PERCENTRANK" | "PERCENTRANK.INC" | "PERCENTRANK.EXC" => {
                let x = self.listed_numbers(&a[..1])?;
                let (val, next) = (num(1)?, opt(2, 3.)?.trunc());
                if next < 1. {
                    return Err(NUM);
                }
                let x = x.sorted();
                if x.is_empty() || val < x[0] || val > x[x.len() - 1] {
                    return Err(ND);
                }
                let r = percent_rank(x, val, n != "PERCENTRANK.EXC");
                let k = 10f64.powi(next.min(15.) as i32);
                Num((r * k * (1. + 4. * f64::EPSILON)).floor() / k)
            }
            "RANK.AVG" => {
                let (x, l) = (num(0)?, self.listed_numbers(&a[1..2])?);
                let asc = a.len() > 2 && num(2)? != 0.;
                let [below, equal, above] = l.around(x);
                if equal == 0 {
                    return Err(ND);
                }
                Num(if asc { below } else { above } as f64 + (equal as f64 + 1.) / 2.)
            }
            "TRIMMEAN" => {
                let mut x = self.nums(&a[..1])?;
                let p = num(1)?;
                if !(0. ..1.).contains(&p) || x.is_empty() {
                    return Err(NUM);
                }
                x.sort_by(f64::total_cmp);
                let mut k = (p * x.len() as f64 * (1. + 4. * f64::EPSILON)).floor() as usize;
                k -= k % 2;
                k /= 2;
                let r = &x[k..x.len() - k];
                Num(sum(r) / r.len() as f64)
            }
            "AVEDEV" | "DEVSQ" | "GEOMEAN" | "HARMEAN" | "KURT" | "SKEW" => {
                let x = self.nums(a)?;
                let k = x.len() as f64;
                if x.is_empty() {
                    // With fewer numbers than they need, none included.
                    return Err(if matches!(n, "KURT" | "SKEW") { DIV0 } else { NUM });
                }
                let m = sum(&x) / k;
                let s2 = || x.iter().map(|y| (y - m) * (y - m)).sum::<f64>();
                let r = match n {
                    "AVEDEV" => x.iter().map(|y| (y - m).abs()).sum::<f64>() / k,
                    "DEVSQ" => s2(),
                    "GEOMEAN" | "HARMEAN" if x.iter().any(|y| *y <= 0.) => return Err(NUM),
                    "GEOMEAN" => (x.iter().map(|y| y.ln()).sum::<f64>() / k).exp(),
                    "HARMEAN" => k / x.iter().map(|y| 1. / y).sum::<f64>(),
                    _ => {
                        let minimum = if n == "KURT" { 4. } else { 3. };
                        if k < minimum {
                            return Err(DIV0);
                        }
                        let s = (s2() / (k - 1.)).sqrt();
                        if s == 0. {
                            return Err(DIV0);
                        }
                        if n == "SKEW" {
                            x.iter().map(|y| ((y - m) / s).powi(3)).sum::<f64>() * k / ((k - 1.) * (k - 2.))
                        } else {
                            let c = x.iter().map(|y| ((y - m) / s).powi(4)).sum::<f64>();
                            c * k * (k + 1.) / ((k - 1.) * (k - 2.) * (k - 3.)) - 3. * (k - 1.) * (k - 1.) / ((k - 2.) * (k - 3.))
                        }
                    }
                };
                if !r.is_finite() {
                    return Err(NUM);
                }
                Num(r)
            }
            "MULTINOMIAL" => {
                let x = self.strict_nums(a)?;
                if x.iter().any(|y| *y < 0. || *y > 1e6) {
                    return Err(NUM);
                }
                let (mut total, mut r) = (0., 1f64);
                for y in x {
                    for j in 1..=y.trunc() as u64 {
                        total += 1.;
                        r = r * total / j as f64;
                    }
                }
                if !r.is_finite() {
                    return Err(NUM);
                }
                Num(if r < 9e15 { r.round() } else { r })
            }
            "PEARSON" => return self.special("CORREL", a).unwrap_or(Err(VALUE)),
            "FORECAST.LINEAR" => return self.special("FORECAST", a).unwrap_or(Err(VALUE)),
            "RSQ" => match self.special("CORREL", a).unwrap_or(Err(VALUE))? {
                Num(r) => Num(r * r),
                x => x,
            },
            "STEYX" | "COVAR" | "COVARIANCE.P" | "COVARIANCE.S" => {
                let v = self.even_pages(&a[0], &a[1])?;
                let k = v.len() as f64;
                let minimum = match n {
                    "STEYX" => 3.,
                    "COVARIANCE.S" => 2.,
                    _ => 1.,
                };
                if k < minimum {
                    return Err(DIV0);
                }
                let (mp, mq) = (v.iter().map(|p| p.0).sum::<f64>() / k, v.iter().map(|p| p.1).sum::<f64>() / k);
                let s = |f: &dyn Fn(&(f64, f64)) -> f64| v.iter().map(f).sum::<f64>();
                let pq = s(&|p| (p.0 - mp) * (p.1 - mq));
                Num(match n {
                    "COVAR" | "COVARIANCE.P" => pq / k,
                    "COVARIANCE.S" => pq / (k - 1.),
                    _ => {
                        let (qq, pp) = (s(&|p| (p.1 - mq).powi(2)), s(&|p| (p.0 - mp).powi(2)));
                        if qq == 0. {
                            return Err(DIV0);
                        }
                        ((pp - pq * pq / qq) / (k - 2.)).max(0.).sqrt()
                    }
                })
            }
            "SUMX2MY2" | "SUMX2PY2" | "SUMXMY2" => {
                let v = self.even_pages(&a[0], &a[1])?;
                Num(sum(&v.iter().map(|(x, y)| match n {
                    "SUMX2MY2" => x * x - y * y,
                    "SUMX2PY2" => x * x + y * y,
                    _ => (x - y) * (x - y),
                }).collect::<Vec<_>>()))
            }
            "AGGREGATE" => return self.aggregated(a),
            "NETWORKDAYS.INTL" | "WORKDAY.INTL" => return self.workdays(n, a),
            "MIRR" => {
                let x = self.nums(&a[..1])?;
                let (end, reinvest) = (num(1)?, num(2)?);
                let k = x.len();
                if k < 2 || end == -1. || reinvest == -1. {
                    return Err(DIV0);
                }
                let pos: f64 = x.iter().enumerate().filter(|p| *p.1 > 0.).map(|(i, y)| y * (1. + reinvest).powi((k - 1 - i) as i32)).sum();
                let neg: f64 = x.iter().enumerate().filter(|p| *p.1 < 0.).map(|(i, y)| y / (1. + end).powi(i as i32)).sum();
                if pos == 0. || neg == 0. {
                    return Err(DIV0);
                }
                let r = (pos / -neg).powf(1. / (k - 1) as f64) - 1.;
                if !r.is_finite() {
                    return Err(NUM);
                }
                Num(r)
            }
            "XNPV" | "XIRR" => {
                let (i, j) = if n == "XNPV" { (1, 2) } else { (0, 1) };
                let x = self.nums(&a[i..i + 1])?;
                let d: Vec<f64> = self.nums(&a[j..j + 1])?.into_iter().map(f64::trunc).collect();
                if x.len() != d.len() || x.is_empty() || d.iter().any(|y| *y < d[0]) {
                    return Err(NUM);
                }
                let f = |r: f64| x.iter().zip(&d).map(|(v, t)| v / (1. + r).powf((t - d[0]) / 365.)).sum::<f64>();
                if n == "XNPV" {
                    let r = num(0)?;
                    if r <= -1. {
                        return Err(NUM);
                    }
                    let y = f(r);
                    if !y.is_finite() {
                        return Err(NUM);
                    }
                    Num(y)
                } else {
                    if !x.iter().any(|y| *y > 0.) || !x.iter().any(|y| *y < 0.) {
                        return Err(NUM);
                    }
                    Num(root(&f, opt(2, 0.1)?)?)
                }
            }
            "FVSCHEDULE" => {
                let p = num(0)?;
                Num(self.nums(&a[1..2])?.iter().fold(p, |s, r| s * (1. + r)))
            }
            "DSUM" | "DCOUNT" | "DCOUNTA" | "DAVERAGE" | "DMAX" | "DMIN" | "DGET" | "DPRODUCT" | "DSTDEV" | "DSTDEVP" | "DVAR" | "DVARP" => return self.database(n, a),
            "ISREF" => Log(matches!(self.range(&a[0]), Some(Ok(_)))),
            "TYPE" => {
                if self.returns_array(&a[0]) || matches!(self.range(&a[0]), Some(Ok((_, r))) if (r.f0, r.c0) != (r.f1, r.c1)) {
                    return Ok(Num(64.));
                }
                Num(match v(0) {
                    Num(_) | Empty => 1.,
                    Txt(_) => 2.,
                    Log(_) => 4.,
                    Error(_) => 16.,
                })
            }
            "CELL" => {
                let what = match v(0) {
                    Error(e) => return Err(e),
                    x => crate::catalog::strip_accents(&x.txt()),
                };
                let Some(r) = a.get(1).and_then(|e| self.range(e)) else {
                    // Without a reference, the last changed cell: unknown.
                    self.doubt();
                    return Err(VALUE);
                };
                let (h, r) = r?;
                let another = !std::ptr::eq(h, self.sheet);
                match what.as_str() {
                    "ROW" | "FILA" => Num(r.f0 as f64 + 1.),
                    "COL" | "COLUMNA" => Num(r.c0 as f64 + 1.),
                    "ADDRESS" | "DIRECCION" if !another => Txt(format!("${}${}", crate::letters(r.c0), r.f0 + 1)),
                    "CONTENTS" | "CONTENIDO" => match cell_value(self.workbook, h, r.f0, r.c0) {
                        Empty => Num(0.),
                        x => x,
                    },
                    "TYPE" | "TIPO" => Txt(match cell_value(self.workbook, h, r.f0, r.c0) {
                        Empty => "b",
                        Txt(_) => "l",
                        _ => "v",
                    }
                    .into()),
                    _ => {
                        self.doubt();
                        return Err(VALUE);
                    }
                }
            }
            "SHEET" | "SHEETS" => {
                let i = |h: &Sheet| self.workbook.sheets.iter().position(|x| std::ptr::eq(&**x, h)).map_or(1., |i| i as f64 + 1.);
                match a.first() {
                    None if n == "SHEETS" => Num(self.workbook.sheets.len() as f64),
                    None => Num(i(self.sheet)),
                    Some(_) if n == "SHEETS" => match self.range(&a[0]) {
                        Some(r) => Num(r.map(|_| 1.)?),
                        None => return Err(VALUE),
                    },
                    Some(e) => match self.range(e) {
                        Some(r) => Num(i(r?.0)),
                        None => match self.eval(e) {
                            Error(x) => return Err(x),
                            Txt(t) => Num(self.workbook.sheet_index(&t).ok_or(ND)? as f64 + 1.),
                            _ => return Err(VALUE),
                        },
                    },
                }
            }
            "FORMULATEXT" => {
                let (h, r) = self.ranged(&a[0])?;
                match h.formula(r.f0, r.c0) {
                    Some(t) if h.cell(r.f0, r.c0).is_some_and(|c| c.formula) => self.text(format!("={}", self.workbook.books.local(&t))),
                    _ => return Err(ND),
                }
            }
            "AREAS" if matches!(&a[0], Expr::F(n, _) if n == ",") => {
                let Expr::F(_, l) = &a[0] else { return Err(VALUE) };
                for e in l {
                    self.ranged(e)?;
                }
                Num(l.len() as f64)
            }
            "," => {
                self.doubt();
                return Err(VALUE);
            }
            "AREAS" => match self.range(&a[0]) {
                Some(r) => Num(r.map(|_| 1.)?),
                None => return Err(VALUE),
            },
            "LAMBDA" => return Err(CALC),
            "ISOMITTED" => self.is_omitted(&a[0]),
            "GETPIVOTDATA" => return self.pivot_data(a),
            _ if self.is_call(n) => return self.call_value(n, a),
            _ if is_ranged(n) => {
                return match n {
                    "IMSUM" | "IMPRODUCT" => self.complex_total(n, a),
                    "ERRORTYPE" => self.error_number(a),
                    _ => self.stats_ranges(n, a).or_else(|| self.matrix_total(n, a)).unwrap_or(Err(NAME)),
                }
            }
            _ => return Err(u8::MAX),
        })
    }

    /// AGREGAR: like SUBTOTALES, choosing what to skip.
    fn aggregated(&self, a: &[Expr]) -> R {
        let k = self.number(&self.eval(&a[0]))?.trunc() as i64;
        let op = match &a[1] {
            Expr::V(Empty) => 0,
            e => self.number(&self.eval(e))?.trunc() as i64,
        };
        if !(1..=19).contains(&k) || !(0..=7).contains(&op) {
            return Err(VALUE);
        }
        let (hidden_items, errors, nested) = (matches!(op, 1 | 3 | 5 | 7), matches!(op, 2 | 3 | 6 | 7), op <= 3);
        if k >= 14 && a.len() != 4 {
            return Err(VALUE);
        }
        let refs = if k >= 14 { &a[2..3] } else { &a[2..] };
        let (mut v, mut filled) = (vec![], 0usize);
        for e in refs {
            match self.range(e) {
                Some(r) => {
                    let (h, g) = r?;
                    for (y, c) in h.in_range(g) {
                        if !self.spend(1) {
                            return Err(VALUE);
                        }
                        if hidden_items && h.height.size(y) == 0. {
                            continue;
                        }
                        if nested && c.formula && h.formula(y, c.col as u32).is_some_and(|t| {
                            let t = t.to_ascii_uppercase();
                            t.contains("SUBTOTAL(") || t.contains("AGGREGATE(")
                        }) {
                            continue;
                        }
                        match value(self.workbook, h, c) {
                            Num(x) => {
                                v.push(x);
                                filled += 1;
                            }
                            Error(_) if errors || k == 2 => {}
                            Error(e) if k != 3 => return Err(e),
                            Empty => {}
                            _ => filled += 1,
                        }
                    }
                }
                None => {
                    for x in self.matrix(e)?.v {
                        match x {
                            Num(y) => {
                                v.push(y);
                                filled += 1;
                            }
                            Error(_) if errors => {}
                            Error(e) => return Err(e),
                            Empty => {}
                            _ => filled += 1,
                        }
                    }
                }
            }
        }
        const F: [&str; 13] = ["AVERAGE", "COUNT", "COUNTA", "MAX", "MIN", "PRODUCT", "STDEV.S", "STDEV.P", "SUM", "VAR.S", "VAR.P", "MEDIAN", "MODE"];
        if k == 3 {
            return Ok(Num(filled as f64));
        }
        if k <= 13 {
            return self.aggregate(F[k as usize - 1], &v);
        }
        let p = self.number(&self.eval(&a[3]))?;
        v.sort_by(f64::total_cmp);
        if v.is_empty() {
            return Err(NUM);
        }
        match k {
            14 | 15 => {
                let p = p.ceil();
                if p < 1. || p > v.len() as f64 {
                    return Err(NUM);
                }
                Ok(Num(if k == 15 { v[p as usize - 1] } else { v[v.len() - p as usize] }))
            }
            16 | 17 => {
                let p = if k == 17 { p.trunc() / 4. } else { p };
                if !(0. ..=1.).contains(&p) {
                    return Err(NUM);
                }
                Ok(Num(percentile(&v, p)))
            }
            _ => {
                let p = if k == 19 {
                    if p.trunc() <= 0. || p.trunc() >= 4. {
                        return Err(NUM);
                    }
                    p.trunc() / 4.
                } else {
                    p
                };
                percentile_exc(&v, p).map(Num)
            }
        }
    }

    /// DIAS.LAB.INTL and DIA.LAB.INTL.
    fn workdays(&self, n: &str, a: &[Expr]) -> R {
        let num = |i: usize| self.number(&self.eval(&a[i]));
        // From Monday to Sunday, which days are not worked.
        let mut end = [false, false, false, false, false, true, true];
        match a.get(2).filter(|e| !matches!(e, Expr::V(Empty))).map(|e| self.eval(e)) {
            None => {}
            Some(Error(e)) => return Err(e),
            Some(Txt(t)) => {
                if t.len() != 7 || !t.bytes().all(|b| b == b'0' || b == b'1') || (t == "1111111" && n == "WORKDAY.INTL") {
                    return Err(VALUE);
                }
                for (i, b) in t.bytes().enumerate() {
                    end[i] = b == b'1';
                }
            }
            Some(x) => {
                let k = self.number(&x)?.trunc() as i64;
                end = [false; 7];
                match k {
                    1..=7 => {
                        end[((k + 4) % 7) as usize] = true;
                        end[((k + 5) % 7) as usize] = true;
                    }
                    11..=17 => end[(k - 12).rem_euclid(7) as usize] = true,
                    _ => return Err(NUM),
                }
            }
        }
        let holidays: std::collections::HashSet<i64> = if a.len() > 3 { self.nums(&a[3..])?.iter().map(|x| x.floor() as i64).collect() } else { Default::default() };
        let f1904 = self.workbook.f1904;
        let working = Working { rest: end, holidays, f1904 };
        let (begin, b) = (num(0)?.floor() as i64, num(1)?.trunc());
        if !(0..2_958_466).contains(&begin) {
            return Err(NUM);
        }
        if n == "NETWORKDAYS.INTL" {
            let end = b.floor().clamp(0., 2_958_465.) as i64;
            let (x, y, s) = if end >= begin { (begin, end, 1.) } else { (end, begin, -1.) };
            return Ok(Num(working.count(x, y) as f64 * s));
        }
        working.after(begin, b).map(|d| Num(d as f64)).ok_or(NUM)
    }

    /// BDSUMA and company: rows of the database that match some row of criteria.
    fn database(&self, n: &str, a: &[Expr]) -> R {
        let (h, db) = self.ranged(&a[0])?;
        let (hc, cr) = self.ranged(&a[2])?;
        let name = |h: &Sheet, f: u32, c: u32| cell_value(self.workbook, h, f, c).txt().trim().to_lowercase();
        let header: Vec<String> = (db.c0..=db.c1.min(db.c0 + 1000)).map(|c| name(h, db.f0, c)).collect();
        let field = match self.eval(&a[1]) {
            Error(e) => return Err(e),
            Empty if matches!(n, "DCOUNT" | "DCOUNTA") => None,
            Txt(t) => Some(header.iter().position(|x| *x == t.trim().to_lowercase()).ok_or(VALUE)?),
            x => {
                let k = self.number(&x)?.trunc();
                if k < 1. || k > header.len() as f64 {
                    return Err(VALUE);
                }
                Some(k as usize - 1)
            }
        };
        let header_cols: Vec<Option<usize>> = (cr.c0..=cr.c1.min(cr.c0 + 1000)).map(|c| header.iter().position(|x| *x == name(hc, cr.f0, c))).collect();
        let mut rows = vec![];
        for f in cr.f0 + 1..=cr.f1.min(hc.used.0) {
            let mut row = vec![];
            for (k, c) in (cr.c0..=cr.c1.min(cr.c0 + 1000)).enumerate() {
                let x = cell_value(self.workbook, hc, f, c);
                if x == Empty {
                    continue;
                }
                // Computed criteria (without a database header): they cannot be applied.
                let Some(col) = header_cols[k] else {
                    self.doubt();
                    return Err(VALUE);
                };
                row.push((col, self.criterion(&x)?));
            }
            rows.push(row);
        }
        let mut source = vec![];
        for f in db.f0 + 1..=db.f1.min(h.used.0) {
            if !self.spend(1 + header.len() as u64) {
                return Err(VALUE);
            }
            let valid = rows.is_empty() || rows.iter().any(|row| row.iter().all(|(col, c)| c.matches(&cell_value(self.workbook, h, f, db.c0 + *col as u32))));
            if valid {
                source.push(field.map_or(Num(1.), |k| cell_value(self.workbook, h, f, db.c0 + k as u32)));
            }
        }
        if n == "DGET" {
            return match source.len() {
                0 => Err(VALUE),
                1 => Ok(match source.pop() {
                    Some(Empty) | None => Num(0.),
                    Some(x) => x,
                }),
                _ => Err(NUM),
            };
        }
        if n == "DCOUNTA" {
            return Ok(Num(source.iter().filter(|x| **x != Empty).count() as f64));
        }
        let mut x = vec![];
        for s in source {
            match s {
                Num(y) => x.push(y),
                Error(e) if n != "DCOUNT" => return Err(e),
                _ => {}
            }
        }
        self.aggregate(&n[1..], &x)
    }

    /// Functions of single values that are not in `scalar_r`.
    pub(super) fn extra_scalar(&self, n: &str, v: &[Value]) -> R {
        let num = |i: usize| self.number(v.get(i).unwrap_or(&Empty));
        let opt = |i: usize, d: f64| if v.len() > i && v[i] != Empty { num(i) } else { Ok(d) };
        let txt = |i: usize| v.get(i).map(Value::txt).unwrap_or_default();
        let o = |x: f64| if x.is_finite() { Ok(Num(x)) } else { Err(NUM) };
        // An empty cell is a zero: only what is not written takes the default.
        let given = |i: usize, d: f64| if v.len() > i { num(i) } else { Ok(d) };
        let acc = |i: usize| v.get(i).map_or(Ok(false), truth);
        match n {
            "SQRTPI" => {
                let x = num(0)?;
                if x < 0. { Err(NUM) } else { o((x * PI).sqrt()) }
            }
            "SINH" => o(num(0)?.sinh()),
            "COSH" => o(num(0)?.cosh()),
            "TANH" => o(num(0)?.tanh()),
            "ASINH" => o(num(0)?.asinh()),
            "ACOSH" => {
                let x = num(0)?;
                if x < 1. { Err(NUM) } else { o(x.acosh()) }
            }
            "ATANH" => {
                let x = num(0)?;
                if x.abs() >= 1. { Err(NUM) } else { o(x.atanh()) }
            }
            "COT" | "CSC" | "COTH" => {
                let x = num(0)?;
                if x == 0. {
                    return Err(DIV0);
                }
                o(match n {
                    "COT" => 1. / x.tan(),
                    "CSC" => 1. / x.sin(),
                    _ => 1. / x.tanh(),
                })
            }
            "SEC" => o(1. / num(0)?.cos()),
            "ACOT" => o(PI / 2. - num(0)?.atan()),
            "FACTDOUBLE" => {
                let x = num(0)?.trunc();
                if !(-1. ..=300.).contains(&x) {
                    return Err(NUM);
                }
                let mut r = 1.;
                let mut k = x;
                while k > 1. {
                    r *= k;
                    k -= 2.;
                }
                o(r)
            }
            "COMBINA" => {
                let (x, k) = (num(0)?.trunc(), num(1)?.trunc());
                if x < 0. || k < 0. || x == 0. && k > 0. {
                    return Err(NUM);
                }
                self.scalar_r("COMBIN", &[Num(x + k - 1.), Num(k)])
            }
            "PERMUT" => {
                let (x, k) = (num(0)?.trunc(), num(1)?.trunc());
                if x < 0. || k < 0. || x < k {
                    return Err(NUM);
                }
                // It is soon more than a number can be, and `k` may be too many to go on.
                let (mut p, mut i) = (1., 0.);
                while i < k && f64::is_finite(p) {
                    p *= x - i;
                    i += 1.;
                }
                o(p)
            }
            "PERMUTATIONA" => {
                let (x, k) = (num(0)?.trunc(), num(1)?.trunc());
                if x < 0. || k < 0. { Err(NUM) } else { o(x.powf(k)) }
            }
            "CEILING.PRECISE" | "FLOOR.PRECISE" | "ISO.CEILING" => {
                let (x, m) = (num(0)?, given(1, 1.)?.abs());
                if m == 0. {
                    return o(0.);
                }
                let k = x / m;
                let k = if (k - k.round()).abs() < 1e-12 * k.abs().max(1.) { k.round() } else { k };
                o(if n.starts_with('F') { k.floor() } else { k.ceil() } * m)
            }
            "ROMAN" => {
                let x = num(0)?.trunc();
                let mode = match v.get(1) {
                    None | Some(Empty) => 0.,
                    Some(Log(b)) => if *b { 0. } else { 4. },
                    _ => num(1)?.trunc(),
                };
                if !(0. ..4000.).contains(&x) || !(0. ..=4.).contains(&mode) {
                    return Err(VALUE);
                }
                Ok(Txt(roman(x as u32, mode as u32)))
            }
            "ARABIC" => arabic(&txt(0)).map(Num).ok_or(VALUE),
            "BASE" => {
                let (x, b, l) = (num(0)?.trunc(), num(1)?.trunc(), opt(2, 0.)?.trunc());
                if !(0. ..9_007_199_254_740_992.).contains(&x) || !(2. ..=36.).contains(&b) || !(0. ..=255.).contains(&l) {
                    return Err(NUM);
                }
                let s = to_base(x as u64, b as u32);
                Ok(Txt(format!("{}{s}", "0".repeat((l as usize).saturating_sub(s.len())))))
            }
            "DECIMAL" => {
                let b = num(1)?.trunc();
                let t = txt(0);
                if !(2. ..=36.).contains(&b) || t.len() > 255 {
                    return Err(NUM);
                }
                let mut r = 0f64;
                for c in t.trim().chars() {
                    let d = c.to_digit(b as u32).ok_or(NUM)?;
                    r = r * b + d as f64;
                }
                o(r)
            }
            "DEC2BIN" | "DEC2OCT" | "DEC2HEX" => {
                let (base, bits) = match n {
                    "DEC2BIN" => (2, 10),
                    "DEC2OCT" => (8, 30),
                    _ => (16, 40),
                };
                let x = num(0)?.trunc();
                let lim = 2f64.powi(bits - 1);
                if x < -lim || x >= lim {
                    return Err(NUM);
                }
                if x < 0. {
                    return Ok(Txt(to_base((2f64.powi(bits) + x) as u64, base)));
                }
                let s = to_base(x as u64, base);
                match v.get(1) {
                    None | Some(Empty) => Ok(Txt(s)),
                    _ => {
                        let p = num(1)?.trunc();
                        if p < s.len() as f64 || p > 10. {
                            return Err(NUM);
                        }
                        Ok(Txt(format!("{}{s}", "0".repeat(p as usize - s.len()))))
                    }
                }
            }
            "BIN2DEC" | "OCT2DEC" | "HEX2DEC" => {
                let (base, bits) = match n {
                    "BIN2DEC" => (2, 10),
                    "OCT2DEC" => (8, 30),
                    _ => (16, 40),
                };
                let t = txt(0);
                if t.len() > 10 {
                    return Err(NUM);
                }
                let mut r = 0f64;
                for c in t.chars() {
                    r = r * base as f64 + c.to_digit(base).ok_or(NUM)? as f64;
                }
                if r >= 2f64.powi(bits - 1) {
                    r -= 2f64.powi(bits);
                }
                o(r)
            }
            "STANDARDIZE" => {
                let (x, m, s) = (num(0)?, num(1)?, num(2)?);
                if s <= 0. { Err(NUM) } else { o((x - m) / s) }
            }
            "NORM.DIST" | "NORMDIST" => {
                let (x, m, s) = (num(0)?, num(1)?, num(2)?);
                if s <= 0. {
                    return Err(NUM);
                }
                let z = (x - m) / s;
                o(if acc(3)? { normal(z) } else { (-z * z / 2.).exp() / (2. * PI).sqrt() / s })
            }
            "NORM.S.DIST" => {
                let z = num(0)?;
                o(if acc(1)? { normal(z) } else { (-z * z / 2.).exp() / (2. * PI).sqrt() })
            }
            "NORMSDIST" => o(normal(num(0)?)),
            "NORM.INV" | "NORMINV" | "NORM.S.INV" | "NORMSINV" => {
                let p = num(0)?;
                let (m, s) = if n.contains(".S.") || n == "NORMSINV" { (0., 1.) } else { (num(1)?, num(2)?) };
                if p <= 0. || p >= 1. || s <= 0. {
                    return Err(NUM);
                }
                o(m + s * normal_inv(p))
            }
            "CONFIDENCE" | "CONFIDENCE.NORM" => {
                let (al, s, k) = (num(0)?, num(1)?, num(2)?.trunc());
                if al <= 0. || al >= 1. || s <= 0. || k < 1. {
                    return Err(NUM);
                }
                o(normal_inv(1. - al / 2.) * s / k.sqrt())
            }
            "BINOM.DIST" | "BINOMDIST" => {
                let (k, t, p) = (num(0)?.trunc(), num(1)?.trunc(), num(2)?);
                if k < 0. || k > t || !(0. ..=1.).contains(&p) {
                    return Err(NUM);
                }
                let f = |i: f64| {
                    if p == 0. || p == 1. {
                        return if i == p * t { 1. } else { 0. };
                    }
                    (ln_gamma(t + 1.) - ln_gamma(i + 1.) - ln_gamma(t - i + 1.) + i * p.ln() + (t - i) * (1. - p).ln()).exp()
                };
                if k > MANY_TERMS && acc(3)? {
                    return o(super::stats::binomial_cdf(k, t, p));
                }
                o(if acc(3)? { (0..=k as u64).map(|i| f(i as f64)).sum::<f64>().min(1.) } else { f(k) })
            }
            "POISSON" | "POISSON.DIST" => {
                let (x, m) = (num(0)?.trunc(), num(1)?);
                if x < 0. || m < 0. {
                    return Err(NUM);
                }
                let f = |i: f64| if m == 0. { (i == 0.) as u8 as f64 } else { (i * m.ln() - m - ln_gamma(i + 1.)).exp() };
                if x > MANY_TERMS && acc(2)? {
                    return o(super::stats::gamma_pq(x + 1., m).1);
                }
                o(if acc(2)? { (0..=x as u64).map(|i| f(i as f64)).sum::<f64>().min(1.) } else { f(x) })
            }
            "EXPON.DIST" | "EXPONDIST" => {
                let (x, l) = (num(0)?, num(1)?);
                if x < 0. || l <= 0. {
                    return Err(NUM);
                }
                o(if acc(2)? { -(-l * x).exp_m1() } else { l * (-l * x).exp() })
            }
            "NUMBERVALUE" => {
                let sep = |i: usize, d: char| match v.get(i) {
                    None | Some(Empty) => Ok(d),
                    _ => txt(i).chars().next().ok_or(VALUE),
                };
                let (dec, group) = (sep(1, ',')?, sep(2, '.')?);
                let t: String = txt(0).chars().filter(|c| !c.is_whitespace()).collect();
                let pct = t.len() - t.trim_end_matches('%').len();
                let t = &t[..t.len() - pct];
                let (int_part, frac) = t.split_once(dec).unwrap_or((t, ""));
                if frac.contains(group) || frac.contains(dec) {
                    return Err(VALUE);
                }
                let int_part: String = int_part.chars().filter(|c| *c != group).collect();
                let s = if frac.is_empty() { int_part } else { format!("{int_part}.{frac}") };
                if s.is_empty() || s == "." {
                    return o(0.);
                }
                let x = number(&s).ok_or(VALUE)?;
                o(x / 100f64.powi(pct as i32))
            }
            "UNICHAR" => {
                let x = num(0)?.trunc();
                match char::from_u32(x as u32).filter(|_| x >= 1. && x <= 0x10FFFF as f64) {
                    Some(c) => Ok(Txt(c.to_string())),
                    None => Err(VALUE),
                }
            }
            "UNICODE" => txt(0).chars().next().map(|c| Num(c as u32 as f64)).ok_or(VALUE),
            "DOLLAR" => {
                let (x, d) = (num(0)?, given(1, 2.)?.trunc());
                if d > 127. {
                    return Err(VALUE);
                }
                let x = round(x, d, 0);
                let dec = "0".repeat(d.max(0.) as usize);
                let p = format!("#,##0{}{dec}", if d > 0. { "." } else { "" });
                // The locale's currency, where the locale puts it.
                let cv = ooxml::regional::current();
                let m = cv.currency;
                let code = match cv.regional {
                    ooxml::regional::Regional::EnUs => format!("\"{m}\"{p};(\"{m}\"{p})"),
                    _ if cv.currency_first => format!("\"{m}\"{p};-\"{m}\"{p}"),
                    _ => format!("{p} \"{m}\";-{p} \"{m}\""),
                };
                Ok(Txt(ooxml::format::format_value(x, &code, self.workbook.f1904).text.replace('\u{a0}', " ")))
            }
            "TEXTBEFORE" | "TEXTAFTER" => {
                let t: Vec<char> = txt(0).chars().collect();
                let d: Vec<char> = txt(1).chars().collect();
                let k = opt(2, 1.)?.trunc();
                let (shift, end) = (opt(3, 0.)? == 0., opt(4, 0.)? != 0.);
                if k == 0. || k.abs() > t.len() as f64 + 1. {
                    return Err(VALUE);
                }
                let down = |v: &[char]| -> Vec<char> { if shift { v.to_vec() } else { v.iter().flat_map(|c| c.to_lowercase()).collect() } };
                let (bt, bd) = (down(&t), down(&d));
                // Positions are valid if lowercasing does not change the length.
                let (bt, bd) = if bt.len() == t.len() && bd.len() == d.len() { (bt, bd) } else { (t.clone(), d.clone()) };
                let mut positions = vec![];
                if bd.is_empty() {
                    positions = (0..=t.len()).collect();
                } else {
                    let mut i = 0;
                    while i + bd.len() <= bt.len() {
                        if bt[i..i + bd.len()] == bd[..] {
                            positions.push(i);
                            i += bd.len();
                        } else {
                            i += 1;
                        }
                    }
                }
                let n_ = k.abs() as usize;
                let cut = if k > 0. {
                    positions.get(n_ - 1).map(|i| (*i, *i + d.len())).or_else(|| (end && positions.len() == n_ - 1).then_some((t.len(), t.len())))
                } else {
                    positions.len().checked_sub(n_).map(|j| (positions[j], positions[j] + d.len())).or_else(|| (end && positions.len() == n_ - 1).then_some((0, 0)))
                };
                match cut {
                    Some((x, y)) => Ok(Txt(if n == "TEXTBEFORE" { t[..x].iter().collect() } else { t[y.min(t.len())..].iter().collect() })),
                    None if v.len() > 5 => Ok(v[5].clone()),
                    None => Err(ND),
                }
            }
            "VALUETOTEXT" => {
                let strict = opt(1, 0.)? == 1.;
                Ok(match &v[0] {
                    Txt(t) if strict => Txt(format!("\"{t}\"")),
                    x => Txt(x.txt()),
                })
            }
            "SLN" => {
                let (c, r, l) = (num(0)?, num(1)?, num(2)?);
                if l == 0. { Err(DIV0) } else { o((c - r) / l) }
            }
            "SYD" => {
                let (c, r, l, p) = (num(0)?, num(1)?, num(2)?, num(3)?);
                if l <= 0. || p <= 0. || p > l {
                    return Err(NUM);
                }
                o((c - r) * (l - p + 1.) * 2. / (l * (l + 1.)))
            }
            "DB" => {
                let (c, r, l, p, m) = (num(0)?, num(1)?, num(2)?, num(3)?, opt(4, 12.)?);
                if !(1. ..=12.).contains(&m) || l > 1200. || r < 0. || p > l + 1. || r > c || c <= 0. || l <= 0. || p <= 0. {
                    return Err(NUM);
                }
                let rate = ((1. - (r / c).powf(1. / l)) * 1000. + 0.5).floor() / 1000.;
                let first_line = c * rate * m / 12.;
                if p.floor() == 1. {
                    return o(first_line);
                }
                let (mut sum, mut db) = (first_line, 0.);
                for _ in 2..=(l.min(p).floor() as u32) {
                    db = (c - sum) * rate;
                    sum += db;
                }
                if p > l {
                    db = (c - sum) * rate * (12. - m) / 12.;
                }
                o(db)
            }
            "DDB" => {
                let (c, r, l, p, f) = (num(0)?, num(1)?, num(2)?, num(3)?, opt(4, 2.)?);
                if c < 0. || r < 0. || f <= 0. || r > c || l <= 0. || p <= 0. || p > l {
                    return Err(NUM);
                }
                o(ddb(c, r, l, p, f))
            }
            "VDB" => {
                let (c, r, l, a, b) = (num(0)?, num(1)?, num(2)?, num(3)?, num(4)?);
                let f = opt(5, 2.)?;
                let fixed = v.get(6).is_some_and(Value::as_bool);
                if a < 0. || b < a || b > l || b > MANY_PERIODS || c < 0. || r > c || f <= 0. || l <= 0. {
                    return Err(NUM);
                }
                o(vdb(c, r, l, a, b, f, fixed))
            }
            "CUMIPMT" | "CUMPRINC" => {
                let (r, np, allowed, a, b, t) = (num(0)?, num(1)?, num(2)?, num(3)?.ceil(), num(4)?.floor(), num(5)?);
                if r <= 0. || np <= 0. || allowed <= 0. || a < 1. || b < a || b > np || b > MANY_PERIODS || t != 0. && t != 1. {
                    return Err(NUM);
                }
                let c = payment(r, np, allowed, 0., t);
                let mut s = 0.;
                let mut a = a;
                if a == 1. {
                    s = if n == "CUMIPMT" { if t == 0. { -allowed } else { 0. } } else if t == 0. { c + allowed * r } else { c };
                    a += 1.;
                }
                let mut i = a;
                while i <= b {
                    let fv = if t == 1. { future_value(r, i - 2., c, allowed, 1.) - c } else { future_value(r, i - 1., c, allowed, 0.) };
                    s += if n == "CUMIPMT" { fv } else { c - fv * r };
                    i += 1.;
                }
                o(if n == "CUMIPMT" { s * r } else { s })
            }
            "ISPMT" => {
                let (r, p, np, allowed) = (num(0)?, num(1)?, num(2)?, num(3)?);
                if np == 0. { Err(DIV0) } else { o(allowed * r * (p / np - 1.)) }
            }
            "PDURATION" => {
                let (r, allowed, vf) = (num(0)?, num(1)?, num(2)?);
                if r <= 0. || allowed <= 0. || vf <= 0. { Err(NUM) } else { o((vf.ln() - allowed.ln()) / r.ln_1p()) }
            }
            "RRI" => {
                let (np, allowed, vf) = (num(0)?, num(1)?, num(2)?);
                if np <= 0. || allowed == 0. { Err(NUM) } else { o((vf / allowed).powf(1. / np) - 1.) }
            }
            _ => {
                let r = self.stats_scalar(n, v).or_else(|| self.engineering_scalar(n, v)).or_else(|| self.finance_scalar(n, v)).or_else(|| self.words_scalar(n, v));
                r.unwrap_or_else(|| {
                    self.unknown_call(n);
                    Err(NAME)
                })
            }
        }
    }

    /// Functions that return an array.
    pub(super) fn extra_array(&self, n: &str, a: &[Expr]) -> Result<Mat, u8> {
        let num = |i: usize, d: f64| -> Result<f64, u8> {
            match a.get(i) {
                None | Some(Expr::V(Empty)) => Ok(d),
                Some(e) => self.number(&self.eval(e)),
            }
        };
        let fits = |f: usize, c: usize| -> Result<(), u8> {
            if f.saturating_mul(c) > MAX_MAT || !self.spend((f * c) as u64) {
                self.doubt();
                return Err(VALUE);
            }
            Ok(())
        };
        let list = |e: &Expr| -> Result<Vec<f64>, u8> {
            let m = self.matrix(e)?;
            m.v.iter().map(|x| self.number(x)).collect()
        };
        match n {
            "LET" => self.with_variables(a, |c, e| c.matrix(e)),
            "SEQUENCE" | "RANDARRAY" => {
                let (f, c) = (num(0, 1.)?.trunc(), num(1, 1.)?.trunc());
                if f < 0. || c < 0. {
                    return Err(VALUE);
                }
                if f == 0. || c == 0. {
                    return Err(CALC);
                }
                let (f, c) = (f.min(1e7) as usize, c.min(1e7) as usize);
                fits(f, c)?;
                if n == "SEQUENCE" {
                    let (i0, d) = (num(2, 1.)?, num(3, 1.)?);
                    return Ok(Mat { f, c, v: (0..f * c).map(|k| Num(i0 + k as f64 * d)).collect() });
                }
                let (min, max) = (num(2, 0.)?, num(3, 1.)?);
                let whole = a.get(4).is_some_and(|e| self.eval(e).as_bool());
                if min > max || whole && (min.fract() != 0. || max.fract() != 0.) {
                    return Err(VALUE);
                }
                Ok(Mat { f, c, v: (0..f * c).map(|_| Num(if whole { min + (random() * (max - min + 1.)).floor() } else { min + random() * (max - min) })).collect() })
            }
            "TRANSPOSE" => Ok(self.matrix(&a[0])?.transposed()),
            "FILTER" => {
                let (m, inc) = (self.matrix(&a[0])?, self.matrix(&a[1])?);
                let by_rows = inc.c == 1 && inc.f == m.f;
                if !by_rows && !(inc.f == 1 && inc.c == m.c) {
                    // One error for all of them is what it says, and not that they are not as many.
                    if let [Error(e)] = inc.v[..] {
                        return Err(e);
                    }
                    return Err(VALUE);
                }
                let mut on = Vec::with_capacity(inc.v.len());
                for x in &inc.v {
                    match x {
                        Error(e) => return Err(*e),
                        Txt(_) => return Err(VALUE),
                        x => on.push(x.as_bool()),
                    }
                }
                let r = if by_rows {
                    let rows: Vec<Vec<Value>> = (0..m.f).filter(|i| on[*i]).map(|i| m.row(i).to_vec()).collect();
                    Mat::from_rows(rows, m.c)
                } else {
                    let t = m.transposed();
                    Mat::from_rows((0..t.f).filter(|i| on[*i]).map(|i| t.row(i).to_vec()).collect(), t.c).transposed()
                };
                if r.v.is_empty() {
                    return match a.get(2) {
                        Some(e) => self.matrix(e),
                        None => Err(CALC),
                    };
                }
                Ok(r)
            }
            "SORT" => {
                let m = self.matrix(&a[0])?;
                let by_col = a.len() > 3 && self.eval(&a[3]).as_bool();
                let m = if by_col { m.transposed() } else { m };
                let idx = match a.get(1) {
                    None | Some(Expr::V(Empty)) => vec![1.],
                    Some(e) => list(e)?,
                };
                let ord = match a.get(2) {
                    None | Some(Expr::V(Empty)) => vec![1.],
                    Some(e) => list(e)?,
                };
                let mut keys = vec![];
                for (i, k) in idx.iter().enumerate() {
                    let k = k.trunc();
                    let o = ord.get(i).or(ord.last()).copied().unwrap_or(1.);
                    if k < 1. || k > m.c as f64 || o != 1. && o != -1. {
                        return Err(VALUE);
                    }
                    keys.push((k as usize - 1, o < 0.));
                }
                let mut rows: Vec<usize> = (0..m.f).collect();
                self.spend(m.v.len() as u64);
                ooxml::light_sort::sort_positions(&mut rows, &mut |x, y| {
                    for (k, down) in &keys {
                        let c = value_order(&m.v[x * m.c + k], &m.v[y * m.c + k]);
                        let c = if *down { c.reverse() } else { c };
                        if c != Ordering::Equal {
                            return c;
                        }
                    }
                    Ordering::Equal
                });
                let r = Mat::from_rows(rows.into_iter().map(|i| m.row(i).to_vec()).collect(), m.c);
                Ok(if by_col { r.transposed() } else { r })
            }
            "SORTBY" => {
                let m = self.matrix(&a[0])?;
                let mut by: Vec<(Mat, bool)> = vec![];
                let mut i = 1;
                while i < a.len() {
                    let b = self.matrix(&a[i])?;
                    let o = match a.get(i + 1) {
                        None | Some(Expr::V(Empty)) => 1.,
                        Some(e) => self.number(&self.eval(e))?,
                    };
                    if o != 1. && o != -1. {
                        return Err(VALUE);
                    }
                    by.push((b, o < 0.));
                    i += 2;
                }
                let rows_ = by.iter().all(|(b, _)| b.c == 1 && b.f == m.f);
                let cols = by.iter().all(|(b, _)| b.f == 1 && b.c == m.c);
                if !rows_ && !cols {
                    return Err(VALUE);
                }
                let m = if rows_ { m } else { m.transposed() };
                let mut order: Vec<usize> = (0..m.f).collect();
                ooxml::light_sort::sort_positions(&mut order, &mut |x, y| {
                    for (b, down) in &by {
                        let c = value_order(&b.v[x], &b.v[y]);
                        let c = if *down { c.reverse() } else { c };
                        if c != Ordering::Equal {
                            return c;
                        }
                    }
                    Ordering::Equal
                });
                let r = Mat::from_rows(order.into_iter().map(|i| m.row(i).to_vec()).collect(), m.c);
                Ok(if rows_ { r } else { r.transposed() })
            }
            "UNIQUE" => {
                let m = self.matrix(&a[0])?;
                let by_col = a.get(1).is_some_and(|e| self.eval(e).as_bool());
                let single = a.get(2).is_some_and(|e| self.eval(e).as_bool());
                let m = if by_col { m.transposed() } else { m };
                self.spend(m.v.len() as u64);
                let mut views: HashMap<String, (usize, usize)> = HashMap::new();
                let mut order = vec![];
                for i in 0..m.f {
                    let mut k = String::new();
                    m.row(i).iter().for_each(|x| key(x, &mut k));
                    let e = views.entry(k).or_insert_with(|| {
                        order.push(i);
                        (i, 0)
                    });
                    e.1 += 1;
                }
                let remaining: Vec<usize> = if single {
                    order.into_iter().filter(|i| {
                        let mut k = String::new();
                        m.row(*i).iter().for_each(|x| key(x, &mut k));
                        views[&k].1 == 1
                    }).collect()
                } else {
                    order
                };
                if remaining.is_empty() {
                    return Err(CALC);
                }
                let r = Mat::from_rows(remaining.into_iter().map(|i| m.row(i).to_vec()).collect(), m.c);
                Ok(if by_col { r.transposed() } else { r })
            }
            "VSTACK" | "HSTACK" => {
                let ms = a.iter().map(|e| self.tables(e)).collect::<Result<Vec<_>, _>>()?.concat();
                let v = n == "VSTACK";
                let ms: Vec<Mat> = if v { ms } else { ms.iter().map(Mat::transposed).collect() };
                let c = ms.iter().map(|m| m.c).max().unwrap_or(1);
                let f: usize = ms.iter().map(|m| m.f).sum();
                fits(f, c)?;
                let mut rows = vec![];
                for m in &ms {
                    for i in 0..m.f {
                        let mut x = m.row(i).to_vec();
                        x.resize(c, Error(ND));
                        rows.push(x);
                    }
                }
                let r = Mat::from_rows(rows, c);
                Ok(if v { r } else { r.transposed() })
            }
            "TOCOL" | "TOROW" => {
                let ms = self.tables(&a[0])?;
                let removes = num(1, 0.)?.trunc();
                if !(0. ..=3.).contains(&removes) {
                    return Err(VALUE);
                }
                let by_col = a.get(2).is_some_and(|e| self.eval(e).as_bool());
                let v: Vec<Value> = ms.into_iter().flat_map(|m| if by_col { m.transposed().v } else { m.v }).filter(|x| !(removes as u8 & 1 == 1 && *x == Empty || removes as u8 & 2 == 2 && x.is_error())).collect();
                if v.is_empty() {
                    return Err(CALC);
                }
                Ok(if n == "TOCOL" { Mat { f: v.len(), c: 1, v } } else { Mat { f: 1, c: v.len(), v } })
            }
            "TAKE" | "DROP" => {
                let m = self.matrix(&a[0])?;
                let side = |i: usize, total: usize| -> Result<(usize, usize), u8> {
                    let Some(e) = a.get(i).filter(|e| !matches!(e, Expr::V(Empty))) else { return Ok((0, total)) };
                    let k = self.number(&self.eval(e))?.trunc();
                    let t = total as f64;
                    let (x, y) = if n == "TAKE" {
                        if k >= 0. { (0., k.min(t)) } else { ((t + k).max(0.), t) }
                    } else if k >= 0. {
                        (k.min(t), t)
                    } else {
                        (0., (t + k).max(0.))
                    };
                    Ok((x as usize, y as usize))
                };
                let (f0, f1) = side(1, m.f)?;
                let (c0, c1) = side(2, m.c)?;
                if f0 >= f1 || c0 >= c1 {
                    return Err(CALC);
                }
                Ok(Mat::from_rows((f0..f1).map(|i| m.row(i)[c0..c1].to_vec()).collect(), c1 - c0))
            }
            "CHOOSECOLS" | "CHOOSEROWS" => {
                let m = self.matrix(&a[0])?;
                let m = if n == "CHOOSECOLS" { m.transposed() } else { m };
                let mut rows = vec![];
                for e in &a[1..] {
                    for k in list(e)? {
                        let k = k.trunc();
                        let i = if k > 0. { k - 1. } else { m.f as f64 + k };
                        if k == 0. || i < 0. || i >= m.f as f64 {
                            return Err(VALUE);
                        }
                        rows.push(m.row(i as usize).to_vec());
                    }
                }
                fits(rows.len(), m.c)?;
                let r = Mat::from_rows(rows, m.c);
                Ok(if n == "CHOOSECOLS" { r.transposed() } else { r })
            }
            "FREQUENCY" => {
                let data = self.nums(&a[..1])?;
                let groups = self.nums(&a[1..2])?;
                let mut order: Vec<usize> = (0..groups.len()).collect();
                ooxml::light_sort::sort_positions(&mut order, &mut |x, y| groups[x].total_cmp(&groups[y]));
                let mut r = vec![0.; groups.len() + 1];
                for x in data {
                    let i = order.partition_point(|k| groups[*k] < x);
                    r[order.get(i).copied().unwrap_or(groups.len())] += 1.;
                }
                Ok(Mat { f: r.len(), c: 1, v: r.into_iter().map(Num).collect() })
            }
            "MODE.MULT" => {
                let x = self.nums(a)?;
                let mut m: HashMap<u64, usize> = HashMap::new();
                x.iter().for_each(|y| *m.entry(y.to_bits()).or_default() += 1);
                let max = m.values().copied().max().unwrap_or(0);
                if max < 2 {
                    return Err(ND);
                }
                let mut v = vec![];
                for y in x {
                    if m.get(&y.to_bits()) == Some(&max) {
                        m.remove(&y.to_bits());
                        v.push(Num(y));
                    }
                }
                Ok(Mat { f: v.len(), c: 1, v })
            }
            "TEXTSPLIT" => {
                let t = match self.eval(&a[0]) {
                    Error(e) => return Err(e),
                    x => x.txt(),
                };
                let seps = |i: usize| -> Result<Vec<Vec<char>>, u8> {
                    match a.get(i).filter(|e| !matches!(e, Expr::V(Empty))) {
                        None => Ok(vec![]),
                        Some(e) => self.matrix(e)?.v.iter().map(|x| if let Error(e) = x { Err(*e) } else { Ok(x.txt().chars().collect()) }).filter(|x| x.as_ref().map_or(true, |v: &Vec<char>| !v.is_empty())).collect(),
                    }
                };
                let (cols, rows) = (seps(1)?, seps(2)?);
                if cols.is_empty() && rows.is_empty() {
                    return Err(VALUE);
                }
                let ignores = a.get(3).is_some_and(|e| self.eval(e).as_bool());
                let shift = num(4, 0.)? == 0.;
                let fill = match a.get(5) {
                    Some(e) if !matches!(e, Expr::V(Empty)) => self.eval(e),
                    _ => Error(ND),
                };
                let split = |t: &[char], seps: &[Vec<char>]| -> Vec<Vec<char>> {
                    let same = |x: &[char], y: &[char]| x.len() == y.len() && x.iter().zip(y).all(|(a, b)| a == b || !shift && a.to_lowercase().eq(b.to_lowercase()));
                    let mut r = vec![];
                    let (mut begin, mut i) = (0, 0);
                    while i < t.len() {
                        match seps.iter().filter(|s| i + s.len() <= t.len() && same(&t[i..i + s.len()], s)).map(|s| s.len()).max() {
                            Some(k) => {
                                r.push(t[begin..i].to_vec());
                                i += k;
                                begin = i;
                            }
                            None => i += 1,
                        }
                    }
                    r.push(t[begin..].to_vec());
                    if ignores {
                        r.retain(|x| !x.is_empty());
                    }
                    r
                };
                let t: Vec<char> = t.chars().collect();
                let rows: Vec<Vec<Value>> = split(&t, &rows).iter().map(|f| split(f, &cols).into_iter().map(|x| Txt(x.into_iter().collect())).collect()).collect();
                let c = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
                fits(rows.len(), c)?;
                Ok(Mat::from_rows(rows.into_iter().map(|mut f| {
                    f.resize(c, fill.clone());
                    f
                }).collect(), c))
            }
            "MAP" | "REDUCE" | "SCAN" | "BYROW" | "BYCOL" | "MAKEARRAY" => self.lambda_array(n, a).unwrap_or(Err(VALUE)),
            _ if n.starts_with("FORECAST.ETS") => self.ets(n, a),
            "REGEXEXTRACT" => self.regex_extract(a),
            _ => self.matrix_array(n, a).unwrap_or(Err(VALUE)),
        }
    }
}

/// PERCENTIL.EXC over a sorted list.
fn percentile_exc(x: &[f64], p: f64) -> Result<f64, u8> {
    let n = x.len() as f64 + 1.;
    if x.is_empty() || !(0. ..=1.).contains(&p) || p * n < 1. || p * n > n - 1. {
        return Err(NUM);
    }
    let r = p * n - 1.;
    let i = r.floor();
    let d = r - i;
    let i = i as usize;
    Ok(if d == 0. || i + 1 >= x.len() { x[i] } else { x[i] + d * (x[i + 1] - x[i]) })
}
/// RANGO.PERCENTIL, like LibreOffice.
fn percent_rank(x: &[f64], v: f64, includes: bool) -> f64 {
    let n = x.len();
    if v == x[0] {
        return if includes { 0. } else { 1. / (n + 1) as f64 };
    }
    // The first one not below, and the first of those that are equal to the last different one.
    let i = x.partition_point(|y| *y < v).max(1);
    let previous = if i < n && x[i] != x[i - 1] { i } else { x.partition_point(|y| *y < x[i - 1]) };
    let div = |a: f64, b: f64| if b == 0. { 0. } else { a / b };
    if i < n && v == x[i] {
        return if includes { div(previous as f64, (n - 1) as f64) } else { (i + 1) as f64 / (n + 1) as f64 };
    }
    if previous == 0 {
        return 0.;
    }
    let f = (v - x[previous - 1]) / (x[previous] - x[previous - 1]);
    if includes { div((previous - 1) as f64 + f, (n - 1) as f64) } else { (previous as f64 + f) / (n + 1) as f64 }
}
/// What is worked out period by period does not end if they are more than anybody pays in.
const MANY_PERIODS: f64 = 1e6;
fn ddb(c: f64, r: f64, l: f64, p: f64, f: f64) -> f64 {
    let mut rate = f / l;
    let old = if rate >= 1. {
        rate = 1.;
        if p == 1. { c } else { 0. }
    } else {
        c * (1. - rate).powf(p - 1.)
    };
    let new = c * (1. - rate).powf(p);
    let d = if new < r { old - r } else { old - new };
    d.max(0.)
}
fn vdb_between(c: f64, r: f64, l: f64, l1: f64, p: f64, f: f64) -> f64 {
    let end = p.ceil();
    let (mut v, mut linear, mut rest, mut already) = (0., 0., c - r, false);
    for i in 1..=end as u64 {
        let mut t = if already {
            linear
        } else {
            let d = ddb(c, r, l, i as f64, f);
            linear = rest / (l1 - (i - 1) as f64);
            if linear > d {
                already = true;
                linear
            } else {
                rest -= d;
                d
            }
        };
        if i as f64 == end {
            t *= p + 1. - end;
        }
        v += t;
    }
    v
}
fn vdb(mut c: f64, r: f64, l: f64, a: f64, b: f64, f: f64, fixed: bool) -> f64 {
    let (ia, ib) = (a.floor(), b.ceil());
    if fixed {
        let mut v = 0.;
        for i in ia as u64 + 1..=ib as u64 {
            let mut t = ddb(c, r, l, i as f64, f);
            if i as f64 == ia + 1. {
                t *= b.min(ia + 1.) - a;
            } else if i as f64 == ib {
                t *= b + 1. - ib;
            }
            v += t;
        }
        return v;
    }
    let mut part = 0.;
    if a != ia {
        let rest = c - vdb_between(c, r, l, l, ia, f);
        part += (a - ia) * vdb_between(rest, r, l, l - ia, 1., f);
    }
    if b != ib {
        let rest = c - vdb_between(c, r, l, l, ib - 1., f);
        part += (ib - b) * vdb_between(rest, r, l, l - ib + 1., 1., f);
    }
    c -= vdb_between(c, r, l, l, ia, f);
    vdb_between(c, r, l, l - ia, ib - ia, f) - part
}

/// Roman numerals; `mode` from 0 (classic) to 4 (shortest), like LibreOffice.
fn roman(mut x: u32, mode: u32) -> String {
    const L: [char; 7] = ['M', 'D', 'C', 'L', 'X', 'V', 'I'];
    const V: [u32; 7] = [1000, 500, 100, 50, 10, 5, 1];
    let mut s = String::new();
    for i in 0..=3 {
        let mut k = 2 * i;
        let d = x / V[k];
        if d % 5 == 4 {
            let k2 = if d == 4 { k - 1 } else { k - 2 };
            let mut steps = 0;
            while steps < mode && k < 6 {
                steps += 1;
                if V[k2] - V[k + 1] <= x {
                    k += 1;
                } else {
                    steps = mode;
                }
            }
            s.push(L[k]);
            s.push(L[k2]);
            x = x + V[k] - V[k2];
        } else {
            if d > 4 {
                s.push(L[k - 1]);
            }
            (0..d % 5).for_each(|_| s.push(L[k]));
            x %= V[k];
        }
    }
    s
}
fn arabic(t: &str) -> Option<f64> {
    let t = t.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let val = |c: char| match c.to_ascii_uppercase() {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let v = t.chars().map(val).collect::<Option<Vec<i64>>>()?;
    let mut r = 0;
    for (i, x) in v.iter().enumerate() {
        if v.get(i + 1).is_some_and(|y| y > x) { r -= x } else { r += x }
    }
    if r > 255_000 {
        return None;
    }
    Some(if neg { -r } else { r } as f64)
}
fn to_base(mut x: u64, b: u32) -> String {
    let mut s = vec![];
    loop {
        s.push(std::char::from_digit((x % b as u64) as u32, b).unwrap_or('0').to_ascii_uppercase());
        x /= b as u64;
        if x == 0 {
            break;
        }
    }
    s.iter().rev().collect()
}

/// Complementary error function.
pub(crate) fn erfc(x: f64) -> f64 {
    if x < 0. {
        return 2. - erfc(-x);
    }
    if x < 2.5 {
        // erf = 2/√π·e^(-x²)·Σ 2ⁿx^(2n+1)/(2n+1)!!, with all terms positive.
        let (mut t, mut s, mut n) = (x, x, 0.);
        while t > s * 1e-17 {
            n += 1.;
            t *= 2. * x * x / (2. * n + 1.);
            s += t;
        }
        return 1. - 2. / PI.sqrt() * (-x * x).exp() * s;
    }
    // Continued fraction, by Lentz's method.
    let (mut f, mut c, mut d) = (x, x, 0f64);
    for k in 1..300 {
        let a = k as f64 / 2.;
        d = x + a * d;
        c = x + a / c;
        d = 1. / d;
        let delta = c * d;
        f *= delta;
        if (delta - 1.).abs() < 1e-16 {
            break;
        }
    }
    (-x * x).exp() / PI.sqrt() / f
}
/// Cumulative standard normal distribution.
pub(crate) fn normal(z: f64) -> f64 {
    0.5 * erfc(-z / std::f64::consts::SQRT_2)
}
/// Inverse of the standard normal: Acklam and two Halley steps.
pub(crate) fn normal_inv(p: f64) -> f64 {
    #[allow(clippy::excessive_precision)]
    const A: [f64; 6] = [-3.969683028665376e+01, 2.209460984245205e+02, -2.759285104469687e+02, 1.383577518672690e+02, -3.066479806614716e+01, 2.506628277459239e+00];
    const B: [f64; 5] = [-5.447609879822406e+01, 1.615858368580409e+02, -1.556989798598866e+02, 6.680131188771972e+01, -1.328068155288572e+01];
    const C: [f64; 6] = [-7.784894002430293e-03, -3.223964580411365e-01, -2.400758277161838e+00, -2.549732539343734e+00, 4.374664141464968e+00, 2.938163982698783e+00];
    const D: [f64; 4] = [7.784695709041462e-03, 3.224671290700398e-01, 2.445134137142996e+00, 3.754408661907416e+00];
    let queue = |q: f64| (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5]) / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.);
    let mut x = if p < 0.02425 {
        queue((-2. * p.ln()).sqrt())
    } else if p > 1. - 0.02425 {
        -queue((-2. * (1. - p).ln()).sqrt())
    } else {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.)
    };
    for _ in 0..2 {
        let e = normal(x) - p;
        let u = e * (2. * PI).sqrt() * (x * x / 2.).exp();
        x -= u / (1. + x * u / 2.);
    }
    x
}
/// Logarithm of the gamma function (Lanczos).
pub(crate) fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [0.999_999_999_999_809_9, 676.5203681218851, -1259.1392167224028, 771.323_428_777_653_1, -176.615_029_162_140_6, 12.507343278686905, -0.13857109526572012, 9.984_369_578_019_572e-6, 1.5056327351493116e-7];
    if x < 0.5 {
        return (PI / (PI * x).sin()).abs().ln() - ln_gamma(1. - x);
    }
    let x = x - 1.;
    let t = x + 7.5;
    let a = G.iter().enumerate().skip(1).fold(G[0], |s, (i, g)| s + g / (x + i as f64));
    0.5 * (2. * PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn special_numbers() {
        assert!((normal(1.) - 0.841_344_746_068_542_9).abs() < 1e-15);
        assert!((normal(-5.) - 2.866_515_718_791_939e-7).abs() < 1e-20);
        assert!((normal_inv(0.975) - 1.959_963_984_540_054).abs() < 1e-13);
        assert!((normal_inv(1e-10) + 6.361_340_902_404_056).abs() < 1e-11);
        assert!((ln_gamma(10.) - 362_880f64.ln()).abs() < 1e-12);
        assert_eq!((roman(1999, 0).as_str(), roman(1999, 4).as_str(), roman(499, 0).as_str()), ("MCMXCIX", "MIM", "CDXCIX"));
        assert_eq!((arabic("mcmxcix"), arabic(""), arabic("x1")), (Some(1999.), Some(0.), None));
        assert_eq!((to_base(255, 16).as_str(), to_base(0, 2).as_str()), ("FF", "0"));
    }
}
