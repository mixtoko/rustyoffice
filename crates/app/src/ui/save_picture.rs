//! «Guardar imagen…» of the pictures of a sheet or a slide, as they were put, and «Guardar como imagen…» of the
//! charts, as they are seen. Those of a document are in `writer_layout::tools`.
use super::shared::files::Op;
use super::shared::Cmd;
use super::*;
use crate::clip;

/// The entry for the menu of a picture.
pub(super) fn entry() -> bar::Choice {
    op("Guardar imagen…", "", Action::Shared(Cmd::File(Op::SaveObject)))
}
pub(super) fn chart_entry() -> bar::Choice {
    op("Guardar como imagen…", "", Action::Shared(Cmd::File(Op::SaveObject)))
}

impl App {
    /// The chosen picture or chart, and the extension it goes with.
    fn chosen_as_file(&mut self) -> Option<(Vec<u8>, String)> {
        let in_a_sheet = matches!(self.view(), Some(View::Sheet(v)) if v.selected.is_some_and(|k| v.sheet().is_some_and(|h| matches!(h.objects.get(k).map(|o| &o.content), Some(::spreadsheet::Content::Chart(_))))));
        if in_a_sheet || self.chosen_chart() {
            return self.chosen_chart_png().map(|b| (b, "png".into()));
        }
        let (b, named) = match self.tabs.get_mut(self.current).map(|p| &mut p.view)? {
            View::Sheet(v) => match &v.sheet()?.objects.get(v.selected?)?.content {
                ::spreadsheet::Content::Image(d) => (d.data.to_vec(), "png".to_string()),
                _ => return None,
            },
            View::Slides(v) => {
                let [id] = v.sel[..] else { return None };
                let i = v.current;
                v.editor.as_mut()?.image_data(i, id)?
            }
            _ => return None,
        };
        // What it is, whatever it was called.
        let ext = render::image_size(&b).map_or(named, |x| x.2.to_string());
        Some((b, ext))
    }
    /// Drawn as when it is copied, which stays as it was.
    fn chosen_chart_png(&mut self) -> Option<Vec<u8>> {
        if let Some(View::Slides(v)) = self.view() {
            return v.picture_of(&v.sel).and_then(|p| clip::Render::render(&p, clip::PNG));
        }
        let (outgoing, copied) = (self.outgoing.take(), self.chart_copy.take());
        let there = if matches!(self.view(), Some(View::Sheet(_))) { self.copy_sheet_chart().is_some() } else { self.copy_writer_chart() };
        let drawn = std::mem::replace(&mut self.outgoing, outgoing);
        self.chart_copy = copied;
        drawn.filter(|_| there)?.render(clip::PNG)
    }
    /// Asks where to save it.
    pub(super) fn ask_object_file(&mut self) -> Option<WindowCommand> {
        // The slides are read whole only to be changed; without it there is nothing to say either.
        let _ = self.prepare_slides();
        let Some((b, ext)) = self.chosen_as_file() else {
            self.notify("Esta imagen no se puede guardar");
            return None;
        };
        let p = self.tabs.get(self.current)?;
        let folder = p.path.parent().filter(|d| d.is_dir()).map(Path::to_path_buf);
        self.shared.files.object = Some((p.id, b));
        Some(WindowCommand::SaveAs { id: p.id, name: format!("{}.{ext}", crate::lang::tr("imagen")), folder, pdf: false, purpose: SavePurpose::Picture })
    }
    /// Whether what was to be saved was one of these.
    pub(super) fn save_object_file(&mut self, tab: u64, path: &Path) -> bool {
        let Some((_, b)) = self.shared.files.object.take().filter(|x| x.0 == tab) else { return false };
        match ooxml::save_atomic(path, &b) {
            Ok(()) => self.notify(trf!("Guardado en {}", path.display())),
            Err(e) => self.notify(trf!("No se ha guardado: {}", e)),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn save(b: &mut Bench, to: &Path) -> String {
        let order = Action::Shared(Cmd::File(Op::SaveObject));
        let Some(WindowCommand::SaveAs { id, name, purpose, .. }) = b.app.make(order) else { panic!("no name is asked for: {:?}", b.app.tabs[0].note) };
        b.app.handle_event(purpose.answer(id, Some(to.to_path_buf())));
        name
    }
    fn jpeg() -> Vec<u8> {
        let mut b = std::io::Cursor::new(vec![]);
        image::RgbImage::from_pixel(8, 4, image::Rgb([9, 9, 9])).write_to(&mut b, image::ImageFormat::Jpeg).unwrap();
        b.into_inner()
    }

    #[test]
    fn pictures_are_saved_as_they_were_put() {
        let d = testdir::TempDir::new("save-picture");
        let from = d.join("a.jpg");
        std::fs::write(&from, jpeg()).unwrap();
        for new in [App::new_workbook as fn(&mut App), App::new_presentation, App::new_drawing] {
            let mut b = Bench::new();
            new(&mut b.app);
            b.wait();
            let id = b.app.tabs[0].id;
            b.app.handle_event(Event::Image(id, from.clone()));
            b.paint();
            let to = d.join("b.jpg");
            assert_eq!(save(&mut b, &to), "imagen.jpg");
            assert!(std::fs::read(&to).unwrap() == jpeg());
            std::fs::remove_file(&to).unwrap();
        }
    }
    /// What is not saved in the end does not take the place of what is saved next.
    #[test]
    fn what_was_cancelled_is_forgotten() {
        let mut b = Bench::new();
        b.app.new_presentation();
        b.wait();
        b.app.make(Action::Dialog(dialog::Act::Open(dialog::Open::NewChart)));
        b.app.dialog_action(dialog::Act::Accept);
        b.paint();
        let Some(WindowCommand::SaveAs { id, purpose, .. }) = b.app.make(Action::Shared(Cmd::File(Op::SaveObject))) else { panic!() };
        assert!(b.app.shared.files.object.is_some());
        b.app.handle_event(purpose.answer(id, None));
        assert!(b.app.shared.files.object.is_none());
    }
    #[test]
    fn charts_are_saved_as_they_are_seen() {
        let d = testdir::TempDir::new("save-chart");
        for new in [App::new_workbook as fn(&mut App), App::new_presentation, App::new_document] {
            let mut b = Bench::new();
            new(&mut b.app);
            b.wait();
            if matches!(b.app.view(), Some(View::Sheet(_))) {
                b.app.edit(|e, v| e.write(&mut v.workbook, 0, vec![(0, 0, "1".into()), (1, 0, "2".into())])).unwrap();
                b.app.make(Action::Chart(0));
            } else {
                b.app.make(Action::Dialog(dialog::Act::Open(dialog::Open::NewChart)));
                b.app.dialog_action(dialog::Act::Accept);
            }
            b.paint();
            if matches!(b.app.view(), Some(View::Word(_))) {
                let Some(View::Word(v)) = b.app.view() else { panic!() };
                let r = v.to_screen(0, v.pages[0].objects[0].bbox);
                let (x, y) = (r[0] + r[2] / 2., r[1] + r[3] / 2.);
                b.app.move_to(x, y);
                b.app.press(x, y, Mods::default(), 1);
                b.app.release(x, y);
                b.paint();
            }
            let to = d.join("g.png");
            assert_eq!(save(&mut b, &to), "imagen.png");
            let im = image::open(&to).unwrap().into_rgb8();
            assert!(im.width() > 200 && im.height() > 100 && im.pixels().any(|p| p.0 != [255; 3]));
            assert!(b.app.outgoing.is_none() && b.app.chart_copy.is_none());
            std::fs::remove_file(&to).unwrap();
        }
    }
}
