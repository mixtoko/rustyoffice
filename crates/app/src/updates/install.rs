//! Puts a version in the place of the one that is running. What is downloaded is kept in memory, checked
//! there against the signed list, and written from there: nobody can change it in between. It goes to a
//! new folder that only this person can read, beside the program, and takes its place in one step. The one
//! there was stays beside it. If anything fails before that step nothing has changed, and after it the old
//! one is put back.
use super::installed::Kind;
use super::signed;
use super::version::Version;
use signatures::crypto::Hash;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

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
    Failed(String),
}

/// The file of a version for whoever has it installed like this; none if it is not put from here.
pub fn file(k: &Kind, v: &Version) -> Option<String> {
    let cpu = std::env::consts::ARCH;
    if !cfg!(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64"))) {
        return None;
    }
    match k {
        Kind::AppImage(_) => Some(format!("RustyOffice-{v}-{cpu}.AppImage")),
        Kind::Archive(_) => Some(format!("rustyoffice-{v}-linux-{cpu}.tar.gz")),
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
}
impl Job<'_> {
    /// The program that has to be opened now, or why there is no new one.
    pub fn run(&self) -> Result<PathBuf, String> {
        let name = file(self.kind, self.version).ok_or("Esta instalación no se actualiza desde aquí")?;
        if self.keys.is_empty() || self.size == 0 || self.size > LARGEST {
            return Err("Esta instalación no se actualiza desde aquí".into());
        }
        // Although it is well signed: never one that is not newer, nor a trial for whoever has a finished one.
        if !super::release::suits(self.own, self.version) {
            return Err(NOT_NEWER.into());
        }
        let _only = only(self.state)?;
        // Another window may have put another one since this one started.
        if !version_of(&program(self.kind)?).is_some_and(|there| super::release::suits(&there, self.version)) {
            return Err(NOT_NEWER.into());
        }
        step();
        // Before downloading anything: whether it can be written there.
        let folder = Private::new(program(self.kind)?.parent().unwrap_or(Path::new("/")))?;
        let small = |n: &str, max| (self.fetch)(n, max, &|_| ());
        let sum = signed::sum(&small(signed::LIST, signed::LONGEST_LIST)?, &small(signed::SIGNATURE, signed::LONGEST_SIGNATURE)?, self.keys, &name)?;
        (self.say)(Step::Getting(0, self.size));
        let b = (self.fetch)(&name, self.size, &|n| (self.say)(Step::Getting(n, self.size)))?;
        if b.len() as u64 != self.size || Hash::Sha256.digest(&b) != sum {
            return Err("La descarga está dañada o cambiada".into());
        }
        if self.cancel.load(Relaxed) {
            return Err(crate::outside::SHUT.into());
        }
        (self.say)(Step::Installing);
        step();
        match self.kind {
            Kind::AppImage(f) => image(&folder, f, &b, self.version),
            Kind::Archive(prefix) => archive(&folder, prefix, &b, &name, self.version),
            _ => Err("Esta instalación no se actualiza desde aquí".into()),
        }
    }
}
/// The file that is changed for another.
fn program(k: &Kind) -> Result<PathBuf, String> {
    let f = match k {
        Kind::AppImage(f) => fs::canonicalize(f).ok(),
        Kind::Archive(p) => Some(p.join("bin/rustyoffice")).filter(|f| f.is_file()),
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
fn why(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => "No hay permiso para escribir donde está instalado".into(),
        _ => ooxml::why_not_written(e),
    }
}

/// A new folder of this person only, which goes away with what is left in it.
struct Private(PathBuf);
impl Private {
    fn new(beside: &Path) -> Result<Private, String> {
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
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Between two steps that change something: where the tests end the program all at once.
#[cfg(not(all(test, target_os = "linux")))]
fn step() {}
#[cfg(all(test, target_os = "linux"))]
use tests::step;

fn write(f: &Path, b: &[u8], runs: bool) -> Result<(), String> {
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, if runs { 0o755 } else { 0o644 });
    o.open(f).and_then(|mut f| f.write_all(b).and_then(|()| f.sync_all())).map_err(|e| why(&e))
}
fn same(f: &Path, b: &[u8]) -> bool {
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
fn version_of(program: &Path) -> Option<Version> {
    // Without FUSE, an AppImage has to be asked to unpack itself.
    says(program, &[]).or_else(|| if program.extension().is_some_and(|e| e == "AppImage") || program.ends_with("new") { says(program, &["--appimage-extract-and-run"]) } else { None })
}
fn says(program: &Path, args: &[&str]) -> Option<Version> {
    use std::process::{Command, Stdio};
    let mut order = Command::new(program);
    order.args(args).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut c = order.spawn();
    for _ in 0..50 {
        // Another program that was starting then still has it open to write.
        if !matches!(&c, Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        c = order.spawn();
    }
    let mut c = c.ok()?;
    if !ended(&mut c, 30) {
        return None;
    }
    let mut s = String::new();
    // It said one line, which fits in the pipe.
    std::io::Read::read_to_string(&mut std::io::Read::take(c.stdout.take()?, 200), &mut s).ok()?;
    Version::own(s.trim().strip_prefix("RustyOffice ")?)
}
/// Waits for a program, and stops it if it takes longer. Whether it ended well.
fn ended(c: &mut std::process::Child, seconds: u64) -> bool {
    let start = std::time::Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(s)) => return s.success(),
            Ok(None) if start.elapsed().as_secs() < seconds => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = c.kill();
                let _ = c.wait();
                return false;
            }
        }
    }
}
const NOT_NEWER: &str = "No es más nueva que la que está instalada";
const DOES_NOT_START: &str = "La versión nueva no arranca en este sistema";

fn image(folder: &Private, f: &Path, b: &[u8], v: &Version) -> Result<PathBuf, String> {
    let f = fs::canonicalize(f).map_err(|e| why(&e))?;
    let (new, old) = (folder.0.join("new"), folder.0.join("old"));
    write(&new, b, true)?;
    step();
    if !same(&new, b) {
        return Err("La descarga está dañada o cambiada".into());
    }
    if version_of(&new).as_ref() != Some(v) {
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
fn settle(f: &Path) {
    if let Some(d) = f.parent() {
        let _ = File::open(d).and_then(|d| d.sync_all());
    }
}

fn archive(folder: &Private, prefix: &Path, b: &[u8], name: &str, v: &Version) -> Result<PathBuf, String> {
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
    if version_of(&top.join("bin/rustyoffice")).as_ref() != Some(v) {
        return Err(DOES_NOT_START.into());
    }
    let own = prefix.join("bin/rustyoffice");
    let (old, back) = (folder.0.join("old"), folder.0.join("back"));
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
    // It puts the program in one step, and its icons and menu entries. It is the one that people run.
    let mut c = std::process::Command::new("/bin/sh");
    c.arg(top.join("install.sh")).arg("--prefix").arg(prefix).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let put = c.spawn().is_ok_and(|mut c| ended(&mut c, 120)) && same(&own, program);
    step();
    if !put {
        let _ = fs::remove_file(prefix.join("bin/rustyoffice.new"));
        fs::rename(&back, &own).map_err(|e| why(&e))?;
        settle(&own);
        return Err("No se han podido poner los archivos de la versión nueva".into());
    }
    settle(&own);
    Ok(own)
}

#[cfg(all(test, target_os = "linux"))]
#[path = "install_tests.rs"]
mod tests;
