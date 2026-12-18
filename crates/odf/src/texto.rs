//! ODT ↔ DOCX.
//!
//! Los dos formatos se leen a un modelo neutro (`modelo`) y se escriben desde él.
mod docx_escribir;
mod docx_leer;
mod dom;
mod formulas;
mod modelo;
mod odt_escribir;
mod odt_leer;
#[cfg(test)]
mod pruebas;
#[cfg(test)]
mod pruebas_pagina;
use crate::{Convertido, Resultado};
pub(crate) use odt_leer::{base64, extension};

/// ODT (o su plantilla, o un `.fodt`) a DOCX, en memoria.
pub fn a_docx(odf: &[u8]) -> Resultado {
    let doc = odt_leer::leer(odf)?;
    let bytes = docx_escribir::escribir(&doc)?;
    Ok(Convertido { bytes, avisos: doc.avisos })
}

/// DOCX a ODT, en memoria. Se comprueba releyendo el resultado: si se perdiera texto, falla.
pub fn de_docx(ooxml: &[u8]) -> Resultado {
    let doc = docx_leer::leer(ooxml)?;
    let bytes = odt_escribir::escribir(&doc)?;
    let vuelta = odt_leer::leer(&bytes).map_err(|e| format!("El ODT escrito no se puede releer: {e}"))?;
    if vuelta.textos() != doc.textos() {
        return Err("La conversión a ODT perdería texto: no se ha guardado.".into());
    }
    Ok(Convertido { bytes, avisos: doc.avisos })
}

/// Empaqueta las partes. `mimetype` va siempre la primera y sin comprimir, como pide ODF.
fn zip(partes: Vec<(String, Vec<u8>)>, comprimir: bool) -> Result<Vec<u8>, String> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    let mal = |e: &dyn std::fmt::Display| format!("No se pudo empaquetar: {e}");
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let guardado = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let op = if comprimir { SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated) } else { guardado };
    for (n, b) in partes {
        z.start_file(n.as_str(), if n == "mimetype" { guardado } else { op }).map_err(|e| mal(&e))?;
        z.write_all(&b).map_err(|e| mal(&e))?;
    }
    Ok(z.finish().map_err(|e| mal(&e))?.into_inner())
}
