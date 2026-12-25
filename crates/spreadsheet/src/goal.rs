//! Tools > Goal seek, and Data > Descriptive statistics.
use crate::edit::{Content, Editor, R};
use crate::eval::Value;
use crate::{letters, Workbook, Range};

/// Cell of a sheet: sheet, row and column.
pub type CellPos = (usize, u32, u32);

/// What goal seek found: the value for the variable cell and what the formula gives with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub x: f64,
    pub result: f64,
}

const MAX_EVALUATIONS: usize = 400;

impl Editor {
    /// Finds the value of `variable` that makes `formula` give `goal`. Nothing changes:
    /// the caller writes the value if the user wants it.
    pub fn goal_seek(&mut self, l: &mut Workbook, formula: CellPos, goal: f64, variable: CellPos) -> R<Found> {
        let (fh, ff, fc) = formula;
        let (vh, vf, vc) = variable;
        if l.sheets.get(fh).and_then(|h| h.cell(ff, fc)).is_none_or(|c| !c.formula) {
            return Err("La celda de la fórmula tiene que tener una fórmula".into());
        }
        let Some(h) = l.sheets.get(vh) else { return Err("No existe esa hoja".into()) };
        if h.cell(vf, vc).is_some_and(|c| c.formula) {
            return Err("La celda variable tiene que tener un valor, no una fórmula".into());
        }
        if !goal.is_finite() {
            return Err("Escribe el valor buscado".into());
        }
        let x0 = match Editor::content(l, vh, vf, vc).value {
            Value::Num(x) => x,
            _ => 0.,
        };
        let mut found: Result<Found, String> = Err(String::new());
        // Every try runs inside a step that is then thrown away, so the book is left as it was.
        let _: R<()> = self.whole(l, (vh, Range::single(vf, vc)), |s, l| {
            let mut f = |x: f64| -> f64 {
                let c = Content::from_value(Value::Num(x));
                if s.change_unrecorded(l, vec![(vh, vec![(vf, vc, Some(c), None)])]).is_err() {
                    return f64::NAN;
                }
                match crate::eval::cell_value(l, &l.sheets[fh], ff, fc) {
                    Value::Num(y) => y - goal,
                    _ => f64::NAN,
                }
            };
            found = resolve(&mut f, x0, goal).map(|x| {
                let x = rounded(&mut f, x, goal);
                Found { x, result: f(x) + goal }
            });
            Err(String::new())
        });
        found
    }

    /// A new sheet with the statistics of each column of `r`, as live formulas.
    /// With `titles`, the first row of `r` names the columns. Returns the new sheet.
    pub fn statistics(&mut self, l: &mut Workbook, sheet: usize, r: Range, titles: bool) -> R<usize> {
        let data = Range { f0: r.f0 + titles as u32, ..r };
        if data.f0 > data.f1 {
            return Err("Elige los datos, con o sin títulos".into());
        }
        if r.c1 - r.c0 >= 200 {
            return Err("Son demasiadas columnas: elige como mucho 200".into());
        }
        let origin = l.sheets[sheet].name.clone();
        let quoted = if origin.chars().all(|c| c.is_alphanumeric() || c == '_') { origin.clone() } else { format!("'{}'", origin.replace('\'', "''")) };
        const ROWS: [(&str, &str); 13] = [
            ("Media", "AVERAGE"),
            ("Error típico", ""),
            ("Mediana", "MEDIAN"),
            ("Moda", "MODE"),
            ("Desviación estándar", "STDEV.S"),
            ("Varianza", "VAR.S"),
            ("Curtosis", "KURT"),
            ("Coeficiente de asimetría", "SKEW"),
            ("Rango", ""),
            ("Mínimo", "MIN"),
            ("Máximo", "MAX"),
            ("Suma", "SUM"),
            ("Cuenta", "COUNT"),
        ];
        self.whole(l, (sheet, r), |s, l| {
            let n = l.sheets.len();
            let i = s.unrecorded(|s| s.add_sheet(l, n - 1))?;
            let name = (1..).map(|k| { let t = crate::labels::label("Estadísticas"); if k == 1 { t.to_string() } else { format!("{t} {k}") } }).find(|x| !l.sheets.iter().any(|h| h.name.eq_ignore_ascii_case(x))).unwrap_or_default();
            s.unrecorded(|s| s.rename(l, i, &name))?;
            let mut v = vec![];
            let txt = |t: String| Some(Content::from_value(Value::Txt(t)));
            for (k, (label, _)) in ROWS.iter().enumerate() {
                v.push((k as u32 + 1, 0, txt(crate::labels::label(label).to_string()), None));
            }
            for (j, c) in (r.c0..=r.c1).enumerate() {
                let col = j as u32 + 1;
                let title = if titles { l.visible(&l.sheets[sheet], r.f0, c) } else { String::new() };
                v.push((0, col, txt(if title.is_empty() { format!("{} {}", crate::labels::label("Columna"), letters(c)) } else { title }), None));
                let range = format!("{quoted}!{}{}:{}{}", letters(c), data.f0 + 1, letters(c), data.f1 + 1);
                for (k, (_, f)) in ROWS.iter().enumerate() {
                    let formula = match (*f, k) {
                        ("", 1) => format!("{}({range})/SQRT(COUNT({range}))", crate::catalog::in_file("STDEV.S")),
                        ("", _) => format!("MAX({range})-MIN({range})"),
                        (f, _) => format!("{}({range})", crate::catalog::in_file(f)),
                    };
                    v.push((k as u32 + 1, col, Some(Content { formula: Some(formula), ..Content::empty() }), None));
                }
            }
            s.change_unrecorded(l, vec![(i, v)])?;
            s.unrecorded(|s| s.width(l, i, 0, 0, 170.))?;
            Ok(i)
        })
    }
}

/// The roundest value near `x` that is as good: 25 rather than 25.000000011.
fn rounded(f: &mut dyn FnMut(f64) -> f64, x: f64, goal: f64) -> f64 {
    let good = f(x).abs().max(1e-9 * goal.abs().max(1.));
    for d in 0..=12 {
        let k = 10f64.powi(d);
        let c = (x * k).round() / k;
        if c.is_finite() && c != x && f(c).abs() <= good {
            return c;
        }
        if c == x {
            break;
        }
    }
    x
}

/// A root of `f` near `x0`: Newton with a numerical slope, and if that fails,
/// a search for a change of sign and then bisection mixed with the secant.
fn resolve(f: &mut dyn FnMut(f64) -> f64, x0: f64, goal: f64) -> Result<f64, String> {
    let tol = 1e-9 * goal.abs().max(1.);
    let mut n = 0;
    let mut eval = |x: f64, n: &mut usize| {
        *n += 1;
        f(x)
    };
    let (mut x, mut y) = (x0, eval(x0, &mut n));
    if y.abs() <= tol {
        return Ok(x);
    }
    // Newton.
    let mut constant = true;
    for _ in 0..60 {
        if !y.is_finite() {
            break;
        }
        let h = (x.abs() * 1e-7).max(1e-7);
        let d = (eval(x + h, &mut n) - y) / h;
        if !d.is_finite() || d == 0. {
            break;
        }
        constant = false;
        let mut step = y / d;
        // Halve the step while it does not get closer.
        let mut best = None;
        for _ in 0..30 {
            let nx = x - step;
            let ny = eval(nx, &mut n);
            if ny.is_finite() && ny.abs() < y.abs() {
                best = Some((nx, ny));
                break;
            }
            step /= 2.;
        }
        let Some((nx, ny)) = best else { break };
        (x, y) = (nx, ny);
        if y.abs() <= tol {
            return Ok(x);
        }
    }
    // Look for a change of sign around the start, further and further away.
    let y0 = eval(x0, &mut n);
    let mut run = None;
    let mut step = x0.abs().max(1.) * 0.01;
    'outside: while step < 1e12 && n < MAX_EVALUATIONS {
        for x1 in [x0 + step, x0 - step] {
            let y1 = eval(x1, &mut n);
            if y1.is_finite() && y0.is_finite() && y1.signum() != y0.signum() {
                run = Some(if x1 > x0 { (x0, y0, x1, y1) } else { (x1, y1, x0, y0) });
                break 'outside;
            }
            if y1.is_finite() && (y1 - y0).abs() > 0. {
                constant = false;
            }
        }
        step *= 2.;
    }
    let Some((mut a, mut already, mut b, mut yb)) = run else {
        return Err(if constant { "La fórmula no cambia con esa celda".into() } else { "No se ha encontrado ningún valor que dé ese resultado".into() });
    };
    // Illinois: secant that never leaves the interval.
    let mut side = 0;
    while n < MAX_EVALUATIONS {
        let c = (a * yb - b * already) / (yb - already);
        let c = if c.is_finite() && c > a && c < b { c } else { (a + b) / 2. };
        let yc = eval(c, &mut n);
        if !yc.is_finite() {
            return Err("La fórmula da error cerca de la solución".into());
        }
        if yc.abs() <= tol || (b - a).abs() <= 1e-12 * c.abs().max(1.) {
            return Ok(c);
        }
        if yc.signum() == already.signum() {
            (a, already) = (c, yc);
            if side == -1 {
                yb /= 2.;
            }
            side = -1;
        } else {
            (b, yb) = (c, yc);
            if side == 1 {
                already /= 2.;
            }
            side = 1;
        }
    }
    Err("No se ha llegado a una solución tras muchos intentos".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pivot::tests::workbook;

    fn ve(l: &Workbook, i: usize, a: &str) -> String {
        let p = crate::cell_ref(a).unwrap();
        l.visible(&l.sheets[i], p.0, p.1)
    }

    #[test]
    fn a_loan_for_a_round_payment() {
        let (mut l, mut e) = workbook(&["150000"]);
        e.write(&mut l, 0, vec![(0, 1, "=PAGO(0,0325/12;300;-A1)".into())]).unwrap();
        let h = e.goal_seek(&mut l, (0, 0, 1), 600., (0, 0, 0)).unwrap();
        assert!((h.result - 600.).abs() < 1e-6, "{}", h.result);
        // A payment is an amount.
        let mut v = |t: &str| {
            e.write(&mut l, 0, vec![(5, 0, t.into())]).unwrap();
            ve(&l, 0, "A6")
        };
        assert_eq!(v("=PAGO(0,01;12;-1000)"), "88,85 €");
        assert_eq!(v("=REDONDEAR(PAGO(0,01;12;1000);2)"), "-88,85 €");
    }
    #[test]
    fn goal_linear_nonlinear_and_unsolvable() {
        // B1 = A1 * 3 + 2; C1 = A1^2; D1 = 5; E1 = 1/A1.
        let (mut l, mut e) = workbook(&["4;=A1*3+2;=A1^2;=5;=1/(A1-1)"]);
        let version = e.version();
        let h = e.goal_seek(&mut l, (0, 0, 1), 20., (0, 0, 0)).unwrap();
        assert!((h.x - 6.).abs() < 1e-7 && (h.result - 20.).abs() < 1e-7);
        // Nothing changed.
        assert_eq!((ve(&l, 0, "A1"), ve(&l, 0, "B1")), ("4".into(), "14".into()));
        let h = e.goal_seek(&mut l, (0, 0, 2), 2., (0, 0, 0)).unwrap();
        assert!((h.x.abs() - 2f64.sqrt()).abs() < 1e-6);
        assert!(e.goal_seek(&mut l, (0, 0, 3), 7., (0, 0, 0)).unwrap_err().contains("no cambia"));
        assert!(e.goal_seek(&mut l, (0, 0, 2), -1., (0, 0, 0)).is_err());
        // A pole in the way: 1/(x-1) = 0.5 at x = 3.
        let h = e.goal_seek(&mut l, (0, 0, 4), 0.5, (0, 0, 0)).unwrap();
        assert!((h.x - 3.).abs() < 1e-6);
        assert!(e.goal_seek(&mut l, (0, 0, 0), 1., (0, 0, 1)).is_err());
        assert_eq!(e.version(), version);
    }

    #[test]
    fn statistics_on_new_sheet() {
        let (mut l, mut e) = workbook(&["x;y", "1;10", "2;20", "3;30", "4;40"]);
        let i = e.statistics(&mut l, 0, Range::read("A1:B5").unwrap(), true).unwrap();
        assert_eq!(l.sheets[i].name, "Estadísticas");
        assert_eq!((ve(&l, i, "B1"), ve(&l, i, "C1")), ("x".into(), "y".into()));
        assert_eq!((ve(&l, i, "A2"), ve(&l, i, "B2"), ve(&l, i, "C12"), ve(&l, i, "C14")), ("Media".into(), "2,5".into(), "40".into(), "4".into()));
        assert_eq!(ve(&l, i, "B10"), "3");
        assert_eq!([5, 6].map(|f| l.sheets[i].formula(f, 1)), ["_xlfn.STDEV.S(Datos!A2:A5)", "_xlfn.VAR.S(Datos!A2:A5)"].map(|t| Some(t.into())));
        e.undo(&mut l, false);
        assert_eq!(l.sheets.len(), 1);
    }
}
