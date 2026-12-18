//! Excel 97-2003 (.xls) a XLSX.
use crate::Resultado;

/// Traduce un .xls a XLSX en memoria.
pub fn a_xlsx(_b: &[u8]) -> Resultado {
    Err("Todavía no se pueden abrir hojas de Excel antiguas (.xls).".into())
}
