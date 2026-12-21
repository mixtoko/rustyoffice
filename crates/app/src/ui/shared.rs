//! Commands every application of the suite has: zoom, full screen, more ways of saving, repeat,
//! forms, links to files, mail, search by format, QR codes and the command palette. The rest of
//! the interface only has short hooks to this module.
use super::*;

pub(super) mod full;
pub(super) mod zoom;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Cmd {
    /// The View menu where there is no other (spreadsheets).
    ViewMenu,
    Zoom(zoom::Op),
    FullScreen,
}

#[derive(Default)]
pub(super) struct State {
    pub zoom: zoom::State,
    /// Editing without bars, on the whole screen.
    pub full: bool,
}

impl App {
    pub(super) fn shared_cmd(&mut self, c: Cmd) -> Option<WindowCommand> {
        match c {
            Cmd::ViewMenu => self.shared_view_menu(),
            Cmd::Zoom(o) => self.zoom_op(o),
            Cmd::FullScreen => return self.toggle_full(),
        }
        None
    }
    /// What the View menus of every application end with.
    pub(super) fn view_options(&self) -> Vec<bar::Choice> {
        vec![op("Zoom", "›", Action::Shared(Cmd::Zoom(zoom::Op::Menu))), op("Pantalla completa", "Ctrl+Mayús+J", Action::Shared(Cmd::FullScreen))]
    }
    fn shared_view_menu(&mut self) {
        let own = self.areas.iter().find(|z| z.1 == Action::Shared(Cmd::ViewMenu)).map(|z| z.0);
        let (x, y) = own.map_or(self.menu_pos, |c| (c[0], c[1] + c[3] + 1.));
        let v = self.view_options();
        self.open_menu(x, y, v);
    }
    /// Before the window closes.
    pub(crate) fn shared_exit(&mut self) {
        self.shared.zoom.remember();
    }
}
