//! The only door to what is outside the program: the file dialogs of the desktop, other programs
//! and the network. It opens when a window does. In a command without one (`--screenshot`,
//! `--convert`…) and in the tests it stays shut: nothing appears on the desktop, nothing is started
//! or downloaded, and whoever asked is answered as if the user had cancelled.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// What is answered when the door is shut.
pub const SHUT: &str = "cancelado";

pub fn is_open() -> bool {
    !cfg!(test) && crate::IN_DESKTOP_SESSION.load(Relaxed)
}
fn through() -> Result<(), String> {
    #[cfg(test)]
    ASKED.fetch_add(1, Relaxed);
    if is_open() { Ok(()) } else { Err(SHUT.into()) }
}
#[cfg(test)]
/// Times something was asked for: what a test can look at.
pub static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Opens with the default program, without waiting.
pub fn open(what: &OsStr) -> Result<(), String> {
    through()?;
    crate::platform::open_external(what)
}
/// Opens a new message with the file attached; nothing is sent. It waits.
pub fn compose_mail(f: &Path) -> Result<(), String> {
    through()?;
    crate::platform::compose_mail(f)
}
pub fn download(url: &str, max: u64, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    through()?;
    ::spellcheck::install::curl_cancellable(url, max, cancel)
}

/// Which versions there are: from that address only, without following it anywhere else.
pub fn versions(url: &str, max: u64, seconds: u32, cancel: &AtomicBool) -> Result<Vec<u8>, ::spellcheck::install::Failed> {
    through()?;
    ::spellcheck::install::curl_direct(url, max, seconds, cancel).map_err(of_github)
}
/// What is said of what fails there.
fn of_github(e: ::spellcheck::install::Failed) -> ::spellcheck::install::Failed {
    use ::spellcheck::install::{Failed, Why};
    let text = match e.why {
        Why::Unreached => "No hay conexión con GitHub",
        Why::Busy => "GitHub no admite más consultas desde esta red por ahora. Inténtalo más tarde.",
        Why::Missing => "El archivo todavía no está en GitHub. Inténtalo más tarde.",
        Why::Other => return e,
    };
    Failed { why: e.why, text: text.into() }
}

/// Where GitHub keeps the files of a version, and nothing else is accepted.
const STORES: [&str; 2] = ["release-assets.githubusercontent.com", "objects.githubusercontent.com"];
/// A file of a version, telling how many bytes are here.
pub fn release_file(url: &str, max: u64, cancel: &AtomicBool, got: &dyn Fn(u64)) -> Result<Vec<u8>, String> {
    through()?;
    ::spellcheck::install::curl_sent(url, &STORES, max, cancel, got).map_err(|e| of_github(e).text)
}
/// Opens this program again, in the version that was just put in its place.
pub fn reopen(program: &Path, component: &str, files: &[PathBuf], unpacks: Option<&Path>) -> Result<(), String> {
    through()?;
    detached(order_to_reopen(program, component, files, unpacks))
}
/// Starts a program that is not a child of this one, on Linux: an AppImage that ends waits for all of its children.
fn detached(mut c: std::process::Command) -> Result<(), String> {
    #[cfg(all(unix, not(target_os = "macos")))]
    // SAFETY: between the two it only asks for another process and ends the one in the middle, without
    // touching memory. If the program does not start, the last one says so in the usual way.
    unsafe {
        std::os::unix::process::CommandExt::pre_exec(&mut c, || match libc::fork() {
            0 => Ok(()),
            -1 => Err(std::io::Error::last_os_error()),
            _ => libc::_exit(0),
        });
    }
    let mut c = c.spawn().map_err(|e| e.to_string())?;
    // The one in the middle, which has ended.
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = c.wait();
    #[cfg(any(not(unix), target_os = "macos"))]
    let _ = &mut c;
    Ok(())
}
fn order_to_reopen(program: &Path, component: &str, files: &[PathBuf], unpacks: Option<&Path>) -> std::process::Command {
    let mut c = std::process::Command::new(program);
    if let Some(d) = unpacks {
        c.env("APPIMAGE_EXTRACT_AND_RUN", "1").env("TMPDIR", d);
    }
    let null = std::process::Stdio::null;
    c.arg("--component").arg(component).args(files).stdin(null()).stdout(null()).stderr(null());
    c
}
/// Whether this program is an AppImage that had to be asked to unpack itself: the next one needs it again.
pub fn unpacked() -> bool {
    std::env::current_exe().is_ok_and(|e| e.components().any(|c| c.as_os_str().to_string_lossy().starts_with("appimage_extracted_")))
}
/// Runs an installer that was checked, without waiting: this program is ending.
pub fn run_installer(program: &Path, args: &[std::ffi::OsString], held: &std::fs::File) -> Result<(), String> {
    through()?;
    order_to_install(program, args, held).and_then(|mut c| c.spawn()).map(|_| ()).map_err(|e| e.to_string())
}
/// With `held` as its input, which stays open for as long as it runs.
pub(crate) fn order_to_install(program: &Path, args: &[std::ffi::OsString], held: &std::fs::File) -> std::io::Result<std::process::Command> {
    let null = std::process::Stdio::null;
    let mut c = std::process::Command::new(program);
    c.args(args).stdin(held.try_clone()?).stdout(null()).stderr(null());
    Ok(c)
}

/// The dialogs to choose files. They wait: call them from a thread of their own.
#[derive(Clone, Default)]
pub struct FileDialog(rfd::FileDialog);
impl FileDialog {
    pub fn new() -> FileDialog {
        FileDialog::default()
    }
    pub fn set_title(self, s: impl Into<String>) -> FileDialog {
        FileDialog(self.0.set_title(s))
    }
    pub fn set_file_name(self, s: impl Into<String>) -> FileDialog {
        FileDialog(self.0.set_file_name(s))
    }
    pub fn set_directory(self, d: impl AsRef<Path>) -> FileDialog {
        FileDialog(self.0.set_directory(d))
    }
    pub fn add_filter(self, name: impl Into<String>, extensions: &[impl ToString]) -> FileDialog {
        FileDialog(self.0.add_filter(name, extensions))
    }
    pub fn pick_file(self) -> Option<PathBuf> {
        through().ok()?;
        self.0.pick_file()
    }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        through().ok()?;
        self.0.pick_files()
    }
    pub fn pick_folder(self) -> Option<PathBuf> {
        through().ok()?;
        self.0.pick_folder()
    }
    pub fn pick_folders(self) -> Option<Vec<PathBuf>> {
        through().ok()?;
        self.0.pick_folders()
    }
    pub fn save_file(self) -> Option<PathBuf> {
        through().ok()?;
        self.0.save_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In a program of the next test: it opens another, and ends as one that came from an AppImage.
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    #[ignore = "it is started by the next one"]
    fn one_that_is_reopened() {
        let Some(p) = std::env::var_os("REOPENS") else { return };
        // It was just written: what another test was starting has it for an instant.
        assert!((0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            detached(order_to_reopen(Path::new(&p), "rustycalc", &["/a b".into()], None)).is_ok()
        }));
        assert!(detached(std::process::Command::new("/there is no such program")).is_err());
        crate::platform::at_exit();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn it_does_not_wait_for_the_new_one() {
        use std::os::unix::fs::PermissionsExt;
        let d = testdir::TempDir::new("reopened");
        std::fs::create_dir_all(&*d).unwrap();
        let (p, log) = (d.join("new"), d.join("log"));
        std::fs::write(&p, format!("#!/bin/sh\necho $$ \"$@\" > '{0}.half'\nmv '{0}.half' '{0}'\nexec sleep 30\n", log.display())).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        let start = std::time::Instant::now();
        let s = std::process::Command::new(std::env::current_exe().unwrap()).args(["outside::tests::one_that_is_reopened", "--exact", "--ignored"]).env("REOPENS", &p).env("APPIMAGE", "/x").stdout(std::process::Stdio::null()).status().unwrap();
        assert!(s.success());
        assert!(start.elapsed().as_secs() < 20, "it waited for it");
        while !log.exists() {
            assert!(start.elapsed().as_secs() < 60);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let said = std::fs::read_to_string(&log).unwrap();
        let (pid, args) = said.trim().split_once(' ').unwrap();
        assert_eq!(args, "--component rustycalc /a b");
        let pid: i32 = pid.parse().unwrap();
        // SAFETY: it goes on, and it is the one of this test: it is stopped.
        assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
    }
    #[test]
    fn it_unpacks_where_it_is_told() {
        let env = |d| order_to_reopen(Path::new("/x"), "rustyoffice", &[], d).get_envs().map(|(k, v)| (k.to_owned(), v.map(|v| v.to_owned()))).collect::<Vec<_>>();
        assert_eq!(env(None), []);
        assert_eq!(env(Some(Path::new("/d"))), [("APPIMAGE_EXTRACT_AND_RUN".into(), Some("1".into())), ("TMPDIR".into(), Some("/d".into()))]);
    }
    #[test]
    fn shut_in_the_tests() {
        // Even if something else in the program says there is a window.
        assert!(!is_open());
        let d = || FileDialog::new().set_title("x").set_directory("/").set_file_name("x").add_filter("x", &["x"]);
        assert_eq!((d().pick_file(), d().pick_files(), d().pick_folder(), d().save_file()), (None, None, None, None));
        assert_eq!(open(OsStr::new("https://example.invalid")), Err(SHUT.into()));
        assert_eq!(compose_mail(Path::new("/x")), Err(SHUT.into()));
        assert_eq!(download("https://example.invalid/x", 10, &AtomicBool::new(false)), Err(SHUT.into()));
        assert_eq!(versions("https://example.invalid/x", 10, 1, &AtomicBool::new(false)), Err(SHUT.into()));
        assert_eq!(release_file("https://example.invalid/x", 10, &AtomicBool::new(false), &|_| ()), Err(SHUT.into()));
        assert_eq!(reopen(Path::new("/x"), "rustyoffice", &[], None), Err(SHUT.into()));
        assert_eq!(run_installer(Path::new("/x"), &[], &std::fs::File::open(std::env::current_exe().unwrap()).unwrap()), Err(SHUT.into()));
        assert!(ASKED.load(Relaxed) >= 10);
    }

    #[test]
    fn what_github_does_not_give() {
        use ::spellcheck::install::{Failed, Why};
        let say = |why| of_github(Failed { why, text: "x".into() }).text;
        assert!(say(Why::Unreached).contains("GitHub") && say(Why::Busy).contains("más tarde") && say(Why::Missing).contains("todavía"));
        assert_eq!(say(Why::Other), "x");
    }

    /// Nobody goes round the door: the calls that reach outside are only in this file.
    #[test]
    fn the_only_door() {
        fn walk(d: &Path, v: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, v);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    v.push(p);
                }
            }
        }
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut v = vec![];
        walk(&src, &mut v);
        assert!(v.len() > 100, "{}", v.len());
        let mut wrong = vec![];
        for p in v.iter().filter(|p| **p != src.join("outside.rs")) {
            let s = std::fs::read_to_string(p).unwrap();
            for (i, l) in s.lines().enumerate().filter(|(_, l)| !l.trim_start().starts_with("//")) {
                if ["rfd::", "use rfd", "platform::open_external", "platform::compose_mail", "install::curl", "curl_cancellable", "curl_direct", "curl_sent"].iter().any(|k| l.contains(k)) {
                    wrong.push(format!("{}:{}: {}", p.display(), i + 1, l.trim()));
                }
            }
        }
        assert!(wrong.is_empty(), "use crate::outside instead:\n{}", wrong.join("\n"));
    }
}
