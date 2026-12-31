//! Filling in the form of a PDF, which is open as a drawing: a dialog with its fields, some at a
//! time, and the values written in a copy of the PDF or in the PDF itself, as an update added
//! after it.
use ooxml::light_sort::LightSort as _;
use super::super::dialog::{Act, Content, Control, Dialog};
use super::super::{stamp, EventSender};
use super::*;
use pdf_import::forms::{self, Field, Form, Kind, Value};
use std::path::{Path, PathBuf};

/// Fields shown at a time.
const PAGE: usize = 8;
const PREVIOUS: u8 = 1;
const NEXT: u8 = 2;
/// The control of the first field shown, and the second one of those that have two.
const FIRST: u8 = 10;
const SECOND: u8 = 40;
/// Rows seen of a list with several choices, and of a text with several lines.
const ROWS: usize = 5;
const LINES: usize = 3;
const WIDTH: f32 = 520.;
/// The button that saves in the PDF itself.
const HERE: u8 = 250;

pub enum Message {
    /// The fields of the PDF of the tab, and its file as it was then.
    Read(Result<Form, String>, Stamp),
    /// The PDF filled in, or why not, with what was typed.
    Filled(Result<Vec<u8>, String>, Box<Draft>),
    /// Where the copy goes, or nowhere.
    Target(Option<PathBuf>),
    /// The copy is there, or why not.
    Copied(Result<PathBuf, String>, Box<Draft>),
}
type Changes = Vec<(u32, Value)>;
type Stamp = Option<super::super::Stamp>;
/// The password a protected PDF was opened with.
type Key = Option<crate::encrypted::Protection>;
fn word(k: &Key) -> Option<&str> {
    k.as_ref().map(|k| k.password.as_str())
}

/// What is going on with the form of a tab.
#[derive(Default)]
pub struct Filling {
    now: Now,
    /// What went in the last copy, and the PDF it was filled in from: the next one starts there.
    last: Option<(Stamp, Changes)>,
}
#[derive(Default)]
enum Now {
    #[default]
    No,
    /// Where to save a copy is being asked; `true` until the window is told to.
    Asking(Box<Draft>, bool),
    /// It is being saved.
    Busy,
    /// It could not be saved: what was typed, until it is seen again.
    Back(Box<Draft>),
}
impl Filling {
    #[cfg(test)]
    pub(in crate::ui) fn saving() -> Filling {
        Filling { now: Now::Busy, last: None }
    }
    pub(in crate::ui) fn is_busy(&self) -> bool {
        matches!(self.now, Now::Busy | Now::Asking(..))
    }
    pub(in crate::ui) fn is_back(&self) -> bool {
        matches!(self.now, Now::Back(_))
    }
}

/// A form being filled in.
pub struct Draft {
    form: Form,
    /// Of each field, what it has now.
    values: Vec<Value>,
    stamp: Stamp,
    /// The first field shown.
    from: usize,
    /// It was told that this PDF is signed.
    told: bool,
    /// The option each list with several is on.
    at: Vec<usize>,
}

/// Runs `f` in another thread and gives its answer to the window, also if it fails in a way that
/// was not foreseen.
fn away(em: EventSender, id: u64, f: impl FnOnce() -> Message + Send + 'static, failed: impl FnOnce() -> Message + Send + 'static) {
    std::thread::spawn(move || {
        let m = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| failed());
        em(Event::PdfForm(id, m));
    });
}

fn told(e: &pdf_import::Error) -> String {
    crate::lang::message(&e.to_string()).into_owned()
}

fn read(path: &Path, key: &Key) -> Result<Form, String> {
    let m = std::fs::metadata(path).map_err(ooxml::why_not_read)?;
    if m.len() > pdf_import::MAX_FILE as u64 {
        return Err(told(&pdf_import::Error::TooLarge));
    }
    let b = std::fs::read(path).map_err(ooxml::why_not_read)?;
    forms::read(&b, word(key)).map_err(|e| told(&e))
}

/// Whether a file can be written over: it, and the folder where the new one is made first.
fn writable(path: &Path) -> bool {
    let path = path.canonicalize().unwrap_or(path.to_path_buf());
    if std::fs::metadata(&path).is_ok_and(|m| m.permissions().readonly()) {
        return false;
    }
    can_write(&path) && path.parent().is_none_or(can_write)
}
#[cfg(unix)]
fn can_write(p: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(p) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { return false };
    // SAFETY: a string that ends in zero and lives through the call.
    unsafe { libc::access(p.as_ptr(), libc::W_OK) == 0 }
}
#[cfg(not(unix))]
fn can_write(_: &Path) -> bool {
    true
}

/// The name proposed for the copy of a PDF, that no other file there has.
fn copy_name(path: &Path) -> String {
    let base = trf!("{} relleno", path.file_stem().unwrap_or_default().to_string_lossy());
    let names = std::iter::once(format!("{base}.pdf")).chain((2..1000).map(|n| format!("{base} ({n}).pdf")));
    names.into_iter().find(|n| path.with_file_name(n).symlink_metadata().is_err()).unwrap_or(format!("{base}.pdf"))
}

/// Fills in the PDF and writes it in another file, all at once or not at all.
fn copy(path: &Path, key: &Key, was: Stamp, changes: &[(u32, Value)], to: &Path) -> Result<(), String> {
    let changed = || Err(crate::lang::tr("el archivo ha cambiado mientras se rellenaba").to_string());
    if stamp(path) != was {
        return changed();
    }
    let b = fill(path, key, changes)?;
    if stamp(path) != was {
        return changed();
    }
    ooxml::save_atomic(to, &b).map_err(|e| e.to_string())
}

fn fill(path: &Path, key: &Key, changes: &[(u32, Value)]) -> Result<Vec<u8>, String> {
    let b = std::fs::read(path).map_err(ooxml::why_not_read)?;
    let fonts = std::cell::RefCell::new(render::Fonts::default());
    let shapes = |s: &str, look: pdf_import::field_look::Face| {
        let family = if look.fixed { "Liberation Mono" } else if look.serif { "Liberation Serif" } else { "Liberation Sans" };
        let (w, v) = render::fontwork::text_outline(&mut fonts.borrow_mut(), family, look.bold, look.italic, s)?;
        let mut o = String::new();
        for (points, _) in &v {
            for (i, (x, y)) in points.iter().enumerate() {
                let _ = std::fmt::Write::write_fmt(&mut o, format_args!("{x:.4} {y:.4} {} ", if i == 0 { "m" } else { "l" }));
            }
            o.push_str("h\n");
        }
        Some((w as f64, o))
    };
    forms::fill(&b, word(key), changes, &shapes).map_err(|e| told(&e))
}

impl Draft {
    fn new(mut form: Form, stamp: Stamp) -> Draft {
        form.fields.retain(|f| !f.read_only);
        let values: Vec<_> = form.fields.iter().map(|f| f.value.clone()).collect();
        Draft { at: vec![0; values.len()], form, values, stamp, from: 0, told: false }
    }
    fn shown(&self) -> std::ops::Range<usize> {
        self.from..(self.from + PAGE).min(self.values.len())
    }
    /// The texts of the fields shown, for the controls to type in.
    fn texts(&self) -> Vec<(u8, String)> {
        self.shown().filter_map(|i| Some((FIRST + (i - self.from) as u8, self.typed(i)?))).collect()
    }
    /// The text of a field that is typed.
    fn typed(&self, i: usize) -> Option<String> {
        match (&self.form.fields[i].kind, &self.values[i]) {
            (Kind::Text { .. } | Kind::List { free: true, .. }, Value::Text(s)) => Some(s.clone()),
            (Kind::List { free: true, options, .. }, Value::Chosen(c)) => Some(c.first().map(|k| options[*k].clone()).unwrap_or_default()),
            _ => None,
        }
    }
    /// Takes what was typed in the fields shown.
    fn take(&mut self, d: &Dialog) {
        for i in self.shown() {
            let Some(was) = self.typed(i) else { continue };
            let now = d.text(FIRST + (i - self.from) as u8);
            if now == was {
                continue;
            }
            self.values[i] = match &self.form.fields[i].kind {
                Kind::List { options, .. } => match options.iter().position(|o| o == now) {
                    Some(k) => Value::Chosen(vec![k]),
                    None if now.is_empty() => Value::Chosen(vec![]),
                    None => Value::Text(now.to_string()),
                },
                _ => Value::Text(now.to_string()),
            };
        }
    }
    fn go(&mut self, d: &mut Dialog, from: usize) {
        self.from = from / PAGE * PAGE;
        for (k, s) in self.texts() {
            d.set(k, &s);
        }
    }
    /// Puts what was typed the last time.
    fn put(&mut self, last: &[(u32, Value)]) {
        for (id, v) in last {
            let Some(i) = self.form.fields.iter().position(|f| f.id == *id) else { continue };
            let fits = match (&self.form.fields[i].kind, v) {
                (Kind::Check, Value::On(_)) | (Kind::Text { .. } | Kind::List { free: true, .. }, Value::Text(_)) => true,
                (Kind::List { options, .. } | Kind::Radio { options, .. }, Value::Chosen(c)) => c.iter().all(|k| *k < options.len()),
                _ => false,
            };
            if fits {
                self.values[i] = v.clone();
            }
        }
    }
    /// What is to be saved, or what is wrong with it.
    fn check(&mut self, d: &mut Dialog) -> Result<Changes, String> {
        self.take(d);
        // Dates are written as their field says, as the scripts of the form would do.
        for (f, v) in self.form.fields.iter().zip(&mut self.values).filter(|(f, v)| f.value != **v) {
            if let (Some(p), Value::Text(s)) = (&f.date, v) {
                *s = forms::dated(p, s).unwrap_or_else(|| std::mem::take(s));
            }
        }
        for (k, s) in self.texts() {
            if d.text(k) != s {
                d.set(k, &s);
            }
        }
        let changes = self.changes();
        if changes.is_empty() {
            return Err("No hay nada que guardar: los campos están como en el PDF".into());
        }
        if let Some((i, s)) = self.wrong() {
            self.go(d, i);
            d.focus = FIRST + (i - self.from) as u8;
            return Err(s);
        }
        if self.form.signed && !self.told {
            self.told = true;
            return Err("El PDF está firmado y las firmas pueden dejar de valer. Guarda otra vez para cambiarlo de todos modos.".into());
        }
        Ok(changes)
    }
    fn changes(&self) -> Changes {
        self.form.fields.iter().zip(&self.values).filter(|(f, v)| f.value != **v).map(|(f, v)| (f.id, v.clone())).collect()
    }
    /// The first field with a text that is too long or is not a date, and why.
    fn wrong(&self) -> Option<(usize, String)> {
        self.form.fields.iter().zip(&self.values).enumerate().find_map(|(i, (f, v))| match (&f.kind, v) {
            (Kind::Text { most: Some(m), .. }, Value::Text(s)) if *v != f.value && s.chars().count() > *m => Some((i, trf!("«{}» admite {} caracteres como mucho", f.label, m))),
            (_, Value::Text(s)) if *v != f.value && !s.trim().is_empty() => {
                let p = f.date.as_deref().filter(|p| forms::dated(p, s).is_none())?;
                Some((i, trf!("«{}» es una fecha: escríbela como {}", f.label, forms::dated(p, "2026-12-31")?)))
            }
            _ => None,
        })
    }
}

struct Fill {
    id: u64,
    title: String,
    draft: Option<Box<Draft>>,
    /// The PDF itself can be written.
    here: bool,
}
impl Fill {
    /// The tab, if what was typed can still go with its file.
    fn tab<'a>(&self, app: &'a mut App) -> Result<&'a mut Tab, String> {
        let was = self.draft.as_ref().and_then(|a| a.stamp);
        let p = app.tabs.iter_mut().find(|p| p.id == self.id).ok_or("La pestaña ya no está abierta")?;
        if p.filling.is_busy() {
            return Err("Espera a que acabe de guardarse el formulario".into());
        }
        if p.is_modified() || stamp(&p.path) != was {
            return Err("El archivo ha cambiado: vuelve a abrirlo antes de rellenarlo".into());
        }
        Ok(p)
    }
    /// Saves in the PDF itself.
    fn save_here(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let Some(a) = &mut self.draft else { return Ok(()) };
        let changes = a.check(d)?;
        let em = app.sender.clone();
        let p = self.tab(app)?;
        let (path, key) = (p.path.clone(), p.password.clone());
        let Some(draft) = self.draft.take() else { return Ok(()) };
        write_away(p, em, draft, move || fill(&path, &key, &changes), Message::Filled);
        Ok(())
    }
}

/// Writes the form of a tab in another thread, with what was typed at hand: it comes back if it
/// cannot be saved.
fn write_away<T: 'static>(p: &mut Tab, em: EventSender, draft: Box<Draft>, f: impl FnOnce() -> Result<T, String> + Send + 'static, done: fn(Result<T, String>, Box<Draft>) -> Message) {
    p.note = Some("Guardando el formulario…".into());
    p.filling.now = Now::Busy;
    let draft = std::sync::Arc::new(std::sync::Mutex::new(Some(draft)));
    let again = draft.clone();
    let back = |d: &std::sync::Mutex<Option<Box<Draft>>>| d.lock().unwrap_or_else(|e| e.into_inner()).take();
    let ok = move || {
        let r = f();
        done(r, back(&draft).expect("only taken once"))
    };
    let failed = move || done(Err(crate::lang::tr("El formulario tiene algo que RustyOffice no sabe leer").to_string()), back(&again).expect("not taken by what failed"));
    away(em, p.id, ok, failed);
}

fn name(f: &Field) -> String {
    format!("{}{}", if f.label.is_empty() { crate::lang::tr("Campo sin nombre") } else { &f.label }, if f.required { " *" } else { "" })
}

impl Content for Fill {
    fn title(&self) -> String {
        trf!("Rellenar «{}»", self.title)
    }
    fn width(&self) -> f32 {
        WIDTH + 40.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Guardar una copia…")
    }
    fn second_button(&self) -> Option<(&'static str, u8)> {
        self.here.then_some(("Guardar en este PDF", HERE))
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let Some(a) = &self.draft else { return vec![] };
        let mut v = vec![];
        for i in a.shown() {
            let (f, k) = (&a.form.fields[i], (i - a.from) as u8);
            let (id, second) = (FIRST + k, SECOND + k);
            let label = Control::Label(name(f));
            // What can be left without choosing has a first entry for that.
            let list = |options: &[String], c: &[usize], none: bool| {
                let none = none || c.is_empty();
                let v: Vec<String> = none.then(|| "—".to_string()).into_iter().chain(options.iter().cloned()).collect();
                let selected = c.first().map_or(0, |k| k + none as usize);
                (v, selected)
            };
            match (&f.kind, &a.values[i]) {
                (Kind::Check, x) => v.push(vec![Control::Checkbox { id, text: name(f), on: *x == Value::On(true) }]),
                (Kind::Text { password: true, .. }, _) => v.extend([vec![label], vec![Control::Key { id, width: WIDTH }]]),
                (Kind::Text { lines: true, .. }, _) => v.extend([vec![label], vec![Control::Lines { id, width: WIDTH, rows: LINES }]]),
                (Kind::Text { .. }, _) => v.extend([vec![label], vec![Control::TextField { id, width: WIDTH }]]),
                (Kind::List { free: true, options, .. }, x) => {
                    let c = if let Value::Chosen(c) = x { &c[..] } else { &[] };
                    let (options, selected) = list(options, c, true);
                    v.extend([vec![label], vec![Control::TextField { id, width: WIDTH - 208. }, Control::Dropdown { id: second, width: 200., options, selected }]]);
                }
                (Kind::List { several: true, options, .. }, x) => {
                    let c = if let Value::Chosen(c) = x { &c[..] } else { &[] };
                    let marked = options.iter().enumerate().map(|(k, s)| format!("{}{s}", if c.contains(&k) { "✓ " } else { "    " })).collect();
                    v.extend([vec![label], vec![Control::List { id, width: WIDTH - 128., rows: ROWS, options: marked, selected: a.at[i] }, Control::Button { id: second, text: crate::lang::tr("Marcar").to_string() }]]);
                }
                (Kind::List { options, .. }, x) => {
                    let c = if let Value::Chosen(c) = x { &c[..] } else { &[] };
                    let (options, selected) = list(options, c, true);
                    v.extend([vec![label], vec![Control::Dropdown { id, width: WIDTH, options, selected }]]);
                }
                (Kind::Radio { options, none }, x) => {
                    let c = if let Value::Chosen(c) = x { &c[..] } else { &[] };
                    let (options, selected) = list(options, c, *none);
                    v.extend([vec![label], vec![Control::Dropdown { id, width: WIDTH, options, selected }]]);
                }
            }
        }
        let n = a.values.len();
        if n > PAGE {
            let r = a.shown();
            v.push(vec![Control::Button { id: PREVIOUS, text: crate::lang::tr("Anteriores").to_string() }, Control::Button { id: NEXT, text: crate::lang::tr("Siguientes").to_string() }, Control::Muted(trf!("Campos {} a {} de {}", r.start + 1, r.end, n))]);
        }
        if a.form.fields.iter().any(|f| f.required) {
            v.push(vec![Control::Muted("* Hay que rellenarlo".into())]);
        }
        if a.form.scripts {
            v.push(vec![Control::Muted("Este formulario calcula o revisa algunos campos con programas, que RustyOffice no ejecuta: comprueba tú esos valores.".into())]);
        }
        if a.form.skipped > 0 {
            v.push(vec![Control::Muted("Tiene campos que no se pueden rellenar aquí: se quedan como están.".into())]);
        }
        if a.form.xfa {
            v.push(vec![Control::Muted("Tiene también un formulario XFA, que se quita al guardar porque se quedaría con los valores de antes.".into())]);
        }
        if !self.here {
            v.push(vec![Control::Muted("Este PDF es de solo lectura o está en una carpeta donde no puedes escribir: se guarda en una copia.".into())]);
        }
        if a.form.signed {
            v.push(vec![Control::Muted("El PDF está firmado: al cambiarlo, las firmas pueden dejar de valer.".into())]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, act: Act) {
        if act == Act::Button(HERE) {
            if self.here {
                d.note = self.save_here(app, d).err();
                d.close = d.note.is_none();
            }
            return;
        }
        let Some(a) = &mut self.draft else { return };
        a.take(d);
        let at = |id: u8, first: u8| (id >= first).then(|| a.from + (id - first) as usize).filter(|i| a.shown().contains(i));
        match act {
            Act::Button(PREVIOUS) if a.from > 0 => {
                let to = a.from - PAGE;
                a.go(d, to);
            }
            Act::Button(NEXT) if a.from + PAGE < a.values.len() => {
                let to = a.from + PAGE;
                a.go(d, to);
            }
            Act::Toggle(id) => {
                if let Some(i) = at(id, FIRST).filter(|i| a.form.fields[*i].kind == Kind::Check) {
                    a.values[i] = Value::On(a.values[i] != Value::On(true));
                }
            }
            Act::Button(id) => {
                if let Some(i) = at(id, SECOND) {
                    if let (Kind::List { several: true, options, .. }, Value::Chosen(c)) = (&a.form.fields[i].kind, &mut a.values[i]) {
                        let k = a.at[i];
                        match c.iter().position(|x| *x == k) {
                            Some(p) => drop(c.remove(p)),
                            None if k < options.len() => c.push(k),
                            None => {}
                        }
                        c.light_sort();
                    }
                }
            }
            Act::Choose(id, k) => {
                let k = k as usize;
                let Some(i) = at(id, SECOND).or_else(|| at(id, FIRST)) else { return };
                let none = match &a.form.fields[i].kind {
                    Kind::List { several: true, .. } => {
                        a.at[i] = k;
                        return;
                    }
                    Kind::Radio { none, .. } => *none || a.values[i] == Value::Chosen(vec![]),
                    Kind::List { .. } => true,
                    _ => return,
                };
                a.values[i] = Value::Chosen(if none && k == 0 { vec![] } else { vec![k - none as usize] });
                if let Some(s) = a.typed(i) {
                    d.set(FIRST + (i - a.from) as u8, &s);
                }
            }
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        let Some(a) = &mut self.draft else { return Ok(()) };
        a.check(d)?;
        let p = self.tab(app)?;
        if let Some(draft) = self.draft.take() {
            p.note = None;
            p.filling.now = Now::Asking(draft, true);
        }
        Ok(())
    }
}

impl App {
    /// Its entry in the File menu.
    pub(in crate::ui) fn form_menu(&self) -> Vec<bar::Choice> {
        match self.tabs.get(self.current) {
            Some(p) if crate::formats::pdf(&p.path) && matches!(p.view, View::Slides(_)) => vec![op("Rellenar el formulario del PDF…", "", Action::PdfForm)],
            _ => vec![],
        }
    }

    /// When a PDF has been read: tells that it can be filled in.
    pub(in crate::ui) fn offer_form(&mut self, i: usize) {
        let p = &mut self.tabs[i];
        if p.note.is_none() && crate::pdf_open::has_form(&p.path) {
            p.note = Some("Este PDF es un formulario: se rellena en Archivo > Rellenar el formulario del PDF…".into());
        }
    }

    pub(in crate::ui) fn open_pdf_form(&mut self) {
        let Some(p) = self.tabs.get(self.current).filter(|p| crate::formats::pdf(&p.path)) else { return };
        if p.filling.is_back() {
            return self.show_unsaved_form(self.current);
        }
        let refuse = if p.filling.is_busy() {
            Some("Espera a que acabe de guardarse el formulario")
        } else if p.is_loading {
            Some("Espera a que termine de leerse")
        } else if p.is_modified() {
            Some("Deshaz los cambios antes de rellenar el formulario: se guarda en el PDF tal como está")
        } else if stamp(&p.path) != p.stamp {
            Some("El archivo ha cambiado: vuelve a abrirlo antes de rellenarlo")
        } else {
            None
        };
        if let Some(s) = refuse {
            self.notify(s);
            return;
        }
        let (path, key, now): (PathBuf, _, _) = (p.path.clone(), p.password.clone(), p.stamp);
        let failed = move || Message::Read(Err(crate::lang::tr("El formulario tiene algo que RustyOffice no sabe leer").to_string()), now);
        away(self.sender.clone(), p.id, move || Message::Read(read(&path, &key), now), failed);
    }

    pub(in crate::ui) fn pdf_form_event(&mut self, id: u64, m: Message) -> Option<WindowCommand> {
        let i = self.tabs.iter().position(|p| p.id == id)?;
        match m {
            Message::Read(Err(e), _) => self.tabs[i].note = Some(trf!("No se puede rellenar: {}", e)),
            // Asked for twice: one is being filled in already.
            Message::Read(Ok(_), _) if !matches!(self.tabs[i].filling.now, Now::No) => {}
            Message::Read(Ok(form), now) => {
                let (locked, forbidden, xfa) = (form.locked, form.forbidden, form.xfa);
                let mut draft = Draft::new(form, now);
                if let Some((_, last)) = self.tabs[i].filling.last.as_ref().filter(|l| l.0.is_some() && l.0 == now) {
                    draft.put(last);
                }
                self.tabs[i].note = if locked {
                    Some("Quien firmó el PDF no permite cambiarlo".into())
                } else if forbidden {
                    Some("Los permisos del PDF no dejan rellenar el formulario".into())
                } else if draft.values.is_empty() && xfa {
                    Some("El formulario del PDF es XFA, que RustyOffice no sabe rellenar".into())
                } else if draft.values.is_empty() {
                    Some("El PDF no tiene campos que rellenar".into())
                } else {
                    self.show_form(i, Box::new(draft));
                    None
                };
            }
            Message::Filled(r, draft) => {
                let p = &mut self.tabs[i];
                p.filling.now = Now::No;
                let written = r.and_then(|b| {
                    // Only over the very file that was read, and only if nothing changed meanwhile.
                    if p.is_modified() || stamp(&p.path) != draft.stamp {
                        return Err(crate::lang::tr("el archivo ha cambiado mientras se rellenaba").to_string());
                    }
                    ooxml::save_atomic(&p.path, &b).map_err(|e| e.to_string())
                });
                p.note = None;
                match written {
                    Ok(()) => {
                        p.filling.last = None;
                        // It may have been all that closing was waiting for.
                        let then = self.print_ended(id, true);
                        if then.is_some() {
                            return then;
                        }
                        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return None };
                        let current = self.current;
                        self.choose(i);
                        self.reload();
                        // The tab has another number now, and a question about it follows it.
                        let new = self.tabs[i].id;
                        if let Some(q) = self.prompt.as_mut().filter(|q| q.de == Some(id)) {
                            q.de = Some(new);
                        }
                        self.choose(current);
                        self.tabs[i].note = Some("Formulario guardado en el PDF".into());
                    }
                    Err(e) => self.form_failed(i, draft, trf!("No se ha guardado: {}", e)),
                }
            }
            Message::Target(to) => {
                let now = std::mem::take(&mut self.tabs[i].filling.now);
                let Now::Asking(draft, _) = now else {
                    self.tabs[i].filling.now = now;
                    return None;
                };
                match to.ok_or(String::new()).and_then(|to| self.copy_target(id, to)) {
                    Ok(to) => {
                        let em = self.sender.clone();
                        let p = &mut self.tabs[i];
                        let (path, key, was, changes) = (p.path.clone(), p.password.clone(), draft.stamp, draft.changes());
                        write_away(p, em, draft, move || copy(&path, &key, was, &changes, &to).map(|_| to), Message::Copied);
                    }
                    Err(e) if e.is_empty() => self.form_failed(i, draft, "El formulario no se ha guardado".into()),
                    Err(e) => self.form_failed(i, draft, trf!("No se ha guardado: {}", e)),
                }
            }
            Message::Copied(Err(e), draft) => self.form_failed(i, draft, trf!("No se ha guardado: {}", e)),
            Message::Copied(Ok(to), draft) => {
                let p = &mut self.tabs[i];
                p.filling = Filling { now: Now::No, last: Some((draft.stamp, draft.changes())) };
                p.note = Some(trf!("Copia guardada en «{}»", to.to_string_lossy()));
                let then = self.print_ended(id, true);
                if then.is_some() {
                    return then;
                }
                // Only asked where it is seen, and never over something else.
                let here = self.tabs.get(self.current).is_some_and(|p| p.id == id);
                if here && self.dialog.is_none() && self.prompt.is_none() && self.menu.is_none() {
                    self.prompt = Some(super::super::file::Prompt {
                        de: None,
                        text: trf!("Se ha guardado «{}»", to.file_name().unwrap_or_default().to_string_lossy()),
                        detail: format!("{}\n{}", trf!("Está en {}", to.parent().unwrap_or(&to).to_string_lossy()), crate::lang::tr("El PDF abierto sigue como estaba.")),
                        buttons: vec![("Abrir", Action::PdfCopy), ("Cerrar", Action::Cancelled)],
                    });
                    self.imp.form_copy = Some(to);
                }
            }
        }
        None
    }

    /// What was typed could not be saved: kept until it is seen, whatever is in front now.
    fn form_failed(&mut self, i: usize, draft: Box<Draft>, why: String) {
        let p = &mut self.tabs[i];
        (p.filling.now, p.note) = (Now::Back(draft), Some(why));
        let id = p.id;
        let closing = self.stay_open(id);
        if self.dialog.is_none() && self.prompt.is_none() && (closing || self.current == i) {
            self.show_unsaved_form(i);
        }
    }

    /// The file for a copy, as it was chosen: a PDF, and none that is open.
    pub(in crate::ui) fn copy_target(&self, id: u64, to: PathBuf) -> Result<PathBuf, String> {
        let mut to = to;
        if !to.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            to.as_mut_os_string().push(".pdf");
            // The question about writing over it was for another name.
            if to.symlink_metadata().is_ok() {
                return Err(trf!("ya existe {}", to.file_name().unwrap_or_default().to_string_lossy()));
            }
        }
        let real = |p: &Path| p.canonicalize().unwrap_or(p.to_path_buf());
        match self.tabs.iter().find(|p| real(&p.path) == real(&to)) {
            Some(p) if p.id == id => Err(crate::lang::tr("una copia va en otro archivo").to_string()),
            Some(_) => Err(crate::lang::tr("ese archivo está abierto en otra pestaña").to_string()),
            None if self.in_another_window(&to) => Err(crate::lang::tr("ese archivo está abierto en otra ventana").to_string()),
            None => Ok(to),
        }
    }

    /// The file chooser for a copy that was asked for in the dialog, once.
    pub(in crate::ui) fn ask_form_copy(&mut self) -> Option<WindowCommand> {
        let p = self.tabs.get_mut(self.current)?;
        let Now::Asking(_, ask @ true) = &mut p.filling.now else { return None };
        *ask = false;
        let folder = p.path.parent().filter(|d| d.is_absolute() && can_write(d)).map(Path::to_path_buf);
        Some(WindowCommand::SaveAs { id: p.id, name: copy_name(&p.path), folder, pdf: false, purpose: SavePurpose::FormCopy })
    }

    pub(in crate::ui) fn open_form_copy(&mut self) {
        if let Some(p) = self.imp.form_copy.take() {
            self.open(p);
        }
    }

    /// Shows again what was typed and could not be saved, with the reason.
    pub(in crate::ui) fn show_unsaved_form(&mut self, i: usize) {
        let Some(p) = self.tabs.get_mut(i) else { return };
        if !p.filling.is_back() {
            return;
        }
        let Now::Back(draft) = std::mem::take(&mut p.filling.now) else { return };
        let why = p.note.take();
        self.show_form(i, draft);
        if let Some(d) = self.dialog.as_mut() {
            d.note = Some(why.unwrap_or_else(|| "El formulario no se ha guardado".into()));
        }
    }

    fn show_form(&mut self, i: usize, draft: Box<Draft>) {
        self.choose(i);
        let p = &self.tabs[i];
        let (texts, focus, here) = (draft.texts(), FIRST, writable(&p.path));
        self.open_dialog(Box::new(Fill { id: p.id, title: p.title.clone(), draft: Some(draft), here }), texts, focus);
    }
}

#[cfg(test)]
#[path = "pdf_form_tests.rs"]
mod tests;
