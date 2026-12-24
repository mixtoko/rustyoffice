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
    let mut c = odf::text::to_rtf(docx, &mut paint)?;
    c.warnings.extend(unseen);
    let again = || binary::rtf::to_docx(&c.bytes).ok().map(|x| x.bytes);
    let lost = odf::text::changes_lost(docx, again);
    c.warnings.extend(lost.map(String::from));
    Ok(c)
}
