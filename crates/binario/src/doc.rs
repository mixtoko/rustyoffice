//! Word 97-2003 (.doc) a DOCX.
use crate::Resultado;

/// Traduce un .doc a DOCX en memoria.
pub fn a_docx(_b: &[u8]) -> Resultado {
    Err("Todavía no se pueden abrir documentos de Word antiguos (.doc).".into())
}
