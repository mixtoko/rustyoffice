//! Here there is no `openat`. Links and junctions are not followed, and what has been opened is asked where
//! it really is before anything is read from it. To write, the folder is held open in a way that nobody can
//! move or replace it meanwhile.
use super::{Entry, No, MAX_NAMES};
use std::ffi::OsString;
use std::fs::{File, Metadata, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[link(name = "kernel32")]
extern "system" {
    fn GetFinalPathNameByHandleW(file: *mut std::ffi::c_void, path: *mut u16, long: u32, flags: u32) -> u32;
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn GetFileSecurityW(file: *const u16, what: u32, to: *mut std::ffi::c_void, long: u32, needed: *mut u32) -> i32;
    fn SetFileSecurityW(file: *const u16, what: u32, from: *const std::ffi::c_void) -> i32;
}
/// Needed to open a folder.
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// Others may read and write in it, and not delete or rename it.
const SHARE_READ_WRITE: u32 = 3;
/// Others may read it, delete it and rename it, and not write in it.
const SHARE_READ_DELETE: u32 = 5;

/// How long something waits for another program (one that looks for viruses or makes an index, mostly) to let a
/// file go.
const PATIENCE: Duration = Duration::from_secs(2);
const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;
/// Somebody has it open. The system also says that it does not let when that is the reason for which something
/// cannot be replaced.
fn held(e: &std::io::Error, moving: bool) -> bool {
    matches!(e.raw_os_error(), Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)) || moving && e.raw_os_error() == Some(ERROR_ACCESS_DENIED)
}
/// Does it again for a moment while somebody has the file open.
fn patient<T>(until: Instant, moving: bool, mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut wait = Duration::from_millis(10);
    loop {
        match f() {
            Err(e) if held(&e, moving) && Instant::now() < until => std::thread::sleep(wait),
            r => return r,
        }
        wait = (wait * 2).min(Duration::from_millis(160));
    }
}
/// What is said when a step fails.
fn failed(e: std::io::Error, what: &str, moving: bool) -> No {
    match e.raw_os_error() {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => No::System(format!("{what} failed, for another program has it open; close it there or try again")),
        Some(ERROR_ACCESS_DENIED) if moving => No::System(format!("{what} failed: permission denied, or another program has it open")),
        _ => No::from(e).at(what),
    }
}

/// Without the `\\?\` that nobody types.
pub fn plain(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) => s.strip_prefix(r"UNC\").map_or_else(|| s.into(), |s| format!(r"\\{s}").into()),
        None => p,
    }
}
/// Where what is open is.
fn place(f: &File) -> Result<PathBuf, No> {
    let mut b = vec![0u16; 32 * 1024];
    // SAFETY: it writes at most the length it is given; the file is open.
    let n = unsafe { GetFinalPathNameByHandleW(f.as_raw_handle().cast(), b.as_mut_ptr(), b.len() as u32, 0) } as usize;
    if n == 0 || n >= b.len() {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(OsString::from_wide(&b[..n]).into())
}
fn folder(p: &Path, share: u32) -> std::io::Result<File> {
    OpenOptions::new().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).share_mode(share).open(p)
}

/// What `Zone.Identifier` has: a document that somebody sent is opened with care, and without its macros.
pub type Origin = Vec<u8>;
fn zone(p: &Path) -> PathBuf {
    PathBuf::from([p.as_os_str(), std::ffi::OsStr::new(":Zone.Identifier")].into_iter().collect::<OsString>())
}
/// The disks that cannot have it (a memory with exFAT) refuse its name: the document is good without it.
fn mark(p: &Path, o: &Origin) -> std::io::Result<()> {
    const INVALID_PARAMETER: i32 = 87;
    const INVALID_NAME: i32 = 123;
    if o.is_empty() {
        return Ok(());
    }
    std::fs::write(zone(p), o).or_else(|e| if matches!(e.raw_os_error(), Some(INVALID_PARAMETER | INVALID_NAME)) { Ok(()) } else { Err(e) })
}
/// It has a limit, for it is a few lines. There are disks without it.
fn origin_at(p: &Path) -> Origin {
    let mut o = vec![];
    if let Ok(f) = File::open(zone(p)) {
        let _ = f.take(64 << 10).read_to_end(&mut o);
    }
    o
}
pub fn origin(f: &File, _: &Path, _: &[String]) -> Origin {
    place(f).map(|p| origin_at(&p)).unwrap_or_default()
}
pub struct Root(File);
/// Those that the system or somebody has put out of sight. The short name of one (`GIT~1`) does not say it.
fn hidden(m: &Metadata) -> bool {
    const HIDDEN: u32 = 2;
    const SYSTEM: u32 = 4;
    m.file_attributes() & (HIDDEN | SYSTEM) != 0
}
/// Gives a file the access list of another. If the system does not let, it has the one of the folder.
fn same_access(from: &Path, to: &Path) {
    const LIST: u32 = 4;
    let w = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let (from, to) = (w(from), w(to));
    // As numbers, for it has to begin where one could.
    let mut b = vec![0u64; 8 << 10];
    let mut n = 0;
    // SAFETY: both names end in zero, and it writes at most the length that it is given. The second one is only
    // called with what the first one has written.
    unsafe {
        if GetFileSecurityW(from.as_ptr(), LIST, b.as_mut_ptr().cast(), (b.len() * 8) as u32, &mut n) != 0 {
            SetFileSecurityW(to.as_ptr(), LIST, b.as_ptr().cast());
        }
    }
}
/// Changes the name of a file for another that nobody has.
fn put(from: &Path, to: &Path) -> std::io::Result<()> {
    rename(from, to, 0)
}
/// The same, in the place of the one that has it.
fn put_over(from: &Path, to: &Path) -> std::io::Result<()> {
    const REPLACE_EXISTING: u32 = 1;
    rename(from, to, REPLACE_EXISTING)
}
fn rename(from: &Path, to: &Path, how: u32) -> std::io::Result<()> {
    let w = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let (from, to) = (w(from), w(to));
    const WRITE_THROUGH: u32 = 8;
    // SAFETY: both end in zero and live until it returns. Without the flag that replaces, it fails if there is something.
    match unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), WRITE_THROUGH | how) } {
        0 => Err(std::io::Error::last_os_error()),
        _ => Ok(()),
    }
}

impl Root {
    pub fn open(p: &Path) -> std::io::Result<Root> {
        let f = folder(p, 7)?;
        if f.metadata()?.is_dir() { Ok(Root(f)) } else { Err(std::io::ErrorKind::NotADirectory.into()) }
    }
    /// The path of those names, without links on the way, and the names without `..`.
    fn walk(&self, names: &[String], new: bool) -> Result<(PathBuf, Vec<String>), No> {
        let root = place(&self.0)?;
        let mut v: Vec<String> = vec![];
        for (i, n) in names.iter().enumerate() {
            if n == ".." {
                v.pop().ok_or(No::Outside)?;
                continue;
            }
            v.push(n.clone());
            let at = v.iter().fold(root.clone(), |p, n| p.join(n));
            match std::fs::symlink_metadata(&at) {
                Err(e) if new && i + 1 == names.len() && e.kind() == std::io::ErrorKind::NotFound => {}
                // The files of a cloud that are not here yet also have a mark of this kind: they are not links.
                Ok(m) if m.file_type().is_symlink() => return Err(No::Outside),
                Ok(m) if hidden(&m) => return Err(No::Name),
                Ok(m) if i + 1 < names.len() && !m.is_dir() => return Err(No::Missing),
                m => drop(m?),
            }
        }
        Ok((v.iter().fold(root, |p, n| p.join(n)), v))
    }
    /// Where something open is, with its true names: those asked for could be the short ones.
    fn holds(&self, f: &File) -> Result<(PathBuf, Vec<String>), No> {
        let (root, at) = (place(&self.0)?, place(f)?);
        let names = at.strip_prefix(&root).ok().and_then(super::names).ok_or(No::Outside)?;
        if names.iter().any(|n| n == ".." || !super::walkable(n)) {
            return Err(No::Name);
        }
        Ok((at, names))
    }
    pub fn read(&self, _: &Path, names: &[String]) -> Result<(File, Vec<String>), No> {
        let (p, _) = self.walk(names, false)?;
        if std::fs::symlink_metadata(&p)?.is_dir() {
            return Err(No::Kind);
        }
        let f = patient(Instant::now() + PATIENCE, false, || File::open(&p)).map_err(|e| failed(e, "opening it", false))?;
        let (_, names) = self.holds(&f)?;
        let m = f.metadata()?;
        if hidden(&m) {
            return Err(No::Name);
        }
        if m.is_file() { Ok((f, names)) } else { Err(No::Kind) }
    }
    pub fn vacant(&self, _: &Path, names: &[String]) -> Result<(), No> {
        let (p, v) = self.walk(names, true)?;
        if v.is_empty() || std::fs::symlink_metadata(p).is_ok() { Err(No::Exists) } else { Ok(()) }
    }
    /// Leaves a new file there, whole or not at all.
    pub fn create(&self, _: &Path, names: &[String], b: &[u8], origin: &Origin) -> Result<Vec<String>, No> {
        let (p, v) = self.walk(names, true)?;
        let (dir, name) = (p.parent().ok_or(No::Outside)?, v.last().ok_or(No::Exists)?);
        let held = folder(dir, SHARE_READ_WRITE)?;
        let (dir, mut names) = self.holds(&held)?;
        let (tmp, path) = (dir.join(format!(".rustyoffice-{}.tmp", crate::platform::new_token())), dir.join(name));
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        let done = f.write_all(b).and_then(|()| f.sync_all());
        drop(f);
        let done = done.and_then(|()| mark(&tmp, origin));
        if let Err(e) = done.and_then(|()| patient(Instant::now() + PATIENCE, true, || put(&tmp, &path))) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
        names.push(name.clone());
        Ok(names)
    }
    /// Puts `b` in the place of a file, whole or not at all, if what it has is still what `same` says. The names
    /// of the file, and the one of the backup.
    pub fn replace(&self, _: &Path, names: &[String], good: fn(&str) -> bool, same: &dyn Fn(&[u8]) -> bool, b: &[u8], backup: bool) -> Result<(Vec<String>, Option<String>), No> {
        let (p, _) = self.walk(names, false)?;
        let inside = folder(p.parent().ok_or(No::Outside)?, SHARE_READ_WRITE)?;
        let until = Instant::now() + PATIENCE;
        // Nobody else writes in it while it is open here: others may only read it, or give it another name.
        let look = |p: &Path| OpenOptions::new().read(true).share_mode(SHARE_READ_DELETE).open(p);
        let mut was = patient(until, false, || look(&p)).map_err(|e| failed(e, "reading it", false))?;
        let (at, names) = self.holds(&was)?;
        let (dir, _) = self.holds(&inside)?;
        let m = was.metadata()?;
        let name = names.last().ok_or(No::Kind)?.clone();
        if at.parent() != Some(&dir) || hidden(&m) || !good(&name) {
            return Err(No::Name);
        }
        if !m.is_file() {
            return Err(No::Kind);
        }
        if m.permissions().readonly() {
            return Err(No::Locked);
        }
        let mut old = vec![];
        std::io::Read::take(&mut was, super::LARGEST + 1).read_to_end(&mut old).map_err(|e| failed(e, "reading it", false))?;
        if !same(&old) {
            return Err(No::Changed);
        }
        let origin = origin_at(&at);
        let new = || dir.join(format!(".rustyoffice-{}.tmp", crate::platform::new_token()));
        let written = |to: &Path, b: &[u8]| -> std::io::Result<()> {
            let mut f = OpenOptions::new().write(true).create_new(true).open(to)?;
            f.write_all(b).and_then(|()| f.sync_all())?;
            drop(f);
            mark(to, &origin)?;
            same_access(&at, to);
            Ok(())
        };
        let (tmp, copy) = (new(), new());
        // The copy of what there was: with a name that nobody has, whatever happens.
        let copied = || -> std::io::Result<(String, bool)> {
            let is = |n: &String| super::is_backup(n, &name) && std::fs::symlink_metadata(dir.join(n)).is_ok_and(|m| m.is_file() && m.len() == old.len() as u64) && std::fs::read(dir.join(n)).is_ok_and(|x| x == old);
            if let Some(n) = std::fs::read_dir(&dir)?.take(MAX_NAMES).flatten().filter_map(|e| e.file_name().into_string().ok()).find(is) {
                return Ok((n, false));
            }
            written(&copy, &old)?;
            for i in 0..super::COPIES {
                let n = ooxml::fits(&name, &super::backup_end(i));
                match patient(until, true, || put(&copy, &dir.join(&n))) {
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                    r => return r.map(|()| (n, true)),
                }
            }
            Err(std::io::ErrorKind::AlreadyExists.into())
        };
        let mut kept = None;
        let mut done = || -> Result<(), No> {
            written(&tmp, b).map_err(|e| failed(e, "writing the new version beside it", false))?;
            if backup {
                kept = Some(copied().map_err(|e| failed(e, "making the copy of what there was", true))?);
            }
            Ok(())
        };
        // One that is open cannot always be replaced: it is let go at the last moment. If somebody else has it open
        // it is tried again, and it is looked at each time, for they may have been writing in it.
        let over = |was: File| -> Result<(), No> {
            drop(was);
            let what = "putting the new version in its place";
            let mut wait = Duration::from_millis(10);
            loop {
                let e = match put_over(&tmp, &at) {
                    Ok(()) => return Ok(()),
                    Err(e) => e,
                };
                if !held(&e, true) || Instant::now() >= until {
                    return Err(failed(e, what, true));
                }
                std::thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_millis(160));
                let mut f = patient(until, false, || look(&at)).map_err(|e| failed(e, what, true))?;
                if f.metadata()?.permissions().readonly() {
                    return Err(No::Locked);
                }
                let mut now = vec![];
                std::io::Read::take(&mut f, super::LARGEST + 1).read_to_end(&mut now).map_err(|e| failed(e, what, true))?;
                if now != old {
                    return Err(No::Changed);
                }
            }
        };
        if let Err(e) = done().and_then(|()| over(was)) {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_file(&copy);
            // The one that has just been made is not needed.
            if let Some((n, true)) = &kept {
                let _ = std::fs::remove_file(dir.join(n));
            }
            return Err(e);
        }
        Ok((names, kept.map(|k| k.0)))
    }
    pub fn entries(&self, _: &Path, names: &[String]) -> Result<(Vec<Entry>, Vec<String>), No> {
        let (p, _) = self.walk(names, false)?;
        let held = folder(&p, SHARE_READ_WRITE)?;
        let (at, v) = self.holds(&held)?;
        if !held.metadata()?.is_dir() {
            return Err(No::Kind);
        }
        let mut o = vec![];
        for e in std::fs::read_dir(at)?.take(MAX_NAMES).flatten() {
            let (Ok(name), Ok(m)) = (e.file_name().into_string(), e.metadata()) else { continue };
            if !m.file_type().is_symlink() && !hidden(&m) {
                o.push(Entry { name, folder: m.is_dir(), size: m.len(), modified: m.modified().ok() });
            }
        }
        Ok((o, v))
    }
}
