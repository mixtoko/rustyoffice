//! ODP ↔ PPTX.
use crate::Resultado;

/// ODP (o su plantilla) a PPTX, en memoria.
pub fn a_pptx(_odf: &[u8]) -> Resultado {
    Err("Todavía no se pueden abrir presentaciones ODP.".into())
}

/// PPTX a ODP, en memoria.
pub fn de_pptx(_ooxml: &[u8]) -> Resultado {
    Err("Todavía no se pueden guardar presentaciones ODP.".into())
}
