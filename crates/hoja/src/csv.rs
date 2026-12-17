//! CSV: se enseña el texto tal cual, con los números a la derecha.
use crate::estilos::{AlinH, Estilo, Estilos};
use crate::{Celda, Eje, Error, Fila, Hoja, Libro, Tipo, MAX_COLS, MAX_FILAS};
use std::path::Path;
use std::sync::Arc;

const MAX: u64 = 512 << 20;
/// Windows-1252, posiciones 0x80 a 0x9F.
const W1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘',
    '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

pub fn decodificar(b: Vec<u8>) -> String {
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let u: Vec<u16> = b[2..]
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect();
        return String::from_utf16_lossy(&u);
    }
    match String::from_utf8(b) {
        Ok(s) => match s.strip_prefix('\u{feff}') {
            Some(r) => r.to_string(),
            None => s,
        },
        Err(e) => e
            .into_bytes()
            .into_iter()
            .map(|b| if (0x80..0xA0).contains(&b) { W1252[b as usize - 0x80] } else { b as char })
            .collect(),
    }
}

/// El separador que más se repite, de forma constante, en las primeras líneas.
fn separador(s: &str) -> u8 {
    if let Some(x) = s.lines().next().and_then(|l| l.strip_prefix("sep=")) {
        return x.bytes().next().unwrap_or(b',');
    }
    let cuenta = |c: u8| {
        let mut q = false;
        let (mut v, mut n, mut largo) = (vec![], 0usize, 0);
        for b in s.bytes().take(64 * 1024) {
            largo += !matches!(b, b'\n' | b'\r') as usize;
            match b {
                b'"' => q = !q,
                b'\n' if !q => {
                    if largo > 0 {
                        v.push(n);
                    }
                    (n, largo) = (0, 0);
                }
                x if x == c && !q => n += 1,
                _ => {}
            }
        }
        if v.is_empty() || largo > 0 && s.len() <= 64 * 1024 {
            v.push(n);
        }
        v.truncate(20);
        let min = *v.iter().min().unwrap_or(&0);
        (min, v.iter().sum::<usize>(), v.iter().all(|x| *x == min))
    };
    // Con coma decimal hay tantas comas como cifras: un `;` constante manda.
    if matches!(cuenta(b';'), (1.., _, true)) {
        return b';';
    }
    *[b';', b'\t', b',', b'|'].iter().max_by_key(|c| {
        let (m, t, _) = cuenta(**c);
        (m, t, **c == b';')
    }).unwrap_or(&b',')
}

fn es_numero(t: &str) -> bool {
    let t = t.trim().trim_end_matches(['%', '€', '$']).trim_end();
    let t = t.strip_prefix(['-', '+']).unwrap_or(t);
    !t.is_empty()
        && t.len() < 30
        && t.as_bytes()[0].is_ascii_digit()
        && t.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
}

pub fn leer(s: String, nombre: String) -> Libro {
    let sep = separador(&s);
    let mut h = Hoja { nombre, cargada: true, ..Default::default() };
    let b = s.as_bytes();
    let mut i = if s.starts_with("sep=") { s.find('\n').map_or(b.len(), |x| x + 1) } else { 0 };
    let (mut f, mut c) = (0u32, 0u32);
    let mut largos: Vec<usize> = vec![];
    let mut cortado = false;
    h.filas.push(Fila { num: 0, ini: 0, estilo: None });
    while i < b.len() {
        if f >= MAX_FILAS {
            cortado = true;
            break;
        }
        let ini = h.textos.len();
        if b[i] == b'"' {
            i += 1;
            loop {
                let k = b[i..].iter().position(|x| *x == b'"').map_or(b.len(), |k| i + k);
                h.textos.push_str(&s[i..k]);
                i = (k + 1).min(b.len());
                if b.get(i) == Some(&b'"') {
                    h.textos.push('"');
                    i += 1;
                } else {
                    break;
                }
            }
        }
        let k = b[i..].iter().position(|x| *x == sep || *x == b'\n').map_or(b.len(), |k| i + k);
        h.textos.push_str(s[i..k].trim_end_matches('\r'));
        i = k;
        let n = h.textos.len() - ini;
        if c >= MAX_COLS || n >= 1 << 24 || h.celdas.len() >= u32::MAX as usize {
            h.textos.truncate(ini);
            cortado = true;
        } else if n > 0 {
            let t = &h.textos[ini..];
            let num = es_numero(t);
            if largos.len() <= c as usize {
                largos.resize(c as usize + 1, 0);
            }
            if f < 1000 {
                let l = t.lines().map(|l| l.chars().take(60).count()).max().unwrap_or(0);
                largos[c as usize] = largos[c as usize].max(l);
            }
            h.celdas.push(Celda {
                dato: (ini as u64) << 24 | n as u64,
                col: c as u16,
                estilo: num as u16,
                tipo: Tipo::Propio,
                formula: false,
            });
            h.usadas = (f + 1, h.usadas.1.max(c + 1));
        }
        match b.get(i) {
            Some(b'\n') => {
                f += 1;
                c = 0;
                i += 1;
                h.filas.push(Fila { num: f, ini: h.celdas.len() as u32, estilo: None });
            }
            Some(_) => {
                c += 1;
                i += 1;
            }
            None => {}
        }
    }
    h.celdas.shrink_to_fit();
    h.filas.shrink_to_fit();
    h.textos.shrink_to_fit();
    let anchos = largos.iter().enumerate().map(|(i, n)| (i as u32, i as u32 + 1, (*n as f32 * 7. + 12.).clamp(40., 420.)));
    h.ancho = Eje::nuevo(64., anchos.collect());
    if cortado {
        h.avisos.push("el CSV supera el tamaño de una hoja y se muestra cortado".into());
    }
    let mut e = Estilos::basico(Default::default());
    e.anadir(Estilo::default());
    e.anadir(Estilo { h: AlinH::Derecha, ..Default::default() });
    Libro { hojas: vec![Arc::new(h)], estilos: Arc::new(e), ..Default::default() }
}

pub fn abrir(p: &Path) -> Result<Libro, Error> {
    let io = |e: std::io::Error| Error::Io(e.to_string());
    if std::fs::metadata(p).map_err(io)?.len() > MAX {
        return Err(Error::Grande);
    }
    let n = p.file_stem().map_or("Datos".into(), |n| n.to_string_lossy().into_owned());
    Ok(leer(decodificar(std::fs::read(p).map_err(io)?), n))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn v(l: &Libro, f: u32, c: u32) -> String {
        l.visible(&l.hojas[0], f, c)
    }
    #[test]
    fn coma_decimal() {
        assert_eq!(separador("1,5;2,5;3,5\n4,5;5,5;6,5\n"), b';');
        assert_eq!(separador("1,5;2,5;3,5"), b';');
        assert_eq!(separador("a,b,c\n\"x;y\",2,3\n"), b',');
        assert_eq!(separador("a;b\n\n1;2\n"), b';');
        assert_eq!(separador(&"1,25;2,25;3\n".repeat(20_000)), b';');
        assert_eq!(separador("a\tb\n1,2\t3\n"), b'\t');
    }
    #[test]
    fn separadores_y_comillas() {
        let l = leer("a;b\n1,5;\"x;\"\"y\"\"\nz\"\r\n".into(), "n".into());
        assert_eq!((v(&l, 1, 0), v(&l, 1, 1)), ("1,5".into(), "x;\"y\"\nz".into()));
        assert_eq!(l.hojas[0].usadas, (2, 2));
        assert_eq!(v(&leer("a,b\n1,2".into(), "".into()), 1, 1), "2");
        assert_eq!(v(&leer("a\tb".into(), "".into()), 0, 1), "b");
        assert_eq!(l.hojas[0].celda(1, 0).unwrap().estilo, 1);
    }
    #[test]
    fn codificaciones() {
        assert_eq!(decodificar(b"a\xf1o 5\x80".to_vec()), "año 5€");
        assert_eq!(decodificar("\u{feff}año".as_bytes().to_vec()), "año");
    }
    #[test]
    fn basura() {
        for s in ["", "\"", "\"\"\"", "\n\n", "sep=", "sep=;", ";;;", "\"a"] {
            leer(s.into(), "".into());
        }
    }
}
