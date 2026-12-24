//! Trend lines: finding them, and what is known about them.
use ooxml::chart::{Trend, TrendKind};
use ooxml::format::general;

/// A trend line that was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    kind: TrendKind,
    /// `a + b·x + c·x²…`; in the others, `a` and `b` of their own formula.
    pub coefficients: Vec<f64>,
    pub r2: f64,
}

/// Solves a small system, by elimination with the largest pivot.
fn solve(mut m: Vec<Vec<f64>>) -> Option<Vec<f64>> {
    let n = m.len();
    for i in 0..n {
        let p = (i..n).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs()))?;
        m.swap(i, p);
        if m[i][i].abs() < 1e-12 {
            return None;
        }
        for r in i + 1..n {
            let k = m[r][i] / m[i][i];
            for c in i..=n {
                let v = m[i][c];
                m[r][c] -= k * v;
            }
        }
    }
    let mut x = vec![0.; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|c| m[i][c] * x[c]).sum();
        x[i] = (m[i][n] - s) / m[i][i];
    }
    Some(x)
}

/// Least squares for a polynomial, passing through `fixed` at zero if asked.
fn polynomial(p: &[(f64, f64)], degree: usize, fixed: Option<f64>) -> Option<Vec<f64>> {
    // Around zero and of size one: the powers of big numbers (years, dates) lose all the digits.
    let mean = if fixed.is_some() { 0. } else { p.iter().map(|q| q.0).sum::<f64>() / p.len() as f64 };
    let size = p.iter().map(|q| (q.0 - mean).abs()).fold(0., f64::max);
    if size == 0. {
        return None;
    }
    let first = fixed.is_some() as usize;
    let k = degree + 1 - first;
    let mut m = vec![vec![0.; k + 1]; k];
    for (x, y) in p {
        let (x, y) = ((x - mean) / size, y - fixed.unwrap_or(0.));
        let w: Vec<f64> = (0..k).map(|i| x.powi((i + first) as i32)).collect();
        for i in 0..k {
            for j in 0..k {
                m[i][j] += w[i] * w[j];
            }
            m[i][k] += w[i] * y;
        }
    }
    let mut c = solve(m)?;
    if let Some(f) = fixed {
        c.insert(0, f);
    }
    // Back to the original numbers: each power of (x - mean) / size is opened up.
    let mut o = vec![0.; degree + 1];
    for (i, c) in c.iter().enumerate() {
        let mut binomial = 1.;
        for (j, o) in o.iter_mut().enumerate().take(i + 1) {
            *o += c / size.powi(i as i32) * binomial * (-mean).powi((i - j) as i32);
            binomial *= (i - j) as f64 / (j + 1) as f64;
        }
    }
    Some(o)
}

impl Fit {
    /// `None` if there is nothing to find: few points, or a logarithm of what has none.
    /// Moving averages are not a formula: see `moving`.
    pub fn new(t: &Trend, points: &[(f64, f64)]) -> Option<Fit> {
        let up = matches!(t.kind, TrendKind::Exp | TrendKind::Power);
        let logs = matches!(t.kind, TrendKind::Log | TrendKind::Power);
        let p: Vec<(f64, f64)> = points
            .iter()
            .filter(|p| p.0.is_finite() && p.1.is_finite() && (!up || p.1 > 0.) && (!logs || p.0 > 0.))
            .map(|p| (if logs { p.0.ln() } else { p.0 }, if up { p.1.ln() } else { p.1 }))
            .collect();
        let degree = match t.kind {
            TrendKind::Poly(n) => n.clamp(2, 6) as usize,
            TrendKind::Moving(_) | TrendKind::Mean => return None,
            _ => 1,
        };
        let fixed = match t.kind {
            TrendKind::Linear | TrendKind::Poly(_) => t.intercept,
            TrendKind::Exp => t.intercept.filter(|v| *v > 0.).map(f64::ln),
            _ => None,
        };
        if p.len() < degree + 1 - fixed.is_some() as usize || p.len() < 2 {
            return None;
        }
        let mut c = polynomial(&p, degree, fixed)?;
        let at = |x: f64| c.iter().rev().fold(0., |s, k| s * x + k);
        let mean = p.iter().map(|q| q.1).sum::<f64>() / p.len() as f64;
        let (mut left, mut all) = (0., 0.);
        for (x, y) in &p {
            left += (y - at(*x)).powi(2);
            all += (y - mean).powi(2);
        }
        let r2 = if all > 0. { (1. - left / all).clamp(0., 1.) } else { 1. };
        if up {
            c[0] = c[0].exp();
        }
        c.iter().all(|v| v.is_finite()).then_some(Fit { kind: t.kind, coefficients: c, r2 })
    }
    pub fn at(&self, x: f64) -> Option<f64> {
        let c = &self.coefficients;
        let y = match self.kind {
            TrendKind::Log => c[0] + c[1] * x.ln(),
            TrendKind::Exp => c[0] * (c[1] * x).exp(),
            TrendKind::Power => c[0] * x.powf(c[1]),
            _ => c.iter().rev().fold(0., |s, k| s * x + k),
        };
        y.is_finite().then_some(y)
    }
    /// As it is written on the chart.
    pub fn equation(&self) -> String {
        let c = &self.coefficients;
        let n = |v: f64| short(v).replace('-', "−");
        let sum = |v: f64| if v < 0. { format!(" − {}", short(-v)) } else { format!(" + {}", short(v)) };
        match self.kind {
            TrendKind::Log => format!("y = {}ln(x){}", n(c[1]), sum(c[0])),
            TrendKind::Exp => format!("y = {}e^({}x)", n(c[0]), n(c[1])),
            TrendKind::Power => format!("y = {}x^{}", n(c[0]), n(c[1])),
            _ => {
                let mut o = String::from("y = ");
                for (i, k) in c.iter().enumerate().rev() {
                    let first = i == c.len() - 1;
                    if i == 0 && *k == 0. && c.len() > 1 {
                        break;
                    }
                    o += &if first { n(*k) } else { sum(*k) };
                    match i {
                        0 => {}
                        1 => o.push('x'),
                        i => {
                            o.push('x');
                            o.push(['²', '³', '⁴', '⁵', '⁶'][(i - 2).min(4)]);
                        }
                    }
                }
                o
            }
        }
    }
    pub fn r2_text(&self) -> String {
        format!("R² = {}", short((self.r2 * 1e4).round() / 1e4))
    }
}
/// Four figures, enough to read.
fn short(v: f64) -> String {
    let m = v.abs();
    let k = if m >= 1e4 || m == 0. { 0 } else { (3 - m.log10().floor() as i32).clamp(0, 12) };
    let p = 10f64.powi(k);
    general((v * p).round() / p, 11)
}

/// Moving average: a point for each one that has enough before it.
pub fn moving(points: &[(f64, f64)], period: usize) -> Vec<(f64, f64)> {
    let period = period.max(2);
    let mut o = Vec::with_capacity(points.len());
    let mut sum = 0.;
    for (i, p) in points.iter().enumerate() {
        sum += p.1;
        if i >= period {
            sum -= points[i - period].1;
        }
        if i + 1 >= period {
            o.push((p.0, sum / period as f64));
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fit(kind: TrendKind, p: &[(f64, f64)]) -> Fit {
        Fit::new(&Trend::new(kind), p).unwrap()
    }
    fn near(a: &[f64], b: &[f64]) {
        assert!(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6 * b.abs().max(1.)), "{a:?} {b:?}");
    }
    #[test]
    fn known_values() {
        let on = |f: &dyn Fn(f64) -> f64| (1..=8).map(|i| (i as f64, f(i as f64))).collect::<Vec<_>>();
        near(&fit(TrendKind::Linear, &on(&|x| 2. * x + 3.)).coefficients, &[3., 2.]);
        near(&fit(TrendKind::Log, &on(&|x| 2. * x.ln() - 1.)).coefficients, &[-1., 2.]);
        near(&fit(TrendKind::Exp, &on(&|x| 2. * (0.3 * x).exp())).coefficients, &[2., 0.3]);
        near(&fit(TrendKind::Power, &on(&|x| 3. * x.powf(1.5))).coefficients, &[3., 1.5]);
        near(&fit(TrendKind::Poly(3), &on(&|x| x.powi(3) - 2. * x * x + 5.)).coefficients, &[5., 0., -2., 1.]);
        // A spreadsheet gives 0.6, 2.2 and 0.6 for these.
        let f = fit(TrendKind::Linear, &[(1., 2.), (2., 4.), (3., 5.), (4., 4.), (5., 5.)]);
        near(&f.coefficients, &[2.2, 0.6]);
        assert!((f.r2 - 0.6).abs() < 1e-9);
        // Years: far from zero.
        let f = fit(TrendKind::Poly(2), &(2000..2030).map(|y| (y as f64, (y as f64 - 2010.).powi(2))).collect::<Vec<_>>());
        assert!((f.at(2020.).unwrap() - 100.).abs() < 1e-3, "{f:?}");
        // Through a given point.
        let t = Trend { intercept: Some(0.), ..Trend::new(TrendKind::Linear) };
        near(&Fit::new(&t, &[(1., 2.), (2., 4.1), (3., 5.9)]).unwrap().coefficients, &[0., 1.992857142857]);
    }
    #[test]
    fn equations() {
        ooxml::regional::set_for_thread(ooxml::regional::Regional::from_code("en-US"));
        assert_eq!(fit(TrendKind::Linear, &[(1., 5.), (2., 3.), (3., 1.)]).equation(), "y = −2x + 7");
        let f = fit(TrendKind::Poly(2), &[(1., 1.), (2., 4.), (3., 9.), (4., 16.)]);
        assert!(f.equation().starts_with("y = 1x²"), "{}", f.equation());
        assert_eq!(f.r2_text(), "R² = 1");
    }
    #[test]
    fn without_a_line() {
        for k in [TrendKind::Linear, TrendKind::Log, TrendKind::Exp, TrendKind::Power, TrendKind::Poly(6)] {
            for p in [&[][..], &[(1., 1.)], &[(1., 1.), (1., 2.)], &[(f64::NAN, 1.), (2., f64::INFINITY)], &[(-1., -1.), (-2., -2.), (0., 0.)]] {
                if let Some(f) = Fit::new(&Trend::new(k), p) {
                    assert!(f.coefficients.iter().all(|c| c.is_finite()));
                }
            }
        }
        assert_eq!(moving(&[(1., 2.), (2., 4.), (3., 9.)], 2), [(2., 3.), (3., 6.5)]);
        assert!(moving(&[(1., 2.)], 5).is_empty());
    }
}
