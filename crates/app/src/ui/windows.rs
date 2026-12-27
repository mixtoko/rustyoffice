//! Several windows of the same program. What they know of each other is in `Program`, which the
//! event loop (`window::shell`) keeps up to date: which tabs each one has, so that a file is
//! never open in two of them and what arrives for a tab finds it. What one asks of the others,
//! or of the loop, is left there too. And closing: a window with its tabs, or all of them.
use super::bar::{op, rule, Choice, NO_MARK};
use super::file::{After, Prompt};
use super::*;
use std::cell::{Cell, RefCell};

/// What all the windows of a program share.
pub struct Program {
    /// The next number for a tab, or for something asked of another thread.
    numbers: Cell<u64>,
    /// The windows, in the order they were opened.
    list: RefCell<Vec<Listed>>,
    asks: RefCell<Vec<Ask>>,
    /// The objects of its documents that are open on their own.
    pub(super) objects: RefCell<Vec<super::embedded::Child>>,
}
impl Default for Program {
    fn default() -> Program {
        // The tests run several in one process, and what is painted of the objects is common to all.
        #[cfg(test)]
        let first = {
            static PROGRAMS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            1 + (PROGRAMS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) << 20)
        };
        #[cfg(not(test))]
        let first = 1;
        Program { numbers: Cell::new(first), list: Default::default(), asks: Default::default(), objects: Default::default() }
    }
}
struct Listed {
    window: u64,
    title: String,
    tabs: Vec<(u64, PathBuf)>,
}
/// What a window asks of the event loop.
pub enum Ask {
    /// Another window, as the program starts.
    New,
    /// Bring one forward.
    Show(u64),
    /// An event for another, which comes forward.
    Tell(u64, Event),
    /// A tab for another window, or for a new one.
    Place(Option<u64>, Box<moving::Moved>),
    /// The preferences changed: the windows, other than this one, read them again.
    Settings(u64),
    /// The theme changed, for all.
    Dark(bool),
}

impl Program {
    /// A number nothing else in the program has, nor will.
    pub fn number(&self) -> u64 {
        self.numbers.replace(self.numbers.get() + 1)
    }
    /// The one `number` will give.
    pub fn next_number(&self) -> u64 {
        self.numbers.get()
    }
    pub fn ask(&self, a: Ask) {
        self.asks.borrow_mut().push(a);
    }
    pub fn asked(&self) -> Vec<Ask> {
        self.asks.take()
    }
    /// The window that has a tab.
    pub fn home(&self, tab: u64) -> Option<u64> {
        self.list.borrow().iter().find(|w| w.tabs.iter().any(|t| t.0 == tab)).map(|w| w.window)
    }
    /// The window, other than this one, where a file is open.
    fn elsewhere(&self, this: u64, path: &Path) -> Option<u64> {
        let v = self.list.borrow();
        // With one window there is nothing to look at on the disk.
        if v.len() < 2 || path.as_os_str().is_empty() {
            return None;
        }
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        let path = real(path);
        v.iter().filter(|w| w.window != this).find(|w| w.tabs.iter().any(|t| !t.1.as_os_str().is_empty() && real(&t.1) == path)).map(|w| w.window)
    }
    pub fn closed(&self, window: u64) {
        self.list.borrow_mut().retain(|w| w.window != window);
    }
}

impl Event {
    /// The tab it is about. It may be in another window by the time it arrives.
    pub fn tab(&self) -> Option<u64> {
        use Event::*;
        match self {
            Workbook(id, _) | Imported(id, _) | Word(id, ..) | Slides(id, _) | Ready(id, _) | Trouble(id, _) | RegexError(id, _) | Modify(id, _) | ModifyChecked(id, ..) | Converted(id, _) | Pdf(id, ..) | Save(id, _) | SaveFor(id, ..) | Image(id, _) | Media(id, _) | Files(id, ..) | WriterLayout(id) | Signatures(id, _) | PdfForm(id, _) | Filmed(id, _) | Pages(id, ..) | Books((id, ..)) | Brought((id, ..)) => Some(*id),
            Printer(print::Warning::Printed(id, _)) | Compare(compare::Message::Chosen(id, ..) | compare::Message::Done { tab: id, .. }) => Some(*id),
            Versus(m) => Some(m.tab()),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Win {
    New,
    Close,
    Show(u64),
    /// The document in view goes to another window, or to a new one.
    Move(Option<u64>),
    /// The windows it can go to.
    MoveMenu,
    /// Closes although something is being written in a dialog.
    Drop(After),
}

impl App {
    /// Another window of the program: it shares what is unique, and starts as this one did.
    pub fn another(&self, window: u64, sender: EventSender) -> App {
        let mut a = App::fresh(sender, self.dark);
        a.window = window;
        a.program = self.program.clone();
        a.suite.component = self.suite.component;
        a.common.recovery.storage = self.common.recovery.storage.clone();
        a.spell.share(&self.spell);
        // It was already seen, or closed, in the first one.
        a.warning = false;
        a
    }
    /// Tells the others what is open here. Called after every event: it only looks unless
    /// something changed.
    pub fn publish(&self) {
        let title = self.tabs.get(self.current).map_or("", |p| &p.title);
        let mut v = self.program.list.borrow_mut();
        let i = match v.iter().position(|w| w.window == self.window) {
            Some(i) => i,
            None => {
                v.push(Listed { window: self.window, title: String::new(), tabs: vec![] });
                v.len() - 1
            }
        };
        let w = &mut v[i];
        if w.title != title {
            w.title = title.to_string();
        }
        if !w.tabs.iter().map(|t| (t.0, t.1.as_os_str())).eq(self.tabs.iter().map(|p| (p.id, p.path.as_os_str()))) {
            w.tabs = self.tabs.iter().map(|p| (p.id, p.path.clone())).collect();
        }
    }
    /// Whether a file is open in another window.
    pub(super) fn in_another_window(&self, path: &Path) -> bool {
        self.program.elsewhere(self.window, path).is_some()
    }
    /// If a file is open in another window, that one shows it instead of opening it twice.
    pub(super) fn shown_elsewhere(&mut self, path: &Path) -> bool {
        let Some(w) = self.program.elsewhere(self.window, path) else { return false };
        self.program.ask(Ask::Tell(w, Event::Open(vec![path.to_path_buf()])));
        true
    }

    /// Another window changed the preferences: what is kept of them here is read again.
    pub fn settings_changed(&mut self) {
        self.reread_spell_settings();
        self.key_set.set(None);
        self.own_keys.forget();
        self.bars_changed();
        self.calc.forget_settings();
        let name = crate::settings::user_name();
        for t in &mut self.tabs {
            match &mut t.view {
                View::Word(v) => {
                    v.sign_as(&name);
                    v.misspellings.forget();
                }
                View::Sheet(v) => v.spell.forget(),
                View::Slides(v) => v.misspellings.forget(),
                _ => {}
            }
        }
    }

    // ---------- The menu ----------

    pub(super) fn windows_options(&self) -> Vec<Choice> {
        let shown = self.program.list.borrow().iter().map(|w| op(format!("{}{}", if w.window == self.window { "✓ " } else { NO_MARK }, self.window_name(w)), "", Action::Windows(Win::Show(w.window)))).collect::<Vec<_>>();
        let mut v = vec![self.move_choice("Mover el documento a otra ventana")];
        v.extend(shown);
        v
    }
    fn window_name<'a>(&self, w: &'a Listed) -> &'a str {
        if w.title.is_empty() { self.suite.component.name() } else { &w.title }
    }
    /// With other windows it opens the list of them; otherwise it goes to a new one, unless it
    /// is all there is in this one.
    pub(super) fn move_choice(&self, text: &'static str) -> Choice {
        if self.program.list.borrow().len() > 1 {
            Choice { shortcut: "›", ..op(text, "", Action::Windows(Win::MoveMenu)) }.only_if(!self.tabs.is_empty())
        } else {
            op(text, "", Action::Windows(Win::Move(None))).only_if(self.tabs.len() > 1)
        }
    }
    fn move_options(&self) -> Vec<Choice> {
        let mut v: Vec<Choice> = self.program.list.borrow().iter().filter(|w| w.window != self.window).map(|w| op(self.window_name(w), "", Action::Windows(Win::Move(Some(w.window)))).only_if(!self.tabs.is_empty())).collect();
        v.extend([rule(), op("Ventana nueva", "", Action::Windows(Win::Move(None))).only_if(self.tabs.len() > 1)]);
        v
    }
    pub(super) fn windows_cmd(&mut self, w: Win) -> Option<WindowCommand> {
        match w {
            Win::New => self.program.ask(Ask::New),
            Win::Show(n) => self.program.ask(Ask::Show(n)),
            Win::Close => return self.start_closing(),
            Win::Drop(t) => {
                let i = self.current;
                self.dropped = self.tabs.get(i).map(|p| p.id);
                if t == After::Close {
                    self.close_unprinted(i);
                } else {
                    return self.leave(t);
                }
            }
            Win::MoveMenu => self.open_menu(self.menu_pos.0, self.menu_pos.1, self.move_options()),
            // The only one, to a new window: it would be the same.
            Win::Move(None) if self.tabs.len() < 2 => {}
            Win::Move(to) => {
                if let Some(m) = self.take_tab() {
                    self.program.ask(Ask::Place(to, m));
                }
            }
        }
        None
    }

    // ---------- Closing ----------

    /// The user wants to leave: what was answered another time does not count.
    pub fn forget_answers(&mut self) {
        self.given_up.clear();
        self.dropped = None;
    }
    /// Asks if something is being written in a dialog over one of these tabs, which would go.
    pub(super) fn ask_typed(&mut self, tab: Option<usize>, t: After) -> bool {
        let on = |i: usize| self.tabs.get(i).is_some_and(|p| self.dropped != Some(p.id) && self.unaccepted(p.id).is_some());
        let Some(i) = tab.map_or_else(|| (0..self.tabs.len()).find(|i| on(*i)), |i| Some(i).filter(|i| on(*i))) else { return false };
        // Showing its tab again would close the dialog.
        if i != self.current {
            return false;
        }
        let p = &self.tabs[i];
        self.prompt = Some(Prompt { de: Some(p.id), text: trf!("Estás escribiendo algo en «{}» y no lo has aceptado", p.title), detail: "Si cierras ahora, se pierde.".into(), buttons: vec![("Cerrar de todos modos", Action::Windows(Win::Drop(t))), ("Cancelar", Action::Cancelled)] });
        true
    }
    /// The user closes this window.
    pub fn start_closing(&mut self) -> Option<WindowCommand> {
        // What it would ask is behind the show, and that is what the user sees closing. What was recorded goes to its
        // document, and closing again asks about it.
        if self.show_in_window() || self.records() {
            return self.finish_show();
        }
        self.forget_answers();
        self.leave(After::Window)
    }
    /// One step towards closing the window or the program: nothing is closed until everything
    /// has been answered, in every window, so that cancelling loses nothing. `None` if it has
    /// something to ask or to wait for; whatever comes of it calls again.
    pub(super) fn leave(&mut self, t: After) -> Option<WindowCommand> {
        self.leave_apart();
        self.finish_saving();
        while let Some(i) = self.tabs.iter().position(|p| p.is_open()) {
            self.choose(i);
            if !self.confirm_cell(0, 0) {
                return None;
            }
        }
        if self.ask_typed(None, t) || self.ask_printing(None, t) {
            return None;
        }
        let left = |p: &Tab| p.is_modified() && !self.given_up.contains(&(p.id, recover::version(p)));
        match self.tabs.iter().position(left) {
            None => Some(if t == After::Quit { WindowCommand::Quit } else { WindowCommand::CloseWindow }),
            Some(i) => {
                self.choose(i);
                self.ask_save(Action::DontSave(t), Action::SaveThen(t));
                None
            }
        }
    }
    /// The changes of the tab in view may be lost, if the window or the program does close.
    pub(super) fn give_up(&mut self, t: After) -> Option<WindowCommand> {
        if let Some(p) = self.tabs.get(self.current) {
            self.given_up.push((p.id, recover::version(p)));
        }
        self.leave(t)
    }
    /// The window closes and the program goes on: its copies in case of a crash go.
    pub fn close_down(&mut self) {
        self.leave_apart();
        self.finish_saving();
        let ids: Vec<u64> = self.tabs.iter().map(|p| p.id).collect();
        ids.into_iter().for_each(|id| self.forget_copy(id));
        while !self.tabs.is_empty() {
            self.close(self.tabs.len() - 1);
        }
        self.program.closed(self.window);
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
