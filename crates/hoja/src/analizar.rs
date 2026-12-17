//! De texto de fórmula (en inglés, como en el archivo) a expresión.
use crate::evaluar::Valor;
use crate::funciones::{fichas, ref_a1, Ficha};
use crate::{Libro, Rango, MAX_COLS, MAX_FILAS};

const MAX_FORMULA: usize = 8_192;

/// Esquina de una referencia: columna, fija, fila, fija.
pub(crate) type Esq = (u32, bool, u32, bool);
#[derive(Clone, Debug, PartialEq)]
pub struct Refe {
    /// Nombre de la hoja; sin él, la de la fórmula.
    pub(crate) hoja: Option<Box<str>>,
    pub(crate) a: Esq,
    pub(crate) b: Esq,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    V(Valor),
    R(Refe),
    /// Nombre definido o referencia a tabla.
    Nombre(String),
    Neg(Box<Expr>),
    Pct(Box<Expr>),
    Bin(String, Box<Expr>, Box<Expr>),
    F(String, Vec<Expr>),
    Matriz(Vec<Vec<Valor>>),
}

/// Mínimo y máximo de argumentos, y cuáles admiten rangos: `e` ninguno, `r` todos, `m` también
/// operaciones entre rangos, una cifra los primeros. Con `x`, Oficina no la calcula.
const FIRMAS: &str = "SUM 1 255 r|AVERAGE 1 255 r|COUNT 1 255 r|COUNTA 1 255 r|COUNTBLANK 1 1 r|COUNTIF 2 2 1|COUNTIFS 2 254 r|SUMIF 2 3 r|SUMIFS 3 255 r|AVERAGEIF 2 3 r|AVERAGEIFS 3 255 r|IF 2 3 e|IFS 2 254 e|IFERROR 2 2 e|IFNA 2 2 e|AND 1 255 r|OR 1 255 r|NOT 1 1 e|XOR 1 255 r|TRUE 0 0 e|FALSE 0 0 e|SWITCH 3 254 e|VLOOKUP 3 4 r|HLOOKUP 3 4 r|XLOOKUP 3 6 r|XMATCH 2 4 r|LOOKUP 2 3 r|INDEX 2 4 r|MATCH 2 3 r|OFFSET 3 5 r|INDIRECT 1 2 e|CHOOSE 2 255 e|ROW 0 1 r|ROWS 1 1 r|COLUMN 0 1 r|COLUMNS 1 1 r|ADDRESS 2 5 e|HYPERLINK 1 2 e|TRANSPOSE 1 1 x|FILTER 2 3 x|SORT 1 4 x|SORTBY 2 255 x|UNIQUE 1 3 x|SEQUENCE 1 4 x|ROUND 2 2 e|ROUNDUP 2 2 e|ROUNDDOWN 2 2 e|MROUND 2 2 e|INT 1 1 e|TRUNC 1 2 e|MOD 2 2 e|QUOTIENT 2 2 e|POWER 2 2 e|SQRT 1 1 e|EXP 1 1 e|LN 1 1 e|LOG 1 2 e|LOG10 1 1 e|PI 0 0 e|PRODUCT 1 255 r|SUMSQ 1 255 r|SUMPRODUCT 1 255 m|SUBTOTAL 2 255 r|AGGREGATE 3 255 x|CEILING 2 2 e|FLOOR 2 2 e|CEILING.MATH 1 3 e|FLOOR.MATH 1 3 e|RAND 0 0 e|RANDBETWEEN 2 2 e|SIGN 1 1 e|ABS 1 1 e|EVEN 1 1 e|ODD 1 1 e|FACT 1 1 e|COMBIN 2 2 e|GCD 1 255 r|LCM 1 255 r|SIN 1 1 e|COS 1 1 e|TAN 1 1 e|ASIN 1 1 e|ACOS 1 1 e|ATAN 1 1 e|ATAN2 2 2 e|RADIANS 1 1 e|DEGREES 1 1 e|MAX 1 255 r|MIN 1 255 r|LARGE 2 2 1|SMALL 2 2 1|RANK 2 3 r|RANK.EQ 2 3 r|MEDIAN 1 255 r|MODE 1 255 r|MODE.SNGL 1 255 r|STDEV 1 255 r|STDEV.S 1 255 r|STDEV.P 1 255 r|STDEVP 1 255 r|VAR 1 255 r|VAR.S 1 255 r|VAR.P 1 255 r|VARP 1 255 r|PERCENTILE 2 2 1|PERCENTILE.INC 2 2 1|QUARTILE 2 2 1|QUARTILE.INC 2 2 1|MAXIFS 3 255 r|MINIFS 3 255 r|CORREL 2 2 r|FREQUENCY 2 2 x|FORECAST 3 3 r|TREND 1 4 x|SLOPE 2 2 r|INTERCEPT 2 2 r|DATE 3 3 e|DATEVALUE 1 1 e|DAY 1 1 e|DAYS 2 2 e|DAYS360 2 3 e|MONTH 1 1 e|YEAR 1 1 e|TODAY 0 0 e|NOW 0 0 e|HOUR 1 1 e|MINUTE 1 1 e|SECOND 1 1 e|TIME 3 3 e|TIMEVALUE 1 1 e|WEEKDAY 1 2 e|WEEKNUM 1 2 e|ISOWEEKNUM 1 1 e|EDATE 2 2 e|EOMONTH 2 2 e|NETWORKDAYS 2 3 r|WORKDAY 2 3 r|DATEDIF 3 3 e|YEARFRAC 2 3 e|LEFT 1 2 e|RIGHT 1 2 e|MID 3 3 e|LEN 1 1 e|FIND 2 3 e|SEARCH 2 3 e|REPLACE 4 4 e|SUBSTITUTE 3 4 e|UPPER 1 1 e|LOWER 1 1 e|PROPER 1 1 e|TRIM 1 1 e|CLEAN 1 1 e|CONCATENATE 1 255 e|CONCAT 1 255 r|TEXTJOIN 3 252 r|TEXT 2 2 e|VALUE 1 1 e|REPT 2 2 e|CHAR 1 1 e|CODE 1 1 e|EXACT 2 2 e|FIXED 1 3 e|DOLLAR 1 2 x|ISBLANK 1 1 e|ISERROR 1 1 e|ISERR 1 1 e|ISNA 1 1 e|ISNUMBER 1 1 e|ISTEXT 1 1 e|ISNONTEXT 1 1 e|ISLOGICAL 1 1 e|ISREF 1 1 x|ISFORMULA 1 1 r|ISEVEN 1 1 e|ISODD 1 1 e|NA 0 0 e|N 1 1 e|T 1 1 e|TYPE 1 1 x|CELL 1 2 x|ERROR.TYPE 1 1 e|PMT 3 5 e|IPMT 4 6 e|PPMT 4 6 e|FV 3 5 e|PV 3 5 e|NPER 3 5 e|RATE 3 6 e|NPV 2 255 r|IRR 1 2 1|XNPV 3 3 x|XIRR 2 3 x|EFFECT 2 2 e|NOMINAL 2 2 e|CONVERT 3 3 x|DSUM 3 3 x|DCOUNT 3 3 x|GETPIVOTDATA 2 254 x|LET 3 253 x|LAMBDA 1 254 x";

/// Mínimo, máximo y tipo de argumentos.
pub(crate) fn firma(n: &str) -> Option<(usize, usize, char)> {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static M: OnceLock<HashMap<&str, (usize, usize, char)>> = OnceLock::new();
    M.get_or_init(|| {
        FIRMAS
            .split('|')
            .filter_map(|l| {
                let mut p = l.split(' ');
                Some((p.next()?, (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.chars().next()?)))
            })
            .collect()
    })
    .get(n)
    .copied()
}

struct Analizador {
    v: Vec<Ficha>,
    i: usize,
    prof: usize,
    ops: usize,
}

/// `$A` o `A`: columna y si es fija.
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
/// Quita las comillas y el `!` de un nombre de hoja.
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
/// Referencia que empieza en la ficha `i`, y cuántas fichas ocupa (sin contar la hoja).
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
                // Otro libro, o varias hojas a la vez.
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
                            // Un argumento vacío cuenta: SI(A1;;3).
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

/// Solo la gramática: puede tener funciones que no se saben calcular.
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

/// Funciones que devuelven una referencia.
pub(crate) fn da_ref(e: &Expr) -> bool {
    matches!(e, Expr::F(n, _) if matches!(n.as_str(), "INDEX" | "OFFSET" | "INDIRECT"))
}
/// Un rango donde va un solo valor es una fórmula matricial: no se sabe calcular.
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
                        _ => valida(x, tipo == 'm' || matriz && tipo == 'e'),
                    }
                })
        }
    }
}

/// `None` si usa algo que no se sabe calcular.
pub fn compilar(f: &str) -> Option<Expr> {
    analizar(f).filter(|e| valida(e, false))
}

/// Celdas de las que depende una fórmula, aunque no se sepa calcular.
#[derive(Default, Debug, PartialEq)]
pub struct Deps {
    pub(crate) rangos: Vec<(usize, Esq, Esq)>,
    /// Usa algo que cambia de una fila a otra sin ser una referencia relativa.
    pub(crate) fila: bool,
    /// No se puede saber: depende de cualquier cambio.
    pub siempre: bool,
}
pub(crate) fn caja(a: &Esq, b: &Esq) -> Rango {
    Rango { f0: a.2.min(b.2), c0: a.0.min(b.0), f1: a.2.max(b.2), c1: a.0.max(b.0) }
}
pub fn dependencias(l: &Libro, hoja: usize, celda: (u32, u32), f: &str, prof: usize, d: &mut Deps) {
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
