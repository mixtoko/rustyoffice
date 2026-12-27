//! From the folder down with `openat`: each name is opened from the folder it is in, which is held open, and
//! never through a link. The links are read and walked here, so they cannot leave either.
use super::{Entry, No, MAX_LINKS, MAX_NAMES};
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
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
/// A file that has just been made.
pub struct New {
    pub file: File,
    pub names: Vec<String>,
    dir: OwnedFd,
    name: CString,
}
impl New {
    /// Takes it away: it could not be written whole.
    pub fn undo(self) {
        // SAFETY: a folder that is open and a name that ends in zero.
        unsafe { libc::unlinkat(self.dir.as_raw_fd(), self.name.as_ptr(), 0) };
    }
}

impl Root {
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
            match kind(&s) {
                libc::S_IFLNK => {
                    links += 1;
                    if links > MAX_LINKS {
                        return Err(No::Name);
                    }
                    let to = PathBuf::from(link(e.dir(), &name)?);
                    let to = if to.is_absolute() {
                        let v = super::inside(at, &to).ok_or(No::Outside)?;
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
    pub fn create(&self, at: &Path, names: &[String]) -> Result<New, No> {
        let e = self.walk(at, names, true)?;
        let name = c(e.last.as_deref().ok_or(No::Exists)?)?;
        // It fails if there is anything with that name, also a link.
        let file = open_at(e.dir(), &name, libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC)?.into();
        Ok(New { file, names: e.whole(), dir: e.dir().try_clone()?, name })
    }
    pub fn entries(&self, at: &Path, names: &[String]) -> Result<(Vec<Entry>, Vec<String>), No> {
        let e = self.walk(at, names, false)?;
        if e.last.is_some() {
            return Err(No::Kind);
        }
        // Another one of the same folder: reading it moves it.
        let dir = open_at(e.dir(), c".", FOLDER)?;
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
                let Ok(s) = look_at(e.dir(), name) else { continue };
                if matches!(kind(&s), libc::S_IFREG | libc::S_IFDIR) {
                    let modified = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs((s.st_mtime as i64).max(0) as u64));
                    v.push(Entry { name: n.to_string(), folder: kind(&s) == libc::S_IFDIR, size: s.st_size as u64, modified });
                }
            }
            libc::closedir(d);
        }
        Ok((v, e.names))
    }
}
