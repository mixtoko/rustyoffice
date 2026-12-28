//! From the folder down with `openat`: each name is opened from the folder it is in, which is held open, and
//! never through a link. The links are read and walked here, so they cannot leave either.
use super::{Entry, No, MAX_LINKS, MAX_NAMES};
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const FOLDER: i32 = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;

pub fn plain(p: PathBuf) -> PathBuf {
    p
}
fn fails<T>() -> Result<T, No> {
    Err(std::io::Error::last_os_error().into())
}
fn c(n: &str) -> Result<CString, No> {
    CString::new(n).map_err(|_| No::Name)
}
fn open_at(dir: &OwnedFd, name: &CStr, flags: i32) -> Result<OwnedFd, No> {
    // SAFETY: a folder that is open and a name that ends in zero; what it returns is a new descriptor, ours.
    unsafe {
        match libc::openat(dir.as_raw_fd(), name.as_ptr(), flags, 0o666 as libc::c_uint) {
            -1 => fails(),
            f => Ok(OwnedFd::from_raw_fd(f)),
        }
    }
}
/// What is there, not where it leads if it is a link.
fn look_at(dir: &OwnedFd, name: &CStr) -> Result<libc::stat, No> {
    // SAFETY: as above; the structure is only used if it has been filled in.
    unsafe {
        let mut s: libc::stat = std::mem::zeroed();
        if libc::fstatat(dir.as_raw_fd(), name.as_ptr(), &mut s, libc::AT_SYMLINK_NOFOLLOW) == 0 { Ok(s) } else { fails() }
    }
}
fn kind(s: &libc::stat) -> libc::mode_t {
    s.st_mode & libc::S_IFMT
}
fn link(dir: &OwnedFd, name: &CStr) -> Result<String, No> {
    let mut b = [0u8; 4096];
    // SAFETY: it writes at most the length that it is given.
    let n = unsafe { libc::readlinkat(dir.as_raw_fd(), name.as_ptr(), b.as_mut_ptr().cast(), b.len()) };
    if n < 0 {
        return fails();
    }
    // One that does not fit is cut, and would lead somewhere else.
    if n as usize == b.len() {
        return Err(No::Name);
    }
    std::str::from_utf8(&b[..n as usize]).map(String::from).map_err(|_| No::Name)
}

pub struct Root(OwnedFd);
/// Where a walk ends: a folder that is open and, unless it is the one asked for, a name in it.
struct End<'a> {
    root: &'a OwnedFd,
    open: Vec<OwnedFd>,
    names: Vec<String>,
    last: Option<String>,
}
impl End<'_> {
    fn dir(&self) -> &OwnedFd {
        self.open.last().unwrap_or(self.root)
    }
    /// All the names, with the last one.
    fn whole(&self) -> Vec<String> {
        self.names.iter().chain(&self.last).cloned().collect()
    }
}
/// A name that nobody else has, for what is not whole yet.
fn passing() -> Result<CString, No> {
    c(&format!(".rustyoffice-{}.tmp", crate::platform::new_token()))
}
/// Takes away a name if what it has is still that file, and not something that somebody has put there.
fn take_away(dir: &OwnedFd, name: &CStr, f: &File) {
    if let (Ok(m), Ok(s)) = (f.metadata(), look_at(dir, name)) {
        if (m.dev(), m.ino()) == (s.st_dev as u64, s.st_ino as u64) {
            // SAFETY: a folder that is open and a name that ends in zero.
            unsafe { libc::unlinkat(dir.as_raw_fd(), name.as_ptr(), 0) };
        }
    }
}
/// Gives a file without a name the one it is to have, which nobody has.
#[cfg(target_os = "linux")]
fn name_it(f: &File, dir: &OwnedFd, name: &CStr) -> Result<(), No> {
    let from = c(&format!("/proc/self/fd/{}", f.as_raw_fd()))?;
    // SAFETY: a folder that is open and names that end in zero.
    match unsafe { libc::linkat(libc::AT_FDCWD, from.as_ptr(), dir.as_raw_fd(), name.as_ptr(), libc::AT_SYMLINK_FOLLOW) } {
        0 => Ok(()),
        _ => fails(),
    }
}
/// Changes the name of a file for another that nobody has. Never takes the place of something.
fn put(dir: &OwnedFd, from: &CStr, to: &CStr, f: &File) -> Result<(), No> {
    #[cfg(test)]
    if SIMPLE.get() {
        return Err(No::System("it cannot".into()));
    }
    let d = dir.as_raw_fd();
    // SAFETY: a folder that is open and names that end in zero.
    if unsafe { libc::linkat(d, from.as_ptr(), d, to.as_ptr(), 0) } == 0 {
        take_away(dir, from, f);
        return Ok(());
    }
    if std::io::Error::last_os_error().kind() == std::io::ErrorKind::AlreadyExists {
        return Err(No::Exists);
    }
    // There are disks where a file has only one name.
    // SAFETY: the same.
    #[cfg(target_os = "linux")]
    let r = unsafe { libc::syscall(libc::SYS_renameat2, d, from.as_ptr(), d, to.as_ptr(), libc::RENAME_NOREPLACE) };
    // SAFETY: the same.
    #[cfg(target_os = "macos")]
    let r = unsafe { libc::renameatx_np(d, from.as_ptr(), d, to.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let r = -1;
    if r == 0 { Ok(()) } else { fails() }
}
// A disk like those of the memories and of some networks: it neither swaps names nor gives a file two of them.
#[cfg(test)]
thread_local!(pub static SIMPLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
/// Gives a file the name of another one, which is not there any more. The name is always of one of the two.
fn move_over(dir: &OwnedFd, from: &CStr, to: &CStr) -> Result<(), No> {
    let d = dir.as_raw_fd();
    // SAFETY: a folder that is open and names that end in zero.
    if unsafe { libc::renameat(d, from.as_ptr(), d, to.as_ptr()) } == 0 { Ok(()) } else { fails() }
}
/// Changes two files over, at once.
fn swap(dir: &OwnedFd, a: &CStr, b: &CStr) -> bool {
    #[cfg(test)]
    if SIMPLE.get() {
        return false;
    }
    let d = dir.as_raw_fd();
    // SAFETY: a folder that is open and names that end in zero.
    #[cfg(target_os = "linux")]
    let r = unsafe { libc::syscall(libc::SYS_renameat2, d, a.as_ptr(), d, b.as_ptr(), libc::RENAME_EXCHANGE) };
    // SAFETY: the same.
    #[cfg(target_os = "macos")]
    let r = unsafe { libc::renameatx_np(d, a.as_ptr(), d, b.as_ptr(), libc::RENAME_SWAP) };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let r = {
        let _ = (d, a, b);
        -1
    };
    r == 0
}
fn fill(f: &mut File, b: &[u8]) -> Result<(), No> {
    Ok(f.write_all(b).and_then(|()| f.sync_all())?)
}
/// Leaves a new file where one without a name cannot be made: with another name until it is whole.
fn named(dir: &OwnedFd, name: &CStr, b: &[u8], origin: &Origin) -> Result<(), No> {
    let tmp = passing()?;
    let mut f = File::from(open_at(dir, &tmp, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC)?);
    ooxml::mark_origin(&f, origin);
    let r = fill(&mut f, b).and_then(|()| put(dir, &tmp, name, &f));
    if r.is_err() {
        take_away(dir, &tmp, &f);
    }
    r
}
pub use ooxml::Origin;
pub fn origin(f: &File, _: &Path, _: &[String]) -> Origin {
    ooxml::origin_of(f)
}
/// What the person or the system keep out of sight, besides what begins with a dot.
#[cfg(target_os = "macos")]
fn hidden(s: &libc::stat) -> bool {
    const UF_HIDDEN: u32 = 0x8000;
    // Where the programs keep their things, also if the person has chosen to see it.
    let library = || crate::platform::home_dir().and_then(|h| std::fs::metadata(h.join("Library")).ok());
    s.st_flags & UF_HIDDEN != 0 || kind(s) == libc::S_IFDIR && library().is_some_and(|m| (m.dev(), m.ino()) == (s.st_dev as u64, s.st_ino))
}
#[cfg(not(target_os = "macos"))]
fn hidden(_: &libc::stat) -> bool {
    false
}

/// What there is in a folder, without links.
fn entries_of(at: &OwnedFd) -> Result<Vec<Entry>, No> {
    // Another one of the same folder: reading it moves it.
    let dir = open_at(at, c".", FOLDER)?;
    let mut v = vec![];
    // SAFETY: the stream takes the descriptor and closes it; the entries are read before the next one is
    // asked for, and their name ends in zero.
    unsafe {
        let fd = dir.into_raw_fd();
        let d = libc::fdopendir(fd);
        if d.is_null() {
            libc::close(fd);
            return fails();
        }
        while v.len() < MAX_NAMES {
            let x = libc::readdir(d);
            if x.is_null() {
                break;
            }
            let name = CStr::from_ptr((*x).d_name.as_ptr());
            let Ok(n) = name.to_str() else { continue };
            if n == "." || n == ".." {
                continue;
            }
            // Links are not said: they may lead outside.
            let Ok(s) = look_at(at, name) else { continue };
            if matches!(kind(&s), libc::S_IFREG | libc::S_IFDIR) && !hidden(&s) {
                let modified = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs((s.st_mtime as i64).max(0) as u64));
                v.push(Entry { name: n.to_string(), folder: kind(&s) == libc::S_IFDIR, size: s.st_size as u64, modified });
            }
        }
        libc::closedir(d);
    }
    Ok(v)
}
/// A copy of a file, made here before, that has just that.
fn same_copy(dir: &OwnedFd, of: &str, b: &[u8]) -> Option<String> {
    let good = |n: &str| -> Option<()> {
        let f: File = open_at(dir, &*c(n).ok()?, libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC).ok()?.into();
        let mut had = vec![];
        std::io::Read::take(f, b.len() as u64 + 1).read_to_end(&mut had).ok()?;
        (had == b).then_some(())
    };
    entries_of(dir).ok()?.into_iter().find(|e| !e.folder && e.size == b.len() as u64 && super::is_backup(&e.name, of) && good(&e.name).is_some()).map(|e| e.name)
}

impl Root {
    /// As in the disks that are not of Linux.
    #[cfg(test)]
    pub fn create_named(&self, name: &str, b: &[u8]) -> Result<(), No> {
        named(&self.0, &c(name)?, b, &Origin::default())
    }
    pub fn open(p: &Path) -> std::io::Result<Root> {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().read(true).custom_flags(FOLDER).open(p).map(|f| Root(f.into()))
    }
    /// `new`: the last name does not have to be there. `at` is what the folder is called.
    fn walk(&self, at: &Path, names: &[String], new: bool) -> Result<End<'_>, No> {
        let mut e = End { root: &self.0, open: vec![], names: vec![], last: None };
        let mut left: VecDeque<String> = names.iter().cloned().collect();
        let mut links = 0;
        while let Some(n) = left.pop_front() {
            // Those of the links too.
            if !super::walkable(&n) {
                return Err(No::Name);
            }
            if n == ".." {
                // Above the folder is outside, whatever there is.
                e.open.pop().ok_or(No::Outside)?;
                e.names.pop();
                continue;
            }
            let name = c(&n)?;
            let s = match look_at(e.dir(), &name) {
                Err(No::Missing) if new && left.is_empty() => {
                    e.last = Some(n);
                    return Ok(e);
                }
                s => s?,
            };
            if hidden(&s) {
                return Err(No::Name);
            }
            match kind(&s) {
                // Whatever it leads to, the name is taken.
                libc::S_IFLNK if new && left.is_empty() => return Err(No::Exists),
                libc::S_IFLNK => {
                    links += 1;
                    if links > MAX_LINKS {
                        return Err(No::Name);
                    }
                    let to = PathBuf::from(link(e.dir(), &name)?);
                    let to = if to.is_absolute() {
                        let v = super::inside(at, &to).or_else(|| super::led(at, &to)).ok_or(No::Outside)?;
                        (e.open, e.names) = (vec![], vec![]);
                        v
                    } else {
                        super::names(&to).ok_or(No::Name)?
                    };
                    to.into_iter().rev().for_each(|n| left.push_front(n));
                }
                libc::S_IFDIR => {
                    let d = open_at(e.dir(), &name, FOLDER)?;
                    e.open.push(d);
                    e.names.push(n);
                }
                _ if !left.is_empty() => return Err(No::Missing),
                libc::S_IFREG => e.last = Some(n),
                // Only opening some of them already does something.
                _ => return Err(No::Kind),
            }
        }
        Ok(e)
    }
    /// Opens a file to read it.
    pub fn read(&self, at: &Path, names: &[String]) -> Result<(File, Vec<String>), No> {
        let e = self.walk(at, names, false)?;
        let name = c(e.last.as_deref().ok_or(No::Kind)?)?;
        // It has been looked at, but it could have become a pipe since then, and nobody writes in it.
        let f: File = open_at(e.dir(), &name, libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC)?.into();
        if f.metadata()?.is_file() { Ok((f, e.whole())) } else { Err(No::Kind) }
    }
    pub fn vacant(&self, at: &Path, names: &[String]) -> Result<(), No> {
        let e = self.walk(at, names, true)?;
        match look_at(e.dir(), &*c(e.last.as_deref().ok_or(No::Exists)?)?) {
            Err(No::Missing) => Ok(()),
            Ok(_) => Err(No::Exists),
            Err(e) => Err(e),
        }
    }
    /// Leaves a new file there, whole or not at all.
    pub fn create(&self, at: &Path, names: &[String], b: &[u8], origin: &Origin) -> Result<Vec<String>, No> {
        let e = self.walk(at, names, true)?;
        let (dir, name) = (e.dir(), c(e.last.as_deref().ok_or(No::Exists)?)?);
        // Without a name until it is whole, if the disk lets: nothing is left if the program is killed.
        #[cfg(target_os = "linux")]
        if let Ok(f) = open_at(dir, c".", libc::O_WRONLY | libc::O_TMPFILE | libc::O_CLOEXEC) {
            let mut f = File::from(f);
            ooxml::mark_origin(&f, origin);
            fill(&mut f, b)?;
            match name_it(&f, dir, &name) {
                Ok(()) => return Ok(e.whole()),
                Err(No::Exists) => return Err(No::Exists),
                Err(_) => {}
            }
        }
        named(dir, &name, b, origin)?;
        Ok(e.whole())
    }
    /// Puts `b` in the place of a file, whole or not at all, if what it has is still what `same` says. The one
    /// that was there comes out of its place whole, and is looked at again: if somebody has written in it
    /// meanwhile it goes back. At no moment is the place empty. The copy of what there was is made before. The
    /// names of the file, and the one of the backup.
    pub fn replace(&self, at: &Path, names: &[String], good: fn(&str) -> bool, same: &dyn Fn(&[u8]) -> bool, b: &[u8], backup: bool) -> Result<(Vec<String>, Option<String>), No> {
        let e = self.walk(at, names, false)?;
        let (dir, called) = (e.dir(), e.last.as_deref().ok_or(No::Kind)?);
        if !good(called) {
            return Err(No::Name);
        }
        let name = c(called)?;
        let mut was: File = open_at(dir, &name, libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_CLOEXEC)?.into();
        let before = was.metadata()?;
        if !before.is_file() {
            return Err(No::Kind);
        }
        // SAFETY: a folder that is open and a name that ends in zero. As the user that this runs as.
        if unsafe { libc::faccessat(dir.as_raw_fd(), name.as_ptr(), libc::W_OK, libc::AT_EACCESS) } != 0 {
            return Err(No::Locked);
        }
        let mut old = vec![];
        std::io::Read::take(&mut was, super::LARGEST + 1).read_to_end(&mut old).map_err(|e| No::from(e).at("reading it"))?;
        if !same(&old) {
            return Err(No::Changed);
        }
        // The same file, as it was read. Its links may be more or less.
        let still = |n: &CStr| look_at(dir, n).is_ok_and(|s| (s.st_dev as u64, s.st_ino as u64, s.st_size as u64, s.st_mtime as i64, s.st_mtime_nsec as i64) == (before.dev(), before.ino(), before.len(), before.mtime(), before.mtime_nsec()));
        // A whole file with another name, with all that the one there was has.
        let whole = |tmp: CString, b: &[u8]| -> Result<(CString, File), No> {
            let mut f = File::from(open_at(dir, &tmp, libc::O_RDWR | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC)?);
            // Nobody else while it has no permissions of its own.
            let done = f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600)).map_err(No::from).and_then(|()| fill(&mut f, b));
            if let Err(e) = done {
                take_away(dir, &tmp, &f);
                return Err(e);
            }
            ooxml::keep(Path::new(&format!("/proc/self/fd/{}", was.as_raw_fd())), &before, &f);
            ooxml::keep_origin(&was, &f);
            Ok((tmp, f))
        };
        let (tmp, f) = whole(passing()?, b).map_err(|e| e.at("writing the new version beside it"))?;
        // The copy of what there was: with a name that nobody has, whatever happens.
        let copied = || -> Result<(String, Option<(CString, File)>), No> {
            if let Some(n) = same_copy(dir, called, &old) {
                return Ok((n, None));
            }
            let (from, g) = whole(passing()?, &old)?;
            for i in 0..super::COPIES {
                let n = ooxml::fits(called, &super::backup_end(i));
                let to = c(&n)?;
                match put(dir, &from, &to, &g) {
                    Ok(()) => return Ok((n, Some((to, g)))),
                    Err(No::Exists) => {}
                    // In a disk that does not know how to do it without taking the place of another, it is written there.
                    Err(_) => match whole(to, &old) {
                        Err(No::Exists) => {}
                        r => {
                            take_away(dir, &from, &g);
                            return r.map(|x| (n, Some(x)));
                        }
                    },
                }
            }
            take_away(dir, &from, &g);
            Err(No::System("there are too many of the same moment".into()))
        };
        let mut bak = None;
        let mut ready = || -> Result<(), No> {
            if !still(&name) {
                return Err(No::Changed);
            }
            if backup {
                bak = Some(copied().map_err(|e| e.at("making the copy of what there was"))?);
            }
            if !still(&name) {
                return Err(No::Changed);
            }
            if swap(dir, &tmp, &name) {
                if still(&tmp) {
                    return Ok(());
                }
                // What came out goes back, and the new one comes to where it is taken away.
                if !swap(dir, &tmp, &name) {
                    return Err(No::System(format!("somebody else changed it at the same time, and what they wrote could not go back to its place: it is beside it, called {}", tmp.to_string_lossy())));
                }
                return Err(No::Changed);
            }
            // There are disks that cannot do it. There the new one takes the place at once, and what is written in the
            // old one after the last look is lost: it is an instant.
            move_over(dir, &tmp, &name).map_err(|e| e.at("putting the new version in its place"))
        };
        if let Err(e) = ready() {
            // Only if it is the new one: what is of others is not touched.
            take_away(dir, &tmp, &f);
            // And the copy that has just been made is not needed.
            if let Some((_, Some((n, g)))) = &bak {
                take_away(dir, n, g);
            }
            return Err(e);
        }
        // If they were swapped, that is the name of the one there was.
        take_away(dir, &tmp, &was);
        // SAFETY: a folder that is open. So that the names are also there after a power cut.
        unsafe { libc::fsync(dir.as_raw_fd()) };
        Ok((e.whole(), bak.map(|b| b.0)))
    }
    pub fn entries(&self, at: &Path, names: &[String]) -> Result<(Vec<Entry>, Vec<String>), No> {
        let e = self.walk(at, names, false)?;
        if e.last.is_some() {
            return Err(No::Kind);
        }
        Ok((entries_of(e.dir())?, e.names))
    }
}
