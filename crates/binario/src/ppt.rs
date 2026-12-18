//! PowerPoint 97-2003 (.ppt) a PPTX.
use crate::Resultado;

/// Traduce un .ppt a PPTX en memoria.
pub fn a_pptx(_b: &[u8]) -> Resultado {
    Err("Todavía no se pueden abrir presentaciones de PowerPoint antiguas (.ppt).".into())
}
