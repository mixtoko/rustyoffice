//! Formulas as the locale shows and types them (`=SUMA(A1;1,5)` or `=SUM(A1,1.5)`),
//! to and from the file's canonical form, and moving references.
use crate::{letras, MAX_COLS, MAX_FILAS};

use crate::catalogo::{por_ingles, por_nombre, sin_tildes};
use ooxml::regional::{actual, Convenciones};

/// Name of a function of the file as the locale writes it.
fn nombre(n: &str, cv: &Convenciones) -> String {
    let mut n = n;
    while let Some(r) = n.strip_prefix("_xlfn.").or(n.strip_prefix("_xlws.")) {
        n = r;
    }
    let u = n.to_ascii_uppercase();
    match por_ingles(&u) {
        Some(f) if !cv.ingles => f.espanol.to_string(),
        _ => u,
    }
}
/// The message in the locale's language: the app shows it as it comes.
fn msj(cv: &Convenciones, es: String, en: String) -> String {
    if cv.ingles { en } else { es }
}
/// Error name as the locale writes it (`#N/D` or `#N/A`), from its index.
pub fn error_local(i: usize) -> &'static str {
    crate::ERRORES.get(i).map_or("#¿?", |e| if actual().ingles { e.0 } else { e.1 })
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Ficha {
    /// Texto entre comillas dobles, con ellas.
    Cadena(String),
    /// Identificador, referencia o hoja entrecomillada (incluye `!`).
    Ident(String),
    Num(String),
    Error(String),
    Op(String),
}

pub(crate) fn fichas(f: &str) -> Vec<Ficha> {
    let c: Vec<char> = f.chars().collect();
    let mut v = vec![];
    let mut i = 0;
    while i < c.len() {
        let ini = i;
        let hasta = |i: usize| c[ini..i.min(c.len())].iter().collect::<String>();
        match c[i] {
            q @ ('"' | '\'') => {
                i += 1;
                while i < c.len() {
                    if c[i] == q {
                        if c.get(i + 1) == Some(&q) {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    i += 1;
                }
                i = (i + 1).min(c.len());
                if q == '\'' && c.get(i) == Some(&'!') {
                    i += 1;
                }
                let t = hasta(i);
                v.push(if q == '"' { Ficha::Cadena(t) } else { Ficha::Ident(t) });
            }
            '#' => {
                while i < c.len() && (c[i].is_ascii_alphanumeric() || matches!(c[i], '#' | '/')) {
                    i += 1;
                }
                if matches!(c.get(i), Some('!' | '?')) {
                    i += 1;
                }
                v.push(Ficha::Error(hasta(i)));
            }
            x if x.is_ascii_digit() || x == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit()) => {
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                if matches!(c.get(i), Some('E' | 'e')) {
                    let s = matches!(c.get(i + 1), Some('+' | '-')) as usize;
                    if c.get(i + 1 + s).is_some_and(|d| d.is_ascii_digit()) {
                        i += 1 + s;
                        while i < c.len() && c[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                }
                v.push(Ficha::Num(hasta(i)));
            }
            x if x.is_alphabetic() || matches!(x, '_' | '$' | '\\' | '[') => {
                while i < c.len() {
                    if c[i] == '[' {
                        let mut p = 0;
                        while i < c.len() {
                            p += (c[i] == '[') as i32 - (c[i] == ']') as i32;
                            i += 1;
                            if p == 0 {
                                break;
                            }
                        }
                    } else if c[i].is_alphanumeric() || matches!(c[i], '_' | '$' | '.' | '\\') {
                        i += 1;
                    } else if c[i] == '!' {
                        i += 1;
                        break;
                    } else {
                        break;
                    }
                }
                v.push(Ficha::Ident(hasta(i)));
            }
            x => {
                i += 1;
                if matches!((x, c.get(i)), ('<', Some('=' | '>')) | ('>', Some('='))) {
                    i += 1;
                }
                v.push(Ficha::Op(hasta(i)));
            }
        }
    }
    v
}

/// Old name of [`a_local`]: it follows the locale too.
pub fn a_espanol(f: &str) -> String {
    a_local(f)
}
/// A formula of the file (without `=`) as the locale shows it.
pub fn a_local(f: &str) -> String {
    a_regional(f, actual())
}
/// A formula of the file as those conventions show it.
pub fn a_regional(f: &str, cv: &Convenciones) -> String {
    let v = fichas(f);
    let mut o = String::with_capacity(f.len() + 8);
    let mut llaves = 0;
    for (i, x) in v.iter().enumerate() {
        match x {
            Ficha::Cadena(t) => o.push_str(t),
            Ficha::Num(n) if cv.decimal != '.' => o.push_str(&n.replace('.', cv.decimal.encode_utf8(&mut [0; 4]))),
            Ficha::Num(n) => o.push_str(n),
            Ficha::Error(e) => {
                let u = e.to_ascii_uppercase();
                o.push_str(crate::ERRORES.iter().find(|x| x.0 == u).map_or(e, |x| if cv.ingles { x.0 } else { x.1 }))
            }
            Ficha::Ident(t) => {
                let func = v.get(i + 1) == Some(&Ficha::Op("(".into()));
                let u = t.to_ascii_uppercase();
                if let Some(x) = t.get(6..).filter(|_| u.starts_with("_XLPM.")) {
                    o.push_str(x);
                } else if func {
                    o.push_str(&nombre(t, cv));
                } else if u == "TRUE" || u == "FALSE" {
                    o.push_str(if u == "TRUE" { cv.verdadero } else { cv.falso });
                } else {
                    o.push_str(t);
                }
            }
            Ficha::Op(p) => match p.as_str() {
                "{" => {
                    llaves += 1;
                    o.push('{');
                }
                "}" => {
                    llaves -= 1;
                    o.push('}');
                }
                "," => o.push(if llaves > 0 { cv.columna } else { cv.separador }),
                p => o.push_str(p),
            },
        }
    }
    o
}

/// Old name of [`de_local`]: it follows the locale too.
pub fn a_ingles(f: &str) -> Result<String, String> {
    de_local(f)
}
/// What the user types, in the locale's conventions, as the file writes it.
pub fn de_local(f: &str) -> Result<String, String> {
    de_regional(f, actual())
}
/// What the user types with those conventions, as the file writes it.
pub fn de_regional(f: &str, cv: &Convenciones) -> Result<String, String> {
    let coma_decimal = cv.decimal == ',';
    let mut t = String::with_capacity(f.len());
    let c: Vec<char> = f.trim().trim_start_matches('=').chars().collect();
    let (mut q, mut llaves, mut corchetes) = (None, 0, 0);
    let mut i = 0;
    // Primero la puntuación; los nombres, después.
    while i < c.len() {
        let x = c[i];
        if let Some(y) = q {
            if x == y {
                q = None;
            }
            t.push(x);
            i += 1;
            continue;
        }
        if corchetes > 0 {
            corchetes += (x == '[') as i32 - (x == ']') as i32;
            t.push(x);
            i += 1;
            continue;
        }
        if x == '#' {
            let resto: String = c[i..].iter().take(20).collect::<String>().to_uppercase();
            if let Some(e) = crate::ERRORES.iter().find(|e| resto.starts_with(e.1) || resto.starts_with(e.0)) {
                t.push_str(e.0);
                i += if resto.starts_with(e.1) { e.1 } else { e.0 }.chars().count();
                continue;
            }
        }
        match x {
            '"' | '\'' => {
                q = Some(x);
                t.push(x);
            }
            '{' => {
                llaves += 1;
                t.push(x);
            }
            '}' => {
                llaves -= 1;
                t.push(x);
            }
            '[' => {
                corchetes = 1;
                t.push(x);
            }
            '\\' if llaves > 0 => t.push(','),
            ';' => t.push(if llaves > 0 { ';' } else { ',' }),
            ',' if coma_decimal => {
                // Decimal solo si lo de antes es un número suelto: «SUMA(A1,5)» no lo es.
                let cifras = t.len() - t.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                let previo = t[..t.len() - cifras].chars().next_back();
                let suelto = !previo.is_some_and(|p| p.is_alphanumeric() || matches!(p, '$' | '_' | '.' | ':'));
                let sigue = c.get(i + 1).is_some_and(|d| d.is_ascii_digit());
                t.push(if suelto && sigue { '.' } else { ',' });
            }
            '“' | '”' => t.push('"'),
            '\n' | '\t' | '\r' => t.push(' '),
            x => t.push(x),
        }
        i += 1;
    }
    if q.is_some() {
        return Err(msj(cv, "falta cerrar unas comillas".into(), "a quotation mark is not closed".into()));
    }
    let v = fichas(&t);
    let params = parametros_let(&v);
    let mut o = String::new();
    for (i, x) in v.iter().enumerate() {
        match x {
            Ficha::Ident(n) => {
                let func = v.get(i + 1) == Some(&Ficha::Op("(".into()));
                let u = n.to_uppercase();
                if func {
                    // Con o sin tilde: ÍNDICE también vale; y también el nombre en inglés.
                    let Some(f) = por_nombre(&u, cv) else {
                        if u.starts_with("_XLFN.") {
                            o.push_str(n);
                            continue;
                        }
                        return Err(msj(cv, format!("no existe la función {u}"), format!("there is no function called {u}")));
                    };
                    if !f.calculable() && f.ingles == "LAMBDA" {
                        return Err(msj(cv, format!("{u} todavía no se puede escribir en RustyOffice"), format!("{u} cannot be typed in RustyOffice yet")));
                    }
                    o.push_str(f.prefijo);
                    o.push_str(f.ingles);
                } else if params.contains(&u) {
                    o.push_str("_xlpm.");
                    o.push_str(n);
                } else if u == cv.verdadero || u == cv.falso || u == "TRUE" || u == "FALSE" {
                    o.push_str(if u == cv.falso || u == "FALSE" { "FALSE" } else { "TRUE" });
                } else if crate::analizar::leer_ref(&v, i).is_some() || ref_a1(n).is_some() {
                    o.push_str(&u);
                } else if i > 0 && crate::analizar::leer_ref(&v, i.saturating_sub(2)).is_some_and(|r| r.2 == 3) {
                    o.push_str(&u);
                } else {
                    o.push_str(n);
                }
            }
            Ficha::Cadena(t) | Ficha::Num(t) | Ficha::Error(t) | Ficha::Op(t) => o.push_str(t),
        }
    }
    // Los paréntesis que faltan al final se cierran solos, como en Excel.
    let abiertos = fichas(&o).iter().fold(0i32, |n, x| match x {
        Ficha::Op(p) if p == "(" => n + 1,
        Ficha::Op(p) if p == ")" => n - 1,
        _ => n,
    });
    if (1..60).contains(&abiertos) {
        o.push_str(&")".repeat(abiertos as usize));
    }
    let e = crate::analizar::analizar(&o).ok_or_else(|| msj(cv, "la fórmula no está bien escrita".into(), "the formula is not well formed".into()))?;
    argumentos(&e, cv)?;
    Ok(o)
}
/// Nombres que da LET, que en el archivo llevan `_xlpm.` delante.
fn parametros_let(v: &[Ficha]) -> Vec<String> {
    let mut r = vec![];
    // Por cada LET abierto: profundidad de sus paréntesis y argumento en curso.
    let mut pila: Vec<(usize, usize)> = vec![];
    let mut prof = 0;
    for (i, x) in v.iter().enumerate() {
        match x {
            Ficha::Op(o) if o == "(" => {
                prof += 1;
                if let Some(Ficha::Ident(t)) = i.checked_sub(1).and_then(|k| v.get(k)) {
                    let u = t.to_ascii_uppercase();
                    if u == "LET" || u.ends_with(".LET") {
                        pila.push((prof, 0));
                    }
                }
            }
            Ficha::Op(o) if o == ")" => {
                if pila.last().is_some_and(|p| p.0 == prof) {
                    pila.pop();
                }
                prof = prof.saturating_sub(1);
            }
            Ficha::Op(o) if o == "," || o == ";" => {
                if let Some(p) = pila.last_mut().filter(|p| p.0 == prof) {
                    p.1 += 1;
                }
            }
            Ficha::Ident(t) if pila.last().is_some_and(|p| p.0 == prof && p.1 % 2 == 0) && matches!(v.get(i + 1), Some(Ficha::Op(o)) if o == "," || o == ";") => {
                r.push(t.to_uppercase().trim_start_matches("_XLPM.").to_string());
            }
            _ => {}
        }
    }
    r
}
/// Excel da por dañado un archivo con un número imposible de argumentos.
fn argumentos(e: &crate::analizar::Expr, cv: &Convenciones) -> Result<(), String> {
    use crate::analizar::Expr::*;
    match e {
        Neg(a) | Pct(a) => argumentos(a, cv),
        Bin(_, a, b) => argumentos(a, cv).and(argumentos(b, cv)),
        F(n, a) => {
            if let Some((min, max, _)) = crate::analizar::firma(n) {
                if !(min..=max).contains(&a.len()) {
                    let (n, pocos) = (nombre(n, cv), a.len() < min);
                    return Err(msj(cv, format!("{n} tiene {} argumentos", if pocos { "pocos" } else { "demasiados" }), format!("{n} has too {} arguments", if pocos { "few" } else { "many" })));
                }
            }
            a.iter().try_for_each(|x| argumentos(x, cv))
        }
        _ => Ok(()),
    }
}
/// Names (as the locale writes them) of the functions that start like this, to complete while typing.
pub fn que_empiezan(p: &str) -> Vec<String> {
    let p = sin_tildes(p);
    let mut v: Vec<String> = crate::catalogo::todas().iter().filter(|f| f.calculable() && sin_tildes(f.nombre()).starts_with(&p)).map(|f| f.nombre().to_string()).collect();
    v.sort_by_key(|x| (x.len(), x.clone()));
    v.truncate(8);
    v
}
/// Formato que conviene al resultado de una fórmula, si es una fecha o una hora.
pub(crate) fn da_fecha(f: &str) -> Option<&'static str> {
    let n = f.split('(').next().unwrap_or("").to_ascii_uppercase();
    match n.as_str() {
        "TODAY" | "DATE" | "EDATE" | "EOMONTH" | "WORKDAY" | "DATEVALUE" => Some("dd/mm/yyyy"),
        "NOW" => Some("dd/mm/yyyy h:mm"),
        "TIME" | "TIMEVALUE" => Some("h:mm"),
        _ => None,
    }
}
/// Nombre de hoja listo para una fórmula, con comillas si las necesita.
pub fn citar_hoja(n: &str) -> String {
    let simple = n.chars().all(|c| c.is_alphanumeric() || c == '_') && n.chars().next().is_some_and(|c| c.is_alphabetic()) && ref_a1(n).is_none() && crate::analizar::col_a1(n).is_none();
    if simple { n.into() } else { format!("'{}'", n.replace('\'', "''")) }
}

/// Referencia A1 con sus marcas `$`: (columna, fija, fila, fija), desde cero.
pub(crate) fn ref_a1(t: &str) -> Option<(u32, bool, u32, bool)> {
    let cf = t.starts_with('$');
    let r = &t[cf as usize..];
    let n = r.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
    if n == 0 || n > 3 {
        return None;
    }
    let ff = r[n..].starts_with('$');
    let d = &r[n + ff as usize..];
    if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // `referencia` skips the `$` itself.
    let (f, c) = crate::referencia(r)?;
    Some((c, cf, f, ff))
}

/// Mueve las referencias relativas, como al copiar la fórmula a otra celda.
pub fn desplazar(f: &str, df: i64, dc: i64) -> String {
    let v = fichas(f);
    let mut o = String::with_capacity(f.len() + 8);
    let mover = |x: u32, d: i64, fijo: bool, max: u32| {
        let y = if fijo { x as i64 } else { x as i64 + d };
        (0..max as i64).contains(&y).then_some(y as u32)
    };
    let mut saltar = 0;
    for (i, x) in v.iter().enumerate() {
        if i < saltar {
            continue;
        }
        // Columnas o filas enteras: `A:B` y `1:3`.
        let suelta = |x: &Ficha| matches!(x, Ficha::Ident(t) if ref_a1(t).is_none()) || matches!(x, Ficha::Num(_));
        if let Some((a, b, 3)) = crate::analizar::leer_ref(&v, i).filter(|r| r.2 == 3 && suelta(x) && suelta(&v[i + 2])) {
            let d = |b: bool| if b { "$" } else { "" };
            let cols = matches!(x, Ficha::Ident(t) if t.trim_start_matches('$').starts_with(|c: char| c.is_ascii_alphabetic()));
            let par = if cols { (mover(a.0, dc, a.1, MAX_COLS), mover(b.0, dc, b.1, MAX_COLS)) } else { (mover(a.2, df, a.3, MAX_FILAS), mover(b.2, df, b.3, MAX_FILAS)) };
            o.push_str(&match par {
                (Some(x), Some(y)) if cols => format!("{}{}:{}{}", d(a.1), letras(x), d(b.1), letras(y)),
                (Some(x), Some(y)) => format!("{}{}:{}{}", d(a.3), x + 1, d(b.3), y + 1),
                _ => "#REF!".into(),
            });
            saltar = i + 3;
            continue;
        }
        match x {
            Ficha::Ident(t) => {
                let func = v.get(i + 1) == Some(&Ficha::Op("(".into()));
                match ref_a1(t).filter(|_| !func) {
                    Some((c, cf, fi, ff)) => {
                        match (mover(c, dc, cf, MAX_COLS), mover(fi, df, ff, MAX_FILAS)) {
                            (Some(c), Some(fi)) => {
                                if cf {
                                    o.push('$');
                                }
                                o.push_str(&letras(c));
                                if ff {
                                    o.push('$');
                                }
                                o.push_str(&(fi + 1).to_string());
                            }
                            _ => o.push_str("#REF!"),
                        }
                    }
                    None => o.push_str(t),
                }
            }
            Ficha::Cadena(t) | Ficha::Num(t) | Ficha::Error(t) | Ficha::Op(t) => o.push_str(t),
        }
    }
    o
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn traduce() {
        assert_eq!(a_espanol("SUM(A1,B2)"), "SUMA(A1;B2)");
        assert_eq!(a_espanol("IF(A1>=1.5,\"a,b\",#N/A)"), "SI(A1>=1,5;\"a,b\";#N/D)");
        assert_eq!(a_espanol("_xlfn.XLOOKUP(1,'Hoja, 1'!A:A,{1,2;3,4})"), "BUSCARX(1;'Hoja, 1'!A:A;{1\\2;3\\4})");
        assert_eq!(a_espanol("Tabla1[[#This Row],[Coste, €]]*TRUE"), "Tabla1[[#This Row],[Coste, €]]*VERDADERO");
        assert_eq!(a_espanol("LOG10(A1)+1E+05"), "LOG10(A1)+1E+05");
    }
    #[test]
    fn mueve() {
        assert_eq!(desplazar("SUM(A:$B)+SUM(1:$2)+SUM(Otra!C:C)+LOG10(A1)", 1, 1), "SUM(B:$B)+SUM(2:$2)+SUM(Otra!D:D)+LOG10(B2)");
        assert_eq!(desplazar("SUM(A:A)", 0, -1), "SUM(#REF!)");
        assert_eq!(desplazar("A1+$B$2+C$3*LOG10(D4)", 1, 2), "C2+$B$2+E$3*LOG10(F5)");
        assert_eq!(desplazar("A1&\"A1\"&'A1'!B1", -1, 0), "#REF!&\"A1\"&'A1'!#REF!");
        assert_eq!(desplazar("SUM(A1:A3)", 1, 0), "SUM(A2:A4)");
    }
    #[test]
    fn no_falla_con_basura() {
        for s in ["", "\"", "'", "[", "#", "ñ(", "{", "1E", "$", "A$", "$$1", "'a''"] {
            a_espanol(s);
            desplazar(s, 1, 1);
        }
    }
}
