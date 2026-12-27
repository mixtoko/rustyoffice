//! What is copied, pasted in a document as a picture: the one that the clipboard has or, if it only
//! has text or cells, a picture of how they look, as wide as the text here at most.
use super::*;
use crate::clip::{self, Source};
use document::edit::{Editor, PageSetup};

/// The tallest page there is: what does not fit in it is not a picture that anybody could read.
const TALL: f32 = 3000.;
const LONG: &str = "Lo copiado es demasiado largo para una imagen: copia menos";

impl App {
    /// Asks the window for the clipboard.
    pub(super) fn ask_picture(&mut self) -> Option<WindowCommand> {
        if !self.can_edit() {
            return None;
        }
        self.values_only = false;
        self.shared.as_picture = true;
        Some(WindowCommand::Paste)
    }
    pub(super) fn paste_as_picture(&mut self, c: &mut dyn Source) {
        let text = c.text().filter(|t| !t.trim().is_empty());
        let own = c.read(clip::SHAPES).filter(|_| text.is_some()).and_then(|b| writer_clip::package(&b));
        // Text with drawings, copied in a document: its picture would be only that of one of them.
        if let Some(b) = if own.is_some() { None } else { c.image() } {
            return self.paste_image(b);
        }
        let room = match self.view() {
            Some(View::Word(v)) => v.editor().and_then(|e| Some(e.room_in_line(v.selection().ok()?.1)[0])),
            _ => None,
        }
        .unwrap_or(450.);
        let html = c.html().or_else(|| c.rtf_as_html());
        if own.is_none() && html.is_none() && text.is_none() {
            return self.notify("No hay nada copiado que se pueda pegar aquí");
        }
        let fonts = &mut self.fonts;
        let png = clip::guarded(std::panic::AssertUnwindSafe(|| Some(looks(own, html, text.as_deref().unwrap_or_default(), room, fonts))));
        match png.unwrap_or_else(|| Err("no se ha podido hacer".into())) {
            Ok(b) => self.paste_image(b),
            Err(e) => self.notify(e),
        }
    }
}
/// Written in an empty document and painted.
fn looks(own: Option<(ooxml::Package, bool)>, html: Option<String>, text: &str, room: f32, fonts: &mut Fonts) -> Result<Vec<u8>, String> {
    let mut e = Editor::blank();
    let s = e.start();
    let page = PageSetup { width: room.clamp(36., 2900.), height: TALL, margin: [0.; 4], gutter: 0., header_dist: 0., footer_dist: 0., ..PageSetup::from_section(&e.doc.sections[0]) };
    e.page_format((s, s), &page)?;
    let done = match own {
        Some((q, partial)) => e.paste_carried((s, s), q, partial, true).is_ok(),
        None => false,
    };
    if !done && html.is_none_or(|h| e.paste_html_as((s, s), &h, true).is_err()) {
        e.paste_text((s, s), text)?;
    }
    let mut pages = vec![];
    // Two are enough to know that it does not fit.
    let _ = layout::layout_first(&e.doc, fonts, 2, &mut pages);
    if pages.is_empty() {
        pages = layout::layout(&e.doc, fonts);
    }
    if pages.len() > 1 {
        return Err(LONG.into());
    }
    let p = pages.pop().ok_or("no se ha podido hacer")?;
    let b = render::sprite::bounds(&p.commands).ok_or("No hay nada copiado que se pueda pegar aquí")?;
    // A little around, for the letters that lean out of their place.
    let area = [b[0] - 1., b[1] - 1., b[2] - b[0] + 2., b[3] - b[1] + 2.];
    clip_io::paint_png(&p.commands, area, 72.).ok_or_else(|| "no se ha podido hacer".into())
}

#[cfg(test)]
#[path = "as_picture_tests.rs"]
mod tests;
