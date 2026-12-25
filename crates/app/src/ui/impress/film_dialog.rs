//! File > Export as Animated GIF or Pictures…: which slides, how large and how long each one lasts.
//! `slides::export` makes it in another thread.
use super::super::dialog::{number, Act, Content, Control, Dialog};
use super::super::slides::export::{self, As, Film, MAX_HOLD, MAX_SIDE, RATES, WIDTHS};
use super::show_settings::{format_slides, parse_slides};
use super::*;
use crate::ui::numbered::Numbered;

const WHAT: u8 = 10;
const SLIDES: u8 = 11;
const WIDTH: u8 = 12;
const HOLD: u8 = 13;
const RATE: u8 = 14;
const TRANSITIONS: u8 = 15;
const TIMINGS: u8 = 16;
const AGAIN: u8 = 17;
const QUALITY: u8 = 18;

/// An export already chosen, waiting for the name of the file.
#[derive(Debug)]
pub(in crate::ui) struct Chosen {
    film: Film,
    /// The file chooser still has to open.
    ask: bool,
}
/// What the thread that makes it says.
pub enum Message {
    /// The slide it is at, of how many.
    Slide(usize, usize),
    /// The files made, and the name chosen.
    Done(Result<(usize, String), String>),
}

struct FilmDialog {
    /// GIF, PNG or JPG.
    what: usize,
    rate: usize,
    transitions: bool,
    timings: bool,
    again: bool,
    n: usize,
    page: (f32, f32),
}
impl FilmDialog {
    fn widths(&self) -> (u32, u32) {
        (WIDTHS.0, if self.what == 0 { WIDTHS.1 } else { MAX_SIDE })
    }
    fn film(&self, d: &Dialog) -> Result<Film, String> {
        let no = |id: u8, lo: f64, hi: f64| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), lo, hi);
        let within = |id: u8, lo: f64, hi: f64| number(d.text(id)).filter(|v| (lo..=hi).contains(v)).ok_or_else(|| no(id, lo, hi));
        let slides = parse_slides(d.text(SLIDES), self.n)?;
        let (lo, hi) = self.widths();
        let width = within(WIDTH, lo as f64, hi as f64)?.round() as u32;
        let hold = if self.what == 0 { (within(HOLD, 0.1, MAX_HOLD)? * 1000.).round() as u32 } else { 0 };
        let to = match self.what {
            0 => As::Gif { rate: RATES[self.rate], again: self.again },
            1 => As::Pictures { jpg: None },
            _ => As::Pictures { jpg: Some(within(QUALITY, 1., 100.)? as u8) },
        };
        Ok(Film { to, slides, width, hold, timings: self.timings, transitions: self.transitions })
    }
}
impl Content for FilmDialog {
    fn title(&self) -> String {
        "Exportar como GIF o imágenes".into()
    }
    fn width(&self) -> f32 {
        500.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Exportar…")
    }
    fn rows(&self, d: &Dialog) -> Vec<Vec<Control>> {
        let tag = |s: &str| Control::Column(230., vec![vec![Control::Label(s.into())]]);
        let list = |s: &[&str]| s.iter().map(|s| crate::lang::tr(s).to_string()).collect::<Vec<_>>();
        let check = |id: u8, text: &str, on: bool| vec![Control::Checkbox { id, text: text.into(), on }];
        let size = self.film(d).map_or(String::new(), |f| {
            let (w, h) = f.size(self.page);
            trf!("{} × {} píxeles", w, h)
        });
        let mut v = vec![
            vec![tag("Qué"), Control::Dropdown { id: WHAT, width: 220., options: list(&["GIF animado", "PNG de cada paso", "JPG de cada paso"]), selected: self.what }],
            vec![tag("Diapositivas"), Control::TextField { id: SLIDES, width: 220. }],
            vec![tag("Ancho (píxeles)"), Control::TextField { id: WIDTH, width: 70. }, Control::Muted(size)],
        ];
        if self.what == 0 {
            v.extend([
                vec![tag("Segundos por diapositiva y por clic"), Control::TextField { id: HOLD, width: 70. }],
                vec![tag("Fotogramas por segundo"), Control::Dropdown { id: RATE, width: 70., options: RATES.iter().map(u32::to_string).collect(), selected: self.rate }],
                check(TRANSITIONS, "Con las transiciones", self.transitions),
                check(TIMINGS, "Pasar las diapositivas con sus tiempos", self.timings),
                check(AGAIN, "Repetir sin fin", self.again),
            ]);
            return v;
        }
        if self.what == 2 {
            v.push(vec![tag("Calidad (1 a 100)"), Control::TextField { id: QUALITY, width: 70. }]);
        }
        v.push(vec![Control::Muted("Una imagen de cada diapositiva y otra después de cada clic que la cambia.".into())]);
        v
    }
    fn touch(&mut self, _app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(WHAT, k) => {
                let before = self.widths();
                self.what = k as usize % 3;
                // Each has its usual size, unless another one was typed.
                let usual = |gif: bool| if gif { "960" } else { "1920" };
                if d.text(WIDTH).trim() == usual(before == (WIDTHS.0, WIDTHS.1)) {
                    d.set(WIDTH, usual(self.what == 0));
                }
            }
            Act::Choose(RATE, k) => self.rate = k as usize % RATES.len(),
            Act::Toggle(TRANSITIONS) => self.transitions = !self.transitions,
            Act::Toggle(TIMINGS) => self.timings = !self.timings,
            Act::Toggle(AGAIN) => self.again = !self.again,
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let film = self.film(d)?;
        app.slides().ok_or("no se puede exportar")?.extra.film = Some(Chosen { film, ask: true });
        Ok(())
    }
}

impl SlidesView {
    /// The pictures of the export chosen, if it is not a GIF.
    pub(in crate::ui) fn film_pictures(&self, asked: &Path) -> Option<Numbered> {
        let f = &self.extra.film.as_ref()?.film;
        let pictures = matches!(f.to, export::As::Pictures { .. });
        pictures.then(|| Numbered { path: asked.into(), ext: f.extension().into(), pages: f.slides.clone(), clicks: true })
    }
}

impl App {
    pub(super) fn open_film_dialog(&mut self) {
        // One that cannot be edited cannot say what moves in it either.
        if let Err(e) = self.load_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let (n, page, shown) = (v.num(), v.sizes(), v.shown());
        let timings = v.editor.as_mut().is_none_or(|e| e.show_settings().use_timings);
        let d = FilmDialog { what: 0, rate: 1, transitions: true, timings, again: true, n, page };
        self.open_dialog(Box::new(d), vec![(SLIDES, format_slides(&shown)), (WIDTH, "960".into()), (HOLD, "3".into()), (QUALITY, "90".into())], WHAT);
    }
    /// The file chooser of an export chosen in the dialog, once.
    pub(in crate::ui) fn ask_film(&mut self) -> Option<WindowCommand> {
        let c = self.slides()?.extra.film.as_mut().filter(|c| c.ask)?;
        c.ask = false;
        let ext = c.film.extension();
        let p = self.tabs.get(self.current)?;
        let base = p.title.rsplit_once('.').map_or(p.title.as_str(), |x| x.0);
        let folder = p.path.parent().filter(|d| d.is_absolute()).map(Path::to_path_buf);
        Some(WindowCommand::SaveAs { id: p.id, name: format!("{base}.{ext}"), folder, pdf: false, purpose: SavePurpose::Film })
    }
    /// The name chosen for it, with its extension.
    pub(in crate::ui) fn film_name(p: &Tab, asked: &Path) -> PathBuf {
        let View::Slides(v) = &p.view else { return asked.into() };
        let Some(ext) = v.extra.film.as_ref().map(|c| c.film.extension()) else { return asked.into() };
        if asked.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
            return asked.into();
        }
        let mut n = asked.as_os_str().to_owned();
        n.push(format!(".{ext}"));
        n.into()
    }
    /// Makes what was chosen, in another thread. What it writes over has been asked about.
    pub(in crate::ui) fn export_film(&mut self, id: u64, asked: &Path) {
        let Some(p) = self.tabs.iter_mut().find(|p| p.id == id) else { return };
        let path = Self::film_name(p, asked);
        let View::Slides(v) = &mut p.view else { return };
        let Some(c) = v.extra.film.take() else { return };
        if p.conversion.is_some() {
            p.note = Some("Espera a que termine la exportación anterior".into());
            return;
        }
        let Some(e) = v.editor.as_ref().and_then(|e| e.fork()) else { return };
        let stop = Arc::new(AtomicBool::new(false));
        (p.conversion, p.filming, p.note) = (Some(stop.clone()), Some((1, c.film.slides.len())), None);
        let em = self.sender.clone();
        let thread = move || {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let tell = |k, n| em(Event::Filmed(id, Message::Slide(k, n)));
            let r = catch_unwind(AssertUnwindSafe(|| export::run(e, &c.film, &path, &stop, &tell)));
            let r = r.unwrap_or_else(|_| Err("hay algo en la presentación que no se puede dibujar".into()));
            em(Event::Filmed(id, Message::Done(r.map(|n| (n, name)))));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().name("film-export".into()).stack_size(16 << 20).spawn(thread).is_err() {
            (p.conversion, p.filming, p.note) = (None, None, Some("no se ha podido empezar".into()));
        }
    }
    pub(in crate::ui) fn filmed(&mut self, id: u64, m: Message) {
        // The tab was read again meanwhile, or it has gone.
        let Some(p) = self.tabs.iter_mut().find(|p| p.id == id && p.filming.is_some()) else { return };
        let r = match m {
            Message::Slide(k, n) => return p.filming = Some((k, n)),
            Message::Done(r) => r,
        };
        let stopped = p.conversion.take().is_some_and(|c| c.load(Relaxed));
        p.filming = None;
        p.note = Some(match r {
            Err(_) if stopped => "Exportación cancelada".into(),
            Err(e) => trf!("No se ha exportado: {}", crate::lang::message(&e)),
            Ok((_, name)) if name.to_lowercase().ends_with(".gif") => trf!("Exportada la imagen {}", name),
            Ok((n, name)) => trf!("Exportadas {} imágenes junto a {}", n, name),
        });
    }
}

#[cfg(test)]
#[path = "film_dialog_tests.rs"]
mod tests;
