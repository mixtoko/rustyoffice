//! Word 97-2003 (.doc) a DOCX.
use crate::Resultado;

/// Traduce un .doc a DOCX en memoria.
pub fn a_docx(_b: &[u8]) -> Resultado {
    Err("Todavía no se pueden abrir documentos de Word antiguos (.doc).".into())
}

/// ¿Está cifrado? Bit `fEncrypted` de la cabecera del FIB.
pub fn cifrado(w: &[u8]) -> bool {
    w.get(0x0B).is_some_and(|b| b & 1 != 0)
}
