//! Common parts of writing the output OOXML: escaping XML and packing the ZIP.
use std::fmt::Write as _;
use std::io::{Cursor, Write};

/// Appends `t` escaped for XML text or attributes. Removes the control characters that XML
/// does not allow (the legacy binaries use them as marks).
pub fn xml_escape(o: &mut String, t: &str) {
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

/// The same for the texts where `_x0041_` stands for a letter: one that is written like that stays.
pub fn xml_escape_text(o: &mut String, t: &str) {
    if !t.contains("_x") {
        return xml_escape(o, t);
    }
    // The control characters are left out as in the others, not kept as `_x0001_`.
    let clean: String = t.chars().filter(|c| *c >= ' ' || matches!(c, '\t' | '\n')).collect();
    xml_escape(o, &ooxml::escape_x(&clean));
}

/// Number in the shortest form that round-trips to the same value, without hundreds of zeros.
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

/// In-memory ZIP. Compression is light: what matters is opening fast, and on save the app
/// rewrites whatever changed.
pub struct Zip(zip::ZipWriter<Cursor<Vec<u8>>>);
impl Zip {
    pub fn new() -> Zip {
        Zip(zip::ZipWriter::new(Cursor::new(Vec::new())))
    }
    pub fn set(&mut self, n: &str, b: &[u8]) -> Result<(), String> {
        let op = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(1))
            .large_file(false);
        self.0.start_file(n, op).map_err(|e| e.to_string())?;
        self.0.write_all(b).map_err(|e| e.to_string())
    }
    pub fn end(self) -> Result<Vec<u8>, String> {
        Ok(self.0.finish().map_err(|e| e.to_string())?.into_inner())
    }
}

/// Column letters (0 → A).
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
mod tests {
    use super::*;
    #[test]
    fn columns_and_numbers() {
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
        let mut e = String::new();
        xml_escape(&mut e, "a<b&\u{1}c\"");
        assert_eq!(e, "a&lt;b&amp;c&quot;");
    }
}
