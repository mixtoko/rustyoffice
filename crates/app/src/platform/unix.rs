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

static ENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// It has been told to end: see `told_to_end`.
#[cfg(not(target_os = "macos"))]
pub fn is_ending() -> bool {
    ENDING.load(std::sync::atomic::Ordering::Relaxed)
}
/// Calls `then` when the system tells the program to end (the session closes, the computer goes off, the terminal
/// it was started from is closed), so that it leaves copies of what is not saved. If it takes too long, or it is
/// told again, it ends as if nobody listened.
pub fn told_to_end(then: impl Fn() + Send + 'static) {
    use std::os::fd::{AsRawFd, IntoRawFd};
    use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
    static TO: AtomicI32 = AtomicI32::new(-1);
    const PATIENCE: i32 = 20_000;
    /// Closing a terminal or a session says it several times at once: those are the same.
    const SAME: std::time::Duration = std::time::Duration::from_secs(1);
    extern "C" fn heard(n: libc::c_int) {
        let b = n as u8;
        // SAFETY: `write` can be called from a handler, and the byte lives until it returns. Whoever was
        // interrupted finds its `errno` as it was.
        unsafe {
            #[cfg(target_os = "macos")]
            let errno = libc::__error();
            #[cfg(not(target_os = "macos"))]
            let errno = libc::__errno_location();
            let was = *errno;
            libc::write(TO.load(Relaxed), (&raw const b).cast(), 1);
            *errno = was;
        }
    }
    let Ok((mut from, to)) = std::io::pipe() else { return };
    // SAFETY: both ends are open. Neither reading what there is nor the handler ever wait.
    if [from.as_raw_fd(), to.as_raw_fd()].iter().any(|f| unsafe { libc::fcntl(*f, libc::F_SETFL, libc::O_NONBLOCK) } < 0) {
        return;
    }
    TO.store(to.into_raw_fd(), Relaxed);
    let waits = std::thread::Builder::new().name("fin".into()).stack_size(64 << 10).spawn(move || {
        let mut there = libc::pollfd { fd: from.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let mut b = [0u8; 16];
        // SAFETY: one descriptor, that lives as long as this thread.
        while unsafe { libc::poll(&mut there, 1, -1) } <= 0 {}
        let Ok(1..) = std::io::Read::read(&mut from, &mut b) else { return };
        ENDING.store(true, Relaxed);
        then();
        std::thread::sleep(SAME);
        while std::io::Read::read(&mut from, &mut [0u8; 16]).is_ok_and(|n| n > 0) {}
        // SAFETY: as above; and it ends the process, as the signal would have done.
        unsafe {
            libc::poll(&mut there, 1, PATIENCE);
            libc::_exit(128 + i32::from(b[0]))
        }
    });
    if waits.is_err() {
        return;
    }
    for n in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
        // SAFETY: the handler only calls `write`; one that was ignored (`nohup`) goes on being so.
        unsafe {
            let mut a: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(n, std::ptr::null(), &mut a) != 0 || a.sa_sigaction == libc::SIG_IGN {
                continue;
            }
            a = std::mem::zeroed();
            a.sa_sigaction = heard as extern "C" fn(libc::c_int) as usize;
            a.sa_flags = libc::SA_RESTART;
            libc::sigaction(n, &a, std::ptr::null_mut());
        }
    }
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

#[cfg(test)]
mod end_tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    #[test]
    #[ignore = "it is the program that the next one ends"]
    fn told() {
        super::told_to_end(|| println!("\nheard"));
        println!("\nready");
        std::thread::sleep(Duration::from_secs(120));
    }
    /// Told several times at once, as when a terminal is closed, it has time to copy; told again, it ends.
    #[test]
    fn it_is_told_and_told_again() {
        for n in [libc::SIGTERM, libc::SIGHUP, libc::SIGINT] {
            let name = "platform::unix::end_tests::told";
            let mut c = Command::new(std::env::current_exe().unwrap()).args([name, "--exact", "--ignored", "--nocapture"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
            let pid = c.id() as i32;
            let mut said = BufReader::new(c.stdout.take().unwrap()).lines().map_while(Result::ok);
            assert!(said.any(|l| l == "ready"));
            for n in [n, libc::SIGHUP, n, n] {
                // SAFETY: a child of this test that nobody has waited for.
                unsafe { libc::kill(pid, n) };
            }
            assert!(said.any(|l| l == "heard"));
            std::thread::sleep(Duration::from_millis(500));
            assert!(c.try_wait().unwrap().is_none(), "it had no time");
            std::thread::sleep(Duration::from_secs(2));
            // SAFETY: as above.
            unsafe { libc::kill(pid, n) };
            let r = c.wait().unwrap();
            assert!(r.code().is_some_and(|c| c == 128 + n || c == 128 + libc::SIGHUP), "{r}");
        }
    }
}
