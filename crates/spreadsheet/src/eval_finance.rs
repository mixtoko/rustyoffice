//! Bonds, treasury bills and depreciation by the French system.
use super::*;

/// Dates of a calculation with one of the day count bases.
#[derive(Clone, Copy)]
struct Days {
    f1904: bool,
    basis: i64,
}
impl Days {
    fn thirty(&self) -> bool {
        matches!(self.basis, 0 | 4)
    }
    fn ymd(&self, d: i64) -> (i64, i64, i64) {
        let (y, m, d, _) = date(d, self.f1904);
        (y, m as i64, d as i64)
    }
    fn is_last(&self, d: i64) -> bool {
        date(d, self.f1904).1 != date(d + 1, self.f1904).1
    }
    /// Days between two dates; `coupon`, by the rules of coupon periods.
    fn between(&self, a: i64, b: i64) -> f64 {
        if !self.thirty() {
            return (b - a) as f64;
        }
        let ((y1, m1, mut d1), (y2, m2, mut d2)) = (self.ymd(a), self.ymd(b));
        if self.basis == 4 {
            (d1, d2) = (d1.min(30), d2.min(30));
        } else {
            let feb = m1 == 2 && self.is_last(a);
            if feb && m2 == 2 && self.is_last(b) {
                d2 = 30;
            }
            if feb || d1 == 31 {
                d1 = 30;
            }
            if d2 == 31 && d1 == 30 {
                d2 = 30;
            }
        }
        ((y2 - y1) * 360 + (m2 - m1) * 30 + d2 - d1) as f64
    }
    /// Fraction of a year, as YEARFRAC.
    fn fraction(&self, c: &Ctx, a: i64, b: i64) -> Result<f64, u8> {
        c.number(&c.scale_cmd("YEARFRAC", &[Num(a as f64), Num(b as f64), Num(self.basis as f64)]))
    }
    /// Days of a year, for interest without compounding: the basis decides, or the first year.
    fn year(&self, a: i64) -> f64 {
        match self.basis {
            1 => {
                let y = self.ymd(a).0;
                365. + (y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) as u8 as f64
            }
            3 => 365.,
            _ => 360.,
        }
    }
    fn simple(&self, a: i64, b: i64) -> f64 {
        self.between(a, b) / self.year(a)
    }
    /// `d` moved by months; the end of a month stays at the end.
    fn shift(&self, d: i64, months: i64, last: bool) -> Result<i64, u8> {
        let (y, m, day) = self.ymd(d);
        let k = y * 12 + m - 1 + months;
        let (y, m) = (k.div_euclid(12), k.rem_euclid(12) as u32 + 1);
        let day = if last { 31 } else { day };
        (0..4).find_map(|r| series(y, m, (day - r) as u32, self.f1904)).map(|x| x as i64).ok_or(NUM)
    }
}
/// A bond: settlement, maturity, coupons per year and the coupon dates around settlement.
struct Bond {
    d: Days,
    settle: i64,
    freq: f64,
    /// Coupons still to be paid.
    count: f64,
    previous: i64,
    next: i64,
}
impl Bond {
    fn new(d: Days, settle: i64, maturity: i64, freq: f64) -> Result<Bond, u8> {
        if settle >= maturity || !matches!(freq as i64, 1 | 2 | 4) {
            return Err(NUM);
        }
        let step = 12 / freq as i64;
        let last = d.is_last(maturity);
        let ((y1, m1, _), (y2, m2, _)) = (d.ymd(settle), d.ymd(maturity));
        let mut k = ((y2 - y1) * 12 + m2 - m1) / step;
        // In the month of settlement or up to a period after it: to the last coupon not after settlement.
        while d.shift(maturity, -k * step, last)? > settle {
            k += 1;
        }
        let previous = d.shift(maturity, -k * step, last)?;
        let next = d.shift(maturity, -(k - 1) * step, last)?;
        // `k` may have been one too few to begin with.
        if next <= settle {
            return Err(NUM);
        }
        Ok(Bond { d, settle, freq, count: k as f64, previous, next })
    }
    fn days(&self) -> f64 {
        match self.d.basis {
            1 => (self.next - self.previous) as f64,
            3 => 365. / self.freq,
            _ => 360. / self.freq,
        }
    }
    fn days_before(&self) -> f64 {
        self.d.between(self.previous, self.settle)
    }
    fn days_after(&self) -> f64 {
        if self.d.thirty() { self.days() - self.days_before() } else { (self.next - self.settle) as f64 }
    }
    fn price(&self, rate: f64, yld: f64, redemption: f64) -> f64 {
        let e = self.days();
        let after = self.days_after() / e;
        let c = 100. * rate / self.freq;
        let q = 1. + yld / self.freq;
        let accrued = c * self.days_before() / e;
        let coupons = if yld == 0. {
            c * self.count
        } else {
            // The coupons add up to a geometric series.
            c * q.powf(-after) * (1. - q.powf(-self.count)) / (1. - 1. / q)
        };
        redemption / q.powf(self.count - 1. + after) + coupons - accrued
    }
}
/// Where a decreasing function of the yield takes the value.
fn yield_of(price: f64, f: &dyn Fn(f64) -> f64) -> Result<f64, u8> {
    let (mut lo, mut hi) = (-0.999_999, 1.);
    while f(hi) > price {
        hi *= 2.;
        if hi > 1e10 {
            return Err(NUM);
        }
    }
    for i in 0..300 {
        let (a, b) = (f(lo) - price, f(hi) - price);
        let mut m = if i % 3 == 0 || !a.is_finite() { (lo + hi) / 2. } else { lo + a * (hi - lo) / (a - b) };
        if !(m > lo && m < hi) {
            m = (lo + hi) / 2.;
        }
        if m <= lo || m >= hi || hi - lo < 1e-15 {
            break;
        }
        if f(m) > price { lo = m } else { hi = m }
    }
    Ok(if (f(lo) - price).abs() < (f(hi) - price).abs() { lo } else { hi })
}

impl<'a> Ctx<'a> {
    pub(super) fn finance_scalar(&self, n: &str, v: &[Value]) -> Option<R> {
        let num = |i: usize| self.number(v.get(i).unwrap_or(&Empty));
        let opt = |i: usize, d: f64| if v.len() > i && v[i] != Empty { num(i) } else { Ok(d) };
        let day = |i: usize| num(i).and_then(|x| if (1. ..2_958_466.).contains(&x) { Ok(x.floor() as i64) } else { Err(NUM) });
        let o = |x: f64| if x.is_finite() { Ok(Num(x)) } else { Err(NUM) };
        let check = |ok: bool| if ok { Ok(()) } else { Err(NUM) };
        let days = |i: usize| -> Result<Days, u8> {
            let basis = opt(i, 0.)?.trunc();
            check((0. ..=4.).contains(&basis))?;
            Ok(Days { f1904: self.workbook.f1904, basis: basis as i64 })
        };
        let bond = |freq: usize| -> Result<Bond, u8> { Bond::new(days(freq + 1)?, day(0)?, day(1)?, num(freq)?.trunc()) };
        Some((|| match n {
            "COUPDAYBS" | "COUPDAYS" | "COUPDAYSNC" | "COUPNCD" | "COUPNUM" | "COUPPCD" => {
                let b = bond(2)?;
                o(match n {
                    "COUPDAYBS" => b.days_before(),
                    "COUPDAYS" => b.days(),
                    "COUPDAYSNC" => b.days_after(),
                    "COUPNCD" => b.next as f64,
                    "COUPNUM" => b.count,
                    _ => b.previous as f64,
                })
            }
            "PRICE" => {
                let (rate, yld, r) = (num(2)?, num(3)?, num(4)?);
                check(rate >= 0. && yld >= 0. && r > 0.)?;
                o(bond(5)?.price(rate, yld, r))
            }
            "YIELD" => {
                let (rate, price, r) = (num(2)?, num(3)?, num(4)?);
                check(rate >= 0. && price > 0. && r > 0.)?;
                let b = bond(5)?;
                o(yield_of(price, &|y| b.price(rate, y, r))?)
            }
            "DURATION" | "MDURATION" => {
                let (rate, yld) = (num(2)?, num(3)?);
                check(rate >= 0. && yld >= 0.)?;
                let b = bond(4)?;
                let c = 100. * rate / b.freq;
                let q = 1. + yld / b.freq;
                let shift = b.d.fraction(self, b.settle, day(1)?)? * b.freq - b.count;
                let (mut p, mut s) = (0., 0.);
                for k in 1..=b.count as u64 {
                    let t = k as f64 + shift;
                    let now = 1. / q.powf(t);
                    let x = (c + if k as f64 == b.count { 100. } else { 0. }) * now;
                    p += x;
                    s += t * x;
                    // Not even all those that are left would change the last digit.
                    if (c + 100.) * now * (b.count + 1.) * (b.count + 1.) < 1e-18 * p {
                        break;
                    }
                }
                let r = s / p / b.freq;
                o(if n == "MDURATION" { r / q } else { r })
            }
            "ACCRINT" => {
                let (issue, first, settle, rate, par, freq) = (day(0)?, day(1)?, day(2)?, num(3)?, opt(4, 1000.)?, num(5)?.trunc());
                let d = days(6)?;
                check(rate > 0. && par > 0. && matches!(freq as i64, 1 | 2 | 4) && issue < settle)?;
                // The last argument, only in Excel: from the first interest and not from the issue.
                let from = if v.get(7).is_some_and(|x| *x != Empty && !x.as_bool()) && settle > first { first } else { issue };
                o(par * rate * d.simple(from, settle))
            }
            "ACCRINTM" => {
                let (issue, settle, rate, par, d) = (day(0)?, day(1)?, num(2)?, opt(3, 1000.)?, days(4)?);
                check(rate > 0. && par > 0. && issue < settle)?;
                o(par * rate * d.simple(issue, settle))
            }
            "DISC" | "INTRATE" | "PRICEDISC" | "RECEIVED" | "YIELDDISC" => {
                let (settle, mat, x, y, d) = (day(0)?, day(1)?, num(2)?, num(3)?, days(4)?);
                check(x > 0. && y > 0. && settle < mat)?;
                o(match n {
                    "DISC" => (1. - x / y) / d.fraction(self, settle, mat)?,
                    "INTRATE" => (y / x - 1.) / d.simple(settle, mat),
                    "PRICEDISC" => y * (1. - x * d.simple(settle, mat)),
                    "YIELDDISC" => (y / x - 1.) / d.fraction(self, settle, mat)?,
                    _ => {
                        let r = x / (1. - y * d.simple(settle, mat));
                        check(r > 0.)?;
                        r
                    }
                })
            }
            "PRICEMAT" | "YIELDMAT" => {
                let (settle, mat, issue, rate, x, d) = (day(0)?, day(1)?, day(2)?, num(3)?, num(4)?, days(5)?);
                check(rate >= 0. && settle < mat && settle >= issue && if n == "PRICEMAT" { x >= 0. } else { x > 0. })?;
                let (im, is, sm) = (d.fraction(self, issue, mat)?, d.fraction(self, issue, settle)?, d.fraction(self, settle, mat)?);
                o(if n == "PRICEMAT" { 100. * ((1. + im * rate) / (1. + sm * x) - is * rate) } else { ((1. + im * rate) / (x / 100. + is * rate) - 1.) / sm })
            }
            "TBILLEQ" | "TBILLPRICE" | "TBILLYIELD" => {
                let (settle, mat, x) = (day(0)?, day(1)?, num(2)?);
                let left = (mat - settle) as f64;
                let one_year = Days { f1904: self.workbook.f1904, basis: 1 }.shift(settle, 12, false)?;
                check(x > 0. && settle < mat && mat <= one_year)?;
                let r = match n {
                    "TBILLPRICE" => 100. * (1. - x * left / 360.),
                    "TBILLYIELD" => (100. - x) / x * 360. / left,
                    _ if left <= 182. => 365. * x / (360. - x * left),
                    _ => {
                        // Beyond half a year a coupon would have been paid in between.
                        let price = 1. - x * left / 360.;
                        let t = left / if left == 366. { 366. } else { 365. };
                        (-t + (t * t - (2. * t - 1.) * (1. - 1. / price)).sqrt()) / (t - 0.5)
                    }
                };
                check(r >= 0. || n == "TBILLYIELD")?;
                o(r)
            }
            "DOLLARDE" | "DOLLARFR" => {
                let (x, f) = (num(0)?, num(1)?.trunc());
                check(f >= 0.)?;
                if f == 0. {
                    return Err(DIV0);
                }
                let k = 10f64.powf(f.log10().ceil());
                o(x.trunc() + if n == "DOLLARDE" { x.fract() * k / f } else { x.fract() * f / k })
            }
            "AMORDEGRC" | "AMORLINC" => {
                let (cost, bought, first, rest, period, rate, d) = (num(0)?, day(1)?, day(2)?, num(3)?, num(4)?.trunc(), num(5)?, days(6)?);
                check(bought <= first && rate > 0. && rest <= cost && cost > 0. && rest >= 0. && period >= 0.)?;
                let start = d.fraction(self, bought, first)? * rate * cost;
                if n == "AMORLINC" {
                    let full = ((cost - rest - start) / (cost * rate)).floor();
                    return o(if period == 0. {
                        start
                    } else if period <= full {
                        cost * rate
                    } else if period == full + 1. {
                        cost - rest - cost * rate * full - start
                    } else {
                        0.
                    }
                    .max(0.));
                }
                let life = 1. / rate;
                let k = if life < 3. {
                    1.
                } else if life < 5. {
                    1.5
                } else if life <= 6. {
                    2.
                } else {
                    2.5
                };
                let mut now = red(start * k);
                let (mut book, mut left) = (cost - now, cost - now - rest);
                for i in 0..period.min(10_000.) as u64 {
                    now = red(rate * k * book);
                    left -= now;
                    if left < 0. {
                        return o(if period as u64 - i <= 1 { red(book * 0.5) } else { 0. });
                    }
                    book -= now;
                }
                o(now)
            }
            "ODDLPRICE" | "ODDLYIELD" => {
                let (settle, mat, last, rate, x, r, freq, d) = (day(0)?, day(1)?, day(2)?, num(3)?, num(4)?, num(5)?, num(6)?.trunc(), days(7)?);
                check(rate >= 0. && r > 0. && matches!(freq as i64, 1 | 2 | 4) && last < settle && settle < mat && if n == "ODDLPRICE" { x >= 0. } else { x > 0. })?;
                let (whole, left, accrued) = (d.fraction(self, last, mat)?, d.fraction(self, settle, mat)?, d.fraction(self, last, settle)?);
                let paid = r + 100. * rate * whole;
                o(if n == "ODDLPRICE" { paid / (1. + left * x) - 100. * rate * accrued } else { (paid / (x + 100. * rate * accrued) - 1.) / left })
            }
            "ODDFPRICE" | "ODDFYIELD" => {
                let (settle, mat, issue, first, rate, x, r, freq, d) = (day(0)?, day(1)?, day(2)?, day(3)?, num(4)?, num(5)?, num(6)?, num(7)?.trunc(), days(8)?);
                check(rate >= 0. && r > 0. && matches!(freq as i64, 1 | 2 | 4) && issue < settle && settle < first && first < mat && if n == "ODDFPRICE" { x >= 0. } else { x > 0. })?;
                let step = 12 / freq as i64;
                let last = d.is_last(mat);
                // Whole periods after the first coupon.
                let mut count = 0;
                while d.shift(mat, -(count + 1) * step, last)? >= first {
                    count += 1;
                }
                // The notional periods that the first, irregular one is made of: how much of
                // each has accrued up to settlement, and how much there is in all.
                let (mut end, mut k) = (first, 1);
                let (mut accrued, mut all, mut left) = (0., 0., 0.);
                loop {
                    let begin = d.shift(first, -k * step, d.is_last(first))?;
                    let length = match d.basis {
                        1 => (end - begin) as f64,
                        3 => 365. / freq,
                        _ => 360. / freq,
                    };
                    let from = begin.max(issue);
                    all += d.between(from, end) / length;
                    if settle > from {
                        accrued += d.between(from, settle.min(end)) / length;
                    }
                    if settle < end {
                        left += d.between(settle.max(begin), end) / length;
                    }
                    if begin <= issue || k > 1200 {
                        break;
                    }
                    (end, k) = (begin, k + 1);
                }
                let c = 100. * rate / freq;
                let price = |y: f64| {
                    let q = 1. + y / freq;
                    let regular: f64 = (1..=count).map(|i| c / q.powf(i as f64 + left)).sum();
                    r / q.powf(count as f64 + left) + c * all / q.powf(left) + regular - c * accrued
                };
                o(if n == "ODDFPRICE" { price(x) } else { yield_of(x, &price)? })
            }
            _ => Err(u8::MAX),
        })())
        .filter(|r| *r != Err(u8::MAX))
    }
}
