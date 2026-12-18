//! Fórmulas de BIFF: de sus fichas (Ptg, en notación polaca inversa) al texto de Excel.
use super::funciones::FUNCIONES;
use super::Libro;
use crate::escribir::{col as letras, num};
use crate::lectura::{cp1252, L};
use std::fmt::Write as _;

/// Fichas como mucho por fórmula: más es un archivo roto.
const MAX_FICHAS: usize = 20_000;

pub fn error(c: u8) -> &'static str {
    match c {
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0F => "#VALUE!",
        0x17 => "#REF!",
        0x1D => "#NAME?",
        0x24 => "#NUM!",
        _ => "#N/A",
    }
}

/// Texto de la fórmula, o `None` si usa algo que no se sabe traducir (se queda el valor).
/// `base` es la celda donde está, para las referencias relativas de las fórmulas compartidas.
pub fn traducir(l: &Libro, rgce: &[u8], extra: &[u8], base: (u16, u16), _nombre: bool) -> Option<String> {
    let b8 = l.biff8;
    let mut r = L::new(rgce);
    let mut x = L::new(extra);
    let mut p: Vec<String> = Vec::with_capacity(8);
    let mut n = 0;
    while r.queda() > 0 {
        n += 1;
        if n > MAX_FICHAS {
            return None;
        }
        let t = r.u8()?;
        let k = if t < 0x20 { t } else { (t & 0x1F) | 0x20 };
        match k {
            0x03..=0x11 => {
                const OPS: [&str; 15] = ["+", "-", "*", "/", "^", "&", "<", "<=", "=", ">=", ">", "<>", " ", ",", ":"];
                let b = p.pop()?;
                let a = p.pop()?;
                p.push(format!("{a}{}{b}", OPS[(k - 3) as usize]));
            }
            0x12 => {
                let a = p.pop()?;
                p.push(format!("+{a}"));
            }
            0x13 => {
                let a = p.pop()?;
                p.push(format!("-{a}"));
            }
            0x14 => {
                let a = p.pop()?;
                p.push(format!("{a}%"));
            }
            0x15 => {
                let a = p.pop()?;
                p.push(format!("({a})"));
            }
            0x16 => p.push(String::new()),
            0x17 => {
                let c = r.u8()? as usize;
                let s = if b8 { l.chars(&mut r, c)? } else { cp1252(r.bytes(c)?) };
                p.push(comillas(&s));
            }
            0x19 => {
                let a = r.u8()?;
                if a & 0x04 != 0 {
                    let c = r.u16()? as usize;
                    r.salta(2 * (c + 1))?;
                } else {
                    r.salta(2)?;
                    if a & 0x10 != 0 {
                        let s = p.pop()?;
                        p.push(format!("SUM({s})"));
                    }
                }
            }
            0x1C => p.push(error(r.u8()?).into()),
            0x1D => p.push(if r.u8()? != 0 { "TRUE" } else { "FALSE" }.into()),
            0x1E => p.push(r.u16()?.to_string()),
            0x1F => {
                let mut s = String::new();
                num(&mut s, r.f64()?);
                p.push(s);
            }
            0x20 => {
                r.salta(7)?;
                p.push(matriz(l, &mut x)?);
            }
            0x21 => {
                let f = r.u16()? as usize;
                let (nombre, c) = *FUNCIONES.get(f)?;
                if c < 0 || nombre == "-" {
                    return None;
                }
                funcion(&mut p, nombre, c as usize)?;
            }
            0x22 => {
                let c = (r.u8()? & 0x7F) as usize;
                let f = (r.u16()? & 0x7FFF) as usize;
                if f == 255 {
                    // Función de complemento o nueva: el primer argumento es su nombre.
                    if c == 0 || p.len() < c {
                        return None;
                    }
                    let args = p.split_off(p.len() - c + 1);
                    let nombre = p.pop()?;
                    p.push(format!("{nombre}({})", args.join(",")));
                } else {
                    let (nombre, _) = *FUNCIONES.get(f)?;
                    if nombre == "-" {
                        return None;
                    }
                    funcion(&mut p, nombre, c)?;
                }
            }
            0x23 => {
                let i = r.u16()? as usize;
                r.salta(if b8 { 2 } else { 12 })?;
                p.push(l.nombres.get(i.checked_sub(1)?)?.nombre.clone());
            }
            0x24 | 0x2C => {
                let (f, c, rf, rc) = celda(&mut r, b8, k == 0x2C, base)?;
                let mut s = String::new();
                ref_(&mut s, f, c, rf, rc);
                p.push(s);
            }
            0x25 | 0x2D => {
                let a = area(&mut r, b8, k == 0x2D, base)?;
                p.push(area_txt(&a, b8));
            }
            0x26..=0x28 => {
                r.salta(6)?;
                if k == 0x26 {
                    // Su lista de rangos va en los datos extra: se salta para no descuadrar.
                    let c = x.u16()? as usize;
                    x.salta(c * if b8 { 8 } else { 6 })?;
                }
            }
            0x29 | 0x2E | 0x2F => r.salta(2)?,
            0x2A => {
                r.salta(if b8 { 4 } else { 3 })?;
                p.push("#REF!".into());
            }
            0x2B => {
                r.salta(if b8 { 8 } else { 6 })?;
                p.push("#REF!".into());
            }
            0x39 => {
                if !b8 {
                    return None;
                }
                let ixti = r.u16()? as usize;
                let i = r.u16()? as usize;
                r.salta(2)?;
                let (libro, _, _) = *l.externas.get(ixti)?;
                let (propio, complemento, nombres) = l.libros.get(libro as usize)?;
                let n = if *complemento {
                    nombres.get(i.checked_sub(1)?)?.clone()
                } else if *propio {
                    l.nombres.get(i.checked_sub(1)?)?.nombre.clone()
                } else {
                    return None;
                };
                p.push(n);
            }
            0x3A..=0x3D => {
                let hoja = hojas(l, &mut r)?;
                let s = if k == 0x3A || k == 0x3C {
                    let (f, c, rf, rc) = celda(&mut r, b8, false, base)?;
                    if k == 0x3C {
                        "#REF!".into()
                    } else {
                        let mut s = String::new();
                        ref_(&mut s, f, c, rf, rc);
                        s
                    }
                } else {
                    let a = area(&mut r, b8, false, base)?;
                    if k == 0x3D {
                        "#REF!".into()
                    } else {
                        area_txt(&a, b8)
                    }
                };
                p.push(format!("{hoja}!{s}"));
            }
            _ => return None,
        }
    }
    if p.len() == 1 {
        p.pop()
    } else {
        None
    }
}

fn funcion(p: &mut Vec<String>, nombre: &str, c: usize) -> Option<()> {
    if p.len() < c {
        return None;
    }
    let args = p.split_off(p.len() - c);
    p.push(format!("{nombre}({})", args.join(",")));
    Some(())
}

fn comillas(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Fila, columna y si son relativas. En las fórmulas compartidas (`n`) lo relativo es un desfase.
fn celda(r: &mut L, b8: bool, n: bool, base: (u16, u16)) -> Option<(u16, u16, bool, bool)> {
    let (f, c, rf, rc) = if b8 {
        let f = r.u16()?;
        let c = r.u16()?;
        (f, c & 0xFF, c & 0x8000 != 0, c & 0x4000 != 0)
    } else {
        let f = r.u16()?;
        let c = r.u8()? as u16;
        (f & 0x3FFF, c, f & 0x8000 != 0, f & 0x4000 != 0)
    };
    if !n {
        return Some((f, c, rf, rc));
    }
    let f = if rf {
        let d = if b8 { f as i16 as i32 } else { ((f << 2) as i16 >> 2) as i32 };
        let tope = if b8 { 65536 } else { 16384 };
        (base.0 as i32 + d).rem_euclid(tope) as u16
    } else {
        f
    };
    let c = if rc { (base.1 as i32 + (c as u8 as i8) as i32).rem_euclid(256) as u16 } else { c };
    Some((f, c, rf, rc))
}

/// Primera fila, última, primera columna, última y si cada extremo es relativo.
type Area = (u16, u16, u16, u16, [bool; 4]);

fn area(r: &mut L, b8: bool, n: bool, base: (u16, u16)) -> Option<Area> {
    if b8 {
        // Filas primero y columnas después: cada extremo se lee como una celda.
        let b = r.bytes(8)?;
        let (f1, c1, rf1, rc1) = celda(&mut L::new(&[b[0], b[1], b[4], b[5]]), true, n, base)?;
        let (f2, c2, rf2, rc2) = celda(&mut L::new(&[b[2], b[3], b[6], b[7]]), true, n, base)?;
        Some((f1, f2, c1, c2, [rf1, rc1, rf2, rc2]))
    } else {
        let b = r.bytes(6)?;
        let (f1, c1, rf1, rc1) = celda(&mut L::new(&[b[0], b[1], b[4]]), false, n, base)?;
        let (f2, c2, rf2, rc2) = celda(&mut L::new(&[b[2], b[3], b[5]]), false, n, base)?;
        Some((f1, f2, c1, c2, [rf1, rc1, rf2, rc2]))
    }
}

fn ref_(o: &mut String, f: u16, c: u16, rf: bool, rc: bool) {
    if !rc {
        o.push('$');
    }
    letras(o, c as u32);
    if !rf {
        o.push('$');
    }
    let _ = write!(o, "{}", f as u32 + 1);
}

fn area_txt(a: &Area, b8: bool) -> String {
    let (f1, f2, c1, c2, r) = *a;
    let ultima = if b8 { 0xFFFF } else { 0x3FFF };
    let mut o = String::new();
    if f1 == 0 && f2 == ultima {
        // Columnas enteras: en XLSX caben más filas, así que se escribe `A:B`.
        for (c, rel) in [(c1, r[1]), (c2, r[3])] {
            if !rel {
                o.push('$');
            }
            letras(&mut o, c as u32);
            o.push(':');
        }
        o.pop();
    } else if c1 == 0 && c2 == 0xFF {
        for (f, rel) in [(f1, r[0]), (f2, r[2])] {
            let _ = write!(o, "{}{}:", if rel { "" } else { "$" }, f as u32 + 1);
        }
        o.pop();
    } else {
        ref_(&mut o, f1, c1, r[0], r[1]);
        o.push(':');
        ref_(&mut o, f2, c2, r[2], r[3]);
    }
    o
}

/// Prefijo de hoja de una referencia 3D (`Hoja1` o `'Hoja 1:Hoja 3'`).
fn hojas(l: &Libro, r: &mut L) -> Option<String> {
    let (a, b) = if l.biff8 {
        let ixti = r.u16()? as usize;
        let (libro, a, b) = *l.externas.get(ixti)?;
        if !l.libros.get(libro as usize)?.0 {
            return None;
        }
        (a, b)
    } else {
        let ixals = r.i16()?;
        r.salta(8)?;
        let a = r.i16()?;
        let b = r.i16()?;
        if ixals > 0 {
            return None;
        }
        (a, b)
    };
    let nombre = |i: i16| l.nombres_hoja.get(usize::try_from(i).ok()?).cloned();
    let (Some(x), Some(y)) = (nombre(a), nombre(b)) else { return Some("#REF".into()) };
    let t = if a == b { x } else { format!("{x}:{y}") };
    let simple = |s: &str| {
        let mut ch = s.chars();
        let p = ch.next();
        p.is_some_and(|p| p.is_alphabetic() || p == '_')
            && s.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
            && !parece_celda(s)
    };
    Some(if t.split(':').all(simple) { t } else { format!("'{}'", t.replace('\'', "''")) })
}

/// `A1`, `XFD3` o `R1C1`: un nombre así sin comillas se leería como referencia.
fn parece_celda(s: &str) -> bool {
    let u = s.to_ascii_uppercase();
    let l = u.trim_end_matches(|c: char| c.is_ascii_digit());
    let letras_ok = !l.is_empty() && l.len() <= 3 && l.chars().all(|c| c.is_ascii_uppercase()) && l.len() < u.len();
    let rc = u.starts_with('R') && u[1..].trim_start_matches(|c: char| c.is_ascii_digit()).starts_with('C')
        || u == "R"
        || u == "C";
    letras_ok || rc
}

/// Constante matricial (`{1,2;3,4}`) de los datos extra de la fórmula.
fn matriz(l: &Libro, x: &mut L) -> Option<String> {
    let c = x.u8()? as usize + 1;
    let f = x.u16()? as usize + 1;
    if c * f > x.queda() {
        return None;
    }
    let mut o = String::from("{");
    for i in 0..f {
        if i > 0 {
            o.push(';');
        }
        for j in 0..c {
            if j > 0 {
                o.push(',');
            }
            match x.u8()? {
                0x01 => num(&mut o, x.f64()?),
                0x02 => {
                    let s = if l.biff8 {
                        let n = x.u16()? as usize;
                        l.chars(x, n)?
                    } else {
                        let n = x.u8()? as usize;
                        cp1252(x.bytes(n)?)
                    };
                    o.push_str(&comillas(&s));
                }
                0x04 => {
                    o.push_str(if x.u8()? != 0 { "TRUE" } else { "FALSE" });
                    x.salta(7)?;
                }
                0x10 => {
                    o.push_str(error(x.u8()?));
                    x.salta(7)?;
                }
                _ => x.salta(8)?,
            }
        }
    }
    o.push('}');
    Some(o)
}

/// Rango `[fila1, fila2, col1, col2]` de un texto como `Hoja1!$A$1:$C$9`.
pub fn rango_de(s: &str) -> Option<[u16; 4]> {
    let s = s.rsplit('!').next()?.replace('$', "");
    let (a, b) = s.split_once(':').unwrap_or((&s, &s));
    let p = |t: &str| -> Option<(u16, u16)> {
        let l = t.trim_end_matches(|c: char| c.is_ascii_digit());
        let f: u32 = t[l.len()..].parse().ok()?;
        let mut c = 0u32;
        for ch in l.chars() {
            c = c * 26 + (ch.to_ascii_uppercase() as u32).checked_sub(64)?;
        }
        Some((f.checked_sub(1)? as u16, c.checked_sub(1)? as u16))
    };
    let (f1, c1) = p(a)?;
    let (f2, c2) = p(b)?;
    Some([f1, f2, c1, c2])
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn libro() -> Libro {
        Libro {
            biff8: true,
            nombres_hoja: vec!["Hoja1".into(), "Mi hoja".into()],
            externas: vec![(0, 1, 1), (0, 0, 1)],
            libros: vec![(true, false, vec![]), (false, true, vec!["_xlfn.IFERROR".into()])],
            ..Default::default()
        }
    }
    #[test]
    fn fichas_basicas() {
        let l = libro();
        // =SUM(A1:B2)*2+"a"
        let mut f = vec![0x25, 0, 0, 1, 0, 0, 0xC0, 1, 0xC0];
        f.extend([0x22, 1, 4, 0]);
        f.extend([0x1E, 2, 0, 0x05]);
        f.extend([0x17, 1, 0, b'a', 0x03]);
        assert_eq!(traducir(&l, &f, &[], (0, 0), false).unwrap(), "SUM(A1:B2)*2+\"a\"");
        // ='Mi hoja'!$C$3 con referencia 3D.
        let f = [0x3A, 0, 0, 2, 0, 2, 0];
        assert_eq!(traducir(&l, &f, &[], (0, 0), false).unwrap(), "'Mi hoja'!$C$3");
        // Rango 3D de varias hojas y columnas enteras.
        let f = [0x3B, 1, 0, 0, 0, 0xFF, 0xFF, 0, 0xC0, 1, 0xC0];
        assert_eq!(traducir(&l, &f, &[], (0, 0), false).unwrap(), "'Hoja1:Mi hoja'!A:B");
        // Referencia relativa en fórmula compartida: una fila arriba desde C5.
        let f = [0x2C, 0xFF, 0xFF, 0, 0xC0];
        assert_eq!(traducir(&l, &f, &[], (4, 2), false).unwrap(), "C4");
        // Fichas rotas: None, nunca pánico.
        for k in 0..f.len() {
            let _ = traducir(&l, &f[..k], &[], (0, 0), false);
        }
        assert_eq!(rango_de("Hoja1!$A$1:$C$10"), Some([0, 9, 0, 2]));
    }
}
