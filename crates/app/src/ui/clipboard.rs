//! What PRIMARY needs from the app (X11, and Wayland where the compositor has it): the selected
//! text, in a document, a RustyImpress text box or any field being typed in (dialogs, the search
//! bar, the formula bar), and where a middle click pastes. Also images pasted from other programs.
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
            && self.equation.is_none()
            && self.filter.is_none()
            && self.merge.is_none()
    }
    /// The field being typed in, wherever it is.
    fn typing_field(&mut self) -> Option<FieldId> {
        if let Some(c) = self.focus {
            return Some(c);
        }
        if self.common_field().is_some() {
            return Some(FieldId::Common);
        }
        if let Some(i) = self.dialog_text_focus() {
            return Some(FieldId::Dialog(i));
        }
        if self.equation.is_some() {
            return Some(FieldId::Equation);
        }
        if self.filter.is_some() {
            return Some(FieldId::Filter);
        }
        if self.sheet_name.is_some() {
            return Some(FieldId::SheetName);
        }
        if self.is_editing() {
            return Some(FieldId::Cell);
        }
        if self.slides().is_some_and(|v| v.notes_field.is_some()) {
            return Some(FieldId::Notes);
        }
        None
    }
    /// Whether some text is selected: cheap, it runs after every click and key.
    pub fn has_text_selection(&mut self) -> bool {
        if let Some(c) = self.typing_field() {
            return self.field(c).is_some_and(|c| c.cur != c.anchor);
        }
        if let Some(v) = self.slides() {
            return v.text_selected();
        }
        if self.writes_in_shape() {
            return self.written_selection().is_some();
        }
        self.writer().is_some_and(|v| v.has_selection())
    }
    /// The selected text, only when another program asks for it.
    pub fn primary_text(&mut self) -> Option<String> {
        let s = if let Some(c) = self.typing_field() {
            self.field(c)?.selected().to_string()
        } else if let Some(v) = self.slides() {
            v.selected_text()?
        } else if self.writes_in_shape() {
            self.written_selection()?
        } else {
            self.writer()?.copy()
        };
        (!s.is_empty()).then_some(s)
    }
    /// A middle click on a document, a text box being edited or a text field puts the cursor
    /// there before pasting PRIMARY, as in other X11 programs. False where it does not paste
    /// (tabs, bars, buttons), so the click keeps its other uses.
    pub fn place_for_primary_paste(&mut self, x: f32, y: f32) -> bool {
        let click = |a: &mut App| {
            // A plain click: what it would ask of the window (a link, say) is not wanted here.
            let _ = a.press(x, y, Mods::default(), 1);
            let _ = a.release(x, y);
        };
        if self.show.is_none() && self.menu.is_none() && self.prompt.is_none() {
            if let Some(Action::TextField(c)) = self.area(x, y) {
                click(self);
                return self.field(c).is_some();
            }
        }
        if !self.nothing_over() || !inside(self.content, x, y) || self.area(x, y).is_some() {
            return false;
        }
        if let Some(v) = self.slides() {
            // Only into the text box being written in: elsewhere the click would change the selection.
            if !v.editing_at(x, y) {
                return false;
            }
            click(self);
            return self.slides().is_some_and(|v| v.text_selected() || v.editing_at(x, y));
        }
        let writer = matches!(self.view(), Some(View::Word(v)) if v.slides.is_none());
        if !writer && !matches!(self.view(), Some(View::Sheet(_))) {
            return false;
        }
        click(self);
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
        let (w, h) = crate::clip::own_size(&b, (w, h));
        match self.view() {
            Some(View::Word(v)) if v.slides.is_none() => {
                if let Err(e) = self.prepare_word() {
                    return self.notify(e);
                }
                self.edit_word(|e, s| e.paste_in_gap(s, |e| e.insert_image(s, b, ext, w, h)));
            }
            Some(View::Sheet(_)) => {
                if !self.can_edit() {
                    return;
                }
                let Some((sheet, _, cell)) = self.active() else { return };
                let k = self.edit(|e, v| e.insert_image(&mut v.workbook, sheet, cell, b, ext, (w, h)));
                k.into_iter().for_each(|k| self.choose_picture(k));
            }
            Some(View::Slides(_)) => {
                self.with_slides(|v, f| v.insert_object(f, impress::placing::Fit::pixels(w, h), |e, i, _| e.insert_image(i, b, ext, w, h)));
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
        let tmp = testdir::TempDir::new("clipboard");
        let p = tmp.join("clip.docx");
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
        assert_eq!(b.app.primary_text().as_deref(), Some("hola mundo"), "the search opens with it");
        b.app.key(Key::Backspace, Mods::default(), None);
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

    #[test]
    fn primary_in_text_fields_of_bars_and_dialogs() {
        let mut b = writer();
        b.app.key(Key::Char('f'), Mods { ctrl: true, ..Default::default() }, None);
        for c in "mun".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
        b.app.key(Key::Home, Mods { shift: false, ..Default::default() }, None);
        b.app.key(Key::End, Mods { shift: true, ..Default::default() }, None);
        assert!(b.app.has_text_selection());
        assert_eq!(b.app.primary_text().as_deref(), Some("mun"));
        // A middle click on the field puts the cursor there and pastes into it, not the document.
        b.paint();
        let f = b.app.areas.iter().find(|a| a.1 == Action::TextField(FieldId::Search)).map(|a| a.0).expect("the find field is drawn");
        assert!(b.app.place_for_primary_paste(f[0] + f[2] - 2., f[1] + f[3] / 2.));
        b.app.paste("do");
        assert_eq!(b.app.query.as_ref().map(|q| q.text.as_str()), Some("mundo"));
        assert_eq!(b.app.writer().unwrap().copy(), "", "the document is untouched");
    }

    #[test]
    fn primary_in_a_slide_text_box() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.paint();
        // A click on the empty title starts writing in it.
        let (id, c) = {
            let v = b.app.slides().unwrap();
            let f = v.shapes()[0].clone();
            (f.id, v.to_screen(Some(&f), (f.bbox[0] + f.bbox[2] / 2., f.bbox[1] + f.bbox[3] / 2.)))
        };
        b.app.press(c.0, c.1, Mods::default(), 1);
        b.app.release(c.0, c.1);
        for ch in "hola".chars() {
            b.app.key(Key::Char(ch), Mods::default(), Some(&ch.to_string()));
        }
        b.paint();
        assert!(!b.app.has_text_selection());
        b.app.key(Key::Home, Mods { shift: true, ..Default::default() }, None);
        assert!(b.app.has_text_selection());
        assert_eq!(b.app.primary_text().as_deref(), Some("hola"));
        // Outside the box the middle click does nothing; inside, it pastes where it points.
        assert!(!b.app.place_for_primary_paste(b.app.content[0] + 3., b.app.content[1] + b.app.content[3] - 3.));
        assert!(b.app.slides().unwrap().text.is_some(), "still writing");
        assert!(b.app.place_for_primary_paste(c.0, c.1));
        b.app.paste("¡");
        b.paint();
        b.app.key(Key::Char('a'), Mods { ctrl: true, ..Default::default() }, Some("a"));
        let t = b.app.primary_text().unwrap_or_default();
        assert!(t.contains('¡') && t.replace('¡', "") == "hola", "{t}");
        assert!(b.app.slides().unwrap().shape(id).is_some());
    }
}
