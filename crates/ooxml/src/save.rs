//! Puts a file in its place whole, or leaves the one there was.
use crate::{why_not_written, Error};
use std::fs::{File, Metadata};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The longest name most disks take, in bytes.
const LONGEST: usize = 255;

/// `name` followed by `end`, cut so that a disk takes it.
pub fn fits(name: &str, end: &str) -> String {
    let mut n = name.len().min(LONGEST.saturating_sub(end.len()));
    while !name.is_char_boundary(n) {
        n -= 1;
    }
    format!("{}{end}", &name[..n])
}

/// The file that is written when `p` is: links are followed, also those whose file is not there yet.
fn real(p: &Path) -> PathBuf {
    let mut p = p.to_path_buf();
    for _ in 0..40 {
        if let Ok(r) = p.canonicalize() {
            return r;
        }
        let Ok(to) = p.read_link() else { break };
        p = p.parent().unwrap_or(Path::new("")).join(to);
    }
    p
}

/// Replaces the file in one go: either the new one is there whole, or the old one stays.
pub fn save_atomic(target: &Path, b: &[u8]) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::Write(why_not_written(&e));
    // A symbolic link is followed, not replaced.
    let target = real(target);
    let previous = std::fs::metadata(&target).ok();
    if previous.as_ref().is_some_and(|m| m.permissions().readonly()) {
        return Err(Error::Write("el archivo es de solo lectura".into()));
    }
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // Program and call number: two threads saving the same file must not share the temporary one.
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let short: String = name.chars().take(50).collect();
    let tmp = target.with_file_name(fits(&format!(".{short}"), &format!(".oficina-{}-{n}", crate::own_number())));
    // Without a name until it is whole, if the disk lets: nothing is left beside the document if the program
    // is killed meanwhile.
    let r = write(&target, &tmp, previous.as_ref(), b, false).or_else(|_| write(&target, &tmp, previous.as_ref(), b, true)).and_then(|()| std::fs::rename(&tmp, &target));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.map_err(io)?;
    tidy_up(&target, &format!(".{short}.oficina-"));
    // The recovery copy goes away next: without power, the new name has to be in the disk by then.
    #[cfg(unix)]
    if let Some(d) = target.parent() {
        let _ = File::open(if d.as_os_str().is_empty() { Path::new(".") } else { d }).and_then(|d| d.sync_all());
    }
    Ok(())
}

/// Removes what a program that was killed while it saved this same document left beside it. Only once for each
/// document, as looking at a folder takes its time, and only what is a day older than what has just been
/// written, by the clock of that disk: nobody takes so long to save.
fn tidy_up(target: &Path, start: &str) {
    const DAY: std::time::Duration = std::time::Duration::from_secs(24 * 3600);
    const MOST: usize = 10_000;
    static SEEN: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(vec![]);
    {
        let mut v = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if v.iter().any(|p| p == target) {
            return;
        }
        v.push(target.to_path_buf());
    }
    let numbers = |s: &str| s.split_once('-').is_some_and(|(a, b)| [a, b].iter().all(|x| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit())));
    let Some(now) = std::fs::metadata(target).and_then(|m| m.modified()).ok() else { return };
    let Ok(all) = std::fs::read_dir(target.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."))) else { return };
    for e in all.take(MOST).flatten() {
        if !e.file_name().to_str().and_then(|n| n.strip_prefix(start)).is_some_and(numbers) {
            continue;
        }
        let old = e.metadata().ok().filter(Metadata::is_file).and_then(|m| now.duration_since(m.modified().ok()?).ok()).is_some_and(|d| d > DAY);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Leaves in `tmp` what `target` is going to be, already in the disk. `named`: with that name from the beginning.
fn write(target: &Path, tmp: &Path, previous: Option<&Metadata>, b: &[u8], named: bool) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true);
    // Nobody else reads it until it has the permissions of the one there was.
    #[cfg(unix)]
    if previous.is_some() {
        std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    }
    let mut f = if named { o.create(true).truncate(true).open(tmp)? } else { nameless(o, target)? };
    f.write_all(b)?;
    if let Some(m) = previous {
        keep(target, m, &f);
    }
    f.sync_all()?;
    if named { Ok(()) } else { name_it(&f, tmp) }
}

#[cfg(target_os = "linux")]
fn nameless(mut o: std::fs::OpenOptions, target: &Path) -> std::io::Result<File> {
    let d = target.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut o, libc::O_TMPFILE).open(d)
}
#[cfg(target_os = "linux")]
fn name_it(f: &File, tmp: &Path) -> std::io::Result<()> {
    use std::os::{fd::AsRawFd, unix::ffi::OsStrExt};
    let from = std::ffi::CString::new(format!("/proc/self/fd/{}", f.as_raw_fd()))?;
    let to = std::ffi::CString::new(tmp.as_os_str().as_bytes())?;
    // SAFETY: both are strings ended in zero that live until it returns.
    match unsafe { libc::linkat(libc::AT_FDCWD, from.as_ptr(), libc::AT_FDCWD, to.as_ptr(), libc::AT_SYMLINK_FOLLOW) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}
#[cfg(not(target_os = "linux"))]
fn nameless(_: std::fs::OpenOptions, _: &Path) -> std::io::Result<File> {
    Err(std::io::ErrorKind::Unsupported.into())
}
#[cfg(not(target_os = "linux"))]
fn name_it(_: &File, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// Gives `f`, which is going to be in the place of `target`, what that one has besides its content: group,
/// permissions, access lists and tags. Some disks do not have them, or do not let.
pub fn keep(target: &Path, was: &Metadata, f: &File) {
    #[cfg(unix)]
    {
        use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
        if f.metadata().is_ok_and(|m| m.gid() != was.gid()) {
            // SAFETY: only the group of a file that is open.
            unsafe { libc::fchown(f.as_raw_fd(), u32::MAX, was.gid()) };
        }
    }
    let _ = f.set_permissions(was.permissions());
    #[cfg(target_os = "linux")]
    attributes(target, f);
    let _ = target;
}
/// The marks of a file that somebody has sent or that has been downloaded.
#[cfg(unix)]
pub type Origin = Vec<(&'static std::ffi::CStr, Vec<u8>)>;
/// Those that a file has. They have a limit, for they are a few letters.
#[cfg(unix)]
pub fn origin_of(f: &File) -> Origin {
    use std::os::fd::AsRawFd;
    let one = |name: &'static std::ffi::CStr| {
        let mut b = vec![0u8; 16 << 10];
        // SAFETY: a file that is open, a name that ends in zero, and it writes at most the length it is given.
        #[cfg(target_os = "linux")]
        let n = unsafe { libc::fgetxattr(f.as_raw_fd(), name.as_ptr(), b.as_mut_ptr().cast(), b.len()) };
        // SAFETY: the same.
        #[cfg(target_os = "macos")]
        let n = unsafe { libc::fgetxattr(f.as_raw_fd(), name.as_ptr(), b.as_mut_ptr().cast(), b.len(), 0, 0) };
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let n = {
            let _ = f.as_raw_fd();
            -1isize
        };
        b.truncate(usize::try_from(n).ok()?);
        Some((name, b))
    };
    [c"com.apple.quarantine", c"user.xdg.origin.url", c"user.xdg.referrer.url"].into_iter().filter_map(one).collect()
}
/// Puts them in another file, which has been made of that one. There are disks without them.
#[cfg(unix)]
pub fn mark_origin(f: &File, o: &Origin) {
    use std::os::fd::AsRawFd;
    for (name, b) in o {
        // SAFETY: a file that is open, a name that ends in zero, and it reads the length that `b` has.
        #[cfg(target_os = "linux")]
        unsafe { libc::fsetxattr(f.as_raw_fd(), name.as_ptr(), b.as_ptr().cast(), b.len(), 0) };
        // SAFETY: the same.
        #[cfg(target_os = "macos")]
        unsafe { libc::fsetxattr(f.as_raw_fd(), name.as_ptr(), b.as_ptr().cast(), b.len(), 0, 0) };
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        let _ = (f.as_raw_fd(), name, b);
    }
}
/// Gives `to`, which is going to be in the place of `from`, the mark of having been downloaded and the other
/// tags and access lists that a Mac keeps. Without the mark, a document that somebody sent would be opened as
/// one of the user. On Linux `keep` already does it.
#[cfg(unix)]
pub fn keep_origin(from: &File, to: &File) {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        extern "C" {
            fn fcopyfile(from: i32, to: i32, state: *mut std::ffi::c_void, flags: u32) -> i32;
        }
        const ACCESS_LISTS: u32 = 1;
        const MOST: usize = 1 << 20;
        let (from, to) = (from.as_raw_fd(), to.as_raw_fd());
        // SAFETY: two files that are open, and no state.
        unsafe { fcopyfile(from, to, std::ptr::null_mut(), ACCESS_LISTS) };
        let mut names = vec![0u8; 64 << 10];
        // SAFETY: it writes at most what it is told that there is room for.
        let n = unsafe { libc::flistxattr(from, names.as_mut_ptr().cast(), names.len(), 0) };
        let mut value = vec![0u8; MOST];
        for name in names[..n.max(0) as usize].split_inclusive(|b| *b == 0).filter(|n| n.ends_with(b"\0")) {
            // SAFETY: the name ends in zero, and it reads and writes within `value`.
            unsafe {
                let n = libc::fgetxattr(from, name.as_ptr().cast(), value.as_mut_ptr().cast(), value.len(), 0, 0);
                if n >= 0 {
                    libc::fsetxattr(to, name.as_ptr().cast(), value.as_ptr().cast(), n as usize, 0, 0);
                }
            }
        }
    }
    let _ = (from, to);
}
#[cfg(target_os = "linux")]
fn attributes(target: &Path, f: &File) {
    use std::os::{fd::AsRawFd, unix::ffi::OsStrExt};
    /// The most that Linux gives.
    const MOST: usize = 64 << 10;
    let Ok(path) = std::ffi::CString::new(target.as_os_str().as_bytes()) else { return };
    // SAFETY: with no room it only says how much there is.
    if unsafe { libc::listxattr(path.as_ptr(), std::ptr::null_mut(), 0) } <= 0 {
        return;
    }
    let mut names = vec![0u8; MOST];
    // SAFETY: it writes at most what it is told that there is room for.
    let n = unsafe { libc::listxattr(path.as_ptr(), names.as_mut_ptr().cast(), names.len()) };
    let mut value = vec![0u8; MOST];
    for name in names[..n.max(0) as usize].split_inclusive(|b| *b == 0) {
        if !name.starts_with(b"user.") && name != b"system.posix_acl_access\0" || !name.ends_with(b"\0") {
            continue;
        }
        // SAFETY: the name ends in zero, and it reads and writes within `value`.
        unsafe {
            let n = libc::getxattr(path.as_ptr(), name.as_ptr().cast(), value.as_mut_ptr().cast(), value.len());
            if n >= 0 {
                libc::fsetxattr(f.as_raw_fd(), name.as_ptr().cast(), value.as_ptr().cast(), n as usize, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
    #[test]
    fn long_names() {
        let d = testdir::TempDir::new("save-long");
        // 252 bytes, in letters of one, two and four.
        for c in ["a", "ñ", "\u{1F600}"] {
            let n = format!("{}.d", c.repeat(250 / c.len()));
            let p = d.join(&n);
            // Some disks count otherwise, and do not take it.
            if std::fs::write(&p, "old").is_err() {
                continue;
            }
            save_atomic(&p, b"new").unwrap();
            assert_eq!(std::fs::read(&p).unwrap(), b"new");
            std::fs::remove_file(&p).unwrap();
            assert!(names(&d).is_empty());
        }
        assert_eq!(fits("ñandú", ".bak"), "ñandú.bak");
        assert!(fits(&"ñ".repeat(200), ".bak").len() <= LONGEST);
    }
    /// A file shared with others of a group is still theirs once saved.
    #[cfg(unix)]
    #[test]
    fn it_stays_with_its_group() {
        use std::os::unix::fs::{chown, MetadataExt, PermissionsExt};
        let d = testdir::TempDir::new("save-group");
        let p = d.join("a.odt");
        std::fs::write(&p, "old").unwrap();
        let own = p.metadata().unwrap().gid();
        let mut all = [0; 64];
        // SAFETY: it writes at most as many as it is told that there is room for.
        let n = unsafe { libc::getgroups(all.len() as i32, all.as_mut_ptr()) }.max(0) as usize;
        // Whoever is in no other group has nothing to try.
        let Some(other) = all[..n].iter().copied().find(|g| *g != own && chown(&p, None, Some(*g)).is_ok()) else { return };
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o664)).unwrap();
        save_atomic(&p, b"new").unwrap();
        let m = p.metadata().unwrap();
        assert_eq!((m.gid(), m.mode() & 0o777, std::fs::read(&p).unwrap()), (other, 0o664, b"new".to_vec()));
    }
    #[test]
    fn what_was_left_is_removed() {
        let d = testdir::TempDir::new("save-left");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3 * 24 * 3600);
        let put = |n: &str, old_one: bool| {
            let f = File::create(d.join(n)).unwrap();
            if old_one {
                f.set_modified(old).unwrap();
            }
        };
        // Ours and of this document; then another that may be being written, and those that are not ours.
        put(".a.docx.oficina-123-0", true);
        put(".a.docx.oficina-14671895444678471894-7", true);
        let stay = [(".a.docx.oficina-124-0", false), (".b.docx.oficina-123-0", true), (".a.docx.oficina-notes", true), (".a.docx.oficina-1-2-3", true), ("a.docx.oficina-1-2", true)];
        stay.iter().for_each(|(n, o)| put(n, *o));
        std::fs::create_dir(d.join(".a.docx.oficina-9-9")).unwrap();
        save_atomic(&d.join("a.docx"), b"new").unwrap();
        let mut left: Vec<&str> = stay.iter().map(|x| x.0).chain(["a.docx", ".a.docx.oficina-9-9"]).collect();
        left.sort();
        assert_eq!(names(&d), left);
    }
    #[cfg(unix)]
    #[test]
    fn a_link_stays_a_link() {
        let d = testdir::TempDir::new("save-link");
        std::fs::create_dir(d.join("in")).unwrap();
        std::os::unix::fs::symlink("in/file", d.join("link")).unwrap();
        // The first time the file is not there yet.
        for b in [b"one", b"two"] {
            save_atomic(&d.join("link"), b).unwrap();
            assert!(d.join("link").symlink_metadata().unwrap().is_symlink());
            assert_eq!(std::fs::read(d.join("in/file")).unwrap(), b);
        }
        // Its folder is not there: it is said, and the link stays.
        std::fs::remove_dir_all(d.join("in")).unwrap();
        assert!(save_atomic(&d.join("link"), b"x").is_err());
        assert!(d.join("link").symlink_metadata().unwrap().is_symlink());
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn what_the_file_had_is_kept() {
        use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt};
        let d = testdir::TempDir::new("save-kept");
        let p = d.join("file");
        std::fs::write(&p, "old").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o640)).unwrap();
        let path = std::ffi::CString::new(p.as_os_str().as_bytes()).unwrap();
        let (name, value) = (c"user.xdg.tags", b"home,bills");
        // SAFETY: the name ends in zero and the value has that length.
        let tags = unsafe { libc::setxattr(path.as_ptr(), name.as_ptr(), value.as_ptr().cast(), value.len(), 0) } == 0;
        save_atomic(&p, b"new").unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o640);
        let mut b = [0u8; 64];
        // SAFETY: it writes at most the length it is given.
        let n = unsafe { libc::getxattr(path.as_ptr(), name.as_ptr(), b.as_mut_ptr().cast(), b.len()) };
        assert!(!tags || b[..n.max(0) as usize] == *value);
        assert_eq!(names(&d), ["file"]);
    }
}
