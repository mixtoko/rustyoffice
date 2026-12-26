//! Insert > Gallery: a few drawings that come with the program and the pictures of the folders
//! the user adds. Nothing is read until it is seen.
use super::super::dialog::{Act, Content, Control, Dialog};
use super::super::pictures;
use ooxml::light_sort::LightSort as _;
use super::art_drawings::{svg, DRAWINGS, GROUPS};
use super::*;

const GROUP: u8 = 1;
const LIST: u8 = 2;
const ADD: u8 = 3;
const REMOVE: u8 = 4;
/// The folders, in the settings, one after another.
const KEY: &str = "galeria_carpeta_";
const MAX_FOLDERS: usize = 30;
/// Of a folder, what is looked at and what is shown.
const MAX_LOOKED: usize = 10_000;
const MAX_SHOWN: usize = 1000;
/// The settings do not keep a longer line.
const MAX_PATH: usize = 500;
const SEEN: (f32, f32) = (224., 224.);

#[derive(Clone, PartialEq, Debug)]
enum Art {
    Own(usize),
    File(PathBuf),
}
#[derive(Default)]
struct Gallery {
    folders: Vec<PathBuf>,
    group: usize,
    items: Vec<Art>,
    at: usize,
    seen: Option<Arc<Vec<u8>>>,
    said: Option<String>,
}

fn folders() -> Vec<PathBuf> {
    crate::settings::current().starting(KEY).map(|(_, v)| PathBuf::from(v)).filter(|p| p.is_absolute()).take(MAX_FOLDERS).collect()
}
fn keep(v: &[PathBuf]) -> Result<(), String> {
    crate::settings::change(|a| {
        for k in 0..MAX_FOLDERS {
            let key = format!("{KEY}{k:02}");
            match v.get(k).and_then(|p| p.to_str()) {
                Some(p) => a.set(&key, p),
                None => a.remove(&key),
            }
        }
    })
}
/// The pictures of a folder, by name.
fn pictures_in(d: &Path) -> Vec<Art> {
    let Ok(l) = std::fs::read_dir(d) else { return vec![] };
    let hidden = |p: &Path| p.file_name().is_none_or(|n| n.to_string_lossy().starts_with('.'));
    // Not a pipe, which would wait for ever.
    let mut v: Vec<PathBuf> = l.take(MAX_LOOKED).flatten().map(|e| e.path()).filter(|p| pictures::is_picture(p) && !hidden(p) && p.is_file()).take(MAX_SHOWN).collect();
    v.light_sort_by(|a, b| name(a).to_lowercase().cmp(&name(b).to_lowercase()));
    v.into_iter().map(Art::File).collect()
}
fn name(p: &Path) -> String {
    p.file_stem().or(p.file_name()).map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}
impl Art {
    fn name(&self) -> String {
        match self {
            Art::Own(k) => crate::lang::tr(DRAWINGS[*k].1).to_string(),
            Art::File(p) => name(p),
        }
    }
    /// How it looks, over white.
    fn sample(&self, f: &mut Fonts, painter: &mut Painter) -> Result<Vec<u8>, String> {
        const BAD: &str = "ese archivo no es una imagen PNG, JPEG, GIF, BMP, WebP o TIFF";
        let (w, h) = (SEEN.0 * 2., SEEN.1 * 2.);
        match self {
            Art::Own(k) => render::metafile::png(&svg(*k), f, w as u32, h as u32, [0.; 4]).ok_or_else(|| BAD.into()),
            Art::File(p) => {
                let p = pictures::from_file(p, f)?;
                let real = render::image_size(&p.bytes).ok_or(BAD)?;
                if real.0 as u64 * real.1 as u64 > render::canvas::MAX_PIXELS {
                    return Err("la imagen es demasiado grande".into());
                }
                let k = (w / p.size.0.max(1) as f32).min(h / p.size.1.max(1) as f32);
                let side = |n: u32| ((n as f32 * k).round() as usize).max(1);
                let (w, h) = (side(p.size.0), side(p.size.1));
                let mut px = vec![0xFFFFFF; w * h];
                painter.paint(&mut render::Canvas::new(&mut px, w, h), &[Command::Image { x: 0., y: 0., w: w as f32, h: h as f32, data: p.bytes.into(), clip: [0.; 4] }], 1., 0., 0.);
                let rgba: Vec<u8> = px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, 255]).collect();
                render::image_write::fast_png(&rgba, w as u32, h as u32).ok_or_else(|| BAD.into())
            }
        }
    }
}
impl Gallery {
    fn see_group(&mut self, app: &mut App, k: usize) {
        self.group = k.min(GROUPS.len() + self.folders.len() - 1);
        self.items = match self.group.checked_sub(GROUPS.len()) {
            Some(k) => pictures_in(&self.folders[k]),
            None => (0..DRAWINGS.len()).filter(|k| DRAWINGS[*k].0 as usize == self.group).map(Art::Own).collect(),
        };
        self.see(app, 0);
    }
    fn see(&mut self, app: &mut App, k: usize) {
        self.at = k.min(self.items.len().saturating_sub(1));
        (self.seen, self.said) = (None, None);
        let Some(a) = self.items.get(self.at) else { return };
        // A damaged file must not bring the application down.
        let r = catch_unwind(AssertUnwindSafe(|| a.sample(&mut app.fonts, &mut app.painter))).unwrap_or_else(|_| Err("no se ha podido leer".into()));
        match r {
            Ok(b) => self.seen = Some(Arc::new(b)),
            Err(e) => self.said = Some(e),
        }
    }
}

impl App {
    pub(super) fn open_art_gallery(&mut self) {
        if let Err(e) = self.prepare_slides() {
            return self.notify(e);
        }
        let mut g = Gallery { folders: folders(), ..Default::default() };
        g.see_group(self, 0);
        self.open_dialog(Box::new(g), vec![], LIST);
    }
}

impl Content for Gallery {
    fn title(&self) -> String {
        "Galería".into()
    }
    fn width(&self) -> f32 {
        540.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Insertar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let groups = GROUPS.iter().map(|g| crate::lang::tr(g).to_string()).chain(self.folders.iter().map(|p| name(p))).collect();
        let mine = self.group.checked_sub(GROUPS.len()).and_then(|k| self.folders.get(k));
        let list = if self.items.is_empty() {
            Control::Column(268., vec![vec![Control::Text(crate::lang::tr("En esta carpeta no hay imágenes").into())]])
        } else {
            Control::List { id: LIST, width: 260., rows: 10, options: self.items.iter().map(Art::name).collect(), selected: self.at }
        };
        let mut v = vec![
            vec![Control::Label("Grupo".into()), Control::Dropdown { id: GROUP, width: 260., options: groups, selected: self.group }],
            vec![list, Control::Picture { png: self.seen.clone(), size: SEEN, none: "" }],
            vec![Control::Button { id: ADD, text: "Añadir una carpeta…".into() }],
        ];
        if let Some(p) = mine {
            v[2].push(Control::Button { id: REMOVE, text: "Quitar de la galería".into() });
            v.push(vec![Control::Muted(p.to_string_lossy().into_owned())]);
        }
        if let Some(s) = &self.said {
            v.push(vec![Control::Text(crate::lang::tr(s).into())]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(GROUP, k) => self.see_group(app, k as usize),
            Act::Choose(LIST, k) => self.see(app, k as usize),
            Act::Button(ADD) if self.folders.len() >= MAX_FOLDERS => d.note = Some(trf!("La galería tiene como mucho {} carpetas", MAX_FOLDERS)),
            Act::Button(ADD) => {
                if let Some(v) = app.slides() {
                    v.extra.art_folder = true;
                }
            }
            Act::Button(REMOVE) => {
                let Some(k) = self.group.checked_sub(GROUPS.len()).filter(|k| *k < self.folders.len()) else { return };
                self.folders.remove(k);
                d.note = keep(&self.folders).err();
                self.see_group(app, 0);
            }
            _ => {}
        }
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let Ok(p) = x.downcast::<PathBuf>() else { return };
        let k = match self.folders.iter().position(|q| *q == *p) {
            Some(k) => k,
            None => {
                if !p.is_dir() || !p.is_absolute() || p.to_str().is_none_or(|s| s.chars().count() > MAX_PATH || s.chars().any(char::is_control) || s.trim() != s) {
                    return d.note = Some("Esa carpeta no se puede usar".into());
                }
                self.folders.push(*p);
                d.note = keep(&self.folders).err();
                self.folders.len() - 1
            }
        };
        self.see_group(app, GROUPS.len() + k);
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        match self.items.get(self.at).ok_or("Elige antes una imagen")? {
            Art::Own(k) => app.put_svg(Ok(svg(*k)), None, Some(crate::lang::tr(DRAWINGS[*k].1).to_string())),
            Art::File(p) if !p.is_file() => return Err("Ese archivo ya no está".into()),
            Art::File(p) => app.insert_picture_file(p, Some(name(p))),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::deck::{deck, DeckCmd};
    use super::*;
    use crate::ui::tests::Bench;

    fn act(b: &mut Bench, a: Act) -> Option<WindowCommand> {
        b.app.make(Action::Dialog(a))
    }
    #[test]
    fn our_drawings_are_whole() {
        let (mut f, mut p) = (Fonts::default(), Painter::default());
        for k in 0..DRAWINGS.len() {
            let i = odf::slides::svg_import::import(&svg(k), &mut f, None).unwrap();
            assert!(i.skipped == 0 && i.shapes > 0, "{}", DRAWINGS[k].1);
            assert!(Art::Own(k).sample(&mut f, &mut p).is_ok());
            assert!(k == 0 || DRAWINGS[k].0 >= DRAWINGS[k - 1].0);
        }
        assert!((0..GROUPS.len()).all(|g| DRAWINGS.iter().any(|d| d.0 as usize == g)));
    }
    #[test]
    fn a_drawing_goes_in_as_one_group() {
        let mut b = Bench::new();
        b.app.new_drawing();
        b.paint();
        b.app.make(deck(DeckCmd::Gallery));
        b.paint();
        act(&mut b, Act::Choose(GROUP, 1));
        act(&mut b, Act::Choose(LIST, 2));
        act(&mut b, Act::Accept);
        b.paint();
        let v = b.app.slides().unwrap();
        assert_eq!(v.shapes().len(), 1);
        assert!(v.shapes()[0].group);
        let id = v.sel[0];
        assert_eq!(v.editor.as_mut().unwrap().labels(0, id).unwrap()[0], "Casa");
        b.app.make(Action::Undo);
        b.paint();
        assert_eq!(b.app.slides().unwrap().shapes().len(), 0);
    }
    #[test]
    fn folders_of_the_user() {
        let t = testdir::TempDir::new("art-gallery");
        let png = crate::clip::encode_png(&image::RgbaImage::from_pixel(40, 20, image::Rgba([10, 80, 160, 255]))).unwrap();
        std::fs::write(t.join("b.png"), &png).unwrap();
        std::fs::write(t.join("A.svg"), svg(3)).unwrap();
        std::fs::write(t.join("roto.png"), b"\x89PNG\r\n\x1a\nroto").unwrap();
        std::fs::write(t.join("texto.txt"), b"no").unwrap();
        std::fs::create_dir(t.join("carpeta.png")).unwrap();
        let mut b = Bench::new();
        b.app.new_drawing();
        b.paint();
        b.app.make(deck(DeckCmd::Gallery));
        act(&mut b, Act::Button(ADD));
        let Some(WindowCommand::Files(id, FilesFor::Gallery)) = b.app.ask_sound() else { panic!("asks for a folder") };
        b.app.handle_event(Event::Files(id, FilesFor::Gallery, vec![t.join("no-está")]));
        assert!(b.app.dialog.as_ref().unwrap().note.is_some());
        b.app.handle_event(Event::Files(id, FilesFor::Gallery, vec![t.to_path_buf()]));
        assert_eq!(pictures_in(&t).iter().map(Art::name).collect::<Vec<_>>(), ["A", "b", "roto"]);
        // The damaged one is said, not put.
        act(&mut b, Act::Choose(LIST, 2));
        b.paint();
        act(&mut b, Act::Choose(LIST, 1));
        act(&mut b, Act::Accept);
        b.paint();
        let v = b.app.slides().unwrap();
        assert_eq!(v.shapes().len(), 1);
        assert!(v.shapes()[0].look.crop.is_some(), "a picture");
        assert!(pictures_in(&t.join("no-está")).is_empty());
    }
}
