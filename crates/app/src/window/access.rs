//! The window's side of screen readers: making the adapter, and passing trees and requests
//! between it and the app (see `crate::a11y`).
use super::{Frame, Screen};
use crate::a11y::Request;
use winit::event_loop::ActiveEventLoop;

impl<P: Screen> Frame<P> {
    /// After a frame is shown: on Linux the adapter is made after the first one; then, if a
    /// screen reader listens, the tree of what was just painted goes to it.
    pub(super) fn access_frame(&mut self) {
        if self.access_later {
            self.access_later = false;
            if let Some((w, _)) = &self.window {
                self.access = crate::a11y::after_first_frame(w, &self.sender);
            }
        }
        if !crate::a11y::on() {
            return;
        }
        let (Some(a), app) = (&mut self.access, &mut self.app) else { return };
        a.update(|| {
            app.reader(true);
            app.access_tree()
        });
    }
    pub(super) fn access_request(&mut self, e: &ActiveEventLoop, r: Request) {
        match r {
            Request::Tree => {
                // The tree is made from what is painted: paint once more, now noting it.
                crate::a11y::set_on(true);
                self.redraw();
            }
            Request::Off => {
                crate::a11y::set_on(false);
                self.app.reader(false);
            }
            Request::Action(r) => {
                let o = self.app.access_action(r);
                self.run_request(e, o);
            }
        }
    }
}
