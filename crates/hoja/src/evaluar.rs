//! Evaluador mínimo para las reglas de formato condicional con fórmula.
use crate::funciones::{fichas, ref_a1, Ficha};
use crate::{Hoja, Libro, Rango, Tipo, MAX_COLS, MAX_FILAS};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Lo más largo que admite Excel en una celda.
const MAX_TEXTO: usize = 32_767;
const MAX_FORMULA: usize = 8_192;
/// Posiciones en la lista de errores de `lib.rs`.
const DIV0: u64 = 1;
const VALOR: u64 = 2;
const NUM: u64 = 5;

#[derive(Clone, Debug, PartialEq)]
pub enum Valor {
    Num(f64),
    Txt(String),
    Log(bool),
    Vacio,
    Error,
}

#[derive(Clone, Debug)]
struct Ref {
    c: u32,
    cf: bool,
    f: u32,
    ff: bool,
}
#[derive(Clone, Debug)]
pub enum Expr {
    V(Valor),
    R(u32, bool, u32, bool),
    Rango((u32, bool, u32, bool), (u32, bool, u32, bool)),
    Neg(Box<Expr>),
    Pct(Box<Expr>),
    Bin(String, Box<Expr>, Box<Expr>),
    F(String, Vec<Expr>),
}

struct Analizador {
    v: Vec<Ficha>,
    i: usize,
    prof: usize,
    ops: usize,
}

const FUNCIONES: &[&str] = &[
    "AND", "OR", "NOT", "IF", "ROW", "COLUMN", "MOD", "ISBLANK", "ISNUMBER", "ISTEXT", "ISERROR", "LEN", "ABS",
    "SUM", "MAX", "MIN", "AVERAGE", "COUNTIF", "COUNTA", "COUNT", "INT", "LEFT", "RIGHT", "TRUE", "FALSE",
    "UPPER", "LOWER", "TRIM", "SEARCH", "FIND", "ROUND", "TODAY", "WEEKDAY", "IFERROR", "EXACT", "ISEVEN", "ISODD",
    "ISOWEEKNUM", "WEEKNUM", "YEAR", "MONTH", "DAY", "PRODUCT",
];

impl Analizador {
    fn op(&self) -> Option<&str> {
        match self.v.get(self.i) {
            Some(Ficha::Op(o)) => Some(o),
            _ => None,
        }
    }
    fn toma(&mut self, o: &str) -> Option<()> {
        (self.op() == Some(o)).then(|| self.i += 1)
    }
    fn nivel(&mut self, n: usize) -> Option<Expr> {
        const N: [&[&str]; 5] = [&["=", "<>", "<", ">", "<=", ">="], &["&"], &["+", "-"], &["*", "/"], &["^"]];
        if n == N.len() {
            return self.unario();
        }
        let mut a = self.nivel(n + 1)?;
        while let Some(o) = self.op().filter(|o| N[n].contains(o)).map(String::from) {
            self.i += 1;
            // Cada operador encadenado es un nivel más al evaluar.
            self.ops += 1;
            if self.ops > 1000 {
                return None;
            }
            a = Expr::Bin(o, a.into(), self.nivel(n + 1)?.into());
        }
        Some(a)
    }
    fn unario(&mut self) -> Option<Expr> {
        self.prof += 1;
        if self.prof > 60 {
            return None;
        }
        let r = if self.toma("-").is_some() {
            Expr::Neg(self.unario()?.into())
        } else if self.toma("+").is_some() {
            self.unario()?
        } else {
            let mut a = self.atomo()?;
            while self.toma("%").is_some() {
                a = Expr::Pct(a.into());
            }
            a
        };
        self.prof -= 1;
        Some(r)
    }
    fn atomo(&mut self) -> Option<Expr> {
        let f = self.v.get(self.i)?.clone();
        self.i += 1;
        Some(match f {
            Ficha::Num(n) => Expr::V(Valor::Num(n.parse().ok()?)),
            Ficha::Cadena(s) => Expr::V(Valor::Txt(s.get(1..s.len().max(2) - 1)?.replace("\"\"", "\""))),
            // Se vería otro error distinto del escrito.
            Ficha::Error(_) => return None,
            Ficha::Op(o) if o == "(" => {
                let e = self.nivel(0)?;
                self.toma(")")?;
                e
            }
            Ficha::Op(_) => return None,
            Ficha::Ident(t) => {
                if self.toma("(").is_some() {
                    let n = t.to_ascii_uppercase();
                    if !FUNCIONES.contains(&n.as_str()) {
                        return None;
                    }
                    let mut a = vec![];
                    if self.toma(")").is_none() {
                        loop {
                            a.push(self.nivel(0)?);
                            if self.toma(",").is_none() {
                                break;
                            }
                        }
                        self.toma(")")?;
                    }
                    return Some(Expr::F(n, a));
                }
                match t.to_ascii_uppercase().as_str() {
                    "TRUE" => return Some(Expr::V(Valor::Log(true))),
                    "FALSE" => return Some(Expr::V(Valor::Log(false))),
                    _ => {}
                }
                let a = ref_a1(&t)?;
                if self.toma(":").is_some() {
                    let Some(Ficha::Ident(b)) = self.v.get(self.i) else { return None };
                    let b = ref_a1(b)?;
                    self.i += 1;
                    Expr::Rango(a, b)
                } else {
                    Expr::R(a.0, a.1, a.2, a.3)
                }
            }
        })
    }
}

/// Número de argumentos admitido y cuántos de los primeros pueden ser rangos.
fn firma(n: &str) -> (usize, usize, usize) {
    match n {
        "TRUE" | "FALSE" | "TODAY" => (0, 0, 0),
        "AND" | "OR" | "SUM" | "MAX" | "MIN" | "AVERAGE" | "COUNTA" | "COUNT" | "PRODUCT" => (1, 255, 255),
        "ROW" | "COLUMN" => (0, 1, 1),
        "COUNTIF" => (2, 2, 1),
        "IF" => (2, 3, 0),
        "MOD" | "ROUND" | "IFERROR" | "EXACT" => (2, 2, 0),
        "SEARCH" | "FIND" => (2, 3, 0),
        "LEFT" | "RIGHT" | "WEEKDAY" | "WEEKNUM" => (1, 2, 0),
        _ => (1, 1, 0),
    }
}
/// Un rango donde va un solo valor es una fórmula matricial: no se sabe calcular.
fn valida(e: &Expr) -> bool {
    match e {
        Expr::V(_) | Expr::R(..) => true,
        Expr::Rango(..) => false,
        Expr::Neg(a) | Expr::Pct(a) => valida(a),
        Expr::Bin(_, a, b) => valida(a) && valida(b),
        Expr::F(n, a) => {
            let (min, max, rangos) = firma(n);
            let solo_ref = matches!(n.as_str(), "ROW" | "COLUMN" | "COUNTIF");
            (min..=max).contains(&a.len())
                && a.iter().enumerate().all(|(i, x)| match x {
                    Expr::Rango(..) => i < rangos,
                    Expr::R(..) => true,
                    _ => !(solo_ref && i == 0) && valida(x),
                })
        }
    }
}

/// `None` si usa algo que no se sabe evaluar.
pub fn compilar(f: &str) -> Option<Expr> {
    if f.chars().take(MAX_FORMULA + 1).count() > MAX_FORMULA {
        return None;
    }
    let v = fichas(f.trim_start_matches('='))
        .into_iter()
        .filter(|x| !matches!(x, Ficha::Op(o) if o.trim().is_empty()))
        .collect();
    let mut a = Analizador { v, i: 0, prof: 0, ops: 0 };
    let e = a.nivel(0)?;
    (a.i == a.v.len() && valida(&e)).then_some(e)
}

/// Contexto: celda evaluada y celda para la que se escribió la fórmula.
pub struct Ctx<'a> {
    pub libro: &'a Libro,
    pub hoja: &'a Hoja,
    pub celda: (u32, u32),
    pub base: (u32, u32),
    pub cuenta: Cuenta,
}
/// Lo gastado en un cálculo y lo que salió de él.
#[derive(Default)]
pub struct Cuenta {
    celdas: Cell<u64>,
    /// El resultado no es de fiar: hay que enseñar la fórmula.
    dudoso: Cell<bool>,
    error: Cell<u64>,
}
const MAX_CELDAS: u64 = 5_000_000;

pub fn valor_celda(l: &Libro, h: &Hoja, f: u32, c: u32) -> Valor {
    match h.celda(f, c) {
        None => Valor::Vacio,
        Some(x) => match x.tipo {
            Tipo::Vacia => Valor::Vacio,
            Tipo::Num => Valor::Num(f64::from_bits(x.dato)),
            Tipo::Logico => Valor::Log(x.dato != 0),
            Tipo::Error => Valor::Error,
            _ => Valor::Txt(l.crudo(h, x).into()),
        },
    }
}

fn numero(t: &str) -> Option<f64> {
    let t = t.trim();
    // `parse` también admite «inf» y «nan».
    t.bytes().all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)).then(|| t.parse().ok()).flatten().filter(|x: &f64| x.is_finite())
}

impl Valor {
    pub fn num(&self) -> Option<f64> {
        match self {
            Valor::Num(n) => Some(*n),
            Valor::Log(b) => Some(*b as u8 as f64),
            Valor::Vacio => Some(0.),
            Valor::Txt(t) => numero(t),
            Valor::Error => None,
        }
    }
    fn txt(&self) -> String {
        match self {
            Valor::Num(n) => ooxml::formato::general(*n, 15),
            Valor::Txt(t) => t.clone(),
            Valor::Log(b) => if *b { "VERDADERO" } else { "FALSO" }.into(),
            _ => String::new(),
        }
    }
    pub fn verdad(&self) -> bool {
        match self {
            Valor::Log(b) => *b,
            Valor::Num(n) => *n != 0.,
            _ => false,
        }
    }
}

pub fn comparar(a: &Valor, b: &Valor) -> Option<std::cmp::Ordering> {
    use Valor::*;
    let orden = |v: &Valor| match v {
        Num(_) | Vacio => 0,
        Txt(_) => 1,
        Log(_) => 2,
        Error => 3,
    };
    match (a, b) {
        (Error, _) | (_, Error) => None,
        (Vacio, Txt(t)) => Some("".cmp(t.as_str())),
        (Txt(t), Vacio) => Some(t.as_str().cmp("")),
        (Txt(x), Txt(y)) => Some(x.to_lowercase().cmp(&y.to_lowercase())),
        (Log(x), Log(y)) => Some(x.cmp(y)),
        _ if orden(a) == orden(b) => {
            // Excel compara con 15 cifras: 0,1+0,2 es igual a 0,3.
            let (x, y) = (a.num()?, b.num()?);
            if (x - y).abs() <= 4. * f64::EPSILON * x.abs().max(y.abs()) {
                return Some(std::cmp::Ordering::Equal);
            }
            x.partial_cmp(&y)
        }
        _ => Some(orden(a).cmp(&orden(b))),
    }
}

impl Ctx<'_> {
    fn ubicar(&self, r: &(u32, bool, u32, bool)) -> Option<(u32, u32)> {
        let r = Ref { c: r.0, cf: r.1, f: r.2, ff: r.3 };
        let m = |x: u32, fijo: bool, a: u32, b: u32, max: u32| {
            let y = if fijo { x as i64 } else { x as i64 + a as i64 - b as i64 };
            (0..max as i64).contains(&y).then_some(y as u32)
        };
        Some((
            m(r.f, r.ff, self.celda.0, self.base.0, MAX_FILAS)?,
            m(r.c, r.cf, self.celda.1, self.base.1, MAX_COLS)?,
        ))
    }
    fn rango(&self, e: &Expr) -> Option<Rango> {
        let (a, b) = match e {
            Expr::R(c, cf, f, ff) => {
                let p = self.ubicar(&(*c, *cf, *f, *ff))?;
                (p, p)
            }
            Expr::Rango(a, b) => (self.ubicar(a)?, self.ubicar(b)?),
            _ => return None,
        };
        Some(Rango { f0: a.0.min(b.0), c0: a.1.min(b.1), f1: a.0.max(b.0), c1: a.1.max(b.1) })
    }
    /// Valores de los argumentos, y si están escritos en la propia fórmula.
    fn valores(&self, a: &[Expr]) -> Vec<(Valor, bool)> {
        let mut v = vec![];
        for e in a {
            let Some(r) = self.rango(e) else {
                v.push((self.eval(e), true));
                continue;
            };
            for (f, c) in self.hoja.en_rango(r) {
                if !self.gastar(1) {
                    return v;
                }
                v.push((self.celda_en(f, c.col as u32), false));
            }
        }
        v
    }
    fn gastar(&self, n: u64) -> bool {
        let c = &self.cuenta;
        c.celdas.set(c.celdas.get() + n);
        if c.celdas.get() > MAX_CELDAS {
            c.dudoso.set(true);
        }
        !c.dudoso.get()
    }
    fn error(&self, e: u64) -> Valor {
        self.cuenta.error.set(e);
        Valor::Error
    }
    fn celda_en(&self, f: u32, c: u32) -> Valor {
        let v = valor_celda(self.libro, self.hoja, f, c);
        if v == Valor::Error {
            self.cuenta.error.set(self.hoja.celda(f, c).map_or(VALOR, |x| x.dato));
        }
        v
    }
    fn num(&self, v: &Valor) -> Option<f64> {
        let n = v.num();
        if let (None, Valor::Txt(t)) = (n, v) {
            // «1,5» o «3/4/2024» son números para Excel según el idioma.
            if t.bytes().any(|b| b.is_ascii_digit()) {
                self.cuenta.dudoso.set(true);
            }
            self.error(VALOR);
        }
        n
    }
    fn txt(&self, t: String) -> Valor {
        if t.len() > MAX_TEXTO && t.chars().count() > MAX_TEXTO {
            return self.error(VALOR);
        }
        self.gastar(t.len() as u64 / 16);
        Valor::Txt(t)
    }
    /// Números de una lista de argumentos; el primer error manda.
    fn nums(&self, a: &[Expr]) -> Result<Vec<f64>, Valor> {
        let mut r = vec![];
        for (x, directo) in self.valores(a) {
            match x {
                Valor::Error => return Err(x),
                Valor::Num(n) => r.push(n),
                _ if directo => r.push(self.num(&x).ok_or(Valor::Error)?),
                _ => {}
            }
        }
        Ok(r)
    }
    /// Resultado, o nada si no es de fiar.
    fn calcular(&self, e: &Expr) -> Option<Valor> {
        let v = self.eval(e);
        (!self.cuenta.dudoso.get()).then_some(v)
    }
    pub fn eval(&self, e: &Expr) -> Valor {
        use Valor::*;
        match e {
            Expr::V(v) => v.clone(),
            Expr::R(c, cf, f, ff) => match self.ubicar(&(*c, *cf, *f, *ff)) {
                Some((f, c)) => self.celda_en(f, c),
                None => self.error(3),
            },
            Expr::Rango(..) => Error,
            Expr::Neg(a) => self.num(&self.eval(a)).map_or(Error, |x| Num(-x)),
            Expr::Pct(a) => self.num(&self.eval(a)).map_or(Error, |x| Num(x / 100.)),
            Expr::Bin(o, a, b) => {
                let (a, b) = (self.eval(a), self.eval(b));
                if o == "&" {
                    return if a == Error || b == Error { Error } else { self.txt(a.txt() + &b.txt()) };
                }
                if matches!(o.as_str(), "+" | "-" | "*" | "/" | "^") {
                    let (Some(x), Some(y)) = (self.num(&a), self.num(&b)) else { return Error };
                    if o == "/" && y == 0. {
                        return self.error(DIV0);
                    }
                    let r = match o.as_str() {
                        "+" => x + y,
                        "-" => x - y,
                        "*" => x * y,
                        "/" => x / y,
                        _ => x.powf(y),
                    };
                    return if r.is_finite() { Num(r) } else { self.error(NUM) };
                }
                use std::cmp::Ordering::*;
                match comparar(&a, &b) {
                    None => Error,
                    Some(c) => Log(match o.as_str() {
                        "=" => c == Equal,
                        "<>" => c != Equal,
                        "<" => c == Less,
                        ">" => c == Greater,
                        "<=" => c != Greater,
                        _ => c != Less,
                    }),
                }
            }
            Expr::F(n, a) => self.funcion(n, a),
        }
    }
    fn funcion(&self, n: &str, a: &[Expr]) -> Valor {
        use Valor::*;
        // Cada argumento se evalúa una sola vez: si no, el coste se dobla en cada nivel.
        let examina = matches!(n, "IF" | "IFERROR" | "COUNTIF" | "ROW" | "COLUMN") || firma(n).1 > 3;
        let hechos: Vec<Valor> = if examina { vec![] } else { a.iter().map(|e| self.eval(e)).collect() };
        // Un error en cualquier argumento es el resultado, salvo en las que lo examinan.
        if !n.starts_with("IS") || matches!(n, "ISEVEN" | "ISODD" | "ISOWEEKNUM") {
            if let Some(e) = hechos.iter().find(|x| **x == Error) {
                return e.clone();
            }
        }
        let v = |i: usize| match hechos.get(i) {
            Some(x) => x.clone(),
            None => a.get(i).map_or(Vacio, |e| self.eval(e)),
        };
        let num = |i: usize| self.num(&v(i));
        let o = |x: Option<f64>| match x {
            None => Error,
            Some(x) if x.is_finite() => Num(x),
            _ => self.error(NUM),
        };
        match n {
            "TRUE" => Log(true),
            "FALSE" => Log(false),
            "AND" | "OR" => {
                let mut x = vec![];
                for (y, directo) in self.valores(a) {
                    match y {
                        Error => return Error,
                        Vacio => {}
                        Txt(_) if !directo => {}
                        Txt(_) => return self.error(VALOR),
                        y => x.push(y.verdad()),
                    }
                }
                match n {
                    _ if x.is_empty() => self.error(VALOR),
                    "AND" => Log(x.iter().all(|y| *y)),
                    _ => Log(x.iter().any(|y| *y)),
                }
            }
            "NOT" => match v(0) {
                Error => Error,
                Txt(_) => self.error(VALOR),
                x => Log(!x.verdad()),
            },
            "IF" => match v(0) {
                Error => Error,
                Txt(_) => self.error(VALOR),
                x if x.verdad() => v(1),
                _ if a.len() > 2 => v(2),
                _ => Log(false),
            },
            "IFERROR" => match v(0) {
                Error => v(1),
                x => x,
            },
            "ROW" => Num(a.first().map_or(Some(self.celda.0), |e| self.rango(e).map(|r| r.f0)).map_or(0., |x| x as f64 + 1.)),
            "COLUMN" => Num(a.first().map_or(Some(self.celda.1), |e| self.rango(e).map(|r| r.c0)).map_or(0., |x| x as f64 + 1.)),
            "MOD" => match (num(0), num(1)) {
                (Some(x), Some(y)) if y != 0. => Num(x - y * (x / y).floor()),
                (Some(_), Some(_)) => self.error(DIV0),
                _ => Error,
            },
            "ISBLANK" => Log(v(0) == Vacio),
            "ISNUMBER" => Log(matches!(v(0), Num(_))),
            "ISTEXT" => Log(matches!(v(0), Txt(_))),
            "ISERROR" => Log(v(0) == Error),
            "ISEVEN" => num(0).map_or(Error, |x| Log(x.trunc() % 2. == 0.)),
            "ISODD" => num(0).map_or(Error, |x| Log(x.trunc() % 2. != 0.)),
            "LEN" => Num(v(0).txt().chars().count() as f64),
            "UPPER" => self.txt(v(0).txt().to_uppercase()),
            "LOWER" => self.txt(v(0).txt().to_lowercase()),
            "TRIM" => self.txt(v(0).txt().split(' ').filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")),
            "EXACT" => Log(v(0).txt() == v(1).txt()),
            "LEFT" | "RIGHT" => {
                let t: Vec<char> = v(0).txt().chars().collect();
                let k = if a.len() > 1 { num(1) } else { Some(1.) };
                let Some(k) = k else { return Error };
                if k < 0. {
                    return self.error(VALOR);
                }
                let k = (k as usize).min(t.len());
                Txt(if n == "LEFT" { t[..k].iter().collect() } else { t[t.len() - k..].iter().collect() })
            }
            "SEARCH" | "FIND" => {
                let (mut x, mut y) = (v(0).txt(), v(1).txt());
                if n == "SEARCH" {
                    x = x.to_lowercase();
                    y = y.to_lowercase();
                }
                // SEARCH admite comodines, que no se saben tratar aquí.
                if n == "SEARCH" && x.contains(['*', '?', '~']) {
                    self.cuenta.dudoso.set(true);
                    return Error;
                }
                let desde = if a.len() > 2 { num(2) } else { Some(1.) };
                let Some(desde) = desde else { return Error };
                let largo = y.chars().count();
                if desde < 1. || desde as usize > largo + 1 {
                    return self.error(VALOR);
                }
                let salto = y.char_indices().nth(desde as usize - 1).map_or(y.len(), |c| c.0);
                match y[salto..].find(&x) {
                    Some(i) => Num(y[..salto + i].chars().count() as f64 + 1.),
                    None => self.error(VALOR),
                }
            }
            "ABS" => o(num(0).map(f64::abs)),
            "INT" => o(num(0).map(f64::floor)),
            "ROUND" => {
                let (Some(x), Some(d)) = (num(0), num(1)) else { return Error };
                let k = 10f64.powi(d.trunc().abs().min(15.) as i32);
                // 1,005 se guarda como 1,00499…: Excel redondea sobre 15 cifras.
                let red = |x: f64| (x * (1. + 4. * f64::EPSILON)).round();
                o(Some(if d < 0. { red(x / k) * k } else { red(x * k) / k }))
            }
            "COUNT" => Num(self.valores(a).iter().filter(|(x, d)| matches!(x, Num(_)) || *d && *x != Vacio && x.num().is_some()).count() as f64),
            "COUNTA" => Num(self.valores(a).iter().filter(|x| x.0 != Vacio).count() as f64),
            "SUM" | "MAX" | "MIN" | "AVERAGE" | "PRODUCT" => {
                let x = match self.nums(a) {
                    Ok(x) => x,
                    Err(e) => return e,
                };
                match n {
                    "SUM" => o(Some(x.iter().sum())),
                    "MAX" => Num(x.into_iter().reduce(f64::max).unwrap_or(0.)),
                    "MIN" => Num(x.into_iter().reduce(f64::min).unwrap_or(0.)),
                    "PRODUCT" => o(Some(if x.is_empty() { 0. } else { x.iter().product() })),
                    _ if x.is_empty() => self.error(DIV0),
                    _ => o(Some(x.iter().sum::<f64>() / x.len() as f64)),
                }
            }
            "COUNTIF" => {
                let crit = v(1);
                let (op, val) = match &crit {
                    Txt(t) => {
                        let op = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|o| t.starts_with(o));
                        let r = &t[op.map_or(0, |o| o.len())..];
                        (op.unwrap_or("="), numero(r).map_or(Txt(r.into()), Num))
                    }
                    x => ("=", x.clone()),
                };
                let raro = match &val {
                    // Vacíos, lógicos, errores, fechas y decimales con coma tienen reglas propias.
                    Txt(t) => {
                        let parece = t.contains(|c: char| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || " ,./:-%€$".contains(c));
                        t.is_empty() || t.starts_with('#') || parece || matches!(t.to_lowercase().as_str(), "true" | "false" | "verdadero" | "falso")
                    }
                    Num(_) => false,
                    Log(_) => false,
                    _ => true,
                };
                let comodin = matches!(&val, Txt(t) if t.contains(['*', '?', '~']));
                if raro || comodin && !matches!(op, "=" | "<>") {
                    self.cuenta.dudoso.set(true);
                    return Error;
                }
                let patron: Vec<char> = if let Txt(t) = &val { t.to_lowercase().chars().collect() } else { vec![] };
                let Some(g) = self.rango(&a[0]) else { return self.error(3) };
                let todos: Vec<Valor> = self.valores(&a[..1]).into_iter().map(|x| x.0).collect();
                if op == "<>" {
                    // Cuenta también las celdas vacías, que no están en la lista.
                    let total = (g.f1 - g.f0 + 1) as u64 * (g.c1 - g.c0 + 1) as u64;
                    let iguales = todos.iter().filter(|x| coincide(x, &val, &patron)).count() as u64;
                    return Num((total - iguales) as f64);
                }
                if op == "=" {
                    return Num(todos.iter().filter(|x| coincide(x, &val, &patron)).count() as f64);
                }
                let cuenta = todos.iter().filter(|x| {
                    use std::cmp::Ordering::*;
                    if std::mem::discriminant(*x) != std::mem::discriminant(&val) {
                        return false;
                    }
                    match comparar(x, &val) {
                        None => false,
                        Some(c) => match op {
                            "<" => c == Less,
                            ">" => c == Greater,
                            "<=" => c != Greater,
                            _ => c != Less,
                        },
                    }
                });
                Num(cuenta.count() as f64)
            }
            "TODAY" => Num(hoy(self.libro.f1904)),
            "YEAR" | "MONTH" | "DAY" | "WEEKDAY" | "WEEKNUM" | "ISOWEEKNUM" if num(0).is_some_and(|x| !(0. ..2_958_466.).contains(&x)) => self.error(NUM),
            "YEAR" | "MONTH" | "DAY" => num(0).map_or(Error, |x| {
                let z = ooxml::formato::fecha(x.clamp(0., 3e6) as i64, self.libro.f1904);
                Num(match n {
                    "YEAR" => z.0 as f64,
                    "MONTH" => z.1 as f64,
                    _ => z.2 as f64,
                })
            }),
            "ISOWEEKNUM" | "WEEKNUM" => {
                let Some(x) = num(0) else { return Error };
                let tipo = if n == "ISOWEEKNUM" {
                    21
                } else if a.len() > 1 {
                    num(1).unwrap_or(0.) as i64
                } else {
                    1
                };
                let d = x.clamp(0., 3e6) as i64;
                let fe = |d: i64| ooxml::formato::fecha(d, self.libro.f1904);
                // Días transcurridos del año de esa fecha.
                let del_anio = |d: i64| (1..=366).find(|k| fe(d - k).0 != fe(d).0).unwrap_or(1) - 1;
                match tipo {
                    21 => {
                        let jueves = d - (fe(d).3 as i64 + 6) % 7 + 3;
                        Num((del_anio(jueves) / 7 + 1) as f64)
                    }
                    1 | 2 | 11..=17 => {
                        let ini = match tipo {
                            1 => 0,
                            2 => 1,
                            t => (t - 10) % 7,
                        };
                        let k = del_anio(d);
                        let s = (fe(d - k).3 as i64 - ini).rem_euclid(7);
                        Num(((k + s) / 7 + 1) as f64)
                    }
                    _ => self.error(NUM),
                }
            }
            "WEEKDAY" => {
                let Some(x) = num(0) else { return Error };
                let s = ooxml::formato::fecha(x.clamp(0., 3e6) as i64, self.libro.f1904).3 as f64;
                let tipo = if a.len() > 1 { num(1) } else { Some(1.) };
                let Some(tipo) = tipo else { return Error };
                Num(match tipo as i64 {
                    1 => s + 1.,
                    2 => (s + 6.) % 7. + 1.,
                    3 => (s + 6.) % 7.,
                    // 11 es lunes = 1; 17, domingo = 1.
                    t @ 11..=17 => (s - (t - 10) as f64).rem_euclid(7.) + 1.,
                    _ => return self.error(NUM),
                })
            }
            _ => Error,
        }
    }
}

/// Igualdad de CONTAR.SI, con `*`, `?` y `~`. `patron` es `val` en minúsculas.
fn coincide(x: &Valor, val: &Valor, patron: &[char]) -> bool {
    let Valor::Txt(t) = x else { return x == val };
    if !matches!(val, Valor::Txt(_)) {
        // Un texto con forma de número también cuenta como ese número.
        return matches!(val, Valor::Num(n) if numero(t) == Some(*n));
    }
    let t: Vec<char> = t.to_lowercase().chars().collect();
    let (mut i, mut j) = (0, 0);
    let mut vuelta: Option<(usize, usize)> = None;
    loop {
        let (c, paso) = match patron.get(j) {
            Some('~') if j + 1 < patron.len() => (Some(patron[j + 1]), 2),
            Some('*') => {
                vuelta = Some((i, j + 1));
                j += 1;
                continue;
            }
            Some('?') if i < t.len() => {
                (i, j) = (i + 1, j + 1);
                continue;
            }
            c => (c.copied(), 1),
        };
        if c.is_none() && i == t.len() {
            return true;
        }
        if i < t.len() && c == Some(t[i]) {
            (i, j) = (i + 1, j + paso);
            continue;
        }
        let Some((vi, vj)) = vuelta.filter(|v| v.0 < t.len()) else { return false };
        vuelta = Some((vi + 1, vj));
        (i, j) = (vi + 1, vj);
    }
}

fn refs<'a>(e: &'a Expr, v: &mut Vec<&'a Expr>) {
    match e {
        Expr::R(..) | Expr::Rango(..) => v.push(e),
        Expr::Neg(a) | Expr::Pct(a) => refs(a, v),
        Expr::Bin(_, a, b) => {
            refs(a, v);
            refs(b, v);
        }
        Expr::F(_, a) => a.iter().for_each(|x| refs(x, v)),
        Expr::V(_) => {}
    }
}

/// Celdas por columna, para saber rápido si hay alguna dentro de un rango.
#[derive(Default)]
struct Mapa(BTreeMap<u32, BTreeSet<u32>>);
impl Mapa {
    fn meter(&mut self, (f, c): (u32, u32)) {
        self.0.entry(c).or_default().insert(f);
    }
    fn quitar(&mut self, (f, c): (u32, u32)) {
        if let Some(s) = self.0.get_mut(&c) {
            s.remove(&f);
            if s.is_empty() {
                self.0.remove(&c);
            }
        }
    }
    fn alguna(&self, g: &Rango) -> Option<(u32, u32)> {
        self.0.range(g.c0..=g.c1).find_map(|(c, s)| s.range(g.f0..=g.f1).next().map(|f| (*f, *c)))
    }
}

/// Calcula las fórmulas sin resultado guardado que se sepan evaluar, cada una después de las que
/// necesita. Devuelve cuántas quedan sin hacer.
pub fn completar(l: &Libro, h: &mut Hoja, sin: &[(u32, u16)]) -> usize {
    const MAX_FORMULAS: usize = 200_000;
    /// Para toda la hoja: celdas leídas y texto nuevo.
    const MAX_TRABAJO: u64 = 100_000_000;
    const MAX_NUEVO: usize = 64 << 20;
    let total = sin.len();
    if total > MAX_FORMULAS {
        return total;
    }
    // `malas` son las que no se pueden calcular; lo que dependa de ellas, tampoco.
    let (mut pend, mut malas) = (Mapa::default(), Mapa::default());
    let (mut num_malas, mut escrito) = (0, 0);
    let mut exprs: BTreeMap<(u32, u32), Expr> = BTreeMap::new();
    for (f, c) in sin {
        let k = (*f, *c as u32);
        let t = if escrito > MAX_NUEVO { None } else { h.formula(k.0, k.1) };
        escrito += t.as_ref().map_or(0, |t| t.len());
        match t.and_then(|t| compilar(&t)) {
            Some(e) => {
                exprs.insert(k, e);
                pend.meter(k);
            }
            None => {
                malas.meter(k);
                num_malas += 1;
            }
        }
    }
    let mut trabajo = 0;
    let textos = h.textos.len();
    let orden: Vec<(u32, u32)> = exprs.keys().copied().collect();
    let mut en_pila: HashSet<(u32, u32)> = HashSet::new();
    for inicio in orden {
        let mut pila = vec![inicio];
        while let Some(&celda) = pila.last() {
            let Some(e) = exprs.get(&celda) else {
                pila.pop();
                continue;
            };
            en_pila.insert(celda);
            let x = Ctx { libro: l, hoja: h, celda, base: celda, cuenta: Default::default() };
            let mut v = vec![];
            refs(e, &mut v);
            let v: Vec<Rango> = v.into_iter().filter_map(|r| x.rango(r)).collect();
            trabajo += v.len() as u64;
            let agotado = trabajo > MAX_TRABAJO || x.hoja.textos.len() - textos > MAX_NUEVO;
            let mut mala = agotado || v.iter().any(|g| malas.alguna(g).is_some());
            if !mala {
                if let Some(k) = v.iter().find_map(|g| pend.alguna(g)) {
                    if !en_pila.contains(&k) {
                        pila.push(k);
                        continue;
                    }
                    // Referencia circular.
                    mala = true;
                }
            }
            // Las referencias de fórmulas normales ya son absolutas: no se desplazan.
            let res = if mala { None } else { x.calcular(e) };
            trabajo += x.cuenta.celdas.get();
            let error = x.cuenta.error.get();
            pila.pop();
            en_pila.remove(&celda);
            exprs.remove(&celda);
            pend.quitar(celda);
            match res {
                Some(v) => guardar(h, celda, v, error),
                None => {
                    malas.meter(celda);
                    num_malas += 1;
                }
            }
        }
    }
    num_malas
}

fn guardar(h: &mut Hoja, (f, c): (u32, u32), v: Valor, error: u64) {
    let (tipo, dato) = match v {
        Valor::Num(n) => (Tipo::Num, n.to_bits()),
        Valor::Vacio => (Tipo::Num, 0f64.to_bits()),
        Valor::Log(b) => (Tipo::Logico, b as u64),
        Valor::Error => (Tipo::Error, if error == 0 { VALOR } else { error }),
        Valor::Txt(t) => {
            let a = h.textos.len();
            h.textos.push_str(&t);
            (Tipo::Propio, (a as u64) << 24 | (t.len() as u64).min(0xFF_FFFF))
        }
    };
    if let Ok(i) = h.filas.binary_search_by_key(&f, |x| x.num) {
        let fin = h.filas.get(i + 1).map_or(h.celdas.len(), |x| x.ini as usize);
        let ini = h.filas[i].ini as usize;
        if let Ok(k) = h.celdas[ini..fin].binary_search_by_key(&c, |x| x.col as u32) {
            let x = &mut h.celdas[ini + k];
            (x.tipo, x.dato) = (tipo, dato);
        }
    }
}

pub fn hoy(f1904: bool) -> f64 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (s / 86400) as f64 + if f1904 { 24107. } else { 25569. }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{Celda, Fila};

    /// Hoja con una columna A de valores y lo que se calcule en la B.
    fn hoja(v: &[Valor]) -> Hoja {
        let mut h = Hoja::default();
        for (i, x) in v.iter().enumerate() {
            h.filas.push(Fila { num: i as u32, ini: h.celdas.len() as u32, estilo: None });
            h.celdas.push(Celda { col: 0, estilo: 0, tipo: Tipo::Vacia, dato: 0, formula: false });
            if *x != Valor::Vacio {
                guardar(&mut h, (i as u32, 0), x.clone(), DIV0);
            }
        }
        h
    }
    fn calc(h: &Hoja, f: &str) -> Option<Valor> {
        let l = Libro::default();
        Ctx { libro: &l, hoja: h, celda: (9, 9), base: (9, 9), cuenta: Default::default() }.calcular(&compilar(f)?)
    }
    #[test]
    fn errores_y_textos() {
        use Valor::*;
        let h = hoja(&[Num(1.), Error, Txt("pan de molde".into()), Txt("Pan".into()), Vacio, Txt("5".into()), Txt("1,5".into())]);
        let c = |f: &str| calc(&h, f);
        let n = |x: f64| Some(Num(x));
        assert_eq!(c("SUM(A1,A2)"), Some(Error));
        assert_eq!(c("IFERROR(SUM(A1:A2),7)"), n(7.));
        assert_eq!(c("SUM(A1,\"3\",TRUE)"), n(5.));
        assert_eq!(c("SUM(A1,A6)"), n(1.));
        assert_eq!(c("SUM(A1:A3*2)"), None);
        assert_eq!(c("IF(A1:A3>0,1,2)"), None);
        assert_eq!(c("A7+1"), None);
        assert_eq!((c("0.1+0.2=0.3"), c("1=1.0000001")), (Some(Log(true)), Some(Log(false))));
        assert_eq!(c("\"nan\"+1"), Some(Error));
        assert_eq!(c("COUNTIF(A1:A7,\"*pan*\")"), n(2.));
        assert_eq!(c("COUNTIF(A1:A7,\"p?n\")"), n(1.));
        assert_eq!(c("COUNTIF(A1:A7,\"<>pan\")"), n(6.));
        assert_eq!(c("COUNTIF(A1:A7,5)"), n(1.));
        assert_eq!(c("FIND(\" \",A3,5)"), n(7.));
        assert_eq!(c("FIND(\"z\",A3)"), Some(Error));
        assert_eq!(c("LEFT(A3,-1)"), Some(Error));
        assert_eq!(c("COUNT(A1:A7)"), n(1.));
        assert_eq!(c("COUNTA(A1:A7)"), n(6.));
        assert_eq!(c("AND(A1,A3:A4)"), Some(Log(true)));
        assert_eq!((c("WEEKDAY(45000,11)"), c("WEEKDAY(45000,2)"), c("WEEKDAY(45000)"), c("WEEKDAY(45000,17)")), (n(3.), n(3.), n(4.), n(4.)));
        assert_eq!((c("ROUND(1.005,2)"), c("ROUND(-2.5,0)"), c("ROUND(1250,-2)")), (n(1.01), n(-3.), n(1300.)));
        assert_eq!((c("ABS()"), c("MOD(1,2,3)"), c("YEAR(-1)")), (None, None, Some(Error)));
    }
    #[test]
    fn rango_largo() {
        let h = hoja(&vec![Valor::Num(1.); 150_000]);
        assert_eq!(calc(&h, "SUM(A1:A150000)"), Some(Valor::Num(150_000.)));
    }
    #[test]
    fn hostiles() {
        let h = hoja(&[Valor::Num(1.)]);
        assert!(compilar(&format!("1{}", "+1".repeat(2_000_000))).is_none());
        assert!(compilar(&format!("1{}", "+1".repeat(3000))).is_none());
        assert_eq!(calc(&h, &format!("1{}", "+1".repeat(900))), Some(Valor::Num(901.)));
        let f = format!("{}1{}", "ABS(".repeat(50), ")".repeat(50));
        assert_eq!(calc(&h, &f), Some(Valor::Num(1.)));
        let t = Instante::now();
        assert_eq!(calc(&h, &format!("{}1{}", "ISERROR(".repeat(50), ")".repeat(50))), Some(Valor::Log(false)));
        assert!(t.elapsed().as_secs() < 2);
    }
    use std::time::Instant as Instante;

    fn con_formulas(n: u32, f: impl Fn(u32) -> String) -> (Hoja, Vec<(u32, u16)>) {
        let mut h = hoja(&vec![Valor::Num(1.); n as usize]);
        h.celdas = (0..n).flat_map(|_| [Celda { col: 0, estilo: 0, tipo: Tipo::Num, dato: 1f64.to_bits(), formula: false }, Celda { col: 1, estilo: 0, tipo: Tipo::Vacia, dato: 0, formula: false }]).collect();
        h.filas.iter_mut().enumerate().for_each(|(i, x)| x.ini = i as u32 * 2);
        h.formulas = (0..n).map(|i| (i, 1, crate::Formula::Propia(f(i).into()))).collect();
        (h, (0..n).map(|i| (i, 1)).collect())
    }
    #[test]
    fn cadenas_ciclos_y_texto_que_crece() {
        let l = Libro::default();
        let t = Instante::now();
        let (mut h, sin) = con_formulas(30_000, |i| if i == 0 { "A1".into() } else { format!("B{}+A{}", i, i + 1) });
        assert_eq!(completar(&l, &mut h, &sin), 0);
        assert_eq!(valor_celda(&l, &h, 29_999, 1), Valor::Num(30_000.));
        // Al revés: cada una necesita la siguiente.
        let (mut h, sin) = con_formulas(30_000, |i| if i == 29_999 { "1".into() } else { format!("B{}+1", i + 2) });
        assert_eq!(completar(&l, &mut h, &sin), 0);
        assert_eq!(valor_celda(&l, &h, 0, 1), Valor::Num(30_000.));
        assert!(t.elapsed().as_secs() < 5);
        let (mut h, sin) = con_formulas(4, |i| ["B2", "B1", "A1", "B1+1"][i as usize].into());
        assert_eq!(completar(&l, &mut h, &sin), 3);
        let (mut h, sin) = con_formulas(40, |i| if i == 0 { "\"ab\"".into() } else { format!("B{i}&B{i}") });
        completar(&l, &mut h, &sin);
        assert!(h.textos.len() < 100_000);
        assert_eq!(valor_celda(&l, &h, 39, 1), Valor::Error);
    }
}
