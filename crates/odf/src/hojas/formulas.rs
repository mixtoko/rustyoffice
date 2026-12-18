//! Fórmulas: OpenFormula (lo que guarda Calc) ↔ la sintaxis de Excel que va dentro del XML.
//!
//! Las dos son casi iguales salvo en las referencias (`[$Hoja2.A1:.B3]` frente a `Hoja2!A1:B3`), los
//! separadores (`;` frente a `,`, y `|` frente a `;` en las matrices) y algunos nombres de funciones.
use super::{col_letras, col_numero};

/// Funciones con nombre distinto: (OpenFormula, Excel).
const RENOMBRADAS: &[(&str, &str)] = &[
    ("FORMULA", "_xlfn.FORMULATEXT"),
    ("SKEWP", "_xlfn.SKEW.P"),
    ("LEGACY.CHIDIST", "CHIDIST"),
    ("LEGACY.CHIINV", "CHIINV"),
    ("LEGACY.CHITEST", "CHITEST"),
    ("LEGACY.FDIST", "FDIST"),
    ("LEGACY.FINV", "FINV"),
    ("LEGACY.NORMSDIST", "NORMSDIST"),
    ("LEGACY.NORMSINV", "NORMSINV"),
    ("LEGACY.TDIST", "TDIST"),
    ("COM.MICROSOFT.CEILING", "CEILING"),
    ("COM.MICROSOFT.FLOOR", "FLOOR"),
    ("COM.MICROSOFT.NETWORKDAYS.INTL", "NETWORKDAYS.INTL"),
    ("COM.MICROSOFT.WORKDAY.INTL", "WORKDAY.INTL"),
    ("COM.MICROSOFT.FILTER", "_xlfn._xlws.FILTER"),
    ("COM.MICROSOFT.SORT", "_xlfn._xlws.SORT"),
    // Las de Calc sin prefijo: Excel las tiene con otro nombre.
    ("CEILING", "_xlfn.CEILING.MATH"),
    ("FLOOR", "_xlfn.FLOOR.MATH"),
];

/// Funciones que OpenFormula llama igual que Excel, pero que en el XML de Excel llevan `_xlfn.`.
const NUEVAS: &[&str] = &[
    "ACOT", "ACOTH", "ARABIC", "BASE", "BITAND", "BITLSHIFT", "BITOR", "BITRSHIFT", "BITXOR", "COMBINA", "COT", "COTH",
    "CSC", "CSCH", "DAYS", "DECIMAL", "GAMMA", "GAUSS", "IFNA", "IMCOSH", "IMCOT", "IMCSC", "IMCSCH", "IMSEC", "IMSECH",
    "IMSINH", "IMTAN", "ISFORMULA", "ISOWEEKNUM", "MUNIT", "NUMBERVALUE", "PDURATION", "PERMUTATIONA", "PHI", "RRI",
    "SEC", "SECH", "SHEET", "SHEETS", "UNICHAR", "UNICODE", "XOR", "ENCODEURL", "FILTERXML", "WEBSERVICE",
];

fn a_nombre_excel(n: &str) -> String {
    let u = n.to_ascii_uppercase();
    if let Some(r) = RENOMBRADAS.iter().find(|r| r.0 == u) {
        return r.1.into();
    }
    if let Some(x) = u.strip_prefix("COM.MICROSOFT.") {
        return format!("_xlfn.{x}");
    }
    if NUEVAS.contains(&u.as_str()) {
        return format!("_xlfn.{u}");
    }
    // Excel guarda las funciones en mayúsculas y no reconoce otra cosa.
    u
}

fn a_nombre_odf(n: &str) -> String {
    let u = n.to_ascii_uppercase();
    // Con o sin `_xlfn.`: quien guarda el XLSX no siempre lo pone.
    fn sin(x: &str) -> &str {
        let mut x = x;
        while x.len() > 6 && (x[..6].eq_ignore_ascii_case("_xlfn.") || x[..6].eq_ignore_ascii_case("_xlws.")) {
            x = &x[6..];
        }
        x
    }
    let base = sin(&u);
    if let Some(r) = RENOMBRADAS.iter().find(|r| sin(r.1).eq_ignore_ascii_case(base) && !r.0.starts_with("CEIL") && !r.0.starts_with("FLOOR")) {
        return r.0.into();
    }
    if matches!(u.as_str(), "CEILING" | "FLOOR") {
        return format!("COM.MICROSOFT.{u}");
    }
    let mut x = u.as_str();
    let mut prefijo = false;
    while let Some(r) = x.strip_prefix("_XLFN.").or_else(|| x.strip_prefix("_XLWS.")) {
        x = r;
        prefijo = true;
    }
    if !prefijo {
        return n.into();
    }
    if NUEVAS.contains(&x) {
        x.into()
    } else {
        format!("COM.MICROSOFT.{x}")
    }
}

/// Sin comillas si es una palabra simple; si no, entre comillas simples.
fn hoja_excel(h: &str) -> String {
    let simple = !h.is_empty()
        && !h.starts_with(|c: char| c.is_ascii_digit())
        && h.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        && !parece_ref(h);
    if simple { h.into() } else { format!("'{}'", h.replace('\'', "''")) }
}
fn hoja_odf(h: &str) -> String {
    let simple = !h.is_empty() && !h.starts_with(|c: char| c.is_ascii_digit()) && h.chars().all(|c| c.is_alphanumeric() || c == '_');
    if simple { h.into() } else { format!("'{}'", h.replace('\'', "''")) }
}
/// `A1`, `R1C1`, `XFD3`... confundirían a Excel si fueran nombres de hoja sin comillas.
fn parece_ref(h: &str) -> bool {
    let l = h.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
    let u = h.to_ascii_uppercase();
    (l > 0 && l <= 3 && l < h.len() && h[l..].bytes().all(|b| b.is_ascii_digit()))
        || u.starts_with('R') && u[1..].bytes().all(|b| b.is_ascii_digit() || b == b'C')
        || u == "R"
        || u == "C"
}

/// Una celda, una columna o una fila dentro de una referencia.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Punto {
    /// Columna desde cero y si va fija; `None` en una fila entera.
    pub col: Option<(u32, bool)>,
    pub fila: Option<(u32, bool)>,
}
impl Punto {
    fn leer(s: &str) -> Option<Punto> {
        let b = s.as_bytes();
        let mut i = 0;
        let fija_c = b.first() == Some(&b'$');
        if fija_c {
            i += 1;
        }
        let l = b[i..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
        let col = if l > 0 { Some((col_numero(&s[i..i + l])?, fija_c)) } else { None };
        i += l;
        let mut fija_f = false;
        if b.get(i) == Some(&b'$') {
            fija_f = true;
            i += 1;
        } else if col.is_none() {
            fija_f = fija_c;
        }
        let d = &s[i..];
        let fila = if d.is_empty() {
            None
        } else {
            let n: u32 = d.parse().ok().filter(|n| (1..=1_048_576).contains(n))?;
            Some((n - 1, fija_f))
        };
        if col.is_none() && fila.is_none() || col.is_some_and(|c| c.0 >= 16_384) {
            return None;
        }
        Some(Punto { col, fila })
    }
    fn mover(&self, df: i64, dc: i64) -> Option<Punto> {
        let m = |x: Option<(u32, bool)>, d: i64, max: i64| -> Option<Option<(u32, bool)>> {
            match x {
                Some((v, false)) => {
                    let n = v as i64 + d;
                    (0..max).contains(&n).then_some(Some((n as u32, false)))
                }
                o => Some(o),
            }
        };
        Some(Punto { col: m(self.col, dc, 16_384)?, fila: m(self.fila, df, 1_048_576)? })
    }
    fn escribir(&self, o: &mut String) {
        if let Some((c, f)) = self.col {
            if f {
                o.push('$');
            }
            o.push_str(&col_letras(c));
        }
        if let Some((n, f)) = self.fila {
            if f {
                o.push('$');
            }
            o.push_str(&(n + 1).to_string());
        }
    }
}

/// Referencia ya separada: hojas (la segunda solo en 3D) y extremos.
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    pub hoja: Option<String>,
    pub hoja2: Option<String>,
    pub a: Punto,
    pub b: Option<Punto>,
}
impl Ref {
    /// En la sintaxis de Excel, sin `=`.
    pub fn excel(&self) -> String {
        let mut o = String::new();
        if let Some(h) = &self.hoja {
            match &self.hoja2 {
                Some(h2) if h2 != h => {
                    let s = hoja_excel(&format!("{h}:{h2}"));
                    // Las comillas envuelven las dos: 'Hoja 1:Hoja 3'!A1.
                    o.push_str(&s);
                }
                _ => o.push_str(&hoja_excel(h)),
            }
            o.push('!');
        }
        self.a.escribir(&mut o);
        if let Some(b) = &self.b {
            o.push(':');
            b.escribir(&mut o);
        }
        o
    }
    /// En OpenFormula, sin corchetes: `$Hoja1.A1:.B2`.
    pub fn odf(&self) -> String {
        let mut o = String::new();
        match &self.hoja {
            Some(h) => {
                o.push('$');
                o.push_str(&hoja_odf(h));
            }
            None => {}
        }
        o.push('.');
        self.a.escribir(&mut o);
        // En 3D hace falta el segundo extremo aunque sea la misma celda.
        let tres_d = self.hoja2.is_some() && self.hoja2 != self.hoja;
        if let Some(b) = self.b.as_ref().or(tres_d.then_some(&self.a)) {
            o.push(':');
            if let Some(h2) = self.hoja2.as_ref().filter(|h2| Some(*h2) != self.hoja.as_ref()) {
                o.push('$');
                o.push_str(&hoja_odf(h2));
            }
            o.push('.');
            b.escribir(&mut o);
        }
        o
    }
}

/// Parte una referencia de OpenFormula sin corchetes: `$'Hoja 1'.A1:.B2`, `.A:.A`, `Hoja1.A1`.
pub fn leer_ref_odf(s: &str) -> Result<Ref, String> {
    if s.contains('#') && (s.contains("#REF") || s.contains("#ref")) {
        return Err("#REF!".into());
    }
    if s.starts_with('\'') && s.contains("'#") || s.starts_with("'file:") || s.starts_with("'http") {
        return Err("referencias a otros archivos".into());
    }
    let partes = partir_fuera_comillas(s, b':');
    if partes.len() > 2 || partes.is_empty() {
        return Err("referencia rara".into());
    }
    let mut hojas = vec![];
    let mut puntos = vec![];
    for p in &partes {
        let (h, c) = hoja_y_celda(p)?;
        hojas.push(h);
        puntos.push(Punto::leer(c).ok_or_else(|| format!("referencia rara: {c}"))?);
    }
    // Una columna o una fila sueltas solo valen en rangos.
    if puntos.len() == 1 && (puntos[0].col.is_none() || puntos[0].fila.is_none()) {
        return Err("referencia rara".into());
    }
    let hoja = hojas[0].clone();
    let hoja2 = hojas.get(1).cloned().flatten();
    Ok(Ref { hoja, hoja2, a: puntos[0], b: puntos.get(1).copied() })
}

fn partir_fuera_comillas(s: &str, sep: u8) -> Vec<&str> {
    let mut v = vec![];
    let (mut q, mut ini) = (false, 0);
    for (i, c) in s.bytes().enumerate() {
        if c == b'\'' {
            q = !q;
        } else if c == sep && !q {
            v.push(&s[ini..i]);
            ini = i + 1;
        }
    }
    v.push(&s[ini..]);
    v
}

/// `$'Hoja 1'.A1` da (Some("Hoja 1"), "A1"); `.A1` da (None, "A1").
fn hoja_y_celda(p: &str) -> Result<(Option<String>, &str), String> {
    let p = p.strip_prefix('$').unwrap_or(p);
    if let Some(r) = p.strip_prefix('\'') {
        let mut nombre = String::new();
        let mut it = r.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if c == '\'' {
                if it.peek().map(|x| x.1) == Some('\'') {
                    it.next();
                    nombre.push('\'');
                    continue;
                }
                let resto = &r[i + 1..];
                let celda = resto.strip_prefix('.').ok_or("referencia rara")?;
                return Ok((Some(nombre), celda));
            }
            nombre.push(c);
        }
        return Err("referencia rara".into());
    }
    match p.rfind('.') {
        Some(0) => Ok((None, &p[1..])),
        Some(i) => Ok((Some(p[..i].to_string()), &p[i + 1..])),
        None => Ok((None, p)),
    }
}

/// OpenFormula a Excel. Acepta `of:=…`, `oooc:=…`, `msoxl:=…` o solo `=…`; devuelve sin el `=`.
pub fn a_excel(f: &str) -> Result<String, String> {
    let f = f.trim_start();
    if let Some(r) = f.strip_prefix("msoxl:=") {
        return Ok(r.into());
    }
    let cuerpo = f
        .strip_prefix("of:=")
        .or_else(|| f.strip_prefix("oooc:="))
        .or_else(|| f.strip_prefix('='))
        .or_else(|| f.split_once(":=").map(|x| x.1))
        .ok_or("fórmula sin signo igual")?;
    let s = cuerpo;
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        match c {
            b'"' => {
                let fin = fin_cadena(b, i);
                o.push_str(&s[i..fin]);
                i = fin;
            }
            b'[' => {
                // Hasta el corchete que cierra, sin hacer caso a los que van entre comillas.
                let mut j = i + 1;
                let mut q = false;
                while j < b.len() && (q || b[j] != b']') {
                    if b[j] == b'\'' {
                        q = !q;
                    }
                    j += 1;
                }
                if j >= b.len() {
                    return Err("falta cerrar un corchete".into());
                }
                match leer_ref_odf(&s[i + 1..j]) {
                    Ok(r) => o.push_str(&r.excel()),
                    Err(e) if e == "#REF!" => o.push_str("#REF!"),
                    Err(e) => return Err(e),
                }
                i = j + 1;
            }
            b';' => {
                o.push(',');
                i += 1;
            }
            b'|' => {
                o.push(';');
                i += 1;
            }
            b'!' => {
                o.push(' ');
                i += 1;
            }
            b'~' => {
                o.push(',');
                i += 1;
            }
            b'#' => {
                let fin = fin_error(b, i);
                o.push_str(&s[i..fin].to_ascii_uppercase());
                i = fin;
            }
            c if c.is_ascii_alphabetic() || c == b'_' || c >= 0x80 => {
                let fin = fin_nombre(b, i);
                let n = &s[i..fin];
                let mut k = fin;
                while k < b.len() && b[k] == b' ' {
                    k += 1;
                }
                if b.get(k) == Some(&b'(') {
                    if n.to_ascii_uppercase().starts_with("ORG.OPENOFFICE.") || n.to_ascii_uppercase().starts_with("ORG.LIBREOFFICE.") {
                        return Err(format!("la función {} solo existe en LibreOffice", n.rsplit('.').next().unwrap_or(n)));
                    }
                    if n.eq_ignore_ascii_case("MULTIPLE.OPERATIONS") {
                        return Err("operaciones múltiples de LibreOffice".into());
                    }
                    o.push_str(&a_nombre_excel(n));
                } else {
                    o.push_str(n);
                }
                i = fin;
            }
            b'0'..=b'9' | b'.' => {
                let fin = fin_numero(b, i);
                o.push_str(&s[i..fin]);
                i = fin;
            }
            b'\n' | b'\r' | b'\t' => {
                o.push(' ');
                i += 1;
            }
            _ => {
                let fin = i + utf8_largo(c);
                o.push_str(&s[i..fin.min(b.len())]);
                i = fin;
            }
        }
    }
    Ok(o)
}

fn utf8_largo(c: u8) -> usize {
    match c {
        0xF0..=0xFF => 4,
        0xE0..=0xEF => 3,
        0xC0..=0xDF => 2,
        _ => 1,
    }
}
fn fin_cadena(b: &[u8], i: usize) -> usize {
    let mut j = i + 1;
    while j < b.len() {
        if b[j] == b'"' {
            if b.get(j + 1) == Some(&b'"') {
                j += 2;
                continue;
            }
            return j + 1;
        }
        j += 1;
    }
    b.len()
}
fn fin_nombre(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while j < b.len() && (b[j].is_ascii_alphanumeric() || matches!(b[j], b'_' | b'.' | b'\\' | b'?') || b[j] >= 0x80) {
        j += 1;
    }
    j
}
fn fin_numero(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while j < b.len() {
        match b[j] {
            b'0'..=b'9' | b'.' => j += 1,
            b'e' | b'E' if j > i && matches!(b.get(j + 1), Some(b'+' | b'-' | b'0'..=b'9')) => j += 2,
            _ => break,
        }
    }
    j
}
const ERRORES: [&str; 8] = ["#NULL!", "#DIV/0!", "#VALUE!", "#REF!", "#NAME?", "#NUM!", "#N/A", "#GETTING_DATA"];
fn fin_error(b: &[u8], i: usize) -> usize {
    for e in ERRORES {
        if b.len() >= i + e.len() && b[i..i + e.len()].eq_ignore_ascii_case(e.as_bytes()) {
            return i + e.len();
        }
    }
    i + 1
}

/// Excel a OpenFormula, con `of:=` delante. `df` y `dc` mueven las referencias relativas
/// (para las fórmulas compartidas de Excel, que se escriben una vez para muchas celdas).
pub fn a_odf(f: &str, df: i64, dc: i64) -> Result<String, String> {
    let s = f.trim_start_matches('=');
    let b = s.as_bytes();
    let mut o = String::with_capacity(s.len() + 16);
    o.push_str("of:=");
    let mut i = 0;
    let mut llaves = 0;
    // Lo último escrito era un operando por la derecha (referencia o paréntesis que cierra).
    let mut operando = false;
    while i < b.len() {
        let c = b[i];
        match c {
            b'"' => {
                let fin = fin_cadena(b, i);
                o.push_str(&s[i..fin]);
                i = fin;
                operando = false;
            }
            b'{' => {
                llaves += 1;
                o.push('{');
                i += 1;
            }
            b'}' => {
                llaves -= 1;
                o.push('}');
                i += 1;
            }
            b',' => {
                o.push(';');
                i += 1;
                operando = false;
            }
            b';' if llaves > 0 => {
                o.push('|');
                i += 1;
            }
            b' ' => {
                // Un espacio entre dos referencias es la intersección.
                let mut k = i;
                while k < b.len() && b[k] == b' ' {
                    k += 1;
                }
                let sigue = b.get(k).is_some_and(|x| x.is_ascii_alphabetic() || matches!(x, b'$' | b'\'' | b'('));
                if operando && sigue {
                    o.push('!');
                } else {
                    o.push_str(&s[i..k]);
                }
                i = k;
            }
            b'#' => {
                let fin = fin_error(b, i);
                o.push_str(&s[i..fin]);
                i = fin;
                operando = false;
            }
            b'[' => return Err("referencias a otros libros".into()),
            b')' => {
                o.push(')');
                i += 1;
                operando = true;
            }
            _ => {
                if let Some((r, fin)) = leer_ref_excel(s, i)? {
                    let r = mover(r, df, dc);
                    match r {
                        Some(r) => {
                            o.push('[');
                            o.push_str(&r.odf());
                            o.push(']');
                        }
                        None => o.push_str("#REF!"),
                    }
                    i = fin;
                    operando = true;
                    continue;
                }
                operando = false;
                if c.is_ascii_alphabetic() || c == b'_' || c == b'\\' || c >= 0x80 {
                    let fin = fin_nombre(b, i);
                    let n = &s[i..fin];
                    if b.get(fin) == Some(&b'[') {
                        return Err("referencias a tablas de Excel".into());
                    }
                    if b.get(fin) == Some(&b'(') {
                        o.push_str(&a_nombre_odf(n));
                    } else if n.eq_ignore_ascii_case("TRUE") || n.eq_ignore_ascii_case("FALSE") {
                        o.push_str(&n.to_ascii_uppercase());
                        o.push_str("()");
                    } else {
                        o.push_str(n);
                        operando = true;
                    }
                    i = fin;
                } else if c.is_ascii_digit() || c == b'.' {
                    let fin = fin_numero(b, i);
                    o.push_str(&s[i..fin]);
                    i = fin;
                } else {
                    let fin = (i + utf8_largo(c)).min(b.len());
                    o.push_str(&s[i..fin]);
                    i = fin;
                }
            }
        }
    }
    Ok(o)
}

fn mover(r: Ref, df: i64, dc: i64) -> Option<Ref> {
    if df == 0 && dc == 0 {
        return Some(r);
    }
    let a = r.a.mover(df, dc)?;
    let b = match r.b {
        Some(b) => Some(b.mover(df, dc)?),
        None => None,
    };
    Some(Ref { a, b, ..r })
}

/// Intenta leer una referencia de Excel que empieza en `i`: `A1`, `$A$1:B2`, `Hoja!A:A`, `'H 1'!1:3`,
/// `H1:H3!A1`. Devuelve la referencia y dónde acaba, o `None` si lo que hay no es una referencia.
fn leer_ref_excel(s: &str, i: usize) -> Result<Option<(Ref, usize)>, String> {
    let b = s.as_bytes();
    let (mut hoja, mut hoja2, mut j) = (None, None, i);
    // Nombre de hoja entre comillas o palabra seguida de `!`.
    if b[i] == b'\'' {
        let mut k = i + 1;
        let mut n = String::new();
        loop {
            match b.get(k) {
                None => return Err("faltan comillas".into()),
                Some(b'\'') if b.get(k + 1) == Some(&b'\'') => {
                    n.push('\'');
                    k += 2;
                }
                Some(b'\'') => break,
                Some(_) => {
                    let l = utf8_largo(b[k]);
                    n.push_str(&s[k..k + l]);
                    k += l;
                }
            }
        }
        if b.get(k + 1) != Some(&b'!') {
            return Ok(None);
        }
        // 'Hoja 1:Hoja 3'!A1
        match n.split_once(':') {
            Some((x, y)) if !x.is_empty() && !y.is_empty() => {
                hoja = Some(x.to_string());
                hoja2 = Some(y.to_string());
            }
            _ => hoja = Some(n),
        }
        j = k + 2;
    } else if b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] >= 0x80 {
        let fin = fin_nombre(b, i);
        if b.get(fin) == Some(&b'!') {
            hoja = Some(s[i..fin].to_string());
            j = fin + 1;
        } else if b.get(fin) == Some(&b':') {
            let fin2 = fin_nombre(b, fin + 1);
            if fin2 > fin + 1 && b.get(fin2) == Some(&b'!') {
                hoja = Some(s[i..fin].to_string());
                hoja2 = Some(s[fin + 1..fin2].to_string());
                j = fin2 + 1;
            }
        }
    }
    let punto = |k: usize| -> Option<(Punto, usize)> {
        let mut e = k;
        while e < b.len() && (b[e].is_ascii_alphanumeric() || b[e] == b'$') {
            e += 1;
        }
        // Un nombre o una función no son referencias: `LOG10(`, `A1B`, `Tabla1[`.
        if e == k || matches!(b.get(e), Some(b'(' | b'[' | b'_' | b'.' | b'\\' | b'?')) || b.get(e).is_some_and(|x| *x >= 0x80) {
            return None;
        }
        Some((Punto::leer(&s[k..e])?, e))
    };
    let Some((a, e)) = punto(j) else {
        if hoja.is_some() {
            // `Hoja1!Nombre`: un nombre de una hoja.
            return Err("nombres de una hoja concreta".into());
        }
        return Ok(None);
    };
    let (bp, fin) = match (b.get(e), punto(e + 1)) {
        (Some(b':'), Some((p, f))) => (Some(p), f),
        _ => (None, e),
    };
    // Una columna o fila suelta (`A` o `3`) no es una referencia.
    let completa = |p: &Punto| p.col.is_some() && p.fila.is_some();
    match bp {
        None if !completa(&a) => return Ok(None),
        Some(p) if completa(&a) != completa(&p) || a.col.is_some() != p.col.is_some() => return Ok(None),
        _ => {}
    }
    Ok(Some((Ref { hoja, hoja2, a, b: bp }, fin)))
}

/// Dirección de celda o rango de ODF sin corchetes (`$Hoja1.$A$1:.$B$2`) en la forma de Excel.
pub fn direccion_a_excel(s: &str) -> Result<String, String> {
    leer_ref_odf(s.trim()).map(|r| r.excel())
}

/// A list of ODF addresses separated by spaces, as `cell-range-address` has them; sheet
/// names in quotes may have spaces too.
pub fn direcciones(s: &str) -> Vec<&str> {
    let (mut v, mut ini, mut comillas) = (vec![], 0, false);
    for (i, c) in s.char_indices() {
        match c {
            '\'' => comillas = !comillas,
            c if c.is_whitespace() && !comillas => {
                if i > ini {
                    v.push(&s[ini..i]);
                }
                ini = i + c.len_utf8();
            }
            _ => {}
        }
    }
    if ini < s.len() {
        v.push(&s[ini..]);
    }
    v
}

/// Referencia de Excel con hoja (`Hoja1!$A$1:$B$2`) a dirección de ODF (`$Hoja1.$A$1:.$B$2`).
pub fn direccion_a_odf(s: &str) -> Option<String> {
    match leer_ref_excel(s.trim(), 0) {
        Ok(Some((r, fin))) if fin == s.trim().len() => Some(r.odf()),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn de_odf_a_excel() {
        let t = |f: &str| a_excel(f).unwrap();
        assert_eq!(t("of:=SUM([.A1:.B2])"), "SUM(A1:B2)");
        assert_eq!(t("of:=SUM([$'H 1'.A2:.B3];[$B.C:.C];[.1:.2])"), "SUM('H 1'!A2:B3,B!C:C,1:2)");
        assert_eq!(t("of:=[$B.$A$1]+[.$B2]"), "B!$A$1+$B2");
        assert_eq!(t("of:=SUM({1;2|3;4})"), "SUM({1,2;3,4})");
        assert_eq!(t("of:=IF(ISERROR(1/0);TRUE();FALSE())"), "IF(ISERROR(1/0),TRUE(),FALSE())");
        assert_eq!(t("of:=COM.MICROSOFT.IFS([.A1]>1;\"a;b\";TRUE();\"b\")"), "_xlfn.IFS(A1>1,\"a;b\",TRUE(),\"b\")");
        assert_eq!(t("of:=COM.MICROSOFT.SORT([.B1:.B3])"), "_xlfn._xlws.SORT(B1:B3)");
        assert_eq!(t("of:=LEGACY.CHIDIST(1;2)+FORMULA([.B1])+IFNA(1;2)"), "CHIDIST(1,2)+_xlfn.FORMULATEXT(B1)+_xlfn.IFNA(1,2)");
        assert_eq!(t("of:=[.B1]![.B2]"), "B1 B2");
        assert_eq!(t("of:=[$Hoja1.A1:$Hoja3.B2]"), "'Hoja1:Hoja3'!A1:B2");
        assert_eq!(t("of:=[.#REF!]+1"), "#REF!+1");
        assert_eq!(t("of:=Total*2"), "Total*2");
        assert_eq!(t("of:=[$'It''s'.A1]&\"x\"\"y\""), "'It''s'!A1&\"x\"\"y\"");
        assert_eq!(t("of:=COM.MICROSOFT.CEILING([.B1];2)+CEILING([.B1])"), "CEILING(B1,2)+_xlfn.CEILING.MATH(B1)");
        assert_eq!(t("msoxl:=SUM(A1,B1)"), "SUM(A1,B1)");
        assert_eq!(t("oooc:=SUM([.A1];[.A2])"), "SUM(A1,A2)");
        assert_eq!(t("of:=[$A1.B2]"), "'A1'!B2");
        assert!(a_excel("of:=ORG.OPENOFFICE.WEEKS(1;2;0)").is_err());
        assert_eq!(super::direcciones(" $'Hoja dos'.$A$1:.$A$2  $B.C1 "), ["$'Hoja dos'.$A$1:.$A$2", "$B.C1"]);
        assert!(a_excel("of:=['file:///x.ods'#$Hoja1.A1]").is_err());
        assert!(a_excel("of:=SUM([.A1").is_err());
    }
    #[test]
    fn de_excel_a_odf() {
        let t = |f: &str| a_odf(f, 0, 0).unwrap();
        assert_eq!(t("SUM(A1:B2)"), "of:=SUM([.A1:.B2])");
        assert_eq!(t("SUM('H 1'!A2:B3,B!C:C,1:2)"), "of:=SUM([$'H 1'.A2:.B3];[$B.C:.C];[.1:.2])");
        assert_eq!(t("B!$A$1+$B2"), "of:=[$B.$A$1]+[.$B2]");
        assert_eq!(t("SUM({1,2;3,4})"), "of:=SUM({1;2|3;4})");
        assert_eq!(t("IF(TRUE,FALSE(),1)"), "of:=IF(TRUE();FALSE();1)");
        assert_eq!(t("_xlfn.IFS(A1>1,\"a,b\",1,2)"), "of:=COM.MICROSOFT.IFS([.A1]>1;\"a,b\";1;2)");
        assert_eq!(t("_xlfn._xlws.SORT(B1:B3)+_xlfn.IFNA(1,2)+CHIDIST(1,2)"), "of:=COM.MICROSOFT.SORT([.B1:.B3])+IFNA(1;2)+LEGACY.CHIDIST(1;2)");
        assert_eq!(t("CEILING(B1,2)+_xlfn.CEILING.MATH(B1)"), "of:=COM.MICROSOFT.CEILING([.B1];2)+COM.MICROSOFT.CEILING.MATH([.B1])");
        assert_eq!(t("B1 B2"), "of:=[.B1]![.B2]");
        assert_eq!(t("SUM(Hoja1:Hoja3!A1)"), "of:=SUM([$Hoja1.A1:$Hoja3.A1])");
        assert_eq!(t("LOG10(A1)+Total+$1:$1"), "of:=LOG10([.A1])+Total+[.$1:.$1]");
        assert_eq!(t("_xlfn.FORMULATEXT(B1)&FORMULATEXT(B1)&_xlfn.SKEW.P(B1:B4)"), "of:=FORMULA([.B1])&FORMULA([.B1])&SKEWP([.B1:.B4])");
        assert_eq!(t("#REF!+1"), "of:=#REF!+1");
        assert_eq!(t("'It''s'!A1"), "of:=[$'It''s'.A1]");
        assert!(a_odf("Tabla1[Col]", 0, 0).is_err());
        assert!(a_odf("[1]Hoja1!A1", 0, 0).is_err());
        // Compartida: se mueve lo relativo.
        assert_eq!(a_odf("A1+$B$1+B$1+Hoja2!$A2", 2, 1).unwrap(), "of:=[.B3]+[.$B$1]+[.C$1]+[$Hoja2.$A4]");
        assert_eq!(a_odf("A1", -1, 0).unwrap(), "of:=#REF!");
    }
    #[test]
    fn ida_y_vuelta() {
        for f in ["SUM(A1:B2,'Hoja 2'!$C$3)", "IF(A1<>\"\",VLOOKUP(A1,Datos!A:C,3,FALSE()),\"-\")", "_xlfn.XLOOKUP(1,B:B,C:C)", "SUM(1:3)*-2%^2"] {
            assert_eq!(a_excel(&a_odf(f, 0, 0).unwrap()).unwrap(), f);
        }
    }
    #[test]
    fn direcciones() {
        assert_eq!(direccion_a_excel("$Datos.$A$1:.$B$2").unwrap(), "Datos!$A$1:$B$2");
        assert_eq!(direccion_a_odf("Datos!$A$1:$B$2").unwrap(), "$Datos.$A$1:.$B$2");
        assert_eq!(direccion_a_odf("'Mis datos'!$A$1").unwrap(), "$'Mis datos'.$A$1");
        assert!(direccion_a_odf("SUM(A1)").is_none());
    }
}
