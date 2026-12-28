//! Linux and the BSDs: XDG folders, glibc, the freedesktop portal, Wayland and X11.
use crate::ui::{EventSender, Key, Mods};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use winit::window::{Window, WindowAttributes};

#[cfg(all(target_os = "linux", target_env = "gnu", target_pointer_width = "64"))]
#[path = "relocations.rs"]
mod relocations;

fn xdg(var: &str, default: &str) -> Option<PathBuf> {
    let d = std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute());
    d.or_else(|| std::env::var_os("HOME").filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(default)))
}
/// Where the settings go (the suite's own folder is added by `component::folder`).
pub fn base_config() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config")
}
/// Where the recent documents go.
pub fn state_base_dir() -> Option<PathBuf> {
    xdg("XDG_STATE_HOME", ".local/state")
}
/// What can be thrown away: the PDFs converted with LibreOffice.
pub fn base_cache() -> Option<PathBuf> {
    xdg("XDG_CACHE_HOME", ".cache")
}
/// The user's home, shown as `~`.
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|c| c.is_absolute() && c != Path::new("/"))
}

/// Before anything else, while there is only one thread.
pub fn at_start() {
    // SAFETY: there are no other threads yet. Few arenas: less memory kept.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2)
    };
    #[cfg(all(target_os = "linux", target_env = "gnu", target_pointer_width = "64"))]
    relocations::let_go();
}
/// When the X server goes away its library ends the program at once. Told not to, it is
/// ended as the session would, with copies of what is not saved: see `told_to_end`. Old versions of the library
/// cannot be told, and go on as they were.
pub fn outlive_x11(e: &ActiveEventLoop) {
    type Broken = unsafe extern "C" fn(*mut libc::c_void) -> libc::c_int;
    type Exit = unsafe extern "C" fn(*mut libc::c_void, *mut libc::c_void);
    static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    unsafe extern "C" fn broken(_: *mut libc::c_void) -> libc::c_int {
        0
    }
    unsafe extern "C" fn stay(_: *mut libc::c_void, _: *mut libc::c_void) {
        // It is called again for whatever is still asked of the server; and when the session closes, the program
        // may be ending already: another signal would leave it no time.
        if !TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) && !super::unix::is_ending() {
            // SAFETY: a signal for this process.
            unsafe { libc::kill(libc::getpid(), libc::SIGTERM) };
        }
    }
    let Ok(RawDisplayHandle::Xlib(h)) = e.display_handle().map(|h| h.as_raw()) else { return };
    let Some(d) = h.display else { return };
    // SAFETY: the library is the one already loaded, both functions have had those types since they exist, and
    // the connection is open. What they call neither unwinds nor touches the connection.
    unsafe {
        let lib = libc::dlopen(c"libX11.so.6".as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD);
        if lib.is_null() {
            return;
        }
        let (on_exit, on_error) = (libc::dlsym(lib, c"XSetIOErrorExitHandler".as_ptr()), libc::dlsym(lib, c"XSetIOErrorHandler".as_ptr()));
        if !on_exit.is_null() && !on_error.is_null() {
            std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn(*mut libc::c_void, Exit, *mut libc::c_void)>(on_exit)(d.as_ptr(), stay, std::ptr::null_mut());
            // The usual one ends the program before it gets there.
            std::mem::transmute::<*mut libc::c_void, unsafe extern "C" fn(Broken) -> Option<Broken>>(on_error)(broken);
        }
    }
}
/// Whether `at_exit` may take long.
pub fn waits_at_exit() -> bool {
    std::env::var_os("APPIMAGE").is_some()
}
/// Before the process ends. Inside an AppImage the files live in a mount that disappears
/// when the first process ends: the windows it opened must end first.
pub fn at_exit() {
    if !waits_at_exit() {
        return;
    }
    loop {
        // SAFETY: plain wait for any child; a null status pointer is allowed.
        let r = unsafe { libc::waitpid(-1, std::ptr::null_mut(), 0) };
        if r < 0 && std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            break;
        }
    }
}
/// Gives back to the system the memory freed after reading or closing a document.
pub fn release_memory() {
    // SAFETY: glibc function without preconditions.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0)
    };
}

/// Asks the desktop whether it prefers the dark theme.
pub fn dark_theme() -> Option<bool> {
    let s = Command::new("busctl")
        .args(["--user", "--timeout=2", "call", "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop"])
        .args(["org.freedesktop.portal.Settings", "Read", "ss", "org.freedesktop.appearance", "color-scheme"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&s.stdout);
    Some(t.split_whitespace().last()? == "1")
}

/// Whether what there is at `p` comes from another computer. It is known without touching it.
pub fn is_remote(p: &Path) -> bool {
    std::fs::read_to_string("/proc/self/mountinfo").map_or(true, |t| crate::file_link::remote_in(&t, p))
}
/// Opens a new message in the mail program with the file attached; nothing is sent. It waits.
pub fn compose_mail(f: &Path) -> Result<(), String> {
    // `xdg-email` knows how each mail program and desktop wants the attachment, the portal included.
    let r = Command::new("xdg-email").arg("--attach").arg(f).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).status();
    if r.is_ok_and(|s| s.success()) { Ok(()) } else { Err(super::NO_MAIL.into()) }
}
/// Opens with the default program, without waiting.
pub fn open_external(what: &std::ffi::OsStr) -> Result<(), String> {
    let mut h = Command::new("xdg-open")
        .arg(what)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|e| trf!("no se pudo abrir: {}", e))?;
    std::thread::spawn(move || h.wait());
    Ok(())
}
use std::os::unix::process::CommandExt;

/// LibreOffice's `soffice`, if it is in the PATH.
pub fn soffice() -> Option<PathBuf> {
    let p = std::env::var_os("PATH")?;
    std::env::split_paths(&p).map(|d| d.join("soffice")).find(|f| f.is_absolute() && super::executable(f))
}

/// Socket of the component's single window.
pub fn instance_path(id: &str) -> Option<PathBuf> {
    let set = |v| std::env::var_os(v).filter(|d| !d.is_empty());
    Some(instance_dir(set("XDG_RUNTIME_DIR")?.into(), set("FLATPAK_ID").as_deref()).join(format!("{id}.sock")))
}
/// In a Flatpak each start of the program has a folder of its own, and inside it one that all of them share.
fn instance_dir(own: PathBuf, flatpak: Option<&OsStr>) -> PathBuf {
    let shared = flatpak.map(|id| own.join("app").join(id)).filter(|d| d.is_dir());
    shared.unwrap_or(own)
}

pub fn prepare_event_loop<T: 'static>(b: &mut winit::event_loop::EventLoopBuilder<T>) -> &mut winit::event_loop::EventLoopBuilder<T> {
    b
}
/// Window name (Wayland app_id, X11 WM_CLASS) and the launcher's activation token.
pub fn attributes(a: WindowAttributes, e: &ActiveEventLoop, id: &'static str) -> WindowAttributes {
    use winit::platform::startup_notify::{EventLoopExtStartupNotify, WindowAttributesExtStartupNotify};
    use winit::platform::wayland::WindowAttributesExtWayland;
    let mut a = a.with_name(id, id);
    // With the launcher's token the desktop gives the new window the focus.
    if let Some(t) = e.read_token_from_env() {
        winit::platform::startup_notify::reset_activation_token_env();
        a = a.with_activation_token(t);
    }
    a
}
/// Asks for a token to bring forward the window that will open; it arrives in `ActivationTokenDone`.
pub fn request_token(w: &Window) -> bool {
    use winit::platform::startup_notify::WindowExtStartupNotify;
    w.request_activation_token().is_ok()
}
/// Asks for one to bring another window of the program forward. X11 needs none.
pub fn token_for_another(w: &Window) -> Option<winit::event_loop::AsyncRequestSerial> {
    use winit::platform::startup_notify::WindowExtStartupNotify;
    surface(w)?;
    w.request_activation_token().ok()
}
/// The window that opens, or the one that gets the files, will use it to come forward.
pub fn token_received(t: winit::window::ActivationToken) {
    winit::platform::startup_notify::set_activation_token_env(t);
}
/// Brings the window forward with the token of whoever asked for the file (xdg-activation).
pub fn activation(e: &ActiveEventLoop, w: &Window, t: String) -> bool {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let (Ok(RawDisplayHandle::Wayland(d)), Ok(RawWindowHandle::Wayland(s))) = (e.display_handle().map(|d| d.as_raw()), w.window_handle().map(|h| h.as_raw())) {
        // SAFETY: the display and the surface are this window's, which is still alive.
        return unsafe { crate::activation::activation(d.display.as_ptr(), s.surface.as_ptr(), t) }.is_some();
    }
    false
}
/// Where the pointer is in a window of X11, in its pixels, while files are dropped on it: winit
/// does not say. The connection is opened only for this.
pub fn pointer(w: &Window) -> Option<(f64, f64)> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::protocol::xproto::ConnectionExt;
    let id = match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
        Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
        _ => return None,
    };
    x11rb::xcb_ffi::load_libxcb().ok()?;
    let (c, _) = x11rb::xcb_ffi::XCBConnection::connect(None).ok()?;
    let p = c.query_pointer(id).ok()?.reply().ok()?;
    p.same_screen.then_some((p.win_x as f64, p.win_y as f64))
}
/// Listens for files dropped on the windows of the program, which winit does not do on Wayland:
/// `f` gets the surface they are over (`surface`) and what happens.
pub fn listen_drops(e: &ActiveEventLoop, f: impl Fn(usize, crate::ui::Event) + Send + 'static) {
    if let Ok(RawDisplayHandle::Wayland(d)) = e.display_handle().map(|d| d.as_raw()) {
        // SAFETY: the connection lives until `exiting`, which ends the process.
        unsafe { crate::dnd::listen(d.display.as_ptr(), f) }
    }
}
/// Takes away the windows for the desktop, although the process goes on for a while. Returns whether it is
/// done; if not, it is once the event loop is gone.
/// On Wayland a window only goes when the connection does, and it cannot be closed: other threads use it.
pub fn hang_up(e: &ActiveEventLoop) -> bool {
    match e.display_handle().map(|d| d.as_raw()) {
        // SAFETY: the connection is open while there is an event loop.
        Ok(RawDisplayHandle::Wayland(d)) => unsafe { crate::dnd::hang_up(d.display.as_ptr()) },
        _ => false,
    }
}
/// What `listen_drops` calls a window.
pub fn surface(w: &Window) -> Option<usize> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Wayland(s)) => Some(s.surface.as_ptr() as usize),
        _ => None,
    }
}
/// Control, the key for shortcuts.
pub fn ctrl(m: ModifiersState) -> bool {
    m.control_key()
}
/// What a key means here: nothing special.
pub fn key(k: Key, m: ModifiersState, _: bool) -> (Key, Mods) {
    (k, Mods { ctrl: ctrl(m), shift: m.shift_key(), alt: m.alt_key() })
}
pub fn click_is_right(_: ModifiersState) -> bool {
    false
}
// There is no menu bar outside the window, nor a way to quit without it.
pub fn install_menu(_: impl FnOnce() -> Vec<crate::ui::menubar::Menu>, _: &'static str) {}
pub fn set_unsaved(_: bool) {}

/// Whether input methods and the changes of theme come through the window.
pub const THROUGH_WINDOW: bool = false;
/// Recent documents are told to nobody else.
pub fn note_recent(_: &Path) {}
/// Files opened from outside arrive as arguments here.
pub fn external_documents(_: EventSender) {}
/// The desktop itself places the window.
pub fn before_showing(_: &Window) {}

/// The clipboard and PRIMARY: `clipboard` on Wayland, `x11_clipboard` on X11.
#[derive(Default)]
pub struct Clipboard(Option<crate::clipboard::Wayland>, crate::x11_clipboard::Lazy);
impl Clipboard {
    /// Once there is a window.
    pub fn connect(&mut self, e: &ActiveEventLoop, _: &Window, sender: EventSender) {
        match e.display_handle().map(|d| d.as_raw()) {
            Ok(RawDisplayHandle::Wayland(d)) => {
                // SAFETY: the connection lives until `exiting`, which ends the process.
                unsafe { self.0 = Some(crate::clipboard::Wayland::listen(d.display.as_ptr(), sender)) }
            }
            // Nothing is opened yet: the first copy, paste or selection does it.
            Ok(RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_)) => self.1.enable(sender),
            _ => {}
        }
    }
    /// Takes the clipboard with what was copied: its text now, the rest when asked.
    pub fn copy(&mut self, o: std::sync::Arc<crate::clip::Offer>) {
        if self.1.on() {
            return self.1.copy(o);
        }
        if let Some(w) = &self.0 {
            w.copy(o);
        }
    }
    /// Before the connection the other threads use is closed. On X11 the clipboard manager,
    /// if there is one, takes a copy of what was copied here.
    pub fn release(&mut self) {
        self.1.hand_over();
    }
    /// The X11 clipboard, for bringing the window forward.
    pub fn x11(&mut self) -> Option<&mut crate::x11_clipboard::Lazy> {
        self.1.on().then_some(&mut self.1)
    }
    /// PRIMARY follows whether something is selected in the window.
    pub fn selection_changed(&mut self, has: bool) {
        if self.1.on() {
            self.1.selection_changed(has);
        } else if let Some(w) = &self.0 {
            w.selection_changed(has);
        }
    }
    pub fn owns_primary(&self) -> bool {
        if self.1.on() {
            self.1.owns_primary()
        } else {
            self.0.as_ref().is_some_and(|w| w.owns_primary())
        }
    }
    /// What another program has selected.
    pub fn read_primary(&mut self) -> Option<String> {
        if self.1.on() {
            self.1.read_primary()
        } else {
            self.0.as_ref()?.read_primary()
        }
    }
    /// Another program asked for the text selected here: this is it.
    pub fn answer_primary(&mut self, text: Option<String>) {
        if self.1.on() {
            self.1.answer_primary(text);
        } else if let Some(w) = &self.0 {
            w.answer_primary(text);
        }
    }
    /// Whether PRIMARY can be asked for: on X11 always, on Wayland if the compositor has it.
    pub fn has_primary(&self) -> bool {
        self.1.on() || self.0.as_ref().is_some_and(|w| w.has_primary())
    }
}
impl crate::clip::Source for Clipboard {
    fn text(&mut self) -> Option<String> {
        if self.1.on() {
            return self.1.text();
        }
        self.0.as_mut()?.text()
    }
    fn has(&mut self, mime: &str) -> bool {
        if self.1.on() {
            return self.1.has(mime);
        }
        self.0.as_mut().is_some_and(|w| w.has(mime))
    }
    fn read(&mut self, mime: &str) -> Option<Vec<u8>> {
        if self.1.on() {
            return self.1.read(mime);
        }
        self.0.as_mut()?.read(mime)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flatpak_has_a_single_window_too() {
        let d = testdir::TempDir::new("instance");
        let (own, id) = (d.to_path_buf(), OsStr::new("org.example.App"));
        assert_eq!(instance_dir(own.clone(), None), own);
        // An old one, without that folder.
        assert_eq!(instance_dir(own.clone(), Some(id)), own);
        std::fs::create_dir_all(own.join("app/org.example.App")).unwrap();
        assert_eq!(instance_dir(own.clone(), Some(id)), own.join("app/org.example.App"));
    }
}
