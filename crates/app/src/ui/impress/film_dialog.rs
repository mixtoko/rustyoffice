//! File > Export as Video…, or as Animated GIF or Pictures…: which slides, how large and how long each one lasts.
//! `slides::export` makes it in another thread.
use super::super::dialog::{number, whole, Act, Content, Control, Dialog};
use super::super::slides::export::{self, As, Film, Lost, Made, MAX_HOLD, MAX_SIDE, RATES, VIDEO_RATES, VIDEO_WIDTHS, WIDTHS};
use super::show_settings::{format_slides, parse_slides};
use super::*;
use crate::movie::reel::Why;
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
const VOICE: u8 = 19;

/// Places in the list of what can be made. The last one is only where GStreamer writes the videos.
const GIF: usize = 0;
const JPG: usize = 2;
const VIDEO: usize = 3;
const KINDS: usize = if cfg!(any(windows, target_os = "macos")) { 4 } else { 5 };

/// What happened to a clip that is not in it as it should: which one, and why.
fn told(l: &Lost) -> String {
    let why = crate::lang::tr(match l.why {
        Why::NoLibrary if cfg!(windows) => "Windows no tiene Media Foundation: se instala con el paquete de características multimedia",
        Why::NoLibrary if cfg!(target_os = "macos") => "no se puede cargar AVFoundation",
        Why::NoLibrary => "falta GStreamer, que es lo que lee los vídeos",
        Why::NoDecoder => "el sistema no sabe descomprimirlo",
        Why::Broken => "su archivo no se puede leer",
        Why::Silent => "su descodificador no responde",
        Why::TooMany => "hay demasiados a la vez",
    });
    if l.sound { trf!("«{}», de la diapositiva {}, no se oye: {}", l.name, l.slide + 1, why) } else { trf!("«{}», de la diapositiva {}, no se mueve: {}", l.name, l.slide + 1, why) }
}
fn all_told(v: &[Lost]) -> Vec<String> {
    const SOME: usize = 3;
    let mut o: Vec<String> = v.iter().take(SOME).map(told).collect();
    o.extend((v.len() > SOME).then(|| trf!("y {} más", v.len() - SOME)));
    o
}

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
    /// What was made, and the name chosen.
    Done(Result<(Made, String), String>),
    /// A document made with the slides, and its name.
    Document(Result<Vec<u8>, String>, String),
}

struct FilmDialog {
    /// GIF, PNG, JPG, MP4 or WebM.
    what: usize,
    /// Of a GIF, and of a video.
    rate: usize,
    video_rate: usize,
    /// Some slide has a narration, and it is wanted.
    told: bool,
    voice: bool,
    transitions: bool,
    timings: bool,
    again: bool,
    /// Some slide has a video or a sound.
    films: bool,
    n: usize,
    page: (f32, f32),
}
impl FilmDialog {
    fn widths(&self) -> (u32, u32) {
        match self.what {
            GIF => WIDTHS,
            VIDEO.. => VIDEO_WIDTHS,
            _ => (WIDTHS.0, MAX_SIDE),
        }
    }
    /// It goes on by itself, from one slide to the next one.
    fn moves(&self) -> bool {
        self.what == GIF || self.what >= VIDEO
    }
    fn film(&self, d: &Dialog) -> Result<Film, String> {
        let no = |id: u8, lo: f64, hi: f64| trf!("«{}» no es un valor posible: va de {} a {}", d.text(id).trim(), lo, hi);
        let within = |id: u8, lo: f64, hi: f64| number(d.text(id)).filter(|v| (lo..=hi).contains(v)).ok_or_else(|| no(id, lo, hi));
        let slides = parse_slides(d.text(SLIDES), self.n)?;
        let (lo, hi) = self.widths();
        let width = whole(within(WIDTH, lo as f64, hi as f64)?)? as u32;
        let hold = if self.moves() { (within(HOLD, 0.1, MAX_HOLD)? * 1000.).round() as u32 } else { 0 };
        let to = match self.what {
            GIF => As::Gif { rate: RATES[self.rate], again: self.again },
            VIDEO.. => As::Video { rate: VIDEO_RATES[self.video_rate], voice: self.told && self.voice, webm: self.what > VIDEO },
            1 => As::Pictures { jpg: None },
            _ => As::Pictures { jpg: Some(whole(within(QUALITY, 1., 100.)?)? as u8) },
        };
        Ok(Film { to, slides, width, hold, timings: self.timings, transitions: self.transitions })
    }
}
impl Content for FilmDialog {
    fn title(&self) -> String {
        if self.what >= VIDEO { "Exportar como vídeo" } else { "Exportar como GIF o imágenes" }.into()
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
            vec![tag("Formato"), Control::Dropdown { id: WHAT, width: 220., options: list(&["GIF animado", "PNG de cada paso", "JPG de cada paso", "Vídeo MP4", "Vídeo WebM"][..KINDS]), selected: self.what }],
            vec![tag("Diapositivas"), Control::TextField { id: SLIDES, width: 220. }],
            vec![tag("Ancho (píxeles)"), Control::TextField { id: WIDTH, width: 70. }, Control::Muted(size)],
        ];
        if self.moves() {
            let video = self.what >= VIDEO;
            let (rates, rate) = if video { (&VIDEO_RATES[..], self.video_rate) } else { (&RATES[..], self.rate) };
            v.extend([
                vec![tag("Segundos por diapositiva y por clic"), Control::TextField { id: HOLD, width: 70. }],
                vec![tag("Fotogramas por segundo"), Control::Dropdown { id: RATE, width: 70., options: rates.iter().map(u32::to_string).collect(), selected: rate }],
                check(TRANSITIONS, "Con las transiciones", self.transitions),
                check(TIMINGS, "Pasar las diapositivas con sus tiempos", self.timings),
            ]);
            v.extend((!video).then(|| check(AGAIN, "Repetir sin fin", self.again)));
            v.extend((video && self.told).then(|| check(VOICE, "Con la narración grabada", self.voice)));
            let films = if video { "Los vídeos y sonidos de las diapositivas van dentro. Los que esperan un clic empiezan al final de la suya." } else { "Los vídeos de las diapositivas se mueven, medio minuto como mucho." };
            v.extend(self.films.then(|| vec![Control::Muted(films.into())]));
            return v;
        }
        if self.what == JPG {
            v.push(vec![tag("Calidad (1 a 100)"), Control::TextField { id: QUALITY, width: 70. }]);
        }
        v.push(vec![Control::Muted("Una imagen de cada diapositiva y otra después de cada clic que la cambia.".into())]);
        v
    }
    fn touch(&mut self, _app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(WHAT, k) => {
                let before = self.what;
                self.what = k as usize % KINDS;
                // Each has its usual size, unless another one was typed.
                let usual = |gif: bool| if gif { "960" } else { "1920" };
                if d.text(WIDTH).trim() == usual(before == GIF) {
                    d.set(WIDTH, usual(self.what == GIF));
                }
            }
            Act::Choose(RATE, k) if self.what >= VIDEO => self.video_rate = k as usize % VIDEO_RATES.len(),
            Act::Choose(RATE, k) => self.rate = k as usize % RATES.len(),
            Act::Toggle(VOICE) => self.voice = !self.voice,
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
    pub(super) fn open_film_dialog(&mut self, video: bool) {
        // One that cannot be edited cannot say what moves in it either.
        if let Err(e) = self.load_slides() {
            return self.notify(e);
        }
        let Some(v) = self.slides() else { return };
        let (n, page, shown) = (v.num(), v.sizes(), v.shown());
        let told = v.editor.as_mut().is_some_and(|e| (0..n).any(|k| !e.narration(k).is_empty()));
        let films = v.editor.as_mut().is_some_and(|e| (0..n).any(|k| !e.media(k).is_empty()));
        let voice = v.editor.as_mut().is_none_or(|e| e.show_settings().narration);
        let timings = v.editor.as_mut().is_none_or(|e| e.show_settings().use_timings);
        let d = FilmDialog { what: if video { VIDEO } else { GIF }, rate: 1, video_rate: 3, told, voice, transitions: true, timings, again: true, films, n, page };
        self.open_dialog(Box::new(d), vec![(SLIDES, format_slides(&shown)), (WIDTH, if video { "1920" } else { "960" }.into()), (HOLD, "3".into()), (QUALITY, "90".into())], WHAT);
    }
    /// Every slide in view as a video or a GIF, as the dialog would make it. What it could not take.
    pub(in crate::ui) fn film_to(&mut self, path: &Path, ext: &str) -> Result<Vec<String>, String> {
        self.load_slides()?;
        let v = self.slides().ok_or("no se puede exportar")?;
        let slides = v.shown();
        let e = v.editor.as_mut().ok_or("no se puede exportar")?;
        let s = e.show_settings();
        let to = if ext == "gif" { As::Gif { rate: RATES[1], again: true } } else { As::Video { rate: VIDEO_RATES[3], voice: s.narration, webm: ext == "webm" } };
        let film = Film { to, slides, width: if ext == "gif" { 960 } else { 1920 }, hold: 3000, timings: s.use_timings, transitions: true };
        let e = e.fork().ok_or("no se ha podido leer la presentación")?;
        let made = export::run(e, &film, path, &Arc::new(AtomicBool::new(false)), &|_, _| {})?;
        Ok(all_told(&made.lost))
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
            Message::Document(r, name) => {
                let stopped = p.conversion.take().is_some_and(|c| c.load(Relaxed));
                p.filming = None;
                if stopped {
                    return p.note = Some("Exportación cancelada".into());
                }
                return self.send_named(r, &name, "docx");
            }
        };
        let stopped = p.conversion.take().is_some_and(|c| c.load(Relaxed));
        p.filming = None;
        let (made, name) = match r {
            Err(_) if stopped => return p.note = Some("Exportación cancelada".into()),
            Err(e) => return p.note = Some(trf!("No se ha exportado: {}", crate::lang::message(&e))),
            Ok(r) => r,
        };
        let film = [".mp4", ".webm"].iter().any(|e| name.to_lowercase().ends_with(e));
        let gif = name.to_lowercase().ends_with(".gif");
        let mut note = vec![match (made.files, made.mute) {
            (_, 0) if film => trf!("Exportado el vídeo {}", name),
            (_, 1) if film => trf!("Exportado el vídeo {}, sin la voz de 1 diapositiva: no se ha podido leer", name),
            (_, n) if film => trf!("Exportado el vídeo {}, sin la voz de {} diapositivas: no se ha podido leer", name, n),
            (n, _) if gif || n == 1 => trf!("Exportada la imagen {}", name),
            (n, _) => trf!("Exportadas {} imágenes junto a {}", n, name),
        }];
        note.extend(all_told(&made.lost));
        p.note = Some(note.join(". "));
    }
}

#[cfg(test)]
#[path = "film_dialog_tests.rs"]
mod tests;
