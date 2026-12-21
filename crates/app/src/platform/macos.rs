//! macOS: ~/Library folders, `open`, `defaults`, the general pasteboard and the
//! "open documents" message Finder sends instead of passing the files as arguments.
//! Cocoa is reached through the Objective-C runtime that winit already links: no new crates.
use crate::ui::{EventSender, Event};
use std::ffi::{c_char, c_void, CStr};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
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
pub fn prepare_event_loop(b: &mut winit::event_loop::EventLoopBuilder<Event>) -> &mut winit::event_loop::EventLoopBuilder<Event> {
    use winit::platform::macos::EventLoopBuilderExtMacOS;
    b.with_default_menu(false)
}
pub fn attributes(a: WindowAttributes, _: &ActiveEventLoop, _: &'static str) -> WindowAttributes {
    a
}
pub fn request_token(_: &Window) -> bool {
    false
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

// The Objective-C runtime.
type Id = *mut c_void;
type Sel = *const c_void;
#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Sel;
    fn class_addMethod(class: Id, sel: Sel, imp: *const c_void, kinds: *const c_char) -> i8;
    fn objc_msgSend();
}
fn sel(n: &CStr) -> Sel {
    // SAFETY: the name is a valid C string.
    unsafe { sel_registerName(n.as_ptr()) }
}
/// `objc_msgSend` with the real signature of each message, as Apple requires on arm64.
macro_rules! message {
    ($o:expr, $s:literal $(, $a:expr => $t:ty)* ; $r:ty) => {{
        let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $r = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        f($o, sel($s) $(, $a)*)
    }};
}

static SENDER: OnceLock<EventSender> = OnceLock::new();

/// `-[NSApplicationDelegate application:openURLs:]`: Finder's "Open" and "Open With".
extern "C" fn open_urls(_: Id, _: Sel, _: Id, urls: Id) {
    let mut v = vec![];
    // SAFETY: `urls` is an NSArray of NSURL, as the method's contract says.
    unsafe {
        let n = message!(urls, c"count"; usize);
        for i in 0..n.min(1000) {
            let u = message!(urls, c"objectAtIndex:", i => usize; Id);
            if u.is_null() || message!(u, c"isFileURL"; i8) == 0 {
                continue;
            }
            let r = message!(u, c"fileSystemRepresentation"; *const c_char);
            if !r.is_null() {
                v.extend(super::path_from_bytes(CStr::from_ptr(r).to_bytes()));
            }
        }
    }
    if let (Some(em), false) = (SENDER.get(), v.is_empty()) {
        em(Event::Open(v));
    }
}
/// Adds `application:openURLs:` to winit's application delegate, which does not have it.
/// Must run after the event loop exists and before it runs, so the first files are not lost.
pub fn external_documents(em: EventSender) {
    if SENDER.set(em).is_err() {
        return;
    }
    // SAFETY: winit registers this class when it creates the event loop; the types match `open_urls`.
    unsafe {
        let c = objc_getClass(c"WinitApplicationDelegate".as_ptr());
        if !c.is_null() {
            class_addMethod(c, sel(c"application:openURLs:"), open_urls as *const c_void, c"v@:@@".as_ptr());
        }
    }
}

/// The general pasteboard, with every format (see `clip_mac.rs`).
pub use super::clip_mac::Clipboard;
