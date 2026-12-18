//! ODS ↔ XLSX.
//!
//! Al abrir, el ODS se lee en flujo (nunca un árbol del `content.xml` entero) y se escribe un XLSX
//! completo que el motor de `hoja` lee y edita como cualquier otro. Al guardar, el XLSX editado se
//! traduce de vuelta. Las repeticiones de ODF (`number-rows-repeated`…) no se expanden a ciegas:
//! las filas y celdas vacías repetidas no cuestan nada.
use crate::Resultado;

mod formulas;
mod leer_ods;
mod escribir_ods;
mod proteccion;
mod numeros;
#[cfg(test)]
mod pruebas;
#[cfg(test)]
mod pruebas_regional;

/// ODS, OTS o FODS (ODF plano) a XLSX, en memoria.
pub fn a_xlsx(odf: &[u8]) -> Resultado {
    leer_ods::convertir(odf)
}

/// XLSX a ODS, en memoria.
pub fn de_xlsx(ooxml: &[u8]) -> Resultado {
    escribir_ods::convertir(ooxml)
}

/// Columna desde cero a letras: 0 da `A`.
pub(crate) fn col_letras(mut c: u32) -> String {
    let mut v = [0u8; 4];
    let mut n = 0;
    loop {
        v[n] = b'A' + (c % 26) as u8;
        n += 1;
        if c < 26 || n == 4 {
            break;
        }
        c = c / 26 - 1;
    }
    v[..n].reverse();
    String::from_utf8_lossy(&v[..n]).into_owned()
}

/// Letras a columna desde cero; `None` si no son letras o pasan de 16.384.
pub(crate) fn col_numero(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 3 {
        return None;
    }
    let mut c = 0u32;
    for b in s.bytes() {
        if !b.is_ascii_alphabetic() {
            return None;
        }
        c = c * 26 + (b.to_ascii_uppercase() - b'A') as u32 + 1;
    }
    (c <= 16_384).then(|| c - 1)
}

/// Escribe `A1`.
pub(crate) fn celda(o: &mut String, f: u32, c: u32) {
    o.push_str(&col_letras(c));
    push_num(o, f + 1);
}

pub(crate) fn push_num(o: &mut String, n: u32) {
    let mut b = [0u8; 10];
    let mut i = b.len();
    let mut n = n;
    loop {
        i -= 1;
        b[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    o.push_str(std::str::from_utf8(&b[i..]).unwrap_or("0"));
}

/// Añade `s` escapado para XML (también vale dentro de atributos).
pub(crate) fn esc(o: &mut String, s: &str) {
    if !s.bytes().any(|b| matches!(b, b'&' | b'<' | b'>' | b'"' | b'\n' | b'\r' | b'\t') || b < 32) {
        o.push_str(s);
        return;
    }
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\n' => o.push_str("&#10;"),
            '\r' => o.push_str("&#13;"),
            '\t' => o.push_str("&#9;"),
            c if (c as u32) < 32 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => o.push(c),
        }
    }
}
pub(crate) fn escapado(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    esc(&mut o, s);
    o
}

/// Medida de ODF (`2.5cm`, `10pt`, `0.4in`, `3mm`, `12px`) en puntos.
pub(crate) fn puntos(s: &str) -> Option<f64> {
    let s = s.trim();
    let fin = s.find(|c: char| c.is_ascii_alphabetic() || c == '%').unwrap_or(s.len());
    let v: f64 = s[..fin].trim().parse().ok()?;
    let k = match &s[fin..] {
        "pt" | "" => 1.,
        "cm" => 72. / 2.54,
        "mm" => 72. / 25.4,
        "in" | "inch" => 72.,
        "pc" => 12.,
        "px" => 0.75,
        _ => return None,
    };
    let p = v * k;
    p.is_finite().then_some(p)
}

/// Número corto para el XML: sin ceros de más.
pub(crate) fn corto(v: f64) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// `#RRGGBB` (o `RRGGBB`) a `RRGGBB` en mayúsculas.
pub(crate) fn color_hex(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches('#');
    (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_uppercase())
}

/// Días civiles desde 1970-01-01 (algoritmo de Howard Hinnant).
pub(crate) fn dias(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Fecha civil a partir de días desde 1970-01-01.
pub(crate) fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod comun {
    use super::*;
    #[test]
    fn columnas_y_medidas() {
        for (c, l) in [(0, "A"), (25, "Z"), (26, "AA"), (701, "ZZ"), (702, "AAA"), (16_383, "XFD")] {
            assert_eq!(col_letras(c), l);
            assert_eq!(col_numero(l), Some(c));
        }
        assert_eq!(col_numero("XFE"), None);
        assert_eq!(puntos("2.54cm"), Some(72.));
        assert_eq!(puntos("10pt"), Some(10.));
        assert_eq!(corto(12.80000001), "12.8");
        assert_eq!(dias(1970, 1, 1), 0);
        assert_eq!(civil(dias(2024, 2, 29)), (2024, 2, 29));
        let mut s = String::new();
        celda(&mut s, 9, 27);
        assert_eq!(s, "AB10");
    }
}
