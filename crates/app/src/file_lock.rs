//! The file that says that a document is open, `.~lock.NAME#` beside it, as LibreOffice does: whose it is, and
//! ours while a document is edited here. Each program sees that of the others, also in a folder of the network.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::Duration;

/// More than any of them takes.
const MOST: u64 = 4096;
/// What ours have in the place of the profile: our folder, the process and when it began.
const OURS: &str = "/rustyoffice/lock/";

/// The program that has a document open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Program {
    /// Another RustyOffice.
    Ours,
    LibreOffice,
    Microsoft,
}
/// Who has a document open.
#[derive(Debug, PartialEq)]
pub struct Holder {
    /// Name and computer.
    pub who: String,
    pub program: Program,
}
impl Holder {
    pub fn message(&self) -> String {
        match self.program {
            Program::Ours => trf!("RustyOffice tiene abierto este archivo ({})", self.who),
            Program::LibreOffice => trf!("LibreOffice tiene abierto este archivo ({})", self.who),
            Program::Microsoft => trf!("Microsoft Office tiene abierto este archivo ({})", self.who),
        }
    }
    /// The same when it is not going to be saved on its own.
    pub fn waiting(&self) -> String {
        match self.program {
            Program::Ours => trf!("RustyOffice tiene abierto este archivo ({}): mientras tanto no se guarda solo", self.who),
            Program::LibreOffice => trf!("LibreOffice tiene abierto este archivo ({}): mientras tanto no se guarda solo", self.who),
            Program::Microsoft => trf!("Microsoft Office tiene abierto este archivo ({}): mientras tanto no se guarda solo", self.who),
        }
    }
}

/// Who else has the document open.
pub fn holder(path: &Path) -> Option<Holder> {
    libre(path).or_else(|| microsoft(path))
}
fn libre(path: &Path) -> Option<Holder> {
    let lock = beside(path)?;
    let v = fields(&content(&lock)?);
    if mine(&v) || matches!(owner(&lock, &v, SHORT), Owner::Nobody(_)) {
        return None;
    }
    let program = if v.get(4).is_some_and(|p| p.contains(OURS)) { Program::Ours } else { Program::LibreOffice };
    said(&v).map(|who| Holder { who, program })
}

// ---------- Microsoft Office's ----------

/// Where the second name of an owner file begins: in Word's, and in those of Excel and PowerPoint.
const SECOND: [usize; 2] = [54, 55];
/// They take 162 and 165 bytes. Anything far from that is something else.
const SIZES: std::ops::RangeInclusive<u64> = 100..=512;
/// Office deletes its own on closing. One this old was left behind by a crash.
const FORGOTTEN: Duration = Duration::from_secs(7 * 24 * 3600);

/// Office leaves `~$NAME` beside the document, with the name of who has it. It is only read.
fn microsoft(path: &Path) -> Option<Holder> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let name = path.file_name()?.to_str()?;
    [word_name(name), format!("~${name}")].into_iter().find_map(|n| {
        let file = path.with_file_name(n);
        let m = std::fs::symlink_metadata(&file).ok().filter(|m| m.is_file() && SIZES.contains(&m.len()))?;
        if m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > FORGOTTEN) {
            return None;
        }
        let mut b = vec![];
        std::fs::File::open(&file).ok()?.take(MOST).read_to_end(&mut b).ok()?;
        said(&[office_user(&b)?]).map(|who| Holder { who, program: Program::Microsoft })
    })
}
/// Word writes over the first letters of the name: two of them from eight on, one if there are seven.
fn word_name(name: &str) -> String {
    let stem = name.rfind('.').map_or(name, |i| &name[..i]);
    let less = stem.chars().count().saturating_sub(6).min(2);
    format!("~${}", name.chars().skip(less).collect::<String>())
}
/// The user: its length and its letters in the code page of the computer, and later both again in UTF-16.
fn office_user(b: &[u8]) -> Option<String> {
    let long = |n: usize| (1..=52).contains(&n);
    let wide = SECOND.into_iter().find_map(|at| {
        let n = u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]) as usize;
        let letters = b.get(at + 2..at + 2 + n * 2).filter(|_| long(n))?;
        Some(String::from_utf16_lossy(&letters.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()))
    });
    wide.or_else(|| {
        let n = *b.first()? as usize;
        b.get(1..1 + n).filter(|_| long(n)).map(|v| v.iter().map(|&c| c as char).collect())
    })
}
/// The place of the file that says it. LibreOffice puts it beside the document itself, not beside a link to it.
pub(crate) fn beside(path: &Path) -> Option<PathBuf> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut name = std::ffi::OsString::from(".~lock.");
    name.push(path.file_name()?);
    name.push("#");
    Some(path.with_file_name(name))
}
fn content(lock: &Path) -> Option<String> {
    // Only a file: opening something else could wait forever.
    std::fs::symlink_metadata(lock).ok().filter(|m| m.is_file())?;
    let mut b = vec![];
    std::fs::File::open(lock).ok()?.take(MOST).read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}
/// The characters that change the direction of the text: they would turn the message around.
fn turns(c: char) -> bool {
    matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
/// `name,login,computer,date,profile;`, with a backslash before the commas of each.
fn fields(s: &str) -> Vec<String> {
    let mut v = vec![String::new()];
    let mut c = s.chars();
    while let Some(x) = c.next() {
        match x {
            ',' => v.push(String::new()),
            ';' => break,
            _ => {
                let x = if x == '\\' { c.next().unwrap_or(' ') } else { x };
                if let Some(f) = v.last_mut() {
                    f.push(x);
                }
            }
        }
    }
    v
}
/// Name and computer, to be shown.
fn said(v: &[String]) -> Option<String> {
    let field = |i: usize| {
        let s: String = v.get(i)?.chars().take(60).map(|x| if x.is_control() || turns(x) { ' ' } else { x }).collect();
        Some(s.trim().to_string()).filter(|s| !s.is_empty())
    };
    match (field(0).or(field(1)), field(2)) {
        (Some(who), Some(at)) => Some(format!("{who}, {at}")),
        (one, other) => one.or(other),
    }
}

// ---------- Ours ----------

fn login() -> String {
    ["USER", "LOGNAME", "USERNAME"].iter().find_map(|v| std::env::var(v).ok()).unwrap_or_default()
}
/// What tells this process from any other that there is or has been in this computer: its number and when it
/// began, the computer (two can have the same name) and where that number means something, as a sandbox has its own.
fn token(pid: u32) -> String {
    format!("{pid}-{}-{}", crate::platform::process_start(pid).unwrap_or(0), place())
}
fn computer() -> u32 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let h = &mut DefaultHasher::new();
    "lock".hash(h);
    std::fs::read("/etc/machine-id").ok().hash(h);
    h.finish() as u32
}
/// The computer, and the space where its process numbers mean something.
pub fn place() -> String {
    // `pid:[4026531836]`
    let space: String = std::fs::read_link("/proc/self/ns/pid").map(|p| p.to_string_lossy().chars().filter(char::is_ascii_digit).collect()).unwrap_or_default();
    format!("{:x}-{space}", computer())
}
fn profile(token: &str) -> String {
    let d = crate::settings::config_dir().map(|d| crate::platform::file_url(&d)).unwrap_or_default();
    format!("{d}{OURS}{token}")
}
fn mine(v: &[String]) -> bool {
    v.get(4).is_some_and(|p| *p == profile(&token(std::process::id())))
}
/// What is known of one of ours that is not of this process.
enum Owner {
    /// Of somebody else, or still there, or it cannot be known.
    Somebody,
    /// Its process is not there any more. The file is held, if it can be, so that nobody else takes it for theirs.
    Nobody(std::fs::File),
}
/// While a document is edited its file is held, so what can be held whole has been left behind, wherever its
/// process was: each start of a sandbox counts its processes again. Shared, as in some folders of the network
/// (and in Windows, where nothing is held) holding it whole does not let others read it. There not even the one
/// that holds it can write in it: it is written before.
fn hold(f: &std::fs::File) {
    // Whoever is looking at it lets go at once. Where it cannot be held it stays as it is.
    if cfg!(unix) {
        let _ = patient(LONG, || f.try_lock_shared());
    }
}
/// Times to try again, 5 ms each: in the thread that writes them, and where the window waits.
const LONG: u32 = 50;
const SHORT: u32 = 4;
/// Tries again for a moment while somebody else has it.
fn patient(times: u32, take: impl Fn() -> Result<(), std::fs::TryLockError>) -> Result<(), std::fs::TryLockError> {
    for _ in 0..times {
        match take() {
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(5)),
            r => return r,
        }
    }
    take()
}
/// `times`: to wait for somebody that is only looking at it. Not for those of another computer or user.
fn owner(lock: &Path, v: &[String], times: u32) -> Owner {
    let (Some(who), Some(at), Some(p)) = (v.get(1), v.get(2), v.get(4)) else { return Owner::Somebody };
    if *who != login() || *at != crate::platform::host_name() || at.is_empty() {
        return Owner::Somebody;
    }
    let Some(t) = p.split_once(OURS).map(|t| t.1.splitn(3, '-').collect::<Vec<_>>()) else { return Owner::Somebody };
    let [pid, start, from] = t[..] else { return Owner::Somebody };
    let (Ok(pid), Ok(start)) = (pid.parse::<u32>(), start.parse::<u64>()) else { return Owner::Somebody };
    if from.split('-').next() != Some(&format!("{:x}", computer())) {
        return Owner::Somebody;
    }
    // Some folders only let hold what can be written.
    let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(lock).or_else(|_| std::fs::File::open(lock)) else { return Owner::Somebody };
    if cfg!(unix) {
        match patient(times, || f.try_lock()) {
            Ok(()) => return Owner::Nobody(f),
            Err(std::fs::TryLockError::WouldBlock) => return Owner::Somebody,
            // Nothing can be held there: by the process, if its number means the same here.
            Err(std::fs::TryLockError::Error(_)) => {}
        }
    }
    let gone = !crate::platform::process_alive(pid) || crate::platform::process_start(pid).is_some_and(|s| s != start);
    if from == place() && gone { Owner::Nobody(f) } else { Owner::Somebody }
}
fn ours() -> String {
    let escaped = |s: &str| s.chars().filter(|c| !c.is_control()).flat_map(|c| matches!(c, ',' | ';' | '\\').then_some('\\').into_iter().chain([c])).collect::<String>();
    let settings = crate::settings::current();
    [settings.own_name().unwrap_or_default(), &login(), &crate::platform::host_name(), &now(), &profile(&token(std::process::id()))].map(|s| escaped(s)).join(",") + ";"
}
/// Local date and time, as LibreOffice writes them.
fn now() -> String {
    let s = crate::recovery::now() as i64;
    let s = s + ooxml::local_utc_offset(s);
    let (y, m, d) = crate::templates::civil(s.div_euclid(86400));
    let t = s.rem_euclid(86400);
    format!("{d:02}.{m:02}.{y} {:02}:{:02}", t / 3600, t / 60 % 60)
}
/// Where nobody else goes, or that is thrown away: temporary files, attachments, copies in case of a crash.
fn apart(real: &Path) -> bool {
    let own = [Some(std::env::temp_dir()), std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from), crate::platform::base_cache(), crate::settings::state_dir()];
    let own = own.into_iter().flatten().filter(|d| d.is_absolute()).map(|d| d.canonicalize().unwrap_or(d));
    ["/tmp", "/var/tmp", "/dev/shm", "/private/tmp", "/private/var/folders"].iter().map(PathBuf::from).chain(own).any(|d| real.starts_with(d))
}
/// One of ours that is there.
struct Put {
    lock: PathBuf,
    text: String,
    /// Open and held while it is there.
    file: std::fs::File,
}
impl Put {
    fn is_there(&self) -> bool {
        still(&self.lock, &self.file, &self.text)
    }
}
fn create(lock: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(lock)
}
/// Deletes the one that says `text`, if it was left behind. What was open is closed when it is over: in some
/// folders of the network, until then nobody can make another one with its name.
fn clear(lock: &Path, text: &str) -> bool {
    matches!(owner(lock, &fields(text), LONG), Owner::Nobody(old) if remove_if(lock, &old, text))
}
/// Puts ours beside a document, unless somebody else has theirs.
fn put(path: &Path) -> Option<Put> {
    put_as(beside(path)?, &ours())
}
fn put_as(lock: PathBuf, text: &str) -> Option<Put> {
    use std::io::Write;
    const TRIES: usize = 6;
    let of = |v: &[String]| v.get(4).cloned();
    let own = of(&fields(text));
    for n in 1..=TRIES {
        let (file, text) = match create(&lock) {
            Ok(mut f) => {
                if f.write_all(text.as_bytes()).is_err() {
                    drop(f);
                    let _ = std::fs::remove_file(&lock);
                    return None;
                }
                (f, text.to_string())
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Somebody may have just taken it away.
                let Some(there) = content(&lock) else { continue };
                if of(&fields(&there)) != own {
                    // What is deleted here is always put again.
                    if n == TRIES || !clear(&lock, &there) {
                        return None;
                    }
                    continue;
                }
                // Of this process, or of one that had its number: from now on, it is this one.
                let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(&lock) else { continue };
                (f, there)
            }
            Err(_) => return None,
        };
        hold(&file);
        // Until it was held, somebody could take it for one left behind.
        let x = Put { lock: lock.clone(), text, file };
        if x.is_there() {
            return Some(x);
        }
    }
    None
}
/// Deletes a file by its name if that is still the one that was opened, with the same text. Another process may
/// have changed it for its own meanwhile.
fn remove_if(lock: &Path, open: &std::fs::File, text: &str) -> bool {
    still(lock, open, text) && std::fs::remove_file(lock).is_ok()
}
fn still(lock: &Path, open: &std::fs::File, text: &str) -> bool {
    same(lock, open) && says(lock, open).is_some_and(|s| s == *text)
}
/// Read by the same way it is held: in some folders of the network, by another one it would not be let.
#[cfg(unix)]
fn says(_: &Path, mut open: &std::fs::File) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let mut b = vec![];
    open.seek(SeekFrom::Start(0)).ok()?;
    open.take(MOST).read_to_end(&mut b).ok()?;
    Some(String::from_utf8_lossy(&b).into_owned())
}
/// Nothing says that what is open is what has the name: it is read again.
#[cfg(not(unix))]
fn says(lock: &Path, _: &std::fs::File) -> Option<String> {
    content(lock)
}
#[cfg(unix)]
fn same(p: &Path, f: &std::fs::File) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!((std::fs::symlink_metadata(p), f.metadata()), (Ok(a), Ok(b)) if (a.dev(), a.ino()) == (b.dev(), b.ino()))
}
/// Without a number of the file at hand, its text has to be enough.
#[cfg(not(unix))]
fn same(_: &Path, _: &std::fs::File) -> bool {
    true
}
/// Takes it away, if it is still what was put.
fn take_away(x: &Put) {
    remove_if(&x.lock, &x.file, &x.text);
}

enum Job {
    Put(PathBuf),
    TakeAway(PathBuf),
    Tell(Sender<()>),
}
/// The documents that are being edited, and the thread that writes for them: a folder of the network that does
/// not answer stops nobody.
struct Edited {
    all: Mutex<(Vec<PathBuf>, Option<Sender<Job>>)>,
    /// Nothing to look at while no document has been edited.
    any: AtomicBool,
}
static EDITED: Edited = Edited::new();

fn work(jobs: std::sync::mpsc::Receiver<Job>) {
    let mut there: Vec<(PathBuf, Put)> = vec![];
    for j in jobs {
        match j {
            Job::Put(p) => {
                if !there.iter().any(|x| x.0 == p) && p.canonicalize().is_ok_and(|r| cfg!(test) || !apart(&r)) {
                    there.extend(put(&p).map(|x| (p, x)));
                }
            }
            Job::TakeAway(p) => there.retain(|x| {
                if x.0 == p {
                    take_away(&x.1);
                }
                x.0 != p
            }),
            Job::Tell(t) => {
                let _ = t.send(());
            }
        }
    }
}
impl Edited {
    const fn new() -> Edited {
        Edited { all: Mutex::new((vec![], None)), any: AtomicBool::new(false) }
    }
    fn all(&self) -> Option<std::sync::MutexGuard<'_, (Vec<PathBuf>, Option<Sender<Job>>)>> {
        self.any.load(SeqCst).then(|| self.all.lock().unwrap_or_else(|e| e.into_inner()))
    }
    fn edited(&self, path: &Path) {
        let mut e = self.all.lock().unwrap_or_else(|e| e.into_inner());
        if e.0.iter().any(|p| p == path) {
            return;
        }
        if e.1.is_none() {
            let (tx, rx) = channel();
            if std::thread::Builder::new().name("lock".into()).stack_size(256 << 10).spawn(move || work(rx)).is_err() {
                return;
            }
            e.1 = Some(tx);
            self.any.store(true, SeqCst);
        }
        e.0.push(path.to_path_buf());
        send(&e.1, Job::Put(path.to_path_buf()));
    }
    fn saved(&self, path: &Path) {
        if let Some(e) = self.all().filter(|e| e.0.iter().any(|p| p == path)) {
            send(&e.1, Job::Put(path.to_path_buf()));
        }
    }
    fn let_go(&self, path: &Path) {
        let Some(mut e) = self.all() else { return };
        if let Some(i) = e.0.iter().position(|p| p == path) {
            let p = e.0.swap_remove(i);
            send(&e.1, Job::TakeAway(p));
        }
    }
    fn finish(&self) {
        let Some(mut e) = self.all() else { return };
        let (tx, rx) = channel();
        let v = std::mem::take(&mut e.0);
        v.into_iter().map(Job::TakeAway).chain([Job::Tell(tx)]).for_each(|j| send(&e.1, j));
        let _ = rx.recv_timeout(Duration::from_secs(1));
    }
}
fn send(to: &Option<Sender<Job>>, j: Job) {
    if let Some(t) = to {
        let _ = t.send(j);
    }
}
/// The document is being edited: whoever else opens it is to know.
pub fn edited(path: &Path) {
    EDITED.edited(path);
}
/// It has been saved: if somebody else had theirs when it began to be edited, they may have finished.
pub fn saved(path: &Path) {
    EDITED.saved(path);
}
/// It is not edited any more: closed, read again, or it is another file now.
pub fn let_go(path: &Path) {
    EDITED.let_go(path);
}
/// The program ends: they are taken away, without waiting long for a folder that does not answer.
pub fn finish() {
    EDITED.finish();
}

#[cfg(test)]
mod tests {
    const WORD: usize = 162;
    const OTHERS: usize = 165;
    use super::*;
    fn told(s: &str) -> Option<String> {
        said(&fields(s))
    }
    fn who(p: &Path) -> Option<String> {
        holder(p).map(|h| h.who)
    }
    #[test]
    fn whose_it_is() {
        assert_eq!(told("Ana\\, Ruiz,ana,pc1,23.12.2026 10:00,file:///home/ana/x;").as_deref(), Some("Ana, Ruiz, pc1"));
        assert_eq!(told(",ana,pc1,,;").as_deref(), Some("ana, pc1"));
        assert_eq!(told(",,,;"), None);
        assert_eq!(told(""), None);
        assert!(told(&"\u{202e}x\n,\\".repeat(500)).is_some_and(|s| s.chars().count() < 140 && !s.contains('\n') && !s.contains(turns)));
        assert_eq!(told("A\u{2067}na\u{2069},,p\u{202a}c;").as_deref(), Some("A na, p c"));
        let d = testdir::TempDir::new("file-lock");
        let p = d.join("año 1.odt");
        assert_eq!(who(&p), None);
        std::fs::write(d.join(".~lock.año 1.odt#"), "Ana,ana,pc1,,;").unwrap();
        assert_eq!(who(&p).as_deref(), Some("Ana, pc1"));
        assert_eq!(who(&d.join("otro.odt")), None);
    }
    #[test]
    #[cfg(unix)]
    fn ours_is_put_and_taken_away() {
        let d = testdir::TempDir::new("file-lock-ours");
        let (p, lock) = (d.join("a, b.odt"), d.join(".~lock.a, b.odt#"));
        std::fs::write(&p, "x").unwrap();
        let x = put(&p).unwrap();
        let s = std::fs::read_to_string(&lock).unwrap();
        let v = fields(&s);
        assert!(s.ends_with(';') && v.len() == 5 && v[3].len() == 16, "{s}");
        assert!(mine(&v) && holder(&p).is_none());
        // Of another process, held while it is there, also from another sandbox, with numbers of its own.
        let id = std::process::id();
        let start = crate::platform::process_start(id).unwrap_or(0);
        let other = |pid: u32| s.replace(&token(id), &format!("{pid}-{start}-{:x}-77", computer()));
        std::fs::write(&lock, other(3)).unwrap();
        assert!(holder(&p).is_some_and(|h| h.program == Program::Ours) && put(&p).is_none());
        // Not what was put: it stays, until its process ends.
        take_away(&x);
        assert!(lock.exists());
        drop(x);
        assert!(holder(&p).is_none());
        let x = put(&p).unwrap();
        assert!(mine(&fields(&std::fs::read_to_string(&lock).unwrap())));
        // One of this process that was lost is taken up again.
        let y = put(&p).unwrap();
        assert!(y.text == x.text);
        take_away(&y);
        assert!(!lock.exists());
        // The same from another computer or user cannot be known: it is theirs.
        for t in [other(3).replacen(&crate::platform::host_name(), "otherpc", 1), other(3).replace(&format!("-{:x}-", computer()), "-1-")] {
            std::fs::write(&lock, t).unwrap();
            assert!(holder(&p).is_some() && put(&p).is_none());
        }
        // Of LibreOffice, neither written over nor deleted.
        std::fs::write(&lock, ",ana,pc1,,file:///home/ana/x;").unwrap();
        assert!(put(&p).is_none() && who(&p).as_deref() == Some("ana, pc1"));
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), ",ana,pc1,,file:///home/ana/x;");
    }
    /// Somebody else changes one left behind for theirs between looking at it and deleting it.
    #[test]
    #[cfg(unix)]
    fn the_one_of_another_is_not_deleted_for_an_old_one() {
        let d = testdir::TempDir::new("file-lock-race");
        let lock = d.join(".~lock.a.odt#");
        std::fs::write(&lock, "old").unwrap();
        let old = std::fs::File::open(&lock).unwrap();
        std::fs::write(d.join("new"), "old").unwrap();
        std::fs::rename(d.join("new"), &lock).unwrap();
        assert!(!remove_if(&lock, &old, "old") && lock.exists(), "another file, although it says the same");
        let now = std::fs::File::open(&lock).unwrap();
        assert!(!remove_if(&lock, &now, "other") && lock.exists());
        assert!(remove_if(&lock, &now, "old") && !lock.exists());
    }
    /// As another process of this computer would write it.
    #[cfg(unix)]
    fn of(pid: u32) -> String {
        ours().replace(&token(std::process::id()), &format!("{pid}-1-{:x}-77", computer()))
    }
    /// Many at once with one left behind, and somebody looking at it all the time: only one gets it.
    #[test]
    #[cfg(unix)]
    fn only_one_takes_the_place_of_one_left_behind() {
        let d = testdir::TempDir::new("file-lock-many");
        let (p, lock) = (d.join("a.odt"), d.join(".~lock.a.odt#"));
        std::fs::write(&p, "x").unwrap();
        let over = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| {
                while !over.load(SeqCst) {
                    let _ = holder(&p);
                }
            });
            // Whatever fails, the one that looks ends.
            struct End<'a>(&'a AtomicBool);
            impl Drop for End<'_> {
                fn drop(&mut self) {
                    self.0.store(true, SeqCst);
                }
            }
            let _end = End(&over);
            for _ in 0..10 {
                std::fs::write(&lock, of(3)).unwrap();
                let all = std::sync::Barrier::new(6);
                let (all, lock) = (&all, &lock);
                let got: Vec<Put> = std::thread::scope(|s| {
                    let v: Vec<_> = (10..16)
                        .map(|n| {
                            s.spawn(move || {
                                all.wait();
                                put_as(lock.clone(), &of(n))
                            })
                        })
                        .collect();
                    v.into_iter().filter_map(|h| h.join().unwrap()).collect()
                });
                assert_eq!(got.len(), 1);
                assert!(got[0].is_there() && holder(&p).is_some());
                take_away(&got[0]);
                assert!(!lock.exists());
            }
        });
    }
    /// Several that look at one left behind at once: none says that it is open.
    #[test]
    #[cfg(unix)]
    fn looking_at_the_same_time_is_not_having_it_open() {
        let d = testdir::TempDir::new("file-lock-both-look");
        let (p, lock) = (d.join("a.odt"), d.join(".~lock.a.odt#"));
        std::fs::write(&p, "x").unwrap();
        std::fs::write(&lock, of(3)).unwrap();
        let other = std::fs::File::open(&lock).unwrap();
        other.try_lock().unwrap();
        // Somebody that does not let go has it, and that is said soon: the window is waiting.
        let start = std::time::Instant::now();
        assert!(holder(&p).is_some_and(|h| h.program == Program::Ours) && start.elapsed() >= Duration::from_millis(20));
        std::thread::scope(|s| {
            let h = s.spawn(|| owner(&lock, &fields(&of(3)), LONG));
            std::thread::sleep(Duration::from_millis(10));
            drop(other);
            assert!(matches!(h.join().unwrap(), Owner::Nobody(_)));
        });
        // Those of others are not waited for.
        std::fs::write(&lock, ",ana,pc1,,file:///home/ana/x;").unwrap();
        let other = std::fs::File::open(&lock).unwrap();
        // A program that another test starts has what is open here for an instant.
        patient(LONG, || other.try_lock()).unwrap();
        assert!(holder(&p).is_some_and(|h| h.program == Program::LibreOffice));
    }
    /// Somebody looking at it holds it whole for an instant.
    #[test]
    #[cfg(unix)]
    fn one_that_is_being_looked_at_is_waited_for() {
        let d = testdir::TempDir::new("file-lock-looked-at");
        let lock = d.join(".~lock.a.odt#");
        // One left behind, and one of this same process.
        for text in [of(3), of(7)] {
            std::fs::write(&lock, &text).unwrap();
            let other = std::fs::File::open(&lock).unwrap();
            other.try_lock().unwrap();
            let x = std::thread::scope(|s| {
                let h = s.spawn(|| put_as(lock.clone(), &of(7)));
                std::thread::sleep(Duration::from_millis(30));
                drop(other);
                h.join().unwrap()
            });
            let x = x.unwrap();
            assert!(x.is_there() && x.text.contains(&format!("{OURS}7-1-")));
            // It is held: nobody takes it for one left behind.
            assert!(std::fs::File::open(&lock).unwrap().try_lock().is_err() && !clear(&lock, &x.text));
            take_away(&x);
            assert!(!lock.exists());
        }
    }
    #[test]
    fn the_end_of_the_program_takes_them_away() {
        let d = testdir::TempDir::new("file-lock-end");
        let e = Edited::new();
        // Nothing edited: nothing to wait for.
        e.finish();
        let v = ["a.odt", "b.odt"].map(|n| d.join(n));
        for p in &v {
            std::fs::write(p, "x").unwrap();
            e.edited(p);
        }
        let start = std::time::Instant::now();
        while !v.iter().all(|p| beside(p).unwrap().exists()) {
            assert!(start.elapsed().as_secs() < 20);
            std::thread::sleep(Duration::from_millis(2));
        }
        e.finish();
        assert!(v.iter().all(|p| !beside(p).unwrap().exists() && p.exists()));
        // Also those that were still going to be put.
        v.iter().for_each(|p| e.edited(p));
        e.finish();
        assert!(!v.iter().any(|p| beside(p).unwrap().exists()));
    }
    #[test]
    fn a_folder_that_cannot_be_written_is_no_matter() {
        assert!(put(Path::new("/proc/version")).is_none());
        assert!(put(Path::new("/nowhere/a.odt")).is_none());
        assert!(apart(Path::new("/tmp/mail/a.odt")) && !apart(Path::new("/srv/shared/a.odt")));
    }
    #[test]
    fn edited_until_it_is_let_go() {
        let d = testdir::TempDir::new("file-lock-edited");
        let v = ["a.odt", "b.odt"].map(|n| d.join(n));
        let lock = |p: &Path| beside(p).unwrap();
        let wait = |p: &Path, on: bool| {
            let start = std::time::Instant::now();
            while lock(p).exists() != on {
                assert!(start.elapsed().as_secs() < 20, "{p:?} {on}");
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        for p in &v {
            std::fs::write(p, "x").unwrap();
            edited(p);
            edited(p);
            wait(p, true);
        }
        let_go(&v[0]);
        wait(&v[0], false);
        assert!(lock(&v[1]).exists());
        // Again, after another file.
        edited(&v[0]);
        wait(&v[0], true);
        v.iter().for_each(|p| let_go(p));
        v.iter().for_each(|p| wait(p, false));
    }
    /// As Office writes it: 162 bytes, or 165 with a space more before the second name.
    fn of_office(name: &str, size: usize) -> Vec<u8> {
        let at = if size == WORD { 54 } else { 55 };
        let mut b = vec![b' '; at];
        b[0] = name.len() as u8;
        b[1..1 + name.len()].copy_from_slice(name.as_bytes());
        b.extend((name.len() as u16).to_le_bytes());
        b.extend(name.encode_utf16().chain(std::iter::repeat(32)).take(53).flat_map(u16::to_le_bytes));
        b.resize(size, 0);
        b
    }
    #[test]
    fn what_office_has_open() {
        let d = testdir::TempDir::new("lock-office");
        for (doc, owner, size) in [("memo.docx", "~$memo.docx", WORD), ("reports.docx", "~$eports.docx", WORD), ("budgets1.docx", "~$dgets1.docx", WORD), ("budgets1.xlsx", "~$budgets1.xlsx", OTHERS), ("pitch.pptx", "~$pitch.pptx", OTHERS)] {
            let (p, o) = (d.join(doc), d.join(owner));
            std::fs::write(&p, "x").unwrap();
            assert_eq!(holder(&p), None, "{doc}");
            std::fs::write(&o, of_office("Ana", size)).unwrap();
            assert_eq!(holder(&p), Some(Holder { who: "Ana".into(), program: Program::Microsoft }), "{doc}");
            // It is not ours to delete, nor to write.
            assert_eq!(std::fs::read(&o).unwrap(), of_office("Ana", size));
            // What is left of a crash of long ago stops nobody.
            let old = std::time::SystemTime::now() - 2 * FORGOTTEN;
            std::fs::File::options().write(true).open(&o).unwrap().set_modified(old).unwrap();
            assert_eq!(holder(&p), None, "{doc}");
        }
    }
    #[test]
    fn an_owner_file_with_anything_in_it() {
        for size in [WORD, OTHERS] {
            for x in 0..=255u8 {
                let _ = office_user(&vec![x; size]);
            }
            // Only the first name can be read.
            let mut b = of_office("Ana", size);
            b[54..].fill(0);
            assert_eq!(office_user(&b).as_deref(), Some("Ana"));
            assert_eq!(office_user(&vec![0; size]), None);
        }
        assert_eq!((office_user(&[]), office_user(&[60; 40])), (None, None));
    }
}
