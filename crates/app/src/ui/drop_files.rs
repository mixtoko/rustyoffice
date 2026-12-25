//! Files dropped on the window. Pictures dropped on an open document, sheet or slide go into it,
//! where they fall and one after another; anything else, or out of the page, opens.
use super::*;

impl App {
    pub(super) fn dropped(&mut self, files: Vec<PathBuf>, at: Option<(f32, f32)>) {
        self.dropping = false;
        if let Some((x, y)) = at {
            self.enter_pane(x, y);
        }
        let takes = self.takes_pictures() && at.is_none_or(|(x, y)| inside(self.content, x, y));
        let (pictures, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|p| takes && pictures::is_picture(p) && p.is_file());
        if !pictures.is_empty() {
            match self.view() {
                Some(View::Word(_)) => self.drop_in_text(&pictures, at),
                Some(View::Sheet(_)) => self.drop_in_sheet(&pictures, at),
                _ => self.drop_in_slide(&pictures, at),
            }
        }
        others.into_iter().for_each(|p| self.open(p));
    }
    /// What the window says while files are held over it.
    pub(super) fn drop_hint(&self) -> &'static str {
        if self.is_document() { "Suelta para abrir, o una imagen para insertarla aquí" } else { "Suelta para abrir" }
    }
    fn is_document(&self) -> bool {
        match self.view() {
            Some(View::Word(v)) => v.slides.is_none(),
            Some(View::Sheet(_) | View::Slides(_)) => true,
            _ => false,
        }
    }
    fn takes_pictures(&mut self) -> bool {
        self.is_document() && self.nothing_over()
    }
    fn picture_dropped(&mut self, path: &Path) -> Option<pictures::Picture> {
        match pictures::from_file(path, &mut self.fonts) {
            Ok(p) => Some(p),
            Err(e) => {
                self.notify(trf!("No se ha insertado: {}", crate::lang::tr(&e)));
                None
            }
        }
    }

    fn drop_in_text(&mut self, files: &[PathBuf], at: Option<(f32, f32)>) {
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        if let (Some((x, y)), Some(View::Word(v))) = (at, self.tabs.get_mut(self.current).map(|p| &mut p.view)) {
            v.press(x, y, false, 1);
        }
        for path in files {
            let Some(p) = self.picture_dropped(path) else { continue };
            // After the picture before, instead of in its place.
            self.edit_word(|e, s| e.insert_picture((s.1, s.1), p.bytes, p.svg, p.ext, p.size.0, p.size.1));
            if let Some(n) = p.note {
                self.notify(n);
            }
        }
    }

    fn drop_in_sheet(&mut self, files: &[PathBuf], at: Option<(f32, f32)>) {
        if !self.can_edit() {
            return;
        }
        let Some((sheet, _, active)) = self.active() else { return };
        let place = at.and_then(|(x, y)| self.sheet_view()?.place(x, y));
        // On a header, the first cell of that row or column.
        let mut cell = place.map_or(active, |(f, c)| (f.unwrap_or(0), c.unwrap_or(0)));
        for path in files {
            let Some(p) = self.picture_dropped(path) else { continue };
            let Some(k) = self.edit(|e, v| e.insert_picture(&mut v.workbook, sheet, cell, p.bytes, p.svg, p.ext, p.size)) else { return };
            self.choose_picture(k);
            if let Some(n) = p.note {
                self.notify(n);
            }
            // The next one goes below, in the first row it does not cover.
            let below = self.sheet_view().and_then(|v| {
                let h = v.sheet()?;
                let b = spreadsheet::objects::bbox(&h, &h.objects.get(k)?.anchor);
                Some(h.height.index(b[1] + b[3], spreadsheet::MAX_ROWS) + 1)
            });
            cell.0 = below.unwrap_or(cell.0 + 1).min(spreadsheet::MAX_ROWS - 1);
        }
    }

    fn drop_in_slide(&mut self, files: &[PathBuf], at: Option<(f32, f32)>) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        // On a thumbnail, in the middle of that slide.
        let mut on = None;
        if let (Some((x, y)), Some(v)) = (at, self.slides()) {
            if let Some(i) = v.thumb_at(x, y) {
                let _ = v.go_to(i);
            } else if v.on_page(x, y) {
                on = Some(v.to_slide(x, y));
            }
        }
        for (k, path) in files.iter().enumerate() {
            // Each one a bit further, so that all can be seen and taken.
            let on = on.map(|(x, y)| (x + 18. * k as f32, y + 18. * k as f32));
            if self.import_svg_at(path, on) {
                continue;
            }
            let Some(p) = self.picture_dropped(path) else { continue };
            self.with_slides(|v, f| v.insert_object_at(f, impress::placing::Fit::pixels(p.size.0, p.size.1), on, |e, i, _| e.insert_image(i, p.bytes, p.ext, p.size.0, p.size.1)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    /// A bench with a new file of a kind, and two pictures and a text to drop.
    fn ready(new: fn(&mut App)) -> (Bench, testdir::TempDir, Vec<PathBuf>) {
        let d = testdir::TempDir::new("drop-files");
        let mut v = vec![];
        for (n, w) in [("a.png", 80), ("b.png", 40)] {
            let p = d.join(n);
            std::fs::write(&p, crate::clip::encode_png(&image::RgbaImage::from_pixel(w, 40, image::Rgba([200, 30, 30, 255]))).unwrap()).unwrap();
            v.push(p);
        }
        let p = d.join("c.txt");
        std::fs::write(&p, "hola").unwrap();
        v.push(p);
        let mut b = Bench::new();
        new(&mut b.app);
        b.paint();
        (b, d, v)
    }
    fn centre(b: &Bench) -> (f32, f32) {
        let [x, y, w, h] = b.app.content;
        (x + w / 2., y + h / 2.)
    }

    #[test]
    fn in_the_text_where_they_fall() {
        let (mut b, _d, files) = ready(App::new_document);
        for c in "uno dos".chars() {
            b.app.key(Key::Char(c), Mods::default(), Some(&c.to_string()));
        }
        b.paint();
        // To the left of the page: before the text.
        let [x, y, _, h] = b.app.content;
        let (x, y) = (x + 2., y + h / 3.);
        b.app.handle_event(Event::Dropped(files, Some((x, y))));
        b.paint();
        assert_eq!(b.app.tabs.len(), 2, "the text opens apart");
        b.app.choose(0);
        let Some(View::Word(v)) = b.app.view() else { panic!() };
        let mut found = vec![];
        document::paragraphs(&v.editor().unwrap().doc.sections[0].blocks, &mut |p| {
            for c in &p.chunks {
                match &c.content {
                    document::RunContent::Object(_) => found.push("picture".to_string()),
                    document::RunContent::Text(t) => found.push(t.to_string()),
                    _ => {}
                }
            }
        });
        assert_eq!(found, ["picture", "picture", "uno dos"]);
    }

    #[test]
    fn in_the_sheet_one_below_another() {
        let (mut b, _d, files) = ready(App::new_workbook);
        let (x, y) = centre(&b);
        let (Some(f), Some(c)) = b.app.sheet_view().unwrap().place(x, y).unwrap() else { panic!() };
        b.app.handle_event(Event::Dropped(files[..2].to_vec(), Some((x, y))));
        assert_eq!(b.app.tabs.len(), 1);
        let h = b.app.sheet_view().unwrap().sheet().unwrap();
        let at: Vec<_> = h.objects.iter().map(|o| match o.anchor {
            spreadsheet::Anchor::OneCell(p, ..) => (p.row, p.col),
            _ => panic!(),
        }).collect();
        assert_eq!(at[0], (f, c));
        assert!(at.len() == 2 && at[1].0 > f && at[1].1 == c, "{at:?}");
        let boxes: Vec<_> = h.objects.iter().map(|o| spreadsheet::objects::bbox(&h, &o.anchor)).collect();
        assert!(boxes[1][1] >= boxes[0][1] + boxes[0][3]);
        // Without a place, in the active cell.
        b.app.handle_event(Event::Dropped(files[..1].to_vec(), None));
        let h = b.app.sheet_view().unwrap().sheet().unwrap();
        assert!(matches!(h.objects[2].anchor, spreadsheet::Anchor::OneCell(p, ..) if (p.row, p.col) == (0, 0)));
    }

    #[test]
    fn in_the_slide_centred_on_the_pointer() {
        let (mut b, d, mut files) = ready(App::new_drawing);
        let v = b.app.slides().unwrap();
        let (w, h) = v.sizes();
        let s = v.position;
        let (x, y) = (s.ox + w * 0.4 * s.k, s.oy + h * 0.3 * s.k);
        let svg = d.join("s.svg");
        std::fs::write(&svg, r##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#ff0000"/></svg>"##).unwrap();
        files[2] = svg;
        b.app.handle_event(Event::Dropped(files, Some((x, y))));
        b.paint();
        assert_eq!(b.app.tabs.len(), 1);
        let boxes: Vec<_> = b.app.slides().unwrap().shapes().iter().map(|f| f.bbox).collect();
        assert_eq!(boxes.len(), 3);
        for (k, c) in boxes.iter().enumerate() {
            let d = 18. * k as f32;
            assert!((c[0] + c[2] / 2. - w * 0.4 - d).abs() < 1. && (c[1] + c[3] / 2. - h * 0.3 - d).abs() < 1., "{k}: {c:?}");
        }
        // Each picture is one step to undo.
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(b.app.slides().unwrap().shapes().len(), 2);
    }

    #[test]
    fn out_of_the_page_or_with_a_dialog_they_open() {
        let (mut b, _d, files) = ready(App::new_document);
        b.app.handle_event(Event::Dropped(files[..1].to_vec(), Some((5., 5.))));
        assert_eq!(b.app.tabs.len(), 2, "on the tabs");
        let mut empty = Bench::new();
        empty.app.handle_event(Event::Dropped(files[..1].to_vec(), Some((300., 300.))));
        assert_eq!(empty.app.tabs.len(), 1);
    }

    #[test]
    fn photos_go_in_upright() {
        let (mut b, d, _) = ready(App::new_drawing);
        let im = image::RgbImage::from_pixel(64, 32, image::Rgb([9, 90, 200]));
        let mut j = render::image_write::jpeg(&im, 64, 32, image::ExtendedColorType::Rgb8, 90).unwrap();
        j.splice(2..2, *b"\xFF\xE1\x00\x22Exif\0\0II\x2A\x00\x08\x00\x00\x00\x01\x00\x12\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00\x00\x00\x00\x00");
        let p = d.join("foto.jpg");
        std::fs::write(&p, j).unwrap();
        b.app.handle_event(Event::Dropped(vec![p], None));
        b.paint();
        let c = b.app.slides().unwrap().shapes()[0].bbox;
        assert!((c[3] - 2. * c[2]).abs() < 0.1, "{c:?}");
    }
}
