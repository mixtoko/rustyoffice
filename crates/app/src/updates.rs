//! New versions: whether the person wants them to be looked for, when that was done last, and what was
//! found. Until somebody says yes nothing is asked of anybody. Then, at most once a week, GitHub is asked
//! which versions there are, and nothing about this program or whoever uses it goes with the question.
pub mod install;
pub mod installed;
pub mod others;
pub mod release;
pub mod signed;
pub mod unpack;
pub mod version;

use crate::settings::{self, Settings};
use release::Found;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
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
use ::spellcheck::install::Why;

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
/// For `--screenshot`, which reads no settings: `ask`, `found`, `urgent` or `install`.
pub fn show_at_start(what: Option<&str>) {
    START.store(match what { Some("ask") => 5, Some("found") => 3, Some("urgent") => 4, Some("install") => INSTALL, _ => 0 }, Relaxed);
}
pub fn at_start() -> Start {
    match START.load(Relaxed) {
        // It looks at the disk, and only until there is an answer.
        1 if !installed::kind().of_the_system() => Start::Ask,
        2 => Start::Look,
        n @ (3 | 4 | INSTALL) => Start::Show { urgent: n == 4 },
        5 => Start::Ask,
        _ => Start::Nothing,
    }
}
const INSTALL: u8 = 6;
/// What the pictures show.
pub fn example(urgent: bool) -> Option<Found> {
    let news = ["Whole jobs, from beginning to end.", "RustyCalc: tables grow with what is written below them.", "RustyImpress: the sounds of the slides are in the exported video."];
    Some(Found { version: Version::read("9.0.0")?, urgent, news: news.map(String::from).into(), size: (START.load(Relaxed) == INSTALL).then_some(25 << 20), waiting: false })
}

pub fn example_sign() -> Option<Sign> {
    match at_start() {
        Start::Ask => Some(Sign::Question),
        Start::Show { urgent } => example(urgent).map(Sign::Found),
        _ => None,
    }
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
const SIZE: &str = "tamano";
const WAITING: &str = "sin_paquete";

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
    /// It is asked again in a day, and not in a week.
    fn tomorrow(&mut self, now: u64) {
        self.kept.set(LOOKED, (now + DAY).saturating_sub(WEEK).to_string());
    }
    fn found(&self) -> Option<Found> {
        let version = Version::read(self.kept.value(VERSION)?)?;
        let news = self.kept.starting(NEWS).take(9).map(|x| x.1.to_string()).collect();
        Some(Found { version, urgent: self.kept.value(URGENT) == Some("si"), news, size: self.kept.value(SIZE).and_then(|n| n.parse().ok()), waiting: self.kept.value(WAITING) == Some("si") })
    }
    fn keep(&mut self, f: Option<&Found>) {
        for i in 0..9 {
            self.kept.remove(&format!("{NEWS}{i}"));
        }
        self.kept.remove(VERSION);
        self.kept.remove(URGENT);
        self.kept.remove(SIZE);
        self.kept.remove(WAITING);
        let Some(f) = f else { return };
        self.kept.set(VERSION, f.version.to_string());
        if f.urgent {
            self.kept.set(URGENT, "si");
        }
        if f.waiting {
            self.kept.set(WAITING, "si");
        }
        if let Some(n) = f.size {
            self.kept.set(SIZE, n.to_string());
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
                    if let Ok(f) = release::newest(&b, own, &file) {
                        self.keep(f.as_ref());
                        if f.is_some_and(|f| f.waiting) {
                            self.tomorrow(now);
                        }
                    }
                }
                // Nobody was asked, or nobody answers now.
                Err(e) if matches!(e.why, Why::Unreached | Why::Busy) => self.tomorrow(now),
                Err(_) => {}
            }
            self.save();
        }
        self.found().filter(|f| release::suits(own, &f.version) && self.kept.value(SKIPPED) != Some(f.version.to_string().as_str()))
    }
    /// The one that somebody makes: it is always made, and says what there is although it was skipped.
    fn by_hand(&mut self, own: &Version, now: u64, ask: impl FnOnce() -> Asked) -> Answer {
        let b = ask().map_err(|e| e.text)?;
        let f = release::newest(&b, own, &file)?;
        self.kept.set(LOOKED, now.to_string());
        if f.as_ref().is_some_and(|f| f.waiting) {
            self.tomorrow(now);
        }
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
    // If another program is asking, what it finds is said here too.
    let _turn = turn(&settings::state_dir()?.join("versiones.turno"))?;
    memory()?.weekly(&own, now(), || github(&AtomicBool::new(false)))
}
fn turn(f: &Path) -> Option<std::fs::File> {
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(f).ok()?;
    f.lock().ok()?;
    Some(f)
}

/// What is said, without covering anything, to whoever opens documents and not the launcher.
#[derive(Clone, PartialEq, Debug)]
pub enum Sign {
    /// Whether to look for versions has not been answered.
    Question,
    Found(Found),
}
/// Whoever says it in one of the programs that are open: the others say nothing meanwhile.
static SAYS: Mutex<Option<std::fs::File>> = Mutex::new(None);
/// Only one program says that there is a version, or asks. It is free when that program ends.
pub fn only_here() -> bool {
    let mut s = SAYS.lock().unwrap_or_else(|e| e.into_inner());
    // For the pictures nothing is written, and there is nobody else.
    if settings::in_memory() {
        return true;
    }
    if s.is_none() {
        *s = settings::state_dir().and_then(|d| says(&d.join("versiones.aviso")));
    }
    s.is_some()
}
fn says(f: &Path) -> Option<std::fs::File> {
    std::fs::create_dir_all(f.parent()?).ok()?;
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(f).ok()?;
    f.try_lock().ok()?;
    Some(f)
}
/// Where an AppImage that is opened again unpacks itself, in the folder of the state.
const UNPACKS: &str = "appimage";
/// While there is only one thread: what was said to this program to open it again is only for it, and not
/// for the ones that it opens.
pub fn forget_where_it_unpacks() {
    let Some(t) = std::env::var_os("TMPDIR").filter(|_| std::env::var_os("APPIMAGE_EXTRACT_AND_RUN").is_some()) else { return };
    if settings::state_dir().is_some_and(|d| d.join(UNPACKS) == Path::new(&t)) {
        std::env::remove_var("TMPDIR");
        std::env::remove_var("APPIMAGE_EXTRACT_AND_RUN");
    }
}
/// Removes what no program is using, of those that ended without time to do it. One that is being unpacked
/// has nobody yet: only those of another hour.
fn sweep(d: &Path, processes: &Path) {
    let Some(d) = own_folder(d) else { return };
    let used: Vec<PathBuf> = std::fs::read_dir(processes).into_iter().flatten().flatten().filter_map(|p| std::fs::read_link(p.path().join("exe")).ok()).collect();
    // Without knowing, nothing.
    if used.is_empty() {
        return;
    }
    for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
        let old = || e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 3600);
        let real = std::fs::canonicalize(e.path()).unwrap_or(e.path());
        if e.file_name().to_string_lossy().starts_with("appimage_extracted_") && e.file_type().is_ok_and(|t| t.is_dir()) && !used.iter().any(|u| u.starts_with(&real)) && old() {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}
/// This program has started and painted: on Windows and macOS, what an installation left goes.
pub fn started() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if !crate::outside::is_open() || DONE.swap(true, Relaxed) {
        return;
    }
    if !cfg!(any(windows, target_os = "macos")) {
        // What an AppImage left where it was opened again, if there was ever one.
        if let Some(d) = settings::state_dir().map(|d| d.join(UNPACKS)).filter(|d| d.is_dir()) {
            std::thread::spawn(move || sweep(&d, Path::new("/proc")));
        }
        return;
    }
    std::thread::spawn(|| settings::state_dir().map(|d| others::tidy(&installed::kind(), &d)));
}
/// The window of a document was painted: looks, in another thread, for what there is to say. Once for all
/// the windows of the program. If versions are not to be looked for, nothing is done at all.
pub fn look_quietly(say: impl FnOnce(Sign) + Send + 'static) {
    static DONE: AtomicBool = AtomicBool::new(false);
    if !crate::outside::is_open() || DONE.swap(true, Relaxed) {
        return;
    }
    if START.load(Relaxed) == 0 {
        return;
    }
    std::thread::spawn(move || {
        if !only_here() {
            return;
        }
        match at_start() {
            Start::Ask => say(Sign::Question),
            Start::Look => {
                if let Some(f) = weekly() {
                    say(Sign::Found(f));
                }
            }
            _ => {}
        }
    });
}
/// Looks for versions now. It waits for the network.
pub fn by_hand(cancel: &AtomicBool) -> Answer {
    if let Start::Show { urgent } = at_start() {
        return Ok(example(urgent));
    }
    let own = own().ok_or("No se sabe qué versión es esta")?;
    match memory() {
        Some(mut m) => m.by_hand(&own, now(), || github(cancel)),
        // Without anywhere to remember it.
        None => github(cancel).map_err(|e| e.text).and_then(|b| release::newest(&b, &own, &file)),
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

/// The package of a version for this installation, if it is put from here. Without a key that signs the
/// versions, none is.
fn file(v: &Version) -> Option<String> {
    if signed::KEYS.is_empty() { None } else { install::file(&installed::kind(), v) }
}
/// Whether one that was found can be put from here.
pub fn can_install(f: &Found) -> bool {
    f.size.is_some() && (!signed::KEYS.is_empty() || cfg!(test) || START.load(Relaxed) == INSTALL)
}
/// Puts one in the place of this one, in another thread. Somebody has asked for it.
pub fn install(f: &Found, cancel: Arc<AtomicBool>, say: impl Fn(install::Step) + Send + 'static) {
    let (version, size) = (f.version.clone(), f.size.unwrap_or(0));
    std::thread::spawn(move || {
        let shown = std::cell::Cell::new(None);
        // Once for each hundredth.
        let say = |s: install::Step| {
            let now = if let install::Step::Getting(n, all) = s { Some(n * 100 / all.max(1)) } else { None };
            if now.is_none() || shown.replace(now) != now {
                say(s);
            }
        };
        let fetch = |name: &str, max: u64, got: &dyn Fn(u64)| crate::outside::release_file(&format!("{}/releases/download/v{version}/{name}", crate::support::REPOSITORY), max, &cancel, got);
        let r = match (settings::state_dir(), own()) {
            (None, _) | (_, None) => Err("No se encuentra el programa instalado".into()),
            (Some(state), Some(own)) => install::Job { own: &own, kind: &installed::kind(), version: &version, size, keys: signed::KEYS, state: &state, fetch: &fetch, say: &say, cancel: &cancel, open: &|f| crate::outside::open(f.as_os_str()), tools: &Default::default() }.run(),
        };
        say(r.unwrap_or_else(install::Step::Failed));
    });
}

/// What is done when the program ends, to go on with a new version.
pub enum Reopen {
    /// It is already in its place. `unpacks`: where an AppImage unpacks itself, if this one had to.
    Open { program: PathBuf, component: &'static str, files: Vec<PathBuf>, unpacks: Option<PathBuf> },
    /// An installer, and what there was, in case that it does not start.
    Install { installer: others::Waiting, program: PathBuf, component: &'static str, files: Vec<PathBuf> },
}
impl Reopen {
    pub fn open(self) {
        self.open_with(&others::Installer::run, &crate::outside::reopen);
    }
    fn open_with(self, install: &dyn Fn(&others::Installer) -> Result<(), String>, reopen: &dyn Fn(&Path, &str, &[PathBuf], Option<&Path>) -> Result<(), String>) {
        let _ = match self {
            // Somebody may have changed it since it was asked.
            Reopen::Open { unpacks: Some(d), .. } if own_folder(&d).is_none() => Err(String::new()),
            Reopen::Open { program, component, files, unpacks } => reopen(&program, component, &files, unpacks.as_deref()),
            // It is still being read when this program has ended: the next one to start removes it.
            Reopen::Install { installer, program, component, files } => match install(&installer) {
                Ok(()) => {
                    std::mem::forget(installer);
                    Ok(())
                }
                Err(_) => reopen(&program, component, &files, None),
            },
        };
    }
}
static REOPEN: Mutex<Option<Reopen>> = Mutex::new(None);
/// To be said just before asking to quit, which is not done if it fails. An installer cannot change a file
/// that is being used, and nobody else would ask about what is not saved in another program.
pub fn reopen(s: &install::Step, own: crate::component::Component, files: Vec<PathBuf>) -> Result<(), String> {
    let r = match s {
        install::Step::Done(p) => {
            let unpacks = if crate::outside::unpacked() { Some(settings::state_dir().and_then(|d| own_folder(&d.join(UNPACKS))).ok_or("No se puede volver a abrir solo. Ciérralo y ábrelo tú.")?) } else { None };
            Reopen::Open { program: p.clone(), component: own.id(), files, unpacks }
        }
        install::Step::Ready(i) => {
            let others: Vec<&str> = crate::component::ALL.into_iter().filter(|c| *c != own && !cfg!(test) && crate::dispatch::is_open(*c)).map(|c| c.name()).collect();
            if !others.is_empty() {
                return Err(trf!("Cierra antes {}: no se puede cambiar un programa que está abierto.", others.join(", ")));
            }
            Reopen::Install { installer: i.clone(), program: std::env::current_exe().map_err(|e| e.to_string())?, component: own.id(), files }
        }
        _ => return Err(crate::outside::SHUT.into()),
    };
    *REOPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
    Ok(())
}
/// A folder, made now if it was not there, where only this person writes. An AppImage believes what it finds
/// where it unpacks itself.
fn own_folder(d: &Path) -> Option<PathBuf> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt};
        std::fs::create_dir_all(d.parent()?).ok()?;
        let _ = std::fs::DirBuilder::new().mode(0o700).create(d);
        // Of a link, what it is and not where it leads.
        let m = std::fs::symlink_metadata(d).ok()?;
        // SAFETY: it only says who we are.
        (m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o777 == 0o700).then(|| d.to_path_buf())
    }
    #[cfg(not(unix))]
    {
        let _ = d;
        None
    }
}
pub fn take_reopen() -> Option<Reopen> {
    REOPEN.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// What is said of one while it is installed, and afterwards: a title, and what goes with it.
pub fn said(v: &Version, s: &install::Step) -> (String, Vec<String>) {
    use install::Step::*;
    let tr = |s| crate::lang::tr(s).to_string();
    match s {
        Getting(n, all) => (trf!("Descargando RustyOffice {}…", v), vec![trf!("{} de {} MB", n >> 20, (all >> 20).max(1))]),
        Installing => (trf!("Instalando RustyOffice {}…", v), vec![tr("Es un momento. Tus documentos siguen abiertos.")]),
        Ready(_) => (trf!("RustyOffice {} está listo para instalar", v), vec![tr("Se cierra RustyOffice, preguntando antes por lo que no esté guardado, y se abre el instalador."), tr("Si no se vuelve a abrir solo al terminar, ábrelo tú.")]),
        Opened => (trf!("RustyOffice {} está descargado", v), vec![tr("Aquí no se puede cambiar sin tu ayuda: en la ventana que se ha abierto, arrastra RustyOffice a Aplicaciones.")]),
        // On a Mac the old one goes when the new one starts.
        Done(p) if p.ends_with("Contents/MacOS/rustyoffice") => {
            let mut l = vec![tr("Se usará la próxima vez que se abra. Antes de cerrar se pregunta por lo que no esté guardado.")];
            if let Some(old) = p.ancestors().nth(3).map(others::previous).filter(|d| d.is_dir()) {
                l.push(trf!("La versión anterior queda en {} hasta que se abra la nueva", old.display()));
            }
            (trf!("RustyOffice {} está instalado", v), l)
        }
        Done(p) => (trf!("RustyOffice {} está instalado", v), vec![tr("Se usará la próxima vez que se abra. Antes de cerrar se pregunta por lo que no esté guardado."), trf!("La versión anterior queda en {}", install::previous(p).display())]),
        Failed(e) => (tr("No se ha podido instalar"), vec![crate::lang::message(e).into_owned(), tr("La versión que tenías sigue en su sitio. Puedes descargar la nueva de la web.")]),
        Broken(p) => (tr("No se ha podido instalar"), vec![trf!("La versión que tenías no ha podido volver a su sitio. Está entera en {}. Puedes usarla desde ahí o descargar la nueva de la web.", p.display())]),
    }
}

/// What there is to say of one that was found, before what is new in it.
pub fn details(f: &Found) -> Vec<String> {
    let mut v = vec![];
    if f.urgent {
        v.push(crate::lang::tr("Corrige fallos que pueden perder datos o dar resultados equivocados.").to_string());
    }
    if f.waiting {
        v.push(crate::lang::tr("El paquete para este sistema todavía no está subido. Se volverá a mirar mañana.").to_string());
    }
    if let Some(o) = installed::kind().order() {
        v.push(trf!("Descarga el paquete de la web e instálalo con: {}", o));
    }
    v
}

/// For the fuzzer: the list of a version, and what is inside its package.
#[cfg(feature = "typing")]
pub fn read_package(b: &[u8]) -> bool {
    let sum = signed::listed(b, "ro-1.tar.gz");
    let files = unpack::files(b, "ro-1");
    for f in files.iter().flatten() {
        assert!(!f.path.is_empty() && !f.path.starts_with('/') && !f.path.split('/').any(|n| n.is_empty() || n == ".." || n == ".") && !f.path.contains('\\'), "{:?}", f.path);
    }
    sum.is_some() || files.is_some()
}
/// For the fuzzer: an answer of anybody.
#[cfg(feature = "typing")]
pub fn read_answer(b: &[u8]) -> bool {
    let mut read = false;
    for own in ["0.1.0-alpha", "0.1.0"] {
        let own = Version::read(own).expect("a version");
        let Ok(f) = release::newest(b, &own, &|v| Some(format!("ro-{v}.tar.gz"))) else { continue };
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
