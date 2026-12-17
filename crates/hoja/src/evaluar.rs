//! Evaluador mínimo para las reglas de formato condicional con fórmula.
use crate::funciones::{fichas, ref_a1, Ficha};
use crate::{Hoja, Libro, Rango, Tipo, MAX_COLS, MAX_FILAS};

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
            Ficha::Error(_) => Expr::V(Valor::Error),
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

/// `None` si usa algo que no se sabe evaluar.
pub fn compilar(f: &str) -> Option<Expr> {
    let v = fichas(f.trim_start_matches('='))
        .into_iter()
        .filter(|x| !matches!(x, Ficha::Op(o) if o.trim().is_empty()))
        .collect();
    let mut a = Analizador { v, i: 0, prof: 0 };
    let e = a.nivel(0)?;
    (a.i == a.v.len()).then_some(e)
}

/// Contexto: celda evaluada y celda para la que se escribió la fórmula.
pub struct Ctx<'a> {
    pub libro: &'a Libro,
    pub hoja: &'a Hoja,
    pub celda: (u32, u32),
    pub base: (u32, u32),
}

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

impl Valor {
    pub fn num(&self) -> Option<f64> {
        match self {
            Valor::Num(n) => Some(*n),
            Valor::Log(b) => Some(*b as u8 as f64),
            Valor::Vacio => Some(0.),
            Valor::Txt(t) => t.trim().parse().ok(),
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
        _ if orden(a) == orden(b) => a.num()?.partial_cmp(&b.num()?),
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
    fn valores(&self, a: &[Expr]) -> Vec<Valor> {
        a.iter()
            .flat_map(|e| match self.rango(e) {
                Some(r) => self
                    .hoja
                    .en_rango(r)
                    .take(100_000)
                    .map(|(f, c)| valor_celda(self.libro, self.hoja, f, c.col as u32))
                    .collect(),
                None => vec![self.eval(e)],
            })
            .collect()
    }
    pub fn eval(&self, e: &Expr) -> Valor {
        use Valor::*;
        match e {
            Expr::V(v) => v.clone(),
            Expr::R(c, cf, f, ff) => match self.ubicar(&(*c, *cf, *f, *ff)) {
                Some((f, c)) => valor_celda(self.libro, self.hoja, f, c),
                None => Error,
            },
            Expr::Rango(..) => Error,
            Expr::Neg(a) => self.eval(a).num().map_or(Error, |x| Num(-x)),
            Expr::Pct(a) => self.eval(a).num().map_or(Error, |x| Num(x / 100.)),
            Expr::Bin(o, a, b) => {
                let (a, b) = (self.eval(a), self.eval(b));
                if o == "&" {
                    return if a == Error || b == Error { Error } else { Txt(a.txt() + &b.txt()) };
                }
                if matches!(o.as_str(), "+" | "-" | "*" | "/" | "^") {
                    let (Some(x), Some(y)) = (a.num(), b.num()) else { return Error };
                    let r = match o.as_str() {
                        "+" => x + y,
                        "-" => x - y,
                        "*" => x * y,
                        "/" => x / y,
                        _ => x.powf(y),
                    };
                    return if r.is_finite() { Num(r) } else { Error };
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
        let v = |i: usize| a.get(i).map_or(Vacio, |e| self.eval(e));
        let num = |i: usize| v(i).num();
        let nums = || -> Vec<f64> {
            self.valores(a).iter().filter_map(|x| if let Num(n) = x { Some(*n) } else { None }).collect()
        };
        let o = |x: Option<f64>| x.filter(|x| x.is_finite()).map_or(Error, Num);
        match n {
            "TRUE" => Log(true),
            "FALSE" => Log(false),
            "AND" => {
                let x = self.valores(a);
                if x.contains(&Error) { Error } else { Log(x.iter().all(|y| y.verdad() || *y == Vacio)) }
            }
            "OR" => {
                let x = self.valores(a);
                if x.contains(&Error) { Error } else { Log(x.iter().any(|y| y.verdad())) }
            }
            "NOT" => match v(0) {
                Error => Error,
                x => Log(!x.verdad()),
            },
            "IF" => match v(0) {
                Error => Error,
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
                _ => Error,
            },
            "ISBLANK" => Log(v(0) == Vacio),
            "ISNUMBER" => Log(matches!(v(0), Num(_))),
            "ISTEXT" => Log(matches!(v(0), Txt(_))),
            "ISERROR" => Log(v(0) == Error),
            "ISEVEN" => num(0).map_or(Error, |x| Log(x.trunc() % 2. == 0.)),
            "ISODD" => num(0).map_or(Error, |x| Log(x.trunc() % 2. != 0.)),
            "LEN" => Num(v(0).txt().chars().count() as f64),
            "UPPER" => Txt(v(0).txt().to_uppercase()),
            "LOWER" => Txt(v(0).txt().to_lowercase()),
            "TRIM" => Txt(v(0).txt().split_whitespace().collect::<Vec<_>>().join(" ")),
            "EXACT" => Log(v(0).txt() == v(1).txt()),
            "LEFT" | "RIGHT" => {
                let t: Vec<char> = v(0).txt().chars().collect();
                let k = if a.len() > 1 { num(1).unwrap_or(0.).max(0.) as usize } else { 1 }.min(t.len());
                Txt(if n == "LEFT" { t[..k].iter().collect() } else { t[t.len() - k..].iter().collect() })
            }
            "SEARCH" | "FIND" => {
                let (mut x, mut y) = (v(0).txt(), v(1).txt());
                if n == "SEARCH" {
                    x = x.to_lowercase();
                    y = y.to_lowercase();
                }
                y.find(&x).map_or(Error, |i| Num(y[..i].chars().count() as f64 + 1.))
            }
            "ABS" => o(num(0).map(f64::abs)),
            "INT" => o(num(0).map(f64::floor)),
            "ROUND" => {
                let k = 10f64.powf(num(1).unwrap_or(0.).clamp(-15., 15.));
                o(num(0).map(|x| (x * k).round() / k))
            }
            "SUM" => Num(nums().iter().sum()),
            "COUNT" => Num(nums().len() as f64),
            "COUNTA" => Num(self.valores(a).iter().filter(|x| **x != Vacio).count() as f64),
            "MAX" => Num(nums().into_iter().reduce(f64::max).unwrap_or(0.)),
            "MIN" => Num(nums().into_iter().reduce(f64::min).unwrap_or(0.)),
            "AVERAGE" => {
                let x = nums();
                o(Some(x.iter().sum::<f64>() / x.len() as f64))
            }
            "COUNTIF" => {
                let crit = v(1);
                let (op, val) = match &crit {
                    Txt(t) => {
                        let op = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|o| t.starts_with(o));
                        let r = &t[op.map_or(0, |o| o.len())..];
                        (op.unwrap_or("="), r.trim().parse().map_or(Txt(r.into()), Num))
                    }
                    x => ("=", x.clone()),
                };
                let todos = self.valores(&a[..a.len().min(1)]);
                let cuenta = todos.iter().filter(|x| {
                    use std::cmp::Ordering::*;
                    if **x == Vacio || std::mem::discriminant(*x) != std::mem::discriminant(&val) {
                        return op == "<>" && **x != val;
                    }
                    match comparar(x, &val) {
                        None => false,
                        Some(c) => match op {
                            "=" => c == Equal,
                            "<>" => c != Equal,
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
            "PRODUCT" => Num(nums().iter().product()),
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
                let tipo = if n == "ISOWEEKNUM" { 21 } else { num(1).filter(|_| a.len() > 1).unwrap_or(1.) as i64 };
                let d = x.clamp(0., 3e6) as i64;
                let fe = |d: i64| ooxml::formato::fecha(d, self.libro.f1904);
                // Días transcurridos del año de esa fecha.
                let del_anio = |d: i64| (1..=366).find(|k| fe(d - k).0 != fe(d).0).unwrap_or(1) - 1;
                match tipo {
                    21 => {
                        let jueves = d - (fe(d).3 as i64 + 6) % 7 + 3;
                        Num((del_anio(jueves) / 7 + 1) as f64)
                    }
                    1 | 2 | 11 | 17 => {
                        let ini = if tipo == 2 || tipo == 11 { 1 } else { 0 };
                        let k = del_anio(d);
                        let s = (fe(d - k).3 as i64 - ini).rem_euclid(7);
                        Num(((k + s) / 7 + 1) as f64)
                    }
                    _ => Error,
                }
            }
            "WEEKDAY" => {
                let Some(x) = num(0) else { return Error };
                let s = ooxml::formato::fecha(x.clamp(0., 3e6) as i64, self.libro.f1904).3 as f64;
                Num(match num(1).unwrap_or(1.) as i64 {
                    2 if a.len() > 1 => (s + 6.) % 7. + 1.,
                    3 => (s + 6.) % 7.,
                    _ => s + 1.,
                })
            }
            _ => Error,
        }
    }
}

fn refs(e: &Expr, v: &mut Vec<Expr>) {
    match e {
        Expr::R(..) | Expr::Rango(..) => v.push(e.clone()),
        Expr::Neg(a) | Expr::Pct(a) => refs(a, v),
        Expr::Bin(_, a, b) => {
            refs(a, v);
            refs(b, v);
        }
        Expr::F(_, a) => a.iter().for_each(|x| refs(x, v)),
        Expr::V(_) => {}
    }
}

/// Calcula las fórmulas sin resultado guardado que se sepan evaluar. Devuelve cuántas quedan sin hacer.
pub fn completar(l: &Libro, h: &mut Hoja, sin: &[(u32, u16)]) -> usize {
    let mut pend: std::collections::BTreeMap<(u32, u32), Option<Expr>> = sin
        .iter()
        .map(|(f, c)| ((*f, *c as u32), h.formula(*f, *c as u32).and_then(|t| compilar(&t))))
        .collect();
    if pend.len() > 20_000 {
        return pend.len();
    }
    loop {
        let mut hechas = vec![];
        for (celda, e) in &pend {
            let Some(e) = e else { continue };
            let x = Ctx { libro: l, hoja: h, celda: *celda, base: *celda };
            let mut v = vec![];
            refs(e, &mut v);
            let lista = v.iter().all(|r| match x.rango(r) {
                Some(g) => !pend.range((g.f0, 0)..=(g.f1, u32::MAX)).any(|(k, _)| g.contiene(k.0, k.1)),
                None => true,
            });
            // Las referencias de fórmulas normales ya son absolutas: no se desplazan.
            if lista {
                hechas.push((*celda, x.eval(e)));
            }
        }
        if hechas.is_empty() {
            return pend.len();
        }
        for ((f, c), v) in hechas {
            pend.remove(&(f, c));
            let (tipo, dato) = match v {
                Valor::Num(n) => (Tipo::Num, n.to_bits()),
                Valor::Vacio => (Tipo::Num, 0f64.to_bits()),
                Valor::Log(b) => (Tipo::Logico, b as u64),
                Valor::Error => (Tipo::Error, 2),
                Valor::Txt(t) => {
                    let a = h.textos.len();
                    h.textos.push_str(&t);
                    (Tipo::Propio, (a as u64) << 24 | (t.len() as u64).min(0xFF_FFFF))
                }
            };
            if let Ok(i) = h.filas.binary_search_by_key(&f, |x| x.num) {
                let fin = h.filas.get(i + 1).map_or(h.celdas.len(), |x| x.ini as usize);
                let ini = h.filas[i].ini as usize;
                if let Some(x) = h.celdas[ini..fin].iter_mut().find(|x| x.col as u32 == c) {
                    (x.tipo, x.dato) = (tipo, dato);
                }
            }
        }
    }
}

pub fn hoy(f1904: bool) -> f64 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    (s / 86400) as f64 + if f1904 { 24107. } else { 25569. }
}
