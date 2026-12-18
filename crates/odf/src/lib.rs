//! OpenDocument (ODT, ODS and ODP): in-memory conversion to and from the Office formats.
//!
//! The engines (`documento`, `hoja`, `presentacion`) only understand OOXML. On open, an ODF file is
//! translated to its Office equivalent without touching the disk; on save as ODF, it is translated back.
//! Whatever cannot be translated, or is approximated, is reported in `avisos`.
pub mod hojas;
pub mod laminas;
pub mod texto;

/// Result of a conversion.
#[derive(Debug, Default)]
pub struct Convertido {
    /// The converted file, whole (a ZIP).
    pub bytes: Vec<u8>,
    /// What could not be translated or was approximated, in short sentences for the user.
    pub avisos: Vec<String>,
}
pub type Resultado = Result<Convertido, String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Texto,
    Hoja,
    Presentacion,
    /// OpenDocument Drawing (ODG): pages of free shapes, read with the presentation translator.
    Dibujo,
}

/// Kind of a packaged ODF file from its contents (the `mimetype` entry), or `None` if it is not one.
pub fn tipo(b: &[u8]) -> Option<Tipo> {
    // The standard requires `mimetype` as the first entry, uncompressed: the name sits at byte 30.
    let guardado = b.get(8..10) == Some(&[0, 0]);
    let m = if b.starts_with(b"PK\x03\x04") && guardado && b.get(30..38) == Some(b"mimetype") {
        let extra = u16::from_le_bytes([b[28], b[29]]) as usize;
        let ini = 38 + extra;
        b.get(ini..(ini + 80).min(b.len())).map(|s| String::from_utf8_lossy(s).into_owned())
    } else {
        None
    };
    let m = match m {
        Some(m) => m,
        None => {
            let mut q = ooxml::Paquete::de_bytes(b.to_vec()).ok()?;
            String::from_utf8(q.parte("mimetype").ok()?).ok()?
        }
    };
    let m = m.trim_start();
    for (p, t) in [
        ("application/vnd.oasis.opendocument.text", Tipo::Texto),
        ("application/vnd.oasis.opendocument.spreadsheet", Tipo::Hoja),
        ("application/vnd.oasis.opendocument.presentation", Tipo::Presentacion),
        ("application/vnd.oasis.opendocument.graphics", Tipo::Dibujo),
    ] {
        // Templates too: `…text-template`, etc.
        if m.starts_with(p) {
            return Some(t);
        }
    }
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn tipo_por_contenido() {
        let mut q = ooxml::Paquete::nuevo(&[("mimetype", "application/vnd.oasis.opendocument.spreadsheet")]);
        assert_eq!(tipo(&q.escribir().unwrap()), Some(Tipo::Hoja));
        let mut q = ooxml::Paquete::nuevo(&[("[Content_Types].xml", "<Types/>")]);
        assert_eq!(tipo(&q.escribir().unwrap()), None);
        assert_eq!(tipo(b"no es un zip"), None);
        let mut q = ooxml::Paquete::nuevo(&[("mimetype", "application/vnd.oasis.opendocument.graphics-template")]);
        assert_eq!(tipo(&q.escribir().unwrap()), Some(Tipo::Dibujo));
    }
}
