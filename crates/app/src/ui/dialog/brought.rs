//! Data > From HTML or XML, from a file or from an address, and reading again what was brought. A file
//! is read because the user has just chosen it, or has seen its whole path and accepted it: never because
//! a workbook names it. An address is asked about every time, also the ones typed here.
use super::*;
use crate::file_link::{self, Refusal};
use ::spreadsheet::books::target_of;
use ::spreadsheet::brought::{self, Brought, Choices, Which};
use ::spreadsheet::brought_edit::Link;
use ::spreadsheet::edit::Editor;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;

const LIST: u8 = 1;
const WHERE: u8 = 2;
const KEEP: u8 = 3;
const OVERWRITE: u8 = 4;
const ADDRESS: u8 = 5;
/// Lines of paths asked about at once: all of them have to be seen, and whole.
pub(in super::super) const MAX_LINES: usize = 12;
/// The lines that a path may take, with wide letters and folders that do not fill them.
pub(in super::super) fn lines_of(shown: &str) -> usize {
    shown.chars().count() / 26 + 1
}
/// For reading again all that a workbook has: it may have the same large file a thousand times.
const MAX_TIME: std::time::Duration = std::time::Duration::from_secs(60);
/// Bytes of all the files that are read again at once.
const MAX_BYTES: usize = 4 * brought::MAX_FILE as usize;
/// What is read in less than this does not need to say it.
const SOON: std::time::Duration = std::time::Duration::from_millis(400);
const SAMPLE: (f32, f32) = (408., 11. * 22. + 4.);

/// Where data comes from.
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    /// An address, as `address` leaves it.
    Web(String),
}
impl Source {
    /// The name of the file, or that of the server.
    fn name(&self) -> String {
        match self {
            Source::File(p) => p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            Source::Web(u) => host(u).to_string(),
        }
    }
}
/// Address, most bytes and what stops it.
pub(in super::super) type Fetch = fn(&str, u64, &AtomicBool) -> Result<Vec<u8>, String>;

type Got = Vec<(Link, Result<Brought, String>)>;
/// What another thread has read.
pub enum Read {
    /// A file that was chosen, and what it has.
    File(Source, Arc<Vec<u8>>, Result<Choices, String>),
    /// The cells of what was chosen in it.
    Cells(Result<Brought, String>),
    Again(Got),
    /// The pictures that a document only names, for the dialog that asked about them.
    Pictures(crate::ui::shared::LinkedRead),
    /// The workbooks of some linked charts, for the dialog that asked about them.
    Charts(crate::ui::shared::ChartsRead),
    /// It is taking its time, and goes on.
    Slow,
}
/// Its tab and the number of the job.
pub type Message = (u64, u64, Box<Read>);

#[derive(Default)]
pub(in super::super) struct Bringing {
    num: u64,
    pub(in super::super) busy: Option<u64>,
    /// Stops the job that is being done.
    stop: Arc<AtomicBool>,
    /// The dialog that says that it is reading is there.
    reading: bool,
    /// Targets that can be read in each tab without asking again. The ones that were chosen in the
    /// file dialog have the path that was chosen; the others are checked each time.
    accepted: HashMap<(u64, String), Option<PathBuf>>,
    /// Instead of the network, in the tests.
    pub(in super::super) fetch: Option<Fetch>,
    /// Read again, waiting for whether they go over other cells.
    waiting: Option<(u64, Got)>,
    /// What is being read is all of it, and the pivot tables go after.
    all: bool,
}

/// What is said of the pivot tables computed again, if there was any.
fn pivots_said(p: &::spreadsheet::PivotsAgain) -> Option<String> {
    let done = match p.done {
        0 => None,
        1 => Some(said("Tabla dinámica actualizada")),
        n => Some(trf!("{} tablas dinámicas actualizadas", n)),
    };
    let but = match &p.failed {
        Some(e) => Some(said(e)),
        // Left out, but not without a word.
        None => p.below.then(|| said("Hay filas debajo de los datos de una tabla dinámica que no se cuentan: para incluirlas, actualízala desde su menú")),
    };
    match (done, but) {
        (Some(a), Some(b)) => Some(format!("{a}. {b}")),
        (a, b) => a.or(b),
    }
}
fn said(e: &str) -> String {
    crate::lang::tr(e).to_string()
}
/// The bytes of a file, if it is one and it is not too large.
fn bytes_of(p: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let m = std::fs::metadata(p).map_err(ooxml::why_not_read)?;
    if !m.is_file() {
        return Err(said("No es un archivo"));
    }
    let mut v = vec![];
    std::fs::File::open(p).and_then(|f| f.take(brought::MAX_FILE + 1).read_to_end(&mut v)).map_err(|e| e.to_string())?;
    if v.len() as u64 > brought::MAX_FILE { Err(said("El archivo es demasiado grande")) } else { Ok(v) }
}
fn refused(e: Refusal) -> String {
    said(if e == Refusal::Kind { "No es un archivo HTML ni XML" } else { e.message() })
}
/// What a target of a workbook leads to, whole and as it is going to be read, to be seen before that;
/// or why it is not read.
pub(super) fn seen(target: &str) -> Result<String, String> {
    let s = if is_web(target) {
        address(target).ok().filter(|u| u == target).ok_or_else(|| said("La dirección no es válida"))?
    } else {
        file_link::data_path(target).map_err(refused)?.to_string_lossy().into_owned()
    };
    if lines_of(&s) > MAX_LINES { Err(said("La ruta es demasiado larga para enseñarla entera")) } else { Ok(s) }
}
/// A target that says only the way from the workbook, as LibreOffice writes those of an ODS, whole: from the
/// folder of the workbook, which counts as one more. Nothing is touched. `None`: it is already whole, or leads nowhere.
fn from_folder(target: &str, folder: &Path) -> Option<String> {
    let rest = target.strip_prefix("../")?;
    if !folder.is_absolute() || target.contains(['\\', '?', '#']) {
        return None;
    }
    let (mut folder, mut rest) = (folder, rest);
    while let Some(r) = rest.strip_prefix("../") {
        (folder, rest) = (folder.parent().unwrap_or(folder), r);
    }
    if rest.is_empty() || rest.split('/').any(|s| matches!(s, "" | "." | "..")) {
        return None;
    }
    // The folder has its own way of being written; the rest is already so.
    let one = target_of(&folder.join("x"))?;
    Some(format!("{}{rest}", one.strip_suffix('x')?))
}
/// The end of a target, for a message.
pub(super) fn end_of(target: &str) -> String {
    let s = seen(target).unwrap_or_else(|_| target.to_string());
    let v: Vec<char> = s.rsplit(['/', '\\']).next().unwrap_or_default().chars().map(|c| if file_link::is_hidden_mark(c) { '?' } else { c }).collect();
    v[v.len().saturating_sub(60)..].iter().collect()
}
pub(super) fn is_web(target: &str) -> bool {
    target.get(..6).is_some_and(|t| t.eq_ignore_ascii_case("https:"))
}
fn host(url: &str) -> &str {
    let r = url.strip_prefix("https://").unwrap_or(url);
    &r[..r.find(['/', '?']).unwrap_or(r.len())]
}
/// An address that can be asked for, whole: only `https`, with nothing in it that makes another
/// server be read where the one that is asked is not.
pub(super) fn address(typed: &str) -> Result<String, String> {
    let t = typed.trim();
    let t = t.split('#').next().unwrap_or_default();
    let rest = match t.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("https") => r,
        Some(_) => return Err(said("Solo se leen direcciones que empiezan por https://")),
        None => t,
    };
    let bad = || said("La dirección no es válida");
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (name, port) = rest[..end].split_once(':').map_or((&rest[..end], None), |(n, p)| (n, Some(p)));
    let good_name = !name.is_empty() && !name.starts_with(['-', '.']) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.'));
    if !good_name || port.is_some_and(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit())) {
        return Err(bad());
    }
    let mut url = format!("https://{}", rest[..end].to_ascii_lowercase());
    for c in rest[end..].chars() {
        match c {
            c if c.is_control() || matches!(c, '\\' | '"' | '<' | '>') => return Err(bad()),
            '!'..='~' => url.push(c),
            c => c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| url += &format!("%{b:02X}")),
        }
    }
    Ok(url)
}
/// Downloads it. A slow server does not hold it for longer than `MAX_TIME`.
fn download(f: Fetch, url: &str, stop: &Arc<AtomicBool>) -> Result<Vec<u8>, String> {
    let late = Arc::new(AtomicBool::new(false));
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let (s, l) = (stop.clone(), late.clone());
    std::thread::spawn(move || {
        if wait.recv_timeout(MAX_TIME) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
            l.store(true, Relaxed);
            s.store(true, Relaxed);
        }
    });
    let r = f(url, brought::MAX_FILE, stop);
    drop(done);
    match r {
        Err(_) if late.load(Relaxed) => Err(said("El servidor tarda demasiado")),
        Ok(b) if b.len() as u64 > brought::MAX_FILE => Err(said("El archivo es demasiado grande")),
        r => r,
    }
}
/// Whatever a strange file does, the program goes on.
fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err("no se ha podido leer".into())).map_err(|e| said(&e))
}
/// The file of a target of a workbook, once accepted: by the same path that was shown.
fn checked(target: &str) -> Result<PathBuf, String> {
    file_link::data_path(target).and_then(|p| file_link::check_data(&p)).map_err(refused)
}

/// Which table of the file, and where it goes.
struct Choose {
    from: Source,
    bytes: Arc<Vec<u8>>,
    c: Choices,
    at: usize,
    /// The sheet and the cell it goes to.
    cell: (usize, u32, u32),
    names: Vec<String>,
    apart: bool,
    keep: bool,
    /// A CSV has one sheet, and no place to keep where it comes from.
    csv: bool,
    working: bool,
    cells: Option<Brought>,
}
impl Content for Choose {
    fn title(&self) -> String {
        trf!("Traer datos de {}", self.from.name())
    }
    fn width(&self) -> f32 {
        740.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Traer")
    }
    fn mark(&self, _: u8) -> Option<Act> {
        Some(Act::Accept)
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let now = &self.c.list[self.at];
        let name = match &now.which {
            Which::Rows(p) => p.clone(),
            _ => self.names[self.at].clone(),
        };
        let mut v = vec![
            vec![Control::List { id: LIST, width: 280., rows: 11, options: self.names.clone(), selected: self.at }, Control::Cells(now.sample.clone(), SAMPLE)],
            vec![Control::Muted(format!("{name}: {}", crate::ui::rows_and_columns(now.rows as usize, now.columns as usize)))],
        ];
        if self.c.cut {
            v.push(vec![Control::Muted("El archivo es muy grande: solo se ve una parte.".into())]);
        }
        if !self.csv {
            let here = trf!("En la celda {}", format!("{}{}", ::spreadsheet::letters(self.cell.2), self.cell.1 + 1));
            v.push(vec![Control::Label("Dónde:".into()), Control::Dropdown { id: WHERE, width: 260., options: vec![here, said("En una hoja nueva")], selected: self.apart as usize }]);
            let text = match self.from {
                Source::File(_) => "Guardar en el libro la ruta del archivo, para poder actualizar los datos",
                Source::Web(_) => "Guardar en el libro la dirección, para poder actualizar los datos",
            };
            v.push(vec![Control::Checkbox { id: KEEP, text: text.into(), on: self.keep }]);
        }
        if self.working {
            v.push(vec![Control::Muted("Leyendo…".into())]);
        }
        v
    }
    fn touch(&mut self, app: &mut App, d: &mut Dialog, a: Act) {
        match a {
            Act::Choose(LIST, i) if !self.working => {
                self.at = (i as usize).min(self.c.list.len() - 1);
                self.cells = None;
            }
            Act::Choose(WHERE, i) => self.apart = i == 1,
            Act::Toggle(KEEP) => self.keep = !self.keep,
            // The answer to what `put` asks.
            Act::Button(OVERWRITE) => self.put(app, d, true),
            _ => {}
        }
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if self.working {
            return Err(String::new());
        }
        if self.cells.is_some() {
            self.put(app, d, false);
        } else {
            let (b, w) = (self.bytes.clone(), self.c.list[self.at].which.clone());
            app.read_apart(d.tab, move |_| Read::Cells(guarded(|| brought::extract(&b, &w))))?;
            self.working = true;
        }
        if d.close { Ok(()) } else { Err(d.note.take().unwrap_or_default()) }
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        if self.working {
            app.stop_reading();
        }
    }
    fn receive(&mut self, app: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        let Ok(x) = x.downcast::<Result<Brought, String>>() else { return };
        self.working = false;
        match *x {
            Ok(b) => {
                self.cells = Some(b);
                self.put(app, d, false);
            }
            Err(e) => d.note = Some(e),
        }
    }
}
impl Choose {
    /// Writes the cells; if something is under them, it asks before (`sure`: it already did).
    fn put(&mut self, app: &mut App, d: &mut Dialog, sure: bool) {
        let Some(b) = self.cells.take() else { return };
        let (i, f, c) = self.cell;
        if !self.apart && !sure && app.sheet_view().is_some_and(|v| Editor::brought_over(&v.workbook, i, (f, c), &b, None)) {
            self.cells = Some(b);
            app.prompt = Some(super::super::file::Prompt {
                de: Some(d.tab),
                text: "¿Sobrescribir las celdas que ya están escritas?".into(),
                detail: "Los datos que se traen no caben sin escribir encima de otros.".into(),
                buttons: vec![("Sobrescribir", Action::Dialog(Act::Button(OVERWRITE))), ("Cancelar", Action::Cancelled)],
            });
            return;
        }
        let which = self.c.list[self.at].which.clone();
        let target = match &self.from {
            Source::File(p) => target_of(p),
            Source::Web(u) => Some(u.clone()),
        };
        let target = target.filter(|_| self.keep && !self.csv);
        let from = target.as_deref().map(|t| (t, &which));
        let title = Some(&self.c.list[self.at].name).filter(|n| !n.is_empty() && !matches!(which, Which::Rows(_))).cloned();
        let title = title.unwrap_or_else(|| match &self.from {
            Source::File(p) => p.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            Source::Web(u) => host(u).to_string(),
        });
        let done = app.dialog_edit(|e, v| {
            if self.apart {
                e.put_brought_apart(&mut v.workbook, i, &title, &b, from)
            } else {
                e.put_brought(&mut v.workbook, i, (f, c), &b, from).map(|r| (i, r))
            }
        });
        match done {
            Ok((n, r)) => {
                if self.apart {
                    app.go_to_new_sheet(n);
                }
                if let Some(v) = app.sheet_view() {
                    v.choose(r);
                }
                if let Some(t) = target {
                    if let Source::File(p) = &self.from {
                        app.brought.accepted.insert((d.tab, t), Some(p.clone()));
                    }
                } else if self.keep && !self.csv {
                    app.notify("Los datos están en la hoja, pero no se podrán actualizar: el archivo está en otro equipo de la red");
                }
                if b.cut {
                    app.notify("El archivo es muy grande: solo se ha traído una parte");
                }
                d.close = true;
            }
            Err(e) => {
                self.cells = Some(b);
                d.note = Some(e);
            }
        }
    }
}

/// Asks for the address of a page or an XML.
struct Address {
    working: bool,
}
impl Content for Address {
    fn title(&self) -> String {
        "Traer datos de una dirección web".into()
    }
    fn width(&self) -> f32 {
        560.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Descargar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![
            vec![Control::Label("Dirección:".into())],
            vec![Control::TextField { id: ADDRESS, width: 520. }],
            vec![Control::Muted(if self.working { "Descargando…" } else { "Se descarga una sola vez, ahora. Después solo cuando lo pidas y lo aceptes." }.into())],
        ]
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        if self.working {
            return Err(String::new());
        }
        let url = address(d.text(ADDRESS))?;
        let f = app.brought.fetch.unwrap_or(crate::outside::download);
        app.read_source(d.tab, Source::Web(url), f)?;
        self.working = true;
        Err(String::new())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        if self.working {
            app.stop_reading();
        }
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        if let Ok(e) = x.downcast::<String>() {
            self.working = false;
            d.note = Some(*e);
        }
    }
}

/// Something is being read, and it takes its time.
struct Reading;
/// It has been read.
struct Done;
/// It is in the sheet, with what is said of it, and if all went well.
pub(super) struct Refreshed(pub String, pub bool);
impl Content for Reading {
    fn title(&self) -> String {
        "Leyendo…".into()
    }
    fn button(&self) -> Option<&'static str> {
        None
    }
    fn close_button(&self) -> &'static str {
        "Cancelar"
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        vec![vec![Control::Muted("Los datos todavía se están leyendo. Si cancelas, la hoja se queda como está.".into())]]
    }
    fn accept(&mut self, app: &mut App, _: &mut Dialog) -> Result<(), String> {
        app.stop_reading();
        Ok(())
    }
    fn cancel(&mut self, app: &mut App, _: &mut Dialog) {
        app.stop_reading();
    }
    fn receive(&mut self, _: &mut App, d: &mut Dialog, x: Box<dyn std::any::Any>) {
        d.close |= x.is::<Done>();
    }
}

/// The files that a workbook asks for, before reading them.
struct Accept {
    /// Targets, and how they are seen.
    list: Vec<(String, String)>,
    more: usize,
    /// The cells they are for. `None`: all of those of the workbook.
    only: Option<Vec<Link>>,
}
impl Content for Accept {
    fn title(&self) -> String {
        "Actualizar los datos traídos".into()
    }
    fn width(&self) -> f32 {
        620.
    }
    fn button(&self) -> Option<&'static str> {
        Some("Leer y actualizar")
    }
    fn rows(&self, _: &Dialog) -> Vec<Vec<Control>> {
        let mut v = vec![];
        for (web, says) in [(false, "Este libro va a leer estos archivos:"), (true, "Se van a descargar estas direcciones de internet:")] {
            let mut some = self.list.iter().filter(|x| is_web(&x.0) == web).peekable();
            if some.peek().is_some() {
                v.push(vec![Control::Muted(says.into())]);
                v.extend(some.map(|x| vec![Control::Text(x.1.clone())]));
            }
        }
        if self.more > 0 {
            v.push(vec![Control::Muted(trf!("Después se preguntará por {} más.", self.more))]);
        }
        v.push(vec![Control::Muted("Acepta solo si lo reconoces y te fías del libro.".into())]);
        v
    }
    fn accept(&mut self, app: &mut App, d: &mut Dialog) -> Result<(), String> {
        for (t, _) in &self.list {
            app.brought.accepted.insert((d.tab, t.clone()), None);
        }
        let links = self.only.clone().unwrap_or_else(|| app.brought_links().0);
        let next = app.not_accepted(&links);
        if !next.is_empty() {
            *self = Accept::of(next, self.only.take());
            return Err(String::new());
        }
        app.read_again(links, self.only.is_none())
    }
}
impl Accept {
    fn of(v: Vec<(String, String)>, only: Option<Vec<Link>>) -> Accept {
        let all = v.len();
        let mut left = MAX_LINES;
        let list = v.into_iter().map_while(|(t, s)| {
            left = left.checked_sub(lines_of(&s))?;
            Some((t, s))
        });
        let list: Vec<_> = list.collect();
        Accept { more: all - list.len(), list, only }
    }
}

impl App {
    /// Data > From HTML or XML: asks for the file.
    pub(in super::super) fn request_data(&mut self) -> Option<WindowCommand> {
        if !self.confirm_cell(0, 0) {
            return None;
        }
        self.sheet_view()?;
        if !self.can_edit() {
            self.notify(conditional::note(self));
            return None;
        }
        Some(WindowCommand::Files(self.tabs.get(self.current)?.id, FilesFor::Data))
    }
    /// Data > From a web address.
    pub(in super::super) fn request_address(&mut self) {
        if !self.confirm_cell(0, 0) || self.sheet_view().is_none() {
            return;
        }
        if !self.can_edit() {
            return self.notify(conditional::note(self));
        }
        self.open_dialog(Box::new(Address { working: false }), vec![(ADDRESS, "https://".into())], ADDRESS);
    }
    /// Leaves what is being read: what comes of it is not for anybody.
    pub(in super::super) fn stop_reading(&mut self) {
        let b = &mut self.brought;
        b.stop.store(true, Relaxed);
        b.num += 1;
        (b.busy, b.reading) = (None, false);
    }
    /// Does a job in another thread, one at a time. What it is given stops it.
    pub(in super::super) fn read_apart(&mut self, tab: u64, job: impl FnOnce(&Arc<AtomicBool>) -> Read + Send + 'static) -> Result<(), String> {
        if self.brought.busy.is_some() {
            return Err("Ya se está leyendo otro archivo".into());
        }
        self.brought.num += 1;
        let (num, em) = (self.brought.num, self.sender.clone());
        let stop = Arc::new(AtomicBool::new(false));
        self.brought.stop = stop.clone();
        let (done, wait) = std::sync::mpsc::channel::<()>();
        let slow = em.clone();
        std::thread::spawn(move || {
            if wait.recv_timeout(SOON) == Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                slow(Event::Brought((tab, num, Box::new(Read::Slow))));
            }
        });
        let thread = move || {
            let r = job(&stop);
            drop(done);
            em(Event::Brought((tab, num, Box::new(r))));
            crate::platform::release_memory();
        };
        std::thread::Builder::new().name("datos".into()).stack_size(16 << 20).spawn(thread).map_err(|_| "no se ha podido empezar")?;
        self.brought.busy = Some(tab);
        Ok(())
    }
    /// The file that was chosen.
    pub(in super::super) fn read_data(&mut self, id: u64, path: PathBuf) {
        if let Err(e) = self.read_source(id, Source::File(path), crate::outside::download) {
            self.notify(e);
        }
    }
    fn read_source(&mut self, id: u64, from: Source, fetch: Fetch) -> Result<(), String> {
        let job = move |stop: &Arc<AtomicBool>| {
            let r = guarded(|| {
                let b = match &from {
                    Source::File(p) => bytes_of(p)?,
                    Source::Web(u) => download(fetch, u, stop)?,
                };
                let c = brought::choices(&b)?;
                Ok((b, c))
            });
            let (b, c) = r.map_or_else(|e| (vec![], Err(e)), |(b, c)| (b, Ok(c)));
            Read::File(from, Arc::new(b), c)
        };
        self.read_apart(id, job)
    }
    fn choose_data(&mut self, from: Source, bytes: Arc<Vec<u8>>, c: Choices) {
        let csv = self.tabs.get(self.current).and_then(|t| t.editor.as_ref()).is_some_and(|e| e.is_csv());
        let Some((i, _, (f, col))) = self.active() else { return };
        let names = c.list.iter().enumerate().map(|(n, x)| match &x.which {
            // The last ones tell them apart: the beginning is the same for all.
            Which::Rows(p) => {
                let v: Vec<&str> = p.trim_start_matches('/').split('/').collect();
                v[v.len().saturating_sub(2)..].join(" / ")
            }
            _ if !x.name.is_empty() => x.name.clone(),
            _ => trf!("Tabla {}", n + 1),
        });
        let names = names.collect();
        let at = c.best.min(c.list.len().saturating_sub(1));
        // Over what is written, a new sheet is what is wanted more often.
        let apart = !csv && self.sheet_view().and_then(|v| v.sheet().map(|h| h.num_cells() > 0)).unwrap_or(false);
        self.open_dialog(Box::new(Choose { from, bytes, c, at, cell: (i, f, col), names, apart, keep: true, csv, working: false, cells: None }), vec![], LIST);
    }

    pub(super) fn brought_links(&mut self) -> (Vec<Link>, usize) {
        let Some(Tab { view: View::Sheet(v), editor: Some(e), path, .. }) = self.tabs.get_mut(self.current) else { return (vec![], 0) };
        let (mut v, others) = e.brought(&v.workbook);
        if let Some(folder) = path.parent().filter(|_| v.iter().any(|k| k.target.starts_with("../"))) {
            for k in &mut v {
                if let Some(t) = from_folder(&k.target, folder) {
                    k.target = t;
                }
            }
        }
        (v, others)
    }
    /// The targets of those that nobody has accepted in this tab, and how they are seen. What cannot be
    /// read, or seen whole, is not even asked about; and addresses are asked about each time.
    fn not_accepted(&self, links: &[Link]) -> Vec<(String, String)> {
        let tab = self.current_tab();
        let mut once = HashSet::new();
        links.iter().map(|k| k.target.clone()).filter(|t| !self.brought.accepted.contains_key(&(tab, t.clone())) && once.insert(t.clone())).filter_map(|t| seen(&t).ok().map(|s| (t, s))).collect()
    }
    /// A path that has just been chosen in the file dialog: it is read without asking again.
    pub(super) fn brought_accepted(&mut self, tab: u64, target: String, path: PathBuf) {
        self.brought.accepted.insert((tab, target), Some(path));
    }
    /// Reads some of them again, or gives what has to be accepted before.
    pub(super) fn refresh_some(&mut self, links: Vec<Link>) -> Result<Option<Dialog>, String> {
        if !self.can_edit() {
            return Err(conditional::note(self));
        }
        let ask = self.not_accepted(&links);
        if ask.is_empty() {
            return self.read_again(links, false).map(|()| None);
        }
        Ok(Some(Dialog::new(self.current_tab(), Box::new(Accept::of(ask, Some(links))), vec![], CANCEL)))
    }
    /// Data > Refresh All. With `over`, the answer to whether it goes over other cells.
    pub(in super::super) fn refresh_data(&mut self, over: bool) {
        if over {
            let Some((tab, v)) = self.brought.waiting.take() else { return };
            return self.put_again(tab, v, true);
        }
        if !self.confirm_cell(0, 0) || self.sheet_view().is_none() {
            return;
        }
        if !self.can_edit() {
            return self.notify(conditional::note(self));
        }
        let (links, others) = self.brought_links();
        if links.is_empty() {
            // Most workbooks have nothing from outside, and what is refreshed are their pivot tables.
            if self.sheet_view().is_some_and(|v| ::spreadsheet::census::Census::whole(&v.workbook).pivots > 0) {
                match self.dialog_edit(|e, v| Ok(e.refresh_pivots(&mut v.workbook))) {
                    Ok(p) => self.notify(pivots_said(&p).unwrap_or_default()),
                    Err(e) => self.notify(e),
                }
                return;
            }
            return self.notify(if others > 0 { "Los datos externos de este libro son de un tipo que RustyCalc no sabe actualizar: se conservan como están" } else { "No hay datos traídos de un archivo HTML o XML" });
        }
        let ask = self.not_accepted(&links);
        if !ask.is_empty() {
            return self.open_dialog(Box::new(Accept::of(ask, None)), vec![], CANCEL);
        }
        if let Err(e) = self.read_again(links, true) {
            self.notify(e);
        }
    }
    /// Reads them in another thread: each file once.
    fn read_again(&mut self, links: Vec<Link>, all: bool) -> Result<(), String> {
        self.brought.all = all;
        let tab = self.current_tab();
        // Only what has been accepted, whatever the workbook says.
        let from: Vec<_> = links.into_iter().map(|k| (self.brought.accepted.get(&(tab, k.target.clone())).cloned(), k)).collect();
        // An address is accepted only for this time.
        self.brought.accepted.retain(|(_, t), _| !is_web(t));
        let fetch = self.brought.fetch.unwrap_or(crate::outside::download);
        let job = move |stop: &Arc<AtomicBool>| {
            let mut files: HashMap<String, Result<Arc<Vec<u8>>, String>> = HashMap::new();
            // Cells, their text and the files, all of them together.
            let (mut cells, mut text, mut bytes) = (::spreadsheet::edit::MAX_CELLS as usize, brought::MAX_TOTAL, MAX_BYTES);
            let much = || said("Son demasiados datos de una vez");
            let mut full = false;
            let since = std::time::Instant::now();
            let got = from.into_iter().map(|(chosen, k)| {
                let Some(chosen) = chosen else {
                    let why = seen(&k.target).err().unwrap_or_else(|| said("El libro ha cambiado mientras se leía"));
                    return (k, Err(why));
                };
                if full || stop.load(Relaxed) {
                    return (k, Err(much()));
                }
                if since.elapsed() > MAX_TIME {
                    return (k, Err(said("Se tarda demasiado en leer todos los archivos")));
                }
                let b = files.entry(k.target.clone()).or_insert_with(|| guarded(|| {
                    // As it was seen, or not at all.
                    let b = if is_web(&k.target) { download(fetch, &seen(&k.target)?, stop)? } else { bytes_of(&chosen.map_or_else(|| checked(&k.target), Ok)?)? };
                    bytes = bytes.checked_sub(b.len()).ok_or_else(much)?;
                    Ok(Arc::new(b))
                })).clone();
                let r = b.and_then(|b| guarded(|| brought::extract(&b, &k.which))).and_then(|b| {
                    let (f, c) = b.size();
                    match (cells.checked_sub(f * c), text.checked_sub(b.bytes())) {
                        (Some(n), Some(t)) => (cells, text) = (n, t),
                        _ => {
                            full = true;
                            return Err(much());
                        }
                    }
                    Ok(b)
                });
                (k, r)
            });
            Read::Again(got.collect())
        };
        self.read_apart(tab, job)
    }
    pub(in super::super) fn brought_event(&mut self, (tab, num, r): Message) {
        if num != self.brought.num {
            return;
        }
        let at = self.tabs.iter().position(|p| p.id == tab);
        if matches!(*r, Read::Slow) {
            // The others have their own button to leave it.
            if at == Some(self.current) && self.dialog.is_none() && self.prompt.is_none() {
                self.open_dialog(Box::new(Reading), vec![], CANCEL);
                self.brought.reading = true;
            }
            return;
        }
        self.brought.busy = None;
        if std::mem::take(&mut self.brought.reading) {
            self.give_dialog(tab, Box::new(Done));
        }
        let Some(i) = at else { return };
        match *r {
            Read::Slow => {}
            // Its dialog was closed while it was coming.
            Read::File(Source::Web(_), ..) if self.dialog.is_none() => {}
            Read::File(from, b, Ok(c)) => {
                self.choose(i);
                if self.sheet_view().is_some() {
                    self.choose_data(from, b, c);
                }
            }
            // Its dialog is still there, with the address as it was typed.
            Read::File(Source::Web(_), _, Err(e)) if self.dialog.as_ref().is_some_and(|d| d.tab == tab) => self.give_dialog(tab, Box::new(e)),
            Read::File(from, _, Err(e)) => {
                let name = from.name();
                self.tabs[i].note = Some(trf!("No se ha podido leer «{}»: {}", name, e));
            }
            Read::Cells(r) => {
                let here = std::mem::replace(&mut self.current, i);
                self.give_dialog(tab, Box::new(r));
                self.current = here;
            }
            Read::Pictures(r) => {
                let here = std::mem::replace(&mut self.current, i);
                self.give_dialog(tab, Box::new(r));
                self.current = here;
            }
            Read::Charts(r) => {
                let here = std::mem::replace(&mut self.current, i);
                self.give_dialog(tab, Box::new(r));
                self.current = here;
            }
            Read::Again(v) => self.put_again(tab, v, false),
        }
    }
    /// Puts what has been read again in its place, as one step; if other cells are in the way, it asks.
    fn put_again(&mut self, tab: u64, v: Got, sure: bool) {
        let Some(i) = self.tabs.iter().position(|p| p.id == tab) else { return };
        let here = std::mem::replace(&mut self.current, i);
        let Some(l) = self.sheet_view().map(|v| &v.workbook) else {
            self.current = here;
            return;
        };
        let over: Vec<String> = v
            .iter()
            .filter(|(k, r)| r.as_ref().is_ok_and(|b| Editor::brought_over(l, k.sheet, (k.range.f0, k.range.c0), b, Some(k.range))))
            .map(|(k, _)| format!("{}!{}", l.sheets.get(k.sheet).map_or("", |h| &h.name), ::spreadsheet::r1c1::cells(k.range)))
            .collect();
        if !over.is_empty() && !sure {
            self.prompt = Some(super::super::file::Prompt {
                de: Some(tab),
                text: "¿Sobrescribir las celdas que hay al lado?".into(),
                detail: trf!("Los datos traídos a {} ocupan ahora más, y al lado hay otras celdas escritas.", over.iter().take(3).cloned().collect::<Vec<_>>().join(", ")),
                buttons: vec![("Sobrescribir", Action::Data(super::super::data::DataAction::RefreshAll(true))), ("Cancelar", Action::Cancelled)],
            });
            self.brought.waiting = Some((tab, v));
            self.current = here;
            return;
        }
        let (mut good, mut failed) = (vec![], vec![]);
        for (k, r) in v {
            match r {
                Ok(b) => good.push((k, b)),
                Err(e) => {
                    failed.push(trf!("No se ha podido leer «{}»: {}", end_of(&k.target), e));
                }
            }
        }
        let cut = good.iter().any(|x| x.1.cut);
        let n = good.len();
        // The pivot tables may be of what has just come: after it, and in the same step.
        let mut pivots = None;
        if n > 0 || self.brought.all {
            let all = self.brought.all;
            let r = self.dialog_edit(|e, v| {
                if n > 0 {
                    e.refresh_brought(&mut v.workbook, &good)?;
                }
                pivots = all.then(|| e.refresh_pivots(&mut v.workbook));
                Ok(())
            });
            if let Err(e) = r {
                failed.push(said(&e));
            }
        }
        let t = match failed.first() {
            Some(e) if failed.len() == 1 => e.clone(),
            Some(e) => format!("{} ({})", e, trf!("y {} más", failed.len() - 1)),
            None if cut => said("El archivo es muy grande: solo se ha traído una parte"),
            None if n == 1 => said("1 tabla actualizada"),
            None => trf!("{} tablas actualizadas", n),
        };
        let t = match pivots.as_ref().and_then(pivots_said) {
            Some(p) => format!("{t}. {p}"),
            None => t,
        };
        self.tabs[i].note = Some(t.clone());
        self.give_dialog(tab, Box::new(Refreshed(t, failed.is_empty() && !cut && pivots.is_none_or(|p| p.failed.is_none() && !p.below))));
        self.current = here;
    }

    /// The first cells of a table: each column as wide as it needs, while there is room.
    pub(super) fn paint_cells(&mut self, o: &mut Vec<Command>, v: &[Vec<String>], [x, y, w, h]: Rect, t: &Theme) {
        const ROW: f32 = 22.;
        o.push(Command::Rect { x, y, w, h, color: t.field });
        o.push(Command::Clip { x, y, w, h });
        let columns = v.iter().map(Vec::len).max().unwrap_or(0);
        let mut left = x;
        for c in 0..columns {
            if left > x + w {
                break;
            }
            let most = v.iter().filter_map(|r| r.get(c)).map(|s| s.chars().count()).max().unwrap_or(0);
            let cw = (most as f32 * 7. + 14.).clamp(44., 200.);
            for (i, s) in v.iter().enumerate().filter_map(|(i, r)| Some((i, r.get(c)?))) {
                self.raw_clipped(o, s, left + 6., y + (i as f32 + 0.5) * ROW, cw - 10., 12., t.text);
            }
            left += cw;
            o.push(Command::Rect { x: left, y, w: 1., h: v.len() as f32 * ROW, color: t.line });
        }
        for i in 1..=v.len() {
            o.push(Command::Rect { x, y: y + i as f32 * ROW, w: left.min(x + w) - x, h: 1., color: t.line });
        }
        o.push(Command::EndClip);
        o.extend(render::frame(x, y, w, h, 1., t.line));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn targets_from_the_folder_of_the_workbook() {
        let f = |t: &str| from_folder(t, Path::new("/home/a b/docs"));
        assert_eq!(f("../x%20y.html").as_deref(), Some("file:///home/a%20b/docs/x%20y.html"));
        assert_eq!(f("../../sub/x.html").as_deref(), Some("file:///home/a%20b/sub/x.html"));
        assert_eq!(f("../../../../../../x.html").as_deref(), Some("file:///x.html"));
        for bad in ["x.html", "file:///x", "../", "../a/../b", "../a//b", "..\\x", "../x?y", "https://a"] {
            assert_eq!(f(bad), None, "{bad}");
        }
        assert_eq!(from_folder("../x", Path::new("")), None);
    }
}
