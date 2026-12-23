//! Closing or quitting with a print job under way: the program sends it page by page, so ending
//! now would cut it short. It asks, and then waits for the job to finish or to stop. The same
//! goes for anything else that ends in a file the user counts on: a PDF being exported, a mail
//! merge, a signature, the form of a PDF. The last two cannot be stopped.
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
/// What is being done with a tab that closing would lose.
#[derive(Clone, Copy, PartialEq)]
enum Work {
    Printing,
    Export,
    Merge,
    Form,
    Signing,
}
impl Work {
    fn asks(self, title: &str) -> String {
        match self {
            Work::Printing => trf!("«{}» se está imprimiendo", title),
            Work::Export => trf!("El PDF de «{}» todavía se está haciendo", title),
            Work::Merge => trf!("«{}» todavía se está combinando", title),
            Work::Form => trf!("El formulario de «{}» se está guardando", title),
            Work::Signing => trf!("«{}» se está firmando", title),
        }
    }
    fn loses(self) -> &'static str {
        match self {
            Work::Printing => "Si se cierra ahora, la impresión queda a medias.",
            Work::Export | Work::Merge => "Si se cierra ahora, no se termina.",
            Work::Form => "Si se cierra ahora, se pierde lo que has rellenado.",
            Work::Signing => "Si se cierra ahora, se queda sin firmar.",
        }
    }
    /// The button that stops it, if it can be stopped.
    fn stops(self) -> Option<&'static str> {
        match self {
            Work::Printing => Some("Cancelar la impresión"),
            Work::Export | Work::Merge => Some("No terminarlo"),
            Work::Form | Work::Signing => None,
        }
    }
    fn waits(self) -> &'static str {
        match self {
            Work::Printing => "Se cerrará cuando acabe de imprimirse",
            Work::Export | Work::Merge => "Se cerrará cuando esté terminado",
            Work::Form => "Se cerrará cuando acabe de guardarse el formulario",
            Work::Signing => "Se cerrará cuando esté firmado",
        }
    }
}

impl App {
    fn work(&self, p: &Tab) -> Option<Work> {
        if p.printing {
            Some(Work::Printing)
        } else if p.filling.is_busy() {
            Some(Work::Form)
        } else if self.signing.under_way(p.id) {
            Some(Work::Signing)
        } else if p.pdf && p.conversion.is_some() {
            Some(Work::Export)
        } else if self.merging(p.id).is_some() {
            Some(Work::Merge)
        } else {
            None
        }
    }
    fn printing(&self) -> Option<usize> {
        self.tabs.iter().position(|p| self.work(p).is_some() || p.filling.is_back())
    }
    /// Or something else that closing would lose.
    pub(super) fn any_printing(&self) -> bool {
        self.printing().is_some()
    }
    /// Asks if that tab (or any, to quit) is being printed: then nothing is closed yet.
    pub(super) fn ask_printing(&mut self, tab: Option<usize>, then: After) -> bool {
        let i = match tab {
            Some(i) if self.tabs.get(i).is_some_and(|p| self.work(p).is_some() || p.filling.is_back()) => i,
            Some(_) => return false,
            None => match self.printing() {
                Some(i) => i,
                None => return false,
            },
        };
        self.choose(i);
        // What was typed in a form and could not be saved is seen again before it is lost.
        let Some(w) = self.work(&self.tabs[i]) else {
            self.show_unsaved_form(i);
            return true;
        };
        let p = &self.tabs[i];
        let mut buttons = vec![("Cerrar al acabar", Action::PrintEnd(then, false))];
        buttons.extend(w.stops().map(|s| (s, Action::PrintEnd(then, true))));
        buttons.push(("Cancelar", Action::Cancelled));
        self.prompt = Some(Prompt { de: Some(p.id), text: w.asks(&p.title), detail: w.loses().into(), buttons });
        true
    }
    /// What was answered.
    pub(super) fn print_end(&mut self, then: After, stop: bool) -> Option<WindowCommand> {
        let tab = self.tabs.get(self.current)?.id;
        self.imp.waiting = Some(Waiting { tab, then, stop });
        for i in 0..self.tabs.len() {
            let id = self.tabs[i].id;
            let Some(w) = self.work(&self.tabs[i]).filter(|_| id == tab || every(then)) else { continue };
            self.tabs[i].note = Some(w.waits().into());
            if stop {
                [&self.tabs[i].conversion, &self.merging(id)].into_iter().flatten().for_each(|c| c.store(true, Relaxed));
            }
        }
        // It may have finished while the question was there.
        if !self.tabs.iter().any(|p| self.work(p).is_some() && (p.id == tab || every(then))) { self.print_ended(tab, true) } else { None }
    }
    /// The user stopped the job of this tab to close it.
    pub(super) fn print_stopped(&self, tab: u64) -> bool {
        self.imp.waiting.is_some_and(|w| w.stop && (w.tab == tab || every(w.then)))
    }
    /// The tab was read again, and has another number.
    pub(super) fn waits_as(&mut self, old: u64, new: u64) {
        if let Some(w) = self.imp.waiting.as_mut().filter(|w| w.tab == old) {
            w.tab = new;
        }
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
        if every(w.then) && self.tabs.iter().any(|p| self.work(p).is_some()) {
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
