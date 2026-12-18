//! Cálculo de fórmulas. Ante la duda no da resultado: nunca uno inventado.
pub use crate::analizar::compilar;
use crate::analizar::{caja, da_ref, Esq, Expr, Refe};
use crate::entrada;
use crate::{Hoja, Libro, Rango, Tipo, MAX_COLS, MAX_FILAS};
use ooxml::formato::{fecha, serie};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;

/// Lo más largo que admite Excel en una celda.
const MAX_TEXTO: usize = 32_767;
/// Posiciones en la lista de errores de `lib.rs`.
pub const DIV0: u8 = 1;
pub const VALOR: u8 = 2;
pub const REF: u8 = 3;
pub const NOMBRE: u8 = 4;
pub const NUM: u8 = 5;
pub const ND: u8 = 6;

#[path = "evaluar_mas.rs"]
mod mas;
#[path = "evaluar_cache.rs"]
mod cache;
pub use cache::Cache;
pub use mas::{CALC, SPILL};

#[derive(Clone, Debug, PartialEq)]
pub enum Valor {
    Num(f64),
    Txt(String),
    Log(bool),
    Vacio,
    Error(u8),
}
use Valor::*;

/// Contexto: celda evaluada y celda para la que se escribió la fórmula.
pub struct Ctx<'a> {
    pub libro: &'a Libro,
    pub hoja: &'a Hoja,
    pub celda: (u32, u32),
    pub base: (u32, u32),
    pub cuenta: Cuenta,
    pub(crate) pendientes: Option<&'a crate::recalculo::Mapas>,
    /// Nombres de LET en vigor.
    vars: RefCell<Vec<(String, mas::Ligado<'a>)>>,
    /// Fórmula matricial: los rangos dentro de operaciones se calculan elemento a elemento.
    pub(crate) matricial: bool,
    /// Índices de las tablas en que se busca, durante un recálculo.
    pub(crate) cache: Option<&'a Cache>,
}
/// Lo gastado en un cálculo.
#[derive(Default)]
pub struct Cuenta {
    pub(crate) celdas: Cell<u64>,
    /// El resultado no es de fiar: hay que enseñar la fórmula.
    dudoso: Cell<bool>,
    prof: Cell<u32>,
    /// Celda sin calcular todavía que hacía falta.
    pub(crate) falta: Cell<Option<(usize, u32, u32)>>,
}
const MAX_CELDAS: u64 = 5_000_000;

pub fn valor_celda(l: &Libro, h: &Hoja, f: u32, c: u32) -> Valor {
    h.celda(f, c).map_or(Vacio, |x| valor(l, h, x))
}
fn valor(l: &Libro, h: &Hoja, x: &crate::Celda) -> Valor {
    match x.tipo {
        Tipo::Vacia => Vacio,
        Tipo::Num => Num(f64::from_bits(x.dato)),
        Tipo::Logico => Log(x.dato != 0),
        Tipo::Error => Error(x.dato.min(99) as u8),
        _ => Txt(l.crudo(h, x).into()),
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
            Num(n) => Some(*n),
            Log(b) => Some(*b as u8 as f64),
            Vacio => Some(0.),
            Txt(t) => numero(t),
            Error(_) => None,
        }
    }
    pub(crate) fn txt(&self) -> String {
        match self {
            Num(n) => ooxml::formato::general(*n, 15),
            Txt(t) => t.clone(),
            Log(b) => if *b { "VERDADERO" } else { "FALSO" }.into(),
            _ => String::new(),
        }
    }
    pub fn verdad(&self) -> bool {
        match self {
            Log(b) => *b,
            Num(n) => *n != 0.,
            _ => false,
        }
    }
    pub fn es_error(&self) -> bool {
        matches!(self, Error(_))
    }
}

/// Orden del diccionario: las tildes no cuentan y la eñe va tras la ene.
fn alfabetico(s: &str) -> impl Iterator<Item = (char, bool)> + '_ {
    s.chars().map(|c| match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' => ('a', false),
        'é' | 'è' | 'ë' | 'ê' => ('e', false),
        'í' | 'ì' | 'ï' | 'î' => ('i', false),
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => ('o', false),
        'ú' | 'ù' | 'ü' | 'û' => ('u', false),
        'ç' => ('c', false),
        'ñ' => ('n', true),
        c => (c, false),
    })
}
pub fn comparar(a: &Valor, b: &Valor) -> Option<Ordering> {
    let orden = |v: &Valor| match v {
        Num(_) | Vacio => 0,
        Txt(_) => 1,
        Log(_) => 2,
        Error(_) => 3,
    };
    match (a, b) {
        (Error(_), _) | (_, Error(_)) => None,
        (Vacio, Txt(t)) => Some("".cmp(t.as_str())),
        (Txt(t), Vacio) => Some(t.as_str().cmp("")),
        (Vacio, Log(y)) => Some(false.cmp(y)),
        (Log(x), Vacio) => Some(x.cmp(&false)),
        (Txt(x), Txt(y)) => {
            let (x, y) = (x.to_lowercase(), y.to_lowercase());
            Some(if x.is_ascii() && y.is_ascii() { x.cmp(&y) } else { alfabetico(&x).cmp(alfabetico(&y)).then_with(|| x.cmp(&y)) })
        }
        (Log(x), Log(y)) => Some(x.cmp(y)),
        _ if orden(a) == orden(b) => {
            // Excel compara con 15 cifras: 0,1+0,2 es igual a 0,3.
            let (x, y) = (a.num()?, b.num()?);
            if (x - y).abs() <= 4. * f64::EPSILON * x.abs().max(y.abs()) {
                return Some(Ordering::Equal);
            }
            x.partial_cmp(&y)
        }
        _ => Some(orden(a).cmp(&orden(b))),
    }
}

type R = Result<Valor, u8>;
#[derive(Clone)]
struct Mat {
    f: usize,
    c: usize,
    v: Vec<Valor>,
}
impl Mat {
    /// Con repetición de las filas o columnas únicas.
    fn en(&self, f: usize, c: usize) -> Valor {
        let (f, c) = (if self.f == 1 { 0 } else { f }, if self.c == 1 { 0 } else { c });
        if f >= self.f || c >= self.c { Error(ND) } else { self.v[f * self.c + c].clone() }
    }
}

/// Redondeo de Excel: 1,005 se guarda como 1,00499… y cuenta como 1,005.
fn red(x: f64) -> f64 {
    (x * (1. + 4. * f64::EPSILON)).round()
}
fn redondear(x: f64, d: f64, modo: i8) -> f64 {
    let k = 10f64.powi(d.trunc().abs().min(300.) as i32);
    let g = |x: f64| match modo {
        0 => red(x),
        1 => (x * (1. - 4. * f64::EPSILON)).abs().ceil() * x.signum(),
        _ => (x * (1. + 4. * f64::EPSILON)).trunc(),
    };
    let r = if d < 0. { g(x / k) * k } else { g(x * k) / k };
    if r.is_finite() { r } else { x }
}

/// Condición de CONTAR.SI y compañía.
struct Criterio {
    op: &'static str,
    val: Valor,
    patron: Vec<char>,
}
impl Criterio {
    fn cumple(&self, x: &Valor) -> bool {
        let igual = || match (&self.val, x) {
            // Sin valor: «=» busca vacías y «<>» las que tienen algo.
            (Vacio, x) => *x == Vacio || self.op == "" && *x == Txt(String::new()),
            (Txt(_), Txt(t)) => encaja(&t.to_lowercase().chars().collect::<Vec<_>>(), &self.patron),
            // Un texto con forma de número también cuenta como ese número.
            (Num(n), Txt(t)) => entrada::numero(t, 0., false).is_some_and(|y| y.0 == *n),
            (v, x) => std::mem::discriminant(v) == std::mem::discriminant(x) && (v == x || comparar(v, x) == Some(Ordering::Equal)),
        };
        match self.op {
            "" | "=" => igual(),
            "<>" => !igual(),
            op => {
                if std::mem::discriminant(x) != std::mem::discriminant(&self.val) {
                    return false;
                }
                comparar(x, &self.val).is_some_and(|c| match op {
                    "<" => c == Ordering::Less,
                    ">" => c == Ordering::Greater,
                    "<=" => c != Ordering::Greater,
                    _ => c != Ordering::Less,
                })
            }
        }
    }
}

/// Comodines `*`, `?` y `~`, con los dos textos en minúsculas.
pub(crate) fn encaja(t: &[char], patron: &[char]) -> bool {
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

impl<'a> Ctx<'a> {
    pub fn nuevo(libro: &'a Libro, hoja: &'a Hoja, celda: (u32, u32), base: (u32, u32)) -> Ctx<'a> {
        Ctx { libro, hoja, celda, base, cuenta: Default::default(), pendientes: None, vars: Default::default(), matricial: false, cache: None }
    }
    fn ubicar(&self, r: &Esq) -> Option<(u32, u32)> {
        let m = |x: u32, fijo: bool, a: u32, b: u32, max: u32| {
            let y = if fijo { x as i64 } else { x as i64 + a as i64 - b as i64 };
            (0..max as i64).contains(&y).then_some(y as u32)
        };
        Some((m(r.2, r.3, self.celda.0, self.base.0, MAX_FILAS)?, m(r.0, r.1, self.celda.1, self.base.1, MAX_COLS)?))
    }
    fn refe(&self, r: &Refe) -> Result<(&'a Hoja, Rango), u8> {
        let h = match &r.hoja {
            None => self.hoja,
            Some(n) if n.eq_ignore_ascii_case(&self.hoja.nombre) => self.hoja,
            Some(n) => {
                let h = self.libro.indice_hoja(n).ok_or(REF)?;
                let h = &*self.libro.hojas[h];
                if !h.cargada {
                    self.dudar();
                }
                h
            }
        };
        let (a, b) = (self.ubicar(&r.a).ok_or(REF)?, self.ubicar(&r.b).ok_or(REF)?);
        Ok((h, caja(&(a.1, true, a.0, true), &(b.1, true, b.0, true))))
    }
    fn dudar(&self) {
        self.cuenta.dudoso.set(true);
    }
    /// Celdas a las que se refiere la expresión, si es una referencia.
    fn rango(&self, e: &Expr) -> Option<Result<(&'a Hoja, Rango), u8>> {
        match e {
            Expr::R(r) => Some(self.refe(r)),
            Expr::Nombre(n) => {
                if let Some(v) = self.variable(n) {
                    return match v {
                        mas::Ligado::Rango(h, r) => Some(Ok((h, r))),
                        _ => None,
                    };
                }
                let i = self.libro.hojas.iter().position(|h| h.nombre == self.hoja.nombre).unwrap_or(0);
                if let Some((h, r)) = self.libro.ref_tabla(n, i, self.celda) {
                    return Some(Ok((if h == i { self.hoja } else { &self.libro.hojas[h] }, r)));
                }
                let d = self.libro.nombre(n, i)?;
                let e = crate::analizar::analizar(&d.formula)?;
                (matches!(e, Expr::R(_)) || da_ref(&e)).then(|| self.abs().rango_de(&e)).flatten()
            }
            Expr::F(n, a) if da_ref(e) => {
                let r = self.prof(|| self.f_ref(n, a)).unwrap_or(Some(Err(VALOR)));
                // Adónde lleva DESREF solo se sabe ahora: puede estar sin calcular.
                if let (Some(Ok((h, g))), Some(p)) = (&r, self.pendientes) {
                    let i = self.libro.hojas.iter().position(|x| std::ptr::eq(&**x, *h)).unwrap_or(0);
                    if let Some((f, c)) = p.alguna(i, g) {
                        self.cuenta.falta.set(Some((i, f, c)));
                        self.dudar();
                    }
                }
                r
            }
            _ => None,
        }
    }
    /// Para nombres definidos: sus referencias no se desplazan.
    fn abs(&self) -> Ctx<'a> {
        let mut c = Ctx::nuevo(self.libro, self.hoja, self.celda, self.celda);
        c.pendientes = self.pendientes;
        c.cuenta.prof.set(self.cuenta.prof.get() + 1);
        c
    }
    fn rango_de(&self, e: &Expr) -> Option<Result<(&'a Hoja, Rango), u8>> {
        if self.cuenta.prof.get() > 16 {
            return None;
        }
        self.rango(e)
    }
    /// Evita la recursión sin fin de nombres que se llaman entre sí.
    fn prof<T>(&self, f: impl FnOnce() -> T) -> Option<T> {
        let p = self.cuenta.prof.get();
        if p > 200 {
            self.dudar();
            return None;
        }
        self.cuenta.prof.set(p + 1);
        let r = f();
        self.cuenta.prof.set(p);
        Some(r)
    }
    fn f_ref(&self, n: &str, a: &[Expr]) -> Option<Result<(&'a Hoja, Rango), u8>> {
        let num = |i: usize, d: f64| match a.get(i) {
            None => Ok(d),
            Some(e) => self.numero(&self.eval(e)).map(f64::trunc),
        };
        macro_rules! ok {
            ($e:expr) => {
                match $e {
                    Ok(x) => x,
                    Err(e) => return Some(Err(e)),
                }
            };
        }
        if n == "INDIRECT" {
            if a.len() > 1 && !self.eval(&a[1]).verdad() {
                return None;
            }
            let t = self.eval(&a[0]);
            if let Error(e) = t {
                return Some(Err(e));
            }
            return match crate::analizar::analizar(&t.txt()) {
                Some(e @ (Expr::R(_) | Expr::Nombre(_))) => Some(self.abs().rango_de(&e).unwrap_or(Err(REF))),
                _ => Some(Err(REF)),
            };
        }
        let (h, g) = ok!(self.rango(&a[0])?);
        let (filas, cols) = (g.f1 - g.f0 + 1, g.c1 - g.c0 + 1);
        if n == "INDEX" {
            let (mut f, mut c) = (ok!(num(1, 0.)), ok!(num(2, 0.)));
            if filas == 1 && a.len() == 2 {
                (f, c) = (0., f);
            }
            if a.len() > 3 && ok!(num(3, 1.)) != 1. || f < 0. || c < 0. || f > filas as f64 || c > cols as f64 {
                return Some(Err(REF));
            }
            let (f, c) = (f as u32, c as u32);
            let (f0, f1) = if f == 0 { (g.f0, g.f1) } else { (g.f0 + f - 1, g.f0 + f - 1) };
            let (c0, c1) = if c == 0 { (g.c0, g.c1) } else { (g.c0 + c - 1, g.c0 + c - 1) };
            return Some(Ok((h, Rango { f0, c0, f1, c1 })));
        }
        let vacio = |i: usize| matches!(a.get(i), None | Some(Expr::V(Vacio)));
        let (df, dc) = (ok!(num(1, 0.)), ok!(num(2, 0.)));
        let al = if vacio(3) { filas as f64 } else { ok!(num(3, 0.)) };
        let an = if vacio(4) { cols as f64 } else { ok!(num(4, 0.)) };
        if al == 0. || an == 0. {
            return Some(Err(REF));
        }
        let lado = |ini: u32, d: f64, t: f64, max: u32| {
            let p = ini as f64 + d;
            let (x, y) = if t > 0. { (p, p + t - 1.) } else { (p + t + 1., p) };
            (x >= 0. && y < max as f64).then_some((x as u32, y as u32))
        };
        let (Some(f), Some(c)) = (lado(g.f0, df, al, MAX_FILAS), lado(g.c0, dc, an, MAX_COLS)) else { return Some(Err(REF)) };
        Some(Ok((h, Rango { f0: f.0, c0: c.0, f1: f.1, c1: c.1 })))
    }
    /// Valores de los argumentos, y si están escritos en la propia fórmula.
    fn valores(&self, a: &[Expr]) -> Vec<(Valor, bool)> {
        let mut v = vec![];
        for e in a {
            match self.rango(e) {
                None => match e {
                    Expr::Matriz(m) => v.extend(m.iter().flatten().map(|x| (x.clone(), false))),
                    _ if self.da_matriz(e) => match self.matriz(e) {
                        Ok(m) => v.extend(m.v.into_iter().map(|x| (x, false))),
                        Err(x) => v.push((Error(x), true)),
                    },
                    _ => v.push((self.eval(e), true)),
                },
                Some(Err(x)) => v.push((Error(x), true)),
                Some(Ok((h, r))) => {
                    for (_, c) in h.en_rango(r) {
                        if !self.gastar(1) {
                            return v;
                        }
                        v.push((valor(self.libro, h, c), false));
                    }
                }
            }
        }
        v
    }
    fn gastar(&self, n: u64) -> bool {
        let c = &self.cuenta;
        c.celdas.set(c.celdas.get() + n);
        if c.celdas.get() > MAX_CELDAS {
            self.dudar();
        }
        !c.dudoso.get()
    }
    fn numero(&self, v: &Valor) -> Result<f64, u8> {
        match v {
            Error(e) => Err(*e),
            Txt(t) => self.de_texto(t).ok_or(VALOR),
            v => v.num().ok_or(VALOR),
        }
    }
    /// «1,5» o «3/4/2024» son números en español.
    fn de_texto(&self, t: &str) -> Option<f64> {
        if let Some((v, _)) = entrada::numero(t, hoy(self.libro.f1904), self.libro.f1904) {
            return Some(v);
        }
        // Con punto decimal depende del idioma de quien lo escribió.
        if numero(t).is_some() {
            self.dudar();
        }
        None
    }
    fn texto(&self, t: String) -> Valor {
        if t.len() > MAX_TEXTO && t.chars().count() > MAX_TEXTO {
            return Error(VALOR);
        }
        self.gastar(t.len() as u64 / 16);
        Txt(t)
    }
    /// Números de una lista de argumentos; el primer error manda.
    fn nums(&self, a: &[Expr]) -> Result<Vec<f64>, u8> {
        let mut r = vec![];
        for (x, directo) in self.valores(a) {
            match x {
                Error(e) => return Err(e),
                Num(n) => r.push(n),
                _ if directo => r.push(self.numero(&x)?),
                _ => {}
            }
        }
        Ok(r)
    }
    /// Resultado, o nada si no es de fiar.
    pub fn calcular(&self, e: &Expr) -> Option<Valor> {
        let v = if self.matricial && self.da_matriz(e) { self.matriz(e).map_or_else(Error, |m| m.en(0, 0)) } else { self.eval(e) };
        (!self.cuenta.dudoso.get()).then_some(v)
    }
    /// Valores de una fórmula matricial de `filas`×`cols` celdas, fila a fila: una fila o
    /// columna única se repite, como en Excel. Nada si no es de fiar o si el resultado
    /// tiene otro tamaño (una matriz dinámica que crece o mengua).
    pub fn calcular_matriz(&self, e: &Expr, filas: usize, cols: usize) -> Option<Vec<Valor>> {
        let m = if self.da_matriz(e) { self.matriz(e) } else { Ok(Mat { f: 1, c: 1, v: vec![self.eval(e)] }) };
        let m = m.unwrap_or_else(|x| Mat { f: 1, c: 1, v: vec![Error(x)] });
        if self.cuenta.dudoso.get() || (m.f != filas && m.f != 1) || (m.c != cols && m.c != 1) {
            return None;
        }
        Some((0..filas).flat_map(|f| (0..cols).map(move |c| (f, c))).map(|(f, c)| m.en(f, c)).collect())
    }
    pub fn eval(&self, e: &Expr) -> Valor {
        match e {
            Expr::V(v) => v.clone(),
            Expr::Neg(a) => self.numero(&self.eval(a)).map_or_else(Error, |x| Num(-x)),
            Expr::Pct(a) => self.numero(&self.eval(a)).map_or_else(Error, |x| Num(x / 100.)),
            Expr::Bin(o, a, b) => self.binaria(o, &self.eval(a), &self.eval(b)),
            Expr::Matriz(m) => m[0][0].clone(),
            Expr::F(n, a) if !da_ref(e) => self.prof(|| self.funcion(n, a)).unwrap_or(Error(VALOR)),
            Expr::F(n, a) if n == "INDEX" && !a.is_empty() && !self.es_referencia(&a[0]) => match self.prof(|| self.indice_matriz(a)) {
                Some(Ok(m)) if m.v.len() == 1 => m.v[0].clone(),
                Some(Err(x)) => Error(x),
                _ => {
                    self.dudar();
                    Error(SPILL)
                }
            },
            _ => match self.rango(e) {
                Some(Ok((h, r))) if r.f0 == r.f1 && r.c0 == r.c1 => valor_celda(self.libro, h, r.f0, r.c0),
                Some(Ok(_)) => {
                    self.dudar();
                    Error(VALOR)
                }
                Some(Err(e)) => Error(e),
                None => self.nombre(e),
            },
        }
    }
    /// Nombre definido que no es una referencia.
    fn nombre(&self, e: &Expr) -> Valor {
        let Expr::Nombre(n) = e else {
            self.dudar();
            return Error(VALOR);
        };
        match self.variable(n) {
            Some(mas::Ligado::Valor(v)) => return v,
            Some(mas::Ligado::Mat(m)) if m.v.len() == 1 => return m.v[0].clone(),
            Some(_) => {
                self.dudar();
                return Error(VALOR);
            }
            None => {}
        }
        let i = self.libro.hojas.iter().position(|h| h.nombre == self.hoja.nombre).unwrap_or(0);
        if n.contains('[') {
            self.dudar();
        }
        let Some(d) = self.libro.nombre(n, i) else { return Error(NOMBRE) };
        let x = self.abs();
        match compilar(&d.formula).filter(|_| x.cuenta.prof.get() < 16) {
            Some(e) => {
                let v = x.eval(&e);
                if x.cuenta.dudoso.get() {
                    self.dudar();
                }
                self.gastar(x.cuenta.celdas.get());
                v
            }
            None => {
                self.dudar();
                Error(VALOR)
            }
        }
    }
    fn binaria(&self, o: &str, a: &Valor, b: &Valor) -> Valor {
        if let (Error(e), _) | (_, Error(e)) = (a, b) {
            return Error(*e);
        }
        if o == "&" {
            return self.texto(a.txt() + &b.txt());
        }
        if matches!(o, "+" | "-" | "*" | "/" | "^") {
            let (x, y) = match (self.numero(a), self.numero(b)) {
                (Ok(x), Ok(y)) => (x, y),
                (Err(e), _) | (_, Err(e)) => return Error(e),
            };
            if o == "/" && y == 0. {
                return Error(DIV0);
            }
            let r = match o {
                "+" | "-" => {
                    let r = if o == "+" { x + y } else { x - y };
                    // Como Excel, un resto que es solo ruido de redondeo vale cero.
                    if r.abs() < x.abs().max(y.abs()) * 1e-15 { 0. } else { r }
                }
                "*" => x * y,
                "/" => x / y,
                _ if x == 0. && y == 0. => return Error(NUM),
                _ if x == 0. && y < 0. => return Error(DIV0),
                _ => x.powf(y),
            };
            return if r.is_finite() { Num(r) } else { Error(NUM) };
        }
        match comparar(a, b) {
            None => Error(VALOR),
            Some(c) => Log(match o {
                "=" => c == Ordering::Equal,
                "<>" => c != Ordering::Equal,
                "<" => c == Ordering::Less,
                ">" => c == Ordering::Greater,
                "<=" => c != Ordering::Greater,
                _ => c != Ordering::Less,
            }),
        }
    }
    /// Valor de una expresión con rangos, elemento a elemento.
    fn matriz(&self, e: &Expr) -> Result<Mat, u8> {
        const MAX: u64 = 2_000_000;
        if let Expr::Nombre(n) = e {
            match self.variable(n) {
                Some(mas::Ligado::Mat(m)) => return Ok(m),
                Some(mas::Ligado::Valor(v)) => return Ok(Mat { f: 1, c: 1, v: vec![v] }),
                _ => {}
            }
        }
        if let Some(r) = self.rango(e) {
            let (h, mut r) = r?;
            // Columnas enteras: basta hasta donde hay datos en algún sitio.
            if r.f1 - r.f0 == MAX_FILAS - 1 {
                r.f1 = self.libro.hojas.iter().map(|h| h.usadas.0).max().unwrap_or(1).max(self.hoja.usadas.0).max(1) - 1;
            }
            let (f, c) = ((r.f1 - r.f0 + 1) as usize, (r.c1 - r.c0 + 1) as usize);
            if (f * c) as u64 > MAX || !self.gastar((f * c) as u64) {
                self.dudar();
                return Err(VALOR);
            }
            let mut v = vec![Vacio; f * c];
            for (y, x) in h.en_rango(r) {
                v[(y - r.f0) as usize * c + (x.col as u32 - r.c0) as usize] = valor(self.libro, h, x);
            }
            return Ok(Mat { f, c, v });
        }
        let aplicar = |v: &[Mat], g: &dyn Fn(&[Valor]) -> Valor| {
            let (f, c) = (v.iter().map(|m| m.f).max().unwrap_or(1), v.iter().map(|m| m.c).max().unwrap_or(1));
            if (f * c) as u64 > MAX || !self.gastar((f * c) as u64) {
                self.dudar();
                return Err(VALOR);
            }
            let mut r = Vec::with_capacity(f * c);
            for y in 0..f {
                for x in 0..c {
                    r.push(g(&v.iter().map(|m| m.en(y, x)).collect::<Vec<_>>()));
                }
            }
            Ok(Mat { f, c, v: r })
        };
        let num = |v: &Valor, k: f64| self.numero(v).map_or_else(Error, |x| Num(x * k));
        self.prof(|| match e {
            Expr::Matriz(m) => Ok(Mat { f: m.len(), c: m[0].len(), v: m.iter().flatten().cloned().collect() }),
            Expr::Neg(a) => aplicar(&[self.matriz(a)?], &|v| num(&v[0], -1.)),
            Expr::Pct(a) => aplicar(&[self.matriz(a)?], &|v| num(&v[0], 0.01)),
            Expr::Bin(o, a, b) => aplicar(&[self.matriz(a)?, self.matriz(b)?], &|v| self.binaria(o, &v[0], &v[1])),
            Expr::F(n, a) if mas::matricial(n) || n == "LET" => self.mas_matriz(n, a),
            Expr::F(n, a) if n == "INDEX" && !a.is_empty() && !self.es_referencia(&a[0]) => self.indice_matriz(a),
            Expr::F(n, a) if crate::analizar::firma(n).is_some_and(|f| f.2 == 'e') && !a.is_empty() && !matches!(n.as_str(), "IF" | "IFS" | "SWITCH" | "CHOOSE") => {
                let m = a.iter().map(|e| self.matriz(e)).collect::<Result<Vec<_>, _>>()?;
                aplicar(&m, &|v| self.escalar(n, v))
            }
            Expr::F(n, a) if n == "IF" => {
                let m = a.iter().map(|e| self.matriz(e)).collect::<Result<Vec<_>, _>>()?;
                aplicar(&m, &|v| match &v[0] {
                    Error(e) => Error(*e),
                    x if x.verdad() => v[1].clone(),
                    _ => v.get(2).cloned().unwrap_or(Log(false)),
                })
            }
            e => Ok(Mat { f: 1, c: 1, v: vec![self.eval(e)] }),
        })
        .unwrap_or(Err(VALOR))
    }
    fn criterio(&self, v: &Valor) -> Result<Criterio, u8> {
        let (op, val) = match v {
            Error(e) => return Err(*e),
            Vacio => ("=", Num(0.)),
            Txt(t) => {
                let op = ["<=", ">=", "<>", "<", ">", "="].into_iter().find(|o| t.starts_with(o)).unwrap_or("");
                let r = &t[op.len()..];
                let val = match r.to_lowercase().as_str() {
                    "" => Vacio,
                    "true" | "verdadero" => Log(true),
                    "false" | "falso" => Log(false),
                    l => match crate::ERRORES.iter().position(|e| e.1.eq_ignore_ascii_case(l) || e.0.eq_ignore_ascii_case(l)) {
                        Some(i) => Error(i as u8),
                        None => self.de_texto(r).map_or(Txt(r.into()), Num),
                    },
                };
                (op, val)
            }
            v => ("=", v.clone()),
        };
        let patron: Vec<char> = if let Txt(t) = &val { t.to_lowercase().chars().collect() } else { vec![] };
        if !matches!(op, "" | "=" | "<>") && (patron.iter().any(|c| matches!(c, '*' | '?' | '~')) || val == Vacio) {
            self.dudar();
        }
        Ok(Criterio { op, val, patron })
    }
    /// Posiciones (fila, columna) dentro del primer rango que cumplen todos los criterios.
    fn cumplen(&self, pares: &[Expr]) -> Result<Vec<(u32, u32)>, u8> {
        let mut quedan: Option<Vec<(u32, u32)>> = None;
        let mut forma = None;
        for p in pares.chunks(2) {
            let [r, c] = p else { return Err(VALOR) };
            let (h, g) = self.rango(r).ok_or(VALOR)??;
            let c = self.criterio(&self.eval(c))?;
            let t = (g.f1 - g.f0, g.c1 - g.c0);
            if *forma.get_or_insert(t) != t {
                return Err(VALOR);
            }
            let vacias = c.cumple(&Vacio);
            quedan = Some(match quedan {
                // Solo se recorren las celdas con algo, salvo que el criterio acepte vacías.
                None if !vacias => {
                    let mut v = vec![];
                    for (f, x) in h.en_rango(g) {
                        if !self.gastar(1) {
                            return Err(VALOR);
                        }
                        if c.cumple(&valor(self.libro, h, x)) {
                            v.push((f - g.f0, x.col as u32 - g.c0));
                        }
                    }
                    v
                }
                q => {
                    let q = match q {
                        Some(q) => q,
                        None => {
                            // Más allá de lo usado en cualquier hoja no hay nada que sumar.
                            let tope = self.libro.hojas.iter().map(|h| h.usadas.0).max().unwrap_or(0).max(self.hoja.usadas.0);
                            let n = (t.0 + 1).min(if t.0 == MAX_FILAS - 1 { tope } else { u32::MAX });
                            if !self.gastar(n as u64 * (t.1 + 1) as u64) {
                                return Err(VALOR);
                            }
                            (0..n).flat_map(|f| (0..=t.1).map(move |c| (f, c))).collect()
                        }
                    };
                    self.gastar(q.len() as u64);
                    q.into_iter().filter(|(f, x)| c.cumple(&valor_celda(self.libro, h, g.f0 + f, g.c0 + x))).collect()
                }
            });
        }
        Ok(quedan.unwrap_or_default())
    }
    /// SUMAR.SI y familia: `n` es SUM, AVERAGE, MAX, MIN o COUNT.
    fn condicional(&self, n: &str, que: Option<&Expr>, pares: &[Expr]) -> R {
        if n == "COUNT" {
            // Contar vacías en una columna entera no necesita recorrerla.
            if let [r, c] = pares {
                let (h, g) = self.rango(r).ok_or(VALOR)??;
                let c = self.criterio(&self.eval(c))?;
                if let Some(x) = self.condicional_rapido("COUNT", None, r, &c) {
                    return x;
                }
                let (mut si, mut vistas) = (0u64, 0u64);
                for (_, x) in h.en_rango(g) {
                    if !self.gastar(1) {
                        return Err(VALOR);
                    }
                    vistas += 1;
                    si += c.cumple(&valor(self.libro, h, x)) as u64;
                }
                let total = (g.f1 - g.f0 + 1) as u64 * (g.c1 - g.c0 + 1) as u64;
                return Ok(Num((si + if c.cumple(&Vacio) { total - vistas } else { 0 }) as f64));
            }
            return Ok(Num(self.cumplen(pares)?.len() as f64));
        }
        if let [r, c] = pares {
            if let Some(x) = self.condicional_rapido(n, que, r, &self.criterio(&self.eval(c))?) {
                return x;
            }
        }
        let (h, g) = self.rango(que.unwrap_or(&pares[0])).ok_or(VALOR)??;
        let mut v = vec![];
        for (f, c) in self.cumplen(pares)? {
            match valor_celda(self.libro, h, g.f0.saturating_add(f), g.c0.saturating_add(c)) {
                Num(x) => v.push(x),
                Error(e) => return Err(e),
                _ => {}
            }
        }
        self.agregar(n, &v)
    }
    fn agregar(&self, n: &str, v: &[f64]) -> R {
        let k = v.len() as f64;
        let suma = || suma(v);
        let r = match n {
            "SUM" => suma(),
            "COUNT" => k,
            "MAX" => v.iter().copied().reduce(f64::max).unwrap_or(0.),
            "MIN" => v.iter().copied().reduce(f64::min).unwrap_or(0.),
            "PRODUCT" => if v.is_empty() { 0. } else { v.iter().product() },
            "SUMSQ" => v.iter().map(|x| x * x).sum(),
            "AVERAGE" if v.is_empty() => return Err(DIV0),
            "AVERAGE" => suma() / k,
            "MEDIAN" | "MODE" if v.is_empty() => return Err(if n == "MODE" { ND } else { NUM }),
            "MEDIAN" => percentil(v, 0.5),
            "MODE" => {
                let mut m: std::collections::HashMap<u64, usize> = Default::default();
                v.iter().for_each(|x| *m.entry(x.to_bits()).or_default() += 1);
                let max = m.values().copied().max().unwrap_or(0);
                if max < 2 {
                    return Err(ND);
                }
                v.iter().copied().find(|x| m[&x.to_bits()] == max).unwrap_or(0.)
            }
            _ => {
                let pob = n.ends_with('P');
                let d = if pob { k } else { k - 1. };
                if d < 1. {
                    return Err(DIV0);
                }
                let m = suma() / k;
                let s = v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / d;
                if n.starts_with("STDEV") { s.sqrt() } else { s }
            }
        };
        if r.is_finite() { Ok(Num(r)) } else { Err(NUM) }
    }
    /// Dónde está `x` en la lista. `modo`: 0 exacto, 1 el mayor que no pasa, -1 el menor que no baja.
    fn situar(&self, x: &Valor, v: &[Valor], modo: i32, comodines: bool) -> Result<usize, u8> {
        if let Error(e) = x {
            return Err(*e);
        }
        self.gastar(v.len() as u64);
        let x = if *x == Vacio { &Num(0.) } else { x };
        let mismo = |y: &Valor| std::mem::discriminant(x) == std::mem::discriminant(y);
        if modo == 0 {
            if let (Txt(t), true) = (x, comodines) {
                if t.contains(['*', '?', '~']) {
                    let p: Vec<char> = t.to_lowercase().chars().collect();
                    return v.iter().position(|y| matches!(y, Txt(u) if encaja(&u.to_lowercase().chars().collect::<Vec<_>>(), &p))).ok_or(ND);
                }
            }
            return v.iter().position(|y| mismo(y) && comparar(x, y) == Some(Ordering::Equal)).ok_or(ND);
        }
        let quiero = if modo > 0 { Ordering::Less } else { Ordering::Greater };
        let mut mejor = None;
        let mut previo: Option<&Valor> = None;
        for (i, y) in v.iter().enumerate().filter(|(_, y)| mismo(y)) {
            // Excel busca por mitades: sin orden, su resultado no se puede predecir.
            if previo.is_some_and(|p| comparar(p, y) == Some(quiero.reverse())) {
                self.dudar();
            }
            previo = Some(y);
            match comparar(y, x) {
                Some(o) if o == quiero => mejor = Some(i),
                Some(Ordering::Equal) if modo > 0 => mejor = Some(i),
                Some(Ordering::Equal) => {
                    mejor = Some(i);
                    break;
                }
                _ => break,
            }
        }
        mejor.ok_or(ND)
    }
    /// Fila o columna de un rango como lista, recortada a lo usado.
    fn lista(&self, h: &Hoja, r: Rango) -> Result<Vec<Valor>, u8> {
        let vertical = r.c0 == r.c1;
        if !vertical && r.f0 != r.f1 {
            return Err(ND);
        }
        let n = if vertical { r.f1 - r.f0 + 1 } else { r.c1 - r.c0 + 1 };
        let tope = if vertical { h.usadas.0.saturating_sub(r.f0) } else { h.usadas.1.saturating_sub(r.c0) };
        let mut v = vec![Vacio; n.min(tope) as usize];
        self.gastar(v.len() as u64);
        for (f, c) in h.en_rango(r) {
            let i = if vertical { f - r.f0 } else { c.col as u32 - r.c0 } as usize;
            if i < v.len() {
                v[i] = valor(self.libro, h, c);
            }
        }
        Ok(v)
    }
    fn busqueda(&self, n: &str, a: &[Expr]) -> R {
        let opc = |i: usize, d: Valor| a.get(i).map_or(d, |e| self.eval(e));
        let x = self.eval(&a[0]);
        if let Error(e) = x {
            return Err(e);
        }
        let (h, g) = self.rango(&a[1]).unwrap_or_else(|| {
            self.dudar();
            Err(VALOR)
        })?;
        let celda = |h: &Hoja, f: u32, c: u32| match valor_celda(self.libro, h, f, c) {
            Vacio => Num(0.),
            v => v,
        };
        match n {
            "VLOOKUP" | "HLOOKUP" => {
                let k = self.numero(&self.eval(&a[2]))?.trunc();
                let aprox = match opc(3, Log(true)) {
                    Error(e) => return Err(e),
                    v => v.verdad(),
                };
                let v = n == "VLOOKUP";
                let max = if v { g.c1 - g.c0 } else { g.f1 - g.f0 } + 1;
                if k < 1. {
                    return Err(VALOR);
                }
                if k > max as f64 {
                    return Err(REF);
                }
                let cab = if v { Rango { c1: g.c0, ..g } } else { Rango { f1: g.f0, ..g } };
                let i = self.situar_en(&x, &*self.lista_guardada(h, cab)?, aprox as i32, true, false)? as u32;
                let k = k as u32 - 1;
                Ok(if v { celda(h, g.f0 + i, g.c0 + k) } else { celda(h, g.f0 + k, g.c0 + i) })
            }
            "MATCH" => {
                let m = self.numero(&opc(2, Num(1.)))?;
                Ok(Num(self.situar_en(&x, &*self.lista_guardada(h, g)?, if m > 0. { 1 } else if m < 0. { -1 } else { 0 }, true, false)? as f64 + 1.))
            }
            "LOOKUP" => {
                // Con una tabla, se busca en el lado largo y se devuelve el último.
                let (busca, da) = if a.len() > 2 {
                    let r = self.rango(&a[2]).ok_or(VALOR)??;
                    (g, r)
                } else if g.c1 - g.c0 > g.f1 - g.f0 {
                    (Rango { f1: g.f0, ..g }, (h, Rango { f0: g.f1, ..g }))
                } else {
                    (Rango { c1: g.c0, ..g }, (h, Rango { c0: g.c1, ..g }))
                };
                let i = self.situar_en(&x, &*self.lista_guardada(h, busca)?, 1, false, false)? as u32;
                let r = da.1;
                let (f, c) = if r.c0 == r.c1 { (r.f0 + i, r.c0) } else { (r.f0, r.c0 + i) };
                Ok(celda(da.0, f, c))
            }
            _ => {
                let es_x = n == "XLOOKUP";
                let modo = self.numero(&opc(if es_x { 4 } else { 2 }, Num(0.)))? as i32;
                let orden = self.numero(&opc(if es_x { 5 } else { 3 }, Num(1.)))? as i32;
                let l = self.lista_guardada(h, g)?;
                let hallado = match modo {
                    0 | 2 => self.situar_en(&x, &l, 0, modo == 2, orden < 0),
                    m => {
                        let mut v = l.v.clone();
                        if orden < 0 {
                            v.reverse();
                        }
                        // No hace falta que esté ordenado: se elige el más cercano.
                        let lado = if m < 0 { Ordering::Less } else { Ordering::Greater };
                        let mut mejor: Option<usize> = None;
                        for (i, y) in v.iter().enumerate() {
                            if std::mem::discriminant(&x) != std::mem::discriminant(y) {
                                continue;
                            }
                            let c = comparar(y, &x);
                            if c == Some(Ordering::Equal) {
                                mejor = Some(i);
                                break;
                            }
                            if c == Some(lado) && mejor.is_none_or(|j| comparar(y, &v[j]) == Some(lado.reverse())) {
                                mejor = Some(i);
                            }
                        }
                        mejor.ok_or(ND).map(|i| if orden < 0 { v.len() - 1 - i } else { i })
                    }
                };
                let i = match hallado {
                    Ok(i) => i,
                    Err(ND) if es_x && a.len() > 3 && !matches!(a[3], Expr::V(Vacio)) => return Ok(self.eval(&a[3])),
                    Err(e) => return Err(e),
                } as u32;
                if !es_x {
                    return Ok(Num(i as f64 + 1.));
                }
                let (h2, r) = self.rango(&a[2]).ok_or(VALOR)??;
                let vertical = g.c0 == g.c1;
                // Devolver varias celdas a la vez necesita desbordar.
                if if vertical { r.c0 != r.c1 || r.f1 - r.f0 != g.f1 - g.f0 } else { r.f0 != r.f1 || r.c1 - r.c0 != g.c1 - g.c0 } {
                    self.dudar();
                    return Err(VALOR);
                }
                Ok(if vertical { celda(h2, r.f0 + i, r.c0) } else { celda(h2, r.f0, r.c0 + i) })
            }
        }
    }
    fn funcion(&self, n: &str, a: &[Expr]) -> Valor {
        match self.especial(n, a) {
            Some(r) => r.unwrap_or_else(Error),
            None => self.escalar(n, &a.iter().map(|e| self.eval(e)).collect::<Vec<_>>()),
        }
    }
    /// Funciones con rangos, o que no siempre evalúan todos sus argumentos.
    fn especial(&self, n: &str, a: &[Expr]) -> Option<R> {
        let v = |i: usize| a.get(i).map_or(Vacio, |e| self.eval(e));
        let num = |i: usize| self.numero(&v(i));
        let cond = |x: Valor| match x {
            Error(e) => Err(e),
            Txt(t) => match t.to_lowercase().as_str() {
                "verdadero" | "true" => Ok(true),
                "falso" | "false" => Ok(false),
                _ => Err(VALOR),
            },
            x => Ok(x.verdad()),
        };
        let lleno = |x: Valor| if x == Vacio { Num(0.) } else { x };
        let tam = |e: &Expr, filas: bool| {
            let Some(r) = self.rango(e) else {
                let m = self.matriz(e)?;
                return Ok::<_, u8>(Num(if filas { m.f } else { m.c } as f64));
            };
            let (_, r) = r?;
            Ok::<_, u8>(Num(if filas { r.f1 - r.f0 } else { r.c1 - r.c0 } as f64 + 1.))
        };
        let r = (|| -> R {
            Ok(match n {
                "AND" | "OR" | "XOR" => {
                    let mut x = vec![];
                    for (y, directo) in self.valores(a) {
                        match y {
                            Vacio => {}
                            Txt(_) if !directo => {}
                            y => x.push(cond(y)?),
                        }
                    }
                    if x.is_empty() {
                        return Err(VALOR);
                    }
                    Log(match n {
                        "AND" => x.iter().all(|y| *y),
                        "OR" => x.iter().any(|y| *y),
                        _ => x.iter().filter(|y| **y).count() % 2 == 1,
                    })
                }
                "IF" => {
                    if cond(v(0))? {
                        lleno(v(1))
                    } else if a.len() > 2 {
                        lleno(v(2))
                    } else {
                        Log(false)
                    }
                }
                "IFS" => {
                    for p in a.chunks(2) {
                        if p.len() == 2 && cond(self.eval(&p[0]))? {
                            return Ok(lleno(self.eval(&p[1])));
                        }
                    }
                    return Err(ND);
                }
                "SWITCH" => {
                    let x = v(0);
                    if let Error(e) = x {
                        return Err(e);
                    }
                    let mut i = 1;
                    while i + 1 < a.len() {
                        if comparar(&x, &v(i)) == Some(Ordering::Equal) {
                            return Ok(lleno(v(i + 1)));
                        }
                        i += 2;
                    }
                    if i < a.len() { lleno(v(i)) } else { return Err(ND) }
                }
                "IFERROR" => match v(0) {
                    Error(_) => lleno(v(1)),
                    x => lleno(x),
                },
                "IFNA" => match v(0) {
                    Error(ND) => lleno(v(1)),
                    x => lleno(x),
                },
                "CHOOSE" => {
                    let i = num(0)?.trunc();
                    if i < 1. || i >= a.len() as f64 {
                        return Err(VALOR);
                    }
                    lleno(v(i as usize))
                }
                "ROW" | "COLUMN" => {
                    let p = match a.first() {
                        None => self.celda,
                        Some(e) => {
                            let r = self.rango(e).ok_or(VALOR)??.1;
                            (r.f0, r.c0)
                        }
                    };
                    Num(if n == "ROW" { p.0 } else { p.1 } as f64 + 1.)
                }
                "ROWS" => tam(&a[0], true)?,
                "COLUMNS" => tam(&a[0], false)?,
                "ISFORMULA" => {
                    let (h, r) = self.rango(&a[0]).ok_or(VALOR)??;
                    Log(h.celda(r.f0, r.c0).is_some_and(|c| c.formula))
                }
                "COUNT" => Num(self.valores(a).iter().filter(|(x, d)| matches!(x, Num(_)) || *d && *x != Vacio && !x.es_error() && self.numero(x).is_ok()).count() as f64),
                "COUNTA" => Num(self.valores(a).iter().filter(|x| x.0 != Vacio).count() as f64),
                "COUNTBLANK" => {
                    let (h, r) = self.rango(&a[0]).ok_or(VALOR)??;
                    let llenas = h.en_rango(r).filter(|(_, c)| valor(self.libro, h, c) != Vacio && valor(self.libro, h, c) != Txt(String::new())).count();
                    Num((r.f1 - r.f0 + 1) as f64 * (r.c1 - r.c0 + 1) as f64 - llenas as f64)
                }
                "SUM" | "MAX" | "MIN" | "AVERAGE" | "PRODUCT" | "SUMSQ" | "MEDIAN" => return self.agregar(n, &self.nums(a)?),
                "MODE" | "MODE.SNGL" => return self.agregar("MODE", &self.nums(a)?),
                "STDEV" | "STDEV.S" | "STDEV.P" | "STDEVP" | "VAR" | "VAR.S" | "VAR.P" | "VARP" => return self.agregar(n, &self.nums(a)?),
                "GCD" | "LCM" => {
                    let v = self.nums(a)?;
                    if v.iter().any(|x| !(0. ..9e15).contains(x)) {
                        return Err(NUM);
                    }
                    let mcd = |mut a: f64, mut b: f64| {
                        while b > 0. {
                            (a, b) = (b, a % b);
                        }
                        a
                    };
                    let r = v.into_iter().map(f64::trunc).reduce(|a, b| if n == "GCD" { mcd(a, b) } else if a * b == 0. { 0. } else { a / mcd(a, b) * b });
                    Num(r.unwrap_or(0.))
                }
                "LARGE" | "SMALL" | "PERCENTILE" | "PERCENTILE.INC" | "QUARTILE" | "QUARTILE.INC" => {
                    let mut x = self.nums(&a[..1])?;
                    let k = num(1)?;
                    if x.is_empty() {
                        return Err(NUM);
                    }
                    if n.starts_with(['P', 'Q']) {
                        let p = if n.starts_with('Q') { k.trunc() / 4. } else { k };
                        if !(0. ..=1.).contains(&p) {
                            return Err(NUM);
                        }
                        return Ok(Num(percentil(&x, p)));
                    }
                    let k = k.ceil();
                    if k < 1. || k > x.len() as f64 {
                        return Err(NUM);
                    }
                    x.sort_by(f64::total_cmp);
                    Num(if n == "SMALL" { x[k as usize - 1] } else { x[x.len() - k as usize] })
                }
                "RANK" | "RANK.EQ" => {
                    let (x, l) = (num(0)?, self.nums(&a[1..2])?);
                    let asc = a.len() > 2 && num(2)? != 0.;
                    if !l.contains(&x) {
                        return Err(ND);
                    }
                    Num(l.iter().filter(|y| if asc { **y < x } else { **y > x }).count() as f64 + 1.)
                }
                "CORREL" | "SLOPE" | "INTERCEPT" | "FORECAST" => {
                    let k = (n == "FORECAST") as usize;
                    let (p, q) = (self.matriz(&a[k])?, self.matriz(&a[k + 1])?);
                    if p.v.len() != q.v.len() {
                        return Err(ND);
                    }
                    let mut v = vec![];
                    for par in p.v.iter().zip(&q.v) {
                        match par {
                            (Error(e), _) | (_, Error(e)) => return Err(*e),
                            (Num(y), Num(x)) => v.push((*x, *y)),
                            _ => {}
                        }
                    }
                    let k = v.len() as f64;
                    let (mx, my) = (v.iter().map(|p| p.0).sum::<f64>() / k, v.iter().map(|p| p.1).sum::<f64>() / k);
                    let s = |f: &dyn Fn(&(f64, f64)) -> f64| v.iter().map(f).sum::<f64>();
                    let (xy, xx, yy) = (s(&|p| (p.0 - mx) * (p.1 - my)), s(&|p| (p.0 - mx).powi(2)), s(&|p| (p.1 - my).powi(2)));
                    if v.len() < 2 || xx == 0. || n == "CORREL" && yy == 0. {
                        return Err(DIV0);
                    }
                    Num(match n {
                        "CORREL" => xy / (xx * yy).sqrt(),
                        "SLOPE" => xy / xx,
                        "INTERCEPT" => my - xy / xx * mx,
                        _ => my + xy / xx * (num(0)? - mx),
                    })
                }
                "COUNTIF" | "COUNTIFS" => return self.condicional("COUNT", None, a),
                "SUMIF" => return self.condicional("SUM", a.get(2), &a[..2]),
                "AVERAGEIF" => return self.condicional("AVERAGE", a.get(2), &a[..2]),
                "SUMIFS" | "AVERAGEIFS" | "MAXIFS" | "MINIFS" => {
                    if a.len() % 2 == 0 {
                        return Err(VALOR);
                    }
                    let t = |e: &Expr| self.rango(e).ok_or(VALOR)?.map(|r| (r.1.f1 - r.1.f0, r.1.c1 - r.1.c0));
                    if t(&a[0])? != t(&a[1])? {
                        return Err(VALOR);
                    }
                    return self.condicional(&n[..n.len() - 3], Some(&a[0]), &a[1..]);
                }
                "SUMPRODUCT" => {
                    let m = a.iter().map(|e| self.matriz(e)).collect::<Result<Vec<_>, _>>()?;
                    if m.iter().any(|x| (x.f, x.c) != (m[0].f, m[0].c)) {
                        return Err(VALOR);
                    }
                    let mut s = vec![];
                    for i in 0..m[0].v.len() {
                        let mut p = 1.;
                        for x in &m {
                            match &x.v[i] {
                                Error(e) => return Err(*e),
                                Num(y) => p *= y,
                                _ => p = 0.,
                            }
                        }
                        s.push(p);
                    }
                    Num(suma(&s))
                }
                "SUBTOTAL" => {
                    let k = num(0)? as i64;
                    let (k, todas) = if k > 100 { (k - 100, true) } else { (k, false) };
                    let f = ["AVERAGE", "COUNT", "COUNTA", "MAX", "MIN", "PRODUCT", "STDEV.S", "STDEV.P", "SUM", "VAR.S", "VAR.P"];
                    let f = *usize::try_from(k - 1).ok().and_then(|k| f.get(k)).ok_or(VALOR)?;
                    let (mut v, mut n) = (vec![], 0);
                    for e in &a[1..] {
                        let (h, r) = self.rango(e).ok_or(VALOR)??;
                        for (y, c) in h.en_rango(r) {
                            if !self.gastar(1) {
                                return Err(VALOR);
                            }
                            // Ni los otros subtotales ni las filas escondidas por un filtro.
                            if (todas || h.filtro.as_ref().is_some_and(|g| y >= g.rango.f0 && y <= g.rango.f1)) && h.alto.tam(y) == 0. || c.formula && h.formula(y, c.col as u32).is_some_and(|t| t.to_ascii_uppercase().contains("SUBTOTAL(")) {
                                continue;
                            }
                            match valor(self.libro, h, c) {
                                Num(x) => {
                                    v.push(x);
                                    n += 1;
                                }
                                Error(e) if !f.starts_with("COUNT") => return Err(e),
                                Vacio => {}
                                _ => n += 1,
                            }
                        }
                    }
                    if f == "COUNTA" {
                        return Ok(Num(n as f64));
                    }
                    return self.agregar(f, &v);
                }
                "VLOOKUP" | "HLOOKUP" | "MATCH" | "LOOKUP" | "XLOOKUP" | "XMATCH" => return self.busqueda(n, a),
                "CONCAT" | "TEXTJOIN" => {
                    let junto = n == "TEXTJOIN";
                    let (sep, omite) = if junto { (v(0), cond(v(1))?) } else { (Vacio, false) };
                    if let Error(e) = sep {
                        return Err(e);
                    }
                    let mut p = vec![];
                    for e in &a[if junto { 2 } else { 0 }..] {
                        for x in self.matriz(e)?.v {
                            match x {
                                Error(e) => return Err(e),
                                x => {
                                    let t = x.txt();
                                    if !(omite && t.is_empty()) {
                                        p.push(t);
                                    }
                                }
                            }
                        }
                    }
                    self.texto(p.join(&sep.txt()))
                }
                "NETWORKDAYS" | "WORKDAY" => {
                    let (ini, b) = (num(0)?.floor(), num(1)?.trunc());
                    let fiestas: std::collections::HashSet<i64> = if a.len() > 2 { self.nums(&a[2..])?.iter().map(|x| x.floor() as i64).collect() } else { Default::default() };
                    let labor = |d: i64| !matches!(fecha(d, self.libro.f1904).3, 0 | 6) && !fiestas.contains(&d);
                    let ini = ini as i64;
                    if !(0..2_958_466).contains(&ini) {
                        return Err(NUM);
                    }
                    if n == "NETWORKDAYS" {
                        let fin = b.clamp(0., 2_958_465.) as i64;
                        let (x, y, s) = if fin >= ini { (ini, fin, 1.) } else { (fin, ini, -1.) };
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
                    Num(d as f64)
                }
                "NPV" => {
                    let r = num(0)?;
                    if r == -1. {
                        return Err(DIV0);
                    }
                    Num(self.nums(&a[1..])?.iter().enumerate().map(|(i, x)| x / (1. + r).powi(i as i32 + 1)).sum())
                }
                "IRR" => {
                    let v = self.nums(&a[..1])?;
                    if !v.iter().any(|x| *x > 0.) || !v.iter().any(|x| *x < 0.) {
                        return Err(NUM);
                    }
                    let f = |r: f64| v.iter().enumerate().map(|(i, x)| x / (1. + r).powi(i as i32)).sum::<f64>();
                    Num(raiz(&f, if a.len() > 1 { num(1)? } else { 0.1 })?)
                }
                _ => return self.mas_especial(n, a),
            })
        })();
        (r != Err(u8::MAX)).then_some(r)
    }
    /// Funciones de valores sueltos.
    fn escalar(&self, n: &str, v: &[Valor]) -> Valor {
        self.escalar_r(n, v).unwrap_or_else(Error)
    }
    fn escalar_r(&self, n: &str, v: &[Valor]) -> R {
        let x0 = v.first().cloned().unwrap_or(Vacio);
        match n {
            "ISBLANK" => return Ok(Log(x0 == Vacio)),
            "ISNUMBER" => return Ok(Log(matches!(x0, Num(_)))),
            "ISTEXT" => return Ok(Log(matches!(x0, Txt(_)))),
            "ISNONTEXT" => return Ok(Log(!matches!(x0, Txt(_)))),
            "ISLOGICAL" => return Ok(Log(matches!(x0, Log(_)))),
            "ISERROR" => return Ok(Log(x0.es_error())),
            "ISERR" => return Ok(Log(x0.es_error() && x0 != Error(ND))),
            "ISNA" => return Ok(Log(x0 == Error(ND))),
            "ERROR.TYPE" => {
                return match x0 {
                    Error(e) if e < 7 => Ok(Num(e as f64 + 1.)),
                    _ => Err(ND),
                }
            }
            _ => {}
        }
        // Un error en cualquier argumento es el resultado.
        if let Some(Error(e)) = v.iter().find(|x| x.es_error()) {
            return Err(*e);
        }
        let num = |i: usize| self.numero(v.get(i).unwrap_or(&Vacio));
        // Omitido o vacío: el valor por defecto.
        let opc = |i: usize, d: f64| if v.len() > i { num(i) } else { Ok(d) };
        let txt = |i: usize| v.get(i).map(Valor::txt).unwrap_or_default();
        let f1904 = self.libro.f1904;
        let o = |x: f64| if x.is_finite() { Ok(Num(x)) } else { Err(NUM) };
        let dia = |i: usize| num(i).and_then(|x| if (0. ..2_958_466.).contains(&x) { Ok(x.floor() as i64) } else { Err(NUM) });
        let mes_mas = |d: i64, m: f64, ultimo: bool| {
            let (y, mm, dd, _) = fecha(d, f1904);
            let k = y * 12 + mm as i64 - 1 + m.trunc() as i64;
            let (y, mm) = (k.div_euclid(12), k.rem_euclid(12) as u32 + 1);
            (0..4).find_map(|r| serie(y, mm, if ultimo { 31 } else { dd } - r, f1904)).ok_or(NUM)
        };
        match n {
            "TRUE" => Ok(Log(true)),
            "FALSE" => Ok(Log(false)),
            "NA" => Err(ND),
            "NOT" => match &x0 {
                Txt(_) => Err(VALOR),
                x => Ok(Log(!x.verdad())),
            },
            "N" => Ok(match x0 {
                Txt(_) => Num(0.),
                x => Num(x.num().unwrap_or(0.)),
            }),
            "T" => Ok(if let Txt(_) = x0 { x0 } else { Txt(String::new()) }),
            "MOD" => {
                let (x, y) = (num(0)?, num(1)?);
                if y == 0. { Err(DIV0) } else { o(x - y * (x / y).floor()) }
            }
            "QUOTIENT" => {
                let (x, y) = (num(0)?, num(1)?);
                if y == 0. { Err(DIV0) } else { o((x / y).trunc()) }
            }
            "ISEVEN" => Ok(Log(num(0)?.trunc() % 2. == 0.)),
            "ISODD" => Ok(Log(num(0)?.trunc() % 2. != 0.)),
            "LEN" => Ok(Num(txt(0).encode_utf16().count() as f64)),
            "UPPER" => Ok(self.texto(txt(0).to_uppercase())),
            "LOWER" => Ok(self.texto(txt(0).to_lowercase())),
            "PROPER" => {
                let mut s = String::new();
                let mut dentro = false;
                for c in txt(0).chars() {
                    if dentro { s.extend(c.to_lowercase()) } else { s.extend(c.to_uppercase()) }
                    dentro = c.is_alphabetic();
                }
                Ok(self.texto(s))
            }
            "TRIM" => Ok(self.texto(txt(0).split(' ').filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "))),
            "CLEAN" => Ok(Txt(txt(0).chars().filter(|c| *c as u32 >= 32).collect())),
            "EXACT" => Ok(Log(txt(0) == txt(1))),
            "LEFT" | "RIGHT" => {
                let t: Vec<char> = txt(0).chars().collect();
                let k = opc(1, 1.)?;
                if k < 0. {
                    return Err(VALOR);
                }
                let k = (k as usize).min(t.len());
                Ok(Txt(if n == "LEFT" { t[..k].iter().collect() } else { t[t.len() - k..].iter().collect() }))
            }
            "MID" => {
                let (i, k) = (num(1)?, num(2)?);
                if i < 1. || k < 0. {
                    return Err(VALOR);
                }
                Ok(Txt(txt(0).chars().skip(i as usize - 1).take(k as usize).collect()))
            }
            "REPLACE" => {
                let t: Vec<char> = txt(0).chars().collect();
                let (i, k) = (num(1)?, num(2)?);
                if i < 1. || k < 0. {
                    return Err(VALOR);
                }
                let i = (i as usize - 1).min(t.len());
                let j = i.saturating_add(k as usize).min(t.len());
                Ok(self.texto(t[..i].iter().collect::<String>() + &txt(3) + &t[j..].iter().collect::<String>()))
            }
            "SUBSTITUTE" => {
                let (t, a, b) = (txt(0), txt(1), txt(2));
                if a.is_empty() {
                    return Ok(Txt(t));
                }
                if t.matches(&a).count().saturating_mul(b.len()) > 4 * MAX_TEXTO {
                    return Err(VALOR);
                }
                if v.len() < 4 {
                    return Ok(self.texto(t.replace(&a, &b)));
                }
                let k = num(3)?;
                if k < 1. {
                    return Err(VALOR);
                }
                let i = t.match_indices(&a).nth(k as usize - 1).map(|x| x.0);
                Ok(self.texto(i.map_or(t.clone(), |i| format!("{}{b}{}", &t[..i], &t[i + a.len()..]))))
            }
            "CONCATENATE" => Ok(self.texto(v.iter().map(Valor::txt).collect())),
            "REPT" => {
                let (t, k) = (txt(0), num(1)?);
                if k < 0. || k * t.len() as f64 > 4. * MAX_TEXTO as f64 {
                    return Err(VALOR);
                }
                Ok(self.texto(t.repeat(k as usize)))
            }
            "CHAR" => match num(0)? as i64 {
                x @ 1..=255 => Ok(Txt(crate::csv::decodificar_byte(x as u8).to_string())),
                _ => Err(VALOR),
            },
            "CODE" => txt(0).chars().next().map(|c| Num(crate::csv::codificar_char(c).unwrap_or(63) as f64)).ok_or(VALOR),
            "SEARCH" | "FIND" => {
                let (mut x, mut y) = (txt(0), txt(1));
                if n == "SEARCH" {
                    x = x.to_lowercase();
                    y = y.to_lowercase();
                }
                let desde = opc(2, 1.)?;
                let y: Vec<char> = y.chars().collect();
                if desde < 1. || desde as usize > y.len() + 1 {
                    return Err(VALOR);
                }
                let d = desde as usize - 1;
                let x: Vec<char> = x.chars().collect();
                if n == "SEARCH" && x.iter().any(|c| matches!(c, '*' | '?' | '~')) {
                    let mut p = x.clone();
                    p.push('*');
                    if y.len() > 2000 {
                        self.dudar();
                    }
                    return (d..=y.len()).find(|i| encaja(&y[*i..], &p)).map(|i| Num(i as f64 + 1.)).ok_or(VALOR);
                }
                if x.is_empty() {
                    return Ok(Num(desde.trunc()));
                }
                y[d..].windows(x.len()).position(|w| *w == x[..]).map(|i| Num((d + i + 1) as f64)).ok_or(VALOR)
            }
            "VALUE" => match &x0 {
                Txt(t) => self.de_texto(t).map(Num).ok_or(VALOR),
                x => Ok(Num(x.num().unwrap_or(0.))),
            },
            "TEXT" => {
                let x = match &x0 {
                    Txt(t) => match self.de_texto(t) {
                        Some(x) => x,
                        None => return Ok(x0),
                    },
                    x => x.num().unwrap_or(0.),
                };
                let f = ooxml::formato::Formato::analizar(&formato_escrito(&txt(1)));
                if f.desconocido {
                    self.dudar();
                }
                Ok(self.texto(f.numero(x, f1904).texto.replace('\u{2007}', " ")))
            }
            "FIXED" => {
                let (x, d) = (num(0)?, opc(1, 2.)?.trunc());
                if d > 100. {
                    return Err(VALOR);
                }
                let miles = !v.get(2).is_some_and(Valor::verdad);
                let dec = "0".repeat(d.max(0.) as usize);
                let f = format!("{}{}{dec}", if miles { "#,##0" } else { "0" }, if d > 0. { "." } else { "" });
                Ok(Txt(ooxml::formato::formatear(redondear(x, d, 0), &f, f1904).texto))
            }
            "ADDRESS" => {
                let (f, c, t) = (num(0)?.trunc(), num(1)?.trunc(), opc(2, 1.)? as i64);
                if !(1. ..=MAX_FILAS as f64).contains(&f) || !(1. ..=MAX_COLS as f64).contains(&c) || v.len() > 3 && !matches!(v[3], Vacio) && !v[3].verdad() {
                    return Err(VALOR);
                }
                let (a, b) = match t {
                    1 => ("$", "$"),
                    2 => ("", "$"),
                    3 => ("$", ""),
                    4 => ("", ""),
                    _ => return Err(VALOR),
                };
                let h = if v.len() > 4 { crate::funciones::citar_hoja(&txt(4)) + "!" } else { String::new() };
                Ok(Txt(format!("{h}{a}{}{b}{f}", crate::letras(c as u32 - 1))))
            }
            "HYPERLINK" => Ok(v.get(1).cloned().unwrap_or(x0)),
            "ABS" => o(num(0)?.abs()),
            "SIGN" => {
                let x = num(0)?;
                o(if x == 0. { 0. } else { x.signum() })
            }
            "INT" => o(num(0)?.floor()),
            "TRUNC" => o(redondear(num(0)?, opc(1, 0.)?, -1)),
            "ROUND" => o(redondear(num(0)?, num(1)?, 0)),
            "ROUNDUP" => o(redondear(num(0)?, num(1)?, 1)),
            "ROUNDDOWN" => o(redondear(num(0)?, num(1)?, -1)),
            "MROUND" => {
                let (x, m) = (num(0)?, num(1)?);
                if m == 0. {
                    return o(0.);
                }
                if x * m < 0. { Err(NUM) } else { o(red(x / m) * m) }
            }
            "CEILING" | "FLOOR" | "CEILING.MATH" | "FLOOR.MATH" => {
                let x = num(0)?;
                let m = if v.len() > 1 { num(1)? } else { 1. };
                if m == 0. {
                    return if n == "FLOOR" && x != 0. { Err(DIV0) } else { o(0.) };
                }
                if !n.ends_with("MATH") && x > 0. && m < 0. {
                    return Err(NUM);
                }
                let k = x / m.abs();
                let k = if (k - k.round()).abs() < 1e-12 * k.abs().max(1.) { k.round() } else { k };
                let sube = n.starts_with('C') != (x < 0. && (m < 0. && !n.ends_with("MATH") || n.ends_with("MATH") && opc(2, 0.)? != 0.));
                o(if sube { k.ceil() } else { k.floor() } * m.abs())
            }
            "EVEN" | "ODD" => {
                let x = num(0)?;
                let a = x.abs().ceil();
                let par = n == "EVEN";
                let a = if (a % 2. == 0.) == par { a } else { a + 1. };
                o(if x < 0. { -a } else { a })
            }
            "SQRT" => o(num(0)?.sqrt()),
            "EXP" => o(num(0)?.exp()),
            "LN" | "LOG10" | "LOG" => {
                let (x, b) = (num(0)?, if n == "LOG" { opc(1, 10.)? } else { 10. });
                if x <= 0. || b <= 0. {
                    return Err(NUM);
                }
                if b == 1. {
                    return Err(DIV0);
                }
                o(if n == "LN" { x.ln() } else if b == 10. { x.log10() } else { x.ln() / b.ln() })
            }
            "POWER" => Ok(self.binaria("^", &Num(num(0)?), &Num(num(1)?))),
            "PI" => Ok(Num(std::f64::consts::PI)),
            "SIN" => o(num(0)?.sin()),
            "COS" => o(num(0)?.cos()),
            "TAN" => o(num(0)?.tan()),
            "ASIN" => o(num(0)?.asin()),
            "ACOS" => o(num(0)?.acos()),
            "ATAN" => o(num(0)?.atan()),
            "ATAN2" => {
                let (x, y) = (num(0)?, num(1)?);
                if x == 0. && y == 0. { Err(DIV0) } else { o(y.atan2(x)) }
            }
            "RADIANS" => o(num(0)?.to_radians()),
            "DEGREES" => o(num(0)?.to_degrees()),
            "FACT" => {
                let x = num(0)?.trunc();
                if !(0. ..=170.).contains(&x) { Err(NUM) } else { o((1..=x as u32).map(f64::from).product()) }
            }
            "COMBIN" => {
                let (x, k) = (num(0)?.trunc(), num(1)?.trunc());
                if k < 0. || x < k || x > 1e6 {
                    return Err(NUM);
                }
                let k = k.min(x - k);
                o((1..=k as u64).fold(1., |a, i| a * (x - k + i as f64) / i as f64).round())
            }
            "RAND" => Ok(Num(azar())),
            "RANDBETWEEN" => {
                let (a, b) = (num(0)?.ceil(), num(1)?.floor());
                if a > b { Err(NUM) } else { o(a + (azar() * (b - a + 1.)).floor()) }
            }
            "TODAY" => Ok(Num(hoy(f1904))),
            "NOW" => Ok(Num(ahora(f1904))),
            "DATE" => {
                let (y, m, d) = (num(0)?.trunc(), num(1)?.trunc(), num(2)?.trunc());
                let y = if (0. ..1900.).contains(&y) { y + 1900. } else { y };
                if !(1900. ..=9999.).contains(&y) || m.abs() > 1e6 || d.abs() > 1e7 {
                    return Err(NUM);
                }
                let k = y as i64 * 12 + m as i64 - 1;
                let s = serie(k.div_euclid(12), k.rem_euclid(12) as u32 + 1, 1, f1904).ok_or(NUM)? + d - 1.;
                if (0. ..2_958_466.).contains(&s) { o(s) } else { Err(NUM) }
            }
            "DATEVALUE" => match &x0 {
                Txt(t) => self.de_texto(t).map(|x| Num(x.floor())).ok_or(VALOR),
                _ => Err(VALOR),
            },
            "TIMEVALUE" => match &x0 {
                Txt(t) => self.de_texto(t).map(|x| Num(x.fract())).ok_or(VALOR),
                _ => Err(VALOR),
            },
            "TIME" => {
                let s = num(0)?.trunc() * 3600. + num(1)?.trunc() * 60. + num(2)?.trunc();
                if s < 0. { Err(NUM) } else { o((s / 86400.).fract()) }
            }
            "YEAR" => Ok(Num(fecha(dia(0)?, f1904).0 as f64)),
            "MONTH" => Ok(Num(fecha(dia(0)?, f1904).1 as f64)),
            "DAY" => Ok(Num(fecha(dia(0)?, f1904).2 as f64)),
            "HOUR" | "MINUTE" | "SECOND" => {
                let x = num(0)?;
                if x < 0. {
                    return Err(NUM);
                }
                let s = (x.fract() * 86400.).round() as i64 % 86400;
                Ok(Num(match n {
                    "HOUR" => s / 3600,
                    "MINUTE" => s / 60 % 60,
                    _ => s % 60,
                } as f64))
            }
            "EDATE" => o(mes_mas(dia(0)?, num(1)?, false)?),
            "EOMONTH" => o(mes_mas(dia(0)?, num(1)?, true)?),
            "DAYS" => o(num(0)?.floor() - num(1)?.floor()),
            "DAYS360" | "YEARFRAC" => {
                let (mut a, mut b) = (dia(0)?, dia(1)?);
                let base = if n == "YEARFRAC" { opc(2, 0.)? as i64 } else if v.len() > 2 && v[2].verdad() { 4 } else { 0 };
                if n == "YEARFRAC" && a > b {
                    (a, b) = (b, a);
                }
                let (p, q) = (fecha(a, f1904), fecha(b, f1904));
                let dias = match base {
                    0 | 4 => {
                        let fin_feb = |d: i64, x: &(i64, u32, u32, usize)| x.1 == 2 && fecha(d + 1, f1904).1 == 3;
                        let (mut d1, mut d2) = (p.2 as i64, q.2 as i64);
                        if base == 4 {
                            (d1, d2) = (d1.min(30), d2.min(30));
                        } else {
                            if n == "YEARFRAC" && fin_feb(a, &p) && fin_feb(b, &q) {
                                d2 = 30;
                            }
                            if d1 == 31 || fin_feb(a, &p) {
                                d1 = 30;
                            }
                            if d2 == 31 && d1 >= 30 {
                                d2 = 30;
                            }
                            if d2 == 31 && n == "DAYS360" {
                                d2 = 31;
                            }
                        }
                        (q.0 - p.0) * 360 + (q.1 as i64 - p.1 as i64) * 30 + d2 - d1
                    }
                    1..=3 => b - a,
                    _ => return Err(NUM),
                } as f64;
                if n == "DAYS360" {
                    return Ok(Num(dias));
                }
                let anio = match base {
                    0 | 2 | 4 => 360.,
                    3 => 365.,
                    _ => {
                        // Media de los años que toca.
                        let bis = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
                        if q.0 - p.0 > 1 || q.0 != p.0 && (q.1, q.2) > (p.1, p.2) {
                            (p.0..=q.0).map(|y| 365. + bis(y) as u8 as f64).sum::<f64>() / (q.0 - p.0 + 1) as f64
                        } else {
                            let f29 = (p.0..=q.0).any(|y| bis(y) && serie(y, 2, 29, f1904).is_some_and(|s| (a..=b).contains(&(s as i64))));
                            365. + (p.0 == q.0 && bis(p.0) || f29) as u8 as f64
                        }
                    }
                };
                Ok(Num(dias / anio))
            }
            "DATEDIF" => {
                let (a, b) = (dia(0)?, dia(1)?);
                if a > b {
                    return Err(NUM);
                }
                let (p, q) = (fecha(a, f1904), fecha(b, f1904));
                let meses = (q.0 - p.0) * 12 + q.1 as i64 - p.1 as i64 - (q.2 < p.2) as i64;
                Ok(Num(match txt(2).to_ascii_uppercase().as_str() {
                    "D" => (b - a) as f64,
                    "M" => meses as f64,
                    "Y" => meses.div_euclid(12) as f64,
                    "YM" => meses.rem_euclid(12) as f64,
                    // Como LibreOffice: el día que no existe pasa al mes siguiente.
                    "MD" if q.2 >= p.2 => (q.2 - p.2) as f64,
                    "MD" => {
                        let (y, m) = if q.1 == 1 { (q.0 - 1, 12) } else { (q.0, q.1 - 1) };
                        b as f64 - (serie(y, m, 1, f1904).ok_or(NUM)? + p.2 as f64 - 1.)
                    }
                    "YD" => {
                        let y = if (q.1, q.2) >= (p.1, p.2) { q.0 } else { q.0 - 1 };
                        b as f64 - (serie(y, p.1, 1, f1904).ok_or(NUM)? + p.2 as f64 - 1.)
                    }
                    _ => return Err(NUM),
                }))
            }
            "ISOWEEKNUM" | "WEEKNUM" => {
                let d = dia(0)?;
                let tipo = if n == "ISOWEEKNUM" { 21 } else { opc(1, 1.)? as i64 };
                // Días transcurridos del año de esa fecha.
                let del_anio = |d: i64| (1..=366).find(|k| fecha(d - k, f1904).0 != fecha(d, f1904).0).unwrap_or(1) - 1;
                match tipo {
                    21 => {
                        let jueves = d - (fecha(d, f1904).3 as i64 + 6) % 7 + 3;
                        Ok(Num((del_anio(jueves) / 7 + 1) as f64))
                    }
                    1 | 2 | 11..=17 => {
                        let ini = match tipo {
                            1 => 0,
                            2 => 1,
                            t => (t - 10) % 7,
                        };
                        let k = del_anio(d);
                        let s = (fecha(d - k, f1904).3 as i64 - ini).rem_euclid(7);
                        Ok(Num(((k + s) / 7 + 1) as f64))
                    }
                    _ => Err(NUM),
                }
            }
            "WEEKDAY" => {
                let s = fecha(dia(0)?, f1904).3 as f64;
                Ok(Num(match opc(1, 1.)? as i64 {
                    1 => s + 1.,
                    2 => (s + 6.) % 7. + 1.,
                    3 => (s + 6.) % 7.,
                    // 11 es lunes = 1; 17, domingo = 1.
                    t @ 11..=17 => (s - (t - 10) as f64).rem_euclid(7.) + 1.,
                    _ => return Err(NUM),
                }))
            }
            "EFFECT" | "NOMINAL" => {
                let (r, k) = (num(0)?, num(1)?.trunc());
                if r <= 0. || k < 1. {
                    return Err(NUM);
                }
                o(if n == "EFFECT" { (1. + r / k).powf(k) - 1. } else { ((1. + r).powf(1. / k) - 1.) * k })
            }
            "PMT" | "FV" | "PV" | "NPER" => {
                let (r, b, c) = (num(0)?, num(1)?, num(2)?);
                let (d, t) = (opc(3, 0.)?, if opc(4, 0.)? != 0. { 1. } else { 0. });
                o(match n {
                    "PMT" if b == 0. => return Err(NUM),
                    "PMT" => cuota(r, b, c, d, t),
                    "FV" => futuro(r, b, c, d, t),
                    "PV" if r == 0. => -(d + c * b),
                    "PV" => {
                        let k = (1. + r).powf(b);
                        -(d + c * (1. + r * t) * (k - 1.) / r) / k
                    }
                    _ if r == 0. => if b == 0. { return Err(NUM) } else { -(c + d) / b },
                    _ => {
                        let z = b * (1. + r * t) / r;
                        let q = (z - d) / (c + z);
                        if q <= 0. {
                            return Err(NUM);
                        }
                        q.ln() / (1. + r).ln()
                    }
                })
            }
            "IPMT" | "PPMT" => {
                let (r, k, np, pv) = (num(0)?, num(1)?, num(2)?, num(3)?);
                let (fv, t) = (opc(4, 0.)?, if opc(5, 0.)? != 0. { 1. } else { 0. });
                if k < 1. || k > np {
                    return Err(NUM);
                }
                let c = cuota(r, np, pv, fv, t);
                let i = if k == 1. && t == 1. { 0. } else { futuro(r, k - 1., c, pv, t) * r / if t == 1. { 1. + r } else { 1. } };
                o(if n == "IPMT" { i } else { c - i })
            }
            "RATE" => {
                let (np, c, pv) = (num(0)?, num(1)?, num(2)?);
                let (fv, t) = (opc(3, 0.)?, if opc(4, 0.)? != 0. { 1. } else { 0. });
                // futuro(r, np, c, pv) da el saldo con signo contrario.
                o(raiz(&|r| futuro(r, np, c, pv, t) - fv, opc(5, 0.1)?)?)
            }
            _ => self.mas_escalar(n, v),
        }
    }
}

/// Suma compensada: 0,1 diez veces da 1.
fn suma(v: &[f64]) -> f64 {
    let (mut s, mut c) = (0f64, 0f64);
    for x in v {
        let t = s + x;
        c += if s.abs() >= x.abs() { (s - t) + x } else { (x - t) + s };
        s = t;
    }
    if c.is_finite() { s + c } else { s }
}
fn percentil(v: &[f64], p: f64) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    let k = p * (v.len() - 1) as f64;
    let i = k.floor() as usize;
    v[i] + (v[(i + 1).min(v.len() - 1)] - v[i]) * k.fract()
}
fn cuota(r: f64, n: f64, pv: f64, fv: f64, t: f64) -> f64 {
    if r == 0. {
        return -(pv + fv) / n;
    }
    let k = (1. + r).powf(n);
    -(pv * k + fv) * r / ((1. + r * t) * (k - 1.))
}
fn futuro(r: f64, n: f64, c: f64, pv: f64, t: f64) -> f64 {
    if r == 0. {
        return -(pv + c * n);
    }
    let k = (1. + r).powf(n);
    -(pv * k + c * (1. + r * t) * (k - 1.) / r)
}
/// Raíz por Newton y, si se escapa, por bisección.
fn raiz(f: &dyn Fn(f64) -> f64, x0: f64) -> Result<f64, u8> {
    let mut x = x0;
    for _ in 0..60 {
        let y = f(x);
        let d = (f(x + 1e-6) - f(x - 1e-6)) / 2e-6;
        let n = x - y / d;
        if !n.is_finite() || n <= -1. {
            break;
        }
        if (n - x).abs() < 1e-12 {
            return Ok(n);
        }
        x = n;
    }
    let mut a = -0.99;
    let mut fa = f(a);
    let mut b = a;
    while b < 100. {
        b += 0.05 * (1. + b.abs());
        let fb = f(b);
        if fa.is_finite() && fb.is_finite() && fa * fb <= 0. {
            for _ in 0..200 {
                let m = (a + b) / 2.;
                let fm = f(m);
                if fa * fm <= 0. { b = m } else { (a, fa) = (m, fm) }
            }
            return Ok((a + b) / 2.);
        }
        (a, fa) = (b, fb);
    }
    Err(NUM)
}
/// El formato de TEXTO se escribe en el idioma de quien lo hizo: «dd/mm/aaaa», «#.##0,00».
fn formato_escrito(f: &str) -> String {
    let sin: String = {
        let mut q = false;
        f.chars().map(|c| {
            q ^= c == '"';
            if q { ' ' } else { c }
        }).collect()
    };
    let baja = sin.to_lowercase();
    let anio = baja.contains("aa") && !baja.contains('y');
    let cifra = |c: Option<char>| matches!(c, Some('0' | '#' | '?'));
    let ultimo = sin.rfind([',', '.']).filter(|i| cifra(sin[i + 1..].chars().next()));
    let es = ultimo.is_some_and(|i| {
        let tras = sin[i + 1..].chars().take_while(|c| cifra(Some(*c))).count();
        let coma = sin.as_bytes()[i] == b',';
        // Tres cifras tras el separador con «#» delante son millares.
        let miles = tras == 3 && sin[..i].ends_with('#') && sin[i + 1..].starts_with('#');
        coma != miles
    });
    let mut q = false;
    f.chars()
        .map(|c| {
            q ^= c == '"';
            match c {
                _ if q => c,
                'a' | 'A' if anio => 'y',
                ',' if es => '.',
                '.' if es => ',',
                c => c,
            }
        })
        .collect()
}
fn azar() -> f64 {
    use std::hash::{BuildHasher, Hasher};
    let h = std::collections::hash_map::RandomState::new().build_hasher().finish();
    (h >> 11) as f64 / (1u64 << 53) as f64
}
/// Segundos de la hora local.
fn local() -> i64 {
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    s + ooxml::desfase_local(s)
}
pub fn ahora(f1904: bool) -> f64 {
    local() as f64 / 86400. + if f1904 { 24107. } else { 25569. }
}
pub fn hoy(f1904: bool) -> f64 {
    ahora(f1904).floor()
}

#[cfg(test)]
#[path = "evaluar_pruebas.rs"]
mod pruebas;
