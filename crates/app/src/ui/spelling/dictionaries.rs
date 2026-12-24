//! Tools > Languages and Dictionaries: what each language can do (spelling, hyphenation,
//! synonyms) and where it comes from, and downloading LibreOffice's dictionaries for a language
//! or removing them again. Nothing touches the network until the user presses «Descargar».
use super::super::dialog::{Act, Content, Control, Dialog};
use super::*;
use ::spellcheck::install::{self, Installed, Kind, Origin, Package};
use std::cell::RefCell;
use std::sync::Mutex;

const INSTALLED: u8 = 1;
const REMOVE: u8 = 2;
const CATALOG: u8 = 3;
const DOWNLOAD: u8 = 4;
const OXT: u8 = 5;
const CANCEL: u8 = 6;

/// Set by «Cancelar»: the running download stops (curl is killed).
static CANCELLING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The download or installation running in the background: one at a time.
#[derive(Default)]
struct Job {
    busy: bool,
    what: String,
    done: u64,
    total: u64,
    /// The last one's outcome, for the dialog.
    outcome: Option<Result<String, String>>,
    /// Bumped whenever something was installed or removed.
    generation: u64,
    /// The app has not looked the languages up again since.
    unseen: bool,
}
const NO_JOB: Job = Job { busy: false, what: String::new(), done: 0, total: 0, outcome: None, generation: 0, unseen: false };
/// The same for the whole program.
#[cfg(not(test))]
fn shared() -> &'static Mutex<Job> {
    static JOB: Mutex<Job> = Mutex::new(NO_JOB);
    &JOB
}
/// Each test is a program: what one downloads is not seen by the others.
#[cfg(test)]
fn shared() -> &'static Mutex<Job> {
    thread_local!(static JOB: &'static Mutex<Job> = Box::leak(Box::new(Mutex::new(NO_JOB))));
    JOB.with(|j| *j)
}
fn lock(j: &'static Mutex<Job>) -> std::sync::MutexGuard<'static, Job> {
    j.lock().unwrap_or_else(|e| e.into_inner())
}
fn job() -> std::sync::MutexGuard<'static, Job> {
    lock(shared())
}

/// Something was installed or removed since the last call.
pub(super) fn take_changes() -> bool {
    std::mem::take(&mut job().unseen)
}

/// Name of a language for the lists: the spelling module's, or a longer table for the rest.
fn name(code: &str) -> String {
    let n = lang_name(code);
    if n != ::spellcheck::normalize(code) {
        return n;
    }
    let l = match code.split(['_', '-']).next().unwrap_or("") {
        "cs" => "Checo",
        "da" => "Danés",
        "el" => "Griego",
        "hr" => "Croata",
        "hu" => "Húngaro",
        "nb" => "Noruego (bokmål)",
        "nn" => "Noruego (nynorsk)",
        "oc" => "Occitano",
        "pl" => "Polaco",
        "ro" => "Rumano",
        "ru" => "Ruso",
        "sk" => "Eslovaco",
        "sl" => "Esloveno",
        "sv" => "Sueco",
        "uk" => "Ucraniano",
        "tr" => "Turco",
        "fi" => "Finés",
        "ar" => "Árabe",
        "he" => "Hebreo",
        _ => return n,
    };
    // One variant each in the catalog: the country adds nothing.
    crate::lang::tr(l).into()
}

/// `3,8 MB`.
fn size(b: u64) -> String {
    let mb = b as f64 / 1_048_576.;
    if mb < 0.1 {
        format!("{} KB", (b / 1024).max(1))
    } else {
        crate::regional::decimal(format!("{mb:.1} MB"))
    }
}

fn origin(o: &Option<Origin>) -> &'static str {
    match o {
        None => "no",
        Some(Origin::User(_)) => "descargado",
        Some(Origin::System) => "del sistema",
        Some(Origin::Files(_)) => "del equipo",
    }
}

struct Dictionaries {
    /// Languages found, read again after each change.
    list: RefCell<(u64, Vec<Installed>)>,
    selected: usize,
    package: usize,
}
impl Dictionaries {
    fn refresh(&self) {
        let g = job().generation;
        let mut l = self.list.borrow_mut();
        if l.0 != g || l.1.is_empty() {
            *l = (g, install::installed());
        }
    }
    fn package(&self) -> Option<&'static Package> {
        install::catalog().packages.get(self.package)
    }
}

impl Content for Dictionaries {
    fn title(&self) -> String {
        "Idiomas y diccionarios".into()
    }
    fn width(&self) -> f32 {
        640.
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        self.refresh();
        let l = self.list.borrow();
        let rows: Vec<String> = l
            .1
            .iter()
            .map(|x| trf!("{} — ortografía: {} · guiones: {} · sinónimos: {}", name(&x.code), crate::lang::tr(origin(&x.spelling)), crate::lang::tr(origin(&x.hyphenation)), crate::lang::tr(origin(&x.thesaurus))))
            .collect();
        let n = rows.len();
        let mut f = vec![vec![Control::Label("Idiomas que se pueden revisar".into())]];
        if rows.is_empty() {
            f.push(vec![Control::Muted("Ninguno: descarga uno de la lista de abajo.".into())]);
        } else {
            f.push(vec![Control::List { id: INSTALLED, width: 600., rows: 5, options: rows, selected: self.selected.min(n.saturating_sub(1)) }]);
            f.push(vec![Control::Button { id: REMOVE, text: "Quitar el descargado".into() }]);
        }
        let c = install::catalog();
        let packages: Vec<String> = c.packages.iter().map(|p| format!("{}   ·   {}", name(&p.code), size(p.size()))).collect();
        f.push(vec![Control::Label("Diccionarios de LibreOffice para descargar".into())]);
        f.push(vec![Control::List { id: CATALOG, width: 600., rows: 5, options: packages, selected: self.package.min(c.packages.len().saturating_sub(1)) }]);
        if let Some(p) = self.package() {
            let mut has = vec![crate::lang::tr("ortografía")];
            if p.has(Kind::Hyphenation) {
                has.push(crate::lang::tr("guiones"));
            }
            if p.has(Kind::Thesaurus) {
                has.push(crate::lang::tr("sinónimos"));
            }
            f.push(vec![Control::Muted(trf!("{}: {} ({})", name(&p.code), has.join(", "), size(p.size())))]);
            // The licences, before anything is downloaded; the same one for every part on one line.
            let parts = [("ortografía", &p.licences[0]), ("guiones", &p.licences[1]), ("sinónimos", &p.licences[2])];
            let mut lines: Vec<(Vec<String>, &String)> = vec![];
            for (what, l) in parts.into_iter().filter(|x| !x.1.is_empty()) {
                match lines.iter_mut().find(|x| x.1 == l) {
                    Some(x) => x.0.push(crate::lang::tr(what).into()),
                    None => lines.push((vec![crate::lang::tr(what).into()], l)),
                }
            }
            for (what, l) in lines {
                f.push(vec![Control::Muted(trf!("Licencia ({}): {}", what.join(", "), l))]);
            }
        }
        let j = job();
        if j.busy {
            f.push(vec![Control::Button { id: CANCEL, text: "Cancelar la descarga".into() }]);
        } else {
            f.push(vec![Control::Button { id: DOWNLOAD, text: "Descargar".into() }, Control::Button { id: OXT, text: "Instalar desde un archivo .oxt…".into() }]);
        }
        let status = if j.busy {
            let pc = if j.total > 0 { j.done * 100 / j.total } else { 0 };
            trf!("Instalando {}… {} %", j.what, pc)
        } else {
            match &j.outcome {
                Some(Ok(s)) => s.clone(),
                Some(Err(e)) if e == install::CANCELLED => crate::lang::tr("Descarga cancelada").into(),
                Some(Err(e)) => trf!("No se pudo: {}", e),
                None => String::new(),
            }
        };
        if !status.is_empty() {
            f.push(vec![Control::Label(status)]);
        }
        f.push(vec![Control::Muted(trf!("Solo se descarga al pulsar «Descargar», por HTTPS, de {}.", install::REPOSITORY))]);
        f.push(vec![Control::Muted("Tienen sus propias licencias libres (GPL, LGPL, MPL…): se descargan aparte, no forman".into())]);
        f.push(vec![Control::Muted("parte de RustyOffice. Cada archivo se comprueba antes de instalarlo.".into())]);
        f
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(INSTALLED, i) => self.selected = i as usize,
            Act::Choose(CATALOG, i) => self.package = i as usize,
            Act::Button(REMOVE) => {
                let target = self.list.borrow().1.get(self.selected).and_then(|x| match [&x.spelling, &x.hyphenation, &x.thesaurus].into_iter().flatten().find(|o| matches!(o, Origin::User(_))) {
                    Some(Origin::User(f)) => Some(f.clone()),
                    _ => None,
                });
                let Some(folder) = target else {
                    d.note = Some(crate::lang::tr("Ese idioma no tiene nada descargado: lo da el sistema o el equipo.").into());
                    return;
                };
                let Some(root) = ::spellcheck::dictionaries::user_root() else { return };
                match install::remove(&root, &folder) {
                    Ok(()) => {
                        d.note = None;
                        finished(shared(), Ok(trf!("Quitado: {}", name(&folder))));
                        app.dictionaries_changed();
                    }
                    Err(e) => d.note = Some(e),
                }
            }
            Act::Button(CANCEL) => CANCELLING.store(true, std::sync::atomic::Ordering::Relaxed),
            Act::Button(DOWNLOAD) => {
                let Some(p) = self.package() else { return };
                d.note = start(app, name(&p.code), move |progress| {
                    let root = ::spellcheck::dictionaries::user_root().ok_or("no hay carpeta de datos del usuario")?;
                    let fetch = |u: &str, max: u64| crate::outside::download(u, max, &CANCELLING);
                    install::install(install::catalog(), p, &root, &fetch, progress)?;
                    Ok(trf!("Instalado: {}", name(&p.code)))
                })
                .err();
            }
            Act::Button(OXT) => {
                d.note = start(app, String::from("…"), move |_| {
                    let f = crate::outside::FileDialog::new().set_title(crate::lang::tr("Instalar diccionarios")).add_filter(crate::lang::tr("Extensión de LibreOffice"), &["oxt"]).pick_file().ok_or("")?;
                    let root = ::spellcheck::dictionaries::user_root().ok_or("no hay carpeta de datos del usuario")?;
                    let dest = install::install_oxt(&f, &root)?;
                    let code = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    Ok(trf!("Instalado: {}", name(&code)))
                })
                .err();
            }
            _ => {}
        }
    }
    fn accept(&mut self, _: &mut App, _: &mut Dialog) -> Result<(), String> {
        Ok(())
    }
}

/// Records the end of a job and wakes the window.
fn finished(all: &'static Mutex<Job>, r: Result<String, String>) {
    let mut j = lock(all);
    j.busy = false;
    if r.is_ok() {
        j.generation += 1;
        j.unseen = true;
    }
    // An empty error is a choice cancelled: nothing to say.
    j.outcome = match r {
        Err(e) if e.is_empty() => None,
        r => Some(r),
    };
}

/// Runs `work` on its own thread, reporting progress; refuses a second one at the same time.
fn start(app: &App, what: String, work: impl FnOnce(&dyn Fn(u64, u64)) -> Result<String, String> + Send + 'static) -> Result<(), String> {
    {
        let mut j = job();
        if j.busy {
            return Err(crate::lang::tr("Ya se está instalando un diccionario").into());
        }
        CANCELLING.store(false, std::sync::atomic::Ordering::Relaxed);
        *j = Job { busy: true, what, done: 0, total: 0, outcome: None, generation: j.generation, unseen: j.unseen };
    }
    let em = app.sender.clone();
    let em2 = em.clone();
    let all = shared();
    let progress = move |done: u64, total: u64| {
        let mut j = lock(all);
        // One wake per few per cent, not per file.
        let step = total / 50 + 1;
        let wake = done / step != j.done / step || done == total;
        (j.done, j.total) = (done, total);
        drop(j);
        if wake {
            em2(Event::Spelling);
        }
    };
    let r = std::thread::Builder::new().name("dictionaries".into()).spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&progress))).unwrap_or_else(|_| Err("error interno".into()));
        finished(all, r);
        em(Event::Spelling);
    });
    match r {
        // What comes next in a test sees how it ended.
        Ok(t) if cfg!(test) => drop(t.join()),
        Ok(_) => {}
        Err(_) => finished(all, Err("no se pudo empezar".into())),
    }
    Ok(())
}

impl App {
    pub(in crate::ui) fn open_dictionaries(&mut self) {
        let d = Dictionaries { list: RefCell::new((u64::MAX, vec![])), selected: 0, package: 0 };
        // The language of the document first in the download list.
        let lang = ::spellcheck::normalize(&crate::word_view::spelling::default_lang());
        let c = install::catalog();
        let package = c.packages.iter().position(|p| p.code == lang).or_else(|| c.packages.iter().position(|p| p.code.split('_').next() == lang.split('_').next())).unwrap_or(0);
        self.open_dialog(Box::new(Dictionaries { package, ..d }), vec![], CATALOG);
    }
    /// Dictionaries were installed or removed: the checker, hyphenation and synonyms look the
    /// languages up again, and the documents are checked again.
    pub(in crate::ui) fn dictionaries_changed(&mut self) {
        let _ = take_changes();
        self.rev().refresh_dictionaries();
        self.spell.fields.forget();
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::Bench;
    use super::*;

    #[test]
    fn sizes_and_names() {
        assert_eq!(size(3_984_588), "3,8 MB");
        assert_eq!(size(2048), "2 KB");
        assert_eq!(name("es_ES"), "Español (España)");
        assert_eq!(name("pl_PL"), "Polaco");
        assert_eq!(origin(&Some(Origin::System)), "del sistema");
    }

    #[test]
    fn dialog_lists_catalog_with_size_and_licences_without_network() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.spell_cmd(Oo::Dictionaries);
        assert!(b.app.dialog.is_some());
        b.paint();
        let c = Dictionaries { list: RefCell::new((u64::MAX, vec![])), selected: 0, package: install::catalog().packages.iter().position(|p| p.code == "es_ES").unwrap() };
        let d = Dialog::new(0, Box::new(Dictionaries { list: RefCell::new((u64::MAX, vec![])), selected: 0, package: 0 }), vec![], 0);
        let rows = c.rows(&d);
        let texts: Vec<String> = rows
            .iter()
            .flatten()
            .filter_map(|c| match c {
                Control::Muted(s) | Control::Label(s) => Some(s.clone()),
                Control::List { options, .. } => Some(options.join("\n")),
                _ => None,
            })
            .collect();
        let all = texts.join("\n");
        // Size before downloading, licences, and where from.
        assert!(all.contains("Español (España)   ·   "), "{all}");
        assert!(all.contains(" MB"), "{all}");
        assert!(all.contains("Licencia (ortografía, guiones): GPL-3.0+ / LGPL-3.0+ / MPL-1.1+"), "{all}");
        assert!(all.contains("Licencia (sinónimos): LGPL-2.1"), "{all}");
        assert!(all.contains("github.com/LibreOffice/dictionaries"), "{all}");
        // Opening it started nothing.
        assert!(!job().busy);
    }
    /// Neither installing from a file nor downloading reaches the desktop or the network.
    #[test]
    fn nothing_opens_without_a_window() {
        let mut b = Bench::new();
        b.app.make(Action::NewDocument);
        b.app.spell_cmd(Oo::Dictionaries);
        for (id, says) in [(OXT, None), (DOWNLOAD, Some(Err(install::CANCELLED.to_string())))] {
            let before = crate::outside::ASKED.load(std::sync::atomic::Ordering::Relaxed);
            b.app.dialog_action(Act::Button(id));
            assert_eq!(b.app.dialog.as_ref().unwrap().note, None);
            assert!(!job().busy);
            assert!(crate::outside::ASKED.load(std::sync::atomic::Ordering::Relaxed) > before);
            // As if the user had cancelled.
            assert_eq!(job().outcome, says);
        }
    }
}
