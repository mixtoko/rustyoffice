//! Traducción de fórmulas al español y desplazamiento de referencias.
use crate::{letras, MAX_COLS, MAX_FILAS};

const NOMBRES: &str = "SUM SUMA|AVERAGE PROMEDIO|COUNT CONTAR|COUNTA CONTARA|COUNTBLANK CONTAR.BLANCO|COUNTIF CONTAR.SI|COUNTIFS CONTAR.SI.CONJUNTO|SUMIF SUMAR.SI|SUMIFS SUMAR.SI.CONJUNTO|AVERAGEIF PROMEDIO.SI|AVERAGEIFS PROMEDIO.SI.CONJUNTO|IF SI|IFS SI.CONJUNTO|IFERROR SI.ERROR|IFNA SI.ND|AND Y|OR O|NOT NO|XOR XO|TRUE VERDADERO|FALSE FALSO|SWITCH CAMBIAR|VLOOKUP BUSCARV|HLOOKUP BUSCARH|XLOOKUP BUSCARX|XMATCH COINCIDIRX|LOOKUP BUSCAR|INDEX INDICE|MATCH COINCIDIR|OFFSET DESREF|INDIRECT INDIRECTO|CHOOSE ELEGIR|ROW FILA|ROWS FILAS|COLUMN COLUMNA|COLUMNS COLUMNAS|ADDRESS DIRECCION|HYPERLINK HIPERVINCULO|TRANSPOSE TRANSPONER|FILTER FILTRAR|SORT ORDENAR|SORTBY ORDENARPOR|UNIQUE UNICOS|SEQUENCE SECUENCIA|ROUND REDONDEAR|ROUNDUP REDONDEAR.MAS|ROUNDDOWN REDONDEAR.MENOS|MROUND REDOND.MULT|INT ENTERO|TRUNC TRUNCAR|MOD RESIDUO|QUOTIENT COCIENTE|POWER POTENCIA|SQRT RAIZ|PRODUCT PRODUCTO|SUMPRODUCT SUMAPRODUCTO|SUBTOTAL SUBTOTALES|AGGREGATE AGREGAR|CEILING MULTIPLO.SUPERIOR|FLOOR MULTIPLO.INFERIOR|RAND ALEATORIO|RANDBETWEEN ALEATORIO.ENTRE|SIGN SIGNO|EVEN REDONDEA.PAR|ODD REDONDEA.IMPAR|FACT FACT|GCD M.C.D|LCM M.C.M|SIN SENO|ASIN ASENO|RADIANS RADIANES|DEGREES GRADOS|LARGE K.ESIMO.MAYOR|SMALL K.ESIMO.MENOR|RANK JERARQUIA|RANK.EQ JERARQUIA.EQV|MEDIAN MEDIANA|MODE MODA|STDEV DESVEST|STDEV.S DESVEST.M|STDEV.P DESVEST.P|VAR.S VAR.S|PERCENTILE PERCENTIL|QUARTILE CUARTIL|MAXIFS MAX.SI.CONJUNTO|MINIFS MIN.SI.CONJUNTO|CORREL COEF.DE.CORREL|FREQUENCY FRECUENCIA|FORECAST PRONOSTICO|TREND TENDENCIA|SLOPE PENDIENTE|INTERCEPT INTERSECCION.EJE|DATE FECHA|DATEVALUE FECHANUMERO|DAY DIA|DAYS DIAS|MONTH MES|YEAR AÑO|TODAY HOY|NOW AHORA|HOUR HORA|MINUTE MINUTO|SECOND SEGUNDO|TIME NSHORA|TIMEVALUE HORANUMERO|WEEKDAY DIASEM|WEEKNUM NUM.DE.SEMANA|ISOWEEKNUM ISO.NUM.DE.SEMANA|EDATE FECHA.MES|EOMONTH FIN.MES|NETWORKDAYS DIAS.LAB|WORKDAY DIA.LAB|DATEDIF SIFECHA|YEARFRAC FRAC.AÑO|LEFT IZQUIERDA|RIGHT DERECHA|MID EXTRAE|LEN LARGO|FIND ENCONTRAR|SEARCH HALLAR|REPLACE REEMPLAZAR|SUBSTITUTE SUSTITUIR|UPPER MAYUSC|LOWER MINUSC|PROPER NOMPROPIO|TRIM ESPACIOS|CLEAN LIMPIAR|CONCATENATE CONCATENAR|CONCAT CONCAT|TEXTJOIN UNIRCADENAS|TEXT TEXTO|VALUE VALOR|REPT REPETIR|CHAR CARACTER|CODE CODIGO|EXACT IGUAL|FIXED DECIMAL|DOLLAR MONEDA|ISBLANK ESBLANCO|ISERROR ESERROR|ISERR ESERR|ISNA ESNOD|ISNUMBER ESNUMERO|ISTEXT ESTEXTO|ISNONTEXT ESNOTEXTO|ISLOGICAL ESLOGICO|ISREF ESREF|ISFORMULA ESFORMULA|ISEVEN ES.PAR|ISODD ES.IMPAR|NA NOD|TYPE TIPO|CELL CELDA|PMT PAGO|IPMT PAGOINT|PPMT PAGOPRIN|FV VF|PV VA|NPER NPER|RATE TASA|NPV VNA|IRR TIR|XNPV VNA.NO.PER|XIRR TIR.NO.PER|EFFECT INT.EFECTIVO|CONVERT CONVERTIR|DSUM BDSUMA|DCOUNT BDCONTAR|GETPIVOTDATA IMPORTARDATOSDINAMICOS|LET LET|LAMBDA LAMBDA";

fn nombre(n: &str) -> String {
    let n = n.trim_start_matches("_xlfn.").trim_start_matches("_xlws.").trim_start_matches("_xlfn.");
    let u = n.to_ascii_uppercase();
    NOMBRES
        .split('|')
        .filter_map(|p| p.split_once(' '))
        .find(|p| p.0 == u)
        .map_or(u.clone(), |p| p.1.to_string())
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

pub fn a_espanol(f: &str) -> String {
    let v = fichas(f);
    let mut o = String::new();
    let mut llaves = 0;
    for (i, x) in v.iter().enumerate() {
        match x {
            Ficha::Cadena(t) => o.push_str(t),
            Ficha::Num(n) => o.push_str(&n.replace('.', ",")),
            Ficha::Error(e) => {
                let u = e.to_ascii_uppercase();
                o.push_str(crate::ERRORES.iter().find(|x| x.0 == u).map_or(e, |x| x.1))
            }
            Ficha::Ident(t) => {
                let func = v.get(i + 1) == Some(&Ficha::Op("(".into()));
                let u = t.to_ascii_uppercase();
                if func || u == "TRUE" || u == "FALSE" {
                    o.push_str(&nombre(t));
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
                "," => o.push(if llaves > 0 { '\\' } else { ';' }),
                p => o.push_str(p),
            },
        }
    }
    o
}

/// Lo que escribe el usuario, pasado al inglés del archivo.
pub fn a_ingles(f: &str) -> Result<String, String> {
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
            ',' => {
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
        return Err("falta cerrar unas comillas".into());
    }
    let v = fichas(&t);
    let mut o = String::new();
    for (i, x) in v.iter().enumerate() {
        match x {
            Ficha::Ident(n) => {
                let func = v.get(i + 1) == Some(&Ficha::Op("(".into()));
                let u = n.to_uppercase();
                if func {
                    // Con o sin tilde: ÍNDICE también vale.
                    let s = sin_tildes(&u);
                    let en = NOMBRES.split('|').filter_map(|p| p.split_once(' ')).find(|p| p.1 == u || sin_tildes(p.1) == s).map(|p| p.0);
                    let en = en.map_or(u.clone(), String::from);
                    if crate::analizar::firma(&en).is_none() && !NOMBRES.split('|').any(|p| p.split(' ').next() == Some(&en)) && !en.starts_with("_XLFN.") {
                        return Err(format!("no existe la función {u}"));
                    }
                    if matches!(en.as_str(), "FILTER" | "SORT" | "SORTBY" | "UNIQUE" | "SEQUENCE" | "LET" | "LAMBDA" | "TRANSPOSE" | "FREQUENCY" | "TREND") {
                        return Err(format!("{u} todavía no se puede escribir en RustyOffice"));
                    }
                    if matches!(en.as_str(), "IFS" | "SWITCH" | "CONCAT" | "TEXTJOIN" | "XLOOKUP" | "XMATCH" | "MAXIFS" | "MINIFS" | "IFNA" | "XOR" | "DAYS" | "ISOWEEKNUM" | "ISFORMULA" | "CEILING.MATH" | "FLOOR.MATH" | "STDEV.S" | "STDEV.P" | "VAR.S" | "VAR.P" | "MODE.SNGL" | "RANK.EQ" | "PERCENTILE.INC" | "QUARTILE.INC") {
                        o.push_str("_xlfn.");
                    }
                    o.push_str(&en);
                } else if u == "VERDADERO" || u == "FALSO" {
                    o.push_str(if u == "FALSO" { "FALSE" } else { "TRUE" });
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
    let e = crate::analizar::analizar(&o).ok_or("la fórmula no está bien escrita")?;
    argumentos(&e)?;
    Ok(o)
}
/// Excel da por dañado un archivo con un número imposible de argumentos.
fn argumentos(e: &crate::analizar::Expr) -> Result<(), String> {
    use crate::analizar::Expr::*;
    match e {
        Neg(a) | Pct(a) => argumentos(a),
        Bin(_, a, b) => argumentos(a).and(argumentos(b)),
        F(n, a) => {
            if let Some((min, max, _)) = crate::analizar::firma(n) {
                if !(min..=max).contains(&a.len()) {
                    return Err(format!("{} tiene {} argumentos", nombre(n), if a.len() < min { "pocos" } else { "demasiados" }));
                }
            }
            a.iter().try_for_each(argumentos)
        }
        _ => Ok(()),
    }
}
fn sin_tildes(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'Á' => 'A',
            'É' => 'E',
            'Í' => 'I',
            'Ó' => 'O',
            'Ú' => 'U',
            c => c,
        })
        .collect()
}
/// Nombres en español de las funciones que empiezan así, para completar mientras se escribe.
pub fn que_empiezan(p: &str) -> Vec<String> {
    let p = sin_tildes(&p.to_uppercase());
    let mut v: Vec<String> = NOMBRES
        .split('|')
        .filter_map(|x| x.split_once(' '))
        .filter(|x| sin_tildes(x.1).starts_with(&p) && crate::analizar::firma(x.0).is_some())
        .map(|x| x.1.to_string())
        .collect();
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
    let (f, c) = crate::referencia(&format!("{}{d}", &r[..n]))?;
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
