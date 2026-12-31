//! The files a show takes out of its document to be played. Each show has a folder of its own inside the
//! private one, that goes when the show ends, however it ends: the lock it holds says that it is alive, and
//! the folders of the ones that fell are removed by a later show. A file handed to a program of the system
//! is a copy beside those folders: nobody says when that program has finished with it, so it is kept for some hours.
use super::media_file::{folder, private_dir, safe_extension, write_new, REFUSED};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

const SHOW: &str = "show-";
const LOCK: &str = "lock";
/// How long a file is kept for the program it was handed to: longer than any film.
const HANDED: Duration = Duration::from_secs(6 * 3600);
/// A folder that nobody holds may be one that is being made.
const NEW: Duration = Duration::from_secs(60);
/// On Windows a file cannot be removed until the player that had it open has ended: how often it is
/// tried again, and how many times.
const AGAIN: Duration = Duration::from_millis(100);
const TIMES: usize = 50;
/// How long the program waits for that when it ends.
const AT_EXIT: Duration = Duration::from_millis(500);

/// Folders that are still being removed.
static LEAVING: AtomicUsize = AtomicUsize::new(0);

/// The files of a show, which go with it.
#[derive(Default)]
pub(in crate::ui) struct Clips {
    /// Made with the first file, with the lock that says that it is in use.
    own: Option<(PathBuf, File)>,
    /// Instead of the private folder of the user.
    #[cfg(test)]
    pub base: Option<PathBuf>,
}
impl Clips {
    fn base(&self) -> Result<PathBuf, String> {
        #[cfg(test)]
        if let Some(b) = &self.base {
            return Ok(b.clone());
        }
        base().ok_or_else(|| "no hay dónde dejar el vídeo o sonido".into())
    }
    /// Writes a clip for a player and gives its path, or refuses it.
    pub fn write(&mut self, part: &str, bytes: &[u8]) -> Result<String, String> {
        let ext = safe_extension(part, bytes).ok_or(REFUSED)?;
        // Something may have cleaned the folder in the middle of a long show.
        self.own.take_if(|o| !is_folder(&o.0));
        let base = self.base()?;
        let dir = match &self.own {
            Some(o) => &o.0,
            None => &self.own.insert(new_folder(&base)?).0,
        };
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut h);
        let f = dir.join(format!("{:016x}.{ext}", h.finish()));
        // The same clip already written is used again; anything else there goes, a link included.
        if !is_file(&f, bytes.len() as u64) {
            let _ = std::fs::remove_file(&f);
            write_new(&f, bytes)?;
        }
        Ok(f.to_string_lossy().into_owned())
    }
    /// A copy of one of its files for a program of the system, that outlives the show.
    pub fn hand_over(&self, file: &str) -> Result<String, String> {
        let from = Path::new(file);
        let (Some(name), base) = (from.file_name(), self.base()?) else { return Err(REFUSED.into()) };
        let len = std::fs::symlink_metadata(from).map_err(|e| e.to_string())?.len();
        let to = base.join(name);
        // Handed now, whenever it was written. The two names are of the same file.
        let now = |f: &Path| {
            let _ = File::options().write(true).open(f).and_then(|f| f.set_modified(std::time::SystemTime::now()));
        };
        // Another show may be handing the same one: nobody sees it half written, and nothing is removed first.
        if !is_file(&to, len) && std::fs::hard_link(from, &to).is_err() && !is_file(&to, len) {
            // There are no links here, or something else has its name, which this replaces: of a link, the link.
            let own = base.join(format!("{}-{}.tmp", std::process::id(), number()));
            let copied = std::fs::read(from).map_err(ooxml::why_not_read).and_then(|b| write_new(&own, &b));
            let there = copied.and_then(|_| std::fs::rename(&own, &to).map_err(|e| e.to_string()));
            if let Err(e) = there {
                let _ = std::fs::remove_file(&own);
                // On Windows, one that is playing cannot be replaced, nor has to be.
                if !is_file(&to, len) {
                    return Err(e);
                }
            }
        }
        now(&to);
        Ok(to.to_string_lossy().into_owned())
    }
}
impl Drop for Clips {
    fn drop(&mut self) {
        let Some((dir, lock)) = self.own.take() else { return };
        let Err(lock) = remove(&dir, lock) else { return };
        // Its players are ending. Without stopping the window; if it cannot be, a later show does it.
        LEAVING.fetch_add(1, Ordering::SeqCst);
        let again = move || {
            let mut lock = Some(lock);
            for _ in 0..TIMES {
                std::thread::sleep(AGAIN);
                lock = lock.and_then(|l| remove(&dir, l).err());
                if lock.is_none() {
                    break;
                }
            }
            LEAVING.fetch_sub(1, Ordering::SeqCst);
        };
        if std::thread::Builder::new().name("clips".into()).spawn(again).is_err() {
            LEAVING.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn base() -> Option<PathBuf> {
    folder("rustyoffice-media")
}
fn number() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
/// A folder itself, and not a link to one.
fn is_folder(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())
}
fn is_file(p: &Path, len: u64) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.len() == len)
}
/// A folder for a show, with its lock held.
fn new_folder(base: &Path) -> Result<(PathBuf, File), String> {
    private_dir(base)?;
    // Of another process that had this number, there may be one.
    for _ in 0..1000 {
        let dir = base.join(format!("{SHOW}{}-{}", std::process::id(), number()));
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                let lock = File::options().write(true).create_new(true).open(dir.join(LOCK)).map_err(|e| e.to_string())?;
                // Where there are no locks the show goes on without one.
                let _ = lock.try_lock();
                return Ok((dir, lock));
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no hay dónde dejar el vídeo o sonido".into())
}
/// Removes the folder of a show, whose lock is held. It is given back if something could not go.
fn remove(dir: &Path, lock: File) -> Result<(), File> {
    let mut left = false;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.file_name() != LOCK) {
        // Of a link, the link. A folder is not ours, and it stays.
        left |= std::fs::remove_file(e.path()).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound);
    }
    if left {
        return Err(lock);
    }
    drop(lock);
    let _ = std::fs::remove_file(dir.join(LOCK));
    let _ = std::fs::remove_dir(dir);
    Ok(())
}
/// Removes what shows that fell left behind, and the files handed to other programs long ago.
/// In a thread: there may be a lot of it.
#[cfg_attr(test, allow(dead_code))]
pub(in crate::ui) fn clean_old() {
    let _ = std::thread::Builder::new().name("clips".into()).spawn(|| base().map(|b| clean(&b)));
}
fn clean(base: &Path) {
    // Only in our folder: if there is none, or it is a link or of somebody else, nothing is touched.
    if !is_folder(base) || private_dir(base).is_err() {
        return;
    }
    for e in std::fs::read_dir(base).into_iter().flatten().flatten().take(10_000) {
        let (p, Ok(m)) = (e.path(), e.metadata()) else { continue };
        // One dated in the future, by a clock that was wrong, is no newer than the others.
        let older = |d: Duration| m.modified().is_ok_and(|t| t.elapsed().unwrap_or_else(|e| e.duration()) > d);
        if m.is_symlink() || m.is_file() && older(HANDED) {
            let _ = std::fs::remove_file(p);
        } else if m.is_dir() && older(NEW) && e.file_name().to_string_lossy().starts_with(SHOW) {
            let lock = p.join(LOCK);
            if is_file(&lock, 0) {
                // If somebody has it, that show goes on.
                if let Some(l) = File::options().write(true).open(&lock).ok().filter(|l| l.try_lock().is_ok()) {
                    let _ = remove(&p, l);
                }
            } else if let Ok(l) = File::options().write(true).create_new(true).open(&lock) {
                let _ = remove(&p, l);
            }
        }
    }
}
/// Before the program ends: a moment for what is still being removed.
pub(crate) fn wait_for_the_last() {
    let begun = std::time::Instant::now();
    while LEAVING.load(Ordering::SeqCst) > 0 && begun.elapsed() < AT_EXIT {
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[cfg(test)]
#[path = "clip_files_tests.rs"]
mod tests;
