//! Help > Check for Updates: the question that somebody makes, while it is asked, and its answer.
use super::help::Ay;
use super::*;
use crate::updates::{self, install::Step, release, release::Found, Answer, Sign};

#[derive(Default)]
pub(super) struct Asking {
    /// To leave the question that is being made.
    stop: Option<Arc<AtomicBool>>,
    /// What was found, for the buttons.
    found: Option<Found>,
    /// It is being installed, and that cannot be left; or it was, and this is the program to open.
    installing: bool,
    /// What the status bar has to say, and whether it says it: it waits until the mouse moves, because
    /// then nobody is writing.
    sign: Option<Sign>,
    signed: bool,
    installed: Option<Step>,
}

const STOP: Action = Action::Help(Ay::UpdatesStop);
const LATER: (&str, Action) = ("Más tarde", Action::Help(Ay::UpdatesLater));
const WEB: (&str, Action) = ("Ver en la web", Action::Help(Ay::UpdatesWeb));

impl App {
    pub(super) fn look_for_updates(&mut self) {
        if self.asking.installing {
            return self.notify(crate::lang::tr("Ya se está instalando una versión nueva").to_string());
        }
        self.updates_stop();
        let stop = Arc::new(AtomicBool::new(false));
        self.asking = Asking { stop: Some(stop.clone()), ..Asking::default() };
        self.prompt = Some(file::Prompt { de: None, text: "Buscando versiones nuevas…".into(), detail: "Se pregunta a GitHub qué versiones hay. No se envía nada tuyo.".into(), buttons: vec![("Cancelar", STOP)] });
        let em = self.sender.clone();
        std::thread::spawn(move || {
            let a = updates::by_hand(&stop);
            if !stop.load(Relaxed) {
                em(Event::Versions(Box::new(a)));
            }
        });
    }
    pub(super) fn updates_stop(&mut self) {
        if let Some(s) = self.asking.stop.take() {
            s.store(true, Relaxed);
        }
    }
    pub(super) fn versions_event(&mut self, a: Answer) {
        // Only over the question that is waiting for it: it may have been closed, and there may be another.
        let waiting = self.prompt.as_ref().is_some_and(|p| p.buttons.iter().any(|b| b.1 == STOP));
        if self.asking.stop.take().is_none() || !waiting {
            return;
        }
        self.prompt = match a {
            Err(e) if e == crate::outside::SHUT => None,
            Err(e) => Some(file::Prompt { de: None, text: "No se ha podido buscar".into(), detail: crate::lang::message(&e).into_owned(), buttons: vec![("Cerrar", Action::Cancelled), WEB] }),
            Ok(None) => Some(file::Prompt { de: None, text: "Ya tienes la última versión".into(), detail: format!("RustyOffice {}", crate::support::VERSION), buttons: vec![("Cerrar", Action::Cancelled)] }),
            Ok(Some(f)) => Some(self.found_prompt(f)),
        };
    }
    fn found_prompt(&mut self, f: Found) -> file::Prompt {
        let mut lines = vec![trf!("Tienes la {}.", crate::support::VERSION)];
        lines.extend(updates::details(&f));
        if !f.news.is_empty() {
            lines.push(String::new());
            lines.extend(f.news.iter().cloned());
        }
        let text = trf!("RustyOffice {} está disponible", f.version);
        let mut buttons = vec![WEB, ("Omitir esta versión", Action::Help(Ay::UpdatesSkip)), LATER];
        if updates::can_install(&f) {
            buttons.insert(0, ("Instalar", Action::Help(Ay::UpdatesInstall)));
        }
        self.asking.found = Some(f);
        file::Prompt { de: None, text, detail: lines.join("\n"), buttons }
    }

    // ---------- The sign in the status bar, for whoever never sees the launcher ----------

    pub(crate) fn look_for_updates_quietly(&self) {
        let em = self.sender.clone();
        updates::started();
        updates::look_quietly(move |s| em(Event::Sign(s)));
    }
    pub(crate) fn updates_sign(&mut self, s: Sign) {
        (self.asking.sign, self.asking.signed) = (Some(s), false);
    }
    /// The mouse moved. Whether the sign has to be painted now.
    pub(crate) fn updates_sign_due(&mut self) -> bool {
        let due = self.asking.sign.is_some() && !self.asking.signed && !self.shows() && !self.is_full();
        self.asking.signed |= due;
        due
    }
    /// The same button as the others of the bar. Returns what it takes.
    pub(super) fn paint_updates_sign(&mut self, o: &mut Vec<Command>, right: f32, y: f32, t: &Theme) -> f32 {
        let s = match &self.asking.sign {
            Some(Sign::Found(f)) if self.asking.signed => trf!("Versión nueva: {}", f.version),
            Some(Sign::Question) if self.asking.signed => crate::lang::tr("¿Buscar versiones nuevas?").to_string(),
            _ => return 0.,
        };
        let w = self.raw_width(&s, SIZE, false) + 20.;
        // What the bar says of the document goes first.
        if right - w < 420. {
            return 0.;
        }
        let urgent = matches!(&self.asking.sign, Some(Sign::Found(f)) if f.urgent);
        o.push(Command::Rect { x: right - w, y: y + 4., w, h: FOOTER_HEIGHT - 8., color: if urgent { t.warning } else { t.active_header } });
        self.button(o, &s, right - w, y + 1., FOOTER_HEIGHT - 2., Action::Help(Ay::UpdatesSign), t);
        w + 10.
    }
    pub(super) fn updates_sign_pressed(&mut self) {
        match self.asking.sign.take() {
            Some(Sign::Found(f)) => self.prompt = Some(self.found_prompt(f)),
            Some(Sign::Question) => {
                let [text, detail] = ["¿Buscar versiones nuevas una vez por semana?", "Solo se pregunta a GitHub cuáles hay. Se cambia cuando quieras en Preferencias."];
                self.prompt = Some(file::Prompt { de: None, text: text.into(), detail: detail.into(), buttons: vec![("Sí", Action::Help(Ay::UpdatesAnswer(true))), ("No", Action::Help(Ay::UpdatesAnswer(false))), ("Más tarde", Action::Cancelled)] });
            }
            None => {}
        }
    }
    pub(super) fn updates_answer(&mut self, on: bool) {
        match updates::choose(on) {
            Err(e) => self.notify(e),
            Ok(()) if on => {
                let em = self.sender.clone();
                std::thread::spawn(move || {
                    if let Some(f) = updates::weekly() {
                        em(Event::Sign(Sign::Found(f)));
                    }
                });
            }
            Ok(()) => {}
        }
    }
    pub(super) fn updates_install(&mut self) {
        let Some(f) = self.asking.found.clone() else { return };
        let stop = Arc::new(AtomicBool::new(false));
        self.asking.stop = Some(stop.clone());
        self.prompt = Some(self.updating_prompt(&f, &Step::Getting(0, f.size.unwrap_or(0))));
        let em = self.sender.clone();
        let left = stop.clone();
        updates::install(&f, stop, move |s| {
            // Of one that was left, only that it was too late.
            if !left.load(Relaxed) || !matches!(&s, Step::Getting(..) | Step::Failed(_)) {
                em(Event::Updating(s));
            }
        });
    }
    fn updating_prompt(&self, f: &Found, s: &Step) -> file::Prompt {
        let (text, lines) = updates::said(&f.version, s);
        let buttons = match s {
            Step::Getting(..) => vec![("Cancelar", STOP)],
            Step::Installing => vec![("Cerrar", Action::Cancelled)],
            Step::Done(_) => vec![("Cerrar y volver a abrir", Action::Help(Ay::UpdatesReopen)), LATER],
            Step::Ready(_) => vec![("Cerrar e instalar", Action::Help(Ay::UpdatesReopen)), LATER],
            Step::Opened => vec![("Cerrar", Action::Cancelled)],
            Step::Failed(_) | Step::Broken(_) => vec![WEB, ("Cerrar", Action::Cancelled)],
        };
        file::Prompt { de: None, text, detail: lines.join("\n"), buttons }
    }
    pub(super) fn updating_event(&mut self, s: Step) {
        let Some(f) = self.asking.found.clone() else { return };
        let there = self.prompt.as_ref().is_some_and(|p| p.buttons.iter().any(|b| b.1 == STOP));
        match &s {
            // Its question was closed: it is not wanted.
            Step::Getting(..) if !there => return self.updates_stop(),
            Step::Getting(..) => {}
            Step::Installing => self.asking.installing = true,
            Step::Done(_) | Step::Ready(_) => self.asking.installed = Some(s.clone()),
            Step::Opened | Step::Failed(_) | Step::Broken(_) => {}
        }
        let new = self.updating_prompt(&f, &s);
        let ended = !matches!(s, Step::Getting(..) | Step::Installing);
        if ended {
            self.asking.installing = false;
            self.asking.stop = None;
        }
        if matches!(&s, Step::Failed(e) if e == crate::outside::SHUT) {
            if there {
                self.prompt = None;
            }
            return;
        }
        // Over what it said before, or alone; whatever else is being asked stays.
        let before = updates::said(&f.version, &Step::Installing).0;
        if there || self.prompt.as_ref().is_some_and(|p| p.text == before) || ended && self.prompt.is_none() {
            self.prompt = Some(new);
        } else if ended {
            self.notify(new.text);
        }
    }
    /// Everything is closed, asking about what is not saved, and the new one opens.
    pub(super) fn updates_reopen(&mut self) -> Option<WindowCommand> {
        let s = self.asking.installed.clone()?;
        let files = self.tabs.iter().map(|t| t.path.clone()).filter(|p| p.is_absolute() && p.is_file()).collect();
        if let Err(e) = updates::reopen(&s, self.suite.component, files) {
            self.notify(e);
            return None;
        }
        Some(WindowCommand::Leave)
    }
    pub(super) fn updates_page(&mut self) -> Option<WindowCommand> {
        Some(WindowCommand::OpenExternal(self.asking.found.take().map_or_else(|| format!("{}/releases", crate::support::REPOSITORY), |f| release::page(&f.version))))
    }
    pub(super) fn updates_skip(&mut self) {
        if let Some(f) = self.asking.found.take() {
            updates::skip(&f.version);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Bench;
    use super::*;

    fn asked() -> Bench {
        let mut b = Bench::new();
        b.open("a.csv", b"1,2\n");
        b.paint();
        b.action(Action::Help(Ay::Updates));
        assert_eq!(b.app.prompt.as_ref().unwrap().buttons, [("Cancelar", STOP)]);
        b
    }
    fn says(b: &mut Bench, a: Answer) -> String {
        b.app.handle_event(Event::Versions(Box::new(a)));
        b.paint();
        b.app.prompt.as_ref().map_or(String::new(), |p| format!("{}\n{}", p.text, p.detail))
    }

    #[test]
    fn what_is_answered() {
        let mut b = asked();
        let s = says(&mut b, Ok(updates::example(true)));
        assert!(s.starts_with("RustyOffice 9.0.0 está disponible\n") && s.contains(crate::support::VERSION) && s.contains("perder datos") && s.contains("Whole jobs"), "{s}");
        assert_eq!(b.action(Action::Help(Ay::UpdatesWeb)), Some(WindowCommand::OpenExternal("https://github.com/mixtoko/rustyoffice/releases/tag/v9.0.0".into())));
        assert!(b.app.prompt.is_none());
        let mut b = asked();
        says(&mut b, Ok(updates::example(false)));
        assert_eq!(b.action(Action::Help(Ay::UpdatesSkip)), None);
        assert!(b.app.prompt.is_none() && b.app.asking.found.is_none());
        let mut b = asked();
        assert!(says(&mut b, Ok(None)).starts_with("Ya tienes la última versión"));
        let mut b = asked();
        assert!(says(&mut b, Err("No hay conexión con GitHub".into())).ends_with("No hay conexión con GitHub"));
        assert_eq!(b.action(WEB.1), Some(WindowCommand::OpenExternal("https://github.com/mixtoko/rustyoffice/releases".into())));
    }
    fn newer() -> Found {
        Found { size: Some(3 << 20), ..updates::example(false).unwrap() }
    }
    fn shown(b: &Bench) -> (String, Vec<&'static str>) {
        b.app.prompt.as_ref().map_or_else(Default::default, |p| (format!("{}\n{}", p.text, p.detail), p.buttons.iter().map(|b| b.0).collect()))
    }
    fn goes(b: &mut Bench, s: Step) -> (String, Vec<&'static str>) {
        b.app.handle_event(Event::Updating(s));
        b.paint();
        shown(b)
    }
    /// The download is asked for, and here nothing answers: what it would say is said by hand.
    fn installing() -> Bench {
        let mut b = asked();
        says(&mut b, Ok(Some(newer())));
        assert_eq!(shown(&b).1, ["Instalar", "Ver en la web", "Omitir esta versión", "Más tarde"]);
        b.action(Action::Help(Ay::UpdatesInstall));
        assert_eq!(shown(&b).1, ["Cancelar"]);
        b
    }
    #[test]
    fn it_is_installed_and_opened() {
        let mut b = installing();
        assert!(goes(&mut b, Step::Getting(1 << 20, 3 << 20)).0.contains("1 de 3 MB"));
        assert_eq!(goes(&mut b, Step::Installing).1, ["Cerrar"]);
        // Its question can be closed, and it goes on: neither another starts, nor it is forgotten.
        b.key(Key::Esc, false);
        b.action(Action::Help(Ay::Updates));
        assert!(b.app.prompt.is_none());
        let (s, v) = goes(&mut b, Step::Done("/x/bin/rustyoffice".into()));
        assert!(s.contains("9.0.0") && s.contains("rustyoffice.previous") && s.contains("/x/bin"), "{s}");
        assert_eq!(v, ["Cerrar y volver a abrir", "Más tarde"]);
        assert_eq!(b.action(Action::Help(Ay::UpdatesReopen)), Some(WindowCommand::Leave), "by the way that asks about what is not saved");
        assert!(updates::take_reopen().is_some() && updates::take_reopen().is_none());
    }
    #[test]
    fn it_is_put_by_hand() {
        let mut b = installing();
        let (s, v) = goes(&mut b, Step::Opened);
        assert!(s.contains("Aplicaciones"), "{s}");
        assert_eq!(v, ["Cerrar"]);
        assert!(b.app.asking.installed.is_none());
    }
    #[test]
    fn it_fails_or_is_left() {
        let mut b = installing();
        let (s, v) = goes(&mut b, Step::Failed("La firma de la versión no es válida".into()));
        assert!(s.contains("firma") && s.contains("sigue en su sitio"), "{s}");
        assert_eq!(v, ["Ver en la web", "Cerrar"]);
        // With the button, and with Esc.
        let mut b = installing();
        let stop = b.app.asking.stop.clone().unwrap();
        b.action(STOP);
        assert!(stop.load(Relaxed) && b.app.prompt.is_none());
        let mut b = installing();
        let stop = b.app.asking.stop.clone().unwrap();
        b.key(Key::Esc, false);
        assert_eq!(goes(&mut b, Step::Getting(2, 3)).0, "");
        assert!(stop.load(Relaxed));
        // There is something else on the screen: it is not taken away.
        let mut b = installing();
        goes(&mut b, Step::Installing);
        b.app.prompt = None;
        b.action(Action::Help(Ay::About));
        let before = shown(&b);
        assert_eq!(goes(&mut b, Step::Done("/x".into())), before);
    }
    #[test]
    fn a_sign_that_covers_nothing() {
        use crate::window::Screen;
        let sign = Action::Help(Ay::UpdatesSign);
        let there = |b: &mut Bench| {
            b.paint();
            b.app.areas.iter().any(|z| z.1 == sign)
        };
        let mut b = Bench::new();
        b.open("a.csv", b"1,2\n");
        b.app.handle_event(Event::Sign(Sign::Found(updates::example(true).unwrap())));
        // While somebody writes nothing appears, nor is what is written taken by it.
        b.key(Key::Char('7'), false);
        assert!(!there(&mut b) && b.app.prompt.is_none());
        b.key(Key::Enter, false);
        assert!(Screen::move_to(&mut b.app, 200., 200.).0, "it is painted");
        assert!(there(&mut b) && b.app.prompt.is_none());
        b.key(Key::Char('8'), false);
        assert!(there(&mut b), "and it does not come and go");
        b.key(Key::Enter, false);
        b.action(sign.clone());
        assert!(shown(&b).0.starts_with("RustyOffice 9.0.0") && !there(&mut b));
        b.action(LATER.1);
        assert!(b.app.prompt.is_none());
        // The question: only what is answered counts.
        for yes in [true, false] {
            b.app.handle_event(Event::Sign(Sign::Question));
            Screen::move_to(&mut b.app, 210., 200.);
            assert!(there(&mut b));
            b.action(sign.clone());
            assert_eq!(shown(&b).1, ["Sí", "No", "Más tarde"]);
            b.action(Action::Help(Ay::UpdatesAnswer(yes)));
            assert!(b.app.prompt.is_none());
        }
    }
    /// What arrives when nobody waits for it changes nothing.
    #[test]
    fn it_can_be_left() {
        let mut b = asked();
        let stop = b.app.asking.stop.clone().unwrap();
        assert_eq!(b.action(STOP), None);
        assert!(b.app.prompt.is_none() && stop.load(Relaxed));
        assert_eq!(says(&mut b, Ok(updates::example(false))), "");
        // Closed with Esc.
        let mut b = asked();
        b.key(Key::Esc, false);
        assert!(b.app.prompt.is_none());
        assert_eq!(says(&mut b, Ok(None)), "");
        // Another question took its place.
        let mut b = asked();
        b.app.prompt = None;
        b.action(Action::Help(Ay::About));
        assert!(!says(&mut b, Ok(None)).contains("última"));
    }
}
