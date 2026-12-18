//! Lo común al escribir el OOXML de salida: escapar XML y empaquetar el ZIP.
use std::fmt::Write as _;
use std::io::{Cursor, Write};

/// Añade `t` escapado para texto o atributos XML. Quita los caracteres de control que XML
/// no admite (los binarios antiguos los usan como marcas).
pub fn esc(o: &mut String, t: &str) {
    for c in t.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\t' | '\n' | '\r' => o.push(c),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            c => o.push(c),
        }
    }
}
pub fn escapado(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    esc(&mut o, t);
    o
}

/// Número con la forma más corta que vuelve al mismo valor, sin cientos de ceros.
pub fn num(o: &mut String, v: f64) {
    if !v.is_finite() {
        o.push('0');
    } else if v == v.trunc() && v.abs() < 1e15 {
        let _ = write!(o, "{}", v as i64);
    } else if v.abs() >= 1e15 || v.abs() < 1e-5 {
        let _ = write!(o, "{v:E}");
    } else {
        let _ = write!(o, "{v}");
    }
}

/// ZIP en memoria. Se comprime poco: lo importante es abrir rápido, y al guardar la app
/// vuelve a escribir lo que cambie.
pub struct Zip(zip::ZipWriter<Cursor<Vec<u8>>>);
impl Zip {
    pub fn nuevo() -> Zip {
        Zip(zip::ZipWriter::new(Cursor::new(Vec::new())))
    }
    pub fn poner(&mut self, n: &str, b: &[u8]) -> Result<(), String> {
        let op = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(1))
            .large_file(false);
        self.0.start_file(n, op).map_err(|e| e.to_string())?;
        self.0.write_all(b).map_err(|e| e.to_string())
    }
    pub fn fin(self) -> Result<Vec<u8>, String> {
        Ok(self.0.finish().map_err(|e| e.to_string())?.into_inner())
    }
}

/// Letras de columna (0 → A).
pub fn col(o: &mut String, mut c: u32) {
    let mut b = [0u8; 4];
    let mut i = 4;
    loop {
        i -= 1;
        b[i] = b'A' + (c % 26) as u8;
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    o.push_str(std::str::from_utf8(&b[i..]).unwrap_or("A"));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn columnas_y_numeros() {
        let mut o = String::new();
        for c in [0, 25, 26, 255, 16383] {
            col(&mut o, c);
            o.push(' ');
        }
        assert_eq!(o, "A Z AA IV XFD ");
        let mut o = String::new();
        for v in [1.0, -2.5, 1e20, 1.5e-7, 0.1] {
            num(&mut o, v);
            o.push(' ');
        }
        assert_eq!(o, "1 -2.5 1E20 1.5E-7 0.1 ");
        assert_eq!(escapado("a<b&\u{1}c\""), "a&lt;b&amp;c&quot;");
    }
}
