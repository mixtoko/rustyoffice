//! From formula text (in English, as in the file) to an expression.
use crate::evaluar::Valor;
use crate::funciones::{fichas, ref_a1, Ficha};
use crate::{Libro, Rango, MAX_COLS, MAX_FILAS};

const MAX_FORMULA: usize = 8_192;

/// Corner of a reference: column, absolute, row, absolute.
pub(crate) type Esq = (u32, bool, u32, bool);
#[derive(Clone, Debug, PartialEq)]
pub struct Refe {
    /// Name of the sheet; without it, the formula's own sheet.
    pub(crate) hoja: Option<Box<str>>,
    pub(crate) a: Esq,
    pub(crate) b: Esq,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    V(Valor),
    R(Refe),
    /// Defined name or table reference.
    Nombre(String),
    Neg(Box<Expr>),
    Pct(Box<Expr>),
    Bin(String, Box<Expr>, Box<Expr>),
    F(String, Vec<Expr>),
    Matriz(Vec<Vec<Valor>>),
}

/// Minimum, maximum and kind of arguments (see `catalogo`).
pub(crate) fn firma(n: &str) -> Option<(usize, usize, char)> {
    crate::catalogo::por_ingles(n).map(|f| (f.min, f.max, f.tipo))
}

struct Analizador {
    v: Vec<Ficha>,
    i: usize,
    prof: usize,
    ops: usize,
}

/// `$A` or `A`: column and whether it is absolute.
pub(crate) fn col_a1(t: &str) -> Option<(u32, bool)> {
    let r = t.strip_prefix('$').unwrap_or(t);
    if r.is_empty() || r.len() > 3 || !r.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    Some((crate::referencia(&format!("{r}1"))?.1, r.len() != t.len()))
}
pub(crate) fn fila_a1(t: &str) -> Option<(u32, bool)> {
    let r = t.strip_prefix('$').unwrap_or(t);
    if r.is_empty() || r.len() > 7 || !r.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u32 = r.parse().ok()?;
    (1..=MAX_FILAS).contains(&n).then_some((n - 1, r.len() != t.len()))
}
/// Removes the quotes and the `!` from a sheet name.
pub(crate) fn nombre_hoja(t: &str) -> String {
    let t = t.strip_suffix('!').unwrap_or(t);
    match t.strip_prefix('\'').and_then(|t| t.strip_suffix('\'')) {
        Some(t) => t.replace("''", "'"),
        None => t.into(),
    }
}

fn texto(f: &Ficha) -> Option<&str> {
    match f {
        Ficha::Ident(t) | Ficha::Num(t) => Some(t),
        _ => None,
    }
}
/// Reference that starts at token `i`, and how many tokens it takes (not counting the sheet).
pub(crate) fn leer_ref(v: &[Ficha], i: usize) -> Option<(Esq, Esq, usize)> {
    let a = texto(v.get(i)?)?;
    let dos = v.get(i + 1) == Some(&Ficha::Op(":".into()));
    let b = v.get(i + 2).and_then(texto).filter(|_| dos);
    if let Some(p) = ref_a1(a) {
        return Some(match b.and_then(ref_a1) {
            Some(q) => (p, q, 3),
            None => (p, p, 1),
        });
    }
    let b = b?;
    if let (Some(p), Some(q)) = (col_a1(a), col_a1(b)) {
        return Some(((p.0, p.1, 0, true), (q.0, q.1, MAX_FILAS - 1, true), 3));
    }
    let (p, q) = (fila_a1(a)?, fila_a1(b)?);
    Some(((0, true, p.0, p.1), (MAX_COLS - 1, true, q.0, q.1), 3))
}

fn sin_prefijo(n: &str) -> String {
    let mut n = n;
    while let Some(r) = n.strip_prefix("_xlfn.").or(n.strip_prefix("_xlws.")) {
        n = r;
    }
    n.to_ascii_uppercase()
}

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
            // Each chained operator is one more level when evaluating.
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
        if self.prof > 64 {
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
    fn constante(&mut self) -> Option<Valor> {
        let neg = self.toma("-").is_some();
        let v = match self.v.get(self.i)? {
            Ficha::Num(n) => Valor::Num(n.parse::<f64>().ok()? * if neg { -1. } else { 1. }),
            _ if neg => return None,
            Ficha::Cadena(s) => cadena(s)?,
            Ficha::Ident(t) if t.eq_ignore_ascii_case("TRUE") => Valor::Log(true),
            Ficha::Ident(t) if t.eq_ignore_ascii_case("FALSE") => Valor::Log(false),
            _ => return None,
        };
        self.i += 1;
        Some(v)
    }
    fn atomo(&mut self) -> Option<Expr> {
        if let Some((a, b, n)) = leer_ref(&self.v, self.i).filter(|r| self.v.get(self.i + r.2) != Some(&Ficha::Op("(".into()))) {
            self.i += n;
            return Some(Expr::R(Refe { hoja: None, a, b }));
        }
        let f = self.v.get(self.i)?.clone();
        self.i += 1;
        Some(match f {
            Ficha::Num(n) => Expr::V(Valor::Num(n.parse().ok()?)),
            Ficha::Cadena(s) => Expr::V(cadena(&s)?),
            Ficha::Error(e) => {
                let e = e.to_ascii_uppercase();
                Expr::V(Valor::Error(crate::ERRORES.iter().position(|x| x.0 == e)? as u8))
            }
            Ficha::Op(o) if o == "(" => {
                let e = self.nivel(0)?;
                self.toma(")")?;
                e
            }
            Ficha::Op(o) if o == "{" => {
                let mut m = vec![vec![]];
                loop {
                    let c = self.constante()?;
                    m.last_mut()?.push(c);
                    if self.toma(",").is_some() {
                        continue;
                    }
                    if self.toma(";").is_none() {
                        break;
                    }
                    m.push(vec![]);
                }
                self.toma("}")?;
                let n = m[0].len();
                if m.iter().any(|f| f.len() != n) {
                    return None;
                }
                Expr::Matriz(m)
            }
            Ficha::Op(_) => return None,
            Ficha::Ident(t) if t.ends_with('!') => {
                // Another workbook, or several sheets at once.
                if t.contains(['[', ':']) {
                    return None;
                }
                if matches!(self.v.get(self.i), Some(Ficha::Error(_))) {
                    self.i += 1;
                    return Some(Expr::V(Valor::Error(crate::evaluar::REF)));
                }
                let (a, b, n) = leer_ref(&self.v, self.i)?;
                self.i += n;
                Expr::R(Refe { hoja: Some(nombre_hoja(&t).into()), a, b })
            }
            Ficha::Ident(t) => {
                if self.toma("(").is_some() {
                    let mut a = vec![];
                    if self.toma(")").is_none() {
                        loop {
                            // An empty argument counts: SI(A1;;3).
                            a.push(if matches!(self.op(), Some("," | ")")) { Expr::V(Valor::Vacio) } else { self.nivel(0)? });
                            if self.toma(",").is_none() {
                                break;
                            }
                        }
                        self.toma(")")?;
                    }
                    return Some(Expr::F(sin_prefijo(&t), a));
                }
                match t.to_ascii_uppercase().as_str() {
                    "TRUE" => Expr::V(Valor::Log(true)),
                    "FALSE" => Expr::V(Valor::Log(false)),
                    _ => Expr::Nombre(t),
                }
            }
        })
    }
}
fn cadena(s: &str) -> Option<Valor> {
    (s.len() > 1 && s.ends_with('"')).then(|| Valor::Txt(s[1..s.len() - 1].replace("\"\"", "\"")))
}

/// Only the grammar: it may contain functions that cannot be computed.
pub fn analizar(f: &str) -> Option<Expr> {
    if f.chars().take(MAX_FORMULA + 1).count() > MAX_FORMULA {
        return None;
    }
    let v = fichas(f.trim_start_matches('='))
        .into_iter()
        .filter(|x| !matches!(x, Ficha::Op(o) if o.trim().is_empty()))
        .collect();
    let mut a = Analizador { v, i: 0, prof: 0, ops: 0 };
    let e = a.nivel(0)?;
    (a.i == a.v.len()).then_some(e)
}

/// Functions that return a reference.
pub(crate) fn da_ref(e: &Expr) -> bool {
    matches!(e, Expr::F(n, _) if matches!(n.as_str(), "INDEX" | "OFFSET" | "INDIRECT"))
}
/// A range where a single value goes is an array formula: it cannot be computed.
fn valida(e: &Expr, matriz: bool) -> bool {
    match e {
        Expr::V(_) | Expr::Nombre(_) => true,
        Expr::R(r) => matriz || r.a == r.b,
        Expr::Matriz(_) => matriz,
        Expr::Neg(a) | Expr::Pct(a) => valida(a, matriz),
        Expr::Bin(_, a, b) => valida(a, matriz) && valida(b, matriz),
        Expr::F(n, a) => {
            let Some((min, max, tipo)) = firma(n).filter(|f| f.2 != 'x') else { return false };
            let solo_ref = matches!(n.as_str(), "ROW" | "COLUMN" | "ISFORMULA" | "COUNTBLANK" | "OFFSET");
            let pares = matches!(n.as_str(), "COUNTIF" | "COUNTIFS" | "SUMIF" | "SUMIFS" | "AVERAGEIF" | "AVERAGEIFS" | "MAXIFS" | "MINIFS");
            (min..=max).contains(&a.len())
                && a.iter().enumerate().all(|(i, x)| {
                    let rango = match tipo {
                        'r' | 'm' => true,
                        'e' => false,
                        d => i < d.to_digit(10).unwrap_or(0) as usize,
                    };
                    let es_ref = matches!(x, Expr::R(_) | Expr::Nombre(_)) || da_ref(x);
                    if (solo_ref && i == 0 || pares && i == 0) && !es_ref {
                        return false;
                    }
                    match x {
                        Expr::R(_) | Expr::Matriz(_) if rango => true,
                        _ => valida(x, tipo == 'm' || matriz),
                    }
                })
        }
    }
}

/// `None` if it uses something that cannot be computed.
pub fn compilar(f: &str) -> Option<Expr> {
    analizar(f).filter(|e| valida(e, false))
}
/// For an array formula ({=…} in Excel), where ranges operate cell by cell.
pub fn compilar_matriz(f: &str) -> Option<Expr> {
    analizar(f).filter(|e| valida(e, true))
}

/// Cells a formula depends on, even if it cannot be computed.
#[derive(Default, Debug, PartialEq)]
pub struct Deps {
    pub(crate) rangos: Vec<(usize, Esq, Esq)>,
    /// Uses something that changes from one row to another without being a relative reference.
    pub(crate) fila: bool,
    /// Cannot be known: it depends on any change.
    pub siempre: bool,
}
pub(crate) fn caja(a: &Esq, b: &Esq) -> Rango {
    Rango { f0: a.2.min(b.2), c0: a.0.min(b.0), f1: a.2.max(b.2), c1: a.0.max(b.0) }
}
/// Token of a simple formula, borrowed from its text.
#[derive(Clone, Copy, PartialEq)]
enum Pieza<'a> {
    Ident(&'a str),
    Num(&'a str),
    Op(u8),
}
/// The tokens of a formula made only of references on its own sheet, numbers, operators and
/// functions, without allocating; `None` for anything else (text, names, other sheets...).
/// Tokens follow `funciones::fichas`, so `dependencias` finds the same.
fn piezas(f: &str) -> Option<Vec<Pieza<'_>>> {
    let b = f.as_bytes();
    let mut v = Vec::with_capacity(8);
    let mut i = 0;
    while i < b.len() {
        let ini = i;
        let x = b[i];
        if x.is_ascii_digit() || x == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()) {
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            if matches!(b.get(i), Some(b'E' | b'e')) {
                let s = matches!(b.get(i + 1), Some(b'+' | b'-')) as usize;
                if b.get(i + 1 + s).is_some_and(|d| d.is_ascii_digit()) {
                    i += 1 + s;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            v.push(Pieza::Num(&f[ini..i]));
        } else if x.is_ascii_alphabetic() || matches!(x, b'_' | b'$' | b'\\') {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'_' | b'$' | b'.' | b'\\')) {
                i += 1;
            }
            if matches!(b.get(i), Some(b'[' | b'!')) {
                return None;
            }
            v.push(Pieza::Ident(&f[ini..i]));
        } else if x.is_ascii() && !matches!(x, b'"' | b'\'' | b'#' | b'[' | b']' | b'{' | b'}' | b'!' | b'@') && !x.is_ascii_alphanumeric() {
            i += 1;
            if !x.is_ascii_whitespace() {
                v.push(Pieza::Op(x));
            }
        } else {
            return None;
        }
    }
    Some(v)
}
/// `dependencias` for simple formulas, which are most of them, at a fraction of the cost.
fn dependencias_simples(hoja: usize, f: &str, d: &mut Deps) -> Option<()> {
    let v = piezas(f)?;
    fn texto<'a>(p: Option<&Pieza<'a>>) -> Option<&'a str> {
        match p {
            Some(Pieza::Ident(t) | Pieza::Num(t)) => Some(t),
            _ => None,
        }
    }
    let mut rangos = vec![];
    let mut i = 0;
    while i < v.len() {
        if let Pieza::Ident(t) = v[i] {
            if v.get(i + 1) == Some(&Pieza::Op(b'(')) {
                if matches!(sin_prefijo(t).as_str(), "OFFSET" | "INDIRECT" | "CELL" | "GETPIVOTDATA") {
                    return None;
                }
                i += 1;
                continue;
            }
        }
        let Some(a) = texto(v.get(i)) else {
            i += 1;
            continue;
        };
        let b = texto(v.get(i + 2)).filter(|_| v.get(i + 1) == Some(&Pieza::Op(b':')));
        if let Some(p) = ref_a1(a) {
            match b.and_then(ref_a1) {
                Some(q) => (rangos.push((hoja, p, q)), i += 3),
                None => (rangos.push((hoja, p, p)), i += 1),
            };
        } else if let Some((p, q)) = b.and_then(|b| Some((col_a1(a)?, col_a1(b)?))) {
            rangos.push((hoja, (p.0, p.1, 0, true), (q.0, q.1, MAX_FILAS - 1, true)));
            i += 3;
        } else if let Some((p, q)) = b.and_then(|b| Some((fila_a1(a)?, fila_a1(b)?))) {
            rangos.push((hoja, (0, true, p.0, p.1), (MAX_COLS - 1, true, q.0, q.1)));
            i += 3;
        } else if matches!(v[i], Pieza::Num(_)) {
            i += 1;
        } else {
            // A name, TRUE, a table...: the full analysis knows.
            return None;
        }
    }
    d.rangos.extend(rangos);
    Some(())
}

pub fn dependencias(l: &Libro, hoja: usize, celda: (u32, u32), f: &str, prof: usize, d: &mut Deps) {
    if dependencias_simples(hoja, f, d).is_none() {
        dependencias_todas(l, hoja, celda, f, prof, d);
    }
}
fn dependencias_todas(l: &Libro, hoja: usize, celda: (u32, u32), f: &str, prof: usize, d: &mut Deps) {
    let v: Vec<Ficha> = fichas(f).into_iter().filter(|x| !matches!(x, Ficha::Op(o) if o.trim().is_empty())).collect();
    let mut i = 0;
    let mut en = Some(hoja);
    while i < v.len() {
        let func = v.get(i + 1) == Some(&Ficha::Op("(".into()));
        if let Ficha::Ident(t) = &v[i] {
            if t.ends_with('!') {
                let n = nombre_hoja(t);
                d.siempre |= i > 0 && v[i - 1] == Ficha::Op(":".into()) || n.contains(':');
                en = l.indice_hoja(&n);
                i += 1;
                continue;
            }
            if func {
                d.siempre |= matches!(sin_prefijo(t).as_str(), "OFFSET" | "INDIRECT" | "CELL" | "GETPIVOTDATA");
                i += 1;
                continue;
            }
        }
        if let Some((a, b, n)) = leer_ref(&v, i) {
            if let Some(h) = en {
                d.rangos.push((h, a, b));
            }
            i += n;
        } else {
            if let Ficha::Ident(t) = &v[i] {
                if let Some((h, r)) = l.ref_tabla(t, hoja, celda) {
                    d.rangos.push((h, (r.c0, true, r.f0, true), (r.c1, true, r.f1, true)));
                    d.fila |= t.contains("This Row");
                } else if t.contains('[') {
                    d.siempre = true;
                } else if let Some(n) = l.nombre(t, hoja).filter(|_| prof < 8) {
                    dependencias(l, hoja, celda, &n.formula, prof + 1, d);
                }
            }
            i += 1;
        }
        en = Some(hoja);
    }
}

#[cfg(test)]
mod pruebas_dependencias {
    use super::*;
    #[test]
    fn simples_como_todas() {
        let l = Libro::default();
        let casos = [
            "A1*2+1", "SUM(A1:B5)", "$A$1+B$2*$C3", "SUM(A:A)", "SUM($B:C)", "SUM(1:3)", "SUM($2:$2)", "A1:B2:C3", "1.5E+3+A1", ".5*B2",
            "ROUND(A1, 2)", "IF(A1<=3,B1,C1)", "A1 : B2", "_xlfn.STDEV.S(A1:A9)", "LOG10(A1)", "-A1%", "MAX( A1 , B2 )", "A1^2&B1", "IV1+XFD3",
            "SUM(A1:A3)+1:2", "A1:", ":A1", "",
        ];
        for f in casos {
            let (mut a, mut b) = (Deps::default(), Deps::default());
            assert!(dependencias_simples(0, f, &mut a).is_some(), "{f}");
            dependencias_todas(&l, 0, (0, 0), f, 0, &mut b);
            assert_eq!((a.rangos, a.fila, a.siempre), (b.rangos, b.fila, b.siempre), "{f}");
        }
        for f in ["Hoja2!A1", "'Mi hoja'!A1", "\"a\"&A1", "Tabla1[Col]", "OFFSET(A1,1,1)", "INDIRECT(\"A1\")", "TRUE", "precio*2", "#REF!+1", "{1,2}", "Ñ1", "A1:precio", "ZZZZ1", "A0", "A"] {
            assert!(dependencias_simples(0, f, &mut Deps::default()).is_none(), "{f}");
        }
    }
}
