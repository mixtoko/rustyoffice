//! Closing or quitting with a print job under way: the program sends it page by page, so ending
//! now would cut it short. It asks, and then waits for the job to finish or to stop.
use super::file::{After, Prompt};
use super::*;

/// What comes when the job ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Waiting {
    tab: u64,
    then: After,
    /// The job was told to stop: whatever comes of it, carry on.
    stop: bool,
}

/// It concerns every tab.
fn every(t: After) -> bool {
    matches!(t, After::Quit | After::CloseAll)
}

impl App {
    fn printing(&self) -> Option<usize> {
        self.tabs.iter().position(|p| p.printing)
    }
    pub(super) fn any_printing(&self) -> bool {
        self.printing().is_some()
    }
    /// Asks if that tab (or any, to quit) is being printed: then nothing is closed yet.
    pub(super) fn ask_printing(&mut self, tab: Option<usize>, then: After) -> bool {
        let i = match tab {
            Some(i) if self.tabs.get(i).is_some_and(|p| p.printing) => i,
            Some(_) => return false,
            None => match self.printing() {
                Some(i) => i,
                None => return false,
            },
        };
        self.choose(i);
        let p = &self.tabs[i];
        self.prompt = Some(Prompt {
            de: Some(p.id),
            text: trf!("«{}» se está imprimiendo", p.title),
            detail: "Si se cierra ahora, la impresión queda a medias.".into(),
            buttons: vec![("Cerrar al acabar", Action::PrintEnd(then, false)), ("Cancelar la impresión", Action::PrintEnd(then, true)), ("Cancelar", Action::Cancelled)],
        });
        true
    }
    /// What was answered.
    pub(super) fn print_end(&mut self, then: After, stop: bool) -> Option<WindowCommand> {
        let tab = self.tabs.get(self.current)?.id;
        self.imp.waiting = Some(Waiting { tab, then, stop });
        for p in self.tabs.iter_mut().filter(|p| p.printing && (p.id == tab || every(then))) {
            p.note = Some("Se cerrará cuando acabe de imprimirse".into());
            if let Some(c) = p.conversion.as_ref().filter(|_| stop) {
                c.store(true, Relaxed);
            }
        }
        // It may have finished while the question was there.
        if !self.tabs.iter().any(|p| p.printing && (p.id == tab || every(then))) { self.print_ended(tab, true) } else { None }
    }
    /// The user stopped the job of this tab to close it.
    pub(super) fn print_stopped(&self, tab: u64) -> bool {
        self.imp.waiting.is_some_and(|w| w.stop && (w.tab == tab || every(w.then)))
    }
    /// The job of a tab ended, `printed` if it all came out: closes what was waiting for it.
    pub(super) fn print_ended(&mut self, tab: u64, printed: bool) -> Option<WindowCommand> {
        // A question still unanswered would hide why it failed.
        if !printed && self.prompt.as_ref().is_some_and(|p| p.de == Some(tab) && matches!(p.buttons[0].1, Action::PrintEnd(..))) {
            self.prompt = None;
        }
        let w = self.imp.waiting.filter(|w| w.tab == tab || every(w.then))?;
        if !printed && !w.stop {
            // Why is in the note of the tab, which stays to be read.
            self.imp.waiting = None;
            return None;
        }
        if every(w.then) && self.any_printing() {
            return None;
        }
        self.imp.waiting = None;
        match w.then {
            After::Quit => return self.quit(),
            After::CloseAll => return self.close_all(),
            After::Close => {
                if let Some(i) = self.tabs.iter().position(|p| p.id == tab) {
                    self.request_close(i);
                }
            }
            After::Nothing | After::SaveAll => {}
        }
        None
    }
}
