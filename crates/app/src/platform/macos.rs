//! macOS: ~/Library folders, `open`, `defaults`, the general pasteboard and the
//! "open documents" message Finder sends instead of passing the files as arguments.
//! Cocoa is reached through the Objective-C runtime that winit already links: no new crates.
use crate::ui::{Event, Key, Mods};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowAttributes};

fn library_dir(sub: &str) -> Option<PathBuf> {
    super::home_dir().map(|h| h.join("Library").join(sub))
}
pub fn base_config() -> Option<PathBuf> {
    library_dir("Application Support")
}
pub fn state_base_dir() -> Option<PathBuf> {
    library_dir("Application Support")
}
pub fn base_cache() -> Option<PathBuf> {
    library_dir("Caches")
}
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).filter(|c| c.is_absolute() && c != Path::new("/"))
}

pub fn at_start() {}
pub fn release_memory() {}
pub fn at_exit() {}
pub fn hang_up(_: &ActiveEventLoop) -> bool {
    true
}
pub fn waits_at_exit() -> bool {
    false
}

/// `defaults` only knows the key when the dark appearance is on.
pub fn dark_theme() -> Option<bool> {
    let s = Command::new("/usr/bin/defaults").args(["read", "-g", "AppleInterfaceStyle"]).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    Some(s.status.success() && String::from_utf8_lossy(&s.stdout).trim().eq_ignore_ascii_case("dark"))
}

/// Whether what there is at `p` comes from another computer.
pub fn is_remote(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return true };
    // SAFETY: a zeroed `statfs` is valid, and it is only read if the call filled it in.
    unsafe {
        let mut s: libc::statfs = std::mem::zeroed();
        // What does not exist is said later.
        libc::statfs(c.as_ptr(), &mut s) == 0 && s.f_flags as u64 & libc::MNT_LOCAL as u64 == 0
    }
}
/// Opens a new message in the mail program with the file attached; nothing is sent. It waits.
pub fn compose_mail(f: &Path) -> Result<(), String> {
    let r = Command::new("/usr/bin/open").args(["-b", "com.apple.mail"]).arg(f).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    if r.is_ok_and(|s| s.success()) { Ok(()) } else { Err(super::NO_MAIL.into()) }
}
/// Opens with the default program, without waiting.
pub fn open_external(what: &std::ffi::OsStr) -> Result<(), String> {
    let mut h = Command::new("/usr/bin/open")
        .arg(what)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| trf!("no se pudo abrir: {}", e))?;
    std::thread::spawn(move || h.wait());
    Ok(())
}

/// LibreOffice: in the PATH (Homebrew) or where its installer leaves it.
pub fn soffice() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join("soffice")).collect()).unwrap_or_default();
    v.push("/Applications/LibreOffice.app/Contents/MacOS/soffice".into());
    if let Some(h) = home_dir() {
        v.push(h.join("Applications/LibreOffice.app/Contents/MacOS/soffice"));
    }
    v.into_iter().find(|f| f.is_absolute() && super::executable(f))
}

/// There is no XDG_RUNTIME_DIR: the per-user temporary folder ($TMPDIR) is private too.
pub fn instance_path(id: &str) -> Option<PathBuf> {
    let t = std::env::temp_dir();
    t.is_absolute().then(|| t.join(format!("{id}.sock")))
}

/// Without winit's default menu: its Quit would end the program without asking to save.
/// Command-Q then arrives as a key, and the app asks as it does with Control-Q elsewhere.
pub fn prepare_event_loop<T: 'static>(b: &mut winit::event_loop::EventLoopBuilder<T>) -> &mut winit::event_loop::EventLoopBuilder<T> {
    use winit::platform::macos::EventLoopBuilderExtMacOS;
    b.with_default_menu(false)
}
/// Its place on the screen, while it is still hidden, and the text that comes without a key.
pub fn before_showing(w: &Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    super::typed_mac::listen();
    if let Ok(RawWindowHandle::AppKit(h)) = w.window_handle().map(|h| h.as_raw()) {
        // SAFETY: the view of a live window, on the thread of the event loop.
        unsafe { super::app_mac::keep_inside(h.ns_view.as_ptr()) };
    }
}
/// winit says itself on which window files are dropped.
pub fn listen_drops(_: &ActiveEventLoop, _: impl Fn(usize, crate::ui::Event) + Send + 'static) {}
pub fn surface(_: &Window) -> Option<usize> {
    None
}
pub fn attributes(a: WindowAttributes, _: &ActiveEventLoop, _: &'static str) -> WindowAttributes {
    a
}
/// Where the pointer is in the window, in its pixels.
pub fn pointer(w: &Window) -> Option<(f64, f64)> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(RawWindowHandle::AppKit(h)) = w.window_handle().map(|h| h.as_raw()) else { return None };
    // SAFETY: the view of a live window, on the thread of the event loop.
    let (x, y) = unsafe { super::app_mac::pointer_in(h.ns_view.as_ptr()) }?;
    let s = w.scale_factor();
    // Cocoa counts from the bottom.
    Some((x * s, w.inner_size().height as f64 - y * s))
}
pub fn request_token(_: &Window) -> bool {
    false
}
pub fn token_for_another(_: &Window) -> Option<winit::event_loop::AsyncRequestSerial> {
    None
}
pub fn token_received(_: winit::window::ActivationToken) {}
pub fn activation(_: &ActiveEventLoop, w: &Window, _: String) -> bool {
    w.focus_window();
    true
}
/// Command does what Control does elsewhere.
pub fn ctrl(m: ModifiersState) -> bool {
    m.control_key() || m.super_key()
}
/// What a key means here; `sheet`: in a spreadsheet.
pub fn key(k: Key, m: ModifiersState, sheet: bool) -> (Key, Mods) {
    super::rules::mac_key(k, super::rules::Held { shift: m.shift_key(), control: m.control_key(), option: m.alt_key(), command: m.super_key() }, sheet)
}
/// Control and a click are a right click.
pub fn click_is_right(m: ModifiersState) -> bool {
    m.control_key() && !m.super_key()
}
/// Input methods (which on a Mac also make the accents of dead keys) and the changes of theme
/// come through the window.
pub const THROUGH_WINDOW: bool = true;

/// Files from the Finder, the menu bar and the Dock (see `app_mac.rs`).
pub use super::app_mac::{external_documents, install_menu, note_recent, set_unsaved};

/// The general pasteboard, with every format (see `clip_mac.rs`).
pub use super::clip_mac::Clipboard;
