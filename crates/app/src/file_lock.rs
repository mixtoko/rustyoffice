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

/// Who has a document open.
#[derive(Debug, PartialEq)]
pub struct Holder {
    /// Name and computer.
    pub who: String,
    /// It is another RustyOffice, and not LibreOffice.
    pub ours: bool,
}
impl Holder {
    pub fn message(&self) -> String {
        if self.ours { trf!("RustyOffice tiene abierto este archivo ({})", self.who) } else { trf!("LibreOffice tiene abierto este archivo ({})", self.who) }
    }
    /// The same when it is not going to be saved on its own.
    pub fn waiting(&self) -> String {
        if self.ours { trf!("RustyOffice tiene abierto este archivo ({}): mientras tanto no se guarda solo", self.who) } else { trf!("LibreOffice tiene abierto este archivo ({}): mientras tanto no se guarda solo", self.who) }
    }
}

/// Who else has the document open.
pub fn holder(path: &Path) -> Option<Holder> {
    let s = content(&beside(path)?)?;
    let v = fields(&s);
    if mine(&v) || left_behind(&v) {
        return None;
    }
    said(&v).map(|who| Holder { who, ours: v.get(4).is_some_and(|p| p.contains(OURS)) })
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
/// What tells this process from any other that there is or has been in this computer.
fn token(pid: u32) -> String {
    format!("{pid}-{}-{:x}", crate::recovery::start_time(pid).unwrap_or(0), place())
}
/// Where process numbers mean the same: two computers can have the same name, and a sandbox has numbers of its own.
fn place() -> u32 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let h = &mut DefaultHasher::new();
    "lock".hash(h);
    std::fs::read("/etc/machine-id").ok().hash(h);
    std::fs::read_link("/proc/self/ns/pid").ok().hash(h);
    h.finish() as u32
}
fn profile(token: &str) -> String {
    let d = crate::settings::config_dir().map(|d| crate::platform::file_url(&d)).unwrap_or_default();
    format!("{d}{OURS}{token}")
}
fn mine(v: &[String]) -> bool {
    v.get(4).is_some_and(|p| *p == profile(&token(std::process::id())))
}
/// One of ours whose process is not there any more: same computer and user.
fn left_behind(v: &[String]) -> bool {
    let (Some(who), Some(at), Some(p)) = (v.get(1), v.get(2), v.get(4)) else { return false };
    if *who != login() || *at != crate::platform::host_name() || at.is_empty() {
        return false;
    }
    let Some((pid, start)) = p.split_once(OURS).and_then(|t| t.1.strip_suffix(&format!("-{:x}", place()))).and_then(|t| t.split_once('-')) else { return false };
    let (Ok(pid), Ok(start)) = (pid.parse::<u32>(), start.parse::<u64>()) else { return false };
    !crate::platform::process_alive(pid) || crate::recovery::start_time(pid).is_some_and(|s| s != start)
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
/// Puts ours beside a document, unless somebody else has theirs. Where it was put, and what it says.
fn put(path: &Path) -> Option<(PathBuf, String)> {
    use std::io::Write;
    let (lock, text) = (beside(path)?, ours());
    let create = || std::fs::OpenOptions::new().write(true).create_new(true).open(&lock);
    let mut f = match create() {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if !left_behind(&fields(&content(&lock)?)) {
                return None;
            }
            std::fs::remove_file(&lock).ok()?;
            create().ok()?
        }
        f => f.ok()?,
    };
    if f.write_all(text.as_bytes()).is_err() {
        drop(f);
        let _ = std::fs::remove_file(&lock);
        return None;
    }
    Some((lock, text))
}
/// Takes it away, if it is still what was put.
fn take_away((lock, text): &(PathBuf, String)) {
    if content(lock).is_some_and(|s| s == *text) {
        let _ = std::fs::remove_file(lock);
    }
}

enum Job {
    Put(PathBuf),
    TakeAway(PathBuf),
    Tell(Sender<()>),
}
/// The documents that are being edited, and the thread that writes for them: a folder of the network that does
/// not answer stops nobody.
static EDITED: Mutex<(Vec<PathBuf>, Option<Sender<Job>>)> = Mutex::new((vec![], None));
/// Nothing to look at while no document has been edited.
static ANY: AtomicBool = AtomicBool::new(false);

fn work(jobs: std::sync::mpsc::Receiver<Job>) {
    let mut there: Vec<(PathBuf, (PathBuf, String))> = vec![];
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
/// The document is being edited: whoever else opens it is to know.
pub fn edited(path: &Path) {
    let mut e = EDITED.lock().unwrap_or_else(|e| e.into_inner());
    if e.0.iter().any(|p| p == path) {
        return;
    }
    if e.1.is_none() {
        let (tx, rx) = channel();
        if std::thread::Builder::new().name("lock".into()).stack_size(256 << 10).spawn(move || work(rx)).is_err() {
            return;
        }
        e.1 = Some(tx);
        ANY.store(true, SeqCst);
    }
    e.0.push(path.to_path_buf());
    e.1.iter().for_each(|t| {
        let _ = t.send(Job::Put(path.to_path_buf()));
    });
}
/// It has been saved: if somebody else had theirs when it began to be edited, they may have finished.
pub fn saved(path: &Path) {
    if !ANY.load(SeqCst) {
        return;
    }
    let e = EDITED.lock().unwrap_or_else(|e| e.into_inner());
    if let (true, Some(t)) = (e.0.iter().any(|p| p == path), &e.1) {
        let _ = t.send(Job::Put(path.to_path_buf()));
    }
}
/// It is not edited any more: closed, read again, or it is another file now.
pub fn let_go(path: &Path) {
    if !ANY.load(SeqCst) {
        return;
    }
    let mut e = EDITED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = e.0.iter().position(|p| p == path) {
        let p = e.0.swap_remove(i);
        e.1.iter().for_each(|t| {
            let _ = t.send(Job::TakeAway(p.clone()));
        });
    }
}
/// The program ends: they are taken away, without waiting long for a folder that does not answer.
pub fn finish() {
    if !ANY.load(SeqCst) {
        return;
    }
    let mut e = EDITED.lock().unwrap_or_else(|e| e.into_inner());
    let (tx, rx) = channel();
    let v = std::mem::take(&mut e.0);
    if let Some(t) = &e.1 {
        v.into_iter().map(Job::TakeAway).chain([Job::Tell(tx)]).for_each(|j| {
            let _ = t.send(j);
        });
        let _ = rx.recv_timeout(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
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
        assert!(mine(&v) && !left_behind(&v) && holder(&p).is_none());
        // Another process of this computer that is still there, and one that is not.
        let other = |pid: u32, start: u64| s.replace(&token(std::process::id()), &token(pid).replace(&format!("-{}-", crate::recovery::start_time(pid).unwrap_or(0)), &format!("-{start}-")));
        let parent = std::os::unix::process::parent_id();
        std::fs::write(&lock, other(parent, crate::recovery::start_time(parent).unwrap_or(0))).unwrap();
        assert!(holder(&p).is_some_and(|h| h.ours) && put(&p).is_none());
        // Not what was put: it stays.
        take_away(&x);
        assert!(lock.exists());
        // The same number, but it began at another moment.
        if cfg!(target_os = "linux") {
            std::fs::write(&lock, other(parent, 1)).unwrap();
            assert!(holder(&p).is_none());
            let x = put(&p).unwrap();
            assert!(mine(&fields(&std::fs::read_to_string(&lock).unwrap())));
            take_away(&x);
            assert!(!lock.exists());
        }
        // The same from another computer or user cannot be known: it is theirs.
        std::fs::write(&lock, other(parent, 1).replacen(&crate::platform::host_name(), "otherpc", 1)).unwrap();
        assert!(holder(&p).is_some() && put(&p).is_none());
        // Of LibreOffice, neither written over nor deleted.
        std::fs::write(&lock, ",ana,pc1,,file:///home/ana/x;").unwrap();
        assert!(put(&p).is_none() && who(&p).as_deref() == Some("ana, pc1"));
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), ",ana,pc1,,file:///home/ana/x;");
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
}
