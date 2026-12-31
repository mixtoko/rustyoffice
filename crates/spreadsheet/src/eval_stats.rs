//! Distributions, their inverses and hypothesis tests.
use super::more::{ln_gamma, normal, normal_inv};
use super::*;
use std::f64::consts::PI;

/// Gamma function; not finite at zero and the negative integers.
pub(super) fn gamma(x: f64) -> f64 {
    if x <= 0. && x.fract() == 0. {
        return f64::NAN;
    }
    if x.fract() == 0. && x <= 171. {
        return (1..x as u32).map(f64::from).product();
    }
    let y = ln_gamma(x).exp();
    if x < 0. && (x.floor() as i64) % 2 != 0 { -y } else { y }
}
fn ln_beta(a: f64, b: f64) -> f64 {
    let (a, b) = (a.min(b), a.max(b));
    if b > LARGE {
        // The two big logarithms have hardly any digits left once one is taken from the other.
        let bigger = (b - 0.5) * (a / b).ln_1p() + a * (a + b).ln() - a + (1. / (a + b) - 1. / b) / 12.;
        return ln_gamma(a) - bigger;
    }
    ln_gamma(a) + ln_gamma(b) - ln_gamma(a + b)
}
const STEPS: usize = 400_000;
/// Above this the fractions and series take thousands of steps, and the normal distribution with its first
/// correction is as good as they are.
const LARGE: f64 = 1e6;
/// `t - ln(1 + t)`, also for a small `t`.
fn phi(t: f64) -> f64 {
    if t.abs() > 0.1 {
        return t - t.ln_1p();
    }
    let (mut p, mut s) = (t, 0.);
    for k in 2..20 {
        p *= -t;
        s -= p / k as f64;
    }
    s
}
/// Both tails of a distribution that is almost a normal one: `e` is minus the exponent of its density, `g` how
/// many deviations it is from the mean, and `mean` the correction there.
fn by_normal(e: f64, g: f64, mean: f64) -> (f64, f64) {
    if e > 1000. {
        return if g < 0. { (0., 1.) } else { (1., 0.) };
    }
    let s = (2. * e).sqrt().copysign(g);
    let more = (-e).exp() / (2. * PI).sqrt() * if s.abs() < 1e-5 { mean } else { 1. / s - 1. / g };
    ((normal(s) + more).clamp(0., 1.), (normal(-s) - more).clamp(0., 1.))
}
/// Degrees of freedom, and what gives its shape to a distribution: with more, those steps are not enough. Excel does
/// not take more degrees either.
const MOST: f64 = 1e10;
/// Regularized incomplete beta function, by its continued fraction.
pub(super) fn beta_cdf(x: f64, a: f64, b: f64) -> f64 {
    if x <= 0. {
        return 0.;
    }
    if x >= 1. {
        return 1.;
    }
    if a.min(b) > LARGE {
        let (x0, y0) = (1. / (1. + b / a), 1. / (1. + a / b));
        let (u, v) = ((x - x0) / x0, (x0 - x) / y0);
        return by_normal(a * phi(u) + b * phi(v), u * a.sqrt() / y0.sqrt(), (y0 - x0) / (3. * a.sqrt() * y0.sqrt())).0;
    }
    let front = (a * x.ln() + b * (-x).ln_1p() - ln_beta(a, b)).exp();
    if x < (a + 1.) / (a + b + 2.) { front * beta_fraction(x, a, b) / a } else { 1. - front * beta_fraction(1. - x, b, a) / b }
}
fn beta_fraction(x: f64, a: f64, b: f64) -> f64 {
    let tiny = |v: f64| if v.abs() < 1e-300 { 1e-300 } else { v };
    let (mut c, mut d) = (1., 1. / tiny(1. - (a + b) * x / (a + 1.)));
    let mut h = d;
    for m in 1..STEPS {
        let m = m as f64;
        let k = m * (b - m) * x / ((a + 2. * m - 1.) * (a + 2. * m));
        d = 1. / tiny(1. + k * d);
        c = tiny(1. + k / c);
        h *= d * c;
        let k = -(a + m) * (a + b + m) * x / ((a + 2. * m) * (a + 2. * m + 1.));
        d = 1. / tiny(1. + k * d);
        c = tiny(1. + k / c);
        h *= d * c;
        // Also when it is no longer a number.
        if !((d * c - 1.).abs() >= 1e-15) {
            break;
        }
    }
    h
}
fn beta_pdf(x: f64, a: f64, b: f64) -> f64 {
    if x == 0. || x == 1. {
        let e = if x == 0. { a } else { b };
        return if e < 1. { f64::INFINITY } else if e == 1. { a * b } else { 0. };
    }
    ((a - 1.) * x.ln() + (b - 1.) * (-x).ln_1p() - ln_beta(a, b)).exp()
}
/// Lower and upper regularized incomplete gamma functions.
pub(super) fn gamma_pq(a: f64, x: f64) -> (f64, f64) {
    if x <= 0. {
        return (0., 1.);
    }
    if a > LARGE {
        let u = (x - a) / a;
        return by_normal(a * phi(u), u * a.sqrt(), 1. / (3. * a.sqrt()));
    }
    let front = (a * x.ln() - x - ln_gamma(a)).exp();
    if x < a + 1. {
        let (mut t, mut s, mut k) = (1. / a, 1. / a, a);
        for _ in 0..STEPS {
            k += 1.;
            t *= x / k;
            s += t;
            if !(t >= s * 1e-17) {
                break;
            }
        }
        let p = (s * front).min(1.);
        return (p, 1. - p);
    }
    let mut b = x + 1. - a;
    let (mut c, mut d) = (1e300, 1. / b);
    let mut h = d;
    for i in 1..STEPS {
        let i = i as f64;
        let k = -i * (i - a);
        b += 2.;
        d = 1. / (k * d + b);
        c = b + k / c;
        h *= d * c;
        if !((d * c - 1.).abs() >= 1e-15) {
            break;
        }
    }
    let q = (front * h).min(1.);
    (1. - q, q)
}
/// Where an increasing function is zero, between `lo` and `hi`, down to the last digit;
/// `hi` grows as needed when `grows`.
fn solve(f: &dyn Fn(f64) -> f64, mut lo: f64, mut hi: f64, grows: bool) -> Result<f64, u8> {
    if grows {
        let mut n = 0;
        while f(hi) < 0. {
            (lo, hi) = (hi, hi * 2.);
            n += 1;
            if n > 1000 {
                return Err(NUM);
            }
        }
    }
    let (mut a, mut b) = (f(lo), f(hi));
    for i in 0..400 {
        // Halving, and two out of three times the secant, which gets there much sooner.
        let mut m = if i % 3 == 0 || !a.is_finite() || !b.is_finite() { lo + (hi - lo) / 2. } else { lo - a * (hi - lo) / (b - a) };
        if !(m > lo && m < hi) {
            m = lo + (hi - lo) / 2.;
        }
        // Next to zero, halving would take a thousand steps.
        if i > 60 && lo == 0. {
            m = hi * 1e-8;
        }
        if m <= lo || m >= hi || hi - lo <= 1e-15 * hi.abs() {
            break;
        }
        let y = f(m);
        if y.is_nan() {
            return Err(NUM);
        }
        if y == 0. {
            return Ok(m);
        }
        if y < 0. { (lo, a) = (m, y) } else { (hi, b) = (m, y) }
    }
    Ok(if a.abs() < b.abs() { lo } else { hi })
}
/// Right tail of the F distribution.
fn f_tail(x: f64, a: f64, b: f64) -> f64 {
    beta_cdf(b / (b + a * x), b / 2., a / 2.)
}
/// Both tails of Student's t.
fn t_tails(t: f64, df: f64) -> f64 {
    if df > 1e6 {
        // Almost a normal one, where the fraction would need too many steps.
        let z = t.abs() * (1. - 1. / (4. * df)) / (1. + t * t / (2. * df)).sqrt();
        return super::more::erfc(z / 2f64.sqrt());
    }
    beta_cdf(df / (df + t * t), df / 2., 0.5)
}
/// The `t` with that much in both tails together.
pub(super) fn t_inverse(p: f64, df: f64) -> Result<f64, u8> {
    if p >= 1. {
        return Ok(0.);
    }
    solve(&|t| p - t_tails(t, df), 0., 1., true)
}
fn chi_tail(x: f64, df: f64) -> f64 {
    gamma_pq(df / 2., x / 2.).1
}
fn density(z: f64) -> f64 {
    (-z * z / 2.).exp() / (2. * PI).sqrt()
}
fn ln_choose(n: f64, k: f64) -> f64 {
    ln_gamma(n + 1.) - ln_gamma(k + 1.) - ln_gamma(n - k + 1.)
}
fn binomial(k: f64, n: f64, p: f64) -> f64 {
    if p == 0. || p == 1. {
        return ((p == 1.) == (k == n) && (p == 1. || k == 0.)) as u8 as f64;
    }
    // Small ones, by products: exact to the last digits.
    if n <= 1000. {
        let j = k.min(n - k);
        let c = (1..=j as u64).fold(1., |a, i| a * (n - j + i as f64) / i as f64);
        let r = c * p.powf(k) * (1. - p).powf(n - k);
        if r.is_finite() && r > 0. {
            return r;
        }
    }
    (ln_choose(n, k) + k * p.ln() + (n - k) * (-p).ln_1p()).exp()
}
/// At most `k` successes.
pub(super) fn binomial_cdf(k: f64, n: f64, p: f64) -> f64 {
    if k < 0. {
        0.
    } else if k >= n {
        1.
    } else {
        beta_cdf(1. - p, n - k, k + 1.)
    }
}
/// Mean and variance of a sample, with how many there are.
fn moments(x: &[f64]) -> (f64, f64, f64) {
    let k = x.len() as f64;
    let m = sum(x) / k;
    (k, m, sum(&x.iter().map(|v| (v - m) * (v - m)).collect::<Vec<_>>()) / (k - 1.))
}

impl<'a> Ctx<'a> {
    /// Distributions; `None` if the function is not one of them.
    pub(super) fn stats_scalar(&self, n: &str, v: &[Value]) -> Option<R> {
        let num = |i: usize| self.number(v.get(i).unwrap_or(&Empty));
        let whole = |i: usize| num(i).map(|x| (x * (1. + f64::EPSILON)).floor());
        let opt = |i: usize, d: f64| if v.len() > i && v[i] != Empty { num(i) } else { Ok(d) };
        let given = |i: usize, d: f64| if v.len() > i { num(i) } else { Ok(d) };
        let yes = |i: usize, d: bool| match v.get(i) {
            None => Ok(d),
            Some(Empty) => Ok(false),
            Some(x) => truth(x),
        };
        let o = |x: f64| if x.is_finite() { Ok(Num(x)) } else { Err(NUM) };
        let check = |ok: bool| if ok { Ok(()) } else { Err(NUM) };
        Some((|| match n {
            "GAMMA" => o(gamma(num(0)?)),
            "GAMMALN" | "GAMMALN.PRECISE" => {
                let x = num(0)?;
                check(x > 0.)?;
                o(ln_gamma(x))
            }
            "GAUSS" => {
                let z = num(0)?;
                // The series keeps the digits that subtracting a half would lose.
                if z.abs() < 0.5 {
                    let (mut t, mut s, mut k) = (z, z, 0.);
                    while t.abs() > 1e-18 * s.abs() {
                        k += 1.;
                        t *= -z * z / (2. * k);
                        s += t / (2. * k + 1.);
                    }
                    return o(s / (2. * PI).sqrt());
                }
                o(normal(z) - 0.5)
            }
            "PHI" => o(density(num(0)?)),
            "FISHER" => {
                let x = num(0)?;
                check(x.abs() < 1.)?;
                o(x.atanh())
            }
            "FISHERINV" => o(num(0)?.tanh()),
            "BETADIST" | "BETA.DIST" => {
                let (x, a, b) = (num(0)?, num(1)?, num(2)?);
                let new = n == "BETA.DIST";
                let (lo, hi, cumulative) = if new { (opt(4, 0.)?, opt(5, 1.)?, yes(3, true)?) } else { (opt(3, 0.)?, opt(4, 1.)?, yes(5, true)?) };
                check(a > 0. && b > 0. && a.max(b) <= MOST && hi > lo)?;
                if x < lo || x > hi {
                    check(!new)?;
                    return o((cumulative && x > hi) as u8 as f64);
                }
                let z = (x - lo) / (hi - lo);
                o(if cumulative { beta_cdf(z, a, b) } else { beta_pdf(z, a, b) / (hi - lo) })
            }
            "BETAINV" | "BETA.INV" => {
                let (p, a, b, lo, hi) = (num(0)?, num(1)?, num(2)?, opt(3, 0.)?, opt(4, 1.)?);
                check((0. ..=1.).contains(&p) && a > 0. && b > 0. && a.max(b) <= MOST && hi > lo)?;
                o(lo + (hi - lo) * if p == 0. || p == 1. { p } else { solve(&|x| beta_cdf(x, a, b) - p, 0., 1., false)? })
            }
            "GAMMADIST" | "GAMMA.DIST" => {
                let (x, a, b) = (num(0)?, num(1)?, num(2)?);
                check(a > 0. && a <= MOST && b > 0. && (x >= 0. || n == "GAMMADIST"))?;
                if yes(3, true)? {
                    return o(gamma_pq(a, x / b).0);
                }
                if x < 0. {
                    return o(0.);
                }
                if x == 0. {
                    return o(if a < 1. { f64::INFINITY } else if a == 1. { 1. / b } else { 0. });
                }
                o(((a - 1.) * (x / b).ln() - x / b - ln_gamma(a)).exp() / b)
            }
            "GAMMAINV" | "GAMMA.INV" => {
                let (p, a, b) = (num(0)?, num(1)?, num(2)?);
                check(a > 0. && a <= MOST && b > 0. && (0. ..1.).contains(&p))?;
                if p == 0. { o(0.) } else { o(b * solve(&|x| gamma_pq(a, x).0 - p, 0., a, true)?) }
            }
            "CHIDIST" | "CHISQ.DIST.RT" => {
                let (x, k) = (num(0)?, whole(1)?);
                check((1. ..=MOST).contains(&k) && (x >= 0. || n == "CHIDIST"))?;
                o(chi_tail(x, k))
            }
            "CHISQDIST" | "CHISQ.DIST" => {
                let (x, k) = (num(0)?, whole(1)?);
                check((1. ..=MOST).contains(&k) && (x >= 0. || n == "CHISQDIST"))?;
                if yes(2, true)? {
                    return o(gamma_pq(k / 2., x / 2.).0);
                }
                if x <= 0. {
                    return o(if x < 0. || k > 2. { 0. } else if k == 2. { 0.5 } else { return if n == "CHISQDIST" { o(0.) } else { Err(NUM) } });
                }
                o(((k / 2. - 1.) * (x / 2.).ln() - x / 2. - ln_gamma(k / 2.)).exp() / 2.)
            }
            "CHIINV" | "CHISQ.INV.RT" => {
                let (p, k) = (num(0)?, whole(1)?);
                check((1. ..=MOST).contains(&k) && p > 0. && p <= 1.)?;
                if p == 1. { o(0.) } else { o(solve(&|x| p - chi_tail(x, k), 0., k, true)?) }
            }
            "CHISQINV" | "CHISQ.INV" => {
                let (p, k) = (num(0)?, whole(1)?);
                check((1. ..=MOST).contains(&k) && (0. ..1.).contains(&p))?;
                if p == 0. { o(0.) } else { o(solve(&|x| gamma_pq(k / 2., x / 2.).0 - p, 0., k, true)?) }
            }
            "FDIST" | "F.DIST.RT" | "F.DIST" => {
                let (x, a, b) = (num(0)?, whole(1)?, whole(2)?);
                check(x >= 0. && (1. ..1e10).contains(&a) && (1. ..1e10).contains(&b))?;
                if n != "F.DIST" {
                    return o(f_tail(x, a, b));
                }
                if yes(3, true)? {
                    return o(beta_cdf(a * x / (a * x + b), a / 2., b / 2.));
                }
                if x == 0. {
                    return o(if a == 2. { 1. } else if a > 2. { 0. } else { f64::INFINITY });
                }
                o((a / 2. * (a / b).ln() + (a / 2. - 1.) * x.ln() - (a + b) / 2. * (a * x / b).ln_1p() - ln_beta(a / 2., b / 2.)).exp())
            }
            "FINV" | "F.INV.RT" | "F.INV" => {
                let (p, a, b) = (num(0)?, whole(1)?, whole(2)?);
                check(p > 0. && p <= 1. && (1. ..1e10).contains(&a) && (1. ..1e10).contains(&b))?;
                if n == "F.INV" {
                    check(p < 1.)?;
                    return o(solve(&|x| beta_cdf(a * x / (a * x + b), a / 2., b / 2.) - p, 0., 1., true)?);
                }
                if p == 1. { o(0.) } else { o(solve(&|x| p - f_tail(x, a, b), 0., 1., true)?) }
            }
            "TDIST" => {
                let (t, k, tails) = (num(0)?, whole(1)?, whole(2)?);
                check(k >= 1. && t >= 0. && (tails == 1. || tails == 2.))?;
                o(t_tails(t, k) * tails / 2.)
            }
            "T.DIST.2T" | "T.DIST.RT" | "T.DIST" => {
                let (t, k) = (num(0)?, whole(1)?);
                check(k >= 1. && (t >= 0. || n != "T.DIST.2T"))?;
                let both = t_tails(t, k);
                o(match n {
                    "T.DIST.2T" => both,
                    "T.DIST.RT" => if t < 0. { 1. - both / 2. } else { both / 2. },
                    _ if yes(2, true)? => if t < 0. { both / 2. } else { 1. - both / 2. },
                    _ => (-(k + 1.) / 2. * (t * t / k).ln_1p() - ln_beta(0.5, k / 2.)).exp() / k.sqrt(),
                })
            }
            "TINV" | "T.INV.2T" | "T.INV" => {
                let (p, k) = (num(0)?, whole(1)?);
                check(k >= 1. && p > 0. && p <= 1. && (n != "T.INV" || p < 1.))?;
                if n != "T.INV" {
                    return o(t_inverse(p, k)?);
                }
                o(if p < 0.5 { -t_inverse(2. * p, k)? } else { t_inverse(2. * (1. - p), k)? })
            }
            "CONFIDENCE.T" => {
                let (a, s, k) = (num(0)?, num(1)?, whole(2)?);
                check(a > 0. && a < 1. && s > 0. && k >= 1.)?;
                if k == 1. { Err(DIV0) } else { o(s * t_inverse(a, k - 1.)? / k.sqrt()) }
            }
            "LOGNORMDIST" | "LOGNORM.DIST" => {
                let (x, m, s) = (num(0)?, given(1, 0.)?, given(2, 1.)?);
                let cumulative = yes(3, true)?;
                check(s > 0.)?;
                if x <= 0. {
                    return if cumulative { o(0.) } else { Err(NUM) };
                }
                let z = (x.ln() - m) / s;
                o(if cumulative { normal(z) } else { density(z) / s / x })
            }
            "LOGINV" | "LOGNORM.INV" => {
                // An empty deviation is 0, and there is none.
                let (p, m, s) = (num(0)?, opt(1, 0.)?, if v.len() > 2 { num(2)? } else { 1. });
                check(s > 0. && p > 0. && p < 1.)?;
                o((m + s * normal_inv(p)).exp())
            }
            "WEIBULL" | "WEIBULL.DIST" => {
                let (x, a, b) = (num(0)?, num(1)?, num(2)?);
                check(a > 0. && b > 0. && x >= 0.)?;
                let e = (x / b).powf(a);
                o(if yes(3, true)? { -(-e).exp_m1() } else { a / b.powf(a) * x.powf(a - 1.) * (-e).exp() })
            }
            "BINOM.DIST.RANGE" => {
                let (t, p, a) = (whole(0)?, num(1)?, whole(2)?);
                let b = if v.len() > 3 { whole(3)? } else { a };
                check((0. ..=1.).contains(&p) && 0. <= a && a <= b && b <= t)?;
                if b - a <= 1000. {
                    return o(sum(&(0..=(b - a) as u64).map(|i| binomial(a + i as f64, t, p)).collect::<Vec<_>>()));
                }
                o(binomial_cdf(b, t, p) - binomial_cdf(a - 1., t, p))
            }
            "CRITBINOM" | "BINOM.INV" => {
                let (t, p, al) = (whole(0)?, num(1)?, num(2)?);
                // Above 2^53 whole numbers have gaps, and the search would never end.
                check((0. ..=9e15).contains(&t) && (0. ..=1.).contains(&p) && (0. ..=1.).contains(&al))?;
                if al == 0. || p == 0. {
                    return o(0.);
                }
                if al == 1. || p == 1. {
                    return o(t);
                }
                let (mut lo, mut hi) = (0., t);
                // What the probability misses in its last digits is not a success more.
                let al = al * (1. - 1e-13);
                while lo < hi {
                    let m = ((lo + hi) / 2f64).floor();
                    if binomial_cdf(m, t, p) >= al { hi = m } else { lo = m + 1. }
                }
                o(lo)
            }
            "NEGBINOMDIST" | "NEGBINOM.DIST" => {
                let (f, s, p) = (whole(0)?, whole(1)?, num(2)?);
                check((0. ..=1.).contains(&p) && if n == "NEGBINOMDIST" { f + s > 1. } else { s >= 1. && f >= 0. })?;
                if n == "NEGBINOM.DIST" && yes(3, true)? {
                    return o(beta_cdf(p, s, f + 1.));
                }
                if f <= 100_000. {
                    let r = (0..f.max(0.) as u64).fold(p.powf(s), |a, i| a * (i as f64 + s) / (i as f64 + 1.) * (1. - p));
                    if r > 0. {
                        return o(r);
                    }
                }
                o((ln_choose(f + s - 1., f) + s * p.ln() + f * (-p).ln_1p()).exp())
            }
            "HYPGEOMDIST" | "HYPGEOM.DIST" => {
                let (x, s, m, t) = (whole(0)?, whole(1)?, whole(2)?, whole(3)?);
                check(x >= 0. && x <= s && s <= t && m <= t && m >= 0.)?;
                let f = |i: f64| {
                    if i > m || s - i > t - m {
                        return 0.;
                    }
                    if t <= 1000. {
                        // Products in pairs, so that nothing overflows.
                        let r = (0..s as u64).fold(1., |a, j| {
                            let j = j as f64;
                            a * if j < i { (m - j) * (s - j) / ((i - j) * (t - j)) } else { (t - m - (j - i)) / (t - j) }
                        });
                        if r > 0. && r.is_finite() {
                            return r;
                        }
                    }
                    (ln_choose(m, i) + ln_choose(t - m, s - i) - ln_choose(t, s)).exp()
                };
                if !yes(4, false)? {
                    return o(f(x));
                }
                let from = (s + m - t).max(0.);
                if x < from {
                    return o(0.);
                }
                if x - from <= 1000. {
                    return o(sum(&(0..=(x - from) as u64).map(|i| f(from + i as f64)).collect::<Vec<_>>()).min(1.));
                }
                // From the likeliest one to both sides, each out of the one before, until they add nothing.
                let top = ((s + 1.) * ((m + 1.) / (t + 2.))).floor().clamp(from, x);
                let one = f(top);
                let (mut all, mut steps) = (one, 0u32);
                for up in [false, true] {
                    let (mut i, mut p) = (top, one);
                    while if up { i < x } else { i > from } {
                        p *= if up { (m - i) / (i + 1.) * (s - i) / (t - m - s + i + 1.) } else { i / (m - i + 1.) * (t - m - s + i) / (s - i + 1.) };
                        i += if up { 1. } else { -1. };
                        all += p;
                        steps += 1;
                        if !(p > all * 1e-18) {
                            break;
                        }
                        if steps > 10_000_000 {
                            self.doubt();
                            return Err(NUM);
                        }
                    }
                }
                o(all.min(1.))
            }
            _ => Err(u8::MAX),
        })())
        .filter(|r| *r != Err(u8::MAX))
    }

    /// Tests and the rest that work on whole lists.
    pub(super) fn stats_ranges(&self, n: &str, a: &[Expr]) -> Option<R> {
        let num = |i: usize| self.number(&self.eval(&a[i]));
        let list = |i: usize| self.nums(&a[i..i + 1]);
        Some((|| {
            Ok(Num(match n {
                "Z.TEST" | "ZTEST" => {
                    let (x, mu) = (list(0)?, num(1)?);
                    let sigma = if a.len() > 2 { Some(num(2)?) } else { None };
                    if sigma.is_some_and(|s| s <= 0.) {
                        return Err(NUM);
                    }
                    let (k, m, var) = moments(&x);
                    let s = sigma.unwrap_or(var.sqrt());
                    if k < 2. || s == 0. {
                        return Err(DIV0);
                    }
                    normal((mu - m) * k.sqrt() / s)
                }
                "T.TEST" | "TTEST" => {
                    let (tails, kind) = (num(2)?.floor(), num(3)?.floor());
                    if tails != 1. && tails != 2. || !(1. ..=3.).contains(&kind) {
                        return Err(NUM);
                    }
                    let (t, df) = if kind == 1. {
                        let d: Vec<f64> = self.even_pages(&a[0], &a[1])?.iter().map(|(x, y)| x - y).collect();
                        let (k, m, var) = moments(&d);
                        if k < 2. || var == 0. {
                            return Err(DIV0);
                        }
                        (m.abs() * (k / var).sqrt(), k - 1.)
                    } else {
                        let ((k1, m1, v1), (k2, m2, v2)) = (moments(&list(0)?), moments(&list(1)?));
                        if k1 < 2. || k2 < 2. || v1 + v2 == 0. {
                            return Err(DIV0);
                        }
                        if kind == 2. {
                            let s = ((k1 - 1.) * v1 + (k2 - 1.) * v2) / (k1 + k2 - 2.);
                            ((m1 - m2).abs() / (s * (1. / k1 + 1. / k2)).sqrt(), k1 + k2 - 2.)
                        } else {
                            let (s1, s2) = (v1 / k1, v2 / k2);
                            let c = s1 / (s1 + s2);
                            ((m1 - m2).abs() / (s1 + s2).sqrt(), 1. / (c * c / (k1 - 1.) + (1. - c) * (1. - c) / (k2 - 1.)))
                        }
                    };
                    t_tails(t, df) * tails / 2.
                }
                "F.TEST" | "FTEST" => {
                    let ((k1, _, v1), (k2, _, v2)) = (moments(&list(0)?), moments(&list(1)?));
                    if k1 < 2. || k2 < 2. || v1 == 0. || v2 == 0. {
                        return Err(DIV0);
                    }
                    let (x, a, b) = if v1 > v2 { (v1 / v2, k1 - 1., k2 - 1.) } else { (v2 / v1, k2 - 1., k1 - 1.) };
                    let q = f_tail(x, a, b);
                    2. * q.min(1. - q)
                }
                "CHISQ.TEST" | "CHITEST" => {
                    let (p, q) = (self.unfailed(&a[0])?, self.unfailed(&a[1])?);
                    if (p.f, p.c) != (q.f, q.c) || p.v.len() == 1 {
                        return Err(ND);
                    }
                    let mut s = vec![];
                    for pair in p.v.iter().zip(&q.v) {
                        match pair {
                            (Error(e), _) | (_, Error(e)) => return Err(*e),
                            (Num(_), Num(0.)) => return Err(DIV0),
                            (Num(x), Num(e)) => s.push((x - e) * (x - e) / e),
                            _ => {}
                        }
                    }
                    if s.is_empty() {
                        return Err(NUM);
                    }
                    let df = if p.f == 1 || p.c == 1 { p.v.len() - 1 } else { (p.f - 1) * (p.c - 1) };
                    chi_tail(sum(&s), df as f64)
                }
                "PROB" => {
                    let v = self.even_pages(&a[0], &a[1])?;
                    let lo = num(2)?;
                    let hi = if a.len() > 3 { num(3)? } else { lo };
                    let (lo, hi) = (lo.min(hi), lo.max(hi));
                    if v.iter().any(|p| !(0. ..=1.).contains(&p.1)) || (sum(&v.iter().map(|p| p.1).collect::<Vec<_>>()) - 1.).abs() > 1e-7 {
                        return Err(NUM);
                    }
                    sum(&v.iter().filter(|p| p.0 >= lo && p.0 <= hi).map(|p| p.1).collect::<Vec<_>>())
                }
                "SKEW.P" => {
                    let x = self.nums(a)?;
                    let (k, m, var) = moments(&x);
                    if k < 3. || var == 0. {
                        return Err(DIV0);
                    }
                    let s = (var * (k - 1.) / k).sqrt();
                    x.iter().map(|v| ((v - m) / s).powi(3)).sum::<f64>() / k
                }
                _ => return Err(u8::MAX),
            }))
        })())
        .filter(|r| *r != Err(u8::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() <= by * b.abs(), "{a} {b}");
    }
    /// Just above the limit and just below, the two ways of working it out say the same.
    #[test]
    fn large_ones_go_on_as_the_others() {
        let step = |f: &dyn Fn(f64) -> f64| {
            let (a, b) = (LARGE * (1. - 1e-9), LARGE * (1. + 1e-9));
            near(f(a), f(b), 1e-6);
            assert!(f(a) > 0. && f(a) < 1.);
        };
        for z in [-4., -1., -1e-3, 0., 0.5, 3.] {
            step(&|a| gamma_pq(a, a + z * a.sqrt()).0);
            step(&|a| gamma_pq(a, a + z * a.sqrt()).1);
            for k in [1., 3., 1e4] {
                step(&|a| beta_cdf((1. + z * (k / (1. + k) / a).sqrt()) / (1. + k), a, k * a));
                step(&|a| beta_cdf((k + z * (k / (1. + k) / a).sqrt()) / (1. + k), k * a, a));
            }
        }
        near(ln_beta(3., LARGE + 1.), (2f64 / (LARGE + 1.) / (LARGE + 2.) / (LARGE + 3.)).ln(), 1e-14);
        near(ln_beta(3., LARGE - 1.), (2f64 / (LARGE - 1.) / LARGE / (LARGE + 1.)).ln(), 1e-9);
        for t in [0.0999, -0.0999, 1e-3] {
            near(phi(t), t - t.ln_1p(), 1e-10);
        }
    }
}
