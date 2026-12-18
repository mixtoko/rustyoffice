//! OpenDocument (ODT, ODS y ODP): conversión en memoria a y desde los formatos de Office.
//!
//! Los motores (`documento`, `hoja`, `presentacion`) solo entienden OOXML. Al abrir, un ODF se
//! traduce a su equivalente de Office sin tocar el disco; al guardar en ODF, se traduce de vuelta.
//! Lo que no se sabe traducir, o se aproxima, se anuncia en `avisos`.
pub mod hojas;
pub mod laminas;
pub mod texto;

/// Resultado de una conversión.
#[derive(Debug, Default)]
pub struct Convertido {
    /// El archivo convertido, entero (un ZIP).
    pub bytes: Vec<u8>,
    /// Lo que no se pudo traducir o se aproximó, en frases cortas para el usuario.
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

/// Tipo de un ODF empaquetado por su contenido (la entrada `mimetype`), o `None` si no lo es.
pub fn tipo(b: &[u8]) -> Option<Tipo> {
    // La norma pide `mimetype` como primera entrada, sin comprimir: el nombre va en el byte 30.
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
        // También las plantillas: `…text-template`, etc.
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
