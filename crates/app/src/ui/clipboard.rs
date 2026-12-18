//! What the X11 clipboard needs from the app: the selected text for PRIMARY, where a middle
//! click pastes, and images pasted from another program.
use super::*;

impl App {
    fn writer(&self) -> Option<&crate::word_view::WordView> {
        match self.view() {
            Some(View::Word(v)) if v.slides.is_none() => Some(v),
            _ => None,
        }
    }
    /// Nothing over the document that a click or a paste would go to instead.
    pub(super) fn nothing_over(&mut self) -> bool {
        self.show.is_none()
            && self.menu.is_none()
            && self.prompt.is_none()
            && self.dialog.is_none()
            && self.writer.dialog.is_none()
            && self.common.dialog.is_none()
            && self.imp.dialog.is_none()
            && !self.data.opened()
            && self.header_footer_panel.is_none()
            && self.equation.is_none()
            && self.filter.is_none()
            && self.merge.is_none()
    }
    /// Whether some text is selected: cheap, it runs after every click and key.
    pub fn has_text_selection(&mut self) -> bool {
        if let Some(c) = self.focus {
            return self.field(c).is_some_and(|c| c.cur != c.anchor);
        }
        if let Some(c) = self.common_field() {
            return c.cur != c.anchor;
        }
        self.writer().is_some_and(|v| v.has_selection())
    }
    /// The selected text, only when another program asks for it.
    pub fn primary_text(&mut self) -> Option<String> {
        let s = if let Some(c) = self.focus {
            self.field(c)?.selected().to_string()
        } else if let Some(c) = self.common_field() {
            c.selected().to_string()
        } else {
            self.writer()?.copy()
        };
        (!s.is_empty()).then_some(s)
    }
    /// A middle click on a document puts the cursor there before pasting PRIMARY, as in other
    /// X11 programs. False where it does not paste (tabs, bars, dialogs).
    pub fn place_for_primary_paste(&mut self, x: f32, y: f32) -> bool {
        if !self.nothing_over() || !inside(self.content, x, y) || self.area(x, y).is_some() {
            return false;
        }
        let writer = matches!(self.view(), Some(View::Word(v)) if v.slides.is_none());
        if !writer && !matches!(self.view(), Some(View::Sheet(_))) {
            return false;
        }
        // A plain click: what it would ask of the window (a link, say) is not wanted here.
        let _ = self.press(x, y, Mods::default(), 1);
        let _ = self.release(x, y);
        self.nothing_over()
    }
    /// An image from another program's clipboard, where the cursor or the active cell is.
    pub fn paste_image(&mut self, b: Vec<u8>) {
        if !self.nothing_over() || self.focus.is_some() || self.query.is_some() {
            return;
        }
        if b.len() > 50 << 20 {
            return self.notify(trf!("No se ha insertado: {}", crate::lang::tr("la imagen es demasiado grande")));
        }
        let Some((w, h, ext)) = render::image_size(&b) else {
            return self.notify(trf!("No se ha insertado: {}", crate::lang::tr("ese archivo no es una imagen PNG, JPEG, GIF o BMP")));
        };
        match self.view() {
            Some(View::Word(v)) if v.slides.is_none() => {
                if let Err(e) = self.prepare_word() {
                    return self.notify(e);
                }
                self.edit_word(|e, s| e.insert_image(s, b, ext, w, h));
            }
            Some(View::Sheet(_)) => {
                if !self.can_edit() {
                    return;
                }
                let Some((sheet, _, cell)) = self.active() else { return };
                self.edit(|e, v| e.insert_image(&mut v.workbook, sheet, cell, b, ext, (w, h)));
            }
            Some(View::Slides(_)) => {
                self.with_slides(|v, _| {
                    v.leave_text();
                    let n = v.editor.as_mut().ok_or("no se puede editar")?.insert_image(v.current, b, ext, w, h)?;
                    v.sel = vec![n];
                    Ok(())
                });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn png() -> Vec<u8> {
        let mut v = vec![];
        image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
        v
    }
    fn writer() -> Bench {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        for c in "hola mundo".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
        b
    }
    fn images_in_writer(b: &mut Bench) -> usize {
        let bytes = b.app.tabs[b.app.current].bytes().unwrap();
        let p = std::env::temp_dir().join(format!("rustyoffice-clip-{}.docx", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        let d = document::Document::open(&p).unwrap();
        std::fs::remove_file(p).unwrap();
        let mut n = 0;
        document::paragraphs(&d.sections[0].blocks, &mut |p| n += p.chunks.iter().filter(|t| matches!(t.content, document::RunContent::Object(_))).count());
        n
    }

    #[test]
    fn primary_follows_the_writer_selection() {
        let mut b = writer();
        assert!(!b.app.has_text_selection());
        assert_eq!(b.app.primary_text(), None);
        b.app.make(Action::All);
        assert!(b.app.has_text_selection());
        assert_eq!(b.app.primary_text().as_deref(), Some("hola mundo"));
        // A field with the focus wins over the document behind it.
        b.app.key(Key::Char('f'), Mods { ctrl: true, ..Default::default() }, None);
        assert!(!b.app.has_text_selection(), "the empty find field has no selection");
    }

    #[test]
    fn middle_click_only_pastes_on_the_document() {
        let mut b = writer();
        let [x, y, w, h] = b.app.content;
        assert!(!b.app.place_for_primary_paste(5., 5.), "the tab bar is not a place to paste");
        assert!(b.app.place_for_primary_paste(x + w / 2., y + h / 2.));
        b.app.paste("!");
        assert!(b.app.writer().unwrap().copy().is_empty() && b.app.primary_text().is_none());
        b.app.make(Action::All);
        assert_eq!(b.app.primary_text().as_deref(), Some("hola mundo!"));
    }

    #[test]
    fn pasted_images_go_into_the_document() {
        let mut b = writer();
        b.app.paste_image(b"not an image".to_vec());
        assert!(b.app.tabs[b.app.current].note.is_some(), "says why");
        assert_eq!(images_in_writer(&mut b), 0);
        b.app.paste_image(png());
        assert_eq!(images_in_writer(&mut b), 1);

        let mut c = Bench::new();
        c.action(Action::New);
        c.paint();
        c.app.paste_image(png());
        let Some(View::Sheet(v)) = c.app.view() else { panic!("not a sheet") };
        assert_eq!(v.workbook.sheets[v.idx].objects.len(), 1);
    }
}
