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

pub(crate) fn decodificar_byte(b: u8) -> char {
    if (0x80..0xA0).contains(&b) { W1252[b as usize - 0x80] } else { b as char }
}
/// Windows-1252, si el carácter existe.
pub(crate) fn codificar_char(c: char) -> Option<u8> {
    match c as u32 {
        n @ (0..=0x7F | 0xA0..=0xFF) => Some(n as u8),
        _ => W1252.iter().position(|x| *x == c).map(|i| i as u8 + 0x80),
    }
}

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
            .map(decodificar_byte)
            .collect(),
    }
}

/// El separador que más se repite, de forma constante, en las primeras líneas.
fn separador(s: &str) -> u8 {
    separador_y_duda(s).0
}
/// The separator, and whether the guess is doubtful: some lines have it and others do not.
fn separador_y_duda(s: &str) -> (u8, bool) {
    if let Some(x) = s.lines().next().and_then(|l| l.strip_prefix("sep=")) {
        return (x.bytes().next().unwrap_or(b','), false);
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
        return (b';', false);
    }
    let sep = *[b';', b'\t', b',', b'|'].iter().max_by_key(|c| {
        let (m, t, _) = cuenta(**c);
        (m, t, **c == b';')
    }).unwrap_or(&b',');
    let (min, _, igual) = cuenta(sep);
    (sep, min == 0 && !igual)
}

pub(crate) fn es_numero(t: &str) -> bool {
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
    Libro { hojas: vec![Arc::new(h)], estilos: Arc::new(e), csv: true, ..Default::default() }
}

/// Dónde acaba el campo que empieza en `i`, sin el separador ni el salto de línea.
fn fin_campo(b: &[u8], mut i: usize, sep: u8) -> usize {
    if b.get(i) == Some(&b'"') {
        i += 1;
        loop {
            i = b[i..].iter().position(|x| *x == b'"').map_or(b.len(), |k| i + k + 1);
            if b.get(i) != Some(&b'"') {
                break;
            }
            i += 1;
        }
    }
    b[i..].iter().position(|x| *x == sep || *x == b'\n').map_or(b.len(), |k| i + k)
}
/// Filas de texto pegado, sin comillas ni separadores.
pub(crate) fn tabla(s: &str, sep: u8) -> Vec<Vec<String>> {
    let b = s.as_bytes();
    let (mut v, mut i) = (vec![vec![]], 0);
    while i < b.len() {
        let z = fin_campo(b, i, sep);
        let t = s[i..z].trim_end_matches('\r');
        // Unas comillas sueltas al empezar son texto normal.
        let t = match t.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            Some(d) if d.contains(['\n', '\t', '"']) || sep != b'\t' => d.replace("\"\"", "\""),
            _ => t.to_string(),
        };
        if let Some(f) = v.last_mut() {
            f.push(t);
        }
        if b.get(z) == Some(&b'\n') && z + 1 < b.len() {
            v.push(vec![]);
        }
        i = z + 1;
    }
    v
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Codigo {
    Utf8(bool),
    Utf16(bool),
    Windows,
}
/// El archivo de partida, para cambiar solo las líneas que toque.
pub struct Origen {
    s: String,
    codigo: Codigo,
    sep: u8,
    salto: &'static str,
}
impl Origen {
    pub fn nuevo(b: Vec<u8>) -> Origen {
        let codigo = match &b[..] {
            [0xFF, 0xFE, ..] => Codigo::Utf16(true),
            [0xFE, 0xFF, ..] => Codigo::Utf16(false),
            [0xEF, 0xBB, 0xBF, ..] => Codigo::Utf8(true),
            _ if std::str::from_utf8(&b).is_ok() => Codigo::Utf8(false),
            _ => Codigo::Windows,
        };
        let s = decodificar(b);
        let salto = if s.contains("\r\n") { "\r\n" } else { "\n" };
        Origen { sep: separador(&s), s, codigo, salto }
    }
    pub fn escribir(&self, l: &Libro, k: &crate::volcar::Cambios) -> Vec<u8> {
        let (s, b, h) = (&self.s, self.s.as_bytes(), &l.hojas[0]);
        let mut o = String::with_capacity(s.len() + 1024);
        let mut i = if s.starts_with("sep=") { s.find('\n').map_or(b.len(), |x| x + 1) } else { 0 };
        o.push_str(&s[..i]);
        let filas: std::collections::BTreeSet<u32> = k.celdas.keys().map(|x| x.0).collect();
        let mut filas = filas.into_iter().peekable();
        let sep = self.sep as char;
        let campo = |c: u32, f: u32| {
            let t = h.celda(f, c).map_or("", |x| l.crudo(h, x));
            if t.contains([sep, '"', '\n', '\r']) || t.starts_with(' ') || t.ends_with(' ') { format!("\"{}\"", t.replace('"', "\"\"")) } else { t.to_string() }
        };
        let fila = |f: u32, viejos: &[&str]| {
            let ultimo = h.fila(f).iter().filter(|c| c.tipo != Tipo::Vacia).map(|c| c.col as usize + 1).max().unwrap_or(0);
            let v: Vec<String> = (0..viejos.len().max(ultimo))
                .map(|c| match viejos.get(c) {
                    Some(t) if !k.celdas.contains_key(&(f, c as u32)) => t.to_string(),
                    _ => campo(c as u32, f),
                })
                .collect();
            v.join(&sep.to_string())
        };
        let mut f = 0;
        while i < b.len() {
            let ini = i;
            let mut v = vec![];
            loop {
                let z = fin_campo(b, i, self.sep);
                v.push(s[i..z].trim_end_matches('\r'));
                i = z;
                if b.get(i) != Some(&self.sep) {
                    break;
                }
                i += 1;
            }
            if filas.next_if_eq(&f).is_some() {
                o.push_str(&fila(f, &v));
                o.push_str(if s[..i].ends_with('\r') { "\r" } else { "" });
                o.push_str(if i < b.len() { "\n" } else { "" });
            } else {
                o.push_str(&s[ini..(i + 1).min(b.len())]);
            }
            i += 1;
            f += 1;
        }
        // Filas nuevas, por debajo de lo que había.
        for n in filas {
            let t = fila(n, &[]);
            if t.is_empty() {
                continue;
            }
            if !o.is_empty() && !o.ends_with('\n') {
                o.push_str(self.salto);
            }
            while f < n {
                o.push_str(self.salto);
                f += 1;
            }
            o.push_str(&t);
            o.push_str(self.salto);
            f = n + 1;
        }
        match self.codigo {
            Codigo::Windows => {
                if let Some(v) = o.chars().map(codificar_char).collect::<Option<Vec<u8>>>() {
                    return v;
                }
                // Hay letras que no caben en la codificación de antes.
                [&[0xEF, 0xBB, 0xBF], o.as_bytes()].concat()
            }
            Codigo::Utf8(marca) => [if marca { &[0xEF, 0xBB, 0xBF][..] } else { &[] }, o.as_bytes()].concat(),
            Codigo::Utf16(le) => {
                let u = |x: u16| if le { x.to_le_bytes() } else { x.to_be_bytes() };
                std::iter::once(0xFEFF).chain(o.encode_utf16()).flat_map(u).collect()
            }
        }
    }
}

/// The list separator of CSV files in the locale: `;` where the decimal is a comma.
pub fn separador_local() -> u8 {
    if ooxml::regional::actual().decimal == ',' { b';' } else { b',' }
}
/// Una hoja como CSV, con lo que se ve en cada celda.
pub fn exportar(l: &Libro, i: usize) -> Vec<u8> {
    let h = &l.hojas[i];
    let sep = separador_local() as char;
    let mut s = String::from("\u{feff}");
    for f in 0..h.usadas.0 {
        let fila = h.fila(f);
        let n = fila.iter().filter(|c| c.tipo != Tipo::Vacia).map(|c| c.col as u32 + 1).max().unwrap_or(0);
        for c in 0..n {
            if c > 0 {
                s.push(sep);
            }
            let t = l.visible(h, f, c);
            let t = t.trim();
            if t.contains([sep, '"', '\n', '\r']) {
                s += &format!("\"{}\"", t.replace('"', "\"\""));
            } else {
                s += t;
            }
        }
        s += "\r\n";
    }
    s.into_bytes()
}

// ---------- Import with options, like the dialog of Calc ----------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Codificacion {
    Utf8,
    Windows1252,
    Iso885915,
}
pub const CODIFICACIONES: [(Codificacion, &str); 3] = [(Codificacion::Utf8, "UTF-8"), (Codificacion::Windows1252, "Windows-1252"), (Codificacion::Iso885915, "ISO-8859-15")];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TipoColumna {
    Estandar,
    Texto,
    /// Order of the parts: 0 day-month-year, 1 month-day-year, 2 year-month-day.
    Fecha(u8),
    /// The column is left out.
    Ocultar,
}
impl TipoColumna {
    pub const TODOS: [TipoColumna; 6] = [TipoColumna::Estandar, TipoColumna::Texto, TipoColumna::Fecha(0), TipoColumna::Fecha(1), TipoColumna::Fecha(2), TipoColumna::Ocultar];
    pub fn nombre(self) -> &'static str {
        match self {
            TipoColumna::Estandar => "Estándar",
            TipoColumna::Texto => "Texto",
            TipoColumna::Fecha(0) => "Fecha (DMA)",
            TipoColumna::Fecha(1) => "Fecha (MDA)",
            TipoColumna::Fecha(_) => "Fecha (AMD)",
            TipoColumna::Ocultar => "Ocultar",
        }
    }
    pub fn siguiente(self) -> TipoColumna {
        let i = Self::TODOS.iter().position(|x| *x == self).unwrap_or(0);
        Self::TODOS[(i + 1) % Self::TODOS.len()]
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Opciones {
    pub sep: u8,
    /// Quote character; none means quotes are plain text.
    pub comillas: Option<u8>,
    pub codigo: Codificacion,
    /// First line to read, from zero.
    pub desde: u32,
    /// Numbers come with a decimal point, as in English.
    pub punto: bool,
    /// Several separators in a row count as one.
    pub juntar: bool,
    /// Type of each column; the missing ones are standard.
    pub tipos: Vec<TipoColumna>,
}

/// ISO-8859-15 differs from Latin-1 in eight places.
fn iso15(b: u8) -> char {
    match b {
        0xA4 => '€',
        0xA6 => 'Š',
        0xA8 => 'š',
        0xB4 => 'Ž',
        0xB8 => 'ž',
        0xBC => 'Œ',
        0xBD => 'œ',
        0xBE => 'Ÿ',
        _ => b as char,
    }
}
/// The text of the file in the chosen encoding. A byte order mark wins over the choice.
pub fn decodificar_con(b: &[u8], c: Codificacion) -> String {
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) || b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return decodificar(b.to_vec());
    }
    match c {
        Codificacion::Utf8 => String::from_utf8_lossy(b).into_owned(),
        Codificacion::Windows1252 => b.iter().map(|x| decodificar_byte(*x)).collect(),
        Codificacion::Iso885915 => b.iter().map(|x| iso15(*x)).collect(),
    }
}
/// Guesses the options from the start of the file. True if the guess is doubtful.
pub fn detectar(b: &[u8]) -> (Opciones, bool) {
    let muestra = &b[..b.len().min(64 * 1024)];
    // A cut in the middle of a letter is not a wrong encoding.
    // Windows-1252 is the usual alternative, so a non UTF-8 file is not a doubt by itself.
    let utf8 = match std::str::from_utf8(muestra) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none(),
    };
    let codigo = if utf8 { Codificacion::Utf8 } else { Codificacion::Windows1252 };
    let s = decodificar_con(muestra, codigo);
    let (sep, duda) = separador_y_duda(&s);
    let desde = s.starts_with("sep=") as u32;
    // With a `;` the decimals are commas (European files); otherwise English ones use points.
    let punto = ooxml::regional::actual().decimal == '.' && sep != b';';
    (Opciones { sep, comillas: Some(b'"'), codigo, desde, punto, juntar: false, tipos: vec![] }, duda)
}
/// Lines of fields, from `o.desde`, at most `max`.
pub fn campos(s: &str, o: &Opciones, max: usize) -> Vec<Vec<String>> {
    let b = s.as_bytes();
    let (mut v, mut fila, mut i, mut n) = (vec![], vec![], 0, 0u32);
    let mut t = String::new();
    while i < b.len() && v.len() < max {
        t.clear();
        let mut citado = false;
        if o.comillas == Some(b[i]) {
            let q = b[i];
            citado = true;
            i += 1;
            loop {
                let k = b[i..].iter().position(|x| *x == q).map_or(b.len(), |k| i + k);
                t.push_str(&s[i..k]);
                i = (k + 1).min(b.len());
                if b.get(i) == Some(&q) {
                    t.push(q as char);
                    i += 1;
                } else {
                    break;
                }
            }
        }
        let k = b[i..].iter().position(|x| *x == o.sep || *x == b'\n').map_or(b.len(), |k| i + k);
        t.push_str(s[i..k].trim_end_matches('\r'));
        i = k;
        if !(o.juntar && t.is_empty() && !citado && b.get(i) == Some(&o.sep)) {
            fila.push(t.clone());
        }
        if b.get(i) != Some(&o.sep) {
            if n >= o.desde {
                v.push(std::mem::take(&mut fila));
            }
            fila.clear();
            n += 1;
        }
        i += 1;
    }
    v
}
/// A date written in the given order, as the day/month/year that the sheet understands.
fn fecha_dma(t: &str, orden: u8) -> Option<String> {
    let p: Vec<&str> = t.trim().split(['/', '-', '.']).collect();
    let [a, b, c] = p[..] else { return None };
    if [a, b, c].iter().any(|x| x.is_empty() || x.len() > 4 || !x.bytes().all(|y| y.is_ascii_digit())) {
        return None;
    }
    let (d, m, y) = match orden {
        0 => (a, b, c),
        1 => (b, a, c),
        _ => (c, b, a),
    };
    // As the locale types it.
    Some(if ooxml::regional::actual().dia_primero { format!("{d}/{m}/{y}") } else { format!("{m}/{d}/{y}") })
}
/// The text to write in a cell for a field of the given type.
pub(crate) fn entrada(t: &str, tipo: TipoColumna, punto: bool) -> String {
    match tipo {
        TipoColumna::Texto => format!("'{t}"),
        TipoColumna::Fecha(o) => fecha_dma(t, o).unwrap_or_else(|| format!("'{t}")),
        _ => {
            // A field is never taken as a formula: a CSV is data.
            if t.starts_with('=') {
                return format!("'{t}");
            }
            let s = t.trim();
            let numero = |s: &str| {
                let s = s.strip_prefix(['-', '+']).unwrap_or(s);
                !s.is_empty() && s.as_bytes()[0].is_ascii_digit() && s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
            };
            // From the file's decimal separator to the locale's, which is what typing takes.
            let decimal = ooxml::regional::actual().decimal;
            if punto && numero(s) {
                return s.replace(',', "").replace('.', decimal.encode_utf8(&mut [0; 4]));
            }
            if !punto && decimal == '.' && numero(s) {
                return s.replace('.', "").replace(',', ".");
            }
            t.to_string()
        }
    }
}
/// A workbook with the CSV read with these options, ready to edit.
pub fn importar(b: &[u8], o: &Opciones, nombre: &str) -> Result<(Libro, crate::edicion::Editor), String> {
    if b.len() as u64 > MAX {
        return Err("El archivo es demasiado grande".into());
    }
    let s = decodificar_con(b, o.codigo);
    let filas = campos(&s, o, MAX_FILAS as usize);
    drop(s);
    let mut q = crate::nuevo::plantilla(nombre);
    let mut l = Libro::de_paquete(&mut q, &mut |_| {}).map_err(|e| e.to_string())?;
    let mut e = crate::edicion::Editor::de_paquete(q).map_err(|e| e.to_string())?;
    let tipo = |c: usize| o.tipos.get(c).copied().unwrap_or(TipoColumna::Estandar);
    let mut lote: Vec<(u32, u32, String)> = vec![];
    let mut largos: Vec<usize> = vec![];
    for (f, v) in filas.into_iter().enumerate() {
        let mut col = 0u32;
        for (c, t) in v.into_iter().enumerate() {
            let k = tipo(c);
            if k == TipoColumna::Ocultar {
                continue;
            }
            if col >= MAX_COLS {
                break;
            }
            if !t.is_empty() {
                if f < 1000 {
                    if largos.len() <= col as usize {
                        largos.resize(col as usize + 1, 0);
                    }
                    largos[col as usize] = largos[col as usize].max(t.chars().take(60).count());
                }
                lote.push((f as u32, col, entrada(&t, k, o.punto)));
            }
            col += 1;
        }
        if lote.len() >= 500_000 {
            e.sin_apuntar(|e| e.escribir(&mut l, 0, std::mem::take(&mut lote)))?;
        }
    }
    e.sin_apuntar(|e| e.escribir(&mut l, 0, lote))?;
    for (c, n) in largos.into_iter().enumerate() {
        let w = (n as f32 * 7. + 12.).clamp(40., 420.);
        if w > l.hojas[0].ancho.tam(c as u32) as f32 {
            e.sin_apuntar(|e| e.ancho(&mut l, 0, c as u32, c as u32, w))?;
        }
    }
    Ok((l, e))
}

/// Options to write a sheet as CSV.
#[derive(Clone, PartialEq, Debug)]
pub struct Salida {
    pub sep: u8,
    pub codigo: Codificacion,
    /// Quote every text field, not only those that need it.
    pub comillas_siempre: bool,
}
impl Default for Salida {
    fn default() -> Self {
        Salida { sep: separador_local(), codigo: Codificacion::Utf8, comillas_siempre: false }
    }
}
/// A sheet as CSV with the given options, with what each cell shows.
pub fn exportar_con(l: &Libro, i: usize, o: &Salida) -> Vec<u8> {
    let h = &l.hojas[i];
    let sep = o.sep as char;
    let mut s = String::new();
    for f in 0..h.usadas.0 {
        let fila = h.fila(f);
        let n = fila.iter().filter(|c| c.tipo != Tipo::Vacia).map(|c| c.col as u32 + 1).max().unwrap_or(0);
        for c in 0..n {
            if c > 0 {
                s.push(sep);
            }
            let t = l.visible(h, f, c);
            let t = t.trim();
            let texto = h.celda(f, c).is_some_and(|x| x.tipo != Tipo::Num);
            if t.contains([sep, '"', '\n', '\r']) || o.comillas_siempre && texto && !t.is_empty() {
                s += &format!("\"{}\"", t.replace('"', "\"\""));
            } else {
                s += t;
            }
        }
        s += "\r\n";
    }
    match o.codigo {
        Codificacion::Utf8 => [&[0xEF, 0xBB, 0xBF][..], s.as_bytes()].concat(),
        // Letters that do not exist in the encoding become a question mark.
        Codificacion::Windows1252 => s.chars().map(|c| codificar_char(c).unwrap_or(b'?')).collect(),
        Codificacion::Iso885915 => s
            .chars()
            .map(|c| match c {
                '€' => 0xA4,
                'Š' => 0xA6,
                'š' => 0xA8,
                'Ž' => 0xB4,
                'ž' => 0xB8,
                'Œ' => 0xBC,
                'œ' => 0xBD,
                'Ÿ' => 0xBE,
                '\u{A4}' | '\u{A6}' | '\u{A8}' | '\u{B4}' | '\u{B8}' | '\u{BC}'..='\u{BE}' => b'?',
                c if (c as u32) < 0x100 && !(0x80..0xA0).contains(&(c as u32)) => c as u8,
                _ => b'?',
            })
            .collect(),
    }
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
    fn importar_con_opciones() {
        let b = b"titulo\nfecha|nombre|importe|nota\n03/04/2024|'a|b'|1,234.5|x\n12/31/2023|O\xd1A|-2.5|=1+1\n";
        let (o, duda) = detectar(b);
        assert!(duda);
        assert_eq!(o.codigo, Codificacion::Windows1252);
        let o = Opciones { sep: b'|', comillas: Some(b'\''), desde: 1, punto: true, tipos: vec![TipoColumna::Fecha(1), TipoColumna::Estandar, TipoColumna::Estandar, TipoColumna::Ocultar], ..o };
        let s = decodificar_con(b, o.codigo);
        assert_eq!(campos(&s, &o, 10)[1], vec!["03/04/2024", "a|b", "1,234.5", "x"]);
        let (l, mut e) = importar(b, &o, "datos").unwrap();
        let ve = |a: &str| {
            let p = crate::referencia(a).unwrap();
            l.visible(&l.hojas[0], p.0, p.1)
        };
        assert_eq!((ve("A2"), ve("B2"), ve("A3"), ve("B3"), ve("D2")), ("04/03/2024".into(), "a|b".into(), "31/12/2023".into(), "OÑA".into(), "".into()));
        assert_eq!(l.hojas[0].celda(1, 2).unwrap().tipo, Tipo::Num);
        assert_eq!(ve("C3"), "-2,5");
        // It saves as a normal workbook.
        assert!(e.bytes(&l).is_ok());
        let o2 = Opciones { sep: b' ', juntar: true, comillas: None, desde: 0, ..o };
        assert_eq!(campos("a   b \"c\n", &o2, 5), vec![vec!["a", "b", "\"c"]]);
        assert_eq!(decodificar_con(b"\xa4", Codificacion::Iso885915), "€");
    }
    #[test]
    fn exportar_opciones() {
        let l = leer("a;1,5\n\"x\ty\";€\n".into(), "n".into());
        let o = Salida { sep: b'\t', codigo: Codificacion::Iso885915, comillas_siempre: true };
        assert_eq!(exportar_con(&l, 0, &o), b"\"a\"\t\"1,5\"\r\n\"x\ty\"\t\"\xa4\"\r\n".to_vec());
    }
    /// CSV=/path/file.csv cargo test --release -p hoja tiempo_importar -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tiempo_importar() {
        let b = std::fs::read(std::env::var("CSV").unwrap()).unwrap();
        let t = std::time::Instant::now();
        let (o, _) = detectar(&b);
        let (l, _) = importar(&b, &o, "x").unwrap();
        eprintln!("importar {} filas: {:?}", l.hojas[0].usadas.0, t.elapsed());
    }
    #[test]
    fn basura() {
        for s in ["", "\"", "\"\"\"", "\n\n", "sep=", "sep=;", ";;;", "\"a"] {
            leer(s.into(), "".into());
        }
    }
}
