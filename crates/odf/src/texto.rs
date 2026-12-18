//! ODT ↔ DOCX.
use crate::Resultado;

/// ODT (o su plantilla) a DOCX, en memoria.
pub fn a_docx(_odf: &[u8]) -> Resultado {
    Err("Todavía no se pueden abrir documentos ODT.".into())
}

/// DOCX a ODT, en memoria.
pub fn de_docx(_ooxml: &[u8]) -> Resultado {
    Err("Todavía no se pueden guardar documentos ODT.".into())
}
