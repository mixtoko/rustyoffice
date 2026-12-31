//! More analyses: sampling, exponential smoothing, the z test and the chi-square test of
//! independence.
use super::{label, n, t, Report, Sums};
use crate::edit::R;
use crate::eval::{erfc, normal_inv, Value};
use crate::sheet_extras::Random;

/// More degrees of freedom than these are not added up one by one.
const MANY: usize = 200;

/// Probability of a chi-square as large, with whole degrees of freedom.
pub(crate) fn chi_right(x: f64, df: usize) -> f64 {
    if x <= 0. {
        return 1.;
    }
    // Each two degrees add a term to the tail of one (or none).
    let h = x / 2.;
    if df > MANY {
        return crate::eval::gamma_right(df as f64 / 2., h);
    }
    let mut sum = if df % 2 == 1 { erfc(h.sqrt()) } else { 0. };
    let (mut k, mut log) = if df % 2 == 1 { (0.5, 0.5 * h.ln() - h - (std::f64::consts::PI.sqrt() / 2.).ln()) } else { (0., -h) };
    while k < df as f64 / 2. - 0.25 {
        sum += log.exp();
        k += 1.;
        log += (h / k).ln();
    }
    sum.min(1.)
}

/// The rows to take: every `step`, or `count` of them at random, in their order.
pub(super) fn sample(rows: usize, every: Option<usize>, count: usize, seed: u64) -> R<Vec<usize>> {
    if let Some(k) = every {
        if !(1..=rows).contains(&k) {
            return Err("El periodo va de 1 a la cantidad de filas".into());
        }
        return Ok((k - 1..rows).step_by(k).collect());
    }
    if !(1..=rows).contains(&count) {
        return Err("La muestra tiene que ser más pequeña que los datos".into());
    }
    // Each row is taken with the probability that gives exactly `count`.
    let mut r = Random(seed);
    let mut v = Vec::with_capacity(count);
    for i in 0..rows {
        if r.below(rows - i) < count - v.len() {
            v.push(i);
        }
    }
    Ok(v)
}

/// Each value with what it adds to the previous ones, more the higher `alpha` is.
pub(super) fn smoothing(names: &[String], cols: &[Vec<f64>], alpha: f64) -> R<Report> {
    if !(alpha > 0. && alpha <= 1.) {
        return Err("El factor va de 0 a 1".into());
    }
    let smooth = |c: &Vec<f64>| {
        let mut last = c.first().copied().unwrap_or(0.);
        c.iter().map(|x| { last = alpha * x + (1. - alpha) * last; last }).collect::<Vec<f64>>()
    };
    let v: Vec<Vec<f64>> = cols.iter().map(smooth).collect();
    let mut o = Report(vec![names.iter().map(t).collect()]);
    let longest = v.iter().map(Vec::len).max().unwrap_or(0);
    o.0.extend((0..longest).map(|f| v.iter().map(|c| c.get(f).map_or(Value::Empty, |x| n(*x))).collect()));
    Ok(o)
}

/// Discrete Fourier transform of each column, of any length. The inverse is of a real column and,
/// if there is another, an imaginary one.
pub(super) fn fourier(names: &[String], cols: &[Vec<f64>], inverse: bool) -> R<Report> {
    if inverse && cols.len() > 2 {
        return Err("Para la inversa elige una columna con la parte real y, si la hay, otra con la imaginaria".into());
    }
    let mut o = Report::default();
    let mut v: Vec<Vec<f64>> = vec![];
    let parts = ["Parte real", "Parte imaginaria", "Amplitud"];
    if !inverse {
        o.0.push(names.iter().flat_map(|x| [t(x), Value::Empty, Value::Empty]).collect());
    }
    o.0.push(cols.iter().take(if inverse { 1 } else { cols.len() }).flat_map(|_| parts.map(|p| t(label(p)))).collect());
    for c in if inverse { &cols[..1] } else { cols } {
        let (mut re, mut im) = (c.clone(), if inverse && cols.len() > 1 { cols[1].clone() } else { vec![0.; c.len()] });
        if re.len() > 1 {
            crate::eval::transform(&mut re, &mut im, inverse);
        }
        if inverse {
            let k = re.len().max(1) as f64;
            re.iter_mut().chain(&mut im).for_each(|x| *x /= k);
        }
        let size = re.iter().zip(&im).map(|(a, b)| a.hypot(*b)).collect();
        v.extend([re, im, size]);
    }
    let longest = v.iter().map(Vec::len).max().unwrap_or(0);
    o.0.extend((0..longest).map(|f| v.iter().map(|c| c.get(f).map_or(Value::Empty, |x| n(*x))).collect()));
    Ok(o)
}

/// The means of two samples whose variances are known, or taken from them.
pub(super) fn z_test(names: &[String], a: &[f64], b: &[f64], difference: f64, known: [Option<f64>; 2]) -> R<Report> {
    if a.len() < 2 || b.len() < 2 {
        return Err("Hacen falta al menos dos números en cada columna".into());
    }
    let (x, y) = (Sums::new(a), Sums::new(b));
    let (p, q) = (known[0].unwrap_or(x.variance()), known[1].unwrap_or(y.variance()));
    let z = (x.mean - y.mean - difference) / (p / x.n + q / y.n).sqrt();
    if p < 0. || q < 0. || !z.is_finite() {
        return Err("Los datos no varían: no hay nada que comparar".into());
    }
    let mut o = Report::default();
    o.text(&["Prueba z de dos medias"]);
    o.gap();
    o.0.push(vec![Value::Empty, t(&names[0]), t(&names[1])]);
    o.row("Media", [x.mean, y.mean]);
    o.row("Varianza", [p, q]);
    o.row("Observaciones", [x.n, y.n]);
    o.gap();
    o.row("Diferencia supuesta", [difference]);
    o.row("Estadístico z", [z]);
    let tail = 0.5 * erfc(z.abs() / std::f64::consts::SQRT_2);
    o.row("Probabilidad de una cola", [tail]);
    o.row("z crítico de una cola al 5 %", [normal_inv(0.95)]);
    o.row("Probabilidad de dos colas", [2. * tail]);
    o.row("z crítico de dos colas al 5 %", [normal_inv(0.975)]);
    Ok(o)
}

/// Whether the rows and the columns of a table of counts have to do with each other.
pub(super) fn independence(names: &[String], cols: &[Vec<f64>]) -> R<Report> {
    let (c, r) = (cols.len(), cols[0].len());
    if c < 2 || r < 2 {
        return Err("Hacen falta al menos dos filas y dos columnas con números".into());
    }
    let by_col: Vec<f64> = cols.iter().map(|v| v.iter().sum()).collect();
    let by_row: Vec<f64> = (0..r).map(|i| cols.iter().map(|v| v[i]).sum()).collect();
    let total: f64 = by_col.iter().sum();
    if cols.iter().flatten().any(|x| *x < 0.) || by_col.iter().chain(&by_row).any(|x| *x <= 0.) {
        return Err("Los recuentos no pueden ser negativos, y cada fila y columna necesita alguno".into());
    }
    let expected = |i: usize, j: usize| by_row[i] * by_col[j] / total;
    let chi: f64 = (0..r).flat_map(|i| (0..c).map(move |j| (i, j))).map(|(i, j)| (cols[j][i] - expected(i, j)).powi(2) / expected(i, j)).sum();
    let df = (r - 1) * (c - 1);
    let mut o = Report::default();
    o.text(&["Prueba ji cuadrado de independencia"]);
    o.gap();
    o.row("Ji cuadrado", [chi]);
    o.row("Grados de libertad", [df as f64]);
    o.row("Probabilidad", [chi_right(chi, df)]);
    o.row("Ji cuadrado crítico al 5 %", [super::inverse(|x| chi_right(x, df), 0.05)]);
    o.gap();
    o.text(&["Valores esperados"]);
    o.0.push(names.iter().map(t).collect());
    o.0.extend((0..r).map(|i| (0..c).map(|j| n(expected(i, j))).collect()));
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-8, "{a} {b}");
    }
    #[test]
    fn chi_square_tails() {
        near(chi_right(3.841_458_820_694_124, 1), 0.05);
        near(chi_right(5.991_464_547_107_98, 2), 0.05);
        near(chi_right(18.307_038_053_275_14, 10), 0.05);
        near(chi_right(24.995_790_139_728_616, 15), 0.05);
        // Those added up go on as the others.
        near(chi_right(200., MANY), crate::eval::gamma_right(MANY as f64 / 2., 100.));
        let t = testdir::CpuTimer::start();
        let x = super::super::inverse(|x| chi_right(x, 100_000_000), 0.05);
        assert!((x - 100_023_262.9).abs() < 5. && t.elapsed().as_secs() < 6, "{x} {:?}", t.elapsed());
        assert!(chi_right(1e6, 3) < 1e-300 && chi_right(0., 3) == 1.);
    }
    #[test]
    fn samples() {
        assert_eq!(sample(10, Some(3), 0, 0).unwrap(), [2, 5, 8]);
        for seed in 0..50 {
            let v = sample(20, None, 7, seed).unwrap();
            assert!(v.len() == 7 && v.windows(2).all(|w| w[0] < w[1]) && v[6] < 20);
        }
        assert_eq!(sample(4, None, 4, 1).unwrap(), [0, 1, 2, 3]);
        assert!(sample(4, None, 5, 1).is_err() && sample(4, Some(0), 1, 1).is_err());
    }
    #[test]
    fn there_and_back() {
        let v = vec![1., 2., 4., 0., -3.];
        let o = fourier(&["a".into()], &[v.clone()], false).unwrap();
        let col = |o: &Report, from: usize, c: usize| o.0[from..].iter().map(|r| if let Value::Num(x) = r[c] { x } else { panic!() }).collect::<Vec<f64>>();
        assert!((col(&o, 2, 0)[0] - 4.).abs() < 1e-9 && col(&o, 2, 1)[0].abs() < 1e-9);
        let back = fourier(&["a".into(), "b".into()], &[col(&o, 2, 0), col(&o, 2, 1)], true).unwrap();
        assert!(col(&back, 1, 0).iter().zip(&v).all(|(a, b)| (a - b).abs() < 1e-9));
    }
    #[test]
    fn smoothing_and_tests() {
        let names = ["a".to_string(), "b".to_string()];
        let o = smoothing(&names[..1], &[vec![10., 20., 30.]], 0.5).unwrap();
        assert_eq!(o.0[1..].iter().map(|r| r[0].clone()).collect::<Vec<_>>(), [Value::Num(10.), Value::Num(15.), Value::Num(22.5)]);
        assert!(smoothing(&names[..1], &[vec![1.]], 1.5).is_err());
        let o = z_test(&names, &[1., 2., 3., 4.], &[2., 3., 4., 5.], 0., [Some(1.), Some(1.)]).unwrap();
        let find = |o: &Report, s: &str| o.0.iter().find(|r| r.first() == Some(&t(s))).and_then(|r| match r[1] { Value::Num(x) => Some(x), _ => None }).unwrap();
        near(find(&o, "Estadístico z"), -2f64.sqrt());
        near(find(&o, "Probabilidad de dos colas"), 0.157_299_207_05);
        // 10 20 / 30 5: expected 18.46 11.54 / 21.54 13.46.
        let o = independence(&names, &[vec![10., 30.], vec![20., 5.]]).unwrap();
        near(find(&o, "Ji cuadrado"), 18.726_190_476);
        assert_eq!(find(&o, "Grados de libertad"), 1.);
        assert!(independence(&names, &[vec![0., 0.], vec![1., 1.]]).is_err());
    }
}
