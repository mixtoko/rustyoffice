//! Windows: %APPDATA% and %LOCALAPPDATA%, the registry, ShellExecute, the clipboard and
//! a loopback TCP channel with a secret token for the single instance (Rust's standard
//! library has no Unix sockets or named pipes there). Win32 is called directly: no new crates.
use crate::ui::{EventSender, Key, Mods};
use std::borrow::Cow;
use std::ffi::{c_void, OsStr};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowAttributes};

type Handle = *mut c_void;
#[link(name = "kernel32")]
extern "system" {
    fn AttachConsole(process: u32) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn GetExitCodeProcess(h: Handle, code: *mut u32) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn GetProcessTimes(h: Handle, start: *mut [u32; 2], end: *mut [u32; 2], kernel: *mut [u32; 2], user: *mut [u32; 2]) -> i32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetCurrentProcess() -> Handle;
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, about: *const c_void, size: u32) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
}
/// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`.
#[repr(C)]
#[derive(Default)]
struct JobLimits {
    times: [i64; 2],
    flags: u32,
    working_set: [usize; 2],
    processes: u32,
    affinity: usize,
    classes: [u32; 2],
    transfers: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peaks: [usize; 2],
}
/// This process cannot ask for more memory than that: what it asks for beyond fails.
pub fn limit_memory(bytes: usize) {
    const PROCESS_MEMORY: u32 = 0x100;
    let l = JobLimits { flags: PROCESS_MEMORY, process_memory: bytes, ..Default::default() };
    // SAFETY: the structure is read during the call with its own size. The job is left open: it lasts as
    // long as the process. If it fails there is no limit.
    unsafe {
        let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        SetInformationJobObject(j, 9, (&raw const l).cast(), size_of::<JobLimits>() as u32);
        AssignProcessToJobObject(j, GetCurrentProcess());
    }
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(window: Handle, op: *const u16, file: *const u16, params: *const u16, folder: *const u16, show: i32) -> Handle;
    fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(process: u32) -> i32;
    fn GetSystemMetrics(which: i32) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(key: Handle, subkey: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, mode: u32) -> i32;
    fn CoUninitialize();
}
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// UTF-16 ending in NUL, as Win32 wants it.
fn width(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn known_folder(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}
/// Settings roam with the user.
pub fn base_config() -> Option<PathBuf> {
    known_folder("APPDATA")
}
/// Recent documents and the single-instance port belong to this machine.
pub fn state_base_dir() -> Option<PathBuf> {
    known_folder("LOCALAPPDATA")
}
pub fn base_cache() -> Option<PathBuf> {
    known_folder("LOCALAPPDATA")
}
pub fn home_dir() -> Option<PathBuf> {
    known_folder("USERPROFILE")
}

/// The program has no console of its own (it is a window program): `--help`, `--pdf`
/// and `--screenshot` write to the one they were started from, if any.
pub fn at_start() {
    // SAFETY: no preconditions; it fails harmlessly when there is no parent console.
    unsafe { AttachConsole(u32::MAX) };
}
pub fn release_memory() {}
pub fn at_exit() {}
pub fn hang_up(_: &ActiveEventLoop) -> bool {
    true
}
pub fn waits_at_exit() -> bool {
    false
}
pub use super::end_win::told_to_end;

pub fn path_to_bytes(p: &Path) -> Option<Cow<'_, [u8]>> {
    p.to_str().map(|s| Cow::Borrowed(s.as_bytes()))
}
pub fn path_from_bytes(b: &[u8]) -> Option<PathBuf> {
    std::str::from_utf8(b).ok().filter(|s| !s.contains('\0')).map(PathBuf::from)
}
/// Under %LOCALAPPDATA% only the user can read: nothing else to do.
pub fn private_dir(p: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(p)
}
pub fn make_private(_: &Path) {}
pub fn executable(p: &Path) -> bool {
    p.is_file()
}
/// `file:///C:/…` address of an absolute path, or `file://server/…` of a shared one.
pub fn file_url(p: &Path) -> String {
    super::rules::windows_url(&p.to_string_lossy())
}

/// No console window flashes, and the child's tree can be killed with `taskkill /T`.
pub fn own_process_group(c: &mut Command) -> &mut Command {
    c.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
}
/// Name of the computer, as LibreOffice writes it.
pub fn host_name() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_default()
}
/// The account's user name.
pub fn user_name() -> Option<String> {
    std::env::var("USERNAME").ok()
}
/// When a process began, in the units of the system.
pub fn process_start(pid: u32) -> Option<u64> {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    // SAFETY: the handle is checked and closed; the times (two halves, the low one first) are written to locals.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut t = [[0u32; 2]; 4];
        let [start, end, kernel, user] = &mut t;
        let done = GetProcessTimes(h, start, end, kernel, user) != 0;
        CloseHandle(h);
        done.then(|| u64::from(t[0][1]) << 32 | u64::from(t[0][0]))
    }
}
/// Whether a process with this number is running (for the recovery copies of other windows).
pub fn process_alive(pid: u32) -> bool {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;
    // SAFETY: the handle is checked and closed; the exit code is written to a local.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut c = 0;
        let alive = GetExitCodeProcess(h, &mut c) != 0 && c == STILL_ACTIVE;
        CloseHandle(h);
        alive
    }
}
pub fn kill_group(h: &mut Child) {
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &h.id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    let _ = h.kill();
}

/// A text of the registry, of the machine or of this person. A long one is none.
pub fn registry_text(machine: bool, sub: &str, value: &str) -> Option<String> {
    let (sub, value) = (width(sub), width(value));
    let mut d = [0u16; 128];
    let mut n = std::mem::size_of_val(&d) as u32;
    let root = if machine { 0x8000_0002u32 } else { 0x8000_0001 };
    // SAFETY: both are predefined keys; the size is that of the buffer, and only a text is asked for (RRF_RT_REG_SZ).
    let r = unsafe { RegGetValueW(root as i32 as isize as Handle, sub.as_ptr(), value.as_ptr(), 0x2, std::ptr::null_mut(), d.as_mut_ptr().cast(), &mut n) };
    (r == 0).then(|| String::from_utf16_lossy(d.split(|c| *c == 0).next().unwrap_or_default()))
}
/// `AppsUseLightTheme` is 0 when the user chose dark apps.
pub fn dark_theme() -> Option<bool> {
    let (sub, value) = (width(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), width("AppsUseLightTheme"));
    let (mut d, mut n) = (0u32, 4u32);
    // SAFETY: HKEY_CURRENT_USER is a predefined key; the buffer is a DWORD and says so.
    let r = unsafe { RegGetValueW(0x8000_0001u32 as i32 as isize as Handle, sub.as_ptr(), value.as_ptr(), 0x10, std::ptr::null_mut(), (&mut d as *mut u32).cast(), &mut n) };
    (r == 0).then_some(d == 0)
}

/// Whether what there is at `p` comes from another computer: its drive is a network one.
pub fn is_remote(p: &Path) -> bool {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(d)) = p.components().next() else { return true };
    let (Prefix::Disk(l) | Prefix::VerbatimDisk(l)) = d.kind() else { return true };
    // SAFETY: plain Win32 call with a NUL-terminated string. 2, 3, 5 and 6 are removable, fixed,
    // optical and in memory; 4 is of the network.
    !matches!(unsafe { GetDriveTypeW(width(format!("{}:\\", l as char)).as_ptr()) }, 2 | 3 | 5 | 6)
}
/// Opens a new message in the mail program with the file attached; nothing is sent. It waits.
pub fn compose_mail(f: &Path) -> Result<(), String> {
    super::mail_win::compose(f).map_err(|()| super::NO_MAIL.into())
}
/// Opens with the default program (ShellExecute), in another thread so nothing waits.
pub fn open_external(what: &OsStr) -> Result<(), String> {
    let what = width(what);
    std::thread::spawn(move || {
        // SAFETY: plain Win32 calls with NUL-terminated strings that outlive them.
        unsafe {
            // Some handlers are COM objects. 0x2 | 0x4: apartment threaded, without OLE1 DDE.
            let com = CoInitializeEx(std::ptr::null_mut(), 0x6) >= 0;
            ShellExecuteW(std::ptr::null_mut(), width("open").as_ptr(), what.as_ptr(), std::ptr::null(), std::ptr::null(), 1);
            // Left on this thread before it ends, and only if it was entered.
            if com {
                CoUninitialize();
            }
        }
    });
    Ok(())
}

/// LibreOffice: in the PATH or where its installer leaves it.
pub fn soffice() -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join("soffice.exe")).collect()).unwrap_or_default();
    for (var, sub) in [("ProgramFiles", r"LibreOffice\program"), ("ProgramFiles(x86)", r"LibreOffice\program"), ("LOCALAPPDATA", r"Programs\LibreOffice\program")] {
        if let Some(d) = known_folder(var) {
            v.push(d.join(sub).join("soffice.exe"));
        }
    }
    v.into_iter().find(|f| f.is_absolute() && executable(f))
}

/// File with the port and the token of the component's single window.
pub fn instance_path(id: &str) -> Option<PathBuf> {
    state_base_dir().map(|b| crate::component::folder(&b).join(format!("{id}.puerto")))
}
pub type Stream = TcpStream;
pub struct Listener {
    l: TcpListener,
    token: String,
}
const WAIT: Duration = Duration::from_secs(2);
pub fn connect(s: &Path) -> std::io::Result<Stream> {
    let t = std::fs::read_to_string(s)?;
    let (p, k) = t.trim().split_once(' ').ok_or(std::io::ErrorKind::InvalidData)?;
    let p: u16 = p.parse().map_err(|_| std::io::ErrorKind::InvalidData)?;
    let mut c = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, p).into(), WAIT)?;
    // Only who was just clicked may bring a window to the front, and here that is us: the
    // window that answers is let do it (ASFW_ANY), or its button would only blink.
    // SAFETY: no preconditions; failing changes nothing.
    unsafe { AllowSetForegroundWindow(u32::MAX) };
    c.set_write_timeout(Some(WAIT))?;
    c.write_all(format!("{k}\n").as_bytes())?;
    Ok(c)
}
/// Listens on a free loopback port and writes it, with a new token, where the others look.
pub fn bind(s: &Path) -> std::io::Result<Listener> {
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let token = super::new_token();
    if let Some(d) = s.parent() {
        std::fs::create_dir_all(d)?;
    }
    let t = s.with_extension("nuevo");
    std::fs::write(&t, format!("{} {token}\n", l.local_addr()?.port()))?;
    std::fs::rename(&t, s)?;
    Ok(Listener { l, token })
}
/// Only those who know the token get through: other users can reach a loopback port too.
pub fn accept(e: &Listener) -> std::io::Result<Stream> {
    loop {
        let (mut c, _) = e.l.accept()?;
        c.set_read_timeout(Some(WAIT))?;
        let mut k = vec![0; e.token.len() + 1];
        if c.read_exact(&mut k).is_ok() && k[..e.token.len()] == *e.token.as_bytes() && k[e.token.len()] == b'\n' {
            return Ok(c);
        }
    }
}

pub fn prepare_event_loop<T: 'static>(b: &mut winit::event_loop::EventLoopBuilder<T>) -> &mut winit::event_loop::EventLoopBuilder<T> {
    use winit::platform::windows::EventLoopBuilderExtWindows;
    b.with_msg_hook(super::typed_win::take)
}
/// Its place on the screen, while it is still hidden.
pub fn before_showing(w: &Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) {
        super::shell_win::keep_inside(h.hwnd.get() as *mut c_void);
    }
}
/// winit says itself on which window files are dropped.
pub fn listen_drops(_: &ActiveEventLoop, _: impl Fn(usize, crate::ui::Event) + Send + 'static) {}
pub fn surface(_: &Window) -> Option<usize> {
    None
}
/// Each component is its own app for the taskbar, though they are the same program.
pub fn attributes(a: WindowAttributes, _: &ActiveEventLoop, name: &'static str) -> WindowAttributes {
    let id = width(format!("RustyOffice.{name}"));
    // SAFETY: NUL-terminated string; it must be set before the first window appears.
    unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    use winit::platform::windows::WindowAttributesExtWindows;
    // SM_CXSMICON and SM_CXICON: the title bar, and the taskbar and Alt+Tab.
    a.with_window_icon(icon(name, 49)).with_taskbar_icon(icon(name, 11))
}
/// The icon of a component, which the packages leave beside the program, for one of the sizes of
/// the system.
fn icon(id: &str, size: i32) -> Option<winit::window::Icon> {
    use winit::platform::windows::IconExtWindows;
    let f = std::env::current_exe().ok()?.parent()?.join("icons").join(format!("{id}.ico"));
    // SAFETY: a plain question.
    let n = unsafe { GetSystemMetrics(size) }.clamp(16, 256) as u32;
    f.is_file().then(|| winit::window::Icon::from_path(&f, Some(winit::dpi::PhysicalSize::new(n, n))).ok()).flatten()
}
/// Where the pointer is in the window, in its pixels.
pub fn pointer(w: &Window) -> Option<(f64, f64)> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) else { return None };
    super::shell_win::pointer_in(h.hwnd.get() as *mut c_void)
}
pub fn request_token(_: &Window) -> bool {
    false
}
pub fn token_for_another(_: &Window) -> Option<winit::event_loop::AsyncRequestSerial> {
    None
}
pub fn token_received(_: winit::window::ActivationToken) {}
pub fn activation(_: &ActiveEventLoop, w: &Window, _: String) -> bool {
    // A minimised window takes no focus.
    w.set_minimized(false);
    w.focus_window();
    w.has_focus()
}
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
pub const THROUGH_WINDOW: bool = true;
/// What comes from outside: here, only text from other programs (see `typed_win.rs`).
pub fn external_documents(em: EventSender) {
    super::typed_win::send_to(em);
}
/// Adds a document to the Jump List of its app and to the system's recent ones.
pub fn note_recent(p: &Path) {
    super::shell_win::note_recent(p);
}

/// The clipboard, with every format (see `clip_win.rs`).
pub use super::clip_win::Clipboard;

// Windows has no CUPS: the printers come from its spooler and the pages are drawn here.
pub fn own_printers() -> Option<crate::ui::printer::Printers> {
    Some(super::print_win::printers())
}
pub fn own_trays(printer: &str) -> Option<Vec<crate::ui::printer::Tray>> {
    Some(super::print_win::trays(printer))
}
pub fn own_print(e: &crate::ui::printer::Submission, pages: &dyn layout::PageList, stop: &dyn Fn() -> bool) -> Option<Result<String, crate::ui::printer::Failure>> {
    Some(super::print_win::print(e, pages, None, stop))
}
