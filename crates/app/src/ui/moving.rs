//! A tab goes to another window of the program with everything its window knew about it. Its
//! number does not change, so its recovery copy is still its own, on the disk, all the way: if
//! the program is killed halfway nothing is lost.
use super::*;

/// A tab on its way.
pub struct Moved {
    tab: Tab,
    /// The window it leaves.
    pub from: u64,
    recovery: recover::Carried,
    signing: signing::Carried,
    password: password::Carried,
    /// It already has its zoom.
    seen: bool,
    replacing: Option<(u64, u32)>,
    saving: Option<(u64, u32)>,
}

const BUSY: &str = "No se puede mover el documento mientras hay algo en marcha con él";

impl App {
    /// Whether the tab in view can leave now. What is under way here with it, or with the
    /// window, answers to this window.
    fn can_leave(&self) -> bool {
        let Some(p) = self.tabs.get(self.current) else { return false };
        let busy = p.is_loading || p.reloading || matches!(p.view, View::Loading) || p.conversion.is_some() || p.printing || p.filling.is_busy();
        // The answer to a file being chosen may depend on what was asked here: how to export
        // it, whether to redact it.
        let exporting = self.wants_pdf || self.imp.pending.is_some() || self.imp.waiting.is_some() || self.signing.busy(p.id) || self.books.busy == Some(p.id) || self.brought.busy == Some(p.id);
        !(busy || exporting || self.show.is_some() || self.modal() || self.comparing() || self.solving.running() || self.combining())
    }
    /// Takes the tab in view out of this window. `None`, saying why, if it cannot be now.
    pub(super) fn take_tab(&mut self) -> Option<Box<Moved>> {
        if !self.confirm_cell(0, 0) {
            return None;
        }
        if !self.can_leave() {
            self.notify(BUSY);
            return None;
        }
        // What was found in it is of the find bar of this window.
        if self.query.is_some() {
            self.close_search();
        }
        self.merge = None;
        self.filter = None;
        self.brush = None;
        // Closing after a file that is being chosen: it was about what was open here.
        self.following = file::After::Nothing;
        let mut tab = self.tabs.remove(self.current);
        let id = tab.id;
        tab.note = None;
        self.given_up.retain(|g| g.0 != id);
        self.spell.auto.forget_tab(id);
        let of = |x: &mut Option<(u64, u32)>| x.take_if(|r| r.0 == id);
        let (replacing, saving) = self.writer_layout.files_asked();
        let m = Moved {
            from: self.window,
            recovery: self.common.recovery.take(id),
            signing: self.signing.take(id),
            password: self.password.take(id, &tab.path),
            seen: self.shared.zoom.take(id),
            replacing: of(replacing),
            saving: of(saving),
            tab,
        };
        self.painter.clear_images();
        self.summary = None;
        self.sheet_name = None;
        self.choose(self.current);
        Some(Box::new(m))
    }
    /// Puts a tab that comes from another window at the end, in view. Not under a dialog, which
    /// is about the tab that was in view: then it goes back.
    pub fn receive_tab(&mut self, m: Box<Moved>) -> Result<(), Box<Moved>> {
        self.menu = None;
        if self.modal() || self.show.is_some() || !self.confirm_cell(0, 0) {
            return Err(m);
        }
        self.put_tab(*m);
        Ok(())
    }
    /// The tab could not go: it stays here.
    pub fn tab_back(&mut self, m: Box<Moved>) {
        self.put_tab(*m);
        self.notify("No se ha movido: la otra ventana tiene un diálogo abierto");
    }
    fn put_tab(&mut self, m: Moved) {
        let id = m.tab.id;
        self.common.recovery.put(id, m.recovery);
        self.signing.put(id, m.signing);
        self.password.put(m.password);
        if m.seen {
            self.shared.zoom.put(id);
        }
        let (replacing, saving) = self.writer_layout.files_asked();
        *replacing = m.replacing.or(replacing.take());
        *saving = m.saving.or(saving.take());
        self.tabs.push(m.tab);
        self.summary = None;
        self.choose(self.tabs.len() - 1);
    }
}
