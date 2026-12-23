//! What reading an OpenDocument file gave, for when it is needed again: its translation when the
//! first change is made (big files take a second to translate) and its warnings on every save.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

pub type Stamp = (SystemTime, u64);
struct Kept {
    path: PathBuf,
    stamp: Stamp,
    warnings: Vec<String>,
    /// The translation, deflated.
    ooxml: Option<Vec<u8>>,
}
static ALL: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
/// Files remembered: more than the tabs anybody has.
const MOST: usize = 64;
/// A file that is read faster than this is just read again.
const SLOW: Duration = Duration::from_millis(80);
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
        let Some(z) = deflate(&b) else { return };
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
    let z = all().iter_mut().find(|k| k.path == path && Some(k.stamp) == stamp(path))?.ooxml.take()?;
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
/// The file has been written from here: nothing in it is unknown.
pub fn written(path: &Path) {
    match stamp(path) {
        Some(s) => put(path, s, vec![]),
        None => forget(path),
    }
}
/// Files that are seen and not edited yet, open: what they had can be read when they are no longer there
/// (an attachment that the mail program deletes, a file renamed meanwhile). Not on Windows, where an open
/// file gets in the way of the programs that write it again.
static HELD: Mutex<Vec<(PathBuf, Stamp, std::fs::File)>> = Mutex::new(Vec::new());
fn open_files() -> std::sync::MutexGuard<'static, Vec<(PathBuf, Stamp, std::fs::File)>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}
/// The file is about to be read by a tab.
pub fn hold(path: &Path) {
    release(path);
    if !cfg!(unix) {
        return;
    }
    let file = || {
        let f = std::fs::File::open(path).ok()?;
        let m = f.metadata().ok().filter(|m| m.is_file())?;
        Some((path.to_path_buf(), (m.modified().ok()?, m.len()), f))
    };
    let mut v = open_files();
    if v.len() < MOST {
        v.extend(file());
    }
}
/// It is being edited, or was closed: it is not needed any more.
pub fn release(path: &Path) {
    open_files().retain(|k| k.0 != path);
}
/// A copy, with its name and in a folder of its own, of a file that is gone from its place, if it
/// is still as it was when it was read.
pub fn held(path: &Path, was: Stamp) -> Option<(PathBuf, PathBuf)> {
    use std::io::Seek;
    let v = open_files();
    let mut f = &v.iter().find(|k| k.0 == path && k.1 == was)?.2;
    let m = f.metadata().ok()?;
    if (m.modified().ok()?, m.len()) != was {
        return None;
    }
    f.rewind().ok()?;
    let dir = crate::libreoffice::new_dir().ok()?;
    let copy = dir.join(path.file_name()?);
    let done = std::fs::File::create(&copy).and_then(|mut to| std::io::copy(&mut f, &mut to));
    if done.is_ok() {
        return Some((dir, copy));
    }
    let _ = std::fs::remove_dir_all(dir);
    None
}
/// The tab was closed.
pub fn forget(path: &Path) {
    release(path);
    all().retain(|k| k.path != path);
}

#[cfg(test)]
mod tests {
    use super::*;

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
        written(&p);
        assert_eq!(warnings(&p), Some(vec![]));
        forget(&p);
        assert!(warnings(&p).is_none());
        // Changed while it was being read.
        read(&p, Some((SystemTime::UNIX_EPOCH, 1)), &lost, &b, SLOW);
        assert!(warnings(&p).is_none());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
