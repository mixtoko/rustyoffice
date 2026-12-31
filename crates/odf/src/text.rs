//! ODT ↔ DOCX.
//!
//! Both formats are read into a neutral model (`model`) and written from it.
mod borders;
mod charts;
pub mod controls;
mod changes;
mod deletions;
mod docx_write;
mod docx_read;
pub(crate) mod dom;
mod floating_tables;
mod fonts;
mod formulas;
mod frames;
mod forms;
mod header_height;
mod table_gaps;
mod indents;
mod joints;
mod behind;
pub(crate) mod kept;
mod odf_fields;
mod header_back;
mod index_source;
mod page_layout;
mod linked;
mod letter_features;
mod looks;
pub use looks::{first_uneven_in_docx, uneven_in_docx, SOME_SIDES};
mod marks;
mod master;
pub use master::{arranged, chapter_mark, chapters, is_master, master_to_docx, pieces, Chapter, Piece, Put};
pub(crate) mod properties;
mod protection;
mod unsaid;
mod model;
mod objects;
mod named_sections;
pub(crate) mod odt_write;
mod references;
mod rtf_write;
mod ruby;
mod separators;
mod odt_read;
mod typography;
mod user_fields;
pub(crate) mod word_kept;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod linked_tests;
#[cfg(test)]
mod tests_rtl;
#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod part_columns_tests;
#[cfg(test)]
mod fidelity_tests;
#[cfg(test)]
mod kept_tests;
#[cfg(test)]
#[path = "text/behind_tests.rs"]
mod behind_tests;
#[cfg(test)]
mod letters_tests;
#[cfg(test)]
mod ruby_tests;
#[cfg(test)]
mod tests_typography;
#[cfg(test)]
mod tests_indents;
#[cfg(test)]
mod tests_shapes;
#[cfg(test)]
mod tests_roundtrip;
#[cfg(test)]
mod quiet_tests;
#[cfg(test)]
mod word_kept_tests;
#[cfg(test)]
mod tests_sections;
#[cfg(test)]
mod tests_tools;
#[cfg(test)]
mod tests_breaks;
#[cfg(test)]
mod tests_format;
#[cfg(test)]
mod references_tests;
#[cfg(test)]
mod user_fields_tests;
use crate::{Converted, ConvResult};
pub(crate) use odt_read::{base64, clip_of, extension};

/// ODT (or its template, or a `.fodt`) to DOCX, in memory.
pub fn to_docx(odf: &[u8]) -> ConvResult {
    crate::allowance::whole_of(odf, || to_docx_inside(odf))
}
fn to_docx_inside(odf: &[u8]) -> ConvResult {
    let doc = odt_read::read(odf)?;
    let bytes = docx_write::write(&doc)?;
    Ok(Converted { bytes, warnings: doc.warnings })
}

/// The same for a DOCX that goes as it is to other programs, inside another file.
pub(crate) fn to_docx_for_others(odf: &[u8]) -> ConvResult {
    crate::allowance::whole_of(odf, || to_docx_for_others_inside(odf))
}
fn to_docx_for_others_inside(odf: &[u8]) -> ConvResult {
    let doc = odt_read::read(odf)?;
    let bytes = docx_write::write_for(&doc, true)?;
    Ok(Converted { bytes, warnings: doc.warnings })
}

/// Said of a file with something in it that was not read: saving it would lose that.
pub const UNREAD: &str = "Hay texto eliminado que no se ha podido leer.";

/// DOCX to ODT, in memory. Checked by reading the result back: if text were lost, it fails.
pub fn from_docx(ooxml: &[u8]) -> ConvResult {
    from_docx_counted(ooxml, None)
}
/// What a field that ODF does not have says in a section, by the number of this and its instruction.
pub type InSection<'a> = &'a dyn Fn(usize, &str) -> Option<String>;
/// The same, with what the fields about each section say: a header that several of them share has a
/// single result in a DOCX, and in ODF each one has its own.
pub fn from_docx_counted(ooxml: &[u8], say: Option<InSection>) -> ConvResult {
    crate::allowance::whole(|| from_docx_inside(ooxml, say))
}
fn from_docx_inside(ooxml: &[u8], say: Option<InSection>) -> ConvResult {
    let work = crate::objects::Work::begin();
    let mut doc = docx_read::read(ooxml)?;
    if let Some(f) = say {
        forms::say_in_sections(&mut doc, f);
    }
    doc.fit_odf();
    letter_features::into_names(&mut doc);
    doc.ends_before();
    doc.breaks_for_odf();
    if doc.changed_breaks(true) {
        doc.warn(changes::BREAKS);
    }
    let bytes = odt_write::write(&doc)?;
    if controls::left_as_pictures(&doc.media, &bytes) {
        doc.warn(controls::AS_PICTURES);
    }
    // What is compared, so that the text is not twice in memory.
    let (before, texts, breaks) = (doc.shapes(), doc.texts(), doc.deleted_breaks());
    let stranded = doc.sections.iter().any(|s| floating_tables::stranded(&s.blocks));
    let formats = doc.sections.iter().any(|s| deletions::formats_in_deleted(&s.blocks));
    let decided = doc.has_changes().then(|| [true, false].map(|a| doc.decided(a)));
    let ends_empty = doc.sections.last().is_some_and(|s| s.blocks.is_empty());
    doc.sections = vec![];
    let roundtrip = odt_read::read(&bytes).map_err(|e| format!("El ODT escrito no se puede releer: {e}"))?;
    let after = roundtrip.shapes();
    if after.0 < before.0 {
        doc.warn("Alguna forma de dibujo no se guarda en ODT.");
    }
    if stranded {
        doc.warn(floating_tables::IN_PLACE);
    }
    if formats {
        doc.warn("Los cambios de formato apuntados dentro de texto eliminado no se guardan en ODT.");
    }
    if roundtrip.deleted_breaks() < breaks {
        doc.warn("Algún salto de párrafo eliminado queda en el ODT sin marcar como eliminado.");
    } else if decided.is_some_and(|d| d != [true, false].map(|a| roundtrip.decided(a))) {
        doc.warn(changes::NOT_THE_SAME);
    }
    // A last section with nothing in it has to have a paragraph in ODT.
    let mut read = roundtrip.texts();
    if ends_empty && read.len() == texts.len() + 1 && read.last().is_some_and(|t| t.is_empty()) {
        read.pop();
    }
    if read != texts || before.1 != after.1 {
        return Err(match ooxml::first_difference(&texts, &read).or_else(|| ooxml::first_difference(&before.1, &after.1)) {
            Some(t) => format!("La conversión a ODT perdería texto en «{t}»: no se ha guardado."),
            None => "La conversión a ODT perdería texto: no se ha guardado.".into(),
        });
    }
    Ok(Converted { bytes, warnings: work.with_lost(doc.warnings) })
}

pub use looks::rtf_number;
pub use rtf_write::language_of;

/// Paints a chart, at that size in points, as a PNG.
pub type PaintChart<'a> = &'a mut dyn FnMut(&ooxml::chart::Chart, (f32, f32)) -> Option<Vec<u8>>;

/// DOCX to RTF. Its charts go as pictures, which `paint` makes.
pub fn to_rtf(ooxml: &[u8], paint: PaintChart) -> ConvResult {
    to_rtf_checked(ooxml, paint, None, None)
}
/// The same and, if there are tracked changes, whether `again`, which makes a DOCX of the RTF, gives
/// them back: [`changes::NOT_THE_SAME`] says it if it does not.
pub fn to_rtf_checked(ooxml: &[u8], paint: PaintChart, again: Option<fn(&[u8]) -> Option<Vec<u8>>>, say: Option<InSection>) -> ConvResult {
    crate::allowance::whole(|| to_rtf_inside(ooxml, paint, again, say))
}
fn to_rtf_inside(ooxml: &[u8], paint: PaintChart, again: Option<fn(&[u8]) -> Option<Vec<u8>>>, say: Option<InSection>) -> ConvResult {
    let mut doc = docx_read::read_painting(ooxml, Some(paint))?;
    if let Some(f) = say {
        forms::say_in_sections(&mut doc, f);
    }
    let was = again.filter(|_| doc.has_changes()).map(|f| (f, [true, false].map(|a| doc.decided(a))));
    doc.ends_before();
    protection::said_in_rtf(&mut doc);
    let (text, more) = rtf_write::write(&doc);
    // What the reader says is about where it was thought to go.
    if doc.changed_breaks(false) {
        doc.warn(changes::BREAKS);
    }
    if doc.begins_with_changed_break() {
        doc.warn(changes::FIRST_BREAK);
    }
    let mut warnings: Vec<String> = doc.warnings.iter().filter(|w| !w.contains("bibliográficas")).filter_map(|w| unsaid::in_rtf(w)).collect();
    drop(doc);
    warnings.extend(more.into_iter().map(String::from));
    let bytes = text.into_bytes();
    if let Some((again, was)) = was {
        let now = again(&bytes).and_then(|b| docx_read::read(&b).ok()).map(|d| [true, false].map(|a| d.decided(a)));
        if now != Some(was) {
            warnings.push(changes::NOT_THE_SAME.into());
        }
    }
    Ok(Converted { bytes, warnings })
}
/// Whether two DOCX have the same text, paragraph by paragraph and leaving out the empty ones.
pub fn same_text(a: &[u8], b: &[u8]) -> bool {
    let read = |x: &[u8]| {
        let d = docx_read::read(x).ok()?;
        let clean = |v: Vec<String>| v.into_iter().map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty()).collect::<Vec<_>>();
        Some((clean(d.texts()), clean(d.shapes().1).len()))
    };
    matches!((read(a), read(b)), (Some(x), Some(y)) if x.0 == y.0)
}

/// Packs the parts. `mimetype` always goes first and uncompressed, as ODF requires.
pub(crate) fn zip(parts: Vec<(String, Vec<u8>)>, compress: bool) -> Result<Vec<u8>, String> {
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
