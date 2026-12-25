//! The show in the window of the program and not on the whole screen: its presentation says so, it
//! is asked from the menu, or F11 changes it while it goes on.
use super::*;

impl App {
    /// Where the show that has just begun is seen.
    pub(in crate::ui) fn show_place(&self) -> WindowCommand {
        if self.show_in_window() { WindowCommand::WindowShow } else { WindowCommand::Fullscreen(true) }
    }
    pub(in crate::ui) fn show_in_window(&self) -> bool {
        self.show.as_ref().is_some_and(|p| p.extra.window)
    }
    /// From the menu: from the first slide and in the window, whatever the presentation says.
    pub(in crate::ui) fn present_in_window(&mut self) -> Option<WindowCommand> {
        self.present(false)?;
        self.show.as_mut()?.extra.window = true;
        Some(self.show_place())
    }
    /// From the window to the whole screen, or back.
    pub(super) fn swap_show_place(&mut self) -> Option<WindowCommand> {
        let x = &mut self.show.as_mut()?.extra;
        x.window = !x.window;
        Some(self.show_place())
    }
}

/// The step in progress was drawn for a window of another size.
pub(super) fn resized(m: &Map, w: usize, h: usize) -> bool {
    (m.w, m.h) != (w.clamp(1, 8000), h.clamp(1, 8000))
}

#[cfg(test)]
#[path = "show_window_tests.rs"]
mod tests;
