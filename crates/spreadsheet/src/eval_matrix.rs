//! Matrix algebra, least squares, the Fourier transform and functions that reshape arrays.
use super::more::MAX_MAT;
use super::*;
use std::f64::consts::PI;

/// Largest side of a matrix that is inverted, and most operations of a product.
const MAX_SIDE: usize = 500;
const MAX_STEPS: usize = 250_000_000;
/// Most variables of a regression.
const MAX_VARIABLES: usize = 64;

/// LU decomposition in place with partial pivoting; `None` if singular, or the sign of the swaps.
fn lu(m: &mut [f64], n: usize, order: &mut [usize]) -> Option<f64> {
    let mut sign = 1.;
    // Each row is judged by its own size, so that units do not matter.
    let scale: Vec<f64> = (0..n).map(|i| m[i * n..(i + 1) * n].iter().fold(0., |a: f64, x| a.max(x.abs()))).collect();
    if scale.contains(&0.) {
        return None;
    }
    let mut scale = scale;
    for k in 0..n {
        let p = (k..n).max_by(|a, b| (m[a * n + k].abs() / scale[*a]).total_cmp(&(m[b * n + k].abs() / scale[*b])))?;
        if m[p * n + k] == 0. {
            return None;
        }
        if p != k {
            for j in 0..n {
                m.swap(p * n + j, k * n + j);
            }
            order.swap(p, k);
            scale.swap(p, k);
            sign = -sign;
        }
        let (top, rest) = m.split_at_mut((k + 1) * n);
        let pivot = &top[k * n..];
        for row in rest.chunks_mut(n) {
            let q = row[k] / pivot[k];
            row[k] = q;
            if q != 0. {
                for (x, y) in row[k + 1..].iter_mut().zip(&pivot[k + 1..]) {
                    *x -= q * y;
                }
            }
        }
    }
    Some(sign)
}

/// Line or plane that best fits some points.
struct Fit {
    slopes: Vec<f64>,
    intercept: f64,
    /// Standard errors of the slopes and the intercept, for a residual deviation of one.
    errors: Vec<f64>,
    error0: f64,
    explained: f64,
    residual: f64,
    df: f64,
}
/// Least squares by Householder reflections. Columns that depend on the others get no slope.
fn regression(columns: &[Vec<f64>], y: &[f64], constant: bool) -> Fit {
    let (n, k) = (y.len(), columns.len());
    let mean = |v: &[f64]| if constant { sum(v) / n as f64 } else { 0. };
    let means: Vec<f64> = columns.iter().map(|c| mean(c)).collect();
    let my = mean(y);
    let mut q: Vec<Vec<f64>> = columns.iter().zip(&means).map(|(c, m)| c.iter().map(|x| x - m).collect()).collect();
    let mut z: Vec<f64> = y.iter().map(|v| v - my).collect();
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let sizes: Vec<f64> = q.iter().map(|c| dot(c, c).sqrt()).collect();
    // `r[j]` is column j of the triangle, only down to the rank reached.
    let mut r: Vec<Vec<f64>> = vec![];
    let mut used: Vec<usize> = vec![];
    for j in 0..k {
        let rank = used.len();
        let norm = if rank < n { dot(&q[j][rank..], &q[j][rank..]).sqrt() } else { 0. };
        if norm <= 1e-12 * sizes[j] || norm == 0. {
            continue;
        }
        let d = if q[j][rank] > 0. { -norm } else { norm };
        let mut v = q[j][rank..].to_vec();
        v[0] -= d;
        let vv = dot(&v, &v);
        let reflect = |t: &mut [f64]| {
            let f = 2. * dot(&v, t) / vv;
            t.iter_mut().zip(&v).for_each(|(a, b)| *a -= f * b);
        };
        for c in q[j + 1..].iter_mut() {
            reflect(&mut c[rank..]);
        }
        reflect(&mut z[rank..]);
        let mut column = q[j][..rank].to_vec();
        column.push(d);
        r.push(column);
        used.push(j);
    }
    let rank = used.len();
    let solve_up = |b: &mut [f64]| {
        for i in (0..rank).rev() {
            let s: f64 = (i + 1..rank).map(|j| r[j][i] * b[j]).sum();
            b[i] = (b[i] - s) / r[i][i];
        }
    };
    let mut b = z[..rank].to_vec();
    solve_up(&mut b);
    let mut fit = Fit { slopes: vec![0.; k], intercept: 0., errors: vec![0.; k], error0: 0., explained: 0., residual: 0., df: n as f64 - rank as f64 - constant as u8 as f64 };
    for (i, j) in used.iter().enumerate() {
        fit.slopes[*j] = b[i];
    }
    fit.intercept = my - dot(&means, &fit.slopes);
    fit.explained = dot(&z[..rank], &z[..rank]);
    fit.residual = dot(&z[rank..], &z[rank..]);
    if fit.residual < 1e-28 * (fit.explained + fit.residual) || fit.df <= 0. {
        fit.residual = 0.;
    }
    // Diagonal of the inverse of X'X, one unit vector at a time.
    let mut s0 = if constant { 1. / n as f64 } else { 0. };
    for i in 0..rank {
        let mut e = vec![0.; rank];
        e[i] = 1.;
        for a in 0..rank {
            let s: f64 = (0..a).map(|j| r[a][j] * e[j]).sum();
            e[a] = (e[a] - s) / r[a][a];
        }
        solve_up(&mut e);
        fit.errors[used[i]] = e[i].sqrt();
        s0 += means[used[i]] * used.iter().zip(&e).map(|(j, x)| means[*j] * x).sum::<f64>();
    }
    fit.error0 = s0.sqrt();
    fit
}

/// Discrete Fourier transform of any length, without normalizing.
fn transform(re: &mut Vec<f64>, im: &mut Vec<f64>, inverse: bool) {
    let n = re.len();
    let sign = if inverse { 1. } else { -1. };
    if n.is_power_of_two() {
        let mut j = 0;
        for i in 1..n {
            let mut bit = n >> 1;
            while j & bit != 0 {
                j ^= bit;
                bit >>= 1;
            }
            j ^= bit;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        // One table of angles: repeated products would drift.
        let table: Vec<(f64, f64)> = (0..n / 2).map(|k| (sign * 2. * PI * k as f64 / n as f64).sin_cos()).collect();
        let mut half = 1;
        while half < n {
            let step = n / (2 * half);
            for start in (0..n).step_by(2 * half) {
                for k in 0..half {
                    let (s, c) = table[k * step];
                    let (a, b) = (start + k, start + k + half);
                    let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    (re[b], im[b]) = (re[a] - x, im[a] - y);
                    (re[a], im[a]) = (re[a] + x, im[a] + y);
                }
            }
            half *= 2;
        }
        return;
    }
    // Bluestein: as a convolution whose length is a power of two.
    let m = (2 * n - 1).next_power_of_two();
    let chirp: Vec<(f64, f64)> = (0..n).map(|k| (sign * PI * ((k * k) % (2 * n)) as f64 / n as f64).sin_cos()).collect();
    let (mut ar, mut ai, mut br, mut bi) = (vec![0.; m], vec![0.; m], vec![0.; m], vec![0.; m]);
    for k in 0..n {
        let (s, c) = chirp[k];
        (ar[k], ai[k]) = (re[k] * c - im[k] * s, re[k] * s + im[k] * c);
        (br[k], bi[k]) = (c, -s);
        if k > 0 {
            (br[m - k], bi[m - k]) = (c, -s);
        }
    }
    transform(&mut ar, &mut ai, false);
    transform(&mut br, &mut bi, false);
    for k in 0..m {
        (ar[k], ai[k]) = (ar[k] * br[k] - ai[k] * bi[k], ar[k] * bi[k] + ai[k] * br[k]);
    }
    transform(&mut ar, &mut ai, true);
    for k in 0..n {
        let (s, c) = chirp[k];
        let (x, y) = (ar[k] / m as f64, ai[k] / m as f64);
        (re[k], im[k]) = (x * c - y * s, x * s + y * c);
    }
}

impl<'a> Ctx<'a> {
    fn omitted(a: &[Expr], i: usize) -> bool {
        matches!(a.get(i), None | Some(Expr::V(Empty)))
    }
    /// A matrix made only of numbers.
    fn numbers(&self, e: &Expr) -> Result<(usize, usize, Vec<f64>), u8> {
        let m = self.matrix(e)?;
        let v = m.v.iter().map(|x| match x {
            Num(n) => Ok(*n),
            Error(e) => Err(*e),
            _ => Err(VALUE),
        });
        Ok((m.f, m.c, v.collect::<Result<_, _>>()?))
    }
    fn flag(&self, a: &[Expr], i: usize, d: bool) -> Result<bool, u8> {
        if Self::omitted(a, i) {
            return Ok(d);
        }
        Ok(self.number(&self.eval(&a[i]))? != 0.)
    }
    fn count_of(&self, a: &[Expr], i: usize) -> Result<Option<f64>, u8> {
        if Self::omitted(a, i) { Ok(None) } else { self.number(&self.eval(&a[i])).map(|x| Some(x.trunc())) }
    }

    /// Arrays of this module. `None`: not one of them.
    pub(super) fn matrix_array(&self, n: &str, a: &[Expr]) -> Option<Result<Mat, u8>> {
        let shape = |f: usize, c: usize, v: Vec<f64>| Ok(Mat { f, c, v: v.into_iter().map(|x| if x.is_finite() { Num(x) } else { Error(NUM) }).collect() });
        let fits = |f: usize, c: usize| {
            if f.saturating_mul(c) > MAX_MAT || !self.spend((f * c) as u64) {
                self.doubt();
                return Err(VALUE);
            }
            Ok(())
        };
        Some((|| match n {
            "MMULT" => {
                let ((f, k, x), (k2, c, y)) = (self.numbers(&a[0])?, self.numbers(&a[1])?);
                if k != k2 {
                    return Err(VALUE);
                }
                fits(f, c)?;
                let steps = f.saturating_mul(c).saturating_mul(k);
                if steps > MAX_STEPS || !self.spend(steps as u64 / 64) {
                    self.doubt();
                    return Err(VALUE);
                }
                let mut r = vec![0.; f * c];
                for (row, x) in r.chunks_mut(c).zip(x.chunks(k)) {
                    for (q, y) in x.iter().zip(y.chunks(c)) {
                        row.iter_mut().zip(y).for_each(|(a, b)| *a += q * b);
                    }
                }
                shape(f, c, r)
            }
            "MINVERSE" => {
                let (f, c, mut m) = self.numbers(&a[0])?;
                if f != c {
                    return Err(VALUE);
                }
                if f > MAX_SIDE {
                    self.doubt();
                    return Err(VALUE);
                }
                self.spend((f * f * f) as u64 / 64);
                let mut order: Vec<usize> = (0..f).collect();
                lu(&mut m, f, &mut order).ok_or(NUM)?;
                let mut r = vec![0.; f * f];
                for j in 0..f {
                    let mut x: Vec<f64> = order.iter().map(|o| (*o == j) as u8 as f64).collect();
                    for i in 0..f {
                        let s: f64 = m[i * f..i * f + i].iter().zip(&x).map(|(a, b)| a * b).sum();
                        x[i] -= s;
                    }
                    for i in (0..f).rev() {
                        let s: f64 = m[i * f + i + 1..(i + 1) * f].iter().zip(&x[i + 1..]).map(|(a, b)| a * b).sum();
                        x[i] = (x[i] - s) / m[i * f + i];
                    }
                    for (i, x) in x.into_iter().enumerate() {
                        r[i * f + j] = x;
                    }
                }
                shape(f, f, r)
            }
            "MUNIT" => {
                let k = self.number(&self.eval(&a[0]))?.trunc();
                if k < 1. {
                    return Err(VALUE);
                }
                let k = k.min(1e7) as usize;
                fits(k, k)?;
                shape(k, k, (0..k * k).map(|i| (i % (k + 1) == 0) as u8 as f64).collect())
            }
            "LINEST" | "LOGEST" | "TREND" | "GROWTH" => {
                let logs = matches!(n, "LOGEST" | "GROWTH");
                let forecast = matches!(n, "TREND" | "GROWTH");
                let (fy, cy, mut y) = self.numbers(&a[0])?;
                if logs {
                    if y.iter().any(|v| *v <= 0.) {
                        return Err(NUM);
                    }
                    y.iter_mut().for_each(|v| *v = v.ln());
                }
                let (fx, cx, x) = if Self::omitted(a, 1) { (fy, cy, (1..=y.len()).map(|i| i as f64).collect()) } else { self.numbers(&a[1])? };
                // One variable with any shape; several, one per column or per row.
                let simple = (fx, cx) == (fy, cy);
                let by_columns = !simple && cy == 1 && fx == fy;
                if !simple && !by_columns && !(fy == 1 && cx == cy) {
                    return Err(REF);
                }
                let columns = |f: usize, c: usize, x: Vec<f64>| -> Vec<Vec<f64>> {
                    if simple {
                        vec![x]
                    } else if by_columns {
                        (0..c).map(|j| (0..f).map(|i| x[i * c + j]).collect()).collect()
                    } else {
                        x.chunks(c).map(<[f64]>::to_vec).collect()
                    }
                };
                let xs = columns(fx, cx, x.clone());
                let constant = self.flag(a, if forecast { 3 } else { 2 }, true)?;
                let k = xs.len();
                if k > MAX_VARIABLES || !self.spend((y.len() * k * k / 8) as u64) {
                    self.doubt();
                    return Err(VALUE);
                }
                if y.len() < k + constant as usize {
                    return Err(NUM);
                }
                let fit = regression(&xs, &y, constant);
                if forecast {
                    let (f, c, new) = if Self::omitted(a, 2) { (fx, cx, x) } else { self.numbers(&a[2])? };
                    if !simple && (if by_columns { c } else { f }) != k {
                        return Err(REF);
                    }
                    let (f2, c2) = if simple { (f, c) } else if by_columns { (f, 1) } else { (1, c) };
                    let new = columns(f, c, new);
                    let v = (0..f2 * c2).map(|i| {
                        let r = fit.intercept + new.iter().zip(&fit.slopes).map(|(x, b)| x[i] * b).sum::<f64>();
                        if logs { r.exp() } else { r }
                    });
                    return shape(f2, c2, v.collect());
                }
                let out = |x: f64| Num(if logs { x.exp() } else { x });
                let mut v: Vec<Value> = fit.slopes.iter().rev().map(|x| out(*x)).collect();
                v.push(out(fit.intercept));
                if !self.flag(a, 3, false)? {
                    return Ok(Mat { f: 1, c: k + 1, v });
                }
                let exact = fit.residual == 0.;
                let deviation = if exact { 0. } else { (fit.residual / fit.df).sqrt() };
                v.extend(fit.errors.iter().rev().map(|e| Num(e * deviation)));
                v.push(if constant { Num(fit.error0 * deviation) } else { Error(ND) });
                let used = y.len() as f64 - fit.df - constant as u8 as f64;
                let all = fit.explained + fit.residual;
                let rows = [
                    [Num(if exact { 1. } else { fit.explained / all }), Num(deviation)],
                    [if exact { Error(NUM) } else { Num(fit.explained / used / (fit.residual / fit.df)) }, Num(fit.df)],
                    [Num(fit.explained), Num(fit.residual)],
                ];
                for r in rows {
                    v.extend(r);
                    v.extend((2..=k).map(|_| Error(ND)));
                }
                Ok(Mat { f: 5, c: k + 1, v })
            }
            "FOURIER" => {
                let (f, c, x) = self.numbers(&a[0])?;
                let by_columns = self.flag(a, 1, true)?;
                let (points, parts) = if by_columns { (f, c) } else { (c, f) };
                if parts > 2 {
                    return Err(VALUE);
                }
                fits(points * 24, 2)?;
                let part = |p: usize| -> Vec<f64> {
                    if p >= parts {
                        return vec![0.; points];
                    }
                    (0..points).map(|i| if by_columns { x[i * parts + p] } else { x[p * points + i] }).collect()
                };
                let (inverse, polar) = (self.flag(a, 2, false)?, self.flag(a, 3, false)?);
                let least = if Self::omitted(a, 4) { 0. } else { self.number(&self.eval(&a[4]))? };
                let (mut re, mut im) = (part(0), part(1));
                transform(&mut re, &mut im, inverse);
                let k = if inverse { points as f64 } else { 1. };
                let v = re.into_iter().zip(im).flat_map(|(x, y)| {
                    if !polar {
                        return [x / k, y / k];
                    }
                    let m = x.hypot(y);
                    if m < least { [0., 0.] } else { [m / k, y.atan2(x)] }
                });
                shape(points, 2, v.collect())
            }
            "EXPAND" => {
                let m = self.matrix(&a[0])?;
                let (f, c) = (self.count_of(a, 1)?.unwrap_or(m.f as f64), self.count_of(a, 2)?.unwrap_or(m.c as f64));
                if f < m.f as f64 || c < m.c as f64 {
                    return Err(VALUE);
                }
                let (f, c) = (f.min(1e7) as usize, c.min(1e7) as usize);
                fits(f, c)?;
                let pad = if a.len() > 3 { self.eval(&a[3]) } else { Error(ND) };
                Ok(Mat { f, c, v: (0..f * c).map(|i| if i / c < m.f && i % c < m.c { m.v[i / c * m.c + i % c].clone() } else { pad.clone() }).collect() })
            }
            "WRAPROWS" | "WRAPCOLS" => {
                let m = self.matrix(&a[0])?;
                if m.f > 1 && m.c > 1 {
                    return Err(VALUE);
                }
                let k = self.number(&self.eval(&a[1]))?.trunc();
                if k < 1. {
                    return Err(NUM);
                }
                let k = k.min(1e7) as usize;
                let lines = m.v.len().div_ceil(k);
                fits(lines, k)?;
                let pad = if a.len() > 2 { self.eval(&a[2]) } else { Error(ND) };
                let mut v = m.v;
                v.resize(lines * k, pad);
                let r = Mat { f: lines, c: k, v };
                Ok(if n == "WRAPROWS" { r } else { r.transposed() })
            }
            "TRIMRANGE" => {
                let m = self.matrix(&a[0])?;
                let mode = |i: usize| match self.count_of(a, i)?.unwrap_or(3.) {
                    x @ (0. | 1. | 2. | 3.) => Ok(x as u8),
                    _ => Err(VALUE),
                };
                let (rows, cols) = (mode(1)?, mode(2)?);
                let side = |mode: u8, total: usize, blank: &dyn Fn(usize) -> bool| {
                    let first = if mode & 1 == 1 { (0..total).find(|i| !blank(*i)).unwrap_or(total) } else { 0 };
                    let last = if mode & 2 == 2 { (0..total).rev().find(|i| !blank(*i)).map_or(0, |i| i + 1) } else { total };
                    (first, last)
                };
                let (f0, f1) = side(rows, m.f, &|i| m.row(i).iter().all(|x| *x == Empty));
                let (c0, c1) = side(cols, m.c, &|j| (0..m.f).all(|i| m.v[i * m.c + j] == Empty));
                if f0 >= f1 || c0 >= c1 {
                    return Err(REF);
                }
                Ok(Mat { f: f1 - f0, c: c1 - c0, v: (f0..f1).flat_map(|i| m.row(i)[c0..c1].to_vec()).collect() })
            }
            _ => Err(u8::MAX),
        })())
        .filter(|r| !matches!(r, Err(u8::MAX)))
    }
    /// Single results that come from arrays.
    pub(super) fn matrix_total(&self, n: &str, a: &[Expr]) -> Option<R> {
        Some((|| match n {
            "MDETERM" => {
                let (f, c, mut m) = self.numbers(&a[0])?;
                if f != c {
                    return Err(VALUE);
                }
                if f > MAX_SIDE {
                    self.doubt();
                    return Err(VALUE);
                }
                self.spend((f * f * f) as u64 / 64);
                let mut order: Vec<usize> = (0..f).collect();
                let r = lu(&mut m, f, &mut order).map_or(0., |s| (0..f).map(|i| m[i * f + i]).product::<f64>() * s);
                if r.is_finite() { Ok(Num(r)) } else { Err(NUM) }
            }
            "SERIESSUM" => {
                let v = |i: usize| self.number(&self.eval(&a[i]));
                let (x, p, step) = (v(0)?, v(1)?, v(2)?);
                let mut s = 0.;
                for (i, k) in self.nums(&a[3..])?.into_iter().enumerate() {
                    s += k * x.powf(p + step * i as f64);
                }
                if s.is_finite() { Ok(Num(s)) } else { Err(NUM) }
            }
            "PERCENTOF" => {
                let (x, y) = (sum(&self.nums(&a[..1])?), sum(&self.nums(&a[1..])?));
                if y == 0. { Err(DIV0) } else { Ok(Num(x / y)) }
            }
            "RAWSUBTRACT" => {
                // Without rounding away the noise of the subtraction, which is its reason to be.
                let v = a.iter().map(|e| self.number(&self.eval(e))).collect::<Result<Vec<_>, _>>()?;
                Ok(Num(v[1..].iter().fold(v[0], |s, x| s - x)))
            }
            "ARRAYTOTEXT" => {
                let m = self.matrix(&a[0])?;
                let strict = match self.count_of(a, 1)?.unwrap_or(0.) {
                    0. => false,
                    1. => true,
                    _ => return Err(VALUE),
                };
                let cv = ooxml::regional::current();
                let mut t = String::new();
                for (i, x) in m.v.iter().enumerate() {
                    match (i, strict) {
                        (0, _) => {}
                        (_, true) => t.push(if i % m.c == 0 { ';' } else { cv.column }),
                        _ => {
                            t.push(cv.separator);
                            t.push(' ');
                        }
                    }
                    match x {
                        Error(e) => t += crate::functions::error_local(*e as usize),
                        Txt(x) if strict => {
                            t.push('"');
                            t += &x.replace('"', "\"\"");
                            t.push('"');
                        }
                        x => t += &x.txt(),
                    }
                    if t.len() > 4 * MAX_TEXT {
                        return Err(VALUE);
                    }
                }
                Ok(self.text(if strict { format!("{{{t}}}") } else { t }))
            }
            _ => Err(u8::MAX),
        })())
        .filter(|r| *r != Err(u8::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fourier_of_any_length() {
        for n in [1usize, 2, 3, 5, 8, 12] {
            let x: Vec<f64> = (0..n).map(|i| (i * i % 7) as f64 - 2.).collect();
            let (mut re, mut im) = (x.clone(), vec![0.; n]);
            transform(&mut re, &mut im, false);
            for k in 0..n {
                let direct: f64 = (0..n).map(|i| x[i] * (2. * PI * (i * k) as f64 / n as f64).cos()).sum();
                assert!((re[k] - direct).abs() < 1e-12, "{n} {k}");
            }
            transform(&mut re, &mut im, true);
            assert!(re.iter().zip(&x).all(|(a, b)| (a / n as f64 - b).abs() < 1e-12));
        }
    }
    #[test]
    fn repeated_columns_do_not_break_the_fit() {
        let x = vec![1., 2., 3., 4., 6.];
        let y: Vec<f64> = x.iter().map(|v| 3. * v + 1.).collect();
        let f = regression(&[x.clone(), x.iter().map(|v| v * 2.).collect()], &y, true);
        assert!((f.slopes[0] - 3.).abs() < 1e-12 && f.slopes[1] == 0. && (f.intercept - 1.).abs() < 1e-12);
        assert_eq!((f.df, f.residual), (3., 0.));
    }
}
