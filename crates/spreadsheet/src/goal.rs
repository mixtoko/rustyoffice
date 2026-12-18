//! Tools > Goal seek, and Data > Descriptive statistics.
use crate::edicion::{Contenido, Editor, R};
use crate::evaluar::Valor;
use crate::{letras, Libro, Rango};

/// Cell of a sheet: sheet, row and column.
pub type Sitio = (usize, u32, u32);

/// What goal seek found: the value for the variable cell and what the formula gives with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hallado {
    pub x: f64,
    pub resultado: f64,
}

const MAX_EVALUACIONES: usize = 400;

impl Editor {
    /// Finds the value of `variable` that makes `formula` give `objetivo`. Nothing changes:
    /// the caller writes the value if the user wants it.
    pub fn buscar_objetivo(&mut self, l: &mut Libro, formula: Sitio, objetivo: f64, variable: Sitio) -> R<Hallado> {
        let (fh, ff, fc) = formula;
        let (vh, vf, vc) = variable;
        if l.hojas.get(fh).and_then(|h| h.celda(ff, fc)).is_none_or(|c| !c.formula) {
            return Err("La celda de la fórmula tiene que tener una fórmula".into());
        }
        let Some(h) = l.hojas.get(vh) else { return Err("No existe esa hoja".into()) };
        if h.celda(vf, vc).is_some_and(|c| c.formula) {
            return Err("La celda variable tiene que tener un valor, no una fórmula".into());
        }
        if !objetivo.is_finite() {
            return Err("Escribe el valor buscado".into());
        }
        let x0 = match Editor::contenido(l, vh, vf, vc).valor {
            Valor::Num(x) => x,
            _ => 0.,
        };
        let mut hallado: Result<Hallado, String> = Err(String::new());
        // Every try runs inside a step that is then thrown away, so the book is left as it was.
        let _: R<()> = self.entero(l, (vh, Rango::una(vf, vc)), |s, l| {
            let mut f = |x: f64| -> f64 {
                let c = Contenido::de(Valor::Num(x));
                if s.cambiar_sin_apuntar(l, vec![(vh, vec![(vf, vc, Some(c), None)])]).is_err() {
                    return f64::NAN;
                }
                match crate::evaluar::valor_celda(l, &l.hojas[fh], ff, fc) {
                    Valor::Num(y) => y - objetivo,
                    _ => f64::NAN,
                }
            };
            hallado = resolver(&mut f, x0, objetivo).map(|x| {
                let x = redondo(&mut f, x, objetivo);
                Hallado { x, resultado: f(x) + objetivo }
            });
            Err(String::new())
        });
        hallado
    }

    /// A new sheet with the statistics of each column of `r`, as live formulas.
    /// With `titulos`, the first row of `r` names the columns. Returns the new sheet.
    pub fn estadisticas(&mut self, l: &mut Libro, hoja: usize, r: Rango, titulos: bool) -> R<usize> {
        let datos = Rango { f0: r.f0 + titulos as u32, ..r };
        if datos.f0 > datos.f1 {
            return Err("Elige los datos, con o sin títulos".into());
        }
        if r.c1 - r.c0 >= 200 {
            return Err("Son demasiadas columnas: elige como mucho 200".into());
        }
        let origen = l.hojas[hoja].nombre.clone();
        let cita = if origen.chars().all(|c| c.is_alphanumeric() || c == '_') { origen.clone() } else { format!("'{}'", origen.replace('\'', "''")) };
        const FILAS: [(&str, &str); 13] = [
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
        self.entero(l, (hoja, r), |s, l| {
            let n = l.hojas.len();
            let i = s.sin_apuntar(|s| s.hoja_nueva(l, n - 1))?;
            let nombre = (1..).map(|k| if k == 1 { "Estadísticas".to_string() } else { format!("Estadísticas {k}") }).find(|x| !l.hojas.iter().any(|h| h.nombre.eq_ignore_ascii_case(x))).unwrap_or_default();
            s.sin_apuntar(|s| s.renombrar(l, i, &nombre))?;
            let mut v = vec![];
            let txt = |t: String| Some(Contenido::de(Valor::Txt(t)));
            for (k, (rotulo, _)) in FILAS.iter().enumerate() {
                v.push((k as u32 + 1, 0, txt(rotulo.to_string()), None));
            }
            for (j, c) in (r.c0..=r.c1).enumerate() {
                let col = j as u32 + 1;
                let titulo = if titulos { l.visible(&l.hojas[hoja], r.f0, c) } else { String::new() };
                v.push((0, col, txt(if titulo.is_empty() { format!("Columna {}", letras(c)) } else { titulo }), None));
                let rango = format!("{cita}!{}{}:{}{}", letras(c), datos.f0 + 1, letras(c), datos.f1 + 1);
                for (k, (_, f)) in FILAS.iter().enumerate() {
                    let formula = match (*f, k) {
                        ("", 1) => format!("STDEV.S({rango})/SQRT(COUNT({rango}))"),
                        ("", _) => format!("MAX({rango})-MIN({rango})"),
                        (f, _) => format!("{f}({rango})"),
                    };
                    v.push((k as u32 + 1, col, Some(Contenido { formula: Some(formula), ..Contenido::vacio() }), None));
                }
            }
            s.cambiar_sin_apuntar(l, vec![(i, v)])?;
            s.sin_apuntar(|s| s.ancho(l, i, 0, 0, 170.))?;
            Ok(i)
        })
    }
}

/// The roundest value near `x` that is as good: 25 rather than 25.000000011.
fn redondo(f: &mut dyn FnMut(f64) -> f64, x: f64, objetivo: f64) -> f64 {
    let bueno = f(x).abs().max(1e-9 * objetivo.abs().max(1.));
    for d in 0..=12 {
        let k = 10f64.powi(d);
        let c = (x * k).round() / k;
        if c.is_finite() && c != x && f(c).abs() <= bueno {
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
fn resolver(f: &mut dyn FnMut(f64) -> f64, x0: f64, objetivo: f64) -> Result<f64, String> {
    let tol = 1e-9 * objetivo.abs().max(1.);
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
    let mut constante = true;
    for _ in 0..60 {
        if !y.is_finite() {
            break;
        }
        let h = (x.abs() * 1e-7).max(1e-7);
        let d = (eval(x + h, &mut n) - y) / h;
        if !d.is_finite() || d == 0. {
            break;
        }
        constante = false;
        let mut paso = y / d;
        // Halve the step while it does not get closer.
        let mut mejor = None;
        for _ in 0..30 {
            let nx = x - paso;
            let ny = eval(nx, &mut n);
            if ny.is_finite() && ny.abs() < y.abs() {
                mejor = Some((nx, ny));
                break;
            }
            paso /= 2.;
        }
        let Some((nx, ny)) = mejor else { break };
        (x, y) = (nx, ny);
        if y.abs() <= tol {
            return Ok(x);
        }
    }
    // Look for a change of sign around the start, further and further away.
    let y0 = eval(x0, &mut n);
    let mut tramo = None;
    let mut paso = x0.abs().max(1.) * 0.01;
    'fuera: while paso < 1e12 && n < MAX_EVALUACIONES {
        for x1 in [x0 + paso, x0 - paso] {
            let y1 = eval(x1, &mut n);
            if y1.is_finite() && y0.is_finite() && y1.signum() != y0.signum() {
                tramo = Some(if x1 > x0 { (x0, y0, x1, y1) } else { (x1, y1, x0, y0) });
                break 'fuera;
            }
            if y1.is_finite() && (y1 - y0).abs() > 0. {
                constante = false;
            }
        }
        paso *= 2.;
    }
    let Some((mut a, mut ya, mut b, mut yb)) = tramo else {
        return Err(if constante { "La fórmula no cambia con esa celda".into() } else { "No se ha encontrado ningún valor que dé ese resultado".into() });
    };
    // Illinois: secant that never leaves the interval.
    let mut lado = 0;
    while n < MAX_EVALUACIONES {
        let c = (a * yb - b * ya) / (yb - ya);
        let c = if c.is_finite() && c > a && c < b { c } else { (a + b) / 2. };
        let yc = eval(c, &mut n);
        if !yc.is_finite() {
            return Err("La fórmula da error cerca de la solución".into());
        }
        if yc.abs() <= tol || (b - a).abs() <= 1e-12 * c.abs().max(1.) {
            return Ok(c);
        }
        if yc.signum() == ya.signum() {
            (a, ya) = (c, yc);
            if lado == -1 {
                yb /= 2.;
            }
            lado = -1;
        } else {
            (b, yb) = (c, yc);
            if lado == 1 {
                ya /= 2.;
            }
            lado = 1;
        }
    }
    Err("No se ha llegado a una solución tras muchos intentos".into())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::dinamica::pruebas::libro;

    fn ve(l: &Libro, i: usize, a: &str) -> String {
        let p = crate::referencia(a).unwrap();
        l.visible(&l.hojas[i], p.0, p.1)
    }

    #[test]
    fn objetivo_lineal_no_lineal_y_sin_solucion() {
        // B1 = A1 * 3 + 2; C1 = A1^2; D1 = 5; E1 = 1/A1.
        let (mut l, mut e) = libro(&["4;=A1*3+2;=A1^2;=5;=1/(A1-1)"]);
        let version = e.version();
        let h = e.buscar_objetivo(&mut l, (0, 0, 1), 20., (0, 0, 0)).unwrap();
        assert!((h.x - 6.).abs() < 1e-7 && (h.resultado - 20.).abs() < 1e-7);
        // Nothing changed.
        assert_eq!((ve(&l, 0, "A1"), ve(&l, 0, "B1")), ("4".into(), "14".into()));
        let h = e.buscar_objetivo(&mut l, (0, 0, 2), 2., (0, 0, 0)).unwrap();
        assert!((h.x.abs() - 2f64.sqrt()).abs() < 1e-6);
        assert!(e.buscar_objetivo(&mut l, (0, 0, 3), 7., (0, 0, 0)).unwrap_err().contains("no cambia"));
        assert!(e.buscar_objetivo(&mut l, (0, 0, 2), -1., (0, 0, 0)).is_err());
        // A pole in the way: 1/(x-1) = 0.5 at x = 3.
        let h = e.buscar_objetivo(&mut l, (0, 0, 4), 0.5, (0, 0, 0)).unwrap();
        assert!((h.x - 3.).abs() < 1e-6);
        assert!(e.buscar_objetivo(&mut l, (0, 0, 0), 1., (0, 0, 1)).is_err());
        assert_eq!(e.version(), version);
    }

    #[test]
    fn estadisticas_en_hoja_nueva() {
        let (mut l, mut e) = libro(&["x;y", "1;10", "2;20", "3;30", "4;40"]);
        let i = e.estadisticas(&mut l, 0, Rango::leer("A1:B5").unwrap(), true).unwrap();
        assert_eq!(l.hojas[i].nombre, "Estadísticas");
        assert_eq!((ve(&l, i, "B1"), ve(&l, i, "C1")), ("x".into(), "y".into()));
        assert_eq!((ve(&l, i, "A2"), ve(&l, i, "B2"), ve(&l, i, "C12"), ve(&l, i, "C14")), ("Media".into(), "2,5".into(), "40".into(), "4".into()));
        assert_eq!(ve(&l, i, "B10"), "3");
        e.deshacer(&mut l, false);
        assert_eq!(l.hojas.len(), 1);
    }
}
