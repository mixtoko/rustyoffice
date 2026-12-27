//! Here there is no `openat`. Links and junctions are not followed, and what has been opened is asked where
//! it really is before anything is read from it. To write, the folder is held open in a way that nobody can
//! move or replace it meanwhile.
use super::{Entry, No, MAX_NAMES};
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

#[link(name = "kernel32")]
extern "system" {
    fn GetFinalPathNameByHandleW(file: *mut std::ffi::c_void, path: *mut u16, long: u32, flags: u32) -> u32;
}
/// Needed to open a folder.
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// Others may read and write in it, and not delete or rename it.
const SHARE_READ_WRITE: u32 = 3;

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

pub struct Root(File);
pub struct New {
    pub file: File,
    pub names: Vec<String>,
    path: PathBuf,
    _folder: File,
}
impl New {
    pub fn undo(self) {
        drop(self.file);
        let _ = std::fs::remove_file(&self.path);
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
                Ok(m) if i + 1 < names.len() && !m.is_dir() => return Err(No::Missing),
                m => drop(m?),
            }
        }
        Ok((v.iter().fold(root, |p, n| p.join(n)), v))
    }
    fn holds(&self, f: &File) -> Result<PathBuf, No> {
        let (root, at) = (place(&self.0)?, place(f)?);
        if at.starts_with(&root) { Ok(at) } else { Err(No::Outside) }
    }
    pub fn read(&self, _: &Path, names: &[String]) -> Result<(File, Vec<String>), No> {
        let (p, v) = self.walk(names, false)?;
        if std::fs::symlink_metadata(&p)?.is_dir() {
            return Err(No::Kind);
        }
        let f = File::open(&p)?;
        self.holds(&f)?;
        if f.metadata()?.is_file() { Ok((f, v)) } else { Err(No::Kind) }
    }
    pub fn vacant(&self, _: &Path, names: &[String]) -> Result<(), No> {
        let (p, v) = self.walk(names, true)?;
        if v.is_empty() || std::fs::symlink_metadata(p).is_ok() { Err(No::Exists) } else { Ok(()) }
    }
    pub fn create(&self, _: &Path, names: &[String]) -> Result<New, No> {
        let (p, v) = self.walk(names, true)?;
        let (dir, name) = (p.parent().ok_or(No::Outside)?, v.last().ok_or(No::Exists)?);
        let held = folder(dir, SHARE_READ_WRITE)?;
        let path = self.holds(&held)?.join(name);
        let file = OpenOptions::new().write(true).create_new(true).open(&path)?;
        let new = New { file, names: v, path, _folder: held };
        match self.holds(&new.file) {
            Ok(_) => Ok(new),
            Err(e) => {
                new.undo();
                Err(e)
            }
        }
    }
    pub fn entries(&self, _: &Path, names: &[String]) -> Result<(Vec<Entry>, Vec<String>), No> {
        let (p, v) = self.walk(names, false)?;
        let held = folder(&p, SHARE_READ_WRITE)?;
        let at = self.holds(&held)?;
        if !held.metadata()?.is_dir() {
            return Err(No::Kind);
        }
        let mut o = vec![];
        for e in std::fs::read_dir(at)?.take(MAX_NAMES).flatten() {
            let (Ok(name), Ok(m)) = (e.file_name().into_string(), e.metadata()) else { continue };
            if !m.file_type().is_symlink() {
                o.push(Entry { name, folder: m.is_dir(), size: m.len(), modified: m.modified().ok() });
            }
        }
        Ok((o, v))
    }
}
