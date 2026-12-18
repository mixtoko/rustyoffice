//! What only X11 has: the PRIMARY selection (select, then middle click), images pasted from other
//! programs and bringing the window forward with the launcher's timestamp. On Wayland, Windows
//! and macOS these do nothing.
use super::{Marco, Pantalla};

#[cfg(all(unix, not(target_os = "macos")))]
impl<P: Pantalla> Marco<P> {
    /// After a click or a key: PRIMARY follows whether something is selected.
    pub(super) fn selection_changed(&mut self) {
        if let Some(c) = self.portapapeles.x11() {
            c.selection_changed(self.app.has_text_selection());
        }
    }
    /// Middle click: pastes what is selected here or in another program where the pointer is.
    /// False where it does not paste, so the click keeps its other uses (closing a tab).
    pub(super) fn paste_primary(&mut self, x: f32, y: f32) -> bool {
        let Some(c) = self.portapapeles.x11() else { return false };
        // Ours is taken before the click moves the cursor away from it.
        let own = if c.owns_primary() { self.app.primary_text() } else { None };
        if !self.app.place_for_primary_paste(x, y) {
            return false;
        }
        let t = own.or_else(|| self.portapapeles.x11()?.read_primary());
        if let Some(t) = t {
            self.app.pegar(&t);
        }
        self.selection_changed();
        true
    }
    /// Ctrl+V found no text: maybe an image.
    pub(super) fn paste_image(&mut self) {
        if let Some(b) = self.portapapeles.x11().and_then(|c| c.paste_image()) {
            self.app.paste_image(b);
        }
    }
    /// Another program asked for the text selected here.
    pub(super) fn answer_primary(&mut self) {
        if self.portapapeles.x11().is_some() {
            let t = self.app.primary_text();
            if let Some(c) = self.portapapeles.x11() {
                c.answer_primary(t);
            }
        }
    }
    /// A second launch handed its files over: the window comes forward with the time of the
    /// click that launched it, which focus-stealing prevention accepts, and the launch feedback
    /// (the busy pointer) ends.
    pub(super) fn activate_x11(&mut self, startup_id: &str) -> bool {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Some((w, _)) = &self.ventana else { return false };
        let id = match w.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
            Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
            _ => return false,
        };
        let Some(c) = self.portapapeles.x11() else { return false };
        c.activate(id, startup_id);
        true
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
impl<P: Pantalla> Marco<P> {
    pub(super) fn selection_changed(&mut self) {}
    pub(super) fn paste_primary(&mut self, _: f32, _: f32) -> bool {
        false
    }
    pub(super) fn paste_image(&mut self) {}
    pub(super) fn answer_primary(&mut self) {}
    pub(super) fn activate_x11(&mut self, _: &str) -> bool {
        false
    }
}
