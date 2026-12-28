//! New versions: whether the person wants them to be looked for, when that was done last, and what was
//! found. Until somebody says yes nothing is asked of anybody. Then, at most once a week, GitHub is asked
//! which versions there are, and nothing about this program or whoever uses it goes with the question.
pub mod installed;
pub mod release;
pub mod version;

use crate::settings::{self, Settings};
use release::Found;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use version::Version;

/// In the preferences: `si`, `no`, or nothing while it has not been answered.
pub const KEY: &str = "buscar_versiones";
/// Where the versions there are can be read.
pub const ADDRESS: &str = "https://api.github.com/repos/mixtoko/rustyoffice/releases?per_page=20";
/// The whole question takes this long at most.
pub const SECONDS: u32 = 30;
const DAY: u64 = 24 * 3600;
const WEEK: u64 = 7 * DAY;

/// The newest version, if it is newer than this one; or why it is not known.
pub type Answer = Result<Option<Found>, String>;
/// Whatever answers the question: GitHub, or something else in the tests.
type Asked = Result<Vec<u8>, ::spellcheck::install::Failed>;

pub fn choice(a: &Settings) -> Option<bool> {
    a.value(KEY).map(|v| v == "si")
}
pub fn choose(on: bool) -> Result<(), String> {
    settings::change(|a| a.set(KEY, if on { "si" } else { "no" }))
}

/// What the launcher does when it starts.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Start {
    Nothing,
    /// Ask whether to look for versions.
    Ask,
    /// Look for them, if it is time.
    Look,
    /// For the pictures of `--screenshot`: something was found.
    Show { urgent: bool },
}
static START: AtomicU8 = AtomicU8::new(0);

/// Takes what matters here from the settings read at startup.
pub fn read_settings(a: &Settings) {
    START.store(match choice(a) { None => 1, Some(true) => 2, Some(false) => 0 }, Relaxed);
}
/// For `--screenshot`, which reads no settings: `ask`, `found` or `urgent`.
pub fn show_at_start(what: Option<&str>) {
    START.store(match what { Some("ask") => 5, Some("found") => 3, Some("urgent") => 4, _ => 0 }, Relaxed);
}
pub fn at_start() -> Start {
    match START.load(Relaxed) {
        // It looks at the disk, and only until there is an answer.
        1 if !installed::kind().of_the_system() => Start::Ask,
        2 => Start::Look,
        n @ (3 | 4) => Start::Show { urgent: n == 4 },
        5 => Start::Ask,
        _ => Start::Nothing,
    }
}
/// What the pictures show.
pub fn example(urgent: bool) -> Option<Found> {
    let news = ["Whole jobs, from beginning to end.", "RustyCalc: tables grow with what is written below them.", "RustyImpress: the sounds of the slides are in the exported video."];
    Some(Found { version: Version::read("9.0.0")?, urgent, news: news.map(String::from).into() })
}

pub fn own() -> Option<Version> {
    Version::own(crate::support::VERSION)
}
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What is remembered from one time to the next.
struct Memory {
    path: PathBuf,
    kept: Settings,
}
const LOOKED: &str = "comprobada";
const SKIPPED: &str = "omitida";
const VERSION: &str = "version";
const URGENT: &str = "importante";
const NEWS: &str = "novedad";

impl Memory {
    fn read(path: &Path) -> Memory {
        Memory { path: path.into(), kept: Settings::read(path) }
    }
    fn save(&self) -> bool {
        self.kept.save(&self.path).is_ok()
    }
    /// Whether a week has passed; or the clock went back, and what was written is of no use.
    fn due(&self, now: u64) -> bool {
        self.kept.value(LOOKED).and_then(|v| v.parse::<u64>().ok()).is_none_or(|t| t > now || now - t >= WEEK)
    }
    fn found(&self) -> Option<Found> {
        let version = Version::read(self.kept.value(VERSION)?)?;
        let news = self.kept.starting(NEWS).take(9).map(|x| x.1.to_string()).collect();
        Some(Found { version, urgent: self.kept.value(URGENT) == Some("si"), news })
    }
    fn keep(&mut self, f: Option<&Found>) {
        for i in 0..9 {
            self.kept.remove(&format!("{NEWS}{i}"));
        }
        self.kept.remove(VERSION);
        self.kept.remove(URGENT);
        let Some(f) = f else { return };
        self.kept.set(VERSION, f.version.to_string());
        if f.urgent {
            self.kept.set(URGENT, "si");
        }
        for (i, l) in f.news.iter().take(9).enumerate() {
            self.kept.set(&format!("{NEWS}{i}"), l);
        }
    }
    /// The question that is made alone. What was found another time is said again until it is answered.
    fn weekly(&mut self, own: &Version, now: u64, ask: impl FnOnce() -> Asked) -> Option<Found> {
        if self.due(now) {
            // Written before: if it fails, or the program ends, it is not repeated until next week.
            self.kept.set(LOOKED, now.to_string());
            if !self.save() {
                return None;
            }
            match ask() {
                Ok(b) => {
                    if let Ok(f) = release::newest(&b, own) {
                        self.keep(f.as_ref());
                    }
                }
                // Without a connection nobody was asked: tomorrow again.
                Err(e) if e.unreached => self.kept.set(LOOKED, (now + DAY).saturating_sub(WEEK).to_string()),
                Err(_) => {}
            }
            self.save();
        }
        self.found().filter(|f| release::suits(own, &f.version) && self.kept.value(SKIPPED) != Some(f.version.to_string().as_str()))
    }
    /// The one that somebody makes: it is always made, and says what there is although it was skipped.
    fn by_hand(&mut self, own: &Version, now: u64, ask: impl FnOnce() -> Asked) -> Answer {
        let b = ask().map_err(|e| if e.unreached { "No hay conexión con GitHub".to_string() } else { e.text })?;
        let f = release::newest(&b, own)?;
        self.kept.set(LOOKED, now.to_string());
        self.keep(f.as_ref());
        self.save();
        Ok(f)
    }
}
fn memory() -> Option<Memory> {
    #[cfg(test)]
    return settings::HERE.with_borrow(|d| d.as_ref().map(|d| Memory::read(&d.join("versiones"))));
    #[cfg(not(test))]
    settings::state_dir().map(|d| Memory::read(&d.join("versiones")))
}
fn github(cancel: &AtomicBool) -> Asked {
    crate::outside::versions(ADDRESS, release::LONGEST, SECONDS, cancel)
}

/// Looks for versions if it is time, and says the one there is to offer. It waits for the network.
pub fn weekly() -> Option<Found> {
    let own = own()?;
    if !crate::outside::is_open() {
        return None;
    }
    memory()?.weekly(&own, now(), || github(&AtomicBool::new(false)))
}
/// Looks for versions now. It waits for the network.
pub fn by_hand(cancel: &AtomicBool) -> Answer {
    if let Start::Show { urgent } = at_start() {
        return Ok(example(urgent));
    }
    let own = own().ok_or("No se sabe qué versión es esta")?;
    match memory() {
        Some(mut m) => m.by_hand(&own, now(), || github(cancel)),
        None => github(cancel).map_err(|e| e.text).and_then(|b| release::newest(&b, &own)),
    }
}
/// It is not offered again.
pub fn skip(v: &Version) {
    if settings::in_memory() {
        return;
    }
    if let Some(mut m) = memory() {
        m.kept.set(SKIPPED, v.to_string());
        m.keep(None);
        m.save();
    }
}
/// Not until the next time that versions are looked for.
pub fn later() {
    if settings::in_memory() {
        return;
    }
    if let Some(mut m) = memory() {
        m.keep(None);
        m.save();
    }
}

/// What there is to say of one that was found, before what is new in it.
pub fn details(f: &Found) -> Vec<String> {
    let mut v = vec![];
    if f.urgent {
        v.push(crate::lang::tr("Corrige fallos que pueden perder datos o dar resultados equivocados.").to_string());
    }
    if let Some(o) = installed::kind().order() {
        v.push(trf!("Descarga el paquete de la web e instálalo con: {}", o));
    }
    v
}

/// For the fuzzer: an answer of anybody.
#[cfg(feature = "typing")]
pub fn read_answer(b: &[u8]) -> bool {
    let mut read = false;
    for own in ["0.1.0-alpha", "0.1.0"] {
        let own = Version::read(own).expect("a version");
        let Ok(f) = release::newest(b, &own) else { continue };
        read = true;
        let Some(f) = f else { continue };
        assert!(release::suits(&own, &f.version));
        let page = release::page(&f.version);
        assert!(page.starts_with("https://github.com/mixtoko/rustyoffice/releases/tag/v") && !page.contains("..") && page.bytes().all(|b| b.is_ascii_graphic()), "{page}");
        assert!(f.news.len() < 9 && f.news.iter().all(|l| l.chars().count() < 200 && !l.chars().any(char::is_control)), "{f:?}");
        // And the same after it is kept.
        let mut m = Memory { path: PathBuf::new(), kept: Settings::default() };
        m.keep(Some(&f));
        m.kept = Settings::parse(&m.kept.text());
        assert_eq!(m.found(), Some(f));
    }
    read
}

#[cfg(test)]
#[path = "updates/tests.rs"]
mod tests;
