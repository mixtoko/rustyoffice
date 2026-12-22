//! ODT ↔ DOCX.
//!
//! Both formats are read into a neutral model (`model`) and written from it.
mod charts;
mod docx_write;
mod docx_read;
pub(crate) mod dom;
mod formulas;
mod forms;
mod model;
mod named_sections;
mod odt_write;
mod references;
mod odt_read;
mod typography;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_rtl;
#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod fidelity_tests;
#[cfg(test)]
mod tests_typography;
#[cfg(test)]
mod tests_shapes;
#[cfg(test)]
mod tests_sections;
#[cfg(test)]
mod tests_tools;
#[cfg(test)]
mod tests_format;
#[cfg(test)]
mod references_tests;
use crate::{Converted, ConvResult};
pub(crate) use odt_read::{base64, extension};

/// ODT (or its template, or a `.fodt`) to DOCX, in memory.
pub fn to_docx(odf: &[u8]) -> ConvResult {
    let doc = odt_read::read(odf)?;
    let bytes = docx_write::write(&doc)?;
    Ok(Converted { bytes, warnings: doc.warnings })
}

/// DOCX to ODT, in memory. Checked by reading the result back: if text were lost, it fails.
pub fn from_docx(ooxml: &[u8]) -> ConvResult {
    let mut doc = docx_read::read(ooxml)?;
    let bytes = odt_write::write(&doc)?;
    let roundtrip = odt_read::read(&bytes).map_err(|e| format!("El ODT escrito no se puede releer: {e}"))?;
    let (before, after) = (doc.shapes(), roundtrip.shapes());
    if after.0 < before.0 {
        doc.warn("Alguna forma de dibujo no se guarda en ODT.");
    }
    if roundtrip.texts() != doc.texts() || before.1 != after.1 {
        return Err("La conversión a ODT perdería texto: no se ha guardado.".into());
    }
    Ok(Converted { bytes, warnings: doc.warnings })
}

/// Packs the parts. `mimetype` always goes first and uncompressed, as ODF requires.
fn zip(parts: Vec<(String, Vec<u8>)>, compress: bool) -> Result<Vec<u8>, String> {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    let bad = |e: &dyn std::fmt::Display| format!("No se pudo empaquetar: {e}");
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let saved = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let op = if compress { SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated) } else { saved };
    for (n, b) in parts {
        z.start_file(n.as_str(), if n == "mimetype" { saved } else { op }).map_err(|e| bad(&e))?;
        z.write_all(&b).map_err(|e| bad(&e))?;
    }
    Ok(z.finish().map_err(|e| bad(&e))?.into_inner())
}
