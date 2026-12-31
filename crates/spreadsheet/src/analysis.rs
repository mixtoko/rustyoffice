//! Statistical analyses that go to a new sheet: correlation, covariance, regression, variance
//! (ANOVA), t and F tests, moving average and histogram.
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::labels::label;
use crate::{letters, Range, Workbook};

#[path = "analysis_more.rs"]
mod more;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tails {
    Paired,
    SameVariance,
    OtherVariance,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Analysis {
    Correlation,
    Covariance,
    /// The first column of the data is what is explained if `y_first`, if not the last one.
    Regression { y_first: bool, intercept: bool },
    /// Each column is a group.
    Anova,
    /// Rows and columns are two factors, with one value for each pair.
    AnovaTwo,
    TTest { kind: Tails, difference: f64 },
    FTest,
    MovingAverage(usize),
    /// How many intervals, or the best number for the data.
    Histogram(Option<usize>),
    /// Whole rows: one of every so many, or a number of them at random.
    Sample { every: Option<usize>, count: usize, seed: u64 },
    Smoothing(f64),
    /// With the variances of the two groups, if known.
    ZTest { difference: f64, variances: [Option<f64>; 2] },
    Independence,
    /// Of each column or, the inverse, of one with the real part and another with the imaginary one.
    Fourier(bool),
}
/// Cells read at most.
const MAX: u64 = 10_000_000;

fn ln_gamma(x: f64) -> f64 {
    const C: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    if x < 0.5 {
        return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln() - ln_gamma(1. - x);
    }
    let x = x - 1.;
    let t = x + 7.5;
    let a = C[1..].iter().enumerate().fold(C[0], |a, (i, c)| a + c / (x + i as f64 + 1.));
    0.5 * (2. * std::f64::consts::PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}
/// Regularized incomplete beta function.
pub(crate) fn beta(a: f64, b: f64, x: f64) -> f64 {
    if !(x > 0.) {
        return if x.is_nan() { f64::NAN } else { 0. };
    }
    if x >= 1. {
        return 1.;
    }
    let front = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1. - x).ln()).exp();
    let fraction = |a: f64, b: f64, x: f64| {
        let tiny = 1e-300;
        let fix = |v: f64| if v.abs() < tiny { tiny } else { v };
        let mut c = 1.;
        let mut d = 1. / fix(1. - (a + b) * x / (a + 1.));
        let mut h = d;
        for m in 1..10_000 {
            let m = m as f64;
            for k in [m * (b - m) * x / ((a + 2. * m - 1.) * (a + 2. * m)), -(a + m) * (a + b + m) * x / ((a + 2. * m) * (a + 2. * m + 1.))] {
                d = 1. / fix(1. + k * d);
                c = fix(1. + k / c);
                h *= c * d;
            }
            if (c * d - 1.).abs() < 1e-15 {
                break;
            }
        }
        h
    };
    if x < (a + 1.) / (a + b + 2.) { front * fraction(a, b, x) / a } else { 1. - front * fraction(b, a, 1. - x) / b }
}
/// Probability of a t as far from zero, on both sides.
pub(crate) fn t_two_tails(t: f64, df: f64) -> f64 {
    if t.is_infinite() { 0. } else { beta(df / 2., 0.5, df / (df + t * t)) }
}
/// Probability of an F as large.
pub(crate) fn f_right(f: f64, a: f64, b: f64) -> f64 {
    if f.is_infinite() { 0. } else if f <= 0. { 1. } else { beta(b / 2., a / 2., b / (b + a * f)) }
}
/// Where a function that goes down reaches `p`.
fn inverse(f: impl Fn(f64) -> f64, p: f64) -> f64 {
    let (mut a, mut b) = (0., 1.);
    while f(b) > p && b < 1e300 {
        (a, b) = (b, b * 2.);
    }
    for _ in 0..200 {
        let m = (a + b) / 2.;
        if m == a || m == b {
            break;
        }
        if f(m) > p { a = m } else { b = m }
    }
    (a + b) / 2.
}

struct Sums {
    n: f64,
    mean: f64,
    /// Of the squares of the distances to the mean.
    squares: f64,
}
impl Sums {
    fn new(v: &[f64]) -> Sums {
        let n = v.len() as f64;
        let mean = v.iter().sum::<f64>() / n;
        Sums { n, mean, squares: v.iter().map(|x| (x - mean) * (x - mean)).sum() }
    }
    fn variance(&self) -> f64 {
        self.squares / (self.n - 1.)
    }
}

/// The average of each `k` in a row.
fn averages(v: &[f64], k: usize) -> Vec<f64> {
    if k <= 64 {
        return v.windows(k).map(|w| w.iter().sum::<f64>() / k as f64).collect();
    }
    // In blocks of `k`: each group is the end of one and the beginning of the next. Nothing is added
    // twice, and as nothing is taken away either, a big number does not spoil those after it.
    let mut ends = v.to_vec();
    for b in ends.chunks_mut(k) {
        for i in (1..b.len()).rev() {
            b[i - 1] += b[i];
        }
    }
    let mut begun = 0.;
    (0..(v.len() + 1).saturating_sub(k))
        .map(|i| {
            begun = if i % k == 0 { 0. } else { begun + v[i + k - 1] };
            (ends[i] + begun) / k as f64
        })
        .collect()
}

/// Rows of a report.
#[derive(Default)]
struct Report(Vec<Vec<Value>>);
fn t(s: impl Into<String>) -> Value {
    Value::Txt(s.into().into())
}
fn n(x: f64) -> Value {
    if x.is_finite() { Value::Num(x) } else { Value::Error(1) }
}
impl Report {
    /// It has titles besides the data.
    fn fits(&self) -> R<()> {
        if self.0.len() > crate::MAX_ROWS as usize || self.0.iter().any(|r| r.len() > crate::MAX_COLS as usize) {
            return Err("El resultado tiene más filas o columnas que una hoja".into());
        }
        Ok(())
    }
    /// Our own words, in the locale's language.
    fn text(&mut self, v: &[&'static str]) {
        self.0.push(v.iter().map(|s| if s.is_empty() { Value::Empty } else { t(label(s)) }).collect());
    }
    fn row(&mut self, name: &'static str, v: impl IntoIterator<Item = f64>) {
        self.named(label(name), v);
    }
    /// With the name of a column of the data.
    fn named(&mut self, name: &str, v: impl IntoIterator<Item = f64>) {
        self.0.push(std::iter::once(t(name)).chain(v.into_iter().map(n)).collect());
    }
    fn gap(&mut self) {
        self.0.push(vec![]);
    }
}

fn correlation(names: &[String], cols: &[Vec<f64>], covariance: bool) -> Report {
    let mut r = Report(vec![std::iter::once(Value::Empty).chain(names.iter().map(t)).collect()]);
    for i in 0..cols.len() {
        let mut row = vec![t(&names[i])];
        for j in 0..=i {
            let v: Vec<(f64, f64)> = cols[i].iter().zip(&cols[j]).filter(|p| p.0.is_finite() && p.1.is_finite()).map(|p| (*p.0, *p.1)).collect();
            let k = v.len() as f64;
            let (a, b) = (v.iter().map(|p| p.0).sum::<f64>() / k, v.iter().map(|p| p.1).sum::<f64>() / k);
            let (mut xy, mut xx, mut yy) = (0., 0., 0.);
            for (x, y) in &v {
                xy += (x - a) * (y - b);
                xx += (x - a) * (x - a);
                yy += (y - b) * (y - b);
            }
            row.push(n(if covariance { xy / (k - 1.) } else if i == j && xx > 0. { 1. } else { xy / (xx * yy).sqrt() }));
        }
        r.0.push(row);
    }
    r
}

/// Least squares with an orthogonal decomposition (Gram-Schmidt).
fn regression(names: &[String], y_name: &str, mut x: Vec<Vec<f64>>, y: Vec<f64>, intercept: bool) -> R<Report> {
    let (k, rows) = (x.len(), y.len());
    let df = rows as f64 - k as f64 - intercept as u8 as f64;
    if df < 1. {
        return Err("Hacen falta más filas con datos que variables".into());
    }
    let mean = |v: &[f64]| if intercept { v.iter().sum::<f64>() / v.len() as f64 } else { 0. };
    let centers: Vec<f64> = x.iter().map(|v| mean(v)).collect();
    let y_center = mean(&y);
    for (v, c) in x.iter_mut().zip(&centers) {
        v.iter_mut().for_each(|a| *a -= c);
    }
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let mut rest: Vec<f64> = y.iter().map(|v| v - y_center).collect();
    let total = dot(&rest, &rest);
    let mut r = vec![vec![0.; k]; k];
    let mut q = vec![0.; k];
    for j in 0..k {
        let size = dot(&x[j], &x[j]).sqrt();
        let (before, after) = x.split_at_mut(j);
        // Twice, so that rounding does not spoil it.
        for _ in 0..2 {
            for (i, b) in before.iter().enumerate() {
                let c = dot(b, &after[0]);
                r[i][j] += c;
                after[0].iter_mut().zip(b).for_each(|(a, b)| *a -= c * b);
            }
        }
        let left = dot(&after[0], &after[0]).sqrt();
        if !(left > 1e-10 * size) {
            return Err(format!("«{}» no varía o depende de las otras variables", names[j]));
        }
        r[j][j] = left;
        after[0].iter_mut().for_each(|a| *a /= left);
        q[j] = dot(&after[0], &rest);
        rest.iter_mut().zip(&after[0]).for_each(|(a, b)| *a -= q[j] * b);
    }
    // The inverse of the triangle gives the coefficients and their errors.
    let mut inv = vec![vec![0.; k]; k];
    for c in 0..k {
        inv[c][c] = 1. / r[c][c];
        for i in (0..c).rev() {
            inv[i][c] = -(i + 1..=c).map(|m| r[i][m] * inv[m][c]).sum::<f64>() / r[i][i];
        }
    }
    let b: Vec<f64> = (0..k).map(|i| dot(&inv[i], &q)).collect();
    let residual = dot(&rest, &rest);
    let explained = (total - residual).max(0.);
    let s2 = residual / df;
    let critical = inverse(|t| t_two_tails(t, df), 0.05);
    let mut o = Report::default();
    o.0.push(vec![t(label("Regresión lineal")), t(y_name)]);
    o.gap();
    let r2 = explained / total;
    o.row("R múltiple", [r2.sqrt()]);
    o.row("R cuadrado", [r2]);
    o.row("R cuadrado ajustado", [1. - (1. - r2) * (rows as f64 - intercept as u8 as f64) / df]);
    o.row("Error típico", [s2.sqrt()]);
    o.row("Observaciones", [rows as f64]);
    o.gap();
    o.text(&["Análisis de varianza", "Grados de libertad", "Suma de cuadrados", "Media de cuadrados", "F", "Probabilidad"]);
    let f = explained / k as f64 / s2;
    o.row("Regresión", [k as f64, explained, explained / k as f64, f, f_right(f, k as f64, df)]);
    o.row("Residuos", [df, residual, s2]);
    o.row("Total", [df + k as f64, total]);
    o.gap();
    o.text(&["", "Coeficiente", "Error típico", "Estadístico t", "Probabilidad", "Inferior 95 %", "Superior 95 %"]);
    let mut line = |name: &str, b: f64, e: f64| {
        let q = b / e;
        o.named(name, [b, e, q, t_two_tails(q, df), b - critical * e, b + critical * e]);
    };
    if intercept {
        let back: f64 = (0..k).map(|c| (0..=c).map(|i| inv[i][c] * centers[i]).sum::<f64>().powi(2)).sum();
        line(label("Constante"), y_center - dot(&b, &centers), (s2 * (1. / rows as f64 + back)).sqrt());
    }
    for i in 0..k {
        line(&names[i], b[i], (s2 * dot(&inv[i], &inv[i])).sqrt());
    }
    Ok(o)
}

fn summary(o: &mut Report, names: &[String], cols: &[Vec<f64>]) {
    o.text(&["Grupo", "Cuenta", "Suma", "Media", "Varianza"]);
    for (name, v) in names.iter().zip(cols) {
        let s = Sums::new(v);
        o.named(name, [s.n, s.n * s.mean, s.mean, s.variance()]);
    }
    o.gap();
    o.text(&["Origen", "Suma de cuadrados", "Grados de libertad", "Media de cuadrados", "F", "Probabilidad", "F crítico al 5 %"]);
}
fn source(o: &mut Report, name: &'static str, squares: f64, df: f64, error: (f64, f64)) {
    let m = squares / df;
    let f = m / (error.0 / error.1);
    o.row(name, [squares, df, m, f, f_right(f, df, error.1), inverse(|x| f_right(x, df, error.1), 0.05)]);
}

fn anova(names: &[String], cols: &[Vec<f64>]) -> R<Report> {
    let count: f64 = cols.iter().map(|c| c.len() as f64).sum();
    let (between, within) = (cols.len() as f64 - 1., count - cols.len() as f64);
    if between < 1. || within < 1. || cols.iter().any(|c| c.is_empty()) {
        return Err("Hacen falta al menos dos columnas con varios números".into());
    }
    let mean = cols.iter().flatten().sum::<f64>() / count;
    let (mut a, mut e) = (0., 0.);
    for c in cols {
        let s = Sums::new(c);
        a += s.n * (s.mean - mean) * (s.mean - mean);
        e += s.squares;
    }
    let mut o = Report::default();
    o.text(&["Análisis de varianza de un factor"]);
    o.gap();
    summary(&mut o, names, cols);
    source(&mut o, "Entre grupos", a, between, (e, within));
    o.row("Dentro de los grupos", [e, within, e / within]);
    o.row("Total", [a + e, count - 1.]);
    Ok(o)
}
fn anova_two(names: &[String], cols: &[Vec<f64>]) -> R<Report> {
    let (c, r) = (cols.len(), cols[0].len());
    if c < 2 || r < 2 {
        return Err("Hacen falta al menos dos filas y dos columnas con números".into());
    }
    let all: Vec<f64> = cols.concat();
    let whole = Sums::new(&all);
    let by_col: f64 = cols.iter().map(|v| r as f64 * (Sums::new(v).mean - whole.mean).powi(2)).sum();
    let by_row: f64 = (0..r).map(|i| c as f64 * (cols.iter().map(|v| v[i]).sum::<f64>() / c as f64 - whole.mean).powi(2)).sum();
    let error = ((whole.squares - by_col - by_row).max(0.), (r as f64 - 1.) * (c as f64 - 1.));
    let mut o = Report::default();
    o.text(&["Análisis de varianza de dos factores"]);
    o.gap();
    summary(&mut o, names, cols);
    source(&mut o, "Filas", by_row, r as f64 - 1., error);
    source(&mut o, "Columnas", by_col, c as f64 - 1., error);
    o.row("Error", [error.0, error.1, error.0 / error.1]);
    o.row("Total", [whole.squares, whole.n - 1.]);
    Ok(o)
}

fn t_test(names: &[String], a: &[f64], b: &[f64], kind: Tails, difference: f64) -> R<Report> {
    if a.len() < 2 || b.len() < 2 {
        return Err("Hacen falta al menos dos números en cada columna".into());
    }
    let (x, y) = (Sums::new(a), Sums::new(b));
    let (error, df, title) = match kind {
        Tails::Paired => {
            let d: Vec<f64> = a.iter().zip(b).map(|(a, b)| a - b).collect();
            let s = Sums::new(&d);
            ((s.variance() / s.n).sqrt(), s.n - 1., "Prueba t de datos emparejados")
        }
        Tails::SameVariance => {
            let df = x.n + y.n - 2.;
            (((x.squares + y.squares) / df * (1. / x.n + 1. / y.n)).sqrt(), df, "Prueba t con varianzas iguales")
        }
        Tails::OtherVariance => {
            let (p, q) = (x.variance() / x.n, y.variance() / y.n);
            ((p + q).sqrt(), (p + q) * (p + q) / (p * p / (x.n - 1.) + q * q / (y.n - 1.)), "Prueba t con varianzas distintas")
        }
    };
    let s = (x.mean - y.mean - difference) / error;
    if !s.is_finite() || !df.is_finite() {
        return Err("Los datos no varían: no hay nada que comparar".into());
    }
    let mut o = Report::default();
    o.text(&[title]);
    o.gap();
    o.0.push(vec![Value::Empty, t(&names[0]), t(&names[1])]);
    o.row("Media", [x.mean, y.mean]);
    o.row("Varianza", [x.variance(), y.variance()]);
    o.row("Observaciones", [x.n, y.n]);
    o.gap();
    o.row("Diferencia supuesta", [difference]);
    o.row("Grados de libertad", [df]);
    o.row("Estadístico t", [s]);
    let p = t_two_tails(s, df);
    o.row("Probabilidad de una cola", [p / 2.]);
    o.row("t crítico de una cola al 5 %", [inverse(|t| t_two_tails(t, df), 0.1)]);
    o.row("Probabilidad de dos colas", [p]);
    o.row("t crítico de dos colas al 5 %", [inverse(|t| t_two_tails(t, df), 0.05)]);
    Ok(o)
}
fn f_test(names: &[String], a: &[f64], b: &[f64]) -> R<Report> {
    if a.len() < 2 || b.len() < 2 {
        return Err("Hacen falta al menos dos números en cada columna".into());
    }
    let (x, y) = (Sums::new(a), Sums::new(b));
    let f = x.variance() / y.variance();
    if !f.is_finite() {
        return Err("Los datos no varían: no hay nada que comparar".into());
    }
    let mut o = Report::default();
    o.text(&["Prueba F de las varianzas"]);
    o.gap();
    o.0.push(vec![Value::Empty, t(&names[0]), t(&names[1])]);
    o.row("Media", [x.mean, y.mean]);
    o.row("Varianza", [x.variance(), y.variance()]);
    o.row("Observaciones", [x.n, y.n]);
    o.row("Grados de libertad", [x.n - 1., y.n - 1.]);
    o.gap();
    o.row("F", [f]);
    let right = f_right(f, x.n - 1., y.n - 1.);
    o.row("Probabilidad de una cola", [right.min(1. - right)]);
    o.row("Probabilidad de dos colas", [2. * right.min(1. - right)]);
    Ok(o)
}

/// A round width of about `x`: 1, 2 or 5 and zeros.
fn round_step(x: f64) -> f64 {
    let k = 10f64.powf(x.log10().floor());
    [1., 2., 5., 10.].into_iter().map(|m| m * k).find(|s| *s >= x * 0.999).unwrap_or(10. * k)
}
fn histogram(v: &[f64], bins: Option<usize>) -> R<Report> {
    if v.is_empty() {
        return Err("No hay números en esas celdas".into());
    }
    let (low, high) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(*x), a.1.max(*x)));
    // Sturges, with round limits; a number asked for is exact.
    let (start, step, count) = match bins {
        Some(k) => (low, if high > low { (high - low) / k as f64 } else { 1. }, k),
        None if high > low => {
            let step = round_step((high - low) / ((v.len() as f64).log2().ceil() + 1.));
            let start = (low / step).floor() * step;
            (start, step, (((high - start) / step - 1e-9).ceil() as usize).max(1))
        }
        None => (low, 1., 1),
    };
    let mut k = vec![0f64; count];
    for x in v {
        // Each interval has its upper limit, as in Excel, and the first one both.
        let i = ((x - start) / step - 1e-9).ceil() as i64 - 1;
        k[i.clamp(0, count as i64 - 1) as usize] += 1.;
    }
    let mut o = Report::default();
    o.text(&["Intervalo", "Frecuencia", "% acumulado", "Desde", "Hasta"]);
    let clean = |x: f64| { let k = 10f64.powi(9 - step.log10().floor() as i32); (x * k).round() / k };
    let mut sum = 0.;
    for (i, c) in k.iter().enumerate() {
        sum += c;
        let (a, b) = (clean(start + i as f64 * step), clean(start + (i + 1) as f64 * step));
        let show = |x: f64| { let k = 10f64.powi((3 - step.log10().floor() as i32).clamp(0, 12)); crate::functions::to_local(&((x * k).round() / k).to_string()) };
        o.named(&format!("{} – {}", show(a), show(b)), [*c, sum / v.len() as f64 * 100., a, b]);
    }
    Ok(o)
}

impl Editor {
    /// Does an analysis of `r`, by columns, and puts it on a new sheet. With `titles`, the first
    /// row names the columns. Returns the new sheet.
    pub fn analyze(&mut self, l: &mut Workbook, sheet: usize, r: Range, titles: bool, what: &Analysis) -> R<usize> {
        let h = l.sheets.get(sheet).ok_or("No existe esa hoja")?.clone();
        if self.is_csv() {
            return Err("Un CSV solo tiene una hoja: guárdalo como Excel u ODS".into());
        }
        let r = Range { f1: r.f1.min(h.used.0.max(1) - 1).max(r.f0), c1: r.c1.min(h.used.1.max(1) - 1).max(r.c0), ..r };
        let top = r.f0 + titles as u32;
        let wide = r.c1 - r.c0 + 1;
        if top > r.f1 {
            return Err("Elige los datos, con o sin títulos".into());
        }
        if wide > 200 || (r.f1 - top + 1) as u64 * wide as u64 > MAX {
            return Err("Son demasiados datos: elige como mucho 200 columnas".into());
        }
        let need = |k: u32| if wide == k { Ok(()) } else { Err(format!("Elige {k} columnas")) };
        let two = match what {
            Analysis::TTest { .. } | Analysis::FTest | Analysis::ZTest { .. } => need(2),
            Analysis::Correlation | Analysis::Covariance | Analysis::Regression { .. } | Analysis::Anova | Analysis::AnovaTwo | Analysis::Independence if wide < 2 => Err("Elige al menos dos columnas".into()),
            _ => Ok(()),
        };
        two?;
        if let Analysis::Sample { every, count, seed } = *what {
            let picked = more::sample((r.f1 - top + 1) as usize, every, count, seed)?;
            let header = titles.then_some(r.f0);
            let rows = header.into_iter().chain(picked.into_iter().map(|f| top + f as u32));
            let v = rows.enumerate().flat_map(|(f, from)| (r.c0..=r.c1).map(move |c| (f, from, c)));
            let v = v.map(|(f, from, c)| (f as u32, c - r.c0, crate::eval::cell_value(l, &h, from, c), h.style(from, c)));
            let v = v.filter(|x| x.2 != Value::Empty).map(|(f, c, x, s)| (f, c, Some(Content::from_value(x)), Some(s))).collect();
            return self.report(l, sheet, label("Muestra"), v, &[]);
        }
        let mut names: Vec<String> = (r.c0..=r.c1)
            .map(|c| {
                let t = if titles { l.visible(&h, r.f0, c) } else { String::new() };
                if t.trim().is_empty() { format!("{} {}", label("Columna"), letters(c)) } else { t }
            })
            .collect();
        // What is not a number is missing.
        let mut cols: Vec<Vec<f64>> = (r.c0..=r.c1).map(|c| (top..=r.f1).map(|f| l.number_at(sheet, f, c).unwrap_or(f64::NAN)).collect()).collect();
        let whole_rows = matches!(what, Analysis::Regression { .. } | Analysis::AnovaTwo | Analysis::Independence | Analysis::Fourier(true) | Analysis::TTest { kind: Tails::Paired, .. });
        if whole_rows {
            let good: Vec<bool> = (0..cols[0].len()).map(|f| cols.iter().all(|c| c[f].is_finite())).collect();
            cols.iter_mut().for_each(|c| {
                let mut k = good.iter();
                c.retain(|_| *k.next().unwrap_or(&false));
            });
        } else if !matches!(what, Analysis::Correlation | Analysis::Covariance) {
            cols.iter_mut().for_each(|c| c.retain(|x| x.is_finite()));
        }
        if cols.iter().all(|c| !c.iter().any(|x| x.is_finite())) {
            return Err("No hay números en esas celdas".into());
        }
        let (name, o) = match what {
            Analysis::Correlation => ("Correlación", correlation(&names, &cols, false)),
            Analysis::Covariance => ("Covarianza", correlation(&names, &cols, true)),
            Analysis::Regression { y_first, intercept } => {
                let k = if *y_first { 0 } else { cols.len() - 1 };
                let (y, y_name) = (cols.remove(k), names.remove(k));
                ("Regresión", regression(&names, &y_name, cols, y, *intercept)?)
            }
            Analysis::Anova => ("Varianza", anova(&names, &cols)?),
            Analysis::AnovaTwo => ("Varianza", anova_two(&names, &cols)?),
            Analysis::TTest { kind, difference } => ("Prueba t", t_test(&names, &cols[0], &cols[1], *kind, *difference)?),
            Analysis::FTest => ("Prueba F", f_test(&names, &cols[0], &cols[1])?),
            Analysis::MovingAverage(k) => {
                if *k < 2 || cols.iter().any(|c| c.len() < *k) {
                    return Err("El periodo va de 2 a la cantidad de números".into());
                }
                let mut o = Report(vec![names.iter().map(t).collect()]);
                let all: Vec<Vec<f64>> = cols.iter().map(|c| averages(c, *k)).collect();
                let longest = all.iter().map(Vec::len).max().unwrap_or(0);
                o.0.extend((0..longest).map(|f| all.iter().map(|c| c.get(f).map_or(Value::Empty, |x| n(*x))).collect()));
                ("Media móvil", o)
            }
            Analysis::Smoothing(alpha) => ("Suavizado", more::smoothing(&names, &cols, *alpha)?),
            Analysis::ZTest { difference, variances } => ("Prueba z", more::z_test(&names, &cols[0], &cols[1], *difference, *variances)?),
            Analysis::Fourier(inverse) => ("Fourier", more::fourier(&names, &cols, *inverse)?),
            Analysis::Independence => ("Ji cuadrado", more::independence(&names, &cols)?),
            Analysis::Sample { .. } => return Err("No existe esa hoja".into()),
            Analysis::Histogram(bins) => {
                if bins.is_some_and(|k| !(1..=1000).contains(&k)) {
                    return Err("El número de intervalos va de 1 a 1000".into());
                }
                ("Histograma", histogram(&cols.concat(), *bins)?)
            }
        };
        // It has titles besides the data.
        o.fits()?;
        let rows = o.0.len() as u32;
        let v = o.0.into_iter().enumerate().flat_map(|(f, row)| row.into_iter().enumerate().filter(|x| !matches!(x.1, Value::Empty)).map(move |(c, x)| (f as u32, c as u32, Some(Content::from_value(x)), None))).collect();
        let widths = [190., 130., 130., 130., 110., 110., 110.];
        if !matches!(what, Analysis::Histogram(_)) {
            return self.report(l, sheet, label(name), v, &widths);
        }
        self.whole(l, (sheet, r), |s, l| {
            let i = s.unrecorded(|s| s.report(l, sheet, label(name), v, &widths[..1]))?;
            s.unrecorded(|s| s.insert_chart(l, i, Range { f0: 0, c0: 0, f1: rows - 1, c1: 1 }, 0))?;
            Ok(i)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    fn run(rows: &[&str], titles: bool, what: Analysis) -> (Workbook, Editor, usize) {
        let (mut l, mut e) = workbook(rows);
        let r = Range { f0: 0, c0: 0, f1: l.sheets[0].used.0 - 1, c1: l.sheets[0].used.1 - 1 };
        let i = e.analyze(&mut l, 0, r, titles, &what).unwrap();
        (l, e, i)
    }
    /// The number to the right of a label, some columns away.
    fn at(l: &Workbook, i: usize, label: &str, c: u32) -> f64 {
        let h = &l.sheets[i];
        let f = (0..h.used.0).rev().find(|f| l.visible(h, *f, 0) == label).unwrap_or_else(|| panic!("{label}"));
        l.number_at(i, f, c).unwrap()
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-6 * b.abs().max(1e-3), "{a} is not {b}");
    }

    #[test]
    fn it_has_to_fit_with_its_titles() {
        let rows = |n: u32| Report((0..n).map(|_| vec![]).collect());
        assert!(rows(crate::MAX_ROWS).fits().is_ok() && rows(crate::MAX_ROWS + 1).fits().is_err());
    }
    #[test]
    #[ignore = "a million rows"]
    fn fourier_of_a_whole_column() {
        let (mut l, mut e) = workbook(&["1"]);
        for n in [crate::MAX_ROWS - 1, crate::MAX_ROWS - 2] {
            for k in (0..n).step_by(100_000) {
                e.write(&mut l, 0, (k..n.min(k + 100_000)).map(|f| (f, 0, "1".to_string())).collect()).unwrap();
            }
            let v = e.version();
            let r = e.analyze(&mut l, 0, Range { f0: 0, c0: 0, f1: n - 1, c1: 0 }, false, &Analysis::Fourier(false));
            assert_eq!(r.is_ok(), n < crate::MAX_ROWS - 1, "{r:?}");
            assert_eq!(e.version() == v, r.is_err());
            e.remove_rows(&mut l, 0, n - 1, 1).unwrap();
        }
    }
    #[test]
    fn distributions() {
        near(t_two_tails(2.228138852, 10.), 0.05);
        near(t_two_tails(-1., 1.), 0.5);
        near(f_right(4.964602744, 1., 10.), 0.05);
        near(f_right(3.0, 2., 2.), 0.25);
        near(inverse(|t| t_two_tails(t, 5.), 0.05), 2.570581836);
        near(inverse(|t| f_right(t, 3., 16.), 0.05), 3.238871517);
        near(beta(500., 300., 0.6), 1. - beta(300., 500., 0.4));
    }
    #[test]
    fn correlation_and_covariance() {
        let (l, mut e, i) = run(&["a;b", "1;2", "2;4,5", "3;5", "4;9"], true, Analysis::Correlation);
        near(at(&l, i, "b", 1), 0.957_923_727);
        near(at(&l, i, "b", 2), 1.);
        let mut l = l;
        e.undo(&mut l, false);
        assert_eq!(l.sheets.len(), 1);
        let i = e.analyze(&mut l, 0, Range::read("A1:B5").unwrap(), true, &Analysis::Covariance).unwrap();
        near(at(&l, i, "b", 1), 3.583_333_333);
    }
    #[test]
    fn regressions() {
        // y = 1 + 2a - 3b with a bit of noise added by hand.
        let (l, _, i) = run(&["a;b;y", "1;1;0,1", "2;1;1,9", "3;2;1", "4;1;6,1", "5;3;1,8", "6;2;7,2", "x;2;7"], true, Analysis::Regression { y_first: false, intercept: true });
        assert_eq!(at(&l, i, "Observaciones", 1), 6.);
        near(at(&l, i, "Constante", 1), 1.095);
        near(at(&l, i, "a", 1), 2.055);
        near(at(&l, i, "b", 1), -3.1625);
        assert!(at(&l, i, "R cuadrado", 1) > 0.99);
        // Known: x 1..5, y 2 4 5 4 5: 2.2 + 0.6 x, R² 0.6, error 0.8944, p 0.1240.
        let (l, _, i) = run(&["2;1", "4;2", "5;3", "4;4", "5;5"], false, Analysis::Regression { y_first: true, intercept: true });
        near(at(&l, i, "Constante", 1), 2.2);
        near(at(&l, i, "Constante", 2), 0.938_083_152);
        near(at(&l, i, "Columna B", 1), 0.6);
        near(at(&l, i, "Columna B", 2), 0.282_842_712);
        near(at(&l, i, "Columna B", 4), 0.124_026_956);
        near(at(&l, i, "Error típico", 1), 0.894_427_191);
        near(at(&l, i, "Regresión", 5), 0.124_026_956);
        // A column that is twice another one.
        let (mut l, mut e) = workbook(&["1;2;3", "2;4;5", "3;6;1", "4;8;2", "5;10;2"]);
        let what = Analysis::Regression { y_first: false, intercept: true };
        assert!(e.analyze(&mut l, 0, Range::read("A1:C5").unwrap(), false, &what).unwrap_err().contains("Columna B"));
        assert_eq!(l.sheets.len(), 1);
    }
    #[test]
    fn variance_and_tests() {
        // 6 8 4 5 3 4 / 8 12 9 11 6 8 / 13 9 11 8 7 12: F = 9.3, p = 0.0024.
        let rows = ["6;8;13", "8;12;9", "4;9;11", "5;11;8", "3;6;7", "4;8;12"];
        let (l, _, i) = run(&rows, false, Analysis::Anova);
        near(at(&l, i, "Entre grupos", 1), 84.);
        near(at(&l, i, "Entre grupos", 4), 9.264_705_882);
        near(at(&l, i, "Entre grupos", 5), 0.002_398_777);
        near(at(&l, i, "Entre grupos", 6), 3.682_320_344);
        let (l, _, i) = run(&rows, false, Analysis::AnovaTwo);
        near(at(&l, i, "Total", 1), 152.);
        near(at(&l, i, "Columnas", 1), 84.);
        let rows = ["5;7", "6;9", "7;8", "9;9", "8;12"];
        let (l, _, i) = run(&rows, false, Analysis::TTest { kind: Tails::Paired, difference: 0. });
        near(at(&l, i, "Estadístico t", 1), -2.828_427_125);
        near(at(&l, i, "Probabilidad de dos colas", 1), 0.047_420_656);
        let (l, _, i) = run(&rows, false, Analysis::TTest { kind: Tails::SameVariance, difference: 0. });
        near(at(&l, i, "Estadístico t", 1), -1.825_741_858);
        assert_eq!(at(&l, i, "Grados de libertad", 1), 8.);
        let (l, _, i) = run(&rows, false, Analysis::TTest { kind: Tails::OtherVariance, difference: 0. });
        near(at(&l, i, "Grados de libertad", 1), 7.783_783_784);
        let (l, _, i) = run(&rows, false, Analysis::FTest);
        near(at(&l, i, "F", 1), 2.5 / 3.5);
    }
    #[test]
    fn long_averages() {
        let v: Vec<f64> = (0..1000).map(|i| (i * 7919 % 1009) as f64 + if i == 300 { 1e18 } else { 0. }).collect();
        for k in [2, 64, 65, 100, 333, 500, 999, 1000] {
            let one: Vec<f64> = v.windows(k).map(|w| w.iter().sum::<f64>() / k as f64).collect();
            let all = averages(&v, k);
            assert_eq!(all.len(), one.len(), "{k}");
            assert!(all.iter().zip(&one).all(|(a, b)| (a - b).abs() <= 1e-12 * b.abs()), "{k}");
        }
        let (v, t) = (vec![1.; crate::MAX_ROWS as usize], testdir::CpuTimer::start());
        assert_eq!(averages(&v, 500_000), vec![1.; v.len() - 499_999]);
        assert!(t.elapsed().as_secs() < 6);
    }
    #[test]
    fn histogram_and_moving_average() {
        let (l, mut e, i) = run(&["1", "2", "2", "3", "7", "10", "x"], false, Analysis::Histogram(Some(3)));
        assert_eq!((1..4).map(|f| l.number_at(i, f, 1).unwrap()).collect::<Vec<_>>(), [4., 1., 1.]);
        near(l.number_at(i, 3, 2).unwrap(), 100.);
        assert_eq!(l.sheets[i].objects.len(), 1);
        let mut l = l;
        e.undo(&mut l, false);
        assert_eq!(l.sheets.len(), 1);
        let i = e.analyze(&mut l, 0, Range::read("A1:A7").unwrap(), false, &Analysis::Histogram(None)).unwrap();
        assert_eq!((1..l.sheets[i].used.0).map(|f| l.number_at(i, f, 1).unwrap()).sum::<f64>(), 6.);
        let i = e.analyze(&mut l, 0, Range::read("A1:A7").unwrap(), false, &Analysis::MovingAverage(3)).unwrap();
        near(l.number_at(i, 1, 0).unwrap(), 5. / 3.);
        assert_eq!(l.sheets[i].used.0, 5);
    }
}
