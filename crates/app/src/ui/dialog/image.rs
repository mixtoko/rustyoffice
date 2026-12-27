//! Pictures of a sheet: insert one on the active cell, put another in its place, and how it is seen.
use super::form::{Form, Item, Values};
use super::*;
use ::spreadsheet::shapes::Shape;
use ::spreadsheet::{Content as Object, Picture};
use ooxml::picture::{Look, Tone};

/// The picture that will be replaced: its tab, sheet and number, and its bytes to know it again.
pub(in super::super) struct Old {
    tab: u64,
    sheet: usize,
    k: usize,
    data: Arc<Vec<u8>>,
}

/// A part of one as a percentage, as it is typed.
fn percent(v: f32) -> String {
    ((v * 1000.).round() / 10.).to_string().replace('.', ooxml::regional::current().decimal.to_string().as_str())
}
/// The fields of how a picture is seen, with ids from 1 to 4.
fn look_items(l: &Look) -> Vec<Item> {
    let two = matches!(l.tone, Tone::Two(..));
    let tones = ["Los de la imagen", "Escala de grises", "Blanco y negro", "Dos tonos"].iter().take(3 + two as usize).map(|s| s.to_string()).collect();
    let tone = [Tone::Color, Tone::Grey, Tone::BlackWhite].iter().position(|t| *t == l.tone).unwrap_or(3);
    vec![
        Item::Text(1, "Brillo (%)", 80., "de -100 a 100"),
        Item::Text(2, "Contraste (%)", 80., "de -100 a 100"),
        Item::Choice(3, "Colores", tones, tone),
        Item::Text(4, "Transparencia (%)", 80., ""),
    ]
}
fn look_texts(l: &Look) -> Vec<(u8, String)> {
    vec![(1, percent(l.bright)), (2, percent(l.contrast)), (4, percent(1. - l.alpha))]
}
/// What was typed; what is as it was shown keeps all its decimals.
fn typed(v: &Values, id: u8, now: f32, least: f32) -> Result<f32, String> {
    if v.text(id) == percent(now) {
        return Ok(now);
    }
    let x = v.number(id)? as f32 / 100.;
    if (least..=1.).contains(&x) { Ok(x) } else { Err(trf!("Escribe un número de {0} a {1}", (least * 100.) as i32, 100)) }
}
fn look_of(v: &Values, now: &Look) -> Result<Look, String> {
    // The two tones are only there to stay as they were.
    let tone = [Tone::Color, Tone::Grey, Tone::BlackWhite, now.tone][v.choice(3).min(3)];
    Ok(Look { bright: typed(v, 1, now.bright, -1.)?, contrast: typed(v, 2, now.contrast, -1.)?, tone, alpha: 1. - typed(v, 4, 1. - now.alpha, 0.)?, ..*now })
}

impl App {
    /// Asks for the file; the answer comes back as `Event::Image`.
    pub(in super::super) fn request_sheet_image(&mut self) -> Option<WindowCommand> {
        if !self.can_edit() {
            return None;
        }
        self.old_picture = None;
        Some(WindowCommand::Image(self.tabs.get(self.current)?.id))
    }
    /// The chosen picture of the sheet: where it is, and what it says.
    fn sheet_picture(&mut self) -> Option<(usize, usize, Picture)> {
        let v = self.sheet_view()?;
        let k = v.selected?;
        match &v.sheet()?.objects.get(k)?.content {
            Object::Image(p) => Some((v.idx, k, p.clone())),
            _ => None,
        }
    }
    /// A change leaves nothing chosen: it is the same picture.
    pub(in super::super) fn choose_picture(&mut self, k: usize) {
        if let Some(v) = self.sheet_view() {
            v.selected = Some(k);
        }
    }
    /// Entries of the menu of a picture in a sheet.
    pub(in super::super) fn picture_options(&mut self, k: usize) -> Vec<bar::Choice> {
        let here = self.sheet_view().and_then(|v| v.sheet()).is_some_and(|h| matches!(h.objects.get(k).map(|o| &o.content), Some(Object::Image(_))));
        if !here {
            return vec![];
        }
        let open = |x| Action::Dialog(Act::Open(x));
        vec![op("Formato de imagen…", "", open(Open::Picture)), App::cut_out_choice(), App::recolor_choice(), App::filter_choice(), op("Reemplazar imagen…", "", open(Open::ReplacePicture)), crate::ui::save_picture::entry()]
    }
    /// Asks for the file of the picture that takes the place of the chosen one.
    pub(in super::super) fn replace_sheet_image(&mut self, a: Act) -> Option<WindowCommand> {
        if a != Act::Open(Open::ReplacePicture) || !self.can_edit() {
            return None;
        }
        let (sheet, k, p) = self.sheet_picture()?;
        let tab = self.tabs.get(self.current)?.id;
        self.old_picture = Some(Old { tab, sheet, k, data: p.data });
        Some(WindowCommand::Image(tab))
    }
    /// The chosen picture of a document or a slide, with its colours.
    fn chosen_look(&mut self) -> Option<(u32, Look)> {
        let id = self.selected_object_id();
        match self.tabs.get_mut(self.current).map(|p| &mut p.view) {
            Some(View::Word(v)) if v.slides.is_none() => id.and_then(|id| Some((id, v.with_editor(|e| e.object_info(id))?.filter(|i| i.image)?.look))),
            Some(View::Slides(v)) if v.sel.len() == 1 => {
                let (i, id) = (v.current, v.sel[0]);
                v.editor.as_mut().and_then(|e| e.picture_look(i, id)).map(|l| (id, l))
            }
            _ => None,
        }
    }
    /// There is a picture to change.
    pub(in super::super) fn picture_chosen(&mut self) -> bool {
        self.sheet_picture().is_some() || self.chosen_look().is_some()
    }
    /// The same, in a document or a slide.
    pub(in super::super) fn look_chosen(&mut self) -> bool {
        self.chosen_look().is_some()
    }
    /// The same for a document or a slide, where the rest has its own dialogs.
    fn open_look_form(&mut self) {
        let Some((id, now)) = self.chosen_look() else { return self.warn("Elige antes una imagen") };
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let new = look_of(v, &now)?.tidy();
            if new == now {
            } else if matches!(app.view(), Some(View::Slides(_))) {
                app.with_slides(|v, _| {
                    let i = v.current;
                    v.editor.as_mut().ok_or("no se puede editar")?.set_picture_look(i, &[id], new)
                });
            } else {
                app.edit_word(|e, s| e.set_picture_look(s, id, new));
            }
            Ok(())
        };
        self.open_form(Form::new("Formato de imagen", look_items(&now), Box::new(apply)), look_texts(&now));
    }
    /// Crop, colours and description of the chosen picture.
    pub(in super::super) fn open_picture_form(&mut self) {
        if !self.can_edit() {
            return;
        }
        let Some((i, k, now)) = self.sheet_picture() else { return self.open_look_form() };
        let mut items = look_items(&now.look);
        items.push(Item::Note("Parte que se oculta por cada lado, en % de la imagen:"));
        items.extend([(5, "Izquierda"), (6, "Arriba"), (7, "Derecha"), (8, "Abajo")].map(|(id, s)| Item::Text(id, s, 80., "")));
        items.push(Item::Lines(9, "Texto alternativo", 2));
        let mut texts = look_texts(&now.look);
        texts.extend((5..9).zip(now.crop).map(|(id, v)| (id, percent(v))));
        texts.push((9, now.description.clone()));
        let was = now.frame.clone();
        items.extend([Item::Color(10, "Borde", was.as_ref().and_then(|s| s.border)), Item::Text(11, "Grosor del borde", 80., "puntos"), Item::Color(12, "Fondo", was.as_ref().and_then(|s| s.fill))]);
        let thick = was.as_ref().map_or(1., |s| s.width);
        let points = move |w: f32| ((w * 75.).round() / 100.).to_string().replace('.', ooxml::regional::current().decimal.to_string().as_str());
        texts.push((11, points(thick)));
        if let Some(c) = &now.camera {
            items.insert(0, Item::Text(13, "Celdas que se ven", 200., ""));
            texts.insert(0, (13, ::spreadsheet::r1c1::shown_reference(&c.source)));
        }
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let mut new = Picture { look: look_of(v, &now.look)?, description: v.text(9).replace(['\n', '\r'], " "), ..now.clone() };
            for (c, id) in new.crop.iter_mut().zip(5..9) {
                *c = typed(v, id, *c, 0.)?;
            }
            let width = if v.text(11) == points(thick) { thick } else { (v.number(11)? as f32 / 0.75).clamp(0.25, 100.) };
            let (border, fill) = (v.color(10), v.color(12));
            new.frame = match (&now.frame, border.is_some() || fill.is_some()) {
                (_, false) => None,
                (was, _) => Some(Arc::new(Shape { border, fill, width, ..was.as_ref().map_or_else(|| Shape::new("rect"), |s| (**s).clone()) })),
            };
            let source = now.camera.as_ref().and_then(|c| (::spreadsheet::r1c1::shown_reference(&c.source) != v.text(13)).then(|| form::typed(app, v.text(13))));
            app.dialog_edit(|e, w| e.set_picture_and_cells(&mut w.workbook, i, k, &new, source.as_deref()))?;
            app.choose_picture(k);
            Ok(())
        };
        let mut f = Form::new("Formato de imagen", items, Box::new(apply));
        f.cells = &[(13, Points::Name)];
        self.open_form(f, texts);
    }
    pub(in super::super) fn set_sheet_image(&mut self, id: u64, path: PathBuf) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        // For the dialog that asked for it.
        if self.dialog.is_some() {
            return self.give_dialog(id, Box::new(path));
        }
        let old = self.old_picture.take().filter(|o| o.tab == id);
        let Some((sheet, _, cell)) = self.active() else { return };
        match super::super::pictures::from_file(&path, &mut self.fonts) {
            Ok(p) => {
                if let Some(o) = old {
                    let there = |v: &mut SheetView| ::spreadsheet::edit::Editor::picture(&v.workbook, o.sheet, o.k).is_some_and(|x| Arc::ptr_eq(&x.data, &o.data));
                    if !self.sheet_view().is_some_and(there) {
                        return self.warn("Esa imagen ya no está");
                    }
                    self.edit(|e, v| e.replace_picture(&mut v.workbook, o.sheet, o.k, p.bytes, p.svg, p.ext, p.size));
                    if o.sheet == sheet {
                        self.choose_picture(o.k);
                    }
                } else {
                    let k = self.edit(|e, v| e.insert_picture(&mut v.workbook, sheet, cell, p.bytes, p.svg, p.ext, p.size));
                    k.into_iter().for_each(|k| self.choose_picture(k));
                }
                if let Some(n) = p.note {
                    self.notify(n);
                }
            }
            Err(e) => self.notify(trf!("No se ha insertado: {}", e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    fn png(dir: &Path, n: &str, w: u32, h: u32, c: [u8; 3]) -> PathBuf {
        let r = dir.join(n);
        ::image::RgbImage::from_pixel(w, h, ::image::Rgb(c)).save(&r).unwrap();
        r
    }
    fn picture(b: &mut Bench) -> Picture {
        b.app.sheet_picture().expect("the picture is still chosen").2
    }
    /// A sheet with a photo of that size in greys, or as it is.
    fn with_photo(w: u32, h: u32, grey: bool) -> Bench {
        let d = testdir::TempDir::new("sheet-photo");
        let f = d.join("a.jpg");
        ::image::RgbImage::from_fn(w, h, |x, y| ::image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x ^ y) % 256) as u8])).save(&f).unwrap();
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.new_workbook();
        let Some(WindowCommand::Image(id)) = b.app.make(Action::Image) else { panic!("asks for a file") };
        b.app.handle_event(Event::Image(id, f));
        assert_eq!(b.app.sheet_view().unwrap().selected, Some(0), "it is left chosen");
        if grey {
            b.app.sheet_view().unwrap().selected = Some(0);
            let (i, k, mut p) = b.app.sheet_picture().unwrap();
            p.look.tone = Tone::Grey;
            b.app.dialog_edit(|e, w| e.set_picture(&mut w.workbook, i, k, &p)).unwrap();
        }
        b
    }
    /// The file of the picture is the one that is painted: a copy made for each frame was read,
    /// changed and written again every time.
    #[test]
    fn a_changed_picture_is_not_made_again() {
        let mut b = with_photo(300, 200, true);
        let p = b.app.sheet_view().map(|v| v.workbook.sheets[0].objects[0].content.clone());
        let Some(Object::Image(p)) = p else { panic!() };
        for _ in 0..2 {
            let v = b.app.sheet_view().unwrap().commands_of_object(0);
            let Some(render::Command::Figure(g)) = v.first() else { panic!("{v:?}") };
            let Some(render::figure::Paint::Image { data, look, .. }) = &g.fill else { panic!("{g:?}") };
            assert!(Arc::ptr_eq(data, &p.data) && look.look().tone == Tone::Grey && g.is_upright_picture());
        }
    }
    /// A changed picture costs its first frame and no other.
    #[test]
    #[ignore = "measures"]
    fn time_of_the_frames() {
        for (w, h) in [(4000, 3000), (8000, 8000)] {
            for grey in [false, true] {
                let mut b = with_photo(w, h, grey);
                let t: Vec<u128> = (0..4).map(|_| {
                    let t = std::time::Instant::now();
                    b.paint();
                    t.elapsed().as_micros()
                }).collect();
                println!("{w}x{h} grey={grey}: {t:?} us");
            }
        }
    }
    #[test]
    fn change_and_replace_a_picture() {
        let d = testdir::TempDir::new("sheet-picture");
        let (one, two) = (png(&d, "a.png", 80, 40, [200, 100, 50]), png(&d, "b.png", 30, 30, [1, 2, 3]));
        let mut b = Bench::new();
        b.action(Action::New);
        b.app.new_workbook();
        let Some(WindowCommand::Image(id)) = b.app.make(Action::Image) else { panic!("asks for a file") };
        b.app.handle_event(Event::Image(id, one.clone()));
        // Nothing chosen: it is said, and nothing opens.
        b.app.sheet_view().unwrap().selected = None;
        b.app.make(Action::Dialog(Act::Open(Open::Picture)));
        assert!(b.app.dialog.is_none());
        b.app.sheet_view().unwrap().selected = Some(0);
        assert_eq!(b.app.object_options(0).len(), 6);
        b.app.make(Action::Dialog(Act::Open(Open::Picture)));
        b.paint();
        let f = b.app.dialog.as_mut().unwrap();
        for (id, t) in [(1, "20"), (4, "150"), (5, "25"), (9, "Una casa")] {
            f.set(id, t);
        }
        b.app.dialog_action(Act::Choose(3, 1));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.as_ref().is_some_and(|d| d.note.is_some()), "150 % is too much");
        b.app.dialog.as_mut().unwrap().set(4, "50");
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        let p = picture(&mut b);
        assert_eq!((p.crop, p.description.as_str()), ([0.25, 0., 0., 0.], "Una casa"));
        assert_eq!(p.look, Look { bright: 0.2, contrast: 0., tone: Tone::Grey, alpha: 0.5, clear: None });
        b.paint();
        // Another in its place.
        let Some(WindowCommand::Image(id)) = b.app.make(Action::Dialog(Act::Open(Open::ReplacePicture))) else { panic!("asks for a file") };
        b.app.handle_event(Event::Image(id, two.clone()));
        let n = picture(&mut b);
        assert!(!Arc::ptr_eq(&n.data, &p.data));
        assert_eq!((n.crop, n.look), ([0.; 4], p.look));
        // One that is gone in the meantime is not replaced, and nothing is added.
        b.app.make(Action::Dialog(Act::Open(Open::ReplacePicture)));
        b.app.sheet_cmd(Action::RemoveObject);
        b.app.handle_event(Event::Image(id, one.clone()));
        assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().objects.len(), 0);
        // Asking for a new one forgets the old request.
        b.app.make(Action::Image);
        b.app.handle_event(Event::Image(id, one));
        assert_eq!(b.app.sheet_view().unwrap().sheet().unwrap().objects.len(), 1);
    }
    /// Opens the dialog, asks for half brightness and greys, and accepts.
    fn half_and_grey(b: &mut Bench) {
        b.app.make(Action::Dialog(Act::Open(Open::Picture)));
        b.paint();
        b.app.dialog.as_mut().expect("the dialog").set(1, "50");
        b.app.dialog_action(Act::Choose(3, 1));
        b.app.dialog_action(Act::Accept);
        assert!(b.app.dialog.is_none());
        b.paint();
    }
    #[test]
    fn looks_in_documents_and_slides() {
        let d = testdir::TempDir::new("picture-look");
        let one = png(&d, "a.png", 80, 40, [200, 100, 50]);
        let want = Look { bright: 0.5, tone: Tone::Grey, ..Look::default() };
        let mut b = Bench::new();
        b.app.new_presentation();
        let id = b.app.tabs[b.app.current].id;
        b.app.make(Action::Dialog(Act::Open(Open::Picture)));
        assert!(b.app.dialog.is_none(), "nothing is chosen");
        b.app.handle_event(Event::Image(id, one.clone()));
        b.paint();
        half_and_grey(&mut b);
        let v = b.app.slides().unwrap();
        let (i, s) = (v.current, v.sel[0]);
        assert_eq!(v.editor.as_mut().unwrap().picture_look(i, s), Some(want));
        let mut b = Bench::new();
        b.app.new_document();
        let id = b.app.tabs[b.app.current].id;
        b.app.handle_event(Event::Image(id, one));
        b.paint();
        let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|p| &mut p.view) else { panic!() };
        let r = v.pages[0].objects[0].bbox;
        let r = v.to_screen(0, r);
        assert!(b.app.object_menu(r[0] + r[2] / 2., r[1] + r[3] / 2.));
        let x = b.app.selected_object_id().unwrap();
        half_and_grey(&mut b);
        let Some(View::Word(v)) = b.app.tabs.get_mut(0).map(|p| &mut p.view) else { panic!() };
        assert_eq!(v.with_editor(|e| e.object_info(x)).flatten().map(|i| i.look), Some(want));
        let seen = v.pages[0].commands.iter().any(|c| matches!(c, render::Command::Figure(g) if matches!(&g.fill, Some(render::figure::Paint::Image { look, .. }) if look.look() == want)));
        assert!(seen, "what is drawn is lighter and grey");
    }
}
