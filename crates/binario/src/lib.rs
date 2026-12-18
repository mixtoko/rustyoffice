//! Formatos binarios antiguos de Office (Word 97-2003, Excel 97-2003 y PowerPoint 97-2003).
//!
//! Igual que con ODF, los motores solo hablan OOXML: aquí se traduce en memoria un `.doc`,
//! `.xls` o `.ppt` a su equivalente moderno. Solo se lee: al guardar, la app propone el
//! formato moderno. Lo que no se traduce se anuncia en `avisos`.
pub mod cfb;
pub mod doc;
mod escribir;
mod lectura;
pub mod ppt;
pub mod xls;

pub use odf::{Convertido, Resultado};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Texto,
    Hoja,
    Presentacion,
    /// Con contraseña: un OOXML cifrado (que también va en un contenedor compuesto) o un
    /// binario antiguo cifrado con RC4.
    Cifrado,
}

/// Firma de un archivo compuesto de OLE (CFB).
pub const FIRMA: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// Archivos mayores no se abren: un .xls o .doc real rara vez pasa de unas decenas de MB.
pub const MAX_ARCHIVO: usize = 512 << 20;

pub(crate) const CIFRADO: &str = "El archivo tiene contraseña: Oficina todavía no abre archivos cifrados.";

/// Tipo de un archivo binario antiguo por su contenido, o `None` si no lo es.
pub fn tipo(b: &[u8]) -> Option<Tipo> {
    if !b.starts_with(&FIRMA) {
        return None;
    }
    let c = cfb::Cfb::abrir(b).ok()?;
    if c.buscar("EncryptedPackage").is_some() || c.buscar("EncryptedSummary").is_some() {
        return Some(Tipo::Cifrado);
    }
    if let Some(i) = c.buscar("Workbook").or_else(|| c.buscar("Book")) {
        let w = c.leer(i)?;
        return Some(if xls::cifrado(&w) { Tipo::Cifrado } else { Tipo::Hoja });
    }
    if let Some(i) = c.buscar("WordDocument") {
        let w = c.leer(i)?;
        return Some(if doc::cifrado(&w) { Tipo::Cifrado } else { Tipo::Texto });
    }
    if c.buscar("PowerPoint Document").is_some() {
        return Some(if ppt::cifrado(&c) { Tipo::Cifrado } else { Tipo::Presentacion });
    }
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn tipo_por_flujos() {
        assert_eq!(tipo(b"no es nada"), None);
        let f = cfb::pruebas::crear(&[("EncryptedPackage", b"x"), ("EncryptionInfo", b"y")]);
        assert_eq!(tipo(&f), Some(Tipo::Cifrado));
        let f = cfb::pruebas::crear(&[("PowerPoint Document", b"x")]);
        assert_eq!(tipo(&f), Some(Tipo::Presentacion));
        // BOF de BIFF8 y luego FILEPASS: cifrado.
        let mut w = vec![0x09, 0x08, 4, 0, 0, 6, 5, 0];
        w.extend_from_slice(&[0x2F, 0, 2, 0, 1, 0]);
        let f = cfb::pruebas::crear(&[("Workbook", &w)]);
        assert_eq!(tipo(&f), Some(Tipo::Cifrado));
        let f = cfb::pruebas::crear(&[("Workbook", &w[..8])]);
        assert_eq!(tipo(&f), Some(Tipo::Hoja));
        let mut d = vec![0u8; 64];
        d[0] = 0xEC;
        d[1] = 0xA5;
        let f = cfb::pruebas::crear(&[("WordDocument", &d)]);
        assert_eq!(tipo(&f), Some(Tipo::Texto));
        d[0x0B] = 0x01;
        let f = cfb::pruebas::crear(&[("WordDocument", &d)]);
        assert_eq!(tipo(&f), Some(Tipo::Cifrado));
    }
}
