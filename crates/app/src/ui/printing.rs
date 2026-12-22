//! Closing or quitting with a print job under way: the program sends it page by page, so ending
//! now would cut it short. It asks, and then waits for the job to finish or to stop. The same
//! goes for the form of a PDF that is being saved, but for stopping it.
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
    matches!(t, After::Quit | After::Window | After::CloseAll)
}
/// Something is being done with it that closing would lose.
fn busy(p: &Tab) -> bool {
    p.printing || p.filling.is_busy()
}

impl App {
    fn printing(&self) -> Option<usize> {
        self.tabs.iter().position(|p| busy(p) || p.filling.is_back())
    }
    /// Or something else that closing would lose.
    pub(super) fn any_printing(&self) -> bool {
        self.printing().is_some()
    }
    /// Asks if that tab (or any, to quit) is being printed: then nothing is closed yet.
    pub(super) fn ask_printing(&mut self, tab: Option<usize>, then: After) -> bool {
        let i = match tab {
            Some(i) if self.tabs.get(i).is_some_and(|p| busy(p) || p.filling.is_back()) => i,
            Some(_) => return false,
            None => match self.printing() {
                Some(i) => i,
                None => return false,
            },
        };
        self.choose(i);
        // What was typed in a form and could not be saved is seen again before it is lost.
        if !busy(&self.tabs[i]) {
            self.show_unsaved_form(i);
            return true;
        }
        let p = &self.tabs[i];
        if !p.printing {
            self.prompt = Some(Prompt {
                de: Some(p.id),
                text: trf!("El formulario de «{}» se está guardando", p.title),
                detail: "Si se cierra ahora, se pierde lo que has rellenado.".into(),
                buttons: vec![("Cerrar al acabar", Action::PrintEnd(then, false)), ("Cancelar", Action::Cancelled)],
            });
            return true;
        }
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
        for p in self.tabs.iter_mut().filter(|p| busy(p) && (p.id == tab || every(then))) {
            p.note = Some(if p.printing { "Se cerrará cuando acabe de imprimirse" } else { "Se cerrará cuando acabe de guardarse el formulario" }.into());
            if let Some(c) = p.conversion.as_ref().filter(|_| stop) {
                c.store(true, Relaxed);
            }
        }
        // It may have finished while the question was there.
        if !self.tabs.iter().any(|p| busy(p) && (p.id == tab || every(then))) { self.print_ended(tab, true) } else { None }
    }
    /// The user stopped the job of this tab to close it.
    pub(super) fn print_stopped(&self, tab: u64) -> bool {
        self.imp.waiting.is_some_and(|w| w.stop && (w.tab == tab || every(w.then)))
    }
    /// The form of a tab could not be saved: whatever was going to close stays, and any question
    /// about closing goes away. Whether there was one or the other.
    pub(super) fn stay_open(&mut self, tab: u64) -> bool {
        let asked = self.prompt.as_ref().is_some_and(|p| matches!(p.buttons.first(), Some((_, Action::PrintEnd(t, _))) if p.de == Some(tab) || every(*t)));
        if asked {
            self.prompt = None;
        }
        let waited = self.imp.waiting.is_some_and(|w| w.tab == tab || every(w.then));
        if waited {
            self.imp.waiting = None;
        }
        asked || waited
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
        if every(w.then) && self.tabs.iter().any(busy) {
            return None;
        }
        self.imp.waiting = None;
        match w.then {
            t @ (After::Quit | After::Window) => return self.leave(t),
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
