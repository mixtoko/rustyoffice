//! Solver: the values of some cells that make a formula as large or as small as possible, or
//! equal to a value, under some conditions. If everything is linear it uses the simplex method,
//! with branching for whole numbers; if not, a quasi-Newton search with penalties.
use crate::edit::{Content, Editor, R};
use crate::eval::{cell_value, Value};
use crate::goal::CellPos;
use crate::{Range, Workbook};
use std::cell::Cell;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Goal {
    Max,
    Min,
    Value(f64),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relation {
    AtMost,
    Equal,
    AtLeast,
    /// A whole number, or 0 or 1; without a right side.
    Whole,
    Binary,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Value(f64),
    /// A cell for all, or a range as large as the left one.
    Cells(usize, Range),
}
#[derive(Clone, Debug)]
pub struct Limit {
    pub left: (usize, Range),
    pub relation: Relation,
    pub right: Side,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    /// The simplex if the model is linear.
    Automatic,
    Linear,
    Nonlinear,
}
#[derive(Clone, Debug)]
pub struct Model {
    pub formula: CellPos,
    pub goal: Goal,
    pub variables: Vec<(usize, Range)>,
    pub limits: Vec<Limit>,
    /// The variables cannot be negative.
    pub positive: bool,
    pub method: Method,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Solution {
    pub values: Vec<(CellPos, f64)>,
    pub result: f64,
    /// It came from the simplex: there is nothing better.
    pub linear: bool,
}

const MAX_VARIABLES: usize = 200;
const MAX_LIMITS: usize = 1000;
const TIME: Duration = Duration::from_secs(30);
const EPS: f64 = 1e-9;

/// The end of the time, and whoever wants to know how it goes or to stop it.
struct Watch<'a> {
    until: Instant,
    /// Gets the best result so far; true to stop.
    ask: &'a dyn Fn(Option<f64>) -> bool,
    best: Cell<Option<f64>>,
}
impl Watch<'_> {
    fn stopped(&self) -> bool {
        (self.ask)(self.best.get())
    }
    fn over(&self) -> bool {
        self.stopped() || Instant::now() > self.until
    }
}

fn cells(v: &[(usize, Range)], max: usize) -> R<Vec<CellPos>> {
    let mut o: Vec<CellPos> = vec![];
    for (i, r) in v {
        if (r.f1 - r.f0 + 1) as u64 * (r.c1 - r.c0 + 1) as u64 > max as u64 || o.len() > max {
            return Err(format!("Son demasiadas celdas: caben {max}"));
        }
        for p in (r.f0..=r.f1).flat_map(|f| (r.c0..=r.c1).map(move |c| (*i, f, c))) {
            if !o.contains(&p) {
                o.push(p);
            }
        }
    }
    Ok(o)
}

/// `coefficients · x (<=, =, >=) value`.
#[derive(Clone, Debug)]
struct Row {
    a: Vec<f64>,
    relation: Relation,
    b: f64,
}

enum Outcome {
    Best(Vec<f64>),
    Impossible,
    Unbounded,
}

/// Two-phase simplex for `min c·x`, with `x >= 0`.
fn simplex(c: &[f64], rows: &[Row], watch: &Watch) -> R<Outcome> {
    let n = c.len();
    let m = rows.len();
    // Slacks first, then one artificial variable for each row that needs it.
    let slacks = rows.iter().filter(|r| r.relation != Relation::Equal).count();
    let width = n + slacks + m;
    let mut t = vec![vec![0f64; width + 1]; m];
    let mut basis = vec![0usize; m];
    let mut s = n;
    let mut artificial = n + slacks;
    let first = artificial;
    for (i, r) in rows.iter().enumerate() {
        let k = if r.b < 0. { -1. } else { 1. };
        for j in 0..n {
            t[i][j] = r.a[j] * k;
        }
        t[i][width] = r.b * k;
        let sign = match r.relation {
            Relation::AtMost => 1.,
            Relation::AtLeast => -1.,
            _ => 0.,
        } * k;
        if sign != 0. {
            t[i][s] = sign;
            if sign > 0. {
                basis[i] = s;
            }
            s += 1;
        }
        if sign <= 0. {
            t[i][artificial] = 1.;
            basis[i] = artificial;
            artificial += 1;
        }
    }
    let mut steps = 0usize;
    // Minimizes `cost` over the first `limit` columns. False if there is no bound.
    let mut run = |t: &mut Vec<Vec<f64>>, basis: &mut Vec<usize>, cost: &[f64], limit: usize| -> R<bool> {
        let mut z = vec![0f64; width + 1];
        z[..cost.len()].copy_from_slice(cost);
        for (i, b) in basis.iter().enumerate() {
            let k = cost.get(*b).copied().unwrap_or(0.);
            if k != 0. {
                (0..=width).for_each(|j| z[j] -= k * t[i][j]);
            }
        }
        loop {
            steps += 1;
            if steps % 32 == 0 && watch.over() {
                return Err("Se tarda demasiado en encontrar la solución".into());
            }
            // The best column; after many steps, the first one, which never goes in circles.
            let candidates = (0..limit).filter(|j| z[*j] < -EPS);
            let col = if steps < 2000 { candidates.min_by(|a, b| z[*a].total_cmp(&z[*b])) } else { candidates.into_iter().next() };
            let Some(col) = col else { return Ok(true) };
            let mut row: Option<(usize, f64)> = None;
            for i in 0..t.len() {
                if t[i][col] > EPS {
                    let q = t[i][width] / t[i][col];
                    if row.is_none_or(|(k, w)| q < w - 1e-12 || (q - w).abs() <= 1e-12 && basis[i] < basis[k]) {
                        row = Some((i, q));
                    }
                }
            }
            let Some((row, _)) = row else { return Ok(false) };
            pivot(t, &mut z, row, col);
            basis[row] = col;
        }
    };
    if artificial > first {
        let mut cost = vec![0.; width];
        (first..artificial).for_each(|j| cost[j] = 1.);
        run(&mut t, &mut basis, &cost, artificial)?;
        let left: f64 = basis.iter().enumerate().filter(|b| *b.1 >= first).map(|(i, _)| t[i][width]).sum();
        let scale = rows.iter().map(|r| r.b.abs()).fold(1., f64::max);
        if left > 1e-7 * scale {
            return Ok(Outcome::Impossible);
        }
        // Artificial variables that are still in, at zero, leave their place to another.
        for i in 0..m {
            if basis[i] >= first {
                if let Some(j) = (0..first).find(|j| t[i][*j].abs() > EPS) {
                    pivot(&mut t, &mut vec![0.; width + 1], i, j);
                    basis[i] = j;
                }
            }
        }
    }
    if !run(&mut t, &mut basis, c, first)? {
        return Ok(Outcome::Unbounded);
    }
    let mut x = vec![0.; n];
    basis.iter().enumerate().filter(|b| *b.1 < n).for_each(|(i, b)| x[*b] = t[i][width].max(0.));
    Ok(Outcome::Best(x))
}
fn pivot(t: &mut [Vec<f64>], z: &mut Vec<f64>, row: usize, col: usize) {
    let k = t[row][col];
    t[row].iter_mut().for_each(|x| *x /= k);
    let base = t[row].clone();
    for r in t.iter_mut().enumerate().filter(|r| r.0 != row).map(|r| r.1).chain(std::iter::once(z)) {
        let k = r[col];
        if k != 0. {
            r.iter_mut().zip(&base).for_each(|(x, b)| *x -= k * b);
            r[col] = 0.;
        }
    }
}

/// `min c·x` where each variable can be negative (`free`) or has to be whole.
/// `sign` and `base` turn it into the result of the formula.
fn linear(c: &[f64], rows: Vec<Row>, free: bool, whole: &[bool], (sign, base): (f64, f64), watch: &Watch) -> R<Vec<f64>> {
    let n = c.len();
    // A free variable is the difference of two that are not.
    let split = |v: &[f64]| -> Vec<f64> { if free { v.iter().copied().chain(v.iter().map(|x| -x)).collect() } else { v.to_vec() } };
    let cost = split(c);
    let mut best: Option<(f64, Vec<f64>)> = None;
    let mut queue = vec![rows];
    let mut first = true;
    while let Some(rows) = queue.pop() {
        if watch.over() {
            return best.map(|b| b.1).ok_or_else(|| "Se tarda demasiado en encontrar la solución".into());
        }
        let wide: Vec<Row> = rows.iter().map(|r| Row { a: split(&r.a), ..*r }).collect();
        let x = match simplex(&cost, &wide, watch)? {
            Outcome::Best(x) => x,
            Outcome::Unbounded if first => return Err("No hay límite: el resultado puede ser tan grande como se quiera".into()),
            Outcome::Impossible if first => return Err("No hay ningún valor que cumpla todas las condiciones".into()),
            _ => continue,
        };
        first = false;
        let x: Vec<f64> = (0..n).map(|j| if free { x[j] - x[j + n] } else { x[j] }).collect();
        let z: f64 = x.iter().zip(c).map(|(a, b)| a * b).sum();
        if best.as_ref().is_some_and(|b| z >= b.0 - 1e-9 * b.0.abs().max(1.)) {
            continue;
        }
        // The one furthest from a whole number is split in two.
        let far = |x: f64| (x - x.round()).abs();
        match (0..n).filter(|j| whole[*j] && far(x[*j]) > 1e-6).max_by(|a, b| far(x[*a]).total_cmp(&far(x[*b]))) {
            None => {
                let x = x.iter().zip(whole).map(|(x, w)| if *w { x.round() } else { *x }).collect();
                watch.best.set((sign != 0.).then_some(sign * z + base));
                best = Some((z, x));
            }
            Some(j) => {
                let mut a = vec![0.; n];
                a[j] = 1.;
                for (relation, b) in [(Relation::AtLeast, x[j].ceil()), (Relation::AtMost, x[j].floor())] {
                    let mut r = rows.clone();
                    r.push(Row { a: a.clone(), relation, b });
                    queue.push(r);
                }
            }
        }
    }
    best.map(|b| b.1).ok_or_else(|| "No hay ningún valor que cumpla todas las condiciones".into())
}

/// What the sheet gives with some values: the formula, and how far each condition is from
/// being met exactly (left side minus right side).
type Probe<'a> = dyn FnMut(&[f64]) -> Option<(f64, Vec<f64>)> + 'a;

/// Searches from `x0`: quasi-Newton steps (BFGS) over the formula plus a penalty for what is
/// not met, which grows (augmented Lagrangian).
fn nonlinear(f: &mut Probe, goal: Goal, kinds: &[Relation], positive: bool, x0: Vec<f64>, watch: &Watch) -> R<Vec<f64>> {
    let n = x0.len();
    let sign = if goal == Goal::Max { -1. } else { 1. };
    let m = kinds.len();
    let mut multipliers = vec![0f64; m];
    let mut weight = 10f64;
    let clip = |x: &mut Vec<f64>| {
        if positive {
            x.iter_mut().for_each(|v| *v = v.max(0.));
        }
    };
    // Positive when it is not met.
    let excess = |k: Relation, d: f64| match k {
        Relation::AtMost => d,
        Relation::AtLeast => -d,
        _ => d,
    };
    let mut x = x0;
    clip(&mut x);
    if f(&x).is_none() {
        return Err("Con los valores de ahora la fórmula da error: empieza con otros".into());
    }
    let mut best: Option<(f64, Vec<f64>)> = None;
    for _round in 0..25 {
        let mut merit = |f: &mut Probe, x: &[f64]| -> f64 {
            let Some((y, d)) = f(x) else { return f64::INFINITY };
            let mut z = match goal {
                Goal::Value(v) => (y - v) * (y - v),
                _ => sign * y,
            };
            for i in 0..m {
                let e = excess(kinds[i], d[i]);
                let t = multipliers[i] + weight * e;
                z += if kinds[i] == Relation::Equal { (t * t - multipliers[i] * multipliers[i]) / (2. * weight) } else { (t.max(0.) * t.max(0.) - multipliers[i] * multipliers[i]) / (2. * weight) };
            }
            if z.is_finite() { z } else { f64::INFINITY }
        };
        let slope = |merit: &mut dyn FnMut(&mut Probe, &[f64]) -> f64, f: &mut Probe, x: &[f64], y: f64| -> Vec<f64> {
            (0..n)
                .map(|j| {
                    let h = 1e-6 * x[j].abs().max(1.);
                    let mut a = x.to_vec();
                    a[j] = x[j] + h;
                    let up = merit(f, &a);
                    if positive && x[j] - h < 0. || !up.is_finite() {
                        a[j] = if up.is_finite() { a[j] } else { x[j] - h };
                        let w = if up.is_finite() { up } else { merit(f, &a) };
                        return if w.is_finite() { (w - y) / (a[j] - x[j]) } else { 0. };
                    }
                    a[j] = x[j] - h;
                    let down = merit(f, &a);
                    if down.is_finite() { (up - down) / (2. * h) } else { (up - y) / h }
                })
                .collect()
        };
        let mut y = merit(f, &x);
        let mut g = slope(&mut merit, f, &x, y);
        let identity = || (0..n).map(|i| (0..n).map(|j| (i == j) as u8 as f64).collect::<Vec<f64>>()).collect::<Vec<_>>();
        let mut b = identity();
        let mut fresh = true;
        for _ in 0..200 {
            if watch.over() {
                break;
            }
            // A variable at zero that would go below stays there.
            let held: Vec<bool> = (0..n).map(|j| positive && x[j] <= 0. && g[j] > 0.).collect();
            let mut d: Vec<f64> = (0..n).map(|i| if held[i] { 0. } else { -(0..n).filter(|j| !held[*j]).map(|j| b[i][j] * g[j]).sum::<f64>() }).collect();
            let mut down: f64 = d.iter().zip(&g).map(|(a, b)| a * b).sum();
            if down >= 0. {
                d = (0..n).map(|i| if held[i] { 0. } else { -g[i] }).collect();
                down = d.iter().zip(&g).map(|(a, b)| a * b).sum();
                b = identity();
                fresh = true;
            }
            if down > -1e-20 {
                break;
            }
            let mut step = if fresh { (1. / d.iter().map(|v| v.abs()).fold(0., f64::max)).min(1.) * x.iter().map(|v| v.abs()).fold(1., f64::max) } else { 1. };
            let mut next = None;
            for _ in 0..50 {
                let mut w: Vec<f64> = x.iter().zip(&d).map(|(a, b)| a + step * b).collect();
                clip(&mut w);
                let z = merit(f, &w);
                if z < y + 1e-4 * step * down.max(-1e300) {
                    next = Some((w, z));
                    break;
                }
                step *= 0.35;
            }
            let Some((w, z)) = next else {
                if fresh {
                    break;
                }
                b = identity();
                fresh = true;
                continue;
            };
            let h = slope(&mut merit, f, &w, z);
            let s: Vec<f64> = w.iter().zip(&x).map(|(a, b)| a - b).collect();
            let q: Vec<f64> = h.iter().zip(&g).map(|(a, b)| a - b).collect();
            let sq: f64 = s.iter().zip(&q).map(|(a, b)| a * b).sum();
            let small = (y - z).abs() <= 1e-13 * y.abs().max(1.) && s.iter().zip(&w).all(|(a, b)| a.abs() <= 1e-10 * b.abs().max(1.));
            if sq > 1e-14 {
                if fresh {
                    // The first step says what size things have.
                    let k = sq / q.iter().map(|v| v * v).sum::<f64>().max(1e-300);
                    b.iter_mut().enumerate().for_each(|(i, r)| r[i] = k);
                    fresh = false;
                }
                let bq: Vec<f64> = (0..n).map(|i| (0..n).map(|j| b[i][j] * q[j]).sum()).collect();
                let qbq: f64 = q.iter().zip(&bq).map(|(a, b)| a * b).sum();
                for i in 0..n {
                    for j in 0..n {
                        b[i][j] += (1. + qbq / sq) * s[i] * s[j] / sq - (bq[i] * s[j] + s[i] * bq[j]) / sq;
                    }
                }
            }
            (x, y, g) = (w, z, h);
            if small {
                break;
            }
        }
        let Some((value, d)) = f(&x) else { break };
        let worst = (0..m).map(|i| if kinds[i] == Relation::Equal { d[i].abs() } else { excess(kinds[i], d[i]).max(0.) }).fold(0., f64::max);
        let quality = match goal {
            Goal::Value(v) => (value - v).abs(),
            _ => sign * value,
        };
        if worst <= 1e-6 {
            let done = best.as_ref().is_some_and(|b| (b.0 - quality).abs() <= 1e-9 * quality.abs().max(1.));
            if best.as_ref().is_none_or(|b| quality < b.0) {
                watch.best.set(Some(value));
                best = Some((quality, x.clone()));
            }
            if done || m == 0 {
                break;
            }
        }
        if watch.over() {
            break;
        }
        for i in 0..m {
            let t = multipliers[i] + weight * excess(kinds[i], d[i]);
            multipliers[i] = if kinds[i] == Relation::Equal { t } else { t.max(0.) };
        }
        weight = (weight * if worst > 1e-3 { 5. } else { 2. }).min(1e8);
    }
    let (quality, x) = best.ok_or("No se han encontrado valores que cumplan todas las condiciones")?;
    match goal {
        Goal::Value(v) if quality > 1e-5 * v.abs().max(1.) => Err("No se ha encontrado ningún valor que dé ese resultado".into()),
        _ if !quality.is_finite() || quality < -1e15 => Err("No hay límite: el resultado puede ser tan grande como se quiera".into()),
        _ => Ok(x),
    }
}

/// Looks for the values of the variables, on a copy of the workbook: it can run in another
/// thread. `ask` is called often with the best result so far, and stops the search with true.
pub fn solve(l: &Workbook, m: &Model, ask: &dyn Fn(Option<f64>) -> bool) -> R<Solution> {
    let mut copy = l.clone();
    Editor::scratch(l).solve_on(&mut copy, m, ask)
}

impl Editor {
    fn solve_on(&mut self, l: &mut Workbook, m: &Model, ask: &dyn Fn(Option<f64>) -> bool) -> R<Solution> {
        let formula = |l: &Workbook, p: CellPos| l.sheets.get(p.0).and_then(|h| h.cell(p.1, p.2)).is_some_and(|c| c.formula);
        if !formula(l, m.formula) {
            return Err("La celda objetivo tiene que tener una fórmula".into());
        }
        let vars = cells(&m.variables, MAX_VARIABLES)?;
        if vars.is_empty() {
            return Err("Indica las celdas que pueden cambiar".into());
        }
        if vars.iter().any(|p| formula(l, *p)) {
            return Err("Las celdas que cambian tienen que tener valores, no fórmulas".into());
        }
        let n = vars.len();
        // One condition for each cell.
        enum Right {
            Value(f64),
            Cell(CellPos),
        }
        let mut limits: Vec<(CellPos, Relation, Right)> = vec![];
        let (mut whole, mut binary) = (vec![false; n], vec![false; n]);
        for x in &m.limits {
            let left = cells(&[x.left], MAX_LIMITS)?;
            if matches!(x.relation, Relation::Whole | Relation::Binary) {
                for p in left {
                    let j = vars.iter().position(|v| *v == p).ok_or("Solo pueden ser enteras o binarias las celdas que cambian")?;
                    whole[j] = true;
                    binary[j] |= x.relation == Relation::Binary;
                }
                continue;
            }
            let right = match x.right {
                Side::Value(_) => vec![],
                Side::Cells(i, r) => cells(&[(i, r)], MAX_LIMITS)?,
            };
            if right.len() > 1 && right.len() != left.len() {
                return Err("Los dos lados de una condición tienen que tener las mismas celdas".into());
            }
            for (k, p) in left.into_iter().enumerate() {
                limits.push((p, x.relation, match x.right {
                    Side::Value(v) => Right::Value(v),
                    _ => Right::Cell(if right.len() == 1 { right[0] } else { right[k] }),
                }));
            }
        }
        if limits.len() > MAX_LIMITS {
            return Err(format!("Son demasiadas condiciones: caben {MAX_LIMITS}"));
        }
        let watch = Watch { until: Instant::now() + TIME, ask, best: Cell::new(None) };
        let start: Vec<f64> = vars.iter().map(|p| l.number_at(p.0, p.1, p.2).unwrap_or(0.)).collect();
        {
            let mut fault = None;
            let mut probe = |x: &[f64]| -> Option<(f64, Vec<f64>)> {
                if watch.stopped() {
                    return None;
                }
                let mut by_sheet: Vec<(usize, Vec<_>)> = vec![];
                for (p, v) in vars.iter().zip(x) {
                    let c = (p.1, p.2, Some(Content::from_value(Value::Num(*v))), None);
                    match by_sheet.iter_mut().find(|b| b.0 == p.0) {
                        Some(b) => b.1.push(c),
                        None => by_sheet.push((p.0, vec![c])),
                    }
                }
                if let Err(e) = self.change_unrecorded(l, by_sheet) {
                    fault = Some(e);
                    return None;
                }
                let num = |p: CellPos| match cell_value(l, &l.sheets[p.0], p.1, p.2) {
                    Value::Num(x) if x.is_finite() => Some(x),
                    Value::Empty => Some(0.),
                    Value::Log(b) => Some(b as u8 as f64),
                    _ => None,
                };
                let y = num(m.formula)?;
                let d = limits.iter().map(|(p, _, r)| Some(num(*p)? - match r { Right::Value(v) => *v, Right::Cell(q) => num(*q)? })).collect::<Option<Vec<f64>>>()?;
                Some((y, d))
            };
            let found = (|| {
                // The coefficients come from changing one variable at a time.
                let mut model = None;
                if m.method != Method::Nonlinear {
                    if let Some((c0, d0)) = probe(&vec![0.; n]) {
                        let mut c = vec![0.; n];
                        let mut a = vec![vec![0.; n]; limits.len()];
                        let mut good = true;
                        for j in 0..n {
                            let mut x = vec![0.; n];
                            x[j] = 1.;
                            let Some((y, d)) = probe(&x) else {
                                good = false;
                                break;
                            };
                            c[j] = y - c0;
                            (0..limits.len()).for_each(|i| a[i][j] = d[i] - d0[i]);
                        }
                        // And two other points say whether that is all there is.
                        let near = |x: f64, y: f64| (x - y).abs() <= 1e-7 * x.abs().max(y.abs()).max(1.);
                        for t in 0..2 {
                            if !good {
                                break;
                            }
                            let x: Vec<f64> = (0..n).map(|j| if t == 0 { 3. + (j * 7 % 11) as f64 * 1.75 } else { 40. - (j * 5 % 13) as f64 * 2.5 }).collect();
                            let dot = |v: &[f64]| v.iter().zip(&x).map(|(a, b)| a * b).sum::<f64>();
                            good = probe(&x).is_some_and(|(y, d)| near(y, c0 + dot(&c)) && (0..limits.len()).all(|i| near(d[i], d0[i] + dot(&a[i]))));
                        }
                        if good {
                            model = Some((c, c0, a, d0));
                        }
                    }
                }
                if model.is_none() && m.method == Method::Linear {
                    return Err("El modelo no es lineal: elige el método no lineal".to_string());
                }
                let linear_found = model.is_some();
                let x = match model {
                    Some((c, c0, a, d0)) => {
                        let mut rows: Vec<Row> = limits.iter().enumerate().map(|(i, x)| Row { a: a[i].clone(), relation: x.1, b: -d0[i] }).collect();
                        for j in (0..n).filter(|j| binary[*j]) {
                            let mut a = vec![0.; n];
                            a[j] = 1.;
                            rows.push(Row { a: a.clone(), relation: Relation::AtMost, b: 1. });
                            if !m.positive {
                                rows.push(Row { a, relation: Relation::AtLeast, b: 0. });
                            }
                        }
                        let k = match m.goal {
                            Goal::Max => -1.,
                            Goal::Min => 1.,
                            Goal::Value(_) => 0.,
                        };
                        let cost: Vec<f64> = match m.goal {
                            Goal::Min => c,
                            Goal::Max => c.iter().map(|x| -x).collect(),
                            Goal::Value(v) => {
                                rows.push(Row { a: c, relation: Relation::Equal, b: v - c0 });
                                vec![0.; n]
                            }
                        };
                        linear(&cost, rows, !m.positive, &whole, (k, c0), &watch)?
                    }
                    None => {
                        if whole.iter().any(|w| *w) {
                            return Err("Con números enteros el modelo tiene que ser lineal".into());
                        }
                        let kinds: Vec<Relation> = limits.iter().map(|x| x.1).collect();
                        let tries = [start.clone(), start.iter().map(|v| if *v == 0. { 1. } else { v * 1.5 }).collect()];
                        let mut best: R<(f64, Vec<f64>)> = Err(String::new());
                        for (k, x0) in tries.into_iter().enumerate() {
                            let r = nonlinear(&mut probe, m.goal, &kinds, m.positive, x0, &watch);
                            match r {
                                Ok(x) => {
                                    let y = probe(&x).map_or(f64::NAN, |y| y.0);
                                    let worse = |old: f64| match m.goal {
                                        Goal::Max => y <= old,
                                        Goal::Min => y >= old,
                                        Goal::Value(v) => (y - v).abs() >= (old - v).abs(),
                                    };
                                    if best.as_ref().map_or(true, |b| !worse(b.0)) {
                                        best = Ok((y, x));
                                    }
                                }
                                Err(e) if k == 0 => best = Err(e),
                                _ => {}
                            }
                        }
                        best?.1
                    }
                };
                // 25 rather than 24.99999999, if nothing gets worse.
                let round: Vec<f64> = x.iter().map(|v| { let k = 10f64.powi(6 - (v.abs().max(1e-6).log10().floor() as i32).clamp(-6, 6)); (v * k).round() / k }).collect();
                let met = |d: &[f64]| limits.iter().zip(d).all(|(x, d)| match x.1 {
                    Relation::AtMost => *d <= 1e-9,
                    Relation::AtLeast => *d >= -1e-9,
                    _ => d.abs() <= 1e-9,
                });
                let (y, _) = probe(&x).ok_or("La fórmula da error cerca de la solución")?;
                let fine = |z: f64| match m.goal {
                    Goal::Max => z >= y - 1e-9 * y.abs().max(1.),
                    Goal::Min => z <= y + 1e-9 * y.abs().max(1.),
                    Goal::Value(v) => (z - v).abs() <= (y - v).abs() + 1e-12,
                };
                let (x, y) = match probe(&round) {
                    Some((z, d)) if fine(z) && met(&d) => (round, z),
                    _ => (x, y),
                };
                Ok(Solution { values: vars.iter().copied().zip(x).collect(), result: y, linear: linear_found })
            })();
            match (found, fault) {
                (Err(_), Some(e)) => Err(e),
                (found, _) => found,
            }
        }
    }
    /// Writes the values of a solution, in one step.
    pub fn apply_solution(&mut self, l: &mut Workbook, x: &Solution) -> R<()> {
        let first = x.values.first().ok_or("La solución está vacía")?.0;
        self.whole(l, (first.0, Range::single(first.1, first.2)), |s, l| {
            let mut all: Vec<(usize, Vec<_>)> = vec![];
            for (p, v) in &x.values {
                let c = (p.1, p.2, Some(Content::from_value(Value::Num(*v))), None);
                match all.iter_mut().find(|b| b.0 == p.0) {
                    Some(b) => b.1.push(c),
                    None => all.push((p.0, vec![c])),
                }
            }
            s.change_unrecorded(l, all).map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    fn r(s: &str) -> (usize, Range) {
        (0, Range::read(s).unwrap())
    }
    fn values(s: &Solution) -> Vec<f64> {
        s.values.iter().map(|v| v.1).collect()
    }
    fn close(a: &[f64], b: &[f64], e: f64) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= e)
    }

    #[test]
    fn linear_models() {
        // Max 3x + 5y; x <= 4; 2y <= 12; 3x + 2y <= 18. x = 2, y = 6, 36.
        let (mut l, mut e) = workbook(&["0;0;=3*A1+5*B1", "=A1;4;", "=2*B1;12;", "=3*A1+2*B1;18;"]);
        let mut m = Model {
            formula: (0, 0, 2),
            goal: Goal::Max,
            variables: vec![r("A1:B1")],
            limits: vec![Limit { left: r("A2:A4"), relation: Relation::AtMost, right: Side::Cells(0, r("B2:B4").1) }],
            positive: true,
            method: Method::Automatic,
        };
        let version = e.version();
        let s = solve(&l, &m, &|_| false).unwrap();
        assert!(s.linear && s.result == 36. && values(&s) == [2., 6.], "{s:?}");
        assert_eq!((e.version(), l.number_at(0, 0, 0)), (version, Some(0.)));
        e.apply_solution(&mut l, &s).unwrap();
        assert_eq!(l.number_at(0, 0, 2), Some(36.));
        e.undo(&mut l, false);
        assert_eq!(l.number_at(0, 0, 2), Some(0.));
        // The other way: at least 5 of x cannot be.
        m.limits.push(Limit { left: r("A1"), relation: Relation::AtLeast, right: Side::Value(5.) });
        assert!(solve(&l, &m, &|_| false).unwrap_err().contains("condiciones"));
        m.limits.clear();
        assert!(solve(&l, &m, &|_| false).unwrap_err().contains("límite"));
        // Free variables and an equality: min x + y with x + 2y = 3 and y <= 5: x = -7.
        let (l, _) = workbook(&["0;0;=A1+B1;=A1+2*B1"]);
        let m = Model {
            formula: (0, 0, 2),
            goal: Goal::Min,
            variables: vec![r("A1"), r("B1")],
            limits: vec![Limit { left: r("D1"), relation: Relation::Equal, right: Side::Value(3.) }, Limit { left: r("B1"), relation: Relation::AtMost, right: Side::Value(5.) }],
            positive: false,
            method: Method::Linear,
        };
        let s = solve(&l, &m, &|_| false).unwrap();
        assert!(close(&values(&s), &[-7., 5.], 1e-9), "{s:?}");
    }
    #[test]
    fn whole_numbers() {
        // Knapsack: weights 5 4 6 3, values 10 40 30 50, up to 10: the second and the last, 90.
        let (l, _) = workbook(&["0;0;0;0", "5;4;6;3", "10;40;30;50", "=SUMPRODUCT(A1:D1,A2:D2);=SUMPRODUCT(A1:D1,A3:D3);;"]);
        let mut m = Model {
            formula: (0, 3, 1),
            goal: Goal::Max,
            variables: vec![r("A1:D1")],
            limits: vec![Limit { left: r("A4"), relation: Relation::AtMost, right: Side::Value(10.) }, Limit { left: r("A1:D1"), relation: Relation::Binary, right: Side::Value(0.) }],
            positive: true,
            method: Method::Automatic,
        };
        let s = solve(&l, &m, &|_| false).unwrap();
        assert_eq!((values(&s), s.result), (vec![0., 1., 0., 1.], 90.));
        // Whole, not binary: three of the last one.
        m.limits[1].relation = Relation::Whole;
        assert_eq!(solve(&l, &m, &|_| false).unwrap().result, 150.);
    }
    #[test]
    fn nonlinear_models() {
        // Rosenbrock.
        let (l, _) = workbook(&["-1,2;1;=(1-A1)^2+100*(B1-A1^2)^2;=A1+B1;=A1*B1"]);
        let mut m = Model { formula: (0, 0, 2), goal: Goal::Min, variables: vec![r("A1:B1")], limits: vec![], positive: false, method: Method::Automatic };
        let s = solve(&l, &m, &|_| false).unwrap();
        assert!(!s.linear && close(&values(&s), &[1., 1.], 1e-4), "{s:?}");
        // The largest rectangle with half a perimeter of 10.
        m.formula = (0, 0, 4);
        m.goal = Goal::Max;
        m.positive = true;
        m.limits = vec![Limit { left: r("D1"), relation: Relation::AtMost, right: Side::Value(10.) }];
        let s = solve(&l, &m, &|_| false).unwrap();
        assert!(close(&values(&s), &[5., 5.], 1e-3) && (s.result - 25.).abs() < 1e-3, "{s:?}");
        // A value.
        m.goal = Goal::Value(12.);
        let s = solve(&l, &m, &|_| false).unwrap();
        assert!((s.result - 12.).abs() < 1e-3, "{s:?}");
        m.method = Method::Linear;
        assert!(solve(&l, &m, &|_| false).is_err());
    }
    #[test]
    fn it_can_be_stopped() {
        let (l, _) = workbook(&["-1,2;1;=(1-A1)^2+100*(B1-A1^2)^2"]);
        let m = Model { formula: (0, 0, 2), goal: Goal::Min, variables: vec![r("A1:B1")], limits: vec![], positive: false, method: Method::Nonlinear };
        let n = Cell::new(0);
        let ask = |_| {
            n.set(n.get() + 1);
            n.get() > 40
        };
        assert!(solve(&l, &m, &ask).is_err());
        // It leaves soon after being told.
        assert!(n.get() < 5000, "{}", n.get());
    }
}
