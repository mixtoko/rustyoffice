//! Más funciones: matrices dinámicas, LET, estadística, distribuciones, finanzas, bases de
//! datos e información. Las cuentas siguen a LibreOffice cuando Excel y él no coinciden.
use super::*;
use std::collections::HashMap;
use std::f64::consts::PI;

pub const SPILL: u8 = 7;
pub const CALC: u8 = 8;
/// Celdas como mucho en una matriz calculada.
const MAX_MAT: usize = 2_000_000;

/// Lo que vale un nombre de LET.
#[derive(Clone)]
pub(crate) enum Ligado<'a> {
    Rango(&'a Hoja, Rango),
    Valor(Valor),
    Mat(Mat),
}

/// Funciones cuyo resultado es una matriz.
pub(crate) fn matricial(n: &str) -> bool {
    matches!(
        n,
        "FILTER" | "SORT" | "SORTBY" | "UNIQUE" | "SEQUENCE" | "RANDARRAY" | "TRANSPOSE" | "VSTACK" | "HSTACK" | "TOCOL" | "TOROW" | "TAKE" | "DROP" | "CHOOSECOLS" | "CHOOSEROWS" | "FREQUENCY" | "MODE.MULT" | "TREND" | "TEXTSPLIT"
    )
}

/// Los nombres de LET se guardan con `_xlpm.` delante.
pub(crate) fn nombre_variable(n: &str) -> String {
    let u = n.to_uppercase();
    u.strip_prefix("_XLPM.").map(String::from).unwrap_or(u)
}

impl Mat {
    fn fila(&self, i: usize) -> &[Valor] {
        &self.v[i * self.c..(i + 1) * self.c]
    }
    fn transpuesta(&self) -> Mat {
        let mut v = Vec::with_capacity(self.v.len());
        for x in 0..self.c {
            for y in 0..self.f {
                v.push(self.v[y * self.c + x].clone());
            }
        }
        Mat { f: self.c, c: self.f, v }
    }
    fn de_filas(filas: Vec<Vec<Valor>>, c: usize) -> Mat {
        Mat { f: filas.len(), c, v: filas.into_iter().flatten().collect() }
    }
}

/// Clave para saber si dos valores son iguales: textos sin distinguir mayúsculas.
fn clave(v: &Valor, s: &mut String) {
    use std::fmt::Write;
    let _ = match v {
        Num(n) => write!(s, "n{}|", if *n == 0. { 0. } else { *n }),
        Txt(t) => write!(s, "t{}|", t.to_lowercase()),
        Log(b) => write!(s, "l{b}|"),
        Vacio => write!(s, "v|"),
        Error(e) => write!(s, "e{e}|"),
    };
}

/// Orden de ORDENAR: números, textos, lógicos, errores y, al final, vacías.
fn orden_valores(a: &Valor, b: &Valor) -> Ordering {
    let k = |v: &Valor| match v {
        Num(_) => 0,
        Txt(_) => 1,
        Log(_) => 2,
        Error(_) => 3,
        Vacio => 4,
    };
    match (a, b) {
        (Error(x), Error(y)) => x.cmp(y),
        _ if k(a) == k(b) => comparar(a, b).unwrap_or(Ordering::Equal),
        _ => k(a).cmp(&k(b)),
    }
}

impl<'a> Ctx<'a> {
    pub(super) fn variable(&self, n: &str) -> Option<Ligado<'a>> {
        let v = self.vars.borrow();
        if v.is_empty() {
            return None;
        }
        let n = nombre_variable(n);
        v.iter().rev().find(|x| x.0 == n).map(|x| x.1.clone())
    }
    /// Hay que calcularla como matriz: una función de matrices o una operación con ellas.
    pub(super) fn da_matriz(&self, e: &Expr) -> bool {
        match e {
            Expr::Matriz(_) => true,
            Expr::R(r) => self.matricial && r.a != r.b,
            Expr::Nombre(n) => match self.variable(n) {
                Some(Ligado::Mat(m)) => m.v.len() > 1,
                Some(Ligado::Rango(_, r)) => self.matricial && (r.f0, r.c0) != (r.f1, r.c1),
                _ => false,
            },
            Expr::Neg(a) | Expr::Pct(a) => self.da_matriz(a),
            Expr::Bin(_, a, b) => self.da_matriz(a) || self.da_matriz(b),
            Expr::F(n, a) if matricial(n) => true,
            Expr::F(n, a) if n == "LET" => a.iter().skip(1).step_by(2).any(|x| self.da_matriz(x)) || a.last().is_some_and(|x| self.da_matriz(x)),
            Expr::F(n, a) if n == "INDEX" => a.first().is_some_and(|x| !self.es_referencia(x)) && (a.len() == 2 && matches!(a[1], Expr::V(Num(z)) if z == 0.) || a.len() > 2),
            Expr::F(n, a) if crate::analizar::firma(n).is_some_and(|f| f.2 == 'e') => a.iter().any(|x| self.da_matriz(x)),
            _ => false,
        }
    }
    /// Se puede tratar como una referencia a celdas.
    pub(super) fn es_referencia(&self, e: &Expr) -> bool {
        match e {
            Expr::R(_) => true,
            Expr::Nombre(n) => !matches!(self.variable(n), Some(Ligado::Valor(_) | Ligado::Mat(_))),
            e => da_ref(e),
        }
    }
    /// LET: da valor a los nombres y calcula lo último.
    pub(super) fn con_variables<T>(&self, a: &[Expr], cuerpo: impl FnOnce(&Self, &Expr) -> Result<T, u8>) -> Result<T, u8> {
        if a.len() < 3 || a.len().is_multiple_of(2) {
            return Err(VALOR);
        }
        let base = self.vars.borrow().len();
        let r = (|| {
            for p in a[..a.len() - 1].chunks(2) {
                let Expr::Nombre(n) = &p[0] else { return Err(VALOR) };
                let l = match self.rango(&p[1]) {
                    Some(Ok((h, r))) => Ligado::Rango(h, r),
                    Some(Err(e)) => Ligado::Valor(Error(e)),
                    None if self.da_matriz(&p[1]) => match self.matriz(&p[1]) {
                        Ok(m) => Ligado::Mat(m),
                        Err(e) => Ligado::Valor(Error(e)),
                    },
                    None => Ligado::Valor(self.eval(&p[1])),
                };
                if self.vars.borrow().len() > 1000 {
                    return Err(VALOR);
                }
                self.vars.borrow_mut().push((nombre_variable(n), l));
            }
            cuerpo(self, &a[a.len() - 1])
        })();
        self.vars.borrow_mut().truncate(base);
        r
    }
    /// INDICE sobre una matriz calculada, no sobre celdas.
    pub(super) fn indice_matriz(&self, a: &[Expr]) -> Result<Mat, u8> {
        let m = self.matriz(&a[0])?;
        let num = |i: usize| a.get(i).map_or(Ok(0.), |e| self.numero(&self.eval(e)).map(f64::trunc));
        let (mut f, mut c) = (num(1)?, num(2)?);
        if m.f == 1 && a.len() == 2 {
            (f, c) = (0., f);
            if m.c == 1 {
                (f, c) = (c, 0.);
            }
        }
        if f < 0. || c < 0. || f > m.f as f64 || c > m.c as f64 || a.len() > 3 && num(3)? != 1. {
            return Err(REF);
        }
        let (f, c) = (f as usize, c as usize);
        Ok(match (f, c) {
            (0, 0) => m,
            (0, c) => Mat { f: m.f, c: 1, v: (0..m.f).map(|y| m.v[y * m.c + c - 1].clone()).collect() },
            (f, 0) => Mat { f: 1, c: m.c, v: m.fila(f - 1).to_vec() },
            (f, c) => Mat { f: 1, c: 1, v: vec![m.v[(f - 1) * m.c + c - 1].clone()] },
        })
    }
    /// Números de los argumentos contando textos como 0 y lógicos como 0 o 1 (PROMEDIOA y familia).
    fn nums_a(&self, a: &[Expr]) -> Result<Vec<f64>, u8> {
        let mut r = vec![];
        for (x, directo) in self.valores(a) {
            match x {
                Error(e) => return Err(e),
                Num(n) => r.push(n),
                Log(b) => r.push(b as u8 as f64),
                Vacio => {}
                Txt(_) if directo => r.push(self.numero(&x)?),
                Txt(_) => r.push(0.),
            }
        }
        Ok(r)
    }
    /// Parejas de números de dos matrices del mismo tamaño.
    fn pares(&self, a: &Expr, b: &Expr) -> Result<Vec<(f64, f64)>, u8> {
        let (p, q) = (self.matriz(a)?, self.matriz(b)?);
        if p.v.len() != q.v.len() {
            return Err(ND);
        }
        let mut v = vec![];
        for par in p.v.iter().zip(&q.v) {
            match par {
                (Error(e), _) | (_, Error(e)) => return Err(*e),
                (Num(x), Num(y)) => v.push((*x, *y)),
                _ => {}
            }
        }
        Ok(v)
    }

    /// Funciones con rangos que no están en `especial`. `Err(u8::MAX)`: no es de aquí.
    pub(super) fn mas_especial(&self, n: &str, a: &[Expr]) -> R {
        let v = |i: usize| a.get(i).map_or(Vacio, |e| self.eval(e));
        let num = |i: usize| self.numero(&v(i));
        let opc = |i: usize, d: f64| match a.get(i) {
            None | Some(Expr::V(Vacio)) => Ok(d),
            Some(e) => self.numero(&self.eval(e)),
        };
        if matricial(n) {
            let m = self.mas_matriz(n, a)?;
            if m.v.len() == 1 {
                return Ok(m.v[0].clone());
            }
            // Varias celdas: hace falta desbordar.
            self.dudar();
            return Err(SPILL);
        }
        Ok(match n {
            "LET" => {
                let m = self.con_variables(a, |c, e| if c.da_matriz(e) { c.matriz(e) } else { Ok(Mat { f: 1, c: 1, v: vec![c.eval(e)] }) })?;
                if m.v.len() != 1 {
                    self.dudar();
                    return Err(SPILL);
                }
                m.v[0].clone()
            }
            "AVERAGEA" | "MAXA" | "MINA" | "STDEVA" | "STDEVPA" | "VARA" | "VARPA" => {
                let x = self.nums_a(a)?;
                let base = match n {
                    "AVERAGEA" => "AVERAGE",
                    "MAXA" => "MAX",
                    "MINA" => "MIN",
                    "STDEVA" => "STDEV",
                    "STDEVPA" => "STDEVP",
                    "VARA" => "VAR",
                    _ => "VARP",
                };
                return self.agregar(base, &x);
            }
            "PERCENTILE.EXC" | "QUARTILE.EXC" => {
                let mut x = self.nums(&a[..1])?;
                let k = num(1)?;
                let p = if n.starts_with('Q') {
                    let q = k.trunc();
                    if q <= 0. || q >= 4. {
                        return Err(NUM);
                    }
                    q / 4.
                } else {
                    k
                };
                x.sort_by(f64::total_cmp);
                return percentil_exc(&x, p).map(Num);
            }
            "PERCENTRANK" | "PERCENTRANK.INC" | "PERCENTRANK.EXC" => {
                let mut x = self.nums(&a[..1])?;
                let (val, sig) = (num(1)?, opc(2, 3.)?.trunc());
                if sig < 1. {
                    return Err(NUM);
                }
                x.sort_by(f64::total_cmp);
                if x.is_empty() || val < x[0] || val > x[x.len() - 1] {
                    return Err(ND);
                }
                let r = rango_percentil(&x, val, n != "PERCENTRANK.EXC");
                let k = 10f64.powi(sig.min(15.) as i32);
                Num((r * k * (1. + 4. * f64::EPSILON)).floor() / k)
            }
            "RANK.AVG" => {
                let (x, l) = (num(0)?, self.nums(&a[1..2])?);
                let asc = a.len() > 2 && num(2)? != 0.;
                let iguales = l.iter().filter(|y| **y == x).count();
                if iguales == 0 {
                    return Err(ND);
                }
                let antes = l.iter().filter(|y| if asc { **y < x } else { **y > x }).count();
                Num(antes as f64 + (iguales as f64 + 1.) / 2.)
            }
            "TRIMMEAN" => {
                let mut x = self.nums(&a[..1])?;
                let p = num(1)?;
                if !(0. ..1.).contains(&p) || x.is_empty() {
                    return Err(NUM);
                }
                x.sort_by(f64::total_cmp);
                let mut k = (p * x.len() as f64 * (1. + 4. * f64::EPSILON)).floor() as usize;
                k -= k % 2;
                k /= 2;
                let r = &x[k..x.len() - k];
                Num(suma(r) / r.len() as f64)
            }
            "AVEDEV" | "DEVSQ" | "GEOMEAN" | "HARMEAN" | "KURT" | "SKEW" => {
                let x = self.nums(a)?;
                let k = x.len() as f64;
                if x.is_empty() {
                    return Err(NUM);
                }
                let m = suma(&x) / k;
                let s2 = || x.iter().map(|y| (y - m) * (y - m)).sum::<f64>();
                let r = match n {
                    "AVEDEV" => x.iter().map(|y| (y - m).abs()).sum::<f64>() / k,
                    "DEVSQ" => s2(),
                    "GEOMEAN" | "HARMEAN" if x.iter().any(|y| *y <= 0.) => return Err(NUM),
                    "GEOMEAN" => (x.iter().map(|y| y.ln()).sum::<f64>() / k).exp(),
                    "HARMEAN" => k / x.iter().map(|y| 1. / y).sum::<f64>(),
                    _ => {
                        let minimo = if n == "KURT" { 4. } else { 3. };
                        if k < minimo {
                            return Err(DIV0);
                        }
                        let s = (s2() / (k - 1.)).sqrt();
                        if s == 0. {
                            return Err(DIV0);
                        }
                        if n == "SKEW" {
                            x.iter().map(|y| ((y - m) / s).powi(3)).sum::<f64>() * k / ((k - 1.) * (k - 2.))
                        } else {
                            let c = x.iter().map(|y| ((y - m) / s).powi(4)).sum::<f64>();
                            c * k * (k + 1.) / ((k - 1.) * (k - 2.) * (k - 3.)) - 3. * (k - 1.) * (k - 1.) / ((k - 2.) * (k - 3.))
                        }
                    }
                };
                if !r.is_finite() {
                    return Err(NUM);
                }
                Num(r)
            }
            "MULTINOMIAL" => {
                let x = self.nums(a)?;
                if x.iter().any(|y| *y < 0. || *y > 1e6) {
                    return Err(NUM);
                }
                let (mut total, mut r) = (0., 1f64);
                for y in x {
                    for j in 1..=y.trunc() as u64 {
                        total += 1.;
                        r = r * total / j as f64;
                    }
                }
                if !r.is_finite() {
                    return Err(NUM);
                }
                Num(if r < 9e15 { r.round() } else { r })
            }
            "PEARSON" => return self.especial("CORREL", a).unwrap_or(Err(VALOR)),
            "FORECAST.LINEAR" => return self.especial("FORECAST", a).unwrap_or(Err(VALOR)),
            "RSQ" => match self.especial("CORREL", a).unwrap_or(Err(VALOR))? {
                Num(r) => Num(r * r),
                x => x,
            },
            "STEYX" | "COVAR" | "COVARIANCE.P" | "COVARIANCE.S" => {
                let v = self.pares(&a[0], &a[1])?;
                let k = v.len() as f64;
                let minimo = match n {
                    "STEYX" => 3.,
                    "COVARIANCE.S" => 2.,
                    _ => 1.,
                };
                if k < minimo {
                    return Err(DIV0);
                }
                let (mp, mq) = (v.iter().map(|p| p.0).sum::<f64>() / k, v.iter().map(|p| p.1).sum::<f64>() / k);
                let s = |f: &dyn Fn(&(f64, f64)) -> f64| v.iter().map(f).sum::<f64>();
                let pq = s(&|p| (p.0 - mp) * (p.1 - mq));
                Num(match n {
                    "COVAR" | "COVARIANCE.P" => pq / k,
                    "COVARIANCE.S" => pq / (k - 1.),
                    _ => {
                        let (qq, pp) = (s(&|p| (p.1 - mq).powi(2)), s(&|p| (p.0 - mp).powi(2)));
                        if qq == 0. {
                            return Err(DIV0);
                        }
                        ((pp - pq * pq / qq) / (k - 2.)).max(0.).sqrt()
                    }
                })
            }
            "SUMX2MY2" | "SUMX2PY2" | "SUMXMY2" => {
                let v = self.pares(&a[0], &a[1])?;
                Num(suma(&v.iter().map(|(x, y)| match n {
                    "SUMX2MY2" => x * x - y * y,
                    "SUMX2PY2" => x * x + y * y,
                    _ => (x - y) * (x - y),
                }).collect::<Vec<_>>()))
            }
            "AGGREGATE" => return self.agregado(a),
            "NETWORKDAYS.INTL" | "WORKDAY.INTL" => return self.laborables(n, a),
            "MIRR" => {
                let x = self.nums(&a[..1])?;
                let (fin, rei) = (num(1)?, num(2)?);
                let k = x.len();
                if k < 2 || fin == -1. || rei == -1. {
                    return Err(DIV0);
                }
                let pos: f64 = x.iter().enumerate().filter(|p| *p.1 > 0.).map(|(i, y)| y * (1. + rei).powi((k - 1 - i) as i32)).sum();
                let neg: f64 = x.iter().enumerate().filter(|p| *p.1 < 0.).map(|(i, y)| y / (1. + fin).powi(i as i32)).sum();
                if pos == 0. || neg == 0. {
                    return Err(DIV0);
                }
                let r = (pos / -neg).powf(1. / (k - 1) as f64) - 1.;
                if !r.is_finite() {
                    return Err(NUM);
                }
                Num(r)
            }
            "XNPV" | "XIRR" => {
                let (i, j) = if n == "XNPV" { (1, 2) } else { (0, 1) };
                let x = self.nums(&a[i..i + 1])?;
                let d: Vec<f64> = self.nums(&a[j..j + 1])?.into_iter().map(f64::trunc).collect();
                if x.len() != d.len() || x.is_empty() || d.iter().any(|y| *y < d[0]) {
                    return Err(NUM);
                }
                let f = |r: f64| x.iter().zip(&d).map(|(v, t)| v / (1. + r).powf((t - d[0]) / 365.)).sum::<f64>();
                if n == "XNPV" {
                    let r = num(0)?;
                    if r <= -1. {
                        return Err(NUM);
                    }
                    let y = f(r);
                    if !y.is_finite() {
                        return Err(NUM);
                    }
                    Num(y)
                } else {
                    if !x.iter().any(|y| *y > 0.) || !x.iter().any(|y| *y < 0.) {
                        return Err(NUM);
                    }
                    Num(raiz(&f, opc(2, 0.1)?)?)
                }
            }
            "FVSCHEDULE" => {
                let p = num(0)?;
                Num(self.nums(&a[1..2])?.iter().fold(p, |s, r| s * (1. + r)))
            }
            "DSUM" | "DCOUNT" | "DCOUNTA" | "DAVERAGE" | "DMAX" | "DMIN" | "DGET" => return self.base_datos(n, a),
            "ISREF" => Log(matches!(self.rango(&a[0]), Some(Ok(_)))),
            "TYPE" => {
                if self.da_matriz(&a[0]) || matches!(self.rango(&a[0]), Some(Ok((_, r))) if (r.f0, r.c0) != (r.f1, r.c1)) {
                    return Ok(Num(64.));
                }
                Num(match v(0) {
                    Num(_) | Vacio => 1.,
                    Txt(_) => 2.,
                    Log(_) => 4.,
                    Error(_) => 16.,
                })
            }
            "CELL" => {
                let que = match v(0) {
                    Error(e) => return Err(e),
                    x => crate::catalogo::sin_tildes(&x.txt()),
                };
                let Some(r) = a.get(1).and_then(|e| self.rango(e)) else {
                    // Sin referencia, la última celda cambiada: no se sabe.
                    self.dudar();
                    return Err(VALOR);
                };
                let (h, r) = r?;
                let otra = !std::ptr::eq(h, self.hoja);
                match que.as_str() {
                    "ROW" | "FILA" => Num(r.f0 as f64 + 1.),
                    "COL" | "COLUMNA" => Num(r.c0 as f64 + 1.),
                    "ADDRESS" | "DIRECCION" if !otra => Txt(format!("${}${}", crate::letras(r.c0), r.f0 + 1)),
                    "CONTENTS" | "CONTENIDO" => match valor_celda(self.libro, h, r.f0, r.c0) {
                        Vacio => Num(0.),
                        x => x,
                    },
                    "TYPE" | "TIPO" => Txt(match valor_celda(self.libro, h, r.f0, r.c0) {
                        Vacio => "b",
                        Txt(_) => "l",
                        _ => "v",
                    }
                    .into()),
                    _ => {
                        self.dudar();
                        return Err(VALOR);
                    }
                }
            }
            "SHEET" | "SHEETS" => {
                let i = |h: &Hoja| self.libro.hojas.iter().position(|x| std::ptr::eq(&**x, h)).map_or(1., |i| i as f64 + 1.);
                match a.first() {
                    None if n == "SHEETS" => Num(self.libro.hojas.len() as f64),
                    None => Num(i(self.hoja)),
                    Some(_) if n == "SHEETS" => match self.rango(&a[0]) {
                        Some(r) => Num(r.map(|_| 1.)?),
                        None => return Err(VALOR),
                    },
                    Some(e) => match self.rango(e) {
                        Some(r) => Num(i(r?.0)),
                        None => match self.eval(e) {
                            Error(x) => return Err(x),
                            Txt(t) => Num(self.libro.indice_hoja(&t).ok_or(ND)? as f64 + 1.),
                            _ => return Err(VALOR),
                        },
                    },
                }
            }
            "FORMULATEXT" => {
                let (h, r) = self.rango(&a[0]).ok_or(VALOR)??;
                match h.formula(r.f0, r.c0) {
                    Some(t) if h.celda(r.f0, r.c0).is_some_and(|c| c.formula) => self.texto(format!("={}", crate::funciones::a_espanol(&t))),
                    _ => return Err(ND),
                }
            }
            "AREAS" => match self.rango(&a[0]) {
                Some(r) => Num(r.map(|_| 1.)?),
                None => return Err(VALOR),
            },
            _ => return Err(u8::MAX),
        })
    }

    /// AGREGAR: como SUBTOTALES, eligiendo qué saltarse.
    fn agregado(&self, a: &[Expr]) -> R {
        let k = self.numero(&self.eval(&a[0]))?.trunc() as i64;
        let op = match &a[1] {
            Expr::V(Vacio) => 0,
            e => self.numero(&self.eval(e))?.trunc() as i64,
        };
        if !(1..=19).contains(&k) || !(0..=7).contains(&op) {
            return Err(VALOR);
        }
        let (ocultas, errores, anidadas) = (matches!(op, 1 | 3 | 5 | 7), matches!(op, 2 | 3 | 6 | 7), op <= 3);
        if k >= 14 && a.len() != 4 {
            return Err(VALOR);
        }
        let refs = if k >= 14 { &a[2..3] } else { &a[2..] };
        let (mut v, mut llenas) = (vec![], 0usize);
        for e in refs {
            match self.rango(e) {
                Some(r) => {
                    let (h, g) = r?;
                    for (y, c) in h.en_rango(g) {
                        if !self.gastar(1) {
                            return Err(VALOR);
                        }
                        if ocultas && h.alto.tam(y) == 0. {
                            continue;
                        }
                        if anidadas && c.formula && h.formula(y, c.col as u32).is_some_and(|t| {
                            let t = t.to_ascii_uppercase();
                            t.contains("SUBTOTAL(") || t.contains("AGGREGATE(")
                        }) {
                            continue;
                        }
                        match valor(self.libro, h, c) {
                            Num(x) => {
                                v.push(x);
                                llenas += 1;
                            }
                            Error(_) if errores || k == 2 => {}
                            Error(e) if k != 3 => return Err(e),
                            Vacio => {}
                            _ => llenas += 1,
                        }
                    }
                }
                None => {
                    for x in self.matriz(e)?.v {
                        match x {
                            Num(y) => {
                                v.push(y);
                                llenas += 1;
                            }
                            Error(_) if errores => {}
                            Error(e) => return Err(e),
                            Vacio => {}
                            _ => llenas += 1,
                        }
                    }
                }
            }
        }
        const F: [&str; 13] = ["AVERAGE", "COUNT", "COUNTA", "MAX", "MIN", "PRODUCT", "STDEV.S", "STDEV.P", "SUM", "VAR.S", "VAR.P", "MEDIAN", "MODE"];
        if k == 3 {
            return Ok(Num(llenas as f64));
        }
        if k <= 13 {
            return self.agregar(F[k as usize - 1], &v);
        }
        let p = self.numero(&self.eval(&a[3]))?;
        v.sort_by(f64::total_cmp);
        if v.is_empty() {
            return Err(NUM);
        }
        match k {
            14 | 15 => {
                let p = p.ceil();
                if p < 1. || p > v.len() as f64 {
                    return Err(NUM);
                }
                Ok(Num(if k == 15 { v[p as usize - 1] } else { v[v.len() - p as usize] }))
            }
            16 | 17 => {
                let p = if k == 17 { p.trunc() / 4. } else { p };
                if !(0. ..=1.).contains(&p) {
                    return Err(NUM);
                }
                Ok(Num(percentil(&v, p)))
            }
            _ => {
                let p = if k == 19 {
                    if p.trunc() <= 0. || p.trunc() >= 4. {
                        return Err(NUM);
                    }
                    p.trunc() / 4.
                } else {
                    p
                };
                percentil_exc(&v, p).map(Num)
            }
        }
    }

    /// DIAS.LAB.INTL y DIA.LAB.INTL.
    fn laborables(&self, n: &str, a: &[Expr]) -> R {
        let num = |i: usize| self.numero(&self.eval(&a[i]));
        // De lunes a domingo, qué días no se trabaja.
        let mut fin = [false, false, false, false, false, true, true];
        match a.get(2).map(|e| self.eval(e)) {
            None | Some(Vacio) => {}
            Some(Error(e)) => return Err(e),
            Some(Txt(t)) => {
                if t.len() != 7 || !t.bytes().all(|b| b == b'0' || b == b'1') || t == "1111111" {
                    return Err(VALOR);
                }
                for (i, b) in t.bytes().enumerate() {
                    fin[i] = b == b'1';
                }
            }
            Some(x) => {
                let k = self.numero(&x)?.trunc() as i64;
                fin = [false; 7];
                match k {
                    1..=7 => {
                        fin[((k + 4) % 7) as usize] = true;
                        fin[((k + 5) % 7) as usize] = true;
                    }
                    11..=17 => fin[(k - 12).rem_euclid(7) as usize] = true,
                    _ => return Err(NUM),
                }
            }
        }
        let fiestas: std::collections::HashSet<i64> = if a.len() > 3 { self.nums(&a[3..])?.iter().map(|x| x.floor() as i64).collect() } else { Default::default() };
        let f1904 = self.libro.f1904;
        let labor = |d: i64| !fin[(fecha(d, f1904).3 + 6) % 7] && !fiestas.contains(&d);
        let (ini, b) = (num(0)?.floor() as i64, num(1)?.trunc());
        if !(0..2_958_466).contains(&ini) {
            return Err(NUM);
        }
        if n == "NETWORKDAYS.INTL" {
            let fin = b.floor().clamp(0., 2_958_465.) as i64;
            let (x, y, s) = if fin >= ini { (ini, fin, 1.) } else { (fin, ini, -1.) };
            self.gastar((y - x) as u64);
            return Ok(Num((x..=y).filter(|d| labor(*d)).count() as f64 * s));
        }
        let (mut d, mut quedan) = (ini, b.abs());
        while quedan > 0. {
            d += b.signum() as i64;
            if !(0..2_958_466).contains(&d) {
                return Err(NUM);
            }
            quedan -= labor(d) as u8 as f64;
        }
        Ok(Num(d as f64))
    }

    /// BDSUMA y compañía: filas de la base de datos que cumplen alguna fila de criterios.
    fn base_datos(&self, n: &str, a: &[Expr]) -> R {
        let (h, db) = self.rango(&a[0]).ok_or(VALOR)??;
        let (hc, cr) = self.rango(&a[2]).ok_or(VALOR)??;
        let nombre = |h: &Hoja, f: u32, c: u32| valor_celda(self.libro, h, f, c).txt().trim().to_lowercase();
        let cab: Vec<String> = (db.c0..=db.c1.min(db.c0 + 1000)).map(|c| nombre(h, db.f0, c)).collect();
        let campo = match self.eval(&a[1]) {
            Error(e) => return Err(e),
            Vacio if matches!(n, "DCOUNT" | "DCOUNTA") => None,
            Txt(t) => Some(cab.iter().position(|x| *x == t.trim().to_lowercase()).ok_or(VALOR)?),
            x => {
                let k = self.numero(&x)?.trunc();
                if k < 1. || k > cab.len() as f64 {
                    return Err(VALOR);
                }
                Some(k as usize - 1)
            }
        };
        let ccab: Vec<Option<usize>> = (cr.c0..=cr.c1.min(cr.c0 + 1000)).map(|c| cab.iter().position(|x| *x == nombre(hc, cr.f0, c))).collect();
        let mut filas = vec![];
        for f in cr.f0 + 1..=cr.f1.min(hc.usadas.0) {
            let mut fila = vec![];
            for (k, c) in (cr.c0..=cr.c1.min(cr.c0 + 1000)).enumerate() {
                let x = valor_celda(self.libro, hc, f, c);
                if x == Vacio {
                    continue;
                }
                // Criterios calculados (sin cabecera de la base): no se saben aplicar.
                let Some(col) = ccab[k] else {
                    self.dudar();
                    return Err(VALOR);
                };
                fila.push((col, self.criterio(&x)?));
            }
            filas.push(fila);
        }
        let mut sale = vec![];
        for f in db.f0 + 1..=db.f1.min(h.usadas.0) {
            if !self.gastar(1 + cab.len() as u64) {
                return Err(VALOR);
            }
            let vale = filas.is_empty() || filas.iter().any(|fila| fila.iter().all(|(col, c)| c.cumple(&valor_celda(self.libro, h, f, db.c0 + *col as u32))));
            if vale {
                sale.push(campo.map_or(Num(1.), |k| valor_celda(self.libro, h, f, db.c0 + k as u32)));
            }
        }
        if n == "DGET" {
            return match sale.len() {
                0 => Err(VALOR),
                1 => Ok(match sale.pop() {
                    Some(Vacio) | None => Num(0.),
                    Some(x) => x,
                }),
                _ => Err(NUM),
            };
        }
        if n == "DCOUNTA" {
            return Ok(Num(sale.iter().filter(|x| **x != Vacio).count() as f64));
        }
        let mut x = vec![];
        for s in sale {
            match s {
                Num(y) => x.push(y),
                Error(e) if n != "DCOUNT" => return Err(e),
                _ => {}
            }
        }
        self.agregar(&n[1..], &x)
    }

    /// Funciones de valores sueltos que no están en `escalar_r`.
    pub(super) fn mas_escalar(&self, n: &str, v: &[Valor]) -> R {
        let num = |i: usize| self.numero(v.get(i).unwrap_or(&Vacio));
        let opc = |i: usize, d: f64| if v.len() > i && v[i] != Vacio { num(i) } else { Ok(d) };
        let txt = |i: usize| v.get(i).map(Valor::txt).unwrap_or_default();
        let o = |x: f64| if x.is_finite() { Ok(Num(x)) } else { Err(NUM) };
        let acum = |i: usize| v.get(i).is_some_and(Valor::verdad);
        match n {
            "SQRTPI" => {
                let x = num(0)?;
                if x < 0. { Err(NUM) } else { o((x * PI).sqrt()) }
            }
            "SINH" => o(num(0)?.sinh()),
            "COSH" => o(num(0)?.cosh()),
            "TANH" => o(num(0)?.tanh()),
            "ASINH" => o(num(0)?.asinh()),
            "ACOSH" => {
                let x = num(0)?;
                if x < 1. { Err(NUM) } else { o(x.acosh()) }
            }
            "ATANH" => {
                let x = num(0)?;
                if x.abs() >= 1. { Err(NUM) } else { o(x.atanh()) }
            }
            "COT" | "CSC" | "COTH" => {
                let x = num(0)?;
                if x == 0. {
                    return Err(DIV0);
                }
                o(match n {
                    "COT" => 1. / x.tan(),
                    "CSC" => 1. / x.sin(),
                    _ => 1. / x.tanh(),
                })
            }
            "SEC" => o(1. / num(0)?.cos()),
            "ACOT" => o(PI / 2. - num(0)?.atan()),
            "FACTDOUBLE" => {
                let x = num(0)?.trunc();
                if !(-1. ..=300.).contains(&x) {
                    return Err(NUM);
                }
                let mut r = 1.;
                let mut k = x;
                while k > 1. {
                    r *= k;
                    k -= 2.;
                }
                o(r)
            }
            "COMBINA" => {
                let (x, k) = (num(0)?.trunc(), num(1)?.trunc());
                if x < 0. || k < 0. || x == 0. && k > 0. {
                    return Err(NUM);
                }
                self.escalar_r("COMBIN", &[Num(x + k - 1.), Num(k)])
            }
            "PERMUT" => {
                let (x, k) = (num(0)?.trunc(), num(1)?.trunc());
                if x < 0. || k < 0. || x < k {
                    return Err(NUM);
                }
                o((0..k as u64).fold(1., |a, i| a * (x - i as f64)))
            }
            "PERMUTATIONA" => {
                let (x, k) = (num(0)?.trunc(), num(1)?.trunc());
                if x < 0. || k < 0. { Err(NUM) } else { o(x.powf(k)) }
            }
            "CEILING.PRECISE" | "FLOOR.PRECISE" | "ISO.CEILING" => {
                let (x, m) = (num(0)?, opc(1, 1.)?.abs());
                if m == 0. {
                    return o(0.);
                }
                let k = x / m;
                let k = if (k - k.round()).abs() < 1e-12 * k.abs().max(1.) { k.round() } else { k };
                o(if n.starts_with('F') { k.floor() } else { k.ceil() } * m)
            }
            "ROMAN" => {
                let x = num(0)?.trunc();
                let modo = match v.get(1) {
                    None | Some(Vacio) => 0.,
                    Some(Log(b)) => if *b { 0. } else { 4. },
                    _ => num(1)?.trunc(),
                };
                if !(0. ..4000.).contains(&x) || !(0. ..=4.).contains(&modo) {
                    return Err(VALOR);
                }
                Ok(Txt(romano(x as u32, modo as u32)))
            }
            "ARABIC" => arabigo(&txt(0)).map(Num).ok_or(VALOR),
            "BASE" => {
                let (x, b, l) = (num(0)?.trunc(), num(1)?.trunc(), opc(2, 0.)?.trunc());
                if !(0. ..9_007_199_254_740_992.).contains(&x) || !(2. ..=36.).contains(&b) || !(0. ..=255.).contains(&l) {
                    return Err(NUM);
                }
                let s = en_base(x as u64, b as u32);
                Ok(Txt(format!("{}{s}", "0".repeat((l as usize).saturating_sub(s.len())))))
            }
            "DECIMAL" => {
                let b = num(1)?.trunc();
                let t = txt(0);
                if !(2. ..=36.).contains(&b) || t.len() > 255 {
                    return Err(NUM);
                }
                let mut r = 0f64;
                for c in t.trim().chars() {
                    let d = c.to_digit(b as u32).ok_or(NUM)?;
                    r = r * b + d as f64;
                }
                o(r)
            }
            "DEC2BIN" | "DEC2OCT" | "DEC2HEX" => {
                let (base, bits) = match n {
                    "DEC2BIN" => (2, 10),
                    "DEC2OCT" => (8, 30),
                    _ => (16, 40),
                };
                let x = num(0)?.trunc();
                let lim = 2f64.powi(bits - 1);
                if x < -lim || x >= lim {
                    return Err(NUM);
                }
                if x < 0. {
                    return Ok(Txt(en_base((2f64.powi(bits) + x) as u64, base)));
                }
                let s = en_base(x as u64, base);
                match v.get(1) {
                    None | Some(Vacio) => Ok(Txt(s)),
                    _ => {
                        let p = num(1)?.trunc();
                        if p < s.len() as f64 || p > 10. {
                            return Err(NUM);
                        }
                        Ok(Txt(format!("{}{s}", "0".repeat(p as usize - s.len()))))
                    }
                }
            }
            "BIN2DEC" | "OCT2DEC" | "HEX2DEC" => {
                let (base, bits) = match n {
                    "BIN2DEC" => (2, 10),
                    "OCT2DEC" => (8, 30),
                    _ => (16, 40),
                };
                let t = txt(0);
                if t.len() > 10 {
                    return Err(NUM);
                }
                let mut r = 0f64;
                for c in t.chars() {
                    r = r * base as f64 + c.to_digit(base).ok_or(NUM)? as f64;
                }
                if r >= 2f64.powi(bits - 1) {
                    r -= 2f64.powi(bits);
                }
                o(r)
            }
            "STANDARDIZE" => {
                let (x, m, s) = (num(0)?, num(1)?, num(2)?);
                if s <= 0. { Err(NUM) } else { o((x - m) / s) }
            }
            "NORM.DIST" | "NORMDIST" => {
                let (x, m, s) = (num(0)?, num(1)?, num(2)?);
                if s <= 0. {
                    return Err(NUM);
                }
                let z = (x - m) / s;
                o(if acum(3) { normal(z) } else { (-z * z / 2.).exp() / (2. * PI).sqrt() / s })
            }
            "NORM.S.DIST" => {
                let z = num(0)?;
                o(if acum(1) { normal(z) } else { (-z * z / 2.).exp() / (2. * PI).sqrt() })
            }
            "NORMSDIST" => o(normal(num(0)?)),
            "NORM.INV" | "NORMINV" | "NORM.S.INV" | "NORMSINV" => {
                let p = num(0)?;
                let (m, s) = if n.contains(".S.") || n == "NORMSINV" { (0., 1.) } else { (num(1)?, num(2)?) };
                if p <= 0. || p >= 1. || s <= 0. {
                    return Err(NUM);
                }
                o(m + s * normal_inv(p))
            }
            "CONFIDENCE" | "CONFIDENCE.NORM" => {
                let (al, s, k) = (num(0)?, num(1)?, num(2)?.trunc());
                if al <= 0. || al >= 1. || s <= 0. || k < 1. {
                    return Err(NUM);
                }
                o(normal_inv(1. - al / 2.) * s / k.sqrt())
            }
            "BINOM.DIST" | "BINOMDIST" => {
                let (k, t, p) = (num(0)?.trunc(), num(1)?.trunc(), num(2)?);
                if k < 0. || k > t || !(0. ..=1.).contains(&p) || t > 1e7 {
                    return Err(NUM);
                }
                let f = |i: f64| {
                    if p == 0. || p == 1. {
                        return if (p == 1.) == (i == t) { 1. } else { 0. };
                    }
                    (ln_gamma(t + 1.) - ln_gamma(i + 1.) - ln_gamma(t - i + 1.) + i * p.ln() + (t - i) * (1. - p).ln()).exp()
                };
                o(if acum(3) { (0..=k as u64).map(|i| f(i as f64)).sum::<f64>().min(1.) } else { f(k) })
            }
            "POISSON" | "POISSON.DIST" => {
                let (x, m) = (num(0)?.trunc(), num(1)?);
                if x < 0. || m < 0. || x > 1e7 {
                    return Err(NUM);
                }
                let f = |i: f64| if m == 0. { (i == 0.) as u8 as f64 } else { (i * m.ln() - m - ln_gamma(i + 1.)).exp() };
                o(if acum(2) { (0..=x as u64).map(|i| f(i as f64)).sum::<f64>().min(1.) } else { f(x) })
            }
            "EXPON.DIST" | "EXPONDIST" => {
                let (x, l) = (num(0)?, num(1)?);
                if x < 0. || l <= 0. {
                    return Err(NUM);
                }
                o(if acum(2) { -(-l * x).exp_m1() } else { l * (-l * x).exp() })
            }
            "NUMBERVALUE" => {
                let sep = |i: usize, d: char| match v.get(i) {
                    None | Some(Vacio) => Ok(d),
                    _ => txt(i).chars().next().ok_or(VALOR),
                };
                let (dec, grupo) = (sep(1, ',')?, sep(2, '.')?);
                let t: String = txt(0).chars().filter(|c| !c.is_whitespace()).collect();
                let pct = t.len() - t.trim_end_matches('%').len();
                let t = &t[..t.len() - pct];
                let (ent, frac) = t.split_once(dec).unwrap_or((t, ""));
                if frac.contains(grupo) || frac.contains(dec) {
                    return Err(VALOR);
                }
                let ent: String = ent.chars().filter(|c| *c != grupo).collect();
                let s = if frac.is_empty() { ent } else { format!("{ent}.{frac}") };
                if s.is_empty() || s == "." {
                    return o(0.);
                }
                let x = numero(&s).ok_or(VALOR)?;
                o(x / 100f64.powi(pct as i32))
            }
            "UNICHAR" => {
                let x = num(0)?.trunc();
                match char::from_u32(x as u32).filter(|_| x >= 1. && x <= 0x10FFFF as f64) {
                    Some(c) => Ok(Txt(c.to_string())),
                    None => Err(VALOR),
                }
            }
            "UNICODE" => txt(0).chars().next().map(|c| Num(c as u32 as f64)).ok_or(VALOR),
            "DOLLAR" => {
                let (x, d) = (num(0)?, opc(1, 2.)?.trunc());
                if d > 127. {
                    return Err(VALOR);
                }
                let x = redondear(x, d, 0);
                let dec = "0".repeat(d.max(0.) as usize);
                let p = format!("#,##0{}{dec}", if d > 0. { "." } else { "" });
                // The locale's currency, where the locale puts it.
                let cv = ooxml::regional::actual();
                let m = cv.moneda;
                let codigo = match cv.regional {
                    ooxml::regional::Regional::EnUs => format!("\"{m}\"{p};(\"{m}\"{p})"),
                    _ if cv.moneda_delante => format!("\"{m}\"{p};-\"{m}\"{p}"),
                    _ => format!("{p} \"{m}\";-{p} \"{m}\""),
                };
                Ok(Txt(ooxml::formato::formatear(x, &codigo, self.libro.f1904).texto.replace('\u{a0}', " ")))
            }
            "TEXTBEFORE" | "TEXTAFTER" => {
                let t: Vec<char> = txt(0).chars().collect();
                let d: Vec<char> = txt(1).chars().collect();
                let k = opc(2, 1.)?.trunc();
                let (mayus, fin) = (opc(3, 0.)? == 0., opc(4, 0.)? != 0.);
                if k == 0. || k.abs() > t.len() as f64 + 1. {
                    return Err(VALOR);
                }
                let baja = |v: &[char]| -> Vec<char> { if mayus { v.to_vec() } else { v.iter().flat_map(|c| c.to_lowercase()).collect() } };
                let (bt, bd) = (baja(&t), baja(&d));
                // Las posiciones sirven si poner en minúsculas no cambia la longitud.
                let (bt, bd) = if bt.len() == t.len() && bd.len() == d.len() { (bt, bd) } else { (t.clone(), d.clone()) };
                let mut sitios = vec![];
                if bd.is_empty() {
                    sitios = (0..=t.len()).collect();
                } else {
                    let mut i = 0;
                    while i + bd.len() <= bt.len() {
                        if bt[i..i + bd.len()] == bd[..] {
                            sitios.push(i);
                            i += bd.len();
                        } else {
                            i += 1;
                        }
                    }
                }
                let n_ = k.abs() as usize;
                let corte = if k > 0. {
                    sitios.get(n_ - 1).map(|i| (*i, *i + d.len())).or_else(|| (fin && sitios.len() == n_ - 1).then_some((t.len(), t.len())))
                } else {
                    sitios.len().checked_sub(n_).map(|j| (sitios[j], sitios[j] + d.len())).or_else(|| (fin && sitios.len() == n_ - 1).then_some((0, 0)))
                };
                match corte {
                    Some((x, y)) => Ok(Txt(if n == "TEXTBEFORE" { t[..x].iter().collect() } else { t[y.min(t.len())..].iter().collect() })),
                    None if v.len() > 5 => Ok(v[5].clone()),
                    None => Err(ND),
                }
            }
            "VALUETOTEXT" => {
                let estricto = opc(1, 0.)? == 1.;
                Ok(match &v[0] {
                    Txt(t) if estricto => Txt(format!("\"{t}\"")),
                    x => Txt(x.txt()),
                })
            }
            "SLN" => {
                let (c, r, l) = (num(0)?, num(1)?, num(2)?);
                if l == 0. { Err(DIV0) } else { o((c - r) / l) }
            }
            "SYD" => {
                let (c, r, l, p) = (num(0)?, num(1)?, num(2)?, num(3)?);
                if l <= 0. || p <= 0. || p > l {
                    return Err(NUM);
                }
                o((c - r) * (l - p + 1.) * 2. / (l * (l + 1.)))
            }
            "DB" => {
                let (c, r, l, p, m) = (num(0)?, num(1)?, num(2)?, num(3)?, opc(4, 12.)?);
                if !(1. ..=12.).contains(&m) || l > 1200. || r < 0. || p > l + 1. || r > c || c <= 0. || l <= 0. || p <= 0. {
                    return Err(NUM);
                }
                let tasa = ((1. - (r / c).powf(1. / l)) * 1000. + 0.5).floor() / 1000.;
                let primera = c * tasa * m / 12.;
                if p.floor() == 1. {
                    return o(primera);
                }
                let (mut suma, mut db) = (primera, 0.);
                for _ in 2..=(l.min(p).floor() as u32) {
                    db = (c - suma) * tasa;
                    suma += db;
                }
                if p > l {
                    db = (c - suma) * tasa * (12. - m) / 12.;
                }
                o(db)
            }
            "DDB" => {
                let (c, r, l, p, f) = (num(0)?, num(1)?, num(2)?, num(3)?, opc(4, 2.)?);
                if c < 0. || r < 0. || f <= 0. || r > c || l <= 0. || p <= 0. || p > l {
                    return Err(NUM);
                }
                o(ddb(c, r, l, p, f))
            }
            "VDB" => {
                let (c, r, l, a, b) = (num(0)?, num(1)?, num(2)?, num(3)?, num(4)?);
                let f = opc(5, 2.)?;
                let fijo = v.get(6).is_some_and(Valor::verdad);
                if a < 0. || b < a || b > l || c < 0. || r > c || f <= 0. || l <= 0. {
                    return Err(NUM);
                }
                o(vdb(c, r, l, a, b, f, fijo))
            }
            "CUMIPMT" | "CUMPRINC" => {
                let (r, np, va, a, b, t) = (num(0)?, num(1)?, num(2)?, num(3)?.ceil(), num(4)?.floor(), num(5)?);
                if r <= 0. || np <= 0. || va <= 0. || a < 1. || b < a || b > np || t != 0. && t != 1. {
                    return Err(NUM);
                }
                let c = cuota(r, np, va, 0., t);
                let mut s = 0.;
                let mut a = a;
                if a == 1. {
                    s = if n == "CUMIPMT" { if t == 0. { -va } else { 0. } } else if t == 0. { c + va * r } else { c };
                    a += 1.;
                }
                let mut i = a;
                while i <= b {
                    let fv = if t == 1. { futuro(r, i - 2., c, va, 1.) - c } else { futuro(r, i - 1., c, va, 0.) };
                    s += if n == "CUMIPMT" { fv } else { c - fv * r };
                    i += 1.;
                }
                o(if n == "CUMIPMT" { s * r } else { s })
            }
            "ISPMT" => {
                let (r, p, np, va) = (num(0)?, num(1)?, num(2)?, num(3)?);
                if np == 0. { Err(DIV0) } else { o(va * r * (p / np - 1.)) }
            }
            "PDURATION" => {
                let (r, va, vf) = (num(0)?, num(1)?, num(2)?);
                if r <= 0. || va <= 0. || vf <= 0. { Err(NUM) } else { o((vf.ln() - va.ln()) / r.ln_1p()) }
            }
            "RRI" => {
                let (np, va, vf) = (num(0)?, num(1)?, num(2)?);
                if np <= 0. || va == 0. { Err(NUM) } else { o((vf / va).powf(1. / np) - 1.) }
            }
            _ => {
                self.dudar();
                Err(NOMBRE)
            }
        }
    }

    /// Funciones que devuelven una matriz.
    pub(super) fn mas_matriz(&self, n: &str, a: &[Expr]) -> Result<Mat, u8> {
        let num = |i: usize, d: f64| -> Result<f64, u8> {
            match a.get(i) {
                None | Some(Expr::V(Vacio)) => Ok(d),
                Some(e) => self.numero(&self.eval(e)),
            }
        };
        let cabe = |f: usize, c: usize| -> Result<(), u8> {
            if f.saturating_mul(c) > MAX_MAT || !self.gastar((f * c) as u64) {
                self.dudar();
                return Err(VALOR);
            }
            Ok(())
        };
        let lista = |e: &Expr| -> Result<Vec<f64>, u8> {
            let m = self.matriz(e)?;
            m.v.iter().map(|x| self.numero(x)).collect()
        };
        match n {
            "LET" => self.con_variables(a, |c, e| c.matriz(e)),
            "SEQUENCE" | "RANDARRAY" => {
                let (f, c) = (num(0, 1.)?.trunc(), num(1, 1.)?.trunc());
                if f < 0. || c < 0. {
                    return Err(VALOR);
                }
                if f == 0. || c == 0. {
                    return Err(CALC);
                }
                let (f, c) = (f.min(1e7) as usize, c.min(1e7) as usize);
                cabe(f, c)?;
                if n == "SEQUENCE" {
                    let (i0, d) = (num(2, 1.)?, num(3, 1.)?);
                    return Ok(Mat { f, c, v: (0..f * c).map(|k| Num(i0 + k as f64 * d)).collect() });
                }
                let (min, max) = (num(2, 0.)?, num(3, 1.)?);
                let entero = a.get(4).is_some_and(|e| self.eval(e).verdad());
                if min > max || entero && (min.fract() != 0. || max.fract() != 0.) {
                    return Err(VALOR);
                }
                Ok(Mat { f, c, v: (0..f * c).map(|_| Num(if entero { min + (azar() * (max - min + 1.)).floor() } else { min + azar() * (max - min) })).collect() })
            }
            "TRANSPOSE" => Ok(self.matriz(&a[0])?.transpuesta()),
            "FILTER" => {
                let (m, inc) = (self.matriz(&a[0])?, self.matriz(&a[1])?);
                let por_filas = inc.c == 1 && inc.f == m.f;
                if !por_filas && !(inc.f == 1 && inc.c == m.c) {
                    return Err(VALOR);
                }
                let mut si = Vec::with_capacity(inc.v.len());
                for x in &inc.v {
                    match x {
                        Error(e) => return Err(*e),
                        Txt(_) => return Err(VALOR),
                        x => si.push(x.verdad()),
                    }
                }
                let r = if por_filas {
                    let filas: Vec<Vec<Valor>> = (0..m.f).filter(|i| si[*i]).map(|i| m.fila(i).to_vec()).collect();
                    Mat::de_filas(filas, m.c)
                } else {
                    let t = m.transpuesta();
                    Mat::de_filas((0..t.f).filter(|i| si[*i]).map(|i| t.fila(i).to_vec()).collect(), t.c).transpuesta()
                };
                if r.v.is_empty() {
                    return match a.get(2) {
                        Some(e) => self.matriz(e),
                        None => Err(CALC),
                    };
                }
                Ok(r)
            }
            "SORT" => {
                let m = self.matriz(&a[0])?;
                let por_col = a.len() > 3 && self.eval(&a[3]).verdad();
                let m = if por_col { m.transpuesta() } else { m };
                let idx = match a.get(1) {
                    None | Some(Expr::V(Vacio)) => vec![1.],
                    Some(e) => lista(e)?,
                };
                let ord = match a.get(2) {
                    None | Some(Expr::V(Vacio)) => vec![1.],
                    Some(e) => lista(e)?,
                };
                let mut claves = vec![];
                for (i, k) in idx.iter().enumerate() {
                    let k = k.trunc();
                    let o = ord.get(i).or(ord.last()).copied().unwrap_or(1.);
                    if k < 1. || k > m.c as f64 || o != 1. && o != -1. {
                        return Err(VALOR);
                    }
                    claves.push((k as usize - 1, o < 0.));
                }
                let mut filas: Vec<usize> = (0..m.f).collect();
                self.gastar(m.v.len() as u64);
                filas.sort_by(|x, y| {
                    for (k, baja) in &claves {
                        let c = orden_valores(&m.v[x * m.c + k], &m.v[y * m.c + k]);
                        let c = if *baja { c.reverse() } else { c };
                        if c != Ordering::Equal {
                            return c;
                        }
                    }
                    Ordering::Equal
                });
                let r = Mat::de_filas(filas.into_iter().map(|i| m.fila(i).to_vec()).collect(), m.c);
                Ok(if por_col { r.transpuesta() } else { r })
            }
            "SORTBY" => {
                let m = self.matriz(&a[0])?;
                let mut por: Vec<(Mat, bool)> = vec![];
                let mut i = 1;
                while i < a.len() {
                    let b = self.matriz(&a[i])?;
                    let o = match a.get(i + 1) {
                        None | Some(Expr::V(Vacio)) => 1.,
                        Some(e) => self.numero(&self.eval(e))?,
                    };
                    if o != 1. && o != -1. {
                        return Err(VALOR);
                    }
                    por.push((b, o < 0.));
                    i += 2;
                }
                let filas_ = por.iter().all(|(b, _)| b.c == 1 && b.f == m.f);
                let cols = por.iter().all(|(b, _)| b.f == 1 && b.c == m.c);
                if !filas_ && !cols {
                    return Err(VALOR);
                }
                let m = if filas_ { m } else { m.transpuesta() };
                let mut orden: Vec<usize> = (0..m.f).collect();
                orden.sort_by(|x, y| {
                    for (b, baja) in &por {
                        let c = orden_valores(&b.v[*x], &b.v[*y]);
                        let c = if *baja { c.reverse() } else { c };
                        if c != Ordering::Equal {
                            return c;
                        }
                    }
                    Ordering::Equal
                });
                let r = Mat::de_filas(orden.into_iter().map(|i| m.fila(i).to_vec()).collect(), m.c);
                Ok(if filas_ { r } else { r.transpuesta() })
            }
            "UNIQUE" => {
                let m = self.matriz(&a[0])?;
                let por_col = a.get(1).is_some_and(|e| self.eval(e).verdad());
                let una = a.get(2).is_some_and(|e| self.eval(e).verdad());
                let m = if por_col { m.transpuesta() } else { m };
                self.gastar(m.v.len() as u64);
                let mut vistas: HashMap<String, (usize, usize)> = HashMap::new();
                let mut orden = vec![];
                for i in 0..m.f {
                    let mut k = String::new();
                    m.fila(i).iter().for_each(|x| clave(x, &mut k));
                    let e = vistas.entry(k).or_insert_with(|| {
                        orden.push(i);
                        (i, 0)
                    });
                    e.1 += 1;
                }
                let quedan: Vec<usize> = if una {
                    orden.into_iter().filter(|i| {
                        let mut k = String::new();
                        m.fila(*i).iter().for_each(|x| clave(x, &mut k));
                        vistas[&k].1 == 1
                    }).collect()
                } else {
                    orden
                };
                if quedan.is_empty() {
                    return Err(CALC);
                }
                let r = Mat::de_filas(quedan.into_iter().map(|i| m.fila(i).to_vec()).collect(), m.c);
                Ok(if por_col { r.transpuesta() } else { r })
            }
            "VSTACK" | "HSTACK" => {
                let ms = a.iter().map(|e| self.matriz(e)).collect::<Result<Vec<_>, _>>()?;
                let v = n == "VSTACK";
                let ms: Vec<Mat> = if v { ms } else { ms.iter().map(Mat::transpuesta).collect() };
                let c = ms.iter().map(|m| m.c).max().unwrap_or(1);
                let f: usize = ms.iter().map(|m| m.f).sum();
                cabe(f, c)?;
                let mut filas = vec![];
                for m in &ms {
                    for i in 0..m.f {
                        let mut x = m.fila(i).to_vec();
                        x.resize(c, Error(ND));
                        filas.push(x);
                    }
                }
                let r = Mat::de_filas(filas, c);
                Ok(if v { r } else { r.transpuesta() })
            }
            "TOCOL" | "TOROW" => {
                let m = self.matriz(&a[0])?;
                let quita = num(1, 0.)?.trunc();
                if !(0. ..=3.).contains(&quita) {
                    return Err(VALOR);
                }
                let por_col = a.get(2).is_some_and(|e| self.eval(e).verdad());
                let m = if por_col { m.transpuesta() } else { m };
                let v: Vec<Valor> = m.v.into_iter().filter(|x| !(quita as u8 & 1 == 1 && *x == Vacio || quita as u8 & 2 == 2 && x.es_error())).collect();
                if v.is_empty() {
                    return Err(CALC);
                }
                Ok(if n == "TOCOL" { Mat { f: v.len(), c: 1, v } } else { Mat { f: 1, c: v.len(), v } })
            }
            "TAKE" | "DROP" => {
                let m = self.matriz(&a[0])?;
                let lado = |i: usize, total: usize| -> Result<(usize, usize), u8> {
                    let Some(e) = a.get(i).filter(|e| !matches!(e, Expr::V(Vacio))) else { return Ok((0, total)) };
                    let k = self.numero(&self.eval(e))?.trunc();
                    let t = total as f64;
                    let (x, y) = if n == "TAKE" {
                        if k >= 0. { (0., k.min(t)) } else { ((t + k).max(0.), t) }
                    } else if k >= 0. {
                        (k.min(t), t)
                    } else {
                        (0., (t + k).max(0.))
                    };
                    Ok((x as usize, y as usize))
                };
                let (f0, f1) = lado(1, m.f)?;
                let (c0, c1) = lado(2, m.c)?;
                if f0 >= f1 || c0 >= c1 {
                    return Err(CALC);
                }
                Ok(Mat::de_filas((f0..f1).map(|i| m.fila(i)[c0..c1].to_vec()).collect(), c1 - c0))
            }
            "CHOOSECOLS" | "CHOOSEROWS" => {
                let m = self.matriz(&a[0])?;
                let m = if n == "CHOOSECOLS" { m.transpuesta() } else { m };
                let mut filas = vec![];
                for e in &a[1..] {
                    for k in lista(e)? {
                        let k = k.trunc();
                        let i = if k > 0. { k - 1. } else { m.f as f64 + k };
                        if k == 0. || i < 0. || i >= m.f as f64 {
                            return Err(VALOR);
                        }
                        filas.push(m.fila(i as usize).to_vec());
                    }
                }
                cabe(filas.len(), m.c)?;
                let r = Mat::de_filas(filas, m.c);
                Ok(if n == "CHOOSECOLS" { r.transpuesta() } else { r })
            }
            "FREQUENCY" => {
                let datos = self.nums(&a[..1])?;
                let grupos = self.nums(&a[1..2])?;
                let mut orden: Vec<usize> = (0..grupos.len()).collect();
                orden.sort_by(|x, y| grupos[*x].total_cmp(&grupos[*y]));
                let mut r = vec![0.; grupos.len() + 1];
                for x in datos {
                    let i = orden.partition_point(|k| grupos[*k] < x);
                    r[orden.get(i).copied().unwrap_or(grupos.len())] += 1.;
                }
                Ok(Mat { f: r.len(), c: 1, v: r.into_iter().map(Num).collect() })
            }
            "MODE.MULT" => {
                let x = self.nums(a)?;
                let mut m: HashMap<u64, usize> = HashMap::new();
                x.iter().for_each(|y| *m.entry(y.to_bits()).or_default() += 1);
                let max = m.values().copied().max().unwrap_or(0);
                if max < 2 {
                    return Err(ND);
                }
                let mut v = vec![];
                for y in x {
                    if m.get(&y.to_bits()) == Some(&max) {
                        m.remove(&y.to_bits());
                        v.push(Num(y));
                    }
                }
                Ok(Mat { f: v.len(), c: 1, v })
            }
            "TREND" => {
                let y = self.matriz(&a[0])?;
                let ys = y.v.iter().map(|v| self.numero(v)).collect::<Result<Vec<_>, _>>()?;
                let x = match a.get(1).filter(|e| !matches!(e, Expr::V(Vacio))) {
                    Some(e) => self.matriz(e)?,
                    None => Mat { f: y.f, c: y.c, v: (1..=ys.len()).map(|i| Num(i as f64)).collect() },
                };
                if x.v.len() != ys.len() {
                    // Varias variables: regresión múltiple, no se sabe.
                    self.dudar();
                    return Err(REF);
                }
                let xs = x.v.iter().map(|v| self.numero(v)).collect::<Result<Vec<_>, _>>()?;
                let nuevas = match a.get(2).filter(|e| !matches!(e, Expr::V(Vacio))) {
                    Some(e) => self.matriz(e)?,
                    None => x,
                };
                let con = a.get(3).is_none_or(|e| matches!(e, Expr::V(Vacio)) || self.eval(e).verdad());
                let k = ys.len() as f64;
                let (mx, my) = if con { (suma(&xs) / k, suma(&ys) / k) } else { (0., 0.) };
                let sxy: f64 = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum();
                let sxx: f64 = xs.iter().map(|x| (x - mx) * (x - mx)).sum();
                if sxx == 0. {
                    return Err(DIV0);
                }
                let b = sxy / sxx;
                let a0 = my - b * mx;
                let v = nuevas.v.iter().map(|x| self.numero(x).map(|x| Num(a0 + b * x))).collect::<Result<Vec<_>, _>>()?;
                Ok(Mat { f: nuevas.f, c: nuevas.c, v })
            }
            "TEXTSPLIT" => {
                let t = match self.eval(&a[0]) {
                    Error(e) => return Err(e),
                    x => x.txt(),
                };
                let seps = |i: usize| -> Result<Vec<Vec<char>>, u8> {
                    match a.get(i).filter(|e| !matches!(e, Expr::V(Vacio))) {
                        None => Ok(vec![]),
                        Some(e) => self.matriz(e)?.v.iter().map(|x| if let Error(e) = x { Err(*e) } else { Ok(x.txt().chars().collect()) }).filter(|x| x.as_ref().map_or(true, |v: &Vec<char>| !v.is_empty())).collect(),
                    }
                };
                let (cols, filas) = (seps(1)?, seps(2)?);
                if cols.is_empty() && filas.is_empty() {
                    return Err(VALOR);
                }
                let ignora = a.get(3).is_some_and(|e| self.eval(e).verdad());
                let mayus = num(4, 0.)? == 0.;
                let relleno = match a.get(5) {
                    Some(e) if !matches!(e, Expr::V(Vacio)) => self.eval(e),
                    _ => Error(ND),
                };
                let partir = |t: &[char], seps: &[Vec<char>]| -> Vec<Vec<char>> {
                    let igual = |x: &[char], y: &[char]| x.len() == y.len() && x.iter().zip(y).all(|(a, b)| a == b || !mayus && a.to_lowercase().eq(b.to_lowercase()));
                    let mut r = vec![];
                    let (mut ini, mut i) = (0, 0);
                    while i < t.len() {
                        match seps.iter().filter(|s| i + s.len() <= t.len() && igual(&t[i..i + s.len()], s)).map(|s| s.len()).max() {
                            Some(k) => {
                                r.push(t[ini..i].to_vec());
                                i += k;
                                ini = i;
                            }
                            None => i += 1,
                        }
                    }
                    r.push(t[ini..].to_vec());
                    if ignora {
                        r.retain(|x| !x.is_empty());
                    }
                    r
                };
                let t: Vec<char> = t.chars().collect();
                let filas: Vec<Vec<Valor>> = partir(&t, &filas).iter().map(|f| partir(f, &cols).into_iter().map(|x| Txt(x.into_iter().collect())).collect()).collect();
                let c = filas.iter().map(Vec::len).max().unwrap_or(0).max(1);
                cabe(filas.len(), c)?;
                Ok(Mat::de_filas(filas.into_iter().map(|mut f| {
                    f.resize(c, relleno.clone());
                    f
                }).collect(), c))
            }
            _ => Err(VALOR),
        }
    }
}

/// PERCENTIL.EXC sobre una lista ordenada.
fn percentil_exc(x: &[f64], p: f64) -> Result<f64, u8> {
    let n = x.len() as f64 + 1.;
    if x.is_empty() || !(0. ..=1.).contains(&p) || p * n < 1. || p * n > n - 1. {
        return Err(NUM);
    }
    let r = p * n - 1.;
    let i = r.floor();
    let d = r - i;
    let i = i as usize;
    Ok(if d == 0. || i + 1 >= x.len() { x[i] } else { x[i] + d * (x[i + 1] - x[i]) })
}
/// RANGO.PERCENTIL, como LibreOffice.
fn rango_percentil(x: &[f64], v: f64, incluye: bool) -> f64 {
    let n = x.len();
    if v == x[0] {
        return if incluye { 0. } else { 1. / (n + 1) as f64 };
    }
    let (mut previos, mut viejo) = (0, x[0]);
    let mut i = 1;
    while i < n && x[i] < v {
        if x[i] != viejo {
            previos = i;
            viejo = x[i];
        }
        i += 1;
    }
    if i < n && x[i] != viejo {
        previos = i;
    }
    let div = |a: f64, b: f64| if b == 0. { 0. } else { a / b };
    if i < n && v == x[i] {
        return if incluye { div(previos as f64, (n - 1) as f64) } else { (i + 1) as f64 / (n + 1) as f64 };
    }
    if previos == 0 {
        return 0.;
    }
    let f = (v - x[previos - 1]) / (x[previos] - x[previos - 1]);
    if incluye { div((previos - 1) as f64 + f, (n - 1) as f64) } else { (previos as f64 + f) / (n + 1) as f64 }
}
fn ddb(c: f64, r: f64, l: f64, p: f64, f: f64) -> f64 {
    let mut tasa = f / l;
    let viejo = if tasa >= 1. {
        tasa = 1.;
        if p == 1. { c } else { 0. }
    } else {
        c * (1. - tasa).powf(p - 1.)
    };
    let nuevo = c * (1. - tasa).powf(p);
    let d = if nuevo < r { viejo - r } else { viejo - nuevo };
    d.max(0.)
}
fn vdb_entre(c: f64, r: f64, l: f64, l1: f64, p: f64, f: f64) -> f64 {
    let fin = p.ceil();
    let (mut v, mut lineal, mut resto, mut ya) = (0., 0., c - r, false);
    for i in 1..=fin as u64 {
        let mut t = if ya {
            lineal
        } else {
            let d = ddb(c, r, l, i as f64, f);
            lineal = resto / (l1 - (i - 1) as f64);
            if lineal > d {
                ya = true;
                lineal
            } else {
                resto -= d;
                d
            }
        };
        if i as f64 == fin {
            t *= p + 1. - fin;
        }
        v += t;
    }
    v
}
fn vdb(mut c: f64, r: f64, l: f64, a: f64, b: f64, f: f64, fijo: bool) -> f64 {
    let (ia, ib) = (a.floor(), b.ceil());
    if fijo {
        let mut v = 0.;
        for i in ia as u64 + 1..=ib as u64 {
            let mut t = ddb(c, r, l, i as f64, f);
            if i as f64 == ia + 1. {
                t *= b.min(ia + 1.) - a;
            } else if i as f64 == ib {
                t *= b + 1. - ib;
            }
            v += t;
        }
        return v;
    }
    let mut parte = 0.;
    if a != ia {
        let resto = c - vdb_entre(c, r, l, l, ia, f);
        parte += (a - ia) * vdb_entre(resto, r, l, l - ia, 1., f);
    }
    if b != ib {
        let resto = c - vdb_entre(c, r, l, l, ib - 1., f);
        parte += (ib - b) * vdb_entre(resto, r, l, l - ib + 1., 1., f);
    }
    c -= vdb_entre(c, r, l, l, ia, f);
    vdb_entre(c, r, l, l - ia, ib - ia, f) - parte
}

/// Números romanos; `modo` de 0 (clásico) a 4 (lo más corto), como LibreOffice.
fn romano(mut x: u32, modo: u32) -> String {
    const L: [char; 7] = ['M', 'D', 'C', 'L', 'X', 'V', 'I'];
    const V: [u32; 7] = [1000, 500, 100, 50, 10, 5, 1];
    let mut s = String::new();
    for i in 0..=3 {
        let mut k = 2 * i;
        let d = x / V[k];
        if d % 5 == 4 {
            let k2 = if d == 4 { k - 1 } else { k - 2 };
            let mut pasos = 0;
            while pasos < modo && k < 6 {
                pasos += 1;
                if V[k2] - V[k + 1] <= x {
                    k += 1;
                } else {
                    pasos = modo;
                }
            }
            s.push(L[k]);
            s.push(L[k2]);
            x = x + V[k] - V[k2];
        } else {
            if d > 4 {
                s.push(L[k - 1]);
            }
            (0..d % 5).for_each(|_| s.push(L[k]));
            x %= V[k];
        }
    }
    s
}
fn arabigo(t: &str) -> Option<f64> {
    let t = t.trim();
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let val = |c: char| match c.to_ascii_uppercase() {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    };
    let v = t.chars().map(val).collect::<Option<Vec<i64>>>()?;
    let mut r = 0;
    for (i, x) in v.iter().enumerate() {
        if v.get(i + 1).is_some_and(|y| y > x) { r -= x } else { r += x }
    }
    if r > 255_000 {
        return None;
    }
    Some(if neg { -r } else { r } as f64)
}
fn en_base(mut x: u64, b: u32) -> String {
    let mut s = vec![];
    loop {
        s.push(std::char::from_digit((x % b as u64) as u32, b).unwrap_or('0').to_ascii_uppercase());
        x /= b as u64;
        if x == 0 {
            break;
        }
    }
    s.iter().rev().collect()
}

/// Función de error complementaria.
pub(crate) fn erfc(x: f64) -> f64 {
    if x < 0. {
        return 2. - erfc(-x);
    }
    if x < 2.5 {
        // erf = 2/√π·e^(-x²)·Σ 2ⁿx^(2n+1)/(2n+1)!!, con todos los términos positivos.
        let (mut t, mut s, mut n) = (x, x, 0.);
        while t > s * 1e-17 {
            n += 1.;
            t *= 2. * x * x / (2. * n + 1.);
            s += t;
        }
        return 1. - 2. / PI.sqrt() * (-x * x).exp() * s;
    }
    // Fracción continua, por el método de Lentz.
    let (mut f, mut c, mut d) = (x, x, 0f64);
    for k in 1..300 {
        let a = k as f64 / 2.;
        d = x + a * d;
        c = x + a / c;
        d = 1. / d;
        let delta = c * d;
        f *= delta;
        if (delta - 1.).abs() < 1e-16 {
            break;
        }
    }
    (-x * x).exp() / PI.sqrt() / f
}
/// Distribución normal estándar acumulada.
pub(crate) fn normal(z: f64) -> f64 {
    0.5 * erfc(-z / std::f64::consts::SQRT_2)
}
/// Inversa de la normal estándar: Acklam y dos pasos de Halley.
pub(crate) fn normal_inv(p: f64) -> f64 {
    #[allow(clippy::excessive_precision)]
    const A: [f64; 6] = [-3.969683028665376e+01, 2.209460984245205e+02, -2.759285104469687e+02, 1.383577518672690e+02, -3.066479806614716e+01, 2.506628277459239e+00];
    const B: [f64; 5] = [-5.447609879822406e+01, 1.615858368580409e+02, -1.556989798598866e+02, 6.680131188771972e+01, -1.328068155288572e+01];
    const C: [f64; 6] = [-7.784894002430293e-03, -3.223964580411365e-01, -2.400758277161838e+00, -2.549732539343734e+00, 4.374664141464968e+00, 2.938163982698783e+00];
    const D: [f64; 4] = [7.784695709041462e-03, 3.224671290700398e-01, 2.445134137142996e+00, 3.754408661907416e+00];
    let cola = |q: f64| (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5]) / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.);
    let mut x = if p < 0.02425 {
        cola((-2. * p.ln()).sqrt())
    } else if p > 1. - 0.02425 {
        -cola((-2. * (1. - p).ln()).sqrt())
    } else {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.)
    };
    for _ in 0..2 {
        let e = normal(x) - p;
        let u = e * (2. * PI).sqrt() * (x * x / 2.).exp();
        x -= u / (1. + x * u / 2.);
    }
    x
}
/// Logaritmo de la función gamma (Lanczos).
pub(crate) fn ln_gamma(x: f64) -> f64 {
    const G: [f64; 9] = [0.999_999_999_999_809_9, 676.5203681218851, -1259.1392167224028, 771.323_428_777_653_1, -176.615_029_162_140_6, 12.507343278686905, -0.13857109526572012, 9.984_369_578_019_572e-6, 1.5056327351493116e-7];
    if x < 0.5 {
        return (PI / (PI * x).sin()).abs().ln() - ln_gamma(1. - x);
    }
    let x = x - 1.;
    let t = x + 7.5;
    let a = G.iter().enumerate().skip(1).fold(G[0], |s, (i, g)| s + g / (x + i as f64));
    0.5 * (2. * PI).ln() + (x + 0.5) * t.ln() - t + a.ln()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn numeros_especiales() {
        assert!((normal(1.) - 0.841_344_746_068_542_9).abs() < 1e-15);
        assert!((normal(-5.) - 2.866_515_718_791_939e-7).abs() < 1e-20);
        assert!((normal_inv(0.975) - 1.959_963_984_540_054).abs() < 1e-13);
        assert!((normal_inv(1e-10) + 6.361_340_902_404_056).abs() < 1e-11);
        assert!((ln_gamma(10.) - 362_880f64.ln()).abs() < 1e-12);
        assert_eq!((romano(1999, 0).as_str(), romano(1999, 4).as_str(), romano(499, 0).as_str()), ("MCMXCIX", "MIM", "CDXCIX"));
        assert_eq!((arabigo("mcmxcix"), arabigo(""), arabigo("x1")), (Some(1999.), Some(0.), None));
        assert_eq!((en_base(255, 16).as_str(), en_base(0, 2).as_str()), ("FF", "0"));
    }
}
