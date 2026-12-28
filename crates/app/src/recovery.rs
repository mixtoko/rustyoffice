//! Recovery copies: what has not been saved is copied every few minutes to
//! `$XDG_STATE_HOME/oficina/recuperacion/` so it is not lost if the application closes badly.
//!
//! Each program writes only its own files: `sesion-KEY`, and per document `KEY-ID.ext` (the copy) and
//! `KEY-ID.info` (where it comes from). The key is drawn for each start, because a process number is not
//! enough: a sandbox counts its processes from one every time, so the next program, or another one that is
//! open, has the same. `sesion-KEY` is locked while its program lives, whatever way it ends. A clean exit
//! leaves nothing behind. What is left by a session that nobody holds closed badly, and is offered on startup.
//!
//! Earlier versions used the process number as the key, without a lock: they are told by their process. Where
//! it cannot be known whether a session is alive its copies are offered, and nothing of it is tidied up. The
//! new keys do not fit in a process number, so an earlier version leaves alone what is of this one.
//!
//! Everything that touches the disk goes through a thread of its own, in order: writing, flushing and
//! renaming do not slow down the interface, and a deletion never overtakes an earlier write.
use ooxml::light_sort::LightSort as _;
use crate::settings::{write_atomic, Settings};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A larger copy is not offered: it is not ours or it is broken.
const MAX_COPY: u64 = 512 << 20;
/// What nobody has touched for this long is not being written.
const OLD: Duration = Duration::from_secs(3600);
const MAX_ENTRIES: usize = 2000;

/// Where a copy comes from.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Info {
    /// Original file; empty if the document had no name.
    pub path: PathBuf,
    pub title: String,
    /// Extension of the copy, which says how to read it.
    pub ext: String,
    /// Seconds since 1970 when the copy was made.
    pub date: u64,
    /// Date and size of the original when it was read, so changes from another program are not overwritten.
    pub stamp: Option<(SystemTime, u64)>,
    /// The copy is encrypted with the password of the document; and whether its OpenDocument
    /// file was encrypted as a whole package.
    pub protected: Option<bool>,
}
impl Info {
    fn text(&self) -> String {
        let mut a = Settings::default();
        let r = crate::platform::path_to_bytes(&self.path).unwrap_or_default();
        let r = &r[..];
        match std::str::from_utf8(r) {
            Ok(s) if !s.chars().any(char::is_control) => a.set("ruta", s),
            _ => a.set("ruta_hex", r.iter().map(|b| format!("{b:02x}")).collect::<String>()),
        }
        a.set("titulo", &self.title);
        a.set("ext", &self.ext);
        a.set("fecha", self.date.to_string());
        if let Some((t, n)) = self.stamp {
            let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
            a.set("sello", format!("{} {} {n}", d.as_secs(), d.subsec_nanos()));
        }
        if let Some(whole) = self.protected {
            a.set("cifrada", if whole { "entera" } else { "si" });
        }
        a.text()
    }
    fn parse(s: &str) -> Option<Info> {
        let a = Settings::parse(s);
        let path = match (a.value("ruta"), a.value("ruta_hex")) {
            (Some(r), _) => PathBuf::from(r),
            (None, Some(h)) if h.len() % 2 == 0 && h.is_ascii() => {
                let b: Option<Vec<u8>> = (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok()).collect();
                b.and_then(|b| crate::platform::path_from_bytes(&b)).unwrap_or_default()
            }
            _ => PathBuf::new(),
        };
        let ext = a.value("ext")?.to_ascii_lowercase();
        if ext.is_empty() || ext.len() > 5 || !ext.chars().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let stamp = a.value("sello").and_then(|s| {
            let mut v = s.split(' ').map(|x| x.parse::<u64>().ok());
            let (s, ns, n) = (v.next()??, v.next()??, v.next()??);
            Some((UNIX_EPOCH + Duration::new(s, ns.min(999_999_999) as u32), n))
        });
        let protected = a.value("cifrada").map(|v| v == "entera");
        Some(Info { protected, path, title: a.value("titulo").unwrap_or(crate::lang::tr("Sin título")).to_string(), ext, date: a.value("fecha").and_then(|f| f.parse().ok()).unwrap_or(0), stamp })
    }
}

/// Copy from another session, which closed badly.
#[derive(Clone, Debug, PartialEq)]
pub struct Orphan {
    pub copy: PathBuf,
    pub info: Info,
    key: u64,
}
impl Orphan {
    fn token(&self) -> PathBuf {
        self.copy.with_extension("info")
    }
}

type Job = Box<dyn FnOnce() + Send>;
/// The file of the session, once it is written: open, if it could be locked.
type Held = Arc<Mutex<Option<Option<std::fs::File>>>>;

/// What is known of another session.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Life {
    Alive,
    Dead,
    /// Nothing holds it, but it may be in another sandbox or computer: it is offered, and only what is old goes.
    Unknown,
}

pub struct Store {
    pub dir: PathBuf,
    /// What its files begin with.
    pub key: u64,
    pid: u32,
    start: u64,
    /// `sesion-KEY`, locked while it is there.
    held: Held,
    /// Documents with a copy, by their tab number.
    alive: HashSet<u64>,
    session: bool,
    worker: Option<Sender<Job>>,
    /// Set on a normal exit: copies still queued are not written any more.
    closed: Arc<AtomicBool>,
    /// The documents whose last copy could not be written, and why.
    failed: Arc<Mutex<Vec<Failure>>>,
}
/// A copy that is not there, or without all there was.
pub struct Failure {
    pub id: u64,
    pub why: String,
    /// It is the disk: it may be there the next time.
    pub again: bool,
}

/// Start time of the process (in ticks since the system booted).
pub fn start_time(pid: u32) -> Option<u64> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name is in parentheses and may contain spaces: count from the last one.
    s[s.rfind(')')? + 1..].split_whitespace().nth(19)?.parse().ok()
}
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Store {
    pub fn new(dir: PathBuf) -> Store {
        let pid = std::process::id();
        Store { key: ooxml::new_number(), ..Self::with_pid(dir, pid, start_time(pid).unwrap_or(0)) }
    }
    /// As an earlier version did it, or with another process, to simulate in tests a session that closed badly.
    pub fn with_pid(dir: PathBuf, pid: u32, start: u64) -> Store {
        Store { dir, key: pid.into(), pid, start, held: Default::default(), alive: HashSet::new(), session: false, worker: None, closed: Default::default(), failed: Default::default() }
    }
    pub fn default_value() -> Option<Store> {
        Some(Self::new(crate::settings::state_dir()?.join("recuperacion")))
    }
    fn send(&mut self, t: Job) {
        if self.worker.is_none() {
            let (tx, rx) = channel::<Job>();
            // If the thread cannot be created, it is done right here.
            let h = std::thread::Builder::new().name("recuperacion".into()).stack_size(16 << 20).spawn(move || rx.into_iter().for_each(|t| t()));
            if h.is_err() {
                return t();
            }
            self.worker = Some(tx);
        }
        if let Some(Err(e)) = self.worker.as_ref().map(|o| o.send(t)) {
            (e.0)();
        }
    }
    /// Nothing is written until it is told so.
    #[cfg(test)]
    pub fn hold(&mut self, until: std::sync::mpsc::Receiver<()>) {
        self.send(Box::new(move || _ = until.recv()));
    }
    /// Waits for the disk to be up to date, at most `max`.
    pub fn wait(&mut self, max: Duration) {
        let (tx, rx) = channel();
        self.send(Box::new(move || {
            let _ = tx.send(());
        }));
        let _ = rx.recv_timeout(max);
    }
    pub fn name(&self, id: u64, ext: &str) -> PathBuf {
        self.dir.join(format!("{}-{id}.{ext}", self.key))
    }
    fn session_file(&self) -> PathBuf {
        self.dir.join(format!("sesion-{}", self.key))
    }
    pub fn has(&self, id: u64) -> bool {
        self.alive.contains(&id)
    }
    /// What writes the file of the session, if it is not there yet. Before anything else of it, so that
    /// nobody finds the rest without it; if it could not be, it is tried again the next time.
    fn begin(&mut self) -> impl FnOnce() + Send + 'static {
        self.session = true;
        let (to, held, locks) = (self.session_file(), self.held.clone(), is_new(self.key));
        let mut text = format!("pid={}\ninicio={}\n", self.pid, self.start);
        move || {
            let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
            if held.is_none() {
                if locks {
                    text += &format!("lugar={}\n", crate::file_lock::place());
                }
                *held = write_session(&to, text, locks).ok();
            }
        }
    }
    /// Copy of a document. It replaces the previous one of the same document.
    #[cfg(test)]
    pub fn save(&mut self, id: u64, info: Info, b: Vec<u8>) {
        self.save_with(id, info, Box::new(|| Ok(Some((b, false)))));
    }
    /// The same, made in the thread that writes: with `true`, without the tracked changes of its
    /// workbook, and that is told. Without a result nothing is written.
    pub fn save_with(&mut self, id: u64, info: Info, make: Box<dyn FnOnce() -> Result<Option<(Vec<u8>, bool)>, String> + Send>) {
        let session = self.begin();
        self.alive.insert(id);
        let (copy, token) = (self.name(id, &info.ext), self.name(id, "info"));
        let text = info.text();
        let (closed, failed) = (self.closed.clone(), self.failed.clone());
        self.send(Box::new(move || {
            if closed.load(Relaxed) {
                return;
            }
            session();
            let fail = |why, again| failed.lock().unwrap_or_else(PoisonError::into_inner).push(Failure { id, why, again });
            let (b, without) = match make() {
                Ok(Some(b)) => b,
                Ok(None) => return,
                Err(e) => return fail(e, false),
            };
            // Closed while that was being done: it is not written any more.
            if closed.load(Relaxed) {
                return;
            }
            // The info file goes afterwards: a copy without an info file is not offered.
            if let Err(e) = write_atomic(&copy, &b).and_then(|()| write_atomic(&token, text.as_bytes())) {
                return fail(ooxml::why_not_written(&e), true);
            }
            if without {
                fail(::spreadsheet::changes::LEFT_OUT.into(), false);
            }
            // Making it took several times its size, which would stay with this thread.
            if b.len() > 256 << 10 {
                drop(b);
                crate::platform::release_memory();
            }
        }));
    }
    /// The documents whose copy could not be written since the last time, and why.
    pub fn failures(&self) -> Vec<Failure> {
        std::mem::take(&mut *self.failed.lock().unwrap_or_else(PoisonError::into_inner))
    }
    /// Removes the copy of a document that was saved or closed without saving.
    pub fn delete(&mut self, id: u64) {
        if !self.alive.remove(&id) {
            return;
        }
        let (token, pre) = (self.name(id, "info"), format!("{}-{id}.", self.key));
        let dir = self.dir.clone();
        let session = self.alive.is_empty().then(|| self.session_file());
        self.session &= session.is_none();
        let held = self.held.clone();
        self.send(Box::new(move || {
            // The info file first: if something is cut off halfway, what is left is no longer offered.
            let _ = std::fs::remove_file(token);
            delete_with_prefix(&dir, &pre);
            if let Some(s) = session {
                remove_session(&s, &held);
            }
        }));
    }
    /// Normal exit: nothing of this session is left. Waits until it is done.
    pub fn finalize(&mut self) {
        if !self.session && self.alive.is_empty() {
            // Deletions may still be queued (the last copy was just removed): they must reach the
            // disk before the process ends, or a stale session file is left behind.
            if self.worker.is_some() {
                self.wait(Duration::from_secs(3));
            }
            return;
        }
        // Done here and not in the worker, which may be stuck behind a slow disk: nothing of this
        // session may be left to be offered back. Queued copies are dropped.
        self.closed.store(true, Relaxed);
        let pre = format!("{}-", self.key);
        let sweep = |a: &Store| {
            for id in &a.alive {
                let _ = std::fs::remove_file(a.name(*id, "info"));
            }
            delete_with_prefix(&a.dir, &pre);
            remove_session(&a.session_file(), &a.held);
        };
        sweep(self);
        // A copy being written right now lands after the sweep: wait for it and sweep again.
        self.wait(Duration::from_secs(3));
        sweep(self);
        self.alive.clear();
        self.session = false;
        self.closed = Default::default();
    }

    /// Copies from sessions that are no longer running. Without copies, only an empty directory is read.
    pub fn orphans(&self) -> Vec<Orphan> {
        let Ok(d) = std::fs::read_dir(&self.dir) else { return vec![] };
        let names: Vec<String> = d.flatten().take(MAX_ENTRIES).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        if names.is_empty() {
            return vec![];
        }
        let mut known: std::collections::HashMap<u64, Life> = Default::default();
        let mut life = |key: u64| *known.entry(key).or_insert_with(|| self.life(key));
        let mut v = vec![];
        for n in &names {
            let Some(base) = n.strip_suffix(".info") else { continue };
            let Some(key) = base.split_once('-').and_then(|(p, id)| id.parse::<u64>().ok().and(p.parse::<u64>().ok())) else { continue };
            if key == self.key || life(key) == Life::Alive {
                continue;
            }
            let token = self.dir.join(n);
            let Some(info) = std::fs::read_to_string(&token).ok().and_then(|s| Info::parse(&s)) else { continue };
            let copy = self.dir.join(format!("{base}.{}", info.ext));
            match std::fs::metadata(&copy) {
                Ok(m) if m.is_file() && m.len() <= MAX_COPY => v.push(Orphan { copy, info, key }),
                _ => {}
            }
        }
        // What a session that was cut off left without anything to offer would stay for ever.
        let of = |n: &str| {
            let n = n.trim_start_matches('.');
            n.strip_prefix("sesion-").map(|x| x.split('.').next().unwrap_or(x)).or_else(|| n.split_once('-').map(|x| x.0)).and_then(|p| p.parse::<u64>().ok())
        };
        let mut left: Vec<u64> = names.iter().filter_map(|n| of(n)).filter(|k| *k != self.key).collect();
        left.light_sort();
        left.dedup();
        for key in left {
            if life(key) != Life::Alive && !names.iter().any(|n| of(n) == Some(key) && (n.ends_with(".info") || !self.is_old(n))) {
                self.clean_session(key);
            }
        }
        v.light_sort_by(|a, b| b.info.date.cmp(&a.info.date).then(a.copy.cmp(&b.copy)));
        v
    }
    /// Nobody is still writing it, not even who cannot be seen from here. By the clock: one that is
    /// ahead of it is not old.
    fn is_old(&self, name: &str) -> bool {
        std::fs::symlink_metadata(self.dir.join(name)).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e > OLD))
    }
    fn life(&self, key: u64) -> Life {
        use std::io::Read;
        use std::fs::TryLockError;
        let mut f = match std::fs::File::open(self.dir.join(format!("sesion-{key}"))) {
            Ok(f) => f,
            // It goes last of all and is there before the rest, but it may not have been possible to write it.
            Err(_) => return Life::Unknown,
        };
        // Shared: two that look at the same time are not in the way of each other.
        let free = match f.try_lock_shared() {
            Ok(()) => true,
            Err(TryLockError::WouldBlock) => return Life::Alive,
            Err(TryLockError::Error(_)) => false,
        };
        let mut s = String::new();
        if f.read_to_string(&mut s).is_err() {
            return Life::Unknown;
        }
        let s = Settings::parse(&s);
        let number = |k: &str| s.value(k).and_then(|v| v.parse::<u64>().ok());
        if is_new(key) && free && number(UNLOCKED).is_none() {
            return Life::Dead;
        }
        // By its process, which means something only where it was counted.
        if s.value("lugar").is_some_and(|p| p != crate::file_lock::place()) {
            return Life::Unknown;
        }
        let Some(pid) = number("pid").or(Some(key)).and_then(|p| u32::try_from(p).ok()) else { return Life::Unknown };
        let alive = match (start_time(pid), number("inicio")) {
            (Some(a), Some(i)) => a == i,
            (None, _) if Path::new("/proc/self").exists() => false,
            // Without /proc: whether the process exists. This one is not that one.
            _ => pid != std::process::id() && crate::platform::process_alive(pid),
        };
        match alive {
            true => Life::Alive,
            // An earlier version does not say where it was.
            false if s.value("lugar").is_none() => Life::Unknown,
            false => Life::Dead,
        }
    }
    /// Takes over the copy from another session: nobody else will offer it. Returns its content.
    /// The copy only changes its name, and what is said of it is in the disk before.
    pub fn adopt(&mut self, h: &Orphan, id: u64) -> Result<Vec<u8>, String> {
        let (mine, token, text) = (self.name(id, &h.info.ext), self.name(id, "info"), h.info.text());
        let (copy, former, dir) = (h.copy.clone(), h.token(), self.dir.clone());
        let session = self.begin();
        let (tx, rx) = channel();
        // After what is in the queue: removing the last copy takes the session away.
        self.send(Box::new(move || {
            let _ = tx.send((|| {
                let _alone = alone(&dir);
                // While it can still be left as it was.
                let b = std::fs::read(&copy)?;
                std::fs::create_dir_all(&dir)?;
                session();
                let written = write_atomic(&token, text.as_bytes());
                // Renaming is atomic: if another window took it first, it fails.
                if let Err(e) = std::fs::rename(&copy, &mine) {
                    let _ = std::fs::remove_file(&token);
                    return Err(e);
                }
                // Without room for another one, the one there was says the same.
                let _ = if written.is_ok() { std::fs::remove_file(&former) } else { std::fs::rename(&former, &token) };
                Ok(b)
            })());
        }));
        // It stays protected until saved, like any other.
        self.alive.insert(id);
        let r = rx.recv().map_err(|e| e.to_string()).and_then(|r| r.map_err(|e| taken(&e)));
        if r.is_err() {
            self.delete(id);
        } else {
            self.clean_session(h.key);
        }
        r
    }
    /// Reads a copy without taking it over (to save it elsewhere).
    pub fn read(h: &Orphan) -> Result<Vec<u8>, String> {
        std::fs::read(&h.copy).map_err(|e| taken(&e))
    }
    pub fn discard(&self, h: &Orphan) {
        let _alone = alone(&self.dir);
        let _ = std::fs::remove_file(h.token());
        let _ = std::fs::remove_file(&h.copy);
        self.clean_session(h.key);
    }
    /// Removes what is left of a session that ended, if it has no more copies to offer. Of one that may be
    /// alive, only what nobody has touched for long.
    fn clean_session(&self, key: u64) {
        let (life, pre) = (self.life(key), format!("{key}-"));
        let names: Vec<String> = std::fs::read_dir(&self.dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| belongs(n, &pre) || belongs(n, &format!("sesion-{key}."))).collect();
        if life == Life::Alive || names.iter().any(|n| n.ends_with(".info")) {
            return;
        }
        // The file of the session goes last, if everything else went.
        let mut left = false;
        for n in names.into_iter().chain([format!("sesion-{key}")]) {
            if !left && life == Life::Dead || self.is_old(&n) {
                let _ = std::fs::remove_file(self.dir.join(n));
            } else {
                left = true;
            }
        }
    }
}

/// While it is kept nobody else takes or discards a copy. Windows renames and deletes what was opened, even if
/// it has another name by then: two that take the same one at once would both have it, and whoever discards it
/// would delete it from under the other. The system removes the file when it is closed, whatever way that is.
/// If it cannot be had soon, it goes on without it.
#[cfg(windows)]
fn alone(dir: &Path) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    let mut o = std::fs::File::options();
    o.write(true).create(true).truncate(false).share_mode(0).custom_flags(DELETE_ON_CLOSE);
    for _ in 0..400 {
        match o.open(dir.join("recuperando")) {
            Ok(f) => return Some(f),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    None
}
/// The others go by the name: whoever comes second does not find it.
#[cfg(not(windows))]
fn alone(_: &Path) {}
/// What another window has recovered is not there any more.
fn taken(e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound { "otra ventana ya la ha recuperado".into() } else { e.to_string() }
}
/// Whether a key is one of those that are drawn, and not a process number.
fn is_new(key: u64) -> bool {
    key > u32::MAX.into()
}
/// Says, in the file of a session, that it could not be locked.
const UNLOCKED: &str = "sin_cerrojo";
/// The file of a session. It is locked before it can be seen, and stays so until what is returned is closed.
fn write_session(to: &Path, text: String, locks: bool) -> std::io::Result<Option<std::fs::File>> {
    use std::io::Write;
    if !locks {
        return write_atomic(to, text.as_bytes()).map(|()| None);
    }
    std::fs::create_dir_all(to.parent().unwrap_or(to))?;
    let tmp = to.with_file_name(format!(".{}.tmp", to.file_name().unwrap_or_default().to_string_lossy()));
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        // Whoever sees it before it has its name does not take it for one left behind.
        let locked = f.try_lock().is_ok();
        if !locked {
            writeln!(f, "{UNLOCKED}=1")?;
        }
        std::fs::rename(&tmp, to)?;
        Ok(locked.then_some(f))
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}
fn remove_session(file: &Path, held: &Held) {
    // Removed while it is still held: nobody takes it for one that was left behind.
    let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = std::fs::remove_file(file);
    *held = None;
}

/// Deletes the files in the folder that start like this (copies and half-written temporaries).
fn delete_with_prefix(dir: &Path, pre: &str) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if belongs(&e.file_name().to_string_lossy(), pre) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
fn belongs(name: &str, pre: &str) -> bool {
    name.starts_with(pre) || name.strip_prefix('.').is_some_and(|r| r.starts_with(pre) && r.ends_with(".tmp"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(n: &str) -> PathBuf {
        let d = testdir::shared_file(&format!("recovery-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    /// PID of a process that has already ended.
    #[cfg(target_os = "linux")]
    fn dead_pid() -> u32 {
        let mut h = std::process::Command::new("true").spawn().unwrap();
        let pid = h.id();
        h.wait().unwrap();
        pid
    }
    fn info(path: &str, ext: &str) -> Info {
        Info { path: path.into(), title: "Carta.docx".into(), ext: ext.into(), date: now(), stamp: Some((UNIX_EPOCH + Duration::new(1_700_000_000, 5), 42)), protected: None }
    }

    /// In a sandbox every start counts its processes again: the number of the one that was killed is
    /// the number of the next one.
    #[test]
    fn the_next_program_has_the_same_number() {
        let d = folder("same-number");
        let pid = std::process::id();
        let mut dead = Store::with_pid(d.clone(), pid, 1);
        dead.save(1, info("/a.docx", "docx"), b"what was written".to_vec());
        dead.wait(Duration::from_secs(9));
        drop(dead);
        let mut next = Store::new(d.clone());
        let v = next.orphans();
        assert_eq!(v.len(), 1, "it is offered");
        // And what is done now is not written over it, nor takes it away.
        next.save(1, info("/b.docx", "docx"), b"another".to_vec());
        next.wait(Duration::from_secs(9));
        assert_eq!(Store::read(&v[0]).unwrap(), b"what was written");
        next.finalize();
        assert_eq!(Store::new(d.clone()).orphans().len(), 1);
        let _ = std::fs::remove_dir_all(d);
    }

    /// The copy there was stays if another one cannot be made.
    #[test]
    fn a_copy_that_fails_leaves_the_one_before() {
        let d = folder("fails");
        let mut a = Store::with_pid(d.clone(), 4_100_019, 1);
        a.save(1, info("/a.docx", "docx"), b"good".to_vec());
        a.save_with(1, info("/a.docx", "docx"), Box::new(|| Err("no".into())));
        a.wait(Duration::from_secs(9));
        assert_eq!(a.failures().len(), 1);
        drop(a);
        let v = Store::new(d).orphans();
        assert_eq!(Store::read(&v[0]).unwrap(), b"good");
    }
    /// Two start at once and are offered the same copy: one has it, and whatever the other does nothing is lost.
    #[test]
    fn only_one_has_it() {
        for discards in [false, true] {
            let d = folder(if discards { "one-discards" } else { "one-has-it" });
            let mut dead = Store::with_pid(d.clone(), 4_100_009, 1);
            dead.save(1, info("/a.docx", "docx"), b"written".to_vec());
            dead.wait(Duration::from_secs(9));
            drop(dead);
            let v: Vec<(Store, Orphan)> = (0..6).map(|_| Store::new(d.clone())).map(|s| { let h = s.orphans().remove(0); (s, h) }).collect();
            let at = Arc::new(std::sync::Barrier::new(v.len()));
            let v: Vec<_> = v.into_iter().map(|(mut s, h)| {
                let at = at.clone();
                std::thread::spawn(move || {
                    at.wait();
                    let r = s.adopt(&h, 1);
                    if r.is_err() && discards {
                        s.discard(&h);
                    }
                    (s, r)
                })
            }).collect();
            let v: Vec<_> = v.into_iter().map(|h| h.join().unwrap()).collect();
            assert_eq!(v.iter().filter(|x| x.1.as_deref() == Ok(b"written")).count(), 1);
            assert!(v.iter().all(|x| x.1.as_ref().err().is_none_or(|e| e == "otra ventana ya la ha recuperado")), "{:?}", v.iter().map(|x| &x.1).collect::<Vec<_>>());
            // While it is open nobody else is offered it, and afterwards it is there again.
            assert!(Store::new(d.clone()).orphans().is_empty());
            drop(v);
            // The threads of the disk end on their own.
            let t = std::time::Instant::now();
            while Store::new(d.clone()).orphans().is_empty() && t.elapsed() < Duration::from_secs(60) {
                std::thread::sleep(Duration::from_millis(5));
            }
            let h = Store::new(d.clone()).orphans();
            assert!(h.len() == 1 && Store::read(&h[0]).unwrap() == b"written" && h[0].info.path == Path::new("/a.docx"), "{h:?}");
            let _ = std::fs::remove_dir_all(d);
        }
    }
    /// Where nothing can be locked, or it is of another computer, a session may be alive: what it has is
    /// offered, and what it is writing is not tidied up.
    #[test]
    fn what_may_be_alive_is_not_tidied_up() {
        let d = folder("may-be-alive");
        std::fs::create_dir_all(&d).unwrap();
        let put = |n: String, b: &str| std::fs::write(d.join(n), b).unwrap();
        let key = ooxml::new_number();
        let other = "lugar=0-1\n";
        for (i, s) in [Some(format!("pid=1\ninicio=5\n{other}{UNLOCKED}=1\n")), None].into_iter().enumerate() {
            let key = key - i as u64;
            if let Some(s) = s {
                put(format!("sesion-{key}"), &s);
            }
            put(format!("{key}-1.docx"), "whole");
            put(format!("{key}-1.info"), &info("", "docx").text());
            // Its information comes next.
            put(format!("{key}-2.docx"), "half");
            let s = Store::new(d.clone());
            let v = s.orphans();
            assert_eq!(v.len(), 1, "{i}");
            s.discard(&v[0]);
            assert!(s.orphans().is_empty());
            assert!(d.join(format!("{key}-2.docx")).exists(), "{i}");
        }
        // One that is locked is alive, and one that is not has ended.
        let mut a = Store::new(d.clone());
        a.save(1, info("", "docx"), b"x".to_vec());
        a.wait(Duration::from_secs(9));
        let b = Store::new(d.clone());
        assert_eq!((b.life(a.key), b.orphans().len()), (Life::Alive, 0));
        // As that one, which cannot be read on Windows while it is locked.
        put("sesion-18000000000000000000".into(), &format!("pid={}\ninicio={}\nlugar={}\n", a.pid, a.start, crate::file_lock::place()));
        assert_eq!(b.life(18_000_000_000_000_000_000), Life::Dead);
        a.finalize();
        let _ = std::fs::remove_dir_all(d);
    }
    /// What an earlier version looks at: names whose number is not that of a process are not its business.
    #[test]
    fn earlier_versions_leave_it_alone() {
        for _ in 0..100 {
            assert!(ooxml::new_number().to_string().parse::<u32>().is_err());
        }
    }

    #[test]
    fn info_round_trip() {
        let i = info("/home/x/Documentos/carta=1.docx", "docx");
        assert_eq!(Info::parse(&i.text()), Some(i.clone()));
        for whole in [false, true] {
            let i = Info { protected: Some(whole), ..i.clone() };
            assert_eq!(Info::parse(&i.text()), Some(i));
        }
        // A name with line breaks or bytes that are not UTF-8.
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let unusual = PathBuf::from(std::ffi::OsString::from_vec(b"/tmp/a\nb\xff.docx".to_vec()));
            let i = Info { path: unusual, ..info("", "xlsx") };
            assert_eq!(Info::parse(&i.text()), Some(i));
        }
        assert_eq!(Info::parse("ext=../../x\n"), None);
        assert_eq!(Info::parse("ruta_hex=zz\next=docx\n").map(|i| i.path), Some(PathBuf::new()));
    }

    #[test]
    fn no_copies_nothing_offered() {
        let d = folder("vacia");
        let a = Store::new(d.clone());
        assert!(a.orphans().is_empty());
        assert!(!d.exists(), "mirar no crea la carpeta");
    }

    #[test]
    fn exit_with_slow_disk() {
        let d = folder("lento");
        let mut a = Store::with_pid(d.clone(), 4_000_000, 1);
        a.save(1, info("", "docx"), b"uno".to_vec());
        a.wait(Duration::from_secs(5));
        // The worker is stuck (a slow disk) with another copy queued behind.
        let (loose, wait) = channel::<()>();
        a.send(Box::new(move || {
            let _ = wait.recv_timeout(Duration::from_secs(10));
        }));
        a.save(2, info("", "xlsx"), b"dos".to_vec());
        let t = std::time::Instant::now();
        a.wait(Duration::from_millis(10));
        let close = std::thread::spawn(move || {
            a.finalize();
            a
        });
        std::thread::sleep(Duration::from_millis(50));
        let _ = loose.send(());
        let mut a = close.join().unwrap();
        assert!(t.elapsed() < Duration::from_secs(5));
        a.wait(Duration::from_secs(5));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "{:?}", std::fs::read_dir(&d).unwrap().collect::<Vec<_>>());
        // It still works afterwards.
        a.save(3, info("", "docx"), b"tres".to_vec());
        a.wait(Duration::from_secs(5));
        assert!(d.join("4000000-3.docx").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn normal_exit_leaves_nothing() {
        let d = folder("normal");
        let mut a = Store::new(d.clone());
        a.save(1, info("/x/a.docx", "docx"), b"uno".to_vec());
        a.save(2, info("", "xlsx"), b"dos".to_vec());
        a.save(1, info("/x/a.docx", "docx"), b"uno bis".to_vec());
        a.wait(Duration::from_secs(5));
        let pid = a.key;
        assert_eq!(std::fs::read(d.join(format!("{pid}-1.docx"))).unwrap(), b"uno bis");
        assert!(d.join(format!("sesion-{pid}")).exists());
        // Our own are not orphans: this session is still alive.
        assert!(Store::new(d.clone()).orphans().is_empty());
        a.delete(1);
        a.wait(Duration::from_secs(5));
        assert!(!d.join(format!("{pid}-1.docx")).exists());
        assert!(d.join(format!("sesion-{pid}")).exists());
        a.finalize();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "{:?}", std::fs::read_dir(&d).unwrap().collect::<Vec<_>>());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// A session cut off while it wrote its first copy left something of its size, that was never
    /// offered nor removed. What is being written, or is from tomorrow by a clock that jumped, stays.
    #[test]
    fn what_cannot_be_offered_does_not_stay() {
        let d = folder("restos");
        std::fs::create_dir_all(&d).unwrap();
        let at = |n: &str, t: SystemTime| std::fs::File::create(d.join(n)).unwrap().set_modified(t).unwrap();
        let (now, day) = (SystemTime::now(), Duration::from_secs(86_400));
        // No system gives numbers this high.
        for (pid, t) in [(4_100_001, now - day), (4_100_002, now), (4_100_003, now + day)] {
            at(&format!("sesion-{pid}"), now - day);
            at(&format!("{pid}-1.docx"), t);
            at(&format!(".{pid}-1.docx.{pid}.tmp"), t);
        }
        at("otra cosa.txt", now - day);
        // With something to offer, all of it waits.
        std::fs::write(d.join("4100004-1.info"), info("/x/a.docx", "docx").text()).unwrap();
        at("4100004-1.docx", now - day);
        at("4100004-2.xlsx", now - day);
        assert_eq!(Store::new(d.clone()).orphans().len(), 1);
        let mut v: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        assert!(!v.iter().any(|n| n.contains("4100001")), "{v:?}");
        assert_eq!(v.len(), 10, "{v:?}");
        std::fs::remove_dir_all(d).unwrap();
    }

    // Needs /proc and `true`.
    #[cfg(target_os = "linux")]
    #[test]
    fn unexpected_exit() {
        let d = folder("cierre");
        // A session cut off without finishing: its process no longer exists.
        let dead = dead_pid();
        let mut former = Store::with_pid(d.clone(), dead, 1);
        former.save(7, info("/x/carta.docx", "docx"), b"contenido".to_vec());
        former.save(8, info("", "xlsx"), b"libro".to_vec());
        former.wait(Duration::from_secs(5));
        drop(former);
        // Half-written leftovers from the interrupted write: they are not offered.
        std::fs::write(d.join(format!("{dead}-9.docx")), b"sin ficha").unwrap();
        std::fs::write(d.join(format!(".{dead}-9.docx.{dead}.tmp")), b"a medias").unwrap();
        // A live session of another window: not offered either.
        let mut alive = Store::with_pid(d.clone(), std::process::id(), start_time(std::process::id()).unwrap());
        (alive.pid, alive.key) = (1, 1); // init always exists...
        alive.start = start_time(1).unwrap_or(0);
        alive.save(1, info("/x/otra.docx", "docx"), b"viva".to_vec());
        alive.wait(Duration::from_secs(5));

        let mut fresh = Store::new(d.clone());
        let h = fresh.orphans();
        assert_eq!(h.len(), 2, "{h:?}");
        let letter_doc = h.iter().find(|h| h.info.ext == "docx").unwrap();
        assert_eq!(letter_doc.info.path, PathBuf::from("/x/carta.docx"));
        assert_eq!(letter_doc.info.stamp, info("", "docx").stamp);
        // Recover: this session takes it over, protected the same way.
        assert_eq!(fresh.adopt(letter_doc, 3).unwrap(), b"contenido");
        assert!(fresh.adopt(letter_doc, 4).is_err(), "solo una vez");
        let workbook = fresh.orphans();
        assert_eq!(workbook.len(), 1);
        fresh.discard(&workbook[0]);
        assert!(fresh.orphans().is_empty());
        fresh.wait(Duration::from_secs(5));
        let pid = fresh.key;
        assert!(d.join(format!("{pid}-3.docx")).exists() && d.join(format!("{pid}-3.info")).exists());
        // Nothing is left of the dead session.
        for e in std::fs::read_dir(&d).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().contains(&dead.to_string())) {
            // An earlier version may have been in another sandbox: what is new waits.
            std::fs::File::options().write(true).open(e.path()).unwrap().set_modified(SystemTime::now() - 2 * OLD).unwrap();
        }
        assert!(fresh.orphans().is_empty());
        let leftovers: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains(&dead.to_string())).collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        fresh.finalize();
        alive.finalize();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn reused_pid() {
        let d = folder("reuso");
        // The PID exists, but it is another process: it started at another time.
        let mut a = Store::with_pid(d.clone(), 1, 12345);
        a.save(1, info("/x/a.docx", "docx"), b"x".to_vec());
        a.wait(Duration::from_secs(5));
        // Without /proc (macOS, Windows) only whether PID 1 exists can be told.
        let other = start_time(1).is_some() || !crate::platform::process_alive(1);
        assert_eq!(Store::new(d.clone()).orphans().len(), if other { 1 } else { 0 });
        std::fs::remove_dir_all(d).unwrap();
    }
}
