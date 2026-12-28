//! At the foot of the launcher: whether to look for new versions, the first time, and the one there is.
use super::*;
use crate::updates::{self, release, release::Found, Start};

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
}
impl News {
    pub fn at_start() -> News {
        match updates::at_start() {
            Start::Nothing => News::default(),
            Start::Ask => News { ask: true, ..News::default() },
            Start::Look => News { look: true, ..News::default() },
            Start::Show { urgent } => {
                let mut n = News::default();
                n.set(updates::example(urgent));
                n
            }
        }
    }
    /// 1 the question, 2 a version, 3 one that should not wait.
    #[cfg(test)]
    pub fn sample(n: u8) -> News {
        let mut s = News { ask: n == 1, ..News::default() };
        s.set(updates::example(n == 3).filter(|_| n > 1));
        if n > 1 {
            s.details.push(trf!("Descarga el paquete de la web e instálalo con: {}", "sudo apk add --allow-untrusted ./rustyoffice-*.apk"));
        }
        s
    }
    fn set(&mut self, f: Option<Found>) {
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
        if std::mem::take(&mut self.news.look) {
            let em = self.sender.clone();
            std::thread::spawn(move || {
                if let Some(f) = updates::weekly() {
                    em(Event::Versions(Box::new(Ok(Some(f)))));
                }
            });
        }
    }
    pub(super) fn versions_event(&mut self, a: updates::Answer) {
        let asked = std::mem::take(&mut self.news.by_hand);
        match a {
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
            Press::Look if self.news.by_hand => self.note = Some(crate::lang::tr("Buscando versiones nuevas…").into()),
            Press::Look => {
                (self.news.by_hand, self.news.found) = (true, None);
                self.note = Some(crate::lang::tr("Buscando versiones nuevas…").into());
                let em = self.sender.clone();
                std::thread::spawn(move || em(Event::Versions(Box::new(updates::by_hand(&Default::default())))));
            }
            Press::Web => return self.news.found.as_ref().map(|f| WindowCommand::OpenExternal(release::page(&f.version))),
            Press::Skip => {
                if let Some(f) = self.news.found.take() {
                    updates::skip(&f.version);
                }
            }
            Press::Later => {
                self.news.found = None;
                updates::later();
            }
        }
        None
    }

    fn button_width(&mut self, s: &str) -> f32 {
        self.width(s, SIZE) + 24.
    }
    /// How many lines are said of the one there is, and how tall it all is.
    fn news_size(&mut self, aw: f32, ah: f32) -> (usize, f32) {
        let wide = BUTTONS.iter().map(|b| self.button_width(b.0) + 8.).sum::<f32>() - 8.;
        let bare = if wide > aw - 32. { 116. } else { 80. };
        let all = self.news.details.len() + self.news.found.as_ref().map_or(0, |f| f.news.len());
        let n = (((ah - ABOVE - bare) / LINE).max(0.) as usize).min(all);
        (n, bare + n as f32 * LINE)
    }
    /// Height of what is asked or said, 0 if there is nothing.
    pub(super) fn news_height(&mut self, aw: f32, ah: f32) -> f32 {
        if self.news.found.is_some() {
            self.news_size(aw, ah).1
        } else if self.news.ask {
            support::height(&mut self.fonts, &QUESTION, aw)
        } else {
            0.
        }
    }
    /// From `y` down to the end of the window, that ends at `end`.
    pub(super) fn paint_news(&mut self, o: &mut Vec<Command>, y: f32, aw: f32, end: f32, t: &Theme) {
        let Some(f) = self.news.found.clone() else {
            if self.news.ask {
                let z = support::paint(o, &mut self.fonts, &QUESTION, 0., y, aw, self.mouse, t);
                self.areas.extend(z.into_iter().map(|(c, p)| (c, Button::News(Press::Answer(p)))));
            }
            return;
        };
        let (n, h) = self.news_size(aw, end);
        o.push(Command::Rect { x: 0., y, w: aw, h, color: if f.urgent { t.warning } else { t.active_header } });
        o.push(Command::Rect { x: 0., y, w: aw, h: 1., color: t.line });
        let title = if f.urgent { trf!("Versión importante: RustyOffice {}", f.version) } else { trf!("RustyOffice {} está disponible", f.version) };
        self.clipped(o, &title, 16., y + 20., aw - 32., 16., t.text, true);
        let lines: Vec<String> = self.news.details.iter().chain(&f.news).take(n).cloned().collect();
        for (i, l) in lines.iter().enumerate() {
            self.clipped(o, l, 16., y + 41. + i as f32 * LINE, aw - 32., 13., t.text, false);
        }
        let (mut x, mut by) = (16., y + 38. + n as f32 * LINE);
        for (i, (s, p)) in BUTTONS.into_iter().enumerate() {
            let w = self.button_width(s);
            if x > 16. && x + w > aw - 16. {
                (x, by) = (16., by + 36.);
            }
            let c = [x, by, w, 30.];
            let (first, over) = (i == 0, inside(c, self.mouse.0, self.mouse.1));
            o.push(Command::Rect { x, y: by, w, h: 30., color: if first { t.accent } else if over { t.over } else { t.field } });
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
