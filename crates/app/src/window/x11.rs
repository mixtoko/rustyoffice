//! PRIMARY selection (select, then middle click) on X11 and Wayland, and bringing the window
//! forward with the launcher's timestamp on X11. Elsewhere the platform clipboard answers that
//! there is no PRIMARY and these do nothing.
use super::{Frame, Screen};

impl<P: Screen> Frame<P> {
    /// After a click or a key: PRIMARY follows whether something is selected.
    pub(super) fn selection_changed(&mut self) {
        if self.clipboard.borrow().has_primary() {
            let has = self.app.has_text_selection();
            // Nothing selected here does not undo what is selected in another window.
            if !has && self.primary.get() != self.number {
                return;
            }
            self.primary.set(if has { self.number } else { 0 });
            self.clipboard.borrow_mut().selection_changed(has);
        }
    }
    /// Middle click: pastes what is selected here or in another program where the pointer is.
    /// False where it does not paste, so the click keeps its other uses (closing a tab).
    pub(super) fn paste_primary(&mut self, x: f32, y: f32) -> bool {
        if !self.clipboard.borrow().has_primary() {
            return false;
        }
        // Ours is taken before the click moves the cursor away from it.
        // That of another window of the program, `Shell` left it here.
        let own = match self.primary_there.take() {
            None if self.clipboard.borrow().owns_primary() && self.primary.get() == self.number => self.app.primary_text(),
            t => t,
        };
        if !self.app.place_for_primary_paste(x, y) {
            return false;
        }
        let t = match own {
            // Reading our own through the desktop would wait for ourselves.
            None if self.clipboard.borrow().owns_primary() => None,
            None => self.clipboard.borrow_mut().read_primary(),
            t => t,
        };
        if let Some(t) = t {
            self.app.paste(&t);
        }
        self.selection_changed();
        true
    }
    /// Another program asked for the text selected here.
    #[cfg(all(unix, not(target_os = "macos")))]
    pub(super) fn answer_primary(&mut self) {
        if self.clipboard.borrow().has_primary() {
            let t = self.app.primary_text();
            self.clipboard.borrow_mut().answer_primary(t);
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
impl<P: Screen> Frame<P> {
    /// A second launch handed its files over: the window comes forward with the time of the
    /// click that launched it, which focus-stealing prevention accepts, and the launch feedback
    /// (the busy pointer) ends.
    pub(super) fn activate_x11(&mut self, startup_id: &str) -> bool {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Some((w, _)) = &self.window else { return false };
        let id = match w.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
            Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
            _ => return false,
        };
        let mut c = self.clipboard.borrow_mut();
        let Some(c) = c.x11() else { return false };
        c.activate(id, startup_id);
        true
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
impl<P: Screen> Frame<P> {
    pub(super) fn activate_x11(&mut self, _: &str) -> bool {
        false
    }
}
