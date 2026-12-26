//! Saving a text document as RTF.
use crate::ui::clip_io::paint_png;

/// A DOCX as RTF, and what does not go in it.
pub fn from_docx(docx: &[u8]) -> odf::ConvResult {
    let mut fonts = render::Fonts::default();
    let mut paint = |c: &ooxml::chart::Chart, (w, h): (f32, f32)| {
        let commands = render::charts::draw(c, 0., 0., w, h, &mut fonts);
        paint_png(&commands, [0., 0., w, h], 72.)
    };
    let mut unseen = vec![];
    let docx = &crate::embedded::painted(docx.to_vec(), &mut unseen);
    let own = document::alt_chunk::dissolved(docx);
    let docx = own.as_ref().unwrap_or(docx);
    let mut c = odf::text::to_rtf_checked(docx, &mut paint, Some(|b| binary::rtf::to_docx(b).ok().map(|x| x.bytes)))?;
    c.warnings.extend(unseen);
    Ok(c)
}
