//! Lo que escribe una persona en una celda, según la configuración regional:
//! `1.234,5` y `31/12/2026` en es-ES, `1,234.5` y `12/31/2026` en en-US.
use ooxml::formato::serie;
use ooxml::regional::{actual, Convenciones};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clase {
    Numero,
    /// Con su número de decimales.
    Porcentaje(u8),
    /// Decimals and the symbol typed.
    Moneda(u8, char),
    Miles(u8),
    Fecha,
    /// Día y mes, sin año.
    DiaMes,
    MesAnio,
    Hora(bool),
    FechaHora,
}

fn decimal(t: &str, cv: &Convenciones) -> Option<(f64, bool, u8)> {
    let (neg, t) = match t.strip_prefix(['-', '+']) {
        Some(r) => (t.starts_with('-'), r.trim_start()),
        None => (false, t),
    };
    let (m, e) = match t.find(['e', 'E']) {
        Some(i) => (&t[..i], Some(&t[i + 1..])),
        None => (t, None),
    };
    let (ent, dec) = m.split_once(cv.decimal).unwrap_or((m, ""));
    if ent.is_empty() && dec.is_empty() || !dec.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let miles = ent.contains(cv.miles);
    let ent = if miles {
        let g: Vec<&str> = ent.split(cv.miles).collect();
        if g[0].is_empty() || g[0].len() > 3 || g[1..].iter().any(|x| x.len() != 3) {
            return None;
        }
        g.concat()
    } else {
        ent.into()
    };
    if !ent.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let e: i32 = match e {
        Some(e) => {
            let d = e.strip_prefix(['+', '-']).unwrap_or(e);
            if miles || d.is_empty() || d.len() > 3 || !d.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            e.parse().ok()?
        }
        None => 0,
    };
    let v: f64 = format!("{}.{}e{e}", if ent.is_empty() { "0" } else { &ent }, if dec.is_empty() { "0" } else { dec }).parse().ok()?;
    v.is_finite().then_some((if neg { -v } else { v }, miles, dec.len().min(9) as u8))
}

fn mes(t: &str, cv: &Convenciones) -> Option<u32> {
    let t = t.trim_end_matches(['.', ',']).to_lowercase();
    if t == "set" && !cv.ingles {
        return Some(9);
    }
    cv.meses.iter().map(|m| m.to_lowercase()).position(|m| m == t || t.chars().count() >= 3 && t.chars().count() <= 4 && m.starts_with(&t)).map(|i| i as u32 + 1)
}
fn anio(t: &str) -> Option<i64> {
    let n: i64 = t.parse().ok()?;
    match t.len() {
        1 | 2 => Some(if n < 30 { 2000 + n } else { 1900 + n }),
        4 => (1900..=9999).contains(&n).then_some(n),
        _ => None,
    }
}
fn fecha(t: &str, hoy: f64, f1904: bool, cv: &Convenciones) -> Option<(f64, Clase)> {
    let t = t.trim();
    let sep = ['/', '-'].into_iter().find(|s| t.contains(*s)).or_else(|| t.contains(' ').then_some(' '))?;
    let p: Vec<&str> = t.split(sep).map(|x| x.trim().trim_end_matches(',')).filter(|x| *x != "de" && !x.is_empty()).collect();
    let num = |t: &str| (t.len() <= 2 && !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse::<u32>().ok()).flatten();
    let m = |t: &str| num(t).filter(|n| (1..=12).contains(n)).or_else(|| mes(t, cv));
    // With numbers only the locale says which is the day; a month name says it itself.
    let dia_primero = |a: &str, b: &str| if mes(a, cv).is_some() { false } else if mes(b, cv).is_some() { true } else { cv.dia_primero };
    match p[..] {
        [y, b, c] if y.len() == 4 && sep == '-' => Some((serie(anio(y)?, num(b)?, num(c)?, f1904)?, Clase::Fecha)),
        [d, b, y] if dia_primero(d, b) => Some((serie(anio(y)?, m(b)?, num(d)?, f1904)?, Clase::Fecha)),
        [b, d, y] => Some((serie(anio(y)?, m(b)?, num(d)?, f1904)?, Clase::Fecha)),
        // «3/4» es una fecha; «3 4» no.
        [a, b] if sep != ' ' || mes(b, cv).is_some() || mes(a, cv).is_some() => {
            let (dd, mm) = if dia_primero(a, b) { (a, b) } else { (b, a) };
            if let (Some(d), Some(me)) = (num(dd), m(mm)) {
                let y = ooxml::formato::fecha(hoy as i64, f1904).0;
                if let Some(s) = serie(y, me, d, f1904) {
                    return Some((s, Clase::DiaMes));
                }
            }
            // Month and year: «ene-2025», «Jan 2025».
            let (me, y) = if a.len() == 4 { (b, a) } else { (a, b) };
            (y.len() == 4).then_some(())?;
            Some((serie(anio(y)?, m(me)?, 1, f1904)?, Clase::MesAnio))
        }
        _ => None,
    }
}
fn hora(t: &str) -> Option<(f64, bool)> {
    let t = t.trim();
    // «2:30 PM», «2:30pm».
    let (t, tarde) = match t.len().checked_sub(2).and_then(|i| t.get(i..)).map(str::to_ascii_lowercase).as_deref() {
        Some("am") => (t[..t.len() - 2].trim_end(), Some(false)),
        Some("pm") => (t[..t.len() - 2].trim_end(), Some(true)),
        _ => (t, None),
    };
    let p: Vec<&str> = t.split(':').collect();
    if !(2..=3).contains(&p.len()) || p.iter().any(|x| x.is_empty() || x.len() > 4 || !x.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let n: Vec<f64> = p.iter().filter_map(|x| x.parse().ok()).collect();
    if n[1] >= 60. || n.get(2).is_some_and(|s| *s >= 60.) {
        return None;
    }
    let h = match tarde {
        Some(_) if !(1. ..=12.).contains(&n[0]) => return None,
        Some(pm) => n[0] % 12. + if pm { 12. } else { 0. },
        None => n[0],
    };
    Some(((h * 3600. + n[1] * 60. + n.get(2).unwrap_or(&0.)) / 86400., n.len() == 3))
}

/// Número que representa el texto, y cómo enseñarlo, según la configuración regional.
pub fn numero(t: &str, hoy: f64, f1904: bool) -> Option<(f64, Clase)> {
    numero_con(t, hoy, f1904, actual())
}
/// [`numero`] with those conventions.
pub fn numero_con(t: &str, hoy: f64, f1904: bool, cv: &Convenciones) -> Option<(f64, Clase)> {
    let t = t.trim();
    if t.is_empty() || t.len() > 60 || !t.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(r) = t.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        return numero_con(r, hoy, f1904, cv).filter(|x| x.0 >= 0. && !matches!(x.1, Clase::Fecha)).map(|x| (-x.0, x.1));
    }
    if let Some(r) = t.strip_suffix('%') {
        let (v, _, d) = decimal(r.trim_end(), cv)?;
        return Some((v / 100., Clase::Porcentaje(d)));
    }
    // The locale's currency, and the euro and the dollar anywhere: «5 €», «$1,200», «-$3», «$-3».
    for s in [cv.moneda.chars().next().unwrap_or('€'), '€', '$'] {
        let (neg, r) = match t.strip_prefix('-') {
            Some(r) if r.trim_start().starts_with(s) => (true, r.trim_start()),
            _ => (false, t),
        };
        if let Some(r) = r.strip_suffix(s).or(r.strip_prefix(s)) {
            let (v, _, d) = decimal(r.trim(), cv)?;
            return Some((if neg { -v } else { v }, Clase::Moneda(if d > 0 { 2 } else { 0 }, s)));
        }
    }
    if let Some((v, miles, d)) = decimal(t, cv) {
        return Some((v, if miles { Clase::Miles(if d > 0 { 2 } else { 0 }) } else { Clase::Numero }));
    }
    if let Some((v, s)) = hora(t) {
        return Some((v, Clase::Hora(s)));
    }
    // The time goes last: «1/1/2025 12:00», «Jan 1, 2025 2:30 PM».
    let mut cortes = t.rmatch_indices(' ').map(|(i, _)| i);
    for _ in 0..2 {
        let Some(i) = cortes.next() else { break };
        if let (Some((d, _)), Some((h, _))) = (fecha(&t[..i], hoy, f1904, cv), hora(&t[i + 1..]).filter(|h| h.0 < 1.)) {
            return Some((d + h, Clase::FechaHora));
        }
    }
    fecha(t, hoy, f1904, cv)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn lee() {
        use Clase::*;
        let n = |t: &str| numero(t, 46000., false);
        assert_eq!(n("1.234,50"), Some((1234.5, Miles(2))));
        assert_eq!((n("-3,5"), n("1e3"), n("12,5 %")), (Some((-3.5, Numero)), Some((1000., Numero)), Some((0.125, Porcentaje(1)))));
        assert_eq!((n("5 €"), n("(3)")), (Some((5., Moneda(0, '€'))), Some((-3., Numero))));
        assert_eq!((n("31/12/2025"), n("2025-12-31"), n("31 de diciembre de 2025")), (Some((46022., Fecha)), Some((46022., Fecha)), Some((46022., Fecha))));
        assert_eq!((n("1/2"), n("ene-2025")), (Some((45689., DiaMes)), Some((45658., MesAnio))));
        assert_eq!((n("10:30"), n("1/1/2025 12:00")), (Some((0.4375, Hora(false))), Some((45658.5, FechaHora))));
        for t in ["1.5", "12.34,5", "31/2/2025", "a1", "3 4", "1,2,3", "nan", "10:75", "1-2-3-4", "", "%", "2.2024x"] {
            assert_eq!(n(t), None, "{t}");
        }
    }
}
