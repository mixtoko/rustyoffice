//! Help > Check for Updates: the question that somebody makes, while it is asked, and its answer.
use super::help::Ay;
use super::*;
use crate::updates::{self, release, Answer};

#[derive(Default)]
pub(super) struct Asking {
    /// To leave the question that is being made.
    stop: Option<Arc<AtomicBool>>,
    /// What was found, for the buttons.
    found: Option<updates::version::Version>,
}

const STOP: Action = Action::Help(Ay::UpdatesStop);
const WEB: (&str, Action) = ("Ver en la web", Action::Help(Ay::UpdatesWeb));

impl App {
    pub(super) fn look_for_updates(&mut self) {
        self.updates_stop();
        let stop = Arc::new(AtomicBool::new(false));
        self.asking = Asking { stop: Some(stop.clone()), found: None };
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
            Ok(Some(f)) => {
                let mut lines = vec![trf!("Tienes la {}.", crate::support::VERSION)];
                lines.extend(updates::details(&f));
                if !f.news.is_empty() {
                    lines.push(String::new());
                    lines.extend(f.news.iter().cloned());
                }
                let text = trf!("RustyOffice {} está disponible", f.version);
                self.asking.found = Some(f.version);
                Some(file::Prompt { de: None, text, detail: lines.join("\n"), buttons: vec![WEB, ("Omitir esta versión", Action::Help(Ay::UpdatesSkip)), ("Más tarde", Action::Cancelled)] })
            }
        };
    }
    pub(super) fn updates_page(&mut self) -> Option<WindowCommand> {
        Some(WindowCommand::OpenExternal(self.asking.found.take().map_or_else(|| format!("{}/releases", crate::support::REPOSITORY), |v| release::page(&v))))
    }
    pub(super) fn updates_skip(&mut self) {
        if let Some(v) = self.asking.found.take() {
            updates::skip(&v);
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
