//! Formatos binarios antiguos de Office (Word 97-2003, Excel 97-2003 y PowerPoint 97-2003).
//!
//! Igual que con ODF, los motores solo hablan OOXML: aquí se traduce en memoria un `.doc`,
//! `.xls` o `.ppt` a su equivalente moderno. Solo se lee: al guardar, la app propone el
//! formato moderno. Lo que no se traduce se anuncia en `avisos`.
pub mod doc;
pub mod ppt;
pub mod xls;

pub use odf::{Convertido, Resultado};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Texto,
    Hoja,
    Presentacion,
    /// Un OOXML cifrado con contraseña, que también va en un contenedor compuesto.
    Cifrado,
}

/// Firma de un archivo compuesto de OLE (CFB).
pub const FIRMA: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

/// Tipo de un archivo binario antiguo por su contenido, o `None` si no lo es.
pub fn tipo(b: &[u8]) -> Option<Tipo> {
    if !b.starts_with(&FIRMA) {
        return None;
    }
    // Lo decide el nombre de los flujos del contenedor; eso lo hace quien implemente el lector.
    None
}
