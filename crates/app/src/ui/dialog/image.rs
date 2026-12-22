//! Pictures of a sheet: insert one on the active cell, put another in its place, and how it is seen.
use super::form::{Form, Item, Values};
use super::*;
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
    let tones = ["Los de la imagen", "Escala de grises", "Blanco y negro"].iter().map(|s| s.to_string()).collect();
    vec![
        Item::Text(1, "Brillo (%)", 80., "de -100 a 100"),
        Item::Text(2, "Contraste (%)", 80., "de -100 a 100"),
        Item::Choice(3, "Colores", tones, l.tone as usize),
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
    let tone = [Tone::Color, Tone::Grey, Tone::BlackWhite][v.choice(3).min(2)];
    Ok(Look { bright: typed(v, 1, now.bright, -1.)?, contrast: typed(v, 2, now.contrast, -1.)?, tone, alpha: 1. - typed(v, 4, 1. - now.alpha, 0.)? })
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
    fn choose_picture(&mut self, k: usize) {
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
        vec![op("Formato de imagen…", "", open(Open::Picture)), op("Reemplazar imagen…", "", open(Open::ReplacePicture))]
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
    /// Crop, colours and description of the chosen picture.
    pub(in super::super) fn open_picture_form(&mut self) {
        if !self.can_edit() {
            return;
        }
        let Some((i, k, now)) = self.sheet_picture() else { return self.warn("Elige antes una imagen") };
        let mut items = look_items(&now.look);
        items.push(Item::Note("Parte que se oculta por cada lado, en % de la imagen:"));
        items.extend([(5, "Izquierda"), (6, "Arriba"), (7, "Derecha"), (8, "Abajo")].map(|(id, s)| Item::Text(id, s, 80., "")));
        items.push(Item::Lines(9, "Texto alternativo", 2));
        let mut texts = look_texts(&now.look);
        texts.extend((5..9).zip(now.crop).map(|(id, v)| (id, percent(v))));
        texts.push((9, now.description.clone()));
        let apply = move |app: &mut App, v: &Values| -> Result<(), String> {
            let mut new = Picture { look: look_of(v, &now.look)?, description: v.text(9).replace(['\n', '\r'], " "), ..now.clone() };
            for (c, id) in new.crop.iter_mut().zip(5..9) {
                *c = typed(v, id, *c, 0.)?;
            }
            app.dialog_edit(|e, w| e.set_picture(&mut w.workbook, i, k, &new))?;
            app.choose_picture(k);
            Ok(())
        };
        self.open_form(Form::new("Formato de imagen", items, Box::new(apply)), texts);
    }
    pub(in super::super) fn set_sheet_image(&mut self, id: u64, path: PathBuf) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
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
                    self.edit(|e, v| e.insert_picture(&mut v.workbook, sheet, cell, p.bytes, p.svg, p.ext, p.size));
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
        assert_eq!(b.app.object_options(0).len(), 2);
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
        assert_eq!(p.look, Look { bright: 0.2, contrast: 0., tone: Tone::Grey, alpha: 0.5 });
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
}
