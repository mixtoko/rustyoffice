//! Files dropped where winit gives them one by one and without saying where (X11, Windows and
//! macOS): they are kept until all have come, and the pointer is asked for. On Wayland, see `dnd`.
use super::{ActiveEventLoop, Event, Frame, Screen};

impl<P: Screen> Frame<P> {
    pub(super) fn give_dropped(&mut self, e: &ActiveEventLoop) {
        if self.dropped.is_empty() {
            return;
        }
        let files = std::mem::take(&mut self.dropped);
        let at = self.window.as_ref().and_then(|(w, _)| {
            let (x, y) = crate::platform::pointer(w)?;
            let s = super::scale_of(w) as f64;
            Some(((x / s) as f32, (y / s) as f32))
        });
        let o = self.app.handle_event(Event::Dropped(files, at));
        self.run_request(e, o);
        self.redraw();
    }
}
