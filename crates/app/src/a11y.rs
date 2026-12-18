//! Screen readers: the system side of AccessKit. AT-SPI on Linux and the BSDs (Orca), UI
//! Automation on Windows (NVDA, Narrator) and NSAccessibility on macOS (VoiceOver).
//!
//! Nothing is built while no assistive technology listens: the adapters call back when one
//! asks for the window, and only then does the app note what it paints and make trees
//! (`ui::access`). On Linux the adapter is made after the first frame, so starting is not
//! slower, and it only reaches the accessibility bus while a screen reader is on.
use crate::ui::{Event, EventSender};
use accesskit::{ActionHandler, ActionRequest, ActivationHandler, DeactivationHandler, TreeUpdate};
use std::cell::Cell;
use winit::event::WindowEvent;
use winit::window::Window;

/// What an adapter asks, carried to the event loop.
#[derive(Debug)]
pub enum Request {
    /// An assistive technology wants the window: from now on trees are made.
    Tree,
    Action(ActionRequest),
    /// It went away: stop making them.
    Off,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}
/// Whether an assistive technology is listening, and so whether to note what is painted.
pub fn on() -> bool {
    ON.with(Cell::get)
}
pub fn set_on(b: bool) {
    ON.with(|c| c.set(b))
}

/// Whether the user turned the bridge off: `NO_AT_BRIDGE=1` as GTK and Qt read it, or our own.
pub fn disabled() -> bool {
    std::env::var_os("NO_AT_BRIDGE").is_some_and(|v| v == "1") || std::env::var_os("RUSTYOFFICE_NO_ACCESSIBILITY").is_some()
}

/// The adapters call from their own thread (or inside a system message): the request goes to
/// the event loop, which answers after the next frame.
struct Handler(EventSender);
impl ActivationHandler for Handler {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        (self.0)(Event::Access(Request::Tree));
        None
    }
}
impl ActionHandler for Handler {
    fn do_action(&mut self, r: ActionRequest) {
        (self.0)(Event::Access(Request::Action(r)))
    }
}
impl DeactivationHandler for Handler {
    fn deactivate_accessibility(&mut self) {
        (self.0)(Event::Access(Request::Off))
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub struct Adapter(accesskit_unix::Adapter);
#[cfg(any(windows, target_os = "macos"))]
pub struct Adapter(accesskit_winit::Adapter);

/// Window attributes before it is made: on Windows and macOS the adapter must exist before the
/// window is first shown, so it starts hidden and `before_showing` shows it.
pub fn attributes(a: winit::window::WindowAttributes) -> winit::window::WindowAttributes {
    #[cfg(any(windows, target_os = "macos"))]
    if !disabled() {
        return a.with_visible(false);
    }
    a
}

/// Windows and macOS: the adapter, made with the window still hidden; then it is shown. These
/// adapters do nothing until the system asks for the window's accessibility.
#[allow(unused_variables)]
pub fn before_showing(e: &winit::event_loop::ActiveEventLoop, w: &Window, sender: &EventSender) -> Option<Adapter> {
    #[cfg(any(windows, target_os = "macos"))]
    if !disabled() {
        let s = || Handler(sender.clone());
        let a = accesskit_winit::Adapter::with_direct_handlers(e, w, s(), s(), s());
        w.set_visible(true);
        return Some(Adapter(a));
    }
    None
}

/// Linux and the BSDs: the adapter, after the first frame. It watches whether a screen reader
/// is on and connects to the accessibility bus only then.
#[allow(unused_variables)]
pub fn after_first_frame(w: &Window, sender: &EventSender) -> Option<Adapter> {
    #[cfg(all(unix, not(target_os = "macos")))]
    if !disabled() {
        let s = || Handler(sender.clone());
        let mut a = Adapter(accesskit_unix::Adapter::new(s(), s(), s()));
        a.bounds(w, None);
        a.0.update_window_focus_state(w.has_focus());
        return Some(a);
    }
    None
}

impl Adapter {
    /// Builds and sends the tree only if an assistive technology is listening.
    pub fn update(&mut self, f: impl FnOnce() -> TreeUpdate) {
        self.0.update_if_active(f)
    }
    /// Window events the adapter needs: where the window is and whether it has the focus.
    pub fn process_event(&mut self, w: &Window, ev: &WindowEvent) {
        #[cfg(any(windows, target_os = "macos"))]
        self.0.process_event(w, ev);
        #[cfg(all(unix, not(target_os = "macos")))]
        match ev {
            WindowEvent::Moved(_) => self.bounds(w, None),
            WindowEvent::Resized(z) => self.bounds(w, Some(*z)),
            WindowEvent::Focused(f) => self.0.update_window_focus_state(*f),
            _ => {}
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    fn bounds(&mut self, w: &Window, inner: Option<winit::dpi::PhysicalSize<u32>>) {
        use accesskit::Rect;
        let rect = |p: winit::dpi::PhysicalPosition<i32>, z: winit::dpi::PhysicalSize<u32>| Rect::new(p.x as f64, p.y as f64, p.x as f64 + z.width as f64, p.y as f64 + z.height as f64);
        let outer = rect(w.outer_position().unwrap_or_default(), w.outer_size());
        let inner = rect(w.inner_position().unwrap_or_default(), inner.unwrap_or_else(|| w.inner_size()));
        self.0.set_root_window_bounds(outer, inner);
    }
}
