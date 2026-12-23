//! What Linux, the BSDs and macOS share: paths are bytes, processes have groups,
//! files have permission bits and the single instance talks over a Unix socket.
use std::borrow::Cow;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

/// A path as it is written in our own files and messages.
pub fn path_to_bytes(p: &Path) -> Option<Cow<'_, [u8]>> {
    Some(Cow::Borrowed(p.as_os_str().as_bytes()))
}
pub fn path_from_bytes(b: &[u8]) -> Option<PathBuf> {
    (!b.contains(&0)).then(|| PathBuf::from(OsStr::from_bytes(b)))
}

/// Folder only the user can read.
pub fn private_dir(p: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(p)
}
/// File only the user can read.
pub fn make_private(p: &Path) {
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
}
pub fn executable(p: &Path) -> bool {
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `file://` address of an absolute path.
pub fn file_url(p: &Path) -> String {
    let mut s = String::from("file://");
    for b in p.as_os_str().as_bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => s.push(*b as char),
            _ => s += &format!("%{b:02X}"),
        }
    }
    s
}

/// The child gets its own process group, so it can be killed with everything it started.
pub fn own_process_group(c: &mut Command) -> &mut Command {
    c.process_group(0)
}
/// When a process began, in the units of the system.
pub fn process_start(pid: u32) -> Option<u64> {
    crate::recovery::start_time(pid)
}
/// Name of the computer, as LibreOffice writes it.
pub fn host_name() -> String {
    let mut b = [0u8; 256];
    // SAFETY: it writes at most the length it is given, and the last byte stays zero.
    let r = unsafe { libc::gethostname(b.as_mut_ptr().cast(), b.len() - 1) };
    let n = b.iter().position(|c| *c == 0).unwrap_or(0);
    if r == 0 { String::from_utf8_lossy(&b[..n]).into_owned() } else { String::new() }
}
/// Real name of the account (the GECOS field), or the user name.
pub fn user_name() -> Option<String> {
    // SAFETY: getpwuid_r writes into the buffer we give it and leaves `r` null if it finds nothing.
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut b = vec![0 as libc::c_char; 4096];
        let mut r: *mut libc::passwd = std::ptr::null_mut();
        if libc::getpwuid_r(libc::getuid(), &mut pw, b.as_mut_ptr(), b.len(), &mut r) == 0 && !r.is_null() {
            let s = |p: *const libc::c_char| if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() };
            let real = s(pw.pw_gecos).split(',').next().unwrap_or("").trim().to_string();
            Some(if real.is_empty() { s(pw.pw_name) } else { real })
        } else {
            None
        }
    }
}
/// Whether a process with this number is running (for the recovery copies of other windows).
pub fn process_alive(pid: u32) -> bool {
    // SAFETY: signal 0 only checks. EPERM: it exists but belongs to someone else.
    unsafe { libc::kill(pid as i32, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
}
pub fn kill_group(h: &mut Child) {
    // SAFETY: we created the group and the child has not been reaped yet.
    unsafe { libc::kill(-(h.id() as i32), libc::SIGKILL) };
}

/// Single instance: a Unix socket in a folder that only the user can enter.
pub type Listener = UnixListener;
pub type Stream = UnixStream;
pub fn connect(s: &Path) -> std::io::Result<Stream> {
    UnixStream::connect(s)
}
pub fn bind(s: &Path) -> std::io::Result<Listener> {
    UnixListener::bind(s)
}
pub fn accept(l: &Listener) -> std::io::Result<Stream> {
    l.accept().map(|c| c.0)
}

// There is CUPS: nothing of its own.
pub fn own_printers() -> Option<crate::ui::printer::Printers> {
    None
}
pub fn own_trays(_: &str) -> Option<Vec<crate::ui::printer::Tray>> {
    None
}
pub fn own_print(_: &crate::ui::printer::Submission, _: &dyn layout::PageList, _: &dyn Fn() -> bool) -> Option<Result<String, crate::ui::printer::Failure>> {
    None
}
