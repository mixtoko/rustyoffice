//! Compare or combine the open document with another version of it. The other file is read and
//! compared on another thread; what comes back is one step with tracked changes.
use super::*;
use document::compare::{self, Patch, Report, Task};

pub enum Message {
    /// File chosen for a tab.
    Chosen(u64, Task, PathBuf),
    Done { tab: u64, num: u64, name: String, task: Task, r: Result<Patch, String> },
}
/// Comparison in progress: its number, to ignore the ones that are no longer wanted.
#[derive(Default)]
pub(super) struct Comparing {
    num: u64,
    running: bool,
    /// The linked section that what is being read is for.
    section: Option<String>,
    /// What the section that is being changed is linked to has to be brought too.
    pub(super) bring: bool,
}
const MAX_FILE: u64 = 500 << 20;

fn name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

fn read_and_compare(path: &Path, s: compare::Snapshot, task: Task) -> Result<Patch, String> {
    let m = std::fs::metadata(path).map_err(|_| trf!("No se encuentra {}", name(path)))?;
    if !m.is_file() || m.len() > MAX_FILE {
        return Err(trf!("No se puede leer {}", name(path)));
    }
    if class(path) != Class::Word {
        return Err(trf!("{} no es un documento de texto", name(path)));
    }
    let q = crate::formats::package(path).map_err(|e| match crate::encrypted::prompt(&e) {
        Some(_) => crate::lang::tr("Ese archivo tiene contraseña: ábrelo antes y repítelo").to_string(),
        None => trf!("No se puede leer {}: {}", name(path), crate::lang::message(e.trim_start_matches(crate::formats::FOREIGN))),
    })?;
    compare::run(s, q.0, task)
}

/// What to say about the result. The bar may cut it, so what needs attention goes first.
fn summary(r: &Report, task: Task, nothing: bool) -> String {
    let mut v: Vec<String> = vec![];
    if r.lost > 0 {
        v.push(trf!("Objetos que no se han podido traer: {}", r.lost));
    }
    if r.missed > 0 {
        v.push(trf!("Cambios sin sitio en este documento: {}", r.missed));
    }
    if r.stories {
        v.push(crate::lang::tr("Hay encabezados o pies distintos que no se han comparado").into());
    }
    let quiet = v.is_empty() && r.format_only == 0;
    if task == Task::Insert {
        if v.is_empty() {
            v.push(crate::lang::tr("Documento insertado").into());
        }
        return v.join(". ");
    }
    v.push(match (task, nothing) {
        (Task::Compare, true) if quiet => crate::lang::tr("Los dos documentos dicen lo mismo").into(),
        (Task::Compare, true) => crate::lang::tr("El texto es el mismo").into(),
        (Task::Combine, true) if quiet => crate::lang::tr("Ese documento no tiene cambios registrados que añadir").into(),
        _ => trf!("Inserciones: {}. Eliminaciones: {}", r.insertions, r.deletions),
    });
    if r.format_only > 0 {
        v.push(trf!("Párrafos que solo cambian de formato, sin marcar: {}", r.format_only));
    }
    if r.accepted && !nothing {
        v.push(crate::lang::tr("Los cambios que ya había se han dado por aceptados").into());
    }
    v.join(". ")
}

impl App {
    pub(super) fn comparing(&self) -> bool {
        self.comparing.running
    }
    /// Asks for the other file.
    pub(super) fn ask_compare(&mut self, task: Task) -> Option<WindowCommand> {
        if let Err(e) = self.prepare_word() {
            self.notify(e);
            return None;
        }
        let p = self.tabs.get(self.current)?;
        Some(WindowCommand::Compare { id: p.id, task, folder: p.path.parent().filter(|d| d.is_dir()).map(Path::to_path_buf) })
    }
    /// `compare=FILE`, `combine=FILE` and `insert=FILE`, for screenshots.
    pub(crate) fn compare_cmd(&mut self, s: &str) -> bool {
        if let Some(p) = s.strip_prefix("styles=") {
            if let Some(WindowCommand::Files(id, _)) = self.ask_styles() {
                self.read_styles(id, p.into());
            }
            return true;
        }
        let (task, path) = match s.split_once('=') {
            Some(("compare", p)) => (Task::Compare, p),
            Some(("combine", p)) => (Task::Combine, p),
            Some(("insert", p)) => (Task::Insert, p),
            _ => return false,
        };
        if let Some(WindowCommand::Compare { id, .. }) = self.ask_compare(task) {
            self.start_compare(id, task, path.into(), None);
        }
        true
    }
    pub(super) fn compare_event(&mut self, m: Message) {
        match m {
            Message::Chosen(id, task, path) => self.start_compare(id, task, path, None),
            Message::Done { tab, num, name, task, r } => {
                if num != self.comparing.num {
                    return;
                }
                self.comparing.running = false;
                let section = self.comparing.section.take();
                let current = self.tabs.get(self.current).is_some_and(|p| p.id == tab);
                let fonts = &mut self.fonts;
                let Some(p) = self.tabs.iter_mut().find(|p| p.id == tab) else { return };
                let View::Word(v) = &mut p.view else { return };
                let done = r.and_then(|x| {
                    let s = summary(&x.report, task, x.is_empty());
                    if x.is_empty() {
                        return Ok(s);
                    }
                    if v.current_selection().is_none() {
                        v.to_start();
                    }
                    v.edit(fonts, |e, sel| {
                        if task == Task::Insert {
                            return match &section {
                                Some(name) => e.fill_section(sel, name, x),
                                None => e.insert_document(sel, x),
                            };
                        }
                        // They are of no use hidden.
                        let before = std::mem::replace(&mut e.doc.show_changes, true);
                        let r = e.apply_patch(sel, x);
                        if r.is_err() {
                            e.doc.show_changes = before;
                        } else if !before {
                            e.force_full();
                        }
                        r
                    })?;
                    Ok(s)
                });
                p.note = Some(match done {
                    Ok(s) => s,
                    Err(e) if task == Task::Insert => trf!("No se ha podido insertar {}: {}", name, crate::lang::message(&e)),
                    Err(e) => trf!("No se ha podido comparar con {}: {}", name, crate::lang::message(&e)),
                });
                if current {
                    self.find_again_here();
                }
            }
        }
    }
    /// With a section, what is read goes in it, and not at the cursor.
    pub(super) fn start_compare(&mut self, id: u64, task: Task, path: PathBuf, section: Option<String>) {
        let Some(i) = self.tabs.iter().position(|p| p.id == id) else { return };
        self.choose(i);
        if let Err(e) = self.prepare_word() {
            return self.notify(e);
        }
        let Some(View::Word(v)) = self.tabs.get_mut(i).map(|p| &mut p.view) else { return };
        let Some(e) = v.editor_mut() else { return };
        e.close_group();
        let s = e.snapshot();
        self.comparing.num += 1;
        self.comparing.running = true;
        self.comparing.section = section;
        let (num, em, other) = (self.comparing.num, self.sender.clone(), name(&path));
        self.notify(if task == Task::Insert { trf!("Leyendo {}…", other) } else { trf!("Comparando con {}…", other) });
        let thread = move || {
            let r = catch_unwind(AssertUnwindSafe(|| read_and_compare(&path, s, task))).unwrap_or_else(|_| Err("hay algo en ese archivo que no se puede comparar".into()));
            em(Event::Compare(Message::Done { tab: id, num, name: other, task, r }));
            crate::platform::release_memory();
        };
        if std::thread::Builder::new().stack_size(16 << 20).spawn(thread).is_err() {
            self.comparing.running = false;
            self.notify("no se ha podido empezar");
        }
    }
}

/// The answer to a request without its dialog.
pub(crate) fn chosen(id: u64, task: Task, f: PathBuf) -> Event {
    Event::Compare(Message::Chosen(id, task, f))
}
/// The dialog to choose the other version, on its own thread.
pub(crate) fn dialog(id: u64, task: Task, folder: Option<PathBuf>, em: EventSender) {
    std::thread::spawn(move || {
        let t = crate::component::Component::Writer.token();
        let mut d = crate::outside::FileDialog::new()
            .set_title(crate::lang::tr(match task {
                Task::Compare => "Comparar con otra versión",
                Task::Combine => "Combinar con una copia revisada",
                Task::Insert => "Insertar un documento",
            }))
            .add_filter(crate::lang::tr(t.kinds), t.extensions)
            .add_filter(crate::lang::tr("Todos los archivos"), &["*"]);
        if let Some(c) = folder {
            d = d.set_directory(c);
        }
        if let Some(r) = d.pick_file() {
            em(Event::Compare(Message::Chosen(id, task, r)));
        }
    });
}
