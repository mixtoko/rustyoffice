//! Recent documents, shared by all components.
//! One line per document, newest first: seconds, tab and path.
use crate::platform;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MAX: usize = 50;
/// Anything larger than this is not a recent-files list.
const MAX_SIZE: u64 = 1 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: PathBuf,
    /// Seconds since 1970.
    pub when_text: u64,
}

pub fn file() -> Option<PathBuf> {
    // The tests neither see nor change the list of the user.
    #[cfg(test)]
    return crate::settings::here("recent");
    #[cfg(not(test))]
    platform::state_base_dir().map(|d| crate::component::renamed(&crate::component::folder(&d), "recientes", "recent"))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn parse(b: &[u8]) -> Vec<Recent> {
    let mut v: Vec<Recent> = vec![];
    for l in b.split(|c| *c == b'\n') {
        let Some(i) = l.iter().position(|c| *c == b'\t') else { continue };
        let Some(when_text) = std::str::from_utf8(&l[..i]).ok().and_then(|s| s.parse().ok()) else { continue };
        let Some(path) = platform::path_from_bytes(&l[i + 1..]) else { continue };
        if path.is_absolute() && !v.iter().any(|r| r.path == path) {
            v.push(Recent { path, when_text });
        }
        if v.len() == MAX {
            break;
        }
    }
    v
}
fn compose(v: &[Recent]) -> Vec<u8> {
    let mut b = vec![];
    for r in v.iter().take(MAX) {
        let Some(path) = platform::path_to_bytes(&r.path) else { continue };
        b.extend(r.when_text.to_string().bytes());
        b.push(b'\t');
        b.extend(path.iter());
        b.push(b'\n');
    }
    b
}

fn read_from(p: &Path) -> Vec<Recent> {
    use std::io::Read;
    let mut b = vec![];
    match std::fs::File::open(p).map(|f| f.take(MAX_SIZE).read_to_end(&mut b)) {
        Ok(Ok(_)) => parse(&b),
        _ => vec![],
    }
}
pub fn read() -> Vec<Recent> {
    file().map(|p| read_from(&p)).unwrap_or_default()
}

/// Changes the list with the lock held, so two windows do not step on each other.
fn change(p: &Path, f: impl FnOnce(&mut Vec<Recent>)) -> std::io::Result<()> {
    let dir = p.parent().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(dir)?;
    let c = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(".lock"))?;
    // Without waiting forever: if someone else holds it, carry on without it. Tests wait
    // longer: eight writers syncing to a busy disk can take more than half a second.
    const TRIES: u32 = if cfg!(test) { 1000 } else { 50 };
    for _ in 0..TRIES {
        // flock(LOCK_EX | LOCK_NB) on Unix, LockFileEx on Windows.
        if c.try_lock().is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut v = read_from(p);
    let before = v.clone();
    f(&mut v);
    v.truncate(MAX);
    if v != before {
        ooxml::save_atomic(p, &compose(&v)).map_err(|e| std::io::Error::other(e.to_string()))?;
    }
    Ok(())
}
fn set(v: &mut Vec<Recent>, path: &Path, when_text: u64) {
    v.retain(|r| r.path != path);
    v.insert(0, Recent { path: path.to_path_buf(), when_text });
}

/// Puts the document first. In another thread: it never delays anything.
pub fn record(path: &Path) {
    // The object of a document is not a document of its own.
    if crate::embedded::is_child(path) {
        return;
    }
    // A line break would break the list; relative paths do not say where the file is.
    // Only with a real window: not for screenshots, PDF export or tests.
    if !crate::IN_DESKTOP_SESSION.load(Relaxed) || !path.is_absolute() || path.as_os_str().as_encoded_bytes().contains(&b'\n') {
        return;
    }
    platform::note_recent(path);
    let (Some(p), path) = (file(), path.to_path_buf()) else { return };
    std::thread::spawn(move || {
        let _ = change(&p, |v| set(v, &path, now()));
    });
}
/// The most that can be pinned.
pub const MAX_PINNED: usize = 20;
fn pins_file() -> Option<PathBuf> {
    #[cfg(test)]
    return crate::settings::here("pinned");
    #[cfg(not(test))]
    platform::state_base_dir().map(|d| crate::component::folder(&d).join("pinned"))
}
/// The documents pinned in the lists, in the order they were pinned.
pub fn pinned() -> Vec<PathBuf> {
    pins_file().map(|p| read_from(&p)).unwrap_or_default().into_iter().rev().map(|r| r.path).take(MAX_PINNED).collect()
}
/// Pins a document, which then stays however many are opened after it.
pub fn pin(path: &Path, on: bool) {
    if !crate::IN_DESKTOP_SESSION.load(Relaxed) || path.as_os_str().as_encoded_bytes().contains(&b'\n') {
        return;
    }
    if let Some(p) = pins_file() {
        let _ = change(&p, |v| if on { set(v, path, now()) } else { v.retain(|r| r.path != path) });
    }
}
/// Removes several at once.
pub fn clear(paths: &[PathBuf]) {
    if let Some(p) = file().filter(|_| crate::IN_DESKTOP_SESSION.load(Relaxed)) {
        let _ = change(&p, |v| v.retain(|r| !paths.contains(&r.path)));
    }
}
/// Removes one from the list.
pub fn remove(path: &Path) {
    if let Some(p) = file() {
        let _ = change(&p, |v| v.retain(|r| r.path != path));
    }
}

const MONTHS_ES: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"];
/// Civil date (year, month 1-12, day) for a number of days since 1970.
fn civil(days: i64) -> (i64, u32, u32) {
    // Howard Hinnant's algorithm.
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
/// A day as each language says it.
fn day_text(l: crate::lang::Lang, year: Option<i64>, m: u32, d: u32) -> String {
    let month = crate::lang::in_language(l, MONTHS_ES[m as usize - 1]);
    let before = l.code() == "eu";
    let day = match l.code() {
        "de" => format!("{d}. {month}"),
        "eu" => format!("{month} {d}"),
        _ => format!("{d} {month}"),
    };
    match year {
        Some(y) if before => format!("{y} {day}"),
        Some(y) => format!("{day} {y}"),
        None => day,
    }
}
/// «hoy, 14:05», «ayer, 9:30», «3 dic» or «3 dic 2025», in local time.
pub fn date(when_text: u64, now: u64, offset: impl Fn(i64) -> i64) -> String {
    let (c, a) = (when_text as i64, now as i64);
    let (lc, la) = (c + offset(c), a + offset(a));
    let (dc, da) = (lc.div_euclid(86400), la.div_euclid(86400));
    let s = lc.rem_euclid(86400);
    let time = format!("{}:{:02}", s / 3600, s % 3600 / 60);
    let (y, m, d) = civil(dc);
    match da - dc {
        0 => trf!("hoy, {}", time),
        1 => trf!("ayer, {}", time),
        _ if civil(da).0 == y => day_text(crate::lang::lang(), None, m, d),
        _ => day_text(crate::lang::lang(), Some(y), m, d),
    }
}
pub fn local_date(when_text: u64) -> String {
    date(when_text, now(), ooxml::local_utc_offset)
}
/// Folder to show, with `~` instead of the home folder.
pub fn folder(path: &Path) -> String {
    let d = path.parent().unwrap_or(Path::new("/"));
    if let Some(c) = platform::home_dir() {
        if let Ok(r) = d.strip_prefix(&c) {
            return if r.as_os_str().is_empty() { "~".into() } else { Path::new("~").join(r).display().to_string() };
        }
    }
    d.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// An absolute path on any system (on Windows it needs a drive).
    fn abs(s: &str) -> PathBuf {
        if cfg!(windows) { PathBuf::from(format!("C:{s}")) } else { s.into() }
    }
    fn temporal(n: &str) -> PathBuf {
        let d = testdir::shared_file(&format!("recent-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        d.join("oficina/recientes")
    }
    #[test]
    fn list_without_duplicates_and_capped() {
        let p = temporal("tope");
        for i in 0..60 {
            change(&p, |v| set(v, &abs(&format!("/d/{}.docx", i % 55)), i)).unwrap();
        }
        change(&p, |v| set(v, &abs("/d/3.docx"), 99)).unwrap();
        let v = read_from(&p);
        assert_eq!(v.len(), MAX);
        assert_eq!(v[0], Recent { path: abs("/d/3.docx"), when_text: 99 });
        assert_eq!(v[1].path, abs("/d/4.docx"));
        assert_eq!(v.iter().filter(|r| r.path == abs("/d/3.docx")).count(), 1);
        change(&p, |v| v.retain(|r| r.path != abs("/d/3.docx"))).unwrap();
        assert_eq!(read_from(&p).len(), MAX - 1);
        std::fs::remove_dir_all(p.parent().unwrap().parent().unwrap()).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn odd_paths_and_garbage() {
        use std::os::unix::ffi::OsStrExt;
        let unusual = PathBuf::from(std::ffi::OsStr::from_bytes(b"/a b/\xff\tx.xlsx"));
        let b = compose(&[Recent { path: unusual.clone(), when_text: 5 }]);
        assert_eq!(parse(&b), vec![Recent { path: unusual, when_text: 5 }]);
        // Broken, relative or undated lines are skipped.
        assert_eq!(parse(b"basura\nx\t/a.docx\n7\trelativa.docx\n\xff\xfe\n8\t/b.docx").len(), 1);
        assert!(parse(&[0xFF; 3000]).is_empty());
        assert!(read_from(Path::new("/no/existe")).is_empty());
    }
    #[test]
    fn several_at_once() {
        let p = temporal("hilos");
        let h: Vec<_> = (0..8)
            .map(|i| {
                let p = p.clone();
                std::thread::spawn(move || change(&p, |v| set(v, &abs(&format!("/h/{i}.xlsx")), i)).unwrap())
            })
            .collect();
        h.into_iter().for_each(|h| h.join().unwrap());
        assert_eq!(read_from(&p).len(), 8, "el cerrojo evita perder ninguno");
        std::fs::remove_dir_all(p.parent().unwrap().parent().unwrap()).unwrap();
    }
    #[test]
    fn dates() {
        let utc = |_: i64| 0;
        // 18-12-2026 12:00 UTC.
        let today: u64 = 1797595200;
        assert_eq!(civil((today / 86400) as i64), (2026, 12, 18));
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(date(today - 3600, today, utc), "hoy, 11:00");
        assert_eq!(date(today - 86400 + 65, today, utc), "ayer, 12:01");
        assert_eq!(date(today - 86400 * 5, today, utc), "13 dic");
        assert_eq!(date(today - 86400 * 365, today, utc), "18 dic 2025");
        // The offset changes the day: at 23:30 UTC it is already tomorrow in Madrid.
        assert_eq!(date(today + 41400, today + 41400, |_| 3600), "hoy, 0:30");
        assert_eq!(date(today, today + 41400, |_| 3600), "ayer, 13:00");
        use crate::lang::Lang;
        assert_eq!(day_text(Lang::De, Some(2025), 12, 21), "21. Dez 2025");
        assert_eq!(day_text(Lang::Eu, Some(2025), 12, 21), "2025 abe. 21");
        assert_eq!(day_text(Lang::En, None, 12, 21), "21 Dec");
    }
    #[test]
    fn folder_with_home() {
        let home_dir = platform::home_dir().unwrap();
        assert_eq!(folder(&home_dir.join("Documentos").join("a.docx")), Path::new("~").join("Documentos").display().to_string());
        assert_eq!(folder(&home_dir.join("a.docx")), "~");
        assert_eq!(folder(&abs("/srv/x/a.docx")), abs("/srv/x").display().to_string());
    }
}
