//! At the foot of the launcher: whether to look for new versions, the first time, and the one there is.
use super::*;
use crate::updates::{self, install::Step, release, release::Found, Start};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

pub(super) const QUESTION: support::Band = support::Band {
    lines: ["¿Buscar versiones nuevas una vez por semana?", "Solo se pregunta a GitHub cuáles hay. Se cambia cuando quieras en Preferencias."],
    main: "Sí",
    link: "No",
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Press {
    Answer(support::Piece),
    /// Look for them now.
    Look,
    Install,
    /// Leave the download.
    Stop,
    /// Close it all, and open the one that was installed.
    Reopen,
    Web,
    Skip,
    Later,
}
#[derive(Default)]
pub(super) struct News {
    pub ask: bool,
    /// When the window is there, look for versions.
    look: bool,
    pub found: Option<Found>,
    /// What goes before its news.
    details: Vec<String>,
    /// Somebody is waiting for the answer.
    by_hand: bool,
    /// Since somebody wanted to install it.
    step: Option<Step>,
    stop: Arc<AtomicBool>,
}
/// What is said, and what can be done.
struct Card {
    title: String,
    lines: Vec<String>,
    buttons: Vec<(&'static str, Press)>,
    warns: bool,
    /// How much there is of what is being downloaded.
    part: Option<f32>,
}
impl News {
    /// The program has to go on, although nobody needs its window.
    pub fn busy(&self) -> bool {
        matches!(self.step, Some(Step::Getting(..) | Step::Installing))
    }
    fn card(&self) -> Option<Card> {
        let f = self.found.as_ref()?;
        let card = |title: String, lines: Vec<String>, buttons: &[(&'static str, Press)]| Card { title, lines, buttons: buttons.to_vec(), warns: false, part: None };
        Some(match &self.step {
            None => {
                let title = if f.urgent { trf!("Versión importante: RustyOffice {}", f.version) } else { trf!("RustyOffice {} está disponible", f.version) };
                let mut c = card(title, self.details.iter().chain(&f.news).cloned().collect(), &BUTTONS);
                if updates::can_install(f) {
                    c.buttons.insert(0, ("Instalar", Press::Install));
                }
                c.warns = f.urgent;
                c
            }
            Some(s) => {
                let (title, lines) = updates::said(&f.version, s);
                let mut c = card(title, lines, match s {
                    Step::Getting(..) => &[("Cancelar", Press::Stop)],
                    Step::Installing => &[],
                    Step::Done(_) => &[("Cerrar y volver a abrir", Press::Reopen), ("Más tarde", Press::Later)],
                    Step::Ready(_) => &[("Cerrar e instalar", Press::Reopen), ("Más tarde", Press::Later)],
                    Step::Opened => &[("Cerrar", Press::Later)],
                    Step::Failed(_) | Step::Broken(_) => &[("Ver en la web", Press::Web), ("Más tarde", Press::Later)],
                });
                c.warns = matches!(s, Step::Failed(_) | Step::Broken(_));
                if let Step::Getting(n, all) = s {
                    c.part = Some((*n as f32 / (*all).max(1) as f32).min(1.));
                }
                c
            }
        })
    }
    pub fn at_start() -> News {
        match updates::at_start() {
            Start::Nothing => News::default(),
            // A window with a document is already asking it, or saying that there is one.
            Start::Ask if !updates::only_here() => News::default(),
            Start::Ask => News { ask: true, ..News::default() },
            Start::Look => News { look: true, ..News::default() },
            Start::Show { urgent } => {
                let mut n = News::default();
                n.set(updates::example(urgent));
                n
            }
        }
    }
    /// 1 the question, 2 a version, 3 one that should not wait, 4 one that can be installed, and then its steps.
    #[cfg(test)]
    pub fn sample(n: u8) -> News {
        let steps = [Step::Getting(9 << 20, 25 << 20), Step::Installing, Step::Done("/home/ana/.local/bin/rustyoffice".into()), Step::Failed("La descarga está dañada o cambiada".into())];
        let mut s = News { ask: n == 1, ..News::default() };
        s.set(updates::example(n == 3).filter(|_| n > 1));
        if n > 1 {
            if let Some(f) = &mut s.found {
                f.size = (n > 3).then_some(25 << 20);
            }
            s.step = usize::from(n).checked_sub(5).map(|i| steps[i].clone());
            s.details.push(trf!("Descarga el paquete de la web e instálalo con: {}", "sudo apk add --allow-untrusted ./rustyoffice-*.apk"));
        }
        s
    }
    fn set(&mut self, f: Option<Found>) {
        self.step = None;
        self.details = f.as_ref().map(updates::details).unwrap_or_default();
        self.found = f;
    }
}

const BUTTONS: [(&str, Press); 3] = [("Ver en la web", Press::Web), ("Omitir esta versión", Press::Skip), ("Más tarde", Press::Later)];
/// What the panel needs over it for its buttons.
const ABOVE: f32 = 352.;
const LINE: f32 = 18.;

impl Launcher {
    /// The window is there: now, without making it wait.
    pub(super) fn look_for_versions(&mut self) {
        updates::started();
        if std::mem::take(&mut self.news.look) {
            let em = self.sender.clone();
            std::thread::spawn(move || {
                if let Some(f) = Some(()).filter(|()| updates::only_here()).and_then(|()| updates::weekly()) {
                    em(Event::Versions(Box::new(Ok(Some(f)))));
                }
            });
        }
    }
    pub(super) fn versions_event(&mut self, a: updates::Answer) {
        let asked = std::mem::take(&mut self.news.by_hand);
        match a {
            // Nor is what is being installed changed for another.
            _ if self.news.step.is_some() => {}
            Ok(Some(f)) => {
                self.note = None;
                self.news.set(Some(f));
            }
            _ if !asked => {}
            Ok(None) => self.note = Some(crate::lang::tr("Ya tienes la última versión").into()),
            Err(e) if e == crate::outside::SHUT => self.note = None,
            Err(e) => self.note = Some(e),
        }
    }
    pub(super) fn press_news(&mut self, p: Press) -> Option<WindowCommand> {
        match p {
            Press::Answer(p) => {
                self.news.ask = false;
                // The ✕ is no answer: it is asked the next time.
                let on = match p {
                    support::Piece::Donate => true,
                    support::Piece::DontShow => false,
                    support::Piece::Close => return None,
                };
                match updates::choose(on) {
                    Err(e) => self.note = Some(e),
                    Ok(()) => {
                        self.news.look = on;
                        self.look_for_versions();
                    }
                }
            }
            // One is being installed: it is not lost of sight.
            Press::Look if self.news.busy() => {}
            Press::Look if self.news.by_hand => self.note = Some(crate::lang::tr("Buscando versiones nuevas…").into()),
            Press::Look => {
                (self.news.by_hand, self.news.found) = (true, None);
                self.note = Some(crate::lang::tr("Buscando versiones nuevas…").into());
                let em = self.sender.clone();
                std::thread::spawn(move || em(Event::Versions(Box::new(updates::by_hand(&Default::default())))));
            }
            Press::Install => {
                let f = self.news.found.as_ref()?;
                self.news.stop = Arc::default();
                self.news.step = Some(Step::Getting(0, f.size.unwrap_or(0)));
                let em = self.sender.clone();
                updates::install(f, self.news.stop.clone(), move |s| em(Event::Updating(s)));
            }
            Press::Stop => self.news.stop.store(true, Relaxed),
            Press::Reopen => {
                if let Err(e) = updates::reopen(self.news.step.as_ref()?, Component::Office, vec![]) {
                    self.note = Some(e);
                    return None;
                }
                return Some(WindowCommand::Leave);
            }
            Press::Web => return self.news.found.as_ref().map(|f| WindowCommand::OpenExternal(release::page(&f.version))),
            Press::Skip => {
                if let Some(f) = self.news.found.take() {
                    updates::skip(&f.version);
                }
            }
            Press::Later => {
                (self.news.found, self.news.step) = (None, None);
                updates::later();
            }
        }
        None
    }

    /// How far the one that is being installed has got.
    pub(super) fn updating_event(&mut self, s: Step) {
        self.news.step = match s {
            Step::Failed(e) if e == crate::outside::SHUT => None,
            s => Some(s),
        };
    }

    fn button_width(&mut self, s: &str) -> f32 {
        self.width(s, SIZE) + 24.
    }
    /// How many lines are said, and how tall it all is.
    fn news_size(&mut self, c: &Card, aw: f32, ah: f32) -> (usize, f32) {
        let (mut x, mut rows) = (16., if c.buttons.is_empty() { 0. } else { 1. });
        for b in &c.buttons {
            let w = self.button_width(b.0);
            if x > 16. && x + w > aw - 16. {
                (x, rows) = (16., rows + 1.);
            }
            x += w + 8.;
        }
        let bare = 44. + 36. * rows;
        let n = (((ah - ABOVE - bare) / LINE).max(0.) as usize).min(c.lines.len());
        (n, bare + n as f32 * LINE)
    }
    /// Height of what is asked or said, 0 if there is nothing.
    pub(super) fn news_height(&mut self, aw: f32, ah: f32) -> f32 {
        if let Some(c) = self.news.card() {
            self.news_size(&c, aw, ah).1
        } else if self.news.ask {
            support::height(&mut self.fonts, &QUESTION, aw)
        } else {
            0.
        }
    }
    /// From `y` down to the end of the window, that ends at `end`.
    pub(super) fn paint_news(&mut self, o: &mut Vec<Command>, y: f32, aw: f32, end: f32, t: &Theme) {
        let Some(card) = self.news.card() else {
            if self.news.ask {
                let z = support::paint(o, &mut self.fonts, &QUESTION, 0., y, aw, self.mouse, t);
                self.areas.extend(z.into_iter().map(|(c, p)| (c, Button::News(Press::Answer(p)))));
            }
            return;
        };
        let (n, h) = self.news_size(&card, aw, end);
        o.push(Command::Rect { x: 0., y, w: aw, h, color: if card.warns { t.warning } else { t.active_header } });
        o.push(Command::Rect { x: 0., y, w: aw, h: 1., color: t.line });
        if let Some(part) = card.part {
            o.push(Command::Rect { x: 0., y, w: aw * part, h: 3., color: t.accent });
        }
        self.clipped(o, &card.title, 16., y + 20., aw - 32., 16., t.text, true);
        for (i, l) in card.lines.iter().take(n).enumerate() {
            self.clipped(o, l, 16., y + 41. + i as f32 * LINE, aw - 32., 13., t.text, false);
        }
        let (mut x, mut by) = (16., y + 38. + n as f32 * LINE);
        for (i, (s, p)) in card.buttons.into_iter().enumerate() {
            let w = self.button_width(s);
            if x > 16. && x + w > aw - 16. {
                (x, by) = (16., by + 36.);
            }
            let c = [x, by, w, 30.];
            let (first, over) = (i == 0, inside(c, self.mouse.0, self.mouse.1));
            o.push(Command::Rect { x, y: by, w, h: 30., color: if first { t.button } else if over { t.over } else { t.field } });
            o.extend(render::frame(x, by, w, 30., 1., if over { t.text } else { t.line }));
            if self.focus == Some(Button::News(p)) {
                o.extend(render::frame(x - 3., by - 3., w + 6., 36., 2., t.accent));
            }
            self.label(o, s, x + 12., by + 15., SIZE, if first { 0xFFFFFF } else { t.text }, false);
            self.areas.push((c, Button::News(p)));
            x += w + 8.;
        }
    }
}
