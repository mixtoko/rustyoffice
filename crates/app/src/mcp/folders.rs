//! The only way to the files: the folders that the user gives, and nothing outside of them. Everything that
//! the protocol reads or writes goes through here, and nothing else in the server or in the process that
//! opens the documents is given a path of the user.
//!
//! A path is walked from the folder down, holding each one open and looking at each link before following
//! it (`unix`), or what has been opened is asked where it really is (`windows`). So nobody gains anything by
//! changing a folder for a link between a check and its use.
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

#[cfg(unix)]
#[path = "folders/unix.rs"]
mod sys;
#[cfg(windows)]
#[path = "folders/windows.rs"]
mod sys;

/// The largest document that is opened.
pub const LARGEST: u64 = 256 << 20;
const LONGEST_PATH: usize = 4096;
/// Links followed on the way to a file. On Windows, none.
#[cfg_attr(windows, allow(dead_code))]
const MAX_LINKS: usize = 40;
/// Names looked at in a folder, and folders looked into in one call.
const MAX_NAMES: usize = 20_000;
const MAX_FOLDERS: usize = 2_000;

/// Why something is not reached.
#[derive(Debug, PartialEq)]
pub enum No {
    Outside,
    /// Nothing is there, or something in its way is no folder.
    Missing,
    Exists,
    /// It is there, and it is no file (or no folder, if one was asked for).
    Kind,
    /// Hidden, or with characters that no document has in its name.
    Name,
    Large,
    ReadOnly,
    /// It is not what was read.
    Changed,
    /// The file itself does not let it be changed.
    Locked,
    System(String),
}
impl From<std::io::Error> for No {
    fn from(e: std::io::Error) -> No {
        match e.kind() {
            std::io::ErrorKind::NotFound => No::Missing,
            std::io::ErrorKind::AlreadyExists => No::Exists,
            std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded => No::System("there is no room on the disk".into()),
            std::io::ErrorKind::FileTooLarge => No::System("the disk does not take files that large".into()),
            // Without the path that some have.
            k => No::System(k.to_string()),
        }
    }
}
impl No {
    /// With the step that failed.
    fn at(self, what: &str) -> No {
        match self {
            No::System(e) => No::System(format!("{what} failed: {e}")),
            e => e,
        }
    }
}

pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
}
struct Root {
    /// As it was given, and as it is.
    given: PathBuf,
    real: PathBuf,
    dir: sys::Root,
}
/// Nothing can be written if it is not said when they are given.
#[derive(Default)]
pub struct Folders {
    all: Vec<Root>,
    writes: bool,
}

/// A document, read.
pub struct Document {
    pub bytes: Vec<u8>,
    /// Its own name, which is not that of a link that leads to it.
    pub name: String,
    /// Where it is.
    pub path: String,
    pub modified: Option<SystemTime>,
    /// What says that it came from outside, for what is made of it.
    pub origin: Origin,
}
pub use sys::Origin;
/// The end of the name of a copy of what there was, with the time: `.20261228-013012.bak`. `n` is for when there is
/// already one of that second.
fn backup_end(n: usize) -> String {
    let when: String = ooxml::when::local_now().chars().filter(|c| c.is_ascii_digit()).take(14).collect();
    let (day, time) = when.split_at(when.len().min(8));
    format!(".{day}-{time}{}.bak", if n == 0 { String::new() } else { format!("-{n}") })
}
/// Whether that is the name of a copy that was made here of the file `of`.
fn is_backup(name: &str, of: &str) -> bool {
    let Some(rest) = name.strip_suffix(".bak") else { return false };
    let Some((_, when)) = rest.rsplit_once('.') else { return false };
    let v: Vec<&str> = when.split('-').collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    matches!(v.len(), 2 | 3) && v[0].len() == 8 && v[1].len() == 6 && v.iter().all(|s| digits(s)) && ooxml::fits(of, &format!(".{when}.bak")) == name
}
/// Copies made in the same second.
const COPIES: usize = 50;
/// What a folder has.
pub struct Listed {
    pub files: Vec<(String, Entry)>,
    pub folders: Vec<String>,
    /// There is more that is not here.
    pub cut: bool,
}

/// The names of a path, one by one. `..` is one of them: it is not solved until it is walked.
fn names(p: &Path) -> Option<Vec<String>> {
    p.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .map(|c| match c {
            Component::Normal(n) => n.to_str().map(String::from),
            Component::ParentDir => Some("..".into()),
            _ => None,
        })
        .collect()
}
/// What is left of `p` inside `base`, only from what they say.
fn inside(base: &Path, p: &Path) -> Option<Vec<String>> {
    let mut c = p.components();
    for b in base.components() {
        let (a, b) = (c.next()?.as_os_str(), b.as_os_str());
        // Where the system does not mind the case, it does not either: what is opened is looked at again.
        if a != b && !(cfg!(any(windows, target_os = "macos")) && a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()) {
            return None;
        }
    }
    names(c.as_path())
}
/// The same when what they say is not enough: something above the folder is a link, as `/var` in a Mac. What is
/// left is only names, and they are walked from the folder that is open: this opens no way out of it.
#[cfg(unix)]
fn led(base: &Path, p: &Path) -> Option<Vec<String>> {
    let mut c = p.components();
    let mut at = PathBuf::new();
    while let Some(n) = c.next() {
        at.push(n);
        // Beyond something that is not there, there is nothing either.
        if at.canonicalize().ok()? == base {
            return names(c.as_path());
        }
    }
    None
}
/// Not on Windows: looking at a path of another computer greets it with the name and the key of the user.
#[cfg(not(unix))]
fn led(_: &Path, _: &Path) -> Option<Vec<String>> {
    None
}
/// Whether a name can be walked. Those that begin with a dot are not documents but settings, keys and
/// histories of programs. There are disks (those of a Mac) that do not mind the marks that are not seen.
fn walkable(n: &str) -> bool {
    let seen = n.trim_start_matches(crate::file_link::is_hidden_mark);
    n == ".." || !(seen.is_empty() || seen.starts_with('.') || n.contains(['/', '\0']) || n.chars().any(char::is_control) || cfg!(windows) && crate::file_link::bad_on_windows(n))
}

impl Folders {
    /// The ones that can be opened, and what is wrong with the others.
    pub fn new(given: &[PathBuf], writes: bool) -> (Folders, Vec<String>) {
        let (mut v, mut wrong) = (vec![], vec![]);
        for g in given {
            let open = || -> std::io::Result<Root> {
                let given = std::path::absolute(g)?;
                let real = sys::plain(given.canonicalize()?);
                Ok(Root { given, dir: sys::Root::open(&real)?, real })
            };
            match open() {
                Ok(r) => v.push(r),
                Err(e) => wrong.push(format!("the folder {} cannot be used: {e}", g.display())),
            }
        }
        (Folders { all: v, writes }, wrong)
    }
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
    pub fn names(&self) -> Vec<String> {
        self.all.iter().map(|r| r.real.display().to_string()).collect()
    }
    /// The folders a path may be in, with its names from there: one, or all of them if it does not say.
    fn places(&self, path: &str) -> Result<Vec<(&Root, Vec<String>)>, No> {
        if path.len() > LONGEST_PATH || path.contains('\0') {
            return Err(No::Name);
        }
        let p = Path::new(path);
        let v: Vec<_> = if p.is_absolute() {
            // The one it goes deepest into.
            let fit = self.all.iter().filter_map(|r| Some((r, inside(&r.real, p).or_else(|| inside(&r.given, p)).or_else(|| led(&r.real, p))?)));
            fit.min_by_key(|x| x.1.len()).into_iter().collect()
        } else {
            // On Windows, `C:x` and `\x` are neither one thing nor the other.
            let n = names(p).ok_or(No::Outside)?;
            self.all.iter().map(|r| (r, n.clone())).collect()
        };
        if v.is_empty() {
            return Err(No::Outside);
        }
        if v.iter().any(|x| !x.1.iter().all(|n| walkable(n))) {
            return Err(No::Name);
        }
        Ok(v)
    }
    /// The place where `f` finds something, if it is only one.
    fn only<T>(&self, path: &str, f: impl Fn(&Root, &[String]) -> Result<T, No>) -> Result<(&Root, T), No> {
        let mut found = None;
        let mut why = No::Missing;
        for (r, n) in self.places(path)? {
            match f(r, &n) {
                Ok(_) if found.is_some() => return Err(No::System("there is one in each of several folders: give the whole path".into())),
                Ok(x) => found = Some((r, x)),
                Err(No::Missing) => {}
                Err(e) => why = e,
            }
        }
        found.ok_or(why)
    }
    pub fn read(&self, path: &str, good: fn(&str) -> bool) -> Result<Document, No> {
        let (r, (f, n)) = self.only(path, |r, n| {
            let (f, n) = r.dir.read(&r.real, n)?;
            // The name of the file itself: a link may be called something else.
            if n.last().is_some_and(|n| good(n)) { Ok((f, n)) } else { Err(No::Name) }
        })?;
        let m = f.metadata()?;
        if m.len() > LARGEST {
            return Err(No::Large);
        }
        let origin = sys::origin(&f, &r.real, &n);
        let mut bytes = Vec::with_capacity(m.len() as usize);
        f.take(LARGEST + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LARGEST {
            return Err(No::Large);
        }
        Ok(Document { bytes, name: n.last().cloned().unwrap_or_default(), path: shown(&r.real, &n), modified: m.modified().ok(), origin })
    }
    /// The only place of a file that is not there yet.
    fn new_one(&self, path: &str, good: fn(&str) -> bool) -> Result<(&Root, Vec<String>), No> {
        if !self.writes {
            return Err(No::ReadOnly);
        }
        let mut v = self.places(path)?;
        if v.len() > 1 {
            return Err(No::System("there are several folders: give the whole path of the new file".into()));
        }
        let (r, n) = v.remove(0);
        if !n.last().is_some_and(|n| good(n)) {
            return Err(No::Name);
        }
        Ok((r, n))
    }
    /// Whether a file could be made there.
    pub fn vacant(&self, path: &str, good: fn(&str) -> bool) -> Result<(), No> {
        let (r, n) = self.new_one(path, good)?;
        r.dir.vacant(&r.real, &n)
    }
    #[cfg(test)]
    fn create(&self, path: &str, good: fn(&str) -> bool, bytes: &[u8]) -> Result<String, No> {
        self.create_from(path, good, bytes, &Origin::default())
    }
    /// Writes a file that was not there, made of one with that origin. What is there is never written over.
    pub fn create_from(&self, path: &str, good: fn(&str) -> bool, bytes: &[u8], origin: &Origin) -> Result<String, No> {
        let (r, n) = self.new_one(path, good)?;
        let n = r.dir.create(&r.real, &n, bytes, origin)?;
        Ok(shown(&r.real, &n))
    }
    /// Puts these bytes in the place of a document that is there, if it is still the one that `same` knows. With
    /// `backup`, what there was stays beside it, in a file of its own with the time and `.bak`, unless there is already
    /// one with the same. No other is touched. Its path, and that of the backup.
    pub fn replace(&self, path: &str, good: fn(&str) -> bool, same: &dyn Fn(&[u8]) -> bool, bytes: &[u8], backup: bool) -> Result<(String, Option<String>), No> {
        if !self.writes {
            return Err(No::ReadOnly);
        }
        // It is let go before anything else: in Windows, one that is open cannot always be replaced.
        let (r, ()) = self.only(path, |r, n| r.dir.read(&r.real, n).map(drop))?;
        let n = self.places(path)?.into_iter().find(|x| std::ptr::eq(x.0, r)).ok_or(No::Missing)?.1;
        let (n, kept) = r.dir.replace(&r.real, &n, good, same, bytes, backup)?;
        let beside = kept.map(|k| shown(&r.real, &[&n[..n.len() - 1], &[k]].concat()));
        Ok((shown(&r.real, &n), beside))
    }
    /// The documents of a folder, or of all of them if none is said. It stops when it is `enough`.
    pub fn list(&self, path: Option<&str>, below: bool, most: usize, good: fn(&str) -> bool, enough: &dyn Fn() -> bool) -> Result<Listed, No> {
        let mut l = Listed { files: vec![], folders: vec![], cut: false };
        let mut left: Vec<(&Root, Vec<String>)> = match path {
            Some(p) => vec![self.only(p, |r, n| r.dir.entries(&r.real, n).map(|x| x.1))?],
            None => self.all.iter().map(|r| (r, vec![])).collect(),
        };
        left.reverse();
        let mut seen = 0;
        while let Some((r, n)) = left.pop() {
            seen += 1;
            if seen > MAX_FOLDERS || enough() {
                l.cut = true;
                break;
            }
            // One of those below that cannot be read is no reason not to say the others.
            let (mut v, n) = match r.dir.entries(&r.real, &n) {
                Ok(x) => x,
                Err(e) if seen == 1 => return Err(e),
                Err(_) => continue,
            };
            l.cut |= v.len() >= MAX_NAMES;
            v.retain(|e| walkable(&e.name));
            v.sort_by(|a, b| a.name.cmp(&b.name));
            let mut inner = vec![];
            for e in v {
                let mut at = n.clone();
                at.push(e.name.clone());
                if !e.folder && !good(&e.name) {
                    continue;
                }
                if l.files.len() + l.folders.len() >= most {
                    l.cut = true;
                    return Ok(l);
                }
                let whole = shown(&r.real, &at);
                if e.folder {
                    if below { inner.push((r, at)) } else { l.folders.push(whole) }
                } else {
                    l.files.push((whole, e));
                }
            }
            left.extend(inner.into_iter().rev());
        }
        Ok(l)
    }
}
fn shown(root: &Path, names: &[String]) -> String {
    names.iter().fold(root.to_path_buf(), |p, n| p.join(n)).display().to_string()
}

#[cfg(test)]
#[path = "folders/tests.rs"]
mod tests;
