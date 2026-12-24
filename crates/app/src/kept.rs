//! What reading an OpenDocument file gave, for when it is needed again: its translation when the
//! first change is made (big files take a second to translate) and its warnings on every save.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

pub type Stamp = (SystemTime, u64);
struct Kept {
    path: PathBuf,
    stamp: Stamp,
    warnings: Vec<String>,
    /// The translation, and whether it is deflated once more.
    ooxml: Option<(Vec<u8>, bool)>,
}
static ALL: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
/// Files remembered: more than the tabs anybody has.
const MOST: usize = 64;
/// A file that is read faster than this is just read again. (In the fuzzer, whose files are small,
/// none is.)
const SLOW: Duration = Duration::from_millis(if cfg!(feature = "typing") { 0 } else { 80 });
/// Bigger translations are not worth the memory.
const LARGE: usize = 256 << 20;

pub fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
fn all() -> std::sync::MutexGuard<'static, Vec<Kept>> {
    ALL.lock().unwrap_or_else(|e| e.into_inner())
}
fn put(path: &Path, stamp: Stamp, warnings: Vec<String>) {
    let mut v = all();
    v.retain(|k| k.path != path);
    if v.len() >= MOST {
        v.remove(0);
    }
    v.push(Kept { path: path.to_path_buf(), stamp, warnings, ooxml: None });
}

/// The file has just been read, being as `before` says when it started; it took `time`.
pub fn read(path: &Path, before: Option<Stamp>, warnings: &[String], ooxml: &Arc<Vec<u8>>, time: Duration) {
    let Some(s) = before.filter(|_| before == stamp(path)) else { return };
    put(path, s, warnings.to_vec());
    if time < SLOW || ooxml.len() > LARGE {
        return;
    }
    // Aside: nobody has to wait for it.
    let (path, b) = (path.to_path_buf(), ooxml.clone());
    let _ = std::thread::Builder::new().name("kept".into()).spawn(move || {
        // What came without compressing, as it would have come with it.
        let packed = odf::sheets::packed_sheets(&b).map(|z| (z, false));
        let Some(z) = packed.or_else(|| Some((deflate(&b)?, true))) else { return };
        drop(b);
        if let Some(k) = all().iter_mut().find(|k| k.path == path && k.stamp == s) {
            k.ooxml = Some(z);
        }
    });
}
fn deflate(b: &[u8]) -> Option<Vec<u8>> {
    use std::io::Write;
    let mut z = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::new(1));
    z.write_all(b).ok()?;
    z.finish().ok()
}
/// The translation of a file that has not changed since it was read. Only once: whoever edits
/// it has it from then on.
pub fn take(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let (z, deflated) = all().iter_mut().find(|k| k.path == path && Some(k.stamp) == stamp(path))?.ooxml.take()?;
    if !deflated {
        return Some(z);
    }
    let mut b = vec![];
    flate2::read::DeflateDecoder::new(&z[..]).read_to_end(&mut b).ok()?;
    Some(b)
}
/// What was lost on reading a file that has not changed since.
pub fn warnings(path: &Path) -> Option<Vec<String>> {
    all().iter().find(|k| k.path == path && Some(k.stamp) == stamp(path)).map(|k| k.warnings.clone())
}
/// Whether this was said when the file was read, even if it is another one now or is gone.
pub fn was_said(path: &Path, warning: &str) -> bool {
    all().iter().any(|k| k.path == path && k.warnings.iter().any(|w| w == warning))
}
/// Only what was said when a file of another format was read.
pub fn said(path: &Path, before: Option<Stamp>, warnings: &[String]) {
    if let Some(s) = before.filter(|_| !warnings.is_empty() && before == stamp(path)) {
        put(path, s, warnings.to_vec());
    }
}
/// The file has been written from here, and was then as `now` says: nothing in it is unknown.
pub fn written(path: &Path, now: Option<Stamp>) {
    match now {
        Some(s) => put(path, s, vec![]),
        None => forget(path),
    }
}
/// What a tab shows and does not edit yet, to be read when it is no longer in its place (an attachment that the
/// mail program deletes, a file renamed meanwhile, a memory stick that is taken out).
struct Held {
    path: PathBuf,
    stamp: Stamp,
    file: std::fs::File,
    /// A copy of ours, and not the file itself, that somebody can write in.
    copy: bool,
}
static HELD: Mutex<Vec<Held>> = Mutex::new(Vec::new());
/// More than this, among all the copies, takes too long and too much disk, or memory where the temporary
/// files are in it.
const MOST_COPIED: u64 = 256 << 20;
fn all_held() -> std::sync::MutexGuard<'static, Vec<Held>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}
/// Where the systems put memory sticks, external disks and what is mounted from the desktop or by hand.
fn can_be_taken_out(path: &Path) -> bool {
    path.canonicalize().is_ok_and(|p| ["/run/media", "/run/user", "/media", "/mnt", "/Volumes"].iter().any(|d| p.starts_with(d)))
}
/// A new file that nobody else sees and that goes away by itself, however the program ends.
fn nameless() -> Option<std::fs::File> {
    use std::hash::{BuildHasher, Hasher};
    let mut o = std::fs::OpenOptions::new();
    o.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_ATTRIBUTE_TEMPORARY and FILE_FLAG_DELETE_ON_CLOSE; nobody else opens it.
        o.share_mode(0).attributes(0x100).custom_flags(0x0400_0000);
    }
    for _ in 0..8 {
        let n = std::collections::hash_map::RandomState::new().build_hasher().finish();
        let p = std::env::temp_dir().join(format!("rustyoffice-{n:016x}.tmp"));
        if let Ok(f) = o.open(&p) {
            if cfg!(unix) {
                std::fs::remove_file(&p).ok()?;
            }
            return Some(f);
        }
    }
    None
}
/// The file is about to be read by a tab, unless it is `closed` by then. It is left open; but on Windows an open
/// file gets in the way of the programs that write it again, and the system does not let go of a disk with
/// one: there, what is open is a copy.
pub fn hold(path: &Path, closed: &AtomicBool) {
    hold_as(path, closed, cfg!(not(unix)) || can_be_taken_out(path));
}
fn hold_as(path: &Path, closed: &AtomicBool, copy: bool) {
    // Opened first: a network that does not answer would stop the other tabs, which need the list.
    let file = || {
        let f = std::fs::File::open(path).ok()?;
        let m = f.metadata().ok().filter(|m| m.is_file())?;
        let was = (m.modified().ok()?, m.len());
        let f = if copy {
            use std::io::Read;
            let copied: u64 = all_held().iter().filter(|k| k.copy && k.path != path).map(|k| k.stamp.1).sum();
            let mut to = (copied.saturating_add(was.1) <= MOST_COPIED).then(nameless).flatten()?;
            // Whole, and not half of one version and half of another.
            let n = std::io::copy(&mut f.take(MOST_COPIED), &mut to).ok()?;
            (n == was.1 && stamp(path) == Some(was)).then_some(to)?
        } else {
            f
        };
        Some(Held { path: path.to_path_buf(), stamp: was, file: f, copy })
    };
    let file = file();
    let mut v = all_held();
    // Whoever closes a tab says so before it lets its file go.
    if closed.load(SeqCst) {
        return;
    }
    v.retain(|k| k.path != path);
    if v.len() < MOST {
        v.extend(file);
    }
}
/// It is being edited, or was closed: it is not needed any more.
pub fn release(path: &Path) {
    all_held().retain(|k| k.path != path);
}
/// What a file that is gone from its place has, if it is still as it was when it was read.
pub fn held(path: &Path, was: Stamp) -> Option<Vec<u8>> {
    use std::io::{Read, Seek};
    let (mut f, copy) = {
        let v = all_held();
        let k = v.iter().find(|k| k.path == path && k.stamp == was)?;
        (k.file.try_clone().ok()?, k.copy)
    };
    let m = f.metadata().ok()?;
    if m.len() != was.1 || !copy && m.modified().ok()? != was.0 {
        return None;
    }
    f.rewind().ok()?;
    let mut b = vec![];
    f.read_to_end(&mut b).ok()?;
    Some(b)
}
/// The tab was closed.
pub fn forget(path: &Path) {
    release(path);
    all().retain(|k| k.path != path);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On Windows, and in what can be taken out, what is kept is a copy: the file itself is let go.
    #[test]
    fn a_copy_is_kept_where_the_file_cannot_be_left_open() {
        let d = testdir::TempDir::new("kept-copy");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.odt");
        let open = AtomicBool::new(false);
        let begin = |b: &[u8]| {
            std::fs::write(&p, b).unwrap();
            hold_as(&p, &open, true);
            stamp(&p).unwrap()
        };
        let was = begin(b"one");
        #[cfg(target_os = "linux")]
        {
            let seen = std::fs::read_dir("/proc/self/fd").unwrap().filter_map(|x| std::fs::read_link(x.ok()?.path()).ok()).any(|x| x == p);
            assert!(!seen, "the file is not left open");
        }
        // Written over in its place, the copy is still what was read.
        std::fs::write(&p, b"another").unwrap();
        assert_eq!(held(&p, was).as_deref(), Some(&b"one"[..]));
        std::fs::remove_file(&p).unwrap();
        // Twice: it is read from its beginning each time.
        for _ in 0..2 {
            assert_eq!(held(&p, was).as_deref(), Some(&b"one"[..]));
        }
        release(&p);
        assert!(held(&p, was).is_none());
    }
    #[test]
    #[cfg(unix)]
    fn a_closed_tab_holds_nothing() {
        let d = testdir::TempDir::new("kept-held");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.odt");
        std::fs::write(&p, b"one").unwrap();
        let was = stamp(&p).unwrap();
        let closed = AtomicBool::new(false);
        hold(&p, &closed);
        assert_eq!(held(&p, was).as_deref(), Some(&b"one"[..]));
        forget(&p);
        assert!(held(&p, was).is_none());
        // Closed while it was being opened.
        closed.store(true, SeqCst);
        hold(&p, &closed);
        assert!(held(&p, was).is_none());
        assert!(!can_be_taken_out(&p));
    }
    #[test]
    fn kept_until_the_file_changes() {
        let d = testdir::TempDir::new("kept");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.ods");
        std::fs::write(&p, b"one").unwrap();
        let b = Arc::new(b"translation ".repeat(1000));
        let lost = vec!["algo".to_string()];
        read(&p, stamp(&p), &lost, &b, SLOW);
        assert_eq!(warnings(&p).as_ref(), Some(&lost));
        let start = std::time::Instant::now();
        let got = loop {
            if let Some(x) = take(&p) {
                break x;
            }
            assert!(start.elapsed().as_secs() < 20);
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(got, *b);
        assert!(take(&p).is_none());
        // Changed by somebody else, written from here, closed.
        std::fs::write(&p, b"another").unwrap();
        assert!(warnings(&p).is_none());
        written(&p, stamp(&p));
        assert_eq!(warnings(&p), Some(vec![]));
        forget(&p);
        assert!(warnings(&p).is_none());
        // Changed while it was being read.
        read(&p, Some((SystemTime::UNIX_EPOCH, 1)), &lost, &b, SLOW);
        assert!(warnings(&p).is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
