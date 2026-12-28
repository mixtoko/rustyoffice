//! Puts a version in the place of the one that is running. What is downloaded is kept in memory, checked
//! there against the signed list, and written from there: nobody can change it in between. It goes to a
//! new folder that only this person can read, beside the program, and takes its place in one step. The one
//! there was stays beside it. If anything fails before that step nothing has changed, and after it the old
//! one is put back.
use super::installed::Kind;
use super::others::{self, Installer, Tools, Waiting};
use super::signed;
use super::version::Version;
use signatures::crypto::Hash;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed, Ordering::SeqCst};
use std::time::{Duration, Instant};

/// No package comes near this.
pub const LARGEST: u64 = 400 << 20;
/// Folders that an installation that was interrupted may leave start like this.
const PRIVATE: &str = ".rustyoffice-update-";

#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    /// Bytes that are here, and all there are.
    Getting(u64, u64),
    /// It can no longer be left.
    Installing,
    /// The program that has to be opened now.
    Done(PathBuf),
    /// It is put when this program ends.
    Ready(Waiting),
    /// The person has to put it: the disk image is open.
    Opened,
    /// Nothing has changed.
    Failed(String),
    /// The one there was could not be put back: it is whole in this other file.
    Broken(PathBuf),
}

/// The file of a version for whoever has it installed like this; none if it is not put from here.
pub fn file(k: &Kind, v: &Version) -> Option<String> {
    let cpu = std::env::consts::ARCH;
    let windows = match cpu {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => return None,
    };
    match k {
        Kind::AppImage(_) => Some(format!("RustyOffice-{v}-{cpu}.AppImage")),
        Kind::Archive(_) => Some(format!("rustyoffice-{v}-linux-{cpu}.tar.gz")),
        Kind::Setup(_) => Some(format!("rustyoffice-{v}-windows-{windows}-setup.exe")),
        Kind::Msi(..) => Some(format!("rustyoffice-{v}-windows-{windows}.msi")),
        Kind::Bundle(_) => Some(format!("rustyoffice-{v}-macos-universal.dmg")),
        _ => None,
    }
}

/// Gets a file of a version, that has this many bytes at most, saying how many are here.
pub type Fetch<'a> = &'a dyn Fn(&str, u64, &dyn Fn(u64)) -> Result<Vec<u8>, String>;
pub struct Job<'a> {
    /// The version that is running.
    pub own: &'a Version,
    pub kind: &'a Kind,
    pub version: &'a Version,
    /// What the file has to measure.
    pub size: u64,
    pub keys: &'a [&'a str],
    /// Where what says that somebody is doing this is kept.
    pub state: &'a Path,
    pub fetch: Fetch<'a>,
    pub say: &'a dyn Fn(Step),
    pub cancel: &'a AtomicBool,
    /// Opens a file with the program of the system.
    pub open: &'a dyn Fn(&Path) -> Result<(), String>,
    pub tools: &'a Tools,
}
impl Job<'_> {
    /// How it ended, or why nothing has changed.
    pub fn run(&self) -> Result<Step, String> {
        let name = file(self.kind, self.version).ok_or("Esta instalación no se actualiza desde aquí")?;
        if self.keys.is_empty() || self.size == 0 || self.size > LARGEST {
            return Err("Esta instalación no se actualiza desde aquí".into());
        }
        // Although it is well signed: never one that is not newer, nor a trial for whoever has a finished one.
        if !super::release::suits(self.own, self.version) {
            return Err(NOT_NEWER.into());
        }
        let only = only(self.state)?;
        // Before downloading anything: whether it can be written there. What is started here unpacks in it.
        let (folder, beside) = match self.kind {
            // It only waits there, and nobody else writes in what is this person's.
            Kind::Setup(_) | Kind::Msi(..) => (Private::new(self.state)?, false),
            // If it cannot, the person puts it from the disk image.
            Kind::Bundle(app) => app.parent().and_then(|d| Private::new(d).ok()).map_or_else(|| Private::new(self.state).map(|d| (d, false)), |d| Ok((d, true)))?,
            k => (Private::new(program(k)?.parent().unwrap_or(Path::new("/")))?, true),
        };
        // Another window may have put another one since this one started.
        if !version_of(&program(self.kind)?, &folder).is_some_and(|there| super::release::suits(&there, self.version)) {
            return Err(NOT_NEWER.into());
        }
        step();
        let small = |n: &str, max| (self.fetch)(n, max, &|_| ());
        let sum = signed::sum(&small(signed::LIST, signed::LONGEST_LIST)?, &small(signed::SIGNATURE, signed::LONGEST_SIGNATURE)?, self.keys, &name)?;
        (self.say)(Step::Getting(0, self.size));
        let b = (self.fetch)(&name, self.size, &|n| (self.say)(Step::Getting(n, self.size)))?;
        if b.len() as u64 != self.size || Hash::Sha256.digest(&b) != sum {
            return Err(DAMAGED.into());
        }
        if self.cancel.load(Relaxed) {
            return Err(crate::outside::SHUT.into());
        }
        let _busy = Busy::new();
        (self.say)(Step::Installing);
        step();
        match self.kind {
            Kind::AppImage(f) => image(&folder, f, &b, self.version).map(Step::Done),
            Kind::Archive(prefix) => archive(&folder, prefix, &b, &name, self.version, &only),
            Kind::Setup(_) | Kind::Msi(..) => Installer::new(folder, self.kind, &name, &b).map(|i| Step::Ready(i.into())),
            Kind::Bundle(app) => match beside.then(|| others::bundle(&folder, app, &b, self.version, self.tools)).transpose()?.flatten() {
                Some(p) => Ok(Step::Done(p)),
                None => others::by_hand(self.state, &name, &b, self.open),
            },
            _ => Err("Esta instalación no se actualiza desde aquí".into()),
        }
    }
}
/// The file that is changed for another.
fn program(k: &Kind) -> Result<PathBuf, String> {
    let f = match k {
        Kind::AppImage(f) => fs::canonicalize(f).ok(),
        Kind::Archive(p) => Some(p.join("bin/rustyoffice")).filter(|f| f.is_file()),
        Kind::Bundle(a) => Some(a.join("Contents/MacOS/rustyoffice")),
        Kind::Setup(d) | Kind::Msi(d, _) => Some(d.join("rustyoffice.exe")),
        _ => None,
    };
    f.ok_or_else(|| "No se encuentra el programa instalado".into())
}

/// One at a time, although there are several programs open. It is free when this is dropped.
fn only(state: &Path) -> Result<File, String> {
    fs::create_dir_all(state).map_err(|e| why(&e))?;
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(state.join("actualizando")).map_err(|e| why(&e))?;
    // A program that somebody starts then has it open for an instant.
    for _ in 0..40 {
        if f.try_lock().is_ok() {
            return Ok(f);
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    Err("Ya se está instalando una versión nueva".into())
}
/// While files are being changed.
struct Busy;
static BUSY: AtomicUsize = AtomicUsize::new(0);
impl Busy {
    fn new() -> Busy {
        BUSY.fetch_add(1, SeqCst);
        Busy
    }
}
impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.fetch_sub(1, SeqCst);
    }
}
pub fn busy() -> bool {
    BUSY.load(SeqCst) > 0
}
/// The program is ending: what is being put in its place is ended first. If it takes too long it is cut,
/// which leaves a whole program all the same.
pub fn wait(most: Duration) {
    let start = Instant::now();
    while busy() && start.elapsed() < most {
        std::thread::sleep(Duration::from_millis(20));
    }
}
pub(super) fn why(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => "No hay permiso para escribir donde está instalado".into(),
        _ => ooxml::why_not_written(e),
    }
}

/// A new folder of this person only, which goes away with what is left in it.
#[derive(Debug)]
pub(super) struct Private(PathBuf);
impl Private {
    pub fn path(&self) -> &Path {
        &self.0
    }
    /// It stays when this is dropped.
    pub fn leave(mut self) {
        self.0 = PathBuf::new();
    }
    /// Removes those of other days.
    pub fn tidy(beside: &Path) {
        for e in fs::read_dir(beside).into_iter().flatten().flatten() {
            let old = || e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 24 * 3600);
            if e.file_name().to_str().is_some_and(|n| n.starts_with(PRIVATE)) && e.file_type().is_ok_and(|t| t.is_dir()) && old() {
                let _ = fs::remove_dir_all(e.path());
            }
        }
    }
    pub fn new(beside: &Path) -> Result<Private, String> {
        // Whoever was here before is no longer: there is only one at a time.
        for e in fs::read_dir(beside).into_iter().flatten().flatten() {
            if e.file_name().to_str().is_some_and(|n| n.starts_with(PRIVATE)) && e.file_type().is_ok_and(|t| t.is_dir()) {
                let _ = fs::remove_dir_all(e.path());
            }
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let d = beside.join(format!("{PRIVATE}{}-{now}", std::process::id()));
        let mut b = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
        // Not one that somebody else had made.
        b.create(&d).map_err(|e| why(&e))?;
        Ok(Private(d))
    }
}
impl Drop for Private {
    fn drop(&mut self) {
        if self.0.as_os_str().is_empty() {
            return;
        }
        // An AppImage that was started here is unmounted a moment after it ends.
        for _ in 0..40 {
            match fs::remove_dir_all(&self.0) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => std::thread::sleep(Duration::from_millis(50)),
                _ => break,
            }
        }
    }
}

/// Between two steps that change something: where the tests end the program all at once.
#[cfg(not(all(test, target_os = "linux")))]
pub(super) fn step() {}
#[cfg(all(test, target_os = "linux"))]
pub(super) use tests::step;

pub(super) fn write(f: &Path, b: &[u8], runs: bool) -> Result<(), String> {
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, if runs { 0o755 } else { 0o644 });
    o.open(f).and_then(|mut f| f.write_all(b).and_then(|()| f.sync_all())).map_err(|e| why(&e))
}
pub(super) fn same(f: &Path, b: &[u8]) -> bool {
    fs::read(f).is_ok_and(|x| x == b)
}
/// The same file under another name, or a copy where that cannot be.
fn keep(f: &Path, to: &Path) -> Result<(), String> {
    fs::hard_link(f, to).or_else(|_| fs::copy(f, to).map(|_| ())).map_err(|e| why(&e))
}
/// The one there was, with its name and `.previous`.
pub fn previous(f: &Path) -> PathBuf {
    let mut n = f.file_name().unwrap_or_default().to_os_string();
    n.push(".previous");
    f.with_file_name(n)
}

/// The version that a program says that it is, if it starts here: it may need a newer system than this one.
/// An AppImage unpacks or mounts itself in `TMPDIR`, in a folder whose name anybody can know, and believes
/// what it finds there: it is given one where nobody else can write, and which no program that is open uses.
pub(super) fn version_of(program: &Path, folder: &Private) -> Option<Version> {
    let temp = folder.0.join("temp");
    let _ = fs::create_dir(&temp);
    // Without FUSE, an AppImage has to be asked to unpack itself.
    says(program, &[], &temp).or_else(|| if program.extension().is_some_and(|e| e == "AppImage") || program.ends_with("new") { says(program, &["--appimage-extract-and-run"], &temp) } else { None })
}
/// How long a program has to say its version, and `install.sh` to end.
const TO_SAY: Duration = Duration::from_secs(30);
const TO_PUT: Duration = Duration::from_secs(60);
fn says(program: &Path, args: &[&str], temp: &Path) -> Option<Version> {
    says_in(program, args, temp, TO_SAY)
}
fn says_in(program: &Path, args: &[&str], temp: &Path, most: Duration) -> Option<Version> {
    let start = Instant::now();
    let mut order = Command::new(program);
    order.args(args).arg("--version").env("TMPDIR", temp).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    alone(&mut order);
    let mut c = spawn(&mut order).ok()?;
    let out = c.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    // It may leave another program with the same pipe open, which would never end.
    std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::BufRead::read_line(&mut std::io::BufReader::new(std::io::Read::take(out, 200)), &mut s);
        let _ = tx.send(s);
    });
    if !ended(&mut c, most.saturating_sub(start.elapsed())) {
        return None;
    }
    let s = rx.recv_timeout(most.saturating_sub(start.elapsed())).ok()?;
    Version::own(s.trim().strip_prefix("RustyOffice ")?)
}
/// Starts a program that may have just been written: another one that was starting then still has it open.
pub(super) fn spawn(order: &mut Command) -> std::io::Result<Child> {
    for _ in 0..50 {
        match order.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => std::thread::sleep(Duration::from_millis(20)),
            r => return r,
        }
    }
    order.spawn()
}
/// So that it can be stopped with all that it started.
pub(super) fn alone(c: &mut Command) {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(c, 0);
    #[cfg(not(unix))]
    let _ = c;
}
/// Waits for a program that is `alone`, and stops it if it takes longer. Whether it ended well.
pub(super) fn ended(c: &mut Child, most: Duration) -> bool {
    let start = Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) if start.elapsed() < most => std::thread::sleep(Duration::from_millis(20)),
            // Nobody knows any more whose that number is.
            Err(_) => return false,
            Ok(None) => {
                // SAFETY: its group, whose number is still its own because nobody has waited for it.
                #[cfg(unix)]
                unsafe {
                    libc::kill(-(c.id() as i32), libc::SIGKILL)
                };
                let _ = c.kill();
                let _ = c.wait();
                return false;
            }
        }
    }
}
const NOT_NEWER: &str = "No es más nueva que la que está instalada";
pub(super) const DAMAGED: &str = "La descarga está dañada o cambiada";
pub(super) const DOES_NOT_START: &str = "La versión nueva no arranca en este sistema";

/// Changes two files or folders over, at once. Whether it could.
pub(super) fn swap(a: &Path, b: &Path) -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).ok();
        let (Some(a), Some(b)) = (c(a), c(b)) else { return false };
        // SAFETY: names that end in zero.
        #[cfg(target_os = "linux")]
        let r = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_EXCHANGE) };
        // SAFETY: the same.
        #[cfg(target_os = "macos")]
        let r = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) };
        r == 0
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (a, b);
        false
    }
}
fn image(folder: &Private, f: &Path, b: &[u8], v: &Version) -> Result<PathBuf, String> {
    let f = fs::canonicalize(f).map_err(|e| why(&e))?;
    let (new, old) = (folder.0.join("new"), folder.0.join("old"));
    write(&new, b, true)?;
    step();
    if !same(&new, b) {
        return Err(DAMAGED.into());
    }
    if version_of(&new, folder).as_ref() != Some(v) {
        return Err(DOES_NOT_START.into());
    }
    keep(&f, &old)?;
    step();
    fs::rename(&old, previous(&f)).map_err(|e| why(&e))?;
    step();
    fs::rename(&new, &f).map_err(|e| why(&e))?;
    step();
    settle(&f);
    Ok(f)
}
/// What was renamed is there although the power goes.
pub(super) fn settle(f: &Path) {
    if let Some(d) = f.parent() {
        let _ = File::open(d).and_then(|d| d.sync_all());
    }
}

fn archive(folder: &Private, prefix: &Path, b: &[u8], name: &str, v: &Version, only: &File) -> Result<Step, String> {
    const DAMAGED: &str = "La descarga está dañada o cambiada";
    let tar = super::unpack::inflate(b).ok_or(DAMAGED)?;
    let files = super::unpack::files(&tar, name.trim_end_matches(".tar.gz")).ok_or(DAMAGED)?;
    let top = folder.0.join("new");
    for f in &files {
        let to = top.join(f.path);
        fs::create_dir_all(to.parent().ok_or(DAMAGED)?).map_err(|e| why(&e))?;
        write(&to, f.content, f.runs)?;
        step();
    }
    let program = files.iter().find(|f| f.path == "bin/rustyoffice").ok_or(DAMAGED)?.content;
    if version_of(&top.join("bin/rustyoffice"), folder).as_ref() != Some(v) {
        return Err(DOES_NOT_START.into());
    }
    let own = prefix.join("bin/rustyoffice");
    let (old, back, put) = (folder.0.join("old"), folder.0.join("back"), folder.0.join("put"));
    write(&put, program, true)?;
    step();
    keep(&own, &old)?;
    step();
    keep(&own, &back)?;
    step();
    fs::rename(&old, previous(&own)).map_err(|e| why(&e))?;
    step();
    // What is going to be run is what was checked.
    if !files.iter().all(|f| same(&top.join(f.path), f.content)) {
        return Err(DAMAGED.into());
    }
    // The program first, which is already whole in the disk: if the power goes there is one or the other.
    fs::rename(&put, &own).map_err(|e| why(&e))?;
    settle(&own);
    step();
    // And its icons and menu entries, with what people run. What says that this is being done goes with it:
    // it is not free until it ends, although this program ends before.
    let mut c = Command::new("/bin/sh");
    c.arg(top.join("install.sh")).arg("--prefix").arg(prefix).stdout(Stdio::null()).stderr(Stdio::null());
    c.stdin(only.try_clone().map_or_else(|_| Stdio::null(), Stdio::from));
    alone(&mut c);
    let good = c.spawn().is_ok_and(|mut c| ended(&mut c, TO_PUT)) && same(&own, program);
    step();
    if !good {
        // The menu entries may be those of the new one, which open the same program.
        let _ = fs::remove_file(prefix.join("bin/rustyoffice.new"));
        if fs::rename(&back, &own).is_err() {
            return Ok(Step::Broken(previous(&own)));
        }
        settle(&own);
        return Err("No se han podido poner los archivos de la versión nueva".into());
    }
    settle(&own);
    Ok(Step::Done(own))
}

#[cfg(all(test, target_os = "linux"))]
#[path = "install_tests.rs"]
mod tests;
