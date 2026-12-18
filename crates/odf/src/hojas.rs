//! ODS ↔ XLSX.
use crate::Resultado;

/// ODS (o su plantilla) a XLSX, en memoria.
pub fn a_xlsx(_odf: &[u8]) -> Resultado {
    Err("Todavía no se pueden abrir hojas ODS.".into())
}

/// XLSX a ODS, en memoria.
pub fn de_xlsx(_ooxml: &[u8]) -> Resultado {
    Err("Todavía no se pueden guardar hojas ODS.".into())
}
