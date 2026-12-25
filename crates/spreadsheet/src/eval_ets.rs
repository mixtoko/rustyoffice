//! FORECAST.ETS and company: exponential smoothing with trend and seasons (Holt-Winters).
//! It starts and tunes the constants as LibreOffice does, so that both give the same.
use ooxml::light_sort::LightSort;
use super::more::{normal_inv, MAX_MAT};
use super::*;

/// The time grows with the points: about two thousand passes over them.
const MAX_POINTS: usize = 20_000;
/// How finely the constants are searched.
const RESOLUTION: f64 = 0.001;

#[derive(Clone, PartialEq)]
struct Settings {
    /// 0 without seasons, 1 to find them out.
    season: usize,
    completes: bool,
    gather: u8,
    additive: bool,
}
#[derive(Clone, Default)]
struct Model {
    x: Vec<f64>,
    y: Vec<f64>,
    step: f64,
    /// Points on the same day of each month: `x` counts months.
    monthly: Option<u32>,
    period: usize,
    additive: bool,
    tuned: bool,
    /// Constants of the level, the season and the trend.
    k: [f64; 3],
    base: Vec<f64>,
    trend: Vec<f64>,
    season: Vec<f64>,
    forecast: Vec<f64>,
    mse: f64,
}

impl Model {
    fn seasonal(&self) -> bool {
        self.period > 1
    }
    /// Sorts the points, joins repeated ones and fills the gaps.
    fn new(x: &[f64], y: &[f64], s: &Settings, f1904: bool) -> Result<Model, u8> {
        if x.len() < 2 {
            return Err(NUM);
        }
        let mut p: Vec<(f64, f64)> = x.iter().copied().zip(y.iter().copied()).collect();
        p.light_sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut m = Model { additive: s.additive, ..Default::default() };
        let in_calendar = p[0].0 >= 1. && p[p.len() - 1].0 < 2_958_466.;
        if in_calendar {
            let day = date(p[0].0 as i64, f1904).2;
            if p.iter().all(|q| date(q.0 as i64, f1904).2 == day) {
                m.monthly = Some(day);
                for q in &mut p {
                    let (y, month, ..) = date(q.0 as i64, f1904);
                    q.0 = (y * 12 + month as i64) as f64;
                }
            }
        }
        let mut i = 0;
        while i < p.len() {
            let end = i + p[i..].iter().take_while(|q| q.0 == p[i].0).count();
            let mut same: Vec<f64> = p[i..end].iter().map(|q| q.1).collect();
            let v = if same.len() == 1 {
                same[0]
            } else {
                same.sort_by(f64::total_cmp);
                match s.gather {
                    1 => sum(&same) / same.len() as f64,
                    2 | 3 => same.len() as f64,
                    4 => same[same.len() - 1],
                    5 => percentile(&same, 0.5),
                    6 => same[0],
                    _ => sum(&same),
                }
            };
            m.x.push(p[i].0);
            m.y.push(v);
            i = end;
        }
        m.step = m.x.windows(2).map(|w| w[1] - w[0]).fold(f64::INFINITY, f64::min);
        if m.x.len() < 2 || m.x.windows(2).any(|w| (w[1] - w[0]) % m.step != 0.) {
            return Err(NUM);
        }
        let given = m.x.len();
        let all = (m.x[given - 1] - m.x[0]) / m.step + 1.;
        // More than three in ten missing: it would be making them up.
        if all > given as f64 * 1.3 {
            return Err(NUM);
        }
        if all > given as f64 {
            let (x, y) = (std::mem::take(&mut m.x), std::mem::take(&mut m.y));
            for i in 0..x.len() {
                if i > 0 {
                    let middle = if s.completes { (y[i] + y[i - 1]) / 2. } else { 0. };
                    let gap = ((x[i] - x[i - 1]) / m.step).round() as usize;
                    for k in 1..gap {
                        m.x.push(x[i - 1] + k as f64 * m.step);
                        m.y.push(middle);
                    }
                }
                m.x.push(x[i]);
                m.y.push(y[i]);
            }
        }
        m.period = match s.season {
            1 => m.likely_period(),
            k => k,
        };
        let n = m.y.len();
        if m.seasonal() && n < 2 * m.period {
            return Err(NUM);
        }
        m.start()?;
        Ok(m)
    }
    /// The length whose steps repeat best from one season to the next.
    fn likely_period(&self) -> usize {
        let (n, y) = (self.y.len(), &self.y);
        let (mut best, mut least) = (n, f64::MAX);
        for k in (1..=n / 2).rev() {
            let seasons = n / k;
            let e: f64 = (n - seasons * k + 1..n - k).map(|i| ((y[i] - y[i - 1]) - (y[k + i] - y[k + i - 1])).abs()).sum();
            let e = e / (((seasons - 1) * k) as f64 - 1.);
            if e <= least || e == 0. {
                (best, least) = (k, e);
            }
        }
        best
    }
    fn start(&mut self) -> Result<(), u8> {
        let n = self.y.len();
        self.base = vec![0.; n];
        self.trend = vec![0.; n];
        self.forecast = vec![0.; n];
        self.forecast[0] = self.y[0];
        if !self.seasonal() {
            self.trend[0] = (self.y[n - 1] - self.y[0]) / (n - 1) as f64;
            self.base[0] = self.y[0];
            return Ok(());
        }
        let p = self.period;
        self.season = vec![0.; n];
        self.trend[0] = (0..p).map(|i| self.y[i + p] - self.y[i]).sum::<f64>() / (p * p) as f64;
        let seasons = n / p;
        let averages: Vec<f64> = (0..seasons).map(|i| sum(&self.y[i * p..(i + 1) * p]) / p as f64).collect();
        if averages.contains(&0.) {
            return Err(DIV0);
        }
        for j in 0..p {
            let place = (j as f64 - 0.5 * (p - 1) as f64) * self.trend[0];
            let e = averages.iter().enumerate().map(|(i, a)| if self.additive { self.y[i * p + j] - (a + place) } else { self.y[i * p + j] / (a + place) });
            self.season[j] = e.sum::<f64>() / seasons as f64;
        }
        // LibreOffice divides also when seasons are added. The passes put it right, but not from nothing or almost.
        let (y, s) = (self.y[0], self.season[0]);
        self.base[0] = if self.additive && s.abs() <= 1e-9 * y.abs().max(1.) { y - s } else { y / s };
        Ok(())
    }
    /// One pass over the points with the current constants.
    fn pass(&mut self) {
        let ([a, b, g], n, p) = (self.k, self.y.len(), self.period);
        let mut square = 0.;
        for i in 1..n {
            let (y, level) = (self.y[i], self.base[i - 1] + self.trend[i - 1]);
            if !self.seasonal() {
                self.base[i] = a * y + (1. - a) * level;
                self.forecast[i] = level;
            } else if self.additive {
                let s = self.season[if i > p { i - p } else { i }];
                self.base[i] = a * (y - s) + (1. - a) * level;
                self.season[i] = b * (y - self.base[i]) + (1. - b) * s;
                self.forecast[i] = level + s;
            } else {
                let s = self.season[if i >= p { i - p } else { i }];
                self.base[i] = a * (y / s) + (1. - a) * level;
                self.season[i] = b * (y / self.base[i]) + (1. - b) * s;
                self.forecast[i] = level * s;
            }
            self.trend[i] = g * (self.base[i] - self.base[i - 1]) + (1. - g) * self.trend[i - 1];
            square += (self.forecast[i] - y).powi(2);
        }
        self.mse = square / (n - 1) as f64;
    }
    /// Best value of a constant by halving, with the best of the next ones for each.
    fn tune(&mut self, i: usize) {
        if i == 1 && !self.seasonal() {
            return self.tune(2);
        }
        if i == 3 {
            return self.pass();
        }
        let at = |m: &mut Model, x: f64| {
            m.k[i] = x;
            m.tune(i + 1);
            m.mse
        };
        let (mut lo, mut mid, mut hi) = (0., 0.5, 1.);
        let mut e_lo = at(self, lo);
        let mut e_hi = at(self, hi);
        let mut e = at(self, mid);
        if e_lo == e && e == e_hi {
            at(self, 0.);
            return;
        }
        while hi - mid > RESOLUTION {
            if e_hi > e_lo {
                (hi, e_hi) = (mid, e);
                mid = (lo + mid) / 2.;
            } else {
                (lo, e_lo) = (mid, e);
                mid = (mid + hi) / 2.;
            }
            e = at(self, mid);
        }
        if e_hi > e_lo && e_lo < e {
            at(self, lo);
        } else if e_hi <= e_lo && e_hi < e {
            at(self, hi);
        }
    }
    /// A date in the scale of `x`.
    fn scaled(&self, t: f64, f1904: bool) -> f64 {
        let Some(day) = self.monthly else { return t };
        let (y, m, d, _) = date(t as i64, f1904);
        let length = [31., 28. + (y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) as u8 as f64, 31., 30., 31., 30., 31., 31., 30., 31., 30., 31.][m as usize - 1];
        (y * 12 + m as i64) as f64 + (d as f64 - day as f64) / length
    }
    fn at(&self, t: f64) -> f64 {
        let last = self.y.len() - 1;
        let first = t <= self.x[last];
        let d = t - if first { self.x[0] } else { self.x[last] };
        let (n, part) = ((d / self.step) as usize, d % self.step);
        let far = |n: usize| {
            let level = self.base[last] + n as f64 * self.trend[last];
            match self.period {
                0 | 1 => level,
                p => {
                    let s = self.season[last - p + n % p];
                    if self.additive { level + s } else { level * s }
                }
            }
        };
        let (a, b) = if first { (self.y[n], self.forecast[(n + 1).min(last)]) } else { (far(n), far(n + 1)) };
        if part >= RESOLUTION { a + part / self.step * (b - a) } else { a }
    }
    fn statistic(&self, k: i64) -> f64 {
        let n = self.y.len();
        let count = (n - 1) as f64;
        let errors = || (1..n).map(|i| (self.forecast[i] - self.y[i]).abs());
        match k {
            1 => self.k[0],
            2 => self.k[2],
            3 => self.k[1],
            4 => {
                let naive: f64 = (2..n).map(|i| (self.y[i] - self.y[i - 1]).abs()).sum();
                let d = count * naive / (count - 1.);
                if d == 0. { 0. } else { errors().sum::<f64>() / d }
            }
            5 => (1..n).zip(errors()).map(|(i, e)| if e == 0. { 0. } else { e / (self.forecast[i].abs() + self.y[i].abs()) }).sum::<f64>() * 2. / count,
            6 => errors().sum::<f64>() / count,
            7 => self.mse.sqrt(),
            8 => self.step,
            _ => self.period as f64,
        }
    }
    /// Half the width of the interval `h` steps after the last point.
    fn interval(&self, level: f64, steps: usize) -> Vec<f64> {
        let z = normal_inv((1. + level) / 2.) * self.mse.sqrt();
        if !self.seasonal() {
            let o = 1. - level;
            let c = |i: f64| (1. + level / (1. + o).powi(3) * ((1. + 4. * o + 5. * o * o) + 2. * i * level * (1. + 3. * o) + 2. * i * i * level * level)).sqrt();
            return (0..steps).map(|i| z * c(i as f64) / c(0.)).collect();
        }
        // What an error weighs j steps later, by the smoothing equations.
        let [a, b, g] = self.k;
        let mut v = 1.;
        (0..steps)
            .map(|j| {
                if j > 0 {
                    let season = if j % self.period == 0 { b * (1. - a) } else { 0. };
                    v += (a + a * g * j as f64 + season).powi(2);
                }
                z * f64::sqrt(v)
            })
            .collect()
    }
}

/// How many steps a season usually has, if there are at least two: a year of months or quarters, a
/// week of days. It is better than looking for one in few points.
pub(crate) fn usual_season(x: &[f64], f1904: bool) -> Option<usize> {
    let m = Model::new(x, &vec![0.; x.len()], &Settings { season: 0, completes: true, gather: 1, additive: true }, f1904).ok()?;
    let k = match m.monthly {
        Some(_) if [1., 2., 3., 4., 6.].contains(&m.step) => (12. / m.step) as usize,
        None if m.step == 1. => 7,
        _ => return None,
    };
    (m.y.len() >= 2 * k).then_some(k)
}
/// The next steps of some days or numbers, if they go at even steps and few are missing. Those of
/// the same day of each month go on by months.
pub(crate) fn steps_after(x: &[f64], f1904: bool, count: usize) -> Option<Vec<f64>> {
    let m = Model::new(x, &vec![0.; x.len()], &Settings { season: 0, completes: true, gather: 1, additive: true }, f1904).ok()?;
    let last = *m.x.last()?;
    let v = (1..=count).map(|k| {
        let t = last + m.step * k as f64;
        let Some(day) = m.monthly else { return Some(t).filter(|t| t.is_finite()) };
        let (month, year) = ((t as i64 - 1).rem_euclid(12) as u32 + 1, (t as i64 - 1).div_euclid(12));
        // The 30th of February is its last day, but the timeline would no longer be even.
        series(year, month, day, f1904).filter(|s| *s < 2_958_466.)
    });
    v.collect()
}

/// What a model was made from: the points and how they are read.
type Source = (Vec<f64>, Vec<f64>, Settings, bool);
thread_local! {
    /// The last model: a column of forecasts asks for the same one in every cell.
    static LAST: RefCell<Option<(Source, Model)>> = const { RefCell::new(None) };
}

impl<'a> Ctx<'a> {
    pub(super) fn ets(&self, n: &str, a: &[Expr]) -> Result<Mat, u8> {
        let (what, additive) = match n.strip_suffix(".MULT") {
            Some(w) => (w, false),
            None => (n, true),
        };
        let interval = what == "FORECAST.ETS.CONFINT" || what == "FORECAST.ETS.PI";
        let statistic = what == "FORECAST.ETS.STAT";
        let season = what == "FORECAST.ETS.SEASONALITY";
        let opt = |i: usize, d: f64| match a.get(i) {
            None | Some(Expr::V(Empty)) => Ok(d),
            Some(e) => self.number(&self.eval(e)),
        };
        // Where the points are, and where the options they all share.
        let points = if statistic || season { 0 } else { 1 };
        let options = if season { 2 } else { 3 + interval as usize };
        let mut s = Settings { season: 1, completes: true, gather: 1, additive };
        let mut i = options;
        if !season {
            let k = opt(i, 1.)?;
            if k.fract() != 0. || !(0. ..=8784.).contains(&k) {
                return Err(NUM);
            }
            s.season = k as usize;
            i += 1;
        }
        s.completes = match opt(i, 1.)?.trunc() {
            0. => false,
            1. => true,
            _ => return Err(NUM),
        };
        s.gather = match opt(i + 1, 1.)?.trunc() {
            k if (1. ..=7.).contains(&k) => k as u8,
            _ => return Err(NUM),
        };
        let level = if interval { opt(3, 0.95)? } else { 0. };
        if interval && (level <= 0. || level >= 1.) {
            return Err(NUM);
        }
        let list = |e: &Expr| -> Result<Vec<f64>, u8> {
            self.matrix(e)?
                .v
                .iter()
                .map(|x| match x {
                    Num(n) => Ok(*n),
                    Error(e) => Err(*e),
                    _ => Err(VALUE),
                })
                .collect()
        };
        let (y, x) = (list(&a[points])?, list(&a[points + 1])?);
        if x.len() != y.len() {
            return Err(ND);
        }
        if x.len() > MAX_POINTS {
            self.doubt();
            return Err(NUM);
        }
        let f1904 = self.workbook.f1904;
        let source = (x, y, s, f1904);
        let kept = LAST.with(|l| l.borrow_mut().take_if(|k| k.0 == source));
        let (source, mut m) = match kept {
            Some(k) => k,
            None => {
                let m = Model::new(&source.0, &source.1, &source.2, f1904)?;
                (source, m)
            }
        };
        if !season && !m.tuned {
            self.spend(m.y.len() as u64 * 40);
            m.tune(0);
            m.tuned = true;
        }
        let r = (|| {
            if season {
                return Ok(Mat { f: 1, c: 1, v: vec![Num(m.period as f64)] });
            }
            let asked = self.matrix(&a[if statistic { 2 } else { 0 }])?;
            let asked_n = asked.v.iter().map(|v| self.number(v)).collect::<Result<Vec<_>, _>>()?;
            if asked_n.len() > MAX_MAT / 8 {
                return Err(NUM);
            }
            let last = m.x[m.x.len() - 1];
            let out = |v: Vec<f64>| Ok(Mat { f: asked.f, c: asked.c, v: v.into_iter().map(|x| if x.is_finite() { Num(x) } else { Error(NUM) }).collect() });
            if statistic {
                if asked_n.iter().any(|k| !(1. ..10.).contains(k)) {
                    return Err(NUM);
                }
                return out(asked_n.iter().map(|k| m.statistic(*k as i64)).collect());
            }
            if asked_n.iter().any(|t| m.monthly.is_some() && !(1. ..2_958_466.).contains(t)) {
                return Err(NUM);
            }
            let targets: Vec<f64> = asked_n.iter().map(|t| m.scaled(*t, f1904)).collect();
            if !interval {
                if targets.iter().any(|t| *t < m.x[0]) {
                    return Err(NUM);
                }
                return out(targets.iter().map(|t| m.at(*t)).collect());
            }
            let far = targets.iter().fold(0., |a: f64, t| a.max(t - last)) / m.step;
            if targets.iter().any(|t| *t <= last) || far > 1e6 {
                return Err(NUM);
            }
            let w = m.interval(level, far.ceil() as usize + 2);
            out(targets
                .iter()
                .map(|t| {
                    let d = (t - last) / m.step;
                    let k = d.trunc() as usize;
                    // Before the first step, the interval of the first one.
                    let a = w[k.saturating_sub(1)];
                    if k == 0 { a } else { a + d.fract() * (w[k] - a) }
                })
                .collect())
        })();
        LAST.with(|l| *l.borrow_mut() = Some((source, m)));
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_the_season_and_fills_gaps() {
        let s = Settings { season: 1, completes: true, gather: 1, additive: true };
        let x: Vec<f64> = (1..=16).map(|i| i as f64 * 10.).collect();
        let y: Vec<f64> = (0..16).map(|i| 100. + i as f64 + [0., 5., -3., 8.][i % 4]).collect();
        let mut m = Model::new(&x, &y, &s, false).unwrap();
        m.tune(0);
        assert_eq!((m.period, m.step, m.monthly), (4, 10., None));
        assert!((m.at(200.) - 119. - 8.).abs() < 3., "{}", m.at(200.));
        // One point missing is made up; half of them is too much.
        let (mut x2, mut y2) = (x.clone(), y.clone());
        x2.remove(5);
        y2.remove(5);
        assert_eq!(Model::new(&x2, &y2, &s, false).unwrap().y.len(), 16);
        assert_eq!(Model::new(&[1., 2., 9.], &[1., 2., 3.], &s, false).err(), Some(NUM));
    }
    #[test]
    fn months_have_the_same_length() {
        let s = Settings { season: 0, completes: true, gather: 1, additive: true };
        // The first of January, February, March and April 2024.
        let m = Model::new(&[45292., 45323., 45352., 45383.], &[1., 2., 3., 4.], &s, false).unwrap();
        assert_eq!((m.step, m.monthly), (1., Some(1)));
    }
    /// The first step of the season is worth nothing: the level starts at the first point.
    #[test]
    fn a_season_that_starts_at_zero() {
        let s = Settings { season: 4, completes: true, gather: 1, additive: true };
        let x: Vec<f64> = (1..=12).map(|i| i as f64).collect();
        for (first, up) in [(0., 0.), (100., 0.), (100., 8.)] {
            let y: Vec<f64> = (0..13).map(|i| first + (i / 4) as f64 * 4. * up + (i % 4) as f64 * up + [0., 5., 0., -5.][i % 4]).collect();
            let mut m = Model::new(&x, &y[..12], &s, false);
            if let Ok(m) = &mut m {
                m.tune(0);
                assert!((m.at(13.) - y[12]).abs() < 0.5 && m.mse.is_finite(), "{} {} {}", m.at(13.), y[12], m.mse);
            }
            assert!(m.is_ok() || first == 0., "{first}");
        }
    }
}
