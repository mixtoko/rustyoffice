//! Preferences shared by RustyWriter, RustyCalc and RustyImpress.
//!
//! Stored as `key=value` lines in `$XDG_CONFIG_HOME/rustyoffice/ajustes` (or `~/.config/…`), read
//! lazily the first time something asks (not at startup) and written atomically. The theme keeps its
//! own file (`rustyoffice/tema`) and the spell checker its switches (`rustyoffice/ortografia`), so
//! nothing changes for existing users.
//!
//! To read a setting from any module: `crate::settings::user_name()`, `lang()`, `units()`,
//! `font()`, `size()`, `recovery_minutes()`, `autosave_enabled()`.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{OnceLock, RwLock};

/// Anything larger than this is not a settings file.
const MAX_FILE: u64 = 64 << 10;
pub const DEFAULT_MINUTES: u32 = 10;
pub const DEFAULT_FONT: &str = "Calibri";
pub const DEFAULT_SIZE: f32 = 11.;

/// The suite's configuration folder (migrated from the old name by `component::folder`).
pub fn config_dir() -> Option<PathBuf> {
    crate::platform::base_config().map(|d| crate::component::folder(&d))
}
/// State that must survive a crash (recovery copies).
pub fn state_dir() -> Option<PathBuf> {
    crate::platform::state_base_dir().map(|d| crate::component::folder(&d))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Units {
    Cm,
    Mm,
    Inches,
    Points,
}
#[allow(dead_code)] // API for rulers and page setup.
impl Units {
    /// What a country measures paper with.
    pub fn of(r: ooxml::regional::Regional) -> Units {
        if r == ooxml::regional::Regional::EnUs { Units::Inches } else { Units::Cm }
    }
    pub const ALL: [Units; 4] = [Units::Cm, Units::Mm, Units::Inches, Units::Points];
    /// Typographic points per unit.
    pub fn points(self) -> f32 {
        match self {
            Units::Cm => 72. / 2.54,
            Units::Mm => 72. / 25.4,
            Units::Inches => 72.,
            Units::Points => 1.,
        }
    }
    /// As it is written in the settings.
    pub fn key(self) -> &'static str {
        match self {
            Units::Inches => "pulgadas",
            Units::Points => "puntos",
            u => u.symbol(),
        }
    }
    pub fn symbol(self) -> &'static str {
        match self {
            Units::Cm => "cm",
            Units::Mm => "mm",
            Units::Points => "pt",
            Units::Inches => "\"",
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Settings {
    mapping: BTreeMap<String, String>,
}
impl Settings {
    pub fn parse(s: &str) -> Settings {
        let mut mapping = BTreeMap::new();
        for l in s.lines().take(1000) {
            let l = l.trim();
            if l.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = l.split_once('=') {
                let k = k.trim();
                if !k.is_empty() && k.len() < 64 {
                    mapping.insert(k.to_string(), v.trim().chars().take(500).collect());
                }
            }
        }
        Settings { mapping }
    }
    /// Whatever is in the file; if it does not exist or cannot be read, the factory defaults.
    pub fn read(path: &Path) -> Settings {
        Settings::parse(&kept_text(path, MAX_FILE).unwrap_or_default())
    }
    pub fn text(&self) -> String {
        let mut s = String::from("# RustyOffice settings\n");
        for (k, v) in &self.mapping {
            s.push_str(&format!("{k}={v}\n"));
        }
        s
    }
    /// Writes to a temporary file in the same folder and swaps it in one go: it is never left half written.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_atomic(path, self.text().as_bytes())
    }
    pub fn value(&self, k: &str) -> Option<&str> {
        self.mapping.get(k).map(String::as_str).filter(|v| !v.is_empty())
    }
    pub fn set(&mut self, k: &str, v: impl Into<String>) {
        // One line per setting: a line break would split it.
        let v: String = v.into().chars().filter(|c| !c.is_control()).collect();
        self.mapping.insert(k.into(), v);
    }
    /// A setting with several lines (an address).
    pub fn lines(&self, k: &str) -> Option<String> {
        let mut o = String::new();
        let mut c = self.value(k)?.chars();
        while let Some(x) = c.next() {
            match x {
                '\\' => match c.next() {
                    Some('n') => o.push('\n'),
                    Some(y) => o.push(y),
                    None => {}
                },
                x => o.push(x),
            }
        }
        Some(o)
    }
    pub fn set_lines(&mut self, k: &str, v: &str) {
        self.set(k, v.trim_end().replace('\\', "\\\\").replace('\n', "\\n"));
    }
    pub fn remove(&mut self, k: &str) {
        self.mapping.remove(k);
    }
    /// The settings whose names start like this, in order.
    pub fn starting<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.mapping.range(prefix.to_string()..).take_while(move |(k, _)| k.starts_with(prefix)).map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// The name that was typed in the preferences, if any.
    pub fn own_name(&self) -> Option<&str> {
        self.value("nombre")
    }
    pub fn name(&self) -> String {
        self.value("nombre").map(str::to_string).unwrap_or_else(system_name)
    }
    /// How many minutes between recovery copies; 0 means never.
    pub fn minutes(&self) -> u32 {
        self.value("recuperacion_minutos").and_then(|v| v.parse().ok()).map_or(DEFAULT_MINUTES, |m: u32| m.min(240))
    }
    pub fn backup(&self) -> bool {
        self.value("copia_al_guardar") == Some("si")
    }
    /// What is saved goes without names of people nor the like: see `ooxml::private`.
    pub fn private(&self) -> bool {
        self.value(PRIVATE) == Some("si")
    }
    /// New documents of this kind are OpenDocument: what is said of that kind, else of all.
    pub fn opendocument(&self, of: NewOf) -> bool {
        self.value(of.key()).or_else(|| self.value(NewOf::ALL_KINDS)) == Some("odf")
    }
    /// One line when all three go the same way, as it was always written.
    pub fn set_opendocument(&mut self, on: [bool; 3]) {
        NewOf::ALL.iter().for_each(|k| self.remove(k.key()));
        self.remove(NewOf::ALL_KINDS);
        if on == [true; 3] {
            return self.set(NewOf::ALL_KINDS, "odf");
        }
        NewOf::ALL.iter().zip(on).filter(|x| x.1).for_each(|(k, _)| self.set(k.key(), "odf"));
    }
    /// How large the interface is drawn, in percent, over the scale of the system.
    pub fn scale(&self) -> u32 {
        self.value(SCALE).and_then(|v| v.trim_end_matches('%').trim_end().parse().ok()).filter(|p| (50..=300).contains(p)).unwrap_or(100)
    }
    /// The folder the file dialogs start in, if one was chosen.
    pub fn documents(&self) -> Option<PathBuf> {
        self.value(DOCUMENTS).map(PathBuf::from).filter(|p| p.is_absolute())
    }
    /// How many sheets a new workbook has.
    pub fn new_sheets(&self) -> u32 {
        self.value(NEW_SHEETS).and_then(|v| v.parse().ok()).filter(|n| (1..=255).contains(n)).unwrap_or(1)
    }
    pub fn autosave(&self) -> bool {
        matches!(self.value("guardar_automaticamente"), Some("si" | "sí" | "1" | "true"))
    }
    /// Spell checker language: the one chosen, else the spreadsheet locale chosen in
    /// Preferences (`fr-FR`), else the system's.
    pub fn lang(&self) -> String {
        self.value("idioma")
            .or_else(|| self.value(crate::regional::KEY).filter(|c| ::ooxml::regional::Regional::from_code(c).is_some()))
            .map(str::to_string)
            .unwrap_or_else(system_language)
    }
    pub fn units(&self) -> Units {
        match self.value("unidades") {
            Some("pulgadas" | "in") => Units::Inches,
            Some(v) => Units::ALL.into_iter().find(|u| u.key() == v).unwrap_or(Units::Cm),
            None => Units::of(crate::regional::decide(self)),
        }
    }
    pub fn font(&self) -> String {
        self.value("fuente").map_or(DEFAULT_FONT.into(), str::to_string)
    }
    pub fn size(&self) -> f32 {
        self.value("tam").and_then(|v| v.replace(',', ".").parse().ok()).filter(|t: &f32| (1. ..=400.).contains(t)).unwrap_or(DEFAULT_SIZE)
    }
}

/// The text of a file of the user, nothing if there is none; letters that are not UTF-8 come as `�`.
/// One that cannot be read whole is an error: before writing it again, so as not to leave less in it.
pub fn kept_text(path: &Path, max: u64) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind, Read};
    let mut b = vec![];
    match std::fs::File::open(path).and_then(|f| f.take(max + 1).read_to_end(&mut b)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
        Ok(_) if b.len() as u64 > max => return Err(Error::from(ErrorKind::FileTooLarge)),
        Ok(_) => {}
    }
    Ok(match String::from_utf8(b) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    })
}
/// Atomic write: temporary file in the same folder, flushed to disk, then renamed.
pub fn write_atomic(path: &Path, b: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    // A link stays one: somebody keeps their settings somewhere else.
    let linked = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink()).then(|| std::fs::canonicalize(path).ok()).flatten();
    let path = linked.as_deref().unwrap_or(path);
    let dir = path.parent().ok_or_else(|| std::io::Error::other("ruta sin carpeta"))?;
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", ooxml::own_number()));
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(b)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

fn path() -> Option<PathBuf> {
    // Tests never read or write the user's settings.
    #[cfg(test)]
    return here("ajustes");
    #[cfg(not(test))]
    config_dir().map(|d| d.join("ajustes"))
}
#[cfg(test)]
thread_local!(
    /// The folder of the settings of a test that saves them.
    pub static HERE: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) }
);
/// What the user keeps, in a test: only what it has put in its folder.
#[cfg(test)]
pub fn here(name: &str) -> Option<PathBuf> {
    HERE.with_borrow(|d| d.as_ref().map(|d| d.join(name)))
}
fn global() -> &'static RwLock<Settings> {
    static A: OnceLock<RwLock<Settings>> = OnceLock::new();
    A.get_or_init(|| RwLock::new(path().map(|r| Settings::read(&r)).unwrap_or_default()))
}
/// This process's copy of the settings.
pub fn current() -> Settings {
    #[cfg(test)]
    if let Some(r) = path() {
        return Settings::read(&r);
    }
    global().read().unwrap_or_else(|e| e.into_inner()).clone()
}
/// Reads the file again: another window of the suite may have changed it.
pub fn reread() -> Settings {
    let a = path().map(|r| Settings::read(&r)).unwrap_or_default();
    if cfg!(test) {
        return a;
    }
    *global().write().unwrap_or_else(|e| e.into_inner()) = a.clone();
    a
}
/// If the settings of this process stay in memory.
static IN_MEMORY: AtomicBool = AtomicBool::new(false);
/// From now on nothing is saved: a screenshot script must not change the user's settings.
pub fn keep_in_memory() {
    // In the tests nothing is saved either way, and in memory they would see each other's (`change`).
    IN_MEMORY.store(!cfg!(test), Ordering::Relaxed);
}
pub fn in_memory() -> bool {
    IN_MEMORY.load(Ordering::Relaxed)
}
/// Changes the settings starting from what is on disk, and saves them.
pub fn change(f: impl FnOnce(&mut Settings)) -> Result<(), String> {
    if IN_MEMORY.load(Ordering::Relaxed) {
        f(&mut global().write().unwrap_or_else(|e| e.into_inner()));
        return Ok(());
    }
    let mut a = reread();
    f(&mut a);
    if cfg!(test) && path().is_none() {
        // Parallel tests share this process: they must not see each other's settings.
        return Ok(());
    }
    let r = path().ok_or("no se sabe dónde guardar las preferencias")?;
    kept_text(&r, MAX_FILE).and_then(|_| a.save(&r)).map_err(|e| format!("no se han guardado las preferencias: {e}"))?;
    if cfg!(test) {
        return Ok(());
    }
    *global().write().unwrap_or_else(|e| e.into_inner()) = a;
    Ok(())
}

/// What was in the file is kept beside it when it is saved.
pub fn backup() -> bool {
    current().backup()
}
/// Where Enter goes in a sheet: `(down, back)` as `advance` takes it, by its name in the settings.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum EnterGoes {
    #[default]
    Down,
    Right,
    Up,
    Left,
    Nowhere,
}
impl EnterGoes {
    pub const ALL: [EnterGoes; 5] = [EnterGoes::Down, EnterGoes::Right, EnterGoes::Up, EnterGoes::Left, EnterGoes::Nowhere];
    pub const KEY: &str = "intro_en_hojas";
    pub fn name(self) -> &'static str {
        match self {
            EnterGoes::Down => "abajo",
            EnterGoes::Right => "derecha",
            EnterGoes::Up => "arriba",
            EnterGoes::Left => "izquierda",
            EnterGoes::Nowhere => "nada",
        }
    }
    pub fn of(a: &Settings) -> EnterGoes {
        let v = a.value(Self::KEY);
        Self::ALL.into_iter().find(|e| v == Some(e.name())).unwrap_or_default()
    }
    /// With Shift, the other way.
    pub fn step(self, shift: bool) -> Option<(bool, bool)> {
        let (down, back) = match self {
            EnterGoes::Down => (true, false),
            EnterGoes::Right => (false, false),
            EnterGoes::Up => (true, true),
            EnterGoes::Left => (false, true),
            EnterGoes::Nowhere => return None,
        };
        Some((down, back != shift))
    }
}
pub const PRIVATE: &str = "quitar_datos_personales";
pub const SCALE: &str = "escala_interfaz";
pub const DOCUMENTS: &str = "carpeta_documentos";
/// In formulas, whatever the locale is: `si`.
pub const ENGLISH: &str = "funciones_en_ingles";
/// References as `R1C1`: `r1c1`.
pub const REFERENCES: &str = "referencias";
/// A row typed below a list takes its formats and formulas, unless it says `no`.
pub const EXTEND: &str = "extender_listas";
pub fn extends_lists(a: &Settings) -> bool {
    a.value(EXTEND) != Some("no")
}
pub const NEW_SHEETS: &str = "hojas_de_un_libro";
/// The kinds of new documents whose format is chosen; drawings only have one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NewOf {
    Text,
    Sheets,
    Slides,
}
impl NewOf {
    pub const ALL: [NewOf; 3] = [NewOf::Text, NewOf::Sheets, NewOf::Slides];
    /// Of all of them at once.
    const ALL_KINDS: &str = "formato";
    fn key(self) -> &'static str {
        match self {
            NewOf::Text => "formato_textos",
            NewOf::Sheets => "formato_hojas",
            NewOf::Slides => "formato_presentaciones",
        }
    }
}
/// The scale of the interface in percent, asked for in every frame and movement; 0, not read yet.
static UI_SCALE: AtomicU32 = AtomicU32::new(0);
pub fn ui_scale() -> f32 {
    let p = match UI_SCALE.load(Ordering::Relaxed) {
        0 => {
            let p = current().scale();
            UI_SCALE.store(p, Ordering::Relaxed);
            p
        }
        p => p,
    };
    p as f32 / 100.
}
pub fn set_ui_scale(percent: u32) {
    // The tests share the process.
    if !cfg!(test) {
        UI_SCALE.store(percent, Ordering::Relaxed);
    }
}
/// Where a file dialog starts if nothing else says so. It looks at the disk: not from the window's thread.
pub fn documents() -> Option<PathBuf> {
    current().documents().filter(|d| d.is_dir())
}
#[cfg(test)]
thread_local!(pub static PRIVATE_HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
pub fn private() -> bool {
    #[cfg(test)]
    if PRIVATE_HERE.get() {
        return true;
    }
    current().private()
}
/// New documents of this kind are saved in the formats of OpenDocument.
pub fn opendocument(of: NewOf) -> bool {
    current().opendocument(of)
}
/// Name for comments and track changes.
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn user_name() -> String {
    current().name()
}
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn recovery_minutes() -> u32 {
    current().minutes()
}
pub fn autosave_enabled() -> bool {
    current().autosave()
}
/// Default spell-checker language, as `es-ES`.
pub fn lang() -> String {
    current().lang()
}
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn units() -> Units {
    current().units()
}
/// Font and size (in points) of new documents.
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn font() -> String {
    current().font()
}
#[allow(dead_code)] // API for other modules (comments, track changes, rulers…)
pub fn size() -> f32 {
    current().size()
}
/// Saved theme: `Some(true)` dark, `Some(false)` light, `None` the desktop's. Read here without
/// touching what the startup read decided (the donate banner); never the user's file in tests.
pub fn theme() -> Option<bool> {
    let t = crate::theme_setting_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    t.lines().find_map(|l| match l.trim() {
        "oscuro" => Some(true),
        "claro" => Some(false),
        _ => None,
    })
}
pub fn set_theme(t: Option<bool>) {
    match t {
        Some(o) => crate::save_theme(o),
        None => {
            // The file keeps other lines (the donate banner): only the theme goes.
            if let Some(p) = crate::theme_setting_path() {
                if let Ok(old) = std::fs::read_to_string(&p) {
                    let s: String = old.lines().filter(|l| !matches!(l.trim(), "oscuro" | "claro" | "")).map(|l| format!("{l}\n")).collect();
                    let _ = if s.is_empty() { std::fs::remove_file(&p) } else { write_atomic(&p, s.as_bytes()) };
                }
            }
        }
    }
}

/// Real name of the account (the GECOS field), or the user name.
pub fn system_name() -> String {
    crate::platform::user_name().filter(|s| !s.is_empty()).or_else(|| std::env::var("USER").ok()).unwrap_or_default()
}
/// `es_ES.UTF-8` → `es-ES`. Without a clear locale (and in tests), Spanish.
pub fn system_language() -> String {
    if cfg!(test) {
        return crate::word_view::spelling::DEFAULT_LANG.into();
    }
    let l = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty()).or_else(crate::lang::from_system).unwrap_or_default();
    // A system that says none (`LANG=C`): that of the interface, with its main country.
    code(&l).unwrap_or_else(|| ::ooxml::regional::Regional::from_code(crate::lang::system_default().code()).map_or(crate::word_view::spelling::DEFAULT_LANG, |r| r.conventions().code).into())
}
fn code(l: &str) -> Option<String> {
    let l = l.split(['.', '@']).next()?;
    let (a, b) = l.split_once(['_', '-']).unwrap_or((l, ""));
    if a.len() < 2 || a.len() > 3 || !a.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(if b.is_empty() { a.to_lowercase() } else { format!("{}-{}", a.to_lowercase(), b.to_uppercase()) })
}
#[cfg(test)]
mod older_tests;
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_and_write() {
        let d = testdir::TempDir::new("settings");
        let r = d.join("sub/ajustes");
        // Without a file, the factory defaults.
        let a = Settings::read(&r);
        assert_eq!(a.minutes(), DEFAULT_MINUTES);
        assert!(!a.autosave());
        assert_eq!(a.font(), DEFAULT_FONT);
        assert_eq!(a.size(), DEFAULT_SIZE);
        assert!(!a.name().is_empty());
        let mut a = a;
        a.set("nombre", "Ana\nPérez");
        a.set("recuperacion_minutos", "5");
        a.set("guardar_automaticamente", "si");
        a.set("unidades", "pulgadas");
        a.set("tam", "12,5");
        a.save(&r).unwrap();
        let b = Settings::read(&r);
        assert_eq!(a, b);
        assert_eq!(b.name(), "AnaPérez");
        assert_eq!(b.minutes(), 5);
        assert!(b.autosave());
        assert_eq!(b.units(), Units::Inches);
        for u in Units::ALL {
            let mut c = b.clone();
            c.set("unidades", u.key());
            assert_eq!(c.units(), u);
        }
        assert_eq!(b.size(), 12.5);
        // No stray temporary file.
        assert_eq!(std::fs::read_dir(r.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn odd_entries() {
        let a = Settings::parse("# c\n=x\nsin igual\n tam = 900 \nrecuperacion_minutos=-3\nidioma=\n");
        assert_eq!(a.size(), DEFAULT_SIZE);
        assert_eq!(a.minutes(), DEFAULT_MINUTES);
        assert!(!a.lang().is_empty());
        let a = Settings::parse(&"x=1\n".repeat(5000));
        assert_eq!(a.value("x"), Some("1"));
        let mut a = Settings::default();
        a.set_lines("remitente", "Ana \\n 1\nCalle = 2\n\nVigo\n");
        let b = Settings::parse(&a.text());
        assert_eq!(b.lines("remitente").as_deref(), Some("Ana \\n 1\nCalle = 2\n\nVigo"));
        assert_eq!(b.lines("otro"), None);
    }
    #[test]
    fn what_cannot_be_is_as_from_the_factory() {
        for v in ["", "0", "-5", "49", "301", "nan", "1e2", "99999999999", "ciento"] {
            let a = Settings::parse(&format!("{SCALE}={v}\n{NEW_SHEETS}={v}\n{DOCUMENTS}={v}\nformato_hojas={v}\n"));
            assert_eq!((a.scale(), a.documents(), a.opendocument(NewOf::Sheets)), (100, None, false), "{v}");
            assert!(matches!(a.new_sheets(), 1 | 49), "{v}");
        }
        let a = Settings::parse(&format!("{SCALE}=125 %\n{NEW_SHEETS}=3"));
        assert_eq!((a.scale(), a.new_sheets()), (125, 3));
        assert_eq!(Settings::parse(&format!("{NEW_SHEETS}=256")).new_sheets(), 1);
    }
    #[test]
    fn a_format_for_each_kind() {
        let all = |a: &Settings| NewOf::ALL.map(|k| a.opendocument(k));
        // As it was written before there was one for each.
        assert_eq!(all(&Settings::parse("formato=odf")), [true; 3]);
        assert_eq!(all(&Settings::parse("formato=odf\nformato_hojas=office")), [true, false, true]);
        for on in [[false; 3], [true; 3], [false, true, false], [true, false, true]] {
            let mut a = Settings::parse("formato=odf\nformato_textos=odf");
            a.set_opendocument(on);
            assert_eq!(all(&a), on);
            assert_eq!(a.starting("formato").count(), if on == [true; 3] { 1 } else { on.iter().filter(|x| **x).count() });
        }
    }
    #[test]
    fn language_codes() {
        assert_eq!(code("es_ES.UTF-8").as_deref(), Some("es-ES"));
        assert_eq!(code("ca_ES@valencia").as_deref(), Some("ca-ES"));
        assert_eq!(code("en").as_deref(), Some("en"));
        assert_eq!(code("C"), None);
        assert_eq!(code("POSIX"), None);
    }
}
